//! View overlays from plugins (capability `shaders@0.3`, `docs/plugin-shaders.md`): up to four
//! small sprites a plugin places each frame, drawn after the 3D view (model, grid, selection
//! tint) and before every piece of host UI.
//!
//! Each frame the overlay's `place` runs on the GPU once per sprite: in a compute pass writing a
//! storage buffer, or, on graphics APIs with neither (WebGL2), in a render pass writing a small
//! `Rgba32Uint` target ([`PlacePath`]); the plugin's WGSL is the same. Its boxes are read back a
//! frame later and checked as a whole ([`shader::validate_sprites`]); only checked boxes are drawn
//! and offered as the click target. A shader that does not load or build, or that places a box
//! out of bounds, is turned off with one line in the status bar. With no overlay chosen nothing
//! here runs: no pass, no pointer read.

use std::sync::{Arc, Mutex, PoisonError};

use egui_wgpu::wgpu;

use solidcraft_engine::plugin::shader::{self, PLACE_TEXELS_PER_SPRITE, PlacePath, STATE_BINDING, ShaderKind, Sprite};

use crate::SolveApp;
use crate::plugin_shaders::{FORMAT, FORMAT_STATE, Loaded, Slots, TARGET_KEEP_SECS, TargetKey};

/// An overlay read and built on the loader thread: its package, then its GPU pipelines. Building
/// the pipelines compiles the shader for the graphics API, which can take minutes (a
/// long shader on Direct3D), so it never runs on the window thread.
type Pending = Arc<Mutex<Option<Result<(Loaded, Gpu), String>>>>;

/// A drawn overlay that takes longer than this a frame, several frames running, is turned off.
#[cfg(not(target_arch = "wasm32"))]
const SLOW_FRAME: std::time::Duration = std::time::Duration::from_millis(50);
/// How many slow frames running turn it off: the first frames after it loads may be slow.
#[cfg(not(target_arch = "wasm32"))]
const SLOW_FRAMES: u8 = 3;

/// The status line's message when an overlay can't be drawn.
const FAILED: solidcraft_ui_text::Msg = msg!("prefs.overlay_shader_failed");

/// The binding of the box a sprite is drawn in (`ScSpriteDraw`).
const SPRITE_BINDING: u32 = 9;

/// One placed sprite as the shader writes it (`ScSprite`): the box at 0, show at 16, clicks at 20.
const SPRITE_BYTES: usize = 32;

/// Sprites an overlay may have.
const MAX_SPRITES: usize = 4;

/// The overlay chosen in the preferences, loading, or drawn.
#[derive(Default)]
pub(crate) struct State {
    #[cfg(feature = "cat")]
    preview: Preview,
    loading: Option<(String, Pending)>,
    device_failed: bool,
    active: Option<Active>,
    /// The key that failed, so it is not tried again every frame; a new choice clears it.
    failed: Option<String>,
    /// Frames running in which drawing the overlay took longer than [`SLOW_FRAME`].
    #[cfg(not(target_arch = "wasm32"))]
    slow: u8,
    /// A picture drawn where the overlay's picture goes, for tests of what is drawn over it (the
    /// test harness has no graphics device to draw a real one).
    #[cfg(test)]
    pub(crate) stand_in: Option<egui::TextureId>,
    /// The same for the still cats: each slot's picture is this one, drawn when its turn comes.
    #[cfg(all(test, feature = "cat"))]
    still_stand_in: Option<egui::TextureId>,
}

#[cfg(all(test, feature = "cat"))]
impl State {
    /// Still cats without a graphics device, for tests of when each is drawn.
    pub(crate) fn pretend_stills(&mut self) {
        self.still_stand_in = Some(egui::TextureId::User(1));
    }

    /// How many still cats have a picture.
    pub(crate) fn stills_drawn(&self) -> usize {
        self.preview.pace.drawn.len()
    }
}

/// The still cat's pipeline, once its thread has made it.
#[cfg(all(feature = "cat", not(target_arch = "wasm32")))]
type PendingStill = Arc<Mutex<Option<Result<Gpu, String>>>>;

/// A separate still pipeline keeps Preferences independent of the running overlay.
#[cfg(feature = "cat")]
#[derive(Default)]
struct Preview {
    /// The desktop makes the pipeline on its own thread.
    #[cfg(not(target_arch = "wasm32"))]
    pending: Option<PendingStill>,
    /// The browser has no threads: it makes it a step a frame.
    #[cfg(target_arch = "wasm32")]
    making: Option<Making>,
    gpu: Option<Gpu>,
    /// The pictures so far, by slot: Preferences', and one for each look in the panel.
    stills: std::collections::BTreeMap<usize, Target>,
    pace: Pace,
    failed: bool,
}

/// Which still picture is drawn in which frame: at most one in each, and in the browser none in a
/// frame that made a part of the pipeline.
#[cfg(feature = "cat")]
#[derive(Default)]
struct Pace {
    /// The last frame a picture was asked for in.
    frame: Option<(egui::ViewportId, u64)>,
    /// Whether that frame has done its work.
    used: bool,
    /// The slot drawn last, while the ones after it have their turn first.
    last: Option<usize>,
    /// The palette each slot's picture was drawn with.
    drawn: std::collections::BTreeMap<usize, Vec<u8>>,
}

#[cfg(feature = "cat")]
impl Pace {
    /// Notes the frame drawn now. The slots start over after a frame that left nothing to do.
    fn look(&mut self, ctx: &egui::Context) {
        let (window, number) = (ctx.viewport_id(), ctx.cumulative_frame_nr());
        if self.frame != Some((window, number)) {
            if !self.used || self.frame != number.checked_sub(1).map(|before| (window, before)) {
                self.last = None;
            }
            (self.frame, self.used) = (Some((window, number)), false);
        }
    }

    /// Takes this frame's one piece of work for the pipeline, if it is still free.
    #[cfg(any(test, target_arch = "wasm32"))]
    fn step(&mut self, ctx: &egui::Context) -> bool {
        self.look(ctx);
        !std::mem::replace(&mut self.used, true)
    }

    /// Whether to draw `slot` now, in `palette`. One that has to wait gets another frame, and the
    /// slots take turns, so a size being dragged changes every picture and not only the first.
    fn draws(&mut self, ctx: &egui::Context, slot: usize, palette: &[u8]) -> bool {
        self.look(ctx);
        if self.drawn.get(&slot).is_some_and(|drawn| drawn == palette) {
            return false;
        }
        if self.used || self.last.is_some_and(|last| slot <= last) {
            ctx.request_repaint();
            return false;
        }
        (self.used, self.last) = (true, Some(slot));
        self.drawn.insert(slot, palette.to_vec());
        true
    }
}

/// The still cat's pipeline on its way, made in steps ([`Making::step`]).
#[cfg(feature = "cat")]
struct Making {
    folder: String,
    /// The simple cat's kept drawing and mask are used, so neither is unpacked twice.
    kept: bool,
    limit: u32,
    path: PlacePath,
    /// The running cat's pictures, when it has them.
    shared: Option<Shared>,
    loaded: Option<Loaded>,
    /// The picture read last, until it is on the graphics card.
    pixels: Option<crate::plugin_shaders::Pixels>,
    size: [u32; 2],
    /// The atlas, then the mask, on the graphics card.
    views: Vec<wgpu::TextureView>,
}

/// The running cat's atlas and mask on the graphics card, with their file names.
#[cfg(feature = "cat")]
struct Shared {
    atlas: Option<String>,
    mask: Option<String>,
    views: Vec<wgpu::TextureView>,
}

/// The pictures of the cat that is running: the still one is drawn from the same two files.
#[cfg(feature = "cat")]
fn shared_pictures(active: Option<&Active>) -> Option<Shared> {
    let active = active.filter(|active| crate::cat_overlay::ours(&active.key))?;
    let views = std::iter::once(&active.gpu.binds.atlas).chain(&active.gpu.binds.mask).cloned().collect();
    Some(Shared { atlas: active.shader.atlas.clone(), mask: active.shader.mask.clone(), views })
}

#[cfg(feature = "cat")]
impl Making {
    fn new(folder: String, limit: u32, path: PlacePath, shared: Option<Shared>) -> Self {
        Self { folder, kept: false, limit, path, shared, loaded: None, pixels: None, size: [0; 2], views: Vec::new() }
    }

    /// One heavy step: the shader read and checked, a picture decoded or uploaded, or the pipelines
    /// built, which is the last. The pictures' steps fall away when the running cat has them.
    fn step(&mut self, device: &wgpu::Device, queue: &wgpu::Queue) -> Result<Option<Gpu>, String> {
        let Some(loaded) = &self.loaded else {
            let key = crate::cat_overlay::STILL;
            self.loaded = Some(crate::plugin_shaders::load_without_atlas(&self.folder, key, &Default::default(), self.limit, self.path)?);
            return Ok(None);
        };
        let shader = &loaded.shader;
        if let Some(shared) = self.shared.take_if(|shared| shared.atlas == shader.atlas && shared.mask == shader.mask) {
            (self.views, self.pixels) = (shared.views, None);
        }
        if let Some(pixels) = self.pixels.take() {
            // As `build` uploads them: the atlas is colors, the mask is numbers.
            let format = if self.views.is_empty() { wgpu::TextureFormat::Rgba8UnormSrgb } else { wgpu::TextureFormat::Rgba8Unorm };
            let scopes = error_scopes(device);
            let view = crate::plugin_shaders::upload_format(device, queue, &[pixels], format);
            scoped_error(scopes)?;
            self.views.push(view);
            return Ok(None);
        }
        if self.kept && self.views.len() < 2 {
            let name = if self.views.is_empty() { crate::cat_pictures::ATLAS } else { crate::cat_pictures::MASK };
            let sheet = crate::cat_pictures::sheet(name).ok_or_else(|| format!("{name}: can't be read"))?;
            let pixels = sheet.whole();
            if pixels.0.iter().any(|side| *side > self.limit) {
                return Err(format!("{name}: must be at most {0} × {0} pixels on this graphics card", self.limit));
            }
            self.pixels = Some(pixels);
            return Ok(None);
        }
        if self.views.is_empty() {
            let atlas = crate::plugin_shaders::overlay_atlas(&self.folder, shader, self.limit)?;
            self.size = atlas.0;
            self.pixels = Some(atlas);
            return Ok(None);
        }
        if self.views.len() == 1 && shader.mask.is_some() {
            self.pixels = crate::plugin_shaders::overlay_mask(&self.folder, shader, self.size, self.limit)?;
            return Ok(None);
        }
        build_with(device, queue, loaded, std::mem::take(&mut self.views)).map(Some)
    }
}

/// A still cat's picture, in pixels.
#[cfg(feature = "cat")]
pub(crate) const STILL_SIZE: [u32; 2] = [272, 176];

/// The cat as it is set now, for Preferences. `false` when it can't be drawn here.
/// Whether `plugin` is the cat that ships inside the app (not one a person installed).
#[cfg(feature = "cat")]
pub(crate) fn own_cat(plugin: &str) -> bool {
    plugin == crate::cat_overlay::ID && crate::builtin_plugins::packages().iter().any(|package| package.id == plugin)
}

#[cfg(not(feature = "cat"))]
pub(crate) fn own_cat(_plugin: &str) -> bool {
    false
}

#[cfg(feature = "cat")]
pub(crate) fn cat_preview(app: &mut SolveApp, ui: &mut egui::Ui) -> bool {
    let coat = crate::cat_coat::themed(app, crate::cat_overlay::ID);
    let size = egui::vec2(STILL_SIZE[0] as f32, STILL_SIZE[1] as f32);
    if let Some(id) = cat_still(app, ui.ctx(), 0, &coat) {
        ui.image((id, size));
        return true;
    }
    // A picture that comes in a frame or two leaves its place empty: the stand-in decodes the atlas.
    let preview = &app.plugin_shaders.overlay.preview;
    let coming = !preview.failed && preview.gpu.is_some();
    #[cfg(target_arch = "wasm32")]
    let coming = coming || (!preview.failed && preview.making.is_some());
    if coming {
        ui.allocate_space(size);
    }
    coming
}

/// A still picture of the real cat in `coat`, at the size chosen now. Each `slot` keeps its own
/// picture, drawn again only when the coat or the size changes, one slot a frame ([`Pace`]). `None`
/// until its first picture is drawn, or without a graphics device.
#[cfg(feature = "cat")]
pub(crate) fn cat_still(app: &mut SolveApp, ctx: &egui::Context, slot: usize, coat: &crate::cat_coat::Coat) -> Option<egui::TextureId> {
    let palette = crate::cat_coat::palette_bytes(coat, app.preferences.cat_chonk);
    #[cfg(test)]
    if let Some(id) = app.plugin_shaders.overlay.still_stand_in {
        let pace = &mut app.plugin_shaders.overlay.preview.pace;
        pace.draws(ctx, slot, &palette);
        return pace.drawn.contains_key(&slot).then_some(id);
    }
    let rs = app.plugin_shaders.render_state().cloned()?;
    if app.plugin_shaders.overlay.preview.failed {
        return None;
    }
    crate::cat_overlay::ask_for_pictures();
    if !crate::cat_overlay::pictures_here() {
        return None;
    }
    load_preview(app, ctx, &rs)?;
    let preview = &mut app.plugin_shaders.overlay.preview;
    let gpu = preview.gpu.as_mut()?;
    if !preview.pace.draws(ctx, slot, &palette) {
        return preview.stills.get(&slot).map(|still| still.id);
    }
    let still = match preview.stills.entry(slot) {
        std::collections::btree_map::Entry::Occupied(entry) => entry.into_mut(),
        std::collections::btree_map::Entry::Vacant(entry) => {
            let texture = rs.device.create_texture(&wgpu::TextureDescriptor {
                label: Some("cat preview"),
                size: wgpu::Extent3d { width: STILL_SIZE[0], height: STILL_SIZE[1], depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: FORMAT,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            });
            let view = texture.create_view(&Default::default());
            let id = rs.renderer.write().register_native_texture(&rs.device, &view, wgpu::FilterMode::Linear);
            entry.insert(Target { size: STILL_SIZE, view, id })
        }
    };
    if let Some(buffer) = &gpu.binds.palette {
        rs.queue.write_buffer(buffer, 0, &palette);
    }
    let tokens = solidcraft_theme::Tokens::get();
    let legacy = crate::plugin_shaders::host_uniforms(STILL_SIZE, 0.0, 1.0, &app.cam, &tokens, (0.0, [0.0; 2]), [1.0; shader::MAX_SETTINGS]);
    let uniforms =
        shader::FrameValues { pointer: [-1.0; 2], reduced_motion: true, ..Default::default() }.uniforms(&legacy, ShaderKind::Overlay).ok()?;
    // Reserve space around the same sprite box for the largest breed's silhouette.
    let sprites = [Sprite { rect: [51.0, 33.0, 170.0, 110.0], show: true, clicks: false }];
    let _ = frame(&rs.device, &rs.queue, gpu, &still.view, &uniforms, &sprites, [272.0, 176.0], false, false);
    Some(still.id)
}

/// Makes the still cat's pipeline once, on a thread of its own; `None` when that can't start.
#[cfg(all(feature = "cat", not(target_arch = "wasm32")))]
fn load_preview(app: &mut SolveApp, ctx: &egui::Context, rs: &egui_wgpu::RenderState) -> Option<()> {
    if app.plugin_shaders.overlay.preview.gpu.is_some() {
        return Some(());
    }
    if app.plugin_shaders.overlay.preview.pending.is_none() {
        let mut making = start_making(app, rs)?;
        let pending: PendingStill = Arc::default();
        let slot = pending.clone();
        let repaint = ctx.clone();
        let (device, queue) = (rs.device.clone(), rs.queue.clone());
        let load = move || {
            let result = loop {
                if let Some(done) = making.step(&device, &queue).transpose() {
                    break done;
                }
            };
            *slot.lock().unwrap_or_else(PoisonError::into_inner) = Some(result);
            repaint.request_repaint();
        };
        let preview = &mut app.plugin_shaders.overlay.preview;
        if crate::worker::spawn("cat preview loader", load).is_err() {
            preview.failed = true;
            return None;
        }
        preview.pending = Some(pending);
    }
    let preview = &mut app.plugin_shaders.overlay.preview;
    let done = preview.pending.as_ref().and_then(|p| p.lock().unwrap_or_else(PoisonError::into_inner).take());
    if let Some(done) = done {
        preview.pending = None;
        preview.made(done);
    }
    Some(())
}

/// Makes the still cat's pipeline once, one step a frame, since the browser has no thread for it;
/// `None` when that can't start. Another frame is asked for until it is made.
#[cfg(all(feature = "cat", target_arch = "wasm32"))]
fn load_preview(app: &mut SolveApp, ctx: &egui::Context, rs: &egui_wgpu::RenderState) -> Option<()> {
    if app.plugin_shaders.overlay.preview.gpu.is_some() {
        return Some(());
    }
    if app.plugin_shaders.overlay.preview.making.is_none() {
        app.plugin_shaders.overlay.preview.making = Some(start_making(app, rs)?);
    }
    let overlay = &mut app.plugin_shaders.overlay;
    let preview = &mut overlay.preview;
    ctx.request_repaint();
    if preview.pace.step(ctx)
        && let Some(making) = &mut preview.making
    {
        // The running cat may have loaded since the last step.
        making.shared = shared_pictures(overlay.active.as_ref());
        if let Some(done) = making.step(&rs.device, &rs.queue).transpose() {
            preview.making = None;
            preview.made(done);
        }
    }
    Some(())
}

#[cfg(feature = "cat")]
fn start_making(app: &SolveApp, rs: &egui_wgpu::RenderState) -> Option<Making> {
    let folder = crate::plugin_shaders::folder_of(app, crate::cat_overlay::STILL)?;
    let shared = shared_pictures(app.plugin_shaders.overlay.active.as_ref());
    let making = Making::new(folder, rs.device.limits().max_texture_dimension_2d, place_path(Caps::of(&rs.adapter)), shared);
    Some(Making { kept: crate::cat_overlay::simple(app), ..making })
}

#[cfg(feature = "cat")]
impl Preview {
    fn made(&mut self, done: Result<Gpu, String>) {
        match done {
            Ok(gpu) => self.gpu = Some(gpu),
            Err(error) => {
                log::warn!("cat preview: {error}");
                self.failed = true;
            }
        }
    }
}

struct Active {
    key: String,
    animated: bool,
    shader: shader::Shader,
    gpu: Gpu,
    /// A picture per window and view in it, as for backgrounds.
    targets: Slots<TargetKey, Target>,
    /// The placement being read back: set once it can be read (true) or could not be (false).
    in_flight: Option<Arc<Mutex<Option<bool>>>>,
    /// Whether any sprite showed in the last placement read back, for the log.
    shown: Option<bool>,
    /// When the pointer line last went to the log: once a second while the pointer moves over it.
    pointer_logged: (f64, Option<egui::Pos2>),
}

struct Target {
    size: [u32; 2],
    view: wgpu::TextureView,
    id: egui::TextureId,
}

/// An overlay's pipelines and buffers on one device.
pub(crate) struct Gpu {
    draw: wgpu::RenderPipeline,
    place: Place,
    /// One bind group, or one per state grid (each naming it for both state bindings).
    groups: Vec<wgpu::BindGroup>,
    uniforms: wgpu::Buffer,
    /// `ScSpriteDraw` for each sprite, and one more covering the whole view for the state step,
    /// `stride` apart (bound with a dynamic offset).
    boxes: wgpu::Buffer,
    stride: u64,
    sprites: usize,
    /// The placement as bytes: `ScSprite` for each sprite, 32 bytes apiece, whichever path wrote it.
    readback: wgpu::Buffer,
    sim: Option<Sim>,
    /// The state grids, when the overlay has one: the step renders into the one not current.
    grid_views: Vec<wgpu::TextureView>,
    /// What the bind groups are made of, to make them again when the depth picture changes.
    binds: Binds,
}

/// The resources an overlay's bind groups name, besides the state grids.
struct Binds {
    layout: wgpu::BindGroupLayout,
    clamp: wgpu::Sampler,
    repeat: wgpu::Sampler,
    pictures: Vec<wgpu::TextureView>,
    atlas: wgpu::TextureView,
    palette: Option<wgpu::Buffer>,
    mask: Option<wgpu::TextureView>,
    uniforms: wgpu::Buffer,
    boxes: wgpu::Buffer,
    /// `Some` when the manifest asked for `sc_depth`: the picture it holds.
    depth: Option<Depth>,
}

struct Depth {
    /// A 1 by 1 zero picture, held until the host has one to give (or the switch is off).
    zero: wgpu::TextureView,
    /// The host's picture the groups name, if any (else `zero`).
    bound: Option<wgpu::TextureView>,
}

fn make_groups(device: &wgpu::Device, binds: &Binds, grids: &[wgpu::TextureView]) -> Vec<wgpu::BindGroup> {
    let box_size = wgpu::BufferSize::new(SPRITE_BYTES as u64);
    let group = |grid: Option<&wgpu::TextureView>| {
        let mut bindings = vec![
            wgpu::BindGroupEntry { binding: 0, resource: binds.uniforms.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(&binds.clamp) },
            wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::Sampler(&binds.repeat) },
            wgpu::BindGroupEntry {
                binding: SPRITE_BINDING,
                resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding { buffer: &binds.boxes, offset: 0, size: box_size }),
            },
            wgpu::BindGroupEntry { binding: 10, resource: wgpu::BindingResource::TextureView(&binds.atlas) },
        ];
        if let Some(palette) = &binds.palette {
            bindings.push(wgpu::BindGroupEntry { binding: shader::PALETTE_BINDING, resource: palette.as_entire_binding() });
        }
        if let Some(mask) = &binds.mask {
            bindings.push(wgpu::BindGroupEntry { binding: shader::MASK_BINDING, resource: wgpu::BindingResource::TextureView(mask) });
        }
        if let Some(depth) = &binds.depth {
            bindings.push(wgpu::BindGroupEntry {
                binding: shader::DEPTH_BINDING,
                resource: wgpu::BindingResource::TextureView(depth.bound.as_ref().unwrap_or(&depth.zero)),
            });
        }
        for (i, view) in binds.pictures.iter().enumerate() {
            bindings
                .push(wgpu::BindGroupEntry { binding: shader::FIRST_TEXTURE_BINDING + i as u32, resource: wgpu::BindingResource::TextureView(view) });
        }
        if let Some(grid) = grid {
            for binding in [STATE_BINDING, STATE_BINDING + 1] {
                bindings.push(wgpu::BindGroupEntry { binding, resource: wgpu::BindingResource::TextureView(grid) });
            }
        }
        device.create_bind_group(&wgpu::BindGroupDescriptor { label: Some("sc_plugin_overlay"), layout: &binds.layout, entries: &bindings })
    };
    if grids.is_empty() { vec![group(None)] } else { grids.iter().map(|g| group(Some(g))).collect() }
}

impl Gpu {
    /// Give the overlay the host's depth picture (`None`: the zero one), when its manifest asked
    /// for `sc_depth`; the bind groups are made again only when the picture is another one.
    fn set_depth(&mut self, device: &wgpu::Device, picture: Option<wgpu::TextureView>) {
        let Some(depth) = self.binds.depth.as_mut() else { return };
        if depth.bound == picture {
            return;
        }
        depth.bound = picture;
        self.groups = make_groups(device, &self.binds, &self.grid_views);
    }
}

/// Where `place` runs and what it writes.
enum Place {
    Compute {
        pipeline: wgpu::ComputePipeline,
        placed: wgpu::Buffer,
        group: wgpu::BindGroup,
    },
    /// One fragment per texel of a [`PLACE_TEXELS_PER_SPRITE`] by one `Rgba32Uint` target, which
    /// holds the same bytes the storage buffer would.
    Render {
        pipeline: wgpu::RenderPipeline,
        texture: wgpu::Texture,
        view: wgpu::TextureView,
    },
}

/// The texture format of the render path's placement target: renderable and readable in every
/// graphics API wgpu runs on, WebGL2 included (unlike `Rgba32Float`, which needs an extension there).
const PLACE_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba32Uint;

/// What the adapter offers that the placement step depends on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Caps {
    /// Compute shaders exist.
    pub(crate) compute: bool,
    /// Storage buffers a compute shader may bind.
    pub(crate) storage_buffers: u32,
    /// `Rgba32Uint` can be drawn to and copied out of.
    pub(crate) place_target: bool,
}

impl Caps {
    pub(crate) fn of(adapter: &wgpu::Adapter) -> Self {
        let usages = adapter.get_texture_format_features(PLACE_FORMAT).allowed_usages;
        Self {
            compute: adapter.get_downlevel_capabilities().flags.contains(wgpu::DownlevelFlags::COMPUTE_SHADERS),
            storage_buffers: adapter.limits().max_storage_buffers_per_shader_stage,
            place_target: usages.contains(wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC),
        }
    }
}

/// The placement path for an adapter: compute where there are compute shaders and storage buffers
/// (desktop, unchanged), a render pass otherwise.
pub(crate) fn place_path(caps: Caps) -> PlacePath {
    if caps.compute && caps.storage_buffers > 0 { PlacePath::Compute } else { PlacePath::Render }
}

/// A state overlay's two grids: each step writes the other one, which placing, and drawing then read.
struct Sim {
    pipeline: wgpu::RenderPipeline,
    size: [u32; 2],
    current: usize,
    frame: u32,
    stepped: Option<(u32, f64)>,
}

impl Gpu {
    /// The step number and the grid's size for `ScHost`, stepping the clock when a step is due at `now`.
    fn step_values(&mut self, now: f64) -> ((f32, [f32; 2]), bool) {
        match self.sim.as_mut() {
            Some(sim) => {
                let stepping = crate::plugin_shaders::steps_now(sim.stepped.map(|(_, at)| at), now);
                let step = match (stepping, sim.stepped) {
                    (false, Some((step, _))) => step,
                    _ => {
                        let step = sim.frame;
                        sim.frame = crate::plugin_shaders::next_step(step);
                        sim.stepped = Some((step, now));
                        step
                    }
                };
                ((step as f32, sim.size.map(|v| v as f32)), stepping)
            }
            None => ((0.0, [0.0, 0.0]), false),
        }
    }
}

/// Whether `loaded` can run as an overlay on a device with `caps`: it is one, and what its
/// placement path needs exists.
fn check_caps(caps: Option<Caps>, loaded: &Loaded) -> Result<(), String> {
    if loaded.kind != ShaderKind::Overlay {
        return Err("not an overlay".into());
    }
    let Some(caps) = caps else { return Ok(()) };
    match loaded.place {
        PlacePath::Compute if !caps.compute || caps.storage_buffers == 0 => Err("this graphics card runs no compute shaders".into()),
        PlacePath::Render if !caps.place_target => Err("this graphics card cannot draw to 32-bit integer pictures".into()),
        _ => Ok(()),
    }
}

fn check(adapter: Option<&wgpu::Adapter>, loaded: &Loaded) -> Result<(), String> {
    check_caps(adapter.map(Caps::of), loaded)
}

/// The pipelines and bindings for `loaded`, made under error scopes: a module the graphics card
/// refuses is an error here, never a crash.
pub(crate) fn build(device: &wgpu::Device, queue: &wgpu::Queue, loaded: &Loaded) -> Result<Gpu, String> {
    build_with(device, queue, loaded, Vec::new())
}

type Scopes = [wgpu::ErrorScopeGuard; 3];

fn error_scopes(device: &wgpu::Device) -> Scopes {
    [wgpu::ErrorFilter::Validation, wgpu::ErrorFilter::OutOfMemory, wgpu::ErrorFilter::Internal].map(|f| device.push_error_scope(f))
}

/// What went wrong since `scopes` were opened.
fn scoped_error(scopes: Scopes) -> Result<(), String> {
    let mut error = None;
    for scope in scopes.into_iter().rev() {
        if let Some(Some(e)) = crate::plugin_shaders::settled(scope.pop()) {
            error = Some(e.to_string());
        }
    }
    error.map_or(Ok(()), Err)
}

/// [`build`] with pictures already on the graphics card, which come after those `loaded` has.
fn build_with(device: &wgpu::Device, queue: &wgpu::Queue, loaded: &Loaded, uploaded: Vec<wgpu::TextureView>) -> Result<Gpu, String> {
    if loaded.kind != ShaderKind::Overlay {
        return Err("not an overlay".into());
    }
    // Include the atlas (the last picture), ordinary pictures and both state grids.
    let picture_bytes: u64 = loaded.textures.iter().flatten().map(|(_, bytes)| bytes.len() as u64).sum();
    let state_bytes = loaded.state.map_or(0, |[w, h]| u64::from(w) * u64::from(h) * 16);
    if picture_bytes + state_bytes > 256 * 1024 * 1024 {
        return Err("overlay pictures and state exceed the 256 MiB GPU budget".into());
    }
    let sprites = loaded.shader.sprites.unwrap_or(1).clamp(1, MAX_SPRITES as u32) as usize;
    let scopes = error_scopes(device);
    let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("sc_plugin_overlay"),
        source: wgpu::ShaderSource::Wgsl(loaded.wgsl.as_str().into()),
    });
    let render_place = loaded.place == PlacePath::Render;
    // No compute stage on the render path: such a graphics API has none.
    let shared = if render_place { wgpu::ShaderStages::VERTEX_FRAGMENT } else { wgpu::ShaderStages::VERTEX_FRAGMENT | wgpu::ShaderStages::COMPUTE };
    let entry =
        |binding: u32, visibility: wgpu::ShaderStages, ty: wgpu::BindingType| wgpu::BindGroupLayoutEntry { binding, visibility, ty, count: None };
    let box_size = wgpu::BufferSize::new(SPRITE_BYTES as u64);
    let mut entries = vec![
        entry(0, shared, wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None }),
        entry(1, shared, wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering)),
        entry(2, shared, wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering)),
        entry(
            SPRITE_BINDING,
            wgpu::ShaderStages::VERTEX_FRAGMENT,
            wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: true, min_binding_size: box_size },
        ),
    ];
    if loaded.shader.palette {
        entries.push(entry(
            shader::PALETTE_BINDING,
            shared,
            wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None },
        ));
    }
    if loaded.shader.mask.is_some() {
        entries.push(entry(
            shader::MASK_BINDING,
            shared,
            wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Float { filterable: true },
                view_dimension: wgpu::TextureViewDimension::D2,
                multisampled: false,
            },
        ));
    }
    for i in 0..loaded.shader.textures.len() {
        entries.push(entry(
            shader::FIRST_TEXTURE_BINDING + i as u32,
            shared,
            wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Float { filterable: true },
                view_dimension: wgpu::TextureViewDimension::D2,
                multisampled: false,
            },
        ));
    }
    entries.push(entry(
        10,
        shared,
        wgpu::BindingType::Texture {
            sample_type: wgpu::TextureSampleType::Float { filterable: true },
            view_dimension: wgpu::TextureViewDimension::D2,
            multisampled: false,
        },
    ));
    if loaded.shader.depth {
        entries.push(entry(
            shader::DEPTH_BINDING,
            shared,
            wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Float { filterable: true },
                view_dimension: wgpu::TextureViewDimension::D2,
                multisampled: false,
            },
        ));
    }
    if loaded.state.is_some() {
        for binding in [STATE_BINDING, STATE_BINDING + 1] {
            entries.push(entry(
                binding,
                shared,
                wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable: false },
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: false,
                },
            ));
        }
    }
    let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: Some("sc_plugin_overlay"), entries: &entries });
    let placed_layout = (!render_place).then(|| {
        device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("sc_plugin_overlay_placed"),
            entries: &[entry(
                0,
                wgpu::ShaderStages::COMPUTE,
                wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Storage { read_only: false },
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
            )],
        })
    });
    let draw_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("sc_plugin_overlay"),
        bind_group_layouts: &[Some(&layout)],
        immediate_size: 0,
    });
    // Sprites overlap and the picture is shown over the view: premultiplied, as the fragment stage writes it.
    let draw = timed("draw", || {
        pipeline(device, &module, &draw_layout, "sc_vertex", "sc_fragment", FORMAT, Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING))
    });
    let step = loaded.state.map(|_| timed("state", || pipeline(device, &module, &draw_layout, "sc_vertex", "sc_state_fragment", FORMAT_STATE, None)));
    let buffer = |label: &str, size: u64, usage: wgpu::BufferUsages| {
        device.create_buffer(&wgpu::BufferDescriptor { label: Some(label), size, usage, mapped_at_creation: false })
    };
    let uniforms = buffer("sc_plugin_overlay", shader::FRAME_HOST_UNIFORM_BYTES as u64, wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST);
    let align = u64::from(device.limits().min_uniform_buffer_offset_alignment).max(1);
    let stride = (SPRITE_BYTES as u64).div_ceil(align) * align;
    let boxes = buffer("sc_plugin_overlay_boxes", stride * (MAX_SPRITES as u64 + 1), wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST);
    // The sprites, then one more element: the answer to `idle_turn` (its first float).
    let placed_bytes = ((sprites + 1) * SPRITE_BYTES) as u64;
    let readback = buffer("sc_plugin_overlay_read", placed_bytes, wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST);
    let place = match &placed_layout {
        Some(placed_layout) => {
            let place_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("sc_plugin_overlay_place"),
                bind_group_layouts: &[Some(&layout), Some(placed_layout)],
                immediate_size: 0,
            });
            let pipeline = timed("place", || {
                device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                    label: Some("sc_plugin_overlay_place"),
                    layout: Some(&place_layout),
                    module: &module,
                    entry_point: Some("sc_place_main"),
                    compilation_options: Default::default(),
                    cache: None,
                })
            });
            let placed = buffer("sc_plugin_overlay_placed", placed_bytes, wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC);
            let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("sc_plugin_overlay_placed"),
                layout: placed_layout,
                entries: &[wgpu::BindGroupEntry { binding: 0, resource: placed.as_entire_binding() }],
            });
            Place::Compute { pipeline, placed, group }
        }
        None => {
            let pipeline = timed("place", || pipeline(device, &module, &draw_layout, "sc_place_vertex", "sc_place_fragment", PLACE_FORMAT, None));
            let texture = device.create_texture(&wgpu::TextureDescriptor {
                label: Some("sc_plugin_overlay_placed"),
                size: wgpu::Extent3d {
                    width: ((shader::PLACE_IDLE_ELEMENT + 1) * PLACE_TEXELS_PER_SPRITE) as u32,
                    height: 1,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: PLACE_FORMAT,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
                view_formats: &[],
            });
            let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
            Place::Render { pipeline, texture, view }
        }
    };
    let sampler = |mode: wgpu::AddressMode| {
        device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("sc_plugin_overlay"),
            address_mode_u: mode,
            address_mode_v: mode,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            ..Default::default()
        })
    };
    let (clamp, repeat) = (sampler(wgpu::AddressMode::ClampToEdge), sampler(wgpu::AddressMode::Repeat));
    let views: Vec<wgpu::TextureView> = loaded
        .textures
        .iter()
        .enumerate()
        .map(|(i, levels)| {
            if loaded.shader.mask.is_some() && i == loaded.shader.textures.len() + 1 {
                crate::plugin_shaders::upload_format(device, queue, levels, wgpu::TextureFormat::Rgba8Unorm)
            } else {
                crate::plugin_shaders::upload(device, queue, levels)
            }
        })
        .chain(uploaded)
        .collect();
    let fallback = crate::plugin_shaders::upload(device, queue, &[([1, 1], vec![0; 4])]);
    let atlas = views.get(loaded.shader.textures.len()).unwrap_or(&fallback);
    let grids: Vec<wgpu::TextureView> =
        loaded.state.map_or_else(Vec::new, |size| (0..2).map(|_| crate::plugin_shaders::grid(device, size)).collect());
    let zero_depth = device
        .create_texture(&wgpu::TextureDescriptor {
            label: Some("sc_plugin_overlay_depth_zero"),
            size: wgpu::Extent3d { width: 1, height: 1, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::R8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        })
        .create_view(&wgpu::TextureViewDescriptor::default());
    let binds = Binds {
        layout,
        clamp,
        repeat,
        pictures: views.iter().take(loaded.shader.textures.len()).cloned().collect(),
        atlas: atlas.clone(),
        palette: loaded.shader.palette.then(|| {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("sc_coat_palette"),
                size: 256,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            })
        }),
        mask: loaded.shader.mask.as_ref().and_then(|_| views.get(loaded.shader.textures.len() + 1).cloned()),
        uniforms: uniforms.clone(),
        boxes: boxes.clone(),
        depth: loaded.shader.depth.then_some(Depth { zero: zero_depth, bound: None }),
    };
    if let Some(buffer) = &binds.palette {
        let bytes: Vec<u8> = crate::cat_coat::palette_bytes(&crate::cat_coat::Coat::default(), 0.3);
        queue.write_buffer(buffer, 0, &bytes);
    }
    let groups = make_groups(device, &binds, &grids);
    scoped_error(scopes)?;
    let sim = match (loaded.state, step) {
        (Some(size), Some(pipeline)) => Some(Sim { pipeline, size, current: 0, frame: 0, stepped: None }),
        _ => None,
    };
    Ok(Gpu { draw, place, groups, uniforms, boxes, stride, sprites, readback, sim, grid_views: grids, binds })
}

/// Runs `make`, which builds one of an overlay's pipelines, and logs how long it took: compiling a
/// long shader for Direct3D's older compiler can take minutes, and the log says which pipeline.
fn timed<T>(what: &str, make: impl FnOnce() -> T) -> T {
    #[cfg(not(target_arch = "wasm32"))]
    let started = std::time::Instant::now();
    let made = make();
    #[cfg(not(target_arch = "wasm32"))]
    log::info!("overlay: its {what} pipeline built in {} ms", started.elapsed().as_millis());
    #[cfg(target_arch = "wasm32")]
    let _ = what;
    made
}

fn pipeline(
    device: &wgpu::Device,
    module: &wgpu::ShaderModule,
    layout: &wgpu::PipelineLayout,
    vertex: &str,
    entry: &str,
    format: wgpu::TextureFormat,
    blend: Option<wgpu::BlendState>,
) -> wgpu::RenderPipeline {
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("sc_plugin_overlay"),
        layout: Some(layout),
        vertex: wgpu::VertexState { module, entry_point: Some(vertex), compilation_options: Default::default(), buffers: &[] },
        fragment: Some(wgpu::FragmentState {
            module,
            entry_point: Some(entry),
            compilation_options: Default::default(),
            targets: &[Some(wgpu::ColorTargetState { format, blend, write_mask: wgpu::ColorWrites::ALL })],
        }),
        primitive: wgpu::PrimitiveState::default(),
        depth_stencil: None,
        multisample: wgpu::MultisampleState::default(),
        multiview_mask: None,
        cache: None,
    })
}

/// `ScSpriteDraw` for a box in view points: the box at 0, the sprite's number at 16.
fn sprite_draw(rect: [f32; 4], index: u32) -> [u8; SPRITE_BYTES] {
    let mut out = [0; SPRITE_BYTES];
    for (slot, value) in out.as_chunks_mut::<4>().0.iter_mut().zip(rect.iter().map(|v| v.to_le_bytes()).chain([index.to_le_bytes()])) {
        slot.copy_from_slice(&value);
    }
    out
}

/// The sprites in a placement readback, as `ScSprite` lays them out (nonzero flags are true).
fn sprites_from(bytes: &[u8]) -> Vec<Sprite> {
    bytes
        .as_chunks::<SPRITE_BYTES>()
        .0
        .iter()
        .map(|c| {
            let word = |i: usize| c.get(i * 4..i * 4 + 4).and_then(|w| <[u8; 4]>::try_from(w).ok()).unwrap_or_default();
            let f = |i: usize| f32::from_le_bytes(word(i));
            let u = |i: usize| u32::from_le_bytes(word(i));
            Sprite { rect: [f(0), f(1), f(2), f(3)], show: u(4) != 0, clicks: u(5) != 0 }
        })
        .collect()
}

/// One frame: the state step when one is due, the placement (when `place`, i.e. no readback is
/// still pending) and the sprites in `sprites` (the last checked placement) drawn into `target`,
/// a view of `points` (its size in points). Returns the placement's readback flag when one started.
#[allow(clippy::too_many_arguments)]
fn frame(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    gpu: &mut Gpu,
    target: &wgpu::TextureView,
    uniforms: &[u8],
    sprites: &[Sprite],
    points: [f32; 2],
    stepping: bool,
    place: bool,
) -> Option<Arc<Mutex<Option<bool>>>> {
    queue.write_buffer(&gpu.uniforms, 0, uniforms);
    // Each visible sprite's box, and the whole view (for the state step) after the last.
    let mut drawn = Vec::new();
    for (i, sprite) in sprites.iter().enumerate().take(gpu.sprites) {
        let [_, _, w, h] = sprite.rect;
        if sprite.show && w > 0.0 && h > 0.0 {
            queue.write_buffer(&gpu.boxes, i as u64 * gpu.stride, &sprite_draw(sprite.rect, i as u32));
            drawn.push(i as u64 * gpu.stride);
        }
    }
    let whole = MAX_SPRITES as u64 * gpu.stride;
    queue.write_buffer(&gpu.boxes, whole, &sprite_draw([0.0, 0.0, points[0], points[1]], 0));
    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("sc_plugin_overlay") });
    let mut group = gpu.sim.as_ref().map_or(0, |sim| sim.current);
    if let Some(sim) = gpu.sim.as_mut().filter(|_| stepping) {
        let prev = sim.current;
        let next = 1 - prev;
        // The step reads the current grid (its bind group names it for both state bindings) and
        // writes the other one, which placing, and drawing then read.
        if let (Some(read), Some(view)) = (gpu.groups.get(prev), gpu.grid_views.get(next)) {
            {
                let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("sc_plugin_overlay_step"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view,
                        depth_slice: None,
                        resolve_target: None,
                        ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT), store: wgpu::StoreOp::Store },
                    })],
                    depth_stencil_attachment: None,
                    timestamp_writes: None,
                    occlusion_query_set: None,
                    multiview_mask: None,
                });
                pass.set_pipeline(&sim.pipeline);
                pass.set_bind_group(0, read, &[whole as u32]);
                pass.draw(0..6, 0..1);
            }
        }
        sim.current = next;
        group = next;
    }
    let bind = gpu.groups.get(group)?;
    if place {
        match &gpu.place {
            Place::Compute { pipeline, group, .. } => {
                let mut pass =
                    encoder.begin_compute_pass(&wgpu::ComputePassDescriptor { label: Some("sc_plugin_overlay_place"), timestamp_writes: None });
                pass.set_pipeline(pipeline);
                pass.set_bind_group(0, bind, &[0]);
                pass.set_bind_group(1, group, &[]);
                pass.dispatch_workgroups(gpu.sprites as u32 + 1, 1, 1);
            }
            Place::Render { pipeline, view, .. } => {
                let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("sc_plugin_overlay_place"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view,
                        depth_slice: None,
                        resolve_target: None,
                        ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT), store: wgpu::StoreOp::Store },
                    })],
                    depth_stencil_attachment: None,
                    timestamp_writes: None,
                    occlusion_query_set: None,
                    multiview_mask: None,
                });
                pass.set_pipeline(pipeline);
                pass.set_bind_group(0, bind, &[0]);
                // One triangle covering the target, drawn twice: the sprites' texels, then the
                // idle answer's, so `place` runs for the sprites the manifest declares only.
                let per = PLACE_TEXELS_PER_SPRITE as u32;
                pass.set_scissor_rect(0, 0, gpu.sprites as u32 * per, 1);
                pass.draw(0..3, 0..1);
                pass.set_scissor_rect(shader::PLACE_IDLE_ELEMENT as u32 * per, 0, per, 1);
                pass.draw(0..3, 0..1);
            }
        }
    }
    {
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("sc_plugin_overlay"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: target,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT), store: wgpu::StoreOp::Store },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        pass.set_pipeline(&gpu.draw);
        for offset in drawn {
            pass.set_bind_group(0, bind, &[offset as u32]);
            pass.draw(0..6, 0..1);
        }
    }
    let bytes = ((gpu.sprites + 1) * SPRITE_BYTES) as u64;
    if place {
        match &gpu.place {
            Place::Compute { placed, .. } => encoder.copy_buffer_to_buffer(placed, 0, &gpu.readback, 0, bytes),
            // One row: no row alignment applies, and the texels' bytes are the storage buffer's,
            // the idle answer after the sprites as there.
            Place::Render { texture, .. } => {
                let per = PLACE_TEXELS_PER_SPRITE as u32;
                let mut copy = |from: u32, texels: u32, to: usize| {
                    let mut source = texture.as_image_copy();
                    source.origin.x = from;
                    encoder.copy_texture_to_buffer(
                        source,
                        wgpu::TexelCopyBufferInfo {
                            buffer: &gpu.readback,
                            layout: wgpu::TexelCopyBufferLayout { offset: (to * SPRITE_BYTES) as u64, bytes_per_row: None, rows_per_image: None },
                        },
                        wgpu::Extent3d { width: texels, height: 1, depth_or_array_layers: 1 },
                    );
                };
                copy(0, gpu.sprites as u32 * per, 0);
                copy(shader::PLACE_IDLE_ELEMENT as u32 * per, per, gpu.sprites);
            }
        }
    }
    queue.submit([encoder.finish()]);
    place.then(|| {
        let mapped: Arc<Mutex<Option<bool>>> = Arc::default();
        let flag = mapped.clone();
        gpu.readback.slice(..bytes).map_async(wgpu::MapMode::Read, move |result| {
            *flag.lock().unwrap_or_else(PoisonError::into_inner) = Some(result.is_ok());
        });
        mapped
    })
}

/// The placement read back, once it is, with the answer to `idle_turn` (degrees a second, 0 when
/// the shader has none): `None` while it is still on its way, `Some(None)` when it could not be read.
fn collect(device: &wgpu::Device, gpu: &Gpu, flight: &Arc<Mutex<Option<bool>>>) -> Option<Option<(Vec<Sprite>, f32)>> {
    let _ = device.poll(wgpu::PollType::Poll);
    let done = (*flight.lock().unwrap_or_else(PoisonError::into_inner))?;
    if !done {
        return Some(None);
    }
    let bytes = ((gpu.sprites + 1) * SPRITE_BYTES) as u64;
    let sprites = match gpu.readback.slice(..bytes).get_mapped_range() {
        Ok(view) => {
            let (placed, rest) = view.split_at(gpu.sprites * SPRITE_BYTES);
            let idle = rest.get(..4).and_then(|w| <[u8; 4]>::try_from(w).ok()).map_or(0.0, f32::from_le_bytes);
            Some((sprites_from(placed), idle))
        }
        Err(_) => None,
    };
    gpu.readback.unmap();
    Some(sprites)
}

/// The key of the overlay that is drawn now, once it has loaded, and built.
#[cfg(feature = "cat")]
pub(crate) fn drawing(app: &SolveApp) -> Option<&str> {
    let active = app.plugin_shaders.overlay.active.as_ref().map(|active| active.key.as_str());
    active.or_else(|| crate::cat_simple::drawing(app))
}

/// The view the cat was last drawn over, in window points.
#[cfg(feature = "cat")]
pub(crate) fn cat_view(ctx: &egui::Context) -> Option<egui::Rect> {
    ctx.data(|d| d.get_temp::<egui::Rect>(egui::Id::unique("cat_overlay_view")))
}

/// The first visible sprite, in screen points, from the checked placement.
#[cfg(feature = "cat")]
pub(crate) fn cat_sprite(app: &SolveApp, ctx: &egui::Context) -> Option<egui::Rect> {
    let view = cat_view(ctx)?;
    // The first sprite is the cat; the others are its toys.
    let s = app.plugin_shaders.overlay_input.sprites.first().filter(|s| s.show)?;
    Some(egui::Rect::from_min_size(view.min + egui::vec2(s.rect[0], s.rect[1]), egui::vec2(s.rect[2], s.rect[3])))
}

/// Draws the chosen overlay over the view `rect`, after the view's own picture: call it right
/// after the view's paint callback, before any host UI is painted over the view.
pub(crate) fn paint(app: &mut SolveApp, painter: &egui::Painter, rect: egui::Rect, tokens: &solidcraft_theme::Tokens) {
    #[cfg(feature = "cat")]
    painter.ctx().data_mut(|d| d.insert_temp(egui::Id::unique("cat_overlay_view"), rect));
    #[cfg(test)]
    if let Some(id) = app.plugin_shaders.overlay.stand_in {
        painter.image(id, rect, egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)), solidcraft_theme::Tokens::get().texture_tint);
        return;
    }
    #[cfg(feature = "cat")]
    crate::cat_overlay::report(app, rect);
    // Without compute shaders the app draws the cat itself, and its shader never loads.
    #[cfg(feature = "cat")]
    if crate::cat_overlay::simple(app) && crate::cat_overlay::is_on(app) {
        if app.plugin_shaders.overlay.active.is_some() || app.plugin_shaders.overlay.loading.is_some() {
            retire(app);
        }
        // The app keeps where its panels, bars, and menus are painted, so the cat stays off them.
        solidcraft_ui_kit::overlay_edges::enable(painter.ctx(), None);
        crate::cat_simple::show(app, painter, rect);
        return;
    }
    #[cfg(feature = "cat")]
    crate::cat_simple::stop(app);
    let shader = app.preferences.overlay_shader.clone();
    if shader.is_empty() {
        // Off: nothing runs, and no pointer is read.
        if app.plugin_shaders.overlay.active.is_some() || app.plugin_shaders.overlay.loading.is_some() {
            retire(app);
        }
        return;
    }
    // An overlay is chosen: the host keeps where its panels, bars, and menus are painted from now on.
    solidcraft_ui_kit::overlay_edges::enable(painter.ctx(), None);
    let plugin = shader.split_once('/').map_or(shader.as_str(), |(id, _)| id).to_owned();
    if !crate::plugins::enabled(app, &plugin) {
        // Its plugin was turned off or removed: it stops at once, and what its commands set goes back to 0.
        app.session.plugin_state.shader_values.clear(&plugin);
        retire(app);
        return;
    }
    let state = &mut app.plugin_shaders.overlay;
    if state.failed.as_ref().is_some_and(|failed| *failed != shader) {
        // Another choice: the one that failed may be tried again when it is chosen again.
        state.failed = None;
    }
    if state.failed.as_deref() == Some(shader.as_str()) {
        return;
    }
    let Some(rs) = app.plugin_shaders.render_state().cloned() else { return };
    #[cfg(feature = "cat")]
    if crate::cat_overlay::ours(&shader) && crate::cat_overlay::unsafe_on(&rs.adapter) {
        // Chosen by hand or kept from another graphics card: Preferences says why it stays off.
        retire(app);
        return;
    }
    if solidcraft_viewport_egui::window_device(&rs).lost.is_lost() || crate::gpu::OVERLAY_DEVICE_FAILED.load(std::sync::atomic::Ordering::Acquire) {
        if !app.plugin_shaders.overlay.device_failed {
            log::warn!("cat overlay disabled for this session: device lost or out of memory");
        }
        app.plugin_shaders.overlay.device_failed = true;
    }
    if app.plugin_shaders.overlay.device_failed {
        retire(app);
        return;
    }
    let ctx = painter.ctx().clone();
    if app.plugin_shaders.overlay.active.as_ref().is_some_and(|a| a.key != shader) {
        retire(app);
    }
    // The cat's pictures can come after the page's first frame: no cat until they are here.
    #[cfg(feature = "cat")]
    if crate::cat_overlay::ours(&shader) && !crate::cat_overlay::pictures_here() {
        return;
    }
    if app.plugin_shaders.overlay.active.is_none() {
        if app.plugin_shaders.overlay.loading.as_ref().is_none_or(|(k, _)| *k != shader) {
            let Some(folder) = crate::plugin_shaders::folder_of(app, &shader) else {
                fail(app, &shader, tr!("prefs.background_shader_missing"));
                return;
            };
            let pending: Pending = Arc::default();
            let (slot, repaint, k, limit) = (pending.clone(), ctx.clone(), shader.clone(), rs.device.limits().max_texture_dimension_2d);
            let path = place_path(Caps::of(&rs.adapter));
            let (adapter, device, queue) = (rs.adapter.clone(), rs.device.clone(), rs.queue.clone());
            let load = move || {
                let result = crate::plugin_shaders::load_placed(folder, k.clone(), Default::default(), limit, path).and_then(|loaded| {
                    check(Some(&adapter), &loaded)?;
                    #[cfg(not(target_arch = "wasm32"))]
                    let started = std::time::Instant::now();
                    // Say every 10 s that it is still building, so a long compile is not taken for a hang.
                    #[cfg(not(target_arch = "wasm32"))]
                    let building = {
                        let (done, key) = (Arc::new(std::sync::atomic::AtomicBool::new(false)), k.clone());
                        let watch = done.clone();
                        let _ = crate::worker::spawn("overlay build progress", move || {
                            let mut waited = 0;
                            while !watch.load(std::sync::atomic::Ordering::Relaxed) {
                                std::thread::sleep(std::time::Duration::from_millis(250));
                                waited += 1;
                                if waited % 40 == 0 && !watch.load(std::sync::atomic::Ordering::Relaxed) {
                                    log::info!("overlay {key}: still building its GPU pipelines ({} s)", waited / 4);
                                }
                            }
                        });
                        done
                    };
                    let gpu = build(&device, &queue, &loaded);
                    #[cfg(not(target_arch = "wasm32"))]
                    building.store(true, std::sync::atomic::Ordering::Relaxed);
                    let gpu = gpu?;
                    #[cfg(not(target_arch = "wasm32"))]
                    log::info!("overlay {k}: built in {} ms", started.elapsed().as_millis());
                    Ok((loaded, gpu))
                });
                *slot.lock().unwrap_or_else(PoisonError::into_inner) = Some(result);
                repaint.request_repaint();
            };
            #[cfg(not(target_arch = "wasm32"))]
            let spawned = crate::worker::spawn("overlay shader loader", load);
            // The browser has no threads: the package is read here, in one frame.
            #[cfg(target_arch = "wasm32")]
            let spawned = {
                load();
                Ok::<(), std::io::Error>(())
            };
            // No thread to load it on: the next frame reports it like a shader that failed to load.
            if let Err(e) = spawned {
                *pending.lock().unwrap_or_else(PoisonError::into_inner) = Some(Err(e.to_string()));
                ctx.request_repaint();
            }
            app.plugin_shaders.overlay.loading = Some((shader.clone(), pending));
            return;
        }
        let state = &mut app.plugin_shaders.overlay;
        let done = state.loading.as_ref().and_then(|(_, p)| p.lock().unwrap_or_else(PoisonError::into_inner).take());
        let Some(done) = done else { return };
        state.loading = None;
        match done {
            Ok((loaded, gpu)) => {
                app.plugin_shaders.overlay.active = Some(Active {
                    key: shader.clone(),
                    animated: loaded.animated,
                    shader: loaded.shader,
                    gpu,
                    targets: Slots::default(),
                    in_flight: None,
                    shown: None,
                    pointer_logged: (0.0, None),
                });
                log::info!("overlay {shader}: loaded");
                app.plugin_shaders.overlay_input = crate::plugin_shaders::OverlayInput { key: shader.clone(), ..Default::default() };
            }
            Err(error) => {
                fail(app, &shader, &error);
                return;
            }
        }
    }

    // Last frame's placement, read back: checked as a whole before it is drawn or clicked.
    let collected = app.plugin_shaders.overlay.active.as_mut().and_then(|active| {
        let flight = active.in_flight.as_ref()?;
        let result = collect(&rs.device, &active.gpu, flight)?;
        active.in_flight = None;
        Some(result)
    });
    match collected {
        Some(Some((sprites, idle))) => {
            if let Err(error) = shader::validate_sprites(&sprites) {
                fail(app, &shader, &error.to_string());
                return;
            }
            let visible: Vec<&shader::Sprite> = sprites.iter().filter(|s| s.show).collect();
            if let Some(active) = app.plugin_shaders.overlay.active.as_mut()
                && active.shown != Some(!visible.is_empty())
            {
                active.shown = Some(!visible.is_empty());
                match visible.first() {
                    Some(first) => {
                        let listed = solidcraft_ui_kit::overlay_edges::list(&solidcraft_ui_kit::overlay_edges::edges(&ctx), rect);
                        log::info!(
                            "overlay {shader}: drawing {} sprite(s), the first at {:?} in a {:?} view; edges (kind, view rect): {:?}",
                            visible.len(),
                            first.rect,
                            rect.size(),
                            listed.iter().map(|e| (e.kind, e.rect)).collect::<Vec<_>>()
                        )
                    }
                    None => log::info!("overlay {shader}: placed nothing to show"),
                }
            }
            app.plugin_shaders.overlay_input.sprites = sprites;
            // Only a shader whose manifest asked for the idle turn is ever turned for.
            let asked = app.plugin_shaders.overlay.active.as_ref().is_some_and(|a| a.shader.idle_turn);
            app.plugin_shaders.overlay_input.idle_turn = if asked { crate::idle_turn::clamp_speed(idle) } else { 0.0 };
        }
        Some(None) => {
            fail(app, &shader, "its placement could not be read back");
            return;
        }
        None => {}
    }
    let ppp = ctx.pixels_per_point();
    let max = rs.device.limits().max_texture_dimension_2d;
    let size = [((rect.width() * ppp).round() as u32).clamp(1, max), ((rect.height() * ppp).round() as u32).clamp(1, max)];
    let now = ctx.input(|i| i.time);
    let focused = ctx.input(|i| i.focused);
    let clicks = app.plugin_shaders.overlay_input.clicks;
    let sprites = app.plugin_shaders.overlay_input.sprites.clone();
    // Whether the click target has been riding the pointer (it then takes no clicks).
    let pointer = ctx.input(|i| i.pointer.hover_pos().filter(|p| i.focused && rect.contains(*p))).map(|p| p - rect.min).map(|v| v.to_pos2());
    let target = sprites.iter().find(|s| s.show && s.clicks).map(|s| s.rect);
    #[cfg(feature = "cat")]
    let agent_pointer = if plugin == crate::cat_overlay::ID {
        app.agent.overlay_pointer(app.ui.agent_cursor.show, crate::cat_coat::agent_mode(app), app.now).map(|p| (p - rect.min).to_pos2())
    } else {
        None
    };
    #[cfg(not(feature = "cat"))]
    let agent_pointer: Option<egui::Pos2> = None;
    // Synthetic pointer motion must never look like a person carrying the cat.
    let human_pointer = app.agent.human_pos.filter(|p| focused && rect.contains(*p)).map(|p| (p - rect.min).to_pos2());
    app.plugin_shaders.overlay_input.riding.track(now, human_pointer, if agent_pointer.is_some() { None } else { target });
    #[cfg(feature = "cat")]
    let pointer = if plugin == crate::cat_overlay::ID { agent_pointer.or(human_pointer) } else { pointer };
    let key = (ctx.viewport_id(), app.viewport.scene_slot());
    // The clock a `time` value entry stamps is the one `sc.time` counts, and the plugin's values
    // reach only its own overlay shader (never plugin code).
    app.session.plugin_state.shader_values.set_clock((now % 3600.0) as f32);
    let mut frame_values = crate::plugin_shaders::view_frame_values(app, &ctx, rect);
    frame_values.values = app.session.plugin_state.shader_values.get(&plugin);
    frame_values.pointer = pointer.map_or([-1.0; 2], |p| [p.x * ppp, p.y * ppp]);

    #[cfg(feature = "cat")]
    let energy = crate::cat_signals::effective_energy(app);
    #[cfg(feature = "cat")]
    let coat = crate::cat_coat::themed(app, &plugin);
    #[cfg(not(feature = "cat"))]
    let coat = crate::cat_coat::selected(&app.preferences, &plugin).0;
    let Some(active) = app.plugin_shaders.overlay.active.as_mut() else { return };
    // Once a second while the pointer moves over the view: what the overlay is given and where it
    // put its sprites, so a cat that doesn't follow can be told apart from one that isn't asked to.
    if pointer.is_some() && pointer != active.pointer_logged.1 && now - active.pointer_logged.0 >= 1.0 {
        active.pointer_logged = (now, pointer);
        let first = sprites.iter().find(|s| s.show).map(|s| s.rect);
        #[cfg(feature = "cat")]
        let logged_energy = Some(energy);
        #[cfg(not(feature = "cat"))]
        let logged_energy: Option<f32> = None;
        log::info!("overlay {}: pointer at {:?}, energy {:?}, first sprite at {:?}", active.key, pointer.map(|p| [p.x, p.y]), logged_energy, first);
    }
    // An overlay follows the pointer: it is drawn again while one is on, slower behind another window.
    ctx.request_repaint_after(std::time::Duration::from_millis(if focused { 33 } else { 100 }));
    let time = if active.animated { (now % 3600.0) as f32 } else { 0.0 };
    let settings = crate::plugin_shaders::settings(&app.preferences.shader_settings, &active.key, &active.shader);
    #[cfg(feature = "cat")]
    let settings = {
        let mut values = settings;
        if plugin == crate::cat_overlay::ID {
            values[1] = energy;
        }
        values
    };
    if let Some(buffer) = &active.gpu.binds.palette {
        let bytes: Vec<u8> = crate::cat_coat::palette_bytes(&coat, app.preferences.cat_chonk);
        rs.queue.write_buffer(buffer, 0, &bytes);
    }
    let (step, stepping) = active.gpu.step_values(now);
    let legacy = crate::plugin_shaders::host_uniforms(size, time, ppp, &app.cam, tokens, step, settings);
    frame_values.clicks = clicks;
    frame_values.buttons = held_buttons(&ctx, rect);
    let Ok(uniforms) = frame_values.uniforms(&legacy, ShaderKind::Overlay) else { return };
    for stale in active.targets.take_stale(now, TARGET_KEEP_SECS) {
        rs.renderer.write().free_texture(&stale.id);
    }
    if active.targets.use_at(&key, now).is_none_or(|t| t.size != size) {
        let texture = rs.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("sc_plugin_overlay_target"),
            size: wgpu::Extent3d { width: size[0], height: size[1], depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        let mut renderer = rs.renderer.write();
        let id = match active.targets.remove(&key) {
            Some(old) => {
                renderer.update_egui_texture_from_wgpu_texture(&rs.device, &view, wgpu::FilterMode::Linear, old.id);
                old.id
            }
            None => renderer.register_native_texture(&rs.device, &view, wgpu::FilterMode::Linear),
        };
        active.targets.insert(key, Target { size, view, id }, now);
    }
    let place = active.in_flight.is_none();
    let points = [rect.width(), rect.height()];
    // The coarse depth picture of the model, only for an overlay that asked in its manifest and
    // only while the person's switch is on; else its `sc_depth` stays the 1 by 1 zero picture. The
    // built-in cat is part of the app and looks for holes to jump into: it needs no switch.
    let mut depth = None;
    if active.shader.depth {
        let slot = key.1.unwrap_or(0);
        if let Some(renderer) = rs.renderer.write().callback_resources.get_mut::<solidcraft_viewport_gpu::view::Renderer>() {
            if app.preferences.overlay_depth || own_cat(&plugin) {
                renderer.request_depth_picture(slot, shader::depth_size(points, max));
                depth = renderer.depth_picture(slot).map(|(view, _)| view);
            } else {
                renderer.drop_depth_picture(slot);
            }
        }
    }
    active.gpu.set_depth(&rs.device, depth);
    let Some(target) = active.targets.use_at(&key, now) else { return };
    let id = target.id;
    let flight = frame(&rs.device, &rs.queue, &mut active.gpu, &target.view, &uniforms, &sprites, points, stepping, place);
    if flight.is_some() {
        active.in_flight = flight;
    }
    painter.image(id, rect, egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)), solidcraft_theme::Tokens::get().texture_tint);
    // The same picture is drawn again, clipped to the frames, and bands of the panels, bars, and menus
    // painted after this (`overlay_edges::record`): it is shaded once, here.
    solidcraft_ui_kit::overlay_edges::enable(&ctx, Some(solidcraft_ui_kit::overlay_edges::Band { texture: id, view: rect }));
}

/// Turns the overlay off for this choice, with one line in the status bar, and drops its click target.
fn fail(app: &mut SolveApp, key: &str, error: &str) {
    if error.to_ascii_lowercase().contains("out of memory") {
        app.plugin_shaders.overlay.device_failed = true;
        log::warn!("cat overlay disabled for this session: {error}");
    }
    retire(app);
    app.plugin_shaders.overlay.failed = Some(key.to_owned());
    let message = format!("{} {}: {error}", solidcraft_ui_text::tr(FAILED), crate::plugin_shaders::shown(key));
    log::warn!("{message}");
    app.set_status(message, true);
}

/// After [`paint`]: an overlay that drew slower than [`SLOW_FRAME`] for [`SLOW_FRAMES`] frames
/// running is turned off, and the person is told why, so a costly overlay can't make the app crawl.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn guard(app: &mut SolveApp, took: std::time::Duration) {
    let state = &mut app.plugin_shaders.overlay;
    let Some(key) = state.active.as_ref().map(|a| a.key.clone()) else {
        state.slow = 0;
        return;
    };
    if took <= SLOW_FRAME {
        state.slow = 0;
        return;
    }
    state.slow += 1;
    log::warn!("overlay {key}: a frame took {} ms", took.as_millis());
    if state.slow >= SLOW_FRAMES {
        state.slow = 0;
        let ms = took.as_millis().to_string();
        let error = tr!("prefs.overlay_shader_slow", ms = &ms);
        fail(app, &key, &error);
    }
}

/// Drops the overlay, drawn, or loading, its pictures, and its click target.
fn retire(app: &mut SolveApp) {
    let state = &mut app.plugin_shaders.overlay;
    state.loading = None;
    if let Some(mut active) = state.active.take() {
        let targets = active.targets.take_all();
        if let (false, Some(rs)) = (targets.is_empty(), app.plugin_shaders.render_state()) {
            let mut renderer = rs.renderer.write();
            for target in targets {
                renderer.free_texture(&target.id);
            }
        }
    }
    app.plugin_shaders.overlay_input = crate::plugin_shaders::OverlayInput::default();
}

/// Drops `plugin`'s overlay, drawn, or loading, so it is read again from its folder when next chosen.
pub(crate) fn forget(app: &mut SolveApp, plugin: &str) {
    let owns = |key: &str| key.split_once('/').is_some_and(|(id, _)| id == plugin);
    let state = &app.plugin_shaders.overlay;
    if state.active.as_ref().is_some_and(|a| owns(&a.key)) || state.loading.as_ref().is_some_and(|(key, _)| owns(key)) {
        retire(app);
    }
}

/// Whether the cat overlay is loaded and drawing, rather than merely selected.
#[cfg(feature = "cat")]
pub(crate) fn cat_ready(app: &SolveApp) -> bool {
    crate::cat_overlay::is_on(app)
        && app.plugin_shaders.overlay.active.as_ref().is_some_and(|a| a.key == crate::cat_overlay::ANIMATED || a.key == crate::cat_overlay::STILL)
}

/// Primary held over the view, independent of the click counter.
fn held_buttons(ctx: &egui::Context, rect: egui::Rect) -> u32 {
    u32::from(ctx.input(|i| i.focused && i.pointer.primary_down() && i.pointer.hover_pos().is_some_and(|p| rect.contains(p))))
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;

    /// One 30 × 40 point sprite at (10, 20), the click target, drawn opaque red.
    #[cfg(feature = "cat")]
    #[test]
    fn cat_preview_redraws_for_chonk_and_coat() {
        use crate::cat_coat::{Coat, palette_bytes};
        let ctx = egui::Context::default();
        let mut pace = Pace::default();
        // Whether slot 0 is drawn in the next two frames: a second change in a row waits for one.
        let mut draws = |palette: &[u8]| {
            let mut drawn = false;
            for _ in 0..2 {
                let mut out = ctx.run_ui(Default::default(), |ui| drawn |= pace.draws(ui.ctx(), 0, palette));
                out.textures_delta.clear();
            }
            drawn
        };
        let original = palette_bytes(&Coat::default(), 0.3);
        assert!(draws(&original));
        assert!(!draws(&original));
        assert!(draws(&palette_bytes(&Coat::default(), 1.0)));
        for name in ["tabby", "persian", "scottish-fold"] {
            assert!(draws(&palette_bytes(&Coat::selected(name, "").unwrap(), 0.3)), "{name}");
        }
    }

    /// While a size is dragged every picture changes in every frame: each slot gets its turn, one a
    /// frame, a step of the pipeline takes a frame of its own, and at rest no frame is asked for.
    #[cfg(feature = "cat")]
    #[test]
    fn still_cats_take_turns_one_a_frame() {
        let ctx = egui::Context::default();
        let mut pace = Pace::default();
        let mut frame = |palette: u8, step: bool| {
            let mut drawn = Vec::new();
            let mut out = ctx.run_ui(Default::default(), |ui| {
                if step {
                    assert!(pace.step(ui.ctx()) && !pace.step(ui.ctx()), "one step a frame");
                }
                drawn = (1..=6).filter(|slot| pace.draws(ui.ctx(), *slot, &[palette])).collect();
            });
            out.textures_delta.clear();
            let asks = out.viewport_output.get(&egui::ViewportId::ROOT).is_some_and(|v| v.repaint_delay.is_zero());
            (drawn, asks)
        };
        assert_eq!(frame(0, true), (vec![], true), "the frame went to the pipeline");
        let mut turns = std::collections::BTreeMap::new();
        for palette in 1..=28 {
            let (drawn, asks) = frame(palette, false);
            assert!(drawn.len() <= 1 && asks, "{drawn:?}");
            for slot in drawn {
                *turns.entry(slot).or_insert(0) += 1;
            }
        }
        assert_eq!(turns.into_iter().collect::<Vec<_>>(), (1..=6).map(|slot| (slot, 4)).collect::<Vec<_>>());
        for _ in 0..8 {
            frame(28, false);
        }
        assert_eq!(frame(28, false), (vec![], false), "at rest");
    }

    /// The still cat's pipeline is made in a few steps, two when the running cat has the pictures.
    #[cfg(feature = "cat")]
    #[test]
    fn the_still_cat_is_made_in_steps_and_takes_the_running_cats_pictures() {
        let Some((adapter, device, queue)) = crate::gpu::offscreen_device() else { return };
        if device.limits().max_texture_dimension_2d < 4455 {
            return;
        }
        crate::cat_overlay::register();
        let folder = crate::builtin_plugins::folder(crate::cat_overlay::ID);
        let steps = |shared: Option<Shared>| {
            let mut making = Making::new(folder.clone(), device.limits().max_texture_dimension_2d, place_path(Caps::of(&adapter)), shared);
            (1..=10).find_map(|step| making.step(&device, &queue).unwrap().map(|gpu| (step, gpu))).unwrap()
        };
        let (alone, gpu) = steps(None);
        assert_eq!(alone, 6, "shader, atlas read and uploaded, mask read and uploaded, pipelines");
        let views: Vec<_> = std::iter::once(&gpu.binds.atlas).chain(&gpu.binds.mask).cloned().collect();
        let shared = |atlas: &str| Some(Shared { atlas: Some(atlas.into()), mask: Some("cat-mask.png".into()), views: views.clone() });
        let (with_the_cat, again) = steps(shared("cat-atlas.png"));
        assert_eq!(with_the_cat, 2, "shader, pipelines");
        assert!(again.binds.atlas == gpu.binds.atlas && again.binds.mask == gpu.binds.mask, "the same pictures, not copies");
        assert_eq!(steps(shared("another.png")).0, 6, "another cat's pictures are not taken");
    }

    const DOT: &str = "fn place(i: u32) -> ScSprite { return ScSprite(vec4<f32>(10.0, 20.0, 30.0, 40.0), 1u, 1u); }
fn overlay(px: ScSpritePixel) -> vec4<f32> { return vec4<f32>(1.0, 0.0, 0.0, 1.0); }
";

    fn loaded(source: &str) -> Loaded {
        loaded_asking(source, false, PlacePath::Compute)
    }

    fn loaded_by(source: &str, place: PlacePath) -> Loaded {
        loaded_asking(source, false, place)
    }

    fn loaded_asking(source: &str, depth: bool, place: PlacePath) -> Loaded {
        let shader: shader::Shader = serde_json::from_value(
            serde_json::json!({"id": "dot", "name": "Dot", "kind": "overlay", "source": "dot.wgsl", "sprites": 1, "depth": depth}),
        )
        .unwrap();
        let compiled = shader::compile_placed(&shader, source, place).unwrap();
        Loaded {
            wgsl: compiled.wgsl,
            animated: false,
            kind: ShaderKind::Overlay,
            shader,
            textures: Vec::new(),
            notes: Vec::new(),
            state: None,
            place,
        }
    }

    /// A 64 × 64 pixel picture, as the view's overlay target is made.
    fn target(device: &wgpu::Device) -> wgpu::Texture {
        target_sized(device, [64, 64])
    }

    fn target_sized(device: &wgpu::Device, [width, height]: [u32; 2]) -> wgpu::Texture {
        device.create_texture(&wgpu::TextureDescriptor {
            label: Some("test overlay target"),
            size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        })
    }

    fn pixels(device: &wgpu::Device, queue: &wgpu::Queue, texture: &wgpu::Texture) -> Vec<u8> {
        pixels_rows(device, queue, texture).0
    }

    /// The picture's bytes, with the bytes per row they are laid out at.
    fn pixels_rows(device: &wgpu::Device, queue: &wgpu::Queue, texture: &wgpu::Texture) -> (Vec<u8>, usize) {
        let (width, height) = (texture.width(), texture.height());
        let row = (width * 4).div_ceil(256) * 256;
        let buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("test overlay pixels"),
            size: u64::from(row * height),
            usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        encoder.copy_texture_to_buffer(
            texture.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &buffer,
                layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(row), rows_per_image: Some(height) },
            },
            wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
        );
        queue.submit([encoder.finish()]);
        buffer.slice(..).map_async(wgpu::MapMode::Read, |_| {});
        device.poll(wgpu::PollType::Wait { submission_index: None, timeout: Some(std::time::Duration::from_secs(30)) }).unwrap();
        let out = buffer.slice(..).get_mapped_range().unwrap().to_vec();
        buffer.unmap();
        (out, row as usize)
    }

    fn uniforms() -> Vec<u8> {
        uniforms_at([64, 64], 1.0)
    }

    /// The host's values for a view of `size` pixels at `ppp` pixels per point.
    fn uniforms_at(size: [u32; 2], ppp: f32) -> Vec<u8> {
        let tokens = solidcraft_theme::Tokens::get();
        let legacy = crate::plugin_shaders::host_uniforms(
            size,
            0.0,
            ppp,
            &solidcraft_viewport::Camera::default(),
            &tokens,
            (0.0, [0.0, 0.0]),
            [0.0; shader::MAX_SETTINGS],
        );
        shader::FrameValues { pointer: [-1.0; 2], clicks: 0, reduced_motion: false, ..Default::default() }
            .uniforms(&legacy, ShaderKind::Overlay)
            .unwrap()
    }

    /// The host's values as `uniforms` has them, with the plugin's `values` after the edges.
    fn uniforms_valued(values: [f32; shader::MAX_VALUES]) -> Vec<u8> {
        let tokens = solidcraft_theme::Tokens::get();
        let legacy = crate::plugin_shaders::host_uniforms(
            [64, 64],
            0.0,
            1.0,
            &solidcraft_viewport::Camera::default(),
            &tokens,
            (0.0, [0.0, 0.0]),
            [0.0; shader::MAX_SETTINGS],
        );
        shader::FrameValues { pointer: [-1.0; 2], values, ..Default::default() }.uniforms(&legacy, ShaderKind::Overlay).unwrap()
    }

    /// The placement's readback, once it lands. The tests share one device, so another test's
    /// poll may run this one's callback: poll until the flag is set, not once.
    fn wait(device: &wgpu::Device, gpu: &Gpu, flight: &Arc<Mutex<Option<bool>>>) -> Option<Vec<Sprite>> {
        for _ in 0..200 {
            // Long: without a graphics card, and with other tests drawing on the same device, a
            // large view's frame can take over half a minute.
            device.poll(wgpu::PollType::Wait { submission_index: None, timeout: Some(std::time::Duration::from_secs(300)) }).unwrap();
            if let Some(read) = collect(device, gpu, flight) {
                return read.map(|(sprites, _)| sprites);
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        panic!("the placement was never read back");
    }

    /// The placement runs on the GPU and is read back a frame later; nothing is drawn until it is,
    /// then the sprite is drawn in its box and nowhere else.
    #[test]
    fn an_overlay_is_placed_read_back_and_drawn_in_its_box_only() {
        let Some((_, device, queue)) = crate::gpu::offscreen_device() else { return };
        let mut gpu = build(&device, &queue, &loaded(DOT)).unwrap();
        let texture = target(&device);
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        let flight = frame(&device, &queue, &mut gpu, &view, &uniforms(), &[], [64.0, 64.0], false, true).expect("a placement started");
        let placed = wait(&device, &gpu, &flight).unwrap();
        assert_eq!(placed, vec![Sprite { rect: [10.0, 20.0, 30.0, 40.0], show: true, clicks: true }]);
        assert!(shader::validate_sprites(&placed).is_ok());
        let before = pixels(&device, &queue, &texture);
        assert!(before.iter().all(|&b| b == 0), "the first frame has no checked placement to draw");
        assert!(frame(&device, &queue, &mut gpu, &view, &uniforms(), &placed, [64.0, 64.0], false, false).is_none());
        let after = pixels(&device, &queue, &texture);
        let at = |x: usize, y: usize| after[y * 256 + x * 4..y * 256 + x * 4 + 4].to_vec();
        assert_eq!(at(20, 30), vec![255, 0, 0, 255], "inside the box");
        assert_eq!(at(39, 59), vec![255, 0, 0, 255], "its last pixel");
        assert_eq!(at(5, 5), vec![0, 0, 0, 0], "outside it");
        assert_eq!(at(40, 30), vec![0, 0, 0, 0], "just right of it");
        assert_eq!(at(20, 60), vec![0, 0, 0, 0], "just below it");
    }

    /// `idle_turn` is evaluated with the placement and read back with it, a frame late; a shader
    /// that does not ask has its answer read as 0.
    #[test]
    fn the_idle_turn_answer_is_read_back_with_the_placement() {
        let Some((_, device, queue)) = crate::gpu::offscreen_device() else { return };
        let source = format!("{DOT}\nfn idle_turn() -> f32 {{ return 20.0; }}");
        for (path, asked, expected) in
            [(PlacePath::Compute, true, 20.0_f32), (PlacePath::Compute, false, 0.0), (PlacePath::Render, true, 20.0), (PlacePath::Render, false, 0.0)]
        {
            let mut loaded = loaded_by(&source, path);
            loaded.shader.idle_turn = asked;
            loaded.wgsl = shader::compile_placed(&loaded.shader, &source, path).unwrap().wgsl;
            let mut gpu = build(&device, &queue, &loaded).unwrap();
            let texture = target(&device);
            let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
            let flight = frame(&device, &queue, &mut gpu, &view, &uniforms(), &[], [64.0, 64.0], false, true).expect("a placement started");
            let mut read = None;
            for _ in 0..200 {
                device.poll(wgpu::PollType::Wait { submission_index: None, timeout: Some(std::time::Duration::from_secs(30)) }).unwrap();
                read = collect(&device, &gpu, &flight);
                if read.is_some() {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
            let (sprites, idle) = read.expect("read back").expect("readable");
            assert_eq!(sprites.len(), 1, "the idle answer is not a sprite");
            assert_eq!(idle, expected);
        }
    }

    /// `sc_value(i)` is the plugin's i-th value on the GPU: the shader places its sprite by two of them,
    /// and reads 0 for a place past the sixteenth.
    #[test]
    fn plugin_overlay_reads_its_values_in_declared_order() {
        let Some((_, device, queue)) = crate::gpu::offscreen_device() else { return };
        let source = DOT.replace(
            "vec4<f32>(10.0, 20.0, 30.0, 40.0)",
            "vec4<f32>(sc_value(0u), sc_value(15u) + sc_value(1u), 30.0 + sc_value(16u), 40.0 + sc_value(99u))",
        );
        let mut gpu = build(&device, &queue, &loaded(&source)).unwrap();
        let texture = target(&device);
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        for (values, expect) in [
            ([0.0; shader::MAX_VALUES], [0.0, 0.0, 30.0, 40.0]),
            ([5.0, 6.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.5], [5.0, 6.5, 30.0, 40.0]),
            ([1.0e9, -1.0e9, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0], [1.0e6, -1.0e6, 30.0, 40.0]),
            ([f32::NAN, f32::INFINITY, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0], [0.0, 0.0, 30.0, 40.0]),
        ] {
            let flight =
                frame(&device, &queue, &mut gpu, &view, &uniforms_valued(values), &[], [64.0, 64.0], false, true).expect("a placement started");
            let placed = wait(&device, &gpu, &flight).unwrap();
            assert_eq!(placed.len(), 1);
            assert_eq!(placed[0].rect, expect, "{values:?}");
        }
    }

    #[test]
    #[allow(clippy::print_stderr)]
    fn overlay_atlas_samples_inside_its_box() {
        let Some((_, device, queue)) = crate::gpu::offscreen_device() else { return };
        let source = DOT.replace("vec4<f32>(1.0, 0.0, 0.0, 1.0)", "sc_atlas_sample(vec4<f32>(0.0, 0.0, 1.0, 1.0), px.uv)");
        let mut loaded = loaded(&source);
        loaded.textures.push(vec![([1, 1], vec![255, 0, 0, 128])]);
        let mut gpu = build(&device, &queue, &loaded).unwrap();
        let texture = target(&device);
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        let placed = vec![Sprite { rect: [10.0, 20.0, 30.0, 40.0], show: true, clicks: true }];
        frame(&device, &queue, &mut gpu, &view, &uniforms(), &placed, [64.0, 64.0], false, false);
        let bytes = pixels(&device, &queue, &texture);
        assert_eq!(&bytes[30 * 256 + 20 * 4..30 * 256 + 20 * 4 + 4], &[128, 0, 0, 128]);
        assert_eq!(&bytes[5 * 256 + 5 * 4..5 * 256 + 5 * 4 + 4], &[0; 4]);
        eprintln!("overlay atlas GPU readback verified");
    }

    /// The render path (no compute, no storage buffers) places, reads back, and draws what the
    /// compute path does, for the same WGSL.
    #[test]
    fn the_render_path_places_and_draws_like_the_compute_path() {
        let Some((_, device, queue)) = crate::gpu::offscreen_device() else { return };
        let mut by_path = Vec::new();
        for path in [PlacePath::Compute, PlacePath::Render] {
            let mut gpu = build(&device, &queue, &loaded_by(DOT, path)).unwrap();
            let texture = target(&device);
            let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
            let flight = frame(&device, &queue, &mut gpu, &view, &uniforms(), &[], [64.0, 64.0], false, true).expect("a placement started");
            let placed = wait(&device, &gpu, &flight).unwrap();
            assert_eq!(placed, vec![Sprite { rect: [10.0, 20.0, 30.0, 40.0], show: true, clicks: true }], "{path:?}");
            frame(&device, &queue, &mut gpu, &view, &uniforms(), &placed, [64.0, 64.0], false, false);
            by_path.push(pixels(&device, &queue, &texture));
        }
        assert_eq!(by_path[0], by_path[1], "the same picture");
    }

    #[test]
    fn the_placement_path_follows_the_adapter() {
        let caps = |compute, storage_buffers| Caps { compute, storage_buffers, place_target: true };
        assert_eq!(place_path(caps(true, 8)), PlacePath::Compute, "desktop keeps compute");
        assert_eq!(place_path(caps(false, 0)), PlacePath::Render, "WebGL2");
        assert_eq!(place_path(caps(false, 8)), PlacePath::Render, "storage buffers alone are not enough");
        assert_eq!(place_path(caps(true, 0)), PlacePath::Render, "compute with nothing to write to");
    }

    #[test]
    fn a_graphics_card_is_refused_only_for_what_its_path_needs() {
        let all = Caps { compute: true, storage_buffers: 8, place_target: true };
        let gl = Caps { compute: false, storage_buffers: 0, place_target: true };
        let (compute, render) = (loaded(DOT), loaded_by(DOT, PlacePath::Render));
        assert!(check_caps(Some(all), &compute).is_ok() && check_caps(Some(gl), &render).is_ok() && check_caps(None, &render).is_ok());
        assert!(check_caps(Some(gl), &compute).unwrap_err().contains("compute"));
        assert!(check_caps(Some(Caps { place_target: false, ..gl }), &render).unwrap_err().contains("32-bit"));
    }

    /// `sc_depth` is the zero picture until the host gives one, and again when it takes it back
    /// (the switch off); a given picture is what the shader reads.
    #[test]
    fn sc_depth_is_zero_until_the_host_gives_a_picture() {
        let Some((_, device, queue)) = crate::gpu::offscreen_device() else { return };
        let source = DOT.replace("vec4<f32>(1.0, 0.0, 0.0, 1.0)", "vec4<f32>(textureLoad(sc_depth, vec2<i32>(0, 0), 0).r, 0.0, 0.0, 1.0)");
        let mut gpu = build(&device, &queue, &loaded_asking(&source, true, PlacePath::Compute)).unwrap();
        let texture = target(&device);
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        let placed = vec![Sprite { rect: [10.0, 20.0, 30.0, 40.0], show: true, clicks: true }];
        let red = |device: &wgpu::Device, queue: &wgpu::Queue| {
            let bytes = pixels(device, queue, &texture);
            bytes[30 * 256 + 20 * 4]
        };
        frame(&device, &queue, &mut gpu, &view, &uniforms(), &placed, [64.0, 64.0], false, false);
        assert_eq!(red(&device, &queue), 0, "no picture yet: zero");
        let picture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("test depth picture"),
            size: wgpu::Extent3d { width: 1, height: 1, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::R8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        queue.write_texture(
            picture.as_image_copy(),
            &[255],
            wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(1), rows_per_image: Some(1) },
            wgpu::Extent3d { width: 1, height: 1, depth_or_array_layers: 1 },
        );
        gpu.set_depth(&device, Some(picture.create_view(&wgpu::TextureViewDescriptor::default())));
        frame(&device, &queue, &mut gpu, &view, &uniforms(), &placed, [64.0, 64.0], false, false);
        assert_eq!(red(&device, &queue), 255, "the host's picture");
        gpu.set_depth(&device, None);
        frame(&device, &queue, &mut gpu, &view, &uniforms(), &placed, [64.0, 64.0], false, false);
        assert_eq!(red(&device, &queue), 0, "the switch off: zero again");
    }

    /// A box past the limits is refused as a whole, so it is neither drawn nor clicked.
    #[test]
    fn an_oversized_placement_is_refused() {
        let Some((_, device, queue)) = crate::gpu::offscreen_device() else { return };
        let wide = DOT.replace("30.0, 40.0", "300.0, 40.0");
        let mut gpu = build(&device, &queue, &loaded(&wide)).unwrap();
        let texture = target(&device);
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        let flight = frame(&device, &queue, &mut gpu, &view, &uniforms(), &[], [64.0, 64.0], false, true).unwrap();
        let placed = wait(&device, &gpu, &flight).unwrap();
        assert!(shader::validate_sprites(&placed).is_err());
    }

    /// The shipped cat only ever places what the host accepts ([`shader::validate_sprites`]): with the
    /// yarn ball out, wherever the pointer is, even dragging it. A frame with both the
    /// cat and the ball as click targets once turned the whole overlay off.
    #[cfg(feature = "solidcat")]
    #[test]
    fn the_shipped_cat_places_only_what_the_host_accepts() {
        let Some((_, device, queue)) = crate::gpu::offscreen_device() else { return };
        crate::cat_overlay::register();
        let folder = crate::builtin_plugins::folder(crate::cat_overlay::ID);
        let key = crate::cat_overlay::ANIMATED.to_owned();
        let loaded = crate::plugin_shaders::load(folder, key, Default::default(), 8192).unwrap();
        let grid = loaded.state.expect("the cat keeps a state grid");
        let mut gpu = build(&device, &queue, &loaded).unwrap();
        let size = [800, 600];
        let texture = target_sized(&device, size);
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        let tokens = solidcraft_theme::Tokens::get();
        let (mut most, mut ball_was_target) = (0, false);
        for step in 0..360_u16 {
            let time = f32::from(step) / 30.0;
            let legacy = crate::plugin_shaders::host_uniforms(
                size,
                time,
                1.0,
                &solidcraft_viewport::Camera::default(),
                &tokens,
                (f32::from(step), [grid[0] as f32, grid[1] as f32]),
                [0.66, 1.0, 0.0, 0.0],
            );
            let mut values = [-1.0; shader::MAX_VALUES];
            values[12] = 0.0;
            values[13] = 12.0;
            values[14] = crate::cat_signals::YARN as f32;
            values[15] = 0.0;
            // Away from the ball, next on it where it lies, and last holding it.
            let (pointer, buttons) = match step {
                0..180 => ([200.0, 300.0], 0),
                180..240 => ([400.0, 590.0], 0),
                _ => ([400.0, 590.0 - f32::from(step - 240)], 1),
            };
            let bytes = shader::FrameValues { pointer, buttons, values, ..Default::default() }.uniforms(&legacy, ShaderKind::Overlay).unwrap();
            let flight = frame(&device, &queue, &mut gpu, &view, &bytes, &[], [800.0, 600.0], true, true).expect("a placement started");
            let placed = wait(&device, &gpu, &flight).unwrap();
            assert!(shader::validate_sprites(&placed).is_ok(), "frame {step}: {placed:?}");
            most = most.max(placed.iter().filter(|s| s.show).count());
            ball_was_target |= placed.get(3).is_some_and(|ball| ball.show && ball.clicks);
        }
        assert!(most >= 2, "the cat and the ball are both out");
        assert!(ball_was_target, "the ball takes the pointer when it is on it");
    }

    /// Sprite boxes are in points: after the view is resized, or moves to a screen with another
    /// scale, the sprite covers the same points, so it stays where the shader put it.
    #[test]
    fn a_sprite_keeps_its_point_position_through_a_resize_and_a_scale_change() {
        let Some((_, device, queue)) = crate::gpu::offscreen_device() else { return };
        let mut gpu = build(&device, &queue, &loaded(DOT)).unwrap();
        let placed = vec![Sprite { rect: [10.0, 20.0, 30.0, 40.0], show: true, clicks: true }];
        // (picture size in pixels, pixels per point): the first view, a wider one, then the same
        // view on a screen at 200 %.
        for (size, ppp) in [([64, 64], 1.0), ([96, 80], 1.0), ([128, 128], 2.0)] {
            let texture = target_sized(&device, size);
            let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
            let points = [size[0] as f32 / ppp, size[1] as f32 / ppp];
            assert!(frame(&device, &queue, &mut gpu, &view, &uniforms_at(size, ppp), &placed, points, false, false).is_none());
            let (bytes, row) = pixels_rows(&device, &queue, &texture);
            // The colour at a point, sampled at the middle of that point's pixels.
            let at = |x: f32, y: f32| {
                let (px, py) = (((x + 0.5) * ppp) as usize, ((y + 0.5) * ppp) as usize);
                bytes[py * row + px * 4..py * row + px * 4 + 4].to_vec()
            };
            assert_eq!(at(10.0, 20.0), vec![255, 0, 0, 255], "{size:?} at {ppp}: the box's first point");
            assert_eq!(at(39.0, 59.0), vec![255, 0, 0, 255], "{size:?} at {ppp}: its last point");
            assert_eq!(at(9.0, 30.0), vec![0, 0, 0, 0], "{size:?} at {ppp}: just left of it");
            assert_eq!(at(40.0, 30.0), vec![0, 0, 0, 0], "{size:?} at {ppp}: just right of it");
            assert_eq!(at(20.0, 60.0), vec![0, 0, 0, 0], "{size:?} at {ppp}: just below it");
        }
    }

    #[test]
    fn a_placement_readback_reads_each_sprite_and_its_flags() {
        let mut bytes = Vec::new();
        for (rect, show, clicks) in [([1.0_f32, 2.0, 3.0, 4.0], 1_u32, 0_u32), ([5.0, 6.0, 7.0, 8.0], 0, 7)] {
            for v in rect {
                bytes.extend(v.to_le_bytes());
            }
            bytes.extend(show.to_le_bytes());
            bytes.extend(clicks.to_le_bytes());
            bytes.extend([0; 8]);
        }
        assert_eq!(
            sprites_from(&bytes),
            vec![Sprite { rect: [1.0, 2.0, 3.0, 4.0], show: true, clicks: false }, Sprite { rect: [5.0, 6.0, 7.0, 8.0], show: false, clicks: true }]
        );
        assert_eq!(&sprite_draw([1.0, 2.0, 3.0, 4.0], 2)[16..20], &2_u32.to_le_bytes());
    }

    /// A value entry in a menu or on the ribbon sets its value at once: no dialog, no edit, no
    /// changed design, and nothing in undo; a plugin turned off is not run.
    #[test]
    fn plugin_overlay_value_entry_sets_its_value_without_opening_anything() {
        let mut h = crate::scenario::Harness::new();
        let root = h.dir.join("value-plugins");
        let dir = root.join("cat");
        std::fs::create_dir_all(&dir).unwrap();
        let manifest = serde_json::json!({"id":"cat","name":"Cat","version":"1.0.0","capabilities":["shaders@0.3"],
            "shaders":[{"id":"cat","name":"Cat","kind":"overlay","source":"cat.wgsl","sprites":1}],
            "values":[{"id":"treats"}],
            "entries":[{"name":"treat","kind":"value","label":"Give a treat","value":"treats","op":"add","by":2,
                "slots":[{"kind":"menu","name":"Cat"}]}]});
        std::fs::write(dir.join("plugin.json"), serde_json::to_vec(&manifest).unwrap()).unwrap();
        std::fs::write(dir.join("cat.wgsl"), DOT).unwrap();
        h.app.session.plugin_state.plugins_dir = Some(root);
        crate::plugin_menu::refresh(&mut h.app);
        let p = h.app.plugin_menu.listed.iter().position(|p| p.id == "cat").expect("the plugin is listed");
        let plugin = h.app.plugin_menu.listed[p].clone();
        assert!(plugin.value_entries.contains("treat"));
        let e = plugin.entries.iter().position(|entry| entry.name == "treat").expect("its value entry is listed as an entry");
        assert_eq!(plugin.entries[e].effect, solidcraft_engine::plugin::Effect::Read);
        let before = (h.app.session.undo.len(), h.app.session.revision, h.app.session.is_dirty());
        let values = |h: &crate::scenario::Harness| h.app.session.plugin_state.shader_values.get("cat");

        crate::plugin_menu::open_entry(&mut h.app, p, e);
        crate::plugin_menu::open_entry(&mut h.app, p, e);
        assert_eq!(values(&h)[0], 4.0);
        assert!(h.app.plugin_menu.dialogs.is_empty() && h.app.dialog.is_none(), "nothing opens");
        assert_eq!((h.app.session.undo.len(), h.app.session.revision, h.app.session.is_dirty()), before, "it is not an edit");
        // The shader's own frame reads them; another plugin's reads 0.
        assert_eq!(h.app.session.plugin_state.shader_values.get("dog"), [0.0; shader::MAX_VALUES]);

        // Turned off, the entry does nothing; its values go back to 0 when it is turned on again.
        h.app.preferences.disabled_plugins.insert("cat".into());
        crate::plugin_menu::open_entry(&mut h.app, p, e);
        assert_eq!(values(&h)[0], 4.0);
        h.app.session.plugin_state.shader_values.clear("cat");
        h.app.preferences.disabled_plugins.remove("cat");
        assert_eq!(values(&h), [0.0; shader::MAX_VALUES]);
    }

    /// With no overlay chosen nothing is loaded, drawn, or kept, and no click target is offered.
    #[test]
    fn no_overlay_chosen_runs_nothing() {
        let mut h = crate::scenario::Harness::new();
        h.app.preferences.overlay_shader.clear();
        h.frames(2);
        let state = &h.app.plugin_shaders.overlay;
        assert!(state.active.is_none() && state.loading.is_none() && state.failed.is_none());
        assert!(h.app.plugin_shaders.overlay_input.sprites.is_empty());
    }

    /// Every shape drawn, in the order it is drawn, nested lists opened.
    fn drawn(shapes: &[egui::epaint::ClippedShape]) -> Vec<egui::Shape> {
        fn walk(shape: &egui::Shape, out: &mut Vec<egui::Shape>) {
            match shape {
                egui::Shape::Vec(inner) => inner.iter().for_each(|s| walk(s, out)),
                other => out.push(other.clone()),
            }
        }
        let mut out = Vec::new();
        shapes.iter().for_each(|c| walk(&c.shape, &mut out));
        out
    }

    /// The colours a shape strokes or fills with.
    fn colours(shape: &egui::Shape) -> Vec<egui::Color32> {
        match shape {
            egui::Shape::LineSegment { stroke, .. } => vec![stroke.color],
            egui::Shape::Path(p) => match p.stroke.color {
                egui::epaint::ColorMode::Solid(c) => vec![c, p.fill],
                _ => vec![p.fill],
            },
            egui::Shape::Circle(c) => vec![c.stroke.color, c.fill],
            egui::Shape::Ellipse(e) => vec![e.stroke.color, e.fill],
            egui::Shape::Rect(r) => vec![r.stroke.color, r.fill],
            egui::Shape::Mesh(m) => m.vertices.first().map(|v| v.color).into_iter().collect(),
            _ => Vec::new(),
        }
    }

    const STAND_IN: egui::TextureId = egui::TextureId::User(0x0e7a);

    /// Where the stand-in overlay picture is among `shapes`, and where the first shape in one of
    /// `wanted` colours is: the overlay must come first, so the host's shape is drawn over it.
    fn order(h: &crate::scenario::Harness, wanted: &[egui::Color32]) -> (usize, usize) {
        let shapes = drawn(&h.shapes);
        let overlay = shapes.iter().position(|s| s.texture_id() == STAND_IN).expect("the overlay picture is drawn");
        let host = shapes.iter().position(|s| colours(s).iter().any(|c| wanted.contains(c))).expect("the host's shape is drawn");
        (overlay, host)
    }

    /// The Move gizmo is drawn over a view overlay, as all host UI is: the overlay is painted
    /// right after the 3D view, before anything the host draws on top of it.
    #[test]
    fn a_gizmo_is_drawn_over_the_view_overlay() {
        let mut h = crate::scenario::Harness::new();
        h.app.home.open = false;
        h.app.plugin_shaders.overlay.stand_in = Some(STAND_IN);
        h.app.run("solid.box", serde_json::json!({"length": 20, "width": 30, "height": 10})).unwrap();
        h.app.start("solid.move");
        h.app.dialog.as_mut().unwrap().inputs[0].items = vec![solidcraft_engine::Sel::Body { name: "Body1".into() }];
        h.frames(3);
        assert!(h.at(&serde_json::json!({"gizmo": "x"})).is_ok(), "the Move gizmo is shown");
        let t = solidcraft_theme::Tokens::get();
        let (overlay, gizmo) = order(&h, &t.axes());
        assert!(overlay < gizmo, "the overlay (shape {overlay}) is drawn before the gizmo (shape {gizmo})");
    }

    /// A selection box is drawn over a view overlay.
    #[test]
    fn a_selection_box_is_drawn_over_the_view_overlay() {
        let mut h = crate::scenario::Harness::new();
        h.app.home.open = false;
        h.app.plugin_shaders.overlay.stand_in = Some(STAND_IN);
        h.app.run("solid.box", serde_json::json!({"length": 10, "width": 10, "height": 10})).unwrap();
        h.call("ui.view", serde_json::json!({"view": "top"}));
        h.app.cam.distance = 200.0;
        h.frames(3);
        let [x, y] = h.at(&serde_json::json!({"world": [-40.0, 40.0, 0.0]})).expect("on screen");
        let a = egui::pos2(x as f32, y as f32);
        let b = a + egui::vec2(60.0, 40.0);
        h.app.synthetic.push(egui::Event::PointerMoved(a));
        h.app.synthetic.push(egui::Event::PointerButton {
            pos: a,
            button: egui::PointerButton::Primary,
            pressed: true,
            modifiers: Default::default(),
        });
        h.app.synthetic.extend((1..=12).map(|k| egui::Event::PointerMoved(a + (b - a) * (k as f32 / 12.0))));
        while !h.app.synthetic.is_empty() {
            h.frame();
        }
        h.frame();
        assert!(h.app.viewport.boxsel.is_some(), "a selection box is being drawn");
        let t = solidcraft_theme::Tokens::get();
        let (overlay, selection) = order(&h, &[t.box_window, t.box_crossing]);
        assert!(overlay < selection, "the overlay (shape {overlay}) is drawn before the selection box (shape {selection})");
    }

    /// A harness with the `dot` overlay installed and chosen, a box seen from the top, and a
    /// checked click target over the box's middle (the harness has no graphics device to place
    /// one, so it is set as the read-back placement would set it). Returns where to click.
    fn dot_over_a_box() -> (crate::scenario::Harness, egui::Pos2) {
        let mut h = crate::scenario::Harness::new();
        h.app.home.open = false;
        let plugins = h.dir.join("plugins");
        let folder = plugins.join("dot");
        std::fs::create_dir_all(&folder).unwrap();
        let manifest = serde_json::json!({
            "id": "dot", "name": "Dot", "version": "1.0.0", "description": "A dot.",
            "capabilities": ["shaders@0.3"],
            "shaders": [{"id": "dot", "name": "Dot", "kind": "overlay", "source": "dot.wgsl", "sprites": 1}]
        });
        std::fs::write(folder.join("plugin.json"), manifest.to_string()).unwrap();
        std::fs::write(folder.join("dot.wgsl"), DOT).unwrap();
        h.use_plugins_dir(plugins);
        h.app.run("solid.box", serde_json::json!({"length": 20, "width": 20, "height": 10})).unwrap();
        h.call("ui.view", serde_json::json!({"view": "top"}));
        h.app.cam.distance = 200.0;
        h.frames(3);
        h.app.preferences.overlay_shader = "dot/dot".into();
        let [x, y] = h.at(&serde_json::json!({"world": [10.0, 10.0, 10.0]})).expect("on screen");
        let at = egui::pos2(x as f32, y as f32);
        let view = h.app.viewport.rect.expect("the view is shown");
        let corner = at - view.min - egui::vec2(15.0, 15.0);
        h.app.plugin_shaders.overlay_input = crate::plugin_shaders::OverlayInput {
            key: "dot/dot".into(),
            sprites: vec![Sprite { rect: [corner.x, corner.y, 30.0, 30.0], show: true, clicks: true }],
            clicks: 0,
            ..Default::default()
        };
        (h, at)
    }

    fn click(h: &mut crate::scenario::Harness, at: egui::Pos2) {
        h.app.synthetic.push(egui::Event::PointerMoved(at));
        for pressed in [true, false] {
            h.app.synthetic.push(egui::Event::PointerButton {
                pos: at,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: Default::default(),
            });
        }
        while !h.app.synthetic.is_empty() {
            h.frame();
        }
        h.frames(2);
    }

    #[test]
    fn sprite_press_keeps_drag_and_primary_held() {
        let (mut h, _) = dot_over_a_box();
        let view = h.app.viewport.rect.unwrap();
        let at = view.min + egui::vec2(30.0, view.height() - 30.0);
        h.app.plugin_shaders.overlay_input.sprites[0].rect = [15.0, view.height() - 45.0, 30.0, 30.0];
        h.app.synthetic.push(egui::Event::PointerMoved(at));
        h.app.synthetic.push(egui::Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Primary,
            pressed: true,
            modifiers: Default::default(),
        });
        h.frame();
        h.frame();
        assert_eq!(held_buttons(&h.ctx, view), 1);
        let yaw = h.app.cam.yaw;
        let to = at + egui::vec2(150.0, -50.0);
        h.app.synthetic.push(egui::Event::PointerMoved(to));
        h.frame();
        assert_eq!(h.app.cam.yaw, yaw);
        h.app.synthetic.push(egui::Event::PointerButton {
            pos: to,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: Default::default(),
        });
        h.frame();
        assert_eq!(h.app.cam.yaw, yaw);
        assert_eq!(held_buttons(&h.ctx, view), 0);
    }

    /// In empty view with nothing running, a plain sprite click goes to the overlay, and picks nothing.
    #[test]
    fn overlay_inputs_click_in_empty_view_goes_to_overlay() {
        let (mut h, _) = dot_over_a_box();
        let [x, y] = h.at(&serde_json::json!({"world": [-30.0, 10.0, 10.0]})).expect("empty view on screen");
        let at = egui::pos2(x as f32, y as f32);
        let view = h.app.viewport.rect.expect("the view is shown");
        let corner = at - view.min - egui::vec2(15.0, 15.0);
        h.app.plugin_shaders.overlay_input.sprites[0].rect = [corner.x, corner.y, 30.0, 30.0];
        h.frame_with(vec![egui::Event::PointerMoved(at)]);
        assert!(h.app.viewport.hover.is_none(), "the click target is over empty view");
        click(&mut h, at);
        assert_eq!(h.app.plugin_shaders.overlay_input.clicks, 1, "the overlay counted the click");
        assert!(h.app.session.selection.is_empty(), "the model under it was not picked: {:?}", h.app.session.selection);
    }

    /// A checked click target over the model never takes the model's plain click.
    #[test]
    fn overlay_inputs_click_over_model_stays_with_model() {
        let (mut h, at) = dot_over_a_box();
        assert!(crate::plugin_shaders::folder_of(&h.app, "dot/dot").is_some());
        h.frame_with(vec![egui::Event::PointerMoved(at)]);
        assert!(h.app.viewport.hover.is_some(), "the host already picked the model");
        click(&mut h, at);
        assert_eq!(h.app.plugin_shaders.overlay_input.clicks, 0, "the overlay took no model click");
        assert!(!h.app.session.selection.is_empty(), "the model received its click");
    }

    /// While a tool runs, a click on the sprite goes to the tool: sprites take no clicks then.
    #[test]
    fn overlay_inputs_click_goes_to_running_tool() {
        let (mut h, at) = dot_over_a_box();
        h.app.start("solid.move");
        h.frames(2);
        let before = h.app.dialog.as_ref().expect("the Move dialog is open").inputs[0].items.clone();
        let view = h.app.viewport.rect.expect("the view is shown");
        assert_ne!(crate::plugin_shaders::view_frame_values(&h.app, &h.ctx, view).activity & 2, 0);
        click(&mut h, at);
        assert_eq!(h.app.plugin_shaders.overlay_input.clicks, 0, "the overlay took no click");
        let after = &h.app.dialog.as_ref().expect("the Move dialog is still open").inputs[0].items;
        assert_ne!(*after, before, "the click picked for the tool: {after:?}");
    }

    /// The built-in cat on a real device, drawn the way the app draws it: the CPU side of every
    /// frame (what the window thread waits for) stays inside a 60 Hz frame. The build time is
    /// printed too; the loader thread builds it, so a slow build only delays the cat.
    #[cfg(feature = "cat")]
    #[test]
    fn the_built_in_cat_draws_each_frame_inside_16_ms() {
        let Some((_, device, queue)) = crate::gpu::offscreen_device() else { return };
        crate::cat_overlay::register();
        let folder = crate::builtin_plugins::folder(crate::cat_overlay::ID);
        let loaded =
            crate::plugin_shaders::load_placed(folder, crate::cat_overlay::ANIMATED.to_owned(), Default::default(), 8192, PlacePath::Compute)
                .expect("the cat loads");
        let started = std::time::Instant::now();
        let mut gpu = build(&device, &queue, &loaded).expect("the cat builds");
        eprintln!("the cat's pipelines built in {} ms", started.elapsed().as_millis());
        let texture = target_sized(&device, [512, 512]);
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        let mut sprites = Vec::new();
        let mut slowest = std::time::Duration::ZERO;
        for i in 0..12 {
            let started = std::time::Instant::now();
            let flight = frame(&device, &queue, &mut gpu, &view, &uniforms(), &sprites, [512.0, 512.0], true, true);
            let took = started.elapsed();
            // The first frames make the cat's pictures and grids.
            if i >= 2 {
                slowest = slowest.max(took);
            }
            if let Some(flight) = flight {
                sprites = wait(&device, &gpu, &flight).unwrap_or_default();
            }
        }
        eprintln!("the cat's slowest frame took {} ms on the window thread", slowest.as_millis());
        assert!(slowest < std::time::Duration::from_millis(16), "a cat frame took {} ms", slowest.as_millis());
    }
}

//! A coarse picture of the model's depth for a plugin's view overlay (`sc_depth`,
//! `docs/plugin-shaders.md`): one 8-bit value per 4 by 4 points of the view, 0 where no model is
//! drawn, else 1 for the nearest visible model point of this frame to 255 for the farthest.
//!
//! The model's own triangles (not the grid, sketches, highlights, or other overlays, and nothing a
//! hidden body would add) are drawn depth-only into a target of one pixel per texel, after the
//! frame's own pass; render passes (no compute, for WebGL2) then reduce that depth to the picture:
//! the nearest sample of each texel, the nearest, and farthest depth of the frame, and each texel
//! normalised by them into bytes. The normalisation is the one of
//! `solidcraft_engine::plugin::shader::depth_byte`, so the picture has no size or scale.
//!
//! Only made while the window's overlay asks for it ([`Renderer::request_depth_picture`]); a
//! renderer that is never asked (renders, exported pictures, prints) never makes one.

use super::{Batch, Frame, InstanceLook, PlannedDraw, Renderer, Tally, TriClass, far_depth, scene_bind};

/// The picture is made with render passes only (no compute: the web build runs on WebGL2): the
/// model's depth is read by a fullscreen pass into one nearest depth per texel, a ladder of 2 by 2
/// reductions finds the frame's nearest and farthest depth, and a last pass writes each texel's
/// byte into an R8Unorm target.
const VERTEX: &str = r#"
struct V { @builtin(position) pos: vec4<f32> };
@vertex
fn vs(@builtin(vertex_index) i: u32) -> V {
    let x = f32((i << 1u) & 2u);
    let y = f32(i & 2u);
    var o: V;
    o.pos = vec4<f32>(x * 2.0 - 1.0, 1.0 - y * 2.0, 0.0, 1.0);
    return o;
}
"#;

/// Each texel's nearest depth, 0 near to 1 far, in both channels; (1e30, -1e30) where nothing was
/// drawn, so a minimum over the red, and a maximum over the green skip it.
const SAMPLE: &str = r#"
@group(0) @binding(0) var depth_in: {depth};
const REVERSED: bool = {reversed};
@fragment
fn fs(v: V) -> @location(0) vec2<f32> {
    let c = vec2<u32>(v.pos.xy);
    var near = 1.0;
{samples}
    if (near >= 1.0) { return vec2<f32>(1.0e30, -1.0e30); }
    return vec2<f32>(near, near);
}
"#;

/// The depth read of a multisampled depth buffer: the nearest of the texel's samples.
const SAMPLES_MS: &str = r"    let n = textureNumSamples(depth_in);
    for (var s = 0u; s < n; s = s + 1u) {
        let d = textureLoad(depth_in, c, i32(s));
        near = min(near, select(d, 1.0 - d, REVERSED));
    }";

/// The depth read of a single-sampled depth buffer.
const SAMPLES_SS: &str = r"    let d = textureLoad(depth_in, c, 0);
    near = min(near, select(d, 1.0 - d, REVERSED));";

/// One rung of the ladder: the smallest red and the largest green of 2 by 2 texels.
const REDUCE: &str = r#"
@group(0) @binding(0) var src: texture_2d<f32>;
@fragment
fn fs(v: V) -> @location(0) vec2<f32> {
    let last = textureDimensions(src) - vec2<u32>(1u, 1u);
    let base = vec2<u32>(v.pos.xy) * 2u;
    var lo = 1.0e30;
    var hi = -1.0e30;
    for (var dy = 0u; dy < 2u; dy = dy + 1u) {
        for (var dx = 0u; dx < 2u; dx = dx + 1u) {
            let t = textureLoad(src, min(base + vec2<u32>(dx, dy), last), 0).rg;
            lo = min(lo, t.x);
            hi = max(hi, t.y);
        }
    }
    return vec2<f32>(lo, hi);
}
"#;

/// `depth_byte` of the engine: 0 for no model, else 1 (nearest) to 255 (farthest), written as the
/// R8Unorm value byte / 255.
const FINAL: &str = r#"
@group(0) @binding(0) var first: texture_2d<f32>;
@group(0) @binding(1) var total: texture_2d<f32>;
fn quantise(v: f32, lo: f32, hi: f32) -> u32 {
    if (!(v >= 0.0) || v >= 1.0e29) { return 0u; }
    let span = hi - lo;
    var t = 0.0;
    if (span > 0.0) { t = clamp((v - lo) / span, 0.0, 1.0); }
    return 1u + u32(t * 254.0 + 0.5);
}
@fragment
fn fs(v: V) -> @location(0) vec4<f32> {
    let extent = textureLoad(total, vec2<u32>(0u, 0u), 0).rg;
    let d = textureLoad(first, vec2<u32>(v.pos.xy), 0).r;
    return vec4<f32>(f32(quantise(d, extent.x, extent.y)) / 255.0, 0.0, 0.0, 1.0);
}
"#;

fn sample_source(multisampled: bool, reversed: bool) -> String {
    let body = SAMPLE
        .replace("{depth}", if multisampled { "texture_depth_multisampled_2d" } else { "texture_depth_2d" })
        .replace("{samples}", if multisampled { SAMPLES_MS } else { SAMPLES_SS })
        .replace("{reversed}", if reversed { "true" } else { "false" });
    format!("{VERTEX}{body}")
}

/// The ladder's texture format: two 32-bit floats a texel.
const LADDER: wgpu::TextureFormat = wgpu::TextureFormat::Rg32Float;

/// The picture's pipelines on one device, for a depth buffer of `samples` samples.
pub(super) struct Kernel {
    samples: u32,
    reversed: bool,
    sample_layout: wgpu::BindGroupLayout,
    read_layout: wgpu::BindGroupLayout,
    final_layout: wgpu::BindGroupLayout,
    sample: wgpu::RenderPipeline,
    reduce: wgpu::RenderPipeline,
    finish: wgpu::RenderPipeline,
}

impl Kernel {
    /// `None` (logged) where the device cannot build them: the picture stays all zero.
    pub(super) fn new(device: &wgpu::Device, samples: u32, reversed: bool) -> Option<Kernel> {
        // WebGL2 cannot read the samples of a multisampled depth buffer; WebGPU can. Only WebGL2
        // has no compute at all.
        if samples > 1 && cfg!(target_arch = "wasm32") && device.limits().max_compute_workgroups_per_dimension == 0 {
            return None;
        }
        let scopes = [wgpu::ErrorFilter::OutOfMemory, wgpu::ErrorFilter::Internal, wgpu::ErrorFilter::Validation].map(|f| device.push_error_scope(f));
        let multisampled = samples > 1;
        let texture = |binding, sample_type, multisampled| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Texture { sample_type, view_dimension: wgpu::TextureViewDimension::D2, multisampled },
            count: None,
        };
        let plain = wgpu::TextureSampleType::Float { filterable: false };
        let layout = |label: &str, entries: &[wgpu::BindGroupLayoutEntry]| {
            device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: Some(label), entries })
        };
        let sample_layout = layout("sc_depth_picture_sample", &[texture(0, wgpu::TextureSampleType::Depth, multisampled)]);
        let read_layout = layout("sc_depth_picture_reduce", &[texture(0, plain, false)]);
        let final_layout = layout("sc_depth_picture_final", &[texture(0, plain, false), texture(1, plain, false)]);
        let pipe = |label: &str, src: &str, layout: &wgpu::BindGroupLayout, format| {
            let module =
                device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some(label), source: wgpu::ShaderSource::Wgsl(src.into()) });
            let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some(label),
                bind_group_layouts: &[Some(layout)],
                immediate_size: 0,
            });
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(label),
                layout: Some(&pipeline_layout),
                vertex: wgpu::VertexState { module: &module, entry_point: Some("vs"), compilation_options: Default::default(), buffers: &[] },
                fragment: Some(wgpu::FragmentState {
                    module: &module,
                    entry_point: Some("fs"),
                    compilation_options: Default::default(),
                    targets: &[Some(wgpu::ColorTargetState { format, blend: None, write_mask: wgpu::ColorWrites::ALL })],
                }),
                primitive: wgpu::PrimitiveState::default(),
                depth_stencil: None,
                multisample: wgpu::MultisampleState::default(),
                multiview_mask: None,
                cache: None,
            })
        };
        let kernel = Kernel {
            samples,
            reversed,
            sample: pipe("sc_depth_picture_sample", &sample_source(multisampled, reversed), &sample_layout, LADDER),
            reduce: pipe("sc_depth_picture_reduce", &format!("{VERTEX}{REDUCE}"), &read_layout, LADDER),
            finish: pipe("sc_depth_picture_final", &format!("{VERTEX}{FINAL}"), &final_layout, wgpu::TextureFormat::R8Unorm),
            sample_layout,
            read_layout,
            final_layout,
        };
        let mut failed = None;
        for scope in scopes.into_iter().rev() {
            if let Some(e) = crate::popped(scope.pop()) {
                failed.get_or_insert(e.to_string());
            }
        }
        if let Some(e) = failed {
            log::warn!("a plugin overlay gets no depth picture: {e}");
            return None;
        }
        Some(kernel)
    }

    fn matches(&self, samples: u32, reversed: bool) -> bool {
        self.samples == samples && self.reversed == reversed
    }
}

/// The sizes of the ladder from `size` down to one texel: each rung half the last, rounded up.
fn ladder(size: [u32; 2]) -> Vec<[u32; 2]> {
    let mut sizes = vec![size];
    while let Some(&[w, h]) = sizes.last().filter(|s| s[0] > 1 || s[1] > 1) {
        sizes.push([w.div_ceil(2).max(1), h.div_ceil(2).max(1)]);
    }
    sizes
}

/// The picture of one view at one size: its depth-only target, the ladder, and the result.
pub(super) struct Picture {
    pub(super) size: [u32; 2],
    /// The model is drawn into this colour target (never read) and depth.
    color: wgpu::TextureView,
    depth: wgpu::TextureView,
    stencil: bool,
    reversed: bool,
    sample_bind: wgpu::BindGroup,
    /// Each rung of the ladder (the first holds each texel's nearest depth) and its size.
    rungs: Vec<(wgpu::TextureView, [u32; 2])>,
    /// Reading rung k, for the pass that makes rung k + 1.
    reads: Vec<wgpu::BindGroup>,
    final_bind: wgpu::BindGroup,
    /// The result: R8Unorm, `size` texels, what `sc_depth` reads.
    pub(super) view: wgpu::TextureView,
    /// The frame it was last made for (`frame_key`).
    pub(super) built_for: Option<u64>,
}

impl Picture {
    /// Textures for a picture of `size` texels read through `kernel`, drawn into targets of the
    /// scene target's formats.
    pub(super) fn new(device: &wgpu::Device, kernel: &Kernel, target: super::GpuTarget, size: [u32; 2]) -> Option<Picture> {
        let depth_format = target.depth?;
        let samples = kernel.samples;
        let texture = |label: &str, size: [u32; 2], format, samples, usage| {
            device.create_texture(&wgpu::TextureDescriptor {
                label: Some(label),
                size: wgpu::Extent3d { width: size[0], height: size[1], depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: samples,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage,
                view_formats: &[],
            })
        };
        let attach = wgpu::TextureUsages::RENDER_ATTACHMENT;
        let sampled = wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING;
        let color = texture("sc_depth_picture_colour", size, target.format, samples, attach).create_view(&Default::default());
        let depth_texture = texture("sc_depth_picture_depth", size, depth_format, samples, sampled);
        let depth = depth_texture.create_view(&Default::default());
        let depth_read = depth_texture.create_view(&wgpu::TextureViewDescriptor { aspect: wgpu::TextureAspect::DepthOnly, ..Default::default() });
        let rungs: Vec<(wgpu::TextureView, [u32; 2])> = ladder(size)
            .into_iter()
            .map(|rung| (texture("sc_depth_picture_rung", rung, LADDER, 1, sampled).create_view(&Default::default()), rung))
            .collect();
        let view = texture("sc_depth_picture", size, wgpu::TextureFormat::R8Unorm, 1, sampled).create_view(&Default::default());
        let bind = |layout: &wgpu::BindGroupLayout, views: &[&wgpu::TextureView]| {
            let entries: Vec<wgpu::BindGroupEntry<'_>> = views
                .iter()
                .enumerate()
                .map(|(i, v)| wgpu::BindGroupEntry { binding: i as u32, resource: wgpu::BindingResource::TextureView(v) })
                .collect();
            device.create_bind_group(&wgpu::BindGroupDescriptor { label: Some("sc_depth_picture"), layout, entries: &entries })
        };
        let sample_bind = bind(&kernel.sample_layout, &[&depth_read]);
        let reads = rungs.iter().take(rungs.len().saturating_sub(1)).map(|(v, _)| bind(&kernel.read_layout, &[v])).collect();
        let (first, last) = (&rungs.first()?.0, &rungs.last()?.0);
        let final_bind = bind(&kernel.final_layout, &[first, last]);
        Some(Picture {
            size,
            color,
            depth,
            stencil: depth_format.has_stencil_aspect(),
            reversed: kernel.reversed,
            sample_bind,
            rungs,
            reads,
            final_bind,
            view,
            built_for: None,
        })
    }

    /// The depth-only pass over the picture's targets, cleared to the far plane (nothing drawn).
    fn begin(&self, encoder: &mut wgpu::CommandEncoder) -> wgpu::RenderPass<'static> {
        encoder
            .begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("sc_depth_picture"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &self.color,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT), store: wgpu::StoreOp::Discard },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &self.depth,
                    depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(far_depth(self.reversed)), store: wgpu::StoreOp::Store }),
                    stencil_ops: self.stencil.then_some(wgpu::Operations { load: wgpu::LoadOp::Clear(0), store: wgpu::StoreOp::Discard }),
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            })
            .forget_lifetime()
    }

    /// The fullscreen passes after the depth pass: nearest depth per texel, the ladder, the bytes.
    fn reduce(&self, encoder: &mut wgpu::CommandEncoder, kernel: &Kernel) {
        let fullscreen = |encoder: &mut wgpu::CommandEncoder, target: &wgpu::TextureView, pipeline: &wgpu::RenderPipeline, bind: &wgpu::BindGroup| {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("sc_depth_picture"),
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
            pass.set_pipeline(pipeline);
            pass.set_bind_group(0, bind, &[]);
            pass.draw(0..3, 0..1);
        };
        if let Some((first, _)) = self.rungs.first() {
            fullscreen(encoder, first, &kernel.sample, &self.sample_bind);
        }
        for (read, rung) in self.reads.iter().zip(self.rungs.iter().skip(1)) {
            fullscreen(encoder, &rung.0, &kernel.reduce, read);
        }
        fullscreen(encoder, &self.view, &kernel.finish, &self.final_bind);
    }
}

/// A request for a view's picture is dropped when it has not been renewed for this many frames
/// drawn: the overlay that asked is off.
const REQUEST_FRAMES: u64 = 4;

impl Renderer {
    /// The window's overlay asks for the depth picture of view `slot` at `texels` (one per 4
    /// points of the view, see `solidcraft_engine::plugin::shader::depth_size`). Asked again
    /// every frame it is wanted: a request not renewed within a few frames lapses.
    pub fn request_depth_picture(&mut self, slot: u64, texels: [u32; 2]) {
        let frames = self.frames;
        self.depth_requests.insert(slot, (texels, frames));
    }

    /// The overlay no longer wants the depth picture of view `slot`; its textures are freed at the next frame.
    pub fn drop_depth_picture(&mut self, slot: u64) {
        self.depth_requests.remove(&slot);
    }

    /// The depth picture last made for view `slot` and its size in texels: `None` until one is.
    /// R8Unorm, 0 where no model, else 1/255 (nearest) to 1 (farthest).
    pub fn depth_picture(&self, slot: u64) -> Option<(wgpu::TextureView, [u32; 2])> {
        let picture = self.picture(slot)?.depth_picture.as_ref()?;
        picture.built_for.is_some().then(|| (picture.view.clone(), picture.size))
    }

    /// Make the depth picture of the active view for the frame `key` if it was asked for and is
    /// not already made for it: the model's own triangles drawn depth-only at one pixel a texel,
    /// then reduced. Called after the frame's own drawing, whether, or not it drew anew.
    pub(super) fn build_depth_picture(&mut self, device: &wgpu::Device, encoder: &mut wgpu::CommandEncoder, cb: &Frame, key: u64) {
        let frames = self.frames;
        self.depth_requests.retain(|_, (_, at)| frames.saturating_sub(*at) <= REQUEST_FRAMES);
        let Some(&(size, _)) = self.depth_requests.get(&self.pic_slot) else {
            self.pic.depth_picture = None;
            return;
        };
        if cb.product || self.depth_picture_failed || self.target.depth.is_none() {
            return;
        }
        let samples = self.target.samples.max(1);
        let reversed = self.target.reversed_depth();
        if self.depth_kernel.as_ref().is_none_or(|k| !k.matches(samples, reversed)) {
            self.depth_kernel = Kernel::new(device, samples, reversed);
            self.depth_picture_failed = self.depth_kernel.is_none();
            self.pic.depth_picture = None;
        }
        let Some(kernel) = &self.depth_kernel else { return };
        let max = device.limits().max_texture_dimension_2d;
        let size = [size[0].clamp(1, max), size[1].clamp(1, max)];
        if self.pic.depth_picture.as_ref().is_none_or(|p| p.size != size) {
            let target = self.target;
            let made = super::allocated(device, || Picture::new(device, kernel, target, size));
            match made {
                Ok(picture) => self.pic.depth_picture = picture,
                Err(e) => {
                    log::warn!("a plugin overlay gets no depth picture: the GPU refused it: {e}");
                    self.pic.depth_picture = None;
                    self.depth_picture_failed = true;
                    return;
                }
            }
        }
        let Some(picture) = self.pic.depth_picture.as_ref() else { return };
        if picture.built_for == Some(key) {
            return;
        }
        {
            let mut pass = picture.begin(encoder);
            pass.set_viewport(0.0, 0.0, size[0] as f32, size[1] as f32, 0.0, 1.0);
            self.draw_model_only(cb, &mut pass);
        }
        picture.reduce(encoder, kernel);
        if let Some(picture) = self.pic.depth_picture.as_mut() {
            picture.built_for = Some(key);
        }
    }

    /// The model's own opaque triangles, and nothing else: the scene without its grid, sketches,
    /// highlights, preview, lines, and see-through surfaces.
    fn draw_model_only(&self, cb: &Frame, pass: &mut wgpu::RenderPass<'static>) {
        let res = self;
        let tally = Tally::default();
        let tris = |pass: &mut wgpu::RenderPass<'static>, p: &wgpu::RenderPipeline, b: &Option<Batch>| {
            if let Some(b) = b {
                pass.set_pipeline(p);
                for (buffer, count) in &b.parts {
                    pass.set_vertex_buffer(0, buffer.slice(..));
                    pass.draw(0..*count, 0..1);
                }
            }
        };
        let planned = |pass: &mut wgpu::RenderPass<'static>, p: &wgpu::RenderPipeline, planned: &[PlannedDraw]| {
            for d in planned.iter().filter(|d| d.class == TriClass::Opaque) {
                pass.set_pipeline(p);
                pass.set_vertex_buffer(0, d.mesh.vertices.slice(..));
                pass.set_vertex_buffer(1, d.colors.slice(..));
                pass.set_index_buffer(d.mesh.indices.slice(..), wgpu::IndexFormat::Uint32);
                pass.draw_indexed(0..d.mesh.index_count, 0, 0..1);
            }
        };
        let sectioned = cb.clip[0][..3].iter().map(|c| c * c).sum::<f32>() > 0.25;
        let [tri, tri_planned, tri_instanced, tri_instanced_flat] = if sectioned {
            [&res.tri, &res.tri_planned, &res.tri_instanced, &res.tri_instanced_flat]
        } else {
            let [a, b, c, d] = &res.tri_whole;
            [a, b, c, d]
        };
        pass.set_bind_group(1, &res.access_bind, &[]);
        pass.set_bind_group(2, &res.ao.maps.bind, &[]);
        let layers = [Some(&res.pic.model), (res.pic.moving_on).then_some(&res.pic.moving)];
        for (index, layer) in layers.into_iter().enumerate() {
            let Some(scene) = layer else { continue };
            let bind = if index == 0 { scene_bind(scene, &res.bind) } else { scene_bind(scene, &res.moving_bind) };
            pass.set_bind_group(0, bind, &[]);
            tris(pass, tri, &scene.tris);
            tris(pass, tri, &scene.open_tris);
            for key in &scene.block_order {
                let Some(block) = scene.blocks.get(key) else { continue };
                for (class, pipeline) in [(TriClass::Opaque, tri), (TriClass::Pbr, &res.pbr_palette)] {
                    if block.class(class).is_some() {
                        pass.set_pipeline(pipeline);
                        block.draw(pass, class, &tally);
                    }
                }
            }
            planned(pass, tri_planned, &scene.planned);
            scene.draw_instanced(pass, InstanceLook::Opaque, false, tri_instanced, tri_instanced_flat, &tally);
            tris(pass, &res.pbr, &scene.pbr);
            scene.draw_instanced(pass, InstanceLook::Pbr, false, &res.pbr_instanced, &res.pbr_instanced, &tally);
        }
    }
}

#[cfg(test)]
mod tests {
    /// The shaders parse and validate, with a multisampled, and a single-sampled depth buffer and
    /// either depth direction (a bad shader would only fail at run time, and the picture would
    /// stay zero).
    #[test]
    fn the_depth_picture_shaders_are_valid() {
        let mut sources = vec![format!("{}{}", super::VERTEX, super::REDUCE), format!("{}{}", super::VERTEX, super::FINAL)];
        for multisampled in [true, false] {
            for reversed in [true, false] {
                sources.push(super::sample_source(multisampled, reversed));
            }
        }
        for src in sources {
            let module = naga::front::wgsl::parse_str(&src).unwrap_or_else(|e| panic!("{}", e.emit_to_string(&src)));
            naga::valid::Validator::new(naga::valid::ValidationFlags::all(), naga::valid::Capabilities::empty()).validate(&module).unwrap();
            assert!(module.entry_points.iter().any(|e| e.name == "fs") && module.entry_points.iter().any(|e| e.name == "vs"));
        }
    }

    /// The ladder halves each side, rounding up, down to one texel.
    #[test]
    fn the_ladder_reaches_one_texel() {
        assert_eq!(super::ladder([1, 1]), [[1, 1]]);
        assert_eq!(super::ladder([5, 2]), [[5, 2], [3, 1], [2, 1], [1, 1]]);
        let rungs = super::ladder([480, 270]);
        assert_eq!(rungs.last(), Some(&[1, 1]));
        assert_eq!(rungs.len(), 10);
    }
}

//! What a first gesture draws with, made before it.
//!
//! The first hover, selection, section and body each draw with pipelines, and on some devices
//! lookups, that nothing had drawn with before. Made in that frame they held it up: a quarter of
//! a second in a browser, where a program links on the page's one thread. While the view stands
//! still [`Renderer::make_ahead`] makes them one piece at a time, and the gesture finds them made.
//!
//! Every piece is made where the first use would have made it (a [`super::Pipe`], the shadow
//! [`Kit`](super::ground_shadow::Kit), a block's cells), so nothing is made twice, whichever comes
//! first, and what isn't made yet is made by the gesture as before. The pieces belong to the
//! [`Renderer`]: one built for a new device starts over.
//!
//! wgpu has no way to ask for a render or compute pipeline without waiting
//! (`createRenderPipelineAsync`, `KHR_parallel_shader_compile`), so one link is the smallest
//! piece there is. In a browser it is short only when the browser has the program already: with
//! WebGL `programs-ahead.js` sees to that on another thread, with WebGPU the page compiles the
//! same pipelines in the background first ([`Behind`]). Then the renderer makes them as always, so
//! one the device refuses is noticed as always.

use std::collections::VecDeque;
use std::sync::Arc;

use super::lazy_pipeline::Kept;
use super::{Renderer, far_depth, gpu_cull, ground_shadow, spatial_cells};

/// The pipelines worth making ahead, by label, in the order they are made: the first body's, then
/// hover's, selection's, a section's and a command's preview's for bodies built on the CPU, then
/// those for instanced and planned bodies. Labels a device or target has no pipeline for are
/// passed over. The others (finished materials, glass, faded bodies, point clouds) still wait for
/// their first use.
const ORDER: [(&str, Bind); 42] = [
    ("sc_tris_whole", Bind::Scene),
    ("sc_lines", Bind::Scene),
    ("sc_lines_hidden", Bind::Scene),
    ("sc_ao_prepass", Bind::Own),
    ("sc_ao_term", Bind::Own),
    ("sc_ao_blur", Bind::Own),
    ("sc_ground_ao", Bind::Scene),
    (ground_shadow::PIPELINES, Bind::Own),
    ("sc_image", Bind::Own),
    // Hover.
    ("sc_tris_hl_hover_built", Bind::Scene),
    ("sc_tris_hl", Bind::Scene),
    ("sc_lines_lit", Bind::Scene),
    ("sc_lines_lit_hidden", Bind::Scene),
    ("sc_overlay", Bind::Scene),
    // Every ink batch is drawn with both.
    ("sc_ink", Bind::Scene),
    ("sc_ink_fractional", Bind::Scene),
    ("sc_guide_lines", Bind::Scene),
    ("sc_guide_trans", Bind::Scene),
    // Selection.
    ("sc_tris_hl_selected_built", Bind::Scene),
    ("sc_trans", Bind::Scene),
    ("sc_xray", Bind::Scene),
    ("sc_lines_depth", Bind::Scene),
    // A section: the faces that can be cut, and the cut itself where the depth has a stencil.
    ("sc_tris", Bind::Scene),
    ("sc_stencil_set", Bind::Scene),
    ("sc_tris_count", Bind::Scene),
    ("sc_tris_fill", Bind::Scene),
    ("sc_tris_cap", Bind::Scene),
    ("sc_tris_rest", Bind::Scene),
    // The preview of a first body made with a dialog: what it takes away, and its faces again over
    // a picked profile.
    ("sc_ghost", Bind::Scene),
    ("sc_preview_over", Bind::Scene),
    // The same for bodies placed many times.
    ("sc_tris_instanced_whole", Bind::Scene),
    ("sc_tris_hl_hover_instanced", Bind::Scene),
    ("sc_tris_hl_instanced", Bind::Scene),
    ("sc_tris_instanced", Bind::Scene),
    ("sc_tris_instanced_flat_whole", Bind::Scene),
    ("sc_tris_hl_hover_instanced_flat", Bind::Scene),
    ("sc_tris_hl_instanced_flat", Bind::Scene),
    ("sc_tris_instanced_flat", Bind::Scene),
    // And for bodies evaluated on the GPU.
    ("sc_tris_planned_whole", Bind::Scene),
    ("sc_tris_hl_hover", Bind::Scene),
    ("sc_tris_hl_selected", Bind::Scene),
    ("sc_tris_planned", Bind::Scene),
];

/// How a page has pipelines compiled out of the picture's way (WebGPU, index.html's
/// `solidcraftInBackground`). Asked for the plain way, one large pipeline stops everything the
/// browser draws for a quarter of a second.
#[derive(Clone, Copy)]
pub struct Behind {
    /// Between `true` and `false`, pipelines asked for are only compiled in the background: what
    /// comes back can't be drawn with, and is dropped.
    pub only: fn(bool),
    /// Whether some of them are still being compiled.
    pub busy: fn() -> bool,
}

/// What a pipeline in [`ORDER`] is drawn with.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Bind {
    /// The scene's target and groups 0 to 2, which a [`Trial`] has too.
    Scene,
    /// Targets or groups of its own: made, but not drawn with.
    Own,
}

/// One piece of work.
enum Piece {
    /// Have everything that isn't made yet compiled in the background ([`Behind`]).
    Ask,
    /// The ground shadow's shaders and layouts; its pipelines are pieces of their own.
    ShadowKit,
    /// The pipelines that cull placements on the GPU.
    CullKernel,
    Make(Arc<Kept>),
    /// Draw nothing with a pipeline once.
    Draw(Arc<Kept>),
}

/// What is left to make, worked out at the first call.
#[derive(Default)]
pub(super) struct Ahead {
    planned: bool,
    todo: VecDeque<Piece>,
    trial: Option<Trial>,
}

/// A one pixel target like the scene's, and a buffer of zeros in place of any vertices: a
/// triangle whose corners are all one point covers no pixel, but the driver still has to finish
/// the pipeline to draw it. Metal (and ANGLE over it) does the last of that work at a pipeline's
/// first draw, not when it is made.
struct Trial {
    color: wgpu::TextureView,
    depth: Option<wgpu::TextureView>,
    zeros: wgpu::Buffer,
}

/// Bytes of [`Trial::zeros`]: more than three of any vertex the scene has.
const ZEROS: wgpu::BufferAddress = 1024;

impl Renderer {
    /// Make one more piece of what a first gesture draws with, and return true; false when there
    /// is nothing left. `draws`: also draw once with each pipeline, for a browser. `behind`: have
    /// the browser compile them first; a call that finds it still busy makes nothing, and returns
    /// true. Call it between frames while nothing moves. One call is one piece, but a piece can't
    /// be cut short: the caller counts the time.
    pub fn make_ahead(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, draws: bool, behind: Option<Behind>) -> bool {
        if !self.ahead.planned {
            self.ahead.planned = true;
            self.plan_ahead(device, draws);
            if behind.is_some() {
                self.ahead.todo.push_front(Piece::Ask);
            }
        }
        while let Some(piece) = self.ahead.todo.pop_front() {
            if let Some(behind) = behind {
                if matches!(piece, Piece::Ask) {
                    self.ask_behind(device, behind);
                    return true;
                }
                if (behind.busy)() {
                    self.ahead.todo.push_front(piece);
                    return true;
                }
            }
            if self.make_piece(device, queue, draws, piece) {
                return true;
            }
        }
        self.ahead.trial = None;
        // The scene's own lookup, for the first frame drawn while the view moves: new blocks have
        // none yet, so it is looked for each time.
        let Some(block) = self.pic.model.blocks.values().find(|block| block.cells.get().is_none()) else { return false };
        block.cells.get_or_init(|| spatial_cells(&block.bytes.bodies));
        true
    }

    fn plan_ahead(&mut self, device: &wgpu::Device, draws: bool) {
        for (label, bind) in ORDER {
            if label == ground_shadow::PIPELINES {
                self.ahead.todo.push_back(Piece::ShadowKit);
                continue;
            }
            for kept in self.maker.labeled(label) {
                self.ahead.todo.push_back(Piece::Make(Arc::clone(&kept)));
                if draws && bind == Bind::Scene {
                    self.ahead.todo.push_back(Piece::Draw(kept));
                }
            }
        }
        if gpu_cull::supported(device) {
            self.ahead.todo.push_back(Piece::CullKernel);
        }
    }

    /// Have the pipelines that aren't made yet compiled in the background.
    fn ask_behind(&mut self, device: &wgpu::Device, behind: Behind) {
        // The shadow's pipelines are known once its shaders are.
        let _ = self.shadow_kit(device);
        let unmade: Vec<_> = ORDER.iter().flat_map(|(label, _)| self.maker.labeled(label)).filter(|kept| !kept.is_made()).collect();
        let cull = gpu_cull::supported(device) && self.cull_kernel_wanted();
        (behind.only)(true);
        for kept in &unmade {
            kept.make_and_drop();
        }
        if cull {
            drop(gpu_cull::Kernel::new(device));
        }
        (behind.only)(false);
    }

    /// Whether the pipelines that cull placements are still to be made. A scene culled on the GPU
    /// has them already, in its cull.
    fn cull_kernel_wanted(&self) -> bool {
        let model = &self.pic.model;
        model.cull_kernel.is_none() && !model.cull_kernel_failed && model.gpu_cull.is_none()
    }

    /// Whether `piece` still had to be made.
    fn make_piece(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, draws: bool, piece: Piece) -> bool {
        match piece {
            // Nothing compiles in the background here.
            Piece::Ask => false,
            Piece::ShadowKit => {
                let fresh = self.shadow_kit.is_none();
                if self.shadow_kit(device).is_none() {
                    return false;
                }
                for kept in self.maker.labeled(ground_shadow::PIPELINES).into_iter().rev() {
                    self.ahead.todo.push_front(Piece::Make(kept));
                }
                fresh
            }
            Piece::CullKernel => {
                if !self.cull_kernel_wanted() {
                    return false;
                }
                let model = &mut self.pic.model;
                model.cull_kernel = gpu_cull::Kernel::new(device).map(Arc::new);
                model.cull_kernel_failed = model.cull_kernel.is_none();
                true
            }
            Piece::Make(kept) => {
                if kept.is_made() {
                    return false;
                }
                kept.get();
                true
            }
            Piece::Draw(kept) => draws && self.draw_nothing(device, queue, &kept),
        }
    }

    /// Draw a triangle of no size with `kept` into a target of its own ([`Trial`]).
    fn draw_nothing(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, kept: &Kept) -> bool {
        let (buffers, bytes) = kept.vertex_buffers();
        if bytes > ZEROS {
            return false;
        }
        let target = self.target;
        let trial = self.ahead.trial.get_or_insert_with(|| {
            let view = |label, format| {
                device
                    .create_texture(&wgpu::TextureDescriptor {
                        label: Some(label),
                        size: wgpu::Extent3d { width: 1, height: 1, depth_or_array_layers: 1 },
                        mip_level_count: 1,
                        sample_count: target.samples.max(1),
                        dimension: wgpu::TextureDimension::D2,
                        format,
                        usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
                        view_formats: &[],
                    })
                    .create_view(&Default::default())
            };
            Trial {
                color: view("sc_ahead_color", target.format),
                depth: target.depth.map(|format| view("sc_ahead_depth", format)),
                zeros: device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some("sc_ahead_zeros"),
                    size: ZEROS,
                    usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                    mapped_at_creation: false,
                }),
            }
        });
        let stencil = target.depth.is_some_and(|f| f.has_stencil_aspect());
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("sc_ahead") });
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("sc_ahead"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &trial.color,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT), store: wgpu::StoreOp::Discard },
                })],
                depth_stencil_attachment: trial.depth.as_ref().map(|view| wgpu::RenderPassDepthStencilAttachment {
                    view,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(far_depth(target.reversed_depth())),
                        store: wgpu::StoreOp::Discard,
                    }),
                    stencil_ops: stencil.then_some(wgpu::Operations { load: wgpu::LoadOp::Clear(0), store: wgpu::StoreOp::Discard }),
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_bind_group(0, &self.bind, &[]);
            pass.set_bind_group(1, &self.access_bind, &[]);
            pass.set_bind_group(2, &self.ao.maps.bind, &[]);
            pass.set_pipeline(kept.get());
            for slot in 0..buffers {
                pass.set_vertex_buffer(slot, trial.zeros.slice(..));
            }
            pass.draw(0..3, 0..1);
        }
        queue.submit([encoder.finish()]);
        true
    }
}

//! SolidCat on the web: what a first gesture needs, made while the view stands still.
//!
//! The first hover, selection, section, and body in an open design each stopped the picture for
//! about a quarter of a second, making pipelines and lookups nothing had needed before. Once
//! nothing has happened for [`QUIET_MS`], each frame makes one more of them: the renderer's
//! ([`solidcraft_viewport_egui::make_ahead`]), then the lookups that grow with the model, a slice
//! a frame. A pointer, a key, or a camera move stops it at once, and it goes on when the view is
//! still again. A gesture that comes first makes what it needs as before; nothing is made twice.
//!
//! The web shell calls [`SolveApp::make_ahead`] after each frame. The desktop makes its pipelines
//! at start and its picking indexes on a thread, so it doesn't.

use std::sync::atomic::Ordering;
use std::sync::{Arc, Weak};

use solidcraft_engine::doc::{ModelBody, ModelState};
use solidcraft_engine::geom::Mesh;
use solidcraft_engine::view::{SectionIndex, SectionIndexSteps};
use solidcraft_viewport::Camera;

use crate::SolveApp;
use crate::viewport::{EdgeNormalSteps, drop_unused_edge_normals, edge_normals_ahead, edge_normals_asked, lit_mesh_made};

/// How long nothing happens before the first piece: past the full-quality frame that follows a
/// camera move.
const QUIET_MS: f64 = 400.0;
/// Most of a frame's time the pieces may take, and when a frame starts no other slice: the
/// longest slice is well under the difference.
const FRAME_MS: f64 = 8.0;
const LAST_SLICE_MS: f64 = 5.0;
/// A piece that took longer than a frame may (a program the browser hadn't linked yet) is
/// followed by this many times as long a rest, within [`REST_MS`], so that the page still answers.
const REST_TIMES: f64 = 4.0;
const REST_MS: f64 = 1000.0;
/// How often to ask whether the programs are ready.
const ASK_AGAIN_MS: f64 = 250.0;
/// How many meshes the edge highlight's lookup is made for, the largest first: it keeps a few.
const LIT_MESHES: usize = 4;
/// Triangles a slice of a section index looks at.
const SECTION_TRIANGLES: usize = 8192;

/// Whether making the renderer's programs now is quick.
#[derive(Clone, Copy)]
pub enum Programs {
    /// The browser has them, or there is nothing to wait for.
    Ready,
    /// The browser compiles them in the background when asked, and then has them.
    Behind(solidcraft_viewport_gpu::view::Behind),
    /// Something else is linking them: they are quick later.
    Coming,
    /// Each would stop the picture (a software renderer, or a browser that can't compile them in
    /// the background): they wait for their first use.
    Slow,
}

/// What a frame does.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Turn {
    Nothing,
    /// Look again after this many milliseconds.
    Wait(f64),
    Go,
}

/// When a piece may be made: the clock alone, so that tests can set it.
#[derive(Debug, Default)]
struct Still {
    since: Option<f64>,
    rest_until: f64,
}

impl Still {
    /// Each frame: whether anything stands in the way (no design, a job, a camera on its way),
    /// whether there was input, and the time.
    fn turn(&mut self, free: bool, input: bool, now: f64) -> Turn {
        if !free {
            self.since = None;
            return Turn::Nothing;
        }
        if input {
            self.since = Some(now);
        }
        // A clock set back starts the wait again.
        let since = self.since.filter(|since| *since <= now).unwrap_or(now);
        self.since = Some(since);
        let left = (since + QUIET_MS - now).max((self.rest_until - now).min(REST_MS));
        if left > 0.0 { Turn::Wait(left) } else { Turn::Go }
    }

    /// A piece took from `start` to `end`.
    fn took(&mut self, start: f64, end: f64) {
        let spent = end - start;
        if spent > FRAME_MS {
            self.rest_until = end + (spent * REST_TIMES).min(REST_MS);
        }
    }
}

/// A section index on its way, with the mesh it is of.
type Cutting = (Arc<Mesh>, SectionIndexSteps);

/// Which of the model's lookups come next.
#[derive(Default)]
enum Lookups {
    #[default]
    Begin,
    Picking,
    /// What a lit edge is drawn with, for these meshes (the last one first).
    Lit(Vec<Arc<Mesh>>, Option<EdgeNormalSteps>),
    /// Where one edge runs on into the next, from this body on.
    Edges(usize),
    /// The section indexes, from this body on.
    Sections(usize),
    Done,
}

/// What is made ahead for the design shown, and how far that is.
#[derive(Default)]
pub(crate) struct MadeAhead {
    still: Still,
    /// The camera last frame: a move by anything other than the pointer counts as input.
    cam: Option<Camera>,
    /// The model the lookups are for; another one starts over.
    model: Weak<ModelState>,
    lookups: Lookups,
    cutting: Option<Cutting>,
    /// The renderer has nothing left to make for this model.
    drawn: bool,
}

impl MadeAhead {
    /// The renderer is another one, for a new device: it has made nothing yet.
    pub(crate) fn renderer_replaced(&mut self) {
        self.drawn = false;
    }
}

impl SolveApp {
    /// Make one more piece of what a first gesture needs, if nothing is going on. For the web
    /// shell, after each frame; `programs` is asked only when the renderer's turn has come.
    pub fn make_ahead(&mut self, ctx: &egui::Context, state: Option<&egui_wgpu::RenderState>, programs: impl FnOnce() -> Programs) {
        if self.home.open {
            // The start page lets go of the design's lookups: the same design opened again has none.
            self.made_ahead.model = Weak::new();
        }
        let moved = self.made_ahead.cam.replace(self.cam) != Some(self.cam);
        let input = moved || ctx.input(|i| !i.raw.events.is_empty() || i.pointer.any_down());
        let free = free(self);
        let now = ctx.input(|i| i.time) * 1000.0;
        match self.made_ahead.still.turn(free, input, now) {
            Turn::Nothing => return,
            Turn::Wait(ms) => {
                // Without a repaint of its own the page draws nothing more, and nothing would start.
                if !finished(self) {
                    ctx.request_repaint_after(std::time::Duration::from_secs_f64(ms / 1000.0));
                }
                return;
            }
            Turn::Go => {}
        }
        follow_model(self);
        if finished(self) {
            return;
        }
        let started = web_time::Instant::now();
        let spent = || started.elapsed().as_secs_f64() * 1000.0;
        let mut waiting = false;
        let mut made = false;
        // A lookup a gesture already waits for goes before the renderer's pieces.
        if !self.made_ahead.drawn
            && !asked(self)
            && let Some(state) = state
        {
            let behind = match programs() {
                Programs::Ready => Some(None),
                Programs::Behind(behind) => Some(Some(behind)),
                Programs::Coming => {
                    waiting = true;
                    None
                }
                Programs::Slow => None,
            };
            if let Some(behind) = behind {
                made = solidcraft_viewport_egui::make_ahead(state, true, behind);
                self.made_ahead.drawn = !made;
            }
        }
        // One of the renderer's pieces is a frame's work; the lookups' slices are far smaller.
        while !made && spent() < LAST_SLICE_MS && next_lookup(self) {}
        self.made_ahead.still.took(now, now + spent());
        if !matches!(self.made_ahead.lookups, Lookups::Done) || made {
            ctx.request_repaint();
        } else if waiting {
            ctx.request_repaint_after(std::time::Duration::from_secs_f64(ASK_AGAIN_MS / 1000.0));
        }
    }
}

/// Whether nothing is going on that a piece could hold up, or that would throw it away.
fn free(app: &SolveApp) -> bool {
    !app.home.open
        && app.viewport.gpu.is_some()
        && !app.viewport.gpu_preparing
        && !app.view_windows.is_child()
        && app.deferred.is_none()
        && app.deferred_queue.is_empty()
        && !app.control_waits()
        && !crate::open_meshing::framing(app)
        && !crate::file_load::browser_preview(app)
        && !app.viewport.mesh_lods.busy()
        && app.cam_anim.is_none()
        && app.pending_fit.is_none()
}

/// Whether all is made for the model shown.
fn finished(app: &SolveApp) -> bool {
    let ahead = &app.made_ahead;
    ahead.drawn
        && matches!(ahead.lookups, Lookups::Done)
        && !asked(app)
        && shown(app).is_some_and(|world| std::ptr::eq(ahead.model.as_ptr(), Arc::as_ptr(&world)))
}

/// Whether a gesture went without a lookup: of a body or a cloud shown since the model's were made,
/// or because it came first.
fn asked(app: &SolveApp) -> bool {
    app.viewport.pick_index.unfinished()
        || app.viewport.cloud_pick_index.unfinished()
        || app.viewport.section_unindexed.load(Ordering::Relaxed)
        || edge_normals_asked().is_some()
}

fn shown(app: &SolveApp) -> Option<Arc<ModelState>> {
    (!app.home.open).then(|| crate::open_meshing::shown_world(app))
}

/// Start over for a model other than the last, or go on where a gesture asked for more: the lookups
/// already there are kept where they are, and passed over.
fn follow_model(app: &mut SolveApp) {
    let Some(world) = shown(app) else { return };
    if std::ptr::eq(app.made_ahead.model.as_ptr(), Arc::as_ptr(&world)) {
        if matches!(app.made_ahead.lookups, Lookups::Done) && asked(app) {
            app.made_ahead.lookups = Lookups::Picking;
        }
        return;
    }
    let ahead = &mut app.made_ahead;
    ahead.model = Arc::downgrade(&world);
    ahead.lookups = Lookups::Begin;
    ahead.cutting = None;
    ahead.drawn = false;
}

/// The mesh `body` is picked by, with where it is placed, if the body is shown and already
/// meshed: nothing is meshed for this.
fn meshed(app: &SolveApp, body: &ModelBody) -> Option<(Arc<Mesh>, solidcraft_engine::doc::Mat)> {
    (body.mesh_in_place_made() && app.body_drawn(&body.name)).then(|| body.mesh_in_place())
}

/// One slice of the lookups; false when there are none left.
fn next_lookup(app: &mut SolveApp) -> bool {
    let Some(world) = app.made_ahead.model.upgrade() else {
        // A picture made for one frame alone: nothing to make for it.
        app.made_ahead.lookups = Lookups::Done;
        return false;
    };
    let next = match std::mem::take(&mut app.made_ahead.lookups) {
        Lookups::Begin => {
            let meshes: Vec<Arc<Mesh>> = world.bodies.iter().filter_map(|body| meshed(app, body)).map(|(mesh, _)| mesh).collect();
            for mesh in &meshes {
                app.viewport.pick_index.ahead(mesh);
            }
            for cloud in solidcraft_engine::view::shown_point_clouds(&app.session) {
                app.viewport.cloud_pick_index.ahead(cloud.points.values());
            }
            // Sections of a model that is gone: only a section drawn lets go of them otherwise.
            if let Ok(mut kept) = app.viewport.section_index.lock() {
                let there = world.bodies.iter().filter(|body| body.mesh_in_place_made());
                let shown: std::collections::HashSet<usize> = there.map(|body| Arc::as_ptr(&body.mesh_in_place().0) as usize).collect();
                kept.retain(|mesh, _| shown.contains(mesh));
            }
            drop_unused_edge_normals();
            Lookups::Picking
        }
        Lookups::Picking => {
            if app.viewport.pick_index.step() || app.viewport.cloud_pick_index.step() {
                Lookups::Picking
            } else {
                let mut meshes: Vec<Arc<Mesh>> = Vec::new();
                for mesh in world.bodies.iter().filter_map(|body| lit_mesh_made(app, body)) {
                    if !meshes.iter().any(|other| Arc::ptr_eq(other, &mesh)) {
                        let at = meshes.partition_point(|other| other.positions.len() >= mesh.positions.len());
                        meshes.insert(at, mesh);
                        meshes.truncate(LIT_MESHES);
                    }
                }
                meshes.reverse();
                // One an edge is lit without comes first (the last is taken first).
                meshes.extend(edge_normals_asked());
                Lookups::Lit(meshes, None)
            }
        }
        Lookups::Lit(mut meshes, mut steps) => match meshes.last() {
            Some(mesh) => {
                if !edge_normals_ahead(mesh, &mut steps) {
                    meshes.pop();
                }
                Lookups::Lit(meshes, steps)
            }
            None => Lookups::Edges(0),
        },
        Lookups::Edges(at) => match world.bodies.get(at) {
            Some(body) => {
                if !body.running_on_ready() && meshed(app, body).is_some() {
                    let _ = body.running_on();
                }
                Lookups::Edges(at + 1)
            }
            None => {
                app.viewport.section_unindexed.store(false, Ordering::Relaxed);
                Lookups::Sections(0)
            }
        },
        Lookups::Sections(at) => match world.bodies.get(at) {
            Some(body) => Lookups::Sections(if cut(app, body) { at } else { at + 1 }),
            None => Lookups::Done,
        },
        Lookups::Done => Lookups::Done,
    };
    app.made_ahead.lookups = next;
    !matches!(app.made_ahead.lookups, Lookups::Done)
}

/// One slice of `body`'s section index: false when it has one, or gets none. It is of the mesh the
/// section cuts, which every placed copy of a part shares.
fn cut(app: &mut SolveApp, body: &ModelBody) -> bool {
    let Some((mesh, _)) = meshed(app, body) else { return false };
    let key = Arc::as_ptr(&mesh) as usize;
    let Ok(mut kept) = app.viewport.section_index.lock() else { return false };
    if kept.contains_key(&key) {
        return false;
    }
    let begun = app.made_ahead.cutting.take().filter(|(source, _)| Arc::ptr_eq(source, &mesh));
    let (source, mut steps) = begun.unwrap_or_else(|| (mesh.clone(), SectionIndexSteps::default()));
    if steps.step(&source, SECTION_TRIANGLES) {
        app.made_ahead.cutting = Some((source, steps));
        return true;
    }
    let index: Arc<SectionIndex> = Arc::new(steps.finish(&source));
    kept.insert(key, (source, index));
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// Nothing is made until the view has been still for a moment; any input or job stops it at
    /// once and starts the wait again, and a long piece is followed by a rest.
    #[test]
    fn a_piece_waits_for_a_still_view_and_any_input_stops_it() {
        let mut still = Still::default();
        assert_eq!(still.turn(true, false, 1000.0), Turn::Wait(QUIET_MS));
        assert_eq!(still.turn(true, false, 1000.0 + QUIET_MS), Turn::Go);
        still.took(1400.0, 1404.0);
        assert_eq!(still.turn(true, false, 1416.0), Turn::Go, "one piece each frame");
        assert_eq!(still.turn(true, true, 1432.0), Turn::Wait(QUIET_MS), "the pointer moved");
        assert_eq!(still.turn(true, false, 1448.0), Turn::Wait(QUIET_MS - 16.0));
        assert_eq!(still.turn(false, false, 1900.0), Turn::Nothing, "a command is running");
        assert_eq!(still.turn(true, false, 1916.0), Turn::Wait(QUIET_MS), "and is over");
        assert_eq!(still.turn(true, false, 2316.0), Turn::Go);
        still.took(2316.0, 2416.0);
        assert_eq!(still.turn(true, false, 2416.0), Turn::Wait(100.0 * REST_TIMES));
        assert_eq!(still.turn(true, false, 2816.0), Turn::Go);
        still.took(2816.0, 9000.0);
        assert_eq!(still.turn(true, false, 9000.0), Turn::Wait(REST_MS), "never longer than this");
        assert_eq!(still.turn(true, false, 500.0), Turn::Wait(REST_MS), "a clock set back waits no longer than a rest");
    }

    /// The lookups of the design shown are the ones a pick and a section then use, and a changed
    /// design has its own made.
    #[test]
    fn the_lookups_made_ahead_are_the_ones_used() {
        let mut s = solidcraft_engine_app::session();
        s.execute("solid.box", &json!({"length": 40, "width": 30, "height": 20})).unwrap();
        let mut app = SolveApp::new(s, crate::Services::default());
        app.home.open = false;
        let make_all = |app: &mut SolveApp| {
            let world = shown(app).unwrap();
            let meshes: Vec<_> = world.bodies.iter().map(|body| body.mesh()).collect();
            follow_model(app);
            let mut slices = 0;
            while next_lookup(app) {
                slices += 1;
                assert!(slices < 10_000, "it comes to an end");
            }
            meshes
        };
        let meshes = make_all(&mut app);
        let [mesh] = &meshes[..] else { panic!("one body") };
        assert_eq!(app.viewport.pick_index.pending(), 0);
        assert_eq!(app.viewport.pick_index.len(), 1);
        assert!(app.viewport.pick_index.of(mesh).is_some());
        let key = Arc::as_ptr(mesh) as usize;
        assert!(app.viewport.section_index.lock().unwrap().contains_key(&key));

        // Lookups let go of, and a section drawn without them: it goes on for the same model.
        app.viewport.section_index.lock().unwrap().clear();
        app.viewport.section_unindexed.store(true, Ordering::Relaxed);
        assert!(!finished(&app), "a gesture asked for more");
        make_all(&mut app);
        assert!(app.viewport.section_index.lock().unwrap().contains_key(&key));
        assert!(!asked(&app), "and has it");

        app.session.execute("solid.box", &json!({"length": 5, "width": 5, "height": 50, "operation": "join"})).unwrap();
        assert!(!finished(&app), "another model");
        let changed = make_all(&mut app);
        let kept = app.viewport.section_index.lock().unwrap();
        assert!(changed.iter().all(|mesh| kept.contains_key(&(Arc::as_ptr(mesh) as usize))));
        assert_eq!(kept.len(), changed.len(), "the old design's are let go");
    }

    /// A part placed many times has one lookup of each kind, of its own mesh, and no copy of the
    /// mesh is moved to where a placement stands.
    #[test]
    fn copies_of_a_part_share_its_lookups() {
        let mut s = solidcraft_engine_app::session();
        let part = s.execute("component.create", &json!({"name": "Part", "grounded": false})).unwrap()["component"].clone();
        s.execute("solid.cylinder", &json!({"base": [0, 0, 0], "radius": 5, "height": 20})).unwrap();
        s.execute("component.activate", &json!({"component": 0})).unwrap();
        for k in 1..=3 {
            s.execute("occurrence.copy", &json!({"component": part, "translate": [0, 40 * k, 0]})).unwrap();
        }
        let mut app = SolveApp::new(s, crate::Services::default());
        app.home.open = false;
        let world = shown(&app).unwrap();
        assert_eq!(world.bodies.len(), 4);
        let copies: Vec<_> = world.bodies.iter().filter(|body| body.placed_definition().is_some()).collect();
        assert_eq!(copies.len(), 3);
        let (mesh, _) = copies[0].mesh_in_place();
        follow_model(&mut app);
        let mut slices = 0;
        while next_lookup(&mut app) {
            slices += 1;
            assert!(slices < 10_000, "it comes to an end");
        }
        let kept = app.viewport.section_index.lock().unwrap();
        assert_eq!(kept.keys().copied().collect::<Vec<_>>(), [Arc::as_ptr(&mesh) as usize], "one for all of them");
        assert_eq!(app.viewport.pick_index.len(), 1);
        assert!(copies.iter().all(|body| body.cached_mesh().is_none()), "no moved copy is made");
    }
}

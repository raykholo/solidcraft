//! Bounded parallel reference meshing. Dropping an open terminates all its ports.
//! Storage failures behave exactly like a cache miss.
use crate::{files, form_check_worker::Port};
use solidcraft_engine::doc::ModelState;
use solidcraft_ui_egui::SolveApp;
use solidcraft_web::{Kind, frame, mesh_schedule as schedule, mesh_wire as wire, read};
use std::{
    cell::RefCell,
    rc::Rc,
    sync::{Arc, OnceLock},
};
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::spawn_local;

static WORKER_BASELINE: OnceLock<usize> = OnceLock::new();
type Lookup = Rc<RefCell<Option<Result<js_sys::Uint8Array, String>>>>;

/// Capture the app's initialized linear memory before the page allocates its UI
/// and design. Workers run this same initialization, without the page or GPU.
pub(crate) fn record_worker_memory() {
    if let Ok(memory) = wasm_bindgen::memory().dyn_into::<js_sys::WebAssembly::Memory>() {
        let _ = WORKER_BASELINE.set(js_sys::Uint8Array::new(&memory.buffer()).length() as usize);
    }
}

#[derive(Default)]
pub(crate) struct Loader(Option<Open>);

struct Open {
    serial: u64,
    world: Arc<ModelState>,
    schedule: schedule::Schedule,
    stored: schedule::Stored,
    archive: Option<solidcraft_engine::io::ReferenceMeshArchive>,
    workers: Vec<Worker>,
    build: Option<String>,
    slot: usize,
    cached: bool,
}

#[derive(Default)]
struct Worker {
    port: Option<Port>,
    ready: bool,
    pending: Option<Batch>,
}

struct Batch {
    plan: schedule::Batch,
    input: Vec<u8>,
    key: Option<[u8; 32]>,
    lookup: Option<Lookup>,
    slot: usize,
    sent: bool,
    since: f64,
}

impl Loader {
    pub(crate) fn tick(&mut self, app: &mut SolveApp, ctx: &egui::Context, persist: bool) {
        let Some((serial, world)) = app.file_load.browser_mesh_work() else {
            self.0 = None;
            return;
        };
        let now = ctx.input(|i| i.time);
        if !self.0.as_ref().is_some_and(|o| o.serial == serial && Arc::ptr_eq(&o.world, &world)) {
            // Keep one source per definition. Equal-cost repeated components
            // retain their earlier priority; all rigid copies share one cell.
            let mut counts = std::collections::HashMap::new();
            for id in world.bodies.iter().filter_map(|b| b.placed_definition()) {
                *counts.entry(id).or_insert(0usize) += 1;
            }
            let mut seen = std::collections::HashSet::new();
            let work = world
                .bodies
                .iter()
                .enumerate()
                .filter(|(_, b)| !b.reference_ready() && b.placed_definition().is_none_or(|id| seen.insert(id)))
                .map(|(i, b)| {
                    let priority = b.placed_definition().and_then(|id| counts.get(&id)).copied().unwrap_or(1);
                    schedule::Work::new(i, priority, b.reference_body().face_count())
                })
                .collect();
            let cores = web_sys::window().map(|w| w.navigator().hardware_concurrency()).filter(|n| n.is_finite() && *n >= 1.).map(|n| n as usize);
            // If baseline measurement is unavailable, conservatively admit one worker.
            let workers = schedule::worker_count(cores, WORKER_BASELINE.get().copied().unwrap_or(512 * 1024 * 1024));
            // Only a content-named release can reuse disk entries across visits.
            let build = web_sys::window()
                .and_then(|w| w.document())
                .and_then(|d| d.query_selector("link[rel='solidcraft-wasm'][href$='_bg.wasm']").ok().flatten())
                .and_then(|e| e.get_attribute("href"))
                .filter(|s| persist && s.contains("solidcraft-web-"));
            let archive = if world.bodies.iter().all(|body| body.reference_ready() || body.has_stored_reference()) {
                None
            } else {
                app.file_load.browser_mesh_path().and_then(solidcraft_engine::io::read_design_reference_meshes)
            };
            self.0 = Some(Open {
                serial,
                stored: schedule::Stored::new(&world, archive.is_some()),
                archive,
                world,
                schedule: schedule::Schedule::new(serial, workers, work),
                workers: (0..workers).map(|_| Worker::default()).collect(),
                build,
                slot: 0,
                cached: false,
            });
        }
        let Some(open) = self.0.as_mut() else { return };
        open.advance(ctx, now);
        let done = open.world.bodies.iter().filter(|b| b.reference_ready()).count();
        let finished = open.schedule.finished() || done == open.world.bodies.len();
        app.file_load.browser_mesh_progress(serial, done, open.cached, finished);
        if finished {
            self.0 = None;
        }
        ctx.request_repaint();
    }
}

impl Open {
    fn accept(&self, worker: usize, batch: &Batch, data: &[u8]) -> Option<bool> {
        if !self.schedule.owns(worker, batch.plan.id) {
            return Some(false);
        }
        let meshes = wire::decode(data, batch.plan.indices.len())?;
        let mut accepted = true;
        for (&i, mesh) in batch.plan.indices.iter().zip(meshes) {
            accepted &= self.world.bodies.get(i).is_some_and(|b| b.reference_ready() || b.accept_reference(mesh));
        }
        Some(accepted)
    }

    fn poll(&mut self, worker: usize, batch: &mut Batch, ctx: &egui::Context, now: f64) -> Result<bool, ()> {
        if let Some(slot) = &batch.lookup {
            let entry = slot.borrow_mut().take();
            if let Some(entry) = entry {
                if let Ok(buffer) = entry {
                    let entry = buffer.to_vec();
                    // Bad disk data is a cache miss, not a failed worker.
                    if let Some(data) = batch.key.as_ref().and_then(|k| wire::checked(k, &entry))
                        && self.accept(worker, batch, data) == Some(true)
                    {
                        let _ = self.schedule.complete(worker, batch.plan.id);
                        self.cached = true;
                        return Ok(true);
                    }
                }
                batch.lookup = None;
                batch.since = now;
            }
        } else {
            if self.workers.get(worker).is_some_and(|w| w.port.is_none()) {
                let port = Port::open(ctx).map_err(|_| ())?;
                self.workers.get_mut(worker).ok_or(())?.port = Some(port);
            }
            let incoming = self.workers.get(worker).and_then(|w| w.port.as_ref()).and_then(Port::receive);
            if let Some(bytes) = incoming {
                let bytes = bytes.map_err(|_| ())?;
                match read(&bytes).map_err(|_| ())? {
                    (Kind::Ready, 0, _) if !self.workers.get(worker).is_some_and(|w| w.ready) => {
                        self.workers.get_mut(worker).ok_or(())?.ready = true;
                        batch.since = now;
                    }
                    (Kind::Meshed, job, data) if job == batch.plan.id.sequence && batch.sent => {
                        self.cached = false;
                        let accepted = self.accept(worker, batch, data).ok_or(())?;
                        let _ = self.schedule.complete(worker, batch.plan.id);
                        if accepted
                            && let Some(k) = batch.key
                            && data.len() + 32 <= files::MESH_FILE_LIMIT
                        {
                            let entry = wire::seal(&k, data);
                            let slot = batch.slot;
                            spawn_local(async move {
                                let _ = files::store_mesh(slot, &entry).await;
                            });
                        }
                        return Ok(true);
                    }
                    // A delayed duplicate has no claim on this worker's next batch.
                    (Kind::Meshed, _, _) => {}
                    _ => return Err(()),
                }
            }
            let state = self.workers.get(worker).ok_or(())?;
            if state.ready && !batch.sent {
                let port = state.port.as_ref().ok_or(())?;
                if !port.post(&frame(Kind::Mesh, batch.plan.id.sequence, &batch.input).map_err(|_| ())?) {
                    return Err(());
                }
                batch.sent = true;
                batch.since = now;
            }
        }
        // A closed worker may never send an error. Keep the old 60-second
        // inactivity timeout, independently for each lookup/start/request.
        if now - batch.since > 60. {
            return Err(());
        }
        Ok(false)
    }

    fn advance(&mut self, ctx: &egui::Context, now: f64) {
        let archive = &mut self.archive;
        if !self.stored.advance(&self.world, |body| {
            if let Some(archive) = archive {
                let _ = archive.publish(body);
            } else {
                let _ = body.publish_stored_reference();
            }
        }) {
            self.cached = true;
            return;
        }
        // Round-robin polling copies, decodes and applies only ONE packet per
        // frame, even if all workers (or disk lookups) finish together.
        if let Some(worker) = self.schedule.poll_next()
            && let Some(mut batch) = self.workers.get_mut(worker).and_then(|w| w.pending.take())
        {
            match self.poll(worker, &mut batch, ctx, now) {
                Ok(true) => {}
                Ok(false) => {
                    if let Some(state) = self.workers.get_mut(worker) {
                        state.pending = Some(batch);
                    }
                }
                Err(()) => {
                    // Drop terminates the port before returning its sources.
                    if let Some(state) = self.workers.get_mut(worker) {
                        *state = Worker::default();
                    }
                    self.schedule.fail(worker);
                }
            }
        }
        // Likewise encode at most one batch per frame, as the single worker did.
        if let Some(worker) = self.workers.iter().position(|w| w.pending.is_none()) {
            let mut input = Vec::new();
            let plan = self.schedule.start(worker, |i| {
                if input.len() > 768 * 1024 {
                    return schedule::Packed::Full;
                }
                match self.world.bodies.get(i) {
                    Some(body) if !body.reference_ready() && wire::append(&mut input, body) => schedule::Packed::Added,
                    _ => schedule::Packed::Skip,
                }
            });
            if let Some(plan) = plan {
                self.slot += 1;
                let key = self.build.as_ref().filter(|_| self.slot <= files::MESH_SLOTS).map(|b| wire::key(b, &input));
                let lookup = key.map(|_| {
                    let result = Rc::new(RefCell::new(None));
                    let out = result.clone();
                    let slot = self.slot;
                    let ctx = ctx.clone();
                    spawn_local(async move {
                        let bytes = files::load_mesh(slot).await;
                        *out.borrow_mut() = Some(bytes);
                        ctx.request_repaint();
                    });
                    result
                });
                if let Some(state) = self.workers.get_mut(worker) {
                    state.pending = Some(Batch { plan, input, key, lookup, slot: self.slot, sent: false, since: now });
                }
            }
        }
    }
}

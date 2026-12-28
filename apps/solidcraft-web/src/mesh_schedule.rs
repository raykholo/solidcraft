//! Browser-independent admission, batching and ownership of reference-mesh work.
use crate::mesh_wire;
use solidcraft_engine::doc::ModelState;

/// Drain saved definitions before admitting any worker. At most one bounded chunk is
/// inflated, decoded and published in a frame, including when every chunk is damaged.
pub struct Stored {
    indices: Vec<usize>,
}

impl Stored {
    pub fn new(world: &ModelState, archive: bool) -> Self {
        let mut seen = std::collections::HashSet::new();
        let indices = world
            .bodies
            .iter()
            .enumerate()
            .filter(|(_, body)| {
                !body.reference_ready()
                    && (archive || body.has_stored_reference())
                    && seen.insert(body.reference_id())
            })
            .map(|(i, _)| i)
            .collect();
        Self { indices }
    }

    /// True once workers may start. A bad chunk leaves its source in the normal work queue.
    pub fn advance(
        &mut self,
        world: &ModelState,
        mut publish: impl FnMut(&solidcraft_engine::doc::ModelBody),
    ) -> bool {
        if let Some(i) = self.indices.pop()
            && let Some(body) = world.bodies.get(i)
        {
            publish(body);
        }
        self.indices.is_empty()
    }
}

const MAX_WORKERS: usize = 4;
const POOL_BYTES: usize = 512 * 1024 * 1024;
// Keep the old packet sizes for six-face boxes, but limit expected work too.
// A definition above the face budget always travels alone.
const FIRST_FACES: usize = 8 * 6;
const BATCH_FACES: usize = mesh_wire::BATCH * 6;

pub fn worker_count(cores: Option<usize>, baseline_bytes: usize) -> usize {
    // Each worker instantiates the whole app: private static data, heap and the 8 MiB
    // stack (build.rs), even though Port shares the compiled Module. Measure that
    // baseline before the page builds its UI. Reserve six 16 MiB wire buffers per
    // worker for request/reply copies and meshing workspace. Budget 512 MiB for
    // the pool, always retaining the original single-worker fallback. This is an
    // admission estimate, not a bound on a kernel allocation: native-body decoding
    // and tessellation can grow the worker's retained heap.
    let cost = baseline_bytes
        .max(8 * 1024 * 1024)
        .saturating_add(6 * mesh_wire::LIMIT);
    cores
        .unwrap_or(1)
        .saturating_sub(1)
        .clamp(1, MAX_WORKERS)
        .min((POOL_BYTES / cost).max(1))
}

#[derive(Clone, Debug)]
pub struct Work {
    pub index: usize,
    priority: usize,
    faces: usize,
    retried: bool,
}

impl Work {
    pub fn new(index: usize, priority: usize, faces: usize) -> Self {
        Self {
            index,
            priority,
            faces: faces.max(1),
            retried: false,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct JobId {
    serial: u64,
    pub sequence: u64,
}

pub struct Batch {
    pub id: JobId,
    pub indices: Vec<usize>,
}

pub enum Packed {
    Added,
    Skip,
    Full,
}

struct Running {
    id: JobId,
    work: Vec<Work>,
}

pub struct Schedule {
    serial: u64,
    sequence: u64,
    cursor: usize,
    queue: Vec<Work>,
    running: Vec<Option<Running>>,
}

impl Schedule {
    pub fn new(serial: u64, workers: usize, work: Vec<Work>) -> Self {
        let mut schedule = Self {
            serial,
            sequence: 0,
            cursor: 0,
            queue: work,
            running: (0..workers.clamp(1, MAX_WORKERS)).map(|_| None).collect(),
        };
        schedule.sort();
        schedule
    }

    fn sort(&mut self) {
        // The loader has no viewport-based priority. Start costly definitions
        // first, then prefer repeated components as before; keep its reverse-index
        // order when both estimates tie.
        self.queue.sort_by_key(|w| (w.faces, w.priority, w.index));
    }

    /// Prepare at most one old-sized packet per frame. The caller supplies the
    /// existing byte limit and skips sources already filled by another reader.
    pub fn start(&mut self, worker: usize, mut pack: impl FnMut(usize) -> Packed) -> Option<Batch> {
        if self.running.get(worker)?.is_some() {
            return None;
        }
        let sequence = self.sequence.checked_add(1)?;
        let first = self.sequence == 0;
        let count = if first { 8 } else { mesh_wire::BATCH };
        let budget = if first { FIRST_FACES } else { BATCH_FACES };
        let mut work = Vec::new();
        let mut faces = 0usize;
        for _ in 0..count {
            let Some(next) = self.queue.last() else { break };
            if !work.is_empty() && next.faces > budget.saturating_sub(faces) {
                break;
            }
            match pack(next.index) {
                Packed::Full => break,
                Packed::Skip => {
                    let _ = self.queue.pop();
                }
                Packed::Added => {
                    let next = self.queue.pop()?;
                    faces = faces.saturating_add(next.faces);
                    work.push(next);
                }
            }
        }
        if work.is_empty() {
            return None;
        }
        self.sequence = sequence;
        let id = JobId {
            serial: self.serial,
            sequence,
        };
        let indices = work.iter().map(|w| w.index).collect();
        *self.running.get_mut(worker)? = Some(Running { id, work });
        Some(Batch { id, indices })
    }

    /// The page polls once per frame. Leave other completed packets in their
    /// browser inboxes; rotating also prevents a slow worker from starving peers.
    pub fn poll_next(&mut self) -> Option<usize> {
        for _ in 0..self.running.len() {
            let worker = self.cursor;
            self.cursor = (self.cursor + 1) % self.running.len();
            if self.running.get(worker).is_some_and(Option::is_some) {
                return Some(worker);
            }
        }
        None
    }

    pub fn owns(&self, worker: usize, id: JobId) -> bool {
        self.running
            .get(worker)
            .and_then(Option::as_ref)
            .is_some_and(|r| r.id == id)
    }

    /// Release a matching job after publication; duplicate and old replies own no work.
    pub fn complete(&mut self, worker: usize, id: JobId) -> bool {
        if !self.owns(worker, id) {
            return false;
        }
        self.running
            .get_mut(worker)
            .and_then(Option::take)
            .is_some()
    }

    /// Termination returns each source once. A second failure leaves that source
    /// to FileLoad's existing sliced fallback, rather than restarting forever.
    pub fn fail(&mut self, worker: usize) {
        if let Some(running) = self.running.get_mut(worker).and_then(Option::take) {
            for mut work in running.work {
                if !work.retried {
                    work.retried = true;
                    self.queue.push(work);
                }
            }
            self.sort();
        }
    }

    pub fn finished(&self) -> bool {
        self.queue.is_empty() && self.running.iter().all(Option::is_none)
    }
}

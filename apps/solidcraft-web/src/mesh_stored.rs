//! The meshes a design carries, handed to its bodies before a worker is asked for any.
use solidcraft_engine::doc::ModelState;

/// Drain saved definitions before the worker starts. At most one bounded chunk is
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
            .filter(|(_, body)| !body.reference_ready() && (archive || body.has_stored_reference()) && seen.insert(body.reference_id()))
            .map(|(i, _)| i)
            .collect();
        Self { indices }
    }

    /// True once the worker may start. A bad chunk leaves its source in the normal work queue.
    pub fn advance(&mut self, world: &ModelState, mut publish: impl FnMut(&solidcraft_engine::doc::ModelBody)) -> bool {
        if let Some(i) = self.indices.pop()
            && let Some(body) = world.bodies.get(i)
        {
            publish(body);
        }
        self.indices.is_empty()
    }
}

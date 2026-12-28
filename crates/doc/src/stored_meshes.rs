//! Optional, untrusted display packets attached to exact native definitions by the IO layer.
//! No geometry consumer reads these packets: only explicit reference publication decodes one.
use std::collections::HashMap;
use std::fmt;
use std::sync::{Arc, Mutex, OnceLock};

use solidcraft_geom::{mesh_wire, Mesh};
use solidcraft_kernel::{encoded_identity, Body, EncodedIdentity};

/// A bounded compressed chunk, decoded only when the display loader reaches it.
pub struct StoredReference {
    mesh: OnceLock<Option<Arc<Mesh>>>,
    load: Mutex<Option<Box<dyn FnOnce() -> Option<Vec<u8>> + Send>>>,
}

impl fmt::Debug for StoredReference {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("StoredReference").finish_non_exhaustive()
    }
}

impl StoredReference {
    fn mesh(&self) -> Option<Arc<Mesh>> {
        self.mesh
            .get_or_init(|| {
                let load = self.load.lock().ok()?.take()?;
                let bytes = load()?;
                let mut meshes = mesh_wire::decode(&bytes, 1)?;
                meshes.pop().map(Arc::new)
            })
            .clone()
    }
}

/// A chunk matched against native bytes, rebound to the restored body's immutable identity.
#[derive(Clone, Debug)]
pub(crate) struct BoundReference {
    identity: EncodedIdentity,
    chunk: Arc<StoredReference>,
}

impl BoundReference {
    pub(crate) fn new(body: &Body, chunk: Arc<StoredReference>) -> Self {
        Self {
            identity: encoded_identity(body),
            chunk,
        }
    }

    pub(crate) fn mesh(&self, body: &Body) -> Option<Arc<Mesh>> {
        if !self.identity.matches(body) {
            return None;
        }
        self.chunk.mesh()
    }
}

/// A saved model's native definitions and their optional lazy display chunks.
/// Weak encoding identities prevent pointer reuse and miss after a body changes.
#[derive(Debug, Default)]
pub struct StoredReferences {
    entries: HashMap<usize, Vec<(EncodedIdentity, Arc<StoredReference>)>>,
}

impl StoredReferences {
    /// Bind a checked native definition to one bounded chunk loader. The caller checks the
    /// native byte hash and mesher version before returning the packet from `load`.
    pub fn insert(
        &mut self,
        body: &Body,
        load: impl FnOnce() -> Option<Vec<u8>> + Send + 'static,
    ) -> Arc<StoredReference> {
        let identity = encoded_identity(body);
        let entry = Arc::new(StoredReference {
            mesh: OnceLock::new(),
            load: Mutex::new(Some(Box::new(load))),
        });
        self.entries
            .entry(identity.bucket())
            .or_default()
            .push((identity, entry.clone()));
        entry
    }

    /// Give another native definition with identical bytes the same lazy chunk.
    pub fn bind(&mut self, body: &Body, entry: Arc<StoredReference>) {
        let identity = encoded_identity(body);
        self.entries
            .entry(identity.bucket())
            .or_default()
            .push((identity, entry));
    }

    pub(crate) fn get(&self, body: &Body) -> Option<Arc<StoredReference>> {
        self.entries
            .get(&body.solid_id())?
            .iter()
            .find(|(id, _)| id.matches(body))
            .map(|(_, entry)| entry.clone())
    }
}

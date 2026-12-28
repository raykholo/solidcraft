//! Optional reference display chunks. The design, model and provenance never depend on these.
use super::*;
use solidcraft_doc::{stored_meshes::StoredReferences, ModelBody, ModelState};
use solidcraft_geom::mesh_wire;

const PREFIX: &str = "cache/reference/";
const MAGIC: &[u8; 8] = b"SCREF001";
const HEADER: usize = 44;
const CHUNK_LIMIT: usize = HEADER + mesh_wire::LIMIT;

thread_local! {
    static SOURCES: std::cell::RefCell<Option<Arc<ModelState>>> = const { std::cell::RefCell::new(None) };
}

/// Write optional finished reference meshes from `world` during `write`. Ordinary writers do
/// no new work and emit no new parts. The previous scope is restored on every return path.
pub fn with_reference_meshes<T>(world: Option<Arc<ModelState>>, write: impl FnOnce() -> T) -> T {
    struct Restore(Option<Arc<ModelState>>);
    impl Drop for Restore {
        fn drop(&mut self) {
            SOURCES.with(|sources| *sources.borrow_mut() = self.0.take());
        }
    }
    let _restore = Restore(SOURCES.with(|sources| sources.replace(world)));
    write()
}

fn name(hash: &[u8; 32]) -> String {
    use std::fmt::Write as _;
    let mut name = String::from(PREFIX);
    for byte in hash {
        let _ = write!(name, "{byte:02x}");
    }
    name.push_str(".bin");
    name
}

fn encode(body: &ModelBody) -> Option<([u8; 32], Vec<u8>)> {
    if crate::safe_write::cancelled() {
        return None;
    }
    let source = body.reference_body();
    let native = if source.is_mesh() {
        native_cache::encode_mesh_body(source)?
    } else {
        solidcraft_kernel::encode_native_body(source).ok()?
    };
    let hash = solidcraft_format::container::sha256(&native);
    // Reuse the reference cell, including a successfully published saved chunk. This always
    // uses display_tol, independent of the viewport quality and every occurrence's placement.
    let _ = body.publish_stored_reference();
    let mesh = body.mesh_in_place().0;
    if mesh.triangle_count() == 0 {
        return None;
    }
    let data = mesh_wire::encode(&mesh)?;
    let mut chunk = Vec::with_capacity(HEADER + data.len());
    chunk.extend(MAGIC);
    chunk.extend(solidcraft_kernel::REFERENCE_MESHER_VERSION.to_le_bytes());
    chunk.extend(hash);
    chunk.extend(data);
    (!crate::safe_write::cancelled()).then_some((hash, chunk))
}

pub(super) fn write(writer: &mut PackageWriter, budget: usize) -> Result<()> {
    let Some(world) = SOURCES.with(|sources| sources.borrow().clone()) else {
        return Ok(());
    };
    let mut cells = HashSet::new();
    let mut hashes = HashSet::new();
    let definitions: Vec<_> = world
        .bodies
        .iter()
        .filter(|b| cells.insert(b.reference_id()))
        .collect();
    // At most eight definitions are encoded together; do not hold all encoded meshes at once.
    // map_on_threads propagates the stop token/watch and guards each kernel call.
    for group in definitions.chunks(8) {
        if crate::safe_write::cancelled() {
            return Err(cancelled());
        }
        let encoded = solidcraft_kernel::map_on_threads(group, 8, |b| encode(b));
        for item in encoded {
            if crate::safe_write::cancelled() {
                return Err(cancelled());
            }
            let Some((hash, data)) = item.flatten() else {
                continue;
            };
            if hashes.insert(hash) && writer.room(1, data.len(), budget) {
                writer.part(&name(&hash), &data, true)?;
            }
        }
    }
    Ok(())
}

/// Make lazy loaders using the native slices already decoded for the saved model. Hash each
/// distinct native slice once; never re-encode it in the browser. ZIP payloads stay compressed.
pub(super) fn read<R: Read + Seek>(
    reader: &mut PackageReader<R>,
    bodies: &[solidcraft_kernel::Body],
    native: &[&[u8]],
) -> Arc<StoredReferences> {
    let mut references = StoredReferences::default();
    if !reader.has_parts_under(PREFIX) {
        return Arc::new(references);
    }
    let mut chunks = std::collections::HashMap::new();
    for (body, bytes) in bodies.iter().zip(native) {
        if crate::safe_write::cancelled() {
            break;
        }
        let hash = solidcraft_format::container::sha256(bytes);
        if let Some(chunk) = chunks.get(&hash) {
            references.bind(body, Arc::clone(chunk));
            continue;
        }
        let Some(part) = reader.deferred_display_part(&name(&hash), CHUNK_LIMIT) else {
            continue;
        };
        let chunk = references.insert(body, move || unpack(&part, &hash));
        chunks.insert(hash, chunk);
    }
    Arc::new(references)
}

fn unpack(
    part: &solidcraft_format::container::DeferredDisplayPart,
    hash: &[u8; 32],
) -> Option<Vec<u8>> {
    if crate::safe_write::cancelled() {
        return None;
    }
    let mut bytes = Vec::new();
    match part.method {
        zip::CompressionMethod::Stored => bytes.extend_from_slice(&part.bytes),
        zip::CompressionMethod::Deflated => {
            flate2::read::DeflateDecoder::new(part.bytes.as_slice())
                .take((part.expanded as u64).saturating_add(1))
                .read_to_end(&mut bytes)
                .ok()?;
        }
        _ => return None,
    }
    if !part.valid(&bytes)
        || bytes.get(..8)? != MAGIC
        || bytes.get(8..12)? != solidcraft_kernel::REFERENCE_MESHER_VERSION.to_le_bytes()
        || bytes.get(12..HEADER)? != hash
    {
        return None;
    }
    Some(bytes.get(HEADER..)?.to_vec())
}

/// Optional display chunks for an evaluated design that could not adopt its saved model.
/// Native hashing is then unavoidable and is done for only the definition being published.
pub struct ReferenceMeshArchive {
    reader: PackageReader<FileSource>,
}

/// Inspect the directory only. No native body or display chunk is decoded here.
pub fn read_design_reference_meshes(path: &str) -> Option<ReferenceMeshArchive> {
    let source = open_regular_file(path).ok()?;
    let reader = PackageReader::new(source).ok()?;
    reader
        .has_parts_under(PREFIX)
        .then_some(ReferenceMeshArchive { reader })
}

impl ReferenceMeshArchive {
    /// Match, read and publish at most one bounded reference chunk. Missing or damaged data
    /// leaves the existing mesher responsible for this definition.
    pub fn publish(&mut self, body: &ModelBody) -> bool {
        if body.reference_ready() {
            return true;
        }
        if body.has_stored_reference() {
            return body.publish_stored_reference();
        }
        if crate::safe_write::cancelled() {
            return false;
        }
        let source = body.reference_body();
        let native = if source.is_mesh() {
            native_cache::encode_mesh_body(source)
        } else {
            solidcraft_kernel::encode_native_body(source).ok()
        };
        let Some(native) = native else { return false };
        let hash = solidcraft_format::container::sha256(&native);
        let Some(part) = self.reader.deferred_display_part(&name(&hash), CHUNK_LIMIT) else {
            return false;
        };
        let Some(bytes) = unpack(&part, &hash) else {
            return false;
        };
        let Some(mut meshes) = mesh_wire::decode(&bytes, 1) else {
            return false;
        };
        meshes
            .pop()
            .is_some_and(|mesh| body.accept_stored_reference(mesh))
    }
}

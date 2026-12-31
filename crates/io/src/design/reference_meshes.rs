//! Optional reference display chunks. The design, model and provenance never depend on these.
use super::*;
use solidcraft_doc::{ModelBody, ModelState, stored_meshes::StoredReferences};
use solidcraft_format::container::DeferredDisplayPart;
use solidcraft_geom::mesh_wire;

const PREFIX: &str = "cache/reference/";
const MAGIC: &[u8; 8] = b"SCREF002";
/// The magic, the mesher's version (4 bytes) and the digest of the exact body's bytes (32).
const KEY: usize = 44;
/// The key, how long the body's summary is (4 bytes), and the summary's digest (32). The summary
/// follows, then the mesh.
const HEADER: usize = KEY + 36;
/// The longest summary read; a body with a longer one is decoded when its design is opened.
const FACTS_LIMIT: usize = 16 << 20;
const CHUNK_LIMIT: usize = HEADER + FACTS_LIMIT + mesh_wire::LIMIT;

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
    let native = if source.is_mesh() { native_cache::encode_mesh_body(source)? } else { solidcraft_kernel::encode_native_body(source).ok()? };
    let hash = solidcraft_format::container::sha256(&native);
    // Reuse the reference cell, including a successfully published saved chunk. This always
    // uses display_tol, independent of the viewport quality and every occurrence's placement.
    let _ = body.publish_stored_reference();
    let mesh = body.mesh_in_place().0;
    if mesh.triangle_count() == 0 {
        return None;
    }
    let data = mesh_wire::encode(&mesh)?;
    let chunk = chunk(&hash, &summary(&native).unwrap_or_default(), &data)?;
    (!crate::safe_write::cancelled()).then_some((hash, chunk))
}

/// The summary a stored body is opened from without being decoded. `None` for a mesh body, which
/// is read whole when the design is opened, and for a body the kernel gives none of.
fn summary(native: &[u8]) -> Option<Vec<u8>> {
    if native_cache::is_mesh_body(native) {
        return None;
    }
    solidcraft_kernel::stored_body_facts(native).filter(|facts| facts.len() <= FACTS_LIMIT)
}

/// The part of the body whose bytes have the digest `hash`: its summary and its encoded mesh,
/// either of them empty where there is none.
fn chunk(hash: &[u8; 32], facts: &[u8], mesh: &[u8]) -> Option<Vec<u8>> {
    let mut chunk = Vec::with_capacity(HEADER.saturating_add(facts.len()).saturating_add(mesh.len()));
    chunk.extend(MAGIC);
    chunk.extend(solidcraft_kernel::REFERENCE_MESHER_VERSION.to_le_bytes());
    chunk.extend(hash);
    chunk.extend(u32::try_from(facts.len()).ok()?.to_le_bytes());
    chunk.extend(solidcraft_format::container::sha256(facts));
    chunk.extend(facts);
    chunk.extend(mesh);
    Some(chunk)
}

/// The bodies of a saved model: their bytes, and where each distinct one is in them.
pub(super) type SavedBodies = (Vec<u8>, Vec<std::ops::Range<usize>>);

/// The bodies of the model cache being written, when this save writes finished meshes.
pub(super) fn saved_bodies(manifest: &[u8], payload: &[u8]) -> Option<SavedBodies> {
    SOURCES.with(|sources| sources.borrow().is_some()).then(|| native_cache::written_bodies(manifest, payload)).flatten()
}

/// Write the part of each body `world` shows, then, for the other bodies of the saved model (the
/// ones only an earlier step of the timeline has), a part with the summary alone: they are not
/// drawn, and are not decoded to open the design either.
pub(super) fn write(writer: &mut PackageWriter, budget: usize, saved: Option<&SavedBodies>) -> Result<()> {
    let Some(world) = SOURCES.with(|sources| sources.borrow().clone()) else {
        return Ok(());
    };
    let mut cells = HashSet::new();
    let mut hashes = HashSet::new();
    let definitions: Vec<_> = world.bodies.iter().filter(|b| cells.insert(b.reference_id())).collect();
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
    let Some((data, places)) = saved else { return Ok(()) };
    for group in places.chunks(8) {
        if crate::safe_write::cancelled() {
            return Err(cancelled());
        }
        let encoded = solidcraft_kernel::map_on_threads(group, 8, |place| {
            let native = data.get(place.clone())?;
            let hash = solidcraft_format::container::sha256(native);
            if hashes.contains(&hash) {
                return None;
            }
            Some((hash, chunk(&hash, &summary(native)?, &[])?))
        });
        for (hash, data) in encoded.into_iter().flatten().flatten() {
            if writer.room(1, data.len(), budget) {
                writer.part(&name(&hash), &data, true)?;
            }
        }
    }
    Ok(())
}

/// The optional part of each of a saved model's native slices, still compressed.
#[derive(Default)]
pub(super) struct Found(Vec<Option<([u8; 32], Arc<DeferredDisplayPart>)>>);

/// Look up the optional part of each native slice of the saved model. Hash each slice once; never
/// re-encode it in the browser. A design without such parts hashes nothing.
pub(super) fn find<R: Read + Seek>(reader: &mut PackageReader<R>, native: &[&[u8]]) -> Found {
    if !reader.has_parts_under(PREFIX) {
        return Found::default();
    }
    let hashes = solidcraft_kernel::map_on_threads(native, 16, |bytes| solidcraft_format::container::sha256(bytes));
    let mut parts = std::collections::HashMap::new();
    let found = hashes.into_iter().map(|hash| {
        let hash = hash?;
        let part = parts.entry(hash).or_insert_with(|| reader.deferred_display_part(&name(&hash), CHUNK_LIMIT).map(Arc::new));
        part.as_ref().map(|part| (hash, Arc::clone(part)))
    });
    Found(found.collect())
}

impl Found {
    /// The body of slice `index`, at `range` of the saved model's `payload`, known from its
    /// summary and not decoded. `None` where there is no summary, or it is damaged, stale, or
    /// another body's: the body is then decoded as in a design without these parts.
    pub(super) fn unread_body(&self, index: usize, payload: &Arc<Vec<u8>>, range: std::ops::Range<usize>) -> Option<solidcraft_kernel::Body> {
        let (hash, part) = self.0.get(index)?.as_ref()?;
        let facts = facts(part, hash)?;
        solidcraft_kernel::stored_native_body(Arc::clone(payload), range, &facts).inspect_err(|e| log::warn!("{e}")).ok()
    }

    /// Lazy loaders of the meshes, one for each of `bodies` (a slice's body each) that has a part.
    pub(super) fn references(self, bodies: &[solidcraft_kernel::Body]) -> Arc<StoredReferences> {
        let mut references = StoredReferences::default();
        let mut chunks = std::collections::HashMap::new();
        for (body, (hash, part)) in bodies.iter().zip(self.0).filter_map(|(body, found)| Some((body, found?))) {
            if let Some(chunk) = chunks.get(&hash) {
                references.bind(body, Arc::clone(chunk));
                continue;
            }
            let chunk = references.insert(body, move || unpack(&part, &hash));
            chunks.insert(hash, chunk);
        }
        Arc::new(references)
    }
}

/// The part's bytes as they are expanded, at most one more than it says it has.
fn expanded(part: &DeferredDisplayPart) -> Option<Box<dyn Read + '_>> {
    match part.method {
        zip::CompressionMethod::Stored => Some(Box::new(part.bytes.as_slice())),
        zip::CompressionMethod::Deflated => {
            Some(Box::new(flate2::read::DeflateDecoder::new(part.bytes.as_slice()).take((part.expanded as u64).saturating_add(1))))
        }
        _ => None,
    }
}

/// Whether a part that starts with `head` was made from the exact body whose bytes have the digest
/// `hash`, by this build's mesher.
fn belongs(head: &[u8], hash: &[u8; 32]) -> bool {
    head.get(..8) == Some(MAGIC.as_slice())
        && head.get(8..12) == Some(solidcraft_kernel::REFERENCE_MESHER_VERSION.to_le_bytes().as_slice())
        && head.get(12..KEY) == Some(hash.as_slice())
}

/// How long the summary is that a part with this `head` holds.
fn facts_length(head: &[u8]) -> Option<usize> {
    let length = head.get(KEY..KEY + 4)?.first_chunk::<4>()?;
    usize::try_from(u32::from_le_bytes(*length)).ok().filter(|n| *n <= FACTS_LIMIT)
}

/// The summary in `part`, expanding no more of the part than that. Its own digest is checked: the
/// ZIP checksum covers the mesh too.
fn facts(part: &DeferredDisplayPart, hash: &[u8; 32]) -> Option<Vec<u8>> {
    let mut bytes = expanded(part)?;
    let mut head = [0; HEADER];
    bytes.read_exact(&mut head).ok()?;
    let length = facts_length(&head).filter(|n| *n > 0 && belongs(&head, hash))?;
    let mut facts = Vec::new();
    bytes.take(length as u64).read_to_end(&mut facts).ok()?;
    let whole = facts.len() == length && head.get(KEY + 4..) == Some(solidcraft_format::container::sha256(&facts).as_slice());
    whole.then_some(facts)
}

fn unpack(part: &DeferredDisplayPart, hash: &[u8; 32]) -> Option<Vec<u8>> {
    if crate::safe_write::cancelled() {
        return None;
    }
    let mut bytes = Vec::new();
    expanded(part)?.read_to_end(&mut bytes).ok()?;
    if !part.valid(&bytes) || !belongs(&bytes, hash) {
        return None;
    }
    // A body that is never shown has a summary and no mesh.
    let mesh = bytes.get(HEADER.checked_add(facts_length(&bytes)?)?..)?;
    (!mesh.is_empty()).then(|| mesh.to_vec())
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
    reader.has_parts_under(PREFIX).then_some(ReferenceMeshArchive { reader })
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
        let native = if source.is_mesh() { native_cache::encode_mesh_body(source) } else { solidcraft_kernel::encode_native_body(source).ok() };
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
        meshes.pop().is_some_and(|mesh| body.accept_stored_reference(mesh))
    }
}

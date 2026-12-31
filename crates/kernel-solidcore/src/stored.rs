//! Bodies a design file stores, known but not loaded.
//!
//! A design that carries its finished meshes is shown without its exact bodies: a body is opened
//! from a summary of it ([`Facts`]: its topology, boxes, tolerance, and how it moves, all worked
//! out from its record when the file was written) and what it carries (colour, paint, split lines,
//! face sources, history). Its record stays in the file's bytes ([`StoredCell`]) and is decoded the
//! first time anything reads it ([`crate::body::RecordCell::arc`]), once, for every copy of the
//! body. From then on the record answers everything, as for a body read when the design was opened.
//!
//! The summary holds nothing measured on triangles, and nothing here tells one face from another:
//! a pick, a measure, a name or an operation reads the record. Whoever keeps a summary keeps it
//! with the digest of the very bytes it was made from.

use std::ops::Range;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

use solidcore_record::Vec3;
use solidcore_record::brep::{Brep, envelope};
use solidcore_record::native as file;
use solidcraft_geom::Aabb3;
use solidcraft_kernel_api::{HeldEdge, HeldFace, HeldLoop, HeldRegion, HeldShell, HeldTopology};

use crate::body::{Body, Movable, RecordCell};
use crate::topology::{Topology, canonical, of_record, record_topology};
use crate::{KernelError, Result};

/// The first eight bytes of a summary. The number goes up when anything a summary says is worked
/// out otherwise ([`Facts::of`]): an older one is then not read, and the body is loaded at opening.
const MAGIC: &[u8; 8] = b"SCKNOW01";

fn bad(what: &str) -> KernelError {
    KernelError::Invalid(format!("a stored body's summary: {what}"))
}

/// What a stored body's file says of its record, for questions that need no geometry.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Facts {
    pub(crate) topology: Topology,
    /// The record's own tolerance.
    pub(crate) tolerance: f64,
    /// [`Brep::heap_bytes`] of the record, where the file was written.
    pub(crate) heap_bytes: usize,
    /// The box of [`Body::outline_bounds`]; empty for a record with no vertex and no edge.
    pub(crate) outline: Aabb3,
    /// The box of [`Body::edge_point_bounds`]; `None` where none is proved.
    pub(crate) edge_bounds: Option<Aabb3>,
    pub(crate) movable: Movable,
    /// [`crate::placement::near_origin`] of the record.
    pub(crate) near_origin: bool,
    /// [`crate::rigor::blend_face_indices`] of the record.
    pub(crate) blends: Vec<usize>,
}

impl Facts {
    /// The facts of `body`, just decoded from its file. `None` for a body that is not opened from a
    /// summary: a mesh body, one another kernel holds, one read with a note of its own, or one
    /// whose topology does not number back to itself.
    fn of(body: &Body) -> Option<Facts> {
        let RecordCell::Ready(record) = &body.record else { return None };
        if body.is_mesh() || body.import_note.is_some() {
            return None;
        }
        let topology = record_topology(record);
        if canonical(&of_record(record)).ok()?.0 != topology {
            return None;
        }
        Some(Facts {
            topology,
            tolerance: record.tolerance,
            heap_bytes: record.heap_bytes(),
            outline: crate::body::record_outline(record),
            edge_bounds: crate::body::record_edge_bounds(record),
            movable: Movable::of(record),
            near_origin: crate::placement::near_origin(record),
            blends: crate::rigor::blend_face_indices(record),
        })
    }
}

/// Where a stored body's bytes are: a range of the file's payload, shared by its bodies.
type Source = (Arc<Vec<u8>>, Range<usize>);

/// A stored body and its record once read ([`RecordCell::Stored`]).
pub(crate) struct StoredCell {
    facts: Facts,
    /// Let go once the record is read.
    source: Mutex<Option<Source>>,
    made: OnceLock<Made>,
    decodes: AtomicU32,
}

/// What came of decoding a stored body.
struct Made {
    record: Arc<Brep>,
    /// Why there is no record, when there is none.
    failure: Option<String>,
}

impl std::fmt::Debug for StoredCell {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("StoredCell")
            .field("faces", &self.facts.topology.faces.len())
            .field("made", &self.made.get().is_some())
            .finish_non_exhaustive()
    }
}

impl StoredCell {
    fn new(facts: Facts, source: Source) -> StoredCell {
        StoredCell { facts, source: Mutex::new(Some(source)), made: OnceLock::new(), decodes: AtomicU32::new(0) }
    }

    /// The record, decoded the first time it is read; a second thread asking meanwhile waits for it.
    /// Bytes that do not decode read as an empty record, and every operation on the body is refused
    /// with why ([`StoredCell::failure`], [`Body::require_brep`]).
    pub(crate) fn record(&self) -> &Arc<Brep> {
        &self
            .made
            .get_or_init(|| {
                self.decodes.fetch_add(1, Ordering::Relaxed);
                let source = self.source.lock().unwrap_or_else(PoisonError::into_inner).take();
                let read = || {
                    let (payload, range) = source.as_ref().ok_or_else(|| bad("its bytes were let go"))?;
                    let bytes = payload.get(range.clone()).ok_or_else(|| bad("its bytes are past the file's"))?;
                    match crate::decode_native_body(bytes)?.record {
                        RecordCell::Ready(record) => Ok(record),
                        RecordCell::Moved(_) | RecordCell::Held(_) | RecordCell::Stored(_) => Err(bad("its bytes hold no record")),
                    }
                };
                // Kept for every later read, so no stop of the work that asks first reaches it.
                match crate::guard("stored body", || crate::held::unstopped("the record of a stored body", read)) {
                    Ok(record) => {
                        log::debug!("the exact geometry of a stored body of {} faces is loaded", record.faces.len());
                        Made { record, failure: None }
                    }
                    Err(e) => {
                        let why = format!("the body stored in the design could not be read ({e})");
                        log::error!("{why}");
                        Made { record: Arc::new(crate::body::empty_record()), failure: Some(why) }
                    }
                }
            })
            .record
    }

    /// The record, if it was read.
    pub(crate) fn made(&self) -> Option<&Arc<Brep>> {
        self.made.get().map(|made| &made.record)
    }

    /// What the file says of the body, until its record is read.
    pub(crate) fn unread_facts(&self) -> Option<&Facts> {
        self.made.get().is_none().then_some(&self.facts)
    }

    /// Why the body has no record, once it was read and gave none.
    pub(crate) fn failure(&self) -> Option<&str> {
        self.made.get().and_then(|made| made.failure.as_deref())
    }

    /// How many times the record was decoded.
    pub(crate) fn decodes(&self) -> u32 {
        self.decodes.load(Ordering::Relaxed)
    }
}

/// The summary [`stored_native_body`] opens the body of `native` from ([`crate::encode_native_body`]'s
/// bytes). It is worked out from those bytes read back, so it says what a body read from them says.
/// `None` for a body that has none and is read when its design is opened: one another kernel stored,
/// or one that reads back with a note.
#[must_use]
pub fn stored_body_facts(native: &[u8]) -> Option<Vec<u8>> {
    if native.starts_with(crate::native::HELD_MAGIC) {
        return None;
    }
    let made = crate::guard("stored body summary", || {
        let body = crate::decode_native_body(native)?;
        Facts::of(&body).map(|facts| write(&facts, &body, native)).transpose()
    });
    made.unwrap_or_else(|e| {
        log::warn!("a stored body gets no summary: {e}");
        None
    })
}

/// The body at `range` of `payload` (its [`crate::encode_native_body`] bytes), opened from its
/// summary `facts` ([`stored_body_facts`]) with its record left unread until something asks for it.
/// The caller has matched the summary to the bytes by their digest. The summary is untrusted:
/// every count and index in it is checked.
///
/// # Errors
/// A summary that does not hold together, or a range past the payload: the body is then read from
/// its bytes as it always was.
pub fn stored_native_body(payload: Arc<Vec<u8>>, range: Range<usize>, facts: &[u8]) -> Result<Body> {
    crate::guard("open stored body", || {
        if payload.get(range.clone()).is_none_or(<[u8]>::is_empty) {
            return Err(bad("its bytes are past the file's"));
        }
        let (facts, size, metadata) = read(facts)?;
        let cell = StoredCell::new(facts, (payload, range));
        let mut body = Body { record: RecordCell::Stored(Arc::new(cell)), size, ..Body::bare(crate::body::empty_record(), None) };
        crate::native::apply_metadata(&mut body, metadata)?;
        Ok(body)
    })
}

/// How [`Movable`] is written.
fn movable_code(movable: Movable) -> u32 {
    match movable {
        Movable::No => 0,
        Movable::Exactly => 1,
        Movable::Any => 2,
    }
}

/// The bytes of a summary, little-endian: numbers as 32 bits, lengths as 64-bit floats.
struct Out(Vec<u8>);

impl Out {
    fn word(&mut self, n: u32) {
        self.0.extend(n.to_le_bytes());
    }

    fn count(&mut self, n: usize) -> Result<()> {
        self.word(u32::try_from(n).map_err(|_| bad("a list longer than 32 bits count"))?);
        Ok(())
    }

    fn id(&mut self, id: u64) -> Result<()> {
        self.word(u32::try_from(id).map_err(|_| bad("an item past 32 bits"))?);
        Ok(())
    }

    fn number(&mut self, x: f64) {
        self.0.extend(x.to_le_bytes());
    }

    fn ids(&mut self, ids: &[u64]) -> Result<()> {
        self.count(ids.len())?;
        ids.iter().try_for_each(|&id| self.id(id))
    }

    /// Items with which way each is used.
    fn oriented(&mut self, items: &[(u64, bool)]) -> Result<()> {
        self.count(items.len())?;
        items.iter().try_for_each(|&(id, forward)| {
            self.id(id)?;
            self.word(u32::from(forward));
            Ok(())
        })
    }

    /// A box, or that there is none to give.
    fn bounds(&mut self, b: Option<&Aabb3>) {
        let b = b.filter(|b| !b.is_empty());
        self.word(u32::from(b.is_some()));
        if let Some(b) = b {
            for x in [b.min.x, b.min.y, b.min.z, b.max.x, b.max.y, b.max.z] {
                self.number(x);
            }
        }
    }
}

fn write(facts: &Facts, body: &Body, native: &[u8]) -> Result<Vec<u8>> {
    let mut out = Out(MAGIC.to_vec());
    out.word(movable_code(facts.movable));
    out.word(u32::from(facts.near_origin));
    out.number(facts.tolerance);
    out.number(body.size);
    out.0.extend((facts.heap_bytes as u64).to_le_bytes());
    out.bounds(Some(&facts.outline));
    out.word(u32::from(facts.edge_bounds.is_some()));
    out.bounds(facts.edge_bounds.as_ref());
    out.ids(&facts.blends.iter().map(|&f| f as u64).collect::<Vec<_>>())?;
    let topology = of_record(body.record());
    out.count(topology.regions.len())?;
    for region in &topology.regions {
        out.word(u32::from(region.void));
        out.count(region.shells.len())?;
        for shell in &region.shells {
            match shell {
                HeldShell::Faces { faces, wires } => {
                    out.word(0);
                    out.oriented(faces)?;
                    out.ids(wires)?;
                }
                HeldShell::Wire { edges } => {
                    out.word(1);
                    out.ids(edges)?;
                }
                HeldShell::Vertex { vertex } => {
                    out.word(2);
                    out.id(*vertex)?;
                }
            }
        }
    }
    out.count(topology.faces.len())?;
    for face in &topology.faces {
        out.count(face.loops.len())?;
        for l in &face.loops {
            match l {
                HeldLoop::Edges(edges) => {
                    out.word(0);
                    out.oriented(edges)?;
                }
                HeldLoop::Vertex(v) => {
                    out.word(1);
                    out.id(*v)?;
                }
            }
        }
    }
    out.count(topology.edges.len())?;
    for edge in &topology.edges {
        for v in edge.vertices {
            out.id(v)?;
        }
    }
    let metadata = serde_json::to_value(crate::native::encoded_metadata(body)?).map_err(|e| bad(&e.to_string()))?;
    file::write_value(&metadata, &mut out.0).map_err(|e| bad(&e.to_string()))?;
    // One that would not be read back, or that outweighs the body, is not worth keeping.
    if out.0.len() > native.len().saturating_mul(2).saturating_add(4096) || read(&out.0)?.0 != *facts {
        return Err(bad("it does not read back as it was written"));
    }
    Ok(out.0)
}

/// A summary's bytes as they are read: every list is as long as the bytes left can hold.
struct In<'a>(&'a [u8]);

impl In<'_> {
    fn bytes<const N: usize>(&mut self) -> Result<[u8; N]> {
        let (taken, rest) = self.0.split_first_chunk::<N>().ok_or_else(|| bad("it ends too soon"))?;
        self.0 = rest;
        Ok(*taken)
    }

    fn word(&mut self) -> Result<u32> {
        self.bytes().map(u32::from_le_bytes)
    }

    fn flag(&mut self) -> Result<bool> {
        match self.word()? {
            0 => Ok(false),
            1 => Ok(true),
            _ => Err(bad("a yes or no that is neither")),
        }
    }

    fn id(&mut self) -> Result<u64> {
        self.word().map(u64::from)
    }

    fn number(&mut self) -> Result<f64> {
        let x = f64::from_le_bytes(self.bytes()?);
        if x.is_finite() { Ok(x) } else { Err(bad("a number that is not finite")) }
    }

    /// A list of items of four bytes or more each.
    fn list<T>(&mut self, item: impl Fn(&mut Self) -> Result<T>) -> Result<Vec<T>> {
        let count = self.word()? as usize;
        if count.saturating_mul(4) > self.0.len() {
            return Err(bad("a list longer than its bytes"));
        }
        (0..count).map(|_| item(self)).collect()
    }

    fn oriented(&mut self) -> Result<Vec<(u64, bool)>> {
        self.list(|i| Ok((i.id()?, i.flag()?)))
    }

    fn bounds(&mut self) -> Result<Aabb3> {
        if !self.flag()? {
            return Ok(Aabb3::EMPTY);
        }
        let mut corner = || Ok::<_, KernelError>(Vec3::new(self.number()?, self.number()?, self.number()?));
        let (min, max) = (corner()?, corner()?);
        if min.x > max.x || min.y > max.y || min.z > max.z {
            return Err(bad("a box inside out"));
        }
        Ok(Aabb3 { min, max })
    }
}

fn read(bytes: &[u8]) -> Result<(Facts, f64, envelope::Metadata)> {
    let mut i = In(bytes);
    if i.bytes::<8>()? != *MAGIC {
        return Err(bad("another version of it"));
    }
    let movable = match i.word()? {
        0 => Movable::No,
        1 => Movable::Exactly,
        2 => Movable::Any,
        _ => return Err(bad("how the body moves")),
    };
    let near_origin = i.flag()?;
    let (tolerance, size) = (i.number()?, i.number()?);
    if tolerance < 0.0 || size < 0.0 {
        return Err(bad("a length below zero"));
    }
    let heap_bytes = usize::try_from(u64::from_le_bytes(i.bytes()?)).unwrap_or(usize::MAX);
    let outline = i.bounds()?;
    let proved = i.flag()?;
    let edge_bounds = i.bounds()?;
    let blends = i.list(|i| Ok(i.word()? as usize))?;
    let regions = i.list(|i| {
        let void = i.flag()?;
        let shells = i.list(|i| {
            Ok(match i.word()? {
                0 => HeldShell::Faces { faces: i.oriented()?, wires: i.list(In::id)? },
                1 => HeldShell::Wire { edges: i.list(In::id)? },
                2 => HeldShell::Vertex { vertex: i.id()? },
                _ => return Err(bad("a shell of no kind")),
            })
        })?;
        Ok(HeldRegion { shells, void })
    })?;
    let loops = i.list(|i| {
        i.list(|i| {
            Ok(match i.word()? {
                0 => HeldLoop::Edges(i.oriented()?),
                1 => HeldLoop::Vertex(i.id()?),
                _ => return Err(bad("a loop of no kind")),
            })
        })
    })?;
    let faces: Vec<HeldFace> = loops.into_iter().zip(0u64..).map(|(loops, id)| HeldFace { id, loops }).collect();
    let ends = i.list(|i| Ok([i.id()?, i.id()?]))?;
    let edges: Vec<HeldEdge> = ends.into_iter().zip(0u64..).map(|(vertices, id)| HeldEdge { id, vertices }).collect();
    let (nf, ne) = (faces.len(), edges.len());
    // The walk checks every index and that nothing is left over; numbered as it was written, so an
    // index means the same face or edge here and in the record.
    let (topology, numbering) = canonical(&HeldTopology { regions, faces, edges })?;
    let in_order = |ids: &[u64]| ids.iter().copied().eq(0..ids.len() as u64);
    if !in_order(&numbering.face_ids) || !in_order(&numbering.edge_ids) || !in_order(&numbering.vertex_ids) {
        return Err(bad("its faces and edges are not in order"));
    }
    if blends.iter().any(|&f| f >= nf) || !blends.is_sorted_by(|a, b| a < b) {
        return Err(bad("a blend face it does not have"));
    }
    let mut budget = file::MAX_VALUES;
    let metadata = file::read_value(&mut i.0, &mut budget).map_err(|e| bad(&e.to_string()))?;
    if !i.0.is_empty() {
        return Err(bad("something after its end"));
    }
    let metadata: envelope::Metadata = serde_json::from_value(metadata).map_err(|e| bad(&e.to_string()))?;
    file::check_carried(&metadata, &file::Runtime { size, coarse_missing: None }, nf, ne).map_err(|e| bad(&e.to_string()))?;
    let facts = Facts { topology, tolerance, heap_bytes, outline, edge_bounds: proved.then_some(edge_bounds), movable, near_origin, blends };
    Ok((facts, size, metadata))
}

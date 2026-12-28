//! Lossless reference display meshes, shared by design caches and browser workers.
//! Counts are bounded by both the packet and the consumer's buffer limits.
use cad_values::Vec3;

use crate::{Mesh, MeshBufferLimits};

/// Maximum bytes in a worker packet or one stored mesh chunk.
pub const LIMIT: usize = 16 * 1024 * 1024;
/// Maximum meshes in a worker packet.
pub const BATCH: usize = 32;

fn valid(mesh: &Mesh) -> bool {
    mesh.buffers_within(MeshBufferLimits {
        positions: 1_000_000,
        triangles: 1_000_000,
        edges: 100_000,
        stations: 1_000_000,
        faces: usize::MAX,
        unowned_face: None,
    })
}

/// Exact encoded length, checked before allocating an output packet.
pub fn encoded_len(mesh: &Mesh) -> Option<usize> {
    if !valid(mesh) {
        return None;
    }
    let mut length = 32usize;
    length = length.checked_add(mesh.positions.len().checked_mul(24)?)?;
    length = length.checked_add(mesh.normals.len().checked_mul(24)?)?;
    length = length.checked_add(mesh.triangle_count().checked_mul(16)?)?;
    for edge in &mesh.edges {
        length = length
            .checked_add(4)?
            .checked_add(edge.len().checked_mul(24)?)?;
    }
    for flags in [&mesh.seams, &mesh.smooth_edges, &mesh.sharp_edges] {
        length = length.checked_add(flags.len())?;
    }
    for faces in &mesh.edge_faces {
        length = length
            .checked_add(4)?
            .checked_add(faces.len().checked_mul(4)?)?;
    }
    (length <= LIMIT).then_some(length)
}

/// Encode every display buffer without quantisation or float conversion.
pub fn encode(mesh: &Mesh) -> Option<Vec<u8>> {
    let mut bytes = Vec::with_capacity(encoded_len(mesh)?);
    write(&mut bytes, mesh);
    Some(bytes)
}

fn points(output: &mut Vec<u8>, data: &[Vec3]) {
    output.extend((data.len() as u32).to_le_bytes());
    for p in data {
        for x in [p.x, p.y, p.z] {
            output.extend(x.to_le_bytes());
        }
    }
}

fn write(out: &mut Vec<u8>, mesh: &Mesh) {
    points(out, &mesh.positions);
    points(out, &mesh.normals);
    out.extend((mesh.triangle_count() as u32).to_le_bytes());
    for (t, f) in mesh.triangle_indices().iter().zip(&mesh.tri_face) {
        for v in t {
            out.extend(v.to_le_bytes());
        }
        out.extend(f.to_le_bytes());
    }
    // The formerly unused high bit preserves mesh-body outline pickability. Native worker
    // packets retain their original bytes; their edge count is always below this bit.
    out.extend(
        ((mesh.edges.len() as u32) | (u32::from(mesh.display_only_edges) << 31)).to_le_bytes(),
    );
    for edge in &mesh.edges {
        points(out, edge);
    }
    for flags in [&mesh.seams, &mesh.smooth_edges, &mesh.sharp_edges] {
        out.extend((flags.len() as u32).to_le_bytes());
        out.extend(flags.iter().copied().map(u8::from));
    }
    out.extend((mesh.edge_faces.len() as u32).to_le_bytes());
    for faces in &mesh.edge_faces {
        out.extend((faces.len() as u32).to_le_bytes());
        for f in faces {
            out.extend(f.to_le_bytes());
        }
    }
}

/// Bounded byte reader for the worker's native-body requests too.
pub struct Reader<'a>(pub &'a [u8]);
impl<'a> Reader<'a> {
    /// Whether the complete packet has been consumed.
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// Consume exactly this many bytes, or refuse a truncated packet.
    pub fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        let (a, b) = self.0.split_at_checked(n)?;
        self.0 = b;
        Some(a)
    }
    fn word(&mut self) -> Option<u32> {
        Some(u32::from_le_bytes(self.take(4)?.try_into().ok()?))
    }
    fn number(&mut self) -> Option<f64> {
        Some(f64::from_le_bytes(self.take(8)?.try_into().ok()?))
    }
    /// Read a bounded count whose complete buffer is already present.
    pub fn count(&mut self, width: usize, limit: usize) -> Option<usize> {
        let n = self.word()? as usize;
        (n <= limit && n.checked_mul(width)? <= self.0.len()).then_some(n)
    }
    fn points(&mut self) -> Option<Vec<Vec3>> {
        (0..self.count(24, 1_000_000)?)
            .map(|_| Some(Vec3::new(self.number()?, self.number()?, self.number()?)))
            .collect()
    }
    fn mesh(&mut self) -> Option<Mesh> {
        let mut mesh = Mesh {
            positions: self.points()?,
            normals: self.points()?,
            ..Mesh::default()
        };
        for _ in 0..self.count(16, 1_000_000)? {
            mesh.push_triangle([self.word()?, self.word()?, self.word()?], self.word()?);
        }
        let edges = self.word()?;
        mesh.display_only_edges = edges & (1 << 31) != 0;
        let edges = (edges & !(1 << 31)) as usize;
        if edges > 100_000 || edges.checked_mul(4)? > self.0.len() {
            return None;
        }
        for _ in 0..edges {
            mesh.edges.push(self.points()?);
        }
        for flags in [
            &mut mesh.seams,
            &mut mesh.smooth_edges,
            &mut mesh.sharp_edges,
        ] {
            let len = self.count(1, mesh.edges.len())?;
            for &v in self.take(len)? {
                if v > 1 {
                    return None;
                }
                flags.push(v != 0);
            }
        }
        for _ in 0..self.count(4, mesh.edges.len())? {
            mesh.edge_faces.push(
                (0..self.count(4, 2)?)
                    .map(|_| self.word())
                    .collect::<Option<_>>()?,
            );
        }
        valid(&mesh).then_some(mesh)
    }
}

/// Decode at most one bounded worker packet. Trailing bytes are refused.
pub fn decode(bytes: &[u8], n: usize) -> Option<Vec<Mesh>> {
    if bytes.len() > LIMIT || !(1..=BATCH).contains(&n) {
        return None;
    }
    let mut reader = Reader(bytes);
    let meshes = (0..n).map(|_| reader.mesh()).collect::<Option<Vec<_>>>()?;
    reader.0.is_empty().then_some(meshes)
}

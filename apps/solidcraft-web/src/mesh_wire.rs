//! Private, lossless transfer of reference meshes between instances of the same web build.
//! Each request contains immutable native definitions, never editable session state.
//! The cache and worker share the decoder. No count in a reply is trusted for allocation.
use sha2::{Digest, Sha256};
use solidcraft_engine::{doc::ModelBody, kernel};

pub use solidcraft_engine::geom::mesh_wire::{BATCH, LIMIT, decode};
use solidcraft_engine::geom::mesh_wire::{Reader, encode};

/// Bind a cache entry to this app build and the exact ordered source bytes.
pub fn key(build: &str, input: &[u8]) -> [u8; 32] {
    Sha256::new().chain_update(b"SC-reference-v2").chain_update(build).chain_update(input).finalize().into()
}

pub fn seal(key: &[u8; 32], bytes: &[u8]) -> Vec<u8> {
    let mut entry = Sha256::new().chain_update(key).chain_update(bytes).finalize().to_vec();
    entry.extend(bytes);
    entry
}

pub fn checked<'a>(key: &[u8; 32], entry: &'a [u8]) -> Option<&'a [u8]> {
    let (sum, bytes) = entry.split_at_checked(32)?;
    (bytes.len() <= LIMIT && sum == &Sha256::new().chain_update(key).chain_update(bytes).finalize()[..]).then_some(bytes)
}

pub fn append(request: &mut Vec<u8>, body: &ModelBody) -> bool {
    let Ok(data) = kernel::encode_native_body(body.reference_body()) else { return false };
    if data.len().saturating_add(4) > LIMIT.saturating_sub(request.len()) {
        return false;
    }
    request.extend((data.len() as u32).to_le_bytes());
    request.extend(data);
    true
}

pub fn generate(input: &[u8]) -> Option<Vec<u8>> {
    if input.is_empty() || input.len() > LIMIT {
        return None;
    }
    let mut reader = Reader(input);
    let mut out = Vec::new();
    for _ in 0..BATCH {
        let len = reader.count(1, LIMIT)?;
        let body = kernel::decode_native_body(reader.take(len)?).ok()?;
        let model = ModelBody::new(String::new(), body, 0);
        let mesh = model.mesh_in_place().0;
        if mesh.triangle_count() > LIMIT / 16
            || mesh.positions.len() > LIMIT / 48
            || mesh.triangle_count() != mesh.tri_face.len()
            || mesh.display_only_edges
        {
            return None;
        }
        let encoded = encode(&mesh)?;
        if encoded.len() > LIMIT.saturating_sub(out.len()) {
            return None;
        }
        out.extend(encoded);
        if reader.is_empty() {
            return Some(out);
        }
    }
    None
}

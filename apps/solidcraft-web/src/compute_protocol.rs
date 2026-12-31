//! Private wire for the browser Form CAD worker.
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]

use solidcraft_engine::forms_prototype::BrowserTransform;
use solidcraft_engine::forms_prototype::validation::BrowserCheck;
#[cfg(target_arch = "wasm32")]
use solidcraft_ui_egui::forms_prototype::BrowserPreview;
#[cfg(target_arch = "wasm32")]
use solidcraft_ui_egui::preview::BrowserGearPreview;

pub mod mesh_schedule;
pub mod mesh_wire;

const MAGIC: &[u8; 4] = b"SCF1";
const HEADER: usize = 13;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Ready,
    Check,
    Checked,
    Failed,
    Preview,
    Previewed,
    Transform,
    Transformed,
    Mesh,
    Meshed,
    /// History commands to evaluate ahead of the page ([`solidcraft_engine::browser_ahead`]).
    Ahead,
    Aheaded,
    Gear,
    GearPreviewed,
}
impl Kind {
    fn byte(self) -> u8 {
        match self {
            Self::Ready => 0,
            Self::Check => 1,
            Self::Checked => 2,
            Self::Failed => 3,
            Self::Preview => 4,
            Self::Previewed => 5,
            Self::Transform => 6,
            Self::Transformed => 7,
            Self::Mesh => 8,
            Self::Meshed => 9,
            Self::Ahead => 10,
            Self::Aheaded => 11,
            Self::Gear => 12,
            Self::GearPreviewed => 13,
        }
    }

    fn max_payload(self) -> usize {
        match self {
            Self::Ready | Self::Failed => 0,
            Self::Mesh | Self::Meshed => mesh_wire::LIMIT,
            Self::Ahead => solidcraft_engine::browser_ahead::MAX_REQUEST,
            Self::Aheaded => solidcraft_engine::browser_ahead::MAX_REPLY,
            Self::Check | Self::Checked => BrowserCheck::MAX_PAYLOAD,
            Self::Transform => BrowserTransform::MAX_REQUEST,
            Self::Transformed => BrowserTransform::MAX_REPLY,
            #[cfg(target_arch = "wasm32")]
            Self::Preview => BrowserPreview::MAX_REQUEST,
            #[cfg(target_arch = "wasm32")]
            Self::Previewed => BrowserPreview::MAX_REPLY,
            #[cfg(target_arch = "wasm32")]
            Self::Gear => BrowserGearPreview::MAX_REQUEST,
            #[cfg(target_arch = "wasm32")]
            Self::GearPreviewed => BrowserGearPreview::MAX_REPLY,
            #[cfg(not(target_arch = "wasm32"))]
            Self::Preview | Self::Previewed | Self::Gear | Self::GearPreviewed => BrowserCheck::MAX_PAYLOAD,
        }
    }
}
pub fn frame(kind: Kind, id: u64, payload: &[u8]) -> Result<Vec<u8>, &'static str> {
    if payload.len() > kind.max_payload() {
        return Err("Form CAD worker payload exceeds its transfer limit");
    }
    let mut bytes = Vec::with_capacity(HEADER + payload.len());
    bytes.extend(MAGIC);
    bytes.push(kind.byte());
    bytes.extend(id.to_le_bytes());
    bytes.extend_from_slice(payload);
    Ok(bytes)
}
pub fn read(bytes: &[u8]) -> Result<(Kind, u64, &[u8]), &'static str> {
    if !bytes.starts_with(MAGIC) {
        return Err("unsupported Form CAD worker protocol");
    }
    let (header, payload) = bytes.split_at_checked(HEADER).ok_or("incomplete Form CAD worker frame")?;
    let id = u64::from_le_bytes(header.get(5..).and_then(|value| value.try_into().ok()).ok_or("missing Form CAD worker job ID")?);
    let kind = match (header.get(4), id, payload.is_empty()) {
        (Some(0), 0, true) => Kind::Ready,
        (Some(1), 1.., false) => Kind::Check,
        (Some(2), 1.., false) => Kind::Checked,
        (Some(3), 0, true) => Kind::Failed,
        (Some(4), 1.., false) => Kind::Preview,
        (Some(5), 1.., false) => Kind::Previewed,
        (Some(6), 1.., false) => Kind::Transform,
        (Some(7), 1.., false) => Kind::Transformed,
        (Some(8), 1.., false) => Kind::Mesh,
        (Some(9), 1.., false) => Kind::Meshed,
        (Some(10), 1.., false) => Kind::Ahead,
        (Some(11), 1.., false) => Kind::Aheaded,
        (Some(12), 1.., false) => Kind::Gear,
        (Some(13), 1.., false) => Kind::GearPreviewed,
        _ => return Err("invalid Form CAD worker frame"),
    };
    if payload.len() > kind.max_payload() {
        return Err("Form CAD worker payload exceeds its transfer limit");
    }
    Ok((kind, id, payload))
}

#[cfg(target_arch = "wasm32")]
pub fn frame_bytes(value: wasm_bindgen::JsValue) -> Result<Vec<u8>, &'static str> {
    use wasm_bindgen::JsCast;
    let bytes: js_sys::Uint8Array = value.dyn_into().map_err(|_| "Form CAD worker frame must be bytes")?;
    let maximum = BrowserPreview::MAX_REPLY
        .max(BrowserTransform::MAX_REQUEST)
        .max(BrowserTransform::MAX_REPLY)
        .max(BrowserGearPreview::MAX_REQUEST)
        .max(BrowserGearPreview::MAX_REPLY)
        .max(BrowserCheck::MAX_PAYLOAD)
        .max(mesh_wire::LIMIT)
        .max(solidcraft_engine::browser_ahead::MAX_REPLY);
    if bytes.length() as usize > HEADER + maximum {
        return Err("Form CAD worker frame exceeds its transfer limit");
    }
    Ok(bytes.to_vec())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn direction_job_identity_and_size_are_checked() {
        let request = frame(Kind::Check, u64::MAX, b"exact source").unwrap();
        assert_eq!(read(&request), Ok((Kind::Check, u64::MAX, b"exact source".as_slice())));
        assert!(read(&request[..HEADER - 1]).is_err());
        assert!(read(&frame(Kind::Check, 0, b"exact source").unwrap()).is_err());
        assert!(frame(Kind::Ready, 0, b"unexpected payload").is_err());
        assert!(frame(Kind::Check, 1, &vec![0; BrowserCheck::MAX_PAYLOAD + 1]).is_err());
        let mut oversized = frame(Kind::Check, 1, b"request").unwrap();
        oversized.resize(HEADER + BrowserCheck::MAX_PAYLOAD + 1, 0);
        assert!(read(&oversized).is_err());
        let request = frame(Kind::Preview, 1, b"preview").unwrap();
        assert_eq!(read(&request), Ok((Kind::Preview, 1, b"preview".as_slice())));
    }

    #[test]
    fn transform_request_and_reply_have_bounded_distinct_wire_kinds() {
        for (kind, limit) in [(Kind::Transform, BrowserTransform::MAX_REQUEST), (Kind::Transformed, BrowserTransform::MAX_REPLY)] {
            let bytes = frame(kind, 27, b"qualified transform").unwrap();
            assert_eq!(read(&bytes), Ok((kind, 27, b"qualified transform".as_slice())));
            assert!(read(&frame(kind, 0, b"missing job identity").unwrap()).is_err());
            assert!(read(&frame(kind, 27, &[]).unwrap()).is_err());
            assert!(frame(kind, 27, &vec![0; limit + 1]).is_err());
            let mut oversized = bytes;
            oversized.resize(HEADER + limit + 1, 0);
            assert!(read(&oversized).is_err());
        }
    }

    #[test]
    fn gear_preview_request_and_reply_check_job_identity_and_transfer_bounds() {
        for kind in [Kind::Gear, Kind::GearPreviewed] {
            let bytes = frame(kind, 31, b"gear preview").unwrap();
            assert_eq!(read(&bytes), Ok((kind, 31, b"gear preview".as_slice())));
            assert!(read(&frame(kind, 0, b"missing job identity").unwrap()).is_err());
            assert!(read(&frame(kind, 31, &[]).unwrap()).is_err());
            assert!(frame(kind, 31, &vec![0; kind.max_payload() + 1]).is_err());
            let mut oversized = bytes;
            oversized.resize(HEADER + kind.max_payload() + 1, 0);
            assert!(read(&oversized).is_err());
        }
        assert_ne!(Kind::Gear.byte(), Kind::GearPreviewed.byte());
        assert_ne!(Kind::Gear.byte(), Kind::Preview.byte());
    }

    #[test]
    fn mesh_batches_preserve_reference_buffers_and_reject_stale_or_truncated_data() {
        use super::mesh_wire::*;
        use solidcraft_engine::{
            doc::ModelBody,
            kernel::{self, api::record::Vec3},
        };
        let make = || ModelBody::new("box".into(), kernel::box_solid(Vec3::ZERO, Vec3::new(1., 2., 3.)).unwrap(), 1);
        let mut request = Vec::new();
        assert!(append(&mut request, &make()));
        let response = generate(&request).unwrap();
        let k = key("build", &request);
        let mut cache = seal(&k, &response);
        assert!(checked(&key("other", &request), &cache).is_none());
        assert!(checked(&key("build", b"other"), &cache).is_none());
        let mut batch = decode(checked(&k, &cache).unwrap(), 1).unwrap();
        let body = make();
        assert!(!body.reference_ready());
        assert!(body.accept_reference(batch.pop().unwrap()));
        assert!(body.reference_ready());
        assert_eq!(format!("{:?}", body.mesh_in_place().0), format!("{:?}", make().mesh_in_place().0));
        cache[32] ^= 1;
        assert!(checked(&k, &cache).is_none());
        assert!(decode(&[255; 16], 1).is_none());
        assert!(decode(&response, 2).is_none());
        assert!(decode(&response[..response.len() - 1], 1).is_none());
        assert!(generate(&request[..request.len() - 1]).is_none());
    }

    #[test]
    fn mesh_pool_reserves_a_page_core_and_bounds_private_worker_memory() {
        use super::mesh_schedule::worker_count;
        let mib = 1024 * 1024;
        assert_eq!(worker_count(None, 8 * mib), 1);
        for cores in [0, 1, 2] {
            assert_eq!(worker_count(Some(cores), 8 * mib), 1);
        }
        assert_eq!(worker_count(Some(3), 8 * mib), 2);
        assert_eq!(worker_count(Some(64), 8 * mib), 4);
        assert_eq!(worker_count(Some(64), 160 * mib), 2);
        assert_eq!(worker_count(Some(64), usize::MAX), 1);
        for cores in 1..=64 {
            for baseline in [0, 8 * mib, 64 * mib, 160 * mib] {
                let count = worker_count(Some(cores), baseline);
                assert!((1..=4).contains(&count));
                assert!(count <= cores.saturating_sub(1).max(1));
                assert!(count * (baseline.max(8 * mib) + 6 * mesh_wire::LIMIT) <= 512 * mib);
            }
        }
    }

    #[test]
    fn mesh_batches_start_hardest_definitions_then_prefer_repeated_components() {
        use super::mesh_schedule::{Packed, Schedule, Work};
        let work = vec![Work::new(0, 1, 300), Work::new(1, 9, 20), Work::new(2, 1, 20), Work::new(3, 1, 20)];
        let mut schedule = Schedule::new(1, 2, work);
        let first = schedule.start(0, |_| Packed::Added).unwrap();
        assert_eq!(first.indices, [0], "hardest first, regardless of repeated-component count");
        let second = schedule.start(1, |_| Packed::Added).unwrap();
        assert_eq!(second.indices, [1, 3, 2], "component priority and original tie order for equal cost");
        assert!(schedule.start(0, |_| Packed::Added).is_none(), "one batch per worker");
        assert!(schedule.start(2, |_| Packed::Added).is_none(), "worker bound");
    }

    #[test]
    fn mesh_batch_face_and_count_bounds_isolate_one_hard_body() {
        use super::mesh_schedule::{Packed, Schedule, Work};
        let mut work: Vec<_> = (0..100).map(|i| Work::new(i, 1, 6)).collect();
        work.push(Work::new(100, 1, 10_000));
        let mut schedule = Schedule::new(1, 2, work);
        let hard = schedule.start(0, |_| Packed::Added).unwrap();
        assert_eq!(hard.indices, [100], "easy bodies do not wait for the hard body's packet");
        let easy = schedule.start(1, |_| Packed::Added).unwrap();
        assert_eq!(easy.indices.len(), mesh_wire::BATCH);
        assert!(schedule.complete(1, easy.id));
        assert!(!schedule.finished(), "hard body remains in flight");
        let mut seen = easy.indices;
        while let Some(batch) = schedule.start(1, |_| Packed::Added) {
            assert!(batch.indices.len() <= mesh_wire::BATCH);
            assert!(batch.indices.len() * 6 <= 192);
            assert!(schedule.complete(1, batch.id));
            seen.extend(batch.indices);
        }
        seen.sort_unstable();
        assert_eq!(seen, (0..100).collect::<Vec<_>>());
        assert!(schedule.complete(0, hard.id));
        assert!(schedule.finished());
        let mut first = Schedule::new(1, 1, (0..20).map(|i| Work::new(i, 1, 10)).collect());
        assert_eq!(first.start(0, |_| Packed::Added).unwrap().indices.len(), 4, "first packet's 48-face budget");
        let mut light = Schedule::new(1, 1, (0..100).map(|i| Work::new(i, 1, 1)).collect());
        let batch = light.start(0, |_| Packed::Added).unwrap();
        assert_eq!(batch.indices.len(), 8, "first packet's old count bound");
        assert!(light.complete(0, batch.id));
        assert_eq!(light.start(0, |_| Packed::Added).unwrap().indices.len(), mesh_wire::BATCH);
    }

    #[test]
    fn mesh_packet_byte_limit_defers_sources_without_dropping_or_reordering_them() {
        use super::mesh_schedule::{Packed, Schedule, Work};
        let mut schedule = Schedule::new(1, 1, (0..4).map(|i| Work::new(i, 1, 6)).collect());
        let mut added = false;
        let first = schedule
            .start(0, |_| {
                if added {
                    Packed::Full
                } else {
                    added = true;
                    Packed::Added
                }
            })
            .unwrap();
        assert_eq!(first.indices, [3]);
        assert!(schedule.complete(0, first.id));
        let second = schedule.start(0, |i| if i == 1 { Packed::Skip } else { Packed::Added }).unwrap();
        assert_eq!(second.indices, [2, 0], "only already-ready or unsupported sources are skipped");
        assert!(schedule.complete(0, second.id));
        assert!(schedule.finished());
    }

    #[test]
    fn failed_or_closed_mesh_worker_returns_its_bodies_only_once() {
        use super::mesh_schedule::{Packed, Schedule, Work};
        let mut schedule = Schedule::new(7, 2, vec![Work::new(0, 1, 1_000), Work::new(1, 1, 2_000)]);
        let failed = schedule.start(0, |_| Packed::Added).unwrap();
        let healthy = schedule.start(1, |_| Packed::Added).unwrap();
        schedule.fail(0);
        schedule.fail(0); // Duplicate error/timeout notification after termination.
        assert!(!schedule.complete(0, failed.id));
        assert!(schedule.complete(1, healthy.id), "a failed worker cannot discard its peer's result");
        let retry = schedule.start(1, |_| Packed::Added).unwrap();
        assert_eq!(retry.indices, failed.indices);
        assert_ne!(retry.id, failed.id);
        assert!(!schedule.complete(1, failed.id), "the terminated port's reply owns nothing");
        schedule.fail(1);
        schedule.fail(1);
        assert!(schedule.finished(), "second failure releases the existing sliced fallback");
        assert!(schedule.start(0, |_| Packed::Added).is_none(), "no third attempt or duplicated queue entries");
    }

    #[test]
    fn mesh_replies_from_an_old_design_or_an_already_completed_job_are_ignored() {
        use super::mesh_schedule::{Packed, Schedule, Work};
        let mut old = Schedule::new(10, 1, vec![Work::new(0, 1, 6)]);
        let stale = old.start(0, |_| Packed::Added).unwrap();
        let mut current = Schedule::new(11, 1, vec![Work::new(0, 1, 6)]);
        let active = current.start(0, |_| Packed::Added).unwrap();
        assert_eq!(stale.id.sequence, active.id.sequence);
        assert!(!current.complete(0, stale.id), "design generation also identifies a job");
        assert!(!current.finished());
        assert!(current.complete(0, active.id));
        assert!(!current.complete(0, active.id), "publish only once");
        assert!(current.finished());
    }

    #[test]
    fn simultaneous_mesh_results_are_polled_one_packet_per_frame_in_turn() {
        use super::mesh_schedule::{Packed, Schedule, Work};
        let mut schedule = Schedule::new(1, 4, (0..4).map(|i| Work::new(i, 1, 1_000)).collect());
        let batches: Vec<_> = (0..4).map(|worker| schedule.start(worker, |_| Packed::Added).unwrap()).collect();
        // All four replies are available. Like the page, ask for one packet each
        // frame; the other workers retain ownership until their own turn.
        for frame in 0..4 {
            let worker = schedule.poll_next().unwrap();
            assert_eq!(worker, frame);
            assert!(schedule.complete(worker, batches[worker].id));
            for (waiting, batch) in batches.iter().enumerate().skip(frame + 1) {
                assert!(schedule.owns(waiting, batch.id));
            }
        }
        assert_eq!(schedule.poll_next(), None);
        assert!(schedule.finished());
        let mut schedule = Schedule::new(2, 2, (0..2).map(|i| Work::new(i, 1, 1_000)).collect());
        let _ = schedule.start(0, |_| Packed::Added).unwrap();
        let _ = schedule.start(1, |_| Packed::Added).unwrap();
        assert_eq!(schedule.poll_next(), Some(0));
        assert_eq!(schedule.poll_next(), Some(1), "a worker without a reply cannot starve its peer");
        assert_eq!(schedule.poll_next(), Some(0));
    }
    #[test]
    fn saved_meshes_publish_one_definition_per_frame_before_any_worker_is_started() {
        use super::mesh_schedule::{Packed, Schedule, Stored, Work};
        use kernel::api::record::Vec3;
        use solidcraft_engine::{doc, geom, io, kernel};
        let document = doc::Document::new("stored meshes");
        // A synthetic saved model is unnecessary here: exercise the public archive path too,
        // which covers a design whose model cache was absent or could not be adopted.
        let mut world = doc::ModelState::default();
        for i in 0..24 {
            let body = kernel::box_solid(Vec3::ZERO, Vec3::new(i as f64 + 1., 2., 3.)).unwrap_or_else(|e| panic!("body {i}: {e}"));
            world.bodies.push(doc::ModelBody::new(format!("Body{i}"), body, 1));
        }
        let source = std::sync::Arc::new(world);
        let bytes = io::with_reference_meshes(Some(source.clone()), || io::write_design_container(&document)).unwrap();
        let path = std::env::temp_dir().join(format!("solidcraft-web-stored-meshes-{}.sc", std::process::id()));
        std::fs::write(&path, bytes).unwrap();
        let mut archive = io::read_design_reference_meshes(path.to_str().unwrap()).unwrap();
        let mut cold = doc::ModelState::default();
        for body in &source.bodies {
            cold.bodies.push(doc::ModelBody::new(body.name.clone(), body.body.clone(), 1));
        }
        let mut stored = Stored::new(&cold, true);
        let mut schedule = Schedule::new(1, 4, (0..cold.bodies.len()).map(|i| Work::new(i, 1, 6)).collect());
        for frame in 0..cold.bodies.len() {
            let finished = stored.advance(&cold, |body| {
                assert!(archive.publish(body), "frame {frame}");
            });
            assert_eq!(cold.bodies.iter().filter(|body| body.reference_ready()).count(), frame + 1);
            assert_eq!(finished, frame + 1 == cold.bodies.len());
            assert_eq!(schedule.poll_next(), None, "frame {frame}: no worker admitted before saved publication");
        }
        let mut worker_starts = 0;
        for worker in 0..4 {
            let batch = schedule.start(worker, |i| {
                if cold.bodies[i].reference_ready() {
                    Packed::Skip
                } else {
                    worker_starts += 1;
                    Packed::Added
                }
            });
            assert!(batch.is_none());
        }
        assert_eq!(worker_starts, 0, "all matches: no request or Port::open is needed");
        for (i, (saved, body)) in source.bodies.iter().zip(&cold.bodies).enumerate() {
            let expected = geom::mesh_wire::encode(&saved.mesh_in_place().0).unwrap_or_else(|| panic!("body {i}: source"));
            let actual = geom::mesh_wire::encode(&body.mesh_in_place().0).unwrap_or_else(|| panic!("body {i}: published"));
            assert_eq!(actual, expected, "body {i}");
        }
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn adopted_model_meshes_are_published_before_scheduling_only_the_unmatched_definitions() {
        use super::mesh_schedule::{Packed, Schedule, Stored, Work};
        use kernel::api::record::Vec3;
        use solidcraft_engine::{Session, geom, io, kernel};
        let mut session = Session::default();
        for i in 0..18 {
            session
                .execute("solid.box", &serde_json::json!({"length": i + 1, "width": 2, "height": 3, "operation": "new"}))
                .unwrap_or_else(|e| panic!("body {i}: {e}"));
        }
        let source = session.world_state().unwrap();
        let bytes = io::with_reference_meshes(Some(source.clone()), || session.design_container(io::DesignCompression::Fast, false, true)).unwrap();
        let opened = io::read_design_geometry(&bytes).unwrap();
        assert_eq!(opened.bodies.len(), 18);
        let mut world = (*opened).clone();
        world.bodies.push(solidcraft_engine::doc::ModelBody::new("Edited".into(), kernel::box_solid(Vec3::ZERO, Vec3::new(99., 2., 3.)).unwrap(), 1));
        let mut stored = Stored::new(&world, false);
        let mut schedule = Schedule::new(4, 4, (0..world.bodies.len()).map(|i| Work::new(i, 1, 6)).collect());
        for frame in 0..18 {
            let finished = stored.advance(&world, |body| {
                assert!(body.publish_stored_reference(), "frame {frame}");
            });
            assert_eq!(world.bodies.iter().filter(|body| body.reference_ready()).count(), frame + 1);
            assert_eq!(finished, frame == 17);
            assert_eq!(schedule.poll_next(), None);
        }
        let batch = schedule.start(0, |i| if world.bodies[i].reference_ready() { Packed::Skip } else { Packed::Added }).unwrap();
        assert_eq!(batch.indices, [18], "only the edited definition reaches a worker");
        for (i, body) in world.bodies.iter().take(18).enumerate() {
            let actual = geom::mesh_wire::encode(&body.mesh_in_place().0).unwrap_or_else(|| panic!("body {i}: published"));
            let expected = geom::mesh_wire::encode(&source.bodies[i].mesh_in_place().0).unwrap_or_else(|| panic!("body {i}: source"));
            assert_eq!(actual, expected, "body {i}");
        }
    }
}

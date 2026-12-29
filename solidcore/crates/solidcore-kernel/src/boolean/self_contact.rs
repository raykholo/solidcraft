//! The lines along which a solid touches one of its own faces from inside that face, put back
//! into the face for a boolean ([`put_back_contact_lines`]) (not upstream).
//!
//! A groove closed at both ends whose tip runs along the bottom face of a block leaves the block
//! touching itself along the tip, with the bottom face on both sides of the line. The merge
//! handles that as one edge with the groove's two walls and the bottom face twice. But the line
//! bounds no area of the bottom face, so every boolean ends by taking it out of there
//! (`topology::brep::p3::remove_slit_loops_where_solids_touch`), and the tip is left as an edge
//! between the walls alone. A cut whose own bottom lies on the block's then splits its bottom face
//! along the tip while the block's stays whole: beside the tip the two do not match, and which side
//! of the cut's bottom is inside the block is read from the walls alone, which gives the wrong
//! answer (tangency-labs/solidcraft#39221: a face with open edges was kept, and the cut was
//! refused).
//!
//! A notch open at one end is not harmed. Its tip reaches the bottom face's outer loop, and only
//! inner loops are taken out.
//!
//! Deviations: not upstream.

use crate::boolean::apart::boxes_meet;
use crate::boolean::api_brep::{glue_self_touching_edges, Cracks};
use crate::error::{native_failure, Result};
use crate::geom::extent3d::Extent3d;
use crate::intersect::point_class::PointClassType;
use crate::kernel::Kernel;
use crate::nurbs::b_spline_surface_n_lib::p2::OrientType;
use crate::query::face::p1::{probe, proved_face_box};
use crate::topology::brep::p2::ArenaNotifyState;
use crate::topology::brep::p5::{make_edge_in_face, EdgeInFace};
use crate::topology::brep::p9::make_vertex_loop;
use crate::topology::edgeuse::p3::curve_face_gap_bound;
use crate::topology::face::p2::classify_free_curve_on_face;
use crate::topology::{edge, vertex, Brep, EdgeId, FaceId, VertexId};

const OP: &str = "boolean::self_contact";

/// Draws each edge of `b` that lies inside a face it does not bound into that face, as a line of
/// no area with the face on both of its sides, and glues it to the edge: one edge then has every
/// face that meets there, the form the merge handles. Only edges and faces whose boxes meet the
/// box of `near`, the other operand, are looked at. Returns whether any line was put back.
///
/// An edge lies inside a face when its whole curve is proved within the edge's tolerance of the
/// face's surface (`curve_face_gap_bound`) and the face's own split of the curve
/// ([`classify_free_curve_on_face`]) gives one piece, inside the face, with each end inside it or
/// at one of its vertices. A line that only crosses the face, runs along its boundary or leaves it
/// is not one, and neither is one for which either answer is not certain.
///
/// All or nothing: where a line cannot be drawn or glued, or drawing one would part the face in
/// two, `b` is put back as it was and the answer is `false`.
///
/// # Errors
///
/// A cancellation, a spent work budget and the errors that stand for no upstream status
/// ([`native_failure`]); `b` is as it was then too.
pub fn put_back_contact_lines(k: &mut Kernel, b: &mut Brep, near: &Brep) -> Result<bool> {
    let reach = held_box(k, near)?;
    let faces = faces_near(k, b, reach.as_ref())?;
    if faces.is_empty() {
        return Ok(false);
    }
    let Ok(saved) = b.snapshot() else {
        return Ok(false);
    };
    let ub = k.upstream_ub_passed.clone();
    let editing = b.editing_enabled();
    b.set_editing_enabled(true);
    let put_back = drawn_and_glued(k, b, &faces, reach.as_ref());
    b.set_editing_enabled(editing);
    if matches!(put_back, Ok(true)) {
        return Ok(true);
    }
    b.restore(saved);
    k.upstream_ub_passed = ub;
    Ok(native_failure(put_back)?.unwrap_or(false))
}

/// The two steps of [`put_back_contact_lines`] on `b`, which its caller puts back unless the
/// answer is `true`: every line was glued to the edge it was drawn for, and there was one.
fn drawn_and_glued(
    k: &mut Kernel,
    b: &mut Brep,
    faces: &[(FaceId, Option<Extent3d>)],
    reach: Option<&Extent3d>,
) -> Result<bool> {
    let mut state = ArenaNotifyState::with_attributes_of(b);
    let drawn = draw_contact_lines(k, b, &mut state, faces, reach);
    state.restore_attributes(b)?;
    let Some(drawn) = drawn? else {
        return Ok(false);
    };
    if drawn.is_empty() {
        return Ok(false);
    }
    b.refresh_cached_topology();
    glue_self_touching_edges(k, b, Cracks::Glued)?;
    let left: std::collections::BTreeSet<EdgeId> = b.edge_list().iter().copied().collect();
    Ok(drawn
        .iter()
        .all(|(e, line)| !(left.contains(e) && left.contains(line))))
}

/// Draws the lines of [`put_back_contact_lines`]: each edge drawn for, with the line's own edge.
/// `None` where a line parted a face in two, which a line inside one never does.
fn draw_contact_lines(
    k: &mut Kernel,
    b: &mut Brep,
    state: &mut ArenaNotifyState,
    faces: &[(FaceId, Option<Extent3d>)],
    reach: Option<&Extent3d>,
) -> Result<Option<Vec<(EdgeId, EdgeId)>>> {
    let mut drawn = Vec::new();
    for e in b.edge_list().to_vec() {
        k.check_cancelled(OP)?;
        let own = edge::faces(b, e, None)?;
        let (Some(start), Some(end)) = edge::start_end_vertices(b, e)? else {
            continue;
        };
        // a wire bounds nothing, and a closed edge's one vertex does not say how a copy runs
        if own.is_empty() || start == end {
            continue;
        }
        let held = edge_box(k, b, e)?;
        if !boxes_meet(held.as_ref(), reach) {
            continue;
        }
        for (f, face_box) in faces {
            if own.contains(f) || !boxes_meet(held.as_ref(), face_box.as_ref()) {
                continue;
            }
            let Some([first, last]) = ends_inside(k, b, e, *f)? else {
                continue;
            };
            let made = draw_line(k, b, state, (e, *f), [(start, first), (end, last)])?;
            let (Some(line), None) = (made.edge, made.face) else {
                return Ok(None);
            };
            drawn.push((e, line));
        }
    }
    Ok(Some(drawn))
}

/// Where edge `e` lies inside face `f` ([`put_back_contact_lines`]): for its start and its end, the
/// vertex of `f` it is at, `None` for an end inside the face. `None` where it does not lie so.
fn ends_inside(
    k: &Kernel,
    b: &mut Brep,
    e: EdgeId,
    f: FaceId,
) -> Result<Option<[Option<VertexId>; 2]>> {
    let record = b.edge(e)?;
    let tol = record.tolerance.max(b.tolerance());
    let interval = record.interval;
    let Some(curve) = record.curve.as_ref() else {
        return Ok(None);
    };
    let gap = probe(curve_face_gap_bound(
        k,
        b,
        (curve, &interval),
        f,
        tol,
        [tol, tol],
    ))?;
    if !gap.flatten().is_some_and(|gap| gap <= tol) {
        return Ok(None);
    }
    let curve = curve.clone_for_evaluation()?;
    let runs = probe(classify_free_curve_on_face(
        k, b, f, &curve, interval, tol, false,
    ))?;
    let Some([run]) = runs.as_deref() else {
        return Ok(None);
    };
    if run.mid != PointClassType::Face {
        return Ok(None);
    }
    let end = |class: PointClassType, at: Option<VertexId>| match (class, at) {
        (PointClassType::Face, _) => Some(None),
        (PointClassType::Vertex, Some(v)) => Some(Some(v)),
        _ => None,
    };
    let start = end(run.start.0, run.start_vertex);
    let last = end(run.end.0, run.end_vertex);
    Ok(start.zip(last).map(|(start, last)| [start, last]))
}

/// Draws a copy of `e`'s curve into `f` from the first of `ends` to the second: each the edge's own
/// vertex, and the vertex of `f` that end is at; where there is none, one is made in the face.
fn draw_line(
    k: &mut Kernel,
    b: &mut Brep,
    state: &mut ArenaNotifyState,
    (e, f): (EdgeId, FaceId),
    ends: [(VertexId, Option<VertexId>); 2],
) -> Result<EdgeInFace> {
    let record = b.edge(e)?;
    let (tol, interval) = (record.tolerance, record.interval);
    let Some(curve) = record.curve.clone() else {
        return Ok(EdgeInFace::default());
    };
    let [start, end] = ends;
    let start = vertex_in_face(b, state, f, start)?;
    let end = vertex_in_face(b, state, f, end)?;
    let mut made = EdgeInFace::default();
    make_edge_in_face(
        k,
        b,
        true,
        Some(f),
        Some(start),
        Some(end),
        curve,
        None,
        interval,
        OrientType::Same,
        tol,
        &mut made,
        Some(&mut state.env(None)),
    )?;
    Ok(made)
}

/// The vertex of `f` an end of a line is at (`there`), else one made in the face where the edge's
/// own is, with its tolerance.
fn vertex_in_face(
    b: &mut Brep,
    state: &mut ArenaNotifyState,
    f: FaceId,
    (own, there): (VertexId, Option<VertexId>),
) -> Result<VertexId> {
    if let Some(there) = there {
        return Ok(there);
    }
    let (point, reach) = (vertex::point(b, own)?, vertex::tolerance(b, own)?);
    let (_, made) = make_vertex_loop(b, f, point, OrientType::Opposite, &mut state.env(None))?;
    vertex::set_tolerance(b, made, reach, true, true)?;
    Ok(made)
}

/// The faces of `b` whose proved boxes meet `reach`, each with its box; a face without one is
/// taken to reach everywhere.
fn faces_near(
    k: &Kernel,
    b: &Brep,
    reach: Option<&Extent3d>,
) -> Result<Vec<(FaceId, Option<Extent3d>)>> {
    let mut scratch = None;
    let mut near = Vec::new();
    for &f in b.face_list() {
        k.check_cancelled(OP)?;
        let held = proved_face_box(k, b, f, &mut scratch)?;
        if boxes_meet(held.as_ref(), reach) {
            near.push((f, held));
        }
    }
    Ok(near)
}

/// A box that holds every face of `b`; `None` where a face has no proved box.
fn held_box(k: &Kernel, b: &Brep) -> Result<Option<Extent3d>> {
    let mut scratch = None;
    let mut held = Extent3d::new();
    for &f in b.face_list() {
        k.check_cancelled(OP)?;
        let Some(face) = proved_face_box(k, b, f, &mut scratch)? else {
            return Ok(None);
        };
        held = held.union(&face);
    }
    Ok((!held.has_negative_volume()).then_some(held))
}

/// A box that holds `e` within its tolerance; `None` where its curve has no certified one.
fn edge_box(k: &Kernel, b: &Brep, e: EdgeId) -> Result<Option<Extent3d>> {
    let record = b.edge(e)?;
    let Some(curve) = record.curve.as_ref() else {
        return Ok(None);
    };
    let held = probe(curve.certified_bounding_box(k, &record.interval))?.flatten();
    Ok(held.map(|mut held| {
        held.expand_absolute(record.tolerance);
        held
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::boolean::api_brep::boolean_difference;
    use crate::geom::axis2_placement::Axis2Placement;
    use crate::math::Point3;
    use crate::primitive::api_primitives::create_box;
    use crate::topology::brep::p5::transform;

    /// The edges whose two ends lie on the line of the given `x` and z = 0, each with how many
    /// faces it bounds and how many edge uses it has.
    fn along_the_tip(b: &Brep, x: f64) -> Vec<(usize, usize)> {
        let on_line = |v: Option<VertexId>| {
            let p = vertex::point(b, v.unwrap()).unwrap();
            (p.x - x).abs() < 1e-9 && p.z.abs() < 1e-9
        };
        b.edge_list()
            .iter()
            .filter(|&&e| {
                let (start, end) = edge::start_end_vertices(b, e).unwrap();
                on_line(start) && on_line(end)
            })
            .map(|&e| {
                let faces = edge::faces(b, e, None).unwrap().len();
                (faces, b.edge(e).unwrap().edgeuses.len())
            })
            .collect()
    }

    /// What cuts a V groove over 1 < y < 5 whose tip runs along the line of `x` and z = 0: a box on
    /// its edge.
    fn vee_at(k: &mut Kernel, x: f64) -> Brep {
        let mut vee = create_box(k, Point3::ZERO, 5.0, 4.0, 5.0).unwrap();
        let half = core::f64::consts::FRAC_1_SQRT_2;
        let turned = Axis2Placement::new(
            Point3::new(x, 1.0, 0.0),
            Point3::new(half, 0.0, half),
            Point3::Y,
        );
        transform(k, &mut vee, &turned, None, false).unwrap();
        vee
    }

    /// tangency-labs/solidcraft#39221: a 10 x 6 x 3 block with a V groove over 1 < y < 5 whose tip
    /// lies on the bottom face. The boolean that makes it leaves the tip between the groove's two
    /// walls (two faces, a use and its mate for each). Put back, one edge has the bottom face on
    /// both of its sides too: three faces, eight uses. Nothing is left to put back after that, and
    /// nothing is where the other operand is far off or the body touches itself nowhere.
    #[test]
    fn a_groove_tip_is_put_back_into_the_face_it_lies_in() {
        let mut k = Kernel::default();
        let mut block = create_box(&mut k, Point3::new(-5.0, 0.0, 0.0), 10.0, 6.0, 3.0).unwrap();
        let near = create_box(&mut k, Point3::new(-5.0, 2.0, 0.0), 10.0, 2.0, 3.0).unwrap();
        let far = create_box(&mut k, Point3::new(50.0, 0.0, 0.0), 1.0, 1.0, 1.0).unwrap();
        assert!(!put_back_contact_lines(&mut k, &mut block, &near).unwrap());

        let vee = vee_at(&mut k, 0.0);
        let mut grooved = boolean_difference(&mut k, block, vee).unwrap();
        assert_eq!(along_the_tip(&grooved, 0.0), [(2, 4)]);

        assert!(!put_back_contact_lines(&mut k, &mut grooved, &far).unwrap());
        assert_eq!(along_the_tip(&grooved, 0.0), [(2, 4)]);
        assert!(put_back_contact_lines(&mut k, &mut grooved, &near).unwrap());
        assert_eq!(along_the_tip(&grooved, 0.0), [(3, 8)]);
        assert!(!put_back_contact_lines(&mut k, &mut grooved, &near).unwrap());
        assert_eq!(along_the_tip(&grooved, 0.0), [(3, 8)]);
    }

    /// Two such grooves in one bottom face: both tips are put back into it, and only the one near
    /// the other operand where that reaches no farther.
    #[test]
    fn each_groove_tip_near_the_other_operand_is_put_back() {
        let mut k = Kernel::default();
        let mut grooved = create_box(&mut k, Point3::new(-8.0, 0.0, 0.0), 16.0, 6.0, 3.0).unwrap();
        for x in [-4.0, 4.0] {
            let vee = vee_at(&mut k, x);
            grooved = boolean_difference(&mut k, grooved, vee).unwrap();
        }
        let tips = |b: &Brep| [-4.0, 4.0].map(|x| along_the_tip(b, x));
        assert_eq!(tips(&grooved), [[(2, 4)], [(2, 4)]]);
        for (length, right) in [(16.0, (3, 8)), (6.0, (2, 4))] {
            let corner = Point3::new(-8.0, 2.0, 0.0);
            let near = create_box(&mut k, corner, length, 2.0, 3.0).unwrap();
            let mut b = grooved.clone_for_trial_keeping_definitions().unwrap();
            assert!(put_back_contact_lines(&mut k, &mut b, &near).unwrap());
            assert_eq!(tips(&b), [[(3, 8)], [right]], "{length} long");
        }
    }
}

//! Bodies whose nearest points lie where two features run nearly side by side: a rod beside a
//! rod, on a plate, in a bore. The gap is far smaller than the radius, so moving the points in
//! turn onto the faces hardly turns them towards the line the bodies face each other along.

use super::*;
use crate::{box_solid, cylinder, display_tolerance, sphere, torus};

fn v(x: f64, y: f64, z: f64) -> Vec3 {
    Vec3::new(x, y, z)
}

/// The distance between two bodies, on their display meshes and then their exact faces.
fn measured(a: &Body, b: &Body) -> BodyDistance {
    measured_by(a, b, Search::WithCores)
}

fn measured_by(a: &Body, b: &Body, search: Search) -> BodyDistance {
    let (ta, tb) = (display_tolerance(a.size()), display_tolerance(b.size()));
    let (ma, mb) = (a.mesh(&ta).unwrap(), b.mesh(&tb).unwrap());
    let (sa, sb) = (DistanceShape::new(a, &ma, ta.chord), DistanceShape::new(b, &mb, tb.chord));
    let nearest = sa.mesh_closest(&sb, f64::INFINITY).unwrap();
    distance_from_mesh(&sa, &sb, nearest, search).unwrap()
}

/// `a` and `b` are `want` mm apart to `1e-9` of their size, asked in either order, and the points
/// given are that far apart. A gap no wider than the bodies' tolerance may also read as less: a
/// point that far off a face counts as on it, so one body's end cap can reach the other's side.
fn assert_apart(a: &Body, b: &Body, want: f64, what: &str) {
    let tol = 1e-9 * a.size().max(b.size()).max(1.0);
    for (x, y, order) in [(a, b, "a to b"), (b, a, "b to a")] {
        let d = measured(x, y);
        assert!(d.exact, "{what}, {order}: measured on the meshes");
        let contact = want <= a.tolerance().max(b.tolerance()) && d.distance < want;
        assert!(contact || (d.distance - want).abs() <= tol, "{what}, {order}: {} against {want}", d.distance);
        assert!((d.from.dist(d.to) - d.distance).abs() <= tol, "{what}, {order}: the points are {} apart", d.from.dist(d.to));
    }
}

/// Directions a rod lies along: the Z axis, and one square to no axis (a 2-3-6-7 triple).
fn axes() -> [(Vec3, Vec3); 2] {
    [(v(0.0, 0.0, 1.0), v(1.0, 0.0, 0.0)), (v(2.0, 3.0, 6.0) * (1.0 / 7.0), v(3.0, -6.0, 2.0) * (1.0 / 7.0))]
}

const GAPS: [f64; 6] = [0.0, 1e-5, 2e-5, 1e-4, 1e-2, 0.5];

/// Two parallel rods of radius `r` a gap apart, the second one's facing side turned to every part
/// of the mesh, at three sizes and far from the origin.
#[test]
fn parallel_rods_are_as_far_apart_as_their_sides() {
    for (axis, side) in axes() {
        let up = axis.cross(side);
        for r in [0.05, 5.0, 5000.0] {
            for far in [v(0.0, 0.0, 0.0), v(100.0, -200.0, 50.0) * (20.0 * r)] {
                let rod = cylinder(far, axis, r, 4.0 * r).unwrap();
                for (gap, (c, s)) in GAPS.into_iter().zip([(1.0, 0.0), (0.6, 0.8), (-0.8, 0.6), (0.28, -0.96), (-0.96, -0.28), (0.0, 1.0)]) {
                    let towards = side * c + up * s;
                    let other = cylinder(far + towards * (2.0 * r + gap) + axis * r, axis, r, 4.0 * r).unwrap();
                    assert_apart(&rod, &other, gap, &format!("rods of radius {r}, gap {gap}, at {far:?}"));
                }
            }
        }
    }
}

/// A rod lying a gap above a plate.
#[test]
fn a_rod_along_a_plate_is_as_far_as_its_lowest_line() {
    for k in [0.01, 1.0, 1000.0] {
        let plate = box_solid(v(0.0, 0.0, 0.0), v(60.0, 40.0, 25.0) * k).unwrap();
        for gap in GAPS {
            let rod = cylinder(v(15.0 * k, 20.0 * k, 30.0 * k + gap), v(1.0, 0.0, 0.0), 5.0 * k, 30.0 * k).unwrap();
            assert_apart(&plate, &rod, gap, &format!("a rod {gap} above a plate, scale {k}"));
        }
    }
}

/// A rod whose far end is raised by 1 in 10 000: its lower end's rim comes nearest the plate.
#[test]
fn a_tilted_rod_is_as_far_as_its_lower_rim() {
    let plate = box_solid(v(0.0, 0.0, 0.0), v(60.0, 40.0, 25.0)).unwrap();
    let axis = v(1.0, 0.0, 1e-4) * (1.0 / (1.0f64 + 1e-8).sqrt());
    for gap in GAPS {
        // The rim's lowest point is the base centre less the radius along the tilted normal.
        let rod = cylinder(v(15.0, 20.0, 25.0 + gap + 5.0 * axis.x), axis, 5.0, 30.0).unwrap();
        assert_apart(&plate, &rod, gap, &format!("a tilted rod {gap} above a plate"));
    }
}

/// A shaft lying to one side in a bore wider than it, in a plate.
#[test]
fn a_shaft_to_one_side_of_its_bore_is_as_far_as_the_near_wall() {
    let plate = box_solid(v(-20.0, -20.0, 0.0), v(20.0, 20.0, 10.0)).unwrap();
    let bored = crate::boolean(&plate, &cylinder(v(0.0, 0.0, -1.0), v(0.0, 0.0, 1.0), 5.2, 12.0).unwrap(), crate::BoolOp::Cut).unwrap().unwrap();
    for gap in [0.0, 1e-5, 2e-5, 1e-4, 1e-2, 0.1] {
        let off = 0.2 - gap;
        let shaft = cylinder(v(0.6 * off, 0.8 * off, -5.0), v(0.0, 0.0, 1.0), 5.0, 20.0).unwrap();
        assert_apart(&bored, &shaft, gap, &format!("a shaft {gap} from its bore's wall"));
    }
}

/// A ball above a plate and beside a rod, and a ring standing on a plate.
#[test]
fn balls_and_rings_are_as_far_as_their_nearest_point() {
    let plate = box_solid(v(-30.0, -20.0, -10.0), v(30.0, 20.0, 0.0)).unwrap();
    let rod = cylinder(v(0.0, 0.0, 0.0), v(0.0, 0.0, 1.0), 5.0, 40.0).unwrap();
    for gap in GAPS {
        let ball = sphere(v(3.3, 1.7, 7.0 + gap), 7.0).unwrap();
        assert_apart(&plate, &ball, gap, &format!("a ball {gap} above a plate"));
        let reach = 12.0 + gap;
        let beside = sphere(v(0.6 * reach, 0.8 * reach, 17.3), 7.0).unwrap();
        assert_apart(&rod, &beside, gap, &format!("a ball {gap} beside a rod"));
        let ring = torus(v(0.0, 0.0, 2.0 + gap), 12.0, 2.0).unwrap();
        assert_apart(&plate, &ring, gap, &format!("a ring {gap} above a plate"));
    }
}

/// Two rods end to end along one line of their sides: their rims come nearest.
#[test]
fn rods_past_each_others_ends_are_as_far_as_their_rims() {
    for gap in [0.0, 1e-5, 1e-4, 1e-2] {
        for past in [1e-3, 1e-2, 0.5] {
            let a = cylinder(v(0.0, 0.0, 0.0), v(0.0, 0.0, 1.0), 5.0, 20.0).unwrap();
            let reach = 10.0 + gap;
            let b = cylinder(v(0.6 * reach, 0.8 * reach, 20.0 + past), v(0.0, 0.0, 1.0), 5.0, 20.0).unwrap();
            assert_apart(&a, &b, (gap * gap + past * past).sqrt(), &format!("rims {gap} aside and {past} along"));
        }
    }
}

/// Two rods, and a rod and a plate, sharing a sliver thinner than the boolean's tolerance: their
/// faces cross, so they are no distance apart.
#[test]
fn bodies_overlapping_by_a_hair_are_no_distance_apart() {
    let rod = cylinder(v(0.0, 0.0, 0.0), v(0.0, 0.0, 1.0), 5.0, 20.0).unwrap();
    let plate = box_solid(v(0.0, 0.0, 0.0), v(60.0, 40.0, 25.0)).unwrap();
    for deep in [1e-6, 1e-5, 2e-5] {
        let reach = 10.0 - deep;
        let other = cylinder(v(0.6 * reach, 0.8 * reach, 0.0), v(0.0, 0.0, 1.0), 5.0, 20.0).unwrap();
        assert_apart(&rod, &other, 0.0, &format!("rods {deep} into each other"));
        let lying = cylinder(v(15.0, 20.0, 30.0 - deep), v(1.0, 0.0, 0.0), 5.0, 30.0).unwrap();
        assert_apart(&plate, &lying, 0.0, &format!("a rod {deep} into a plate"));
    }
}

/// A tube coped round another with a gap between them: its whole end is that far off the other's
/// side. The cope's rims are splines fitted to the curves the walls meet in, and the nearest point
/// of such a fit is nearer by its error, not by the bodies' shape: the answer is the rounds' own.
#[test]
fn a_tube_coped_round_another_stands_off_by_its_gap() {
    let x = v(1.0, 0.0, 0.0);
    let y = v(0.0, 1.0, 0.0);
    let cut = |a: &Body, b: &Body| crate::boolean(a, b, crate::BoolOp::Cut).unwrap().unwrap();
    let tube = |base: Vec3, axis: Vec3, outer: f64, long: f64| {
        cut(&cylinder(base, axis, outer, long).unwrap(), &cylinder(base - axis, axis, outer - 3.0, long + 2.0).unwrap())
    };
    let across = tube(v(-200.0, 0.0, 0.0), x, 20.0, 400.0);
    for outer in [20.0, 12.0] {
        let into = tube(v(0.0, 0.0, 0.0), y, outer, 100.0);
        for gap in [2.0, 0.01] {
            let coped = cut(&into, &cylinder(v(-100.0, 0.0, 0.0), x, 20.0 + gap, 200.0).unwrap());
            for (a, b) in [(&across, &coped), (&coped, &across)] {
                let (d, rounds) = (measured(a, b), measured_by(a, b, Search::RoundsOnly));
                let what = format!("a tube of radius {outer} coped {gap} off: {} and {} by the rounds", d.distance, rounds.distance);
                assert!(d.exact && d.distance.to_bits() == rounds.distance.to_bits(), "{what}");
                assert!((d.distance - gap).abs() < 5e-6, "{what}");
            }
        }
    }
}
use solidcore_record::brep::Surface;

#[test]
fn trimmed_cylinder_radius_band_still_prunes() {
    let cylinder = crate::cylinder(Vec3::ZERO, Vec3::new(0.0, 0.0, 1.0), 2.0, 4.0).unwrap();
    let wall = cylinder.record().faces.iter().position(|f| matches!(f.surface, Surface::Cylinder { .. })).unwrap();
    let mut record = cylinder.record().clone();
    record.faces[wall].nurbs = None;
    for edge in &mut record.edges {
        edge.nurbs = None;
    }
    let band = cad_geom::cylinder::trimmed_radius_band(&record, wall, [0.0; 3], [0.0, 0.0, 1.0], 2.0, 1e-5).unwrap();
    assert!((band.lo - (2.0 - 1e-5)).abs() < 1e-12);
    assert!((band.hi - (2.0 + 1e-5)).abs() < 1e-12);
    let far = cad_geom::cylinder::box_axis_distances([0.0; 3], [0.0, 0.0, 1.0], [-0.1, -0.1, 1.0], [0.1, 0.1, 2.0]).unwrap();
    assert!(far.hi < band.lo);
}

#[test]
fn certified_seam_and_circle_add_nothing_to_radius_band() {
    use solidcore_record::brep::{Curve, Loop};
    let cylinder = crate::cylinder(Vec3::ZERO, Vec3::new(0.0, 0.0, 1.0), 2.0, 4.0).unwrap();
    let mut record = cylinder.record().clone();
    let wall = record.faces.iter().position(|f| matches!(f.surface, Surface::Cylinder { .. })).unwrap();
    record.faces[wall].nurbs = None;
    let mut line = false;
    let mut circle = false;
    for boundary in &record.faces[wall].loops {
        if let Loop::Edges { edges } = boundary {
            for usage in edges {
                let edge = &mut record.edges[usage.edge as usize];
                // Exercise the exact analytic definitions rather than their NURBS forms.
                edge.nurbs = None;
                line |= matches!(edge.curve, Curve::Line { .. });
                circle |= matches!(edge.curve, Curve::Circle { .. });
            }
        }
    }
    assert!(line && circle);
    let band = cad_geom::cylinder::trimmed_radius_band(&record, wall, [0.0; 3], [0.0, 0.0, 1.0], 2.0, 0.0).unwrap();
    assert_eq!(band.lo, 2.0);
    assert_eq!(band.hi, 2.0);
}

#[test]
fn touches_within_keeps_off_cylinder_boundary_contact() {
    // Keep the exact radius-2 boundary curves, but label their supporting wall radius 1.
    // The seam at (2, 0, z) touches the box, a full unit outside that radius band.
    let cylinder = crate::cylinder(Vec3::ZERO, Vec3::new(0.0, 0.0, 1.0), 2.0, 4.0).unwrap();
    let wall = cylinder.record().faces.iter().position(|f| matches!(f.surface, Surface::Cylinder { .. })).unwrap();
    let mut record = crate::surfaces::Parts::of(cylinder.record(), &[(wall, false)]).unwrap().canonical().unwrap().brep;
    let face = &mut record.faces[0];
    if let Surface::Cylinder { radius, .. } = &mut face.surface {
        *radius = 1.0;
    }
    face.nurbs = None;
    let sheet = Body::from_record(record).unwrap();
    let other = crate::box_solid(Vec3::new(2.0, -0.1, 3.9), Vec3::new(2.1, 0.1, 4.1)).unwrap();
    let tol = 1e-5;
    let faces: Vec<_> = (0..other.record().faces.len()).collect();
    let exact = faces_closest(&sheet, &[0], &other, &faces).unwrap().unwrap();
    assert!(exact.distance <= tol, "boundary witness: {exact:?}");
    assert_eq!(sheet.touches_within(&other, tol).unwrap(), Some(true));
    assert_eq!(other.touches_within(&sheet, tol).unwrap(), Some(true));
}

#[test]
fn touches_within_keeps_tolerant_cylinder_boundary_contact() {
    // Imported edges lie 0.0005 outside the supporting radius, inside their
    // 0.001 tolerance. Their on-cylinder certificate omits them from the band,
    // so the face's reach margin must retain this exact boundary contact.
    let radius = 2.0;
    let offset = 5e-4;
    let tolerance = 1e-3;
    let cylinder = crate::cylinder(Vec3::ZERO, Vec3::new(0.0, 0.0, 1.0), radius + offset, 4.0).unwrap();
    let wall = cylinder.record().faces.iter().position(|f| matches!(f.surface, Surface::Cylinder { .. })).unwrap();
    let mut record = crate::surfaces::Parts::of(cylinder.record(), &[(wall, false)]).unwrap().canonical().unwrap().brep;
    let face = &mut record.faces[0];
    if let Surface::Cylinder { radius: r, .. } = &mut face.surface {
        *r = radius;
    }
    face.nurbs = None;
    face.tolerance = tolerance;
    for edge in &mut record.edges {
        edge.nurbs = None;
        edge.tolerance = tolerance;
    }
    for vertex in &mut record.vertices {
        vertex.tolerance = tolerance;
    }
    let sheet = Body::from_record(record).unwrap();
    let other = crate::box_solid(Vec3::new(radius + offset, -0.1, 3.9), Vec3::new(radius + offset + 0.1, 0.1, 4.1)).unwrap();
    let tol = 1e-5;
    assert!(offset > tol && offset < tolerance);
    let narrow = cad_geom::cylinder::trimmed_radius_band(sheet.record(), 0, [0.0; 3], [0.0, 0.0, 1.0], radius, tol).unwrap();
    // Without the face reach, every partner is wrongly pruned.
    for bounds in other.face_boxes().unwrap() {
        let radial = cad_geom::cylinder::box_axis_distances([0.0; 3], [0.0, 0.0, 1.0], bounds.min.into(), bounds.max.into()).unwrap();
        assert!(radial.lo > narrow.hi);
    }
    let faces: Vec<_> = (0..other.record().faces.len()).collect();
    let exact = faces_closest(&sheet, &[0], &other, &faces).unwrap().unwrap();
    assert!(exact.distance <= tol, "tolerant boundary witness: {exact:?}");
    assert_eq!(sheet.touches_within(&other, tol).unwrap(), Some(true));
    assert_eq!(sheet.touches_within(&other, tol).unwrap(), Some(exact.distance <= tol));
    assert_eq!(other.touches_within(&sheet, tol).unwrap(), Some(true));
}

#[test]
fn touches_within_band_alone_rules_out_a_pair_inside_the_cylinder_box() {
    // A small box on the axis of a radius-2 wall: the face boxes overlap, so only the
    // radius band can rule the pair out, and the bodies are far from touching.
    let cylinder = crate::cylinder(Vec3::ZERO, Vec3::new(0.0, 0.0, 1.0), 2.0, 4.0).unwrap();
    let wall = cylinder.record().faces.iter().position(|f| matches!(f.surface, Surface::Cylinder { .. })).unwrap();
    let record = crate::surfaces::Parts::of(cylinder.record(), &[(wall, false)]).unwrap().canonical().unwrap().brep;
    let sheet = Body::from_record(record).unwrap();
    let other = crate::box_solid(Vec3::new(-0.1, -0.1, 1.9), Vec3::new(0.1, 0.1, 2.1)).unwrap();
    let tol = 1e-5;
    let wall_box = sheet.face_boxes().unwrap().into_iter().next().unwrap();
    let (wall_lo, wall_hi): ([f64; 3], [f64; 3]) = (wall_box.min.into(), wall_box.max.into());
    let band = cad_geom::cylinder::trimmed_radius_band(sheet.record(), 0, [0.0; 3], [0.0, 0.0, 1.0], 2.0, tol).unwrap();
    for bounds in other.face_boxes().unwrap() {
        let (lo, hi): ([f64; 3], [f64; 3]) = (bounds.min.into(), bounds.max.into());
        let overlap = lo.iter().zip(&wall_hi).all(|(a, b)| a <= b) && wall_lo.iter().zip(&hi).all(|(a, b)| a <= b);
        assert!(overlap, "the box test alone keeps {bounds:?}");
        let radial = cad_geom::cylinder::box_axis_distances([0.0; 3], [0.0, 0.0, 1.0], bounds.min.into(), bounds.max.into()).unwrap();
        assert!(radial.hi < band.lo, "the band rules out {bounds:?}");
    }
    let faces: Vec<_> = (0..other.record().faces.len()).collect();
    let exact = faces_closest(&sheet, &[0], &other, &faces).unwrap().unwrap();
    assert!(exact.distance > 1.0, "{exact:?}");
    assert_eq!(sheet.touches_within(&other, tol).unwrap(), Some(false));
    assert_eq!(other.touches_within(&sheet, tol).unwrap(), Some(false));
}

#[test]
fn touches_within_nonunit_cylinder_frame_is_rejected_at_record_entry() {
    let cylinder = crate::cylinder(Vec3::ZERO, Vec3::new(0.0, 0.0, 1.0), 1.0, 4.0).unwrap();
    let mut record = cylinder.record().clone();
    let face = record.faces.iter_mut().find(|f| matches!(f.surface, Surface::Cylinder { .. })).unwrap();
    if let Surface::Cylinder { frame, .. } = &mut face.surface {
        frame.x_axis = [2.0, 0.0, 0.0];
    }
    let err = Body::from_record(record).err().expect("a nonunit frame must not enter a distance query");
    assert!(err.to_string().contains("nonorthonormal frame"), "{err}");
}

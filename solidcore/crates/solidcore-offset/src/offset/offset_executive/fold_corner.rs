//! Not upstream: the corner a moved plane makes where it leaves a fold of faces that stay
//! (solidcraft#41949).
//!
//! Upstream: none (solidcore-native).
//!
//! | Rust | Upstream |
//! |------|----------|
//! | [`OffsetExecutive::fold_corner`] | none |
//!
//! **The event.** Four faces meet at a vertex `v`, by turns the moved plane M, a plane A, a face C
//! and a face B, and C and B meet in a straight crease through `v`: a wall M beside a wall A, under a
//! roof that folds from C to B. Once M has moved, its line with A no longer runs through `v`. It
//! meets the roof on B's side of the crease, and A and B get an edge from `v` to it, or on C's side,
//! and M and C get one from there to the crease.
//!
//! **Which of the two.** The faces that stay are where they were, so the body has the answer. A's
//! edge with C is where A meets the roof on C's side: where the new M crosses that edge, the corner
//! is there. Where it does not, and its line with A meets B's surface on B's side of the crease, the
//! corner is there. Whether the corner lies inside or outside the fourth face, which is what
//! `curved_corner_split` reads, tells nothing at a smooth fold (both surfaces have one tangent plane
//! at the crease, and the corner lies off the other by the square of its distance), nor in a valley,
//! where two of the four edges are inside edges.
//!
//! **What goes wrong without it.** The face across the fold is carried on past the crease, and the
//! corner stands on its extension. On a roof that runs out of a round of radius `r` smoothly, the
//! corner at `s` past the crease is then `s^2 / 2r` too low, and a flat sliver closes the gap: a
//! closed, sound body whose volume is wrong by a share of `s^4 / r`, sixteen times as much for
//! twice the move.

use super::p1::{OffsetExecutive, OffsetOperation};
use super::p2::FourFaces;
use super::step_gaps::{pinches_an_outline, straight_ends};
use crate::error::Result;
use crate::kernel::Kernel;
use crate::math::{Point3, Vec3, EFF_ZERO, EFF_ZERO_SQRT};
use crate::query::edge_turn;
use crate::surface::implicit::AnalyticSupport;
use crate::surface::surface::p2::SurfaceKind;
use crate::surface::surface::Surface;
use crate::topology::brep::local_operation::cylinder_axis;
use crate::topology::face::{p2 as face2, p4 as face4};
use crate::topology::{edge, vertex, Brep, EdgeId, FaceId, VertexId};

/// A plane as a point on it and its unit normal.
type Flat = (Point3, Vec3);

/// The whole surface a face beside a fold lies on.
#[derive(Clone, Copy, Debug)]
enum Support {
    Flat(Flat),
    /// A point on the axis, its unit direction, and the radius.
    Round(Point3, Vec3, f64),
}

impl Support {
    /// The support `surface` is a part of. A cylinder is one by its shape, not by its label: a
    /// mirrored body's cylinder is a cone of semi-angle 0 ([`cylinder_axis`]), and a floor made by
    /// mirroring a roof folds where the roof did. `None` where it is neither a plane nor a cylinder.
    fn of_surface(surface: &Surface) -> Option<Self> {
        if let Some((placement, radius)) = cylinder_axis(surface) {
            return Some(Self::Round(
                placement.origin(),
                placement.z_axis(),
                radius.abs(),
            ));
        }
        let Some(AnalyticSupport::Plane { placement, .. }) = AnalyticSupport::of(surface) else {
            return None;
        };
        Some(Self::Flat((placement.origin(), placement.z_axis())))
    }

    /// The plane, where it is one.
    fn flat(self) -> Option<Flat> {
        match self {
            Self::Flat(plane) => Some(plane),
            Self::Round(..) => None,
        }
    }

    /// The way from the axis to `p`, square to it.
    fn out(axis: Point3, z: Vec3, p: Point3) -> Vec3 {
        let from = p - axis;
        from - z * from.dot(z)
    }

    /// The unit normal at the point `p` of it; `None` on a cylinder's axis.
    fn normal(self, p: Point3) -> Option<Vec3> {
        match self {
            Self::Flat((_, normal)) => Some(normal),
            Self::Round(axis, z, _) => Self::out(axis, z, p).unitize().ok(),
        }
    }

    /// Whether `p` lies on it within `tol`.
    fn holds(self, p: Point3, tol: f64) -> bool {
        match self {
            Self::Flat(plane) => height(p, plane).abs() <= tol,
            Self::Round(axis, z, radius) => (Self::out(axis, z, p).length() - radius).abs() <= tol,
        }
    }

    /// Where the line through `at` along the unit direction `along` meets it. A cylinder is met
    /// twice, once going in and once coming out: the point is the one where the line passes the
    /// same way as at the old corner `v`, which is the one the corner goes to as the line moves.
    /// `None` where the line runs along the support or misses it.
    fn meets(self, at: Point3, along: Vec3, v: Point3) -> Option<Point3> {
        match self {
            Self::Flat((point, normal)) => {
                let run = along.dot(normal);
                (run.abs() > EFF_ZERO_SQRT).then(|| at + along * ((point - at).dot(normal) / run))
            }
            Self::Round(axis, z, radius) => {
                let way = Self::out(axis, z, v).dot(along);
                if way.abs() <= EFF_ZERO_SQRT * radius {
                    return None;
                }
                // |from + s across|^2 = r^2, and the way out from the axis along the line is
                // -root at the first solution and root at the second
                let from = Self::out(axis, z, at);
                let across = along - z * along.dot(z);
                let (square, half) = (across.dot(across), from.dot(across));
                let under = half * half - square * (from.dot(from) - radius * radius);
                if square <= EFF_ZERO || under <= 0.0 {
                    return None;
                }
                let root = under.sqrt();
                let passes = if way > 0.0 { root } else { -root };
                Some(at + along * ((passes - half) / square))
            }
        }
    }
}

/// How far `p` lies from `plane`, along its normal.
fn height(p: Point3, (at, normal): Flat) -> f64 {
    (p - at).dot(normal)
}

/// The corner the moved plane makes beside a fold (see the module's first lines), with M, A, B and C
/// as named there.
#[derive(Clone, Copy, Debug)]
pub(crate) struct FoldCorner {
    /// Where the new M, A and the roof meet.
    corner: Point3,
    /// The new M and A.
    walls: [Flat; 2],
    /// The support of the roof's other face, which the corner must not stand on: with a point of the
    /// crease and the direction in which that face runs on past it.
    carried: (Support, Point3, Vec3),
    /// The new edge's faces, both faces of the original, the one that is a plane first.
    pub(super) faces: [FaceId; 2],
    /// The new edge's ends: where the edges on [`Self::on`] end, then where the two others do.
    pub(super) ends: [Point3; 2],
    /// The face at the vertex whose two edges there end at the new edge's first end.
    pub(super) on: FaceId,
    /// Whether the new edge is one of the moved plane's.
    pub(super) of_moved: bool,
    /// Whether both of the new edge's faces are planes.
    pub(super) straight: bool,
}

impl FoldCorner {
    /// Whether the finished body `b` has the roof's other face carried on past the crease: no vertex
    /// is in the corner, and one stands on both walls where that face's surface would meet them. The
    /// body is closed and sound all the same, and has the wrong shape.
    pub(crate) fn run_past(&self, b: &Brep) -> Result<bool> {
        let tol = b.tolerance();
        let (support, fold, onward) = self.carried;
        let mut past = false;
        for v in crate::topology::brep::p1::vertices(b, None)? {
            let p = vertex::point(b, v)?;
            if p.distance(self.corner) <= tol {
                return Ok(false);
            }
            past |= self.walls.iter().all(|&wall| height(p, wall).abs() <= tol)
                && (p - fold).dot(onward) > tol
                && support.holds(p, tol);
        }
        Ok(past)
    }
}

impl OffsetExecutive {
    /// The plane the local operation moves face `f` of the original to, where it is one.
    pub(super) fn moved_plane(&self, f: FaceId) -> Option<(Point3, Vec3)> {
        let i = self.local_faces.iter().position(|&g| g == f)?;
        let SurfaceKind::Plane(plane) = self.local_surfaces.get(i).map(Surface::kind)? else {
            return None;
        };
        let (point, normal, _) = plane.is_planar();
        Some((point, normal))
    }

    /// The support of the face `f` of `original`, one that stays: its own surface's, or, where that is
    /// a net, the one of the analytic copy the local operation keeps of it. A plane or a cylinder
    /// held as a net folds where any other does.
    fn support(&self, original: &Brep, f: FaceId) -> Result<Option<Support>> {
        if let Some(own) = face2::surface(original, f)?.and_then(Support::of_surface) {
            return Ok(Some(own));
        }
        Ok(self
            .local_faces
            .iter()
            .position(|&g| g == f)
            .and_then(|i| self.local_surfaces.get(i))
            .and_then(Support::of_surface))
    }

    /// The corners beside folds ([`Self::fold_corner`]) at the vertices of the moved face `moved`.
    ///
    /// # Errors
    ///
    /// Those of [`Self::fold_corner`]; a cancelled operation.
    pub(crate) fn fold_corners_of(
        &self,
        kernel: &Kernel,
        original: &Brep,
        moved: FaceId,
    ) -> Result<Vec<FoldCorner>> {
        let mut found = Vec::new();
        for v in face4::vertices(original, moved, None, false, None)? {
            kernel.check_cancelled("offset::offset_executive::fold_corner")?;
            found.extend(self.fold_corner(kernel, original, v)?);
        }
        Ok(found)
    }

    /// The corner that vertex `v` of the original becomes where one moved plane leaves a fold of the
    /// faces that stay there. `None` where `v` is no such vertex, where the fold's faces are both
    /// planes (whose corners `corner_split` and the kept creases read) or one is neither a plane nor
    /// a cylinder, where the new edge would be too short to be made (the corner then stays one
    /// point), or where the body does not say on which side of the crease the corner is.
    ///
    /// # Errors
    ///
    /// Those of the topology queries; a cancelled operation.
    pub(super) fn fold_corner(
        &self,
        kernel: &Kernel,
        original: &Brep,
        v: VertexId,
    ) -> Result<Option<FoldCorner>> {
        if self.operation() != OffsetOperation::LocalOperation {
            return Ok(None);
        }
        let at = vertex::faces(original, v)?;
        let Some(&moved) = at.iter().find(|&f| self.moved_faces.contains(f)) else {
            return Ok(None);
        };
        let Some(to) = self.moved_plane(moved) else {
            return Ok(None);
        };
        let Some(four) = FourFaces::at(original, v, moved, &self.moved_faces)? else {
            return Ok(None);
        };
        if pinches_an_outline(original, v)? {
            return Ok(None);
        }
        let [first, second] = four.beside;
        let [at_first, at_second] = four.creases;
        for (wall, roof, rail, crease) in [
            (second, first, at_second, at_first),
            (first, second, at_first, at_second),
        ] {
            let fold = Fold {
                v,
                moved,
                to,
                wall: wall.0,
                roof,
                across: four.across,
                supports: [
                    self.support(original, wall.0)?,
                    self.support(original, roof.0)?,
                    self.support(original, four.across)?,
                ],
                rail,
                crease,
            };
            // (a reading that fails decides nothing: the corner is left to the other rules)
            match fold.corner(kernel, original) {
                Ok(None) => {}
                Err(e) if !e.is_cancelled() => {}
                read => return read,
            }
        }
        Ok(None)
    }
}

/// One reading of a corner of four faces: which of the two beside the moved one is A.
struct Fold {
    v: VertexId,
    /// M, and the plane it moves to.
    moved: FaceId,
    to: Flat,
    /// A.
    wall: FaceId,
    /// B, with the far end of its edge on M.
    roof: (FaceId, Point3),
    /// C.
    across: FaceId,
    /// What A, B and C lie on.
    supports: [Option<Support>; 3],
    /// C's edge with A.
    rail: EdgeId,
    /// C's edge with B.
    crease: EdgeId,
}

impl Fold {
    fn corner(&self, kernel: &Kernel, original: &Brep) -> Result<Option<FoldCorner>> {
        let tol = original.tolerance();
        // (no corner is split for an edge up to this long, `split_corner_vertices`)
        let shortest = 10.0 * tol;
        let v = vertex::point(original, self.v)?;
        let (roof, far) = self.roof;
        let [Some(wall), Some(on_roof), Some(on_across)] = self.supports else {
            return Ok(None);
        };
        let Some(wall) = wall.flat() else {
            return Ok(None);
        };
        if on_roof.flat().is_some() && on_across.flat().is_some() {
            return Ok(None);
        }
        // the crease, straight, from the vertex
        let Some([start, end]) = straight_ends(kernel, original, self.crease)? else {
            return Ok(None);
        };
        let run = if start.distance(v) <= end.distance(v) {
            end - start
        } else {
            start - end
        };
        // the line of the new M and A, and how far the new M is from the vertex
        let gap = -height(v, self.to);
        let (Ok(along), Ok(line), Some(rail)) = (
            run.unitize(),
            self.to.1.cross(wall.1).unitize(),
            edge_turn::leaving(kernel, original, self.rail, self.v)?,
        ) else {
            return Ok(None);
        };
        let square = wall.1.cross(line);
        let slope = square.dot(self.to.1);
        // the side of A that M is on
        let side = height(far, wall);
        if gap.abs() <= tol || slope.abs() <= EFF_ZERO_SQRT || side.abs() <= tol {
            return Ok(None);
        }
        let at = v + square * (gap / slope);
        // the ways in B and in C away from the crease, each into its own face
        let into = |support: Support, toward: Vec3| -> Option<Vec3> {
            let way = support.normal(v)?.cross(along);
            let much = way.dot(toward);
            (much.abs() > EFF_ZERO_SQRT * toward.length())
                .then(|| if much > 0.0 { way } else { -way })
        };
        let (Some(into_roof), Some(into_across)) = (into(on_roof, far - v), into(on_across, rail))
        else {
            return Ok(None);
        };
        // where the new M meets the crease's line: how far along it from the vertex
        let lean = along.dot(self.to.1);
        let on_crease = (lean.abs() > EFF_ZERO_SQRT).then(|| gap / lean);

        let met = self.rail_met(kernel, original)?;
        if met.is_empty() {
            // the corner is on B: A and B get the new edge, from the vertex to it
            let Some(corner) = on_roof.meets(at, line, v) else {
                return Ok(None);
            };
            // (a crease that M cuts off, on M's own side of A, ends at M: no such corner)
            let cut = on_crease.is_some_and(|s| {
                s > 0.0 && s < run.length() + tol && height(v + along * s, wall) * side > 0.0
            });
            if cut || (corner - v).dot(into_roof) <= tol || corner.distance(v) <= shortest {
                return Ok(None);
            }
            return Ok(Some(FoldCorner {
                corner,
                walls: [self.to, wall],
                carried: (on_across, v, -into_across),
                faces: [self.wall, roof],
                ends: [corner, v],
                on: self.moved,
                of_moved: false,
                straight: on_roof.flat().is_some(),
            }));
        }
        // the corner is on C, on its edge with A: M and C get the new edge, from it to the crease
        let (&[crossing], Some(corner), Some(s)) =
            (met.as_slice(), on_across.meets(at, line, v), on_crease)
        else {
            return Ok(None);
        };
        let crease_end = v + along * s;
        let Some(last) = edge::other_vertex(original, self.rail, Some(self.v))? else {
            return Ok(None);
        };
        // the new M crosses the edge on the way from the vertex, not where it comes back, short of
        // its other end, as it does the crease's, and the new edge is on M's own side of A
        // (the crossing is solved for along the edge's own curve; the corner is in closed form)
        if crossing.distance(corner) > 10.0 * tol
            || rail.dot(self.to.1) * gap <= 0.0
            || vertex::point(original, last)?.distance(corner) <= tol
            || s >= run.length() - tol
            || height(crease_end, wall) * side <= 0.0
            || crease_end.distance(corner) <= shortest
        {
            return Ok(None);
        }
        Ok(Some(FoldCorner {
            corner,
            walls: [self.to, wall],
            carried: (on_roof, v, -into_roof),
            faces: [self.moved, self.across],
            ends: [corner, crease_end],
            on: self.wall,
            of_moved: true,
            straight: on_across.flat().is_some(),
        }))
    }

    /// Where the new M crosses A's edge with C, as the original has that edge.
    fn rail_met(&self, kernel: &Kernel, original: &Brep) -> Result<Vec<Point3>> {
        let Some(curve) = edge::curve(original, self.rail)? else {
            return Ok(Vec::new());
        };
        let interval = edge::interval(original, self.rail)?;
        let (point, normal) = self.to;
        crate::intersect::api_intersectors::curve_plane_parameters(
            kernel, curve, &interval, point, normal,
        )?
        .into_iter()
        .map(|t| curve.evaluate_point(kernel, t))
        .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The line up from (3, 4, 0) meets the plane `z = 10 + x / 2` at z = 11.5, whichever way it
    /// runs, and a line along the plane does not meet it. The point is on the plane, one a unit
    /// higher is not.
    #[test]
    fn a_line_meets_a_leaning_plane_once() {
        let normal = Vec3::new(-0.5, 0.0, 1.0).unitize().unwrap();
        let roof = Support::Flat((Point3::new(0.0, 0.0, 10.0), normal));
        let (foot, v) = (Point3::new(3.0, 4.0, 0.0), Point3::new(0.0, 0.0, 10.0));
        for up in [1.0, -1.0] {
            let met = roof.meets(foot, Vec3::new(0.0, 0.0, up), v).unwrap();
            assert!(met.distance(Point3::new(3.0, 4.0, 11.5)) < 1e-12, "{met:?}");
            assert!(roof.holds(met, 1e-12));
            assert!(!roof.holds(met + Vec3::new(0.0, 0.0, 1.0), 1e-3));
        }
        assert!(roof.meets(foot, Vec3::new(0.0, 1.0, 0.0), v).is_none());
    }

    /// A roof along y runs out of a cylinder of radius 150 smoothly at x = 0, z = 0, level there. At
    /// x = 9 the cylinder is `150 - sqrt(150^2 - 9^2) = 0.27024...` under the flat roof; the upright
    /// line meets it there from below as it did at the crease, and not at its foot 299.7 lower.
    #[test]
    fn a_line_meets_a_cylinder_where_it_passes_as_at_the_old_corner() {
        let v = Point3::new(0.0, 0.0, 0.0);
        let round = Support::Round(
            Point3::new(0.0, 7.0, -150.0),
            Vec3::new(0.0, 1.0, 0.0),
            150.0,
        );
        let foot = Point3::new(9.0, 0.0, -40.0);
        let low = 150.0 - (150.0_f64 * 150.0 - 81.0).sqrt();
        for up in [1.0, -1.0] {
            let met = round.meets(foot, Vec3::new(0.0, 0.0, up), v).unwrap();
            assert!(met.distance(Point3::new(9.0, 0.0, -low)) < 1e-12, "{met:?}");
            assert!(round.holds(met, 1e-12));
        }
        // past the cylinder's side, and along its axis, it is not met
        let clear = Point3::new(151.0, 0.0, 0.0);
        assert!(round.meets(clear, Vec3::new(0.0, 0.0, 1.0), v).is_none());
        assert!(round.meets(foot, Vec3::new(0.0, 1.0, 0.0), v).is_none());
    }

    /// The cylinder of radius 150 about the line x = 0, z = -150 is `150 - sqrt(150^2 - 9^2)` under
    /// z = 0 at x = 9. Its mirror image in z = 0, made as a body's mirror makes it, is as far over
    /// z = 0 there, and is a cylinder as well. A cone is none.
    #[test]
    fn a_mirrored_cylinder_is_a_cylinder() {
        use crate::geom::axis2_placement::Axis2Placement;
        use crate::surface::cone::Cone;

        let k = Kernel::default();
        let (up, right) = (Vec3::new(0.0, 0.0, 1.0), Vec3::new(1.0, 0.0, 0.0));
        let frame = Axis2Placement::new(Point3::new(0.0, 0.0, -150.0), up, right);
        let roof = Surface::from(
            Cone::create_canonical_bounded_cylinder(&k, &frame, 150.0, 0.0, 10.0, 300.0).unwrap(),
        );
        let floor = roof
            .create_mirror_surface(&k, &Axis2Placement::IDENTITY)
            .unwrap()
            .copy_and_add_analytics(&k)
            .unwrap();
        let low = 150.0 - (150.0_f64 * 150.0 - 81.0).sqrt();
        for (surface, z) in [(&roof, -low), (&floor, low)] {
            let support = Support::of_surface(surface).unwrap();
            assert!(support.flat().is_none(), "{support:?}");
            assert!(support.holds(Point3::new(9.0, 5.0, z), 1e-9), "{support:?}");
            assert!(!support.holds(Point3::new(9.0, 5.0, -z), 1e-1));
        }
        let cone = Cone::new_bounded(
            Point3::new(0.0, 0.0, 0.0),
            right,
            up,
            10.0,
            12.0,
            0.0,
            90.0,
            5.0,
            false,
            false,
            false,
        );
        assert!(Support::of_surface(&Surface::from(cone)).is_none());
    }

    /// The side of a cylinder of radius 50 held as a net, as a face read from a file can be, is that
    /// cylinder by the analytic copy a local operation keeps of it. Without the copy it is not known.
    #[test]
    fn a_cylinder_held_as_a_net_is_read_off_its_kept_copy() {
        use crate::geom::axis2_placement::Axis2Placement;
        use crate::primitive::api_primitives::create_cylinder;

        let mut k = Kernel::default();
        let mut b = create_cylinder(&mut k, Point3::ZERO, 50.0, 1.0).unwrap();
        let side = crate::topology::brep::p1::faces(&b, None)
            .unwrap()
            .into_iter()
            .find(|&f| {
                face2::surface(&b, f)
                    .unwrap()
                    .is_some_and(|s| cylinder_axis(s).is_some())
            })
            .unwrap();
        // (a mirror image is a net; the cylinder's in z = 0 is a cylinder about the same axis)
        let net = face2::surface(&b, side)
            .unwrap()
            .unwrap()
            .create_mirror_surface(&k, &Axis2Placement::IDENTITY)
            .unwrap();
        let copy = net.copy_and_add_analytics(&k).unwrap();
        b.face_mut(side).unwrap().surface = Some(net);
        let mut executive = OffsetExecutive::new(OffsetOperation::LocalOperation, 1.0, 1e-7);
        assert!(executive.support(&b, side).unwrap().is_none());
        executive.set_local_surfaces(&[side], vec![copy], &[]);
        let support = executive.support(&b, side).unwrap().unwrap();
        assert!(support.flat().is_none(), "{support:?}");
        assert!(support.holds(Point3::new(30.0, 40.0, 0.5), 1e-9));
    }
}

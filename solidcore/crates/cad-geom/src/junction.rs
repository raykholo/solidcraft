//! Where two bends of a sheet's split edge meet, laid out flat: the line their zones end on, how
//! far flanges and material reach along it, and the strip that tries a cut with no width.

use crate::profile::{Loop2Geom as _, Seg2Geom as _};
use cad_values::{Loop2, Region2, Seg2, Vec2};

use crate::vec_geom::{EPS, Vec2Geom as _};

/// A point a signed distance along a unit direction from an origin.
#[must_use]
pub fn point_along(origin: Vec2, axis: Vec2, distance: f64) -> Vec2 {
    origin + axis * distance
}

/// The endpoints of a junction slit, extended inboard by `depth`.
#[must_use]
pub fn junction_slit(origin: Vec2, axis: Vec2, reach: f64, depth: f64) -> [Vec2; 2] {
    [
        point_along(origin, axis, -depth),
        point_along(origin, axis, reach),
    ]
}

/// The unit direction of a junction line, from `near` (on a bend's tangent line, beside the
/// panel the bends stand on) toward `far` (beside the flange). `None` where the two coincide.
#[must_use]
pub fn junction_axis(near: Vec2, far: Vec2) -> Option<Vec2> {
    (far - near).normalized()
}

/// How far along `axis` a flange reaches on the line through `corner` that runs square to `dir`:
/// the farthest of those points of `outline` on that line, each moved by `place` first. `None`
/// where no point lies on the line.
#[must_use]
pub fn flange_reach(
    outline: impl IntoIterator<Item = Vec2>,
    corner: Vec2,
    dir: Vec2,
    place: impl Fn(Vec2) -> Vec2,
    axis: Vec2,
) -> Option<f64> {
    outline
        .into_iter()
        .filter(|v| (*v - corner).dot(dir).abs() <= EPS)
        .map(|v| place(v).dot(axis))
        .reduce(f64::max)
}

/// The junction line along the unit `axis`, from the two bends' near points `near` and how far
/// their flanges reach along it (`far`, from [`flange_reach`]): the point of the line on the
/// deeper of the two tangent lines, and how far out from it the nearer far edge lies.
#[must_use]
pub fn junction_line(near: [Vec2; 2], far: [f64; 2], axis: Vec2) -> (Vec2, f64) {
    let [near_x, near_y] = near;
    let (start, end) = (near_x.dot(axis).min(near_y.dot(axis)), far[0].min(far[1]));
    let along = near_x.dot(axis);
    (near_x + axis * (start - along), end - start)
}

/// How far the `outline` runs behind `origin`, against the unit `axis`: the most negative
/// distance of its points along the axis, with its sign turned. `outline` is not empty.
#[must_use]
pub fn room_behind(outline: &[Vec2], origin: Vec2, axis: Vec2) -> f64 {
    -outline
        .iter()
        .map(|q| (*q - origin).dot(axis))
        .fold(f64::MAX, f64::min)
}

/// Whether the inboard footprint stays in the parent material. Intersections partition each
/// analytic boundary into intervals of constant membership; their midpoints are classification
/// probes, not a sampled approximation of either curve. Boundary contact is permitted.
pub fn footprint_fits(
    panel: &Region2,
    origin: Vec2,
    axis: Vec2,
    width: f64,
    depth: f64,
    obround: bool,
) -> bool {
    let footprint = notch(origin, axis, 0.0, width, depth, obround);
    let loops = || std::iter::once(&panel.outer).chain(panel.holes.iter());
    let inside = |p| loops().filter(|lp| exact_loop_holds(lp, p)).count() % 2 == 1;
    let edges = &footprint.outer.segs;
    for edge in edges {
        let mut cuts = vec![0.0, 1.0];
        for boundary in loops().flat_map(|lp| &lp.segs) {
            for p in crossings(edge, boundary) {
                if on_segment(edge, p) && on_segment(boundary, p) {
                    cuts.push(edge.closest_param(p));
                }
            }
        }
        cuts.sort_by(f64::total_cmp);
        for pair in cuts.windows(2) {
            let [a, b] = *pair else { continue };
            if b - a > 1e-12 && !inside(edge.point_at((a + b) / 2.0)) {
                return false;
            }
        }
    }
    // A hole wholly enclosed by the footprint has no crossing with its boundary.
    !panel.holes.iter().any(|hole| {
        hole.segs.first().is_some_and(|s| exact_loop_holds(&footprint.outer, s.start()))
    })
}

fn on_segment(s: &Seg2, p: Vec2) -> bool {
    s.point_at(s.closest_param(p)).dist(p) <= 1e-9
}

fn crossings(a: &Seg2, b: &Seg2) -> Vec<Vec2> {
    use crate::sketch::line_meets_circle;
    match (a, b) {
        (Seg2::Line { a, b }, Seg2::Line { a: c, b: d }) => {
            let (u, v) = (*b - *a, *d - *c);
            let den = u.cross(v);
            if den.abs() > 1e-15 {
                vec![*a + u * ((*c - *a).cross(v) / den)]
            } else {
                vec![*a, *b, *c, *d]
            }
        }
        (Seg2::Line { a, b }, Seg2::Arc { center, radius, .. })
        | (Seg2::Arc { center, radius, .. }, Seg2::Line { a, b }) => {
            (*b - *a).normalized()
                .and_then(|d| line_meets_circle(*a, d, *center, *radius))
                .map_or_else(Vec::new, |p| p.to_vec())
        }
        (Seg2::Arc { center: c, radius: r, .. }, Seg2::Arc { center: d, radius: q, .. }) => {
            let side = (*d - *c).perp();
            [*c + side, *c - side].into_iter().filter_map(|near| {
                crate::loop_corner::circles_cross(*c, *r, *d, *q, 0.0, near)
            }).collect()
        }
        _ => Vec::new(),
    }
}

/// Even-odd ray classification on lines and circular arcs. Splitting arcs at Y extrema
/// makes each piece monotone, so the half-open endpoint rule counts a shared vertex once.
fn exact_loop_holds(lp: &Loop2, p: Vec2) -> bool {
    let mut count = 0;
    for s in &lp.segs {
        if on_segment(s, p) {
            return true;
        }
        let mut cuts = vec![0.0, 1.0];
        if let Seg2::Arc { center, radius, .. } = s {
            for sign in [-1.0, 1.0] {
                let q = *center + Vec2::new(0.0, sign * radius);
                if on_segment(s, q) {
                    cuts.push(s.closest_param(q));
                }
            }
        }
        cuts.sort_by(f64::total_cmp);
        for pair in cuts.windows(2) {
            let [a, b] = *pair else { continue };
            let (a, b) = (s.point_at(a), s.point_at(b));
            if (a.y > p.y) == (b.y > p.y) {
                continue;
            }
            let x = match s {
                Seg2::Arc { center, radius, .. } => {
                    let h = p.y - center.y;
                    let dx = ((radius - h) * (radius + h)).max(0.0).sqrt();
                    if (a.x + b.x) / 2.0 >= center.x { center.x + dx } else { center.x - dx }
                }
                _ => a.x + (b.x - a.x) * (p.y - a.y) / (b.y - a.y),
            };
            count += usize::from(x > p.x);
        }
    }
    count % 2 == 1
}

/// The corners of the strip `width` wide about the segment from `a` to `b`, reaching `width`
/// past `b`. `None` where the two ends coincide.
#[must_use]
pub fn slit_strip(a: Vec2, b: Vec2, width: f64) -> Option<[Vec2; 4]> {
    let unit = (b - a).normalized()?;
    let side = unit.perp() * (width / 2.0);
    let tip = b + unit * width;
    Some([a + side, tip + side, tip - side, a - side])
}

/// The notch of a junction relief, in the flat: `width` across the junction line, centred on it,
/// from `depth` before its origin (the deeper bend line) out to the nearer far edge. An obround
/// closes its inner end in a half round of half the width.
pub fn notch(
    origin: Vec2,
    axis: Vec2,
    reach: f64,
    width: f64,
    depth: f64,
    obround: bool,
) -> Region2 {
    let m = Vec2::new(-axis.y, axis.x);
    let p = |across: f64, along: f64| origin + m * across + axis * along;
    let (u, v0, v1) = (width / 2.0, -depth, reach);
    let outer = if obround {
        // The sides and the outer end, closed on the inner end by a half round about its middle.
        let mid = v0 + u;
        Loop2 {
            segs: vec![
                Seg2::Line {
                    a: p(-u, v1),
                    b: p(u, v1),
                },
                Seg2::Line {
                    a: p(u, v1),
                    b: p(u, mid),
                },
                Seg2::Arc {
                    center: p(0.0, mid),
                    radius: u,
                    start: m.angle(),
                    sweep: std::f64::consts::PI,
                },
                Seg2::Line {
                    a: p(-u, mid),
                    b: p(-u, v1),
                },
            ],
        }
    } else {
        Loop2::polygon(&[p(-u, v0), p(u, v0), p(u, v1), p(-u, v1)])
    };
    Region2 {
        outer: outer.ccw(),
        holes: Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn junction_depth_checks_the_local_arc_and_the_obround_cap() {
        // The lower semicircle x²+y²=25 closes a panel at y=0. At x=±3 its
        // boundary is y=-4, although the whole outline reaches y=-5.
        let panel = Region2 {
            outer: Loop2 { segs: vec![
                Seg2::Line { a: Vec2::new(-5.0, 0.0), b: Vec2::new(5.0, 0.0) },
                Seg2::Arc { center: Vec2::ZERO, radius: 5.0, start: 0.0, sweep: -std::f64::consts::PI },
            ] },
            holes: Vec::new(),
        };
        let axis = Vec2::new(0.0, 1.0);
        assert!(footprint_fits(&panel, Vec2::ZERO, axis, 6.0, 4.0, false));
        assert!(!footprint_fits(&panel, Vec2::ZERO, axis, 6.0, 4.5, false));
        // A radius-3 obround with depth 5 has cap centre (0,-2). Its bottom
        // touches the radius-5 panel internally: |centre|+3=5. The rectangular
        // bounding box would fail at (±3,-5), so it must not grade the cap.
        assert!(footprint_fits(&panel, Vec2::ZERO, axis, 6.0, 5.0, true));
        assert!(!footprint_fits(&panel, Vec2::ZERO, axis, 6.0, 5.1, true));
        let straight = Region2 { outer: Loop2::polygon(&[
            Vec2::new(-5.0, 0.0), Vec2::new(5.0, 0.0),
            Vec2::new(5.0, -5.0), Vec2::new(-5.0, -5.0),
        ]), holes: Vec::new() };
        assert!(footprint_fits(&straight, Vec2::ZERO, axis, 6.0, 4.5, false));
    }

    #[test]
    fn a_junction_line_starts_at_the_deeper_tangent_line_and_ends_at_the_nearer_far_edge() {
        let axis = junction_axis(Vec2::new(0.0, 1.0), Vec2::new(0.0, 4.0)).unwrap();
        assert_eq!(axis, Vec2::new(0.0, 1.0));
        assert_eq!(junction_axis(Vec2::ZERO, Vec2::ZERO), None);
        let near = [Vec2::new(0.0, 1.0), Vec2::new(0.0, -1.0)];
        let (origin, reach) = junction_line(near, [10.0, 6.0], axis);
        assert_eq!((origin, reach), (Vec2::new(0.0, -1.0), 7.0));
    }

    #[test]
    fn a_flange_reaches_as_far_as_its_corners_on_the_line() {
        let outline = [
            Vec2::new(2.0, 0.0),
            Vec2::new(2.0, 5.0),
            Vec2::new(3.0, 9.0),
        ];
        let (x, y) = (Vec2::new(1.0, 0.0), Vec2::new(0.0, 1.0));
        let shift = |v: Vec2| v + Vec2::new(0.0, 1.0);
        let corner = Vec2::new(2.0, 0.0);
        assert_eq!(flange_reach(outline, corner, x, shift, y), Some(6.0));
        assert_eq!(flange_reach(outline, Vec2::ZERO, x, shift, y), None);
    }

    #[test]
    fn the_room_behind_an_origin_is_its_deepest_point() {
        let outline = [Vec2::new(0.0, -4.0), Vec2::new(1.0, 2.0)];
        let axis = Vec2::new(0.0, 1.0);
        assert_eq!(room_behind(&outline, Vec2::new(0.0, -1.0), axis), 3.0);
    }

    #[test]
    fn a_slit_strip_runs_a_width_past_its_far_end() {
        let corners = slit_strip(Vec2::ZERO, Vec2::new(2.0, 0.0), 0.5).unwrap();
        assert_eq!(
            corners,
            [
                Vec2::new(0.0, 0.25),
                Vec2::new(2.5, 0.25),
                Vec2::new(2.5, -0.25),
                Vec2::new(0.0, -0.25),
            ]
        );
        assert_eq!(slit_strip(Vec2::ZERO, Vec2::ZERO, 0.5), None);
    }

    #[test]
    fn junction_slit_extends_in_both_directions() {
        // Along +Y from (2, 3), depth 2 ends at y=1 and reach 4 ends at y=7.
        assert_eq!(
            junction_slit(Vec2::new(2.0, 3.0), Vec2::new(0.0, 1.0), 4.0, 2.0),
            [Vec2::new(2.0, 1.0), Vec2::new(2.0, 7.0)]
        );
    }
}

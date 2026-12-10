//! Periodic screw sections, land extinction and the surviving radial band.
//!
//! At fixed radius a regular meridian is a height graph G(R,d). Its derivative
//! along a moving cylinder is `G_d*d'+G_x*(rho'-R_d*d')/R_x`. Two such graphs and their
//! pitch translates stay disjoint exactly when their ordered gap stays in (0,P).
//! A fixed sign of the radial gap derivative reduces that test to both radial
//! ends. This checks a continuum of offsets; no sampled section is a certificate.
//! A land can vanish while the band survives, bounded by a unique flank crossing.
//! Its final section closure is distinct from a finite body's global fit limit.
//! The separate focal, global and boundary events follow the distinction in
//! Wallner et al., Self-Intersections of Offset Curves and Surfaces (2001).
//! Deviations: new construction. Interval inverses use at most 48 contractions;
//! family subdivision uses at most 4096 cells and depth 32, without recursion.

use super::screw_offset::ScrewOffsetSection;
use crate::blend::fillet_section::interval::box3::{boxed, cross, dot, norm, subtract};
use crate::blend::fillet_section::interval::Ivl;
use crate::error::{Result, SolidError};
use crate::kernel::CancelToken;
use crate::math::Vec3;

fn bad(reason: &'static str) -> SolidError {
    SolidError::invalid_input(OP, reason)
}

#[derive(Clone, Copy)]
/// A displacement family with one shared, linear operation parameter.
pub struct Affine {
    /// Enclosure of the original value.
    pub origin: Ivl,
    /// Enclosure of its rate through the operation.
    pub rate: Ivl,
}

impl Affine {
    /// Enclose the value over the supplied operation interval.
    pub fn at(self, t: Ivl) -> Ivl {
        self.origin + self.rate * t
    }

    /// Range the difference with its shared family parameter. Ranging the two
    /// radii separately loses common motion and can make ordered lands overlap.
    pub fn stays_above(self, other: Self, family: Ivl) -> bool {
        (self.origin - other.origin + (self.rate - other.rate) * family).lo > 0.0
    }
}

/// A retained thread wall and its displacement through the move.
pub struct Flank {
    /// The exact affine screw section defining the wall.
    pub section: ScrewOffsetSection,
    /// Original radial coordinate is radius.origin+radius.rate*x.
    pub radius: Affine,
    /// The signed normal distance through the operation.
    pub distance: Affine,
    /// The shared radial reference direction.
    pub radial: Vec3,
    /// The operation's cancel token, checked in each budgeted search.
    pub cancel: Option<CancelToken>,
}

const OP: &str = "surface::procedural_sweep::section_order";

/// Stops a budgeted search when the operation is cancelled.
fn cancelled(cancel: Option<&CancelToken>) -> Result<()> {
    cancel.map_or(Ok(()), |token| token.check(OP))
}

/// Certified section coordinates at a moving cylindrical boundary.
pub struct Inverse {
    source: Ivl,
    /// Phase-corrected axial height.
    pub height: Ivl,
    /// Its derivative as the section and radius move together.
    pub height_rate: Ivl,
    /// Derivative of the height graph with respect to radius at fixed offset.
    pub height_by_radius: Ivl,
}

impl Inverse {
    pub(super) const fn parameter(&self) -> Ivl {
        self.source
    }
}

struct GraphDerivative {
    radius: Ivl,
    height_by_radius: Ivl,
}

impl Flank {
    /// Prove the graph and its orientation on a covering of the source interval.
    /// A single wide interval may lose the normal's algebraic dependencies even
    /// though every point is regular. Subdivision tightens that enclosure; all
    /// accepted cells contribute to the global derivative hull.
    fn graph_derivative(&self, source: Ivl, family: Ivl) -> Result<GraphDerivative> {
        let increasing = self.radius.rate.lo > 0.0;
        if !increasing && self.radius.rate.hi >= 0.0 {
            return Err(bad("thread source radial direction is unresolved"));
        }
        let mut pending = vec![(source, 0_u32)];
        let mut budget = 4096_usize;
        let mut result: Option<GraphDerivative> = None;
        while let Some((cell, depth)) = pending.pop() {
            cancelled(self.cancel.as_ref())?;
            budget = budget
                .checked_sub(1)
                .ok_or_else(|| bad("thread graph certificate budget exceeded"))?;
            let value = self.section.meridian_family_chart_bounds(
                cell.lo,
                cell.hi,
                self.radial,
                self.distance.at(family),
            )?;
            if let Some(value) = value.filter(|value| {
                value.oriented_area.lo > 0.0
                    && if increasing {
                        value.section.radius_rate.lo > 0.0
                    } else {
                        value.section.radius_rate.hi < 0.0
                    }
            }) {
                let radius = value.section.radius_rate;
                let slope = value.section.height_rate / radius;
                result = Some(match result {
                    None => GraphDerivative {
                        radius,
                        height_by_radius: slope,
                    },
                    Some(previous) => GraphDerivative {
                        radius: previous.radius.hull(radius),
                        height_by_radius: previous.height_by_radius.hull(slope),
                    },
                });
                continue;
            }
            let mid = cell.mid();
            if depth >= 32 || !(cell.lo < mid && mid < cell.hi) {
                return Err(bad("thread radial graph or regularity is not proved"));
            }
            pending.push((Ivl::new(mid, cell.hi), depth + 1));
            pending.push((Ivl::new(cell.lo, mid), depth + 1));
        }
        result.ok_or_else(|| bad("thread graph has no source interval"))
    }

    /// ||C+d*n|| differs from the original radius by at most |d|. Add the
    /// operation's `displacement` ([`Band::displacement`]) once more to put the
    /// boundary roots strictly inside the search interval; this is the offset
    /// reach margin, not a body bounding-box multiplier. It is the whole
    /// operation's, not this flank's own move: a flank that stays, its section
    /// starting on a land's radius, has that root at its support's end, which
    /// no endpoint sign proves. Original support endpoints are retained.
    /// A support interval enclosing both radial boundaries with a displacement margin.
    ///
    /// # Errors
    /// The required support reaches the axis or is unbounded.
    pub fn domain(&self, radii: [Affine; 2], family: Ivl, displacement: f64) -> Result<Ivl> {
        let [a, b] = radii.map(|r| r.at(family));
        let delta = self.distance.at(family).mag();
        let margin = (Ivl::from(displacement) * Ivl::from(family.mag().max(1.0))).hi;
        let padding = Ivl::from(delta) + Ivl::from(margin);
        let radial = Ivl::new(a.lo.min(b.lo), a.hi.max(b.hi)) + Ivl::new(-padding.hi, padding.hi);
        if radial.lo <= 0.0 || self.radius.rate.mig() <= 0.0 {
            return Err(bad(
                "thread section support reaches its axis or has constant radius",
            ));
        }
        let x = self
            .section
            .source_parameter_range_for_radius(self.radial, radial)?
            .ok_or_else(|| bad("thread source has no positive radial support"))?
            .hull(Ivl::new(0.0, 1.0));
        if !x.lo.is_finite() || !x.hi.is_finite() || x.lo >= x.hi {
            return Err(bad("thread radial inverse has no finite support"));
        }
        Ok(x)
    }

    /// Invert the radial section over a previously placed support interval.
    ///
    /// # Errors
    /// A unique regular intersection cannot be isolated.
    pub fn inverse(&self, x: Ivl, radius: Affine, family: Ivl) -> Result<Inverse> {
        self.inverse_cell(x, radius, family)?
            .ok_or_else(|| bad("thread radial inverse chart is unresolved"))
    }

    fn inverse_cell(&self, mut x: Ivl, radius: Affine, family: Ivl) -> Result<Option<Inverse>> {
        let enclose = |source: Ivl| {
            self.section.meridian_family_chart_bounds(
                source.lo,
                source.hi,
                self.radial,
                self.distance.at(family),
            )
        };
        let derivative = self.graph_derivative(x, family)?;
        let increasing = derivative.radius.lo > 0.0;
        let target = radius.at(family);
        let (Some(left), Some(right)) = (enclose(Ivl::from(x.lo))?, enclose(Ivl::from(x.hi))?)
        else {
            return Ok(None);
        };
        let (left, right) = (left.section.radius, right.section.radius);
        if !(if increasing {
            left.hi < target.lo && right.lo > target.hi
        } else {
            right.hi < target.lo && left.lo > target.hi
        }) {
            return Ok(None);
        }
        // Strict endpoint signs and R_x of one sign prove one root for every
        // family member. Interval Newton only contracts their common enclosure.
        for _ in 0..48 {
            let mid = x.mid();
            let Some(at) = enclose(Ivl::from(mid))? else {
                return Ok(None);
            };
            let next = Ivl::from(mid) - (at.section.radius - target) / derivative.radius;
            let next = Ivl::new(x.lo.max(next.lo), x.hi.min(next.hi));
            if next.lo > next.hi {
                return Err(bad("thread radial inverse lost its proved root"));
            }
            if next == x {
                break;
            }
            x = next;
        }
        let Some(value) = enclose(x)? else {
            return Ok(None);
        };
        // Both enclosures contain the actual derivative at every root. The
        // independently proved global graph bound preserves its strict sign.
        let root_derivative = Ivl::new(
            value.section.radius_rate.lo.max(derivative.radius.lo),
            value.section.radius_rate.hi.min(derivative.radius.hi),
        );
        if root_derivative.lo > root_derivative.hi {
            return Err(bad("thread radial derivative enclosures disagree"));
        }
        let dx = (radius.rate - value.radius_distance * self.distance.rate) / root_derivative;
        let height_rate =
            value.height_distance * self.distance.rate + value.section.height_rate * dx;
        Ok(Some(Inverse {
            source: x,
            height: value.section.height,
            height_rate,
            height_by_radius: value.section.height_rate / root_derivative,
        }))
    }
}

/// A pair of periodic screw flanks bounded radially by two cylindrical lands.
pub struct Band {
    /// The ordered flanks under their common screw motion.
    pub flanks: [Flank; 2],
    /// The inner and outer radii through the operation, respectively.
    pub radii: [Affine; 2],
    /// Positive axial spacing between consecutive turns.
    pub pitch: f64,
    /// Integer pitch translate putting the second section above the first.
    pub winding: i64,
    /// The operation's cancel token, checked in each budgeted search.
    pub cancel: Option<CancelToken>,
}

/// Boundary of the retained section after the cylinder lands are clipped by
/// the periodic flank ordering. Wall parameters belong to the retained sources.
pub enum SectionBoundary {
    /// A retained cylindrical land.
    Cylinder {
        /// Index of the cylinder in the pair of lands.
        index: usize,
        /// Radius during the final move.
        radius: Ivl,
        /// Source parameter enclosure on each flank.
        sources: [Ivl; 2],
    },
    /// A unique intersection of consecutive screw sections after a land vanishes.
    Crossing {
        /// Second height plus this many turns equals first height.
        winding: i64,
        /// Enclosure of the common radius.
        radius: Ivl,
        /// Source parameter enclosure on each flank.
        sources: [Ivl; 2],
    },
}

struct State {
    gaps: [Ivl; 4],
    rates: [Ivl; 4],
    radial_rate: Ivl,
}

fn hull_four([a, b, c, d]: [Ivl; 4], [e, f, g, h]: [Ivl; 4]) -> [Ivl; 4] {
    [a.hull(e), b.hull(f), c.hull(g), d.hull(h)]
}

impl State {
    /// A continuous strictly increasing D(R) has some 0<D<P exactly when
    /// D(upper)>0 and D(lower)<P. Reverse the ends for a decreasing D.
    fn fit_indices(&self) -> Result<[usize; 2]> {
        if self.radial_rate.lo > 0.0 {
            Ok([2, 1])
        } else if self.radial_rate.hi < 0.0 {
            Ok([0, 3])
        } else {
            Err(bad("thread radial order changes over the offset family"))
        }
    }
}

impl Band {
    /// The operation's displacement per unit family: the largest rate of either
    /// flank's offset and of either land's radius.
    #[must_use]
    pub fn displacement(&self) -> f64 {
        self.flanks
            .iter()
            .map(|flank| flank.distance.rate.mag())
            .chain(self.radii.iter().map(|r| r.rate.mag()))
            .fold(0.0, f64::max)
    }

    /// Prove a nonempty ordered section throughout [0,end], including after a
    /// land vanishes, and return its two boundaries at end. Since `D_R` never
    /// vanishes, each clipping root is unique and continues by the implicit
    /// function theorem until it reaches the other radial boundary. Restricting
    /// to 0<D<P excludes every non-neighboring pitch translate as well.
    pub fn surviving_section(&self, end: f64) -> Result<[SectionBoundary; 2]> {
        if !end.is_finite() || end <= 0.0 {
            return Err(bad("invalid thread section family"));
        }
        if self.fit_event(end)?.is_some() {
            return Err(bad("offset thread section has disappeared"));
        }
        let state = self.state(Ivl::from(end))?;
        let [lower, _, upper, _] = state.gaps;
        let increasing = state.radial_rate.lo > 0.0;
        let bounds = [(0, lower), (1, upper)].map(|(index, gap)| {
            let radius = self
                .radii
                .get(index)
                .copied()
                .ok_or_else(|| bad("invalid thread radial boundary"))?
                .at(Ivl::from(end));
            let target = if gap.hi < 0.0 {
                Some(0.0)
            } else if gap.lo > self.pitch {
                Some(self.pitch)
            } else if gap.lo > 0.0 && gap.hi < self.pitch {
                None
            } else {
                return Err(bad("thread section is at an unresolved land event"));
            };
            match target {
                None => Ok(SectionBoundary::Cylinder {
                    index,
                    radius,
                    sources: self.sources_at(radius, end)?,
                }),
                Some(target) => {
                    // The strict endpoint signs and D_R prove one root; interval
                    // Newton contracts it without changing its branch identity.
                    if (index == 0) != (increasing == (target == 0.0)) {
                        return Err(bad("thread section has no surviving radial interval"));
                    }
                    let radius = self.crossing_radius(target, end, state.radial_rate)?;
                    Ok(SectionBoundary::Crossing {
                        winding: self.winding - i64::from(target != 0.0),
                        radius,
                        sources: self.sources_at(radius, end)?,
                    })
                }
            }
        });
        let [lower, upper] = bounds;
        let bounds = [lower?, upper?];
        for boundary in &bounds {
            let (radius, sources) = match boundary {
                SectionBoundary::Cylinder {
                    radius, sources, ..
                } => (radius, sources),
                SectionBoundary::Crossing {
                    winding,
                    radius,
                    sources,
                } => {
                    if *winding != self.winding && *winding != self.winding - 1 {
                        return Err(bad("thread crossing is not a neighboring periodic branch"));
                    }
                    (radius, sources)
                }
            };
            if !radius.lo.is_finite()
                || !radius.hi.is_finite()
                || sources
                    .iter()
                    .any(|s| !s.lo.is_finite() || !s.hi.is_finite())
            {
                return Err(bad("thread boundary enclosure is not finite"));
            }
        }
        Ok(bounds)
    }

    fn sources_at(&self, radius: Ivl, end: f64) -> Result<[Ivl; 2]> {
        let [a, b] = self.flanks.each_ref().map(|flank| {
            let family = Ivl::from(end);
            flank
                .inverse(
                    flank.domain(self.radii, family, self.displacement())?,
                    Affine {
                        origin: radius,
                        rate: Ivl::from(0.0),
                    },
                    family,
                )
                .map(|value| value.source)
        });
        Ok([a?, b?])
    }

    fn crossing_radius(&self, target: f64, end: f64, derivative: Ivl) -> Result<Ivl> {
        let family = Ivl::from(end);
        let [lower, upper] = self.radii.map(|r| r.at(family));
        let mut radius = Ivl::new(lower.lo, upper.hi);
        for _ in 0..48 {
            let mid = radius.mid();
            let [a, b] = self.flanks.each_ref().map(|flank| {
                flank
                    .inverse(
                        flank.domain(self.radii, family, self.displacement())?,
                        Affine {
                            origin: Ivl::from(mid),
                            rate: Ivl::from(0.0),
                        },
                        family,
                    )
                    .map(|value| value.height)
            });
            let gap = b? - a? + Ivl::from(self.winding as f64) * Ivl::from(self.pitch)
                - Ivl::from(target);
            let next = Ivl::from(mid) - gap / derivative;
            let next = Ivl::new(radius.lo.max(next.lo), radius.hi.min(next.hi));
            if next.lo > next.hi {
                return Err(bad("thread flank crossing lost its proved root"));
            }
            if next == radius {
                break;
            }
            radius = next;
        }
        Ok(radius)
    }

    /// Enclose the first of all four boundary extinction events through `end`.
    /// Every other boundary gap is proved positive up to that event, by its
    /// signed family derivative or a positive whole-family enclosure. `state`
    /// also proves radial ordering and local regularity over the entire path.
    pub fn first_event(&self, end: f64) -> Result<Option<Ivl>> {
        self.boundary_event(end, false)
    }

    /// The first disappearance of the surviving radial section, allowing a
    /// cylindrical land to be replaced by the flanks' unique helical meeting.
    /// This is a section event, not a largest offset for a finite B-rep: caps,
    /// other walls, and the construction of changed adjacency are separate.
    pub fn fit_event(&self, end: f64) -> Result<Option<Ivl>> {
        self.boundary_event(end, true)
    }

    fn boundary_event(&self, end: f64, surviving: bool) -> Result<Option<Ivl>> {
        if !end.is_finite()
            || end <= 0.0
            || !self.pitch.is_finite()
            || self.pitch <= 0.0
            || self.winding.unsigned_abs() > 12_000
        {
            return Err(bad("invalid thread event family"));
        }
        let initial = self.state(Ivl::from(0.0))?;
        let final_state = self.state(Ivl::from(end))?;
        let whole = self.state(Ivl::new(0.0, end))?;
        let mut result: Option<Ivl> = None;
        for (index, (((start, finish), gap), rate)) in initial
            .gaps
            .into_iter()
            .zip(final_state.gaps)
            .zip(whole.gaps)
            .zip(whole.rates)
            .enumerate()
        {
            if surviving && !whole.fit_indices()?.contains(&index) {
                continue;
            }
            if start.lo <= 0.0 {
                return Err(bad("original thread sections are not proved ordered"));
            }
            if gap.lo > 0.0 || rate.lo >= 0.0 || (rate.hi < 0.0 && finish.lo > 0.0) {
                continue;
            }
            if finish.lo > 0.0 {
                self.positive_gap_through(index, end)?;
                continue;
            }
            if finish.hi >= 0.0 {
                return Err(bad("first thread boundary event is not resolved"));
            }
            let event = self.event_bracket(index, end)?;
            result = Some(match result {
                None => event,
                Some(previous) => Ivl::new(previous.lo.min(event.lo), previous.hi.min(event.hi)),
            });
        }
        Ok(result)
    }

    /// A nonmonotone gap can still remain strictly positive. Cover the whole
    /// family by positive interval enclosures rather than infer its sign from
    /// endpoint evaluations or require one global derivative enclosure.
    fn positive_gap_through(&self, gap: usize, end: f64) -> Result<()> {
        let mut pending = vec![(Ivl::new(0.0, end), 0_u32)];
        let mut budget = 4096_usize;
        while let Some((family, depth)) = pending.pop() {
            cancelled(self.cancel.as_ref())?;
            budget = budget
                .checked_sub(1)
                .ok_or_else(|| bad("thread gap positivity budget exceeded"))?;
            let value = self
                .state(family)?
                .gaps
                .get(gap)
                .copied()
                .ok_or_else(|| bad("invalid thread event index"))?;
            if value.lo > 0.0 {
                continue;
            }
            let mid = family.mid();
            if value.hi <= 0.0 || depth >= 32 || !(family.lo < mid && mid < family.hi) {
                return Err(bad(
                    "thread gap is not proved positive throughout the family",
                ));
            }
            pending.push((Ivl::new(mid, family.hi), depth + 1));
            pending.push((Ivl::new(family.lo, mid), depth + 1));
        }
        Ok(())
    }

    fn state(&self, family: Ivl) -> Result<State> {
        let mut pending = vec![(family, 0_u32)];
        let mut budget = 4096_usize;
        let mut result: Option<State> = None;
        while let Some((cell, depth)) = pending.pop() {
            cancelled(self.cancel.as_ref())?;
            budget = budget
                .checked_sub(1)
                .ok_or_else(|| bad("thread family chart budget exceeded"))?;
            if let Some(state) = self.state_cell(cell)? {
                result = Some(match result {
                    None => state,
                    Some(previous) => State {
                        gaps: hull_four(previous.gaps, state.gaps),
                        rates: hull_four(previous.rates, state.rates),
                        radial_rate: previous.radial_rate.hull(state.radial_rate),
                    },
                });
                continue;
            }
            let mid = cell.mid();
            if depth >= 32 || !(cell.lo < mid && mid < cell.hi) {
                return Err(bad(
                    "thread radial ordering is not proved over its offset family",
                ));
            }
            pending.push((Ivl::new(mid, cell.hi), depth + 1));
            pending.push((Ivl::new(cell.lo, mid), depth + 1));
        }
        result.ok_or_else(|| bad("thread family has no interval"))
    }

    /// A chart enclosure can lose the sign of the radial gap derivative over
    /// a wide offset interval. None requests subdivision of that interval;
    /// every accepted cell still proves regularity and ordering everywhere.
    fn state_cell(&self, family: Ivl) -> Result<Option<State>> {
        let [lower, upper] = self.radii;
        if !upper.stays_above(lower, family) {
            return Ok(None);
        }
        let [a, b] = &self.flanks;
        let xa = a.domain(self.radii, family, self.displacement())?;
        let xb = b.domain(self.radii, family, self.displacement())?;
        let [a_lower, a_upper] = self.radii.map(|r| a.inverse_cell(xa, r, family));
        let [b_lower, b_upper] = self.radii.map(|r| b.inverse_cell(xb, r, family));
        let (Some(a_lower), Some(a_upper), Some(b_lower), Some(b_upper)) =
            (a_lower?, a_upper?, b_lower?, b_upper?)
        else {
            return Ok(None);
        };
        // The search support has padding to bracket the inverse. Radial gap
        // ordering is needed only between the two cylinder roots, not on that
        // padding, where even a regular continued wall can turn in height.
        // Monotone R(x) proves these endpoint-root hulls cover the entire band.
        let aa = a.graph_derivative(a_lower.source.hull(a_upper.source), family)?;
        let bb = b.graph_derivative(b_lower.source.hull(b_upper.source), family)?;
        let radial_rate = bb.height_by_radius - aa.height_by_radius;
        if radial_rate.mig() <= 0.0 {
            return Ok(None);
        }
        let [(lower, dlower), (upper, dupper)] =
            [(a_lower, b_lower), (a_upper, b_upper)].map(|(first, second)| {
                (
                    second.height - first.height
                        + Ivl::from(self.winding as f64) * Ivl::from(self.pitch),
                    second.height_rate - first.height_rate,
                )
            });
        let period = Ivl::from(self.pitch);
        Ok(Some(State {
            gaps: [lower, period - lower, upper, period - upper],
            rates: [
                dlower,
                Ivl::from(0.0) - dlower,
                dupper,
                Ivl::from(0.0) - dupper,
            ],
            radial_rate,
        }))
    }

    /// Proves every intermediate offset on [0,1] remains a regular, ordered
    /// periodic band. Returns the final roots needed for support continuation.
    pub fn certify(&self) -> Result<[[Ivl; 2]; 2]> {
        if !self.pitch.is_finite() || self.pitch <= 0.0 || self.winding.unsigned_abs() > 12_000 {
            return Err(bad(
                "thread band needs a finite positive pitch and bounded winding",
            ));
        }
        // This constructor still requires two cylindrical lands. The surviving
        // section certificate is also valid after their extinction, but using
        // its Crossing boundary requires the topology builder to change adjacency.
        let boundaries = self.surviving_section(1.0)?;
        for (expected, boundary) in boundaries.iter().enumerate() {
            match boundary {
                SectionBoundary::Cylinder {
                    index,
                    radius,
                    sources,
                } => {
                    if *index != expected
                        || !radius.lo.is_finite()
                        || sources
                            .iter()
                            .any(|s| !s.lo.is_finite() || !s.hi.is_finite())
                    {
                        return Err(bad("thread cylinder boundary is unresolved"));
                    }
                }
                SectionBoundary::Crossing { .. } => {
                    return Err(bad(
                        "thread land is replaced by a helical crossing; changed adjacency is required",
                    ));
                }
            }
        }
        let initial = self.state(Ivl::from(0.0))?;
        if initial.gaps.iter().any(|gap| gap.lo <= 0.0) {
            return Err(bad("original thread sections are not proved ordered"));
        }
        let mut pending = vec![(Ivl::new(0.0, 1.0), 0_u32)];
        let mut budget = 4096_usize;
        while let Some((family, depth)) = pending.pop() {
            cancelled(self.cancel.as_ref())?;
            budget = budget
                .checked_sub(1)
                .ok_or_else(|| bad("thread ordering certificate budget exceeded"))?;
            let state = self.state(family)?;
            if state.gaps.iter().all(|gap| gap.lo > 0.0) {
                continue;
            }
            if state.gaps.iter().any(|gap| gap.hi <= 0.0) {
                return Err(bad("offset thread sections reach a land-extinction event"));
            }
            let mid = family.mid();
            if depth >= 32 || !(family.lo < mid && mid < family.hi) {
                return Err(bad(
                    "thread section ordering is unresolved at a boundary event",
                ));
            }
            pending.push((Ivl::new(mid, family.hi), depth + 1));
            pending.push((Ivl::new(family.lo, mid), depth + 1));
        }
        let final_family = Ivl::from(1.0);
        let [first, second] = self.flanks.each_ref().map(|flank| -> Result<[Ivl; 2]> {
            let source = flank.domain(self.radii, Ivl::new(0.0, 1.0), self.displacement())?;
            let [a, b] = self.radii;
            Ok([
                flank.inverse(source, a, final_family)?.source,
                flank.inverse(source, b, final_family)?.source,
            ])
        });
        Ok([first?, second?])
    }

    /// A zero of a strictly decreasing endpoint gap is the unique first event
    /// for that gap. Returned root enclosures come from interval signs,
    /// never from rebuilding offsets or a sampled geometric predicate.
    pub fn event_bracket(&self, gap: usize, end: f64) -> Result<Ivl> {
        let rate = self.decreasing_gap_rate(gap, end)?;
        let value = |t: f64| -> Result<Ivl> {
            self.state(Ivl::from(t))?
                .gaps
                .get(gap)
                .copied()
                .ok_or_else(|| bad("invalid thread event index"))
        };
        if value(0.0)?.lo <= 0.0 || value(end)?.hi >= 0.0 {
            return Err(bad("thread event has no proved sign bracket"));
        }
        let (mut lo, mut hi) = (0.0, end);
        for _ in 0..64 {
            let mid = lo + (hi - lo) * 0.5;
            if !(lo < mid && mid < hi) {
                break;
            }
            let at = value(mid)?;
            if at.lo > 0.0 {
                lo = mid;
            } else if at.hi < 0.0 {
                hi = mid;
            } else {
                // The root enclosure follows from the mean-value theorem and
                // the proved derivative over the complete original bracket.
                let root = Ivl::from(mid) - at / rate;
                return Ok(Ivl::new(lo.max(root.lo), hi.min(root.hi)));
            }
        }
        Ok(Ivl::new(lo, hi))
    }

    /// The implicit radius root varies with the requested offset. Enclosing
    /// that entire motion in one interval can lose the sign of dG/dlambda.
    /// Prove that sign over a covering of the complete family, and retain the
    /// hull as the mean-value bound used by event root isolation.
    fn decreasing_gap_rate(&self, gap: usize, end: f64) -> Result<Ivl> {
        if !end.is_finite() || end <= 0.0 {
            return Err(bad("invalid thread event family"));
        }
        let mut pending = vec![(Ivl::new(0.0, end), 0_u32)];
        let mut budget = 4096_usize;
        let mut result: Option<Ivl> = None;
        while let Some((family, depth)) = pending.pop() {
            cancelled(self.cancel.as_ref())?;
            budget = budget
                .checked_sub(1)
                .ok_or_else(|| bad("thread event derivative budget exceeded"))?;
            let rate = self
                .state(family)?
                .rates
                .get(gap)
                .copied()
                .ok_or_else(|| bad("invalid thread event index"))?;
            if rate.hi < 0.0 {
                result = Some(result.map_or(rate, |old| old.hull(rate)));
                continue;
            }
            let mid = family.mid();
            if rate.lo >= 0.0 || depth >= 32 || !(family.lo < mid && mid < family.hi) {
                return Err(bad("thread event monotonicity is not proved"));
            }
            pending.push((Ivl::new(mid, family.hi), depth + 1));
            pending.push((Ivl::new(family.lo, mid), depth + 1));
        }
        result.ok_or_else(|| bad("thread event has no offset interval"))
    }
}

/// Axial motion of a helix/plane endpoint. Unlike an interior fixed-azimuth
/// point, the endpoint also changes azimuth to stay on the tilted plane.
///
/// # Errors
/// The cone of directions at the plane does not prove a transverse crossing.
pub fn cap_axial_motion(
    plane: &crate::geom::axis2_placement::Axis2Placement,
    axis: Vec3,
    rise: Ivl,
    radius: Ivl,
    root: &Inverse,
    radius_rate: Ivl,
    radius_derivatives: [f64; 2],
) -> Result<f64> {
    let normal = cross(
        boxed(plane.x_axis().to_array()),
        boxed(plane.y_axis().to_array()),
    );
    let axis = super::screw_offset::unit_axis(axis)?;
    let axial = dot(normal, axis);
    let transverse = norm(cross(normal, axis));
    // h=G(rho,lambda)+rise*phi and rho=rho(h,phi,lambda).
    // Invert their height coupling before differentiating the cap equation.
    let [radius_by_angle, radius_by_height] = radius_derivatives;
    let rh = Ivl::new(-radius_by_height, radius_by_height);
    let rp = Ivl::new(-radius_by_angle, radius_by_angle);
    let divisor = Ivl::from(1.0) - root.height_by_radius * rh;
    if divisor.lo <= 0.0 {
        return Err(bad("thread radial-height coupling is not transverse"));
    }
    let h_lambda = root.height_rate / divisor;
    let h_phi = (rise + root.height_by_radius * rp) / divisor;
    let r_lambda = radius_rate + rh * h_lambda;
    let r_phi = rp + rh * h_phi;
    let angular = Ivl::from(radius.mag()) + Ivl::from(r_phi.mag());
    let denominator = Ivl::from(axial.mig()) * Ivl::from(h_phi.mig()) - transverse * angular;
    if denominator.lo <= 0.0 {
        return Err(bad("thread cap crossing is not proved transverse"));
    }
    // Eliminating phi_lambda cancels the axial terms in h_lambda at the cap.
    let motion = transverse
        * (Ivl::from(h_lambda.mag()) * angular
            + Ivl::from(h_phi.mag()) * Ivl::from(r_lambda.mag()))
        / denominator;
    if !motion.hi.is_finite() {
        return Err(bad("thread cap endpoint motion is unbounded"));
    }
    Ok(motion.hi)
}

/// Enclose the cap's axial coordinates over the complete radial disk and prove
/// every screw orbit crosses it transversely. Two returned slabs must also be
/// disjoint before their cap crossings are known to be ordered.
///
/// # Errors
/// The plane is not proved transverse to every orbit in the disk.
pub fn cap_slab(
    placement: &crate::geom::axis2_placement::Axis2Placement,
    origin: Vec3,
    axis: Vec3,
    rise: Ivl,
    radius_max: f64,
) -> Result<Ivl> {
    let n = cross(
        boxed(placement.x_axis().to_array()),
        boxed(placement.y_axis().to_array()),
    );
    let axis = super::screw_offset::unit_axis(axis)?;
    let axial = dot(n, axis);
    let normal_perp = cross(n, axis);
    let amplitude = norm(normal_perp) * Ivl::from(radius_max);
    if axial.mig() <= 0.0 || (Ivl::from(rise.mig()) * Ivl::from(axial.mig())).lo <= amplitude.hi {
        return Err(bad(
            "thread endcap is not proved transverse to every screw orbit",
        ));
    }
    let c = dot(
        n,
        subtract(
            boxed(placement.origin().to_array()),
            boxed(origin.to_array()),
        ),
    );
    Ok((c + Ivl::new(-amplitude.hi, amplitude.hi)) / axial)
}

/// Choose a positive radial reference after projecting coordinate directions off the axis.
/// The section certificate normalizes this same frame; no coordinate direction must
/// itself be perpendicular to the carrier.
///
/// # Errors
/// A nonfinite or degenerate carrier axis.
pub fn positive_radial_reference(
    origin: Vec3,
    axis: Vec3,
    points: &[Vec3],
) -> Result<Option<Vec3>> {
    let unit = super::screw_offset::unit_axis(axis)?;
    for reference in [Vec3::X, -Vec3::X, Vec3::Y, -Vec3::Y, Vec3::Z, -Vec3::Z] {
        if norm(cross(unit, boxed(reference.to_array()))).lo <= 0.0 {
            continue;
        }
        let (e, _, _) = super::screw_offset::meridian_frame(axis, reference)?;
        if !points.is_empty()
            && points
                .iter()
                .all(|p| dot(subtract(boxed(p.to_array()), boxed(origin.to_array())), e).lo > 0.0)
        {
            return Ok(Some(reference));
        }
    }
    Ok(None)
}

/// Enclose the common point of a normal-offset flank, a parallel cylinder and
/// a transverse cap. The cylinder bounds the section radius. The cap slab and
/// pitch bound the unwrapped turn, including a stored cap with a slight tilt.
///
/// # Errors
/// Invalid geometry or an inverse whose radial root cannot be isolated.
pub fn thread_cap_corner(
    k: &crate::kernel::Kernel,
    wall: &super::ProceduralSweep,
    cylinder: &crate::surface::cone::Cone,
    cap: &crate::geom::axis2_placement::Axis2Placement,
    tolerance: f64,
) -> Result<Option<Vec3>> {
    use crate::blend::fillet_section::interval::sin_cos_certified;
    let (Some(source), Some(motion)) = (wall.normal_offset_source(), wall.screw()) else {
        return Ok(None);
    };
    let axis = motion.axis();
    let origin = motion.origin();
    let Some(band) = parallel_cylinder_band(cylinder, origin, axis, tolerance)? else {
        return Ok(None);
    };
    let radius = band.radius;
    let [start, end] = source.points;
    let Some(radial) = positive_radial_reference(origin, axis, &[start, end])? else {
        return Ok(None);
    };
    let lead =
        Ivl::from(motion.pitch()) / Ivl::checked(std::f64::consts::TAU, std::f64::consts::TAU);
    if lead.mig() <= 0.0 {
        return Ok(None);
    }
    let [w0, w1] = source.parameters.map(Ivl::from);
    let native = wall.profile().natural_interval();
    let domain = Ivl::new(
        ((Ivl::from(native.min()) - w0) / (w1 - w0)).hi,
        ((Ivl::from(native.max()) - w0) / (w1 - w0)).lo,
    );
    let fixed = |origin| Affine {
        origin,
        rate: Ivl::from(0.0),
    };
    let section = source.section(motion)?;
    let [radial_origin, radial_rate] = section.source_radial_projection(radial)?;
    let flank = Flank {
        section,
        radius: Affine {
            origin: radial_origin,
            rate: radial_rate,
        },
        distance: fixed(Ivl::from(source.distance)),
        radial,
        cancel: k.cancel.clone(),
    };
    let root = flank.inverse(domain, fixed(radius), Ivl::from(0.0))?;
    if band.radius_by_angle > 0.0 {
        cap_axial_motion(
            cap,
            axis,
            lead,
            radius,
            &root,
            Ivl::from(0.0),
            [band.radius_by_angle, band.radius_by_height],
        )?;
    }
    let height = cap_slab(cap, origin, axis, lead, radius.hi)?;
    if height.mag() > band.height_limit {
        return Ok(None);
    }
    let angle = (height - root.height) / lead;
    let profile = root.parameter();
    let phase = flank
        .section
        .meridian_bounds(profile.lo, profile.hi, radial)?
        .phase;
    let turn = angle - phase;
    let (Some(&first), Some(&last)) = (wall.stations().first(), wall.stations().last()) else {
        return Ok(None);
    };
    if !(first <= turn.lo && turn.hi <= last) {
        return Ok(None);
    }
    let (sin, cos) = sin_cos_certified(angle);
    let (e, f, axis_frame) = super::screw_offset::meridian_frame(axis, radial)?;
    let mut bounds = boxed(origin.to_array());
    for (((coordinate, k), e), f) in bounds.iter_mut().zip(axis_frame).zip(e).zip(f) {
        *coordinate = *coordinate + k * height + radius * (e * cos + f * sin);
    }
    let point = bounds.map(Ivl::mid);
    let enclosure = bounds
        .into_iter()
        .zip(point)
        .fold(Ivl::from(0.0), |sum, (x, p)| {
            sum + Ivl::from((x - Ivl::from(p)).mag())
        })
        .hi;
    let [x, y, z] = point;
    Ok((enclosure.is_finite() && enclosure <= tolerance).then_some(Vec3::new(x, y, z)))
}

/// Prove that an unchanged non-neighbouring plane misses the whole thread band.
pub fn plane_clears_thread(
    p: &crate::geom::axis2_placement::Axis2Placement,
    origin: Vec3,
    axis: Vec3,
    height: Ivl,
    radius: f64,
    tolerance: f64,
) -> bool {
    let n = cross(boxed(p.x_axis().to_array()), boxed(p.y_axis().to_array()));
    let centre = dot(
        n,
        subtract(boxed(origin.to_array()), boxed(p.origin().to_array())),
    );
    let Ok(axis) = super::screw_offset::unit_axis(axis) else {
        return false;
    };
    let axial = dot(n, axis) * height;
    let transverse = (norm(cross(n, axis)) * Ivl::from(radius)).hi;
    let signed = centre + axial + Ivl::new(-transverse, transverse);
    let margin = (norm(n) * Ivl::from(tolerance)).hi;
    signed.lo.is_finite()
        && signed.hi.is_finite()
        && margin.is_finite()
        && (signed.lo > margin || signed.hi < -margin)
}

/// Parameter enclosure of the entire cap disk. Each coordinate's transverse
/// amplitude is R sqrt(1 - a_i² / (a·a)). Inverting
/// the literal Gram matrix retains stored tilt and scale without normalization.
///
/// # Errors
/// The plane placement is singular.
pub fn cap_disk_parameters(
    placement: &crate::geom::axis2_placement::Axis2Placement,
    scale: [f64; 2],
    origin: Vec3,
    axis: Vec3,
    radius_max: f64,
    height: Ivl,
) -> Result<[Ivl; 2]> {
    let unit = super::screw_offset::unit_axis(axis)?;
    let disk = unit.map(|k| {
        let amplitude = (Ivl::from(radius_max) * (Ivl::from(1.0) - k.square()).sqrt()).hi;
        k * height + Ivl::new(-amplitude, amplitude)
    });
    let [x, y, z] = boxed(origin.to_array());
    let [a, b, c] = disk;
    let q = subtract([x + a, y + b, z + c], boxed(placement.origin().to_array()));
    let x = boxed(placement.x_axis().to_array());
    let y = boxed(placement.y_axis().to_array());
    let xx = dot(x, x);
    let xy = dot(x, y);
    let yy = dot(y, y);
    let determinant = xx * yy - xy * xy;
    let [sx, sy] = scale;
    if determinant.lo <= 0.0 || sx == 0.0 || sy == 0.0 {
        return Err(bad("thread endcap placement is singular"));
    }
    let u = (yy * dot(x, q) - xy * dot(y, q)) / determinant / Ivl::from(sx);
    let v = (xx * dot(y, q) - xy * dot(x, q)) / determinant / Ivl::from(sy);
    Ok([u, v])
}

/// Radius and angular derivative bounds for a parallel cylindrical support.
pub struct CylinderBand {
    /// All radial distances measured from the screw axis.
    pub radius: Ivl,
    /// Upper bound on the absolute derivative of that distance with azimuth.
    pub radius_by_angle: f64,
    /// Radial derivative with respect to physical axial height.
    pub radius_by_height: f64,
    /// The band is certified over |height| <= this limit (infinite when parallel).
    pub height_limit: f64,
}

/// Prove coaxiality about a signed coordinate axis and enclose the circle radius.
///
/// # Errors
/// A proved coaxial support has a nonpositive or unbounded radius.
pub fn coaxial_cylinder_radius(
    cone: &crate::surface::cone::Cone,
    origin: Vec3,
    axis: Vec3,
) -> Result<Option<Ivl>> {
    Ok(parallel_cylinder_band(cone, origin, axis, 0.0)?.map(|band| band.radius))
}

struct CylinderSection {
    x: [Ivl; 3],
    y: [Ivl; 3],
    centre: [Ivl; 3],
    drift: f64,
    parallel: bool,
}

/// The literal cylinder's ellipse on each carrier-height plane.
fn cylinder_section(
    frame: &crate::surface::cone::ConeCanonical,
    origin: Vec3,
    axis: Vec3,
) -> Result<Option<CylinderSection>> {
    let x = frame.origin.x_axis();
    let y = frame.origin.y_axis();
    let orthogonal = |v| {
        crate::geom::expansion::dot(axis, v).is_some_and(|d| crate::geom::expansion::is_zero(&d))
    };
    let parallel = orthogonal(x) && orthogonal(y);
    let unit = super::screw_offset::unit_axis(axis)?;
    let centre = frame.origin.origin();
    let delta = subtract(boxed(centre.to_array()), boxed(origin.to_array()));
    let scaled = |a: [Ivl; 3], t: Ivl| a.map(|v| v * t);
    let (bx, by, transverse, slope) = if parallel {
        let a = boxed(axis.to_array());
        let axial = dot(delta, a) / dot(a, a);
        let coaxial = crate::geom::expansion::cross(centre, axis)
            .zip(crate::geom::expansion::cross(origin, axis))
            .is_some_and(|(a, b)| {
                a.iter().zip(&b).all(|(a, b)| {
                    crate::geom::expansion::is_zero(&crate::geom::expansion::sub(a, b))
                })
            });
        let transverse = if coaxial {
            [Ivl::from(0.0); 3]
        } else {
            subtract(delta, scaled(a, axial))
        };
        (boxed(x.to_array()), boxed(y.to_array()), transverse, 0.0)
    } else {
        // At height h the cylinder cuts the carrier's transverse plane in
        // q0 + w*h + R*(X*cos(t)+Y*sin(t)). Solve its own axial parameter
        // before projecting; this keeps every stored frame coefficient.
        let n = super::screw_offset::unit_axis(frame.origin.z_axis())?;
        let axial = dot(unit, n);
        if axial.mig() <= 0.0 {
            return Ok(None);
        }
        let project = |v| subtract(v, scaled(n, dot(unit, v) / axial));
        let w = subtract(scaled(n, Ivl::from(1.0) / axial), unit);
        (
            project(boxed(x.to_array())),
            project(boxed(y.to_array())),
            project(delta),
            norm(w).hi,
        )
    };
    Ok(Some(CylinderSection {
        x: bx,
        y: by,
        centre: transverse,
        drift: slope,
        parallel,
    }))
}

/// Enclose a parallel circular cylinder whose axis differs from the screw axis by
/// at most `centre_budget`. With transverse centre displacement q and ray direction e,
/// the positive root is q·e + sqrt(R² - |q|² + (q·e)²).
///
/// # Errors
/// A proved parallel support has a nonpositive or unbounded radius.
pub fn parallel_cylinder_band(
    cone: &crate::surface::cone::Cone,
    origin: Vec3,
    axis: Vec3,
    centre_budget: f64,
) -> Result<Option<CylinderBand>> {
    let frame = cone.canonical();
    if frame.semi_angle_deg != 0.0 {
        return Ok(None);
    }
    let axis_length = norm(boxed(axis.to_array()));
    if axis_length.lo <= 0.0 || !axis_length.hi.is_finite() {
        return Ok(None);
    }
    let Some(section) = cylinder_section(&frame, origin, axis)? else {
        return Ok(None);
    };
    let CylinderSection {
        x: bx,
        y: by,
        centre: transverse,
        drift: slope,
        parallel,
    } = section;
    let exact_zero = transverse.iter().all(|x| x.lo == 0.0 && x.hi == 0.0);
    let offset = if exact_zero { 0.0 } else { norm(transverse).hi };
    let height_limit = if parallel {
        f64::INFINITY
    } else {
        // Use half the remaining centre budget for axial drift. The other
        // half keeps the outward-rounded bound strictly inside that budget.
        let room = Ivl::from(centre_budget) - Ivl::from(offset);
        if room.lo <= 0.0 || !slope.is_finite() || slope <= 0.0 {
            return Ok(None);
        }
        (room / (Ivl::from(2.0) * Ivl::from(slope))).lo
    };
    let e = Ivl::from(if parallel {
        offset
    } else {
        (Ivl::from(offset) + Ivl::from(slope) * Ivl::from(height_limit)).hi
    });
    let xx = dot(bx, bx);
    let yy = dot(by, by);
    let xy = dot(bx, by).mag();
    // Gershgorin bounds for the squared radius of x cos(t) + y sin(t).
    let low = (Ivl::from(xx.lo.min(yy.lo)) - Ivl::from(xy)).lo;
    let high = (Ivl::from(xx.hi.max(yy.hi)) + Ivl::from(xy)).hi;
    if low <= 0.0 {
        return Ok(None);
    }
    let circle = Ivl::from(frame.radius) * Ivl::checked(low, high).sqrt();
    if circle.lo <= 0.0 || !circle.hi.is_finite() {
        return Err(bad("parallel circle radius is not finite and positive"));
    }
    if e.hi > centre_budget || circle.lo <= e.hi {
        return Ok(None);
    }
    // For the translated ellipse z = rho e(theta) - q, z^T A z = 1.
    // Write A = lambda I + E with lambda = 1/r_max². Then
    // |rho'| <= rho (lambda |q| + ||E|| r_max) /
    // (lambda (rho - |q|) - ||E|| r_max).
    let one = Ivl::from(1.0);
    let rmin = Ivl::from(circle.lo);
    let rmax = Ivl::from(circle.hi);
    let lambda = one / (rmax * rmax);
    let spread = one / (rmin * rmin) - lambda;
    let numerator = lambda * e + spread * rmax;
    // z's component across the ray is at most |q|, so its positive
    // component along it is at least sqrt(rmin² - |q|²).
    let denominator = lambda * (rmin * rmin - e * e).sqrt() - spread * rmax;
    if denominator.lo <= 0.0 {
        return Ok(None);
    }
    let radius_by_angle = ((rmax + e) * numerator / denominator).hi;
    let radius_by_height = if parallel {
        0.0
    } else {
        (rmax * Ivl::from(slope) / (rmin * rmin) / denominator).hi
    };
    if !radius_by_height.is_finite() || !radius_by_angle.is_finite() {
        return Ok(None);
    }
    Ok(Some(CylinderBand {
        radius: circle + Ivl::new(-e.hi, e.hi),
        radius_by_angle,
        radius_by_height,
        height_limit,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::surface::procedural_sweep::ScrewMotion;

    #[test]
    fn a_parallel_land_bounds_the_actual_radius_and_azimuthal_rate() {
        use crate::geom::axis2_placement::Axis2Placement;
        use crate::kernel::Kernel;
        use crate::surface::cone::Cone;

        let k = Kernel::default();
        let cylinder = |centre, radius| {
            let frame = Axis2Placement::new(centre, Vec3::X, Vec3::Y);
            Cone::create_canonical_cylinder(&k, &frame, radius).unwrap()
        };
        let coaxial = cylinder(Vec3::new(0.0, 0.0, 40.0), 5.0);
        let radius = coaxial_cylinder_radius(&coaxial, Vec3::ZERO, Vec3::Z)
            .unwrap()
            .unwrap();
        assert!(radius.lo <= 5.0 && radius.hi >= 5.0);

        let shifted = cylinder(Vec3::new(0.001, 0.0, 40.0), 5.0);
        assert!(coaxial_cylinder_radius(&shifted, Vec3::ZERO, Vec3::Z)
            .unwrap()
            .is_none());
        let band = parallel_cylinder_band(&shifted, Vec3::ZERO, Vec3::Z, 0.002)
            .unwrap()
            .unwrap();
        assert!(band.radius.lo <= 4.999 && band.radius.hi >= 5.001);
        assert!(band.radius_by_angle >= 0.001);

        let touching_axis = cylinder(Vec3::new(5.0, 0.0, 0.0), 5.0);
        assert!(
            parallel_cylinder_band(&touching_axis, Vec3::ZERO, Vec3::Z, 6.0)
                .unwrap()
                .is_none()
        );
    }

    fn band() -> Band {
        let motion = ScrewMotion::new(Vec3::ZERO, Vec3::Z, 1.5, None).unwrap();
        let flanks = [-1.0, 1.0].map(|sign| Flank {
            section: ScrewOffsetSection::new(
                Vec3::new(4.0, 0.0, sign * 0.2),
                Vec3::new(5.2, 0.0, sign * 0.62),
                &motion,
                0.0,
            )
            .unwrap(),
            radius: Affine {
                origin: Ivl::from(4.0),
                rate: Ivl::from(1.2),
            },
            distance: Affine {
                origin: Ivl::from(0.0),
                rate: Ivl::from(0.02),
            },
            radial: Vec3::X,
            cancel: None,
        });
        Band {
            flanks,
            radii: [4.1, 5.0].map(|r| Affine {
                origin: Ivl::from(r),
                rate: Ivl::from(0.0),
            }),
            pitch: 1.5,
            winding: 0,
            cancel: None,
        }
    }

    #[test]
    fn a_finite_thread_move_certifies_both_lands_throughout_the_move() {
        let band = band();
        assert!(band.first_event(1.0).unwrap().is_none());
        let roots = band.certify().unwrap();
        assert!(roots
            .into_iter()
            .flatten()
            .all(|x| 0.0 < x.lo && x.hi < 1.0));
        let [left, right] = band.surviving_section(1.0).unwrap();
        assert!(matches!(left, SectionBoundary::Cylinder { index: 0, .. }));
        assert!(matches!(right, SectionBoundary::Cylinder { index: 1, .. }));
    }

    #[test]
    fn cancellation_stops_section_certification() {
        let mut band = band();
        let token = CancelToken::new();
        token.cancel();
        band.cancel = Some(token);
        assert!(band
            .first_event(1.0)
            .is_err_and(|error| error.is_unported_or_cancelled()));
    }
}

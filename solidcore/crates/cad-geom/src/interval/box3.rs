//! Vector arithmetic on three outward-rounded component intervals.

use super::Ivl;

/// An enclosure of the three components of a vector.
pub type Box3 = [Ivl; 3];

/// Enclose a point or vector given by its three exact coordinates.
#[inline]
#[must_use]
pub fn boxed(coordinates: [f64; 3]) -> Box3 {
    coordinates.map(Ivl::from)
}

/// Enclose the componentwise sum.
#[inline]
#[must_use]
pub fn add([x, y, z]: Box3, [u, v, w]: Box3) -> Box3 {
    [x + u, y + v, z + w]
}

/// Enclose the componentwise difference.
#[inline]
#[must_use]
pub fn subtract([x, y, z]: Box3, [u, v, w]: Box3) -> Box3 {
    [x - u, y - v, z - w]
}

/// Enclose the product with a scalar.
#[inline]
#[must_use]
pub fn scale(vector: Box3, scalar: Ivl) -> Box3 {
    vector.map(|component| component * scalar)
}

/// Enclose the dot product of two vectors.
#[inline]
#[must_use]
pub fn dot([x, y, z]: Box3, [u, v, w]: Box3) -> Ivl {
    x * u + y * v + z * w
}

/// Enclose the cross product of two vectors.
#[inline]
#[must_use]
pub fn cross([x, y, z]: Box3, [u, v, w]: Box3) -> Box3 {
    [y * w - z * v, z * u - x * w, x * v - y * u]
}

/// Enclose the squared length. Each component is squared over its own interval.
#[inline]
#[must_use]
pub fn norm_squared(vector: Box3) -> Ivl {
    let [x, y, z] = vector.map(Ivl::square);
    let sum = x + y + z;
    Ivl::new(sum.lo.max(0.0), sum.hi)
}

/// Enclose the length.
#[inline]
#[must_use]
pub fn norm(vector: Box3) -> Ivl {
    norm_squared(vector).sqrt()
}

/// Thickness bound for an unresolved intersection of exact operand boxes whose overlap is
/// within the uncertainty of their boundaries. Each operand's two opposite boundaries can
/// each vary by its tolerance, hence the width budget `2 * (ta + tb)`. This is diagnostic
/// evidence only: overlapping boxes do not prove overlapping material, and a successful
/// construction must never be refused on this bound. Disjoint or touching boxes return none.
#[must_use]
pub fn unresolved_overlap(
    amin: [f64; 3],
    amax: [f64; 3],
    bmin: [f64; 3],
    bmax: [f64; 3],
    ta: f64,
    tb: f64,
) -> Option<f64> {
    if !ta.is_finite() || !tb.is_finite() || ta < 0.0 || tb < 0.0 {
        return None;
    }
    let mut width = f64::INFINITY;
    for ((lo_a, hi_a), (lo_b, hi_b)) in amin.into_iter().zip(amax).zip(bmin.into_iter().zip(bmax)) {
        if ![lo_a, hi_a, lo_b, hi_b].into_iter().all(f64::is_finite) || lo_a > hi_a || lo_b > hi_b {
            return None;
        }
        let overlap = hi_a.min(hi_b) - lo_a.max(lo_b);
        if overlap <= 0.0 {
            return None;
        }
        width = width.min(overlap);
    }
    (width <= 2.0 * (ta + tb)).then_some(width)
}

#[cfg(test)]
mod tests {
    use super::unresolved_overlap;

    #[test]
    fn unresolved_overlap_requires_positive_thin_overlap() {
        let a = [0.0; 3];
        let b = [1.0; 3];
        // With tolerances 1/64 each, opposite boundaries give a 1/16 width budget.
        assert_eq!(
            unresolved_overlap(a, b, [0.96875; 3], [2.0; 3], 0.015625, 0.015625),
            Some(0.03125)
        );
        assert_eq!(
            unresolved_overlap(a, b, [0.5; 3], [2.0; 3], 0.015625, 0.015625),
            None
        );
        assert_eq!(
            unresolved_overlap(a, b, b, [2.0; 3], 0.015625, 0.015625),
            None
        );
        assert_eq!(
            unresolved_overlap(a, b, [1.5; 3], [2.0; 3], 0.015625, 0.015625),
            None
        );
    }
}

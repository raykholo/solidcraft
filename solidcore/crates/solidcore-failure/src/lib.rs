//! Plain failure data shared by kernels and applications. No geometry or ops dependencies.
#![forbid(unsafe_code)]
#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unimplemented,
    clippy::todo,
    clippy::unreachable
)]
/// How the caller reacts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Response {
    /// Report the kernel defect.
    Defect,
    /// Change the input.
    Refusal,
    /// Change the requested size.
    Sized,
    /// Work was stopped by the caller.
    Stopped,
    /// No classification yet.
    Unclassed,
}
macro_rules! registry {
    ($($kind:ident = $code:literal, $name:literal, $response:ident, $allotter:literal, $release:literal, $retired:literal;)*) => {
        /// Stable kinds generated from the registry. Codes are never reused.
        #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
        #[non_exhaustive]
        #[repr(u16)]
        pub enum ErrorKind { $(#[doc = $name] $kind = $code,)* }
        impl ErrorKind {
            /// Every registered kind, including downstream allotments.
            pub const ALL: &'static [Self] = &[$(Self::$kind,)*];
            /// Stable name.
            pub const fn name(self) -> &'static str { match self { $(Self::$kind => $name,)* } }
            /// Total classification: adding a row requires choosing a response.
            pub const fn response(self) -> Response { match self { $(Self::$kind => Response::$response,)* } }
        }
        /// Code, name, allotter, first release marker, retired.
        pub const REGISTRY: &[(u16, &str, &str, &str, bool)] = &[$(($code, $name, $allotter, $release, $retired),)*];
    };
}
include!("kinds.rs");
impl ErrorKind {
    /// The kind's stable number.
    #[must_use]
    pub const fn code(self) -> u16 {
        self as u16
    }

    /// True for a solidcore-side failure, not a failure of the operation on its input: a
    /// port invariant that did not hold, a call into a part not ported yet, a solve that
    /// needs its caller to prepare geometry, or trims unavailable while editing. A caller
    /// that skips an entity where the operation fails on it must not skip on these
    /// (#1452). A cancellation is the caller's own and is not one.
    #[must_use]
    pub const fn is_port_failure(self) -> bool {
        matches!(
            self,
            Self::PortInvariant
                | Self::Unported
                | Self::PreparationRequired
                | Self::FaceTrimsUnavailable
        )
    }

    /// Whether to report a kernel defect.
    pub const fn is_defect(self) -> bool {
        matches!(self.response(), Response::Defect)
    }
    /// Whether changing input is the way out.
    pub const fn is_refusal(self) -> bool {
        matches!(self.response(), Response::Refusal | Response::Sized)
    }
    /// Whether changing size is the way out.
    pub const fn sized(self) -> bool {
        matches!(self.response(), Response::Sized)
    }
    /// The kind of an error that carries only a C++ status (the legacy status,
    /// until it is retired): the status's kind where solidcore has one for it,
    /// `ErrorKind::Failed` otherwise.
    pub const fn of_status(status: i32) -> Self {
        match status {
            1007 => Self::InvalidInput,
            1006 => Self::Missing,
            1020 => Self::OutsideDomain,
            1021 => Self::NotWithinTolerance,
            1022 => Self::NotConverged,
            1042 => Self::OffsetWallsTouch,
            1043 => Self::OffsetEdgeVanishes,
            _ => Self::Failed,
        }
    }
}

impl core::fmt::Display for ErrorKind {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str(self.name())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[non_exhaustive]
pub enum ErrorClass {
    /// `SolidError::is_refusal`: a fact of the geometry, so the way out is a different input.
    Refusal,
    /// `SolidError::is_defect`: the kernel's fault.
    Defect,
    /// `SolidError::is_port_failure`: a solidcore-side failure, not a failure of the operation
    /// on its input.
    PortFailure,
    /// None of the classes: a kind solidcore has not classed (a bare status, a generic failure,
    /// an invalid argument, a cancellation, a spent work budget).
    Unclassed,
}

impl ErrorClass {
    /// The class's stable name (`snake_case`): `refusal`, `defect`, `port_failure` or
    /// `unclassed`.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Refusal => "refusal",
            Self::Defect => "defect",
            Self::PortFailure => "port_failure",
            Self::Unclassed => "unclassed",
        }
    }
}

impl core::fmt::Display for ErrorClass {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str(self.name())
    }
}

/// What a blend fit sizes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum FitKind {
    /// `SM_FIT_CHORD`: a chord width.
    Chord = 2,
    /// `SM_FIT_RADIUS`: a constant ball's radius (a round's radius, an equal chamfer's
    /// solver radius).
    #[default]
    Radius = 0,
    /// `SM_FIT_SCALE`: the factor on two unequal offsets (a chamfer of two distances).
    Scale = 1,
}

/// The quantity constrained by a fit.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum FitMeasure {
    /// A round's radius, or an equal chamfer's offset.
    Radius,
    /// A factor on a chamfer's two offsets.
    Scale,
    /// A chord round's width.
    Chord,
    /// A corner's setback.
    Setback,
    /// An offset's wall (its distance).
    Wall,
    /// A distance (an extension's, a chamfer's).
    Distance,
    /// A weld bead's leg (#15129): from the joint line to the toe, straight.
    Leg,
    /// A weld bead's sagitta (#15129): how far the arc's middle may stand off the chord.
    Sagitta,
}

impl FitMeasure {
    /// The measure's name, as a message words it.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Radius => "radius",
            Self::Scale => "scale",
            Self::Chord => "chord",
            Self::Setback => "setback",
            Self::Wall => "wall",
            Self::Distance => "distance",
            Self::Leg => "leg",
            Self::Sagitta => "sagitta",
        }
    }
}

impl From<FitKind> for FitMeasure {
    fn from(kind: FitKind) -> Self {
        match kind {
            FitKind::Radius => Self::Radius,
            FitKind::Scale => Self::Scale,
            FitKind::Chord => Self::Chord,
        }
    }
}

/// Which way to move a size.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Bound {
    /// Upper bound.
    AtMost,
    /// Lower bound.
    AtLeast,
}
/// A computed positive size bound; no fit is represented by None.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Fit<E = usize> {
    /// A finite, positive size; absence is represented by no fit.
    pub size: f64,
    /// Direction of the bound.
    pub bound: Bound,
    /// Whether the endpoint itself builds.
    pub inclusive: bool,
    /// What it sizes.
    pub measure: FitMeasure,
    /// The edge of the caller's body whose blend it sizes, when it is one's.
    pub edge: Option<E>,
}

impl<E> Fit<E> {
    /// A fit of `size`, measured as `measure`, for the blend of `edge` when there is one.
    #[must_use]
    pub const fn new(size: f64, measure: FitMeasure, edge: Option<E>) -> Self {
        Self {
            size,
            measure,
            edge,
            bound: Bound::AtMost,
            inclusive: true,
        }
    }
}

/// References into the caller body, plain indices by default.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Site<E = usize, F = usize, V = usize, P = [f64; 3]> {
    /// The edge of the caller's body the failure is about.
    pub edge: Option<E>,
    /// The face of the caller's body the failure is about.
    pub face: Option<F>,
    /// The vertex of the caller's body the failure is about.
    pub vertex: Option<V>,
    /// The point where the failure is.
    pub at: Option<P>,
}

impl<E, F, V, P> Site<E, F, V, P> {
    /// A site at `edge`.
    #[must_use]
    pub fn edge(edge: E) -> Self {
        Self {
            edge: Some(edge),
            ..Self::default()
        }
    }

    /// A site at `face`.
    #[must_use]
    pub fn face(face: F) -> Self {
        Self {
            face: Some(face),
            ..Self::default()
        }
    }

    /// A site at `vertex`.
    #[must_use]
    pub fn vertex(vertex: V) -> Self {
        Self {
            vertex: Some(vertex),
            ..Self::default()
        }
    }

    /// A site at the point `at`.
    #[must_use]
    pub fn point(at: P) -> Self {
        Self {
            at: Some(at),
            ..Self::default()
        }
    }

    /// True when the site names nothing.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.edge.is_none() && self.face.is_none() && self.vertex.is_none() && self.at.is_none()
    }

    /// This site with its empty slots filled from `other`: a slot already set is kept.
    #[must_use]
    pub fn or(self, other: Self) -> Self {
        Self {
            edge: self.edge.or(other.edge),
            face: self.face.or(other.face),
            vertex: self.vertex.or(other.vertex),
            at: self.at.or(other.at),
        }
    }
}

impl<E, F, V, P> Default for Site<E, F, V, P> {
    fn default() -> Self {
        Self {
            edge: None,
            face: None,
            vertex: None,
            at: None,
        }
    }
}
/// Display an entity index without depending on topology.
pub trait EntityIndex {
    /// Index in the caller body.
    fn index(self) -> usize;
}
impl EntityIndex for usize {
    fn index(self) -> usize {
        self
    }
}
/// A point's coordinates, without geometry operations.
pub trait Coordinates {
    /// Point as three coordinates.
    fn coordinates(self) -> [f64; 3];
}
impl Coordinates for [f64; 3] {
    fn coordinates(self) -> [f64; 3] {
        self
    }
}
impl<
        E: EntityIndex + Copy,
        F: EntityIndex + Copy,
        V: EntityIndex + Copy,
        P: Coordinates + Copy,
    > core::fmt::Display for Site<E, F, V, P>
{
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        let mut parts = Vec::new();
        if let Some(e) = self.edge {
            parts.push(format!("edge {}", e.index()));
        }
        if let Some(face) = self.face {
            parts.push(format!("face {}", face.index()));
        }
        if let Some(v) = self.vertex {
            parts.push(format!("vertex {}", v.index()));
        }
        if let Some(p) = self.at {
            let [x, y, z] = p.coordinates();
            parts.push(format!("({x}, {y}, {z})"));
        }
        f.write_str(&parts.join(", "))
    }
}

/// A concrete change to the input.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum InputChange<E = usize> {
    /// Continue the blend onto this edge.
    AlsoBlend {
        /// Edge in the caller body.
        edge: E,
    },
    /// Use a planar end face.
    PlanarEndFace,
    /// Split at the crease.
    SplitFaceAtCrease,
    /// Use a planar split-end support.
    PlanarSplitEndSupport,
    /// Use a regular side curve.
    RegularSideEdge,
    /// Correct the supplied argument or body.
    Argument,
}
/// Derived advice, never stored in a failure.
#[derive(Debug, Clone, Copy, PartialEq)]
#[non_exhaustive]
pub enum Remedy<E = usize> {
    /// Request a different size.
    Resize {
        /// Quantity to change.
        measure: FitMeasure,
        /// Direction of the bound.
        bound: Bound,
        /// Computed bound, when proved.
        fit: Option<Fit<E>>,
    },
    /// Change the specified input.
    ChangeInput {
        /// What to change.
        what: InputChange<E>,
    },
    /// The cause names an unsupported construction.
    Unsupported,
    /// Retry with more work budget.
    MoreFuel,
    /// Report a kernel defect with its input.
    Report,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct FailureCode {
    /// The ops call that failed: the session's call name (`"fillet"`, `"boolean"`, ...), as
    /// `crate::session::current_call` gives it while it runs.
    pub call: &'static str,
    /// The kernel's `solidcore::error::ErrorKind::code` of the error the call failed with,
    /// never changing meaning once released; `FailureCode::OPS` (0) for a failure ops itself
    /// decided, with no kernel error behind it (an argument refused before the kernel saw it, a
    /// result the call's own checks refuse, a caught panic).
    pub kind: u16,
    /// The kernel routine that failed (`solidcore::SolidError::operation`, a module path such
    /// as `"blend::fillet_executive::…"`); for a failure ops decided (`FailureCode::OPS`),
    /// the name of its `Error` variant (`Error::name`).
    pub operation: &'static str,
    /// The kernel's class of the error the call failed with (`SolidError::class`: a refusal,
    /// a defect or a port failure), as solidcore gives it, so a caller never keeps its own
    /// table of the kinds. `ErrorClass::Unclassed` for a kind solidcore does not class and
    /// for a failure ops decided itself (`FailureCode::OPS`).
    pub class: ErrorClass,
}

/// Boundary adapter used only to construct a plain failure code.
pub trait FailureSource {
    /// Stable numeric kind.
    fn failure_kind(&self) -> u16;
    /// Failing operation.
    fn failure_operation(&self) -> &'static str;
    /// Legacy classification.
    fn failure_class(&self) -> ErrorClass;
}
impl FailureCode {
    /// A failure decided by ops.
    pub const OPS: u16 = 0;
    /// Construct through the kernel boundary adapter.
    pub fn of_kernel(call: &'static str, e: &impl FailureSource) -> Self {
        Self {
            call,
            kind: e.failure_kind(),
            operation: e.failure_operation(),
            class: e.failure_class(),
        }
    }
    /// Construct through the ops boundary adapter.
    pub fn of_ops(call: &'static str, e: &impl FailureSource) -> Self {
        Self::of_kernel(call, e)
    }
}
impl core::fmt::Display for FailureCode {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "{} · {} · {}", self.call, self.kind, self.operation)
    }
}
impl ErrorKind {
    /// Advice from this kind, a computed bound and a mapped continuation edge.
    pub fn remedy<E: Copy>(
        self,
        fit: Option<Fit<E>>,
        continuation: Option<E>,
    ) -> Option<Remedy<E>> {
        match self {
            Self::InvalidInput => None,
            Self::NotFound => None,
            Self::Degenerate => None,
            Self::NotConverged => None,
            Self::Unsupported => None,
            Self::Failed => None,
            Self::Missing => None,
            Self::OutsideDomain => None,
            Self::NotWithinTolerance => None,
            Self::PortInvariant => Some(Remedy::Report),
            Self::Unported => None,
            Self::Cancelled => None,
            Self::PreparationRequired => None,
            Self::FaceTrimsUnavailable => None,
            Self::OutOfFuel => Some(Remedy::MoreFuel),
            Self::FilletTooLarge => Some(Remedy::Resize {
                measure: fit.map_or(FitMeasure::Radius, |f| f.measure),
                bound: fit.map_or(Bound::AtMost, |f| f.bound),
                fit,
            }),
            Self::BallDoesNotFit => Some(Remedy::Resize {
                measure: fit.map_or(FitMeasure::Radius, |f| f.measure),
                bound: fit.map_or(Bound::AtMost, |f| f.bound),
                fit,
            }),
            Self::RailLeavesFace => Some(Remedy::Unsupported),
            Self::FaceConsumed => Some(Remedy::Resize {
                measure: fit.map_or(FitMeasure::Radius, |f| f.measure),
                bound: fit.map_or(Bound::AtMost, |f| f.bound),
                fit,
            }),
            Self::BandsOverlap => Some(Remedy::Resize {
                measure: fit.map_or(FitMeasure::Radius, |f| f.measure),
                bound: fit.map_or(Bound::AtMost, |f| f.bound),
                fit,
            }),
            Self::BallsFold => Some(Remedy::Resize {
                measure: fit.map_or(FitMeasure::Radius, |f| f.measure),
                bound: fit.map_or(Bound::AtMost, |f| f.bound),
                fit,
            }),
            Self::ChamferOffsetFolds => Some(Remedy::Resize {
                measure: fit.map_or(FitMeasure::Radius, |f| f.measure),
                bound: fit.map_or(Bound::AtMost, |f| f.bound),
                fit,
            }),
            Self::CutsThePart => Some(Remedy::Resize {
                measure: fit.map_or(FitMeasure::Radius, |f| f.measure),
                bound: fit.map_or(Bound::AtMost, |f| f.bound),
                fit,
            }),
            Self::BreaksThrough => Some(Remedy::Resize {
                measure: fit.map_or(FitMeasure::Radius, |f| f.measure),
                bound: fit.map_or(Bound::AtMost, |f| f.bound),
                fit,
            }),
            Self::BallOffsetCollapses => Some(Remedy::Resize {
                measure: fit.map_or(FitMeasure::Radius, |f| f.measure),
                bound: fit.map_or(Bound::AtMost, |f| f.bound),
                fit,
            }),
            Self::CornersTakeWholeEdge => Some(Remedy::Resize {
                measure: fit.map_or(FitMeasure::Radius, |f| f.measure),
                bound: fit.map_or(Bound::AtMost, |f| f.bound),
                fit,
            }),
            Self::RunsIntoMaterial => Some(Remedy::Resize {
                measure: fit.map_or(FitMeasure::Radius, |f| f.measure),
                bound: fit.map_or(Bound::AtMost, |f| f.bound),
                fit,
            }),
            Self::CliffOverflowRefused => Some(Remedy::Resize {
                measure: fit.map_or(FitMeasure::Radius, |f| f.measure),
                bound: fit.map_or(Bound::AtMost, |f| f.bound),
                fit,
            }),
            Self::CliffEndFaceNotPlanar => Some(Remedy::Resize {
                measure: fit.map_or(FitMeasure::Radius, |f| f.measure),
                bound: fit.map_or(Bound::AtMost, |f| f.bound),
                fit,
            }),
            Self::CliffOverflowShape => Some(Remedy::Resize {
                measure: fit.map_or(FitMeasure::Radius, |f| f.measure),
                bound: fit.map_or(Bound::AtMost, |f| f.bound),
                fit,
            }),
            Self::CliffSubtractionLeavesNoSolid => Some(Remedy::Report),
            Self::CreaseAcrossTangentEdge => Some(Remedy::Resize {
                measure: fit.map_or(FitMeasure::Radius, |f| f.measure),
                bound: fit.map_or(Bound::AtMost, |f| f.bound),
                fit,
            }),
            Self::RailBelowResolution => Some(Remedy::Resize {
                measure: fit.map_or(FitMeasure::Radius, |f| f.measure),
                bound: fit.map_or(Bound::AtMost, |f| f.bound),
                fit,
            }),
            Self::RailPastAxis => Some(Remedy::Resize {
                measure: fit.map_or(FitMeasure::Radius, |f| f.measure),
                bound: fit.map_or(Bound::AtMost, |f| f.bound),
                fit,
            }),
            Self::JoinOffsetsDiffer => Some(Remedy::Resize {
                measure: fit.map_or(FitMeasure::Radius, |f| f.measure),
                bound: fit.map_or(Bound::AtMost, |f| f.bound),
                fit,
            }),
            Self::StripBelowResolution => Some(Remedy::Resize {
                measure: fit.map_or(FitMeasure::Radius, |f| f.measure),
                bound: fit.map_or(Bound::AtMost, |f| f.bound),
                fit,
            }),
            Self::EndPastSideEdge => Some(Remedy::Resize {
                measure: fit.map_or(FitMeasure::Radius, |f| f.measure),
                bound: fit.map_or(Bound::AtMost, |f| f.bound),
                fit,
            }),
            Self::EndOverflowsSideEdge => Some(Remedy::Resize {
                measure: fit.map_or(FitMeasure::Radius, |f| f.measure),
                bound: fit.map_or(Bound::AtMost, |f| f.bound),
                fit,
            }),
            Self::EndRollsIntoSmoothEnd => Some(Remedy::Resize {
                measure: fit.map_or(FitMeasure::Radius, |f| f.measure),
                bound: fit.map_or(Bound::AtMost, |f| f.bound),
                fit,
            }),
            Self::EndAtSeamVertex => Some(Remedy::Resize {
                measure: fit.map_or(FitMeasure::Radius, |f| f.measure),
                bound: fit.map_or(Bound::AtMost, |f| f.bound),
                fit,
            }),
            Self::StationDidNotConverge => Some(Remedy::Report),
            Self::TrimLeaks => Some(Remedy::Report),
            Self::StageFailed => Some(Remedy::Report),
            Self::TangentContinuationEnd => Some(continuation.map_or(
                Remedy::Unsupported,
                |edge| Remedy::ChangeInput {
                    what: InputChange::AlsoBlend { edge },
                },
            )),
            Self::OverflowKeepsNothing => Some(Remedy::Resize {
                measure: fit.map_or(FitMeasure::Radius, |f| f.measure),
                bound: fit.map_or(Bound::AtMost, |f| f.bound),
                fit,
            }),
            Self::RemovalNotExact => Some(Remedy::Unsupported),
            Self::NotARemovableFillet => Some(Remedy::Unsupported),
            Self::SideEdgeDegenerate => Some(Remedy::ChangeInput {
                what: InputChange::RegularSideEdge,
            }),
            Self::SplitEndNotPlanar => Some(Remedy::ChangeInput {
                what: InputChange::PlanarSplitEndSupport,
            }),
            Self::SetbackTooShort => Some(Remedy::Resize {
                measure: fit.map_or(FitMeasure::Setback, |f| f.measure),
                bound: fit.map_or(Bound::AtLeast, |f| f.bound),
                fit,
            }),
            Self::JoinLeavesDefinition => None,
            Self::KeptBossLeans => None,
            Self::RailJumps => None,
            Self::FoldSearchNoAnswer => None,
            Self::OffsetFolds => Some(Remedy::Resize {
                measure: fit.map_or(FitMeasure::Wall, |f| f.measure),
                bound: fit.map_or(Bound::AtMost, |f| f.bound),
                fit,
            }),
            Self::OffsetWallsTouch => Some(Remedy::Unsupported),
            Self::OffsetLoopsCross => Some(Remedy::Unsupported),
            Self::OffsetEdgeVanishes => Some(Remedy::Unsupported),
            Self::OffsetCollapses => Some(Remedy::Resize {
                measure: fit.map_or(FitMeasure::Wall, |f| f.measure),
                bound: fit.map_or(Bound::AtMost, |f| f.bound),
                fit,
            }),
        }
    }
}

impl<E, F, V, P> Site<E, F, V, P> {
    /// Convert caller-body references at the kernel boundary without computing geometry.
    pub fn map<E2, F2, V2, P2>(
        self,
        edge: impl FnOnce(E) -> E2,
        face: impl FnOnce(F) -> F2,
        vertex: impl FnOnce(V) -> V2,
        point: impl FnOnce(P) -> P2,
    ) -> Site<E2, F2, V2, P2> {
        Site {
            edge: self.edge.map(edge),
            face: self.face.map(face),
            vertex: self.vertex.map(vertex),
            at: self.at.map(point),
        }
    }
}
impl<E> Fit<E> {
    /// Convert the caller-body edge reference at the kernel boundary.
    pub fn map<E2>(self, edge: impl FnOnce(E) -> E2) -> Fit<E2> {
        Fit {
            size: self.size,
            measure: self.measure,
            bound: self.bound,
            inclusive: self.inclusive,
            edge: self.edge.map(edge),
        }
    }
}

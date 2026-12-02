// SPDX-License-Identifier: Apache-2.0
// Never reuse a code, including retired rows. Blocks: general 0..99, blend 100..199,
// offset 200..299. From block 100, upstream owns x00..x89, downstream x90..x99.
// First release: legacy = shipped before RFC 0024; rfc0024 = first registered here.
registry! {
    InvalidInput = 1, "invalid_input", Unclassed, "upstream", "legacy", false;
    NotFound = 2, "not_found", Unclassed, "upstream", "legacy", false;
    Degenerate = 3, "degenerate", Unclassed, "upstream", "legacy", false;
    NotConverged = 4, "not_converged", Unclassed, "upstream", "legacy", false;
    Unsupported = 5, "unsupported", Unclassed, "upstream", "legacy", false;
    Failed = 6, "failed", Unclassed, "upstream", "legacy", false;
    Missing = 7, "missing", Unclassed, "upstream", "legacy", false;
    OutsideDomain = 8, "outside_domain", Unclassed, "upstream", "legacy", false;
    NotWithinTolerance = 9, "not_within_tolerance", Unclassed, "upstream", "legacy", false;
    PortInvariant = 90, "port_invariant", Defect, "upstream", "legacy", false;
    Unported = 91, "unported", Unclassed, "upstream", "legacy", false;
    Cancelled = 92, "cancelled", Stopped, "upstream", "legacy", false;
    PreparationRequired = 93, "preparation_required", Unclassed, "upstream", "legacy", false;
    FaceTrimsUnavailable = 94, "face_trims_unavailable", Unclassed, "upstream", "legacy", false;
    OutOfFuel = 95, "out_of_fuel", Stopped, "upstream", "legacy", false;
    FilletTooLarge = 100, "fillet_too_large", Sized, "upstream", "legacy", false;
    BallDoesNotFit = 101, "ball_does_not_fit", Sized, "upstream", "legacy", false;
    RailLeavesFace = 102, "rail_leaves_face", Refusal, "upstream", "legacy", false;
    FaceConsumed = 103, "face_consumed", Sized, "upstream", "legacy", false;
    BandsOverlap = 104, "bands_overlap", Sized, "upstream", "legacy", false;
    BallsFold = 105, "balls_fold", Sized, "upstream", "legacy", false;
    ChamferOffsetFolds = 106, "chamfer_offset_folds", Sized, "upstream", "legacy", false;
    CutsThePart = 107, "cuts_the_part", Sized, "upstream", "legacy", false;
    BreaksThrough = 108, "breaks_through", Sized, "upstream", "legacy", false;
    BallOffsetCollapses = 109, "ball_offset_collapses", Sized, "upstream", "legacy", false;
    CornersTakeWholeEdge = 110, "corners_take_whole_edge", Sized, "upstream", "legacy", false;
    RunsIntoMaterial = 111, "runs_into_material", Sized, "upstream", "legacy", false;
    CliffOverflowRefused = 112, "cliff_overflow_refused", Sized, "upstream", "legacy", false;
    CliffEndFaceNotPlanar = 113, "cliff_end_face_not_planar", Sized, "upstream", "legacy", false;
    CliffOverflowShape = 114, "cliff_overflow_shape", Sized, "upstream", "legacy", false;
    CliffSubtractionLeavesNoSolid = 115, "cliff_subtraction_leaves_no_solid", Defect, "upstream", "legacy", false;
    CreaseAcrossTangentEdge = 116, "crease_across_tangent_edge", Sized, "upstream", "legacy", false;
    RailBelowResolution = 117, "rail_below_resolution", Sized, "upstream", "legacy", false;
    RailPastAxis = 118, "rail_past_axis", Sized, "upstream", "legacy", false;
    JoinOffsetsDiffer = 119, "join_offsets_differ", Sized, "upstream", "legacy", false;
    StripBelowResolution = 120, "strip_below_resolution", Sized, "upstream", "legacy", false;
    EndPastSideEdge = 121, "end_past_side_edge", Sized, "upstream", "legacy", false;
    EndOverflowsSideEdge = 122, "end_overflows_side_edge", Sized, "upstream", "legacy", false;
    EndRollsIntoSmoothEnd = 123, "end_rolls_into_smooth_end", Sized, "upstream", "legacy", false;
    EndAtSeamVertex = 124, "end_at_seam_vertex", Sized, "upstream", "legacy", false;
    StationDidNotConverge = 125, "station_did_not_converge", Defect, "upstream", "legacy", false;
    TrimLeaks = 126, "trim_leaks", Defect, "upstream", "legacy", false;
    StageFailed = 127, "stage_failed", Defect, "upstream", "legacy", false;
    TangentContinuationEnd = 128, "tangent_continuation_end", Refusal, "upstream", "legacy", false;
    OverflowKeepsNothing = 129, "overflow_keeps_nothing", Sized, "upstream", "legacy", false;
    RemovalNotExact = 130, "removal_not_exact", Refusal, "upstream", "legacy", false;
    NotARemovableFillet = 131, "not_a_removable_fillet", Refusal, "upstream", "legacy", false;
    SideEdgeDegenerate = 132, "side_edge_degenerate", Refusal, "upstream", "legacy", false;
    SplitEndNotPlanar = 133, "split_end_not_planar", Refusal, "upstream", "legacy", false;
    SetbackTooShort = 134, "setback_too_short", Sized, "upstream", "rfc0024", false;
    JoinLeavesDefinition = 196, "join_leaves_definition", Unclassed, "downstream", "rfc0024", false;
    KeptBossLeans = 197, "kept_boss_leans", Unclassed, "downstream", "rfc0024", false;
    RailJumps = 198, "rail_jumps", Unclassed, "downstream", "rfc0024", false;
    FoldSearchNoAnswer = 199, "fold_search_no_answer", Unclassed, "downstream", "rfc0024", false;
    OffsetFolds = 200, "offset_folds", Sized, "upstream", "legacy", false;
    OffsetWallsTouch = 201, "offset_walls_touch", Refusal, "upstream", "legacy", false;
    OffsetLoopsCross = 202, "offset_loops_cross", Refusal, "upstream", "legacy", false;
    OffsetEdgeVanishes = 203, "offset_edge_vanishes", Refusal, "upstream", "legacy", false;
    OffsetCollapses = 204, "offset_collapses", Sized, "upstream", "legacy", false;
}

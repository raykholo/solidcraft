//! A solid loft's end above `g0` can say how strongly, at what angle and by which length it
//! leaves its section: a `loft` feature's `tangency`, one entry for each end, the first section's
//! first, each `null` or `weight` (above 0, left out at 1), `angle` (degrees from the normal of the
//! section's plane, outward positive, left out at 0) and `length` (`common`: every point by the
//! distance between the centres of the section and of the next; left out where each point goes by
//! its own way to the next section). It is saved only when an end differs from what its
//! `continuity` alone makes. Older designs need no transformation: without the field an end leaves
//! at weight 1, square to its section (or along the walls of the face it is), each point by its own
//! way, as it always did, so their result is unchanged. A surface loft (`surface_loft`) takes the
//! same field between closed sections in planar sketches, with no `weight`: its `crown` is that.
//! The last release warns about the newer
//! format, opens what it can read, builds the loft with its `continuity` alone, and keeps the
//! field it cannot read when saving.

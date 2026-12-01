//! A round hole as the hole process reads it ([`RoundHole`]): where it is entered, which way it
//! goes in and how big it is. Plain data: the reading is the kernel's, through solidcore-ops'
//! `round_hole`.

use serde::{Deserialize, Serialize};

/// A round hole read off its wall.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct RoundHole {
    /// The centre of the entry rim.
    pub entry: [f64; 3],
    /// The unit direction from the entry into the hole.
    pub inward: [f64; 3],
    /// The hole's radius, in mm.
    pub radius: f64,
    /// The hole's length along its axis, in mm.
    pub length: f64,
}

//! A Split Face by a sketch saves `curves`: the ids of the sketch curves that split, when some
//! were chosen. An older design has none: every curve of the sketch that is not construction
//! geometry splits, as before. The last release refuses a design with this change (the newer
//! format number).

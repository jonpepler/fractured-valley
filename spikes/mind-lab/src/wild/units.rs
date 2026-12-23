//! **Units of distance** (the units audit of 22 Dec 2026, its recommendation D, steps 1 and 2).
//! The stand-in world has two distance units, and constants of one were read as the other:
//!
//! - [`Metres`]: the world's truth. Positions in `world` are metres; every world-side range is
//!   `Metres`.
//! - [`FeltSecs`]: a mind's own map. A mind places things by the seconds of walking it felt them to
//!   be at its own pace (`bridge`: `Known::x/y`, `Mental::me`), so every mind-side range is
//!   `FeltSecs`. A mind's cell (`bridge::CELL`) is 240 felt seconds.
//!
//! The only conversions between the two are `feed::felt` (world → mind: what the senses deliver)
//! and `feed::metres` (mind → world: how far the body walks for an act's felt seconds), both at the
//! body's own pace. The types are zero-cost (`#[repr(transparent)]`) and hash as their inner integer,
//! so typing a constant moves no pin. They add and subtract with their own kind only, and scale only
//! by a named ratio (`mul_div`), never by a bare `*`: a metres number can't be put in a felt-seconds
//! slot, and a range can't be multiplied by 1000 unseen (the 15 km contact range of rounds 1–6).

use super::fixed::dist;
use std::ops::{Add, Sub};

/// A distance in metres, the unit of the world's positions.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Metres(pub i64);

/// A distance in a mind's own map: seconds of walking, felt at the walker's own pace.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct FeltSecs(pub i64);

macro_rules! unit {
    ($t:ident) => {
        impl $t {
            /// The number inside (for arithmetic with positions of the same unit).
            #[inline] pub const fn get(self) -> i64 { self.0 }
            /// This distance × `num` / `den` (integer, truncated as `i64` division is).
            #[inline] pub const fn mul_div(self, num: i64, den: i64) -> $t { $t(self.0 * num / den) }
        }
        impl Add for $t { type Output = $t; #[inline] fn add(self, o: $t) -> $t { $t(self.0 + o.0) } }
        impl Sub for $t { type Output = $t; #[inline] fn sub(self, o: $t) -> $t { $t(self.0 - o.0) } }
    };
}
unit!(Metres);
unit!(FeltSecs);

impl Metres {
    /// For reports: kilometres.
    pub fn km_f64(self) -> f64 { self.0 as f64 / 1000.0 }
}

/// The world distance of an offset (metres), as `fixed::dist`.
#[inline] pub fn dist_m(dx: i64, dy: i64) -> Metres { Metres(dist(dx, dy)) }
/// The distance in a mind's map of an offset in it (felt seconds), as `fixed::dist`.
#[inline] pub fn dist_s(dx: i64, dy: i64) -> FeltSecs { FeltSecs(dist(dx, dy)) }

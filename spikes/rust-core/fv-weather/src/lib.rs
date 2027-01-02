//! The valley's weather, one for everyone: plants, rot and wildlife read the
//! same day from here, so a wet day for the grass is a wet day for the fox.
//!
//! - [`Climate`] and [`Day`]: the interface. The planet (WO18) will be behind
//!   it one day.
//! - [`Lyneham`]: until then, 21 real years at one station in lowland
//!   southern England.
//! - [`blocks`]: a day in eight 3-hour blocks, for lying snow and whatever else
//!   steps faster than a day.
//! - [`moon()`]: where the moon stood on those nights, and how bright.
//! - [`light`]: the monthly sunshine the station didn't record.
//!
//! No dependencies, and integers only. What is measured, filled in or
//! estimated is listed in `README.md`.

pub mod blocks;
pub mod light;
pub mod lyneham;
pub mod moon;
pub mod planet;

pub use blocks::Block;
pub use lyneham::Lyneham;
pub use moon::{moon, Moon, SHARED_DAY_0};
pub use planet::{fixed, sun_dir, Climate, Day};

/// Days in a year: there is no 29 February.
pub const DAYS_PER_YEAR: u32 = 365;

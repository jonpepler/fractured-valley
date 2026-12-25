//! The station's hours: 10 m wind and total cloud for every hour of
//! fv-weather's 21 years at Lyneham. A crate of its own, so that nothing is
//! built, and no build changes, unless a crate depends on it (see
//! `Cargo.toml`). Now from ERA5, the reanalysis, at the grid cell nearest Lyneham;
//! each hour names its source, so measured hours (Met Office MIDAS) can take
//! their place later without changing this code.
//!
//! **Calendar:** the same as [`Lyneham::on`]: day 0 is 1 January 1962, 365
//! days a year, the 29 Februaries left out. Hours are UTC, 0 to 23.
//!
//! **The station's rain day runs 09 to 09 UTC.** Day `d`'s rain fell between
//! `Lyneham::hour(d, 9)` and `Lyneham::hour(d + 1, 8)` ([`rain_day_hours`]). That is where its
//! rain agrees best with the reanalysis's own precipitation.
//!
//! The files are written by `data/pack_hourly.py`, in the units read here.
//!
//! ```
//! use fv_weather::Lyneham;
//! use fv_weather_hourly::Hours;
//! let h = Lyneham::hour(0, 12); // noon UTC, 1 January 1962
//! assert_eq!(h.height_m, 10);
//! ```
//!
//! Integers only, and no dependency but fv-weather.

use fv_weather::{lyneham::DAYS, Lyneham};

/// Hours in the record.
pub const HOURS: usize = DAYS * 24;
/// The anemometer height the wind is given for, m.
pub const WIND_HEIGHT_M: u8 = 10;
/// The hour the station's rain day starts, UTC.
pub const RAIN_DAY_STARTS: u8 = 9;

/// Which source an hour comes from (the low four bits of [`Hour::flag`]).
pub const SOURCE_NONE: u8 = 0;
/// ERA5 reanalysis (Copernicus Climate Change Service).
pub const SOURCE_ERA5: u8 = 1;
/// Met Office MIDAS, measured at the station (not yet in the data).
pub const SOURCE_MIDAS: u8 = 2;
/// Reserved for an hour "corrected to the station" (cloud raised where the
/// station measured rain). Never set now: the rule waits for the daily record
/// from the Met Office, which is in now, and for someone to try it again.
pub const CORRECTED: u8 = 0x10;
/// No reading for this hour: wind, direction and okta are all zero.
pub const MISSING: u8 = 0x20;

/// One hour at the station.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Hour {
    /// Mean wind speed, 0.1 m/s, at [`WIND_HEIGHT_M`].
    pub wind_dms: i32,
    /// Where the wind blows from, degrees clockwise from north in 10° steps
    /// (0 to 350); -1 when calm.
    pub from_deg: i32,
    /// Total cloud, eighths of the sky (0 to 8).
    pub okta: u8,
    /// [`WIND_HEIGHT_M`].
    pub height_m: u8,
    /// The source (`SOURCE_*`), plus [`CORRECTED`] or [`MISSING`].
    pub flag: u8,
}

impl Hour {
    /// The source of the hour, one of the `SOURCE_*` values.
    pub fn source(&self) -> u8 { self.flag & 0x0f }
}

static WORDS: &[u8] = include_bytes!("../data/hourly.bin");
static SOURCES: &[u8] = include_bytes!("../data/hourly-sources.bin");
const _: () = assert!(WORDS.len() == HOURS * 2 && SOURCES.len() % 5 == 0);

/// The raw u16 of hour `i` as packed: speed × 324 + direction × 9 + okta,
/// or 0xFFFF for none.
pub fn packed(i: usize) -> u16 { u16::from_le_bytes([WORDS[2 * i], WORDS[2 * i + 1]]) }

fn source_of(i: u32) -> u8 {
    // Runs: u32 first hour, u8 source; the last run that starts at or before `i`.
    let (mut lo, mut hi) = (0, SOURCES.len() / 5);
    while hi - lo > 1 {
        let mid = (lo + hi) / 2;
        let at = u32::from_le_bytes(SOURCES[mid * 5..mid * 5 + 4].try_into().unwrap());
        if at <= i { lo = mid } else { hi = mid }
    }
    SOURCES[lo * 5 + 4]
}

/// The station's hours, read as `Lyneham::hour(day, hour)` with this in scope.
pub trait Hours {
    /// Hour `hour` (0 to 23, UTC) of day `day` of a run (0 = 1 January 1962).
    /// After 21 years it starts again, as `Lyneham::on` does.
    fn hour(day: u32, hour: u8) -> Hour;
    /// Hour number `i` of the record (day × 24 + hour), wrapping after 21 years.
    fn hour_at(i: u32) -> Hour;
}

impl Hours for Lyneham {
    fn hour(day: u32, hour: u8) -> Hour {
        assert!(hour < 24, "hour {hour}");
        Lyneham::hour_at((day as usize % DAYS * 24 + hour as usize) as u32)
    }

    fn hour_at(i: u32) -> Hour {
        let i = (i as usize % HOURS) as u32;
        let w = packed(i as usize);
        if w == 0xFFFF { return Hour { height_m: WIND_HEIGHT_M, flag: MISSING | source_of(i), ..Hour::default() } }
        let (wind, dir, okta) = ((w / 324) as i32, (w / 9 % 36) as i32, (w % 9) as u8);
        Hour { wind_dms: wind, from_deg: if wind == 0 { -1 } else { dir * 10 }, okta, height_m: WIND_HEIGHT_M, flag: source_of(i) }
    }
}

/// The 24 hours, as (day, hour), over which station day `day`'s rain fell:
/// 09 UTC that day to 08 UTC the next.
pub fn rain_day_hours(day: u32) -> [(u32, u8); 24] {
    core::array::from_fn(|k| {
        let h = RAIN_DAY_STARTS as u32 + k as u32;
        ((day + h / 24) % DAYS as u32, (h % 24) as u8)
    })
}

//! Lead note f557 (`fvweather`): the lab's sky is the game's, fv-weather's 21 years at Lyneham
//! (1962-82), read hour by hour, so minds grow up under the sky they will meet. Rain is the
//! station's measured day shared over its hours by ERA5 (`data/rain_hours.bin`, packed by
//! `examples/pack_rain.rs`); cloud and wind are ERA5's hours (fv-weather-hourly); the day's low
//! and high are the station's. Integers only.
use fv_weather::{lyneham::DAYS, Lyneham};
use fv_weather_hourly::Hours;

static RAIN: &[u8] = include_bytes!("../../data/rain_hours.bin");
const _: () = assert!(RAIN.len() == DAYS * 24 * 2);

/// Lyneham's day of year (0 = 1 January) of the spring equinox, 20 March: the lab's day 0.
pub const EQUINOX_DOY: u32 = 78;
/// Lyneham's height (m): the lab's temperatures are lapsed from it.
pub const STATION_M: i32 = 145;

/// fv-weather's day for lab day `day` of seed `seed`: seed n starts at Lyneham's year n mod 21,
/// on its spring equinox.
pub fn station_day(seed: u64, day: u64) -> u32 { (((seed % 21) * 365 + EQUINOX_DOY as u64 + day) % DAYS as u64) as u32 }

/// One hour of sky.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SkyHour {
    /// Rain that hour, hundredths of a mm.
    pub mm100: i32,
    /// Cloud, per mille of the sky (okta × 125).
    pub cloud: i32,
    /// Wind (dm/s at 10 m), and where from (4 096ths of a turn clockwise from north; −1 calm).
    pub wind: i32, pub from: i32,
}

/// Hour `hour` (0-23, UTC) of fv-weather day `d`.
pub fn hour(d: u32, hour: u8) -> SkyHour {
    let i = (d as usize % DAYS) * 24 + hour as usize;
    let mm100 = u16::from_le_bytes([RAIN[2 * i], RAIN[2 * i + 1]]) as i32;
    let h = Lyneham::hour(d % DAYS as u32, hour);
    SkyHour { mm100, cloud: h.okta as i32 * 125, wind: h.wind_dms, from: if h.from_deg < 0 { -1 } else { h.from_deg * 4096 / 360 } }
}

/// The day's low and high (tenths of a °C) at the station.
pub fn low_high_dc(d: u32) -> (i32, i32) { let w = Lyneham::on(d % DAYS as u32); ((w.min_mc / 100) as i32, (w.max_mc / 100) as i32) }

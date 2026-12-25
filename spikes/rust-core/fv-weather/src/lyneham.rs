//! RAF Lyneham, Wiltshire (51.50° N, 1.99° W, 145 m), 1962-1982: daily
//! precipitation, lowest and highest temperature, lying snow and sunshine, from the
//! Met Office's own record (MIDAS Open, station 00886; `data/midas.py`); and the day's
//! dew point, for its humidity, from the ERA5 reanalysis at the grid cell
//! nearest the station (Copernicus Climate Change Service, `data/dew.bin`).
//!
//! **A day's hours** (UTC, as the station read them; `data/midas.py`):
//!
//! | | from | to |
//! |---|---|---|
//! | lowest temperature | 09 the day before | 09 on the day: the night's |
//! | highest temperature | 09 on the day | 09 the next |
//! | rain and snow falling | 09 on the day | 09 the next |
//! | snow lying, and its crust | as at 09 on the day | |
//! | sunshine, and the light worked out from it | 00 | 24 on the day |
//! | dew point | 00 | 24 on the day |
//!
//! So rain is told from snow by the mean of the night before the fall and the day
//! it began.
//!
//! **Calendar:** day 0 is 1 January 1962 and every year has 365 days. The
//! station's five 29 Februaries are left out, rain and all: later days keep
//! their dates. After 7,665 days it starts again.

use crate::{light, Climate, Day, DAYS_PER_YEAR};
use std::sync::OnceLock;

/// The first year of the record.
pub const FIRST_YEAR: u32 = 1962;
/// Days in the record.
pub const DAYS: usize = 21 * DAYS_PER_YEAR as usize;

/// Which readings of a day were missing and filled in ([`Lyneham::filled`]).
pub const FILLED_MIN: u8 = 1;
pub const FILLED_MAX: u8 = 2;
pub const FILLED_SNOW: u8 = 4;
pub const FILLED_SUN: u8 = 8;

/// Precipitation counts as snow when the day's mean is below this, m°C [U].
/// The station gives one total.
pub const SNOW_BELOW_MC: i64 = 1_000;

/// The packed record (`data/pack.py`).
static RAW: &[u8] = include_bytes!("../data/lyneham.bin");
const ROW: usize = 7;
const _: () = assert!(RAW.len() == DAYS * ROW);

/// The station as a [`Climate`]: the same weather wherever it's asked for,
/// year 0 being 1962.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Lyneham;

/// A day as kept, gaps filled: 16 bytes.
#[derive(Clone, Copy)]
struct Row { rain_um: i32, min_mc: i32, max_mc: i32, snow_cm: u8, crust: bool, filled: u8 }

fn rows() -> &'static [Row] {
    static ROWS: OnceLock<Vec<Row>> = OnceLock::new();
    ROWS.get_or_init(|| {
        const NONE: i32 = i16::MIN as i32 * 100;
        let mut v: Vec<Row> = RAW.chunks_exact(ROW).map(|b| {
            let t = |i: usize| i16::from_le_bytes([b[i], b[i + 1]]) as i32 * 100;
            Row { rain_um: u16::from_le_bytes([b[0], b[1]]) as i32 * 100, min_mc: t(2), max_mc: t(4), snow_cm: b[6] & 127, crust: b[6] >> 7 == 1, filled: 0 }
        }).collect();
        let low = fill(&v.iter().map(|r| (r.min_mc != NONE).then_some(r.min_mc)).collect::<Vec<_>>());
        let high = fill(&v.iter().map(|r| (r.max_mc != NONE).then_some(r.max_mc)).collect::<Vec<_>>());
        let mut lay = 0;
        for (i, r) in v.iter_mut().enumerate() {
            if r.min_mc == NONE { r.filled |= FILLED_MIN; r.min_mc = low[i]; }
            if r.max_mc == NONE { r.filled |= FILLED_MAX; r.max_mc = high[i]; }
            // A filled reading never crosses the one that was read.
            if r.min_mc > r.max_mc { if r.filled & FILLED_MIN != 0 { r.min_mc = r.max_mc } else { r.max_mc = r.min_mc } }
            if r.snow_cm == 127 { r.filled |= FILLED_SNOW; r.snow_cm = lay; }
            lay = r.snow_cm;
        }
        v
    })
}

/// Gaps filled by a straight line between the readings either side (the
/// nearest reading before the first and after the last).
fn fill(v: &[Option<i32>]) -> Vec<i32> {
    let mut out = vec![0; v.len()];
    let mut last: Option<usize> = None;
    for i in 0..v.len() {
        let Some(b) = v[i] else { continue };
        let from = last.map_or(0, |a| a + 1);
        for k in from..i {
            out[k] = match last { None => b, Some(a) => { let va = v[a].unwrap(); va + (b - va) * (k - a) as i32 / (i - a) as i32 } };
        }
        out[i] = b;
        last = Some(i);
    }
    if let Some(a) = last { for k in a + 1..v.len() { out[k] = v[a].unwrap() } }
    out
}

impl Lyneham {
    /// The weather of day `day` of a run (0 = 1 January 1962).
    pub fn on(day: u32) -> Day {
        let r = rows()[day as usize % DAYS];
        let (min_mc, max_mc) = (r.min_mc as i64, r.max_mc as i64);
        let air_mc = (min_mc + max_mc).div_euclid(2);
        let global_j = light::from_sunshine(day % DAYS_PER_YEAR, Lyneham::sunshine_dh(day));
        let (rain_um, snow_um) = if air_mc < SNOW_BELOW_MC { (0, r.rain_um as i64) } else { (r.rain_um as i64, 0) };
        Day {
            air_mc, min_mc, max_mc,
            global_j, diffuse_permille: light::diffuse_permille(day % DAYS_PER_YEAR, global_j),
            rain_um, snow_um,
            rel_humidity_permille: humidity_permille(Lyneham::dew_point_mc(day).min(air_mc), air_mc),
            snow_lying_cm: r.snow_cm as i64, crust: r.crust,
        }
    }

    /// Which of the day's readings were missing and filled in: a sum of
    /// [`FILLED_MIN`], [`FILLED_MAX`], [`FILLED_SNOW`] and [`FILLED_SUN`].
    pub fn filled(day: u32) -> u8 {
        let i = day as usize % DAYS;
        rows()[i].filled | if SUN[i] == NO_SUN { FILLED_SUN } else { 0 }
    }

    /// The day's hours of bright sunshine, 0.1 h, by the station's recorder. Two
    /// days have no reading, 1 January and 1 June 1966: each takes the mean of the
    /// days either side.
    pub fn sunshine_dh(day: u32) -> i64 {
        let i = day as usize % DAYS;
        if SUN[i] == NO_SUN { (SUN[i - 1] as i64 + SUN[i + 1] as i64) / 2 } else { SUN[i] as i64 }
    }

    /// The day's dew point, m°C, as ERA5 gives it: the mean of its 24 hourly
    /// values, 00 to 23 UTC, at the grid cell nearest the station (0.1 °C,
    /// `data/dew.bin`). The day's humidity uses it capped at the station's own
    /// mean temperature that day, so the air is never above saturation.
    pub fn dew_point_mc(day: u32) -> i64 {
        let i = day as usize % DAYS * 2;
        i16::from_le_bytes([DEW[i], DEW[i + 1]]) as i64 * 100
    }
}

/// The station's daily sunshine, 0.1 h (`data/pack_sun.py`).
static SUN: &[u8] = include_bytes!("../data/sun.bin");
const _: () = assert!(SUN.len() == DAYS);
/// No reading that day.
const NO_SUN: u8 = 255;

/// ERA5's daily dew point, 0.1 °C (`data/pack_dew.py`).
static DEW: &[u8] = include_bytes!("../data/dew.bin");
const _: () = assert!(DEW.len() == DAYS * 2);

impl Climate for Lyneham {
    fn day(&self, year: u32, doy: u16, _lat_udeg: i64, _lon_udeg: i64) -> Day {
        Lyneham::on(year % 21 * DAYS_PER_YEAR + doy as u32 % DAYS_PER_YEAR)
    }
}

/// The day's humidity, ‰ of saturation at its mean temperature, from its dew
/// point ([`Lyneham::dew_point_mc`]). (FAO-56, Allen et al. 1998, ch. 3,
/// divides by the mean of saturation at the lowest and highest; here it is by
/// saturation at the mean temperature, so that a reader who multiplies by
/// that gets the dew point's vapour back.)
pub fn humidity_permille(dew_mc: i64, air_mc: i64) -> i64 {
    (saturation_mpa(dew_mc) * 1_000 / saturation_mpa(air_mc)).min(1_000)
}

/// Water's saturation vapour pressure, thousandths of a pascal: FAO-56's
/// 610.8·exp(17.27·T/(T + 237.3)) Pa, by the whole degree from -40 to 50 °C,
/// straight lines between.
pub fn saturation_mpa(mc: i64) -> i64 {
    let x = mc.clamp(-40_000, 50_000) + 40_000;
    let i = (x / 1_000) as usize;
    let a = SATURATION[i];
    if i + 1 == SATURATION.len() { return a }
    a + (SATURATION[i + 1] - a) * (x % 1_000) / 1_000
}

const SATURATION: [i64; 91] = [
    18_421, 20_455, 22_690, 25_144, 27_834, 30_780, 34_006, 37_532, 41_384, 45_589,
    50_174, 55_169, 60_606, 66_520, 72_947, 79_925, 87_496, 95_703, 104_592, 114_214,
    124_619, 135_864, 148_007, 161_110, 175_238, 190_462, 206_854, 224_490, 243_454, 263_831,
    285_711, 309_190, 334_367, 361_349, 390_247, 421_176, 454_260, 489_626, 527_410, 567_752,
    610_800, 656_709, 705_641, 757_766, 813_261, 872_311, 935_109, 1_001_858, 1_072_769, 1_148_060,
    1_227_963, 1_312_714, 1_402_564, 1_497_771, 1_598_605, 1_705_346, 1_818_287, 1_937_729, 2_063_989, 2_197_393,
    2_338_281, 2_487_005, 2_643_931, 2_809_438, 2_983_917, 3_167_778, 3_361_440, 3_565_340, 3_779_930, 4_005_678,
    4_243_065, 4_492_592, 4_754_775, 5_030_148, 5_319_260, 5_622_681, 5_940_998, 6_274_815, 6_624_758, 6_991_469,
    7_375_614, 7_777_874, 8_198_956, 8_639_583, 9_100_502, 9_582_483, 10_086_314, 10_612_810, 11_162_806, 11_737_162,
    12_336_760,
];

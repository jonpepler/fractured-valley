//! A day in eight 3-hour blocks, for whatever steps faster than a day (lying
//! snow first). [`of`] cuts any [`Day`]; [`Lyneham::blocks`] cuts the station's.
//!
//! Block 0 is 00 to 03, block 7 is 21 to 24: UTC, with the sun highest at 12, as
//! [`sun_dir`] has it. Whole numbers only.
//!
//! **The books:** the eight blocks' rain and snow add up to the day's fall, and
//! their light to the day's light, to the last µm and joule.
//!
//! | | in the blocks |
//! |---|---|
//! | temperature | between the day's lowest and highest, by [`WARMTH`] |
//! | light | the day's, shared out by the sun's height |
//! | water falling | the day's, shared out by [`spread`] |
//! | rain or snow | by the block's own temperature ([`SNOW_BELOW_MC`]) |
//! | humidity | the day's vapour, held against the block's temperature |
//! | the sky's share of the light | the day's, in every block |
//!
//! **What a day can't tell** (README, "Known gaps"): the real hours of its rain,
//! and the next night's cold. Each day stands alone, so the temperature steps at
//! midnight. Wind and cloud are not here: fv-weather-hourly has them by the hour
//! on the same clock (block `b` is its hours `3b` to `3b + 2`).

use crate::{lyneham::saturation_mpa, lyneham::DAYS, planet::sun_dir, Day, Lyneham, DAYS_PER_YEAR};

/// Blocks in a day.
pub const PER_DAY: usize = 8;
/// Hours in a block.
pub const HOURS: u32 = 3;

/// A block's fall is snow when its air is colder than this, m°C: where rain and
/// snow are equally common, 1.0 °C on average over the Northern Hemisphere and
/// near that in Europe (Jennings et al. 2018, doi:10.1038/s41467-018-03629-7, from
/// weather reports every 3 or 6 hours). All or nothing: no sleet.
pub const SNOW_BELOW_MC: i64 = 1_000;

/// How far each block's mean temperature stands from the day's lowest (0) to its
/// highest (10 000): the 3-hour means of Campbell and Norman's (1998) curve,
/// 0.44 - 0.46 sin(0.9 + πt/12) + 0.11 sin(0.9 + πt/6) at hour t. Coldest from 03
/// to 06 and warmest from 12 to 15. Their mean is 0.44, so the blocks' mean is
/// 6 % of the day's range below `Day::air_mc`, which is halfway.
pub const WARMTH: [i64; PER_DAY] = [1_073, 369, 2_186, 6_691, 9_694, 8_205, 4_647, 2_335];

/// Three hours at one place. All integers.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Block {
    /// The air's mean temperature, m°C.
    pub air_mc: i64,
    /// Light on the flat over the block, J/m².
    pub global_j: i64,
    /// The share of it that comes from the sky, ‰ (the day's).
    pub diffuse_permille: i64,
    /// Water falling as rain over the block, µm.
    pub rain_um: i64,
    /// Water falling as snow over the block, µm of water.
    pub snow_um: i64,
    /// ‰ of saturation at `air_mc`, as in [`Day`]; at most 1 000.
    pub rel_humidity_permille: i64,
}

/// The blocks of `d`. `day` is its number in the run (year × 365 + day of the
/// year): the sun's path is that date's, and the hours of the rain are drawn from
/// it. `lat_udeg` is the place's latitude, millionths of a degree.
///
/// The day's own split into rain and snow, made by its mean temperature, is not
/// used: only their sum is.
pub fn of(d: &Day, day: u32, lat_udeg: i64) -> [Block; PER_DAY] {
    let water = spread(day, d.rain_um + d.snow_um);
    let light = share(d.global_j, &sun_up((day % DAYS_PER_YEAR) as u16, lat_udeg));
    let vapour = d.rel_humidity_permille * saturation_mpa(d.air_mc);
    core::array::from_fn(|b| {
        let air_mc = d.min_mc + (d.max_mc - d.min_mc) * WARMTH[b] / 10_000;
        let (rain_um, snow_um) = if air_mc < SNOW_BELOW_MC { (0, water[b]) } else { (water[b], 0) };
        Block {
            air_mc,
            global_j: light[b],
            diffuse_permille: d.diffuse_permille,
            rain_um, snow_um,
            rel_humidity_permille: (vapour / saturation_mpa(air_mc)).min(1_000),
        }
    })
}

impl Lyneham {
    /// The station's latitude, millionths of a degree.
    pub const LAT_UDEG: i64 = 51_503_000;

    /// The blocks of day `day` of a run (0 = 1 January 1962), starting again
    /// after 21 years as [`Lyneham::on`] does.
    pub fn blocks(day: u32) -> [Block; PER_DAY] {
        let day = day % DAYS as u32;
        of(&Lyneham::on(day), day, Lyneham::LAT_UDEG)
    }
}

/// A day's water (µm) over its eight 3-hour blocks, fixed by the day's number:
/// one block for each 2 mm (at most eight), which blocks and their shares
/// from a hash of the day, rounded so the blocks add up to `total` exactly.
/// A stand-in [U]: the record gives the day's total only.
pub fn spread(day: u32, total: i64) -> [i64; PER_DAY] {
    if total <= 0 { return [0; PER_DAY] }
    let h = |i: u64| hash(0x5eed_ba1e, day as u64, i, 0x5a1);
    let mut order: [usize; PER_DAY] = core::array::from_fn(|i| i);
    order.sort_by_key(|&i| h(i as u64));
    let mut parts = [0; PER_DAY];
    for &i in &order[..(1 + total / 2_000).min(8) as usize] { parts[i] = 1 + (h(100 + i as u64) % 1000) as i64 }
    share(total, &parts)
}

/// `total` shared out by `parts` (none negative), adding up to it exactly: each
/// share rounded down, then one more to those that lost most, the earlier first.
/// Nothing at all if `total` isn't above 0 or every part is 0.
fn share(total: i64, parts: &[i64; PER_DAY]) -> [i64; PER_DAY] {
    let sum: i128 = parts.iter().map(|&p| p as i128).sum();
    if total <= 0 || sum <= 0 { return [0; PER_DAY] }
    let exact = |i: usize| total as i128 * parts[i] as i128;
    let mut out: [i64; PER_DAY] = core::array::from_fn(|i| (exact(i) / sum) as i64);
    let left = total - out.iter().sum::<i64>();
    let mut order: [usize; PER_DAY] = core::array::from_fn(|i| i);
    order.sort_by_key(|&i| (-(exact(i) % sum), i));
    for &i in &order[..left as usize] { out[i] += 1 }
    out
}

/// How much of the day's sun each block has: the sine of its height added up over
/// the block, nothing below the horizon. So the light follows what reaches the top
/// of the air [U]: that a low sun loses more on the way down is left out. If the
/// sun never rises, any light the day has comes in the two blocks around noon [U].
fn sun_up(doy: u16, lat_udeg: i64) -> [i64; PER_DAY] {
    // Every 1/128 of a day (11 minutes), the ends of a block counting half.
    const STEP: i64 = 8;
    let up = |k: i64| sun_dir(doy, k * STEP, lat_udeg)[2].max(0);
    let mut out = [0; PER_DAY];
    for b in 0..PER_DAY / 2 {
        let from = b as i64 * 16;
        out[b] = up(from) + 2 * (from + 1..from + 16).map(up).sum::<i64>() + up(from + 16);
        // The afternoon mirrors the morning.
        out[PER_DAY - 1 - b] = out[b];
    }
    if out == [0; PER_DAY] { (out[3], out[4]) = (1, 1) }
    out
}

/// fv-core's `rng::hash`, repeated because this crate depends on nothing. A test
/// pins [`spread`] as it was with fv-core's.
fn hash(a: u64, b: u64, c: u64, d: u64) -> u64 {
    fn mix(mut z: u64) -> u64 {
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }
    mix(mix(mix(mix(a ^ 0x9e37_79b9_7f4a_7c15).wrapping_add(b)).wrapping_add(c)).wrapping_add(d))
}

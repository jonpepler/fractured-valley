//! The clear sky over a day: where the sun is at any second of any day of
//! the year, and the light it and the sky send.
//!
//! For whoever wants the sun to move: they set `Sim::sky` from [`clear_sky`]
//! every so often (once a minute is plenty: the sun turns a quarter of a
//! degree, and the steady light takes the new sky in over four ticks
//! anyway). Nothing in the tick calls this and nobody does by default; the
//! sky itself is saved with the world.
//!
//! - **The sun's path** is in whole numbers, as fv-plants' calendar has it,
//!   for any latitude and to the second. Time is the sun's own: it is
//!   highest at 12:00 every day (real clocks run up to 16 minutes off it).
//! - **Below 1.15°** the light is the measured twilight's ([`twilight`]),
//!   down to the moonless night sky's own. **Above it**, the clear day the
//!   showcase draws: a beam of 1000·up^0.6 W/m² and a sky of 60·√up, `up`
//!   the sine of the sun's height. The two meet there.
//!
//! **Known fault:** at 1.15° the beam goes out in one step. Level ground has as much
//! light either side, as the sky takes over the beam's share, but an upright face
//! toward the sun loses 17/18 of its light at once (the twilight was made for skies
//! that stand still). The twilight's to mend: until then, don't film the sun through it.
//!
//! Known gaps: no cloud, no moon, no haze; and the Earth's path is taken as a
//! circle, which puts the sun up to about 1° from its real height in spring and
//! autumn.

use crate::rad::{trig_q16, Sky};
use crate::tables::isqrt;
use crate::twilight::{self, TOP_UP};

const ONE: i64 = 1 << 16;
const DAY: i64 = 86_400;
const YEAR: i64 = 365 * DAY;
/// sin of the Earth's tilt, 23.44°, Q16.
const SIN_TILT: i64 = 26_070;

/// A latitude: its sine and cosine, Q16.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Latitude { pub sin: i64, pub cos: i64 }
/// Lyneham's, 51.50° N: the valley's weather is from there.
pub const LYNEHAM: Latitude = Latitude { sin: 51_291, cos: 40_794 };

/// cos and sin of `part`/`whole` of a turn, Q16: the angle table's, and
/// evenly between its entries.
fn turn(part: i64, whole: i64) -> (i64, i64) {
    let (cos, sin) = trig_q16();
    let at = part.rem_euclid(whole) * 1024;
    let (i, left) = ((at / whole) as usize, at % whole);
    let mix = |t: &[i64]| t[i] + (t[(i + 1) % 1024] - t[i]) * left / whole;
    (mix(cos), mix(sin))
}

/// The way to the sun (east, north, up; Q16, one long) at second `second`
/// of day `doy` (0: 1 January).
pub fn to_sun(doy: u32, second: u32, at: Latitude) -> [i64; 3] {
    let t = doy as i64 * DAY + second as i64;
    // (The sun is furthest south ten days before the year begins.)
    let sd = -SIN_TILT * turn(t + 10 * DAY, YEAR).0 / ONE;
    let cd = isqrt((ONE * ONE - sd * sd) as u64) as i64;
    let (ch, sh) = turn(second as i64 - DAY / 2, DAY);
    let d = [-cd * sh / ONE, (at.cos * sd - at.sin * cd / ONE * ch) / ONE, (at.sin * sd + at.cos * cd / ONE * ch) / ONE];
    let n = isqrt(d.iter().map(|v| v * v).sum::<i64>() as u64) as i64 + 1;
    d.map(|v| v * ONE / n)
}

/// The clear sky then.
pub fn clear_sky(doy: u32, second: u32, at: Latitude) -> Sky {
    let d = to_sun(doy, second, at);
    let (up, sun_dir) = (d[2] as f64 / ONE as f64, d.map(|v| -v));
    // (Software floating point, `libm`: the same on every machine.)
    if up <= TOP_UP { return twilight::clear_sky(libm::asin(up).to_degrees(), sun_dir) }
    Sky { sun_w_m2: (1000.0 * libm::pow(up, 0.6)) as i64, sun_dir, sky_w_m2: (60.0 * libm::sqrt(up)) as i64, ..Sky::NIGHT }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MIDSUMMER: u32 = 171;
    const MIDWINTER: u32 = 354;
    const MARCH: u32 = 79;

    /// Light on level ground, lux.
    fn lux(s: &Sky) -> f64 {
        (s.sun_w_m2 * (-s.sun_dir[2]).max(0) / ONE) as f64 * twilight::SUN_LM_PER_W + twilight::lux_of(s)
    }

    /// The sun's height and daylight against what the sky really does at
    /// 51.5° N (90° less the latitude, give or take the tilt; day length from
    /// cos h = −tan φ · tan δ).
    #[test]
    fn the_sun_goes_where_it_goes_over_lyneham() {
        let high = |doy| (to_sun(doy, 43_200, LYNEHAM)[2] as f64 / ONE as f64).asin().to_degrees();
        for (doy, want) in [(MIDSUMMER, 61.94), (MIDWINTER, 15.06)] { assert!((high(doy) - want).abs() < 0.05, "day {doy}: {}", high(doy)) }
        assert!((high(MARCH) - 38.5).abs() < 1.0, "{}", high(MARCH));
        let up = |doy| (0..1440).filter(|m| to_sun(doy, m * 60, LYNEHAM)[2] > 0).count() as f64 / 60.0;
        for (doy, want) in [(MIDSUMMER, 16.41), (MIDWINTER, 7.59), (MARCH, 12.0)] { assert!((up(doy) - want).abs() < 0.12, "day {doy}: {} h", up(doy)) }
        // South at noon; up in the east, down in the west.
        for doy in [MIDSUMMER, MIDWINTER, MARCH] {
            let [morning, noon, evening] = [32_400, 43_200, 54_000].map(|s| to_sun(doy, s, LYNEHAM));
            assert!(morning[0] > 20_000 && evening[0] < -20_000 && noon[0].abs() < 4 && noon[1] < 0);
        }
    }

    /// Minute by minute through days of every season, and over midnight and
    /// the year's end: no jump in the light, sunrise and sunset included.
    #[test]
    fn the_light_never_jumps() {
        let mut worst = (0.0f64, 0, 0);
        for doy in [0, 40, MARCH, 125, MIDSUMMER, 230, 265, 310, MIDWINTER, 364] {
            let mut was = lux(&clear_sky(doy, 0, LYNEHAM));
            for m in 1..=1440 {
                let (d, s) = if m == 1440 { ((doy + 1) % 365, 0) } else { (doy, m * 60) };
                let sky = clear_sky(d, s, LYNEHAM);
                let now = lux(&sky);
                let step = (now / was).max(was / now);
                if step > worst.0 { worst = (step, doy, m) }
                assert!(sky.sun_dir.iter().all(|v| v.abs() <= ONE) && sky.sun_w_m2 <= 1_000 && sky.sky_w_m2 <= 60);
                was = now;
            }
        }
        // (A face turned to the sun does jump, once, at 1.15°: the known fault above. When
        // the beam fades out instead, this fails, and that note goes.)
        let lit = |m: u32| clear_sky(MARCH, m * 60, LYNEHAM).sun_w_m2;
        let out: Vec<i64> = (720..1440).filter(|&m| lit(m) > 0 && lit(m + 1) == 0).map(lit).collect();
        assert!(out.len() == 1 && out[0] > 90, "{out:?}");
        assert!(worst.0 < 1.25, "times {:.3} at day {}, minute {}", worst.0, worst.1, worst.2);
        // Midday sun near 100,000 lux; midwinter midnight, the night sky's own.
        assert!((85_000.0..120_000.0).contains(&lux(&clear_sky(MIDSUMMER, 43_200, LYNEHAM))));
        assert!(lux(&clear_sky(MIDWINTER, 0, LYNEHAM)) < 0.01);
    }

    /// The same bits everywhere: one number over a year of skies, an hour apart.
    #[test]
    fn a_year_of_skies_is_the_same_everywhere() {
        let mut h = 0xcbf2_9ce4_8422_2325u64;
        for doy in 0..365 { for hour in 0..24 {
            let s = clear_sky(doy, hour * 3_600 + 777, LYNEHAM);
            for v in [s.sun_w_m2, s.sky_w_m2, s.moon_uw_m2, s.sun_dir[0], s.sun_dir[1], s.sun_dir[2]] { h = (h ^ v as u64).wrapping_mul(0x0100_0000_01b3) }
        } }
        assert_eq!(h, 782_827_733_324_269_952);
    }
}

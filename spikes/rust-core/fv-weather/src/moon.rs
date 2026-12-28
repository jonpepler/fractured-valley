//! The moon over the station on its real nights, 1962 to 1982: where it stands,
//! how much of it is lit and how bright it is through a clear sky. Cloud is left to
//! the caller, as [`crate::sun_dir`] leaves it. Integers only.
//!
//! - **Place:** the Astronomical Almanac's low-precision series for the moon (as in
//!   Vallado 2022, algorithm 31), seen from the ground and not the Earth's centre.
//!   Against a full ephemeris (PyEphem) over the 21 years: README, "The moon".
//! - **The sun** (for the phase) and **star time**: the US Naval Observatory's
//!   approximate formulas.
//! - **Brightness:** Krisciunas and Schaefer (1991) by phase, by the square of its
//!   distance, and through 0.2 magnitudes for each thickness of air [U].
//!
//! Air bending the light is left out, as it is for the sun: a moon on the horizon
//! would look about half a degree higher.

use crate::{lyneham::{DAYS, FIRST_YEAR}, planet::fixed::{isqrt128, md, sincos, Q30}, DAYS_PER_YEAR};

/// The day of the record that the village's and the film's day 0 stands on: 21 March
/// 1970, an ordinary year's spring equinox (day 79, as in [`crate::sun_dir`]). One
/// number for everyone, so that they share the same nights.
pub const SHARED_DAY_0: u32 = (1970 - FIRST_YEAR) * DAYS_PER_YEAR + 79;

/// The moon at a moment, through a clear sky.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Moon {
    /// Toward the moon: x east, y north, z up, a unit vector in Q16 (as
    /// [`crate::sun_dir`]). z below 0: it is under the horizon.
    pub dir: [i64; 3],
    /// How much of its face is lit, ‰.
    pub lit_permille: i64,
    /// Its light on a surface that faces it, µW/m². 0 under the horizon.
    pub uw_m2: i64,
}

/// A full moon's light on a surface that faces it, straight overhead and at its mean
/// distance, µW/m²: fv-core's `Sky::moon`, 2 400 at 53° up, taken back to overhead.
const FULL_UW: i64 = 2_513;

/// Hundred-thousandths of a degree in a turn, the unit of the sums here.
const TURN: i64 = 36_000_000;
/// 1/1024ths of a day in a century.
const CENTURY: i64 = 36_525 * 1_024;

/// An angle as `sincos` takes it.
fn turn(a: i64) -> u64 { ((a.rem_euclid(TURN) as u64) << 32) / TURN as u64 }
fn sin(a: i64) -> i64 { sincos(turn(a)).0 }
fn cos(a: i64) -> i64 { sincos(turn(a)).1 }
/// `size` times the sine of `start` plus `rate` a century, at `t`.
fn wave(size: i64, start: i64, rate: i64, t: i64) -> i64 { size * sin(start + md(rate, t, CENTURY)) >> 30 }

/// 1/1024ths of a day from noon on 1 January 2000 to the start of `day` of the
/// record, by the real calendar, its 29 Februaries counted.
fn since_2000(day: u32) -> i64 {
    let day = day % DAYS as u32;
    let (year, doy) = (FIRST_YEAR + day / DAYS_PER_YEAR, day % DAYS_PER_YEAR);
    // (The earlier years' first: counting down from the first year would go below 0.)
    let leap = (year - FIRST_YEAR + 1) / 4 + (year % 4 == 0 && doy >= 59) as u32;
    (day + leap) as i64 * 1_024 - 13_879 * 1_024 - 512
}

/// The whole angle in hundred-thousandths of a degree, 0 to 180, whose cosine
/// (Q30) is `c`.
fn acos(c: i64) -> i64 {
    let (mut lo, mut hi) = (0, TURN / 2);
    while hi - lo > 1 { let m = (lo + hi) / 2; if cos(m) > c { lo = m } else { hi = m } }
    lo
}

/// `t` at angle `a` (hundred-thousandths of a degree), straight lines between.
fn read(t: &[i64], a: i64) -> i64 {
    let i = (a / 100_000) as usize;
    if i + 1 >= t.len() { return t[t.len() - 1] }
    t[i] + (t[i + 1] - t[i]) * (a % 100_000) / 100_000
}

/// The moon on `day` of the record ([`crate::Lyneham::on`]) at `hour_1024` (1/1024ths
/// of a day from midnight, UTC), seen from a place. `sun_dir`'s hours are local solar
/// time, never 25 minutes from UTC at the station.
pub fn moon(day: u32, hour_1024: i64, lat_udeg: i64, lon_udeg: i64) -> Moon {
    let t = since_2000(day) + hour_1024;
    // The moon's longitude and latitude on the sun's path, and its parallax.
    let lon = 21_832_000 + md(48_126_788_130, t, CENTURY)
        + wave(629_000, 13_490_000, 47_719_885_000, t) - wave(127_000, 25_920_000, -41_333_538_000, t)
        + wave(66_000, 23_570_000, 89_053_423_000, t) + wave(21_000, 26_990_000, 95_439_770_000, t)
        - wave(19_000, 35_750_000, 3_599_905_000, t) - wave(11_000, 18_660_000, 96_640_405_000, t);
    let lat = wave(513_000, 9_330_000, 48_320_203_000, t) + wave(28_000, 22_820_000, 96_040_087_000, t)
        - wave(28_000, 31_830_000, 600_318_000, t) - wave(17_000, 21_760_000, -40_733_220_000, t);
    let quarter = TURN / 4;
    let parallax = 95_080 + wave(5_180, quarter + 13_490_000, 47_719_885_000, t) + wave(950, quarter + 25_920_000, -41_333_538_000, t)
        + wave(780, quarter + 23_570_000, 89_053_423_000, t) + wave(280, quarter + 26_990_000, 95_439_770_000, t);
    // The sun's longitude; both rates are by the day.
    let g = 35_752_900 + md(98_560_028, t, 1_024_000);
    let sun = 28_045_900 + md(98_564_736, t, 1_024_000) + (191_500 * sin(g) + 2_000 * sin(2 * g) >> 30);
    // How far round from the sun it stands: 180° is full.
    let cos_apart = md(cos(lat), cos(lon - sun), Q30);
    let lit_permille = (Q30 - cos_apart) * 500 / Q30;
    // Round to the equator (its tilt 23.439°, and its slow change left out), then
    // to the sky over the place.
    let (st, ct) = (sin(2_343_900), cos(2_343_900));
    let (x, y, z) = (md(cos(lat), cos(lon), Q30), md(cos(lat), sin(lon), Q30), sin(lat));
    let (y, z) = (md(ct, y, Q30) - md(st, z, Q30), md(st, y, Q30) + md(ct, z, Q30));
    let stars = 28_046_062 + md(36_098_564_736, t, 1_024_000) + lon_udeg / 10;
    let (ss, cs) = (sin(stars), cos(stars));
    let (sp, cp) = (sin(lat_udeg / 10), cos(lat_udeg / 10));
    let (east, south_out) = (md(cs, y, Q30) - md(ss, x, Q30), md(cs, x, Q30) + md(ss, y, Q30));
    let north = md(cp, z, Q30) - md(sp, south_out, Q30);
    // The place is an Earth's radius nearer than its centre, along `up`.
    let up = md(sp, z, Q30) + md(cp, south_out, Q30) - sin(parallax);
    let far = isqrt128(east as i128 * east as i128 + north as i128 * north as i128 + up as i128 * up as i128) as i64;
    let dir = [east, north, up].map(|v| md(v, 1 << 16, far));
    let uw_m2 = if up <= 0 { 0 } else {
        let height = quarter - acos(md(up, Q30, far));
        let near = FULL_UW * read(&PHASE, TURN / 2 - acos(cos_apart)) / 1_000 * parallax / 95_080 * parallax / 95_080;
        near * read(&AIR, height) / AIR[90] / 1_000
    };
    Moon { dir, lit_permille, uw_m2 }
}

const PHASE: [i64; 181] = [
    1_000_000, 976_338, 953_235, 930_679, 908_656, 887_154, 866_160, 845_661, 825_645, 806_101, 787_017, 768_381,
    750_182, 732_410, 715_053, 698_102, 681_546, 665_375, 649_579, 634_149, 619_076, 604_350, 589_964, 575_907,
    562_172, 548_751, 535_635, 522_817, 510_289, 498_045, 486_076, 474_376, 462_937, 451_755, 440_821, 430_129,
    419_675, 409_450, 399_451, 389_671, 380_105, 370_748, 361_594, 352_639, 343_877, 335_304, 326_916, 318_708,
    310_675, 302_814, 295_121, 287_591, 280_221, 273_008, 265_947, 259_035, 252_270, 245_646, 239_163, 232_816,
    226_602, 220_519, 214_564, 208_735, 203_028, 197_442, 191_973, 186_620, 181_380, 176_251, 171_232, 166_319,
    161_511, 156_806, 152_202, 147_698, 143_292, 138_981, 134_765, 130_641, 126_609, 122_666, 118_812, 115_045,
    111_363, 107_765, 104_251, 100_818, 97_465, 94_192, 90_996, 87_878, 84_835, 81_868, 78_973, 76_152,
    73_401, 70_722, 68_112, 65_570, 63_096, 60_688, 58_346, 56_068, 53_855, 51_703, 49_614, 47_585,
    45_616, 43_707, 41_855, 40_060, 38_321, 36_637, 35_008, 33_432, 31_908, 30_435, 29_013, 27_640,
    26_316, 25_040, 23_809, 22_625, 21_485, 20_388, 19_334, 18_322, 17_350, 16_418, 15_525, 14_669,
    13_850, 13_066, 12_318, 11_603, 10_920, 10_270, 9_650, 9_060, 8_499, 7_965, 7_459, 6_978,
    6_523, 6_091, 5_683, 5_298, 4_933, 4_590, 4_266, 3_961, 3_674, 3_404, 3_151, 2_914,
    2_692, 2_484, 2_289, 2_108, 1_938, 1_781, 1_634, 1_497, 1_371, 1_253, 1_145, 1_044,
    951, 865, 786, 714, 647, 586, 529, 478, 431, 388, 349, 313,
    281,
];
const AIR: [i64; 91] = [
    926, 7_855, 27_883, 61_402, 103_713, 149_809, 196_192, 240_852, 282_799, 321_652, 357_369, 390_082,
    420_003, 447_373, 472_433, 495_413, 516_524, 535_957, 553_882, 570_451, 585_799, 600_043, 613_289, 625_630,
    637_147, 647_916, 657_999, 667_456, 676_338, 684_692, 692_559, 699_976, 706_978, 713_595, 719_854, 725_780,
    731_397, 736_724, 741_781, 746_585, 751_151, 755_495, 759_629, 763_565, 767_316, 770_890, 774_298, 777_548,
    780_650, 783_609, 786_434, 789_130, 791_704, 794_162, 796_509, 798_749, 800_887, 802_927, 804_874, 806_731,
    808_501, 810_188, 811_795, 813_324, 814_779, 816_161, 817_473, 818_717, 819_895, 821_009, 822_061, 823_052,
    823_984, 824_858, 825_676, 826_438, 827_147, 827_802, 828_405, 828_957, 829_458, 829_909, 830_311, 830_665,
    830_970, 831_227, 831_437, 831_600, 831_716, 831_785, 831_808,
];

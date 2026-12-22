//! The year a plant lives through: day length, the sun's path, light,
//! temperature and rain, in integers.
//!
//! **Labelled stand-in** (design note §3.2, ruling R3): the engine has no day
//! or season cycle yet, so the flora carries this calendar for a temperate
//! valley near 50° N (central Europe). It goes when the engine has seasons.
//!
//! Sources for the monthly means: global radiation and air temperature are
//! typical of central Germany (DWD climate normals 1991–2020, e.g. Kassel,
//! ~51° N: 2.4–18 MJ/m²/day, 0.5–18 °C); rain is spread evenly, ~800 mm/yr.

use fv_core::rad::trig_q16;

pub const DAYS_PER_YEAR: u32 = 365;
/// Q16 one.
pub const ONE: i64 = 1 << 16;

/// Mean daily global radiation on the horizontal, kJ/m²/day, mid-month.
const GLOBAL_KJ: [i64; 12] = [2_400, 4_600, 8_300, 13_000, 16_500, 18_000, 17_600, 14_700, 10_200, 5_900, 2_900, 1_900];
/// Mean air temperature, milli-°C, mid-month.
const AIR_MC: [i64; 12] = [500, 1_200, 4_600, 8_700, 13_200, 16_200, 18_200, 17_700, 13_900, 9_400, 4_700, 1_600];
/// Rain, µm per day (2.2 mm/day ≈ 800 mm a year).
pub const RAIN_UM_PER_DAY: i64 = 2_200;
/// PAR share of global radiation, per mille (McCree 1972: ~0.48 of solar energy).
pub const PAR_PERMILLE: i64 = 480;
/// Diffuse share of global radiation, per mille (central Europe, annual mean ~0.55).
pub const DIFFUSE_PERMILLE: i64 = 550;
/// sin and cos of the latitude, 50° N, Q16.
pub const SIN_LAT: i64 = 50_203;
pub const COS_LAT: i64 = 42_126;
/// sin of the Earth's tilt, 23.44°, Q16.
pub const SIN_TILT: i64 = 26_070;

/// A month's value linearly interpolated to `doy` (0 = 1 Jan), from mid-month points.
fn monthly(t: &[i64; 12], doy: u32) -> i64 {
    // Mid-month points at 15 + 30.42·m days; work in tenths of a day.
    let mid = |m: i64| 150 + m * 3_042 / 10;
    let d = (doy % DAYS_PER_YEAR) as i64 * 10;
    let (m, a, b) = if d < mid(0) { (11, mid(11) - 3_650, mid(0)) } else {
        let mut m = 0;
        while m < 11 && mid(m + 1) <= d { m += 1 }
        (m, mid(m), if m == 11 { mid(0) + 3_650 } else { mid(m + 1) })
    };
    let (va, vb) = (t[m as usize], t[((m + 1) % 12) as usize]);
    va + (vb - va) * (d - a) / (b - a)
}

/// The day's mean air temperature in milli-°C.
pub fn air_mc(doy: u32) -> i64 { monthly(&AIR_MC, doy) }
/// The day's global radiation on the horizontal, J/m².
pub fn global_j(doy: u32) -> i64 { monthly(&GLOBAL_KJ, doy) * 1_000 }
/// The day's PAR on the horizontal, J/m².
pub fn par_j(doy: u32) -> i64 { global_j(doy) * PAR_PERMILLE / 1_000 }

/// sin of the sun's declination, Q16.
pub fn sin_decl(doy: u32) -> i64 {
    let (cos, _) = trig_q16();
    let a = ((doy as usize + 10) * 1024 / DAYS_PER_YEAR as usize) % 1024;
    -SIN_TILT * cos[a] / ONE
}

pub fn isqrt(v: i64) -> i64 {
    if v <= 0 { return 0 }
    let mut x = 1i64 << ((64 - (v as u64).leading_zeros() + 1) / 2);
    loop { let y = (x + v / x) / 2; if y >= x { return x } x = y }
}

/// The direction to the sun (x east, y north, z up), Q16, at hour angle
/// `h` (1024ths of a turn, 0 = solar noon) on day `doy`.
pub fn sun_dir(doy: u32, h: usize) -> [i64; 3] {
    let (cos, sin) = trig_q16();
    let sd = sin_decl(doy);
    let cd = isqrt(ONE * ONE - sd * sd);
    let (ch, sh) = (cos[h % 1024], sin[h % 1024]);
    let east = -cd * sh / ONE;
    let north = (COS_LAT * sd - SIN_LAT * cd / ONE * ch) / ONE;
    let up = (SIN_LAT * sd + COS_LAT * cd / ONE * ch) / ONE;
    [east, north, up]
}

/// One direction light arrives from, and the day's PAR energy it carries
/// per m² of a surface facing it (J/m²).
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Beam { pub dir: [i64; 3], pub j_per_m2: i64 }

/// Hour angles sampled for the sun: every 30° (1024/12 ≈ 85 steps).
pub const HOUR_STEP: usize = 85;

/// The day's light as beams: the direct sun at hourly-ish samples (weighted
/// by the sine of its elevation), and the diffuse sky as 6 directions at
/// 35° elevation plus the zenith (a cosine-weighted sky).
pub fn beams(doy: u32) -> Vec<Beam> {
    let par = par_j(doy);
    let direct = par * (1_000 - DIFFUSE_PERMILLE) / 1_000;
    let diffuse = par - direct;
    let mut out = Vec::new();
    // Direct: energy on the horizontal shared by sin(elevation); per m²
    // facing the beam that is E·w / sin(h).
    let suns: Vec<[i64; 3]> = (0..12).map(|k| sun_dir(doy, (k * HOUR_STEP + 1024 - 6 * HOUR_STEP) % 1024)).filter(|d| d[2] > ONE / 20).collect();
    let total_up: i64 = suns.iter().map(|d| d[2]).sum();
    if total_up > 0 {
        for d in &suns {
            // E·(up/Σup)/(up/ONE) = E·ONE/Σup.
            out.push(Beam { dir: *d, j_per_m2: direct * ONE / total_up });
        }
    }
    // Diffuse: a cosine-weighted sky, on the horizontal Σ E_k·sin(h_k) = diffuse.
    let (cos, sin) = trig_q16();
    let el = 100usize; // ~35°
    let (ce, se) = (cos[el], sin[el]);
    let mut sky = vec![[0, 0, ONE]];
    for k in 0..6 { let a = k * 1024 / 6 + 85; sky.push([ce * cos[a % 1024] / ONE, ce * sin[a % 1024] / ONE, se]) }
    let up_sum: i64 = sky.iter().map(|d| d[2]).sum();
    for d in sky { out.push(Beam { dir: d, j_per_m2: diffuse * ONE / up_sum }) }
    out
}

/// The weather of one day, as plants feel it.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Day { pub air_mc: i64, pub rain_um: i64 }

/// Where a flora's weather comes from.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Climate {
    /// The labelled ~50° N stand-in (ruling R3).
    Temperate,
    /// The same day every day: for comparing the clocks in fixed weather.
    Constant(Day),
}

impl Climate {
    pub fn day(&self, doy: u32) -> Day {
        match *self {
            Climate::Temperate => Day { air_mc: air_mc(doy), rain_um: RAIN_UM_PER_DAY },
            Climate::Constant(d) => d,
        }
    }
}

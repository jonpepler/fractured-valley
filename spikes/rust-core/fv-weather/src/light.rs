//! The day's light. [`from_sunshine`] and [`diffuse_permille`]: from the hours of
//! bright sunshine the station recorded, by fits to British stations (README, "The
//! light").
//!
//! [`global_j`] is sunshine by the month, for worlds with no weather of their own:
//! a labelled stand-in, moved here from the plants' calendar (WO25) unchanged.
//! Typical of central Germany (DWD climate normals 1991-2020, e.g. Kassel, ~51° N:
//! 2.4-18 MJ/m²/day). Every day of a month is as bright as the next.

use crate::DAYS_PER_YEAR;

/// Mean daily global radiation on the horizontal, kJ/m²/day, mid-month.
const GLOBAL_KJ: [i64; 12] = [2_400, 4_600, 8_300, 13_000, 16_500, 18_000, 17_600, 14_700, 10_200, 5_900, 2_900, 1_900];
/// Diffuse share of global radiation, per mille (central Europe, annual mean ~0.55).
pub const DIFFUSE_PERMILLE: i64 = 550;

/// A month's value linearly interpolated to `doy` (0 = 1 Jan), from mid-month points.
pub fn monthly(t: &[i64; 12], doy: u32) -> i64 {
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

/// The day's global radiation on the horizontal, J/m².
pub fn global_j(doy: u32) -> i64 { monthly(&GLOBAL_KJ, doy) * 1_000 }

/// For each day of the year at Lyneham: the day's sunlight on the flat at the top
/// of the air (kJ/m²), hours of daylight (0.01 h) and Cowley's `b` (1/10 000)
/// (`data/top_of_air.py`).
static TOP: &[u8] = include_bytes!("../data/top_of_air.bin");
const _: () = assert!(TOP.len() == DAYS_PER_YEAR as usize * 6);
fn top(doy: u32) -> [i64; 3] {
    let i = (doy % DAYS_PER_YEAR) as usize * 6;
    [0, 2, 4].map(|k| u16::from_le_bytes([TOP[i + k], TOP[i + k + 1]]) as i64)
}

/// The day's sunlight on the flat at the top of the air, J/m².
pub fn top_of_air_j(doy: u32) -> i64 { top(doy)[0] * 1_000 }

/// The share of the top of the air's light that reached the ground on days with
/// no sunshine at all, and what the rest start from (1/10 000): Cowley's a′ and a,
/// read at Lyneham from his Figures 3(b) and (a).
const SUNLESS: i64 = 1_600;
const SUNNY: i64 = 2_450;

/// The day's global radiation on the flat at Lyneham, J/m², from its hours of
/// bright sunshine (0.1 h): Cowley (1978), equation 2, a fit to ten British
/// stations' daily records for 1966 to 1975. A sunless day gets 0.160 of the light
/// at the top of the air. Any other gets 0.245 and up to 0.46 (December) or 0.53
/// (June) more, by how much of its daylight was sunny.
pub fn from_sunshine(doy: u32, sun_dh: i64) -> i64 {
    let [top, daylight, b] = top(doy);
    let part = if sun_dh <= 0 { SUNLESS } else { SUNNY + b * (sun_dh * 10).min(daylight) / daylight };
    top * part / 10
}

/// The share of a day's light that comes from the sky and not straight from the
/// sun, ‰, from its global radiation (J/m²): Saluja and Muneer (1985), a fit to
/// five British stations' daily records. 980 below a fifth of the light at the top
/// of the air, then 0.962 + 0.779k - 4.375k² + 2.716k³ of that fraction k.
pub fn diffuse_permille(doy: u32, global_j: i64) -> i64 {
    let k = global_j * 10 / top(doy)[0]; // 1/10 000
    if k < 2_000 { return 980 }
    let (k2, k3) = (k * k / 10_000, k * k / 10_000 * k / 10_000);
    (9_620 + (779 * k - 4_375 * k2 + 2_716 * k3) / 1_000) / 10
}

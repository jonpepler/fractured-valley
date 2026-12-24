//! Sunshine by the month: a labelled stand-in, moved here from the plants'
//! calendar (WO25) unchanged. Typical of central Germany (DWD climate normals
//! 1991-2020, e.g. Kassel, ~51° N: 2.4-18 MJ/m²/day). A wet day is as bright
//! as a dry one.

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

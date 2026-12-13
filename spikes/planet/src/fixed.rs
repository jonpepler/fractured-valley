//! Integer helpers and the tables built once at world creation (trig,
//! saturation, daily insolation). Everything here is integer so every
//! machine builds the same tables; the per-tick code only reads them.

/// a × b / d through 128 bits, truncating toward zero (fv-gpu's `mul_div`).
#[inline(always)]
pub fn md(a: i64, b: i64, d: i64) -> i64 {
    match a.checked_mul(b) {
        Some(p) => p / d,
        None => (a as i128 * b as i128 / d as i128) as i64,
    }
}

pub const Q30: i64 = 1 << 30;
const TWO_PI_Q30: i128 = 6_746_518_852; // 2π × 2^30
pub const PI_Q30: i128 = 3_373_259_426;

/// sin and cos of `turn` (a fraction of a full turn, Q32), Q30. Taylor
/// series on the angle reduced to an octant.
pub fn sincos(turn: u64) -> (i64, i64) {
    let t = turn & 0xffff_ffff;
    let oct = t >> 29; // 0..7
    let r = t & ((1 << 29) - 1);
    // angle within the octant, radians Q30 (≤ π/4)
    let (a, swap_neg) = if oct & 1 == 0 { (r as i128, false) } else { (((1u64 << 29) - r) as i128, true) };
    let x = a * TWO_PI_Q30 >> 32; // radians, Q30
    let x2 = x * x >> 30;
    // sin = x − x³/6 + x⁵/120 − x⁷/5040 + x⁹/362880
    let mut s = x;
    let mut term = x;
    for k in [6i128, 20, 42, 72, 110] {
        term = -(term * x2 >> 30) / k;
        s += term;
    }
    let mut c = 1i128 << 30;
    let mut term = 1i128 << 30;
    for k in [2i128, 12, 30, 56, 90, 132] {
        term = -(term * x2 >> 30) / k;
        c += term;
    }
    let (s, c) = if swap_neg { (c, s) } else { (s, c) };
    // rotate by the octant pair (quadrant)
    let (s, c) = match oct >> 1 {
        0 => (s, c),
        1 => (c, -s),
        2 => (-s, -c),
        _ => (-c, s),
    };
    (s as i64, c as i64)
}

pub fn isqrt128(v: i128) -> i128 {
    if v <= 0 { return 0 }
    let mut x = (v as f64).sqrt() as i128; // seed only; corrected exactly below
    if x == 0 { x = 1 }
    while x * x > v { x -= 1 }
    while (x + 1) * (x + 1) <= v { x += 1 }
    x
}

/// acos(c) for c in Q30, as a fraction of a turn (Q32), by bisection on cos.
pub fn acos_turn(c: i64) -> u64 {
    if c >= Q30 { return 0 }
    if c <= -Q30 { return 1 << 31 }
    let (mut lo, mut hi) = (0u64, 1u64 << 31); // cos decreasing on [0, π]
    while hi - lo > 1 {
        let mid = (lo + hi) / 2;
        if sincos(mid).1 > c { lo = mid } else { hi = mid }
    }
    lo
}

/// Saturation specific humidity at 1000 hPa (ppm by mass), for T = 180.0 K +
/// 0.1 K × index, 1700 entries. Clausius–Clapeyron stepped in Q32 from
/// e_s(273.0 K) = 604 Pa.
pub const QS_T0_DK: i64 = 1800;
pub const QS_LEN: usize = 1700;
pub fn qsat_table() -> Vec<i64> {
    let factor = |t_dk: i128| -> i128 {
        // x = L / (R_v T²) × 0.1 K with L = 2.5e6, R_v = 461.5, T = t_dk / 10
        let x = (250_000i128 * 100 * 10 << 32) / (4615 * t_dk * t_dk);
        (1i128 << 32) + x + (x * x >> 33)
    };
    let mut es = vec![0i128; QS_LEN];
    let k0 = (2730 - QS_T0_DK) as usize;
    es[k0] = 604i128 << 32;
    for k in k0 + 1..QS_LEN { es[k] = es[k - 1] * factor((QS_T0_DK + k as i64 - 1) as i128 * 10 / 10) >> 32 }
    for k in (0..k0).rev() { es[k] = (es[k + 1] << 32) / factor((QS_T0_DK + k as i64) as i128) }
    es.iter().map(|&e| {
        let e = e >> 32; // Pa
        let d = (100_000 - e * 378 / 1000).max(20_000);
        (622_000 * e / d) as i64
    }).collect()
}

/// Daily-mean top-of-atmosphere sunlight (mW/m²) for each day of a 365-day
/// year and each of `n` rows. Row j's centre is at (j + ½)/n of a turn
/// along y, and sin(latitude) = sin(2π(j + ½)/n): equator, north pole,
/// equator, south pole. `tilt_mdeg` is the axial tilt in millidegrees.
pub const S0_MW: i128 = 1_361_000;
pub fn insolation(n: usize, tilt_mdeg: i64) -> Vec<i64> {
    let tilt_turn = ((tilt_mdeg as u64) << 32) / 360_000;
    let sin_eps = sincos(tilt_turn).0 as i128;
    let mut out = vec![0i64; 365 * n];
    for d in 0..365usize {
        // solar longitude from the March equinox (day 79)
        let lam = (((d as i64 - 79).rem_euclid(365) as u64) << 32) / 365;
        let sin_d = sin_eps * sincos(lam).0 as i128 >> 30;
        let cos_d = isqrt128((1i128 << 60) - sin_d * sin_d);
        for j in 0..n {
            let row = (((2 * j + 1) as u64) << 32) / (2 * n as u64);
            let (sp, cp) = sincos(row);
            let (sp, cp) = (sp as i128, (cp as i128).abs());
            let ss = sp * sin_d >> 30; // sinφ sinδ, Q30
            let cc = cp * cos_d >> 30; // cosφ cosδ, Q30
            let ch = if cc == 0 { if ss > 0 { -(1i128 << 30) } else { 1 << 30 } } else { (-(ss << 30) / cc).clamp(-(1 << 30), 1 << 30) };
            let h0 = acos_turn(ch as i64);
            let h0_rad = (h0 as i128 * TWO_PI_Q30) >> 32; // Q30
            let sin_h0 = sincos(h0).0 as i128;
            let v = (h0_rad * ss >> 30) + (cc * sin_h0 >> 30); // Q30
            let q = (S0_MW * v / PI_Q30).max(0);
            out[d * n + j] = q as i64;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn trig() {
        for k in 0..64u64 {
            let t = k << 26;
            let (s, c) = sincos(t);
            let a = k as f64 / 64.0 * std::f64::consts::TAU;
            assert!((s as f64 / Q30 as f64 - a.sin()).abs() < 1e-7, "{k}");
            assert!((c as f64 / Q30 as f64 - a.cos()).abs() < 1e-7, "{k}");
        }
    }
    #[test]
    fn sunlight_shape() {
        let q = insolation(64, 23_440);
        // equinox (day 79): equator ≈ S0/π ≈ 433 W/m², rows near poles small
        let eq = q[79 * 64];
        assert!((eq - 433_000).abs() < 2_000, "{eq}");
        // June solstice (day 171): north-pole rows ≈ 520 W/m², south pole dark
        assert!(q[171 * 64 + 15] > 480_000, "{}", q[171 * 64 + 15]);
        assert_eq!(q[171 * 64 + 48], 0);
        // rows repeat: j and 31 − j are the same latitude
        for d in [0, 100, 200] { for j in 0..16 { assert_eq!(q[d * 64 + j], q[d * 64 + 31 - j]) } }
    }
    #[test]
    fn qsat() {
        let t = qsat_table();
        let at = |k: f64| t[((k - 180.0) * 10.0).round() as usize];
        // ~3.8 g/kg at 0 °C, ~14.7 at 20 °C, ~27 at 30 °C
        assert!((at(273.0) - 3_760).abs() < 100, "{}", at(273.0));
        assert!((at(293.0) - 14_700).abs() < 700, "{}", at(293.0));
        assert!((at(303.0) - 27_000).abs() < 1_500, "{}", at(303.0));
    }
}

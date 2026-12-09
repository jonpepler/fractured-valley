//! Work order 14, item 3: the display-only sub-grid cloud fraction, as a
//! self-contained function for fv-render (no dependency on this crate:
//! copy the file, or the function, as it is).
//!
//! Sundqvist, Berge & Kristjánsson (1989, *Mon. Wea. Rev.* 117, 1641–1657):
//! C = 1 − √((1 − RH)/(1 − RH_c)) for RH_c < RH < 1, 0 below RH_c, 1 at
//! saturation or with resolved cloud. It equals the cover of a uniform
//! sub-grid distribution of total water of half-width (1 − RH_c)·q_s
//! (Tompkins 2005, ECMWF lecture notes on cloud cover). RH here counts
//! vapour and cloud water, (q_v + q_c)/q_s, as WO13's `wx13::cover_rh`.
//!
//! RH_c = 950 ‰ matched the 102.4 m reference's low cloud by level at
//! 409.6 m (WO13 §4: 3–6 % against 4–5 %).
//!
//! **Display only.** Nothing in the model reads it; integers only, so every
//! viewer shows the same cover for the same state.

/// Cover, ‰, of a cell with vapour `qv`, cloud water `qc` and saturation
/// `qs` (any one mass unit, e.g. µg in the cell or ppb of dry air), for a
/// critical relative humidity `rhc` ‰. Resolved cloud of at least
/// `qc_full` (same unit) shows as full cover.
pub fn cloud_cover_permille(qv: i64, qc: i64, qs: i64, rhc: i64, qc_full: i64) -> i64 {
    if qc > 0 && qc >= qc_full { return 1_000 }
    let qs = qs.max(1) as i128;
    let rh = ((qv.max(0) as i128 + qc.max(0) as i128) * 1_000 / qs) as i64;
    if rh <= rhc { return 0 }
    if rh >= 1_000 { return 1_000 }
    1_000 - isqrt(((1_000 - rh) as u128 * 1_000_000) / (1_000 - rhc).max(1) as u128) as i64
}

/// ⌊√v⌋, integers only.
pub fn isqrt(v: u128) -> u128 {
    if v < 2 { return v }
    let mut x = (v as f64).sqrt() as u128; // a start only; corrected exactly below
    while x * x > v { x -= 1 }
    while (x + 1) * (x + 1) <= v { x += 1 }
    x
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cover_follows_sundqvist() {
        let qs = 10_000_000; // 10 g/kg in ppb
        assert_eq!(cloud_cover_permille(9_400_000, 0, qs, 950, 10_000), 0);
        assert_eq!(cloud_cover_permille(9_500_000, 0, qs, 950, 10_000), 0);
        assert_eq!(cloud_cover_permille(10_000_000, 0, qs, 950, 10_000), 1_000);
        assert_eq!(cloud_cover_permille(5_000_000, 20_000, qs, 950, 10_000), 1_000, "resolved cloud");
        // RH 0.975: 1 − √0.5 = 0.293.
        assert_eq!(cloud_cover_permille(9_750_000, 0, qs, 950, 10_000), 293);
        // Monotone in RH.
        let mut last = 0;
        for q in (9_500_000..=10_000_000).step_by(10_000) {
            let c = cloud_cover_permille(q, 0, qs, 950, 10_000);
            assert!(c >= last);
            last = c;
        }
    }
}

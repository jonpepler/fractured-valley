//! Mould you can see: the VTT mould index on wood and litter, and the
//! spoilage count on food, turned into colonies on a cell's faces.
//!
//! The mould index M (0 none … 6 heavy, full cover) follows Hukka &
//! Viitanen 1999 (Wood Sci. Technol. 33:475) as restated and updated by
//! Ojanen et al. 2010 (ASHRAE Buildings XI; decomposition note §6, checked):
//!
//!   dM/dt [per day] = k1·k2 / (7·exp(−0.68 ln T − 13.9 ln RH + 66.02))
//!
//! growing only while RH > RH_crit(T), with k2 = max(1 − exp(2.3(M − M_max)), 0),
//! M_max = 1 + 7x − 2x², x = (RH_crit − RH)/(RH_crit − 100), and k1 = 1 below
//! M = 1, 2 above (pine sapwood, the "very sensitive" class). Dry spells take
//! M back by 0.016 a day. The rate table is built once with libm; each step
//! is integer.
//!
//! The surface RH of wet wood or litter is read from its moisture through
//! the wood sorption isotherm inverted (above fibre saturation, ~30 % of dry
//! mass, the surface air is saturated; 20 % ≈ 88 %, 15 % ≈ 77 %, 10 % ≈
//! 55 %, USDA Wood Handbook FPL-GTR-190 ch. 4 EMC table) [approx].

use crate::kin::ONE;
use fv_core::cell::Cell;
use fv_core::units::Temperature;
use std::sync::OnceLock;

/// M in 1/256 units: 6 × 256 at most.
pub const M_UNIT: i32 = 256;
pub const M_MAX: i32 = 6 * M_UNIT;

/// Surface RH (per mille) of wood or litter from its moisture (water per
/// dry mass, per mille).
pub fn surface_rh(mc_permille: i64) -> i64 {
    let pts: [(i64, i64); 6] = [(0, 0), (50, 250), (100, 550), (150, 770), (200, 880), (300, 1_000)];
    let m = mc_permille.max(0);
    for k in 1..pts.len() {
        let (x0, y0) = pts[k - 1];
        let (x1, y1) = pts[k];
        if m <= x1 { return y0 + (y1 - y0) * (m - x0) / (x1 - x0) }
    }
    1_000
}

pub fn rh_crit_permille(t_c: f64) -> f64 {
    if t_c > 20.0 { 800.0 } else { 10.0 * (-0.00267 * t_c * t_c * t_c + 0.160 * t_c * t_c - 3.13 * t_c + 100.0) }
}

struct Table {
    /// Growth rate before k1·k2, M-units per day × 2¹⁶, by whole °C 0..=50
    /// and RH per cent 0..=100 (zero at or below RH_crit).
    rate: Vec<i64>,
    /// M_max × 256 by the same index.
    m_max: Vec<i32>,
}

fn table() -> &'static Table {
    static T: OnceLock<Table> = OnceLock::new();
    T.get_or_init(|| {
        let mut rate = vec![0; 51 * 101];
        let mut m_max = vec![0; 51 * 101];
        for tc in 0..=50 {
            for rh in 0..=100 {
                let (t, r) = (tc as f64, rh as f64);
                let crit = rh_crit_permille(t) / 10.0;
                let i = tc * 101 + rh;
                if tc == 0 || r <= crit { continue }
                let weeks = libm::exp(-0.68 * libm::log(t) - 13.9 * libm::log(r) + 66.02);
                rate[i] = (1.0 / (7.0 * weeks) * M_UNIT as f64 * ONE as f64).round() as i64;
                let x = (crit - r) / (crit - 100.0);
                m_max[i] = ((1.0 + 7.0 * x - 2.0 * x * x).clamp(0.0, 6.0) * M_UNIT as f64).round() as i32;
            }
        }
        Table { rate, m_max }
    })
}

/// k2 = max(1 − exp(2.3(M − M_max)), 0), Q16, by (M − M_max) in 1/256
/// (a small table: the exponent matters only within ~3 units of M_max).
fn k2(m: i32, m_max: i32) -> i64 {
    static K: OnceLock<Vec<i64>> = OnceLock::new();
    let k = K.get_or_init(|| (0..=4 * M_UNIT).map(|d| {
        let x = -(d as f64) / M_UNIT as f64;
        ((1.0 - libm::exp(2.3 * x)).max(0.0) * ONE as f64).round() as i64
    }).collect());
    let d = m_max - m;
    if d <= 0 { return 0 }
    k[(d as usize).min(k.len() - 1)]
}

/// Steps the index `m` over `dt` ms at surface temperature `t` and moisture
/// `mc` (per mille of dry mass); `acc` carries the remainder.
pub fn step(m: i32, t: Temperature, mc_permille: i64, dt: i64, acc: &mut u32) -> i32 {
    let tc = (t.0 - 273_150).div_euclid(1_000);
    let rh = surface_rh(mc_permille) / 10;
    let tb = table();
    let growing = (1..=50).contains(&tc) && tb.rate[(tc * 101 + rh) as usize] > 0;
    let per_day: i128 = if growing {
        let i = (tc * 101 + rh) as usize;
        let k1 = if m < M_UNIT { ONE } else { 2 * ONE };
        tb.rate[i] as i128 * k1 as i128 / ONE as i128 * k2(m, tb.m_max[i]) as i128 / ONE as i128
    } else {
        // Dry (or frozen) spell: −0.016 a day.
        -(16 * M_UNIT as i128 * ONE as i128 / 1_000)
    };
    let den = crate::kin::DAY_MS as i128 * ONE as i128;
    // Growth and dry-spell loss carry separate signs: carry works on
    // magnitudes, so a loss uses no carry (−0.016 a day is coarse anyway).
    let d = if per_day >= 0 { crate::kin::carry(per_day * dt as i128, den, acc) } else { *acc = 0; (per_day * dt as i128) / den };
    (m as i128 + d).clamp(0, M_MAX as i128) as i32
}

/// Share of a face covered, 0–255, from the index (Ojanen et al. 2010
/// Table 1: 3 visible < 10 %, 4 10–50 %, 5 > 50 %, 6 ~100 %).
pub fn coverage(m: i32) -> u8 {
    let pts: [(i32, i32); 6] = [(0, 0), (2 * M_UNIT, 0), (3 * M_UNIT, 20), (4 * M_UNIT, 76), (5 * M_UNIT, 170), (6 * M_UNIT, 250)];
    for k in 1..pts.len() {
        let (x0, y0) = pts[k - 1];
        let (x1, y1) = pts[k];
        if m <= x1 { return (y0 + (y1 - y0) * (m - x0) / (x1 - x0).max(1)) as u8 }
    }
    250
}

/// Moisture of a cell's solid, per mille of dry mass.
pub fn moisture(c: &Cell) -> i64 {
    let dry = c.solid_mass().0;
    if dry <= 0 { return 0 }
    (c.water.0 as i128 * 1_000 / dry as i128) as i64
}

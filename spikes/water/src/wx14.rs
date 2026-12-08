//! Work order 14: reporting helpers. Everything here reads the model state
//! or the generator's samples and never changes the model, so it may use
//! floating point.
//!
//! - `gen_word`: a version word for the terrain and water a run starts
//!   from. fv-core's generator has no version number of its own, so the
//!   word is a hash (FNV-1a, 64 bit) of exactly what the run samples: every
//!   ground height and water depth of the lattice, in order. Any change to
//!   the generator that reaches the run (brief 19's drainage-first terrain,
//!   say) changes the word; one that doesn't reach it leaves it alone.
//! - `dump_s`: the per-cell fields the statistical cloud scheme's width is
//!   fitted from (`spikes/water/scripts/fit_sgs.py`), from the 102.4 m
//!   reference in the cumulus hour before rain.

use crate::air3d::Air;
use crate::moist3d::{Moist, CPD, CV, CW, L0, LF, RV};
use std::io::Write;

/// FNV-1a over the lattice's ground and water, as 16 hex digits.
pub fn gen_word(ground: &[i64], water: &[i64]) -> String {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for v in ground.iter().chain(water) {
        for b in v.to_le_bytes() { h ^= b as u64; h = h.wrapping_mul(0x0100_0000_01b3) }
    }
    format!("{h:016x}")
}

/// The saturation deficit's linear form for cell i, ppb of dry air:
/// s_l = (q_v − q_s(T)) + γ·q_c, with γ = 1 + L²q_s/(c_p R_v T²) as in the
/// saturation adjustment (`Moist::micro_skip`), so that the all-or-nothing
/// adjustment's equilibrium cloud is max(s_l, 0)/γ. Also q_s (ppb), γ (‰)
/// and θ_v (mK, with condensate loading).
pub fn s_of(a: &Air, mo: &Moist, i: usize) -> (i64, i64, i64, i64) {
    let k = i % a.nz;
    let md = a.m[i] as i128;
    let (t, f) = mo.temp(a, i);
    let qs = mo.qsat(t, k, f) as i128;
    let l = L0 as i128 - (CW - CV) as i128 * t as i128 / 1_000 + LF as i128 * f as i128 / 1_000;
    let gamma = 1_000 + l * l * qs / (CPD as i128 * RV as i128 * t as i128 * t as i128);
    let qv = a.q[i] as i128 * 1_000_000_000 / md;
    let qc = a.qc[i] as i128 * 1_000_000_000 / md;
    let qr = a.qr[i] as i128 * 1_000_000_000 / md;
    let s = qv - qs + gamma * qc / 1_000;
    let th = t as i128 * CPD as i128 * 1_000 / a.cpi[k] as i128;
    let thv = th + th * (608 * qv / 1_000 - qc - qr) / 1_000_000_000;
    (s as i64, qs as i64, gamma as i64, thv as i64)
}

/// Writes every cell's (s_l, q_s, γ, θ_v) as four i32 (little-endian),
/// cell order (column-major, level fastest), i32::MIN for solid cells, after
/// a header line `s1 nx ny nz t_ms`.
pub fn dump_s(a: &Air, mo: &Moist, t_ms: i64, path: &str) {
    let mut out = Vec::with_capacity(a.m.len() * 16 + 64);
    out.extend(format!("s1 {} {} {} {t_ms}\n", a.nx, a.ny, a.nz).as_bytes());
    for i in 0..a.m.len() {
        let v = if a.solid[i] || a.m[i] == 0 { [i32::MIN; 4] } else {
            let (s, qs, g, thv) = s_of(a, mo, i);
            [s as i32, qs as i32, g as i32, thv as i32]
        };
        for x in v { out.extend(x.to_le_bytes()) }
    }
    std::fs::File::create(path).unwrap().write_all(&out).unwrap();
}

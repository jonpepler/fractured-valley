//! Daily light at plant cells on the growth clock (design note §3.3, plan B).
//!
//! For each cell and each of the day's beams ([`crate::calendar::beams`]),
//! march from the cell towards the light and attenuate by what lies in the
//! way, with the engine's own optics: a permeable cell's solid blades
//! attenuate by κ = σ·share/4 per metre (fv-core `rad::band_kappa`), an
//! opaque cell stops the beam. The cell itself then absorbs its share.
//!
//! This is a second evaluation of light from the same matter, like a cache;
//! it must stay within the gate of the engine's own field (ruling R2).

use crate::calendar::{Beam, ONE};
use fv_core::cell::Cell;
use fv_core::rad::absorb_table;
use fv_core::substance::*;
use fv_core::units::Fraction;
use fv_core::world::World;

/// A permeable cell's attenuation, Q16 per metre: the engine's κ for solids.
pub fn kappa(c: &Cell, subs: &[Substance]) -> i64 {
    let sub = &subs[c.substance as usize];
    let share = c.solid_share(subs).0 as i64;
    sub.surface_per_volume * share / Fraction::ONE.0 as i64 * ONE / 4
}

/// The share of visible light a substance's solid absorbs (not scattered),
/// out of 1000: one minus the mean of its R, G, B albedos.
pub fn absorptance_permille(s: &Substance) -> i64 {
    let a = &s.optics.albedo;
    let mean = (a[1].0 as u128 + a[2].0 as u128 + a[3].0 as u128) / 3;
    1_000 - (mean * 1_000 / Fraction::ONE.0 as u128) as i64
}

/// e^(−τ) out of 2³², τ in Q16.
fn transmit(tau_q16: i64) -> u64 {
    let i = (tau_q16 >> 8).clamp(0, 4095) as usize;
    Fraction::ONE.0 - absorb_table()[i]
}

/// Step along a ray, in Q16 cells.
const STEP: i64 = ONE / 2;
/// Step length in metres × Q16, for a 10 cm cell: 0.05 m.
const STEP_M_Q16: i64 = CELL_MM * ONE / 2 / 1_000;

/// The fraction of a beam along `dir` (towards the light) that reaches cell
/// `p` from outside it, out of 2³². Rays leaving the box are unshaded.
pub fn reach(w: &World, p: [usize; 3], dir: [i64; 3]) -> u64 {
    let subs = &w.subs;
    let len = (dir[0].abs()).max(dir[1].abs()).max(dir[2].abs());
    if len == 0 { return 0 }
    // Normalise so the largest component moves STEP a step.
    let d = [dir[0] * STEP / len, dir[1] * STEP / len, dir[2] * STEP / len];
    // Metres per step along the ray: STEP_M · |dir| / max component.
    let norm = crate::calendar::isqrt(dir[0] * dir[0] + dir[1] * dir[1] + dir[2] * dir[2]);
    let step_m = STEP_M_Q16 * norm / len;
    let mut pos = [p[0] as i64 * ONE + ONE / 2, p[1] as i64 * ONE + ONE / 2, p[2] as i64 * ONE + ONE / 2];
    let start = [p[0] as i64, p[1] as i64, p[2] as i64];
    let mut tau = 0i64;
    loop {
        for k in 0..3 { pos[k] += d[k] }
        let c = [pos[0].div_euclid(ONE), pos[1].div_euclid(ONE), pos[2].div_euclid(ONE)];
        if c == start { continue }
        if !w.inside(c[0], c[1], c[2]) { break }
        let cell = w.get(c[0] as usize, c[1] as usize, c[2] as usize);
        if cell.substance == NONE && cell.water.0 == 0 { continue }
        if cell.opaque(subs) { return 0 }
        tau += kappa(cell, subs) * step_m / ONE;
        if tau >= 4096 << 8 { return 0 }
    }
    transmit(tau)
}

/// PAR energy (J) cell `p` absorbs over the day from `beams`.
pub fn absorbed_j(w: &World, p: [usize; 3], beams: &[Beam]) -> i64 {
    let subs = &w.subs;
    let c = w.get(p[0], p[1], p[2]);
    let s = &subs[c.substance as usize];
    if c.substance == NONE { return 0 }
    let area_m2_q16 = CELL_MM * CELL_MM * ONE / 1_000_000; // a face, m², Q16
    let ab = absorptance_permille(s);
    let mut total = 0i64;
    for b in beams {
        let r = reach(w, p, b.dir);
        if r == 0 { continue }
        let (ax, ay, az) = (b.dir[0].abs(), b.dir[1].abs(), b.dir[2].abs());
        let norm = crate::calendar::isqrt(b.dir[0] * b.dir[0] + b.dir[1] * b.dir[1] + b.dir[2] * b.dir[2]).max(1);
        // A cube's cross-section seen along the beam: (|dx|+|dy|+|dz|)·a².
        let proj_q16 = area_m2_q16 * (ax + ay + az) / norm;
        let intercept = if c.opaque(subs) {
            // An opaque cell catches light on its faces towards the beam: it
            // can only be reached through open faces, which `reach` checked
            // along the ray; take the top face's share (most plant cells
            // that are opaque are soil under a gap, lit from above).
            (area_m2_q16 * az / norm) as i128 * Fraction::ONE.0 as i128
        } else {
            // Mean path through the cube along the beam: V / cross-section.
            let path_m_q16 = (CELL_MM * ONE / 1_000) * norm / (ax + ay + az).max(1);
            let tau = kappa(c, subs) * path_m_q16 / ONE;
            proj_q16 as i128 * (Fraction::ONE.0 - transmit(tau)) as i128
        };
        // J = (J/m²) × m² × reach × intercepted × absorptance.
        let e = b.j_per_m2 as i128 * intercept / ONE as i128 / Fraction::ONE.0 as i128;
        total += (e * r as i128 / Fraction::ONE.0 as i128 * ab as i128 / 1_000) as i64;
    }
    total
}

//! Sharing soil water between plants by demand, not by who steps first.
//!
//! Grass columns and trees draw on the same soil cells (grass in its top
//! [`crate::grass::ROOT_CELLS`], trees through their whole water zone).
//! Before a growth step the flora asks each user how much water it wants
//! from each cell ([`spread`]), and [`share`] gives each an allowance per
//! cell: the cell's water above wilting, split in proportion to the
//! wants. Where the cell is short, each gets the same share of its want;
//! where it holds plenty, each may take more than it asked for (the wants
//! are estimates made before the step). A user takes only what it needs and
//! at most its allowance from each cell ([`Allot::take`]), so what anyone
//! gets doesn't depend on the order columns and trees are stepped.

use crate::ground::Key;
use fv_core::world::World;
use std::collections::HashMap;

/// Water a cell holds above the wilting point, µg.
pub fn above_wilting(w: &World, p: [usize; 3]) -> i64 {
    let c = w.get(p[0], p[1], p[2]);
    (c.water.0 - c.water_capacity(&w.subs).0 * crate::grass::WILT_PERMILLE / 1_000).max(0)
}

/// One user's allowance for a step: µg it may still take from each cell
/// (by world index). Cells it has no allowance for give nothing.
#[derive(Clone, Debug)]
pub struct Allot {
    pub cap: HashMap<usize, i64>,
    /// Trees: the relative extractable water of its root zone before anyone
    /// drew on it, per mille ([`extractable_permille`]).
    pub rew: i64,
}

impl Default for Allot { fn default() -> Allot { Allot { cap: HashMap::new(), rew: 1_000 } } }

/// Relative extractable water of `zone`, per mille: what it holds above
/// wilting against what it would hold at field capacity (Granier et al.
/// 1999, *Ecol. Model.* 116:269–283). 0 only if all of it is at wilting.
pub fn extractable_permille(w: &World, zone: &[[usize; 3]]) -> i64 {
    let (mut have, mut full) = (0i64, 0i64);
    for &p in zone {
        have += above_wilting(w, p);
        let cap = w.get(p[0], p[1], p[2]).water_capacity(&w.subs).0;
        full += cap * (crate::grass::FIELD_PERMILLE - crate::grass::WILT_PERMILLE) / 1_000;
    }
    if full <= 0 { return 0 }
    // 0 only where every cell is at wilting.
    (have as i128 * 1_000 / full as i128).clamp((have > 0) as i128, 1_000) as i64
}

impl Allot {
    /// What it could take from `p` now: its allowance, but never below wilting.
    pub fn room(&self, w: &World, p: [usize; 3]) -> i64 {
        let left = self.cap.get(&w.key(p[0], p[1], p[2])).copied().unwrap_or(0);
        left.min(above_wilting(w, p))
    }
    /// Takes up to `m` µg from `p` within its allowance; returns what it got.
    pub fn take(&mut self, w: &mut World, p: [usize; 3], m: i64) -> i64 {
        let t = self.room(w, p).min(m).max(0);
        if t > 0 {
            w.get_mut(p[0], p[1], p[2]).water.0 -= t;
            if let Some(c) = self.cap.get_mut(&w.key(p[0], p[1], p[2])) { *c -= t }
        }
        t
    }
}

/// A user's want of `demand` µg spread over `cells` in proportion to the
/// water each holds above wilting (none where there is none).
pub fn spread(w: &World, cells: &[[usize; 3]], demand: i64) -> Vec<([usize; 3], i64)> {
    if demand <= 0 { return Vec::new() }
    let have: Vec<i64> = cells.iter().map(|&p| above_wilting(w, p)).collect();
    let total: i64 = have.iter().sum();
    if total <= 0 { return Vec::new() }
    let d = demand.min(total) as i128;
    cells.iter().zip(&have).filter(|(_, &h)| h > 0).map(|(&p, &h)| (p, (d * h as i128 / total as i128) as i64)).collect()
}

/// Allowances for every user from their wants (cell, µg): each gets the
/// cell's water above wilting × its want ÷ all the wants there (rounded
/// down, so the allowances never add up to more than the cell holds).
pub fn share(w: &World, wants: &[Vec<([usize; 3], i64)>]) -> Vec<Allot> {
    let mut asked: HashMap<usize, (i64, [usize; 3])> = HashMap::new();
    for user in wants { for &(p, d) in user { asked.entry(w.key(p[0], p[1], p[2])).or_insert((0, p)).0 += d } }
    let have: HashMap<usize, i64> = asked.iter().map(|(&i, &(_, p))| (i, above_wilting(w, p))).collect();
    wants.iter().map(|user| {
        let mut a = Allot::default();
        for &(p, d) in user {
            let i = w.key(p[0], p[1], p[2]);
            let (all, h) = (asked[&i].0, have[&i]);
            let got = (d as i128 * h as i128 / all.max(1) as i128) as i64;
            *a.cap.entry(i).or_insert(0) += got;
        }
        a
    }).collect()
}

/// Δ/(Δ + γ), per mille, every 5 °C from −10 °C to 45 °C: the slope of the
/// saturation vapour pressure curve (FAO-56 eq. 13) against γ = 0.0665
/// kPa/°C (FAO-56 eq. 8 at 100 kPa).
const SLOPE_SHARE: [i64; 12] = [254, 325, 401, 478, 553, 623, 685, 739, 785, 824, 855, 881];
fn slope_share_permille(mc: i64) -> i64 {
    let x = (mc + 10_000).clamp(0, 55_000);
    let k = (x / 5_000).min(10) as usize;
    SLOPE_SHARE[k] + (SLOPE_SHARE[k + 1] - SLOPE_SHARE[k]) * (x - k as i64 * 5_000) / 5_000
}

/// The most water a day's weather can draw from a cell's face of ground
/// under green plants, µg: Makkink's reference evapotranspiration, 0.65 ·
/// Δ/(Δ + γ) · R_s / λ (de Bruin 1987), λ = 2.45 MJ/kg. The same for grass
/// and trees: however fast they grow, the sun can't dry out more.
pub fn potential_ug(global_j: i64, air_mc: i64) -> i64 {
    // J/m² ÷ 100 (a cell's face is 1/100 m²) ÷ 2.45 J/mg × 1 000 µg/mg.
    global_j / 100 * 1_000 / 245 * 100 * 65 / 100 * slope_share_permille(air_mc) / 1_000
}

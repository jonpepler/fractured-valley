//! Sharing soil water between plants by demand, not by who steps first.
//!
//! Grass columns and trees draw on the same soil cells (grass in its top
//! [`crate::grass::ROOT_CELLS`], trees through their whole water zone).
//! Before a growth step the flora asks each user how much water it wants
//! from each cell ([`spread`]), and [`share`] gives each an allowance per
//! cell: the water it could draw from the cell, split in proportion to the
//! wants. Where the cell is short, each gets the same share of its want;
//! where it holds plenty, each may take more than it asked for (the wants
//! are estimates made before the step). A user takes only what it needs and
//! at most its allowance from each cell ([`Allot::take`]), so what anyone
//! gets doesn't depend on the order columns and trees are stepped.

use crate::ground::Key;
use fv_core::substance::CELL_MM;
use fv_core::world::World;
use rustc_hash::FxHashMap as HashMap;

/// Water a cell holds above what a user can draw it down to (`wilt`, per
/// mille of its pore room), µg.
pub fn above(w: &World, p: [usize; 3], wilt: i64) -> i64 {
    let c = w.get(p[0], p[1], p[2]);
    (c.water.0 - c.water_capacity(&w.subs).0 * wilt / 1_000).max(0)
}
/// The same for grass ([`crate::grass::WILT_PERMILLE`]).
pub fn above_wilting(w: &World, p: [usize; 3]) -> i64 { above(w, p, crate::grass::WILT_PERMILLE) }

/// What a user wants from the soil in a step: µg from each cell, and how far
/// down it can draw a cell ([`above`]).
#[derive(Clone, Debug, Default)]
pub struct Want { pub cells: Vec<([usize; 3], i64)>, pub wilt: i64 }

/// One user's allowance for a step: µg it may still take from each cell
/// (by world index). Cells it has no allowance for give nothing.
#[derive(Clone, Debug)]
pub struct Allot {
    pub cap: HashMap<usize, i64>,
    /// How far down it can draw a cell ([`above`]).
    pub wilt: i64,
    /// Trees: how far their stomata stood open before anyone drew on the
    /// root zone, per mille ([`open_permille`]).
    pub open: i64,
}

impl Default for Allot { fn default() -> Allot { Allot { cap: HashMap::default(), wilt: crate::grass::WILT_PERMILLE, open: 1_000 } } }

/// How far a tree's stomata stand open, per mille, by the water in its root
/// `zone`: fully with `start` per mille of the pore room full or more, shut at
/// `wilt`, and in proportion between (Granier et al. 1999, *Ecol. Model.*
/// 116:269–283). 0 only if every cell is at `wilt`.
pub fn open_permille(w: &World, zone: &[[usize; 3]], start: i64, wilt: i64) -> i64 {
    let (mut have, mut full) = (0i64, 0i64);
    for &p in zone {
        have += above(w, p, wilt);
        full += w.get(p[0], p[1], p[2]).water_capacity(&w.subs).0 * (start - wilt) / 1_000;
    }
    if full <= 0 { return 0 }
    (have as i128 * 1_000 / full as i128).clamp((have > 0) as i128, 1_000) as i64
}

impl Allot {
    /// What it could take from `p` now: its allowance, but never below its own limit.
    pub fn room(&self, w: &World, p: [usize; 3]) -> i64 {
        let left = self.cap.get(&w.key(p[0], p[1], p[2])).copied().unwrap_or(0);
        left.min(above(w, p, self.wilt))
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
/// water each holds above `wilt` (none where there is none).
pub fn spread(w: &World, cells: &[[usize; 3]], demand: i64, wilt: i64) -> Vec<([usize; 3], i64)> {
    if demand <= 0 { return Vec::new() }
    let have: Vec<i64> = cells.iter().map(|&p| above(w, p, wilt)).collect();
    let total: i64 = have.iter().sum();
    if total <= 0 { return Vec::new() }
    let d = demand.min(total) as i128;
    cells.iter().zip(&have).filter(|(_, &h)| h > 0).map(|(&p, &h)| (p, (d * h as i128 / total as i128) as i64)).collect()
}

/// Allowances for every user from their wants: each gets the water in the
/// cell it could draw × its want ÷ all the wants there (rounded down, so the
/// allowances never add up to more than the hardiest user could draw).
pub fn share(w: &World, wants: &[Want]) -> Vec<Allot> {
    let mut asked: HashMap<usize, i64> = HashMap::default();
    for user in wants { for &(p, d) in &user.cells { *asked.entry(w.key(p[0], p[1], p[2])).or_insert(0) += d } }
    wants.iter().map(|user| {
        let mut a = Allot { wilt: user.wilt, ..Allot::default() };
        for &(p, d) in &user.cells {
            let i = w.key(p[0], p[1], p[2]);
            let got = (d as i128 * above(w, p, user.wilt) as i128 / asked[&i].max(1) as i128) as i64;
            *a.cap.entry(i).or_insert(0) += got;
        }
        a
    }).collect()
}

/// Wind at 2 m where none is measured, mm/s: FAO-56's own "temporary
/// estimate", 2 m/s. Lyneham's record has no wind.
pub const WIND_MM_S: i64 = 2_000;

/// Sunlight on level ground above the air in a day, J/m² (FAO-56 R_a): the
/// solar constant, 0.0820 MJ/m² a minute, × the Earth's distance (eq. 23) ×
/// the mean height of the sun. `up(h)`: the sine of its height, Q16, at `h`
/// 1024ths of a turn.
pub fn above_air_j(doy: u32, up: impl Fn(i64) -> i64) -> i64 {
    let (cos, _) = fv_core::rad::trig_q16();
    let near = 1_000_000 + 33_000 * cos[(doy as usize + 1) * 1024 / 365 % 1024] / (1 << 16); // millionths
    let high = (0..64).map(|k| up(k * 16).max(0)).sum::<i64>() / 64;
    (118_080_000i128 * near as i128 / 1_000_000 * high as i128 >> 16) as i64
}

/// The most water a day's weather can draw from ground under green plants, µm:
/// FAO-56's Penman-Monteith reference evapotranspiration for grass (Allen et
/// al. 1998, eq. 6, with eqs. 11 to 13, 37 to 40 and 42), at sea level.
/// `ra_j`: [`above_air_j`]; `wind_mm_s`: at 2 m. The vapour in the air is the
/// day's humidity × saturation at its mean temperature, as
/// `fv_weather::lyneham::humidity_permille` gives it.
pub fn reference_um(d: &fv_weather::Day, ra_j: i64, wind_mm_s: i64) -> i64 {
    use fv_weather::lyneham::saturation_mpa as sat;
    const PSYCHRO: i64 = 67_365; // γ, mPa/°C: 0.665e-3 × 101.3 kPa
    let wind = wind_mm_s.max(500) as i128; // FAO-56's floor
    // Slope of the saturation curve at the mean temperature, mPa/°C.
    let k = (d.air_mc + 237_300) as i128;
    let slope = sat(d.air_mc) as i128 * 4_098 * 1_000_000 / (k * k);
    let ea = sat(d.air_mc) * d.rel_humidity_permille / 1_000;
    let dry = ((sat(d.min_mc) + sat(d.max_mc)) / 2 - ea).max(0) as i128; // e_s − e_a, mPa
    // Net radiation, J/m²: 77 % of the sunshine, less what the ground gives
    // back to the sky. The sky's clearness is the sunshine over a clear day's
    // (0.75 R_a), from 0.33 (dense cloud) to 1.
    let clear = if ra_j > 0 { (d.global_j as i128 * 4_000 / 3 / ra_j as i128).clamp(330, 1_000) as i64 } else { 1_000 };
    let t4 = |mc: i64| { let t = (mc + 273_160) as i128; t * t * t * t };
    let black = (t4(d.min_mc) + t4(d.max_mc)) / 2 * 4_903 / 1_000_000_000_000_000_000;
    let lost = black * (340_000 - 140 * crate::calendar::isqrt(ea) as i128) / 1_000_000 * (1_350 * clear as i128 / 1_000 - 350) / 1_000;
    let net = d.global_j as i128 * 77 / 100 - lost;
    // 0.408 mm a MJ; 900 / (T + 273) × u₂ × (e_s − e_a in kPa) mm.
    let sun = slope * net * 408 / 1_000_000;
    let air = PSYCHRO as i128 * 900 * wind * dry / ((d.air_mc + 273_000) as i128 * 1_000);
    ((sun + air) / (slope + PSYCHRO as i128 * (1_000_000 + 340 * wind) / 1_000_000)).max(0) as i64
}

/// [`reference_um`] for a cell's face of ground, µg. The same for grass and
/// trees: however fast they grow, the weather can't dry out more.
pub fn potential_ug(reference_um: i64) -> i64 { reference_um * (CELL_MM * CELL_MM) }

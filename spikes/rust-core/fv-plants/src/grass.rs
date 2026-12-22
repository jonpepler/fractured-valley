//! Grass and the soil water it lives on, per column, on the growth clock.
//!
//! Grass is a cell population, not organisms (design note §2.3): a GRASS
//! cell on top of a soil column grows from the PAR it absorbs, limited by the
//! soil water above wilting and by temperature, puts half its growth into
//! roots (organic matter in the top soil cell), browns off in the cold and
//! regrows from its roots in spring, and spreads to bare neighbours.
//!
//! Sources (ecophysiology.md): LUE 2.5 g DM per MJ APAR for C3 grass;
//! transpiration ratio ~500 g water per g DM (Briggs & Shantz 1914);
//! root:shoot ~1 (Mokany 2006); temperate pasture growth 5–10 g/m²/day in
//! spring (here: up to ~0.1 g per 10 cm cell per day).

use crate::book::*;
use crate::calendar;
use fv_core::cell::*;
use fv_core::substance::*;
use fv_core::world::World;

/// Soil cells under a column that roots and water reach.
pub const ROOT_CELLS: usize = 4;
/// Water retained against drainage, out of 1000 of a cell's pore room (field capacity).
pub const FIELD_PERMILLE: i64 = 700;
/// Water plants can't pull out, out of 1000 of pore room (wilting point).
pub const WILT_PERMILLE: i64 = 300;
/// Dry matter per J of absorbed PAR, µg/J (= g/MJ), ×10.
pub const LUE_X10: i64 = 25;
/// Grams of water transpired per gram of dry matter.
pub const TRANSPIRATION_RATIO: i64 = 500;
/// Share of growth going to roots, per mille.
pub const ROOT_PERMILLE: i64 = 500;
/// Water held by live grass, per mille of its dry mass.
pub const LIVE_MOISTURE: i64 = 1_200;
/// Water dead grass keeps (air-dry), per mille of its dry mass.
pub const DEAD_MOISTURE: i64 = 150;
/// Bare soil evaporation, µm of water per day at 10 °C and up.
pub const SOIL_EVAP_UM: i64 = 700;
/// Standing dead grass falling to the ground as litter, per 100 000 a day.
pub const LITTER_FALL_PER_100K: i64 = 1_500;
/// Fine roots dying into litter, per 100 000 a day (~1/yr, ecophysiology.md §7).
pub const ROOT_TURNOVER_PER_100K: i64 = 274;
/// Litter decaying, per 100 000 a day (Olson k ≈ 1/yr for grass litter).
///
/// **Labelled stand-in for WO22's decomposers**: until rot exists, litter
/// is respired at this rate so it doesn't pile up for ever.
pub const LITTER_DECAY_PER_100K: i64 = 274;
/// Root reserve moved up to start regrowth in spring, µg per day.
pub const REGROW_UG_PER_DAY: i64 = 150_000;
/// A grass cell holding less than this, all dead, falls entirely to litter
/// and becomes air (no wisps of a few milligrams left standing).
pub const MIN_SHOOT_UG: i64 = 50_000;

/// Temperature response, per mille: none below 3 °C, full at 15–25 °C, none at 35 °C.
pub fn f_temp(mc: i64) -> i64 {
    if mc <= 3_000 { 0 } else if mc < 15_000 { (mc - 3_000) * 1_000 / 12_000 } else if mc <= 25_000 { 1_000 } else if mc < 35_000 { (35_000 - mc) * 1_000 / 10_000 } else { 0 }
}

/// A soil column: where its top is, how many soil cells roots reach.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Column {
    pub x: u16,
    pub y: u16,
    /// The highest solid, non-plant cell.
    pub top: u16,
    /// SOIL cells from the top down that hold water for plants (0: rock).
    pub soil: u8,
    /// Live share of the grass on top, out of 1000 (not conserved: the
    /// matter is in the cell; this says how much of it is alive).
    pub live: u16,
    /// PAR the grass cell absorbs per day, J (refreshed by the light pass).
    pub par_j: i64,
    /// Of the top soil cell's organic matter, how much the flora counts as
    /// live grass roots and as litter, µg (the matter is the cell's; these
    /// say what it is).
    pub roots: i64,
    pub litter: i64,
}

impl Column {
    pub fn grass_at(&self) -> [usize; 3] { [self.x as usize, self.y as usize, self.top as usize + 1] }
    pub fn soil_at(&self, k: usize) -> [usize; 3] { [self.x as usize, self.y as usize, self.top as usize - k] }
    pub fn has_grass(&self, w: &World) -> bool {
        let g = self.grass_at();
        g[2] < w.nz && w.get(g[0], g[1], g[2]).substance == GRASS
    }
    /// The cells a day's step touches: the grass cell (if inside) and the soil.
    pub fn cells(&self, w: &World) -> Vec<[usize; 3]> {
        let mut v: Vec<[usize; 3]> = (0..self.soil as usize).map(|k| self.soil_at(k)).collect();
        if self.grass_at()[2] < w.nz { v.push(self.grass_at()) }
        v
    }
}

pub fn is_plant(s: u8) -> bool { s == GRASS || s == LEAVES || s == WOOD }

/// Finds the soil columns of a world.
pub fn columns(w: &World) -> Vec<Column> {
    let mut out = Vec::new();
    for y in 0..w.ny { for x in 0..w.nx {
        let mut z = w.nz;
        while z > 0 {
            let c = w.get(x, y, z - 1);
            if c.substance != NONE && !is_plant(c.substance) { break }
            z -= 1;
        }
        if z == 0 { continue }
        let top = z - 1;
        let mut soil = 0;
        while soil < ROOT_CELLS && top >= soil && w.get(x, y, top - soil).substance == SOIL { soil += 1 }
        let live = if top + 1 < w.nz && w.get(x, y, top + 1).substance == GRASS { 1_000 } else { 0 };
        let roots = if live > 0 && soil > 0 {
            // The soil already holds organic matter; count a root mass equal to
            // the shoot's (root:shoot ~1) as long as the cell has it to spare.
            let sh = w.get(x, y, top + 1).solid_mass().0;
            let s = w.get(x, y, top);
            let base = crate::book::tissue_parts(&w.subs, SOIL, s.solid_mass().0);
            sh.min((s.solid[VOLATILE].0 - base[VOLATILE]).max(0) * 1_000 / 760).max(0)
        } else { 0 };
        out.push(Column { x: x as u16, y: y as u16, top: top as u16, soil: soil as u8, live, par_j: 0, roots, litter: 0 });
    }}
    out
}

fn room(c: &Cell, subs: &[Substance], permille: i64) -> i64 { c.water_capacity(subs).0 * permille / 1_000 }

/// Plant-available water in a column's root cells, µg.
pub fn available_water(w: &World, col: &Column, cells: usize) -> i64 {
    let subs = &w.subs;
    (0..(col.soil as usize).min(cells)).map(|k| { let p = col.soil_at(k); let c = w.get(p[0], p[1], p[2]); (c.water.0 - room(c, subs, WILT_PERMILLE)).max(0) }).sum()
}

/// Takes `m` µg of water out of the root cells, top first, never below wilting.
fn take_water(w: &mut World, col: &Column, cells: usize, mut m: i64) -> i64 {
    let mut got = 0;
    for k in 0..(col.soil as usize).min(cells) {
        if m <= 0 { break }
        let p = col.soil_at(k);
        let subs = w.subs.clone();
        let c = w.get_mut(p[0], p[1], p[2]);
        let t = (c.water.0 - room(c, &subs, WILT_PERMILLE)).max(0).min(m);
        c.water.0 -= t;
        m -= t;
        got += t;
    }
    got
}

/// Rain on a column: fills cells to field capacity from the top down; what
/// passes the last root cell drains away. Returns the flows (rain in,
/// drainage out, both to the climate store).
pub fn rain(w: &mut World, col: &Column, um: i64) -> Flows {
    // 1 µm on a 10 cm column is 10 mg.
    let face_mm2 = CELL_MM * CELL_MM;
    let mut left = um * face_mm2; // µg (1 µm × 1 mm² = 1 µg of water)
    let fell = left;
    let subs = w.subs.clone();
    for k in 0..col.soil as usize {
        if left <= 0 { break }
        let p = col.soil_at(k);
        let c = w.get_mut(p[0], p[1], p[2]);
        let r = (room(c, &subs, FIELD_PERMILLE) - c.water.0).max(0).min(left);
        c.water.0 += r;
        left -= r;
    }
    Flows { co2_in: 0, o2_out: 0, vapour_out: left - fell }
}

/// One plant-step of `days` days for a column on day of year `doy`.
pub fn step_column(w: &mut World, col: &mut Column, doy: u32, days: i64, seed: u64, day: u64) -> Flows {
    let mut f = Flows::default();
    if col.soil == 0 { return f }
    let subs = w.subs.clone();
    let mc = calendar::air_mc(doy);
    let ft = f_temp(mc);
    f.add(rain(w, col, calendar::RAIN_UM_PER_DAY * days));
    // Bare-soil evaporation from the top cell, less under grass.
    let evap_um = if mc > 10_000 { SOIL_EVAP_UM } else { SOIL_EVAP_UM * mc.max(0) / 10_000 };
    let shade = if col.has_grass(w) { 2 } else { 1 };
    let ev = take_water(w, col, 1, evap_um * CELL_MM * CELL_MM * days / shade);
    f.vapour_out += ev;

    if !col.has_grass(w) { return f }
    let g = col.grass_at();
    let top = col.soil_at(0);
    let shoot = w.get(g[0], g[1], g[2]).solid_mass().0;
    let full = subs[GRASS as usize].full_mass.0;

    // Senescence in the cold, regrowth from roots when warm.
    if mc < 5_000 {
        col.live = col.live.saturating_sub((20 * days).min(1_000) as u16);
    } else if (col.live as i64) * shoot / 1_000 < full / 4 {
        // Move root reserve up into new shoots (matter moves soil → grass cell).
        let want = (REGROW_UG_PER_DAY * days).min(col.roots / 3);
        if want > 0 && move_tissue(w, top, g, GRASS, want) {
            col.roots -= want;
            let live_mass = (col.live as i64) * shoot / 1_000 + want;
            col.live = (live_mass * 1_000 / (shoot + want).max(1)).min(1_000) as u16;
        }
    }

    // Growth from light, water and temperature.
    let shoot = w.get(g[0], g[1], g[2]).solid_mass().0;
    let live_share = col.live as i64;
    let par = col.par_j * days * live_share / 1_000;
    let mut npp = par * LUE_X10 / 10 * ft / 1_000; // µg dry matter
    let room_shoot = (full - shoot).max(0);
    npp = npp.min(room_shoot * 1_000 / (1_000 - ROOT_PERMILLE));
    let water_need = npp * TRANSPIRATION_RATIO;
    let avail = available_water(w, col, ROOT_CELLS);
    if water_need > avail { npp = avail / TRANSPIRATION_RATIO }
    if npp > 0 {
        let root = npp * ROOT_PERMILLE / 1_000;
        let sh = npp - root;
        // Fixation water comes from the top soil cell; minerals too.
        let mut ok = true;
        if let Some(fl) = add_tissue(w, g, GRASS, sh, top, top) { f.add(fl) } else { ok = false }
        if ok { if let Some(fl) = add_tissue(w, top, GRASS, root, top, top) { f.add(fl); col.roots += root } }
        let new_shoot = w.get(g[0], g[1], g[2]).solid_mass().0;
        let live_mass = live_share * shoot / 1_000 + (new_shoot - shoot);
        col.live = (live_mass * 1_000 / new_shoot.max(1)).min(1_000) as u16;
        // Transpiration: the rest of the water need leaves as vapour.
        let used = take_water(w, col, ROOT_CELLS, npp * TRANSPIRATION_RATIO);
        f.vapour_out += used;
    }

    // Standing dead shoots fall as litter onto the soil (~1.5 % a day).
    let shoot = w.get(g[0], g[1], g[2]).solid_mass().0;
    let dead = shoot * (1_000 - col.live as i64) / 1_000;
    let fall = dead * LITTER_FALL_PER_100K * days / 100_000;
    if fall > 0 && move_tissue(w, g, top, GRASS, fall) {
        col.litter += fall;
        let shoot2 = shoot - fall;
        col.live = if shoot2 > 0 { ((col.live as i64 * shoot / 1_000) * 1_000 / shoot2).min(1_000) as u16 } else { 0 };
    }
    // A wisp of dead grass falls whole.
    let shoot = w.get(g[0], g[1], g[2]).solid_mass().0;
    if shoot > 0 && shoot < MIN_SHOOT_UG && col.live < 100 {
        let s = w.get(g[0], g[1], g[2]).solid;
        let t = w.get_mut(top[0], top[1], top[2]);
        for k in 0..3 { t.solid[k].0 += s[k].0 }
        let c = w.get_mut(g[0], g[1], g[2]);
        c.solid = [fv_core::units::Mass(0); 3];
        col.litter += shoot;
        col.live = 0;
    }
    // Fine roots turn over into litter (~1/yr).
    let turn = col.roots * ROOT_TURNOVER_PER_100K * days / 100_000;
    col.roots -= turn;
    col.litter += turn;
    // Litter decays (stand-in for WO22's decomposers).
    let decay = col.litter * LITTER_DECAY_PER_100K * days / 100_000;
    if decay > 0 {
        let (fl, gone) = respire_as(w, top, GRASS, decay, top);
        f.add(fl);
        col.litter -= gone;
    }

    // Keep the grass cell's water: live tissue wet from the soil, dead air-dry.
    let shoot = w.get(g[0], g[1], g[2]).solid_mass().0;
    let target = shoot * (col.live as i64 * LIVE_MOISTURE + (1_000 - col.live as i64) * DEAD_MOISTURE) / 1_000_000;
    let have = w.get(g[0], g[1], g[2]).water.0;
    if have < target {
        let got = take_water(w, col, ROOT_CELLS, target - have);
        w.get_mut(g[0], g[1], g[2]).water.0 += got;
    } else if have > target {
        // Drying: the water leaves as vapour.
        w.get_mut(g[0], g[1], g[2]).water.0 = target;
        f.vapour_out += have - target;
    }
    // A cell emptied of grass becomes air again.
    let c = w.get(g[0], g[1], g[2]);
    if c.solid_mass().0 == 0 && c.water.0 == 0 {
        w.get_mut(g[0], g[1], g[2]).substance = NONE;
        col.live = 0;
    }
    let _ = (seed, day);
    f
}

/// Grass spreading from a full column into bare neighbour `to` (whose cell
/// above the soil is air): moves `m` µg of tissue, as is, into the new cell.
pub fn spread(w: &mut World, from: [usize; 3], to: [usize; 3], m: i64) -> Flows {
    let have = w.get(from[0], from[1], from[2]).solid;
    let total = have[0].0 + have[1].0 + have[2].0;
    if total <= m || m <= 0 { return Flows::default() }
    let mv = [have[0].0 * m / total, have[1].0 * m / total, have[2].0 * m / total];
    let c = w.get_mut(from[0], from[1], from[2]);
    for k in 0..3 { c.solid[k].0 -= mv[k] }
    let t = w.get_mut(to[0], to[1], to[2]);
    t.substance = GRASS;
    for k in 0..3 { t.solid[k].0 += mv[k] }
    Flows::default()
}

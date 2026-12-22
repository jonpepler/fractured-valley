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
/// Standing dead grass falling to the soil as thatch, per 100 000 a day.
pub const THATCH_FALL_PER_100K: i64 = 1_500;
/// Standing grass (live and dead) a cell may hold, in full cells' worth.
pub const MAX_STANDING: i64 = 2;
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
///
/// Everything here is derived from the cells (re-found by [`columns`]), plus
/// a light cache recomputed from the cells on the flora's schedule, so a
/// checkpoint of the world is a checkpoint of the grass.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Column {
    pub x: u16,
    pub y: u16,
    /// The highest solid, non-plant cell.
    pub top: u16,
    /// SOIL cells from the top down that hold water for plants (0: rock).
    pub soil: u8,
    /// PAR the grass cell absorbs per day, J (a cache refreshed by the light pass).
    pub par_j: i64,
    /// Live shoot mass in the grass cell, µg. Plant state, not matter (the
    /// matter is the cell's): it can't be read from the cell's water, because
    /// a ticking world dries live grass in the sun and wets dead grass with
    /// dew. Saved with the flora (Sim::ext).
    pub live: i64,
    /// Live grass roots (and their reserves) in the top soil cell, µg: plant
    /// state like `live`, capped by the cell's organic matter. Not read from
    /// the excess over the soil's base share, which rot can take below zero.
    pub roots: i64,
}

/// How much of a grass cell's dry mass is alive, µg, read from its water:
/// live tissue is held at `LIVE_MOISTURE`, dead tissue dries to `DEAD_MOISTURE`.
pub fn live_mass(c: &Cell) -> i64 {
    let dry = c.solid_mass().0;
    if dry <= 0 { return 0 }
    let excess = c.water.0 - dry * DEAD_MOISTURE / 1_000;
    (excess.max(0) * 1_000 / (LIVE_MOISTURE - DEAD_MOISTURE)).min(dry)
}
/// The water a grass cell holds when `live` µg of its `dry` µg are alive.
pub fn water_for(dry: i64, live: i64) -> i64 { dry * DEAD_MOISTURE / 1_000 + live * (LIVE_MOISTURE - DEAD_MOISTURE) / 1_000 }

/// All organic matter (volatile + char) in a cell, µg.
pub fn organic(c: &Cell) -> i64 { c.solid[VOLATILE].0 + c.solid[CHAR].0 }

/// The most tissue of `sub`'s composition a cell could hold, µg dry: its
/// scarcer organic part scaled up by that part's share. Rot eats the
/// volatile part first, so this is what caps live tissue after rot.
pub fn tissue_room(c: &Cell, subs: &[Substance], sub: u8) -> i64 {
    let comp = subs[sub as usize].composition;
    let v = c.solid[VOLATILE].0.max(0) * 1_000 / comp[VOLATILE].max(1);
    let ch = c.solid[CHAR].0.max(0) * 1_000 / comp[CHAR].max(1);
    v.min(ch)
}

/// Root mass in a soil cell: its organic matter above the soil's own share
/// (which follows its mineral part).
pub fn root_mass(c: &Cell, subs: &[Substance]) -> i64 {
    let comp = subs[SOIL as usize].composition;
    let base_v = c.solid[MINERAL].0 * comp[VOLATILE] / comp[MINERAL];
    let base_c = c.solid[MINERAL].0 * comp[CHAR] / comp[MINERAL];
    let v = c.solid[VOLATILE].0 - base_v;
    let ch = c.solid[CHAR].0 - base_c;
    // In grass proportions, limited by the scarcer part.
    let gc = subs[GRASS as usize].composition;
    (v.max(0) * 1_000 / gc[VOLATILE]).min(ch.max(0) * 1_000 / gc[CHAR])
}

impl Column {
    pub fn grass_at(&self) -> [usize; 3] { [self.x as usize, self.y as usize, self.top as usize + 1] }
    pub fn soil_at(&self, k: usize) -> [usize; 3] { [self.x as usize, self.y as usize, self.top as usize - k] }
    /// Live share of the grass on top, out of 1000 (0 without grass).
    pub fn live(&self, w: &World) -> i64 {
        if !self.has_grass(w) { return 0 }
        let g = self.grass_at();
        let c = w.get(g[0], g[1], g[2]);
        (self.live * 1_000 / c.solid_mass().0.max(1)).min(1_000)
    }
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

pub fn is_plant(s: u8) -> bool { s == GRASS || s == LEAVES || s == WOOD || s == KINDLING }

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
        // A fresh flora reads the grass's live share once from its water.
        let live = if top + 1 < w.nz && w.get(x, y, top + 1).substance == GRASS { live_mass(w.get(x, y, top + 1)) } else { 0 };
        let roots = if live > 0 && soil > 0 { live.min(organic(w.get(x, y, top))) } else { 0 };
        out.push(Column { x: x as u16, y: y as u16, top: top as u16, soil: soil as u8, par_j: 0, live, roots });
    }}
    out
}

fn room(c: &Cell, subs: &[Substance], permille: i64) -> i64 { c.water_capacity(subs).0 * permille / 1_000 }

/// Plant-available water in a column's root cells, µg.
pub fn available_water(w: &World, col: &Column, cells: usize) -> i64 {
    let subs = &w.subs;
    (0..(col.soil as usize).min(cells)).map(|k| { let p = col.soil_at(k); let c = w.get(p[0], p[1], p[2]); (c.water.0 - room(c, subs, WILT_PERMILLE)).max(0) }).sum()
}

/// [`take_water`], for the live clock.
pub fn take_water_pub(w: &mut World, col: &Column, cells: usize, m: i64) -> i64 { take_water(w, col, cells, m) }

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
/// `stand_ins`: run the labelled decay stand-ins (litter and root decay);
/// off when WO22's rot runs, which then owns all decay.
pub fn step_column(w: &mut World, col: &mut Column, day: calendar::Day, days: i64, stand_ins: bool) -> Flows {
    let mut f = Flows::default();
    if col.soil == 0 { return f }
    let subs = w.subs.clone();
    let mc = day.air_mc;
    let ft = f_temp(mc);
    f.add(rain(w, col, day.rain_um * days));
    // Bare-soil evaporation from the top cell, halved under grass.
    let evap_um = if mc > 10_000 { SOIL_EVAP_UM } else { SOIL_EVAP_UM * mc.max(0) / 10_000 };
    let shade = if col.has_grass(w) { 2 } else { 1 };
    f.vapour_out += take_water(w, col, 1, evap_um * CELL_MM * CELL_MM * days / shade);

    let top = col.soil_at(0);
    // Ground-layer leaf litter (from trees) decays: stand-in for WO22.
    let gl = col.grass_at();
    if stand_ins && gl[2] < w.nz && w.get(gl[0], gl[1], gl[2]).substance == LEAVES {
        let m = w.get(gl[0], gl[1], gl[2]).solid_mass().0;
        let (fl, _) = respire_tissue(w, gl, m * LITTER_DECAY_PER_100K * days / 100_000, top);
        f.add(fl);
        dry_out(w, gl, 0, &mut f);
        empty_to_air(w, gl);
    }
    // Roots turn over (~1/yr): dead roots become soil litter.
    col.roots = col.roots.min(tissue_room(w.get(top[0], top[1], top[2]), &subs, GRASS));
    let turn = col.roots * ROOT_TURNOVER_PER_100K * days / 100_000;
    col.roots -= turn;
    if stand_ins {
        // Litter in the soil (dead roots, thatch, the soil's own surplus)
        // decays: stand-in for WO22, at Olson k ≈ 1/yr.
        let litter = (root_mass(w.get(top[0], top[1], top[2]), &subs) - col.roots).max(0);
        let decay = litter * LITTER_DECAY_PER_100K * days / 100_000;
        if decay > 0 { let (fl, _) = respire_as(w, top, GRASS, decay, top); f.add(fl) }
    }

    if !col.has_grass(w) { col.live = 0; return f }
    let g = col.grass_at();
    let full = subs[GRASS as usize].full_mass.0;
    let cell = *w.get(g[0], g[1], g[2]);
    let mut live = col.live.min(tissue_room(&cell, &subs, GRASS)).max(0);

    if mc < 5_000 {
        // Senescence in the cold: live tissue dies back (~2 % a day).
        live -= live * 20 * days / 1_000;
    } else if live < full / 4 {
        // Spring: roots send reserves up into new shoots.
        let want = (REGROW_UG_PER_DAY * days).min(col.roots / 3);
        if want > 0 && move_tissue(w, top, g, GRASS, want) { live += want; col.roots -= want }
    }

    // Growth from light, water and temperature, by live tissue only.
    let shoot_now = w.get(g[0], g[1], g[2]).solid_mass().0;
    let par = col.par_j * days * live / shoot_now.max(1);
    let mut npp = par * LUE_X10 / 10 * ft / 1_000; // µg dry matter
    let room_live = (full - live).max(0);
    let room_total = (MAX_STANDING * full - shoot_now).max(0);
    npp = npp.min(room_live.min(room_total) * 1_000 / (1_000 - ROOT_PERMILLE));
    let avail = available_water(w, col, ROOT_CELLS);
    if npp * TRANSPIRATION_RATIO > avail { npp = avail / TRANSPIRATION_RATIO }
    if npp > 0 {
        let root = npp * ROOT_PERMILLE / 1_000;
        let sh = npp - root;
        if let Some(fl) = add_tissue(w, g, GRASS, sh, top, top) {
            f.add(fl);
            live += sh;
            if let Some(fl) = add_tissue(w, top, GRASS, root, top, top) { f.add(fl); col.roots += root }
        }
        // Transpiration: the water need leaves as vapour.
        f.vapour_out += take_water(w, col, ROOT_CELLS, npp * TRANSPIRATION_RATIO);
    }

    // Standing dead grass falls into the top soil cell as thatch (~1.5 % a
    // day), where it is soil organic matter that rot acts on (WO22's fv-rot
    // adopts SOIL; until then the root-turnover stand-in above respires it).
    // A GRASS cell then holds live tissue and a short-lived standing dead part.
    let shoot = w.get(g[0], g[1], g[2]).solid_mass().0;
    let dead = (shoot - live).max(0);
    let fall = dead * THATCH_FALL_PER_100K * days / 100_000;
    if fall > 0 { let _ = move_tissue(w, g, top, GRASS, fall); }
    let shoot = w.get(g[0], g[1], g[2]).solid_mass().0;
    // A wisp of dead grass falls whole into the soil.
    if shoot > 0 && shoot < MIN_SHOOT_UG && live * 10 < shoot {
        let s = w.get(g[0], g[1], g[2]).solid;
        let t = w.get_mut(top[0], top[1], top[2]);
        for k in 0..3 { t.solid[k].0 += s[k].0 }
        w.get_mut(g[0], g[1], g[2]).solid = [fv_core::units::Mass(0); 3];
        live = 0;
    }
    // Live tissue kept wet from the soil, dead tissue air-dry: this water is the live share.
    dry_out(w, g, live.min(w.get(g[0], g[1], g[2]).solid_mass().0), &mut f);
    let want = water_for(w.get(g[0], g[1], g[2]).solid_mass().0, live) - w.get(g[0], g[1], g[2]).water.0;
    if want > 0 {
        let got = take_water(w, col, ROOT_CELLS, want);
        w.get_mut(g[0], g[1], g[2]).water.0 += got;
    }
    empty_to_air(w, g);
    col.live = live.min(w.get(g[0], g[1], g[2]).solid_mass().0).max(0);
    f
}

/// Lowers a plant cell's water to what `live` µg of live tissue hold; the
/// rest leaves as vapour.
fn dry_out(w: &mut World, at: [usize; 3], live: i64, f: &mut Flows) {
    let c = w.get(at[0], at[1], at[2]);
    let target = water_for(c.solid_mass().0, live);
    if c.water.0 > target {
        let extra = c.water.0 - target;
        w.get_mut(at[0], at[1], at[2]).water.0 = target;
        f.vapour_out += extra;
    }
}

/// A plant cell left with no solid and no water becomes air.
fn empty_to_air(w: &mut World, at: [usize; 3]) {
    let c = w.get(at[0], at[1], at[2]);
    if c.substance != NONE && c.solid_mass().0 == 0 && c.water.0 == 0 { w.get_mut(at[0], at[1], at[2]).substance = NONE }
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
    // The moved tissue keeps its water (live stays live).
    let wm = c.water.0 * m / total;
    c.water.0 -= wm;
    let t = w.get_mut(to[0], to[1], to[2]);
    t.substance = GRASS;
    for k in 0..3 { t.solid[k].0 += mv[k] }
    t.water.0 += wm;
    Flows::default()
}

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
use crate::nitrogen::{self, Nitrogen, Supply, Tally};
use crate::water::Allot;
use fv_core::cell::*;
use fv_core::substance::*;
use fv_core::world::World;


/// Soil cells under a column that grass roots reach, where there is soil: a
/// metre. Grazed pasture roots 0.5–1.5 m deep, ryegrass 0.6–1.0 m (FAO-56,
/// Allen et al. 1998, table 22).
pub const ROOT_CELLS: usize = 10;
/// Share of the roots in each cell down, per mille. By 20 cm: 70, 17, 9, 3
/// and 1 % (temperate grassland: Jobbágy & Jackson 2000, *Ecol. Appl.*
/// 10:423–436, table 4); within each 20 cm by 0.943 a cm (Jackson et al.
/// 1996, *Oecologia* 108:389–411). On thinner soil the same roots share
/// what there is.
pub const ROOT_SHARE: [i64; ROOT_CELLS] = [450, 250, 109, 61, 58, 32, 19, 11, 6, 4];
/// A plant draws all the water it asks for until this much of what its whole
/// root zone can give is gone, per mille; then less, in proportion, down to
/// nothing at the wilting point (FAO-56, equation 84 and table 22: 0.60 for
/// grazed pasture and ryegrass hay, on a day that draws 5 mm;
/// [`easy_water_permille`] for other days).
pub const EASY_WATER_PERMILLE: i64 = 600;
/// [`EASY_WATER_PERMILLE`] on a day whose weather can draw `reference_um` µm: 4
/// points more for each mm under 5, and less for each over, between 10 and 80
/// % (FAO-56, the note under table 22: p = p₂₂ + 0.04 (5 − ET), with the
/// reference draw for the crop's own, as for all grass here). Gentle
/// weather asks little of the roots, so grass goes on drinking further down.
pub fn easy_water_permille(reference_um: i64) -> i64 { (EASY_WATER_PERMILLE + 40 * (5_000 - reference_um) / 1_000).clamp(100, 800) }
/// Soil cells under a column that rain soaks and tree roots reach (1.5 m:
/// oak and birch root 1–3 m deep, mostly below the grass's 0.3–0.5 m;
/// Canadell et al. 1996, *Oecologia* 108:583–595: temperate deciduous
/// forest maximum rooting depth 2.9 ± 0.2 m).
pub const DEEP_CELLS: usize = 15;
/// Water retained against drainage, out of 1000 of a cell's pore room (field capacity).
pub const FIELD_PERMILLE: i64 = 700;
/// Water plants can't pull out, out of 1000 of pore room (wilting point).
pub const WILT_PERMILLE: i64 = 300;
/// Dry matter per J of absorbed PAR at low light, µg/J (= g/MJ), ×10:
/// northern Europe's grassland in LINGRA (Bouman, Schapendonk, Stol & van
/// Kraalingen 1996, *Quantitative Approaches in Systems Analysis* 7, table
/// 3.3), calibrated on nine sites. Those were fertilised weekly so that
/// "growth was never inhibited by nutrient deficiency", and so ours grows
/// unless [`crate::flora::Flora::count_nitrogen`] lets it run short.
pub const LUE_X10: i64 = 30;
/// Dry matter per J of absorbed PAR on a day with `global_j` J/m² of
/// sunshine, µg/J ×10 000: leaves use bright light less well. In full up to
/// 10 MJ/m², a third at 40 (LINGRA, the same report, appendix II).
pub fn lue_x10k(global_j: i64) -> i64 {
    let over = (global_j - 10_000_000).clamp(0, 30_000_000);
    LUE_X10 * (1_000 - 670 * (over / 1_000) / 30_000)
}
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
/// Standing dead grass falling to the soil as thatch in the cold (5 °C and
/// under), per 100 000 a day: 15 % a month, as the CENTURY model has it for
/// its grasses (`FALLRT`, CENTURY User's Manual v4, appendix 5).
pub const THATCH_FALL_PER_100K: i64 = 500;
/// Standing dead grass falling to the soil in warm weather (10 °C and up),
/// per 100 000 a day: about a month, slowly in winter
/// ([`THATCH_FALL_PER_100K`]). [U] Fitted, no source (CENTURY has 15 % a month
/// all year). At 2 % a day a July sward is under 60 % alive; at 5 % more green
/// grass than straw stands at the end of a mild winter; 3.5 % passes both.
pub const THATCH_FALL_WARM_PER_100K: i64 = 3_000;
/// Live leaf tissue dying in the growing season, per 100 000 a day: grass
/// leaves live ~60 days (leaf lifespan 500–1 000 °C·d; Lemaire & Chapman
/// 1996), so a summer sward carries ~20–30 % standing dead. Leaves age
/// whether or not new ones replace them: a sward short of water or light
/// thins until its growth and its losses balance.
pub const LEAF_TURNOVER_PER_100K: i64 = 1_667;
/// The warmth a leaf's 60 days stand for: 15 °C and up, so 900 °C·d, inside
/// the 500–1 000 above. In cooler weather leaves age by it, slower, and in
/// the cold they outlive the winter: perennial grass keeps green tillers
/// through a temperate one, its leaves dying about as fast as new ones
/// lengthen (4.5 against 4.6 mm a tiller a day, perennial ryegrass closed in
/// early October, Ireland, 2021 study of autumn closing dates, abstract read).
pub const LEAF_LIFE_MC: i64 = 15_000;
/// Autumn: for each hour the day is shorter than [`SENESCE_DAY_MIN`] after
/// midsummer, until the year's end, leaves age this much faster, per mille.
/// It follows warmth as all ageing does, so grass browns in a mild October
/// and hardly changes in the cold of December. [U]: fitted to one site, so
/// that a meadow comes through to 30 March with about a fifth of its summer
/// peak alive, as chalk grassland at Beacon Hill did (68 of 355 g/m²;
/// Williamson & Pitman 2014, ORNL DAAC 204). Known gap (WO25, 23 Dec 2026):
/// no killing frost, which real station weather will need.
pub const SENESCE_FASTER_PER_HOUR: i64 = 700;
/// Day length (minutes) below which autumn senescence begins (early
/// September at 50° N: ours, so that meadows have browned by late October).
pub const SENESCE_DAY_MIN: i64 = 13 * 60;
/// Drought dieback: live tissue dying per 100 000 a day when the roots can
/// draw nothing; in proportion while they get some of what the grass needs.
pub const DROUGHT_DIEBACK_PER_100K: i64 = 3_000;

/// Day length at the calendar stand-in's 50° N, minutes, mid-month.
/// **Labelled stand-in** until fv-core's Sky/day cycle gives day length.
const DAY_MIN_50N: [i64; 12] = [500, 590, 710, 830, 925, 980, 955, 865, 750, 630, 530, 475];

/// Day length on day of year `doy` at the stand-in latitude, minutes.
pub fn day_minutes(doy: u32) -> i64 {
    let d = (doy % 365) as i64 * 10;
    let mid = |m: i64| 150 + m * 3_042 / 10;
    let (m, a, b) = if d < mid(0) { (11, mid(11) - 3_650, mid(0)) } else {
        let mut m = 0;
        while m < 11 && mid(m + 1) <= d { m += 1 }
        (m, mid(m), if m == 11 { mid(0) + 3_650 } else { mid(m + 1) })
    };
    let (va, vb) = (DAY_MIN_50N[m as usize], DAY_MIN_50N[((m + 1) % 12) as usize]);
    va + (vb - va) * (d - a) / (b - a)
}

/// Live tissue dying this step (µg), before growth: leaf turnover in the
/// growing season, cold senescence, autumn senescence as days shorten, and
/// drought dieback, by `thirst`: the share of its water the grass can't get,
/// per mille. The dead tissue stays standing (straw) until it falls.
pub fn dying(live: i64, mc: i64, doy: Option<u32>, thirst: i64, days: i64) -> i64 {
    let ageing = LEAF_TURNOVER_PER_100K * mc.clamp(0, LEAF_LIFE_MC) / LEAF_LIFE_MC;
    let mut per_100k = ageing;
    if let Some(doy) = doy {
        let short = SENESCE_DAY_MIN - day_minutes(doy);
        if doy > 172 && short > 0 { per_100k += ageing * SENESCE_FASTER_PER_HOUR * short / 60_000 }
    }
    per_100k += DROUGHT_DIEBACK_PER_100K * thirst.clamp(0, 1_000) / 1_000;
    ((live as i128 * per_100k.min(100_000) as i128 * days as i128 / 100_000) as i64).min(live)
}

/// Standing grass (live and dead) a cell may hold, in full cells' worth.
pub const MAX_STANDING: i64 = 2;
/// Fine roots dying into litter, per 100 000 a day (~1/yr, ecophysiology.md §7).
pub const ROOT_TURNOVER_PER_100K: i64 = 274;
/// The same for grass that can run short of nitrogen: 53 % a year, the mean
/// for grassland (Gill & Jackson 2000, *New Phytol.* 147:13–31). Fed grass
/// grows so many roots that at this rate twice the measured mass would stand.
pub const WILD_ROOT_TURNOVER_PER_100K: i64 = 145;
/// Litter decaying, per 100 000 a day (Olson k ≈ 1/yr for grass litter).
///
/// **Labelled stand-in for WO22's decomposers**: until rot exists, litter
/// is respired at this rate so it doesn't pile up for ever.
pub const LITTER_DECAY_PER_100K: i64 = 274;
/// Roots send reserves up only while a sward is this bare, µg of live grass a
/// cell (40 g/m²). [U] Fitted to Beacon Hill, 1972: chosen after seeing runs
/// at 25, 33, 50 and 125 g/m². It is also LINGRA's leaf area after a cut (0.8,
/// at 20 m²/kg), when leaves grow by warmth and stores rather than by light.
pub const REGROW_BELOW_UG: i64 = 400_000;
/// Root reserve moved up into new shoots at full warmth ([`f_warm`]), µg a
/// day: 10 g/m², the fastest temperate pasture grows in spring (5–10 g/m² a
/// day, under 1 in winter: ecophysiology.md §8).
pub const REGROW_UG_PER_DAY: i64 = 100_000;
/// A grass cell holding less than this, all dead, falls entirely to litter
/// and becomes air (no wisps of a few milligrams left standing).
pub const MIN_SHOOT_UG: i64 = 50_000;

/// Temperature response, per mille: none below 3 °C, full at 15–25 °C, none at 35 °C.
pub fn f_temp(mc: i64) -> i64 {
    if mc <= 3_000 { 0 } else if mc < 15_000 { (mc - 3_000) * 1_000 / 12_000 } else if mc <= 25_000 { 1_000 } else if mc < 35_000 { (35_000 - mc) * 1_000 / 10_000 } else { 0 }
}

/// Grass's own response, per mille, to the last ten days' mean
/// ([`calendar::Day::ten_day_mc`]): none to 3 °C, full from 8 °C (LINGRA,
/// northern grassland, the report at [`LUE_X10`]), and as [`f_temp`] in heat.
pub fn f_warm(ten_day_mc: i64) -> i64 {
    if ten_day_mc < 8_000 { ((ten_day_mc - 3_000) / 5).max(0) } else { f_temp(ten_day_mc.max(15_000)) }
}

/// Litter rotting away where it lies, per 100 000 a day for each °C above
/// freezing: rot stops in frost and speeds up with warmth. From Beacon
/// Hill's own balance (chalk grassland, 1972): about 690 g/m² dies a year
/// and about 440 is there, standing or lying, so dead grass lasts about 233
/// days. It stands for about 60 of them, which leaves 173 on the ground,
/// 0.58 % a day at a yearly mean of 10 °C. So the year's mean of dead matter
/// is fitted; how it moves over the year isn't.
///
/// **Labelled stand-in for WO22's decomposers**, as [`LITTER_DECAY_PER_100K`].
pub const LYING_DECAY_PER_100K_C: i64 = 58;

/// What the live grass takes of the light its cell takes in (`par`): litter
/// lies under everything and gets what the standing layer lets by, and in
/// that layer live and dead stand mixed.
fn live_light(par: i64, live: i64, shoot: i64, litter: i64) -> i64 {
    let standing = (shoot - litter).max(1);
    // Share of light a layer takes: 1 − e^(−½ × 20 m²/kg × mass).
    let takes = |m: i64| fv_core::rad::absorb_table()[(m * 256 / 1_000_000).clamp(1, 4_095) as usize] as i128;
    (par as i128 * takes(standing) / takes(shoot.max(1)) * live as i128 / standing as i128) as i64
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
    /// PAR the grass cell would absorb on a day of
    /// [`calendar::MEASURED_FOR_J`], J (a cache refreshed by the light pass).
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
    /// Of the grass cell's dead part, what has fallen and lies on the ground
    /// as litter, µg. Plant state like `live`: the matter is the cell's.
    pub litter: i64,
    /// The nitrogen in its shoots and in reach of its roots: a count only.
    pub n: Nitrogen,
}

/// How much of a grass cell's dry mass is alive, µg, read from its water:
/// live tissue is held at `LIVE_MOISTURE`, dead tissue dries to `DEAD_MOISTURE`.
pub fn live_mass(c: &Cell) -> i64 {
    let dry = c.solid_mass().0;
    if dry <= 0 { return 0 }
    let excess = c.water.0 + c.ice.0 - dry * DEAD_MOISTURE / 1_000;
    (excess.max(0) * 1_000 / (LIVE_MOISTURE - DEAD_MOISTURE)).min(dry)
}
/// The water a cell holds, liquid and frozen, µg.
pub fn wetness(c: &Cell) -> i64 { c.water.0 + c.ice.0 }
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
    /// PAR the grass cell absorbs in `days` days as sunny as `day`, J.
    pub fn par_on(&self, day: &calendar::Day, days: i64) -> i64 { (self.par_j as i128 * day.global_j as i128 * days as i128 / calendar::MEASURED_FOR_J as i128) as i64 }
    pub fn grass_at(&self) -> [usize; 3] { [self.x as usize, self.y as usize, self.top as usize + 1] }
    pub fn soil_at(&self, k: usize) -> [usize; 3] { [self.x as usize, self.y as usize, self.top as usize - k] }
    /// Marks what stands on it as living or not (`Cell::living`): grass that
    /// is at least half alive; never leaves lying on the ground (a living
    /// tree's low leaves are marked after, by the tree). On ground held at
    /// 40 cm, only inside `Sim::edit_kept`.
    pub fn mark_living(&self, w: &mut World) {
        let g = self.grass_at();
        if g[2] >= w.nz { return }
        let c = *w.get(g[0], g[1], g[2]);
        let living = c.substance == GRASS && self.live > 0 && self.live * 2 >= c.solid_mass().0;
        if c.living != living { w.set(g[0], g[1], g[2], fv_core::cell::Cell { living, ..c }) }
    }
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
    /// The upper half of a tuft two cells tall, where one stands: a generated
    /// valley's cured grass does. All of it is standing dead.
    pub fn straw_over(&self, w: &World) -> Option<[usize; 3]> {
        let g = self.grass_at();
        (g[2] + 1 < w.nz && w.get(g[0], g[1], g[2] + 1).substance == GRASS).then_some([g[0], g[1], g[2] + 1])
    }
    pub fn cells(&self, w: &World) -> Vec<[usize; 3]> {
        // The soil down to [`soil_depth`]: rain soaks it all.
        let mut v: Vec<[usize; 3]> = (0..soil_depth(w, self)).map(|k| self.soil_at(k)).collect();
        if self.grass_at()[2] < w.nz { v.push(self.grass_at()) }
        if let Some(p) = self.straw_over(w) { v.push(p) }
        v
    }
}

/// SOIL cells from a column's top down, up to [`DEEP_CELLS`]: what rain
/// soaks and tree roots reach (grass reaches the top `col.soil` of them).
pub fn soil_depth(w: &World, col: &Column) -> usize {
    if col.soil == 0 { return 0 }
    let top = col.top as usize;
    let mut k = col.soil as usize;
    while k < DEEP_CELLS && top >= k && w.get(col.x as usize, col.y as usize, top - k).substance == SOIL { k += 1 }
    k
}

/// Water in all of it, µg.
pub fn soil_water(w: &World, col: &Column) -> i64 { (0..soil_depth(w, col)).map(|k| { let p = col.soil_at(k); w.get(p[0], p[1], p[2]).water.0 }).sum() }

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
        out.push(Column { x: x as u16, y: y as u16, top: top as u16, soil: soil as u8, par_j: 0, live, roots, litter: 0, n: Nitrogen::default() });
    }}
    out
}

fn room(c: &Cell, subs: &[Substance], permille: i64) -> i64 { c.water_capacity(subs).0 * permille / 1_000 }

/// [`take_water`], or within a share of the water.
fn take_in(w: &mut World, col: &Column, cells: usize, m: i64, water: &mut Option<&mut Allot>) -> i64 {
    match water {
        Some(a) => { let mut got = 0; for k in 0..(col.soil as usize).min(cells) { if got >= m { break } got += a.take(w, col.soil_at(k), m - got) } got }
        None => take_water(w, col, cells, m),
    }
}

/// Plant-available water in a column's root cells, µg.
pub fn available_water(w: &World, col: &Column, cells: usize) -> i64 {
    let subs = &w.subs;
    (0..(col.soil as usize).min(cells)).map(|k| { let p = col.soil_at(k); let c = w.get(p[0], p[1], p[2]); (c.water.0 - room(c, subs, WILT_PERMILLE)).max(0) }).sum()
}

/// The water within a column's roots: what each cell holds above wilting, and
/// what it could (between wilting and field capacity). And with its ice
/// (`held`): roots draw no water from frozen ground, but it isn't dry.
pub struct Roots { n: usize, have: [i64; ROOT_CELLS], held: [i64; ROOT_CELLS], full: [i64; ROOT_CELLS], easy: i64 }

impl Roots {
    /// The roots as they stand, for a day that draws 5 mm.
    pub fn of(w: &World, col: &Column) -> Roots { Roots::on(w, col, 5_000) }
    /// For a day whose weather can draw `reference_um` µm.
    pub fn on(w: &World, col: &Column, reference_um: i64) -> Roots {
        let mut r = Roots { n: (col.soil as usize).min(ROOT_CELLS), have: [0; ROOT_CELLS], held: [0; ROOT_CELLS], full: [0; ROOT_CELLS], easy: easy_water_permille(reference_um) };
        for k in 0..r.n {
            let p = col.soil_at(k);
            let c = w.get(p[0], p[1], p[2]);
            r.have[k] = (c.water.0 - room(c, &w.subs, WILT_PERMILLE)).max(0);
            r.held[k] = (wetness(c) - room(c, &w.subs, WILT_PERMILLE)).max(0);
            r.full[k] = room(c, &w.subs, FIELD_PERMILLE - WILT_PERMILLE);
        }
        r
    }

    /// How much of its demand the root zone still meets, per mille: FAO-56's
    /// water stress coefficient, K_s = (TAW − D) / ((1 − p) TAW), over the
    /// whole zone at once (a cell wetter than field capacity counts as full).
    pub fn met(&self) -> i64 { self.met_by(&self.have) }
    fn met_by(&self, holds: &[i64; ROOT_CELLS]) -> i64 {
        let have: i64 = (0..self.n).map(|k| holds[k].min(self.full[k])).sum();
        let full: i64 = self.full[..self.n].iter().sum();
        let easy = full * (1_000 - self.easy) / 1_000;
        if easy <= 0 { 0 } else { (have as i128 * 1_000 / easy as i128).min(1_000) as i64 }
    }

    /// What the roots draw from each cell when the grass asks for `demand`
    /// µg: as much of it as the zone meets ([`Roots::met`]), shared by how
    /// many of the roots each cell holds × how full of water it is. So as the
    /// top dries, more comes from the few roots below.
    pub fn draw(&self, demand: i64) -> [i64; ROOT_CELLS] {
        let mut draw = [0i64; ROOT_CELLS];
        let mut all = 0i64;
        for k in 0..self.n {
            // Share of the roots × fullness, millionths.
            if self.full[k] > 0 { draw[k] = ROOT_SHARE[k] * ((self.have[k] as i128 * 1_000 / self.full[k] as i128).min(1_000) as i64) }
            all += draw[k];
        }
        if all <= 0 { return [0; ROOT_CELLS] }
        let gets = demand.max(0) as i128 * self.met() as i128 / 1_000;
        for k in 0..self.n { draw[k] = ((gets * draw[k] as i128 / all as i128) as i64).min(self.have[k]) }
        draw
    }

    /// How dry the ground is to the grass, per mille: how much of its water it
    /// couldn't get, were none of it frozen. (Dormant grass over frozen ground
    /// uses next to none. Counted as drought, the winter of 1962 to 1963 killed
    /// most of a meadow. Labelled gap: frost itself kills no grass.)
    pub fn thirst(&self) -> i64 { 1_000 - self.met_by(&self.held) }

    /// For the live clock: takes `draw` out of the soil, never below wilting;
    /// returns how much it got.
    pub fn sip(&self, w: &mut World, col: &Column, draw: &[i64; ROOT_CELLS]) -> i64 {
        let mut got = 0;
        for k in 0..self.n {
            if draw[k] <= 0 { continue }
            let p = col.soil_at(k);
            let t = draw[k].min(crate::water::above_wilting(w, p));
            w.get_mut(p[0], p[1], p[2]).water.0 -= t;
            got += t;
        }
        got
    }

    /// Takes `draw` out of the soil, never below wilting; returns how much it
    /// got. (A cell may hold less than when it was read: growth takes the
    /// water it fixes out of the top cell in between.)
    fn take(&mut self, w: &mut World, col: &Column, draw: &[i64; ROOT_CELLS], water: &mut Option<&mut Allot>) -> i64 {
        let mut got = 0;
        for k in 0..self.n {
            if draw[k] <= 0 { continue }
            let p = col.soil_at(k);
            let t = match water {
                Some(a) => a.take(w, p, draw[k]),
                None => { let t = draw[k].min(crate::water::above_wilting(w, p)); w.get_mut(p[0], p[1], p[2]).water.0 -= t; t }
            };
            self.have[k] = crate::water::above_wilting(w, p);
            got += t;
        }
        got
    }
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

/// Where `um` of rain on a column would stay: each cell filled to field
/// capacity from the top down (cell, µg). What passes the deepest soil cell
/// ([`soil_depth`]) drains away.
pub fn rain_lands(w: &World, col: &Column, um: i64) -> Vec<([usize; 3], i64)> {
    // 1 µm on a 10 cm column is 10 mg (1 µm × 1 mm² = 1 µg of water).
    let mut left = um * CELL_MM * CELL_MM;
    let mut out = Vec::new();
    for k in 0..soil_depth(w, col) {
        if left <= 0 { break }
        let p = col.soil_at(k);
        let c = w.get(p[0], p[1], p[2]);
        let r = (room(c, &w.subs, FIELD_PERMILLE) - c.water.0 - c.ice.0).max(0).min(left);
        if r > 0 { out.push((p, r)); left -= r }
    }
    out
}

/// Rain on a column ([`rain_lands`]). Returns the flows (rain in, drainage
/// out, both to the climate store).
pub fn rain(w: &mut World, col: &Column, um: i64) -> Flows {
    let mut stays = 0;
    for (p, m) in rain_lands(w, col, um) { w.get_mut(p[0], p[1], p[2]).water.0 += m; stays += m }
    Flows { co2_in: 0, o2_out: 0, vapour_out: -stays }
}

/// One plant-step of `days` days for a column on day of year `doy`.
/// `stand_ins`: run the labelled decay stand-ins (litter and root decay);
/// off when WO22's rot runs, which then owns all decay.
pub fn step_column(w: &mut World, col: &mut Column, day: calendar::Day, days: i64, stand_ins: bool) -> Flows {
    step_column_on(w, col, day, None, days, stand_ins)
}

/// [`step_column`] on day of year `doy` (`None`: no day-length senescence,
/// for constant-weather spans).
pub fn step_column_on(w: &mut World, col: &mut Column, day: calendar::Day, doy: Option<u32>, days: i64, stand_ins: bool) -> Flows {
    step_inner(w, col, day, doy, days, stand_ins, None, None)
}

/// [`step_column_on`] taking soil water only within `water`, its share for
/// the step (see [`crate::water`]): evaporation, transpiration and the
/// live blades' water all come out of it.
/// The step's rain ([`rain`]) must have fallen before the shares were made.
/// `nitrogen` is what reaches it in the step, and where it is counted; None:
/// it never runs short (as fertilised every week).
#[allow(clippy::too_many_arguments)]
pub fn step_column_shared(w: &mut World, col: &mut Column, day: calendar::Day, doy: Option<u32>, days: i64, stand_ins: bool, water: &mut Allot, nitrogen: Option<(&Supply, &mut Tally)>) -> Flows {
    step_inner(w, col, day, doy, days, stand_ins, Some(water), nitrogen)
}

/// The water a column wants from each of its root cells for the step
/// [`step_column_on`] would run (µg): bare-soil evaporation from the top
/// cell, transpiration for the growth its light allows, and water for its
/// live blades (with the shoots its roots send up in spring), each spread
/// over the cells by the water they hold.
pub fn water_demand(w: &World, col: &Column, day: calendar::Day, doy: Option<u32>, days: i64) -> Vec<([usize; 3], i64)> {
    if col.soil == 0 { return Vec::new() }
    let subs = &w.subs;
    let mc = day.air_mc;
    let ft = f_warm(day.ten_day_mc);
    let evap_um = if mc > 10_000 { SOIL_EVAP_UM } else { SOIL_EVAP_UM * mc.max(0) / 10_000 };
    let shade = if col.has_grass(w) { 2 } else { 1 };
    let mut out = crate::water::spread(w, &[col.soil_at(0)], evap_um * CELL_MM * CELL_MM * days / shade, WILT_PERMILLE);
    if !col.has_grass(w) { return out }
    let g = col.grass_at();
    let full = subs[GRASS as usize].full_mass.0;
    let shoot = w.get(g[0], g[1], g[2]).solid_mass().0;
    let mut live = col.live.clamp(0, shoot.max(0));
    let up = regrowth(col, live, ft, doy, days);
    live += up;
    let shoot = shoot + up;
    let par = live_light(col.par_on(&day, days), live, shoot, col.litter);
    let npp = (par * lue_x10k(day.global_j) / 10_000 * ft / 1_000).min((full - live).max(0).min((MAX_STANDING * full - shoot).max(0)) * 1_000 / (1_000 - ROOT_PERMILLE)).max(0);
    let blades = (water_for(shoot + npp, live + npp) - wetness(w.get(g[0], g[1], g[2]))).max(0);
    let draw = Roots::on(w, col, day.reference_um).draw(transpiration(npp, &day, days) + blades);
    out.extend((0..ROOT_CELLS).filter(|&k| draw[k] > 0).map(|k| (col.soil_at(k), draw[k])));
    out
}

/// Nitrogen a column wants from the soil in a step, µg: to fill its shoots
/// and to grow all that its light, warmth and room allow, less what it holds.
pub fn nitrogen_wanted(w: &World, col: &Column, day: calendar::Day, days: i64) -> i64 {
    if !col.has_grass(w) { return 0 }
    let g = col.grass_at();
    let full = w.subs[GRASS as usize].full_mass.0;
    let shoot = w.get(g[0], g[1], g[2]).solid_mass().0;
    let live = col.live.clamp(0, shoot.max(0));
    let par = live_light(col.par_on(&day, days), live, shoot, col.litter);
    let npp = (par * lue_x10k(day.global_j) / 10_000 * f_warm(day.ten_day_mc) / 1_000).min((full - live).max(0).min((MAX_STANDING * full - shoot).max(0)) * 1_000 / (1_000 - ROOT_PERMILLE)).max(0);
    let root = npp * ROOT_PERMILLE / 1_000;
    let live = live + npp - root;
    ((live as i128 * nitrogen::critical(live) as i128 + root as i128 * nitrogen::IN_ROOTS as i128) / 100_000) as i64 - col.n.all()
}

/// Water a column gives off growing `npp` µg in `days` days, µg: so many
/// grams a gram, and no more than the weather can evaporate, as for trees
/// ([`crate::water::potential_ug`]). In full light the ratio alone asks for
/// about three times what a midsummer day can dry out.
fn transpiration(npp: i64, day: &calendar::Day, days: i64) -> i64 {
    (npp * TRANSPIRATION_RATIO).min(crate::water::potential_ug(day.reference_um) * days)
}

/// Tissue the roots send up into new shoots this step, in spring (µg).
fn regrowth(col: &Column, live: i64, ft: i64, doy: Option<u32>, days: i64) -> i64 {
    let autumn = doy.map_or(false, |d| d > 172 && day_minutes(d) < SENESCE_DAY_MIN);
    if live < REGROW_BELOW_UG && !autumn { (REGROW_UG_PER_DAY * days * ft / 1_000).min(col.roots / 3).max(0) } else { 0 }
}

#[allow(clippy::too_many_arguments)]
fn step_inner(w: &mut World, col: &mut Column, day: calendar::Day, doy: Option<u32>, days: i64, stand_ins: bool, mut water: Option<&mut Allot>, mut nitrogen: Option<(&Supply, &mut Tally)>) -> Flows {
    let mut f = Flows::default();
    if col.soil == 0 { return f }
    let subs = w.subs.clone();
    let mc = day.air_mc;
    let ft = f_warm(day.ten_day_mc);
    // With shares, it has rained already: it falls before anyone asks for
    // water, so a thirsty sward needn't wait a step for it.
    if water.is_none() { f.add(rain(w, col, day.rain_um * days)) }
    // Bare-soil evaporation from the top cell, halved under grass.
    let evap_um = if mc > 10_000 { SOIL_EVAP_UM } else { SOIL_EVAP_UM * mc.max(0) / 10_000 };
    let shade = if col.has_grass(w) { 2 } else { 1 };
    f.vapour_out += take_in(w, col, 1, evap_um * CELL_MM * CELL_MM * days / shade, &mut water);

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
    let turn = col.roots * if nitrogen.is_some() { WILD_ROOT_TURNOVER_PER_100K } else { ROOT_TURNOVER_PER_100K } * days / 100_000;
    col.roots -= turn;
    if let Some((s, t)) = &mut nitrogen {
        col.n.feed(s, t);
        if !s.top_tracked { col.n.tie_up(turn, nitrogen::TIED_BY_ROOTS, t) }
    }
    if stand_ins {
        // Litter in the soil (dead roots, thatch, the soil's own surplus)
        // decays: stand-in for WO22, at Olson k ≈ 1/yr.
        let litter = (root_mass(w.get(top[0], top[1], top[2]), &subs) - col.roots).max(0);
        let decay = litter * LITTER_DECAY_PER_100K * days / 100_000;
        if decay > 0 { let (fl, _) = respire_as(w, top, GRASS, decay, top); f.add(fl) }
    }

    if !col.has_grass(w) {
        if let Some((_, t)) = &mut nitrogen { col.n.found(col.live, 0, t) }
        col.live = 0;
        return f
    }
    let g = col.grass_at();
    let full = subs[GRASS as usize].full_mass.0;
    let cell = *w.get(g[0], g[1], g[2]);
    let mut live = col.live.min(tissue_room(&cell, &subs, GRASS)).max(0);
    if let Some((_, t)) = &mut nitrogen { col.n.found(col.live, live, t) }

    // Live tissue dies into standing dead (straw): leaf turnover, the cold,
    // shortening autumn days, drought.
    // Drought is the soil's own state: how much of its need the roots can't meet.
    let mut roots = Roots::on(w, col, day.reference_um);
    let dies = dying(live, mc, doy, roots.thirst(), days);
    if let Some((_, t)) = &mut nitrogen { col.n.die(live, dies, t) }
    live -= dies;
    // Spring: roots send reserves up into new shoots.
    let up = regrowth(col, live, ft, doy, days);
    if up > 0 && move_tissue(w, top, g, GRASS, up) {
        live += up;
        col.roots -= up;
        if let Some((_, t)) = &mut nitrogen { col.n.sent_up(up, t) }
    }

    // Growth from light, water and temperature, by live tissue only.
    let shoot_now = w.get(g[0], g[1], g[2]).solid_mass().0;
    col.litter = col.litter.clamp(0, (shoot_now - live).max(0));
    let par = live_light(col.par_on(&day, days), live, shoot_now, col.litter);
    let mut npp = par * lue_x10k(day.global_j) / 10_000 * ft / 1_000; // µg dry matter
    let room_live = (full - live).max(0);
    let room_total = (MAX_STANDING * full - shoot_now).max(0);
    npp = npp.min(room_live.min(room_total) * 1_000 / (1_000 - ROOT_PERMILLE));
    if nitrogen.is_some() {
        col.n.fill(live);
        npp = col.n.most(live, npp * col.n.speed(live) / 1_000);
    }
    let need = transpiration(npp, &day, days);
    let mut draw = roots.draw(need);
    if let Some(a) = &water { for k in 0..roots.n { if draw[k] > 0 { draw[k] = draw[k].min(a.room(w, col.soil_at(k))) } } }
    let avail: i64 = draw.iter().sum();
    if need > avail { npp = (npp as i128 * avail as i128 / need as i128) as i64 }
    if npp > 0 {
        let root = npp * ROOT_PERMILLE / 1_000;
        let sh = npp - root;
        if let Some(fl) = add_tissue(w, g, GRASS, sh, top, top) {
            f.add(fl);
            live += sh;
            if let Some(fl) = add_tissue(w, top, GRASS, root, top, top) { f.add(fl); col.roots += root }
            if let Some((_, t)) = &mut nitrogen { col.n.grown(live, root, t) }
        }
        // Transpiration: the water need leaves as vapour.
        f.vapour_out += roots.take(w, col, &draw, &mut water);
    }

    // Standing dead grass falls and lies as litter, in the same cell, and
    // rots away there.
    let shoot = w.get(g[0], g[1], g[2]).solid_mass().0;
    let dead = (shoot - live - col.litter).max(0);
    let fall_rate = if mc >= 10_000 { THATCH_FALL_WARM_PER_100K } else if mc <= 5_000 { THATCH_FALL_PER_100K } else { THATCH_FALL_PER_100K + (THATCH_FALL_WARM_PER_100K - THATCH_FALL_PER_100K) * (mc - 5_000) / 5_000 };
    let of = |m: i64, rate: i64| (m as i128 * rate.min(100_000) as i128 * days as i128 / 100_000).min(m as i128) as i64;
    col.litter += of(dead, fall_rate);
    let rots = of(col.litter, LYING_DECAY_PER_100K_C * mc.max(0) / 1_000);
    if stand_ins && rots > 0 {
        let (fl, gone) = respire_as(w, g, GRASS, rots, top);
        f.add(fl);
        col.litter -= gone;
        if let Some((_, t)) = &mut nitrogen { col.n.tie_up(gone, nitrogen::TIED_BY_LEAVES, t) }
    } else if rots > 0 {
        // With the rot layer on, it goes down into the soil, where that acts.
        let before = w.get(g[0], g[1], g[2]).solid_mass().0;
        let _ = move_tissue(w, g, top, GRASS, rots);
        let gone = before - w.get(g[0], g[1], g[2]).solid_mass().0;
        col.litter -= gone;
        // (Where rot tracks that soil, it finds the nitrogen itself.)
        if let Some((s, t)) = &mut nitrogen { if !s.top_tracked { col.n.tie_up(gone, nitrogen::TIED_BY_LEAVES, t) } }
    }
    let shoot = w.get(g[0], g[1], g[2]).solid_mass().0;
    // A wisp of dead grass falls whole into the soil.
    if shoot > 0 && shoot < MIN_SHOOT_UG && live * 10 < shoot {
        let s = w.get(g[0], g[1], g[2]).solid;
        let t = w.get_mut(top[0], top[1], top[2]);
        for k in 0..3 { t.solid[k].0 += s[k].0 }
        w.get_mut(g[0], g[1], g[2]).solid = [fv_core::units::Mass(0); 3];
        if let Some((_, t)) = &mut nitrogen { col.n.found(live, 0, t) }
        live = 0;
        col.litter = 0;
    }
    // The upper half of a tall dead tuft falls like the rest of the straw.
    if let Some(o) = col.straw_over(w) {
        let m = w.get(o[0], o[1], o[2]).solid_mass().0;
        let fall = if m < MIN_SHOOT_UG { m } else { (m as i128 * fall_rate.min(100_000) as i128 * days as i128 / 100_000).min(m as i128) as i64 };
        if fall > 0 { let _ = move_tissue(w, o, top, GRASS, fall); }
        dry_out(w, o, 0, &mut f);
        empty_to_air(w, o);
    }
    // Live tissue kept wet from the soil, dead tissue air-dry: this water is the live share.
    dry_out(w, g, live.min(w.get(g[0], g[1], g[2]).solid_mass().0), &mut f);
    let want = water_for(w.get(g[0], g[1], g[2]).solid_mass().0, live) - wetness(w.get(g[0], g[1], g[2]));
    if want > 0 {
        let draw = roots.draw(want);
        let got = roots.take(w, col, &draw, &mut water);
        w.get_mut(g[0], g[1], g[2]).water.0 += got;
    }
    empty_to_air(w, g);
    col.live = live.min(w.get(g[0], g[1], g[2]).solid_mass().0).max(0);
    col.litter = col.litter.clamp(0, (w.get(g[0], g[1], g[2]).solid_mass().0 - col.live).max(0));
    f
}

/// Lowers a plant cell's water to what `live` µg of live tissue hold; the
/// rest leaves as vapour.
fn dry_out(w: &mut World, at: [usize; 3], live: i64, f: &mut Flows) {
    if w.get(at[0], at[1], at[2]).ice.0 > 0 { crate::book::thaw(w.get_mut(at[0], at[1], at[2])) }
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
    if c.substance != NONE && c.solid_mass().0 == 0 && c.water.0 == 0 && c.ice.0 == 0 { w.get_mut(at[0], at[1], at[2]).substance = NONE }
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
    crate::book::thaw(c);
    let wm = c.water.0 * m / total;
    c.water.0 -= wm;
    let t = w.get_mut(to[0], to[1], to[2]);
    t.substance = GRASS;
    for k in 0..3 { t.solid[k].0 += mv[k] }
    t.water.0 += wm;
    Flows::default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use fv_core::units::celsius;

    /// Growth takes water out of the top cell between the roots reading it and
    /// drinking from it. What they drink must be there when they drink it.
    #[test]
    fn roots_never_drink_water_that_has_gone_since_they_looked() {
        let mut w = World::new(1, 1, 8, 1, celsius(12));
        let subs = w.subs.clone();
        for z in 0..4 { w.set(0, 0, z, Cell::solid_of(SOIL, 1_000, 200, celsius(12), &subs)) }
        w.set(0, 0, 4, Cell::solid_of(GRASS, 436, 477, celsius(12), &subs));
        let col = columns(&w)[0];
        let mut roots = Roots::of(&w, &col);
        let draw = roots.draw(i64::MAX / 2_000);
        assert!(draw[0] > 1_000);
        let top = col.soil_at(0);
        let wilting = room(w.get(top[0], top[1], top[2]), &subs, WILT_PERMILLE);
        w.get_mut(top[0], top[1], top[2]).water.0 = wilting + 10;
        let had: i64 = (0..4).map(|k| { let p = col.soil_at(k); w.get(p[0], p[1], p[2]).water.0 }).sum();
        let got = roots.take(&mut w, &col, &draw, &mut None);
        let has: i64 = (0..4).map(|k| { let p = col.soil_at(k); w.get(p[0], p[1], p[2]).water.0 }).sum();
        assert_eq!(w.get(top[0], top[1], top[2]).water.0, wilting, "the 10 \u{b5}g left above wilting, and no more");
        assert_eq!(had - has, got, "and it says what it got");
    }
}

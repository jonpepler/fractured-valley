//! The live clock: plants in a ticking world (design note §3.2).
//!
//! Every `every` ticks (keyed on `world.tick`, so every peer pulses on the
//! same ticks), each grass column:
//! - reads the visible light the engine's radiation brought to its grass cell
//!   this tick (`Light::incident`) as the sample for the whole interval;
//! - grows from it by the same LUE, temperature and water rules as the growth
//!   clock, taking CO₂ from the grass cell's own air and giving O₂ back to it,
//!   water and minerals from the soil, the energy from the grass cell's heat
//!   (the light it absorbed), all inside the world ([`crate::book::live_edit`]);
//! - keeps its live tissue wet from the soil (sap flow). The engine's own
//!   evaporation from that wet grass is the transpiration, with its latent heat.
//!
//! Known gaps for now: seasons (senescence, spring regrowth) and the litter
//! stand-in run only on the growth clock; this is what the R1 gate compares
//! over a constant-weather span.

use crate::book::*;
use crate::grass::{self, Column};
use crate::nitrogen;
use fv_core::cell::{CHAR, VOLATILE};
use fv_core::rad::absorb_table;
use fv_core::sim::Sim;
use fv_core::substance::*;
use fv_core::units::Fraction;

/// Per-mille of a permeable cell's incident light its blades intercept, from κ.
pub fn intercept_permille(c: &fv_core::cell::Cell, subs: &[Substance]) -> i64 {
    let k = crate::light::kappa(c, subs); // Q16 per metre
    let tau_q16 = k * CELL_MM / 1_000; // across one cell
    let i = (tau_q16 >> 8).clamp(0, 4095) as usize;
    (absorb_table()[i] as u128 * 1_000 / Fraction::ONE.0 as u128) as i64
}

/// Engine ticks in a sim-hour (`fv_core::world::TICK`).
const TICKS_PER_HOUR: u64 = (3_600_000 / fv_core::world::TICK.0) as u64;

/// The least dry matter a pulse lays, µg: 25 µg of grass is 19 volatile,
/// 5 char and 1 mineral, its composition exactly. A pulse's light makes some
/// 8 µg in a cell. Laid as it came, rounded down at every step, that lost a
/// sixth of the growth and left the new grass and roots about a fifth
/// mineral.
const GRAIN: i64 = 25;

/// Dry matter from `uj` µJ of absorbed light, millionths of a µg: `lue`
/// ([`grass::lue_x10k`]) × warmth (‰) × the live share of the shoot × how open its stomata are (‰).
fn grown_pg(uj: i128, lue: i64, ft: i64, live: i64, shoot: i64, status: i64) -> i128 {
    uj * lue as i128 * ft as i128 * status as i128 / 10_000_000_000 * live as i128 / shoot.max(1) as i128
}

/// Two fractions of 2³² for the `n`th pulse at (x, y), to round by. Over any
/// 8 × 8 columns the first takes 64 evenly spread values (ordered dithering,
/// Bayer 1973), so what a patch grows at one pulse adds up right; over the
/// pulses at one column the two fill the unit square evenly (the R2 sequence:
/// steps of 1/ρ and 1/ρ², ρ the plastic number). Nothing to keep or save.
fn turns(x: u16, y: u16, n: u64) -> [u64; 2] {
    let rank = |x: u16, y: u16| (0..3).fold(0u64, |v, k| v << 2 | ((x ^ y) as u64 >> k & 1) << 1 | y as u64 >> k & 1);
    [(rank(x, y) << 26).wrapping_add(n.wrapping_mul(3_242_174_889)) & 0xffff_ffff, (rank(y, x) << 26).wrapping_add(n.wrapping_mul(2_447_445_414)) & 0xffff_ffff]
}
/// `amount` in whole grains of `grain`, rounded up if `turn` says so.
fn grains(amount: i128, grain: i128, turn: u64) -> i64 { ((amount.max(0) + (grain * turn as i128 >> 32)) / grain) as i64 }

/// Tallies for comparison with the growth clock.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub struct LiveTally {
    pub pulses: u64,
    /// PAR absorbed by grass, µJ (as sampled).
    pub absorbed_uj: i128,
    /// Dry matter fixed, µg.
    pub fixed: i128,
    /// Water moved from soil into grass cells (sap flow), µg.
    pub sap: i128,
    pub undone: u64,
}

/// One pulse for every grass column, if `sim.world.tick` is a pulse tick.
/// Call between ticks.
///
/// `nitrogen` counts what the grass takes and loses of it, from ground rot
/// doesn't track; None: it never runs short ([`crate::flora::Flora::fertilised`]).
/// Not to be used beside a running rot layer: it feeds and ties up on every
/// column as if rot tracked none, so ground both have would count twice.
pub fn pulse(sim: &mut Sim, columns: &mut [Column], every: u64, tally: &mut LiveTally, mut nitrogen: Option<&mut nitrogen::Tally>) {
    if sim.world.tick % every != 0 { return }
    sim.sync();
    tally.pulses += 1;
    let subs = sim.world.subs.clone();
    let ab = crate::light::absorptance_permille(&subs[GRASS as usize]);
    let full = subs[GRASS as usize].full_mass.0;
    // How well leaves use light goes by the day's sunshine, which a tick can't
    // know: taken as twelve hours of the sky's light now. Exact for steady
    // light over a 12-hour day; for a sun that climbs and sinks over H hours,
    // 0.81 H would be (8/π² of it: 13 h in June, 10 h in March).
    let lue = grass::lue_x10k(fv_core::rad::daylight_w_m2(&sim.sky) * 12 * 3_600);
    for col in columns.iter_mut() {
        if col.soil == 0 || !col.has_grass(&sim.world) { continue }
        let g = col.grass_at();
        let top = col.soil_at(0);
        // Grass on ground held at 40 cm waits with it, as on the growth clock.
        if !crate::book::editable(sim, g) || !crate::book::editable(sim, top) { continue }
        let gi = sim.world.idx(g[0], g[1], g[2]);
        let cell = sim.world.cells[gi];
        // Visible light arriving this tick (µJ), intercepted and absorbed, × the interval.
        let inc: i64 = sim.light.incident[gi].iter().sum();
        let absorbed_uj = inc as i128 * intercept_permille(&cell, &subs) as i128 / 1_000 * ab as i128 / 1_000 * every as i128;
        tally.absorbed_uj += absorbed_uj;
        let mc = (cell.gas_temperature().0 - 273_150) as i64;
        // Ten days' warmth isn't known here: the air's now (known gap).
        let ft = grass::f_warm(mc);
        let shoot = cell.solid_mass().0;
        let mut live = col.live.min(shoot).max(0);
        let soil = grass::Roots::of(&sim.world, col);
        // Live tissue dying into standing dead (leaf turnover, cold,
        // drought), as on the growth clock, booked once a sim-hour. (What the
        // day will draw isn't known here: drought sets in as on a day of 5 mm,
        // [`grass::Roots::of`], so a little early in gentle weather.)
        if let Some(t) = &mut nitrogen { col.n.found(col.live, live, t) }
        if sim.world.tick % TICKS_PER_HOUR < every {
            let dies = grass::dying(live, mc, None, soil.thirst(), 1) / 24;
            // Roots die too, and stay where they are as litter.
            let turn = col.roots * if nitrogen.is_some() { grass::WILD_ROOT_TURNOVER_PER_100K } else { grass::ROOT_TURNOVER_PER_100K } / 100_000 / 24;
            if let Some(t) = &mut nitrogen {
                let s = nitrogen::supply(&sim.world, col, nitrogen::quiet(), None, live > 0, &subs, 3_600_000);
                col.n.feed(&s, t);
                col.n.tie_up(turn, nitrogen::TIED_BY_ROOTS, t);
                col.n.die(live, dies, t);
                col.n.fill(live - dies);
            }
            live -= dies;
            col.roots -= turn;
        }
        // Wilting: stomata close as the live tissue's water falls below half
        // of what it holds when turgid; growth scales down to nothing.
        let turgid = grass::water_for(shoot, live).max(1);
        let status = (grass::wetness(&cell) * 2_000 / turgid).clamp(0, 1_000);
        // What this pulse's light makes, in whole grains (see [`GRAIN`]).
        let turn = turns(col.x, col.y, sim.world.tick / every);
        // Short of nitrogen, it makes less of it.
        let fed = if nitrogen.is_some() { col.n.speed(live) } else { 1_000 };
        let mut npp = grains(grown_pg(absorbed_uj, lue, ft, live, shoot, status) * fed as i128 / 1_000, GRAIN as i128 * 1_000_000, turn[0]) * GRAIN;
        let room_live = (full - live).max(0);
        let room_total = (grass::MAX_STANDING * full - shoot).max(0);
        npp = npp.min(room_live.min(room_total) * 1_000 / (1_000 - grass::ROOT_PERMILLE));
        if nitrogen.is_some() { npp = col.n.most(live, npp) }
        // Each cell's draw is rounded down: that isn't a shortage.
        let avail = soil.draw(npp * grass::TRANSPIRATION_RATIO).iter().sum::<i64>() + grass::ROOT_CELLS as i64;
        if npp * grass::TRANSPIRATION_RATIO > avail { npp = avail / grass::TRANSPIRATION_RATIO }
        // CO₂ from the grass cell's own air, at most 3/4 of it.
        let co2_have = cell.gas[Gas::CarbonDioxide as usize].0 * 3 / 4;
        let co2_per = fixation(1_000).co2_in; // per mg of organic
        let organic_share = { let c = subs[GRASS as usize].composition; c[VOLATILE] + c[CHAR] };
        let max_by_co2 = co2_have * 1_000 / co2_per.max(1) * 1_000 / organic_share;
        npp = npp.min(max_by_co2).max(0) / GRAIN * GRAIN;
        let root = grains((npp * grass::ROOT_PERMILLE) as i128, GRAIN as i128 * 1_000, turn[1]) * GRAIN;
        // The water its blades will want once it has grown, and so the cells
        // this pulse touches: its own, the top one when it grows, and those
        // its roots draw from. Nothing to do: no edit.
        let sh = npp - root;
        let mut sap_draw = soil.draw(grass::water_for(shoot + sh, live + sh) - grass::wetness(&cell));
        // The top two cells hold 70 % of the roots and give every pulse. The
        // rest take turns, one a pulse, each for all their turns at once:
        // the same water in the end, for a third of the cells to book.
        let deep = (col.soil as usize).min(grass::ROOT_CELLS).saturating_sub(2) as u64;
        if deep > 1 {
            let turn = ((sim.world.tick / every + col.x as u64 + col.y as u64) % deep) as usize + 2;
            for k in 2..grass::ROOT_CELLS { sap_draw[k] = if k == turn { sap_draw[k] * deep as i64 } else { 0 } }
        }
        let mut cells = [g; crate::book::LIVE_CELLS];
        let mut n = 1; // Its own cell first: it pays.
        for k in 0..(col.soil as usize).min(grass::ROOT_CELLS) {
            if sap_draw[k] > 0 || (k == 0 && npp > 0) { cells[n] = col.soil_at(k); n += 1 }
        }
        if n == 1 { col.live = live; col.mark_living(&mut sim.world); continue }
        let c0 = *col;
        let mut fixed = 0i64;
        let mut root_added = 0i64;
        let mut sap = 0i64;
        let r = live_edit_with(sim, &subs, &cells[..n], 0, |w| {
            if npp > 0 {
                for (at, m) in [(g, sh), (top, root)] {
                    if m == 0 { continue }
                    if let Some(fl) = add_tissue(w, at, GRASS, m, top, top) {
                        if at == top { root_added += m }
                        // The air side of fixation happens in the grass cell.
                        let got = take_gas(w, g, Gas::CarbonDioxide, fl.co2_in);
                        assert_eq!(got, fl.co2_in, "CO₂ was checked");
                        put_gas(w, g, Gas::Oxygen, fl.o2_out);
                        fixed += m;
                    }
                }
            }
            // Sap flow: keep live tissue wet (the engine evaporates it).
            let c = *w.get(g[0], g[1], g[2]);
            let want = grass::water_for(c.solid_mass().0, live + fixed - root_added) - grass::wetness(&c);
            if want > 0 {
                let got = soil.sip(w, &c0, &sap_draw);
                w.get_mut(g[0], g[1], g[2]).water.0 += got;
                sap = got;
            }
            Flows::default()
        });
        match r {
            Ok(_) => { tally.fixed += fixed as i128; tally.sap += sap as i128; col.roots += root_added; if let (Some(t), true) = (&mut nitrogen, fixed > 0) { col.n.grown(live + fixed - root_added, root_added, t) } col.live = (live + fixed - root_added).min(sim.world.get(g[0], g[1], g[2]).solid_mass().0) }
            // (What died has died: its nitrogen is out of the shoots already.)
            Err(_) => { tally.undone += 1; if nitrogen.is_some() { col.live = live } }
        }
        col.mark_living(&mut sim.world);
    }
}

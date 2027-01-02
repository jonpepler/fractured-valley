//! Booking: every gram a plant gains or loses is a transfer, counted exactly.
//!
//! Plant tissue is ordinary engine matter (see the crate docs). A plant
//! step changes a handful of cells. [`clock_edit`] snapshots them, lets the
//! step change their masses, puts each cell back at the temperatures it had,
//! and books everything that crossed into or out of the world against the
//! [`fv_core::ledger::Books`] stores that already exist:
//!
//! - CO₂ taken from the air, O₂ given back, water transpired or rained:
//!   `climate_gas` (the atmosphere at large; positive = the world lost it);
//! - the chemical energy new tissue stores: `radiation_in` (sunlight, capped
//!   by what the leaves absorbed);
//! - every other energy change (sensible heat of moved matter, respiration
//!   heat): `climate_thermal`, so cells keep their temperatures while the
//!   fine physics is held (the growth clock, design note §3.2).
//!
//! Mass is checked exactly: the cells' mass change must equal the flows the
//! step declared, or the step is undone and reported as a bug.

use fv_core::cell::*;
use fv_core::ledger::Totals;
use fv_core::sim::Sim;
use fv_core::substance::*;
use fv_core::units::*;
use fv_core::world::World;

/// Matter a step exchanged with the atmosphere (µg; positive as named).
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub struct Flows {
    /// CO₂ taken from the air into tissue.
    pub co2_in: i64,
    /// O₂ given back to the air (negative: taken, as respiration does).
    pub o2_out: i64,
    /// Water given to the air as vapour (negative: rain received).
    pub vapour_out: i64,
}

impl Flows {
    /// The net mass the world gained.
    pub fn net_in(&self) -> i64 { self.co2_in - self.o2_out - self.vapour_out }
    pub fn add(&mut self, o: Flows) { self.co2_in += o.co2_in; self.o2_out += o.o2_out; self.vapour_out += o.vapour_out }
}

/// Organic matter (volatile + char) of mass `d` µg made from CO₂ and water
/// as CH₂O: CO₂ 44, H₂O 18 → CH₂O 30 + O₂ 32 per mole. The O₂ is the
/// remainder, so the masses balance exactly whatever the rounding.
pub fn fixation(d: i64) -> Flows {
    let co2 = d * 22 / 15;
    let h2o = d * 9 / 15;
    // H₂O comes from the soil, not the air: the caller removes it from a cell.
    Flows { co2_in: co2, o2_out: co2 + h2o - d, vapour_out: 0 }
}
/// The water `fixation(d)` uses (taken from soil by the caller).
pub fn fixation_water(d: i64) -> i64 { d * 9 / 15 }

/// Respiring organic matter of mass `d` (the exact reverse of [`fixation`]):
/// takes O₂, gives CO₂ and water vapour. All three cross to the air.
pub fn respiration(d: i64) -> Flows {
    let f = fixation(d);
    let h2o = fixation_water(d);
    Flows { co2_in: -f.co2_in, o2_out: -f.o2_out, vapour_out: h2o }
}

/// A dry mass of tissue of `substance`, split by the engine's own
/// composition into [volatile, char, mineral] (mineral takes the rounding).
pub fn tissue_parts(subs: &[Substance], substance: u8, dry: i64) -> [i64; 3] {
    let c = subs[substance as usize].composition;
    let v = dry * c[VOLATILE] / 1000;
    let ch = dry * c[CHAR] / 1000;
    [v, ch, dry - v - ch]
}

/// The temperatures a cell had: gas, surface, core.
#[derive(Copy, Clone, Debug)]
pub struct Temps { pub gas: Temperature, pub skin: Temperature, pub core: Temperature }

pub fn temps_of(c: &Cell, subs: &[Substance], fallback: Temperature) -> Temps {
    let gas = if c.gas_capacity().0 > 0 { c.gas_temperature() } else { fallback };
    if c.solid_capacity(subs).0 <= 0 { return Temps { gas, skin: gas, core: gas } }
    let core = if c.core_capacity(subs).0 > 0 { c.solid_temperature(subs) } else { c.surface_temperature(subs) };
    let skin = if c.skin_capacity(subs).0 > 0 { c.surface_temperature(subs) } else { core };
    Temps { gas, skin, core }
}

/// Set a cell's stores so it sits at `t` with whatever it now holds.
pub fn set_temps(c: &mut Cell, subs: &[Substance], t: Temps) {
    c.energy = c.gas_capacity() * t.gas + c.latent();
    c.skin = c.skin_capacity(subs) * t.skin;
    c.solid_energy = c.core_capacity(subs) * t.core;
}

/// Gives a changed cell the heat of what it gained or lost at `t`, the
/// temperatures it had as `was`. Unlike [`set_temps`] it keeps the part of a
/// millikelvin that `t` can't say, so a cell that didn't change keeps its
/// heat to the µJ.
fn keep_temps(c: &mut Cell, was: &Cell, subs: &[Substance], t: Temps) {
    c.energy = Energy(was.energy.0 + (c.gas_capacity() * t.gas).0 - (was.gas_capacity() * t.gas).0 + c.latent().0 - was.latent().0);
    c.skin = Energy(was.skin.0 + (c.skin_capacity(subs) * t.skin).0 - (was.skin_capacity(subs) * t.skin).0);
    c.solid_energy = Energy(was.solid_energy.0 + (c.core_capacity(subs) * t.core).0 - (was.core_capacity(subs) * t.core).0);
}

/// What a booked step did, for tallies.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub struct Booked {
    pub flows: Flows,
    /// Chemical energy stored (µJ): taken from sunlight.
    pub stored: i128,
    /// Every other energy change, given to (or, negative, taken from) the climate.
    pub to_climate: i128,
}

/// Why a step was undone.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Undone {
    /// It would store more chemical energy than the light it was allowed.
    NotEnoughLight,
    /// It left a store impossible (negative, or pores over-full).
    Impossible,
    /// A cell it would touch is on fire or too hot for living tissue: plants
    /// don't grow, regrow or draw water through a burning cell (tissue dies
    /// above ~55 °C), and skipping time must not change a fire's fuel.
    Hot,
    /// A cell it would touch has no 10 cm cells of its own: its brick is the
    /// generator's or held on the coarse level, where nothing changes its
    /// solids until the engine refines it (fv-core `levels`). Plants there
    /// wait, like the rest of that brick.
    Coarse,
}

/// Can the growth clock change cell `p`? Only a cell of a brick the world
/// holds at 10 cm (every cell of a box without levels).
pub fn editable(sim: &Sim, p: [usize; 3]) -> bool {
    use fv_core::world::B;
    if sim.world.try_idx(p[0], p[1], p[2]).is_none() { return false }
    sim.levels.as_deref().is_none_or(|l| !l.is_coarse_key([(p[0] / B) as i32, (p[1] / B) as i32, (p[2] / B) as i32]))
}

/// Living tissue dies above this (m°C on the engine's kelvin scale: 60 °C).
pub const HOT_LIMIT: Temperature = Temperature(333_150);

/// Whether a cell is lit or any of its stores is past [`HOT_LIMIT`].
pub fn too_hot(c: &Cell, subs: &[Substance], ambient: Temperature) -> bool {
    if c.lit { return true }
    let t = temps_of(c, subs, ambient);
    t.gas > HOT_LIMIT || t.skin > HOT_LIMIT || t.core > HOT_LIMIT
}

/// Runs `step` on the growth clock: the cells at `at` (distinct) may change
/// their masses; `step` returns what it exchanged with the air. The cells are
/// put back at their temperatures and every flow is booked (module docs).
/// Storing more than `light_cap` µJ of chemical energy undoes the step.
///
/// Panics if the cells' mass change differs from the declared flows: that is
/// a bug in the step, never a condition to recover from.
pub fn clock_edit(sim: &mut Sim, at: &[[usize; 3]], light_cap: i128, step: impl FnOnce(&mut World) -> Flows) -> Result<Booked, Undone> {
    if at.iter().any(|&p| !editable(sim, p)) { return Err(Undone::Coarse) }
    let idx: Vec<usize> = at.iter().map(|p| sim.world.idx(p[0], p[1], p[2])).collect();
    if idx.iter().any(|&i| too_hot(&sim.world.cells[i], &sim.world.subs, sim.world.ambient)) { return Err(Undone::Hot) }
    debug_assert!({ let mut s = idx.clone(); s.sort_unstable(); s.windows(2).all(|w| w[0] != w[1]) }, "cells must be distinct");
    let subs = sim.world.subs.clone();
    let ambient = sim.world.ambient;
    let saved: Vec<Cell> = idx.iter().map(|&i| sim.world.cells[i]).collect();
    let before = totals(&saved, &subs);

    let flows = step(&mut sim.world);

    for (k, &i) in idx.iter().enumerate() {
        let t = temps_of(&saved[k], &subs, ambient);
        refreeze(&mut sim.world.cells[i], &saved[k], t.core);
        set_temps(&mut sim.world.cells[i], &subs, t);
    }
    for &i in &idx { fv_core::chem::freeze_and_melt(&mut sim.world.cells[i], &subs) }
    let now: Vec<Cell> = idx.iter().map(|&i| sim.world.cells[i]).collect();
    let after = totals(&now, &subs);
    assert_eq!(after.mass() - before.mass(), flows.net_in() as i128, "a plant step's masses don't match its flows");

    let undo = |sim: &mut Sim| for (k, &i) in idx.iter().enumerate() { sim.world.cells[i] = saved[k] };
    if now.iter().any(|c| fv_core::world::impossible(c, &subs)) { undo(sim); return Err(Undone::Impossible) }
    // (What light stored: not what ice holds, which freezing and thawing change.)
    let ice = |cells: &[Cell]| cells.iter().map(|c| fv_core::substance::ice_chemical(c.ice).0 as i128).sum::<i128>();
    let stored = (after.chemical - ice(&now) - before.chemical + ice(&saved)).max(0);
    if stored > light_cap { undo(sim); return Err(Undone::NotEnoughLight) }
    let de = after.energy() - before.energy();
    let to_climate = stored - de;
    let b = &mut sim.books;
    b.radiation_in += stored;
    b.climate_thermal += to_climate;
    b.climate_gas[Gas::CarbonDioxide as usize] -= flows.co2_in as i128;
    b.climate_gas[Gas::Oxygen as usize] += flows.o2_out as i128;
    b.climate_gas[Gas::Vapour as usize] += flows.vapour_out as i128;
    Ok(Booked { flows, stored, to_climate })
}

/// All a cell's ice counted as liquid water, for a step that takes the cell's
/// matter away or dries it: [`refreeze`] makes what stays ice again.
pub(crate) fn thaw(c: &mut Cell) { c.water += c.ice; c.ice = Mass(0) }

/// A changed cell's water as its temperature `t`, which it keeps, has it (`was`:
/// the cell before): all ice below 0 °C where nothing was liquid, what came in
/// too; else as much ice as there was, or as there is water left, so that what
/// a step took was liquid first. (Without it, a day's drying of frozen grass
/// thawed all its ice, and brought it from −10 to 0 °C.)
pub(crate) fn refreeze(c: &mut Cell, was: &Cell, t: Temperature) {
    if c.water.0 <= 0 && c.ice.0 <= 0 { return }
    let wet = c.water + c.ice;
    c.ice = if t < fv_core::chem::MELT && was.water.0 == 0 { wet } else { was.ice.min(wet) };
    c.water = wet - c.ice;
}

fn totals(cells: &[Cell], subs: &[Substance]) -> Totals {
    let mut t = Totals::default();
    for c in cells { t.add(c, subs) }
    t
}

/// Adds `dry` µg of tissue of `substance` to `c` (the cell's own substance
/// becomes `substance` if it had none). Returns the flows for the organic
/// part; the mineral part is taken from `mineral_from` (a soil cell), and
/// the water fixation needs from `water_from`. Returns None (changing
/// nothing) if the sources are short.
pub fn add_tissue(w: &mut World, at: [usize; 3], substance: u8, dry: i64, mineral_from: [usize; 3], water_from: [usize; 3]) -> Option<Flows> {
    if dry <= 0 { return Some(Flows::default()) }
    let parts = tissue_parts(&w.subs, substance, dry);
    let organic = parts[VOLATILE] + parts[CHAR];
    let water = fixation_water(organic);
    {
        let m = w.get(mineral_from[0], mineral_from[1], mineral_from[2]);
        if m.solid[MINERAL].0 < parts[MINERAL] { return None }
        let s = w.get(water_from[0], water_from[1], water_from[2]);
        if s.water.0 < water { return None }
    }
    w.get_mut(mineral_from[0], mineral_from[1], mineral_from[2]).solid[MINERAL].0 -= parts[MINERAL];
    w.get_mut(water_from[0], water_from[1], water_from[2]).water.0 -= water;
    let c = w.get_mut(at[0], at[1], at[2]);
    if c.substance == NONE { c.substance = substance }
    c.solid[VOLATILE].0 += parts[VOLATILE];
    c.solid[CHAR].0 += parts[CHAR];
    c.solid[MINERAL].0 += parts[MINERAL];
    Some(fixation(organic))
}

/// Takes up to `dry` µg of tissue out of `c` in its composition's
/// proportions (never more than is there in any part), respiring the organic
/// part to the air and returning the mineral part to `mineral_to`. Returns
/// the flows and the dry mass actually removed.
pub fn respire_tissue(w: &mut World, at: [usize; 3], dry: i64, mineral_to: [usize; 3]) -> (Flows, i64) {
    let sub = w.get(at[0], at[1], at[2]).substance;
    respire_as(w, at, sub, dry, mineral_to)
}

/// [`respire_tissue`] for tissue of substance `as_sub` held in another
/// cell (roots and litter of `as_sub` in a soil cell).
pub fn respire_as(w: &mut World, at: [usize; 3], as_sub: u8, dry: i64, mineral_to: [usize; 3]) -> (Flows, i64) {
    if dry <= 0 { return (Flows::default(), 0) }
    let have = w.get(at[0], at[1], at[2]).solid;
    let want = tissue_parts(&w.subs, as_sub, dry);
    let take = [want[0].min(have[0].0), want[1].min(have[1].0), want[2].min(have[2].0)];
    let c = w.get_mut(at[0], at[1], at[2]);
    for k in 0..3 { c.solid[k].0 -= take[k] }
    w.get_mut(mineral_to[0], mineral_to[1], mineral_to[2]).solid[MINERAL].0 += take[MINERAL];
    (respiration(take[VOLATILE] + take[CHAR]), take[0] + take[1] + take[2])
}

/// Moves `m` µg of liquid water from one cell to another (capped by what
/// `from` holds and the room `to` has). Returns what moved.
pub fn move_water(w: &mut World, from: [usize; 3], to: [usize; 3], m: i64) -> i64 {
    let subs = &w.subs;
    let have = w.get(from[0], from[1], from[2]).water.0;
    let t = w.get(to[0], to[1], to[2]);
    let room = (t.water_capacity(subs).0 - t.water.0 - t.ice.0).max(0);
    let m = m.min(have).min(room).max(0);
    w.get_mut(from[0], from[1], from[2]).water.0 -= m;
    w.get_mut(to[0], to[1], to[2]).water.0 += m;
    m
}

/// Moves `dry` µg of tissue of `as_sub`'s composition from one cell to
/// another (litter falling, roots sending reserves up). Moves nothing and
/// returns false if `from` lacks any part.
pub fn move_tissue(w: &mut World, from: [usize; 3], to: [usize; 3], as_sub: u8, dry: i64) -> bool {
    if dry <= 0 { return true }
    let parts = tissue_parts(&w.subs, as_sub, dry);
    let have = w.get(from[0], from[1], from[2]).solid;
    if (0..3).any(|k| have[k].0 < parts[k]) { return false }
    let f = w.get_mut(from[0], from[1], from[2]);
    for k in 0..3 { f.solid[k].0 -= parts[k] }
    let t = w.get_mut(to[0], to[1], to[2]);
    for k in 0..3 { t.solid[k].0 += parts[k] }
    true
}

/// Runs `step` in a ticking world (the live clock): the cells at `at` may
/// exchange matter only among themselves (the step's flows must be zero).
/// Each cell is put back at its temperatures, and the energy that took (the
/// chemical energy new tissue stores, the sensible heat of moved matter) is
/// paid from the thermal stores of cell `at[payer]`, which absorbed the
/// light (design note §3.1; engine worker, 22 Dec: never book it as
/// radiation again). Undone if the payer can't pay or a store goes impossible.
pub fn live_edit(sim: &mut Sim, at: &[[usize; 3]], payer: usize, step: impl FnOnce(&mut World) -> Flows) -> Result<Booked, Undone> {
    let subs = sim.world.subs.clone();
    live_edit_with(sim, &subs, at, payer, step)
}

/// The most cells [`live_edit_with`] takes at once.
pub const LIVE_CELLS: usize = crate::grass::ROOT_CELLS + 1;

/// [`live_edit`] with the world's substance table in hand (`subs`): a pulse
/// makes thousands of small edits, and copying the table for each cost more
/// than the edit.
pub fn live_edit_with(sim: &mut Sim, subs: &[Substance], at: &[[usize; 3]], payer: usize, step: impl FnOnce(&mut World) -> Flows) -> Result<Booked, Undone> {
    assert!(at.len() <= LIVE_CELLS, "{} cells in one live edit", at.len());
    if at.iter().any(|&p| !editable(sim, p)) { return Err(Undone::Coarse) }
    let ambient = sim.world.ambient;
    // Each cell as it was, and its temperatures, read once.
    let mut saved: [(usize, Cell, Temps); LIVE_CELLS] = [(0, Cell::default(), Temps { gas: ambient, skin: ambient, core: ambient }); LIVE_CELLS];
    for (k, p) in at.iter().enumerate() {
        let i = sim.world.idx(p[0], p[1], p[2]);
        let c = sim.world.cells[i];
        let t = temps_of(&c, subs, ambient);
        if c.lit || t.gas > HOT_LIMIT || t.skin > HOT_LIMIT || t.core > HOT_LIMIT { return Err(Undone::Hot) }
        saved[k] = (i, c, t);
    }
    let saved = &saved[..at.len()];
    let flows = step(&mut sim.world);
    assert_eq!(flows, Flows::default(), "a live-clock step must not exchange with the climate");
    // What changed, cell by cell.
    let (mut mass, mut owe, mut stored) = (0i128, 0i128, 0i128);
    let mut bad = false;
    for (i, was, t) in saved {
        let c = &mut sim.world.cells[*i];
        if c == was { continue }
        // (Not `set_temps`: many times a minute, the fraction of a millikelvin
        // it drops in each soil cell would add up to a flow of heat into the
        // grass, which pays or gets the difference.)
        keep_temps(c, was, subs, *t);
        if c.solid == was.solid && c.gas == was.gas && c.ice == was.ice {
            // Only water came or went: its mass and its heat.
            mass += (c.water.0 - was.water.0) as i128;
            owe += (c.energy.0 - was.energy.0) as i128 + (c.skin.0 - was.skin.0) as i128 + (c.solid_energy.0 - was.solid_energy.0) as i128;
        } else {
            let (mut a, mut b) = (Totals::default(), Totals::default());
            a.add(c, subs);
            b.add(was, subs);
            mass += a.mass() - b.mass();
            owe += a.energy() - b.energy();
            stored += a.chemical - b.chemical;
        }
        bad |= fv_core::world::impossible(c, subs);
    }
    assert_eq!(mass, 0, "a live-clock step moved mass in or out");
    // Pay the difference from the payer: solid core, then skin, then gas sensible heat.
    let p = saved[payer].0;
    {
        let c = &mut sim.world.cells[p];
        let latent = c.latent().0 as i128;
        let stores: [&mut Energy; 3] = [&mut c.solid_energy, &mut c.skin, &mut c.energy];
        let floors = [0i128, 0, latent];
        for (s, fl) in stores.into_iter().zip(floors) {
            if owe == 0 { break }
            let avail = s.0 as i128 - fl;
            let take = if owe > 0 { owe.min(avail.max(0)) } else { owe };
            s.0 -= take as i64;
            owe -= take;
        }
    }
    if owe != 0 || bad || fv_core::world::impossible(&sim.world.cells[p], subs) {
        for (i, c, _) in saved { sim.world.cells[*i] = *c }
        return Err(Undone::Impossible);
    }
    Ok(Booked { flows, stored: stored.max(0), to_climate: 0 })
}

/// Takes up to `m` µg of a gas out of a cell's air (never more than it has).
pub fn take_gas(w: &mut World, at: [usize; 3], gas: Gas, m: i64) -> i64 {
    let c = w.get_mut(at[0], at[1], at[2]);
    let t = m.min(c.gas[gas as usize].0).max(0);
    c.gas[gas as usize].0 -= t;
    t
}
/// Puts `m` µg of a gas into a cell's air.
pub fn put_gas(w: &mut World, at: [usize; 3], gas: Gas, m: i64) { w.get_mut(at[0], at[1], at[2]).gas[gas as usize].0 += m }

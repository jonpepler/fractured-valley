//! Booking: every mass change a rot step makes is an engine transfer,
//! counted exactly by fv-core's own books.
//!
//! Decomposers respire organic matter (a cell's `solid[VOLATILE]`) the way
//! fv-core burns wood gas, slowly: CH₁.₆O₀.₇ + 1.05 O₂ → CO₂ + 0.8 H₂O
//! (`chem::O2_PER_FUEL`, `chem::CO2_SHARE`). The chemical energy that goes,
//! `dm × volatile_chemical` (a higher heating value, water as liquid),
//! becomes heat, of which the new vapour's latent heat is part.
//!
//! Two ways to book a step (design note §2):
//! - **local** (the fast clock): O₂ comes out of the cell's gas, CO₂ and
//!   vapour go into it, and the heat stays in the cell's solid. The engine's
//!   own diffusion, flow and radiation carry it on from there.
//! - **climate** (the slow clock, as WO25's `fv-plants` books growth): the
//!   gases are exchanged with the atmosphere at large (`Books.climate_gas`)
//!   and the cells keep their temperatures, the difference going to
//!   `Books.climate_thermal`.
//!
//! Either way the edit is made by [`edit`], which snapshots the cells,
//! applies the masses, puts each cell back at the temperatures it had, and
//! places the energy left over, so the books close by construction.

use fv_core::cell::*;
use fv_core::chem::{CO2_SHARE, O2_PER_FUEL};
use fv_core::ledger::Totals;
use fv_core::sim::Sim;
use fv_core::substance::*;
use fv_core::units::*;

/// How a step's gases and heat are booked.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Clock {
    /// Gases into and out of the cell, heat into its solid.
    Local,
    /// Gases with the atmosphere at large, cells kept at their temperatures.
    Climate,
}

/// The gases a step takes and gives (µg): O₂ taken; CO₂, vapour and
/// burnable gas given.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub struct Gases { pub o2: i64, pub co2: i64, pub vapour: i64, pub fuel: i64 }

impl Gases {
    fn add(self, o: Gases) -> Gases { Gases { o2: self.o2 + o.o2, co2: self.co2 + o.co2, vapour: self.vapour + o.vapour, fuel: self.fuel + o.fuel } }
}

/// Respiring `dm` µg of organic matter: `dm + o2 == co2 + vapour` exactly.
pub fn respiration(dm: i64) -> Gases {
    let o2 = dm * O2_PER_FUEL / 1_000;
    let products = dm + o2;
    let co2 = products * CO2_SHARE / 1_000;
    Gases { o2, co2, vapour: products - co2, fuel: 0 }
}

/// Share of fermented matter given off as burnable gas, per mille. Rot
/// without oxygen (putrefaction, methanogenesis) keeps ~95 % of the
/// substrate's chemical energy in its gases and releases ~5 % as heat
/// (decomposition note §7). The engine has no methane species, so the gas
/// is booked as its wood gas (`Gas::Fuel`, 16 MJ/kg): 0.95 × 15.6 / 16 =
/// 926 ‰ by mass, the rest CO₂. A labelled stand-in: the right energy and
/// a burnable, swelling gas (bloat), not the right molecules.
pub const FERMENT_FUEL_PERMILLE: i64 = 926;

/// Fermenting `dm` µg: no O₂, `dm == fuel + co2` exactly.
pub fn fermentation(dm: i64) -> Gases {
    let fuel = dm * FERMENT_FUEL_PERMILLE / 1_000;
    Gases { o2: 0, co2: dm - fuel, vapour: 0, fuel }
}

/// The largest dm whose respiration the O₂ `o2` µg can feed.
pub fn respirable(o2: i64) -> i64 { if o2 <= 0 { 0 } else { o2 * 1_000 / O2_PER_FUEL } }

/// A mass change to one cell, as the rot step asks for it.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub struct Change {
    /// Organic matter respired to gas with O₂ (µg, ≥ 0).
    pub respired: i64,
    /// Organic matter fermented to gas without O₂ (µg, ≥ 0).
    pub fermented: i64,
    /// Organic N mineralised into the mineral part (µg; negative: mineral N
    /// immobilised into organic matter).
    pub mineralised: i64,
}

/// What a booked edit did.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub struct Booked {
    pub gases: Gases,
    /// Heat released (µJ): chemical energy that became thermal.
    pub heat: i128,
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

/// Sets a cell's stores so it sits at `t` with whatever it now holds.
pub fn set_temps(c: &mut Cell, subs: &[Substance], t: Temps) {
    c.energy = c.gas_capacity() * t.gas + c.latent();
    c.skin = c.skin_capacity(subs) * t.skin;
    c.solid_energy = c.core_capacity(subs) * t.core;
}

fn energy_of(c: &Cell, subs: &[Substance]) -> i128 {
    let mut t = Totals::default();
    t.add(c, subs);
    t.energy()
}

/// Gives `e` µJ (may be negative) to a cell's solid, surface and core in
/// proportion to their heat capacities (so neither jumps against the other),
/// or to its gas if it has no solid. Returns what it could not place without
/// making a store negative (zero unless `e` is negative and larger than the
/// cell's heat).
fn place_heat(c: &mut Cell, subs: &[Substance], e: i128) -> i128 {
    let (cs, ct) = (c.skin_capacity(subs).0 as i128, c.solid_capacity(subs).0 as i128);
    if ct > 0 {
        let to_skin = if cs > 0 { e * cs / ct } else { 0 };
        let to_core = e - to_skin;
        let skin = c.skin.0 as i128 + to_skin;
        let core = c.solid_energy.0 as i128 + to_core;
        if skin >= 0 && core >= 0 {
            c.skin = Energy(skin as i64);
            c.solid_energy = Energy(core as i64);
            return 0;
        }
    }
    let gas = c.energy.0 as i128 + e;
    if gas >= c.latent().0 as i128 { c.energy = Energy(gas as i64); return 0 }
    e
}

/// Applies `ch` to the cell at `at` and books it (module docs).
/// `Local` steps are limited by the cell's O₂: the caller passes a
/// `respired` no larger than [`respirable`] of it. Returns None, changing
/// nothing, if the change is impossible (not enough organic or mineral
/// matter, or not enough O₂ for a local step).
pub fn edit(sim: &mut Sim, at: [usize; 3], ch: Change, clock: Clock) -> Option<Booked> {
    let subs = &sim.world.subs;
    let before = *sim.world.get(at[0], at[1], at[2]);
    if ch.respired < 0 || ch.fermented < 0 { return None }
    let organic_out = ch.respired + ch.fermented + ch.mineralised;
    if organic_out > before.solid[VOLATILE].0 || -ch.mineralised > before.solid[MINERAL].0 { return None }
    let g = respiration(ch.respired).add(fermentation(ch.fermented));
    if clock == Clock::Local && g.o2 > before.gas[Gas::Oxygen as usize].0 { return None }
    let ambient = sim.world.ambient;
    let t = temps_of(&before, subs, ambient);
    let e0 = energy_of(&before, subs);

    let mut c = before;
    c.solid[VOLATILE].0 -= organic_out;
    c.solid[MINERAL].0 += ch.mineralised;
    if clock == Clock::Local {
        c.gas[Gas::Oxygen as usize].0 -= g.o2;
        c.gas[Gas::CarbonDioxide as usize].0 += g.co2;
        c.gas[Gas::Vapour as usize].0 += g.vapour;
        c.gas[Gas::Fuel as usize].0 += g.fuel;
    }
    set_temps(&mut c, subs, t);
    let e1 = energy_of(&c, subs);
    let heat = (Mass(organic_out) * subs[before.substance as usize].volatile_chemical).0 as i128;
    let left = e0 - e1;
    if clock == Clock::Local && place_heat(&mut c, subs, left) != 0 { return None }
    // Check before booking anything, so a refusal leaves no partial entry.
    if fv_core::world::impossible(&c, subs) { return None }
    match clock {
        Clock::Local => {}
        Clock::Climate => {
            // The products leave with their own chemical energy, which the
            // ledger counts through `climate_gas` × `GAS_CHEMICAL`: only the
            // rest is heat given to the climate.
            let carried = g.fuel as i128 * GAS_CHEMICAL[Gas::Fuel as usize].0 as i128;
            let b = &mut sim.books;
            b.climate_thermal += left - carried;
            b.climate_gas[Gas::Oxygen as usize] -= g.o2 as i128;
            b.climate_gas[Gas::CarbonDioxide as usize] += g.co2 as i128;
            b.climate_gas[Gas::Vapour as usize] += g.vapour as i128;
            b.climate_gas[Gas::Fuel as usize] += g.fuel as i128;
        }
    }
    sim.world.set(at[0], at[1], at[2], c);
    Some(Booked { gases: g, heat })
}

/// Changes a cell's substance in place (litter that has become humus turns
/// into soil), keeping its masses and temperatures. A new substance has a
/// different heat capacity, so the energy that leaves over is placed in the
/// solid (`Local`) or booked to the climate.
pub fn convert(sim: &mut Sim, at: [usize; 3], to: u8, clock: Clock) -> bool {
    let subs = &sim.world.subs;
    let before = *sim.world.get(at[0], at[1], at[2]);
    let t = temps_of(&before, subs, sim.world.ambient);
    let e0 = energy_of(&before, subs);
    let mut c = before;
    c.substance = to;
    // The new substance may hold less water in its pores: what it can't hold
    // stays as it would anywhere else, refused here (the caller tries later).
    if c.water.0 > c.water_capacity(subs).0 { return false }
    set_temps(&mut c, subs, t);
    let left = e0 - energy_of(&c, subs);
    if clock == Clock::Local && place_heat(&mut c, subs, left) != 0 { return false }
    if fv_core::world::impossible(&c, subs) { return false }
    if clock == Clock::Climate { sim.books.climate_thermal += left }
    sim.world.set(at[0], at[1], at[2], c);
    true
}

/// Takes `dm` µg of organic matter (its volatile part) out of the cell at
/// `at`, for an eater outside the engine's cells (a scavenger or villager in
/// another layer). The cell keeps its temperatures; the matter's mass and
/// every joule it carried (chemical and sensible) leave the world as a
/// command (`Books.commands`, `Books.commands_mass`), the way fv-core
/// books matter a command places. Returns what was taken.
pub fn take_matter(sim: &mut Sim, at: [usize; 3], dm: i64) -> i64 {
    let subs = &sim.world.subs;
    let before = *sim.world.get(at[0], at[1], at[2]);
    let dm = dm.max(0).min(before.solid[VOLATILE].0);
    if dm == 0 { return 0 }
    let t = temps_of(&before, subs, sim.world.ambient);
    let mut c = before;
    c.solid[VOLATILE].0 -= dm;
    set_temps(&mut c, subs, t);
    if fv_core::world::impossible(&c, subs) { return 0 }
    let de = energy_of(&c, subs) - energy_of(&before, subs);
    sim.books.commands += de;
    sim.books.commands_mass -= dm as i128;
    sim.world.set(at[0], at[1], at[2], c);
    dm
}

/// Moves `dm` µg of mineral matter (mineral N carried in it) from the cell
/// at `from` to the cell at `to` (negative: the other way): fluids
/// leaching down, or fungi drawing N up. Each cell keeps its temperatures;
/// the sensible heat the matter carried is placed in the receiving cell's
/// solid (`Local`) or given to the climate. Returns false, changing
/// nothing, if either cell can't take it.
pub fn move_mineral(sim: &mut Sim, from: [usize; 3], to: [usize; 3], dm: i64, clock: Clock) -> bool {
    if dm == 0 { return true }
    let (from, to, dm) = if dm < 0 { (to, from, -dm) } else { (from, to, dm) };
    let subs = &sim.world.subs;
    let (a0, b0) = (*sim.world.get(from[0], from[1], from[2]), *sim.world.get(to[0], to[1], to[2]));
    if a0.solid[MINERAL].0 < dm || b0.substance == NONE { return false }
    let amb = sim.world.ambient;
    let (ta, tb) = (temps_of(&a0, subs, amb), temps_of(&b0, subs, amb));
    let e0 = energy_of(&a0, subs) + energy_of(&b0, subs);
    let (mut a, mut b) = (a0, b0);
    a.solid[MINERAL].0 -= dm;
    b.solid[MINERAL].0 += dm;
    set_temps(&mut a, subs, ta);
    set_temps(&mut b, subs, tb);
    let left = e0 - energy_of(&a, subs) - energy_of(&b, subs);
    if clock == Clock::Local && place_heat(&mut b, subs, left) != 0 { return false }
    if fv_core::world::impossible(&a, subs) || fv_core::world::impossible(&b, subs) { return false }
    if clock == Clock::Climate { sim.books.climate_thermal += left }
    sim.world.set(from[0], from[1], from[2], a);
    sim.world.set(to[0], to[1], to[2], b);
    true
}

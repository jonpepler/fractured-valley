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
use fv_core::chem::{freeze_and_melt, CO2_SHARE, MELT, O2_PER_FUEL};
use fv_core::ledger::Totals;
use fv_core::ledger::Books;
use fv_core::world::World;
pub use fv_core::hide::{dry_into, keep_surface, shift_solid_heat};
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
pub fn respiration(dm: i64) -> Gases { respiration_with(dm, 1 << 31, WOODY) }

/// How a substance's organic matter burns, fast or slow: the O₂ a gram
/// takes in all, and CO₂'s share of what comes of it (‰).
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Balance { pub o2: i64, pub co2_share: i64 }

/// Wood's, and all else at 15.6 MJ/kg.
pub const WOODY: Balance = Balance { o2: O2_PER_FUEL, co2_share: CO2_SHARE };

/// `s`'s own: what it takes as it turns to gas (`Substance::vapour_burn`)
/// and what the gas takes after, together.
pub fn balance(s: &Substance) -> Balance {
    let [take, co2] = s.vapour_burn;
    if take == 0 { return WOODY }
    let o2 = take + O2_PER_FUEL;
    let co2 = co2 + (1_000 + O2_PER_FUEL) * CO2_SHARE / 1_000;
    Balance { o2, co2_share: (co2 * 1_000 + (1_000 + o2) / 2) / (1_000 + o2) }
}

/// Whether `s`'s organic matter rots to gas without oxygen. Fat doesn't,
/// here: kept from air it lasts, as grave wax (adipocere) does for years.
/// (Labelled: real bacteria turn it to that wax first, and slowly to gas.)
pub fn ferments(s: &Substance) -> bool { s.vapour_burn[0] == 0 }

/// [`respiration`] with its splits rounded by a seeded coin (see
/// `kin::round`) rather than floored: a few µg at a time, flooring would
/// shortchange CO₂ in favour of vapour.
pub fn respiration_with(dm: i64, coin: u32, b: Balance) -> Gases {
    let o2 = crate::kin::round((dm * b.o2) as i128, 1_000, coin) as i64;
    let products = dm + o2;
    let co2 = crate::kin::round((products * b.co2_share) as i128, 1_000, coin.rotate_left(16)) as i64;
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
pub fn fermentation(dm: i64) -> Gases { fermentation_with(dm, 1 << 31) }

/// [`fermentation`] with its split rounded by a seeded coin.
pub fn fermentation_with(dm: i64, coin: u32) -> Gases {
    let fuel = crate::kin::round((dm * FERMENT_FUEL_PERMILLE) as i128, 1_000, coin) as i64;
    Gases { o2: 0, co2: dm - fuel, vapour: 0, fuel }
}

/// The largest dm whose respiration the O₂ `o2` µg can feed.
/// (One µg less than the exact share, since the O₂ split is rounded by a
/// coin and may round up.)
pub fn respirable(o2: i64, b: Balance) -> i64 { if o2 <= 0 { 0 } else { (o2 * 1_000 / b.o2 - 1).max(0) } }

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
    /// The coin that rounds the gas splits (`kin::dither`); any value is
    /// exact, a seeded one is also unbiased.
    pub coin: u32,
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

pub fn energy_of(c: &Cell, subs: &[Substance]) -> i128 {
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

/// The sensible heat `dm` µg of a cell's solid (specific heat `sh`) holds
/// at the solid's mean temperature, µJ: (dm·sh / solid capacity) of the
/// solid's heat. 64-bit and close, not exact: the books stay exact whatever
/// it returns, because exactly this amount is moved from store to store.
pub fn sensible(c: &Cell, subs: &[Substance], dm: i64, sh: i64) -> i64 {
    let cap = c.solid_capacity(subs).0;
    let e = c.skin.0 + c.solid_energy.0;
    if cap <= 0 || e <= 0 || dm <= 0 { return 0 }
    // e · (dm·sh) / cap, in 128 bits: exact to a µJ, and all of the heat
    // when the whole solid goes (review, 22 Dec: a 64-bit shortcut was 19 %
    // off for large changes to small solids).
    let part = dm as i128 * sh as i128;
    // Never more than the solid holds (char's specific heat is lower than
    // the volatile part's, so dm·sh can exceed the capacity).
    (e as i128 * part.min(cap as i128) / cap as i128).min(e as i128) as i64
}

/// The air at large warming a carcass cell back over `dt` ms on the slow
/// clock, through its faces open to the air (`skin` thousandths of a face), after [`dry_off`] took
/// `latent` µJ of evaporative cooling from it this step (`t0`: its solid's
/// temperature before). Cooling and warming are solved together, exactly:
/// the cell relaxes toward the temperature where the air's warming
/// balances the evaporation, T_eq = T_air − L·E/(h·A), with a convective
/// coefficient of 5 W m⁻² K⁻¹ (still air near the ground), so a wet
/// carcass runs a degree or two cooler than the air whatever the step
/// length. Booked to the climate.
///
/// `sun`: µJ of sunlight that warms it over the step ([`sun_on`]).
pub fn rewarm(w: &mut World, books: &mut Books, at: [usize; 3], skin: i64, dt: i64, t0: Temperature, latent: i128, sun: i128) {
    if !writable(w, at) { return }
    let subs = &w.subs;
    let before = *w.get(at[0], at[1], at[2]);
    let cap = before.solid_capacity(subs).0 as i128; // nJ/K
    if cap <= 0 || skin <= 0 || dt <= 0 { return }
    // h·A = 5 W/K/m² × FACE_MM2 mm² per face = 5·FACE_MM2 nJ/(ms·K).
    let ha = 5 * FACE_MM2 as i128 * skin as i128 / 1_000;
    // T_eq (mK) = T_air − (latent/dt) / hA: latent µJ = 1e3 nJ.
    let t_eq = w.ambient.0 as i128 - (latent - sun) * 1_000 * 1_000 / (dt as i128 * ha);
    let x_q32 = ((dt as i128 * ha) << 32) / cap;
    let share = crate::kin::one_minus_exp_q32(x_q32) as i128;
    // The cell's energy should change by C·(T_eq − t0)·share over the step;
    // the evaporation already took `latent`, so the air gives the rest.
    let want = (cap * (t_eq - t0.0 as i128) / 1_000_000) * share >> 32; // µJ
    let q = want + latent;
    if q == 0 { return }
    let mut c = before;
    if (c.skin.0 + c.solid_energy.0) as i128 + q <= 0 { return }
    shift_solid_heat(&mut c, q);
    keep_surface(&before, &mut c, subs);
    // On a frosty day its water freezes, holding it at 0 °C meanwhile.
    freeze_and_melt(&mut c, subs);
    if fv_core::world::impossible(&c, subs) { return }
    books.climate_thermal -= q;
    w.set(at[0], at[1], at[2], c);
}

/// Of the sunlight on a whole coat of fur or feathers, ‰ that warms what is under it:
/// 14 to 22 % for two ground squirrels, one pale and one dark, by how much less heat they
/// had to make in it (Walsberg & Wolf 1995, J. Exp. Biol. 198:1499, read). The rest goes off from the hair.
const THROUGH_COAT: i64 = 180;

/// Sunlight (µJ) that warms a carcass cell over `dt` ms of the slow clock, when `w_m2` falls
/// on open ground (a day's mean, sky's light and all): on its top, as much of it as is skin
/// (`own` ‰, `fv_core::hide::own_skin`). While its skin is whole, what gets through its coat
/// ([`THROUGH_COAT`]); once that has slipped and the hair with it, what its colour doesn't send
/// back, half of which it gives off again as heat radiation (some 5 W m⁻² K⁻¹, as much as to the air, as
/// `fv_core::weather` has a surface's). None if anything
/// but air stands over it. Its sides and slopes are left out.
pub fn sun_on(w: &World, at: [usize; 3], own: i64, w_m2: i64, dt: i64) -> i128 {
    if w_m2 <= 0 || !(at[2] + 1..w.nz).all(|z| w.get(at[0], at[1], z).substance == NONE) { return 0 }
    let c = w.get(at[0], at[1], at[2]);
    // Half of sunlight is infrared.
    let a = w.subs[c.substance as usize].optics.albedo.map(|f| ((f.0 as i128 * 1_000) >> 32) as i64);
    let kept = if c.slipped { (1_000 - (a[0] + (a[1] + a[2] + a[3]) / 3) / 2) / 2 } else { THROUGH_COAT };
    // W/m² × mm² is µW, and × ms nJ.
    w_m2 as i128 * FACE_MM2 as i128 * own as i128 * kept as i128 * dt as i128 / 1_000_000_000
}

/// Rain (`dm` µg of water, at the air's temperature, or 0 °C in frost) soaking into the solid
/// at `at` on the slow clock, taken from the climate. Returns what went in:
/// all of it, or none.
fn soak(w: &mut World, books: &mut Books, at: [usize; 3], dm: i64) -> i64 {
    if dm <= 0 || !writable(w, at) { return 0 }
    let subs = &w.subs;
    let before = *w.get(at[0], at[1], at[2]);
    let mut c = before;
    let heat = (Mass(dm) * WATER_SPECIFIC_HEAT * w.ambient.max(MELT)).0 as i128;
    c.water.0 += dm;
    shift_solid_heat(&mut c, heat);
    keep_surface(&before, &mut c, subs);
    freeze_and_melt(&mut c, subs);
    if fv_core::world::impossible(&c, subs) { return 0 }
    books.climate_gas[Gas::Vapour as usize] -= dm as i128;
    books.climate_thermal -= heat;
    w.set(at[0], at[1], at[2], c);
    dm
}

/// Whether rain gets down to the cell at `at`: through air, and through
/// plants (it drips off leaves and runs down stems), as it does to WO25's
/// columns (`fv_plants::grass::is_plant`). Labelled gap: so a roof built of
/// wood keeps nothing dry.
pub fn rain_reaches(w: &World, at: [usize; 3]) -> bool {
    (at[2] + 1..w.nz).all(|z| { let c = w.get(at[0], at[1], z); matches!(c.substance, GRASS | LEAVES | WOOD | KINDLING) || c.permeable(&w.subs) })
}

/// Rain (`dm` µg) falling on the carcass cell at `top`: it takes up what it
/// can hold ([`tissue_holds`]), then the carcass below it, then the soil
/// under that (40 cm deep, to 62 % of their pores, as [`seep`]'s fluid).
/// The rest runs off, and never comes in. Returns what the carcass took and
/// what the soil did.
pub fn rain_on(w: &mut World, books: &mut Books, top: [usize; 3], dm: i64) -> (i64, i64) {
    let (mut left, mut at) = (dm, top);
    loop {
        let c = *w.get(at[0], at[1], at[2]);
        if !crate::subs::is_tissue(&w.subs, c.substance) { break }
        let room = tissue_holds(&c, &w.subs).min(c.water_capacity(&w.subs).0) - c.water.0 - c.ice.0;
        left -= soak(w, books, at, left.min(room));
        if left <= 0 || at[2] == 0 { return (dm - left, 0) }
        at[2] -= 1;
    }
    let took = dm - left;
    let g = ground_under(w, at);
    for deep in 0..SOAK_CELLS.min(g[2] + 1) {
        let q = [g[0], g[1], g[2] - deep];
        let c = *w.get(q[0], q[1], q[2]);
        if c.substance != SOIL || left <= 0 { break }
        left -= soak(w, books, q, left.min(c.water_capacity(&w.subs).0 * SEEP_TO / 1000 - c.water.0 - c.ice.0));
    }
    (took, dm - left - took)
}

/// [`dry_into`] the air at large, where rot may write.
pub fn dry_off(w: &mut World, books: &mut Books, at: [usize; 3], dm: i64) -> Option<i128> {
    if !writable(w, at) { return None }
    dry_into(w, books, at, dm, None)
}

/// Ammonium (`dn` µg of N, part of the cell's `solid[MINERAL]`) escaping
/// to the air as ammonia. The engine has no ammonia gas, so the N joins
/// the gas as nitrogen: its mass and its sensible heat are exact, and it
/// is as unreactive there as ammonia, quickly diluted in open air, is to
/// everything the engine models. On the fast clock it joins the cell's
/// gas; on the slow clock, the air at large. Returns whether it was booked.
pub fn volatilise(w: &mut World, books: &mut Books, at: [usize; 3], dn: i64, clock: Clock) -> bool {
    if !writable(w, at) { return false }
    let subs = &w.subs;
    let before = *w.get(at[0], at[1], at[2]);
    if dn <= 0 || dn > before.solid[MINERAL].0 { return false }
    let s = &subs[before.substance as usize];
    // On the slow clock the cell keeps its temperature: the N's own
    // sensible heat goes with it. On the fast clock the gas takes the N at
    // the solid's temperature at a gas's specific heat; the rest of the
    // N's heat stays in the solid.
    let sh = if clock == Clock::Local { fv_core::substance::GAS_SPECIFIC_HEAT[Gas::Nitrogen as usize].0 } else { s.specific_heat.0 };
    let sens = Energy(sensible(&before, subs, dn, sh));
    let mut c = before;
    c.solid[MINERAL].0 -= dn;
    shift_solid_heat(&mut c, -(sens.0 as i128));
    if clock == Clock::Local {
        c.gas[Gas::Nitrogen as usize].0 += dn;
        c.energy.0 += sens.0;
    }
    keep_surface(&before, &mut c, subs);
    if fv_core::world::impossible(&c, subs) { return false }
    if clock == Clock::Climate {
        books.climate_gas[Gas::Nitrogen as usize] += dn as i128;
        books.climate_thermal += sens.0 as i128;
    }
    w.set(at[0], at[1], at[2], c);
    true
}

/// Urea by mass, ‰₀ (60.06 g/mol) breaking down with water: CO(NH₂)₂ + H₂O →
/// 2 NH₃ + CO₂. A gram takes 0.30 g of water and gives 0.733 g of carbon
/// dioxide; the ammonia, 0.57 g, stays.
const UREA_WATER: i128 = 3_000;
const UREA_CO2: i128 = 7_328;

/// The most urea (µg) the water in a cell can break down ([`break_urea`]).
pub fn urea_wetted(c: &Cell) -> i64 { (c.water.0.max(0) as i128 * 10_000 / UREA_WATER) as i64 }

/// `urea` µg of urea, lying in a cell as `solid[MINERAL]`, breaks down: its
/// carbon dioxide goes into the soil's own air on the fast clock, to seep out from there,
/// and to the air at large on the slow one, with its sensible heat; what
/// is left of it stays mineral, at the cell's temperature. Urea lies there as
/// mineral matter, which holds no chemical energy in the engine, so the
/// reaction's own heat isn't counted and none is missing from the books.
/// Returns whether it was booked: not if the cell has too little water.
pub fn break_urea(w: &mut World, books: &mut Books, at: [usize; 3], urea: i64, clock: Clock) -> bool {
    if urea <= 0 || !writable(w, at) { return false }
    let subs = &w.subs;
    let before = *w.get(at[0], at[1], at[2]);
    let of = |share: i128| (urea as i128 * share / 10_000) as i64;
    let (water, co2) = (of(UREA_WATER), of(UREA_CO2));
    if urea > before.solid[MINERAL].0 || water > before.water.0 { return false }
    // The gas takes the heat it holds at the soil's warmth; on the slow clock, all that
    // the matter and the water held, so that the cell keeps its temperature.
    let sens = if clock == Clock::Local { sensible(&before, subs, co2, GAS_SPECIFIC_HEAT[Gas::CarbonDioxide as usize].0) } else {
        sensible(&before, subs, co2 - water, subs[before.substance as usize].specific_heat.0) + sensible(&before, subs, water, WATER_SPECIFIC_HEAT.0)
    };
    let mut c = before;
    c.solid[MINERAL].0 -= co2 - water;
    c.water.0 -= water;
    shift_solid_heat(&mut c, -(sens as i128));
    if clock == Clock::Local {
        c.gas[Gas::CarbonDioxide as usize].0 += co2;
        c.energy.0 += sens;
    }
    keep_surface(&before, &mut c, subs);
    if fv_core::world::impossible(&c, subs) { return false }
    if clock == Clock::Climate {
        books.climate_gas[Gas::CarbonDioxide as usize] += co2 as i128;
        books.climate_thermal += sens as i128;
    }
    w.set(at[0], at[1], at[2], c);
    true
}

/// Oxygen that carbon takes to carbon dioxide, ‰ of its mass: 32 to 12.
const O2_FOR_CARBON: i64 = 2_667;

/// Breathes out up to `most` µg of the char at `at`, which is carbon: oxygen in,
/// carbon dioxide out, its heat as [`edit`]'s. On the fast clock no more than the
/// oxygen there allows (the rest waits). Returns how much went.
pub fn breathe_char(w: &mut World, books: &mut Books, at: [usize; 3], most: i64, coin: u32, clock: Clock) -> i64 {
    if !writable(w, at) { return 0 }
    let subs = &w.subs;
    let before = *w.get(at[0], at[1], at[2]);
    let mut dm = most.min(before.solid[CHAR].0);
    if clock == Clock::Local { dm = dm.min(before.gas[Gas::Oxygen as usize].0 * 1_000 / O2_FOR_CARBON - 1) }
    if dm <= 0 { return 0 }
    let o2 = crate::kin::round((dm * O2_FOR_CARBON) as i128, 1_000, coin) as i64;
    let heat = (Mass(dm) * CHAR_CHEMICAL).0;
    let sens = sensible(&before, subs, dm, CHAR_SPECIFIC_HEAT.0);
    let mut c = before;
    c.solid[CHAR].0 -= dm;
    shift_solid_heat(&mut c, -(sens as i128));
    if clock == Clock::Local {
        c.gas[Gas::Oxygen as usize].0 -= o2;
        c.gas[Gas::CarbonDioxide as usize].0 += dm + o2;
        c.energy.0 += sens;
        if c.solid_capacity(subs).0 > 0 { shift_solid_heat(&mut c, heat as i128) } else { c.energy.0 += heat }
    }
    keep_surface(&before, &mut c, subs);
    if fv_core::world::impossible(&c, subs) { return 0 }
    if clock == Clock::Climate {
        books.climate_thermal += heat as i128 + sens as i128;
        books.climate_gas[Gas::Oxygen as usize] -= o2 as i128;
        books.climate_gas[Gas::CarbonDioxide as usize] += (dm + o2) as i128;
    }
    w.set(at[0], at[1], at[2], c);
    dm
}

/// Applies `ch` to the cell at `at` and books it (module docs).
/// `Local` steps are limited by the cell's O₂: the caller passes a
/// `respired` no larger than [`respirable`] of it. Returns None, changing
/// nothing, if the change is impossible (not enough organic or mineral
/// matter, or not enough O₂ for a local step).
pub fn edit(w: &mut World, books: &mut Books, at: [usize; 3], ch: Change, clock: Clock) -> Option<Booked> {
    if !writable(w, at) { return None }
    let subs = &w.subs;
    let before = *w.get(at[0], at[1], at[2]);
    if ch.respired < 0 || ch.fermented < 0 { return None }
    let to_gas = ch.respired + ch.fermented;
    let organic_out = to_gas + ch.mineralised;
    if organic_out > before.solid[VOLATILE].0 || -ch.mineralised > before.solid[MINERAL].0 { return None }
    let s = &subs[before.substance as usize];
    if ch.fermented > 0 && !ferments(s) { return None }
    let g = respiration_with(ch.respired, ch.coin, balance(s)).add(fermentation_with(ch.fermented, ch.coin.rotate_left(8)));
    if clock == Clock::Local && g.o2 > before.gas[Gas::Oxygen as usize].0 { return None }

    // Energy, as direct transfers (each exact; no store is recomputed):
    // - the chemical energy that goes (`heat`, a higher heating value)
    //   becomes thermal;
    // - the matter that turns to gas takes its sensible heat out of the
    //   solid at the solid's mean temperature (as `chem::solid_to_gas`);
    // - mineralised N stays in the solid (volatile and mineral share the
    //   substance's specific heat, so the solid's capacity doesn't move).
    let heat = Mass(organic_out) * s.volatile_chemical;
    let sens = Energy(sensible(&before, subs, to_gas, s.specific_heat.0));

    let mut c = before;
    c.solid[VOLATILE].0 -= organic_out;
    c.solid[MINERAL].0 += ch.mineralised;
    // The leaving matter's sensible heat comes out of the surface and the
    // core in proportion to the heat each holds (each keeps its temperature).
    shift_solid_heat(&mut c, -(sens.0 as i128));
    match clock {
        Clock::Local => {
            c.gas[Gas::Oxygen as usize].0 -= g.o2;
            c.gas[Gas::CarbonDioxide as usize].0 += g.co2;
            c.gas[Gas::Vapour as usize].0 += g.vapour;
            c.gas[Gas::Fuel as usize].0 += g.fuel;
            // The gas takes the products' sensible heat and the new vapour's
            // latent heat; the rest of the heat warms the solid (or the gas,
            // if no solid is left to hold it).
            let latent = Mass(g.vapour) * LATENT_HEAT_VAPOUR;
            c.energy.0 += sens.0 + latent.0;
            // The fuel gas keeps its own chemical energy: only the rest is heat.
            let rest = heat.0 - latent.0 - g.fuel * GAS_CHEMICAL[Gas::Fuel as usize].0;
            if c.solid_capacity(subs).0 > 0 && c.skin.0 as i128 + c.solid_energy.0 as i128 + rest as i128 > 0 { shift_solid_heat(&mut c, rest as i128) } else { c.energy.0 += rest }
        }
        Clock::Climate => {}
    }
    // Check before booking anything, so a refusal leaves no partial entry.
    keep_surface(&before, &mut c, subs);
    if fv_core::world::impossible(&c, subs) { return None }
    if clock == Clock::Climate {
        // The cell keeps its temperatures; the heat and the leaving matter's
        // sensible heat go to the climate. The products leave with their own
        // chemical energy, which the ledger counts through `climate_gas` ×
        // `GAS_CHEMICAL`, so that part isn't heat.
        let carried = g.fuel as i128 * GAS_CHEMICAL[Gas::Fuel as usize].0 as i128;
        let b = &mut *books;
        b.climate_thermal += heat.0 as i128 + sens.0 as i128 - carried;
        b.climate_gas[Gas::Oxygen as usize] -= g.o2 as i128;
        b.climate_gas[Gas::CarbonDioxide as usize] += g.co2 as i128;
        b.climate_gas[Gas::Vapour as usize] += g.vapour as i128;
        b.climate_gas[Gas::Fuel as usize] += g.fuel as i128;
    }
    w.set(at[0], at[1], at[2], c);
    Some(Booked { gases: g, heat: heat.0 as i128 })
}

/// Changes a cell's substance in place (litter that has become humus turns
/// into soil), keeping its masses and temperatures. A new substance has a
/// different heat capacity, so the energy that leaves over is placed in the
/// solid (`Local`) or booked to the climate.
pub fn convert(w: &mut World, books: &mut Books, at: [usize; 3], to: u8, clock: Clock) -> bool {
    if !writable(w, at) { return false }
    let subs = &w.subs;
    let before = *w.get(at[0], at[1], at[2]);
    let t = temps_of(&before, subs, w.ambient);
    let e0 = energy_of(&before, subs);
    let mut c = before;
    c.substance = to;
    // The new substance may hold less water in its pores: what it can't hold
    // stays as it would anywhere else, refused here (the caller tries later).
    if c.water.0 + c.ice.0 > c.water_capacity(subs).0 { return false }
    set_temps(&mut c, subs, t);
    // The slow clock leaves a cell's air alone.
    if clock == Clock::Climate { c.energy = before.energy }
    let left = e0 - energy_of(&c, subs);
    if clock == Clock::Local && place_heat(&mut c, subs, left) != 0 { return false }
    keep_surface(&before, &mut c, subs);
    if fv_core::world::impossible(&c, subs) { return false }
    if clock == Clock::Climate { books.climate_thermal += left }
    w.set(at[0], at[1], at[2], c);
    true
}

/// Takes `dm` µg of organic matter (its volatile part), and `char` µg of the
/// char that is as much plant as that, out of the cell at `at`, for an eater outside the engine's cells (a scavenger or villager in
/// another layer). The cell keeps its temperatures; the matter's mass and
/// every joule it carried (chemical and sensible) leave the world as a
/// command (`Books.commands`, `Books.commands_mass`), the way fv-core
/// books matter a command places. Returns what was taken.
pub fn take_matter(w: &mut World, books: &mut Books, at: [usize; 3], dm: i64, char: i64) -> i64 { let (dry, _) = take_wet(w, books, at, dm, char, 0); dry }

/// [`take_matter`], with up to `water` µg of the cell's water, as an eater
/// that holds some takes it. Returns what was taken of each.
pub fn take_wet(w: &mut World, books: &mut Books, at: [usize; 3], dm: i64, char: i64, water: i64) -> (i64, i64) {
    if !writable(w, at) { return (0, 0) }
    let subs = &w.subs;
    let before = *w.get(at[0], at[1], at[2]);
    let dm = dm.max(0).min(before.solid[VOLATILE].0);
    let char = char.max(0).min(before.solid[CHAR].0);
    let water = water.max(0).min(before.water.0);
    if dm == 0 && char == 0 && water == 0 { return (0, 0) }
    // The matter takes its share of the solid's heat, by heat capacity, so
    // the cell keeps its temperatures exactly (no round trip through a
    // temperature, which lost up to a millikelvin a call: a carcass eaten a
    // minute at a time cooled 5 K in a week).
    let mut c = before;
    let cap0 = c.solid_capacity(subs).0 as i128;
    let e = (c.skin.0 + c.solid_energy.0) as i128;
    c.solid[VOLATILE].0 -= dm;
    c.solid[CHAR].0 -= char;
    c.water.0 -= water;
    let cap1 = c.solid_capacity(subs).0 as i128;
    let heat = if cap0 > 0 { (e * (cap0 - cap1) / cap0).min(e) } else { 0 };
    shift_solid_heat(&mut c, -heat);
    keep_surface(&before, &mut c, subs);
    if fv_core::world::impossible(&c, subs) { return (0, 0) }
    let de = energy_of(&c, subs) - energy_of(&before, subs);
    books.commands += de;
    books.commands_mass -= (dm + char + water) as i128;
    w.set(at[0], at[1], at[2], c);
    (dm + char, water)
}

/// Moves `dm` µg of mineral matter (mineral N carried in it) from the cell
/// at `from` to the cell at `to` (negative: the other way): fluids
/// leaching down, or fungi drawing N up. Each cell keeps its temperatures;
/// the sensible heat the matter carried is placed in the receiving cell's
/// solid (`Local`) or given to the climate. Returns false, changing
/// nothing, if either cell can't take it.
pub fn move_mineral(w: &mut World, books: &mut Books, from: [usize; 3], to: [usize; 3], dm: i64, clock: Clock) -> bool {
    if !writable(w, from) || !writable(w, to) { return false }
    if dm == 0 { return true }
    let (from, to, dm) = if dm < 0 { (to, from, -dm) } else { (from, to, dm) };
    let subs = &w.subs;
    let (a0, b0) = (*w.get(from[0], from[1], from[2]), *w.get(to[0], to[1], to[2]));
    if a0.solid[MINERAL].0 < dm || b0.substance == NONE { return false }
    // The matter carries its sensible heat at the source solid's mean
    // temperature, from the source's core (then skin) to the receiver's.
    let sens = Energy(sensible(&a0, subs, dm, subs[a0.substance as usize].specific_heat.0));
    let (mut a, mut b) = (a0, b0);
    a.solid[MINERAL].0 -= dm;
    b.solid[MINERAL].0 += dm;
    shift_solid_heat(&mut a, -(sens.0 as i128));
    shift_solid_heat(&mut b, sens.0 as i128);
    let _ = clock;
    keep_surface(&a0, &mut a, subs);
    keep_surface(&b0, &mut b, subs);
    if fv_core::world::impossible(&a, subs) || fv_core::world::impossible(&b, subs) { return false }
    let _ = books;
    w.set(from[0], from[1], from[2], a);
    w.set(to[0], to[1], to[2], b);
    true
}

/// The ground a carcass's fluids reach from the cell at `at`, just under
/// it: that cell, or, where it is turf or fallen leaves (thin, open matter
/// they run through), the first cell below that isn't, at most two down.
pub fn ground_under(w: &World, at: [usize; 3]) -> [usize; 3] {
    let mut g = at;
    for _ in 0..COVER_CELLS {
        if g[2] == 0 || !matches!(w.get(g[0], g[1], g[2]).substance, GRASS | LEAVES) { break }
        g[2] -= 1;
    }
    g
}

/// The water (µg) a carcass's remains can hold: soft tissue as much as when
/// fresh (2.6 g a gram; 2.3 over the whole body), bone and char 0.3 g a gram.
/// Fat, too, as much as when fresh (`subs::fat`): 150 g to its 980 g of fat a kg.
pub fn tissue_holds(c: &Cell, subs: &[Substance]) -> i64 {
    let v = c.solid[VOLATILE].0 - fv_core::hide::fat_in(c, subs);
    let soft = if crate::subs::is_fat(subs, c.substance) { v * crate::subs::FAT_WATER / 980 } else { v / 10 * 26 };
    soft + (c.solid[CHAR].0 + c.solid[MINERAL].0) / 10 * 3
}

/// How full of water the soil's pores may be for a carcass to drain into it,
/// ‰: the wettest decomposers still work at full rate (`kin::f_wet`, Linn &
/// Doran 1984).
pub const DRAIN_TO: i64 = 650;
/// How full its running fluid leaves them ([`seep`]): a little less, since
/// the matter that drains after it takes up some of the pores.
const SEEP_TO: i64 = 620;

/// How far down a carcass's fluid and the rain off it soak: 40 cm, in cells.
const SOAK_CELLS: usize = (400 / CELL_MM) as usize;
/// The deepest turf and leaves a carcass drains through to the soil: 20 cm,
/// in cells.
const COVER_CELLS: usize = (200 / CELL_MM) as usize;

/// Water the remains at `at` can no longer hold ([`tissue_holds`]) runs out
/// of them, through turf and leaves, into the soil under them, and once that
/// is full, evenly into the soil on its four sides: each cell down to 40 cm
/// deep, up to 62 % of its pores (`SEEP_TO`). What the soil has no room for
/// stays. Each cell keeps its share of heat.
///
/// Where two cells of remains lie by the same soil, the one first in order
/// (by x, then y, then z) fills it first: a small unevenness left as it is.
pub fn seep(w: &mut World, at: [usize; 3]) -> i64 {
    if at[2] == 0 || !writable(w, at) { return 0 }
    let over = |w: &World| { let a = w.get(at[0], at[1], at[2]); if a.solid_mass().0 <= 0 { 0 } else { (a.water.0 - tissue_holds(a, &w.subs)).max(0) } };
    let first = over(w);
    if first == 0 { return 0 }
    let under = ground_under(w, [at[0], at[1], at[2] - 1]);
    let mut out = run_into(w, at, under, first);
    // What is left goes to the sides alike; as one fills, the rest share what
    // it had no room for. The odd micrograms go to sides picked by a hash.
    let (mut open, mut n) = ([[0usize; 3]; 4], 0);
    for (dx, dy) in [(-1i64, 0i64), (1, 0), (0, -1), (0, 1)] {
        let (x, y) = (under[0] as i64 + dx, under[1] as i64 + dy);
        if x >= 0 && y >= 0 && x < w.nx as i64 && y < w.ny as i64 { open[n] = [x as usize, y as usize, under[2]]; n += 1 }
    }
    while n > 0 {
        let left = over(w);
        if left == 0 { break }
        let (sides, of) = (open, n as i64);
        let pick = crate::kin::dither(crate::kin::key(at), left as u64, 42) as i64 % of;
        n = 0;
        for (k, &side) in sides[..of as usize].iter().enumerate() {
            let share = left / of + ((k as i64 + of - pick) % of < left % of) as i64;
            let took = run_into(w, at, side, share);
            out += took;
            if took == share { open[n] = side; n += 1 }
        }
    }
    out
}

/// Water a body in wet ground takes up from it over `dt` ms (`fv_core::hide::soaked_up`),
/// each cell's share of heat with it. Returns how much.
pub fn soak_up(w: &mut World, at: [usize; 3], dt: i64) -> i64 {
    if !writable(w, at) { return 0 }
    let mut took = 0;
    let holds = tissue_holds(w.get(at[0], at[1], at[2]), &w.subs);
    for (from, dm) in fv_core::hide::soaked_up(w, at, dt, holds) {
        if !writable(w, from) { continue }
        let subs = &w.subs;
        let (a0, b0) = (*w.get(from[0], from[1], from[2]), *w.get(at[0], at[1], at[2]));
        let (mut a, mut b) = (a0, b0);
        let heat = sensible(&a0, subs, dm, WATER_SPECIFIC_HEAT.0) as i128;
        a.water.0 -= dm;
        b.water.0 += dm;
        shift_solid_heat(&mut a, -heat);
        shift_solid_heat(&mut b, heat);
        keep_surface(&a0, &mut a, subs);
        keep_surface(&b0, &mut b, subs);
        if fv_core::world::impossible(&a, subs) || fv_core::world::impossible(&b, subs) { continue }
        w.set(from[0], from[1], from[2], a);
        w.set(at[0], at[1], at[2], b);
        took += dm;
    }
    took
}

/// Runs up to `want` µg of water out of the remains at `at` into the soil at
/// `top` and down to three under it. Returns how much there was room for.
fn run_into(w: &mut World, at: [usize; 3], top: [usize; 3], want: i64) -> i64 {
    let mut out = 0;
    for deep in 0..SOAK_CELLS.min(top[2] + 1) {
        if out == want { break }
        let g = [top[0], top[1], top[2] - deep];
        let (mut a, mut b) = (*w.get(at[0], at[1], at[2]), *w.get(g[0], g[1], g[2]));
        if b.substance != SOIL || !writable(w, g) { break }
        let subs = &w.subs;
        let dm = (want - out).min((b.water_capacity(subs).0 * SEEP_TO / 1000 - b.water.0 - b.ice.0).max(0));
        if dm <= 0 { continue }
        let (a0, b0) = (a, b);
        let cap0 = a.solid_capacity(subs).0 as i128;
        let e = a.skin.0 as i128 + a.solid_energy.0 as i128;
        a.water.0 -= dm;
        b.water.0 += dm;
        let heat = if cap0 > 0 { (e * (cap0 - a.solid_capacity(subs).0 as i128) / cap0).min(e) } else { 0 };
        shift_solid_heat(&mut a, -heat);
        shift_solid_heat(&mut b, heat);
        keep_surface(&a0, &mut a, subs);
        keep_surface(&b0, &mut b, subs);
        freeze_and_melt(&mut b, subs);
        if fv_core::world::impossible(&a, subs) || fv_core::world::impossible(&b, subs) { break }
        w.set(at[0], at[1], at[2], a);
        w.set(g[0], g[1], g[2], b);
        out += dm;
    }
    out
}

/// Moves `dm` µg of organic matter (volatile) from the cell at `from` to the
/// cell at `to`: a carcass's purge fluids draining into the soil. Its
/// chemical energy moves with it, so both substances must hold organic
/// matter at the same heating value (refused otherwise); its sensible heat
/// moves as `move_mineral`'s does. Returns false, changing nothing, if
/// either cell can't take it.
pub fn move_organic(w: &mut World, from: [usize; 3], to: [usize; 3], dm: i64) -> bool {
    if !writable(w, from) || !writable(w, to) { return false }
    if dm <= 0 { return true }
    let subs = &w.subs;
    let (a0, b0) = (*w.get(from[0], from[1], from[2]), *w.get(to[0], to[1], to[2]));
    if a0.solid[VOLATILE].0 < dm || b0.substance == NONE { return false }
    if subs[a0.substance as usize].volatile_chemical != subs[b0.substance as usize].volatile_chemical { return false }
    let sens = Energy(sensible(&a0, subs, dm, subs[a0.substance as usize].specific_heat.0));
    let (mut a, mut b) = (a0, b0);
    a.solid[VOLATILE].0 -= dm;
    b.solid[VOLATILE].0 += dm;
    shift_solid_heat(&mut a, -(sens.0 as i128));
    shift_solid_heat(&mut b, sens.0 as i128);
    keep_surface(&a0, &mut a, subs);
    keep_surface(&b0, &mut b, subs);
    if fv_core::world::impossible(&a, subs) || fv_core::world::impossible(&b, subs) { return false }
    w.set(from[0], from[1], from[2], a);
    w.set(to[0], to[1], to[2], b);
    true
}

/// Stirs soil: `volatile` and `char` µg of organic matter go from the cell at `up` to
/// the one at `low` (either may be negative: the other way), and as much mineral the
/// other way, so neither cell's mass changes. Each part takes its heat with it. Returns
/// false, changing nothing, if either cell can't.
pub fn stir(w: &mut World, up: [usize; 3], low: [usize; 3], volatile: i64, char: i64) -> bool {
    if !writable(w, up) || !writable(w, low) { return false }
    let subs = &w.subs;
    let (a0, b0) = (*w.get(up[0], up[1], up[2]), *w.get(low[0], low[1], low[2]));
    if a0.substance != SOIL || b0.substance != SOIL { return false }
    let sh = subs[SOIL as usize].specific_heat.0;
    let (mut a, mut b, mut heat) = (a0, b0, 0i128);
    for (k, dm, sh) in [(VOLATILE, volatile, sh), (CHAR, char, CHAR_SPECIFIC_HEAT.0), (MINERAL, -volatile - char, sh)] {
        a.solid[k].0 -= dm;
        b.solid[k].0 += dm;
        heat += if dm >= 0 { sensible(&a0, subs, dm, sh) as i128 } else { -(sensible(&b0, subs, -dm, sh) as i128) };
    }
    shift_solid_heat(&mut a, -heat);
    shift_solid_heat(&mut b, heat);
    keep_surface(&a0, &mut a, subs);
    keep_surface(&b0, &mut b, subs);
    if fv_core::world::impossible(&a, subs) || fv_core::world::impossible(&b, subs) { return false }
    w.set(up[0], up[1], up[2], a);
    w.set(low[0], low[1], low[2], b);
    true
}

/// Moves the share `num/den` of everything solid in the cell at `from`
/// (its volatile, char and mineral parts and the water they hold) into the
/// cell at `to`, of the same substance: remains settling as a carcass
/// slumps. Chemical energy moves with the masses (same substance, same
/// heating values); the solid's heat moves in proportion to the heat
/// capacity that moves, so each cell keeps its temperature. A cell left
/// with no solid becomes air, its last solid heat going to its gas.
/// Returns false, changing nothing, if `to` can't hold it (more than a full
/// cell of solid, or pores over-full) or the substances differ.
pub fn settle(w: &mut World, books: &mut Books, from: [usize; 3], to: [usize; 3], num: i64, den: i64, clock: Clock) -> bool {
    if !writable(w, from) || !writable(w, to) { return false }
    // The ground the fluid drains into lies under `to`, so `to` must
    // be the cell directly under `from`.
    debug_assert!(to[0] == from[0] && to[1] == from[1] && to[2] + 1 == from[2], "settle moves matter straight down");
    if num <= 0 || den <= 0 { return true }
    let subs = &w.subs;
    let (a0, b0) = (*w.get(from[0], from[1], from[2]), *w.get(to[0], to[1], to[2]));
    if a0.substance == NONE || b0.substance == NONE { return false }
    // Flesh settles onto its own dried remains or bone, which hold matter,
    // heat and water alike; the lower cell stays what it is.
    if a0.substance != b0.substance {
        let (sa, sb) = (&subs[a0.substance as usize], &subs[b0.substance as usize]);
        if (sa.volatile_chemical, sa.specific_heat, sa.full_mass, sa.porosity) != (sb.volatile_chemical, sb.specific_heat, sb.full_mass, sb.porosity) { return false }
    }
    let all = num >= den;
    let part = |v: i64| if all { v } else { (v as i128 * num as i128 / den as i128) as i64 };
    let mv = [part(a0.solid[VOLATILE].0), part(a0.solid[CHAR].0), part(a0.solid[MINERAL].0)];
    let (mut a, mut b) = (a0, b0);
    for k in 0..3 { a.solid[k].0 -= mv[k]; b.solid[k].0 += mv[k] }
    if b.solid_mass().0 > subs[b.substance as usize].full_mass.0 { return false }
    // The water goes with it as far as the lower cell's pores take it; the
    // rest stays where it was (a cell left with no solid holds it as a
    // pool of fluid).
    let water = part(a0.water.0).min((b.water_capacity(subs).0 - b.water.0 - b.ice.0).max(0));
    // Its ice too, then (the odd µJ of the ice's chemical energy, which
    // rounds down in each cell, is heat: below).
    let ice = part(a0.ice.0).min((b.water_capacity(subs).0 - b.water.0 - b.ice.0 - water).max(0));
    a.ice.0 -= ice;
    b.ice.0 += ice;
    a.water.0 -= water;
    b.water.0 += water;
    // The heat that goes is the moved share of the solid's heat capacity.
    let (cap0, cap1) = (a0.solid_capacity(subs).0 as i128, a.solid_capacity(subs).0 as i128);
    let e = (a0.skin.0 + a0.solid_energy.0) as i128;
    let heat = if cap0 > 0 { (e * (cap0 - cap1) / cap0).min(e) } else { 0 };
    shift_solid_heat(&mut a, -heat);
    shift_solid_heat(&mut b, heat);
    let chem = |c: &Cell| ice_chemical(c.ice).0;
    b.solid_energy.0 += chem(&a0) + chem(&b0) - chem(&a) - chem(&b);
    // A carcass collapsing releases the tissue water the cell below can't
    // hold: it drains on into the ground under it (purge fluid soaking into
    // the decomposition island), as far as the ground's pores take it,
    // carrying its share of the heat. Only an emptied cell drains, so the
    // fluid never leaves a slumping cell behind it.
    let mut ground = None;
    if a.solid_mass().0 == 0 && a.water.0 > 0 && to[2] > 0 {
        let at = ground_under(w, [to[0], to[1], to[2] - 1]);
        let mut g = *w.get(at[0], at[1], at[2]);
        if g.substance != NONE && writable(w, at) {
            // Up to 65 % of its pores, the wettest the decomposers still
            // work at full rate (`kin::f_wet`, Linn & Doran 1984): the
            // ground soaks it up without being waterlogged.
            let dm = a.water.0.min((g.water_capacity(subs).0 * 650 / 1000 - g.water.0 - g.ice.0).max(0));
            if dm > 0 {
                let cap0 = a.solid_capacity(subs).0 as i128;
                let e = (a.skin.0 + a.solid_energy.0) as i128;
                a.water.0 -= dm;
                g.water.0 += dm;
                let cap1 = a.solid_capacity(subs).0 as i128;
                let heat = if cap0 > 0 { (e * (cap0 - cap1) / cap0).min(e) } else { 0 };
                shift_solid_heat(&mut a, -heat);
                shift_solid_heat(&mut g, heat);
                ground = Some((at, g));
            }
        }
    }
    // On the slow clock, whatever the ground can't take dries off to the
    // air at large over the step (a collapsed carcass drying out), with its
    // heat booked to the climate, as the slow clock books the cells' other
    // exchanges. As with the plants' transpiration (fv-plants book.rs), only
    // the sensible heat leaves the world: the latent heat of evaporation is
    // the air's at large to supply and stays off the ledger. On the fast
    // clock it stays as a pool of fluid for the engine to move.
    let mut dried = None;
    let mut to_air = 0i128;
    if a.solid_mass().0 == 0 && a.water.0 > 0 && clock == Clock::Climate {
        let cap0 = a.solid_capacity(subs).0 as i128;
        let e = (a.skin.0 + a.solid_energy.0) as i128;
        let dm = a.water.0;
        a.water.0 = 0;
        let cap1 = a.solid_capacity(subs).0 as i128;
        let heat = if cap0 > 0 { (e * (cap0 - cap1) / cap0).min(e) } else { 0 };
        shift_solid_heat(&mut a, -heat);
        dried = Some((dm, heat));
    }
    if a.solid_mass().0 == 0 {
        // Nothing solid left: the cell is air (with any fluid left lying in
        // it as open water); the heat left in its solid stores (its water's
        // share, and rounding) joins the gas.
        if a.water.0 > 0 || a.ice.0 > 0 {
            // The fluid left keeps the heat the solid stores still hold (by
            // now its own capacity is all that's left in them); open water
            // has no surface layer, so it all sits in the solid store.
            a.solid_energy.0 += a.skin.0;
        } else {
            // On the slow clock the air is the climate's (a coarse brick's
            // cell has none of its own).
            let rest = a.skin.0 + a.solid_energy.0;
            if clock == Clock::Climate { to_air = rest as i128 } else { a.energy.0 += rest }
            a.solid_energy.0 = 0;
        }
        a.skin.0 = 0;
        a.substance = NONE;
        a.bonds = 0;
    }
    keep_surface(&a0, &mut a, subs);
    keep_surface(&b0, &mut b, subs);
    if fv_core::world::impossible(&a, subs) || fv_core::world::impossible(&b, subs) { return false }
    if let Some((_, g)) = &ground { if fv_core::world::impossible(g, subs) { return false } }
    w.set(from[0], from[1], from[2], a);
    w.set(to[0], to[1], to[2], b);
    if let Some((at, g)) = ground { w.set(at[0], at[1], at[2], g) }
    // Booked only once the move is sure to happen.
    books.climate_thermal += to_air;
    if let Some((dm, heat)) = dried {
        books.climate_gas[Gas::Vapour as usize] += dm as i128;
        books.climate_thermal += heat;
    }
    true
}

/// Whether rot can change the cell at `at` now: it is stepped at 10 cm, or
/// it is in a coarse brick and the engine is collecting changes to those
/// (`Sim::edit_kept`, which `Rot::step` and `Rot::advance` go through).
pub fn writable(w: &World, at: [usize; 3]) -> bool { w.kept_edits.is_some() || w.at_10cm(at[0], at[1], at[2]) }

//! The water a body loses all day (WO24), when [`crate::Bodies::dries`] is on.
//!
//! **Off by default.** No mind can choose to drink yet, so with this on
//! everyone would die of thirst. It goes on in one gate with the minds'
//! drinking (the lead, 24 Dec 2026).
//!
//! What it takes makes a body short of water ([`Body::thirst`]); what it
//! drinks makes it up (`drink`, `breath::take_up_water`).
//!
//! ## In the breath
//!
//! From the oxygen its fat took to burn (`breath`): for each litre of it,
//! [`AIR_PER_O2`] litres of air go in with the vapour of the cell they come
//! from, and out saturated at [`EXHALED`]. The water made by burning is part
//! of what goes out, so only the rest is the body's loss.
//!
//! ## Through the skin
//!
//! A steady [`SKIN`] a square metre, over the skin [`skin_mm2`] gives.
//!
//! ## Books
//!
//! As a breath's: the vapour goes into the air cells round the body, else to
//! the air outside, with its warmth and latent heat from the body's heat.
//!
//! Known gap: a starved body, without that heat, doesn't dry. It should, with
//! what is short from the air round it.
//!
//! Gaps: no sweat and no panting, so a body at work or in the heat loses too
//! little; no urine; the skin's loss doesn't hang on the air's dryness; birds
//! breathe as mammals do.

use crate::body::*;
use crate::units::*;
use crate::{heat_route, Route};
use fv_core::sim::Sim;
use fv_core::substance::{Gas, CELL_VOLUME_ML, GAS_SPECIFIC_HEAT, LATENT_HEAT_VAPOUR};
use fv_core::units::{celsius, Mass, Temperature};

/// Air breathed for each volume of oxygen used. Stahl 1967 (J. Appl. Physiol.
/// 22:453-460, table 1, read in full), resting mammals of M kg: minute volume
/// 379·M^0.80 mL and oxygen 11.6·M^0.76, so 32.7·M^0.04: 33 for a hare, 37 for
/// a roe, 39 for a person. [approx] One figure for all, at work too.
pub const AIR_PER_O2: i64 = 36;
/// Oxygen's mass, µg a mL (at 0 °C and 1 atm, as oxygen use is given).
const O2_UG_PER_ML: i64 = 1_429;
/// The air breathed out. 32.0 °C was measured in air at 20 °C and 100 %
/// humidity (the abstract of a treadmill study, Int. Arch. Occup. Environ.
/// Health, doi 10.1007/BF00609400; read in a search summary). [approx] The
/// same in any air.
pub const EXHALED: Temperature = celsius(32);
/// What passes through dry skin, µg a m² a second: 8.3 g a m² an hour, half of
/// the 30 g an hour a resting man of 1.8 m² loses in all (Taylor &
/// Machado-Moreira 2013, Extrem. Physiol. Med. 2:4, read in full; the studies
/// it gathers run from 12 to 42). [approx] The same for fur and feathers.
pub const SKIN: i64 = 2_300;

/// ⌊∛n⌋.
fn icbrt(n: i128) -> i128 {
    let (mut lo, mut hi) = (0i128, 1i128 << 42);
    while hi - lo > 1 { let m = (lo + hi) / 2; if m * m * m <= n { lo = m } else { hi = m } }
    lo
}

/// A body's skin, mm²: 0.1 m² × M^⅔ (Meeh's rule; Stahl 1967 has 0.11·M^0.65).
pub fn skin_mm2(mass: i64) -> i64 { let r = icbrt(mass.max(0) as i128 * 1_000_000_000); (r * r / 10_000_000) as i64 }

/// The water it loses in one [`crate::HEAT_EVERY`] ticks, µg, in the breath
/// (`burnt` µg of its fat went in that time; `inside`, the vapour already in
/// the air it breathes, µg a litre) and through its skin.
pub fn lost(b: &Body, burnt: i64, inside: i64) -> (i64, i64) {
    let o2 = burnt as i128 * crate::breath::O2_PER_FAT as i128 / 1000;
    let air_ml = o2 * AIR_PER_O2 as i128 / O2_UG_PER_ML as i128;
    let out = fv_core::tables::tables().saturated_at(EXHALED);
    let made = burnt as i128 + o2 - (burnt as i128 + o2) * crate::breath::CO2_OF_FAT as i128 / 1000;
    let breath = (air_ml * (out - inside).max(0) as i128 / 1000 - made).max(0) as i64;
    (breath, (skin_mm2(b.build.mass) as i128 * SKIN as i128 * crate::HEAT_EVERY as i128 / 20 / 1_000_000) as i64)
}

/// One [`crate::HEAT_EVERY`]'s loss, booked; `air`: the open cells round it.
pub(crate) fn lose(b: &mut Body, sim: &mut Sim, burnt: i64, air: &[[i64; 3]]) {
    let cells: Vec<usize> = air.iter().filter_map(|&c| match heat_route(sim, c) { Some(Route::Cell(i)) => Some(i), _ => None }).collect();
    let v = Gas::Vapour as usize;
    let inside = cells.iter().map(|&i| sim.world.cells[i].gas[v].0).sum::<i64>() * 1_000 / (cells.len().max(1) as i64 * CELL_VOLUME_ML);
    let (breath, skin) = lost(b, burnt, inside);
    // Never more than its tissue has.
    let m = (breath + skin).min(crate::die::water_left(&b.build, b.lean, b.fat(), b.thirst, b.thirst)).max(0);
    // (Each part's heat rounds down, so this is no less than it takes.) One
    // starved, without the heat to dry with, doesn't.
    let need = (Mass(m) * GAS_SPECIFIC_HEAT[Gas::Vapour as usize] * EXHALED).0 + (Mass(m) * LATENT_HEAT_VAPOUR).0;
    if m == 0 || b.heat + b.store.max(0) < q_of_uj(need) { return }
    let was = b.tissue_q() + kinetic(b.mass(), b.vel);
    b.thirst += m;
    b.frame -= m;
    b.heat += was - b.tissue_q() - kinetic(b.mass(), b.vel);
    let heat = |m: i64| (Mass(m) * GAS_SPECIFIC_HEAT[v] * EXHALED).0 + (Mass(m) * LATENT_HEAT_VAPOUR).0;
    let n = cells.len() as i64;
    let mut uj = 0;
    for (k, &i) in cells.iter().enumerate() {
        let part = m / n + if (k as i64) < m % n { 1 } else { 0 };
        if part == 0 { continue }
        sim.world.sleep.touch(i / fv_core::world::BRICK_CELLS);
        let c = &mut sim.world.cells[i];
        c.gas[v].0 += part;
        c.energy.0 += heat(part);
        uj += heat(part);
    }
    if cells.is_empty() {
        uj = heat(m);
        sim.books.climate_gas[v] += m as i128;
        sim.books.climate_thermal += uj as i128;
    }
    sim.books.commands += uj as i128;
    sim.books.commands_mass += m as i128;
    b.given += q_of_uj(uj);
    b.given_mass += m;
    b.heat -= q_of_uj(uj);
    if b.heat < 0 { b.burn((-b.heat).min(b.store.max(0))) }
}

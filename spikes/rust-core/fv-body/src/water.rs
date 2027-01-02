//! The water a body loses all day (WO24), for one whose [`Body::dries`] is on.
//!
//! **Off by default**, and on for a body that eats by its own mind: what it eats
//! holds water, which has to go somewhere. Known gap: no mind can choose to drink
//! yet, so one whose food is too dry for it gets slowly thirstier. Nothing dies of
//! that yet.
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
//! ## In sweat (people)
//!
//! When the heat a body sheds to the air ([`crate::give_heat`]) is more than
//! can leave it dry, through its clothes and the air next to them
//! ([`DRY`], from skin at [`SKIN_T`]), it sweats, and the rest leaves with the
//! water: no more than the air takes up through clothes ([`SWEAT_MOST`]), nor
//! than its glands give ([`GLANDS`]). What even that can't carry leaves dry,
//! as before. So its whole heat is what it was; only how it goes changes.
//!
//! ## Books
//!
//! As a breath's: the vapour goes into the air cells round the body, else to
//! the air outside, with its warmth and latent heat from the body's heat.
//! A starved body, which hasn't that heat, dries all the same: the air round it
//! gives what is short, and cools. [approx] Really its own flesh would cool too;
//! known gap: a body has no temperature.
//!
//! Gaps: animals neither sweat nor pant, so one at work or in the heat loses too
//! little (a roe in summer burns more to keep warm below 17 °C, 0.26 W/kg^¾ for
//! each kelvin, Weiner 1977; the air in which it starts to pant wasn't found);
//! everyone wears the same clothes in any weather, and moving air doesn't help;
//! the skin's loss doesn't hang on the air's dryness; birds breathe as mammals
//! do.

use crate::body::*;
use crate::units::*;
use crate::{heat_route, Route};
use fv_core::sim::Sim;
use fv_core::substance::{Gas, GAS_SPECIFIC_HEAT, LATENT_HEAT_VAPOUR};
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

/// Skin at ease, and the heat that leaves it dry for each kelvin between it and
/// the air, µW a mm² (W a m²) ×1000: 1 / (0.155 + 1 / (1.15 × (3.0 + 4.7))) for
/// one clo of clothes in still air. The two-node model of Gagge,
/// Fobelets & Berglund 1986 (ASHRAE Trans. 92:709-731): 33.7 °C, 0.155 m² K/W a clo, clothes 1.15 times the
/// skin's area, 3.0 W/m² K by convection and 4.7 by radiation \[approx\] (the model
/// works the latter out again as the clothes warm) (read in
/// pythermalcomfort's `two_nodes_gagge.py`, which cites it; the paper itself
/// not opened).
pub const SKIN_T: Temperature = Temperature(306_850);
pub const DRY: i64 = 3_730;
/// The most sweat the air takes up through those clothes, µg a m² a second for
/// each µg a litre between the air at the skin and the air outside, ×1000: the
/// same model's 1 / (1 / (2.2 × 1.15 × 3.0) + 0.155 / (2.2 × 0.45)) W/m² a
/// torr, 0.68 W to a gram an hour, over the 0.71 of the skin that can be wet
/// in still air.
pub const SWEAT_MOST: i64 = 1_070;
/// The most its glands give, µg a m² a second: 500 mL a m² an hour (the same).
pub const GLANDS: i64 = 139_000;

/// The sweat a person makes in one [`crate::HEAT_EVERY`] to shed `uj` µJ to
/// air at `t` holding `inside` µg of vapour a litre, µg.
pub fn sweat(b: &Body, uj: i64, t: Temperature, inside: i64) -> i64 {
    if b.build.plan != Plan::Biped { return 0 }
    let (skin, every) = (skin_mm2(b.build.mass) as i128, crate::HEAT_EVERY as i128);
    let dry = skin * DRY as i128 * (SKIN_T.0 - t.0).max(0) as i128 / 1_000_000 * every / 20;
    let wet = (uj as i128 - dry).max(0);
    let room = (fv_core::tables::tables().saturated_at(SKIN_T) - inside).max(0) as i128;
    let most = (room * SWEAT_MOST as i128 / 1000).min(GLANDS as i128) * skin / 1_000_000 * every / 20;
    (wet * 1_000_000 / heat(1_000_000) as i128).min(most) as i64
}

/// What `m` µg of vapour takes with it, µJ.
fn heat(m: i64) -> i64 { (Mass(m) * GAS_SPECIFIC_HEAT[Gas::Vapour as usize] * EXHALED).0 + (Mass(m) * LATENT_HEAT_VAPOUR).0 }

/// How much air cell `i` has room for, mL.
fn room(sim: &Sim, i: usize) -> i64 { sim.world.cells[i].gas_volume_ml(&sim.world.subs).max(1) }

/// The air cells round a body that can take gas, and the vapour in them, µg a
/// litre.
fn round(sim: &Sim, air: &[[i64; 3]]) -> (Vec<usize>, i64) {
    let cells: Vec<usize> = air.iter().filter_map(|&c| match heat_route(sim, c) { Some(Route::Cell(i)) => Some(i), _ => None }).collect();
    let inside = cells.iter().map(|&i| sim.world.cells[i].gas[Gas::Vapour as usize].0).sum::<i64>() * 1_000 / cells.iter().map(|&i| room(sim, i)).sum::<i64>().max(1);
    (cells, inside)
}

/// Sweats what it can of the `uj` µJ it is about to shed to the air. Returns
/// what is left to leave dry, µJ.
pub(crate) fn sweats(b: &mut Body, sim: &mut Sim, uj: i64, air: &[[i64; 3]]) -> i64 {
    let (cells, inside) = round(sim, air);
    let t = if cells.is_empty() { sim.world.ambient } else { Temperature(cells.iter().map(|&i| sim.world.cells[i].gas_temperature().0).sum::<i64>() / cells.len() as i64) };
    let m = sweat(b, uj, t, inside);
    uj - evaporate(b, sim, &cells, m)
}

/// ⌊∛n⌋.
pub(crate) fn icbrt(n: i128) -> i128 {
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
    let (cells, inside) = round(sim, air);
    let (breath, skin) = lost(b, burnt, inside);
    evaporate(b, sim, &cells, breath + skin);
}

/// `m` µg of its tissue's water (never more than it has) to vapour in `cells`,
/// or the air outside, booked. Its heat pays; what a starved body hasn't got,
/// the air gives, which cools. Returns what the body gave, µJ.
fn evaporate(b: &mut Body, sim: &mut Sim, cells: &[usize], m: i64) -> i64 {
    let v = Gas::Vapour as usize;
    let m = m.min(crate::die::water_left(&b.build, b.lean, b.fat(), b.thirst, b.thirst)).max(0);
    if m == 0 { return 0 }
    let was = b.warm_q() + kinetic(b.mass(), b.vel);
    b.thirst += m;
    b.frame -= m;
    b.heat += was - b.warm_q() - kinetic(b.mass(), b.vel);
    let uj = heat(m).min(((b.heat + b.store.max(0)) / Q_PER_UJ) as i64).max(0);
    // Shared out evenly through the air (by the room of each cell: those the
    // body fills hold little, `air`), the first a µg or µJ more.
    let rooms: Vec<i64> = cells.iter().map(|&i| room(sim, i)).collect();
    let n: i128 = rooms.iter().map(|r| *r as i128).sum();
    let part = |all: i64, k: usize| (all as i128 * rooms[k] as i128 / n) as i64;
    let rest = |all: i64| all - (0..rooms.len()).map(|k| part(all, k)).sum::<i64>();
    let (more, warmer) = (rest(m), rest(uj));
    for (k, &i) in cells.iter().enumerate() {
        sim.world.sleep.touch(i / fv_core::world::BRICK_CELLS);
        let c = &mut sim.world.cells[i];
        c.gas[v].0 += part(m, k) + ((k as i64) < more) as i64;
        c.energy.0 += part(uj, k) + ((k as i64) < warmer) as i64;
    }
    if cells.is_empty() {
        sim.books.climate_gas[v] += m as i128;
        sim.books.climate_thermal += uj as i128;
    }
    sim.books.commands += uj as i128;
    sim.books.commands_mass += m as i128;
    b.given += q_of_uj(uj);
    b.given_mass += m;
    b.heat -= q_of_uj(uj);
    if b.heat < 0 { b.burn((-b.heat).min(b.store.max(0))) }
    uj
}

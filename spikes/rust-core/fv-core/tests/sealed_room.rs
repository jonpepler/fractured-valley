//! Air shut in for good: it evens out, and stays so.

use fv_core::cell::Cell;
use fv_core::rad::Sky;
use fv_core::scene::{bond_all, natural_bonds};
use fv_core::sim::Sim;
use fv_core::substance::*;
use fv_core::units::{celsius, Mass};
use fv_core::world::World;

/// A room 8 × 8 × 21 cells inside solid stone, its air `more` ppm more than fresh air's, as warm as all round it.
fn room(more: i64) -> Sim {
    let mut w = World::new(16, 16, 32, 1, celsius(15));
    let subs = w.subs.clone();
    let stone = Cell::solid_of(STONE, 1000, 2, celsius(15), &subs);
    let mut air = Cell::air(celsius(15), &subs);
    for g in air.gas.iter_mut() { *g = Mass(g.0 + g.0 * more / 1_000_000) }
    air.set_temperature(celsius(15), &subs);
    for z in 0..32 { for y in 0..16 { for x in 0..16 {
        w.set(x, y, z, if (4..12).contains(&x) && (4..12).contains(&y) && (4..25).contains(&z) { air } else { stone });
    } } }
    bond_all(&mut w, natural_bonds);
    Sim::new(w, Sky::NIGHT)
}

/// Its densest and thinnest open cell, ‰ of fresh air.
fn spread(sim: &Sim) -> [i64; 2] {
    let fresh = sim.world.outside_air.gas_mass().0;
    let each = sim.world.cells.iter().filter(|c| c.substance == NONE).map(|c| c.gas_mass().0 * 1_000 / fresh);
    [each.clone().min().unwrap(), each.max().unwrap()]
}

/// 1.2 % more air than fits stays 1.2 % more in every corner, within 1 % after 10 s. Expected to fail (known gap, 1 Jan
/// 2027, owner engine): it goes to one corner, 1.23 times fresh air's density there and 0.83 elsewhere, and stays.
///
/// Why: each block with more than fits asks the flow for an outflow (`Flow::step_held`'s `want`). In a closed region those add up to
/// more than nothing, and no flow without a way out can give it, so the solve leaves it over in whichever blocks it comes to last.
/// Taking the region's mean off what is asked for cured it here in a trial (0.6 to 1.9 % over, everywhere); the shaders
/// would need the same, and each closed region its own mean. Until then `fv_body::Bodies::airs` is off.
#[test]
#[should_panic(expected = "a closed room's air")]
fn air_shut_in_a_room_stays_even() {
    for more in [0, 12_000] {
        let mut sim = room(more);
        for _ in 0..200 { sim.step() }
        assert_eq!((sim.energy_gap(), sim.mass_gap(), sim.first_impossible()), (0, 0, None));
        let [least, most] = spread(&sim);
        eprintln!("{} ‰ more than fits: {least} to {most} ‰ of fresh air", more / 1_000);
        let want = 1_000 + more / 1_000;
        assert!(want - least <= 10 && most - want <= 10, "a closed room's air, {want} ‰ of fresh air's, is {least} to {most}");
    }
}

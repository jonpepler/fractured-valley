//! Mist forms and clears in a cell's gas half way at a time, but never past
//! equilibrium: the drops' latent heat warms the gas (so it holds more
//! vapour) and drops evaporating cool it (so it holds less). Stepping by
//! the excess at the starting temperature alone overshot it every tick,
//! cold then warm, until wet leaves buried at 99 °C had their gas at
//! −102 °C (WO31 bug 13, fv-soak `wet_leaves_near_boiling_freeze_their_gas`).

use fv_core::cell::Cell;
use fv_core::rad::Sky;
use fv_core::sim::Sim;
use fv_core::substance::*;
use fv_core::units::*;
use fv_core::world::World;

/// The sandbox's ground scene (8×16×8), with wet leaves 3×4×1 buried in
/// its soil at 99 °C.
pub fn wet_leaves() -> Sim {
    let (nx, ny, nz) = (8, 16, 8);
    let mut w = World::new(nx, ny, nz, 1, celsius(15));
    let subs = w.subs.clone();
    let t = celsius(15);
    let (stone, soil, grass) = (Cell::solid_of(STONE, 1000, 2, t, &subs), Cell::solid_of(SOIL, 1000, 150, t, &subs), Cell::solid_of(GRASS, 1000, 900, t, &subs));
    for y in 0..ny { for x in 0..nx {
        for z in 0..4 { w.set(x, y, z, if z < 2 { stone } else { soil }) }
        w.set(x, y, 4, grass);
    }}
    for y in 8..12 { for x in 1..4 { w.set(x, y, 2, Cell::solid_of(LEAVES, 1000, 1_400, celsius(99), &subs)) } }
    fv_core::scene::bond_all(&mut w, fv_core::scene::natural_bonds);
    Sim::new(w, Sky::afternoon())
}

#[test]
fn buried_wet_leaves_near_boiling_keep_their_gas_warm() {
    let mut sim = wet_leaves();
    let mut coldest = i64::MAX;
    for tick in 0..120 {
        sim.step();
        assert_eq!(sim.first_impossible().map(|i| format!("{i:?}")), None, "tick {tick}");
        assert_eq!((sim.energy_gap(), sim.mass_gap()), (0, 0), "books at tick {tick}");
        for c in &sim.world.cells { if c.gas.iter().any(|m| m.0 > 0) { coldest = coldest.min(c.gas_temperature().0) } }
    }
    // Nothing in this scene is colder than the 15 °C ground to begin with.
    assert!(coldest > celsius(5).0, "the coldest gas in the scene: {} K", coldest / 1000);
}

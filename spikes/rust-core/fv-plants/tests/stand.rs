//! Grown trees stand in a ticking world: the engine's structure pass
//! (`fv_core::structure`) drops whatever nothing holds, so a tree is
//! recorded as one bonded structure anchored on its roots
//! (`fv_plants::tree::bond_structure`). Before that, the first tick dropped
//! a 5-year oak's crown as ~770 one-cell pieces (22 Dec).
//!
//! **Waiting on the engine:** a bond weaker than 1 N in tension or
//! compression counts as burnt away and breaks at once (`structure.rs`,
//! "Matter that's burnt away holds nothing"), and the KINDLING and LEAVES
//! strength rows (5 and 2 kPa, a loose bed of sticks and of litter) give a
//! living 1 g twig cell (2 % of a full kindling cell) 1 N and a 0.45 g leaf
//! cell 0.3 N: every twig and leaf bond breaks. Measured on a 5-year oak:
//! with KINDLING at 20 kPa and LEAVES at 10 kPa (both under the 30 kPa
//! that resting contacts already get, so crushing doesn't change) nothing
//! breaks, worst bond at 0.77 of its strength; at 50 / 20 kPa, 0.31. Until
//! the engine's rows change, these tests set 50 / 20 kPa in their own world
//! ([`living_strength`]); the stock-strength test is ignored.

use fv_core::cell::Cell;
use fv_core::rad::Sky;
use fv_core::sim::Sim;
use fv_core::substance::*;
use fv_core::units::{celsius, Mass};
use fv_core::world::World;
use fv_plants::flora::Flora;
use fv_plants::nursery;
use fv_plants::species::OAK;

fn exact(sim: &Sim, what: &str) {
    assert!(sim.first_impossible().is_none(), "{what}: impossible store {:?}", sim.first_impossible());
    assert_eq!(sim.energy_gap(), 0, "{what}: energy gap");
    assert_eq!(sim.mass_gap(), 0, "{what}: mass gap");
}

/// Stone, 4 cells of moist soil, optionally a grass top, air above.
fn flat(n: usize, nz: usize, grass: bool) -> Sim {
    let mut w = World::new(n, n, nz, 3, celsius(12));
    let subs = w.subs.clone();
    let stone = Cell::solid_of(STONE, 1_000, 2, celsius(12), &subs);
    let soil = Cell::solid_of(SOIL, 1_000, 150, celsius(12), &subs);
    let g = Cell::solid_of(GRASS, 1_000, 900, celsius(12), &subs);
    for y in 0..n { for x in 0..n {
        for z in 0..2 { w.set(x, y, z, stone) }
        for z in 2..6 { w.set(x, y, z, soil) }
        if grass { w.set(x, y, 6, g) }
    }}
    Sim::new(w, Sky::afternoon())
}

/// The strength rows a living tree needs (see the module notes): set in
/// this world only, standing in for the engine's change.
fn living_strength(w: &mut World) {
    for (s, kpa) in [(KINDLING, 50), (LEAVES, 20)] {
        w.subs[s as usize].strength.tensile_kpa = kpa;
        w.subs[s as usize].strength.compressive_kpa = kpa;
    }
}

/// Ticks `n` times, checking the books and that nothing falls; returns the
/// tree's wood, leaves and height are unchanged.
fn stands(sim: &mut Sim, f: &Flora, what: &str, n: u32) {
    let t = &f.trees[0];
    let before = (t.wood_mass(&sim.world), t.leaf_mass(&sim.world), t.height_cells(&sim.world));
    for k in 0..n {
        sim.step();
        exact(sim, &format!("{what}, tick {k}"));
        assert!(sim.bodies.pieces.is_empty(), "{what}, tick {k}: {} pieces fell", sim.bodies.pieces.len());
    }
    let after = (t.wood_mass(&sim.world), t.leaf_mass(&sim.world), t.height_cells(&sim.world));
    eprintln!("{what}: wood, leaves, height before {before:?}, after {n} ticks {after:?}");
    assert_eq!(before, after, "{what}: the tree is where it was");
}

#[test]
fn an_oak_grown_in_place_stands_for_200_ticks() {
    let mut sim = flat(32, 58, false);
    let mut f = Flora::new(&sim, 1, 100);
    f.tree_light_every = 30;
    f.step_days = 3;
    f.plant_tree(&mut sim, 16, 16, OAK).expect("planted");
    f.grow_days(&mut sim, 5 * 365 + 100);
    exact(&sim, "grown");
    living_strength(&mut sim.world);
    stands(&mut sim, &f, "oak grown in place", 200);
}

/// The same with the engine's own strength rows: fails until they change.
#[test]
#[ignore]
fn engine_an_oak_stands_with_stock_strengths() {
    let mut sim = flat(32, 58, false);
    let mut f = Flora::new(&sim, 1, 100);
    f.tree_light_every = 30;
    f.step_days = 3;
    f.plant_tree(&mut sim, 16, 16, OAK).expect("planted");
    f.grow_days(&mut sim, 5 * 365 + 100);
    stands(&mut sim, &f, "oak, stock strengths", 20);
}

#[test]
fn a_transplanted_oak_stands_for_200_ticks() {
    let g = nursery::grow(OAK, 5, 1);
    let mut sim = flat(48, 6 + g.stats.height_cells as usize + 24, true);
    let mut f = Flora::new(&sim, 9, nursery::LIFT_DOY);
    f.transplant(&mut sim, &g, 24, 24).expect("transplanted");
    exact(&sim, "transplanted");
    living_strength(&mut sim.world);
    stands(&mut sim, &f, "transplanted oak", 200);
}

/// The engine's falling pieces with a speck of matter in them: a full wood
/// cell bonded to a twig cell holding 1 µg of mineral and nothing else
/// (what the tree code left by rounding before 22 Dec). Unsupported, the
/// pair falls as one piece; the speck's core heat store goes negative in a
/// few ticks. An engine matter (fv-core `bodies`), reported, not fixed here.
#[test]
#[ignore]
fn engine_a_falling_speck_stays_possible() {
    let mut w = World::new(8, 8, 12, 1, celsius(12));
    let subs = w.subs.clone();
    let stone = Cell::solid_of(STONE, 1_000, 2, celsius(12), &subs);
    for y in 0..8 { for x in 0..8 { w.set(x, y, 0, stone) } }
    let mut wood = Cell::solid_of(WOOD, 1_000, 120, celsius(12), &subs);
    wood.bonds = fv_core::cell::BOND_X;
    let mut speck = Cell::air(celsius(12), &subs);
    speck.substance = KINDLING;
    speck.solid = [Mass(0), Mass(0), Mass(1)];
    speck.set_temperature(celsius(12), &subs);
    w.set(3, 4, 8, wood);
    w.set(4, 4, 8, speck);
    let mut sim = Sim::new(w, Sky::afternoon());
    for k in 0..60 {
        sim.step();
        assert!(sim.first_impossible().is_none(), "tick {k}: {:?} (pieces {})", sim.first_impossible(), sim.bodies.pieces.len());
    }
}

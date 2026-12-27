//! Grown trees stand in a ticking world: the engine's structure pass
//! (`fv_core::structure`) drops whatever nothing holds, so a tree is
//! recorded as one bonded structure anchored on its roots
//! (`fv_plants::tree::bond_structure`). Before that, the first tick dropped
//! a 5-year oak's crown as ~770 one-cell pieces (22 Dec).
//!
//! The engine reads a bond weaker than 1 N as burnt away (`structure.rs`),
//! so the KINDLING and LEAVES strength rows (4,000 and 20 kPa in tension) are
//! what lets a living 1 g twig cell and a 0.45 g leaf cell hold on. In
//! compression both stay within the 30 kPa a resting contact gets, so
//! crushing doesn't change.

use fv_core::cell::Cell;
use fv_core::rad::Sky;
use fv_core::sim::Sim;
use fv_core::substance::*;
use fv_core::units::celsius;
use fv_core::world::World;
use fv_plants::flora::Flora;
use fv_plants::nursery;
use fv_plants::species::{BIRCH, OAK, SPECIES};
use fv_plants::tree::background_death;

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
    f.plant_tree(&mut sim, 16, 16, OAK).expect("planted");
    f.grow_days(&mut sim, 5 * 365 + 100);
    exact(&sim, "grown");
    stands(&mut sim, &f, "oak grown in place", 200);
}

#[test]
fn a_transplanted_oak_stands_for_200_ticks() {
    let g = nursery::grow(OAK, 5, 1);
    let mut sim = flat(48, 6 + g.stats.height_cells as usize + 24, true);
    let mut f = Flora::new(&sim, 9, nursery::LIFT_DOY);
    f.transplant(&mut sim, &g, 24, 24).expect("transplanted");
    exact(&sim, "transplanted");
    stands(&mut sim, &f, "transplanted oak", 200);
}

/// Twigs left hanging on nothing fall while the tree grows, so a tree in the
/// live world is one piece, in leaf and bare. (24 Dec: stored trees of 10 and
/// 20 years had 1 to 15 loose twigs, which dropped on the first tick. These
/// 9-year trees never had any; the 20-year oak in `trees.rs` did.)
#[test]
fn a_grown_tree_is_one_piece_in_leaf_and_bare() {
    for sp in [OAK, BIRCH] {
        let mut sim = flat(48, 112, false);
        // A seed whose yearly draws of chance death spare the tree.
        let seed = (1..).find(|&s| { let ts = fv_core::rng::hash(s, 0, 24, 24); (1..=11).all(|y| !background_death(ts, 0, y, &SPECIES[sp as usize])) }).unwrap();
        let mut f = Flora::new(&sim, seed, 100);
        f.tree_light_every = 60;
        f.light_ticks = 4;
        f.plant_tree(&mut sim, 24, 24, sp).expect("planted");
        f.grow_days(&mut sim, 9 * 365 + 100);
        for (season, days) in [("in leaf", 0), ("bare", 180)] {
            f.grow_days(&mut sim, days);
            exact(&sim, season);
            let t = &f.trees[0];
            assert!(t.alive, "{:?}", t.death);
            let (loose, leaves) = (t.loose_cells(&sim.world), t.leaf_mass(&sim.world));
            eprintln!("{} at 9 years, {season}: {loose} loose cells, {leaves} ug of leaves", t.species().name);
            assert_eq!(loose, 0, "{season}");
            assert_eq!(leaves == 0, season == "bare");
            // On main before the leaf-light change a stored 10-year birch came
            // apart here into 1,161 pieces, and its clip ran 7 times slower.
            stands(&mut sim, &f, &format!("{} {season}", SPECIES[sp as usize].name), 50);
        }
    }
}

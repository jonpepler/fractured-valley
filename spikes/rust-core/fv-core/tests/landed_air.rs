//! A falling piece that settles back into the grid takes the air where it
//! lands into its pores only up to what they hold at the open air's
//! density; the rest moves on into open cells round it. A solid with no
//! pore room (iron, dense stone) keeps none: a landed iron block used to
//! keep a whole cell's air, 1.2 g in 0 ml (WO31 bug 12, fv-soak
//! `landed_block_keeps_air_in_no_pore_space`).

use fv_core::cell::Cell;
use fv_core::rad::Sky;
use fv_core::sim::Sim;
use fv_core::substance::*;
use fv_core::units::*;
use fv_core::world::World;

#[test]
fn a_landed_iron_block_holds_no_air_and_the_books_stay_exact() {
    for sub in [IRON, STONE] {
        let (n, nz) = (8, 16);
        let mut w = World::new(n, n, nz, 1, celsius(15));
        let subs = w.subs.clone();
        let t = celsius(15);
        let (stone, soil, grass) = (Cell::solid_of(STONE, 1000, 2, t, &subs), Cell::solid_of(SOIL, 1000, 150, t, &subs), Cell::solid_of(GRASS, 1000, 900, t, &subs));
        for y in 0..n { for x in 0..n {
            for z in 0..4 { w.set(x, y, z, if z < 2 { stone } else { soil }) }
            w.set(x, y, 4, grass);
        }}
        fv_core::scene::bond_all(&mut w, fv_core::scene::natural_bonds);
        // A bonded 2×2×3 block in the air, three cells above the grass.
        let block = Cell::solid_of(sub, 1000, 0, celsius(40), &subs);
        for z in 8..11 { for y in 1..3 { for x in 1..3 { w.set(x, y, z, block) } } }
        fv_core::scene::bond_all(&mut w, fv_core::scene::natural_bonds);
        let mut sim = Sim::new(w, Sky::afternoon());
        let mut fell = false;
        for tick in 0..60 {
            sim.step();
            assert_eq!((sim.energy_gap(), sim.mass_gap()), (0, 0), "substance {sub}: books at tick {tick}");
            assert_eq!(sim.first_impossible().map(|i| format!("{i:?}")), None, "substance {sub}: tick {tick}");
            if sim.bodies.in_flight() { fell = true }
            for (i, c) in sim.world.cells.iter().enumerate() {
                if c.substance == sub && c.gas_volume_ml(&subs) == 0 {
                    assert_eq!(c.gas_mass().0, 0, "substance {sub}, tick {tick}: cell {i} has no pore room but holds {} µg of gas", c.gas_mass().0);
                }
            }
        }
        assert!(fell, "substance {sub}: the block fell");
    }
}

/// A stone floor, and `cells` of `sub` joined in one piece over it, at 15 °C.
fn over_a_floor(dims: [usize; 3], cells: &[[usize; 3]], piece: impl Fn(&[Substance]) -> Cell) -> Sim {
    let t = celsius(15);
    let mut w = World::new(dims[0], dims[1], dims[2], 1, t);
    let subs = w.subs.clone();
    for y in 0..dims[1] { for x in 0..dims[0] { w.set(x, y, 0, Cell::solid_of(STONE, 1000, 2, t, &subs)) } }
    let c = piece(&subs);
    for q in cells { w.set(q[0], q[1], q[2], c) }
    for q in cells {
        let mut bonds = 0;
        for (a, bit) in [(0, fv_core::cell::BOND_X), (1, fv_core::cell::BOND_Y), (2, fv_core::cell::BOND_Z)] {
            let mut r = *q;
            r[a] += 1;
            if cells.contains(&r) { bonds |= bit }
        }
        w.get_mut(q[0], q[1], q[2]).bonds = bonds;
    }
    Sim::new(w, Sky::NIGHT)
}

/// The densest and the thinnest gas in an open cell, per cent of the open air's.
fn open_air_range(sim: &Sim) -> (i64, i64) {
    let whole = sim.world.outside_air.gas_mass().0;
    sim.world.cells.iter().filter(|c| c.substance == NONE && c.water.0 == 0).map(|c| c.gas_mass().0 * 100 / whole).fold((0, i64::MAX), |a, p| (a.0.max(p), a.1.min(p)))
}

/// Bugs 12 and 110: the air a big block puts out of its place is shared by the open space
/// round it, from its inside too, and presses none of it more than a tenth past the open
/// air. (Then the flow spreads it: up to a tenth more again as it moves off.)
#[test]
fn a_big_block_shares_its_air_among_the_open_cells_round_it() {
    for sub in [IRON, BRICK] {
        let cells: Vec<[usize; 3]> = (4..7).flat_map(|z| (6..10).flat_map(move |y| (6..10).map(move |x| [x, y, z]))).collect();
        let mut sim = over_a_floor([16, 16, 16], &cells, |subs| Cell::solid_of(sub, 1000, 0, celsius(15), subs));
        let mut moved = 0;
        for tick in 0..60 {
            sim.step();
            assert_eq!((sim.energy_gap(), sim.mass_gap(), sim.first_impossible()), (0, 0, None), "substance {sub}: tick {tick}");
            let (most, least) = open_air_range(&sim);
            assert!(most <= 121 && least >= 79, "substance {sub}, tick {tick}: open air from {least} to {most} % of normal");
            moved = moved.max(sim.bodies.gas_displaced);
        }
        assert!(!sim.bodies.in_flight(), "substance {sub}: the block landed");
        assert!(moved > 40 * sim.world.outside_air.gas_mass().0 / 2, "substance {sub}: it put air out of its place");
    }
}

/// With too little room for that, the open cells there are share it by their volume: none
/// takes it all. (A closed stone shaft two cells wide, a block falling down it.)
#[test]
fn a_block_in_a_closed_shaft_shares_its_air_with_all_of_it() {
    let shaft = [[2usize, 2], [2, 3], [3, 2], [3, 3]];
    let cells: Vec<[usize; 3]> = (4..6).flat_map(|z| shaft.iter().map(move |s| [s[0], s[1], z])).collect();
    let mut sim = over_a_floor([8, 8, 8], &cells, |subs| Cell::solid_of(IRON, 1000, 0, celsius(15), subs));
    let stone = Cell::solid_of(STONE, 1000, 2, celsius(15), &sim.world.subs.clone());
    for z in 1..8 { for y in 0..8 { for x in 0..8 { if z == 7 || !shaft.contains(&[x, y]) { sim.world.set(x, y, z, stone) } } } }
    fv_core::scene::bond_all(&mut sim.world, |a, b| a == b && a == STONE);
    for q in &cells {
        let up = [q[0] + 1, q[1] + 1, q[2] + 1];
        let c = sim.world.get_mut(q[0], q[1], q[2]);
        c.bonds = [(0, fv_core::cell::BOND_X), (1, fv_core::cell::BOND_Y), (2, fv_core::cell::BOND_Z)].iter().map(|&(a, bit)| { let mut r = *q; r[a] = up[a]; if cells.contains(&r) { bit } else { 0 } }).sum();
    }
    let mut sim = Sim::new(sim.world, Sky::NIGHT);
    let mut settled = false;
    for tick in 0..60 {
        let before = sim.bodies.gas_displaced;
        sim.step();
        assert_eq!((sim.energy_gap(), sim.mass_gap(), sim.first_impossible()), (0, 0, None), "tick {tick}");
        if sim.bodies.gas_displaced == before { continue }
        settled = true;
        // Eight cells' air out of the block's place, into the shaft's other 16.
        let (most, least) = open_air_range(&sim);
        assert!(most - least <= 5, "tick {tick}: the shaft's air from {least} to {most} % of normal");
    }
    assert!(settled, "the block landed");
}

/// Bug 28: air blows through grass, leaves and twigs, so it isn't theirs: it stays where it is
/// when they fall, with what is in it. A block takes along only what is shut in its pores.
#[test]
fn only_air_shut_in_pores_falls_with_a_piece() {
    for (sub, takes) in [(GRASS, false), (LEAVES, false), (KINDLING, false), (BRICK, true)] {
        let at = [[3, 3, 6], [3, 4, 6]];
        let mut sim = over_a_floor([8, 8, 10], &at, |subs| {
            let mut c = Cell::solid_of(sub, 500, 0, celsius(15), subs);
            c.gas[Gas::Soot as usize] = Mass(1_000);
            c.set_temperature(celsius(40), subs);
            c
        });
        let soot = |sim: &Sim| at.iter().map(|q| sim.world.get(q[0], q[1], q[2]).gas[Gas::Soot as usize].0).sum::<i64>();
        sim.step();
        assert_eq!((sim.energy_gap(), sim.mass_gap(), sim.first_impossible()), (0, 0, None), "substance {sub}");
        assert_eq!(sim.bodies.cells().count(), 2, "substance {sub}: it fell");
        let carried: i64 = sim.bodies.cells().map(|(_, _, c)| c.gas_mass().0).sum();
        assert_eq!(carried > 0, takes, "substance {sub}: it took {carried} µg of gas along");
        assert_eq!(soot(&sim) == 0, takes, "substance {sub}: {} µg of soot left where it was", soot(&sim));
        let (most, least) = open_air_range(&sim);
        assert!(most <= 110 && least >= 85, "substance {sub}: open air from {least} to {most} % of normal");
    }
}

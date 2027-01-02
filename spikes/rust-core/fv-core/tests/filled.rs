//! How much of a cell a living body fills (`Cell::filled`, `World::fill`):
//! so much less room for gas, in the marks byte of saves, hashes and the
//! graphics card. The engine sets it nowhere; fv-body does (tests/air.rs there).

use fv_core::cell::{Cell, FILLED_MOST, FILLED_SHIFT};
use fv_core::checkpoint;
use fv_core::levels::Params;
use fv_core::rad::Sky;
use fv_core::scene::{bond_all, natural_bonds};
use fv_core::sim::{Command, Fill, Scheduled, Sim};
use fv_core::substance::*;
use fv_core::transport::{airy, carries};
use fv_core::units::*;
use fv_core::world::World;

/// A stone floor two cells thick and air over it.
fn floor(nx: usize, ny: usize, nz: usize) -> World {
    let mut w = World::new(nx, ny, nz, 5, celsius(15));
    let stone = Cell::solid_of(STONE, 1000, 2, celsius(15), &w.subs.clone());
    for z in 0..2 { for y in 0..ny { for x in 0..nx { w.set(x, y, z, stone) } } }
    w
}

/// Fills cell `at` and thins its gas to the room left, as if the rest had gone.
fn stand(w: &mut World, at: [usize; 3], n: u8) {
    let subs = w.subs.clone();
    let was = w.get(at[0], at[1], at[2]).gas_volume_ml(&subs) as i128;
    w.fill(at, n);
    let c = w.get_mut(at[0], at[1], at[2]);
    let (t, now) = (c.gas_temperature(), c.gas_volume_ml(&subs) as i128);
    for g in c.gas.iter_mut() { *g = Mass((g.0 as i128 * now / was) as i64) }
    c.energy = c.gas_capacity() * t + c.latent();
}

fn dense(w: &World, c: &Cell) -> i64 {
    let fresh: i64 = FRESH_AIR.iter().map(|m| m.0).sum();
    (c.gas_mass().0 as i128 * CELL_VOLUME_ML as i128 * 1_000_000 / (fresh as i128 * c.gas_volume_ml(&w.subs) as i128)) as i64
}

#[test]
fn the_marks_byte_holds_how_much_is_filled() {
    for m in 0..=255u8 {
        let mut c = Cell::default();
        c.set_marks(m);
        assert_eq!((c.marks(), c.filled), (m, m >> FILLED_SHIFT));
    }
}

#[test]
fn a_filled_cell_has_less_room_but_always_some() {
    let subs = table();
    let mut cells = vec![Cell::default(), Cell::puddle(40, celsius(15), &subs), Cell::puddle(97, celsius(15), &subs), Cell::puddle(100, celsius(15), &subs)];
    for s in [GRASS, LEAVES, WOOD, SOIL, STONE, IRON] { for share in [10, 500, 1000] { cells.push(Cell::solid_of(s, share, 0, celsius(15), &subs)) } }
    for c in cells {
        let open = c.open_volume_ml(&subs);
        assert_eq!(c.gas_volume_ml(&subs), open, "nobody there");
        let mut last = open;
        for filled in 1..=FILLED_MOST {
            let f = Cell { filled, ..c };
            let ml = f.gas_volume_ml(&subs);
            assert!(ml <= last && ml >= 0 && open - ml <= CELL_VOLUME_ML * filled as i64 / 16);
            assert_eq!(ml > 0, open > 0, "{f:?}");
            assert_eq!(airy(&f, &subs), airy(&c, &subs));
            // (Wind goes round whoever is there, but for a small bird.)
            assert_eq!(carries(&f, &subs), carries(&c, &subs) && filled == 1);
            last = ml;
        }
    }
}

/// Air as dense as the rest stays where it is round somebody, for as long as
/// they stand there: in a draught, none packs itself into the room left.
#[test]
fn no_air_flows_back_into_a_filled_cell() {
    let mut w = floor(24, 24, 24);
    for z in 2..19 { stand(&mut w, [12, 12, z], 15) }
    stand(&mut w, [6, 6, 10], 1);
    let mut sim = Sim::new(w, Sky::NIGHT);
    sim.flow.wind_mean = [1_500, 400];
    for t in 0..200 {
        sim.step();
        assert_eq!((sim.energy_gap(), sim.mass_gap(), sim.first_impossible()), (0, 0, None), "tick {t}");
        for z in 2..19 {
            let c = sim.world.get(12, 12, z);
            assert_eq!(c.filled, 15);
            assert!((dense(&sim.world, c) - 1_000_000).abs() < 30_000, "tick {t}, z {z}: {} ppm", dense(&sim.world, c));
        }
        // (A sliver lets the wind through, which packs it by up to that sliver.)
        let c = sim.world.get(6, 6, 10);
        assert!((dense(&sim.world, c) - 1_000_000).abs() < 100_000, "tick {t}: {} ppm", dense(&sim.world, c));
    }
}

/// What is filled is the place's: matter moved there, or put there, brings none.
#[test]
fn only_fill_fills() {
    let mut w = floor(16, 16, 16);
    let hash = w.hash();
    assert!(!w.none_filled(), "nobody has looked");
    assert!(w.filled().is_empty() && w.none_filled());
    for (z, n) in [(5, 3), (3, 200), (4, 15)] { w.fill([4, 4, z], n) }
    assert_eq!(w.filled(), [([4, 4, 3], 15), ([4, 4, 4], 15), ([4, 4, 5], 3)]);
    assert_ne!(w.hash(), hash);
    // Moved elsewhere, and swapped with the cell beside.
    let (a, b) = (*w.get(4, 4, 4), *w.get(5, 4, 4));
    w.set(5, 4, 4, a);
    assert_eq!(w.get(5, 4, 4).filled, 0);
    w.set(4, 4, 4, b);
    assert_eq!(w.filled(), [([4, 4, 3], 15), ([4, 4, 5], 3)]);
    // Changed where it is, it stays.
    let c = Cell { water: Mass(5_000), ..*w.get(4, 4, 3) };
    w.set(4, 4, 3, c);
    assert_eq!(w.get(4, 4, 3).filled, 15);
    for z in 3..6 { w.fill([4, 4, z], 0) }
    assert!(w.filled().is_empty() && w.none_filled());
    // A command's fresh matter: nobody is in it till the bodies are looked at.
    let mut sim = Sim::new(w, Sky::NIGHT);
    sim.world.fill([4, 4, 4], 9);
    sim.schedule(Scheduled { tick: 0, peer: 0, seq: 0, command: Command::Put { x: 4, y: 4, z: 4, fill: Fill::Air, t: celsius(15) } });
    sim.step();
    assert!(sim.world.filled().is_empty());
    assert_eq!((sim.energy_gap(), sim.mass_gap()), (0, 0));
}

#[test]
fn a_save_keeps_what_is_filled_and_goes_on_the_same() {
    let mut w = floor(16, 16, 16);
    for z in 2..12 { stand(&mut w, [7, 8, z], 14) }
    let mut a = Sim::new(w, Sky::afternoon());
    for t in 0..30 { a.schedule(Scheduled { tick: t, peer: 0, seq: 0, command: Command::Heat { x: 9, y: 8, z: 2, energy: joules(300) } }) }
    for _ in 0..10 { a.step() }
    let mut b = checkpoint::try_import(&checkpoint::export(&a)).expect("it opens");
    assert_eq!((b.hash(), b.world.filled()), (a.hash(), a.world.filled()));
    assert_eq!(b.world.filled().len(), 10);
    for t in 0..40 { a.step(); b.step(); assert_eq!(a.hash(), b.hash(), "tick {t}") }
}

/// The levels' 40 cm cells hold nobody: a brick going coarse empties, its air all there.
#[test]
fn a_brick_that_goes_coarse_holds_nobody() {
    for sparse in [false, true] {
        let mut w = floor(48, 16, 16);
        for z in 2..12 { stand(&mut w, [20, 8, z], 15); stand(&mut w, [36, 8, z], 15) }
        let mut sim = Sim::new(w, Sky::NIGHT);
        let keys = sim.world.index.keys.clone();
        let fixed = |to: i32| Some(keys.iter().map(|k| k[0] < to).collect::<Vec<_>>());
        sim.enable_levels(Params { sparse, fixed: fixed(3), regrid_every: 2, ..Params::default() }, &keys.iter().map(|k| k[0] >= 3).collect::<Vec<_>>());
        assert!(sim.world.filled().iter().all(|c| c.0[0] == 20), "coarse from the start");
        for t in 0..60 {
            if t == 20 { sim.levels.as_mut().unwrap().p.fixed = fixed(1) }
            if t == 40 { sim.levels.as_mut().unwrap().p.fixed = fixed(6) }
            sim.step();
            assert_eq!((sim.energy_gap(), sim.mass_gap(), sim.first_impossible()), (0, 0, None), "sparse {sparse}, tick {t}");
            assert_eq!(sim.world.filled().len(), if t < 20 { 10 } else if t >= 30 { 0 } else { continue }, "sparse {sparse}, tick {t}");
        }
        assert!(!sim.levels.as_ref().unwrap().any_coarse(), "all fine again");
    }
}

/// A save from anybody: a kept brick's cells that say somebody is in them are read as empty.
#[test]
fn a_kept_brick_that_says_it_is_filled_is_read_as_empty() {
    let w = floor(64, 16, 16);
    let mut sim = Sim::new(w, Sky::NIGHT);
    let start: Vec<bool> = sim.world.index.keys.iter().map(|k| k[0] >= 2).collect();
    sim.enable_levels(Params { sparse: true, ..Params::default() }, &start);
    for _ in 0..5 { sim.step() }
    assert!(!sim.world.kept.is_empty());
    let mut lying = checkpoint::try_import(&checkpoint::export(&sim)).expect("it opens");
    for k in lying.world.kept.values_mut() {
        use fv_core::world::Kept;
        match k {
            Kept::Uniform(c) => c.filled = 15,
            Kept::Palette { cells, .. } => for c in cells { c.filled = 7 },
            Kept::Mixed { base, cells } => { base.filled = 15; for c in cells { c.1.filled = 1 } }
        }
    }
    let mut back = checkpoint::try_import(&checkpoint::export(&lying)).expect("it opens");
    assert_eq!(back.world.hash(), sim.world.hash());
    for _ in 0..20 { sim.step(); back.step() }
    assert_eq!(back.hash(), sim.hash());
}

/// A piece that settles beside somebody puts the air it pushes aside where there is room, and a cell they fill has little.
#[test]
fn a_piece_that_settles_beside_a_body_packs_no_air_in_with_it() {
    let mut w = World::new(16, 16, 24, 7, celsius(15));
    let subs = w.subs.clone();
    let (stone, wood) = (Cell::solid_of(STONE, 1000, 2, celsius(15), &subs), Cell::solid_of(WOOD, 1000, 120, celsius(15), &subs));
    for z in 0..2 { for y in 0..16 { for x in 0..16 { w.set(x, y, z, stone) } } }
    bond_all(&mut w, natural_bonds);
    for y in 7..9 { for x in 7..9 { w.set(x, y, 12, wood) } }
    for z in 2..16 { for (x, y) in [(6, 7), (9, 8)] {
        // (Its air out of the way, as `fv_body::air` has it.)
        w.fill([x, y, z], 15);
        let c = w.get_mut(x, y, z);
        for g in c.gas.iter_mut() { g.0 /= 16 }
        c.energy.0 /= 16;
    } }
    let mut sim = Sim::new(w, Sky::NIGHT);
    let fresh = sim.world.outside_air.gas_mass().0;
    for t in 0..120 {
        sim.step();
        assert_eq!((sim.energy_gap(), sim.mass_gap(), sim.first_impossible()), (0, 0, None), "tick {t}");
        for z in 2..16 { for (x, y) in [(6, 7), (9, 8)] {
            let c = sim.world.get(x, y, z);
            let times = c.gas_mass().0 as f64 / (fresh as f64 * c.gas_volume_ml(&subs).max(1) as f64 / 1e6 * (1e6 / CELL_VOLUME_ML as f64));
            assert!(times < 1.5, "tick {t}: {times:.2} times too dense at {:?}", [x, y, z]);
        } }
    }
    assert!((7..9).any(|x| sim.world.get(x, 7, 2).substance == WOOD), "it came down");
}

/// A save keeps both the ice in a cell and how much of it a body fills, however much.
#[test]
fn a_save_keeps_ice_and_whoever_stands_in_it() {
    let mut w = World::new(8, 8, 8, 1, celsius(-5));
    for (k, n) in [(1usize, 7u8), (2, 8), (3, 15), (4, 0)] {
        for (x, ice) in [(1, 50_000_000), (3, 0)] {
            w.get_mut(x, k, 2).ice = Mass(ice);
            w.fill([x, k, 2], n);
        }
    }
    let sim = Sim::new(w, Sky::NIGHT);
    let back = checkpoint::import(&checkpoint::export(&sim));
    assert_eq!(back.hash(), sim.hash());
    for (a, b) in sim.world.cells.iter().zip(&back.world.cells) { assert_eq!((a.ice, a.filled, a.bonds, a.marks()), (b.ice, b.filled, b.bonds, b.marks())) }
}

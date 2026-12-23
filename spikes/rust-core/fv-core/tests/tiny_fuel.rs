//! Small dry pieces of fuel (a twig, a stem: about a gram in a 10 cm cell),
//! touched by a small flame in the sun: no store may go negative and the
//! books stay exact. Such a cell's surface layer holds a few millijoules per
//! kelvin, so it is hot within a tick and lights, and pyrolysis used to take
//! more heat from that layer than it held: the surface went below 0 K in the
//! tick it lit (a seedling's twig at the box edge, WO19's browser smoke test).

use fv_core::cell::Cell;
use fv_core::rad::Sky;
use fv_core::sim::{Command, Scheduled, Sim};
use fv_core::cell::VOLATILE;
use fv_core::substance::*;
use fv_core::units::*;
use fv_core::world::World;

/// The sandbox's "ground" scene: stone, soil and a wet grass top at z = 4.
fn ground(nx: usize, ny: usize, nz: usize) -> World {
    let mut w = World::new(nx, ny, nz, 1, celsius(15));
    let subs = w.subs.clone();
    let t = celsius(15);
    let (stone, soil, grass) = (Cell::solid_of(STONE, 1000, 2, t, &subs), Cell::solid_of(SOIL, 1000, 150, t, &subs), Cell::solid_of(GRASS, 1000, 900, t, &subs));
    for y in 0..ny { for x in 0..nx {
        for z in 0..4 { w.set(x, y, z, if z < 2 { stone } else { soil }) }
        w.set(x, y, 4, grass);
    }}
    fv_core::scene::bond_all(&mut w, fv_core::scene::natural_bonds);
    w
}

/// About `mg` milligrams of dry `sub` (no water), at `t`.
fn piece(sub: u8, mg: i64, t: Temperature, subs: &[Substance]) -> Cell {
    let mut c = Cell::solid_of(sub, 1000, 0, t, subs);
    let full = c.solid_mass().0;
    for p in c.solid.iter_mut() { p.0 = p.0 * mg * 1_000 / full }
    c.water = Mass(0);
    c.set_temperature(t, subs);
    c
}

#[test]
fn a_small_dry_twig_lit_by_a_torch_stays_possible_and_the_books_exact() {
    // A twig of a gram (as a seedling's), at both side edges, a corner and
    // the middle; WOOD and the fine fuels.
    for sub in [WOOD, KINDLING, GRASS, LEAVES] {
        for (x, y) in [(0, 12), (23, 13), (23, 23), (12, 12)] {
            let mut w = ground(24, 24, 16);
            let subs = w.subs.clone();
            w.set(x, y, 4, piece(sub, 1_000, celsius(15), &subs));
            let mut sim = Sim::new(w, Sky::afternoon());
            // A torch on it for ten ticks (~1 kW, 50 J a tick).
            for t in 0..10 { sim.schedule(Scheduled { tick: t, peer: 0, seq: t as u32, command: Command::Heat { x: x as u16, y: y as u16, z: 4, energy: joules(50) } }) }
            let before = sim.world.get(x, y, 4).solid[VOLATILE];
            for tick in 0..60 {
                sim.step();
                assert_eq!(sim.first_impossible().map(|i| format!("{i:?}")), None, "substance {sub} at ({x}, {y}): impossible store at tick {tick}");
                assert_eq!((sim.energy_gap(), sim.mass_gap()), (0, 0), "substance {sub} at ({x}, {y}): books at tick {tick}");
            }
            // (So the test can't pass by the flame doing nothing: it burns.)
            let after = sim.world.get(x, y, 4).solid[VOLATILE];
            assert!(after < before, "substance {sub} at ({x}, {y}): the flame burns it ({} → {} µg volatile)", before.0, after.0);
        }
    }
}

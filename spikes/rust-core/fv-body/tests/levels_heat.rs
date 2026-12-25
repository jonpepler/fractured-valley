//! A body's heat on two levels (`fv_core::levels`): heat given to a cell of
//! a coarse brick goes into its coarse cell as a flame's does, booked in the
//! step's command phase. Written straight into the fine cell it was booked
//! but not counted (a coarse brick's fine gas is a copy), and the generated
//! valley's books came up short by what the air took (soak repro
//! `valley_walker_energy_gap_after_a_flame`, −145 J).

use fv_body::body::Build;
use fv_body::Bodies;
use fv_core::cell::Cell;
use fv_core::rad::Sky;
use fv_core::sim::Sim;
use fv_core::substance::{SOIL, STONE};
use fv_core::units::celsius;
use fv_core::world::World;

#[test]
fn heat_into_coarse_bricks_keeps_the_books() {
    let mut w = World::new(32, 8, 24, 7, celsius(15));
    let stone = Cell::solid_of(STONE, 1000, 2, celsius(15), &w.subs.clone());
    for z in 0..2 { for y in 0..8 { for x in 0..32 { w.set(x, y, z, stone) } } }
    let mut sim = Sim::new(w, Sky::NIGHT);
    let bricks = sim.world.bricks();
    // Every brick coarse, and kept so (no regrid).
    sim.enable_levels(fv_core::levels::Params { regrid_every: 0, ..Default::default() }, &vec![true; bricks]);
    let mut bodies = Bodies::default();
    let id = bodies.place(16, 4, 2, Build::PERSON, &sim.world);
    for t in 0..130 {
        bodies.write_loads(&mut sim.world);
        sim.step();
        bodies.step(&mut sim);
        assert_eq!((sim.energy_gap(), sim.mass_gap()), (0, 0), "books at tick {t}");
    }
    let b = bodies.get_mut(id).unwrap();
    assert!(b.given > 0, "the body gave heat to the coarse cells");
}

/// A generated valley as fv-wasm builds one (`valley::build_in`): `metres`
/// across, every brick the generator's, none resident, on two levels.
fn valley(metres: usize, seed: u64) -> Sim {
    use fv_core::gen::{Edits, Generator, Params};
    use fv_core::world::B;
    let g = Generator::new(seed, Params { dryness: 1_000, ..Params::default() });
    let n = ((metres * 10).div_ceil(B)).max(4) as i32;
    let (cx, cy) = ((g.params().valley_x / B as i64) as i32, 160 / B as i32);
    let (x0, y0) = (cx - n / 2, cy - n / 2);
    let (mut lo, mut hi) = (i32::MAX, i32::MIN);
    for by in y0..y0 + n { for bx in x0..x0 + n { let (a, b) = g.column_span(bx, by); lo = lo.min(a); hi = hi.max(b) } }
    let w = g.pool(Edits::new(), [x0, y0, lo], [n as usize, n as usize, (hi - lo + 3) as usize], (g.params().floor_z / B as i64) as i32);
    let mut sim = Sim::new(w, Sky::afternoon());
    sim.enable_levels_gen(fv_core::levels::Params::default(), &[]);
    sim
}

/// A person walking in a generated valley no one has touched: the cells
/// around it aren't resident, so its heat goes through the levels
/// (`Command::Heat`). It sheds what it makes (before, it kept every joule:
/// `given` stayed 0 and its held heat grew a few kJ a minute), and the
/// world's books and its own stay exact every tick.
#[test]
fn a_walker_in_an_untouched_valley_sheds_its_heat() {
    use fv_body::body::Mode;
    use fv_body::units::{mm_s, CELL, Q_PER_UJ};
    use fv_body::Act;
    let mut sim = valley(8, 610_563);
    let (nx, ny, nz) = (sim.world.nx as i64, sim.world.ny as i64, sim.world.nz as i64);
    let mut bodies = Bodies::default();
    let id = bodies.place(nx / 4, ny / 2, nz - 2, Build::PERSON, &sim.world);
    let goal = [3 * nx / 4 * CELL, ny / 2 * CELL];
    let mut peak = 0i128;
    for t in 0..1_200u64 {
        // Back and forth (or up again after a fall).
        let b = bodies.get_mut(id).unwrap();
        if matches!(b.mode, Mode::Stand) {
            let to = if b.pos[0] < nx / 2 * CELL { goal } else { [nx / 4 * CELL, ny / 2 * CELL] };
            bodies.act(id, Act::WalkTo { goal: to, speed: mm_s(1_400) }, &mut sim);
        }
        bodies.write_loads(&mut sim.world);
        sim.step();
        bodies.step(&mut sim);
        assert_eq!((sim.energy_gap(), sim.mass_gap()), (0, 0), "world books at tick {t}");
        let b = bodies.get_mut(id).unwrap();
        assert_eq!(b.gap(), (0, 0), "body books at tick {t}");
        assert_eq!(sim.first_impossible(), None, "tick {t}");
        peak = peak.max(b.heat);
    }
    let b = bodies.get_mut(id).unwrap();
    let made = b.given + b.heat;
    assert!(b.given > 0, "it gave heat to the valley's air");
    // Shedding 100 W plus 1/30 of what it holds a second, a walk's heat
    // (a few hundred W) levels off at ~12 kJ; kept, it would be all of it
    // (~34 kJ over this minute, and rising).
    assert!(made > 25_000_000_000 * Q_PER_UJ, "it walked: {} J made", made / Q_PER_UJ / 1_000_000);
    assert!(peak < 18_000_000_000 * Q_PER_UJ, "held heat stays bounded: peak {} J of {} J made", peak / Q_PER_UJ / 1_000_000, made / Q_PER_UJ / 1_000_000);
}

/// Blood and urine soak into ground nobody is near enough for it to be loaded, or
/// held coarse, as into any other, and stay there; the books exact. (It crashed the
/// first: bug 55. Written into the second as into a fine brick, it could be lost.)
#[test]
fn blood_and_urine_soak_into_ground_far_from_anybody() {
    let coarse = || {
        let mut w = World::new(32, 32, 24, 7, celsius(15));
        let soil = Cell::solid_of(SOIL, 1000, 100, celsius(15), &w.subs.clone());
        for z in 0..4 { for y in 0..32 { for x in 0..32 { w.set(x, y, z, soil) } } }
        let mut sim = Sim::new(w, Sky::NIGHT);
        let bricks = sim.world.bricks();
        sim.enable_levels(fv_core::levels::Params { regrid_every: 0, ..Default::default() }, &vec![true; bricks]);
        (sim, 16, 16)
    };
    let far = || { let s = valley(16, 1_023_932); let (x, y) = (s.world.nx / 2, s.world.ny / 2); (s, x, y) };
    for (what, (mut sim, x, y)) in [("coarse", coarse()), ("not loaded", far())] {
        let top = (0..sim.world.nz).rev().find(|&z| fv_body::ground::solid(&sim.world, [x as i64, y as i64, z as i64])).unwrap();
        let mut bodies = Bodies::default();
        let id = bodies.place(x as i64, y as i64, top as i64 + 1, Build::PERSON, &sim.world);
        // At every point of a coarse step, and after it.
        let mut put = std::collections::BTreeMap::new();
        for t in 0..60 {
            bodies.write_loads(&mut sim.world);
            sim.step();
            bodies.step(&mut sim);
            if t < 40 && t % 5 == 0 {
                if t == 0 { let loaded = sim.world.try_idx(x, y, top - 1).is_some(); assert_eq!(loaded, what == "coarse", "{what}"); }
                let before: i64 = bodies.list[0].mass();
                let bled = bodies.bleed(id, 100_000_000, &mut sim).unwrap();
                assert_eq!(bled.mass, 100_000_000, "{what}: all of it found soil");
                assert_eq!(before - bodies.list[0].mass(), bled.mass, "{what}");
                let b = &mut bodies.list[0];
                (b.thirst, b.frame, b.bladder) = (b.thirst + 200_000_000, b.frame - 200_000_000, b.bladder + 200_000_000);
                let had = bodies.list[0].bladder;
                assert!(matches!(bodies.act(id, fv_body::Act::Relieve, &mut sim), Some(fv_body::body::Outcome::Relieved { mass }) if mass == had), "{what}: urine");
                for c in bled.cells { *put.entry(c.at).or_insert(0) += c.volatile; }
            }
            assert_eq!((sim.energy_gap(), sim.mass_gap()), (0, 0), "{what}: books at tick {t}");
            assert_eq!(bodies.list[0].gap(), (0, 0), "{what}: its books at tick {t}");
            assert_eq!(sim.first_impossible(), None, "{what}, tick {t}");
        }
        // What the caller is told of, cell by cell, is what went there.
        let told: std::collections::BTreeMap<_, _> = bodies.bloodied.iter().map(|c| (c.at, c.volatile)).collect();
        assert_eq!((told.len(), &told), (bodies.bloodied.len(), &put), "{what}");
        // Still there, after 20 ticks more.
        let fresh = if what == "coarse" { coarse().0 } else { far().0 };
        for (c, v) in put {
            let at = |s: &Sim| s.world.get(c[0] as usize, c[1] as usize, c[2] as usize).solid[0].0;
            assert_eq!(at(&sim) - at(&fresh), v, "{what}: what soaked into {c:?}");
        }
    }
}

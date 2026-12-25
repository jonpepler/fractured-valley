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

/// What a body takes in its hand or drinks from ground held coarse leaves it for
/// good, the books exact.
#[test]
fn taking_and_drinking_from_ground_held_coarse_keeps_the_books() {
    use fv_body::body::Outcome;
    use fv_body::units::CELL;
    use fv_body::Act;
    let make = |all: bool| {
        let mut w = World::new(32, 32, 24, 7, celsius(15));
        let subs = w.subs.clone();
        let (soil, water) = (Cell::solid_of(SOIL, 1000, 100, celsius(15), &subs), Cell::puddle(CELL / 1000, celsius(8), &subs));
        for z in 0..4 { for y in 0..32 { for x in 0..32 { w.set(x, y, z, if z == 3 && x >= 18 { water } else { soil }) } } }
        let leaves = Cell::solid_of(fv_core::substance::LEAVES, 1000, 100, celsius(15), &subs);
        w.set(15, 16, 4, leaves);
        let mut sim = Sim::new(w, Sky::NIGHT);
        let bricks = sim.world.bricks();
        sim.enable_levels(fv_core::levels::Params { regrid_every: 0, ..Default::default() }, &vec![all; bricks]);
        sim
    };
    for coarse in [false, true] {
        for act in [Act::Take { cell: [15, 16, 4], hand: 0 }, Act::Drink { cell: [18, 16, 3], mass: 300_000_000 }] {
            let mut sim = make(coarse);
            let mut bodies = Bodies::default();
            let id = bodies.place(16, 16, 4, Build::PERSON, &sim.world);
            let mut got = Vec::new();
            let mut done = None;
            for t in 0..900 {
                if done.is_some_and(|d| t > d + 20) { break }
                bodies.write_loads(&mut sim.world);
                sim.step();
                got.extend(bodies.step(&mut sim).into_iter().map(|o| o.1));
                if t == 2 { assert_eq!(bodies.act(id, act.clone(), &mut sim), None, "coarse {coarse}: {act:?}"); }
                assert_eq!((sim.energy_gap(), sim.mass_gap(), sim.first_impossible()), (0, 0, None), "coarse {coarse}, {act:?}: books at tick {t}");
                assert_eq!(bodies.list[0].gap(), (0, 0));
                if done.is_none() && !got.is_empty() { done = Some(t) }
            }
            assert!(got.iter().any(|o| matches!(o, Outcome::Took { .. } | Outcome::Drank { .. })), "coarse {coarse}, {act:?}: {got:?}");
        }
    }
}

/// Somebody in a valley nobody has been near can pick up what lies there and drink
/// from a pool there too, the books exact.
#[test]
fn taking_and_drinking_where_nothing_is_loaded_keeps_the_books() {
    use fv_body::body::Outcome;
    use fv_body::units::CELL;
    use fv_body::Act;
    for drink in [false, true] {
        let mut sim = valley(16, 1_023_932);
        let (x, y) = (sim.world.nx as i64 / 2, sim.world.ny as i64 / 2);
        let top = |sim: &Sim, x: i64| (0..sim.world.nz as i64).rev().find(|&z| fv_body::ground::solid(&sim.world, [x, y, z])).unwrap();
        let cell = if drink { [x + 1, y, top(&sim, x + 1)] } else { [x, y, top(&sim, x)] };
        let at = cell.map(|v| v as usize);
        if drink {
            // A pool where the ground was, booked as put there and taken away.
            let water = Cell::puddle(CELL / 1000, celsius(8), &sim.world.subs);
            sim.edit_kept(|w, books| {
                let (mut was, mut now) = (fv_core::ledger::Totals::default(), fv_core::ledger::Totals::default());
                was.add(w.get(at[0], at[1], at[2]), &w.subs);
                now.add(&water, &w.subs);
                w.set(at[0], at[1], at[2], water);
                books.commands += now.energy() - was.energy();
                books.commands_mass += now.mass() - was.mass();
            });
            assert_eq!((sim.energy_gap(), sim.mass_gap()), (0, 0), "the pool booked");
        }
        let mut bodies = Bodies::default();
        let id = bodies.place(x, y, top(&sim, x) + 1, Build::PERSON, &sim.world);
        assert!(sim.world.try_idx(at[0], at[1], at[2]).is_none(), "not loaded");
        let mass = |sim: &Sim| { let c = sim.world.get(at[0], at[1], at[2]); c.solid_mass().0 + c.water.0 };
        let was = mass(&sim);
        let mut had = 0;
        for t in 0..900 {
            if had > 0 && t % 20 == 0 { break }
            bodies.write_loads(&mut sim.world);
            sim.step();
            for (_, o) in bodies.step(&mut sim) { if let Outcome::Took { mass } | Outcome::Drank { mass } = o { had += mass } }
            if t == 2 {
                let act = if drink { Act::Drink { cell, mass: 200_000_000 } } else { Act::Take { cell, hand: 0 } };
                assert_eq!(bodies.act(id, act, &mut sim), None, "drink {drink}");
            }
            assert_eq!((sim.energy_gap(), sim.mass_gap(), sim.first_impossible()), (0, 0, None), "drink {drink}: books at tick {t}");
            assert_eq!(bodies.list[0].gap(), (0, 0));
        }
        assert!(had > 0 && mass(&sim) < was, "drink {drink}: had {had} of {was}");
    }
}

/// A flake breaking off a climber's hold leaves it for the air in front exactly, in
/// ground held coarse as in fine, and from the one to the other, at each point of a
/// coarse step (without `write_cell` it was made or lost at three in four); the books
/// exact then and as the flake falls.
#[test]
fn a_flake_off_a_hold_in_ground_held_coarse_keeps_the_books() {
    use fv_body::climb::{break_off, Hold};
    use fv_core::substance::NONE;
    use fv_core::world::B;
    // A bank of soil from x = 16 (a brick's edge, so that wall and air are in
    // different bricks), eight cells high on the ground.
    for (wall, air, when) in [(false, false), (true, false), (false, true), (true, true)].into_iter().flat_map(|(w, a)| (3..7).map(move |t| (w, a, t))) {
        let mut w = World::new(32, 16, 24, 7, celsius(15));
        let soil = Cell::solid_of(SOIL, 1000, 100, celsius(15), &w.subs.clone());
        for z in 0..12 { for y in 0..16 { for x in 0..32 { if z < 4 || x >= 16 { w.set(x, y, z, soil) } } } }
        let mut sim = Sim::new(w, Sky::NIGHT);
        let (nx, bricks) = (32 / B, sim.world.bricks());
        let coarse: Vec<bool> = (0..bricks).map(|i| if i % nx >= 16 / B { wall } else { air }).collect();
        if wall || air { sim.enable_levels(fv_core::levels::Params { regrid_every: 0, ..Default::default() }, &coarse); }
        let what = format!("wall coarse {wall}, air coarse {air}, at tick {when}");
        let mut bodies = Bodies::default();
        bodies.place(14, 8, 4, Build::PERSON, &sim.world);
        // A hold 30 mm deep on the bank's face, which looks towards −x.
        let hold = Hold { cell: [16, 8, 9], face: 1, at: [16 * 100_000, 850_000, 950_000], desc: 5 | (1 << 5) };
        let solid = |sim: &Sim| -> i128 {
            let mut m: i128 = sim.bodies.cells().map(|(_, _, c)| c.solid_mass().0 as i128).sum();
            for z in 0..24 { for y in 0..16 { for x in 0..32 { m += sim.world.get(x, y, z).solid_mass().0 as i128 } } }
            m
        };
        let mut all = 0;
        for t in 0..80 {
            bodies.write_loads(&mut sim.world);
            sim.step();
            bodies.step(&mut sim);
            if t == when {
                let (cell, front) = (|s: &Sim| *s.world.get(16, 8, 9), |s: &Sim| *s.world.get(15, 8, 9));
                let (was, books) = (cell(&sim), (sim.totals().energy(), sim.totals().mass(), bodies.list[0].mass(), bodies.list[0].store));
                all = solid(&sim);
                assert_eq!(front(&sim).substance, NONE, "{what}: air in front");
                assert!(break_off(&bodies.list[0], &mut sim, &hold), "{what}: it broke");
                let (now, flake) = (cell(&sim), front(&sim));
                assert!(now.solid_mass() < was.solid_mass(), "{what}: less of the hold");
                assert_eq!(flake.solid_mass().0, was.solid_mass().0 - now.solid_mass().0, "{what}: the flake is what left it");
                assert_eq!(books, (sim.totals().energy(), sim.totals().mass(), bodies.list[0].mass(), bodies.list[0].store), "{what}: nothing made or lost");
            }
            assert_eq!((sim.energy_gap(), sim.mass_gap(), sim.first_impossible()), (0, 0, None), "{what}: books at tick {t}");
            assert_eq!(bodies.list[0].gap(), (0, 0), "{what}: the climber's at tick {t}");
            if t >= when { assert_eq!(solid(&sim), all, "{what}: solid matter at tick {t}") }
        }
        assert!(sim.world.get(15, 8, 9).solid_mass().0 == 0, "{what}: the flake fell");
    }
}

/// A world saved after somebody has bled onto and taken from ground that isn't loaded
/// comes back the same, and goes on the same for two seconds.
#[test]
fn a_save_after_bleeding_and_taking_where_nothing_is_loaded_goes_on_the_same() {
    use fv_body::body::Outcome;
    use fv_body::{save, Act};
    use fv_core::checkpoint::{export, import};
    let mut sim = valley(16, 1_023_932);
    let (x, y) = (sim.world.nx as i64 / 2, sim.world.ny as i64 / 2);
    let top = |x: i64| (0..sim.world.nz as i64).rev().find(|&z| fv_body::ground::solid(&sim.world, [x, y, z])).unwrap();
    let (feet, cell) = (top(x) + 1, [x + 1, y, top(x + 1)]);
    let mut bodies = Bodies::default();
    let id = bodies.place(x, y, feet, Build::PERSON, &sim.world);
    let unloaded = |sim: &Sim| sim.world.try_idx(cell[0] as usize, cell[1] as usize, cell[2] as usize).is_none();
    let step = |sim: &mut Sim, bodies: &mut Bodies| {
        bodies.write_loads(&mut sim.world);
        sim.step();
        bodies.step(sim)
    };
    assert!(unloaded(&sim));
    for _ in 0..3 { step(&mut sim, &mut bodies); }
    assert_eq!(bodies.bleed(id, 100_000_000, &mut sim).unwrap().mass, 100_000_000);
    assert_eq!(bodies.act(id, Act::Take { cell, hand: 0 }, &mut sim), None);
    let mut t = 0;
    while !step(&mut sim, &mut bodies).iter().any(|o| matches!(o.1, Outcome::Took { mass } if mass > 0)) { t += 1; assert!(t < 900, "never took any") }
    assert!(unloaded(&sim), "still not loaded");
    save::put(&mut sim, &bodies);
    let (mut other, hash) = (import(&export(&sim)), sim.hash());
    assert_eq!(other.hash(), hash, "as saved");
    let mut there = save::take(&mut other).unwrap().unwrap();
    bodies = save::take(&mut sim).unwrap().unwrap();
    for t in 0..40 {
        assert_eq!(step(&mut sim, &mut bodies), step(&mut other, &mut there), "tick {t}");
        assert_eq!((sim.hash(), bodies.digest()), (other.hash(), there.digest()), "tick {t}");
        for s in [&sim, &other] { assert_eq!((s.energy_gap(), s.mass_gap(), s.first_impossible()), (0, 0, None), "tick {t}") }
    }
}

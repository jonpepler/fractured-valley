//! Grazing (`Act::Graze`): leaf out of cells by mouth, every book exact; what can't
//! be digested out again as dung; and the same after a save.

mod common;
use common::DM;
use fv_body::body::*;
use fv_body::drink::HEAD_TICKS;
use fv_body::graze::{leaf, mouthful, CROP, LEAVES_PERMILLE, LOAD};
use fv_body::units::*;
use fv_body::*;
/// What it digests of grass in June, ‰.
const WORTH: i64 = fv_body::food::LEAF_BY_MONTH[fv_body::food::JUNE as usize];
use fv_core::cell::{Cell, CHAR, VOLATILE};
use fv_core::rad::Sky;
use fv_core::scene::{bond_all, natural_bonds};
use fv_core::sim::Sim;
use fv_core::substance::*;
use fv_core::units::{celsius, Mass};

/// 1.6 m × 0.8 m of soil with a cell of grass on it everywhere, at 15 °C. (Small: a tick here
/// costs about 3 µs a cell, air too.)
fn meadow() -> Sim {
    let mut w = common::world(16, 8, 15, 7, celsius(15));
    let subs = w.subs.clone();
    let soil = Cell::solid_of(SOIL, 1000, 100, celsius(15), &subs);
    let grass = Cell::solid_of(GRASS, 1000, 1_000, celsius(15), &subs);
    for z in 0..5 { for y in 0..8 { for x in 0..16 { common::set(&mut w, x, y, z, if z == 4 { grass } else { soil }) } } }
    bond_all(&mut w, natural_bonds);
    Sim::new(w, Sky::NIGHT)
}

fn one(build: Build) -> Bodies {
    let mut b = Bodies::default();
    b.add(Body::new(1, build, build.mass, [7 * DM + CELL / 2, 4 * DM + CELL / 2, 4 * DM], build.store_uj()));
    b
}

/// A tuft ahead of it, in reach.
fn tuft() -> [i64; 3] { [(11 * DM + CELL / 2) / CELL, (4 * DM + CELL / 2) / CELL, 4 * DM / CELL] }

fn check(sim: &Sim, bodies: &Bodies, what: &str) {
    assert_eq!((sim.energy_gap(), sim.mass_gap()), (0, 0), "world books: {what}");
    assert!(sim.first_impossible().is_none(), "impossible: {what}: {:?}", sim.first_impossible());
    for b in &bodies.list { assert_eq!((b.gap(), b.first_impossible()), ((0, 0), None), "body {} books: {what}", b.id); save::sound(b).unwrap() }
}

fn run(sim: &mut Sim, bodies: &mut Bodies, ticks: u64, what: &str) -> Vec<Outcome> {
    let mut out = Vec::new();
    for _ in 0..ticks {
        sim.step();
        out.extend(bodies.step(sim).into_iter().map(|o| o.1));
        check(sim, bodies, what);
    }
    out
}

fn graze(sim: &mut Sim, bodies: &mut Bodies, dry: i64) -> Option<Outcome> { bodies.act(1, Act::Graze { cell: tuft(), dry }, sim) }

/// All the grass there is, µg of dry matter.
fn standing(sim: &Sim) -> i64 { sim.world.cells.iter().filter(|c| c.substance == GRASS).map(|c| c.solid_mass().0).sum() }

/// A roe and a hare each crop what they ask for, at the pace of the animals' valley, and the
/// grass is less by just that. All but the fixed share of it is food.
#[test]
fn a_roe_and_a_hare_crop_what_they_ask_for() {
    for (what, build, in_15_s) in [("a roe", Build::DEER, 800_000), ("a hare", Build::HARE, 183_000)] {
        let mut sim = meadow();
        let mut bodies = one(build);
        run(&mut sim, &mut bodies, 3, what);
        let (full, before) = (mouthful(&bodies.list[0]), standing(&sim));
        assert!((full * 300 / CROP as i64 - in_15_s).abs() < in_15_s / 50, "{what}: {full} µg a mouthful");
        let want = 10 * full;
        assert_eq!(graze(&mut sim, &mut bodies, want), None, "{what}");
        let out = run(&mut sim, &mut bodies, 2 * HEAD_TICKS as u64 + 11 * CROP as u64 + 1, what);
        let [Outcome::Ate { mass, energy }] = out[..] else { panic!("{what}: {out:?}") };
        let b = &bodies.list[0];
        let dry = before - standing(&sim);
        assert!((want - 10..=want).contains(&dry), "{what}: {dry} of {want}");
        assert_eq!(b.mode, Mode::Stand, "{what}");
        assert_eq!(mass - b.gut_water, dry, "{what}");
        let worth = (b.waste.iter().sum::<i64>() + b.dung.iter().sum::<i64>()) as i128 * 1000 / (dry - b.gut_ash) as i128;
        assert!((1000 - WORTH as i128 - 2..=1000 - WORTH as i128).contains(&worth), "{what}: {worth} ‰ of it is waste");
        eprintln!("{what}: {:.1} g dry, {:.1} g with its water, {:.0} kJ of food", dry as f64 / 1e6, mass as f64 / 1e6, energy as f64 / 1e9);
        assert!((9_500..12_000).contains(&(energy / (dry / 1000) / 1000)), "{what}: {} J a g", energy / (dry / 1000) / 1000);
    }
}

/// People and birds don't, nor does anyone out of reach, on bare soil, or for nothing; and it
/// leaves the foot of each plant, moving on to the tuft beside.
#[test]
fn it_leaves_the_foot_of_the_plant_and_goes_on_to_the_next() {
    for build in [Build::MAN, Build::GREAT_TIT] {
        let (mut sim, mut bodies) = (meadow(), one(build));
        run(&mut sim, &mut bodies, 3, "others");
        assert_eq!(graze(&mut sim, &mut bodies, 1_000_000), Some(Outcome::Refused));
    }
    let (mut sim, mut bodies) = (meadow(), one(Build::DEER));
    run(&mut sim, &mut bodies, 3, "a roe");
    let was = bodies.clone();
    for (cell, dry) in [([40 * DM / CELL, 0, 4 * DM / CELL], 1_000_000), ([11 * DM / CELL, 4 * DM / CELL, 4 * DM / CELL - 1], 1_000_000), ([-1, 0, 0], 5), (tuft(), 0)] {
        assert_eq!(bodies.act(1, Act::Graze { cell, dry }, &mut sim), Some(Outcome::Refused), "{cell:?}");
    }
    assert!(bodies.list == was.list);
    let c = tuft();
    let first = leaf(&sim, c);
    assert_eq!(graze(&mut sim, &mut bodies, 3 * first), None);
    let mouthfuls = 3 * first / mouthful(&bodies.list[0]) + 4;
    let out = run(&mut sim, &mut bodies, 2 * HEAD_TICKS as u64 + mouthfuls as u64 * CROP as u64, "a roe");
    assert!(matches!(out[..], [Outcome::Ate { .. }]), "{out:?}");
    assert_eq!(leaf(&sim, c), 0);
    let left = sim.world.get(c[0] as usize, c[1] as usize, c[2] as usize).solid_mass().0;
    let foot = sim.world.subs[GRASS as usize].full_mass.0 * LEAVES_PERMILLE / 1000;
    assert!((foot..foot + 10).contains(&left), "{left} left of {foot}");
}

/// Told to stop, or its ground gone, it keeps what it had and says so.
#[test]
fn it_can_be_called_off() {
    let (mut sim, mut bodies) = (meadow(), one(Build::DEER));
    run(&mut sim, &mut bodies, 3, "a roe");
    assert_eq!(graze(&mut sim, &mut bodies, i64::MAX), None);
    assert!(run(&mut sim, &mut bodies, HEAD_TICKS as u64 + 3 * CROP as u64, "a roe").is_empty());
    assert_eq!(bodies.act(1, Act::Stand, &mut sim), Some(Outcome::Stopped));
    let out = run(&mut sim, &mut bodies, 1, "a roe");
    assert!(matches!(out[..], [Outcome::Interrupted, Outcome::Ate { .. }]), "{out:?}");
}

/// As the food is digested the waste comes out on the soil under it, a load at a time: so its
/// gut empties. Saved and loaded on the way, it ends the same. (A hare: a roe takes half an hour
/// to the first.)
#[test]
fn what_it_cannot_digest_leaves_it() {
    let (mut sim, mut bodies) = (meadow(), one(Build::HARE));
    run(&mut sim, &mut bodies, 3, "a hare");
    let soil = |sim: &Sim| -> i64 { sim.world.cells.iter().filter(|c| c.substance == SOIL).map(|c| c.solid[VOLATILE].0 + c.solid[CHAR].0).sum() };
    let before = soil(&sim);
    assert_eq!(graze(&mut sim, &mut bodies, 5_000_000), None);
    let mut copy: Option<(Sim, Bodies)> = None;
    let mut full = 0;
    for t in 0..20_000u64 {
        sim.step();
        let was = bodies.pours;
        bodies.step(&mut sim);
        if let Some((s, b)) = &mut copy { s.step(); b.step(s); }
        full = full.max(bodies.list[0].stomach_mass);
        if t % 200 == 0 || bodies.pours > was { check(&sim, &bodies, "a hare"); }
        // (Just before the first load goes, as near as makes no matter.)
        if copy.is_none() && bodies.list[0].dung.iter().sum::<i64>() > 1_600_000 {
            let loaded = save::decode(&save::encode(&bodies)).unwrap();
            assert!(loaded.list == bodies.list);
            copy = Some((fv_core::checkpoint::import(&fv_core::checkpoint::export(&sim)), loaded));
        }
        if bodies.pours == 1 { eprintln!("the first load after {} s", t / 20); break }
    }
    let b = &bodies.list[0];
    let out = soil(&sim) - before;
    eprintln!("{:.2} g dry into the soil, {:.2} g of waste still in it; beyond what soil holds {} J", out as f64 / 1e6, b.waste.iter().chain(&b.dung).sum::<i64>() as f64 / 1e6, bodies.soaked_q / Q_PER_UJ / 1_000_000);
    assert_eq!(bodies.pours, 1);
    assert!(out >= b.build.mass / 1_000_000 * LOAD && b.stomach_mass < full / 2, "{out} out, {} of {full} left", b.stomach_mass);
    let (s, c) = copy.unwrap();
    assert_eq!((s.hash(), c.digest()), (sim.hash(), bodies.digest()));
}

/// On ground frozen through, its pores full of ice, it leaves its dung dry: ice takes up the room
/// water would.
#[test]
fn on_frozen_ground_its_dung_goes_dry() {
    let mut w = common::world(16, 8, 15, 7, celsius(-5));
    let subs = w.subs.clone();
    let mut soil = Cell::solid_of(SOIL, 1000, 0, celsius(-5), &subs);
    soil.ice = Mass(soil.water_capacity(&subs).0 / 100 * 95);
    soil.set_temperature(celsius(-5), &subs);
    // (Its leaves' water liquid yet: what it drinks with them is what it could leave.)
    let grass = Cell::solid_of(GRASS, 1000, 1_000, celsius(-5), &subs);
    for z in 0..5 { for y in 0..8 { for x in 0..16 { common::set(&mut w, x, y, z, if z == 4 { grass } else { soil }) } } }
    bond_all(&mut w, natural_bonds);
    let (mut sim, mut bodies) = (Sim::new(w, Sky::NIGHT), one(Build::HARE));
    run(&mut sim, &mut bodies, 3, "a hare");
    let wet = |sim: &Sim| -> i64 { sim.world.cells.iter().filter(|c| c.substance == SOIL).map(|c| c.water.0 + c.ice.0).sum() };
    assert_eq!(graze(&mut sim, &mut bodies, 5_000_000), None);
    for _ in 0..20_000 {
        sim.step();
        let (was, before, gut) = (bodies.pours, wet(&sim), bodies.list[0].gut_water);
        bodies.step(&mut sim);
        if bodies.pours > was {
            assert!(gut > 1_000_000, "{gut} µg of water it could leave");
            check(&sim, &bodies, "a hare on frozen ground");
            assert!(wet(&sim) <= before, "{} µg of water into soil full of ice", wet(&sim) - before);
            return;
        }
    }
    panic!("no dung");
}

/// It dies with a full gut: what is in it goes back to the world, books closed.
#[test]
fn a_full_gut_goes_with_the_dead() {
    let (mut sim, mut bodies) = (meadow(), one(Build::DEER));
    fv_rot::subs::add_to_world(&mut sim.world);
    run(&mut sim, &mut bodies, 3, "a roe");
    assert_eq!(graze(&mut sim, &mut bodies, 5_000_000), None);
    run(&mut sim, &mut bodies, 2_500, "a roe");
    assert!(bodies.list[0].waste[0] > 0 && bodies.list[0].mode == Mode::Stand);
    bodies.die(1, &mut sim).unwrap();
    check(&sim, &bodies, "dead");
    run(&mut sim, &mut bodies, 20, "dead");
}

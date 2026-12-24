//! Drinking (`Act::Drink`): water and its warmth from an open-water cell into
//! the stomach, every book exact; and from there into a body short of it.

mod common;
use common::DM;
use fv_body::body::*;
use fv_body::drink::{self, GULP};
use fv_body::units::*;
use fv_body::*;
use fv_core::cell::Cell;
use fv_core::rad::Sky;
use fv_core::scene::{bond_all, natural_bonds};
use fv_core::sim::Sim;
use fv_core::substance::*;
use fv_core::units::{celsius, Mass};

const KG: i64 = 1_000_000_000;

/// 4 m × 2.4 m of soil 0.4 m deep, with a pool 1 dm deep from x = 2.4 m to
/// 3.2 m, its top level with the ground, at 8 °C.
fn scene() -> Sim {
    let mut w = common::world(40, 24, 24, 7, celsius(15));
    let subs = w.subs.clone();
    let soil = Cell::solid_of(SOIL, 1000, 100, celsius(15), &subs);
    let water = Cell::puddle(CELL / 1000, celsius(8), &subs);
    for z in 0..4 { for y in 0..24 { for x in 0..40 { common::set(&mut w, x, y, z, if z == 3 && (24..32).contains(&x) { water } else { soil }) } } }
    bond_all(&mut w, natural_bonds);
    Sim::new(w, Sky::NIGHT)
}

fn one(build: Build) -> Bodies {
    let mut b = Bodies::default();
    // (A small bird at the very edge.)
    let x = if build.wing().is_some() { 23 * DM + 60_000 } else { 22 * DM + 80_000 };
    b.add(Body::new(1, build, build.mass, [x, 12 * DM + CELL / 2, 4 * DM], build.store_uj()));
    b
}

/// The pool cell nearest the bank.
fn pool() -> [i64; 3] { [24 * DM / CELL, (12 * DM + CELL / 2) / CELL, 4 * DM / CELL - 1] }

fn check(sim: &Sim, bodies: &Bodies, what: &str) {
    assert_eq!((sim.energy_gap(), sim.mass_gap()), (0, 0), "world books: {what}");
    assert!(sim.first_impossible().is_none(), "impossible: {what}: {:?}", sim.first_impossible());
    for b in &bodies.list { assert_eq!((b.gap(), b.first_impossible()), ((0, 0), None), "body {} books: {what}", b.id) }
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

/// A person, a roe, a fox, a hare and a tit each drink ten mouthfuls, no more
/// than they asked for, and stand again.
#[test]
fn everyone_drinks_what_they_ask_for() {
    for (what, build) in [("a man", Build::MAN), ("a girl of 6", Build::villager(true, 6)), ("a roe", Build::DEER), ("a fox", Build::FOX), ("a hare", Build::HARE), ("a tit", Build::GREAT_TIT)] {
        let mut sim = scene();
        let mut bodies = one(build);
        run(&mut sim, &mut bodies, 3, what);
        let want = 10 * drink::mouthful(&bodies.list[0]);
        assert_eq!(bodies.act(1, Act::Drink { cell: pool(), mass: want }, &mut sim), None, "{what}");
        let out = run(&mut sim, &mut bodies, 2 * 24 + 10 * GULP as u64 + 1, what);
        assert_eq!(out, [Outcome::Drank { mass: want }], "{what}");
        let b = &bodies.list[0];
        assert_eq!((b.mode.clone(), b.gut_water, b.stomach_mass), (Mode::Stand, want, want), "{what}");
        eprintln!("{what}: {:.2} g in 10 mouthfuls", want as f64 / 1e6);
    }
}

/// Nothing to drink, or out of reach, or a full stomach: refused, and nothing
/// moves. A puddle is drunk dry and no further.
#[test]
fn no_water_no_drink() {
    let mut sim = scene();
    let mut bodies = one(Build::MAN);
    run(&mut sim, &mut bodies, 3, "standing");
    let [x, y, z] = pool();
    let far = [31 * DM / CELL, y, z];
    for (cell, mass) in [([x - 2, y, z], KG), (far, KG), (pool(), 0), ([-1, y, z], KG), ([x, y, z + 3], KG)] {
        assert_eq!(bodies.act(1, Act::Drink { cell, mass }, &mut sim), Some(Outcome::Refused), "{cell:?}");
    }
    let b = &mut bodies.list[0];
    let q = q_of_uj(fv_body::die::warmth_uj([0; 3], 2 * KG, fv_body::die::FLESH_HEAT));
    (b.stomach_mass, b.gut_water, b.gut_heat, b.taken, b.taken_mass) = (2 * KG, 2 * KG, q, b.taken + q, b.taken_mass + 2 * KG);
    assert_eq!(bodies.act(1, Act::Drink { cell: pool(), mass: KG }, &mut sim), Some(Outcome::Refused), "full");

    // 40 g in a hollow.
    let mut w = common::world(40, 24, 24, 7, celsius(15));
    let subs = w.subs.clone();
    let soil = Cell::solid_of(SOIL, 1000, 2, celsius(15), &subs);
    for k in 0..4 { for j in 0..24 { for i in 0..40 { common::set(&mut w, i, j, k, soil) } } }
    let mut puddle = Cell::puddle(CELL / 1000, celsius(8), &subs);
    puddle = Cell::puddle_um((CELL as i128 * 40_000_000 / puddle.water.0 as i128) as i64, celsius(8), &subs);
    w.set(x as usize, y as usize, z as usize, puddle);
    bond_all(&mut w, natural_bonds);
    let mut sim = Sim::new(w, Sky::NIGHT);
    let mut bodies = one(Build::MAN);
    run(&mut sim, &mut bodies, 3, "puddle");
    assert_eq!(bodies.act(1, Act::Drink { cell: pool(), mass: KG }, &mut sim), None);
    let out = run(&mut sim, &mut bodies, 160, "puddle");
    let [Outcome::Drank { mass }] = out[..] else { panic!("{out:?}") };
    assert!((39_990_000..=40_010_000).contains(&mass), "{mass}");
    let left = sim.world.get(x as usize, y as usize, z as usize).water;
    assert_eq!(left, Mass(0));
}

/// Told to stand part way, it stops with what it has had; and the ground going
/// from under it is a fall.
#[test]
fn a_drink_cut_short() {
    let mut sim = scene();
    let mut bodies = one(Build::MAN);
    run(&mut sim, &mut bodies, 3, "standing");
    assert_eq!(bodies.act(1, Act::Drink { cell: pool(), mass: KG }, &mut sim), None);
    run(&mut sim, &mut bodies, 24 + 3 * GULP as u64 + 5, "drinking");
    assert_eq!(bodies.act(1, Act::Eat { hand: 0 }, &mut sim), Some(Outcome::Refused));
    bodies.act(1, Act::Stand, &mut sim);
    let out = run(&mut sim, &mut bodies, 5, "stopped");
    assert_eq!(out, [Outcome::Interrupted, Outcome::Drank { mass: 3 * drink::mouthful(&bodies.list[0]) }]);
}

/// One who has bled drinks, and is whole again.
#[test]
fn the_wounded_drink_and_mend() {
    let mut sim = scene();
    let mut bodies = one(Build::MAN);
    run(&mut sim, &mut bodies, 3, "standing");
    bodies.bleed(1, KG, &mut sim).unwrap();
    let short = bodies.list[0].thirst;
    assert!(short > KG * 3 / 10);
    assert_eq!(bodies.act(1, Act::Drink { cell: pool(), mass: short }, &mut sim), None);
    let out = run(&mut sim, &mut bodies, 24 * 2 + 40 * GULP as u64, "drinking");
    assert_eq!(out, [Outcome::Drank { mass: short }]);
    assert!(bodies.list[0].gut_water + (short - bodies.list[0].thirst) >= short * 99 / 100, "{}", bodies.list[0].gut_water);
    for _ in 0..150 * 1_200 { sim.world.tick += 1; bodies.step(&mut sim); }
    check(&sim, &bodies, "mended");
    assert!(bodies.list[0].thirst < short / 50, "{} of {short}", bodies.list[0].thirst);
}

/// Kneeling to drink at the very edge, no one's knees, shins or feet are drawn
/// down over the water (a knee bends out over it on the way): only the hands
/// reach it.
#[test]
fn a_drinker_kneels_on_the_bank() {
    use fv_draw::biped as J;
    for back in [20_000, 80_000, 200_000, 300_000] {
        let mut sim = scene();
        let mut bodies = Bodies::default();
        bodies.add(Body::new(1, Build::WOMAN, Build::WOMAN.mass, [24 * DM - back, 12 * DM + CELL / 2, 4 * DM], Build::WOMAN.store_uj()));
        run(&mut sim, &mut bodies, 3, "standing");
        assert_eq!(bodies.act(1, Act::Drink { cell: pool(), mass: KG / 20 }, &mut sim), None);
        let mut dipped = false;
        for _ in 0..130 {
            run(&mut sim, &mut bodies, 1, "drinking");
            let down = matches!(&bodies.list[0].mode, Mode::Drink(d) if d.stage == drink::Stage::Drink);
            for frac in [0.0, 0.5] {
                let f = bodies.figures(Some(&sim.world), sim.world.tick, frac).remove(0);
                let edge = (24 * DM / CELL) as f32;
                for k in [J::L_KNEE, J::R_KNEE, J::L_FOOT, J::R_FOOT, J::PELVIS] { assert!(!down || f.joints[k][0] < edge + 0.2, "{back} um back: joint {k} at {:?}, the edge at {edge}", f.joints[k]) }
                dipped |= f.joints[J::L_HAND][0] > edge && f.joints[J::L_HAND][2] < (4 * DM / CELL) as f32 + 0.5;
            }
        }
        assert!(dipped, "{back} um back: the hands reach the water");
    }
}

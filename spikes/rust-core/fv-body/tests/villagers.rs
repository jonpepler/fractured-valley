//! The valley's people by sex and age (WO24): each pays Henry's (2005)
//! basal rate for who they are, the reference man's is untouched, and the
//! builds sit, walk, step up, kneel for a take and save with every
//! book exact.

mod common;
use common::DM;
use fv_body::body::*;
use fv_body::tee::*;
use fv_body::units::*;
use fv_body::wild::Posture;
use fv_body::*;
use fv_core::cell::Cell;
use fv_core::rad::Sky;
use fv_core::scene::{bond_all, natural_bonds};
use fv_core::sim::Sim;
use fv_core::substance::*;
use fv_core::units::celsius;
use fv_core::world::World;

const KG: i64 = 1_000_000_000;

/// q per tick as kcal per day (1 kcal = 4 184 J, 1 J = 5×10¹⁸ q).
fn kcal_day(q: i128) -> f64 { (q * TEE_TICKS) as f64 / 5e18 / 4184.0 }

/// All twelve bands against the paper's equations (its Table 13), typed out
/// here again in its own units, at 50 kg.
#[test]
fn each_sex_and_age_pays_henrys_rate() {
    let man = [(1, 61.0, -33.7), (5, 23.3, 514.0), (14, 18.4, 581.0), (25, 16.0, 545.0), (45, 14.2, 593.0), (70, 13.5, 514.0)];
    let woman = [(1, 58.9, -23.1), (5, 20.1, 507.0), (14, 11.1, 761.0), (25, 13.1, 558.0), (45, 9.74, 694.0), (70, 10.1, 569.0)];
    for (rows, w) in [(man, false), (woman, true)] {
        for (age, a, b) in rows {
            let who = if w { Who::Woman { age } } else { Who::Man { age } };
            let got = kcal_day(person_bmr_q(who, 50 * KG));
            assert!((got - (a * 50.0 + b)).abs() < 0.01, "{who:?}: {got} kcal/day, not {}", a * 50.0 + b);
        }
    }
    // A birthday starts the next band.
    for (age, next) in [(2, 3), (9, 10), (17, 18), (29, 30), (59, 60)] {
        assert_ne!(henry_band(true, age), henry_band(true, next));
        assert_ne!(henry_band(false, age), henry_band(false, next));
    }
    // An empty frame never earns energy.
    assert_eq!(person_bmr_q(Who::Woman { age: 1 }, 0), 0);
    // The reference man is tee9's, and close to Henry's own 30–60 y man.
    assert_eq!(person_bmr_q(Who::Reference, 70 * KG), TEE9_BMR_MW * Q_PER_MW_TICK);
    assert!((kcal_day(person_bmr_q(Who::Reference, 70 * KG)) - kcal_day(person_bmr_q(Who::Man { age: 45 }, 70 * KG))).abs() < 2.0);
}

/// Stone ground 0.4 m deep, a 0.4 m step up from x = 3 m, and a stone to
/// take on it at `STONE_AT`.
const STONE_AT: [i64; 3] = [43, 6, 8];
fn field() -> World {
    let mut w = common::world(48, 12, 28, 7, celsius(15));
    let stone = Cell::solid_of(STONE, 1000, 2, celsius(15), &w.subs.clone());
    for z in 0..4 { for y in 0..12 { for x in 0..48 { common::set(&mut w, x, y, z, stone) } } }
    for z in 4..8 { for y in 0..12 { for x in 30..48 { common::set(&mut w, x, y, z, stone) } } }
    let c = common::cell_of_dm(STONE_AT);
    w.set(c[0] as usize, c[1] as usize, c[2] as usize, stone);
    bond_all(&mut w, natural_bonds);
    w
}

fn until(sim: &mut Sim, bodies: &mut Bodies, n: u64, what: &str, want: impl Fn(&Outcome) -> bool) {
    for _ in 0..n {
        bodies.write_loads(&mut sim.world);
        sim.step();
        let o = bodies.step(sim);
        let t = sim.world.tick;
        assert_eq!((sim.energy_gap(), sim.mass_gap()), (0, 0), "{what}: world books at tick {t}");
        assert!(sim.first_impossible().is_none(), "{what}: impossible at tick {t}");
        assert_eq!(bodies.list[0].gap(), (0, 0), "{what}: body books at tick {t}");
        // Restored from a save, the same state.
        save::sound(&bodies.list[0]).unwrap();
        if t % 16 == 0 { let s = save::encode(bodies); assert_eq!(save::encode(&save::decode(&s).unwrap()), s) }
        if o.iter().any(|x| want(&x.1)) { return }
    }
    panic!("{what}: not reached in {n} ticks: {:?}", bodies.list[0].mode)
}

fn a_day_out(build: Build) {
    let mut sim = Sim::new(field(), Sky::NIGHT);
    let mut bodies = Bodies::default();
    let at = [12 * DM + DM / 2, 6 * DM + DM / 2, 4 * DM];
    bodies.add(Body::new(1, build, build.mass, at, 50_000_000_000));
    assert_eq!(bodies.list[0].build, build);
    let act = |b: &mut Bodies, s: &mut Sim, a: Act| assert_eq!(b.act(1, a, s), None, "{build:?} at tick {}", s.world.tick);
    act(&mut bodies, &mut sim, Act::Posture(Posture::Sit));
    until(&mut sim, &mut bodies, 200, "sit", |o| *o == Outcome::Posed(Posture::Sit));
    act(&mut bodies, &mut sim, Act::Stand);
    until(&mut sim, &mut bodies, 200, "up", |o| *o == Outcome::Up);
    act(&mut bodies, &mut sim, Act::WalkTo { goal: [40 * DM + DM / 2, at[1]], speed: mm_s(1_200) });
    until(&mut sim, &mut bodies, 400, "walk up the step", |o| *o == Outcome::Arrived);
    assert_eq!(bodies.list[0].pos[2], 8 * DM, "{build:?} on the step");
    // The stone at the feet: kneels for it, stands again with a hand's load.
    act(&mut bodies, &mut sim, Act::Take { cell: common::cell_of_dm(STONE_AT), hand: 0 });
    let knelt = matches!(bodies.list[0].mode, Mode::Rest(_));
    assert!(knelt, "{build:?} kneels for the stone");
    until(&mut sim, &mut bodies, 300, "take", |o| matches!(o, Outcome::Took { mass } if *mass > 0));
}

#[test]
fn women_and_men_of_every_build_sit_walk_step_up_and_take() {
    std::thread::scope(|s| {
        for b in [Build::MAN, Build::WOMAN, Build::HADZA_MAN, Build::HADZA_WOMAN] { s.spawn(move || a_day_out(b)); }
    });
}

/// Children grow: every year taller, heavier and longer-legged, from WHO's
/// medians under 3 to the valley's adults at 18 with no jump, in sane
/// proportions, on Henry's rate for their age.
#[test]
fn children_grow_from_whos_medians_to_the_valleys_adults() {
    for woman in [true, false] {
        let all: Vec<Build> = (0..=18).map(|a| Build::villager(woman, a)).collect();
        for (a, b) in all.iter().enumerate() {
            let (h, m) = (b.height as f64 / 1e6, b.mass as f64 / 1e9);
            let w = kcal_day(person_bmr_q(b.who, b.mass)) * 4184.0 / 86400.0;
            eprintln!("{} {a:2}: {:.1} cm, {m:.1} kg, BMI {:.1}, hip {:.0} cm, step {:.0} cm, fat {:.1} kg, basal {w:.0} W", if woman { "girl" } else { "boy " }, h * 100.0, m / h / h, b.leg as f64 / 1e4, b.step_up as f64 / 1e4, b.fat as f64 / 1e9);
            assert!((14.0..25.0).contains(&(m / h / h)), "a sane build at {a}");
            assert_eq!(b.who, if woman { Who::Woman { age: a as u8 } } else { Who::Man { age: a as u8 } });
        }
        for (a, p) in all.windows(2).enumerate() {
            assert!(p[1].height > p[0].height && p[1].mass > p[0].mass && p[1].leg > p[0].leg && p[1].step_up >= p[0].step_up, "grows from {a} to {}", a + 1);
            let up = (p[1].height - p[0].height) as f64 / p[1].height as f64;
            assert!(up < if a == 0 { 0.25 } else if a < 3 { 0.12 } else { 0.06 }, "no jump from {a} to {}: {up}", a + 1);
        }
        // The middle of a year is between WHO's medians at its ends.
        let (one, two, h1, h2) = if woman { (8.9, 11.5, 74.0, 85.7) } else { (9.6, 12.2, 75.7, 87.1) };
        assert!((one..two).contains(&(all[1].mass as f64 / 1e9)) && (h1..h2).contains(&(all[1].height as f64 / 1e4)));
    }
}

/// Children of all ages do what adults do, at their own pace and over steps
/// they can take, with every book exact; and die as all of themselves.
#[test]
fn children_sit_walk_step_up_take_and_die() {
    std::thread::scope(|s| for (woman, age) in [(true, 1), (false, 3), (true, 6), (false, 10), (true, 14)] { s.spawn(move || {
        let build = Build::villager(woman, age);
        let mut w = common::world(48, 12, 28, 7, celsius(15));
        fv_rot::subs::add_local(&mut w.subs);
        let stone = Cell::solid_of(STONE, 1000, 2, celsius(15), &w.subs.clone());
        for z in 0..4 { for y in 0..12 { for x in 0..48 { common::set(&mut w, x, y, z, stone) } } }
        // A step up from x = 3 m as high as whole cells let them take.
        let up = build.up_rows();
        for z in 0..up as usize { for y in 0..w.ny { for x in common::cells(30) as usize..w.nx { w.set(x, y, common::cells(4) as usize + z, stone) } } }
        // A pebble to take, at the feet at the end of the walk (15 cm ahead: a
        // toddler's arm is 33 cm).
        let at_end = [common::cells(40), common::cells(6), common::cells(4) + up];
        w.set(at_end[0] as usize, at_end[1] as usize, at_end[2] as usize, Cell::solid_of(STONE, 60, 2, celsius(15), &w.subs.clone()));
        bond_all(&mut w, natural_bonds);
        let mut sim = Sim::new(w, Sky::NIGHT);
        let mut bodies = Bodies::default();
        let at = [12 * DM + DM / 2, 6 * DM + DM / 2, 4 * DM];
        bodies.add(Body::new(1, build, build.mass, at, build.store_uj()));
        let what = format!("{build:?}");
        let act = |b: &mut Bodies, s: &mut Sim, a: Act| assert_eq!(b.act(1, a, s), None, "{what} at tick {}", s.world.tick);
        act(&mut bodies, &mut sim, Act::Posture(Posture::Sit));
        until(&mut sim, &mut bodies, 200, "sit", |o| *o == Outcome::Posed(Posture::Sit));
        act(&mut bodies, &mut sim, Act::Stand);
        until(&mut sim, &mut bodies, 200, "up", |o| *o == Outcome::Up);
        // An adult's 1.2 m/s at the same Froude number.
        let speed = mm_s((1_200.0 * (build.leg as f64 / Build::PERSON.leg as f64).sqrt()) as i64);
        act(&mut bodies, &mut sim, Act::WalkTo { goal: [38 * DM + DM / 2, at[1]], speed });
        until(&mut sim, &mut bodies, 800, "walk up the step", |o| *o == Outcome::Arrived);
        assert_eq!(bodies.list[0].pos[2], 4 * DM + up * CELL, "{what} on the step");
        act(&mut bodies, &mut sim, Act::Take { cell: at_end, hand: 0 });
        until(&mut sim, &mut bodies, 300, "take", |o| matches!(o, Outcome::Took { mass } if *mass > 0));
        let (given, m) = (bodies.list[0].energy(), bodies.list[0].mass());
        let d = bodies.die(1, &mut sim).expect("room to lie");
        assert_eq!((sim.energy_gap(), sim.mass_gap()), (0, 0), "{what} dead");
        assert_eq!((d.breath_mass + d.mass + d.held_mass, d.given), (m, given));
        assert!(joules(d.die_unplaced_q).abs() < 2_000.0 * (build.mass as f64 / 1e9) + 500.0, "{what}: {} J unplaced", joules(d.die_unplaced_q));
    }); });
}

/// A baby stays where it is put: it can't be sent walking, but an adult can
/// pick it up and carry it.
#[test]
fn a_baby_is_carried() {
    let mut sim = Sim::new(field(), Sky::NIGHT);
    let mut bodies = Bodies::default();
    let baby = Build::villager(false, 0);
    let at = [12 * DM + DM / 2, 6 * DM + DM / 2, 4 * DM];
    bodies.add(Body::new(1, Build::WOMAN, Build::WOMAN.mass, at, Build::WOMAN.store_uj()));
    bodies.add(Body::new(2, baby, baby.mass, [at[0] + 400_000, at[1], at[2]], baby.store_uj()));
    assert_eq!(bodies.act(2, Act::WalkTo { goal: [20 * DM, at[1]], speed: mm_s(300) }, &mut sim), Some(Outcome::Refused));
    assert_eq!(bodies.act(1, Act::Carry { partner: 2 }, &mut sim), None);
    until(&mut sim, &mut bodies, 100, "lift", |o| matches!(o, Outcome::Lifted { mass } if (0..1_000_000).contains(&(baby.mass - *mass))));
    assert_eq!(bodies.act(1, Act::WalkTo { goal: [25 * DM, at[1]], speed: mm_s(1_000) }, &mut sim), None);
    until(&mut sim, &mut bodies, 200, "carry", |o| *o == Outcome::Arrived);
}

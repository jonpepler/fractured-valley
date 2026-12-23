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

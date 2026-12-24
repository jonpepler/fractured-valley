//! The water a body loses all day (`water`): off by default, near what is
//! measured in people at rest, and every book exact.

mod common;
use common::DM;
use fv_body::body::*;
use fv_body::units::*;
use fv_body::*;
use fv_core::cell::Cell;
use fv_core::rad::Sky;
use fv_core::scene::{bond_all, natural_bonds};
use fv_core::sim::Sim;
use fv_core::substance::*;
use fv_core::units::celsius;

const KG: i64 = 1_000_000_000;

fn scene() -> Sim {
    let mut w = common::world(40, 24, 24, 7, celsius(20));
    let soil = Cell::solid_of(SOIL, 1000, 100, celsius(20), &w.subs);
    for z in 0..4 { for y in 0..24 { for x in 0..40 { common::set(&mut w, x, y, z, soil) } } }
    bond_all(&mut w, natural_bonds);
    Sim::new(w, Sky::NIGHT)
}

fn one(build: Build) -> Bodies {
    let mut b = Bodies::default();
    b.add(Body::new(1, build, build.mass, [20 * DM + CELL / 2, 12 * DM + CELL / 2, 4 * DM], build.store_uj()));
    b
}

/// A man lying at rest at his basal rate, in air at 20 °C and half damp:
/// about 30 g an hour in all, about half of it through the skin (Taylor &
/// Machado-Moreira 2013), counting the water he makes as he burns fat.
#[test]
fn a_resting_man_loses_what_is_measured() {
    let b = Body::new(1, Build::MAN, 70 * KG, [0; 3], Build::MAN.store_uj());
    // An hour's fat at 77 W, µg.
    let burnt = 77 * 3_600 * 1_000_000 / FAT_UJ_PER_UG;
    let half_damp = fv_core::tables::tables().saturated_at(celsius(20)) / 2;
    let (breath, skin) = fv_body::water::lost(&b, burnt, half_damp);
    let (skin, made) = (skin * 3_600, burnt * 1_093 / 1_000);
    let g = |m: i64| m as f64 / 1e6;
    eprintln!("breath {:.1} g/h of his own and {:.1} he made, skin {:.1}", g(breath), g(made), g(skin));
    let all = g(breath + made + skin);
    assert!((24.0..36.0).contains(&all), "{all} g/h");
    assert!((0.4..0.6).contains(&(g(skin) / all)), "half through the skin");
    // In air as damp as his breath, only the skin's.
    let wet = fv_core::tables::tables().saturated_at(celsius(33));
    assert_eq!(fv_body::water::lost(&b, burnt, wet).0, 0);
}

/// Off, nobody is ever short of water. On, everyone is, a little more each
/// second, and lighter by it; the world has it as vapour; the books are exact.
#[test]
fn only_with_the_switch_on() { the_switch(300, false) }

/// The same for a minute, off for every kind too, every night.
#[test]
#[ignore = "ten worlds for a minute each: slow-tests.yml"]
fn only_with_the_switch_on_for_a_minute() { the_switch(1_200, true) }

fn the_switch(ticks: u64, all: bool) {
    for (what, build) in [("a man", Build::MAN), ("a roe", Build::DEER), ("a fox", Build::FOX), ("a hare", Build::HARE), ("a tit", Build::GREAT_TIT)] {
        // (Off is the same for everyone: a man is enough.)
        for on in if all || what == "a man" { vec![false, true] } else { vec![true] } {
            let mut sim = scene();
            let mut bodies = one(build);
            assert!(!bodies.dries, "off unless asked for");
            bodies.dries = on;
            for t in 0..ticks {
                sim.step();
                bodies.step(&mut sim);
                if t % 50 == 0 {
                    assert_eq!((sim.energy_gap(), sim.mass_gap()), (0, 0), "world books: {what}");
                    assert!(sim.first_impossible().is_none(), "{what}: {:?}", sim.first_impossible());
                    assert_eq!((bodies.list[0].gap(), bodies.list[0].first_impossible()), ((0, 0), None), "{what}");
                }
            }
            let b = &bodies.list[0];
            assert_eq!(b.thirst > 0, on, "{what}");
            if on {
                let day = b.thirst as f64 * 1_728_000.0 / ticks as f64 / b.build.mass as f64 * 100.0;
                eprintln!("{what}: {:.1} g/h, {day:.1} % of its mass a day", b.thirst as f64 * 72_000.0 / ticks as f64 / 1e6);
                let back = fv_body::save::decode(&fv_body::save::encode(&bodies)).unwrap();
                assert!(back.dries && back.digest() == bodies.digest());
            }
        }
    }
}

/// Known gap (fv-soak/known-gaps/wo24-bodies.tsv): bodies don't lose water
/// yet, as `Bodies::dries` is off until their minds can choose to drink.
#[test]
#[should_panic(expected = "bodies don't lose water yet")]
fn a_day_without_a_drink_makes_anyone_thirsty() {
    let mut sim = scene();
    let mut bodies = one(Build::MAN);
    for _ in 0..100 { sim.step(); bodies.step(&mut sim); }
    assert!(bodies.list[0].thirst > 0, "bodies don't lose water yet");
}

/// A person sweats in the heat and at work, not in the cold: what of their
/// heat can't leave dry. In damp heat the air takes less than they need to
/// lose. An animal doesn't sweat (yet).
#[test]
fn people_sweat_when_they_must() {
    let sat = |t: i64| fv_core::tables::tables().saturated_at(celsius(t));
    let b = Body::new(1, Build::MAN, 70 * KG, [0; 3], Build::MAN.store_uj());
    let g_h = |w: i64, t: i64, damp: i64| fv_body::water::sweat(&b, w * 1_000_000, celsius(t), sat(t) * damp / 100) as f64 * 3_600.0 / 1e6;
    for (what, w) in [("at rest", 77), ("standing about", 135), ("walking fast", 400)] {
        let row: Vec<String> = [0, 10, 20, 30, 40].iter().map(|&t| format!("{t} C {:.0}", g_h(w, t, 40))).collect();
        eprintln!("{what}, {w} W: g/h at {}", row.join(", "));
    }
    assert_eq!(g_h(77, 20, 50), 0.0, "none at rest at 20 C");
    assert_eq!(g_h(135, 10, 50), 0.0, "none standing about at 10 C");
    assert!(g_h(77, 30, 40) > 0.0 && g_h(77, 40, 40) > g_h(77, 30, 40));
    assert!(g_h(400, 20, 50) > 150.0, "hard at work it pours: {}", g_h(400, 20, 50));
    assert!(g_h(400, 35, 95) < g_h(400, 35, 20) / 2.0, "damp heat");
    assert!(g_h(3_000, 45, 5) < 900.0, "no more than the glands give");
    let d = Body::new(1, Build::DEER, Build::DEER.mass, [0; 3], Build::DEER.store_uj());
    assert_eq!(fv_body::water::sweat(&d, 200_000_000, celsius(35), 0), 0);
}

/// In a hot room a man loses more with the switch on than his breath and skin
/// take, sheds the same heat, and the books are exact.
#[test]
fn sweat_is_booked() {
    let mut w = common::world(40, 24, 24, 7, celsius(33));
    let soil = Cell::solid_of(SOIL, 1000, 100, celsius(33), &w.subs);
    for z in 0..4 { for y in 0..24 { for x in 0..40 { common::set(&mut w, x, y, z, soil) } } }
    bond_all(&mut w, natural_bonds);
    let mut sim = Sim::new(w, Sky::NIGHT);
    let mut bodies = one(Build::MAN);
    bodies.dries = true;
    for t in 0..1_200 {
        sim.step();
        bodies.step(&mut sim);
        if t % 60 == 0 {
            assert_eq!((sim.energy_gap(), sim.mass_gap(), bodies.list[0].gap()), (0, 0, (0, 0)), "tick {t}");
            assert!(sim.first_impossible().is_none() && bodies.list[0].first_impossible().is_none());
        }
    }
    let rate = bodies.list[0].thirst as f64 * 60.0 / 1e6;
    eprintln!("{rate:.0} g/h at 33 C");
    assert!((60.0..400.0).contains(&rate), "{rate} g/h");
}

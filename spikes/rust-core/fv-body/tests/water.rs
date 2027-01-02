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
    fv_rot::subs::add_local(&mut w.subs);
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
            assert!(!bodies.list[0].dries, "off unless asked for");
            bodies.list[0].dries = on;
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
                assert!(back.list[0].dries && back.digest() == bodies.digest());
            }
        }
    }
}

/// Known gap (fv-soak/known-gaps/wo34-animals.tsv): bodies don't lose water
/// yet, as `Body::dries` is off for one with no mind that eats.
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
    bodies.list[0].dries = true;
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

/// Kidneys take what is measured, less from one short of water, and none from a
/// bird.
#[test]
fn urine_is_as_measured() {
    let day = |build: Build, short: i64| {
        let mut b = Body::new(1, build, build.mass, [0; 3], build.store_uj());
        b.thirst = build.mass / 1000 * short;
        fv_body::urine::made(&b) as f64 * 86_400.0 * 20.0 / HEAT_EVERY as f64 / 1e9
    };
    let adolph = |build: Build| 0.0064 * (build.mass as f64 / 1e6).powf(0.82) * 24.0 / 1000.0;
    for (what, b) in [("a man", Build::MAN), ("a roe", Build::DEER), ("a fox", Build::FOX), ("a hare", Build::HARE)] {
        eprintln!("{what}: {:.2} L a day, {:.2} at its thirstiest", day(b, 0), day(b, 50));
        assert!((day(b, 0) / adolph(b) - 1.0).abs() < 0.05, "{what}: {} L", day(b, 0));
        let n = fv_body::urine::nitrogen(&Body::new(1, b, b.mass, [0; 3], b.store_uj())) as f64 * 86_400.0 / 1e9;
        eprintln!("  {n:.2} g of nitrogen a day, {:.1} g a litre", n / day(b, 0));
        assert!((n / (7.4e-5 * (b.mass as f64 / 1e6).powf(0.735) * 24.0) - 1.0).abs() < 0.06, "{what}: {n} g");
        assert!(day(b, 10) < day(b, 0) && day(b, 20) == day(b, 50) && day(b, 50) > 0.3 * day(b, 0));
    }
    assert_eq!(day(Build::GREAT_TIT, 0), 0.0);
}

/// A full bladder empties on the ground at once from one awake and standing,
/// not from a sleeper; the soil has it, and every book is exact. One who dies
/// with a full bladder leaves that too.
#[test]
fn a_full_bladder_wets_the_ground() {
    for asleep in [false, true] {
        let mut sim = scene();
        let mut bodies = one(Build::MAN);
        bodies.list[0].dries = true;
        // Nearly full: what its tissue had.
        let b = &mut bodies.list[0];
        let m = b.build.mass / 1_000_000 * fv_body::urine::BLADDER - 200_000;
        (b.thirst, b.frame, b.bladder, b.asleep) = (m, b.frame - m, m, asleep);
        b.start_energy = b.energy();
        b.start_mass = b.mass();
        let wet = |sim: &Sim| sim.world.cells.iter().map(|c| c.water.0).sum::<i64>();
        let w0 = wet(&sim);
        let mut most = 0;
        for t in 0..1_200 {
            sim.step();
            bodies.step(&mut sim);
            most = most.max(bodies.list[0].bladder);
            if t % 20 == 0 {
                assert_eq!((sim.energy_gap(), sim.mass_gap(), bodies.list[0].gap()), (0, 0, (0, 0)), "tick {t}");
                assert!(sim.first_impossible().is_none() && bodies.list[0].first_impossible().is_none(), "{:?} {:?}", sim.first_impossible(), bodies.list[0].first_impossible());
            }
        }
        eprintln!("asleep {asleep}: held at most {:.0} g, {:.0} at the end, the ground {:.0} g wetter", most as f64 / 1e6, bodies.list[0].bladder as f64 / 1e6, (wet(&sim) - w0) as f64 / 1e6);
        assert_eq!(bodies.list[0].bladder > m, asleep);
        let out = bodies.wetted.iter().map(|w| w.water).sum::<i64>();
        assert!(if asleep { out == 0 } else { (most..most + 1_000_000).contains(&out) }, "{out}");
        assert_eq!(wet(&sim) - w0 > m * 9 / 10, !asleep);
        let held = bodies.list[0].mass();
        let d = bodies.die(1, &mut sim).unwrap();
        assert_eq!((d.mass, d.die_unplaced_mass), (held, 0), "all of it is laid");
        assert_eq!((sim.energy_gap(), sim.mass_gap()), (0, 0), "after death");
    }
}

/// A mind can choose to: at once, where it stands, with all its nitrogen, and
/// the books exact; not on the move or with nothing to let go. A sleeper lets go
/// at twice full.
#[test]
fn it_can_choose_when() {
    let fill = |b: &mut Body, m: i64| {
        (b.thirst, b.frame, b.bladder, b.urea) = (b.thirst + m, b.frame - m, m, 1_500_000);
        let g = b.gap();
        (b.start_energy, b.start_mass) = (b.start_energy + g.0, b.start_mass + g.1);
    };
    let mut sim = scene();
    let mut bodies = one(Build::MAN);
    assert_eq!(bodies.act(1, Act::Relieve, &mut sim), Some(Outcome::Refused), "nothing in it");
    let m = 150_000_000;
    fill(&mut bodies.list[0], m);
    assert!((300..700).contains(&bodies.list[0].urge()), "{}", bodies.list[0].urge());
    assert_eq!(bodies.act(1, Act::WalkTo { goal: [30 * DM, 12 * DM], speed: 50_000 }, &mut sim), None);
    for _ in 0..10 { sim.step(); bodies.step(&mut sim); }
    assert_eq!(bodies.act(1, Act::Relieve, &mut sim), Some(Outcome::Refused), "walking");
    bodies.act(1, Act::Stand, &mut sim);
    // (He brakes first: `Body::next`.)
    for _ in 0..20 { if bodies.list[0].mode == Mode::Stand { break } sim.step(); bodies.step(&mut sim); }
    assert_eq!(bodies.act(1, Act::Relieve, &mut sim), Some(Outcome::Relieved { mass: m }));
    let b = &bodies.list[0];
    assert_eq!((b.mode.clone(), b.bladder, b.urea, b.urge(), b.gap()), (Mode::Stand, 0, 0, 0, (0, 0)));
    assert_eq!(bodies.wetted.iter().map(|w| w.water).sum::<i64>(), m);
    assert!(bodies.pours == 1 && bodies.soaked_q > 0, "{} {}", bodies.pours, bodies.soaked_q);
    assert_eq!(bodies.wetted.iter().map(|w| w.urea).sum::<i64>(), 1_500_000);
    assert_eq!((sim.energy_gap(), sim.mass_gap()), (0, 0));

    bodies.list[0].dries = true;
    bodies.wetted.clear();
    let b = &mut bodies.list[0];
    b.asleep = true;
    fill(b, b.build.mass / 1_000_000 * urine::BLADDER * 2 + 1_000);
    for _ in 0..21 { sim.step(); bodies.step(&mut sim); }
    assert!(!bodies.wetted.is_empty() && bodies.list[0].urge() < 10, "{}", bodies.list[0].urge());
    assert_eq!((sim.energy_gap(), sim.mass_gap(), bodies.list[0].gap()), (0, 0, (0, 0)));
}

/// On bare stone it runs off over the stone. It is held for now.
#[test]
#[should_panic(expected = "held for want of soil")]
fn on_stone_urine_runs_off() {
    let mut w = common::world(40, 24, 24, 7, celsius(20));
    let stone = Cell::solid_of(STONE, 1000, 2, celsius(20), &w.subs);
    for z in 0..4 { for y in 0..24 { for x in 0..40 { common::set(&mut w, x, y, z, stone) } } }
    bond_all(&mut w, natural_bonds);
    let mut sim = Sim::new(w, Sky::NIGHT);
    let mut bodies = one(Build::MAN);
    let b = &mut bodies.list[0];
    let m = 150_000_000;
    (b.thirst, b.frame, b.bladder) = (m, b.frame - m, m);
    bodies.act(1, Act::Relieve, &mut sim);
    assert_eq!(bodies.list[0].bladder, 0, "held for want of soil");
}

/// Its urea is made of what it eats, and is matter: what it doesn't breathe out.
/// One a day without food makes it of its own flesh. The books are exact, and
/// fv-rot's figure is what the soil got.
#[test]
fn urea_comes_from_food_or_flesh() {
    let day = 86_400 * 20 / HEAT_EVERY as i64;
    for fed in [true, false] {
        let mut sim = scene();
        let mut bodies = one(Build::MAN);
        bodies.list[0].dries = true;
        // Half a day's clearing behind, or a whole one.
        let n = urine::nitrogen(&bodies.list[0]) * 2_144 / 1000;
        bodies.list[0].urea_owed = if fed { n * day / 2 } else { n * day };
        let lean = bodies.list[0].lean;
        if fed {
            let b = &mut bodies.list[0];
            let (dry, water) = (200_000_000i64, 100_000_000i64);
            let q = q_of_uj(dry * 17);
            let warm = q_of_uj(die::warmth_uj([dry, 0, 0], water, die::FLESH_HEAT));
            (b.stomach_mass, b.gut_water, b.stomach, b.gut_heat) = (dry + water, water, q, warm);
            b.taken += q + warm;
            b.taken_mass += dry + water;
        }
        for t in 0..2_400 {
            sim.world.tick += 1;
            bodies.step(&mut sim);
            if t % 60 == 0 { assert_eq!((bodies.list[0].gap(), bodies.list[0].first_impossible()), ((0, 0), None), "fed {fed}, {t}"); }
        }
        let b = &bodies.list[0];
        eprintln!("fed {fed}: {} mg of urea, {} mg of lean tissue gone, {} mg owed", b.urea / 1000, (lean - b.lean) / 1000, b.urea_owed / 1_000_000);
        if fed { assert!(b.urea > 100_000 && b.lean == lean) } else { assert!(b.urea >= n * 119 / 1000 && lean - b.lean > 3 * b.urea) }
        let (urea, solid) = (b.urea, |sim: &Sim| sim.world.cells.iter().map(|c| c.solid_mass().0).sum::<i64>());
        let was = solid(&sim);
        assert!(matches!(bodies.act(1, Act::Relieve, &mut sim), Some(Outcome::Relieved { .. })));
        assert_eq!((solid(&sim) - was, bodies.list[0].urea, bodies.list[0].gap()), (urea, 0, (0, 0)));
        assert_eq!((sim.energy_gap(), sim.mass_gap()), (0, 0));
    }
}

/// One with nothing left to burn goes on drying, clearing and emptying with no
/// store of its below nothing, and its books exact.
#[test]
fn the_starving_dry_out_possibly() {
    for build in [Build::MAN, Build::DEER, Build::HARE, Build::GREAT_TIT] {
        let mut sim = scene();
        let mut bodies = Bodies::default();
        bodies.add(Body::new(1, build, build.mass, [20 * DM + CELL / 2, 12 * DM + CELL / 2, 4 * DM], 0));
        bodies.list[0].dries = true;
        let b = &mut bodies.list[0];
        // A day behind already, so it lives off its flesh too.
        b.urea_owed = urine::nitrogen(b) * 2_144 / 1000 * urine::OWES;
        for t in 0..2_400 {
            sim.world.tick += 1;
            bodies.step(&mut sim);
            let b = &bodies.list[0];
            assert_eq!((b.gap(), b.first_impossible()), ((0, 0), None), "{:?}, tick {t}: heat {}, gut {}", build.plan, b.heat, b.gut_heat);
            if t % 200 == 199 { bodies.act(1, Act::Relieve, &mut sim); }
        }
        let b = &bodies.list[0];
        // And it does dry.
        let skin = water::lost(b, 0, i64::MAX / 2_000_000).1 * 115;
        let cleared = urine::made(b) * 121;
        assert!(skin > 0 && b.thirst > skin + cleared * 9 / 10, "{} µg, {skin} through its skin and {cleared} as urine", b.thirst);
        assert!(b.gut_heat >= 0 && b.starving > 0, "{}", b.gut_heat);
        assert_eq!((sim.energy_gap(), sim.mass_gap()), (0, 0));
    }
}

/// Two minutes in a closed stone hut hardly bigger than he is, with nothing to burn:
/// all the heat his drying takes is the air's. The world steps, and its air is
/// as still as it gets there. No cell of it freezes or comes to hold what it
/// can't, and the books are exact.
#[test]
fn a_starving_man_dries_in_a_closed_hut() { in_a_closed_hut(2) }

/// The same for an hour, every night.
#[test]
#[ignore = "an hour of ticks: slow-tests.yml"]
fn a_starving_man_dries_for_an_hour_in_a_closed_hut() { in_a_closed_hut(60) }

fn in_a_closed_hut(minutes: u64) {
    let mut w = common::world(12, 12, 26, 7, celsius(10));
    let stone = Cell::solid_of(STONE, 1000, 2, celsius(10), &w.subs);
    for z in 0..26 { for y in 0..12 { for x in 0..12 {
        if z < 3 || z > 22 || [x, y].iter().any(|&v| v == 0 || v == 11) { common::set(&mut w, x, y, z, stone) }
    } } }
    bond_all(&mut w, natural_bonds);
    let mut sim = Sim::new(w, Sky::NIGHT);
    let mut bodies = Bodies::default();
    bodies.add(Body::new(1, Build::MAN, Build::MAN.mass, [6 * DM + CELL / 2, 6 * DM + CELL / 2, 3 * DM], 0));
    bodies.list[0].dries = true;
    let mut least = i64::MAX;
    for t in 0..minutes * 1_200 {
        sim.step();
        bodies.step(&mut sim);
        if t % 200 == 0 {
            let b = &bodies.list[0];
            assert!(sim.first_impossible().is_none(), "{t}: {:?}", sim.first_impossible());
            assert_eq!((sim.energy_gap(), sim.mass_gap(), b.gap(), b.first_impossible()), (0, 0, (0, 0), None), "{t}");
            least = least.min(sim.world.cells.iter().filter(|c| c.gas[Gas::Nitrogen as usize].0 > 0 && c.solid_mass().0 == 0).map(|c| c.gas_temperature().0).min().unwrap());
            if t % 6_000 == 0 { eprintln!("{} min: coldest yet {:.2} C", t / 1_200, least as f64 / 1000.0 - 273.15) }
        }
    }
    let b = &bodies.list[0];
    eprintln!("the coldest air was {:.2} C, from 10; he is {:.1} g drier", least as f64 / 1000.0 - 273.15, b.thirst as f64 / 1e6);
    assert!(least > celsius(0).0, "{least} mK");
    assert!(b.thirst > minutes as i64 * 200_000);
}

/// Bug 114 (soak host p8 seed 6305167): a puddle beside a person's feet, dried by a hot block
/// to a film of 1.5 mg at 100 °C. The cell is open air to the body (no solid in it), and its
/// share of the shed heat, about 6 J a second, went into the film's water, its surface store:
/// liquid water at over 1 000 °C. It warms the cell's air, which passes it to the water at
/// the engine's rate.
#[test]
fn a_film_of_water_beside_the_feet_is_not_heated_straight() {
    let mut w = common::world(8, 8, 8, 7, celsius(15));
    let stone = Cell::solid_of(STONE, 1000, 2, celsius(15), &w.subs);
    for z in 0..2 { for y in 0..8 { for x in 0..8 { common::set(&mut w, x, y, z, stone) } } }
    let mut sim = Sim::new(w, Sky::NIGHT);
    let mut bodies = Bodies::default();
    bodies.add(Body::new(1, Build::PERSON, 70 * KG, [4 * DM + CELL / 2, 4 * DM + CELL / 2, 2 * DM], Build::PERSON.store_uj()));
    let f = bodies.list[0].feet_cell().map(|v| v as usize);
    let at = [f[0] + 1, f[1], f[2] + 1];
    let subs = sim.world.subs.clone();
    let mut film = *sim.world.get(at[0], at[1], at[2]);
    assert!(film.substance == NONE);
    film.water = fv_core::units::Mass(1_500);
    film.set_temperature(celsius(100), &subs);
    sim.world.set(at[0], at[1], at[2], film);
    let given0 = bodies.list[0].given;
    for _ in 0..2 * HEAT_EVERY {
        sim.world.tick += 1;
        bodies.step(&mut sim);
    }
    assert!(bodies.list[0].given > given0, "the person shed no heat");
    let c = *sim.world.get(at[0], at[1], at[2]);
    let t = c.solid_temperature(&subs).0 as f64 / 1_000.0 - 273.15;
    assert_eq!(c.solid_energy, film.solid_energy, "the film's water took the body's heat straight: {t:.1} °C");
    assert!(c.energy > film.energy, "the air over the film was not warmed");
}

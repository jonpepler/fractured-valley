//! What is food, and to whom (`food`): every bite's books exact, what isn't food refused,
//! and what days of bread, and of grass, do to a body.

mod common;
use common::DM;
use fv_body::body::*;
use fv_body::food::{worth, Day, LEAF_BY_MONTH, MID_JUNE};
use fv_body::units::*;
use fv_body::*;
use fv_core::cell::{Cell, CHAR, VOLATILE};
use fv_core::rad::Sky;
use fv_core::scene::{bond_all, natural_bonds};
use fv_core::sim::Sim;
use fv_core::units::celsius;

const WOMAN: i64 = 51_000_000_000;

/// Soil, with fv-rot's foods in the table.
fn ground() -> Sim {
    let mut w = common::world(8, 8, 22, 7, celsius(20));
    fv_rot::subs::add_to_world(&mut w);
    let soil = Cell::solid_of(fv_core::substance::SOIL, 1000, 100, celsius(20), &w.subs.clone());
    for z in 0..4 { for y in 0..8 { for x in 0..8 { common::set(&mut w, x, y, z, soil) } } }
    bond_all(&mut w, natural_bonds);
    Sim::new(w, Sky::NIGHT)
}

fn id(sim: &Sim, name: &str) -> u8 { sim.world.subs.iter().position(|s| s.name == name).unwrap_or_else(|| panic!("no {name}")) as u8 }

/// `dry` µg of `name`, with its usual water, at 20 °C, as a hand would hold it.
fn piece(sim: &Sim, name: &str, dry: i64) -> Held {
    let s = &sim.world.subs[id(sim, name) as usize];
    let solid = s.composition.map(|k| dry * k as i64 / 1000);
    let water = dry * s.typical_moisture as i64 / 1000;
    let chem = solid[VOLATILE] * s.volatile_chemical.0 + solid[CHAR] * fv_core::substance::CHAR_CHEMICAL.0;
    Held { substance: id(sim, name), solid, water, energy: q_of_uj(chem) + q_of_uj(1_000_000) }
}

fn body(build: Build, mass: i64) -> Bodies {
    let mut b = Bodies::default();
    b.add(Body::new(1, build, mass, [4 * DM + CELL / 2, 4 * DM + CELL / 2, 4 * DM], build.store_uj()));
    b
}

/// Puts a piece in its hand, and in its books.
fn hand(b: &mut Body, h: Held) { b.taken += h.energy; b.taken_mass += h.mass(); b.hands[0] = Some(h) }

fn check(sim: &Sim, bodies: &Bodies, what: &str) {
    assert_eq!((sim.energy_gap(), sim.mass_gap()), (0, 0), "world books: {what}");
    for b in &bodies.list { assert_eq!((b.gap(), b.first_impossible()), ((0, 0), None), "body {} books: {what}", b.id); save::sound(b).unwrap() }
}

/// Each food, a handful eaten to the end: both books at every tick, its share of the
/// energy to the stomach; saved in the middle of a bite, the same end.
#[test]
fn every_food_is_worth_its_share_with_exact_books() {
    for (name, share) in [("food", 950), ("flesh", 950), ("fat", 950), ("grass", 150), ("leaves", 150)] {
        let (mut sim, mut b) = (ground(), body(Build::PERSON, WOMAN));
        sim.step();
        b.step(&mut sim);
        let h = piece(&sim, name, 12_000_000);
        let s = &sim.world.subs[h.substance as usize];
        let all = h.solid[VOLATILE] * s.volatile_chemical.0 + h.solid[CHAR] * fv_core::substance::CHAR_CHEMICAL.0;
        hand(&mut b.list[0], h);
        check(&sim, &b, name);
        assert_eq!(b.act(1, Act::Eat { hand: 0 }, &mut sim), None, "{name}");
        let mut ate = None;
        let mut copy: Option<(Sim, Bodies)> = None;
        for t in 0..3_000 {
            sim.step();
            let out = b.step(&mut sim);
            if let Some((s, c)) = &mut copy { s.step(); c.step(s); }
            check(&sim, &b, name);
            if t == 40 {
                assert!(b.list[0].waste[0] > 0 && matches!(&b.list[0].mode, Mode::Eat(e) if e.mouth_mass > 0), "{name}: chewing");
                let loaded = save::decode(&save::encode(&b)).unwrap();
                assert!(loaded.list == b.list, "{name}");
                let mut s = fv_core::checkpoint::import(&fv_core::checkpoint::export(&sim));
                fv_rot::subs::add_to_world(&mut s.world);
                copy = Some((s, loaded));
            }
            if let Some((_, o)) = out.into_iter().find(|o| matches!(o.1, Outcome::Ate { .. })) { ate = Some(o); break }
        }
        let Some(Outcome::Ate { mass, energy }) = ate else { panic!("{name}: {ate:?}") };
        assert_eq!(mass, h.mass(), "{name}");
        assert!((0..=200_000).contains(&(all * share / 1000 - energy)), "{name}: {energy} µJ of {all}");
        let (s, c) = copy.unwrap();
        assert_eq!((s.hash(), c.digest()), (sim.hash(), b.digest()), "{name}: loaded in the middle of a bite");
    }
}

/// Dies with a bite of fat in its mouth and grass in its gut: nothing lost.
#[test]
fn dying_in_the_middle_of_a_bite_loses_nothing() {
    let (mut sim, mut b) = (ground(), body(Build::PERSON, WOMAN));
    sim.step();
    b.step(&mut sim);
    for (name, ticks) in [("grass", 800), ("fat", 60)] {
        let h = piece(&sim, name, 7_000_000);
        hand(&mut b.list[0], h);
        assert_eq!(b.act(1, Act::Eat { hand: 0 }, &mut sim), None);
        for _ in 0..ticks { sim.step(); b.step(&mut sim); }
        check(&sim, &b, name);
    }
    assert!(matches!(&b.list[0].mode, Mode::Eat(e) if e.mouth_mass > 0) && b.list[0].waste[0] > 0);
    b.die(1, &mut sim).unwrap();
    check(&sim, &b, "dead");
}

/// What has no place in the table is refused, and the body keeps hold of it.
#[test]
fn what_is_not_food_is_refused() {
    let (mut sim, mut b) = (ground(), body(Build::PERSON, WOMAN));
    sim.step();
    b.step(&mut sim);
    for name in ["wood", "kindling", "soil", "moss", "stone", "remains", "bone", "old fat"] {
        let Some(at) = sim.world.subs.iter().position(|s| s.name == name) else { panic!("no {name}") };
        assert_eq!(worth(&Build::PERSON, &sim.world.subs[at], MID_JUNE), None, "{name}");
        assert_eq!(worth(&Build::DEER, &sim.world.subs[at], MID_JUNE), None, "{name}");
        b.list[0].hands[0] = Some(piece(&sim, name, 5_000_000));
        assert_eq!(b.act(1, Act::Eat { hand: 0 }, &mut sim), Some(Outcome::Refused), "{name}");
        assert!(b.list[0].hands[0].is_some() && b.list[0].stomach_mass == 0);
    }
    // Meat is food to a person and not to a roe; a roe gets less of grass in winter.
    let sub = |n: &str| &sim.world.subs[id(&sim, n) as usize];
    assert_eq!((worth(&Build::PERSON, sub("flesh"), 0), worth(&Build::DEER, sub("flesh"), 0)), (Some(950), None));
    let grass = |day: i64| worth(&Build::DEER, sub("grass"), day.rem_euclid(365) as u16).unwrap();
    // (The day nearest each month's middle is up to half a day off it.)
    for m in 0..12 { assert!((grass((365 + 730 * m + 12) / 24) - LEAF_BY_MONTH[m as usize]).abs() <= 2, "month {m}") }
    assert_eq!((Day::default().0, grass(MID_JUNE as i64)), (MID_JUNE, LEAF_BY_MONTH[5]));
    // No month begins with a jump, the new year's neither: at most the 100 ‰ from one middle to the next, over 30 days.
    for day in 0..365 { assert!((grass(day) - grass(day - 1)).abs() <= 4, "day {day}") }
}

/// Lives `days` eating all it can of `name`: a person from the hand, its next piece there
/// when the last is gone, unless what it has in it is half a day's food already; a roe
/// from the ground. The air is made fresh each minute, and the grass. Its store at the start
/// and after each day, MJ, and how many times dung or urine went.
fn days(build: Build, mass: i64, name: &str, days: u64) -> (i64, Vec<i64>, u64) {
    let mut fresh = ground();
    if build.quad().is_some() {
        let grass = Cell::solid_of(id(&fresh, "grass"), 1000, 1_000, celsius(20), &fresh.world.subs.clone());
        for y in 0..8 { for x in 0..8 { common::set(&mut fresh.world, x, y, 4, grass) } }
    }
    let mut sim = Sim::new(fresh.world.clone(), Sky::NIGHT);
    let mut b = Bodies::default();
    b.add(Body::new(1, build, mass, [2 * DM + CELL / 2, 4 * DM + CELL / 2, 4 * DM], build.store_uj()));
    b.list[0].dries = true;
    let mj = |b: &Bodies| (b.list[0].store / Q_PER_UJ / 1_000_000_000_000) as i64;
    let (start, mut each) = (mj(&b), vec![]);
    for t in 0..days * DAY {
        // (The ground isn't stepped, only the body: its air would run out.)
        if t % 1_200 == 0 {
            check(&sim, &b, name);
            let tick = sim.world.tick;
            sim = Sim::new(fresh.world.clone(), Sky::NIGHT);
            sim.world.tick = tick;
            let me = &mut b.list[0];
            // (Drinks what it is short of, from a cup nobody sees.)
            let m = me.thirst - me.gut_water;
            if m > 0 {
                let warm = q_of_uj(die::warmth_uj([0; 3], m, die::FLESH_HEAT));
                (me.stomach_mass, me.gut_water, me.gut_heat) = (me.stomach_mass + m, me.gut_water + m, me.gut_heat + warm);
                (me.taken_mass, me.taken) = (me.taken_mass + m, me.taken + warm);
            }
            if me.mode == Mode::Stand && me.stomach < q_of_uj(5_000_000_000_000) {
                if build.quad().is_some() {
                    b.act(1, Act::Graze { cell: common::cell_of_dm([6, 4, 4]), dry: 3_000_000 }, &mut sim);
                } else {
                    if me.hands[0].is_none() { hand(me, piece(&sim, name, 50_000_000)) }
                    b.act(1, Act::Eat { hand: 0 }, &mut sim);
                }
            }
        }
        sim.world.tick += 1;
        b.step(&mut sim);
        if (t + 1) % DAY == 0 { each.push(mj(&b)) }
    }
    (start, each, b.pours)
}
const DAY: u64 = 24 * 3600 * 20;

/// On all the bread she wants a woman holds her weight for ten days, and her gut never stops
/// her. On all the grass she can get down she loses it, where a roe, on grass alone, doesn't.
#[test]
fn a_woman_lives_on_bread_and_a_roe_on_grass() {
    let (bread, grass, roe) = std::thread::scope(|s| {
        let g = s.spawn(|| days(Build::PERSON, WOMAN, "grass", 3));
        let r = s.spawn(|| days(Build::DEER, Build::DEER.mass, "grass", 3));
        (days(Build::PERSON, WOMAN, "food", 10), g.join().unwrap(), r.join().unwrap())
    });
    eprintln!("a woman on bread {bread:?}\na woman on grass {grass:?}\na roe on grass {roe:?}");
    assert!(bread.1.iter().all(|&s| s >= bread.0) && bread.1[9] >= bread.1[8] && bread.2 >= 9, "{bread:?}");
    assert!(grass.1[2] < grass.0 && grass.1[2] < grass.1[1] && grass.1[1] < grass.1[0], "{grass:?}");
    assert!(roe.1[2] >= roe.0, "{roe:?}");
}

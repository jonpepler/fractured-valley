//! Lost blood is matter (`Bodies::bleed`): it leaves the body, soaks into the
//! soil under it, and every book stays exact.

mod common;
use common::DM;
use fv_body::bleed::{Bled, DROP, REACH, SOAK_TO};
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
const STORE: i64 = 400_000_000_000;
/// Cells to 10 cm.
const K: i64 = DM / CELL;

/// 4 m × 2.4 m of ground 0.4 m deep: what `of` says at each place, soil else.
fn scene(of: impl Fn(usize, usize) -> u8) -> Sim {
    let mut w = common::world(40, 24, 24, 7, celsius(15));
    for z in 0..4 { for y in 0..24 { for x in 0..40 {
        let s = of(x, y);
        let c = Cell::solid_of(s, 1000, if s == SOIL { 100 } else { 2 }, celsius(15), &w.subs);
        common::set(&mut w, x, y, z, c)
    } } }
    bond_all(&mut w, natural_bonds);
    Sim::new(w, Sky::NIGHT)
}

fn one(build: Build, mass: i64, x: i64) -> Bodies {
    let mut b = Bodies::default();
    b.add(Body::new(1, build, mass, [x * DM + CELL / 2, 12 * DM + CELL / 2, 4 * DM], STORE.min(build.store_uj())));
    b
}

fn check(sim: &Sim, bodies: &Bodies, what: &str) {
    assert_eq!((sim.energy_gap(), sim.mass_gap()), (0, 0), "world books: {what}");
    assert!(sim.first_impossible().is_none(), "impossible: {what}: {:?}", sim.first_impossible());
    for b in &bodies.list { assert_eq!((b.gap(), b.first_impossible()), ((0, 0), None), "body {} books: {what}", b.id) }
}

fn cell(sim: &Sim, c: [i64; 3]) -> Cell { *sim.world.get(c[0] as usize, c[1] as usize, c[2] as usize) }

/// All the solid matter in the world, µg.
fn solids(sim: &Sim) -> i128 { sim.world.cells.iter().map(|c| c.solid_mass().0 as i128).sum() }

/// What a man loses who bleeds to death, 2.4 kg in 2 minutes, a drop at a
/// time or all at once: it is in the soil near him, warm, and he's so much lighter.
#[test]
fn a_mans_blood_soaks_into_the_soil_under_him() {
    for pours in [1, 24] {
        let mut sim = scene(|_, _| SOIL);
        let mut bodies = one(Build::MAN, Build::MAN.mass, 20);
        let (m0, before) = (bodies.list[0].mass(), solids(&sim));
        let mut all = Bled::default();
        for _ in 0..pours {
            let b = bodies.bleed(1, 24 * KG / 10 / pours, &mut sim).unwrap();
            check(&sim, &bodies, "poured");
            all.mass += b.mass;
            for c in b.cells {
                match all.cells.iter_mut().find(|a| a.at == c.at) { Some(a) => { a.mass += c.mass; a.volatile += c.volatile } None => all.cells.push(c) }
            }
            for _ in 0..5 { sim.step(); bodies.step(&mut sim); }
            check(&sim, &bodies, "soaking");
        }
        assert!((24 * KG / 10 - all.mass) < 24 * DROP, "{} of 2.4 kg", all.mass);
        assert_eq!(all.cells.iter().map(|c| c.mass).sum::<i64>(), all.mass);
        // Rot can read where, a cell once, however many times he bled.
        assert_eq!(bodies.bloodied, all.cells);
        // (Beside what he breathed out.)
        assert!((m0 - bodies.list[0].mass() - all.mass).abs() < KG / 100, "he's lighter by it");
        // Its solids are in the ground, a fifth of it, and he is short of water.
        assert_eq!(solids(&sim) - before, (all.mass * 203 / 1000) as i128);
        assert!((all.mass * 32 / 100..all.mass * 34 / 100).contains(&bodies.list[0].thirst), "{}", bodies.list[0].thirst);
        eprintln!("{pours} pours: {} g in {} cells", all.mass / 1_000_000, all.cells.len());
        for c in &all.cells {
            let far = (0..2).map(|k| ((c.at[k] * CELL + CELL / 2 - bodies.list[0].pos[k]) as f64).powi(2)).sum::<f64>().sqrt();
            assert!(far < 4.0 * DM as f64, "{:?} is {far} µm off", c.at);
            let k = cell(&sim, c.at);
            let warm = k.solid_temperature(&sim.world.subs);
            assert!(warm > celsius(15) && warm < celsius(37), "{warm:?}");
            assert!(k.substance == SOIL && k.water.0 <= k.water_capacity(&sim.world.subs).0 * SOAK_TO / 1000 + 1_000);
        }
    }
}

/// On a stone floor it runs to the soil beside; with none in reach it stays
/// the body's, and nothing changes.
#[test]
fn on_stone_it_runs_to_the_nearest_soil() {
    let mut sim = scene(|x, _| if x < 24 { STONE } else { SOIL });
    let mut bodies = one(Build::WOMAN, Build::WOMAN.mass, 20);
    let b = bodies.bleed(1, KG / 2, &mut sim).unwrap();
    check(&sim, &bodies, "beside");
    assert!(b.mass > KG / 2 - 2 * DROP && b.cells.iter().all(|c| c.at[0] * CELL >= 24 * DM), "{b:?}");

    let mut sim = scene(|_, _| STONE);
    let mut bodies = one(Build::WOMAN, Build::WOMAN.mass, 20);
    let was = (bodies.list[0].clone(), solids(&sim));
    assert!(REACH < 20 * DM);
    assert_eq!(bodies.bleed(1, KG / 2, &mut sim), Some(Bled::default()));
    assert_eq!((format!("{:?}", bodies.list[0]), solids(&sim)), (format!("{:?}", was.0), was.1));
}

/// Nobody bleeds more than half away, a tit's gram or so goes the same way,
/// less than a drop is none, and a stranger is none.
#[test]
fn small_bodies_and_silly_amounts() {
    let mut sim = scene(|_, _| SOIL);
    let mut bodies = one(Build::GREAT_TIT, Build::GREAT_TIT.mass, 20);
    let lean = bodies.list[0].lean;
    assert_eq!(bodies.bleed(2, KG, &mut sim), None);
    assert_eq!(bodies.bleed(1, DROP - 1, &mut sim), Some(Bled::default()));
    let b = bodies.bleed(1, 1_300_000, &mut sim).unwrap();
    assert_eq!((b.mass, b.cells.len()), (1_200_000, 1));
    check(&sim, &bodies, "a tit");
    bodies.bleed(1, i64::MAX, &mut sim).unwrap();
    assert!((lean / 2..lean * 7 / 10).contains(&bodies.list[0].lean), "{} of {lean}", bodies.list[0].lean);
    check(&sim, &bodies, "half");
    for _ in 0..20 { sim.step(); bodies.step(&mut sim); }
    check(&sim, &bodies, "after");
}

/// One hit in mid-air or up a wall: the blood falls to the ground, and its
/// fall is heat there.
#[test]
fn from_a_height_it_falls_to_the_ground() {
    let mut sim = scene(|_, _| SOIL);
    let mut bodies = Bodies::default();
    bodies.add(Body::new(1, Build::MAN, Build::MAN.mass, [20 * DM, 12 * DM, 14 * DM], STORE));
    let work = bodies.list[0].gravity_work;
    let b = bodies.bleed(1, KG, &mut sim).unwrap();
    check(&sim, &bodies, "falling");
    let j = joules(bodies.list[0].gravity_work - work);
    // 1 kg down 1 m, or a little more to what soaked into the second cell.
    assert!(b.mass > KG - 2 * DROP && (9.7..11.5).contains(&j), "{j} J");
}

/// Whoever bleeds and then dies lies as so much drier flesh, and a save made
/// between keeps it.
#[test]
fn one_who_bled_dies_drier() {
    for (build, blood) in [(Build::MAN, 2 * KG), (Build::DEER, KG / 2), (Build::GREAT_TIT, 1_400_000)] {
        let mut sim = scene(|_, _| SOIL);
        fv_rot::subs::add_local(&mut sim.world.subs);
        let mut bodies = one(build, build.mass, 20);
        bodies.bleed(1, blood, &mut sim).unwrap();
        let back = fv_body::save::decode(&fv_body::save::encode(&bodies)).unwrap();
        assert_eq!(format!("{:?}", back.list), format!("{:?}", bodies.list));
        let thirst = bodies.list[0].thirst;
        assert!(thirst > 0);
        let d = bodies.die(1, &mut sim).unwrap();
        check(&sim, &bodies, "dead");
        assert_eq!((d.die_fat_q, d.die_unplaced_mass), (0, 0));
        let sum: i64 = d.flesh.iter().map(|&c| { let c = cell(&sim, c); c.solid_mass().0 + c.water.0 }).sum();
        assert_eq!(sum, d.mass);
        for _ in 0..10 { sim.step(); }
        check(&sim, &bodies, "after");
    }
}

/// Asked for all of it again and again, it gives no more than its tissue has
/// the water for, and can still die.
#[test]
fn nobody_bleeds_below_nothing() {
    for build in [Build::MAN, Build::DEER, Build::HARE, Build::GREAT_TIT] {
        let mut sim = scene(|_, _| SOIL);
        fv_rot::subs::add_local(&mut sim.world.subs);
        let mut bodies = one(build, build.mass, 20);
        let mut last = 1;
        for k in 0..12 {
            last = bodies.bleed(1, i64::MAX, &mut sim).unwrap().mass;
            check(&sim, &bodies, &format!("{k}"));
            for _ in 0..21 { sim.world.tick += 1; bodies.step(&mut sim); }
        }
        assert!(last < DROP * 4, "{last} the twelfth time");
        let d = bodies.die(1, &mut sim).unwrap();
        check(&sim, &bodies, "dead");
        for c in &d.flesh { assert!(cell(&sim, *c).water.0 >= 0) }
    }
}

/// The soil it soaks into comes to the temperature that soil at 15 °C and blood
/// at 37 °C mix to, worked out by hand. What flesh's dry matter held beyond
/// what soil's does at the same temperature is on its own line, to the joule.
#[test]
fn soil_and_blood_mix_to_the_right_temperature() {
    let mut sim = scene(|_, _| SOIL);
    let mut bodies = one(Build::MAN, Build::MAN.mass, 20);
    let was = cell(&sim, [20 * DM / CELL, 12 * DM / CELL, 4 * DM / CELL - 1]);
    let grams = 40.0 / (K * K * K) as f64;
    let (commands, given) = (sim.books.commands, bodies.list[0].given);
    let b = bodies.bleed(1, (grams * 1e6) as i64, &mut sim).unwrap();
    let grams = b.mass as f64 / 1e6;
    assert_eq!(b.cells.len(), 1);
    let now = cell(&sim, b.cells[0].at);
    // J/g K: water 4.186; soil's matter 0.8, its char 1.0 (the core's table).
    let subs = &sim.world.subs;
    let (soil, char) = (subs[SOIL as usize].specific_heat.0 as f64, CHAR_SPECIFIC_HEAT.0 as f64);
    let unit = WATER_SPECIFIC_HEAT.0 as f64 / 4.186;
    let g = |m: i64| m as f64 / 1e6;
    let holds = |c: &Cell| (g(c.solid[0].0 + c.solid[2].0) * soil + g(c.solid[1].0) * char) / unit + g(c.water.0) * 4.186;
    let dry = grams * 0.203;
    let blood = grams * 0.797 * 4.186 + dry * (0.94 * soil + 0.06 * char) / unit;
    let by_hand = (holds(&was) * 288.15 + blood * 310.15) / (holds(&was) + blood);
    let t = now.solid_temperature(subs).0 as f64 / 1000.0;
    eprintln!("{grams:.1} g of blood: {t:.2} K, by hand {by_hand:.2}; {:.1} J a gram beyond", joules(bodies.soaked_q) / grams);
    assert!((t - by_hand).abs() < 0.05, "{t} K, by hand {by_hand}");
    let beyond = dry * 0.94 * (2.0 - soil / unit) * 310.15;
    assert!((joules(bodies.soaked_q) - beyond).abs() < beyond / 100.0, "{} J, by hand {beyond}", joules(bodies.soaked_q));
    // The body gave what the world took and that line, exactly.
    assert_eq!(bodies.list[0].given - given, (sim.books.commands - commands) * Q_PER_UJ + bodies.soaked_q);
    // A pour is counted, and asking for nothing isn't one.
    assert_eq!(bodies.pours, 1);
    bodies.bleed(1, 0, &mut sim);
    assert_eq!(bodies.pours, 1);
    check(&sim, &bodies, "mixed");
}

/// Soil that counts its organic matter as real soil's (1.92 J/g K, and 0.75 for
/// mineral) holds nearly all that blood brings.
#[test]
#[should_panic(expected = "soil can't hold")]
fn soil_holds_the_warmth_of_blood() {
    let mut sim = scene(|_, _| SOIL);
    let mut bodies = one(Build::MAN, Build::MAN.mass, 20);
    let b = bodies.bleed(1, KG, &mut sim).unwrap();
    let j = joules(bodies.soaked_q) / (b.mass as f64 / 1e6);
    assert!(j < 20.0, "soil can't hold {j:.0} J a gram of it");
}

/// On the valley's grass it goes into the soil right under the body, and no
/// higher than its feet; more of it runs downhill. How far it runs is a check
/// that the rule holds, not of real blood: [`REACH`] is a guess \[U\], and no
/// measurement of how far blood spreads over grass was found.
#[test]
fn blood_soaks_through_grass_and_never_runs_up() {
    let v = fv_core::scene::valley(7, (96 * K) as usize, (40 * K) as usize, 600);
    let mut sim = Sim::new(v.world, Sky::NIGHT);
    let (mut tried, mut near) = (0, 0);
    for (x, y) in [(60, 20), (20, 20), (30, 80), (80, 40), (48, 48)] {
        let (x, y) = (x * K, y * K);
        let w = &sim.world;
        let top = (0..w.nz as i64).rev().find(|&z| ground::solid(w, [x, y, z])).unwrap();
        if w.get(x as usize, y as usize, top as usize).substance != GRASS { continue }
        tried += 1;
        let mut bodies = Bodies::default();
        bodies.add(Body::new(1, Build::MAN, Build::MAN.mass, [x * CELL + CELL / 2, y * CELL + CELL / 2, (top + 1) * CELL], STORE));
        let b = bodies.bleed(1, KG, &mut sim).unwrap();
        check(&sim, &bodies, "on grass");
        assert!(b.mass > KG - 2 * DROP, "{}", b.mass);
        assert_eq!(b.cells[0].at, [x, y, top - 1], "first, right under it");
        for c in &b.cells {
            assert!(c.at[2] < top, "{:?} is up from {top}", c.at);
            let far = (((c.at[0] - x).pow(2) + (c.at[1] - y).pow(2)) as f64).sqrt() * CELL as f64;
            // (As far as the rule lets it run, downhill; most of it is nearer, below.)
            assert!(far <= REACH as f64, "{:?} is {far} µm off", c.at);
            if far <= 2.0 * DM as f64 { near += c.mass }
        }
    }
    assert!(tried >= 3, "only {tried} on grass");
    assert!(near > tried * KG / 2, "{near} µg of {tried} kg within 20 cm");
}

/// Not through a wall, and off a ledge it lands below. Over the same ground it
/// goes to every side.
#[test]
fn blood_runs_round_walls_and_down_drops() {
    // A ledge of stone 2 dm high to stand on, a wall behind it.
    let mut w = scene(|_, _| SOIL).world;
    let stone = Cell::solid_of(STONE, 1000, 2, celsius(15), &w.subs);
    for z in 4..8 { for y in 0..24 { common::set(&mut w, 22, y, z, stone) } }
    for z in 4..6 { for y in 0..24 { for x in 19..22 { common::set(&mut w, x, y, z, stone) } } }
    let mut sim = Sim::new(w, Sky::NIGHT);
    let mut bodies = Bodies::default();
    bodies.add(Body::new(1, Build::MAN, Build::MAN.mass, [20 * DM + CELL / 2, 12 * DM + CELL / 2, 6 * DM], STORE));
    let b = bodies.bleed(1, KG, &mut sim).unwrap();
    check(&sim, &bodies, "ledge");
    assert!(b.mass > KG - 2 * DROP);
    assert!(b.cells.iter().all(|c| c.at[0] * CELL < 19 * DM), "{:?}", b.cells);

    let mut sides = [0; 4];
    for id in 1..40 {
        let mut sim = scene(|_, _| SOIL);
        let mut bodies = Bodies::default();
        bodies.add(Body::new(id, Build::MAN, Build::MAN.mass, [20 * DM + CELL / 2, 12 * DM + CELL / 2, 4 * DM], STORE));
        let b = bodies.bleed(id, 4 * KG / (K * K * K), &mut sim).unwrap();
        let (at, c0) = (b.cells.last().unwrap().at, bodies.list[0].feet_cell());
        for (k, s) in [at[0] > c0[0], at[0] < c0[0], at[1] > c0[1], at[1] < c0[1]].into_iter().enumerate() { sides[k] += s as i32 }
    }
    assert!(sides.iter().all(|&n| n > 4), "{sides:?}");
}

/// Water he drinks makes up what he bled: half of it in his body in 12
/// minutes, all of it in two hours, and no more than he was short of. One who
/// hasn't bled keeps it in his stomach.
#[test]
fn a_drink_makes_up_the_water_he_lost() {
    let mut sim = scene(|_, _| SOIL);
    let mut bodies = one(Build::MAN, Build::MAN.mass, 20);
    bodies.add(Body::new(2, Build::MAN, Build::MAN.mass, [30 * DM, 12 * DM, 4 * DM], STORE));
    bodies.bleed(1, 2 * KG, &mut sim).unwrap();
    let short = bodies.list[0].thirst;
    let drink = 300_000_000;
    assert!(short > drink);
    let q = q_of_uj(fv_body::die::warmth_uj([0; 3], drink, fv_body::die::FLESH_HEAT));
    for b in bodies.list.iter_mut() {
        b.gut_water += drink;
        b.stomach_mass += drink;
        b.gut_heat += q;
        b.taken += q;
        b.taken_mass += drink;
    }
    // (The world's clock only: nothing here needs its physics.)
    let mut run = |bodies: &mut Bodies, minutes: u64| for _ in 0..minutes * 1_200 { sim.world.tick += 1; bodies.step(&mut sim); };
    run(&mut bodies, 12);
    let left = bodies.list[0].gut_water;
    assert!((drink * 48 / 100..drink * 52 / 100).contains(&left), "{left} of {drink} left after 12 minutes");
    assert_eq!(bodies.list[0].thirst, short - (drink - left));
    run(&mut bodies, 108);
    assert!(bodies.list[0].gut_water < drink / 500);
    assert_eq!(bodies.list[0].thirst, short - drink + bodies.list[0].gut_water);
    assert_eq!((bodies.list[1].gut_water, bodies.list[1].thirst), (drink, 0));
    check(&sim, &bodies, "drunk");
    // Barely short of it, he takes only what he lacks.
    let b = &mut bodies.list[0];
    let lack = b.thirst;
    b.gut_water += 2 * lack;
    b.stomach_mass += 2 * lack;
    b.taken_mass += 2 * lack;
    let q = q_of_uj(fv_body::die::warmth_uj([0; 3], 2 * lack, fv_body::die::FLESH_HEAT));
    b.gut_heat += q;
    b.taken += q;
    for _ in 0..240 * 1_200 { sim.world.tick += 1; bodies.step(&mut sim); }
    assert_eq!(bodies.list[0].thirst, 0);
    assert!(bodies.list[0].gut_water >= lack);
    check(&sim, &bodies, "no more than he lacked");
}

/// On a slope it runs down it: what doesn't soak in where it fell goes into the
/// soil below, along the way, and hardly any beside.
#[test]
fn blood_runs_downhill() {
    // Down 1 dm every 2 along x.
    let mut w = common::world(40, 24, 24, 7, celsius(15));
    let soil = Cell::solid_of(SOIL, 1000, 100, celsius(15), &w.subs);
    for y in 0..24 { for x in 0..40 { for z in 0..(20 - x / 2).max(1) { common::set(&mut w, x, y, z, soil) } } }
    let mut sim = Sim::new(w, Sky::NIGHT);
    let mut bodies = Bodies::default();
    bodies.add(Body::new(1, Build::MAN, Build::MAN.mass, [15 * DM + CELL / 2, 12 * DM + CELL / 2, 13 * DM], STORE));
    let b = bodies.bleed(1, 2 * KG, &mut sim).unwrap();
    check(&sim, &bodies, "slope");
    assert!(b.mass > 2 * KG - 2 * DROP);
    let below: i64 = b.cells.iter().filter(|c| c.at[0] * CELL >= 14 * DM && (c.at[1] * CELL - 12 * DM).abs() <= 2 * DM).map(|c| c.mass).sum();
    let far = b.cells.iter().map(|c| c.at[0] * CELL / DM - 15).max().unwrap();
    assert!(below > b.mass * 9 / 10 && far >= 2, "{below} of {} down the slope, to {far} dm: {:?}", b.mass, b.cells);
}

/// Into a puddle it mixes with the water.
#[test]
#[should_panic(expected = "went through the pool")]
fn blood_mixes_into_a_pool() {
    let mut w = scene(|_, _| SOIL).world;
    let water = Cell::puddle(CELL / 1000, celsius(15), &w.subs);
    for y in 8..16 { for x in 16..24 { common::set(&mut w, x, y, 3, water) } }
    let mut sim = Sim::new(w, Sky::NIGHT);
    let mut bodies = one(Build::MAN, Build::MAN.mass, 20);
    let b = bodies.bleed(1, KG / 10, &mut sim).unwrap();
    assert!(b.cells.iter().all(|c| c.at[2] * CELL >= 3 * DM), "went through the pool: {:?}", b.cells);
}

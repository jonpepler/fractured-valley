//! Breath: a body gets lighter as it burns its fat, the gas it gives is in
//! the air around it, and both books are exact to the µg and the µJ.

mod common;
use fv_body::body::*;
use fv_body::units::*;
use fv_body::*;
use fv_core::cell::Cell;
use fv_core::rad::Sky;
use fv_core::sim::Sim;
use fv_core::substance::*;
use fv_core::units::celsius;
use fv_core::world::World;

const KG: i64 = 1_000_000_000;
/// Micrograms to a gram.
const G: f64 = 1e6;

/// A stone floor and air over it, 1.2 m × 1.2 m × 2.4 m.
fn room() -> World {
    let mut w = common::world(12, 12, 24, 1, celsius(15));
    let stone = Cell::solid_of(STONE, 1000, 2, celsius(15), &w.subs.clone());
    for y in 0..12 { for x in 0..12 { common::set(&mut w, x, y, 0, stone) } }
    w
}

fn check(sim: &Sim, bodies: &Bodies, what: &str) {
    assert_eq!((sim.energy_gap(), sim.mass_gap()), (0, 0), "{what}: the world's books");
    assert_eq!(sim.first_impossible(), None, "{what}");
    for b in &bodies.list { assert_eq!((b.gap(), b.first_impossible()), ((0, 0), None), "{what}: body {}'s books", b.id) }
}

fn gas(sim: &Sim, g: Gas) -> i128 { sim.world.cells.iter().map(|c| c.gas[g as usize].0 as i128).sum() }

fn fat_of(b: &Body) -> i64 { b.frame - b.lean }

/// A person at rest: what they lose is the fat burnt, and with the oxygen it
/// took it is the CO₂ and vapour in the air.
#[test]
fn a_person_breathes_their_fat_away() {
    let mut sim = Sim::new(room(), Sky::NIGHT);
    let mut bodies = Bodies::default();
    let id = bodies.place(common::cells(6), common::cells(6), common::cells(1), Build::MAN, &sim.world);
    let b0 = bodies.get_mut(id).unwrap().clone();
    for t in 1..=1200 {
        sim.step();
        bodies.step(&mut sim);
        check(&sim, &bodies, &format!("tick {t}"));
        let b = &bodies.list[0];
        assert!(b.heat >= 0, "tick {t}: owes heat");
        // Within a breath's worth, the fat is what the store is.
        assert!(((b.store / Q_PER_UJ) as i64 / FAT_UJ_PER_UG - fat_of(b)).abs() < 5_000, "tick {t}");
    }
    let b = &bodies.list[0];
    let lost = b0.mass() - b.mass();
    assert_eq!(b.lean, b0.lean);
    assert_eq!(lost, b.given_mass - b.taken_mass);
    let o2 = b.taken_mass;
    // A minute of it: grams a day, and the ratio of the CO₂'s volume to the
    // oxygen's (0.70 for fat).
    let per_day = lost as f64 / G * 1440.0;
    let co2 = b.given_mass as f64 * breath::CO2_OF_FAT as f64 / 1000.0;
    let rq = (co2 / 44.009) / (o2 as f64 / 31.998);
    eprintln!("{per_day:.0} g of fat a day; oxygen {:.0} mL a minute; CO₂ by oxygen {rq:.3}", o2 as f64 / 1.429e3);
    assert!((120.0..320.0).contains(&per_day), "{per_day} g a day");
    assert!((180.0..500.0).contains(&(o2 as f64 / 1.429e3)), "a resting adult takes about 250 mL a minute");
    assert!((0.69..0.72).contains(&rq), "{rq}");
}

/// In a closed room the air goes stale by just that: the CO₂ is all there.
#[test]
fn the_gas_is_in_the_air_at_the_mouth() {
    let mut sim = Sim::new(room(), Sky::NIGHT);
    let mut bodies = Bodies::default();
    let id = bodies.place(common::cells(6), common::cells(6), common::cells(1), Build::MAN, &sim.world);
    let (o0, c0) = (gas(&sim, Gas::Oxygen), gas(&sim, Gas::CarbonDioxide));
    let at = sim.world.tick;
    let mut n = 0;
    while n == 0 && sim.world.tick < at + 60 {
        // The bodies alone, so no air moves between the breath and the look.
        sim.world.tick += 1;
        bodies.step(&mut sim);
        n = bodies.get_mut(id).unwrap().given_mass;
    }
    let b = bodies.get_mut(id).unwrap().clone();
    assert!(n > 0);
    assert_eq!(o0 - gas(&sim, Gas::Oxygen), b.taken_mass as i128, "the oxygen came out of the air there");
    let co2 = gas(&sim, Gas::CarbonDioxide) - c0;
    assert!((co2 - (n as i128 * breath::CO2_OF_FAT as i128 / 1000)).abs() <= 2, "{co2}");
    assert_eq!(sim.books.climate_gas, [0; GASES], "none with the air outside");
    // Around the head.
    let top = (0..sim.world.cells.len()).max_by_key(|&i| sim.world.cells[i].gas[Gas::CarbonDioxide as usize].0).unwrap();
    let w = &sim.world;
    let z = (0..w.nz).find(|&z| (0..w.ny).any(|y| (0..w.nx).any(|x| w.try_idx(x, y, z) == Some(top)))).unwrap();
    let up = (z as i64 * CELL - b.pos[2]) as f64 / b.build.height as f64;
    assert!((0.75..1.0).contains(&up), "at {up} of their height");
}

/// Air with no oxygen, and none within reach: the outside air gives it, and
/// both books still close.
#[test]
fn air_without_oxygen_keeps_the_books() {
    let mut w = room();
    let none = { let mut c = *w.get(0, 0, common::cells(2) as usize); let e = c.gas_temperature(); let o = c.gas[0].0; c.gas[0].0 = 0; c.gas[1].0 += o; c.energy = c.gas_capacity() * e + c.latent(); c };
    for z in 1..24 { for y in 0..12 { for x in 0..12 { common::set(&mut w, x, y, z, none) } } }
    let mut sim = Sim::new(w, Sky::NIGHT);
    let mut bodies = Bodies::default();
    bodies.place(common::cells(6), common::cells(6), common::cells(1), Build::WOMAN, &sim.world);
    // (The body alone: the air would bring oxygen in at the box's edges.)
    for t in 1..=60 { sim.world.tick += 1; bodies.step(&mut sim); check(&sim, &bodies, &format!("tick {t}")) }
    assert!(sim.books.climate_gas[Gas::Oxygen as usize] < 0);
    assert_eq!(-sim.books.climate_gas[Gas::Oxygen as usize], bodies.list[0].taken_mass as i128);
}

/// Bread-like food: as it is digested its dry matter leaves the stomach, some
/// to fat and most as breath; its water and mineral stay.
#[test]
fn food_becomes_fat_and_breath() {
    let mut sim = Sim::new(room(), Sky::NIGHT);
    let mut bodies = Bodies::default();
    let id = bodies.place(common::cells(6), common::cells(6), common::cells(1), Build::MAN, &sim.world);
    let b = bodies.get_mut(id).unwrap();
    let (dry, water, ash) = (KG / 10, KG / 20, KG / 200);
    b.stomach_mass = dry + water + ash;
    b.gut_water = water;
    b.gut_ash = ash;
    // 17 MJ/kg.
    b.stomach = q_of_uj(dry * 17_000);
    b.gut_heat = q_of_uj(die::warmth_uj([dry, 0, ash], water, die::FLESH_HEAT));
    b.start_energy = b.energy();
    b.start_mass = b.mass();
    let b0 = b.clone();
    let mut t = 0;
    while bodies.list[0].stomach > 0 || bodies.list[0].absorbed > 0 {
        t += 1;
        assert!(t < 200_000);
        // (The body alone, not the air: this is about the gut.)
        sim.world.tick += 1;
        bodies.step(&mut sim);
        if t % 500 == 0 { check(&sim, &bodies, &format!("step {t}")) }
    }
    check(&sim, &bodies, "all digested");
    let b = &bodies.list[0];
    assert_eq!(b.stomach_mass, water + ash, "its water and mineral stay");
    let burnt = b0.energy() - b.energy();
    let fat = fat_of(b) - fat_of(&b0);
    eprintln!("{t} steps: fat {:+.1} g, breathed out {:.1} g, oxygen {:.1} g; {:.2} MJ spent", fat as f64 / G, b.given_mass as f64 / G, b.taken_mass as f64 / G, joules(burnt) / 1e6);
    assert_eq!(b0.mass() - b.mass(), b.given_mass - b.taken_mass);
    assert!((b.gut_heat - q_of_uj(die::warmth_uj([0, 0, ash], water, die::FLESH_HEAT))).abs() < q_of_uj(1_000_000), "what's left in the gut is as warm");
}

/// A body that starves gets as light as its lean, and dies as lean flesh:
/// no ash, no energy left over, every µg in its flesh.
#[test]
fn a_starved_body_is_light_and_lean() {
    let mut w = common::world(40, 24, 24, 1, celsius(15));
    fv_rot::subs::add_local(&mut w.subs);
    let stone = Cell::solid_of(STONE, 1000, 2, celsius(15), &w.subs.clone());
    for y in 0..24 { for x in 0..40 { common::set(&mut w, x, y, 0, stone) } }
    let mut sim = Sim::new(w, Sky::NIGHT);
    let mut bodies = Bodies::default();
    let id = bodies.place(common::cells(20), common::cells(12), common::cells(1), Build::WOMAN, &sim.world);
    let b0 = bodies.list[0].clone();
    // Weeks of it in a few steps, most of the heat given to the outside at
    // once (a tenth stays to turn the fat's water to vapour).
    for k in 0..30 {
        let b = bodies.get_mut(id).unwrap();
        let q = (b0.store / 25).min(b.store);
        b.store -= q;
        b.heat += q / 10;
        b.given += q - q / 10;
        for _ in 0..20 { sim.step(); bodies.step(&mut sim); check(&sim, &bodies, &format!("day {k}")) }
        let b = bodies.get_mut(id).unwrap();
        assert!(b.heat >= 0, "day {k}: enough heat for the vapour");
        b.given += b.heat;
        b.heat = 0;
    }
    let b = bodies.list[0].clone();
    assert_eq!((b.store, fat_of(&b)), (0, 0));
    assert!(b.starving > 0);
    let d = bodies.die(id, &mut sim).unwrap();
    check(&sim, &bodies, "dead");
    eprintln!("placed {:.1} kg, starved to {:.1} kg; {} cells; fat line {:.3} J", b0.mass() as f64 / KG as f64, d.mass as f64 / KG as f64, d.flesh.len(), joules(d.die_fat_q));
    assert_eq!(d.mass, b0.lean);
    let sum: i64 = d.flesh.iter().map(|&c| { let c = sim.world.get(c[0] as usize, c[1] as usize, c[2] as usize); c.solid_mass().0 + c.water.0 }).sum();
    assert_eq!(sum, d.mass);
    assert!(joules(d.die_fat_q).abs() < 1.0);
    assert!(joules(d.die_unplaced_q).abs() < 20_000.0, "{} J", joules(d.die_unplaced_q));
    // Flesh's own mineral, no more.
    let mineral: i64 = d.flesh.iter().map(|&c| sim.world.get(c[0] as usize, c[1] as usize, c[2] as usize).solid[2].0).sum();
    let ([_, _, own], _) = die::flesh_parts(d.mass);
    assert!((mineral - own).abs() < 1_000, "{mineral} of {own}");
}

/// A man for three seconds over ground whose air is all held 40 cm at a time.
fn over_coarse_air() -> (Sim, Bodies) {
    let mut w = common::world(16, 16, 32, 1, celsius(15));
    let stone = Cell::solid_of(STONE, 1000, 2, celsius(15), &w.subs.clone());
    for y in 0..16 { for x in 0..16 { for z in 0..8 { common::set(&mut w, x, y, z, stone) } } }
    let mut sim = Sim::new(w, Sky::NIGHT);
    let bricks = sim.world.bricks();
    // Every brick coarse, and kept so (no regrid).
    sim.enable_levels(fv_core::levels::Params { regrid_every: 0, ..Default::default() }, &vec![true; bricks]);
    let mut bodies = Bodies::default();
    bodies.place(common::cells(8), common::cells(8), common::cells(8), Build::MAN, &sim.world);
    for t in 1..=60 { sim.step(); bodies.step(&mut sim); check(&sim, &bodies, &format!("tick {t}")) }
    assert!(bodies.list[0].given_mass > 0);
    (sim, bodies)
}

/// Over a coarse brick the breath is with the outside air, and the books of
/// both close.
#[test]
fn over_coarse_air_the_breath_goes_outside() {
    let (sim, bodies) = over_coarse_air();
    let b = &bodies.list[0];
    let g = &sim.books.climate_gas;
    assert_eq!(g[Gas::CarbonDioxide as usize] + g[Gas::Vapour as usize], b.given_mass as i128);
}

/// Known gap (23 Dec 2026, owner WO24): it should stay in the air around the
/// body, as it does over fine cells. The levels take heat from a body but
/// not yet gas; that needs a command in fv-core (spec with the engine worker).
#[test]
#[should_panic(expected = "breathed into the outside air")]
fn over_coarse_air_the_breath_stays_around_the_body() {
    let (sim, _) = over_coarse_air();
    assert_eq!(sim.books.climate_gas, [0; GASES], "breathed into the outside air");
}

/// Saved half way through a meal and between two breaths, it goes on as if
/// it hadn't been.
#[test]
fn a_save_between_breaths_goes_on_the_same() {
    let mut sim = Sim::new(room(), Sky::NIGHT);
    let mut bodies = Bodies::default();
    let id = bodies.place(common::cells(6), common::cells(6), common::cells(1), Build::MAN, &sim.world);
    let b = bodies.get_mut(id).unwrap();
    (b.stomach_mass, b.gut_water, b.gut_ash, b.stomach) = (KG / 4, KG / 8, KG / 100, q_of_uj(KG / 10 * 17_000));
    b.start_energy = b.energy();
    b.start_mass = b.mass();
    let step = |s: &mut Sim, b: &mut Bodies| { s.step(); b.step(s) };
    while sim.world.tick % HEAT_EVERY != 7 { step(&mut sim, &mut bodies); }
    assert!(bodies.list[0].absorbed > 0 && bodies.list[0].absorbed_q > 0, "something digested since the last breath");
    let mut back = save::decode(&save::encode(&bodies)).unwrap();
    assert_eq!(back.list, bodies.list);
    let mut world = fv_core::checkpoint::import(&fv_core::checkpoint::export(&sim));
    for t in 0..60 {
        assert_eq!(step(&mut sim, &mut bodies), step(&mut world, &mut back));
        assert_eq!((world.hash(), &back.list), (sim.hash(), &bodies.list), "tick {t}");
        check(&sim, &bodies, &format!("tick {t}"));
    }
}

/// Twenty people standing about give their heat on twenty different ticks, once a second each, and
/// every book is exact at each.
#[test]
fn a_crowd_gives_its_heat_one_by_one() {
    let mut sim = Sim::new(room(), Sky::NIGHT);
    let mut bodies = Bodies::default();
    for k in 0..HEAT_EVERY as i64 { bodies.place(common::cells(3 + k % 5), common::cells(3 + k / 5), common::cells(1), Build::MAN, &sim.world); }
    for t in 0..2 * HEAT_EVERY {
        sim.step();
        let had: Vec<i128> = bodies.list.iter().map(|b| b.given).collect();
        bodies.step(&mut sim);
        let gave: Vec<u64> = bodies.list.iter().zip(had).filter(|(b, g)| b.given != *g).map(|(b, _)| b.id).collect();
        assert_eq!(gave, [(sim.world.tick % HEAT_EVERY) + 1], "tick {t}");
        check(&sim, &bodies, &format!("tick {t}"));
    }
}

/// Lying, sitting and fallen, the breath comes out where the drawn head is,
/// not over the middle of the body; an animal's too, out ahead of it.
#[test]
fn the_breath_is_where_the_head_is() {
    use fv_body::wild::Posture;
    let people = [None, Some(Posture::Stoop), Some(Posture::Kneel), Some(Posture::Sit), Some(Posture::Lie)];
    let animals = [None, Some(Posture::Graze), Some(Posture::Bedded), Some(Posture::Curled), Some(Posture::Alert)];
    for (build, postures) in [(Build::MAN, people), (Build::villager(true, 8), people), (Build::DEER, animals), (Build::FOX, animals)] {
        for p in postures {
            let mut w = common::world(40, 40, 24, 1, celsius(15));
            let stone = Cell::solid_of(STONE, 1000, 2, celsius(15), &w.subs.clone());
            for y in 0..40 { for x in 0..40 { common::set(&mut w, x, y, 0, stone) } }
            let mut sim = Sim::new(w, Sky::NIGHT);
            let mut bodies = Bodies::default();
            let id = bodies.place(common::cells(20), common::cells(20), common::cells(1), build, &sim.world);
            if let Some(p) = p { assert_eq!(bodies.act(id, Act::Posture(p), &mut sim), None, "{p:?}"); }
            for _ in 0..120 { sim.world.tick += 1; bodies.step(&mut sim); }
            let fig = &bodies.figures(Some(&sim.world), sim.world.tick, 0.0)[0];
            let mouth = breath::mouth_at(&bodies.list[0]).map(|v| v as f64 / 1e6);
            // The figure's head, or an animal's snout (it is in cells).
            let joint = if build.plan == Plan::Biped { fv_draw::biped::HEAD } else { fv_draw::quadruped::SNOUT };
            let head = fig.joints[joint].map(|v| v as f64 * CELL as f64 / 1e6);
            let off = (0..3).map(|k| (mouth[k] - head[k]).powi(2)).sum::<f64>().sqrt();
            eprintln!("{} cm tall, {p:?}: {off:.2} m from the head", build.height / 10_000);
            assert!(off < 0.15 + 0.12 * build.height as f64 / 1e6, "{p:?}: mouth {mouth:?}, head {head:?}");
        }
    }
}

/// The same for one that fell flat.
#[test]
fn a_fallen_persons_breath_is_at_their_head() {
    let mut w = common::world(40, 40, 24, 1, celsius(15));
    let stone = Cell::solid_of(STONE, 1000, 2, celsius(15), &w.subs.clone());
    for y in 0..40 { for x in 0..40 { common::set(&mut w, x, y, 0, stone) } }
    let sim = Sim::new(w, Sky::NIGHT);
    let mut bodies = Bodies::default();
    bodies.place(common::cells(20), common::cells(20), common::cells(1), Build::MAN, &sim.world);
    bodies.list[0].mode = Mode::Lie { ticks: 200 };
    let fig = &bodies.figures(Some(&sim.world), 1, 0.0)[0];
    let head = fig.joints[fv_draw::biped::HEAD].map(|v| v as f64 * CELL as f64 / 1e6);
    let mouth = breath::mouth_at(&bodies.list[0]).map(|v| v as f64 / 1e6);
    let off = (0..3).map(|k| (mouth[k] - head[k]).powi(2)).sum::<f64>().sqrt();
    assert!(off < 0.3, "mouth {mouth:?}, head {head:?}");
}

/// Char in the stomach and wet leaves in the mouth: what is digested is the
/// stomach's own dry matter, all of it and no more, so its water and mineral
/// are never breathed out.
#[test]
fn only_the_stomachs_own_food_is_digested() {
    let mut sim = Sim::new(room(), Sky::NIGHT);
    let mut bodies = Bodies::default();
    let id = bodies.place(common::cells(6), common::cells(6), common::cells(1), Build::MAN, &sim.world);
    let g = KG / 1000;
    let mut e = eat::Eating::new(0);
    (e.mouth_mass, e.mouth_dry, e.mouth) = (8 * g, 3 * g, q_of_uj(3 * g * 17_000));
    // One bite taken, chewed for longer than this takes.
    e.bites = 1;
    e.chew = u32::MAX / 2;
    e.tick = eat::BITE_AT + 1;
    let b = bodies.get_mut(id).unwrap();
    let (char, water, ash) = (10 * g, 4 * g, g);
    (b.stomach_mass, b.stomach) = (char + water + ash, q_of_uj(char * 32_800));
    // The mouth's 5 g of water and mineral with the stomach's.
    (b.gut_water, b.gut_ash) = (water + 4 * g, ash + g);
    b.gut_heat = q_of_uj(die::warmth_uj([10 * g + 3 * g, 0, 2 * g], 8 * g, die::FLESH_HEAT));
    b.mode = Mode::Eat(e);
    b.start_energy = b.energy();
    b.start_mass = b.mass();
    let mut t = 0;
    while bodies.list[0].stomach > 0 || bodies.list[0].absorbed > 0 {
        sim.world.tick += 1;
        t += 1;
        assert!(t < 200_000);
        bodies.step(&mut sim);
        let b = &bodies.list[0];
        assert!(matches!(&b.mode, Mode::Eat(e) if e.mouth_mass == 8 * g), "still chewing");
        assert!(b.stomach_mass - b.absorbed >= water + ash, "tick {t}: {} µg left", b.stomach_mass - b.absorbed);
    }
    check(&sim, &bodies, "all digested");
    let left = bodies.list[0].stomach_mass - water - ash;
    assert!((0..=1).contains(&left), "its char is gone, its water and mineral are not: {left} µg over");
}

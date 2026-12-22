//! Climbing: a person climbs a rough stone wall and tops out; a sheer iron
//! wall can't be climbed; a wet wall fails where the dry one holds; the
//! cost per metre is in R9's range. The world's and the body's books stay
//! exact every tick.

use fv_body::body::*;
use fv_body::climb;
use fv_body::units::*;
use fv_body::*;
use fv_core::cell::Cell;
use fv_core::rad::Sky;
use fv_core::scene::{bond_all, natural_bonds};
use fv_core::sim::Sim;
use fv_core::substance::*;
use fv_core::units::*;
use fv_core::world::World;

const KG: i64 = 1_000_000_000;
/// The wall's face toward the climber is at x = WALL cells; the ground's
/// top at z = 4 cells; the wall's top at z = TOP cells (3 m up).
const WALL: usize = 6;
const TOP: usize = 34;

/// Ground 4 cells deep, a wall of `sub` from x = WALL, 3 m high, with
/// one-cell ledges sticking out every `ledge` rows (0: none). `moisture` ‰.
fn scene(sub: u8, moisture: i64, ledge: usize, seed: u64) -> World {
    let (nx, ny, nz) = (9, 6, 53);
    let mut w = World::new(nx, ny, nz, seed, celsius(15));
    let subs = w.subs.clone();
    let stone = Cell::solid_of(STONE, 1000, 2, celsius(15), &subs);
    let wall = Cell::solid_of(sub, 1000, moisture, celsius(15), &subs);
    for z in 0..4 { for y in 0..ny { for x in 0..nx { w.set(x, y, z, stone) } } }
    for z in 4..TOP { for y in 0..ny { for x in WALL..nx { w.set(x, y, z, wall) } } }
    if ledge > 0 {
        for z in (4 + ledge..TOP - 4).step_by(ledge) { for y in 0..ny { w.set(WALL - 1, y, z, wall) } }
    }
    bond_all(&mut w, natural_bonds);
    w
}

/// Every wall cell's pores full of water (a soaked wall).
fn soak(mut w: World) -> World {
    let subs = w.subs.clone();
    for z in 4..TOP { for y in 0..w.ny { for x in WALL - 1..w.nx {
        let c = w.get_mut(x, y, z);
        if c.substance != NONE { c.water = c.water_capacity(&subs) }
    } } }
    w
}

fn check(sim: &Sim, bodies: &Bodies, tick: u64) {
    assert_eq!((sim.energy_gap(), sim.mass_gap()), (0, 0), "world books at tick {tick}");
    assert!(sim.first_impossible().is_none(), "impossible at tick {tick}");
    for b in &bodies.list { assert_eq!(b.gap(), (0, 0), "body {} books at tick {tick}", b.id) }
    // A climber's loads on its holds add up to its weight.
    for b in &bodies.list {
        if let Mode::Climb(c) = &b.mode {
            let sum: i64 = climb::loads(c).iter().map(|l| l.1).sum();
            if c.limbs.iter().any(|l| l.is_some()) { assert_eq!(sum, b.weight_un(), "loads at tick {tick}") }
        }
    }
}

struct Run { outcomes: Vec<(u64, Outcome)>, ticks: u64, store_used: i128, rise: i64, mass: i64, final_z: i64 }

/// A person 25 cm from the wall climbs toward its top.
fn climb(w: World, max_ticks: u64) -> Run {
    let mut sim = Sim::new(w, Sky::NIGHT);
    let mut bodies = Bodies::default();
    let start = [WALL as i64 * CELL - 250_000, 3 * CELL, 4 * CELL];
    bodies.add(Body::new(1, Build::PERSON, 70 * KG, start, 50_000_000_000));
    sim.step();
    bodies.step(&mut sim); // plants the feet
    let store0 = bodies.list[0].store;
    let z0 = bodies.list[0].pos[2];
    let goal = [(WALL as i64 + 2) * CELL + 50_000, 3 * CELL, TOP as i64 * CELL];
    let mut outcomes = Vec::new();
    if let Some(o) = bodies.act(1, Act::ClimbTo { goal }, &mut sim) { outcomes.push((0, o)) }
    let mut ticks = 0;
    for tick in 1..max_ticks {
        sim.step();
        for (_, o) in bodies.step(&mut sim) { outcomes.push((tick, o)) }
        check(&sim, &bodies, tick);
        ticks = tick;
        let b = &bodies.list[0];
        // Done: on top, refused, or down and up again after a fall; or it
        // says it can't go on (it would hang there until its grip fails).
        if matches!(b.mode, Mode::Stand) && outcomes.iter().any(|(_, o)| matches!(o, Outcome::Climbed | Outcome::Refused | Outcome::Up)) { break }
        if outcomes.iter().any(|(_, o)| *o == Outcome::Blocked) { break }
    }
    let b = &bodies.list[0];
    // Net of basal metabolism (80 W, paid every tick by the store).
    let used = store0 - b.store - BASAL_Q * ticks as i128;
    Run { outcomes, ticks, store_used: used, rise: b.pos[2] - z0, mass: b.mass(), final_z: b.pos[2] }
}

#[test]
fn a_person_climbs_a_rough_stone_wall_with_ledges_and_tops_out() {
    let r = climb(scene(STONE, 2, 6, 7), 3000);
    eprintln!("{:?} in {} ticks", r.outcomes, r.ticks);
    assert!(r.outcomes.iter().any(|(_, o)| *o == Outcome::Climbed), "{:?}", r.outcomes);
    assert_eq!(r.final_z, TOP as i64 * CELL, "standing on top");
    assert!(!r.outcomes.iter().any(|(_, o)| matches!(o, Outcome::Slipped { caught: false })), "{:?}", r.outcomes);
}

#[test]
fn a_sheer_iron_wall_is_refused() {
    let r = climb(scene(IRON, 0, 0, 7), 600);
    eprintln!("{:?} in {} ticks", r.outcomes, r.ticks);
    assert!(!r.outcomes.iter().any(|(_, o)| *o == Outcome::Climbed), "{:?}", r.outcomes);
    assert!(r.outcomes.iter().any(|(_, o)| matches!(o, Outcome::Refused | Outcome::Slipped { .. })), "{:?}", r.outcomes);
}

/// Stone walls with ledges, dry and then soaked (every pore full): the
/// wet ledges and polished faces lose their friction (R9 Q1: granite
/// −0.2 for a hand, smooth rock 0.55 → 0.25 hand, 0.15 foot), so the
/// hands need more load to pull in and the feet slide. Dry, every wall
/// goes; soaked, most don't.
#[test]
fn a_wet_wall_fails_where_the_dry_one_holds() {
    let (mut dry_up, mut wet_up) = (0, 0);
    for seed in 1..=4u64 {
        let dry = climb(scene(STONE, 2, 6, seed), 800);
        let wet = climb(soak(scene(STONE, 2, 6, seed)), 800);
        eprintln!("seed {seed}\n  dry: {:?}\n  wet: {:?}", dry.outcomes, wet.outcomes);
        dry_up += dry.outcomes.iter().any(|(_, o)| *o == Outcome::Climbed) as u32;
        wet_up += wet.outcomes.iter().any(|(_, o)| *o == Outcome::Climbed) as u32;
    }
    assert_eq!(dry_up, 4, "every dry wall goes");
    assert!(wet_up <= 1, "{wet_up} of 4 soaked walls went");
}

/// R9 Q4: net cost ΔPE ÷ 0.245 plus 5.98 W/kg on the wall; at the measured
/// 0.11–0.19 m/s that is 40–95 J per kg per vertical metre.
#[test]
fn climbing_costs_per_metre_within_r9s_range() {
    let r = climb(scene(STONE, 2, 6, 7), 3000);
    let j_per_kg_m = fv_body::units::joules(r.store_used) / (r.mass as f64 / KG as f64) / (r.rise as f64 / 1e6);
    let speed = r.rise as f64 / 1e6 / (r.ticks as f64 * 0.05);
    eprintln!("{j_per_kg_m:.1} J/kg/m over {:.2} m at {speed:.3} m/s", r.rise as f64 / 1e6);
    assert_eq!(r.rise, 3_000_000);
    assert!((40.0..=95.0).contains(&j_per_kg_m), "{j_per_kg_m} J/kg/m");
}

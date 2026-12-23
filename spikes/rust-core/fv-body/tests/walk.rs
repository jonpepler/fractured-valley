//! A person walks over steps, off a ledge, falls, lands, gets up; the
//! world's books and the body's books stay exact every tick.

mod common;
use common::{cells, DM};
use fv_body::body::*;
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

/// Ground 4 cells deep, a staircase of 2-cell steps (one every 3 cells)
/// up to a platform at z 29, then a 25-cell drop (2.5 m) back to the ground.
fn scene() -> World {
    let mut w = common::world(80, 12, 50, 7, celsius(15));
    let subs = w.subs.clone();
    let stone = Cell::solid_of(STONE, 1000, 2, celsius(15), &subs);
    for z in 0..4 { for y in 0..12 { for x in 0..80 { common::set(&mut w, x, y, z, stone) } } }
    // Steps from x = 20, 2 cells up every 3 cells, to a platform top at z 29.
    for x in 20..64usize {
        let top = (6 + 2 * ((x - 20) / 3)).min(29);
        for z in 4..top { for y in 0..12 { common::set(&mut w, x, y, z, stone) } }
    }
    bond_all(&mut w, natural_bonds);
    w
}

fn check(sim: &Sim, bodies: &Bodies, tick: u64) {
    assert_eq!((sim.energy_gap(), sim.mass_gap()), (0, 0), "world books at tick {tick}");
    assert!(sim.first_impossible().is_none(), "impossible at tick {tick}");
    for b in &bodies.list { assert_eq!(b.gap(), (0, 0), "body {} books at tick {tick}", b.id) }
}

#[test]
fn a_person_walks_up_steps_off_a_ledge_falls_and_gets_up_with_exact_books() {
    let mut sim = Sim::new(scene(), Sky::NIGHT);
    let mut bodies = Bodies::default();
    bodies.add(Body::new(1, Build::PERSON, 70 * KG, [5 * DM + 50_000, 6 * DM + 50_000, 4 * DM], 50_000_000_000));
    bodies.act(1, Act::WalkTo { goal: [70 * DM, 6 * DM + 50_000], speed: mm_s(1_400) }, &mut sim);
    let mut seen = Vec::new();
    for tick in 0..400u64 {
        sim.step();
        for (_, o) in bodies.step(&mut sim) {
            if matches!(o, Outcome::Fell { .. } | Outcome::Up | Outcome::Arrived | Outcome::Blocked) { seen.push((tick, o.clone())) }
            if o == Outcome::Up { let _ = bodies.act(1, Act::WalkTo { goal: [70 * DM, 6 * DM + 50_000], speed: mm_s(1_400) }, &mut sim); }
        }
        check(&sim, &bodies, tick);
    }
    eprintln!("{seen:?}");
    let b = &bodies.list[0];
    // 2.5 m: about 7 m/s at impact, past the 6 m/s where harm starts, far
    // under fatal.
    assert!(seen.iter().any(|(_, o)| matches!(o, Outcome::Fell { drop: 2_500_000, harm: 1..=150, .. })), "{seen:?}");
    assert!(seen.iter().any(|(_, o)| *o == Outcome::Arrived), "{seen:?}");
    assert_eq!(b.pos[2], 4 * DM);
    assert!(b.given > 0, "it warmed the air");
}

#[test]
fn a_long_fall_conserves_energy_exactly_and_harms() {
    // A drop of 30 m: the free flight is exact every tick, the landing
    // turns every q of motion into heat.
    let mut w = common::world(8, 8, 330, 7, celsius(15));
    let subs = w.subs.clone();
    let stone = Cell::solid_of(STONE, 1000, 2, celsius(15), &subs);
    for z in 0..2 { for y in 0..8 { for x in 0..8 { common::set(&mut w, x, y, z, stone) } } }
    let mut sim = Sim::new(w, Sky::NIGHT);
    let mut bodies = Bodies::default();
    let mut b = Body::new(1, Build::PERSON, 70 * KG, [4 * DM, 4 * DM, 302 * DM], 10_000_000_000);
    b.mode = Mode::Fall { from_z: b.pos[2] };
    bodies.add(b);
    let mut fell = None;
    for tick in 0..120 {
        sim.step();
        for (_, o) in bodies.step(&mut sim) { if let Outcome::Fell { .. } = o { fell = Some(o) } }
        check(&sim, &bodies, tick);
    }
    let Some(Outcome::Fell { drop, harm, speed }) = fell else { panic!("never landed") };
    assert_eq!(drop, 300 * DM);
    assert_eq!(harm, 1000, "30 m kills");
    // √(2·9.807·30) = 24.3 m/s.
    assert!((speed - mm_s(24_260)).abs() < mm_s(100), "impact {speed}");
}

#[test]
fn a_placed_person_stands_on_the_ground_and_one_placed_in_the_air_falls_to_it() {
    let mut w = common::world(16, 16, 32, 7, celsius(15));
    let subs = w.subs.clone();
    let stone = Cell::solid_of(STONE, 1000, 2, celsius(15), &subs);
    for z in 0..4 { for y in 0..16 { for x in 0..16 { common::set(&mut w, x, y, z, stone) } } }
    let mut sim = Sim::new(w, Sky::NIGHT);
    let mut bodies = Bodies::default();
    let a = bodies.place(cells(4), cells(4), cells(10), Build::PERSON, &sim.world);
    let b = bodies.place(cells(8), cells(8), cells(4), Build::PERSON, &sim.world);
    assert_eq!((a, b), (1, 2));
    assert_eq!(bodies.list[0].pos[2], 4 * DM, "set on the ground under the click");
    assert_eq!(bodies.list[1].mode, Mode::Stand);
    let figs = bodies.figures(Some(&sim.world), 0, 0.0);
    assert_eq!(figs.len(), 2);
    assert_eq!(figs[0].joints.len(), fv_draw::biped::COUNT);
    for tick in 0..10 { sim.step(); bodies.step(&mut sim); check(&sim, &bodies, tick) }
}

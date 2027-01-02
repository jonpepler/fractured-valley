//! Two people hug; one carries another across flat ground and sets them
//! down; carrying costs more than walking alone. Books exact every tick.

use fv_body::body::*;
use fv_body::joint::{self, Role};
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
const STORE: i64 = 50_000_000_000;

fn scene() -> World {
    let mut w = World::new(64, 12, 24, 7, celsius(15));
    let subs = w.subs.clone();
    let stone = Cell::solid_of(STONE, 1000, 2, celsius(15), &subs);
    for z in 0..4 { for y in 0..12 { for x in 0..64 { w.set(x, y, z, stone) } } }
    bond_all(&mut w, natural_bonds);
    w
}

fn check(sim: &Sim, bodies: &Bodies, tick: u64) {
    assert_eq!((sim.energy_gap(), sim.mass_gap()), (0, 0), "world books at tick {tick}");
    assert!(sim.first_impossible().is_none(), "impossible at tick {tick}");
    for b in &bodies.list { assert_eq!(b.gap(), (0, 0), "body {} books at tick {tick}", b.id) }
}

fn at(x10: i64) -> [i64; 3] { [x10 * CELL / 10, 6 * CELL + 50_000, 4 * CELL] }

fn weight(kg: i64) -> i64 { (kg as i128 * KG as i128 * 980_665 / 100_000_000) as i64 }

#[test]
fn two_people_hug_face_each_other_and_stand_on_their_own_feet() {
    let mut sim = Sim::new(scene(), Sky::NIGHT);
    let mut bodies = Bodies::default();
    bodies.add(Body::new(1, Build::PERSON, 70 * KG, at(75), STORE));
    bodies.add(Body::new(2, Build::PERSON, 60 * KG, at(115), STORE));
    bodies.add(Body::new(3, Build::PERSON, 60 * KG, at(250), STORE));
    let mut hugged = Vec::new();
    for tick in 0..120u64 {
        sim.step();
        if tick == 3 {
            assert_eq!(bodies.act(1, Act::Hug { partner: 3 }, &mut sim), Some(Outcome::Refused), "too far");
            assert_eq!(bodies.act(1, Act::Hug { partner: 2 }, &mut sim), None);
            assert_eq!(bodies.act(2, Act::WalkTo { goal: [0, 0], speed: 1000 }, &mut sim), Some(Outcome::Refused), "busy hugging");
            let (a, b) = (&bodies.list[0], &bodies.list[1]);
            assert_eq!((a.facing, b.facing), ([1000, 0], [-1000, 0]));
            let (Mode::Joint(ja), Mode::Joint(jb)) = (&a.mode, &b.mode) else { panic!() };
            assert_eq!((ja.partner, jb.partner, ja.role, ja.start), (2, 1, Role::Hug, jb.start));
            assert_eq!(ja.anchor, jb.anchor);
            assert_eq!(ja.anchor[0], 95 * CELL / 10);
            assert!(ja.anchor[2] > 4 * CELL + 1_100_000 && ja.anchor[2] < 4 * CELL + 1_400_000, "chest height");
        }
        for (id, o) in bodies.step(&mut sim) { if o == Outcome::Hugged { hugged.push((tick, id)) } }
        if (4..60).contains(&tick) {
            // Each on its own feet: the cells feel the two weights apart.
            let total: i64 = bodies.loads.iter().map(|l| l.1).sum();
            assert_eq!(total, bodies.list.iter().map(|b| b.weight_un()).sum::<i64>());
            // (Lighter by some milligrams of breath.)
            assert!((0..1_000).contains(&(weight(70) + weight(60) * 2 - total)), "{total} µN");
        }
        check(&sim, &bodies, tick);
    }
    assert_eq!(hugged.len(), 2, "{hugged:?}");
    assert_eq!(hugged[0].0, hugged[1].0, "both at once");
    assert_eq!(hugged[0].0 + 1 - 3, joint::HUG_TICKS as u64);
    assert!(bodies.list.iter().all(|b| b.mode == Mode::Stand));
}

/// One person (70 kg) picks up another (60 kg), walks 4 m (several whole strides), sets them
/// down. Returns the carrier's store spent while walking, and the ticks.
fn carry_run(carry: bool) -> (i128, u64) {
    let mut sim = Sim::new(scene(), Sky::NIGHT);
    let mut bodies = Bodies::default();
    bodies.add(Body::new(1, Build::PERSON, 70 * KG, at(55), STORE));
    bodies.add(Body::new(2, Build::PERSON, 60 * KG, at(60), STORE));
    let goal = [455 * CELL / 10, 6 * CELL + 50_000];
    let (mut took, mut arrived, mut up, mut set_down) = (None, None, None, None);
    let mut carried = 0;
    let mut walked = (0i128, 0i128);
    // (sum, ticks, last phase, whether this stride started on a wrap)
    let mut stride: (i128, u64, i64, bool) = (0, 0, i64::MAX, false);
    let mut strides: Vec<(i128, u64)> = Vec::new();
    let mut store0 = 0;
    let mut spent = (0, 0);
    for tick in 0..200u64 {
        sim.step();
        if tick == 2 {
            if carry { assert_eq!(bodies.act(1, Act::Carry { partner: 2 }, &mut sim), None) } else { took = Some(tick) }
        }
        let out = bodies.step(&mut sim);
        for (id, o) in out {
            match o {
                Outcome::Lifted { mass } => { assert!(id == 1 && (0..20_000_000).contains(&(60 * KG - mass)), "{id}: {mass}, less some breaths"); took = Some(tick) }
                Outcome::Arrived => { arrived = Some(tick); spent = (store0 - bodies.list[0].store, tick - took.unwrap()) }
                Outcome::Up => { assert_eq!(id, 2); up = Some(tick) }
                Outcome::SetDown => { assert_eq!(id, 1); set_down = Some(tick) }
                o => panic!("{o:?}"),
            }
        }
        if took == Some(tick) {
            store0 = bodies.list[0].store;
            assert_eq!(bodies.act(1, Act::WalkTo { goal, speed: mm_s(1_400) }, &mut sim), None);
            if carry {
                // The carried body is off the ground, over the shoulder; the
                // carrier's feet bear both.
                let (a, b) = (&bodies.list[0], &bodies.list[1]);
                assert_eq!(b.pos[2], a.pos[2] + joint::CARRY_RISE);
                assert!(b.feet.iter().all(|f| f.is_none()));
                assert_eq!(bodies.act(2, Act::Stand, &mut sim), Some(Outcome::Refused), "carried");
            }
        }
        if carry && took.is_some() && arrived.is_none() {
            // Walking under the load: half-sine load peaks (lib.rs
            // `loads`), a foot always down, averaging both weights.
            let total: i64 = bodies.loads.iter().map(|l| l.1).sum();
            let both = weight(70) + weight(60);
            assert!(total > both / 2 && total < both * 3 / 2, "tick {tick}: {total} vs {both}");
            walked.0 += total as i128;
            walked.1 += 1;
            // Whole strides: the half-sine peaks sum, stride by stride, to
            // both weights × the stride's ticks. A stride ends when the
            // carrier's gait phase wraps. Not to the µN: a stride is not a
            // whole number of ticks (≈ 18.7 here), so a wrap-to-wrap run of
            // ticks books up to one tick's stretch of stride twice or not at
            // all, where the two feet's half-sines sum to within 18 % of the
            // weight (β ≈ 0.67): within a fifth of a tick's weight. (Each
            // foot's whole stance does telescope exactly: lib.rs `loads`.)
            let cyc = bodies.list[0].gait.cycle;
            if cyc < stride.2 && stride.1 > 0 {
                if stride.3 { strides.push((stride.0, stride.1)) }
                stride = (0, 0, cyc, true);
            }
            stride.0 += total as i128;
            stride.1 += 1;
            stride.2 = cyc;
            // (No further back than 15 cm behind where it set out, the back of its sole.)
            assert!(bodies.loads.iter().all(|l| (l.0[0] + 1) * CELL > 55 * CELL / 10 - 150_000), "all of it under the carrier: {:?}", bodies.loads);
            let (a, b) = (&bodies.list[0], &bodies.list[1]);
            assert_eq!([a.pos[0], a.pos[1], a.vel[0]], [b.pos[0], b.pos[1], b.vel[0]]);
            // Slowed to 1 m/s, but for setting off (5 ticks) and stopping (the
            // last quarter of a metre).
            assert!(a.vel[0] <= joint::CARRY_SPEED, "{} µm/tick", a.vel[0]);
            if tick > took.unwrap() + 5 && goal[0] - a.pos[0] > 250_000 { assert_eq!(a.vel[0], joint::CARRY_SPEED, "1 m/s"); carried += 1 }
        }
        if arrived == Some(tick) && carry { assert_eq!(bodies.act(1, Act::Stand, &mut sim), None) }
        check(&sim, &bodies, tick);
        if up.is_some() || (!carry && arrived.is_some()) { break }
    }
    assert!(arrived.is_some(), "arrived");
    // (Our own check that the line above saw most of the way.)
    if carry { assert!(carried > 25, "{carried} ticks at 1 m/s") }
    if carry {
        let mean = walked.0 as f64 / walked.1 as f64 / (weight(70) + weight(60)) as f64;
        assert!((mean - 1.0).abs() < 0.1, "mean load carrying {mean}");
        let both = (weight(70) + weight(60)) as i128;
        assert!(!strides.is_empty(), "at least one whole stride carried");
        for (sum, n) in &strides {
            let want = both * *n as i128;
            assert!((sum - want).abs() <= both / 5, "a whole stride's loads {sum} vs both weights × {n} ticks = {want}");
        }
    }
    if carry {
        let up = up.expect("set down");
        assert_eq!(up - arrived.unwrap(), joint::LIFT_TICKS as u64);
        assert_eq!(set_down, Some(up), "the carrier hears it's done as the load stands");
        let (a, b) = (&bodies.list[0], &bodies.list[1]);
        assert_eq!((a.mode.clone(), b.mode.clone()), (Mode::Stand, Mode::Stand));
        assert_eq!(b.pos[2], 4 * CELL, "back on the ground");
        assert_eq!(b.pos[0] - a.pos[0], 400_000, "just in front");
        assert!(b.feet.iter().all(|f| f.is_some()));
        // Both back on their own feet.
        let total: i64 = bodies.loads.iter().map(|l| l.1).sum();
        assert_eq!(total, bodies.list.iter().map(|b| b.weight_un()).sum::<i64>());
        assert!((0..10_000).contains(&(weight(70) + weight(60) - total)), "{total} µN");
    }
    spent
}

#[test]
fn one_carries_another_across_flat_ground_and_sets_them_down() {
    let (q, ticks) = carry_run(true);
    eprintln!("carrying 60 kg: {:.0} J over {ticks} ticks = {:.0} W", fv_body::units::joules(q), fv_body::units::joules(q) / (ticks as f64 * 0.05));
}

#[test]
fn carrying_sixty_kilograms_costs_more_than_walking_alone() {
    let (loaded, lt) = carry_run(true);
    let (alone, at) = carry_run(false);
    let (pl, pa) = (fv_body::units::joules(loaded) / (lt as f64 * 0.05), fv_body::units::joules(alone) / (at as f64 * 0.05));
    let (jl, ja) = (fv_body::units::joules(loaded) / 4.0, fv_body::units::joules(alone) / 4.0);
    eprintln!("carrying 60 kg: {pl:.0} W, {jl:.0} J/m; alone (1.4 m/s): {pa:.0} W, {ja:.0} J/m");
    assert!(jl > 1.8 * ja, "per metre: {jl} vs {ja}");
    // Pandolf's 70 kg + 60 kg at 1 m/s on the level: ≈ 490 W (prior-art §9);
    // this model (Minetti × LCDA load factor + resting BMR 76.9 W + N'
    // 57.7 W, `tee`) ≈ 585 W, plus getting both bodies up to speed (130 kg
    // at 1 m/s, 65 J) over this 4 s walk, ≈ 16 W more: ≈ 601 W (it books
    // 604 W; 550 W with the old flat 80 W basal). Pandolf's own resting
    // term, 1.5 W/kg × 70 kg = 105 W, sits between the two resting rates.
    assert!((430.0..660.0).contains(&pl), "{pl} W");
}

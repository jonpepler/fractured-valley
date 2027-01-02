//! Regression tests for an independent review of fv-body: no tunnelling
//! through walls or out of the box at any speed, heat shed gently into
//! the cells around a body, every act ending in an outcome, muscles that
//! can't spend what they don't have, bodies that fall when the ground under
//! them goes, integer square roots. Books exact every tick throughout.

mod common;
use common::{cells, DM, S};
use fv_body::body::*;
use fv_body::units::*;
use fv_body::*;
use fv_core::cell::Cell;
use fv_core::rad::Sky;
use fv_core::scene::{bond_all, natural_bonds};
use fv_core::sim::{Command, Fill, Scheduled, Sim};
use fv_core::substance::*;
use fv_core::units::*;
use fv_core::world::World;

const KG: i64 = 1_000_000_000;
const STORE: i64 = 50_000_000_000;

fn check(sim: &Sim, bodies: &Bodies, tick: u64) {
    assert_eq!((sim.energy_gap(), sim.mass_gap()), (0, 0), "world books at tick {tick}");
    assert!(sim.first_impossible().is_none(), "impossible at tick {tick}");
    for b in &bodies.list {
        assert_eq!(b.gap(), (0, 0), "body {} books at tick {tick}", b.id);
        assert!(b.store >= 0, "body {} store {} at tick {tick}", b.id, b.store);
    }
}

fn stone(w: &World) -> Cell { Cell::solid_of(STONE, 1000, 2, celsius(15), &w.subs.clone()) }

/// Stone ground 4 cells deep over `nx` × `ny`, `nz` high.
fn flat(nx: usize, ny: usize, nz: usize) -> World {
    let mut w = common::world(nx, ny, nz, 7, celsius(15));
    let s = stone(&w);
    for z in 0..4 { for y in 0..ny { for x in 0..nx { common::set(&mut w, x, y, z, s) } } }
    w
}

/// Dig out cells (x0..x1, y0..y1, z0..z1) by command (booked), this tick.
/// Dig out decimetres `x` × `y` × `z` (every cell of them).
fn dig(sim: &mut Sim, x: std::ops::Range<usize>, y: std::ops::Range<usize>, z: std::ops::Range<usize>) {
    let s = |r: std::ops::Range<usize>| r.start * S..r.end * S;
    let (x, y, z) = (s(x), s(y), s(z));
    let mut seq = 0;
    for zz in z { for yy in y.clone() { for xx in x.clone() {
        let command = Command::Put { x: xx as u16, y: yy as u16, z: zz as u16, fill: Fill::Air, t: celsius(15) };
        sim.schedule(Scheduled { tick: sim.world.tick, peer: 0, seq, command });
        seq += 1;
    } } }
}

fn run(sim: &mut Sim, bodies: &mut Bodies, ticks: u64, out: &mut Vec<(u64, u64, Outcome)>) {
    for _ in 0..ticks {
        sim.step();
        let t = sim.world.tick;
        for (id, o) in bodies.step(sim) { out.push((t, id, o)) }
        check(sim, bodies, t);
    }
}

// ── 1. Tunnelling ─────────────────────────────────────────────────────────

/// A wall 1 cell thick and 2.6 m high at x = 20: a runner at 5 or 10 m/s
/// (2.5 and 5 cells a tick) stops at its face, never inside or past it.
#[test]
fn a_runner_stops_at_a_thin_wall_at_any_speed() {
    for v in [5_000, 10_000] {
        let mut w = flat(48, 8, 40);
        let s = stone(&w);
        for z in 4..30 { for y in 0..8 { common::set(&mut w, 20, y, z, s) } }
        bond_all(&mut w, natural_bonds);
        let mut sim = Sim::new(w, Sky::NIGHT);
        let mut bodies = Bodies::default();
        bodies.add(Body::new(1, Build::PERSON, 70 * KG, [490_000, 4 * DM + 50_000, 4 * DM], STORE));
        assert_eq!(bodies.act(1, Act::WalkTo { goal: [40 * DM, 4 * DM + 50_000], speed: mm_s(v) }, &mut sim), None);
        let mut out = Vec::new();
        for _ in 0..60 {
            run(&mut sim, &mut bodies, 1, &mut out);
            assert!(bodies.list[0].pos[0] < 20 * DM, "{v} mm/s: in the wall at x = {}", bodies.list[0].pos[0]);
        }
        let b = &bodies.list[0];
        eprintln!("{v} mm/s: stopped at x = {} {:?}", b.pos[0], out);
        assert!(out.iter().any(|o| o.2 == Outcome::Blocked), "{out:?}");
        assert!(!out.iter().any(|o| o.2 == Outcome::Arrived), "{out:?}");
        assert!(b.pos[0] >= 19 * DM, "it ran right up to the wall: {}", b.pos[0]);
        assert_eq!(b.mode, Mode::Stand);
    }
}

/// A run at 5 m/s off a 3.6 m ledge toward a wall 3 cells beyond it: the
/// body falls, hits the wall's face, drops down it and lands short of it.
#[test]
fn a_runner_off_a_ledge_stops_at_the_wall_beyond() {
    let mut w = common::world(48, 8, 60, 7, celsius(15));
    let s = stone(&w);
    for z in 0..4 { for y in 0..8 { for x in 0..48 { common::set(&mut w, x, y, z, s) } } }
    for z in 4..40 { for y in 0..8 { for x in 0..18 { common::set(&mut w, x, y, z, s) } } }
    for z in 4..40 { for y in 0..8 { common::set(&mut w, 21, y, z, s) } }
    bond_all(&mut w, natural_bonds);
    let mut sim = Sim::new(w, Sky::NIGHT);
    let mut bodies = Bodies::default();
    bodies.add(Body::new(1, Build::PERSON, 70 * KG, [1_590_000, 4 * DM + 50_000, 40 * DM], STORE));
    bodies.act(1, Act::WalkTo { goal: [40 * DM, 4 * DM + 50_000], speed: mm_s(5_000) }, &mut sim);
    let mut out = Vec::new();
    for _ in 0..80 {
        run(&mut sim, &mut bodies, 1, &mut out);
        assert!(bodies.list[0].pos[0] < 21 * DM, "through the wall: {}", bodies.list[0].pos[0]);
    }
    eprintln!("{:?} {out:?}", bodies.list[0].pos);
    assert!(out.iter().any(|o| matches!(o.2, Outcome::Fell { .. })), "{out:?}");
    assert_eq!(bodies.list[0].pos[2], 4 * DM, "landed at the foot of the wall");
}

/// The box's sides are walls: a walk toward a goal outside the box stops
/// at its edge (Blocked), at a run too.
#[test]
fn nobody_leaves_the_box() {
    let mut w = flat(24, 8, 30);
    bond_all(&mut w, natural_bonds);
    let mut sim = Sim::new(w, Sky::NIGHT);
    let mut bodies = Bodies::default();
    bodies.add(Body::new(1, Build::PERSON, 70 * KG, [20 * DM, 4 * DM, 4 * DM], STORE));
    bodies.add(Body::new(2, Build::PERSON, 70 * KG, [4 * DM, 4 * DM, 4 * DM], STORE));
    bodies.act(1, Act::WalkTo { goal: [60 * DM, 4 * DM], speed: mm_s(9_000) }, &mut sim);
    bodies.act(2, Act::WalkTo { goal: [4 * DM, -30 * DM], speed: mm_s(1_400) }, &mut sim);
    let mut out = Vec::new();
    for _ in 0..80 {
        run(&mut sim, &mut bodies, 1, &mut out);
        for b in &bodies.list { assert!(b.pos[0] >= 0 && b.pos[0] < 24 * DM && b.pos[1] >= 0 && b.pos[1] < 8 * DM, "{:?}", b.pos) }
    }
    assert_eq!(out.iter().filter(|o| o.2 == Outcome::Blocked).count(), 2, "{out:?}");
    assert!(bodies.list.iter().all(|b| b.mode == Mode::Stand && b.pos[2] == 4 * DM));
}

/// A goal inside a wall, or under an overhang too low to stand under, is
/// never `Arrived` at.
#[test]
fn an_unreachable_goal_is_blocked_not_arrived() {
    let mut w = flat(24, 8, 30);
    let s = stone(&w);
    for z in 4..30 { for y in 0..8 { common::set(&mut w, 12, y, z, s) } }
    // An overhang 1 m up, out from the wall over x 9..12 (bonded to it).
    for y in 5..8 { for x in 9..12 { common::set(&mut w, x, y, 14, s) } }
    bond_all(&mut w, natural_bonds);
    let mut sim = Sim::new(w, Sky::NIGHT);
    let mut bodies = Bodies::default();
    bodies.add(Body::new(1, Build::PERSON, 70 * KG, [10 * DM + 50_000, 4 * DM, 4 * DM], STORE));
    bodies.add(Body::new(2, Build::PERSON, 70 * KG, [5 * DM + 50_000, 6 * DM, 4 * DM], STORE));
    // Short of the wall, close enough to "arrive" in one tick before.
    bodies.act(1, Act::WalkTo { goal: [12 * DM + 50_000, 4 * DM], speed: mm_s(5_000) }, &mut sim);
    bodies.act(2, Act::WalkTo { goal: [10 * DM + 50_000, 6 * DM], speed: mm_s(1_400) }, &mut sim);
    let mut out = Vec::new();
    run(&mut sim, &mut bodies, 80, &mut out);
    eprintln!("{out:?}");
    assert!(!out.iter().any(|o| o.2 == Outcome::Arrived), "{out:?}");
    assert_eq!(out.iter().filter(|o| o.2 == Outcome::Blocked).count(), 2);
    assert!(bodies.list[0].pos[0] < 12 * DM && bodies.list[1].pos[0] < 9 * DM);
}

// ── 2. Heat ───────────────────────────────────────────────────────────────

/// The hottest air cell within ten columns of the body, mK above ambient:
/// those within 25 cm of its mouth, or the others.
fn hottest_air(sim: &Sim, b: &Body, at_mouth: bool) -> i64 {
    let m = breath::mouth_at(b);
    let c = b.feet_cell();
    let mut hot = i64::MIN;
    let side = cells(10);
    for z in c[2]..c[2] + cells(20) { for y in c[1] - side..=c[1] + side { for x in c[0] - side..=c[0] + side {
        if !sim.world.inside(x, y, z) { continue }
        let far: i64 = [x, y, z].iter().zip(m).map(|(&c, m)| ((c * CELL + CELL / 2 - m) / 1000).pow(2)).sum();
        if (far < 250 * 250) != at_mouth { continue }
        let k = sim.world.get(x as usize, y as usize, z as usize);
        if k.substance != NONE { continue }
        hot = hot.max(k.temperature(&sim.world.subs).0 - celsius(15).0);
    } } }
    hot
}

/// A person falls 3.5 m and then stands for 30 s: the landing's heat goes
/// mostly into the ground, the body's ~80–100 W into the air around it
/// spread from feet to head, and no air cell near it warms by more than
/// 5 K (a person in still air warms the air next to the skin by a few K;
/// before, a fall's 2.4 kJ went into one litre of air: ~2000 K). At its head
/// its breath is warmer, most in a small cell (some of its vapour condenses
/// in the cool air), but never warmer than the body.
#[test]
fn heat_leaves_a_body_gently_after_a_fall_and_standing() {
    let mut w = flat(20, 12, 60);
    bond_all(&mut w, natural_bonds);
    let mut sim = Sim::new(w, Sky::NIGHT);
    let mut bodies = Bodies::default();
    let mut b = Body::new(1, Build::PERSON, 70 * KG, [10 * DM + 50_000, 6 * DM + 50_000, 39 * DM], STORE);
    b.mode = Mode::Fall { from_z: b.pos[2] };
    bodies.add(b);
    let mut out = Vec::new();
    let (mut hot, mut breath) = (0, 0);
    for _ in 0..640 {
        run(&mut sim, &mut bodies, 1, &mut out);
        hot = hot.max(hottest_air(&sim, &bodies.list[0], false));
        breath = breath.max(hottest_air(&sim, &bodies.list[0], true));
    }
    let b = &bodies.list[0];
    eprintln!("{out:?}; hottest air {hot} mK over ambient, {breath} at the mouth; body heat left {:.0} J, given {:.0} J", fv_body::units::joules(b.heat), fv_body::units::joules(b.given));
    assert!(out.iter().any(|o| matches!(o.2, Outcome::Fell { drop: 3_500_000, .. })));
    assert!(out.iter().any(|o| o.2 == Outcome::Up));
    assert!(hot <= 5_000, "air {hot} mK over ambient");
    assert!(breath <= celsius(37).0 - celsius(15).0, "breath {breath} mK over ambient");
    // It shed its basal heat and the landing's (2.4 kJ) to the world.
    assert!(fv_body::units::joules(b.given) > 2_400.0 * 0.75 + 80.0 * 25.0, "{}", fv_body::units::joules(b.given));
    assert!(fv_body::units::joules(b.heat) < 1_000.0, "{}", fv_body::units::joules(b.heat));
}

// ── 3. Speed ──────────────────────────────────────────────────────────────

#[test]
fn a_walk_at_no_speed_is_refused_and_a_crawl_still_arrives() {
    let mut w = flat(16, 16, 30);
    bond_all(&mut w, natural_bonds);
    let mut sim = Sim::new(w, Sky::NIGHT);
    let mut bodies = Bodies::default();
    bodies.add(Body::new(1, Build::PERSON, 70 * KG, [5 * DM + 50_000, 4 * DM + 50_000, 4 * DM], STORE));
    for speed in [0, -5] {
        assert_eq!(bodies.act(1, Act::WalkTo { goal: [10 * DM, 4 * DM], speed }, &mut sim), Some(Outcome::Refused));
    }
    // 1 µm a tick on a diagonal: rounds to nothing along each axis, yet
    // it moves and gets there.
    bodies.act(1, Act::WalkTo { goal: [5 * DM + 50_030, 4 * DM + 50_030], speed: 1 }, &mut sim);
    let mut out = Vec::new();
    run(&mut sim, &mut bodies, 100, &mut out);
    assert_eq!(out.iter().map(|o| o.2.clone()).collect::<Vec<_>>(), vec![Outcome::Arrived]);
    assert_eq!([bodies.list[0].pos[0], bodies.list[0].pos[1]], [5 * DM + 50_030, 4 * DM + 50_030]);
}

// ── 4. The store ──────────────────────────────────────────────────────────

/// A person with 0.5 kJ in store (and 0.1 kJ in its stomach) runs out walking: it stops `Exhausted`, its
/// store never goes below zero; then basal metabolism draws on the stomach
/// and, with that empty too, the body starves (counted).
#[test]
fn a_body_with_an_empty_store_stops_exhausted_and_starves() {
    let mut w = flat(48, 8, 30);
    bond_all(&mut w, natural_bonds);
    let mut sim = Sim::new(w, Sky::NIGHT);
    let mut bodies = Bodies::default();
    let mut b = Body::new(1, Build::PERSON, 70 * KG, [5 * DM + 50_000, 4 * DM + 50_000, 4 * DM], 500_000_000);
    b.stomach = q_of_uj(100_000_000); // 100 J undigested
    b.start_energy = b.energy();
    bodies.add(b);
    bodies.act(1, Act::WalkTo { goal: [45 * DM, 4 * DM + 50_000], speed: mm_s(1_400) }, &mut sim);
    let mut out = Vec::new();
    run(&mut sim, &mut bodies, 200, &mut out);
    eprintln!("{out:?}");
    let b = &bodies.list[0];
    assert!(out.iter().any(|o| o.2 == Outcome::Exhausted), "{out:?}");
    assert_eq!(b.mode, Mode::Stand);
    assert!(b.pos[0] > 6 * DM && b.pos[0] < 45 * DM);
    assert_eq!(b.vel, [0; 3]);
    assert!(b.starving > 0, "starving after the stomach ran out");
    assert_eq!((b.store, b.stomach), (0, 0));
    // Too weak to lift a stone (the lift is paid from the store).
    assert!(matches!(bodies.act(1, Act::Take { cell: [b.feet_cell()[0] + 1, cells(4), cells(4) - 1], hand: 0 }, &mut sim), Some(Outcome::Refused)));
}

// ── 5. Footing that goes ──────────────────────────────────────────────────

/// The ground goes from under an eater (it falls, food in hand; its eat
/// ends Interrupted with what it ate so far), a lying body, and one of a
/// hugging pair (it falls; its partner's hug ends Interrupted).
#[test]
fn eaters_hugs_and_the_lying_fall_when_the_ground_goes() {
    let mut w = flat(32, 16, 30);
    bond_all(&mut w, natural_bonds);
    let mut sim = Sim::new(w, Sky::NIGHT);
    let mut bodies = Bodies::default();
    let mut eater = Body::new(1, Build::PERSON, 70 * KG, [5 * DM + 50_000, 5 * DM + 50_000, 4 * DM], STORE);
    eater.hands[0] = Some(Held { substance: LEAVES, solid: [100_000_000, 0, 0], water: 0, energy: 0 });
    eater.start_energy = eater.energy();
    eater.start_mass = eater.mass();
    bodies.add(eater);
    bodies.add(Body::new(2, Build::PERSON, 70 * KG, [15 * DM + 50_000, 5 * DM + 50_000, 4 * DM], STORE));
    bodies.add(Body::new(3, Build::PERSON, 60 * KG, [19 * DM + 50_000, 5 * DM + 50_000, 4 * DM], STORE));
    let mut lying = Body::new(4, Build::PERSON, 70 * KG, [25 * DM + 50_000, 12 * DM + 50_000, 4 * DM], STORE);
    lying.mode = Mode::Lie { ticks: 10_000 };
    bodies.add(lying);
    let mut out = Vec::new();
    run(&mut sim, &mut bodies, 2, &mut out);
    assert_eq!(bodies.act(1, Act::Eat { hand: 0 }, &mut sim), None);
    assert_eq!(bodies.act(2, Act::Hug { partner: 3 }, &mut sim), None);
    run(&mut sim, &mut bodies, 30, &mut out); // one bite in the mouth
    assert!(matches!(&bodies.list[0].mode, Mode::Eat(e) if e.mouth_mass > 0));
    dig(&mut sim, 4..7, 4..7, 0..4);
    dig(&mut sim, 14..17, 4..7, 0..4);
    dig(&mut sim, 24..27, 11..14, 0..4);
    run(&mut sim, &mut bodies, 60, &mut out);
    eprintln!("{out:?}");
    let got = |id: u64| out.iter().filter(|o| o.1 == id).map(|o| o.2.clone()).collect::<Vec<_>>();
    let e = got(1);
    assert_eq!(e[0], Outcome::Interrupted);
    assert!(matches!(e[1], Outcome::Ate { mass: 8_000_000, .. }), "{e:?}");
    assert!(matches!(e[2], Outcome::Fell { drop: 400_000, .. }), "{e:?}");
    assert!(bodies.list[0].hands[0].is_some(), "the food fell with it");
    // (Less what has been digested since.)
    assert!((7_900_000..=8_000_000).contains(&bodies.list[0].stomach_mass), "the bite in its mouth swallowed: {}", bodies.list[0].stomach_mass);
    assert!(matches!(got(2)[0], Outcome::Fell { drop: 400_000, .. }), "{:?}", got(2));
    assert_eq!(got(3), vec![Outcome::Interrupted]);
    assert!(matches!(got(4)[0], Outcome::Fell { drop: 400_000, .. }), "{:?}", got(4));
    for b in &bodies.list { assert!(matches!(b.mode, Mode::Lie { .. } | Mode::Stand), "{:?}", b.mode) }
    assert_eq!(bodies.list[2].pos[2], 4 * DM, "the partner still stands on the ground");
}

/// The ground goes from under a carrier with a body on its shoulders: both
/// fall and land, let go of each other.
#[test]
fn a_carrier_and_its_load_fall_together_when_the_ground_goes() {
    let mut w = flat(24, 12, 30);
    bond_all(&mut w, natural_bonds);
    let mut sim = Sim::new(w, Sky::NIGHT);
    let mut bodies = Bodies::default();
    bodies.add(Body::new(1, Build::PERSON, 70 * KG, [10 * DM + 50_000, 6 * DM + 50_000, 4 * DM], STORE));
    bodies.add(Body::new(2, Build::PERSON, 60 * KG, [11 * DM, 6 * DM + 50_000, 4 * DM], STORE));
    let mut out = Vec::new();
    run(&mut sim, &mut bodies, 2, &mut out);
    assert_eq!(bodies.act(1, Act::Carry { partner: 2 }, &mut sim), None);
    run(&mut sim, &mut bodies, 25, &mut out);
    assert!(out.iter().any(|o| matches!(o.2, Outcome::Lifted { .. })));
    dig(&mut sim, 9..12, 5..8, 0..4);
    run(&mut sim, &mut bodies, 60, &mut out);
    eprintln!("{out:?}");
    for id in [1, 2] { assert!(out.iter().any(|o| o.1 == id && matches!(o.2, Outcome::Fell { .. })), "{id}: {out:?}") }
    for b in &bodies.list { assert!(!matches!(b.mode, Mode::Joint(_)), "{:?}", b.mode) }
}

// ── 6. Outcomes ───────────────────────────────────────────────────────────

/// `Stand` answers `Stopped`; a walk or an eat replaced by a new act ends
/// `Interrupted` (an eat with what it ate so far, the bite in its mouth
/// swallowed); a full stomach refuses to eat.
#[test]
fn every_act_ends_in_an_outcome() {
    let mut w = flat(32, 12, 30);
    bond_all(&mut w, natural_bonds);
    let mut sim = Sim::new(w, Sky::NIGHT);
    let mut bodies = Bodies::default();
    let mut b = Body::new(1, Build::PERSON, 70 * KG, [5 * DM + 50_000, 6 * DM + 50_000, 4 * DM], STORE);
    b.hands[1] = Some(Held { substance: LEAVES, solid: [50_000_000, 0, 0], water: 0, energy: 0 });
    b.start_energy = b.energy();
    b.start_mass = b.mass();
    bodies.add(b);
    let mut out = Vec::new();
    run(&mut sim, &mut bodies, 1, &mut out);
    assert_eq!(bodies.act(1, Act::Stand, &mut sim), Some(Outcome::Stopped));
    bodies.act(1, Act::WalkTo { goal: [25 * DM, 6 * DM], speed: mm_s(1_400) }, &mut sim);
    run(&mut sim, &mut bodies, 5, &mut out);
    bodies.act(1, Act::WalkTo { goal: [5 * DM, 6 * DM], speed: mm_s(1_400) }, &mut sim);
    run(&mut sim, &mut bodies, 1, &mut out);
    assert_eq!(out.last().unwrap().2, Outcome::Interrupted);
    // (Changed 24 Dec 2026: he used to stop dead and answer `Stopped` at once.)
    // At a walk he brakes first: `Interrupted` at once, `Stopped` once he has, and
    // nothing else.
    assert_eq!(bodies.act(1, Act::Stand, &mut sim), None);
    let n = out.len();
    run(&mut sim, &mut bodies, 1, &mut out);
    assert_eq!(out.last().unwrap().2, Outcome::Interrupted);
    run(&mut sim, &mut bodies, 10, &mut out);
    assert_eq!(out[n..].iter().map(|o| o.2.clone()).collect::<Vec<_>>(), [Outcome::Interrupted, Outcome::Stopped]);
    assert_eq!(bodies.act(1, Act::Eat { hand: 1 }, &mut sim), None);
    run(&mut sim, &mut bodies, 30, &mut out);
    let e = match &bodies.list[0].mode { Mode::Eat(e) => e.clone(), m => panic!("{m:?}") };
    assert!(fv_body::eat::chewing(&e) && e.mouth_mass == 8_000_000);
    assert_eq!(bodies.act(1, Act::Take { cell: common::cell_of_dm([6, 6, 3]), hand: 0 }, &mut sim), Some(Outcome::Refused), "busy eating");
    assert_eq!(bodies.act(1, Act::Stand, &mut sim), Some(Outcome::Stopped));
    let n = out.len();
    run(&mut sim, &mut bodies, 1, &mut out);
    assert_eq!(out[n..].iter().map(|o| o.2.clone()).collect::<Vec<_>>(), vec![Outcome::Interrupted, Outcome::Ate { mass: 8_000_000, energy: e.energy }]);
    assert_eq!(bodies.list[0].stomach_mass, 8_000_000);
    // A full stomach.
    bodies.list[0].stomach_mass += fv_body::eat::STOMACH_MAX;
    bodies.list[0].start_mass += fv_body::eat::STOMACH_MAX;
    assert_eq!(bodies.act(1, Act::Eat { hand: 1 }, &mut sim), Some(Outcome::Refused));
}

// ── 7. Loads ──────────────────────────────────────────────────────────────

/// A person standing at an edge with one foot over the drop puts its
/// weight only on solid cells; walking, only the stance feet bear it.
#[test]
fn loads_go_only_on_solid_cells_and_the_stance_foot() {
    let mut w = flat(24, 12, 30);
    let s = stone(&w);
    for z in 4..10 { for y in 0..12 { for x in 0..10 { common::set(&mut w, x, y, z, s) } } }
    bond_all(&mut w, natural_bonds);
    let mut sim = Sim::new(w, Sky::NIGHT);
    let mut bodies = Bodies::default();
    // Facing +y: the feet are 100 µm either side in x, across x = 10 cells.
    let mut b = Body::new(1, Build::PERSON, 70 * KG, [10 * DM - 50, 6 * DM + 50_000, 10 * DM], STORE);
    b.facing = [0, 1000];
    bodies.add(b);
    bodies.add(Body::new(2, Build::PERSON, 70 * KG, [12 * DM, 2 * DM, 4 * DM], STORE));
    bodies.act(2, Act::WalkTo { goal: [22 * DM, 2 * DM], speed: mm_s(1_400) }, &mut sim);
    let mut out = Vec::new();
    for _ in 0..40 {
        run(&mut sim, &mut bodies, 1, &mut out);
        for (c, _) in &bodies.loads { assert!(fv_body::ground::solid(&sim.world, *c), "load on {c:?}") }
        let walker: Vec<_> = bodies.loads.iter().filter(|l| l.0[2] == cells(4) - 1).collect();
        // Walking: only feet in stance bear it (one, or two in double
        // support; lib.rs `loads`).
        // Each of them on the cells its sole covers.
        if bodies.list[1].mode != Mode::Stand {
            let b = &bodies.list[1];
            let on: Vec<Vec<[i64; 3]>> = b.plants().map(|p| fv_body::sole_cells(b, &sim.world, p).into_iter().map(|c| c.0).collect::<Vec<_>>()).filter(|s| s.iter().all(|c| walker.iter().any(|l| l.0 == *c))).collect();
            assert!((1..=2).contains(&on.len()) && walker.iter().all(|l| on.iter().any(|s| s.contains(&l.0))), "stance feet: {walker:?} on {on:?}")
        }
    }
    assert_eq!(bodies.list[0].feet.iter().flatten().count(), 1, "one foot over the drop");
    let total: i64 = bodies.loads.iter().map(|l| l.1).sum();
    assert_eq!(total, bodies.list[0].weight_un() + bodies.list[1].weight_un());
}

// ── 10. Integer square roots ──────────────────────────────────────────────

/// The old float-seeded root, as a reference.
fn float_isqrt(n: i128) -> i128 {
    if n <= 0 { return 0 }
    let mut x = (n as f64).sqrt() as i128;
    while x * x > n { x -= 1 }
    while (x + 1) * (x + 1) <= n { x += 1 }
    x
}

#[test]
fn integer_square_roots_match_the_float_ones_exactly() {
    let mut s: u64 = 0x9e37_79b9_7f4a_7c15;
    let mut next = || { s ^= s << 13; s ^= s >> 7; s ^= s << 17; s };
    let mut cases: Vec<i128> = vec![-5, 0, 1, 2, 3, 4, 15, 16, 17, 24, 25, 26, (1 << 62) - 1, 1 << 62, (1 << 62) + 1, (1 << 64) - 1, 1 << 64, i64::MAX as i128, i128::MAX / 4];
    for k in 1..62i128 { let r = 1i128 << k; cases.extend([r * r - 1, r * r, r * r + 1]); let r = (3i128 << k) / 2; cases.extend([r * r - 1, r * r]) }
    for _ in 0..200_000 {
        let bits = 1 + (next() % 125) as u32;
        let wide = ((next() as u128) << 64) | next() as u128;
        cases.push((wide >> (128 - bits)) as i128);
    }
    for n in cases {
        let r = isqrt(n);
        assert_eq!(r, float_isqrt(n), "√{n}");
        if n > 0 { assert!(r * r <= n && (r + 1) * (r + 1) > n, "√{n} = {r}") }
        if (0..1 << 62).contains(&n) { assert_eq!(fv_body::walk::sqrt_floor(n), r) }
    }
}

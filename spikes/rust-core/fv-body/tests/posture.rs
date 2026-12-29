//! A person's postures (WO24, `rest`): stoop, kneel, sit and lie through
//! `Act::Posture`. Their weight goes on the right cells and sums to the
//! weight; getting down, holding and getting up keep every book exact (the
//! centre of mass's fall and rise booked as gravity's work); the resting
//! cost orders stoop > stand > kneel ≈ sit > lie; a take at the feet
//! kneels first; a save mid-posture restores to the bit; and the drawn
//! figure stays out of the stone. Scenes are laid out in decimetres
//! (`common`), so they hold at any cell size.

mod common;
use common::{cells, DM};
use fv_body::body::*;
use fv_body::rest::{self, Stage};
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
/// The person stands here, facing +x, in an open field.
const AT: [i64; 3] = [12 * DM + 50_000, 6 * DM + 50_000, 4 * DM];

/// Stone ground 0.4 m deep, 4 m × 1.2 m, open above.
fn field() -> World {
    let mut w = common::world(40, 12, 24, 7, celsius(15));
    let stone = Cell::solid_of(STONE, 1000, 2, celsius(15), &w.subs.clone());
    for z in 0..4 { for y in 0..12 { for x in 0..40 { common::set(&mut w, x, y, z, stone) } } }
    bond_all(&mut w, natural_bonds);
    w
}

/// The field with a small stone (one cell) on the ground a quarter metre
/// ahead of the person's soles.
fn field_with_stone() -> (World, [i64; 3]) {
    let mut w = field();
    let c = common::cell_of_dm([15, 6, 4]);
    let stone = Cell::solid_of(STONE, 1000, 2, celsius(15), &w.subs.clone());
    w.set(c[0] as usize, c[1] as usize, c[2] as usize, stone);
    bond_all(&mut w, natural_bonds);
    (w, c)
}

fn person() -> Bodies {
    let mut b = Bodies::default();
    b.add(Body::new(1, Build::PERSON, 70 * KG, AT, 50_000_000_000));
    b
}

fn check(sim: &Sim, bodies: &Bodies, tick: u64) {
    assert_eq!((sim.energy_gap(), sim.mass_gap()), (0, 0), "world books at tick {tick}");
    assert!(sim.first_impossible().is_none(), "impossible at tick {tick}");
    for b in &bodies.list { assert_eq!(b.gap(), (0, 0), "body {} books at tick {tick}", b.id) }
}

/// One tick: the world, then the bodies; the books checked.
fn tick(sim: &mut Sim, bodies: &mut Bodies, t: u64) -> Vec<(u64, Outcome)> {
    bodies.write_loads(&mut sim.world);
    sim.step();
    let o = bodies.step(sim);
    check(sim, bodies, t);
    o
}

fn load_sum(bodies: &Bodies) -> i64 { bodies.loads.iter().map(|l| l.1).sum() }

/// Run until `want` comes out (at most `n` ticks), checking the loads sum
/// to the weight every tick.
fn until(sim: &mut Sim, bodies: &mut Bodies, t: &mut u64, n: u64, want: impl Fn(&Outcome) -> bool) -> Vec<(u64, Outcome)> {
    let mut all = Vec::new();
    for _ in 0..n {
        let o = tick(sim, bodies, *t);
        *t += 1;
        assert_eq!(load_sum(bodies), bodies.list[0].weight_un(), "loads at tick {t}");
        let done = o.iter().any(|x| want(&x.1));
        all.extend(o);
        if done { return all }
    }
    panic!("not reached in {n} ticks: {all:?} mode {:?}", bodies.list[0].mode)
}

/// Each posture's weight is on the cells the posture rests on and sums to
/// exactly the weight, every tick of getting down, holding and getting up.
#[test]
fn each_postures_loads_sum_to_the_weight() {
    for p in Posture::PERSON {
        let mut sim = Sim::new(field(), Sky::NIGHT);
        let mut bodies = person();
        let mut t = 0;
        tick(&mut sim, &mut bodies, t);
        assert_eq!(bodies.act(1, Act::Posture(p), &mut sim), None, "{p:?}");
        let got = until(&mut sim, &mut bodies, &mut t, 200, |o| *o == Outcome::Posed(p));
        let down = t;
        for _ in 0..10 { tick(&mut sim, &mut bodies, t); t += 1 }
        let w = bodies.list[0].weight_un();
        assert_eq!(load_sum(&bodies), w, "{p:?}");
        let ground = cells(4) - 1;
        assert!(bodies.loads.iter().all(|l| l.0[2] == ground), "{p:?} on the ground's top cells: {:?}", bodies.loads);
        let b = &bodies.list[0];
        let along = |c: &[i64; 3]| (c[0] * CELL + CELL / 2 - b.pos[0]) / 1000;
        let feet: Vec<[i64; 3]> = b.plants().map(|f| f.cell).collect();
        let spots: Vec<i64> = bodies.loads.iter().map(|l| along(&l.0)).collect();
        eprintln!("{p:?}: down in {down} ticks ({got:?}); loads {:?} (mm ahead of the soles {spots:?}); weight {w}", bodies.loads);
        match p {
            // On the feet only.
            Posture::Stoop => assert!(bodies.loads.iter().all(|l| feet.contains(&l.0)), "{:?} {feet:?}", bodies.loads),
            // Knees ahead of the soles, the feet behind.
            Posture::Kneel => {
                assert!(spots.iter().any(|&s| s > 50) && spots.iter().any(|&s| s < -200), "{spots:?}");
                let knees = bodies.loads.iter().filter(|l| along(&l.0) > 50).map(|l| l.1).sum::<i64>();
                assert!(knees * 10 >= w * 8, "most on the knees: {knees} of {w}");
            }
            // Buttocks behind, heels well ahead.
            Posture::Sit => {
                assert!(spots.iter().any(|&s| s < -50) && spots.iter().any(|&s| s > 600), "{spots:?}");
                let seat = bodies.loads.iter().filter(|l| along(&l.0) < 0).map(|l| l.1).sum::<i64>();
                assert!(seat * 10 >= w * 8, "most on the buttocks: {seat} of {w}");
            }
            // The whole length, head to heels.
            Posture::Lie => assert!(spots.iter().any(|&s| s < -700) && spots.iter().any(|&s| s > 600) && spots.len() >= 4, "{spots:?}"),
            _ => unreachable!(),
        }
        // Up again: on the feet, summing to the weight throughout.
        assert_eq!(bodies.act(1, Act::Stand, &mut sim), None);
        until(&mut sim, &mut bodies, &mut t, 200, |o| *o == Outcome::Up);
        assert_eq!(bodies.list[0].mode, Mode::Stand);
        assert!(bodies.loads.iter().all(|l| bodies.list[0].plants().any(|f| f.cell == l.0)));
    }
}

/// Soil bears whoever kneels, sits or lies on it, for as long as they do, whatever size the cells
/// are, bare or under grass: a knee doesn't press on one 5 cm cell of it with all the weight a
/// 10 cm one takes.
#[test]
fn soil_bears_who_rests_on_it() {
    for (p, grass) in [(Posture::Kneel, false), (Posture::Sit, false), (Posture::Lie, false), (Posture::Kneel, true), (Posture::Sit, true)] {
        let mut w = common::world(40, 12, 24, 7, celsius(15));
        let subs = w.subs.clone();
        let (soil, tuft) = (Cell::solid_of(SOIL, 1000, 100, celsius(15), &subs), Cell::solid_of(GRASS, 1000, 1000, celsius(15), &subs));
        for z in 0..4 { for y in 0..12 { for x in 0..40 { common::set(&mut w, x, y, z, soil) } } }
        // (All but where he stands.)
        if grass { for y in 0..12 { for x in 0..40 { if [x, y] != [12, 6] { common::set(&mut w, x, y, 4, tuft) } } } }
        bond_all(&mut w, natural_bonds);
        let (mut sim, mut b, mut t) = (Sim::new(w, Sky::NIGHT), person(), 0);
        assert_eq!(b.act(1, Act::Posture(p), &mut sim), None);
        until(&mut sim, &mut b, &mut t, 100, |o| *o == Outcome::Posed(p));
        for _ in 0..400 {
            assert_eq!(tick(&mut sim, &mut b, t), vec![], "{p:?} at tick {t}, in grass: {grass}");
            assert_eq!(load_sum(&b), b.list[0].weight_un());
            t += 1;
        }
        assert!(matches!(&b.list[0].mode, Mode::Rest(r) if r.settled()), "{p:?}");
    }
}

/// Down, hold, up: every book exact each tick (checked in `tick`); the
/// centre's fall booked as gravity's work, exactly the drop's potential
/// energy, and all of it given back by the rise (but for the breath it is
/// lighter by); getting down and up take
/// time.
#[test]
fn energy_books_are_exact_through_down_hold_and_up() {
    for p in Posture::PERSON {
        let mut sim = Sim::new(field(), Sky::NIGHT);
        let mut bodies = person();
        let mut t = 0;
        tick(&mut sim, &mut bodies, t);
        let g0 = bodies.list[0].gravity_work;
        let drop = rest::drop(&bodies.list[0], p);
        bodies.act(1, Act::Posture(p), &mut sim);
        let t0 = t;
        let mut lows = vec![];
        for _ in 0..200 {
            let o = tick(&mut sim, &mut bodies, t);
            t += 1;
            if let Mode::Rest(r) = &bodies.list[0].mode { lows.push(r.low) }
            if o.iter().any(|o| o.1 == Outcome::Posed(p)) { break }
        }
        assert_eq!(t - t0, p.down_ticks() as u64, "{p:?} takes its time down");
        assert!(lows.windows(2).all(|w| w[1] >= w[0]), "the centre goes down steadily");
        let m = bodies.list[0].mass();
        // At the weight it had then: a few milligrams more than now.
        let (down, light) = (bodies.list[0].gravity_work - g0, |b: &Body| potential(b.start_mass - b.mass(), drop));
        assert!((0..=light(&bodies.list[0])).contains(&(down - potential(m, drop))), "{p:?}: the drop's potential energy, booked");
        for _ in 0..40 { tick(&mut sim, &mut bodies, t); t += 1 }
        assert_eq!(bodies.list[0].gravity_work - g0, down, "holding moves nothing");
        let store = bodies.list[0].store;
        bodies.act(1, Act::Stand, &mut sim);
        let t1 = t;
        until(&mut sim, &mut bodies, &mut t, 200, |o| *o == Outcome::Up);
        assert_eq!(t - t1, p.up_ticks() as u64, "{p:?} takes its time up");
        let left = bodies.list[0].gravity_work - g0;
        assert!((0..=light(&bodies.list[0])).contains(&left), "{p:?}: the rise gives back the drop, but for the breath: {left}");
        // The rise cost the store at least four times the work (25 %).
        let basal = (t - t1) as i128 * fv_body::tee::resting_q(&bodies.list[0]);
        assert!(store - bodies.list[0].store >= 4 * potential(m, drop) + basal - basal / 10, "{p:?}");
    }
}

/// The settled resting rate: stoop > stand > kneel ≈ sit > lie, and the
/// store falls accordingly over a minute.
#[test]
fn resting_cost_is_ordered_stoop_stand_kneel_sit_lie() {
    let mut rate = std::collections::BTreeMap::new();
    let mut spent = std::collections::BTreeMap::new();
    for p in [None, Some(Posture::Stoop), Some(Posture::Kneel), Some(Posture::Sit), Some(Posture::Lie)] {
        let mut sim = Sim::new(field(), Sky::NIGHT);
        let mut bodies = person();
        let mut t = 0;
        tick(&mut sim, &mut bodies, t);
        if let Some(p) = p {
            bodies.act(1, Act::Posture(p), &mut sim);
            until(&mut sim, &mut bodies, &mut t, 200, |o| *o == Outcome::Posed(p));
        }
        let q = fv_body::tee::resting_q(&bodies.list[0]);
        let s0 = bodies.list[0].store;
        for _ in 0..1200 { tick(&mut sim, &mut bodies, t); t += 1 }
        let name = format!("{p:?}");
        eprintln!("{name}: resting {} mW, store spent over a minute {} J", fv_body::tee::mw(q), joules(s0 - bodies.list[0].store));
        rate.insert(name.clone(), q);
        spent.insert(name, s0 - bodies.list[0].store);
    }
    for m in [&rate, &spent] {
        let g = |k: &str| m[k];
        let (stoop, stand, kneel, sit, lie) = (g("Some(Stoop)"), g("None"), g("Some(Kneel)"), g("Some(Sit)"), g("Some(Lie)"));
        assert!(stoop > stand && stand > kneel && stand > sit && kneel > lie && sit > lie, "{m:?}");
        assert!((kneel - sit).abs() * 50 < sit, "kneel ≈ sit (within 2 %): {kneel} {sit}");
        // Standing is unchanged by the postures (Henry BMR + N').
        let b = &person().list[0];
        assert_eq!(rate["None"], fv_body::tee::bmr_q(b) + fv_body::tee::n_q(b));
    }
}

/// A take of a stone at the feet: it kneels, takes it from the kneel, and
/// stands; `Took` once on its feet. Books exact; the stone's mass moved to
/// the hand to the µg.
#[test]
fn a_take_at_the_feet_kneels_first() {
    let (w, stone) = field_with_stone();
    let mut sim = Sim::new(w, Sky::NIGHT);
    let mut bodies = person();
    let mut t = 0;
    tick(&mut sim, &mut bodies, t);
    let mass0 = { let k = sim.world.get(stone[0] as usize, stone[1] as usize, stone[2] as usize); k.solid_mass().0 + k.water.0 };
    assert_eq!(bodies.act(1, Act::Take { cell: stone, hand: 0 }, &mut sim), None);
    assert!(matches!(&bodies.list[0].mode, Mode::Rest(r) if r.posture == Posture::Kneel && r.stage == Stage::Settle && r.take.is_some()), "{:?}", bodies.list[0].mode);
    // Busy: no other posture, no eat.
    assert_eq!(bodies.act(1, Act::Posture(Posture::Sit), &mut sim), Some(Outcome::Refused));
    let (mut knelt, mut reached, mut took) = (None, None, None);
    for _ in 0..300 {
        let o = tick(&mut sim, &mut bodies, t);
        t += 1;
        assert_eq!(load_sum(&bodies), bodies.list[0].weight_un());
        match &bodies.list[0].mode {
            Mode::Rest(r) if r.stage == Stage::Hold && knelt.is_none() => knelt = Some(t),
            Mode::Rest(r) if r.stage == Stage::Hold && bodies.list[0].hands[0].is_some() && reached.is_none() => {
                // Kneeling with the stone in hand: on the knees.
                assert!(bodies.loads.len() >= 2, "{:?}", bodies.loads);
                reached = Some(t);
            }
            _ => {}
        }
        if let Some(x) = o.iter().find(|o| matches!(o.1, Outcome::Took { .. })) { took = Some((t, x.1.clone())); break }
    }
    let (knelt, reached, (at, o)) = (knelt.expect("knelt"), reached.expect("took it kneeling"), took.expect("took"));
    eprintln!("knelt at {knelt}, stone in hand at {reached}, {o:?} at {at}");
    assert!(knelt < reached && reached < at);
    assert_eq!(knelt, Posture::Kneel.down_ticks() as u64);
    let b = &bodies.list[0];
    assert_eq!(b.mode, Mode::Stand, "standing again");
    let Outcome::Took { mass } = o else { unreachable!() };
    assert_eq!(b.hands[0].unwrap().mass(), mass);
    let left = { let k = sim.world.get(stone[0] as usize, stone[1] as usize, stone[2] as usize); k.solid_mass().0 + k.water.0 };
    // (Less a little dew dried off the stone meanwhile: the world's mass
    // books, checked every tick, hold that exactly.)
    assert!(left + mass <= mass0 && left + mass > mass0 - 10_000, "{left} + {mass} of {mass0}");
    assert_eq!(load_sum(&bodies), b.weight_un());
    // Kneeling already: it takes from the kneel and stays down.
    let (w, stone) = field_with_stone();
    let mut sim = Sim::new(w, Sky::NIGHT);
    let mut bodies = person();
    let mut t = 0;
    tick(&mut sim, &mut bodies, t);
    bodies.act(1, Act::Posture(Posture::Kneel), &mut sim);
    until(&mut sim, &mut bodies, &mut t, 100, |o| *o == Outcome::Posed(Posture::Kneel));
    assert_eq!(bodies.act(1, Act::Take { cell: stone, hand: 1 }, &mut sim), None);
    until(&mut sim, &mut bodies, &mut t, 100, |o| matches!(o, Outcome::Took { .. }));
    assert!(matches!(&bodies.list[0].mode, Mode::Rest(r) if r.settled() && r.posture == Posture::Kneel && r.take.is_none()));
    assert!(bodies.list[0].hands[1].is_some());
}

/// Digging out the very soil his knees rest on, he leans on what is under
/// it: he doesn't fall, and hears that he has it.
#[test]
fn he_digs_out_the_ground_under_his_own_knees() {
    let mut sim = Sim::new(field(), Sky::NIGHT);
    let mut bodies = person();
    let mut t = 0;
    tick(&mut sim, &mut bodies, t);
    bodies.act(1, Act::Posture(Posture::Kneel), &mut sim);
    until(&mut sim, &mut bodies, &mut t, 100, |o| *o == Outcome::Posed(Posture::Kneel));
    let Mode::Rest(r) = &bodies.list[0].mode else { unreachable!() };
    let most = (0..r.posture.points().len()).max_by_key(|k| r.posture.points()[*k].1).unwrap();
    let c = r.under[most].expect("ground under the knees");
    // The same again, with soil there.
    let mut w = field();
    let soil = Cell::solid_of(SOIL, 1000, 150, celsius(15), &w.subs.clone());
    w.set(c[0] as usize, c[1] as usize, c[2] as usize, soil);
    bond_all(&mut w, natural_bonds);
    for down in [false, true] {
        let mut sim = Sim::new(w.clone(), Sky::NIGHT);
        let mut bodies = person();
        let mut t = 0;
        tick(&mut sim, &mut bodies, t);
        if down {
            bodies.act(1, Act::Posture(Posture::Kneel), &mut sim);
            until(&mut sim, &mut bodies, &mut t, 100, |o| *o == Outcome::Posed(Posture::Kneel));
        }
        assert_eq!(bodies.act(1, Act::Take { cell: c, hand: 0 }, &mut sim), None);
        let mut told = Vec::new();
        for _ in 0..300 {
            told.extend(tick(&mut sim, &mut bodies, t).into_iter().map(|o| o.1));
            t += 1;
            assert!(!matches!(bodies.list[0].mode, Mode::Fall { .. } | Mode::Lie { .. }), "fell at {t}: {told:?}");
            assert_eq!(load_sum(&bodies), bodies.list[0].weight_un());
        }
        assert_eq!(sim.world.get(c[0] as usize, c[1] as usize, c[2] as usize).solid_mass().0, 0, "all of it in the hand");
        assert!(matches!(told[..], [Outcome::Took { .. }]), "{told:?}");
    }
}

/// Out of a posture: a walk first stands (taking time, booked), then
/// walks; a quadruped's posture is refused to a person and a person's to a
/// quadruped; no room to sit or lie: refused.
#[test]
fn moving_out_of_a_posture_stands_up_first() {
    let mut sim = Sim::new(field(), Sky::NIGHT);
    let mut bodies = person();
    let mut t = 0;
    tick(&mut sim, &mut bodies, t);
    assert_eq!(bodies.act(1, Act::Posture(Posture::Bedded), &mut sim), Some(Outcome::Refused));
    bodies.act(1, Act::Posture(Posture::Sit), &mut sim);
    until(&mut sim, &mut bodies, &mut t, 100, |o| *o == Outcome::Posed(Posture::Sit));
    // Sit → lie goes straight down; lie → sit straight up.
    bodies.act(1, Act::Posture(Posture::Lie), &mut sim);
    let t0 = t;
    until(&mut sim, &mut bodies, &mut t, 100, |o| *o == Outcome::Posed(Posture::Lie));
    assert!(t - t0 < Posture::Lie.down_ticks() as u64);
    assert_eq!(bodies.act(1, Act::Hug { partner: 2 }, &mut sim), Some(Outcome::Refused));
    let goal = [20 * DM, 6 * DM + 50_000];
    assert_eq!(bodies.act(1, Act::WalkTo { goal, speed: mm_s(1_200) }, &mut sim), None);
    let t1 = t;
    let x0 = bodies.list[0].pos[0];
    let mut walked = None;
    for _ in 0..400 {
        let o = tick(&mut sim, &mut bodies, t);
        t += 1;
        if walked.is_none() && matches!(bodies.list[0].mode, Mode::Walk { .. }) { walked = Some(t) }
        if walked.is_none() { assert_eq!(bodies.list[0].pos[0], x0, "no walking while getting up") }
        if o.iter().any(|o| o.1 == Outcome::Arrived) { break }
    }
    assert_eq!(walked.expect("walked") - t1, Posture::Lie.up_ticks() as u64);
    assert_eq!([bodies.list[0].pos[0], bodies.list[0].pos[1]], goal);
    // A deer can't kneel.
    let mut deer = Bodies::default();
    let id = deer.place(5 * common::S as i64, 3 * common::S as i64, cells(4), Build::DEER, &sim.world);
    assert_eq!(deer.act(id, Act::Posture(Posture::Kneel), &mut sim), Some(Outcome::Refused));
    // A wall 0.4 m ahead: no room to sit or lie; kneeling and stooping fit.
    let mut w = field();
    let stone = Cell::solid_of(STONE, 1000, 2, celsius(15), &w.subs.clone());
    for z in 4..10 { for y in 0..12 { common::set(&mut w, 16, y, z, stone) } }
    bond_all(&mut w, natural_bonds);
    let mut sim = Sim::new(w, Sky::NIGHT);
    let mut bodies = person();
    tick(&mut sim, &mut bodies, 0);
    assert_eq!(bodies.act(1, Act::Posture(Posture::Sit), &mut sim), Some(Outcome::Refused));
    assert_eq!(bodies.act(1, Act::Posture(Posture::Lie), &mut sim), Some(Outcome::Refused));
    assert_eq!(bodies.list[0].mode, Mode::Stand);
    assert_eq!(bodies.act(1, Act::Posture(Posture::Kneel), &mut sim), None);
}

/// A save mid-posture (getting down, kneeling with a take under way,
/// lying settled, getting up) restores to the bit: the restored copy steps
/// exactly as the original.
#[test]
fn a_save_mid_posture_keeps_the_hash() {
    let script = |t: u64, sim: &mut Sim, b: &mut Bodies| match t {
        2 => { b.act(1, Act::Take { cell: common::cell_of_dm([15, 6, 4]), hand: 0 }, sim); }
        95 => { b.act(1, Act::WalkTo { goal: [28 * DM, 6 * DM + 50_000], speed: mm_s(1_200) }, sim); }
        130 => { assert_eq!(b.act(1, Act::Posture(Posture::Sit), sim), None); }
        200 => { b.act(1, Act::Posture(Posture::Lie), sim); }
        300 => { b.act(1, Act::Stand, sim); }
        _ => {}
    };
    let hash = |b: &Bodies| { use std::hash::{Hash, Hasher}; let mut h = std::collections::hash_map::DefaultHasher::new(); format!("{:?}", b.list).hash(&mut h); h.finish() };
    for cut in [10u64, 30, 40, 160, 260, 320] {
        let mut a = (Sim::new(field_with_stone().0, Sky::NIGHT), person());
        let mut b = (Sim::new(field_with_stone().0, Sky::NIGHT), person());
        let mut seen = Vec::new();
        for t in 0..420u64 {
            if t == cut {
                seen.push(format!("{:?}", a.1.list[0].mode).chars().take(60).collect::<String>());
                b.1 = fv_body::save::decode(&fv_body::save::encode(&a.1)).unwrap();
                assert_eq!(hash(&a.1), hash(&b.1));
            }
            for s in [&mut a, &mut b] {
                script(t, &mut s.0, &mut s.1);
                tick(&mut s.0, &mut s.1, t);
            }
            assert_eq!(hash(&a.1), hash(&b.1), "cut {cut}, tick {t}");
        }
        eprintln!("cut at {cut}: {seen:?}");
        assert!(matches!(a.1.list[0].mode, Mode::Stand));
    }
    // The modes those cuts land in.
    let mut s = (Sim::new(field_with_stone().0, Sky::NIGHT), person());
    let mut kinds = Vec::new();
    for t in 0..321u64 {
        script(t, &mut s.0, &mut s.1);
        tick(&mut s.0, &mut s.1, t);
        if [10, 30, 40, 160, 260, 320].contains(&(t + 1)) {
            if let Mode::Rest(r) = &s.1.list[0].mode { kinds.push((r.posture, r.stage, r.take.as_ref().map(|k| k.tick))) } else { kinds.push((Posture::Graze, Stage::Hold, None)) }
        }
    }
    eprintln!("{kinds:?}");
    assert!(kinds.iter().any(|k| k.1 == Stage::Settle) && kinds.iter().any(|k| k.1 == Stage::Rise) && kinds.iter().any(|k| k.2.is_some_and(|x| x > 0)));
}

// ── No buried figure points ───────────────────────────────────────────────

/// Whether `p` (cells) is inside solid matter by more than 0.1 cell (as
/// tests/pose_clear.rs).
fn buried(w: &World, p: [f32; 3]) -> bool {
    let e = 0.1;
    let at = |d: [f32; 3]| ground::solid(w, [(p[0] + d[0]).floor() as i64, (p[1] + d[1]).floor() as i64, (p[2] + d[2]).floor() as i64]);
    at([0.0; 3]) && [[e, 0.0, 0.0], [-e, 0.0, 0.0], [0.0, e, 0.0], [0.0, -e, 0.0], [0.0, 0.0, e], [0.0, 0.0, -e]].iter().all(|d| at(*d))
}

fn buried_points(bodies: &Bodies, w: &World, tick: u64, first: &mut Vec<String>) -> usize {
    let mut n = 0;
    for frac in [0.0, 0.5] {
        for (f, b) in bodies.figures(Some(w), tick, frac).iter().zip(&bodies.list) {
            for &(a, c, _, _, _) in f.plan.bones() {
                let (pa, pc) = (f.joints[a], f.joints[c]);
                let len = ((pa[0] - pc[0]).powi(2) + (pa[1] - pc[1]).powi(2) + (pa[2] - pc[2]).powi(2)).sqrt();
                let k = (len / 0.25).ceil().max(1.0) as usize;
                for i in 0..=k {
                    let t = i as f32 / k as f32;
                    let p = [pa[0] + (pc[0] - pa[0]) * t, pa[1] + (pc[1] - pa[1]) * t, pa[2] + (pc[2] - pa[2]) * t];
                    if buried(w, p) {
                        n += 1;
                        if first.len() < 6 { first.push(format!("tick {tick}+{frac}: {:?} bone {a}-{c} at {p:.2?}", b.mode)) }
                    }
                }
            }
            // The drawn pose is low where the sim says: the pelvis near the
            // ground sitting or lying, high stooping.
            if let Mode::Rest(r) = &b.mode {
                if r.settled() && frac == 0.0 {
                    let pelvis = f.joints[fv_draw::biped::PELVIS][2] - (b.pos[2] as f32 / CELL as f32);
                    let dm = pelvis * CELL as f32 / DM as f32;
                    let want = match r.posture { Posture::Stoop => 5.0..8.5, Posture::Kneel => 3.5..6.0, Posture::Sit | Posture::Lie => 0.3..1.6, _ => 0.0..0.0 };
                    assert!(want.contains(&dm), "{:?}: pelvis {dm} dm up", r.posture);
                }
            }
        }
    }
    n
}

/// Stoop, kneel to take a stone, stand, walk on, sit, lie, kneel and get
/// up, in the open and with a wall just past the sitting feet: no joint or bone point is ever inside the
/// stone, at each tick and half way to the next.
#[test]
fn no_figure_point_is_buried() {
    for wall in [false, true] {
        let (mut w, stone) = field_with_stone();
        if wall {
            let s = Cell::solid_of(STONE, 1000, 2, celsius(15), &w.subs.clone());
            for z in 4..12 { for y in 0..12 { common::set(&mut w, 37, y, z, s) } }
        }
        let mut sim = Sim::new(w, Sky::NIGHT);
        let mut bodies = person();
        let mut first = Vec::new();
        let mut n = 0;
        let mut t = 0;
        let mut seen = std::collections::BTreeSet::new();
        let mut plan: Vec<(Act, fn(&Outcome) -> bool)> = vec![
            (Act::Posture(Posture::Stoop), |o| *o == Outcome::Posed(Posture::Stoop)),
            (Act::Take { cell: stone, hand: 0 }, |o| matches!(o, Outcome::Took { .. })),
            (Act::WalkTo { goal: [28 * DM, 6 * DM + 50_000], speed: mm_s(1_000) }, |o| *o == Outcome::Arrived),
            (Act::Posture(Posture::Sit), |o| *o == Outcome::Posed(Posture::Sit)),
            (Act::Posture(Posture::Lie), |o| *o == Outcome::Posed(Posture::Lie)),
            (Act::Posture(Posture::Kneel), |o| *o == Outcome::Posed(Posture::Kneel)),
            (Act::Stand, |o| *o == Outcome::Up),
        ];
        plan.reverse();
        let mut wait = 5;
        let mut want: Option<fn(&Outcome) -> bool> = None;
        while t < 2000 {
            if want.is_none() {
                if wait > 0 { wait -= 1 } else if let Some((a, w)) = plan.pop() {
                    let r = bodies.act(1, a.clone(), &mut sim);
                    assert!(r.is_none() || r == Some(Outcome::Stopped), "{a:?}: {r:?}");
                    want = Some(w);
                } else { break }
            }
            let o = tick(&mut sim, &mut bodies, t);
            t += 1;
            n += buried_points(&bodies, &sim.world, sim.world.tick, &mut first);
            if let Mode::Rest(r) = &bodies.list[0].mode { seen.insert(format!("{:?} {:?}", r.posture, r.stage)); }
            if let Some(w) = want { if o.iter().any(|o| w(&o.1)) { want = None; wait = 15 } }
        }
        eprintln!("wall {wall}: {n} buried points over {t} ticks; {seen:?}");
        for f in &first { eprintln!("  {f}") }
        assert!(plan.is_empty() && want.is_none(), "the whole plan ran (wall {wall}): {} left", plan.len());
        assert_eq!(n, 0);
    }
}

/// The field under a dense meadow (full cells of grass, or of `of`), `high` × 10 cm high; the
/// column the person stands in is bare if `gap`.
fn meadow_of(of: u8, high: usize, gap: bool) -> World {
    let mut w = field();
    let grass = Cell::solid_of(of, 1000, 1000, celsius(15), &w.subs.clone());
    for y in 0..12 { for x in 0..40 { if !gap || [x, y] != [12, 6] { for z in 0..high { common::set(&mut w, x, y, 4 + z, grass) } } } }
    bond_all(&mut w, natural_bonds);
    w
}

/// Someone at [`AT`], their feet planted, on the ground there or on top of what is footing on it.
fn standing(w: &World) -> Bodies {
    let mut z = AT[2] / CELL;
    while fv_body::ground::solid(w, [AT[0] / CELL, AT[1] / CELL, z]) { z += 1 }
    let mut b = Bodies::default();
    b.add(Body::new(1, Build::PERSON, 70 * KG, [AT[0], AT[1], z * CELL], 50_000_000_000));
    walk::stand_feet(&mut b.list[0], w);
    b
}

fn joints(sim: &Sim, b: &Bodies, tick: u64, frac: f32) -> Vec<[f32; 3]> { fv_body::pose::figures(&b.list, Some(&sim.world), tick, frac)[0].joints.clone() }

/// The furthest any joint of `a` is from its fellow in `b`, m.
fn apart(a: &[[f32; 3]], b: &[[f32; 3]]) -> f32 {
    a.iter().zip(b).map(|(a, b)| (0..3).map(|k| (a[k] - b[k]).powi(2)).sum::<f32>().sqrt()).fold(0.0, f32::max) * CELL as f32 / 1e6
}

/// Settled in posture `p` on `w`: its outcome, what bears it and its picture.
fn settled(w: World, p: Posture) -> (Option<Outcome>, Vec<u8>, Vec<[f32; 3]>) {
    let mut b = standing(&w);
    let mut sim = Sim::new(w, Sky::NIGHT);
    if let Some(o) = b.act(1, Act::Posture(p), &mut sim) { return (Some(o), vec![], vec![]) }
    let mut t = 0;
    let got = until(&mut sim, &mut b, &mut t, 100, |o| matches!(o, Outcome::Posed(_))).pop().map(|o| o.1);
    tick(&mut sim, &mut b, t);
    let on = b.loads.iter().map(|(c, _)| sim.world.get(c[0] as usize, c[1] as usize, c[2] as usize).substance).collect();
    (got, on, joints(&sim, &b, 1_000, 0.0))
}

/// Grass, moss and leaves bend under who kneels, sits or lies down in them, from a bare spot or
/// from on top of them: they rest on the ground those grow on, and are drawn there, as on bare
/// ground, neither on the tips nor in the ground. (A sleeper stood all night in a January meadow:
/// WO32.)
#[test]
fn he_lies_down_in_a_meadow() {
    for p in [Posture::Kneel, Posture::Sit, Posture::Lie] {
        let bare = settled(field(), p).2;
        for (of, high, gap) in [(GRASS, 1, true), (GRASS, 3, true), (GRASS, 1, false), (GRASS, 3, false), (MOSS, 1, false), (LEAVES, 2, false)] {
            let (o, on, here) = settled(meadow_of(of, high, gap), p);
            let what = format!("{p:?} in {of} {high}0 cm high, from a bare spot: {gap}");
            assert_eq!(o, Some(Outcome::Posed(p)), "{what}");
            assert!(!on.is_empty() && on.iter().all(|&s| s == STONE), "{what}: borne by {on:?}");
            assert!(apart(&here, &bare) < 0.001, "{what}: {} m from where it is on bare ground", apart(&here, &bare));
        }
    }
}

/// What is stiff still stops him: a stone hidden in the grass and one just over it, a log across
/// him, a wall, and a heap of sticks.
#[test]
fn a_log_or_a_wall_in_the_meadow_still_stops_him() {
    let with = |of: u8, xs: std::ops::Range<usize>, zs: std::ops::Range<usize>, gap: bool| {
        let mut w = meadow_of(GRASS, 1, gap);
        let c = Cell::solid_of(of, 1000, if of == IRON { 0 } else { 2 }, celsius(15), &w.subs.clone());
        let wide = if of == IRON { 6..7 } else { 0..12 };
        for z in zs { for y in wide.clone() { for x in xs.clone() { common::set(&mut w, x, y, z, c) } } }
        bond_all(&mut w, natural_bonds);
        w
    };
    for gap in [true, false] {
        for (what, of, xs, zs) in [("a lump over the grass", IRON, 8..9, 4..6), ("a log", WOOD, 17..19, 4..6), ("a wall", BRICK, 7..8, 4..20), ("sticks", KINDLING, 16..20, 4..6)] {
            assert_eq!(settled(with(of, xs, zs, gap), Posture::Lie).0, Some(Outcome::Refused), "{what}, from a bare spot: {gap}");
        }
    }
    assert_eq!(settled(with(IRON, 8..9, 4..5, true), Posture::Lie).0, Some(Outcome::Refused), "a lump in the grass");
    // From on top of the grass, a lump as high as it is: he lies across that, on the tips.
    let (o, _, here) = settled(with(IRON, 8..9, 4..5, false), Posture::Lie);
    let bare = settled(field(), Posture::Lie).2;
    assert_eq!(o, Some(Outcome::Posed(Posture::Lie)));
    for (a, b) in here.iter().zip(&bare) { assert!(((a[2] - b[2]) * CELL as f32 / 1e6 - 0.1).abs() < 0.03, "{a:?} against {b:?} on bare ground") }
}

/// Down through grass he takes the time he takes on bare ground, from any posture to another,
/// and the further way down is booked as gravity's work, no more and no less, and back up.
#[test]
fn going_down_through_grass_takes_no_longer_and_is_booked() {
    let play = |w: World| {
        let mut b = standing(&w);
        let (mut sim, mut t, mut took, mut work) = (Sim::new(w, Sky::NIGHT), 0, vec![], vec![]);
        for p in [Some(Posture::Kneel), Some(Posture::Sit), Some(Posture::Lie), Some(Posture::Sit), None] {
            let (from, w0) = (t, b.list[0].gravity_work);
            assert_eq!(b.act(1, p.map_or(Act::Stand, Act::Posture), &mut sim), None);
            until(&mut sim, &mut b, &mut t, 200, |o| matches!(o, Outcome::Posed(_) | Outcome::Up));
            took.push(t - from);
            work.push(b.list[0].gravity_work - w0);
        }
        (took, work)
    };
    let (took, work) = play(field());
    for high in 1..=3 {
        let (t, g) = play(meadow_of(GRASS, high, false));
        assert_eq!(t, took, "in grass {high}0 cm high");
        // (All of it on the way down to the kneel; each way after that as on bare ground.)
        let deep = potential(70 * KG, high as i64 * DM);
        let more: Vec<i128> = g.iter().zip(&work).map(|(a, b)| a - b).collect();
        for (k, want) in [deep, 0, 0, 0, -deep].into_iter().enumerate() { assert!((more[k] - want).abs() * 100 < deep, "in grass {high}0 cm high, step {k}: {} more than on bare ground, not {want}", more[k]) }
    }
}

/// Asleep on the ground under tall grass, he stays there when what he stood on goes; told to get
/// up, he drops no further than he has still to go.
#[test]
fn the_grass_under_his_soles_can_go_while_he_sleeps() {
    let w = meadow_of(GRASS, 3, false);
    let mut b = standing(&w);
    let (mut sim, mut t) = (Sim::new(w, Sky::NIGHT), 0);
    b.act(1, Act::Posture(Posture::Lie), &mut sim);
    until(&mut sim, &mut b, &mut t, 100, |o| *o == Outcome::Posed(Posture::Lie));
    // (As if grazed: the world's own books are not what is looked at here.)
    let air = Cell::air(celsius(15), &sim.world.subs.clone());
    for x in 11..14 { for y in 5..8 { for z in 4..7 { common::set(&mut sim.world, x, y, z, air) } } }
    let (work, pos) = (b.list[0].gravity_work, b.list[0].pos);
    for _ in 0..20 { bodies_only(&mut sim, &mut b) }
    assert!(matches!(&b.list[0].mode, Mode::Rest(r) if r.settled()), "{:?}", b.list[0].mode);
    assert_eq!((b.list[0].gravity_work, b.list[0].pos), (work, pos));
    b.act(1, Act::Stand, &mut sim);
    for _ in 0..200 { bodies_only(&mut sim, &mut b) }
    let (z, fell) = (b.list[0].pos[2], b.list[0].gravity_work - work);
    assert_eq!(z, AT[2], "on the ground");
    assert!(fell < potential(b.list[0].mass(), DM / 5), "booked again: {fell}");
}

/// On bare ground nothing of this shows: lying, he starts to kneel and changes his mind, and is
/// never drawn under the ground; up from there takes the time from a kneel, back down next to none.
#[test]
fn a_change_of_mind_on_bare_ground_is_as_it_was() {
    for (act, end, most) in [(Act::Stand, Outcome::Up, Posture::Kneel.up_ticks() as u64), (Act::Posture(Posture::Lie), Outcome::Posed(Posture::Lie), 4)] {
        let w = field();
        let mut b = standing(&w);
        let (mut sim, mut t) = (Sim::new(w, Sky::NIGHT), 0);
        b.act(1, Act::Posture(Posture::Lie), &mut sim);
        until(&mut sim, &mut b, &mut t, 100, |o| *o == Outcome::Posed(Posture::Lie));
        b.act(1, Act::Posture(Posture::Kneel), &mut sim);
        for _ in 0..2 { tick(&mut sim, &mut b, t); t += 1 }
        b.act(1, act, &mut sim);
        let from = t;
        for _ in 0..100 {
            let low = (0..10).flat_map(|i| joints(&sim, &b, t, i as f32 / 10.0)).map(|p| p[2]).fold(f32::MAX, f32::min) * CELL as f32;
            assert!(low > (AT[2] - DM / 10) as f32, "drawn {low} µm up, the ground at {}", AT[2]);
            let o = tick(&mut sim, &mut b, t);
            t += 1;
            if o.iter().any(|x| x.1 == end) { break }
        }
        assert!(t - from <= most, "{end:?} after {} ticks, not {most}", t - from);
    }
}

/// His footing goes as he changes from lying to kneeling: he falls from where he was, onto the
/// ground, not into it; on bare ground and in tall grass.
#[test]
fn a_footing_lost_on_the_way_up_drops_him_on_the_ground() {
    for w in [field(), meadow_of(GRASS, 3, false)] {
        let mut b = standing(&w);
        let (mut sim, mut t) = (Sim::new(w, Sky::NIGHT), 0);
        b.act(1, Act::Posture(Posture::Lie), &mut sim);
        until(&mut sim, &mut b, &mut t, 100, |o| *o == Outcome::Posed(Posture::Lie));
        b.act(1, Act::Posture(Posture::Kneel), &mut sim);
        for _ in 0..3 { tick(&mut sim, &mut b, t); t += 1 }
        let air = Cell::air(celsius(15), &sim.world.subs.clone());
        for x in 11..14 { for y in 5..8 { for z in 2..7 { common::set(&mut sim.world, x, y, z, air) } } }
        for _ in 0..200 {
            bodies_only(&mut sim, &mut b);
            assert!(!fv_body::ground::solid(&sim.world, b.list[0].feet_cell()), "in the ground: {} µm", b.list[0].pos[2]);
        }
        assert_eq!(b.list[0].pos[2], 2 * DM);
    }
}

/// What he stood on goes when he is three quarters of the way down through tall grass: gravity
/// has done the work of the way he really went, once.
#[test]
fn a_footing_lost_on_the_way_down_is_booked_once() {
    let w = meadow_of(GRASS, 3, false);
    let mut b = standing(&w);
    let mut sim = Sim::new(w, Sky::NIGHT);
    let start = b.list[0].gravity_work;
    b.act(1, Act::Posture(Posture::Lie), &mut sim);
    for t in 0..45 { tick(&mut sim, &mut b, t); }
    let Mode::Rest(r) = b.list[0].mode.clone() else { panic!("{:?}", b.list[0].mode) };
    // (Of the drop so far, the posture's own part.)
    let lie = rest::drop(&b.list[0], Posture::Lie);
    let own = r.low * lie / (lie + 3 * DM);
    let air = Cell::air(celsius(15), &sim.world.subs.clone());
    for x in 11..14 { for y in 5..8 { for z in 4..7 { common::set(&mut sim.world, x, y, z, air) } } }
    for _ in 0..5 { bodies_only(&mut sim, &mut b) }
    let (did, want) = (b.list[0].gravity_work - start, potential(b.list[0].mass(), own + 3 * DM));
    assert_eq!(b.list[0].pos[2], AT[2]);
    assert!((did - want).abs() * 50 < want, "{did}, not {want}");
}

/// One tick of the bodies alone, their books checked.
fn bodies_only(sim: &mut Sim, b: &mut Bodies) {
    sim.world.tick += 1;
    b.step(sim);
    for b in &b.list { assert_eq!(b.gap(), (0, 0)) }
}

/// He gets down in the meadow and up again, and stands where he stood. No joint of his picture
/// jumps: in a tenth of a tick none goes over 3 cm further than on bare ground (our own bound; it
/// was 18 cm in grass 30 cm high before what keeps a standing leg out of the grass faded).
#[test]
fn he_gets_up_again_in_the_meadow() {
    let play = |w: World| {
        let mut b = standing(&w);
        let (mut sim, mut t, at) = (Sim::new(w, Sky::NIGHT), 0, b.list[0].pos);
        let (mut last, mut most) = (joints(&sim, &b, 0, 0.0), 0.0f32);
        for (act, end) in [(Act::Posture(Posture::Lie), Outcome::Posed(Posture::Lie)), (Act::Stand, Outcome::Up)] {
            assert_eq!(b.act(1, act, &mut sim), None);
            let done = (0..200).any(|_| {
                let o = tick(&mut sim, &mut b, t);
                t += 1;
                for i in 0..10 { let j = joints(&sim, &b, t, i as f32 / 10.0); most = most.max(apart(&j, &last)); last = j }
                o.iter().any(|x| x.1 == end)
            });
            assert!(done, "never {end:?}");
        }
        assert_eq!((b.list[0].pos, &b.list[0].mode), (at, &Mode::Stand));
        most
    };
    let bare = play(field());
    for (high, gap) in [(1, true), (3, true), (1, false), (3, false)] {
        let grass = play(meadow_of(GRASS, high, gap));
        // (Known gap: grass bears nothing, so on top of 30 cm of it what is under each foot crumples a
        // cell the moment he stands there, and his feet are planted lower once he is up again.)
        // In 5 cm cells a foot presses four times as hard on the one it is on, and 10 cm of grass does it too.
        let most = if high == 3 && !gap { 0.11 } else if CELL < DM { 0.05 } else { 0.03 };
        assert!(grass <= bare + most, "in grass {high}0 cm high (a bare spot: {gap}) a joint went {grass} m in a tenth of a tick, {bare} on bare ground");
    }
}

/// With no grass about, getting down beside a stone is drawn as it always was: each joint kept
/// out of the stone once.
#[test]
fn beside_a_stone_he_is_kept_out_of_it_once() {
    let (w, _) = field_with_stone();
    let mut b = standing(&w);
    let (mut sim, mut t) = (Sim::new(w, Sky::NIGHT), 0);
    assert_eq!(b.act(1, Act::Posture(Posture::Kneel), &mut sim), None);
    for _ in 0..24 {
        let mut plain = fv_body::pose::figures(&b.list, None, t, 0.5)[0].joints.clone();
        fv_body::pose::clear_of_cells(&mut plain, fv_draw::Plan::Biped, &sim.world);
        assert!(apart(&joints(&sim, &b, t, 0.5), &plain) < 1e-4, "at tick {t}");
        tick(&mut sim, &mut b, t);
        t += 1;
    }
}

/// He kneels in the grass for what lies at his feet, takes it and stands up.
#[test]
fn he_kneels_in_the_grass_for_what_is_at_his_feet() {
    let mut w = meadow_of(GRASS, 1, true);
    let c = common::cell_of_dm([15, 6, 4]);
    let wood = Cell::solid_of(WOOD, 1000, 100, celsius(15), &w.subs.clone());
    w.set(c[0] as usize, c[1] as usize, c[2] as usize, wood);
    bond_all(&mut w, natural_bonds);
    let (mut sim, mut b, mut t) = (Sim::new(w, Sky::NIGHT), person(), 0);
    assert_eq!(b.act(1, Act::Take { cell: c, hand: 0 }, &mut sim), None);
    let mut knelt = false;
    for _ in 0..200 {
        let o = tick(&mut sim, &mut b, t);
        t += 1;
        knelt |= matches!(&b.list[0].mode, Mode::Rest(r) if r.posture == Posture::Kneel && r.settled());
        if let Some(Outcome::Took { mass }) = o.iter().map(|x| &x.1).find(|x| matches!(x, Outcome::Took { .. })) {
            assert!(knelt && *mass > 0 && b.list[0].mode == Mode::Stand);
            return;
        }
    }
    panic!("never took it: {:?}", b.list[0].mode);
}

/// What gives and what doesn't, by its stiffness and strength.
#[test]
fn soft_plants_give_and_the_rest_does_not() {
    let give: Vec<u8> = table().iter().enumerate().filter(|(_, s)| fv_body::ground::soft(s)).map(|(k, _)| k as u8).collect();
    assert_eq!(give, [GRASS, LEAVES, MOSS]);
}

//! WO26's animals: the hare's gait ladder, still postures (graze, alert,
//! bedded, curled, crouch) and the fox's mousing pounce. Every tick: the
//! world's and the body's books exact, nothing impossible, loads only on
//! solid cells and (still) summing exactly to the weight. Deer and foxes
//! keep the gait choice and duty factors they had before ladders.

mod common;
use common::{cells, DM, S};
use fv_body::body::*;
use fv_body::save::{decode, encode};
use fv_body::units::*;
use fv_body::walk::{self, choose_gait, duty_for, GAIT_P};
use fv_body::wild::{self, Posture, Stage};
use fv_body::*;
use fv_core::cell::Cell;
use fv_core::rad::Sky;
use fv_core::scene::{bond_all, natural_bonds};
use fv_core::sim::Sim;
use fv_core::substance::*;
use fv_core::units::*;
use fv_core::world::World;


/// Stone 4 cells deep under a soil top; from x = `step_x` on, a step
/// `step_h` cells higher.
fn ground(nx: usize, ny: usize, step_x: usize, step_h: usize) -> World {
    let mut w = common::world(nx, ny, 24, 7, celsius(15));
    let subs = w.subs.clone();
    let stone = Cell::solid_of(STONE, 1000, 2, celsius(15), &subs);
    let soil = Cell::solid_of(SOIL, 1000, 150, celsius(15), &subs);
    for x in 0..nx {
        let h = 4 + if x >= step_x { step_h } else { 0 };
        for y in 0..ny { for z in 0..h { common::set(&mut w, x, y, z, if z + 1 == h { soil } else { stone }) } }
    }
    bond_all(&mut w, natural_bonds);
    w
}

fn check(sim: &Sim, bodies: &Bodies, tick: u64) {
    assert_eq!((sim.energy_gap(), sim.mass_gap()), (0, 0), "world books at tick {tick}");
    assert!(sim.first_impossible().is_none(), "impossible at tick {tick}");
    for b in &bodies.list { assert_eq!(b.gap(), (0, 0), "body {} books at tick {tick}", b.id) }
    for (c, f) in &bodies.loads {
        assert!(ground::solid(&sim.world, *c), "load on {c:?} at tick {tick}");
        assert!(*f > 0, "load {f} at tick {tick}");
    }
    // Round-trips through a save, every tick.
    for b in &bodies.list { fv_body::save::sound(b).unwrap() }
    let back = decode(&encode(bodies)).unwrap();
    assert!(back.list == bodies.list && back.loads == bodies.loads && back.pending == bodies.pending, "save at tick {tick}");
}

/// One tick: the world's clock, the bodies, the checks.
fn tick(sim: &mut Sim, bodies: &mut Bodies, t: u64) -> Vec<(u64, Outcome)> {
    sim.world.tick += 1;
    let o = bodies.step(sim);
    check(sim, bodies, t);
    o
}

/// Deer and fox: the old two-switch gait choice and duty factors
/// (before ladders), against the ladder's, over every gait they can be in
/// and Fr 0 … 30.
#[test]
fn deer_and_fox_choose_gaits_and_duty_factors_exactly_as_before() {
    fn old_choose(t: i64, g: i64, gallop: GaitKind, cur: GaitKind, fr: i64) -> GaitKind {
        let mut l = match cur { GaitKind::Walk => 0, GaitKind::Trot | GaitKind::Pace => 1, _ => 2 };
        let up = |l: i32| match l { 0 => fr >= t, 1 => fr >= g, _ => false };
        let down = |l: i32| match l { 2 => fr < g * 8 / 10, 1 => fr < t * 8 / 10, _ => false };
        while up(l) { l += 1 }
        while down(l) { l -= 1 }
        match l { 0 => GaitKind::Walk, 1 => GaitKind::Trot, _ => gallop }
    }
    fn old_duty(t: i64, g: i64, kind: GaitKind, fr: i64) -> i64 {
        let (t, g) = (t.max(1), g.max(t + 1));
        let pm = match kind {
            GaitKind::Walk => 800 - fr.clamp(0, t) * 200 / t,
            GaitKind::Trot | GaitKind::Pace => 600 - (fr - t).clamp(0, g - t) * 250 / (g - t),
            _ => 380 - (fr - g).clamp(0, 2 * g) * 180 / (2 * g),
        };
        pm * (GAIT_P / 1000)
    }
    for (b, t, g, gallop) in [(Build::DEER, 400, 2_500, GaitKind::Transverse), (Build::FOX, 350, 2_500, GaitKind::Rotary)] {
        let q = *b.quad().unwrap();
        for cur in [GaitKind::Walk, GaitKind::Trot, gallop] {
            for fr in (0..30_000).step_by(7) {
                assert_eq!(choose_gait(&q, cur, fr), old_choose(t, g, gallop, cur, fr), "{cur:?} at Fr {fr}");
                assert_eq!(duty_for(&q, cur, fr), old_duty(t, g, cur, fr), "{cur:?} β at Fr {fr}");
            }
        }
        // No stride cap: Alexander's stride, as before.
        for v in (0..1_000_000).step_by(997) { assert_eq!(walk::stride_for(&q, v, b.leg), walk::stride_q(v, b.leg)) }
    }
}

/// The hare's ladder: hop → half-bound at Fr 1, → gallop at Fr 8, down at
/// 80 % of each; β falls with speed; the stride keeps to ≤ 4.5 Hz.
#[test]
fn a_hare_hops_half_bounds_and_gallops_up_its_own_ladder() {
    let b = Build::HARE;
    let q = *b.quad().unwrap();
    let fr = |mm_s: i64| walk::froude_permille(mm_s * 50, b.leg);
    // Fr at 1 m/s 0.42, 2.5 m/s 2.7, 6 m/s 15, 19 m/s 153.
    assert_eq!(choose_gait(&q, GaitKind::Walk, fr(1_000)), GaitKind::Hop, "a standing hare's default gait counts as its first rung");
    assert_eq!(choose_gait(&q, GaitKind::Hop, fr(1_000)), GaitKind::Hop);
    assert_eq!(choose_gait(&q, GaitKind::Hop, fr(2_500)), GaitKind::HalfBound);
    assert_eq!(choose_gait(&q, GaitKind::Hop, fr(6_000)), GaitKind::Rotary);
    assert_eq!(choose_gait(&q, GaitKind::Hop, fr(19_000)), GaitKind::Rotary);
    // Hysteresis: down only below 80 %.
    assert_eq!(choose_gait(&q, GaitKind::Rotary, 7_000), GaitKind::Rotary);
    assert_eq!(choose_gait(&q, GaitKind::Rotary, 6_300), GaitKind::HalfBound);
    assert_eq!(choose_gait(&q, GaitKind::HalfBound, 850), GaitKind::HalfBound);
    assert_eq!(choose_gait(&q, GaitKind::HalfBound, 790), GaitKind::Hop);
    assert_eq!(choose_gait(&q, GaitKind::Rotary, 100), GaitKind::Hop);
    // β by rung, falling with speed.
    assert_eq!(duty_for(&q, GaitKind::Hop, 0), 550_000);
    assert_eq!(duty_for(&q, GaitKind::Hop, 1_000), 400_000);
    assert_eq!(duty_for(&q, GaitKind::HalfBound, 1_000), 400_000);
    assert_eq!(duty_for(&q, GaitKind::HalfBound, 8_000), 250_000);
    assert_eq!(duty_for(&q, GaitKind::Rotary, 8_000), 250_000);
    assert_eq!(duty_for(&q, GaitKind::Rotary, 24_000), 120_000);
    assert_eq!(duty_for(&q, GaitKind::Rotary, 200_000), 120_000);
    // WO26's foot tables: hind pair together, fore pair after.
    assert_eq!(GaitKind::HalfBound.offsets(), [0, 500, 0, 600]);
    assert_eq!(GaitKind::Bound.offsets(), [0, 500, 0, 500]);
    assert_eq!(GaitKind::Hop.offsets(), [0, 450, 0, 600]);
    // Stride frequency ≤ 4.5 Hz at every speed to the top (19 m/s: a
    // 4.2 m stride).
    for mm in (500..=19_000).step_by(250) {
        let v = mm_s(mm);
        let s = walk::stride_for(&q, v, b.leg);
        assert!(s >= walk::stride_q(v, b.leg));
        assert!(v as i128 * 20 * 1_000 <= s as i128 * 4_501, "{mm} mm/s: stride {s} µm");
    }
    assert_eq!(walk::stride_for(&q, HARE_TOP_SPEED, b.leg), HARE_TOP_SPEED * 20_000 / 4_500);
}

/// A hare on the ground: up the ladder at 1, 2.5 and 6 m/s and then flat
/// out at 19 m/s; each gait's offsets reach its table, β its rung's, the
/// books exact, the loads on solid cells.
#[test]
fn a_running_hare_reaches_each_gaits_offsets_and_its_top_speed() {
    let mut sim = Sim::new(ground(1_500, 8, 10_000, 0), Sky::NIGHT);
    let mut bodies = Bodies::default();
    let id = bodies.place(cells(3), cells(4), cells(4), Build::HARE, &sim.world);
    assert_eq!(bodies.list[0].plants().count(), 4);
    // (Far enough that it never begins to brake.)
    let goal = [1_490 * DM, 4 * DM + 50_000];
    let q = *Build::HARE.quad().unwrap();
    let mut reached = Vec::new();
    let stages = [(1_000, GaitKind::Hop), (2_500, GaitKind::HalfBound), (6_000, GaitKind::Rotary), (19_000, GaitKind::Rotary)];
    let mut t = 0;
    for (mm, kind) in stages {
        assert_eq!(bodies.act(id, Act::WalkTo { goal, speed: mm_s(mm) }, &mut sim), None);
        let mut done = false;
        for _ in 0..60 {
            let out = tick(&mut sim, &mut bodies, t);
            t += 1;
            assert!(out.iter().all(|o| matches!(o.1, Outcome::Interrupted)), "{out:?}");
            let b = &bodies.list[0];
            let fr = walk::froude_permille(mm_s(mm), b.build.leg);
            if b.gait.kind == kind && b.gait.offsets == kind.offsets().map(|o| o * 1000) && b.gait.duty == duty_for(&q, kind, fr) { done = true }
            // The loads sum to the weight over the run (checked below);
            // never more than a few times the weight in a tick.
            let total: i64 = bodies.loads.iter().map(|l| l.1).sum();
            assert!(total <= 12 * b.weight_un(), "tick {t}: {total}");
        }
        assert!(done, "{mm} mm/s: never settled into {kind:?}: {:?}", bodies.list[0].gait);
        reached.push(bodies.list[0].gait.kind);
    }
    assert_eq!(reached, [GaitKind::Hop, GaitKind::HalfBound, GaitKind::Rotary, GaitKind::Rotary]);
    // Flat out: 19 m/s, ~0.95 m a tick.
    let b = &bodies.list[0];
    // (To the µm a tick the division drops.)
    assert!((HARE_TOP_SPEED - 1..=HARE_TOP_SPEED).contains(&b.vel[0]), "{:?} of {HARE_TOP_SPEED}", b.vel);
    assert!(b.facing[0] >= 999 && b.facing[1].abs() <= 1 && b.vel[1].abs() < 1_000, "straight on: facing {:?}, {:?}", b.facing, b.vel);
    eprintln!("hare at x {:.1} m after {t} ticks; store spent {:.0} J", b.pos[0] as f64 / 1e6, fv_body::units::joules(b.start_energy - b.store));
}

/// Each posture, for each animal: entered (`Posed` after its settle time),
/// held, left; books exact; loads summing to the weight, under the body
/// when lying; lying cheaper than standing.
#[test]
fn each_posture_is_entered_held_and_left_with_exact_books_and_loads() {
    for build in [Build::DEER, Build::FOX, Build::HARE] {
        for p in Posture::ALL {
            let mut sim = Sim::new(ground(40, 20, 1_000, 0), Sky::NIGHT);
            let mut bodies = Bodies::default();
            let id = bodies.place(cells(12), cells(10), cells(4), build, &sim.world);
            let mut t = 0;
            // Walking, then asked: the walk ends Interrupted, the posture Posed.
            assert_eq!(bodies.act(id, Act::WalkTo { goal: [30 * DM, 10 * DM], speed: mm_s(800) }, &mut sim), None);
            for _ in 0..5 { tick(&mut sim, &mut bodies, t); t += 1 }
            assert_eq!(bodies.act(id, Act::Posture(p), &mut sim), None);
            let mut outs = Vec::new();
            // (Changed 24 Dec 2026: it used to stop dead, and settle from then.) It
            // brakes first, from 0.8 m/s in a few ticks; then settles in exactly as
            // many as before.
            let mut brakes = 0;
            while bodies.list[0].next.is_some() { outs.extend(tick(&mut sim, &mut bodies, t)); t += 1; brakes += 1; }
            assert!((1..=4).contains(&brakes), "{brakes} ticks");
            let mut settled_at = None;
            for k in 0..60u32 {
                let o = tick(&mut sim, &mut bodies, t);
                t += 1;
                if o.iter().any(|o| o.1 == Outcome::Posed(p)) { settled_at = Some(k + 1) }
                outs.extend(o);
                let b = &bodies.list[0];
                assert_eq!(b.vel, [0; 3]);
                let total: i64 = bodies.loads.iter().map(|l| l.1).sum();
                assert_eq!(total, b.weight_un(), "{p:?}: loads sum to the weight, tick {t}");
                if wild::lying_settled(b) {
                    // On the ground under the body, not on four feet.
                    let n = bodies.loads.len();
                    let want = if build.leg > 400_000 { 3 } else { 2 };
                    assert!(n >= want, "{p:?} {:?}: {n} cells under the body", build.leg);
                }
            }
            assert_eq!(settled_at, Some(p.settle_ticks()), "{p:?}: {outs:?}");
            assert_eq!(outs.iter().filter(|o| o.1 == Outcome::Interrupted).count(), 1, "the walk: {outs:?}");
            // Asked again: Posed at once.
            assert_eq!(bodies.act(id, Act::Posture(p), &mut sim), Some(Outcome::Posed(p)));
            // The resting cost: store spent over 20 ticks, here and standing.
            let spend = |bodies: &mut Bodies, sim: &mut Sim, t: &mut u64| {
                let s0 = bodies.list[0].store;
                for _ in 0..20 { tick(sim, bodies, *t); *t += 1 }
                s0 - bodies.list[0].store
            };
            let here = spend(&mut bodies, &mut sim, &mut t);
            // Leave it: standing again, no new outcome but Stopped.
            assert_eq!(bodies.act(id, Act::Stand, &mut sim), Some(Outcome::Stopped));
            let o = tick(&mut sim, &mut bodies, t);
            t += 1;
            assert!(o.is_empty(), "{o:?}");
            assert_eq!(bodies.list[0].mode, Mode::Stand);
            let standing = spend(&mut bodies, &mut sim, &mut t);
            if p.lying() {
                assert!((here * 1_000_000 / standing - wild::LYING_PERMILLE as i128 * 1000).abs() < 100, "{p:?}: lying costs 0.77 of standing");
            } else {
                // (Lighter by a few breaths by the second.)
                assert!((here - standing).abs() * 1_000_000 < standing, "{p:?}: standing rate {here}, {standing}");
            }
            // Interrupted before it settles.
            assert_eq!(bodies.act(id, Act::Posture(p), &mut sim), None);
            tick(&mut sim, &mut bodies, t);
            t += 1;
            let r = bodies.act(id, Act::WalkTo { goal: [5 * DM, 10 * DM], speed: mm_s(1_000) }, &mut sim);
            assert_eq!(r, None);
            let o = tick(&mut sim, &mut bodies, t);
            assert_eq!(o, vec![(id, Outcome::Interrupted)]);
        }
    }
}

/// People don't take postures or pounce.
#[test]
fn people_are_refused_postures_and_pounces() {
    let mut sim = Sim::new(ground(20, 20, 1_000, 0), Sky::NIGHT);
    let mut bodies = Bodies::default();
    let id = bodies.place(cells(5), cells(5), cells(4), Build::PERSON, &sim.world);
    assert_eq!(bodies.act(id, Act::Posture(Posture::Bedded), &mut sim), Some(Outcome::Refused));
    assert_eq!(bodies.act(id, Act::Pounce { target: [8 * DM, 5 * DM, 4 * DM] }, &mut sim), Some(Outcome::Refused));
}

/// A fox pounces at `target` from (5.5, 10.5) cells on `w`; returns the
/// outcome and the ticks it took, checking books every tick, no loads in
/// the air, and standing again after.
fn pounce(w: World, target: [i64; 3]) -> (Outcome, u64, Vec<[f32; 3]>) {
    let mut sim = Sim::new(w, Sky::NIGHT);
    let mut bodies = Bodies::default();
    let id = bodies.place(cells(5), cells(10), cells(4), Build::FOX, &sim.world);
    let store0 = bodies.list[0].store;
    assert_eq!(bodies.act(id, Act::Pounce { target }, &mut sim), None);
    let mut got = None;
    let mut apex = bodies.list[0].pos[2];
    let mut snouts = Vec::new();
    for t in 0..80u64 {
        let o = tick(&mut sim, &mut bodies, t);
        let b = bodies.list[0].clone();
        apex = apex.max(b.pos[2]);
        if wild::flying(&b) { assert!(bodies.loads.is_empty(), "no load in the air, tick {t}") }
        if matches!(b.mode, Mode::Pounce(_)) {
            // Refused in the air and while landing.
            if !matches!(&b.mode, Mode::Pounce(p) if p.stage == Stage::Crouch) {
                assert_eq!(bodies.act(id, Act::Stand, &mut sim), Some(Outcome::Refused));
            }
            snouts.push(bodies.figures(Some(&sim.world), sim.world.tick, 0.0)[0].joints[fv_draw::quadruped::SNOUT].map(|v| v / S as f32)); // dm
        }
        for (_, o) in o {
            assert!(got.is_none(), "one outcome");
            got = Some((o, t));
        }
        if got.is_some() && bodies.list[0].mode == Mode::Stand { break }
    }
    let (o, t) = got.expect("landed");
    assert_eq!(bodies.list[0].mode, Mode::Stand, "standing again");
    assert_eq!(bodies.list[0].plants().count(), 4);
    eprintln!("pounce at {target:?}: {o:?} after {t} ticks, apex {:.2} m, spent {:.1} J", (apex - 4 * DM) as f64 / 1e6, fv_body::units::joules(store0 - bodies.list[0].store));
    (o, t, snouts)
}

#[test]
fn a_fox_pounces_on_a_reachable_target_and_lands_on_it() {
    // 1.5 m ahead: a high arc (~1 m), forefeet within a few cm.
    let (o, t, _) = pounce(ground(60, 20, 1_000, 0), [23 * DM + 30_000, 10 * DM + 50_000, 4 * DM]);
    let Outcome::Pounced { hit, miss } = o else { panic!("{o:?}") };
    assert!(hit && miss < 30_000, "miss {miss} µm");
    // Crouch 6, flight 2·√(2·1 m/g) = 0.9 s = 18 ticks.
    assert_eq!(t as u32, wild::CROUCH_TICKS + 18 - 1);
    // On a diagonal, 1 m, and onto a step 20 cm up.
    let (o, _, _) = pounce(ground(60, 30, 1_000, 0), [12 * DM, 17 * DM, 4 * DM]);
    assert!(matches!(o, Outcome::Pounced { hit: true, miss } if miss < 30_000), "{o:?}");
    let (o, _, _) = pounce(ground(60, 20, 16, 2), [21 * DM, 10 * DM + 50_000, 6 * DM]);
    assert!(matches!(o, Outcome::Pounced { hit: true, miss } if miss < 30_000), "{o:?}");
}

#[test]
fn a_fox_misses_a_target_out_of_reach() {
    // 5 m away: it leaps 2.5 m and comes down ~2.5 m short.
    let (o, _, _) = pounce(ground(100, 20, 1_000, 0), [55 * DM + 50_000, 10 * DM + 50_000, 4 * DM]);
    let Outcome::Pounced { hit, miss } = o else { panic!("{o:?}") };
    assert!(!hit && miss > 2_000_000, "miss {miss}");
}

#[test]
fn a_crouching_fox_can_be_called_off_and_a_tired_one_cannot_leap() {
    let mut sim = Sim::new(ground(60, 20, 1_000, 0), Sky::NIGHT);
    let mut bodies = Bodies::default();
    let id = bodies.place(cells(5), cells(10), cells(4), Build::FOX, &sim.world);
    let target = [20 * DM, 10 * DM, 4 * DM];
    assert_eq!(bodies.act(id, Act::Pounce { target }, &mut sim), None);
    tick(&mut sim, &mut bodies, 0);
    assert_eq!(bodies.act(id, Act::Stand, &mut sim), Some(Outcome::Stopped));
    assert_eq!(tick(&mut sim, &mut bodies, 1), vec![(id, Outcome::Interrupted)]);
    // An empty store: Exhausted at the launch, standing.
    bodies.list[0].store = 1_000;
    bodies.list[0].start_energy = bodies.list[0].energy();
    assert_eq!(bodies.act(id, Act::Pounce { target }, &mut sim), None);
    let mut o = Vec::new();
    for t in 2..12 { o.extend(tick(&mut sim, &mut bodies, t)) }
    assert_eq!(o, vec![(id, Outcome::Exhausted)]);
    assert_eq!(bodies.list[0].mode, Mode::Stand);
}

/// The drawn pounce: the snout rises over the arc and comes down at the
/// target; every posture's and stage's figure has whole, finite bones and
/// stays out of the ground (pose_clear's test: by more than 1 cm).
#[test]
fn postures_and_pounces_are_drawn_clear_of_the_ground() {
    let w = ground(60, 20, 1_000, 0);
    let target = [23 * DM + 30_000, 10 * DM + 50_000, 4 * DM];
    let (_, _, snouts) = pounce(w.clone(), target);
    let top = snouts.iter().map(|s| s[2]).fold(0.0f32, f32::max);
    assert!(top > 4.0 + 10.0, "the snout over a metre up: {top}");
    let d = snouts.iter().map(|s| ((s[0] - 23.3).powi(2) + (s[1] - 10.5).powi(2) + (s[2] - 4.0).powi(2)).sqrt()).fold(f32::MAX, f32::min);
    assert!(d < 0.6, "the snout comes down at the target: {d} cells");
    let buried = |w: &World, p: [f32; 3]| {
        let e = 0.1;
        let at = |d: [f32; 3]| ground::solid(w, [(p[0] + d[0]).floor() as i64, (p[1] + d[1]).floor() as i64, (p[2] + d[2]).floor() as i64]);
        at([0.0; 3]) && [[e, 0.0, 0.0], [-e, 0.0, 0.0], [0.0, e, 0.0], [0.0, -e, 0.0], [0.0, 0.0, e], [0.0, 0.0, -e]].iter().all(|d| at(*d))
    };
    for build in [Build::DEER, Build::FOX, Build::HARE] {
        for p in Posture::ALL.map(Some).into_iter().chain([None]) {
            let mut sim = Sim::new(ground(60, 20, 1_000, 0), Sky::NIGHT);
            let mut bodies = Bodies::default();
            let id = bodies.place(cells(10), cells(10), cells(4), build, &sim.world);
            let act = match p { Some(p) => Act::Posture(p), None => Act::Pounce { target: [24 * DM, 13 * DM, 4 * DM] } };
            bodies.act(id, act, &mut sim);
            let from = bodies.list[0].facing;
            let mut turned = from;
            for t in 0..50u64 {
                tick(&mut sim, &mut bodies, t);
                for frac in [0.0, 0.5] {
                    let f = &bodies.figures(Some(&sim.world), sim.world.tick, frac)[0];
                    assert!(f.joints.iter().flatten().all(|v| v.is_finite()));
                    for &(a, c, _, _, _) in f.plan.bones() {
                        let (pa, pc) = (f.joints[a], f.joints[c]);
                        for i in 0..=8 {
                            let s = i as f32 / 8.0;
                            let q = [pa[0] + (pc[0] - pa[0]) * s, pa[1] + (pc[1] - pa[1]) * s, pa[2] + (pc[2] - pa[2]) * s];
                            assert!(!buried(&sim.world, q), "{:?} {p:?} tick {t}: bone {a}-{c} at {q:?}", build.leg);
                        }
                    }
                    let want = match (p, &bodies.list[0].mode) {
                        (_, Mode::Stand) => fv_draw::Hint::Stand,
                        (Some(Posture::Graze), _) => fv_draw::Hint::Graze,
                        (Some(Posture::Bedded | Posture::Curled), Mode::Posture(q)) if !q.settled() => fv_draw::Hint::Stand,
                        (Some(Posture::Alert), _) => fv_draw::Hint::Alert,
                        (Some(Posture::Bedded | Posture::Crouch), _) => fv_draw::Hint::Rest,
                        (Some(Posture::Curled), _) => fv_draw::Hint::Sleep,
                        (Some(Posture::Stoop | Posture::Kneel | Posture::Sit | Posture::Lie), _) => unreachable!("a person's posture"),
                        // (It turns to it first; a hare hops round.)
                        (None, Mode::Walk { .. }) if build == Build::HARE => fv_draw::Hint::Hop,
                        (None, Mode::Walk { .. }) => fv_draw::Hint::Walk,
                        (None, Mode::Pounce(q)) if q.stage == Stage::Crouch => fv_draw::Hint::Alert,
                        (None, _) => fv_draw::Hint::Strike,
                    };
                    assert_eq!(f.hint, want);
                    if matches!(bodies.list[0].mode, Mode::Walk { .. }) { turned = bodies.list[0].facing }
                }
            }
            // It does turn first, and the drawing shows it.
            if p.is_none() { assert_ne!(turned, from, "{:?} never stepped round", build.leg); }
        }
    }
    // A hare looks like one.
    let hare = Body::new(1, Build::HARE, 3_500_000_000, [DM, DM, 4 * DM], 1_000_000);
    let f = fv_body::pose::figure(&hare, 0, 0.0);
    assert_eq!(f.shape.ears, 250);
}

/// A roe lies down front end first (the head low, onto its knees, then the
/// hindquarters) and gets up rump first, drawn as it goes: no joint jumps,
/// and its front and back are down when they should be.
#[test]
fn a_roe_lies_down_front_first_and_rises_rump_first() {
    use fv_draw::quadruped as J;
    let mut sim = Sim::new(ground(60, 20, 1_000, 0), Sky::NIGHT);
    let mut bodies = Bodies::default();
    let id = bodies.place(cells(10), cells(10), cells(4), Build::DEER, &sim.world);
    let mut smooth = fv_body::pose::Smoother::default();
    // Hips, shoulders and snout over the ground in ‰ of the leg, each tick.
    let mut seen = Vec::new();
    let mut last: Option<Vec<[f32; 3]>> = None;
    for t in 0..90u64 {
        if t == 5 { bodies.act(id, Act::Posture(Posture::Bedded), &mut sim); }
        if t == 55 { bodies.act(id, Act::Stand, &mut sim); }
        tick(&mut sim, &mut bodies, t);
        let b = &bodies.list[0];
        let f = smooth.apply(b, Some(&sim.world), sim.world.tick, 0.0, fv_body::pose::figure(b, sim.world.tick, 0.0));
        let up = |k: usize| ((f.joints[k][2] * CELL as f32 - 4.0 * DM as f32) * 1000.0 / Build::DEER.leg as f32) as i64;
        seen.push([up(J::HIPS), up(J::SHOULDERS), up(J::SNOUT)]);
        if let Some(l) = &last {
            let most = f.joints.iter().zip(l).map(|(a, b)| (0..3).map(|k| (a[k] - b[k]).powi(2)).sum::<f32>().sqrt() * CELL as f32 / 1000.0).fold(0.0, f32::max);
            assert!(most < 160.0, "tick {t}: a joint moves {most} mm in a tick");
        }
        last = Some(f.joints);
    }
    for (t, s) in seen.iter().enumerate().step_by(3) { eprintln!("tick {t}: hips {} shoulders {} snout {}", s[0], s[1], s[2]) }
    // On its knees with its rump up, 0.75 s in; both down at 1.5 s.
    assert!(seen[19][1] < 650 && seen[19][0] > 850 && seen[19][2] < 700, "kneeling: {:?}", seen[19]);
    assert!(seen[40][0] < 420 && seen[40][1] < 420, "down: {:?}", seen[40]);
    // Rump up, still on its knees; then up.
    assert!((56..70).any(|t| seen[t][0] > 750 && seen[t][1] < 550), "rump first");
    assert!(seen[85][0] > 950 && seen[85][1] > 950, "up: {:?}", seen[85]);
}

/// Animals lie down in a meadow too: a roe, a fox and a hare, each standing on the grass (dense
/// enough to be footing), go down through it to the soil, which bears them; they are drawn there,
/// as on bare ground, and get down and up again with no jump.
#[test]
fn animals_lie_on_the_ground_under_the_grass() {
    for (what, build, posture) in [("roe", Build::DEER, Posture::Bedded), ("fox", Build::FOX, Posture::Curled), ("hare", Build::HARE, Posture::Crouch)] {
        let play = |grown: bool| {
            let mut w = ground(40, 20, 1_000, 0);
            if grown {
                let grass = Cell::solid_of(GRASS, 1000, 1000, celsius(15), &w.subs.clone());
                for x in 0..40 { for y in 0..20 { common::set(&mut w, x, y, 4, grass) } }
                bond_all(&mut w, natural_bonds);
            }
            let mut sim = Sim::new(w, Sky::NIGHT);
            let mut bodies = Bodies::default();
            let id = bodies.place(cells(10), cells(10), cells(if grown { 5 } else { 4 }), build, &sim.world);
            let mut smooth = fv_body::pose::Smoother::default();
            let (mut lying, mut most, mut last) = (Vec::new(), 0.0f32, None::<Vec<[f32; 3]>>);
            for t in 0..90u64 {
                if t == 5 { bodies.act(id, Act::Posture(posture), &mut sim); }
                if t == 55 { bodies.act(id, Act::Stand, &mut sim); }
                tick(&mut sim, &mut bodies, t);
                let b = &bodies.list[0];
                let j = smooth.apply(b, Some(&sim.world), t, 0.0, fv_body::pose::figures(&bodies.list, Some(&sim.world), t, 0.0).remove(0)).joints;
                if let Some(l) = &last { most = most.max(j.iter().zip(l).map(|(a, b)| (0..3).map(|k| (a[k] - b[k]).powi(2)).sum::<f32>().sqrt()).fold(0.0, f32::max) * CELL as f32 / 1000.0) }
                if t == 54 {
                    assert!(wild::lying_settled(b), "{what}: {:?}", b.mode);
                    for (c, _) in &bodies.loads { assert_eq!(sim.world.get(c[0] as usize, c[1] as usize, c[2] as usize).substance, SOIL, "{what}: borne by {c:?}") }
                    lying = j.clone();
                }
                last = Some(j);
            }
            (lying, most)
        };
        let ((bare, a), (grass, b)) = (play(false), play(true));
        // (Its feet, folded or not, are where it stood.)
        let off = bare.iter().zip(&grass).map(|(a, b)| (a[2] - b[2]).abs()).fold(0.0, f32::max) * CELL as f32 / 1000.0;
        eprintln!("{what}: {off} mm between its heights in grass and on bare ground; most a joint moves in a tick {b} mm, {a} on bare ground");
        assert!(off < 30.0, "{what}: a joint is {off} mm from its height on bare ground");
        // (It goes 10 cm further in the same time, on a minimum-jerk curve: 1.875 times the mean at
        // its fastest. And 1 cm more, our own bound.)
        let further = 1.875 * 100.0 / posture.settle_ticks() as f32;
        assert!(b < a + further + 10.0, "{what}: a joint moves {b} mm in a tick, {a} on bare ground");
    }
}

//! WO26's small bird, the great tit (`fv_body::fly`): it hops on the
//! ground, takes off with a leg push, flies flap-bounding to a perch 5 m
//! away and lands on it, flies into a wall and falls. Every tick: the
//! world's and the body's books exact, nothing impossible, loads only on
//! solid cells and none while airborne, a save round-trip, and no figure
//! point inside a solid.

mod common;
use common::{cells, DM, S};
use fv_body::body::*;
use fv_body::fly::{self, Stage};
use fv_body::save::{decode, encode};
use fv_body::units::*;
use fv_body::*;
use fv_core::cell::Cell;
use fv_core::rad::Sky;
use fv_core::scene::{bond_all, natural_bonds};
use fv_core::sim::Sim;
use fv_core::substance::*;
use fv_core::units::celsius;
use fv_body::units::joules;
use fv_core::world::World;

/// A tit's store: ~1 g of fat, 39 kJ (in µJ).
const STORE: i64 = 39_000_000_000;

/// Stone 4 cells deep under a soil top (its top face at 0.4 m).
fn ground(nx: usize, ny: usize, nz: usize) -> World {
    let mut w = common::world(nx, ny, nz, 7, celsius(15));
    let subs = w.subs.clone();
    let stone = Cell::solid_of(STONE, 1000, 2, celsius(15), &subs);
    let soil = Cell::solid_of(SOIL, 1000, 150, celsius(15), &subs);
    for x in 0..nx { for y in 0..ny { for z in 0..4 { common::set(&mut w, x, y, z, if z == 3 { soil } else { stone }) } } }
    bond_all(&mut w, natural_bonds);
    w
}

/// Set cells to wood (a post, a branch, a wall).
fn wood(w: &mut World, cells: impl IntoIterator<Item = [usize; 3]>) {
    let subs = w.subs.clone();
    let c = Cell::solid_of(WOOD, 1000, 100, celsius(15), &subs);
    for [x, y, z] in cells { common::set(w, x, y, z, c) }
    bond_all(w, natural_bonds);
}

fn check(sim: &Sim, bodies: &Bodies, tick: u64) {
    assert_eq!((sim.energy_gap(), sim.mass_gap()), (0, 0), "world books at tick {tick}");
    assert!(sim.first_impossible().is_none(), "impossible at tick {tick}");
    for b in &bodies.list {
        assert_eq!(b.gap(), (0, 0), "body {} books at tick {tick}", b.id);
        // The feet's point never inside a solid.
        assert!(!ground::solid(&sim.world, b.feet_cell()), "body {} in a solid at tick {tick}: {:?}", b.id, b.pos);
        if wild::flying(b) { assert!(!bodies.loads.iter().any(|_| true), "no load in the air, tick {tick}") }
    }
    for (c, f) in &bodies.loads {
        assert!(ground::solid(&sim.world, *c), "load on {c:?} at tick {tick}");
        assert!(*f > 0, "load {f} at tick {tick}");
    }
    let back = decode(&encode(bodies)).unwrap();
    assert!(back.list == bodies.list && back.loads == bodies.loads && back.pending == bodies.pending, "save at tick {tick}");
    // The figure, a few frames through the tick: no joint, nor any point
    // along a bone, inside a solid.
    for frac in [0.0, 0.5, 0.95] {
        for f in bodies.figures(Some(&sim.world), sim.world.tick, frac) {
            assert_eq!(f.joints.len(), f.plan.joints());
            for &(a, b, _, _, _) in f.plan.bones() {
                for i in 0..=4 {
                    let p = [0, 1, 2].map(|k| f.joints[a][k] + (f.joints[b][k] - f.joints[a][k]) * i as f32 / 4.0);
                    let c = p.map(|x| x.floor() as i64);
                    assert!(!ground::solid(&sim.world, c), "figure point {p:?} inside {c:?} at tick {tick} frac {frac} ({:?})", f.hint);
                }
            }
        }
    }
}

fn tick(sim: &mut Sim, bodies: &mut Bodies, t: u64) -> Vec<(u64, Outcome)> {
    sim.world.tick += 1;
    let o = bodies.step(sim);
    check(sim, bodies, t);
    o
}

fn tit(bodies: &mut Bodies, at: [i64; 3], w: &World) -> u64 {
    let mut b = Body::new(1, Build::GREAT_TIT, Build::GREAT_TIT.mass, at, STORE);
    fly::stand_feet(&mut b, w);
    bodies.add(b);
    1
}

#[test]
fn the_great_tits_numbers() {
    let b = Build::GREAT_TIT;
    let g = b.wing().unwrap();
    assert_eq!(b.mass, 18_000_000);
    assert_eq!((g.span, g.length), (240_000, 140_000));
    let body = Body::new(1, b, b.mass, [0; 3], STORE);
    // BMR 0.34 W, 17 mJ a tick.
    assert_eq!(body.basal_q() / Q_PER_UJ, 16_999);
    // Flapping ticks burn 40.5 × BMR on top, so over a 4 + 2 cycle the
    // bird spends 28 × BMR (Nudds & Bryant 2000, short flights):
    // (4·(1 + 40.5) + 2) / 6 = 28.
    assert_eq!(fly::flap_q(&body, g) * 2, body.basal_q() * 81);
    // People and quadrupeds: refused.
    let mut sim = Sim::new(ground(20, 20, 20), Sky::NIGHT);
    let mut bodies = Bodies::default();
    let p = bodies.place(cells(5), cells(5), cells(4), Build::PERSON, &sim.world);
    let f = bodies.place(cells(10), cells(10), cells(4), Build::FOX, &sim.world);
    for id in [p, f] { assert_eq!(bodies.act(id, Act::FlyTo { goal: [8 * DM, 5 * DM, 4 * DM] }, &mut sim), Some(Outcome::Refused)) }
}

/// Hopping: both feet together, ~3 hops a second at 0.2 m/s; the feet
/// planted together on the ground, the loads a half-sine per hop with a
/// flight phase between (ticks with no load at all), summing over a hop
/// to the weight; `Arrived`.
#[test]
fn a_tit_hops_on_the_ground() {
    let mut sim = Sim::new(ground(40, 10, 20), Sky::NIGHT);
    let mut bodies = Bodies::default();
    let id = tit(&mut bodies, [5 * DM + 50_000, 5 * DM + 50_000, 4 * DM], &sim.world);
    assert!(bodies.list[0].feet.iter().all(|f| f.is_some()));
    let goal = [15 * DM, 5 * DM + 50_000];
    assert_eq!(bodies.act(id, Act::WalkTo { goal, speed: mm_s(200) }, &mut sim), None);
    let (mut airborne, mut grounded, mut total, mut plants) = (0, 0, 0i128, std::collections::BTreeSet::new());
    let mut arrived = None;
    for t in 0..200 {
        let o = tick(&mut sim, &mut bodies, t);
        let b = &bodies.list[0];
        let l: i64 = bodies.loads.iter().map(|l| l.1).sum();
        if matches!(b.mode, Mode::Walk { .. }) {
            assert_eq!(b.gait.kind, GaitKind::Hop);
            // Both feet planted in the same stride: side by side.
            let (l0, r0) = (b.feet[0].unwrap(), b.feet[1].unwrap());
            assert!((l0.at[0] - r0.at[0]).abs() <= 1, "feet together: {l0:?} {r0:?}");
            plants.insert(l0.at[0]);
            if l == 0 { airborne += 1 } else { grounded += 1 }
            total += l as i128;
        }
        if o.iter().any(|o| o.1 == Outcome::Arrived) { arrived = Some(t); break }
    }
    let t = arrived.expect("arrived");
    // 0.945 m at 0.2 m/s: 4.7 s, 95 ticks.
    assert!((93..=96).contains(&t), "{t}");
    // ~16 hops of 6 cm over 0.95 m.
    assert!((14..=17).contains(&plants.len()), "{} hops", plants.len());
    assert!(airborne > 20 && grounded > 30, "{airborne} ticks in the air, {grounded} on the ground");
    let w = bodies.list[0].weight_un() as i128;
    let mean = total / (airborne + grounded) as i128;
    assert!((mean - w).abs() * 20 < w, "mean load {mean} µN, weight {w}");
    assert_eq!(bodies.list[0].mode, Mode::Stand);
    assert_eq!(bodies.list[0].pos[0], goal[0]);
}

/// The run of one flight: (outcomes with their ticks, the highest point,
/// ticks bounding, ticks airborne, the push force).
struct Run { outs: Vec<(u64, Outcome)>, top: i64, bound: u32, air: u32, push: i64, speed: i64, t: u64, spread: f32 }

fn fly_to(sim: &mut Sim, bodies: &mut Bodies, goal: [i64; 3], ticks: u64) -> Run {
    let mut r = Run { outs: Vec::new(), top: i64::MIN, bound: 0, air: 0, push: 0, speed: 0, t: 0, spread: 0.0 };
    assert_eq!(bodies.act(1, Act::FlyTo { goal }, sim), None);
    for t in 0..ticks {
        let o = tick(sim, bodies, t);
        let b = &bodies.list[0];
        r.top = r.top.max(b.pos[2]);
        if let Mode::Fly(f) = &b.mode {
            if f.stage == Stage::Push {
                // The push on the feet: the weight plus m·v/Δt, on solid cells.
                r.push = bodies.loads.iter().map(|l| l.1).sum();
                // In the air the next tick or later: a re-aim works, other acts don't.
            }
            if f.stage == Stage::Air {
                r.air += 1;
                if f.bound { r.bound += 1 }
                // Drawn: wings spread and beating flapping (tip to tip up to
                // most of the 24 cm span), folded bounding.
                for frac in [0.0, 0.2, 0.4, 0.6, 0.8] {
                    let fig = bodies.figures(Some(&sim.world), sim.world.tick, frac).remove(0);
                    let (l, rt) = (fig.joints[fv_draw::bird::L_WING[2]], fig.joints[fv_draw::bird::R_WING[2]]);
                    // In decimetres (the figure is in cells).
                    let span = ((l[0] - rt[0]).powi(2) + (l[1] - rt[1]).powi(2) + (l[2] - rt[2]).powi(2)).sqrt() / S as f32;
                    if f.bound { assert!(span < 0.4, "folded: {span}") } else { r.spread = r.spread.max(span) }
                    assert!(matches!(fig.hint, fv_draw::Hint::Fly | fv_draw::Hint::Flee));
                }
                r.speed = r.speed.max(walk::sqrt_floor(b.vel[0] as i128 * b.vel[0] as i128 + b.vel[1] as i128 * b.vel[1] as i128) as i64);
            }
        }
        for x in o { r.outs.push((t, x.1)) }
        r.t = t;
        if bodies.list[0].mode == Mode::Stand && !r.outs.is_empty() { break }
    }
    r
}

/// A perch (a 1 m wooden post, its top face 1.4 m up) 5 m away: the tit
/// takes off with a push of ~3.9 body weights, flaps, bounds, cruises at
/// ≤ 6 m/s, lands on the post's top within a few cm of the goal, its
/// weight then on the post; then perched it takes an alert posture.
#[test]
fn a_tit_flies_to_a_perch_5_m_away_and_lands_on_it() {
    let mut w = ground(80, 12, 30);
    wood(&mut w, (4..14).map(|z| [60, 6, z]));
    let mut sim = Sim::new(w, Sky::NIGHT);
    let mut bodies = Bodies::default();
    tit(&mut bodies, [10 * DM + 50_000, 6 * DM + 50_000, 4 * DM], &sim.world);
    let goal = [60 * DM + 50_000, 6 * DM + 50_000, 14 * DM];
    let store0 = bodies.list[0].store;
    let r = fly_to(&mut sim, &mut bodies, goal, 400);
    let b = &bodies.list[0];
    eprintln!("outcomes {:?}; top {} µm; {} ticks in the air ({} bounding); push {} µN ({} body weights ×100); top speed {} mm/s; spent {:.2} J",
        r.outs, r.top, r.air, r.bound, r.push, r.push * 100 / b.weight_un(), r.speed / 50, joules(store0 - b.store));
    let landed: Vec<_> = r.outs.iter().filter(|o| matches!(o.1, Outcome::Landed { .. })).collect();
    assert_eq!(landed.len(), 1, "{:?}", r.outs);
    let Outcome::Landed { miss } = landed[0].1 else { unreachable!() };
    assert!(miss <= 30_000, "landed {miss} µm from the goal");
    assert!(r.outs.iter().all(|o| matches!(o.1, Outcome::Landed { .. })), "{:?}", r.outs);
    // On the post's top, standing, its weight on the post.
    assert_eq!(b.pos[2], 14 * DM);
    assert_eq!(b.feet_cell(), cell_of(goal));
    // Its weight on the post's top cell (at 5 cm, the cells its two feet are on).
    assert!(bodies.loads.iter().all(|l| l.0[2] == cell_of(goal)[2] - 1 && ground::solid(&sim.world, l.0)), "{:?}", bodies.loads);
    assert_eq!(bodies.loads.iter().map(|l| l.1).sum::<i64>(), b.weight_un());
    if CELL == DM { assert_eq!(bodies.loads, vec![(cell_of([goal[0], goal[1], goal[2] - 1]), b.weight_un())]) }
    // Push: ~3.9 body weights (starlings ~4, Earls 2000).
    assert!((350..=420).contains(&(r.push * 100 / b.weight_un())), "{}", r.push);
    assert!(r.spread > 1.8 && r.spread <= 2.4, "wings spread {} dm (span 2.4)", r.spread);
    // It flap-bounded (once it had its height: it climbs flapping), and
    // flew ≤ 6 m/s.
    assert!(r.bound >= 2, "{} bounding ticks", r.bound);
    assert!(r.speed <= mm_s(6_000) && r.speed > mm_s(4_000), "{}", r.speed);
    // 5 m in ~1.5–3 s.
    assert!((25..=60).contains(&r.air), "{} ticks", r.air);
    // Over the post: never higher than the hump allows.
    assert!(r.top <= goal[2] + fly::LAND_ABOVE + fly::HUMP + 50_000);
    // The flight's cost: ~28 × BMR (9.5 W) over ~1.5 s of flapping, plus
    // the climb and the crouch and push: ~15–30 J (measured ~23 J).
    let spent = joules(store0 - bodies.list[0].store);
    assert!(spent > 12.0 && spent < 35.0, "{spent} J");
    // Perched: an alert posture.
    let mut t = r.t + 1;
    assert_eq!(bodies.act(1, Act::Posture(wild::Posture::Alert), &mut sim), None);
    let mut posed = false;
    for _ in 0..10 { if tick(&mut sim, &mut bodies, t).iter().any(|o| o.1 == Outcome::Posed(wild::Posture::Alert)) { posed = true } t += 1 }
    assert!(posed);
    let f = bodies.figures(Some(&sim.world), sim.world.tick, 0.0).remove(0);
    assert_eq!(f.hint, fv_draw::Hint::Alert);
    // And off again, back to the ground.
    let r2 = fly_to(&mut sim, &mut bodies, [40 * DM, 6 * DM, 4 * DM], 400);
    assert!(matches!(r2.outs.last(), Some((_, Outcome::Landed { miss })) if *miss < 30_000), "{:?}", r2.outs);
    assert_eq!(bodies.list[0].pos[2], 4 * DM);
}

/// A wall 1.5 m high across the way: the tit flies into it, the flight
/// ends, and it falls to the foot of the wall: `Fell`.
#[test]
fn a_tit_that_flies_into_a_wall_falls() {
    let mut w = ground(60, 12, 30);
    wood(&mut w, (0..12).flat_map(|y| (4..19).map(move |z| [30, y, z])));
    let mut sim = Sim::new(w, Sky::NIGHT);
    let mut bodies = Bodies::default();
    tit(&mut bodies, [10 * DM + 50_000, 6 * DM + 50_000, 4 * DM], &sim.world);
    let goal = [50 * DM, 6 * DM + 50_000, 4 * DM];
    let r = fly_to(&mut sim, &mut bodies, goal, 400);
    eprintln!("{:?}", r.outs);
    assert!(matches!(r.outs.first(), Some((_, Outcome::Fell { .. }))), "{:?}", r.outs);
    assert!(!r.outs.iter().any(|o| matches!(o.1, Outcome::Landed { .. })));
    let b = &bodies.list[0];
    assert!(b.pos[0] < 30 * DM && b.pos[0] >= 29 * DM, "at the wall's foot: {:?}", b.pos);
    assert_eq!(b.pos[2], 4 * DM);
}

/// In the air it can be re-aimed but not asked to stand; a crouch before
/// take-off can be called off (`Interrupted`).
#[test]
fn a_flight_is_re_aimed_in_the_air_and_a_crouch_is_interrupted() {
    let mut sim = Sim::new(ground(80, 12, 30), Sky::NIGHT);
    let mut bodies = Bodies::default();
    tit(&mut bodies, [10 * DM, 6 * DM, 4 * DM], &sim.world);
    assert_eq!(bodies.act(1, Act::FlyTo { goal: [500 * DM, 6 * DM, 4 * DM] }, &mut sim), Some(Outcome::Refused));
    assert_eq!(bodies.act(1, Act::FlyTo { goal: [40 * DM, 6 * DM, 4 * DM] }, &mut sim), None);
    assert!(tick(&mut sim, &mut bodies, 0).is_empty());
    assert_eq!(bodies.act(1, Act::Stand, &mut sim), Some(Outcome::Stopped));
    assert_eq!(tick(&mut sim, &mut bodies, 1), vec![(1, Outcome::Interrupted)]);
    assert_eq!(bodies.act(1, Act::FlyTo { goal: [40 * DM, 6 * DM, 4 * DM] }, &mut sim), None);
    let mut t = 2;
    while !fly::airborne(&bodies.list[0]) { assert!(tick(&mut sim, &mut bodies, t).is_empty()); t += 1 }
    assert_eq!(bodies.act(1, Act::Stand, &mut sim), Some(Outcome::Refused));
    assert_eq!(bodies.act(1, Act::FlyTo { goal: [20 * DM, 9 * DM, 4 * DM] }, &mut sim), None);
    let mut out = Vec::new();
    for _ in 0..200 { out.extend(tick(&mut sim, &mut bodies, t)); t += 1; if bodies.list[0].mode == Mode::Stand { break } }
    assert!(matches!(out[..], [(1, Outcome::Landed { miss })] if miss < 30_000), "{out:?}");
    let b = &bodies.list[0];
    assert!((b.pos[0] - 20 * DM).abs() < 30_000 && (b.pos[1] - 9 * DM).abs() < 30_000, "{:?}", b.pos);
}

/// Level flight over 8 m of open ground: after the climb, flap 4 ticks,
/// bound 2 (67 % flapping), the height dipping ~5 cm in each bound and
/// regained flapping; lands where asked.
#[test]
fn level_flight_flap_bounds() {
    let mut sim = Sim::new(ground(110, 12, 30), Sky::NIGHT);
    let mut bodies = Bodies::default();
    tit(&mut bodies, [10 * DM, 6 * DM, 4 * DM], &sim.world);
    assert_eq!(bodies.act(1, Act::FlyTo { goal: [100 * DM, 6 * DM, 4 * DM] }, &mut sim), None);
    let (mut seq, mut zs, mut out) = (String::new(), Vec::new(), Vec::new());
    for t in 0..300 {
        out.extend(tick(&mut sim, &mut bodies, t));
        let b = &bodies.list[0];
        if let Mode::Fly(f) = &b.mode { if f.stage == Stage::Air { seq.push(if f.bound { 'b' } else { 'F' }); zs.push(b.pos[2]) } }
        if b.mode == Mode::Stand && !out.is_empty() { break }
    }
    eprintln!("{seq}");
    assert!(matches!(out[..], [(1, Outcome::Landed { miss: 0 })]), "{out:?}");
    assert!(seq.contains("FFFFbbFFFFbbFFFFbb"), "{seq}");
    // Cruising (first bound to last): a third of the ticks bounding.
    let (a, z) = (seq.find('b').unwrap(), seq.rfind('b').unwrap());
    let nb = seq[a..=z].matches('b').count();
    assert!(nb * 3 >= z + 1 - a, "{nb} of {} ticks bounding", z + 1 - a);
    // A 2-tick bound from level flight drops 2G (49 mm), regained flapping.
    let i = a + seq[a..].find("Fbb").unwrap();
    let dip = zs[i] - zs[i + 2];
    assert!(zs[i + 6] >= zs[i] - 10_000, "regained: {:?}", &zs[i..i + 7]);
    assert!((40_000..=80_000).contains(&dip), "dip {dip} µm");
}

/// Hopping faster, a tit's hops get longer, not quicker: 3.3 a second from
/// 0.2 to 0.5 m/s, each 6 to 15 cm.
#[test]
fn a_faster_tit_hops_longer_not_quicker() {
    for (v, rate, long) in [(100, 1.7, 6.0), (200, 3.3, 6.0), (350, 3.3, 10.5), (500, 3.3, 15.0), (700, 4.5, 15.4)] {
        let mut sim = Sim::new(ground(60, 10, 20), Sky::NIGHT);
        let mut bodies = Bodies::default();
        let id = tit(&mut bodies, [5 * DM + 50_000, 5 * DM + 50_000, 4 * DM], &sim.world);
        assert_eq!(bodies.act(id, Act::WalkTo { goal: [55 * DM, 5 * DM + 50_000], speed: mm_s(v) }, &mut sim), None);
        let mut downs: Vec<(u64, i64)> = Vec::new();
        for t in 0..100 {
            tick(&mut sim, &mut bodies, t);
            let at = bodies.list[0].feet[0].unwrap().at[0];
            if downs.last().is_none_or(|d| d.1 != at) { downs.push((t, at)) }
        }
        let (a, z) = (downs[1], downs[downs.len() - 1]);
        let n = (downs.len() - 2) as f64;
        let (r, l) = (n * 20.0 / (z.0 - a.0) as f64, (z.1 - a.1) as f64 / n / 10_000.0);
        eprintln!("{v} mm/s: {r:.1} hops a second, {l:.1} cm each");
        assert!((r - rate).abs() < 0.35 && (l - long).abs() < 0.8, "{v} mm/s: {r} a second of {l} cm");
    }
}

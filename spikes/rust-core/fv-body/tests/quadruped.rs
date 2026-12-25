//! Four feet (WO26): a deer and a fox walk, trot and gallop across rough
//! ground. The gait switches by Froude number and blends; each foot is
//! planted at the start of its stance where its offset says; the world's
//! and the body's books stay exact every tick; loads go only on solid
//! cells, sum exactly to the weight when standing and average it over a
//! stride when moving, with half-sine peaks. People get load peaks too.

mod common;
use common::{cells, DM};
use fv_body::body::*;
use fv_body::units::*;
use fv_body::walk::{self, foot_phase, GAIT_P};
use fv_body::*;
use fv_core::cell::Cell;
use fv_core::rad::Sky;
use fv_core::scene::{bond_all, natural_bonds};
use fv_core::sim::Sim;
use fv_core::substance::*;
use fv_core::units::*;
use fv_core::world::World;

const KG: i64 = 1_000_000_000;
const NX: usize = 420;
const NY: usize = 10;

/// Stone, 4 cells deep, then rough: from x = 20, terraces a cell up or
/// down every 7 cells, to 5 cells high, with a 1-cell bump every 5 cells
/// (so steps of up to 2 cells, within a fox's step of 3). `rough: false`:
/// flat.
fn scene(rough: bool) -> World {
    let mut w = common::world(NX, NY, 24, 7, celsius(15));
    let subs = w.subs.clone();
    let stone = Cell::solid_of(STONE, 1000, 2, celsius(15), &subs);
    let soil = Cell::solid_of(SOIL, 1000, 150, celsius(15), &subs);
    for x in 0..NX {
        // A deterministic up-and-down profile, 0 … 6 cells over the base.
        let h = if rough && x >= 20 { [1, 2, 3, 3, 4, 5, 4, 3, 2, 1][(x - 20) / 7 % 10] + (x % 5 == 0) as usize } else { 0 };
        for y in 0..NY { for z in 0..4 + h { common::set(&mut w, x, y, z, if z + 1 >= 4 + h { soil } else { stone }) } }
    }
    bond_all(&mut w, natural_bonds);
    w
}

/// The world's clock only: bodies read and warm the world but nothing here
/// needs the world's own physics, so it isn't stepped (as
/// examples/bench.rs); its books stay exact because every body write is
/// booked as command input.
fn clock(sim: &mut Sim) { sim.world.tick += 1 }

fn check(sim: &Sim, bodies: &Bodies, tick: u64) {
    assert_eq!((sim.energy_gap(), sim.mass_gap()), (0, 0), "world books at tick {tick}");
    assert!(sim.first_impossible().is_none(), "impossible at tick {tick}");
    for b in &bodies.list { assert_eq!(b.gap(), (0, 0), "body {} books at tick {tick}", b.id) }
    for (c, f) in &bodies.loads {
        assert!(ground::solid(&sim.world, *c), "load on {c:?} at tick {tick}");
        assert!(*f > 0, "load {f} at tick {tick}");
    }
}

/// What a run saw.
#[derive(Default, Debug)]
struct Seen {
    gaits: Vec<GaitKind>,
    plants: usize,
    /// (ticks, Σ loads) over whole strides at each speed, and the largest
    /// single foot force over its share of the weight (× 1000).
    sums: Vec<(u64, i128, i64)>,
    flight: usize,
    outcomes: Vec<(u64, Outcome)>,
    /// Peak foot force / (share · W) ‰, and β ‰, per stage.
    peaks: Vec<(GaitKind, i64, i64)>,
}

/// One animal walks, trots and gallops toward x = 400 over `w`: each speed
/// held for `ticks` ticks. Every tick: books exact, loads on solid cells;
/// every new stance: the foot planted where the gait table puts it.
fn run(build: Build, w: World, speeds_mm_s: [i64; 3], ticks: u64) -> Seen {
    let q = *build.quad().unwrap();
    let mut sim = Sim::new(w, Sky::NIGHT);
    let mut bodies = Bodies::default();
    let id = bodies.place(cells(5), cells(6), cells(30), build, &sim.world);
    // (Nearly out of fat: its fat is its store's.)
    bodies.list[0].store = q_of_uj(40_000_000_000);
    bodies.list[0].lean = bodies.list[0].frame - 40_000_000_000 / FAT_UJ_PER_UG;
    bodies.list[0].start_energy = bodies.list[0].energy();
    assert_eq!(bodies.list[0].feet_n(), 4);
    assert!(bodies.list[0].plants().count() == 4, "standing on four feet: {:?}", bodies.list[0]);
    let goal = [400 * DM, 6 * DM + 50_000];
    let mut seen = Seen::default();
    let mut stance: [bool; 4] = std::array::from_fn(|k| foot_phase(&bodies.list[0].gait, k).1);
    // (ticks, Σ loads, top tick, gait, strides, (ticks, Σ) at the last wrap)
    let mut acc: Option<(u64, i128, i64, GaitKind, u64, (u64, i128))> = None;
    let mut peak = (0i64, 0i64);
    for tick in 0..3 * ticks + 40 {
        if tick % ticks == 0 && tick < 3 * ticks {
            let r = bodies.act(id, Act::WalkTo { goal, speed: mm_s(speeds_mm_s[(tick / ticks) as usize]) }, &mut sim);
            assert_eq!(r, None);
        }
        clock(&mut sim);
        let before = bodies.list[0].clone();
        let out = bodies.step(&mut sim);
        for o in out { seen.outcomes.push((tick, o.1)) }
        check(&sim, &bodies, tick);
        let b = &bodies.list[0];
        let wt = b.weight_un();
        let total: i64 = bodies.loads.iter().map(|l| l.1).sum();
        if !matches!(b.mode, Mode::Walk { .. }) {
            if b.mode == Mode::Stand { assert_eq!(total, wt, "standing: exactly the weight, tick {tick}") }
            continue;
        }
        if seen.gaits.last() != Some(&b.gait.kind) { seen.gaits.push(b.gait.kind) }
        if total == 0 { seen.flight += 1 }
        // Each foot whose stance began this tick was planted under its hip
        // or shoulder, (β/2 − u)·stride ahead, on solid support.
        let Mode::Walk { speed, .. } = b.mode else { unreachable!() };
        let stride = walk::stride_for(&q, walk::pace(b, speed), b.build.leg);
        for k in 0..4 {
            let (u, now) = foot_phase(&b.gait, k);
            if now && !stance[k] {
                let Some(p) = b.foot(k) else { panic!("foot {k} not planted at tick {tick}: {b:?}") };
                assert!(ground::solid(&sim.world, p.cell) && p.cell[2] == p.at[2] / CELL - 1);
                let along = if k == LF || k == RF { q.body / 2 } else { -q.body / 2 } + (b.gait.duty / 2 - u) * stride / GAIT_P;
                let across = if k == LH || k == LF { q.half_width } else { -q.half_width };
                let f = b.facing;
                let want = [b.pos[0] + (f[0] * along - f[1] * across) / 1000, b.pos[1] + (f[1] * along + f[0] * across) / 1000];
                assert!((p.at[0] - want[0]).abs() <= 2 && (p.at[1] - want[1]).abs() <= 2, "foot {k} at {:?}, want {want:?}, tick {tick}", p.at);
                // On its offset: the stance began within the last tick's
                // stretch of stride.
                // (or the offset moved it into stance, blending)
                assert!(u <= b.gait.step + walk::OFFSET_STEP, "foot {k} planted at u {u} after a step of {}", b.gait.step);
                seen.plants += 1;
            }
            stance[k] = now;
        }
        // Once the offsets have reached the gait's table, sum loads over
        // whole strides (from one wrap of the cycle to another).
        let settled = b.gait.offsets == b.gait.kind.offsets().map(|o| o * 1000);
        let wrapped = b.gait.cycle < before.gait.cycle && matches!(before.mode, Mode::Walk { .. });
        // Over every whole stride of the settled gait, from the first wrap
        // to the last.
        if wrapped && settled {
            match acc.as_mut() {
                Some(a) if a.3 == b.gait.kind => { a.4 += 1; a.5 = (a.0, a.1) }
                _ => {
                    if let Some((_, _, top, kind, strides, (n, sum))) = acc.take() {
                        if strides >= 2 { seen.sums.push((n, sum, top)); seen.peaks.push((kind, peak.0, peak.1)) }
                    }
                    acc = Some((0, 0, 0, b.gait.kind, 0, (0, 0)));
                    peak = (0, 0);
                }
            }
        }
        if !settled || !matches!(b.mode, Mode::Walk { .. }) {
            if let Some((_, _, top, kind, strides, (n, sum))) = acc.take() {
                if strides >= 2 { seen.sums.push((n, sum, top)); seen.peaks.push((kind, peak.0, peak.1)) }
            }
        }
        if let Some(a) = acc.as_mut() {
            a.0 += 1;
            a.1 += total as i128;
            a.2 = a.2.max(total);
            // The largest foot's force over its share of the weight.
            let c = walk::contacts(b);
            // The half-sine's peak holds at a steady β. While β shortens, a stance is
            // pressed harder. Known gap (24 Dec 2026, owner WO24): by how much a real
            // animal's is, speeding up, no figure was looked for; no more than 15 %
            // over the half-sine is our own check that it stays sane (seen: 6 %).
            for k in 0..4 {
                let f = stance_force(wt, &c, k);
                let r = (f as i128 * 1_000_000 / (wt as i128 * c.share[k] as i128)) as i64;
                if c.duty == c.duty_was { if r > peak.0 { peak = (r, c.duty / 1000) } }
                else {
                    let most = std::f64::consts::PI / 2.0 / (c.duty.min(c.duty_was) as f64 / 1e6);
                    assert!((r as f64 / 1000.0) < most * 1.15, "foot {k} at {r} ‰ of its share, β {} from {}, half-sine {most:.2}, tick {tick}", c.duty, c.duty_was);
                }
            }
        }
    }
    if let Some((_, _, top, kind, strides, (n, sum))) = acc.take() {
        if strides >= 2 { seen.sums.push((n, sum, top)); seen.peaks.push((kind, peak.0, peak.1)) }
    }
    eprintln!("{build:?}: gaits {:?}, {} plants, {} flight ticks", seen.gaits, seen.plants, seen.flight);
    for ((n, sum, top), (kind, p, duty)) in seen.sums.iter().zip(&seen.peaks) {
        eprintln!("  {kind:?}: whole strides over {n} ticks, mean load {:.4} W, top tick {:.2} W, foot peak {:.2} × share·W (half-sine π/2β = {:.2}, β {duty}‰)",
            *sum as f64 / *n as f64 / bodies.list[0].weight_un() as f64, *top as f64 / bodies.list[0].weight_un() as f64, *p as f64 / 1000.0, std::f64::consts::PI / 2.0 / (*duty as f64 / 1000.0));
    }
    seen
}

fn assert_strides(seen: &Seen, w: i64, kinds: &[GaitKind]) {
    for k in kinds { assert!(seen.gaits.contains(k), "gait {k:?} never reached: {:?}", seen.gaits) }
    for k in kinds { assert!(seen.peaks.iter().any(|p| p.0 == *k), "no whole settled stride in {k:?}") }
    for ((n, sum, _), (kind, peak, duty)) in seen.sums.iter().zip(&seen.peaks) {
        // Whole strides' ticks average the weight (to under 3 %: the ticks
        // don't split a stride exactly).
        let mean = *sum as f64 / *n as f64 / w as f64;
        assert!((mean - 1.0).abs() < 0.03, "{kind:?}: stride mean {mean}");
        // Each foot peaks near the half-sine's (π/2)/β of its share: a
        // tick books the mean over its stretch, so a stance only a tick or
        // two long (a fast gallop) shows less than the peak.
        let want = std::f64::consts::PI / 2.0 / (*duty as f64 / 1000.0);
        let got = *peak as f64 / 1000.0;
        // (0.85 and 0.5 are our own checks, not measured figures.)
        let floor = if *duty >= 300 { 0.85 } else { 0.5 };
        assert!(got < want * 1.01 && got > want * floor && got > 1.2, "{kind:?}: foot peak {got} vs {want}");
    }
}

#[test]
fn a_deer_walks_trots_and_gallops_over_rough_ground() {
    // 1 m/s (Fr 0.19): walk; 2.5 m/s (Fr 1.2): trot; 7 m/s (Fr 9): gallop.
    let seen = run(Build::DEER, scene(true), [1_000, 2_500, 7_000], 140);
    let w = (25 * KG as i128 * 980_665 / 100_000_000) as i64;
    assert_strides(&seen, w, &[GaitKind::Walk, GaitKind::Trot, GaitKind::Transverse]);
    assert_eq!(seen.gaits, vec![GaitKind::Walk, GaitKind::Trot, GaitKind::Transverse, GaitKind::Trot, GaitKind::Walk], "up in order, and down again as it slows to its goal: no flicker");
    assert!(seen.flight > 0, "a gallop has flight");
    assert!(seen.plants > 100);
    // Re-asked twice (Interrupted), then it arrives and stands.
    let ends: Vec<&Outcome> = seen.outcomes.iter().map(|o| &o.1).collect();
    assert_eq!(ends.iter().filter(|o| ***o == Outcome::Interrupted).count(), 2, "{ends:?}");
    assert!(ends.contains(&&Outcome::Arrived) || ends.contains(&&Outcome::Blocked), "{ends:?}");
}

#[test]
fn a_fox_walks_trots_and_gallops_over_rough_ground() {
    // 0.6 m/s (Fr 0.12), 1.8 m/s (Fr 1.1), 5 m/s (Fr 8.5).
    let seen = run(Build::FOX, scene(true), [600, 1_800, 5_000], 160);
    let w = (6 * KG as i128 * 980_665 / 100_000_000) as i64;
    assert_strides(&seen, w, &[GaitKind::Walk, GaitKind::Trot, GaitKind::Rotary]);
    assert_eq!(seen.gaits, vec![GaitKind::Walk, GaitKind::Trot, GaitKind::Rotary, GaitKind::Trot, GaitKind::Walk]);
}

#[test]
fn a_hare_hops_half_bounds_and_gallops_over_rough_ground() {
    // 1 m/s (Fr 0.42): hop; 2.5 m/s (Fr 2.7): half-bound; 6 m/s (Fr 15):
    // rotary gallop (Build::HARE's ladder).
    let seen = run(Build::HARE, scene(true), [1_000, 2_500, 6_000], 80);
    let w = (3_500_000_000i128 * 980_665 / 100_000_000) as i64;
    assert_strides(&seen, w, &[GaitKind::Hop, GaitKind::HalfBound, GaitKind::Rotary]);
    assert_eq!(seen.gaits, vec![GaitKind::Hop, GaitKind::HalfBound, GaitKind::Rotary, GaitKind::HalfBound, GaitKind::Hop], "up in order, and down again as it slows to its goal: no flicker");
    // (No whole tick without a foot down: at 6 m/s a hare's stride is
    // ~4 ticks, so every tick's stretch of it touches some stance.)
}

#[test]
fn the_gait_switches_with_hysteresis_and_blends_its_offsets() {
    let q = *Build::DEER.quad().unwrap();
    use fv_body::walk::choose_gait;
    assert_eq!(choose_gait(&q, GaitKind::Walk, 399), GaitKind::Walk);
    assert_eq!(choose_gait(&q, GaitKind::Walk, 400), GaitKind::Trot);
    assert_eq!(choose_gait(&q, GaitKind::Trot, 330), GaitKind::Trot, "down only below 80 %");
    assert_eq!(choose_gait(&q, GaitKind::Trot, 310), GaitKind::Walk);
    assert_eq!(choose_gait(&q, GaitKind::Walk, 3_000), GaitKind::Transverse);
    assert_eq!(choose_gait(&q, GaitKind::Transverse, 2_100), GaitKind::Transverse);
    assert_eq!(choose_gait(&q, GaitKind::Transverse, 1_900), GaitKind::Trot);
    assert_eq!(choose_gait(&q, GaitKind::Transverse, 100), GaitKind::Walk);
    // Walk → trot on flat ground: offsets move at most OFFSET_STEP a tick,
    // the shorter way (RF 750 → 1000, not back to 0), and β likewise.
    let mut sim = Sim::new(scene(false), Sky::NIGHT);
    let mut bodies = Bodies::default();
    let id = bodies.place(cells(5), cells(6), cells(30), Build::DEER, &sim.world);
    bodies.act(id, Act::WalkTo { goal: [400 * DM, 6 * DM], speed: mm_s(1_000) }, &mut sim);
    for _ in 0..30 { clock(&mut sim); bodies.step(&mut sim); }
    bodies.act(id, Act::WalkTo { goal: [400 * DM, 6 * DM], speed: mm_s(2_500) }, &mut sim);
    let mut last = bodies.list[0].gait;
    let mut moved_rf = 0;
    for tick in 0..40 {
        clock(&mut sim);
        bodies.step(&mut sim);
        let g = bodies.list[0].gait;
        for k in 0..4 {
            let d = (g.offsets[k] - last.offsets[k]).rem_euclid(GAIT_P);
            let d = d.min(GAIT_P - d);
            assert!(d <= walk::OFFSET_STEP, "foot {k} jumped {d} at tick {tick}");
        }
        if g.offsets[RF] != last.offsets[RF] { moved_rf += 1; assert!(g.offsets[RF] > last.offsets[RF] || g.offsets[RF] == 0, "RF the short way") }
        assert!((g.duty - last.duty).abs() <= walk::DUTY_STEP);
        last = g;
    }
    assert_eq!(last.kind, GaitKind::Trot);
    assert_eq!(last.offsets, [0, 500_000, 500_000, 0], "blended into the trot");
    assert_eq!(moved_rf, 10, "250‰ at 25‰ a tick");
}

#[test]
fn a_standing_animal_puts_its_weight_on_its_four_feet_exactly() {
    let mut sim = Sim::new(scene(false), Sky::NIGHT);
    let mut bodies = Bodies::default();
    let id = bodies.place(cells(10), cells(6), cells(30), Build::DEER, &sim.world);
    for tick in 0..30 {
        clock(&mut sim);
        bodies.step(&mut sim);
        check(&sim, &bodies, tick);
        let b = &bodies.list[0];
        let total: i64 = bodies.loads.iter().map(|l| l.1).sum();
        assert_eq!(total, b.weight_un());
        // Fore feet carry 0.3 each, hind 0.2 each (four separate cells).
        let fore: i64 = [LF, RF].iter().map(|&k| bodies.loads.iter().find(|l| l.0 == b.foot(k).unwrap().cell).unwrap().1).sum();
        assert!((fore * 1000 / total - 600).abs() <= 1, "fore share {}", fore * 1000 / total);
    }
    // Basal heat by Kleiber: 25 kg → 3.39 × 25^0.75 ≈ 38 W.
    let w = fv_body::units::joules(bodies.list[0].basal_q()) / 0.05;
    assert!((w - 37.9).abs() < 1.0, "{w} W");
    // Four feet don't climb or carry.
    assert_eq!(bodies.act(id, Act::ClimbTo { goal: [0, 0, 0] }, &mut sim), Some(Outcome::Refused));
    let p = bodies.place(cells(14), cells(6), cells(30), Build::PERSON, &sim.world);
    assert_eq!(bodies.act(p, Act::Carry { partner: id }, &mut sim), Some(Outcome::Refused));
    // Its figure is a quadruped's.
    let f = &bodies.figures(Some(&sim.world), 30, 0.0)[0];
    assert_eq!(f.plan, fv_draw::Plan::Quadruped);
    assert_eq!(f.joints.len(), fv_draw::quadruped::COUNT);
}

#[test]
fn cost_of_transport_follows_taylor_heglund_and_maloiy() {
    // 10.7·M^−0.316 J/kg/m.
    for (kg, want) in [(25.0f64, 3.87), (6.0, 6.07), (0.03, 32.4), (200.0, 2.01)] {
        let got = walk::cot_mj_per_kg_m((kg * 1e9) as i64) as f64 / 1000.0;
        assert!((got / want - 1.0).abs() < 0.02, "{kg} kg: {got} vs {want}");
    }
    // A deer trotting 40 m on the flat: about 3.9 J/kg/m × 25 kg × 40 m
    // (3.9 kJ) plus the postural term (~20 W), over its basal heat.
    let mut sim = Sim::new(scene(false), Sky::NIGHT);
    let mut bodies = Bodies::default();
    let id = bodies.place(cells(5), cells(6), cells(30), Build::DEER, &sim.world);
    bodies.act(id, Act::WalkTo { goal: [405 * DM, 6 * DM], speed: mm_s(2_500) }, &mut sim);
    let s0 = bodies.list[0].store;
    let mut ticks = 0;
    loop {
        clock(&mut sim);
        let out = bodies.step(&mut sim);
        ticks += 1;
        if out.iter().any(|o| o.1 == Outcome::Arrived) { break }
        assert!(ticks < 1_000);
    }
    let spent = fv_body::units::joules(s0 - bodies.list[0].store) - fv_body::units::joules(bodies.list[0].basal_q()) * ticks as f64;
    eprintln!("deer, 40 m at 2.5 m/s: {spent:.0} J over {ticks} ticks ({:.2} J/kg/m all in)", spent / 25.0 / 40.0);
    assert!(spent > 3.87 * 25.0 * 40.0 && spent < 3.87 * 25.0 * 40.0 * 1.3, "{spent}");
}

#[test]
fn an_animal_restored_from_a_checkpoint_mid_gallop_steps_the_same() {
    let mut sim = Sim::new(scene(true), Sky::NIGHT);
    let mut bodies = Bodies::default();
    let d = bodies.place(cells(5), cells(4), cells(30), Build::DEER, &sim.world);
    let f = bodies.place(cells(5), cells(8), cells(30), Build::FOX, &sim.world);
    bodies.act(d, Act::WalkTo { goal: [400 * DM, 4 * DM], speed: mm_s(7_000) }, &mut sim);
    bodies.act(f, Act::WalkTo { goal: [400 * DM, 8 * DM], speed: mm_s(1_800) }, &mut sim);
    for _ in 0..40 { clock(&mut sim); bodies.step(&mut sim); }
    assert!(bodies.list[0].gait.kind == GaitKind::Transverse && bodies.list[1].gait.kind == GaitKind::Trot);
    let mut copy = fv_core::checkpoint::import(&fv_core::checkpoint::export(&sim));
    let mut cb = save::decode(&save::encode(&bodies)).unwrap();
    assert_eq!(cb.list, bodies.list);
    for t in 0..60 {
        clock(&mut sim);
        let a = bodies.step(&mut sim);
        clock(&mut copy);
        let b = cb.step(&mut copy);
        assert_eq!(a, b, "tick {t}");
        assert_eq!(save::encode(&cb), save::encode(&bodies), "tick {t}");
        assert_eq!(copy.hash(), sim.hash());
    }
}

#[test]
fn an_animal_steps_off_a_drop_falls_lands_and_stands_on_four_feet() {
    let mut w = scene(false);
    // A ledge 1 m high (10 cells: past a fox's 6-cell step down) up to x = 30.
    let stone = Cell::solid_of(STONE, 1000, 2, celsius(15), &w.subs.clone());
    for x in 0..30 { for y in 0..NY { for z in 4..14 { common::set(&mut w, x, y, z, stone) } } }
    bond_all(&mut w, natural_bonds);
    let mut sim = Sim::new(w, Sky::NIGHT);
    let mut bodies = Bodies::default();
    let id = bodies.place(cells(10), cells(6), cells(30), Build::FOX, &sim.world);
    bodies.act(id, Act::WalkTo { goal: [50 * DM, 6 * DM], speed: mm_s(1_000) }, &mut sim);
    let mut seen = Vec::new();
    for tick in 0..300 {
        clock(&mut sim);
        for o in bodies.step(&mut sim) { seen.push(o.1.clone()) }
        check(&sim, &bodies, tick);
        let b = &bodies.list[0];
        if matches!(b.mode, Mode::Fall { .. }) { assert_eq!(b.plants().count(), 0) }
        if seen.last() == Some(&Outcome::Up) && b.mode == Mode::Stand { break }
    }
    assert!(seen.iter().any(|o| matches!(o, Outcome::Fell { .. })), "{seen:?}");
    assert_eq!(seen.last(), Some(&Outcome::Up), "{seen:?}");
    assert_eq!(bodies.list[0].plants().count(), 4);
    assert_eq!(bodies.list[0].pos[2], 4 * DM, "on the ground below");
}

// ── People: load peaks ───────────────────────────────────────────────────

/// A person on flat ground at `speed`: per-tick load totals over whole
/// strides (from one left-foot plant to another), as (mean, peak, flight
/// ticks), in body weights.
fn person(speed_mm_s: i64) -> (f64, f64, usize) {
    let mut sim = Sim::new(scene(false), Sky::NIGHT);
    let mut bodies = Bodies::default();
    let id = bodies.place(cells(5), cells(6), cells(30), Build::PERSON, &sim.world);
    bodies.act(id, Act::WalkTo { goal: [400 * DM, 6 * DM + 50_000], speed: mm_s(speed_mm_s) }, &mut sim);
    let (mut n, mut sum, mut top, mut flight, mut strides) = (0u64, 0i128, 0i64, 0usize, 0);
    let mut started = false;
    for tick in 0..400 {
        clock(&mut sim);
        let swing = bodies.list[0].swing;
        bodies.step(&mut sim);
        check(&sim, &bodies, tick);
        let b = &bodies.list[0];
        if !matches!(b.mode, Mode::Walk { .. }) { break }
        // A stride starts when the left foot is planted.
        if tick > 10 && swing == 0 && b.swing == 1 {
            if started { strides += 1 }
            if strides == 12 { break }
            started = true;
        }
        if started {
            let total: i64 = bodies.loads.iter().map(|l| l.1).sum();
            n += 1;
            sum += total as i128;
            top = top.max(total);
            if total == 0 { flight += 1 }
        }
    }
    let wt = bodies.list[0].weight_un() as f64;
    // Drop the last partial stride's ticks: the loop broke on a plant, so
    // the sum is over whole strides already.
    (sum as f64 / n as f64 / wt, top as f64 / wt, flight)
}

#[test]
fn people_load_the_ground_in_half_sine_peaks_averaging_their_weight() {
    let (mean, peak, flight) = person(1_400);
    eprintln!("walking 1.4 m/s: mean {mean:.4} W, peak {peak:.2} W, {flight} flight ticks");
    assert!((mean - 1.0).abs() < 0.02, "walk mean {mean}");
    assert!(peak > 1.1 && peak < 1.5, "walk peak {peak} (1.0–1.5 BW, Nilsson & Thorstensson 1989)");
    assert_eq!(flight, 0, "a walk always has a foot down");
    let (mean, peak, flight) = person(3_500);
    eprintln!("running 3.5 m/s: mean {mean:.4} W, peak {peak:.2} W, {flight} flight ticks");
    assert!((mean - 1.0).abs() < 0.03, "run mean {mean}");
    assert!(peak > 2.0 && peak < 3.0, "run peak {peak} (2.0–2.9 BW)");
    assert!(flight > 0, "a run has flight");
}

/// Drawn between ticks, no foot of a moving animal or person goes back: one
/// that lands partway through a tick is drawn where it lands, not where it
/// stood a stride ago (a hare's went back 30 cm for up to a tick).
#[test]
fn no_foot_jumps_back_between_ticks() {
    use fv_draw::{biped, quadruped as Q};
    for (what, build, speeds) in [("a hare", Build::HARE, [800, 2_500, 6_000]), ("a fox", Build::FOX, [900, 2_500, 6_000]), ("a roe", Build::DEER, [1_000, 3_000, 8_000]), ("a man", Build::MAN, [1_000, 1_500, 3_500])] {
        let feet: Vec<usize> = if build.quad().is_some() { vec![Q::BL[3], Q::BR[3], Q::FL[3], Q::FR[3]] } else { vec![biped::L_FOOT, biped::R_FOOT] };
        for v in speeds {
            let mut sim = Sim::new(scene(false), Sky::NIGHT);
            let mut bodies = Bodies::default();
            bodies.add(Body::new(1, build, build.mass, [5 * DM, 5 * DM, 4 * DM], build.store_uj()));
            bodies.act(1, Act::WalkTo { goal: [410 * DM, 5 * DM], speed: mm_s(v) }, &mut sim);
            let (mut last, mut back, mut on) = (None::<Vec<f32>>, 0.0f32, 0.0f32);
            for t in 0..80 {
                clock(&mut sim);
                bodies.step(&mut sim);
                // Nor does it weigh on where it stood a stride ago: every load
                // is within half a body and a stride's stance of it.
                if t > 40 { if let Some(q) = build.quad() {
                    let far = bodies.loads.iter().map(|(c, _)| (c[0] * CELL + CELL / 2 - bodies.list[0].pos[0]).abs()).max().unwrap_or(0);
                    let g = &bodies.list[0].gait;
                    let near = q.body / 2 + walk::stride_for(q, mm_s(v), build.leg) * (g.duty / 2 + g.step) / GAIT_P + CELL;
                    assert!(far <= near, "{what} at {v} mm/s, tick {t}: weighs on a cell {far} µm off, {near} at most");
                } }
                for q in 0..4 {
                    let f = bodies.figures(Some(&sim.world), sim.world.tick, q as f32 / 4.0).remove(0);
                    let x: Vec<f32> = feet.iter().map(|&k| f.joints[k][0] * CELL as f32 / 10_000.0).collect();
                    // (It finds its stride first.)
                    if let (Some(l), true) = (&last, t > 40) { for (a, b) in x.iter().zip(l) { back = back.max(b - a); on = on.max(a - b) } }
                    last = Some(x);
                }
            }
            // How far it goes itself in a quarter tick, cm.
            let own = v as f32 / 800.0;
            eprintln!("{what} at {v} mm/s: a foot goes {back:.1} cm back, {on:.1} cm on in a quarter tick; the body {own:.1}");
            assert!(back < 3.0, "{what} at {v} mm/s: a foot jumps {back} cm back");
        }
    }
}

/// Through every change of gait, each time a foot comes down it is planted
/// once, further on than before, and loaded once with its share of a stride's
/// weight; and no foot goes back in its stride.
#[test]
fn a_change_of_gait_plants_and_loads_each_foot_once() {
    for (what, build, speeds) in [("a roe", Build::DEER, [1_000, 2_500, 8_000, 2_500, 1_000]), ("a fox", Build::FOX, [900, 2_000, 7_000, 2_000, 900]), ("a hare", Build::HARE, [600, 3_000, 9_000, 3_000, 600])] {
        let mut sim = Sim::new(scene(false), Sky::NIGHT);
        let mut bodies = Bodies::default();
        let id = bodies.place(cells(5), cells(6), cells(30), build, &sim.world);
        let mut last = bodies.list[0].clone();
        // Each foot's load since it came down, in shares of a stride's weight.
        let mut carried = [None::<f64>; 4];
        let (mut least, mut most, mut downs, mut blended) = (f64::MAX, 0f64, 0, 0);
        for v in speeds {
            bodies.act(id, Act::WalkTo { goal: [600 * DM, 6 * DM], speed: mm_s(v) }, &mut sim);
            for tick in 0..40 {
                clock(&mut sim);
                bodies.step(&mut sim);
                let b = bodies.list[0].clone();
                assert!(matches!(b.mode, Mode::Walk { .. }), "{what} at {v} mm/s, tick {tick}: {:?}", b.mode);
                let c = walk::contacts(&b);
                let blending = b.gait.offsets != last.gait.offsets;
                blended += blending as u32;
                for k in 0..4 {
                    let (was, u) = (foot_phase(&last.gait, k).0, c.u[k]);
                    assert_eq!((u - was).rem_euclid(GAIT_P), c.went[k] % GAIT_P, "{what}, foot {k}: what it went on by, tick {tick}");
                    let (from, at) = (last.foot(k).unwrap(), b.foot(k).unwrap());
                    if u < c.went[k] {
                        assert!(at.at[0] > from.at[0], "{what} at {v} mm/s, tick {tick}: foot {k} came down {} µm back", from.at[0] - at.at[0]);
                        if let Some(l) = carried[k] { least = least.min(l); most = most.max(l); downs += 1 }
                        carried[k] = Some(0.0);
                    } else {
                        assert_eq!(at, from, "{what} at {v} mm/s, tick {tick}: foot {k} moved without coming down");
                    }
                    if let Some(l) = carried[k].as_mut() {
                        *l += stance_force(1_000_000_000, &c, k) as f64 / 1e9 * c.step as f64 / GAIT_P as f64 / (c.share[k] as f64 / 1000.0);
                    }
                }
                last = b;
            }
        }
        eprintln!("{what}: {downs} footfalls, {blended} ticks changing gait, each loaded {least:.3} to {most:.3} of its share");
        assert!(downs > 40 && blended > 20);
        assert!(least > 0.97 && most < 1.03, "{what}: a footfall was loaded {least:.3} to {most:.3} of its share");
    }
}

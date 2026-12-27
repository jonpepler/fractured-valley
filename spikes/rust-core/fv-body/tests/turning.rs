//! Walking has momentum (`walk::steer`): no body turns, starts or stops at once.

mod common;
use common::DM;
use fv_body::body::*;
use fv_body::units::*;
use fv_body::wild::Posture;
use fv_body::walk::{grip, TURN};
use fv_body::*;
use fv_core::cell::Cell;
use fv_core::rad::Sky;
use fv_core::scene::{bond_all, natural_bonds};
use fv_core::sim::Sim;
use fv_core::substance::*;
use fv_core::units::celsius;

fn field(n: usize) -> Sim {
    let mut w = common::world(n, n, 16, 7, celsius(15));
    let soil = Cell::solid_of(SOIL, 1000, 100, celsius(15), &w.subs);
    for z in 0..2 { for y in 0..n { for x in 0..n { common::set(&mut w, x, y, z, soil) } } }
    bond_all(&mut w, natural_bonds);
    Sim::new(w, Sky::NIGHT)
}

fn at(build: Build, x: i64, y: i64) -> Bodies {
    let mut b = Bodies::default();
    b.add(Body::new(1, build, build.mass, [x * DM, y * DM, 2 * DM], build.store_uj()));
    b
}

/// Walks to `goal` (new ones at the ticks given), and checks every tick that
/// its velocity and its heading changed by no more than they may. Returns the
/// ticks it took and the furthest it went from the straight way, µm.
fn go(sim: &mut Sim, bodies: &mut Bodies, goals: &[(u32, [i64; 2])], speed: i64, what: &str) -> u32 {
    let mut was = bodies.list[0].clone();
    for t in 0..4_000 {
        for (when, g) in goals { if *when == t { bodies.act(1, Act::WalkTo { goal: *g, speed }, sim); } }
        sim.world.tick += 1;
        let out = bodies.step(sim);
        let b = &bodies.list[0];
        assert_eq!(b.gap(), (0, 0));
        let done = out.iter().any(|o| o.1 == Outcome::Arrived);
        let dv = [b.vel[0] - was.vel[0], b.vel[1] - was.vel[1]];
        let dv = isqrt((dv[0] as i128).pow(2) + (dv[1] as i128).pow(2)) as i64;
        // (Stopping, it takes its last step in.)
        let grip = grip(b);
        assert!(dv <= grip + 2 || done && dv <= 2 * grip, "{what}, tick {t}: {dv} of {grip}");
        let dot = b.facing[0] * was.facing[0] + b.facing[1] * was.facing[1];
        assert!(dot * 65_536 / 1_000_000 >= TURN[0] - 300, "{what}, tick {t}: turned from {:?} to {:?}", was.facing, b.facing);
        assert!(!out.iter().any(|o| o.1 == Outcome::Blocked), "{what}: blocked");
        if done { assert_eq!([b.pos[0], b.pos[1]], goals.last().unwrap().1); return t }
        was = b.clone();
    }
    panic!("{what}: never got there, at {:?}", bodies.list[0].pos);
}

/// WO30's cases: a hare doubling back at 6 m/s, turning a corner at 2.5, a fox
/// setting off to what is behind it; and a person.
#[test]
fn nobody_turns_at_once() {
    let mut sim = field(200);
    for (what, build, speed, goals) in [
        ("a hare doubling back", Build::HARE, 6_000, vec![(0, [180 * DM, 100 * DM]), (30, [20 * DM, 100 * DM])]),
        ("a hare at a corner", Build::HARE, 2_500, vec![(0, [180 * DM, 100 * DM]), (40, [100 * DM, 180 * DM])]),
        ("a fox off to what is behind", Build::FOX, 1_000, vec![(0, [80 * DM, 100 * DM])]),
        ("a man turning back", Build::MAN, 1_400, vec![(0, [180 * DM, 100 * DM]), (40, [60 * DM, 100 * DM])]),
        ("a roe running round", Build::DEER, 9_000, vec![(0, [180 * DM, 100 * DM]), (20, [100 * DM, 180 * DM])]),
    ] {
        let mut bodies = at(build, 100, 100);
        let t = go(&mut sim, &mut bodies, &goals, mm_s(speed), what);
        eprintln!("{what}: {:.1} s", t as f64 / 20.0);
    }
}

/// Whatever is asked, it gets there: near and far, any way, slow and fast, and
/// about as soon as before when the way is straight.
#[test]
fn it_always_gets_there() {
    let mut sim = field(120);
    for (build, speeds) in [(Build::MAN, [300, 1_400, 6_000]), (Build::HARE, [500, 2_500, 12_000]), (Build::GREAT_TIT, [100, 300, 500])] {
        for speed in speeds { for (dx, dy) in [(1, 0), (0, 37), (-3, 1), (-200, 20), (400, 400), (3_000, -50), (-2_500, 3_100)] {
            let mut bodies = at(build, 60, 60);
            let goal = [60 * DM + dx * 1_000, 60 * DM + dy * 1_000];
            let t = go(&mut sim, &mut bodies, &[(0, goal)], mm_s(speed), &format!("{dx},{dy} mm at {speed} mm/s"));
            // Setting off, turning round, stopping: 3 s is our own check, not a figure.
            let straight = (((dx * dx + dy * dy) as f64).sqrt() / speed as f64 * 20.0) as u32;
            assert!(t <= straight + 60, "{dx},{dy} at {speed}: {t} ticks, {straight} straight");
        } }
    }
}

/// Into a side passage 1 m wide, between walls. Who goes to the junction and
/// then on is never stopped, at any speed. Who is running past it and is sent
/// to the side passage's end as soon as that is in sight goes too far, up
/// against the wall beyond ([`Outcome::Blocked`]: the far end is out of sight
/// from there); at a walk nobody does. Sent back to the junction, all get there. Nobody is ever in a wall.
#[test]
fn into_a_side_passage() {
    let mut sim = field(100);
    let brick = Cell::solid_of(BRICK, 1000, 0, celsius(15), &sim.world.subs);
    // Along x from 1 m to 9 m; off it, from 5 m to 6 m, along y to 7 m.
    let open = |x: i64, y: i64| (10..90).contains(&x) && (20..30).contains(&y) || (50..60).contains(&x) && (20..70).contains(&y);
    for z in 2..14 { for y in 0..100 { for x in 0..100 { if !open(x as i64, y as i64) { common::set(&mut sim.world, x, y, z, brick) } } } }
    bond_all(&mut sim.world, natural_bonds);
    let (junction, past, end) = ([55 * DM, 25 * DM], [85 * DM, 25 * DM], [55 * DM, 65 * DM]);
    for (what, build, speed, too_far) in [
        ("a man walking", Build::MAN, 1_400, false), ("a man running", Build::MAN, 5_000, true),
        ("a hare hopping", Build::HARE, 1_500, false), ("a hare flat out", Build::HARE, 9_000, true),
        ("a roe walking", Build::DEER, 1_000, false), ("a roe running", Build::DEER, 8_000, true),
    ] {
        for running_past in [false, true] {
            let mut bodies = at(build, 12, 25);
            let mut goal = if running_past { past } else { junction };
            bodies.act(1, Act::WalkTo { goal, speed: mm_s(speed) }, &mut sim);
            let (mut blocked, mut there) = (0, None);
            for t in 0..600 {
                sim.world.tick += 1;
                let out = bodies.step(&mut sim);
                let b = &bodies.list[0];
                assert_eq!(b.gap(), (0, 0));
                assert!(open(b.pos[0].div_euclid(DM), b.pos[1].div_euclid(DM)) && b.pos[2] == 2 * DM, "{what}: in the wall at {:?}, tick {t}", b.pos);
                let next = if out.iter().any(|o| o.1 == Outcome::Blocked) { blocked += 1; Some(junction) }
                    else if out.iter().any(|o| o.1 == Outcome::Arrived) { if goal == end { there = Some(t); break } Some(end) }
                    // (In sight from just past the near corner.)
                    else if goal == past && b.pos[0] >= 51 * DM { Some(end) } else { None };
                if let Some(g) = next { goal = g; bodies.act(1, Act::WalkTo { goal, speed: mm_s(speed) }, &mut sim); }
            }
            eprintln!("{what}, {}: there after {there:?} ticks, up against a wall {blocked} times", if running_past { "running past" } else { "by the junction" });
            assert!(there.is_some(), "{what}: never got there: {:?}", bodies.list[0].pos);
            assert_eq!(blocked, (running_past && too_far) as u32, "{what}, running past: {running_past}");
        }
    }
}

/// A body that turns steps round with it, at a standstill too: no foot is left
/// far from under its hip, each time one comes down it is under it, and its
/// weight is on the ground all the while. (WO30 saw a fox set off to what was
/// behind it with all four feet left where they were.)
#[test]
fn its_feet_step_round_as_it_turns() {
    use fv_body::walk::{foot_phase, hip, stride_for};
    let mut sim = field(200);
    for (what, build, speed) in [("a fox", Build::FOX, 1_000), ("a hare", Build::HARE, 1_500), ("a roe", Build::DEER, 1_200), ("a roe running", Build::DEER, 5_000), ("a man", Build::MAN, 1_400), ("a child", Build::villager(true, 5), 1_000), ("a tit", Build::GREAT_TIT, 300)] {
        // Off to what is right behind it, and behind it to either side.
        for (dx, dy) in [(-60, 0), (-40, 30), (-40, -30)] {
            let mut bodies = at(build, 100, 100);
            bodies.act(1, Act::WalkTo { goal: [(100 + dx) * DM, (100 + dy) * DM], speed: mm_s(speed) }, &mut sim);
            let (mut worst, mut steps, mut sum, mut n, mut last) = (0.0f64, 0, 0i64, 0, bodies.list[0].clone());
            // The longest it weighs nothing while it goes nowhere, and at all, ticks.
            let (mut none, mut none_still, mut most_none) = (0, 0, 0);
            for _ in 0..30 {
                sim.world.tick += 1;
                bodies.step(&mut sim);
                let b = &bodies.list[0];
                assert_eq!(b.gap(), (0, 0));
                let weighs = bodies.loads.iter().map(|l| l.1).sum::<i64>();
                none = if weighs == 0 { none + 1 } else { 0 };
                most_none = most_none.max(none);
                if weighs == 0 && b.vel == [0; 3] { none_still += 1 }
                if b.turn != 0 {
                    sum += bodies.loads.iter().map(|l| l.1).sum::<i64>();
                    n += 1;
                    let (f, l) = (b.facing, [-b.facing[1], b.facing[0]]);
                    let feet = if build.quad().is_some() { 0..4 } else { 0..2 };
                    for k in feet {
                        let (a, c) = build.quad().map_or((0, if k == 0 { 100_000 } else { -100_000 }), |q| hip(q, k));
                        let p = if build.quad().is_some() { b.foot(k) } else { b.feet[k] };
                        let was = if build.quad().is_some() { last.foot(k) } else { last.feet[k] };
                        steps += (p != was) as u32;
                        // (One in the air is on its way there.)
                        if if build.quad().is_some() { !foot_phase(&b.gait, k).1 } else { b.swing == k } { continue }
                        if let Some(p) = p {
                            let off = [0, 1].map(|i| (p.at[i] - b.pos[i]) as f64 - (f[i] * a + l[i] * c) as f64 / 1000.0);
                            worst = worst.max(off[0].hypot(off[1]) / 1e6);
                        }
                    }
                }
                last = b.clone();
            }
            let stride = build.quad().map_or(walk::stride(mm_s(speed), build.leg), |q| stride_for(q, mm_s(speed), build.leg)) as f64 / 1e6;
            let load = sum as f64 / n as f64 / last.weight_un() as f64;
            eprintln!("{what} to {dx},{dy}: {n} ticks turning, {steps} steps, a foot at most {worst:.2} m from under it (stride {stride:.2} m), load {load:.2} of its weight, none for {none_still} ticks standing, {most_none} in a row at all");
            assert_eq!(none_still, 0, "{what}: it weighs on the ground while it turns on the spot");
            // A bird doesn't step for turning yet (`walk::sweep`, dated gap): only its
            // weight is checked. It is in the air between hops, 0.2 s at most.
            assert!(most_none <= if build.wing().is_some() { 4 } else { 0 }, "{what}: {most_none} ticks in a row off the ground");
            if build.wing().is_some() { continue }
            // Our own checks that the rule holds, set just past what is seen, not measured
            // figures: a foot no more than 0.55 of a stride from under its hip (a roe's
            // gets to 0.53; going straight at a steady walk it would be β/2, about 0.35),
            // three steps or more, and its load over the turn, which isn't a whole number
            // of strides, its weight within a tenth. Known gap (24 Dec 2026, owner WO24):
            // a foot lands where the turn so far would have it, not ahead round it by as
            // much as it goes on to turn, so it ends further out than in a straight walk.
            assert!(worst <= 0.55 * stride, "{what}: a foot {worst} m from under it");
            assert!(steps >= 3 && (load - 1.0).abs() < 0.1, "{what}: {steps} steps, {load} of its weight");
        }
    }
}

/// Drawn between ticks, a turning body goes steadily round from where it faces at one
/// to where it faces at the next, never past it and back. (WO30 saw it swing 6° past.)
#[test]
fn a_turn_is_drawn_without_swinging_past() {
    // (A second field to step a copy of the body ahead in.)
    let (mut sim, mut ahead) = (field(200), field(200));
    for (what, build, speed, first, then) in [
        ("a fox off to what is behind", Build::FOX, 1_000, None, [40, 100]), ("a man off to what is behind", Build::MAN, 1_400, None, [40, 100]),
        ("a hare at a corner", Build::HARE, 2_500, Some([180, 100]), [100, 180]), ("a fox at a corner", Build::FOX, 1_000, Some([180, 100]), [100, 180]),
        ("a hare doubling back", Build::HARE, 6_000, Some([180, 100]), [20, 100]),
    ] {
        let mut bodies = at(build, 100, 100);
        let to = |g: [i64; 2]| Act::WalkTo { goal: g.map(|v| v * DM), speed: mm_s(speed) };
        if let Some(g) = first { bodies.act(1, to(g), &mut sim); for _ in 0..30 { sim.world.tick += 1; bodies.step(&mut sim); } }
        bodies.act(1, to(then), &mut sim);
        let (mut most, mut turned) = (0.0f32, 0.0f32);
        let faces = |b: &Bodies, tick: u64, frac: f32| { let f = b.figures(None, tick, frac).remove(0).facing; f[1].atan2(f[0]) };
        // (The way from one heading to another, the short way round.)
        let from = |a: f32, b: f32| (b - a + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU) - std::f32::consts::PI;
        for _ in 0..100 {
            sim.world.tick += 1;
            bodies.step(&mut sim);
            let t = sim.world.tick;
            let before = bodies.clone();
            let h: Vec<f32> = [0.0, 0.33, 0.67, 0.99].iter().map(|&q| faces(&before, t, q)).collect();
            let mut after = before.clone();
            ahead.world.tick = sim.world.tick + 1;
            after.step(&mut ahead);
            let end = faces(&after, t + 1, 0.0);
            let all = from(h[0], end);
            turned += all.abs();
            for w in &h[1..] {
                let on = from(h[0], *w);
                // How far past the end, or back from the start.
                let past = if all >= 0.0 { (on - all).max(-on) } else { (all - on).max(on) };
                most = most.max(past);
            }
        }
        eprintln!("{what}: turned {:.0}° in all, drawn at most {:.2}° past", turned.to_degrees(), most.to_degrees());
        assert!(turned > 1.4 && most.to_degrees() < 0.2, "{what}: {} past", most.to_degrees());
    }
}

/// When the next tick doesn't go as was drawn (told to stop or to go another way, up
/// against a wall, the ground gone from under it), the picture doesn't jump: it goes on
/// from how it was drawn, and is the body's own by the end of that tick. A wall or a hole doesn't change where it faces.
/// (To add, when something can knock a body round, as a hit or a landing might: that
/// case. Nothing does yet, 24 Dec 2026.)
#[test]
fn a_turn_cut_short_is_put_right_at_once() {
    let faces = |b: &Bodies, tick: u64, frac: f32| { let f = b.figures(None, tick, frac).remove(0).facing; f[1].atan2(f[0]).to_degrees() };
    let apart = |a: f32, b: f32| ((b - a + 180.0).rem_euclid(360.0) - 180.0).abs();
    for (what, build) in [("a fox", Build::FOX), ("a man", Build::MAN), ("a hare", Build::HARE)] {
        for how in ["as it was", "told to stop", "told to turn back", "against a wall", "over a hole"] {
            let mut worst = 0.0f32;
            // Cut short at each tick of the turn.
            for when in 1..20 {
                let mut sim = field(40);
                let mut bodies = at(build, 20, 20);
                let to = |x: i64, y: i64| Act::WalkTo { goal: [x * DM, y * DM], speed: mm_s(1_500) };
                bodies.act(1, to(5, 21), &mut sim);
                for _ in 0..when { sim.world.tick += 1; bodies.step(&mut sim); }
                let drawn = faces(&bodies, sim.world.tick, 0.99);
                match how {
                    "told to stop" => { bodies.act(1, Act::Stand, &mut sim); }
                    "told to turn back" => { bodies.act(1, to(35, 19), &mut sim); }
                    "against a wall" => {
                        let brick = Cell::solid_of(BRICK, 1000, 0, celsius(15), &sim.world.subs);
                        for z in 2..12 { for y in 0..40 { common::set(&mut sim.world, 19, y, z, brick) } }
                    }
                    "over a hole" => for z in 0..2 { for y in 15..25 { for x in 15..25 { let air = *sim.world.get(0, 0, sim.world.nz - 1); common::set(&mut sim.world, x, y, z, air) } } },
                    _ => {}
                }
                sim.world.tick += 1;
                bodies.step(&mut sim);
                let b = &bodies.list[0];
                let real = (b.facing[1] as f32).atan2(b.facing[0] as f32).to_degrees();
                let now = faces(&bodies, sim.world.tick, 0.0);
                // (Not told anything, it is as it was drawn anyway.)
                if !how.starts_with("told") { assert!(apart(now, real) < 0.1, "{what} {how} at {when}: drawn {now}, faces {real}") }
                let then = faces(&bodies, sim.world.tick, 1.0);
                sim.world.tick += 1;
                bodies.step(&mut sim);
                let real = (bodies.list[0].facing[1] as f32).atan2(bodies.list[0].facing[0] as f32).to_degrees();
                assert!(apart(then, real) < 0.2, "{what} {how} at {when}: drawn coming to {then}, faces {real}");
                worst = worst.max(apart(drawn, now));
            }
            eprintln!("{what} {how}: put right by at most {worst:.2}°");
            // (9.5° a tick, `TURN`; told to turn back, it had drawn one tick the one way
            // and goes one the other.)
            let most = match how { "as it was" => 0.3, "told to turn back" => 19.2, _ => 9.7 };
            assert!(worst <= most, "{what} {how}: {worst}°");
        }
    }
}

/// Told to do something else on the move, a body brakes within its grip and does
/// it where it stops: a hare at 9 m/s, a man at a walk and a run, a roe. Told to
/// walk on instead, it does; asked twice, it does the last. A save in the middle
/// goes on the same.
#[test]
fn it_brakes_before_it_does_anything_else() {
    let mut sim = field(1_000 / 4);
    let graze = wild::Posture::Graze;
    for (what, build, speed, act, end) in [
        ("a hare running", Build::HARE, 19_000, Act::Stand, Outcome::Stopped),
        ("a man walking", Build::MAN, 1_400, Act::Stand, Outcome::Stopped),
        ("a man running", Build::MAN, 6_000, Act::Posture(wild::Posture::Sit), Outcome::Posed(wild::Posture::Sit)),
        ("a roe running", Build::DEER, 9_000, Act::Posture(graze), Outcome::Posed(graze)),
        ("a tit hopping", Build::GREAT_TIT, 500, Act::Stand, Outcome::Stopped),
    ] {
        let mut bodies = at(build, 10, 100);
        let go = Act::WalkTo { goal: [230 * DM, 100 * DM], speed: mm_s(speed) };
        bodies.act(1, go, &mut sim);
        let run = |sim: &mut Sim, bodies: &mut Bodies, n: usize| { let mut o = Vec::new(); for _ in 0..n { sim.world.tick += 1; o.extend(bodies.step(sim).into_iter().map(|o| o.1)) } o };
        run(&mut sim, &mut bodies, if speed > 10_000 { 30 } else { 40 });
        // (The hare is still speeding up: there is no room here for 19 m/s.)
        let v = bodies.list[0].vel[0];
        let grip = grip(&bodies.list[0]);
        assert!(v > grip, "{what}: only {v}");
        // Asked twice, the last counts.
        assert_eq!(bodies.act(1, Act::Posture(if build.quad().is_some() { wild::Posture::Bedded } else { wild::Posture::Kneel }), &mut sim), if build.wing().is_some() { Some(Outcome::Refused) } else { None }, "{what}");
        assert_eq!(bodies.act(1, act.clone(), &mut sim), None, "{what}");
        let (from, mut was, mut seen, mut ticks) = (bodies.list[0].pos[0], v, Vec::new(), 0);
        let mut copy = save::decode(&save::encode(&bodies)).unwrap();
        while bodies.list[0].next.is_some() {
            seen.extend(run(&mut sim, &mut bodies, 1));
            sim.world.tick -= 1;
            run(&mut sim, &mut copy, 1);
            // (The two share a world, so not their warmth.)
            // (All but its heat: the two share one world, and the air one warms.)
            let of = |b: &Bodies| { let b = &b.list[0]; (b.pos, b.vel, b.facing, b.mode.clone(), b.next.clone(), b.gait, b.phase) };
            assert_eq!(of(&copy), of(&bodies), "{what}: saved while braking");
            let b = &bodies.list[0];
            assert_eq!(b.gap(), (0, 0));
            // (Its last step in ends standing.)
            let most = if b.next.is_some() { grip + 2 } else { 2 * grip };
            assert!(was - b.vel[0] <= most && b.vel[0] <= was, "{what}: from {was} to {}", b.vel[0]);
            was = b.vel[0];
            ticks += 1;
            assert!(ticks < 80, "{what} never stopped");
        }
        // It stopped where its grip takes it, less the tick it moves on by slower.
        let (went, need) = (bodies.list[0].pos[0] - from, v as i128 * v as i128 / (2 * grip as i128));
        eprintln!("{what}: from {:.1} m/s in {:.2} s and {:.2} m", v as f64 * 20.0 / 1e6, ticks as f64 / 20.0, went as f64 / 1e6);
        assert!((went as i128) <= need && went as i128 >= need - v as i128 / 2 - grip as i128, "{what}: {went} of {need} µm");
        seen.extend(run(&mut sim, &mut bodies, 60));
        assert!(!seen.contains(&Outcome::Arrived) && !seen.contains(&Outcome::Blocked), "{what}: {seen:?}");
        assert_eq!(seen.iter().filter(|o| **o == end).count(), 1, "{what}: {seen:?}");
        // Told to walk on while it brakes, it goes on.
        let mut bodies = at(build, 10, 100);
        bodies.act(1, Act::WalkTo { goal: [60 * DM, 100 * DM], speed: mm_s(speed) }, &mut sim);
        run(&mut sim, &mut bodies, 8);
        bodies.act(1, act, &mut sim);
        run(&mut sim, &mut bodies, 1);
        bodies.act(1, Act::WalkTo { goal: [60 * DM, 100 * DM], speed: mm_s(speed) }, &mut sim);
        let o = run(&mut sim, &mut bodies, 400);
        assert!(o.contains(&Outcome::Arrived) && !o.contains(&end), "{what}: {o:?}");
    }
}

/// Told something that is refused at once while it brakes, it still does what it was
/// braking for (it used to forget, run past, come back and say it had arrived).
#[test]
fn what_is_refused_does_not_make_it_forget() {
    let mut sim = field(1_000 / 4);
    let far = 1_000 * DM;
    let still = |b: &fv_body::body::Body| (b.next.clone(), b.turn, b.mode.clone());
    // (A bird turned back from the edge of the world; a man who isn't climbing.)
    for (what, build, speed, bad) in [
        ("a man running", Build::MAN, 6_000, Act::LetGo),
        ("a tit hopping", Build::GREAT_TIT, 500, Act::FlyTo { goal: [far, far, 0] }),
        ("a roe running", Build::DEER, 9_000, Act::ClimbTo { goal: [0; 3] }),
        ("a man told to walk at no speed", Build::MAN, 6_000, Act::WalkTo { goal: [0; 2], speed: 0 }),
    ] {
        let mut bodies = at(build, 10, 100);
        bodies.act(1, Act::WalkTo { goal: [230 * DM, 100 * DM], speed: mm_s(speed) }, &mut sim);
        let mut out = Vec::new();
        for t in 0..160 {
            if t == 40 { assert_eq!(bodies.act(1, Act::Stand, &mut sim), None, "{what}") }
            if t == 41 {
                let was = still(&bodies.list[0]);
                assert_eq!(was.0, Some(Act::Stand), "{what}: braking");
                assert_eq!(bodies.act(1, bad.clone(), &mut sim), Some(Outcome::Refused), "{what}");
                assert_eq!(still(&bodies.list[0]), was, "{what}");
            }
            sim.world.tick += 1;
            out.extend(bodies.step(&mut sim).into_iter().map(|o| o.1));
        }
        assert_eq!(out, [Outcome::Interrupted, Outcome::Stopped], "{what}");
    }
}

/// Told to do on the run what can't be done, it brakes, tries, and is refused where it
/// stops; and one that brakes into a wall is told of the wall.
#[test]
fn it_finds_out_where_it_stops() {
    for (what, wall, act, end) in [
        ("eating from an empty hand", false, Act::Eat { hand: 0 }, vec![Outcome::Interrupted, Outcome::Refused]),
        ("climbing nothing", false, Act::ClimbTo { goal: [230 * DM, 100 * DM, 9 * DM] }, vec![Outcome::Interrupted, Outcome::Refused]),
        ("a wall", true, Act::Stand, vec![Outcome::Interrupted, Outcome::Blocked, Outcome::Stopped]),
    ] {
        let mut sim = field(1_000 / 4);
        let mut bodies = at(Build::MAN, 10, 100);
        bodies.act(1, Act::WalkTo { goal: [230 * DM, 100 * DM], speed: mm_s(6_000) }, &mut sim);
        let mut out = Vec::new();
        for t in 0..160 {
            if t == 40 {
                assert_eq!(bodies.act(1, act.clone(), &mut sim), None, "{what}");
                let x = (bodies.list[0].pos[0] / DM) as usize + 10;
                let soil = *sim.world.get(0, 0, 0);
                if wall { for z in 2..16 { for y in 80..120 { common::set(&mut sim.world, x, y, z, soil) } } }
            }
            sim.world.tick += 1;
            out.extend(bodies.step(&mut sim).into_iter().map(|o| o.1));
        }
        assert_eq!(out, end, "{what}");
    }
}

/// A man running at 7.34 m/s and told to stop does so in about the 6.8 ± 1.1 m and
/// 1.5 ± 0.2 s that athletes did (Harper et al., table 1; `walk::PERSON_GRIP`).
#[test]
fn a_man_stops_as_athletes_do() {
    let mut sim = field(1_000 / 4);
    let mut bodies = at(Build::MAN, 10, 100);
    bodies.act(1, Act::WalkTo { goal: [230 * DM, 100 * DM], speed: mm_s(7_340) }, &mut sim);
    let mut step = |bodies: &mut Bodies| { sim.world.tick += 1; bodies.step(&mut sim) };
    for _ in 0..50 { step(&mut bodies); }
    assert_eq!(bodies.list[0].vel[0], mm_s(7_340));
    let from = bodies.list[0].pos[0];
    let mut other = Sim::new(common::world(4, 4, 4, 7, celsius(15)), Sky::NIGHT);
    assert_eq!(bodies.act(1, Act::Stand, &mut other), None);
    let mut t = 0;
    while !step(&mut bodies).iter().any(|o| o.1 == Outcome::Stopped) { t += 1; assert!(t < 100) }
    let (m, s) = ((bodies.list[0].pos[0] - from) as f64 / 1e6, t as f64 / 20.0);
    eprintln!("stopped in {m:.2} m and {s:.2} s");
    assert!((m - 6.78).abs() <= 1.06 && (s - 1.49).abs() <= 0.18, "{m} m, {s} s");
}

/// What it reaches for, drinks from, climbs or pounces on behind it, a body turns to
/// first, on the spot, its feet stepping round, at no more than [`TURN`] a tick; saved
/// half way it goes on the same; and it does it in the end. What it can't do is still
/// refused at once.
#[test]
fn it_turns_to_what_it_goes_for() {
    let top = 1; // the ground's top row, dm
    // (Its cell nearest to somebody standing past it: they only just reach.)
    let cell = |x: i64, z: i64| [(x + 1) * common::S as i64 - 1, 100 * common::S as i64, (z + 1) * common::S as i64 - 1];
    for (what, build, act, bad) in [
        ("a man reaching", Build::MAN, Act::Take { cell: cell(96, top), hand: 0 }, Act::Take { cell: cell(60, top), hand: 0 }),
        ("a man drinking", Build::MAN, Act::Drink { cell: cell(96, top), mass: 200_000_000 }, Act::Drink { cell: cell(95, top), mass: 1 }),
        ("a man climbing", Build::MAN, Act::ClimbTo { goal: [94 * DM, 100 * DM, 14 * DM] }, Act::ClimbTo { goal: [125 * DM, 100 * DM, 14 * DM] }),
        ("a fox pouncing", Build::FOX, Act::Pounce { target: [88 * DM, 100 * DM, 2 * DM] }, Act::Take { cell: cell(60, top), hand: 0 }),
    ] {
        let mut sim = field(128);
        match act {
            Act::Drink { .. } => { let c = Cell::puddle(CELL / 1000, celsius(8), &sim.world.subs); common::set(&mut sim.world, 96, 100, top as usize, c) }
            Act::ClimbTo { .. } => { let c = Cell::solid_of(STONE, 1000, 2, celsius(15), &sim.world.subs); for z in 2..14 { for y in 80..120 { for x in 80..97 { common::set(&mut sim.world, x, y, z, c) } } } }
            _ => {}
        }
        let mut bodies = at(build, 100, 100);
        bodies.list[0].pos = [100 * DM, 100 * DM + DM / 2, 2 * DM];
        if let Act::ClimbTo { .. } = act { bodies.list[0].pos[0] = 975 * DM / 10 + DM }
        let step = |sim: &mut Sim, bodies: &mut Bodies| -> Vec<Outcome> { sim.world.tick += 1; bodies.step(sim).into_iter().map(|o| o.1).collect() };
        step(&mut sim, &mut bodies);
        assert_eq!(bodies.act(1, bad, &mut sim), Some(Outcome::Refused), "{what}: what can't be done");
        assert_eq!(bodies.list[0].mode, Mode::Stand, "{what}");
        assert_eq!(bodies.act(1, act.clone(), &mut sim), None, "{what}");
        let (from, feet) = (bodies.list[0].pos, bodies.list[0].feet.map(|f| f.map(|f| f.at)));
        // (One the same who only stands there, for what the turn costs.)
        let (mut still, mut spent) = (bodies.clone(), [0i128; 2]);
        still.act(1, Act::Stand, &mut sim);
        let mut turned = 0;
        while bodies.list[0].toward.is_some() {
            let had = [bodies.list[0].store, still.list[0].store];
            let was = bodies.list[0].facing;
            let mut copy = save::decode(&save::encode(&bodies)).unwrap();
            let out = step(&mut sim, &mut bodies);
            sim.world.tick -= 1;
            assert_eq!(step(&mut sim, &mut copy), out, "{what}: saved as it turns");
            // (All but its heat: the two share one world, and the air one warms.)
            let of = |b: &Bodies| { let b = &b.list[0]; (b.pos, b.facing, b.mode.clone(), b.next.clone(), b.toward, b.feet, b.fore, (b.turn, b.phase, b.swing, b.store)) };
            assert_eq!(of(&copy), of(&bodies), "{what}: saved as it turns");
            let b = &bodies.list[0];
            assert!(out.is_empty(), "{what}: {out:?}");
            assert!((b.facing[0] * was[0] + b.facing[1] * was[1]) * 65_536 / 1_000_000 >= TURN[0] - 300, "{what}: from {was:?} to {:?}", b.facing);
            assert_eq!((b.pos, b.gap()), (from, (0, 0)), "{what}: on the spot");
            sim.world.tick -= 1;
            step(&mut sim, &mut still);
            spent = [spent[0] + had[0] - bodies.list[0].store, spent[1] + had[1] - still.list[0].store];
            turned += 1;
            assert!(turned < 25, "{what}: never round");
        }
        eprintln!("{what}: {turned} ticks to turn, then {:?}", std::mem::discriminant(&bodies.list[0].mode));
        assert!(spent[0] > spent[1], "{what}: turning costs {} q, standing {}", spent[0], spent[1]);
        // (Behind it, half round or nearly.)
        assert!(turned >= 16, "{what}: round in {turned}");
        if build == Build::MAN && !matches!(act, Act::ClimbTo { .. }) { assert_ne!(bodies.list[0].feet.map(|f| f.map(|f| f.at)), feet, "{what}: his feet stepped round") }
        let mut out = Vec::new();
        for _ in 0..400 { out.extend(step(&mut sim, &mut bodies)) }
        let done = |o: &Outcome| matches!((&act, o), (Act::Take { .. }, Outcome::Took { .. }) | (Act::Drink { .. }, Outcome::Drank { .. }) | (Act::ClimbTo { .. }, Outcome::Climbed) | (Act::Pounce { .. }, Outcome::Pounced { hit: true, .. }));
        // One outcome, and that one.
        assert!(matches!(&out[..], [o] if done(o)), "{what}: {out:?}, {:?}", bodies.list[0].mode);
    }
}

/// While it turns it can be told something else instead, and what is refused at once
/// doesn't stop it; and if the ground goes it falls.
#[test]
fn a_turn_on_the_spot_can_be_cut_short() {
    let c = common::S as i64;
    let take = Act::Take { cell: [97 * c - 1, 100 * c, 2 * c - 1], hand: 0 };
    for case in 0..3 {
        let mut sim = field(128);
        let mut bodies = at(Build::MAN, 100, 100);
        let mut out = Vec::new();
        assert_eq!(bodies.act(1, take.clone(), &mut sim), None);
        for t in 0..200 {
            if t == 5 {
                assert!(bodies.list[0].toward.is_some());
                match case {
                    0 => assert_eq!(bodies.act(1, Act::Stand, &mut sim), Some(Outcome::Stopped)),
                    1 => assert_eq!(bodies.act(1, Act::LetGo, &mut sim), Some(Outcome::Refused)),
                    _ => for x in 90..110 { for y in 90..110 { common::set(&mut sim.world, x, y, 1, Cell::default()) } },
                }
                assert_eq!(bodies.list[0].toward.is_some(), case != 0, "{case}");
            }
            sim.world.tick += 1;
            out.extend(bodies.step(&mut sim).into_iter().map(|o| o.1));
        }
        match case {
            0 => assert_eq!(out, [Outcome::Interrupted]),
            1 => assert!(matches!(out[..], [Outcome::Took { .. }]), "{out:?}"),
            _ => assert!(matches!(out[..], [Outcome::Interrupted, Outcome::Fell { .. }]) || matches!(out[..], [Outcome::Interrupted, Outcome::Fell { .. }, Outcome::Up]), "{out:?}"),
        }
        assert_eq!((bodies.list[0].next.clone(), bodies.list[0].toward), (None, None), "{case}");
    }
}

/// Whatever goes wrong before it has turned, what it was told ends in one outcome, once.
#[test]
fn a_turn_that_comes_to_nothing_says_so_once() {
    let c = common::S as i64;
    let take = Act::Take { cell: [97 * c - 1, 100 * c, 2 * c - 1], hand: 0 };
    let run = |sim: &mut Sim, bodies: &mut Bodies, n: u32| -> Vec<Outcome> { (0..n).flat_map(|_| { sim.world.tick += 1; bodies.step(sim).into_iter().map(|o| o.1).collect::<Vec<_>>() }).collect() };
    let new = |build| (field(128), at(build, 100, 100));

    // With nothing left to turn on it stops there, where it once tried for ever.
    let (mut sim, mut bodies) = new(Build::FOX);
    let b = &mut bodies.list[0];
    (b.start_energy, b.store) = (b.start_energy - b.store, 0);
    assert_eq!(bodies.act(1, Act::Pounce { target: [88 * DM, 100 * DM, 2 * DM] }, &mut sim), None);
    assert_eq!(run(&mut sim, &mut bodies, 40), [Outcome::Exhausted]);
    assert_eq!((bodies.list[0].mode.clone(), bodies.list[0].next.clone(), bodies.list[0].gap()), (Mode::Stand, None, (0, 0)));

    // Refused another thing (no room to lie: a wall behind and one before), it goes on.
    let (mut sim, mut bodies) = new(Build::MAN);
    let wall = Cell::solid_of(STONE, 1000, 2, celsius(15), &sim.world.subs);
    for y in 90..111 { if !(97..=103).contains(&y) { for x in 90..111 { common::set(&mut sim.world, x, y, 2, wall) } } }
    for y in 90..111 { for x in [92, 108] { common::set(&mut sim.world, x, y, 2, wall) } }
    assert_eq!(bodies.act(1, take.clone(), &mut sim), None);
    assert_eq!(run(&mut sim, &mut bodies, 5), []);
    let was = bodies.list[0].clone();
    assert_eq!(bodies.act(1, Act::Posture(Posture::Lie), &mut sim), Some(Outcome::Refused));
    assert!(bodies.list[0] == was, "it changed nothing");
    // Told the same again, it goes on too.
    assert_eq!(bodies.act(1, take.clone(), &mut sim), None);
    assert!(bodies.list[0] == was, "nor did that");
    let out = run(&mut sim, &mut bodies, 200);
    assert!(matches!(out[..], [Outcome::Took { .. }]), "{out:?}");

    // What it turned for has gone.
    let (mut sim, mut bodies) = new(Build::MAN);
    assert_eq!(bodies.act(1, take.clone(), &mut sim), None);
    assert_eq!(run(&mut sim, &mut bodies, 5), []);
    common::set(&mut sim.world, 96, 100, 1, Cell::default());
    assert_eq!(run(&mut sim, &mut bodies, 200), [Outcome::Refused]);

    // It faints: that is all it hears of it.
    for build in [Build::MAN, Build::FOX, Build::GREAT_TIT] {
        let (mut sim, mut bodies) = new(build);
        // (Whether it stays up is looked at once a second: half way round.)
        sim.world.tick = HEAT_EVERY / 2;
        let act = match build.plan { Plan::Biped => take.clone(), Plan::Quadruped(_) => Act::Pounce { target: [88 * DM, 100 * DM, 2 * DM] }, Plan::Bird(_) => {
            let w = Cell::puddle(CELL / 1000, celsius(8), &sim.world.subs);
            common::set(&mut sim.world, 99, 100, 1, w);
            Act::Drink { cell: [99 * c + c - 1, 100 * c, 2 * c - 1], mass: 100_000 }
        } };
        assert_eq!(bodies.act(1, act, &mut sim), None, "{:?}", build.plan);
        if bodies.list[0].toward.is_none() { panic!("{:?} doesn't turn", build.plan) }
        run(&mut sim, &mut bodies, 3);
        assert!(bodies.list[0].toward.is_some());
        let b = &mut bodies.list[0];
        b.wounds.lost_ul = fv_wounds::Wounds::volume((b.build.mass / 1_000_000) as u32, fv_body::wounds::species(&b.build)) * 301;
        let out = run(&mut sim, &mut bodies, 60);
        assert!(matches!(out[..], [Outcome::Down]), "{:?}: {out:?}", build.plan);
        assert_eq!((bodies.list[0].next.clone(), bodies.list[0].toward), (None, None));
    }
}

/// A fox on the run told to pounce on what is behind it brakes, turns, and then leaps.
#[test]
fn a_running_fox_brakes_and_turns_before_it_leaps_back() {
    let mut sim = field(1_000 / 4);
    let mut bodies = at(Build::FOX, 60, 100);
    bodies.act(1, Act::WalkTo { goal: [230 * DM, 100 * DM], speed: mm_s(4_000) }, &mut sim);
    let mut step = |bodies: &mut Bodies, sim: &mut Sim| -> Vec<Outcome> { sim.world.tick += 1; bodies.step(sim).into_iter().map(|o| o.1).collect() };
    for _ in 0..40 { step(&mut bodies, &mut sim); }
    assert_eq!(bodies.list[0].vel[0], mm_s(4_000));
    let target = [bodies.list[0].pos[0] - 5 * DM, 100 * DM, 2 * DM];
    assert_eq!(bodies.act(1, Act::Pounce { target }, &mut sim), None);
    let (mut out, mut stages) = (Vec::new(), Vec::new());
    for _ in 0..200 {
        let was = bodies.list[0].vel;
        out.extend(step(&mut bodies, &mut sim));
        let b = &bodies.list[0];
        let stage = match b.mode { Mode::Walk { .. } if b.toward.is_none() => "brakes", Mode::Walk { .. } => "turns", Mode::Pounce(_) => "leaps", _ => "stands" };
        if stages.last() != Some(&stage) { stages.push(stage) }
        if stage == "brakes" || stage == "turns" { assert!(was[0] - b.vel[0] <= 2 * grip(b), "from {} to {} in a tick", was[0], b.vel[0]) }
    }
    assert_eq!(stages, ["brakes", "turns", "leaps", "stands"]);
    assert!(matches!(out[..], [Outcome::Interrupted, Outcome::Pounced { hit: true, .. }]), "{out:?}");
}

/// The same for what it brakes for: off an edge, out of strength, told again, or dying.
#[test]
fn what_it_brakes_for_ends_once_too() {
    let run = |sim: &mut Sim, bodies: &mut Bodies, n: u32| -> Vec<Outcome> { (0..n).flat_map(|_| { sim.world.tick += 1; bodies.step(sim).into_iter().map(|o| o.1).collect::<Vec<_>>() }).collect() };
    // Running at full tilt, and told to sit; `high`, on a bank 1.2 m up that ends 16 m along.
    let new = |build: Build, high: bool| {
        let mut sim = field(1_000 / 4);
        let mut bodies = at(build, 60, 100);
        if high {
            let stone = Cell::solid_of(STONE, 1000, 2, celsius(15), &sim.world.subs);
            for z in 2..14 { for y in 80..120 { for x in 50..160 { common::set(&mut sim.world, x, y, z, stone) } } }
            bodies.list[0].pos[2] = 14 * DM;
        }
        bodies.act(1, Act::WalkTo { goal: [230 * DM, 100 * DM], speed: mm_s(6_000) }, &mut sim);
        assert_eq!(run(&mut sim, &mut bodies, 40), []);
        let sit = Act::Posture(if build.plan == Plan::Biped { Posture::Sit } else { Posture::Bedded });
        assert_eq!(bodies.act(1, sit.clone(), &mut sim), None);
        assert_eq!(run(&mut sim, &mut bodies, 2), [Outcome::Interrupted]);
        assert!(bodies.list[0].next.is_some());
        (sim, bodies, sit)
    };
    let (mut sim, mut bodies, sit) = new(Build::MAN, false);
    let was = bodies.list[0].clone();
    assert_eq!(bodies.act(1, sit, &mut sim), None);
    assert!(bodies.list[0] == was, "told again, he goes on");
    let out = run(&mut sim, &mut bodies, 200);
    assert!(matches!(out[..], [Outcome::Posed(_)]), "{out:?}");

    let (mut sim, mut bodies, _) = new(Build::MAN, true);
    let out = run(&mut sim, &mut bodies, 30);
    assert!(matches!(out[..], [Outcome::Interrupted, Outcome::Fell { .. }, ..]), "{out:?}");

    let (mut sim, mut bodies, _) = new(Build::MAN, false);
    let b = &mut bodies.list[0];
    (b.start_energy, b.store) = (b.start_energy - b.store, 0);
    assert_eq!(run(&mut sim, &mut bodies, 60), [Outcome::Exhausted]);

    let (mut sim, mut bodies, _) = new(Build::FOX, false);
    assert!(bodies.collapse(1, &sim));
    assert_eq!(run(&mut sim, &mut bodies, 60), [Outcome::Collapsed]);
}

/// A walker's picture never jumps: a tick starts with it where the last one left it,
/// speeding up, turning, braking, and told to go another way or stop every half second or so.
/// And its picture is only that: with what it was drawn doing forgotten at every tick,
/// everything about it, and its save, is the same.
#[test]
fn an_order_does_not_make_the_picture_jump() {
    for (what, build, speed) in [("a man", Build::MAN, 1_400), ("a man running", Build::MAN, 5_000), ("a fox", Build::FOX, 3_000), ("a hare", Build::HARE, 6_000), ("a roe", Build::DEER, 4_000)] {
        let mut sim = field(1_000 / 4);
        let mut bodies = at(build, 120, 120);
        let (mut plain, mut same) = (bodies.clone(), field(1_000 / 4));
        let mut last: Option<fv_draw::Figure> = None;
        let (mut far, mut round, mut without, mut stopped) = (0.0f32, 0.0f32, 0.0f32, 0.0f32);
        for t in 0..600u64 {
            let r = fv_core::rng::hash(7, 1, t, 0);
            let mut told = false;
            if t % 11 == 0 || r % 13 == 0 {
                let act = if r % 5 < 2 { Act::Stand } else { Act::WalkTo { goal: [(60 + (r >> 8) as i64 % 120) * DM, (60 + (r >> 20) as i64 % 120) * DM], speed: mm_s(speed) } };
                told = matches!(bodies.list[0].mode, Mode::Walk { .. });
                assert_eq!(bodies.act(1, act.clone(), &mut sim), plain.act(1, act, &mut same));
            }
            sim.world.tick += 1;
            same.world.tick += 1;
            plain.list[0].drawn = Drawn(None);
            assert_eq!(plain.step(&mut same), bodies.step(&mut sim));
            assert!((plain.digest(), save::encode(&plain)) == (bodies.digest(), save::encode(&bodies)), "{what}, tick {t}");
            assert!(t % 100 != 0 || same.hash() == sim.hash(), "{what}, tick {t}: the world");
            let tick = sim.world.tick;
            let now = bodies.figures(None, tick, 0.0).remove(0);
            if let Some(was) = last {
                let jump = |f: &fv_draw::Figure| (0..2).map(|k| (f.at[k] - was.at[k]).powi(2)).sum::<f32>().sqrt() * CELL as f32 / 1e3;
                let turn = |f: &fv_draw::Figure| (f.facing[0] * was.facing[0] + f.facing[1] * was.facing[1]).clamp(-1.0, 1.0).acos().to_degrees();
                far = far.max(jump(&now));
                if told && bodies.list[0].mode == Mode::Stand { stopped = stopped.max(jump(&plain.figures(None, tick, 0.0).remove(0))) }
                round = round.max(turn(&now));
                if told { without = without.max(turn(&plain.figures(None, tick, 0.0).remove(0))) }
            }
            last = Some(bodies.figures(None, tick, 1.0).remove(0));
        }
        eprintln!("{what}: jumps at most {far:.2} mm and {round:.2}° ({without:.1}° without, {stopped:.1} mm told to stop)");
        assert!(far < 1.0 && round < 0.2, "{what}: {far} mm, {round}°");
        // (One who runs brakes first, and has no last step to be drawn back from.)
        assert!(without > 5.0 && (stopped > 2.0 || speed > 1_400), "{what}: no order it would have shown at");
    }
}

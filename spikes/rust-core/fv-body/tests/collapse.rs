//! The collapse: a dying person comes down knees first and head last, never
//! through a wall or the ground, and lies as flesh where they came to rest.

mod common;
use common::{cells, DM};
use fv_body::body::*;
use fv_body::collapse::*;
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

/// The ground's top, µm.
const FLOOR: i64 = 4 * DM;

/// Stone ground 0.4 m deep, 5 m × 4 m, and what `more` adds (decimetres).
fn scene(seed: u64, more: impl Fn(usize, usize, usize) -> bool) -> Sim {
    let mut w: World = common::world(50, 40, 30, seed, celsius(15));
    fv_rot::subs::add_local(&mut w.subs);
    let stone = Cell::solid_of(STONE, 1000, 2, celsius(15), &w.subs.clone());
    for z in 0..30 { for y in 0..40 { for x in 0..50 { if z < 4 || more(x, y, z) { common::set(&mut w, x, y, z, stone) } } } }
    bond_all(&mut w, natural_bonds);
    Sim::new(w, Sky::NIGHT)
}

fn check(sim: &Sim, bodies: &Bodies, what: &str) {
    assert_eq!((sim.energy_gap(), sim.mass_gap()), (0, 0), "world books: {what}");
    assert_eq!(sim.first_impossible(), None, "{what}");
    for b in &bodies.list { assert_eq!((b.gap(), b.first_impossible()), ((0, 0), None), "body {} books: {what}", b.id) }
}

/// What came of one: when each joint first came near the ground (ticks), its
/// joints at the end, and how long it took.
struct Fell { down: [Option<u32>; JOINTS], at: [[i64; 3]; JOINTS], ticks: u32 }

/// Body 1 collapses; every tick its joints are in the open.
fn fall(sim: &mut Sim, bodies: &mut Bodies, what: &str) -> Fell {
    if !matches!(bodies.get_mut(1).unwrap().mode, Mode::Collapse(_)) { assert!(bodies.collapse(1, sim), "{what}") }
    assert!(!bodies.collapse(1, sim), "once");
    let mut down = [None; JOINTS];
    for t in 0..LONGEST + 5 {
        if let Mode::Collapse(c) = &bodies.get_mut(1).unwrap().mode {
            for (k, p) in c.at.iter().enumerate() {
                assert!(!ground::solid(&sim.world, cell_of(*p)), "{what}: joint {k} in a wall at tick {t}: {p:?}");
                if down[k].is_none() && p[2] < FLOOR + 2 * DM { down[k] = Some(t) }
            }
        }
        bodies.write_loads(&mut sim.world);
        sim.step();
        let out = bodies.step(sim);
        check(sim, bodies, what);
        if out.contains(&(1, Outcome::Collapsed)) {
            let Mode::Collapse(c) = bodies.get_mut(1).unwrap().mode.clone() else { panic!("{what}") };
            assert!(collapse::down(bodies.get_mut(1).unwrap()));
            return Fell { down, at: c.at, ticks: t };
        }
    }
    panic!("{what}: never lay still")
}

fn person(build: Build, x: i64, y: i64, z: i64, facing: [i64; 2]) -> Bodies {
    let mut bodies = Bodies::default();
    let mut b = Body::new(1, build, build.mass, [x, y, z], build.store_uj());
    b.facing = facing;
    bodies.add(b);
    bodies
}

/// Knees, hips, chest, head; a second or two; on the ground, at full lengths.
#[test]
fn it_comes_down_knees_first_head_last() {
    for (what, build) in [("a man", Build::MAN), ("a woman", Build::WOMAN), ("a child", Build::villager(true, 7))] {
        for seed in 1..=4 {
            let mut sim = scene(seed, |_, _, _| false);
            let facing = [[1000, 0], [0, 1000], [600, 800], [-1000, 0]][seed as usize % 4];
            let mut bodies = person(build, 25 * DM, 20 * DM, FLOOR, facing);
            for _ in 0..3 { sim.step(); bodies.step(&mut sim); }
            let f = fall(&mut sim, &mut bodies, what);
            let h = build.height;
            eprintln!("{what} {seed}: down at {:?}, still after {:.1} s; joints {:?}", f.down, f.ticks as f64 / 20.0, f.at.map(|p| [(p[0] - 25 * DM) / 10_000, (p[1] - 20 * DM) / 10_000, (p[2] - FLOOR) / 10_000]));
            let d = f.down.map(|t| t.expect("every joint comes down"));
            assert!(d[KNEE] <= d[HIP] && d[HIP] <= d[HEAD] && d[KNEE] < d[HEAD], "{what} {seed}: {d:?}");
            assert!((8..=40).contains(&d[HEAD]), "{what} {seed}: head down after {} ticks", d[HEAD]);
            for (k, p) in f.at.iter().enumerate() { assert!(p[2] - FLOOR < h / 5, "{what} {seed}: joint {k} {} cm up", (p[2] - FLOOR) / 10_000) }
            // Its bones are still its bones.
            for (i, j, len) in [(CHEST, HEAD, h * 112 / 1000), (HIP, CHEST, h * 818 / 1000 - build.leg)] {
                let v: f64 = (0..3).map(|q| ((f.at[i][q] - f.at[j][q]) as f64).powi(2)).sum::<f64>().sqrt();
                assert!((v / len as f64 - 1.0).abs() < 0.12, "{what} {seed}: bone {i}–{j} {v} of {len}");
            }
        }
    }
}

/// Against a wall, in a corner, at an edge, up a wall, sitting or kneeling:
/// no joint ever goes into stone, and the flesh has room where it lies.
#[test]
fn nothing_goes_through_a_wall() {
    let wall = |x: usize, _: usize, z: usize| x >= 28 && z < 26;
    let corner = |x: usize, y: usize, z: usize| (x >= 28 || y >= 22) && z < 26;
    let slot = |x: usize, y: usize, z: usize| (!(23..=27).contains(&x) || !(17..=22).contains(&y)) && z < 26;
    let plateau = |x: usize, _: usize, z: usize| x < 28 && z < 14;
    let post = |x: usize, y: usize, z: usize| x == 30 && y == 20 && z < 20;
    type More<'a> = &'a dyn Fn(usize, usize, usize) -> bool;
    let places: [(&str, More, i64, Option<Posture>); 8] = [
        ("facing a wall", &wall, 0, None), ("facing a corner", &corner, 0, None), ("in a slot", &slot, 0, None), ("at an edge", &plateau, 10 * DM, None),
        ("behind a post", &post, 0, None), ("sitting", &wall, 0, Some(Posture::Sit)), ("kneeling", &wall, 0, Some(Posture::Kneel)), ("in the open, sitting", &|_, _, _| false, 0, Some(Posture::Sit)),
    ];
    for (what, more, up, posture) in places {
        for seed in 1..=3 {
            let mut sim = scene(seed, more);
            let x = if up > 0 { 27 * DM + 60_000 } else if posture.is_some() { 15 * DM } else { 25 * DM + 50_000 };
            let mut bodies = person(Build::WOMAN, x, 20 * DM + 50_000, FLOOR + up, [1000, 0]);
            sim.step();
            bodies.step(&mut sim);
            if let Some(p) = posture {
                assert_eq!(bodies.act(1, Act::Posture(p), &mut sim), None, "{what}");
                for _ in 0..80 { sim.step(); if bodies.step(&mut sim).contains(&(1, Outcome::Posed(p))) { break } }
            }
            let f = fall(&mut sim, &mut bodies, what);
            let b = bodies.get_mut(1).unwrap().clone();
            let d = bodies.die(1, &mut sim).unwrap_or_else(|e| panic!("{what}: {e:?}"));
            check(&sim, &bodies, what);
            let mid = |k: usize| (0..d.flesh.len()).map(|i| d.flesh[i][k]).sum::<i64>() / d.flesh.len() as i64 * CELL + CELL / 2;
            let com: Vec<i64> = (0..2).map(|k| (f.at[HIP][k] + f.at[CHEST][k]) / 2).collect();
            eprintln!("{what} {seed}: still after {:.1} s, {} cm lower; {} per mille where it lay; flesh's middle {} and {} cm from its trunk's", f.ticks as f64 / 20.0, (FLOOR + up - b.pos[2]) / 10_000, d.lies.as_ref().unwrap().laid, (mid(0) - com[0]) / 10_000, (mid(1) - com[1]) / 10_000);
            assert!((mid(0) - com[0]).abs() < 5 * DM && (mid(1) - com[1]).abs() < 5 * DM, "{what}: the flesh is where it fell");
        }
    }
}

/// Saved on the way down, it comes down the same.
#[test]
fn a_save_on_the_way_down_changes_nothing() {
    let mut sim = scene(5, |_, _, _| false);
    let mut bodies = person(Build::MAN, 25 * DM, 20 * DM, FLOOR, [1000, 0]);
    sim.step();
    bodies.step(&mut sim);
    assert!(bodies.collapse(1, &sim));
    for _ in 0..7 { sim.step(); bodies.step(&mut sim); }
    let mut world = fv_core::checkpoint::import(&fv_core::checkpoint::export(&sim));
    let mut back = save::decode(&save::encode(&bodies)).unwrap();
    for t in 0..80 {
        sim.step();
        world.step();
        assert_eq!(bodies.step(&mut sim), back.step(&mut world), "tick {t}");
        assert_eq!((&bodies.list, sim.hash()), (&back.list, world.hash()), "tick {t}");
    }
}

/// What can't fall, or lies already, is ready at the next step.
#[test]
fn animals_and_the_lying_are_ready_at_once() {
    let mut sim = scene(6, |_, _, _| false);
    let mut bodies = Bodies::default();
    let deer = bodies.place(cells(10), cells(10), cells(4), Build::DEER, &sim.world);
    let man = bodies.place(cells(30), cells(20), cells(4), Build::MAN, &sim.world);
    bodies.act(man, Act::Posture(Posture::Lie), &mut sim);
    for _ in 0..120 { sim.step(); bodies.step(&mut sim); }
    assert!(bodies.collapse(deer, &sim) && bodies.collapse(man, &sim) && !bodies.collapse(99, &sim));
    sim.step();
    let out = bodies.step(&mut sim);
    assert_eq!(out, vec![(deer, Outcome::Collapsed), (man, Outcome::Collapsed)]);
    for id in [deer, man] { bodies.die(id, &mut sim).unwrap(); }
    check(&sim, &bodies, "both");
}

/// Its energy never grows on the way: how high its weight is held and how
/// fast it moves, together. (But for a bone that caught on a corner and
/// stretched: getting its length back can lift the rest a few centimetres.)
#[test]
fn it_never_gains_energy() {
    const M: [f64; JOINTS] = [0.075, 0.160, 0.350, 0.330, 0.085];
    let plateau = |x: usize, _: usize, z: usize| x < 28 && z < 14;
    for seed in 1..=6 {
        for (what, up, x) in [("open", 0, 20 * DM), ("edge", 10 * DM, 27 * DM + 60_000)] {
            let mut sim = scene(seed, |x, y, z| up > 0 && plateau(x, y, z));
            let mut bodies = person(Build::MAN, x, 20 * DM + 50_000, FLOOR + up, [1000, 0]);
            sim.step();
            bodies.step(&mut sim);
            assert!(bodies.collapse(1, &sim));
            // J/kg.
            let energy = |c: &Collapse| {
                let v = |k: usize, i: usize| (c.at[k][i] - c.was[k][i]) as f64 * SUB as f64 * 20.0 / 1e6;
                (0..JOINTS).map(|k| M[k] * (9.807 * c.at[k][2] as f64 / 1e6 + 0.5 * (0..3).map(|i| v(k, i).powi(2)).sum::<f64>())).sum::<f64>()
            };
            let (mut last, mut most, mut fast) = (f64::MAX, 0.0f64, 0.0f64);
            loop {
                let Mode::Collapse(c) = bodies.list[0].mode.clone() else { panic!() };
                let e = energy(&c);
                most = most.max(e - last);
                last = last.min(e);
                fast = fast.max((c.at[HIP][0] - c.from[HIP][0]).abs() as f64 * 20.0 / 1e6);
                if std::env::var("TRACE").is_ok() { eprintln!("{what} {seed} t {}: {e:.2} J/kg; hip {:?} cm", c.t, c.at[HIP].map(|v| v / 10_000)) }
                sim.world.tick += 1;
                if bodies.step(&mut sim).contains(&(1, Outcome::Collapsed)) { break }
            }
            eprintln!("{what} {seed}: most above its least {most:.3} J/kg; hips' fastest sideways {fast:.1} m/s; {} ticks", { let Mode::Collapse(c) = &bodies.list[0].mode else { panic!() }; c.t });
            assert!(most < if up > 0 { 1.5 } else { 0.05 }, "{what} {seed}: {most} J/kg gained");
        }
    }
}

/// Wherever it comes to rest its flesh is where its joints lay, not all at
/// the foot; and what its weight comes down from them (or up) to the flesh is
/// gravity's work, to the joule. From standing, and, as few falls end so, from
/// hanging: legs over a plateau's edge, and folded over a wall.
#[test]
fn its_flesh_lies_at_the_height_it_came_to_rest() {
    type More<'a> = &'a dyn Fn(usize, usize, usize) -> bool;
    let edge = |x: usize, _: usize, z: usize| x < 28 && z < 14;
    let table = |x: usize, y: usize, z: usize| (27..34).contains(&x) && (14..27).contains(&y) && (z == 11 || (z < 11 && (x == 27 || x == 33) && (y == 14 || y == 26)));
    let bank = |x: usize, _: usize, z: usize| x >= 27 && (z as i64) < 4 + (x as i64 - 26) && z < 9;
    let wall = |x: usize, _: usize, z: usize| x == 27 && z < 11;
    // Joints ahead of x and above the floor, cm.
    let over_edge = [[42, 25], [42, 65], [22, 111], [-24, 111], [-43, 111]];
    let over_wall = [[-22, 20], [-22, 60], [5, 82], [35, 45], [40, 27]];
    let places: [(&str, More, i64, i64, Option<[[i64; 2]; JOINTS]>); 6] = [
        ("the open", &|_, _, _| false, 25 * DM, FLOOR, None), ("an edge", &edge, 27 * DM + 60_000, 14 * DM, None), ("a table", &table, 26 * DM, FLOOR, None),
        ("a bank", &bank, 25 * DM, FLOOR, None), ("legs over an edge", &edge, 25 * DM, FLOOR, Some(over_edge)), ("over a wall", &wall, 27 * DM, FLOOR, Some(over_wall)),
    ];
    for (what, more, x, z, hung) in places {
        for seed in 1..=2 {
            let mut sim = scene(seed, more);
            let mut bodies = person(Build::WOMAN, x, 20 * DM + 50_000, z, [1000, 0]);
            sim.step();
            bodies.step(&mut sim);
            if let Some(at) = hung {
                let at = at.map(|[a, up]| [x + a * 10_000, 20 * DM + 50_000, FLOOR + up * 10_000]);
                let b = bodies.get_mut(1).unwrap();
                if what == "legs over an edge" { b.facing = [-1000, 0] }
                b.mode = Mode::Collapse(Collapse { t: 0, still: 0, at, was: at, from: at });
                b.faint = fv_body::wounds::Faint::Dying;
            }
            let f = fall(&mut sim, &mut bodies, what);
            let b = bodies.get_mut(1).unwrap().clone();
            let d = bodies.die(1, &mut sim).unwrap();
            check(&sim, &bodies, what);
            let (mut all, mut high) = (0i128, 0i128);
            for c in &d.flesh {
                let cell = sim.world.get(c[0] as usize, c[1] as usize, c[2] as usize);
                let m = (cell.solid_mass().0 + cell.water.0) as i128;
                all += m;
                high += m * (c[2] * CELL + CELL / 2) as i128;
            }
            let from = com(&f.at) / 1000;
            let to = (high / all) as i64;
            let work = (d.given - b.energy()) as f64 * 2e-19;
            let want = b.mass() as f64 / 1e9 * 9.80665 * (from - to) as f64 / 1e6;
            eprintln!("{what} {seed}: joints {:?} cm up; its weight {:.2} m up, its flesh {:.2} m: {work:.1} J; {} per mille where it lay", f.at.map(|p| (p[2] - FLOOR) / 10_000), (from - FLOOR) as f64 / 1e6, (to - FLOOR) as f64 / 1e6, d.lies.unwrap().laid);
            assert!((work - want).abs() < 1.0, "{what} {seed}: {work} J booked, {want} in all");
            let most = if hung.is_some() { 4 * DM } else { DM };
            assert!((from - to).abs() < most, "{what} {seed}: {} cm from where it lay", (from - to) / 10_000);
            if what == "legs over an edge" { assert!(d.flesh.iter().any(|c| c[2] * CELL >= 14 * DM), "{what} {seed}: some of it up there") }
        }
    }
}

/// Drawn, not simulated: slack arms. They hang while the shoulders are high;
/// on the ground one lies up past the head and one back along the side,
/// never both straight out; and in the open no hand or elbow leaps on the way.
#[test]
fn the_arms_lie_slack() {
    use fv_draw::biped as J;
    let edge = |x: usize, _: usize, z: usize| x < 28 && z < 14;
    for (what, x, z) in [("in the open", 20 * DM, FLOOR), ("at an edge", 27 * DM + 60_000, 14 * DM)] { for seed in 1..=3 {
        let mut sim = scene(seed, |x, y, z| what == "at an edge" && edge(x, y, z));
        let mut bodies = person(Build::MAN, x, 20 * DM + 50_000, z, [707, -707]);
        sim.step();
        bodies.step(&mut sim);
        assert!(bodies.collapse(1, &sim));
        let cm = |f: &fv_draw::Figure, k: usize| f.joints[k].map(|v| v * CELL as f32 / 10_000.0);
        let mut smooth = fv_body::pose::Smoother::default();
        let (mut last, mut most) = (None::<fv_draw::Figure>, 0.0f32);
        loop {
            sim.step();
            let out = bodies.step(&mut sim);
            let fig = smooth.apply(&bodies.list[0], Some(&sim.world), sim.world.tick, 0.0, bodies.figures(Some(&sim.world), sim.world.tick, 0.0).remove(0));
            if let Some(l) = &last {
                // Beside how far the shoulder went.
                for (sh, k) in [(J::L_SHOULDER, J::L_HAND), (J::R_SHOULDER, J::R_HAND), (J::L_SHOULDER, J::L_ELBOW), (J::R_SHOULDER, J::R_ELBOW)] {
                    let d = |k: usize| (0..3).map(|i| (cm(&fig, k)[i] - cm(l, k)[i]).powi(2)).sum::<f32>().sqrt();
                    most = most.max(d(k) - d(sh));
                }
            }
            last = Some(fig);
            if out.contains(&(1, Outcome::Collapsed)) { break }
        }
        let f = last.unwrap();
        let (h, c) = (cm(&f, J::PELVIS), cm(&f, J::CHEST));
        let n = (c[0] - h[0]).hypot(c[1] - h[1]);
        let t = [(c[0] - h[0]) / n, (c[1] - h[1]) / n];
        // Along the trunk from the pelvis, out from it, and up.
        let rel = |k: usize| { let p = cm(&f, k); let v = [p[0] - h[0], p[1] - h[1]]; [v[0] * t[0] + v[1] * t[1], (v[1] * t[0] - v[0] * t[1]).abs(), p[2] - 40.0] };
        let [le, lh, re, rh, sh] = [J::L_ELBOW, J::L_HAND, J::R_ELBOW, J::R_HAND, J::R_SHOULDER].map(rel);
        eprintln!("{what} {seed}: left elbow {le:.0?} hand {lh:.0?}, right elbow {re:.0?} hand {rh:.0?}; most {most:.0} cm a tick");
        // (By the block an arm swings aside to where there is room.)
        if what == "in the open" {
            assert!(lh[0] > le[0] + 15.0 && le[1] < 42.0 && lh[1] < 42.0, "the left hand is up past the head");
            assert!(rh[0] < sh[0] - 40.0 && rh[1] < 40.0 && re[1] < 42.0, "the right arm is along the side");
        }
        for p in [le, lh, re, rh] { assert!(p[2] < 15.0, "on the ground") }
        // Over the edge too, where a hand still on the block is dragged off
        // it as its shoulder drops past.
        assert!(most < if what == "in the open" { 20.0 } else { 30.0 }, "{most} cm in a tick");
    } }
}

/// Whoever falls against a wall, into a corner or a slot, behind a post or
/// over an edge: no hand or elbow is ever drawn inside anything solid, on a
/// tick or between two, and at the end each hand lies on something or hangs.
#[test]
fn no_hand_is_drawn_in_a_wall() {
    use fv_draw::biped as J;
    let wall = |x: usize, _: usize, z: usize| x >= 28 && z < 26;
    let corner = |x: usize, y: usize, z: usize| (x >= 28 || y >= 22) && z < 26;
    let slot = |x: usize, y: usize, z: usize| (!(23..=27).contains(&x) || !(17..=22).contains(&y)) && z < 26;
    let post = |x: usize, y: usize, z: usize| x == 30 && y == 20 && z < 20;
    let edge = |x: usize, _: usize, z: usize| x < 28 && z < 14;
    type More<'a> = &'a dyn Fn(usize, usize, usize) -> bool;
    let places: [(&str, More, i64, i64); 5] = [("a wall", &wall, 25 * DM + 50_000, FLOOR), ("a corner", &corner, 25 * DM + 50_000, FLOOR), ("a slot", &slot, 25 * DM + 50_000, FLOOR),
        ("a post", &post, 26 * DM + 50_000, FLOOR), ("an edge", &edge, 27 * DM + 60_000, 14 * DM)];
    for (what, more, x, z) in places { for (seed, facing) in [(1, [1000, 0]), (2, [707, 707]), (3, [0, 1000]), (4, [-1000, 0]), (5, [600, -800])] {
        let mut sim = scene(seed, more);
        let mut bodies = person(Build::MAN, x, 20 * DM + 50_000, z, facing);
        sim.step();
        bodies.step(&mut sim);
        assert!(bodies.collapse(1, &sim));
        let mut smooth = fv_body::pose::Smoother::default();
        let mut last: Option<fv_draw::Figure> = None;
        for t in 0..LONGEST {
            sim.step();
            let out = bodies.step(&mut sim);
            for frac in [0.0, 0.5] {
                let w = Some(&sim.world);
                let plain = bodies.figures(w, sim.world.tick, frac).remove(0);
                let eased = smooth.apply(&bodies.list[0], w, sim.world.tick, frac, plain.clone());
                for (f, how) in [(&plain, "as posed"), (&eased, "eased")] { for (n, k) in [("left elbow", J::L_ELBOW), ("left hand", J::L_HAND), ("right elbow", J::R_ELBOW), ("right hand", J::R_HAND)] {
                    let c = f.joints[k].map(|v| v.floor() as i64);
                    assert!(!ground::solid(&sim.world, c), "{what}, facing {facing:?}, tick {t} + {frac}, {how}: the {n} is in {c:?}");
                } }
                // Nor does either flick across: at most 30 cm a tick beside
                // its shoulder.
                if let Some(l) = &last {
                    let d = |k: usize| (0..3).map(|i| (eased.joints[k][i] - l.joints[k][i]).powi(2)).sum::<f32>().sqrt() * CELL as f32 / 10_000.0;
                    for (sh, k) in [(J::L_SHOULDER, J::L_HAND), (J::R_SHOULDER, J::R_HAND), (J::L_SHOULDER, J::L_ELBOW), (J::R_SHOULDER, J::R_ELBOW)] {
                        let by = (d(k) - d(sh)) * 2.0;
                        assert!(by < 30.0, "{what}, facing {facing:?}, tick {t} + {frac}: joint {k} moves {by} cm a tick beside its shoulder");
                    }
                }
                last = Some(eased.clone());
                if out.contains(&(1, Outcome::Collapsed)) {
                    for (sh, el) in [(J::L_SHOULDER, J::L_ELBOW), (J::R_SHOULDER, J::R_ELBOW)] {
                        assert!((eased.joints[el][2] - eased.joints[sh][2]) * (CELL as f32) < 1.5 * DM as f32, "{what}, facing {facing:?}: an elbow stands up in the air");
                    }
                    for k in [J::L_HAND, J::R_HAND] {
                        let p = eased.joints[k];
                        let under = (0..=cells(2)).any(|d| ground::solid(&sim.world, [p[0].floor() as i64, p[1].floor() as i64, p[2].floor() as i64 - d as i64]));
                        // Or it hangs straight down, its shoulder still high.
                        let sh = eased.joints[if k == J::L_HAND { J::L_SHOULDER } else { J::R_SHOULDER }];
                        let hangs = (p[0] - sh[0]).hypot(p[1] - sh[1]) * (CELL as f32) < 1.5 * DM as f32 && (sh[2] - p[2]) * CELL as f32 > 5.0 * DM as f32;
                        assert!(under || hangs, "{what}, facing {facing:?}: a hand lies on something or hangs: {p:?}, its shoulder at {sh:?}");
                    }
                }
            }
            if out.contains(&(1, Outcome::Collapsed)) { break }
        }
    } }
}

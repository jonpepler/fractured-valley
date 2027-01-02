//! Broken bones (`bone`): the force of a landing against that body's own strength, drawn at birth.

mod common;
use common::DM;
use fv_body::body::*;
use fv_body::land;
use fv_body::units::*;
use fv_body::*;
use fv_core::cell::Cell;
use fv_core::rad::Sky;
use fv_core::scene::{bond_all, natural_bonds};
use fv_core::sim::Sim;
use fv_core::substance::*;
use fv_core::units::celsius;
use fv_wounds::{Bone, Cause, Depth, Site};

fn floor(top: u8, long: usize, high: usize) -> Sim {
    let mut w = common::world(long, 8, (4 + high + 20).next_multiple_of(8), 7, celsius(15));
    let subs = w.subs.clone();
    for z in 0..4 { for y in 0..8 { for x in 0..long {
        let of = if z == 3 { top } else { STONE };
        common::set(&mut w, x, y, z, Cell::solid_of(of, 1000, if of == STONE { 2 } else { 100 }, celsius(15), &subs));
    } } }
    bond_all(&mut w, natural_bonds);
    Sim::new(w, Sky::NIGHT)
}

fn dropped(id: u64, build: Build, dm: i64) -> Bodies {
    let mut bodies = Bodies::default();
    let mut b = Body::new(id, build, build.mass, [4 * DM + CELL / 2, 4 * DM + CELL / 2, (4 + dm) * DM], build.store_uj());
    if dm > 0 { b.mode = Mode::Fall { from_z: b.pos[2] } }
    bodies.add(b);
    bodies
}

/// On the world's clock only (nothing here needs its physics), the books checked each second.
fn run(sim: &mut Sim, bodies: &mut Bodies, ticks: u64) -> Vec<Outcome> {
    let mut all = Vec::new();
    for t in 0..ticks {
        sim.world.tick += 1;
        all.extend(bodies.step(sim).into_iter().map(|o| o.1));
        if t % 20 == 0 {
            assert_eq!((sim.energy_gap(), sim.mass_gap(), sim.first_impossible()), (0, 0, None));
            for b in &bodies.list { assert_eq!((b.gap(), b.first_impossible()), ((0, 0), None)) }
        }
    }
    all
}

fn bones(b: &Body) -> Vec<Bone> { b.wounds.list.iter().filter(|w| w.depth == Depth::Break).map(|w| w.bone).collect() }

/// The draw is a bell curve about nought, a thousand wide, and one's own for good.
#[test]
fn strength_is_drawn_once() {
    let all: Vec<f64> = (0..40_000).map(|id| bone::draw(7, id) as f64).collect();
    let mean = all.iter().sum::<f64>() / all.len() as f64;
    let sd = (all.iter().map(|v| (v - mean).powi(2)).sum::<f64>() / all.len() as f64).sqrt();
    let below = |z: f64| all.iter().filter(|v| **v < z).count() as f64 / all.len() as f64;
    println!("mean {mean:.1}, SD {sd:.1}; under -1645: {:.3}, under -2326: {:.4}", below(-1645.0), below(-2326.0));
    assert!(mean.abs() < 20.0 && (sd - 1000.0).abs() < 20.0 && (below(-1645.0) - 0.05).abs() < 0.005);
    // Placed in another world the same id is somebody else; nothing they do changes it.
    let mut sim = floor(STONE, 8, 0);
    let mut bodies = Bodies::default();
    let id = bodies.place(common::cells(4), common::cells(4), common::cells(4), Build::MAN, &sim.world);
    let had = bodies.get_mut(id).unwrap().bone;
    assert_eq!(had, bone::draw(7, id));
    run(&mut sim, &mut bodies, 100);
    assert_eq!(bodies.list[0].bone, had);
}

/// The middle strengths and the weakest twentieth, at the ages and weight they were measured for.
#[test]
fn strengths_are_the_measured_ones() {
    for (age, half, twentieth) in [(25, 10.4, 8.1), (45, 8.3, 6.5), (65, 6.6, 5.1)] {
        let build = Build { mass: 74_900_000_000, who: Who::Man { age }, ..Build::MAN };
        let mut b = Body::new(1, build, build.mass, [0; 3], build.store_uj());
        let kn = |b: &Body| bone::strength(b, 1_000) as f64 / 1e9;
        b.bone = 0;
        assert!((kn(&b) - half).abs() < 0.02, "{age}: {}", kn(&b));
        b.bone = -1_645;
        assert!((kn(&b) - twentieth).abs() < 0.15, "{age}: {}", kn(&b));
    }
    for (what, build) in [("man", Build::MAN), ("woman", Build::WOMAN), ("girl of 6", Build::villager(true, 6)), ("boy of 12", Build::villager(false, 12)), ("roe", Build::DEER), ("fox", Build::FOX), ("hare", Build::HARE), ("tit", Build::GREAT_TIT)] {
        let mut b = Body::new(1, build, build.mass, [0; 3], build.store_uj());
        b.bone = 0;
        println!("{what}: a shin of {:.3} kN, {:.0} body weights", bone::strength(&b, 1_000) as f64 / 1e9, bone::strength(&b, 1_000) as f64 / b.weight_un() as f64);
    }
}

/// Of `n` adults, 20 to 69 years old by turns, half of them women, who come down on their feet from `cm`: how many break
/// a leg, a thigh, a pelvis, ‰.
fn share(sim: &Sim, cm: i64, n: u64, who: impl Fn(u64) -> Build) -> [i64; 3] {
    let v = isqrt(2 * G as i128 * cm as i128 * 10_000) as i64;
    let mut hit = [0; 3];
    for id in 0..n {
        let build = who(id);
        let b = Body::new(id, build, build.mass, [4 * DM, 4 * DM, 4 * DM], build.store_uj());
        let cell = [common::cells(4), common::cells(4), common::cells(4) - 1];
        let s = land::weigh(&b, &sim.world, cell, v);
        let force = (s.force * 1000) as i64;
        let l = land::Landing { tick: 0, until: 0, cell, wall: false, force, foot: force / 2, speed: v, way: 0, ground: 0 };
        for k in bone::broken(&b, &l) { hit[match k { Bone::Tibia => 0, Bone::Femur => 1, _ => 2 }] += 1 }
    }
    hit.map(|h| h * 1000 / n as i64)
}

/// Over many falls. Soldiers under round parachutes come down at 6.7 m/s, as from 2.3 m, trained and rolling: 1.5 fractures
/// in 1,000 jumps, half of them at the ankle (63,487 jumps, ADA571307). In emergency departments, 17 % of those who
/// fell 5 m or more had major injuries (Goodacre et al. 1999, abstract), and 39 % of those who fell 3.4 m on average, most of
/// them sent home, had something broken or out of joint anywhere (460 falls, PMC5585825): those came down every way
/// there is, on every kind of ground, and those who didn't come to a hospital aren't counted. So: hardly any below 2.3 m,
/// few at 3, a good part at 5, nearly all at 10.
#[test]
fn the_share_that_break_goes_with_the_height() {
    let adults = |id: u64| Build::villager(id % 2 == 0, 20 + (id / 2 % 50) as u8);
    let young = |id: u64| Build { mass: 78_000_000_000, height: 1_760_000, leg: 932_000, who: Who::Man { age: 20 + (id % 15) as u8 }, ..Build::MAN };
    let (stone, soil) = (floor(STONE, 8, 0), floor(SOIL, 8, 0));
    println!("‰ of adults (20 to 69) with a broken shin, thigh, pelvis");
    let mut all = Vec::new();
    for cm in [50, 100, 150, 230, 300, 400, 500, 600, 800, 1_000, 1_500] {
        let (a, b) = (share(&stone, cm, 4_000, adults), share(&soil, cm, 4_000, adults));
        println!("{:>4.1} m: stone {a:?}, soil {b:?}", cm as f64 / 100.0);
        assert!((0..3).all(|k| b[k] <= a[k]));
        all.push((cm, a));
    }
    let jumpers = share(&soil, 230, 20_000, young);
    println!("young men on soil at 6.7 m/s: {jumpers:?}");
    let at = |cm: i64| all.iter().find(|x| x.0 == cm).unwrap().1[0];
    assert!(jumpers[0] <= 5, "{jumpers:?}");
    assert!(at(100) <= 10 && at(300) < 390 && at(500) > 170 && at(1_000) > 900, "{all:?}");
    assert!(all.windows(2).all(|w| (0..3).all(|k| w[0].1[k] <= w[1].1[k])));
}

/// The same fall ends the same way, whatever the tick, and two alike in all but their bones may part.
#[test]
fn the_same_fall_always_ends_the_same_way() {
    let fall = |id: u64, start: u64| {
        let mut sim = floor(STONE, 8, 45);
        sim.world.tick = start;
        let mut bodies = dropped(id, Build::MAN, 45);
        run(&mut sim, &mut bodies, 60);
        let b = bodies.list.remove(0);
        b.wounds.list.iter().map(|w| (w.site, w.depth, w.bone, w.vessel, w.b0)).collect::<Vec<_>>()
    };
    let mut ends = [0; 2];
    for id in 1..=24 {
        let first = fall(id, 0);
        for start in [13, 1_000_007] { assert_eq!(fall(id, start), first, "body {id}") }
        ends[first.iter().any(|w| w.2 == Bone::Tibia) as usize] += 1;
        assert!(first.iter().all(|w| w.0 != Site::Head && w.0 != Site::Arm), "on its feet: {first:?}");
    }
    println!("from 4.5 m, of 24 men {} broke a leg", ends[1]);
    assert!(ends[0] > 0 && ends[1] > 0, "{ends:?}");
}

/// With a broken leg he lies where he fell, and nothing he is told gets him up, till it bears him; then he
/// gets up by himself, or when his mind chooses to. So does a roe. Saved and loaded he lies there still.
#[test]
fn on_a_broken_leg_nobody_stands() {
    for (build, rise) in [(Build::MAN, Rise::ByItself), (Build::MAN, Rise::Chosen), (Build::DEER, Rise::ByItself)] {
        let mut sim = floor(STONE, 24, 0);
        // (Broken as it lay fallen, and as it stood.)
        for stood in [false, true] {
            let mut bodies = dropped(1, build, if stood { 0 } else { 2 });
            bodies.list[0].rise = rise;
            if !stood { run(&mut sim, &mut bodies, 8); }
            bodies.list[0].wounds.add_break(Cause::Fall, Bone::Tibia, false, 0, 500, 65_000);
            // (Its blood is another matter: `wounds`.)
            bodies.list[0].wounds.list[0].b0 = 0;
            run(&mut sim, &mut bodies, 200);
            let lies = |b: &Body| matches!(b.mode, Mode::Lie { .. } | Mode::Collapse(_));
            assert!(lies(&bodies.list[0]), "{:?}", bodies.list[0].mode);
            assert!(!bodies.list[0].can_rise());
            for act in [Act::Stand, Act::WalkTo { goal: [10 * DM, 4 * DM], speed: 50_000 }] { assert_eq!(bodies.act(1, act, &mut sim), Some(Outcome::Refused)) }
            run(&mut sim, &mut bodies, 200);
            assert!(lies(&bodies.list[0]));
            let mut back = save::decode(&save::encode(&bodies)).unwrap();
            assert_eq!(back.digest(), bodies.digest());
            let days = fv_wounds::break_of(Bone::Tibia).use_days;
            for b in bodies.list.iter_mut().chain(back.list.iter_mut()) { b.wounds.list[0].healed_s = days * 86_400 - 1 }
            let out = run(&mut sim, &mut bodies, 200);
            if rise == Rise::ByItself { assert!(out.contains(&Outcome::Up) && bodies.list[0].mode == Mode::Stand, "stood {stood}: {out:?} {:?}", bodies.list[0].mode) } else {
                assert!(lies(&bodies.list[0]) && bodies.list[0].can_rise());
                assert_ne!(bodies.act(1, Act::Stand, &mut sim), Some(Outcome::Refused));
                run(&mut sim, &mut bodies, 200);
                assert_eq!(bodies.list[0].mode, Mode::Stand);
            }
        }
    }
}

/// Eight bruises more don't heal a broken leg, and a fall with a list full of wounds still breaks what it breaks.
#[test]
fn bruises_do_not_heal_a_broken_leg() {
    let mut sim = floor(STONE, 8, 0);
    let mut bodies = dropped(1, Build::MAN, 0);
    bodies.list[0].wounds.add_break(Cause::Fall, Bone::Tibia, false, 0, 500, 65_000);
    bodies.list[0].wounds.list[0].healed_s = 86_400;
    for t in 0..20 { sim.world.tick += t; bodies.wound(1, Cause::Blunt, Site::Arm, Depth::Bruise, &sim).unwrap(); }
    assert!(!bodies.list[0].wounds.bears_weight() && bodies.list[0].wounds.list.len() == fv_wounds::MAX);
    let mut sim = floor(STONE, 8, 150);
    let mut bodies = dropped(1, Build::MAN, 150);
    for _ in 0..8 { bodies.wound(1, Cause::Blunt, Site::Arm, Depth::Cut, &sim).unwrap(); }
    run(&mut sim, &mut bodies, 60);
    assert_eq!(bones(&bodies.list[0]).len(), 3, "{:?}", bodies.list[0].wounds.list);
}

/// One who goes down as he eats, faint or with a broken leg, swallows what is in his mouth and is told what he ate.
#[test]
fn who_goes_down_eating_keeps_his_food() {
    for faints in [true, false] {
        let mut sim = floor(STONE, 8, 0);
        let mut bodies = dropped(1, Build::MAN, 0);
        let b = &mut bodies.list[0];
        b.hands[0] = Some(Held { substance: LEAVES, solid: [30_000_000, 0, 0], water: 5_000_000, energy: 0 });
        (b.start_energy, b.start_mass) = (b.energy(), b.mass());
        assert_eq!(bodies.act(1, Act::Eat { hand: 0 }, &mut sim), None);
        for _ in 0..100 { run(&mut sim, &mut bodies, 1); if bodies.list[0].mouth().0 > 0 { break } }
        assert!(bodies.list[0].mouth().0 > 0);
        let b = &mut bodies.list[0];
        if faints { b.wounds.lost_ul = fv_wounds::Wounds::volume(65_000, wounds::species(&b.build)) * 350 } else { b.wounds.add_break(Cause::Fall, Bone::Tibia, false, 0, 0, 65_000); }
        let out = run(&mut sim, &mut bodies, 25);
        assert_eq!(bodies.list[0].gap(), (0, 0), "faints {faints}");
        assert!(matches!(out[..2], [Outcome::Interrupted, Outcome::Ate { mass: 1.., .. }]), "{out:?}");
        assert!(matches!(bodies.list[0].mode, Mode::Collapse(_)));
    }
}

/// He can be carried, as often as need be, and is laid down, not stood up.
#[test]
fn the_lame_are_carried() {
    let mut sim = floor(STONE, 24, 0);
    let mut bodies = dropped(1, Build::WOMAN, 0);
    bodies.add(Body::new(2, Build::MAN, Build::MAN.mass, [8 * DM, 4 * DM, 4 * DM], Build::MAN.store_uj()));
    bodies.list[0].wounds.add_break(Cause::Fall, Bone::Tibia, false, 0, 0, 51_000);
    run(&mut sim, &mut bodies, 200);
    for turn in 0..3 {
        let to = bodies.list[0].pos;
        let from = bodies.list[1].pos;
        if (to[0] - from[0]).abs() > 400_000 { bodies.act(2, Act::WalkTo { goal: [to[0] + 300_000, to[1]], speed: mm_s(800) }, &mut sim); run(&mut sim, &mut bodies, 60); }
        assert_eq!(bodies.act(2, Act::Carry { partner: 1 }, &mut sim), None, "turn {turn}");
        run(&mut sim, &mut bodies, 40);
        assert_eq!(bodies.act(2, Act::Stand, &mut sim), None);
        let out = run(&mut sim, &mut bodies, 40);
        assert!(out.contains(&Outcome::SetDown) && !out.contains(&Outcome::Up), "{out:?}");
        assert!(matches!(bodies.list[0].mode, Mode::Lie { .. }), "{:?}", bodies.list[0].mode);
    }
}

/// An animal that fainted with a broken leg gets up once both are mended.
#[test]
fn a_roe_that_fainted_lame_gets_up() {
    let mut sim = floor(STONE, 24, 0);
    let mut bodies = dropped(1, Build::DEER, 0);
    let b = &mut bodies.list[0];
    b.wounds.lost_ul = fv_wounds::Wounds::volume(25_000, wounds::species(&b.build)) * 301;
    run(&mut sim, &mut bodies, 60);
    assert_eq!(bodies.list[0].faint, wounds::Faint::Down);
    bodies.list[0].wounds.add_break(Cause::Fall, Bone::Tibia, false, 0, 0, 25_000);
    bodies.list[0].wounds.list[0].b0 = 0;
    run(&mut sim, &mut bodies, 12_000);
    assert!(bodies.list[0].faint == wounds::Faint::No && bodies.list[0].mode != Mode::Stand, "{:?}", bodies.list[0].mode);
    bodies.list[0].wounds.list[0].healed_s = 84 * 86_400;
    run(&mut sim, &mut bodies, 200);
    assert_eq!(bodies.list[0].mode, Mode::Stand);
}

/// A wall of leaves a hand's breadth thick can't push back harder than leaves can: nobody breaks a rib on it.
#[test]
fn leaves_are_no_stone_wall() {
    let hit = |of: u8, thick: usize| {
        let mut sim = floor(STONE, 40, 0);
        let c = Cell::solid_of(of, 1000, 2, celsius(15), &sim.world.subs);
        for x in 30..30 + thick { for y in 0..8 { for z in 4..22 { common::set(&mut sim.world, x, y, z, c) } } }
        let mut b = dropped(1, Build::MAN, 0).list.remove(0);
        b.pos[0] = 30 * DM - 1;
        let y = b.pos[1];
        bone::into_wall(&mut b, &sim.world, [mm_s(6_000), 0], [30 * DM - 1, y], [common::cells(30), common::cells(4)]);
        b.landed.unwrap().force / 1_000_000
    };
    let [stone, leaves, hedge] = [hit(STONE, 1), hit(LEAVES, 1), hit(LEAVES, 6)];
    println!("6 m/s into stone {stone} N, a hand's breadth of leaves {leaves} N, 60 cm of them {hedge} N");
    assert!(stone > 8_000 && leaves < 1_000 && hedge < stone);
}

/// Into a wall: at a walk the arms take it; at a run the chest does, harder the faster, and at a sprint
/// ribs go. Along it, or up to a low one, nothing.
#[test]
fn running_into_a_wall_hurts_by_the_speed() {
    let into = |mm: i64, high: usize, goal: [i64; 2]| {
        let mut sim = floor(STONE, 160, 0);
        let stone = Cell::solid_of(STONE, 1000, 2, celsius(15), &sim.world.subs);
        for y in 0..8 { for z in 4..4 + high { common::set(&mut sim.world, 152, y, z, stone) } }
        let mut sim = Sim::new(sim.world, Sky::NIGHT);
        let mut bodies = dropped(3, Build::MAN, 0);
        // (Far enough off to get up its speed.)
        bodies.list[0].pos[0] = 152 * DM - 1_000_000 - mm * mm / 7;
        assert_eq!(bodies.act(3, Act::WalkTo { goal, speed: mm_s(mm) }, &mut sim), None);
        let mut hit = None;
        let mut out = Vec::new();
        for _ in 0..400 {
            sim.world.tick += 1;
            out.extend(bodies.step(&mut sim).into_iter().map(|o| o.1));
            if let Some((_, l)) = bodies.landings(sim.world.tick).next() { hit = Some(*l) }
            if out.contains(&Outcome::Blocked) || out.contains(&Outcome::Arrived) { break }
        }
        assert!(out.contains(&Outcome::Blocked), "{out:?}");
        assert_eq!(bodies.list[0].gap(), (0, 0));
        (hit, bones(&bodies.list[0]))
    };
    let mut was = 0;
    for mm in [500, 1_300, 2_000, 3_000, 4_500, 7_000] {
        let (hit, broke) = into(mm, 18, [600 * DM, 4 * DM]);
        let l = hit.unwrap();
        println!("{} m/s: {:.2} kN over {} mm, {broke:?}", mm as f64 / 1000.0, l.force as f64 / 1e9, l.way / 1000);
        assert!(l.wall && l.force > was && l.speed <= mm_s(mm) + 1);
        was = l.force;
        assert_eq!(!broke.is_empty(), mm >= 7_000 || broke == [Bone::Ribs] && mm > 3_000, "{mm}: {broke:?}");
    }
    assert_eq!(into(4_000, 5, [600 * DM, 4 * DM]), (None, vec![]));
}

/// Animals drop from twice their height and go on.
#[test]
fn animals_jump_down_whole() {
    for build in [Build::DEER, Build::FOX, Build::HARE, Build::GREAT_TIT] {
        for id in 1..=20 {
            let mut sim = floor(STONE, 8, 20);
            let mut bodies = dropped(id, build, build.height / DM * 2);
            let out = run(&mut sim, &mut bodies, 100);
            assert!(bones(&bodies.list[0]).is_empty() && out.contains(&Outcome::Up), "{id}: {out:?} {:?}", bodies.list[0].wounds);
        }
    }
}

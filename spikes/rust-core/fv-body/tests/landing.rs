//! A landing takes time (`land`): how hard it is comes from how far the legs bend and the ground gives, and
//! is checked against forces measured on people.

mod common;
use common::DM;
use fv_body::body::*;
use fv_body::land::{self, sum, Fold, Landing, Layer};
use fv_body::units::*;
use fv_body::*;
use fv_core::cell::Cell;
use fv_core::rad::Sky;
use fv_core::scene::{bond_all, natural_bonds};
use fv_core::sim::Sim;
use fv_core::substance::*;
use fv_core::units::celsius;

/// A floor 4 dm deep, its top one of `top`, and room to fall `high` dm onto it.
fn floor(top: u8, high: usize) -> Sim {
    let mut w = common::world(8, 8, (4 + high + 20).next_multiple_of(8), 7, celsius(15));
    let subs = w.subs.clone();
    for z in 0..4 { for y in 0..8 { for x in 0..8 {
        let of = if z == 3 { top } else { STONE };
        common::set(&mut w, x, y, z, Cell::solid_of(of, 1000, if of == STONE { 2 } else { 100 }, celsius(15), &subs));
    } } }
    bond_all(&mut w, natural_bonds);
    Sim::new(w, Sky::NIGHT)
}

/// Drops `b` from `mm` onto `top`; the books looked at every tick. The landing, and the body after it.
fn drop_on(top: u8, build: Build, mm: i64, change: impl Fn(&mut Body)) -> (Landing, Body) {
    let mut sim = floor(top, mm as usize / 100);
    let mut bodies = Bodies::default();
    let mut b = Body::new(1, build, build.mass, [4 * DM + CELL / 2, 4 * DM + CELL / 2, 4 * DM + mm * 1000], build.store_uj());
    b.mode = Mode::Fall { from_z: b.pos[2] };
    change(&mut b);
    bodies.add(b);
    for tick in 0..100 {
        bodies.write_loads(&mut sim.world);
        sim.step();
        bodies.step(&mut sim);
        assert_eq!((sim.energy_gap(), sim.mass_gap(), sim.world.first_impossible()), (0, 0, None), "tick {tick}");
        assert_eq!((bodies.list[0].gap(), bodies.list[0].first_impossible()), ((0, 0), None), "tick {tick}");
        let found = bodies.landings(sim.world.tick).next().map(|(id, l)| { assert_eq!(id, 1); *l });
        if let Some(l) = found { return (l, bodies.list.remove(0)) }
    }
    panic!("never came down");
}

/// Peak force on one foot, body weights.
fn weights(l: &Landing, b: &Body) -> f64 { l.foot as f64 / b.weight_un() as f64 }

/// Niu et al. 2014 (BioMed Res Int, PMC4160626) pooled the peak force under one foot in drops of 10 to 103 cm, by
/// studies sampled at 1,000 to 1,200 Hz: 0.49·√cm + 0.37 body weights. The studies are far apart: at 60 cm their means run
/// from 2.38 to 4.91, the curve giving 4.17. Nothing in `land` was set by these forces.
#[test]
fn a_landing_is_as_hard_as_measured_ones() {
    let niu = |cm: f64| 0.49 * cm.sqrt() + 0.37;
    let (low, high) = (2.38 / niu(60.0), 4.91 / niu(60.0));
    for build in [Build::PERSON, Build::MAN, Build::WOMAN] {
        for cm in [30, 40, 60, 80, 100, 130] {
            let (l, b) = drop_on(STONE, build, cm * 10, |_| {});
            let (got, want) = (weights(&l, &b), niu(cm as f64));
            // Its knees, from how far it went down (they begin bent by 20°).
            let leg = (build.leg - build.height * 35 / 1000) as f64;
            let knees = 2.0 * (10f64.to_radians().cos() - l.way as f64 / leg).acos().to_degrees();
            println!("{} kg from {cm} cm: {got:.2} body weights a foot, Niu {want:.2} ({:+.0} %); down {} mm, knees to {knees:.0}°", build.mass / 1_000_000_000, (got / want - 1.0) * 100.0, l.way / 1000);
            assert!((low..=high).contains(&(got / want)), "{cm} cm: {got} against {want}");
        }
    }
}

/// The knees go on bending with the height, as people's do, and no further than they can; from there
/// on it gets harder faster.
#[test]
fn legs_bend_with_the_height_to_their_deepest() {
    let mut was = (0, 0);
    for dm in [1, 3, 6, 10, 15, 20, 30, 40, 50, 60, 80, 100] {
        let (l, b) = drop_on(STONE, Build::PERSON, dm * 100, |_| {});
        println!("{} m: {:.1} kN on a foot, {:.1} body weights, down {} mm", dm as f64 / 10.0, l.foot as f64 / 1e9, weights(&l, &b), l.way / 1000);
        assert!(l.force > was.0 && l.way > was.1);
        was = (l.force, l.way);
    }
}

/// Stone, soil, moss, leaves: the softer it is, the gentler, and the more of it the ground takes.
#[test]
fn soft_ground_is_gentler() {
    let at = |of: u8| drop_on(of, Build::PERSON, 3_000, |_| {}).0;
    let [stone, soil, moss] = [STONE, SOIL, MOSS].map(at);
    println!("3 m: stone {stone:?}\nsoil {soil:?}\nmoss {moss:?}");
    assert!(soil.force < stone.force && moss.force < stone.force);
    // A foot's pressure on soil no more than it bears, until it is pressed together.
    assert!(soil.ground > 1_000_000 * 50 && stone.ground < 1_000_000);
    assert!(moss.ground > stone.ground);
}

/// One whose legs do nothing for it comes down harder than one who is ready.
#[test]
fn the_limp_land_hard() {
    let ready = drop_on(STONE, Build::PERSON, 1_000, |_| {}).0;
    let asleep = drop_on(STONE, Build::PERSON, 1_000, |b| b.asleep = true).0;
    println!("1 m: ready {} N, asleep {} N", ready.force / 1_000_000, asleep.force / 1_000_000);
    assert!(asleep.force > ready.force * 11 / 10);
}

/// Animals too: a hop down is nothing to them.
#[test]
fn animals_land_on_all_their_feet() {
    for build in [Build::DEER, Build::FOX, Build::HARE, Build::GREAT_TIT] {
        for cm in [30, 100, 300] {
            let (l, b) = drop_on(STONE, build, cm * 10, |_| {});
            println!("{} g from {cm} cm: {:.1} body weights on its hardest foot, down {} mm of a leg of {}", build.mass / 1_000_000, weights(&l, &b), l.way / 1000, build.leg / 1000);
            assert!(l.foot > 0 && l.foot <= l.force / 2 + 1);
        }
    }
}

/// The force is on the ground when the engine next looks at its joints, once, and then gone.
#[test]
fn the_ground_feels_it_once() {
    let mut sim = floor(STONE, 10);
    let mut bodies = Bodies::default();
    let mut b = Body::new(1, Build::PERSON, 70_000_000_000, [4 * DM + CELL / 2, 4 * DM + CELL / 2, 14 * DM], 50_000_000_000);
    b.mode = Mode::Fall { from_z: b.pos[2] };
    bodies.add(b);
    let mut felt = 0;
    let mut force = 0;
    for _ in 0..60 {
        bodies.write_loads(&mut sim.world);
        // (Over both his soles.)
        let all: i64 = sim.world.body_loads.values().sum();
        if sim.world.tick % sim.structure_every == 0 && all > 2 * bodies.list[0].weight_un() { felt += 1; assert!((all - force).abs() < 2_000_000 && sim.world.body_loads.len() > 2, "{all} for {force}") }
        sim.step();
        bodies.step(&mut sim);
        if let Some((_, l)) = bodies.landings(sim.world.tick).next() { force = l.force }
    }
    assert!(force > 0 && felt == 1 && bodies.list[0].landed.is_none(), "{felt}");
}

/// The sum against the same landing worked out in ten thousand small steps.
#[test]
fn the_sum_is_what_small_steps_come_to() {
    let coin = |a: u64, b: u64, n: u64| (fv_core::rng::hash(11, a, b, 0) % n) as i128;
    let mut worst = 0f64;
    for k in 0..400u64 {
        let w = 1_000 + coin(k, 0, 1_000_000);
        // (Up to 30 m of its own weight, legs of up to a metre and a bit.)
        let deepest = 50_000_000 + coin(k, 1, 400_000_000);
        let leg = deepest * 1000 / (w * (3 + coin(k, 2, 30)));
        let folded = leg * (20 + coin(k, 3, 100)) / 100;
        let fold = Fold { gives: folded.max(1), most: deepest * coin(k, 7, 1_000) / 1000, hard: (folded * (10 + coin(k, 8, 90)) / 100).max(1) };
        let energy = w * coin(k, 4, 30_000) * 1_000_000;
        let layers: Vec<Layer> = (0..coin(k, 5, 5)).map(|i| Layer { soft: coin(k, 10 + i as u64, 1 + leg as u64), yields: coin(k, 20 + i as u64, 40) * w, crush: coin(k, 30 + i as u64, 100) * 1_000_000 }).collect();
        let limp = coin(k, 6, 5) == 0;
        let got = sum(w, energy, leg.max(1), deepest, limp, fold, &layers);
        // By force, in small steps of it.
        let (mut left, mut f, mut way, mut ground, mut bent) = (energy as f64, 0f64, 0f64, 0f64, 0f64);
        let mut crushed = vec![false; layers.len()];
        let df = got.force as f64 / 20_000.0;
        'end: while df > 0.0 {
            for (l, done) in layers.iter().zip(&mut crushed) {
                if *done || f < l.yields as f64 { continue }
                *done = true;
                let net = f - w as f64;
                let d = if net > 0.0 { (left / net).min(l.crush as f64) } else { l.crush as f64 };
                left -= net * d; way += d; ground += f * d;
                if left <= 0.0 && net > 0.0 { break 'end }
            }
            let deep = limp || f * leg.max(1) as f64 / 1000.0 >= deepest as f64;
            let (cl, cg) = (if deep && bent >= fold.most as f64 { fold.hard } else if deep { fold.gives } else { leg.max(1) } as f64, layers.iter().map(|l| l.soft).sum::<i128>() as f64);
            if deep { bent += cl * df / 1000.0 }
            let dx = (cl + cg) * df / 1000.0;
            left -= (f + df / 2.0 - w as f64) * dx; way += dx; ground += (f + df / 2.0) * cg * df / 1000.0;
            f += df;
            if left <= 0.0 && f > w as f64 { break }
        }
        let off = |a: f64, b: i128| (a - b as f64).abs() / (b as f64).abs().max(1e6);
        worst = worst.max(off(f, got.force)).max(off(way, got.way)).max(off(ground, got.ground));
        assert!(off(f, got.force) < 0.01 && off(way, got.way) < 0.01 && off(ground, got.ground) < 0.02, "{k}: {got:?} against {f:.0} {way:.0} {ground:.0}");
    }
    println!("furthest off {:.2} %", worst * 100.0);
}

/// Every drop to 40 m, every kind of body: a number that holds, harder the higher.
#[test]
fn harder_the_higher() {
    let sim = floor(SOIL, 0);
    for build in [Build::MAN, Build::villager(true, 1), Build::DEER, Build::HARE, Build::GREAT_TIT, Build { mass: 2_000_000_000_000, height: 5_000_000, leg: 2_500_000, ..Build::PERSON }] {
        let b = Body::new(1, build, build.mass, [4 * DM, 4 * DM, 4 * DM], build.store_uj());
        let mut was = 0;
        for v in (0..1_500_000).step_by(1_000) {
            let s = land::weigh(&b, &sim.world, [common::cells(4), common::cells(4), common::cells(4) - 1], v);
            assert!(s.force >= was && s.way >= 0 && s.ground >= 0, "{v}: {s:?}");
            was = s.force;
        }
    }
}

/// Nobody gives by much more than their legs are long, however hard they come down.
#[test]
fn nobody_folds_up_further_than_there_is_of_them() {
    for (build, m) in [(Build::MAN, 10), (Build::HARE, 10), (Build::FOX, 10), (Build::DEER, 10), (Build::MAN, 30)] {
        let (l, b) = drop_on(STONE, build, m * 1_000, |_| {});
        println!("{:.1} kg from {m} m: {:.0} body weights, {} mm on legs of {}", b.mass() as f64 / 1e9, l.force as f64 / b.weight_un() as f64, l.way / 1000, build.leg / 1000);
        assert!(l.way <= build.leg * 12 / 10, "{} on legs of {}", l.way, build.leg);
    }
}

/// Into water twice as deep as he is tall: it slows him before the bottom, he sinks the rest of the way at a walk, and breaks nothing.
/// What it took is heat in it. A puddle slows nobody.
#[test]
fn deep_water_breaks_a_fall() {
    let fall = |water: usize, dm: usize| {
        let mut w = common::world(8, 8, (4 + water + dm + 20).next_multiple_of(8), 7, celsius(15));
        let subs = w.subs.clone();
        let (stone, full) = (Cell::solid_of(STONE, 1000, 2, celsius(15), &subs), Cell::puddle(CELL / 1000, celsius(15), &subs));
        let walls = |x: usize, y: usize| x == 0 || y == 0 || x == 7 || y == 7;
        for z in 0..4 + water { for y in 0..8 { for x in 0..8 { common::set(&mut w, x, y, z, if z < 4 || walls(x, y) { stone } else { full }) } } }
        bond_all(&mut w, natural_bonds);
        let mut sim = Sim::new(w, Sky::NIGHT);
        let mut bodies = Bodies::default();
        let mut b = Body::new(1, Build::MAN, Build::MAN.mass, [4 * DM + CELL / 2, 4 * DM + CELL / 2, (4 + water + dm) as i64 * DM], Build::MAN.store_uj());
        b.mode = Mode::Fall { from_z: b.pos[2] };
        b.bone = -3_000;
        bodies.add(b);
        for tick in 0..400 {
            bodies.write_loads(&mut sim.world);
            sim.step();
            bodies.step(&mut sim);
            assert_eq!((sim.energy_gap(), sim.mass_gap(), sim.world.first_impossible()), (0, 0, None), "tick {tick}");
            assert_eq!((bodies.list[0].gap(), bodies.list[0].first_impossible()), ((0, 0), None), "tick {tick}");
            let found = bodies.landings(sim.world.tick).next().map(|(_, l)| *l);
            if let Some(l) = found { return (l.speed as f64 * 20.0 / 1e6, tick, bodies.list[0].wounds.list.iter().any(|w| w.depth == fv_wounds::Depth::Break)) }
        }
        panic!("never came down");
    };
    for dm in [30, 80] {
        let (dry, deep) = (fall(0, dm), fall(40, dm));
        println!("{dm} dm: onto stone {dry:?}, into 4 m of water {deep:?}");
        assert!(dry.2 && !deep.2 && deep.0 < dry.0 / 2.0, "{dry:?} {deep:?}");
    }
    let (shallow, sinks) = (fall(10, 30), fall(60, 1));
    println!("3 m into 1 m: {shallow:?}; let go at the top of 6 m: {sinks:?}");
    assert!(shallow.0 > 4.0 && sinks.0 < 1.5, "{shallow:?} {sinks:?}");
}

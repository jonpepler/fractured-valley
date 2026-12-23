//! Drawn figures stay out of the stone: over whole runs of each scene the
//! video shows (walk-fall, climb, hug, carry, eat) and of animals on rough
//! ground, every joint and every point along every bone (every ≤ 0.25
//! cell), at each tick and half way to the next, is outside solid cells
//! (by more than 0.1 cell, 1 cm, so a foot or hand resting on a face counts as
//! outside). Run with `--nocapture` for the count per scene.

mod common;
use common::{cells, DM};
use fv_body::body::*;
use fv_body::units::*;
use fv_body::*;
use fv_core::cell::Cell;
use fv_core::rad::Sky;
use fv_core::scene::{bond_all, natural_bonds};
use fv_core::sim::Sim;
use fv_core::substance::*;
use fv_core::units::celsius;
use fv_core::world::World;

const KG: i64 = 1_000_000_000;

/// The world's clock only (bodies read and warm the world; nothing here
/// needs its physics).
fn clock(sim: &mut Sim) { sim.world.tick += 1 }

fn stone(w: &World) -> Cell { Cell::solid_of(STONE, 1000, 2, celsius(15), &w.subs.clone()) }

/// Whether `p` (cells) is inside solid matter by more than 0.1 cell (1 cm).
fn buried(w: &World, p: [f32; 3]) -> bool {
    let e = 0.1;
    let at = |d: [f32; 3]| ground::solid(w, [(p[0] + d[0]).floor() as i64, (p[1] + d[1]).floor() as i64, (p[2] + d[2]).floor() as i64]);
    at([0.0; 3]) && [[e, 0.0, 0.0], [-e, 0.0, 0.0], [0.0, e, 0.0], [0.0, -e, 0.0], [0.0, 0.0, e], [0.0, 0.0, -e]].iter().all(|d| at(*d))
}

/// Points of `bodies`' figures (joints and along bones) inside solids, at
/// `tick` and `tick + 0.5`; the first few described in `first`.
fn count(bodies: &Bodies, w: &World, tick: u64, first: &mut Vec<String>) -> usize {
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
                        if first.len() < 6 { first.push(format!("tick {tick}+{frac}: body {} {:?} bone {a}-{c} at {p:.2?}", b.id, std::mem::discriminant(&b.mode))) }
                    }
                }
            }
        }
    }
    n
}

/// Run a scene for `ticks`, calling `drive` with each tick's outcomes;
/// returns the buried points over the run.
fn run(name: &str, w: World, mut bodies: Bodies, ticks: u64, mut drive: impl FnMut(u64, &mut Sim, &mut Bodies, &[(u64, Outcome)])) -> usize {
    let mut sim = Sim::new(w, Sky::NIGHT);
    let mut last = Vec::new();
    let mut n = 0;
    let mut first = Vec::new();
    let mut modes = std::collections::BTreeSet::new();
    for tick in 0..ticks {
        clock(&mut sim);
        drive(tick, &mut sim, &mut bodies, &last);
        last = bodies.step(&mut sim);
        for b in &bodies.list { modes.insert(format!("{:?}", b.mode).split([' ', '(', '{']).next().unwrap_or("").to_string()); }
        n += count(&bodies, &sim.world, sim.world.tick, &mut first);
    }
    eprintln!("{name}: {n} buried points over {ticks} ticks; modes {modes:?}");
    for f in &first { eprintln!("  {f}") }
    n
}

fn person(id: u64, kg: i64, pos: [i64; 3]) -> Body { Body::new(id, Build::PERSON, kg * KG, pos, 50_000_000_000) }

fn flat(nx: usize, ny: usize, nz: usize) -> World {
    let mut w = common::world(nx, ny, nz, 7, celsius(15));
    let s = stone(&w);
    for z in 0..4 { for y in 0..ny { for x in 0..nx { common::set(&mut w, x, y, z, s) } } }
    w
}

/// Up steps to a platform, off its 2.5 m edge, a fall, lying, up, on.
#[test]
fn walk_fall() {
    let mut w = flat(80, 12, 50);
    let s = stone(&w);
    for x in 20..64usize {
        let top = (6 + 2 * ((x - 20) / 3)).min(29);
        for z in 4..top { for y in 0..12 { common::set(&mut w, x, y, z, s) } }
    }
    bond_all(&mut w, natural_bonds);
    let mut bodies = Bodies::default();
    bodies.add(person(1, 70, [5 * DM + 50_000, 6 * DM + 50_000, 4 * DM]));
    let goal = [74 * DM, 6 * DM + 50_000];
    let n = run("walk-fall", w, bodies, 420, |t, sim, b, last| {
        if t == 0 || last.iter().any(|o| o.1 == Outcome::Up) { b.act(1, Act::WalkTo { goal, speed: mm_s(1_400) }, sim); }
    });
    assert_eq!(n, 0);
}

/// A climb up a rough stone wall with ledges, to the top.
#[test]
fn climb() {
    let (nx, ny, nz) = (24, 12, 40);
    let mut w = flat(nx, ny, nz);
    let s = stone(&w);
    for z in 4..30 { for y in 0..ny { for x in 18..nx { common::set(&mut w, x, y, z, s) } } }
    for z in (10..26).step_by(6) { for y in 0..ny { common::set(&mut w, 17, y, z, s) } }
    bond_all(&mut w, natural_bonds);
    let mut bodies = Bodies::default();
    bodies.add(person(1, 70, [18 * DM - 250_000, 6 * DM, 4 * DM]));
    let n = run("climb", w, bodies, 900, |t, sim, b, _| {
        if t == 1 { b.act(1, Act::ClimbTo { goal: [20 * DM + 50_000, 6 * DM, 30 * DM] }, sim); }
    });
    assert_eq!(n, 0);
}

/// Two people hug, twice.
#[test]
fn hug() {
    let mut bodies = Bodies::default();
    bodies.add(person(1, 70, [10 * DM + 50_000, 6 * DM + 50_000, 4 * DM]));
    bodies.add(person(2, 60, [14 * DM + 50_000, 6 * DM + 50_000, 4 * DM]));
    let n = run("hug", flat(24, 12, 24), bodies, 160, |t, sim, b, last| {
        if t == 2 || last.iter().any(|o| o == &(1, Outcome::Hugged)) { b.act(1, Act::Hug { partner: 2 }, sim); }
    });
    assert_eq!(n, 0);
}

/// One lifts another over the shoulder, carries them 2 m, sets them down.
#[test]
fn carry() {
    let mut bodies = Bodies::default();
    bodies.add(person(1, 70, [10 * DM + 50_000, 6 * DM + 50_000, 4 * DM]));
    bodies.add(person(2, 60, [15 * DM + 50_000, 6 * DM + 50_000, 4 * DM]));
    let n = run("carry", flat(40, 12, 24), bodies, 200, |t, sim, b, last| {
        if t == 2 { assert_eq!(b.act(1, Act::Carry { partner: 2 }, sim), None) }
        for (id, o) in last {
            match (*id, o) {
                (1, Outcome::Lifted { .. }) => { b.act(1, Act::WalkTo { goal: [30 * DM, 6 * DM + 50_000], speed: mm_s(1_000) }, sim); }
                (1, Outcome::Arrived) => { b.act(1, Act::Stand, sim); }
                _ => {}
            }
        }
    });
    assert_eq!(n, 0);
}

/// A piece of wood picked up and eaten.
#[test]
fn eat() {
    let mut w = flat(24, 12, 24);
    let subs = w.subs.clone();
    common::set(&mut w, 10, 6, 4, Cell::solid_of(WOOD, 100, 120, celsius(15), &subs));
    let mut bodies = Bodies::default();
    bodies.add(person(1, 70, [9 * DM + 50_000, 6 * DM + 50_000, 4 * DM]));
    // The reach down to the cell at its feet is drawn too (a stoop).
    let n = run("eat", w, bodies, 330, |t, sim, b, last| {
        if t == 2 { assert_eq!(b.act(1, Act::Take { cell: common::cell_of_dm([10, 6, 4]), hand: 0 }, sim), None) }
        if last.iter().any(|o| matches!(o.1, Outcome::Took { .. })) { assert_eq!(b.act(1, Act::Eat { hand: 0 }, sim), None) }
    });
    assert_eq!(n, 0);
}

/// A deer and a fox walk, trot and gallop over terraces.
#[test]
fn animals() {
    let mut w = common::world(200, 12, 24, 7, celsius(15));
    let s = stone(&w);
    for x in 0..200usize {
        let h = if x >= 20 { [1, 2, 3, 3, 4, 5, 4, 3, 2, 1][(x - 20) / 7 % 10] } else { 0 };
        for y in 0..12 { for z in 0..4 + h { common::set(&mut w, x, y, z, s) } }
    }
    let mut bodies = Bodies::default();
    let sim = Sim::new(w.clone(), Sky::NIGHT);
    bodies.place(cells(5), cells(3), cells(20), Build::DEER, &sim.world);
    bodies.place(cells(5), cells(8), cells(20), Build::FOX, &sim.world);
    let n = run("animals", w, bodies, 240, |t, sim, b, _| {
        let speed = [1_000, 2_500, 6_000][(t / 80) as usize % 3];
        if t % 80 == 0 {
            b.act(1, Act::WalkTo { goal: [195 * DM, 3 * DM], speed: mm_s(speed) }, sim);
            b.act(2, Act::WalkTo { goal: [195 * DM, 8 * DM], speed: mm_s(speed * 7 / 10) }, sim);
        }
    });
    assert_eq!(n, 0);
}

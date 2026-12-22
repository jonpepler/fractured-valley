//! The brick pool and sleeping bricks: a world whose quiet bricks sleep is
//! the same, bit for bit, every tick, as one that steps every brick; bricks
//! really do sleep where nothing can reach them, and wake at once when
//! something does; and the pool's index doesn't depend on the order its
//! bricks were given in.

use fv_core::cell::Cell;
use fv_core::rad::{Radiation, Sky};
use fv_core::scene::{campfire, crib_and_tree, valley};
use fv_core::sim::{Command, Scheduled, Sim};
use fv_core::substance::{GRASS, SOIL, STONE};
use fv_core::transport::{apply_parts, diffuse_part};
use fv_core::units::*;
use fv_core::world::{BrickIndex, World, B, FACE_STEPS, NEIGHBOUR_STEPS, NO_SLOT};

fn heat(sim: &mut Sim, ticks: u64, points: &[[usize; 3]], energy: Energy) {
    for t in 0..ticks { for (i, p) in points.iter().enumerate() { sim.schedule(Scheduled { tick: t, peer: 0, seq: i as u32, command: Command::Heat { x: p[0] as u16, y: p[1] as u16, z: p[2] as u16, energy } }) } }
}

/// The golden valley: seed 5, 32³, lit for 40 ticks.
fn golden_valley() -> Sim {
    let v = valley(5, 32, 32, 60);
    let (cx, cy) = (v.crib.0.min(28), v.crib.1.min(28));
    let gz = v.ground_at(cx, cy) + 1;
    let mut sim = Sim::new(v.world, Sky::afternoon());
    heat(&mut sim, 40, &[[cx, cy, gz]], joules(250));
    sim
}

/// The dead tree, as fv-gpu's `resident` example builds it: a torch on
/// every third kindling point for 200 ticks.
fn dead_tree() -> Sim {
    let (w, torch) = crib_and_tree(4, 48, 48, true);
    let mut sim = Sim::new(w, Sky::afternoon());
    let points: Vec<[usize; 3]> = torch.iter().enumerate().filter(|(i, _)| i % 3 == 0).map(|(_, p)| *p).collect();
    heat(&mut sim, 200, &points, joules(500));
    sim
}

fn burning_campfire() -> Sim {
    let s = campfire(40, 32);
    let mut sim = Sim::new(s.world, Sky::afternoon());
    let points: Vec<[usize; 3]> = s.torch.iter().map(|p| [p.0, p.1, p.2]).collect();
    heat(&mut sim, 100, &points, joules(250));
    sim
}

/// A grass fire on deep ground (rock to 1.2 m, soil to 1.6 m, grass on
/// top), 48×48×32: the golden scenes' ground is too shallow for a whole
/// brick of it, so this is where bricks sleep.
fn deep_world() -> World {
    let n = 48;
    let mut w = World::new(n, n, 32, 7, celsius(18));
    let subs = w.subs.clone();
    let t = celsius(18);
    let (stone, soil, grass) = (Cell::solid_of(STONE, 1000, 2, t, &subs), Cell::solid_of(SOIL, 1000, 150, t, &subs), Cell::solid_of(GRASS, 1000, 200, t, &subs));
    for z in 0..16 { for y in 0..n { for x in 0..n { w.set(x, y, z, if z < 12 { stone } else { soil }) } } }
    for y in 0..n { for x in 0..n { w.set(x, y, 16, grass) } }
    w
}

fn deep_fire() -> Sim {
    let mut sim = Sim::new(deep_world(), Sky::afternoon());
    heat(&mut sim, 40, &[[24, 24, 16]], joules(250));
    sim
}

/// No sleeping piece more than 10 mm into anything, in every build (#54):
/// the ground or another piece, as it fell asleep and as the scene ends
/// (exact separating axes on the inset colliders).
fn sleep_bound(sim: &Sim) {
    let (now, what) = sim.bodies.deepest_asleep_um(&sim.world);
    let (g, p) = (sim.bodies.max_sleep_depth_um, sim.bodies.max_sleep_pair_um);
    assert!(now <= 10_000, "#54: a sleeping piece is {:.1} mm into something: {what}", now as f64 / 1000.0);
    assert!(g <= 10_000, "#54: a piece fell asleep {:.1} mm into the ground", g as f64 / 1000.0);
    assert!(p <= 10_000, "#54: a piece fell asleep {:.1} mm into another piece", p as f64 / 1000.0);
}

/// Steps `make()` with sleeping on and with every brick awake, side by side,
/// and checks they agree every tick. Returns the most bricks asleep.
fn same_as_awake(make: fn() -> Sim, ticks: u64, mut each: impl FnMut(u64, &mut Sim, &mut Sim)) -> usize {
    let mut on = make();
    let mut off = make();
    off.world.sleep.enabled = false;
    let mut most = 0;
    for t in 1..=ticks {
        each(t, &mut on, &mut off);
        on.step();
        off.step();
        assert_eq!(on.world.hash(), off.world.hash(), "tick {t}: the world differs with bricks asleep");
        assert_eq!(on.hash(), off.hash(), "tick {t}: the state differs with bricks asleep");
        assert_eq!(on.books, off.books, "tick {t}: the books differ");
        assert_eq!(on.energy_gap(), 0, "tick {t}");
        assert_eq!(on.mass_gap(), 0, "tick {t}");
        assert_eq!(on.first_impossible(), off.first_impossible(), "tick {t}");
        assert_eq!(on.first_impossible(), None, "tick {t}");
        assert_eq!(off.world.sleep.asleep, 0);
        most = most.max(on.world.sleep.asleep);
    }
    sleep_bound(&on);
    sleep_bound(&off);
    most
}

#[test]
fn the_golden_valley_is_the_same_with_bricks_asleep() {
    // Its radioactive ore sends ionising radiation through the ground every
    // tick, so no brick may sleep (sleep rule 4); this checks the rest of
    // the pool (index, watching, skipping) changes nothing.
    let most = same_as_awake(golden_valley, 100, |_, _, _| {});
    eprintln!("golden valley: at most {most} bricks asleep");
}

#[test]
fn the_dead_tree_is_the_same_with_bricks_asleep() {
    // Its ground is 60 cm deep, under grass: no brick is solid through.
    let most = same_as_awake(dead_tree, 200, |_, _, _| {});
    eprintln!("dead tree: at most {most} bricks asleep");
}

#[test]
fn a_campfire_is_the_same_with_bricks_asleep() {
    let most = same_as_awake(burning_campfire, 100, |_, _, _| {});
    eprintln!("campfire: at most {most} bricks asleep");
}

#[test]
fn a_grass_fire_with_radiation_as_a_field_is_the_same_with_bricks_asleep() {
    fn field() -> Sim { let mut s = deep_fire(); s.radiation = Radiation::Field; s }
    let most = same_as_awake(field, 60, |_, _, _| {});
    assert!(most > 0, "bricks sleep with radiation as a field too");
}

#[test]
fn bricks_under_a_grass_fire_sleep_and_stay_the_same() {
    let most = same_as_awake(deep_fire, 150, |_, _, _| {});
    // The 4×4 bricks of the bottom layer that touch no side of the box.
    assert_eq!(most, 16, "the deep rock's bricks sleep");
}

/// The bottom-layer brick under (24, 24): asleep by tick 10.
fn brick_under_centre(w: &World) -> usize { w.idx(24, 24, 0) / fv_core::world::BRICK_CELLS }

#[test]
fn a_command_beside_a_sleeping_brick_wakes_it_at_once() {
    let mut on = deep_fire();
    let mut off = deep_fire();
    off.world.sleep.enabled = false;
    let b = brick_under_centre(&on.world);
    for t in 1..=40u64 {
        if t == 20 {
            assert!(!on.world.sleep.awake[b], "the brick under the fire sleeps by tick 20");
            // Let fuel gas into a rock cell just above the sleeping brick (it
            // sits at z 0..8): it seeps into the brick's top cell this tick.
            for s in [&mut on, &mut off] {
                let tick = s.world.tick;
                s.schedule(Scheduled { tick, peer: 0, seq: 9, command: Command::Gas { x: 26, y: 27, z: 8, mass: Mass(50_000) } });
            }
            on.step_before_diffuse();
            assert!(on.world.sleep.awake[b], "woken before the tick's first phase");
            fv_core::transport::diffuse(&mut on.world, &on.flow);
            on.step_after_diffuse();
        } else {
            on.step();
        }
        off.step();
        assert_eq!(on.hash(), off.hash(), "tick {t}");
        assert_eq!((on.energy_gap(), on.mass_gap(), on.first_impossible()), (0, 0, None), "tick {t}");
        if t == 20 { assert!(on.world.sleep.awake[b], "it stays awake while the gas spreads") }
    }
}

#[test]
fn an_edit_beside_a_sleeping_brick_wakes_it() {
    same_as_awake(deep_fire, 30, |t, on, off| {
        if t == 15 {
            let b = brick_under_centre(&on.world);
            assert!(!on.world.sleep.awake[b]);
            for s in [&mut *on, &mut *off] {
                // Hot rock right above the sleeping brick: it conducts into
                // the brick's top cell on the next tick.
                let subs = s.world.subs.clone();
                s.world.set(25, 25, 8, Cell::solid_of(STONE, 1000, 2, celsius(300), &subs));
                // An edit is outside the books: open them afresh.
                s.books = fv_core::ledger::Books::open(&s.world);
            }
        }
    });
}

#[test]
fn peers_splitting_the_diffusion_agree_with_bricks_asleep() {
    // As the web peers drive a tick: their own share of the diffusion phase,
    // everyone's results applied, then the rest of the tick.
    let mut on = deep_fire();
    let mut off = deep_fire();
    off.world.sleep.enabled = false;
    for t in 1..=40 {
        on.step_before_diffuse();
        let bricks: Vec<usize> = on.world.brick_ids().collect();
        let (a, b): (Vec<usize>, Vec<usize>) = bricks.iter().partition(|&&b| b % 2 == 0);
        let mut parts = diffuse_part(&on.world, &on.flow, &a);
        parts.extend(diffuse_part(&on.world, &on.flow, &b));
        apply_parts(&mut on.world, &parts);
        on.step_after_diffuse();
        off.step();
        assert_eq!(on.hash(), off.hash(), "tick {t}");
    }
    assert!(on.world.sleep.asleep > 0);
}

#[test]
fn a_checkpoint_starts_every_brick_awake_and_stays_the_same() {
    let mut a = deep_fire();
    for _ in 0..20 { a.step() }
    assert!(a.world.sleep.asleep > 0);
    let mut b = fv_core::checkpoint::import(&fv_core::checkpoint::export(&a));
    assert_eq!(b.world.sleep.asleep, 0, "the flags are not in a checkpoint");
    assert_eq!(a.hash(), b.hash());
    for _ in 0..20 { a.step(); b.step(); assert_eq!(a.hash(), b.hash()) }
}

// ── the index ──────────────────────────────────────────────────────────────

fn shuffle<T>(v: &mut [T], mut seed: u64) {
    for i in (1..v.len()).rev() {
        seed = fv_core::rng::mix(seed.wrapping_add(i as u64));
        v.swap(i, (seed % (i as u64 + 1)) as usize);
    }
}

#[test]
fn the_index_is_the_same_whatever_order_its_bricks_come_in() {
    // A sparse set: a 5×4×3 box with holes, and a few bricks off at negative keys.
    let mut keys: Vec<[i32; 3]> = Vec::new();
    for z in 0..3 { for y in 0..4 { for x in 0..5 { if (x * 7 + y * 3 + z) % 4 != 0 { keys.push([x, y, z]) } } } }
    keys.extend([[-3, 1, 0], [-2, -2, -1], [9, 0, 2]]);
    let first = BrickIndex::build(keys.iter().copied());
    for seed in 1..6 {
        let mut k = keys.clone();
        shuffle(&mut k, seed);
        k.push(k[0]); // a repeat changes nothing
        let other = BrickIndex::build(k);
        assert_eq!(other.keys, first.keys);
        assert_eq!(other.neighbours, first.neighbours);
        for key in &keys { assert_eq!(other.slot(*key), first.slot(*key)) }
    }
    // Keys in (z, y, x) order, each slot's table pointing at the brick that
    // step away (or nothing).
    assert!(first.keys.windows(2).all(|p| (p[0][2], p[0][1], p[0][0]) < (p[1][2], p[1][1], p[1][0])));
    for (s, k) in first.keys.iter().enumerate() {
        assert_eq!(first.slot(*k), Some(s));
        for (j, d) in NEIGHBOUR_STEPS.iter().enumerate() {
            let want = first.slot([k[0] + d[0], k[1] + d[1], k[2] + d[2]]).map_or(NO_SLOT, |v| v as u32);
            assert_eq!(first.neighbours[s][j], want);
        }
    }
    assert_eq!(first.slot([100, 0, 0]), None);
    assert_eq!(first.slot([0, 0, 0]), None, "(0, 0, 0) is one of the holes");
}

#[test]
fn a_dense_box_keeps_its_brick_order_and_table() {
    let w = World::new(40, 24, 16, 1, celsius(15));
    let (bx, by) = (w.bx, w.by);
    for b in w.brick_ids() {
        let k = w.index.keys[b];
        assert_eq!(b, (k[2] as usize * by + k[1] as usize) * bx + k[0] as usize, "slot is the box's brick index");
        assert_eq!(w.brick_origin(b), (k[0] as usize * B, k[1] as usize * B, k[2] as usize * B));
    }
    // Cell indices as before the pool: brick-major, then z, y, x in the brick.
    for (x, y, z) in [(0, 0, 0), (39, 23, 15), (17, 9, 12), (8, 8, 8)] {
        let b = ((z / B) * by + y / B) * bx + x / B;
        assert_eq!(w.idx(x, y, z), b * 512 + ((z % B) * B + y % B) * B + x % B);
    }
    // The table matches fv-gpu's step order (dz outermost, then dy, then dx).
    let mut steps = Vec::new();
    for dz in -1..=1 { for dy in -1..=1 { for dx in -1..=1 { if (dx, dy, dz) != (0, 0, 0) { steps.push([dx, dy, dz]) } } } }
    assert_eq!(steps, NEIGHBOUR_STEPS.to_vec());
    let faces = [[-1, 0, 0], [1, 0, 0], [0, -1, 0], [0, 1, 0], [0, 0, -1], [0, 0, 1]];
    for (k, f) in FACE_STEPS.iter().enumerate() { assert_eq!(NEIGHBOUR_STEPS[*f], faces[k]) }
    let mut w2 = w.clone();
    w2.rebuild_index();
    assert_eq!(w2.index, w.index);
}

/// A body's load (`World::body_loads`) on a cell of a sleeping brick wakes
/// it before the tick's first phase, while it lasts and on the tick it
/// ends; the world is the same as one stepping every brick throughout.
#[test]
fn a_body_load_wakes_a_sleeping_brick() {
    let mut on = deep_fire();
    let mut off = deep_fire();
    off.world.sleep.enabled = false;
    let b = brick_under_centre(&on.world);
    let mut asleep_before = Vec::new();
    for t in 1..=40u64 {
        let load = (20..25).contains(&t);
        for s in [&mut on, &mut off] { if load { s.world.body_loads.insert([25, 25, 4], 700_000_000); } }
        asleep_before.push(!on.world.sleep.awake[b]);
        on.step_before_diffuse();
        if t == 20 { assert!(asleep_before[19], "the brick under the fire sleeps by tick 20") }
        if (20..=25).contains(&t) { assert!(on.world.sleep.awake[b], "tick {t}: awake under a load, and as it ends") }
        fv_core::transport::diffuse(&mut on.world, &on.flow);
        on.step_after_diffuse();
        off.step();
        assert!(on.world.body_loads.is_empty(), "the step clears the loads");
        assert_eq!(on.hash(), off.hash(), "tick {t}");
        assert_eq!((on.energy_gap(), on.mass_gap(), on.first_impossible()), (0, 0, None), "tick {t}");
    }
    assert!(asleep_before[30..].iter().any(|&a| a), "it sleeps again once the load is gone");
}

/// A body's load wakes its brick but never reports it as edited on the CPU
/// (a resident GPU would otherwise re-upload, or refuse, a brick nobody
/// changed).
#[test]
fn a_body_load_does_not_mark_its_brick_edited() {
    let mut s = deep_fire();
    for _ in 0..5 { s.step() }
    let _ = s.world.sleep.take_edited();
    s.world.body_loads.insert([25, 25, 4], 700_000_000);
    let b = s.world.idx(25, 25, 4) / fv_core::world::BRICK_CELLS;
    s.step_before_diffuse();
    assert!(!s.world.sleep.take_edited().contains(&b), "a load edits no cell of its brick");
    fv_core::transport::diffuse(&mut s.world, &s.flow);
    s.step_after_diffuse();
}

//! A generated world on the sparse World and sparse levels (`levels`,
//! "Generated world"): bricks as generated are never stored, quiet air
//! isn't stepped, a fire keeps the books exact whatever the thread count
//! or brick order, and a save (seed, edits, coarse record and resident
//! state) carries on identically.

use fv_core::checkpoint;
use fv_core::gen::{Edits, GenBrick, Generator, Params as GenParams};
use fv_core::levels::{Order, Params, NF};
use fv_core::rad::Sky;
use fv_core::sim::{Command, Scheduled, Sim};
use fv_core::substance::GRASS;
use fv_core::units::*;
use fv_core::world::{kept_of, B};

fn gen() -> Generator { Generator::new(7, GenParams::default()) }

/// A grass cell beside the river (world cells).
fn grass(g: &Generator) -> [i64; 3] {
    for d in 0..400i64 {
        let (x, y) = (g.params.valley_x + 30 + d, 160);
        let z = g.height(x, y) + 1;
        let key = [x.div_euclid(8) as i32, y.div_euclid(8) as i32, z.div_euclid(8) as i32];
        let l = ((z.rem_euclid(8) * 8 + y.rem_euclid(8)) * 8 + x.rem_euclid(8)) as usize;
        if g.brick(key).cell(l).substance == GRASS { return [x, y, z] }
    }
    panic!("no grass")
}

/// A box `n` × `n` bricks round a grass fire's place, its full height
/// span; with `fire`, 4 × 4 grass cells heated for 60 ticks.
fn valley(n: i32, fire: bool, order: Order) -> Sim { valley_with(n, fire, Params { order, ..Params::default() }, |_, _| Edits::new()).0 }

/// [`valley`] with level parameters `p` and edits made before the levels
/// start (`edits(generator, the fire's place)`); also the fire's place in the box.
fn valley_with(n: i32, fire: bool, p: Params, edits: impl Fn(&Generator, [i64; 3]) -> Edits) -> (Sim, [usize; 3]) {
    let g = gen();
    let f = grass(&g);
    let (fx, fy) = ((f[0] / 8) as i32, (f[1] / 8) as i32);
    let (x0, y0) = (fx - n / 2, fy - n / 2);
    let (mut lo, mut hi) = (i32::MAX, i32::MIN);
    for by in y0..y0 + n { for bx in x0..x0 + n { let (a, b) = g.column_span(bx, by); lo = lo.min(a); hi = hi.max(b) } }
    let corner = [x0, y0, lo];
    let size = [n as usize, n as usize, (hi - lo + 3) as usize];
    let w = g.pool(edits(&g, f), corner, size, (g.params.floor_z / 8) as i32);
    let mut sim = Sim::new(w, Sky::afternoon());
    let lp = p;
    let p = [f[0] - corner[0] as i64 * 8, f[1] - corner[1] as i64 * 8, f[2] - corner[2] as i64 * 8].map(|v| v as usize);
    let mut fine = Vec::new();
    if fire {
        let mut seq = 0;
        for t in 0..60 { for dy in 0..4 { for dx in 0..4 {
            seq += 1;
            sim.schedule(Scheduled { tick: t, peer: 0, seq, command: Command::Heat { x: (p[0] + dx) as u16, y: (p[1] + dy) as u16, z: p[2] as u16, energy: joules(400) } });
        }}}
        for dy in 0..4 { for dx in 0..4 { let k = [((p[0] + dx) / B) as i32, ((p[1] + dy) / B) as i32, (p[2] / B) as i32]; if !fine.contains(&k) { fine.push(k) } } }
    }
    sim.enable_levels_gen(lp, &fine);
    (sim, p)
}

fn check(sim: &Sim, t: u64) {
    assert_eq!((sim.energy_gap(), sim.mass_gap()), (0, 0), "books at tick {t}");
    assert!(sim.world.first_impossible().is_none(), "impossible at tick {t}");
    assert!(sim.levels.as_ref().unwrap().first_impossible().is_none(), "coarse impossible at tick {t}");
}

/// A generated brick's air, worked out again from its kept solids by the
/// background climate, is the generated air: so a brick as generated
/// needs nothing stored, and the books count it as nothing.
#[test]
fn a_generated_brick_s_air_is_the_background_for_its_matter() {
    let g = gen();
    let f = grass(&g);
    let k0 = [(f[0] / 8) as i32, (f[1] / 8) as i32, (f[2] / 8) as i32];
    let mut mixed = 0;
    for dz in -3..=3 { for dy in -2..=2 { for dx in -2..=2 {
        let k = [k0[0] + dx * 7, k0[1] + dy * 5, k0[2] + dz];
        let b = g.brick(k);
        if let GenBrick::Cells(_) = b { mixed += 1 }
        for l in 0..512 {
            let c = b.cell(l);
            let z = k[2] as i64 * 8 + (l / 64) as i64;
            let q = g.quiet(&kept_of(c), z);
            assert_eq!((q.gas, q.energy, q.solid_energy, q.skin), (c.gas, c.energy, c.solid_energy, c.skin), "brick {k:?} cell {l}");
        }
    }}}
    assert!(mixed > 10, "the sample holds mixed bricks ({mixed})");
}

/// A quiet generated valley 256 m square stores nothing and steps
/// nothing: no brick resident, none covered by the levels, books exact.
#[test]
fn a_quiet_generated_valley_holds_and_steps_nothing() {
    let mut sim = valley(320, false, Order::Canonical);
    for t in 0..12 {
        sim.step();
        check(&sim, t);
    }
    let l = sim.levels.as_ref().unwrap();
    assert_eq!((sim.world.bricks(), l.slots.len()), (0, 0));
    assert!(sim.world.gen.as_ref().unwrap().edits.is_empty());
}

/// A grass fire in a generated valley: books exact every tick, nothing
/// negative; the same bits single-threaded and with the bricks visited in
/// reverse or shuffled order; only bricks near the fire resident; and the
/// levels let go of level bricks whose air is back within the tolerance.
#[test]
fn a_grass_fire_in_a_generated_valley_is_exact_and_deterministic() {
    let ticks = 48;
    let run = |order: Order, threads: usize| {
        fv_core::world::THREADS.store(threads, core::sync::atomic::Ordering::Relaxed);
        let mut sim = valley(40, true, order);
        let mut hashes = Vec::new();
        for t in 0..ticks {
            sim.step();
            check(&sim, t);
            hashes.push(sim.hash());
        }
        fv_core::world::THREADS.store(0, core::sync::atomic::Ordering::Relaxed);
        (sim, hashes)
    };
    let (sim, a) = run(Order::Canonical, 0);
    let l = sim.levels.as_ref().unwrap();
    let box_bricks = sim.world.bx * sim.world.by * sim.world.bz;
    eprintln!("fire: {} resident, {} level bricks of {box_bricks}; let go {}", sim.world.bricks(), l.slots.len(), l.gen.as_ref().unwrap().released);
    assert!(sim.world.bricks() > 0 && sim.world.bricks() * 4 < box_bricks, "only the fire's surroundings are resident");
    assert!(l.slots.len() < box_bricks, "only some bricks are covered by the levels");
    assert_eq!(run(Order::Canonical, 1).1, a, "single-threaded");
    assert_eq!(run(Order::Reverse, 0).1, a, "reverse brick order");
    assert_eq!(run(Order::Shuffled(9), 0).1, a, "shuffled brick order");
}

/// A save of a generated world (seed and parameters, edit log, coarse
/// record, resident state), between coarse steps and in the middle of
/// one: imported, it carries on with the same hash every tick.
#[test]
fn a_generated_world_s_save_carries_on_identically() {
    let mut a = valley(40, true, Order::Canonical);
    for t in 0..30 {
        a.step();
        if t == 17 || t == 26 {
            let bytes = checkpoint::export(&a);
            let mut b = checkpoint::import(&bytes);
            assert_eq!(b.hash(), a.hash(), "tick {t}: imported");
            assert_eq!(checkpoint::export(&b), bytes, "tick {t}: the same bytes again");
            let mut a2 = checkpoint::import(&bytes);
            for u in 0..10 {
                a2.step();
                b.step();
                assert_eq!(b.hash(), a2.hash(), "tick {t} + {u}");
                check(&b, u);
            }
        }
    }
}

/// Air off the background: a level brick within the tolerance is let go
/// (what it held booked to the climate store, exactly; with no tolerance
/// it stays), one beyond it stays and the levels cover its neighbours.
#[test]
fn the_tolerance_lets_quiet_air_go_to_the_climate_store() {
    let run = |tol: bool| {
        let g = gen();
        let f = grass(&g);
        let (fx, fy) = ((f[0] / 8) as i32, (f[1] / 8) as i32);
        let corner = [fx - 20, fy - 20, (f[2] / 8) as i32];
        let w = g.pool(Edits::new(), corner, [40, 40, 14], (g.params.floor_z / 8) as i32);
        let mut sim = Sim::new(w, Sky::afternoon());
        let mut p = Params::default();
        if !tol { p.tol = [0; NF] }
        sim.enable_levels_gen(p, &[]);
        // Two bricks of air high up: one a little warm (half the
        // tolerance), one 2 K warm.
        let (quiet, warm) = ([10, 10, 10], [30, 30, 10]);
        let l = sim.levels.as_mut().unwrap();
        let a = l.track(&sim.world, quiet);
        let b = l.track(&sim.world, warm);
        // More of the same air (same temperature): 0.001 % in one (each gas
        // well within the tolerance's density), 5 % in the other.
        let mut added = 0i64;
        for c in a * 8..a * 8 + 8 { for f in 0..NF { let d = l.coarse[c][f] / 100_000; if f == 0 { added += d } l.coarse[c][f] += d } }
        for c in b * 8..b * 8 + 8 { for f in 0..NF { l.coarse[c][f] += l.coarse[c][f] / 20 } }
        sim.books = fv_core::ledger::Books { start: sim.totals(), ..Default::default() };
        for t in 0..8 {
            sim.step();
            check(&sim, t);
        }
        let l = sim.levels.as_ref().unwrap();
        (l.slot_of(quiet).is_some(), l.slot_of(warm).is_some(), l.slots.len(), sim.books.climate_gas[0], added)
    };
    let (q0, w0, n0, c0, _) = run(false);
    let (q1, w1, n1, c1, half) = run(true);
    eprintln!("no tolerance: {n0} level bricks, climate {c0}; default: {n1}, climate {c1}");
    assert!(q0 && w0 && c0 == 0, "with no tolerance nothing off the background is let go");
    assert!(!q1 && w1, "the quiet brick is let go, the warm one kept");
    assert_eq!(c1, half as i128, "what the quiet brick held is in the climate store");
    assert!(n1 > 26, "the warm brick's neighbours are covered ({n1})");
}

/// Edits made before the levels start are counted the same way by a run
/// and by its imported save (review finding 1).
#[test]
fn edits_from_before_the_levels_start_keep_an_imported_save_s_books() {
    let (mut a, _) = valley_with(24, false, Params::default(), |g, f| {
        // The grass at the fire's place and beside it, dried out.
        let mut e = Edits::new();
        for d in 0..6 {
            let (x, y, z) = (f[0] + d * 9, f[1], f[2]);
            let key = [x.div_euclid(8) as i32, y.div_euclid(8) as i32, z.div_euclid(8) as i32];
            let l = ((z.rem_euclid(8) * 8 + y.rem_euclid(8)) * 8 + x.rem_euclid(8)) as usize;
            let mut c = *g.brick(key).cell(l);
            c.water = Mass(c.water.0 / 2);
            e.set(g, x, y, z, c);
        }
        assert!(!e.is_empty());
        e
    });
    for t in 0..4 { a.step(); check(&a, t) }
    let mut b = checkpoint::import(&checkpoint::export(&a));
    check(&b, 100);
    for t in 0..8 { a.step(); b.step(); check(&b, t); assert_eq!(a.hash(), b.hash()) }
}

/// A refined brick whose solids change (soil dug out to air) keeps the
/// same bits after a save (its background and kept-solid figures follow
/// its cells, review finding 2).
#[test]
fn a_refined_brick_s_changed_solids_carry_through_a_save() {
    let (mut a, p) = valley_with(24, true, Params::default(), |_, _| Edits::new());
    for t in 0..8 { a.step(); check(&a, t) }
    // Dig: the soil under the fire's grass, down 4 cells, becomes air.
    let subs = a.world.subs.clone();
    for dz in 1..5 { for dy in 0..4 { for dx in 0..4 {
        let (x, y, z) = (p[0] + dx, p[1] + dy, p[2] - dz);
        if a.world.try_idx(x, y, z).is_some() && a.world.get(x, y, z).substance != 0 {
            let t = a.world.get(x, y, z).gas_temperature();
            a.world.set(x, y, z, fv_core::cell::Cell::air(t, &subs));
        }
    }}}
    a.books = fv_core::ledger::Books { start: a.totals(), ..Default::default() };
    assert_eq!(a.levels.as_ref().unwrap().sub, 0);
    let bytes = checkpoint::export(&a);
    let mut b = checkpoint::import(&bytes);
    for t in 0..40 {
        a.step();
        b.step();
        check(&a, t);
        assert_eq!(a.hash(), b.hash(), "tick {t} after the save");
    }
}

/// A sparse checkpoint from before generated worlds is refused clearly.
#[test]
#[should_panic(expected = "FVS1")]
fn an_fvs1_checkpoint_is_refused() {
    let mut bytes = b"FVS1".to_vec();
    bytes.extend_from_slice(&[0; 64]);
    let _ = checkpoint::import(&bytes);
}

/// A box over 65 536 cells along an axis is refused (u16 coordinates).
#[test]
#[should_panic(expected = "65 536")]
fn a_box_too_big_for_u16_coordinates_is_refused() {
    let g = gen();
    let w = g.pool(Edits::new(), [0, 0, 0], [8_200, 8, 8], 15);
    let _ = fv_core::levels::Levels::new_gen(&w, Params::default());
}

/// Whether a level brick was touched (which decides whether it may be let
/// go) is in the hash (review finding 7).
#[test]
fn touched_is_in_the_hash() {
    let mut a = valley(24, true, Order::Canonical);
    for _ in 0..4 { a.step() }
    let mut b = checkpoint::import(&checkpoint::export(&a));
    assert_eq!(a.hash(), b.hash());
    let l = b.levels.as_mut().unwrap();
    let s = (0..l.slots.len()).find(|&s| !l.touched[s]).unwrap();
    l.touched[s] = true;
    assert_ne!(a.hash(), b.hash());
}

/// With a ring of 2, every refined brick's ring is resident: the levels
/// cover it before the pool is built (review suspicion).
#[test]
fn a_wider_ring_is_always_resident() {
    let (mut sim, _) = valley_with(32, true, Params { ring: 2, ..Params::default() }, |_, _| Edits::new());
    for t in 0..24 {
        sim.step();
        check(&sim, t);
        let l = sim.levels.as_ref().unwrap();
        for s in 0..l.slots.len() {
            if l.is_coarse[s] { continue }
            let k = l.slots.keys[s];
            for dz in -2..=2 { for dy in -2..=2 { for dx in -2..=2 {
                let q = [k[0] + dx, k[1] + dy, k[2] + dz];
                let inside = (0..3).all(|a| q[a] >= 0) && (q[0] as usize) < sim.world.bx && (q[1] as usize) < sim.world.by && (q[2] as usize) < sim.world.bz;
                if inside { assert!(sim.world.index.slot(q).is_some(), "tick {t}: ring brick {q:?} of {k:?} not resident") }
            }}}
        }
    }
}

/// Seed 11 (review): a refined patch of quiet ground beside the river,
/// left alone. The coarse air round it must settle, not ring: before the
/// fix, each coarse cell's overpressure was pushed out whole through each
/// of its open faces (up to 2.5× it a coarse step), and the air rang by
/// ±40 % of its mass every coarse step (95 % here). Every uncovered coarse
/// cell of open air must stay within 25 % of its background mass (it
/// reaches 16.5 % in the ring: the 10 cm air, at one ambient, isn't at the
/// lapse-rate background, and pushes into it).
#[test]
fn quiet_ground_s_coarse_air_settles_on_seed_11() {
    let g = Generator::new(11, GenParams::default());
    let n = 80i32;
    let x0 = (g.params.valley_x as i32) / 8 - n / 2;
    let (mut lo, mut hi) = (i32::MAX, i32::MIN);
    for by in 0..n { for bx in x0..x0 + n { let (a, b) = g.column_span(bx, by); lo = lo.min(a); hi = hi.max(b) } }
    let corner = [x0, 0, lo];
    // The grass nearest the example's place (30 cells beside the valley's course, 32 m along it).
    let mut f = None;
    'find: for r in 0..400i64 { for dx in -r..=r { for dy in [-r, r] {
        let (x, y) = (g.params.valley_x + 30 + dx, 320 + dy);
        let z = g.height(x, y) + 1;
        let key = [x.div_euclid(8) as i32, y.div_euclid(8) as i32, z.div_euclid(8) as i32];
        let l = ((z.rem_euclid(8) * 8 + y.rem_euclid(8)) * 8 + x.rem_euclid(8)) as usize;
        if g.brick(key).cell(l).substance == GRASS { f = Some([x, y, z]); break 'find }
    }}}
    let f = f.unwrap();
    let w = g.pool(Edits::new(), corner, [n as usize, n as usize, (hi - lo + 3) as usize], (g.params.floor_z / 8) as i32);
    let mut sim = Sim::new(w, Sky::afternoon());
    let k = [(f[0] / 8) as i32 - corner[0], (f[1] / 8) as i32 - corner[1], (f[2] / 8) as i32 - corner[2]];
    let fine: Vec<[i32; 3]> = (0..2).flat_map(|dy| (0..2).map(move |dx| [k[0] + dx, k[1] + dy, k[2]])).collect();
    // A little heat on 4 × 4 grass cells for 100 ticks: the patch refines
    // when touched and goes coarse again between touches.
    let p = [f[0] - corner[0] as i64 * 8, f[1] - corner[1] as i64 * 8, f[2] - corner[2] as i64 * 8].map(|v| v as usize);
    let mut seq = 0;
    for t in 0..100 { for dy in 0..4 { for dx in 0..4 {
        seq += 1;
        sim.schedule(Scheduled { tick: t, peer: 0, seq, command: Command::Heat { x: (p[0] + dx) as u16, y: (p[1] + dy) as u16, z: p[2] as u16, energy: joules(1) } });
    }}}
    sim.enable_levels_gen(Params { tol: [0; NF], ..Params::default() }, &fine);
    let mut worst = 0f64;
    for t in 0..120 {
        sim.step();
        check(&sim, t);
        let l = sim.levels.as_ref().unwrap();
        let bg = &l.gen.as_ref().unwrap().bg;
        for c in 0..l.coarse.len() {
            if l.covered(c) || bg[c][1] < 50_000_000 { continue } // open air only
            let d = (l.coarse[c][1] - bg[c][1]).abs() as f64 / bg[c][1] as f64;
            worst = worst.max(d);
        }
    }
    eprintln!("seed 11: worst N₂ off the background {:.1} %", worst * 100.0);
    assert!(worst < 0.25, "the coarse air rings: {:.1} % off", worst * 100.0);
}

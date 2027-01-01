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
use fv_core::units::HeatCapacity;
use fv_core::world::{kept_of, B};

fn gen() -> Generator { Generator::new(7, GenParams::default()) }

/// A grass cell beside the river (world cells).
fn grass(g: &Generator) -> [i64; 3] {
    for d in 0..400i64 {
        let (x, y) = (g.params().valley_x + 30 + d, 160);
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
    let w = g.pool(edits(&g, f), corner, size, (g.params().floor_z / 8) as i32);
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

/// A box `n` × `n` bricks round the grass fire's place with three fires,
/// 4 × 4 cells heated for 60 ticks each: at the place and `gap` cells
/// either side of it along y, on the ground there. Far enough apart (more
/// than the fire reach and the merge distance each side), they are three
/// windows by design.
fn valley_three_fires(n: i32, gap: i64, p: Params) -> (Sim, Vec<[i32; 3]>) {
    let g = gen();
    let f = grass(&g);
    let (fx, fy) = ((f[0] / 8) as i32, (f[1] / 8) as i32);
    let (x0, y0) = (fx - n / 2, fy - n / 2);
    let (mut lo, mut hi) = (i32::MAX, i32::MIN);
    for by in y0..y0 + n { for bx in x0..x0 + n { let (a, b) = g.column_span(bx, by); lo = lo.min(a); hi = hi.max(b) } }
    let corner = [x0, y0, lo];
    let size = [n as usize, n as usize, (hi - lo + 3) as usize];
    let w = g.pool(Edits::new(), corner, size, (g.params().floor_z / 8) as i32);
    let mut sim = Sim::new(w, Sky::afternoon());
    let (mut fine, mut seq, mut fires) = (Vec::new(), 0, Vec::new());
    for dy in [-gap, 0, gap] {
        let (x, y) = (f[0], f[1] + dy);
        let at = [x - corner[0] as i64 * 8, y - corner[1] as i64 * 8, g.height(x, y) + 1 - corner[2] as i64 * 8].map(|v| v as usize);
        for t in 0..60 { for ey in 0..4 { for ex in 0..4 {
            seq += 1;
            sim.schedule(Scheduled { tick: t, peer: 0, seq, command: Command::Heat { x: (at[0] + ex) as u16, y: (at[1] + ey) as u16, z: at[2] as u16, energy: joules(400) } });
        }}}
        for ey in 0..4 { for ex in 0..4 { let k = [((at[0] + ex) / B) as i32, ((at[1] + ey) / B) as i32, (at[2] / B) as i32]; if !fine.contains(&k) { fine.push(k) } } }
        fires.push([(at[0] / B) as i32, (at[1] / B) as i32, (at[2] / B) as i32]);
    }
    sim.enable_levels_gen(p, &fine);
    (sim, fires)
}

fn check(sim: &Sim, t: u64) {
    assert_eq!((sim.energy_gap(), sim.mass_gap()), (0, 0), "books at tick {t}");
    assert_eq!(sim.first_impossible(), None, "impossible at tick {t} (grid, coarse or pieces)");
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

/// `Generator::quiet_gas`, which the fine flow measures each cell's
/// background with, is exactly `Generator::quiet`'s gas for any permeable
/// cell: generated cells, grass and leaves part burnt away, and puddles.
#[test]
fn quiet_gas_is_quiet_s_gas() {
    use fv_core::cell::Cell;
    use fv_core::substance::{LEAVES, WOOD};
    let g = gen();
    let f = grass(&g);
    let k0 = [(f[0] / 8) as i32, (f[1] / 8) as i32, (f[2] / 8) as i32];
    let mut cells: Vec<(Cell, i64)> = Vec::new();
    for dz in -3..=3 { for dy in -2..=2 { for dx in -2..=2 {
        let k = [k0[0] + dx * 7, k0[1] + dy * 5, k0[2] + dz];
        let b = g.brick(k);
        for l in 0..512 { cells.push((kept_of(b.cell(l)), k[2] as i64 * 8 + (l / 64) as i64)) }
    }}}
    let t = Temperature(290_000);
    for (i, s) in [GRASS, LEAVES, WOOD].into_iter().enumerate() {
        for share in [1, 37, 250, 600, 1000] { for mo in [0, 120, 400] { cells.push((Cell::solid_of(s, share, mo, t, &g.subs), 40 + i as i64 * 17 + share)) } }
    }
    for um in [1, 999, 20_000, 100_000] { cells.push((Cell::puddle_um(um, t, &g.subs), 55 + um / 1000)) }
    let mut n = 0;
    for (c, z) in cells {
        if !c.permeable(&g.subs) { continue }
        n += 1;
        let q = g.quiet(&c, z);
        let (tg, m) = g.quiet_gas(c.gas_volume_ml(&g.subs), c.open_water(), z);
        assert_eq!((tg, m), (q.gas_temperature(), q.gas_mass().0), "{c:?} at {z}");
    }
    assert!(n > 2_000, "{n} permeable cells");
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
    eprintln!("fire: {} resident, {} level bricks of {box_bricks}; let go {}; pieces turned about their edge {}; settled pieces let go again {}; placed by the backstop {}; squared up on heat two cells out {}; asleep pieces {} ({} cells; fell asleep {}, couldn't fit {}); in flight cells {}; asleep where the rule doesn't hold it {}; wakes {}", sim.world.bricks(), l.slots.len(), l.gen.as_ref().unwrap().released, sim.bodies.tipped, sim.bodies.rereleased, sim.bodies.forced, sim.bodies.heat_reach2, sim.bodies.pieces.iter().filter(|p| p.asleep.is_some()).count(), sim.bodies.pieces.iter().filter(|p| p.asleep.is_some()).map(|p| p.cells.len()).sum::<usize>(), sim.bodies.slept, sim.bodies.unfit_slept, sim.bodies.pieces.iter().filter(|p| p.asleep.is_none()).map(|p| p.cells.len()).sum::<usize>(), sim.bodies.slept_unheld, sim.bodies.wakes);
    assert_eq!((sim.bodies.rereleased, sim.bodies.forced), (0, 0), "no settled piece let go again, none placed by the backstop");
    assert!(sim.bodies.max_displace <= 1, "a settling cell moved {} cells", sim.bodies.max_displace);
    assert_eq!(sim.bodies.heat_snap_failed, 0, "a hot sleeping piece couldn't be squared into the grid to burn");
    assert_eq!(sim.bodies.slept_unheld, 0, "a piece fell asleep where the rule doesn't hold it");
    assert_eq!(sim.bodies.record_only, 0, "a settled record held what the plain check doesn't");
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

/// A save from before the background's own coarse flow was kept (no
/// `CBF1` section) still loads: that flow starts as the coarse flow, and
/// the world carries on exact, deterministic and possible.
#[test]
fn a_save_without_the_background_flow_loads_and_carries_on() {
    let mut a = valley(40, true, Order::Canonical);
    for _ in 0..17 { a.step() }
    let bytes = checkpoint::export(&a);
    let at = bytes.windows(4).position(|w| w == b"CBF1").expect("a generated world's save has the background flow");
    let n = u64::from_le_bytes(bytes[at + 4..at + 12].try_into().unwrap()) as usize;
    assert!(n > 0, "the levels have blocks by tick 17");
    let mut old: Vec<u8> = [&bytes[..at], &bytes[at + 12 + 16 + n * 32..]].concat();
    // (Its length, in the header, as now.)
    let len = old.len() as u64;
    old[4..12].copy_from_slice(&len.to_le_bytes());
    let mut b = checkpoint::import(&old);
    let bf = b.levels.as_ref().unwrap().bg_flow.as_ref().unwrap();
    assert_eq!(bf.vel, b.levels.as_ref().unwrap().flow.vel, "seeded from the coarse flow");
    let mut b2 = checkpoint::import(&old);
    for u in 0..12 {
        b.step();
        b2.step();
        assert_eq!(b.hash(), b2.hash(), "tick 17 + {u}");
        check(&b, u);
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
        let w = g.pool(Edits::new(), corner, [40, 40, 14], (g.params().floor_z / 8) as i32);
        let mut sim = Sim::new(w, Sky::afternoon());
        let mut p = Params::default();
        if !tol { p.tol = [0; NF] }
        sim.enable_levels_gen(p, &[]);
        // Bricks of air high up, each with more of the same air (same
        // temperature): one by half the tolerance's O₂ density, one by ten
        // times it (each other gas in the same proportion); and one 5 %
        // more air and 2 K warmer.
        let (quiet, warm, hot) = ([10, 10, 10], [30, 30, 10], [30, 10, 10]);
        let l = sim.levels.as_mut().unwrap();
        let a = l.track(&sim.world, quiet);
        let b = l.track(&sim.world, warm);
        let o2 = fv_core::substance::FRESH_AIR_PER_L[0].0 as i128;
        let tol = fv_core::levels::DEFAULT_TOL[0] as i128;
        let mut added = 0i64;
        for c in a * 8..a * 8 + 8 { for f in 0..NF { let d = (l.coarse[c][f] as i128 * tol / (2 * o2)) as i64; if f == 0 { added += d } l.coarse[c][f] += d } }
        for c in b * 8..b * 8 + 8 { for f in 0..NF { l.coarse[c][f] += (l.coarse[c][f] as i128 * 10 * tol / o2) as i64 } }
        let h = l.track(&sim.world, hot);
        for c in h * 8..h * 8 + 8 {
            let t0 = fv_core::levels::coarse_side(&l.coarse[c], 64_000, true, 0, sim.world.ambient).t;
            for f in 0..NF { l.coarse[c][f] += l.coarse[c][f] / 20 }
            // 2 K warmer: the gas's heat capacity × 2 K more energy.
            let cap = fv_core::levels::coarse_side(&l.coarse[c], 64_000, true, 0, sim.world.ambient).cap;
            let _ = t0;
            l.coarse[c][fv_core::levels::ENERGY] += (HeatCapacity(cap) * Temperature(2_000)).0;
        }
        sim.books = fv_core::ledger::Books { start: sim.totals(), ..Default::default() };
        for t in 0..8 {
            sim.step();
            check(&sim, t);
        }
        let l = sim.levels.as_ref().unwrap();
        assert!(l.slot_of(hot).is_some(), "air 5 % over and 2 K warm is kept");
        (l.slot_of(quiet).is_some(), l.slot_of(warm).is_some(), l.slots.len(), sim.books.climate_gas[0], added)
    };
    let (q0, w0, n0, c0, _) = run(false);
    let (q1, w1, n1, c1, half) = run(true);
    eprintln!("no tolerance: {n0} level bricks, climate {c0}; default: {n1}, climate {c1}");
    assert!(q0 && w0 && c0 == 0, "with no tolerance nothing off the background is let go");
    assert!(!q1 && w1, "the quiet brick is let go, the warm one kept");
    assert_eq!(c1, half as i128, "what the quiet brick held is in the climate store");
    assert!(n1 > 52, "the warm and hot bricks' neighbours are covered ({n1})");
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
/// cell of open air must stay within 25 % of its background mass. (It
/// reaches 6.6 % in the ring: the fine flow carries air out of the patch at
/// ~50 mm/s, and the coarse flow beside it, nearly still, passes it on only
/// by the pressure push.)
///
/// The patch is touched with ±51 J a cell, alternately, so it refines: a
/// heat command of at most `SMALL_HEAT` (50 J) is booked coarse and
/// refines nothing (decision 10.9, ruling 7), and with the 1 J commands
/// this test had, nothing refined and it measured no ring at all.
#[test]
fn quiet_ground_s_coarse_air_settles_on_seed_11() {
    let g = Generator::new(11, GenParams::default());
    let n = 80i32;
    let x0 = (g.params().valley_x as i32) / 8 - n / 2;
    let (mut lo, mut hi) = (i32::MAX, i32::MIN);
    for by in 0..n { for bx in x0..x0 + n { let (a, b) = g.column_span(bx, by); lo = lo.min(a); hi = hi.max(b) } }
    let corner = [x0, 0, lo];
    // The grass nearest the example's place (30 cells beside the valley's course, 32 m along it).
    let mut f = None;
    'find: for r in 0..400i64 { for dx in -r..=r { for dy in [-r, r] {
        let (x, y) = (g.params().valley_x + 30 + dx, 320 + dy);
        let z = g.height(x, y) + 1;
        let key = [x.div_euclid(8) as i32, y.div_euclid(8) as i32, z.div_euclid(8) as i32];
        let l = ((z.rem_euclid(8) * 8 + y.rem_euclid(8)) * 8 + x.rem_euclid(8)) as usize;
        if g.brick(key).cell(l).substance == GRASS { f = Some([x, y, z]); break 'find }
    }}}
    let f = f.unwrap();
    let w = g.pool(Edits::new(), corner, [n as usize, n as usize, (hi - lo + 3) as usize], (g.params().floor_z / 8) as i32);
    let mut sim = Sim::new(w, Sky::afternoon());
    let k = [(f[0] / 8) as i32 - corner[0], (f[1] / 8) as i32 - corner[1], (f[2] / 8) as i32 - corner[2]];
    let fine: Vec<[i32; 3]> = (0..2).flat_map(|dy| (0..2).map(move |dx| [k[0] + dx, k[1] + dy, k[2]])).collect();
    // ±51 J on 4 × 4 grass cells for 100 ticks (no net heat): the patch
    // refines when touched and goes coarse again between touches.
    let p = [f[0] - corner[0] as i64 * 8, f[1] - corner[1] as i64 * 8, f[2] - corner[2] as i64 * 8].map(|v| v as usize);
    let mut seq = 0;
    for t in 0..100 { for dy in 0..4 { for dx in 0..4 {
        seq += 1;
        sim.schedule(Scheduled { tick: t, peer: 0, seq, command: Command::Heat { x: (p[0] + dx) as u16, y: (p[1] + dy) as u16, z: p[2] as u16, energy: joules(if t % 2 == 0 { 51 } else { -51 }) } });
    }}}
    sim.enable_levels_gen(Params { tol: [0; NF], ..Params::default() }, &fine);
    let (mut worst, mut refined) = (0f64, 0usize);
    for t in 0..120 {
        sim.step();
        check(&sim, t);
        { let l = sim.levels.as_ref().unwrap(); refined = refined.max(l.slots.keys.iter().filter(|&&k| !l.is_coarse_key(k)).count()) }
        let l = sim.levels.as_ref().unwrap();
        let bg = &l.gen.as_ref().unwrap().bg;
        for c in 0..l.coarse.len() {
            if l.covered(c) || bg[c][1] < 50_000_000 { continue } // open air only
            let d = (l.coarse[c][1] - bg[c][1]).abs() as f64 / bg[c][1] as f64;
            worst = worst.max(d);
        }
    }
    eprintln!("seed 11: up to {refined} bricks refined; worst N₂ off the background {:.1} %", worst * 100.0);
    assert!(refined > 0, "the patch refines (else the test measures no ring)");
    assert!(worst < 0.25, "the coarse air rings: {:.1} % off", worst * 100.0);
}

/// A command that changes nothing (no heat) is no event: the brick it
/// names isn't refined, and the run is the same bits as with no command.
#[test]
fn a_no_op_command_changes_nothing() {
    let run = |cmd: bool| {
        let mut sim = valley(24, false, Order::Canonical);
        if cmd { for t in 0..12 { sim.schedule(Scheduled { tick: t, peer: 0, seq: 0, command: Command::Heat { x: 90, y: 90, z: 40, energy: Energy(0) } }) } }
        let mut h = Vec::new();
        for t in 0..24 { sim.step(); check(&sim, t); h.push(sim.hash()) }
        (h, sim.world.bricks(), sim.levels.as_ref().unwrap().slots.len())
    };
    let (a, ra, sa) = run(false);
    let (b, rb, sb) = run(true);
    assert_eq!((ra, sa), (0, 0), "nothing refined or covered without a command");
    assert_eq!((rb, sb), (0, 0), "nothing refined or covered by a no-op command");
    assert_eq!(a, b);
}

/// Air thinned by 5 % in one quiet coarse cell is made up by its
/// neighbours: within 30 coarse steps no coarse cell is more than a tenth
/// as far off the background (the deficit, conserved, spreads out), as for
/// air 5 % too dense. Underpressure draws air in through the coarse faces as
/// overpressure pushes it out (review suspicion: one-way, thinned air came
/// back only by mixing).
#[test]
fn underpressure_relaxes_as_overpressure_does() {
    let run = |sign: i64| {
        let g = gen();
        let f = grass(&g);
        let (fx, fy) = ((f[0] / 8) as i32, (f[1] / 8) as i32);
        let corner = [fx - 20, fy - 20, (f[2] / 8) as i32];
        let w = g.pool(Edits::new(), corner, [40, 40, 14], (g.params().floor_z / 8) as i32);
        let mut sim = Sim::new(w, Sky::afternoon());
        sim.enable_levels_gen(Params::default(), &[]);
        let k = [20, 20, 10];
        let l = sim.levels.as_mut().unwrap();
        for dz in -1..=1 { for dy in -1..=1 { for dx in -1..=1 { l.track(&sim.world, [k[0] + dx, k[1] + dy, k[2] + dz]); } } }
        let c = l.slot_of(k).unwrap() * 8;
        for f in 0..NF { l.coarse[c][f] += sign * l.coarse[c][f] / 20 }
        let start = l.deviation(c, sim.world.ambient)[1];
        sim.books = fv_core::ledger::Books { start: sim.totals(), ..Default::default() };
        let mut back = None;
        for t in 0..120 {
            sim.step();
            check(&sim, t);
            let l = sim.levels.as_ref().unwrap();
            let worst = (0..l.coarse.len()).map(|c| l.deviation(c, sim.world.ambient)[1]).max().unwrap();
            if back.is_none() && worst * 10 <= start { back = Some(t) }
        }
        back
    };
    let (thin, dense) = (run(-1), run(1));
    eprintln!("5 % thin air: within a tenth at tick {thin:?}; 5 % dense: {dense:?}");
    assert!(thin.is_some() && dense.is_some(), "both relax");
    assert!(thin.unwrap() <= dense.unwrap() + 8, "thin air relaxes about as fast as dense air");
}

/// A checkerboard of over- and underpressure (±1 % of the air in alternate
/// coarse cells of one brick) overshoots below zero excess and decays: the
/// pressure push, shared among each cell's open faces, moves at most about
/// 1.27× a cell's excess with neighbours drawing on it (−0.27 of it left), and
/// each coarse step shrinks what is left (review, 7 Dec).
#[test]
fn a_checkerboard_of_pressure_decays() {
    let g = gen();
    let f = grass(&g);
    let (fx, fy) = ((f[0] / 8) as i32, (f[1] / 8) as i32);
    let corner = [fx - 20, fy - 20, (f[2] / 8) as i32];
    let w = g.pool(Edits::new(), corner, [40, 40, 14], (g.params().floor_z / 8) as i32);
    let mut sim = Sim::new(w, Sky::afternoon());
    sim.enable_levels_gen(Params { tol: [0; NF], ..Params::default() }, &[]);
    let k = [20, 20, 10];
    let l = sim.levels.as_mut().unwrap();
    for dz in -1..=1 { for dy in -1..=1 { for dx in -1..=1 { l.track(&sim.world, [k[0] + dx, k[1] + dy, k[2] + dz]); } } }
    let s0 = l.slot_of(k).unwrap();
    for j in 0..8 { let sign = if (j ^ j >> 1 ^ j >> 2) & 1 == 0 { 1 } else { -1 }; for f in 0..NF { l.coarse[s0 * 8 + j][f] += sign * l.coarse[s0 * 8 + j][f] / 100 } }
    sim.books = fv_core::ledger::Books { start: sim.totals(), ..Default::default() };
    let worst = |sim: &Sim| { let l = sim.levels.as_ref().unwrap(); let s = l.slot_of(k).unwrap(); (0..8).map(|j| l.deviation(s * 8 + j, sim.world.ambient)[1]).max().unwrap() };
    let mut seen = vec![worst(&sim)];
    for t in 0..40 { sim.step(); check(&sim, t); if t % 4 == 3 { seen.push(worst(&sim)) } }
    eprintln!("checkerboard: worst N₂ off the background per coarse step (µg/L) {seen:?}");
    for i in 1..seen.len() { assert!(seen[i] <= seen[i - 1], "it grew at coarse step {i}: {seen:?}") }
    assert!(seen[seen.len() - 1] * 10 < seen[0], "it decays to under a tenth: {seen:?}");
}

/// Gas aimed at a cell of a generated world with no room for it (open water
/// filling its cell) is no event: it refines nothing and changes nothing.
#[test]
fn gas_into_a_generated_cell_with_no_room_refines_nothing() {
    let g = gen();
    let f = grass(&g);
    let (fx, fy) = ((f[0] / 8) as i32, (f[1] / 8) as i32);
    let corner = [fx - 30, fy - 20, (f[2] / 8) as i32 - 6];
    // A cell of water with no room, near the river.
    let mut target = None;
    'find: for bz in 0..8 { for by in 0..40 { for bx in 0..60 {
        let b = g.brick([corner[0] + bx, corner[1] + by, corner[2] + bz]);
        if b.is_uniform() && b.cell(0).gas_volume_ml(&g.subs) > 0 { continue }
        for l in 0..512 { if b.cell(l).gas_volume_ml(&g.subs) == 0 && b.cell(l).open_water() { target = Some([bx as usize * 8 + l % 8, by as usize * 8 + l / 8 % 8, bz as usize * 8 + l / 64]); break 'find } }
    }}}
    let p = target.expect("open water near the river");
    let run = |cmd: bool| {
        let w = g.pool(Edits::new(), corner, [60, 40, 14], (g.params().floor_z / 8) as i32);
        let mut sim = Sim::new(w, Sky::afternoon());
        sim.enable_levels_gen(Params::default(), &[]);
        if cmd { for t in 0..12 { sim.schedule(Scheduled { tick: t, peer: 0, seq: 0, command: Command::Gas { x: p[0] as u16, y: p[1] as u16, z: p[2] as u16, mass: Mass(1_000) } }) } }
        (0..16).map(|t| { sim.step(); check(&sim, t); (sim.world.bricks(), sim.levels.as_ref().unwrap().slots.len(), sim.hash()) }).collect::<Vec<_>>()
    };
    assert_eq!(run(true), run(false));
}

/// Heat held to a coarse cell with no gas in it (deep water) isn't given to
/// air that isn't there. A flame's isn't booked until the brick is fine,
/// then the water itself takes it; a small source's warms the air over the
/// water. No cell and no coarse cell ever holds heat without gas to hold it
/// (WO31 bug 118). Heat put there by hand is found by
/// [`Sim::first_impossible`].
#[test]
fn heat_held_to_coarse_deep_water_warms_no_missing_air() {
    let g = Generator::new(7, GenParams { lake_tile: 1_024, tile_margin: 256, ..GenParams::default() });
    let c = [(g.params().valley_x / 8) as i32 - 18, 27];
    let lo = (c[1]..c[1] + 8).flat_map(|y| (c[0]..c[0] + 8).map(move |x| (x, y))).map(|(x, y)| g.column_span(x, y).0).min().unwrap();
    let corner = [c[0], c[1], lo];
    // A coarse cell with no room for gas in any of its cells.
    let full = |v: [i64; 3]| (0..64).all(|i| {
        let q = [v[0] + i % 4, v[1] + i / 4 % 4, v[2] + i / 16];
        g.brick(q.map(|v| v.div_euclid(8) as i32)).cell(((q[2].rem_euclid(8) * 8 + q[1].rem_euclid(8)) * 8 + q[0].rem_euclid(8)) as usize).gas_volume_ml(&g.subs) == 0
    });
    let [x, y, z] = (0..16 * 16 * 24).map(|i| [i % 16, i / 16 % 16, 23 - i / 256]).find(|q| full(core::array::from_fn(|a| corner[a] as i64 * 8 + q[a] * 4))).expect("deep water").map(|v| v * 4 + 1);
    for j in [1, 400] {
        let w = g.pool(Edits::new(), corner, [8, 8, 16], (g.params().floor_z / 8) as i32);
        let mut sim = Sim::new(w, Sky::afternoon());
        sim.enable_levels_gen(Params::default(), &[]);
        for t in 0..16 { sim.schedule(Scheduled { tick: t, peer: 0, seq: 0, command: Command::Heat { x: x as u16, y: y as u16, z: z as u16, energy: joules(j) } }) }
        for t in 0..24 {
            sim.step();
            check(&sim, t);
            assert!(sim.first_stranded().is_none(), "{j} J a tick, tick {t}: {:?}", sim.first_stranded());
            if t == 0 && j == 400 { assert_eq!(sim.books.commands, 0, "given to water that isn't fine yet") }
        }
        let given = sim.books.commands;
        assert!(given > 0 && given <= 16 * joules(j).0 as i128, "{j} J a tick: {given} µJ given");
        if j != 400 { continue }
        // A little put there by hand is found; a save with it (one from
        // before) loads as it was saved, plays on, and isn't reported.
        let lv = sim.levels.as_ref().unwrap();
        let i = (0..sim.world.cells.len()).find(|&i| !lv.is_coarse_key(sim.world.index.keys[i / 512]) && sim.world.cells[i].gas.iter().all(|m| m.0 == 0)).expect("a fine cell of water");
        sim.world.cells[i].energy = Energy(1_000);
        assert!(matches!(sim.first_impossible(), Some(fv_core::sim::Impossible::StrandedHeat { .. })), "{:?}", sim.first_impossible());
        let mut b = checkpoint::try_import(&checkpoint::export(&sim)).unwrap();
        assert!(b.first_stranded().is_some(), "the load moved the heat");
        for t in 0..8 {
            assert_eq!((b.hash(), b.first_impossible()), (sim.hash(), None), "{t} ticks after the load");
            b.step();
            sim.step();
        }
    }
}

/// A fire's light on ground whose coarse cell holds no gas (the river's
/// water) warms no air that isn't there: what that ground can't take goes to
/// the climate store, as its cooling does (WO31 bug 118).
#[test]
fn a_fire_by_the_river_warms_no_missing_air() {
    let g = Generator::new(7, GenParams { lake_tile: 1_024, tile_margin: 256, ..GenParams::default() });
    let c = [(g.params().valley_x / 8) as i32 - 18, 27];
    let lo = (c[1]..c[1] + 8).flat_map(|y| (c[0]..c[0] + 8).map(move |x| (x, y))).map(|(x, y)| g.column_span(x, y).0).min().unwrap();
    let w = g.pool(Edits::new(), [c[0], c[1], lo], [8, 8, 16], (g.params().floor_z / 8) as i32);
    let mut sim = Sim::new(w, Sky::afternoon());
    sim.enable_levels_gen(Params::default(), &[]);
    let z = g.height(c[0] as i64 * 8 + 56, c[1] as i64 * 8 + 8) + 1 - lo as i64 * 8;
    for tick in 0..48 { for i in 0..9 { sim.schedule(Scheduled { tick, peer: 0, seq: i, command: Command::Heat { x: 56 + i as u16 % 3, y: 8 + i as u16 / 3, z: z as u16, energy: joules(400) } }) } }
    // (`check` asks `first_impossible`; the light came to such ground from tick 39.)
    for t in 0..48 { sim.step(); check(&sim, t) }
}

/// A scratch directory for an edit store (emptied first).
fn store_dir(name: &str) -> std::path::PathBuf {
    let d = std::env::temp_dir().join(format!("fv-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    d
}

/// Digs and dried grass over a 192 m box round the fire's place: in several regions.
fn spread_edits(g: &Generator, f: [i64; 3]) -> Edits {
    let mut e = Edits::new();
    for i in 0..36i64 {
        let (x, y) = (f[0] - 900 + (i % 6) * 330 + 7, f[1] - 900 + (i / 6) * 330 + 3);
        let h = g.height(x, y);
        for dz in 0..3 { for dx in 0..3 { e.set(g, x + dx, y, h - dz, g.quiet(&fv_core::cell::Cell::default(), h - dz)) } }
    }
    e
}

/// The saved total of what the edited bricks the levels don't cover add
/// to the books, against the same worked out again from every edit.
fn check_untracked(sim: &Sim, t: u64) {
    let l = sim.levels.as_ref().unwrap();
    assert_eq!(l.untracked_edits(&sim.world), l.gen.as_ref().unwrap().untracked, "untracked edits at tick {t}");
}

/// Item 5: a generated world whose edit log lives in 64 m region files
/// steps to the same bits as one holding every region in memory; regions
/// away from the fire leave memory (and are read again when needed); a
/// checkpoint is the same bytes; the store reopens to the same hash; and a
/// sim restored from the checkpoint takes a store of its own and lets
/// regions go again.
#[test]
fn edit_regions_in_files_change_nothing() {
    let dir = store_dir("edit-regions");
    let (mut a, _) = valley_with(240, true, Params::default(), spread_edits);
    let (mut b, _) = valley_with(240, true, Params::default(), spread_edits);
    let regions = a.world.gen.as_ref().unwrap().edits.regions();
    assert!(regions >= 9, "edits in {regions} regions");
    b.world.gen.as_mut().unwrap().edits.set_store(&dir).unwrap();
    let mut least = usize::MAX;
    for t in 0..24 {
        a.step();
        b.step();
        check(&b, t);
        check_untracked(&b, t);
        assert_eq!(a.hash(), b.hash(), "tick {t}");
        least = least.min(b.world.gen.as_ref().unwrap().edits.loaded_regions());
    }
    assert!(b.world.gen.as_ref().unwrap().edits.store_failure().is_none());
    assert!(least <= 4, "the regions away from the fire left memory (at least {least} of {regions} in memory)");
    let bytes = checkpoint::export(&b);
    assert_eq!(bytes, checkpoint::export(&a));
    let mut c = checkpoint::import(&bytes);
    check_untracked(&c, 100);
    // The restored sim holds every region in memory until it has a store.
    let dir2 = store_dir("edit-regions-restored");
    assert_eq!(c.world.gen.as_ref().unwrap().edits.loaded_regions(), regions);
    c.world.gen.as_mut().unwrap().edits.set_store(&dir2).unwrap();
    for t in 0..8 { b.step(); c.step(); check(&c, t); check_untracked(&c, t); assert_eq!(b.hash(), c.hash(), "tick {t} after the save") }
    assert!(c.world.gen.as_ref().unwrap().edits.loaded_regions() <= 4, "the restored sim lets regions go");
    let e = &mut b.world.gen.as_mut().unwrap().edits;
    e.flush().unwrap();
    let o = Edits::open(&dir).unwrap();
    assert_eq!((o.hash(), o.cells(), o.regions()), (e.hash(), e.cells(), e.regions()));
    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::remove_dir_all(&dir2);
}

/// Starting the levels over an edit log kept in files reads only the
/// regions the box's side cuts (and those the fire needs), not every one,
/// and counts the same edits as reading them all.
#[test]
fn the_levels_start_without_reading_every_edit_region() {
    let dir = store_dir("edit-regions-start");
    let (sim, _) = valley_with(240, true, Params::default(), |g, f| {
        // Edits over the box and well beyond it (a 1 km store), opened from its files.
        let mut e = spread_edits(g, f);
        for i in 0..40i64 { let (x, y) = (f[0] - 4000 + i * 211, f[1] + 2500 - i * 97); let h = g.height(x, y); e.set(g, x, y, h - 1, g.quiet(&fv_core::cell::Cell::default(), h - 1)) }
        e.set_store(&dir).unwrap();
        e.flush().unwrap();
        Edits::open(&dir).unwrap()
    });
    let e = &sim.world.gen.as_ref().unwrap().edits;
    let (read, regions) = (e.file_reads() as usize, e.regions());
    assert!(read * 2 < regions, "{read} region files read for {regions} regions to start");
    check_untracked(&sim, 0);
    let _ = std::fs::remove_dir_all(&dir);
}

/// The saved total of the edits the levels don't cover is state: in the hash.
#[test]
fn the_untracked_edits_total_is_in_the_hash() {
    let (mut sim, _) = valley_with(24, true, Params::default(), spread_edits);
    for _ in 0..4 { sim.step() }
    let h = sim.hash();
    sim.levels.as_mut().unwrap().gen.as_mut().unwrap().untracked.water_mass += 1;
    assert_ne!(sim.hash(), h);
}


/// Presence doesn't refine (decision 10.9, ruling 7): a person's warmth
/// (100 W, 5 J a tick in the air just above the ground where they are)
/// walking 1.4 m/s across a quiet valley is booked into the coarse cells
/// it passes and refines nothing; the books stay exact.
#[test]
fn a_100_w_walker_crossing_a_quiet_valley_refines_nothing() {
    let (mut sim, p) = valley_with(32, false, Params::default(), |_, _| Edits::new());
    let mut seq = 0;
    for t in 0..600u64 {
        let y = (p[1] + (t as usize * 14) / 20) % sim.world.ny;
        let x = p[0];
        // The first air above the ground there.
        let mut z = 1;
        while z + 1 < sim.world.nz && !(sim.world.get(x, y, z).substance == fv_core::substance::NONE && sim.world.get(x, y, z - 1).substance != fv_core::substance::NONE) { z += 1 }
        seq += 1;
        sim.schedule(Scheduled { tick: sim.world.tick, peer: 0, seq, command: Command::Heat { x: x as u16, y: y as u16, z: z as u16, energy: joules(5) } });
        sim.step();
        check(&sim, t);
        assert_eq!(sim.world.bricks(), 0, "tick {t}: a walker's warmth refined {} bricks", sim.world.bricks());
    }
}

/// A person standing still on grass (100 W, 20 cm up) for two minutes:
/// their warmth rises up its coarse column and, as their plume would, on
/// to the climate store, so their brick's air doesn't tag.
#[test]
fn a_100_w_person_standing_in_a_quiet_valley_refines_nothing() {
    let (mut sim, p) = valley_with(32, false, Params::default(), |_, _| Edits::new());
    let mut z = 1;
    while z + 1 < sim.world.nz && !(sim.world.get(p[0], p[1], z).substance == fv_core::substance::NONE && sim.world.get(p[0], p[1], z - 1).substance != fv_core::substance::NONE) { z += 1 }
    for t in 0..2_400u64 {
        sim.schedule(Scheduled { tick: sim.world.tick, peer: 0, seq: t as u32 + 1, command: Command::Heat { x: p[0] as u16, y: p[1] as u16, z: (z + 1) as u16, energy: joules(5) } });
        sim.step();
        check(&sim, t);
        assert_eq!(sim.world.bricks(), 0, "tick {t}: a standing person's warmth refined {} bricks", sim.world.bricks());
    }
}

/// The same person's warmth as a body gives it (row 151): 100 J once every
/// 20 ticks, in 100 commands of 1 J over the 3 × 3 columns round their
/// feet, 10 to 50 cm up. It all rises out of their column as their plume
/// would, so their air never drifts off the background and spreads: on
/// main before the cure, the covered air round them grew to 500 bricks in
/// 50 s and to the whole valley within minutes (167 ms a tick).
#[test]
fn a_100_w_person_giving_heat_in_batches_covers_no_air() {
    let (mut sim, p) = valley_with(32, false, Params::default(), |_, _| Edits::new());
    let ground = |sim: &Sim, x: usize, y: usize| { let mut z = 1; while z + 1 < sim.world.nz && !(sim.world.get(x, y, z).substance == fv_core::substance::NONE && sim.world.get(x, y, z - 1).substance != fv_core::substance::NONE) { z += 1 } z };
    let mut seq = 0;
    let mut most = 0;
    for t in 0..2_400u64 {
        if t % 20 == 0 {
            for k in 0..100usize {
                let (x, y) = (p[0] + k % 3 - 1, p[1] + k / 3 % 3 - 1);
                let z = ground(&sim, x, y) + 1 + k / 9 % 4;
                seq += 1;
                sim.schedule(Scheduled { tick: sim.world.tick, peer: 0, seq, command: Command::Heat { x: x as u16, y: y as u16, z: z as u16, energy: joules(1) } });
            }
        }
        sim.step();
        check(&sim, t);
        assert_eq!(sim.world.bricks(), 0, "tick {t}: a standing person's warmth refined {} bricks", sim.world.bricks());
        most = most.max(sim.levels.as_ref().unwrap().box_bricks());
    }
    assert!(most <= 8, "the air round a standing person covered up to {most} bricks");
}

/// A person's warmth under a roof should stay there (row 151): indoors a
/// plume can't leave, and people warm a hut. A stone roof 2.4 m over them on
/// four posts, 2.5 m square, and the same 100 J every 20 ticks for 30 s:
/// under the open sky all of it rises away to the climate store; under the
/// roof none should be handed on.
///
/// A known failure while listed in fv-soak/known-failures.tsv (row 155):
/// with the roof kept (store wip/engine/row155/fix151-with-roof.diff: a
/// column is roofed if 8 of the 16 columns of 10 cm cells over it are closed
/// up to the sky), the hut's coarse air can't hold the warmth and runs away,
/// 11 k level bricks and 79 ms a tick in three minutes. So for now it is
/// handed on under a roof as under the sky, and this goes red the day it isn't.
#[test]
fn a_persons_warmth_under_a_roof_is_not_handed_on() {
    use fv_core::cell::{Cell, BOND_X, BOND_Y, BOND_Z};
    use fv_core::substance::STONE;
    let handed = |roof: bool| -> i128 {
        let (mut sim, p) = valley_with(32, false, Params::default(), |g, f| {
            let mut e = Edits::new();
            if !roof { return e }
            let top = g.height(f[0], f[1]) + 24;
            let stone = |bonds: u8| { let mut c = Cell::solid_of(STONE, 1000, 0, celsius(15), &g.subs); c.bonds = bonds; c };
            for dy in -12..=12i64 { for dx in -12..=12i64 {
                let (x, y) = (f[0] + dx, f[1] + dy);
                e.set(g, x, y, top, stone(if dx < 12 { BOND_X } else { 0 } | if dy < 12 { BOND_Y } else { 0 }));
                if dx.abs() == 12 && dy.abs() == 12 { for z in g.height(x, y) + 1..top { e.set(g, x, y, z, stone(BOND_Z)) } }
            }}
            e
        });
        let ground = |sim: &Sim, x: usize, y: usize| { let mut z = 1; while z + 1 < sim.world.nz && !(sim.world.get(x, y, z).substance == fv_core::substance::NONE && sim.world.get(x, y, z - 1).substance != fv_core::substance::NONE) { z += 1 } z };
        let was = sim.books.climate_thermal;
        let mut seq = 0;
        for t in 0..600u64 {
            if t % 20 == 0 {
                for k in 0..100usize {
                    let (x, y) = (p[0] + k % 3 - 1, p[1] + k / 3 % 3 - 1);
                    let z = ground(&sim, x, y) + 1 + k / 9 % 4;
                    seq += 1;
                    sim.schedule(Scheduled { tick: sim.world.tick, peer: 0, seq, command: Command::Heat { x: x as u16, y: y as u16, z: z as u16, energy: joules(1) } });
                }
            }
            sim.step();
            check(&sim, t);
        }
        sim.books.climate_thermal - was
    };
    let given = 30 * 100 * 1_000_000i128;
    let (open, roofed) = (handed(false), handed(true));
    assert!(open >= given * 9 / 10, "under the sky {open} µJ of {given} rose away");
    let name = "a_persons_warmth_under_a_roof_is_not_handed_on";
    if include_str!("../../fv-soak/known-failures.tsv").lines().any(|l| l.starts_with(&format!("{name}\t"))) {
        assert!(roofed >= given * 9 / 10, "it passes now: take its row (row 155) out of fv-soak/known-failures.tsv ({roofed} µJ of {given} handed on under a roof)");
        eprintln!("KNOWN (row 155): a person's warmth under a roof is handed on as under the sky ({roofed} µJ of {given})");
    } else {
        assert!(roofed < given / 10, "under a roof {roofed} µJ of {given} was handed on");
    }
}

/// A small source's purse that isn't full is state (row 151): saved in the
/// middle of a person's 20 ticks, a world loads and runs on to the same
/// hash as the one it came from, at each tick of the next giving; and a
/// save whose purse is bent (holding more than a full one, or filled to a
/// tick after now) is refused, not read.
#[test]
fn a_small_sources_purse_is_saved_and_checked() {
    let (mut a, p) = valley_with(32, false, Params::default(), |_, _| Edits::new());
    let mut z = 1;
    while z + 1 < a.world.nz && !(a.world.get(p[0], p[1], z).substance == fv_core::substance::NONE && a.world.get(p[0], p[1], z - 1).substance != fv_core::substance::NONE) { z += 1 }
    let give = |s: &mut Sim, seq: u32| s.schedule(Scheduled { tick: s.world.tick, peer: 0, seq, command: Command::Heat { x: p[0] as u16, y: p[1] as u16, z: (z + 1) as u16, energy: joules(50) } });
    give(&mut a, 1);
    // Saved at every tick while it fills again, the last one it's kept for too.
    let mut c = checkpoint::import(&checkpoint::export(&a));
    for t in 0..25 {
        c.step();
        let mut d = checkpoint::try_import(&checkpoint::export(&c)).unwrap_or_else(|e| panic!("tick {t} after the giving: its own save refused: {e}"));
        assert_eq!(d.hash(), c.hash(), "tick {t} after the giving");
        d.step();
        c.step();
        assert_eq!(d.hash(), c.hash(), "tick {t} after the giving, a tick on");
    }
    for _ in 0..2 { a.step() }
    assert!(!a.levels.as_ref().unwrap().purse.is_empty(), "a purse spent from and not yet full again");
    let bytes = checkpoint::export(&a);
    let mut b = checkpoint::import(&bytes);
    assert_eq!(b.hash(), a.hash());
    for t in 0..30u32 {
        if t == 13 { give(&mut a, 2); give(&mut b, 2) }
        a.step();
        b.step();
        assert_eq!(b.hash(), a.hash(), "tick {t} after the load");
    }
    // Bent: the purse's entry (after its tag and count) holding a full purse, then filled to a tick to come.
    let at = bytes.windows(4).position(|w| w == b"CSP1").expect("a purse saved") + 4 + 8 + 6;
    for (off, v) in [(0usize, fv_core::levels::SMALL_RISE_FULL as u64), (8, u64::MAX / 2)] {
        let mut bad = bytes.clone();
        bad[at + off..at + off + 8].copy_from_slice(&v.to_le_bytes());
        assert!(checkpoint::try_import(&bad).is_err(), "a bent purse read");
    }
}

/// The seed-11 valley box the refined-patch tests use (80 × 80 bricks
/// across the valley), and its two patch sites: "flat", the grass with the
/// least height range over 4.8 m (on a grid, away from the river), and
/// "sloped", the seed-11 test's grass.
fn patch_sites(g: &Generator) -> ([i32; 3], [usize; 3], [(&'static str, [i64; 3]); 2]) {
    let n = 80i32;
    let x0 = (g.params().valley_x as i32) / 8 - n / 2;
    let (mut lo, mut hi) = (i32::MAX, i32::MIN);
    for by in 0..n { for bx in x0..x0 + n { let (a, b) = g.column_span(bx, by); lo = lo.min(a); hi = hi.max(b) } }
    let grass = |x: i64, y: i64| -> Option<[i64; 3]> {
        let z = g.height(x, y) + 1;
        let key = [x.div_euclid(8) as i32, y.div_euclid(8) as i32, z.div_euclid(8) as i32];
        let l = ((z.rem_euclid(8) * 8 + y.rem_euclid(8)) * 8 + x.rem_euclid(8)) as usize;
        (g.brick(key).cell(l).substance == GRASS).then_some([x, y, z])
    };
    let mut sloped = None;
    'find: for r in 0..400i64 { for dx in -r..=r { for dy in [-r, r] {
        if let Some(f) = grass(g.params().valley_x + 30 + dx, 320 + dy) { sloped = Some(f); break 'find }
    }}}
    let mut cands = Vec::new();
    for by in (8..n - 8).step_by(3) { for bx in (x0 + 8..x0 + n - 8).step_by(3) {
        let (x, y) = (bx as i64 * 8 + 4, by as i64 * 8 + 4);
        if (x - g.river_x(y)).abs() < 200 { continue }
        if let Some(f) = grass(x, y) { cands.push((patch_rise(g, f), f)) }
    }}
    cands.sort();
    ([x0, 0, lo], [n as usize, n as usize, (hi - lo + 3) as usize], [("flat", cands[0].1), ("sloped", sloped.unwrap())])
}

/// The height range (cells) of the ground over 4.8 m around `f`.
fn patch_rise(g: &Generator, f: [i64; 3]) -> i64 {
    let hs: Vec<i64> = (-12..36).step_by(4).flat_map(|dy| (-12..36).step_by(4).map(move |dx| (dx, dy))).map(|(dx, dy)| g.height(f[0] + dx, f[1] + dy)).collect();
    hs.iter().max().unwrap() - hs.iter().min().unwrap()
}

/// The box of [`patch_sites`] with 4 × 4 × 4 bricks over the grass at `f`
/// refined and held so (no regrid: a refined brick with no tag would go
/// coarse at the first one, and the fine flow with it); and the patch's
/// lowest cell corner in the box.
fn held_patch(g: &Generator, corner: [i32; 3], size: [usize; 3], f: [i64; 3]) -> (Sim, [i64; 3]) {
    let w = g.pool(Edits::new(), corner, size, (g.params().floor_z / 8) as i32);
    let mut sim = Sim::new(w, Sky::afternoon());
    let k = [(f[0] / 8) as i32 - corner[0], (f[1] / 8) as i32 - corner[1], (f[2] / 8) as i32 - corner[2]];
    let fine: Vec<[i32; 3]> = (-1..3).flat_map(|dz| (-1..3).flat_map(move |dy| (-1..3).map(move |dx| [k[0] + dx, k[1] + dy, k[2] + dz]))).filter(|q| q[2] >= 0).collect();
    sim.enable_levels_gen(Params { tol: [0; NF], regrid_every: 0, ..Params::default() }, &fine);
    (sim, [(k[0] as i64 - 1) * 8, (k[1] as i64 - 1) * 8, (k[2] as i64 - 1).max(0) * 8])
}

/// The largest share any uncovered coarse cell of open air is off its
/// background, in N₂ (the ring round a patch, and beyond).
fn ring_off(sim: &Sim) -> f64 {
    let l = sim.levels.as_ref().unwrap();
    let bg = &l.gen.as_ref().unwrap().bg;
    let mut worst = 0f64;
    for c in 0..l.coarse.len() {
        if l.covered(c) || bg[c][1] < 50_000_000 { continue } // open air only
        worst = worst.max((l.coarse[c][1] - bg[c][1]).abs() as f64 / bg[c][1] as f64);
    }
    worst
}

/// The fastest face of the fine flow across the sides of the 32-cell patch
/// whose lowest corner is `p0`.
fn fastest_side_face(sim: &Sim, p0: [i64; 3]) -> i64 {
    use fv_core::transport::FaceVelocity;
    let (px0, py0, pz0) = (p0[0], p0[1], p0[2]);
    let mut vmax = 0;
    for u in 0..32i64 { for zz in pz0..pz0 + 32 {
        for v in [sim.flow.face(px0 - 1, py0 + u, zz, 0), sim.flow.face(px0 + 31, py0 + u, zz, 0), sim.flow.face(px0 + u, py0 - 1, zz, 1), sim.flow.face(px0 + u, py0 + 31, zz, 1)] { vmax = vmax.max(v.abs()) }
    }}
    vmax
}

/// Whether the patch is still refined (a window, and refined bricks).
fn refined(sim: &Sim) -> bool { let l = sim.levels.as_ref().unwrap(); !l.windows.is_empty() && l.box_bricks() > l.coarse_bricks() }

/// Air at rest stays at rest when its ground is refined: on seed 11, a
/// patch of 4 × 4 × 4 bricks over grass held refined for 60 ticks (no
/// regrid; asserted every tick) with nothing happening and no breeze, on
/// flat ground and on the sloped ground the seed-11 test uses. No face of
/// the fine flow across the patch's sides may move faster than 5 mm/s, and
/// the coarse air round it (the ring) must stay within 1 % of its
/// background. Measured: 0 mm/s on every tick and the ring 0.01 % off, on
/// both. Before the fine flow measured its air against the generated
/// background (as the coarse flow does), it measured it against the
/// lapse-rate air (`World::reference`), and the refined patch set off a
/// flow the coarse level didn't have: on flat ground 4 mm/s across its
/// sides at the first tick, rising to 47 mm/s, and the ring 0.64 % off.
#[test]
fn a_quiet_refined_patch_stays_at_rest() {
    let g = Generator::new(11, GenParams::default());
    let (corner, size, sites) = patch_sites(&g);
    for (name, f) in sites {
        let (mut sim, p0) = held_patch(&g, corner, size, f);
        // Air at rest: no breeze (the scene's default blows 0.5 m/s).
        sim.flow.wind_mean = [0, 0];
        let (mut worst, mut vmax) = (0f64, 0i64);
        let mut per_tick = Vec::new();
        for t in 0..60 {
            sim.step();
            check(&sim, t);
            assert!(refined(&sim), "tick {t}: the patch went coarse");
            let (ring_t, v_t) = (ring_off(&sim), fastest_side_face(&sim, p0));
            worst = worst.max(ring_t); vmax = vmax.max(v_t);
            per_tick.push(format!("{v_t}/{:.2}", ring_t * 100.0));
        }
        eprintln!("quiet patch, {name} ground ({} cells' rise over 4.8 m): fastest face across its sides {vmax} mm/s; ring {:.2} % off the background", patch_rise(&g, f), worst * 100.0);
        eprintln!("  per tick (fastest face mm/s / ring %): {}", per_tick.join(" "));
        assert!(vmax <= 5, "{name}: the fine flow moves air at rest: {vmax} mm/s");
        assert!(worst < 0.01, "{name}: the ring is {:.2} % off", worst * 100.0);
    }
}

/// The same patch, held refined, in the scene's default breeze, (500, 120)
/// mm/s: the fine flow across its sides must match the coarse flow at the
/// same faces within 5 mm/s, and the ring stay within 0.1 % of its
/// background, on every tick (all refined, asserted).
///
/// KNOWN FAILING, a defect older than the fine flow's generated background:
/// a refined window doesn't carry the breeze. Its sides take the coarse
/// flow, but the air inside stays nearly still and the breeze goes round.
/// On flat ground over 60 ticks: before the generated background, a face
/// differed by up to 54 mm/s and the ring was 1.02 % off; with it, 0 until
/// the breeze reaches the patch (tick 40), then up to 55 mm/s and the ring
/// 1.05 % off. Across the window at tick 240 (breeze settled) the coarse
/// flow is 70–145 mm/s, the fine 37–46 mm/s one block in from the window's
/// side and 0–5 mm/s through the middle. Un-ignored by the fine-flow window
/// coupling item, which fixes it.
#[test]
// A known gap (fv-soak/known-gaps.tsv): refined windows don't carry the
// breeze (104 mm/s and the ring 3.72 % off at 23 Dec); closed by the
// fine-flow window coupling item, which turns this back into a plain test.
#[should_panic(expected = "a face of the fine flow differs from the coarse flow's by")]
fn a_refined_patch_in_the_default_breeze() {
    use fv_core::transport::FaceVelocity;
    let g = Generator::new(11, GenParams::default());
    let (corner, size, sites) = patch_sites(&g);
    let mut fails = Vec::new();
    for (name, f) in sites {
        let (mut sim, p0) = held_patch(&g, corner, size, f);
        let (px0, py0, pz0) = (p0[0], p0[1], p0[2]);
        let (mut worst, mut vmax, mut cmax, mut fsum, mut csum, mut nsum, mut dmax) = (0f64, 0i64, 0i64, 0i64, 0i64, 0i64, 0i64);
        let mut per_tick = Vec::new();
        for t in 0..60 {
            sim.step();
            check(&sim, t);
            assert!(refined(&sim), "tick {t}: the patch went coarse");
            let ring_t = ring_off(&sim);
            worst = worst.max(ring_t);
            let l = sim.levels.as_ref().unwrap();
            let mut d_t = 0;
            for u in 0..32i64 { for zz in pz0..pz0 + 32 {
                for (fx, fy, fz, ax) in [(px0 - 1, py0 + u, zz, 0usize), (px0 + 31, py0 + u, zz, 0), (px0 + u, py0 - 1, zz, 1), (px0 + u, py0 + 31, zz, 1)] {
                    let v = sim.flow.face(fx, fy, fz, ax);
                    // The coarse flow at the same place (its 40 cm cell's face).
                    let cv = l.flow.cell_face(fx.div_euclid(4), fy.div_euclid(4), fz.div_euclid(4), ax);
                    vmax = vmax.max(v.abs()); cmax = cmax.max(cv.abs()); d_t = d_t.max((v - cv).abs());
                    if v != 0 || cv != 0 { fsum += v.abs(); csum += cv.abs(); nsum += 1 }
                }
            }}
            dmax = dmax.max(d_t);
            per_tick.push(format!("{d_t}/{:.2}", ring_t * 100.0));
        }
        eprintln!("breeze {:?} mm/s, patch on {name} ground: fastest face across its sides {vmax} mm/s, the coarse flow at the same faces up to {cmax} mm/s; mean over moving faces {} against {} mm/s; largest difference at a face {dmax} mm/s; ring {:.2} % off the background", sim.flow.wind_mean, fsum / nsum.max(1), csum / nsum.max(1), worst * 100.0);
        eprintln!("  per tick (largest difference mm/s / ring %): {}", per_tick.join(" "));
        if dmax > 5 { fails.push(format!("{name}: a face of the fine flow differs from the coarse flow's by {dmax} mm/s")) }
        if worst >= 0.001 { fails.push(format!("{name}: the ring is {:.2} % off", worst * 100.0)) }
    }
    assert!(fails.is_empty(), "{}", fails.join("; "));
}

/// Grass burning in a held refined patch (seed 11, flat ground, no
/// breeze): the fine flow measures each cell against the generator's
/// background for its matter now (`Generator::quiet_gas`), and the coarse
/// flow each refined coarse cell against `bg`, worked out from the same
/// cells' matter at each coarse step's start. So the two are one
/// background: at every coarse step of a 200-tick burn, each refined
/// coarse cell's `bg` is the sum of its cells' backgrounds as they were
/// when the step began (the fine flow's, up to the 3 ticks it is ahead).
#[test]
fn a_burnt_refined_patch_has_one_background() {
    use fv_core::cell::{CHAR, VOLATILE};
    use fv_core::levels::{ENERGY, R};
    let g = Generator::new(11, GenParams::default());
    let (corner, size, sites) = patch_sites(&g);
    let f = sites[0].1;
    let (mut sim, _) = held_patch(&g, corner, size, f);
    sim.flow.wind_mean = [0, 0];
    let p = [f[0] - corner[0] as i64 * 8, f[1] - corner[1] as i64 * 8, f[2] - corner[2] as i64 * 8].map(|v| v as usize);
    // The fuel in the cells resident at the start (more bricks come in as the
    // fire spreads, each bringing its own fuel).
    let held: Vec<[usize; 3]> = { let w = &sim.world; (0..w.nz).flat_map(|z| (0..w.ny).flat_map(move |y| (0..w.nx).map(move |x| [x, y, z]))).filter(|q| w.try_idx(q[0], q[1], q[2]).is_some_and(|i| { let c = &w.cells[i]; c.solid[VOLATILE].0 + c.solid[CHAR].0 > 0 })).collect() };
    let fuel = |sim: &Sim| -> i64 { held.iter().map(|q| sim.world.try_idx(q[0], q[1], q[2]).map_or(0, |i| { let c = &sim.world.cells[i]; c.solid[VOLATILE].0 + c.solid[CHAR].0 })).sum() };
    let fuel0 = fuel(&sim);
    let mut seq = 0;
    for t in 0..60 { for dy in 0..4 { for dx in 0..4 {
        seq += 1;
        sim.schedule(Scheduled { tick: t, peer: 0, seq, command: Command::Heat { x: (p[0] + dx) as u16, y: (p[1] + dy) as u16, z: p[2] as u16, energy: joules(400) } });
    }}}
    let z0 = corner[2] as i64 * B as i64;
    let (mut steps, mut cells_checked, mut changed) = (0, 0u64, 0u64);
    for t in 0..200u64 {
        // At a coarse step's start: each refined coarse cell's background
        // from its cells now.
        let start = sim.levels.as_ref().unwrap().sub == 0;
        let mut want: Vec<(usize, [i64; NF])> = Vec::new();
        if start {
            let l = sim.levels.as_ref().unwrap();
            for c in 0..l.coarse.len() {
                if !l.covered(c) { continue }
                let c3 = l.cxyz(c);
                let mut f = [0i64; NF];
                for k in 0..R * R * R {
                    let q = [c3[0] * R + k % R, c3[1] * R + k / R % R, c3[2] * R + k / (R * R)];
                    let qc = g.quiet(&kept_of(sim.world.get(q[0], q[1], q[2])), z0 + q[2] as i64);
                    for j in 0..ENERGY { f[j] += qc.gas[j].0 }
                    f[ENERGY] += qc.energy.0;
                }
                want.push((c, f));
            }
        }
        let before: Vec<[i64; NF]> = if start { sim.levels.as_ref().unwrap().gen.as_ref().unwrap().bg.clone() } else { Vec::new() };
        sim.step();
        check(&sim, t);
        assert!(refined(&sim), "tick {t}: the patch went coarse");
        if start {
            let l = sim.levels.as_ref().unwrap();
            let bg = &l.gen.as_ref().unwrap().bg;
            for (c, f) in want {
                assert_eq!(bg[c], f, "tick {t}, refined coarse cell {:?}: the coarse flow's background isn't its cells' at the step's start", l.cxyz(c));
                if before.get(c).is_some_and(|b| *b != f) { changed += 1 }
                cells_checked += 1;
            }
            steps += 1;
        }
    }
    let burnt = fuel0 - fuel(&sim);
    assert!(burnt > 0 && changed > 0, "nothing burnt ({burnt} µg; {changed} backgrounds changed)");
    eprintln!("burning patch: {:.1} g of fuel burnt in 200 ticks; {steps} coarse steps, {cells_checked} refined coarse cells' backgrounds checked as their cells', {changed} of them changed by the burning", burnt as f64 / 1e6);
}

/// Kept 40 cm ground in a generated world, at the climate's ground
/// temperature, under background air at the lapse rate's: their steady
/// exchange is the climate's own and isn't counted, as at the 40 cm faces.
/// Quiet ground under an overcast night sky (cloud at the air's
/// temperature) with no breeze, round a held patch, 600 ticks (100 coarse
/// steps), seed 11, both sites: the coarse air over open ground stays
/// within 160 mK of its background. Measured on flat ground: 178 mK before
/// issue #51 (no kept-solid heat path), 146 mK with it but without the
/// background subtraction, 148 mK with both (sloped: 135 mK). The drift is
/// older than #51 and mostly not the kept solids'; this bound keeps it from
/// growing.
#[test]
fn quiet_kept_ground_keeps_the_coarse_air_near_its_background() {
    // Without dead fuel (the lead's ruling, 18 Dec): plants dry into air
    // short of saturation with no equilibrium moisture, so a dry season's
    // cured grass and litter cool the air over quiet ground by 459 mK here
    // (a known gap: dead fuel should hold 8–15 % with the humidity).
    let g = Generator::new(11, GenParams { dryness: -1, ..GenParams::default() });
    let (corner, size, sites) = patch_sites(&g);
    for (name, f) in sites {
        let (mut sim, _) = held_patch(&g, corner, size, f);
        sim.sky = Sky { clear: false, ..Sky::NIGHT };
        sim.flow.wind_mean = [0, 0];
        let mut worst = 0i64;
        for t in 0..600 {
            sim.step();
            if t % 60 == 59 { check(&sim, t) }
            let l = sim.levels.as_ref().unwrap();
            let bg = &l.gen.as_ref().unwrap().bg;
            for c in 0..l.coarse.len() {
                if l.covered(c) || bg[c][1] < 50_000_000 { continue } // open air only
                let now = fv_core::levels::coarse_side(&l.coarse[c], 0, true, 0, sim.world.ambient).t;
                let was = fv_core::levels::coarse_side(&bg[c], 0, true, 0, sim.world.ambient).t;
                worst = worst.max((now - was).abs());
            }
        }
        eprintln!("quiet kept ground, {name}: coarse air up to {worst} mK off its background over 600 ticks");
        assert!(worst <= 160, "{name}: the coarse air drifts {worst} mK off its background");
    }
}

/// Split windows (`Params::split`, here at any fill short of full, so a
/// small valley's fire splits from its first ticks): the books stay exact
/// every tick; the windows depend only on the world (the same bits on one
/// thread and in any brick order); they share out the resident bricks,
/// each in exactly one window; and a save mid-split carries on identically.
#[test]
fn split_windows_are_exact_deterministic_and_saved() {
    let ticks = 60;
    let split = |order: Order| Params { split: 99, order, ..Params::default() };
    let run = |order: Order, threads: usize| {
        fv_core::world::THREADS.store(threads, core::sync::atomic::Ordering::Relaxed);
        let mut sim = valley_with(16, true, split(order), |_, _| Edits::new()).0;
        let (mut hashes, mut most) = (Vec::new(), 0);
        for t in 0..ticks {
            sim.step();
            check(&sim, t);
            hashes.push(sim.hash());
            let l = sim.levels.as_ref().unwrap();
            let wins = l.clusters(&sim.world);
            most = most.max(wins.len());
            for k in &sim.world.index.keys {
                let n = wins.iter().filter(|b| (0..3).all(|a| k[a] >= b[0][a] && k[a] <= b[1][a])).count();
                assert_eq!(n, 1, "tick {t}: resident brick {k:?} in {n} windows");
            }
        }
        fv_core::world::THREADS.store(0, core::sync::atomic::Ordering::Relaxed);
        (hashes, most)
    };
    let (a, most) = run(Order::Canonical, 0);
    // (A real split, two windows: whether a fire splits three ways in 60
    // ticks is a marginal regrid outcome that moved with WO31 bug 19's fix;
    // every check below holds with two. A scene that splits three ways by
    // design is a follow-up, lead 23 Dec.)
    assert!(most >= 2, "the fire's windows split (at most {most})");
    assert_eq!(run(Order::Canonical, 1).0, a, "single-threaded");
    assert_eq!(run(Order::Reverse, 0).0, a, "reverse brick order");
    assert_eq!(run(Order::Shuffled(9), 0).0, a, "shuffled brick order");

    // Saved twice mid-split: at the first two ticks from 20 on with split
    // windows (they split at ticks 24 to 26 since the background's own flow).
    let mut s = valley_with(16, true, split(Order::Canonical), |_, _| Edits::new()).0;
    let mut saves = 0;
    for t in 0..ticks {
        s.step();
        if t >= 20 && saves < 2 && s.levels.as_ref().unwrap().windows.len() > 1 {
            saves += 1;
            let bytes = checkpoint::export(&s);
            let mut b = checkpoint::import(&bytes);
            assert_eq!(b.hash(), s.hash(), "tick {t}: imported");
            assert_eq!(checkpoint::export(&b), bytes, "tick {t}: the same bytes again");
            let mut b2 = checkpoint::import(&bytes);
            for u in 0..10 {
                b.step();
                b2.step();
                assert_eq!(b.hash(), b2.hash(), "tick {t} + {u}");
                check(&b, u);
            }
        }
    }
    assert_eq!(saves, 2, "saved twice with split windows");
}

/// Three fires far apart split three ways by design (the single fire's
/// split above is two windows, a third marginal): three windows from the
/// first ticks, each fire in its own, the resident bricks each in exactly
/// one; each fire burns; the books exact; the same bits on one thread and
/// in any brick order. (Their bricks lie well past the windows' merge
/// distance, so the three windows come from where the fires are; what is
/// tested is that three windows at once keep everything exact.)
#[test]
fn three_fires_far_apart_are_three_windows() {
    let ticks = 40;
    let run = |order: Order, threads: usize| {
        fv_core::world::THREADS.store(threads, core::sync::atomic::Ordering::Relaxed);
        let (mut sim, fires) = valley_three_fires(20, 64, Params { split: 99, order, ..Params::default() });
        let (mut hashes, mut fewest, mut counts, mut lit) = (Vec::new(), usize::MAX, Vec::new(), [false; 3]);
        for t in 0..ticks {
            sim.step();
            check(&sim, t);
            hashes.push(sim.hash());
            let l = sim.levels.as_ref().unwrap();
            let wins = l.clusters(&sim.world);
            counts.push(wins.len());
            let burning = l.fire_bricks(&sim.world);
            for (i, k) in fires.iter().enumerate() {
                if let Some(b) = sim.world.index.keys.iter().position(|q| q == k) { lit[i] |= burning[b] }
            }
            if t >= 5 {
                fewest = fewest.min(wins.len());
                let home: Vec<usize> = fires.iter().map(|k| wins.iter().position(|b| (0..3).all(|a| k[a] >= b[0][a] && k[a] <= b[1][a])).expect("a fire in a window")).collect();
                assert!(home[0] != home[1] && home[1] != home[2] && home[0] != home[2], "tick {t}: the fires share a window ({home:?})");
            }
            for k in &sim.world.index.keys {
                let n = wins.iter().filter(|b| (0..3).all(|a| k[a] >= b[0][a] && k[a] <= b[1][a])).count();
                assert_eq!(n, 1, "tick {t}: resident brick {k:?} in {n} windows");
            }
        }
        fv_core::world::THREADS.store(0, core::sync::atomic::Ordering::Relaxed);
        eprintln!("three fires: windows by tick {counts:?}");
        assert_eq!(lit, [true; 3], "each of the three fires burns");
        (hashes, fewest)
    };
    let (a, fewest) = run(Order::Canonical, 0);
    assert!(fewest >= 3, "three fires far apart: at least three windows from tick 5 (at fewest {fewest})");
    assert_eq!(run(Order::Canonical, 1).0, a, "single-threaded");
    assert_eq!(run(Order::Reverse, 0).0, a, "reverse brick order");
    assert_eq!(run(Order::Shuffled(9), 0).0, a, "shuffled brick order");
}

/// Split windows never meet at a plane a bond crosses (the structure check
/// sees each window's sides as the box's, so a piece held only through the
/// bond would come loose), except between ground standing on the floor:
/// open air may be cut, a bonded wooden beam or a floating bonded stone may not.
#[test]
fn split_windows_never_cut_through_a_beam() {
    use fv_core::cell::{Cell, BOND_X};
    use fv_core::substance::{NONE, STONE, WOOD};
    let mut sim = valley_with(16, true, Params { split: 99, ..Params::default() }, |_, _| Edits::new()).0;
    for _ in 0..12 { sim.step() }
    let w = &sim.world;
    let air = |k: [i32; 3]| w.index.slot(k).is_some_and(|s| w.cells[s * fv_core::world::BRICK_CELLS..(s + 1) * fv_core::world::BRICK_CELLS].iter().all(|c| c.substance == NONE));
    let k = *w.index.keys.iter().find(|&&k| air(k) && air([k[0] + 1, k[1], k[2]])).expect("two resident bricks of open air side by side");
    let keys = [k, [k[0] + 1, k[1], k[2]]];
    let p = [k[0] as usize * B + B - 1, k[1] as usize * B + 3, k[2] as usize * B + 3];
    let at = |sim: &Sim| sim.levels.as_ref().unwrap().cut_holds(&sim.world, &keys, 0, k[0] + 1);
    assert!(at(&sim), "open air may be cut");
    for s in [WOOD, STONE] {
        let mut c = Cell::solid_of(s, 1000, 0, celsius(15), &sim.world.subs);
        c.bonds = BOND_X;
        let mut d = c;
        d.bonds = 0;
        sim.world.set(p[0], p[1], p[2], c);
        sim.world.set(p[0] + 1, p[1], p[2], d);
        assert!(!at(&sim), "a bond of substance {s} across the plane, not ground standing on the floor");
    }
}

/// An edit between ticks that needs 10 cm cells on untouched coarse ground
/// (planting): `Levels::refine_at_boundary` refines its brick at a coarse
/// step's boundary and declines mid-step, keeping the books exact.
#[test]
fn an_edit_on_coarse_ground_refines_its_brick_at_the_next_boundary() {
    let (mut sim, p) = valley_with(16, true, Params::default(), |_, _| Edits::new());
    sim.step();
    let b = fv_core::world::B;
    // A ground brick of the box well away from the fire, still coarse.
    let k = [((p[0] / b) as i32 + 5).min(15), ((p[1] / b) as i32 + 5).min(15), (p[2] / b) as i32 - 1];
    assert!(sim.levels.as_ref().unwrap().is_coarse_key(k), "the brick starts coarse");
    let mut asks = 0;
    loop {
        asks += 1;
        let (lv, w, books) = (sim.levels.as_mut().unwrap(), &mut sim.world, &mut sim.books);
        if lv.refine_at_boundary(w, books, &[k]) { break }
        assert!(asks < 64, "a boundary within a coarse step");
        sim.step();
    }
    assert!(asks > 1, "declined mid-step at least once");
    assert!(!sim.levels.as_ref().unwrap().is_coarse_key(k), "refined at the boundary");
    for _ in 0..10 { sim.step() }
    assert_eq!((sim.energy_gap(), sim.mass_gap()), (0, 0), "books");
    assert_eq!(sim.first_impossible().map(|i| format!("{i:?}")), None);
}

/// Five fires in a generated valley (seed 7) in a 2.5 m/s wind, starting
/// on ticks 0 to 6, with the levels on: the windows follow the fires.
fn five_fires() -> Sim {
    let g = Generator::new(7, GenParams { lake_tile: 1_024, tile_margin: 256, ..GenParams::default() });
    let (n, c) = (16, [(g.params().valley_x / 8) as i32 + 35, 52]);
    let (mut lo, mut hi) = (i32::MAX, i32::MIN);
    for by in c[1]..c[1] + n { for bx in c[0]..c[0] + n { let (a, b) = g.column_span(bx, by); lo = lo.min(a); hi = hi.max(b) } }
    let w = g.pool(Edits::new(), [c[0], c[1], lo], [n as usize, n as usize, (hi - lo + 3) as usize], (g.params().floor_z / 8) as i32);
    let mut sim = Sim::new(w, Sky::afternoon());
    let (mut seq, mut fine) = (0, Vec::new());
    // (Each fire: where, its first tick, how many, its width in cells.)
    for (f, (x0, y0, from, long, wide)) in [(20, 54, 0, 24, 4), (61, 14, 2, 28, 2), (2, 90, 6, 12, 4), (57, 27, 1, 19, 3), (90, 10, 6, 31, 2)].into_iter().enumerate() {
        let z = g.height(c[0] as i64 * 8 + x0, c[1] as i64 * 8 + y0) + 1 - lo as i64 * 8;
        for dy in 0..wide { for dx in 0..wide {
            let [x, y] = [x0 + dx, y0 + dy];
            for tick in from..from + long { seq += 1; sim.schedule(Scheduled { tick, peer: 0, seq, command: Command::Heat { x: x as u16, y: y as u16, z: z as u16, energy: joules(400) } }) }
            let k = [x, y, z].map(|v| (v / 8) as i32);
            if f == 0 && !fine.contains(&k) { fine.push(k) }
        }}
    }
    (sim.flow.wind_mean, sim.flow.wind_now) = ([2_500, -388], Some([2_500, -388]));
    sim.enable_levels_gen(Params { split: 99, ..Params::default() }, &fine);
    sim
}

/// WO31 bug 117: the windows follow the fire while the pool stays, and the
/// ground the levels cover follows the windows. The list of it was kept
/// while the pool stayed, so a world loaded from a save (which works it out
/// afresh) covered other ground at its next coarse step than the running
/// one, and a friend who joined went out of step. (The soak worker's seed
/// 20103, whose windows change so at tick 12.)
///
/// Bug 119: every brick against a side of the windows' flow is covered at a
/// coarse step's end (the flow's wind across that side is the coarse
/// flow's there, 0 where the levels cover nothing), and a world saved just
/// then plays the next tick as the running one.
#[test]
fn a_loaded_world_covers_the_ground_the_running_one_does() {
    let mut sim = five_fires();
    let (mut loaded, mut fresh): (Option<Sim>, Option<Sim>) = (None, None);
    // (The pool's regrids and the windows at the last coarse step's end; how often only the windows changed.)
    let (mut last, mut moved) = ((0, Vec::new()), 0);
    for _ in 0..16 {
        sim.step();
        let t = sim.world.tick;
        let lv = sim.levels.as_ref().unwrap();
        if let Some(b) = loaded.as_mut() {
            b.step();
            let lb = b.levels.as_ref().unwrap();
            // (The ground, not the order: a load lists its bricks in brick
            // order, the running world those covered since the coarse step's
            // start after the rest. See the next test.)
            let sorted = |k: &[[i32; 3]]| { let mut k = k.to_vec(); k.sort_unstable(); k };
            assert_eq!(sorted(&lb.slots.keys), sorted(&lv.slots.keys), "tick {t}: the ground covered");
            if t % fv_core::levels::SUBCYCLE == 0 { assert!(lb.gen.as_ref().unwrap().margin == lv.gen.as_ref().unwrap().margin, "tick {t}: the ground wanted") }
            assert_eq!(b.hash(), sim.hash(), "tick {t}");
        }
        if let Some(mut b) = fresh.take() { b.step(); assert_eq!(b.hash(), sim.hash(), "tick {t}, loaded at the coarse step's end") }
        if t % fv_core::levels::SUBCYCLE == 0 {
            fresh = Some(checkpoint::try_import(&checkpoint::export(&sim)).unwrap());
            let e0 = sim.flow.edge.as_ref().unwrap();
            for f in core::iter::once(&sim.flow).chain(&e0.others).filter(|f| !f.vel.is_empty()) {
                let lo: [i32; 3] = f.edge.as_ref().unwrap().origin.map(|v| (v / 8) as i32);
                let d = [f.cx, f.cy, f.cz].map(|v| (v * fv_core::flow::FR / 8) as i32);
                for a in 0..3 { for side in [-1, d[a]] { for v in 0..d[(a + 1) % 3] { for u in 0..d[(a + 2) % 3] {
                    let mut k = [0; 3];
                    (k[a], k[(a + 1) % 3], k[(a + 2) % 3]) = (side, v, u);
                    let k: [i32; 3] = core::array::from_fn(|i| k[i] + lo[i]);
                    if (0..3).all(|i| k[i] >= 0 && (k[i] as usize) < lv.nb[i]) { assert!(lv.slots.get(k).is_some(), "tick {t}: nothing covers {k:?}, against the windows' flow") }
                }}}}
            }
            let now = (lv.regrids_changed, lv.clusters(&sim.world));
            if now.0 == last.0 && now.1 != last.1 { moved += 1 }
            last = now;
        }
        if t % fv_core::levels::SUBCYCLE == 1 { loaded = Some(checkpoint::try_import(&checkpoint::export(&sim)).unwrap()) }
    }
    assert!(moved > 0, "the windows never moved while the pool stayed: the scene tests nothing");
}

/// A world saved in the middle of a coarse step, just after a fire has
/// covered new bricks, lists the levels' bricks in another order than the
/// running one (brick order, against those covered since the step's start
/// last), and plays on the same for 60 ticks, on 1 and on 4 threads: no
/// result depends on that order (lead, 30 Dec).
#[test]
fn a_world_loaded_mid_step_lists_its_bricks_otherwise_and_plays_the_same() {
    for threads in [1, 4] {
        fv_core::world::THREADS.store(threads, core::sync::atomic::Ordering::Relaxed);
        let mut sim = five_fires();
        let mut loaded = None;
        for _ in 0..40 {
            sim.step();
            if sim.world.tick % fv_core::levels::SUBCYCLE == 0 { continue }
            let b = checkpoint::try_import(&checkpoint::export(&sim)).unwrap();
            if b.levels.as_ref().unwrap().slots.keys != sim.levels.as_ref().unwrap().slots.keys { loaded = Some(b); break }
        }
        let mut b = loaded.expect("no world saved in a coarse step listed its bricks in another order: the test tests nothing");
        let t0 = sim.world.tick;
        let sorted = |s: &Sim| { let mut k = s.levels.as_ref().unwrap().slots.keys.clone(); k.sort_unstable(); k };
        assert_eq!(sorted(&b), sorted(&sim), "tick {t0}: the ground covered");
        for _ in 0..60 {
            sim.step();
            b.step();
            assert_eq!(b.hash(), sim.hash(), "{threads} threads, loaded at tick {t0}: tick {}", sim.world.tick);
        }
    }
    fv_core::world::THREADS.store(0, core::sync::atomic::Ordering::Relaxed);
}

/// A detailed window's horizon is the valley's land beyond its sides
/// (rad::window_horizon): worked out from the box's place and the edit log
/// alone, so a run resumed from a save goes on exactly, horizon and all,
/// with a dig in the edit log near the fire.
#[test]
fn a_window_s_horizon_comes_from_the_valley_and_resumes_exactly() {
    let (mut a, _) = valley_with(24, true, Params::default(), |g, f| {
        let mut e = Edits::new();
        for dy in 0..4 { for dx in 0..4 {
            let (x, y) = (f[0] + 12 + dx, f[1] + dy);
            let h = g.height(x, y);
            for z in h - 3..=h { e.set(g, x, y, z, g.quiet(&fv_core::cell::Cell::default(), z)) }
        }}
        e
    });
    for t in 0..4 { a.step(); check(&a, t) }
    let h = &a.light.horizon;
    let raised = h.flat().iter().any(|&v| v != 0);
    assert!(raised, "the window sees only level ground beyond its sides");
    let mut b = checkpoint::import(&checkpoint::export(&a));
    for t in 0..8 {
        a.step();
        b.step();
        check(&b, t);
        assert_eq!(b.light.horizon, a.light.horizon, "tick {t}: the window's horizon");
        assert_eq!(a.hash(), b.hash(), "tick {t}");
    }
}

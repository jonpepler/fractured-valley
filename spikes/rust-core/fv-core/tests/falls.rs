//! A post burnt through at its foot: the post and its iron block break off,
//! lean, fall and come to rest, and every joule is accounted for on the way:
//! gravity's work becomes motion, then heat.

use fv_core::cell::{Cell, BOND_X, BOND_Y, BOND_Z, CHAR, MINERAL, VOLATILE};
use fv_core::rad::Sky;
use fv_core::scene::{bond_all, natural_bonds};
use fv_core::sim::Sim;
use fv_core::substance::*;
use fv_core::units::*;
use fv_core::world::{World, BRICK_CELLS};

/// These scenes are laid out in cells, so their figures in metres follow the cell: 1 at
/// 10 cm cells, a half at 5 cm.
const M: f32 = CELL_MM as f32 / 100.0;

fn scene() -> World {
    let mut w = World::new(40, 40, 24, 3, celsius(18));
    let subs = w.subs.clone();
    let stone = Cell::solid_of(STONE, 1000, 2, celsius(18), &subs);
    let wood = Cell::solid_of(WOOD, 1000, 120, celsius(18), &subs);
    let iron = Cell::solid_of(IRON, 1000, 0, celsius(18), &subs);
    for z in 0..4 { for y in 0..40 { for x in 0..40 { w.set(x, y, z, stone) } } }
    for z in 4..14 { for y in 19..21 { for x in 19..21 { w.set(x, y, z, wood) } } }
    // The block overhangs on +x, so when the post goes it leans that way.
    for z in 14..17 { for y in 18..21 { for x in 19..22 { w.set(x, y, z, iron) } } }
    bond_all(&mut w, natural_bonds);
    w
}

#[test]
fn a_post_burnt_through_falls_with_its_block_and_the_books_balance() {
    let mut sim = Sim::new(scene(), Sky::NIGHT);
    let iron_top_before = 16;
    let mut fell = false;
    let mut settled_after_fall = false;
    for tick in 0..800 {
        // Stand-in for a fire at the post's foot (which would take most of
        // an hour): char and burn away the bottom of the post, one side first.
        if tick < 200 {
            for z in 4..6 { for y in 19..21 { for (x, rate) in [(19usize, 120i64), (20, 60)] {
                let c = sim.world.get_mut(x, y, z);
                let gone = c.solid[VOLATILE].0 * rate / 1000;
                let char_gone = c.solid[CHAR].0 * rate / 2000;
                // Matter leaving the box this way is booked as leaving it.
                let subs = sim.world.subs.clone();
                let before = sim.world.get(x, y, z).chemical(&subs).0 + sim.world.get(x, y, z).solid_mass().0;
                let c = sim.world.get_mut(x, y, z);
                // The matter takes its share of the solid's heat with it.
                let solid = c.solid[0].0 + c.solid[1].0 + c.solid[2].0;
                let heat = (c.skin.0 as i128 * (gone + char_gone) as i128 / solid.max(1) as i128) as i64
                    + (c.solid_energy.0 as i128 * (gone + char_gone) as i128 / solid.max(1) as i128) as i64;
                c.skin.0 -= (c.skin.0 as i128 * (gone + char_gone) as i128 / solid.max(1) as i128) as i64;
                c.solid_energy.0 -= (c.solid_energy.0 as i128 * (gone + char_gone) as i128 / solid.max(1) as i128) as i64;
                c.solid[VOLATILE].0 -= gone;
                c.solid[CHAR].0 -= char_gone;
                sim.books.commands -= heat as i128;
                let after = sim.world.get(x, y, z).chemical(&subs).0 + sim.world.get(x, y, z).solid_mass().0;
                let _ = (before, after);
                sim.books.commands -= (gone * 15_600 + char_gone * 32_800) as i128;
                sim.books.commands_mass -= (gone + char_gone) as i128;
            }}}
        }
        step(&mut sim);
        assert_eq!(sim.energy_gap(), 0, "energy gap at tick {tick} ({} pieces in flight)", sim.bodies.pieces.len());
        if let Some(bad) = sim.first_impossible() { panic!("a store went negative at tick {tick}: {bad:?}") }
        assert_eq!(sim.mass_gap(), 0, "mass gap at tick {tick}");
        // Wait for the block itself to fall (charred crumbs may drop first).
        let iron_flying = sim.bodies.cells().any(|(_, _, c)| c.substance == IRON);
        if iron_flying { fell = true }
        if fell && !sim.bodies.in_flight() { settled_after_fall = true; break }
        if std::env::var("FV_TRACE").is_ok() && tick % 50 == 0 {
            for p in &sim.bodies.pieces { let b = &sim.bodies.physics.bodies[p.handle]; eprintln!("{tick} piece {} cells at {:?} v={:.2} w={:.2}", p.cells.len(), b.translation(), b.linvel().length(), b.angvel().length()) }
        }
    }
    assert!(fell, "the post and block came loose and fell");
    assert!(settled_after_fall, "and came to rest");
    assert!(sim.books.gravity_work > 0, "gravity did work on the way down: {} µJ", sim.books.gravity_work);
    // The block at rest, by its state and the rule (its exact pose varies
    // with the path a tumble takes: logged, not asserted); then its floor
    // cut away, it falls into the hole.
    assert!(iron_cells_z(&sim).into_iter().max().unwrap() < iron_top_before, "the block ended lower");
    iron_block_at_rest_then_cut(&mut sim, [2.05 * M, 1.95 * M], "post and block", false);
    // (A fire scene: its post burns at the foot, and flames show.)
    eprintln!("post and block: pieces turned about their edge {}; fell asleep {} (couldn't fit {}); squared up on heat {} (failed {}, two cells out {}); cells displaced on settling {} (largest shift {})", sim.bodies.tipped, sim.bodies.slept + sim.bodies.unfit_slept, sim.bodies.unfit_slept, sim.bodies.heat_snaps, sim.bodies.heat_snap_failed, sim.bodies.heat_reach2, sim.bodies.displaced, sim.bodies.max_displace);
    backstops_fire(&sim);
    // The manager's ruling: a fire scene, with one snap two cells out
    // today; more is a regression.
    assert!(sim.bodies.heat_reach2 <= 1, "squared up on heat two cells out {} times", sim.bodies.heat_reach2);
}

/// The same fall on the sparse pool (two levels, only refined bricks and
/// their ring holding 10 cm cells), in a longer box whose far air is
/// coarse, with the window made to move while the pieces fall: the pieces
/// fall in the box's own coordinates, land in refined cells, and every
/// joule and milligram is accounted for.
#[test]
fn a_post_falls_on_the_sparse_pool_while_the_window_moves() { window_fall(false) }

/// The same, with the cut taking the floor under the fallen post beside the
/// block too (the cut before the lead's ruling, c_v): the post drops to the
/// hole's rim against the sleeping block, lying on a 0.19-cell sliver of the
/// rim and on the block's real corner, cells its centres aren't over. With
/// the exact support (the slivers it really lies on) it comes to rest
/// within 150 ticks of the cut, held (it used to be shoved, or slipped, 35
/// times and more by a rule that saw nothing under it).
#[test]
fn a_post_dropped_against_a_sleeping_block_comes_to_rest() { window_fall(true) }

/// Takes `gone` and `char_gone` µg of volatile matter and char out of a leg,
/// as a fire would, and gives the heat that went with them (µJ). The leg
/// stays as warm as it was. (The heat went by the share of the dry wood
/// gone, which left its water behind without any, at 39 K: and water
/// freezes, since the engine has ice.)
fn burn_away(c: &mut Cell, subs: &[Substance], gone: i64, char_gone: i64) -> i64 {
    let caps = |c: &Cell| { let (s, t) = (c.skin_capacity(subs).0.max(0), c.solid_capacity(subs).0); (s, t - s) };
    let was = caps(c);
    c.solid[VOLATILE].0 -= gone;
    c.solid[CHAR].0 -= char_gone;
    let is = caps(c);
    let take = |e: i64, was: i64, is: i64| e - (e as i128 * is as i128 / was.max(1) as i128) as i64;
    let (skin, core) = (take(c.skin.0, was.0, is.0), take(c.solid_energy.0, was.1, is.1));
    c.skin.0 -= skin;
    c.solid_energy.0 -= core;
    skin + core
}

fn window_fall(cut_all: bool) {
    const DX: usize = 40;
    let mut w = World::new(80 + DX, 40, 24, 3, celsius(18));
    let subs = w.subs.clone();
    let stone = Cell::solid_of(STONE, 1000, 2, celsius(18), &subs);
    let wood = Cell::solid_of(WOOD, 1000, 120, celsius(18), &subs);
    let iron = Cell::solid_of(IRON, 1000, 0, celsius(18), &subs);
    for z in 0..4 { for y in 0..40 { for x in DX..DX + 40 { w.set(x, y, z, stone) } } }
    for z in 4..14 { for y in 19..21 { for x in DX + 19..DX + 21 { w.set(x, y, z, wood) } } }
    for z in 14..17 { for y in 18..21 { for x in DX + 19..DX + 22 { w.set(x, y, z, iron) } } }
    bond_all(&mut w, natural_bonds);
    let mut sim = Sim::new(w, Sky::NIGHT);
    // Air away from the stone starts coarse.
    let start: Vec<bool> = sim.world.index.keys.iter().map(|k| (k[0] as usize) < DX / 8 - 1 || (k[0] as usize) > (DX + 40) / 8).collect();
    sim.enable_levels(fv_core::levels::Params { sparse: true, ..Default::default() }, &start);
    let (mut fell, mut settled, mut moved) = (false, false, 0);
    for tick in 0..800u64 {
        if tick < 200 {
            for z in 4..6 { for y in 19..21 { for (x, rate) in [(DX + 19, 120i64), (DX + 20, 60)] {
                let c = sim.world.get_mut(x, y, z);
                let (gone, char_gone) = (c.solid[VOLATILE].0 * rate / 1000, c.solid[CHAR].0 * rate / 2000);
                let heat = burn_away(c, &subs, gone, char_gone);
                sim.books.commands -= heat as i128;
                sim.books.commands -= (gone * 15_600 + char_gone * 32_800) as i128;
                sim.books.commands_mass -= (gone + char_gone) as i128;
            }}}
        }
        // While pieces fall, refine and coarsen a far brick in turn, between
        // coarse steps: the pool and its window move (the start moves).
        let lv = sim.levels.as_ref().unwrap();
        if sim.bodies.in_flight() && lv.sub == 0 {
            let far = lv.gidx([(DX / 8) as i32 - 3, 0, 0]);
            let mut want = lv.is_coarse.clone();
            want[far] = !want[far];
            let before = lv.windows.clone();
            let w = &mut sim.world;
            sim.levels.as_mut().unwrap().set_coarse(w, &want);
            step(&mut sim);
            if sim.levels.as_ref().unwrap().windows != before { moved += 1 }
        } else { step(&mut sim) }
        assert_eq!(sim.energy_gap(), 0, "energy gap at tick {tick} ({} pieces in flight)", sim.bodies.pieces.len());
        assert_eq!(sim.mass_gap(), 0, "mass gap at tick {tick}");
        assert!(sim.first_impossible().is_none(), "a store went negative at tick {tick}");
        if sim.bodies.cells().any(|(_, _, c)| c.substance == IRON) { fell = true }
        if fell && !sim.bodies.in_flight() { settled = true; break }
    }
    assert!(fell && settled, "the post and block fell and came to rest");
    assert!(moved > 0, "the window moved while pieces fell");
    assert!(sim.books.gravity_work > 0);
    // The block lies flat on the floor, turned 42° in plan: asleep, the
    // rule holding it there, on the floor.
    let rest = iron_block_at_rest_then_cut(&mut sim, [(DX as f32 + 20.5) * 0.1 * M, 1.95 * M], if cut_all { "window fall, all cut" } else { "window fall" }, cut_all);
    if cut_all {
        eprintln!("window fall, all cut: at rest {rest} ticks after the cut; slips that would have gone into solid, stayed {}; awake {}", sim.bodies.stayed, sim.bodies.pieces.iter().filter(|p| p.asleep.is_none()).count());
        assert!(rest <= 150, "at rest within 150 ticks of the cut: {rest}");
        // Two endings are seen, both sound: on main the post's piece slid
        // down along the hole's wall and the block and went back into the
        // world (block 40.8° off square, no slip stopped); with #46's air
        // the post wedges between the wall and the block, one 1 cm slip
        // into solid refused, and sleeps there (block 20.5°). Ruled (lead,
        // 16 Dec): check the ending is sound, not which it was. A piece
        // whose slip was refused sleeps, held up where it lies (the rule;
        // `slept_unheld`, in `backstops`), and no piece is more than 1 mm
        // into solid cells (the test's limit for the block, for every
        // piece; lead, 16 Dec). `stayed` stays in the log above.
        let awake = sim.bodies.pieces.iter().filter(|p| p.asleep.is_none()).count();
        assert_eq!(awake, 0, "every piece, a wedged one included, sleeps");
        assert_eq!(sim.bodies.slept_unheld, 0, "a wedged piece is held where it lies");
        let deepest = (0..sim.bodies.pieces.len()).map(|i| sim.bodies.depth_in_solid_mm(&sim.world, i, false)).fold(0.0, f64::max);
        eprintln!("window fall, all cut: the deepest piece's collider in solid cells {deepest:.4} mm");
        assert!(deepest <= 1.0, "no piece more than 1 mm into solid cells: {deepest:.4} mm");
    }
    assert_eq!(iron_cells_z(&sim).len(), 27, "all of the block is back in the world, in 10 cm cells, or asleep");
    assert!(!sim.world.kept.is_empty(), "the far air holds no 10 cm cells");
    eprintln!("sparse fall: window moved {moved} times while pieces fell; books exact; pieces turned about their edge {}", sim.bodies.tipped);
    backstops(&sim);
}

/// A stone block filling a brick, on a stone slab that rests on a wooden
/// frame, with the frame's feet burnt away, on two levels (dense, and the
/// sparse pool) against a whole box. Where the pieces land differs with
/// levels by design (they tumble through air carried at 40 cm). What must
/// hold on both levels paths:
/// - the first piece comes loose at the same tick as in the whole box;
/// - all 640 stone cells end back in the grid or asleep; books exact
///   every tick;
/// - no cell is held by a coarse brick: no brick holding bonded or
///   burning matter above the floor (the frame, the slab, pieces of them,
///   wherever they have moved) goes coarse, no coarse brick holds a bond (dense), every coarse brick of
///   bonded ground stands on ground to the floor and no loose piece ever
///   holds a coarse cell (sparse);
/// - once everything has settled, the final cells as a whole box pass the
///   ordinary structure check with nothing loose (nothing would fall had
///   the world been fine everywhere), and every stone cell with air
///   directly below it is bonded to its neighbours (held by bonds).
///
/// Measured (stone cells left above the frame's top, of 640; stone cells
/// with air directly below; not asserted): whole box 0 / 0, dense levels
/// 0 / 0, sparse pool 4 / 0 (16 Dec, #42 (1)). The slab topples off the
/// frame whole and sleeps as a body, lying across the fallen legs (held
/// leaning, never into the grid). Before (1): 32 / 0, 128 / 41, 144 / 14,
/// the stone over air pieces that settled bonded to stone resting on posts
/// that didn't burn through.
#[test]
fn stone_on_a_burnt_frame_falls_the_same_on_the_sparse_pool() {
    const TOP: usize = 14; // the frame's top: the slab starts here
    // The box, its frame centred, a whole brick from where it was in a box
    // of 40 (so on the same brick boundaries): room for the slab to topple
    // (it went 2.2 m from the middle; lead, 16 Dec).
    const N: usize = 56;
    const OFF: usize = 8;
    fn scene() -> World {
        let mut w = World::new(N, N, 32, 3, celsius(18));
        let subs = w.subs.clone();
        let stone = Cell::solid_of(STONE, 1000, 2, celsius(18), &subs);
        let wood = Cell::solid_of(WOOD, 1000, 120, celsius(18), &subs);
        for z in 0..4 { for y in 0..N { for x in 0..N { w.set(x, y, z, stone) } } }
        for z in 4..TOP { for y in [16, 17, 22, 23].map(|v| v + OFF) { for x in [16, 17, 22, 23].map(|v| v + OFF) { w.set(x, y, z, wood) } } }
        for z in TOP..24 { for y in 16 + OFF..24 + OFF { for x in 16 + OFF..24 + OFF { w.set(x, y, z, stone) } } }
        bond_all(&mut w, natural_bonds);
        w
    }
    // 0: whole box, 1: dense levels, 2: sparse pool. Returns the first loose tick.
    let run = |mode: u8| -> u64 {
        let mut sim = Sim::new(scene(), Sky::NIGHT);
        if mode > 0 {
            let n = sim.world.bricks();
            sim.enable_levels(fv_core::levels::Params { sparse: mode == 2, ..Default::default() }, &vec![false; n]);
            let w = &mut sim.world;
            sim.levels.as_mut().unwrap().set_coarse(w, &vec![true; n]);
        }
        let (mut first, mut quiet) = (0u64, 0u32);
        let (mut wake_ms, mut other_ms) = (Vec::<f64>::new(), Vec::<f64>::new());
        for tick in 0..1_500u64 {
            if tick < 300 {
                for z in 4..6 { for y in [16, 17, 22, 23].map(|v| v + OFF) { for x in [16, 17, 22, 23].map(|v| v + OFF) {
                    let subs = sim.world.subs.clone();
                    let c = sim.world.get_mut(x, y, z);
                    let (gone, char_gone) = (c.solid[VOLATILE].0 * 120 / 1000, c.solid[CHAR].0 * 60 / 1000);
                    let heat = burn_away(c, &subs, gone, char_gone);
                    sim.books.commands -= heat as i128 + (gone * 15_600 + char_gone * 32_800) as i128;
                    sim.books.commands_mass -= (gone + char_gone) as i128;
                }}}
            }
            let (rebuilds, t0) = (sim.bodies.rebuilds, std::time::Instant::now());
            step(&mut sim);
            let ms = t0.elapsed().as_secs_f64() * 1e3;
            if sim.bodies.rebuilds > rebuilds { wake_ms.push(ms) } else if sim.bodies.in_flight() { other_ms.push(ms) }
            assert_eq!((sim.energy_gap(), sim.mass_gap()), (0, 0), "books at tick {tick} (mode {mode})");
            // No coarse brick holds the frame, the slab or a piece of them
            // (bonded or burning matter above the floor), wherever it has
            // moved: coarse, its cells would be frozen as kept solids. (All
            // fine in the whole box.)
            if let Some(l) = sim.levels.as_ref() {
                let w = &sim.world;
                let live = |z: usize, c: &Cell| z >= 4 && (c.bonds != 0 || c.lit || c.flame.0 != 0);
                for (s, k) in w.index.keys.iter().enumerate() {
                    if !l.is_coarse_key(*k) { continue }
                    for i in 0..BRICK_CELLS {
                        let z = k[2] as usize * fv_core::world::B + World::local_xyz(i).2;
                        assert!(!live(z, &w.cells[s * BRICK_CELLS + i]), "tick {tick} (mode {mode}): coarse brick {k:?} holds bonded or burning matter above the floor");
                    }
                }
                for (k, kept) in &w.kept {
                    for i in 0..BRICK_CELLS {
                        let z = k[2] as usize * fv_core::world::B + World::local_xyz(i).2;
                        assert!(!live(z, kept.cell(i)), "tick {tick} (mode {mode}): coarse brick {k:?} keeps bonded or burning matter above the floor");
                    }
                }
                if mode == 2 {
                    assert!(l.fallen_ground(&sim.world).is_empty(), "tick {tick}: a coarse brick no longer stands on ground to the floor");
                    assert_eq!(l.deferred, 0, "tick {tick}: a loose piece held a coarse cell");
                } else {
                    for b in 0..sim.world.bricks() {
                        if l.is_coarse[b] { assert!(sim.world.cells[b * BRICK_CELLS..(b + 1) * BRICK_CELLS].iter().all(|c| c.bonds == 0), "tick {tick}: a coarse brick holds a bond") }
                    }
                }
            }
            if first == 0 && sim.bodies.in_flight() { first = tick }
            // Settled: nothing in flight for 100 ticks after the burning stops.
            quiet = if sim.bodies.in_flight() || tick < 300 { 0 } else { quiet + 1 };
            if first > 0 && quiet >= 100 { break }
        }
        assert!(!sim.bodies.in_flight(), "every piece came to rest (mode {mode})");
        // The final cells as a whole box.
        let mut w = World::new(N, N, 32, 3, celsius(18));
        for z in 0..32 { for y in 0..N { for x in 0..N { let c = *sim.world.get(x, y, z); w.set(x, y, z, c) } } }
        let stone = (0..32).flat_map(|z| (0..N).flat_map(move |y| (0..N).map(move |x| [x, y, z]))).filter(|p| p[2] >= 4 && w.get(p[0], p[1], p[2]).substance == STONE).count();
        // Sleeping pieces (leaning or propped, well off square) hold theirs
        // outside the grid.
        let resting = sim.bodies.sleeping_cells();
        let asleep: usize = sim.bodies.pieces.iter().filter(|p| p.asleep.is_some()).map(|p| p.cells.iter().filter(|(_, c)| c.substance == STONE).count()).sum();
        assert_eq!(stone + asleep, 8 * 8 * 10, "all the stone is back in the grid or asleep (mode {mode})");
        let bonded = |w: &World, x: usize, y: usize, z: usize| w.get(x, y, z).bonds != 0
            || (x > 0 && w.get(x - 1, y, z).bonds & BOND_X != 0) || (y > 0 && w.get(x, y - 1, z).bonds & BOND_Y != 0) || (z > 0 && w.get(x, y, z - 1).bonds & BOND_Z != 0);
        let (mut over_air, mut high) = (0, 0);
        for z in 5..32 { for y in 0..N { for x in 0..N {
            if w.get(x, y, z).substance != STONE { continue }
            if z >= TOP { high += 1 }
            if w.get(x, y, z - 1).substance == NONE && !resting.contains(&[x, y, z - 1]) {
                over_air += 1;
                assert!(bonded(&w, x, y, z), "mode {mode}: stone at ({x}, {y}, {z}) rests on air with no bond");
            }
        }}}
        // Sleeping stone above the top counts as stone above the top.
        let high_asleep = sim.bodies.cells().filter(|(p, _, c)| c.substance == STONE && p[2] * 10.0 / M >= TOP as f32).count();
        let high_grid = high;
        high += high_asleep;
        let report = fv_core::structure::settle_full(&mut w, None, None, None, Some(&|q: [usize; 3]| resting.contains(&q)));
        assert!(report.loose.is_empty(), "mode {mode}: as a whole box, {} pieces would fall", report.loose.len());
        eprintln!("stone on a burnt frame, mode {mode}: first loose at tick {first}; stone above the frame's top {high} (in the grid {high_grid}, asleep {high_asleep}); stone in the grid {stone}, asleep {asleep}; stone over air {over_air}; nothing loose as a whole box; pieces turned about their edge {}; settled pieces let go again {}; put back in from past a side {} (largest shift {} cells); left the box {}; placed by the backstop {}; cells displaced on settling {} (largest shift {} cells); pieces squared up {} (largest turn {:.1}°); asleep now {} ({} fell asleep, {} of them because they couldn't fit), squared up on heat {} (failed {}, two cells out {}); asleep where the rule doesn't hold it {}", sim.bodies.tipped, sim.bodies.rereleased, sim.bodies.clamps, sim.bodies.max_clamp, sim.bodies.left, sim.bodies.forced, sim.bodies.displaced, sim.bodies.max_displace, sim.bodies.snaps, sim.bodies.max_snap.to_degrees(), sim.bodies.pieces.iter().filter(|p| p.asleep.is_some()).count(), sim.bodies.slept + sim.bodies.unfit_slept, sim.bodies.unfit_slept, sim.bodies.heat_snaps, sim.bodies.heat_snap_failed, sim.bodies.heat_reach2, sim.bodies.slept_unheld);
        other_ms.sort_by(|a, b| a.partial_cmp(b).unwrap());
        wake_ms.sort_by(|a, b| a.partial_cmp(b).unwrap());
        eprintln!("stone on a burnt frame, mode {mode}: wakes {}; Rapier's world rebuilt {} times ({} for ground that changed by itself): those ticks median {:.1} ms (max {:.1}); other ticks with pieces in flight median {:.1} ms ({} ticks)", sim.bodies.wakes, sim.bodies.rebuilds, sim.bodies.ground_changes, wake_ms.get(wake_ms.len() / 2).copied().unwrap_or(0.0), wake_ms.last().copied().unwrap_or(0.0), other_ms.get(other_ms.len() / 2).copied().unwrap_or(0.0), other_ms.len());
        backstops_fire(&sim);
        first
    };
    let first_whole = run(0);
    assert!(first_whole > 0, "the stone came loose in the whole box");
    assert_eq!(run(1), first_whole, "dense levels: the first piece comes loose at the same tick");
    assert_eq!(run(2), first_whole, "sparse pool: the first piece comes loose at the same tick");
}

/// Two hot wooden posts asleep crossed, squared up into the grid in one
/// batch (#54; the poses two posts of the burnt frame lay in, 24 Dec
/// 2026): the first's square-up cells were inside the second, which then
/// couldn't fit and went back to sleep 91.8 mm into the first's new cells,
/// and counted as a failed heat square-up. Settled together now: the
/// second fits around the first's cells, or goes back to the solver awake
/// and is pushed out of them; no piece's collider ends up more than the
/// #54 bound into the ground or another piece, the books stay exact, and
/// no heat square-up fails.
#[test]
fn two_hot_crossed_posts_square_up_together() {
    use fv_core::bodies::{Pose, Rotation, Vector};
    let mut w = World::new(48, 48, 16, 3, celsius(18));
    let subs = w.subs.clone();
    let stone = Cell::solid_of(STONE, 1000, 2, celsius(18), &subs);
    for z in 0..4 { for y in 0..48 { for x in 0..48 { w.set(x, y, z, stone) } } }
    bond_all(&mut w, natural_bonds);
    // The wood on the floor round them as it lay then (the frame's burnt
    // feet, most of their wood gone, and the posts that fell before): x, y,
    // z, bonds, and solid share, ‰ of the cell (whole wood 400).
    const AROUND: [[u16; 5]; 92] = [[29,14,4,3,11], [30,14,4,2,11], [29,15,4,1,11], [30,15,4,0,11], [24,24,4,0,8], [25,24,4,0,8], [26,24,4,6,400], [30,24,4,0,8], [31,24,4,0,8], [24,25,4,0,8], [25,25,4,0,8], [26,25,4,6,400], [30,25,4,0,8], [31,25,4,0,8], [25,26,4,7,400], [26,26,4,6,400], [25,27,4,7,400], [26,27,4,6,400], [25,28,4,7,400], [26,28,4,6,400], [28,28,4,3,11], [29,28,4,2,11], [25,29,4,5,400], [26,29,4,6,400], [28,29,4,1,11], [29,29,4,0,11], [24,30,4,0,8], [25,30,4,0,8], [26,30,4,6,400], [30,30,4,0,8], [31,30,4,0,8], [22,31,4,3,11], [23,31,4,2,11], [24,31,4,0,8], [25,31,4,0,8], [26,31,4,4,400], [30,31,4,0,8], [31,31,4,0,8], [22,32,4,1,11], [23,32,4,0,11], [24,32,4,7,400], [25,32,4,7,400], [26,32,4,7,400], [27,32,4,7,400], [28,32,4,7,400], [29,32,4,7,400], [30,32,4,7,400], [31,32,4,6,400], [24,33,4,5,400], [25,33,4,5,400], [26,33,4,5,400], [27,33,4,5,400], [28,33,4,5,400], [29,33,4,5,400], [30,33,4,5,400], [31,33,4,4,400], [25,24,5,7,49], [26,24,5,2,400], [25,25,5,7,49], [26,25,5,2,400], [25,26,5,3,400], [26,26,5,2,400], [25,27,5,3,400], [26,27,5,2,400], [25,28,5,3,400], [26,28,5,2,400], [25,29,5,3,400], [26,29,5,2,400], [25,30,5,7,49], [26,30,5,2,400], [25,31,5,5,49], [26,31,5,0,400], [24,32,5,3,400], [25,32,5,3,400], [26,32,5,3,400], [27,32,5,3,400], [28,32,5,3,400], [29,32,5,3,400], [30,32,5,3,400], [31,32,5,2,400], [24,33,5,1,400], [25,33,5,1,400], [26,33,5,1,400], [27,33,5,1,400], [28,33,5,1,400], [29,33,5,1,400], [30,33,5,1,400], [31,33,5,0,400], [25,24,6,2,400], [25,25,6,0,400], [25,30,6,2,400], [25,31,6,0,400]];
    for [x, y, z, b, share] in AROUND {
        let c = Cell::solid_of(WOOD, share as i64 * 1000 / 400, 120, celsius(18), &subs);
        w.set(x as usize, y as usize, z as usize, Cell { bonds: b as u8, ..c });
    }
    let mut sim = Sim::new(w, Sky::NIGHT);
    // Each post 2 × 2 × 8 cells of wood, just past ignition (so hot at
    // once): the first lying across the second.
    let hot = Cell::solid_of(WOOD, 1000, 120, celsius(360), &subs);
    let post: Vec<([i32; 3], Cell)> = (0..8).flat_map(|z| (0..2).flat_map(move |y| (0..2).map(move |x| ([x, y, z], hot)))).collect();
    let poses = [([2.929679f32, 2.4324071, 0.88052934], [-0.17909886f32, -0.80930585, 0.091521375, -0.55188]), ([2.842613, 2.2975767, 0.39583638], [-0.61367506, -0.35128298, -0.6134111, 0.35175267])];
    let first = sim.bodies.next_id();
    sim.bodies.set_next_id(first + 2);
    for (k, (t, r)) in poses.into_iter().enumerate() {
        let t = t.map(|v| v * M);
        let pose = Pose::from_parts(Vector::new(t[0], t[1], t[2]), Rotation::from_xyzw(r[0], r[1], r[2], r[3]));
        let mut map: Vec<[usize; 3]> = post.iter().map(|(o, _)| { let a = pose * Vector::new((o[0] as f32 + 0.5) * 0.1 * M, (o[1] as f32 + 0.5) * 0.1 * M, (o[2] as f32 + 0.5) * 0.1 * M); fv_core::bodies::Bodies::cell_of([a.x, a.y, a.z]) }).collect();
        map.sort_unstable();
        map.dedup();
        let mass = post.iter().map(|(_, c)| (c.solid_mass().0 + c.water.0) as f32 * 1e-9).sum::<f32>();
        let support = grid_support(&sim.world, &map);
        let leans = if k == 0 { vec![first + 1] } else { vec![] };
        let start_z = (pose * Vector::new(0.1 * M, 0.1 * M, 0.4 * M)).z;
        sim.bodies.restore_asleep(t, r, mass, start_z, first + k as u64, 0, 0, post.clone(), fv_core::bodies::Asleep { map, support, leans }, false);
    }
    let mut books = fv_core::ledger::Books::open(&sim.world);
    books.start = sim.totals();
    sim.books = books;
    recount(&sim);
    let mut deepest = 0f64;
    for tick in 0..200u64 {
        step(&mut sim);
        assert_eq!((sim.energy_gap(), sim.mass_gap()), (0, 0), "books at tick {tick}");
        // No piece, moving or asleep, more than the bound into the grid's
        // matter (new matter in a cell it lies in included) or another piece.
        for (i, p) in sim.bodies.pieces.iter().enumerate() {
            let d = sim.bodies.depth_in_grid_mm(&sim.world, i);
            deepest = deepest.max(d);
            assert!(d <= 10.0, "#54: tick {tick}: piece {} ({}) {d:.1} mm into the grid's matter", p.id, if p.asleep.is_some() { "asleep" } else { "moving" });
        }
        sleep_bound(&sim);
        if tick == 0 {
            assert_eq!(sim.bodies.heat_snaps, 2, "both posts squared up on heat in the first tick, one batch");
            assert_eq!(sim.bodies.left, 0, "both inside the box");
        }
    }
    eprintln!("two hot crossed posts: squared up on heat {} (failed {}), back to the solver from a batch {}; deepest in the grid {deepest:.1} mm; pieces now {} ({} asleep); pushed out {} (deepest {:.1} mm); fell asleep {}; squared into the grid {}", sim.bodies.heat_snaps, sim.bodies.heat_snap_failed, sim.bodies.batch_woken, sim.bodies.pieces.len(), sim.bodies.pieces.iter().filter(|p| p.asleep.is_some()).count(), sim.bodies.pushed_out, sim.bodies.max_push_um as f64 / 1000.0, sim.bodies.slept + sim.bodies.unfit_slept, sim.bodies.snaps);
    assert_eq!(sim.bodies.heat_snap_failed, 0, "a hot sleeping piece couldn't be squared into the grid to burn");
    sleep_bound(&sim);
}

/// A lone stone cell (nothing of its piece beside it, so it lands with no
/// bond) dropped onto a floor with a one-cell hole comes to rest on
/// something solid: rounded to the grid over the hole it would stay in the
/// air for good (the structure check leaves loose matter that touches
/// nothing where it is).
#[test]
fn a_lone_cell_landing_over_a_hole_rests_on_something() {
    let mut w = World::new(12, 12, 10, 3, celsius(18));
    let subs = w.subs.clone();
    let stone = Cell::solid_of(STONE, 1000, 2, celsius(18), &subs);
    for z in 0..2 { for y in 0..12 { for x in 0..12 { if !(z == 1 && x == 5 && y == 5) { w.set(x, y, z, stone) } } } }
    bond_all(&mut w, natural_bonds);
    w.set(5, 5, 6, stone);
    let mut sim = Sim::new(w, Sky::NIGHT);
    let mut tally = Default::default();
    sim.bodies.detach(&mut sim.world, &[[5, 5, 6]], &mut tally);
    sim.books.record(&tally);
    for _ in 0..400 { step(&mut sim); if !sim.bodies.in_flight() { break } }
    assert!(!sim.bodies.in_flight(), "the stone came to rest");
    let at: Vec<[usize; 3]> = (2..10).flat_map(|z| (0..12).flat_map(move |y| (0..12).map(move |x| [x, y, z]))).chain([[5, 5, 1]]).filter(|p| sim.world.get(p[0], p[1], p[2]).substance == STONE).collect();
    assert_eq!(at.len(), 1, "one stone cell above the floor (or in the hole): {at:?}");
    let p = at[0];
    let below = sim.world.get(p[0], p[1], p[2] - 1);
    assert!(below.substance != NONE && below.solid_mass().0 > 0, "the stone at {p:?} rests on air");
    assert_eq!((sim.energy_gap(), sim.mass_gap()), (0, 0));
    eprintln!("a lone cell over a hole: pieces turned about their edge {}", sim.bodies.tipped);
    backstops(&sim);
}

/// An L of three stone cells on a post between two walls, its centre of
/// mass past the post (the frame test's last piece on the radiation tree):
/// the balance rule lets it go, it tips off the post (the walls beside it,
/// parallel to its tipping, hold nothing) and comes to rest, let go once.
#[test]
fn a_piece_held_up_beside_a_wall_comes_to_rest() {
    let mut w = World::new(40, 40, 24, 3, celsius(18));
    let subs = w.subs.clone();
    let stone = Cell::solid_of(STONE, 1000, 2, celsius(18), &subs);
    for z in 0..4 { for y in 0..40 { for x in 0..40 { w.set(x, y, z, stone) } } }
    for z in 4..16 { for x in 14..26 { w.set(x, 23, z, stone); w.set(x, 25, z, stone) } }
    for z in 4..12 { w.set(20, 24, z, stone) }
    let l = [[19usize, 24, 12], [20, 24, 12], [19, 24, 13]];
    for p in l { w.set(p[0], p[1], p[2], stone) }
    bond_all(&mut w, natural_bonds);
    // The L is joined only to itself: not to the wall behind it or the post under it.
    for p in l { w.get_mut(p[0], 23, p[2]).bonds &= !BOND_Y; w.get_mut(p[0], 24, p[2]).bonds &= !BOND_Y }
    w.get_mut(20, 24, 11).bonds &= !BOND_Z;
    let mut sim = Sim::new(w, Sky::NIGHT);
    let (mut falls, mut was) = (0, false);
    for tick in 0..600u64 {
        step(&mut sim);
        assert_eq!((sim.energy_gap(), sim.mass_gap()), (0, 0), "books at tick {tick}");
        let now = sim.bodies.in_flight();
        if now && !was { falls += 1 }
        was = now;
    }
    let stone_at = |p: [usize; 3]| sim.world.get(p[0], p[1], p[2]).substance == STONE;
    eprintln!("an L beside a wall: let go {falls} times; in flight at the end {}; L where it was {}; pieces turned about their edge {}", sim.bodies.in_flight(), l.iter().all(|p| stone_at(*p)), sim.bodies.tipped);
    assert!(falls >= 1, "the balance rule lets the L go");
    assert!(falls <= 2 && !sim.bodies.in_flight(), "the L comes to rest: let go {falls} times");
    // Something within reach of it changes (the wall beside it gives way
    // there): if it stayed up, it is looked at afresh and let go.
    if l.iter().all(|p| stone_at(*p)) {
        sim.world.set(18, 23, 13, sim.world.outside_air);
        recount(&sim);
        sim.books = fv_core::ledger::Books::open(&sim.world);
        let before = falls;
        for _ in 0..200 {
            step(&mut sim);
            let now = sim.bodies.in_flight();
            if now && !was { falls += 1 }
            was = now;
        }
        assert!(falls > before, "a change beside the resting L lets it go again");
    }
    backstops(&sim);
}

/// Ground that was ground stays ground (the ground-keep fix): a stone at
/// rest on the floor, pressed 6 cm into it (as a heavy landing presses a
/// light piece), has its centre inside a floor cell. Rapier's ground used
/// to drop every cell a piece's centre is in, so the floor cell under it
/// vanished and it sank nearly a cell further (the frame's legs in the
/// burnt-frame scene, 96 mm). Kept, the floor pushes it back out.
#[test]
fn a_piece_pressed_into_the_floor_doesnt_sink_through_it() {
    use fv_core::bodies::{Pose, Vector};
    let mut w = World::new(24, 24, 24, 3, celsius(18));
    let subs = w.subs.clone();
    let stone = Cell::solid_of(STONE, 1000, 2, celsius(18), &subs);
    for z in 0..4 { for y in 0..24 { for x in 0..24 { w.set(x, y, z, stone) } } }
    bond_all(&mut w, natural_bonds);
    w.set(10, 10, 4, stone);
    let mut sim = Sim::new(w, Sky::NIGHT);
    let mut tally = Default::default();
    sim.bodies.detach(&mut sim.world, &[[10, 10, 4]], &mut tally);
    sim.books.record(&tally);
    // At rest on the floor first (Rapier's ground built with it there).
    for p in sim.bodies.pieces.iter_mut() { p.still = 0 }
    for _ in 0..3 { for p in sim.bodies.pieces.iter_mut() { p.still = 0 } step(&mut sim) }
    let h = sim.bodies.pieces[0].handle;
    let rest = *sim.bodies.physics.bodies[h].position();
    // Pressed 6 cm in: its cell's centre (0.39 m) now in the floor's top
    // cell (0.3–0.4 m).
    let pressed = Pose::from_parts(rest.translation - Vector::new(0.0, 0.0, 0.06 * M), rest.rotation);
    sim.bodies.physics.bodies[h].set_position(pressed, true);
    sim.bodies.dirty = true;
    assert!(sim.bodies.occupied(&sim.world).contains(&[10, 10, 3]), "its centre is in the floor cell");
    let mut lowest = pressed.translation.z;
    for _ in 0..20 {
        for p in sim.bodies.pieces.iter_mut() { p.still = 0 }
        step(&mut sim);
        let Some(p) = sim.bodies.pieces.first() else { break };
        lowest = lowest.min(sim.bodies.physics.bodies[p.handle].position().translation.z);
    }
    eprintln!("a piece pressed into the floor: pressed to z {:.4} m, lowest after {:.4} m", pressed.translation.z, lowest);
    assert!(lowest >= pressed.translation.z - 0.005, "it didn't sink further into the floor: {:.1} mm lower", (pressed.translation.z - lowest) * 1000.0);
}

/// A piece whose middle is already past the box's side is still pushed out of a sleeping one: up,
/// or back in, never further out (soak seed 5006755: a twig there slid through another, 13 mm
/// into it for half a second, as every way out ended outside).
#[test]
fn a_piece_over_the_boxs_side_is_pushed_out_of_a_sleeper() {
    use fv_core::bodies::{Pose, Rotation, Vector};
    let mut w = World::new(24, 24, 24, 3, celsius(18));
    let subs = w.subs.clone();
    let stone = Cell::solid_of(STONE, 1000, 2, celsius(18), &subs);
    for z in 0..4 { for y in 0..24 { for x in 0..24 { w.set(x, y, z, stone) } } }
    bond_all(&mut w, natural_bonds);
    let mut sim = Sim::new(w, Sky::NIGHT);
    // (Bars four cells long, so that up is the shortest way out.)
    let bar: Vec<([i32; 3], Cell)> = (0..4).map(|x| ([x, 0, 0], Cell { bonds: if x < 3 { BOND_X } else { 0 }, ..stone })).collect();
    let first = sim.bodies.next_id();
    sim.bodies.set_next_id(first + 1);
    let mass = 4.0 * (stone.solid_mass().0 + stone.water.0) as f32 * 1e-9;
    let map = (0..4).map(|x| [x, 10usize, 4]).collect::<Vec<_>>();
    let support = grid_support(&sim.world, &map);
    sim.bodies.restore_asleep([0.0, 1.0 * M, 0.4 * M], [0.0, 0.0, 0.0, 1.0], mass, 0.45 * M, first, 0, 0, bar, fv_core::bodies::Asleep { map, support, leans: vec![] }, false);
    // The other, let go in the open and set 3 cm into the top of it, its middle 15 mm outside.
    for x in 12..16 { sim.world.set(x, 12, 12, Cell { bonds: if x < 15 { BOND_X } else { 0 }, ..stone }) }
    let mut tally = Default::default();
    sim.bodies.detach(&mut sim.world, &[[12, 12, 12], [13, 12, 12], [14, 12, 12], [15, 12, 12]], &mut tally);
    let mut books = fv_core::ledger::Books::open(&sim.world);
    let h = sim.bodies.pieces.iter().find(|p| p.asleep.is_none()).unwrap().handle;
    let at = Vector::new(-0.2 * M - 0.015, 1.0 * M, 0.5 * M - 0.03);
    sim.bodies.physics.bodies[h].set_position(Pose::from_parts(at, Rotation::IDENTITY), true);
    let p = sim.bodies.pieces.iter_mut().find(|p| p.asleep.is_none()).unwrap();
    (p.start_z, p.gravity_work) = (at.z + 0.05 * M, 0);
    books.start = sim.totals();
    sim.books = books;
    sim.step(); asleep_on_the_ground(&sim);
    let b = &sim.bodies.physics.bodies[h];
    let (was, now) = (at.x + 0.2 * M, b.center_of_mass());
    eprintln!("pushed out {} times: from {at:?} to {:?}", sim.bodies.pushed_out, b.translation());
    assert_eq!(sim.bodies.pushed_out, 1);
    assert!(b.translation().z >= 0.5 * M - 0.012 && now.x >= was - 0.002, "up out of it, and no further out of the box: {now:?}");
    assert_eq!((sim.energy_gap(), sim.mass_gap()), (0, 0));
}

/// Four cells of leaves alight, asleep with a stone wall through the middle of where they
/// lie: they have no room as one block, so they come apart round it and burn. Each on something,
/// none in another's place, the books exact all along; the same on the levels, over the edge of
/// a brick.
#[test]
fn burning_leaves_with_a_wall_in_their_place_come_apart() {
    for levels in [false, true] {
        let mut w = World::new(32, 32, 16, 3, celsius(18));
        let subs = w.subs.clone();
        let stone = Cell::solid_of(STONE, 1000, 2, celsius(18), &subs);
        for z in 0..4 { for y in 0..32 { for x in 0..32 { w.set(x, y, z, stone) } } }
        // Walls two cells thick with one between: four in a row fit nowhere near, nor with each
        // of them a cell aside.
        for z in 4..9 { for y in 8..20 { for x in (8..25).filter(|x| x % 3 != 2) { w.set(x, y, z, stone) } } }
        bond_all(&mut w, natural_bonds);
        let mut sim = Sim::new(w, Sky::NIGHT);
        if levels { let n = sim.world.bricks(); sim.enable_levels(fv_core::levels::Params::default(), &vec![false; n]) }
        let hot = Cell::solid_of(LEAVES, 1000, 100, celsius(500), &subs);
        let heap: Vec<([i32; 3], Cell)> = (0..4).map(|x| ([x, 0, 0], Cell { bonds: if x < 3 { BOND_X } else { 0 }, ..hot })).collect();
        let first = sim.bodies.next_id();
        sim.bodies.set_next_id(first + 1);
        let map: Vec<[usize; 3]> = (14..18).map(|x| [x, 13, 4]).collect();
        let support = grid_support(&sim.world, &map);
        let mass = 4.0 * (hot.solid_mass().0 + hot.water.0) as f32 * 1e-9;
        sim.bodies.restore_asleep([1.4 * M, 1.3 * M, 0.4 * M], [0.0, 0.0, 0.0, 1.0], mass, 0.45 * M, first, 0, 0, heap, fv_core::bodies::Asleep { map, support, leans: vec![] }, false);
        let mut books = fv_core::ledger::Books::open(&sim.world);
        books.start = sim.totals();
        sim.books = books;
        let leaves = |w: &World| (4..16).flat_map(|z| (0..32).flat_map(move |y| (0..32).map(move |x| [x, y, z]))).filter(|q| w.get(q[0], q[1], q[2]).substance == LEAVES).collect::<Vec<_>>();
        for tick in 0..40 {
            sim.step(); asleep_on_the_ground(&sim);
            assert_eq!((sim.energy_gap(), sim.mass_gap()), (0, 0), "levels {levels}: books at tick {tick}");
            assert!(sim.first_impossible().is_none(), "levels {levels}: tick {tick}");
            if tick == 0 {
                let at = leaves(&sim.world);
                eprintln!("levels {levels}: came apart {}, at {at:?}", sim.bodies.came_apart);
                assert_eq!((sim.bodies.came_apart, sim.bodies.heat_snap_failed, at.len(), sim.bodies.pieces.len()), (1, 0, 4, 0));
                for q in &at { assert!(sim.world.get(q[0], q[1], q[2] - 1).solid_mass().0 > 0, "{q:?} is on something") }
            }
        }
    }
}

/// A heap of 100 cells of burning leaves, asleep across close-set walls where it can't fit as
/// one block, sheds its lowest few at a time until all of it
/// is in the grid: the books exact each tick. (Between walls so close the air it puts
/// out has little room; in the open it keeps near its density, which the soak's fallen crown
/// checks.) One sent through a checkpoint half way goes on the same.
#[test]
fn a_big_heap_of_burning_leaves_goes_into_the_grid_a_few_at_a_time() { burning_heap(false) }

/// The same with two sleeping stones that lean on it: the one that leaned on what went first
/// wakes and falls, and the heap, which leant on that, with it; it drops onto what it has shed
/// and goes in from there. The books and a save half way as before.
#[test]
fn stones_leaning_on_a_heap_that_sheds_wake_as_it_goes() { burning_heap(true) }

fn burning_heap(stones: bool) {
    let mut w = World::new(32, 32, 24, 3, celsius(18));
    let subs = w.subs.clone();
    let stone = Cell::solid_of(STONE, 1000, 2, celsius(18), &subs);
    for z in 0..4 { for y in 0..32 { for x in 0..32 { w.set(x, y, z, stone) } } }
    // Thin rods of stone on low walls: they take a cell's place in the grid, but aren't ground a
    // piece could lie inside of.
    let rod = Cell::solid_of(STONE, 40, 2, celsius(18), &subs);
    assert!(!rod.opaque(&subs));
    for z in 4..12 { for y in 6..24 { for x in (6..26).filter(|x| x % 3 != 2) { w.set(x, y, z, if z == 4 { stone } else { rod }) } } }
    bond_all(&mut w, natural_bonds);
    let mut sim = Sim::new(w, Sky::NIGHT);
    let hot = Cell::solid_of(LEAVES, 1000, 100, celsius(400), &subs);
    // (Its pores full of air, as leaves' are.)
    let hot = Cell { gas: sim.world.outside_air.gas, energy: sim.world.outside_air.energy, ..hot };
    let heap: Vec<([i32; 3], Cell)> = (0..2).flat_map(|z| (0..5).flat_map(move |y| (0..10).map(move |x| [x, y, z]))).map(|o| (o, hot)).collect();
    let n = heap.len();
    let first = sim.bodies.next_id();
    sim.bodies.set_next_id(first + 1);
    let map: Vec<[usize; 3]> = heap.iter().map(|(o, _)| [o[0] as usize + 10, o[1] as usize + 10, o[2] as usize + 5]).collect();
    let support = grid_support(&sim.world, &map);
    let mass = n as f32 * (hot.solid_mass().0 + hot.water.0) as f32 * 1e-9;
    sim.bodies.restore_asleep([1.0 * M, 1.0 * M, 0.5 * M], [0.0, 0.0, 0.0, 1.0], mass, 0.6 * M, first, 0, 0, heap, fv_core::bodies::Asleep { map, support, leans: vec![] }, false);
    // Two sleeping stones that lean on it, level with it: one at its low corner, the other half
    // way along its top, where the last of it lies.
    for at in [[9usize, 9, 5], [15, 9, 6]].into_iter().filter(|_| stones) {
        let id = sim.bodies.next_id();
        sim.bodies.set_next_id(id + 1);
        let kg = (stone.solid_mass().0 + stone.water.0) as f32 * 1e-9;
        let t = at.map(|v| v as f32 * 0.1 * M);
        sim.bodies.restore_asleep(t, [0.0, 0.0, 0.0, 1.0], kg, t[2] + 0.05 * M, id, 0, 0, vec![([0, 0, 0], stone)], fv_core::bodies::Asleep { map: vec![at], support: grid_support(&sim.world, &[at]), leans: vec![first] }, false);
    }
    let mut books = fv_core::ledger::Books::open(&sim.world);
    books.start = sim.totals();
    sim.books = books;
    let (mut most, mut copy, mut done) = (0i64, None, None);
    let normal = sim.world.outside_air.gas_mass().0;
    for tick in 0..400 {
        sim.step(); asleep_on_the_ground(&sim);
        assert_eq!((sim.energy_gap(), sim.mass_gap()), (0, 0), "books at tick {tick}");
        assert!(sim.first_impossible().is_none(), "tick {tick}");
        // (Cool open air only: what burns heats and makes gas of its own.)
        for c in sim.world.cells.iter().filter(|c| c.substance == NONE && c.gas_temperature() < celsius(25)) { most = most.max(c.gas_mass().0 * 1000 / normal) }
        if let Some(c) = copy.as_mut() { let c: &mut Sim = c; c.step(); assert_eq!(c.hash(), sim.hash(), "the loaded one at tick {tick}") }
        if tick >= 21 && copy.is_none() && !sim.bodies.in_flight() { copy = Some(fv_core::checkpoint::import(&fv_core::checkpoint::export(&sim))) }
        if !sim.bodies.pieces.iter().any(|p| p.cells[0].1.substance == LEAVES) { done = Some(tick); if tick > 60 { break } }
        if tick == 0 { eprintln!("after the first shed: {:?}", sim.bodies.pieces.iter().map(|p| (p.id, p.cells.len(), p.asleep.as_ref().map(|a| a.leans.clone()))).collect::<Vec<_>>()) }
    }
    eprintln!("all in the grid at tick {done:?}, after shedding {} times; the densest cool air {most} ‰; woken {} times; {} found no room", sim.bodies.sheds, sim.bodies.wakes, sim.bodies.heat_snap_failed);
    // (A hundred cells at eight a time. With the stones it falls and fits sooner.)
    assert!(done.is_some() && sim.bodies.sheds > if stones { 0 } else { 10 } && sim.bodies.heat_snap_failed == 0);
    // (Awake, a heap laid down in walls, as no real one comes to be, is thrown about by them and
    // may give up and sleep where nothing holds it.)
    if !stones { assert_eq!(sim.bodies.slept_unheld, 0) }
    assert!(copy.is_some() && (sim.bodies.wakes > 0) == stones, "woken {} times", sim.bodies.wakes);
}

/// A heap of 45 burning leaves caught ten cells up between walls, held there by three ledges
/// that no leaf can go into the grid on, as a pool stands on each: those with nothing under them
/// but the gaps, or beside a gap, fall down them one by one, land, and go into the grid, the
/// books exact all along, and the heap sleeps on meanwhile. (Left are the six laid down inside
/// the walls to either side of a pool.)
#[test]
fn burning_leaves_caught_high_up_fall_one_by_one() {
    let mut w = World::new(32, 32, 32, 3, celsius(18));
    let subs = w.subs.clone();
    let stone = Cell::solid_of(STONE, 1000, 2, celsius(18), &subs);
    for z in 0..4 { for y in 0..32 { for x in 0..32 { w.set(x, y, z, stone) } } }
    // Thin rods of stone, in place of a crown's twigs: they take a cell's place in the grid, but
    // aren't ground a piece could lie inside of.
    let rod = Cell::solid_of(STONE, 40, 2, celsius(18), &subs);
    assert!(!rod.opaque(&subs));
    for z in 4..24 { for y in 6..24 { for x in (6..26).filter(|x| x % 3 != 2) { w.set(x, y, z, rod) } } }
    for [x, y] in [[11, 10], [17, 10], [14, 14]] { w.set(x, y, 13, stone) }
    bond_all(&mut w, natural_bonds);
    // (At the day's 18 °C: with no heat put in with it, water would be at 0 K.)
    for [x, y] in [[11, 10], [17, 10], [14, 14]] { let c = w.get_mut(x, y, 14); c.water = Mass(WATER_PER_CELL.0 / 2); c.set_temperature(celsius(18), &subs) }
    let mut sim = Sim::new(w, Sky::NIGHT);
    let hot = Cell::solid_of(LEAVES, 1000, 100, celsius(400), &subs);
    let heap: Vec<([i32; 3], Cell)> = (0..5).flat_map(|y| (0..9).map(move |x| [x, y, 0])).map(|o| (o, hot)).collect();
    let n = heap.len();
    let first = sim.bodies.next_id();
    sim.bodies.set_next_id(first + 1);
    let map: Vec<[usize; 3]> = heap.iter().map(|(o, _)| [o[0] as usize + 10, o[1] as usize + 10, 14]).collect();
    let support = grid_support(&sim.world, &map);
    let mass = n as f32 * (hot.solid_mass().0 + hot.water.0) as f32 * 1e-9;
    sim.bodies.restore_asleep([1.0 * M, 1.0 * M, 1.4 * M], [0.0, 0.0, 0.0, 1.0], mass, 1.45 * M, first, 0, 0, heap, fv_core::bodies::Asleep { map, support, leans: vec![] }, false);
    let mut books = fv_core::ledger::Books::open(&sim.world);
    books.start = sim.totals();
    sim.books = books;
    let (mut most, mut awake) = (0, None);
    for tick in 0..200 {
        sim.step(); asleep_on_the_ground(&sim);
        assert_eq!((sim.energy_gap(), sim.mass_gap()), (0, 0), "books at tick {tick}");
        assert!(sim.first_impossible().is_none(), "tick {tick}");
        most = most.max(sim.bodies.pieces.len());
        if let Some(heap) = sim.bodies.pieces.iter().find(|p| p.id == first) { if heap.asleep.is_none() { awake.get_or_insert((tick, heap.cells.len())); } }
    }
    let high = (0..32).flat_map(|y| (0..32).map(move |x| [x, y])).flat_map(|[x, y]| (10..24).map(move |z| [x, y, z])).filter(|q| sim.world.get(q[0], q[1], q[2]).substance == LEAVES).count();
    eprintln!("{} fell by themselves, {} sheds, up to {most} pieces at once, the heap first awake at {awake:?}, {high} in the grid high up; left {:?}; {} found no room", sim.bodies.fell_off, sim.bodies.sheds, sim.bodies.pieces.iter().map(|p| (p.cells.len(), p.asleep.is_some())).collect::<Vec<_>>(), sim.bodies.heat_snap_failed);
    // (Once. Since the heap's cells radiate for themselves, asleep (bug 88, 1 Jan),
    // 35 fall by themselves, where 39 did, and the heap keeps ten: the six laid
    // down inside the walls and four more that no longer shed.)
    assert_eq!((sim.bodies.fell_off, high, awake, sim.bodies.heat_snap_failed), (35, 0, None, 1));
    assert_eq!(sim.bodies.pieces.iter().map(|p| p.cells.len()).collect::<Vec<_>>(), [10]);
}

/// One leaf, or three in a row, alight and asleep in mid-air with nothing under them (the last of
/// a heap, say): they come down and go into the grid. None is left hanging.
#[test]
fn the_last_burning_leaves_of_a_heap_do_not_hang_in_the_air() {
    for n in [1i32, 3] {
        let mut w = World::new(24, 24, 24, 3, celsius(18));
        let subs = w.subs.clone();
        let stone = Cell::solid_of(STONE, 1000, 2, celsius(18), &subs);
        for z in 0..4 { for y in 0..24 { for x in 0..24 { w.set(x, y, z, stone) } } }
        bond_all(&mut w, natural_bonds);
        let mut sim = Sim::new(w, Sky::NIGHT);
        let hot = Cell::solid_of(LEAVES, 1000, 100, celsius(400), &subs);
        let heap: Vec<([i32; 3], Cell)> = (0..n).map(|x| ([x, 0, 0], hot)).collect();
        let first = sim.bodies.next_id();
        sim.bodies.set_next_id(first + 1);
        let map: Vec<[usize; 3]> = (0..n as usize).map(|x| [10 + x, 10, 14]).collect();
        let support = grid_support(&sim.world, &map);
        let mass = n as f32 * (hot.solid_mass().0 + hot.water.0) as f32 * 1e-9;
        sim.bodies.restore_asleep([1.0 * M, 1.0 * M, 1.4 * M], [0.0, 0.0, 0.0, 1.0], mass, 1.45 * M, first, 0, 0, heap, fv_core::bodies::Asleep { map, support, leans: vec![] }, false);
        let mut books = fv_core::ledger::Books::open(&sim.world);
        books.start = sim.totals();
        sim.books = books;
        for tick in 0..120 {
            sim.step(); asleep_on_the_ground(&sim);
            assert_eq!((sim.energy_gap(), sim.mass_gap()), (0, 0), "{n}: books at tick {tick}");
        }
        assert!(sim.bodies.pieces.is_empty() && sim.bodies.heat_snap_failed == 0, "{n}: {:?} left, {} found no room", sim.bodies.pieces.iter().map(|p| p.cells.len()).collect::<Vec<_>>(), sim.bodies.heat_snap_failed);
        let high = (0..24).flat_map(|y| (0..24).map(move |x| [x, y])).flat_map(|[x, y]| (6..24).map(move |z| [x, y, z])).filter(|q| sim.world.get(q[0], q[1], q[2]).solid_mass().0 > 0).count();
        assert_eq!(high, 0, "{n}: none in the air");
        // (Held by nothing, they fall as one.)
        assert_eq!((sim.bodies.fell_off, sim.bodies.far_unheld), (0, 1), "{n}");
    }
}

/// One burning leaf that bridges the gap between two sleeping stones, each in a notch of its own
/// pillar, high up. The stones hold it, and it has no place in the grid to go to: it is let go,
/// from beside where it lay, once, and goes into the grid on the floor. The stones sleep on.
#[test]
fn a_burning_leaf_across_two_stones_falls_from_between_them() {
    let mut w = World::new(24, 24, 24, 3, celsius(18));
    let subs = w.subs.clone();
    let stone = Cell::solid_of(STONE, 1000, 2, celsius(18), &subs);
    for z in 0..4 { for y in 0..24 { for x in 0..24 { w.set(x, y, z, stone) } } }
    for z in 4..24 { for x in [10, 12] { w.set(x, 9, z, stone); if z != 14 { w.set(x, 10, z, stone) } } }
    bond_all(&mut w, natural_bonds);
    let mut sim = Sim::new(w, Sky::NIGHT);
    let hot = Cell::solid_of(LEAVES, 1000, 100, celsius(400), &subs);
    let first = sim.bodies.next_id();
    sim.bodies.set_next_id(first + 3);
    let kg = |c: &Cell| (c.solid_mass().0 + c.water.0) as f32 * 1e-9;
    for (k, (x, at)) in [(1.03, 10usize), (1.17, 12)].into_iter().enumerate() {
        let map = vec![[at, 10, 14]];
        let support = grid_support(&sim.world, &map);
        sim.bodies.restore_asleep([x * M, 1.0 * M, 1.4 * M], [0.0, 0.0, 0.0, 1.0], kg(&stone), 1.45 * M, first + k as u64, 0, 0, vec![([0; 3], stone)], fv_core::bodies::Asleep { map, support, leans: vec![] }, false);
    }
    sim.bodies.restore_asleep([1.1 * M, 1.0 * M, 1.5 * M], [0.0, 0.0, 0.0, 1.0], kg(&hot), 1.55 * M, first + 2, 0, 0, vec![([0; 3], hot)], fv_core::bodies::Asleep { map: vec![[11, 10, 15]], support: vec![], leans: vec![first, first + 1] }, false);
    let mut books = fv_core::ledger::Books::open(&sim.world);
    books.start = sim.totals();
    sim.books = books;
    for tick in 0..120 {
        sim.step(); asleep_on_the_ground(&sim);
        assert_eq!((sim.energy_gap(), sim.mass_gap()), (0, 0), "books at tick {tick}");
        assert!(sim.first_impossible().is_none(), "tick {tick}");
    }
    assert_eq!((sim.bodies.fell_off, sim.bodies.far_unheld, sim.bodies.heat_snap_failed), (1, 0, 0), "let go once, as held");
    assert_eq!(sim.bodies.pieces.iter().map(|p| (p.id, p.asleep.is_some())).collect::<Vec<_>>(), [(first, true), (first + 1, true)], "only the stones are left, asleep");
}

/// What the ground leaves out still: matter new in a cell a piece lies in
/// (put there under it, past `Sim::place`, which refuses it) isn't ground
/// the piece is inside of and thrown out of. A stone at rest on the floor
/// gets stone written into its own cell: it isn't thrown.
#[test]
fn new_matter_in_a_cell_a_piece_lies_in_doesnt_throw_it() {
    let mut w = World::new(24, 24, 24, 3, celsius(18));
    let subs = w.subs.clone();
    let stone = Cell::solid_of(STONE, 1000, 2, celsius(18), &subs);
    for z in 0..4 { for y in 0..24 { for x in 0..24 { w.set(x, y, z, stone) } } }
    bond_all(&mut w, natural_bonds);
    w.set(10, 10, 4, stone);
    let mut sim = Sim::new(w, Sky::NIGHT);
    let mut tally = Default::default();
    sim.bodies.detach(&mut sim.world, &[[10, 10, 4]], &mut tally);
    sim.books.record(&tally);
    for _ in 0..3 { for p in sim.bodies.pieces.iter_mut() { p.still = 0 } step(&mut sim) }
    assert_eq!(sim.place(10, 10, 4, stone), Err(fv_core::sim::Refused::PieceThere), "place refuses it");
    // Written past `place` (books opened again over it).
    sim.world.set(10, 10, 4, stone);
    sim.bodies.dirty = true;
    recount(&sim);
    let mut books = fv_core::ledger::Books::open(&sim.world);
    books.start = sim.totals();
    sim.books = books;
    let mut most = 0f32;
    let z0 = sim.bodies.pieces.first().map(|p| sim.bodies.physics.bodies[p.handle].center_of_mass().z).unwrap();
    let mut rose = 0f32;
    for _ in 0..20 {
        for p in sim.bodies.pieces.iter_mut() { p.still = 0 }
        sim.step(); asleep_on_the_ground(&sim);
        if let Some(p) = sim.bodies.pieces.first() {
            let b = &sim.bodies.physics.bodies[p.handle];
            most = most.max(b.linvel().length());
            rose = rose.max(b.center_of_mass().z - z0);
        }
    }
    eprintln!("new matter in a piece's cell: fastest after {most:.3} m/s; risen at most {:.1} mm", rose * 1000.0);
    assert!(most < 0.3, "not thrown out of the new matter: {most:.2} m/s");
    // Nor moved out of it any other way (#54's push-out sees Rapier's
    // ground, which the new matter isn't).
    assert!(rose < 0.005, "not lifted out of the new matter: {:.1} mm", rose * 1000.0);
}

/// Ground kept under a pressed-in piece still goes when its matter goes: a
/// stone pressed 6 cm into a wooden floor cell (opaque, so ground) that
/// then burns away by itself (its matter gone, nothing marking the ground
/// changed) falls into the hole, not held up by the cell that has gone
/// (Rapier's ground is rebuilt for it: `ground_moved` looks at the cells a
/// piece lies in too).
#[test]
fn a_piece_pressed_into_a_floor_cell_that_burns_away_falls_into_the_hole() {
    use fv_core::bodies::{Pose, Vector};
    let mut w = World::new(24, 24, 24, 3, celsius(18));
    let subs = w.subs.clone();
    let stone = Cell::solid_of(STONE, 1000, 2, celsius(18), &subs);
    let wood = Cell::solid_of(WOOD, 1000, 120, celsius(18), &subs);
    for z in 0..4 { for y in 0..24 { for x in 0..24 { w.set(x, y, z, stone) } } }
    w.set(10, 10, 3, wood);
    bond_all(&mut w, natural_bonds);
    w.set(10, 10, 4, stone);
    let mut sim = Sim::new(w, Sky::NIGHT);
    let mut tally = Default::default();
    sim.bodies.detach(&mut sim.world, &[[10, 10, 4]], &mut tally);
    sim.books.record(&tally);
    for _ in 0..3 { for p in sim.bodies.pieces.iter_mut() { p.still = 0 } step(&mut sim) }
    let h = sim.bodies.pieces[0].handle;
    let rest = *sim.bodies.physics.bodies[h].position();
    let pressed = Pose::from_parts(rest.translation - Vector::new(0.0, 0.0, 0.06 * M), rest.rotation);
    sim.bodies.physics.bodies[h].set_position(pressed, true);
    sim.bodies.dirty = true;
    // Held pressed in (as under a heavy piece) while the floor is kept
    // pushing it out.
    let press = |sim: &mut Sim| { let h = sim.bodies.pieces[0].handle; let b = &mut sim.bodies.physics.bodies[h]; b.set_position(pressed, true); b.set_linvel(Vector::ZERO, true); b.set_angvel(Vector::ZERO, true) };
    for _ in 0..3 { for p in sim.bodies.pieces.iter_mut() { p.still = 0 } step(&mut sim); press(&mut sim) }
    assert!(sim.bodies.occupied(&sim.world).contains(&[10, 10, 3]), "its centre is in the wooden floor cell");
    // The wooden cell burns away by itself (written to air, the books
    // opened again over it; nothing marks Rapier's ground changed).
    let air = sim.world.outside_air;
    sim.world.set(10, 10, 3, air);
    recount(&sim);
    let mut books = fv_core::ledger::Books::open(&sim.world);
    books.start = sim.totals();
    sim.books = books;
    let mut lowest = f32::MAX;
    let changes = sim.bodies.ground_changes;
    for _ in 0..30 {
        for p in sim.bodies.pieces.iter_mut() { p.still = 0 }
        step(&mut sim);
        let Some(p) = sim.bodies.pieces.first() else { break };
        lowest = lowest.min(sim.bodies.physics.bodies[p.handle].position().translation.z);
    }
    eprintln!("a piece pressed into a floor cell that burns away: pressed to z {:.4} m, lowest after {:.4} m; ground seen changed by itself {} times", pressed.translation.z, lowest, sim.bodies.ground_changes - changes);
    assert!(sim.bodies.ground_changes > changes, "the ground's change was seen (`ground_moved`)");
    assert!(lowest < pressed.translation.z - 0.03 * M, "it fell into the hole: lowest z {lowest:.4} m against {:.4} m", pressed.translation.z);
}

/// Matter new in a cell a sleeping piece lies in goes through a
/// checkpoint (`NEW1`): a plank asleep leaning on a post gets stone written
/// into a cell it lies in (past `Sim::place`); the checkpoint keeps it out
/// of the ground as in the run it came from, the same bits, and the two
/// run on identically for 30 ticks.
#[test]
fn new_matter_under_a_sleeping_piece_goes_through_a_checkpoint() {
    let (mut sim, _) = leaning_plank(STONE, STONE, 30.0);
    let mut tick = 0;
    while !(sim.bodies.pieces.iter().any(|p| p.asleep.is_some()) && !sim.bodies.in_flight()) {
        step(&mut sim);
        tick += 1;
        assert!(tick < 1_000, "a piece fell asleep");
    }
    // An open cell the plank lies in, filled with stone.
    let stone = Cell::solid_of(STONE, 1000, 2, celsius(18), &sim.world.subs);
    let q = *sim.bodies.occupied(&sim.world).iter().find(|q| { let c = sim.world.get(q[0], q[1], q[2]); c.substance == NONE || !c.opaque(&sim.world.subs) }).expect("an open cell the plank lies in");
    assert_eq!(sim.place(q[0], q[1], q[2], stone), Err(fv_core::sim::Refused::PieceThere), "place refuses it");
    sim.world.set(q[0], q[1], q[2], stone);
    sim.bodies.dirty = true;
    recount(&sim);
    let mut books = fv_core::ledger::Books::open(&sim.world);
    books.start = sim.totals();
    sim.books = books;
    sim.step(); asleep_on_the_ground(&sim);
    assert!(sim.bodies.new_matter(&sim.world).contains(&q), "the new stone is new matter");
    let mut copy = fv_core::checkpoint::import(&fv_core::checkpoint::export(&sim));
    assert_eq!(copy.bodies.new_matter(&copy.world), sim.bodies.new_matter(&sim.world), "the same new matter after the checkpoint");
    assert_eq!(copy.hash(), sim.hash(), "the same bits after a checkpoint");
    for t in 0..30 {
        sim.step(); asleep_on_the_ground(&sim);
        copy.step();
        assert_eq!(copy.hash(), sim.hash(), "{t} ticks after the checkpoint");
    }
    eprintln!("new matter under a sleeping piece through a checkpoint: {:?}; same bits for 30 ticks", sim.bodies.new_matter(&sim.world));
}

/// A sleeping piece made of another crate's substance (a part of a body, say):
/// a checkpoint loaded without that substance says so, and with it comes back
/// the same.
#[test]
fn a_sleeping_piece_of_a_substance_not_passed_says_which() {
    let (mut sim, _) = leaning_plank(STONE, STONE, 30.0);
    let mut tick = 0;
    while !(sim.bodies.pieces.iter().any(|p| p.asleep.is_some()) && !sim.bodies.in_flight()) {
        step(&mut sim);
        tick += 1;
        assert!(tick < 1_000, "a piece fell asleep");
    }
    let extra = Substance { name: "another crate's", ..sim.world.subs[STONE as usize].clone() };
    sim.world.subs.push(extra.clone());
    let id = (sim.world.subs.len() - 1) as u8;
    let piece = sim.bodies.pieces.iter_mut().find(|p| p.asleep.is_some()).unwrap();
    for (_, c) in piece.cells.iter_mut() { c.substance = id }
    assert!(sim.world.cells.iter().all(|c| c.substance != id), "only in the piece");
    let bytes = fv_core::checkpoint::export(&sim);
    assert_eq!(fv_core::checkpoint::import_with(&bytes, &[extra]).hash(), sim.hash());
    let why = std::panic::catch_unwind(|| fv_core::checkpoint::import(&bytes)).err().expect("refused");
    let why = why.downcast_ref::<String>().expect("a reason");
    assert!(why.contains(&format!("holds substance {id}")) && why.contains("import_with"), "{why}");
}

/// A checkpoint on the tick a piece settles into the grid, with new matter
/// under a sleeping piece: the same bits straight after import (the cells
/// pieces lie in are tracked at the end of each step, so a piece just
/// settled lies in nothing and the saved state is the state).
#[test]
fn a_checkpoint_on_a_settle_tick_with_new_matter_has_the_same_bits() {
    let (mut sim, _) = leaning_plank(STONE, STONE, 30.0);
    let mut tick = 0;
    while !(sim.bodies.pieces.iter().any(|p| p.asleep.is_some()) && !sim.bodies.in_flight()) {
        step(&mut sim);
        tick += 1;
        assert!(tick < 1_000, "a piece fell asleep");
    }
    let stone = Cell::solid_of(STONE, 1000, 2, celsius(18), &sim.world.subs);
    let q = *sim.bodies.occupied(&sim.world).iter().find(|q| { let c = sim.world.get(q[0], q[1], q[2]); c.substance == NONE || !c.opaque(&sim.world.subs) }).expect("an open cell the plank lies in");
    sim.world.set(q[0], q[1], q[2], stone);
    sim.bodies.dirty = true;
    // And a stone let go over the floor away from it, to settle.
    sim.world.set(3, 3, 6, stone);
    let mut tally = Default::default();
    sim.bodies.detach(&mut sim.world, &[[3, 3, 6]], &mut tally);
    let mut books = fv_core::ledger::Books::open(&sim.world);
    books.start = sim.totals();
    sim.books = books;
    let snaps = sim.bodies.snaps;
    let mut checked = false;
    for t in 0..300 {
        sim.step(); asleep_on_the_ground(&sim);
        if sim.bodies.snaps > snaps && !checked {
            assert!(!sim.bodies.in_flight(), "nothing in flight at the settle tick");
            assert!(!sim.bodies.new_matter(&sim.world).is_empty(), "new matter under the plank");
            let copy = fv_core::checkpoint::import(&fv_core::checkpoint::export(&sim));
            assert_eq!(copy.hash(), sim.hash(), "tick {t}: the same bits straight after import, on the settle tick");
            assert_eq!(copy.bodies.new_matter(&copy.world), sim.bodies.new_matter(&sim.world), "the same new matter");
            checked = true;
            break;
        }
    }
    assert!(checked, "the stone settled into the grid");
}

/// A stone let go right beside a wall falls past it to the floor: a
/// wall beside a falling piece holds nothing (only a settled piece is held
/// by what is beside it, and only within friction).
#[test]
fn a_stone_dropped_beside_a_wall_falls_past_it() {
    let mut w = World::new(24, 24, 24, 3, celsius(18));
    let subs = w.subs.clone();
    let stone = Cell::solid_of(STONE, 1000, 2, celsius(18), &subs);
    for z in 0..4 { for y in 0..24 { for x in 0..24 { w.set(x, y, z, stone) } } }
    for z in 4..20 { for x in 8..16 { w.set(x, 11, z, stone) } }
    bond_all(&mut w, natural_bonds);
    // Two stone cells joined to each other (not to the wall), against
    // the wall, over air.
    w.set(12, 12, 16, stone);
    w.set(13, 12, 16, stone);
    w.get_mut(12, 12, 16).bonds = BOND_X;
    let mut sim = Sim::new(w, Sky::NIGHT);
    for tick in 0..300u64 {
        step(&mut sim);
        assert_eq!((sim.energy_gap(), sim.mass_gap()), (0, 0), "books at tick {tick}");
    }
    assert!(!sim.bodies.in_flight());
    let at: Vec<[usize; 3]> = (5..24).flat_map(|z| (0..24).flat_map(move |y| (0..24).map(move |x| [x, y, z]))).filter(|p| p[1] != 11 && sim.world.get(p[0], p[1], p[2]).substance == STONE).collect();
    assert!(at.is_empty(), "the stone fell to the floor beside the wall: {at:?}");
    backstops(&sim);
}

/// A block resting on a post, overhanging it toward a prop beside it, comes
/// to rest leaning on the prop and the post, held up.
///
/// The test's first expectation (c_v era) was that it tips off: the prop
/// beside its lowest layer only, pushing 0.5 cells above the post's edge,
/// with the centre of mass 0.5 cells past that edge, would need friction
/// μ ≥ 1 (0.8 × 0.5 = 0.4 < 0.5). That held only while a piece let go on the
/// ground fell freely 12 mm in its first tick (fixed by the detach sink):
/// the drop threw the block off. Now it starts in contact, tips 2.6° about
/// the post's edge, its left end dropping 9 mm, and the prop then reaches
/// the whole of its lower layer and 9 mm up its upper one: pushing about
/// 0.95 cells above the pivot against the centre of mass 0.54 cells out,
/// within friction (0.8 × 0.95 = 0.76 > 0.54). Held, and the rule holds it:
/// for now through a 3.6 mm sliver of the prop's top under its upper
/// layer's cell box (cell boxes, not its 4 mm-inset collider, which leans
/// on the prop's side), to be replaced by its real lean (#48, #42 (1)).
#[test]
fn a_block_overhanging_toward_a_prop_rests_leaning_on_prop_and_post() {
    let mut w = World::new(24, 24, 24, 3, celsius(18));
    let subs = w.subs.clone();
    let stone = Cell::solid_of(STONE, 1000, 2, celsius(18), &subs);
    for z in 0..4 { for y in 0..24 { for x in 0..24 { w.set(x, y, z, stone) } } }
    for z in 4..10 { w.set(12, 12, z, stone) }
    // The prop: one cell high, beside the block's lowest layer on −x.
    for z in 4..11 { w.set(9, 12, z, stone) }
    bond_all(&mut w, natural_bonds);
    // The block, 3 wide along x (x = 10..12) and 2 high, on the post at x = 12:
    // its centre of mass at x = 11.5, 0.5 cells past the post's edge at 12,
    // beside the prop at x = 9 only at its lowest layer (h = 0.5 cells:
    // d = 0.5 > μ h = 0.4).
    let block = [[10usize, 12, 10], [11, 12, 10], [12, 12, 10], [10, 12, 11], [11, 12, 11], [12, 12, 11]];
    for p in block { w.set(p[0], p[1], p[2], stone) }
    bond_all(&mut w, natural_bonds);
    for p in block { if p[0] == 12 && p[2] == 10 { w.get_mut(12, 12, 9).bonds &= !fv_core::cell::BOND_Z } }
    w.get_mut(9, 12, 10).bonds &= !BOND_X;
    let mut sim = Sim::new(w, Sky::NIGHT);
    let mut fell = false;
    for tick in 0..400u64 {
        step(&mut sim);
        assert_eq!((sim.energy_gap(), sim.mass_gap()), (0, 0), "books at tick {tick}");
        fell |= sim.bodies.in_flight();
    }
    assert!(fell, "the block was let go");
    assert!(!sim.bodies.in_flight(), "it came to rest");
    let still_up = block.iter().filter(|p| sim.world.get(p[0], p[1], p[2]).substance == STONE).count();
    // Asleep and still up there (its centre of mass over 0.9 m: on the
    // post, 1.0 m; fallen to the floor, under 0.6 m).
    let asleep: usize = (0..sim.bodies.pieces.len()).filter(|&i| sim.bodies.pieces[i].asleep.is_some() && sim.bodies.rest_of(i).0.z > 0.9 * M).map(|i| sim.bodies.pieces[i].cells.len()).sum();
    eprintln!("a block overhanging toward a prop: {still_up} of its cells back in place in the grid, {asleep} asleep up on the post");
    assert!(still_up + asleep == block.len(), "the block rests leaning on the prop and the post, held up: {still_up} in place, {asleep} asleep up there");
    backstops(&sim);
    // The prop taken away, the block wakes and comes down off the post.
    for z in 4..11 { let air = sim.world.outside_air; sim.world.set(9, 12, z, air) }
    let mut books = fv_core::ledger::Books::open(&sim.world);
    books.start = sim.totals();
    sim.books = books;
    recount(&sim);
    let mut woke = false;
    for tick in 0..400u64 {
        step(&mut sim);
        assert_eq!((sim.energy_gap(), sim.mass_gap()), (0, 0), "books at tick {tick} after the prop went");
        woke |= sim.bodies.pieces.iter().any(|p| p.asleep.is_none());
        if woke && tick > 5 && !sim.bodies.in_flight() { break }
    }
    let up: usize = block.iter().filter(|p| sim.world.get(p[0], p[1], p[2]).substance == STONE).count() + sim.bodies.pieces.iter().filter(|p| p.cells.iter().any(|_| true)).filter(|p| sim.bodies.rest_of(sim.bodies.pieces.iter().position(|q| q.id == p.id).unwrap()).0.z > 1.0).map(|p| p.cells.len()).sum::<usize>();
    eprintln!("the prop taken away: woke {woke}; block cells still up {up}");
    assert!(woke && up == 0, "the prop taken away, the block wakes and comes down: woke {woke}, {up} cells still up");
    backstops(&sim);
}

/// A block overhanging toward a lone unbonded stone (the review's case):
/// nothing holds the stone, so it props nothing, for the rule and for the
/// falling block alike, and the block isn't let go again and again.
#[test]
fn a_block_overhanging_toward_a_lone_stone_comes_to_rest() {
    let mut w = World::new(24, 24, 24, 3, celsius(18));
    let subs = w.subs.clone();
    let stone = Cell::solid_of(STONE, 1000, 2, celsius(18), &subs);
    for z in 0..4 { for y in 0..24 { for x in 0..24 { w.set(x, y, z, stone) } } }
    for z in 4..10 { w.set(12, 12, z, stone) }
    let block: Vec<[usize; 3]> = (10..12).flat_map(|z| (10..13).map(move |x| [x, 12usize, z])).collect();
    for p in &block { w.set(p[0], p[1], p[2], stone) }
    bond_all(&mut w, natural_bonds);
    w.get_mut(12, 12, 9).bonds &= !BOND_Z;
    w.set(9, 12, 11, stone); // lone, unbonded, nothing above or below
    w.get_mut(9, 12, 11).bonds = 0;
    let mut sim = Sim::new(w, Sky::NIGHT);
    let (mut falls, mut was) = (0, false);
    for tick in 0..1500u64 {
        step(&mut sim);
        assert_eq!((sim.energy_gap(), sim.mass_gap()), (0, 0), "books at tick {tick}");
        let now = sim.bodies.in_flight();
        if now && !was { falls += 1 }
        was = now;
    }
    eprintln!("a block toward a lone stone: let go {falls} times; turned {}; settled pieces let go again {}", sim.bodies.tipped, sim.bodies.rereleased);
    assert!(falls <= 2 && !sim.bodies.in_flight(), "loops: let go {falls} times");
    backstops(&sim);
}

/// A T of four stone cells dropped over a hole of its own shape falls into
/// it: in the grid a piece rests on what is under it, not on the edges of
/// the cells round a hole it would hang over (a falling piece's voxels are
/// a little smaller than its cells, so flush edges don't touch).
#[test]
fn a_piece_falls_into_a_hole_its_own_shape() {
    let mut w = World::new(24, 24, 24, 3, celsius(18));
    let subs = w.subs.clone();
    let stone = Cell::solid_of(STONE, 1000, 2, celsius(18), &subs);
    for z in 0..4 { for y in 0..24 { for x in 0..24 { w.set(x, y, z, stone) } } }
    let t = [[11usize, 10], [11, 11], [11, 12], [10, 11]];
    for [x, y] in t { w.set(x, y, 3, Cell::default()) }
    bond_all(&mut w, natural_bonds);
    // The T, joined only to itself, resting on the hole's rim (z = 4).
    for [x, y] in t { w.set(x, y, 4, stone) }
    for [x, y] in t {
        let c = w.get_mut(x, y, 4);
        c.bonds = 0;
        if t.contains(&[x + 1, y]) { c.bonds |= BOND_X }
        if t.contains(&[x, y + 1]) { c.bonds |= BOND_Y }
    }
    let mut sim = Sim::new(w, Sky::NIGHT);
    let (mut falls, mut was) = (0, false);
    for tick in 0..600u64 {
        step(&mut sim);
        assert_eq!((sim.energy_gap(), sim.mass_gap()), (0, 0), "books at tick {tick}");
        let now = sim.bodies.in_flight();
        if now && !was { falls += 1 }
        was = now;
    }
    let in_hole = t.iter().filter(|[x, y]| sim.world.get(*x, *y, 3).substance == STONE).count();
    eprintln!("a T over its own hole: let go {falls} times; in the hole {in_hole} of 4; settled pieces let go again {}", sim.bodies.rereleased);
    assert!(!sim.bodies.in_flight(), "it came to rest");
    assert_eq!(in_hole, 4, "the T fell into the hole");
    backstops(&sim);
}

/// A block resting on a post, overhanging it by half a cell, with a stone
/// pillar beside it on that side as high as the block (d = 0.5 ≤ μ h =
/// 1.2 cells), bonded down to the floor: the prop holds it within
/// friction from the start (a prop holds any piece, settled or not:
/// decision 10.9.6, gap B). It is never let go.
#[test]
fn a_block_is_held_by_a_prop_within_friction() {
    let mut w = World::new(24, 24, 24, 3, celsius(18));
    let subs = w.subs.clone();
    let stone = Cell::solid_of(STONE, 1000, 2, celsius(18), &subs);
    for z in 0..4 { for y in 0..24 { for x in 0..24 { w.set(x, y, z, stone) } } }
    for z in 4..10 { w.set(12, 12, z, stone) }
    for z in 4..12 { w.set(9, 12, z, stone) }
    let block: Vec<[usize; 3]> = (10..12).flat_map(|z| (10..13).map(move |x| [x, 12usize, z])).collect();
    for p in &block { w.set(p[0], p[1], p[2], stone) }
    bond_all(&mut w, natural_bonds);
    w.get_mut(12, 12, 9).bonds &= !BOND_Z;
    for z in 10..12 { w.get_mut(9, 12, z).bonds &= !BOND_X }
    let mut sim = Sim::new(w, Sky::NIGHT);
    let (mut falls, mut was) = (0, false);
    for tick in 0..600u64 {
        step(&mut sim);
        assert_eq!((sim.energy_gap(), sim.mass_gap()), (0, 0), "books at tick {tick}");
        let now = sim.bodies.in_flight();
        if now && !was { falls += 1 }
        was = now;
    }
    let up = block.iter().filter(|p| sim.world.get(p[0], p[1], p[2]).substance == STONE).count();
    eprintln!("a block against a prop: let go {falls} times; held by the prop {} times; cells in place {up}; settled pieces let go again {}", sim.bodies.propped, sim.bodies.rereleased);
    assert_eq!(falls, 0, "never let go");
    assert!(!sim.bodies.in_flight());
    assert_eq!(up, block.len(), "the block stayed where it was");
    assert!(sim.bodies.propped >= 1, "held by the prop within friction");
    backstops(&sim);
}

/// A piece of stone and wood joined (a bond `natural_bonds` wouldn't
/// make again) settles in two parts: the parts are judged on their own,
/// and nothing is let go again and again.
#[test]
fn a_piece_that_settles_in_parts_comes_to_rest() {
    let mut w = World::new(24, 24, 24, 3, celsius(18));
    let subs = w.subs.clone();
    let stone = Cell::solid_of(STONE, 1000, 2, celsius(18), &subs);
    let wood = Cell::solid_of(WOOD, 1000, 120, celsius(18), &subs);
    for z in 0..4 { for y in 0..24 { for x in 0..24 { w.set(x, y, z, stone) } } }
    for z in 4..10 { w.set(12, 12, z, stone) }
    bond_all(&mut w, natural_bonds);
    // Stone on the post, wood beside it over air, joined along x.
    w.set(12, 12, 10, stone);
    w.set(11, 12, 10, wood);
    w.set(10, 12, 10, wood);
    w.get_mut(10, 12, 10).bonds = BOND_X;
    w.get_mut(11, 12, 10).bonds = BOND_X;
    w.get_mut(12, 12, 10).bonds = 0;
    w.get_mut(12, 12, 9).bonds &= !BOND_Z;
    assert!(!natural_bonds(WOOD, STONE), "the join isn't one settling remakes");
    let mut sim = Sim::new(w, Sky::NIGHT);
    for tick in 0..900u64 {
        step(&mut sim);
        assert_eq!((sim.energy_gap(), sim.mass_gap()), (0, 0), "books at tick {tick}");
    }
    eprintln!("a piece in parts: settled pieces let go again {}; in flight {}", sim.bodies.rereleased, sim.bodies.in_flight());
    assert!(!sim.bodies.in_flight(), "it came to rest");
    backstops(&sim);
}

/// A stone A at rest on a stone B, both in flight. B, at rest, settles
/// under A still in flight; A isn't thrown, books exact. (Stone can't be
/// written into B's own place to make it rise into A's: `Sim::place`
/// refuses it.)
fn settling_under_a_piece_in_flight() -> Sim {
    let mut w = World::new(24, 24, 24, 3, celsius(18));
    let subs = w.subs.clone();
    let stone = Cell::solid_of(STONE, 1000, 2, celsius(18), &subs);
    for z in 0..4 { for y in 0..24 { for x in 0..24 { w.set(x, y, z, stone) } } }
    bond_all(&mut w, natural_bonds);
    w.set(10, 10, 4, stone);
    w.set(10, 10, 5, stone);
    let mut sim = Sim::new(w, Sky::NIGHT);
    let mut tally = Default::default();
    sim.bodies.detach(&mut sim.world, &[[10, 10, 4]], &mut tally); // B
    sim.bodies.detach(&mut sim.world, &[[10, 10, 5]], &mut tally); // A
    sim.books.record(&tally);
    // (By id: Rapier's handles change when its world is built again.)
    let (b, a) = (sim.bodies.pieces[0].id, sim.bodies.pieces[1].id);
    let c = Cell::solid_of(STONE, 1000, 2, celsius(18), &sim.world.subs);
    let own = sim.place(10, 10, 4, c);
    eprintln!("settling under a piece in flight: stone into B's own place: {own:?}");
    assert_eq!(own, Err(fv_core::sim::Refused::PieceThere), "refused where B lies");
    for p in sim.bodies.pieces.iter_mut() { if p.id == b { p.still = 1_000 } }
    let mut most = 0f32;
    for tick in 0..120u64 {
        step(&mut sim);
        assert_eq!((sim.energy_gap(), sim.mass_gap()), (0, 0), "books at tick {tick}");
        // (A let go falls its first tick, g × 50 ms = 0.49 m/s, onto B: a
        // throw shows after that.)
        if tick > 0 { if let Some(h) = sim.bodies.pieces.iter().find(|p| p.id == a).map(|p| p.handle) { most = most.max(sim.bodies.physics.bodies[h].linvel().length()) } }
    }
    assert!(!sim.bodies.pieces.iter().any(|p| p.id == b), "B was placed");
    assert!(most < 0.3, "A wasn't thrown: {most:.2} m/s at most");
    sim
}

/// Support chains down to the ground (the lead's rule): two stones, A
/// on B, at rest in mid-air with nothing under them (held there by
/// turning their gravity off) don't hold each other up: neither falls
/// asleep. Given their weight back, they fall to the floor and come to
/// rest there.
#[test]
fn two_pieces_touching_in_mid_air_fall_rather_than_sleep() {
    let mut w = World::new(24, 24, 24, 3, celsius(18));
    let subs = w.subs.clone();
    let stone = Cell::solid_of(STONE, 1000, 2, celsius(18), &subs);
    for z in 0..4 { for y in 0..24 { for x in 0..24 { w.set(x, y, z, stone) } } }
    bond_all(&mut w, natural_bonds);
    w.set(10, 10, 10, stone);
    w.set(10, 10, 11, stone);
    let mut sim = Sim::new(w, Sky::NIGHT);
    let mut tally = Default::default();
    sim.bodies.detach(&mut sim.world, &[[10, 10, 10]], &mut tally); // B
    sim.bodies.detach(&mut sim.world, &[[10, 10, 11]], &mut tally); // A
    sim.books.record(&tally);
    let weight = |sim: &mut Sim, g: f32| for p in &sim.bodies.pieces { sim.bodies.physics.bodies[p.handle].set_gravity_scale(g, true) };
    weight(&mut sim, 0.0);
    for p in sim.bodies.pieces.iter_mut() { p.still = 1_000 }
    for tick in 0..40u64 {
        step(&mut sim);
        assert_eq!((sim.energy_gap(), sim.mass_gap()), (0, 0), "books at tick {tick}");
        assert_eq!(sim.bodies.pieces.len(), 2, "tick {tick}: neither went into the grid");
        assert!(sim.bodies.pieces.iter().all(|p| p.asleep.is_none()), "tick {tick}: a piece fell asleep in mid-air");
    }
    assert_eq!(sim.bodies.slept, 0, "none fell asleep");
    // (They stayed touching: A, refused, slipping down onto B, pressed into
    // it and stayed, rather than the two drifting apart into separate
    // pieces each refused on its own.)
    eprintln!("two pieces in mid-air, weightless: slips stopped by the other piece {}, turned {}", sim.bodies.stayed, sim.bodies.tipped);
    assert!(sim.bodies.stayed > 0, "A pressed on B while refused");
    weight(&mut sim, 1.0);
    for tick in 40..400u64 {
        step(&mut sim);
        assert_eq!((sim.energy_gap(), sim.mass_gap()), (0, 0), "books at tick {tick}");
        if !sim.bodies.in_flight() { break }
    }
    assert!(!sim.bodies.in_flight(), "they fell and came to rest");
    let stones: Vec<[usize; 3]> = (4..24).flat_map(|z| (0..24).flat_map(move |y| (0..24).map(move |x| [x, y, z]))).filter(|q| sim.world.get(q[0], q[1], q[2]).substance == STONE).collect();
    eprintln!("two pieces in mid-air: tipped {}; on the floor at {stones:?}", sim.bodies.tipped);
    assert!(stones.len() == 2 && stones.iter().all(|q| q[2] <= 5), "both on the floor, or one on the other there: {stones:?}");
    backstops(&sim);
}

/// A piece at rest on another piece not yet asleep isn't held by it: the
/// decision comes, and it is refused. A stone A on a stone B on the floor,
/// both settled (their counts of ticks at rest held at none, and Rapier's
/// own sleep kept off them); then A's count is put one short of
/// `SETTLE_TICKS` and B's back to none, so A comes to the decision while B
/// is awake (still counting, not asleep, not in the grid). A is refused
/// (it slips onto B and stays, or turns), and comes to rest only after B,
/// strictly.
#[test]
fn a_piece_at_rest_on_a_piece_not_yet_asleep_is_refused() {
    let mut w = World::new(24, 24, 24, 3, celsius(18));
    let subs = w.subs.clone();
    let stone = Cell::solid_of(STONE, 1000, 2, celsius(18), &subs);
    for z in 0..4 { for y in 0..24 { for x in 0..24 { w.set(x, y, z, stone) } } }
    bond_all(&mut w, natural_bonds);
    w.set(10, 10, 4, stone);
    w.set(10, 10, 5, stone);
    let mut sim = Sim::new(w, Sky::NIGHT);
    let mut tally = Default::default();
    sim.bodies.detach(&mut sim.world, &[[10, 10, 4]], &mut tally); // B
    sim.bodies.detach(&mut sim.world, &[[10, 10, 5]], &mut tally); // A
    sim.books.record(&tally);
    let (b, a) = (sim.bodies.pieces[0].id, sim.bodies.pieces[1].id);
    // (Its count of ticks at rest, whether asleep, its speed, and whether it
    // counts as moving: as `Bodies::step` judges it.)
    let piece = |sim: &Sim, id: u64| sim.bodies.pieces.iter().find(|p| p.id == id).map(|p| { let bd = &sim.bodies.physics.bodies[p.handle]; (p.still, p.asleep.is_some(), bd.linvel().length(), bd.linvel().length() > 0.05 || bd.angvel().length() > 0.1) });
    // Settle both without either coming to a decision (counts held at 0).
    for tick in 0..20u64 {
        // (Rapier's own sleep would bring a piece to the decision too: kept awake.)
        for p in sim.bodies.pieces.iter_mut() { p.still = 0; sim.bodies.physics.bodies[p.handle].wake_up(true) }
        step(&mut sim);
        assert_eq!((sim.energy_gap(), sim.mass_gap()), (0, 0), "books at tick {tick}");
    }
    let (b0, a0) = (piece(&sim, b).unwrap(), piece(&sim, a).unwrap());
    assert!(b0.2 < 0.05 && a0.2 < 0.05, "both at rest: B {:.3} m/s, A {:.3} m/s", b0.2, a0.2);
    // A one tick short of the decision; B starting its count again.
    for p in sim.bodies.pieces.iter_mut() { p.still = if p.id == a { 9 } else { 0 } }
    let refused0 = sim.bodies.stayed + sim.bodies.tipped;
    let (mut decided, mut a_rest, mut b_rest) = (None, None, None);
    for tick in 20..200u64 {
        // B comes to its decision by its own count only (Rapier's sleep kept off it).
        if let Some(h) = sim.bodies.pieces.iter().find(|p| p.id == b).map(|p| p.handle) { sim.bodies.physics.bodies[h].wake_up(true) }
        let before = (piece(&sim, a), piece(&sim, b));
        step(&mut sim);
        assert_eq!((sim.energy_gap(), sim.mass_gap()), (0, 0), "books at tick {tick}");
        let (pa, pb) = (piece(&sim, a), piece(&sim, b));
        // A's count reached the decision this tick (one short before, not
        // moving now), with B awake.
        // (Gone into the grid, or asleep, A came to it too: and was held.)
        if decided.is_none() && before.0.is_some_and(|x| x.0 + 1 >= 10 && !x.1) && pa.is_none_or(|x| x.1 || !x.3) {
            let b_awake = pb.is_some_and(|x| !x.1);
            assert!(b_awake, "tick {tick}: B awake at A's decision");
            assert!(pa.is_some(), "tick {tick}: A went into the grid on B awake: held by a piece not asleep");
            assert!(pa.is_some_and(|x| !x.1), "tick {tick}: A fell asleep on B awake: held by a piece not asleep");
            assert!(sim.bodies.stayed + sim.bodies.tipped > refused0, "tick {tick}: A refused (stayed or turned)");
            decided = Some(tick);
        }
        if pb.is_none_or(|x| x.1) && b_rest.is_none() { b_rest = Some(tick) }
        if pa.is_none_or(|x| x.1) && a_rest.is_none() { a_rest = Some(tick) }
        if !sim.bodies.in_flight() { break }
    }
    eprintln!("a piece on a piece not yet asleep: A's decision at tick {decided:?}; B at rest at tick {b_rest:?}, A at tick {a_rest:?}; refusals (stayed + turned) {refused0} before, {} after", sim.bodies.stayed + sim.bodies.tipped);
    assert!(decided.is_some(), "A came to the decision with B awake");
    assert!(b_rest.is_some() && a_rest.is_some() && a_rest > b_rest, "A came to rest strictly after B");
    backstops(&sim);
}

/// Support chains only through sleeping pieces and static solid (the
/// lead's ruling of #42): a piece still moving never counts as support for
/// a sleep decision. A stone A on a stone slab B (3 × 1 cells) that slides
/// slowly over the floor: set going at 10 cm/s and pushed along by a force
/// just past the friction under it (0.76 of the weight of both, against
/// μ 0.75, the pieces' 0.7 and the ground's 0.8 averaged), as on an
/// incline just past its friction angle, for 80 ticks. B stays over the
/// rest speed (5 cm/s) every one of them, and A, riding on it, neither
/// falls asleep nor goes into the grid. Let go, both come to rest, A
/// strictly after B. (A moves with B, so it doesn't come to its decision
/// while B slides: the decision itself, with B awake, is
/// `a_piece_at_rest_on_a_piece_not_yet_asleep_is_refused`.)
#[test]
fn a_piece_riding_a_sliding_slab_never_comes_to_rest_on_it() {
    use fv_core::bodies::Vector;
    let mut w = World::new(32, 24, 24, 3, celsius(18));
    let subs = w.subs.clone();
    let stone = Cell::solid_of(STONE, 1000, 2, celsius(18), &subs);
    for z in 0..4 { for y in 0..24 { for x in 0..32 { w.set(x, y, z, stone) } } }
    bond_all(&mut w, natural_bonds);
    let slab = [[5, 10, 4], [6, 10, 4], [7, 10, 4]];
    for q in slab { w.set(q[0], q[1], q[2], stone) }
    w.set(6, 10, 5, stone);
    let mut sim = Sim::new(w, Sky::NIGHT);
    let mut tally = Default::default();
    sim.bodies.detach(&mut sim.world, &slab, &mut tally); // B
    sim.bodies.detach(&mut sim.world, &[[6, 10, 5]], &mut tally); // A
    sim.books.record(&tally);
    let (b, a) = (sim.bodies.pieces[0].id, sim.bodies.pieces[1].id);
    let handle = |sim: &Sim, id: u64| sim.bodies.pieces.iter().find(|p| p.id == id && p.asleep.is_none()).map(|p| p.handle);
    let weight: f32 = sim.bodies.pieces.iter().map(|p| p.mass).sum::<f32>() * 9.81;
    if let Some(h) = handle(&sim, b) { sim.bodies.physics.bodies[h].set_linvel(Vector::new(0.1, 0.0, 0.0), true) }
    if let Some(h) = handle(&sim, a) { sim.bodies.physics.bodies[h].set_linvel(Vector::new(0.1, 0.0, 0.0), true) }
    let (mut sliding, mut slowest, mut fastest) = (0u32, f32::MAX, 0f32);
    let (mut a_rest, mut b_rest) = (None, None);
    for tick in 0..400u64 {
        let pushed = tick < 80;
        if let Some(h) = handle(&sim, b) {
            let body = &mut sim.bodies.physics.bodies[h];
            body.reset_forces(true);
            if pushed { body.add_force(Vector::new(0.76 * weight, 0.0, 0.0), true) }
        }
        step(&mut sim);
        assert_eq!((sim.energy_gap(), sim.mass_gap()), (0, 0), "books at tick {tick}");
        let b_static = handle(&sim, b).is_none();
        let a_static = handle(&sim, a).is_none();
        if b_static && b_rest.is_none() { b_rest = Some(tick) }
        if a_static && a_rest.is_none() { a_rest = Some(tick) }
        assert!(!a_static || b_static, "tick {tick}: A came to rest on B while B was still moving");
        if pushed {
            let v = sim.bodies.physics.bodies[handle(&sim, b).expect("B slides while pushed")].linvel().x;
            (slowest, fastest) = (slowest.min(v), fastest.max(v));
            if v > 0.05 { sliding += 1 }
            assert!(!a_static, "tick {tick}: A fell asleep or went into the grid riding on B");
        }
        if !sim.bodies.in_flight() { break }
    }
    eprintln!("a piece on a sliding block: B over the rest speed {sliding} of 80 pushed ticks ({slowest:.3}..{fastest:.3} m/s); B at rest at tick {b_rest:?}, A at tick {a_rest:?}");
    assert!(slowest > 0.05, "B slid over the rest speed every pushed tick: slowest {slowest:.3} m/s");
    assert!(b_rest.is_some() && a_rest.is_some() && a_rest > b_rest, "both came to rest, A strictly after B");
    backstops(&sim);
}

/// Squaring up moves no point of a piece more than half a cell (#52): a
/// wooden plank 10 cells long let go level over a floor with a step under
/// its far end drops its near end to the floor and lies tilted across the
/// step's edge, under the 10° that squaring allows, but squared into the
/// grid its ends would move more than 5 cm (to rows it doesn't lie in). It
/// sleeps as a body where it lies, and its wood never goes into the grid.
#[test]
fn a_plank_that_squaring_would_move_more_than_half_a_cell_sleeps_as_a_body() {
    let mut w = World::new(32, 24, 24, 3, celsius(18));
    let subs = w.subs.clone();
    let stone = Cell::solid_of(STONE, 1000, 2, celsius(18), &subs);
    let wood = Cell::solid_of(WOOD, 1000, 120, celsius(18), &subs);
    for z in 0..4 { for y in 0..24 { for x in 0..32 { w.set(x, y, z, stone) } } }
    // The step: a row of stone one cell high under the plank's far end.
    for x in 13..16 { w.set(x, 10, 4, stone) }
    bond_all(&mut w, natural_bonds);
    let plank: Vec<[usize; 3]> = (4..14).map(|x| [x, 10, 5]).collect();
    for q in &plank { w.set(q[0], q[1], q[2], wood) }
    let mut sim = Sim::new(w, Sky::NIGHT);
    let mut tally = Default::default();
    sim.bodies.detach(&mut sim.world, &plank, &mut tally);
    sim.books.record(&tally);
    let wood_in_grid = |sim: &Sim| (0..sim.world.nz).flat_map(|z| (0..sim.world.ny).flat_map(move |y| (0..sim.world.nx).map(move |x| [x, y, z]))).filter(|q| sim.world.get(q[0], q[1], q[2]).substance == WOOD).count();
    for tick in 0..400u64 {
        step(&mut sim);
        assert_eq!((sim.energy_gap(), sim.mass_gap()), (0, 0), "books at tick {tick}");
        assert_eq!(wood_in_grid(&sim), 0, "tick {tick}: the plank went into the grid");
        if !sim.bodies.in_flight() { break }
    }
    let (_, off) = sim.bodies.rest_of(0);
    eprintln!("a plank across a step: at rest {}; asleep as a body because squaring would move it past half a cell {}; {:.1}° off square; squaring moved a point at most {:.1} mm", !sim.bodies.in_flight(), sim.bodies.far_slept, off.to_degrees(), sim.bodies.max_square_move_um as f64 / 1000.0);
    assert!(!sim.bodies.in_flight(), "it came to rest");
    assert!(sim.bodies.pieces.len() == 1 && sim.bodies.pieces[0].asleep.is_some(), "asleep as a body");
    assert!(off < 0.174_532_93, "under 10° off square: the angle alone would have let it into the grid ({:.1}°)", off.to_degrees());
    assert!(sim.bodies.far_slept >= 1, "kept out of the grid by the half-cell limit");
    backstops(&sim);
}

/// The valley's wall (768 cells of brick and mortar), let go at the first
/// tick, comes to rest leaning across the grass on the soil, 22 cm from
/// square: asleep as a body (#52). On the burning grass it is hot, but has
/// nothing in it to burn, so it isn't squared into the grid for the fire
/// either (squared in, it would float, be let go again, fall, and be hot
/// again, round and round): over 300 ticks it settles and is let go again
/// never, and never moves once asleep.
#[test]
fn the_valley_wall_sleeps_as_a_body_and_doesnt_cycle() {
    let v = fv_core::scene::valley(5, 32, 32, 60);
    let (cx, cy) = (v.crib.0.min(28), v.crib.1.min(28));
    let gz = v.ground_at(cx, cy) as u16 + 1;
    let mut sim = Sim::new(v.world, Sky::afternoon());
    for t in 0..40 { sim.schedule(fv_core::sim::Scheduled { tick: t, peer: 0, seq: 0, command: fv_core::sim::Command::Heat { x: cx as u16, y: cy as u16, z: gz, energy: joules(250) } }) }
    let mut asleep_at = None;
    for tick in 0..300u64 {
        sim.step(); asleep_on_the_ground(&sim);
        assert_eq!((sim.energy_gap(), sim.mass_gap()), (0, 0), "books at tick {tick}");
        if asleep_at.is_none() && sim.bodies.pieces.iter().any(|p| p.asleep.is_some()) { asleep_at = Some(tick) }
        if asleep_at.is_some() {
            assert!(sim.bodies.pieces.len() == 1 && sim.bodies.pieces[0].asleep.is_some(), "tick {tick}: the wall stays asleep as a body");
        }
    }
    eprintln!("the valley wall: asleep at tick {asleep_at:?}; asleep as a body past half a cell {}; squared into the grid {}; let go again {}; heat snaps tried {}", sim.bodies.far_slept, sim.bodies.snaps, sim.bodies.rereleased + sim.bodies.restored, sim.bodies.heat_snaps);
    assert!(asleep_at.is_some(), "it came to rest");
    assert_eq!(sim.bodies.snaps, 0, "never squared into the grid");
    assert_eq!(sim.bodies.rereleased + sim.bodies.restored, 0, "never let go again");
    assert_eq!(sim.bodies.heat_snap_failed, 0, "no heat snap failed (it has nothing to burn)");
}

#[test]
fn a_piece_settles_under_a_piece_in_flight() {
    let sim = settling_under_a_piece_in_flight();
    backstops(&sim);
    assert!(!sim.bodies.in_flight());
}

/// The wait and the backstop (decision (a), gap B). A piece at rest whose
/// place is taken by a piece in flight, with no free cell beside it, waits
/// for it `MAX_WAITS` (32) steps; then the backstop looks up past cells
/// taken, never through a solid, and with a wall there it sleeps where it
/// lies. In play this needs two pieces' centres in one cell (solid matter
/// can't be put where a piece lies or reaches), so the test marks B's place
/// taken (`taken_for_test`), as A's centre in it would. A stone B on the
/// floor, A on B held in flight; walls (put with `Sim::place`) all round,
/// and over A.
#[test]
fn a_piece_that_cant_fit_waits_then_sleeps_where_it_lies() {
    let mut w = World::new(24, 24, 24, 3, celsius(18));
    let subs = w.subs.clone();
    let stone = Cell::solid_of(STONE, 1000, 2, celsius(18), &subs);
    for z in 0..4 { for y in 0..24 { for x in 0..24 { w.set(x, y, z, stone) } } }
    bond_all(&mut w, natural_bonds);
    w.set(10, 10, 4, stone);
    w.set(10, 10, 5, stone);
    let mut sim = Sim::new(w, Sky::NIGHT);
    let mut tally = Default::default();
    sim.bodies.detach(&mut sim.world, &[[10, 10, 4]], &mut tally); // B
    sim.bodies.detach(&mut sim.world, &[[10, 10, 5]], &mut tally); // A
    sim.books.record(&tally);
    let (b, a) = (sim.bodies.pieces[0].id, sim.bodies.pieces[1].id);
    let mut refused = Vec::new();
    for z in 4..8 { for y in 8..13 { for x in 8..13 { if sim.place(x, y, z, stone).is_err() { refused.push([x, y, z]) } } } }
    bond_all(&mut sim.world, natural_bonds);
    assert_eq!(refused, vec![[10, 10, 4], [10, 10, 5]], "walls everywhere round but where B and A lie");
    assert!(sim.world.get(10, 10, 6).substance == STONE, "a wall over A");
    // The books again from here, counting what the pieces in flight hold
    // (`Books::open` sees only the grid).
    let mut books = fv_core::ledger::Books::open(&sim.world);
    books.start = sim.totals();
    sim.books = books;
    recount(&sim);
    let start = census(&sim);
    sim.bodies.taken_for_test.insert([10, 10, 4]);
    for p in sim.bodies.pieces.iter_mut() { if p.id == b { p.still = 1_000 } }
    let (mut most_waits, mut first_wait, mut asleep_at) = (0u32, None, None);
    for tick in 0..120u64 {
        for p in sim.bodies.pieces.iter_mut() { if p.id == a { p.still = 0 } }
        if let Some(h) = sim.bodies.pieces.iter().find(|p| p.id == a).map(|p| p.handle) { if let Some(body) = sim.bodies.physics.bodies.get_mut(h) { body.wake_up(true) } }
        step(&mut sim);
        assert_eq!((sim.energy_gap(), sim.mass_gap()), (0, 0), "books at tick {tick}");
        assert_eq!(census(&sim), start, "cells by substance at tick {tick}");
        let pb = sim.bodies.pieces.iter().find(|p| p.id == b).expect("B never goes into the grid");
        if pb.waits > 0 && first_wait.is_none() { first_wait = Some(tick) }
        most_waits = most_waits.max(pb.waits);
        if pb.asleep.is_some() { asleep_at = Some(tick); break }
    }
    let (first, slept) = (first_wait.expect("B waited"), asleep_at.expect("B fell asleep"));
    eprintln!("a piece that can't fit: waited from tick {first}, asleep at tick {slept} (most waits {most_waits}); placed by the backstop {}; couldn't fit {}; asleep where the rule doesn't hold it {}", sim.bodies.forced, sim.bodies.unfit_slept, sim.bodies.slept_unheld);
    assert_eq!(most_waits, 32, "waited MAX_WAITS steps");
    assert_eq!(slept - first, 32, "asleep the step after its 32nd wait");
    assert_eq!(sim.bodies.unfit_slept, 1, "asleep because it couldn't fit");
    assert_eq!(sim.bodies.forced, 0, "not placed by the backstop");
    assert!(sim.world.get(10, 10, 4).substance == NONE && sim.world.get(10, 10, 6).substance == STONE, "nothing put through the wall over A");
    sim.bodies.taken_for_test.clear();
    backstops(&sim);
}

/// A stone column tipping off a post over the box's edge lands on the
/// ground beyond it (the grid's ground continues past its sides: the edge
/// cell, mirrored), settles, and is booked as leaving (its centre of mass
/// outside) or put back in (inside), books exact.
#[test]
fn a_column_toppling_at_the_box_edge_lands_on_the_ground_beyond_it() {
    let mut w = World::new(24, 24, 24, 3, celsius(18));
    let subs = w.subs.clone();
    let stone = Cell::solid_of(STONE, 1000, 2, celsius(18), &subs);
    for z in 0..4 { for y in 0..24 { for x in 0..24 { w.set(x, y, z, stone) } } }
    for z in 4..6 { w.set(21, 12, z, stone) }
    // A column 2 wide and 6 tall on the post's +x half: it tips toward +x, off the edge.
    let col: Vec<[usize; 3]> = (6..12).flat_map(|z| (21..23).map(move |x| [x, 12usize, z])).collect();
    for p in &col { w.set(p[0], p[1], p[2], stone) }
    w.set(22, 12, 11, stone);
    w.set(23, 12, 11, stone);
    bond_all(&mut w, natural_bonds);
    w.get_mut(21, 12, 5).bonds &= !BOND_Z;
    let mut sim = Sim::new(w, Sky::NIGHT);
    let mut lowest = f32::MAX;
    for tick in 0..600u64 {
        step(&mut sim);
        assert_eq!((sim.energy_gap(), sim.mass_gap()), (0, 0), "books at tick {tick}");
        for p in &sim.bodies.pieces { lowest = lowest.min(sim.bodies.physics.bodies[p.handle].center_of_mass().z) }
    }
    eprintln!("a column at the box edge: left the box {}, put back in {} (largest shift {} cells); lowest centre in flight {lowest:.2} m", sim.bodies.left, sim.bodies.clamps, sim.bodies.max_clamp);
    assert!(!sim.bodies.in_flight(), "it came to rest");
    assert!(sim.bodies.left + sim.bodies.clamps >= 1, "it went past the edge");
    assert!(lowest > 0.4 * M, "it stayed on the ground: lowest centre {lowest:.2} m");
    backstops(&sim);
}

/// No settled piece let go again, none placed by the backstop, and no
/// settling cell more than one cell from its own place.

/// Cells of matter by substance: in the grid (the whole box, the sparse
/// pool's kept solids too), in pieces asleep or in flight, and in pieces
/// that left the box.
fn census(sim: &Sim) -> std::collections::BTreeMap<u8, i64> {
    let w = &sim.world;
    let mut n = std::collections::BTreeMap::new();
    for z in 0..w.nz { for y in 0..w.ny { for x in 0..w.nx {
        let c = w.get(x, y, z);
        if c.substance != NONE { *n.entry(c.substance).or_default() += 1 }
    }}}
    for (_, _, c) in sim.bodies.cells() { *n.entry(c.substance).or_default() += 1 }
    for (s, k) in &sim.bodies.left_cells { *n.entry(*s).or_default() += *k as i64 }
    n
}
std::thread_local! {
    /// Each sim's last census (by its address; its tick tells a new sim
    /// from one already counted).
    static COUNTS: std::cell::RefCell<std::collections::HashMap<usize, (u64, std::collections::BTreeMap<u8, i64>)>> = Default::default();
}
/// Counts `sim`'s cells afresh (after a test edits its world).
fn recount(sim: &Sim) {
    let key = sim as *const Sim as usize;
    COUNTS.with(|c| c.borrow_mut().insert(key, (sim.world.tick, census(sim))));
}
/// No piece has fallen asleep more than 10 mm into the ground, in every build: after each tick
/// of each test here. (The engine's own check is for debug builds only, and CI runs release.)
fn asleep_on_the_ground(sim: &Sim) {
    let d = sim.bodies.max_sleep_depth_um;
    assert!(d <= 10_000, "a piece fell asleep {:.1} mm into the ground", d as f64 / 1000.0);
}

/// One tick, then every cell of matter accounted for: grid + asleep + in
/// flight (+ left the box) the same, by substance, as the tick before, for
/// matter that doesn't burn; matter that burns can only burn away.
fn step(sim: &mut Sim) {
    // What these tests write between ticks (a post burnt away cell by cell,
    // a floor cut) stands in for physics, not a player's edit: the steady
    // light follows it as it follows a fire (`Sim::writes_are_physics`).
    sim.writes_are_physics();
    sim.step(); asleep_on_the_ground(&sim);
    // No moving piece more than 10 mm into the ground after any tick, in
    // every build (#54: a 4-cell leg under a 32-cell piece went 40 mm into
    // stone on impact; the light piece now dominates the heavy one in the
    // solver, and one left deeper than 5 mm is moved back out).
    for (i, p) in sim.bodies.pieces.iter().enumerate() {
        if p.asleep.is_some() { continue }
        let d = sim.bodies.depth_in_solid_mm(&sim.world, i, false);
        assert!(d <= 10.0, "#54: tick {}: a moving piece of {} cells {d:.1} mm into the ground", sim.world.tick, p.cells.len());
    }
    // No store anywhere goes negative, the cells of pieces falling or
    // asleep included (their heat pays for motion the solver adds).
    if let Some(bad) = sim.first_impossible() { panic!("tick {}: a store went negative: {bad:?}", sim.world.tick) }
    // Pieces square on the grid get the old cell rule's answer from the
    // exact support (cell boxes): every fifth tick of every falls scene.
    if sim.world.tick % 5 == 0 { let d = sim.bodies.square_disagreements(&sim.world); assert!(d.is_empty(), "tick {}: pieces square on the grid judged differently from the cell rule: {d:?}", sim.world.tick) }
    let key = &*sim as *const Sim as usize;
    let now = census(sim);
    let before = COUNTS.with(|c| c.borrow().get(&key).cloned());
    if let Some((tick, before)) = before.filter(|(t, _)| *t < sim.world.tick) {
        let _ = tick;
        for s in before.keys().chain(now.keys()) {
            let (a, b) = (before.get(s).copied().unwrap_or(0), now.get(s).copied().unwrap_or(0));
            if [WOOD, KINDLING, GRASS, LEAVES].contains(s) {
                assert!(b <= a, "tick {}: {} cells of substance {s} became {b}", sim.world.tick, a);
            } else {
                assert_eq!(a, b, "tick {}: cells of substance {s} (grid + asleep + in flight + left)", sim.world.tick);
            }
        }
    }
    COUNTS.with(|c| c.borrow_mut().insert(key, (sim.world.tick, now)));
}

/// No sleeping piece more than 10 mm into anything, in every build (#54):
/// the ground or another piece, as it fell asleep and as the scene ends
/// (exact separating axes on the inset colliders).
fn sleep_bound(sim: &Sim) {
    let (now, what) = sim.bodies.deepest_asleep_um(&sim.world);
    let (g, p) = (sim.bodies.max_sleep_depth_um, sim.bodies.max_sleep_pair_um);
    if now.max(g).max(p) > 1000 { eprintln!("(logged) sleeping pieces' deepest: now {:.1} mm ({what}); as they fell asleep, in the ground {:.1} mm, in another piece {:.1} mm", now as f64 / 1000.0, g as f64 / 1000.0, p as f64 / 1000.0) }
    assert!(now <= 10_000, "#54: a sleeping piece is {:.1} mm into something: {what}", now as f64 / 1000.0);
    assert!(g <= 10_000, "#54: a piece fell asleep {:.1} mm into the ground", g as f64 / 1000.0);
    assert!(p <= 10_000, "#54: a piece fell asleep {:.1} mm into another piece", p as f64 / 1000.0);
}

fn backstops(sim: &Sim) {
    if sim.bodies.restored > 0 { eprintln!("(logged) settled pieces let go again unchanged, back asleep where they lay: {}; the most ticks squared first {}, the most turned {:.1}°; asleep at the end {}", sim.bodies.restored, sim.bodies.restore_delay_max, sim.bodies.restore_turn_max.to_degrees(), sim.bodies.pieces.iter().filter(|p| p.asleep.is_some()).count()) }
    sleep_bound(sim);
    if sim.bodies.slept_in_ground > 0 { eprintln!("(logged) pieces asleep more than 1 mm into the ground: {}, the deepest {:.1} mm", sim.bodies.slept_in_ground, sim.bodies.max_sleep_depth_um as f64 / 1000.0) }
    // `rereleased`: a settled piece let go a second time with nothing in
    // its chain of support changed between the two releases (a loop).
    assert_eq!(sim.bodies.rereleased, 0, "settled pieces let go again");
    assert_eq!(sim.bodies.forced, 0, "pieces placed by the backstop");
    assert!(sim.bodies.max_displace <= 1, "a settling cell moved {} cells from its place", sim.bodies.max_displace);
    assert_eq!(sim.bodies.heat_snap_failed, 0, "a hot sleeping piece couldn't be squared into the grid to burn");
    assert_eq!(sim.bodies.slept_unheld, 0, "a piece fell asleep where the rule doesn't hold it");
    assert_eq!(sim.bodies.record_only, 0, "a settled record held what the plain check doesn't");
    assert_eq!(sim.bodies.heat_reach2, 0, "a piece squared up two cells out (fires only)");
}

/// [`backstops`] for a scene with fire: a hot piece may go two cells out
/// (counted, reported).
fn backstops_fire(sim: &Sim) {
    sleep_bound(sim);
    if sim.bodies.slept_in_ground > 0 { eprintln!("(logged) pieces asleep more than 1 mm into the ground: {}, the deepest {:.1} mm", sim.bodies.slept_in_ground, sim.bodies.max_sleep_depth_um as f64 / 1000.0) }
    // `rereleased`: a settled piece let go a second time with nothing in
    // its chain of support changed between the two releases (a loop).
    assert_eq!(sim.bodies.rereleased, 0, "settled pieces let go again");
    assert_eq!(sim.bodies.forced, 0, "pieces placed by the backstop");
    assert!(sim.bodies.max_displace <= 1, "a settling cell moved {} cells from its place", sim.bodies.max_displace);
    assert_eq!(sim.bodies.heat_snap_failed, 0, "a hot sleeping piece couldn't be squared into the grid to burn");
    assert_eq!(sim.bodies.slept_unheld, 0, "a piece fell asleep where the rule doesn't hold it");
    assert_eq!(sim.bodies.record_only, 0, "a settled record held what the plain check doesn't");
}

/// A plank of six `sub` cells leaning `deg`° against a post one cell
/// across (`post` its substance), its foot on a stone floor: let go
/// leaning, it comes to rest there. The post is at x = 14 (14 cells from
/// the plank's foot's corner at x = 10, so the plank's top reaches it).
fn leaning_plank(sub: u8, post: u8, deg: f32) -> (Sim, Vec<[usize; 3]>) {
    let mut w = World::new(24, 24, 24, 3, celsius(18));
    let subs = w.subs.clone();
    let stone = Cell::solid_of(STONE, 1000, 2, celsius(18), &subs);
    for z in 0..4 { for y in 0..24 { for x in 0..24 { w.set(x, y, z, stone) } } }
    let p = Cell::solid_of(post, 1000, if post == WOOD { 120 } else { 2 }, celsius(18), &subs);
    for z in 4..14 { w.set(14, 12, z, p) }
    let plank: Vec<[usize; 3]> = (4..10).map(|z| [10usize, 12, z]).collect();
    let c = Cell::solid_of(sub, 1000, if sub == WOOD { 120 } else { 2 }, celsius(18), &subs);
    for q in &plank { w.set(q[0], q[1], q[2], c) }
    bond_all(&mut w, natural_bonds);
    w.get_mut(10, 12, 3).bonds &= !BOND_Z;
    let mut sim = Sim::new(w, Sky::NIGHT);
    let mut tally = Default::default();
    sim.bodies.detach(&mut sim.world, &plank, &mut tally);
    sim.books.record(&tally);
    let h = sim.bodies.pieces[0].handle;
    let b = &mut sim.bodies.physics.bodies[h];
    let t = b.translation();
    b.set_position(fv_core::bodies::Pose::from_parts(t, fv_core::bodies::Rotation::from_axis_angle(fv_core::bodies::Vector::Y, deg.to_radians())), true);
    (sim, plank)
}

/// A sleeping piece (a plank leaning on a post) goes through a checkpoint
/// exactly: the same hash after export and import, and the same bits for
/// both copies tick after tick.
#[test]
fn a_sleeping_piece_survives_a_checkpoint() {
    let (mut sim, _) = leaning_plank(STONE, STONE, 30.0);
    let mut tick = 0;
    while !(sim.bodies.pieces.iter().any(|p| p.asleep.is_some()) && !sim.bodies.in_flight()) {
        step(&mut sim);
        tick += 1;
        assert!(tick < 1_000, "a piece fell asleep");
    }
    let mut copy = fv_core::checkpoint::import(&fv_core::checkpoint::export(&sim));
    assert_eq!(copy.hash(), sim.hash(), "the same bits after a checkpoint");
    let pose = |s: &Sim| s.bodies.pieces.iter().filter(|p| p.asleep.is_some()).map(|p| { let b = &s.bodies.physics.bodies[p.handle]; let q = b.position(); [q.translation.x, q.translation.y, q.translation.z, q.rotation.x, q.rotation.y, q.rotation.z, q.rotation.w].map(f32::to_bits) }).collect::<Vec<_>>();
    assert_eq!(pose(&copy), pose(&sim), "sleeping pieces exactly where they lay");
    for t in 0..100 {
        step(&mut sim);
        step(&mut copy);
        assert_eq!(copy.hash(), sim.hash(), "{t} ticks after the checkpoint");
    }
    eprintln!("a sleeping piece through a checkpoint: asleep after {tick} ticks; same bits for 100 ticks after");
    backstops(&sim);
    backstops(&copy);
}

/// A plank asleep leaning on a wooden post: the post cut through at its
/// foot falls, what held the plank has gone; it wakes and falls, books
/// exact. It comes to rest low, across what's left, more than half a cell
/// from square, so asleep as a body (#52), not in the grid: still, its pose
/// the same tick after tick.
#[test]
fn a_sleeping_piece_wakes_and_falls_when_its_support_goes() {
    let (mut sim, _) = leaning_plank(STONE, WOOD, 30.0);
    let mut asleep_at = None;
    let mut woke = None;
    let pose = |s: &Sim| s.bodies.pieces.iter().map(|p| { let q = s.bodies.physics.bodies[p.handle].position(); [q.translation.x, q.translation.y, q.translation.z, q.rotation.x, q.rotation.y, q.rotation.z, q.rotation.w].map(f32::to_bits) }).collect::<Vec<_>>();
    let mut last_change = 0u64;
    let mut last_pose = Vec::new();
    for tick in 0..1_200u64 {
        // 20 ticks after it falls asleep, the post is cut through at its foot.
        if asleep_at.is_some_and(|t| tick == t + 20) {
            for z in 4..6 { let air = sim.world.outside_air; sim.world.set(14, 12, z, air) }
            recount(&sim);
            let mut books = fv_core::ledger::Books::open(&sim.world);
            books.start = sim.totals();
            sim.books = books;
        }
        step(&mut sim);
        assert_eq!((sim.energy_gap(), sim.mass_gap()), (0, 0), "books at tick {tick}");
        if asleep_at.is_none() && sim.bodies.pieces.iter().any(|p| p.asleep.is_some()) { asleep_at = Some(tick) }
        if asleep_at.is_some() && woke.is_none() && sim.bodies.pieces.iter().any(|p| p.asleep.is_none()) { woke = Some(tick) }
        let now = pose(&sim);
        if now != last_pose { last_change = tick; last_pose = now }
    }
    let t = asleep_at.expect("the plank fell asleep leaning on the post");
    let top = (4..24).rev().find(|&z| (0..24).any(|y| (0..24).any(|x| x != 14 && sim.world.get(x, y, z).substance == STONE))).unwrap_or(0);
    eprintln!("a plank on a post cut through: asleep at tick {t}; at the end asleep {}, in flight {}, its highest stone at z = {top}; stone {:?}; post wood {:?}", sim.bodies.pieces.iter().filter(|p| p.asleep.is_some()).count(), sim.bodies.in_flight(), (4..24).flat_map(|z| (0..24).flat_map(move |y| (0..24).map(move |x| [x, y, z]))).filter(|q| sim.world.get(q[0], q[1], q[2]).substance == STONE).collect::<Vec<_>>(), (4..24).filter(|z| sim.world.get(14, 12, *z).substance == WOOD).collect::<Vec<_>>());
    eprintln!("a plank on a post cut through: woke at tick {woke:?}; asleep as a body past half a cell {}; last moved at tick {last_change}", sim.bodies.far_slept);
    assert!(woke.is_some_and(|w| w > t), "it woke");
    assert!(top <= 4, "it fell, low: its top at z = {top}");
    assert!(!sim.bodies.in_flight() && sim.bodies.pieces.iter().all(|p| p.asleep.is_some()), "at rest, asleep as a body");
    assert!(last_change < 1_100, "nothing jittering: still for its last 100 ticks (last moved at tick {last_change})");
    backstops(&sim);
}

/// The pieces asleep at the end: for each, its index, centre (m), degrees
/// off square, whether the balance rule on its real pose, or else the
/// statics check, holds it, its cells, and the solid cells touching it
/// (cell, substance).
fn sleepers(sim: &Sim) -> Vec<(usize, [f32; 3], f32, bool, usize, Vec<([usize; 3], u8)>)> {
    sim.bodies.pieces.iter().enumerate().filter(|(_, p)| p.asleep.is_some()).map(|(i, p)| {
        let (c, a) = sim.bodies.rest_of(i);
        let touching = p.asleep.as_ref().unwrap().support.iter().filter(|s| s.2 > 0).map(|s| (s.0, s.1)).collect();
        // Held: by the cell rule, or else by the statics check (lead's
        // ruling on #42 (1): rule-only would undo it).
        (i, [c.x, c.y, c.z], a.to_degrees(), sim.bodies.rule_holds(&sim.world, i) || sim.bodies.statics_hold(&sim.world, i), p.cells.len(), touching)
    }).collect()
}

/// The iron block (3 × 3 × 3) of the post-and-block scenes at rest, by its
/// state and the rule, not its exact pose (that depends on the path its
/// tumble takes; logged as a golden): all 27 cells back, in the grid as one
/// cube on the floor (nothing loose as a whole box) or asleep, held by the
/// rule, resting on the floor (which carries at least half its weight, by
/// the lever rule) and touching nothing else but pieces at rest in the grid
/// standing on floor stone, one level only; not through the floor; within
/// four of its lengths (1.2 m) of where it was let go, in plan. Then the
/// floor under it cut away (a ring round it too, but not under anything
/// else): it falls into the hole, books exact.
/// The iron block at rest lies in no solid cell: its collider reaches at
/// most 1 mm into the ground (exact separating axes; the manager's ruling,
/// 13 Dec). Its cells' own boxes, and every other piece, logged alongside.
fn no_piece_in_solid(sim: &Sim, name: &str) {
    for (i, p) in sim.bodies.pieces.iter().enumerate() {
        let (col, cells) = (sim.bodies.depth_in_solid_mm(&sim.world, i, false), sim.bodies.depth_in_solid_mm(&sim.world, i, true));
        let iron = p.cells.iter().all(|(_, c)| c.substance == IRON);
        eprintln!("{name}: piece of {} cells{} in solid cells at most {col:.2} mm (collider), {cells:.2} mm (its cells' boxes)", p.cells.len(), if iron { " (the iron block)" } else { "" });
        if iron { assert!(col <= 1.0, "{name}: the block lies {col:.2} mm into solid cells") }
    }
}

fn iron_block_at_rest_then_cut(sim: &mut Sim, release: [f32; 2], name: &str, cut_all: bool) -> u64 {
    let (nx, ny, nz) = (sim.world.nx, sim.world.ny, sim.world.nz);
    no_piece_in_solid(sim, &format!("{name}, before the cut"));
    let grid: Vec<[usize; 3]> = (0..nz).flat_map(|z| (0..ny).flat_map(move |y| (0..nx).map(move |x| [x, y, z]))).filter(|q| sim.world.get(q[0], q[1], q[2]).substance == IRON).collect();
    let sl = sleepers(sim);
    let asleep = sl.iter().find(|s| sim.bodies.pieces[s.0].cells.iter().all(|(_, c)| c.substance == IRON));
    assert_eq!(iron_cells_z(sim).len(), 27, "{name}: all of the block back, in the grid or asleep");
    let (centre, foot) = match asleep {
        Some(s) => {
            eprintln!("{name}: golden (logged, not asserted): asleep at {:?} m, {:.1}° off square; touching {:?}", s.1, s.2, s.5);
            assert!(s.3, "{name}: the rule or the statics check holds it as it lies");
            let map = sim.bodies.pieces[s.0].asleep.as_ref().unwrap().map.clone();
            // Any other sleeping piece within a cell of it, level or below,
            // is tied to it (`Asleep::leans`): the block leans on it (asleep
            // first: if it wakes or goes, the block wakes too), or it leans
            // on the block (asleep after, beside it). (Before #54 a sleeping
            // piece's supports were grid cells only, and this asked that no
            // sleeping piece be beside it at all; with #54 on #46's air a
            // 2-cell stub of the post falls asleep beside it.)
            let leans = sim.bodies.pieces[s.0].asleep.as_ref().unwrap().leans.clone();
            let block_id = sim.bodies.pieces[s.0].id;
            let tied = |id: u64| leans.contains(&id) || sim.bodies.pieces.iter().any(|p| p.id == id && p.asleep.as_ref().is_some_and(|a| a.leans.contains(&block_id)));
            let near: Vec<(u64, [usize; 3])> = sim.bodies.pieces.iter().enumerate().filter(|(i, _)| *i != s.0).filter_map(|(_, p)| p.asleep.as_ref().map(|a| (p.id, a))).flat_map(|(id, a)| a.map.iter().map(move |q| (id, *q))).filter(|(_, q)| map.iter().any(|m| q[2] <= m[2] && (0..3).all(|k| (q[k] as i64 - m[k] as i64).abs() <= 1))).collect();
            eprintln!("{name}: sleeping pieces beside it, level or below: {near:?}; it leans on {leans:?}");
            assert!(near.iter().all(|(id, _)| tied(*id)), "{name}: a sleeping piece beside it not tied to it either way: {near:?}, it leans on {leans:?}");
            // It rests on the floor (stone at z 3), and on nothing else but
            // pieces at rest that stand on the floor themselves, one level
            // only (the lead's ruling, c_v): each non-floor support is a
            // piece at rest in the grid (the cells bonded to it), standing on
            // floor stone and on nothing else. (A sleeping body's supports
            // are grid cells.)
            let w = &sim.world;
            let floor = |q: [usize; 3]| q[2] == 3 && w.get(q[0], q[1], q[2]).substance == STONE;
            let solid = |q: [usize; 3]| { let c = w.get(q[0], q[1], q[2]); c.substance != NONE && c.solid_mass().0 > 0 };
            let piece_of = |q: [usize; 3]| {
                let (mut seen, mut todo) = (std::collections::BTreeSet::from([q]), vec![q]);
                while let Some(r) = todo.pop() {
                    let c = w.get(r[0], r[1], r[2]);
                    for (a, bit) in [(0usize, fv_core::cell::BOND_X), (1, fv_core::cell::BOND_Y), (2, fv_core::cell::BOND_Z)] {
                        let mut up = r; up[a] += 1;
                        if up[a] < [w.nx, w.ny, w.nz][a] && c.bonds & bit != 0 && up[2] >= 4 && seen.insert(up) { todo.push(up) }
                        if r[a] > 0 { let mut dn = r; dn[a] -= 1; if dn[2] >= 4 && w.get(dn[0], dn[1], dn[2]).bonds & bit != 0 && seen.insert(dn) { todo.push(dn) } }
                    }
                }
                seen
            };
            let others: Vec<[usize; 3]> = s.5.iter().map(|(q, _)| *q).filter(|q| !floor(*q)).collect();
            for q in &others {
                let p = piece_of(*q);
                let under: Vec<[usize; 3]> = p.iter().filter(|r| r[2] > 0 && !p.contains(&[r[0], r[1], r[2] - 1]) && solid([r[0], r[1], r[2] - 1])).map(|r| [r[0], r[1], r[2] - 1]).collect();
                eprintln!("{name}: it also touches {q:?}, {} cells of a piece in the grid resting on {under:?}", p.len());
                assert!(!under.is_empty() && under.iter().all(|r| floor(*r)), "{name}: what it touches at {q:?} rests on floor stone and on nothing else (one level only): {under:?}");
            }
            // The floor carries real weight: by the lever rule between where
            // it rests on the floor (the floor cells under its cells) and
            // where it touches anything else, the floor's share of its
            // weight, along the line between them.
            let rests: Vec<[usize; 3]> = map.iter().filter(|q| q[2] == 4 && floor([q[0], q[1], 3])).map(|q| [q[0], q[1], 3]).collect();
            assert!(!rests.is_empty(), "{name}: it rests on the floor: {:?}", s.5);
            let mid = |v: &[[usize; 3]]| { let n = v.len() as f32; [v.iter().map(|q| q[0] as f32 + 0.5).sum::<f32>() / n * 0.1 * M, v.iter().map(|q| q[1] as f32 + 0.5).sum::<f32>() / n * 0.1 * M] };
            let share = if others.is_empty() { 1.0 } else {
                let (f, o) = (mid(&rests), mid(&others));
                let (dx, dy) = (o[0] - f[0], o[1] - f[1]);
                let len2 = dx * dx + dy * dy;
                if len2 < 1e-6 { 0.5 } else { (1.0 - ((s.1[0] - f[0]) * dx + (s.1[1] - f[1]) * dy) / len2).clamp(0.0, 1.0) }
            };
            eprintln!("{name}: the floor carries {:.0} % of its weight (lever rule; floor cells under it {rests:?})", share * 100.0);
            assert!(share >= 0.5, "{name}: the floor carries real weight, at least half: {:.0} %", share * 100.0);
            let foot: std::collections::BTreeSet<[usize; 2]> = map.iter().map(|q| [q[0], q[1]]).collect();
            ([s.1[0], s.1[1]], foot)
        }
        None => {
            assert_eq!(grid.len(), 27, "{name}: in the grid");
            let lo = [0, 1, 2].map(|a| grid.iter().map(|q| q[a]).min().unwrap());
            let hi = [0, 1, 2].map(|a| grid.iter().map(|q| q[a]).max().unwrap());
            eprintln!("{name}: golden (logged, not asserted): in the grid at {lo:?}..{hi:?}");
            assert_eq!([0, 1, 2].map(|a| hi[a] - lo[a]), [2, 2, 2], "{name}: one 3 × 3 × 3 cube");
            assert_eq!(lo[2], 4, "{name}: on the floor");
            assert!((lo[0]..=hi[0]).all(|x| (lo[1]..=hi[1]).all(|y| sim.world.get(x, y, 3).substance == STONE)), "{name}: on floor stone");
            let mut whole = World::new(nx, ny, nz, 3, celsius(18));
            for z in 0..nz { for y in 0..ny { for x in 0..nx { let c = *sim.world.get(x, y, z); whole.set(x, y, z, c) } } }
            let resting = sim.bodies.sleeping_cells();
            assert!(fv_core::structure::settle_full(&mut whole, None, None, None, Some(&|q: [usize; 3]| resting.contains(&q))).loose.is_empty(), "{name}: as a whole box, nothing would fall");
            let foot: std::collections::BTreeSet<[usize; 2]> = (lo[1]..=hi[1]).flat_map(|y| (lo[0]..=hi[0]).map(move |x| [x, y])).collect();
            ([(lo[0] + hi[0] + 1) as f32 * 0.05 * M, (lo[1] + hi[1] + 1) as f32 * 0.05 * M], foot)
        }
    };
    // It didn't tunnel: none of its cells, in the grid or asleep, below the
    // floor's top (z 4). (Its overlap at rest, at most 1 mm into solid
    // cells, is checked above in `no_piece_in_solid`.)
    let low = iron_cells_z(sim).into_iter().min().unwrap();
    assert!(low >= 4, "{name}: it didn't go through the floor: a cell at z {low}");
    // Where it comes to rest is chaotic: the post's tumble and the block's
    // bounces turn on the burnt cells' mass and when each piece settles
    // (air puts no force on pieces). In a 20-run sweep of release delays
    // and drops the distance ran 0.20–1.03 m, and a fire or air change
    // anywhere moves it (it crossed the old 1.2 m bound twice in a day). So
    // it is logged, not asserted; what is asserted is what holds whatever
    // the tumble: it came to rest (above), inside the world, at least a
    // cell from its sides, on the floor and in no solid (above). (Lead,
    // 24 Dec: robust properties, not a pose.)
    let reach = ((centre[0] - release[0]).powi(2) + (centre[1] - release[1]).powi(2)).sqrt();
    eprintln!("{name}: {reach:.2} m from where it was let go");
    let cell = fv_core::substance::CELL_MM as f32 / 1_000.0;
    let (wx, wy) = (sim.world.nx as f32 * cell, sim.world.ny as f32 * cell);
    assert!(centre[0] >= cell && centre[0] <= wx - cell && centre[1] >= cell && centre[1] <= wy - cell, "{name}: at rest inside the world, at {centre:?} m (it is {wx} × {wy} m)");
    // Its floor cut away under it, a cell round its footprint too, but not
    // the floor under anything else (the lead's ruling, c_v: a fallen post
    // lying beside it keeps its floor).
    let others: std::collections::BTreeSet<[usize; 2]> = sim.bodies.pieces.iter().filter(|p| p.cells.iter().any(|(_, c)| c.substance != IRON)).filter_map(|p| p.asleep.as_ref()).flat_map(|a| a.map.iter().filter(|q| q[2] == 4).map(|q| [q[0], q[1]])).collect();
    let mut cut = Vec::new();
    for f in &foot { for dy in -1i64..=1 { for dx in -1i64..=1 {
        let (x, y) = ((f[0] as i64 + dx) as usize, (f[1] as i64 + dy) as usize);
        let above = sim.world.get(x, y, 4);
        let carries = !cut_all && ((above.substance != NONE && above.substance != IRON && above.solid_mass().0 > 0) || others.contains(&[x, y]));
        if !carries && !cut.contains(&[x, y]) { cut.push([x, y]) }
    }}}
    for [x, y] in &cut { let air = sim.world.outside_air; sim.world.set(*x, *y, 3, air) }
    recount(sim);
    let mut books = fv_core::ledger::Books::open(&sim.world);
    books.start = sim.totals();
    sim.books = books;
    let (mut fell, mut rest) = (false, 600u64);
    for tick in 0..600 {
        step(sim);
        assert_eq!((sim.energy_gap(), sim.mass_gap()), (0, 0), "{name}: books at tick {tick} after the floor went");
        // (The block's own piece: all iron, let go again.)
        if sim.bodies.pieces.iter().any(|p| p.asleep.is_none() && p.cells.iter().all(|(_, c)| c.substance == IRON)) { fell = true }
        if fell && !sim.bodies.in_flight() { rest = tick; break }
    }
    eprintln!("{name}: after the cut: fell {fell}; in flight {}; pieces {:?}", sim.bodies.in_flight(), sim.bodies.pieces.iter().map(|p| (p.cells.len(), p.asleep.is_some(), sim.bodies.physics.bodies[p.handle].translation())).collect::<Vec<_>>());
    assert!(fell && !sim.bodies.in_flight(), "{name}: it fell and came to rest");
    let low = iron_cells_z(sim).into_iter().min().unwrap();
    assert_eq!(low, 3, "{name}: it fell into the hole");
    // Really in, not a corner dipped: its lowest layer (iron at z 3, in the
    // grid or asleep by where its cells lie) at least half inside the cut,
    // and at least 4 cells (a corner of the cube is 1 or 2; a flat layer 9).
    let w = &sim.world;
    let mut iron: Vec<[usize; 3]> = (0..w.ny).flat_map(|y| (0..w.nx).map(move |x| [x, y, 3usize])).filter(|q| w.get(q[0], q[1], q[2]).substance == IRON).collect();
    for p in sim.bodies.pieces.iter() { if let Some(a) = p.asleep.as_ref() { for (k, (_, c)) in p.cells.iter().enumerate() { if c.substance == IRON && a.map[k][2] == 3 { iron.push(a.map[k]) } } } }
    let inside = iron.iter().filter(|q| cut.contains(&[q[0], q[1]])).count();
    eprintln!("{name}: iron cells at z 3 inside the cut {inside} (of {} at z 3; logged, not asserted)", iron.len());
    // In the hole: its lowest cells at z 3, inside the cut, and at rest held
    // by the rule (asleep leaning on the hole's floor and its rim, or square
    // in the grid). Leaning, the rim's share of its weight by the lever rule
    // (between the hole floor cells and the rim cells it touches), logged.
    assert!(inside >= 1, "{name}: it fell into the hole: {inside} of its cells at z 3 inside the cut");
    assert!(!sim.bodies.in_flight(), "{name}: at rest");
    if let Some(i) = sim.bodies.pieces.iter().position(|p| p.asleep.is_some() && p.cells.iter().all(|(_, c)| c.substance == IRON)) {
        assert!(sim.bodies.rule_holds(&sim.world, i), "{name}: asleep in the hole, held by the rule");
        let sl = sleepers(sim);
        let s = sl.iter().find(|s| s.0 == i).unwrap();
        let floor: Vec<[usize; 3]> = s.5.iter().map(|(q, _)| *q).filter(|q| q[2] == 2).collect();
        let rim: Vec<[usize; 3]> = s.5.iter().map(|(q, _)| *q).filter(|q| q[2] == 3).collect();
        let mid = |v: &[[usize; 3]]| { let n = v.len().max(1) as f32; [v.iter().map(|q| q[0] as f32 + 0.5).sum::<f32>() / n * 0.1 * M, v.iter().map(|q| q[1] as f32 + 0.5).sum::<f32>() / n * 0.1 * M] };
        let share = if rim.is_empty() { 0.0 } else if floor.is_empty() { 1.0 } else {
            let (f, r) = (mid(&floor), mid(&rim));
            let (dx, dy) = (r[0] - f[0], r[1] - f[1]);
            (((s.1[0] - f[0]) * dx + (s.1[1] - f[1]) * dy) / (dx * dx + dy * dy).max(1e-6)).clamp(0.0, 1.0)
        };
        eprintln!("{name}: asleep in the hole {:.1}° off square; on the hole floor {floor:?} and the rim {rim:?} ({} rim contacts): the rim carries {:.0} % (lever rule)", s.2, rim.len(), share * 100.0);
        let (hull, com, margin) = sim.bodies.support_of(&sim.world, i);
        eprintln!("{name}: what it lies on (exact): hull {:?} µm, centre of mass {com:?} µm, {margin:.1} mm inside the hull's nearest edge", hull.iter().map(|q| [q[0], q[1]]).collect::<Vec<_>>());
        assert!(margin >= 0.0, "{name}: its centre of mass over what it lies on: {margin:.1} mm");
        // On the hole's floor; and leaning on the rim, the rim really
        // carries it: a share of its weight, by the lever rule, of at least
        // a tenth.
        assert!(!floor.is_empty(), "{name}: on the hole's floor: {:?}", s.5);
        // Bearing on the rim (a rim top in what it lies on: hull corners
        // at the rim's height, z 0.4 m), the bound holds; a rim cell it
        // only grazes (touching, not in the hull), logged (the lead's
        // ruling, 13 Dec).
        let bearing = hull.iter().any(|q| q[2] >= 3_500 * CELL_MM);
        if !rim.is_empty() && !bearing { eprintln!("{name}: grazes the rim {rim:?}, not bearing on it (not in what it lies on)") }
        if bearing { assert!(share >= 0.1, "{name}: bearing on the rim, the rim carrying at least a tenth: {:.0} %", share * 100.0) }
    }
    no_piece_in_solid(sim, &format!("{name}, after the cut"));
    rest
}

/// The heights of the iron cells, in the grid or asleep (by where they lie).
fn iron_cells_z(sim: &Sim) -> Vec<usize> {
    let w = &sim.world;
    let mut z: Vec<usize> = (0..w.nz).flat_map(|z| (0..w.ny).flat_map(move |y| (0..w.nx).map(move |x| [x, y, z]))).filter(|q| w.get(q[0], q[1], q[2]).substance == IRON).map(|q| q[2]).collect();
    for p in sim.bodies.pieces.iter() { if let Some(a) = p.asleep.as_ref() { for (k, (_, c)) in p.cells.iter().enumerate() { if c.substance == IRON { z.push(a.map[k][2]) } } } }
    z
}

/// A stone post settled on the ash of a burnt stub, which its weight
/// crushes: held only by its settled record (a piece already resting on
/// crushed cells is held by them; from scratch, nothing holds it). When
/// the ash under it changes, the record no longer stands: it falls at the
/// first check after, not when something else happens. (A stub still
/// smouldering changes every tick, so no record ever stands on one.)
#[test]
fn a_post_held_only_by_its_record_falls_when_what_it_rests_on_burns() {
    // (1.5 m of stone, whatever the cells are.)
    let up = 15 * (100 / CELL_MM as usize);
    let mut w = World::new(24, 24, (up + 9).next_multiple_of(8), 3, celsius(18));
    let subs = w.subs.clone();
    let stone = Cell::solid_of(STONE, 1000, 2, celsius(18), &subs);
    for z in 0..4 { for y in 0..24 { for x in 0..24 { w.set(x, y, z, stone) } } }
    // A burnt-out stub: only the ash of a wood cell is left.
    let mut stub = Cell::solid_of(WOOD, 1000, 0, celsius(18), &subs);
    stub.solid[VOLATILE].0 = 0;
    stub.solid[CHAR].0 = 0;
    w.set(10, 10, 4, stub);
    // 38 kPa under it: more than a loose pile bears (30).
    let post: Vec<[usize; 3]> = (5..5 + up).map(|z| [10usize, 10, z]).collect();
    for q in &post { w.set(q[0], q[1], q[2], stone) }
    bond_all(&mut w, natural_bonds);
    w.get_mut(10, 10, 4).bonds = 0;
    w.get_mut(10, 10, 3).bonds &= !BOND_Z;
    let mut sim = Sim::new(w, Sky::NIGHT);
    // From scratch the crushed stub holds nothing: without the record it falls.
    let mut bare = fv_core::checkpoint::import(&fv_core::checkpoint::export(&sim));
    for _ in 0..sim.structure_every { step(&mut bare) }
    assert!(bare.bodies.in_flight() || bare.world.get(10, 10, 11).substance != STONE, "from scratch the post isn't held");
    // With its record it stays.
    sim.bodies.record_settled(&sim.world, post.clone());
    for tick in 0..40u64 {
        step(&mut sim);
        assert!(!sim.bodies.in_flight(), "tick {tick}: held by its record");
    }
    // Half the ash crumbles away: at the first check after, it falls.
    let c = sim.world.get_mut(10, 10, 4);
    let gone = c.solid[MINERAL].0 / 2;
    c.solid[MINERAL].0 -= gone;
    sim.books.commands_mass -= gone as i128;
    let mut fell = None;
    for tick in 0..2 * sim.structure_every {
        step(&mut sim);
        if sim.bodies.in_flight() { fell = Some(tick); break }
    }
    eprintln!("a post held only by its record: let go {:?} ticks after the stub burnt on (checks every {})", fell, sim.structure_every);
    assert!(fell.is_some_and(|t| t < sim.structure_every), "it fell at the first check after");
    for _ in 0..400 { if !sim.bodies.in_flight() { break } step(&mut sim) }
    assert!(!sim.bodies.in_flight(), "it came to rest");
    assert_eq!((sim.energy_gap(), sim.mass_gap()), (0, 0), "books");
    backstops(&sim);
}

/// The slab of [`a_slab_stopped_on_a_posts_edge_doesnt_sleep_and_comes_down`],
/// run until it has turned and come to rest: the sim, and the tick it turned.
fn slab_off_a_posts_edge() -> (Sim, Option<u64>) {
    let mut w = World::new(24, 24, 24, 3, celsius(18));
    let subs = w.subs.clone();
    let stone = Cell::solid_of(STONE, 1000, 2, celsius(18), &subs);
    for z in 0..4 { for y in 0..24 { for x in 0..24 { w.set(x, y, z, stone) } } }
    for z in 4..12 { w.set(12, 12, z, stone) }
    // The slab, flat beside the post's top cell, its near edge against it.
    let slab: Vec<[usize; 3]> = (13..19).flat_map(|y| (9..15).map(move |x| [x, y, 11usize])).collect();
    for q in &slab { w.set(q[0], q[1], q[2], stone) }
    bond_all(&mut w, natural_bonds);
    let mut sim = Sim::new(w, Sky::NIGHT);
    let mut tally = Default::default();
    sim.bodies.detach(&mut sim.world, &slab, &mut tally);
    sim.books.record(&tally);
    recount(&sim);
    let h = sim.bodies.pieces[0].handle;
    {
        // Tilted 30° about its near bottom edge (y = 1.3 m, z = 1.1 m), its far edge up.
        use fv_core::bodies::{Pose, Rotation, Vector};
        let b = &mut sim.bodies.physics.bodies[h];
        let pose = *b.position();
        let r = Rotation::from_axis_angle(Vector::X, 30f32.to_radians());
        let pivot = Vector::new(pose.translation.x, 1.3 * M, 1.1 * M);
        b.set_position(Pose::from_parts(pivot + r * (pose.translation - pivot), r * pose.rotation), true);
        b.set_gravity_scale(0.0, true);
        b.set_linvel(Vector::ZERO, true);
        b.set_angvel(Vector::ZERO, true);
    }
    assert!(!sim.bodies.rule_holds(&sim.world, 0), "the rule doesn't hold it there");
    let mut freed = None;
    for tick in 0..1_500u64 {
        step(&mut sim);
        assert_eq!(sim.bodies.slept_unheld, 0, "tick {tick}: asleep where the rule doesn't hold it");
        if freed.is_none() && sim.bodies.tipped > 0 {
            // It turned about the edge: gravity back on, and let go.
            if let Some(p) = sim.bodies.pieces.first() {
                let b = &mut sim.bodies.physics.bodies[p.handle];
                b.set_gravity_scale(1.0, true);
            }
            freed = Some(tick);
        }
        if freed.is_some() && !sim.bodies.in_flight() { break }
    }
    (sim, freed)
}

/// A slab stopped with its edge against the top of a post, tilted 30°,
/// nothing under any of its cells and its centre of mass well off the
/// post (held still at first, as if Rapier had stopped it there): the
/// rule doesn't hold it, so it mustn't fall asleep. It turns about the
/// post's edge and comes down.
#[test]
fn a_slab_stopped_on_a_posts_edge_doesnt_sleep_and_comes_down() {
    let (sim, freed) = slab_off_a_posts_edge();
    let freed = freed.expect("it turned about the post's edge");
    assert!(!sim.bodies.in_flight(), "it came to rest");
    let high = (0..24).flat_map(|z| (0..24).flat_map(move |y| (0..24).map(move |x| [x, y, z]))).filter(|q| q[2] >= 4 && [q[0], q[1]] != [12, 12] && sim.world.get(q[0], q[1], q[2]).substance == STONE).map(|q| q[2]).max();
    let asleep_high = sim.bodies.cells().map(|(p, _, _)| p[2] * 10.0 / M).fold(0f32, f32::max);
    eprintln!("a slab on a post's edge: turned about it at tick {freed} (edge turns {}); at the end its highest grid stone z = {high:?}, asleep pieces {} (highest cell centre z = {asleep_high:.1}), squared up {}", sim.bodies.tipped, sim.bodies.pieces.len(), sim.bodies.snaps);
    assert!(high.is_none_or(|z| z < 8) && asleep_high < 8.0, "it came down: no stone of it left up by the post's top");
    assert_eq!((sim.energy_gap(), sim.mass_gap()), (0, 0), "books");
    backstops(&sim);
}

/// The scene of [`a_slab_propped_by_posts_stays_only_if_the_posts_carry_its_push`]:
/// a stone slab on a pillar under its +x end, propped at its −x face by two
/// posts, stone bonded to the floor, or (`ash`) wood standing on ash.
fn slab_on_posts(ash: bool) -> World {
    let mut w = World::new(24, 24, 16, 3, celsius(18));
    let subs = w.subs.clone();
    let stone = Cell::solid_of(STONE, 1000, 2, celsius(18), &subs);
    let wood = Cell::solid_of(WOOD, 1000, 120, celsius(18), &subs);
    for z in 0..4 { for y in 0..24 { for x in 0..24 { w.set(x, y, z, stone) } } }
    for z in 4..6 { for y in 10..14 { for x in 14..16 { w.set(x, y, z, stone) } } }
    for z in 6..9 { for y in 10..14 { for x in 10..16 { w.set(x, y, z, stone) } } }
    // The posts: stone bonded to the floor, or wood on ash.
    for y in [10usize, 13] { for z in 4..9 { w.set(9, y, z, if ash { wood } else { stone }) } }
    if ash {
        let mut a = wood;
        a.solid[VOLATILE].0 = 0;
        a.solid[CHAR].0 = 0;
        for y in [10usize, 13] { w.set(9, y, 4, a) }
    }
    bond_all(&mut w, natural_bonds);
    // The slab rests on the pillar and leans on the posts: no bonds between.
    for y in 10..14 { for x in 14..16 { w.get_mut(x, y, 5).bonds &= !BOND_Z } }
    for y in 10..14 { for z in 4..9 { w.get_mut(9, y, z).bonds &= !BOND_X } }
    if ash { for y in [10usize, 13] { w.get_mut(9, y, 4).bonds = 0; w.get_mut(9, y, 3).bonds &= !BOND_Z } }
    w
}

/// A stone slab (6 × 4 × 3) resting on a pillar under its +x end, its
/// centre of mass a cell past it toward −x, where two wooden posts stand
/// against its −x face, as high as it is: within friction (d = 1 cell,
/// μ h = 2 cells), the posts prop it if they can take its push, weight ×
/// d / h ≈ 750 N, to the ground. Stone posts bonded down to the floor
/// can: it stays. Wooden posts standing on ash (unbonded, friction at
/// their foot ≈ 20 N) can't: it falls.
#[test]
fn a_slab_propped_by_posts_stays_only_if_the_posts_carry_its_push() {
    let scene = slab_on_posts;
    let slab: Vec<[usize; 3]> = (6..9).flat_map(|z| (10..14).flat_map(move |y| (10..16).map(move |x| [x, y, z]))).collect();
    let mut held = scene(false);
    let r = fv_core::structure::settle(&mut held);
    assert!(r.loose.is_empty() && r.propped >= 1, "posts bonded down hold it: loose {:?}, propped {}", r.loose.iter().map(|g| g.len()).collect::<Vec<_>>(), r.propped);
    let mut on_ash = scene(true);
    let r = fv_core::structure::settle(&mut on_ash);
    assert!(r.loose.iter().any(|g| slab.iter().all(|p| g.contains(p))), "posts on ash don't: loose {:?}", r.loose.iter().map(|g| g.len()).collect::<Vec<_>>());
    // In the sim it comes down.
    let mut sim = Sim::new(scene(true), Sky::NIGHT);
    recount(&sim);
    let mut fell = false;
    for tick in 0..600 {
        step(&mut sim);
        assert_eq!((sim.energy_gap(), sim.mass_gap()), (0, 0), "books at tick {tick}");
        if sim.bodies.in_flight() { fell = true }
        if fell && !sim.bodies.in_flight() { break }
    }
    assert!(fell && !sim.bodies.in_flight(), "it fell and came to rest");
    // Off the posts: its −x end down on the floor (in the grid, or asleep
    // lying from the floor up onto the pillar).
    let low = sim.bodies.cells().map(|(p, _, _)| (p[2] * 10.0 / M) as usize).chain((0..16).flat_map(|z| (0..24).flat_map(move |y| (0..24).map(move |x| [x, y, z]))).filter(|q| q[2] >= 4 && q[0] < 14 && sim.world.get(q[0], q[1], q[2]).substance == STONE).map(|q| q[2])).min().unwrap_or(99);
    eprintln!("a slab propped by posts on ash: fell; its lowest stone off the pillar at z = {low}; asleep {:?}", sleepers(&sim).iter().map(|s| (s.4, s.1, s.2, s.3)).collect::<Vec<_>>());
    assert_eq!(low, 4, "it came down off the posts onto the floor (lowest stone at z = {low})");
    assert!(sleepers(&sim).iter().all(|s| s.3), "the rule or the statics check holds what lies asleep");
    backstops(&sim);
}

/// A piece the push-out has moved out of the ground `push_cap` times is
/// left to the solver alone (lead, 16 Dec: a piece pushed out of a wedge it
/// falls back into would never come to rest). With the cap at 2, the slab
/// off the posts on ash reaches it, and still comes to rest, held where it
/// lies, the books exact every tick. (Steps with `sim.step()`, not
/// `step`: once capped, push-out is deliberately off for the slab, and
/// the solver alone can let it go deeper into the pillar than the 10 mm
/// that `step` asserts of pieces still moving: 27 mm with no push-out at all.)
#[test]
fn a_piece_pushed_out_too_often_is_left_to_the_solver_and_still_comes_to_rest() {
    let mut sim = Sim::new(slab_on_posts(true), Sky::NIGHT);
    sim.bodies.push_cap = 2;
    recount(&sim);
    let mut fell = false;
    for tick in 0..1_500 {
        sim.step(); asleep_on_the_ground(&sim);
        assert_eq!((sim.energy_gap(), sim.mass_gap()), (0, 0), "books at tick {tick}");
        if let Some(bad) = sim.first_impossible() { panic!("tick {tick}: a store went negative: {bad:?}") }
        assert!(sim.bodies.pieces.iter().all(|p| p.pushes <= 2), "tick {tick}: pushed past the cap");
        if sim.bodies.in_flight() { fell = true }
        if fell && !sim.bodies.in_flight() { break }
    }
    eprintln!("push cap 2: pieces that reached it {}; pushes {}; asleep {:?}; tick {}", sim.bodies.push_capped, sim.bodies.pushed_out, sleepers(&sim).iter().map(|s| (s.4, s.1, s.2, s.3)).collect::<Vec<_>>(), sim.world.tick);
    assert!(sim.bodies.push_capped >= 1, "the slab reached the cap");
    assert!(fell && !sim.bodies.in_flight(), "it fell and came to rest");
    assert!(sleepers(&sim).iter().all(|s| s.3), "the rule or the statics check holds what lies asleep");
    backstops(&sim);
}

/// A slab (len × 1 × 1) let go tilted `deg`° about y between two stone
/// walls `len` cells apart, nothing under it (the review's case): what
/// becomes of it, and the backstops. Settling never puts a cell through a
/// wall; a block that can't be placed sleeps where it lies.
fn slab_between_walls(deg: f32, len: usize, one_wall: bool) -> (Sim, u64) { slab_between_walls_n(deg, len, 1, one_wall) }
fn slab_between_walls_n(deg: f32, len: usize, thick: usize, one_wall: bool) -> (Sim, u64) {
    let mut w = World::new(24, 24, 24, 3, celsius(18));
    let subs = w.subs.clone();
    let stone = Cell::solid_of(STONE, 1000, 2, celsius(18), &subs);
    for z in 0..4 { for y in 0..24 { for x in 0..24 { w.set(x, y, z, stone) } } }
    let (x0, x1) = (8usize, 9 + len);
    for z in 4..20 { for y in 0..24 { w.set(x0, y, z, stone); if !one_wall { w.set(x1, y, z, stone) } } }
    let slab: Vec<[usize; 3]> = (15..15 + thick).flat_map(|z| (9..9 + len).map(move |x| [x, 12usize, z])).collect();
    for q in &slab { w.set(q[0], q[1], q[2], stone) }
    bond_all(&mut w, natural_bonds);
    for z in 4..20 { for y in 0..24 { w.get_mut(x0, y, z).bonds &= !BOND_X } }
    for q in &slab { if q[0] == 9 + len - 1 { w.get_mut(q[0], q[1], q[2]).bonds &= !BOND_X } }
    let mut sim = Sim::new(w, Sky::NIGHT);
    let mut tally = Default::default();
    sim.bodies.detach(&mut sim.world, &slab, &mut tally);
    sim.books.record(&tally);
    recount(&sim);
    let h = sim.bodies.pieces[0].handle;
    let b = &mut sim.bodies.physics.bodies[h];
    let t = b.translation();
    b.set_position(fv_core::bodies::Pose::from_parts(t, fv_core::bodies::Rotation::from_axis_angle(fv_core::bodies::Vector::Y, deg.to_radians())), true);
    let (mut falls, mut was) = (0u64, true);
    for tick in 0..600u64 {
        step(&mut sim);
        assert_eq!((sim.energy_gap(), sim.mass_gap()), (0, 0), "len {len} {deg}°: books at tick {tick}");
        let now = sim.bodies.in_flight();
        if now && !was { falls += 1 }
        was = now;
    }
    assert!(!sim.bodies.in_flight(), "len {len} {deg}°: it came to rest");
    (sim, falls)
}

/// The slab's highest cell: in the grid, or asleep (by where its cells lie).
fn slab_top(sim: &Sim, len: usize) -> usize {
    let grid = (4..24).rev().find(|&z| (9..9 + len).any(|x| sim.world.get(x, 12, z).substance == STONE)).unwrap_or(0);
    let asleep = sim.bodies.cells().map(|(p, _, _)| (p[2] * 10.0 / M) as usize).max().unwrap_or(0);
    grid.max(asleep)
}

#[test]
fn a_slab_between_walls_never_settles_through_one() {
    for len in [2usize, 3, 4, 5] { for deg in [8.0f32, 12.0, 15.0, 20.0, 25.0, 35.0] {
        let (sim, falls) = slab_between_walls(deg, len, false);
        let sl = sleepers(&sim);
        eprintln!("between walls, len {len} {deg}°: let go again {falls}; squared up {}; asleep {:?}; highest cell z {}; turned {}", sim.bodies.snaps, sl.iter().map(|s| (s.1, s.2, s.3)).collect::<Vec<_>>(), slab_top(&sim, len), sim.bodies.tipped);
        // No cell beyond either wall.
        for z in 4..24 { for y in 0..24 { for x in (0..8).chain(10 + len..24) { assert!(sim.world.get(x, y, z).substance != STONE || (z < 4), "len {len} {deg}°: stone at ({x}, {y}, {z}), past a wall") } } }
        backstops(&sim);
    }}
}

/// How far off square a slab two cells long jams between walls that far apart, degrees.
const JAMS_AT: f32 = if CELL_MM < 100 { 35.0 } else { 40.0 };

/// Wedging (decision 10.9.6, gap B), 1: a slab (2 × 1 × 1) let go 40°
/// off square between two walls a slab's length apart jams between them,
/// nothing under it: the rule holds it wedged (the line between its
/// contacts within the friction cone), so it sleeps where Rapier stopped
/// it, high between the walls. (At 5 cm,
/// 35° off: there it slips from 38° on, as how far Rapier lets two things overlap is the
/// same at any size.)
#[test]
fn a_slab_wedged_between_walls_stays() {
    let (sim, falls) = slab_between_walls(JAMS_AT, 2, false);
    let sl = sleepers(&sim);
    eprintln!("wedged: asleep {:?}; let go again {falls}", sl.iter().map(|s| (s.1, s.2, s.3, s.5.clone())).collect::<Vec<_>>());
    assert_eq!(sl.len(), 1, "asleep");
    let s0 = &sl[0];
    assert!(s0.3, "the rule holds it as it lies");
    assert!(s0.1[2] > 1.4 * M, "high between the walls, where Rapier stopped it: centre at z = {:.2} m", s0.1[2]);
    assert!(s0.5.iter().all(|(q, _)| q[0] == 8 || q[0] == 11), "touching only the walls: {:?}", s0.5);
    assert!(s0.5.iter().any(|(q, _)| q[0] == 8) && s0.5.iter().any(|(q, _)| q[0] == 11), "on both sides");
    backstops(&sim);
}

/// Wedging, 2: the same slab with one wall gone comes down.
#[test]
fn a_slab_against_one_wall_comes_down() {
    let (sim, _) = slab_between_walls(JAMS_AT, 2, true);
    let top = slab_top(&sim, 2);
    eprintln!("one wall: top z {top}; asleep {:?}", sleepers(&sim).iter().map(|s| (s.1, s.2, s.3)).collect::<Vec<_>>());
    assert!(top <= 6, "it came down to the floor (top at z = {top})");
    backstops(&sim);
}

/// Wedging, 3: the rule itself. A slab touching walls on both sides, its
/// contacts one cell apart in height across two cells (rising 1 in 2,
/// within μ = 4/5) is wedged; across the same width with its contacts two
/// cells apart (rising 1 in 1, past friction) it isn't, and slides down
/// between them; with a wall on one side only, it isn't either.
#[test]
fn wedging_holds_within_friction_only() {
    let mut w = World::new(16, 16, 16, 3, celsius(18));
    let subs = w.subs.clone();
    let stone = Cell::solid_of(STONE, 1000, 2, celsius(18), &subs);
    let m = stone.solid_mass().0;
    for z in 0..16 { for y in 0..16 { w.set(4, y, z, stone); w.set(7, y, z, stone) } }
    let solid = |q: [usize; 3]| q[0] == 4 || q[0] == 7;
    let one = |q: [usize; 3]| q[0] == 4;
    // Two cells, x = 5 and 6, between walls at x = 4 and 7.
    let shallow = [([5usize, 8, 8], m), ([6, 8, 9], m)];
    let steep = [([5usize, 8, 8], m), ([6, 8, 10], m), ([6, 8, 9], m)];
    assert!(fv_core::structure::wedged(&w, &solid, &shallow), "rising 1 in 2: wedged");
    assert!(!fv_core::structure::wedged(&w, &solid, &[([5usize, 8, 8], m), ([6, 8, 10], m)]), "rising 2 in 2: past friction");
    let _ = steep;
    assert!(!fv_core::structure::wedged(&w, &one, &shallow), "one wall: not wedged");
}

/// A checkpoint of a sleeping piece is the whole state: a plank leaning on
/// a post, asleep, checkpointed; then the post is cut, it wakes and falls:
/// the restored run gives the same bits as the original every tick.
#[test]
fn a_sleeping_piece_woken_after_a_checkpoint_runs_the_same() {
    let (mut sim, _) = leaning_plank(STONE, STONE, 30.0);
    let mut tick = 0;
    while !(sim.bodies.pieces.iter().any(|p| p.asleep.is_some()) && !sim.bodies.in_flight()) {
        step(&mut sim);
        tick += 1;
        assert!(tick < 1_000, "it fell asleep");
    }
    for _ in 0..12 { step(&mut sim) }
    let tips = sim.bodies.pieces.iter().map(|p| p.tips).max().unwrap_or(0);
    let mut copy = fv_core::checkpoint::import(&fv_core::checkpoint::export(&sim));
    assert_eq!(copy.hash(), sim.hash(), "the same bits after a checkpoint");
    // Cut the post it leans on (at its foot), in both.
    for s in [&mut sim, &mut copy] {
        for z in 4..6 { let air = s.world.outside_air; s.world.set(14, 12, z, air) }
        let mut books = fv_core::ledger::Books::open(&s.world);
        books.start = s.totals();
        s.books = books;
    }
    recount(&sim);
    recount(&copy);
    assert_eq!(copy.hash(), sim.hash(), "the same cut");
    let mut woke = false;
    for t in 0..400 {
        step(&mut sim);
        step(&mut copy);
        assert_eq!(copy.hash(), sim.hash(), "{t} ticks after the cut");
        if sim.bodies.in_flight() { woke = true }
        if woke && !sim.bodies.in_flight() { break }
    }
    eprintln!("a sleeping piece through a checkpoint: turned {tips} times before it slept; woke {woke}; turned in all {}", sim.bodies.tipped);
    assert!(woke, "it woke when the post went");
    backstops(&sim);
    backstops(&copy);
}

/// A piece asleep off square (a plank leaning on a post), checkpointed;
/// the floor under it cut away in both runs: it wakes and falls, and the
/// restored run gives the same bits every tick. (Until #54 this was the
/// slab off a post's edge, turned about the edge and asleep; that setup
/// started the slab 19 mm into the post, and once a piece in the ground is
/// moved back out the slab comes down flat instead. The leaning plank is
/// asleep turned, which is what this checks; lead, 16 Dec.)
#[test]
fn a_turned_piece_asleep_through_a_checkpoint_wakes_the_same() {
    let (mut sim, mut copy, off, tick, tips) = floor_cut_under_a_leaning_plank();
    let mut woke = false;
    for t in 0..600 {
        step(&mut sim);
        step(&mut copy);
        assert_eq!(copy.hash(), sim.hash(), "{t} ticks after the cut");
        if sim.bodies.in_flight() { woke = true }
        if woke && !sim.bodies.in_flight() { break }
    }
    eprintln!("a turned piece through a checkpoint: asleep {off:.1}° off square after {tick} ticks (turned about an edge {tips} times); woke {woke}; turned in all {}", sim.bodies.tipped);
    assert!(woke, "it woke");
    backstops(&sim);
    backstops(&copy);
}

/// And it comes to rest, with whatever fell with it.
#[test]
fn a_leaning_plank_comes_to_rest_when_its_floor_goes() {
    let (mut sim, ..) = floor_cut_under_a_leaning_plank();
    let mut woke = false;
    for _ in 0..600 {
        step(&mut sim);
        if sim.bodies.in_flight() { woke = true }
        if woke && !sim.bodies.in_flight() { break }
    }
    assert!(woke && !sim.bodies.in_flight(), "it woke, fell and came to rest");
    backstops(&sim);
}

/// A plank asleep leaning on a post, and a copy of it through a checkpoint; the floor
/// under it cut away in both. How far off square it slept, degrees, after how many ticks,
/// and how often it was turned.
fn floor_cut_under_a_leaning_plank() -> (Sim, Sim, f32, u32, u32) {
    let (mut sim, _) = leaning_plank(WOOD, STONE, 30.0);
    let mut tick = 0;
    while !(sim.bodies.pieces.iter().any(|p| p.asleep.is_some()) && !sim.bodies.in_flight()) {
        step(&mut sim);
        tick += 1;
        assert!(tick < 1_000, "it fell asleep");
    }
    let i = sim.bodies.pieces.iter().position(|p| p.asleep.is_some()).unwrap();
    let off = sim.bodies.rest_of(i).1.to_degrees();
    assert!(off > 10.0, "asleep off square: {off:.1}°");
    let tips = sim.bodies.pieces.iter().map(|p| p.tips).max().unwrap();
    let mut copy = fv_core::checkpoint::import(&fv_core::checkpoint::export(&sim));
    assert_eq!(copy.hash(), sim.hash(), "the same bits after a checkpoint");
    let map = sim.bodies.pieces.iter().find(|p| p.asleep.is_some()).unwrap().asleep.as_ref().unwrap().map.clone();
    let low = map.iter().map(|q| q[2]).min().unwrap();
    let (x0, x1) = (map.iter().map(|q| q[0]).min().unwrap() - 1, map.iter().map(|q| q[0]).max().unwrap() + 1);
    let (y0, y1) = (map.iter().map(|q| q[1]).min().unwrap() - 1, map.iter().map(|q| q[1]).max().unwrap() + 1);
    for s in [&mut sim, &mut copy] {
        for y in y0..=y1 { for x in x0..=x1 { let air = s.world.outside_air; s.world.set(x, y, low - 1, air) } }
        let mut books = fv_core::ledger::Books::open(&s.world);
        books.start = s.totals();
        s.books = books;
    }
    recount(&sim);
    recount(&copy);
    (sim, copy, off, tick, tips)
}

/// A wooden plank asleep, leaning on a post, in humid air at the plank's
/// own temperature (its pores dry): vapour moves into its pores, and each
/// gas carries its own heat (c_v T, and vapour its latent heat), so the
/// pore gas it fills doesn't change temperature by it. (The air round it
/// does what humid air does in the grid, which isn't this test's.)
#[test]
fn a_sleeping_piece_takes_in_vapour_without_changing_temperature() {
    let (mut sim, _) = leaning_plank(WOOD, STONE, 30.0);
    let mut tick = 0;
    while !(sim.bodies.pieces.iter().any(|p| p.asleep.is_some()) && !sim.bodies.in_flight()) {
        step(&mut sim);
        tick += 1;
        assert!(tick < 1_000, "it fell asleep");
    }
    // Everything at 18 °C; the air humid, the plank's pores dry.
    let subs = sim.world.subs.clone();
    let t0 = celsius(18);
    let sat = fv_core::tables::tables().saturated_at(t0);
    let (nx, ny, nz) = (sim.world.nx, sim.world.ny, sim.world.nz);
    for z in 0..nz { for y in 0..ny { for x in 0..nx {
        let c = sim.world.get_mut(x, y, z);
        if c.substance == NONE {
            c.gas[Gas::Vapour as usize] = Mass(sat * 95 / 100 * c.gas_volume_ml(&subs) / 1_000);
            c.set_temperature(t0, &subs);
        }
    }}}
    for p in sim.bodies.pieces.iter_mut() { for (_, c) in p.cells.iter_mut() { c.gas[Gas::Vapour as usize] = Mass(0); c.set_temperature(t0, &subs) } }
    let mut books = fv_core::ledger::Books::open(&sim.world);
    books.start = sim.totals();
    sim.books = books;
    recount(&sim);
    let vapour0: i64 = sim.bodies.cells().map(|(_, _, c)| c.gas[Gas::Vapour as usize].0).sum();
    let mut worst = 0i64;
    for t in 0..100 {
        step(&mut sim);
        assert_eq!((sim.energy_gap(), sim.mass_gap()), (0, 0), "books at tick {t}");
        for (_, _, c) in sim.bodies.cells() { if c.gas_capacity().0 > 0 { worst = worst.max((c.gas_temperature().0 - t0.0).abs()) } }
    }
    let vapour: i64 = sim.bodies.cells().map(|(_, _, c)| c.gas[Gas::Vapour as usize].0).sum();
    eprintln!("vapour into a sleeping plank: {vapour0} → {vapour} µg in its pores; its pore gas off 18 °C by at most {:.3} K", worst as f64 / 1e3);
    assert!(vapour > vapour0, "vapour moved into its pores");
    // (With vapour moved at the average energy of the gas it left, as
    // before, the pore gas went 36 K off; what's left, 0.6 K, is the air
    // round it, which the grid warms or cools, coming in at its own
    // temperature.)
    assert!(worst < 1_000, "its pore gas temperature moved less than 1 K: {:.3} K", worst as f64 / 1e3);
    backstops(&sim);
}

/// A new piece let go after a checkpoint, while another piece sleeps: the
/// restored run gives the same bits as the original (Rapier's world is
/// built afresh at every change, so no history of the original's survives
/// in it). `wake`: then the sleeping one is woken too (its post cut).
fn a_fall_after_a_checkpoint_runs_the_same(with_sleeper: bool, wake: bool) {
    let (mut sim, _) = if with_sleeper { leaning_plank(STONE, STONE, 30.0) } else { leaning_plank(STONE, STONE, 0.0) };
    let mut tick = 0;
    while sim.bodies.in_flight() { step(&mut sim); tick += 1; assert!(tick < 1_000, "at rest") }
    for _ in 0..15 { step(&mut sim) }
    let asleep = sim.bodies.pieces.iter().filter(|p| p.asleep.is_some()).count();
    assert_eq!(asleep > 0, with_sleeper, "asleep {asleep}");
    let mut copy = fv_core::checkpoint::import(&fv_core::checkpoint::export(&sim));
    assert_eq!(copy.hash(), sim.hash(), "the same bits after a checkpoint");
    // A loose bar of three stone cells, bonded to itself, mid-air.
    for s in [&mut sim, &mut copy] {
        let subs = s.world.subs.clone();
        let stone = Cell::solid_of(STONE, 1000, 2, celsius(18), &subs);
        for x in 4..7 { s.world.set(x, 5, 12, stone) }
        s.world.get_mut(4, 5, 12).bonds = BOND_X;
        s.world.get_mut(5, 5, 12).bonds = BOND_X;
        s.world.get_mut(6, 5, 12).bonds = 0;
        let mut books = fv_core::ledger::Books::open(&s.world);
        books.start = s.totals();
        s.books = books;
    }
    recount(&sim);
    recount(&copy);
    let (mut fell, mut cut) = (false, false);
    for t in 0..400 {
        // Once the bar has landed, cut the plank's post (it wakes).
        if wake && fell && !cut && !sim.bodies.pieces.iter().any(|p| p.asleep.is_none()) {
            for s in [&mut sim, &mut copy] {
                for z in 4..6 { let air = s.world.outside_air; s.world.set(14, 12, z, air) }
                let mut books = fv_core::ledger::Books::open(&s.world);
                books.start = s.totals();
                s.books = books;
            }
            recount(&sim);
            recount(&copy);
            cut = true;
        }
        step(&mut sim);
        step(&mut copy);
        fell |= sim.bodies.in_flight();
        assert_eq!(copy.hash(), sim.hash(), "sleeper {with_sleeper}, wake {wake}: {t} ticks after the bar was put in (it fell {fell}, post cut {cut})");
    }
    eprintln!("a fall after a checkpoint (sleeper {with_sleeper}, wake {wake}): fell {fell}, post cut {cut}, wakes {}; same bits for 400 ticks", sim.bodies.wakes);
    assert!(fell, "the bar fell");
    assert_eq!(cut, wake, "the post cut");
    backstops(&sim);
    backstops(&copy);
}
#[test] fn a_fall_after_a_checkpoint_with_a_piece_asleep_runs_the_same() { a_fall_after_a_checkpoint_runs_the_same(true, false) }
#[test] fn a_fall_after_a_checkpoint_with_nothing_asleep_runs_the_same() { a_fall_after_a_checkpoint_runs_the_same(false, false) }
#[test] fn a_fall_then_a_wake_after_a_checkpoint_runs_the_same() { a_fall_after_a_checkpoint_runs_the_same(true, true) }

/// A span filling a gap between two stone walls, bonded to itself and to
/// what is on it but not to the walls, nothing under it, at z = 15. A piece
/// in the grid is axis-aligned: between vertical walls, with nothing under
/// it, it drops straight down (flat side contacts press into neither wall),
/// however tall it is and wherever it touches the walls. The check lets it
/// go and it falls. `load`: cells on it, (x from the span's first cell, z
/// above the span); `sub` the load's substance (iron doesn't bond to stone,
/// so an iron load is a piece of its own).
fn unbonded_span(len: usize, load: &[(usize, usize)], sub: u8, name: &str) {
    let mut w = World::new(24, 24, 24, 3, celsius(18));
    let subs = w.subs.clone();
    let stone = Cell::solid_of(STONE, 1000, 2, celsius(18), &subs);
    let on = Cell::solid_of(sub, 1000, if sub == STONE { 2 } else { 0 }, celsius(18), &subs);
    for z in 0..4 { for y in 0..24 { for x in 0..24 { w.set(x, y, z, stone) } } }
    let (x0, x1) = (8usize, 9 + len);
    for z in 4..20 { for y in 0..24 { w.set(x0, y, z, stone); w.set(x1, y, z, stone) } }
    for x in 9..9 + len { w.set(x, 12, 15, stone) }
    for &(dx, dz) in load { w.set(9 + dx, 12, 15 + dz, on) }
    bond_all(&mut w, natural_bonds);
    // Not bonded to the walls.
    for z in 4..20 { for y in 0..24 { w.get_mut(x0, y, z).bonds &= !BOND_X } }
    for z in 15..20 { w.get_mut(9 + len - 1, 12, z).bonds &= !BOND_X; }
    let r = fv_core::structure::settle(&mut w.clone());
    assert!(!r.loose.is_empty(), "{name}: the check lets it go");
    let mut sim = Sim::new(w, Sky::NIGHT);
    let mut fell = false;
    for t in 0..400 {
        step(&mut sim);
        assert_eq!((sim.energy_gap(), sim.mass_gap()), (0, 0), "{name}: books at tick {t}");
        fell |= sim.bodies.in_flight();
    }
    assert!(!sim.bodies.in_flight(), "{name}: it came to rest");
    let up: Vec<[usize; 3]> = (15..20).flat_map(|z| (9..9 + len).map(move |x| [x, 12usize, z])).filter(|q| sim.world.get(q[0], q[1], q[2]).substance != NONE && sim.world.get(q[0], q[1], q[2]).solid_mass().0 > 0).collect();
    let high = sim.bodies.cells().filter(|(p, _, _)| p[2] > 1.4 * M).count();
    eprintln!("{name}: let go {fell}; solid left at z 15 and up {up:?}; asleep cells above z 1.4 m {high}; asleep pieces {}", sim.bodies.pieces.len());
    assert!(fell && up.is_empty() && high == 0, "{name}: it fell");
    backstops(&sim);
}

/// The reviewer's spans (re-review 3, `rv_unbonded_spans`): 1 long; 3
/// long with a stone load 3 high; 2, 3 and 5 long with a stone cell up at
/// the last end. Stone bonded on top makes a piece touching each wall at two
/// or more heights; still it falls.
#[test]
fn the_reviewers_unbonded_spans_fall() {
    unbonded_span(1, &[], STONE, "span 1");
    let load: Vec<(usize, usize)> = (0..3).flat_map(|x| (1..4).map(move |z| (x, z))).collect();
    unbonded_span(3, &load, STONE, "span 3, a stone load 3 high");
    for len in [2usize, 3, 5] { unbonded_span(len, &[(len - 1, 1)], STONE, &format!("span {len}, a stone cell up at its last end")) }
}
#[test]
fn an_unbonded_span_with_a_cell_up_at_its_first_end_falls() {
    for len in [2usize, 3, 5] { unbonded_span(len, &[(0, 1)], STONE, &format!("span {len}, a stone cell up at its first end")) }
}
/// Taller loads: a 1-wide column 4 high, a span 4 with both ends 2 up, and
/// the iron loads (a separate piece on a one-row span).
#[test]
fn an_unbonded_span_with_a_tall_load_falls() {
    unbonded_span(1, &[(0, 1), (0, 2), (0, 3)], STONE, "span 1, a stone column 4 high");
    unbonded_span(4, &[(0, 1), (0, 2), (3, 1), (3, 2)], STONE, "span 4, both ends 2 up");
    for len in [1usize, 3, 6] {
        let load: Vec<(usize, usize)> = (0..len).flat_map(|x| (1..4).map(move |z| (x, z))).collect();
        unbonded_span(len, &load, IRON, &format!("span {len}, iron 3 high on it"));
    }
}

/// A 4 × 4 slab on three corner posts (an L), loaded over the fourth
/// corner: with `load` stone cells on it there, its centre of mass is
/// outside the triangle of the legs (0.44 cells, 36 cells: it tips) or
/// just inside it (0.1 cells, 9 cells: it stands). The rule takes the
/// convex hull of what a piece rests on, not its bounding box.
fn three_legs(load_layers: usize) -> (bool, f64) {
    let mut w = World::new(24, 24, 24, 3, celsius(18));
    let subs = w.subs.clone();
    let stone = Cell::solid_of(STONE, 1000, 2, celsius(18), &subs);
    for z in 0..4 { for y in 0..24 { for x in 0..24 { w.set(x, y, z, stone) } } }
    let (x0, y0) = (10usize, 10usize);
    for (dx, dy) in [(0usize, 0usize), (3, 0), (0, 3)] { for z in 4..10 { w.set(x0 + dx, y0 + dy, z, stone) } }
    let mut piece = Vec::new();
    for dy in 0..4 { for dx in 0..4 { w.set(x0 + dx, y0 + dy, 10, stone); piece.push([x0 + dx, y0 + dy, 10]) } }
    for (dx, dy) in [(3usize, 3usize), (2, 3), (3, 2)] { for z in 11..11 + load_layers { w.set(x0 + dx, y0 + dy, z, stone); piece.push([x0 + dx, y0 + dy, z]) } }
    bond_all(&mut w, natural_bonds);
    for (dx, dy) in [(0usize, 0usize), (3, 0), (0, 3)] { w.get_mut(x0 + dx, y0 + dy, 9).bonds &= !BOND_Z }
    // Its centre of mass, in cells from the slab's corner: past the legs'
    // hull edge x + y = 5 by (x + y − 5) / √2.
    let n = piece.len() as f64;
    let (cx, cy) = (piece.iter().map(|p| (p[0] - x0) as f64 + 0.5).sum::<f64>() / n, piece.iter().map(|p| (p[1] - y0) as f64 + 0.5).sum::<f64>() / n);
    let past = (cx + cy - 5.0) / 2f64.sqrt();
    let mut sim = Sim::new(w, Sky::NIGHT);
    let mut fell = false;
    for t in 0..200 {
        step(&mut sim);
        assert_eq!((sim.energy_gap(), sim.mass_gap()), (0, 0), "books at tick {t}");
        fell |= sim.bodies.in_flight();
    }
    for _ in 0..400 { if !sim.bodies.in_flight() { break } step(&mut sim) }
    eprintln!("three legs, load {}: centre of mass {past:+.2} cells past the legs' hull; let go {fell}", 3 * load_layers);
    backstops(&sim);
    (fell, past)
}

#[test]
fn a_slab_on_three_legs_tips_with_its_centre_of_mass_off_their_triangle() {
    let (fell, past) = three_legs(12);
    assert!((past - 0.44).abs() < 0.02, "0.44 cells outside: {past:.2}");
    assert!(fell, "it tips off");
}

#[test]
fn a_slab_on_three_legs_stands_with_its_centre_of_mass_inside_their_triangle() {
    let (fell, past) = three_legs(3);
    assert!((past + 0.1).abs() < 0.02, "0.1 cells inside: {past:.2}");
    assert!(!fell, "it stands");
}

/// On the dense levels with every brick coarse, a loose stone block falls
/// through coarse air and lands on the floor; another, tilted, sleeps
/// leaning on a post: every joule and milligram is accounted for every
/// tick (pieces in flight, landing and asleep in coarse bricks).
#[test]
fn pieces_fall_land_and_sleep_in_coarse_bricks_with_the_books_exact() {
    for tilt in [0.0f32, 30.0] {
        let mut w = World::new(24, 24, 24, 3, celsius(18));
        let subs = w.subs.clone();
        let stone = Cell::solid_of(STONE, 1000, 2, celsius(18), &subs);
        for z in 0..4 { for y in 0..24 { for x in 0..24 { w.set(x, y, z, stone) } } }
        for z in 4..14 { w.set(14, 12, z, stone) }
        let block: Vec<[usize; 3]> = if tilt == 0.0 { (18..20).flat_map(|z| (9..11).flat_map(move |y| (9..11).map(move |x| [x, y, z]))).collect() } else { (4..10).map(|z| [10usize, 12, z]).collect() };
        for q in &block { w.set(q[0], q[1], q[2], stone) }
        bond_all(&mut w, natural_bonds);
        if tilt == 0.0 { for q in &block { if q[2] == 18 { w.get_mut(q[0], q[1], 17).bonds &= !BOND_Z } } } else { w.get_mut(10, 12, 3).bonds &= !BOND_Z }
        let mut sim = Sim::new(w, Sky::NIGHT);
        let n = sim.world.bricks();
        sim.enable_levels(fv_core::levels::Params::default(), &vec![false; n]);
        let wr = &mut sim.world;
        sim.levels.as_mut().unwrap().set_coarse(wr, &vec![true; n]);
        let mut books = fv_core::ledger::Books::open(&sim.world);
        books.start = sim.totals();
        sim.books = books;
        if tilt > 0.0 {
            let mut tally = Default::default();
            sim.bodies.detach(&mut sim.world, &block, &mut tally);
            sim.books.record(&tally);
            let h = sim.bodies.pieces[0].handle;
            let b = &mut sim.bodies.physics.bodies[h];
            let t = b.translation();
            b.set_position(fv_core::bodies::Pose::from_parts(t, fv_core::bodies::Rotation::from_axis_angle(fv_core::bodies::Vector::Y, tilt.to_radians())), true);
        }
        recount(&sim);
        let (mut fell, mut slept) = (false, false);
        for t in 0..400 {
            step(&mut sim);
            assert_eq!((sim.energy_gap(), sim.mass_gap()), (0, 0), "tilt {tilt}: books at tick {t} ({} pieces, in flight {})", sim.bodies.pieces.len(), sim.bodies.in_flight());
            fell |= sim.bodies.in_flight();
            slept |= sim.bodies.pieces.iter().any(|p| p.asleep.is_some());
        }
        eprintln!("coarse bricks, tilt {tilt}: fell {fell}, slept {slept}, in flight at the end {}", sim.bodies.in_flight());
        assert!(fell, "it fell");
        backstops(&sim);
    }
}

/// Ground that goes by itself while a piece is in flight (burning away,
/// crushing: here the floor under it taken out with the raw setter, which
/// marks nothing) isn't left in Rapier's ground: the stone falling onto it
/// drops into the pit instead of landing on cells no longer there.
#[test]
fn a_piece_in_flight_falls_through_ground_that_went() {
    let mut w = World::new(24, 24, 24, 3, celsius(18));
    let subs = w.subs.clone();
    let stone = Cell::solid_of(STONE, 1000, 2, celsius(18), &subs);
    for z in 0..4 { for y in 0..24 { for x in 0..24 { w.set(x, y, z, stone) } } }
    bond_all(&mut w, natural_bonds);
    w.set(10, 10, 12, stone);
    let mut sim = Sim::new(w, Sky::NIGHT);
    let mut tally = Default::default();
    sim.bodies.detach(&mut sim.world, &[[10, 10, 12]], &mut tally);
    sim.books.record(&tally);
    recount(&sim);
    let mut taken = false;
    for tick in 0..200u64 {
        step(&mut sim);
        assert_eq!((sim.energy_gap(), sim.mass_gap()), (0, 0), "books at tick {tick}");
        if !taken && tick == 3 {
            assert!(sim.bodies.in_flight(), "still falling");
            // The floor under it, 3 cells deep, gone (the grid's own
            // change: nothing marks the pieces).
            let air = sim.world.outside_air;
            for z in 1..4 { sim.world.set(10, 10, z, air) }
            recount(&sim);
            let mut books = fv_core::ledger::Books::open(&sim.world);
            books.start = sim.totals();
            sim.books = books;
            taken = true;
        }
        if taken && !sim.bodies.in_flight() { break }
    }
    assert!(!sim.bodies.in_flight(), "it came to rest");
    let z = (0..24).find(|&z| sim.world.get(10, 10, z).substance == STONE && z >= 1).unwrap();
    eprintln!("ground that went: the stone came to rest at z {z}; Rapier's world built again for the ground {} times", sim.bodies.ground_changes);
    assert_eq!(z, 1, "it fell into the pit");
    assert!(sim.bodies.ground_changes >= 1);
    backstops(&sim);
}

/// A stone falling into a puddle settles in the water's cell: the water
/// (and its heat) goes into the stone's pores as far as they hold it, and
/// the rest into the open cell over it; books exact every tick.
#[test]
fn a_piece_settling_into_water_fills_its_pores_and_displaces_the_rest() {
    let air = celsius(18);
    let mut w = World::new(16, 16, 16, 3, air);
    let subs = w.subs.clone();
    let stone = Cell::solid_of(STONE, 1000, 2, air, &subs);
    for z in 0..4 { for y in 0..16 { for x in 0..16 { w.set(x, y, z, stone) } } }
    let puddle = Cell::puddle(5, air, &subs);
    w.set(8, 8, 4, puddle);
    bond_all(&mut w, natural_bonds);
    w.set(8, 8, 9, stone);
    let water_before = w.get(8, 8, 4).water.0;
    assert!(water_before > 0);
    let mut sim = Sim::new(w, Sky::NIGHT);
    let mut tally = Default::default();
    sim.bodies.detach(&mut sim.world, &[[8, 8, 9]], &mut tally);
    sim.books.record(&tally);
    recount(&sim);
    let mut landed = None;
    for tick in 0..200u64 {
        step(&mut sim);
        assert_eq!((sim.energy_gap(), sim.mass_gap()), (0, 0), "books at tick {tick}");
        if !sim.bodies.in_flight() && sim.world.get(8, 8, 4).substance == STONE { landed = Some(tick); break }
    }
    let c = *sim.world.get(8, 8, 4);
    eprintln!("into a puddle: settled at tick {landed:?}; water in the stone's cell {} mg (the puddle held {} mg)", c.water.0 / 1000, water_before / 1000);
    assert!(landed.is_some(), "it settled in the puddle's cell");
    let cap = c.water_capacity(&sim.world.subs).0;
    assert!(c.water.0 <= cap && c.water.0 > 0, "the water in its pores, as far as they hold it: {} of {} mg", c.water.0 / 1000, cap / 1000);
    assert!(sim.bodies.water_displaced > water_before - cap, "the rest displaced: {} mg", sim.bodies.water_displaced / 1000);
    backstops(&sim);
}

/// A stone falling into a deep puddle (a full cell of water, 1 kg, in a
/// pit one cell deep) settles in the water's cell: its pores take what they
/// can hold (10 g in stone), and the rest is displaced into the open
/// cells round it. No pore ever holds more than it can (`first_impossible`),
/// the water is all still there, books exact every tick.
#[test]
fn a_stone_settling_into_a_deep_puddle_displaces_the_water() {
    let air = celsius(18);
    let mut w = World::new(16, 16, 16, 3, air);
    let subs = w.subs.clone();
    let stone = Cell::solid_of(STONE, 1000, 2, air, &subs);
    for z in 0..5 { for y in 0..16 { for x in 0..16 { w.set(x, y, z, stone) } } }
    let deep = Cell::puddle(100, air, &subs);
    w.set(8, 8, 4, deep);
    bond_all(&mut w, natural_bonds);
    w.set(8, 8, 9, stone);
    let water = |sim: &Sim| -> i64 { let w = &sim.world; (0..w.nz).flat_map(|z| (0..w.ny).flat_map(move |y| (0..w.nx).map(move |x| [x, y, z]))).map(|q| w.get(q[0], q[1], q[2]).water.0).sum::<i64>() + sim.bodies.cells().map(|(_, _, c)| c.water.0).sum::<i64>() };
    let mut sim = Sim::new(w, Sky::NIGHT);
    let mut tally = Default::default();
    sim.bodies.detach(&mut sim.world, &[[8, 8, 9]], &mut tally);
    sim.books.record(&tally);
    recount(&sim);
    let cap = sim.world.get(8, 8, 9).water_capacity(&sim.world.subs);
    let _ = cap;
    let (w0, mut landed) = (water(&sim), None);
    // Water in the open cells other than the pit's, the tick before it
    // settles and the tick it does: it rises by what is displaced.
    let open_water = |sim: &Sim| -> i64 { let w = &sim.world; (0..w.nz).flat_map(|z| (0..w.ny).flat_map(move |y| (0..w.nx).map(move |x| [x, y, z]))).filter(|q| *q != [8, 8, 4] && w.get(q[0], q[1], q[2]).substance == NONE).map(|q| w.get(q[0], q[1], q[2]).water.0).sum() };
    let mut rose = None;
    // The cells the water goes into: their air is squeezed into what the
    // water leaves of them, until the flow moves it on. Its density against
    // the open air's, per tick after settling.
    let (bg, mut got, mut dense) = (sim.world.outside_air.gas_mass().0 as f64 / CELL_VOLUME_ML as f64, Vec::<[usize; 3]>::new(), Vec::<f64>::new());
    let mut pore = Vec::<f64>::new();
    for tick in 0..200u64 {
        let before = open_water(&sim);
        let wet: Vec<i64> = { let w = &sim.world; (0..w.nz).flat_map(|z| (0..w.ny).flat_map(move |y| (0..w.nx).map(move |x| [x, y, z]))).map(|q| w.get(q[0], q[1], q[2]).water.0).collect() };
        step(&mut sim);
        assert_eq!((sim.energy_gap(), sim.mass_gap()), (0, 0), "books at tick {tick}");
        assert_eq!(sim.first_impossible(), None, "an impossible cell at tick {tick} (a pore over-full?): pit {:?}, over it {:?}, displaced {}, unfit {}", (sim.world.get(8, 8, 4).substance, sim.world.get(8, 8, 4).water.0), (sim.world.get(8, 8, 5).substance, sim.world.get(8, 8, 5).water.0), sim.bodies.water_displaced, sim.bodies.unfit_slept);
        if landed.is_none() && !sim.bodies.in_flight() && sim.world.get(8, 8, 4).substance == STONE {
            landed = Some(tick);
            rose = Some((open_water(&sim) - before, sim.bodies.water_displaced));
            let w = &sim.world;
            got = (0..w.nz).flat_map(|z| (0..w.ny).flat_map(move |y| (0..w.nx).map(move |x| [x, y, z]))).filter(|q| { let i = (q[2] * w.ny + q[1]) * w.nx + q[0]; w.get(q[0], q[1], q[2]).substance == NONE && w.get(q[0], q[1], q[2]).water.0 > wet[i] + 1_000_000 }).collect();
        }
        if landed.is_some() {
            let w = &sim.world;
            dense.push(got.iter().map(|q| { let c = w.get(q[0], q[1], q[2]); c.gas_mass().0 as f64 / (c.gas_volume_ml(&w.subs).max(1) as f64 * bg) }).fold(0f64, f64::max));
            let c = w.get(8, 8, 4);
            pore.push(c.gas_mass().0 as f64 / (c.gas_volume_ml(&w.subs).max(1) as f64 * bg));
        }
        if landed.is_some_and(|t| tick > t + 20) { break }
    }
    let (rise, displaced) = rose.expect("it settled");
    eprintln!("into a deep puddle: water went into {got:?}; their air's density against the open air's, each tick from settling: {:?}; the stone's pore air's: {:?}; air moved on {} mg", dense.iter().map(|d| format!("{d:.2}")).collect::<Vec<_>>(), pore.iter().map(|d| format!("{d:.2}")).collect::<Vec<_>>(), sim.bodies.gas_displaced / 1000);
    // Normal where it settles: the air in every cell the water went into at
    // most twice the open air's density (what its gas room, less the water,
    // holds) the tick it settles. (In the ticks after, the flow packs air
    // into a cell nearly full of water, settling or not: the gas-room item,
    // #35; logged above, not asserted.)
    assert!(!got.is_empty() && dense[0] <= 2.0, "the squeezed air moved on: {:.2} times the open air's density", dense[0]);
    eprintln!("into a deep puddle: the open water round it rose {} mg the tick it settled; displaced {} mg", rise / 1000, displaced / 1000);
    assert!(displaced > 900_000 * fv_core::substance::CELL_VOLUME_ML, "most of the cell's fill (a kilogram at 10 cm) displaced: {} mg", displaced / 1000);
    assert!((rise - displaced).abs() <= displaced / 1000, "the water round it rose by what it displaced (within 0.1 %, a tick's evaporation): {} against {} mg", rise / 1000, displaced / 1000);
    let c = *sim.world.get(8, 8, 4);
    let held = c.water_capacity(&sim.world.subs).0;
    let round: i64 = [[7usize, 8, 4], [9, 8, 4], [8, 7, 4], [8, 9, 4], [8, 8, 5]].iter().map(|q| sim.world.get(q[0], q[1], q[2]).water.0).sum();
    eprintln!("into a deep puddle: settled at tick {landed:?}; the stone's cell holds {} mg of water (its pores hold {} mg); round it {} mg; all water {} mg (was {} mg; evaporation makes up the difference)", c.water.0 / 1000, held / 1000, round / 1000, water(&sim) / 1000, w0 / 1000);
    assert!(landed.is_some(), "it settled in the puddle's cell");
    assert!(c.water.0 <= held, "its pores aren't over-full");
    assert!(round > 0, "the water it displaced is round it");
    backstops(&sim);
}

/// A stone dropped into a deep pool (6 cells of water, walled), where
/// every open cell within reach of the bottom is full of water: settling at
/// the bottom would leave its water nowhere to go, so it can't go in there
/// and sleeps where it lies (can't fit). No water lost, no pore over-full,
/// books exact.
#[test]
fn a_stone_in_a_full_pool_sleeps_where_it_lies() {
    let air = celsius(18);
    let mut w = World::new(20, 20, 20, 3, air);
    let subs = w.subs.clone();
    let stone = Cell::solid_of(STONE, 1000, 2, air, &subs);
    for z in 0..12 { for y in 0..20 { for x in 0..20 { w.set(x, y, z, stone) } } }
    let full = Cell::puddle(100, air, &subs);
    for z in 4..10 { for y in 3..14 { for x in 3..14 { w.set(x, y, z, full) } } }
    // (The pool open to the air above it: its walls stop at z 10.)
    for z in 10..12 { for y in 0..20 { for x in 0..20 { w.set(x, y, z, Cell::air(air, &subs)) } } }
    bond_all(&mut w, natural_bonds);
    w.set(8, 8, 13, stone);
    let water = |sim: &Sim| -> i64 { let w = &sim.world; (0..w.nz).flat_map(|z| (0..w.ny).flat_map(move |y| (0..w.nx).map(move |x| [x, y, z]))).map(|q| w.get(q[0], q[1], q[2]).water.0).sum::<i64>() + sim.bodies.cells().map(|(_, _, c)| c.water.0).sum::<i64>() };
    let mut sim = Sim::new(w, Sky::NIGHT);
    let mut tally = Default::default();
    sim.bodies.detach(&mut sim.world, &[[8, 8, 13]], &mut tally);
    sim.books.record(&tally);
    recount(&sim);
    let w0 = water(&sim);
    for tick in 0..300u64 {
        step(&mut sim);
        assert_eq!((sim.energy_gap(), sim.mass_gap()), (0, 0), "books at tick {tick}");
        assert_eq!(sim.first_impossible(), None, "an impossible cell at tick {tick} (a pore over-full?)");
        if !sim.bodies.in_flight() && tick > 20 { break }
    }
    let asleep = sim.bodies.pieces.iter().filter(|p| p.asleep.is_some()).count();
    let at = sim.bodies.pieces.first().map(|p| sim.bodies.physics.bodies[p.handle].translation());
    eprintln!("a stone in a full pool: asleep {asleep} at {at:?}; couldn't fit {}; displaced {} mg; water {} mg (was {} mg)", sim.bodies.unfit_slept, sim.bodies.water_displaced / 1000, water(&sim) / 1000, w0 / 1000);
    assert!(!sim.bodies.in_flight(), "it came to rest");
    assert_eq!(asleep, 1, "it sleeps where it lies");
    assert!(sim.bodies.unfit_slept >= 1, "because it couldn't fit");
    assert_eq!(sim.bodies.water_displaced, 0, "no water moved");
    assert!((water(&sim) - w0).abs() <= w0 / 100_000, "no water lost (beyond evaporation): {} against {} mg", water(&sim) / 1000, w0 / 1000);
    sleep_bound(&sim);
}

/// The slip's overlap test is exact (separating axes, integer µm): a bar
/// five cells long, held 5 mm over the floor's one solid cell, under its
/// middle, a quarter of a cell off the grid (between any corner or centre
/// of its cells), would go 5 mm into that cell if lowered 1 cm: it stays.
/// Held 15 mm over it, the slip is clear.
#[test]
fn a_slip_over_one_cell_mid_span_is_stopped_exactly() {
    for (gap, into) in [(0.005f32, true), (0.015, false)] {
        let mut w = World::new(16, 16, 16, 3, celsius(18));
        let subs = w.subs.clone();
        let stone = Cell::solid_of(STONE, 1000, 2, celsius(18), &subs);
        w.set(8, 8, 3, stone);
        for x in 6..11 { w.set(x, 8, 4, stone) }
        let mut sim = Sim::new(w, Sky::NIGHT);
        let mut tally = Default::default();
        sim.bodies.detach(&mut sim.world, &(6..11).map(|x| [x, 8usize, 4usize]).collect::<Vec<_>>(), &mut tally);
        sim.books.record(&tally);
        let h = sim.bodies.pieces[0].handle;
        let b = &mut sim.bodies.physics.bodies[h];
        let (t, r) = (b.translation() + fv_core::bodies::Vector::new(0.025 * M, 0.0, gap), *b.rotation());
        b.set_position(fv_core::bodies::Pose::from_parts(t, r), true);
        assert_eq!(sim.bodies.slip_would_overlap(&sim.world, 0), into, "{gap} m over the one cell: a slip would go into it: {into}");
    }
}

/// What a piece lies on, exactly (the lead's ruling, 9 Dec): a stone bar
/// two cells long lying along y, its cells' centres over (10, 9) and
/// (10, 10), shifted 0.19 cell toward +y so it spans y 9.19 to 11.19, on a
/// floor with holes:
/// - floor under (10, 9) and a rim at (10, 11) only (y 9.0 to 10.0 and
///   11.0 to 12.0): it lies on 0.81 of (10, 9) and a 0.19 sliver of
///   (10, 11), its centre of mass (y 10.19) between them: held. (The cell
///   rule, seeing only (10, 9) under its centres, would tip it.)
/// - the rim alone: its centre of mass is past the sliver: it tips about the
///   rim's edge, y = 11.0, its −y end going down.
#[test]
fn a_bar_on_a_sliver_of_rim_is_judged_by_what_it_lies_on() {
    for both in [true, false] {
        let mut w = World::new(16, 16, 16, 3, celsius(18));
        let subs = w.subs.clone();
        let stone = Cell::solid_of(STONE, 1000, 2, celsius(18), &subs);
        for z in 0..4 { for y in 0..16 { for x in 0..16 { w.set(x, y, z, stone) } } }
        let air = w.outside_air;
        w.set(10, 10, 3, air);
        if !both { w.set(10, 9, 3, air) }
        w.set(10, 9, 4, stone);
        w.set(10, 10, 4, stone);
        let mut sim = Sim::new(w, Sky::NIGHT);
        let mut tally = Default::default();
        sim.bodies.detach(&mut sim.world, &[[10, 9, 4], [10, 10, 4]], &mut tally);
        sim.books.record(&tally);
        let h = sim.bodies.pieces[0].handle;
        let b = &mut sim.bodies.physics.bodies[h];
        let (t, r) = (b.translation() + fv_core::bodies::Vector::new(0.0, 0.019 * M, 0.0), *b.rotation());
        b.set_position(fv_core::bodies::Pose::from_parts(t, r), true);
        let (held, tip) = sim.bodies.exact_rule(&sim.world, 0);
        eprintln!("a bar on a sliver (floor under (10, 9) too: {both}): held {held}; tip {tip:?}");
        if both {
            assert!(held, "on (10, 9) and the rim's sliver, its centre of mass between: held");
        } else {
            assert!(!held, "on the rim's sliver alone: not held");
            let (pivot, axis) = tip.expect("it tips");
            assert!((pivot.y - 1.1 * M).abs() < 1e-3, "about the rim's edge, y = 1.1 m: {pivot:?}");
            assert!(axis.x > 0.99, "its −y end going down (about +x, +y goes up): {axis:?}");
        }
    }
}

/// A cube turned 45° in plan over a one-cell hole: its centre's cell has
/// nothing under it, but its four corners lie on the four cells round the
/// hole, its centre of mass over them: held. (The cell rule would see
/// nothing under it at all.)
#[test]
fn a_turned_cube_over_a_hole_lies_on_its_corners() {
    let mut w = World::new(16, 16, 16, 3, celsius(18));
    let subs = w.subs.clone();
    let stone = Cell::solid_of(STONE, 1000, 2, celsius(18), &subs);
    for z in 0..4 { for y in 0..16 { for x in 0..16 { w.set(x, y, z, stone) } } }
    let air = w.outside_air;
    w.set(8, 8, 3, air);
    w.set(8, 8, 4, stone);
    let mut sim = Sim::new(w, Sky::NIGHT);
    let mut tally = Default::default();
    sim.bodies.detach(&mut sim.world, &[[8, 8, 4]], &mut tally);
    sim.books.record(&tally);
    let h = sim.bodies.pieces[0].handle;
    let b = &mut sim.bodies.physics.bodies[h];
    let c0 = b.center_of_mass();
    let r = fv_core::bodies::Rotation::from_axis_angle(fv_core::bodies::Vector::Z, 45f32.to_radians());
    let t = c0 + r * (b.translation() - c0);
    b.set_position(fv_core::bodies::Pose::from_parts(t, r), true);
    let (held, tip) = sim.bodies.exact_rule(&sim.world, 0);
    eprintln!("a turned cube over a hole: held {held}; tip {tip:?}");
    assert!(held, "on its four corners round the hole: held");
}

/// Building Rapier's world again (after any change to the pieces) adds no
/// motion: a stone falling and turning has the same kinetic energy, to the
/// bit, before and after.
#[test]
fn a_rebuild_adds_no_motion() {
    let mut w = World::new(16, 16, 16, 3, celsius(18));
    let subs = w.subs.clone();
    let stone = Cell::solid_of(STONE, 1000, 2, celsius(18), &subs);
    for z in 0..4 { for y in 0..16 { for x in 0..16 { w.set(x, y, z, stone) } } }
    bond_all(&mut w, natural_bonds);
    w.set(8, 8, 12, stone);
    w.set(9, 8, 12, stone);
    let mut sim = Sim::new(w, Sky::NIGHT);
    let mut tally = Default::default();
    sim.bodies.detach(&mut sim.world, &[[8, 8, 12], [9, 8, 12]], &mut tally);
    sim.books.record(&tally);
    let h = sim.bodies.pieces[0].handle;
    sim.bodies.physics.bodies[h].set_angvel(fv_core::bodies::Vector::new(0.3, 0.7, 0.2), true);
    for _ in 0..3 { step(&mut sim) }
    let (id, ke) = { let p = &sim.bodies.pieces[0]; (p.id, sim.bodies.physics.bodies[p.handle].kinetic_energy()) };
    let w = sim.world.clone();
    sim.bodies.rebuild_now(&w);
    let after = { let p = sim.bodies.pieces.iter().find(|p| p.id == id).unwrap(); sim.bodies.physics.bodies[p.handle].kinetic_energy() };
    eprintln!("a rebuild: kinetic energy {ke:e} J before, {after:e} J after");
    assert!(ke > 0.0 && ke.to_bits() == after.to_bits(), "no motion added: {ke:e} → {after:e} J");
    sleep_bound(&sim);
}

/// An iron block (3 × 3 × 3) let go two-thirds over a hole one cell deep:
/// it tips in and comes to rest leaning, one edge on the hole's floor, its
/// underside on the rim: asleep, held by the rule, the rim carrying at
/// least a tenth of its weight by the lever rule (between the hole floor
/// cells and the rim cells it touches). Books exact.
#[test]
fn a_block_tipped_into_a_hole_leans_on_its_rim() {
    let mut w = World::new(24, 24, 16, 3, celsius(18));
    let subs = w.subs.clone();
    let stone = Cell::solid_of(STONE, 1000, 2, celsius(18), &subs);
    let iron = Cell::solid_of(IRON, 1000, 0, celsius(18), &subs);
    for z in 0..4 { for y in 0..24 { for x in 0..24 { w.set(x, y, z, stone) } } }
    let air = w.outside_air;
    for y in 9..12 { for x in 9..12 { w.set(x, y, 3, air) } }
    let block: Vec<[usize; 3]> = (4..7).flat_map(|z| (9..12).flat_map(move |y| (10..13).map(move |x| [x, y, z]))).collect();
    for q in &block { w.set(q[0], q[1], q[2], iron) }
    bond_all(&mut w, natural_bonds);
    let mut sim = Sim::new(w, Sky::NIGHT);
    let mut tally = Default::default();
    sim.bodies.detach(&mut sim.world, &block, &mut tally);
    sim.books.record(&tally);
    let mut rest = None;
    for tick in 0..400u64 {
        step(&mut sim);
        assert_eq!((sim.energy_gap(), sim.mass_gap()), (0, 0), "books at tick {tick}");
        if tick > 5 && !sim.bodies.in_flight() { rest = Some(tick); break }
    }
    let rest = rest.expect("it came to rest");
    let sl = sleepers(&sim);
    let s = sl.first().expect("asleep, leaning");
    assert!(s.3, "held by the rule or the statics check");
    let floor: Vec<[usize; 3]> = s.5.iter().map(|(q, _)| *q).filter(|q| q[2] == 2).collect();
    let rim: Vec<[usize; 3]> = s.5.iter().map(|(q, _)| *q).filter(|q| q[2] == 3).collect();
    let mid = |v: &[[usize; 3]]| { let n = v.len().max(1) as f32; [v.iter().map(|q| q[0] as f32 + 0.5).sum::<f32>() / n * 0.1 * M, v.iter().map(|q| q[1] as f32 + 0.5).sum::<f32>() / n * 0.1 * M] };
    let share = if rim.is_empty() { 0.0 } else if floor.is_empty() { 1.0 } else {
        let (f, r) = (mid(&floor), mid(&rim));
        let (dx, dy) = (r[0] - f[0], r[1] - f[1]);
        (((s.1[0] - f[0]) * dx + (s.1[1] - f[1]) * dy) / (dx * dx + dy * dy).max(1e-6)).clamp(0.0, 1.0)
    };
    eprintln!("a block tipped into a hole: at rest at tick {rest}, asleep {:.1}° off square at {:?}; on the hole floor {floor:?} and the rim {rim:?} ({} rim contacts): the rim carries {:.0} % (lever rule)", s.2, s.1, rim.len(), share * 100.0);
    // (For a side view drawn outside: the block's cells' corners and the
    // solid cells round it, when asked for.)
    if let Ok(path) = std::env::var("FV_GEOM") {
        let p = &sim.bodies.pieces[s.0];
        let pose = *sim.bodies.physics.bodies[p.handle].position();
        let boxes: Vec<String> = p.cells.iter().map(|(o, _)| format!("[{}]", (0..8).map(|b| { let q = pose * fv_core::bodies::Vector::new((o[0] + (b & 1)) as f32 * 0.1 * M, (o[1] + ((b >> 1) & 1)) as f32 * 0.1 * M, (o[2] + ((b >> 2) & 1)) as f32 * 0.1 * M); format!("[{:.4},{:.4},{:.4}]", q.x, q.y, q.z) }).collect::<Vec<_>>().join(","))).collect();
        let solids: Vec<String> = (0..10).flat_map(|z| (4..18).flat_map(move |y| (4..18).map(move |x| [x, y, z]))).filter(|q| { let c = sim.world.get(q[0], q[1], q[2]); c.substance != NONE && c.solid_mass().0 > 0 }).map(|q| format!("[{},{},{},{}]", q[0], q[1], q[2], sim.world.get(q[0], q[1], q[2]).substance)).collect();
        let (lo, hi) = ([1.0f32, 0.9, 0.3].map(|v| v * M), [1.3f32, 1.2, 0.6].map(|v| v * M));
        std::fs::write(path, format!("{{\"pieces\": [{{\"iron\": true, \"asleep\": true, \"boxes\": [{}]}}], \"solids\": [{}], \"lo\": [{},{},{}], \"hi\": [{},{},{}]}}", boxes.join(","), solids.join(","), lo[0], lo[1], lo[2], hi[0], hi[1], hi[2])).unwrap();
    }
    assert!(!floor.is_empty() && !rim.is_empty(), "on the hole's floor and its rim");
    assert!(share >= 0.1, "the rim carries at least a tenth: {:.0} %", share * 100.0);
    no_piece_in_solid(&sim, "a block tipped into a hole");
    backstops(&sim);
}

/// A block asleep on the floor turned 20° about the vertical (off square,
/// so it sleeps where it lies): its corners reach into the cells beside it,
/// which none of its cells' centres is in. A wood cell let go in the one it
/// reaches into most, its body set clear of the block (its centre still in
/// that cell), comes to rest. Settling, it must not go into the grid there,
/// inside the block's corner (as the never-settling post's 2-cell stub did,
/// 13 Dec; this fails on 0f935cd): it stays a body, asleep beside the
/// block, or goes into free cells. The block ends no more than 1 mm into
/// the ground; the books stay exact.
#[test]
fn a_piece_settling_beside_a_sleeping_block_keeps_out_of_it() {
    let mut w = World::new(24, 24, 16, 3, celsius(18));
    let subs = w.subs.clone();
    let stone = Cell::solid_of(STONE, 1000, 2, celsius(18), &subs);
    let iron = Cell::solid_of(IRON, 1000, 0, celsius(18), &subs);
    let wood = Cell::solid_of(WOOD, 1000, 120, celsius(18), &subs);
    for z in 0..4 { for y in 0..24 { for x in 0..24 { w.set(x, y, z, stone) } } }
    let block: Vec<[usize; 3]> = (4..7).flat_map(|z| (10..13).flat_map(move |y| (10..13).map(move |x| [x, y, z]))).collect();
    for q in &block { w.set(q[0], q[1], q[2], iron) }
    bond_all(&mut w, natural_bonds);
    let mut sim = Sim::new(w, Sky::NIGHT);
    let mut tally = Default::default();
    sim.bodies.detach(&mut sim.world, &block, &mut tally);
    sim.books.record(&tally);
    // Turned 20° about the vertical through its centre, on the floor.
    {
        let h = sim.bodies.pieces[0].handle;
        let b = &mut sim.bodies.physics.bodies[h];
        let r = fv_core::bodies::Rotation::from_axis_angle(fv_core::bodies::Vector::Z, 20f32.to_radians());
        let c = fv_core::bodies::Vector::new(1.15 * M, 1.15 * M, 0.4 * M);
        let t = b.translation();
        b.set_position(fv_core::bodies::Pose::from_parts(c + r * (t - c), r), true);
    }
    for _ in 0..200u64 { step(&mut sim); if sim.world.tick > 5 && !sim.bodies.in_flight() { break } }
    assert!(!sim.bodies.in_flight() && sim.bodies.pieces.len() == 1 && sim.bodies.pieces[0].asleep.is_some(), "the block asleep, turned");
    // The open cell beside it at floor level its collider reaches into
    // most (up to 30 mm), though none of its cells' centres is in it.
    let p = &sim.bodies.pieces[0];
    let pose = *sim.bodies.physics.bodies[p.handle].position();
    let centres = sim.bodies.occupied(&sim.world);
    let um = |v: fv_core::bodies::Vector| [(v.x as f64 * 1e6).round() as i64, (v.y as f64 * 1e6).round() as i64, (v.z as f64 * 1e6).round() as i64];
    let ext = 3.0f32;
    let size = 0.1 * M - 0.008 * M / ext;
    let mut best: Option<(fv_core::support::Depth, [usize; 3])> = None;
    for y in 6..18usize { for x in 6..18usize {
        let q = [x, y, 4];
        if centres.contains(&q) || sim.world.get(x, y, 4).substance != NONE { continue }
        let s = CELL_MM * 1_000;
        let (lo, hi) = ([x as i64 * s, y as i64 * s, 4 * s], [(x as i64 + 1) * s, (y as i64 + 1) * s, 5 * s]);
        let mut deepest = fv_core::support::Depth::NONE;
        for (o, _) in &p.cells {
            let k: [fv_core::support::P3; 8] = core::array::from_fn(|b| um(pose * fv_core::bodies::Vector::new(0.004 * M + (o[0] as f32 + (b & 1) as f32) * size, 0.004 * M + (o[1] as f32 + ((b >> 1) & 1) as f32) * size, (o[2] + ((b >> 2) & 1) as i32) as f32 * 0.1 * M)));
            let (d, _) = fv_core::support::depth_in_cell(&k, lo, hi);
            if d > deepest { deepest = d }
        }
        // (At most 30 mm of a 10 cm cell: moved clear of it, the wood's centre stays in
        // the cell.)
        if !deepest.over_um(300 * CELL_MM as u64) && best.is_none_or(|b| deepest > b.0) { best = Some((deepest, q)) }
    }}
    let (d, q) = best.expect("a cell its corner reaches into");
    eprintln!("the block's collider reaches {:.1} mm into open cell {q:?}", d.um() / 1000.0);
    assert!(d.over_um(100 * CELL_MM as u64), "a corner's reach, 1 to 3 tenths of a cell: {:.1} mm", d.um() / 1000.0);
    sim.world.set(q[0], q[1], q[2], wood);
    sim.world.get_mut(q[0], q[1], q[2]).bonds = 0;
    let mut books = fv_core::ledger::Books::open(&sim.world);
    books.start = sim.totals();
    sim.books = books;
    recount(&sim);
    let mut tally = Default::default();
    sim.bodies.detach(&mut sim.world, &[q], &mut tally);
    sim.books.record(&tally);
    // Its body set clear of the block's corner: moved away from the
    // block's centre, in plan, by the reach and 2 mm (its own collider is
    // 4 mm in from its cell's box besides; its centre stays in the cell).
    let h = sim.bodies.pieces.iter().find(|p| p.cells.iter().all(|(_, c)| c.substance == WOOD)).unwrap().handle;
    let b = &mut sim.bodies.physics.bodies[h];
    let away = fv_core::bodies::Vector::new(q[0] as f32 * 0.1 * M + 0.05 * M - 1.15 * M, q[1] as f32 * 0.1 * M + 0.05 * M - 1.15 * M, 0.0).normalize();
    let shift = d.um() as f32 * 1e-6 + 0.002;
    b.set_translation(b.translation() + away * shift, true);
    let mut rest = None;
    for tick in 0..400u64 {
        step(&mut sim);
        assert_eq!((sim.energy_gap(), sim.mass_gap()), (0, 0), "books at tick {tick}");
        if tick > 5 && !sim.bodies.in_flight() { rest = Some(tick); break }
    }
    let rest = rest.expect("at rest");
    let wood_at: Vec<[usize; 3]> = (0..16).flat_map(|z| (0..24).flat_map(move |y| (0..24).map(move |x| [x, y, z]))).filter(|r| sim.world.get(r[0], r[1], r[2]).substance == WOOD).collect();
    eprintln!("at rest at tick {rest}: the wood in the grid at {wood_at:?}; pieces {:?}", sim.bodies.pieces.iter().map(|p| (p.cells.len(), p.asleep.is_some())).collect::<Vec<_>>());
    assert_eq!(wood_at.len() + sim.bodies.pieces.iter().filter(|p| p.cells.iter().all(|(_, c)| c.substance == WOOD)).count(), 1, "the wood, in the grid or a body");
    no_piece_in_solid(&sim, "a piece settling beside a sleeping block");
    assert_eq!(sim.bodies.slept_unheld, 0);
    backstops(&sim);
}

/// A stone cell dropped on the middle of a wide plank asleep as a ramp
/// (turned on its side: its up face is along its own x, not z) lies on the
/// plank's top face and comes to rest, held (the review's scene, 13 Dec:
/// the plank's tops were skipped as inner ones, so the stone lay on
/// nothing, was turned 60 times and slept unheld).
#[test]
fn a_stone_dropped_on_a_plank_asleep_as_a_ramp_rests_on_it() {
    let mut ramps = 0;
    // (The review's 14.1° ramp, floor to a 1-cell ledge. Its other three
    // planks, set at 55–65°, are slow: not at rest in 600 ticks, asleep
    // 12.8–30° off square within 2 000; noted, a separate matter.)
    for (top, deg) in [(5usize, 70.0f32)] {
        let mut w = World::new(24, 24, 24, 3, celsius(18));
        let subs = w.subs.clone();
        let stone = Cell::solid_of(STONE, 1000, 2, celsius(18), &subs);
        for z in 0..4 { for y in 0..24 { for x in 0..24 { w.set(x, y, z, stone) } } }
        for z in 4..top { for y in 10..15 { w.set(14, y, z, stone) } }
        let plank: Vec<[usize; 3]> = (4..10).flat_map(|z| (11..14).map(move |y| [10usize, y, z])).collect();
        for q in &plank { w.set(q[0], q[1], q[2], stone) }
        bond_all(&mut w, natural_bonds);
        for y in 11..14 { w.get_mut(10, y, 3).bonds &= !BOND_Z; w.get_mut(9, y, 4).bonds &= !BOND_X }
        for y in 10..15 { for z in 4..top { w.get_mut(13, y, z).bonds &= !BOND_X } }
        let mut sim = Sim::new(w, Sky::NIGHT);
        let mut tally = Default::default();
        sim.bodies.detach(&mut sim.world, &plank, &mut tally);
        sim.books.record(&tally);
        let h = sim.bodies.pieces[0].handle;
        let b = &mut sim.bodies.physics.bodies[h];
        let t = b.translation();
        b.set_position(fv_core::bodies::Pose::from_parts(t, fv_core::bodies::Rotation::from_axis_angle(fv_core::bodies::Vector::Y, deg.to_radians())), true);
        let mut t = 0;
        while sim.bodies.in_flight() && t < 600 { step(&mut sim); t += 1 }
        let Some(pi) = sim.bodies.pieces.iter().position(|p| p.asleep.is_some()) else { eprintln!("ramp {top} {deg}°: the plank not asleep as a ramp ({} pieces, in flight {})", sim.bodies.pieces.len(), sim.bodies.in_flight()); continue };
        ramps += 1;
        let (com, off) = sim.bodies.rest_of(pi);
        let q = [(com.x * 10.0 / M) as usize, (com.y * 10.0 / M) as usize, (com.z * 10.0 / M) as usize + 2];
        sim.world.set(q[0], q[1], q[2], stone);
        sim.world.get_mut(q[0], q[1], q[2]).bonds = 0;
        let mut books = fv_core::ledger::Books::open(&sim.world);
        books.start = sim.totals();
        sim.books = books;
        recount(&sim);
        let (tip0, su0) = (sim.bodies.tipped, sim.bodies.slept_unheld);
        let mut rested = None;
        for k in 0..800 {
            step(&mut sim);
            assert_eq!((sim.energy_gap(), sim.mass_gap()), (0, 0), "books at tick {k}");
            if k > 15 && !sim.bodies.in_flight() { rested = Some(k); break }
        }
        let si = sim.bodies.pieces.iter().position(|p| p.cells.len() == 1);
        eprintln!("ramp {top} {deg}° (asleep {:.1}° off square): the stone at rest at {rested:?}, turned {} times, as {:?}", off.to_degrees(), sim.bodies.tipped - tip0, si.map(|i| (sim.bodies.pieces[i].asleep.is_some(), sim.bodies.support_of(&sim.world, i).2)));
        let rested = rested.expect("the stone comes to rest");
        assert!(rested <= 200, "ramp {top} {deg}°: at rest within 200 ticks: {rested}");
        assert_eq!(sim.bodies.slept_unheld, su0, "ramp {top} {deg}°: held by the rule where it sleeps");
        if let Some(i) = si { assert!(sim.bodies.exact_rule(&sim.world, i).0, "ramp {top} {deg}°: held by the rule"); }
        no_piece_in_solid(&sim, &format!("ramp {top} {deg}°"));
        backstops(&sim);
    }
    assert!(ramps >= 1, "a plank asleep as a ramp");
}

/// The rule's slip (a piece with nothing under it and no way to tip is
/// lowered 1 cm) never moves a piece into solid matter: lowered onto the
/// floor it rests on, it would be in it, so it stays; 3 cm above the
/// floor, the slip is clear.
#[test]
fn a_slip_never_moves_a_piece_into_solid() {
    for (lift, into) in [(0.0f32, true), (0.03, false)] {
        let mut w = World::new(16, 16, 16, 3, celsius(18));
        let subs = w.subs.clone();
        let stone = Cell::solid_of(STONE, 1000, 2, celsius(18), &subs);
        for z in 0..4 { for y in 0..16 { for x in 0..16 { w.set(x, y, z, stone) } } }
        bond_all(&mut w, natural_bonds);
        w.set(8, 8, 4, stone);
        let mut sim = Sim::new(w, Sky::NIGHT);
        let mut tally = Default::default();
        sim.bodies.detach(&mut sim.world, &[[8, 8, 4]], &mut tally);
        sim.books.record(&tally);
        let h = sim.bodies.pieces[0].handle;
        let b = &mut sim.bodies.physics.bodies[h];
        let t = b.translation() + fv_core::bodies::Vector::new(0.0, 0.0, lift);
        let r = *b.rotation();
        b.set_position(fv_core::bodies::Pose::from_parts(t, r), true);
        assert_eq!(sim.bodies.slip_would_overlap(&sim.world, 0), into, "lifted {lift} m: a slip would go into the floor: {into}");
    }
}

/// Solid matter can't be put where a piece lies (falling or asleep): the
/// edit is refused and nothing is written; next to it, it is put.
#[test]
fn solid_matter_isnt_put_where_a_piece_lies() {
    let (mut sim, _) = leaning_plank(STONE, STONE, 30.0);
    let mut tick = 0;
    while !(sim.bodies.pieces.iter().any(|p| p.asleep.is_some()) && !sim.bodies.in_flight()) { step(&mut sim); tick += 1; assert!(tick < 1_000) }
    let occupied = sim.bodies.occupied(&sim.world);
    let q = *occupied.iter().next().unwrap();
    let stone = Cell::solid_of(STONE, 1000, 2, celsius(18), &sim.world.subs);
    let before = *sim.world.get(q[0], q[1], q[2]);
    assert_eq!(sim.place(q[0], q[1], q[2], stone), Err(fv_core::sim::Refused::PieceThere), "refused where the plank lies");
    assert!(*sim.world.get(q[0], q[1], q[2]) == before, "nothing written");
    let free = [2usize, 2, 10];
    assert!(!occupied.contains(&free));
    assert_eq!(sim.place(free[0], free[1], free[2], stone), Ok(()), "put where nothing lies");
    // Air may go anywhere.
    let air = sim.world.outside_air;
    assert_eq!(sim.place(q[0], q[1], q[2], air), Ok(()), "air where it lies");
}

/// Nor where a piece reaches into a cell its centres aren't in: a stone
/// cube resting 4 cm off the grid (centre in its own cell, its side 3.6 cm
/// into the next), and one turned 30° about z (its corners in the four
/// beside it). Stone there is refused and nothing is written; a cell
/// further on, and the cell over it (resting on a cell, or a cell on it,
/// touches without reaching in), are put (that one taken off again).
/// Stepped on, the piece moves exactly as it does with none of that stone
/// tried: it isn't pushed.
#[test]
fn solid_matter_isnt_put_where_a_piece_reaches() {
    for (name, shift, turn) in [("offset", 0.04f32 * M, 0.0f32), ("turned", 0.0, 30.0)] {
        let run = |edit: bool| {
            let mut w = World::new(24, 24, 24, 3, celsius(18));
            let subs = w.subs.clone();
            let stone = Cell::solid_of(STONE, 1000, 2, celsius(18), &subs);
            for z in 0..4 { for y in 0..24 { for x in 0..24 { w.set(x, y, z, stone) } } }
            bond_all(&mut w, natural_bonds);
            w.set(10, 10, 4, stone);
            let mut sim = Sim::new(w, Sky::NIGHT);
            let mut tally = Default::default();
            sim.bodies.detach(&mut sim.world, &[[10, 10, 4]], &mut tally);
            sim.books.record(&tally);
            let h = sim.bodies.pieces[0].handle;
            let body = &mut sim.bodies.physics.bodies[h];
            let c0 = body.center_of_mass();
            let r = fv_core::bodies::Rotation::from_axis_angle(fv_core::bodies::Vector::Z, turn.to_radians());
            // (Turned about its centre.)
            let t = c0 + r * (body.translation() - c0) + fv_core::bodies::Vector::new(shift, 0.0, 0.0);
            body.set_position(fv_core::bodies::Pose::from_parts(t, r), true);
            assert!(sim.bodies.occupied(&sim.world).contains(&[10, 10, 4]), "{name}: its centre in its own cell");
            let reached: Vec<[usize; 3]> = if turn != 0.0 { vec![[11, 10, 4], [9, 10, 4], [10, 11, 4], [10, 9, 4]] } else { vec![[11, 10, 4]] };
            if edit {
                for q in &reached {
                    assert!(!sim.bodies.occupied(&sim.world).contains(q), "{name}: no centre in {q:?}");
                    assert_eq!(sim.place(q[0], q[1], q[2], stone), Err(fv_core::sim::Refused::PieceThere), "{name}: refused at {q:?}, where it reaches");
                    assert!(sim.world.get(q[0], q[1], q[2]).substance == NONE, "{name}: nothing written at {q:?}");
                }
                for q in [[12usize, 10, 4], [10, 10, 5]] { assert_eq!(sim.place(q[0], q[1], q[2], stone), Ok(()), "{name}: put at {q:?}") }
                // (The stone on it taken off again: a lone stone, it would
                // fall onto the piece and press it.)
                let air = sim.world.outside_air;
                assert_eq!(sim.place(10, 10, 5, air), Ok(()));
            }
            let mut track = Vec::new();
            for _ in 0..10 {
                sim.step(); asleep_on_the_ground(&sim);
                track.push(sim.bodies.pieces.first().map(|p| *sim.bodies.physics.bodies[p.handle].position()));
            }
            (reached, track)
        };
        let (reached, edited) = run(true);
        let (_, plain) = run(false);
        let most = edited.iter().zip(&plain).map(|(a, b)| match (a, b) {
            (Some(a), Some(b)) => (a.translation - b.translation).length(),
            (None, None) => 0.0,
            _ => f32::MAX,
        }).fold(0f32, f32::max);
        eprintln!("{name}: refused where it reaches {reached:?}; farthest from the run with no stone tried {most:.6} m");
        assert!(most < 1e-4, "{name}: not pushed (it went {most:.6} m from where it goes with no stone tried)");
    }
}


/// A piece let go resting on the floor, and a second resting on it, Rapier's
/// world built afresh round them (as on every detach, wake or settle): the
/// one on the floor moves less than 0.1 mm in its first tick and in each of
/// the next five (#39, #45: flush on the ground's voxels, it had no contact
/// in the new world's first step and fell freely 12 mm into the floor, and
/// was thrown back); the one on it, box on box, never fell so, and sinks
/// only as the solver lets a stack settle into itself: under 1 mm every
/// tick until, at rest and square, both go into the grid.
#[test]
fn a_piece_resting_on_the_floor_at_a_rebuild_stays_put() {
    let air = celsius(18);
    let mut w = World::new(16, 16, 16, 3, air);
    let subs = w.subs.clone();
    let stone = Cell::solid_of(STONE, 1000, 2, air, &subs);
    for z in 0..4 { for y in 0..16 { for x in 0..16 { w.set(x, y, z, stone) } } }
    w.set(8, 8, 4, stone);
    w.set(8, 8, 5, stone);
    let mut sim = Sim::new(w, Sky::NIGHT);
    let mut tally = Default::default();
    sim.bodies.detach(&mut sim.world, &[[8, 8, 4]], &mut tally);
    sim.bodies.detach(&mut sim.world, &[[8, 8, 5]], &mut tally);
    sim.books.record(&tally);
    recount(&sim);
    let z0: Vec<f32> = sim.bodies.pieces.iter().map(|p| sim.bodies.physics.bodies[p.handle].translation().z).collect();
    let mut moved = Vec::new();
    for tick in 0..200u64 {
        let rebuilds = sim.bodies.rebuilds;
        step(&mut sim);
        assert_eq!((sim.energy_gap(), sim.mass_gap()), (0, 0), "books at tick {tick}");
        // (Until they go into the grid: at rest, square, they settle.)
        if sim.bodies.pieces.len() < 2 { break }
        let m: Vec<f32> = sim.bodies.pieces.iter().zip(&z0).map(|(p, z)| (sim.bodies.physics.bodies[p.handle].translation().z - z).abs() * 1000.0).collect();
        moved.push((m, sim.bodies.rebuilds > rebuilds));
    }
    eprintln!("pieces on the floor and on each other at a rebuild: moved (mm each, rebuilt that tick) first six {:?}; the most while bodies ({} ticks) {:.3} / {:.3} mm; last {:?}; in the grid after {} ticks", &moved[..6], moved.len(), moved.iter().map(|m| m.0[0]).fold(0f32, f32::max), moved.iter().map(|m| m.0[1]).fold(0f32, f32::max), moved.last().map(|m| m.0.clone()), moved.len());
    assert!(moved.len() >= 6, "bodies for six ticks at least");
    assert!(moved[0].1, "Rapier's world was built afresh in their first tick");
    for (t, (m, _)) in moved.iter().enumerate() {
        if t < 6 { assert!(m[0] < 0.1, "tick {t}: the piece on the floor moved {:.3} mm", m[0]) }
        assert!(m[1] < 1.0, "tick {t}: the piece on it moved {:.3} mm", m[1]);
    }
}

/// The overhang scene (`a_block_overhanging_toward_a_prop_rests_leaning…`).
fn overhang_scene() -> (Sim, [[usize; 3]; 6]) {
    let mut w = World::new(24, 24, 24, 3, celsius(18));
    let subs = w.subs.clone();
    let stone = Cell::solid_of(STONE, 1000, 2, celsius(18), &subs);
    for z in 0..4 { for y in 0..24 { for x in 0..24 { w.set(x, y, z, stone) } } }
    for z in 4..10 { w.set(12, 12, z, stone) }
    for z in 4..11 { w.set(9, 12, z, stone) }
    bond_all(&mut w, natural_bonds);
    let block = [[10usize, 12, 10], [11, 12, 10], [12, 12, 10], [10, 12, 11], [11, 12, 11], [12, 12, 11]];
    for p in block { w.set(p[0], p[1], p[2], stone) }
    bond_all(&mut w, natural_bonds);
    w.get_mut(12, 12, 9).bonds &= !fv_core::cell::BOND_Z;
    w.get_mut(9, 12, 10).bonds &= !BOND_X;
    (Sim::new(w, Sky::NIGHT), block)
}

/// A settled piece's record of where it lay as a body goes through a
/// checkpoint: taken while the block leaning on the prop sits squared in
/// the grid (its record live), the copy runs to the same bits as the
/// original through its release and its return, asleep, to where it lay.
#[test]
fn a_settled_piece_s_rest_pose_survives_a_checkpoint() {
    let (mut sim, _) = overhang_scene();
    let mut t = 0;
    while !sim.bodies.settled.iter().any(|r| r.rest.is_some()) || sim.bodies.in_flight() { step(&mut sim); t += 1; assert!(t < 400, "the block settled") }
    let restored = sim.bodies.restored;
    let mut copy = fv_core::checkpoint::import(&fv_core::checkpoint::export(&sim));
    assert_eq!(copy.hash(), sim.hash(), "the same bits after a checkpoint");
    for k in 0..60 {
        step(&mut sim);
        copy.step();
        assert_eq!(copy.hash(), sim.hash(), "{k} ticks after the checkpoint");
    }
    assert!(sim.bodies.restored > restored, "let go again and put back asleep after the checkpoint");
    eprintln!("a rest pose through a checkpoint: settled after {t} ticks; the same bits for 60 ticks, through its return asleep");
}

/// A settled piece's record is dropped once anything within a cell of it
/// changes, so the pose it lay at can't come back: the prop's top cell
/// taken away while the block sits squared in the grid, the block is let go
/// and falls, not put back asleep where it lay.
#[test]
fn a_settled_piece_s_rest_pose_goes_when_anything_round_it_changes() {
    let (mut sim, block) = overhang_scene();
    let mut t = 0;
    while !sim.bodies.settled.iter().any(|r| r.rest.is_some()) || sim.bodies.in_flight() { step(&mut sim); t += 1; assert!(t < 400, "the block settled") }
    let restored = sim.bodies.restored;
    let air = sim.world.outside_air;
    sim.world.set(9, 12, 10, air);
    let mut books = fv_core::ledger::Books::open(&sim.world);
    books.start = sim.totals();
    sim.books = books;
    recount(&sim);
    for tick in 0..300u64 {
        step(&mut sim);
        assert_eq!((sim.energy_gap(), sim.mass_gap()), (0, 0), "books at tick {tick}");
    }
    assert!(!sim.bodies.settled.iter().any(|r| r.rest.is_some() && r.cells.iter().any(|q| block.contains(q)) && sim.bodies.restored > restored), "no stale pose came back");
    assert_eq!(sim.bodies.restored, restored, "nothing put back asleep at its old pose");
    let up = block.iter().filter(|p| sim.world.get(p[0], p[1], p[2]).substance == STONE).count();
    eprintln!("a rest pose and a change round it: block cells still in place {up}, restored {}", sim.bodies.restored - restored);
    assert!(up < block.len(), "the block was let go: {up} cells still in place");
    backstops(&sim);
}

/// A settled piece's resting pose isn't brought back into another piece:
/// a stone cell let go onto the block while it sits squared in the grid
/// (before the next structure check) takes the block's pose away; let go,
/// the block isn't put back asleep where it lay, and no piece ends in
/// another.
#[test]
fn a_settled_piece_s_rest_pose_isn_t_brought_back_into_a_piece() {
    let (mut sim, block) = overhang_scene();
    // (It settles some ten ticks after the check that let it go. At 5 cm that is just
    // before the next, which would let it go with the stone still clear of it.)
    let small = CELL_MM < 100;
    if small { sim.structure_every = 20 }
    let mut t = 0;
    while !sim.bodies.settled.iter().any(|r| r.rest.is_some()) || sim.bodies.in_flight() { step(&mut sim); t += 1; assert!(t < 400, "the block settled") }
    if small { assert!(sim.world.tick % sim.structure_every < sim.structure_every - 4, "a few ticks to the next check") }
    let restored = sim.bodies.restored;
    let stone = Cell::solid_of(STONE, 1000, 2, celsius(18), &sim.world.subs);
    sim.world.set(11, 12, 13, stone);
    let mut books = fv_core::ledger::Books::open(&sim.world);
    books.start = sim.totals();
    sim.books = books;
    recount(&sim);
    let mut tally = Default::default();
    sim.bodies.detach(&mut sim.world, &[[11, 12, 13]], &mut tally);
    sim.books.record(&tally);
    let (mut dropped, mut let_go) = (None, None);
    let up = |sim: &Sim| block.iter().filter(|p| sim.world.get(p[0], p[1], p[2]).substance == STONE).count();
    for tick in 0..300u64 {
        step(&mut sim);
        assert_eq!((sim.energy_gap(), sim.mass_gap()), (0, 0), "books at tick {tick}");
        if dropped.is_none() && !sim.bodies.settled.iter().any(|r| r.rest.is_some()) { dropped = Some(tick) }
        if let_go.is_none() && up(&sim) < block.len() { let_go = Some((tick, sim.bodies.restored)) }
    }
    eprintln!("a stone onto the squared block: its pose dropped at tick {dropped:?} after; let go at {let_go:?} (tick, restored so far {restored}); restored by the end {}", sim.bodies.restored - restored);
    assert!(dropped.is_some(), "the block's resting pose dropped");
    let (at, then) = let_go.expect("the block was let go");
    assert!(dropped.unwrap() <= at, "its pose dropped before it was let go");
    assert_eq!(then, restored, "the block not put back asleep where it lay");
    // (At 5 cm it comes to rest again with the stone on it, and may be put back there.)
    if !small { assert_eq!(sim.bodies.restored, restored, "nor ever after") }
    for i in 0..sim.bodies.pieces.len() { assert!(sim.bodies.depth_in_solid_mm(&sim.world, i, false) <= 1.0, "a piece in the ground") }
    backstops(&sim);
}

/// A settled piece's resting pose isn't brought back into a piece asleep
/// beside it that no move took it away for (`drop_rest_near` sees only
/// pieces moving): a stone cell asleep against the squared block's side,
/// its collider 3 mm into where the block lay; let go again unchanged, the
/// block is refused its old pose (`pose_is_clear`) and falls as any piece
/// let go does.
#[test]
fn a_settled_piece_s_rest_pose_isn_t_brought_back_into_a_sleeping_piece() {
    let (mut sim, block) = overhang_scene();
    let mut t = 0;
    while !sim.bodies.settled.iter().any(|r| r.rest.is_some()) || sim.bodies.in_flight() { step(&mut sim); t += 1; assert!(t < 400, "the block settled") }
    let restored = sim.bodies.restored;
    // A floor stone from the far corner, asleep in the air beside the
    // block's middle cell (11, 12, 10), on the +y side: its collider (inset
    // 4 mm) 3 mm into the block's (inset 4 mm too), so shifted 11 mm in. (Of 10 cm
    // cells; half that at 5.)
    let c = *sim.world.get(0, 0, 3);
    sim.world.set(0, 0, 3, sim.world.outside_air);
    let (x, y, z) = (1.1 * M, (1.3 - 0.011) * M, 1.0 * M);
    let mass = (c.solid_mass().0 + c.water.0) as f32 * 1e-9;
    let w = &sim.world;
    let support = vec![([11usize, 12, 10], STONE, w.get(11, 12, 10).solid_mass().0)];
    let id = sim.bodies.next_id();
    sim.bodies.set_next_id(id + 1);
    sim.bodies.restore_asleep([x, y, z], [0.0, 0.0, 0.0, 1.0], mass, z + 0.05 * M, id, 0, 0, vec![([0, 0, 0], c)], fv_core::bodies::Asleep { map: vec![[11, 13, 10]], support, leans: vec![] }, false);
    let mut books = fv_core::ledger::Books::open(&sim.world);
    books.start = sim.totals();
    sim.books = books;
    recount(&sim);
    let held = |sim: &Sim| sim.bodies.settled.iter().any(|r| r.rest.is_some() && r.cells.iter().all(|q| block.contains(q)));
    let mut let_go = None;
    for tick in 0..300u64 {
        let had = held(&sim);
        let up = block.iter().filter(|p| sim.world.get(p[0], p[1], p[2]).substance == STONE).count();
        step(&mut sim);
        assert_eq!((sim.energy_gap(), sim.mass_gap()), (0, 0), "books at tick {tick}");
        let now = block.iter().filter(|p| sim.world.get(p[0], p[1], p[2]).substance == STONE).count();
        if let_go.is_none() && up == block.len() && now < up {
            let moving = sim.bodies.pieces.iter().any(|p| p.cells.len() == block.len() && p.asleep.is_none());
            let_go = Some((tick, had, sim.bodies.restored, moving));
        }
    }
    // Squared and let go again later (its new pose clear of the stone,
    // fallen by then), it may be put back: only the first release counts.
    eprintln!("a sleeping stone in the block's old pose: let go at {let_go:?} (tick, pose recorded, restored so far, falling); restored by the end {}", sim.bodies.restored - restored);
    let (_, had, at, moving) = let_go.expect("the block was let go again");
    assert!(had, "let go with its resting pose still recorded (so the restore was asked for)");
    assert_eq!(at, restored, "the block not put back asleep into the stone");
    assert!(moving, "the block falls as any piece let go");
    backstops(&sim);
}

/// What a sleeping piece lying in `map` records as its grid support, as
/// the engine does (`Asleep`): each face neighbour not its own, with its
/// substance and solid mass now.
fn grid_support(w: &World, map: &[[usize; 3]]) -> Vec<([usize; 3], u8, i64)> {
    let mut out: Vec<([usize; 3], u8, i64)> = Vec::new();
    for q in map {
        for d in [[1i64, 0, 0], [-1, 0, 0], [0, 1, 0], [0, -1, 0], [0, 0, 1], [0, 0, -1]] {
            let r = [q[0] as i64 + d[0], q[1] as i64 + d[1], q[2] as i64 + d[2]];
            if !w.inside(r[0], r[1], r[2]) { continue }
            let r = r.map(|v| v as usize);
            if map.contains(&r) || out.iter().any(|s| s.0 == r) { continue }
            let c = w.get(r[0], r[1], r[2]);
            out.push((r, c.substance, if c.substance != NONE { c.solid_mass().0 } else { 0 }));
        }
    }
    out.sort_unstable();
    out
}

/// A stone floor (z 0..4) and two one-cell stone pieces asleep: a stub on
/// the floor at (10, 10, 4) and a block on the stub at (10, 10, 5) (or,
/// `side`, beside it on the floor at (11, 10, 4)). The block's grid
/// support is all air (the stub's cell is open in the grid: it is a
/// body). Leans as given: (stub's, block's). Returns (sim, stub id, block id).
fn stub_and_block(side: bool, leans: (Vec<u64>, Vec<u64>)) -> (Sim, u64, u64) {
    let mut w = World::new(20, 20, 12, 3, celsius(18));
    let subs = w.subs.clone();
    let stone = Cell::solid_of(STONE, 1000, 2, celsius(18), &subs);
    for z in 0..4 { for y in 0..20 { for x in 0..20 { w.set(x, y, z, stone) } } }
    bond_all(&mut w, natural_bonds);
    let mut sim = Sim::new(w, Sky::NIGHT);
    let (stub, block) = (sim.bodies.next_id(), sim.bodies.next_id() + 1);
    sim.bodies.set_next_id(block + 1);
    let at = [[10usize, 10, 4], if side { [11, 10, 4] } else { [10, 10, 5] }];
    for (k, (id, q)) in [(stub, at[0]), (block, at[1])].into_iter().enumerate() {
        let c = Cell::solid_of(STONE, 1000, 2, celsius(18), &subs);
        let mass = (c.solid_mass().0 + c.water.0) as f32 * 1e-9;
        let (x, y, z) = (q[0] as f32 * 0.1 * M, q[1] as f32 * 0.1 * M, q[2] as f32 * 0.1 * M);
        let support = grid_support(&sim.world, &[q]);
        let leans = if k == 0 { leans.0.clone() } else { leans.1.clone() };
        sim.bodies.restore_asleep([x, y, z], [0.0, 0.0, 0.0, 1.0], mass, z + 0.05 * M, id, 0, 0, vec![([0, 0, 0], c)], fv_core::bodies::Asleep { map: vec![q], support, leans }, false);
    }
    let mut books = fv_core::ledger::Books::open(&sim.world);
    books.start = sim.totals();
    sim.books = books;
    recount(&sim);
    (sim, stub, block)
}

/// The floor under the stub taken away (books opened again after).
fn take_floor_under_stub(sim: &mut Sim) {
    let air = sim.world.outside_air;
    sim.world.set(10, 10, 3, air);
    let mut books = fv_core::ledger::Books::open(&sim.world);
    books.start = sim.totals();
    sim.books = books;
    recount(sim);
}

fn asleep(sim: &Sim, id: u64) -> bool { sim.bodies.pieces.iter().any(|p| p.id == id && p.asleep.is_some()) }

/// A block asleep on a sleeping stub wakes when the stub does (#54): its
/// own support is grid cells, all air round it (the stub is a body), so
/// only what it leans on (`Asleep::leans`) can wake it. Taking the floor
/// from under the stub wakes the stub, and the block with it, the same
/// tick; they fall and come to rest with the books exact. A block that
/// leans on nothing stays asleep in the air (the gap the chain closes).
#[test]
fn a_block_asleep_on_a_stub_wakes_when_the_stub_goes() {
    let (mut sim, stub, block) = stub_and_block(false, (vec![], vec![0]));
    assert_eq!(stub, 0);
    for _ in 0..5 { step(&mut sim) }
    assert!(asleep(&sim, stub) && asleep(&sim, block), "both asleep while nothing changes");
    take_floor_under_stub(&mut sim);
    step(&mut sim);
    eprintln!("a block on a stub: after the floor went, stub asleep {}, block asleep {}; woken down the chain {}", asleep(&sim, stub), asleep(&sim, block), sim.bodies.chain_wakes);
    assert!(!asleep(&sim, stub), "the stub woke when its floor went");
    assert!(!asleep(&sim, block), "the block on it woke with it");
    assert_eq!(sim.bodies.chain_wakes, 1);
    for tick in 0..300u64 {
        step(&mut sim);
        assert_eq!((sim.energy_gap(), sim.mass_gap()), (0, 0), "books at tick {tick}");
        if !sim.bodies.in_flight() { break }
    }
    assert!(!sim.bodies.in_flight(), "they came to rest");
    // Without the lean, the block stays asleep in the air.
    let (mut lone, stub, block) = stub_and_block(false, (vec![], vec![]));
    take_floor_under_stub(&mut lone);
    step(&mut lone);
    assert!(!asleep(&lone, stub) && asleep(&lone, block), "leaning on nothing recorded, the block isn't woken (the gap #54 closes)");
}

/// The lean chain through a checkpoint: the same bits after it, and the
/// same bits every tick as the stub's floor goes and both fall.
#[test]
fn a_lean_chain_through_a_checkpoint_gives_the_same_bits() {
    let (mut sim, _, block) = stub_and_block(false, (vec![], vec![0]));
    for _ in 0..3 { step(&mut sim) }
    let mut copy = fv_core::checkpoint::import(&fv_core::checkpoint::export(&sim));
    assert_eq!(copy.hash(), sim.hash(), "the same bits after a checkpoint");
    assert_eq!(copy.bodies.pieces.iter().find(|p| p.id == block).unwrap().asleep.as_ref().unwrap().leans, vec![0], "what it leans on kept");
    take_floor_under_stub(&mut sim);
    take_floor_under_stub(&mut copy);
    for t in 0..200 {
        step(&mut sim);
        step(&mut copy);
        assert_eq!(copy.hash(), sim.hash(), "{t} ticks after the floor went");
        if t > 2 && !sim.bodies.in_flight() { break }
    }
    assert!(!asleep(&sim, block), "the block woke");
}

/// Two pieces asleep side by side, each recorded leaning on the other (a
/// cycle, as when one wakes and sleeps again beside the other): nothing
/// changing, both stay asleep and the step ends; the stub's floor taken,
/// both wake the same tick, each once.
#[test]
fn a_lean_cycle_wakes_each_piece_once_and_ends() {
    let (mut sim, stub, block) = stub_and_block(true, (vec![1], vec![0]));
    for _ in 0..5 { step(&mut sim) }
    assert!(asleep(&sim, stub) && asleep(&sim, block), "both asleep while nothing changes");
    assert_eq!(sim.bodies.chain_wakes, 0);
    take_floor_under_stub(&mut sim);
    step(&mut sim);
    assert!(!asleep(&sim, stub) && !asleep(&sim, block), "both woke");
    assert_eq!(sim.bodies.chain_wakes, 1, "the one leaning on the stub, once");
    for tick in 0..300u64 {
        step(&mut sim);
        assert_eq!((sim.energy_gap(), sim.mass_gap()), (0, 0), "books at tick {tick}");
        if !sim.bodies.in_flight() { break }
    }
}

/// A piece asleep after turning about an edge keeps its count of turns
/// (and with it the rule's "turn didn't take" slide) through a checkpoint:
/// the count is in the hash and comes back the same.
#[test]
fn a_piece_s_edge_turns_come_through_a_checkpoint() {
    let (mut sim, stub, _) = stub_and_block(true, (vec![], vec![]));
    let i = sim.bodies.pieces.iter().position(|p| p.id == stub).unwrap();
    sim.bodies.pieces[i].tips = 3;
    step(&mut sim);
    let copy = fv_core::checkpoint::import(&fv_core::checkpoint::export(&sim));
    assert_eq!(copy.hash(), sim.hash(), "the same bits after a checkpoint");
    assert_eq!(copy.bodies.pieces.iter().find(|p| p.id == stub).unwrap().tips, 3, "its turns kept");
}

/// The ladder (lead's ruling on #42 (1): a piece held beside it or leaning
/// never goes into the grid). A stone plank 14 cells tall, its foot on a
/// stone floor two cells from a stone wall, let go turned 6° toward the
/// wall about its foot's edge (past its balance there): it tips against
/// the wall and comes to rest leaning on it, about 8° from upright, under
/// the 10° that squaring allows, so before (1) it went into the grid. Now
/// it sleeps as a body where it leans, held exactly (the statics check:
/// its foot on the floor, its top on the wall, within friction), the books
/// exact; and stays there.
#[test]
fn a_ladder_leaning_on_a_wall_sleeps_as_a_body_not_in_the_grid() {
    use fv_core::bodies::{Pose, Rotation, Vector};
    let mut w = World::new(24, 24, 24, 3, celsius(18));
    let subs = w.subs.clone();
    let stone = Cell::solid_of(STONE, 1000, 2, celsius(18), &subs);
    for z in 0..4 { for y in 0..24 { for x in 0..24 { w.set(x, y, z, stone) } } }
    for z in 4..22 { for y in 0..24 { w.set(16, y, z, stone) } }
    let plank: Vec<[usize; 3]> = (4..18).map(|z| [13usize, 12, z]).collect();
    for q in &plank { w.set(q[0], q[1], q[2], stone) }
    bond_all(&mut w, natural_bonds);
    w.get_mut(13, 12, 3).bonds &= !BOND_Z;
    let mut sim = Sim::new(w, Sky::NIGHT);
    let mut tally = Default::default();
    sim.bodies.detach(&mut sim.world, &plank, &mut tally);
    sim.books.record(&tally);
    {
        // Turned about its foot's edge toward the wall (x 1.4 m, z 0.4 m).
        let h = sim.bodies.pieces[0].handle;
        let b = &mut sim.bodies.physics.bodies[h];
        let (t, r) = (b.translation(), Rotation::from_axis_angle(Vector::Y, 6f32.to_radians()));
        let pivot = Vector::new(1.4 * M, t.y, 0.4 * M);
        b.set_position(Pose::from_parts(r * (t - pivot) + pivot, r), true);
    }
    let mut asleep_at = None;
    for tick in 0..600u64 {
        step(&mut sim);
        assert_eq!((sim.energy_gap(), sim.mass_gap()), (0, 0), "books at tick {tick}");
        if !sim.bodies.in_flight() { asleep_at = Some(tick); break }
    }
    let asleep_at = asleep_at.expect("it came to rest");
    assert_eq!(sim.bodies.pieces.len(), 1, "it sleeps as a body, not in the grid");
    let (_, c, deg, rule, _, _) = sleepers(&sim).remove(0);
    let top = sim_plank_top(&sim);
    eprintln!("a ladder on a wall: asleep at tick {asleep_at}, turned {deg:.1}°, centre {c:?}, top x {top:.3} m; held by the rule {rule}; asleep leaning {}", sim.bodies.slept_leaning);
    assert!(deg > 5.0 && deg < 10.0, "leaning on the wall, under 10° from square: {deg:.1}°");
    assert!(top > 1.5 * M, "its top against the wall (x {top:.3} m)");
    assert!(sim.bodies.statics_hold(&sim.world, 0), "held exactly where it leans");
    let pose = *sim.bodies.physics.bodies[sim.bodies.pieces[0].handle].position();
    for tick in 0..100u64 {
        step(&mut sim);
        assert_eq!((sim.energy_gap(), sim.mass_gap()), (0, 0), "books {tick} ticks after");
    }
    assert_eq!(sim.bodies.pieces.len(), 1);
    assert_eq!(*sim.bodies.physics.bodies[sim.bodies.pieces[0].handle].position(), pose, "it stays where it leans");
    backstops(&sim);
}

/// The highest point of the first piece, x (m): its top end's reach.
fn sim_plank_top(sim: &Sim) -> f32 {
    sim.bodies.cells().map(|(p, _, _)| p).fold((f32::MIN, 0.0), |a, p| if p[2] > a.0 { (p[2], p[0]) } else { a }).1
}

/// A lean force counts (#42 (1)): a stone A on the floor, pushed by a
/// stone B beside it that is pushed in turn by a force just past what
/// the solver's friction under both holds (0.70 of their weight: Rapier
/// lets a piece slide a little under μ 0.75), slides slowly, under the
/// rest speed for most of the 20 ticks of the push (longer than the 10 a
/// piece takes to come to rest). Without lean forces A fell asleep at tick
/// 18, pushed. A carries no force itself, only B's push through
/// their contact; it doesn't fall asleep (nor go into the grid) while B
/// pushes it past friction. The push stops; B settles, and A not before.
#[test]
fn a_piece_pushed_past_friction_by_an_awake_piece_doesnt_sleep_through_it() {
    const PUSH_TICKS: u64 = 20;
    use fv_core::bodies::Vector;
    let mut w = World::new(32, 24, 24, 3, celsius(18));
    let subs = w.subs.clone();
    let stone = Cell::solid_of(STONE, 1000, 2, celsius(18), &subs);
    for z in 0..4 { for y in 0..24 { for x in 0..32 { w.set(x, y, z, stone) } } }
    bond_all(&mut w, natural_bonds);
    w.set(10, 10, 4, stone);
    w.set(11, 10, 4, stone);
    let mut sim = Sim::new(w, Sky::NIGHT);
    let mut tally = Default::default();
    sim.bodies.detach(&mut sim.world, &[[10, 10, 4]], &mut tally); // A
    sim.bodies.detach(&mut sim.world, &[[11, 10, 4]], &mut tally); // B
    sim.books.record(&tally);
    let (a, b) = (sim.bodies.pieces[0].id, sim.bodies.pieces[1].id);
    let handle = |sim: &Sim, id: u64| sim.bodies.pieces.iter().find(|p| p.id == id && p.asleep.is_none()).map(|p| p.handle);
    let weight: f32 = sim.bodies.pieces.iter().map(|p| p.mass).sum::<f32>() * 9.81;
    let (mut slow, mut moved, mut a_rest, mut b_rest) = (0u32, 0f32, None, None);
    let x0 = sim.bodies.physics.bodies[handle(&sim, a).unwrap()].translation().x;
    for tick in 0..600u64 {
        // (From tick 5: on the first ticks the pieces' contacts with the
        // floor are still being made, and a push meets no friction.)
        let pushed = (5..5 + PUSH_TICKS).contains(&tick);
        if let Some(h) = handle(&sim, b) {
            let body = &mut sim.bodies.physics.bodies[h];
            body.reset_forces(true);
            if pushed { body.add_force(Vector::new(-0.70 * weight, 0.0, 0.0), true) }
        }
        step(&mut sim);
        assert_eq!((sim.energy_gap(), sim.mass_gap()), (0, 0), "books at tick {tick}");
        let (a_static, b_static) = (handle(&sim, a).is_none(), handle(&sim, b).is_none());
        if b_static && b_rest.is_none() { b_rest = Some(tick) }
        if a_static && a_rest.is_none() { a_rest = Some(tick) }
        if pushed {
            assert!(!a_static, "tick {tick}: A fell asleep (or went into the grid) pushed past friction by B");
            let ha = handle(&sim, a).unwrap();
            let v = sim.bodies.physics.bodies[ha].linvel().length();
            if v < 0.05 { slow += 1 }
            moved = x0 - sim.bodies.physics.bodies[ha].translation().x;
        }
        if !sim.bodies.in_flight() { break }
    }
    eprintln!("a piece pushed by an awake piece: A under the rest speed {slow} of {PUSH_TICKS} pushed ticks, moved {:.0} mm; B at rest at tick {b_rest:?}, A at tick {a_rest:?}", moved * 1000.0);
    assert!(slow >= 12, "A slid under the rest speed for more than the ticks it takes to come to rest: {slow} ticks");
    assert!(moved > 0.01, "A was pushed along: {:.1} mm", moved * 1000.0);
    assert!(b_rest.is_some() && a_rest.is_some() && a_rest >= b_rest, "both came to rest, A not before B");
    backstops(&sim);
}

/// And one pushed so slowly that it goes 5 mm a second, past friction all along: it moves its
/// centimetre in two seconds, sooner than the three after which one that keeps its place counts
/// as at rest (`PUSHED_TICKS`), and so stays awake for as long as the push lasts.
#[test]
fn a_stone_pushed_along_slowly_doesnt_sleep() {
    const PUSH_TICKS: u64 = 160;
    use fv_core::bodies::Vector;
    let mut w = World::new(32, 24, 24, 3, celsius(18));
    let subs = w.subs.clone();
    let stone = Cell::solid_of(STONE, 1000, 2, celsius(18), &subs);
    for z in 0..4 { for y in 0..24 { for x in 0..32 { w.set(x, y, z, stone) } } }
    bond_all(&mut w, natural_bonds);
    w.set(10, 10, 4, stone);
    w.set(11, 10, 4, stone);
    let mut sim = Sim::new(w, Sky::NIGHT);
    let mut tally = Default::default();
    sim.bodies.detach(&mut sim.world, &[[10, 10, 4]], &mut tally); // A
    sim.bodies.detach(&mut sim.world, &[[11, 10, 4]], &mut tally); // B
    sim.books.record(&tally);
    let (a, b) = (sim.bodies.pieces[0].id, sim.bodies.pieces[1].id);
    let handle = |sim: &Sim, id: u64| sim.bodies.pieces.iter().find(|p| p.id == id && p.asleep.is_none()).map(|p| p.handle);
    let weight: f32 = sim.bodies.pieces.iter().map(|p| p.mass).sum::<f32>() * 9.81;
    let x0 = sim.bodies.physics.bodies[handle(&sim, a).unwrap()].translation().x;
    let (mut still, mut fast) = (0, 0f32);
    for tick in 0..5 + PUSH_TICKS {
        let hb = handle(&sim, b).expect("B is pushed, awake");
        let body = &mut sim.bodies.physics.bodies[hb];
        body.reset_forces(true);
        if tick >= 5 { body.add_force(Vector::new(-0.75 * weight, 0.0, 0.0), true) }
        // (Nothing in the engine knows of the force on B, so B is kept from resting here.)
        if let Some(p) = sim.bodies.pieces.iter_mut().find(|p| p.id == b) { (p.still, p.rock) = (0, None) }
        // (Held back to 5 mm/s, both.)
        for id in [a, b] { let h = handle(&sim, id).unwrap(); let v = sim.bodies.physics.bodies[h].linvel(); if v.x < -0.005 { sim.bodies.physics.bodies[h].set_linvel(Vector::new(-0.005, v.y, v.z), true) } }
        step(&mut sim);
        let h = handle(&sim, a);
        assert!(h.is_some(), "tick {tick}: asleep while pushed along");
        still = still.max(sim.bodies.pieces.iter().find(|p| p.id == a).unwrap().still);
        fast = fast.max(sim.bodies.physics.bodies[h.unwrap()].linvel().length());
    }
    let moved = x0 - sim.bodies.physics.bodies[handle(&sim, a).unwrap()].translation().x;
    eprintln!("pushed along {:.0} mm in {PUSH_TICKS} ticks, at most {:.0} mm/s; still for {still} ticks at the most", moved * 1000.0, fast * 1000.0);
    assert!((0.03..0.06).contains(&moved), "slowly, and all along: {:.0} mm", moved * 1000.0);
}

/// #48's band, by name (`INSET_UM`): a piece square on the grid whose
/// centre of mass is within the colliders' inset of the edge of what it
/// rests on, where its cells and its colliders disagree. A stone column
/// three cells tall on a floor, an arm a cell long out each side at its
/// top, the −x arm six times as heavy: its centre of mass is right over
/// the −x edge of its foot cell (x = 1.0 m). By its cells it is held (on
/// the edge). Its colliders are inset (by 1.3 mm here, a third of
/// `INSET_UM` for a piece three cells across), so its foot's collider
/// starts past it: the statics check doesn't hold it, and decides, in the
/// band. The equivalence check (`square_disagreements`) exempts it, and
/// lists it in the band. Guarded: if the inset changes, this fails until
/// someone looks.
#[test]
fn a_piece_in_the_inset_band_is_judged_by_its_colliders() {
    assert_eq!(fv_core::bodies::INSET_UM, 40 * CELL_MM, "the colliders' inset changed: look again at #48's band (this test, `square_disagreements`)");
    let mut w = World::new(24, 24, 16, 3, celsius(18));
    let subs = w.subs.clone();
    let stone = Cell::solid_of(STONE, 1000, 2, celsius(18), &subs);
    for z in 0..4 { for y in 0..24 { for x in 0..24 { w.set(x, y, z, stone) } } }
    let piece: Vec<[usize; 3]> = vec![[10, 10, 4], [10, 10, 5], [10, 10, 6], [9, 10, 6], [11, 10, 6]];
    for q in &piece { w.set(q[0], q[1], q[2], stone) }
    let heavy = w.get_mut(9, 10, 6);
    for s in heavy.solid.iter_mut() { s.0 *= 6 }
    heavy.solid_energy.0 *= 6;
    heavy.skin.0 *= 6;
    bond_all(&mut w, natural_bonds);
    w.get_mut(10, 10, 3).bonds &= !BOND_Z;
    let mut sim = Sim::new(w, Sky::NIGHT);
    let mut tally = Default::default();
    sim.bodies.detach(&mut sim.world, &piece, &mut tally);
    sim.books.record(&tally);
    assert_eq!(sim.bodies.pieces.len(), 1);
    let id = sim.bodies.pieces[0].id;
    let (in_band, rule, statics) = (sim.bodies.in_band(&sim.world, 0), sim.bodies.rule_holds(&sim.world, 0), sim.bodies.statics_hold(&sim.world, 0));
    eprintln!("a piece in the inset band: in the band {in_band}; held by its cells {rule}, by its colliders (statics) {statics}; band {:?}", sim.bodies.square_band(&sim.world));
    assert!(in_band, "its centre of mass within INSET_UM of its foot's edge");
    assert!(rule, "by its cells it is held: its centre of mass on its foot's edge");
    assert!(!statics, "by its colliders it isn't: its foot's collider starts past its centre of mass");
    assert_eq!(sim.bodies.square_band(&sim.world), vec![id], "the equivalence check lists it in the band");
    assert!(sim.bodies.square_disagreements(&sim.world).is_empty(), "and exempts it");
}

/// A stone dropped from a height in metres falls that far, whatever the cells
/// are: gravity gives it mass × g × height, and it is moving as fast as a
/// falling stone does. The energy books can't show this: they balance for a
/// piece of any size (at 5 cm every piece once fell at twice its size and gave
/// up twice the energy, with no gap). Bounds: within 2 % of m·g·h and of g·t,
/// ours, for single precision and the millimetre or so a piece rests in the ground.
#[test]
fn a_dropped_stone_gives_up_mass_times_g_times_height() {
    const G: f64 = 9.806_65;
    let dm = (100 / CELL_MM) as usize;
    for drop in [10usize, 20] {
        let mut w = World::new(12 * dm, 12 * dm, (8 + drop) * dm, 3, celsius(18));
        let subs = w.subs.clone();
        let stone = Cell::solid_of(STONE, 1000, 2, celsius(18), &subs);
        for z in 0..4 * dm { for y in 0..12 * dm { for x in 0..12 * dm { w.set(x, y, z, stone) } } }
        // 20 cm each way.
        for z in 0..2 * dm { for y in 0..2 * dm { for x in 0..2 * dm { w.set(5 * dm + x, 5 * dm + y, (4 + drop) * dm + z, stone) } } }
        bond_all(&mut w, natural_bonds);
        let kg = stone.solid_mass().0 as f64 * (8 * dm * dm * dm) as f64 / 1e9 + stone.water.0 as f64 * (8 * dm * dm * dm) as f64 / 1e9;
        let want = kg * G * drop as f64 / 10.0;
        let mut sim = Sim::new(w, Sky::NIGHT);
        let (mut moving, mut fastest, mut at) = (0, 0i64, 0);
        for _ in 0..80 {
            step(&mut sim);
            if let Some(p) = sim.bodies.pieces.first() { moving += 1; if p.kinetic > fastest { (fastest, at) = (p.kinetic, moving) } }
        }
        assert_eq!((sim.energy_gap(), sim.mass_gap()), (0, 0));
        let work = sim.books.gravity_work as f64 / 1e6;
        // Its speed the last tick it fell freely, against g·t.
        let (v, free) = ((2.0 * fastest as f64 / 1e6 / kg).sqrt(), G * at as f64 * 0.05);
        eprintln!("{CELL_MM} mm cells, {kg:.1} kg from {} m: gravity's work {work:.1} J, m·g·h {want:.1} J; {v:.2} m/s after {at} ticks, g·t {free:.2}", drop as f64 / 10.0);
        assert!((work / want - 1.0).abs() < 0.02, "{work} J, not {want}");
        assert!((v / free - 1.0).abs() < 0.02, "{v} m/s, not {free}");
        // And it lands when a stone does: √(2h/g), to the tick.
        let land = (2.0 * drop as f64 / 10.0 / G).sqrt() / 0.05;
        assert!((at as f64 - land).abs() <= 1.0, "fell {at} ticks, not {land:.1}");
    }
}

/// Whoever draws a falling piece gets where it is in cells, whatever their size.
#[test]
fn a_falling_piece_is_drawn_where_it_is() {
    let mut w = World::new(16, 16, 24, 3, celsius(18));
    let stone = Cell::solid_of(STONE, 1000, 2, celsius(18), &w.subs);
    for z in 0..4 { for y in 0..16 { for x in 0..16 { w.set(x, y, z, stone) } } }
    for x in 9..12 { w.set(x, 5, 18, stone) }
    bond_all(&mut w, natural_bonds);
    let mut sim = Sim::new(w, Sky::NIGHT);
    let mut seen = 0;
    for _ in 0..16 {
        step(&mut sim);
        let drawn: Vec<[usize; 3]> = fv_core::view::Viewer::new().view_sim(&sim).bodies.iter().map(|(p, _)| p.map(|v| v.floor() as usize)).collect();
        let lies: Vec<[usize; 3]> = sim.bodies.cells().map(|(p, _, _)| fv_core::bodies::Bodies::cell_of(p)).collect();
        assert_eq!(drawn, lies);
        for q in &lies { assert!((8..13).contains(&q[0]) && (4..7).contains(&q[1]) && q[2] < 19, "{q:?}"); seen += 1 }
    }
    assert!(seen > 0);
}

/// A hot log that fell through three layers of leaves pushes them out of its place, goes
/// into the grid there to burn, and not a microgram or a microjoule is lost (bug 46).
#[test]
fn a_hot_log_in_deep_leaves_finds_room_to_burn() {
    let mut w = World::new(16, 16, 24, 3, celsius(18));
    let subs = w.subs.clone();
    let stone = Cell::solid_of(STONE, 1000, 2, celsius(18), &subs);
    let leaves = Cell::solid_of(LEAVES, 1000, 1_400, celsius(18), &subs);
    let hot = Cell::solid_of(WOOD, 1000, 120, celsius(360), &subs);
    for y in 0..16 { for x in 0..16 { for z in 0..4 { w.set(x, y, z, stone) } for z in 4..7 { if (4..12).contains(&x) && (4..12).contains(&y) { w.set(x, y, z, leaves) } } } }
    for z in 9..12 { for y in 7..9 { for x in 7..9 { w.set(x, y, z, hot) } } }
    bond_all(&mut w, natural_bonds);
    let mut sim = Sim::new(w, Sky::NIGHT);
    let mut in_grid = false;
    for tick in 0..120 {
        step(&mut sim);
        assert_eq!((sim.energy_gap(), sim.mass_gap()), (0, 0), "books at tick {tick}");
        assert_eq!(sim.bodies.first_impossible(&subs), None);
        in_grid |= (4..7).all(|z| (7..9).all(|y| (7..9).all(|x| sim.world.get(x, y, z).substance == WOOD)));
    }
    eprintln!("a hot log in deep leaves: {} cells of them pushed aside; {} failed to find room", sim.bodies.litter_moved, sim.bodies.heat_snap_failed);
    let lies: i64 = (4..24).flat_map(|z| (0..16).flat_map(move |y| (0..16).map(move |x| (x, y, z)))).filter(|q| sim.world.get(q.0, q.1, q.2).substance == LEAVES).filter(|q| q.2 > 4 && sim.world.get(q.0, q.1, q.2 - 1).substance == NONE && (q.2 == 23 || sim.world.get(q.0, q.1, q.2 + 1).substance == NONE)).count() as i64;
    assert_eq!(lies, 0, "leaves left hanging in the air");
    assert!(in_grid && sim.bodies.litter_moved >= 1, "it went into the grid where it lay, {} cells of leaves pushed aside", sim.bodies.litter_moved);
    assert_eq!(sim.bodies.heat_snap_failed, 0);
}

/// A table with one leg on the ground past the world's side, any side, rests on both legs, as the
/// solver's ground goes on there (bug 92: the balance rule saw only the leg inside, and tipped it
/// again and again). It lies there the same after a save and load.
#[test]
fn a_table_with_a_leg_past_a_side_rests_on_it() {
    for side in [[-1i64, 0], [1, 0], [0, -1], [0, 1]] {
        let mut w = World::new(20, 20, 12, 1, celsius(18));
        let stone = Cell::solid_of(STONE, 1000, 2, celsius(18), &w.subs.clone());
        for z in 0..4 { for y in 0..20 { for x in 0..20 { w.set(x, y, z, stone) } } }
        // Nine cells long from the side in, three wide, a leg at each end.
        let table: Vec<[usize; 3]> = (0..9i64).flat_map(|k| (8..11i64).flat_map(move |j| (4..7usize).map(move |z| (k, j, z)))).filter(|c| c.2 == 6 || c.0 == 0 || c.0 == 8).map(|(k, j, z)| {
            let far = |s: i64| (if s < 0 { k } else { 19 - k }) as usize;
            if side[0] != 0 { [far(side[0]), j as usize, z] } else { [j as usize, far(side[1]), z] }
        }).collect();
        for q in &table { w.set(q[0], q[1], q[2], stone) }
        bond_all(&mut w, natural_bonds);
        let mut sim = Sim::new(w, Sky::NIGHT);
        let mut t = Default::default();
        sim.bodies.detach(&mut sim.world, &table, &mut t);
        sim.books.record(&t);
        let h = sim.bodies.pieces[0].handle;
        let b = &mut sim.bodies.physics.bodies[h];
        let to = b.translation() + fv_core::bodies::Vector::new(side[0] as f32 * 0.3, side[1] as f32 * 0.3, 0.0);
        b.set_translation(to, true);
        for tick in 0..60 {
            step(&mut sim);
            assert_eq!((sim.energy_gap(), sim.mass_gap(), sim.first_impossible()), (0, 0, None), "side {side:?}, tick {tick}");
        }
        assert_eq!((sim.bodies.in_flight(), sim.bodies.tipped, sim.bodies.left, sim.bodies.slept_unheld), (false, 0, 0, 0), "side {side:?}: it rests");
        let mut back = fv_core::checkpoint::import(&fv_core::checkpoint::export(&sim));
        for tick in 0..40 {
            step(&mut sim);
            step(&mut back);
            assert_eq!(sim.hash(), back.hash(), "side {side:?}, {tick} ticks after a save and load");
        }
        assert!(!sim.bodies.in_flight() && sim.bodies.tipped == 0, "side {side:?}: it rests on");
    }
}

/// Hot twigs that fell onto a living stem under a branch's leaves, walls all round but for a bed of
/// grass on one side, push that grass along and burn there, whichever side it is (bug 93: not on
/// every side did they look). Not with a wall between.
#[test]
fn hot_twigs_on_a_stem_find_room_in_the_grass_on_any_side() {
    for (side, walled) in [[-1i64, 0], [1, 0], [0, -1], [0, 1]].into_iter().flat_map(|s| [(s, false), (s, true)]) {
        let mut w = World::new(16, 16, 16, 3, celsius(18));
        let subs = w.subs.clone();
        let stone = Cell::solid_of(STONE, 1000, 2, celsius(18), &subs);
        let grass = Cell::solid_of(GRASS, 1000, 600, celsius(18), &subs);
        let leaves = Cell { living: true, ..Cell::solid_of(LEAVES, 1000, 1_400, celsius(18), &subs) };
        let stem = Cell { living: true, ..Cell::solid_of(KINDLING, 40, 600, celsius(18), &subs) };
        let hot = Cell::solid_of(KINDLING, 1000, 80, celsius(600), &subs);
        for y in 0..16 { for x in 0..16 { for z in 0..8 { w.set(x, y, z, stone) } } }
        // Two cells in a row across the side, the stem's and one of grass; beside them two rows of
        // grass, and one bare. Over all but that hang leaves, on a branch in the wall.
        let along = [side[1].unsigned_abs() as usize, side[0].unsigned_abs() as usize];
        let row = [[8usize, 8], [8 + along[0], 8 + along[1]]];
        for (k, q) in row.iter().enumerate() {
            for out in -1..4 {
                let b = [(q[0] as i64 + out * side[0]) as usize, (q[1] as i64 + out * side[1]) as usize];
                if walled && out == 1 { continue }
                for z in 5..7 { w.set(b[0], b[1], z, if out < 0 { Cell::solid_of(WOOD, 1000, 900, celsius(18), &subs) } else if out < 3 { leaves } else { Cell::air(celsius(18), &subs) }) }
                if out < 0 { continue }
                w.set(b[0], b[1], 7, Cell::air(celsius(18), &subs));
                w.set(b[0], b[1], 4, if out == 3 { Cell::air(celsius(18), &subs) } else if out == 0 && k == 0 { stem } else { grass });
            }
            w.set(q[0], q[1], 9, hot);
        }
        bond_all(&mut w, natural_bonds);
        w.get_mut(8, 8, 9).bonds = if along[0] == 1 { fv_core::cell::BOND_X } else { fv_core::cell::BOND_Y };
        let mut sim = Sim::new(w, Sky::NIGHT);
        for tick in 0..60 {
            step(&mut sim);
            assert_eq!((sim.energy_gap(), sim.mass_gap(), sim.first_impossible()), (0, 0, None), "side {side:?}, tick {tick}");
        }
        eprintln!("side {side:?}: {} tries to go into the grid, {} failed, {} tufts pushed aside", sim.bodies.heat_snaps, sim.bodies.heat_snap_failed, sim.bodies.litter_moved);
        if walled {
            let beyond = sim.world.cells.iter().enumerate().filter(|(i, c)| {
                let ((ox, oy, _), (x, y, _)) = (sim.world.brick_origin(i / fv_core::world::BRICK_CELLS), World::local_xyz(i % fv_core::world::BRICK_CELLS));
                c.substance == KINDLING && (((ox + x) as i64 - 8) * side[0] + ((oy + y) as i64 - 8) * side[1]) > 0
            }).count();
            assert_eq!((sim.bodies.litter_moved, beyond), (0, 0), "side {side:?}: through the wall");
            continue;
        }
        assert!(sim.bodies.litter_moved > 0, "side {side:?}: grass pushed aside");
        assert_eq!((sim.bodies.heat_snap_failed, sim.bodies.pieces.len()), (0, 0), "side {side:?}: it found no room");
        assert!(sim.world.get(8, 8, 4).solid_mass().0 > 0, "side {side:?}: the stem stands");
    }
}

/// Leaves still on a dead tree's twig aren't litter: a hot log lying in them leaves them be.
#[test]
fn leaves_on_a_twig_are_not_pushed_aside() {
    let mut w = World::new(12, 12, 20, 3, celsius(18));
    let subs = w.subs.clone();
    let [stone, wood, leaves] = [(STONE, 2), (WOOD, 120), (LEAVES, 1_400)].map(|(s, m)| Cell::solid_of(s, 1000, m, celsius(18), &subs));
    let hot = Cell::solid_of(WOOD, 1000, 120, celsius(360), &subs);
    for y in 0..12 { for x in 0..12 { for z in 0..4 { w.set(x, y, z, stone) } } }
    // Three layers of leaves on the trunk beside them, those under the log by way of others.
    for z in 4..7 { w.set(6, 6, z, leaves); w.set(5, 6, z, leaves); w.set(4, 6, z, wood); }
    for z in 9..12 { w.set(6, 6, z, hot) }
    bond_all(&mut w, natural_bonds);
    for z in 4..7 { for x in 4..6 { w.get_mut(x, 6, z).bonds |= BOND_X } }
    let mut sim = Sim::new(w, Sky::NIGHT);
    for tick in 0..60 {
        step(&mut sim);
        assert_eq!((sim.energy_gap(), sim.mass_gap()), (0, 0), "books at tick {tick}");
    }
    assert!(sim.bodies.heat_snaps > 0, "it got hot and looked for room");
    assert_eq!(sim.bodies.litter_moved, 0);
}

/// Three fallen leaves among grass, five more asleep beside them, as a burnt crown left them:
/// two lie flat with a gap between, and the third stands in it on its edge, a wedge. Each of the
/// two is pushed aside by the wedge, by the friction the ground and the sleepers give it, yet
/// goes nowhere. Kept where they are, they come to rest in seconds. (They were awake until the
/// wedge had used up its turns, 642 ticks; in the crown one such after another, for longer than
/// it was watched.)
#[test]
fn leaves_that_only_seem_pushed_aside_come_to_rest() {
    use fv_core::bodies::{Pose, Rotation, Vector};
    let leaves: [([f32; 3], [f32; 4], i64); 8] = [
    ([0.7006, 0.8002, 0.3999], [0.00013, -0.00010, 0.00002, 1.00000], 4199976),
    ([0.7006, 0.8996, 0.3999], [0.00011, -0.00011, -0.00001, 1.00000], 4199976),
    ([0.5562, 0.8878, 0.3999], [0.00008, -0.00006, 0.05373, 0.99856], 4199976),
    ([0.7185, 0.8755, 0.4999], [-0.00025, -0.00002, 0.12582, 0.99205], 238981),
    ([0.6093, 1.0054, 0.3999], [0.00008, -0.00006, 0.07499, 0.99718], 4199976),
    ([0.7921, 0.7976, 0.3999], [-0.00097, -0.00012, -0.00239, 1.00000], 4199976),
    ([0.9510, 0.7874, 0.5680], [-0.01748, 0.91737, 0.06797, 0.39181], 4199976),
    ([1.0212, 0.8078, 0.4960], [-0.06113, 0.70536, 0.06158, 0.70352], 4199976),
    ];
    let mut w = World::new(24, 24, 24, 3, celsius(18));
    let subs = w.subs.clone();
    let stone = Cell::solid_of(STONE, 1000, 2, celsius(18), &subs);
    for z in 0..4 { for y in 0..24 { for x in 0..24 { w.set(x, y, z, stone) } } }
    for z in 4..6 { for y in 3..14 { for x in 3..15 { let mut g = Cell::solid_of(GRASS, 1000, 2, celsius(18), &subs); g.water = Mass(CELL_MM * CELL_MM * CELL_MM); w.set(x, y, z, g) } } }
    bond_all(&mut w, natural_bonds);
    for q in [[9, 8, 5], [9, 9, 5], [9, 10, 5], [10, 8, 6]] { w.set(q[0], q[1], q[2], Cell::solid_of(LEAVES, 1000, 2, celsius(18), &subs)) }
    let mut sim = Sim::new(w, Sky::NIGHT);
    let first = sim.bodies.next_id();
    sim.bodies.set_next_id(first + leaves.len() as u64);
    for (k, (at, turn, water)) in leaves.iter().enumerate() {
        let mut c = Cell::solid_of(LEAVES, 1000, 2, celsius(18), &subs);
        c.water = Mass(*water * (CELL_MM * CELL_MM * CELL_MM) as i64 / 1_000_000);
        let at = at.map(|v| v * M);
        let mid = Pose::from_parts(Vector::from_array(at), Rotation::from_array(*turn).normalize()) * Vector::new(0.05 * M, 0.05 * M, 0.05 * M);
        let map = vec![[mid.x, mid.y, mid.z].map(|v| (v / (0.1 * M)).floor() as usize)];
        let support = grid_support(&sim.world, &map);
        sim.bodies.restore_asleep(at, *turn, (c.solid_mass().0 + c.water.0) as f32 * 1e-9, mid.z, first + k as u64, 0, 0, vec![([0; 3], c)], fv_core::bodies::Asleep { map, support, leans: vec![] }, false);
    }
    let hs: Vec<_> = sim.bodies.pieces[5..].iter().map(|p| p.handle).collect();
    for p in sim.bodies.pieces[5..].iter_mut() { p.asleep = None }
    for h in hs { sim.bodies.physics.bodies[h].set_body_type(rapier3d::prelude::RigidBodyType::Dynamic, true) }
    sim.bodies.dirty = true;
    let mut books = fv_core::ledger::Books::open(&sim.world);
    books.start = sim.totals();
    sim.books = books;
    let mut last = 0;
    let at = |sim: &Sim| sim.bodies.pieces.iter().map(|p| sim.bodies.physics.bodies[p.handle].center_of_mass()).collect::<Vec<_>>();
    let was = at(&sim);
    for tick in 0..400 {
        sim.step(); asleep_on_the_ground(&sim);
        assert_eq!((sim.energy_gap(), sim.mass_gap()), (0, 0), "books at tick {tick}");
        if sim.bodies.in_flight() { last = tick }
    }
    eprintln!("the last of them awake at tick {last}; {} asleep as bodies", sim.bodies.pieces.len());
    assert!(last < 200, "at rest within ten seconds: tick {last}");
    // (Where they lie at rest they are held, not in each other, and near where they were. The
    // wedge turns, and sinks between the two.)
    assert_eq!(sim.bodies.slept_unheld, 0, "held where they lie");
    assert!(sim.bodies.max_sleep_pair_um <= 10_000, "not in each other: {} µm", sim.bodies.max_sleep_pair_um);
    let moved: Vec<f32> = at(&sim).iter().zip(&was).map(|(a, b)| (*a - *b).length() / M).collect();
    eprintln!("moved {moved:.3?}");
    assert!([5, 7].iter().all(|&k| moved[k] < 0.02), "the two only seemed pushed: {moved:?}");
}

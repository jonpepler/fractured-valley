//! A post burnt through at its foot: the post and its iron block break off,
//! lean, fall and come to rest, and every joule is accounted for on the way:
//! gravity's work becomes motion, then heat.

use fv_core::cell::{Cell, BOND_X, BOND_Y, BOND_Z, CHAR, VOLATILE};
use fv_core::rad::Sky;
use fv_core::scene::{bond_all, natural_bonds};
use fv_core::sim::Sim;
use fv_core::substance::*;
use fv_core::units::*;
use fv_core::world::{World, BRICK_CELLS};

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
        sim.step();
        assert_eq!(sim.energy_gap(), 0, "energy gap at tick {tick} ({} pieces in flight)", sim.bodies.pieces.len());
        if let Some((x, y, z)) = sim.world.first_impossible() { panic!("a store went negative at tick {tick} at ({x},{y},{z}): {:?}", sim.world.get(x, y, z)) }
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
    let iron_top = (0..24).rev().find(|&z| (0..40).any(|y| (0..40).any(|x| sim.world.get(x, y, z).substance == IRON))).expect("the block is still in the box");
    assert!(iron_top < iron_top_before, "the block ended lower (top at {iron_top})");
    let iron_cells = sim.world.cells.iter().filter(|c| c.substance == IRON).count();
    assert_eq!(iron_cells, 27, "all of the block is back in the world");
    eprintln!("post and block: pieces accepted as resting {}", sim.bodies.held);
}

/// The same fall on the sparse pool (two levels, only refined bricks and
/// their ring holding 10 cm cells), in a longer box whose far air is
/// coarse, with the window made to move while the pieces fall: the pieces
/// fall in the box's own coordinates, land in refined cells, and every
/// joule and milligram is accounted for.
#[test]
fn a_post_falls_on_the_sparse_pool_while_the_window_moves() {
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
                let solid = c.solid[0].0 + c.solid[1].0 + c.solid[2].0;
                let take = |e: i64| (e as i128 * (gone + char_gone) as i128 / solid.max(1) as i128) as i64;
                let heat = take(c.skin.0) + take(c.solid_energy.0);
                c.skin.0 -= take(c.skin.0);
                c.solid_energy.0 -= take(c.solid_energy.0);
                c.solid[VOLATILE].0 -= gone;
                c.solid[CHAR].0 -= char_gone;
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
            sim.step();
            if sim.levels.as_ref().unwrap().windows != before { moved += 1 }
        } else { sim.step() }
        assert_eq!(sim.energy_gap(), 0, "energy gap at tick {tick} ({} pieces in flight)", sim.bodies.pieces.len());
        assert_eq!(sim.mass_gap(), 0, "mass gap at tick {tick}");
        assert!(sim.world.first_impossible().is_none(), "a store went negative at tick {tick}");
        if sim.bodies.cells().any(|(_, _, c)| c.substance == IRON) { fell = true }
        if fell && !sim.bodies.in_flight() { settled = true; break }
    }
    assert!(fell && settled, "the post and block fell and came to rest");
    assert!(moved > 0, "the window moved while pieces fell");
    assert!(sim.books.gravity_work > 0);
    let iron_cells = sim.world.cells.iter().filter(|c| c.substance == IRON).count();
    assert_eq!(iron_cells, 27, "all of the block is back in the world, in 10 cm cells");
    assert!(!sim.world.kept.is_empty(), "the far air holds no 10 cm cells");
    eprintln!("sparse fall: window moved {moved} times while pieces fell; books exact; pieces accepted as resting {}", sim.bodies.held);
}

/// A stone block filling a brick, on a stone slab that rests on a wooden
/// frame, with the frame's feet burnt away, on two levels (dense, and the
/// sparse pool) against a whole box. Where the pieces land differs with
/// levels by design (they tumble through air carried at 40 cm). What must
/// hold on both levels paths:
/// - the first piece comes loose at the same tick as in the whole box;
/// - all 640 stone cells end back in the grid; books exact every tick;
/// - no cell is held by a coarse brick: the block's brick never goes
///   coarse, no coarse brick holds a bond (dense), every coarse brick of
///   bonded ground stands on ground to the floor and no loose piece ever
///   holds a coarse cell (sparse);
/// - once everything has settled, the final cells as a whole box pass the
///   ordinary structure check with nothing loose (nothing would fall had
///   the world been fine everywhere), and every stone cell with air
///   directly below it is bonded to its neighbours (held by bonds).
///
/// Measured (stone cells left above the frame's top, of 640; stone cells
/// with air directly below; not asserted): whole box 32 / 0, dense levels
/// 128 / 41, sparse pool 144 / 14, sparse pool with every brick stored
/// 64 / 0. The stone over air is pieces that settled bonded to stone
/// resting on posts that didn't burn through: the whole-box rule holds it.
#[test]
fn stone_on_a_burnt_frame_falls_the_same_on_the_sparse_pool() {
    const TOP: usize = 14; // the frame's top: the slab starts here
    fn scene() -> World {
        let mut w = World::new(40, 40, 32, 3, celsius(18));
        let subs = w.subs.clone();
        let stone = Cell::solid_of(STONE, 1000, 2, celsius(18), &subs);
        let wood = Cell::solid_of(WOOD, 1000, 120, celsius(18), &subs);
        for z in 0..4 { for y in 0..40 { for x in 0..40 { w.set(x, y, z, stone) } } }
        for z in 4..TOP { for y in [16, 17, 22, 23] { for x in [16, 17, 22, 23] { w.set(x, y, z, wood) } } }
        for z in TOP..24 { for y in 16..24 { for x in 16..24 { w.set(x, y, z, stone) } } }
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
        for tick in 0..1_500u64 {
            if tick < 300 {
                for z in 4..6 { for y in [16, 17, 22, 23] { for x in [16, 17, 22, 23] {
                    let c = sim.world.get_mut(x, y, z);
                    let (gone, char_gone) = (c.solid[VOLATILE].0 * 120 / 1000, c.solid[CHAR].0 * 60 / 1000);
                    let solid = c.solid[0].0 + c.solid[1].0 + c.solid[2].0;
                    let take = |e: i64| (e as i128 * (gone + char_gone) as i128 / solid.max(1) as i128) as i64;
                    let heat = take(c.skin.0) + take(c.solid_energy.0);
                    c.skin.0 -= take(c.skin.0);
                    c.solid_energy.0 -= take(c.solid_energy.0);
                    c.solid[VOLATILE].0 -= gone;
                    c.solid[CHAR].0 -= char_gone;
                    sim.books.commands -= heat as i128 + (gone * 15_600 + char_gone * 32_800) as i128;
                    sim.books.commands_mass -= (gone + char_gone) as i128;
                }}}
            }
            sim.step();
            assert_eq!((sim.energy_gap(), sim.mass_gap()), (0, 0), "books at tick {tick} (mode {mode})");
            if let Some(l) = sim.levels.as_ref() {
                assert!(!l.is_coarse[l.gidx([2, 2, 2])], "tick {tick}: the stone block's brick went coarse");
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
        let mut w = World::new(40, 40, 32, 3, celsius(18));
        for z in 0..32 { for y in 0..40 { for x in 0..40 { let c = *sim.world.get(x, y, z); w.set(x, y, z, c) } } }
        let stone = (0..32).flat_map(|z| (0..40).flat_map(move |y| (0..40).map(move |x| [x, y, z]))).filter(|p| p[2] >= 4 && w.get(p[0], p[1], p[2]).substance == STONE).count();
        assert_eq!(stone, 8 * 8 * 10, "all the stone is back in the grid (mode {mode})");
        let bonded = |w: &World, x: usize, y: usize, z: usize| w.get(x, y, z).bonds != 0
            || (x > 0 && w.get(x - 1, y, z).bonds & BOND_X != 0) || (y > 0 && w.get(x, y - 1, z).bonds & BOND_Y != 0) || (z > 0 && w.get(x, y, z - 1).bonds & BOND_Z != 0);
        let (mut over_air, mut high) = (0, 0);
        for z in 5..32 { for y in 0..40 { for x in 0..40 {
            if w.get(x, y, z).substance != STONE { continue }
            if z >= TOP { high += 1 }
            if w.get(x, y, z - 1).substance == NONE {
                over_air += 1;
                assert!(bonded(&w, x, y, z), "mode {mode}: stone at ({x}, {y}, {z}) rests on air with no bond");
            }
        }}}
        let report = fv_core::structure::settle(&mut w);
        assert!(report.loose.is_empty(), "mode {mode}: as a whole box, {} pieces would fall", report.loose.len());
        eprintln!("stone on a burnt frame, mode {mode}: first loose at tick {first}; stone above the frame's top {high}; stone over air {over_air}; nothing loose as a whole box; pieces accepted as resting {}", sim.bodies.held);
        first
    };
    let first_whole = run(0);
    assert!(first_whole > 0, "the stone came loose in the whole box");
    assert_eq!(run(1), first_whole, "dense levels: the first piece comes loose at the same tick");
    assert_eq!(run(2), first_whole, "sparse pool: the first piece comes loose at the same tick");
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
    for _ in 0..400 { sim.step(); if !sim.bodies.in_flight() { break } }
    assert!(!sim.bodies.in_flight(), "the stone came to rest");
    let at: Vec<[usize; 3]> = (2..10).flat_map(|z| (0..12).flat_map(move |y| (0..12).map(move |x| [x, y, z]))).chain([[5, 5, 1]]).filter(|p| sim.world.get(p[0], p[1], p[2]).substance == STONE).collect();
    assert_eq!(at.len(), 1, "one stone cell above the floor (or in the hole): {at:?}");
    let p = at[0];
    let below = sim.world.get(p[0], p[1], p[2] - 1);
    assert!(below.substance != NONE && below.solid_mass().0 > 0, "the stone at {p:?} rests on air");
    assert_eq!((sim.energy_gap(), sim.mass_gap()), (0, 0));
    eprintln!("a lone cell over a hole: pieces accepted as resting {}", sim.bodies.held);
}

/// An L of three stone cells on a post between two walls, its centre of mass
/// past the post (the frame test's last piece on the radiation tree): the
/// structure check's balance rule lets it go, but as a rigid body,
/// held by the walls on each side, it stays where it is. Settled back into exactly the
/// cells it came loose from, it is accepted as resting: it isn't let go
/// again, tick after tick, until something round it changes.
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
        sim.step();
        assert_eq!((sim.energy_gap(), sim.mass_gap()), (0, 0), "books at tick {tick}");
        let now = sim.bodies.in_flight();
        if now && !was { falls += 1 }
        was = now;
    }
    let stone_at = |p: [usize; 3]| sim.world.get(p[0], p[1], p[2]).substance == STONE;
    eprintln!("an L beside a wall: let go {falls} times; in flight at the end {}; L where it was {}; pieces accepted as resting {}", sim.bodies.in_flight(), l.iter().all(|p| stone_at(*p)), sim.bodies.held);
    assert!(falls >= 1, "the balance rule lets the L go");
    assert!(falls <= 2 && !sim.bodies.in_flight(), "the L comes to rest: let go {falls} times");
    // Something within reach of it changes (the wall beside it gives way
    // there): it is let go again.
    if l.iter().all(|p| stone_at(*p)) {
        sim.world.set(18, 23, 13, sim.world.outside_air);
        sim.books = fv_core::ledger::Books::open(&sim.world);
        let before = falls;
        for _ in 0..200 {
            sim.step();
            let now = sim.bodies.in_flight();
            if now && !was { falls += 1 }
            was = now;
        }
        assert!(falls > before, "a change beside the resting L lets it go again");
    }
}

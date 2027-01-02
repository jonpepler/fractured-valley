//! Ice (`Cell::ice`) goes wherever a cell's state goes: a checkpoint (and a
//! save from before cells held ice still loads, with none), a generated
//! world's edit log and save, the coarse level's kept solids, and the
//! books. (At −5 °C water freezes and ice sublimates as it would: the
//! ice only has to survive, so totals aren't compared, cells are.)

use fv_core::cell::Cell;
use fv_core::checkpoint;
use fv_core::gen::{Edits, Generator, Params as GenParams};
use fv_core::levels::Params;
use fv_core::rad::Sky;
use fv_core::sim::Sim;
use fv_core::substance::*;
use fv_core::units::*;
use fv_core::world::World;

/// Freezes `permille` of a cell's liquid water where it is, all at `t`
/// (the stores set again for ice's own heat capacity).
fn freeze(c: &mut Cell, permille: i64, t: Temperature, subs: &[Substance]) {
    let m = c.water.0 * permille / 1000;
    c.water.0 -= m;
    c.ice.0 += m;
    c.set_temperature(t, subs);
}

/// Its chemical energy, cell by cell (`ice_chemical` rounds down in each).
fn ice_chem(w: &World) -> i128 { w.cells.iter().map(|c| ice_chemical(c.ice).0 as i128).sum() }

/// Freezes on what is still liquid until the cell is at rest, as the
/// reaction would in a few ticks (a coarse brick has none).
fn settle(c: &mut Cell, subs: &[Substance]) { for _ in 0..40 { fv_core::chem::freeze_and_melt(c, subs) } }

fn ice_of(w: &World) -> i64 { w.cells.iter().map(|c| c.ice.0).sum() }

/// A 6.4 × 1.6 × 1.6 m box at −5 °C at night: two layers of moist soil,
/// half its water frozen (more toward +x), and on it a row of puddles,
/// some frozen through, some half; `ice` false leaves it all liquid.
fn icy_box(ice: bool) -> World {
    let t = celsius(-5);
    let mut w = World::new(64, 16, 16, 5, t);
    let subs = w.subs.clone();
    for y in 0..16 { for x in 0..64 {
        for z in 0..2 {
            let mut c = Cell::solid_of(SOIL, 1000, 250, t, &subs);
            if ice { freeze(&mut c, 200 + 10 * x as i64, t, &subs); settle(&mut c, &subs) }
            w.set(x, y, z, c);
        }
        if y % 3 == 0 {
            let mut c = Cell::puddle_um(5_000, t, &subs);
            if ice { freeze(&mut c, if x % 2 == 0 { 1000 } else { 500 }, t, &subs); settle(&mut c, &subs) }
            w.set(x, y, 2, c);
        }
    }}
    w
}

fn check(sim: &Sim, t: u64, ice: i64) {
    assert_eq!(sim.energy_gap(), 0, "tick {t}: energy gap");
    assert_eq!(sim.mass_gap(), 0, "tick {t}: mass gap");
    assert_eq!(sim.first_impossible(), None, "tick {t}: an impossible cell");
    assert!(ice_of(&sim.world) * 2 >= ice, "tick {t}: most of the ice is still there: {} µg against {ice}", ice_of(&sim.world));
}

#[test]
fn the_books_stay_exact_with_ice_about() {
    let mut sim = Sim::new(icy_box(true), Sky::NIGHT);
    let ice = ice_of(&sim.world);
    assert!(ice > 0);
    // Water's mass counts its ice; the chemical energy, ice's offset.
    let none = Sim::new(icy_box(false), Sky::NIGHT);
    assert_eq!(sim.totals().water_mass, none.totals().water_mass, "the same water, part of it frozen");
    assert_eq!(sim.totals().chemical - none.totals().chemical, ice_chem(&sim.world), "ice's offset in the chemical energy");
    for t in 1..=40 {
        sim.step();
        check(&sim, t, ice);
    }
}

#[test]
fn a_checkpoint_keeps_ice_exactly() {
    let mut a = Sim::new(icy_box(true), Sky::NIGHT);
    for _ in 0..5 { a.step() }
    let bytes = checkpoint::export(&a);
    assert_eq!(&bytes[..4], b"FVRI");
    let mut b = checkpoint::import(&bytes);
    assert!(a.world.cells == b.world.cells, "the same cells, ice and all");
    assert_eq!(a.hash(), b.hash(), "imported");
    assert_eq!(checkpoint::export(&b), bytes, "the same bytes again");
    let ice = ice_of(&a.world);
    for u in 1..=10 {
        a.step();
        b.step();
        assert_eq!(a.hash(), b.hash(), "tick {u} after the checkpoint");
        check(&b, u, ice);
    }
}

/// Ice is in the hash: a world that differs only in where its water froze
/// hashes differently, and one without ice as before (so pinned hashes of
/// worlds without ice hold).
#[test]
fn ice_is_in_the_hash() {
    let (a, b) = (Sim::new(icy_box(true), Sky::NIGHT), Sim::new(icy_box(false), Sky::NIGHT));
    assert_ne!(a.world.hash(), b.world.hash());
    let mut c = icy_box(false);
    let mut d = c.clone();
    let i = d.idx(3, 3, 0);
    d.cells[i].ice.0 += 1;
    assert_ne!(c.hash(), d.hash(), "a µg of ice");
    c.cells[i].ice.0 += 1;
    assert_eq!(c.hash(), d.hash());
}

/// A world with no ice is saved as it was before cells held any (FVRD), byte
/// for byte: an older build reads it, and `ext.rs`'s pin of those bytes
/// holds. One µg of ice, and it is an FVRI, eight bytes longer for each
/// cell with ice and otherwise the same.
#[test]
fn a_world_without_ice_is_saved_as_before() {
    let dry = Sim::new(icy_box(false), Sky::NIGHT);
    let mut one = Sim::new(icy_box(false), Sky::NIGHT);
    let i = one.world.idx(3, 3, 0);
    one.world.cells[i].ice.0 = 1;
    let (a, b) = (checkpoint::export(&dry), checkpoint::export(&one));
    assert_eq!((&a[..4], &b[..4]), (&b"FVRD"[..], &b"FVRI"[..]));
    assert_eq!(b.len(), a.len() + 8, "one i64 for the one cell with ice");
    // (A cell marked as holding ice is only one in an FVRI.)
    let mut old = b.clone();
    old[..4].copy_from_slice(b"FVRD");
    assert!(checkpoint::try_import(&old).is_err(), "misread, not read");
    assert_eq!(checkpoint::import(&b).world.cells[i].ice, Mass(1));
    assert!(checkpoint::import(&a).world.cells.iter().all(|c| c.ice.0 == 0));
}

/// Bricks with ice go coarse and come back: their kept solids hold the ice
/// untouched, every regrid is exact, and ticks with coarse bricks keep the
/// books exact.
#[test]
fn coarsening_and_refining_keep_ice_and_energy_exact() {
    let mut sim = Sim::new(icy_box(true), Sky::NIGHT);
    let ice = ice_of(&sim.world);
    sim.enable_levels(Params { regrid_every: 0, ..Params::default() }, &vec![false; 32]);
    let from_x = |sim: &Sim, bx0: i32| -> Vec<bool> { sim.world.index.keys.iter().map(|k| k[0] >= bx0).collect() };
    let (half, shifted, none) = (from_x(&sim, 4), from_x(&sim, 3), vec![false; 32]);
    let before: Vec<i64> = sim.world.cells.iter().map(|c| c.ice.0).collect();
    for cycle in 1..=20 {
        for want in [&half, &none, &shifted, &none] {
            let w = &mut sim.world;
            sim.levels.as_mut().unwrap().set_coarse(w, want);
            check(&sim, cycle, ice);
        }
        let now: Vec<i64> = sim.world.cells.iter().map(|c| c.ice.0).collect();
        assert!(now == before, "cycle {cycle}: a cell's ice changed");
    }
    let w = &mut sim.world;
    sim.levels.as_mut().unwrap().set_coarse(w, &half);
    for t in 1..=24 {
        sim.step();
        check(&sim, t, ice);
    }
}

/// The sparse pool: bricks with ice held only as kept solids (not
/// resident) and back, and its checkpoint (FVSI) carries on identically.
#[test]
fn the_sparse_pool_keeps_ice_in_kept_bricks_and_its_checkpoint() {
    let mut a = Sim::new(icy_box(true), Sky::NIGHT);
    let n = a.world.index.keys.len();
    let start: Vec<bool> = a.world.index.keys.iter().map(|k| k[0] >= 3).collect();
    assert_eq!(start.len(), n);
    a.enable_levels(Params { sparse: true, ..Params::default() }, &start);
    for t in 1..=20 {
        a.step();
        assert_eq!((a.energy_gap(), a.mass_gap(), a.first_impossible()), (0, 0, None), "tick {t}");
    }
    assert!(!a.world.kept.is_empty(), "some bricks hold only kept solids");
    let bytes = checkpoint::export(&a);
    assert_eq!(&bytes[..4], b"FVSI");
    let mut b = checkpoint::import(&bytes);
    assert_eq!(a.hash(), b.hash(), "imported");
    assert_eq!(checkpoint::export(&b), bytes, "the same bytes again");
    for u in 1..=12 {
        a.step();
        b.step();
        assert_eq!(a.hash(), b.hash(), "tick {u} after the checkpoint");
        assert_eq!((b.energy_gap(), b.mass_gap(), b.first_impossible()), (0, 0, None), "tick {u} after the checkpoint");
    }
    // Back to all 10 cm: all the ice held, resident or kept, resident again.
    let kept: i64 = a.world.kept.values().map(|k| (0..fv_core::world::BRICK_CELLS).map(|i| k.cell(i).ice.0).sum::<i64>()).sum();
    let held = ice_of(&a.world) + kept;
    assert!(kept > 0, "some ice was in kept bricks");
    let all = vec![false; a.levels.as_ref().unwrap().box_bricks()];
    let w = &mut a.world;
    a.levels.as_mut().unwrap().set_coarse(w, &all);
    assert_eq!(ice_of(&a.world), held, "all the ice resident again");
}

/// A generated world's edit log and save carry ice: cells with ice (some
/// quiet, repeated in a brick, as a palette would take them) round-trip,
/// and apply gives them back.
#[test]
fn a_generated_world_s_edits_carry_ice() {
    let g = Generator::new(7, GenParams::default());
    let subs = table();
    let mut e = Edits::new();
    let mut want = Vec::new();
    let (x0, y0) = (g.params().valley_x + 40, 160);
    for dy in 0..8 { for dx in 0..8 {
        let (x, y) = (x0 + dx, y0 + dy);
        let z = g.height(x, y);
        let key = [x.div_euclid(8) as i32, y.div_euclid(8) as i32, z.div_euclid(8) as i32];
        let l = ((z.rem_euclid(8) * 8 + y.rem_euclid(8)) * 8 + x.rem_euclid(8)) as usize;
        let mut c = *g.brick(key).cell(l);
        if c.water.0 == 0 { continue }
        let t = c.solid_temperature(&subs);
        freeze(&mut c, if dx % 2 == 0 { 500 } else { 1000 }, t, &subs);
        e.set(&g, x, y, z, c);
        want.push((key, l, c));
    }}
    assert!(want.len() > 8, "ground with water to freeze");
    let bytes = e.export(&g);
    let back = Edits::import(&g, &bytes);
    assert_eq!(back, e);
    assert_eq!(back.export(&g), bytes);
    for (key, l, c) in &want { assert_eq!(back.apply(&g, *key).cell(*l), c, "brick {key:?} cell {l}") }
    let save = fv_core::gen::Save { gen: g.clone(), edits: e, coarse: fv_core::gen::Coarse::new(16) };
    let bytes = save.export();
    assert_eq!(fv_core::gen::Save::import(&bytes).hash(), save.hash());
}

/// A stone falls onto a puddle in frost: liquid, frozen, or part of each. It
/// lies on what ice its pores haven't room for (or takes the place of the
/// water), and nothing is lost: not the ice, not its heat.
#[test]
fn a_stone_that_lands_on_ice_loses_none_of_it() {
    use fv_core::scene::{bond_all, natural_bonds};
    for (ice_mm, water_mm) in [(0, 5), (5, 0), (3, 2)] {
        let air = celsius(-5);
        let mut w = World::new(16, 16, 16, 3, air);
        let subs = w.subs.clone();
        let stone = Cell::solid_of(STONE, 1000, 0, air, &subs);
        for z in 0..4 { for y in 0..16 { for x in 0..16 { w.set(x, y, z, stone) } } }
        let mut p = Cell::puddle(ice_mm + water_mm, celsius(0), &subs);
        p.ice = Cell::puddle(ice_mm, air, &subs).water;
        p.water -= p.ice;
        p.set_temperature(if water_mm > 0 { celsius(0) } else { air }, &subs);
        w.set(8, 8, 4, p);
        bond_all(&mut w, natural_bonds);
        w.set(8, 8, 9, stone);
        let mut sim = Sim::new(w, Sky::NIGHT);
        let mut tally = Default::default();
        sim.bodies.detach(&mut sim.world, &[[8, 8, 9]], &mut tally);
        sim.books.record(&tally);
        for t in 0..160 {
            sim.step();
            assert_eq!((sim.energy_gap(), sim.mass_gap(), sim.first_impossible()), (0, 0, None), "{ice_mm} mm of ice, {water_mm} of water, tick {t}");
        }
        assert!(!sim.bodies.in_flight(), "it came to rest");
        assert!(ice_of(&sim.world) > 0, "there is ice still");
    }
}

/// A stone or brick at 900 °C falls onto ice, or ice and water: the books stay exact, no ice is
/// lost, and nothing is left liquid past water's critical point. (Labelled gap: ice its pores
/// have no room for hardly melts under it, as a piece asleep trades next to no heat with what it
/// lies on: bug 109.)
#[test]
fn a_red_hot_stone_on_ice_keeps_the_books_exact() {
    use fv_core::scene::{bond_all, natural_bonds};
    for (sub, ice_mm, water_mm) in [(STONE, 5, 0), (BRICK, 5, 0), (BRICK, 60, 0), (BRICK, 3, 2)] {
        let air = celsius(-5);
        let mut w = World::new(16, 16, 16, 3, air);
        let subs = w.subs.clone();
        let stone = Cell::solid_of(STONE, 1000, 0, air, &subs);
        for z in 0..4 { for y in 0..16 { for x in 0..16 { w.set(x, y, z, stone) } } }
        let mut p = Cell::puddle(ice_mm + water_mm, celsius(0), &subs);
        p.ice = Cell::puddle(ice_mm, air, &subs).water;
        p.water -= p.ice;
        p.set_temperature(if water_mm > 0 { celsius(0) } else { air }, &subs);
        for y in 7..10 { for x in 7..10 { w.set(x, y, 4, p) } }
        bond_all(&mut w, natural_bonds);
        w.set(8, 8, 9, Cell::solid_of(sub, 1000, 0, celsius(900), &subs));
        let mut sim = Sim::new(w, Sky::NIGHT);
        let mut tally = Default::default();
        sim.bodies.detach(&mut sim.world, &[[8, 8, 9]], &mut tally);
        sim.books.record(&tally);
        let before = ice_of(&sim.world);
        for t in 0..400 {
            sim.step();
            let at = format!("substance {sub}, {ice_mm} mm of ice, {water_mm} of water, tick {t}");
            assert_eq!((sim.energy_gap(), sim.mass_gap(), sim.first_impossible()), (0, 0, None), "{at}");
            let hot = sim.world.cells.iter().find(|c| c.water.0 > 0 && c.solid_temperature(&subs) > fv_core::tables::CRITICAL);
            assert!(hot.is_none(), "{at}: liquid past the critical point: {hot:?}");
        }
        assert!(!sim.bodies.in_flight(), "it came to rest");
        let waters: i64 = sim.world.cells.iter().map(|c| c.ice.0 + c.water.0 + c.gas[Gas::Vapour as usize].0).sum();
        assert!(waters > before / 2, "{before} µg of ice, and {waters} of ice, water and vapour after");
    }
}

/// A log frozen through falls into a puddle: its pores take in only what the
/// ice in them leaves room for.
#[test]
fn a_frozen_log_in_a_puddle_isnt_overfull() {
    use fv_core::scene::{bond_all, natural_bonds};
    let air = celsius(3);
    let mut w = World::new(16, 16, 16, 3, air);
    let subs = w.subs.clone();
    let stone = Cell::solid_of(STONE, 1000, 0, air, &subs);
    for z in 0..4 { for y in 0..16 { for x in 0..16 { w.set(x, y, z, stone) } } }
    w.set(8, 8, 4, Cell::puddle(30, air, &subs));
    bond_all(&mut w, natural_bonds);
    let mut log = Cell::solid_of(WOOD, 1000, 0, celsius(-5), &subs);
    log.ice = Mass(log.water_capacity(&subs).0 * 9 / 10);
    log.set_temperature(celsius(-5), &subs);
    w.set(8, 8, 9, log);
    let mut sim = Sim::new(w, Sky::NIGHT);
    let mut tally = Default::default();
    sim.bodies.detach(&mut sim.world, &[[8, 8, 9]], &mut tally);
    sim.books.record(&tally);
    for t in 0..200 {
        sim.step();
        assert_eq!((sim.energy_gap(), sim.mass_gap(), sim.first_impossible()), (0, 0, None), "tick {t}");
    }
}

/// A wet plank lying asleep against a post freezes with the frosty air it
/// lies in, and thaws with a mild one.
#[test]
fn a_sleeping_plank_freezes_and_thaws() {
    use fv_core::scene::{bond_all, natural_bonds};
    let mut w = World::new(16, 16, 16, 3, celsius(2));
    let subs = w.subs.clone();
    let stone = Cell::solid_of(STONE, 1000, 0, celsius(2), &subs);
    for z in 0..4 { for y in 0..16 { for x in 0..16 { w.set(x, y, z, stone) } } }
    for z in 4..14 { w.set(12, 8, z, stone) }
    let wood = Cell::solid_of(WOOD, 1000, 300, celsius(2), &subs);
    let plank: Vec<[usize; 3]> = (4..10).map(|z| [8usize, 8, z]).collect();
    for q in &plank { w.set(q[0], q[1], q[2], wood) }
    bond_all(&mut w, natural_bonds);
    w.get_mut(8, 8, 3).bonds &= !fv_core::cell::BOND_Z;
    let mut sim = Sim::new(w, Sky::NIGHT);
    let mut tally = Default::default();
    sim.bodies.detach(&mut sim.world, &plank, &mut tally);
    sim.books.record(&tally);
    let h = sim.bodies.pieces[0].handle;
    let b = &mut sim.bodies.physics.bodies[h];
    let t = b.translation();
    b.set_position(fv_core::bodies::Pose::from_parts(t, fv_core::bodies::Rotation::from_axis_angle(fv_core::bodies::Vector::Y, 30f32.to_radians())), true);
    let mut t = 0;
    while !(sim.bodies.pieces.iter().any(|p| p.asleep.is_some()) && !sim.bodies.in_flight()) { sim.step(); t += 1; assert!(t < 1_500, "it lies down") }
    let ice = |sim: &Sim| sim.bodies.pieces.iter().flat_map(|p| &p.cells).map(|(_, c)| c.ice.0).sum::<i64>();
    for (day, frozen) in [(-10, true), (8, false)] {
        assert!(sim.relax_to_weather(celsius(day), 2_000, 86_400_000));
        let before = ice(&sim);
        for k in 0..9_000 {
            sim.step();
            if k % 100 == 0 { assert_eq!((sim.energy_gap(), sim.mass_gap(), sim.first_impossible()), (0, 0, None), "{day} °C, tick {k}") }
        }
        assert!(if frozen { ice(&sim) > before } else { ice(&sim) < before }, "{day} °C: {before} µg of ice, then {}", ice(&sim));
    }
}

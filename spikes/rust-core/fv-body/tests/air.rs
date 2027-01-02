//! A living body takes up air (`air`): what it pushes out goes to the open
//! space beside it with its heat, and comes back when it leaves, exactly.

mod common;
use common::DM;
use fv_body::body::*;
use fv_body::units::*;
use fv_body::wild::Posture;
use fv_body::*;
use fv_core::cell::Cell;
use fv_core::rad::Sky;
use fv_core::scene::{bond_all, natural_bonds};
use fv_core::sim::Sim;
use fv_core::substance::*;
use fv_core::units::{celsius, joules};
use fv_core::world::World;

const FRESH: i64 = { let (mut s, mut k) = (0, 0); while k < GASES { s += FRESH_AIR[k].0; k += 1 } s };

/// No bodies yet, those to come pushing the air aside.
fn bodies_in_the_air() -> Bodies { Bodies { airs: true, ..Default::default() } }

/// A stone floor a decimetre thick and air over it.
fn open(nx: usize, ny: usize, nz: usize) -> Sim {
    let mut w = common::world(nx, ny, nz, 1, celsius(15));
    let stone = Cell::solid_of(STONE, 1000, 2, celsius(15), &w.subs.clone());
    for y in 0..ny { for x in 0..nx { common::set(&mut w, x, y, 0, stone) } }
    Sim::new(w, Sky::NIGHT)
}

/// A closed room in stone: `n` × `n` × `h` decimetres inside, its low corner at (8, 8, 4).
fn closed(n: usize, h: usize) -> Sim {
    let mut w = common::world(24, 24, 32, 1, celsius(15));
    let subs = w.subs.clone();
    let stone = Cell::solid_of(STONE, 1000, 2, celsius(15), &subs);
    for z in 0..32 { for y in 0..24 { for x in 0..24 { if !((8..8 + n).contains(&x) && (8..8 + n).contains(&y) && (4..4 + h).contains(&z)) { common::set(&mut w, x, y, z, stone) } } } }
    // (Or its ceiling comes down.)
    bond_all(&mut w, natural_bonds);
    Sim::new(w, Sky::NIGHT)
}

/// The air in all open cells: every gas, and its energy.
fn air(sim: &Sim) -> ([i128; GASES], i128) {
    let mut g = [0; GASES];
    let mut e = 0;
    for c in &sim.world.cells { for k in 0..GASES { g[k] += c.gas[k].0 as i128 } e += c.energy.0 as i128 }
    (g, e)
}

fn filled(sim: &mut Sim) -> Vec<([usize; 3], u8)> { sim.world.filled() }

/// Every filled cell, looked for one by one.
fn looked_for(sim: &Sim) -> usize { sim.world.cells.iter().filter(|c| c.filled > 0).count() }

/// Its gas over what as much fresh air as it has room for weighs, ppm.
fn dense(sim: &Sim, c: &Cell) -> i64 { (c.gas_mass().0 as i128 * CELL_VOLUME_ML as i128 * 1_000_000 / (FRESH as i128 * c.gas_volume_ml(&sim.world.subs).max(1) as i128)) as i64 }

fn check(sim: &Sim, bodies: &Bodies, what: &str) {
    assert_eq!((sim.energy_gap(), sim.mass_gap()), (0, 0), "{what}: the world's books");
    assert_eq!(sim.first_impossible(), None, "{what}");
    for b in &bodies.list { assert_eq!((b.gap(), b.first_impossible()), ((0, 0), None), "{what}: body {}'s books", b.id) }
}

/// The bodies alone, for a tick in which nobody breathes or sheds heat.
/// (Each has its own tick of the second for that: the last one is the twentieth body's.)
fn bodies_only(sim: &mut Sim, bodies: &mut Bodies) { sim.world.tick = fv_body::HEAT_EVERY - 1; bodies.step(sim); }

#[test]
fn the_air_goes_to_the_cells_beside_with_its_heat() {
    let mut sim = open(12, 12, 24);
    let was = sim.world.cells.clone();
    let had = air(&sim);
    let mut bodies = bodies_in_the_air();
    let id = bodies.place(common::cells(6), common::cells(6), common::cells(1), Build::MAN, &sim.world);
    bodies_only(&mut sim, &mut bodies);
    let now = filled(&mut sim);
    let c = bodies.get_mut(id).unwrap().feet_cell();
    assert_eq!(now.len() as i64, Build::MAN.rows(), "its column");
    assert!(now.iter().enumerate().all(|(k, (at, _))| at.map(|v| v as i64) == [c[0], c[1], c[2] + k as i64]), "{now:?}");
    let ml: i64 = now.iter().map(|(at, _)| CELL_VOLUME_ML - sim.world.get(at[0], at[1], at[2]).gas_volume_ml(&sim.world.subs)).sum();
    eprintln!("a man of 65 kg takes up {:.1} L", ml as f64 / 1000.0);
    #[cfg(not(feature = "cell-5cm"))]
    assert!((14_000..17_000).contains(&ml), "{ml}");
    // Not a µg nor a µJ is lost.
    assert_eq!(air(&sim), had);
    assert_eq!((sim.energy_gap(), sim.mass_gap()), (0, 0));
    // It is in the cells that touch the body's, and nowhere else.
    let (mut more, mut less) = (0, 0);
    for i in 0..was.len() {
        let d = sim.world.cells[i].gas_mass().0 - was[i].gas_mass().0;
        if d < 0 { less -= d; assert!(sim.world.cells[i].filled > 0) }
        if d > 0 {
            more += d;
            let (o, l) = (sim.world.brick_origin(i / 512), World::local_xyz(i % 512));
            let at = [(o.0 + l.0) as i64, (o.1 + l.1) as i64, (o.2 + l.2) as i64];
            assert!(now.iter().any(|(q, _)| (0..3).map(|k| (q[k] as i64 - at[k]).abs()).sum::<i64>() == 1), "air at {at:?}");
        }
        assert!((sim.world.cells[i].gas_temperature().0 - was[i].gas_temperature().0).abs() <= 1, "at the warmth it had");
    }
    assert_eq!(more, less);
    assert!(less > ml * FRESH / CELL_VOLUME_ML * 7 / 10, "{less} µg pushed out");
    // What is left has the density of the air beside.
    let of = |at: [i64; 3]| dense(&sim, sim.world.get(at[0] as usize, at[1] as usize, at[2] as usize));
    assert!((of(c) - of([c[0] + 1, c[1], c[2]])).abs() < 1_000, "{} beside {}", of(c), of([c[0] + 1, c[1], c[2]]));
}

#[test]
fn a_closed_rooms_air_is_denser_while_somebody_is_in_it() {
    let mut sim = closed(4, 20);
    let was = sim.world.cells.clone();
    let had = air(&sim);
    let room: i64 = 4 * 4 * 20 * 1_000;
    let mut bodies = bodies_in_the_air();
    bodies.place(common::cells(9), common::cells(9), common::cells(4), Build::MAN, &sim.world);
    bodies_only(&mut sim, &mut bodies);
    assert_eq!(air(&sim), had);
    let taken: i64 = filled(&mut sim).iter().map(|(at, _)| CELL_VOLUME_ML - sim.world.get(at[0], at[1], at[2]).gas_volume_ml(&sim.world.subs)).sum();
    for _ in 0..40 { bodies.write_loads(&mut sim.world); sim.step(); bodies.step(&mut sim); check(&sim, &bodies, "in the room") }
    let inside = |sim: &Sim| -> (i64, i64) {
        let (mut m, mut v) = (0, 0);
        for z in common::cells(4)..common::cells(24) { for y in common::cells(8)..common::cells(12) { for x in common::cells(8)..common::cells(12) {
            let c = sim.world.get(x as usize, y as usize, z as usize);
            (m, v) = (m + c.gas_mass().0, v + c.gas_volume_ml(&sim.world.subs));
        } } }
        (m, v)
    };
    let (m, v) = inside(&sim);
    assert_eq!(v, room - taken);
    let over = (m as i128 * CELL_VOLUME_ML as i128 * 1_000_000 / (FRESH as i128 * v as i128)) as i64 - 1_000_000;
    let want = taken * 1_000_000 / (room - taken);
    eprintln!("{:.1} L in {} L: {:.2} % denser after 2 s (sealed for good: {:.2} %)", taken as f64 / 1e3, room / 1000, over as f64 / 1e4, want as f64 / 1e4);
    assert!(over > want * 95 / 100 && over < want * 101 / 100, "{over} of {want} ppm");

    // In and out again with nothing else going on: as it was.
    let mut sim = closed(4, 20);
    let mut bodies = bodies_in_the_air();
    bodies.place(common::cells(9), common::cells(9), common::cells(4), Build::MAN, &sim.world);
    bodies_only(&mut sim, &mut bodies);
    bodies.list.clear();
    bodies_only(&mut sim, &mut bodies);
    assert_eq!((filled(&mut sim).len(), looked_for(&sim)), (0, 0));
    assert_eq!(air(&sim), had, "to the µg and the µJ");
    let worst = was.iter().zip(&sim.world.cells).map(|(a, b)| (a.gas_mass().0 - b.gas_mass().0).abs()).max().unwrap();
    eprintln!("no cell is off by more than {worst} µg of {FRESH}");
    assert!(worst <= 50, "{worst}");
}

/// The furthest any open cell but those of the body's own is off fresh air, ppm (thinner, denser).
fn off(sim: &Sim) -> [i64; 2] {
    let mut o = [0, 0];
    for c in sim.world.cells.iter().filter(|c| c.substance == NONE && c.filled == 0) { let d = dense(sim, c) - 1_000_000; o = [o[0].min(d), o[1].max(d)] }
    o
}

#[test]
fn a_walker_leaves_no_trail_of_thin_or_thick_air() {
    // (Under 1 %; a draught by itself, with nobody there, is 0.3 % either way. Of 5 cm cells more are crossed in a tick: under 3 %.)
    let most = if common::S == 1 { 10_000 } else { 30_000 };
    for speed in [1_400, 5_000] {
        let mut sim = open(48, 16, 24);
        let mut bodies = bodies_in_the_air();
        let id = bodies.place(common::cells(4), common::cells(8), common::cells(1), Build::MAN, &sim.world);
        // (Till the air it stood into has settled.)
        for _ in 0..40 { sim.step(); bodies.step(&mut sim); }
        let still = off(&sim);
        bodies.act(id, Act::WalkTo { goal: [43 * DM, 8 * DM + DM / 2], speed: mm_s(speed) }, &mut sim);
        let mut worst = [0, 0];
        let mut n = 0;
        loop {
            bodies.write_loads(&mut sim.world);
            sim.step();
            let o = bodies.step(&mut sim);
            check(&sim, &bodies, "walking");
            assert_eq!(filled(&mut sim).len(), looked_for(&sim));
            assert!((17..=18).contains(&(looked_for(&sim) / common::S / common::S / common::S)) || common::S > 1, "{}", looked_for(&sim));
            let o2 = off(&sim);
            worst = [worst[0].min(o2[0]), worst[1].max(o2[1])];
            n += 1;
            assert!(n < 1_000);
            if o.iter().any(|x| x.1 == Outcome::Arrived) { break }
        }
        eprintln!("{speed} mm/s, {n} ticks: air off by {worst:?} ppm (standing {still:?})");
        assert!(-worst[0] < most && worst[1] < most, "{worst:?} ppm");
        for _ in 0..40 { sim.step(); bodies.step(&mut sim); }
        let after = off(&sim);
        eprintln!("  2 s after: {after:?}");
        assert!(-after[0] < most && after[1] < most, "{after:?}");
    }
}

#[test]
fn a_world_without_bodies_is_as_it_was() {
    let (mut a, mut b) = (open(16, 16, 16), open(16, 16, 16));
    let mut none = bodies_in_the_air();
    for sim in [&mut a, &mut b] {
        for t in 0..10 { sim.schedule(fv_core::sim::Scheduled { tick: t, peer: 0, seq: 0, command: fv_core::sim::Command::Heat { x: 6, y: 6, z: 3, energy: joules(200) } }) }
    }
    for t in 0..60 { a.step(); b.step(); none.step(&mut b); assert_eq!(a.hash(), b.hash(), "tick {t}") }
    assert!(b.world.none_filled());
}

#[test]
fn a_save_in_mid_stride_goes_on_the_same() {
    let mut sim = open(32, 16, 24);
    let mut bodies = bodies_in_the_air();
    let id = bodies.place(common::cells(4), common::cells(8), common::cells(1), Build::WOMAN, &sim.world);
    let deer = bodies.place(common::cells(16), common::cells(4), common::cells(1), Build::DEER, &sim.world);
    bodies.act(id, Act::WalkTo { goal: [28 * DM, 8 * DM], speed: mm_s(1_400) }, &mut sim);
    bodies.act(deer, Act::WalkTo { goal: [6 * DM, 12 * DM], speed: mm_s(3_000) }, &mut sim);
    let mut loaded: Vec<(u64, Sim, Bodies)> = Vec::new();
    for t in 0..90u64 {
        bodies.write_loads(&mut sim.world);
        sim.step();
        bodies.step(&mut sim);
        for (at, s, l) in &mut loaded {
            l.write_loads(&mut s.world);
            s.step();
            l.step(s);
            assert_eq!((s.hash(), l.digest()), (sim.hash(), bodies.digest()), "saved at {at}, now {t}");
        }
        if t % 16 != 7 { continue }
        assert!(looked_for(&sim) > 0);
        save::put(&mut sim, &bodies);
        let bytes = fv_core::checkpoint::export(&sim);
        sim.ext.clear();
        let mut back = fv_core::checkpoint::try_import(&bytes).expect("it opens");
        let theirs = save::take(&mut back).expect("read").expect("bodies");
        assert_eq!(back.hash(), sim.hash());
        assert_eq!(filled(&mut back), filled(&mut sim));
        loaded.push((t, back, theirs));
        // The same save without its bodies: nobody is there, so nothing is filled.
        let mut empty = fv_core::checkpoint::try_import(&bytes).expect("it opens");
        let had = air(&empty);
        bodies_in_the_air().step(&mut empty);
        assert_eq!((looked_for(&empty), air(&empty)), (0, had));
    }
    assert_eq!(loaded.len(), 6);
}

#[test]
fn the_dead_and_the_gone_leave_no_ghost() {
    let mut w = common::world(24, 24, 24, 1, celsius(15));
    fv_rot::subs::add_local(&mut w.subs);
    let stone = Cell::solid_of(STONE, 1000, 2, celsius(15), &w.subs.clone());
    for y in 0..24 { for x in 0..24 { common::set(&mut w, x, y, 0, stone) } }
    let mut sim = Sim::new(w, Sky::NIGHT);
    let mut bodies = bodies_in_the_air();
    let ids: Vec<u64> = [(6, 6, Build::MAN), (12, 12, Build::DEER), (18, 6, Build::GREAT_TIT)].map(|(x, y, b)| bodies.place(common::cells(x), common::cells(y), common::cells(1), b, &sim.world)).to_vec();
    let run = |sim: &mut Sim, bodies: &mut Bodies, n: usize, what: &str| for _ in 0..n {
        bodies.write_loads(&mut sim.world);
        sim.step();
        bodies.step(sim);
        check(sim, bodies, what);
        assert_eq!(filled(sim).len(), looked_for(sim), "{what}");
    };
    run(&mut sim, &mut bodies, 10, "alive");
    let n = looked_for(&sim);
    for (k, id) in ids.iter().enumerate() {
        let before = looked_for(&sim);
        let d = bodies.die(*id, &mut sim).expect("it dies");
        check(&sim, &bodies, "died");
        assert!(looked_for(&sim) < before, "{k}: at once");
        assert!(d.flesh.iter().all(|c| sim.world.get(c[0] as usize, c[1] as usize, c[2] as usize).filled == 0));
        run(&mut sim, &mut bodies, 10, "after a death");
    }
    assert!(n > 25 && looked_for(&sim) == 0, "{n}");
    // Taken off the list, with no word to anybody.
    bodies.place(common::cells(6), common::cells(16), common::cells(1), Build::WOMAN, &sim.world);
    run(&mut sim, &mut bodies, 3, "another");
    assert!(looked_for(&sim) > 10);
    bodies.list.clear();
    run(&mut sim, &mut bodies, 3, "gone");
    assert_eq!(looked_for(&sim), 0);
}

#[test]
fn a_deer_a_tit_and_a_person_at_rest_take_up_what_they_do() {
    let litres = |build: Build, p: Option<Posture>| {
        let mut sim = open(32, 32, 24);
        let mut bodies = bodies_in_the_air();
        let id = bodies.place(common::cells(16), common::cells(16), common::cells(1), build, &sim.world);
        if let Some(p) = p { bodies.act(id, Act::Posture(p), &mut sim); }
        for t in 0..80 { bodies.write_loads(&mut sim.world); sim.step(); bodies.step(&mut sim); check(&sim, &bodies, &format!("{p:?} tick {t}")) }
        let f = filled(&mut sim);
        let ml: i64 = f.iter().map(|(at, _)| CELL_VOLUME_ML - sim.world.get(at[0], at[1], at[2]).gas_volume_ml(&sim.world.subs)).sum();
        eprintln!("{:>5.1} kg {p:?}: {:.2} L in {} cells", bodies.list[0].mass() as f64 / 1e9, ml as f64 / 1e3, f.len());
        (ml, f)
    };
    // (Only the cells along its middle count, so with 5 cm cells it may be down to a quarter of that.)
    let n = (common::S * common::S) as i64;
    let (deer, at) = litres(Build::DEER, None);
    assert!((12_000 / n..=26_000).contains(&deer), "{deer}");
    // Its belly is off the ground, and there is air under it.
    let under = at.iter().filter(|c| c.0[2] == common::cells(2) as usize).count();
    assert!(under <= 2 * common::S * common::S, "{under}");
    let (bedded, _) = litres(Build::DEER, Some(Posture::Bedded));
    assert!((10_000 / n..=26_000).contains(&bedded), "{bedded}");
    let (grazing, _) = litres(Build::DEER, Some(Posture::Graze));
    assert!((12_000 / n..=26_000).contains(&grazing), "{grazing}");
    let (tit, at) = litres(Build::GREAT_TIT, None);
    assert_eq!((at.len(), at[0].1), (1, 1), "{tit} mL");
    for p in Posture::PERSON {
        let (ml, _) = litres(Build::MAN, Some(p));
        assert!((9_000 / n..=40_000).contains(&ml), "{p:?}: {ml}");
    }
    assert!((2_000 / n..=10_000).contains(&litres(Build::villager(true, 1), None).0));
}

#[test]
fn two_in_one_place_take_up_no_more_than_there_is() {
    let mut sim = open(16, 16, 24);
    let had = air(&sim);
    let mut bodies = bodies_in_the_air();
    for b in [Build::MAN, Build::WOMAN, Build::GREAT_TIT] { bodies.place(common::cells(8), common::cells(8), common::cells(1), b, &sim.world); }
    bodies_only(&mut sim, &mut bodies);
    let f = filled(&mut sim);
    assert_eq!(f.len() as i64, Build::MAN.rows());
    assert!(f.iter().all(|c| c.1 <= 15));
    assert_eq!(air(&sim), had);
    // One goes: the other still stands there.
    bodies.list.remove(0);
    bodies_only(&mut sim, &mut bodies);
    assert_eq!(filled(&mut sim).len() as i64, Build::WOMAN.rows());
    assert_eq!(air(&sim), had);
}

/// In a puddle, in grass, with a cell set afresh or filled with stone where it stands, and in a fire.
#[test]
fn it_holds_in_water_and_grass_and_under_edits_and_in_a_fire() {
    let mut sim = open(32, 16, 24);
    let subs = sim.world.subs.clone();
    let grass = Cell::solid_of(GRASS, 1000, 100, celsius(15), &subs);
    let wet = Cell::puddle(60, celsius(15), &subs);
    let brim = Cell::puddle(97, celsius(15), &subs);
    for y in 0..16 {
        for x in 6..10 { common::set(&mut sim.world, x, y, 1, if y % 2 == 0 { wet } else { brim }) }
        for x in 12..32 { common::set(&mut sim.world, x, y, 1, grass) }
    }
    sim.books = fv_core::ledger::Books::open(&sim.world);
    let mut bodies = bodies_in_the_air();
    let id = bodies.place(common::cells(3), common::cells(8), common::cells(1), Build::MAN, &sim.world);
    let deer = bodies.place(common::cells(3), common::cells(4), common::cells(1), Build::DEER, &sim.world);
    bodies.act(id, Act::WalkTo { goal: [24 * DM, 8 * DM], speed: mm_s(1_400) }, &mut sim);
    bodies.act(deer, Act::WalkTo { goal: [26 * DM, 4 * DM], speed: mm_s(1_400) }, &mut sim);
    for t in 0..260u64 {
        if t == 90 { for x in 16..19 { for k in 0..60 { sim.schedule(fv_core::sim::Scheduled { tick: sim.world.tick + k, peer: 0, seq: 0, command: fv_core::sim::Command::Heat { x: common::cells(x) as u16, y: common::cells(9) as u16, z: common::cells(1) as u16, energy: joules(2_000) } }) } } }
        if t % 20 == 5 {
            // Fresh air, or a stone at the level of its chest, put where it stands.
            let c = bodies.get_mut(id).unwrap().feet_cell();
            let fill = if t % 40 == 5 { fv_core::sim::Fill::Air } else { fv_core::sim::Fill::Solid { substance: STONE, moisture: 2, bonds: 0 } };
            sim.schedule(fv_core::sim::Scheduled { tick: sim.world.tick, peer: 0, seq: 0, command: fv_core::sim::Command::Put { x: c[0] as u16, y: c[1] as u16, z: c[2] as u16 + 12, fill, t: celsius(15) } });
        }
        bodies.write_loads(&mut sim.world);
        sim.step();
        assert_eq!(sim.first_impossible(), None, "tick {t}, before the bodies");
        bodies.step(&mut sim);
        check(&sim, &bodies, &format!("tick {t}"));
        assert_eq!(filled(&mut sim).len(), looked_for(&sim), "tick {t}");
    }
    assert!(sim.world.cells.iter().any(|c| c.lit) || sim.world.cells.iter().any(|c| c.gas[Gas::Soot as usize].0 > 0), "the grass burnt");
    bodies.list.clear();
    bodies.step(&mut sim);
    assert_eq!(looked_for(&sim), 0);
    check(&sim, &bodies, "gone");
}

/// Through grass on the two levels: a body whose bricks go coarse, or are fine again, leaves no
/// ghost, and the books hold.
#[test]
fn the_levels_hold_nobody() {
    let mut w = World::new(64, 16, 32, 7, celsius(15));
    let stone = Cell::solid_of(STONE, 1000, 2, celsius(15), &w.subs.clone());
    for z in 0..2 { for y in 0..16 { for x in 0..64 { w.set(x, y, z, stone) } } }
    for sparse in [false, true] {
        let mut sim = Sim::new(w.clone(), Sky::NIGHT);
        let mut bodies = bodies_in_the_air();
        let id = bodies.place(20, 8, 2, Build::PERSON, &sim.world);
        bodies.step(&mut sim);
        assert!(looked_for(&sim) > 10);
        let keys = sim.world.index.keys.clone();
        // (The person's own end fine for good; the rest coarse from the start.)
        let fixed: Vec<bool> = keys.iter().map(|k| k[0] < 3).collect();
        sim.enable_levels(fv_core::levels::Params { sparse, fixed: Some(fixed), regrid_every: 4, ..Default::default() }, &keys.iter().map(|k| k[0] >= 3).collect::<Vec<_>>());
        bodies.act(id, Act::WalkTo { goal: [60 * CELL, 8 * CELL], speed: mm_s(1_400) }, &mut sim);
        let mut n = [0, 0];
        for t in 0..150 {
            bodies.write_loads(&mut sim.world);
            sim.step();
            bodies.step(&mut sim);
            check(&sim, &bodies, &format!("tick {t}"));
            let f = filled(&mut sim);
            assert_eq!(f.len(), looked_for(&sim), "tick {t}");
            assert!(f.iter().all(|c| c.0[0] < 24), "tick {t}: only where it is fine: {f:?}");
            n[(!f.is_empty()) as usize] += 1;
        }
        // (Laid out in cells, so half as long a way with 5 cm ones.)
        assert!(n[0] > 10 && n[1] * common::S >= 6, "in the fine part and out of it: {n:?}");
        // All of it coarse where it stood before: nothing is left there.
        let all: Vec<bool> = vec![false; keys.len()];
        sim.levels.as_mut().unwrap().p.fixed = Some(all);
        for t in 0..60 { sim.step(); bodies.step(&mut sim); check(&sim, &bodies, &format!("coarse, tick {t}")); }
        assert_eq!(looked_for(&sim), 0);
    }
}

/// Who falls into tall grass takes up air in it before landing: the grass is no thinner for that, and the landing no softer.
#[test]
fn grass_is_as_deep_with_somebody_in_it() {
    let mut sim = open(8, 8, 40);
    let grass = Cell::solid_of(GRASS, 1000, 1000, celsius(15), &sim.world.subs.clone());
    for z in 1..6 { for y in 0..8 { for x in 0..8 { common::set(&mut sim.world, x, y, z, grass) } } }
    let mut sim = Sim::new(sim.world, Sky::NIGHT);
    let mut bodies = bodies_in_the_air();
    let from = 20 * DM;
    bodies.add(Body { mode: Mode::Fall { from_z: from }, ..Body::new(1, Build::MAN, Build::MAN.mass, [4 * DM + CELL / 2, 4 * DM + CELL / 2, from], Build::MAN.store_uj()) });
    let (before, him) = (sim.world.clone(), bodies.list[0].clone());
    for t in 0..60 {
        bodies.write_loads(&mut sim.world);
        sim.step();
        bodies.step(&mut sim);
        check(&sim, &bodies, &format!("tick {t}"));
        if let Some((_, l)) = bodies.landings(sim.world.tick).next() {
            // (As it had been weighed with nobody in it.)
            let want = fv_body::land::weigh(&him, &before, l.cell, l.speed);
            assert!((l.force / 1000 - want.force as i64).abs() <= 1 + want.force as i64 / 100, "{} against {} mN", l.force / 1000, want.force);
            return
        }
    }
    panic!("never came down");
}

/// Air that something else has pushed into a cell he fills (a piece settling beside him counts all of the cell as room) goes on to the
/// cells round him.
#[test]
fn air_squeezed_in_with_him_goes_on() {
    let mut sim = open(12, 12, 24);
    let mut bodies = bodies_in_the_air();
    bodies.place(common::cells(6), common::cells(6), common::cells(1), Build::MAN, &sim.world);
    bodies_only(&mut sim, &mut bodies);
    let had = air(&sim);
    let (at, _) = *filled(&mut sim).iter().max_by_key(|f| f.1).unwrap();
    // (The air of a cell far off, put in with him.)
    let far = *sim.world.get(1, 1, 5);
    for k in 0..GASES { sim.world.get_mut(1, 1, 5).gas[k].0 = 0; sim.world.get_mut(at[0], at[1], at[2]).gas[k] += far.gas[k] }
    sim.world.get_mut(1, 1, 5).energy.0 = 0;
    sim.world.get_mut(at[0], at[1], at[2]).energy += far.energy;
    let thick = |sim: &Sim| dense(sim, sim.world.get(at[0], at[1], at[2]));
    assert!(thick(&sim) > 5_000_000, "{}", thick(&sim));
    bodies_only(&mut sim, &mut bodies);
    assert!(thick(&sim) < 1_500_000, "{}", thick(&sim));
    assert_eq!(air(&sim), had);
}

/// A save that says a great many cells apart are filled is put right at once.
#[test]
fn a_hundred_thousand_ghosts_are_soon_gone() {
    let mut sim = Sim::new(World::new(16, 256, 48, 1, celsius(15)), Sky::NIGHT);
    for z in 0..48 { for y in 0..256 { for x in 0..16 { if (x + y + z) % 2 == 0 { sim.world.fill([x, y, z], 3) } } } }
    let mut bodies = bodies_in_the_air();
    bodies.place(8, 100, 0, Build::MAN, &sim.world);
    let t = std::time::Instant::now();
    bodies.step(&mut sim);
    assert!(t.elapsed().as_secs() < 5, "{:?}", t.elapsed());
    assert!(looked_for(&sim) < 100);
}

/// Switched off, as it is unless asked for, nobody pushes any air; and switched off while somebody stands there, it comes back.
#[test]
fn switched_off_it_comes_back() {
    let mut sim = open(12, 12, 24);
    let had = air(&sim);
    let mut bodies = Bodies::default();
    bodies.place(common::cells(6), common::cells(6), common::cells(1), Build::MAN, &sim.world);
    for on in [false, true, false] {
        bodies.airs = on;
        bodies_only(&mut sim, &mut bodies);
        assert_eq!(looked_for(&sim) > 0, on);
        assert_eq!(air(&sim), had);
    }
}

//! Body fat burns and rots with a fat's own chemistry: C₅₁H₉₈O₆ (see
//! `subs::fat`), not wood's.

use fv_core::cell::*;
use fv_core::chem::{bricks_with_fat, burn_faces, react, react_cell, CO2_SHARE, O2_PER_FUEL};
use fv_core::ledger::Totals;
use fv_core::sim::{Command, Scheduled};
use fv_core::rad::Sky;
use fv_core::sim::Sim;
use fv_core::substance::*;
use fv_core::tables::tables;
use fv_core::units::*;
use fv_core::world::World;
use fv_rot::kin::DAY_MS;
use fv_rot::*;

const O2: usize = Gas::Oxygen as usize;
const CO2: usize = Gas::CarbonDioxide as usize;
const VAP: usize = Gas::Vapour as usize;
const FUEL: usize = Gas::Fuel as usize;

fn table() -> (Vec<Substance>, u8) {
    let mut w = World::new(4, 4, 4, 1, celsius(20));
    subs::add_local(&mut w.subs);
    let id = subs::fat_id(&w.subs).unwrap();
    (w.subs, id)
}

/// A gram of tripalmitin from its atoms (g/mol: C 12.011, H 1.008, O
/// 15.999): O₂ taken, CO₂ and water given, in µg.
fn by_atoms() -> [f64; 3] {
    let (c, h, o) = (12.011, 1.008, 15.999);
    let m = 51.0 * c + 98.0 * h + 6.0 * o;
    let g = |n: f64, mass: f64| n * mass / m * 1e6;
    [g(72.5, 2.0 * o), g(51.0, c + 2.0 * o), g(49.0, 2.0 * h + o)]
}

/// Within 0.2 % (the engine keeps shares to 1 ‰) of `want`.
fn near(got: i64, want: f64, what: &str) { assert!((got as f64 / want - 1.0).abs() < 2e-3, "{what}: {got} against {want:.0} µg a gram") }

#[test]
fn a_gram_of_fat_burns_in_two_steps_to_what_its_atoms_make() {
    let (subs, id) = table();
    let s = &subs[id as usize];
    let [take, give] = s.vapour_burn;
    let g = 1_000_000i64;
    // Turning to gas, as `chem` books it, then the gas burning.
    let (ox1, co1) = (g * take / 1_000, g * give / 1_000);
    let ox2 = g * O2_PER_FUEL / 1_000;
    let co2 = (g + ox2) * CO2_SHARE / 1_000;
    let water = (ox1 - co1) + (g + ox2 - co2);
    assert_eq!(g + ox1 + ox2, co1 + co2 + water, "mass closes to the µg");
    let want = by_atoms();
    near(ox1 + ox2, want[0], "O₂");
    near(co1 + co2, want[1], "CO₂");
    near(water, want[2], "water");
    // The heat of both steps is the fat's own, to the joule: what the gas
    // can't hold comes out in the first.
    let first = s.volatile_chemical.0 - GAS_CHEMICAL[FUEL].0;
    assert_eq!(first + GAS_CHEMICAL[FUEL].0, kj_per_kg(39_150).0);
    assert!(first > 0);
    // Rot is the same burning, slow.
    let r = book::respiration_with(g, 1 << 31, book::balance(s));
    assert_eq!(g + r.o2, r.co2 + r.vapour);
    near(r.o2, want[0], "O₂ rotting");
    near(r.co2, want[1], "CO₂ rotting");
    near(r.vapour, want[2], "water rotting");
    assert_eq!(book::balance(&subs[WOOD as usize]), book::WOODY, "wood is as it was");
}

/// A box of air at `o2` ‰ of fresh air's oxygen (nitrogen in its place),
/// with one dry cell of fat (no char), its surface at `c` °C, in the middle.
fn hot(c: i64, o2: i64) -> (World, usize) {
    let mut w = World::new(8, 8, 8, 1, celsius(20));
    subs::add_local(&mut w.subs);
    let subs = w.subs.clone();
    for x in w.cells.iter_mut() {
        let less = Mass(x.gas[O2].0 * (1_000 - o2) / 1_000);
        x.gas[O2] -= less;
        x.gas[Gas::Nitrogen as usize] += less;
        x.set_temperature(celsius(20), &subs);
    }
    let mut cell = Cell::solid_of(subs::fat_id(&subs).unwrap(), 1000, 0, celsius(20), &subs);
    let v = cell.solid[CHAR];
    cell.solid[CHAR] = Mass(0);
    cell.solid[VOLATILE] += v;
    cell.set_temperature(celsius(c), &subs);
    w.set(3, 3, 3, cell);
    let at = w.idx(3, 3, 3);
    assert_eq!(bricks_with_fat(&w), [0]);
    (w, at)
}

/// Every cell once its faces have burnt (`burn_faces` alone, no reaction).
fn burn(w: &mut World) { w.cells = (0..w.cells.len()).map(|l| burn_faces(w, &[true], 0, l, tables())).collect() }

#[test]
fn hot_fat_burns_in_the_air_beside_it_exactly() {
    let (mut w, at) = hot(450, 1_000);
    let s = w.subs[w.cells[at].substance as usize].clone();
    let (was, before) = (w.clone(), Totals::of(&w));
    // The reaction step leaves it alone.
    let alone = react_cell(w.cells[at], &w.subs, tables(), celsius(20), 0, 0, 0);
    assert_eq!(alone.solid[VOLATILE], w.cells[at].solid[VOLATILE]);
    burn(&mut w);
    let dm = (was.cells[at].solid[VOLATILE] - w.cells[at].solid[VOLATILE]).0;
    assert!(dm > 0, "it gives off gas");
    let d = |g: usize| w.cells.iter().zip(&was.cells).map(|(a, b)| a.gas[g].0 - b.gas[g].0).sum::<i64>();
    assert_eq!(d(FUEL), dm);
    // (Each of the six faces rounds down its own.)
    let near = |got: i64, want: i64| (got - want).abs() <= 6;
    assert!(near(d(O2), -(dm * s.vapour_burn[0] / 1_000)) && near(d(CO2), dm * s.vapour_burn[1] / 1_000));
    assert_eq!(d(FUEL) + d(O2) + d(CO2) + d(VAP), dm, "mass closes to the µg");
    let after = Totals::of(&w);
    assert_eq!((before.energy(), before.mass()), (after.energy(), after.mass()), "and energy to the µJ");
    assert_eq!(w.cells.iter().zip(&was.cells).filter(|(a, b)| a != b).count(), 7, "its own cell and the six beside it");
    // The heat is the air's; the fat's surface only pays for what left it.
    let c = |w: &World| (w.get(4, 3, 3).gas_temperature(), w.cells[at].surface_temperature(&w.subs));
    assert!(c(&w).0 > c(&was).0 && c(&w).1 <= c(&was).1);
}

#[test]
fn fat_burns_only_as_fast_as_the_air_beside_it_allows() {
    // Very hot, for a while: nothing ever goes below nothing.
    let gone = |o2: i64| {
        let (mut w, at) = hot(1_200, o2);
        let start = w.cells[at].solid[VOLATILE].0;
        let before = Totals::of(&w);
        for _ in 0..300 {
            burn(&mut w);
            assert!(w.cells.iter().all(|c| !fv_core::world::impossible(c, &w.subs)));
        }
        let after = Totals::of(&w);
        assert_eq!((before.energy(), before.mass()), (after.energy(), after.mass()));
        start - w.cells[at].solid[VOLATILE].0
    };
    let (fresh, thin, none) = (gone(1_000), gone(250), gone(0));
    eprintln!("burnt in still air with no more coming: {fresh} µg fresh, {thin} at a quarter of the oxygen, {none} at none");
    assert!(thin > 0 && thin * 3 < fresh);
    assert_eq!(none, 0);
}

/// Two cells of fat with one cell of air between them, across a brick's
/// face; and a brick the reaction doesn't step: both sides or neither.
#[test]
fn faces_agree_across_bricks_and_with_bricks_left_out() {
    let mut w = World::new(16, 8, 8, 1, celsius(20));
    subs::add_local(&mut w.subs);
    let subs = w.subs.clone();
    let mut c = Cell::solid_of(subs::fat_id(&subs).unwrap(), 1000, 0, celsius(20), &subs);
    for (x, t) in [(7, 900), (9, 500)] { c.set_temperature(celsius(t), &subs); w.set(x, 4, 4, c) }
    for skip in [false, true] {
        w.any_skip = skip;
        w.skip = vec![false, skip];
        let before = Totals::of(&w);
        for _ in 0..50 {
            let next: Vec<Cell> = (0..2).flat_map(|b| (0..512).map(move |l| (b, l))).map(|(b, l)| if skip && b == 1 { w.cells[b * 512 + l] } else { burn_faces(&w, &[true; 2], b, l, tables()) }).collect();
            let was = std::mem::replace(&mut w.cells, next);
            assert_ne!(was, w.cells, "burning");
            assert!(w.cells.iter().all(|c| !fv_core::world::impossible(c, &w.subs)));
        }
        let after = Totals::of(&w);
        assert_eq!((before.energy(), before.mass()), (after.energy(), after.mass()), "skip {skip}");
    }
}

/// The list of bricks with fat is only for speed: one that's out of date
/// (a fat brick missing) may leave fat unburnt, but never one side of a face
/// burnt without the other. Three bricks in a row: air, hot fat at its edge,
/// hot fat.
#[test]
fn a_fat_brick_missing_from_the_list_never_breaks_the_books() {
    for listed in [vec![], vec![0], vec![1], vec![2], vec![1, 2]] {
        let mut w = World::new(24, 8, 8, 1, celsius(20));
        subs::add_local(&mut w.subs);
        let subs = w.subs.clone();
        let mut c = Cell::solid_of(subs::fat_id(&subs).unwrap(), 1000, 0, celsius(20), &subs);
        c.set_temperature(celsius(700), &subs);
        for x in [8, 20] { w.set(x, 4, 4, c) }
        assert_eq!(bricks_with_fat(&w), [1, 2]);
        let left = |w: &World| w.cells.iter().filter(|c| c.has_solid()).map(|c| c.solid[VOLATILE].0).sum::<i64>();
        let (before, start) = (Totals::of(&w), left(&w));
        w.fat_bricks = listed.clone();
        for _ in 0..20 { react(&mut w) }
        let after = Totals::of(&w);
        assert_eq!((before.energy(), before.mass()), (after.energy(), after.mass()), "listed {listed:?}");
        // (A brick on the list lets the ones touching it burn too.)
        assert_eq!(left(&w) < start, !listed.is_empty(), "listed {listed:?}");
    }
}

/// The labelled gap (`chem::beside`): real fat boils off with no
/// oxygen, and flares where its vapour or its drips meet a flame.
#[test]
#[should_panic(expected = "hot fat with no oxygen gives off vapour")] // fv-soak/known-gaps/
fn hot_fat_gives_off_vapour_with_no_oxygen() {
    let (mut w, _) = hot(450, 0);
    burn(&mut w);
    assert!(w.cells.iter().any(|c| c.gas[FUEL].0 > 0), "hot fat with no oxygen gives off vapour");
}

/// Four cells of `sub` laid over a campfire's logs; how much of their
/// organic matter burns (µg) in 30 s once they are well alight (20 g gone;
/// however fast the fire takes hold, within `secs`), and the hottest the air
/// above them gets (mK), with the books checked.
fn over_a_fire(sub: &str, secs: usize) -> (i64, i64) {
    let f = fv_core::scene::campfire(24, 16);
    let mut w = f.world;
    subs::add_local(&mut w.subs);
    let id = w.subs.iter().position(|s| s.name == sub).unwrap() as u8;
    let (cx, cy, _) = f.fire;
    let cell = Cell::solid_of(id, 1000, w.subs[id as usize].typical_moisture as i64, celsius(15), &w.subs);
    let at: Vec<[usize; 3]> = [(1, 1), (2, 1), (1, 2), (2, 2)].iter().map(|&(x, y)| [cx + x, cy + y, 6]).collect();
    for p in &at { w.set(p[0], p[1], p[2], cell) }
    let mut sim = Sim::new(w, Sky::afternoon());
    for t in 0..30 { for (i, &(x, y, z)) in f.torch.iter().enumerate() { sim.schedule(Scheduled { tick: t, peer: 0, seq: i as u32, command: Command::Heat { x: x as u16, y: y as u16, z: z as u16, energy: joules(2_000) } }) } }
    let left = |sim: &Sim| at.iter().map(|p| { let c = sim.world.get(p[0], p[1], p[2]); if c.substance == id { c.solid[VOLATILE].0 } else { 0 } }).sum::<i64>();
    let start = left(&sim);
    let ticks = secs * 1_000 / fv_core::world::TICK.0 as usize;
    let (mut hottest, mut mark, mut until) = (0, start, None);
    for t in 0..ticks {
        if t % 20 == 0 && until.is_none() && start - left(&sim) >= 20_000_000 {
            mark = left(&sim);
            until = Some(t + 30_000 / fv_core::world::TICK.0 as usize);
        }
        if until == Some(t) { break }
        sim.step();
        if t % 50 == 0 {
            hottest = hottest.max(at.iter().map(|p| sim.world.get(p[0], p[1], p[2] + 1).gas_temperature().0).max().unwrap());
            assert_eq!((sim.energy_gap(), sim.mass_gap(), sim.first_impossible()), (0, 0, None), "tick {t}");
        }
    }
    assert_eq!((sim.energy_gap(), sim.mass_gap(), sim.first_impossible()), (0, 0, None));
    assert!(until.is_some(), "{sub} never caught in {secs} s");
    (mark - left(&sim), hottest)
}

#[test]
fn fat_over_a_campfire_burns_at_a_real_rate_and_the_books_close() {
    let b = over_a_fire("fat", 360);
    // Of four 10 cm squares of it (it burns at its surface).
    let rate = b.0 as f64 / 1e6 / 30.0 * 10_000.0 / FACE_MM2 as f64;
    eprintln!("fat over a campfire: {rate:.2} g/s from 0.04 m², the air above it at most {} °C", (b.1 - 273_150) / 1_000);
    // Pork fat with a wick and heat from outside burns at ~1-3 g/s, a pig's
    // carcass at 1.5 (DeHaan et al. 1999, DeHaan & Nurbakhsh 2001): right to
    // a factor of a few for four 10 cm squares.
    assert!((0.3..3.0).contains(&rate), "{rate} g/s");
    assert!(b.1 < celsius(1_600).0, "no hotter than a flame: {}", b.1);
}

/// A labelled gap (`chem::beside`): four cells of fat on stone, torched for
/// 20 s and left. Real body fat goes out without a wick (cloth, charred
/// wood) or heat from outside (DeHaan et al. 1999); here it burns on.
#[test]
#[should_panic(expected = "lit fat with no wick or heat from outside goes out")] // fv-soak/known-gaps/
fn lit_fat_left_alone_goes_out_without_a_wick() {
    let t = celsius(15);
    let mut w = World::new(16, 16, 16, 1, t);
    subs::add_local(&mut w.subs);
    let id = subs::fat_id(&w.subs).unwrap();
    for x in 0..16 { for y in 0..16 { for z in 0..2 { w.set(x, y, z, Cell::solid_of(STONE, 1000, 2, t, &w.subs)) } } }
    let at: [(u16, u16); 4] = [(7, 7), (8, 7), (7, 8), (8, 8)];
    for (x, y) in at { w.set(x as usize, y as usize, 2, Cell::solid_of(id, 1000, 150, t, &w.subs)) }
    let mut sim = Sim::new(w, Sky::NIGHT);
    let second = 1_000 / fv_core::world::TICK.0 as u64;
    for k in 0..20 * second { for (i, (x, y)) in at.into_iter().enumerate() { sim.schedule(Scheduled { tick: k, peer: 0, seq: i as u32, command: Command::Heat { x, y, z: 2, energy: joules(1_000) } }) } }
    let left = |sim: &Sim| at.iter().map(|&(x, y)| { let c = sim.world.get(x as usize, y as usize, 2); if c.substance == id { c.solid[VOLATILE].0 } else { 0 } }).sum::<i64>();
    let start = left(&sim);
    for _ in 0..60 * second { sim.step() }
    let lit = left(&sim);
    // (Not the gap, so not its message: it did catch, and the books close.)
    if start - lit < 1_000_000 { panic!("the fat never caught: {} µg burnt", start - lit) }
    assert_eq!((sim.energy_gap(), sim.mass_gap(), sim.first_impossible()), (0, 0, None));
    for _ in 0..30 * second { sim.step() }
    let burnt = lit - left(&sim);
    eprintln!("burnt in 30 s, 40 s after the torch: {burnt} µg");
    assert!(burnt < 100_000, "lit fat with no wick or heat from outside goes out: {burnt} µg burnt in 30 s");
}

/// A full cell of fat or flesh in the open at 20 °C, kept moist, no insects.
fn held(id_of: impl Fn(&[Substance]) -> u8, days: i64) -> (Sim, Rot) {
    let mut w = World::new(4, 4, 4, 1, celsius(20));
    subs::add_local(&mut w.subs);
    let id = id_of(&w.subs);
    let m = w.subs[id as usize].typical_moisture as i64;
    // Air that holds all the water it can, so nothing dries.
    let sat = fv_core::tables::tables().saturated_at(celsius(20));
    let ml = w.outside_air.gas_volume_ml(&w.subs);
    w.outside_air.gas[fv_core::substance::Gas::Vapour as usize] = Mass(sat * ml / 1_000);
    w.outside_air.set_temperature(celsius(20), &w.subs);
    let air = w.outside_air;
    for z in 0..4 { for y in 0..4 { for x in 0..4 { w.set(x, y, z, air) } } }
    w.set(1, 1, 1, Cell::solid_of(id, 1000, m, celsius(20), &w.subs));
    let mut sim = Sim::new(w, Sky::NIGHT);
    let mut rot = Rot::new();
    rot.params.insects = false;
    assert!(rot.adopt(&sim, [1, 1, 1]), "fat rots like the rest of a carcass");
    rot.advance(&mut sim, days * DAY_MS);
    assert_eq!((sim.energy_gap(), sim.mass_gap(), sim.first_impossible()), (0, 0, None));
    (sim, rot)
}

#[test]
fn fat_spoils_as_soon_as_flesh_and_rots_more_slowly() {
    let left = |id: fn(&[Substance]) -> u8, d| held(id, d).1.rot_state([1, 1, 1]).unwrap();
    let fat = |s: &[Substance]| subs::fat_id(s).unwrap();
    let flesh = |s: &[Substance]| s.iter().position(|s| s.name == subs::FLESH_NAME).unwrap() as u8;
    // Its water is in its cells and fibres, so it isn't "too dry to spoil".
    assert!(left(fat, 4).spoiled && left(flesh, 4).spoiled);
    let (a, b) = (left(fat, 60).left_permille, left(flesh, 60).left_permille);
    eprintln!("left after 60 days at 20 °C, moist, no insects: fat {a} ‰, flesh {b} ‰");
    assert!(b < a && a < 900, "fat {a} ‰, flesh {b} ‰");
    // The gases are the fat's own.
    let (sim, rot) = held(fat, 60);
    let gone = rot.respired[Kind::Flesh as usize] as f64 / 1e6;
    let want = by_atoms();
    let took = -(sim.books.climate_gas[O2] as f64) / gone;
    let gave = sim.books.climate_gas[CO2] as f64 / gone;
    assert!((took / want[0] - 1.0).abs() < 2e-3 && (gave / want[1] - 1.0).abs() < 2e-3, "{took:.0} O₂ and {gave:.0} CO₂ a gram");
    assert_eq!(rot.fermented[Kind::Flesh as usize], 0);
}

#[test]
fn fresh_fat_keeps_its_own_water() {
    let (subs, id) = table();
    let c = Cell::solid_of(id, 1000, subs[id as usize].typical_moisture as i64, celsius(20), &subs);
    assert!(c.water.0 > 100_000 * CELL_VOLUME_ML && c.water.0 <= book::tissue_holds(&c, &subs), "{} µg of water, {} held", c.water.0, book::tissue_holds(&c, &subs));
}

/// Like a carcass's remains, fat darkens once three quarters has rotted,
/// without its mass or energy changing; and it still counts as fat.
#[test]
fn rotted_fat_turns_dark_and_the_books_close() {
    let fat = |s: &[Substance]| subs::fat_id(s).unwrap();
    let look = |days| { let (sim, rot) = held(fat, days); let c = *sim.world.get(1, 1, 1); (sim.world.subs[c.substance as usize].name, subs::is_fat(&sim.world.subs, c.substance), rot.rot_state([1, 1, 1]).map(|s| s.left_permille)) };
    let (young, old) = (look(30), look(400));
    eprintln!("fat after 30 days {young:?}, after 400 {old:?}");
    assert_eq!(young.0, subs::FAT_NAME);
    assert_eq!((old.0, old.1), (subs::OLD_FAT_NAME, true));
    assert_eq!((subs::old_fat().volatile_chemical, subs::old_fat().vapour_burn), (subs::fat().volatile_chemical, subs::fat().vapour_burn));
}

/// What fat leaves (its fibres and minerals, a fiftieth of it) ends as a little soil
/// where it lay, and doesn't stay for ever as a wisp of old fat.
#[test]
fn old_fat_ends_up_in_the_soil() {
    let mut w = World::new(4, 4, 4, 1, celsius(20));
    subs::add_local(&mut w.subs);
    let id = subs::fat_id(&w.subs).unwrap();
    for x in 0..4 { for y in 0..4 { w.set(x, y, 0, Cell::solid_of(SOIL, 1000, 250, celsius(20), &w.subs)) } }
    w.set(1, 1, 1, Cell::solid_of(id, 1000, 150, celsius(20), &w.subs));
    let mut sim = Sim::new(w, Sky::NIGHT);
    let mut rot = Rot::new();
    rot.adopt_all(&sim);
    for _ in 0..10 { rot.advance(&mut sim, 365 * DAY_MS) }
    if (sim.energy_gap(), sim.mass_gap(), sim.first_impossible()) != (0, 0, None) { panic!("the books don't close") }
    let left = sim.world.get(1, 1, 1);
    assert!(!subs::is_fat(&sim.world.subs, left.substance), "what's left of old fat goes into the soil: {} µg still lies there after ten years", left.solid_mass().0);
    assert_eq!(left.substance, SOIL);
    // A fiftieth of it: its char and minerals, and its nitrogen.
    let was = 800_000 * CELL_VOLUME_ML;
    assert!((was / 60..was / 45).contains(&left.solid_mass().0), "{} µg of {was}", left.solid_mass().0);
    rot.check(&sim).unwrap();
}

/// On the fast clock too the last of it goes, as fast as the air there feeds it: a hundredth
/// of a cell rots on, and the last few hundred milligrams are soil at once.
#[test]
fn the_last_of_fat_goes_as_it_is_played() {
    let left = |share: i64, minutes: i64| {
        let mut w = World::new(4, 4, 4, 1, celsius(25));
        subs::add_local(&mut w.subs);
        let id = subs::fat_id(&w.subs).unwrap();
        w.set(1, 1, 1, Cell::solid_of(id, 1000, 150, celsius(25), &w.subs));
        let mut sim = Sim::new(w, Sky::NIGHT);
        let mut rot = Rot::new();
        rot.adopt(&sim, [1, 1, 1]);
        rot.advance(&mut sim, 20 * DAY_MS); // In bloom.
        // Most of it gone, its air fresh: labels and cell alike.
        let mut w = sim.world.clone();
        let mut c = *w.get(1, 1, 1);
        c.solid[VOLATILE].0 = 784_000 * CELL_VOLUME_ML / 1_000_000 * share;
        c.water.0 /= 100;
        c.set_temperature(celsius(25), &w.subs);
        w.set(1, 1, 1, c);
        let mut sim = Sim::new(w, Sky::NIGHT);
        let was = sim.world.get(1, 1, 1).solid[VOLATILE].0;
        for _ in 0..minutes { for _ in 0..20 { sim.step() } rot.step(&mut sim, 60_000, book::Clock::Local) }
        rot.check(&sim).unwrap();
        assert_eq!((sim.energy_gap(), sim.mass_gap(), sim.first_impossible()), (0, 0, None));
        let c = sim.world.get(1, 1, 1);
        (was, c.solid[VOLATILE].0, c.substance)
    };
    let (some, wisp) = (left(9_000, 120), left(50, 3));
    eprintln!("fat's last, µg before, after, and what it is: {some:?} in two hours, {wisp:?} in three minutes");
    assert!(some.1 < some.0, "{some:?}");
    assert_eq!((wisp.1, wisp.2), (0, SOIL));
}

#[test]
fn fat_shut_from_the_air_keeps() {
    let mut w = World::new(4, 4, 4, 1, celsius(20));
    subs::add_local(&mut w.subs);
    let id = subs::fat_id(&w.subs).unwrap();
    let mut c = Cell::solid_of(id, 1000, 150, celsius(20), &w.subs);
    c.gas[Gas::Nitrogen as usize] += c.gas[O2];
    c.gas[O2] = Mass(0);
    c.set_temperature(celsius(20), &w.subs);
    w.set(1, 1, 1, c);
    let mut sim = Sim::new(w, Sky::NIGHT);
    let mut rot = Rot::new();
    rot.adopt(&sim, [1, 1, 1]);
    // The rot step alone, so no air seeps in.
    for _ in 0..200 { rot.step(&mut sim, DAY_MS / 24, book::Clock::Local) }
    let after = sim.world.get(1, 1, 1);
    assert_eq!(after.solid, c.solid, "nothing rots, and nothing turns to marsh gas");
    assert_eq!(after.gas[FUEL].0, 0);
    assert_eq!((sim.energy_gap(), sim.mass_gap()), (0, 0));
}

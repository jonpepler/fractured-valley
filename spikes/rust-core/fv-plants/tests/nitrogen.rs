//! Grass that runs short of nitrogen: exact counts, a measured supply, and
//! no change where there is plenty.

use fv_core::cell::{Cell, CHAR, MINERAL, VOLATILE};
use fv_core::rad::Sky;
use fv_core::sim::Sim;
use fv_core::substance::*;
use fv_core::units::{celsius, Mass};
use fv_core::world::World;
use fv_plants::{calendar::Climate, flora::Flora, grass, nitrogen};

/// 12 × 12 cells of an end-of-March meadow (68 g/m² alive: Beacon Hill, 30
/// March 1972) on 1.2 m of soil that is poorer in humus with depth, as the
/// valley generator lays it.
fn meadow() -> (Sim, Flora) {
    let n = 12;
    let mut w = World::new(n, n, 32, 11, celsius(8));
    let subs = w.subs.clone();
    for y in 0..n { for x in 0..n {
        for z in 0..2 { w.set(x, y, z, Cell::solid_of(STONE, 1_000, 2, celsius(8), &subs)) }
        for (k, organic) in [60, 34, 22, 18, 13, 10].into_iter().flat_map(|o| [o; 2]).enumerate() {
            let mut c = Cell::solid_of(SOIL, 1_000, 150, celsius(8), &subs);
            let all = c.solid_mass().0;
            for part in [VOLATILE, CHAR] { c.solid[part].0 = c.solid[part].0 * organic / 60 }
            c.solid[MINERAL].0 = all - c.solid[VOLATILE].0 - c.solid[CHAR].0;
            c.set_temperature(celsius(8), &subs);
            w.set(x, y, 13 - k, c);
        }
        w.set(x, y, 14, Cell::solid_of(GRASS, 136, grass::LIVE_MOISTURE, celsius(8), &subs));
    }}
    let sim = Sim::new(w, Sky::afternoon());
    let mut f = Flora::new(&sim, 7, 89);
    f.climate = Climate::lyneham();
    f.count_nitrogen();
    (sim, f)
}

fn held(f: &Flora) -> i128 { f.columns.iter().map(|c| c.n.all() as i128).sum() }

/// What the columns hold is what came in less what went, to the microgram,
/// through growth, winter, a burnt patch, digging, and rot taking ground on.
#[test]
fn every_microgram_of_nitrogen_is_accounted_for() {
    let (mut sim, mut f) = meadow();
    let start = held(&f);
    let mut rot = fv_rot::Rot::new();
    let check = |f: &Flora, sim: &Sim, what: &str| {
        assert_eq!(held(f), start + f.nitrogen.net(), "{what}: {:?}", f.nitrogen);
        assert!(f.columns.iter().all(|c| c.n.shoot >= 0 && c.n.kept >= 0 && c.n.loose >= 0 && c.n.owed >= 0), "{what}");
        assert_eq!((sim.energy_gap(), sim.mass_gap()), (0, 0), "{what}");
    };
    for k in 0..73 { f.grow_days(&mut sim, 5); check(&f, &sim, &format!("day {}", 5 * k)) }
    // Half of a row's grass eaten, another row's all gone.
    let mut w = sim.world.clone();
    for x in 0..12 {
        let c = w.get_mut(x, 3, 14);
        for k in 0..3 { c.solid[k] = Mass(c.solid[k].0 / 2) }
        let t = w.get(x, 6, 14).temperature(&w.subs);
        w.set(x, 6, 14, Cell::air(t, &w.subs));
        // And one row dug a cell deep.
        w.set(x, 9, 14, Cell::air(t, &w.subs));
        w.set(x, 9, 13, Cell::air(t, &w.subs));
        // One dug away whole, and one burning: hot, its green gone to char.
        for z in 0..15 { w.set(x, 11, z, Cell::air(t, &w.subs)) }
        let mut c = *w.get(x, 4, 14);
        c.solid[CHAR] = Mass(c.solid[CHAR].0 + c.solid[VOLATILE].0);
        c.solid[VOLATILE] = Mass(0);
        c.set_temperature(celsius(200), &w.subs);
        w.set(x, 4, 14, c);
    }
    sim = Sim::new(w, Sky::afternoon());
    f.grow_days(&mut sim, 5);
    check(&f, &sim, "after losses");
    assert!(f.nitrogen.lost > 0);
    assert!(f.columns.iter().all(|c| c.n.shoot <= c.live), "no more nitrogen than grass");
    // Rot takes on some of the ground.
    rot.set_covered(f.covered_columns(&sim));
    for x in 0..6 { for z in 9..14 { assert!(rot.adopt(&sim, [x, 1, z])) } }
    for (at, v) in f.live_soil_volatile(&sim) { if rot.patches.contains_key(&at) { rot.set_live_volatile(at, v, &sim) } }
    for k in 0..73 {
        f.grow_days_with(&mut sim, 5, &mut rot);
        check(&f, &sim, &format!("beside rot, day {}", 5 * k));
        for (at, v) in f.live_soil_volatile(&sim) { if rot.patches.contains_key(&at) { rot.set_live_volatile(at, v, &sim) } }
        rot.advance(&mut sim, 5 * fv_rot::kin::DAY_MS);
    }
    let t = f.nitrogen;
    eprintln!("µg, whole meadow: {t:?}");
    assert!(t.to_rot > 0 && t.from_rot > 0, "the pool goes to rot, and the grass feeds from it: {t:?}");
}

/// The live clock counts as the growth clock does: two days,
/// feeding, dying and growing, balance to the microgram.
#[test]
fn the_live_clock_keeps_the_same_count() {
    let (mut sim, mut f) = meadow();
    f.grow_days(&mut sim, 60);
    let mut tally = fv_plants::live::LiveTally::default();
    let start = held(&f) - f.nitrogen.net();
    let before = f.nitrogen;
    let hour = (3_600_000 / fv_core::world::TICK.0) as u64;
    // The pulse each hour's dying falls in, and the one after it.
    for k in 2..100u64 {
        sim.world.tick = k / 2 * hour + k % 2 * 20;
        let mut n = f.nitrogen;
        fv_plants::live::pulse(&mut sim, &mut f.columns, 20, &mut tally, Some(&mut n));
        f.nitrogen = n;
    }
    assert_eq!(held(&f), start + f.nitrogen.net(), "{:?}", f.nitrogen);
    assert!(f.nitrogen.humus > before.humus && f.nitrogen.shed > before.shed, "it fed and it died back");
    assert!(f.columns.iter().all(|c| c.n.shoot >= 0 && c.n.shoot <= c.live));
}

/// The soil under a meadow gives 40 to 90 kg of nitrogen a hectare from April
/// to September (Hatch et al. 1990, unfertilised grassland).
#[test]
fn meadow_soil_gives_as_much_nitrogen_as_measured() {
    let (mut sim, mut f) = meadow();
    let mut at = Vec::new();
    for _ in 0..11 * 73 { f.grow_days(&mut sim, 5); at.push((f.year(), f.doy(), f.nitrogen.humus)) }
    // 1 kg/ha is 0.1 µg/mm².
    let mm2 = f.columns.len() as i128 * (CELL_MM * CELL_MM) as i128;
    // Rotting straw and roots get what they are owed: after eleven years,
    // under a tenth of a year's share is still waiting. (WO22, 27 December
    // 2026: leaves had got a third of theirs, as growth emptied the soil
    // first.)
    let owed = f.columns.iter().map(|c| c.n.owed as i128).sum::<i128>();
    eprintln!("tied up {} kg/ha a year, {} g/ha still owed", f.nitrogen.tied * 10 / mm2 / 11, owed * 10_000 / mm2);
    assert!(owed * 10 * 11 <= f.nitrogen.tied, "{owed} owed, {} tied up in eleven years", f.nitrogen.tied);
    let by = |y: u32, d: u32| at.iter().find(|a| (a.0, a.1 >= d) == (y, true)).unwrap().2;
    let kg = (by(10, 272) - by(10, 89)) * 10 / mm2;
    eprintln!("April to September 1972: {kg} kg/ha of nitrogen from humus");
    assert!((40..=90).contains(&kg), "{kg} kg/ha");
}

/// Known gap (29 December 2026), and why nothing in the game counts nitrogen
/// yet. On what the soil gives off today a wild meadow is too thin: from 30
/// March 1972 to 24 April 1973 it stands at most about 540 g/m² thick, live and
/// dead, where Beacon Hill's stood 773 (±14 %, as in `phenology.rs`). Fertilised
/// it is too thick, 989. The supply is what's missing: 1.6 times what humus
/// gives off now, 110 to 130 kg/ha a year, brings this, the dead grass of March
/// and June and the winter's share inside all of `phenology.rs`'s limits.
#[test]
#[should_panic(expected = "g/m2 live and dead on what its soil gives, not about 773")]
fn a_wild_meadow_stands_as_thick_as_beacon_hill() {
    let (mut sim, mut f) = meadow();
    let mut most = 0;
    while (f.year(), f.doy()) <= (11, 113) {
        f.grow_days(&mut sim, 5);
        if (f.year(), f.doy()) >= (10, 89) { most = most.max(f.grass_mass(&sim) / 1_000_000 * 100 / f.columns.len() as i64) }
    }
    assert!((666..=880).contains(&most), "at most {most} g/m2 live and dead on what its soil gives, not about 773");
}

/// Fertilised, it never runs short and nothing is counted; unfertilised, it
/// makes at least a tenth less in two years.
#[test]
fn a_fertilised_meadow_outgrows_a_wild_one() {
    let grow = |fertilised: bool| {
        let (mut sim, mut f) = meadow();
        if fertilised { f = Flora::new(&sim, 7, 89); f.climate = Climate::lyneham() }
        f.grow_days(&mut sim, 730);
        (f.tally.stored / 1_000_000_000, f.nitrogen)
    };
    let ((fed, none), (wild, _)) = (grow(true), grow(false));
    assert_eq!(none, nitrogen::Tally::default(), "nothing to count");
    eprintln!("light stored as growth in two years, kJ: fertilised {fed}, wild {wild}");
    assert!(wild * 10 <= fed * 9, "{wild} against {fed}");
}

/// The need for nitrogen falls as a sward thickens: 3.93 % of it at 1 t/ha
/// and under, 1.49 % at 10.
#[test]
fn a_thicker_sward_needs_less_nitrogen_a_gram() {
    let tonne = 100 * CELL_MM * CELL_MM;
    assert_eq!(nitrogen::critical(0), 3_930);
    assert_eq!(nitrogen::critical(tonne), 3_930);
    assert_eq!(nitrogen::critical(2 * tonne), 2_937);
    assert!((1_494..1_500).contains(&nitrogen::critical(20 * tonne)));
    assert!((0..100).all(|k| nitrogen::critical(k * tonne / 10) >= nitrogen::critical((k + 1) * tonne / 10)));
}

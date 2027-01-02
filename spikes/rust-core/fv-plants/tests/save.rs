//! A flora saved in the engine's checkpoint and loaded goes on to the bit as
//! the one that was never saved, and a damaged save is refused, not trusted.

use fv_core::cell::Cell;
use fv_core::checkpoint;
use fv_core::ext_tags::PLANTS;
use fv_core::rad::Sky;
use fv_core::sim::Sim;
use fv_core::substance::*;
use fv_core::units::celsius;
use fv_core::world::World;
use fv_plants::calendar::{Climate, Day};
use fv_plants::flora::Flora;
use fv_plants::live::{self, LiveTally};
use fv_plants::replay::Method;
use fv_plants::save;
use fv_plants::species::*;

/// A small meadow with an oak, a birch and a hazel, `days` on from spring.
fn meadow(climate: Climate, days: u32) -> (Sim, Flora) {
    let t = celsius(12);
    let mut w = World::new(24, 24, 48, 11, t);
    let subs = w.subs.clone();
    for y in 0..24 { for x in 0..24 {
        for z in 0..2 { w.set(x, y, z, Cell::solid_of(STONE, 1_000, 2, t, &subs)) }
        for z in 2..8 { w.set(x, y, z, Cell::solid_of(SOIL, 1_000, 150, t, &subs)) }
        w.set(x, y, 8, Cell::solid_of(GRASS, 436, 477, t, &subs));
    }}
    fv_core::scene::bond_all(&mut w, fv_core::scene::natural_bonds);
    let mut sim = Sim::new(w, Sky::afternoon());
    let mut f = Flora::new(&sim, 3, 100);
    f.climate = climate;
    f.light_ticks = 4; f.tree_light_every = 60; f.light_every = 30;
    for (x, y, s) in [(7, 7, OAK), (16, 16, BIRCH), (7, 17, HAZEL)] { f.plant_tree(&mut sim, x, y, s).expect("planted"); }
    f.grow_days(&mut sim, days);
    (sim, f)
}

fn load(b: &[u8]) -> (Sim, Flora) {
    let mut sim = checkpoint::import(b);
    let f = save::take(&mut sim).expect("reads").expect("a flora");
    assert!(sim.ext.is_empty(), "taken out");
    (sim, f)
}

/// What a game does next: a season skipped, ticks with live grass, another
/// skip into the next spring.
fn go_on(sim: &mut Sim, f: &mut Flora) -> Vec<(u64, u64)> {
    let mut at = Vec::new();
    f.grow_days(sim, 40);
    at.push((f.digest(), sim.hash()));
    let mut tally = LiveTally::default();
    for _ in 0..40 { live::pulse(sim, &mut f.columns, 20, &mut tally, None); sim.step(); }
    at.push((f.digest(), sim.hash()));
    for _ in 0..5 { f.grow_days(sim, 73); at.push((f.digest(), sim.hash())) }
    at
}

#[test]
fn a_loaded_flora_goes_on_as_the_unbroken_one() {
    // Saved in summer, in a hard winter, and two years on with seed set.
    for (climate, days) in [(Climate::Temperate, 60), (Climate::lyneham(), 280), (Climate::lyneham(), 830)] {
        let (mut sim, mut f) = meadow(climate, days);
        let before = f.digest();
        save::put(&mut sim, &f).unwrap();
        let b = checkpoint::export(&sim);
        let kb = sim.ext[&PLANTS].len() as f64 / 1e3;
        // Taking it back out leaves the world as it was.
        let same = save::take(&mut sim).unwrap().unwrap();
        assert_eq!(same.digest(), before);
        let (mut sim2, mut f2) = load(&b);
        assert_eq!((f2.digest(), sim2.hash()), (before, sim.hash()), "at once, after {days} days");
        let (a, c) = (go_on(&mut sim, &mut f), go_on(&mut sim2, &mut f2));
        assert_eq!(a, c, "as it goes on, from {days} days");
        assert_eq!((sim.energy_gap(), sim.mass_gap()), (0, 0));
        eprintln!("saved after {days} days: {} columns, {} trees, {} seed cohorts in {kb:.1} kB", f2.columns.len(), f2.trees.len(), f2.seeds.len());
    }
}

#[test]
fn a_world_without_plants_loads_without_a_flora() {
    let mut sim = Sim::new(World::new(8, 8, 8, 1, celsius(12)), Sky::afternoon());
    assert!(save::take(&mut sim).unwrap().is_none());
}

#[test]
fn the_digest_sees_every_field() {
    let (mut sim, f) = meadow(Climate::Temperate, 60);
    let was = f.digest();
    let mut n = 0;
    let mut sees = |what: &str, change: &dyn Fn(&mut Flora)| { let mut g = f.clone(); change(&mut g); assert_ne!(g.digest(), was, "{what}"); n += 1 };
    sees("seed", &|g| g.seed ^= 1);
    sees("day", &|g| g.day += 1);
    sees("start_doy", &|g| g.start_doy += 1);
    sees("light_every", &|g| g.light_every += 1);
    sees("light_ticks", &|g| g.light_ticks += 1);
    sees("tree_light_every", &|g| g.tree_light_every += 1);
    sees("tally", &|g| g.tally.stored += 1);
    sees("columns: light", &|g| g.columns[100].par_j += 1);
    sees("columns: nitrogen", &|g| g.columns[100].n.kept += 1);
    sees("nitrogen counted", &|g| g.nitrogen.shed += 1);
    sees("fertilised", &|g| g.fertilised ^= true);
    sees("columns: live", &|g| g.columns[100].live += 1);
    sees("columns: roots", &|g| g.columns[100].roots += 1);
    sees("columns: litter", &|g| g.columns[100].litter += 1);
    sees("columns: top", &|g| g.columns[100].top += 1);
    sees("col_at", &|g| g.col_at.swap(3, 4));
    sees("tree reserve", &|g| g.trees[1].reserve += 1);
    sees("tree light", &|g| g.trees[1].apar_j += 1);
    sees("tree totals", &|g| g.trees[1].stats.gross += 1);
    sees("tree node", &|g| g.trees[0].nodes[0].q += 1);
    sees("seeds", &|g| g.seeds.push(fv_plants::tree::Seed { cell: [1, 1, 7], species: 0, age: 0, mass: 5 }));
    sees("next_id", &|g| g.next_id += 1);
    sees("germ_year", &|g| g.germ_year += 1);
    sees("recruits", &|g| g.recruits += 1);
    sees("germ_tally", &|g| g.germ_tally[4] += 1);
    sees("climate", &|g| g.climate = Climate::lyneham());
    sees("rot_on", &|g| g.rot_on ^= true);
    sees("light_method", &|g| g.light_method = Method::PlanA);
    eprintln!("{n} changes, all seen");
    // And a save keeps what a young meadow hasn't got: seed in the soil.
    let mut g = f.clone();
    for k in 0..300u32 { g.seeds.push(fv_plants::tree::Seed { cell: [(k % 24) as u16, 5, 7], species: (k % 4) as u8, age: (k % 5) as u8, mass: 1_000_000 + k }) }
    g.germ_tally = [1, 2, 3, 4, 5];
    save::put(&mut sim, &g).unwrap();
    let back = save::take(&mut sim).unwrap().unwrap();
    assert_eq!((back.digest(), &back.seeds), (g.digest(), &g.seeds));
}

/// A meadow that counts its nitrogen comes back with every figure of it, and
/// one that says it holds what no meadow could is refused, saying where.
#[test]
fn a_counted_meadow_round_trips_and_nonsense_is_refused() {
    let (mut sim, mut f) = meadow(Climate::lyneham(), 40);
    f.count_nitrogen();
    f.grow_days(&mut sim, 20);
    assert!(f.nitrogen.humus > 0 && f.columns.iter().any(|c| c.n.shoot > 0 && c.n.loose + c.n.kept + c.n.owed > 0), "there is something to save");
    fn round(sim: &mut Sim, g: &Flora) -> Result<Option<Flora>, String> { save::put(sim, g).unwrap(); save::take(sim) }
    let back = round(&mut sim, &f).unwrap().unwrap();
    assert_eq!((back.digest(), &back.columns, back.nitrogen, back.fertilised), (f.digest(), &f.columns, f.nitrogen, false));
    let spoil: [(&str, fn(&mut Flora)); 5] = [
        ("holds nitrogen", |g| g.columns[7].n.loose = -1),
        ("holds nitrogen", |g| g.columns[7].n.owed = i64::MAX),
        ("holds nitrogen", |g| g.columns[7].n.shoot = g.columns[7].live + 1),
        ("more nitrogen counted", |g| g.nitrogen.humus = i128::MAX),
        ("in a fertilised meadow", |g| g.fertilised = true),
    ];
    for (why, spoil) in spoil {
        let mut g = f.clone();
        spoil(&mut g);
        let e = round(&mut sim, &g).err().unwrap_or_else(|| panic!("{why}: taken"));
        assert!(e.contains(why), "{e}");
    }
    // One a save may say: live grass with no nitrogen at all. It grows, on the
    // coldest day too. (A division by nothing stopped the game here.)
    let mut g = f.clone();
    for c in &mut g.columns { c.n = Default::default() }
    let mut starved = round(&mut sim, &g).unwrap().unwrap();
    starved.day += 365 - starved.doy() as u64 + 20;
    starved.grow_days(&mut sim, 10);
    assert_eq!((sim.energy_gap(), sim.mass_gap()), (0, 0));
}

/// Saves from before each day grew by its own sunshine ('B') and before every
/// step was a day ('C') open as the same meadow.
#[test]
fn older_saves_still_open() {
    let (mut sim, f) = meadow(Climate::lyneham(), 100);
    let light = |f: &Flora| f.columns.iter().map(|c| c.par_j).collect::<Vec<_>>();
    // What each had no place for is as if it had never been.
    for v in b'C'..save::MAGIC[3] {
        let mut then = f.clone();
        if v < b'F' { for c in &mut then.columns { c.litter = 0 } }
        then.fertilised = true;
        for c in &mut then.columns { c.n = Default::default() }
        then.nitrogen = Default::default();
        sim.ext.insert(PLANTS, save::encode_as(&f, v).unwrap());
        assert_eq!(save::take(&mut sim).unwrap().unwrap().digest(), then.digest(), "{}", v as char);
    }
    // As 'B' had it too: the light of the day it was last measured on.
    let on = f.day - f.day % f.light_every as u64 + f.start_doy as u64;
    let sun = f.climate.air_and_light((on / 365) as u32, (on % 365) as u32).1;
    let mut then = f.clone();
    for c in &mut then.columns { c.par_j = (c.par_j as i128 * sun as i128 / fv_plants::calendar::MEASURED_FOR_J as i128) as i64 }
    assert_ne!(light(&then), light(&f));
    let mut b = save::encode_as(&then, b'C').unwrap();
    b[3] = b'B';
    sim.ext.insert(PLANTS, b);
    let back = save::take(&mut sim).unwrap().unwrap();
    for (a, b) in light(&back).iter().zip(light(&f)) { assert!((a - b).abs() <= 2, "{a} J, not {b}") }
    assert_eq!((back.day, back.live_grass_mass(&sim)), (f.day, f.live_grass_mass(&sim)));
}

#[test]
fn damaged_saves_are_refused() {
    let (mut sim, f) = meadow(Climate::lyneham(), 120);
    save::put(&mut sim, &f).unwrap();
    let b = sim.ext[&PLANTS].clone();
    let mut read = |b: Vec<u8>| { sim.ext.insert(PLANTS, b); save::take(&mut sim) };
    // Cut short anywhere, or with something after it.
    for n in (0..b.len()).step_by(7).chain(b.len() - 20..b.len()) { assert!(read(b[..n].to_vec()).is_err(), "{n} of {} bytes", b.len()) }
    let mut long = b.clone();
    long.push(0);
    assert!(read(long).unwrap_err().contains("left over"));
    let mut newer = b.clone();
    newer[3] = b'Z';
    assert!(read(newer).unwrap_err().contains("unknown version"));
    // Any one byte wrong: refused, or read as something else; never a panic,
    // and never read as the same flora.
    let (mut refused, mut other) = (0, 0);
    let trees = b.len() - 2_000; // (Every bit of the last trees' bytes, one of each other byte's.)
    for (at, bit) in (0..trees).map(|at| (at, at % 8)).chain((trees..b.len()).flat_map(|at| (0..8).map(move |bit| (at, bit)))) {
        let mut c = b.clone();
        c[at] ^= 1 << bit;
        match read(c) {
            Err(_) => refused += 1,
            Ok(g) => { assert_ne!(g.unwrap().digest(), f.digest(), "bit {bit} of byte {at} of {} changed unseen", b.len()); other += 1 }
        }
    }
    eprintln!("of {} one-bit changes, {refused} refused and {other} read as a different flora", refused + other);
    // A world of another size.
    let mut small = Sim::new(World::new(16, 16, 48, 11, celsius(12)), Sky::afternoon());
    small.ext.insert(PLANTS, b);
    assert!(save::take(&mut small).unwrap_err().contains("outside the world"));
    assert!(small.ext.contains_key(&PLANTS), "a refused save stays where it was");
}

/// Every version that opens, cut short or with bytes changed (bits flipped,
/// extremes written over a field): refused, saying why, or read, and never a
/// panic. And from another player only today's version is taken.
#[test]
fn no_version_cut_or_changed_panics_and_only_todays_comes_from_a_peer() {
    let (mut sim, f) = meadow(Climate::Constant(Day { air_mc: 15_000, rain_um: 2_000, global_j: 12_000_000, reference_um: 2_000, ten_day_mc: 15_000 }), 40);
    let mut roll = 7u64;
    let mut below = |n: usize| { roll = roll.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407); (roll >> 33) as usize % n };
    for v in b'B'..=save::MAGIC[3] {
        let mut b = save::encode_as(&f, v.max(b'C')).unwrap();
        b[3] = v;
        sim.ext.insert(PLANTS, b.clone());
        match save::from_a_peer(&sim) {
            Ok(()) => assert_eq!(v, save::MAGIC[3]),
            Err(e) => assert!(v != save::MAGIC[3] && e.contains(&format!("version {:?} from another player", v as char)), "{e}"),
        }
        assert!(save::take(&mut sim).unwrap().is_some(), "{}", v as char);
        let (mut refused, mut read) = (0, 0);
        for case in 0..3_000 {
            let mut c = b.clone();
            match case % 3 {
                0 => c.truncate(below(b.len())),
                1 => for _ in 0..1 + below(4) { let at = 4 + below(b.len() - 4); c[at] ^= 1 << below(8) },
                _ => {
                    // (Half of them in the first 300 bytes, where the counts and the climate are.)
                    let at = 4 + if below(2) == 0 { below(300) } else { below(b.len() - 12) };
                    let x = [0, 1, u32::MAX as u64, 1 << 40, 1 << 62, i64::MAX as u64, i64::MIN as u64, u64::MAX][below(8)];
                    c[at..at + 8].copy_from_slice(&x.to_le_bytes());
                }
            }
            sim.ext.insert(PLANTS, c);
            match save::take(&mut sim) { Err(e) => { assert!(!e.is_empty()); refused += 1 } Ok(_) => read += 1 }
        }
        eprintln!("{}: {refused} refused, {read} read", v as char);
    }
}

#[test]
fn a_climate_without_a_name_cant_be_saved() {
    let (mut sim, mut f) = meadow(Climate::Constant(Day { air_mc: 15_000, rain_um: 2_000, global_j: 12_000_000, reference_um: 2_000, ten_day_mc: 15_000 }), 10);
    save::put(&mut sim, &f).unwrap();
    assert_eq!(save::take(&mut sim).unwrap().unwrap().digest(), f.digest());
    f.climate = Climate::planet(Box::new(fv_weather::Lyneham), 0, 0);
    assert!(save::put(&mut sim, &f).unwrap_err().contains("no name"));
    assert!(sim.ext.is_empty());
}

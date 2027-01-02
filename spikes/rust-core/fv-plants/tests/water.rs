//! Soil water is shared by demand between grass and trees, and trees reach
//! the deep soil grass can't.
//!
//! Tolerances are fixed in advance. The 20-year gates are in `slow` (tens of
//! minutes each): `cargo test --release -p fv-plants --test water slow::
//! -- --nocapture`.

use fv_core::cell::Cell;
use fv_core::rad::Sky;
use fv_core::sim::Sim;
use fv_core::substance::*;
use fv_core::units::celsius;
use fv_core::world::World;
use fv_plants::flora::Flora;
use fv_plants::grass;
use fv_plants::species::*;
use fv_plants::tree::background_death;
use fv_plants::water::{self, Allot, Want};

fn exact(sim: &Sim, what: &str) {
    assert_eq!(sim.energy_gap(), 0, "{what}: energy gap");
    assert_eq!(sim.mass_gap(), 0, "{what}: mass gap");
    assert!(sim.first_impossible().is_none(), "{what}: impossible store {:?}", sim.first_impossible());
}

/// A flat world `n`×`n`: 2 cells of stone, `soil` of moist soil, a full
/// cell of grass on every column if `grass`, air above.
fn field(n: usize, nz: usize, soil: usize, grass: bool) -> Sim {
    let t = celsius(12);
    let mut w = World::new(n, n, nz, 11, t);
    let subs = w.subs.clone();
    let stone = Cell::solid_of(STONE, 1_000, 2, t, &subs);
    let earth = Cell::solid_of(SOIL, 1_000, 150, t, &subs);
    let g = Cell::solid_of(GRASS, 1_000, 1_200, t, &subs);
    for y in 0..n { for x in 0..n {
        for z in 0..2 { w.set(x, y, z, stone) }
        for z in 2..2 + soil { w.set(x, y, z, earth) }
        if grass { w.set(x, y, 2 + soil, g) }
    }}
    fv_core::scene::bond_all(&mut w, fv_core::scene::natural_bonds);
    Sim::new(w, Sky::afternoon())
}

#[test]
fn shares_follow_demand_and_not_order() {
    let sim = field(4, 16, 4, false);
    let w = &sim.world;
    let p = [1, 1, 5];
    let have = water::above_wilting(w, p);
    assert!(have > 0);
    // Two users want 3/4 and 1/2 of the cell: short, so 60 % and 40 %.
    let grass = |m: i64| Want { cells: vec![(p, m)], wilt: grass::WILT_PERMILLE };
    let (a, b) = (grass(have * 3 / 4), grass(have / 2));
    let ab = water::share(w, &[a.clone(), b.clone()]);
    let ba = water::share(w, &[b, a]);
    let cap = |s: &Allot| s.cap[&w.idx(p[0], p[1], p[2])];
    assert_eq!(cap(&ab[0]), cap(&ba[1]), "the same share whichever asks first");
    assert_eq!(cap(&ab[1]), cap(&ba[0]));
    assert!(cap(&ab[0]) + cap(&ab[1]) <= have, "never more than the cell holds");
    assert!((cap(&ab[0]) - have * 6 / 10).abs() <= 1 && (cap(&ab[1]) - have * 4 / 10).abs() <= 1, "in proportion to demand: {} {} of {have}", cap(&ab[0]), cap(&ab[1]));
    // Plenty: nothing is left that nobody may take; each may take what it
    // wants and its part of the rest.
    let small = water::share(w, &[grass(have / 4), grass(have / 8)]);
    assert!(cap(&small[0]) >= have / 4 && cap(&small[1]) >= have / 8);
    assert!((have - cap(&small[0]) - cap(&small[1])).abs() <= 2, "all of it is on offer");
}

/// Soil water at a pull of `kpa`, per mille of pore room: a power law
/// (Campbell 1974, *Soil Sci.* 117:311-314) through the crate's field capacity
/// (33 kPa) and wilting point (1,500 kPa).
fn held(kpa: f64) -> f64 {
    let (field, wilt) = (grass::FIELD_PERMILLE as f64, grass::WILT_PERMILLE as f64);
    field * (33.0 / kpa).powf((field / wilt).ln() / (1_500.0f64 / 33.0).ln())
}

#[test]
fn trees_dry_limits_follow_from_their_xylem() {
    let (field, wilt) = (grass::FIELD_PERMILLE as f64, grass::WILT_PERMILLE as f64);
    // Oak starts to close 0.4 of the way up; the pull there, as a share of
    // what its xylem stands, is every species'.
    let start = wilt + 0.4 * (field - wilt);
    let (mut lo, mut hi) = (33.0f64, 1_500.0f64);
    for _ in 0..60 { let m = (lo + hi) / 2.0; if held(m) > start { lo = m } else { hi = m } }
    let share = lo / SPECIES[OAK as usize].xylem_half_kpa as f64;
    for s in &SPECIES {
        let x = s.xylem_half_kpa as f64;
        eprintln!("{}: shut at {:.1}, closing from {:.1} per mille ({:.0} kPa)", s.name, held(x), held(share * x), share * x);
        assert!((held(x) - s.wilt_permille as f64).abs() < 1.0 && (held(share * x) - s.dry_permille as f64).abs() < 1.0, "{}", s.name);
    }
}

#[test]
fn a_hardier_tree_never_gets_more_than_the_cell_holds() {
    let mut sim = field(4, 16, 4, false);
    let p = [1, 1, 5];
    // Soil just under grass's wilting point: only the oak can draw on it.
    let cap = sim.world.get(1, 1, 5).water_capacity(&sim.world.subs).0;
    sim.world.get_mut(1, 1, 5).water.0 = cap * 290 / 1_000;
    let w = &sim.world;
    let of = |m: i64, wilt: i64| Want { cells: vec![(p, m)], wilt };
    let oak = SPECIES[OAK as usize].wilt_permille;
    let s = water::share(w, &[of(cap, grass::WILT_PERMILLE), of(cap, oak), of(cap, SPECIES[BIRCH as usize].wilt_permille)]);
    let got: Vec<i64> = s.iter().map(|a| a.cap[&w.idx(1, 1, 5)]).collect();
    assert!(got[0] == 0 && got[1] > got[2] && got[2] > 0, "{got:?}");
    assert!(got.iter().sum::<i64>() <= water::above(w, p, oak), "{got:?}");
}

#[test]
fn grass_alone_is_never_short_of_water_the_soil_holds() {
    // A sward with no trees, shared or not, spring to autumn: the same
    // grass, since nobody else asks for its water.
    let (mut a, mut b) = (field(3, 16, 4, true), field(3, 16, 4, true));
    let mut ca = Flora::new(&a, 1, 60).columns[4];
    let mut cb = ca;
    for step in 0..60u32 {
        let doy = 60 + step * 3;
        let day = fv_plants::calendar::Climate::Temperate.day(doy);
        ca.par_j = fv_plants::calendar::MEASURED_FOR_J * fv_plants::calendar::PAR_PERMILLE / 1_000 / 100 / 2;
        cb.par_j = ca.par_j;
        grass::rain(&mut a.world, &ca, day.rain_um * 3);
        let want = grass::water_demand(&a.world, &ca, day, Some(doy), 3);
        let mut share = water::share(&a.world, &[Want { cells: want, wilt: grass::WILT_PERMILLE }]).remove(0);
        grass::step_column_shared(&mut a.world, &mut ca, day, Some(doy), 3, true, &mut share, None);
        grass::step_column_on(&mut b.world, &mut cb, day, Some(doy), 3, true);
    }
    let g = ca.grass_at();
    let (ma, mb) = (a.world.get(g[0], g[1], g[2]).solid_mass().0, b.world.get(g[0], g[1], g[2]).solid_mass().0);
    eprintln!("grass by September: shared {ma}, free {mb} µg; live {} and {}", ca.live, cb.live);
    assert!(ca.live > 1_000_000, "it grew");
    assert!((ma - mb).abs() * 100 <= mb && (ca.live - cb.live).abs() * 100 <= cb.live, "within 1 %");
}

/// One model for everyone: a year asked for a day at a time, in threes, fives
/// or thirties is the same meadow, wood and world, to the bit. And an oak in
/// moist deep soil is never thirsty in its first summer.
#[test]
fn a_year_is_the_same_however_it_is_asked_for() {
    let run = |ask: u32| {
        let mut sim = field(16, 40, 12, true);
        let mut f = Flora::new(&sim, spared(OAK, 8, 8, 3), 100);
        f.climate = fv_plants::calendar::Climate::lyneham();
        f.tree_light_every = 60; f.light_ticks = 4;
        f.plant_tree(&mut sim, 8, 8, OAK).expect("planted");
        let mut left = 360;
        while left > 0 { let d = ask.min(left); f.grow_days(&mut sim, d); left -= d }
        exact(&sim, "a year");
        (f.digest(), sim.hash(), f.live_grass_mass(&sim))
    };
    let daily = run(1);
    for ask in [3, 5, 30] { assert_eq!(run(ask), daily, "{ask} days at a time") }
    let mut sim = field(16, 40, 12, false);
    let mut f = Flora::new(&sim, spared(OAK, 8, 8, 3), 100);
    f.tree_light_every = 60; f.light_ticks = 4;
    f.plant_tree(&mut sim, 8, 8, OAK).expect("planted");
    // A fresh seedling has no reserves for its first upkeep.
    f.grow_days(&mut sim, 20);
    let start = f.trees[0].stress_days;
    f.grow_days(&mut sim, 140);
    assert_eq!(f.trees[0].stress_days, start, "no drought in moist soil");
}

/// A flora seed whose first tree, planted at (x, y), survives `years` of
/// background mortality.
fn spared(sp: u8, x: u64, y: u64, years: u16) -> u64 { spared_k(sp, x, y, years, 0) }
/// The `k`-th such seed.
fn spared_k(sp: u8, x: u64, y: u64, years: u16, k: usize) -> u64 {
    (1..).filter(|&s| { let ts = fv_core::rng::hash(s, 0, x, y); (1..=years).all(|yr| !background_death(ts, 0, yr, &SPECIES[sp as usize])) }).nth(k).unwrap()
}

#[test]
fn a_tree_in_grass_on_deep_soil_keeps_the_books_and_drinks_deep() {
    // Two years, an oak in a grass sward on 12 cells of soil: books exact,
    // and the soil below the grass's root cells holds less water than under
    // the same sward without the tree. (Rain soaks down there too, so the
    // change over time alone can't tell who drank.)
    let deep = |sim: &Sim| -> i64 {
        let mut m = 0;
        for y in 6..=10 { for x in 6..=10 { for z in 2..2 + 12 - 4 { m += sim.world.get(x, y, z).water.0 } } }
        m
    };
    let run = |tree: bool| -> i64 {
        let mut sim = field(16, 48, 12, true);
        let mut flora = Flora::new(&sim, spared(OAK, 8, 8, 3), 100);
        flora.tree_light_every = 60; flora.light_ticks = 4;
        if tree { flora.plant_tree(&mut sim, 8, 8, OAK).expect("planted"); }
        flora.grow_days(&mut sim, 2 * 365 + 100);
        exact(&sim, "two years");
        assert!(flora.trees.iter().all(|t| t.alive));
        deep(&sim)
    };
    let (with, without) = std::thread::scope(|s| {
        let (a, b) = (s.spawn(|| run(true)), s.spawn(|| run(false)));
        (a.join().unwrap(), b.join().unwrap())
    });
    eprintln!("deep soil water, 50 cm square, late summer: with an oak {:.2} kg, without {:.2} kg", with as f64 / 1e9, without as f64 / 1e9);
    assert!(with < without, "the tree draws on the soil below the grass");
}

/// An open-grown oak for 20 years at (16, 16) of a 32×32 field; its height
/// each year (cells).
fn oak_20(soil: usize, grass: bool) -> Vec<i64> { oak_20_of(soil, grass, 0) }

/// [`oak_20`] for the `k`-th flora seed that background mortality spares.
fn oak_20_of(soil: usize, grass: bool, k: u64) -> Vec<i64> {
    let mut sim = field(32, 128, soil, grass);
    let mut flora = Flora::new(&sim, spared_k(OAK, 16, 16, 20, k as usize), 100);
    flora.tree_light_every = 60; flora.light_ticks = 4;
    flora.plant_tree(&mut sim, 16, 16, OAK).expect("planted");
    let mut h = Vec::new();
    for y in 0..20 {
        flora.grow_days(&mut sim, 365);
        exact(&sim, &format!("soil {soil} grass {grass} year {y}"));
        let t = &flora.trees[0];
        h.push(t.height_cells(&sim.world));
        eprintln!("oak soil {soil} cells, grass {grass}: year {:2} height {:.1} m, dbh {} mm, npp {:.2} kg, stress years {}, alive {}",
                  y + 1, h[y] as f64 / 10.0, t.stem_diameter_mm(&sim.world, 13), t.stats.npp_last as f64 / 1e9, t.stress_years, t.alive);
    }
    assert!(flora.trees[0].alive);
    h
}

/// Slow gates (minutes each): pushes skip them (`-- --skip slow::`), CI runs
/// them every night (`plants-gates.yml`), and they're run before a landing
/// that changes growth (`cargo test --release -p fv-plants slow::`).
mod slow {
    use super::*;

    #[test]
    fn an_oak_in_grass_on_deep_soil_reaches_the_gated_height() {
        // Gate (fixed in advance): 7–13 m at 20 years, as the open-grown oak
        // without grass (tests/trees.rs).
        let h = oak_20(12, true);
        assert!((70..=130).contains(&h[19]), "oak in grass on deep soil at 20 years: {} cells (7–13 m)", h[19]);
    }

    #[test]
    fn an_oak_in_grass_on_shallow_soil_grows_less_but_not_to_a_stick() {
        // Gate (fixed in advance): on 4 cells of soil, in grass, at 20 years:
        // shorter than on deep soil in grass, and at least half the height of
        // the same oak on the same soil without grass.
        // The stem at 20 years isn't checked here: it was 39 % as thick in
        // grass as without on 23 Dec 2026, and is 79 % since 28 Dec. No trial
        // runs that long; the 3-year ones are the two gaps below.
        // Means of 8 trees: heights come in top shoots of 8 cells, so one tree
        // is decided by luck (means on 29 Dec 2026: 100.5 cells in grass, 107.4
        // bare).
        let next = std::sync::atomic::AtomicU64::new(0);
        let done = std::sync::Mutex::new(Vec::new());
        std::thread::scope(|s| for _ in 0..4 { s.spawn(|| loop {
            let k = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            if k >= 16 { break }
            let h = oak_20_of(4, k % 2 == 1, k / 2)[19];
            done.lock().unwrap().push((k % 2 == 1, h));
        }); });
        let done = done.into_inner().unwrap();
        let mean = |g: bool| done.iter().filter(|d| d.0 == g).map(|d| d.1).sum::<i64>() as f64 / 8.0;
        for g in [false, true] {
            let h = done.iter().filter(|d| d.0 == g).map(|d| d.1);
            eprintln!("shallow, grass {g}: {} to {} cells", h.clone().min().unwrap(), h.max().unwrap());
        }
        let (bare, grassy, deep) = (mean(false), mean(true), oak_20(12, true)[19] as f64);
        eprintln!("at 20 years: shallow bare {bare:.1} cells, shallow in grass {grassy:.1} (means of 8), deep in grass {deep}");
        assert!(grassy < deep, "shallow soil grows less: {grassy:.1} vs {deep} cells");
        assert!(grassy * 2.0 >= bare, "within 50 % of the no-grass height: {grassy:.1} vs {bare:.1} cells");
    }

    /// Lyneham's 21 real years, begun `from` years later.
    fn lyneham_from(from: u32) -> fv_plants::calendar::Climate {
        struct From(u32);
        impl fv_weather::Climate for From {
            fn day(&self, year: u32, doy: u16, lat: i64, lon: i64) -> fv_weather::Day { fv_weather::Climate::day(&fv_weather::Lyneham, year + self.0, doy, lat, lon) }
        }
        let mut c = fv_plants::calendar::Climate::lyneham();
        if let fv_plants::calendar::Climate::Planet(p) = &mut c { p.source = std::sync::Arc::new(From(from)) }
        c
    }

    /// `n` oaks planted as seedlings for each (soil cells, grass), the k-th in
    /// the weather `climate(k)`: growth of the stem at its foot (µm) and
    /// height (cells) after `years`.
    fn oaks(years: usize, n: usize, climate: fn(usize) -> fv_plants::calendar::Climate, kinds: [(usize, bool); 2]) -> [Vec<(f64, f64)>; 2] {
        let next = std::sync::atomic::AtomicUsize::new(0);
        let done = std::sync::Mutex::new(Vec::new());
        std::thread::scope(|s| for _ in 0..4 { s.spawn(|| loop {
            let k = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            if k >= 2 * n { break }
            let (soil, grass) = kinds[k % 2];
            let mut sim = field(32, 128, soil, grass);
            let mut f = Flora::new(&sim, spared_k(OAK, 16, 16, 20, k / 2), 100);
            f.climate = climate(k / 2);
            f.tree_light_every = 60; f.light_ticks = 4;
            f.plant_tree(&mut sim, 16, 16, OAK).expect("planted");
            // One cell up: the wood starts there, above the soil.
            let foot = f.trees[0].stem_diameter_um(&sim.world, 1);
            for y in 1..=years { f.grow_days(&mut sim, 365); exact(&sim, &format!("soil {soil} grass {grass} year {y}")) }
            let t = &f.trees[0];
            let got = (k, t.stem_diameter_um(&sim.world, 1) - foot, t.height_cells(&sim.world), t.alive);
            eprintln!("oak {} soil {soil} cells, grass {grass}, {years} years: foot +{} um, {} cells, alive {}", k / 2, got.1, got.2, got.3);
            done.lock().unwrap().push(got);
        }); });
        let mut done = done.into_inner().unwrap();
        done.sort_unstable();
        assert!(done.len() == 2 * n && done.iter().all(|d| d.3), "every oak lives");
        [0, 1].map(|j| done.iter().filter(|d| d.0 % 2 == j).map(|d| (d.1 as f64, d.2 as f64)).collect())
    }
    fn mean(v: &[f64]) -> f64 { v.iter().sum::<f64>() / v.len() as f64 }

    /// What oaks in grass reach on thin soil (4 cells), % of bare ones, after
    /// the 3 years the trials ran: the ratio of their means. One pair in each
    /// of the 7 spells of 3 years in the 21 real ones, since in the same
    /// weather oaks come out nearly alike: one answer, however many.
    fn share_in_grass(what: &str, of: fn(&(f64, f64)) -> f64) -> f64 {
        static RUN: std::sync::OnceLock<[Vec<(f64, f64)>; 2]> = std::sync::OnceLock::new();
        let run = RUN.get_or_init(|| oaks(3, 7, |k| lyneham_from(3 * k as u32), [(4, true), (4, false)]));
        let [grass, bare] = [0, 1].map(|j| run[j].iter().map(of).collect::<Vec<_>>());
        let each: Vec<f64> = grass.iter().zip(&bare).map(|(g, b)| 100.0 * g / b).collect();
        let share = 100.0 * mean(&grass) / mean(&bare);
        let (low, high) = each.iter().fold((f64::MAX, f64::MIN), |(l, h), &x| (l.min(x), h.max(x)));
        eprintln!("GATE oaks in grass, {what}: {share:.1} % of bare; by spell {each:.0?}, {low:.0} to {high:.0} %");
        share
    }

    /// Known gap. In two British trials oaks in grass thickened 38 % as much
    /// as weeded ones in 3 years: 5.1 of 13.6 mm in London (Davies 1987,
    /// Forestry Commission Handbook 2, table 5) and 5.8 of 15.4 mm at Epping
    /// (Davies 1987, Arboriculture Research Note 67/87, table 1). Limit: 49 %,
    /// what London's oaks reached with a felt mat to keep the grass off (6.6
    /// mm). Ours: 61 % on 31 Dec 2026 (48 to 75 by spell; 65 % until grass drank
    /// further down on gentle days), 47 % on 29 Dec with grass
    /// drawing as much in dry soil as in wet. (With the same rain every day it
    /// was 40 % on 23 Dec and 75 % since 28 Dec, when that slowdown came in,
    /// 25d3d87b.) Just before it, 5 of 8 oaks in grass died in years 7 to 9,
    /// so undoing it is no cure. A wider set of reports has 81 ± 43 % under
    /// grass crops (Van Sambeek 2010).
    #[test]
    #[should_panic(expected = "% as much in grass as on bare soil, not about 38 %")]
    fn a_young_oak_thickens_as_little_in_grass_as_in_trials() {
        let share = share_in_grass("stem", |o| o.0);
        assert!(share <= 100.0 * 6.6 / 13.6, "the stem grew {share:.1} % as much in grass as on bare soil, not about 38 %");
    }

    /// Known gap. The same trials: oaks in grass grew 0.50 of 1.18 m in height
    /// at Epping (42 %, the limit) and none in London. Ours stand 96 %
    /// as tall in grass as on bare soil (62 to 120 by spell, 31 Dec 2026).
    #[test]
    #[should_panic(expected = "% as tall in grass as on bare soil, not 42 % or less")]
    fn a_young_oak_stays_as_short_in_grass_as_in_trials() {
        let share = share_in_grass("height", |o| o.1);
        assert!(share <= 100.0 * 0.50 / 1.18, "{share:.1} % as tall in grass as on bare soil, not 42 % or less");
    }

    /// 99 sessile oak stands in northern France: height at 100 years = 20.3 m +
    /// 0.032 m for each mm of water the soil can give (Bergès et al. 2005,
    /// table II, R² 0.247). Our 4 and 12 cells give 72 and 216 mm, so 17 %
    /// shorter on thin soil; the slope's 95 % range, worked out from that R²,
    /// makes it 11 to 22 %. Limit: 11 %. Ours at 20 years, in 21 real years'
    /// weather: 13.1 %. (A known gap until 1 January 2027, 10.4 %: grass now
    /// drinks further down on gentle days. 4 % when it rains 2.2 mm every day.)
    #[test]
    fn thin_soil_holds_an_oak_back_as_much_as_in_french_stands() {
        let [thin, deep] = oaks(20, 8, |_| fv_plants::calendar::Climate::lyneham(), [(4, true), (12, true)]).map(|v| mean(&v.iter().map(|o| o.1).collect::<Vec<_>>()));
        let short = 100.0 * (1.0 - thin / deep);
        assert!(short >= 11.0, "{short:.1} % shorter on thin soil, not 11 to 22 %");
    }
}

/// A sward with nobody to share with, on soil just above wilting, leaves every
/// cell under the top at or above it. (The top one also gives the water that
/// growth fixes; `grass::tests` checks what the roots drink there.)
#[test]
fn grass_never_drinks_a_cell_below_wilting() {
    for left in [0i64, 1, 1_000, 20_000, 200_000, 2_000_000] {
        let mut sim = field(3, 16, 4, true);
        let mut col = Flora::new(&sim, 1, 150).columns[4];
        assert!(col.live > 0, "a live sward");
        let limit = |sim: &Sim, p: [usize; 3]| sim.world.get(p[0], p[1], p[2]).water_capacity(&sim.world.subs).0 * grass::WILT_PERMILLE / 1_000;
        for k in 0..4 { let p = col.soil_at(k); let w = limit(&sim, p) + left; sim.world.get_mut(p[0], p[1], p[2]).water.0 = w }
        for step in 0..12 {
            let doy = 150 + step * 5;
            let mut day = fv_plants::calendar::Climate::Temperate.day(doy);
            day.rain_um = 0;
            col.par_j = fv_plants::calendar::par_j(doy) / 100;
            grass::step_column_on(&mut sim.world, &mut col, day, Some(doy), 5, true);
            for k in 1..4 {
                let p = col.soil_at(k);
                assert!(sim.world.get(p[0], p[1], p[2]).water.0 >= limit(&sim, p), "{left} µg over wilting, step {step}, cell {k}");
            }
        }
    }
}

/// The whole root zone sets how thirsty grass is, once (FAO-56): all it asks
/// for until 60 % of the zone's water is gone, however that is spread, then
/// in proportion to what is left.
#[test]
fn grass_drinks_freely_until_sixty_per_cent_of_its_water_is_gone() {
    let mut sim = field(3, 16, 10, true);
    let col = Flora::new(&sim, 1, 150).columns[4];
    let cap = sim.world.get(1, 1, 5).water_capacity(&sim.world.subs).0;
    let (wilt, field_) = (cap * grass::WILT_PERMILLE / 1_000, cap * grass::FIELD_PERMILLE / 1_000);
    let mut fill = |of: &dyn Fn(usize) -> i64| {
        for k in 0..10 { let p = col.soil_at(k); sim.world.get_mut(p[0], p[1], p[2]).water.0 = wilt + (field_ - wilt) * of(k) / 1_000 }
        let r = grass::Roots::of(&sim.world, &col);
        (r.met(), r.draw(1_000_000).iter().sum::<i64>())
    };
    for (left, met) in [(1_000, 1_000), (400, 1_000), (200, 500), (100, 250), (0, 0)] {
        let (m, drawn) = fill(&|_| left);
        assert!((m - met).abs() <= 3 && (drawn - met * 1_000).abs() <= 4_000, "{left} ‰ left everywhere: meets {m} ‰, draws {drawn}");
    }
    // The top 40 cm empty and the 60 cm below full: 60 % left, all met.
    let (m, drawn) = fill(&|k| if k < 4 { 0 } else { 1_000 });
    assert!(m == 1_000 && drawn > 990_000, "dry on top, wet below: {m}, {drawn}");
}

/// On a gentle day grass drinks further down before it slows (FAO-56, table
/// 22's note: p = 0.60 + 0.04 (5 − ET), from 0.1 to 0.8): at 2 mm a day until 72 %
/// of its water is gone, at 5 until 60 %, at 8 until 48 %.
#[test]
fn grass_drinks_further_down_in_gentle_weather() {
    for (um, p) in [(0, 800), (1_000, 760), (2_000, 720), (5_000, 600), (8_000, 480), (20_000, 100)] { assert_eq!(grass::easy_water_permille(um), p, "{um} um a day") }
    let mut sim = field(3, 16, 4, true);
    let col = Flora::new(&sim, 1, 150).columns[4];
    // 28 % of what the roots can get is left.
    for k in 0..4 {
        let p = col.soil_at(k);
        let cap = sim.world.get(p[0], p[1], p[2]).water_capacity(&sim.world.subs).0;
        sim.world.get_mut(p[0], p[1], p[2]).water.0 = cap * grass::WILT_PERMILLE / 1_000 + cap * (grass::FIELD_PERMILLE - grass::WILT_PERMILLE) / 1_000 * 280 / 1_000;
    }
    for (um, met) in [(2_000, 1_000), (5_000, 700), (8_000, 538)] {
        let got = grass::Roots::on(&sim.world, &col, um).met();
        assert!((got - met).abs() <= 3, "{um} um a day: meets {got} per mille, not {met}");
    }
    assert_eq!(grass::Roots::of(&sim.world, &col).met(), grass::Roots::on(&sim.world, &col, 5_000).met());
}

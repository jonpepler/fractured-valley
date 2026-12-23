//! Grass through the year: a summer sward carries standing dead, browns in
//! autumn as days shorten, and is mostly straw in midwinter. Bands fixed in
//! advance from temperate grassland data (standing dead ~15–35 % in summer;
//! mostly dead by midwinter in a cold-winter climate).

use fv_core::rad::Sky;
use fv_core::scene::valley;
use fv_core::sim::Sim;
use fv_plants::flora::Flora;
use fv_plants::grass;

#[test]
fn day_length_at_50n_is_sensible() {
    assert!((grass::day_minutes(172) - 980).abs() < 20, "midsummer ~16.3 h");
    assert!((grass::day_minutes(355) - 475).abs() < 20, "midwinter ~7.9 h");
    assert!((grass::day_minutes(265) - 12 * 60).abs() < 40, "equinox ~12 h");
}

#[test]
fn turnover_and_senescence_rates() {
    // Summer: leaf turnover alone (~1/60 per day).
    assert_eq!(grass::dying(6_000_000, 20_000, Some(180), false, 1, i64::MAX), 100_020);
    // Late October at 50° N (day ~10.5 h): turnover plus autumn senescence.
    let oct = grass::dying(6_000_000, 10_000, Some(298), false, 1, i64::MAX);
    assert!(oct > 150_000 && oct < 300_000, "{oct}");
    // Turnover never outruns the new growth that replaces it.
    assert_eq!(grass::dying(6_000_000, 20_000, Some(180), false, 1, 30_000), 30_000);
    // Drought adds dieback; never more than all of it.
    assert!(grass::dying(6_000_000, 20_000, Some(180), true, 1, i64::MAX) > 250_000);
    assert_eq!(grass::dying(6_000_000, 0, Some(355), true, 1_000, i64::MAX), 6_000_000);
}

fn meadow_year() -> std::collections::BTreeMap<u32, i64> {
    let v = valley(7, 24, 24, 1_200);
    let mut sim = Sim::new(v.world, Sky::afternoon());
    let mut flora = Flora::new(&sim, 7, 60);
    let share = |f: &Flora, s: &Sim| f.live_grass_mass(s) * 1_000 / f.grass_mass(s).max(1);
    let mut at = std::collections::BTreeMap::new();
    let mut doy = 60;
    while doy < 60 + 365 {
        flora.grow_days(&mut sim, 5);
        doy += 5;
        at.insert(doy % 365, share(&flora, &sim));
        assert_eq!(sim.energy_gap(), 0);
        assert_eq!(sim.mass_gap(), 0);
    }
    assert!(sim.first_impossible().is_none());
    at
}

fn near(at: &std::collections::BTreeMap<u32, i64>, d: u32) -> i64 { *at.range(d..).next().unwrap().1 }

#[test]
fn a_meadow_browns_in_autumn_and_is_straw_in_midwinter() {
    let at = meadow_year();
    let (jul, aug, oct, jan) = (near(&at, 195), near(&at, 225), near(&at, 300), near(&at, 15));
    eprintln!("live share ‰: Jul {jul}, Aug {aug}, late Oct {oct}, mid Jan {jan}");
    assert!(oct + 100 <= aug, "browns in autumn: Aug {aug} → Oct {oct}");
    assert!(jan <= 500, "mostly straw in midwinter: {jan} ‰ live");
}

/// The band is the physics target. The sward meets it once grass absorbs the
/// light it should: with today's GRASS optics it takes in ~5× too little, so
/// leaf turnover is held to its slow new growth (~7 % standing dead).
#[test]
#[ignore = "known gap: grass absorbs ~5x too little light; owner WO25; fix: foliage optics"]
fn a_summer_sward_carries_standing_dead() {
    let at = meadow_year();
    let jul = near(&at, 195);
    assert!((600..=880).contains(&jul), "summer sward carries standing dead: {jul} ‰ live");
}

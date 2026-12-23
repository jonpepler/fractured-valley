//! Grass through the year: a summer sward carries standing dead, browns in
//! autumn as days shorten, and is mostly straw in midwinter. Bands fixed in
//! advance from temperate grassland data (standing dead ~15–35 % in summer;
//! mostly dead by midwinter in a cold-winter climate).

use fv_core::cell::Cell;
use fv_core::rad::Sky;
use fv_core::scene::valley;
use fv_core::sim::Sim;
use fv_core::substance::{SOIL, STONE};
use fv_core::units::celsius;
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

/// Each species leafs out on its own measured date, and its crown fills
/// over days, not at once. Dates: day 111 ± 6 for early trees (birch), 124 ±
/// 5 for late ones (oak), Europe 1951–2016 (Geng et al. 2020, PEP725). From
/// budburst to 90 % of leaf growth takes about 11 days at Hubbard Brook; the
/// gate, fixed beforehand: dates within 5 days, 7–16 days to fill.
#[test]
fn birch_leafs_out_before_oak_and_crowns_fill_over_days() {
    use fv_plants::species::{BIRCH, OAK};
    let mut days = Vec::new();
    for (species, date) in [(BIRCH, 111), (OAK, 124)] {
        let g = fv_plants::nursery::grow_bare(species, 5, 1);
        let mut w = fv_core::world::World::new(32, 32, 72, 3, celsius(8));
        let subs = w.subs.clone();
        for y in 0..32 { for x in 0..32 {
            for z in 0..2 { w.set(x, y, z, Cell::solid_of(STONE, 1_000, 2, celsius(8), &subs)) }
            for z in 2..10 { w.set(x, y, z, Cell::solid_of(SOIL, 1_000, 150, celsius(8), &subs)) }
        }}
        let mut sim = Sim::new(w, Sky::afternoon());
        let mut f = Flora::new(&sim, 1, 60);
        f.step_days = 1;
        f.transplant(&mut sim, &g, 16, 16).expect("transplanted");
        let mut leaves = Vec::new();
        for _ in 60..175 { f.grow_days(&mut sim, 1); leaves.push(f.trees[0].leaf_mass(&sim.world)) }
        assert_eq!((sim.energy_gap(), sim.mass_gap()), (0, 0));
        assert_eq!(f.tally.undone, 0);
        // The crown the spring makes: its leaves three weeks after leaf-out.
        let out = leaves.iter().position(|&m| m > 0).expect("it leafs out");
        let crown = leaves[(out + 21).min(leaves.len() - 1)];
        let most = leaves.iter().position(|&m| m * 10 >= crown * 9).unwrap();
        let (out_doy, fill) = (60 + out as i64, (most - out) as i64);
        eprintln!("{}: out on day {out_doy} ({} g of {} g), 90 % after {fill} days", fv_plants::species::SPECIES[species as usize].name, leaves[out] / 1_000_000, crown / 1_000_000);
        assert!((out_doy - date).abs() <= 5, "leafs out on day {out_doy}, measured {date}");
        assert!((7..=16).contains(&fill), "90 % of its crown after {fill} days");
        days.push(out_doy);
    }
    assert!((7..=21).contains(&(days[1] - days[0])), "oak one to three weeks after birch: {days:?}");
}

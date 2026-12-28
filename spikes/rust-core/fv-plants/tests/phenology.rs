//! Grass through the year: a summer sward carries standing dead, browns in
//! autumn as days shorten, and is mostly straw in midwinter. Bands fixed in
//! advance from temperate grassland data (standing dead ~15–35 % in summer;
//! mostly dead by midwinter in a cold-winter climate).

use fv_core::cell::Cell;
use fv_core::rad::Sky;
use fv_core::scene::valley;
use fv_core::sim::Sim;
use fv_core::substance::{GRASS, SOIL, STONE};
use fv_core::units::celsius;
use fv_plants::calendar;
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
    assert_eq!(grass::dying(6_000_000, 20_000, Some(180), false, 1), 100_020);
    // Late October at 50° N (day ~10.5 h): turnover plus autumn senescence.
    let oct = grass::dying(6_000_000, 10_000, Some(298), false, 1);
    assert!(oct > 150_000 && oct < 300_000, "{oct}");
    // Drought adds dieback; never more than all of it.
    assert!(grass::dying(6_000_000, 20_000, Some(180), true, 1) > 250_000);
    assert_eq!(grass::dying(6_000_000, 0, Some(355), true, 1_000), 6_000_000);
}

fn meadow_year() -> std::collections::BTreeMap<u32, i64> {
    let v = valley(7, 24, 24, 1_200);
    let mut sim = Sim::new(v.world, Sky::afternoon());
    let mut flora = Flora::new(&sim, 7, 60);
    // Alive, of what stands. Litter lying on the ground isn't counted: the
    // grassland harvests that tell them apart (US IBP, ORNL DAAC guides
    // NPP_OSG and NPP_BRD) pick litter up apart from the clipped plants.
    let share = |f: &Flora, s: &Sim| f.live_grass_mass(s) * 1_000 / (f.grass_mass(s) - f.columns.iter().map(|c| c.litter).sum::<i64>()).max(1);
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

/// Live grass, and all of it, g/m², every 5 days for 20 years of Lyneham's
/// weather from 31 March 1962: (year, day of year, live, all). A meadow of
/// 24 × 24 cells on `soil` cells of soil, or the valley scene's thin-soiled
/// slope. Starts from an end-of-March sward as harvested, 68 g/m² alive
/// (Beacon Hill, 30 March 1972).
fn twenty_years(soil: Option<usize>) -> Vec<(u32, u32, i64, i64)> {
    // 68 g/m² on a 10 cm cell is 680 mg, 136 ‰ of a full cell (5 g).
    let sward = |subs: &[fv_core::substance::Substance]| Cell::solid_of(GRASS, 136, grass::LIVE_MOISTURE, celsius(8), subs);
    let mut sim = if let Some(soil) = soil {
        let mut w = fv_core::world::World::new(24, 24, 32, 11, celsius(8));
        let subs = w.subs.clone();
        for y in 0..24 { for x in 0..24 {
            for z in 0..2 { w.set(x, y, z, Cell::solid_of(STONE, 1_000, 2, celsius(8), &subs)) }
            for z in 2..2 + soil { w.set(x, y, z, Cell::solid_of(SOIL, 1_000, 150, celsius(8), &subs)) }
            w.set(x, y, 2 + soil, sward(&subs));
        }}
        Sim::new(w, Sky::afternoon())
    } else {
        let mut v = valley(7, 24, 24, 1_200);
        let subs = v.world.subs.clone();
        let w = &mut v.world;
        for z in 0..w.nz { for y in 0..w.ny { for x in 0..w.nx {
            if w.get(x, y, z).substance == GRASS { w.set(x, y, z, sward(&subs)) }
        }}}
        Sim::new(v.world, Sky::afternoon())
    };
    let mut flora = Flora::new(&sim, 7, 89);
    flora.climate = calendar::Climate::lyneham();
    let area = flora.columns.iter().filter(|c| c.has_grass(&sim.world)).count() as i64;
    let mut out = Vec::new();
    for _ in 0..20 * 73 {
        flora.grow_days(&mut sim, 5);
        let g = |m: i64| m / 1_000_000 * 100 / area;
        out.push((flora.year(), flora.doy(), g(flora.live_grass_mass(&sim)), g(flora.grass_mass(&sim))));
        assert_eq!((sim.energy_gap(), sim.mass_gap()), (0, 0));
    }
    assert!(sim.first_impossible().is_none());
    out
}

/// Perennial grass comes through a temperate winter: on 30 March about a
/// fifth of the last summer's peak is alive (68 of 355 g/m² at Beacon Hill,
/// chalk grassland at 51° N; Williamson & Pitman 2014, ORNL DAAC 204), among
/// standing straw. (WO32, 23 Dec 2026: a year's film ended on bare soil, 3 %
/// of the grass alive.) The gate: 13–27 % of the peak, the mean of 19 winters
/// of real weather, on flat ground with 1.2 m of soil, whose peak is like
/// Beacon Hill's (lead, 24 Dec).
#[test]
fn a_meadow_comes_through_the_winter() {
    let look = |at: &[(u32, u32, i64, i64)]| -> (Vec<i64>, i64) {
        let live = |y: u32, d: u32| at.iter().find(|a| (a.0, a.1 >= d) == (y, true)).unwrap().2;
        let peak = |y: u32| at.iter().filter(|a| a.0 == y).map(|a| a.2).max().unwrap();
        // The record's dates are Beacon Hill's own (year 10 is 1972).
        eprintln!("live grass, g/m2, against Beacon Hill's: 30 March 1972 {} (68), 2 June {} (198: WATCH, too high), peak {} (355)", live(10, 89), live(10, 152), peak(10));
        let share: Vec<i64> = (0..19).map(|y| live(y + 1, 89) * 1_000 / peak(y)).collect();
        let mean = share.iter().sum::<i64>() / 19;
        eprintln!("alive on 30 March, per mille of the last peak: mean {mean}, by year {share:?}");
        (share, mean)
    };
    let (flat, slope) = std::thread::scope(|s| { let (a, b) = (s.spawn(|| twenty_years(Some(12))), s.spawn(|| twenty_years(None))); (a.join().unwrap(), b.join().unwrap()) });
    let (_, mean) = look(&flat);
    assert!((130..=270).contains(&mean), "{mean} per mille of the peak alive at winter's end");
    let winter: Vec<_> = flat.iter().filter(|a| (89..94).contains(&a.1)).collect();
    let (live, all) = (winter.iter().map(|a| a.2).sum::<i64>(), winter.iter().map(|a| a.3).sum::<i64>());
    let dead = |y: u32, d: u32| { let a = flat.iter().find(|a| (a.0, a.1 >= d) == (y, true)).unwrap(); a.3 - a.2 };
    eprintln!("DEAD 30 March 1972 {} (507), 2 June {} (372: `june_holds_no_more_dead_grass_than_beacon_hill`)", dead(10, 89), dead(10, 152));
    let year = || flat.iter().filter(|a| (a.0, a.1) >= (10, 89) && (a.0, a.1) <= (11, 113));
    eprintln!("30 March 1972 to 24 April 1973: live and dead at most {} (773), dead {} to {}, mean {}", year().map(|a| a.3).max().unwrap(), year().map(|a| a.3 - a.2).min().unwrap(), year().map(|a| a.3 - a.2).max().unwrap(), year().map(|a| a.3 - a.2).sum::<i64>() / year().count() as i64);
    // Within two standard errors of the harvest. Beacon Hill's guide gives
    // none, so they come from another grassland clipped the same way
    // (Osage, ungrazed tallgrass prairie, spring 1970: Risser 2014, ORNL
    // DAAC 211, the guide's sample rows): between 0.5 m² plots its dead matter
    // varied by 24, 39 and 46 % and its live and dead together by 24, 32
    // and 36 %, root mean square 37 and 31 %. For Beacon Hill's 20 quadrats
    // a date that is ±17 % and ±14 %. [U]: another grassland, bigger plots
    // (smaller ones vary more, which would widen this).
    // The rot rate was set from the mean of the two dates' dead matter, so
    // 507 is only partly a test of it; the year's most is not fitted.
    assert!((422..=592).contains(&dead(10, 89)), "{} g/m2 dead on 30 March 1972, not about 507", dead(10, 89));
    let most = year().map(|a| a.3).max().unwrap();
    assert!((666..=880).contains(&most), "at most {most} g/m2 live and dead, not about 773");
    eprintln!("dead by month from March 1972: {:?}", year().step_by(6).map(|a| (a.1, a.2, a.3 - a.2)).collect::<Vec<_>>());
    eprintln!("on 30 March, all years: {} g/m2 alive of {}", live / winter.len() as i64, all / winter.len() as i64);
    assert!(all - live > live, "straw stands through the winter");
    // Printed only: drought holds this thin soil's summer peak down, so the
    // same spring grass is a larger share of it.
    eprintln!("the thin-soiled slope:");
    look(&slope);
}

/// On 2 June 1972 the meadow holds no more dead grass than Beacon Hill's
/// 372 g/m² allows (two standard errors, ±17 %, from Osage's plots: see
/// above). It was a known gap until the engine evened out low sunlight, and it
/// passes by little. The live grass is still too much, some 280 against 198
/// [no limit yet]: growth per light is LINGRA's, for grass "optimally
/// provided with nutrients", and nothing here limits ours by nitrogen.
#[test]
fn june_holds_no_more_dead_grass_than_beacon_hill() {
    let flat = twenty_years(Some(12));
    let a = flat.iter().find(|a| (a.0, a.1 >= 152) == (10, true)).unwrap();
    let dead = a.3 - a.2;
    assert!((310..=434).contains(&dead), "{dead} g/m2 dead on 2 June 1972, not about 372");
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

/// [U]: the band has no source. Two sites that weigh standing dead apart from
/// litter differ widely: 96 % alive on 20 July 1970 at Bridger, Montana
/// (Weaver & Collins 2014, ORNL DAAC 205), 33 % on 1 June 1970 at Osage.
/// `THATCH_FALL_WARM_PER_100K` was fitted inside it.
#[test]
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

/// Fallen grass is drawn as litter, apart from what stands: the colour and
/// fill of a tuft don't change when more straw lies under it.
#[test]
fn litter_is_drawn_apart_from_what_stands() {
    let v = valley(7, 24, 24, 1_200);
    let mut sim = Sim::new(v.world, Sky::afternoon());
    let mut flora = Flora::new(&sim, 7, 60);
    flora.grow_days(&mut sim, 130);
    let leafy = fv_plants::foliage::leafy(&flora, &sim);
    let look = |c: &grass::Column| { let g = c.grass_at(); leafy.iter().find(|l| l.at == g.map(|v| v as i32)).copied() };
    let mut n = 0;
    for c in flora.columns.iter().filter(|c| c.has_grass(&sim.world)) {
        let g = c.grass_at();
        let all = sim.world.get(g[0], g[1], g[2]).solid_mass().0;
        let l = look(c).expect("grass has a look");
        let want = (c.litter * 255 / fv_plants::foliage::MATTED_UG).min(255);
        assert!((l.litter as i64 - want).abs() <= 8, "{want} of 255 lies, drawn as {}", l.litter);
        let full = sim.world.subs[GRASS as usize].full_mass.0;
        assert!((l.fill as i64 - ((all - c.litter) * 255 / full).clamp(8, 255)).abs() <= 8, "fill is of what stands");
        n += (l.litter > 0) as u32;
    }
    assert!(n > 100, "{n} tufts have litter in July");
}

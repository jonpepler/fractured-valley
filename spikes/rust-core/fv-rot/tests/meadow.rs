//! A model meadow's soil, year by year, beside what is known of real ones.
//! It isn't a copy of any: its starting soil is a round profile of ours, its
//! dead leaves and roots are the plants' worker's figures and all stay on it,
//! and how rot slows with depth (`kin::slower_with_depth`) is a guess. What it
//! shows rests on those three.

use fv_core::{cell::*, rad::Sky, sim::Sim, substance::{CELL_MM, FACE_MM2, SOIL}, units::*, world::World};
use fv_rot::{kin::DAY_MS, Rot, LIT_M, LIT_S};

mod real_days;

/// So many years under grass, then so many bare with nothing growing or falling.
/// Gives what is left in the top 20 cm after each bare year, of what the
/// grass left there: the share of what can rot, and of all, the inert part too.
///
/// 1.2 m of soil at 10 °C, kept moist, with 6 % organic matter at the top down
/// to 1 % [own]. Each year 700 g/m² of dead leaves (0.74 % nitrogen) falls on it
/// and 500 g/m² of roots (0.70 %) die, evenly in the top 40 cm: the plants'
/// worker's figures. Nothing washes or is carried down, and nothing is mown.
/// The books are checked every month.
fn run(green: usize, bare: usize) -> Vec<(f64, f64)> {
    let t = celsius(10);
    // Layers are told by the 10 cm; `k` cells make one.
    let k = (100 / CELL_MM) as usize;
    let cells = 12 * k;
    let mut w = World::new(1, 1, cells + 1, 1, t);
    let subs = w.subs.clone();
    for z in 0..cells {
        let permille = [60, 34, 22, 18, 13, 10][(cells - 1 - z) / (2 * k)];
        let mut c = Cell::solid_of(SOIL, 1000, 200, t, &subs);
        let all = c.solid_mass().0;
        let v = all * permille / 1_000 * 2 / 3;
        (c.solid[VOLATILE].0, c.solid[CHAR].0, c.solid[MINERAL].0) = (v, v / 2, all - v - v / 2);
        c.set_temperature(t, &subs);
        w.set(0, 0, z, c);
    }
    let sim0 = w.clone();
    let mut sim = Sim::new(w, Sky::NIGHT);
    let mut rot = Rot::new();
    rot.adopt_all(&sim);
    rot.set_covered([[0, 0]]); // a meadow is green all year
    // The soil's inert carbon, as char that rot has set apart.
    let inert_ug: Vec<f64> = (0..cells).map(|z| (sim0.get(0, 0, z).solid[CHAR].0 - rot.patches[&[0, 0, z]].rots_char as i64) as f64).collect();
    let inert = |z: usize| inert_ug[z];
    let rots = |r: &Rot, z: usize| { let p = &r.patches[&[0, 0, z]]; (p.organic() + p.rots_char as i64) as f64 };
    let top = |r: &Rot| ((10 * k..cells).map(|z| rots(r, z)).sum::<f64>(), (10 * k..cells).map(inert).sum::<f64>());
    let mineral = |r: &Rot| { let s = r.sums(); (s.nh4 + s.no3) as i64 + r.volatilised };
    let held = |r: &Rot| r.sums().n.iter().sum::<i128>() as i64;
    let (mut left, mut at_first) = (vec![], None);
    for year in 1..=green + bare {
        if year == green + 1 { rot.set_covered([]); at_first = Some(top(&rot)) }
        let (n, org) = (mineral(&rot), held(&rot));
        let mut brought = 0;
        for _ in 0..12 {
            let mut w = sim.world.clone();
            // Leaves on the top, roots all the way down to 40 cm.
            let fall = std::iter::once((cells - 1, 583_000 * FACE_MM2 / 10_000, 74)).chain((0..4 * k).map(|d| (cells - 1 - d, 104_000 * FACE_MM2 / 10_000 / k as i64, 70)));
            for (z, dry, n_permyriad) in fall.take(if year <= green { 4 * k + 1 } else { 0 }) {
                let mut c = *w.get(0, 0, z);
                // Grass's own make-up: 76 % volatile, 20 % char, 4 % ash.
                let (v, ch) = (dry * 76 / 100, dry / 5);
                c.solid[VOLATILE].0 += v;
                c.solid[CHAR].0 += ch;
                c.solid[MINERAL].0 += dry - v - ch;
                c.set_temperature(t, &subs);
                w.set(0, 0, z, c);
                let p = rot.patches.get_mut(&[0, 0, z]).unwrap();
                p.rots_char += ch as u32;
                let tough = v - v * 7 / 10;
                let tough_n = (v + ch) * 3 / 10 * 484 / 1_000 / 150;
                p.pool[LIT_M] += (v * 7 / 10) as u32;
                p.pool[LIT_S] += tough as u32;
                p.n[LIT_S] += tough_n as u32;
                p.n[LIT_M] += (dry * n_permyriad / 10_000 - tough_n) as u32;
                brought += dry * n_permyriad / 10_000;
            }
            sim = Sim::new(w, Sky::NIGHT);
            rot.advance(&mut sim, 365 * DAY_MS / 12);
            rot.check(&sim).unwrap();
            assert_eq!((sim.energy_gap(), sim.mass_gap(), sim.first_impossible()), (0, 0, None));
        }
        // What the soil gave is what it was brought and what it lost.
        assert_eq!(mineral(&rot) - n, brought - (held(&rot) - org), "year {year}");
        if let Some((r0, c)) = at_first { let r1 = top(&rot).0; left.push((r1 / r0, (r1 + c) / (r0 + c))) }
    }
    left
}

/// Thirty-one years of the plants' own grass on Lyneham's days (1962 to 1992), run once for
/// the tests below, and what each layer of its soil gained in carbon over the last twenty, % a
/// year: 0 to 30 cm, 30 to 50, 50 to 70, 70 to 100. (The first ten are left out, while microbes and
/// fresh litter build up from none.)
fn real_meadow() -> &'static (Vec<real_days::Year>, [f64; 4]) {
    static MEADOW: std::sync::OnceLock<(Vec<real_days::Year>, [f64; 4])> = std::sync::OnceLock::new();
    MEADOW.get_or_init(|| {
        let (_, years, _) = real_days::meadow(31, 1, real_days::BY_DEPTH);
        let gain = std::array::from_fn(|l| ((years[30].carbon[l] / years[10].carbon[l]).powf(0.05) - 1.0) * 100.0);
        (years, gain)
    })
}

/// A known gap, 25 December 2026, judged on real days since 1 January 2027: old grassland's
/// topsoil holds its carbon, and ours gains 0.19 % a year. On Park Grass at Rothamsted it
/// (0 to 23 cm, the mean of plots 3 and 14) neither gained nor lost, within 0.05 % a year
/// (Jenkinson, Poulton & Bryant 2008, table 3).
///
/// Not like for like: ours is 0 to 30 cm; plot 14 gets 96 kg of nitrogen a
/// hectare a year as nitrate of soda, with phosphorus, potassium and magnesium
/// (plot 3 nothing); and their hay is carted off twice a year, where ours all
/// stays. Nor is our grass ever short of nitrogen yet, so it leaves more than it might.
///
/// Until then this was asked of a meadow kept at 10 °C and moist all year, as none is:
/// there humus rots half as fast again as on real days, and it lost 0.37 to 0.50 %. The bound is
/// the same. (RothC on its own example's weather, 9.5 °C and 686 mm of rain, rots humus at 0.60 of
/// that meadow's pace; ours on Lyneham's days at 0.70 in the top 20 cm.)
#[test]
#[should_panic(expected = "a year in the topsoil")] // fv-soak/known-gaps/
fn a_real_meadows_topsoil_keeps_its_carbon() {
    let gain = real_meadow().1[0];
    assert!(gain.abs() <= 0.05, "{gain:+.3} % a year in the topsoil");
}

/// A known gap, 24 December 2026, judged on real days since 1 January 2027: the soil under
/// the same plots, below 23 cm, gained 0.12 to 0.30 % a year. Ours lost 0.03 to 0.21 until matter
/// was carried down ([`organic_matter_goes_down_as_fast_as_caesium_did`]); since, it gains by
/// layer 0.01, 0.05 and 0.09. It starts with some 1.7 times the carbon Park Grass has
/// down there (fv-core's `SOIL_ORGANIC`), which is the likeliest cause. The bounds are as they were: half the
/// least and half as much again as the most.
#[test]
#[should_panic(expected = "a year deeper down")] // fv-soak/known-gaps/
fn a_real_meadows_deep_soil_gains_carbon() {
    let gain = &real_meadow().1[1..];
    assert!(gain.iter().all(|c| (0.06..=0.45).contains(c)), "{gain:.2?} % a year deeper down");
}

/// The same soil under the plants' own grass on Lyneham's days (1962 to 1992), where it
/// dries in summer and is as warm as the season.
///
/// - **What it gives:** unfertilised English swards were given 40 to 90 kg of nitrogen a
///   hectare from April to September (Hatch, Jarvis & Philipps 1990, abstract only). Ours
///   gives that by the full model, and by [`Rot::quiet_release`], which is what ground
///   nobody tracks is to feed its grass by. Nothing was set to make it so.
/// - **What it keeps:** the topsoil doesn't run down, and deeper soil holds or gains, as
///   Park Grass's did (0.12 to 0.30 % a year below 23 cm; Jenkinson, Poulton & Bryant 2008).
///   Ours gains a little on top too: its grass is never short of nitrogen, and none of it
///   is mown or eaten. The bounds are our own: within a third of a per cent a year.
///   They say only that no layer runs down or runs away. How near it comes to Park Grass is asked by
///   [`a_real_meadows_topsoil_keeps_its_carbon`] and [`a_real_meadows_deep_soil_gains_carbon`], and it
///   isn't near enough. Before matter was carried down the topsoil gained 0.32 % a year and the
///   rest lost up to 0.21: that is what carrying it down cured, not the topsoil.
#[test]
fn a_meadow_in_real_weather_feeds_its_grass_and_keeps_its_carbon() {
    use real_days::mean;
    let (years, gain) = real_meadow();
    let (given, quiet) = (mean(years, 1, |y| y.given[0]), mean(years, 1, |y| y.quiet[0]));
    eprintln!("nitrogen given April to September: {given:.0} kg/ha, {quiet:.0} by quiet_release; carbon by layer {gain:+.2?} % a year over the last twenty; humus at {:.2} of its pace at 10 °C and moist", mean(years, 1, |y| y.pace[0]));
    assert!((40.0..=90.0).contains(&given) && (40.0..=90.0).contains(&quiet), "{given:.0} and {quiet:.0} kg/ha");
    assert!(gain.iter().all(|g| (-0.05..=0.33).contains(g)), "{gain:+.2?} % a year");
}

/// A column of soil, `rich` ‰ organic in its top cell of 10 cm and `poor` under it, and
/// what each 10 cm holds that can rot (µg), after `days`, stepped by `step` ms.
fn stirred(rich: i64, poor: i64, days: i64, step: Option<i64>) -> Vec<i64> {
    // Too cold to rot, so that all that changes is what is carried.
    let t = celsius(-10);
    let k = (100 / CELL_MM) as usize;
    let mut w = World::new(1, 1, 4 * k, 1, t);
    let subs = w.subs.clone();
    for z in 0..4 * k {
        let mut c = Cell::solid_of(SOIL, 1000, 0, t, &subs);
        let all = c.solid_mass().0;
        let v = all * if z >= 3 * k { rich } else { poor } / 1_000;
        (c.solid[VOLATILE].0, c.solid[CHAR].0, c.solid[MINERAL].0) = (v, v / 2, all - v - v / 2);
        c.set_temperature(t, &subs);
        w.set(0, 0, z, c);
    }
    let mut sim = Sim::new(w, Sky::NIGHT);
    let mut rot = Rot::new();
    rot.adopt_all(&sim);
    let nitrogen = |r: &Rot| r.sums().n.iter().sum::<i128>() + r.sums().nh4 + r.sums().no3;
    let (weight, had, n) = (sim.world.cells.iter().map(|c| c.solid_mass().0).collect::<Vec<_>>(), rot.sums().pool.iter().sum::<i128>(), nitrogen(&rot));
    match step {
        Some(ms) => for _ in 0..days * DAY_MS / ms { rot.step(&mut sim, ms, fv_rot::book::Clock::Climate) },
        None => rot.advance(&mut sim, days * DAY_MS),
    }
    rot.check(&sim).unwrap();
    assert_eq!((sim.energy_gap(), sim.mass_gap(), sim.first_impossible()), (0, 0, None));
    assert_eq!(sim.world.cells.iter().map(|c| c.solid_mass().0).collect::<Vec<_>>(), weight, "mineral takes its place");
    assert_eq!((rot.sums().pool.iter().sum::<i128>(), nitrogen(&rot)), (had, n), "none made or lost");
    (0..4).map(|l| (l * k..(l + 1) * k).map(|z| rot.patches[&[0, 0, z]].organic()).sum()).rev().collect()
}

/// Worms and what they bring up carry organic matter down, as fast as caesium went
/// (`kin::CARRIED_DOWN`): out of the top 10 cm, over ground with next to none, 0.0114 of it in a
/// year (0.64 cm² a year of stirring over 10 cm, and half of 1 mm of burying). In soil alike
/// all the way down, only the burying shows. The same by the hour, by the day or in one go.
#[test]
fn organic_matter_goes_down_as_fast_as_caesium_did() {
    let had = 60 * 1_400_000 * 1_000 / 1_000 * fv_core::substance::CELL_VOLUME_ML / 1_000 * (100 / CELL_MM);
    let year = stirred(60, 1, 364, None);
    let went = 1.0 - year[0] as f64 / had as f64;
    eprintln!("a year on, by 10 cm down: {year:?} of {had} µg ({went:.4} gone down)");
    if CELL_MM == 100 { assert!((went - 0.0114).abs() < 0.0002, "{went:.4}") } else { assert!((0.008..0.03).contains(&went), "{went:.4}") }
    assert!(year[1] > year[2], "a little further each year");
    let even = stirred(40, 40, 364, None);
    let had = 40 * 1_400_000 * fv_core::substance::CELL_VOLUME_ML / 1_000 * (100 / CELL_MM);
    // 1 mm of the top 100, onto the bottom; as much comes to a cell between as goes.
    eprintln!("{even:?} of {had}");
    assert!((had - even[0] - had / 100).abs() < had / 5_000 && (even[3] - had - had / 100).abs() < had / 5_000 && (even[1] - had).abs() < had / 5_000);
    let (days, hours) = (stirred(60, 1, 98, Some(DAY_MS)), stirred(60, 1, 98, Some(DAY_MS / 24)));
    let once = stirred(60, 1, 98, None);
    for l in 0..4 { assert!((days[l] - hours[l]).abs() <= 20 && (days[l] - once[l]).abs() <= 20, "{days:?} by the day, {hours:?} by the hour, {once:?} at once") }
}

/// Of the top 20 cm of a meadow kept bare for 49 years: what is left of all that
/// can rot, and of all, the inert part too, as [`run`] says it.
///
/// At Rothamsted old grassland was kept bare from 1959 to 2008. Its top 23 cm
/// went from 71.7 to 28.6 t of carbon a hectare, of which 8.9 (3.5 to 23.1) is
/// put down as never rotting (Barré et al. 2010, Biogeosciences 7:3839, tables 1
/// and 3, read).
fn kept_bare() -> (f64, f64) {
    let left = run(60, 49);
    for y in [5, 10, 20, 30, 49] { eprintln!("after {y} bare years: {:.2} of what can rot, {:.2} of all", left[y - 1].0, left[y - 1].1) }
    left[48]
}

/// What can rot does so at the pace it did there: 0.31 of it was left (0.05 to
/// 0.41, by the paper's own margins on the three figures). RothC, whose rates
/// these are, was made at Rothamsted, so this shows that we use it rightly more
/// than that it is right. Ours is kept moist and at 10 °C, whose pace is that of
/// their 9.5 °C with its winters and summers [own sum].
#[test]
fn bare_ground_loses_what_can_rot_as_fast_as_at_rothamsted() {
    let (rots, _) = kept_bare();
    assert!((0.05..=0.41).contains(&rots), "{rots:.2} of what can rot left after 49 bare years");
}

/// Of all its carbon 0.40 was left there (0.35 to 0.46), what never rots counted
/// too. (Ours kept 0.57 until rot told soil's char apart: only a tenth of soil's
/// carbon is inert, by RothC's rule, and not the third that is char.)
#[test]
fn bare_ground_loses_as_much_of_all_its_carbon_as_at_rothamsted() {
    let (_, all) = kept_bare();
    assert!((0.35..=0.46).contains(&all), "{all:.2} of all its carbon left after 49 bare years");
}

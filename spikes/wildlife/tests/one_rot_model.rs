//! Whether the wildlife's carcasses rot by the game's own rot, `fv-rot`: both by the paces in `fv-rot-rates`, and nothing of its own.

use fv_rot_rates::{self as rates, maggots};
use fv_wildlife::{units::{Sub, YEAR_D}, world::{larvae_mg, larvae_ppm, month_of, rot_day, TEMP_10}};

/// Until 29 December 2026 `world.rs` kept a private copy of `fv-rot`'s rates, whose maggots were a greenbottle's where `fv-rot`'s had become a
/// bluebottle's: a body dead on 1 May fed them until day 37, and now until day 19. At May's 12 °C the bluebottle's are done in 17 days (178
/// degree-days above 1 °C). The other two are April's to the valley, too cool for eggs: it cuts the year in twelve equal months, and its May
/// starts on day 122.
///
/// **What is still two models** is how a body goes besides its rates: `a_body_in_july_lasts_as_long_in_the_valley_as_by_fv_rot`.
#[test]
fn carcasses_in_the_wildlife_game_rot_by_the_one_model() {
    let done = |died: u32| (died..died + 100).filter(|&d| larvae_ppm(died, d) > 0).last().unwrap() - died + 1;
    eprintln!("a body dead on 1 May feeds maggots until day {}, one dead on the valley's first day of May until day {}, 17 by fv-rot", done(120), done(122));
    // (`fv-rot`'s own test `the_paces_are_the_shared_ones` holds it to the same crate.)
    let on_rot = include_str!("../Cargo.toml").split("[dev-dependencies]").next().unwrap().lines().any(|l| l.starts_with("fv-rot-rates"));
    assert!(on_rot, "two rot models: the wildlife's carcasses don't rot by fv-rot's paces");
    assert_eq!(done(122), 17, "the maggots are done with a body dead as May begins");

    // Every day of the year, what microbes and maggots take is what the shared paces say at that month's warmth.
    let air = |d: u32| rates::celsius(0) + TEMP_10[month_of(d % YEAR_D)] * 100;
    let day = rates::DAY_MS;
    for d in 0..YEAR_D {
        for (sub, a_year) in [(Sub::Lean, rates::FLESH_A_YEAR_MILLI), (Sub::Fat, rates::FAT_A_YEAR_MILLI), (Sub::Plant, rates::FOOD_A_YEAR_MILLI)] {
            for mg in [0, 999, 5_000_000, 20_000_000_000] {
                assert_eq!(rot_day(sub, mg, d), rates::decay(mg, rates::per_year_milli(a_year), rates::f_temp(air(d)), day, u32::MAX), "{sub:?}, {mg} mg on day {d}");
            }
        }
    }
    for died in 0..YEAR_D {
        let mut brood: Option<i64> = None;
        for d in died..died + 60 {
            if brood.is_none() && air(d) >= rates::celsius(maggots::LAID_FROM) { brood = Some(0); }
            let eaten = brood.map_or(0, |from| {
                let to = maggots::clock_after(from, air(d), day, u32::MAX).unwrap();
                brood = Some(to);
                maggots::appetite(4_000_000_000, rates::LARVAE_RATE_PM, from, to, air(d), day) / 1000
            });
            assert_eq!(larvae_mg(4_000_000, died, d), eaten, "dead on day {died}, on day {d}");
        }
    }
}

/// The brood eats two thirds of a body in all, whenever it died in the warm half of the year (`fv_rot::Params::larvae_rate`).
#[test]
fn a_brood_eats_two_thirds_of_a_carcass() {
    for died in [100, 120, 150, 200, 240] {
        let all: i64 = (died..died + 200).map(|d| larvae_ppm(died, d)).sum::<i64>() / 1000;
        println!("dead on day {died}: {all} per mille");
        assert!((600..=700).contains(&all), "dead on day {died}: {all} per mille");
    }
}

/// A known gap: the valley shares `fv-rot`'s rates, but a body there is one lump whose microbes are at full speed from the first day and keep
/// nothing of what they eat, where `fv-rot`'s need days to bloom, keep 45 %, and slow as it dries. So in warm weather too little of it is left. In
/// the cold the two agree: 770 per mille here and 761 there after 30 days at 4.5 °C.
///
/// It is closed by one stock for each body, eaten through `fv-rot`'s `Rot::rot_take`, not by moving a rate until these three come right: the test
/// above holds the rates to `fv-rot`'s, and its own tests hold those to what was measured.
#[test]
#[should_panic(expected = "goes too fast")] // fv-soak/known-gaps/
fn a_body_in_july_lasts_as_long_in_the_valley_as_by_fv_rot() {
    let start = 1_000_000_000i64;
    let left = |died: u32, days: u32| (died..died + days).fold(start, |mg, d| { let m = mg - rot_day(Sub::Lean, mg, d); m - larvae_mg(start, died, d).min(m) }) * 1000 / start;
    // Dead on, days since, and what is left of a pig-sized body of lean in `fv-rot`, in damp air and in open air (per mille of its soft tissue;
    // `fv-rot/tests/spoilage.rs`, `open_carcass`, at 12 °C and 17 °C, on 29 December 2026).
    let all = [(122, 15, 189, 203), (190, 10, 220, 249), (190, 30, 109, 137)].map(|(died, days, damp, open)| {
        let left = left(died, days);
        println!("dead on day {died}, {days} days on: {left} per mille left, {damp} to {open} by fv-rot");
        (left, left * 10 >= damp * 9 && left * 10 <= open * 11)
    });
    assert!(all.iter().all(|a| a.1), "goes too fast: {all:?}");
}

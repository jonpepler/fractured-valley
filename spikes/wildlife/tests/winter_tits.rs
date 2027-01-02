//! Great tits in January eat about what they need, and take most of the short day over it. Their guts once emptied at the pace of a big animal's:
//! they ate 22 g of seed a day, more than they weigh and 3.6 times their need, in under four hours.
use fv_wildlife::{body::Intent, brain::MindBrain, sim::Sim, species::*, units::*};

/// Twelve great tits in January, from the tenth day to the fifteenth: hours fed a day, food eaten against need (per mille), birds alive.
fn january(seed: u64) -> (f64, f64, usize) {
    let mut s = Sim::new(seed, 64, 64);
    let (w, h) = (s.valley.width_cm(), s.valley.height_cm());
    for k in 0..12u64 {
        let at = |i, m: i32| (fv_mind_lab::rng::hash(seed, k, i, 0xf0) % m as u64) as i32;
        s.place(TIT_I, k % 2 == 0, 400, at(1, w), at(2, h));
    }
    s.close_books();
    let mut b = MindBrain::new();
    b.adopt(&s);
    // (They are placed at half their most fat; the first days make that up.)
    for _ in 0..10 * DAY { s.step(&mut b); }
    let eaten0: i64 = s.diag.eaten[TIT_I as usize].iter().sum();
    let (mut bird_ticks, mut feeding) = (0u64, 0u64);
    for _ in 0..5 * DAY {
        s.step(&mut b);
        bird_ticks += s.animals.len() as u64; feeding += s.animals.iter().filter(|x| matches!(x.intent, Intent::Forage { .. })).count() as u64;
    }
    let days = bird_ticks as f64 / DAY as f64;
    let g = (s.diag.eaten[TIT_I as usize].iter().sum::<i64>() - eaten0) as f64 / 1000. / days;
    let hours = 24. * feeding as f64 / bird_ticks as f64;
    let need = TIT.body.field_j_day as f64 / 17.6 / TIT.food.keeps_plant_mean_pm as f64;
    println!("seed {seed}: {} tits, {g:.1} g dry a day against a need of {need:.1}, feeding {hours:.2} h a day", s.count(TIT_I));
    assert_eq!((s.mass_gap(), s.energy_gap()), (0, 0));
    (hours, g / need, s.count(TIT_I) as usize)
}

/// Stability checks, not measurements: they live, hold their weight and so eat about their need, and feed most of the short day.
#[test]
fn great_tits_live_through_january_and_eat_their_need() {
    let (hours, share, alive) = january(4);
    assert_eq!(alive, 12, "none starved");
    assert!((0.8..1.4).contains(&share), "{share} of their need");
    assert!(hours > 5., "{hours} h a day");
}

/// Known gap, expected to fail (`fv-soak/known-gaps/wo26-wildlife.tsv`): tits feed 80 to 90 % of a winter's day (Gibb 1954, 1960, as cited
/// in Sci. Rep. 2025, doi 10.1038/s41598-025-86190-w [S, second-hand]). **What Gibb counted as the day is not known here.** Read as sunrise
/// to sunset, 8.0 h in our January (`brain::day_drowsy`), ours feed too long; read as first to last light, 9.6 h (`brain::dark_for`), too
/// little. It passes when the mean of five valleys fits either; once his papers are read, only the right one is to be kept. His limits are
/// not ours to widen or round.
#[test]
#[should_panic(expected = "great tits do not feed for the share of the day measured")]
fn great_tits_feed_as_much_of_january_as_measured() {
    let hours = (1..=5).map(|seed| january(seed).0).sum::<f64>() / 5.;
    let (sun, light) = (hours / 8.0, hours / 9.6);
    println!("{hours:.2} h a day: {:.1} % of sunrise to sunset, {:.1} % of first to last light", sun * 100., light * 100.);
    assert!([sun, light].iter().any(|x| (0.8..=0.9).contains(x)), "great tits do not feed for the share of the day measured: {hours:.2} h");
}

/// Great tits in a small wood raise their first broods on caterpillars, and most of the young leave the nest.
/// (While a mother never left the poor tile she was on, 40 of 76 chicks in three such woods starved in the nest.)
#[test]
fn great_tits_raise_their_broods_on_insects() {
    let (hatched, lost, carried, _) = broods();
    // (Stability checks: that there are broods, that most live, and that a chick is brought something like its need.)
    assert!(hatched >= 15, "{hatched} hatched");
    assert!(lost * 10 <= hatched * 3, "{lost} of {hatched} lost in the nest");
    assert!((25.0..80.0).contains(&carried), "{carried} g each");
}

/// Known gap, expected to fail (`fv-soak/known-gaps/wo26-wildlife.tsv`): nests are robbed in the wild, and here nothing robs one. In natural
/// holes in Bialowieza 60 % of great tit nests failed, 69 % of those to robbers (Maziarz et al. 2016 [S, abstract]); in boxes weasels could
/// enter at Wytham, up to half in some years (McCleery et al. 1996 [S, abstract]). The robber is to be an animal with a mind of its own. How
/// many nests it should take is for whole valleys to be measured by, not this small wood.
#[test]
#[should_panic(expected = "no nest is ever robbed")]
fn some_great_tit_nests_are_robbed() {
    let (.., robbed) = broods();
    assert!(robbed > 0, "no nest is ever robbed");
}

/// A spring of ten great tits in a small wood: chicks hatched, chicks lost in the nest, grams of food brought to each, chicks
/// killed in the nest.
fn broods() -> (usize, usize, f64, usize) {
    let mut s = Sim::new(6, 64, 64);
    let (w, h) = (s.valley.width_cm(), s.valley.height_cm());
    for k in 0..10u64 {
        let at = |i, m: i32| (fv_mind_lab::rng::hash(6, k, i, 0xf0) % m as u64) as i32;
        s.place(TIT_I, k % 2 == 0, 400, at(1, w), at(2, h));
    }
    s.close_books();
    let mut b = MindBrain::new();
    b.adopt(&s);
    // (Every chick seen, and whether it reached the end of the nest days.)
    let mut seen: std::collections::BTreeMap<u32, bool> = Default::default();
    while s.day() < 160 {
        s.step(&mut b);
        let tick = s.tick;
        for a in s.animals.iter().filter(|a| a.mother.is_some()) { *seen.entry(a.id).or_default() |= a.age_d(tick) >= 19; }
    }
    let nestlings: Vec<u32> = s.animals.iter().filter(|a| a.mother.is_some() && a.age_d(s.tick) < 19).map(|a| a.id).collect();
    let lost = seen.iter().filter(|(id, out)| !**out && !nestlings.contains(id)).count();
    let carried = s.diag.carried[TIT_I as usize][0] as f64 / 1000. / seen.len() as f64;
    println!("{} hatched, {lost} lost in the nest; {carried:.0} g of food brought to each", seen.len());
    assert_eq!((s.mass_gap(), s.energy_gap()), (0, 0));
    let robbed = s.diag.life.iter().filter(|e| e.sp == TIT_I && e.age_d < 19 && e.cause == Some(fv_wildlife::sim::Cause::Killed)).count();
    (seen.len(), lost, carried, robbed)
}

/// A great tit used to better insects than the winter has left turns to what there is, and eats all day: going hungry, it soon
/// expects less (`brain::avg_ticks`). Held to the best it remembered, it slept half the day away and starved on ground
/// covered in seed.
#[test]
fn a_great_tit_settles_for_the_best_there_is() {
    let mut s = Sim::new(5, 24, 24);
    for t in &mut s.valley.tiles { t.hab = fv_wildlife::world::Habitat::Wood; t.veg[4] = 300_000; t.insects = 300; }
    let c = s.valley.width_cm() / 2;
    s.place(TIT_I, true, 400, c, c);
    s.close_books();
    let mut b = MindBrain::new();
    b.adopt(&s);
    // (What November paid: half as good again as the seed.)
    b.minds[0].fed = (0..16).map(|k| (k, 220_000, s.tick)).collect();
    b.minds[0].mind.forage_rate = 220_000 * fv_wildlife::brain::RATE_ONE;
    let mut fed = 0u32;
    for t in 0..3 * DAY {
        s.step(&mut b);
        if t >= DAY { fed += matches!(s.animals[0].intent, Intent::Forage { .. }) as u32; }
    }
    let hours = fed as f64 * 12. / DAY as f64;
    println!("fed {hours:.1} h a day, fat {}", s.animals[0].condition());
    // (Stability checks: over half the short day, and not thinning.)
    assert!(hours > 5. && s.animals[0].condition() > 500, "fed {hours} h a day, fat {}", s.animals[0].condition());
    assert_eq!((s.mass_gap(), s.energy_gap()), (0, 0));
}

/// In a year when the beeches and oaks fail, grass and weeds still set seed, and the wood does not. (One draw a year once cut all seed alike:
/// in valley seed 5, whose first year is 4 % of an average one, 143 great tits on 6 November were 33 by 4 February.)
#[test]
fn grass_seed_does_not_fail_with_the_beech_mast() {
    use fv_wildlife::world::Habitat;
    // (Seed 1's first year is an average one for trees, 985 per mille; seed 5's is 43.)
    let set = |seed: u64, hab: Habitat| {
        let mut s = Sim::new(seed, 24, 24);
        for t in &mut s.valley.tiles { t.hab = hab; t.veg = [0; 6]; }
        s.close_books();
        let mut b = MindBrain::new();
        while s.day() < 306 { s.step(&mut b); }
        s.valley.tiles.iter().map(|t| t.veg[4]).sum::<i64>() / 1_000
    };
    let (poor, average) = (set(5, Habitat::Meadow), set(1, Habitat::Meadow));
    let (poor_wood, average_wood) = (set(5, Habitat::Wood), set(1, Habitat::Wood));
    println!("seed in November: meadow {poor} g and {average} g, wood {poor_wood} g and {average_wood} g");
    assert!(poor * 3 >= average && average * 3 >= poor, "grass and weed seed fail with the trees: {poor} g against {average}");
    assert!(poor_wood * 10 < average_wood, "the trees' crop did not fail: {poor_wood} g against {average_wood}");
}

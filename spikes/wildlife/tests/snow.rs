//! Snow makes a hard winter hard: from December 1962 to the end of February 1963 (46 days under 10 cm
//! or more), foxes short of rabbits are thinner than in the same winter without it; a run saved under snow goes on exactly
//! as one that never stopped. (Roe hardly feel it: they live on browse, and 35 cm, the deepest here, is
//! under the 50 cm at which snow is reported to become critical for them.)
use fv_wildlife::{brain::MindBrain, climate::Winter, save::{load_run, save_run}, sim::Sim, species::*, units::*};

fn winter(w: Winter, to: u32) -> (Sim, MindBrain) {
    let mut s = Sim::new(5, 100, 100);
    s.sw.winter = w;
    let mut b = MindBrain::new();
    while s.day() < 334 { s.step(&mut b); }
    let (vw, vh) = (s.valley.width_cm(), s.valley.height_cm());
    for (k, (sp, f)) in [(ROE_I, 6), (HARE_I, 8), (FOX_I, 2)].into_iter().flat_map(|(sp, n)| (0..n).map(move |j| (sp, j % 2 == 0))).enumerate() {
        let h = |i| fv_mind_lab::rng::hash(5, k as u64, i, 0xf0);
        s.place(sp, f, ALL[sp as usize].family.mature_d + 200, (h(1) % vw as u64) as i32, (h(2) % vh as u64) as i32);
    }
    s.close_books();
    b.adopt(&s);
    while s.day() < to { s.step(&mut b); }
    (s, b)
}

/// (With all its rabbits, never hunted before, this valley feeds two foxes through any snow: 28 kg of
/// rabbit in the winter against 2 kg of vole. So nine rabbits in ten are taken out first, as a year of
/// foxes leaves it, and the weeks under snow are judged, not the thaw after them.)
#[test]
fn a_hard_winter_leaves_foxes_thinner_where_rabbits_are_few() {
    let run = |w| {
        let (mut s, mut b) = winter(w, 335);
        for t in &mut s.valley.tiles { let n = t.rabbits * 9 / 10; t.rabbits -= n; t.litter.0[Sub::Lean as usize] += n; }
        while s.day() < 362 { s.step(&mut b); }
        let v0 = s.diag.eaten[FOX_I as usize][2];
        let (mut fat, mut days) = (0, 0);
        while s.day() < 400 {
            for _ in 0..DAY { s.step(&mut b); }
            // Mean condition, a dead animal counting as none.
            fat += s.animals.iter().filter(|a| a.sp == FOX_I && a.id < 16).map(|a| a.condition()).sum::<i64>() / 2; days += 1;
        }
        assert_eq!((s.mass_gap(), s.energy_gap(), s.first_impossible()), (0, 0, None));
        (fat / days, (s.diag.eaten[FOX_I as usize][2] - v0) / 1000, s.count(ROE_I), s.count(FOX_I))
    };
    let (bare, snowy) = (run(Winter::None), run(Winter::Lyneham));
    println!("(foxes' fat per mille of the most, g of vole eaten, roe left, foxes left): bare {bare:?}, snow {snowy:?}");
    assert!(snowy.1 * 2 < bare.1, "voles are harder to catch through snow");
    assert!(snowy.0 < bare.0, "foxes are thinner");
    assert_eq!(snowy.2, 6, "roe live on browse");
}

#[test]
fn a_run_saved_under_snow_goes_on_exactly() {
    let (mut s, mut b) = winter(Winter::Lyneham, 385);
    for _ in 0..700 { s.step(&mut b); }
    let (mut s2, mut b2) = load_run(&save_run(&s, &b)).unwrap();
    assert!(s2.valley.snow.cm > 0 && s2.valley.snow == s.valley.snow);
    for _ in 0..2 * DAY { s.step(&mut b); s2.step(&mut b2); }
    assert_eq!(s.state_hash(), s2.state_hash());
}

/// When deep snow hides the grass, hares turn to bark and twigs as they grow hungry (`Mind::forage_wear`). (They once held out for food as good as the grass had been,
/// walked 11 hours a day looking for it, and half of them starved in ten days.)
#[test]
fn hares_turn_to_bark_when_snow_hides_the_grass() {
    let (s, _) = winter(Winter::Lyneham, 380);
    let starved = s.stats.deaths[HARE_I as usize][0];
    let fat: Vec<i64> = s.animals.iter().filter(|a| a.sp == HARE_I).map(|a| a.condition()).collect();
    println!("hares starved in the snow (left {}): {starved}; fat of the rest {fat:?}", s.count(HARE_I));
    assert_eq!(starved, 0);
    assert!(fat.iter().sum::<i64>() / fat.len() as i64 > 500, "{fat:?}");
    assert_eq!((s.mass_gap(), s.energy_gap()), (0, 0));
}

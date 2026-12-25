//! Animals feel the snow of the world they are in: the game's weather (fv-weather) tells `Sim::lay_snow` each day what lies. And the winters our
//! valleys are tested in are the same as that weather's.
use fv_weather::lyneham::Lyneham;
use fv_wildlife::{brain::MindBrain, climate::{snow_on, Snow, Winter}, drivers::gate_valley, save, units::DAY};

/// Snow and crust on every day of the 21 years, in fv-weather and in our own table.
#[test]
fn the_valleys_winters_are_the_games() {
    let game = |d: u32| { let w = Lyneham::on(d); Snow { cm: w.snow_lying_cm, crust: w.crust } };
    let differ: Vec<_> = (0..21 * 365).filter(|&d| game(d) != snow_on(Winter::Lyneham, d)).map(|d| (d, game(d), snow_on(Winter::Lyneham, d))).collect();
    println!("{} of {} days differ: {differ:?}", differ.len(), 21 * 365);
    // (Days with no reading: fv-weather keeps the last depth, our table takes them as bare.)
    assert!(differ.iter().all(|&(d, ..)| Lyneham::filled(d) & fv_weather::lyneham::FILLED_SNOW != 0), "{differ:?}");
    assert!(differ.len() <= 3);
}

/// A valley told each day what lies lives the same days as one with the recorded winters, and goes on the same after a save.
#[test]
fn given_the_same_snow_animals_live_the_same_days() {
    let (mut a, mut ab) = gate_valley(5, 40, Winter::Lyneham, MindBrain::new());
    let (mut b, mut bb) = gate_valley(5, 40, Winter::None, MindBrain::new());
    // From 28 December 1962: 0, then 14 to 28 cm, crusted from January on.
    for s in [&mut a, &mut b] { s.tick += 357 * DAY; }
    let mut most = 0;
    for d in 0..14 {
        let w = Lyneham::on(b.day());
        b.lay_snow(w.snow_lying_cm, w.crust);
        most = most.max(w.snow_lying_cm);
        if d == 9 { (b, bb) = save::load_run(&save::save_run(&b, &bb)).unwrap(); }
        for _ in 0..DAY { a.step(&mut ab); b.step(&mut bb); }
        assert_eq!(a.valley.snow, b.valley.snow, "day {d}");
        let at = |s: &fv_wildlife::sim::Sim| s.animals.iter().map(|x| (x.id, x.x, x.y, x.fat, x.lean)).collect::<Vec<_>>();
        assert_eq!(at(&a), at(&b), "day {d}: the animals differ");
    }
    assert!(most >= 20, "deep snow in it: {most} cm");
}

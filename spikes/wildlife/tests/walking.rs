//! How far a fox walks in a day, against foxes followed for whole days: 6.7 km, breeding vixens in Doñana, nine whole days (Travaini et al.
//! 1993, *Acta Theriol.* 38: 427-434 [S, read]); 3.9 to 12.0 km by fox, thirteen in the Swiss Jura (Meia & Weber 1995, *Can. J. Zool.* 73:
//! 1960-1966 [S, abstract]).
use fv_wildlife::{brain::MindBrain, sim::Sim, species::*, units::*};

/// Ours stand on one spot and take voles from it at a rate set by how many there are, so they hardly walk. Nor do they pay for the walk:
/// `BURN_PM` holds a day's burn less 5 km of walking, which is paid by the centimetre moved.
///
/// Known gap, expected to fail: `fv-soak/known-gaps/mind-lab.tsv`.
#[test]
#[should_panic(expected = "a fox walks too little")]
fn a_fox_walks_kilometres_a_day() {
    let mut cm = 0i64;
    for seed in 1..=3 {
        let mut s = Sim::new(seed, 200, 200);
        let c = s.valley.width_cm() / 2;
        s.place(FOX_I, true, 700, c, c);
        s.close_books();
        let mut b = MindBrain::new();
        b.adopt(&s);
        for _ in 0..5 * DAY { s.step(&mut b); cm += s.animals.iter().find(|a| a.sp == FOX_I).map_or(0, |a| a.moved as i64); }
    }
    let m = cm / 100 / 15;
    println!("{m} m a fox a day");
    assert!(m >= 3_900, "a fox walks too little: {m} m a day, not 3,900 to 12,000");
    assert!(m <= 12_000, "too far: {m} m");
}

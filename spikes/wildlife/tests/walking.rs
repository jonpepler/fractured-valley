//! How far animals walk in a day.
//!
//! **Fox**, against foxes followed for whole days: 6.7 km, breeding vixens in Doñana, nine whole days (Travaini et al.
//! 1993, *Acta Theriol.* 38: 427-434 [S, read]); 3.9 to 12.0 km by fox, thirteen in the Swiss Jura (Meia & Weber 1995, *Can. J. Zool.* 73:
//! 1960-1966 [S, abstract]).
//!
//! **Brown hare**, against Danish hares with collars: 49 m (females) and 121 m (males) in a straight line from one hour to the next while
//! active, 18:00 to 10:00 (Mayer, Haugaard & Sunde 2021, *Wildl. Biol.* wlb.00840 [S, passage read]). Over 16 hours 800 to 1,900 m, and a
//! straight line an hour long misses most of a walk, so at least that [D].
//! German hares went 0.77 km (small fields) and 1.30 km (large) in 7 hours by hourly fixes, 63 of them (Stiegler, doctoral thesis, Potsdam, section 2.3
//! [S, passage read]): 2.6 to 4.5 km a day, if the 7 hours stand for all 24 [D]; less if they were the busy ones. The floor stays at 800 m until a
//! whole day's figure is found.
//!
//! **Roe**: does in farmland in east-central Poland went 2.96 km a day (standard error 0.13), bucks about 17 % more (Klich and others 2026, *Ecol. Evol.*
//! ece3.74550 [R: from a search summary, the paper itself not read; season and time between fixes not known]).
use fv_wildlife::{brain::MindBrain, sim::Sim, species::*, units::*};

/// Ours stand on one spot and take voles from it at a rate set by how many there are, so they hardly walk. Nor do they pay for the walk:
/// `Body::burn_pm` holds a day's burn less 5 km of walking, which is paid by the centimetre moved.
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

/// Ours take hours over one tile of grass and are up some five hours a day.
///
/// Known gap, expected to fail: `fv-soak/known-gaps/mind-lab.tsv`.
#[test]
#[should_panic(expected = "a hare walks too little")]
fn a_hare_walks_hundreds_of_metres_a_day() {
    let (mut cm, mut days) = (0i64, 0i64);
    for seed in 1..=3 {
        let mut s = Sim::new(seed, 100, 100);
        let c = s.valley.width_cm() / 2;
        for k in 0..4 { s.place(HARE_I, k % 2 == 0, 700, c / 2 + (k % 2) * c, c / 2 + (k / 2) * c); }
        s.close_books();
        let mut b = MindBrain::new();
        b.adopt(&s);
        for _ in 0..5 * DAY { s.step(&mut b); for a in s.animals.iter().filter(|a| a.sp == HARE_I) { cm += a.moved as i64; days += 1; } }
    }
    let m = cm / 100 * DAY as i64 / days.max(1);
    println!("{m} m a hare a day");
    assert!(m >= 800, "a hare walks too little: {m} m a day, not 800 or more");
}

/// Ours graze a few tiles and seldom go anywhere else: some 100 to 400 m a day in January and 500 in June. They don't pay for the walk either (`Body::burn_pm`).
///
/// Known gap, expected to fail: `fv-soak/known-gaps/mind-lab.tsv`.
#[test]
#[should_panic(expected = "a roe walks too little")]
fn a_roe_walks_kilometres_a_day() {
    let (mut cm, mut days) = (0i64, 0i64);
    for seed in 1..=3 {
        let mut s = Sim::new(seed, 100, 100);
        let c = s.valley.width_cm() / 2;
        for k in 0..4 { s.place(ROE_I, k % 2 == 0, 900, c / 2 + (k % 2) * c, c / 2 + (k / 2) * c); }
        s.close_books();
        let mut b = MindBrain::new();
        b.adopt(&s);
        for _ in 0..5 * DAY { s.step(&mut b); for a in s.animals.iter().filter(|a| a.sp == ROE_I) { cm += a.moved as i64; days += 1; } }
    }
    let m = cm / 100 * DAY as i64 / days.max(1);
    println!("{m} m a roe a day");
    // (Two standard errors under the does' mean.)
    assert!(m >= 2_700, "a roe walks too little: {m} m a day, not 2,700 or more");
}

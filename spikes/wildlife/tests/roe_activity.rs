//! How much of the day roe deer are active (feeding, walking, running, alert; not asleep or at rest, chewing the cud included), against
//! deer with collars in central Sweden: 30 to 40 % in February, 57 % at the peak in late May and June (Cederlund 1989, *Holarctic
//! Ecology* 12: 39-45 [S, abstract]). Ours need and digest by the season, but meet their need too fast: they hardly look up between bites.
//!
//! Known gaps, expected to fail: `spikes/rust-core/fv-soak/known-gaps/`, `mind-lab.tsv` and `wo26-wildlife.tsv`. Measure behind them, on whole valleys:
//! `roe_activity.py` in the store.
use fv_wildlife::{body::Intent, brain::MindBrain, sim::Sim, species::*, units::*};

/// Eight grown deer in 64 ha over days `from..to` of the year: the active share of the does (per mille), of all eight, and grams of dry food
/// eaten a deer a day (its fawns' in it). With `fawns`, every doe has that many, born on 26 May.
fn deer(from: u32, to: u32, fawns: u8) -> (u64, u64, i64) { deer_in(4, from, to, fawns) }
/// The same in valley `seed`.
fn deer_in(seed: u64, from: u32, to: u32, fawns: u8) -> (u64, u64, i64) {
    let mut s = Sim::new(seed, 100, 100);
    let (w, h) = (s.valley.width_cm() as u64, s.valley.height_cm() as u64);
    for k in 0..8u64 {
        let at = |i, m: u64| (fv_mind_lab::rng::hash(seed, k, i, 0xf0) % m) as i32;
        s.place(ROE_I, k % 2 == 0, 700, at(1, w), at(2, h));
    }
    let start = s.tick;
    if fawns > 0 { for a in s.animals.iter_mut().filter(|a| a.female) { a.preg_n = fawns; a.preg_due = start + 145 * DAY; } }
    s.close_books();
    let mut b = MindBrain::new();
    b.adopt(&s);
    // (Ticks up and all ticks, of does and of bucks.)
    let mut n = [[0u64; 2]; 2];
    let mut eaten0 = 0i64;
    while s.day() < to {
        if s.day() < from { eaten0 = s.diag.eaten[ROE_I as usize].iter().sum(); }
        s.step(&mut b);
        if s.day() < from { continue; }
        for a in s.animals.iter().filter(|a| a.age_d(s.tick) > 365) {
            let r = &mut n[a.female as usize];
            r[0] += !matches!(a.intent, Intent::Sleep | Intent::Rest) as u64; r[1] += 1;
        }
    }
    let share = |up: u64, all: u64| up * 1000 / all.max(1);
    let all = n[0][1] + n[1][1];
    let g = (s.diag.eaten[ROE_I as usize].iter().sum::<i64>() - eaten0) * DAY as i64 / all.max(1) as i64 / 1000;
    let out = (share(n[1][0], n[1][1]), share(n[0][0] + n[1][0], all), g);
    println!("days {from}-{to}, {fawns} fawns a doe: does active {} ‰, all {} ‰, {} g a deer a day", out.0, out.1, out.2);
    assert_eq!((s.mass_gap(), s.energy_gap()), (0, 0));
    out
}

#[test]
#[should_panic(expected = "roe deer are active too little in February")]
fn roe_deer_are_as_active_as_measured_in_february() {
    // (Four valleys, 209 to 307 ‰: one alone came out over 300 once by the lie of the grass, eight had a mean of 235.)
    let a = (1..=4).map(|seed| deer_in(seed, 31, 59, 0).1).sum::<u64>() / 4;
    assert!(a >= 300, "roe deer are active too little in February: {a} ‰, not 300 to 400");
    assert!(a <= 400, "too much: {a} ‰");
}

/// Deer without fawns. (The peak is the fawning season, when bucks also hold territories: part of it is not feeding, and ours lack that
/// drive. The abstract gives neither the sex of the nine deer measured nor whether any had fawns, so this and the next stand side by side.)
#[test]
#[should_panic(expected = "roe deer without fawns are active too little in early summer")]
fn roe_deer_without_fawns_are_as_active_as_measured_in_early_summer() {
    let a = deer(143, 163, 0).1;
    assert!(a >= 500, "roe deer without fawns are active too little in early summer: {a} ‰, not about 570");
    assert!(a <= 640, "too much: {a} ‰");
}

/// Does with two fawns each, from a week after the birth. They eat for their milk with nothing added for it.
#[test]
#[should_panic(expected = "does with fawns are active too little in early summer")]
fn roe_does_with_fawns_are_as_active_as_measured_in_early_summer() {
    let a = deer(152, 172, 2).0;
    assert!(a >= 500, "does with fawns are active too little in early summer: {a} ‰, not about 570");
    assert!(a <= 640, "too much: {a} ‰");
}

/// Captive roe deer ate about 350 g dry a day in winter, against 550 in summer (Drozdz & Osiecki 1973 [S]: three deer, in winter on twigs
/// alone). Ours keep themselves as fat all winter as in autumn, where wild deer let their fat go.
#[test]
#[should_panic(expected = "roe deer eat too much in winter")]
fn roe_deer_eat_less_in_winter_as_captive_deer_do() {
    let g = deer(31, 59, 0).2;
    assert!(g <= 450, "roe deer eat too much in winter: {g} g a day, not about 350");
}

//! How much of the day roe deer are active (feeding, walking, running, alert; not asleep or at rest, chewing the cud included), against
//! deer with collars in central Sweden: 30 to 40 % in February, 57 % at the peak in late May and June (Cederlund 1989, *Holarctic
//! Ecology* 12: 39-45 [S, abstract]). Ours meet their need too fast, and need and digest the same all year.
//!
//! Known gaps, expected to fail: `spikes/rust-core/fv-soak/known-gaps/wo26-wildlife.tsv`. Measure behind them, on whole valleys:
//! `roe_activity.py` in the store.
use fv_wildlife::{body::Intent, brain::MindBrain, sim::Sim, species::*, units::*};

/// The active share (per mille) of eight grown deer in 64 ha over days `from..to` of the year.
fn active(from: u32, to: u32) -> u64 {
    let mut s = Sim::new(4, 100, 100);
    let (w, h) = (s.valley.width_cm() as u64, s.valley.height_cm() as u64);
    for k in 0..8u64 {
        let at = |i, m: u64| (fv_mind_lab::rng::hash(4, k, i, 0xf0) % m) as i32;
        s.place(ROE_I, k % 2 == 0, 700, at(1, w), at(2, h));
    }
    s.close_books();
    let mut b = MindBrain::new();
    b.bounded = true;
    b.adopt(&s);
    let (mut up, mut all) = (0u64, 0u64);
    while s.day() < to {
        s.step(&mut b);
        if s.day() < from { continue; }
        for a in s.animals.iter().filter(|a| a.age_d(s.tick) > 365) { all += 1; up += !matches!(a.intent, Intent::Sleep | Intent::Rest) as u64; }
    }
    println!("days {from}-{to}: active {} ‰", up * 1000 / all.max(1));
    up * 1000 / all.max(1)
}

#[test]
#[should_panic(expected = "roe deer are active too little in February")]
fn roe_deer_are_as_active_as_measured_in_february() {
    let a = active(31, 59);
    assert!(a >= 300, "roe deer are active too little in February: {a} ‰, not 300 to 400");
    assert!(a <= 400, "too much: {a} ‰");
}

/// (The peak is the fawning season, when bucks also hold territories: part of it is not feeding, and ours lack that drive.)
#[test]
#[should_panic(expected = "roe deer are active too little in early summer")]
fn roe_deer_are_as_active_as_measured_in_early_summer() {
    let a = active(143, 163);
    assert!(a >= 500, "roe deer are active too little in early summer: {a} ‰, not about 570");
    assert!(a <= 640, "too much: {a} ‰");
}

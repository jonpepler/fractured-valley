//! How long each kind is busy finding its food, against what was measured. Ours fill up too fast: a grazer beside its bed and a fox after an
//! hour or two have no reason to go anywhere, which is most of why they keep to such small ground. Great tits: `winter_tits.rs`. Roe deer:
//! `roe_activity.rs`.
use fv_wildlife::{body::Intent, brain::MindBrain, sim::Sim, species::*};

/// `n` grown animals of species `sp` in 164 ha, 10 to 20 January: hours a day each spends feeding, and feeding, walking or hunting.
fn january(sp: u8, n: u64) -> (f64, f64) {
    let mut s = Sim::new(3, 160, 160);
    let (w, h) = (s.valley.width_cm(), s.valley.height_cm());
    for k in 0..n {
        let at = |i, m: i32| (fv_mind_lab::rng::hash(3, k, i, 0xf0) % m as u64) as i32;
        s.place(sp, k % 2 == 0, 800, at(1, w), at(2, h));
    }
    s.close_books();
    let mut b = MindBrain::new();
    b.bounded = true;
    b.adopt(&s);
    while s.day() < 10 { s.step(&mut b); }
    let (mut feeding, mut active, mut all) = (0u64, 0u64, 0u64);
    while s.day() < 20 {
        s.step(&mut b);
        for a in s.animals.iter().filter(|a| a.sp == sp && a.mature(s.tick)) {
            all += 1;
            feeding += matches!(a.intent, Intent::Forage { .. }) as u64;
            active += matches!(a.intent, Intent::Forage { .. } | Intent::Walk { .. } | Intent::Chase { .. }) as u64;
        }
    }
    assert_eq!((s.mass_gap(), s.energy_gap()), (0, 0));
    let hours = |x: u64| x as f64 * 24.0 / all as f64;
    println!("{}: feeding {:.1} h a day, active {:.1} h", ALL[sp as usize].name, hours(feeding), hours(active));
    (hours(feeding), hours(active))
}

/// Known gap, expected to fail (`fv-soak/known-gaps/wo26-wildlife.tsv`): after midwinter brown hares fed for 61.5 % of the dark hours and 8.5 %
/// of the light (a time budget of wild hares [S, search summary: the paper is to be read]): about 10 h of a January day with 8.3 h of light.
#[test]
#[should_panic(expected = "hares feed too short a time in January")]
fn hares_feed_as_long_as_measured_in_january() {
    let h = january(HARE_I, 24).0;
    assert!(h <= 13.0, "too long: {h:.1} h");
    assert!(h >= 8.0, "hares feed too short a time in January: {h:.1} h, not about 10");
}

/// Known gap, expected to fail (`fv-soak/known-gaps/wo26-wildlife.tsv`): red foxes in Oxford were active 6 h 52 min a night whatever the season
/// (Doncaster & Macdonald 1997, *J. Zool.* 241 [S, search summary: the paper is to be read]).
#[test]
#[should_panic(expected = "foxes are active too short a time in January")]
fn foxes_are_active_as_long_as_measured_in_january() {
    let h = january(FOX_I, 2).1;
    assert!(h <= 10.0, "too long: {h:.1} h");
    assert!(h >= 5.5, "foxes are active too short a time in January: {h:.1} h, not about 7");
}

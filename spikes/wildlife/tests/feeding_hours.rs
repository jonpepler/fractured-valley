//! How long each kind is busy finding its food, against what was measured. Ours fill up too fast: a grazer beside its bed and a fox after an
//! hour or two have no reason to go anywhere, which is most of why they keep to such small ground. Great tits: `winter_tits.rs`. Roe deer:
//! `roe_activity.rs`.
use fv_wildlife::{body::Intent, brain::MindBrain, sim::Sim, species::*};

/// `n` grown animals of species `sp` in 164 ha, 10 to 20 January: hours a day each spends feeding; feeding, walking or hunting; and not
/// lying up or asleep.
fn january(sp: u8, n: u64) -> (f64, f64, f64) {
    let mut s = Sim::new(3, 160, 160);
    let (w, h) = (s.valley.width_cm(), s.valley.height_cm());
    for k in 0..n {
        let at = |i, m: i32| (fv_mind_lab::rng::hash(3, k, i, 0xf0) % m as u64) as i32;
        s.place(sp, k % 2 == 0, 800, at(1, w), at(2, h));
    }
    s.close_books();
    let mut b = MindBrain::new();
    b.adopt(&s);
    while s.day() < 10 { s.step(&mut b); }
    let (mut feeding, mut active, mut up, mut all) = (0u64, 0u64, 0u64, 0u64);
    while s.day() < 20 {
        s.step(&mut b);
        for a in s.animals.iter().filter(|a| a.sp == sp && a.mature(s.tick)) {
            all += 1;
            feeding += matches!(a.intent, Intent::Forage { .. }) as u64;
            active += matches!(a.intent, Intent::Forage { .. } | Intent::Walk { .. } | Intent::Chase { .. }) as u64;
            up += !matches!(a.intent, Intent::Rest | Intent::Sleep) as u64;
        }
    }
    assert_eq!((s.mass_gap(), s.energy_gap()), (0, 0));
    let hours = |x: u64| x as f64 * 24.0 / all as f64;
    println!("{}: feeding {:.1} h a day, active {:.1} h, up {:.1} h", ALL[sp as usize].name, hours(feeding), hours(active), hours(up));
    (hours(feeding), hours(active), hours(up))
}

/// Known gap, expected to fail (`fv-soak/known-gaps/wo26-wildlife.tsv`): 34 German hares with accelerometers rested 16.5 h a day (females) and
/// 14.9 h (males) in January, so were up 7.5 to 9.1 h, and foraged about 5.0 h a day in winter (Ullmann et al. 2023, *Landsc. Ecol.* 38: 3081-3095
/// [S, results read]). Of what their program called foraging 67 % was; it was mostly mistaken for rest or moving. Ours feed about as long, but do
/// little else.
///
/// (This was a test of about 10 h feeding: 61.5 % of the dark hours and 8.5 % of the light after midwinter, Homolka 1986, *Folia Zool.* 35: 33-42. That
/// was only ever a search summary. The paper couldn't be had, so what it counts as feeding isn't known.)
#[test]
#[should_panic(expected = "hares are up too short a time in January")]
fn hares_are_up_as_long_as_measured_in_january() {
    let h = january(HARE_I, 24).2;
    assert!(h <= 9.1, "too long: {h:.1} h");
    assert!(h >= 7.5, "hares are up too short a time in January: {h:.1} h, not 7.5 to 9");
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

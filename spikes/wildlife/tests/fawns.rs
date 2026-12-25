//! Roe fawns lie hidden and are suckled: with no fox about, does raise most of them to eight weeks,
//! and a hidden fawn stays put but for its mother's visits.
//!
//! **No foxes here, on purpose:** this is about the does. A fox takes fawns by chance, so with one
//! about, a doe that stopped feeding hers would look the same as a bad year for fawns. Foxes hunting
//! hidden fawns, and does driving them off, are tested in `fawns_and_foxes.rs`.
use fv_wildlife::body::Intent;
use fv_wildlife::brain::MindBrain;
use fv_wildlife::sim::Sim;
use fv_wildlife::species::*;
use fv_wildlife::units::DAY;

#[test]
fn hidden_fawns_lie_still_and_are_fed() {
    let mut s = Sim::new(4, 64, 64);
    let mut b = MindBrain::new();
    // May, when fawns are born; an empty valley till then.
    while s.day() < 145 { s.step(&mut b); }
    let (w, h) = (s.valley.width_cm(), s.valley.height_cm());
    for k in 0..6u64 {
        let x = (fv_mind_lab::rng::hash(4, k, 1, 0xf0) % w as u64) as i32;
        let y = (fv_mind_lab::rng::hash(4, k, 2, 0xf0) % h as u64) as i32;
        let doe = s.place(ROE_I, true, 900, x, y);
        let fawn = s.place(ROE_I, k % 2 == 0, 0, x, y);
        let i = s.index_of(fawn).unwrap();
        s.animals[i].mother = Some(doe);
    }
    s.close_books();
    b.adopt(&s);
    let (mut still, mut ticks) = (0u64, 0u64);
    while s.day() < 145 + 56 {
        s.step(&mut b);
        for a in s.animals.iter().filter(|a| a.sp == ROE_I && a.mother.is_some() && a.age_d(s.tick) < 14) {
            ticks += 1;
            if matches!(a.intent, Intent::Rest | Intent::Sleep) { still += 1; }
        }
    }
    let lost: Vec<(u32, String)> = s.diag.life.iter().filter(|e| e.sp == ROE_I && e.cause.is_some()).map(|e| (e.age_d, format!("{:?}", e.cause))).collect();
    let hungry = lost.iter().filter(|l| l.1.contains("Hunger")).count();
    // Live weight (g): lean is dry matter, about 27 % of the fat-free body [U: the usual figure for
    // mammals], and fat holds no water.
    let kg: Vec<i64> = s.animals.iter().filter(|a| a.sp == ROE_I && a.mother.is_some()).map(|a| (a.lean * 1000 / 268 + a.fat) / 1000).collect();
    println!("lost {lost:?}, still {} per mille of their first two weeks, fawns at 8 weeks (g) {kg:?}", still * 1000 / ticks.max(1));
    // Fawns grew 124 to 156 g a day from 1.5-1.6 kg at birth (Gaillard, Delorme & Jullien 1993, *Oecologia* 94: 57-61; Andersen
    // & Linnell 1998, *Can. J. Zool.* 76: 1217-1225; Pelliccioni et al. 2004, *Wildl. Biol.* 10 [S, abstracts]): 8.4 to
    // 10.3 kg after 56 days if they kept it up, which older fawns do not quite. Below the least by a fifth
    // or above the most fails.
    let mean = kg.iter().sum::<i64>() / kg.len().max(1) as i64;
    assert!((6_700..=10_300).contains(&mean), "fawns weigh {mean} g at eight weeks");
    assert_eq!(hungry, 0, "fawns or does starved");
    assert!(still * 10 >= ticks * 9, "hidden fawns lay still {still} of {ticks} ticks");
}

/// Leverets weigh at weaning what suckled ones did: 678 to 690 g at 28 days, from about 125 at birth (Valencak & Ruf 2009, *J. Comp. Physiol. B*
/// 179: 933-943 [S]: captive, litters of three, with pellets to eat too). The whole animal is weighed, fat and all: on twice the milk their lean
/// was right and they were 1,031 to 1,056 g.
#[test]
fn leverets_weigh_what_suckled_ones_do_at_weaning() {
    let mut s = Sim::new(4, 80, 80);
    let c = s.valley.width_cm() / 2;
    for i in 0..6 { s.place(HARE_I, true, 800, c / 2 + i * c / 6, c / 2 + (i % 3) * c / 3); }
    let t = s.tick;
    for a in s.animals.iter_mut() { a.preg_n = 3; a.preg_due = t + 110 * DAY; }
    s.close_books();
    let mut b = MindBrain::new();
    b.adopt(&s);
    while s.day() < 110 + 28 { for _ in 0..DAY { s.step(&mut b); } }
    let g: Vec<i64> = s.animals.iter().filter(|a| (26..=29).contains(&a.age_d(s.tick))).map(|a| a.weight_g()).collect();
    println!("leverets at {:?} days: {g:?} g", s.animals.iter().filter(|a| a.mother.is_some()).map(|a| a.age_d(s.tick)).max());
    assert!(g.len() >= 6, "too few left to judge: {g:?}");
    let mean = g.iter().sum::<i64>() / g.len() as i64;
    assert!((550..=850).contains(&mean), "leverets of 28 days weigh {mean} g, not about 680");
}

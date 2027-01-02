//! Every adult sleeps some of every day. A mind can hold on to a walk to the spot its body stands
//! on; when that counted as walking, about half the adult roe, hares and tits never slept.
use fv_wildlife::body::Intent;
use fv_wildlife::brain::MindBrain;
use fv_wildlife::sim::Sim;
use fv_wildlife::species::*;
use fv_wildlife::units::*;
use std::collections::BTreeMap;

#[test]
fn adults_sleep_every_day() { all_sleep(3, 64, &[(ROE_I, 6), (HARE_I, 12), (TIT_I, 20)]); }

/// Crowded in January (the soak's bugs 21 and 22): hungry roe grazed round the
/// clock for days, and hares walked a step to cover and a step back all night.
#[test]
fn crowded_and_hungry_animals_still_sleep() { all_sleep(979_719, 40, &[(ROE_I, 14), (HARE_I, 20)]); }

/// In a valley with no wood in sight nobody slept: a drowsy animal waited for cover to walk to (the
/// soak's bug 23).
#[test]
fn animals_sleep_where_there_is_no_cover() {
    let bare = |s: &mut Sim| for t in &mut s.valley.tiles { t.hab = fv_wildlife::world::Habitat::Open; t.veg[2] = 0; };
    all_sleep_in(5, 40, &[(ROE_I, 4), (HARE_I, 8), (TIT_I, 10)], bare);
}

/// Great tits find food by sight. They once fed in the dark, and in January some
/// never slept (the soak's bug 23).
#[test]
fn great_tits_do_not_feed_in_the_dark() {
    let mut s = Sim::new(149, 40, 40);
    for j in 0..16 { s.place(TIT_I, j % 2 == 0, 400, 4_000 + j as i32 * 1_500, 16_000); }
    s.close_books();
    let mut b = MindBrain::new();
    b.adopt(&s);
    let (mut dark, mut fed, mut asleep, mut by_day) = (0u32, 0u32, 0u32, 0u32);
    for _ in 0..3 * DAY {
        s.step(&mut b);
        let night = fv_wildlife::brain::day_drowsy(s.doy(), ((s.tick - fv_wildlife::sim::EPOCH) % DAY) as i64) > 830;
        for x in &s.animals {
            let eats = matches!(x.intent, Intent::Forage { .. });
            if night { dark += 1; fed += eats as u32; asleep += matches!(x.intent, Intent::Sleep) as u32; } else { by_day += eats as u32; }
        }
    }
    println!("{dark} bird-ticks in the dark: {fed} feeding, {asleep} asleep; {by_day} feeding by day");
    assert!(dark > 10_000 && by_day > 1_000);
    assert_eq!(fed, 0, "fed in the dark");
    assert!(asleep * 10 > dark * 8, "asleep {asleep} of {dark} in the dark");
}

/// Uneasy for days on end, but not alarmed: hares still sleep once worn out (the soak's bug 29: something they
/// were wary of stayed in sight, and they stood awake and unfed for a week).
#[test]
fn uneasy_hares_still_sleep() {
    let mut s = Sim::new(5, 40, 40);
    for j in 0..6 { s.place(HARE_I, j % 2 == 0, 400, 6_000 + j as i32 * 3_000, 16_000); }
    s.close_books();
    let mut b = MindBrain::new();
    b.adopt(&s);
    for w in &mut b.minds { w.mind.held.pin_stress = Some(467); }
    let mut slept: BTreeMap<u32, u32> = BTreeMap::new();
    for t in 0..6 * DAY { s.step(&mut b); if t >= 3 * DAY { for x in &s.animals { *slept.entry(x.id).or_default() += matches!(x.intent, Intent::Sleep) as u32; } } }
    let h: Vec<u32> = slept.values().map(|t| t * 24 / DAY / 3).collect();
    println!("hours asleep a day, uneasy all the time: {h:?}");
    assert!(h.len() == 6 && h.iter().all(|&h| h >= 3), "{h:?}");
}

/// Kept with no fat and on the edge of starving, hares still sleep some of every day (life soak seed 99014: they grazed
/// for two days and more without a stop).
#[test]
fn starving_hares_still_sleep() { starving(None); }

/// And under the law of sleep (`brain::SleepLaw`), the need for sleep staying short of the most there is: a check that the law is stable, not
/// something measured.
#[test]
fn starving_hares_still_sleep_by_the_law_of_sleep() { starving(Some("sleepmice")); starving(Some("sleeppeople")); }

fn starving(trial: Option<&str>) {
    let mut s = Sim::new(5, 40, 40);
    for j in 0..6 { s.place(HARE_I, j % 2 == 0, 400, 6_000 + j as i32 * 3_000, 16_000); }
    s.close_books();
    let mut b = MindBrain::new();
    if let Some(n) = trial { b = b.trial(n); }
    b.adopt(&s);
    let lean = s.animals[0].species().body.lean_mg * 78 / 100;
    let (mut slept, mut starving, mut ticks): (BTreeMap<u32, u32>, u64, u64) = Default::default();
    let mut most = 0;
    for t in 0..6 * DAY {
        // (Held there by hand, outside the books, which this test does not check.)
        for a in &mut s.animals { a.fat = 0; a.lean = lean; }
        s.step(&mut b);
        if t < 2 * DAY { continue; }
        if trial.is_some() { most = most.max(b.minds.iter().map(|w| w.awake).max().unwrap()); }
        for x in &s.animals {
            *slept.entry(x.id).or_default() += matches!(x.intent, Intent::Sleep) as u32;
            starving += (fv_wildlife::brain::felt_hours(x) < 24) as u64; ticks += 1;
        }
    }
    let h: Vec<u32> = slept.values().map(|t| t * 24 / DAY / 4).collect();
    if trial.is_some() { println!("{trial:?}: most need for sleep {most} of 1,000,000"); assert!(most < 1_000_000); }
    println!("hours asleep a day, on the edge of starving {} % of the time: {h:?}", starving * 100 / ticks);
    assert!(starving * 10 > ticks * 9, "not starving enough to test it");
    assert!(h.len() == 6 && h.iter().all(|&h| h >= 2), "{h:?}");
}

fn all_sleep(seed: u64, size: i32, who: &[(u8, u32)]) { all_sleep_in(seed, size, who, |_| ()) }

fn all_sleep_in(seed: u64, size: i32, who: &[(u8, u32)], change: impl Fn(&mut Sim)) {
    let mut s = Sim::new(seed, size, size);
    change(&mut s);
    let (w, h) = (s.valley.width_cm(), s.valley.height_cm());
    let mut k = 0u64;
    for &(sp, n) in who {
        for j in 0..n {
            k += 1;
            let x = (fv_mind_lab::rng::hash(seed, k, 1, 0xf0) % w as u64) as i32;
            let y = (fv_mind_lab::rng::hash(seed, k, 2, 0xf0) % h as u64) as i32;
            s.place(sp, j % 2 == 0, ALL[sp as usize].family.mature_d + 100, x, y);
        }
    }
    s.close_books();
    let mut b = MindBrain::new();
    b.adopt(&s);
    // The first days are spent finding a place to keep; the fault showed once they had one.
    let (settle, watch) = (10, 3);
    for day in 0..settle + watch {
        let mut m: BTreeMap<u32, (u8, u32, u32)> = BTreeMap::new();
        for _ in 0..DAY {
            s.step(&mut b);
            for x in &s.animals {
                let r = m.entry(x.id).or_insert((x.sp, 0, 0));
                r.1 += 1;
                if matches!(x.intent, Intent::Sleep) { r.2 += 1; }
            }
        }
        if day < settle { continue; }
        for &(sp, _) in who {
            let v: Vec<u32> = m.values().filter(|r| r.0 == sp && r.1 == DAY as u32).map(|r| r.2).collect();
            assert!(!v.is_empty(), "no {} left to watch", ALL[sp as usize].name);
            let awake = v.iter().filter(|&&t| t == 0).count();
            println!("day {day} {}: {} watched, {awake} never slept, mean {} h", ALL[sp as usize].name, v.len(), v.iter().sum::<u32>() * 24 / DAY as u32 / v.len() as u32);
            assert!(awake == 0, "day {day}: {awake} of {} {} never slept", v.len(), ALL[sp as usize].name);
        }
    }
}

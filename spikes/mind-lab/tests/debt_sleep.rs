//! Lead note 6b8q (`debtsleep`): a body awake far too long falls asleep against its will, on its
//! sleep debt alone, and sleeps until the debt is slept down. And `resthere` for villagers.
use fv_mind_lab::wild::bridge::{debt_after, debt_feel, MentalExt20, DEBT_FALL_S, DEBT_FORCE, DEBT_RISE_S, DEBT_WAKE};
use fv_mind_lab::wild::save::{load, save};
use fv_mind_lab::wild::sense::Act;
use fv_mind_lab::wild::sim::{expand_mode, Sim, Spec, GAME_ARM_29DEC as GAME_ARM};
use fv_mind_lab::wild::world::TICK;

fn mode() -> String { expand_mode(&format!("{GAME_ARM}+nonight+resthere+debtsleep")) }

#[test]
fn the_debt_takes_a_sleepless_night_to_force_sleep_and_hours_to_sleep_down() {
    // From a night's sleep (S 0.1), awake feed by feed.
    let mut e = MentalExt20 { s: 100_000, ..Default::default() };
    let mut secs = 0;
    while !e.forced { debt_feel(&mut e, false, TICK as i64); secs += TICK; assert!(secs < 72 * 3600, "never forced"); }
    let h = secs as f64 / 3600.0;
    assert!((30.0..36.0).contains(&h), "forced after {h:.1} h awake");
    assert!(e.s >= DEBT_FORCE && e.n == 1);
    // A normal waking day (16 h) never forces it.
    let mut d = MentalExt20 { s: 100_000, ..Default::default() };
    for _ in 0..16 * 3600 / TICK { debt_feel(&mut d, false, TICK as i64); }
    assert!(!d.forced && d.s < DEBT_FORCE, "{}", d.s);
    // Asleep, it falls; the latch holds until under DEBT_WAKE.
    let mut secs = 0;
    while e.forced { debt_feel(&mut e, true, TICK as i64); secs += TICK; assert!(secs < 24 * 3600); }
    let h = secs as f64 / 3600.0;
    assert!((4.0..5.5).contains(&h), "slept down in {h:.1} h");
    assert!(e.s < DEBT_WAKE && e.n == 1);
}

#[test]
fn a_body_past_its_debt_sleeps_where_it_is_until_it_is_slept_down() {
    let mut s = Sim::build(&Spec::new(&mode(), 1, 3));
    s.run_days(1, 1);
    // An adult awake now (mid-morning of day 2: the run starts at dawn).
    let order: Vec<usize> = (0..s.folk.len()).collect();
    for _ in 0..(4 * 3600 / TICK) { s.step(1, &order); }
    let i = (0..s.folk.len()).find(|&i| { let b = &s.w.bodies[i]; b.alive && !b.wanderer && !b.asleep && s.w.age(i) >= 16 * 365 && !matches!(b.act, Act::Flee { .. }) }).expect("an adult awake");
    assert!(!s.folk[i].ext20.forced);
    s.folk[i].ext20.s = DEBT_FORCE;
    let mut asleep_at = None;
    for k in 0..30 {
        s.step(1, &order);
        if s.w.bodies[i].asleep { asleep_at = Some(k); break; }
    }
    assert!(asleep_at.is_some(), "slot {i} didn't fall asleep: {:?}", s.w.bodies[i].act);
    assert!(s.folk[i].ext20.forced && s.folk[i].ext20.n == 1);
    // It stays asleep, whatever its mind wants, until the debt is slept down.
    let mut ticks = 0;
    while s.folk[i].ext20.forced {
        s.step(1, &order); ticks += 1;
        if !s.w.bodies[i].alive { return; }
        assert!(s.w.bodies[i].asleep || matches!(s.w.bodies[i].act, Act::Flee { .. } | Act::Strike(_)), "woke at tick {ticks} still forced: {:?}", s.w.bodies[i].act);
        assert!(ticks < 8 * 3600 / TICK, "still forced after 8 h");
    }
    assert!(s.folk[i].ext20.s < DEBT_WAKE);
}

#[test]
fn the_debt_is_saved_and_a_loaded_run_goes_on_the_same() {
    let mut a = Sim::build(&Spec::new(&mode(), 1, 4));
    a.run_days(2, 1);
    assert!(a.folk.iter().any(|v| v.ext20.s > 0), "the debt is kept");
    let f = save(&mut a, &[]);
    let mut b = load(&f).expect("loads").sim;
    assert_eq!(a.state_hash(), b.state_hash());
    for (x, y) in a.folk.iter().zip(&b.folk) { assert_eq!(x.ext20, y.ext20); }
    a.run_days(1, 1); b.run_days(1, 1);
    assert_eq!(a.state_hash(), b.state_hash(), "a day after loading");
}

#[test]
fn the_parts_change_nothing_when_off_and_rest_here_is_for_villagers_only() {
    let off = Sim::build(&Spec::new(&expand_mode(GAME_ARM), 1, 1));
    assert!(off.folk.iter().all(|v| v.ext20 == MentalExt20::default() && !v.p.m.cfg.rest_here));
    let on = Sim::build(&Spec::new(&mode(), 1, 1));
    for (i, v) in on.folk.iter().enumerate() { assert_eq!(v.p.m.cfg.rest_here, !on.w.bodies[i].wanderer); }
}

#[test]
fn nightlinks_seeds_the_evening_links_and_keeps_the_night_rule() {
    let links = |m: &str| { let s = Sim::build(&Spec::new(&expand_mode(m), 1, 1)); (s.setup.bridge.no_night, s.folk.iter().map(|v| { let st = &v.p.m.store; let mut out = vec![]; fv_mind_lab::store::Store::links(st, fv_mind_lab::store::Store::id(st, "evening"), &mut out); out.len() }).sum::<usize>()) };
    let (off_rule, off_n) = links(GAME_ARM);
    let (b_rule, b_n) = links(&format!("{GAME_ARM}+nightlinks"));
    let (ab_rule, ab_n) = links(&format!("{GAME_ARM}+seednight"));
    assert!(!off_rule && !b_rule && ab_rule, "the night rule: off {off_rule}, B {b_rule}, A+B {ab_rule}");
    assert!(b_n > off_n && b_n == ab_n, "evening links: off {off_n}, B {b_n}, A+B {ab_n}");
}

/// The shared law: a person's feed is it with a person's time constants, and any
/// other body's constants give the same curve, which stays within 0 to 1.
#[test]
fn one_law_of_sleep_serves_every_body() {
    let (mut e, mut s) = (MentalExt20::default(), 0);
    let mut most = 0;
    for i in 0..20 * 86_400 / TICK {
        let asleep = i * TICK % 86_400 >= 16 * 3600;
        debt_feel(&mut e, asleep, TICK as i64);
        s = debt_after(s, asleep, TICK as i64, DEBT_RISE_S, DEBT_FALL_S);
        assert_eq!(e.s, s);
        most = most.max(s);
    }
    assert!(most < 1_000_000);
    // From rest, one time constant awake brings the debt to 1 - 1/e, and one asleep to 1/e of it.
    for (rise, fall) in [(29_880i64, 6_120i64), (DEBT_RISE_S, DEBT_FALL_S)] {
        let mut s = 0;
        for _ in 0..rise / 15 { s = debt_after(s, false, 15, rise, fall); }
        assert!((s - 632_121).abs() < 2_000, "{s}");
        let top = s as i64;
        for _ in 0..fall / 15 { s = debt_after(s, true, 15, rise, fall); }
        assert!((s as i64 - top * 367_879 / 1_000_000).abs() < 2_000, "{s}");
    }
    assert_eq!((debt_after(1_000_000, false, i64::from(u16::MAX), 29_880, 6_120), debt_after(500, true, 86_400, 29_880, 6_120)), (1_000_000, 0));
}

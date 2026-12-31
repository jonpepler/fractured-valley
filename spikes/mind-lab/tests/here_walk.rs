//! Lead note 85v4 (`herewalk`): one meaning of "here" for the world and the mind. A walk the world
//! would count as arrived at once isn't offered to the mind; what being there allows is. On in
//! every mode (a fault fix); `noherewalk` shows the fault the tests check is gone.
use fv_mind_lab::wild::feed;
use fv_mind_lab::wild::sense::Outcome;
use fv_mind_lab::wild::sim::{expand_mode, Sim, Spec, GAME_ARM_28DEC as GAME_ARM};
// (These are tests of a part, made on the 28 Dec game arm, before the part was in it.)
use fv_mind_lab::wild::world::{What, DAY_S, FED_CAP, TICK};

fn sim(extra: &str, seed: u64, days: u32) -> Sim { Sim::build(&Spec::new(&expand_mode(&format!("{GAME_ARM}{extra}")), seed, days)) }
fn d2(ax: i32, ay: i32, bx: i32, by: i32) -> i64 { ((ax - bx) as i64).pow(2) + ((ay - by) as i64).pow(2) }

/// Over `days`, how many times a body asked for a walk the world counted as done before it began
/// (an `Arrived` at something the body already stood at), and how many of those came straight
/// after the same one.
fn empty_walks(extra: &str, seed: u64, days: u32) -> (u64, u64) {
    let mut s = sim(extra, seed, days);
    let order: Vec<usize> = (0..s.folk.len()).collect();
    let mut last: Vec<Option<fv_mind_lab::wild::sense::Handle>> = vec![];
    let (mut n, mut again) = (0, 0);
    for _ in 0..days as u64 * DAY_S / TICK {
        let here: Vec<Vec<fv_mind_lab::wild::sense::Handle>> = (0..s.w.bodies.len()).map(|i| if s.w.bodies[i].alive { feed::build(&s.w, i).0.here } else { vec![] }).collect();
        s.step(1, &order);
        if last.len() < here.len() { last.resize(here.len(), None); }
        for i in 0..here.len().min(s.w.bodies.len()) {
            let e = s.w.bodies[i].outcomes.iter().find_map(|o| match o { Outcome::Arrived(h) if here[i].contains(h) => Some(*h), _ => None });
            if let Some(h) = e { n += 1; if last[i] == Some(h) { again += 1; } }
            last[i] = e;
        }
    }
    (n, again)
}


/// With the night rule off, on day 2 at 19:00: the adults awake within 20 m of a hearth, fed full
/// (not hungry). The same state goes on with and without `herewalk`; who is asleep 3 h later.
fn at_hearth_sleep(seed: u64) -> (Vec<usize>, Vec<bool>, Vec<bool>) {
    let mut a = sim("+nonight+noherewalk", seed, 3);
    a.run_days(1, 1);
    let order: Vec<usize> = (0..a.folk.len()).collect();
    for _ in 0..(13 * 3600 / TICK) { a.step(1, &order); }
    let hearth = |s: &Sim, i: usize| { let b = &s.w.bodies[i]; s.w.places.iter().any(|q| matches!(q.what, What::Hearth(_)) && d2(q.x, q.y, b.x, b.y) < 20 * 20) };
    let who: Vec<usize> = (0..a.folk.len()).filter(|&i| { let b = &a.w.bodies[i]; b.alive && !b.wanderer && !b.asleep && a.w.age(i) >= 16 * 365 && hearth(&a, i) }).collect();
    for &i in &who { a.w.bodies[i].fed = FED_CAP; }
    let mut b = a.clone();
    b.setup.bridge.here_walk = true;
    for _ in 0..(3 * 3600 / TICK) { a.step(1, &order); b.step(1, &order); }
    (who.clone(), who.iter().map(|&i| a.w.bodies[i].asleep).collect(), who.iter().map(|&i| b.w.bodies[i].asleep).collect())
}


/// Day 2, mid-morning: an adult put by its own village's larder, made hungry; the larder full or
/// emptied. Over 3 h: whether it ate, and the walks it asked for to that larder that were done
/// before they began (an `Arrived` while already there), with how many came in the last 2 h.
fn at_larder(extra: &str, seed: u64, full: bool) -> (bool, u32, u32) {
    let mut s = sim(extra, seed, 3);
    s.run_days(1, 1);
    let order: Vec<usize> = (0..s.folk.len()).collect();
    for _ in 0..(3 * 3600 / TICK) { s.step(1, &order); }
    let i = (0..s.folk.len()).find(|&i| { let b = &s.w.bodies[i]; b.alive && !b.wanderer && !b.asleep && s.w.age(i) >= 16 * 365 }).expect("an adult");
    let v = s.w.bodies[i].village;
    let k = s.w.places.iter().position(|q| q.what == What::Larder(v)).expect("its larder");
    let h = s.w.handle_of_place(k);
    let (x, y) = (s.w.places[k].x, s.w.places[k].y);
    { let b = &mut s.w.bodies[i]; b.x = x + 3; b.y = y; b.fed = FED_CAP / 10; }
    if full { s.w.places[k].amount = s.w.places[k].amount.max(50_000); } else { s.w.places[k].amount = 0; }
    let eaten0 = s.w.bodies[i].eaten;
    let (mut empty, mut late) = (0, 0);
    for t in 0..(3 * 3600 / TICK) {
        if !full { s.w.places[k].amount = 0; }
        s.step(1, &order);
        if s.w.bodies[i].outcomes.iter().any(|o| matches!(o, Outcome::Arrived(g) if *g == h)) && { let b = &s.w.bodies[i]; d2(b.x, b.y, x, y) <= 12 * 12 } { empty += 1; if t >= 3600 / TICK { late += 1; } }
    }
    (s.w.bodies[i].eaten > eaten0, empty, late)
}


#[test]
fn tired_and_fed_at_a_hearth_after_dark_they_choose_sleep_with_the_night_rule_off() {
    for seed in [1, 2] {
        let (who, off, on) = at_hearth_sleep(seed);
        assert!(!who.is_empty(), "seed {seed}: nobody awake at a hearth at 19:00");
        // Before the cure some stood awake at the hearth; with it every one of them sleeps.
        assert!(off.iter().any(|a| !a), "seed {seed}: the fault didn't show without herewalk: {off:?}");
        assert!(on.iter().all(|&a| a), "seed {seed}: awake with herewalk: {who:?} {on:?}");
    }
}

#[test]
fn a_place_within_reach_is_here_and_one_just_outside_is_not() {
    let mut s = sim("+herewalk", 1, 2);
    s.run_days(1, 1);
    let order: Vec<usize> = (0..s.folk.len()).collect();
    for _ in 0..(4 * 3600 / TICK) { s.step(1, &order); }
    let i = (0..s.folk.len()).find(|&i| { let b = &s.w.bodies[i]; b.alive && !b.wanderer && !b.asleep && s.w.age(i) >= 16 * 365 }).expect("an adult");
    let v = s.w.bodies[i].village;
    for (name, want) in [("larder", What::Larder(v)), ("well", What::Well(v)), ("hut", What::Hut(v))] {
        let Some(k) = s.w.places.iter().position(|q| q.what == want) else { panic!("no {name}") };
        let h = s.w.handle_of_place(k);
        let (x, y) = (s.w.places[k].x, s.w.places[k].y);
        // The world's own test: a walk ends within 12 m (ARRIVE and its margin).
        for (dx, here) in [(0, true), (12, true), (13, false), (40, false)] {
            { let b = &mut s.w.bodies[i]; b.x = x + dx; b.y = y; }
            assert_eq!(s.w.arrived(i, fv_mind_lab::wild::world::Target::Place(k)), here, "{name} at {dx} m: the world's test");
            let f = feed::build(&s.w, i).0;
            assert_eq!(f.here.contains(&h), here, "{name} at {dx} m: reported as here {:?}", f.here);
        }
    }
}

#[test]
fn hungry_at_a_full_larder_they_eat_and_at_an_empty_one_they_stop_asking() {
    // (Not a sign of the fault: these hold without herewalk too, so the loop was never hunger.)
    for seed in 1..=3 {
        let (ate, _, _) = at_larder("+herewalk", seed, true);
        assert!(ate, "seed {seed}: didn't eat at a full larder");
        let (_, _, late) = at_larder("+herewalk", seed, false);
        assert_eq!(late, 0, "seed {seed}: still asking for the empty larder after an hour");
    }
}

#[test]
fn over_days_in_a_village_nobody_asks_for_a_finished_walk_twice_running() {
    let (n_off, again_off) = empty_walks("+noherewalk", 2, 3);
    let (n_on, again_on) = empty_walks("+herewalk", 2, 3);
    assert!(again_off > 100, "the fault didn't show without herewalk: {n_off} empty walks, {again_off} repeated");
    assert_eq!(again_on, 0, "with herewalk: {n_on} empty walks, {again_on} repeated");
    assert!(n_on * 100 < n_off, "with herewalk: {n_on} empty walks against {n_off}");
}

#[test]
fn herewalk_keeps_no_state_a_loaded_run_goes_on_the_same_and_is_on_by_default() {
    assert!(sim("", 1, 1).setup.bridge.here_walk && !sim("+noherewalk", 1, 1).setup.bridge.here_walk);
    let mut a = sim("+herewalk", 1, 3);
    a.run_days(1, 1);
    let f = fv_mind_lab::wild::save::save(&mut a, &[]);
    let mut b = fv_mind_lab::wild::save::load(&f).expect("loads").sim;
    assert_eq!(a.state_hash(), b.state_hash());
    a.run_days(1, 1); b.run_days(1, 1);
    assert_eq!(a.state_hash(), b.state_hash(), "a day after loading");
}

#[test]
fn a_file_from_before_herewalk_loads_without_it_and_goes_on_the_same() {
    let mut a = sim("+noherewalk+noplants4", 1, 3);
    a.run_days(1, 1);
    let old = fv_mind_lab::wild::save::save_version(&mut a, &[], 5);
    let mut b = fv_mind_lab::wild::save::load(&old).expect("a version 5 file opens").sim;
    assert!(!b.setup.bridge.here_walk, "a version 5 file is a run without herewalk");
    a.run_days(1, 1); b.run_days(1, 1);
    assert_eq!(a.state_hash(), b.state_hash(), "a day after loading");
}

#[test]
#[should_panic(expected = "without herewalk")]
fn a_run_with_herewalk_is_not_written_as_an_older_version() {
    let mut a = sim("", 1, 1);
    let _ = fv_mind_lab::wild::save::save_version(&mut a, &[], 5);
}

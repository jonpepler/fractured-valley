//! Lead note bld7 (`nightmind`, off until judged): the night is the mind's. Design: the store's
//! `research/mind-lab/night-in-the-mind-design.md`. Before it, a person's tiredness stopped at 900
//! and went at about 00:30 (the evening's drowsiness ended when the bright sky swung east), nothing
//! told the mind how long it had been awake, and a rule in the bridge laid bodies down some hours
//! into the dark, sparing any walk to a place. So people walked all night between two places
//! (seed 2, body 120, 18 Sep; body 173, 24 Aug), the place walked to fading from thought on the way.
//! With it: no rule lays anyone down; tiredness is the two-process model's, the body's sleep debt
//! against a body clock set by the dusk it sees, and sleep ends when the debt is down to the lower
//! threshold, not at daylight; where a walk is going stays in thought.
use fv_mind_lab::mind::Action;
use fv_mind_lab::wild::fixed::dist;
use fv_mind_lab::wild::sense::Act;
use fv_mind_lab::wild::sim::{expand_mode, Sim, Spec, GAME_ARM, GAME_ARM_29DEC};
use fv_mind_lab::wild::world::{Target, DAY_S, TICK};

fn arm(parts: &str) -> String { expand_mode(&format!("{GAME_ARM_29DEC}+fuelwet+woodland+fvweather{parts}")) }
fn adult(s: &Sim, i: usize) -> bool { let b = &s.w.bodies[i]; b.alive && !b.wanderer && s.w.age(i) >= 16 * 365 && i < s.folk.len() }

/// Every adult night from the second to the sixth, seed 1: nobody goes without sleep from 18:00 to
/// 08:00, nearly everyone is asleep at 01:00, and every adult asleep then lay down by its own mind's
/// choice (its last think chose to sleep). A night's sleep (18:00 to 12:00) is on average within the
/// sleep period measured in foragers, 6.9-8.5 h (Yetish et al. 2015), and almost nobody sleeps at
/// 14:00 (before the body clock, people slept 10.6 h a night and dozed from mid-afternoon).
#[test]
fn people_choose_to_sleep_at_night() {
    let mut s = Sim::build(&Spec::new(&arm("+nightmind"), 1, 7));
    assert!(s.setup.bridge.night_mind && s.folk.iter().all(|v| v.p.m.cfg.sleep_debt && v.p.m.cfg.goal_context));
    let o: Vec<usize> = (0..s.folk.len()).collect();
    let (mut nights, mut sleepless, mut at1, mut asleep1, mut chose) = (0, 0, 0, 0, 0);
    let (mut long_ticks, mut longs, mut at14, mut asleep14) = (0u64, 0u64, 0, 0);
    let mut slept: Vec<bool> = vec![false; s.w.bodies.len()];
    let mut long: Vec<u64> = vec![0; s.w.bodies.len()];
    while s.w.t / DAY_S < 6 {
        s.step(1, &o);
        let tod = s.w.t % DAY_S;
        if slept.len() < s.w.bodies.len() { slept.resize(s.w.bodies.len(), false); long.resize(s.w.bodies.len(), 0); }
        for i in 0..s.w.bodies.len() {
            if !adult(&s, i) { continue; }
            if (tod >= 18 * 3600 || tod < 8 * 3600) && s.w.bodies[i].asleep { slept[i] = true; }
            if tod / TICK == 8 * 3600 / TICK - 1 && s.w.t >= DAY_S { nights += 1; if !slept[i] { sleepless += 1; } slept[i] = false; }
            if (tod >= 18 * 3600 || tod < 12 * 3600) && s.w.bodies[i].asleep { long[i] += 1; }
            if tod / TICK == 12 * 3600 / TICK - 1 && s.w.t >= DAY_S { long_ticks += long[i]; longs += 1; long[i] = 0; }
            if tod == 14 * 3600 { at14 += 1; if s.w.bodies[i].asleep { asleep14 += 1; } }
            if tod == 3600 {
                at1 += 1;
                if s.w.bodies[i].asleep { asleep1 += 1; if s.folk[i].p.m.last.action == Some(Action::Sleep) { chose += 1; } }
            }
        }
    }
    let mean_min = long_ticks * TICK / 60 / longs.max(1);
    eprintln!("nights {nights} sleepless {sleepless}; at 01:00 {asleep1} of {at1} asleep, {chose} by choice; night's sleep {mean_min} min; at 14:00 {asleep14} of {at14} asleep");
    assert!(nights > 400, "enough nights: {nights}");
    assert_eq!(sleepless, 0, "no adult night without sleep");
    assert!(asleep1 * 10 >= at1 * 9, "at least 9 in 10 asleep at 01:00: {asleep1} of {at1}");
    assert_eq!(chose, asleep1, "everyone asleep at 01:00 chose it");
    assert!((414..=510).contains(&mean_min), "a night's sleep within 6.9-8.5 h: {mean_min} min");
    assert!(asleep14 * 100 <= at14, "at most 1 in 100 asleep at 14:00: {asleep14} of {at14}");
}

/// Off, the night is as it was: the bridge's rule, no debt felt, the walk's goal not in thought.
#[test]
fn off_by_default() {
    let s = Sim::build(&Spec::new(&arm(""), 1, 2));
    assert!(!s.setup.bridge.night_mind && s.folk.iter().all(|v| !v.p.m.cfg.goal_context));
}

/// Where a walk under way is going is put into thought at each think, as the place underfoot is:
/// over two evenings, every think of an adult that walks on to the goal it had before the think
/// injected that goal's node (a goal is set after the choice, so a walk just begun has none yet).
#[test]
fn the_walk_under_way_stays_in_mind() {
    let mut s = Sim::build(&Spec::new(&arm("+nightmind"), 1, 4));
    let o: Vec<usize> = (0..s.folk.len()).collect();
    let (mut thinks, mut held) = (0, 0);
    let mut last: Vec<u64> = vec![0; s.folk.len()];
    let mut was: Vec<Option<u32>> = vec![None; s.folk.len()];
    while s.w.t / DAY_S < 3 {
        s.step(1, &o);
        let tod = s.w.t % DAY_S;
        if s.w.t / DAY_S < 1 || !(15 * 3600..22 * 3600).contains(&tod) { continue; }
        for i in 0..s.folk.len().min(s.w.bodies.len()) {
            if !adult(&s, i) { continue; }
            let m = &s.folk[i].p.m;
            let th = s.folk[i].mental.stats.thinks;
            if th == last[i] { continue; }
            last[i] = th;
            let before = std::mem::replace(&mut was[i], m.goal);
            // (A walk carried on to the goal it had before this think: the goal was there to put in.)
            let Some(Action::WalkTo { .. }) = m.last.action else { continue };
            let (Some(g), Some(g0)) = (m.goal, before) else { continue };
            if g != g0 { continue; }
            if m.last.inject.iter().any(|x| x.0 == g) { held += 1; }
            thinks += 1;
        }
    }
    eprintln!("walking thinks with a goal {thinks}, the goal in thought {held}");
    assert!(thinks > 100, "enough walking thinks: {thinks}");
    assert_eq!(held, thinks, "the goal is put into thought");
}

/// Danger still turns a walk: a walker more than 800 m from the place it walks to, on day 4 after
/// 17:00, with a hungry wolf pack put 250 m ahead on its way, flees or turns within two ticks.
#[test]
fn a_wolf_ahead_turns_the_walk() {
    let mut s = Sim::build(&Spec::new(&arm("+nightmind"), 1, 6));
    let o: Vec<usize> = (0..s.folk.len()).collect();
    while s.w.t < 4 * DAY_S + 17 * 3600 { s.step(1, &o); }
    let mut who = None;
    for _ in 0..60 {
        s.step(1, &o);
        for i in 0..s.w.bodies.len().min(s.folk.len()) {
            if !adult(&s, i) { continue; }
            let b = &s.w.bodies[i];
            let Act::WalkTo(h) = b.act else { continue };
            let Some(Target::Place(p)) = s.w.resolve(h) else { continue };
            let (tx, ty) = (s.w.places[p].x, s.w.places[p].y);
            let d = dist((tx - b.x) as i64, (ty - b.y) as i64);
            if d < 800 { continue; }
            let (wx, wy) = (b.x + ((tx - b.x) as i64 * 250 / d) as i32, b.y + ((ty - b.y) as i64 * 250 / d) as i32);
            s.w.packs[0].x = wx; s.w.packs[0].y = wy; s.w.packs[0].hunger = 1000;
            who = Some((i, tx, ty, d));
            break;
        }
        if who.is_some() { break; }
    }
    let (i, tx, ty, d0) = who.expect("a walker on its way");
    let mut turned = false;
    for _ in 0..2 {
        s.step(1, &o);
        let b = &s.w.bodies[i];
        if matches!(b.act, Act::Flee { .. }) || dist((tx - b.x) as i64, (ty - b.y) as i64) > d0 { turned = true; }
    }
    assert!(turned, "body {i} walked on toward the wolf");
}

/// The game's arm with it on: a run saved with a newborn in a wanderer's old slot (seed 1, day 4)
/// loads to the same hash and goes on the same (save version 8 keeps the newborn's rest settings).
#[test]
fn a_run_with_a_newborn_in_a_wanderers_slot_reloads_the_same() {
    use fv_mind_lab::wild::save::{load, save};
    let spec = Spec::new(&expand_mode(GAME_ARM), 1, 6);
    let mut a = Sim::build(&spec);
    a.run_days(4, 1);
    let fresh = Sim::build(&spec);
    assert!(a.folk.iter().zip(&fresh.folk).any(|(x, y)| x.p.m.cfg.rest_at_place && !y.p.m.cfg.rest_at_place), "a newborn took a wanderer's slot");
    let f = save(&mut a, &[]);
    let mut b = load(&f).expect("loads").sim;
    assert_eq!(a.state_hash(), b.state_hash());
    for (x, y) in a.folk.iter().zip(&b.folk) { assert_eq!((x.p.m.cfg.rest_here, x.p.m.cfg.rest_at_place), (y.p.m.cfg.rest_here, y.p.m.cfg.rest_at_place)); }
    a.run_days(1, 1); b.run_days(1, 1);
    assert_eq!(a.state_hash(), b.state_hash(), "a day after loading");
    // A broken file is refused, never half loaded: cut short anywhere, or a byte changed.
    for cut in [8, f.len() / 3, f.len() / 2, f.len() - 9, f.len() - 1] { assert!(load(&f[..cut]).is_err(), "cut at {cut}"); }
    for k in 1..24u64 {
        let at = (fv_mind_lab::rng::hash(7, k, 0, 0x0176) % f.len() as u64) as usize;
        let mut g = f.clone(); g[at] ^= 1 << (k % 8);
        assert!(load(&g).is_err(), "byte {at} changed");
    }
}

/// A version 7 file of a run with it on, made before any newborn took a wanderer's slot, loads as it
/// was made and goes on the same as the run it came from.
#[test]
fn a_version_7_file_with_it_on_loads_as_before() {
    use fv_mind_lab::wild::save::{load, save_version};
    let mut a = Sim::build(&Spec::new(&expand_mode(GAME_ARM), 1, 4));
    a.run_days(1, 1);
    let f = save_version(&mut a, &[], 7);
    let mut b = load(&f).expect("loads").sim;
    assert_eq!(a.state_hash(), b.state_hash());
    a.run_days(1, 1); b.run_days(1, 1);
    assert_eq!(a.state_hash(), b.state_hash(), "a day after loading");
}

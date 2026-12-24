//! `Config::sleep_debt` (decision 25, store `research/mind-lab/sleep-debt-design.md`): tiredness
//! weighed in the mind against what kept WO26's animals up, in place of its body rules. Each case
//! is one of WO26's soak bugs, on an animal species' mind (the fox) with `rest_here` on, and
//! `Body::debt` fed as WO26's layer counts it: a tick of debt for each tick awake, two paid back
//! for each asleep, per mille of `FULL` (WO26's `SLEEP_DEBT_FULL`, here a short day's worth).
//! - food always in reach: it still sleeps (a roe grazed day and night);
//! - fed in the dark: it sleeps in long bouts, not short feeding bouts; with no cover too;
//! - steady stress 467 with a wary thing in sight: it sleeps 3 h a day or more;
//! - starving with no gain from eating (6bab609): it sleeps;
//! - no step-and-back once resting;
//! - waking: the nap ends when debt and drowsiness fall (fatigue under `WAKE_AT`), by the mind.
//! Off (`sleep_debt` false, the same body) is shown beside each.

use fv_mind_lab::fox::scenarios::SEED;
use fv_mind_lab::fox::sim::Sim;
use fv_mind_lab::fox::world::Kind;
use fv_mind_lab::mind::{Action, NOGAIN_TICKS, WAKE_AT};

/// The layer's debt scale: this many ticks awake is a full debt (1000).
const FULL: i32 = 400;
/// A day of the test layer, and 3 h of it.
const DAY_T: usize = 400;
const THREE_H: usize = DAY_T * 3 / 24;

#[derive(Clone, Copy)]
struct Setup {
    x: i32, y: i32,
    /// Ticks awake at the start (debt `awake × 1000 / FULL`).
    awake: i32,
    drowsy: fn(usize) -> i32,
    /// Hunger held each tick (`None`: the world's, rising 2 a tick, falling by what is eaten).
    hunger: Option<i32>,
    /// Hunger at the start.
    hunger0: i32,
    /// The berries refilled each tick (food always in reach: the fox stands at the berry bush).
    food_here: bool,
    stress: Option<i32>,
    life_h: Option<u16>,
    on: bool,
}
/// At the berry bush, the berries a cell off.
const BUSH: (i32, i32) = (52, 8);
const BASE: Setup = Setup { x: 34, y: 17, awake: 360, drowsy: |_| 500, hunger: Some(0), hunger0: 0, food_here: false, stress: None, life_h: None, on: true };

#[derive(Clone, Debug)]
struct Tick { a: Action, why: String, at: (i32, i32), fatigue: i32, debt: i32, drowsy: i32, dog: bool }

fn run(c: Setup, n: usize) -> Vec<Tick> {
    let mut s = Sim::new(SEED);
    s.m.cfg.rest_here = true;
    s.m.cfg.sleep_debt = c.on;
    if c.life_h.is_some() { s.m.cfg.lethal_wakes = true; }
    s.m.held.pin_stress = c.stress;
    s.w.foxes[0].x = c.x; s.w.foxes[0].y = c.y;
    s.w.foxes[0].hunger = c.hunger0;
    let mut awake = c.awake;
    let mut out = vec![];
    for t in 0..n {
        if let Some(h) = c.hunger { s.w.foxes[0].hunger = h; }
        if c.food_here { for e in s.w.entities.iter_mut().filter(|e| e.kind == Kind::Berry) { e.servings = 6; } }
        if let Some(l) = c.life_h { s.m.life_h = l; }
        s.w.pre_step();
        let mut sense = s.w.sense(0);
        let debt = (awake * 1000 / FULL).min(1000);
        sense.body.drowsy = (c.drowsy)(t);
        sense.body.debt = if c.on { debt } else { 0 };
        let dog = sense.seen.iter().any(|e| e.kind == Kind::Dog.k());
        let a = s.m.live(&sense);
        s.w.post_step(&[a]);
        awake = if matches!(a, Action::Sleep) { (awake - 2).max(0) } else { (awake + 1).min(2 * FULL) };
        out.push(Tick { a, why: s.m.last.why.clone(), at: (s.w.foxes[0].x, s.w.foxes[0].y), fatigue: s.m.mods.fatigue, debt, drowsy: sense.body.drowsy, dog });
    }
    out
}
fn slept(r: &[Tick]) -> usize { r.iter().filter(|x| matches!(x.a, Action::Sleep)).count() }
fn ate(r: &[Tick]) -> usize { r.iter().filter(|x| matches!(x.a, Action::Eat { .. })).count() }
/// Lengths of the runs of sleep.
fn bouts(r: &[Tick]) -> Vec<usize> {
    let mut v = vec![]; let mut n = 0;
    for x in r { if matches!(x.a, Action::Sleep) { n += 1; } else if n > 0 { v.push(n); n = 0; } }
    if n > 0 { v.push(n); }
    v
}
fn show(label: &str, r: &[Tick]) {
    println!("{label}: slept {} of {}, ate {}, bouts {:?}", slept(r), r.len(), ate(r), bouts(r));
    for (i, x) in r.iter().enumerate().filter(|(i, _)| i % 25 == 0 || *i < 4) { println!("  {i:4} {:?} {:?} fatigue {} debt {} drowsy {}  {}", x.at, x.a, x.fatigue, x.debt, x.drowsy, x.why); }
}

/// 1. Food always in reach (fatigue 900: debt 900 at drowsiness 500; hunger held at 400): off,
/// the bite comes first and the fox eats every tick; on, tiredness beats a hunger of 400, the bite
/// is skipped and rest here wins. It wakes once the debt is slept off, and then eats.
#[test]
fn food_always_in_reach_still_sleeps() {
    let c = Setup { x: BUSH.0, y: BUSH.1, food_here: true, hunger: Some(400), hunger0: 400, ..BASE };
    let off = run(Setup { on: false, ..c }, 300);
    let on = run(c, 300);
    show("off", &off); show("on", &on);
    assert_eq!(ate(&off), off.len(), "off: eats every tick");
    let first = on.iter().position(|x| matches!(x.a, Action::Sleep)).expect("on: it sleeps");
    assert!(first <= 3, "on: sleeps within a few ticks (at {first})");
    let woke = on[first..].iter().position(|x| !matches!(x.a, Action::Sleep)).map(|i| i + first).expect("it wakes");
    assert!(on[woke].debt < 200 && on[woke - 1].fatigue < WAKE_AT + 20, "it wakes as the debt falls ({:?})", on[woke]);
    assert!(on[woke..].iter().take(5).any(|x| matches!(x.a, Action::Eat { .. })), "rested, it eats again");
}

/// 2. Fed in the dark (drowsiness 1000, a modest debt, hunger rising from 200 as the world's
/// does, food in reach): on, it sleeps in long bouts, not short feeding bouts. In open ground
/// with no cover and no known place (its own cell), it sleeps too.
#[test]
fn fed_in_the_dark_sleeps_in_long_bouts() {
    let c = Setup { x: BUSH.0, y: BUSH.1, food_here: true, hunger: None, hunger0: 200, awake: 120, drowsy: |_| 1000, ..BASE };
    let off = run(Setup { on: false, ..c }, 400);
    let on = run(c, 400);
    show("off", &off); show("on", &on);
    let b = bouts(&on);
    assert!(matches!(off[0].a, Action::Eat { .. }) && matches!(on[0].a, Action::Sleep), "off, a hunger of 200 bites first in the dark; on, tiredness beats it");
    assert!(slept(&on) * 10 >= on.len() * 7, "asleep most of the night ({} of {})", slept(&on), on.len());
    assert!(b.iter().max().copied().unwrap_or(0) >= 150, "in long bouts: {b:?}");
    assert!(b.len() <= 3 && ate(&on) <= 5, "a feed only when hunger wakes it, not short feeding bouts: bouts {b:?}, ate {}", ate(&on));
    let open = run(Setup { x: 44, y: 30, food_here: false, hunger: Some(200), ..c }, 200);
    show("on, open ground", &open);
    assert!(slept(&open) * 10 >= open.len() * 9, "with no cover it still sleeps, on its own cell");
    assert!(open.iter().all(|x| x.at == (44, 30)), "where it is");
}

/// The test layer's day: night (the last 150 ticks of each 400) drowsy 900, day 100.
fn day_night(t: usize) -> i32 { if t % DAY_T >= 250 { 900 } else { 100 } }

/// 3. Steady stress 467 with a wary thing in sight (the dog, 9 cells off, guarding): off, calm's
/// fixed bar (stress under 400) keeps it up however tired; on, the bar rises with tiredness and it
/// sleeps 3 h a day or more within a few days.
#[test]
fn steady_stress_with_a_wary_thing_in_sight_sleeps() {
    let c = Setup { x: 33, y: 10, awake: 0, drowsy: day_night, stress: Some(467), ..BASE };
    let days = 4;
    let off = run(Setup { on: false, ..c }, DAY_T * days);
    let on = run(c, DAY_T * days);
    let per_day = |r: &[Tick]| r.chunks(DAY_T).map(slept).collect::<Vec<_>>();
    println!("off per day {:?}, on per day {:?} (3 h = {THREE_H})", per_day(&off), per_day(&on));
    show("on", &on[..DAY_T]);
    assert!(on.iter().all(|x| x.dog), "the dog is in sight throughout");
    assert!(on.iter().all(|x| x.at == (33, 10) || !matches!(x.a, Action::Sleep)), "it sleeps where it stands");
    assert_eq!(slept(&off), 0, "off: stress 467 never lets it sleep");
    assert!(per_day(&on).iter().all(|&n| n >= THREE_H), "on: 3 h a day or more: {:?}", per_day(&on));
}

/// 4. Starving with no gain from eating (6bab609: hunger held at 950, its last day,
/// `life_h` 10 h, food in reach, fully spent): off, it eats forever; on, hunger's pull fades over
/// `NOGAIN_TICKS` of fruitless eating, rest wins, and it sleeps.
#[test]
fn starving_with_no_gain_from_eating_sleeps() {
    let c = Setup { x: BUSH.0, y: BUSH.1, food_here: true, hunger: Some(950), hunger0: 950, awake: 2 * FULL, life_h: Some(10), ..BASE };
    let off = run(Setup { on: false, ..c }, 600);
    let on = run(c, 600);
    show("off", &off); show("on", &on);
    assert_eq!(ate(&off), off.len(), "off: eats forever");
    let first = on.iter().position(|x| matches!(x.a, Action::Sleep)).expect("on: it sleeps");
    println!("on: first sleep at tick {first} (NOGAIN_TICKS {NOGAIN_TICKS})");
    assert!(first >= 50 && first <= NOGAIN_TICKS as usize, "after eating has gained nothing for a while, not at once: {first}");
    assert!(on[..first].iter().all(|x| matches!(x.a, Action::Eat { .. })), "eats until then");
    assert!(bouts(&on).iter().max().copied().unwrap_or(0) >= 60, "a real sleep, not a doze: {:?}", bouts(&on));
}

/// 5. No step-and-back (as `rest_here`'s test, with the debt): tired, far from the den, once
/// asleep it stays on its cell, with no walk towards cover and back, until it wakes.
#[test]
fn no_step_and_back() {
    let on = run(BASE, 160);
    show("on", &on);
    let first = on.iter().position(|x| matches!(x.a, Action::Sleep)).expect("it sleeps");
    let at = on[first].at;
    let rest = &on[first..];
    let end = rest.iter().position(|x| !matches!(x.a, Action::Sleep)).unwrap_or(rest.len());
    assert!(end >= 100, "one long sleep ({end} ticks)");
    assert!(rest[..end].iter().all(|x| x.at == at), "no step off its cell while resting");
    assert_eq!(rest[..end].iter().filter(|x| matches!(x.a, Action::WalkTo { .. })).count(), 0, "no walk");
}

/// 6. Waking: a nap ends when fatigue falls under `WAKE_AT` as the debt is slept off, by the
/// nap's own rule (no body rule): by day (drowsy 400) sooner, at night (700) later; at night the
/// fall of drowsiness at dawn wakes it.
#[test]
fn waking_follows_debt_and_drowsiness() {
    let wake = |r: &[Tick]| { let f = r.iter().position(|x| matches!(x.a, Action::Sleep)).expect("sleeps"); r[f..].iter().position(|x| !matches!(x.a, Action::Sleep)).map(|i| i + f) };
    let day = run(Setup { drowsy: |_| 400, awake: 2 * FULL, ..BASE }, 500);
    let night = run(Setup { drowsy: |t| if t < 380 { 700 } else { 50 }, awake: 2 * FULL, ..BASE }, 500);
    show("day", &day); show("night", &night);
    let (wd, wn) = (wake(&day).expect("wakes by day"), wake(&night).expect("wakes at night"));
    println!("woke by day at {wd} (debt {}), at night at {wn} (debt {})", day[wd].debt, night[wn].debt);
    // (The nap ends on the first think whose fatigue is under `WAKE_AT`.)
    let expect = |r: &[Tick], w: usize| (r[w].debt.max(0) + r[w].drowsy - 500).clamp(0, 1000) < WAKE_AT;
    assert!(expect(&day, wd) && !expect(&day, wd - 2), "by day: as debt + drowsiness fall under WAKE_AT");
    assert!(day[wd - 1].why.starts_with("napping"), "the nap's own rule");
    assert!(wn >= 380 && wn <= 382, "at night: only when drowsiness falls at dawn ({wn})");
    assert!(wd < wn);
}

/// The pinned-style runs (`hashes::sleep_debt_runs`, also built for wasm32 in `determinism.rs`)
/// repeat exactly, and the switch changes them.
#[test]
fn sleep_debt_runs_repeat() {
    let a = fv_mind_lab::hashes::sleep_debt_runs();
    let b = fv_mind_lab::hashes::sleep_debt_runs();
    for x in &a { println!("{:#018x}  {}", x.1, x.0); }
    assert_eq!(a, b);
    assert_ne!(a[0].1, a[1].1); assert_ne!(a[2].1, a[3].1);
}

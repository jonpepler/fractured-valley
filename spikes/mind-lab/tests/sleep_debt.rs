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
//! WO26's trial of it (store `wip/wildlife-ten`) starved deer; one test per fault it found:
//! - food it is too tired to bite is not walked to either, faded or not (`sight_options`);
//! - below `NAP_AT` there is no rest to yield to, so a need under fatigue still eats;
//! - past the old cap (`harm1`), fading doesn't stop it eating its only food;
//! - a mind with no rest on offer feels its need in full and goes on eating; a tired one feels
//!   it fade in its moods too;
//! - a need at `WAKE_HUNGER` presses (wakes, keeps up) only towards food in sight;
//! - asleep, a need is weighed against tiredness as awake (a rested, hungry deer wakes);
//! - a run saved and loaded mid-way (debt in the buffered senses, the fade's count) ends as an
//!   unbroken one does.
//! Off (`sleep_debt` false, the same body) is shown beside each.

use fv_mind_lab::fox::scenarios::SEED;
use fv_mind_lab::fox::sim::Sim;
use fv_mind_lab::fox::world::Kind;
use fv_mind_lab::long::ck::{Ck, Cx};
use fv_mind_lab::mind::{Action, DEBT_DROWSY_MID, NAP_AT, NOGAIN_TICKS, SWITCH_MARGIN, WAKE_AT};
use std::hash::{Hash, Hasher};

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
    /// `Config::sight_options` (WO26 has it on): food in sight is an option to walk to.
    sight: bool,
    /// `Config::harm1` (WO26 has it on).
    harm1: bool,
    /// The debt held at this (`None`: counted from `awake`).
    debt: Option<i32>,
}
/// At the berry bush, the berries a cell off.
const BUSH: (i32, i32) = (52, 8);
const BASE: Setup = Setup { x: 34, y: 17, awake: 360, drowsy: |_| 500, hunger: Some(0), hunger0: 0, food_here: false, stress: None, life_h: None, on: true, sight: false, harm1: false, debt: None };

#[derive(Clone, Debug)]
struct Tick { a: Action, why: String, at: (i32, i32), fatigue: i32, debt: i32, drowsy: i32, dog: bool, felt: i32, nogain: u32 }

fn run(c: Setup, n: usize) -> Vec<Tick> { run_ck(c, n, 1, None).0 }
fn sim(c: Setup, every: u32) -> Sim {
    let mut s = Sim::new(SEED);
    s.m.cfg.rest_here = true;
    s.m.cfg.sleep_debt = c.on;
    s.m.cfg.sight_options = c.sight;
    s.m.cfg.harm1 = c.harm1;
    if c.life_h.is_some() { s.m.cfg.lethal_wakes = true; }
    s.m.every = every;
    s
}
/// As `run`, the mind thinking every `every` ticks; with `save_at`, the mind is saved at that
/// tick (`long::ck`) and read into a fresh one built alike, which goes on. Also the end's hash.
fn run_ck(c: Setup, n: usize, every: u32, save_at: Option<usize>) -> (Vec<Tick>, u64) {
    let mut s = sim(c, every);
    s.m.held.pin_stress = c.stress;
    s.w.foxes[0].x = c.x; s.w.foxes[0].y = c.y;
    s.w.foxes[0].hunger = c.hunger0;
    let mut awake = c.awake;
    let mut out = vec![];
    for t in 0..n {
        if save_at == Some(t) {
            let mut w = Cx::writer(); s.m.ck(&mut w); assert!(!w.bad());
            let mut f = sim(c, every);
            f.w = s.w.clone();
            let mut r = Cx::reader(w.buf); f.m.ck(&mut r);
            assert!(!r.bad() && r.at_end(), "the mind reads back: {:?}", r.error());
            s = f;
        }
        if let Some(h) = c.hunger { s.w.foxes[0].hunger = h; }
        if c.food_here { for e in s.w.entities.iter_mut().filter(|e| e.kind == Kind::Berry) { e.servings = 6; } }
        if let Some(l) = c.life_h { s.m.life_h = l; }
        s.w.pre_step();
        let mut sense = s.w.sense(0);
        let debt = c.debt.unwrap_or((awake * 1000 / FULL).min(1000));
        sense.body.drowsy = (c.drowsy)(t);
        sense.body.debt = if c.on { debt } else { 0 };
        let dog = sense.seen.iter().any(|e| e.kind == Kind::Dog.k());
        let a = s.m.live(&sense);
        s.w.post_step(&[a]);
        awake = if matches!(a, Action::Sleep) { (awake - 2).max(0) } else { (awake + 1).min(2 * FULL) };
        out.push(Tick { a, why: s.m.last.why.clone(), at: (s.w.foxes[0].x, s.w.foxes[0].y), fatigue: s.m.mods.fatigue, debt, drowsy: sense.body.drowsy, dog, felt: s.m.mods.hunger, nogain: s.m.eat_nogain });
    }
    let mut h = fv_mind_lab::rng::StateHasher::new(0x5d);
    s.m.hash(&mut h); s.w.hash_into(&mut h); awake.hash(&mut h);
    (out, h.finish())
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
/// is skipped and rest here wins. It wakes once its hunger beats tiredness by the margin a nap
/// keeps (`SWITCH_MARGIN`: fatigue under 400 x 1000 / 1250 = 320), as the debt falls, and eats.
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
    let m = 1000 + SWITCH_MARGIN as i64;
    assert!(on[woke].fatigue as i64 * m < 400_000 && on[woke - 2].fatigue as i64 * m >= 400_000, "it wakes as hunger comes to beat tiredness ({:?})", on[woke]);
    assert!(on[woke..].iter().take(5).any(|x| matches!(x.a, Action::Eat { .. })), "and eats");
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
/// fall of drowsiness at dawn wakes it (no food in sight, so no need wakes it).
#[test]
fn waking_follows_debt_and_drowsiness() {
    let wake = |r: &[Tick]| { let f = r.iter().position(|x| matches!(x.a, Action::Sleep)).expect("sleeps"); r[f..].iter().position(|x| !matches!(x.a, Action::Sleep)).map(|i| i + f) };
    let day = run(Setup { drowsy: |_| 400, awake: 2 * FULL, ..BASE }, 500);
    let night = run(Setup { drowsy: |t| if t < 380 { 700 } else { 50 }, awake: 2 * FULL, ..BASE }, 500);
    show("day", &day); show("night", &night);
    let (wd, wn) = (wake(&day).expect("wakes by day"), wake(&night).expect("wakes at night"));
    println!("woke by day at {wd} (debt {}), at night at {wn} (debt {})", day[wd].debt, night[wn].debt);
    // (The nap ends on the first think whose fatigue is under `WAKE_AT`.)
    let expect = |r: &[Tick], w: usize| (r[w].debt.max(0) + r[w].drowsy - DEBT_DROWSY_MID).clamp(0, 1000) < WAKE_AT;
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

fn walked(r: &[Tick]) -> usize { r.iter().filter(|x| matches!(x.a, Action::WalkTo { .. })).count() }

/// 7. WO26: food it is too tired to bite is not walked to either (`sight_options`, as WO26 has
/// it; the needs as the bite weighs them, faded): a tired deer by its food "went to what it saw"
/// on the spot instead of lying down. Tired (fatigue 900), hunger 590 (under it, not desperate),
/// the berries in sight 2 and 3 cells off: on, it rests where it is; 51298a0 walked to food it
/// would not bite. Starving with no gain (hunger 950, faded), it eats, then sleeps.
#[test]
fn food_it_is_too_tired_to_bite_is_not_walked_to() {
    for dx in [2, 3] {
        let r = run(Setup { x: BUSH.0 + dx, y: BUSH.1, food_here: true, hunger: Some(590), hunger0: 590, sight: true, ..BASE }, 40);
        show(&format!("hunger 590, sight options, {dx} cells off"), &r);
        assert!(matches!(r[0].a, Action::Sleep) && walked(&r) == 0, "{dx} off: rests where it is, with no walk to the food: {}", r[0].why);
    }
    let starving = run(Setup { x: BUSH.0, y: BUSH.1, food_here: true, hunger: Some(950), hunger0: 950, awake: 2 * FULL, life_h: Some(10), sight: true, ..BASE }, 600);
    show("starving, sight options", &starving);
    let first = starving.iter().position(|x| matches!(x.a, Action::Sleep)).expect("it sleeps once eating has gained nothing a while");
    assert!(first <= NOGAIN_TICKS as usize && starving[..first].iter().all(|x| matches!(x.a, Action::Eat { .. })), "eats, then sleeps, with no walk on the spot ({first})");
}

/// 8. WO26: below `NAP_AT` no sleep branch can take rest, so a need under fatigue is weighed
/// against nothing and eats (debt held 350: fatigue 350; hunger 200; food in reach). 51298a0
/// skipped the bite and could not sleep: it stood by its food, neither eating nor resting.
#[test]
fn a_need_under_fatigue_below_nap_at_still_eats() {
    let c = Setup { x: BUSH.0, y: BUSH.1, food_here: true, hunger: Some(200), hunger0: 200, debt: Some(350), ..BASE };
    let on = run(c, 60);
    show("on, fatigue 350, hunger 200", &on);
    assert!(on.iter().all(|x| x.fatigue < NAP_AT && x.fatigue > 200), "fatigue between the need and NAP_AT");
    assert_eq!(ate(&on), on.len(), "eats every tick");
}

/// 9. WO26 (`harm1`): past the old cap (hunger 1100) a mind's only food is its nearest-lethal need,
/// and fading weighs it against rest, not against itself: it goes on eating until the fade lets
/// rest win, then sleeps. 51298a0 compared the faded need with the raw appetite and stopped
/// eating at the first fruitless think (a great tit died standing on seed).
#[test]
fn past_the_old_cap_fading_does_not_stop_eating() {
    let c = Setup { x: BUSH.0, y: BUSH.1, food_here: true, hunger: Some(1100), hunger0: 1100, awake: 2 * FULL, harm1: true, ..BASE };
    let on = run(c, 600);
    show("on, harm1, hunger 1100", &on);
    let first = on.iter().position(|x| !matches!(x.a, Action::Eat { .. })).unwrap_or(on.len());
    assert!(first >= 100, "eats on while eating gains nothing ({first})");
    assert!(on[first..].iter().any(|x| matches!(x.a, Action::Sleep)), "then rest wins");
}

/// 10. WO26: a mind with no rest on offer feels its need in full (debt 0, drowsiness 500: fatigue
/// near 0; hunger held at 400, food in reach, eating never seen to gain): it eats every tick, its
/// felt hunger unfaded. 51298a0 faded it whatever the fatigue: after some 300 ticks it stopped
/// eating for good (7 of 8 deer starved in 16 days). Tired, starving with no gain, the felt hunger
/// (`Mods::hunger`, what the places that answer it pull by) fades as the bite's does.
#[test]
fn hunger_fades_only_while_rest_is_on_offer() {
    let fresh = run(Setup { x: BUSH.0, y: BUSH.1, food_here: true, hunger: Some(400), hunger0: 400, debt: Some(0), ..BASE }, 700);
    show("on, rested, hunger 400", &fresh);
    assert!(fresh.iter().all(|x| x.fatigue < NAP_AT), "never tired enough to nap");
    assert!(fresh.last().unwrap().nogain > 400, "eating gained nothing for {} ticks", fresh.last().unwrap().nogain);
    assert_eq!(ate(&fresh), fresh.len(), "eats every tick");
    assert!(fresh.iter().all(|x| x.felt == 400), "felt in full");
    let tired = run(Setup { x: BUSH.0, y: BUSH.1, food_here: true, hunger: Some(950), hunger0: 950, awake: 2 * FULL, life_h: Some(10), ..BASE }, 300);
    let deep = tired.iter().find(|x| x.nogain >= NOGAIN_TICKS / 4).expect("eating gains nothing a while");
    assert!(deep.felt <= 950 * 3 / 4 + 5, "a tired mind's felt hunger fades too: {} at {} ticks of no gain", deep.felt, deep.nogain);
}

/// 11. Checkpoints: a mind thinking every 4 ticks (so senses are buffered between thinks, with
/// their debt), saved mid-way through starving with no gain (the fade's count running) and read
/// into a fresh mind, ends exactly as the unbroken run (51298a0 dropped both from the file).
#[test]
fn a_saved_and_loaded_run_ends_as_an_unbroken_one() {
    let c = Setup { x: BUSH.0, y: BUSH.1, food_here: true, hunger: Some(950), hunger0: 950, awake: 2 * FULL, life_h: Some(10), ..BASE };
    let (a, ha) = run_ck(c, 500, 4, None);
    let at = 150;
    assert!(a[at - 1].nogain > 0, "saved while the fade runs");
    let (b, hb) = run_ck(c, 500, 4, Some(at));
    let diff = a.iter().zip(&b).position(|(x, y)| x.a != y.a || x.fatigue != y.fatigue || x.felt != y.felt);
    assert_eq!(diff, None, "the loaded run's ticks are the unbroken one's");
    assert_eq!(ha, hb, "and its end");
    // (Off, the file is as before: no debt and no count in it.)
    let mut s = sim(Setup { on: false, ..c }, 4);
    let mut w = Cx::writer(); s.m.ck(&mut w);
    let mut t = sim(Setup { on: true, ..c }, 4);
    let mut w2 = Cx::writer(); t.m.ck(&mut w2);
    assert_eq!(w.buf.len() + 2, w2.buf.len(), "on adds the two counts (and a debt per buffered sense)");
}

/// 12. WO26's 04:00 great tit: a need at `WAKE_HUNGER` presses only towards food the senses offer.
/// Tired in the dark (drowsiness 1000), hunger held at 950, in open ground with nothing to eat in
/// sight: on, it sleeps till its debt is paid (51298a0: a pressing need kept it up, and woke it,
/// with nothing to eat).
/// By the berry bush, the same hunger eats.
#[test]
fn a_need_presses_only_towards_food_in_sight() {
    let c = Setup { x: 44, y: 30, hunger: Some(950), hunger0: 950, awake: 300, drowsy: |_| 1000, ..BASE };
    let mut s = Sim::new(SEED); s.w.foxes[0].x = c.x; s.w.foxes[0].y = c.y; s.w.pre_step();
    assert!(!s.w.sense(0).seen.iter().any(|e| e.kind == Kind::Berry.k()), "no food in sight there");
    let on = run(c, 130);
    show("on, hungry in the dark, no food in sight", &on);
    assert_eq!(slept(&on), on.len(), "sleeps until its debt is paid");
    let fed = run(Setup { x: BUSH.0, y: BUSH.1, food_here: true, ..c }, 20);
    assert!(fed.iter().all(|x| matches!(x.a, Action::Eat { .. })), "with food by it, the need eats");
}

/// 13. WO26's rested, hungry deer: asleep, a need is weighed against tiredness as awake. Drowsy
/// hours (650: fatigue = debt + 150), hunger held at 450, by its food: it wakes once hunger beats
/// tiredness by the nap's margin, before the debt is paid, and eats; with no food in sight it
/// sleeps on. 51298a0 held it asleep by its food: fatigue never fell under `WAKE_AT`, and only
/// `WAKE_HUNGER` (900) woke it (a deer a fifth fat slept 6 h on end, 4 with no debt).
#[test]
fn a_rested_hungry_deer_wakes() {
    let c = Setup { x: BUSH.0, y: BUSH.1, food_here: true, hunger: Some(450), hunger0: 450, awake: 2 * FULL, drowsy: |_| 650, ..BASE };
    let fed = run(c, 600);
    show("by its food", &fed);
    let first = fed.iter().position(|x| matches!(x.a, Action::Sleep)).expect("sleeps");
    let woke = fed[first..].iter().position(|x| !matches!(x.a, Action::Sleep)).map(|i| i + first).expect("wakes");
    assert!(fed[woke].debt > 150 && fed[woke - 1].fatigue as i64 * (1000 + SWITCH_MARGIN as i64) >= 450_000 - 3_000, "as hunger beats tiredness, debt left ({:?})", fed[woke]);
    assert!(matches!(fed[woke].a, Action::Eat { .. }), "and eats");
    // (With nothing to eat in sight, no need wakes it: the drowsy hours keep it asleep, as the
    // night keeps a great tit.)
    let open = run(Setup { x: 44, y: 30, food_here: false, ..c }, 600);
    let first = open.iter().position(|x| matches!(x.a, Action::Sleep)).expect("sleeps");
    assert!(open[first..].iter().all(|x| matches!(x.a, Action::Sleep)), "with no food in sight it sleeps on");
}

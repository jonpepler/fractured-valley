//! `Config::rest_here` (decision 25, after the base17n trace, store
//! `research/mind-lab/seednight-sleepless-trace.md`): rest's place is here. Without it a mind
//! sleeps only at a place with a shelter in sight (`choose`'s "resting at": `rests_here`), so a
//! tired mind away from its den or hut stays awake all night (people, once the night rule was off;
//! WO26's animals, which a body rule put to sleep instead). With it, rest on the mind lends its
//! pull, by tiredness, to the place underfoot (or the body's own cell), and "rest here" competes
//! with every place, the den included at its cost of distance. An animal species' mind (the fox):
//! - tired, far from the den, at a known place: sleeps there (and, off, doesn't);
//! - tired at no known place (a valley with no cover): sleeps on its own cell;
//! - less tired (under `NAP_AT`): keeps going (doesn't sleep);
//! - tired with its den far off: stays put asleep, no step-and-back.
//! The fox world has no clock for drowsiness: the body is drowsy as WO26's animals are at night.

use fv_mind_lab::fox::scenarios::SEED;
use fv_mind_lab::fox::sim::Sim;
use fv_mind_lab::mind::Action;

/// A sated fox at (x, y), drowsy `drowsy`, `rest_here` on or off: (action, why, position) each tick,
/// `n` ticks.
fn run(x: i32, y: i32, drowsy: i32, on: bool, n: usize) -> Vec<(Action, String, (i32, i32))> {
    let mut s = Sim::new(SEED);
    s.m.cfg.rest_here = on;
    s.w.foxes[0].x = x; s.w.foxes[0].y = y;
    s.w.foxes[0].hunger = 0;
    let mut out = vec![];
    for _ in 0..n {
        s.w.foxes[0].hunger = 0;
        s.w.pre_step();
        let mut sense = s.w.sense(0);
        sense.body.drowsy = drowsy;
        let a = s.m.live(&sense);
        s.w.post_step(&[a]);
        out.push((a, s.m.last.why.clone(), (s.w.foxes[0].x, s.w.foxes[0].y)));
    }
    out
}
fn slept(r: &[(Action, String, (i32, i32))]) -> usize { r.iter().filter(|x| matches!(x.0, Action::Sleep)).count() }
fn show(label: &str, r: &[(Action, String, (i32, i32))]) {
    println!("{label}: slept {} of {} ticks", slept(r), r.len());
    for (a, why, p) in r.iter().take(12) { println!("  {p:?} {a:?}  {why}"); }
}

/// Tired at the meadow (a known place, no shelter in sight), 22 cells from the den: off, the fox
/// never sleeps; on, it sleeps where it is.
#[test]
fn a_tired_animal_far_from_its_den_rests_here() {
    let off = run(34, 17, 1000, false, 60);
    let on = run(34, 17, 1000, true, 60);
    show("off, meadow", &off); show("on, meadow", &on);
    let near_den = |p: (i32, i32)| (p.0 - 8).abs().max((p.1 - 30).abs()) <= 1;
    assert!(off.iter().filter(|x| matches!(x.0, Action::Sleep)).all(|x| near_den(x.2)), "without rest_here it sleeps only at the den (a shelter in sight)");
    assert!(slept(&on) > 0, "with rest_here, a tired mind sleeps where it is");
    let first = on.iter().position(|x| matches!(x.0, Action::Sleep)).unwrap();
    let at = on[first].2;
    assert!((at.0 - 8).abs().max((at.1 - 30).abs()) > 10, "it sleeps away from the den, at {at:?}");
}

/// Tired at no known place (open ground, no cover): it sleeps on its own cell.
#[test]
fn a_tired_animal_in_open_ground_rests_on_its_own_cell() {
    let on = run(44, 30, 1000, true, 60);
    let off = run(44, 30, 1000, false, 60);
    show("off, open", &off); show("on, open", &on);
    assert!(off.iter().filter(|x| matches!(x.0, Action::Sleep)).all(|x| (x.2.0 - 8).abs().max((x.2.1 - 30).abs()) <= 1), "off: only at the den");
    assert!(slept(&on) > 0 && matches!(on[0].0, Action::Sleep), "rest here at no known place");
}

/// Tired two cells from the den (within reach): the den, a shelter in sight, still wins; it
/// sleeps at the den, not on the spot.
#[test]
fn a_tired_animal_near_its_den_goes_to_it() {
    let on = run(10, 30, 1000, true, 40);
    show("on, 2 cells from the den", &on);
    let first = on.iter().position(|x| matches!(x.0, Action::Sleep)).expect("it sleeps");
    let at = on[first].2;
    assert!((at.0 - 8).abs().max((at.1 - 30).abs()) <= 1, "it sleeps at the den, at {at:?}");
}

/// Less tired (drowsy 300, under `NAP_AT`): the pull is smaller and sleep's own bar isn't met: it
/// keeps going, rest_here or not.
#[test]
fn a_less_tired_animal_keeps_going() {
    let on = run(34, 17, 300, true, 60);
    show("on, drowsy 300", &on);
    assert_eq!(slept(&on), 0, "not tired enough to rest here");
}

/// Tired, with the den far: once asleep it stays put, with no step towards the den and back
/// (WO26's hares walked all night between a step to cover and being called back).
#[test]
fn a_tired_animal_does_not_shuttle() {
    let on = run(34, 17, 1000, true, 120);
    let first = on.iter().position(|x| matches!(x.0, Action::Sleep)).expect("it sleeps");
    let at = on[first].2;
    let moved_after = on[first..].iter().filter(|x| x.2 != at).count();
    let walks_after = on[first..].iter().filter(|x| matches!(x.0, Action::WalkTo { .. })).count();
    println!("first sleep at tick {first}, {at:?}; ticks off that cell after: {moved_after}; walks after: {walks_after}");
    assert_eq!(moved_after, 0, "no step-and-back once resting");
    assert!(slept(&on[first..]) * 10 >= (on.len() - first) * 9, "asleep (or napping) nearly throughout");
}

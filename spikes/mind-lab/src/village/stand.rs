//! Decision 25 (`mind::Config::stand_choice`) in the people world's village: bodies that lie on the
//! ground (`people::world::World::fall`, `faint`) and minds that choose to stand (`Action::GetUp`).
//! The scenes for `tests/stand_choice.rs` and the pinned `hashes::stand_runs`.

use super::runs::{build, Setup};
use crate::people::sim::Valley;
use crate::people::world::Kind;

/// The village for `seed` with `people` people and its deer, no boar or foxes (nothing else to
/// knock anyone down), the world able to hold people and deer lying (`World::stand`), and each
/// mind's `stand_choice` set to `on`. With `auto`, the old rule too: a body rises by itself that
/// many ticks after going down (WO24's bodies today).
pub fn valley(seed: u64, people: usize, on: bool, auto: Option<u32>) -> Valley {
    let mut s = Setup::new(seed, people, 2);
    s.boar = false; s.foxes = 0;
    let mut v = build(&s);
    for p in v.folk.iter_mut() { p.m.cfg.stand_choice = on; }
    for m in v.deer_minds.iter_mut() { m.cfg.stand_choice = on; }
    v.w.stand = Some(Box::new(crate::people::world::Stand { auto, ..Default::default() }));
    v
}

/// The bush nearest the camp's first person, and where it is.
pub fn a_bush(v: &Valley) -> (u32, i32, i32) {
    let p = &v.w.people[0];
    v.w.things.iter().filter(|t| t.kind == Kind::Berry && t.alive).min_by_key(|t| ((t.x - p.x).abs().max((t.y - p.y).abs()), t.id)).map(|t| (t.id, t.x, t.y)).expect("a bush")
}

/// Put person `i` `d` cells from the bush (in sight of it), hungry `hunger` (the village's
/// appetite for food).
pub fn by_food(v: &mut Valley, i: usize, d: i32, hunger: i32) {
    let (_, bx, by) = a_bush(v);
    let (w, _) = v.w.size;
    let x = if bx + d < w { bx + d } else { bx - d };
    let p = &mut v.w.people[i];
    p.x = x; p.y = by; p.px = x; p.py = by;
    p.thirst = 0;
    v.w.village.as_mut().unwrap().hunger[i] = hunger;
}

/// The village step by step, `ticks` ticks: who lies each tick (person `i`), and person `i`'s
/// meals at the end.
pub fn lying_path(v: &mut Valley, i: usize, ticks: u32) -> Vec<bool> {
    let order: Vec<usize> = (0..v.folk.len()).collect();
    (0..ticks).map(|_| { v.step(1, &order); v.w.lying(false, i) }).collect()
}

/// The pinned run: person 0 falls hungry by a bush, person 1 faints for 60 ticks hungry by it
/// too, and the deer falls at its meadow; 200 ticks. The valley's hash.
pub fn pinned(seed: u64, on: bool) -> u64 {
    let mut v = valley(seed, 6, on, None);
    let order: Vec<usize> = (0..v.folk.len()).collect();
    for _ in 0..20 { v.step(1, &order); }
    by_food(&mut v, 0, 5, 700);
    by_food(&mut v, 1, 6, 700);
    v.w.fall(false, 0);
    v.w.faint(false, 1, 60);
    if !v.w.deer.is_empty() { v.w.fall(true, 0); }
    for _ in 0..200 { v.step(1, &order); }
    v.state_hash()
}

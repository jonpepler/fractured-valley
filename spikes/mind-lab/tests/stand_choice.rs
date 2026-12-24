//! `Config::stand_choice` (decision 25: all behaviour comes from the mind). A body lying on the
//! ground (after a fall, or coming round from a faint) reports it (`Body::lying`); standing is the
//! mind's choice (`Action::GetUp`), weighed as any act: what it wants next that needs the feet
//! against rest, with fear and pain through the moods. The body refuses only while it can't.
//! - a fallen villager stands when hungry with food in sight (and, off, it doesn't; the old rule
//!   rises by the clock);
//! - a fainted one stays down while it can't stand, and stands once it can;
//! - a tired deer rests lying, and rises at once when a person (its predator) comes into sight;
//! - a tired villager may rest lying; a strong need still stands it;
//! - stability: healthy fallen people wanting things always stand again, over two days of falls;
//! - the stand-in world (`wild`, mode part `stand`): villagers who fall stand by their own choice,
//!   a fainted one is refused while it can't, and a resumed run follows the unbroken one.
//! `cargo test --release --test stand_choice -- --nocapture`

use fv_mind_lab::mind::{Action, Config};
use fv_mind_lab::people::world::Deed;
use fv_mind_lab::village::stand::{a_bush, by_food, lying_path, valley};

fn first_up(path: &[bool]) -> Option<usize> { path.iter().position(|&l| !l) }

#[test]
fn off_by_default() {
    assert!(!Config::default().stand_choice);
}

/// Person 0 falls five cells from a bush, hungry (700): with the switch on it stands at once,
/// walks to the bush and eats. Off, its mind never chooses to stand, so it lies there (the world
/// has no rule that stands it); with the old rule (`auto`, WO24's bodies today) it rises by the
/// clock, 40 ticks on, whatever it wants.
#[test]
fn a_fallen_villager_stands_when_hungry_with_food_in_sight() {
    let mut out = vec![];
    for (on, auto) in [(true, None), (false, None), (false, Some(40))] {
        let mut v = valley(1, 6, on, auto);
        let order: Vec<usize> = (0..6).collect();
        for _ in 0..20 { v.step(1, &order); }
        by_food(&mut v, 0, 5, 700);
        let meals0 = v.w.village.as_ref().unwrap().meals[0];
        v.w.fall(false, 0);
        let path = lying_path(&mut v, 0, 60);
        let meals = v.w.village.as_ref().unwrap().meals[0] - meals0;
        println!("on {on}, auto {auto:?}: first up at tick {:?} after the fall, meals {meals}; last why: {}", first_up(&path), v.folk[0].m.last.why);
        out.push((first_up(&path), meals));
    }
    let (up, meals) = out[0];
    assert!(up.is_some_and(|t| t <= 2), "on: it stands at once ({up:?})");
    assert!(meals >= 1, "on: it goes to the bush and eats");
    assert_eq!(out[1].0, None, "off: nothing stands it");
    assert!(out[2].0.is_some_and(|t| t >= 39), "the old rule: up by the clock ({:?})", out[2].0);
}

/// Person 0 faints by the bush, hungry: for 60 ticks it can't stand, and its tries are refused; it
/// stands as soon as it can.
#[test]
fn a_fainted_villager_stays_down_while_it_cannot_stand() {
    let mut v = valley(1, 6, true, None);
    let order: Vec<usize> = (0..6).collect();
    for _ in 0..20 { v.step(1, &order); }
    by_food(&mut v, 0, 5, 700);
    v.w.faint(false, 0, 60);
    let path = lying_path(&mut v, 0, 90);
    let st = v.w.stand.as_ref().unwrap();
    let refused = st.refused.iter().filter(|r| !r.1 && r.2 == 0).count();
    println!("fainted for 60 ticks: first up at {:?}, {refused} tries refused", first_up(&path));
    assert!(path[..59].iter().all(|&l| l), "down while it can't stand");
    assert!(refused >= 1, "its mind tried to stand, and the body refused");
    assert!(first_up(&path).is_some_and(|t| t <= 62), "up as soon as it can ({:?})", first_up(&path));
}

/// The deer, tired (drowsy 1000), falls at its meadow with nobody in sight: it rests lying. Then a
/// person (a creature it flees) is put four cells off: it rises at once and runs.
#[test]
fn a_frightened_deer_rises_at_once() {
    let mut v = valley(1, 6, true, None);
    let n = v.w.people.len();
    // (Everyone well away from the deer's meadow, and no one acts: only the deer's mind runs.)
    let dx = v.w.deer[0].x;
    let far = if dx > 32 { 1 } else { 62 };
    for p in v.w.people.iter_mut() { p.x = far; p.y = 1; p.px = far; p.py = 1; }
    let tick = |v: &mut fv_mind_lab::people::sim::Valley| {
        v.w.pre_step();
        let mut s = v.w.sense_deer(0);
        s.body.drowsy = 1000;
        let a = v.deer_minds[0].live(&s);
        v.w.post_step_full(&vec![Deed::default(); n], &[], &[a], &[]);
        (a, v.w.lying(true, 0), (v.w.deer[0].x, v.w.deer[0].y))
    };
    // (It settles first, then falls.)
    for _ in 0..60 { tick(&mut v); }
    v.w.fall(true, 0);
    let rest: Vec<_> = (0..40).map(|_| { let r = tick(&mut v); let m = &v.deer_minds[0]; println!("  {:?} fatigue {} arousal {} stress {}: {}", r.0, m.mods.fatigue, m.mods.arousal, m.mods.stress, m.last.why); r }).take(40).collect();
    println!("alone, tired: {:?}; why: {}", rest.iter().map(|x| x.0).collect::<Vec<_>>().iter().take(8).collect::<Vec<_>>(), v.deer_minds[0].last.why);
    assert!(rest.iter().all(|x| x.1), "a tired deer alone rests lying");
    let (x, y) = (v.w.deer[0].x, v.w.deer[0].y);
    let px = if x + 4 < 64 { x + 4 } else { x - 4 };
    { let p = &mut v.w.people[0]; p.x = px; p.y = y; p.px = px; p.py = y; }
    let seen: Vec<_> = (0..8).map(|_| tick(&mut v)).collect();
    for s in &seen { println!("  {:?} lying {} at {:?}", s.0, s.1, s.2); }
    let up = seen.iter().position(|s| !s.1);
    assert!(up.is_some_and(|t| t <= 1), "it rises at once ({up:?})");
    assert!(matches!(seen[0].0, Action::GetUp), "its first act on seeing the person is to get up");
    assert!(seen.iter().any(|s| (s.2.0 - x).abs().max((s.2.1 - y).abs()) >= 3), "then it runs");
}

/// At dusk (drowsy 900), person 0 falls five cells from a bush a little hungry (300): it rests
/// lying a while (it weighs again at each think: its alarm, its need). Very hungry (980), it
/// stands at once.
#[test]
fn a_tired_villager_may_rest_lying() {
    let mut out = vec![];
    for hunger in [300, 980] {
        let mut v = valley(1, 6, true, None);
        let order: Vec<usize> = (0..6).collect();
        for _ in 0..140 { v.step(1, &order); }
        by_food(&mut v, 0, 5, 0);
        // (It settles where it was put, at dusk, then falls, hungry.)
        v.w.dusk = true; v.w.dusk_at = v.w.tick - 60;
        for _ in 0..15 { v.step(1, &order); }
        v.w.village.as_mut().unwrap().hunger[0] = hunger; v.w.people[0].thirst = 0;
        // (A few steps off, the bush in sight but out of reach.)
        by_food(&mut v, 0, 5, hunger);
        v.w.fall(false, 0);
        let path = lying_path(&mut v, 0, 3);
        { let m = &v.folk[0].m; println!("  fatigue {} arousal {} stress {}: {}", m.mods.fatigue, m.mods.arousal, m.mods.stress, m.last.why); }
        let path: Vec<bool> = path.into_iter().chain(lying_path(&mut v, 0, 37)).collect();
        println!("dusk, hunger {hunger}: first up {:?}; why: {}", first_up(&path), v.folk[0].m.last.why);
        out.push(first_up(&path));
    }
    assert!(out[0].is_none_or(|t| t >= 5), "tired and a little hungry, it rests lying first ({:?})", out[0]);
    assert!(out[1].is_some_and(|t| t <= 2), "very hungry, it stands ({:?})", out[1]);
}

/// Two days of a village of 12 (three seeds): every 20 ticks of the day someone not already down
/// falls where they are. Every fall ends with the person standing (by the end of a third day).
#[test]
fn a_healthy_fallen_body_never_stays_down_forever() {
    let mut all: Vec<u32> = vec![];
    for seed in 1..=3u64 {
        let mut v = valley(seed, 12, true, None);
        let order: Vec<usize> = (0..12).collect();
        let mut open: Vec<(usize, u32)> = vec![];
        for t in 0..3 * 301u32 {
            if t % 20 == 10 && t % 301 < 280 && t < 2 * 301 {
                let i = (fv_mind_lab::rng::hash(seed, t as u64, 0, 0x57a7d) % 12) as usize;
                if !v.w.lying(false, i) && !v.w.people[i].asleep { v.w.fall(false, i); open.push((i, v.w.tick)); }
            }
            v.step(1, &order);
            if t == 3 * 301 - 2 { for &(i, _) in &open { println!("seed {seed}: {i} still down: {}; fatigue {} hunger {} thirst {} asleep {}", v.folk[i].m.last.why, v.folk[i].m.mods.fatigue, v.w.village.as_ref().unwrap().hunger[i], v.w.people[i].thirst, v.w.people[i].asleep); } }
            open.retain(|&(i, at)| if v.w.lying(false, i) { true } else { all.push(v.w.tick - at); false });
        }
        assert!(open.is_empty(), "seed {seed}: still down at the end: {open:?}");
    }
    all.sort_unstable();
    println!("{} falls: ticks to stand, median {}, 90th {}, most {}", all.len(), all[all.len() / 2], all[all.len() * 9 / 10], all.last().unwrap());
    assert!(all.len() >= 50);
    assert!(*all.last().unwrap() <= 2 * 301, "every fall ends within two days");
}

/// The stand-in world with `stand`: three adults fall at noon and a fourth faints for half an hour
/// (7.5 ticks). They stand by their own choice; the fainted one's tries are refused until it can.
/// A run saved while they lie and resumed follows the unbroken run tick for tick.
#[test]
fn the_stand_in_world_stands_by_choice_and_resumes_as_unbroken() {
    use fv_mind_lab::wild::save::{load, save};
    let (mut a, down) = fv_mind_lab::hashes::stand_wild();
    let order: Vec<usize> = (0..a.people()).collect();
    let path: Vec<u64> = (0..30).map(|_| { a.step(1, &order); a.state_hash() }).collect();
    // (On to the next noon: a tired one may nap where it lies first.)
    let mut up_at = vec![None; down.len()];
    for t in 30..360u32 { if down.iter().all(|&i| a.w.x_stand[i].ups >= 1) { break; } a.step(1, &order); for (k, &i) in down.iter().enumerate() { if up_at[k].is_none() && a.w.x_stand[i].ups >= 1 { up_at[k] = Some(t); } } }
    println!("first up (ticks of 4 min after the falls, past the first 30): {up_at:?}");
    for &i in &down { let l = a.w.x_stand[i]; println!("body {i}: down {} ups {} refused {}; last why: {}", l.down, l.ups, l.refused, a.folk[i].p.m.last.why); }
    assert!(down.iter().all(|&i| a.w.x_stand[i].ups >= 1), "every one stood");
    assert!(up_at[3].is_some(), "the fainted one stood once it could");
    let (mut b, _) = fv_mind_lab::hashes::stand_wild();
    for _ in 0..3 { b.step(1, &order); }
    assert!(b.w.lying(down[3]), "saved while the fainted one lies");
    let bytes = save(&mut b, &[]);
    let mut l = load(&bytes).expect("loads");
    assert_eq!(save(&mut l.sim, &[]), bytes, "saving the loaded run gives the same file");
    for (k, h) in path.iter().enumerate().skip(3) { l.sim.step(1, &order); assert_eq!(l.sim.state_hash(), *h, "tick {} after the falls", k + 1); }
}

/// The pinned-style runs (`hashes::stand_runs`, also built for wasm32 in `determinism.rs`) repeat,
/// and the switch moves the village's hash.
#[test]
fn stand_runs_repeat() {
    let a = fv_mind_lab::hashes::stand_runs();
    let b = fv_mind_lab::hashes::stand_runs();
    for (x, y) in a.iter().zip(&b) { println!("{:#018x}  {}", x.1, x.0); assert_eq!(x, y); }
    assert_ne!(a[0].1, a[1].1);
    let _ = a_bush;
}

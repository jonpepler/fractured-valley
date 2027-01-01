//! `Config::place_cap_hard` (WO26, 24 Dec): the place cap that holds. Animals that leave poor ground
//! learnt 200–250 places each against a cap of 24, because the soft cap (`make_room_for_place`)
//! never lets go of a place where food is expected, which for an animal is almost every place.
//! With the hard cap the mind's own places, awake and dormant, never number more than the cap:
//! the one worth least (`Mind::place_worth`: expected gain net of distance from home, decayed by
//! the nights since it was last in sight) is forgotten and its node serves the new place. Off by
//! default: every pin stands (`determinism.rs` and the rest pass unchanged).

use fv_mind_lab::hashes::{forager, place_cap_runs, place_cap_village};
use fv_mind_lab::fox::world::Kind;
use fv_mind_lab::long::ck::{Ck, Cx};
use fv_mind_lab::mind::{key, Config, Mind};
use fv_mind_lab::store::{Runtime, Store};
use fv_mind_lab::wild::sim::{Setup, Sim, Spec};

fn saved(m: &mut Mind<Runtime>) -> usize { let mut c = Cx::writer(); m.ck(&mut c); c.buf.len() }
fn held(m: &Mind<Runtime>) -> usize { let (a, c) = forager::own_places(m); a + c }

#[test]
fn the_hard_cap_holds_over_a_long_run() {
    let mut m = forager::mind(24, true);
    let founding = m.place_nodes.len();
    let mut most = 0;
    for d in 0..12 { forager::day(&mut m, d, &mut |m| { most = most.max(held(m)); assert!(m.place_nodes.len() <= founding + 24); }); }
    assert!(most <= 24, "the mind held {most} places of its own");
    assert_eq!(most, 24, "the forager fills its cap");
}

/// The bug the hard cap fixes: without it, and with the soft cap, the forager learns a place at
/// every bush it sees (900), and its saved mind grows with them; with it, the size stays flat.
#[test]
fn without_it_the_places_and_the_save_grow_and_with_it_they_stay_flat() {
    let run = |cap: u16, hard: bool| {
        let mut m = forager::mind(cap, hard);
        let mut sizes = vec![];
        for d in 0..8 { forager::day(&mut m, d, &mut |_| {}); if d == 3 || d == 7 { sizes.push(saved(&mut m)); } }
        (forager::own_places(&m).0, sizes)
    };
    let (none, s0) = run(0, false);
    let (soft, s1) = run(24, false);
    let (hard, s2) = run(24, true);
    assert!(none > 800 && soft > 800, "no cap {none}, soft cap {soft}");
    assert_eq!(hard, 24);
    assert!(s0[0] > 50 * s2[0] && s1[0] > 50 * s2[0], "saved sizes {s0:?} {s1:?} {s2:?}");
    // Day 8 against day 4, after the walk has covered the field: within 20 % (flat).
    assert!(s2[1] * 10 <= s2[0] * 12 && s2[1] * 10 >= s2[0] * 8, "hard cap sizes {s2:?}");
}

/// A mind of 4 places of its own near the den (8, 30), and a fifth, sixth...: who is forgotten.
#[test]
fn the_places_worth_most_are_kept() {
    let berry = key(Kind::Berry.k(), false);
    let mut m = forager::mind(4, true);
    m.nights = 20;
    let xs = [(10, 30), (14, 30), (18, 30), (22, 30)];
    let pis: Vec<usize> = xs.iter().map(|&(x, y)| m.add_place("p", x, y, None)).collect();
    for (&pi, e) in pis.iter().zip([900i16, 500, 0, 900]) { m.expect[pi].set(berry, e); }
    for &pi in &pis { m.place_seen.resize(m.place_nodes.len(), 20); m.place_seen[pi] = 20; }
    let nodes = m.place_nodes.len();
    // The empty place (worth 0) goes; the new place takes its node and index.
    let e = m.add_place("e", 26, 30, None);
    assert_eq!(e, pis[2]);
    assert_eq!(m.place_nodes.len(), nodes);
    assert_eq!(m.place_xy(e), (26, 30));
    assert!([pis[0], pis[1], pis[3]].iter().all(|&pi| m.place_learnt(pi)));
    // Equal gain: the one farther from home goes (22 against 10 cells from the den).
    m.expect[e].set(berry, 900);
    m.expect[pis[1]].set(berry, 900);
    let f = m.add_place("f", 40, 40, None);
    assert_eq!(f, e, "the farthest of equal places goes first");
    // Equal gain and distance: the one longest out of sight goes.
    m.expect[f].set(berry, 0);
    let w = |m: &Mind<Runtime>, pi: usize| m.place_worth(pi, (8, 30));
    m.place_seen[pis[0]] = 5;
    assert!(w(&m, pis[0]) < w(&m, pis[3]) * 3 / 4, "fifteen nights unseen weigh less");
    // A place kept whatever its worth: the walk's target.
    m.goal = Some(m.place_nodes[f]);
    let g = m.add_place("g", 60, 10, None);
    assert_ne!(g, f, "the goal is kept");
    assert!(m.place_learnt(f));
    assert_eq!(g, pis[0], "then the place least worth: unseen longest");
    assert_eq!(held(&m), 4);
}

/// The place underfoot and home are kept.
#[test]
fn underfoot_and_home_are_kept() {
    let berry = key(Kind::Berry.k(), false);
    let mut m = forager::mind(2, true);
    let a = m.add_place("a", 30, 30, None);
    // (b out of sight from a, 12 cells off: a place in sight is kept too, `in_sight_is_kept`.)
    let b = m.add_place("b", 42, 30, None);
    m.expect[b].set(berry, 900);
    m.at = Some((30, 30));
    let c = m.add_place("c", 50, 30, None);
    assert_eq!(c, b, "a is underfoot, so b goes, whatever its worth");
    assert!(m.place_learnt(a));
    // Home (the learnt place of the highest own value: the den, founding's) is never forgotten,
    // nor counted: it is founding's, not the mind's own.
    let den = (0..m.place_nodes.len()).find(|&pi| m.place_xy(pi) == (8, 30)).unwrap();
    assert!(m.place_learnt(den));
    // A place of the mind's own holding the most value is home, and kept.
    m.store.set_val(m.place_nodes[c], 900);
    m.at = None;
    let d = m.add_place("d", 60, 30, None);
    assert_eq!(d, a);
    assert!(m.place_learnt(c));
}

#[test]
fn off_by_default_and_hashed_only_when_on() {
    let c = Config::default();
    assert!(!c.place_cap_hard);
    let h = |c: &Config| { use std::hash::{Hash, Hasher}; let mut h = std::collections::hash_map::DefaultHasher::new(); c.hash(&mut h); h.finish() };
    let mut on = c; on.place_cap = 24;
    let mut hard = on; hard.place_cap_hard = true;
    assert_ne!(h(&on), h(&hard));
    // The mode part: `pcap<N>` sets both for every villager.
    assert_eq!(Setup::of("once+pcap24").pcap, 24);
    assert_eq!(Setup::of("once").pcap, 0);
}

/// In the stand-in world: no villager's mind holds more than the cap of its own places.
#[test]
fn villagers_hold_no_more_than_the_cap() {
    let mut s = Sim::build(&Spec::new(&format!("{}+pcap8", place_cap_village()), 3, 2));
    assert!(s.folk.iter().all(|v| v.p.m.cfg.place_cap == 8 && v.p.m.cfg.place_cap_hard));
    let mut most = 0;
    let n = s.folk.len();
    let order: Vec<usize> = (0..n).collect();
    while s.day() < 2 {
        s.step(1, &order);
        for v in &s.folk {
            let m = &v.p.m;
            let k = (0..m.place_nodes.len()).filter(|&pi| m.place_nodes[pi] >= m.young_from && (m.place_learnt(pi) || m.is_cold(m.place_nodes[pi]))).count();
            most = most.max(k);
        }
    }
    assert!(most <= 8, "a villager held {most} places of its own");
}

/// The pinned-style runs (`hashes::place_cap_runs`, also built for wasm32 in `determinism.rs`)
/// repeat, and the cap changes them.
#[test]
fn the_hash_runs_repeat_and_differ() {
    let a = place_cap_runs();
    let b = place_cap_runs();
    for (x, y) in a.iter().zip(&b) { println!("{:#018x}  {}", x.1, x.0); assert_eq!(x.1, y.1, "{}", x.0); }
    assert_ne!(a[1].1, a[2].1);
    assert_ne!(a[3].1, a[4].1);
}

/// The ring of eight bushes round (100, 100), 8–9 cells off: all in sight (10), each its own place
/// (6), none underfoot. Far from the forager's rows, so the mind knows none of them.
const RING: [(i32, i32); 8] = [(108, 100), (106, 106), (100, 108), (94, 106), (92, 100), (94, 94), (100, 92), (106, 94)];
fn ring_sense(t: u32, at: (i32, i32), hunger: i32) -> fv_mind_lab::mind::Sense {
    use fv_mind_lab::mind::{Body, Seen, Sense};
    let seen = RING.iter().enumerate().filter(|(_, b)| (b.0 - at.0).pow(2) + (b.1 - at.1).pow(2) <= 100)
        .map(|(i, b)| Seen { id: 5000 + i as u32, kind: Kind::Berry.k(), x: b.0, y: b.1, approaching: false, available: true }).collect();
    Sense { tick: t, seed: fv_mind_lab::fox::scenarios::SEED, body: Body { x: at.0, y: at.1, hunger, pain: 0, asleep: false, drowsy: 0, hunger2: 0, rh: [0; 3], debt: 0, lying: false }, seen, cues: vec![], alarms: vec![], smell: vec![], worth: None }
}
/// A mind with every place of its cap (24) taken stands where it sees a patch of eight bushes it
/// knows nothing of, on none of them, for 300 looks; then, hungry, it may walk and eat (each
/// bush feeds it). Returns (looks after the 32nd with a bush at full surprise, meals, most own
/// places held).
fn ring_run(hard: bool) -> (u32, u32, usize) {
    let mut m = forager::mind(24, hard);
    forager::day(&mut m, 0, &mut |_| {});
    assert_eq!(held(&m), if hard { 24 } else { held(&m) });
    let t0 = forager::DAY_TICKS + 1;
    let (mut repeat, mut meals, mut most) = (0, 0, 0);
    for k in 0..300 {
        m.live(&ring_sense(t0 + k, (100, 100), 0));
        most = most.max(held(&m));
        if k >= 32 && m.last.percepts.iter().any(|p| p.error >= 1000) { repeat += 1; }
    }
    let (mut at, mut hunger) = ((100, 100), 0);
    for k in 300..1500 {
        hunger = (hunger + 3).min(1000);
        match m.live(&ring_sense(t0 + k, at, hunger)) {
            fv_mind_lab::mind::Action::WalkTo { x, y } => { at.0 += (x - at.0).signum(); at.1 += (y - at.1).signum(); }
            fv_mind_lab::mind::Action::Eat { entity } if RING.get((entity as usize).wrapping_sub(5000)).is_some_and(|b| (b.0 - at.0).abs().max((b.1 - at.1).abs()) <= 1) => { meals += 1; hunger = 0; }
            _ => {}
        }
        most = most.max(held(&m));
    }
    (repeat, meals, most)
}

/// WO26's starving deer, in the mind lab: with the cap full, two foods in sight with no place to
/// spare took turns forgetting each other on every look (`make_room_hard` forgot the place just
/// learnt for the next one), so each was seen at expected 0, error 1000, forever, and the stress
/// of it kept the animal from eating. A place whose ground is in sight is now kept: the patch's
/// places stay, learn from each look, and the surprise wears off as it would with no cap.
#[test]
fn in_sight_is_kept_so_a_seen_patch_stops_surprising_and_feeds() {
    let (repeat, meals, most) = ring_run(true);
    let (repeat0, meals0, _) = ring_run(false);
    println!("hard cap 24: {repeat} of 268 looks with a bush at full surprise, {meals} meals, most own places {most}; soft cap: {repeat0}, {meals0} meals");
    assert_eq!(repeat, 0, "a bush seen at full surprise on {repeat} looks after the 32nd");
    assert!(meals >= 3, "{meals} meals");
    // Eight places in sight are kept: the cap holds, with them, at 24.
    assert!(most <= 24, "the mind held {most} places of its own");
}

/// A place in sight from where the body stands is kept, whatever its worth; with every place in
/// sight, none is forgotten and the new one goes over the cap.
#[test]
fn in_sight_is_kept() {
    let mut m = forager::mind(2, true);
    let a = m.add_place("a", 20, 30, None);
    let b = m.add_place("b", 36, 30, None);
    m.expect[a].set(key(Kind::Berry.k(), false), 900);
    m.at = Some((40, 30));
    let c = m.add_place("c", 46, 30, None);
    assert_eq!(c, a, "b, worth nothing, is in sight (4 cells off): a, worth more, 20 off, goes");
    assert!(m.place_learnt(b));
    m.at = Some((41, 30));
    let nodes = m.place_nodes.len();
    let d = m.add_place("d", 25, 30, None);
    assert!(m.place_learnt(b) && m.place_learnt(c) && m.place_learnt(d));
    assert_eq!((m.place_nodes.len(), held(&m)), (nodes + 1, 3), "both in sight: one over the cap");
}

/// Three bushes at the corners of a square of sight (10 each way, as a layer may show it), 12.7 cells off in a
/// straight line: outside the circle `make_room_hard` keeps. With the map full, any two it isn't walking to take
/// turns forgetting each other and stay new at every look: a fox lay startled till it starved (WO34). `Config::keep_seen`: the
/// places of what is in this look are kept, so the surprise wears off.
#[test]
fn what_is_in_the_look_is_kept_past_the_circle_of_sight() {
    let run = |keep: bool| {
        let mut m = forager::mind(24, true);
        m.cfg.keep_seen = keep;
        // (Every place it knows is worth keeping, and none lies dormant: food is expected there.)
        for i in 0..24 { let pi = m.add_place("known", 20 + 15 * (i % 6), 200 + 15 * (i / 6), None); m.expect[pi].set(key(Kind::Berry.k(), false), 900); }
        assert!(held(&m) == 24 && m.cold.is_empty());
        let (mut startled, mut most) = (0, 0);
        for k in 0..300 {
            let mut s = ring_sense(forager::DAY_TICKS + 1 + k, (100, 100), 0);
            s.seen = [(109, 109), (91, 109), (109, 91)].iter().enumerate().map(|(i, b)| fv_mind_lab::mind::Seen { id: 5000 + i as u32, kind: Kind::Berry.k(), x: b.0, y: b.1, approaching: false, available: true }).collect();
            m.live(&s);
            most = most.max(held(&m));
            if k >= 32 && m.last.percepts.iter().any(|p| p.error >= 1000) { startled += 1; }
        }
        assert!(m.in_look.is_empty(), "only while a look teaches");
        (startled, m.mods.arousal, most)
    };
    let (off, on) = (run(false), run(true));
    println!("looks with a bush at full surprise, arousal at the end, most places: off {off:?}, on {on:?}");
    assert!(off.0 > 200, "the fault is there without it: {off:?}");
    assert_eq!(on.0, 0, "{on:?}");
    assert!(on.1 < 100 && on.2 <= 24, "{on:?}");
}

/// Off by default, and only a mind that has it hashes differently.
#[test]
fn keep_seen_is_off_and_hashed_only_when_on() {
    use std::hash::{Hash, Hasher};
    let h = |c: &fv_mind_lab::mind::Config| { let mut x = std::collections::hash_map::DefaultHasher::new(); c.hash(&mut x); x.finish() };
    let c = fv_mind_lab::mind::Config::default();
    assert!(!c.keep_seen);
    let mut on = c; on.keep_seen = true;
    assert_ne!(h(&c), h(&on));
}

/// `Config::keep_seen` with more in the look than the map may hold: nothing in the look is forgotten, the map goes
/// over its cap by what is missing and no further, and all of it stops surprising.
#[test]
fn a_look_fuller_than_the_map_goes_over_the_cap_and_no_further() {
    let mut m = forager::mind(2, true);
    m.cfg.keep_seen = true;
    let corners = [(109, 109), (91, 109), (109, 91), (91, 91)];
    let mut most = 0;
    for k in 0..400 {
        let mut s = ring_sense(1 + k, (100, 100), 0);
        s.seen = corners.iter().enumerate().map(|(i, b)| fv_mind_lab::mind::Seen { id: 5000 + i as u32, kind: Kind::Berry.k(), x: b.0, y: b.1, approaching: false, available: true }).collect();
        m.live(&s);
        most = most.max(held(&m));
        assert!(k < 32 || m.last.percepts.iter().all(|p| p.error < 1000), "look {k}");
    }
    assert_eq!(most, 4);
}

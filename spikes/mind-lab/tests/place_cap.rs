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
    let b = m.add_place("b", 40, 30, None);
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

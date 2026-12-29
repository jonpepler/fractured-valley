//! The where list (`where<K>`, `mind::Config::where_k`; lead notes bz0y and yx8z): a choice weighs,
//! besides the places in the 8-node workspace, the K most active places of the think. Off unless the
//! mode names it, so every other mode is as before (the pins elsewhere hold).

use fv_mind_lab::wild::sim::{expand_mode, Sim, Spec, GAME_ARM};
use fv_mind_lab::wild::world::{DAY_S, TICK};

/// Over day 2 of seed 1: (places scored per awake adult think, thinks), counted at each think.
fn scored(extra: &str) -> (u64, u64) {
    let mut s = Sim::build(&Spec::new(&expand_mode(&format!("{GAME_ARM}{extra}")), 1, 3));
    let o: Vec<usize> = (0..s.people()).collect();
    for _ in 0..DAY_S / TICK { s.step(1, &o); }
    let mut last: Vec<u64> = s.folk.iter().map(|v| v.mental.stats.thinks).collect();
    let (mut n, mut k) = (0u64, 0u64);
    for _ in 0..DAY_S / TICK {
        s.step(1, &o);
        if last.len() < s.folk.len() { last.resize(s.folk.len(), 0); }
        for i in 0..s.folk.len() {
            let v = &s.folk[i];
            let th = v.mental.stats.thinks != last[i]; last[i] = v.mental.stats.thinks;
            let b = &s.w.bodies[i];
            if th && b.alive && !b.wanderer && !b.asleep && s.w.adult(i) { n += v.p.m.last.scores.len() as u64; k += 1; }
        }
    }
    (n, k)
}

/// With the list, a think weighs more places: the workspace's few, and the most active of the rest.
#[test]
fn the_where_list_weighs_more_places() {
    let (n0, k0) = scored("");
    let (n1, k1) = scored("+where8");
    assert!(k0 > 1000 && k1 > 1000, "thinks {k0} {k1}");
    let (m0, m1) = (n0 * 1000 / k0, n1 * 1000 / k1);
    eprintln!("places scored per think (per mille): {m0} without, {m1} with");
    assert!(m1 > m0 * 3 / 2, "{m1} against {m0}");
}

/// Only the villagers' minds carry it, and only when the mode names it; it is part of the mind's
/// state hash, so a run with it is not mistaken for one without.
#[test]
fn the_where_list_is_set_from_the_mode_and_hashed() {
    let a = Sim::build(&Spec::new(&expand_mode(GAME_ARM), 1, 1));
    let b = Sim::build(&Spec::new(&expand_mode(&format!("{GAME_ARM}+where8")), 1, 1));
    assert!(a.folk.iter().all(|v| v.p.m.cfg.where_k == 0));
    assert!(b.folk.iter().zip(&b.w.bodies).all(|(v, w)| v.p.m.cfg.where_k == if w.wanderer { 0 } else { 8 }));
    assert_ne!(a.state_hash(), b.state_hash());
}

#[test]
fn a_where_run_is_saved_and_loads_the_same_after_a_slot_changes_hands() {
    use fv_mind_lab::wild::save::{load, save};
    use fv_mind_lab::wild::sim::{expand_mode, Sim, Spec, GAME_ARM};
    let spec = Spec::new(&expand_mode(&format!("{GAME_ARM}+where8")), 1, 4);
    let mut a = Sim::build(&spec);
    a.run_days(4, 1);
    let fresh = Sim::build(&spec);
    assert!(a.folk.iter().zip(&fresh.folk).any(|(x, y)| x.p.m.cfg.where_k != y.p.m.cfg.where_k), "a slot changed hands");
    let f = save(&mut a, &[]);
    let mut b = load(&f).expect("loads").sim;
    assert_eq!(a.state_hash(), b.state_hash());
    a.run_days(1, 1); b.run_days(1, 1);
    assert_eq!(a.state_hash(), b.state_hash(), "a day after loading");
}

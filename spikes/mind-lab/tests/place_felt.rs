//! Lead note ryx8 (`placefelt`): the place underfoot comes to mind by what it eases of what is
//! felt now, not by a flat 300 a tick (`PLACE_CONTEXT`). Before, about 390 of the 645 that the place
//! underfoot held, far from home an hour before dusk, came from only being there (store
//! `research/mind-lab/runs/place-pull/`). What is seen there still comes in through the senses.
use fv_mind_lab::wild::save::{load, save};
use fv_mind_lab::wild::sim::{expand_mode, Sim, Spec, GAME_ARM};
use fv_mind_lab::wild::world::{DAY_S, TICK};

fn mode(parts: &str) -> String { expand_mode(&format!("{GAME_ARM}{parts}")) }

#[test]
fn off_by_default_and_on_only_with_the_part() {
    let off = Sim::build(&Spec::new(&mode(""), 1, 1));
    let on = Sim::build(&Spec::new(&mode("+placefelt"), 1, 1));
    assert!(!off.setup.placefelt && on.setup.placefelt);
    assert!(off.folk.iter().all(|v| !v.p.m.cfg.place_felt));
    assert!(on.folk.iter().all(|v| v.p.m.cfg.place_felt));
    assert_ne!(off.state_hash(), on.state_hash());
}

/// The mean activation of the place underfoot, over awake adults, a look every 10 minutes from
/// day 2 to day 6.
fn underfoot(parts: &str) -> (i64, i64) {
    let mut s = Sim::build(&Spec::new(&mode(parts), 1, 6));
    s.run_days(2, 1);
    let (mut sum, mut n) = (0i64, 0i64);
    let o: Vec<usize> = (0..s.folk.len()).collect();
    for t in 0..4 * DAY_S / TICK {
        s.step(1, &o);
        if t % (600 / TICK) != 0 { continue; }
        for i in 0..s.folk.len().min(s.w.bodies.len()) {
            let b = &s.w.bodies[i];
            if !b.alive || b.asleep || b.wanderer || s.w.age(i) < 16 * 365 { continue; }
            let v = &s.folk[i]; let m = &v.p.m; let sp = &v.scene.people[v.p.i];
            if let Some(pi) = m.place_index_at(sp.x, sp.y) { sum += m.st.get(m.place_nodes[pi]) as i64; n += 1; }
        }
    }
    assert!(n > 1000, "looks {n}");
    (sum / n, n)
}

#[test]
fn the_place_underfoot_holds_far_less_on_the_mind_for_only_being_there() {
    let (base, _) = underfoot("");
    let (felt, _) = underfoot("+placefelt");
    assert!(felt * 3 < base * 2, "underfoot {felt} with placefelt against {base} without");
}

#[test]
fn a_placefelt_run_is_saved_and_a_loaded_run_goes_on_the_same() {
    let mut a = Sim::build(&Spec::new(&mode("+placefelt"), 1, 3));
    a.run_days(2, 1);
    let f = save(&mut a, &[]);
    let mut b = load(&f).expect("loads").sim;
    assert!(b.setup.placefelt && b.folk.iter().all(|v| v.p.m.cfg.place_felt));
    assert_eq!(a.state_hash(), b.state_hash());
    a.run_days(1, 1); b.run_days(1, 1);
    assert_eq!(a.state_hash(), b.state_hash(), "a day after loading");
}

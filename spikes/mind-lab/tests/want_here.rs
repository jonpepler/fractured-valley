//! Lead note 5kjr (`wanthere`, blocking by the act): a place learns a link to what a need wants
//! only while a thing that answers it is in sight there. Eating, drinking and warming at a fire
//! need a thing and are learnt where it is; lying down can be done anywhere, so bare ground isn't
//! learnt as giving rest, and a hut (a kind of rest) still is. Before, rest was learnt at about half
//! of a person's places, wherever they had lain (store `research/mind-lab/runs/relief-spread/`).
use fv_mind_lab::store::Store as _;
use fv_mind_lab::wild::save::{load, save};
use fv_mind_lab::wild::sim::{expand_mode, Sim, Spec, GAME_ARM_28DEC as GAME_ARM};
// (These are tests of a part, made on the 28 Dec game arm, before the part was in it.)

fn mode(parts: &str) -> String { expand_mode(&format!("{GAME_ARM}{parts}")) }

#[test]
fn off_by_default_and_on_only_with_the_part() {
    let off = Sim::build(&Spec::new(&mode(""), 1, 1));
    let on = Sim::build(&Spec::new(&mode("+wanthere"), 1, 1));
    assert!(!off.setup.wanthere && on.setup.wanthere);
    assert!(off.folk.iter().all(|v| v.p.m.cfg.want_here == [u32::MAX; 5]));
    for v in on.folk.iter().filter(|v| v.p.m.cfg.want_here != [u32::MAX; 5]) {
        let w = &v.p.m.cfg.want_here;
        assert!(w.contains(&v.p.ids.rest) && w.contains(&v.p.ids.water), "{w:?}");
        assert!(!w.contains(&v.p.ids.danger));
    }
    assert!(on.folk.iter().any(|v| v.p.m.cfg.want_here != [u32::MAX; 5]));
    assert_ne!(off.state_hash(), on.state_hash());
}

/// Over living adults' places after `days`: (places, places with any link to rest, sum of those
/// links both ways, fast and slow; the same sum for water).
fn held(parts: &str, days: u32) -> (i64, i64, i64, i64) {
    let mut s = Sim::build(&Spec::new(&mode(parts), 1, days));
    s.run_days(days, 1);
    let (mut n, mut with, mut rest, mut water) = (0, 0, 0, 0);
    for i in 0..s.folk.len().min(s.w.bodies.len()) {
        let b = &s.w.bodies[i];
        if !b.alive || b.wanderer || s.w.age(i) < 16 * 365 { continue; }
        let v = &s.folk[i]; let m = &v.p.m;
        for &p in &m.place_nodes {
            let w = |t: u32| m.store.links_vec(p).iter().filter(|l| l.to == t).map(|l| l.slow as i64 + l.fast.max(0) as i64).sum::<i64>()
                + m.store.links_vec(t).iter().filter(|l| l.to == p).map(|l| l.slow as i64 + l.fast.max(0) as i64).sum::<i64>();
            let r = w(v.p.ids.rest);
            n += 1; if r > 0 { with += 1; } rest += r; water += w(v.p.ids.water);
        }
    }
    (n, with, rest, water)
}

#[test]
fn rest_is_learnt_at_half_the_places_and_water_is_kept() {
    let (n0, w0, r0, a0) = held("", 8);
    let (n1, w1, r1, a1) = held("+wanthere", 8);
    eprintln!("places {n0}/{n1}, with rest {w0}/{w1}, rest {r0}/{r1}, water {a0}/{a1}");
    // (Seed 1, 8 days: 240 of 1 808 places against 480 of 1 824; rest held 55%; water 96%.)
    assert!(w1 * n0 * 10 <= w0 * n1 * 6, "places with rest: {w1} of {n1} against {w0} of {n0}");
    assert!(r1 * 3 < r0 * 2, "rest held {r1} against {r0}");
    assert!(a1 * 10 >= a0 * 9, "what drinking teaches is kept: water {a1} against {a0}");
    assert!(r1 > 0, "a hut still teaches rest");
}

#[test]
fn a_wanthere_run_is_saved_and_a_loaded_run_goes_on_the_same() {
    let mut a = Sim::build(&Spec::new(&mode("+wanthere"), 1, 3));
    a.run_days(2, 1);
    let f = save(&mut a, &[]);
    let mut b = load(&f).expect("loads").sim;
    assert!(b.setup.wanthere);
    for (x, y) in a.folk.iter().zip(&b.folk) { assert_eq!(x.p.m.cfg.want_here, y.p.m.cfg.want_here); }
    assert_eq!(a.state_hash(), b.state_hash());
    a.run_days(1, 1); b.run_days(1, 1);
    assert_eq!(a.state_hash(), b.state_hash(), "a day after loading");
}

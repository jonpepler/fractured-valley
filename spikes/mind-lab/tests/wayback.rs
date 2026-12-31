//! Lead notes 898e, f8h2 (`wayback`): every option is weighed by the night it leaves me with,
//! against staying: the best night I know that I can still reach before dark from where it leaves
//! me, with the light I keep in hand. foresee2's nights are learnt as before; its evening cue is not
//! given. Nothing names home or reads a clock.
use fv_mind_lab::mind::Nights;
use fv_mind_lab::wild::bridge::{MentalExt26, WAY_MARGIN, WAY_UNKNOWN};
use fv_mind_lab::wild::save::{load, save};
use fv_mind_lab::wild::sim::{expand_mode, Sim, Spec, GAME_ARM};

fn mode(parts: &str) -> String { expand_mode(&format!("{GAME_ARM}{parts}")) }

#[test]
fn off_by_default_and_on_only_with_the_part() {
    let base = Sim::build(&Spec::new(&mode(""), 1, 1));
    let two = Sim::build(&Spec::new(&mode("+foresee2"), 1, 1));
    let way = Sim::build(&Spec::new(&mode("+wayback"), 1, 1));
    assert!(!base.setup.bridge.wayback && !two.setup.bridge.wayback);
    assert!(way.setup.bridge.wayback && way.setup.bridge.foresee2 && way.setup.bridge.foresee);
    assert!(base.folk.iter().chain(&two.folk).all(|v| v.ext26 == MentalExt26::default()));
    // (The species' preset lives in every mind.)
    assert!(way.folk.iter().all(|v| v.ext26.unknown == WAY_UNKNOWN && v.ext26.margin == WAY_MARGIN));
    assert_ne!(two.state_hash(), way.state_hash());
}

#[test]
fn foresee2_alone_is_as_it_was_and_wayback_gives_no_cue() {
    let mut two = Sim::build(&Spec::new(&mode("+foresee2"), 1, 6));
    two.run_days(6, 1);
    assert!(two.folk.iter().all(|v| v.ext26 == MentalExt26::default()));
    assert!(two.folk.iter().any(|v| v.ext22.cued > 0), "foresee2 still cues");
    let mut way = Sim::build(&Spec::new(&mode("+wayback"), 1, 6));
    way.run_days(6, 1);
    assert!(way.folk.iter().all(|v| v.ext22.cued == 0), "no evening cue under wayback");
    assert!(way.folk.iter().any(|v| v.ext22.learnt > 0), "nights are still learnt");
    // (The light has been seen through a day; first nights at places fed the unknown figure.)
    assert!(way.folk.iter().any(|v| v.ext26.span > 0));
    assert!(way.folk.iter().any(|v| v.ext26.unknown != WAY_UNKNOWN));
    // (A new place starts from what unknown places bring, not from nothing.)
    assert!(way.folk.iter().any(|v| v.ext25.exp.iter().any(|e| e.1.iter().all(|&q| q > 0))));
}

/// One good night 20 cells off; nothing else known; unknown places are hard.
fn nights(left: i32) -> Nights {
    Nights { best: vec![(7, 20, 0, 300)], known: vec![(20, 0, 300)], unknown: 2400, left, gap: 15, hold: None, chosen: Default::default() }
}

#[test]
fn at_noon_nothing_costs_and_late_staying_does() {
    // (Noon: light for 200 ticks. From here, from a step further out and after staying a think,
    // the good night is still in reach: no option costs anything.)
    let n = nights(200);
    let now = n.night_of(0, 0, 0, 2);
    assert_eq!(now, 300);
    assert_eq!(n.night_of(0, 0, n.gap, 2), now);
    assert_eq!(n.night_of(-10, 0, 10, 2), now);
    // (Late: 30 ticks left. Staying a think leaves 15, too few for 20 cells: the night is the
    // hillside's. Walking 5 cells toward it leaves 25 and 15 cells to go: still in reach.)
    let n = nights(30);
    assert_eq!(n.night_of(0, 0, 0, 2), 300);
    assert_eq!(n.night_of(0, 0, n.gap, 2), 2400);
    assert_eq!(n.night_of(5, 0, 5, 2), 300);
    // (Going the other way, 5 cells out: 25 cells to go with 25 ticks left: just in reach; 6 out
    // is not.)
    assert_eq!(n.night_of(-5, 0, 5, 2), 300);
    assert_eq!(n.night_of(-6, 0, 6, 2), 2400);
    // (Too late for anything: the night at the spot: the known place there, else unknown.)
    let n = nights(-1);
    assert_eq!(n.night_of(20, 1, 0, 2), 300);
    assert_eq!(n.night_of(0, 0, 0, 2), 2400);
}

#[test]
fn saved_and_a_loaded_run_goes_on_the_same() {
    let mut a = Sim::build(&Spec::new(&mode("+wayback"), 1, 4));
    a.run_days(4, 1);
    assert!(a.folk.iter().any(|v| v.ext26.span > 0));
    let f = save(&mut a, &[]);
    let mut b = load(&f).expect("loads").sim;
    assert_eq!(a.state_hash(), b.state_hash());
    for (x, y) in a.folk.iter().zip(&b.folk) { assert_eq!(x.ext26, y.ext26); }
    a.run_days(1, 1); b.run_days(1, 1);
    assert_eq!(a.state_hash(), b.state_hash(), "a day after loading");
}

#[test]
fn a_run_saved_without_it_loads_as_it_was_made() {
    let mut a = Sim::build(&Spec::new(&mode("+foresee2"), 1, 3));
    a.run_days(3, 1);
    let f = save(&mut a, &[]);
    let mut b = load(&f).expect("loads").sim;
    assert!(!b.setup.bridge.wayback);
    assert!(b.folk.iter().all(|v| v.ext26 == MentalExt26::default()));
    assert_eq!(a.state_hash(), b.state_hash());
    a.run_days(1, 1); b.run_days(1, 1);
    assert_eq!(a.state_hash(), b.state_hash(), "a day after loading");
}

#[test]
fn by_day_every_choice_is_as_on_the_base() {
    // (Same seed: the base (foresee2's learning without its cue changes nothing by day either) and
    // wayback. Until the second noon, when minds have learnt a night and seen a day's light, no
    // option costs anything, so every body does the same.)
    use fv_mind_lab::wild::world::DAY_S;
    let mut a = Sim::build(&Spec::new(&mode(""), 1, 2));
    let mut b = Sim::build(&Spec::new(&mode("+wayback"), 1, 2));
    let o: Vec<usize> = (0..a.folk.len()).collect();
    while a.w.t < DAY_S + DAY_S / 2 {
        a.step(1, &o); b.step(1, &o);
        let t = a.w.t;
        for (i, (x, y)) in a.w.bodies.iter().zip(&b.w.bodies).enumerate() { assert_eq!((x.x, x.y, x.act), (y.x, y.y, y.act), "body {i} at {t}"); }
    }
    // (By then the minds know nights and the light: the test was not empty.)
    assert!(b.folk.iter().any(|v| v.ext26.span > 0 && !v.ext25.exp.is_empty()));
}

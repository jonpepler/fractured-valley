//! Lead notes pd3b, kln3 (`foresee2`): foresee learns what a night at a place brings for every felt
//! need, in one loop over them, and brings each to mind at evening; before, only cold and
//! loneliness, so nothing pulled toward the last drink before sleep.
use fv_mind_lab::wild::bridge::{MentalExt22, MentalExt25};
use fv_mind_lab::wild::save::{load, save};
use fv_mind_lab::wild::sim::{expand_mode, Sim, Spec, GAME_ARM};

fn mode(parts: &str) -> String { expand_mode(&format!("{GAME_ARM}{parts}")) }

#[test]
fn off_by_default_and_on_only_with_the_part() {
    let one = Sim::build(&Spec::new(&mode("+foresee"), 1, 1));
    let two = Sim::build(&Spec::new(&mode("+foresee2"), 1, 1));
    assert!(one.setup.bridge.foresee && !one.setup.bridge.foresee2);
    assert!(two.setup.bridge.foresee && two.setup.bridge.foresee2);
    assert_ne!(one.state_hash(), two.state_hash());
}

#[test]
fn every_need_is_learnt_and_foresee_alone_is_as_it_was() {
    let mut s = Sim::build(&Spec::new(&mode("+foresee2"), 1, 8));
    s.run_days(8, 1);
    // (All nights go to `MentalExt25`; foresee's own expectations stay empty.)
    assert!(s.folk.iter().all(|v| v.ext22.exp.is_empty()));
    let learnt = s.folk.iter().filter(|v| v.ext22.learnt > 0).count();
    assert!(learnt > 0);
    // Thirst and hunger are learnt as well as cold and loneliness.
    for n in [0usize, 1, 2, 3] { assert!(s.folk.iter().any(|v| v.ext25.exp.iter().any(|e| e.1[n] > 0)), "need {n} never learnt"); }
    let mut f = Sim::build(&Spec::new(&mode("+foresee"), 1, 8));
    f.run_days(8, 1);
    assert!(f.folk.iter().all(|v| v.ext25 == MentalExt25::default()));
    assert!(f.folk.iter().any(|v| v.ext22 != MentalExt22::default()));
}

#[test]
fn saved_and_a_loaded_run_goes_on_the_same() {
    let mut a = Sim::build(&Spec::new(&mode("+foresee2"), 1, 4));
    a.run_days(4, 1);
    assert!(a.folk.iter().any(|v| !v.ext25.exp.is_empty()));
    let f = save(&mut a, &[]);
    let mut b = load(&f).expect("loads").sim;
    assert_eq!(a.state_hash(), b.state_hash());
    for (x, y) in a.folk.iter().zip(&b.folk) { assert_eq!(x.ext25, y.ext25); }
    a.run_days(1, 1); b.run_days(1, 1);
    assert_eq!(a.state_hash(), b.state_hash(), "a day after loading");
}

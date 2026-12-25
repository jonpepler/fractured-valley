//! What is tested is what is played: valleys, the showcase and the soak tester have the same animals (`MindBrain::new`), and a trial says that it is one.
//! From 22 to 25 December 2026 every valley was judged with home ranges bounded, and the game ran without.
use fv_wildlife::{brain::MindBrain, climate::Winter, drivers::gate_valley, save, sim::Sim, species::*};
use std::collections::BTreeMap;

/// Each species' mind settings, one animal's of each.
fn settings(s: &Sim, b: &MindBrain) -> BTreeMap<u8, fv_mind_lab::mind::Config> {
    b.minds.iter().map(|w| (s.animals[s.index_of(w.id).unwrap()].sp, w.mind.cfg)).collect()
}

/// The animals of the showcase and the soak tester: placed, and given minds by `MindBrain::new()`, one by one or together.
fn as_the_game_does() -> (Sim, MindBrain) {
    let mut s = Sim::new(9, 40, 40);
    let c = s.valley.width_cm() / 2;
    let mut b = MindBrain::new();
    for sp in [ROE_I, HARE_I] { s.place(sp, true, 800, c, c); }
    b.adopt(&s);
    for sp in [FOX_I, TIT_I] { let id = s.place(sp, true, 800, c, c); fv_wildlife::sim::Brain::born(&mut b, &s, id); }
    s.close_books();
    (s, b)
}

#[test]
fn a_tested_valley_has_the_games_animals() {
    let (vs, vb) = gate_valley(3, 60, Winter::Lyneham, MindBrain::new());
    let (gs, gb) = as_the_game_does();
    let (valley, game) = (settings(&vs, &vb), settings(&gs, &gb));
    assert_eq!(valley.len(), 4);
    assert_eq!(valley, game, "the valleys' animals have other settings than the game's");
    assert_eq!((vb.differs(), gb.differs()), ("the game's animals", "the game's animals"));
    // And a run that was saved and goes on.
    let (rs, rb) = save::load_run(&save::save_run(&vs, &vb)).unwrap();
    assert_eq!(settings(&rs, &rb), game, "a loaded valley's animals have other settings than the game's");
}

#[test]
fn a_trial_differs_and_says_so() {
    let (s, b) = gate_valley(3, 60, Winter::None, MindBrain::new().trial("unbounded"));
    let (gs, gb) = as_the_game_does();
    assert_ne!(settings(&s, &b), settings(&gs, &gb));
    assert!(b.differs().contains("unbounded") && b.differs().contains("TRIAL"), "{}", b.differs());
}

/// Neither the showcase nor the soak tester runs a trial, and both build their animals here.
#[test]
fn the_game_runs_no_trial() {
    for p in ["../rust-core/fv-showcase/src/main.rs", "../life-soak/src/main.rs"] {
        let s = std::fs::read_to_string(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(p)).expect(p);
        assert!(s.contains("MindBrain::new()"), "{p} builds its animals another way");
        assert!(!s.contains(".trial("), "{p} runs a trial");
    }
}

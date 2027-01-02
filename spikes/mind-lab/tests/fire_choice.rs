//! Lead notes 7c0b, lfih (`firechoice`): lighting a hearth is the mind's to weigh. An awake person
//! who knows how (the founders), at a hearth that is out with wood on it, lights it when the cold
//! expected, times what the hearth is learnt to ease, is worth the work. The chores and tend_home
//! rules no longer light hearths. Off by default: on 150 days it left more home nights cold than the
//! rule did (store `research/mind-lab/runs/fire-choice/`).
//! On the 1 Jan arm, the one it was judged on: with `woodland` (in the game's arm since 2 Jan) no
//! hearth is lit by choice in seed 1's first 10 days (store `research/mind-lab/filed.md`).
use fv_mind_lab::wild::sim::{expand_mode, Sim, Spec, GAME_ARM_1JAN as GAME_ARM};

fn mode(parts: &str) -> String { expand_mode(&format!("{GAME_ARM}{parts}")) }

#[test]
fn off_by_default_and_only_founders_know_how() {
    let off = Sim::build(&Spec::new(&mode("+foresee"), 1, 1));
    let on = Sim::build(&Spec::new(&mode("+foresee+firechoice"), 1, 1));
    assert!(!off.setup.bridge.fire_choice && on.setup.bridge.fire_choice);
    assert_ne!(off.state_hash(), on.state_hash());
    assert!(off.folk.iter().all(|v| !v.ext23.founder));
    assert!(on.folk.iter().all(|v| v.ext23.founder));
}

#[test]
fn every_hearth_lit_is_one_a_mind_chose_to_light() {
    let mut s = Sim::build(&Spec::new(&mode("+foresee+firechoice"), 1, 10));
    s.run_days(10, 1);
    let chose: u32 = s.folk.iter().map(|v| v.ext23.lit).sum();
    let founded: u32 = s.folk.iter().map(|v| v.ext23.founded).sum();
    let tried = s.w.stats.lit_ok + s.w.stats.lit_failed;
    // (No rule lights a hearth: every attempt the world saw was a mind's choice.)
    assert!(founded > 0 && s.w.stats.lit_ok > 0, "founded {founded}, lit {}", s.w.stats.lit_ok);
    assert!(tried <= chose, "the world saw {tried} attempts, minds chose {chose}");
}

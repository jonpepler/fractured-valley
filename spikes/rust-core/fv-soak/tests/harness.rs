//! The harness itself: scenarios round-trip through text, generation is a
//! pure function of the seed, a plain run passes and hashes the same on
//! one thread and on all.
use fv_soak::*;

#[test]
fn text_round_trips() {
    for seed in 0..200 {
        let sc = generate(seed, Profile::SOAK);
        assert_eq!(Scenario::parse(&sc.to_text()).unwrap(), sc, "seed {seed}");
    }
}

#[test]
fn generation_is_deterministic() {
    assert_eq!(generate(7, Profile::SHORT), generate(7, Profile::SHORT));
    assert_ne!(generate(7, Profile::SHORT), generate(8, Profile::SHORT));
}

#[test]
fn a_quiet_box_passes_on_one_thread_and_all() {
    let sc = Scenario::parse("scene ground 16 16 16 3\nstep 5\nwind 800 -300\nstep 5\n").unwrap();
    run_both(&sc, &Opts::default()).unwrap();
}

#[test]
fn bad_float_words_are_found() {
    assert!(bad_float_text("{\"a\":NaN}").is_some());
    assert!(bad_float_text("[1.0, -inf]").is_some());
    assert!(bad_float_text("information, infill, NaNo").is_none());
}

#[test]
fn every_known_failure_names_a_repro_test() {
    let tests = include_str!("repros.rs");
    let list = known();
    for k in &list {
        assert!(tests.contains(&format!("fn {}()", k.test)), "known-failures.tsv names {} but tests/repros.rs has no such test", k.test);
        assert!(!k.contains.is_empty() && k.contains.iter().all(|c| !c.is_empty()), "{}: empty match", k.test);
    }
}

#[test]
fn known_failure_patterns_need_all_pieces_and_honour_not() {
    let k = Known { test: "t".into(), kind: "temp_range".into(), contains: vec!["surface ".into(), "!surface -".into(), "lit: true".into()], owner: "o".into(), repro: "r".into() };
    let list = vec![k];
    let f = |kind: &str, detail: &str| Failure { action: 0, tick: 0, kind: kind.into(), detail: detail.into() };
    assert!(known_match(&f("temp_range", "surface 3289.0 °C, lit: true"), &list).is_some());
    assert!(known_match(&f("temp_range", "surface -50.0 °C, lit: true"), &list).is_none());
    assert!(known_match(&f("temp_range", "surface 3289.0 °C, lit: false"), &list).is_none());
    assert!(known_match(&f("energy_gap", "surface 3289.0 °C, lit: true"), &list).is_none());
}

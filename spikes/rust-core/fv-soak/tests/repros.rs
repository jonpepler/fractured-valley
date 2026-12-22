//! Bugs the soak found, each cut down to its smallest scenario. Each test
//! fails while its bug is there; the owning worker's fix makes it pass.
//! Never loosen, skip or delete one to get green (WO31's rule).
//! Details: fractured-valley-store research/soak-2026-12-22/repros/.

fn play(text: &str) {
    let sc = fv_soak::Scenario::parse(text).unwrap();
    if let Err(f) = fv_soak::run(&sc, &fv_soak::Opts::default()) { panic!("{f:#?}") }
}

/// WO25 (plants): a seedling planted at the box edge has an impossible stem
/// (negative skin energy) within three ticks. Found at 75ac075.
#[test]
fn edge_stem_impossible_after_plant() {
    play("scene ground 8 8 8 231290\nstep 1\nplant hi1 hi34 hazel\nstep 2\n");
}

/// The same bug as WO19 first saw it (an oak at (0, 12)), without the skip.
#[test]
fn edge_oak_impossible_before_any_skip() {
    play("scene ground 24 24 16 1\nstep 7\nplant lo0 lo12 oak\nstep 3\n");
}

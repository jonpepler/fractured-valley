//! A saved village steps as the one it came from, tick for tick (24 Dec, the sandbox's late
//! join): saved mid-day, loaded, then both run on side by side with their state hashes and
//! their saves equal after every tick. The stand-in world (`wild::save`, version 3 and 2, the
//! study recorder off and on, the loader asking for it or not) and the people::sim village
//! (`long::checkpoint`).
//! `cargo test --release --test save_step`
use fv_mind_lab::hashes::place_cap_village;
use fv_mind_lab::wild::save::{load, load_studies, save, save_version};
use fv_mind_lab::wild::sim::{Sim, Spec};

const TICKS: usize = 40;

fn village() -> Sim { Sim::build(&Spec::new(&format!("{}+pcap8", place_cap_village()), 3, 3)) }
/// (An older file version comes only from a run without what came after it: before 6 `herewalk`,
/// before 7 `plants4`.)
fn village_old() -> Sim { Sim::build(&Spec::new(&format!("{}+pcap8+noherewalk+noplants4", place_cap_village()), 3, 3)) }
fn village_6() -> Sim { Sim::build(&Spec::new(&format!("{}+pcap8+noplants4", place_cap_village()), 3, 3)) }

fn side_by_side(a: &mut Sim, b: &mut Sim, threads: usize, what: &str) {
    let order: Vec<usize> = (0..a.folk.len()).collect();
    assert_eq!(a.state_hash(), b.state_hash(), "{what}: hashes at the load");
    for t in 1..=TICKS {
        a.step(threads, &order);
        b.step(threads, &order);
        assert_eq!(a.state_hash(), b.state_hash(), "{what}: hashes {t} ticks after the load");
        // (A loader that asks for the counters records them where the saved run didn't: the
        // files then differ in those measures alone.)
        if t % 10 == 0 && a.studies_on == b.studies_on { assert!(save(a, &[]) == save(b, &[]), "{what}: saves {t} ticks after the load"); }
    }
}

#[test]
fn a_stand_in_village_loaded_mid_day_steps_as_the_saved_one() {
    let order: Vec<usize> = (0..village().folk.len()).collect();
    for (rec, ver, asks, threads) in [(false, 3, false, 1), (true, 3, false, 1), (false, 3, true, 2), (true, 2, false, 2), (false, 2, true, 1), (false, 6, false, 2), (true, 6, true, 1)] {
        let what = format!("recorder {rec}, version {ver}, loader asks {asks}, {threads} threads");
        let mut a = if ver < 6 { village_old() } else if ver < 7 { village_6() } else { village() };
        if rec { a.record_studies(); }
        a.run_days(1, 1);
        for _ in 0..37 { a.step(1, &order); }
        let bytes = save_version(&mut a, &[], ver);
        let mut b = if asks { load_studies(bytes) } else { load(&bytes) }.unwrap_or_else(|e| panic!("{what}: {e}")).sim;
        side_by_side(&mut a, &mut b, threads, &what);
    }
}

#[test]
fn a_people_village_loaded_mid_day_steps_as_the_saved_one() {
    use fv_mind_lab::long::checkpoint::{advance, load, save, RunSpec};
    for (mode, people, seed) in [("s5+once+sight+rh0+cons+free+grow", 12, 2), ("s5+once+sight+rh0+cons+free+grow+settle+stored+judged+seeds", 12, 2)] {
        let spec = RunSpec::new(mode, seed, people, 3);
        let s = spec.setup();
        let mut a = spec.build();
        advance(&mut a, &s, fv_mind_lab::people::scenarios::DAY + 37, 1);
        let bytes = save(&spec, &mut a, &[]);
        let mut b = load(&bytes).unwrap_or_else(|e| panic!("{mode}: {e}")).valley;
        assert_eq!(a.state_hash(), b.state_hash(), "{mode}: hashes at the load");
        for t in 1..=TICKS {
            advance(&mut a, &s, 1, 1);
            advance(&mut b, &s, 1, 2);
            assert_eq!(a.state_hash(), b.state_hash(), "{mode}: hashes {t} ticks after the load");
            if t % 10 == 0 { assert!(save(&spec, &mut a, &[]) == save(&spec, &mut b, &[]), "{mode}: saves {t} ticks after the load"); }
        }
    }
}

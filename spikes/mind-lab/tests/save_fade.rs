//! Bug 84 (WO31, store `wip/wo31/bug84-saved-minds.patch`): with `emptyfade`, each mind's
//! `fade_now` (the tick it last looked for empty food spots) is read early in its next think,
//! before it is set again. It wasn't saved, so a loaded mind took every old note of an empty spot
//! for a fresh one. Version 4 saves it; an older file loads with the mind's last think's tick.
use fv_mind_lab::wild::save::{load, save, save_version};
use fv_mind_lab::wild::sim::{Sim, Spec};

fn village() -> Sim {
    let mut s = Sim::build(&Spec::new("T3-base13t+emptyfade+harmwalk+empty+noherewalk+noplants4", 10, 20));
    s.run_days(12, 1);
    s
}

#[test]
fn a_loaded_mind_knows_when_it_last_looked_for_empty_spots() {
    let mut a = village();
    let now: Vec<u32> = a.folk.iter().map(|v| v.p.m.fade_now).collect();
    assert!(now.iter().any(|&t| t > 0), "the minds have looked");
    // (It is last set each think, at the think's tick.)
    assert!(a.folk.iter().all(|v| v.p.m.fade_now == v.p.m.last_think.unwrap_or(0)), "fade_now is the last think's tick");
    let b = load(&save(&mut a, &[])).expect("loads").sim;
    assert_eq!(b.folk.iter().map(|v| v.p.m.fade_now).collect::<Vec<_>>(), now, "saved and loaded");
    let c = load(&save_version(&mut a, &[], 3)).expect("a version 3 file still loads").sim;
    assert_eq!(c.folk.iter().map(|v| v.p.m.fade_now).collect::<Vec<_>>(), now, "an older file takes the last think's tick");
}

#[test]
fn without_empty_spot_memory_an_older_file_loads_it_as_never_set() {
    let mut a = Sim::build(&Spec::new("T3-base13t+emptyfade+harmwalk+noherewalk+noplants4", 10, 5));
    a.run_days(2, 1);
    assert!(a.folk.iter().all(|v| v.p.m.fade_now == 0), "never set without `empty`");
    let c = load(&save_version(&mut a, &[], 3)).expect("loads").sim;
    assert!(c.folk.iter().all(|v| v.p.m.fade_now == 0));
}

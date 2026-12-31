//! Lead notes qj9i, uxhv (`plants4`): food plant places were made four times sparser after their
//! stock and growth were set, and nothing gave each place more. A fault fix, on in every mode;
//! `noplants4` shows the fault. The year's trials are in the store (`research/mind-lab/runs/yield-check`).
use fv_mind_lab::wild::save::{load, save, save_version};
use fv_mind_lab::wild::sim::{expand_mode, Sim, Spec, GAME_ARM};
use fv_mind_lab::wild::terrain::PLANT_THIN;
use fv_mind_lab::wild::world::What;

fn sim(extra: &str, seed: u64, days: u32) -> Sim { Sim::build(&Spec::new(&expand_mode(&format!("{GAME_ARM}{extra}")), seed, days)) }
/// Every food plant place's (cap, amount), in order.
fn plants(s: &Sim) -> Vec<(i32, i32)> { s.w.places.iter().filter(|q| matches!(q.what, What::Plant(_))).map(|q| (q.cap, q.amount)).collect() }

#[test]
fn each_plant_place_holds_and_grows_four_times_the_set_stock() {
    assert!(sim("", 1, 1).setup.sw.plants4 && !sim("+noplants4", 1, 1).setup.sw.plants4, "on by default");
    let (mut on, mut off) = (sim("", 2, 12), sim("+noplants4", 2, 12));
    let (a, b) = (plants(&on), plants(&off));
    assert_eq!(a.len(), b.len(), "the same places");
    assert!(!a.is_empty());
    for (x, y) in a.iter().zip(&b) { assert_eq!(x.0, y.0 * PLANT_THIN as i32, "cap"); assert_eq!(x.1, y.1 * PLANT_THIN as i32, "opening stock"); }
    // (Ten days in, in spring: what stands in the valley, where most places nobody picks: about four
    // times as much, a little more since people pick a smaller share of it. Seed 2: 1 349 727 against
    // 334 436, 4.04 times.)
    on.run_days(10, 1); off.run_days(10, 1);
    let sum = |v: &[(i32, i32)]| v.iter().map(|x| x.1 as i64).sum::<i64>();
    let (sa, sb) = (sum(&plants(&on)), sum(&plants(&off)));
    assert!(sa * 10 >= sb * 38 && sa * 10 <= sb * 42, "standing stock at day 10: {sa} against {sb}");
}

#[test]
fn plants4_keeps_no_state_and_a_loaded_run_goes_on_the_same() {
    let mut a = sim("", 1, 3);
    a.run_days(1, 1);
    let f = save(&mut a, &[]);
    let mut b = load(&f).expect("loads").sim;
    assert!(b.setup.sw.plants4 && b.w.sw.plants4);
    assert_eq!(a.state_hash(), b.state_hash());
    a.run_days(1, 1); b.run_days(1, 1);
    assert_eq!(a.state_hash(), b.state_hash(), "a day after loading");
}

#[test]
fn a_file_from_before_plants4_loads_without_it_and_goes_on_the_same() {
    let mut a = sim("+noplants4", 1, 3);
    a.run_days(1, 1);
    let old = save_version(&mut a, &[], 6);
    let mut b = load(&old).expect("a version 6 file opens").sim;
    assert!(!b.setup.sw.plants4 && !b.w.sw.plants4, "a version 6 file is a run without plants4");
    assert_eq!(plants(&a), plants(&b), "its places keep the stock they were saved with");
    a.run_days(1, 1); b.run_days(1, 1);
    assert_eq!(a.state_hash(), b.state_hash(), "a day after loading");
}

#[test]
#[should_panic(expected = "without plants4")]
fn a_run_with_plants4_is_not_written_as_an_older_version() {
    let mut a = sim("", 1, 1);
    let _ = save_version(&mut a, &[], 6);
}

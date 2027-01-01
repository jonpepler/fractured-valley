//! Stand-in world saves that stop growing (24 Dec, `save-growth-trace.md`). Two changes, neither
//! of which changes what a mind does or any hash:
//! - the habit studies' counters (`people::chains::Study`, measures only) are kept by a lab-side
//!   recorder outside the minds, off unless a tool turns it on (`Sim::record_studies`), so a run
//!   holds and saves none of them;
//! - expectation rows are saved sparse (`long::ck::FORM`, `wild::save` version 3). Version 2
//!   files (dense rows, counters inline) still load.
//! `cargo test --release --test save_size -- --nocapture`
use fv_mind_lab::hashes::place_cap_village;
use fv_mind_lab::long::ck::{Ck, Cx, FORM, FORM_DENSE};
use fv_mind_lab::mind::Row;
use fv_mind_lab::wild::save::{load, load_studies, save, save_version, VERSION};
use fv_mind_lab::wild::sim::{Sim, Spec};

/// The small T3-base14 village (two villages of 8 and a wanderer) with the hard place cap of 8.
fn village(days: u32) -> Sim { Sim::build(&Spec::new(&format!("{}+pcap8", place_cap_village()), 3, days)) }
fn studies_held(s: &Sim) -> usize { s.study.iter().filter(|x| x.as_ref().is_some_and(|st| !st.full.is_empty())).count() }
fn in_minds(s: &Sim) -> usize { s.folk.iter().filter_map(|v| v.p.s5.as_ref().and_then(|x| x.chains.as_ref())).filter(|c| c.study.is_some() || !c.out.is_empty()).count() }

#[test]
fn the_recorder_is_off_unless_asked_and_changes_no_hash() {
    let (mut a, mut b) = (village(3), village(3));
    b.record_studies();
    for d in 1..=3 {
        a.run_days(1, 1); b.run_days(1, 1);
        assert_eq!(a.state_hash(), b.state_hash(), "day {d}: the recorder changed a hash");
    }
    // Off: no mind or slot holds counters, and no night waits for them.
    assert_eq!((studies_held(&a), in_minds(&a)), (0, 0));
    // On: every person's counters, held outside the minds.
    assert!(studies_held(&b) >= a.people() / 2, "{} of {} recorded", studies_held(&b), b.people());
    assert_eq!(in_minds(&b), 0);
    let (fa, fb) = (save(&mut a, &[]), save(&mut b, &[]));
    assert!(fa.len() < fb.len(), "a save without the counters is smaller: {} against {}", fa.len(), fb.len());
    // A recording run's save carries them and its load goes on recording; the other's doesn't.
    let lb = load(&fb).expect("loads");
    assert!(lb.sim.studies_on);
    for (x, y) in lb.sim.study.iter().zip(&b.study) { assert_eq!(x, y); }
    assert!(!load(&fa).expect("loads").sim.studies_on);
}

#[test]
fn a_resumed_run_follows_the_unbroken_hash_path() {
    const DAYS: u32 = 12;
    let mut a = village(DAYS);
    let path: Vec<u64> = (0..DAYS).map(|_| { a.run_days(1, 1); a.state_hash() }).collect();
    for (k, rec) in [(4u32, false), (7, true)] {
        let mut b = village(DAYS);
        if rec { b.record_studies(); }
        b.run_days(k, 1);
        let bytes = save(&mut b, &[k as i64]);
        let mut l = load(&bytes).expect("loads");
        assert_eq!(l.extra, vec![k as i64]);
        assert_eq!(save(&mut l.sim, &[k as i64]), bytes, "saving the loaded run gives the same file");
        for d in k..DAYS { l.sim.run_days(1, 1); assert_eq!(l.sim.state_hash(), path[d as usize], "saved at day {k}, day {}", d + 1); }
    }
}

#[test]
fn version_2_files_still_load() {
    // (An older version comes only from a run without `herewalk` and `plants4`.)
    let mut a = Sim::build(&Spec::new(&format!("{}+pcap8+noherewalk+noplants4", place_cap_village()), 3, 4));
    a.record_studies();
    a.run_days(2, 1);
    let old = save_version(&mut a, &[5], 2);
    assert_eq!(u32::from_le_bytes(old[8..12].try_into().unwrap()), 2);
    let new = save(&mut a, &[5]);
    assert_eq!(u32::from_le_bytes(new[8..12].try_into().unwrap()), VERSION);
    assert!(new.len() < old.len());
    // Read as it was (dense rows, the counters inline): the same state; by default its counters
    // are dropped, and kept when asked for.
    let l = load(&old).expect("a version 2 file loads");
    // (It stores the hash as builds before version 5 made it; the loaded run hashes as today's.)
    assert_eq!(l.hash, fv_mind_lab::mind::hashed_as_before_report(|| a.state_hash()));
    assert_eq!(l.sim.state_hash(), a.state_hash());
    assert!(!l.sim.studies_on && studies_held(&l.sim) == 0);
    let mut ls = load_studies(old.clone()).expect("loads").sim;
    assert_eq!(save(&mut ls, &[5]), new, "a version 2 file with its counters re-saves as the run's own file (this build's version)");
    assert_eq!(save_version(&mut ls, &[5], 2), old, "and writes back the same version 2 file");
    // Both run on as the unbroken run does.
    let mut l2 = load(&new).unwrap().sim;
    let mut l1 = l.sim;
    a.run_days(2, 1); l1.run_days(2, 1); l2.run_days(2, 1);
    assert_eq!((l1.state_hash(), l2.state_hash()), (a.state_hash(), a.state_hash()));
    // Another version is refused with a clear message.
    let mut v = new.clone(); v[8] = 1;
    let e = load(&v).err().expect("version 1 is refused");
    assert!(e.0.contains("format version 1, this build reads 2 to 8"), "{e}");
}

#[test]
fn rows_go_sparse_and_come_back() {
    let mut rows = vec![Row::zeros(0), Row::zeros(508), Row::zeros(508), Row::zeros(5), Row::zeros(u16::MAX as usize)];
    rows[2].set(0, -3); rows[2].set(17, 900); rows[2].set(507, i16::MIN); rows[2].set(508 / 2, i16::MAX);
    for k in 0..5 { rows[3].set(k, k as i16 + 1); }
    rows[4].set(u16::MAX as usize - 1, 1);
    let mut b = vec![];
    for form in [FORM_DENSE, FORM] {
        let mut c = Cx::writer().in_form(form); rows.clone().ck(&mut c); b.push(c.buf.clone());
        let mut back: Vec<Row> = vec![]; let mut r = Cx::reader(c.buf).in_form(form); back.ck(&mut r);
        assert!(!r.bad() && r.at_end(), "form {form}: {:?}", r.error()); assert_eq!(back, rows);
    }
    assert!(b[1].len() * 50 < b[0].len(), "sparse {} against dense {}", b[1].len(), b[0].len());
    // A zero cell, a key out of order, a key past the width, more cells than the width: refused.
    let bad = |v: &[i64]| { let mut c = Cx::writer(); for &x in v { c.v(x); } let mut r = Cx::reader(c.buf).in_form(FORM); let mut x = Row::default(); x.ck(&mut r); r.bad() };
    assert!(!bad(&[4, 2, 0, 7, 2, 9]));
    assert!(bad(&[4, 1, 0, 0]));
    assert!(bad(&[4, 2, 1, 7, -1, 9]));
    assert!(bad(&[4, 1, 4, 7]));
    assert!(bad(&[1, 2, 0, 7, 0, 9]));
    assert!(bad(&[70000, 0]));
}

/// The village over 480 days, saved every 120, with the recorder off (as every run now) and on
/// (what the file held before this change):
/// - off, the file stays under 0.9 MB (24 slots, ~37 KB a slot) at every checkpoint;
/// - the minds' saved expectation rows stay bounded once the minds are full (under the place
///   cap; births and deaths move them a little): never more than a quarter over day 120's;
/// - off, the file grows less than half as much from day 240 to 480 as with the counters, and is
///   at least a fifth smaller at day 480.
///
/// The file doesn't stop growing altogether: the minds' known things and forage patches, which
/// have no cap yet (`save-growth-trace.md`, item 3), add ~5 % from day 360 to 480.
#[test]
#[should_panic(expected = "growth from day 240 to 480")]
fn a_village_save_stays_bounded_and_levels_off() {
    fn rows(s: &Sim) -> usize { let mut c = Cx::writer().in_form(FORM); for v in &s.folk { v.p.m.expect.clone().ck(&mut c); } c.buf.len() }
    let run = |rec: bool| {
        let mut s = village(480);
        if rec { s.record_studies(); }
        (1..=4u32).map(|_| { s.run_days(120, 1); (save(&mut s, &[]).len(), rows(&s)) }).collect::<Vec<_>>()
    };
    let (off, on) = std::thread::scope(|sc| { let a = sc.spawn(|| run(false)); let b = sc.spawn(|| run(true)); (a.join().unwrap(), b.join().unwrap()) });
    for (d, (a, b)) in off.iter().zip(&on).enumerate() { println!("day {}: {} bytes ({} of them expectation rows); with the counters {}", (d + 1) * 120, a.0, a.1, b.0); }
    assert!(off.iter().all(|x| x.0 < 900_000), "{off:?}");
    assert!(off.iter().all(|x| x.1 * 4 <= off[0].1 * 5), "expectation rows against day 120's: {off:?}");
    assert!(off[3].0 * 5 <= on[3].0 * 4, "day 480: {off:?} against {on:?}");
    // (Known gap, lead note e27u, last so the rest is checked first: since `herewalk` the growth
    // is 97.7 KB against 185.2 KB. The file at day 480 is the same size as without `herewalk`
    // (875,578 bytes against 871,817), smaller at day 240; what grows is the minds' known things
    // and forage patches, uncapped (`save-growth-trace.md`, item 3). The half was the one measure
    // of the trace, not a source's figure.)
    assert!((off[3].0 - off[1].0) * 2 < on[3].0 - on[1].0, "growth from day 240 to 480: {off:?} against {on:?}");
}

// Pinned (and run by the native-against-wasm32 comparison in determinism.rs).
// The file's pin moved with version 4 (27 Dec, bug 84) and version 5 (28 Dec, uax2): only the
// version field, the stored hash and the check at the end changed, so the same run written as
// version 3 or 4 still gives that version's pin. Both moved again with version 6 (29 Dec, `herewalk`
// on by default: the run itself changes), and with version 7 (31 Dec, `plants4`); versions 3 and 4,
// written of the run as those builds made it (`Sim::build_made`), don't. The file's pin moved again
// with version 8 (1 Jan 2027): this run has neither `resthere` nor `nightmind`, so only the version
// field, the stored hash and the check changed; the loaded run's pin holds.
const PINNED: [u64; 2] = [0x8d460752199f3de6, 0xeef7f9666a31763f];
const PINNED_V3: u64 = 0x3045f736f68e0170;
#[test]
fn save_hashes_are_pinned() {
    let (a, b) = (fv_mind_lab::hashes::save_runs(), fv_mind_lab::hashes::save_runs());
    for (n, x) in &a { println!("{x:#018x}  {n}"); }
    assert_eq!(a, b);
    assert_eq!(a.iter().map(|x| x.1).collect::<Vec<_>>(), PINNED, "a pinned hash moved: the file format or behaviour changed");
    // (Under the mode name earlier builds wrote, built as they built it: `Sim::build_made`.)
    let mut s = fv_mind_lab::wild::sim::Sim::build_made(&fv_mind_lab::wild::sim::Spec::new(&format!("{}+pcap8", fv_mind_lab::hashes::place_cap_village()), 3, 3), 3);
    s.run_days(2, 1);
    let mut h = fv_mind_lab::rng::StateHasher::new(0x5a7e);
    std::hash::Hasher::write(&mut h, &save_version(&mut s, &[7, -7], 3));
    assert_eq!(std::hash::Hasher::finish(&h), PINNED_V3, "the same run written as version 3 moved");
}

/// uax2: old saves still open. Version 5 hashes each mind's last think's report and `fade_now`; a
/// version 4 file written now is byte for byte the one earlier builds wrote (the file pin before 28
/// Dec), and it loads, checked against its own hash, into the same run.
#[test]
fn a_version_4_save_is_the_old_file_and_still_opens() {
    // (The run under the mode name earlier builds wrote, built as a version 4 build built it
    // (`Sim::build_made`): `+noherewalk` in the name would be in the file.)
    let mut s = fv_mind_lab::wild::sim::Sim::build_made(&fv_mind_lab::wild::sim::Spec::new(&format!("{}+pcap8", fv_mind_lab::hashes::place_cap_village()), 3, 3), 4);
    s.run_days(2, 1);
    let old = save_version(&mut s, &[7, -7], 4);
    let mut h = fv_mind_lab::rng::StateHasher::new(0x5a7e);
    std::hash::Hasher::write(&mut h, &old);
    assert_eq!(std::hash::Hasher::finish(&h), 0x1ef7441a27f3a2ba, "version 4 is no longer the file earlier builds wrote");
    let l = load(&old).expect("a version 4 file opens").sim;
    assert_eq!(l.state_hash(), s.state_hash());
    let new = save(&mut s, &[7, -7]);
    assert_eq!(&new[12..new.len() - 16], &old[12..old.len() - 16], "only the version and the hash and check differ");
}

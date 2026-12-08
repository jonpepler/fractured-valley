//! The stand-in world (`wild`): its interface boundary, determinism (threads, orders), exact
//! resume from a checkpoint, damaged checkpoints refused, the body's books, the two schedules,
//! the harness in fresh processes, and its pin.

use fv_mind_lab::wild::save::{load, save};
use fv_mind_lab::wild::sim::{Sim, Spec, FIXES4, FIXES5, FIXES6, FIXES7, NOTE3, R, R_PARTS};
use fv_mind_lab::wild::world::Cause;
use fv_mind_lab::wild::world::TICK;

/// A small world: two villages of 8 and a wanderer, the current minds, chores.
const MODE: &str = "once+sight+rh0+cons+free+grow+chores+small+v2+p8+w1";
fn small(mode: &str) -> Sim { Sim::build(&Spec::new(mode, 3, 2)) }
fn ticks(s: &mut Sim, n: usize, threads: usize, order: &[usize]) { for _ in 0..n { s.step(threads, order); } }
/// Note 03's mode R, note 04's R2 and note 05's R3, each of the last two in both schedules, in
/// the small world.
fn r_modes() -> [String; 5] { [format!("{MODE}+{R_PARTS}"), format!("{MODE}+{R_PARTS}+{FIXES4}"), format!("{MODE}+{R_PARTS}+{FIXES4}+arousal2"),
    format!("{MODE}+{R_PARTS}+{FIXES4}+{FIXES5}+arousal2"), format!("{MODE}+{R_PARTS}+{FIXES4}+{FIXES5}")] }
/// Note 06's R4 in the small world, both schedules: 24 person slots, and births by a daily chance
/// of 1 in 2 (`bfast`) so a day sees some.
fn r4_modes() -> [String; 2] { [format!("{MODE}+{R_PARTS}+{FIXES4}+{FIXES5}+arousal2+{FIXES6}+cap24+bfast"), format!("{MODE}+{R_PARTS}+{FIXES4}+{FIXES5}+{FIXES6}+cap24+bfast")] }
/// Note 07's R5 in the small world, both schedules, as R4's.
fn r5_modes() -> [String; 2] { [format!("{MODE}+{R_PARTS}+{FIXES4}+{FIXES5}+arousal2+{FIXES6}+{FIXES7}+cap24+bfast"), format!("{MODE}+{R_PARTS}+{FIXES4}+{FIXES5}+{FIXES6}+{FIXES7}+cap24+bfast")] }

#[test]
fn r5_is_r4_and_its_parts() {
    assert_eq!(fv_mind_lab::wild::sim::r5(), format!("{}+{FIXES7}", fv_mind_lab::wild::sim::r4()));
    let s = fv_mind_lab::wild::sim::Setup::of(&fv_mind_lab::wild::sim::r5());
    assert!(s.sw.wind2 && s.sw.snow && s.sw.soak2 && s.sw.hearth2 && s.sw.store2 && s.sw.kin2 && s.sw.lethal2 && s.sw.wstats);
    assert!(s.bridge.soak2 && s.bridge.hearth2 && s.bridge.store2 && s.bridge.wake2 && s.uses7());
    assert_eq!(fv_mind_lab::wild::bridge::NUT_LOAD_KJ, fv_mind_lab::wild::world::NUT_LOAD, "the storers' load is the world's");
    let s = fv_mind_lab::wild::sim::Setup::of(&fv_mind_lab::wild::sim::r4());
    assert!(!s.sw.wind2 && !s.sw.snow && !s.sw.soak2 && !s.sw.hearth2 && !s.sw.store2 && !s.sw.kin2 && !s.sw.lethal2 && !s.sw.wstats && !s.uses7());
    assert!(!s.bridge.soak2 && !s.bridge.hearth2 && !s.bridge.store2 && !s.bridge.wake2);
}

#[test]
fn wind_stays_near_its_season_and_snow_falls() {
    // Note 07 (`wind2`, `snow`): a year of the region's weather alone. The old wind drifted to its
    // cap (16 m/s); the new one keeps near 3–6 m/s, more in winter, with gales now and then.
    use fv_mind_lab::wild::world::{Switches, World, DAY_S};
    let mut w = World::build(1, Switches { wind2: true, snow: true, wstats: true, fire: false, ..Switches::default() }, (300, 240));
    for _ in 0..365 * DAY_S / TICK { w.step(&mut [], &mut |_, _| None); }
    let x = &w.ext4;
    let n: u32 = x.wind_hist.iter().sum();
    let mean = x.wind_hist.iter().enumerate().map(|(k, &c)| (k as u64 * 10 + 5) * c as u64).sum::<u64>() / n as u64;
    assert!((30..=70).contains(&mean), "a mean region wind of {mean} dm/s");
    assert!(x.gale_h < 24 * 20, "{} gale hours", x.gale_h);
    assert!(x.wind_hist[16..].iter().sum::<u32>() < n / 50, "rarely at the old cap");
    assert!(x.snow_h > 0 && x.rain_h > x.snow_h, "snow in winter ({}), rain more often ({})", x.snow_h, x.rain_h);
}

#[test]
fn r4_is_r3_and_its_parts() {
    assert_eq!(fv_mind_lab::wild::sim::r4(), format!("{}+{FIXES6}+cap220", fv_mind_lab::wild::sim::r3()));
    let s = fv_mind_lab::wild::sim::Setup::of(&fv_mind_lab::wild::sim::r4());
    assert!(s.sw.births && s.sw.winter && s.sw.lethal && s.rest3 && s.bridge.winter && s.bridge.lethal && s.cap == 220 && !s.sw.bfast);
    let s = fv_mind_lab::wild::sim::Setup::of(&fv_mind_lab::wild::sim::r3());
    assert!(!s.sw.births && !s.sw.winter && !s.sw.lethal && !s.rest3 && !s.bridge.winter && !s.bridge.lethal && s.cap == 0);
}

#[test]
fn r3_is_r2_and_its_parts() {
    assert_eq!(fv_mind_lab::wild::sim::r3(), format!("{R}+{FIXES4}+{FIXES5}+arousal2"));
    // Each new part is off by default and turns on what it names.
    let s = fv_mind_lab::wild::sim::Setup::of(&fv_mind_lab::wild::sim::r3());
    assert!(s.judge && s.dark && s.rest2 && s.fedsplit && s.bridge.hunters2 && s.bridge.seeing && s.bridge.arousal2);
    let s = fv_mind_lab::wild::sim::Setup::of(&format!("{R}+{FIXES4}"));
    assert!(!s.judge && !s.dark && !s.rest2 && !s.fedsplit && !s.bridge.hunters2 && !s.bridge.seeing);
}

#[test]
fn r_is_its_parts() { assert!(R.ends_with(R_PARTS) && R.starts_with("once+sight+rh0+cons+free+grow+chores+")); }

#[test]
fn minds_read_only_the_interface() {
    // The mind side names no world module: only `sense` (and the people layer it feeds).
    let src = include_str!("../src/wild/bridge.rs");
    for bad in ["super::world", "super::terrain", "super::feed", "super::sim", "wild::world", "wild::terrain", "World as Truth"] {
        assert!(!src.contains(bad), "the bridge reads {bad}");
    }
    // Handles can't be read from outside the crate's interface (a private field).
    let s = include_str!("../src/wild/sense.rs");
    assert!(s.contains("pub struct Handle(pub(crate) u64)"));
}

#[test]
fn the_same_on_any_threads_and_orders() {
    let n = small(MODE).people();
    let id: Vec<usize> = (0..n).collect();
    let rev: Vec<usize> = (0..n).rev().collect();
    let mut shuf = id.clone();
    for k in 0..n { let j = (fv_mind_lab::rng::hash(9, k as u64, 0, 0x5) % n as u64) as usize; shuf.swap(k, j); }
    let run = |threads: usize, order: &[usize]| { let mut s = small(MODE); ticks(&mut s, 150, threads, order); s.state_hash() };
    let h = run(1, &id);
    for t in [1, 2, 4, 8] { for o in [&id, &rev, &shuf] { assert_eq!(run(t, o), h, "{t} threads"); } }
    // And the event-driven schedule.
    let ev = format!("{MODE}+events");
    let run_e = |threads: usize, order: &[usize]| { let mut s = small(&ev); ticks(&mut s, 150, threads, order); s.state_hash() };
    let he = run_e(1, &id);
    assert_eq!(run_e(4, &shuf), he);
    assert_ne!(he, h);
    // Note 03's mode, coarse and with the arousal schedule.
    let mut ms = vec![format!("{MODE}+{NOTE3}"), format!("{MODE}+{NOTE3}+arousal")];
    ms.extend(r_modes());
    ms.extend(r4_modes());
    ms.extend(r5_modes());
    for m in ms {
        let run_n = |threads: usize, order: &[usize]| { let mut s = small(&m); ticks(&mut s, 150, threads, order); s.state_hash() };
        let hn = run_n(1, &id);
        for t in [2, 8] { for o in [&rev, &shuf] { assert_eq!(run_n(t, o), hn, "{m}: {t} threads"); } }
    }
}

#[test]
fn resumed_equals_unbroken_and_damage_is_refused() {
    let id: Vec<usize> = (0..small(MODE).people()).collect();
    let mut modes = vec![MODE.to_string(), format!("{MODE}+events"), format!("{MODE}+{NOTE3}"), format!("{MODE}+{NOTE3}+arousal")];
    modes.extend(r_modes());
    modes.extend(r4_modes());
    modes.extend(r5_modes());
    for mode in modes {
        let mut a = small(&mode);
        ticks(&mut a, 400, 1, &id);
        let mut b = small(&mode);
        ticks(&mut b, 180, 1, &id);
        let bytes = save(&mut b, &[7, 8]);
        let mut l = load(&bytes).expect("loads");
        assert_eq!(l.extra, vec![7, 8]);
        // Saving a loaded run gives the same file.
        assert_eq!(save(&mut l.sim, &[7, 8]), bytes);
        ticks(&mut l.sim, 220, 4, &id);
        assert_eq!(l.sim.state_hash(), a.state_hash(), "{mode}: resumed against unbroken");
        println!("{mode}: checkpoint {} bytes for {} people ({} a person)", bytes.len(), id.len(), bytes.len() / id.len());
        if mode != MODE { continue; }
        // Damage.
        let refused = |b: &[u8]| load(b).is_err();
        for cut in [0, 10, 36, bytes.len() / 3, bytes.len() / 2, bytes.len() - 1] { assert!(refused(&bytes[..cut]), "cut at {cut}"); }
        let mut pad = bytes.clone(); pad.push(0); assert!(refused(&pad));
        for at in [0, 9, 13, 40, bytes.len() / 2, bytes.len() - 12, bytes.len() - 3] { let mut f = bytes.clone(); f[at] ^= 4; assert!(refused(&f), "bit at {at}"); }
        let mut v = bytes.clone(); v[8] = 9; assert!(refused(&v));
        // A value changed with the check redone: the state doesn't read, or its hash isn't the stored one.
        for at in [60, bytes.len() / 3, bytes.len() * 2 / 3] {
            let mut f = bytes.clone(); f[at] = f[at].wrapping_add(1);
            let end = f.len() - 8;
            let mut h = fv_mind_lab::rng::mix(0x3a1d_c4ec_0b17_f11e ^ end as u64);
            for ch in f[..end].chunks(8) { let mut w = [0u8; 8]; w[..ch.len()].copy_from_slice(ch); h = fv_mind_lab::rng::mix(h ^ u64::from_le_bytes(w)); }
            f[end..].copy_from_slice(&h.to_le_bytes());
            assert!(refused(&f), "value at {at}");
        }
    }
}

#[test]
fn books_balance_and_the_world_moves() {
    let mut s = small(MODE);
    s.run_days(2, 2);
    let (e, w) = s.w.gaps();
    assert_eq!((e, w), (0, 0), "energy and water books");
    assert!(s.w.bodies.iter().all(|b| b.core > 20_000 && b.dry >= 0));
    let m = &s.meas;
    assert!(m.drinks.iter().sum::<u32>() > 0 && m.bites.iter().sum::<u32>() > 0, "people drink and eat");
    assert_eq!(s.w.t % TICK, 6 * 3600 % TICK);
    // Note 03's mode: the energy and water books, the carried water and the larders.
    let mut s = small(&format!("{MODE}+{NOTE3}"));
    s.run_days(2, 2);
    assert_eq!(s.w.gaps(), (0, 0), "note 03: energy and water books");
    assert_eq!(s.w.carried_gaps(), (0, 0), "note 03: carried water");
    assert_eq!(s.w.larder_gap(), 0, "note 03: larders");
    // Note 04's R2 (meat carried home, a larder that spoils): every book, in both schedules.
    for m in r_modes() {
        let mut s = small(&m);
        s.run_days(2, 2);
        assert_eq!(s.w.gaps(), (0, 0), "{m}: energy and water books");
        assert_eq!(s.w.carried_gaps(), (0, 0), "{m}: carried water");
        assert_eq!(s.w.larder_gap(), 0, "{m}: larders");
        assert_eq!(s.w.meat_gap(), 0, "{m}: carried meat");
    }
    // Note 06's R4: those, the nuts carried and what carers gave.
    for m in r4_modes().into_iter().chain(r5_modes()) {
        let mut s = small(&m);
        s.run_days(2, 2);
        assert!(!s.w.ext3.births.is_empty(), "{m}: births");
        assert_eq!(s.w.gaps(), (0, 0), "{m}: energy and water books");
        assert_eq!(s.w.carried_gaps(), (0, 0), "{m}: carried water");
        assert_eq!(s.w.larder_gap(), 0, "{m}: larders");
        assert_eq!(s.w.meat_gap(), 0, "{m}: carried meat");
        assert_eq!(s.w.nut_gap(), 0, "{m}: carried nuts");
        assert_eq!(s.w.birth_gap(), (0, 0), "{m}: what carers gave");
    }
}

#[test]
fn births_take_free_slots_and_resume_exactly() {
    // R4 with no spare slots: two founders die at once and one is due to die of old age, so
    // births must reuse dead people's slots. A run saved after births resumes exactly.
    // (And R5, whose `kin2` also clears others' expectations of the slot's last owner.)
    for mode in [format!("{MODE}+{R_PARTS}+{FIXES4}+{FIXES5}+arousal2+{FIXES6}+bfast"), format!("{MODE}+{R_PARTS}+{FIXES4}+{FIXES5}+arousal2+{FIXES6}+{FIXES7}+bfast")] {
    let id: Vec<usize> = (0..small(&mode).people()).collect();
    let start = |s: &mut Sim| {
        for i in [2, 5] { s.w.bodies[i].alive = false; s.w.bodies[i].died = Some((0, Cause::Cold)); }
        let a = s.w.age(7); s.w.ext3.life[7] = a;
    };
    let mut a = small(&mode); start(&mut a);
    let old_faces: Vec<u32> = [2, 5, 7].iter().map(|&i| a.w.bodies[i].face).collect();
    ticks(&mut a, 700, 1, &id);
    let x = &a.w.ext3;
    if mode.contains("kin2") {
        // Nobody alive still holds a sighting of a body whose slot a newborn took.
        let reused: Vec<u32> = [2usize, 5, 7].iter().zip(&old_faces).filter(|(i, _)| x.births.iter().any(|b| b.slot as usize == **i)).map(|(_, &f)| f).collect();
        assert!(!reused.is_empty());
        for (i, v) in a.folk.iter().enumerate() { if a.w.bodies[i].alive { assert!(!v.mental.known.iter().any(|k| reused.contains(&k.look.face) && k.look.face != 0), "{i} still knows a dead body"); } }
    }
    assert!(x.deaths.iter().any(|d| d.slot == 7 && d.cause == Cause::Old.ix() as u8), "old age");
    assert!(x.births.iter().any(|b| [2, 5, 7].contains(&b.slot)), "a birth took a dead person's slot: {:?}", x.births);
    assert!(x.births.iter().all(|b| b.gap_links == 0), "a child starts with its mother's general beliefs");
    assert_eq!(a.w.gaps(), (0, 0));
    assert_eq!(a.w.birth_gap(), (0, 0));
    let mut b = small(&mode); start(&mut b);
    ticks(&mut b, 400, 1, &id);
    assert!(!b.w.ext3.births.is_empty(), "births before the save");
    let bytes = save(&mut b, &[]);
    let mut l = load(&bytes).expect("loads");
    assert_eq!(save(&mut l.sim, &[]), bytes);
    ticks(&mut l.sim, 300, 2, &id);
    assert_eq!(l.sim.state_hash(), a.state_hash(), "{mode}: resumed against unbroken");
    }
}

#[test]
fn harness_resumes_in_a_fresh_process() {
    let exe = env!("CARGO_BIN_EXE_long_run");
    let dir = std::env::temp_dir().join(format!("fv-wild-harness-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let d = dir.to_str().unwrap();
    let out = |args: &[&str]| { let o = std::process::Command::new(exe).args(args).output().unwrap(); assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr)); String::from_utf8_lossy(&o.stdout).to_string() };
    let unbroken = out(&["--world", "wild", "--dir", &format!("{d}/a"), "--mode", MODE, "--seed", "3", "--days", "3", "--every", "1"]);
    out(&["--world", "wild", "--dir", &format!("{d}/b"), "--mode", MODE, "--seed", "3", "--days", "3", "--every", "1", "--stop-at", "1"]);
    let resumed = out(&["--dir", &format!("{d}/b"), "--every", "1"]);
    let h = |s: &str| s.split_whitespace().skip_while(|w| *w != "hash").nth(1).unwrap().to_string();
    assert_eq!(h(&unbroken), h(&resumed));
    assert!(resumed.contains("resumed_from Some(1)"), "{resumed}");
    let status = std::fs::read_to_string(format!("{d}/b/status.json")).unwrap();
    assert!(status.contains("\"world\": \"wild\"") && status.contains("\"done\": true"));
    // Damage the newest checkpoint: it is refused and named, and the next older one is used.
    let ck = format!("{d}/b/ck-000003.bin");
    let mut b = std::fs::read(&ck).unwrap(); let k = b.len() / 2; b[k] ^= 1; std::fs::write(&ck, &b).unwrap();
    let again = out(&["--dir", &format!("{d}/b"), "--every", "1"]);
    assert!(again.contains("resumed_from Some(2)"), "{again}");
    assert_eq!(h(&again), h(&unbroken));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn pinned() {
    let p = fv_mind_lab::hashes::wild_runs();
    for (name, h) in &p { println!("{h:#018x}  {name}"); }
    assert_eq!(p[0].1, PIN_COARSE, "coarse pin");
    assert_eq!(p[1].1, PIN_EVENTS, "events pin");
    assert_eq!(p[2].1, PIN_NOTE3, "note 03 pin");
    assert_eq!(p[3].1, PIN_NOTE3_AROUSAL, "note 03 arousal pin");
    assert_eq!(p[4].1, PIN_R2, "note 04 R2 pin");
    assert_eq!(p[5].1, PIN_R2_AROUSAL, "note 04 R2 arousal pin");
    assert_eq!(p[6].1, PIN_R3, "note 05 R3 pin (the arousal schedule)");
    assert_eq!(p[7].1, PIN_R3_COARSE, "note 05 R3 coarse pin");
    // Each new mind part and the measure split move the hash on their own (hashed when on).
    // (`hunters2`, like note 04's bridge parts, changes only what hunters do, which the state holds.)
    let run = |m: &str| { let mut s = small(m); ticks(&mut s, 120, 1, &(0..small(m).people()).collect::<Vec<_>>()); s.state_hash() };
    let r2 = format!("{MODE}+{R_PARTS}+{FIXES4}+arousal2");
    let base = run(&r2);
    for part in FIXES5.split('+').filter(|p| *p != "hunters2") { assert_ne!(run(&format!("{r2}+{part}")), base, "{part} is hashed when on"); }
    // Note 06's parts too (on R3).
    let r3 = format!("{r2}+{FIXES5}");
    let base = run(&r3);
    for part in FIXES6.split('+').chain(["births+cap24", "births+bfast"]) { assert_ne!(run(&format!("{r3}+{part}")), base, "{part} is hashed when on"); }
    assert_eq!(p[8].1, PIN_R4, "note 06 R4 pin (the arousal schedule)");
    assert_eq!(p[9].1, PIN_R4_COARSE, "note 06 R4 coarse pin");
    // Note 07's parts (on R4), each hashed when on.
    let r4 = format!("{r3}+{FIXES6}+cap24+bfast");
    let base = run(&r4);
    for part in FIXES7.split('+') { assert_ne!(run(&format!("{r4}+{part}")), base, "{part} is hashed when on"); }
    assert_eq!(p[10].1, PIN_R5, "note 07 R5 pin (the arousal schedule)");
    assert_eq!(p[11].1, PIN_R5_COARSE, "note 07 R5 coarse pin");
}
const PIN_R5: u64 = 0x5df2d816f7b89c49;
const PIN_R5_COARSE: u64 = 0x1b2c752347880012;
const PIN_R4: u64 = 0x37f9779eaa6067e2;
const PIN_R4_COARSE: u64 = 0x3e42cde379eff5d2;
const PIN_R3: u64 = 0x5036cad8d469c7aa;
const PIN_R3_COARSE: u64 = 0x026c3c1b1044db1e;
const PIN_R2: u64 = 0x2a5e45ee7be89979;
const PIN_R2_AROUSAL: u64 = 0x22631923d2edb799;
const PIN_NOTE3: u64 = 0x54aee23c232fa4f6;
const PIN_NOTE3_AROUSAL: u64 = 0xf979ea02cfe3c6c2;
const PIN_COARSE: u64 = 0xaddfbf361d31b98e;
const PIN_EVENTS: u64 = 0x19199179d2e338bd;

#[test]
fn a_walk_finds_its_way_round_a_lake() {
    // Note 07 (`lakes2`): from land on one side of a lake to land on the other, the way found
    // never steps on lake, and each step is to a neighbouring patch.
    use fv_mind_lab::wild::world::{land_path, Switches, World};
    let w = World::build(3, Switches { lakes: true, ..Switches::default() }, (300, 240));
    let tr = &w.terrain;
    let mut tried = 0;
    for y in 5..tr.h - 5 { for x in 8..tr.w - 8 {
        if tr.water[tr.idx(x, y)] != 2 || tr.water[tr.idx(x - 6, y)] == 2 || tr.water[tr.idx(x + 6, y)] == 2 { continue; }
        let (a, b) = (tr.idx(x - 6, y), tr.idx(x + 6, y));
        let Some(p) = land_path(tr, a, b) else { continue };
        tried += 1;
        assert_eq!(*p.last().unwrap() as usize, b);
        let mut at = a as i32;
        for &q in &p {
            assert!(tr.water[q as usize] != 2, "the way steps on lake");
            let (dx, dy) = ((q as i32 % tr.w) - (at % tr.w), (q as i32 / tr.w) - (at / tr.w));
            assert!(dx.abs() <= 1 && dy.abs() <= 1, "one patch at a time");
            at = q as i32;
        }
        if tried >= 5 { return; }
    } }
    assert!(tried > 0, "no lake to walk round in this world");
}

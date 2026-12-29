//! A rot save's parameters within what the engine sets (the v4 review,
//! 25 Dec; WO22's ranges): a C:N of 0 (a divide by zero), a step's share of
//! a pool or flesh's step near zero (a day's skip in 1 ms steps), or a day
//! past its end (`advance` never turns it over), refused, saying why. What
//! the defaults hold reads, steps 30 ticks and skips a day.

use fv_core::cell::Cell;
use fv_core::checkpoint;
use fv_core::rad::Sky;
use fv_core::sim::Sim;
use fv_core::substance::{LEAVES, SOIL, WOOD};
use fv_core::units::celsius;
use fv_core::world::World;
use fv_rot::{save, subs, Rot};

fn msg(p: &(dyn std::any::Any + Send)) -> String { p.downcast_ref::<String>().cloned().or_else(|| p.downcast_ref::<&str>().map(|s| s.to_string())).unwrap_or_else(|| "?".into()) }

/// A body of flesh on soil, three ticks into rotting, `tweak`ed, its rot
/// saved in its checkpoint, with wood and leaves to take on after a load.
fn body(tweak: impl Fn(&mut Rot)) -> Vec<u8> {
    let t = celsius(17);
    let mut w = World::new(8, 8, 8, 7, t);
    let (flesh, _food) = subs::add_to_world(&mut w);
    let table = w.subs.clone();
    for y in 0..w.ny { for x in 0..w.nx { w.set(x, y, 0, Cell::solid_of(SOIL, 1000, 250, t, &table)) } }
    for x in 2..5 { for y in 2..4 { for z in 1..3 { w.set(x, y, z, Cell::solid_of(flesh, 1000, 2_300, t, &table)) } } }
    let mut sim = Sim::new(w, Sky::NIGHT);
    let mut rot = Rot::new();
    rot.adopt_all(&sim);
    for _ in 0..3 { sim.step(); rot.after_tick(&mut sim) }
    tweak(&mut rot);
    sim.world.set(6, 6, 1, Cell::solid_of(WOOD, 1000, 300, t, &table));
    sim.world.set(6, 5, 1, Cell::solid_of(LEAVES, 1000, 300, t, &table));
    sim.books = fv_core::ledger::Books::open(&sim.world);
    save::put(&mut sim, &rot);
    checkpoint::export(&sim)
}

fn load(bytes: &[u8]) -> Result<(Sim, Rot), String> {
    let mut sim = checkpoint::try_import_with(bytes, &subs::local())?;
    let rot = save::take(&mut sim)?.ok_or("no rot")?;
    Ok((sim, rot))
}

#[test]
fn a_rot_saves_parameters_past_the_engines_are_refused() {
    let day = fv_rot::kin::DAY_MS;
    let one = fv_rot::kin::ONE;
    let cases: Vec<(&str, Box<dyn Fn(&mut Rot)>, Option<&str>)> = vec![
        ("as made", Box::new(|_| {}), None),
        ("the widest real", Box::new(|r| { r.params.cn_mic = 100; r.params.cn_som = 1; r.params.max_share = one; r.params.flesh_step = 60_000 }), None),
        ("cn_mic 0", Box::new(|r| r.params.cn_mic = 0), Some("cn_mic")),
        ("cn_mic 101", Box::new(|r| r.params.cn_mic = 101), Some("cn_mic")),
        ("cn_som 0", Box::new(|r| r.params.cn_som = 0), Some("cn_som")),
        ("max_share 0", Box::new(|r| r.params.max_share = 0), Some("max_share")),
        ("max_share past ONE", Box::new(move |r| r.params.max_share = one + 1), Some("max_share")),
        ("flesh_step 0", Box::new(|r| r.params.flesh_step = 0), Some("flesh_step")),
        ("flesh_step past a day", Box::new(move |r| r.params.flesh_step = day + 1), Some("flesh_step")),
    ];
    for (name, f, refused) in cases {
        match (load(&body(f)), refused) {
            (Err(e), Some(says)) => assert!(e.contains(says), "{name}: {e}"),
            (Err(e), None) => panic!("{name}: refused: {e}"),
            (Ok(_), Some(_)) => panic!("{name}: read"),
            (Ok((mut sim, mut rot)), None) => {
                let t = std::time::Instant::now();
                std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    rot.adopt_all(&sim);
                    for _ in 0..30 { sim.step(); rot.after_tick(&mut sim) }
                    rot.advance(&mut sim, day);
                })).unwrap_or_else(|p| panic!("{name}: {}", msg(&*p)));
                assert!(t.elapsed() < std::time::Duration::from_secs(20), "{name}: {:?}", t.elapsed());
            }
        }
    }
}

/// A rot save `ms` into its day, past the day's end or before its start:
/// refused. (Made by skipping a known time ahead, then that word set in the
/// save and its checksum, FNV-1a over all but its last 8 bytes, made again.)
#[test]
fn a_rot_save_past_its_days_end_is_refused() {
    let mark: i64 = 12_345_678;
    let mut sim = checkpoint::try_import_with(&body(|_| {}), &subs::local()).unwrap();
    let mut rot = save::take(&mut sim).unwrap().unwrap();
    // (Days of rain ahead: a skip counts its time into the day.)
    rot.rain_ahead([0, 0, 0]);
    rot.advance(&mut sim, mark);
    assert_eq!(rot.days_last(), 3 * fv_rot::kin::DAY_MS - mark);
    let blob = save::encode(&rot, &sim);
    let at = blob.windows(8).position(|w| w == mark.to_le_bytes()).expect("its time into the day");
    for (ms, ok) in [(mark, true), (fv_rot::kin::DAY_MS - 1, true), (fv_rot::kin::DAY_MS, false), (-1, false), (i64::MAX, false)] {
        let mut b = blob.clone();
        b[at..at + 8].copy_from_slice(&ms.to_le_bytes());
        let n = b.len() - 8;
        let sum = b[..n].iter().fold(0xcbf2_9ce4_8422_2325u64, |h, &x| (h ^ x as u64).wrapping_mul(0x100_0000_01b3));
        b[n..].copy_from_slice(&sum.to_le_bytes());
        match save::decode(&b, &sim) {
            Ok(_) => assert!(ok, "{ms} ms read"),
            Err(e) => assert!(!ok && e.contains("ms into a day"), "{ms}: {e}"),
        }
    }
}

/// The parameters WO22 keeps settable, 0 to 1 000 each (bug 100): past the
/// range, refused, naming the parameter; at the range's ends, read and run 30
/// ticks and a day's skip without a panic or a stall.
#[test]
fn the_parameters_left_settable_read_and_run() {
    let refused: Vec<(&str, Box<dyn Fn(&mut Rot)>, &str)> = vec![
        ("mic_seed i64::MAX", Box::new(|r| r.params.mic_seed = i64::MAX), "mic_seed"),
        ("mic_seed 1 001", Box::new(|r| r.params.mic_seed = 1_001), "mic_seed"),
        ("mic_half -1 000 000", Box::new(|r| r.params.mic_half = -1_000_000), "mic_half"),
        ("mic_half -1", Box::new(|r| r.params.mic_half = -1), "mic_half"),
        ("later_brood 1 001", Box::new(|r| r.params.later_brood = 1_001), "later_brood"),
        ("larvae_rate -1", Box::new(|r| r.params.larvae_rate = -1), "larvae_rate"),
    ];
    for (name, f, says) in refused {
        match load(&body(f)) {
            Ok(_) => panic!("{name}: read"),
            Err(e) => assert!(e.contains(says), "{name}: {e}"),
        }
    }
    let cases: Vec<(&str, Box<dyn Fn(&mut Rot)>)> = vec![
        ("mic_seed 0", Box::new(|r| r.params.mic_seed = 0)),
        ("mic_seed 1 000", Box::new(|r| r.params.mic_seed = 1_000)),
        ("mic_half 0", Box::new(|r| r.params.mic_half = 0)),
        ("mic_half 1 000", Box::new(|r| r.params.mic_half = 1_000)),
        ("later_brood 400", Box::new(|r| r.params.later_brood = 400)),
        ("later_brood 1 000", Box::new(|r| r.params.later_brood = 1_000)),
        ("larvae_rate 125", Box::new(|r| r.params.larvae_rate = 125)),
        ("larvae_rate 1 000", Box::new(|r| r.params.larvae_rate = 1_000)),
        ("all four at 1 000", Box::new(|r| { r.params.mic_seed = 1_000; r.params.mic_half = 1_000; r.params.later_brood = 1_000; r.params.larvae_rate = 1_000 })),
    ];
    for (name, f) in cases {
        let (mut sim, mut rot) = load(&body(f)).unwrap_or_else(|e| panic!("{name}: refused: {e}"));
        let t = std::time::Instant::now();
        let ran = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            rot.adopt_all(&sim);
            for _ in 0..30 { sim.step(); rot.after_tick(&mut sim) }
            rot.advance(&mut sim, fv_rot::kin::DAY_MS);
        }));
        eprintln!("{name}: {} in {:?}", ran.as_ref().map(|_| "ran".to_string()).unwrap_or_else(|p| format!("PANIC {}", msg(&**p))), t.elapsed());
        assert!(ran.is_ok(), "{name}");
        assert!(t.elapsed() < std::time::Duration::from_secs(20), "{name}: {:?}", t.elapsed());
    }
}

/// A patch holding more nitrogen than matter in a pool, in a save of every
/// version this build reads ('B' on), refused before any patch is stored
/// (WO22's fix: for 'B' and 'C' the check ran after `Patch::store`, whose
/// debug assert panicked first).
#[test]
fn a_patch_with_more_nitrogen_than_matter_is_refused_in_every_version() {
    let mut sim = checkpoint::try_import_with(&body(|_| {}), &subs::local()).unwrap();
    let mut rot = save::take(&mut sim).unwrap().unwrap();
    let p = rot.patches.values_mut().find(|p| p.pool[0] > 0).expect("a patch with matter");
    p.n[0] = p.pool[0] + 1;
    for v in b'B'..=save::MAGIC[3] {
        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| save::decode(&save::encode_as(&rot, &sim, v), &sim)));
        match r {
            Err(p) => panic!("version {}: panicked: {}", v as char, msg(&*p)),
            Ok(Ok(_)) => panic!("version {}: read", v as char),
            Ok(Err(e)) => assert!(e.contains("more nitrogen than matter"), "version {}: {e}", v as char),
        }
    }
}

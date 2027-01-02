//! A player's own save from before a checkpoint held its length opens on
//! the local path (`checkpoint::try_import_local`, lead, 25 Dec), the same
//! world as the build before gave it, and a peer's is refused, saying why
//! (`checkpoint::try_import`).
//!
//! The saves in `tests/old-saves/` were made by origin/main at 0fdeb9a,
//! before checkpoints held their length, and the hashes below are what that
//! build gave each on loading it, and three ticks on:
//!
//! - `box.fvrb`: `checkpoint_fuzz.rs`'s small whole box (water, warm air,
//!   commands queued), three ticks in, so the wind's ramp is there (the same
//!   bytes as 6907cb5 made);
//! - `generated.fvs8`: its small generated world on two levels, a tick in;
//! - `box-tick0.fvra` and `generated-tick0.fvs7`: the same two before their
//!   first tick (the wind's ramp not yet there), saved by that build as
//!   FVRB and FVS8, with the ramp's flag (0) taken out and the magic made
//!   the version before's. That build no longer writes FVRA or FVS7, so
//!   they were made so, and it read them so, with the hashes below (the
//!   same as their FVRB and FVS8 saves gave).
//!
//! The two generated worlds' hashes are what main at 93ffd07 gives them
//! (checked by loading them on that build, 27 Dec): since its leaves
//! (`CLF1`) and grass's drag (`flow::leaf_drag`), a generated world's coarse
//! cells take their leaves and drag from the ground as loaded, so
//! `generated.fvs8` loads, and both run on, other than 0fdeb9a gave them.

use fv_core::checkpoint;

/// File, its FNV-1a, and the hashes 0fdeb9a gave it loaded and 3 ticks on
/// (the generated two: main 93ffd07's).
const OLD: [(&str, u64, u64, u64); 4] = [
    // (3 ticks on moved with bug 71: its open water radiates by its depth;
    // and with the sky's light coming in through the box's sides, from
    // 0xac23_c0ca_a7bf_847d;
    // and with a part-full cell's solid being one slab, bug 74, from
    // 0x98c3_e26d_999e_8651.)
    ("box.fvrb", 0x056e_c2b9_57dd_e954, 0x898b_014d_4477_5bfe, 0xe918_967e_9f97_1162),
    ("generated.fvs8", 0x98c8_b674_42b2_e04f, 0xe8e9_757e_a417_3314, 0x0dca_ebea_63a6_bccc),
    // (3 ticks on moved with bug 71: its open water radiates by its depth;
    // and with the sky's light coming in through the box's sides, from
    // 0xc6bd_d393_249a_e9cb;
    // and with a part-full cell's solid being one slab, bug 74, from
    // 0x3b88_3901_8408_687c.)
    ("box-tick0.fvra", 0x2aa1_9923_2768_172f, 0x4893_48fc_8d96_33e1, 0xc7cc_7ee0_23c9_9d19),
    ("generated-tick0.fvs7", 0xc323_1446_d458_bfb7, 0xa6d2_835b_1c27_34dc, 0x18e1_c260_e3a1_5237),
];

fn fnv(b: &[u8]) -> u64 { b.iter().fold(0xcbf2_9ce4_8422_2325u64, |h, &x| (h ^ x as u64).wrapping_mul(0x0100_0000_01b3)) }

fn read(name: &str) -> Vec<u8> {
    let b = std::fs::read(format!("{}/tests/old-saves/{name}", env!("CARGO_MANIFEST_DIR"))).unwrap_or_else(|e| panic!("{name}: {e}"));
    let sum = OLD.iter().find(|o| o.0 == name).unwrap().1;
    assert_eq!(fnv(&b), sum, "{name}: the file as made by 0fdeb9a");
    b
}

#[test]
fn an_old_save_opens_locally_with_the_hash_it_always_had() {
    for (name, _, loaded, on) in OLD {
        let b = read(name);
        let mut sim = checkpoint::try_import_local(&b).unwrap_or_else(|e| panic!("{name}: refused locally: {e}"));
        assert_eq!(sim.hash(), loaded, "{name}: loaded {:#x}", sim.hash());
        assert!(sim.first_impossible().is_none(), "{name}");
        for _ in 0..3 { sim.step() }
        assert_eq!(sim.hash(), on, "{name}: 3 ticks on {:#x}", sim.hash());
        // As this build's checkpoint: the same world, read on any path.
        let up = checkpoint::upgrade_old(&b).unwrap();
        assert_eq!(&up[..4], if name.ends_with(".fvrb") || name.ends_with(".fvra") { b"FVRC" } else { b"FVS9" }, "{name}");
        assert_eq!(u64::from_le_bytes(up[4..12].try_into().unwrap()), up.len() as u64, "{name}");
        assert_eq!(checkpoint::try_import(&up).map(|s| s.hash()), Ok(loaded), "{name}");
        // And its own checkpoint now is an FVRD or FVSA that reads back.
        let again = checkpoint::export(&checkpoint::try_import_local(&b).unwrap());
        assert_eq!(checkpoint::try_import(&again).map(|s| s.hash()), Ok(loaded), "{name}: saved again");
    }
}

#[test]
fn an_old_save_from_a_peer_is_refused_saying_why() {
    for (name, ..) in OLD {
        let b = read(name);
        let magic = String::from_utf8_lossy(&b[..4]).into_owned();
        let why = checkpoint::try_import(&b).err().unwrap_or_else(|| panic!("{name}: read from a peer"));
        assert!(why.contains(&magic) && why.contains("its own length"), "{name}: {why}");
    }
}

/// This build's checkpoints, and bytes that aren't a checkpoint, are the
/// same on the local path as on a peer's: read alike, or refused alike.
#[test]
fn the_local_path_reads_new_checkpoints_and_refuses_the_rest_as_a_peer_does() {
    let up = checkpoint::upgrade_old(&read("box.fvrb")).unwrap().into_owned();
    assert!(matches!(checkpoint::upgrade_old(&up), Ok(std::borrow::Cow::Borrowed(_))), "an FVRC as it is");
    assert_eq!(checkpoint::try_import_local(&up).map(|s| s.hash()), checkpoint::try_import(&up).map(|s| s.hash()));
    for bad in [&b""[..], b"FV", b"FVR9xxxxxxxxxxxx", b"FVS6", b"not a checkpoint at all"] {
        assert_eq!(checkpoint::try_import_local(bad).err(), checkpoint::try_import(bad).err(), "{:?}", String::from_utf8_lossy(bad));
    }
}

/// An old save cut short. Where an optional section begins it may read as
/// a whole one without it (taken, for a player's own file: the length put
/// in is the bytes' own); anywhere else it is refused, saying why, never a
/// panic, and an FVRA or FVS7 cut in its header is refused by the upgrade
/// itself.
#[test]
fn an_old_save_cut_short_is_refused_where_the_cut_shows() {
    const OPTIONAL: [&[u8; 4]; 9] = [b"RST1", b"RSP1", b"BOD2", b"UNH1", b"NEW1", b"AIR1", b"EXT1", b"CFK1", b"LVL1"];
    let mut wrong = Vec::new();
    std::panic::set_hook(Box::new(|_| {}));
    for (name, ..) in OLD {
        let b = read(name);
        // Every length up to 4 kB, then a stride, and where each optional
        // section begins (in the generated worlds' saves: the boxes' end
        // with the next piece id, which isn't optional).
        let at: Vec<usize> = (0..b.len()).filter(|&n| OPTIONAL.iter().any(|t| b[n..].starts_with(&t[..]))).collect();
        let mut cuts: Vec<usize> = (0..b.len().min(4_096)).chain((4_096..b.len()).step_by(97)).chain(at.iter().copied()).collect();
        cuts.sort_unstable();
        cuts.dedup();
        let (mut ends, mut refused) = (0, 0);
        for n in cuts {
            match std::panic::catch_unwind(|| checkpoint::try_import_local(&b[..n]).map(|_| ())) {
                Err(_) => wrong.push(format!("{name}: cut at {n}: panicked")),
                Ok(Ok(())) if at.contains(&n) => ends += 1,
                Ok(Ok(())) => wrong.push(format!("{name}: cut at {n} read")),
                Ok(Err(why)) if why.is_empty() => wrong.push(format!("{name}: cut at {n} refused saying nothing")),
                Ok(Err(_)) => refused += 1,
            }
        }
        eprintln!("{name}: {refused} cuts refused, {ends} whole up to an optional section");
    }
    let _ = std::panic::take_hook();
    assert!(wrong.is_empty(), "{wrong:#?}");
    let why = checkpoint::try_import_local(&read("box-tick0.fvra")[..100]).err().unwrap();
    assert!(why.contains("FVRA") && why.contains("header"), "{why}");
    // (These saves have no optional section a cut can end before and read:
    // the boxes end with the next piece id, and the generated worlds are
    // refused without their levels, `LVL1`.) A box with something in its
    // extension slot, made FVRB as the build before wrote it (version 9's
    // bytes without the length: `ext.rs`), cut where `EXT1` begins: locally it
    // reads, the world without it, and steps.
    let mut w = fv_core::world::World::new(8, 8, 8, 3, fv_core::units::celsius(15));
    w.set(1, 1, 0, fv_core::cell::Cell::solid_of(fv_core::substance::STONE, 1000, 2, fv_core::units::celsius(15), &w.subs.clone()));
    let mut sim = fv_core::sim::Sim::new(w, fv_core::rad::Sky::afternoon());
    sim.step();
    let plain = sim.hash();
    sim.ext.insert(fv_core::ext_tags::PLANTS, vec![1, 2, 3]);
    // (Its cells as version 9 wrote them, without `caught`: the bytes of
    // an FVRB after its magic but for the length.)
    let v9 = checkpoint::export_version_9(&sim).expect("no fire");
    let old = [&b"FVRB"[..], &v9[12..]].concat();
    assert_eq!(checkpoint::try_import_local(&old).map(|s| s.hash()), Ok(sim.hash()), "whole");
    let n = old.windows(4).position(|w| w == b"EXT1").expect("EXT1");
    let mut cut = checkpoint::try_import_local(&old[..n]).unwrap_or_else(|e| panic!("cut where EXT1 begins: {e}"));
    assert!(cut.ext.is_empty());
    assert_eq!(cut.hash(), plain, "the world without its extension slot");
    cut.step();
    assert!(checkpoint::try_import_local(&old[..n + 2]).is_err(), "cut in EXT1");
    assert!(checkpoint::try_import(&old[..n]).is_err(), "from a peer");
}

/// `midfire.fvrc`: made by main at 82535b09, before a cell held what its
/// front caught with (`Cell::caught`), by the lit rule's harness
/// (the store's
/// `runs/wo27/lit-rule-2026-12-30/harness/midfire.rs`): a 3 × 3 bed of dry grass (10 %) on stone
/// in an 8 × 8 × 8 box, lit at a corner by a held flame and saved 60 ticks
/// after it caught, its corner cell part burnt (front 24 390 of 65 535,
/// 3.144 g of volatile matter left). It opens, from a peer too (an FVRC),
/// that cell given the fuel it holds at its next tick as what it caught
/// with, and burns
/// on to the end: the bed goes out, its fuel burnt further, nothing
/// impossible on the way, the books closed and the bed cold after.
#[test]
fn a_save_made_mid_fire_before_cells_held_what_they_caught_with_burns_on() {
    let b = std::fs::read(format!("{}/tests/old-saves/midfire.fvrc", env!("CARGO_MANIFEST_DIR"))).unwrap();
    assert_eq!(fnv(&b), 0x4456_7325_5343_2d9b, "the file as made by 82535b09");
    assert_eq!(&b[..4], b"FVRC");
    let mut sim = checkpoint::try_import(&b).expect("read from a peer");
    assert_eq!(checkpoint::try_import_local(&b).map(|s| s.hash()), Ok(sim.hash()), "and the same on the local path");
    let c = *sim.world.get(3, 3, 3);
    assert_eq!(c.front, 24_390, "{c:?}");
    assert_eq!(c.caught, 0, "version 9 kept none");
    assert!(checkpoint::export_version_9(&sim).is_some(), "so version 9 can hold it as loaded");
    // At its next reaction it takes the fuel it holds then as what it caught with.
    sim.step();
    let c = *sim.world.get(3, 3, 3);
    assert!(c.front > 0 && c.caught > 0, "given what it holds now: {c:?}");
    eprintln!("caught a tick after loading: {} of 65535 ({:.3} g of volatile matter)", c.caught, c.solid[0].0 as f64 / 1e6);
    // Saved again, an FVRD: it reads back the same world, `caught` and all;
    // and version 9 can't hold it.
    let again = checkpoint::export(&sim);
    assert_eq!(&again[..4], b"FVRD");
    let back = checkpoint::try_import(&again).expect("read back");
    assert_eq!((back.hash(), back.world.get(3, 3, 3).caught), (sim.hash(), c.caught));
    assert!(checkpoint::export_version_9(&sim).is_none(), "version 9 can't hold a cell alight");
    let alight = |s: &fv_core::sim::Sim| (3..6).any(|y| (3..6).any(|x| { let c = s.world.get(x, y, 3); c.front > 0 || c.lit }));
    let mut out = None;
    for t in 0..6_000u32 {
        sim.step();
        assert!(sim.first_impossible().is_none(), "tick {t}: {:?}", sim.first_impossible());
        if !alight(&sim) && out.is_none() { out = Some(t) }
        if out.is_some_and(|o| t >= o + 1_200) { break }
    }
    let out = out.expect("the bed goes out");
    let after = sim.world.get(3, 3, 3);
    assert!(after.solid[0].0 < c.solid[0].0, "it burnt on: {} µg left of {}", after.solid[0].0, c.solid[0].0);
    assert_eq!(sim.energy_gap(), 0, "the books closed");
    let hottest = (3..6).flat_map(|y| (3..6).map(move |x| (x, y))).map(|(x, y)| sim.world.get(x, y, 3).surface_temperature(&sim.world.subs).celsius_f64()).fold(f64::MIN, f64::max);
    assert!(hottest < 40.0, "cold a minute after it went out: {hottest:.1} °C");
    eprintln!("out {out} ticks after loading; its corner {:.3} g left; hottest after {hottest:.1} °C", after.solid[0].0 as f64 / 1e6);
}

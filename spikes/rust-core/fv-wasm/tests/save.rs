//! Saving the sandbox (lead, 24 Dec): a world saved and loaded runs on tick
//! for tick as the one it came from: the engine's hash and every part's
//! state (`Sandbox::digest`) equal after the same edits and ticks.

use fv_core::substance::*;
use fv_wasm::sandbox::Sandbox;

fn check(s: &Sandbox, what: &str) {
    assert_eq!((s.sim().energy_gap(), s.sim().mass_gap()), (0, 0), "{what}: books at tick {}", s.sim().world.tick);
    assert!(s.sim().first_impossible().is_none(), "{what}: impossible: {:?}", s.sim().first_impossible());
}

/// Runs `a` and its loaded copy on side by side, with the same edits, and
/// checks their digests every tick.
fn run_on_together(a: &mut Sandbox, b: &mut Sandbox, ticks: u32, edit: impl Fn(&mut Sandbox, u32)) {
    assert_eq!(a.digest(), b.digest(), "digests at the load");
    for t in 0..ticks {
        edit(a, t);
        edit(b, t);
        a.step(1);
        b.step(1);
        check(a, "the original");
        check(b, "the loaded copy");
        assert_eq!((a.sim().world.tick, a.digest()), (b.sim().world.tick, b.digest()), "digests {t} ticks after the load");
    }
}

#[test]
fn a_saved_box_runs_on_as_the_original() {
    let mut a = Sandbox::new("campfire", 24, 24, 16, 5).unwrap();
    a.step(3);
    a.put_box(4, 4, 6, 6, 6, 7, "solid", WOOD, true, 0, 15.0).unwrap();
    a.step(4);
    let bytes = a.save_bytes().unwrap();
    let mut b = Sandbox::load_bytes(&bytes).unwrap();
    run_on_together(&mut a, &mut b, 40, |s, t| {
        if t == 5 { s.put_box(10, 10, 6, 11, 11, 6, "solid", SOIL, true, 0, 15.0).unwrap(); }
        if (10..20).contains(&t) { s.heat(5, 5, 7, 400); }
    });
}

#[test]
fn a_saved_valley_runs_on_as_the_original() {
    let mut a = Sandbox::generated(16, 7).unwrap();
    a.step(2);
    let (x, y) = (a.size()[0] as i32 / 2, a.size()[1] as i32 / 2);
    let z = a.ground(x, y);
    // A flame refines bricks round it; the save waits for no held edit.
    for _ in 0..20 { a.heat(x, y, z, 400); a.step(1); }
    let bytes = loop { match a.save_bytes() { Ok(b) => break b, Err(_) => { a.step(1); } } };
    let mut b = Sandbox::load_bytes(&bytes).unwrap();
    run_on_together(&mut a, &mut b, 30, |s, t| { if t < 10 { s.heat(x, y, z, 400); } });
    // And the loaded valley draws.
    assert!(b.valley_view().is_some());
}

/// A box with ground put in at −20 °C, frozen by the first ticks, saves, opens
/// again (a friend's as one's own) and runs on the same.
#[test]
fn a_frozen_box_saves_and_opens_again() {
    let mut a = Sandbox::new("ground", 16, 16, 12, 5).unwrap();
    let z = a.ground(5, 5);
    a.put_box(4, 4, z, 6, 6, z, "solid", fv_core::substance::SOIL, true, 0, -20.0).unwrap();
    a.step(4);
    assert!(a.sim().world.cells.iter().any(|c| c.ice.0 > 0), "it froze");
    let b = a.save_bytes().unwrap();
    let (mut c, mut d) = (Sandbox::load_bytes(&b).unwrap(), Sandbox::load_bytes_local(&b).unwrap());
    for _ in 0..5 { a.step(1); c.step(1); d.step(1); }
    assert_eq!((c.sim().hash(), d.sim().hash()), (a.sim().hash(), a.sim().hash()));
    assert_eq!(c.sim().first_impossible(), None);
}

#[test]
fn what_isnt_a_sandbox_save_is_refused() {
    assert!(Sandbox::load_bytes(b"").is_err());
    assert!(Sandbox::load_bytes(b"not a save at all").is_err());
    // An engine checkpoint without the sandbox's part.
    let mut a = Sandbox::new("ground", 16, 16, 16, 1).unwrap();
    a.step(1);
    let plain = fv_core::checkpoint::export(a.sim());
    assert!(Sandbox::load_bytes(&plain).is_err(), "an engine checkpoint isn't a sandbox save");
}

/// A save cut short or changed anywhere is refused, never read (lead, 24
/// Dec: a peer mustn't crash another with a bad save): every length short
/// of whole, and bytes all through it flipped three ways.
#[test]
fn a_save_cut_or_changed_anywhere_is_refused() {
    let mut a = Sandbox::new("ground", 16, 16, 16, 5).unwrap();
    a.step(3);
    let good = a.save_bytes().unwrap();
    assert!(Sandbox::load_bytes(&good).is_ok());
    let mut refused = 0;
    for n in 0..good.len() { assert!(Sandbox::load_bytes(&good[..n]).is_err(), "cut to {n} of {} bytes", good.len()); refused += 1 }
    // Every byte of the frame's header, and a spread of 3 000 through the
    // rest (each check reads the whole save).
    let mut bad = good.clone();
    let step = (good.len() / 3_000).max(1);
    for i in (0..21).chain((21..good.len()).step_by(step)) {
        for x in [0x01u8, 0x80, 0xFF] {
            bad[i] ^= x;
            assert!(Sandbox::load_bytes(&bad).is_err(), "byte {i} flipped by {x:#04x}");
            bad[i] ^= x;
            refused += 1;
        }
    }
    let mut long = good.clone();
    long.push(0);
    assert!(Sandbox::load_bytes(&long).is_err(), "a byte too many");
    eprintln!("{refused} bad saves refused ({} bytes)", good.len());
}

/// The build id in a save (lead, 28 Dec): information only. A page that
/// says its build writes it in the frame (version 2) and a loaded world
/// tells it; a save of another build's id, or of none (version 1, as every
/// save before), loads all the same, the same world; a save with an id,
/// cut or changed anywhere (the id too), is refused as any other is.
#[test]
fn a_save_holds_the_build_id_and_loads_whatever_it_is() {
    const OURS: &str = "00112233445566778899aabbccddeeff00112233445566778899aabbccddeeff";
    const THEIRS: &str = "ffeeddccbbaa99887766554433221100ffeeddccbbaa99887766554433221100";
    let mut a = Sandbox::new("ground", 16, 16, 16, 3).unwrap();
    a.step(2);
    let plain = a.save_bytes().unwrap();
    assert_eq!(plain[4], 1, "no id set: the frame as before");
    a.set_build_text(OURS).unwrap();
    let with = a.save_bytes().unwrap();
    assert_eq!((with[4], with.len()), (2, plain.len() + 32), "an id set: version 2, 32 bytes more");
    assert_eq!(&with[21 + 32..], &plain[21..], "the same checkpoint behind it");
    let b = Sandbox::load_bytes(&with).unwrap();
    assert_eq!((b.saved_build(), b.digest()), (OURS.to_string(), a.digest()));
    assert_eq!(Sandbox::load_bytes_local(&with).map(|s| s.saved_build()), Ok(OURS.to_string()));
    let old = Sandbox::load_bytes(&plain).unwrap();
    assert_eq!((old.saved_build(), old.digest()), (String::new(), a.digest()), "a save without an id");
    // Saved by another build: loads, whatever this one is.
    let mut c = Sandbox::new("ground", 16, 16, 16, 3).unwrap();
    c.step(2);
    c.set_build_text(THEIRS).unwrap();
    let other = c.save_bytes().unwrap();
    let mut d = Sandbox::load_bytes(&other).unwrap();
    assert_eq!((d.saved_build(), d.digest()), (THEIRS.to_string(), a.digest()));
    // Saved again by this page: its own id, and the world unchanged.
    d.set_build_text(OURS).unwrap();
    assert_eq!(d.save_bytes().unwrap(), with);
    d.set_build_text("").unwrap();
    assert_eq!(d.save_bytes().unwrap(), plain, "cleared: version 1 again");
    // Only 64 lowercase hex digits are an id.
    for bad in ["0".to_string(), OURS[1..].to_string(), format!("{OURS}0"), OURS.to_uppercase(), OURS.replace('a', "g"), format!("{}é", &OURS[..62])] {
        assert!(d.set_build_text(&bad).is_err(), "{bad:?}");
    }
    // Cut or changed anywhere, the id's bytes too, refused.
    for n in 0..with.len() { assert!(Sandbox::load_bytes(&with[..n]).is_err(), "cut to {n}") }
    let mut bad = with.clone();
    let step = (with.len() / 2_000).max(1);
    for i in (0..53).chain((53..with.len()).step_by(step)) {
        bad[i] ^= 0x01;
        assert!(Sandbox::load_bytes(&bad).is_err(), "byte {i} changed");
        bad[i] ^= 0x01;
    }
    // A version 2 frame too short to hold an id, its length and digest right.
    let mut short = b"FVSB\x02".to_vec();
    short.extend_from_slice(&5u64.to_le_bytes());
    short.extend_from_slice(&fnv(b"FVS9\0").to_le_bytes());
    short.extend_from_slice(b"FVS9\0");
    assert_eq!(Sandbox::load_bytes(&short).err().as_deref(), Some("a sandbox save cut short in its build id"));
    // An id of anything at all, with length and digest made right: read.
    let mut any = with.clone();
    for x in &mut any[21..53] { *x = 0xA5 }
    let h = fnv(&any[21..]);
    any[13..21].copy_from_slice(&h.to_le_bytes());
    assert_eq!(Sandbox::load_bytes(&any).map(|s| s.saved_build()), Ok("a5".repeat(32)));
}

fn fnv(b: &[u8]) -> u64 { b.iter().fold(0xcbf2_9ce4_8422_2325u64, |h, &x| (h ^ x as u64).wrapping_mul(0x0100_0000_01b3)) }

/// People (WO24) and plants (WO25): saved mid-walk with a young oak, the
/// loaded copy walks, grows and runs on as the original.
#[cfg(all(feature = "bodies", feature = "plants"))]
#[test]
fn a_saved_box_with_people_and_plants_runs_on_as_the_original() {
    let mut a = Sandbox::new("ground", 24, 24, 20, 4).unwrap();
    a.step(2);
    assert!(a.plant(12, 12, 5, "oak") > 0);
    assert!(a.grow_days(30));
    a.place_body(4, 4, 19, "person");
    a.walk_to(18, 6, false);
    for _ in 0..15 { a.step(1); }
    let bytes = a.save_bytes().unwrap();
    let mut b = Sandbox::load_bytes(&bytes).unwrap();
    assert_eq!(b.living_now().figures.len(), 1, "the person came through");
    assert_eq!(b.flora().map(|f| f.trees.len()), Some(1), "the oak came through");
    run_on_together(&mut a, &mut b, 40, |s, t| {
        if t == 10 { s.walk_to(6, 18, true); }
        if t == 20 { assert!(s.grow_days(20)); }
        if t == 25 { s.place_body(10, 4, 19, "person"); }
    });
}

/// The same in the generated valley, with a person on its ground.
#[cfg(feature = "bodies")]
#[test]
fn a_saved_valley_with_a_person_runs_on_as_the_original() {
    let mut a = Sandbox::generated(16, 7).unwrap();
    a.step(2);
    let (x, y) = (a.size()[0] as i32 / 2, a.size()[1] as i32 / 2);
    a.place_body(x, y, a.size()[2] as i32 - 1, "person");
    for _ in 0..10 { a.step(1); }
    let bytes = loop { match a.save_bytes() { Ok(b) => break b, Err(_) => { a.step(1); } } };
    let mut b = Sandbox::load_bytes(&bytes).unwrap();
    run_on_together(&mut a, &mut b, 30, |s, t| { if t == 5 { s.walk_to(x + 10, y, false); } });
}

/// Ground rot has started in, saved and loaded, runs on as the original,
/// days skipped between ticks and all.
#[cfg(feature = "rot")]
#[test]
fn a_saved_box_with_rot_runs_on_as_the_original() {
    let mut a = Sandbox::new("ground", 16, 16, 16, 1).unwrap();
    a.step(1);
    assert!(a.advance_rot(86_400.0));
    a.step(2);
    let bytes = a.save_bytes().unwrap();
    let mut b = Sandbox::load_bytes(&bytes).unwrap();
    assert_eq!(a.rot().unwrap().digest(), b.rot().expect("rot loaded").digest());
    run_on_together(&mut a, &mut b, 12, |s, t| { if t % 4 == 1 { assert!(s.advance_rot(86_400.0 * 3.0)) } });
}

/// A person who has died, saved on the tick after they lie as flesh: the
/// loaded copy rots on as the original, to the bit, days skipped and all.
#[cfg(all(feature = "rot", feature = "bodies"))]
#[test]
fn a_death_saved_the_tick_after_rots_on_as_the_original() {
    let mut a = Sandbox::new("ground", 24, 24, 24, 3).unwrap();
    a.step(2);
    a.place_body(12, 12, 23, "person");
    a.step(20);
    assert!(a.body_dies());
    let mut ticks = 0;
    while !a.living_now().figures.is_empty() { a.step(1); ticks += 1; assert!(ticks < 80) }
    a.step(1);
    let mut b = Sandbox::load_bytes(&a.save_bytes().unwrap()).unwrap();
    assert_eq!(a.rot().unwrap().digest(), b.rot().expect("rot loaded").digest());
    run_on_together(&mut a, &mut b, 20, |s, t| { if t == 6 || t == 14 { assert!(s.advance_rot(86_400.0 * 2.0)) } });
}

/// A death saved as the body comes down (laying it as flesh still to
/// come): the loaded copy lays it and rots on as the original.
#[cfg(all(feature = "rot", feature = "bodies"))]
#[test]
fn a_death_saved_as_it_comes_down_lies_as_the_unbroken_one() {
    let mut a = Sandbox::new("ground", 24, 24, 24, 3).unwrap();
    a.step(2);
    a.place_body(12, 12, 23, "person");
    a.step(20);
    assert!(a.body_dies());
    a.step(3);
    let mut b = Sandbox::load_bytes(&a.save_bytes().unwrap()).unwrap();
    run_on_together(&mut a, &mut b, 60, |s, t| { if t == 50 { assert!(s.advance_rot(86_400.0)) } });
    assert!(a.rot().is_some_and(|r| !r.patches.is_empty()));
}

/// A death in the valley, saved once the body lies: the loaded valley rots
/// on as the original.
#[cfg(all(feature = "rot", feature = "bodies"))]
#[test]
fn a_saved_valley_with_a_death_rots_on_as_the_original() {
    let mut a = Sandbox::generated(16, 7).unwrap();
    a.step(2);
    let (x, y) = (a.size()[0] as i32 / 2, a.size()[1] as i32 / 2);
    a.place_body(x, y, a.size()[2] as i32 - 1, "person");
    a.step(10);
    assert!(a.body_dies());
    let mut ticks = 0;
    while !a.living_now().figures.is_empty() { a.step(1); ticks += 1; assert!(ticks < 120) }
    let bytes = loop { match a.save_bytes() { Ok(b) => break b, Err(_) => { a.step(1); } } };
    let mut b = Sandbox::load_bytes(&bytes).unwrap();
    assert!(b.rot().is_some_and(|r| !r.patches.is_empty()));
    run_on_together(&mut a, &mut b, 12, |s, t| { if t == 4 { assert!(s.advance_rot(86_400.0 * 7.0)) } });
}

/// In a build with rot, a box rot never started in loads with its
/// substances as they were (rot's are read with it, then dropped).
#[cfg(feature = "rot")]
#[test]
fn a_box_without_rot_loads_with_its_own_substances() {
    let mut a = Sandbox::new("campfire", 24, 24, 16, 5).unwrap();
    a.step(2);
    let b = Sandbox::load_bytes(&a.save_bytes().unwrap()).unwrap();
    assert_eq!(a.sim().world.subs.len(), b.sim().world.subs.len());
    assert!(b.rot().is_none());
}

/// A player's own save from before checkpoints held their length opens on
/// the local path (`Sandbox::load_bytes_local`, lead, 25 Dec), the same
/// world as the build before gave it, and a peer's is refused, saying why
/// (`Sandbox::load_bytes`). The saves in `tests/old-saves/` were made by
/// origin/main at 0fdeb9a (bodies' save FVBS, rot's FVMD, plants' FVPC): `valley.fvsb`, the generated valley (16 m, seed
/// 7) two ticks in, by a build without people, rot or plants (an FVS8
/// checkpoint in it); `ground-people-plants-rot.fvsb`, an 8 × 8 × 16 box
/// of ground with an oak grown 10 days, a person and rot started a day, by
/// a build with all three (an FVRB checkpoint in it). With what that build
/// gave each on loading it, and three ticks on: the state digest and the
/// engine's hash. (Since rot's 'E' (WO22, 3d76243), its 'D' in these
/// saves is converted on loading: its maggots' rate and clocks are this
/// build's, so the state digest of the one with rot is pinned from that;
/// and since grass's drag and leaves' shelter of the wind (93ffd07) the
/// box runs on as that build runs it, checked by loading it there. Since
/// plants' 'H' (WO25) the state digests of the saves with plants are of a
/// flora with fallen grass and deeper roots, and since rot's 'F' of cells that say how much
/// urine they hold, which is none; the engine's hashes, loaded and
/// three ticks on, are what they were. Three ticks on, all moved with a
/// part-full cell's solid being one slab, bug 74; loaded, they are the same.)
#[allow(dead_code)] // (Only in builds with no parts, or all three.)
fn old_save(name: &str, sum: u64, loaded: (&str, &str), on: (&str, &str)) {
    let fnv = |b: &[u8]| b.iter().fold(0xcbf2_9ce4_8422_2325u64, |h, &x| (h ^ x as u64).wrapping_mul(0x0100_0000_01b3));
    let b = std::fs::read(format!("{}/tests/old-saves/{name}", env!("CARGO_MANIFEST_DIR"))).unwrap();
    assert_eq!(fnv(&b), sum, "{name}: the file as made by 0fdeb9a");
    let mut s = Sandbox::load_bytes_local(&b).unwrap_or_else(|e| panic!("{name}: refused locally: {e}"));
    assert_eq!((s.state_digest().as_str(), s.hash().as_str()), loaded, "{name}: loaded");
    check(&s, name);
    s.step(3);
    assert_eq!((s.state_digest().as_str(), s.hash().as_str()), on, "{name}: 3 ticks on");
    // From a peer: refused, saying why.
    let why = Sandbox::load_bytes(&b).err().unwrap_or_else(|| panic!("{name}: read from a peer"));
    assert!(why.contains("its own length"), "{name}: {why}");
    // Saved again, it is this build's, and reads on either path.
    let mut s = Sandbox::load_bytes_local(&b).unwrap();
    let again = s.save_bytes().unwrap();
    assert_eq!(Sandbox::load_bytes(&again).map(|s| s.state_digest()), Ok(loaded.0.to_string()), "{name}: saved again");
    assert_eq!(Sandbox::load_bytes_local(&again).map(|s| s.state_digest()), Ok(loaded.0.to_string()), "{name}: saved again, locally");
    // Changed or cut, refused by its frame on the local path too.
    for n in [21, 100, b.len() / 2, b.len() - 1] { assert!(Sandbox::load_bytes_local(&b[..n]).is_err(), "{name}: cut to {n}") }
    let mut bad = b.clone();
    *bad.last_mut().unwrap() ^= 1;
    assert!(Sandbox::load_bytes_local(&bad).is_err(), "{name}: a byte changed");
}

#[cfg(not(any(feature = "bodies", feature = "rot", feature = "plants")))]
#[test]
fn an_old_valley_save_opens_locally_as_it_always_did() {
    old_save("valley.fvsb", 0x3a7d_a386_58b8_9106, ("f66601af36ca87d9", "7cf324960c85a1f8"), ("d977b2570732e7df", "76ff406952d41aa5"));
}

#[cfg(all(feature = "bodies", feature = "rot", feature = "plants"))]
#[test]
fn an_old_save_with_people_plants_and_rot_opens_locally_as_it_always_did() {
    // (3 ticks on moved with bug 85: its light grass takes and sends heat in
    // shares; and with the sky's light coming in through the box's sides: was
    // 88c2e5897513afd8, e2e1ab18017892b8. The state digests moved with what a
    // body can't digest, which is part of its state since bodies' version 30,
    // none here; the engine's hashes did not: were d0a5e056884aa6bd,
    // 28e361304e2a61e6. And again, and no engine hash, as more is kept of the
    // grass (its nitrogen), of what rots (hide, urea) and of bodies (landings):
    // were b178c945303e4a4b, 2d0ec585d26145c3.)
    // (3 ticks on is with bug 74 too, a part-full cell's solid being one slab:
    // without it, 2fdaad801bbd179c, 3f9c1025354a29df.)
    // (The state digests moved, and no engine hash, as a body's save says for each
    // body whether it dries: were 674745bec7bb08e6, 3a1224a69bc75f50.)
    old_save("ground-people-plants-rot.fvsb", 0x64eb_cd9a_80f3_6996, ("cfb8ed9b0b92cd8c", "99464c3cf791888c"), ("f8ac516d1eb2e718", "05a870a3ce0af6eb"));
}

/// A valley save made by main at 93ffd07 (an 8 m valley, seed 7, two oaks
/// grown 10 days and the grass beside them lit: its checkpoint an FVS8
/// whose level state holds leaves, `CLF1`, 81 blocks, and noted ground,
/// `CNB1`, 6 coarse cells): it opens on the local path as that build opened
/// it, the same digests loaded and three ticks on; a peer's copy is
/// refused (its checkpoint is from before they held their length). Saved
/// again by this build, it reads on the strict path and the local one alike,
/// and saves back to the same bytes, bit for bit. (Three ticks on is what
/// main gives it since 3591b47 let dug old ground go back to coarse: checked
/// by loading it on d0b9dda.)
#[cfg(all(feature = "bodies", feature = "rot", feature = "plants"))]
#[test]
fn a_valley_saved_with_leaves_and_noted_ground_round_trips() {
    let name = "valley-plants-93ffd07.fvsb";
    // (3 ticks on moved with bug 36, steam in its ground condenses within the
    // tick, with bug 85, its light grass takes and sends heat in shares, and
    // with bug 94, its lit grass lighting only what a flame or a hot solid
    // reaches: was cd949ac4d95532c8, 9da1d4bbf7ff9ab2; and with the lit
    // rule's version 4, its 8 cells alight taking the fuel they hold as what
    // they caught with at their next reaction, and burning in step with what
    // is left: was 9f23789e52b1681d, cf6359662024cb42; and
    // with the sky's light coming into a window through its sides: was
    // 57d939d74637616e, 941ec8da39ac2d01.)
    // (The state digests moved, and no engine hash, as more is kept of the grass
    // (its nitrogen): were 72f94e7a4be48625, 1b0d057d594584ed.)
    // (3 ticks on is with bug 74 too: without it, ce9753b04b3f55cc, ca40e9d81c6742f7.)
    old_save(name, 0x7881_f33c_c80d_3cff, ("8e4a8821b2a69a75", "b13f5b8faca486c0"), ("4301f487bcbfca1d", "2b1450ca89fb1ca7"));
    let b = std::fs::read(format!("{}/tests/old-saves/{name}", env!("CARGO_MANIFEST_DIR"))).unwrap();
    let again = Sandbox::load_bytes_local(&b).unwrap().save_bytes().unwrap();
    for (path, s) in [("strict", Sandbox::load_bytes(&again)), ("local", Sandbox::load_bytes_local(&again))] {
        let mut s = s.unwrap_or_else(|e| panic!("{path}: refused: {e}"));
        assert_eq!(s.save_bytes().as_deref(), Ok(&again[..]), "{path}: saved back bit for bit");
        s.step(3);
        assert_eq!((s.state_digest().as_str(), s.hash().as_str()), ("4301f487bcbfca1d", "2b1450ca89fb1ca7"), "{path}: 3 ticks on");
    }
}

/// The digests of an old valley save in `tests/old-saves/`: the file as
/// made, then loaded by `load`, and 0, 3 and 20 ticks on. (3 and 20 ticks on
/// moved with a part-full cell's solid being one slab, bug 74.)
#[allow(dead_code)] // (Only in builds with all three parts.)
fn old_valley(name: &str, sum: u64, load: fn(&[u8]) -> Result<Sandbox, String>, want: [(&str, &str); 3]) -> Sandbox {
    let fnv = |b: &[u8]| b.iter().fold(0xcbf2_9ce4_8422_2325u64, |h, &x| (h ^ x as u64).wrapping_mul(0x0100_0000_01b3));
    let b = std::fs::read(format!("{}/tests/old-saves/{name}", env!("CARGO_MANIFEST_DIR"))).unwrap();
    assert_eq!(fnv(&b), sum, "{name}: the file as made");
    let mut s = load(&b).unwrap_or_else(|e| panic!("{name}: refused: {e}"));
    let at = s.sim().world.gen.as_ref().map(|g| g.gen.tag().tag);
    let mut got = Vec::new();
    for n in [0, 3, 17] { s.step(n); got.push((s.state_digest(), s.hash())) }
    let got: Vec<(&str, &str)> = got.iter().map(|(a, b)| (a.as_str(), b.as_str())).collect();
    assert_eq!(got, want, "{name} ({:?}): loaded, 3 and 20 ticks on", at.map(|t| String::from_utf8_lossy(&t).into_owned()));
    load(&b).unwrap()
}

/// A valley saved by main at 61157fe, e9c6e32's parent (27 Dec, before
/// grass and leaves had their measured thickness and density): an 8 m
/// valley, seed 7, the dry season, two ticks in, a flame held to the grass
/// at its middle and a cell of grass put beside it, a tick on (an FVS9
/// checkpoint; people, rot and plants built in, none of them started).
/// Grass heated and grass put, beside grass nobody touched, which is made
/// again on loading. Its file says FVG2, as every valley of 13 to 28 Dec
/// does, and can't say it is from before e9c6e32. Told so
/// (`Sandbox::load_bytes_local_before_27_dec`), it opens with the ground
/// and the grass and leaves rows of then (`gen::FVGR`): the state digest
/// and engine hash that build gave it on loading. Three and twenty ticks
/// on are what main gives it: a save of e9c6e32 itself runs on otherwise
/// on main too (the engine's fixes since, and the sky's light coming into a
/// window through its sides; 199657be's below runs on as it
/// did until bug 36, steam in its ground condenses within the tick).
/// Saved again it says FVGR, reads back the same locally, and from a
/// peer: a friend joins it (the host's save on the peer's path) and both
/// step 20 ticks to the same state. Not told, it is today's FVG2: other
/// ground and rows (the same edits on them), as before this change.
#[cfg(all(feature = "bodies", feature = "rot", feature = "plants"))]
#[test]
fn a_valley_saved_before_27_dec_with_touched_grass_opens_as_it_was() {
    use fv_core::substance::table_before_27_dec;
    let name = "valley-touched-grass-61157fe.fvsb";
    let then = [("f17e0e3675b02572", "39dd932d17e9aecb"), ("b75ca9a1589e5748", "35d9cbcecb9728fa"), ("01046acf567a2814", "5b33a7a32822c8df")];
    let mut s = old_valley(name, 0x2e13_c192_417e_8c45, Sandbox::load_bytes_local_before_27_dec, then);
    let w = &s.sim().world;
    assert_eq!(w.gen.as_ref().unwrap().gen.tag().tag, *b"FVGR");
    for k in [GRASS, LEAVES, KINDLING] { assert_eq!(format!("{:?}", w.subs[k as usize]), format!("{:?}", table_before_27_dec()[k as usize]), "run with the rows of then") }
    // The touched grass: the cell heated and the one put, saved as edits.
    let (x, y) = (w.nx / 2, w.ny / 2);
    let z = s.ground(x as i32, y as i32) as usize;
    for at in [[x, y, z], [x + 1, y, z + 1]] { assert_eq!(w.try_idx(at[0], at[1], at[2]).map(|i| w.cells[i].substance), Some(GRASS), "{at:?}") }
    let again = s.save_bytes().unwrap();
    let back = Sandbox::load_bytes_local(&again).unwrap_or_else(|e| panic!("saved again: {e}"));
    assert_eq!((back.state_digest().as_str(), back.hash().as_str(), back.sim().world.gen.as_ref().unwrap().gen.tag().tag), (then[0].0, then[0].1, *b"FVGR"), "saved again, it says FVGR");
    // A peer's FVGR opens too (`GenTag::from_a_peer`): a friend joins it,
    // and the two run on alike.
    let mut host = back;
    let mut joiner = Sandbox::load_bytes(&again).unwrap_or_else(|e| panic!("a peer's FVGR: {e}"));
    assert_eq!(joiner.sim().world.gen.as_ref().unwrap().gen.tag().tag, *b"FVGR");
    assert_eq!((joiner.state_digest(), joiner.hash()), (host.state_digest(), host.hash()), "joined");
    for n in [1, 5, 14] {
        host.step(n);
        joiner.step(n);
        assert_eq!((joiner.state_digest(), joiner.hash()), (host.state_digest(), host.hash()), "{n} ticks on");
    }
    // Not told: today's FVG2, which it can't be told from.
    let b = std::fs::read(format!("{}/tests/old-saves/{name}", env!("CARGO_MANIFEST_DIR"))).unwrap();
    let today = Sandbox::load_bytes_local(&b).unwrap();
    assert_eq!(today.sim().world.gen.as_ref().unwrap().gen.tag().tag, *b"FVG2");
    assert_ne!(today.state_digest(), then[0].0);
}

/// A valley saved by main at 199657be (28 Dec, before WO25's plants landed
/// and soil got poorer with depth): the same 8 m valley, flame and grass
/// put as above (an FVS9 checkpoint, plants' FVPC, none started). It is an
/// FVG2, made again with even soil as then: on the local path and a peer's
/// alike, the state digest and engine hash that build gave it, loaded; three
/// and twenty ticks on are what main gives it (moved with bug 36, steam in
/// its ground condenses within the tick; with bug 135, the air in solid
/// stone at the stone's temperature; and with the sky's light coming into a
/// window through its sides).
#[cfg(all(feature = "bodies", feature = "rot", feature = "plants"))]
#[test]
fn a_valley_saved_before_the_plants_opens_with_its_own_ground() {
    let name = "valley-before-plants-199657be.fvsb";
    let then = [("ec6a434b905daaea", "e8a79abe76a98057"), ("dbc7df93a10267bf", "1a6af502348cc079"), ("5a656847392385ae", "4c007250dc37fe90")];
    for load in [Sandbox::load_bytes_local as fn(&[u8]) -> Result<Sandbox, String>, Sandbox::load_bytes] {
        let s = old_valley(name, 0x6108_4089_4675_f676, load, then);
        let g = &s.sim().world.gen.as_ref().unwrap().gen;
        assert!(g.tag().tag == *b"FVG2" && g.even_soil());
    }
}

/// Finding 3 of the v3 review: a sandbox save's valley is made again on
/// loading from its width and season, so a width past what the page and
/// `Sandbox::generated_in` make (8 to 256 m; 50 000 m overflowed a
/// capacity, 400 m took seconds) or a season past −1 to 1 000 per mille is
/// refused, at once, saying why; the save as made reads.
#[test]
fn a_saved_valley_wider_than_the_page_makes_is_refused() {
    let fnv = |b: &[u8]| b.iter().fold(0xcbf2_9ce4_8422_2325u64, |h, &x| (h ^ x as u64).wrapping_mul(0x0100_0000_01b3));
    let mut a = Sandbox::generated(16, 7).unwrap_or_else(|_| panic!("a valley"));
    a.step(1);
    let bytes = loop { match a.save_bytes() { Ok(b) => break b, Err(_) => { a.step(1); } } };
    // The sandbox's state: its version, the parts, the valley flag, then
    // the width (u32), seed and season (u64 each).
    let parts = bytes[21..].windows(15).position(|w| w[0] == 3 && w[2] == 1 && w[3..7] == 16u32.to_le_bytes() && w[7..15] == 7u64.to_le_bytes()).expect("the sandbox's state");
    let at = 21 + parts + 3;
    let with = |m: u32, dry: i64| {
        let mut b = bytes.clone();
        b[at..at + 4].copy_from_slice(&m.to_le_bytes());
        b[at + 12..at + 20].copy_from_slice(&dry.to_le_bytes());
        let h = fnv(&b[21..]);
        b[13..21].copy_from_slice(&h.to_le_bytes());
        b
    };
    assert!(Sandbox::load_bytes(&with(16, 1_000)).is_ok(), "as saved");
    for (m, dry, says) in [(50_000, 1_000, "m across"), (257, 1_000, "m across"), (7, 1_000, "m across"), (0, 1_000, "m across"), (u32::MAX, 1_000, "m across"), (16, 1_001, "per mille dry"), (16, -2, "per mille dry"), (16, i64::MIN, "per mille dry")] {
        let t = std::time::Instant::now();
        let why = Sandbox::load_bytes(&with(m, dry)).err().unwrap_or_else(|| panic!("{m} m, {dry}: read"));
        assert!(why.contains(says), "{m} m, {dry}: {why}");
        assert!(t.elapsed() < std::time::Duration::from_secs(2), "{m} m: {:?}", t.elapsed());
    }
}

/// The page's own valley, but saved without its levels (fv-core reads such a
/// world from the player's own file, bug 31; the page never makes one, and
/// its tools need the levels): refused, from a peer and from a file.
#[cfg(not(feature = "rot"))]
#[test]
fn a_saved_valley_without_its_levels_is_refused() {
    use fv_core::{checkpoint, sim::Sim};
    let fnv = |b: &[u8]| b.iter().fold(0xcbf2_9ce4_8422_2325u64, |h, &x| (h ^ x as u64).wrapping_mul(0x0100_0000_01b3));
    let mut a = Sandbox::generated(16, 7).unwrap_or_else(|_| panic!("a valley"));
    a.step(1);
    let bytes = loop { match a.save_bytes() { Ok(b) => break b, Err(_) => { a.step(1); } } };
    let real = checkpoint::try_import(&bytes[21..]).unwrap();
    let (w, g) = (&real.world, real.world.gen.as_ref().unwrap());
    let mut bare = Sim::new(g.gen.pool(Default::default(), g.corner, [w.bx, w.by, w.bz], 0), real.sky);
    bare.ext = real.ext.clone();
    let c = checkpoint::export(&bare);
    assert!(checkpoint::try_import_local(&c).is_ok(), "fv-core reads it");
    let mut b = b"FVSB\x01".to_vec();
    b.extend_from_slice(&(c.len() as u64).to_le_bytes());
    b.extend_from_slice(&fnv(&c).to_le_bytes());
    b.extend_from_slice(&c);
    for read in [Sandbox::load_bytes, Sandbox::load_bytes_local] {
        let why = read(&b).err().expect("read a valley without its levels");
        assert!(why.contains("its levels"), "{why}");
    }
}

/// Ask A in the sandbox: a held flame that takes heat out is refused where
/// the page gives it (`heat`), never queued. (`put_box` refuses a cell put
/// at a temperature no cell may have by the same `Command::check`, with a
/// `JsError`, which can't be made off the web.)
#[test]
fn the_page_cannot_queue_a_flame_taking_heat_out() {
    let mut a = Sandbox::new("ground", 16, 16, 16, 1).unwrap_or_else(|_| panic!("a box"));
    a.step(1);
    let h = a.digest();
    assert!(!a.heat(4, 4, 6, -400), "refused");
    a.step(1);
    let mut b = Sandbox::new("ground", 16, 16, 16, 1).unwrap_or_else(|_| panic!("a box"));
    b.step(1);
    assert_eq!(h, b.digest());
    b.step(1);
    assert_eq!(a.digest(), b.digest(), "as if never given");
}

/// A save from before plants' 'C' (45abc34: an oak grown 10 days, rot a
/// day in, no one placed; plants' FVPB, an FVRB checkpoint): it opens on
/// the local path, its columns' light made 'C''s (WO25's conversion), and
/// steps 10 ticks; the digests pinned from that converted load (and rot's
/// 'D' made 'E', WO22's conversion, since 3d76243; 10 ticks on, as grass's
/// drag and leaves' shelter of the wind run since 93ffd07, which can't
/// read plants' 'B' to check: loaded, it is as before; both digests again
/// since plants' 'H', the flora's new fields being part of them, and since rot's 'F',
/// whose cells have two more, none of them set). From a
/// peer, refused (its checkpoint is from before they held their length).
#[cfg(all(feature = "bodies", feature = "rot", feature = "plants"))]
#[test]
fn a_save_from_before_plants_c_opens_converted() {
    let fnv = |b: &[u8]| b.iter().fold(0xcbf2_9ce4_8422_2325u64, |h, &x| (h ^ x as u64).wrapping_mul(0x0100_0000_01b3));
    let b = std::fs::read(format!("{}/tests/old-saves/ground-plants-rot-45abc34.fvsb", env!("CARGO_MANIFEST_DIR"))).unwrap();
    assert_eq!(fnv(&b), 0x6b7f_0de7_818d_5c9a, "the file as made by 45abc34");
    let mut s = Sandbox::load_bytes_local(&b).unwrap_or_else(|e| panic!("refused locally: {e}"));
    assert_eq!(s.flora().map(|f| f.trees.len()), Some(1), "the oak came through");
    let at = s.state_digest();
    check(&s, "converted");
    s.step(10);
    check(&s, "converted, 10 ticks on");
    // (10 ticks on moved with bug 85: its light grass takes and sends heat in
    // shares; and with the sky's light coming in through the box's sides: was
    // 0f525aa85146d835; and with a part-full cell's solid being one slab,
    // bug 74: was 3b7cab6acbfcb81f.)
    // (And both as more is kept of the grass (its nitrogen): were
    // 7b681ef5f365e93f, 4cee1b269bd8580e. Without bug 74, 10 ticks on is
    // 3d9fae39a12682ec.)
    assert_eq!((at.as_str(), s.state_digest().as_str()), ("91d0174f53fb090c", "f94f9d038a6549a5"));
    assert!(Sandbox::load_bytes(&b).err().unwrap().contains("its own length"));
}

/// With nobody living, a build with `lives` writes what one without it
/// writes, byte for byte: CI runs this in both, against the same sums.
#[cfg(all(feature = "bodies", feature = "rot", feature = "plants"))]
#[test]
fn a_save_with_nobody_living_is_the_same_bytes_with_lives_or_without() {
    let mut a = Sandbox::new("ground", 24, 24, 20, 4).unwrap();
    a.step(2);
    a.place_body(4, 4, 19, "person");
    a.walk_to(18, 6, false);
    a.step(15);
    let sums = (format!("{:016x}", fnv(&a.save_bytes().unwrap())), format!("{:016x}", a.digest()));
    // (Moved as more is kept of the grass, of what rots and of bodies, the same
    // with `lives` and without: were f1a96051f843278d, 36f8243d5b26cac8. Without
    // bug 74: e5290f4b5c84e4c1, d1676ca632f6680b.)
    // (And as a body's save says for each body whether it dries; the world's own
    // hash stays: were 56e6211ea2261fa3, 3495467a0e24602f.)
    assert_eq!((sums.0.as_str(), sums.1.as_str()), ("2013f2b93f473fcf", "4544c7b0cae95295"));
}

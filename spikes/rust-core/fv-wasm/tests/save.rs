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

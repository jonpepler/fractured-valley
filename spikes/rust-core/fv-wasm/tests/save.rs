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
    let e = Sandbox::load_bytes(&plain).err().expect("refused");
    assert!(e.contains("no sandbox state"), "{e}");
}

#[cfg(feature = "bodies")]
#[test]
fn a_world_with_people_is_not_saved_yet() {
    let mut a = Sandbox::new("ground", 16, 16, 16, 1).unwrap();
    a.step(1);
    a.place_body(8, 8, 15, "person");
    let before = a.digest();
    assert!(a.save_bytes().is_err(), "refused until WO24's save");
    assert_eq!(a.digest(), before, "nothing changed");
}

//! A roe living by her own mind in the sandbox (WO35, fv-lives): saved and
//! loaded she lives on as she would have, and a save with her in it is read
//! only from the player's own file.
#![cfg(feature = "lives")]

use fv_wasm::sandbox::Sandbox;

fn check(s: &Sandbox) {
    assert_eq!((s.sim().energy_gap(), s.sim().mass_gap()), (0, 0), "books at tick {}", s.sim().world.tick);
    assert!(s.sim().first_impossible().is_none(), "{:?}", s.sim().first_impossible());
}

/// A small valley with a roe in it, an afternoon in June.
fn valley() -> Sandbox {
    let mut a = Sandbox::generated(16, 7).unwrap();
    a.step(2);
    let (x, y, z) = (a.size()[0] as i32 / 2, a.size()[1] as i32 / 2, a.size()[2] as i32 - 1);
    a.place_roe(x, y, z, 1, 170, 16 * 3600);
    a
}

/// Her mind has had its first beat and what she chose is under way; then the copy is the same for
/// 100 ticks, and again over the next beat of her mind.
#[test]
fn a_saved_valley_with_a_roe_lives_on_as_the_original() {
    let mut a = valley();
    a.step(1);
    while a.lives().unwrap().list[0].ticks < 1 { a.step(1); assert!(a.sim().world.tick < 700) }
    for (ahead, on) in [(20, 100), (170, 60)] {
        a.step(ahead);
        let bytes = a.save_bytes().unwrap();
        let mut b = Sandbox::load_bytes_local(&bytes).unwrap();
        assert_eq!(b.lives().map(|l| l.list.len()), Some(1));
        assert!(b.save_bytes().unwrap() == bytes, "saved again, the same bytes");
        assert_eq!(a.digest(), b.digest(), "at the load");
        for t in 0..on {
            a.step(1);
            b.step(1);
            check(&a);
            assert_eq!((a.sim().hash(), a.digest()), (b.sim().hash(), b.digest()), "{t} ticks after the load");
        }
    }
    assert!(a.lives().unwrap().list[0].ticks > 1);
}

#[test]
fn a_peers_save_with_lives_is_refused() {
    let mut a = valley();
    a.step(3);
    let bytes = a.save_bytes().unwrap();
    assert!(Sandbox::load_bytes_local(&bytes).is_ok());
    assert_eq!(Sandbox::load_bytes(&bytes).err().as_deref(), Some("lives from a peer are not read yet"));
}

/// Cut or changed anywhere, a save with a roe in it is refused: the frame's check covers her too.
#[test]
fn a_save_with_lives_damaged_anywhere_is_refused() {
    let mut a = valley();
    a.step(3);
    let bytes = a.save_bytes().unwrap();
    for i in (0..bytes.len()).step_by(bytes.len() / 60 + 1) {
        assert!(Sandbox::load_bytes_local(&bytes[..i]).is_err(), "cut to {i}");
        let mut x = bytes.clone();
        x[i] ^= 0x41;
        assert!(Sandbox::load_bytes_local(&x).is_err(), "byte {i} changed");
    }
}

/// When her body goes her mind does: saved at once or after a tick, the sandbox is as if she had
/// never thought, and a peer may send it. (A four-footed body doesn't yet fall and lie as flesh
/// when it dies, so here it is just taken out.)
#[test]
fn a_mind_goes_with_its_body() {
    for ticks in [0, 1] {
        let mut a = Sandbox::new("ground", 32, 32, 24, 3).unwrap();
        a.step(2);
        a.place_roe(16, 16, 23, 1, 170, 16 * 3600);
        a.place_roe(6, 16, 23, 2, 170, 16 * 3600);
        a.step(20);
        a.bodies_mut().unwrap().list.remove(0);
        a.step(ticks);
        let b = Sandbox::load_bytes_local(&a.save_bytes().unwrap()).unwrap();
        assert_eq!((a.digest(), b.lives().unwrap().list.len()), (b.digest(), 1));
        a.bodies_mut().unwrap().list.clear();
        a.step(ticks);
        let b = Sandbox::load_bytes(&a.save_bytes().unwrap()).unwrap();
        assert!(a.lives().is_none() && b.lives().is_none());
        assert_eq!(a.digest(), b.digest());
    }
}

/// The river of the 100 m valley is over a deer's legs under high banks: none can be put in
/// it, with the reason given, and the meadow beside it will do.
#[test]
fn no_animal_is_put_in_deep_water() {
    let mut a = Sandbox::generated(100, 7).unwrap();
    a.step(1);
    let z = a.size()[2] as i32 - 1;
    // (The middle, 90 cm deep; and its edge, 20 cm.)
    for x in [360, 400] {
        assert!(a.why_no_animal(x, 500).contains("too deep"), "{x}: {}", a.why_no_animal(x, 500));
        assert_eq!(a.place_animal(x, 500, z, "roe deer"), 0);
    }
    assert!(!a.why_no_animal(-1, 500).is_empty());
    assert!(a.lives().is_none());
    assert_eq!(a.why_no_animal(500, 500), "");
    assert!(a.place_animal(500, 500, z, "roe deer") > 0);
}

/// What the page's "animal" tool does: each of the kinds on offer lives; no other kind comes.
#[test]
fn the_page_can_place_each_animal_it_offers() {
    let mut a = Sandbox::new("ground", 32, 32, 24, 3).unwrap();
    assert!(a.living_kinds().contains(r#""animals":["roe deer"]"#), "{}", a.living_kinds());
    assert_eq!(a.place_animal(16, 16, 23, "dragon"), 0);
    assert!(a.lives().is_none() && a.bodies().is_none_or(|b| b.list.is_empty()));
    assert!(a.place_animal(8, 16, 23, "roe deer") > 0 && a.place_animal(24, 16, 23, "roe deer") > 0);
    a.step(5);
    assert_eq!((a.lives().unwrap().list.len(), a.living_now().figures.len()), (2, 2));
    check(&a);
}

//! Plants in the sandbox (WO25's fv-plants, behind the `plants` feature): a
//! tree planted by a click grows over skipped days with the books exact,
//! alongside rot, and the same clicks and skips give the same world.
#![cfg(feature = "plants")]

use fv_wasm::sandbox::Sandbox;

fn check(s: &Sandbox, what: &str) {
    assert_eq!((s.sim().energy_gap(), s.sim().mass_gap()), (0, 0), "{what}: books at tick {}", s.sim().world.tick);
    assert!(s.sim().first_impossible().is_none(), "{what}: impossible at tick {}: {:?}", s.sim().world.tick, s.sim().first_impossible());
}

#[test]
fn a_planted_oak_grows_over_skipped_days() {
    let mut s = Sandbox::new("ground", 24, 24, 24, 3).unwrap();
    s.step(2);
    assert!(s.living_kinds().contains("\"oak\""), "{}", s.living_kinds());
    assert_eq!(s.plant(12, 12, 5, "no such tree"), 0);
    assert!(s.plant(12, 12, 5, "oak") > 0, "an oak on the grass");
    for _ in 0..3 { s.step(1); check(&s, "planted"); }
    let grass0 = s.flora().unwrap().grass_mass(s.sim());
    assert!(s.grow_days(30));
    check(&s, "30 days");
    let f = s.flora().unwrap();
    assert_eq!(f.trees.len(), 1);
    assert!(f.grass_mass(s.sim()) != grass0, "the grass grew or died back");
    for _ in 0..10 { s.step(1); check(&s, "ticks after"); }
}

#[cfg(feature = "rot")]
#[test]
fn plants_and_rot_skip_a_season_together() {
    let mut s = Sandbox::new("ground", 16, 16, 20, 2).unwrap();
    s.step(2);
    s.plant(8, 8, 5, "birch");
    // As the page's "skip a season" does: rot, then plants.
    assert!(s.advance_rot(91.0 * 86_400.0));
    assert!(s.grow_days(91));
    check(&s, "a season");
    assert!(s.flora().unwrap().rot_on, "rot owns decay");
    for _ in 0..5 { s.step(1); check(&s, "after"); }
}

#[test]
fn the_same_plantings_give_the_same_world() {
    let run = || {
        let mut s = Sandbox::new("ground", 16, 16, 20, 1).unwrap();
        s.step(1);
        s.plant(5, 9, 5, "spruce");
        s.plant(10, 4, 5, "hazel");
        s.grow_days(20);
        s.step(3);
        s.hash()
    };
    assert_eq!(run(), run());
}

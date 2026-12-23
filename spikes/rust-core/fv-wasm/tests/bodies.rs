//! People in the sandbox (WO24's fv-body, behind the `bodies` feature): a
//! placed person shows up to be drawn, walks where they're sent, and the
//! books stay exact throughout.
#![cfg(feature = "bodies")]

use fv_wasm::sandbox::Sandbox;

fn check(s: &Sandbox, what: &str) {
    assert_eq!((s.sim().energy_gap(), s.sim().mass_gap()), (0, 0), "{what}: books at tick {}", s.sim().world.tick);
    assert!(s.sim().first_impossible().is_none(), "{what}: impossible at tick {}: {:?}", s.sim().world.tick, s.sim().first_impossible());
}

#[test]
fn a_placed_person_is_drawn_and_walks_where_sent() {
    let mut s = Sandbox::new("ground", 24, 24, 24, 3).unwrap();
    assert!(!s.walk_to(18, 6, false), "no one to send yet");
    s.step(2);
    let id = s.place_body(6, 6, 23, "person");
    let start = s.living_now().figures.iter().find(|f| f.id as u32 == id).expect("the person is drawn").at;
    assert!(s.walk_to(18, 6, false));
    for _ in 0..200 { s.step(1); check(&s, "walking") }
    let l = s.living_now();
    assert_eq!(l.figures.len(), 1);
    let at = l.figures[0].at;
    assert!(at[0] > start[0] + 3.0, "walked towards +x: {start:?} → {at:?}");
    assert!((at[1] - start[1]).abs() < 1.5, "kept to the line: {start:?} → {at:?}");
    // The bytes for the screen carry them.
    assert!(s.living().len() > 60);
}

#[test]
fn the_same_clicks_give_the_same_walk() {
    let run = || {
        let mut s = Sandbox::new("ground", 16, 16, 24, 1).unwrap();
        s.step(1);
        s.place_body(4, 4, 23, "person");
        s.walk_to(12, 10, true);
        for _ in 0..80 { s.step(1); }
        (s.hash(), s.living_now().figures[0].at)
    };
    assert_eq!(run(), run());
}

/// A person who dies lies as flesh, and rot takes it from there, with the
/// books exact all the way.
#[cfg(feature = "rot")]
#[test]
fn a_person_who_dies_lies_as_flesh_and_rots() {
    let mut s = Sandbox::new("ground", 24, 24, 24, 3).unwrap();
    assert!(!s.body_dies(), "no one to die yet");
    s.step(2);
    s.place_body(12, 12, 23, "person");
    for _ in 0..20 { s.step(1); check(&s, "standing") }
    assert!(s.body_dies());
    check(&s, "the death");
    assert!(s.living_now().figures.is_empty(), "no longer drawn standing");
    assert!(!s.body_dies(), "no one left to die");
    let subs = &s.sim().world.subs;
    let flesh = subs.iter().position(|x| x.name == "flesh").expect("flesh joined the table") as u8;
    let n = s.sim().world.cells.iter().filter(|c| c.substance == flesh).count();
    assert!(n > 10, "a body's worth of flesh cells: {n}");
    let tracked = s.rot().expect("rot started").patches.len();
    assert!(tracked >= n, "rot tracks every flesh cell: {tracked} of {n}");
    for _ in 0..10 { s.step(1); check(&s, "rotting ticks") }
    assert!(s.advance_rot(86_400.0 * 3.0));
    check(&s, "three days on");
}

/// In the generated valley, rot is on, but a body lies only on ground
/// held at 10 cm: on ground still at 40 cm the death is refused for now,
/// with nothing changed (the person stands on, the books exact).
#[cfg(feature = "rot")]
#[test]
fn a_death_on_coarse_valley_ground_is_refused_with_nothing_changed() {
    let mut s = Sandbox::generated(16, 7).unwrap();
    s.step(2);
    let (x, y) = (s.sim().world.nx as i32 / 2, s.sim().world.ny as i32 / 2);
    s.place_body(x, y, s.sim().world.nz as i32 - 1, "person");
    for _ in 0..10 { s.step(1); check(&s, "standing") }
    let before = (s.hash(), s.living_now().figures.len());
    assert!(!s.body_dies(), "refused on 40 cm ground");
    assert_eq!((s.hash(), s.living_now().figures.len()), before, "nothing changed");
    for _ in 0..5 { s.step(1); check(&s, "after") }
}

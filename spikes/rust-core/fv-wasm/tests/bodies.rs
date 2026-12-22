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

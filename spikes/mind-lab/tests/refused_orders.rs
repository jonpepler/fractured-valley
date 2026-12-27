//! An order the body can't carry out is refused at once, and the mind is told (`refuse2`).
//!
//! Seen (store `research/mind-lab/runs/water-choice/README.md`, seed 8 with `seenwater`, slot
//! 150): a woman bitten down in the night lay 2.6 km from water with an order to drink for 18
//! hours until she died of thirst. A down body can't walk, so the world did nothing, and it told
//! her mind nothing, so it sent the same order again at every think. The same silence met an
//! order at a thing the world can't find, or can't walk to (not a place, not in sight). Now each
//! is refused (`Outcome::Refused`, the order dropped) the tick it is given. Off, as before.
use fv_mind_lab::wild::sense::{Act, Do, Handle, Outcome};
use fv_mind_lab::wild::world::{Switches, World, DOWN, MAP};

fn sw(on: bool) -> Switches { Switches { refuse2: on, fire: false, predators: false, ..Default::default() } }

/// One tick of `act` for a new body near the map's middle (`down`: with `DOWN` wounds): was it
/// told its order was refused, and what is its act after.
fn once(on: bool, down: bool, act: impl Fn(&World, usize) -> Act) -> (bool, Act) {
    let mut w = World::build(1, sw(on), MAP);
    let i = w.add_body(MAP.0 / 2, MAP.1 / 2, 0, false);
    if down { w.bodies[i].wounds = DOWN; }
    let a = act(&w, i);
    let mut dos: Vec<Option<Do>> = vec![None; w.bodies.len()];
    dos[i] = Some(Do { act: a, say: None });
    w.step(&mut dos, &mut |_, _| None);
    let b = &w.bodies[i];
    (b.outcomes.iter().any(|o| matches!(o, Outcome::Refused(_))), b.act)
}

/// The place furthest from the body: never in reach.
fn far_place(w: &World, i: usize) -> Handle {
    let b = &w.bodies[i];
    let q = (0..w.places.len()).max_by_key(|&q| ((w.places[q].x - b.x) as i64).pow(2) + ((w.places[q].y - b.y) as i64).pow(2)).expect("places");
    w.handle_of_place(q)
}

#[test]
fn a_body_that_is_down_is_told_it_cannot_go_and_drink() {
    for act in [Act::Drink as fn(Handle) -> Act, Act::WalkTo, Act::Eat] {
        let (told, after) = once(true, true, |w, i| act(far_place(w, i)));
        assert!(told && after == Act::Stay, "on, down: {:?} refused {told}, then {after:?}", act(Handle::from_raw(1)));
        let (told, after) = once(false, true, |w, i| act(far_place(w, i)));
        assert!(!told && after != Act::Stay, "off, down: as before, told nothing and the order kept");
        // Not down: the walk starts, nothing refused.
        let (told, after) = once(true, false, |w, i| act(far_place(w, i)));
        assert!(!told && after != Act::Stay, "on, standing: the walk goes");
    }
    let (told, _) = once(true, true, |_, _| Act::Walk { bearing: 1024, secs: 600 });
    assert!(told, "a walk on a bearing too");
}

#[test]
fn an_order_at_something_the_world_cannot_find_is_refused() {
    let lost = |_: &World, _: usize| Act::WalkTo(Handle::from_raw(0x5eed_0000_dead_beef));
    let (told, after) = once(true, false, lost);
    assert!(told && after == Act::Stay, "on: refused, then {after:?}");
    let (told, after) = once(false, false, lost);
    assert!(!told && after != Act::Stay, "off: as before");
    // Another body, out of sight (not a place): can't be walked to.
    let unseen = |w: &World, i: usize| { let _ = i; Act::WalkTo(w.handle_of_body(0)) };
    let mut w = World::build(1, sw(true), MAP);
    let j = w.add_body(MAP.0 / 4, MAP.1 / 4, 0, false);
    let i = w.add_body(MAP.0 * 3 / 4, MAP.1 * 3 / 4, 0, false);
    assert_eq!(j, 0);
    let mut dos: Vec<Option<Do>> = vec![None; w.bodies.len()];
    dos[i] = Some(Do { act: unseen(&w, i), say: None });
    w.step(&mut dos, &mut |_, _| None);
    assert!(w.bodies[i].outcomes.iter().any(|o| matches!(o, Outcome::Refused(_))), "a body far out of sight: refused");
}

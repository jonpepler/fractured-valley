//! The hands (lead note q5f8): `Action::Gather` and `Action::PutDown`, the mind's own acts of taking
//! something into its hands and putting it down. No mind chooses them yet: every run is as before
//! (the pins elsewhere hold), and here a deed that carries one is turned into the body's act.

use fv_mind_lab::long::ck::{Ck, Cx};
use fv_mind_lab::mind::Action;
use fv_mind_lab::wild::bridge::{translate_action, BridgeCfg};
use fv_mind_lab::wild::sense::{Act, Stuff};
use fv_mind_lab::wild::sim::{expand_mode, Sim, Spec, GAME_ARM};
use fv_mind_lab::wild::world::{DAY_S, TICK};

/// Every action is written and read back the same, the hands with their target; an unknown one is
/// refused.
#[test]
fn every_action_is_saved_and_read_back() {
    let all = [Action::Stay, Action::WalkTo { x: 3, y: -4 }, Action::Flee { from_x: 1, from_y: 2, speed: 3 }, Action::Snap { entity: 9 }, Action::Eat { entity: 10 }, Action::Sleep,
        Action::Hold { entity: 11 }, Action::Freeze, Action::Call, Action::Charge { entity: 12, x: 5, y: 6 }, Action::GetUp, Action::Gather { entity: 77 }, Action::PutDown { entity: 78 },
        Action::Light { entity: 79 }, Action::Tend { entity: 80 }];
    for a in all {
        let mut w = Cx::writer(); let mut x = a; x.ck(&mut w);
        let mut r = Cx::reader(w.buf); let mut y = Action::Stay; y.ck(&mut r);
        assert!(!r.bad(), "{a:?}: {:?}", r.error());
        assert_eq!(y, a);
    }
    let mut w = Cx::writer(); w.v(15); let mut r = Cx::reader(w.buf); let mut y = Action::Stay; y.ck(&mut r);
    assert!(r.error().is_some_and(|e| e.contains("unknown action")), "{:?}", r.error());
}

/// Day 1 at noon in the game arm (seed 1): an adult with a thing of `stuff` in view within reach.
fn adult_near(s: &Sim, stuff: Stuff, size: impl Fn(u8) -> bool) -> Option<(usize, u32, fv_mind_lab::wild::sense::Handle)> {
    (0..s.folk.len()).find_map(|i| {
        let b = &s.w.bodies[i];
        if !b.alive || b.wanderer || b.asleep || !s.w.adult(i) { return None; }
        s.folk[i].mental.known.iter().find(|k| k.view && k.id != 0 && k.fixed && k.secs <= 20 && k.look.stuff == stuff && size(k.look.size)).map(|k| (i, k.id, k.h))
    })
}

/// A mind's gather becomes the body's pick-up of that very thing, and a put-down at the larder is
/// putting the load down. A hand at a thing it doesn't know is a stay, never a pick-up or put-down. (A hearth has no name in a
/// mind, `Known::id` 0, so no mind can name one as a target yet: a gap for the fire-tenders' turn.)
#[test]
fn a_deed_with_the_hands_becomes_the_bodys_act() {
    let mut s = Sim::build(&Spec::new(&expand_mode(GAME_ARM), 1, 3));
    let o: Vec<usize> = (0..s.people()).collect();
    let cfg: BridgeCfg = s.setup.bridge.clone();
    // (Over two days from dawn, each case where it first comes up: wood is a stand of dead wood,
    // size 4 or more; the larder is leaf, size 1.)
    let mut done = [false; 2];
    for _ in 0..2 * DAY_S / TICK {
        s.step(1, &o);
        if !done[0] { if let Some((i, id, h)) = adult_near(&s, Stuff::Wood, |z| z >= 4) {
            let f = fv_mind_lab::wild::feed::build(&s.w, i).0;
            assert_eq!(translate_action(&mut s.folk[i].clone(), Action::Gather { entity: id }, &f, &cfg), Act::PickUp(h), "a gather at wood");
            done[0] = true;
        } }
        if !done[1] { if let Some((i, id, _)) = adult_near(&s, Stuff::Leaf, |z| z == 1) {
            let f = fv_mind_lab::wild::feed::build(&s.w, i).0;
            assert_eq!(translate_action(&mut s.folk[i].clone(), Action::PutDown { entity: id }, &f, &cfg), Act::PutDown, "a put-down at the larder");
            done[1] = true;
        } }
        if done.iter().all(|&d| d) { break; }
    }
    let tried = done.iter().filter(|&&d| d).count();
    assert_eq!(tried, 2, "the scene has an adult by wood and by the larder: {done:?}");
    let i = (0..s.folk.len()).find(|&i| s.w.bodies[i].alive && !s.w.bodies[i].asleep && s.w.adult(i)).unwrap();
    let f = fv_mind_lab::wild::feed::build(&s.w, i).0;
    // (It is a stay to the layers after, which may still send the body somewhere.)
    let a = translate_action(&mut s.folk[i], Action::Gather { entity: u32::MAX - 1 }, &f, &cfg);
    assert!(!matches!(a, Act::PickUp(_) | Act::PutDown), "a thing it doesn't know: {a:?}");
}

/// The body needs its feet for both, as for a walk.
#[test]
fn the_hands_need_the_body_standing() {
    assert!(fv_mind_lab::mind::needs_standing(&Action::Gather { entity: 1 }));
    assert!(fv_mind_lab::mind::needs_standing(&Action::PutDown { entity: 1 }));
}

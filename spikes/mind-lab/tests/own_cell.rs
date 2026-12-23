//! `Config::own_cell` (WO26's proposal, 23 Dec): a place or goal on the very cell the body stands
//! on is the place it is at, not a walk. Two places can share a cell's neighbourhood: at one, a
//! mind found the other first as "here", so `hold_goal` kept (or the choice picked) a walk to the
//! cell it stood on. The walk never ended, and a drowsy mind never slept (half the adult animals
//! in WO26's valley). Off by default (on, the stand-in world's pins move); WO26's wildlife has it on.

use fv_mind_lab::fox::found;
use fv_mind_lab::fox::scenarios::SEED;
use fv_mind_lab::fox::sim::{place_node, Sim};
use fv_mind_lab::fox::world::{Place, World};
use fv_mind_lab::mind::{Action, Temperament};
use std::sync::Arc;

/// The valley with a second place, "hollow", on the burrow's cell next to the den, listed after
/// the den, so a fox on the hollow's cell finds the den first as the place it is at, and the
/// burrow (its shelter) is filed under the hollow.
fn hollow_valley() -> World {
    let mut w = World::valley(SEED);
    w.places.insert(1, Place { name: "hollow", x: 8, y: 31, home: false });
    w
}

/// A drowsy, sated fox standing on the hollow's cell, holding the hollow as its goal if `hold`:
/// (action, why) for each tick until it sleeps, at most 20.
fn drowsy_on_hollow(own_cell: bool, hold: bool) -> Vec<(Action, String)> {
    let w = hollow_valley();
    let fox = Arc::new(found::species(&w));
    let mut s = Sim::with_fox(SEED, Temperament::MEDIUM, fox);
    s.w = w;
    s.m.cfg.own_cell = own_cell;
    s.w.foxes[0].x = 8; s.w.foxes[0].y = 31;
    s.w.foxes[0].hunger = 0;
    let hollow = place_node(&s.m, &s.w, "hollow");
    let den = place_node(&s.m, &s.w, "den");
    // (The set-up the bug needs: the den, within a cell, is listed first, so it is "here".)
    assert!(s.m.place_nodes.iter().position(|&p| p == den) < s.m.place_nodes.iter().position(|&p| p == hollow));
    let mut out = vec![];
    for _ in 0..20 {
        if hold { s.m.goal = Some(hollow); }
        // (The fox world has no clock of its own for drowsiness: the body is drowsy, as WO26's
        // animals are at night.)
        s.w.pre_step();
        let mut sense = s.w.sense(0);
        sense.body.drowsy = 1000;
        let a = s.m.live(&sense);
        s.w.post_step(&[a]);
        out.push((a, s.m.last.why.clone()));
        if matches!(a, Action::Sleep) { break; }
    }
    out
}

fn walked_on_the_spot(run: &[(Action, String)]) -> bool { run.iter().any(|(a, _)| matches!(a, Action::WalkTo { x: 8, y: 31 })) }

/// Points 1 and 2: a held goal on the cell underfoot is not "on the way"; the mind is there, and a
/// drowsy one sleeps rather than walking to where it stands.
#[test]
fn a_held_goal_on_the_cell_underfoot_is_here() {
    let run = drowsy_on_hollow(true, true);
    for (a, why) in &run { println!("{a:?}  {why}"); }
    assert!(!walked_on_the_spot(&run), "walked to the cell it stands on: {run:?}");
    assert!(matches!(run.last(), Some((Action::Sleep, _))), "a drowsy fox resting on its goal's cell should sleep: {run:?}");
}

/// Point 3: the den is "here", but the shelter in sight is filed under the hollow, the place on
/// the body's own cell; it is where the fox rests, so the fox sleeps (before, only a shelter filed
/// under "here" counted, and the fox stayed awake on top of its burrow).
#[test]
fn a_shelter_filed_under_the_place_on_my_cell_is_a_rest() {
    let w = hollow_valley();
    let burrow = w.entities.iter().find(|e| e.name == "the burrow").unwrap();
    assert_eq!(w.place_at(burrow.x, burrow.y), Some(w.place_index("hollow")), "the burrow is filed under the hollow");
    let run = drowsy_on_hollow(true, false);
    for (a, why) in &run { println!("{a:?}  {why}"); }
    assert!(!walked_on_the_spot(&run), "{run:?}");
    assert!(matches!(run.last(), Some((Action::Sleep, _))), "a drowsy fox on its burrow's cell should sleep: {run:?}");
}

/// Off (every villager mode and pin has it off), the old rule stands: the fox walks to the cell
/// it is on, every tick.
#[test]
fn off_the_old_rule_stands() {
    let run = drowsy_on_hollow(false, true);
    assert!(run.iter().all(|(a, _)| matches!(a, Action::WalkTo { x: 8, y: 31 })), "{run:?}");
}

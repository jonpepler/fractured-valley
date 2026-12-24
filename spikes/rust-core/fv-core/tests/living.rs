//! The mark that says a cell's plant tissue is alive (`Cell::living`): it
//! travels with saves and hashes, and the engine's physics doesn't read it.

use fv_core::checkpoint;
use fv_core::cell::{Cell, LIT_BIT, LIVING_BIT, SLIPPED_BIT, STEAMED_BIT};
use fv_core::rad::Sky;
use fv_core::scene::valley;
use fv_core::sim::{Command, Scheduled, Sim};
use fv_core::substance::*;
use fv_core::units::*;

/// A small valley whose grass is lit, the grass marked living or not.
fn burning(living: bool) -> Sim {
    let mut v = valley(7, 24, 24, 80);
    let (cx, cy) = (12, 12);
    let gz = v.ground_at(cx, cy) as u16 + 1;
    for c in v.world.cells.iter_mut() { if c.substance == GRASS { c.living = living } }
    let mut sim = Sim::new(v.world, Sky::afternoon());
    for t in 0..60 { sim.schedule(Scheduled { tick: t, peer: 0, seq: 0, command: Command::Heat { x: cx as u16, y: cy as u16, z: gz, energy: joules(500) } }) }
    sim
}

#[test]
fn marks_pack_both_ways() {
    for m in 0..16u8 {
        let mut c = Cell::default();
        c.set_marks(m);
        assert_eq!((c.lit, c.living, c.slipped, c.steamed, c.marks()), (m & LIT_BIT != 0, m & LIVING_BIT != 0, m & SLIPPED_BIT != 0, m & STEAMED_BIT != 0, m));
    }
}

#[test]
fn living_grass_burns_exactly_as_grass_did_and_is_saved() {
    let (mut a, mut b) = (burning(false), burning(true));
    assert_ne!(a.world.hash(), b.world.hash(), "the mark is part of the world's hash");
    let mut both = false;
    for t in 0..160 {
        a.step();
        b.step();
        both |= b.world.cells.iter().any(|c| c.lit && c.living);
        for (i, (p, q)) in a.world.cells.iter().zip(&b.world.cells).enumerate() {
            assert!(*p == Cell { living: false, ..*q }, "tick {t}, cell {i}: {p:?}\n{q:?}");
        }
    }
    assert!(both, "some living grass burnt");
    assert_eq!((b.energy_gap(), b.mass_gap()), (0, 0));
    let back = checkpoint::import(&checkpoint::export(&b));
    assert_eq!(back.world.hash(), b.world.hash(), "a save keeps the marks");
    assert!(back.world.cells.iter().any(|c| c.living));
}

//! The steady light (sun, moon, sky: each part traced every
//! `rad::STEADY_EVERY` ticks and deposited again in between) follows an edit
//! at once. A cell changed between ticks (here grass swapped for a dry twig,
//! as a plant or a player does) gets the light its new contents take up on
//! the very next tick, as a fresh trace of the edited world gives it, not
//! the old contents' cached share: a twig left with the grass's sunlight
//! heated hundreds of kelvin in two ticks and lit.

use fv_core::cell::Cell;
use fv_core::rad::Sky;
use fv_core::sim::Sim;
use fv_core::substance::*;
use fv_core::units::*;
use fv_core::world::World;

fn ground(n: usize, nz: usize) -> World {
    let mut w = World::new(n, n, nz, 1, celsius(15));
    let subs = w.subs.clone();
    let t = celsius(15);
    let (stone, soil, grass) = (Cell::solid_of(STONE, 1000, 2, t, &subs), Cell::solid_of(SOIL, 1000, 150, t, &subs), Cell::solid_of(GRASS, 1000, 900, t, &subs));
    for y in 0..n { for x in 0..n {
        for z in 0..4 { w.set(x, y, z, if z < 2 { stone } else { soil }) }
        w.set(x, y, 4, grass);
    }}
    fv_core::scene::bond_all(&mut w, fv_core::scene::natural_bonds);
    w
}

/// A dry twig of a gram, at `t`.
fn twig(t: Temperature, subs: &[Substance]) -> Cell {
    let mut c = Cell::solid_of(WOOD, 1000, 0, t, subs);
    let full = c.solid_mass().0;
    for p in c.solid.iter_mut() { p.0 = p.0 * 1_000_000 / full }
    c.water = Mass(0);
    c.set_temperature(t, subs);
    c
}

#[test]
fn an_edited_cell_gets_its_own_sunlight_on_the_next_tick() {
    for at in [[0, 12, 4], [23, 13, 4], [12, 12, 4]] {
        let mut sim = Sim::new(ground(24, 16), Sky::afternoon());
        for _ in 0..2 { sim.step() }
        let subs = sim.world.subs.clone();
        let i = sim.world.try_idx(at[0], at[1], at[2]).unwrap();
        let grass = sim.light.incident[i];
        let t = sim.world.get(at[0], at[1], at[2]).gas_temperature();
        sim.world.set(at[0], at[1], at[2], twig(t, &subs));
        // A twin from the edited world with no cache: every part traced.
        let mut fresh = Sim::new(sim.world.clone(), Sky::afternoon());
        sim.step();
        fresh.step();
        let (got, want) = (sim.light.incident[i], fresh.light.incident[i]);
        assert_eq!(got, want, "at {at:?}: the twig's sunlight on the next tick is a fresh trace's (the grass had {grass:?})");
        assert!(got.iter().sum::<i64>() * 10 < grass.iter().sum::<i64>(), "at {at:?}: a twig takes up far less than grass ({got:?} against {grass:?})");
    }
}

#[test]
fn a_save_between_an_edit_and_the_next_tick_carries_on_identically() {
    let mut sim = Sim::new(ground(24, 16), Sky::afternoon());
    for _ in 0..3 { sim.step() }
    let subs = sim.world.subs.clone();
    let t = sim.world.get(0, 12, 4).gas_temperature();
    sim.world.set(0, 12, 4, twig(t, &subs));
    assert!(sim.steady_stale(), "an edit between ticks");
    let mut back = fv_core::checkpoint::import(&fv_core::checkpoint::export(&sim));
    assert_eq!(back.hash(), sim.hash(), "as saved");
    for k in 0..8 {
        sim.step();
        back.step();
        assert!(!sim.steady_stale());
        assert_eq!(back.hash(), sim.hash(), "tick {k} after the import");
    }
}

/// A hook that stands in for physics (rot, the people) marks its writes as
/// the world's own (`Sim::writes_are_physics`); a player's `Put` on the
/// next tick still makes the steady light trace afresh (lead, 23 Dec).
#[test]
fn a_put_after_writes_marked_as_physics_still_retraces() {
    use fv_core::rad::STEADY_PARTS;
    use fv_core::sim::{Command, Fill, Scheduled};
    let mut sim = Sim::new(ground(16, 8), Sky::afternoon());
    for _ in 0..6 { sim.step() }
    // A hook's write, marked as physics: the next tick keeps the cadence.
    let subs = sim.world.subs.clone();
    let soil = Cell::solid_of(SOIL, 1000, 150, celsius(15), &subs);
    sim.world.set(1, 1, 3, soil);
    sim.writes_are_physics();
    sim.step();
    let st = sim.light.steady.as_deref().unwrap();
    assert!((0..STEADY_PARTS).any(|p| st.traced[p] != sim.world.tick - 1), "a write marked as physics keeps the parts taking turns");
    // A player's Put this tick: every part traced afresh.
    sim.schedule(Scheduled { tick: sim.world.tick, peer: 0, seq: 1, command: Command::Put { x: 8, y: 8, z: 6, fill: Fill::Solid { substance: STONE, moisture: 2, bonds: 0 }, t: celsius(15) } });
    sim.step();
    let st = sim.light.steady.as_deref().unwrap();
    for p in 0..STEADY_PARTS { assert_eq!(st.traced[p], sim.world.tick - 1, "part {p} traced on the tick of the Put") }
}

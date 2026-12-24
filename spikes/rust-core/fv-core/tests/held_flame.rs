//! `Command::Heat` holds a flame at ~1 500 K to a cell: it heats what it
//! touches up to the flame's temperature and never past it (lead, 23 Dec).
//! It used to put the whole energy asked into the surface: an 83 mg leaf
//! took 500 J in one tick and reached 3 420 °C (WO31 bugs 6, 16).
use fv_core::cell::{Cell, VOLATILE};
use fv_core::sim::{held_flame, HELD_FLAME};
use fv_core::substance::*;
use fv_core::units::*;
use fv_core::world::World;

fn leaf(mg: i64, t: Temperature, subs: &[Substance]) -> Cell {
    let mut c = Cell::solid_of(LEAVES, 1000, 0, t, subs);
    let full = c.solid_mass().0;
    for p in c.solid.iter_mut() { p.0 = p.0 * mg * 1_000 / full }
    c.water = Mass(0);
    c.set_temperature(t, subs);
    c
}

#[test]
fn a_held_flame_heats_a_tiny_leaf_to_its_own_temperature_and_no_further() {
    let subs = World::new(8, 8, 8, 1, celsius(15)).subs.clone();
    let ask = joules(500);
    let cold = leaf(83, celsius(15), &subs);
    let e = held_flame(&cold, &subs, ask);
    assert!(e.0 < ask.0, "a cold 83 mg leaf can't take 500 J: {} µJ", e.0);
    let mut hot = cold;
    hot.skin += e;
    assert!(hot.surface_temperature(&subs) <= HELD_FLAME, "at most the flame's temperature: {:.0} K", hot.surface_temperature(&subs).0 as f64 / 1e3);
    assert!(hot.surface_temperature(&subs).0 > HELD_FLAME.0 - 1_000, "but up to it: {:.0} K", hot.surface_temperature(&subs).0 as f64 / 1e3);
    assert_eq!(held_flame(&hot, &subs, ask), Energy::ZERO, "nothing at the flame's temperature");
    // A full tuft of grass takes all of it.
    let grass = Cell::solid_of(GRASS, 1000, 0, celsius(15), &subs);
    assert_eq!(held_flame(&grass, &subs, ask), ask, "a tuft takes the whole 500 J");
}

/// A burning leaf shrinks as a whole while its matter leaves from the
/// surface: its core gives up the heat of what it no longer holds at the
/// temperature it had, so a core that only takes heat in (its surface far
/// hotter) never cools. Pricing that heat at the shrunk core's temperature
/// took an 83 mg leaf's core to −104 °C in five ticks (WO31 bug 16).
#[test]
fn a_burning_leafs_core_never_cools_below_its_hot_surface() {
    let subs = World::new(8, 8, 8, 1, celsius(15)).subs.clone();
    let mut c = leaf(83, celsius(15), &subs);
    c.skin += c.skin_capacity(&subs) * Temperature(1_000_000); // its surface ~1 000 °C hotter
    let t = fv_core::tables::tables();
    let mut was = c.solid_temperature(&subs);
    let vol0 = c.solid[VOLATILE];
    for tick in 0..20 {
        if c.surface_temperature(&subs) <= c.solid_temperature(&subs) { break }
        c = fv_core::chem::react_cell(c, &subs, t, celsius(15), 0, 0, 0);
        let now = c.solid_temperature(&subs);
        assert!(now.0 >= was.0, "tick {tick}: the core cooled from {:.1} to {:.1} °C", was.celsius_f64(), now.celsius_f64());
        was = now;
    }
    assert!(c.solid[VOLATILE] < vol0, "it burns (gives off gas)");
}

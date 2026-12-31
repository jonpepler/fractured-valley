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
        // (Its surface no longer hotter by the tick's end, the core gives
        // heat back to it: since a leaf gives off its gas over its residence
        // time, not in five ticks (bug 65), a lone leaf's surface cools to
        // its core within a tick.)
        if c.surface_temperature(&subs) <= now { break }
        assert!(now.0 >= was.0, "tick {tick}: the core cooled from {:.1} to {:.1} °C", was.celsius_f64(), now.celsius_f64());
        was = now;
    }
    assert!(c.solid[VOLATILE] < vol0, "it burns (gives off gas)");
}

/// The golden campfire: four kindling cells and the torch held to them,
/// 250 J a tick for 5 s.
fn campfire_with_torch() -> (fv_core::sim::Sim, Vec<(usize, usize, usize)>) {
    use fv_core::rad::Sky;
    use fv_core::sim::{Command, Scheduled, Sim};
    let s = fv_core::scene::campfire(40, 32);
    let mut sim = Sim::new(s.world, Sky::afternoon());
    for t in 0..100 { for (i, p) in s.torch.iter().enumerate() {
        sim.schedule(Scheduled { tick: t, peer: 0, seq: i as u32, command: Command::Heat { x: p.0 as u16, y: p.1 as u16, z: p.2 as u16, energy: joules(250) } }) } }
    (sim, s.torch)
}

fn lit(sim: &fv_core::sim::Sim) -> usize { sim.world.cells.iter().filter(|c| c.lit).count() }

/// A held flame is a pilot (bug 94). Since fuel warm all through no longer
/// lights itself, the campfire's torch only brought its kindling to about
/// 340 °C, under ignition, and it never lit. The flame it holds is now a
/// pilot in the cells it touches on the ticks it is held, so the fire
/// catches as a lit match would make it.
#[test]
fn a_held_flame_lights_kindling_before_it_is_hot_all_through() {
    let (mut sim, _) = campfire_with_torch();
    for _ in 0..120 { sim.step() }
    assert!(lit(&sim) >= 10, "6 s after a torch was held to the kindling only {} cells are alight", lit(&sim));
}

/// The same heat with no flame (put straight into the kindling's surface,
/// as a hot stone or the sun would give it) warms it to about 340 °C but
/// lights nothing: only a flame, or a surface at ignition, lights fuel.
#[test]
fn the_same_heat_with_no_flame_lights_no_kindling() {
    use fv_core::sim::held_flame;
    let s = fv_core::scene::campfire(40, 32);
    let mut sim = fv_core::sim::Sim::new(s.world, fv_core::rad::Sky::afternoon());
    for t in 0..400 {
        if t < 100 {
            for p in &s.torch {
                let subs = sim.world.subs.clone();
                let c = sim.world.get_mut(p.0, p.1, p.2);
                let e = held_flame(c, &subs, joules(250));
                *c.surface_store(&subs) += e;
            }
            sim.writes_are_physics();
        }
        sim.step();
        assert_eq!(lit(&sim), 0, "tick {t}: heat with no flame lit the kindling");
    }
}

/// The held flame's mark lives only inside its tick: a save made between two
/// ticks of the torch plays on exactly as the run that wasn't saved.
#[test]
fn a_save_between_two_ticks_of_a_torch_plays_on_the_same() {
    let (mut a, _) = campfire_with_torch();
    for _ in 0..50 { a.step() }
    assert!(a.world.cells.iter().all(|c| !c.held_flame), "a held flame's mark outlived its tick");
    let mut b = fv_core::checkpoint::import(&fv_core::checkpoint::export(&a));
    assert_eq!(a.hash(), b.hash());
    for t in 1..=100 {
        a.step();
        b.step();
        assert_eq!(a.hash(), b.hash(), "tick {t} after the save");
    }
    assert!(lit(&b) > 0, "the fire caught after the save");
}

/// A bed of grass, 400 ‰ of a full load at `water` ‰ moisture, on soil, at 15 °C.
fn grass_bed(water: i64) -> fv_core::sim::Sim {
    use fv_core::{cell::Cell, substance::*, world::World};
    let t = celsius(15);
    let mut w = World::new(16, 16, 16, 11, t);
    let subs = w.subs.clone();
    for y in 0..16 { for x in 0..16 {
        for z in 0..2 { w.set(x, y, z, Cell::solid_of(SOIL, 1_000, 100, t, &subs)) }
        w.set(x, y, 2, Cell::solid_of(GRASS, 400, water, t, &subs));
    }}
    fv_core::scene::bond_all(&mut w, fv_core::scene::natural_bonds);
    fv_core::sim::Sim::new(w, fv_core::rad::Sky::afternoon())
}

/// The tick a flame held to one blade of grass (500 J a tick, as the page's
/// ignite tool) for `ticks` ticks first lights anything, if it does in 5 s.
fn lights_after(water: i64, ticks: u64) -> Option<u64> {
    use fv_core::sim::{Command, Scheduled};
    let mut s = grass_bed(water);
    for t in 0..ticks { s.schedule(Scheduled { tick: t, peer: 0, seq: 0, command: Command::Heat { x: 8, y: 8, z: 2, energy: joules(500) } }) }
    (1..=100).find(|_| { s.step(); lit(&s) > 0 })
}

/// A pilot flame lights grass only once the heat in its surface has boiled
/// off the water there (bug 94): a flame held for one tick (0.05 s) leaves
/// half of it, and lights nothing, even in dry grass; two ticks light dry
/// grass. Wet grass has more to boil off, so it lights later.
#[test]
fn a_flame_lights_grass_once_it_has_boiled_off_its_water() {
    assert_eq!(lights_after(80, 1), None, "a flame held one tick to dry grass lit it");
    let dry = lights_after(80, 2).expect("a flame held two ticks to dry grass lit nothing");
    let wet = lights_after(600, 100).expect("a flame held 5 s to wet grass lit nothing");
    let dry_held = lights_after(80, 100).unwrap();
    assert!(dry <= 3, "two ticks of flame lit dry grass only at tick {dry}");
    assert!(wet > dry_held, "wet grass lit at tick {wet}, not later than dry at {dry_held}");
}

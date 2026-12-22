//! The CPU phase slot (`Sim::cpu_phase`): off changes nothing; on, a phase
//! that books what it does keeps the books exact.

use fv_core::cell::Cell;
use fv_core::ledger::Books;
use fv_core::rad::Sky;
use fv_core::sim::Sim;
use fv_core::substance::*;
use fv_core::units::*;
use fv_core::world::World;

fn room() -> World {
    let mut w = World::new(12, 12, 12, 3, celsius(18));
    let stone = Cell::solid_of(STONE, 1000, 2, celsius(18), &w.subs);
    for y in 0..12 { for x in 0..12 { w.set(x, y, 0, stone) } }
    w.set(5, 5, 1, Cell::solid_of(WOOD, 1000, 300, celsius(18), &w.subs));
    w
}

#[test]
fn a_phase_that_does_nothing_changes_nothing() {
    // With no phase the tick is as before (the golden and across-machines
    // tests pin that); a phase that touches nothing must leave the same
    // world too, so the slot itself adds no effect.
    let (mut a, mut b) = (Sim::new(room(), Sky::afternoon()), Sim::new(room(), Sky::afternoon()));
    b.cpu_phase = Some(Box::new(|_: &mut World, _: &mut Books| false));
    for _ in 0..40 { a.step(); b.step() }
    assert_eq!(a.hash(), b.hash());
    assert_eq!(fv_core::checkpoint::export(&a), fv_core::checkpoint::export(&b));
}

#[test]
fn a_phase_that_removes_solid_rebuilds_the_ground() {
    let mut sim = Sim::new(room(), Sky::afternoon());
    sim.step();
    sim.bodies.dirty = false;
    let mut done = false;
    sim.cpu_phase = Some(Box::new(move |w: &mut World, books: &mut Books| {
        if done { return false }
        done = true;
        // Take the wood away, booked as a command taking it out of the world.
        let c = *w.get(5, 5, 1);
        let mut t = fv_core::ledger::Totals::default();
        t.add(&c, &w.subs);
        books.commands -= t.energy();
        books.commands_mass -= t.mass();
        let air = Cell::air(c.gas_temperature(), &w.subs);
        let mut a = air;
        a.gas = c.gas;
        a.energy = c.energy;
        let mut ta = fv_core::ledger::Totals::default();
        ta.add(&a, &w.subs);
        books.commands += ta.energy();
        books.commands_mass += ta.mass();
        w.set(5, 5, 1, a);
        true
    }));
    sim.step();
    assert!(sim.bodies.dirty, "solid vanished: the ground for falling bodies is rebuilt");
    assert_eq!(sim.world.get(5, 5, 1).substance, NONE);
    assert_eq!(sim.energy_gap(), 0);
    assert_eq!(sim.mass_gap(), 0);
}

#[test]
fn a_phase_that_books_its_moves_keeps_the_books_exact() {
    let mut sim = Sim::new(room(), Sky::afternoon());
    // Moves a little CO₂ from one air cell to the next each tick, with the
    // heat it carries (a closed move: nothing crosses the edge).
    sim.cpu_phase = Some(Box::new(|w: &mut World, _books: &mut Books| {
        let k = Gas::CarbonDioxide as usize;
        let (a, b) = ([3usize, 3, 4], [4usize, 3, 4]);
        let m = (w.get(a[0], a[1], a[2]).gas[k].0 / 100).max(0);
        if m == 0 { return false }
        let ca = *w.get(a[0], a[1], a[2]);
        let t = ca.gas_temperature();
        let e = (Mass(m) * GAS_SPECIFIC_HEAT[k]) * t;
        let pa = w.get_mut(a[0], a[1], a[2]);
        pa.gas[k].0 -= m;
        pa.energy -= e;
        let pb = w.get_mut(b[0], b[1], b[2]);
        pb.gas[k].0 += m;
        pb.energy += e;
        false
    }));
    let co2_0 = sim.world.get(4, 3, 4).gas[Gas::CarbonDioxide as usize].0;
    for tick in 0..60 {
        sim.step();
        assert_eq!(sim.energy_gap(), 0, "energy gap at tick {tick}");
        assert_eq!(sim.mass_gap(), 0, "mass gap at tick {tick}");
        assert!(sim.first_impossible().is_none(), "impossible store at tick {tick}");
    }
    assert!(sim.world.get(4, 3, 4).gas[Gas::CarbonDioxide as usize].0 != co2_0, "the phase moved CO₂");
}

#[test]
#[should_panic(expected = "levels")]
fn a_phase_is_refused_with_levels() {
    let mut sim = Sim::new(room(), Sky::afternoon());
    sim.cpu_phase = Some(Box::new(|_: &mut World, _: &mut Books| false));
    let coarse = vec![false; sim.world.cells.len() / fv_core::world::BRICK_CELLS];
    sim.enable_levels(fv_core::levels::Params::default(), &coarse);
}

//! Single booked edits, large and small, keep the books exact and the heat
//! where it belongs (regressions from the second review, 22 Dec).

use fv_core::cell::*;
use fv_core::rad::Sky;
use fv_core::sim::Sim;
use fv_core::substance::*;
use fv_core::units::*;
use fv_core::world::World;
use fv_rot::book::{self, Change, Clock};

fn one(sub: u8, moisture: i64) -> Sim {
    let mut w = World::new(4, 4, 4, 1, celsius(20));
    w.set(1, 1, 1, Cell::solid_of(sub, 1000, moisture, celsius(20), &w.subs));
    Sim::new(w, Sky::NIGHT)
}

fn exact(sim: &Sim) {
    assert_eq!(sim.energy_gap(), 0, "energy gap");
    assert_eq!(sim.mass_gap(), 0, "mass gap");
    assert!(sim.first_impossible().is_none());
}

#[test]
fn a_big_fermentation_on_the_fast_clock_is_exact() {
    let mut sim = one(LEAVES, 1500);
    let ch = Change { respired: 0, fermented: 1_000_000, mineralised: 0, coin: 0 };
    book::edit(&mut sim.world, &mut sim.books, [1, 1, 1], ch, Clock::Local).expect("edit");
    exact(&sim);
}

#[test]
fn every_kind_of_edit_is_exact_on_both_clocks() {
    for clock in [Clock::Local, Clock::Climate] {
        for ch in [
            Change { respired: 50_000, fermented: 0, mineralised: 0, coin: 0 },
            Change { respired: 0, fermented: 500_000, mineralised: 0, coin: 0 },
            Change { respired: 20_000, fermented: 20_000, mineralised: 5_000, coin: 0 },
            Change { respired: 10_000, fermented: 0, mineralised: -3_000, coin: 0 },
        ] {
            let mut sim = one(LEAVES, 1500);
            if book::edit(&mut sim.world, &mut sim.books, [1, 1, 1], ch, clock).is_some() { exact(&sim) }
        }
    }
}

#[test]
fn the_heat_that_leaves_is_the_leaving_matters_share() {
    let sim = one(LEAVES, 0);
    let c = *sim.world.get(1, 1, 1);
    let subs = &sim.world.subs;
    let e = (c.skin.0 + c.solid_energy.0) as i128;
    let cap = c.solid_capacity(subs).0 as i128;
    let sh = subs[LEAVES as usize].specific_heat.0;
    // Rot removes the volatile part: its share of the heat, to a µJ.
    for dm in [c.solid[VOLATILE].0, c.solid[VOLATILE].0 / 2, 1_000] {
        let want = e * (dm as i128 * sh as i128) / cap;
        let got = book::sensible(&c, subs, dm, sh) as i128;
        assert!((got - want).abs() <= 1, "dm {dm}: {got} vs {want}");
    }
    // Never more than the solid holds, whatever is asked.
    assert!(book::sensible(&c, subs, c.solid_mass().0 * 10, sh) as i128 <= e);
}

#[test]
fn a_tiny_residue_reads_its_real_temperature() {
    let mut sim = one(LEAVES, 0);
    let c = sim.world.get_mut(1, 1, 1);
    // A 2 mg leaf residue at 20 °C.
    let t = celsius(20);
    *c = Cell::solid_of(LEAVES, 1, 0, t, &World::new(1, 1, 1, 1, t).subs);
    let c = *sim.world.get(1, 1, 1);
    let read = fv_rot::mean_solid_temperature(&c, &sim.world.subs);
    assert!((read.0 - t.0).abs() < 1_000, "{} vs {}", read.0, t.0);
}

#[test]
fn a_slump_that_thins_a_cell_past_the_engines_5_percent_line_keeps_it_cool() {
    // Flesh is opaque until its solid is under 5 % of the cell; then the
    // engine sizes its surface layer by Rothermel's share, far smaller. The
    // surface heat must be shared out again, or it reads thousands of
    // degrees and the engine sets the carcass alight.
    let t = celsius(20);
    let mut w = World::new(4, 4, 4, 1, t);
    let (flesh, _) = fv_rot::subs::add_local(&mut w.subs);
    w.set(1, 1, 0, Cell::solid_of(flesh, 900, 500, t, &w.subs));
    w.set(1, 1, 1, Cell::solid_of(flesh, 250, 500, t, &w.subs));
    let mut sim = Sim::new(w, Sky::NIGHT);
    assert!(sim.world.get(1, 1, 1).opaque(&sim.world.subs));
    assert!(fv_rot::book::settle(&mut sim.world, &mut sim.books, [1, 1, 1], [1, 1, 0], 100, 250, fv_rot::book::Clock::Local));
    let c = *sim.world.get(1, 1, 1);
    assert!(!c.opaque(&sim.world.subs), "thinned past the line");
    let ts = c.surface_temperature(&sim.world.subs);
    assert!((ts.0 - t.0).abs() < celsius(1).0 - celsius(0).0, "surface at {:.1} °C", ts.celsius_f64());
    assert_eq!(sim.energy_gap(), 0);
    assert_eq!(sim.mass_gap(), 0);
}

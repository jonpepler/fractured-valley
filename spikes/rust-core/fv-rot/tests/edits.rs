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
    let ch = Change { respired: 0, fermented: 1_000_000 * CELL_VOLUME_ML / 1_000, mineralised: 0, coin: 0 };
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

/// Fluid the remains can't hold fills the soil under them, then the four
/// sides alike, to a few µg; a side with less room takes what it can and the
/// others share the rest (bug 42: it all went to −x first).
#[test]
fn fluid_from_remains_runs_to_all_sides_alike() {
    use fv_core::substance::SOIL;
    let t = celsius(15);
    // The water each side took, −x, +x, −y, +y, and what went under.
    let run = |over: i64, wet: u32, damp_side: Option<[usize; 2]>, wall: bool| {
        let mut w = World::new(5, 5, 6, 1, t);
        let (flesh, _) = fv_rot::subs::add_local(&mut w.subs);
        let subs = w.subs.clone();
        for x in 0..5 { for y in 0..5 { for z in 0..4 { w.set(x, y, z, Cell::solid_of(SOIL, 1000, wet as _, t, &subs)) } } }
        if let Some([x, y]) = damp_side { for z in 0..4 { let mut c = *w.get(x, y, z); c.water.0 = c.water_capacity(&subs).0 * if wall { 7 } else { 6 } / 10; c.set_temperature(t, &subs); w.set(x, y, z, c) } }
        let mut c = Cell::solid_of(flesh, 150, 2_300, t, &subs);
        c.water.0 = book::tissue_holds(&c, &subs) + over;
        c.set_temperature(t, &subs);
        w.set(2, 2, 4, c);
        let was = w.clone();
        let mut sim = Sim::new(w, Sky::NIGHT);
        let out = book::seep(&mut sim.world, [2, 2, 4]);
        exact(&sim);
        let took = |x: usize, y: usize| (0..4).map(|z| sim.world.get(x, y, z).water.0 - was.get(x, y, z).water.0).sum::<i64>();
        let sides = [took(1, 2), took(3, 2), took(2, 1), took(2, 3)];
        assert_eq!(sides.iter().sum::<i64>() + took(2, 2), out);
        (sides, took(2, 2), out)
    };
    // (An odd microgram at most for each of up to four rounds of sharing.)
    let lots = 700_000_000 * CELL_VOLUME_ML / 1_000 + 1;
    let alike = |v: &[i64]| v.iter().max().unwrap() - v.iter().min().unwrap() <= 4;
    // More than the soil under it takes, but less than all five columns.
    let (sides, under, out) = run(lots, 150, None, false);
    eprintln!("700 g over, soil 150 ‰ wet: {under} µg under, {sides:?} to the sides");
    assert!(out == lots && under > 0 && sides[0] > 0 && alike(&sides), "{sides:?}");
    // −y nearly full: it takes what it can, the others the rest alike.
    let (sides, _, out) = run(lots, 150, Some([2, 1]), false);
    eprintln!("the same with -y nearly full: {sides:?}");
    assert!(out == lots && sides[2] > 0 && sides[2] < sides[0] && alike(&[sides[0], sides[1], sides[3]]), "{sides:?}");
    // −y full: none there.
    let (sides, _, _) = run(lots, 150, Some([2, 1]), true);
    assert!(sides[2] == 0 && alike(&[sides[0], sides[1], sides[3]]), "{sides:?}");
    // A drop goes under.
    assert_eq!(run(100, 150, None, false).0, [0; 4]);
}

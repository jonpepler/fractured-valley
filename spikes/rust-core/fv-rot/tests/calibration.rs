//! Rot rates against the field: one-year litterbags at constant temperature
//! and ideal moisture (decomposition note §3).

use fv_core::cell::Cell;
use fv_core::rad::Sky;
use fv_core::sim::Sim;
use fv_core::substance::*;
use fv_core::units::*;
use fv_core::world::World;
use fv_rot::kin::DAY_MS;
use fv_rot::*;

/// k = −ln(dry mass left / start) per year, for a bag of `sub` held at `t_c`.
fn bag(sub: u8, moisture: i64, t_c: i64, years: i64) -> f64 {
    let mut w = World::new(4, 4, 4, 1, celsius(t_c));
    w.set(1, 1, 1, Cell::solid_of(sub, 1000, moisture, celsius(t_c), &w.subs));
    let mut sim = Sim::new(w, Sky::NIGHT);
    let mut rot = Rot::new();
    assert!(rot.adopt(&sim, [1, 1, 1]));
    let m0 = sim.world.get(1, 1, 1).solid_mass().0 as f64;
    rot.advance(&mut sim, years * 365 * DAY_MS + years * DAY_MS / 4);
    assert_eq!(sim.energy_gap(), 0);
    assert_eq!(sim.mass_gap(), 0);
    rot.check(&sim).unwrap();
    let m1 = sim.world.get(1, 1, 1).solid_mass().0 as f64;
    -(m1 / m0).ln() / years as f64
}

#[test]
fn leaf_litter_follows_zhang_2008_at_three_temperatures() {
    for t in [5, 15, 25] {
        let k = bag(LEAVES, 1500, t, 1);
        let zhang = 0.0376 * t as f64 + 0.0819;
        eprintln!("{t} °C: k {k:.3}/yr, Zhang {zhang:.3}");
        assert!((k / zhang - 1.0).abs() < 0.25, "{t} °C: k {k:.3} vs {zhang:.3}");
    }
}

#[test]
fn wood_rots_slowly_and_only_when_wet() {
    let k15 = bag(WOOD, 600, 15, 3);
    eprintln!("wet wood at 15 °C: k {k15:.4}/yr");
    // Harmon et al. 1986: temperate logs 0.003–0.52 yr⁻¹, most 0.01–0.1.
    assert!((0.01..0.1).contains(&k15));
    let dry = bag(WOOD, 150, 15, 3);
    assert!(dry < k15 / 10.0, "dry wood (15 % moisture) barely rots: {dry:.5}");
}

#[test]
fn frozen_litter_does_not_rot() {
    assert!(bag(LEAVES, 1500, -10, 1) < 1e-4);
}

#[test]
fn live_grass_does_not_rot() {
    // WO25's rule: live grass holds 1 200 ‰ of its dry mass as water.
    let live = bag(GRASS, 1_200, 20, 1);
    eprintln!("live grass at 20 °C: k {live:.4}/yr");
    assert!(live < 0.01, "live grass stays");
    // Known gap (raised with WO25): dead grass read from water alone is
    // either air-dry (too dry to rot) or wet (and then reads as live), so
    // standing dead grass never rots until dead mass is held explicitly.
}

#[test]
fn thatch_falling_into_soil_rots_as_litter() {
    // WO25 drops dead grass into the top soil cell as organic matter.
    let t = celsius(15);
    let mut w = World::new(4, 4, 4, 1, t);
    w.set(1, 1, 1, Cell::solid_of(SOIL, 1000, 250, t, &w.subs));
    let mut sim = Sim::new(w, Sky::NIGHT);
    let mut rot = Rot::new();
    rot.adopt(&sim, [1, 1, 1]);
    let thatch = 2_000_000; // 2 g of dead grass
    sim.world.get_mut(1, 1, 1).solid[fv_core::cell::VOLATILE].0 += thatch;
    sim.books.commands_mass += thatch as i128;
    sim.books.commands += (Mass(thatch) * sim.world.subs[SOIL as usize].volatile_chemical).0 as i128;
    rot.advance(&mut sim, DAY_MS);
    let p = rot.patches[&[1, 1, 1]].work();
    assert!(p.pool[fv_rot::LIT_M] + p.pool[fv_rot::LIT_S] > thatch * 9 / 10, "thatch arrives as litter, not humus: {p:?}");
    rot.advance(&mut sim, 365 * DAY_MS);
    rot.check(&sim).unwrap();
    let p = rot.patches[&[1, 1, 1]].work();
    eprintln!("thatch a year on at 15 °C: litter {} µg of {thatch}", p.pool[fv_rot::LIT_M] + p.pool[fv_rot::LIT_S]);
    assert!(p.pool[fv_rot::LIT_M] + p.pool[fv_rot::LIT_S] < thatch / 2, "and rots within a year");
}

#[test]
fn live_roots_in_soil_never_rot_but_dead_ones_do() {
    // WO25: a soil cell holds live roots, reserves and seeds the plant layer
    // counts; rot must leave them alone, and rot them once they die.
    use fv_core::cell::VOLATILE;
    let t = celsius(15);
    let mut w = World::new(4, 4, 4, 1, t);
    w.set(1, 1, 1, Cell::solid_of(SOIL, 1000, 250, t, &w.subs));
    let mut sim = Sim::new(w, Sky::NIGHT);
    let mut rot = Rot::new();
    rot.adopt(&sim, [1, 1, 1]);
    let grow = |sim: &mut Sim, dm: i64| {
        sim.world.get_mut(1, 1, 1).solid[VOLATILE].0 += dm;
        sim.books.commands_mass += dm as i128;
        sim.books.commands += (Mass(dm) * sim.world.subs[SOIL as usize].volatile_chemical).0 as i128;
    };
    // 3 g of roots grow and the plant layer says so; 1 g of thatch falls.
    let roots = 3_000_000;
    rot.set_live([1, 1, 1], roots, &sim);
    grow(&mut sim, roots + 1_000_000);
    rot.advance(&mut sim, 365 * DAY_MS);
    rot.check(&sim).unwrap();
    let p = rot.patches[&[1, 1, 1]].work();
    eprintln!("after a year: live {} µg (of {roots}), litter {} µg", p.pool[fv_rot::LIVE], p.pool[fv_rot::LIT_M] + p.pool[fv_rot::LIT_S]);
    assert_eq!(p.pool[fv_rot::LIVE], roots, "live roots don't rot");
    // The roots die: they become litter and start to rot.
    rot.set_live([1, 1, 1], 0, &sim);
    rot.advance(&mut sim, 365 * DAY_MS);
    rot.check(&sim).unwrap();
    assert_eq!(sim.energy_gap(), 0);
    assert_eq!(sim.mass_gap(), 0);
    let p = rot.patches[&[1, 1, 1]].work();
    assert_eq!(p.pool[fv_rot::LIVE], 0);
    assert!(sim.world.get(1, 1, 1).solid[VOLATILE].0 < 56_000_000 + roots, "dead roots rot");
}

#[test]
fn roots_that_grew_before_rot_was_on_are_kept_live() {
    use fv_core::cell::VOLATILE;
    let t = celsius(15);
    let mut w = World::new(4, 4, 4, 1, t);
    let mut soil = Cell::solid_of(SOIL, 1000, 250, t, &w.subs);
    soil.solid[VOLATILE].0 += 3_000_000; // 3 g of live roots already there
    w.set(1, 1, 1, soil);
    let mut sim = Sim::new(w, Sky::NIGHT);
    let mut rot = Rot::new();
    // Not adopted yet: set_live adopts it and labels the roots live at once.
    rot.set_live([1, 1, 1], 3_000_000, &sim);
    rot.advance(&mut sim, 365 * DAY_MS);
    rot.check(&sim).unwrap();
    assert_eq!(rot.patches[&[1, 1, 1]].work().pool[fv_rot::LIVE], 3_000_000);
    // And a fire taking some matter doesn't take it from the live roots.
    sim.world.get_mut(1, 1, 1).solid[VOLATILE].0 -= 1_000_000;
    sim.books.commands_mass -= 1_000_000;
    sim.books.commands -= (Mass(1_000_000) * sim.world.subs[SOIL as usize].volatile_chemical).0 as i128;
    rot.advance(&mut sim, DAY_MS);
    rot.check(&sim).unwrap();
    assert_eq!(rot.patches[&[1, 1, 1]].work().pool[fv_rot::LIVE], 3_000_000);
}

//! Mist: drops evaporating into dry air take their latent heat from the
//! gas, and never more than the gas's sensible heat pays for.
use fv_core::cell::Cell;
use fv_core::chem::react_cell;
use fv_core::substance::*;
use fv_core::rad::Sky;
use fv_core::sim::Sim;
use fv_core::tables::tables;
use fv_core::units::*;
use fv_core::world::World;

/// A cell holding almost no air (a hundredth of its fresh air, as a pore or
/// a nearly emptied cell) but plenty of drops, in air far below saturation:
/// evaporating half the shortfall would take more latent heat than the gas
/// holds. It evaporates only what its sensible heat pays for, and its gas
/// stays at or above 0 K.
#[test]
fn mist_evaporation_never_chills_gas_below_absolute_zero() {
    let subs = table();
    let t = Temperature(300_000);
    let mut c = Cell::air(t, &subs);
    for k in 0..GASES { c.gas[k] = Mass(c.gas[k].0 / 100) }
    c.gas[Gas::Vapour as usize] = Mass(0);
    let drops = 5 * CELL_VOLUME_ML; // (5 mg a litre)
    c.gas[Gas::Droplets as usize] = Mass(drops);
    c.set_temperature(t, &subs);
    let sensible = (c.energy - c.latent()).0;
    // Without the cap, evaporation would want far more latent heat than that.
    let sat = tables().saturated_at(t).saturating_mul(c.gas_volume_ml(&subs)) / 1_000;
    assert!((Mass((sat / 2).min(drops)) * LATENT_HEAT_VAPOUR).0 > sensible, "the case must be one the cap decides");
    let after = react_cell(c, &subs, tables(), t, 0, 0, 0);
    assert!(after.energy.0 >= after.latent().0, "gas below 0 K: energy {} µJ, latent {} µJ", after.energy.0, after.latent().0);
    assert!(after.gas[Gas::Vapour as usize].0 > 0, "some drops still evaporate");
    let mass = |c: &Cell| c.gas[Gas::Vapour as usize].0 + c.gas[Gas::Droplets as usize].0;
    assert_eq!(mass(&after), mass(&c), "water is neither made nor lost");
}

/// Mist among grass blades settles on them (WO25: on a clear night the air
/// in a full grass cell cools to the blades and its damp turns to mist
/// there). Drops fall at their Stokes speed (~3 mm/s) onto the quarter of the
/// blades' surface that faces up: a tuft holding its mist in saturated air
/// loses some of it to the blades each tick, as water on them, at about that
/// rate; the water and the heat are kept exactly; mist in open air settles on
/// nothing.
#[test]
fn mist_among_blades_settles_on_them_as_water() {
    let subs = table();
    let t = celsius(8);
    let sat = |c: &Cell| tables().saturated_at(t).saturating_mul(c.gas_volume_ml(&subs)) / 1_000;
    let wet = |base: Cell| {
        let mut c = base;
        c.gas[Gas::Vapour as usize] = Mass(sat(&c));
        c.gas[Gas::Droplets as usize] = Mass(2_000);
        c.set_temperature(t, &subs);
        c
    };
    let tuft = wet(Cell::solid_of(GRASS, 1_000, 1_200, t, &subs));
    let water = |c: &Cell| c.gas[Gas::Vapour as usize].0 + c.gas[Gas::Droplets as usize].0 + c.water.0;
    let after = react_cell(tuft, &subs, tables(), t, 0, 0, 0);
    let settled = tuft.gas[Gas::Droplets as usize].0 - after.gas[Gas::Droplets as usize].0;
    assert_eq!(water(&after), water(&tuft), "water is neither made nor lost");
    assert_eq!(after.thermal().0, tuft.thermal().0, "nor heat");
    // The rate: drops × v × (A/4) × tick / V.
    let want = 2_000.0 * 3e-3 * (tuft.inner_surface_mm2(&subs) as f64 * 1e-6 / 4.0) * 0.05 / (tuft.gas_volume_ml(&subs) as f64 * 1e-6);
    eprintln!("a full tuft's mist: {settled} µg of 2 000 settled in a tick (expected ~{want:.0})");
    assert!(settled > 0 && (settled as f64 - want).abs() <= 0.1 * want + 1.0, "{settled} µg settled, not ~{want:.0}");
    let air = wet(Cell::air(t, &subs));
    let after = react_cell(air, &subs, tables(), t, 0, 0, 0);
    assert_eq!(after.gas[Gas::Droplets as usize], air.gas[Gas::Droplets as usize], "open air: nothing to settle on");
}

/// Drops settle on no surface above boiling: twigs that fall at 900 °C into misty air stay dry.
/// (Each took in a microgram or so, liquid at 900 °C.)
#[test]
fn drops_do_not_settle_on_red_hot_twigs() {
    let t = celsius(15);
    for hot in [90, 110, 900] {
        let mut w = World::new(8, 8, 8, 1, t);
        let subs = w.subs.clone();
        let mut twigs = Cell::solid_of(KINDLING, 1000, 0, celsius(hot), &subs);
        twigs.gas = Cell::solid_of(KINDLING, 1000, 0, t, &subs).gas;
        twigs.gas[Gas::Droplets as usize] = Mass(100_000);
        twigs.energy = twigs.gas_capacity() * t + twigs.latent();
        w.set(3, 3, 0, twigs);
        let mut sim = Sim::new(w, Sky::NIGHT);
        sim.step();
        let c = sim.world.get(3, 3, 0);
        assert_eq!((sim.energy_gap(), sim.mass_gap(), sim.first_impossible()), (0, 0, None), "at {hot} °C");
        assert_eq!(c.water.0 > 0, hot < 100, "at {hot} °C they hold {} µg", c.water.0);
    }
}

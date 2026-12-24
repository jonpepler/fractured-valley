//! Mist: drops evaporating into dry air take their latent heat from the
//! gas, and never more than the gas's sensible heat pays for.
use fv_core::cell::Cell;
use fv_core::chem::react_cell;
use fv_core::substance::*;
use fv_core::tables::tables;
use fv_core::units::*;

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
    c.gas[Gas::Droplets as usize] = Mass(5_000);
    c.set_temperature(t, &subs);
    let sensible = (c.energy - c.latent()).0;
    // Without the cap, evaporation would want far more latent heat than that.
    let sat = tables().saturated_at(t).saturating_mul(c.gas_volume_ml(&subs)) / 1_000;
    assert!((Mass((sat / 2).min(5_000)) * LATENT_HEAT_VAPOUR).0 > sensible, "the case must be one the cap decides");
    let after = react_cell(c, &subs, tables(), t, 0, 0, 0);
    assert!(after.energy.0 >= after.latent().0, "gas below 0 K: energy {} µJ, latent {} µJ", after.energy.0, after.latent().0);
    assert!(after.gas[Gas::Vapour as usize].0 > 0, "some drops still evaporate");
    let mass = |c: &Cell| c.gas[Gas::Vapour as usize].0 + c.gas[Gas::Droplets as usize].0;
    assert_eq!(mass(&after), mass(&c), "water is neither made nor lost");
}

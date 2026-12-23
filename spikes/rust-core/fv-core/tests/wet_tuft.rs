//! A wet tuft in hot dry air must not freeze by evaporating (WO31 bug 14).
//! Evaporating cools the surface, and a cooler surface holds less vapour;
//! a step sized by the room the air had at the starting temperature took
//! 17.7 mg from a 66 mg tuft and left its surface at −254 °C.
use fv_core::cell::Cell;
use fv_core::rad::Sky;
use fv_core::sim::Sim;
use fv_core::substance::*;
use fv_core::units::*;
use fv_core::world::World;

#[test]
fn a_wet_tuft_in_a_hot_dry_pocket_does_not_freeze() {
    let t = celsius(15);
    let mut w = World::new(8, 8, 8, 1, t);
    let subs = w.subs.clone();
    for y in 0..8 { for x in 0..8 { for z in 0..4 { w.set(x, y, z, Cell::solid_of(SOIL, 1000, 150, t, &subs)) } } }
    // An air cell at 49 °C in the soil's top layer, holding a 66 mg wet tuft.
    let hot = Temperature(celsius(49).0 + 100);
    let mut c = Cell::air(hot, &subs);
    c.substance = GRASS;
    c.solid = [Mass(50142), Mass(13191), Mass(2652)];
    c.water = Mass(27892);
    c.set_temperature(hot, &subs);
    w.set(3, 3, 3, c);
    let mut sim = Sim::new(w, Sky::afternoon());
    for tick in 0..20 {
        sim.step();
        let c = *sim.world.get(3, 3, 3);
        let ts = c.surface_temperature(&subs).celsius_f64();
        assert!(ts > 0.0, "tick {tick}: the tuft's surface fell to {ts:.1} °C ({c:?})");
        assert_eq!(sim.first_impossible().map(|i| format!("{i:?}")), None, "tick {tick}");
        assert_eq!((sim.energy_gap(), sim.mass_gap()), (0, 0), "books at tick {tick}");
    }
    assert!(sim.world.get(3, 3, 3).water.0 < 27892, "the tuft must still dry");
}

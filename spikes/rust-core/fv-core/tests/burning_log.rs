//! A burning log's heart gets its heat through the wood: nothing takes it out to the hotter face.

use fv_core::cell::Cell;
use fv_core::rad::Sky;
use fv_core::scene::{bond_all, natural_bonds};
use fv_core::sim::Sim;
use fv_core::substance::*;
use fv_core::units::*;
use fv_core::world::World;

/// A flame beside a log leaned over it as over grass: for half the time the log's face "took back"
/// the cooling the air in it gives it. But a log's face isn't cooled by the air in its pores, which
/// goes with its core; so the core paid, uphill, some 20 J a tick, and after an hour's burning lay
/// at −200 °C under a face at 670 °C (`fv-soak`: a campfire left for 56 minutes).
#[test]
fn a_burning_logs_heart_is_not_chilled_by_its_face() {
    let t = celsius(15);
    let mut w = World::new(8, 8, 8, 1, t);
    let subs = w.subs.clone();
    for y in 0..8 { for x in 0..8 { w.set(x, y, 0, Cell::solid_of(STONE, 1000, 2, t, &subs)) } }
    // Dry logs side by side, glowing on the outside: the middle one still only warm within, those
    // round it alight all through.
    let log = |within: i64| { let mut c = Cell::solid_of(WOOD, 400, 0, celsius(within), &subs); c.skin = c.skin_capacity(&subs) * celsius(650); c };
    for y in 2..5 { for x in 2..5 { w.set(x, y, 1, log(if (x, y) == (3, 3) { 150 } else { 500 })) } }
    bond_all(&mut w, natural_bonds);
    let mut sim = Sim::new(w, Sky::NIGHT);
    for tick in 0..600 {
        sim.step();
        assert_eq!((sim.energy_gap(), sim.mass_gap(), sim.first_impossible()), (0, 0, None), "tick {tick}");
        // (All that touches its heart is hotter: it can only warm.)
        let heart = sim.world.get(3, 3, 1).solid_temperature(&subs);
        assert!(heart > celsius(145), "tick {tick}: it is at {:.0} °C within, from 150", heart.celsius_f64());
    }
}

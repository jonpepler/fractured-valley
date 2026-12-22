//! Tufts of grass far smaller than a cell's worth, wet and dry, in sunlight:
//! no store may go negative and the books stay exact. A wet tuft of a few
//! milligrams once took off in one tick all the water its surface held,
//! about twice the heat that surface had, and its surface energy went
//! negative within two ticks.

use fv_core::cell::Cell;
use fv_core::rad::Sky;
use fv_core::sim::Sim;
use fv_core::substance::*;
use fv_core::units::*;
use fv_core::world::World;

/// A tuft of `mg` milligrams of grass holding `moisture` per mille of its
/// mass as water, with the cell's pores full of fresh air, at `t`.
fn tuft(mg: i64, moisture: i64, t: Temperature, subs: &[Substance]) -> Cell {
    let mut c = Cell::solid_of(GRASS, 1000, moisture, t, subs);
    let full = c.solid_mass().0;
    let want = mg * 1_000;
    for p in c.solid.iter_mut() { p.0 = p.0 * want / full }
    c.water = Mass(c.solid_mass().0 * moisture / 1_000);
    c.set_temperature(t, subs);
    c
}

#[test]
fn tiny_tufts_of_grass_stay_possible_and_the_books_exact() {
    let mut w = World::new(16, 16, 8, 1, celsius(18));
    let subs = w.subs.clone();
    let t = celsius(18);
    for y in 0..16 { for x in 0..16 { for z in 0..4 { w.set(x, y, z, Cell::solid_of(SOIL, 1000, 150, t, &subs)) } } }
    for y in 0..16 { for x in 0..16 { w.set(x, y, 4, Cell::air(t, &subs)) } }
    // Wet (1 200 ‰) and dry (150 ‰) tufts of 1, 4 and 16 mg, apart from each other.
    for (i, mg) in [1, 4, 16].into_iter().enumerate() {
        w.set(2 + 5 * i, 3, 4, tuft(mg, 1_200, t, &subs));
        w.set(2 + 5 * i, 11, 4, tuft(mg, 150, t, &subs));
    }
    let mut sim = Sim::new(w, Sky::afternoon());
    for tick in 0..300 {
        sim.step();
        assert_eq!(sim.first_impossible(), None, "impossible store at tick {tick}");
        assert_eq!((sim.energy_gap(), sim.mass_gap()), (0, 0), "books at tick {tick}");
    }
}

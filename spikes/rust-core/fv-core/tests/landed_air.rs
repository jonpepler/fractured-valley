//! A falling piece that settles back into the grid takes the air where it
//! lands into its pores only up to what they hold at the open air's
//! density; the rest moves on into open cells round it. A solid with no
//! pore room (iron, dense stone) keeps none: a landed iron block used to
//! keep a whole cell's air, 1.2 g in 0 ml (WO31 bug 12, fv-soak
//! `landed_block_keeps_air_in_no_pore_space`).

use fv_core::cell::Cell;
use fv_core::rad::Sky;
use fv_core::sim::Sim;
use fv_core::substance::*;
use fv_core::units::*;
use fv_core::world::World;

#[test]
fn a_landed_iron_block_holds_no_air_and_the_books_stay_exact() {
    for sub in [IRON, STONE] {
        let (n, nz) = (8, 16);
        let mut w = World::new(n, n, nz, 1, celsius(15));
        let subs = w.subs.clone();
        let t = celsius(15);
        let (stone, soil, grass) = (Cell::solid_of(STONE, 1000, 2, t, &subs), Cell::solid_of(SOIL, 1000, 150, t, &subs), Cell::solid_of(GRASS, 1000, 900, t, &subs));
        for y in 0..n { for x in 0..n {
            for z in 0..4 { w.set(x, y, z, if z < 2 { stone } else { soil }) }
            w.set(x, y, 4, grass);
        }}
        fv_core::scene::bond_all(&mut w, fv_core::scene::natural_bonds);
        // A bonded 2×2×3 block in the air, three cells above the grass.
        let block = Cell::solid_of(sub, 1000, 0, celsius(40), &subs);
        for z in 8..11 { for y in 1..3 { for x in 1..3 { w.set(x, y, z, block) } } }
        fv_core::scene::bond_all(&mut w, fv_core::scene::natural_bonds);
        let mut sim = Sim::new(w, Sky::afternoon());
        let mut fell = false;
        for tick in 0..60 {
            sim.step();
            assert_eq!((sim.energy_gap(), sim.mass_gap()), (0, 0), "substance {sub}: books at tick {tick}");
            assert_eq!(sim.first_impossible().map(|i| format!("{i:?}")), None, "substance {sub}: tick {tick}");
            if sim.bodies.in_flight() { fell = true }
            for (i, c) in sim.world.cells.iter().enumerate() {
                if c.substance == sub && c.gas_volume_ml(&subs) == 0 {
                    assert_eq!(c.gas_mass().0, 0, "substance {sub}, tick {tick}: cell {i} has no pore room but holds {} µg of gas", c.gas_mass().0);
                }
            }
        }
        assert!(fell, "substance {sub}: the block fell");
    }
}

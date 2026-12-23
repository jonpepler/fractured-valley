//! A seedling's twig in sunlight must not overheat and burn (WO19 repro,
//! store `wip/wo19/plants-impossible-repro.rs`, browser smoke test red).
//!
//! Cause: a 1 g twig in a WOOD cell is permeable "fine fuel" to the engine,
//! whose skin is Rothermel's heating share of its heat capacity; with
//! WOOD's σ (60/m, a log) that share is ~0.05 %, so sunlight heated the twig
//! hundreds of kelvin a tick (fastest at the box edge, open to the side
//! sky), it ignited, and pyrolysis drove its skin negative. Thin tree wood
//! is now KINDLING (σ 700/m, WOOD's composition and heat), see
//! `fv_plants::tree::wood_substance`.

use fv_core::cell::Cell;
use fv_core::rad::Sky;
use fv_core::sim::Sim;
use fv_core::substance::*;
use fv_core::units::celsius;
use fv_core::world::World;
use fv_plants::flora::Flora;
use fv_plants::species::OAK;

/// The sandbox's "ground" scene (fv-wasm `sandbox::flat`): stone, soil and
/// a grass top at z = 4.
fn ground(nx: usize, ny: usize, nz: usize, seed: u64) -> World {
    let mut w = World::new(nx, ny, nz, seed, celsius(15));
    let subs = w.subs.clone();
    let t = celsius(15);
    let stone = Cell::solid_of(STONE, 1000, 2, t, &subs);
    let soil = Cell::solid_of(SOIL, 1000, 150, t, &subs);
    let grass = Cell::solid_of(GRASS, 1000, 900, t, &subs);
    let top = 4.min(w.nz.saturating_sub(4));
    for y in 0..w.ny { for x in 0..w.nx {
        for z in 0..top { w.set(x, y, z, if z + 2 < top { stone } else { soil }) }
        w.set(x, y, top, grass);
    }}
    fv_core::scene::bond_all(&mut w, fv_core::scene::natural_bonds);
    w
}

fn sound(sim: &Sim, what: &str) {
    assert!(sim.first_impossible().is_none(), "{what}: impossible store {:?}", sim.first_impossible());
    assert_eq!(sim.energy_gap(), 0, "{what}: energy gap");
    assert_eq!(sim.mass_gap(), 0, "{what}: mass gap");
}

#[test]
fn seedlings_at_the_box_edge_stay_possible() {
    let spots = [(0, 12), (23, 13), (22, 13), (23, 0), (12, 23), (23, 23), (12, 12), (1, 1)];
    for &(x, y) in &spots {
        for pre in [2u32, 7, 20] {
            let mut sim = Sim::new(ground(24, 24, 16, 1), Sky::afternoon());
            for _ in 0..pre { sim.step() }
            // As the sandbox makes its flora.
            let mut flora = Flora::new(&sim, sim.world.seed, 100);
            flora.step_days = 7;
            flora.light_ticks = 4;
            let what = format!("oak at ({x},{y}) after {pre} ticks");
            flora.plant_tree(&mut sim, x, y, OAK).expect("planted");
            for t in 0..3 { sim.step(); sound(&sim, &format!("{what}, tick {t} after planting")) }
            flora.grow_days(&mut sim, 91);
            sound(&sim, &format!("{what}, after 91 days"));
            for t in 0..60 { sim.step(); sound(&sim, &format!("{what}, tick {t} after growing")) }
            // The seedling's stem is still there, as kindling or wood.
            let s = sim.world.get(x, y, 4);
            assert!(matches!(s.substance, KINDLING | WOOD) && s.solid_mass().0 > 0, "{what}: the seedling's stem burnt ({})", s.substance);
        }
    }
}

/// WO22's and WO31's repro: no growth step at all, just planting and
/// ticking. Every species at edge spots, 60 ticks in afternoon sun.
#[test]
fn a_fresh_seedling_survives_its_first_minutes_in_sun() {
    for species in 0..fv_plants::species::SPECIES.len() as u8 {
        for &(x, y) in &[(23usize, 13usize), (0, 12), (6, 0), (12, 12)] {
            let mut sim = Sim::new(ground(24, 24, 16, 1), Sky::afternoon());
            sim.step();
            let mut flora = Flora::new(&sim, sim.world.seed, 100);
            let what = format!("species {species} at ({x},{y})");
            flora.plant_tree(&mut sim, x, y, species).expect("planted");
            for t in 0..60 { sim.step(); sound(&sim, &format!("{what}, tick {t} after planting")) }
            let s = sim.world.get(x, y, 4);
            assert!(s.water.0 > 0, "{what}: the stem is dry");
        }
    }
}

/// Grass doesn't spread into a sealed pocket under a floating tuft (WO31 bug 14's setup).
#[test]
fn grass_does_not_spread_into_a_sealed_pocket() {
    let v = fv_core::scene::valley(5, 12, 12, 1_200);
    let mut world = v.world;
    // Dig the top soil cell under a grass tuft (before the books start): the
    // tuft floats over an air pocket.
    let probe = Sim::new(world.clone(), Sky::afternoon());
    let c = Flora::new(&probe, 5, 150).columns.into_iter().find(|c| c.has_grass(&probe.world) && c.soil >= 3).expect("a grassed column");
    let top = c.soil_at(0);
    let t = world.get(top[0], top[1], top[2]).gas_temperature();
    let subs = world.subs.clone();
    world.set(top[0], top[1], top[2], Cell::air(t, &subs));
    let mut sim = Sim::new(world, Sky::afternoon());
    let mut flora = Flora::new(&sim, 5, 150);
    flora.grow_days(&mut sim, 200);
    assert_eq!(sim.world.get(top[0], top[1], top[2]).substance, NONE, "grass grew into the sealed pocket");
    assert_eq!(sim.energy_gap(), 0);
    assert_eq!(sim.mass_gap(), 0);
    assert!(sim.first_impossible().is_none());
}

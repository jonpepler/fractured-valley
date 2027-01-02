//! Plants over a hard winter: frozen ground gives them no water, but isn't dry; and frozen
//! grass stays frozen through a day of the growth clock.
use fv_core::cell::*;
use fv_core::rad::Sky;
use fv_core::sim::Sim;
use fv_core::substance::*;
use fv_core::units::{celsius, Mass, Temperature};
use fv_core::world::World;
use fv_plants::calendar::Climate;
use fv_plants::flora::Flora;
use fv_weather::Lyneham;

/// A meadow on `soil` cells of moist soil.
fn meadow(n: usize, soil: usize, t: Temperature) -> Sim {
    let mut w = World::new(n, n, 24, 11, t);
    let subs = w.subs.clone();
    for y in 0..n { for x in 0..n {
        for z in 0..2 { w.set(x, y, z, Cell::solid_of(STONE, 1_000, 2, t, &subs)) }
        for z in 2..2 + soil { w.set(x, y, z, Cell::solid_of(SOIL, 1_000, 150, t, &subs)) }
        w.set(x, y, 2 + soil, Cell::solid_of(GRASS, 436, 1_100, t, &subs));
    }}
    Sim::new(w, Sky::afternoon())
}
fn exact(sim: &Sim, what: &str) { assert_eq!((sim.energy_gap(), sim.mass_gap(), sim.first_impossible()), (0, 0, None), "{what}") }
fn grass_g_m2(f: &Flora, sim: &Sim) -> i64 { f.live_grass_mass(sim) / 1_000_000 * 100 / (sim.world.nx * sim.world.ny) as i64 }

/// From 1 December 1962, 120 days: as much live grass comes through on ground that follows the
/// winter down into frost as on ground held at 0.5 °C, as the engine had it before ice.
#[test]
fn a_meadow_comes_through_a_hard_winter_on_frozen_ground() {
    for soil in [3, 8] {
        let run = |least: i64| {
            let mut sim = meadow(16, soil, celsius(6));
            let mut f = Flora::new(&sim, 7, 100);
            f.climate = Climate::lyneham();
            f.day = 234;
            let mut frozen = 0;
            for day in 334..334 + 120 {
                let d = Lyneham::on(day);
                let air = Temperature(celsius(0).0 + d.air_mc.max(least));
                assert!(sim.relax_to_weather(air, fv_core::tables::tables().saturated_at(air) * d.rel_humidity_permille / 1_000, 86_400_000));
                frozen += (sim.world.get(8, 8, 1 + soil).ice.0 > 0) as i32;
                f.grow_days(&mut sim, 1);
            }
            exact(&sim, "the end of March");
            (grass_g_m2(&f, &sim), frozen)
        };
        let (frost, held) = (run(i64::MIN), run(500));
        eprintln!("{soil} cells of soil: {} g/m² of live grass after {} days of frozen ground; {} on ground kept from frost", frost.0, frost.1, held.0);
        assert!(frost.1 > 30 && held.1 == 0, "{frost:?} {held:?}");
        assert!(frost.0 * 100 >= held.0 * 95, "{} g/m² against {}", frost.0, held.0);
    }
}

/// Grass frozen at −10 °C, on frozen ground: after a day of the growth clock, still at −10 °C,
/// with its ice; and what an animal would find of water in it is as in grass unfrozen.
#[test]
fn a_plant_day_leaves_frozen_grass_frozen() {
    let t = celsius(-10);
    let freeze = |sim: &mut Sim| {
        let subs = sim.world.subs.clone();
        for c in sim.world.cells.iter_mut().filter(|c| c.water.0 > 0) { (c.ice, c.water) = (c.water, Mass(0)); c.set_temperature(t, &subs) }
        sim.books = fv_core::ledger::Books::open(&sim.world);
    };
    let mut sim = meadow(8, 4, t);
    let wet = fv_plants::food::edible(&sim.world, 0, 0, 8, 8);
    freeze(&mut sim);
    assert_eq!(fv_plants::food::edible(&sim.world, 0, 0, 8, 8), wet, "frozen, as much to eat, as moist");
    let mut f = Flora::new(&sim, 7, 100);
    f.climate = Climate::lyneham();
    f.day = 265; // 1 January 1963
    let ice = |s: &Sim| s.world.cells.iter().map(|c| c.ice.0).sum::<i64>();
    let before = ice(&sim);
    f.grow_days(&mut sim, 1);
    exact(&sim, "a day");
    for c in sim.world.cells.iter().filter(|c| c.has_solid()) {
        let now = c.solid_temperature(&sim.world.subs);
        assert!((now.0 - t.0).abs() <= 2 && c.water.0 == 0, "{now:?} {c:?}");
    }
    assert!(ice(&sim) * 100 >= before * 95, "{before} µg of ice, then {}", ice(&sim));
}

//! Wet wood or stone put in above boiling: their pore water stays liquid
//! under its own vapour's pressure and boils only as fast as the vapour
//! leaves. Saturation was "unlimited" from 100 °C up, so the whole excess
//! heat flashed into the pores in one tick: 5.3 g of vapour in a stone's
//! 10 ml (530 g/L), its gas near 0 K in wet wood (WO31 soak:
//! `hot_stone_traps_its_flashed_vapour`, `wet_wood_above_boiling_freezes_its_gas`).
use fv_core::cell::Cell;
use fv_core::rad::Sky;
use fv_core::sim::Sim;
use fv_core::substance::*;
use fv_core::units::*;
use fv_core::world::World;

/// A soil ground 8³ with one wet cell of `what` at 150 °C in its top layer.
pub fn hot_wet(what: u8, water_permille: i64) -> Sim {
    let t = celsius(15);
    let mut w = World::new(8, 8, 8, 1, t);
    let subs = w.subs.clone();
    for y in 0..8 { for x in 0..8 { for z in 0..4 { w.set(x, y, z, Cell::solid_of(SOIL, 1000, 150, t, &subs)) } } }
    w.set(3, 3, 3, Cell::solid_of(what, 1000, water_permille, celsius(150), &subs));
    Sim::new(w, Sky::afternoon())
}

fn stays_physical(mut sim: Sim, what: &str) {
    let subs = sim.world.subs.clone();
    let water0 = sim.world.get(3, 3, 3).water.0;
    assert!(water0 > 0, "{what} starts wet");
    for tick in 0..40 {
        sim.step();
        assert_eq!(sim.first_impossible().map(|i| format!("{i:?}")), None, "{what}, tick {tick}");
        assert_eq!((sim.energy_gap(), sim.mass_gap()), (0, 0), "{what}: books at tick {tick}");
        for c in &sim.world.cells {
            let gas: i64 = c.gas.iter().map(|m| m.0).sum();
            if gas == 0 { continue }
            let ml = c.gas_volume_ml(&subs).max(1);
            // At most the vapour saturating at 150 °C (2.4 g/L), with air.
            assert!(gas / ml <= 4_000, "{what}, tick {tick}: {gas} µg of gas in {ml} ml");
            assert!(c.gas_temperature().0 > celsius(5).0, "{what}, tick {tick}: gas at {:.1} °C", c.gas_temperature().celsius_f64());
        }
    }
    assert!(sim.world.get(3, 3, 3).water.0 < water0, "{what} still dries");
}

#[test]
fn wet_wood_put_in_at_150_c_boils_without_flashing() { stays_physical(hot_wet(WOOD, 150), "wood") }

#[test]
fn wet_stone_put_in_at_150_c_boils_without_flashing() { stays_physical(hot_wet(STONE, 2), "stone") }

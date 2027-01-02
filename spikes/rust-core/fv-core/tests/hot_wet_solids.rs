//! Wet wood or stone put in above boiling: their pore water stays liquid
//! under its own vapour's pressure and boils only as fast as the vapour
//! leaves. Saturation was "unlimited" from 100 °C up, so the whole excess
//! heat flashed into the pores in one tick: 5.3 g of vapour in a stone's
//! 10 ml (530 g/L), its gas near 0 K in wet wood (WO31 soak:
//! `hot_stone_traps_its_flashed_vapour`, `wet_wood_above_boiling_freezes_its_gas`).
use fv_core::cell::Cell;
use fv_core::rad::Sky;
use fv_core::sim::{Command, Fill, Scheduled, Sim};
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

/// A soil ground with one cell of `what` put on it by a tool, with its damp, at `hot` °C.
fn put_on_soil(what: u8, damp: u16, hot: i64) -> Sim {
    let t = celsius(15);
    let mut w = World::new(8, 8, 8, 1, t);
    let subs = w.subs.clone();
    for y in 0..8 { for x in 0..8 { for z in 0..4 { w.set(x, y, z, Cell::solid_of(SOIL, 1000, 150, t, &subs)) } } }
    let mut sim = Sim::new(w, Sky::NIGHT);
    let fill = Fill::Solid { substance: what, moisture: damp, bonds: 0 };
    sim.schedule(Scheduled { tick: 0, peer: 0, seq: 1, command: Command::Put { x: 3, y: 3, z: 4, fill, t: celsius(hot) } });
    sim.step();
    assert_eq!(sim.world.get(3, 3, 4).substance, what, "it was put there");
    sim
}

/// Bug 10: matter put in hotter than water's critical point comes dry, whatever its usual damp,
/// so its pores never fill with steam at hundreds of grams a litre. Just under it, it's wet.
#[test]
fn matter_put_in_past_the_critical_point_is_dry() {
    for (what, damp) in [(STONE, 2), (SOIL, 150), (BRICK, 10), (WOOD, 120)] {
        assert!(put_on_soil(what, damp, 370).world.get(3, 3, 4).water.0 > 0, "substance {what} at 370 °C");
        assert_eq!(put_on_soil(what, damp, 375).world.get(3, 3, 4).water.0, 0, "substance {what} at 375 °C");
        let mut sim = put_on_soil(what, damp, 900);
        let subs = sim.world.subs.clone();
        for tick in 1..60 {
            assert_eq!((sim.energy_gap(), sim.mass_gap(), sim.first_impossible()), (0, 0, None), "substance {what}, tick {tick}");
            for c in sim.world.cells.iter().filter(|c| c.substance == what && c.solid_temperature(&subs) > celsius(374)) {
                let ml = c.gas_volume_ml(&subs).max(1);
                assert!(c.gas[Gas::Vapour as usize].0 / ml <= 10_000, "substance {what}, tick {tick}: {} µg of steam in {ml} ml", c.gas[Gas::Vapour as usize].0);
            }
            sim.step();
        }
    }
}

/// Bug 108: a stone that lands in water so hot that what its pores would take in leaves it past
/// water's critical point takes none; the water goes round it. A cooler one fills its pores.
#[test]
fn a_stone_too_hot_to_be_wet_takes_no_water_in_as_it_lands() {
    let t = celsius(15);
    for (hot, wet) in [(900, false), (400, false), (300, true), (60, true)] {
        let mut w = World::new(8, 8, 12, 1, t);
        let subs = w.subs.clone();
        for y in 0..8 { for x in 0..8 { for z in 0..2 {
            w.set(x, y, z, if z == 0 || x == 0 || y == 0 || x == 7 || y == 7 { Cell::solid_of(STONE, 1000, 2, t, &subs) } else { Cell::puddle(CELL_MM * 6 / 10, t, &subs) })
        } } }
        w.set(3, 3, 5, Cell::solid_of(STONE, 1000, 0, celsius(hot), &subs));
        let mut sim = Sim::new(w, Sky::NIGHT);
        let mut landed = false;
        for tick in 0..60 {
            let before = landed;
            sim.step();
            assert_eq!((sim.energy_gap(), sim.mass_gap(), sim.first_impossible()), (0, 0, None), "{hot} °C, tick {tick}");
            let c = *sim.world.get(3, 3, 1);
            if c.substance != STONE { continue }
            landed = true;
            if !before { assert_eq!(c.water.0 > 0, wet, "at {hot} °C it holds {} mg of water as it lands", c.water.0 / 1_000) }
            assert!(c.water.0 == 0 || c.solid_temperature(&subs) <= celsius(374), "{hot} °C, tick {tick}: liquid at {:.0} °C", c.solid_temperature(&subs).celsius_f64());
        }
        assert!(landed, "the stone at {hot} °C went into the pool's bottom");
        assert!(sim.bodies.water_displaced > 0, "{hot} °C: the water went round it");
    }
}

/// A wide block that lands on a puddle in a pan goes into the grid, hot or not: the water under
/// its middle has a way out past the rest of it. (Too hot to take it in, it found no place, and
/// lay on the water at 890 °C for good.)
#[test]
fn a_wide_hot_block_on_a_puddle_finds_its_place() {
    let t = celsius(15);
    for (sub, hot) in [(BRICK, 900), (BRICK, 300), (WOOD, 600), (STONE, 900), (IRON, 15)] {
        let mut w = World::new(12, 12, 14, 1, t);
        let subs = w.subs.clone();
        for y in 0..12 { for x in 0..12 { for z in 0..3 {
            let pan = z == 2 && (3..8).contains(&x) && (3..8).contains(&y);
            w.set(x, y, z, if pan { Cell::puddle(CELL_MM / 5, t, &subs) } else { Cell::solid_of(STONE, 1000, 2, t, &subs) })
        } } }
        let block: Vec<[usize; 3]> = (0..18).map(|i| [4 + i % 3, 4 + i / 3 % 3, 5 + i / 9]).collect();
        for q in &block { w.set(q[0], q[1], q[2], Cell::solid_of(sub, 1000, 0, celsius(hot), &subs)) }
        for q in &block { w.get_mut(q[0], q[1], q[2]).bonds = [1, 2, 4].iter().enumerate().map(|(a, bit)| { let mut r = *q; r[a] += 1; if block.contains(&r) { *bit } else { 0 } }).sum() }
        let mut sim = Sim::new(w, Sky::NIGHT);
        for tick in 0..60 {
            sim.step();
            assert_eq!((sim.energy_gap(), sim.mass_gap(), sim.first_impossible()), (0, 0, None), "substance {sub} at {hot} °C, tick {tick}");
        }
        assert!(sim.bodies.pieces.is_empty(), "substance {sub} at {hot} °C: {} pieces still loose", sim.bodies.pieces.len());
        assert_eq!(sim.world.get(5, 5, 2).substance, sub, "it stands in the pan");
    }
}

/// Matter that air blows through can't seal water in: put in above boiling, it is dry.
#[test]
fn airy_matter_put_in_above_boiling_is_dry() {
    for what in [GRASS, LEAVES, KINDLING, MOSS] {
        for (hot, wet) in [(99, true), (101, false), (300, false)] {
            let c = *put_on_soil(what, 500, hot).world.get(3, 3, 4);
            assert_eq!(c.water.0 > 0, wet, "substance {what} at {hot} °C holds {} mg of water", c.water.0 / 1_000);
        }
    }
}

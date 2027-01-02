//! The plants tell the engine which leaves are alive (`Cell::living`), so
//! that only those hold their water back.

use fv_core::cell::Cell;
use fv_core::rad::Sky;
use fv_core::sim::Sim;
use fv_core::substance::*;
use fv_core::units::celsius;
use fv_core::world::World;
use fv_plants::flora::Flora;
use fv_plants::grass::{DEAD_MOISTURE, LIVE_MOISTURE};
use fv_plants::species::BIRCH;

#[test]
fn green_grass_and_a_living_crown_are_marked_and_straw_and_litter_are_not() {
    let t = celsius(12);
    let mut w = World::new(16, 16, 40, 3, t);
    let subs = w.subs.clone();
    for y in 0..16 { for x in 0..16 {
        for z in 0..2 { w.set(x, y, z, Cell::solid_of(STONE, 1_000, 2, t, &subs)) }
        for z in 2..8 { w.set(x, y, z, Cell::solid_of(SOIL, 1_000, 150, t, &subs)) }
        // A third green, a third straw, a third under litter.
        let c = match x % 3 { 0 => Cell::solid_of(GRASS, 500, LIVE_MOISTURE, t, &subs), 1 => Cell::solid_of(GRASS, 500, DEAD_MOISTURE, t, &subs), _ => Cell::solid_of(LEAVES, 200, 300, t, &subs) };
        w.set(x, y, 8, c);
    }}
    let mut sim = Sim::new(w, Sky::afternoon());
    let mut f = Flora::new(&sim, 5, 170);
    f.plant_tree(&mut sim, 7, 7, BIRCH).expect("planted");
    f.grow_days(&mut sim, 10);
    assert_eq!((sim.energy_gap(), sim.mass_gap()), (0, 0));
    let count = |sim: &Sim, sub: u8, living: bool| sim.world.cells.iter().filter(|c| c.substance == sub && c.living == living).count();
    assert!(count(&sim, GRASS, true) > 60 && count(&sim, GRASS, false) > 40, "green {} and straw {}", count(&sim, GRASS, true), count(&sim, GRASS, false));
    let crown = f.trees[0].claimed_cells(&sim.world);
    for (i, c) in sim.world.cells.iter().enumerate() {
        if c.substance == LEAVES { assert_eq!(c.living, crown.contains(&i), "leaves in cell {i}: living only in the crown") }
        if !matches!(c.substance, GRASS | LEAVES) { assert!(!c.living, "cell {i} isn't leaf") }
    }
    assert!(count(&sim, LEAVES, true) > 0);
    // Dead, its leaves lose the mark.
    f.trees[0].alive = false;
    f.mark_living(&mut sim);
    assert_eq!(count(&sim, LEAVES, true), 0);
}

/// A pulse of the live clock moves water up into the grass, with that water's
/// heat and no more. (Until 24 December 2026 it also rounded each soil cell
/// down to a whole millikelvin and gave the grass the rest: about 3 J a
/// pulse, which dried it several times too fast.)
#[test]
fn a_live_pulse_brings_the_grass_no_heat_but_the_waters() {
    let t = celsius(16);
    let mut w = World::new(8, 8, 16, 11, t);
    let subs = w.subs.clone();
    for y in 0..8 { for x in 0..8 {
        for z in 0..2 { w.set(x, y, z, Cell::solid_of(STONE, 1_000, 2, t, &subs)) }
        for z in 2..10 { w.set(x, y, z, Cell::solid_of(SOIL, 1_000, 200, t, &subs)) }
        w.set(x, y, 10, Cell::solid_of(GRASS, 436, 1_000, t, &subs));
    }}
    let mut sim = Sim::new(w, Sky::NIGHT);
    let mut f = Flora::new(&sim, 7, 170);
    // Off the round numbers it starts at.
    for _ in 0..40 { sim.step() }
    let mut tally = fv_plants::live::LiveTally::default();
    let (mut drank, mut quiet) = (0, 0);
    for _ in 0..20 {
        let before = sim.world.cells.clone();
        fv_plants::live::pulse(&mut sim, &mut f.columns, 1, &mut tally, None);
        assert_eq!((sim.energy_gap(), sim.mass_gap()), (0, 0));
        for (i, (a, b)) in before.iter().zip(&sim.world.cells).enumerate() {
            let heat = (b.energy.0 + b.skin.0 + b.solid_energy.0 - b.latent().0) - (a.energy.0 + a.skin.0 + a.solid_energy.0 - a.latent().0);
            let water = b.water.0 - a.water.0;
            if a.substance == SOIL && water == 0 { assert_eq!(heat, 0, "soil cell {i} gave no water and {} \u{b5}J", -heat); quiet += 1 }
            if a.substance == GRASS && water > 0 {
                // Water carries 4.18 J/(g K) above absolute zero, wherever it goes.
                let carried = water as f64 * 4.18 * 289.0;
                assert!((heat as f64 - carried).abs() <= carried * 0.03 + 2_000.0, "{water} \u{b5}g of water brought grass cell {i} {heat} \u{b5}J, not about {carried:.0}");
                drank += 1;
            }
        }
        // Long enough for the blades to want a drink again.
        for _ in 0..5 { sim.step() }
    }
    assert!(drank > 200 && quiet > 200, "{drank} drinks, {quiet} soil cells left alone");
}

/// What the live clock grows is what the light it caught can make, however
/// often it pulses, and of grass's own composition. (Each pulse makes a few
/// µg, and rounded down at every step they came to a sixth too little at a
/// pulse every 200 ticks and to nothing at one every 20; what did grow was
/// about a fifth mineral.)
#[test]
fn live_growth_is_what_its_light_makes_however_often_it_pulses() {
    for every in [20, 200] {
        let share = grown_of_light(every, 6_000);
        // Some 750 grains of 25 µg. A column's light jitters from tick to tick,
        // and rounding to grains then leaves about ±2.3 of them a pulse either
        // way: 13 over 30 pulses, 1.7 %. The nightly run below is the tight one.
        assert!((0.95..=1.03).contains(&share), "a pulse every {every} ticks grew {share:.3} of what its light makes");
    }
}

/// How much of what its light can make a patch of grass grows in `ticks`,
/// with a pulse every `every`; its new grass is checked for composition.
fn grown_of_light(every: u64, ticks: u64) -> f64 {
    let t = celsius(18);
    let mut w = World::new(8, 8, 12, 11, t);
    let subs = w.subs.clone();
    for y in 0..8 { for x in 0..8 {
        for z in 0..5 { w.set(x, y, z, Cell::solid_of(SOIL, 1_000, 200, t, &subs)) }
        w.set(x, y, 5, Cell::solid_of(GRASS, 400, 1_200, t, &subs));
    }}
    let mut sim = Sim::new(w, Sky::afternoon());
    let mut f = Flora::new(&sim, 7, 170);
    let shoots = |s: &Sim| (0..64).fold([0i64; 3], |a, i| { let c = s.world.get(i % 8, i / 8, 5); [0, 1, 2].map(|k| a[k] + c.solid[k].0) });
    for _ in 0..100 { sim.step() }
    let before = shoots(&sim);
    let mut tally = fv_plants::live::LiveTally::default();
    for _ in 0..ticks { fv_plants::live::pulse(&mut sim, &mut f.columns, every, &mut tally, None); sim.step() }
    assert_eq!((sim.energy_gap(), sim.mass_gap()), (0, 0));
    // At 18 °C, wet and all alive, under twelve hours of this sky.
    let lue = fv_plants::grass::lue_x10k(fv_core::rad::daylight_w_m2(&sim.sky) * 12 * 3_600);
    let could = tally.absorbed_uj as f64 * lue as f64 / 1e4 / 1e6;
    eprintln!("a pulse every {every} ticks, {} of them: {} µg from {could:.0} the light could make, {:.4}", tally.pulses, tally.fixed, tally.fixed as f64 / could);
    let now = shoots(&sim);
    let new = [0, 1, 2].map(|k| now[k] - before[k]);
    assert!(new[2] > 0 && [new[0], new[1]] == [new[2] * 19, new[2] * 5], "new grass is {new:?} µg volatile, char and mineral");
    tally.fixed as f64 / could
}

/// The long one, every night (`plants-gates.yml`).
mod slow {
    /// 240 pulses, about 6 000 grains of 25 µg. The most rounding could leave
    /// is what it left when the light jittered, ±2.3 grains a pulse: 36 over
    /// 240 pulses, 0.6 %. Three times that is allowed, worked out before the
    /// first run. A fault of 2 % or more shows here; the quick test above
    /// would let one of 4 % by.
    #[test]
    fn live_growth_over_240_pulses_is_within_2_percent() {
        let share = super::grown_of_light(200, 48_000);
        assert!((0.98..=1.02).contains(&share), "240 pulses grew {share:.4} of what their light makes");
    }
}

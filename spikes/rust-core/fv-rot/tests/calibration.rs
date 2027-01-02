//! Rot rates against the field: one-year litterbags at constant temperature
//! and ideal moisture (decomposition note §3).

use fv_core::cell::Cell;
use fv_core::rad::Sky;
use fv_core::sim::Sim;
use fv_core::substance::*;
use fv_core::units::*;
use fv_core::world::World;
use fv_rot::kin::DAY_MS;
use fv_rot::*;

/// k = −ln(dry mass left / start) per year, for a bag of `sub` held at `t_c`.
fn bag(sub: u8, moisture: i64, t_c: i64, years: i64) -> f64 {
    let mut w = World::new(4, 4, 4, 1, celsius(t_c));
    w.set(1, 1, 1, Cell::solid_of(sub, 1000, moisture, celsius(t_c), &w.subs));
    let mut sim = Sim::new(w, Sky::NIGHT);
    let mut rot = Rot::new();
    assert!(rot.adopt(&sim, [1, 1, 1]));
    let m0 = sim.world.get(1, 1, 1).solid_mass().0 as f64;
    rot.advance(&mut sim, years * 365 * DAY_MS + years * DAY_MS / 4);
    assert_eq!(sim.energy_gap(), 0);
    assert_eq!(sim.mass_gap(), 0);
    rot.check(&sim).unwrap();
    let m1 = sim.world.get(1, 1, 1).solid_mass().0 as f64;
    -(m1 / m0).ln() / years as f64
}


/// Live figures given as the volatile part itself (rot's own unit).
const VOLATILE_ONLY: [i64; 3] = [1_000, 0, 0];

#[test]
fn leaf_litter_follows_zhang_2008_at_three_temperatures() {
    for t in [5, 15, 25] {
        let k = bag(LEAVES, 1500, t, 1);
        let zhang = 0.0376 * t as f64 + 0.0819;
        eprintln!("{t} °C: k {k:.3}/yr, Zhang {zhang:.3}");
        assert!((k / zhang - 1.0).abs() < 0.25, "{t} °C: k {k:.3} vs {zhang:.3}");
    }
}

#[test]
fn wood_rots_slowly_and_only_when_wet() {
    let k15 = bag(WOOD, 600, 15, 3);
    eprintln!("wet wood at 15 °C: k {k15:.4}/yr");
    // Harmon et al. 1986: temperate logs 0.003–0.52 yr⁻¹, most 0.01–0.1.
    assert!((0.01..0.1).contains(&k15));
    let dry = bag(WOOD, 150, 15, 3);
    assert!(dry < k15 / 10.0, "dry wood (15 % moisture) barely rots: {dry:.5}");
}

#[test]
fn frozen_litter_does_not_rot() {
    assert!(bag(LEAVES, 1500, -10, 1) < 1e-4);
}

#[test]
fn live_grass_does_not_rot() {
    // WO25's rule: live grass holds 1 200 ‰ of its dry mass as water.
    let live = bag(GRASS, 1_200, 20, 1);
    eprintln!("live grass at 20 °C: k {live:.4}/yr");
    assert!(live < 0.01, "live grass stays");
    // Known gap (raised with WO25): dead grass read from water alone is
    // either air-dry (too dry to rot) or wet (and then reads as live), so
    // standing dead grass never rots until dead mass is held explicitly.
}

#[test]
fn thatch_falling_into_soil_rots_as_litter() {
    // WO25 drops dead grass into the top soil cell as organic matter.
    let t = celsius(15);
    let mut w = World::new(4, 4, 4, 1, t);
    w.set(1, 1, 1, Cell::solid_of(SOIL, 1000, 250, t, &w.subs));
    let mut sim = Sim::new(w, Sky::NIGHT);
    let mut rot = Rot::new();
    rot.adopt(&sim, [1, 1, 1]);
    let thatch = 2_000_000; // 2 g of dead grass
    sim.world.get_mut(1, 1, 1).solid[fv_core::cell::VOLATILE].0 += thatch;
    sim.books.commands_mass += thatch as i128;
    sim.books.commands += (Mass(thatch) * sim.world.subs[SOIL as usize].volatile_chemical).0 as i128;
    rot.advance(&mut sim, DAY_MS);
    let p = rot.patches[&[1, 1, 1]].work();
    assert!(p.pool[fv_rot::LIT_M] + p.pool[fv_rot::LIT_S] > thatch * 9 / 10, "thatch arrives as litter, not humus: {p:?}");
    rot.advance(&mut sim, 365 * DAY_MS);
    rot.check(&sim).unwrap();
    let p = rot.patches[&[1, 1, 1]].work();
    eprintln!("thatch a year on at 15 °C: litter {} µg of {thatch}", p.pool[fv_rot::LIT_M] + p.pool[fv_rot::LIT_S]);
    assert!(p.pool[fv_rot::LIT_M] + p.pool[fv_rot::LIT_S] < thatch / 2, "and rots within a year");
}

#[test]
fn live_roots_in_soil_never_rot_but_dead_ones_do() {
    // WO25: a soil cell holds live roots, reserves and seeds the plant layer
    // counts; rot must leave them alone, and rot them once they die.
    use fv_core::cell::VOLATILE;
    let t = celsius(15);
    let mut w = World::new(4, 4, 4, 1, t);
    w.set(1, 1, 1, Cell::solid_of(SOIL, 1000, 250, t, &w.subs));
    let mut sim = Sim::new(w, Sky::NIGHT);
    let mut rot = Rot::new();
    rot.adopt(&sim, [1, 1, 1]);
    let grow = |sim: &mut Sim, dm: i64| {
        sim.world.get_mut(1, 1, 1).solid[VOLATILE].0 += dm;
        sim.books.commands_mass += dm as i128;
        sim.books.commands += (Mass(dm) * sim.world.subs[SOIL as usize].volatile_chemical).0 as i128;
    };
    // 3 g of roots grow and the plant layer says so; 1 g of thatch falls.
    let roots = 3_000_000;
    rot.set_covered((0..9).map(|k| [k / 3, k % 3]));
    rot.set_live_as([1, 1, 1], roots, VOLATILE_ONLY, &sim);
    grow(&mut sim, roots + 1_000_000);
    rot.advance(&mut sim, 365 * DAY_MS);
    rot.check(&sim).unwrap();
    let p = rot.patches[&[1, 1, 1]].work();
    eprintln!("after a year: live {} µg (of {roots}), litter {} µg", p.pool[fv_rot::LIVE], p.pool[fv_rot::LIT_M] + p.pool[fv_rot::LIT_S]);
    assert_eq!(p.pool[fv_rot::LIVE], roots, "live roots don't rot");
    // The roots die: they become litter and start to rot.
    rot.set_live_as([1, 1, 1], 0, VOLATILE_ONLY, &sim);
    rot.advance(&mut sim, 365 * DAY_MS);
    rot.check(&sim).unwrap();
    assert_eq!(sim.energy_gap(), 0);
    assert_eq!(sim.mass_gap(), 0);
    let p = rot.patches[&[1, 1, 1]].work();
    assert_eq!(p.pool[fv_rot::LIVE], 0);
    assert!(sim.world.get(1, 1, 1).solid[VOLATILE].0 < 56_000_000 + roots, "dead roots rot");
}

#[test]
fn roots_that_grew_before_rot_was_on_are_kept_live() {
    use fv_core::cell::VOLATILE;
    let t = celsius(15);
    let mut w = World::new(4, 4, 4, 1, t);
    let mut soil = Cell::solid_of(SOIL, 1000, 250, t, &w.subs);
    soil.solid[VOLATILE].0 += 3_000_000; // 3 g of live roots already there
    w.set(1, 1, 1, soil);
    let mut sim = Sim::new(w, Sky::NIGHT);
    let mut rot = Rot::new();
    // Not adopted yet: set_live adopts it and labels the roots live at once.
    rot.set_covered((0..9).map(|k| [k / 3, k % 3]));
    rot.set_live_as([1, 1, 1], 3_000_000, VOLATILE_ONLY, &sim);
    rot.advance(&mut sim, 365 * DAY_MS);
    rot.check(&sim).unwrap();
    assert_eq!(rot.patches[&[1, 1, 1]].work().pool[fv_rot::LIVE], 3_000_000);
    // And a fire taking some matter doesn't take it from the live roots.
    sim.world.get_mut(1, 1, 1).solid[VOLATILE].0 -= 1_000_000;
    sim.books.commands_mass -= 1_000_000;
    sim.books.commands -= (Mass(1_000_000) * sim.world.subs[SOIL as usize].volatile_chemical).0 as i128;
    rot.advance(&mut sim, DAY_MS);
    rot.check(&sim).unwrap();
    assert_eq!(rot.patches[&[1, 1, 1]].work().pool[fv_rot::LIVE], 3_000_000);
}

#[test]
fn roots_reported_after_a_rot_step_are_still_kept_live() {
    // The plants grow, rot steps (filing the new matter as litter), then the
    // plants report: the roots must still be labelled live, not rot.
    use fv_core::cell::VOLATILE;
    let t = celsius(20);
    let mut w = World::new(4, 4, 4, 1, t);
    w.set(1, 1, 1, Cell::solid_of(SOIL, 1000, 250, t, &w.subs));
    let mut sim = Sim::new(w, Sky::NIGHT);
    let mut rot = Rot::new();
    rot.adopt(&sim, [1, 1, 1]);
    let roots = 3_000_000;
    sim.world.get_mut(1, 1, 1).solid[VOLATILE].0 += roots;
    sim.books.commands_mass += roots as i128;
    sim.books.commands += (Mass(roots) * sim.world.subs[SOIL as usize].volatile_chemical).0 as i128;
    rot.advance(&mut sim, DAY_MS);
    let litter = |rot: &Rot| { let p = rot.patches[&[1, 1, 1]].work(); p.pool[LIT_M] + p.pool[LIT_S] };
    assert!(litter(&rot) > 0, "the step filed the new matter as litter");
    rot.set_covered((0..9).map(|k| [k / 3, k % 3]));
    rot.set_live_as([1, 1, 1], roots, VOLATILE_ONLY, &sim);
    assert_eq!(rot.live([1, 1, 1]), roots, "relabelled live at once");
    rot.advance(&mut sim, 365 * DAY_MS);
    rot.check(&sim).unwrap();
    assert_eq!(rot.live([1, 1, 1]), roots, "and kept for a year");
    assert_eq!(sim.energy_gap(), 0);
    assert_eq!(sim.mass_gap(), 0);
}

#[test]
fn a_fall_reported_before_the_next_step_is_matter_leaving_not_roots_dying() {
    use fv_core::cell::VOLATILE;
    let t = celsius(20);
    let mut w = World::new(4, 4, 4, 1, t);
    let mut soil = Cell::solid_of(SOIL, 1000, 250, t, &w.subs);
    soil.solid[VOLATILE].0 += 3_000_000;
    w.set(1, 1, 1, soil);
    let mut sim = Sim::new(w, Sky::NIGHT);
    let mut rot = Rot::new();
    rot.set_covered((0..9).map(|k| [k / 3, k % 3]));
    rot.set_live_as([1, 1, 1], 3_000_000, VOLATILE_ONLY, &sim);
    let dead0 = { let p = rot.patches[&[1, 1, 1]].work(); p.organic() - p.pool[LIVE] };
    // Reserves move up out of the cell, and the plants say so at once.
    sim.world.get_mut(1, 1, 1).solid[VOLATILE].0 -= 1_000_000;
    sim.books.commands_mass -= 1_000_000;
    sim.books.commands -= (Mass(1_000_000) * sim.world.subs[SOIL as usize].volatile_chemical).0 as i128;
    rot.set_live_as([1, 1, 1], 2_000_000, VOLATILE_ONLY, &sim);
    let p = rot.patches[&[1, 1, 1]].work();
    assert_eq!(p.pool[LIVE], 2_000_000);
    assert_eq!(p.organic() - p.pool[LIVE], dead0, "no root litter, no dead matter lost");
    rot.check(&sim).unwrap();
}

#[test]
fn set_live_adopts_only_soil_and_never_more_than_is_there() {
    let t = celsius(15);
    let mut w = World::new(4, 4, 4, 1, t);
    w.set(1, 1, 1, Cell::solid_of(WOOD, 1000, 600, t, &w.subs));
    w.set(2, 1, 1, Cell::solid_of(SOIL, 1000, 250, t, &w.subs));
    let sim = Sim::new(w, Sky::NIGHT);
    let mut rot = Rot::new();
    rot.set_covered((0..9).map(|k| [k / 3, k % 3]));
    rot.set_live_as([1, 1, 1], 1_000, VOLATILE_ONLY, &sim);
    assert!(rot.patches.is_empty(), "a live tree's wood is not adopted");
    rot.set_live_as([2, 1, 1], 0, VOLATILE_ONLY, &sim);
    assert!(rot.patches.is_empty(), "nothing live, no patch");
    rot.set_live_as([2, 1, 1], i64::MAX / 4, VOLATILE_ONLY, &sim);
    let vol = sim.world.get(2, 1, 1).solid[fv_core::cell::VOLATILE].0;
    assert_eq!(rot.live([2, 1, 1]), vol);
    rot.check(&sim).unwrap();
}

#[test]
fn grass_named_live_by_the_plants_keeps_and_its_dead_share_rots() {
    // WO25's Flora::grass_live_at handed to set_live on the grass cell:
    // that much is kept, the rest (standing dead grass) rots as litter.
    let t = celsius(18);
    let mut w = World::new(4, 4, 4, 1, t);
    w.set(1, 1, 0, Cell::solid_of(SOIL, 1000, 250, t, &w.subs));
    // Wet (after rain): more water than the live share holds, so the dead
    // share is wet too.
    w.set(1, 1, 1, Cell::solid_of(GRASS, 1000, 2_000, t, &w.subs));
    let sim0 = Sim::new(w, Sky::NIGHT);
    let total = sim0.world.get(1, 1, 1).solid[fv_core::cell::VOLATILE].0;
    let mut sim = sim0;
    let mut rot = Rot::new();
    let live = total * 6 / 10;
    rot.set_covered((0..9).map(|k| [k / 3, k % 3]));
    rot.set_live_as([1, 1, 1], live, VOLATILE_ONLY, &sim);
    assert_eq!(rot.live([1, 1, 1]), live, "adopted, its live share labelled at once");
    rot.advance(&mut sim, 180 * DAY_MS);
    rot.check(&sim).unwrap();
    assert_eq!(sim.energy_gap(), 0);
    assert_eq!(sim.mass_gap(), 0);
    let left = sim.world.get(1, 1, 1).solid[fv_core::cell::VOLATILE].0;
    eprintln!("grass: {} mg, {} mg named live; after 180 days {} mg (live kept {})", total / 1000, live / 1000, left / 1000, rot.live([1, 1, 1]) / 1000);
    assert_eq!(rot.live([1, 1, 1]), live, "the live grass is kept");
    assert!(left < total && left >= live, "the dead share rots, the live doesn't");
    assert!(total - left > (total - live) / 5, "a fair part of the dead share is gone in half a year");
    // Then the plants say it has all died: it all rots as grass litter, not
    // held back by the water-based guess for unreported grass.
    rot.set_live_as([1, 1, 1], 0, VOLATILE_ONLY, &sim);
    let before = sim.world.get(1, 1, 1).solid[fv_core::cell::VOLATILE].0;
    rot.advance(&mut sim, 90 * DAY_MS);
    rot.check(&sim).unwrap();
    let after = sim.world.get(1, 1, 1).solid[fv_core::cell::VOLATILE].0;
    eprintln!("all dead: {} mg → {} mg in 90 days", before / 1000, after / 1000);
    assert_eq!(rot.live([1, 1, 1]), 0);
    assert!(before - after > before / 10, "dead grass rots once the plants say so");
}

#[test]
fn standing_dead_grass_is_as_dry_as_its_own_water_says() {
    // The live share holds its own water (1 200 ‰ of its dry mass); dead
    // grass beside it that's air-dry (150 ‰) barely rots, however much
    // water the living grass holds.
    // `dead_pm`: the dead share's own water, per mille of its dry mass.
    let run = |dead_pm: i64| {
        let t = celsius(18);
        let mut w = World::new(4, 4, 4, 1, t);
        w.set(1, 1, 0, Cell::solid_of(SOIL, 1000, 250, t, &w.subs));
        // (Made twice: the second time with the water, at its temperature.)
        let c0 = Cell::solid_of(GRASS, 1000, 0, t, &w.subs);
        let (total, dry) = (c0.solid[fv_core::cell::VOLATILE].0, c0.solid_mass().0);
        // The plants' figure: dry tissue (grass's make-up), 60 % of the
        // volatile part live.
        let live = total * 6 / 10;
        let tissue = live * 1_000 / 760;
        let water = tissue * 1_200 / 1_000 + (dry - tissue) * dead_pm / 1_000;
        w.set(1, 1, 1, Cell::solid_of(GRASS, 1000, water * 1_000 / dry, t, &w.subs));
        let mut sim = Sim::new(w, Sky::NIGHT);
        let mut rot = Rot::new();
        rot.set_covered((0..9).map(|k| [k / 3, k % 3]));
        rot.set_live([1, 1, 1], tissue, &sim);
        assert!((rot.live([1, 1, 1]) - live).abs() <= 1, "the plants' tissue figure is its volatile part in rot");
        rot.advance(&mut sim, 90 * DAY_MS);
        rot.check(&sim).unwrap();
        assert_eq!((sim.energy_gap(), sim.mass_gap()), (0, 0));
        let dead = total - total * 6 / 10;
        let gone = total - sim.world.get(1, 1, 1).solid[fv_core::cell::VOLATILE].0;
        gone * 1_000 / dead
    };
    // 60 % live at 1 200 ‰; the dead 40 % air-dry (150 ‰) or soaked.
    let (dry, damp, wet) = (run(150), run(600), run(1_500));
    eprintln!("dead grass lost in 90 days at 18 °C: {dry} ‰ air-dry beside live grass, {damp} ‰ damp, {wet} ‰ wet");
    assert!(0 < damp && damp < wet, "decay scales with the dead share's own wetness");
    assert!(dry * 5 < wet, "air-dry standing dead grass rots far slower than wet");
    assert!(dry < 30, "air-dry dead grass barely rots ({dry} ‰)");
}

/// Bare soil far from anything dead takes long steps through a skip, but not
/// past its own weather: a cold snap inside a fortnight shows, and slows it
/// by no more than its days would.
#[test]
fn a_cold_snap_inside_a_fortnight_slows_the_soil() {
    let gone = |snap: std::ops::Range<i64>| {
        let mut w = World::new(8, 8, 8, 1, celsius(15));
        for x in 0..8 { for y in 0..8 { for z in 0..4 { w.set(x, y, z, Cell::solid_of(SOIL, 1000, 250, celsius(15), &w.subs)) } } }
        let mut sim = Sim::new(w, Sky::NIGHT);
        let mut rot = Rot::new();
        rot.adopt_all(&sim);
        rot.weather_ahead((0..14).map(|d| fv_weather::Day { air_mc: if snap.contains(&d) { 1_000 } else { 15_000 }, rel_humidity_permille: 800, ..Default::default() }));
        rot.advance(&mut sim, 14 * DAY_MS);
        rot.check(&sim).unwrap();
        assert_eq!((sim.energy_gap(), sim.mass_gap(), sim.first_impossible()), (0, 0, None));
        rot.respired[Kind::Soil as usize]
    };
    let (mild, snap, cold) = (gone(0..0), gone(5..9), gone(0..14));
    eprintln!("a fortnight's soil respiration: {mild} µg mild, {snap} with four cold days, {cold} cold throughout");
    assert!(snap < mild * 9 / 10, "the cold snap shows");
    // Four days of fourteen (the ground lags a little): between a fifth and
    // two fifths of the way to a cold fortnight.
    let share = (mild - snap) as f64 / (mild - cold) as f64;
    assert!((0.2..0.4).contains(&share), "{share:.2} of the way");
}

/// Grass eaten or burnt between the plants' reports: what is lying goes
/// first, then the straw, then the living, and rot's figures never come to
/// more than is there.
#[test]
fn grass_taken_from_a_cell_leaves_no_more_than_is_there() {
    let t = celsius(10);
    let mut w = World::new(3, 3, 3, 1, t);
    w.set(1, 1, 0, Cell::solid_of(SOIL, 1000, 250, t, &w.subs));
    w.set(1, 1, 1, Cell::solid_of(GRASS, 1000, 500, t, &w.subs));
    let vol = |s: &Sim| s.world.get(1, 1, 1).solid[fv_core::cell::VOLATILE].0;
    let sim = Sim::new(w, Sky::NIGHT);
    let (all, v) = (vol(&sim), sim.world.subs[GRASS as usize].composition[0]);
    let dry = |volatile: i64| volatile * 1_000 / v;
    for gone in [100, 300, 600, 900] {
        let mut sim = Sim::new(sim.world.clone(), Sky::NIGHT);
        let mut rot = Rot::new();
        // A quarter lying, a quarter alive, the rest standing dead.
        rot.set_covered((0..9).map(|k| [k / 3, k % 3]));
        rot.set_grass([1, 1, 1], dry(all / 4), dry(all / 4), &sim);
        let mut c = *sim.world.get(1, 1, 1);
        c.solid[fv_core::cell::VOLATILE].0 -= all * gone / 1_000;
        c.set_temperature(t, &sim.world.subs);
        sim.world.set(1, 1, 1, c);
        let mut sim = Sim::new(sim.world.clone(), Sky::NIGHT);
        rot.advance(&mut sim, 60_000);
        rot.check(&sim).unwrap();
        let (left, lying, live) = (vol(&sim), rot.lying([1, 1, 1], &sim) * v / 1_000, rot.live([1, 1, 1]));
        eprintln!("{gone} ‰ of the grass taken: {left} µg left, {lying} lying, {live} alive");
        assert!(lying >= 0 && live >= 0 && lying + live <= left + 2);
        assert!((lying - (all / 4 - all * gone / 1_000).max(0)).abs() <= all / 1_000, "what lay went first");
        assert!((live - (all / 4).min(left)).abs() <= all / 1_000, "the living went last: {live} of {left}");
    }
}

/// Straw standing dead is kept as the living grass is; only what lies rots,
/// by its own wetness, and rot says what is left of it.
#[test]
fn only_the_dead_grass_that_lies_rots() {
    let t = celsius(10);
    let v = 760i64;
    // Dry tissue in the cell: `live` + `standing` + `lying`, µg; the lying
    // part at `damp` ‰ of water.
    let run = |standing: i64, damp: i64| {
        let (live, lying) = (1_500_000i64, 3_000_000i64);
        let dry = live + standing + lying;
        let mut w = World::new(4, 4, 4, 1, t);
        w.set(1, 1, 0, Cell::solid_of(SOIL, 1000, 250, t, &w.subs));
        let full = Cell::solid_of(GRASS, 1000, 0, t, &w.subs).solid_mass().0;
        let water = (live * 1_200 + standing * 120 + lying * damp) / 1_000;
        let mut c = Cell::solid_of(GRASS, 1000, water * 1_000 / dry, t, &w.subs);
        for k in 0..c.solid.len() { c.solid[k].0 = (c.solid[k].0 as i128 * dry as i128 / full as i128) as i64 }
        c.water.0 = water;
        c.set_temperature(t, &w.subs);
        w.set(1, 1, 1, c);
        let mut sim = Sim::new(w, Sky::NIGHT);
        let mut rot = Rot::new();
        rot.set_covered((0..9).map(|k| [k / 3, k % 3]));
        rot.set_grass([1, 1, 1], live, lying, &sim);
        assert!((rot.live([1, 1, 1]) - live * v / 1_000).abs() <= 1);
        assert!((rot.lying([1, 1, 1], &sim) - lying).abs() <= 2, "{}", rot.lying([1, 1, 1], &sim));
        rot.check(&sim).unwrap();
        let vol = |sim: &Sim| sim.world.get(1, 1, 1).solid[fv_core::cell::VOLATILE].0;
        let was = vol(&sim);
        assert_eq!(rot.rot_state([1, 1, 1]).unwrap().left_permille, lying * 1_000 / dry, "straw doesn't hide how much there was at first");
        rot.advance(&mut sim, 30 * DAY_MS);
        rot.check(&sim).unwrap();
        assert_eq!((sim.energy_gap(), sim.mass_gap(), sim.first_impossible()), (0, 0, None));
        let (left, gone) = (rot.lying([1, 1, 1], &sim), was - vol(&sim));
        assert!(((lying - left) * v / 1_000 - gone).abs() <= 4, "all that went, went from what lay");
        assert!((rot.live([1, 1, 1]) - live * v / 1_000).abs() <= 1, "the living is kept");
        // Half of what stood falls: it joins what lies.
        rot.set_grass([1, 1, 1], live, left + standing / 2, &sim);
        assert!((rot.lying([1, 1, 1], &sim) - left - standing / 2).abs() <= 2);
        rot.check(&sim).unwrap();
        (lying - left) * 10_000 / lying / 30
    };
    let (alone, with_straw, dry) = (run(0, 1_000), run(4_000_000, 1_000), run(4_000_000, 150));
    eprintln!("lying grass at 10 °C loses {alone} (no straw) and {with_straw} (beside straw) hundredths of a per cent a day damp, {dry} air-dry");
    assert!((alone - with_straw).abs() <= 1, "straw beside it changes nothing");
    assert!(alone > 5 && dry <= alone / 5);
}

/// A cell of soil at `tc` °C with `blood` µg of dry blood just soaked in, rot
/// told of it or not, and tracking the cell before (with 1 g of roots) or not.
/// (The blood is in place of as much mineral, the books opened after.)
fn bloodied(tc: i64, blood: i64, known: bool, told: bool) -> (Sim, Rot) {
    let t = celsius(tc);
    let mut w = World::new(3, 3, 3, 1, t);
    w.set(1, 1, 1, Cell::solid_of(SOIL, 1000, 250, t, &w.subs));
    let mut sim = Sim::new(w, Sky::NIGHT);
    let mut rot = Rot::new();
    rot.set_covered((0..9).map(|k| [k / 3, k % 3]));
    if known { rot.adopt_all(&sim); rot.set_live_volatile([1, 1, 1], 1_000_000, &sim) }
    let mut c = *sim.world.get(1, 1, 1);
    c.solid[fv_core::cell::VOLATILE].0 += blood;
    c.solid[fv_core::cell::MINERAL].0 -= blood;
    c.set_temperature(t, &sim.world.subs);
    sim.world.set(1, 1, 1, c);
    let sim = Sim::new(sim.world.clone(), Sky::NIGHT);
    if told { assert!(rot.add_soft(&sim, [1, 1, 1], blood)) } else { rot.adopt_all(&sim); }
    rot.check(&sim).unwrap();
    (sim, rot)
}

/// Blood in soil less the same soil without it, after `days` at `tc` °C: the
/// carbon breathed out as CO₂ and the nitrogen released, ‰ of the blood's.
fn from_blood(tc: i64, days: i64) -> (i64, i64) {
    let blood = 6_000_000i64; // about half a per cent of the soil
    let run = |b: i64| {
        let (mut sim, mut rot) = bloodied(tc, b, false, b > 0);
        rot.params.by_depth = false; // soil in a jar
        let co2 = fv_core::substance::Gas::CarbonDioxide as usize;
        let held = |s: &Sim| s.books.climate_gas[co2] + s.world.cells.iter().map(|c| c.gas[co2].0 as i128).sum::<i128>();
        let was = held(&sim);
        rot.advance(&mut sim, days * DAY_MS);
        rot.check(&sim).unwrap();
        assert_eq!((sim.energy_gap(), sim.mass_gap(), sim.first_impossible()), (0, 0, None));
        let (ammonium, nitrate) = rot.soil_nitrogen([1, 1, 1]).unwrap();
        (((held(&sim) - was) * 12 / 44) as i64, ammonium + nitrate + rot.volatilised)
    };
    let (with, bare) = (run(blood), run(0));
    let carbon = blood * 484 / 1_000;
    ((with.0 - bare.0) * 1_000 / carbon, (with.1 - bare.1) * 1_000 / (carbon / 3))
}

/// Blood in soil against blood meal in the laboratory: in 8 weeks 66 % of its
/// nitrogen is released, the mean over 10 to 25 °C; over four such products
/// it was 56 % at 10 °C and 66 % at 25 (Hartz & Johnstone 2006). Nothing here
/// was fitted to it. The tenth allowed either side is our own margin, not
/// their spread: this checks that ours stays where it was found, not that it
/// lies within their error.
#[test]
fn blood_in_soil_gives_up_its_nitrogen_as_blood_meal_does() {
    let released: Vec<i64> = [10, 15, 20, 25].iter().map(|&tc| from_blood(tc, 56).1).collect();
    let mean = released.iter().sum::<i64>() / 4;
    eprintln!("blood's nitrogen released in 8 weeks at 10, 15, 20, 25 °C: {released:?} ‰, {mean} on average (blood meal 660)");
    assert!((mean - 660).abs() <= 100 && (released[0] - 560).abs() <= 100 && (released[3] - 660).abs() <= 100);
}

/// A month in one go or day by day: soil with blood in it doesn't take the
/// long steps bare soil does.
#[test]
fn blood_rots_alike_in_long_steps_and_short() {
    let (mut sim, mut rot) = bloodied(20, 6_000_000, false, true);
    let (mut once, mut once_rot) = bloodied(20, 6_000_000, false, true);
    let vol = |s: &Sim| s.world.get(1, 1, 1).solid[fv_core::cell::VOLATILE].0;
    let was = vol(&sim);
    for _ in 0..28 { rot.advance(&mut sim, DAY_MS) }
    once_rot.advance(&mut once, 28 * DAY_MS);
    eprintln!("gone in 28 days: {} µg by the day, {} in one go", was - vol(&sim), was - vol(&once));
    assert!((vol(&sim) - vol(&once)).abs() * 100 <= was - vol(&sim), "within 1 %");
}

/// In 4 weeks at 20 °C 9 to 24 % of the carbon of animal residues in soil is
/// breathed out, about 16 % of blood meal's (Mondini and others, 19th World
/// Congress of Soil Science). Not fitted, but it rests on an extrapolation:
/// what microbes keep (`kin::carbon_kept`) was fitted to litter with 0.03 to 3 %
/// nitrogen, a C:N of 15 or more, and blood's is 3, so it is only the 0.60 cap that says it here.
#[test]
fn blood_in_soil_breathes_out_the_carbon_animal_meal_does() {
    let breathed = from_blood(20, 28).0;
    eprintln!("carbon breathed out in 4 weeks at 20 °C: {breathed} ‰ (90 to 240, blood meal 160)");
    assert!((90..=240).contains(&breathed), "{breathed}");
}

/// The volatile part of `dry` µg of dead grass (ash left out): the rest is char.
fn volatile_of(dry: i64) -> i64 { dry * 760 / 960 }

/// Nitrogen (µg) that `dry` µg of dead plant matter of this make-up, in moist
/// soil at 10 °C, has put into the soil (or taken, below 0) after `days`.
fn from_litter(dry: i64, n_permyriad: i64, days: i64) -> i64 {
    let t = celsius(10);
    let run = |dry: i64| {
        let mut w = World::new(1, 1, 1, 1, t);
        w.set(0, 0, 0, Cell::solid_of(SOIL, 1000, 200, t, &w.subs));
        let sim = Sim::new(w, Sky::NIGHT);
        let mut rot = Rot::new();
        rot.adopt_all(&sim);
        rot.add_ammonium(&sim, [0; 3], 200_000); // never short of it
        let mut w = sim.world.clone();
        let mut c = *w.get(0, 0, 0);
        let v = volatile_of(dry);
        c.solid[fv_core::cell::VOLATILE].0 += v;
        c.solid[fv_core::cell::CHAR].0 += dry - v;
        c.solid[fv_core::cell::MINERAL].0 -= dry;
        c.set_temperature(t, &w.subs);
        w.set(0, 0, 0, c);
        let mut sim = Sim::new(w, Sky::NIGHT);
        // Filed as dead grass, then given this nitrogen.
        let p = rot.patches.get_mut(&[0; 3]).unwrap();
        p.rots_char += (dry - v) as u32;
        let (m, s) = (v * 7 / 10, v - v * 7 / 10);
        p.pool[LIT_M] += m as u32;
        p.pool[LIT_S] += s as u32;
        let tough = (dry * 3 / 10 * 484 / 1_000 / 150).min(dry * n_permyriad / 10_000);
        p.n[LIT_S] += tough as u32;
        p.n[LIT_M] += (dry * n_permyriad / 10_000 - tough) as u32;
        rot.check(&sim).unwrap();
        rot.advance(&mut sim, days * DAY_MS);
        rot.check(&sim).unwrap();
        assert_eq!((sim.energy_gap(), sim.mass_gap(), sim.first_impossible()), (0, 0, None));
        rot.soil_n([0; 3]) + rot.volatilised
    };
    run(dry) - run(0)
}

/// Living roots named after blood has come are taken out of the humus and the
/// litter they were filed with, and not out of the blood (WO24's find).
#[test]
fn roots_named_after_a_bleeding_dont_take_the_blood() {
    let t = celsius(15);
    let mut w = World::new(1, 1, 1, 1, t);
    w.set(0, 0, 0, Cell::solid_of(SOIL, 1000, 200, t, &w.subs));
    let sim = Sim::new(w, Sky::NIGHT);
    let mut rot = Rot::new();
    rot.set_covered([[0, 0]]);
    rot.adopt_all(&sim);
    let had = rot.patches[&[0; 3]].work();
    let blood = 5_000_000 * CELL_VOLUME_ML / 1_000;
    let mut w = sim.world.clone();
    let mut c = *w.get(0, 0, 0);
    c.solid[fv_core::cell::VOLATILE].0 += blood;
    c.solid[fv_core::cell::MINERAL].0 -= blood;
    c.set_temperature(t, &w.subs);
    w.set(0, 0, 0, c);
    let sim = Sim::new(w, Sky::NIGHT);
    assert!(rot.add_soft(&sim, [0; 3], blood));
    let with = rot.patches[&[0; 3]].work();
    let roots = 8_000_000 * CELL_VOLUME_ML / 1_000;
    rot.set_live_as([0; 3], roots, VOLATILE_ONLY, &sim);
    rot.check(&sim).unwrap();
    let p = rot.patches[&[0; 3]].work();
    assert_eq!((p.pool[LIVE], p.pool[LIT_M] >= blood), (roots, true), "{:?} of soft matter left, {blood} of it blood", p.pool[LIT_M]);
    // The blood's nitrogen is all still with it.
    assert!(p.n[LIT_M] >= with.n[LIT_M] - had.n[LIT_M], "{} of {}", p.n[LIT_M], with.n[LIT_M]);
    // With nothing else left, even that is counted as root, as the plants say.
    rot.set_live_as([0; 3], c.solid[fv_core::cell::VOLATILE].0, VOLATILE_ONLY, &sim);
    rot.check(&sim).unwrap();
    assert_eq!(rot.patches[&[0; 3]].work().pool[LIT_M], 0);
}

/// Matter rich in nitrogen feeds the soil as it rots and poor matter takes
/// from it. By the field curve that what microbes keep comes from
/// (`kin::carbon_kept`; Manzoni et al. 2008, equation 1) the turn is at a C:N of
/// 28 on the first day, and it climbs as litter gives back what it took: to 45
/// by the time 0.8 of the carbon is left, about where ours is after these three
/// months. Ours comes at about 35. Not independent, as the curve is theirs.
/// (This test allowed 18 to 30 until 25 December 2026, which is the first day's
/// turn and not three months'.)
#[test]
fn rich_litter_feeds_the_soil_and_poor_litter_takes_from_it() {
    let at: Vec<(i64, i64)> = [10, 12, 14, 16, 18, 20, 25, 28, 32, 36, 40, 45, 65].iter().map(|&cn| (cn, from_litter(7_000_000, 4_840 / cn, 91) / 1_000)).collect();
    eprintln!("7 g of dead plants in a cell of soil, mg of nitrogen given in 3 months, by C:N: {at:?}");
    let turn = at.windows(2).find(|w| w[0].1 > 0 && w[1].1 <= 0).expect("a turn")[1].0;
    assert!((28..=45).contains(&turn), "{turn}");
}

/// What is left of 7 g of dead plants of this C:N in moist soil at 10 °C that is
/// never short of nitrogen, month by month for six years: (carbon, nitrogen) in
/// all that rotting made of them, microbes and humus too, as shares of the start.
fn litterbag(cn: i64) -> Vec<(f64, f64)> { rotting(cn, true) }

/// The same with the humus left out, if `humus` is false.
fn rotting(cn: i64, humus: bool) -> Vec<(f64, f64)> {
    let t = celsius(10);
    let dry = 7_000_000i64;
    let start = |dry: i64| {
        let mut w = World::new(1, 1, 1, 1, t);
        w.set(0, 0, 0, Cell::solid_of(SOIL, 1000, 200, t, &w.subs));
        let sim = Sim::new(w, Sky::NIGHT);
        let mut rot = Rot::new();
        rot.adopt_all(&sim);
        rot.add_ammonium(&sim, [0; 3], 400_000);
        let mut w = sim.world.clone();
        let mut c = *w.get(0, 0, 0);
        let v = volatile_of(dry);
        c.solid[fv_core::cell::VOLATILE].0 += v;
        c.solid[fv_core::cell::CHAR].0 += dry - v;
        c.solid[fv_core::cell::MINERAL].0 -= dry;
        c.set_temperature(t, &w.subs);
        w.set(0, 0, 0, c);
        let p = rot.patches.get_mut(&[0; 3]).unwrap();
        p.rots_char += (dry - v) as u32;
        let (m, s, n) = (v * 7 / 10, v - v * 7 / 10, dry * 484 / 1_000 / cn);
        let tough = (dry * 3 / 10 * 484 / 1_000 / 150).min(n);
        p.pool[LIT_M] += m as u32;
        p.pool[LIT_S] += s as u32;
        p.n[LIT_S] += tough as u32;
        p.n[LIT_M] += (n - tough) as u32;
        (Sim::new(w, Sky::NIGHT), rot)
    };
    let (mut with, mut without) = (start(dry), start(0));
    let held = |r: &Rot| { let p = &r.patches[&[0; 3]]; let without = |all: i64, som: u32| if humus { all } else { all - som as i64 }; (without(p.organic() + p.rots_char as i64, p.pool[SOM] + p.pool[SOM] / 100 * 35), without(p.n.iter().map(|&v| v as i64).sum::<i64>(), p.n[SOM])) };
    (0..72).map(|_| {
        for x in [&mut with, &mut without] { x.1.advance(&mut x.0, 30 * DAY_MS); x.1.check(&x.0).unwrap(); assert_eq!((x.0.energy_gap(), x.0.mass_gap(), x.0.first_impossible()), (0, 0, None)) }
        let (a, b) = (held(&with.1), held(&without.1));
        ((a.0 - b.0) as f64 / dry as f64, (a.1 - b.1) as f64 / (dry * 484 / 1_000 / cn) as f64)
    }).collect()
}

/// Dead grass (C:N 65) takes up some nitrogen before it gives any, and no more
/// than litter does in the field. Manzoni et al. 2008 (Science 321:684, fig. 3A,
/// its points read off the chart, their equation 1): of the 30 plants of C:N
/// 40 to 100, the one that held most would peak at 1.34 times what grass
/// starts with; their fitted line at 1.02. Not independent: what microbes keep
/// was fitted to litterbags too (`kin::carbon_kept`).
#[test]
fn dead_grass_takes_up_no_more_nitrogen_than_field_litter() {
    let most = litterbag(65).iter().map(|v| v.1).fold(0.0, f64::max);
    eprintln!("dead grass holds at most {most:.2} times the nitrogen it came with");
    assert!((1.0..=1.34).contains(&most), "{most:.2}");
}

/// A known gap, 24 December 2026: at the very end it lets go too slowly. The same 30
/// plants would hold 0.74 to 1.30 of dead grass's nitrogen with half the carbon
/// left, 0.54 to 1.04 with 0.3 and 0.41 to 0.81 with a fifth: ours (1.02, 0.91
/// and 0.82) is within the first two and just over the last. (Ours counts the humus made of it, which in
/// the field partly washes and crumbles out of the bag.)
#[test]
#[should_panic(expected = "nitrogen left with 0.3 and 0.2 of the carbon")] // fv-soak/known-gaps/
fn old_dead_grass_has_given_up_its_nitrogen() {
    let all = litterbag(65);
    let left = |c: f64| all.iter().find(|v| v.0 <= c).expect("rotted that far").1;
    assert!((0.74..=1.30).contains(&left(0.5)), "half the carbon left: {:.2}", left(0.5));
    assert!((0.54..=1.04).contains(&left(0.3)) && (0.41..=0.81).contains(&left(0.2)), "{:.2} and {:.2} of the nitrogen left with 0.3 and 0.2 of the carbon", left(0.3), left(0.2));
}

/// A known gap, 24 December 2026, reworded the day after: a dead root and all it
/// has become hold more nitrogen than what is left of roots in the field. Pine
/// and prairie-grass roots in bags in the soil gave it up from the first day, in
/// step with their decay: with half the mass left, 0.58 of it (Parton et al.
/// 2007, Science 315:361, fig. 3B, r² 0.87, read for us by the plants' worker).
/// The bounds are a fifth either side [own]. (The same figure's other line, for a tropical
/// tree's roots, comes to 0.87 at half the mass: roots in the field differ that much.)
///
/// The two aren't quite the same measure. Ours counts the microbes and the humus
/// made of the root, wherever they would be; how much of those stayed in the
/// field's bags isn't told. Without the humus ours holds 0.65, within the bounds.
/// It can't hold 0.58 and count them: then little more than a hundredth of the
/// root's carbon could be microbes and humus [own sum], and roots are most of what
/// a meadow's humus is made of. So there is no rule of its own for roots.
#[test]
#[should_panic(expected = "nitrogen left in half-rotted roots")] // fv-soak/known-gaps/
fn dead_roots_give_up_nitrogen_from_the_first_day() {
    let half = |humus: bool| rotting(71, humus).into_iter().find(|v| v.0 <= 0.5).expect("half left").1;
    let (left, without) = (half(true), half(false));
    eprintln!("half-rotted roots hold {left:.2} of their nitrogen, {without:.2} without the humus");
    assert!((0.46..=0.70).contains(&without), "without its humus: {without:.2}");
    assert!((0.46..=0.70).contains(&left), "{left:.2} of the nitrogen left in half-rotted roots");
}

/// Whether rot knew the cell before or not it takes blood for what it is, not
/// for the roots or the litter it might have been.
#[test]
fn blood_is_not_taken_for_roots_or_grass() {
    let blood = 20_000_000i64; // about 100 ml of it
    let after = |known: bool, told: bool| {
        let (mut sim, mut rot) = bloodied(15, blood, known, told);
        if known && told { assert_eq!(rot.live([1, 1, 1]), 1_000_000, "not roots") }
        let was = sim.world.get(1, 1, 1).solid[fv_core::cell::VOLATILE].0;
        rot.advance(&mut sim, 30 * DAY_MS);
        rot.check(&sim).unwrap();
        (was - sim.world.get(1, 1, 1).solid[fv_core::cell::VOLATILE].0) / 1_000
    };
    let (new, known, untold) = (after(false, true), after(true, true), after(false, false));
    eprintln!("of 20 g of dry blood, mg gone in 30 days at 15 °C: {new} in new soil, {known} where rot was, {untold} if not told");
    assert!((new - known).abs() < new / 20 && new > 10 * untold);
    let t = celsius(15);
    let stone = { let mut w = World::new(1, 1, 1, 1, t); w.set(0, 0, 0, Cell::solid_of(fv_core::substance::STONE, 1000, 0, t, &w.subs)); Sim::new(w, Sky::NIGHT) };
    assert!(!Rot::new().add_soft(&stone, [0, 0, 0], blood), "nothing rots on stone");
}

/// What quiet ground is said to release is what the full model comes to there
/// once its microbes have settled, wet or dry, warm or cold, rich or poor.
/// The two are both ours: a check that they agree, not that either is right.
/// Quiet ground lies under plants. Bare soil isn't in balance: at 16 °C it loses
/// a twentieth of its humus a year, and its microbes, still as many as last
/// year's humus fed, give a little more than is said.
#[test]
fn quiet_ground_releases_what_tracked_ground_settles_to() {
    const YEAR: i64 = 365 * DAY_MS;
    for (tc, water, poor, covered, within) in [(10, 200u32, 1, true, 5), (16, 200, 1, true, 5), (5, 150, 1, true, 5), (10, 200, 5, true, 5), (16, 200, 1, false, 10)] {
        let t = celsius(tc);
        let mut w = World::new(1, 1, 1, 1, t);
        let mut c = Cell::solid_of(SOIL, 1000, water as _, t, &w.subs);
        let less = c.solid[fv_core::cell::VOLATILE].0 - c.solid[fv_core::cell::VOLATILE].0 / poor;
        c.solid[fv_core::cell::VOLATILE].0 -= less;
        c.solid[fv_core::cell::MINERAL].0 += less;
        c.set_temperature(t, &w.subs);
        w.set(0, 0, 0, c);
        let mut sim = Sim::new(w, Sky::NIGHT);
        let mut rot = Rot::new();
        rot.adopt_all(&sim);
        if covered { rot.set_covered([[0, 0]]) }
        rot.advance(&mut sim, 20 * YEAR);
        let was = (rot.soil_n([0; 3]) + rot.volatilised, *sim.world.get(0, 0, 0));
        rot.advance(&mut sim, YEAR);
        rot.check(&sim).unwrap();
        let ran = rot.soil_n([0; 3]) + rot.volatilised - was.0;
        let said = Rot::new().quiet_release(&was.1, 0, t, covered, &sim.world.subs, YEAR);
        eprintln!("{tc} °C, {water} ‰ water, 1/{poor} as rich, {}: {said} µg of nitrogen a year said, {ran} run", if covered { "under plants" } else { "bare" });
        assert!((said - ran).abs() * 100 <= ran * within, "within {within} %");
    }
}

/// Nitrogen handed over with a cell replaces the usual guess, even when it is
/// none, whether or not urine came first, and comes out of the humus; and
/// poor soil starts with less.
#[test]
fn nitrogen_handed_over_replaces_the_guess() {
    let t = celsius(10);
    let start = |organic_pm: i64| {
        let mut w = World::new(1, 1, 1, 1, t);
        let mut c = Cell::solid_of(SOIL, 1000, 200, t, &w.subs);
        let all = c.solid_mass().0;
        c.solid = [Mass(all * organic_pm / 1_000), Mass(0), Mass(all - all * organic_pm / 1_000)];
        c.set_temperature(t, &w.subs);
        w.set(0, 0, 0, c);
        let sim = Sim::new(w, Sky::NIGHT);
        let mut rot = Rot::new();
        rot.adopt_all(&sim);
        (sim, rot)
    };
    let (sim, mut rot) = start(40); // the soil table's own share
    let (rich, poor) = (rot.soil_n([0; 3]), start(8).1.soil_n([0; 3]));
    assert!((poor * 5 - rich).abs() * 50 <= rich, "a fifth as rich, a fifth of the nitrogen: {poor} of {rich}");
    let humus = rot.patches[&[0; 3]].n[SOM] as i64;
    assert_eq!(rot.give_n([0; 3], 0, &sim), 0);
    assert_eq!(rot.soil_nitrogen([0; 3]), Some((0, 0)), "an exhausted cell starts empty");
    assert_eq!(rot.give_n([0; 3], 3_000, &sim), 3_000);
    assert_eq!(rot.soil_nitrogen([0; 3]), Some((3_000, 0)));
    assert_eq!(rot.patches[&[0; 3]].n[SOM] as i64, humus - 3_000);
    rot.check(&sim).unwrap();
    // Urine first or last, the same; and the cell it brought in is listed.
    let either = |urine_first: bool| {
        let mut rot = Rot::new();
        if urine_first { rot.add_ammonium(&sim, [0; 3], 50_000); } else { rot.adopt(&sim, [0; 3]); }
        assert_eq!(rot.on_a_guess().collect::<Vec<_>>(), [[0; 3]]);
        rot.give_n([0; 3], 3_000, &sim);
        assert_eq!(rot.on_a_guess().count(), 0, "handed over");
        if !urine_first { rot.add_ammonium(&sim, [0; 3], 50_000); }
        rot.check(&sim).unwrap();
        rot.soil_nitrogen([0; 3])
    };
    assert_eq!((either(true), either(false)), (Some((53_000, 0)), Some((53_000, 0))));
    // Soil with next to no mineral matter is taken on with less than the
    // usual guess, and that is what is taken back.
    let bare = {
        let mut w = sim.world.clone();
        let mut c = *w.get(0, 0, 0);
        c.solid[fv_core::cell::MINERAL].0 = 28_000;
        c.set_temperature(t, &w.subs);
        w.set(0, 0, 0, c);
        Sim::new(w, Sky::NIGHT)
    };
    let either = |urine_first: bool| {
        let mut rot = Rot::new();
        rot.adopt(&bare, [0; 3]);
        if urine_first { assert_eq!(rot.add_ammonium(&bare, [0; 3], 5_000), 5_000); }
        assert_eq!(rot.give_n([0; 3], 3_000, &bare), 3_000);
        if !urine_first { assert_eq!(rot.add_ammonium(&bare, [0; 3], 5_000), 5_000); }
        rot.check(&bare).unwrap();
        // Taken on again, as anyone may ask: nothing is lost.
        assert!(rot.adopt(&bare, [0; 3]) && rot.rot_deposit(&bare, [0; 3]));
        rot.soil_nitrogen([0; 3])
    };
    assert_eq!((either(true), either(false)), (Some((8_000, 0)), Some((8_000, 0))));
    // A day late: what is left is within a hundredth of the urine's.
    let mut late = Rot::new();
    let mut day = Sim::new(sim.world.clone(), Sky::NIGHT);
    late.add_ammonium(&day, [0; 3], 50_000);
    late.advance(&mut day, DAY_MS);
    late.give_n([0; 3], 0, &day);
    late.check(&day).unwrap();
    let left = late.soil_n([0; 3]);
    eprintln!("handed over a day late: {left} µg of nitrogen left of urine's 50 000");
    assert!((left - 50_000).abs() < 500);
}

/// A man's bladder over three soil cells: its nitrogen goes in as ammonium,
/// tracked before or not, turns to nitrate over the weeks, and none of it is
/// made or lost unseen; stone takes none.
#[test]
fn urines_nitrogen_goes_into_the_soil_as_ammonium() {
    let t = celsius(12);
    let each = 1_300_000 * CELL_VOLUME_ML / 1_000 / 3; // as strong in a cell of any size
    let mut w = World::new(3, 1, 2, 1, t);
    for x in 0..3 { w.set(x, 0, 0, Cell::solid_of(SOIL, 1000, 250, t, &w.subs)) }
    let mut sim = Sim::new(w, Sky::NIGHT);
    let (mut rot, mut dry) = (Rot::new(), Rot::new());
    dry.adopt_all(&sim);
    rot.adopt(&sim, [0, 0, 0]);
    let n = |r: &Rot, x: usize| r.soil_nitrogen([x, 0, 0]).unwrap();
    for x in 0..3 {
        assert_eq!(rot.add_ammonium(&sim, [x, 0, 0], each), each);
        assert_eq!(n(&rot, x), (n(&dry, x).0 + each, n(&dry, x).1), "all of it, as ammonium");
    }
    assert_eq!(rot.add_ammonium(&sim, [0, 0, 1], each), 0, "none in the air");
    assert_eq!(rot.add_ammonium(&sim, [0, 0, 0], i64::MAX / 4), sim.world.get(0, 0, 0).solid[fv_core::cell::MINERAL].0 - n(&dry, 0).0 - n(&dry, 0).1 - each, "no more than the cell's mineral matter");
    rot.check(&sim).unwrap();
    let mut bare = Sim::new(sim.world.clone(), Sky::NIGHT);
    let mut rot = Rot::new();
    for x in 0..3 { rot.add_ammonium(&sim, [x, 0, 0], each); }
    rot.advance(&mut sim, 28 * DAY_MS);
    dry.advance(&mut bare, 28 * DAY_MS);
    rot.check(&sim).unwrap();
    assert_eq!((sim.energy_gap(), sim.mass_gap(), sim.first_impossible()), (0, 0, None));
    let more = |f: fn((i64, i64)) -> i64| (0..3).map(|x| f(n(&rot, x)) - f(n(&dry, x))).sum::<i64>();
    let (ammonium, nitrate, lost) = (more(|v| v.0), more(|v| v.1), rot.volatilised - dry.volatilised);
    eprintln!("of 1300 mg of urine's nitrogen, 28 days on at 12 °C: {} mg ammonium, {} nitrate, {} lost as ammonia", ammonium / 1_000, nitrate / 1_000, lost / 1_000);
    assert!(nitrate > ammonium, "mostly nitrate by then");
    assert!((ammonium + nitrate + lost - 3 * each).abs() < 13_000, "all accounted for, within 1 %");
}

/// Urea breaks down as its formula says: a gram takes 0.30 g of water and
/// gives 0.73 g of carbon dioxide, 0.57 g stays, 0.47 g of that nitrogen;
/// with the books exact and the soil no warmer or cooler, on either clock. None in stone, or
/// with too little water, or more than there is.
#[test]
fn urea_breaks_down_to_ammonium_and_carbon_dioxide() {
    use fv_core::{cell::MINERAL, substance::Gas};
    let t = celsius(12);
    let mut w = World::new(3, 1, 1, 1, t);
    w.set(0, 0, 0, Cell::solid_of(SOIL, 1000, 250, t, &w.subs));
    w.set(1, 0, 0, Cell::solid_of(SOIL, 1000, 0, t, &w.subs));
    w.set(2, 0, 0, Cell::solid_of(STONE, 1000, 0, t, &w.subs));
    let mut sim = Sim::new(w, Sky::NIGHT);
    let mut rot = Rot::new();
    rot.adopt(&sim, [0; 3]);
    // (As strong in a cell of any size.)
    let of = |v: i64| v * CELL_VOLUME_ML / 1_000;
    let urea = of(1_000_000);
    for clock in [book::Clock::Climate, book::Clock::Local] {
        let co2_there = |s: &Sim| s.books.climate_gas[Gas::CarbonDioxide as usize] as i64 + s.world.get(0, 0, 0).gas[Gas::CarbonDioxide as usize].0;
        let (before, air) = (*sim.world.get(0, 0, 0), co2_there(&sim));
        let mut done = false;
        sim.edit_kept(|w, books| done = book::break_urea(w, books, [0; 3], urea, clock));
        assert!(done);
        let c = *sim.world.get(0, 0, 0);
        let (co2, water, mineral) = (co2_there(&sim) - air, before.water.0 - c.water.0, before.solid[MINERAL].0 - c.solid[MINERAL].0);
        assert_eq!((co2, water, mineral), (of(732_800), of(300_000), of(432_800)));
        assert_eq!(c.gas[Gas::CarbonDioxide as usize].0 > before.gas[Gas::CarbonDioxide as usize].0, clock == book::Clock::Local, "into the soil's own air as it is played");
        let (was, is) = (before.solid_temperature(&sim.world.subs).0, c.solid_temperature(&sim.world.subs).0);
        // (As it is played the gas goes with less heat than the matter it was held, and the
        // rest, a tenth of a degree's, stays.)
        assert!((was - is).abs() <= if clock == book::Clock::Climate { 1 } else { 150 }, "{was} → {is} mK, {clock:?}");
        assert_eq!((sim.energy_gap(), sim.mass_gap(), sim.first_impossible()), (0, 0, None));
    }
    // Handed over, it is still urea, with all its nitrogen.
    let n0 = rot.soil_nitrogen([0; 3]).unwrap();
    let n = urea * 1_000 / 2_144;
    assert_eq!(rot.add_urea(&mut sim, [0; 3], urea), Some(n));
    assert_eq!((rot.whole_urea([0; 3]), rot.soil_nitrogen([0; 3])), (n, Some(n0)));
    for at in [[1, 0, 0], [2, 0, 0], [3, 0, 0]] { assert_eq!(rot.add_urea(&mut sim, at, urea), None, "{at:?}") }
    assert_eq!(rot.add_urea(&mut sim, [0; 3], i64::MAX), None, "more than there is");
    assert_eq!(rot.add_urea(&mut sim, [0; 3], -5), None);
    assert_eq!((sim.energy_gap(), sim.mass_gap(), sim.first_impossible()), (0, 0, None));
    rot.check(&sim).unwrap();
}

/// The share (‰) of a urine patch's nitrogen lost to the air as ammonia in the
/// first `days`, 1 g of urea in 100 g of water to a litre of moist topsoil: 47 g
/// of nitrogen a square metre, where that soaks 10 cm down.
fn lost_as_ammonia(tc: i64, days: i64) -> i64 { lost_of(1_000_000, 100, tc, days * DAY_MS, None) }

/// The same with `urea` µg in `wet` g of water to a litre of soil, after `ms`, stepped by
/// `step` ms or in one go.
fn lost_of(urea: i64, wet: i64, tc: i64, ms: i64, step: Option<i64>) -> i64 {
    let t = celsius(tc);
    // 10 cm of soil, in cells of any size.
    let k = (100 / CELL_MM) as usize;
    let run = |urea: i64| {
        let mut w = World::new(1, 1, k, 1, t);
        for z in 0..k {
            let mut c = Cell::solid_of(SOIL, 1000, 200, t, &w.subs);
            c.solid[fv_core::cell::MINERAL].0 += urea;
            if urea > 0 { c.water.0 += wet * 1_000 * CELL_VOLUME_ML }
            c.set_temperature(t, &w.subs);
            w.set(0, 0, z, c);
        }
        let mut sim = Sim::new(w, Sky::NIGHT);
        let mut rot = Rot::new();
        let mut n = 0;
        for z in 0..k { rot.adopt(&sim, [0, 0, z]); n += rot.add_urea(&mut sim, [0, 0, z], urea).unwrap_or(0) }
        match step { Some(s) => for _ in 0..ms / s { rot.step(&mut sim, s, book::Clock::Climate) }, None => rot.advance(&mut sim, ms) }
        rot.check(&sim).unwrap();
        assert_eq!((sim.energy_gap(), sim.mass_gap(), sim.first_impossible()), (0, 0, None));
        (rot.volatilised, n)
    };
    let ((with, n), (without, _)) = (run(urea * CELL_VOLUME_ML / 1_000), run(0));
    (with - without) * 1_000 / n
}

/// Cattle's urine on pasture near Lincoln, New Zealand: 60 g of nitrogen a square metre in 6 mm of water on
/// soil at 18 °C lost 25.5 % of it as ammonia, and 79 % of all that was
/// lost there had gone by day 6, when the patches, let go over the first three days, were
/// three to six days old (Laubach et al. 2013; the
/// patch as Móring et al. 2016 give it). That counts dung too, which is slower.
/// `kin::URINE_AMMONIA` is fitted to the first of
/// the two, and only that; the second is a check, a tenth of all either side [own].
#[test]
fn cattles_urine_loses_ammonia_as_laubach_measured() {
    let urea = 600_000 * 2_144 / 1_000;
    let by = [3, 4, 5, 6].map(|d| lost_of(urea, 60, 18, d * DAY_MS, None));
    let all = lost_of(urea, 60, 18, 51 * DAY_MS / 4, None);
    eprintln!("cattle's urine at 18 °C: {by:?} ‰ of its nitrogen gone as ammonia by days 3, 4, 5 and 6, {all} by 12.75");
    let early = by.iter().sum::<i64>() * 250 / all;
    assert!((245..=265).contains(&all), "{all} ‰, not 255");
    assert!((690..=890).contains(&early), "{early} ‰ of it by day 6, not 790");
}

/// A trace of urine on ground rich in ammonium from something else (under a carcass) lets no
/// more of it go than its own share, however long the steps. (It once set all of it going at urine's pace.)
#[test]
fn a_trace_of_urine_sets_no_other_ammonium_free() {
    let lost = |urea: i64, step: i64| {
        let t = celsius(18);
        let mut w = World::new(1, 1, 1, 1, t);
        w.set(0, 0, 0, Cell::solid_of(SOIL, 1000, 250, t, &w.subs));
        let mut sim = Sim::new(w, Sky::NIGHT);
        let mut rot = Rot::new();
        let of = |v: i64| v * CELL_VOLUME_ML / 1_000;
        rot.add_ammonium(&sim, [0; 3], of(1_500_000));
        if urea > 0 { rot.add_urea(&mut sim, [0; 3], urea).unwrap(); }
        for _ in 0..2 * DAY_MS / step { rot.step(&mut sim, step, book::Clock::Climate) }
        rot.check(&sim).unwrap();
        rot.volatilised
    };
    for step in [600_000, DAY_MS] {
        let (none, trace, some) = (lost(0, step), lost(3, step), lost(1_000, step));
        eprintln!("ammonia lost in two days by {} minutes: {none} µg without urine, {trace} with 3 µg of urea, {some} with a milligram", step / 60_000);
        assert!((trace - none).abs() * 20 <= none && (some - none).abs() <= none / 20 + 466, "{none}, {trace}, {some}");
    }
}

/// What takes the ammonium takes the alkali with it, so a patch whose ammonium roots drank
/// is ordinary soil again, and takes long steps again.
#[test]
fn urines_alkali_goes_with_its_ammonium() {
    let t = celsius(12);
    let mut w = World::new(1, 1, 1, 1, t);
    w.set(0, 0, 0, Cell::solid_of(SOIL, 1000, 250, t, &w.subs));
    let mut sim = Sim::new(w, Sky::NIGHT);
    let mut rot = Rot::new();
    rot.add_urea(&mut sim, [0; 3], 1_000_000 * CELL_VOLUME_ML / 1_000).unwrap();
    rot.advance(&mut sim, 2 * DAY_MS);
    assert!(rot.patches[&[0; 3]].alkali > 0);
    // Half of it: what is left still saves and loads.
    rot.soil_take_n([0; 3], rot.soil_n([0; 3]) / 2);
    rot.check(&sim).unwrap();
    save::decode(&save::encode(&rot, &sim), &sim).unwrap();
    rot.soil_take_n([0; 3], i64::MAX);
    rot.advance(&mut sim, 30 * DAY_MS);
    let p = rot.patches[&[0; 3]];
    assert_eq!((p.urea, p.alkali), (0, 0));
}

/// A urine patch loses its ammonia alike by the minute, by the day and in one go.
#[test]
fn urine_goes_alike_by_the_minute_and_by_the_day() {
    for tc in [5, 18] {
        let of = |step| lost_of(1_000_000, 100, tc, 8 * DAY_MS, step);
        let (minutes, days, once) = (of(Some(60_000)), of(Some(DAY_MS)), of(None));
        eprintln!("urine's nitrogen gone as ammonia in 8 days at {tc} °C: {minutes} ‰ by the minute, {days} by the day, {once} in one go");
        assert!((minutes - days).abs() <= 3 && (once - days).abs() <= 1, "{minutes}, {days}, {once}");
    }
}

/// A known gap, 24 December 2026, less wide since the 29th, when none was lost: now 13 % is
/// in summer's warmth, within the bounds, and 5.5 % in winter's, just under them. In the field sheep's urine on
/// pasture lost 22 % of its nitrogen as ammonia in summer, 25 % in autumn and
/// 12 % in winter, nearly all in 100 to 200 hours (Sherlock 1984, thesis,
/// abstract read). Soil turns alkaline where urea breaks down, which lets far more go than
/// its ammonium alone would. Nothing here is fitted to these
/// (`cattles_urine_loses_ammonia_as_laubach_measured`). The bounds are half to half again of the
/// winter's and summer's, and the temperatures ours [own].
#[test]
#[should_panic(expected = "of urine's nitrogen lost")] // fv-soak/known-gaps/
fn a_urine_patch_loses_as_much_ammonia_as_in_the_field() {
    let (winter, summer) = (lost_as_ammonia(5, 8), lost_as_ammonia(18, 8));
    eprintln!("sheep's urine: {winter} ‰ of its nitrogen gone as ammonia in 8 days at 5 °C (120 in winter), {summer} at 18 (220 in summer)");
    assert!((61..=183).contains(&winter) && (111..=333).contains(&summer), "{winter} and {summer} ‰ of urine's nitrogen lost at 5 and 18 °C");
}

/// In pasture half of urine's urea was gone in 3.0 hours in summer and 4.7 in autumn
/// (Sherlock & Goh 1984, as Móring et al. 2016 restate them, read). None goes at once.
#[test]
fn urines_urea_takes_hours_to_break_down() {
    let t = celsius(12);
    let mut w = World::new(1, 1, 1, 1, t);
    w.set(0, 0, 0, Cell::solid_of(SOIL, 1000, 250, t, &w.subs));
    let mut sim = Sim::new(w, Sky::NIGHT);
    let mut rot = Rot::new();
    rot.adopt(&sim, [0; 3]);
    let had = rot.soil_nitrogen([0; 3]).unwrap().0;
    rot.add_urea(&mut sim, [0; 3], 1_000_000).unwrap();
    let gone = (rot.soil_nitrogen([0; 3]).unwrap().0 - had) * 1_000 / 466_417;
    assert!(gone < 50, "{gone} ‰ of the urea gone at once");
    // Half of it when? Watched by the ten minutes, warm and cool.
    let half = |tc: i64| {
        let t = celsius(tc);
        let mut w = World::new(1, 1, 1, 1, t);
        w.set(0, 0, 0, Cell::solid_of(SOIL, 1000, 250, t, &w.subs));
        let mut sim = Sim::new(w, Sky::NIGHT);
        let mut rot = Rot::new();
        let n = rot.add_urea(&mut sim, [0; 3], 1_000_000).unwrap();
        (1..=600).find(|_| { rot.step(&mut sim, 600_000, book::Clock::Climate); rot.whole_urea([0; 3]) * 2 <= n }).expect("broken down in 100 hours") as f64 / 6.0
    };
    let (warm, cool) = (half(20), half(13));
    eprintln!("half of the urea is gone in {warm:.1} hours at 20 °C and {cool:.1} at 13");
    assert!((2.7..=3.3).contains(&warm) && (4.2..=5.4).contains(&cool));
}

/// The carbon dioxide of urine's urea comes into the soil's own air as the urea breaks
/// down, and seeps out from there, as the engine's gases do, without bursting the pores:
/// a gram of urea in a cell of soil under open air, played for two hours. (This test
/// looked at the cell at once until 29 December 2026, when urea broke down at once and
/// its carbon dioxide went straight to the air at large. Now there is none at once.)
#[test]
fn urines_carbon_dioxide_seeps_out_through_the_soil() {
    use fv_core::substance::Gas;
    const CO2: usize = Gas::CarbonDioxide as usize;
    let t = celsius(18);
    let run = |urea: i64| {
        let mut w = World::new(8, 8, 8, 1, t);
        for z in 0..3 { for y in 0..8 { for x in 0..8 { w.set(x, y, z, Cell::solid_of(SOIL, 1000, 200, t, &w.subs)) } } }
        let mut sim = Sim::new(w, Sky::NIGHT);
        let mut rot = Rot::new();
        rot.adopt(&sim, [4, 4, 2]);
        if urea > 0 { rot.add_urea(&mut sim, [4, 4, 2], urea).unwrap(); }
        let in_soil = |s: &Sim| (0..3).flat_map(|z| (0..64).map(move |i| [i % 8, i / 8, z])).map(|p: [usize; 3]| s.world.get(p[0], p[1], p[2]).gas[CO2].0).sum::<i64>();
        let gone = |s: &Sim| s.world.get(4, 4, 3).gas[CO2].0;
        let (mut most, mut above, mut mild, mut cool) = (0, 0, t, t);
        for k in 0..2 * 3_600 * 1_000 / fv_core::world::TICK.0 {
            sim.step();
            rot.after_tick(&mut sim);
            if k % 1_200 == 0 { most = most.max(sim.world.get(4, 4, 2).gas[CO2].0); above = above.max(gone(&sim)); let now = mean_solid_temperature(sim.world.get(4, 4, 2), &sim.world.subs); (mild, cool) = (mild.max(now), cool.min(now)) }
        }
        rot.check(&sim).unwrap();
        assert_eq!((sim.energy_gap(), sim.mass_gap(), sim.first_impossible()), (0, 0, None));
        rot.catch_up(&mut sim, book::Clock::Local); // (Quiet ground takes its steps by turns.)
        (rot.whole_urea([4, 4, 2]), most, above, in_soil(&sim), sim.world.get(4, 4, 2).gas.iter().map(|g| g.0).sum::<i64>(), [mild, cool])
    };
    let (with, without) = (run(1_000_000), run(0));
    // As fast by the clock that skips: as much is whole as after two hours at one or other of
    // the warmest and the coolest that the soil was (it cools a little under a night sky).
    let [fewest, most] = with.5.map(|t| {
        let mut w = World::new(1, 1, 1, 1, t);
        w.set(0, 0, 0, Cell::solid_of(SOIL, 1000, 200, t, &w.subs));
        let mut sim = Sim::new(w, Sky::NIGHT);
        let mut rot = Rot::new();
        rot.add_urea(&mut sim, [0; 3], 1_000_000).unwrap();
        rot.advance(&mut sim, 2 * 3_600_000);
        rot.whole_urea([0; 3])
    });
    eprintln!("urea's nitrogen still whole after two hours: {} µg played, {fewest} to {most} skipped", with.0);
    assert!(with.0 * 100 >= fewest * 99 && with.0 * 100 <= most * 101, "{} played, {fewest} to {most} skipped", with.0);
    let made = (466_417 - with.0) * 2_144 / 1_000 * 7_328 / 10_000;
    let still = with.3 - without.3;
    eprintln!("two hours on: {made} µg of carbon dioxide made from urea, {still} of it still in the soil; at most {} in the wet cell's air (its gases {} µg, {} without) and {} just above", with.1, with.4, without.4, with.2);
    assert!(made > 150_000, "{made} µg made");
    assert!(with.1 > without.1, "{} µg of the urea's carbon dioxide in the soil's air", with.1 - without.1);
    assert!(with.2 > without.2 && still < made, "and out of it: {still} of {made} µg still there");
    assert!(with.4 < 2 * without.4, "without bursting its pores");
}

//! A meadow on real days: the plants' own grass on 1.2 m of soil under Lyneham's weather,
//! with every cell of its soil rotted by the full model. For `tests/meadow.rs` and the
//! example `meadow_supply`.
//!
//! Mineral nitrogen is taken out every five days, as roots would, and counted: none washes
//! out. The grass isn't short of any (fv-plants doesn't know of it yet), so it drops as much
//! dead matter as it ever will, with the nitrogen rot files dead grass and roots with.

use fv_core::{cell::*, rad::Sky, sim::Sim, substance::*, units::*, world::World};
use fv_plants::{calendar::{Climate, DAYS_PER_YEAR}, flora::Flora};
use fv_rot::{kin, kin::DAY_MS, mean_solid_temperature, Rot};
use fv_weather::Lyneham;
use std::collections::BTreeMap;

/// Organic matter by 20 cm layer from the ground down, ‰, as the generator makes open
/// ground (`SOIL_ORGANIC` in fv-core's gen.rs), and as it did until 28 December 2026.
pub const BY_DEPTH: [i64; 6] = [60, 34, 22, 18, 13, 10];
#[allow(dead_code)]
pub const EVEN: [i64; 6] = [60; 6];
/// The layers told apart, in 10 cm: 0 to 30 cm, 30 to 50, 50 to 70, 70 to 100.
pub const LAYERS: [(usize, usize); 4] = [(0, 3), (3, 5), (5, 7), (7, 10)];
const STONE_CELLS: usize = 2;

/// One year of it. Nitrogen in kg a hectare: from April to September, and in all.
pub struct Year {
    /// Turned mineral by the full model.
    pub given: [f64; 2],
    /// What `Rot::quiet_release` says such ground gives from its humus.
    pub quiet: [f64; 2],
    /// How fast humus rots by its warmth and wetness, against 10 °C and moist, in the
    /// top 20 cm and from 40 to 60 cm.
    pub pace: [f64; 2],
    /// Water in the top 20 cm in June to August, ‰ of its pores.
    pub summer: f64,
    /// Organic matter that isn't alive, t of carbon a hectare by [`LAYERS`], at its end.
    pub carbon: [f64; 4],
}

fn hand_over(flora: &Flora, rot: &mut Rot, sim: &Sim, last: &mut BTreeMap<[usize; 3], i64>) {
    let mut now: BTreeMap<_, _> = flora.live_soil_volatile(sim).into_iter().collect();
    for (at, _) in flora.grass_cells(sim) { if let Some(v) = flora.grass_volatile_at(sim, at) { now.insert(at, v); } }
    for c in last.keys() { if !now.contains_key(c) { rot.set_live_volatile(*c, 0, sim) } }
    for (&c, &v) in &now { rot.set_live_volatile(c, v, sim) }
    rot.set_covered(flora.covered_columns(sim));
    *last = now;
}

/// `n` by `n` cells of it from 1962 on, year by year, with the carbon it began with
/// first; and the rot at the end.
pub fn meadow(years: u32, n: usize, organic: [i64; 6]) -> ([f64; 4], Vec<Year>, Rot) {
    let k = (100 / CELL_MM) as usize;
    let soil = 12 * k;
    let t = celsius(5);
    let mut w = World::new(n, n, (STONE_CELLS + soil + 4 * k).next_multiple_of(8), 11, t);
    let subs = w.subs.clone();
    let top = STONE_CELLS + soil;
    for y in 0..n { for x in 0..n {
        for z in 0..STONE_CELLS { w.set(x, y, z, Cell::solid_of(STONE, 1000, 2, t, &subs)) }
        for z in STONE_CELLS..top {
            let mut c = Cell::solid_of(SOIL, 1000, 200, t, &subs);
            let all = c.solid_mass().0;
            let v = all * organic[(top - 1 - z) / (2 * k)] / 1_000 * 2 / 3;
            (c.solid[VOLATILE].0, c.solid[CHAR].0, c.solid[MINERAL].0) = (v, v / 2, all - v - v / 2);
            c.set_temperature(t, &subs);
            w.set(x, y, z, c);
        }
        w.set(x, y, top, Cell { living: true, ..Cell::solid_of(GRASS, 1000, 1_200, t, &subs) });
    } }
    fv_core::scene::bond_all(&mut w, fv_core::scene::natural_bonds);
    let mut sim = Sim::new(w, Sky::afternoon());
    let mut flora = Flora::new(&sim, 5, 0);
    flora.climate = Climate::lyneham();
    flora.rot_on = true;
    let mut rot = Rot::new();
    let mut last = BTreeMap::new();
    rot.adopt_all(&sim);
    hand_over(&flora, &mut rot, &sim, &mut last);
    // µg from this ground to kg from a hectare.
    let kg_ha = |ug: f64| ug * 10.0 / ((n * n) as f64 * FACE_MM2 as f64);
    let columns = || (0..n).flat_map(move |y| (0..n).map(move |x| (x, y)));
    let carbon = |sim: &Sim, rot: &Rot| LAYERS.map(|(a, b)| {
        let ug: f64 = columns().flat_map(|(x, y)| (a * k..b * k).map(move |d| [x, y, top - 1 - d])).map(|at| {
            let c = sim.world.get(at[0], at[1], at[2]);
            if c.substance == SOIL { (c.solid[VOLATILE].0 + c.solid[CHAR].0) as f64 - rot.live(at) as f64 * 1.263 } else { 0.0 }
        }).sum();
        kg_ha(ug) * 0.484 / 1_000.0
    });
    let began = carbon(&sim, &rot);
    let years = (0..years).map(|year| {
        let (mut given, mut quiet, mut pace, mut summer) = ([0.0f64; 2], [0.0f64; 2], [0.0f64; 2], (0.0, 0.0));
        for doy in 0..DAYS_PER_YEAR {
            let green = (90..273).contains(&doy);
            flora.grow_days(&mut sim, 1);
            hand_over(&flora, &mut rot, &sim, &mut last);
            rot.weather_ahead([Lyneham::on(year * DAYS_PER_YEAR + doy)]);
            rot.advance(&mut sim, DAY_MS);
            for (x, y) in columns() { for d in 0..soil {
                let c = sim.world.get(x, y, top - 1 - d);
                if c.substance != SOIL { continue }
                let t = mean_solid_temperature(c, &subs);
                let q = rot.quiet_release(c, d, t, true, &subs, DAY_MS) as f64;
                quiet[1] += q;
                if green { quiet[0] += q }
                let wet = kin::wfps(c, &subs);
                let f = kin::f_temp_humus(t) as f64 / kin::f_temp_humus(celsius(10)) as f64 * kin::f_wet_humus(wet) as f64 / kin::ONE as f64;
                let share = f / (n * n * 2 * k) as f64 / DAYS_PER_YEAR as f64;
                if d < 2 * k { pace[0] += share }
                if (4 * k..6 * k).contains(&d) { pace[1] += share }
                if d < 2 * k && (150..245).contains(&doy) { summer.0 += wet as f64; summer.1 += 1.0 }
            } }
            if doy % 5 == 4 || doy + 1 == DAYS_PER_YEAR || doy == 89 || doy == 272 {
                let got: i64 = columns().flat_map(|(x, y)| (STONE_CELLS..top).map(move |z| [x, y, z])).map(|at| rot.soil_take_n(at, i64::MAX)).sum();
                given[1] += got as f64;
                if green { given[0] += got as f64 }
            }
        }
        rot.check(&sim).unwrap();
        assert_eq!((sim.energy_gap(), sim.mass_gap(), sim.first_impossible()), (0, 0, None));
        Year { given: given.map(kg_ha), quiet: quiet.map(kg_ha), pace, summer: summer.0 / summer.1, carbon: carbon(&sim, &rot) }
    }).collect();
    (began, years, rot)
}

/// What a figure comes to on average over the years from `from` on.
pub fn mean(years: &[Year], from: usize, of: impl Fn(&Year) -> f64) -> f64 { years[from..].iter().map(of).sum::<f64>() / (years.len() - from) as f64 }

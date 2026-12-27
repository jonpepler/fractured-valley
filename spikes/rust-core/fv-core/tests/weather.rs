//! A day's weather on the slow clock ([`fv_core::weather`]).

use fv_core::cell::Cell;
use fv_core::rad::Sky;
use fv_core::sim::Sim;
use fv_core::substance::*;
use fv_core::tables::tables;
use fv_core::units::*;
use fv_core::weather::*;
use fv_core::world::World;

const DAY: i64 = 86_400_000;
const VAP: usize = Gas::Vapour as usize;

/// `deep` cells of moist soil, turf on it, air over it, at `t` °C (`n` a
/// multiple of 8, or the rest of the box is air).
fn ground(n: usize, deep: usize, over: usize, t: i64) -> Sim {
    let mut w = World::new(n, n, deep + over, 1, celsius(t));
    for x in 0..n { for y in 0..n {
        for z in 0..deep { w.set(x, y, z, Cell::solid_of(SOIL, 1000, 200, celsius(t), &w.subs)) }
        w.set(x, y, deep, Cell::solid_of(GRASS, 1000, 1_200, celsius(t), &w.subs));
    } }
    Sim::new(w, Sky::NIGHT)
}
fn exact(s: &Sim, what: &str) { assert_eq!((s.energy_gap(), s.mass_gap(), s.first_impossible()), (0, 0, None), "{what}") }
fn humid(t: Temperature, permille: i64) -> i64 { tables().saturated_at(t) * permille / 1_000 }

#[test]
fn the_ground_follows_the_days_and_the_books_close() {
    let mut s = ground(8, 8, 8, 15);
    // A stone wall, a pool, and a covered hollow with air in it.
    let subs = s.world.subs.clone();
    for z in 9..13 { s.world.set(2, 2, z, Cell::solid_of(STONE, 1000, 0, celsius(15), &subs)) }
    s.world.set(5, 5, 7, Cell::puddle(80, celsius(15), &subs));
    s.world.set(6, 2, 4, Cell::air(celsius(15), &subs));
    let mut s = Sim::new(s.world.clone(), Sky::NIGHT);
    for (day, (t, rh)) in [(15, 800), (22, 600), (30, 400), (8, 950), (2, 900), (12, 700)].into_iter().enumerate() {
        assert!(s.relax_to_weather(celsius(t), humid(celsius(t), rh), DAY));
        exact(&s, &format!("day {day}"));
        let air = s.world.get(1, 6, 12);
        assert!((air.gas_temperature().0 - celsius(t).0).abs() <= 1);
        assert!((air.gas[VAP].0 * 1_000 / CELL_VOLUME_ML - humid(celsius(t), rh)).abs() <= 1);
        for c in &s.world.cells {
            let (a, b, g) = (c.surface_temperature(&s.world.subs).0, c.solid_temperature(&s.world.subs).0, c.gas_temperature().0);
            if c.has_solid() { assert!((a - b).abs() <= 2 && (a - g).abs() <= 2, "one temperature: {a} {b} {g}") }
            let room = tables().saturated_at(Temperature(g)) * c.gas_volume_ml(&s.world.subs) / 1_000;
            assert!(c.gas[VAP].0 <= room + room / 1_000 + 1, "no pore over-full of vapour");
        }
    }
    // The ticks after start quietly: no storm, nothing raining out.
    for _ in 0..40 { s.step(); exact(&s, "ticks after") }
    let fastest = s.flow.vel.iter().flatten().map(|v| v.abs()).max().unwrap();
    let mist = s.world.cells.iter().map(|c| c.gas[Gas::Droplets as usize].0).sum::<i64>();
    eprintln!("after the skip: fastest air {fastest} mm/s, {mist} µg of mist");
}

/// A year's swing 15 °C either way: soil at depth `z` swings by e^(−z/D),
/// D = √(2α/ω) (Carslaw & Jaeger), and is later by z/D radians.
#[test]
fn a_years_swing_fades_and_lags_with_depth_as_theory_says() {
    let per_m = 1_000 / CELL_MM as usize;
    let deep = 6 * per_m;
    let mut s = ground(8, deep, 4, 15);
    let c = s.world.get(0, 0, 5);
    let alpha = s.world.subs[SOIL as usize].conductivity as f64 / 1_000.0 / (c.heat_capacity(&s.world.subs).0 as f64 / 1e9 / (CELL_VOLUME_ML as f64 / 1e6));
    let d = (2.0 * alpha / (std::f64::consts::TAU / (365.0 * 86_400.0))).sqrt();
    let depths = [2usize, 10, 20, 30].map(|n| n * per_m / 10);
    let mut swing = [(i64::MAX, i64::MIN, 0); 4];
    for day in 0..365 * 3 {
        let t = Temperature(celsius(15).0 + (15_000.0 * (std::f64::consts::TAU * day as f64 / 365.0).sin()) as i64);
        assert!(s.relax_to_weather(t, humid(t, 700), DAY));
        if day < 730 { continue }
        for (k, &n) in depths.iter().enumerate() {
            let v = s.world.get(0, 0, deep - 1 - n).solid_temperature(&s.world.subs).0;
            swing[k].0 = swing[k].0.min(v);
            if v > swing[k].1 { swing[k].1 = v; swing[k].2 = day - 730 }
        }
    }
    exact(&s, "three years");
    eprintln!("soil diffusivity {alpha:.2e} m²/s, yearly damping depth {d:.2} m");
    for (k, &n) in depths.iter().enumerate() {
        let z = (n as f64 + 0.5) / per_m as f64;
        let (want, late) = (15.0 * (-z / d).exp(), z / d / std::f64::consts::TAU * 365.0);
        let got = (swing[k].1 - swing[k].0) as f64 / 2_000.0;
        let lag = swing[k].2 as f64 - 91.25;
        eprintln!("{z:.2} m down: ±{got:.2} °C (theory {want:.2}), {lag:.0} days late (theory {late:.0})");
        assert!((got / want - 1.0).abs() < 0.10, "{z} m: ±{got} against ±{want}");
        assert!((lag - late).abs() < 6.0, "{z} m: {lag} days late against {late}");
    }
}

/// Labelled gap: no ice yet, so what holds water stops just above freezing,
/// while dry stone and the air go as cold as the day.
#[test]
fn wet_ground_stops_just_above_freezing_and_dry_stone_doesnt() {
    let mut s = ground(8, 4, 12, 5);
    for z in 6..10 { let c = Cell::solid_of(STONE, 1000, 0, celsius(5), &s.world.subs); s.world.set(1, 1, z, c) }
    let mut s = Sim::new(s.world.clone(), Sky::NIGHT);
    for _ in 0..30 { s.relax_to_weather(celsius(-12), humid(celsius(-12), 900), DAY); }
    exact(&s, "a hard month");
    for c in s.world.cells.iter().filter(|c| c.water.0 > 0) { assert!(c.solid_temperature(&s.world.subs).0 >= WET_MIN.0 - 5) }
    assert!((s.world.get(1, 1, 8).solid_temperature(&s.world.subs).0 - celsius(-12).0).abs() < 100);
    assert!((s.world.get(3, 3, 8).gas_temperature().0 - celsius(-12).0).abs() <= 1);
}

/// A fire is not the weather's to put out.
#[test]
fn what_burns_is_left_alone() {
    let mut s = ground(8, 4, 12, 15);
    let mut c = Cell::solid_of(WOOD, 1000, 0, celsius(15), &s.world.subs);
    c.set_temperature(celsius(500), &s.world.subs);
    c.lit = true;
    s.world.set(1, 1, 5, c);
    let mut s = Sim::new(s.world.clone(), Sky::NIGHT);
    s.relax_to_weather(celsius(3), humid(celsius(3), 900), DAY);
    assert_eq!(*s.world.get(1, 1, 5), c);
    exact(&s, "beside a fire");
}

/// A save keeps the air outside as the day left it, so a peer handed the
/// world carries on in step; one without any weather is as it always was.
#[test]
fn a_save_keeps_the_days_air() {
    use fv_core::checkpoint::{export, import};
    let mut s = ground(8, 4, 12, 15);
    assert!(!export(&s).windows(4).any(|b| b == b"AIR1"));
    s.relax_to_weather(celsius(6), humid(celsius(6), 950), DAY);
    let mut t = import(&export(&s));
    assert_eq!(t.world.outside_air, s.world.outside_air);
    for k in 0..20 { s.step(); t.step(); assert_eq!(s.hash(), t.hash(), "tick {k}") }
}

/// The labelled gap above: with ice, moist ground would freeze in a hard
/// month. (When it does: `WET_MIN` goes, and what stands in for ice in
/// fv-rot's `book::rewarm`, `book::soak` and `dry::water_lost`.)
#[test]
#[should_panic(expected = "moist ground freezes in a hard month")] // known-gaps/
fn moist_ground_freezes() {
    let mut s = ground(8, 4, 12, 5);
    for _ in 0..30 { s.relax_to_weather(celsius(-12), humid(celsius(-12), 900), DAY); }
    assert!(s.world.get(3, 3, 3).solid_temperature(&s.world.subs) < celsius(0), "moist ground freezes in a hard month");
}

/// A generated valley isn't brought to the weather yet: nothing in it
/// changes, and no edits are kept for the cells that aren't resident.
#[test]
fn a_generated_valley_is_left_as_it_was() {
    use fv_core::gen::{Edits, Generator, Params};
    let g = Generator::new(7, Params::default());
    let (bx, by) = ((g.params().valley_x / 8) as i32 + 6, 20);
    let (lo, hi) = g.column_span(bx, by);
    let w = g.pool(Edits::new(), [bx, by, lo], [2, 2, (hi - lo + 3) as usize], (g.params().floor_z / 8) as i32);
    let mut sim = Sim::new(w, Sky::NIGHT);
    let before = sim.hash();
    assert!(!sim.relax_to_weather(celsius(5), 5_000, DAY));
    assert_eq!(sim.hash(), before);
}

//! Bucket stores: infiltration, soil water, groundwater.

use water::soil::{green_ampt_f, Soil, SoilType};
use water::{Grid, Open};

fn flat(n: usize, dx: i64, slope_um_per_cell: i64) -> Grid {
    let z: Vec<i64> = (0..n * n).map(|p| 10_000_000 - slope_um_per_cell * (p % n) as i64).collect();
    Grid::from_samples(n, n, 1, &z, dx, 1, 1)
}

/// Ponded water over a loam at residual content: cumulative infiltration
/// follows Green–Ampt's solution.
#[test]
fn ponded_infiltration_follows_green_ampt() {
    let mut g = flat(3, 1_000, 0);
    let ty = SoilType { depth: 3_000_000, ..SoilType::LOAM };
    let mut soil = Soil::new(&g, ty, 0, 300, 0);
    let a = 1_000_000i64;
    for c in 0..9 { g.m[c] = 500_000 * a } // 50 cm ponded
    let w0 = soil.w[4];
    let t0 = soil.total(&g);
    for (k, hours) in [1i64, 3, 6].iter().enumerate() {
        let until = hours * 3_600_000;
        let mut t = if k == 0 { 0 } else { [1i64, 3, 6][k - 1] * 3_600_000 };
        while t < until { soil.step(&mut g, 1_000, 0); t += 1_000 }
        let f = (soil.w[4] - w0) as f64 / a as f64 / 1e6; // m
        let ga = green_ampt_f(0.944e-6, 0.0889, 0.436, *hours as f64 * 3600.0);
        eprintln!("Green–Ampt: after {hours} h, {:.1} mm infiltrated against {:.1} mm ({:+.1} %)", f * 1e3, ga * 1e3, 100.0 * (f / ga - 1.0));
        assert!((f / ga - 1.0).abs() < 0.05);
    }
    assert_eq!(soil.total(&g), t0);
}

/// Rain harder than the soil can take runs off a slope (Hortonian); the
/// books close over all three stores, the edge and the rain.
#[test]
fn heavy_rain_runs_off_and_the_books_close() {
    let mut g = flat(32, 2_000, 4_000); // 2 m columns, 0.2 % fall towards +x
    g.open = Open { x1: true, ..Open::default() };
    let mut soil = Soil::new(&g, SoilType::LOAM, 2_000_000, 300, 10_000);
    // After a wet week: the soil at field capacity.
    for w in soil.w.iter_mut() { *w = SoilType::LOAM.theta_fc * SoilType::LOAM.depth / 1_000 * 4_000_000 }
    let t0 = soil.total(&g);
    let mut t = 0;
    while t < 3_600_000 {
        let dt = g.cfl_ms().min(10_000);
        if t < 1_800_000 { g.rain(30_000, dt) } // 30 mm/h for 30 min, ~9× the loam's Ks
        g.step(dt);
        soil.step(&mut g, dt, 200); // 0.2 mm/h potential evaporation
        t += dt;
    }
    let books = soil.total(&g) + g.books.outflow + soil.books.evaporated - g.books.rain;
    assert_eq!(books, t0);
    assert!(g.first_negative().is_none() && soil.w.iter().all(|&v| v >= 0) && soil.g.iter().all(|&v| v >= 0));
    let (rain, out, inf) = (g.books.rain as f64 / 1e12, g.books.outflow as f64 / 1e12, soil.books.infiltrated as f64 / 1e12);
    eprintln!("storm on loam: rain {rain:.1} m³, ran off {out:.1} m³, soaked in {inf:.1} m³");
    assert!(out > 0.3 * rain, "most of a storm far above Ks runs off");
    assert!(inf > 0.05 * rain);
}

/// A recharged aquifer drains sideways to a low column (a river), where it
/// seeps out: baseflow that goes on after the rain.
#[test]
fn groundwater_drains_to_a_valley_as_baseflow() {
    // A V-shaped valley across x, river column in the middle (x = 8).
    let n = 17;
    let z: Vec<i64> = (0..n * n).map(|p| 10_000_000 + 200_000 * ((p % n) as i64 - 8).abs()).collect();
    let mut g = Grid::from_samples(n, n, 1, &z, 5_000, 1, 1);
    let mut soil = Soil::new(&g, SoilType::SAND, 3_000_000, 300, 1_000_000); // aquifer K 1 mm/s (gravel)
    let a = 25_000_000i64;
    // Fill each aquifer to 30 cm below its soil.
    for c in 0..n * n { soil.g[c] = (soil.ground[c] - soil.ty.depth - 300_000 - soil.base[c]) * 300 / 1_000 * a }
    let t0 = soil.total(&g);
    let mut seeped = vec![];
    for hour in 0..48 {
        let s0 = soil.books.seeped;
        for _ in 0..360 { soil.step(&mut g, 10_000, 0) }
        if hour % 12 == 11 { seeped.push((soil.books.seeped - s0) as f64 / 1e12) }
    }
    assert_eq!(soil.total(&g), t0);
    assert!(soil.g.iter().all(|&v| v >= 0));
    let river_water: i64 = (0..n).map(|j| g.m[j * n + 8]).sum();
    eprintln!("baseflow: seepage per hour at hours 12/24/36/48: {:?} m³; water at the river {:.1} m³", seeped, river_water as f64 / 1e12);
    assert!(seeped[0] > 0.0 && seeped[3] > 0.0, "the valley keeps seeping");
    assert!(seeped[3] < seeped[0], "and the baseflow recedes");
}

//! Work order 14: checkpoints (`water::ck`, `Grid::save`/`Grid::load`).
//!
//! A model saved, loaded into one built the same way, and stepped on must
//! end exactly where the same model stepped on without the round trip:
//! every field, compared through the bytes of a second save.

use water::air3d::{stretched_levels, Air};
use water::ck::Ck;
use water::ground3d::Ground;
use water::mix3d::Mix;
use water::moist3d::{Moist, CPD};
use water::press3d::Solver;
use water::shower::Shower;
use water::trig3d::Trigger;
use water::{Grid, Open};

/// A 3×3 grid of 409.6 m columns, 4×4 samples each, falling 1 % along +x,
/// open on every side.
fn slope() -> Grid {
    let (dx, s) = (409_600i64, 4usize);
    let w = 3 * s;
    let z: Vec<i64> = (0..w * w).map(|k| { let x = (k % w) as i64; 10_000_000 - x * dx / s as i64 * 10 }).collect();
    let mut g = Grid::from_samples(3, 3, s, &z, dx, 16, 4).with_mass_unit(4);
    g.open = Open { x0: true, x1: true, y0: true, y1: true };
    g
}

fn rain_steps(g: &mut Grid, n: usize) {
    for _ in 0..n {
        let dt = g.cfl_ms().min(5_000);
        g.rain(40_000, dt);
        g.step(dt);
    }
}

fn saved(g: &Grid) -> Vec<u8> {
    let mut w = Vec::new();
    g.save(&mut w);
    w
}

#[test]
fn a_grid_resumed_from_a_checkpoint_goes_on_exactly() {
    let mut straight = slope();
    rain_steps(&mut straight, 120);

    let mut a = slope();
    rain_steps(&mut a, 60);
    let ck = saved(&a);
    let mut b = slope();
    b.load(&mut &ck[..]);
    assert_eq!(saved(&b), ck, "load then save gives the same bytes");
    rain_steps(&mut b, 60);

    assert_eq!(saved(&b), saved(&straight));
    assert!(straight.m.iter().any(|&m| m > 0), "the test moved water");
}

/// A moist, unstable box with ground, sub-grid mixing and the stochastic
/// trigger: every part of a weather run that keeps state.
fn weather_box() -> Shower {
    let n = 6;
    let dx = 409_600;
    let theta = |z: f64| if z < 1_500_000.0 { 300.0 } else { 300.0 + 4.0 * (z - 1_500_000.0) / 1e6 };
    let dz = stretched_levels();
    let nz = dz.len();
    let mut air = Air::new_sounding(n, n, dx, dz, vec![false; n * n * nz], false, &theta, Solver::Mg { pre: 1, post: 1 }, 1_000_000);
    air.max_iters = 8;
    let mo0 = Moist::new(&air, vec![0; nz]);
    let qv0: Vec<i64> = (0..nz).map(|k| {
        let t = (air.cpi[k] as f64 / CPD as f64) * theta(air.zc[k] as f64);
        mo0.qsat(t as i64, k, 0) * 900 / 1_000
    }).collect();
    let mo = Moist::new(&air, qv0.clone());
    for i in 0..air.m.len() { let q = (air.m[i] as i128 * qv0[i % nz] as i128 / 1_000_000_000) as i64; mo.add_vapour(&mut air, i, q) }
    air.moist = Some(Box::new(mo));
    air.mix = Some(Box::new(Mix::new(&air, &vec![100; n * n])));
    let samples = vec![10_000_000i64; n * n];
    let mut grid = Grid::from_samples(n, n, 1, &samples, dx, 1, 1);
    for c in 0..n * n { grid.m[c] = 5_000 * grid.col_area() }
    let mut sh = Shower::new(air, grid, &vec![10_000_000; n * n], &vec![700; n * n], 288_150, 11 * 3_600_000);
    sh.ground = Some(Ground::new(&sh.air, &vec![100; n * n], 295_150));
    let mut tg = Trigger::new(n * n, 7);
    tg.a_heat = 5_000;
    tg.a_vap = 5_000;
    sh.trig = Some(tg);
    sh
}

fn weather_steps(sh: &mut Shower, secs: i64) {
    let end = sh.t + secs * 1_000;
    while sh.t < end {
        let dt = sh.air.max_dt(15_000).min(end - sh.t);
        sh.step(dt);
    }
}

fn put(sh: &Shower) -> Vec<u8> {
    let mut w = Vec::new();
    sh.put(&mut w);
    w
}

#[test]
fn a_weather_run_resumed_from_a_checkpoint_goes_on_exactly() {
    let mut straight = weather_box();
    weather_steps(&mut straight, 1_200);

    let mut a = weather_box();
    weather_steps(&mut a, 600);
    let ck = put(&a);
    let mut b = weather_box();
    b.take(&mut &ck[..]);
    assert_eq!(put(&b), ck, "load then save gives the same bytes");
    weather_steps(&mut b, 600);

    // Timing counters (ns) differ run to run; zero them on both sides.
    for sh in [&mut straight, &mut b] {
        sh.air.ns_solve = 0;
        sh.air.ns_total = 0;
        sh.air.moist.as_ref().unwrap().ns.set(0);
        sh.air.mix.as_mut().unwrap().ns = 0;
        sh.ground.as_mut().unwrap().ns = 0;
        sh.trig.as_mut().unwrap().ns = 0;
    }
    assert_eq!(put(&b), put(&straight));
    assert!(straight.air.w.iter().any(|&w| w != 0), "the test moved air");
}

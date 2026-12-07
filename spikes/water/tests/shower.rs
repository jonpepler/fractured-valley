//! Work order 9: moisture, microphysics and the surface coupling.

use water::air3d::{stretched_levels, Air};
use water::moist3d::{Moist, CPD};
use water::press3d::Solver;
use water::shower::Shower;
use water::Grid;

/// A moist box of `n`² columns at 409.6 m over flat ground at 10 m, with
/// a base θ(z) and relative humidity `rh` (‰) of saturation everywhere
/// (vapour capped at `qmax` ppb), and a warm bubble of `amp` mK.
fn moist_box(n: usize, theta: &dyn Fn(f64) -> f64, rh: i64, qmax: i64, amp: i64) -> Shower {
    let dx = 409_600;
    let dz = stretched_levels();
    let nz = dz.len();
    let mut air = Air::new_sounding(n, n, dx, dz, vec![false; n * n * nz], false, theta, Solver::Mg { pre: 1, post: 1 }, 1_000_000);
    air.max_iters = 8;
    let mo0 = Moist::new(&air, vec![0; nz]);
    let qv0: Vec<i64> = (0..nz).map(|k| {
        let t = (air.cpi[k] as f64 / CPD as f64) * theta(air.zc[k] as f64);
        (mo0.qsat(t as i64, k, 0) * rh / 1_000).min(qmax)
    }).collect();
    let mo = Moist::new(&air, qv0.clone());
    for i in 0..air.m.len() { let q = (air.m[i] as i128 * qv0[i % nz] as i128 / 1_000_000_000) as i64; mo.add_vapour(&mut air, i, q) }
    air.moist = Some(Box::new(mo));
    let c = n as i64 * dx / 2;
    air.bubble(c, c, 1_500_000, 2_000_000, 1_500_000, amp);
    let samples = vec![10_000_000i64; n * n];
    let grid = Grid::from_samples(n, n, 1, &samples, dx, 1, 1);
    Shower::new(air, grid, &vec![10_000_000; n * n], &vec![500; n * n], 288_150, 0)
}

/// Runs `secs` of the box with the sun off, checking every book each step.
fn run(sh: &mut Shower, secs: i64) {
    let (m0, e0, aw0) = sh.air.total();
    let gw0 = sh.ground_water();
    let ge0 = sh.ground_energy();
    let end = sh.t + secs * 1_000;
    while sh.t < end {
        let dt = sh.air.max_dt(15_000).min(end - sh.t);
        sh.step(dt);
        let mo = sh.moist().books;
        let b = sh.books;
        let (m, e, aw) = sh.air.total();
        assert_eq!(m, m0);
        assert_eq!(e + sh.air.books.work, e0 + mo.from_surface_e - mo.to_ground_e, "air energy");
        assert_eq!(aw, aw0 + mo.from_surface_m - mo.to_ground_m, "air water");
        assert_eq!(sh.ground_water(), gw0 + b.landed_m - b.evap_open - b.evap_soil, "ground water");
        assert_eq!(aw + sh.ground_water(), aw0 + gw0, "total water");
        assert_eq!(sh.ground_energy(), ge0 + b.landed_e - b.evap_e_ground - b.edge_e, "ground enthalpy");
        assert!(sh.air.m.iter().all(|&v| v > 0));
        assert!(sh.air.q.iter().chain(&sh.air.qc).chain(&sh.air.qr).chain(&sh.grid.m).chain(&sh.frost.snow).all(|&v| v >= 0));
    }
}

#[test]
fn condensing_keeps_energy_and_warms_the_air_by_its_latent_heat() {
    // One supersaturated cell: the adjustment moves vapour to cloud at
    // constant e, and the air warms by ≈ L·dm/(c_p·m).
    let th = |z: f64| 300.0 + 3.0 * z / 1e6;
    let mut sh = moist_box(3, &th, 900, 30_000_000, 0);
    let a = &mut sh.air;
    let i = a.ci(1, 1, 2);
    let mo = a.moist.take().unwrap();
    let extra = a.m[i] / 200; // +5 g/kg
    mo.add_vapour(a, i, extra);
    let (t0, _) = mo.temp(a, i);
    let (e0, w0) = (a.e[i], a.q[i] + a.qc[i]);
    let mut mo = mo;
    mo.vt_rain = 0; mo.vt_snow = 0; // no fall: this cell's own books
    mo.micro(a, 1);
    let (t1, _) = mo.temp(a, i);
    assert_eq!(a.e[i], e0);
    assert_eq!(a.q[i] + a.qc[i] + a.qr[i], w0);
    let dm = a.qc[i];
    assert!(dm > extra / 20, "condensed {dm} of {extra}");
    let expect = 2_450_000i128 * dm as i128 * 1_000 / (CPD as i128 * a.m[i] as i128); // mK
    let got = (t1 - t0) as i128;
    assert!((got - expect).abs() * 10 < expect, "warmed {got} mK, latent heat says {expect}");
    // After the step the cell is at saturation (within the linearisation).
    let qs = mo.qsat(t1, 2, 0) as i128 * a.m[i] as i128 / 1_000_000_000;
    assert!((a.q[i] as i128 - qs).abs() * 50 < qs, "vapour {} against saturation {}", a.q[i], qs);
}

#[test]
fn a_moist_bubble_rains_onto_the_ground_with_exact_books_and_reruns_identically() {
    // Nearly saturated, conditionally unstable air (θ rising 2 K/km) and a
    // 2 K bubble: cloud, then rain into the surface water.
    let th = |z: f64| 300.0 + 2.0 * z / 1e6;
    let mut a = moist_box(8, &th, 950, 16_000_000, 2_000);
    let mut b = moist_box(8, &th, 950, 16_000_000, 2_000);
    a.q0 = 0; b.q0 = 0;
    run(&mut a, 2_400);
    run(&mut b, 2_400);
    assert!(a.moist().books.condensed > 0);
    assert!(a.books.landed_m > 0, "no rain reached the ground");
    assert!(a.grid.m.iter().any(|&m| m > 0));
    assert_eq!((&a.air.m, &a.air.e, &a.air.q, &a.air.qc, &a.air.qr), (&b.air.m, &b.air.e, &b.air.q, &b.air.qc, &b.air.qr));
    assert_eq!((&a.grid.m, &a.water_e, &a.air.w), (&b.grid.m, &b.water_e, &b.air.w));
}

#[test]
fn cold_air_snows_onto_the_snowpack() {
    // A cold moist sounding (ground near −16 °C, so the ice share at the ground is over a half): precipitation lands as snow.
    let th = |z: f64| 258.0 + 0.0 * z / 1e6;
    let mut sh = moist_box(8, &th, 1_000, 4_000_000, 3_000);
    sh.q0 = 0;
    run(&mut sh, 5_400);
    let mo = sh.moist().books;
    assert!(sh.books.landed_snow_m > 0, "no snow landed (landed {} µg, condensed {}, auto {}, precip evaporated {})", sh.books.landed_m, mo.condensed, mo.auto, mo.rain_evap);
    assert!(sh.frost.snow.iter().any(|&s| s > 0));
}

#[test]
fn the_sun_evaporates_water_and_heats_the_air_with_exact_books() {
    let th = |z: f64| 300.0 + 3.0 * z / 1e6;
    let mut sh = moist_box(6, &th, 500, 16_000_000, 0);
    sh.t = 12 * 3_600_000;
    let e0 = sh.air.total().1;
    run(&mut sh, 1_800);
    assert!(sh.books.sensible > 0 && sh.books.evap_soil > 0);
    assert!(sh.air.total().1 > e0);
}

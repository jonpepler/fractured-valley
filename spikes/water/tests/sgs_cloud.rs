//! Work order 14: the statistical cloud scheme in the saturation
//! adjustment (`water::moist3d::SgsCloud`).

use water::air3d::{stretched_levels, Air};
use water::moist3d::{Moist, SgsCloud, CPD};
use water::press3d::Solver;
use water::shower::Shower;
use water::Grid;

/// A moist box of `n`² columns at 409.6 m over flat ground, θ(z), relative
/// humidity `rh` ‰ everywhere, a warm bubble of `amp` mK.
fn moist_box(n: usize, theta: &dyn Fn(f64) -> f64, rh: i64, amp: i64) -> Shower {
    moist_box_rh(n, theta, &|_| rh, amp)
}

/// `moist_box` with relative humidity `rh(z)` ‰ (z in mm).
fn moist_box_rh(n: usize, theta: &dyn Fn(f64) -> f64, rh: &dyn Fn(f64) -> i64, amp: i64) -> Shower {
    let dx = 409_600;
    let dz = stretched_levels();
    let nz = dz.len();
    let mut air = Air::new_sounding(n, n, dx, dz, vec![false; n * n * nz], false, theta, Solver::Mg { pre: 1, post: 1 }, 1_000_000);
    air.max_iters = 8;
    let mo0 = Moist::new(&air, vec![0; nz]);
    let qv0: Vec<i64> = (0..nz).map(|k| {
        let t = (air.cpi[k] as f64 / CPD as f64) * theta(air.zc[k] as f64);
        (mo0.qsat(t as i64, k, 0) * rh(air.zc[k] as f64) / 1_000).min(16_000_000)
    }).collect();
    let mo = Moist::new(&air, qv0.clone());
    for i in 0..air.m.len() { let q = (air.m[i] as i128 * qv0[i % nz] as i128 / 1_000_000_000) as i64; mo.add_vapour(&mut air, i, q) }
    air.moist = Some(Box::new(mo));
    let c = n as i64 * dx / 2;
    if amp != 0 { air.bubble(c, c, 1_500_000, 2_000_000, 1_500_000, amp) }
    let samples = vec![10_000_000i64; n * n];
    let grid = Grid::from_samples(n, n, 1, &samples, dx, 1, 1);
    Shower::new(air, grid, &vec![10_000_000; n * n], &vec![500; n * n], 288_150, 0)
}

fn with_pdf(sh: &mut Shower, tri: bool, tab: Vec<i64>) {
    let sc = SgsCloud::new(&sh.air, tri, tab, 100, 500, 1_000_000);
    sh.air.moist.as_mut().unwrap().sgs_cloud = Some(sc);
}

/// Runs `secs` with the sun off, checking every book each step.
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
        assert_eq!(e + sh.air.books.work, e0 + mo.from_surface_e - mo.to_ground_e, "air energy, latent heat included");
        assert_eq!(aw, aw0 + mo.from_surface_m - mo.to_ground_m, "air water");
        assert_eq!(aw + sh.ground_water(), aw0 + gw0, "total water");
        assert_eq!(sh.ground_energy(), ge0 + b.landed_e - b.evap_e_ground - b.edge_e, "ground enthalpy");
        assert!(sh.air.q.iter().chain(&sh.air.qc).chain(&sh.air.qr).all(|&v| v >= 0), "negative water");
    }
}

fn state(sh: &Shower) -> Vec<i128> { [&sh.air.q, &sh.air.qc, &sh.air.qr, &sh.air.w].iter().flat_map(|v| v.iter().map(|&x| x as i128)).chain(sh.air.e.iter().copied()).collect() }

#[test]
fn the_closed_forms_match_the_distributions() {
    // E[max(s, 0)] against a fine numerical mean, uniform and triangular.
    let air = Air::new(2, 2, 409_600, stretched_levels(), vec![false; 4 * 24], false, 0, Solver::Mg { pre: 1, post: 1 }, 1_000_000);
    for tri in [false, true] {
        let sc = SgsCloud::new(&air, tri, vec![100], 100, 500, 1_000_000);
        let b = 1_000_000i128;
        for s in (-1_200_000i128..=1_200_000).step_by(100_000) {
            let (mut num, mut den) = (0f64, 0f64);
            for j in 0..20_000 {
                let x = -1.0 + (j as f64 + 0.5) / 10_000.0; // in units of b
                let p = if tri { 1.0 - x.abs() } else { 1.0 };
                num += p * (s as f64 + x * b as f64).max(0.0);
                den += p;
            }
            let e = sc.mean_pos(s, b) as f64;
            assert!((e - num / den).abs() < 1e-4 * b as f64, "tri {tri} s {s}: {e} against {}", num / den);
        }
    }
}

#[test]
fn a_zero_width_reproduces_the_all_or_nothing_adjustment() {
    let th = |z: f64| 300.0 + 3.0 * z / 1e6;
    let mut a = moist_box(4, &th, 900, 3_000);
    let mut b = moist_box(4, &th, 900, 3_000);
    with_pdf(&mut b, false, vec![0]);
    run(&mut a, 1_200);
    run(&mut b, 1_200);
    assert_eq!(state(&a), state(&b));
}

#[test]
fn a_near_saturated_cell_holds_sub_grid_cloud_with_exact_books() {
    // 97 % humidity and no motion: the all-or-nothing adjustment makes no
    // cloud; with a 5 % half-width the scheme does, every book exact, and
    // a rerun is identical.
    let th = |z: f64| 300.0 + 3.0 * z / 1e6;
    let mut a = moist_box(3, &th, 970, 0);
    run(&mut a, 600);
    assert_eq!(a.air.qc.iter().sum::<i64>(), 0);
    for tri in [false, true] {
        let mut b = moist_box(3, &th, 970, 0);
        with_pdf(&mut b, tri, vec![50]);
        run(&mut b, 600);
        let qc: i64 = b.air.qc.iter().sum();
        assert!(qc > 0, "tri {tri}: no sub-grid cloud");
        let mut c = moist_box(3, &th, 970, 0);
        with_pdf(&mut c, tri, vec![50]);
        run(&mut c, 600);
        assert_eq!(state(&b), state(&c), "rerun");
    }
}

#[test]
fn a_moist_bubble_rains_with_the_scheme_on_and_exact_books() {
    let th = |z: f64| 300.0 + 3.0 * z / 1e6;
    let mut sh = moist_box(5, &th, 900, 3_000);
    with_pdf(&mut sh, false, vec![30, 40, 50, 60, 70, 80, 90, 100, 60, 30, 10]);
    run(&mut sh, 2_400);
    let mo = sh.moist().books;
    assert!(mo.condensed > 0 && sh.books.landed_m > 0, "{mo:?}");
    let zi = &sh.moist().sgs_cloud.as_ref().unwrap().zi;
    assert!(zi.iter().all(|&z| z > 0), "z_i found: {zi:?}");
}

#[test]
fn the_gradient_closure_reads_its_neighbours() {
    // s rising 1 000 ppb per cell in x, 300 per cell in y and 0 in z: Δ·|∇s̄|
    // is √(1000² + 300²) = 1044 everywhere, at the edges one-sided.
    let th = |z: f64| 300.0 + 3.0 * z / 1e6;
    let sh = moist_box(4, &th, 900, 0);
    let a = &sh.air;
    let mut sc = SgsCloud::gradient(a, 287);
    let nz = a.nz;
    for i in 0..a.m.len() { let c = i / nz; sc.sbar[i] = (c % 4) as i64 * 1_000 + (c / 4) as i64 * 300 }
    for i in 0..a.m.len() { assert_eq!(sc.grad(a, i), 1_044, "cell {i}") }
    // A missing neighbour on both sides gives no gradient in that direction.
    sc.sbar.iter_mut().for_each(|v| *v = i64::MIN);
    sc.sbar[5 * nz + 3] = 7;
    assert_eq!(sc.grad(a, 5 * nz + 3), 0);
}

#[test]
fn the_gradient_closure_makes_sub_grid_cloud_with_exact_books() {
    // c = 0 is the all-or-nothing adjustment bit for bit. A uniform 97 %
    // box has almost no gradient, so the fitted c makes no cloud there;
    // under a dry layer (99.5 % below 1.5 km, 85 % above) the step gives
    // the cells below it a wide distribution and sub-grid cloud, with every
    // book exact, and a rerun is identical.
    let th = |z: f64| 300.0 + 3.0 * z / 1e6;
    let step = |z: f64| if z < 1_500_000.0 { 995 } else { 850 };
    let grad = |sh: &mut Shower, c: i64| { let sc = SgsCloud::gradient(&sh.air, c); sh.air.moist.as_mut().unwrap().sgs_cloud = Some(sc) };
    let mut plain = moist_box(3, &th, 970, 0);
    run(&mut plain, 600);
    let mut zero = moist_box(3, &th, 970, 0);
    grad(&mut zero, 0);
    run(&mut zero, 600);
    assert_eq!(state(&plain), state(&zero));
    let mut quiet = moist_box(3, &th, 970, 0);
    grad(&mut quiet, 287);
    run(&mut quiet, 600);
    assert_eq!(quiet.air.qc.iter().sum::<i64>(), 0, "cloud from no gradient");
    let mut dry_top = moist_box_rh(3, &th, &step, 0);
    run(&mut dry_top, 600);
    assert_eq!(dry_top.air.qc.iter().sum::<i64>(), 0, "all-or-nothing makes none here");
    let mut b = moist_box_rh(3, &th, &step, 0);
    grad(&mut b, 287);
    run(&mut b, 600);
    assert!(b.air.qc.iter().sum::<i64>() > 0, "no sub-grid cloud under the step");
    let mut c = moist_box_rh(3, &th, &step, 0);
    grad(&mut c, 287);
    run(&mut c, 600);
    assert_eq!(state(&b), state(&c), "rerun");
    // and a raining bubble keeps its books
    let mut sh = moist_box(5, &th, 900, 3_000);
    grad(&mut sh, 287);
    run(&mut sh, 2_400);
    assert!(sh.moist().books.condensed > 0 && sh.books.landed_m > 0);
}

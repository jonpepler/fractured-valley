//! Work order 13: the stochastic trigger (`trig3d`).

use water::air3d::{stretched_levels, Air};
use water::moist3d::{Moist, CPD};
use water::press3d::Solver;
use water::shower::Shower;
use water::trig3d::Trigger;
use water::Grid;

/// A sunlit moist box of `n`² columns at `dx` over flat ground (10 m), its
/// base θ rising 3 K/km, relative humidity 70 %.
fn sun_box(n: usize, dx: i64) -> Shower {
    let th = |z: f64| 300.0 + 3.0 * z / 1e6;
    let f = 409_600 / dx;
    let dz: Vec<i64> = stretched_levels().iter().flat_map(|&d| std::iter::repeat(d / f).take(f as usize)).collect();
    let nz = dz.len();
    let mut air = Air::new_sounding(n, n, dx, dz, vec![false; n * n * nz], false, &th, Solver::Mg { pre: 1, post: 1 }, 1_000_000);
    air.max_iters = 8;
    let mo0 = Moist::new(&air, vec![0; nz]);
    let qv0: Vec<i64> = (0..nz).map(|k| { let t = (air.cpi[k] as f64 / CPD as f64) * th(air.zc[k] as f64); (mo0.qsat(t as i64, k, 0) * 700 / 1_000).min(14_000_000) }).collect();
    let mo = Moist::new(&air, qv0.clone());
    for i in 0..air.m.len() { let q = (air.m[i] as i128 * qv0[i % nz] as i128 / 1_000_000_000) as i64; mo.add_vapour(&mut air, i, q) }
    air.moist = Some(Box::new(mo));
    let grid = Grid::from_samples(n, n, 1, &vec![10_000_000i64; n * n], dx, 1, 1);
    Shower::new(air, grid, &vec![10_000_000; n * n], &vec![600; n * n], 288_150, 12 * 3_600_000)
}

#[test]
fn the_field_depends_only_on_world_position_time_and_seed() {
    let a = Trigger::new(1, 42);
    let b = Trigger::new(1, 42);
    let c = Trigger::new(1, 43);
    let mut same = 0;
    for k in 0..200i64 {
        let (x, y, t) = (k * 377_123 - 20_000_000, k * 991_001 % 50_000_000, 36_000_000 + k * 13_000);
        let v = a.eta_at(x, y, t);
        assert_eq!(v, b.eta_at(x, y, t));
        assert!((-1_000..=1_000).contains(&v));
        if v == c.eta_at(x, y, t) { same += 1 }
    }
    assert!(same < 10, "another seed gives another field");
    // Continuous in space and time: neighbours 1 m and 1 s apart differ little.
    for k in 0..100i64 {
        let (x, y, t) = (k * 1_234_567, k * 7_654_321, 40_000_000 + k * 61_000);
        assert!((a.eta_at(x, y, t) - a.eta_at(x + 1_000, y, t)).abs() <= 5);
        assert!((a.eta_at(x, y, t) - a.eta_at(x, y, t + 1_000)).abs() <= 5);
    }
    // A 409.6 m grid and a 102.4 m grid see the same field at the same place.
    let s4 = sun_box(2, 409_600);
    let s1 = sun_box(8, 102_400);
    let mut t4 = Trigger::new(4, 42);
    let mut t1 = Trigger::new(64, 42);
    t4.field(&s4.air, 45_000_000);
    t1.field(&s1.air, 45_000_000);
    // Column (0,0) at 409.6 m is centred at 204.8 m; at 102.4 m the corner
    // shared by columns (1,1),(2,1),(1,2),(2,2) is there: their mean is close.
    let m = (t1.eta[9] + t1.eta[10] + t1.eta[17] + t1.eta[18]) / 4;
    assert!((t4.eta[0] - m).abs() <= 150, "{} against {}", t4.eta[0], m);
}

#[test]
fn the_trigger_keeps_every_book_exact_and_reruns_identically() {
    let run = || {
        let mut sh = sun_box(8, 409_600);
        let mut tg = Trigger::new(64, 7);
        tg.a_heat = 10_000; tg.a_vap = 10_000; tg.len_mm = 800_000;
        sh.trig = Some(tg);
        let (m0, e0, aw0) = sh.air.total();
        let gw0 = sh.ground_water();
        let end = sh.t + 1_800_000;
        while sh.t < end {
            let dt = sh.air.max_dt(15_000).min(end - sh.t);
            sh.step(dt);
            let mo = sh.moist().books;
            let (m, e, aw) = sh.air.total();
            assert_eq!(m, m0);
            assert_eq!(e + sh.air.books.work, e0 + mo.from_surface_e - mo.to_ground_e, "air energy");
            assert_eq!(aw, aw0 + mo.from_surface_m - mo.to_ground_m, "air water");
            assert_eq!(aw + sh.ground_water(), aw0 + gw0, "total water");
            assert!(sh.air.m.iter().all(|&v| v > 0));
            assert!(sh.air.q.iter().chain(&sh.air.qc).chain(&sh.air.qr).all(|&v| v >= 0));
        }
        let tb = sh.trig.as_ref().unwrap().books;
        assert!(tb.heat > 0 && tb.vapour > 0, "the trigger moved nothing");
        sh
    };
    let (a, b) = (run(), run());
    assert_eq!((&a.air.e, &a.air.q, &a.air.w), (&b.air.e, &b.air.q, &b.air.w));
}

#[test]
fn the_trigger_makes_the_lowest_air_vary_and_a_uniform_field_moves_nothing() {
    // Over flat, uniform ground the lowest air stays uniform without the
    // trigger; with it, columns differ, and the level's total is unchanged.
    let spread = |sh: &Shower| { let mo = sh.moist(); let t: Vec<i64> = (0..64).map(|c| mo.temp(&sh.air, c * sh.air.nz).0).collect(); t.iter().max().unwrap() - t.iter().min().unwrap() };
    let mut plain = sun_box(8, 409_600);
    let mut trig = sun_box(8, 409_600);
    let mut tg = Trigger::new(64, 7);
    tg.a_heat = 10_000; tg.a_vap = 10_000; tg.len_mm = 800_000;
    trig.trig = Some(tg);
    for _ in 0..20 { plain.step(15_000); trig.step(15_000) }
    assert!(spread(&plain) <= 2, "plain spread {} mK", spread(&plain));
    assert!(spread(&trig) > 50, "trigger spread {} mK", spread(&trig));
    // A field that is the same in every column moves nothing.
    let mut sh = sun_box(4, 409_600);
    let mut tg = Trigger::new(16, 7);
    tg.len_mm = 1_000_000_000_000; tg.tau_ms = 1_000_000_000_000; tg.every = 1;
    // (and the same box with a varying field does move something)
    let mut sh2 = sun_box(4, 409_600);
    let mut tg2 = Trigger::new(16, 7);
    tg2.len_mm = 400_000; tg2.every = 1;
    let e2 = sh2.air.e.clone();
    let mo2 = sh2.air.moist.take().unwrap();
    tg2.apply(&mut sh2.air, &mo2, &vec![(200_000, 300_000); 16], 43_200_000, 15_000);
    assert_ne!(sh2.air.e, e2);
    let (e0, q0) = (sh.air.e.clone(), sh.air.q.clone());
    let mo = sh.air.moist.take().unwrap();
    tg.apply(&mut sh.air, &mo, &vec![(200_000, 300_000); 16], 43_200_000, 15_000);
    assert_eq!((sh.air.e.clone(), sh.air.q.clone()), (e0, q0));
}

/// The display cloud fraction (`wx13::cover_rh`) is 0 below RH_c, rises with
/// humidity, is full where the cell holds cloud, and only reads the air; and
/// Kessler's threshold keeps WO9's 0.5 g/kg unless a run sets it.
#[test]
fn the_display_cloud_fraction_rises_with_humidity_and_reads_only() {
    let mut sh = sun_box(4, 409_600);
    assert_eq!(sh.moist().qc0, 500);
    let nz = sh.air.nz;
    let i = 3 * nz + 4; // a cell about 1 km up
    let mut last = -1;
    for rh in [600i64, 900, 950, 970, 990, 999] {
        let mo = sh.air.moist.take().unwrap();
        let (t, f) = mo.temp(&sh.air, i);
        let qs = (sh.air.m[i] as i128 * mo.qsat(t, i % nz, f) as i128 / 1_000_000_000) as i64;
        let target = qs * rh / 1_000;
        let d = target - sh.air.q[i];
        mo.add_vapour(&mut sh.air, i, d);
        let c = water::wx13::cover_rh(&sh.air, &mo, i, 950);
        sh.air.moist = Some(mo);
        assert!((0..=1_000).contains(&c));
        if rh <= 950 { assert_eq!(c, 0, "rh {rh}") }
        assert!(c >= last, "rh {rh}: {c} < {last}");
        last = c;
    }
    assert!(last > 750, "{last}"); // RH 99.9 %: 1 − √(1/50) ≈ 86 %, less the warming the vapour brings
    sh.air.qc[i] = sh.air.m[i] / 50_000; // 0.02 g/kg of cloud
    let mo = sh.air.moist.take().unwrap();
    assert_eq!(water::wx13::cover_rh(&sh.air, &mo, i, 950), 1_000);
    sh.air.moist = Some(mo);
    let before = (sh.air.m.clone(), sh.air.e.clone(), sh.air.q.clone(), sh.air.qc.clone(), sh.air.qr.clone());
    let p = water::wx13::cloud_profile_rh(&sh.air, 950);
    assert_eq!(p.len(), nz);
    assert!(p.iter().all(|&(_, c, h)| (0..=1_000).contains(&c) && (0..=1_000).contains(&h)));
    assert!(before == (sh.air.m.clone(), sh.air.e.clone(), sh.air.q.clone(), sh.air.qc.clone(), sh.air.qr.clone()));
}

/// A column's net exchange is the 5-point Laplacian of η. With bilinear
/// weights that vanishes inside every lattice cell (the forcing would sit on
/// the lattice's lines); the default smoothstep weights spread it through
/// the cells.
#[test]
fn the_net_forcing_is_spread_through_the_lattice_cells() {
    let mut tg = Trigger::new(1, 7);
    let (l, d, t) = (1_600_000i64, 409_600i64, 40_000_000i64);
    let lap = |tg: &Trigger, x: i64, y: i64| tg.eta_at(x, y, t) * 4 - tg.eta_at(x - d, y, t) - tg.eta_at(x + d, y, t) - tg.eta_at(x, y - d, t) - tg.eta_at(x, y + d, t);
    // Points whose 5-point stencil stays inside one lattice cell.
    let inside: Vec<(i64, i64)> = (0..20i64).flat_map(|i| (0..20i64).map(move |j| (i * l + 450_000, j * l + 1_150_000))).collect();
    let big = inside.iter().filter(|&&(x, y)| lap(&tg, x, y).abs() > 40).count();
    assert!(big * 2 > inside.len(), "smooth: only {big} of {} cell interiors forced", inside.len());
    tg.smooth = false;
    assert!(inside.iter().all(|&(x, y)| lap(&tg, x, y).abs() <= 8), "bilinear: Laplacian inside a cell should be ~0");
}

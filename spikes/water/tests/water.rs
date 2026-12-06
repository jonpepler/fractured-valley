use water::levels::TwoLevel;
use water::{stage_of, Curve, Grid, Open};

/// A bumpy bowl, `n×n` samples per side, `s` samples per column.
fn bowl(n: usize, s: usize, dx: i64, k: usize) -> Grid {
    let mut z = Vec::new();
    for y in 0..n { for x in 0..n {
        let (a, b) = (x as i64 - n as i64 / 2, y as i64 - n as i64 / 2);
        z.push(1_000 * (a * a + b * b) + 7_919 * ((x * 31 + y * 17) % 13) as i64);
    }}
    Grid::from_samples(n / s, n / s, s, &z, dx * s as i64 / s as i64, k, k.min(s))
}

#[test]
fn stage_inverts_mass() {
    let c = Curve::from_samples(vec![5, 900, 40, 40, 7_000, 12, 300, 1_000_000], 8);
    for eta in [5, 6, 39, 40, 41, 899, 900, 5_000, 2_000_000] {
        let m = 16 * c.wet(eta).1;
        assert_eq!(stage_of(&c, 16, m), eta, "eta {eta}");
    }
}

#[test]
fn lake_at_rest_stays_at_rest() {
    for (s, k) in [(1, 1), (4, 16), (4, 4)] {
        let mut g = bowl(64, s, 100, k);
        // Level at 400 mm: hollows under water, the rim dry.
        for c in 0..g.m.len() { g.m[c] = g.mass_at(c, 400_000) }
        let m0 = g.m.clone();
        for _ in 0..200 { g.step(50) }
        assert_eq!(g.m, m0, "s {s} k {k}: a lake at rest moved");
    }
}

#[test]
fn books_exact_and_nothing_negative_in_a_storm() {
    let mut g = bowl(128, 4, 400, 16);
    g.open = Open { x0: true, x1: false, y0: true, y1: false };
    let l0 = g.ledger();
    for t in 0..2_000 {
        g.rain(50_000, 200);
        g.step(200);
        assert_eq!(g.ledger(), l0, "tick {t}");
        assert_eq!(g.first_negative(), None, "tick {t}");
    }
    assert!(g.books.rain > 0);
    assert_eq!(g.stats.negative, 0);
}

#[test]
fn threads_do_not_change_results() {
    let run = |threads| {
        let pool = rayon::ThreadPoolBuilder::new().num_threads(threads).build().unwrap();
        pool.install(|| {
            let mut g = bowl(128, 1, 200, 1);
            g.open.x1 = true;
            for _ in 0..300 { g.rain(80_000, 100); g.step(100) }
            g.hash()
        })
    };
    assert_eq!(run(1), run(4));
}

/// Dam break onto a dry, frictionless bed: Ritter's front runs at 2·√(g·h0).
/// Local inertial drops the advection term, so the front is known to lag;
/// this records how far.
#[test]
fn dam_break_front() {
    let (n, dx, h0) = (800usize, 25i64, 100_000i64); // 20 m of 25 mm cells, 10 cm deep
    let z = vec![0i64; n * 3];
    let mut g = Grid::from_samples(n, 3, 1, &z, dx, 1, 1);
    g.n_milli = 0;
    for j in 0..3 { for i in 0..n / 4 { let c = j * n + i; g.m[c] = g.mass_at(c, h0) } }
    let l0 = g.ledger();
    let mut t = 0;
    while t < 2_000 { g.step(5); t += 5 }
    assert_eq!(g.ledger(), l0);
    // Front: the furthest cell holding more than 1 mm.
    let front = (0..n).filter(|&i| g.m[n + i] > g.mass_at(n + i, 1_000)).max().unwrap();
    let x = (front + 1 - n / 4) as f64 * dx as f64 / 1000.0;
    let ritter = 2.0 * (9.81f64 * 0.1).sqrt() * 2.0;
    eprintln!("dam break: front {x:.2} m after 2 s, Ritter {ritter:.2} m ({:.0} %)", 100.0 * x / ritter);
    // Measured: ~40 % (47 % of where Ritter's profile is 1 mm deep). The
    // scheme is meant for subcritical flow; a dry-bed dam break is not.
    assert!(x > 0.3 * ritter && x < 1.2 * ritter, "front {x} vs {ritter}");
}

/// Two levels: a pour on the fine patch spreads across the level edge with
/// exact books and nothing negative.
#[test]
fn two_levels_books_exact() {
    let mut z = Vec::new();
    for y in 0..32 { for x in 0..64 { z.push(-3_000 * x as i64 + 2_000 * ((x * 7 + y * 3) % 5) as i64) } }
    let fine_z: Vec<i64> = (0..16).flat_map(|y| (0..16).map(move |x| (x, y))).map(|(x, y)| z[(8 + y) * 64 + 4 + x]).collect();
    let coarse = Grid::from_samples(16, 8, 4, &z, 400, 16, 4);
    let fine = Grid::from_samples(16, 16, 1, &fine_z, 100, 1, 1);
    let mut t = TwoLevel { coarse, fine, r: 4, patch: [1, 2, 4, 4], pour: Some((8 * 16 + 8, 50_000_000)), poured: 0, register_total: 0, limited: 0 };
    t.restrict();
    let l0 = t.ledger();
    for k in 0..300 {
        if k == 150 { t.pour = None }
        t.step(200);
        assert_eq!(t.ledger(), l0, "step {k}");
        assert_eq!(t.first_negative(), None, "step {k}");
    }
    assert!(t.register_total > 0, "water crossed the level edge");
}

/// Steady flow down a wide uniform slope reaches Manning's normal depth,
/// h = (q·n/√S)^(3/5): the regime rivers are in.
#[test]
fn manning_normal_depth() {
    let (n, dx) = (2_000usize, 1_000i64); // 2 km of 1 m cells (the outfall draws down ~h/S = 700 m)
    let slope_um_per_cell = 1_000; // S = 0.001
    let z: Vec<i64> = (0..3).flat_map(|_| (0..n).map(|i| 10_000_000 - slope_um_per_cell * i as i64)).collect();
    let mut g = Grid::from_samples(n, 3, 1, &z, dx, 1, 1);
    g.open.x1 = true;
    let q = 500_000i64; // 0.5 m²/s per metre width
    let l0 = g.ledger();
    let mut t = 0;
    while t < 3_600_000 {
        let dt = g.cfl_ms();
        for j in 0..3 { g.inject(j * n, q * dx * dt) } // mm²/s · mm · ms = µg
        g.step(dt);
        t += dt;
    }
    assert_eq!(g.ledger(), l0);
    let c = n + n / 4;
    let h = (g.stage(c) - g.cells[c].z[0]) as f64 / 1e6;
    let manning = (0.5f64 * 0.035 / 0.001f64.sqrt()).powf(0.6);
    eprintln!("Manning: depth {h:.3} m at mid-channel, normal depth {manning:.3} m ({:+.1} %)", 100.0 * (h / manning - 1.0));
    assert!((h / manning - 1.0).abs() < 0.05);
}

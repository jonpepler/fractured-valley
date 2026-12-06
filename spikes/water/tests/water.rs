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

/// A 10 cm dam break on a flat frictionless bed, 25 mm cells, 2 s.
fn dam_break(h1_um: i64) -> (Grid, usize) {
    let (n, dx) = (800usize, 25i64);
    let z = vec![0i64; n * 3];
    let mut g = Grid::from_samples(n, 3, 1, &z, dx, 1, 1);
    g.n_milli = 0;
    for j in 0..3 { for i in 0..n { let c = j * n + i; g.m[c] = g.mass_at(c, if i < n / 4 { 100_000 } else { h1_um }) } }
    let l0 = g.ledger();
    let mut t = 0;
    while t < 2_000 { let dt = g.cfl_ms().min(5); g.step(dt); t += dt }
    assert_eq!(g.ledger(), l0);
    assert_eq!(g.stats.negative, 0);
    (g, n / 4)
}

/// Onto a dry bed (Ritter 1892): h = (2c₀ − x/t)²/9g. The plain local-inertial
/// law ran at 40 %; with momentum advection in velocity form (Stelling &
/// Duinmeijer 2003) the profile is within a few per cent.
#[test]
fn dam_break_dry_bed_matches_ritter() {
    let (g, dam) = dam_break(0);
    let n = g.nx;
    let depth = |i: usize| (g.stage(n + i) - g.cells[n + i].z[0]) as f64 / 1e6;
    let x = |i: usize| (i as f64 + 0.5 - dam as f64) * 0.025;
    let c0 = (9.81f64 * 0.1).sqrt();
    let ritter = |x: f64| { let s = x / 2.0; if s <= -c0 { 0.1 } else if s >= 2.0 * c0 { 0.0 } else { (2.0 * c0 - s).powi(2) / (9.0 * 9.81) } };
    let front = x((0..n).filter(|&i| depth(i) > 0.001).max().unwrap());
    let r1 = (2.0 * c0 - 3.0 * (9.81f64 * 0.001).sqrt()) * 2.0; // where Ritter's depth is 1 mm
    let (mut e, mut tot) = (0.0, 0.0);
    for i in 0..n { let xi = x(i); if xi > -2.0 && xi < 4.5 { e += (depth(i) - ritter(xi)).abs(); tot += ritter(xi) } }
    eprintln!("dam break, dry bed: 1 mm front at {front:.2} m against Ritter's {r1:.2} m ({:.0} %); profile L1 {:.1} %", 100.0 * front / r1, 100.0 * e / tot);
    assert!(front > 0.85 * r1 && front < 1.05 * r1);
    assert!(e / tot < 0.05);
    assert!((depth(dam) - 0.0444).abs() < 0.002, "depth at the dam {}", depth(dam));
}

/// Onto 1 cm of still water (Stoker 1957): a bore at 0.98 m/s with 39.6 mm behind it.
#[test]
fn dam_break_wet_bed_matches_stoker() {
    let (g, dam) = dam_break(10_000);
    let n = g.nx;
    let depth = |i: usize| (g.stage(n + i) - g.cells[n + i].z[0]) as f64 / 1e6;
    let bore = (dam..n).filter(|&i| depth(i) > 0.0248).max().unwrap();
    let x = (bore as f64 + 0.5 - dam as f64) * 0.025;
    let mid = depth(dam + 40);
    eprintln!("dam break, wet bed: bore at {x:.2} m against Stoker's 1.96 m; middle depth {:.1} mm against 39.6", mid * 1e3);
    assert!((x / 1.96 - 1.0).abs() < 0.05);
    assert!((mid - 0.0396).abs() < 0.002);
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

/// Bumpy ground with many hollows at different spill heights.
fn hollows(n: usize) -> Vec<i64> {
    (0..n * n).map(|k| {
        let (x, y) = ((k % n) as i64, (k / n) as i64);
        2_000 * x + 50_000 * (((x * 13 + y * 7) % 11) - 5).abs() + 30_000 * (((x * 3 + y * 5) % 7) - 3).abs()
    }).collect()
}

/// Every hollow filled to its spill height is at rest: exactly, one height
/// per column; and at coarse columns built on the filled ground.
#[test]
fn water_filled_to_spill_is_at_rest() {
    use water::terrain::fill_to_spill;
    let n = 64;
    let z = hollows(n);
    let fill = fill_to_spill(&z, n);
    let stored: i64 = fill.iter().zip(&z).map(|(f, z)| f - z).sum();
    assert!(stored > 0, "the test ground has hollows");
    for (s, k, kf) in [(1usize, 1usize, 1usize), (4, 16, 4), (16, 16, 16)] {
        let nc = n / s;
        let area = 100 * 100;
        let mut g = Grid::from_samples(nc, nc, s, &z, 100 * s as i64, k, kf);
        if s > 1 { g = g.with_dead_below_spill(&fill, &z, s, area) }
        g.open = Open { x0: true, x1: true, y0: true, y1: true };
        for c in 0..nc * nc {
            let (i, j) = (c % nc, c / nc);
            g.m[c] = (0..s * s).map(|q| { let p = (j * s + q / s) * n + i * s + q % s; fill[p] - z[p] }).sum::<i64>() * area;
        }
        let m0 = g.m.clone();
        for _ in 0..400 { g.step(50) }
        assert_eq!(g.m, m0, "{s}: water filled to spill moved");
        assert_eq!(g.books.outflow, 0);
    }
}

/// A river over a bumpy, falling channel: hollows filled to spill (dead
/// below), then a steady discharge. Once spun up it is in steady flow:
/// outflow equals inflow and the water stops moving between columns.
#[test]
fn river_reaches_steady_flow_over_filled_hollows() {
    use water::terrain::fill_to_spill_from;
    let (w, l) = (8usize, 400usize); // columns across, along (1 m each)
    // A channel falling 2 mm per m, with 0–15 cm bumps (pools and riffles), banks 2 m up.
    let z: Vec<i64> = (0..w * l).map(|p| {
        let (x, y) = ((p % w) as i64, (p / w) as i64);
        let bank = if x == 0 || x == w as i64 - 1 { 2_000_000 } else { 0 };
        10_000_000 - 2_000 * y + 50_000 * ((y * 7 + x) % 4) + bank
    }).collect();
    // Square lattice needed: pad to l × l is wasteful, so build the fill on the strip directly.
    let fill = { let mut f = vec![0; w * l]; let n = l; let mut sq = vec![i64::MAX / 4; n * n];
        for p in 0..w * l { sq[(p / w) * n + p % w] = z[p] }
        let fs = fill_to_spill_from(&sq, n, |x, y| y == n - 1 && x < w);
        for p in 0..w * l { f[p] = fs[(p / w) * n + p % w] } f };
    let mut g = Grid::from_samples(w, l, 1, &z, 1_000, 1, 1).with_dead_below_spill(&fill, &z, 1, 1_000_000);
    g.open = Open { y1: true, ..Open::default() };
    for c in 0..w * l { g.m[c] = g.dead[c] }
    let q_ug_per_ms = 500_000_000; // 0.5 m³/s
    let feed = |g: &mut Grid, ms: i64| { let mut left = ms; while left > 0 { let dt = g.cfl_ms().min(left); for x in 1..w - 1 { g.inject(x, q_ug_per_ms / (w as i64 - 2) * dt) } g.step(dt); left -= dt } };
    let l0 = g.ledger();
    feed(&mut g, 3_600_000);
    let (m0, out0) = (g.m.clone(), g.books.outflow);
    feed(&mut g, 600_000);
    assert_eq!(g.ledger(), l0);
    assert_eq!(g.stats.negative, 0);
    let moved = g.m.iter().zip(&m0).map(|(a, b)| (a - b).abs()).sum::<i64>() as f64 / 2.0 / g.total() as f64;
    let out = (g.books.outflow - out0) as f64 / 6e14; // m³/s over 10 min
    eprintln!("river: outflow {out:.3} m³/s for 0.5 in; {:.4} % moved in 10 min", 100.0 * moved);
    assert!((out / 0.5 - 1.0).abs() < 0.01);
    assert!(moved < 0.001);
}

/// Rain on hollows already full to their spill height: the new water is
/// live, runs off over the spills, and the land comes back to rest (only
/// films below the minimum flow depth stay). Unlike the test above, here the
/// limiter is not what holds the water still.
#[test]
fn rain_on_full_hollows_runs_off_and_settles() {
    use water::terrain::fill_to_spill;
    let n = 64;
    let z = hollows(n);
    let fill = fill_to_spill(&z, n);
    let (s, area) = (4usize, 100 * 100);
    let nc = n / s;
    let mut g = Grid::from_samples(nc, nc, s, &z, 100 * s as i64, 16, 4).with_dead_below_spill(&fill, &z, s, area);
    g.open = Open { x0: true, x1: true, y0: true, y1: true };
    for c in 0..nc * nc { g.m[c] = g.dead[c] }
    let dead: i64 = g.dead.iter().sum();
    let l0 = g.ledger();
    let mut t = 0;
    while t < 600_000 { let dt = g.cfl_ms().min(600_000 - t); g.rain(30_000, dt); g.step(dt); t += dt } // 5 mm in 10 min
    let live_after_rain: i64 = g.m.iter().zip(&g.dead).map(|(m, d)| (m - d).max(0)).sum();
    g.advance(3 * 3_600_000, 0);
    let m0 = g.m.clone();
    g.advance(600_000, 0);
    assert_eq!(g.ledger(), l0);
    assert_eq!(g.stats.negative, 0);
    let live: i64 = g.m.iter().zip(&g.dead).map(|(m, d)| (m - d).max(0)).sum();
    let moved = g.m.iter().zip(&m0).map(|(a, b)| (a - b).abs()).sum::<i64>() as f64 / 2.0 / g.total() as f64;
    eprintln!("rain on full hollows: live water {:.1} L after the rain, {:.1} L 3 h later ({:.1} L ran off); {:.4} % moved in the last 10 min",
        live_after_rain as f64 / 1e9, live as f64 / 1e9, g.books.outflow as f64 / 1e9, 100.0 * moved);
    assert!(g.books.outflow * 100 > g.books.rain * 95, "the rain ran off over the spills (the hollows were full)");
    assert!(live * 50 < g.books.rain as i64, "only films below the minimum flow depth stay");
    assert!(moved < 0.001, "and the land came back to rest");
    assert!(g.total() >= dead as i128, "the hollows stayed full");
}

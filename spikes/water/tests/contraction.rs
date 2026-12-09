//! Energy head at contractions on the 2-D surface grid (`Grid::energy_contraction`).
//!
//! A frictionless channel (1 m columns): a deep reservoir (floor 0, about
//! 2 m of water, fed at its far end) ends at a raised crest (floor 1.5 m)
//! with a free outfall beyond it. Where the water passes onto the crest its
//! depth falls about fourfold and it speeds up: a contraction. Bernoulli
//! gives the speed there from the drop of the energy head onto the crest,
//! √(2g·Δh) with Δh = η_res + u_res²/2g − η_crest. With the flag on the
//! advection conserves energy head there and the grid matches; off (the
//! default, momentum conservative) it passes about 1/√2 of it, the known bias.

use water::{Grid, Open};

const G: f64 = 9.81;
const NT: usize = 40; // reservoir columns
const DX: i64 = 1_000; // mm
const CREST: i64 = 1_500_000; // µm
/// Inflow at the reservoir's far end, µg/ms (0.75 m³/s per metre of width).
const Q: i64 = 750_000_000;

/// The channel, `ny` rows wide. With `ny` > 1 the crest is open only in the
/// middle rows (a side wall of 5 m elsewhere), and each row's reservoir
/// starts at a different level, so water also moves across.
fn channel(ny: usize, energy: bool) -> Grid {
    let nx = NT + 1;
    let open_row = |j: usize| ny == 1 || (j >= ny / 3 && j < ny - ny / 3);
    let z: Vec<i64> = (0..nx * ny).map(|p| {
        let (i, j) = (p % nx, p / nx);
        if i < NT { 0 } else if open_row(j) { CREST } else { 5_000_000 }
    }).collect();
    let mut g = Grid::from_samples(nx, ny, 1, &z, DX, 1, 1);
    g.n_milli = 0;
    g.energy_contraction = energy;
    g.open = Open { x1: true, ..Open::default() };
    for j in 0..ny { for i in 0..NT { let c = j * nx + i; g.m[c] = g.mass_at(c, 2_000_000 + 20_000 * j as i64) } }
    g
}

/// Steps `ms` of time, feeding every row's far end, checking the books.
fn run(g: &mut Grid, ms: i64, mut each: impl FnMut(&Grid, i64)) {
    let l0 = g.ledger();
    let mut t = 0;
    while t < ms {
        let dt = g.cfl_ms().min(ms - t);
        for j in 0..g.ny { g.inject(j * g.nx, Q * dt) }
        g.step(dt);
        t += dt;
        assert_eq!(g.ledger(), l0, "books at {t} ms");
        assert!(g.first_negative().is_none() && g.stats.negative == 0, "negative at {t} ms");
        each(g, t);
    }
}

/// Mean speed onto the crest and Bernoulli's speed there, m/s, over 200–400 s.
fn measure(energy: bool) -> (f64, f64, f64) {
    let mut g = channel(1, energy);
    let (mut su, mut sv, mut sd, mut n) = (0.0, 0.0, 0.0, 0);
    run(&mut g, 400_000, |g, t| {
        if t < 200_000 { return }
        let u = g.ux[NT] as f64 / 1e6;
        let ua = g.ux[NT - 1] as f64 / 1e6;
        let dh = (g.stage(NT - 1) - g.stage(NT)) as f64 / 1e6 + ua * ua / (2.0 * G);
        su += u;
        sv += (2.0 * G * dh.max(0.0)).sqrt();
        sd += (g.stage(NT) - CREST) as f64 / 1e6;
        n += 1;
    });
    (su / n as f64, sv / n as f64, sd / n as f64)
}

#[test]
fn speed_onto_a_crest_matches_bernoulli_with_energy_head() {
    let (u_on, v_on, d_on) = measure(true);
    let (u_off, v_off, d_off) = measure(false);
    let (r_on, r_off) = (u_on / v_on, u_off / v_off);
    eprintln!("crest, energy-head contraction on:  speed {u_on:.3} m/s, √(2gΔh) {v_on:.3} m/s, depth on crest {d_on:.3} m; ratio {r_on:.3}");
    eprintln!("crest, energy-head contraction off: speed {u_off:.3} m/s, √(2gΔh) {v_off:.3} m/s, depth on crest {d_off:.3} m; ratio {r_off:.3} (1/√2 = {:.3})", 0.5f64.sqrt());
    assert!((r_on - 1.0).abs() < 0.03, "on: ratio {r_on:.3}, want 1");
    assert!((r_off - 0.5f64.sqrt()).abs() < 0.05, "off: ratio {r_off:.3}, want 1/√2");
}

#[test]
fn same_on_one_and_four_threads() {
    let hashes: Vec<u64> = [1, 4].iter().map(|&threads| {
        let pool = rayon::ThreadPoolBuilder::new().num_threads(threads).build().unwrap();
        pool.install(|| {
            let mut g = channel(9, true);
            run(&mut g, 60_000, |_, _| {});
            assert!(g.uy.iter().any(|&u| u != 0), "water moves across too");
            g.hash()
        })
    }).collect();
    eprintln!("contraction, energy head on: hash on 1 thread {:016x}, on 4 threads {:016x}", hashes[0], hashes[1]);
    assert_eq!(hashes[0], hashes[1]);
}

#[test]
fn off_by_default_and_unchanged() {
    // The flag is off by default; on, the run differs (it does something).
    assert!(!Grid::from_samples(1, 1, 1, &[0], DX, 1, 1).energy_contraction);
    let mut a = channel(1, false);
    run(&mut a, 20_000, |_, _| {});
    let mut c = channel(1, true);
    run(&mut c, 20_000, |_, _| {});
    assert_ne!(a.hash(), c.hash());
}

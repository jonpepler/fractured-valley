//! Work order 9: second-order limited momentum advection and the
//! relaxation zone at open sides (`water::air3d`).

use water::air3d::{stretched_levels, Air, Limiter};
use water::press3d::Solver;

const MG: Solver = Solver::Mg { pre: 1, post: 1 };

/// Steps `a`, checking every step that the books close exactly (air,
/// energy and water: change = in − out, energy also less buoyancy's work)
/// and that no cell has negative (or, in the open, no) air or water.
fn run_checked(a: &mut Air, steps: usize, what: &str) {
    let (m0, e0, q0) = a.total();
    for k in 0..steps {
        let dt = a.max_dt(15_000);
        a.step(dt);
        let (m, e, q) = a.total();
        let b = a.books;
        assert_eq!(m + b.m_out - b.m_in, m0, "{what}: air at step {k}");
        assert_eq!(e + b.work + b.e_out - b.e_in, e0, "{what}: energy at step {k}");
        assert_eq!(q + b.q_out - b.q_in, q0, "{what}: water at step {k}");
        assert!(a.m.iter().zip(&a.solid).all(|(&v, &s)| if s { v == 0 } else { v > 0 }), "{what}: air at step {k}");
        assert!(a.q.iter().chain(&a.qc).chain(&a.qr).all(|&v| v >= 0), "{what}: negative water at step {k}");
    }
}

fn bubble(lim: Limiter, mom2: bool) -> Air {
    let dz = stretched_levels();
    let nx = 48;
    let mut a = Air::new(nx, 1, 409_600, dz.clone(), vec![false; nx * dz.len()], false, 0, MG, 1_000_000);
    a.mom2 = mom2;
    a.mom_limiter = lim;
    a.bubble(nx as i64 * 409_600 / 2, 0, 2_000_000, 2_000_000, 2_000_000, 2_000);
    run_checked(&mut a, 60, "bubble");
    a
}

#[test]
fn the_bubble_keeps_exact_books_with_second_order_momentum_and_reruns_bit_identically() {
    for lim in [Limiter::Superbee, Limiter::Mc] {
        let a = bubble(lim, true);
        let b = bubble(lim, true);
        assert!(a.m == b.m && a.e == b.e && a.u == b.u && a.w == b.w && a.psi == b.psi, "{lim:?} is not deterministic");
        // It rises faster than with first-order momentum.
        let c = bubble(lim, false);
        let wmax = |x: &Air| *x.w.iter().max().unwrap();
        assert!(wmax(&a) > wmax(&c), "{lim:?}: w max {} against first order's {}", wmax(&a), wmax(&c));
        // Symmetric about the centre: mirror images to within rounding.
        let (nx, nz) = (a.nx, a.nz);
        for x in 0..nx / 2 { for z in 0..nz {
            let (l, r) = (a.theta_mk(a.ci(x, 0, z)), a.theta_mk(a.ci(nx - 1 - x, 0, z)));
            assert!((l - r).abs() <= 20, "{lim:?}: θ′ {l} against {r} mK at column {x}, level {z}");
        }}
    }
}

/// A small box over stepped terrain (a ridge across the middle plus a
/// block), with or without open sides.
fn terrain(open: bool, relax: usize) -> Air {
    let dz = stretched_levels();
    let (nx, ny, nz) = (16usize, 6usize, dz.len());
    let solid: Vec<bool> = (0..nx * ny * nz).map(|i| { let (z, c) = (i % nz, i / nz); let (x, y) = (c % nx, c / nx); ((6..9).contains(&x) && z < 5) || (x == 11 && y == 2 && z < 3) }).collect();
    let mut a = Air::new(nx, ny, 409_600, dz, solid, open, 3_000, MG, 1_000_000);
    a.relax_cols = relax;
    if open { for z in 0..nz { a.wind[z] = 10_000; a.qbase[z] = 5_000_000 } }
    // Something to advect even when closed: a warm and a moist bubble.
    a.bubble(3 * 409_600, 3 * 409_600, 1_500_000, 1_200_000, 1_000_000, 1_500);
    for i in 0..a.m.len() { if !a.solid[i] { a.q[i] = a.m[i] / 200 } }
    run_checked(&mut a, 60, if open { "open" } else { "closed" });
    a
}

#[test]
fn closed_and_open_sides_over_terrain_keep_exact_books_and_rerun_bit_identically() {
    for (open, relax) in [(false, 4), (true, 0), (true, 4)] {
        let a = terrain(open, relax);
        let b = terrain(open, relax);
        assert!(a.m == b.m && a.e == b.e && a.q == b.q && a.u == b.u && a.v == b.v && a.w == b.w, "open={open} relax={relax} is not deterministic");
        if open { assert!(a.books.m_in > 0 && a.books.m_out > 0 && a.books.q_in > 0) }
    }
}

/// The hill of `press3d ridge` as a 2-D ridge (one row), its inflow edge
/// 8.2 km upstream of the crest plus `ext` columns, 2 h: w at cell centres
/// (mm/s) over the 64 columns that end at the outflow side.
fn ridge(relax: usize, ext: usize) -> Vec<i64> {
    let (nx, dx) = (64 + ext, 409_600i64);
    let dz = stretched_levels();
    let nz = dz.len();
    let mut zc = vec![0i64; nz];
    let mut top = 0;
    for k in 0..nz { zc[k] = top + dz[k] / 2; top += dz[k] }
    let mut solid = vec![false; nx * nz];
    for x in 0..nx {
        let px = (x as i64 * dx + dx / 2 - (20 + ext) as i64 * dx) as f64 / 3.0e6;
        let h = 1.0e6 / (1.0 + px * px).powf(1.5);
        for z in 0..nz { if (zc[z] as f64) < h { solid[x * nz + z] = true } }
    }
    let mut a = Air::new(nx, 1, dx, dz, solid, true, 3_000, MG, 1_000);
    a.relax_cols = relax;
    for z in 0..nz { a.wind[z] = 10_000 }
    for x in 0..=nx { for z in 0..nz {
        let blocked = (x > 0 && a.solid[a.ci(x - 1, 0, z)]) || (x < nx && a.solid[a.ci(x, 0, z)]);
        let f = a.ui(x, 0, z);
        a.u[f] = if blocked { 0 } else { 10_000 };
    }}
    run_checked(&mut a, 480, "ridge"); // 2 h
    (ext..nx).flat_map(|x| (0..nz).map(move |z| (x, z))).map(|(x, z)| if a.solid[a.ci(x, 0, z)] { 0 } else { (a.w[a.wi(x, 0, z)] + a.w[a.wi(x, 0, z + 1)]) / 2 }).collect()
}

#[test]
fn the_relaxation_zone_takes_the_w_column_off_the_inflow_edge() {
    // Reference: the inflow edge 32 columns (13.1 km) further upstream.
    let far = ridge(0, 32);
    let nz = stretched_levels().len();
    let rms = |w: &[i64], xs: std::ops::Range<usize>| -> f64 {
        let d: Vec<f64> = xs.flat_map(|x| (0..nz).map(move |z| x * nz + z)).map(|i| (w[i] - far[i]) as f64).collect();
        (d.iter().map(|v| v * v).sum::<f64>() / d.len() as f64).sqrt()
    };
    let (w0, w4) = (ridge(0, 0), ridge(4, 0));
    let (e0, e4, i0, i4) = (rms(&w0, 0..4), rms(&w4, 0..4), rms(&w0, 4..60), rms(&w4, 4..60));
    eprintln!("w against the far-edge reference, RMS mm/s: inflow columns {e0:.0} → {e4:.0}, interior {i0:.0} → {i4:.0}");
    assert!(e0 > 300.0, "without a zone the edge column should be there: {e0:.0} mm/s");
    assert!(e4 * 2.0 < e0, "the zone should at least halve it: {e0:.0} → {e4:.0} mm/s");
    // The mountain waves are no further from the reference than before.
    assert!(i4 < i0 * 1.1, "interior {i0:.0} → {i4:.0} mm/s");
}

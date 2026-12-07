//! Work order 7: the pressure solvers (`water::press3d`).

use water::air3d::stretched_levels;
use water::press3d::{solve, Mg, Op, Solver};

fn rhs(n: usize, seed: u64, scale: i64) -> Vec<i64> {
    let mut s = seed;
    (0..n).map(|_| { s = s.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407); ((s >> 33) as i64 % 2001 - 1000) * scale }).collect()
}

#[test]
fn a_line_solve_is_exact_in_its_column() {
    let dz = stretched_levels();
    let op = Op::build(1, 1, 409_600, &dz, &vec![false; dz.len()], true);
    let b = rhs(dz.len(), 1, 1_000_000_000_000);
    let mut psi = vec![0i64; dz.len()];
    let mut dp = vec![0i64; dz.len()];
    op.line(&mut psi, &b, 0, 0, 65_536, None, &mut dp);
    let mut r = vec![0i64; dz.len()];
    let _ = op.residual(&psi, &b, &mut r, None);
    for z in 0..dz.len() { assert!(r[z].abs() <= op.diag[z], "level {z}: residual {} (diag {})", r[z], op.diag[z]) }
}

/// A random compatible right-hand side (Σ = 0 for a closed box).
fn system(nx: usize, ny: usize, open: bool, terrain: bool) -> (Op, Vec<i64>, Vec<i64>) {
    let dz = stretched_levels();
    let nz = dz.len();
    let solid: Vec<bool> = (0..nx * ny * nz).map(|i| terrain && { let (z, c) = (i % nz, i / nz); let (x, y) = (c % nx, c / nx); z < (x * 3 + y * 5) % 4 }).collect();
    let op = Op::build(nx, ny, 409_600, &dz, &solid, open);
    let mut b = rhs(nx * ny * nz, 7, 1_000_000_000_000);
    for i in 0..b.len() { if solid[i] { b[i] = 0 } }
    if !open {
        let act: Vec<usize> = (0..b.len()).filter(|&i| !solid[i]).collect();
        let tot: i64 = act.iter().map(|&i| b[i]).sum();
        b[act[0]] -= tot;
    }
    // Tolerance: 1 ppm of a 409.6 m cell's air at each level (~2·10¹⁰ µg).
    let tol = dz.iter().map(|&d| d * 200_000).collect();
    (op, b, tol)
}

#[test]
fn every_solver_reaches_the_tolerance_closed_open_and_over_terrain() {
    for (open, terrain) in [(false, false), (true, false), (true, true), (false, true)] {
        let (op, b, tol) = system(12, 10, open, terrain);
        for s in [Solver::Sor { omega_q16: 124_518 }, Solver::LineSor { omega_q16: 104_858 }, Solver::Mg { pre: 1, post: 1 }, Solver::Mg { pre: 2, post: 2 }, Solver::Pcg] {
            let mut mg = Mg::new(op.clone(), open);
            let mut psi = vec![0i64; b.len()];
            let st = solve(&op, Some(&mut mg), s, &mut psi, &b, &tol, 20_000);
            assert!(st.converged, "{} open={open} terrain={terrain}: {:?}", s.name(), st);
            let mut r = vec![0i64; b.len()];
            let (ok, worst) = op.residual(&psi, &b, &mut r, Some(&tol));
            assert!(ok, "{}: true residual {worst}", s.name());
            if matches!(s, Solver::Mg { .. }) { assert!(st.iters <= 12, "{}: {} cycles", s.name(), st.iters) }
        }
    }
}

#[test]
fn multigrid_cycles_do_not_grow_with_the_domain() {
    let mut cycles = vec![];
    for n in [5, 10, 20, 40] {
        let (op, b, tol) = system(n, n, true, false);
        let mut mg = Mg::new(op.clone(), true);
        let mut psi = vec![0i64; b.len()];
        let st = solve(&op, Some(&mut mg), Solver::Mg { pre: 1, post: 1 }, &mut psi, &b, &tol, 100);
        assert!(st.converged);
        cycles.push(st.iters);
    }
    assert!(cycles.iter().max().unwrap() - cycles.iter().min().unwrap() <= 3, "cycles by size: {cycles:?}");
}

fn bubble_run(s: Solver, tol_ppb: i64, steps: usize) -> water::air3d::Air {
    use water::air3d::Air;
    let dz = stretched_levels();
    let nx = 48;
    let mut a = Air::new(nx, 1, 409_600, dz.clone(), vec![false; nx * dz.len()], false, 0, s, tol_ppb);
    a.bubble(nx as i64 * 409_600 / 2, 0, 2_000_000, 2_000_000, 2_000_000, 2_000);
    let (m0, e0, q0) = a.total();
    for k in 0..steps {
        let dt = a.max_dt(15_000);
        a.step(dt);
        let (m, e, q) = a.total();
        assert_eq!((m, e + a.books.work, q), (m0, e0, q0), "{} books at step {k}", s.name());
        assert!(a.m.iter().all(|&v| v > 0), "{}: a cell emptied at step {k}", s.name());
    }
    a
}

#[test]
fn the_bubble_keeps_exact_books_with_every_solver_and_reruns_bit_identically() {
    for s in [Solver::Sor { omega_q16: 124_518 }, Solver::LineSor { omega_q16: 111_411 }, Solver::Mg { pre: 1, post: 1 }, Solver::Pcg] {
        let a = bubble_run(s, 1_000_000, 40);
        let b = bubble_run(s, 1_000_000, 40);
        assert!(a.m == b.m && a.e == b.e && a.u == b.u && a.w == b.w && a.psi == b.psi, "{} is not deterministic", s.name());
        // It rises: the warmest air is well above where it started.
        let (i, _) = (0..a.m.len()).map(|i| (i, a.theta_mk(i))).max_by_key(|p| p.1).unwrap();
        assert!(a.zc[i % a.nz] > 3_500_000, "{}: warmest air at {} mm", s.name(), a.zc[i % a.nz]);
    }
}

#[test]
fn wind_through_open_sides_over_terrain_keeps_exact_books() {
    use water::air3d::Air;
    let dz = stretched_levels();
    let (nx, ny, nz) = (16usize, 6usize, dz.len());
    let solid: Vec<bool> = (0..nx * ny * nz).map(|i| { let (z, c) = (i % nz, i / nz); let x = c % nx; (6..9).contains(&x) && z < 5 }).collect();
    let mut a = Air::new(nx, ny, 409_600, dz, solid, true, 3_000, Solver::Mg { pre: 1, post: 1 }, 1_000_000);
    for z in 0..nz { a.wind[z] = 10_000; a.qbase[z] = 5_000_000 }
    let (m0, e0, q0) = a.total();
    for k in 0..60 {
        let dt = a.max_dt(15_000);
        a.step(dt);
        let (m, e, q) = a.total();
        let b = a.books;
        assert_eq!(m + b.m_out - b.m_in, m0, "air at step {k}");
        assert_eq!(e + b.work + b.e_out - b.e_in, e0, "energy at step {k}");
        assert_eq!(q + b.q_out - b.q_in, q0, "water at step {k}");
        assert!(a.m.iter().zip(&a.solid).all(|(&v, &s)| s || v > 0) && a.q.iter().all(|&v| v >= 0));
    }
    assert!(a.books.m_in > 0 && a.books.m_out > 0 && a.books.q_in > 0);
}

//! Work order 9: the two-way nested patch (`water::nest3d`).

use std::collections::BTreeMap;
use water::air3d::stretched_levels;
use water::nest3d::{Coupling, Nest};

const DX: i64 = 409_600;

/// An 8 × 8 coarse grid (3.3 km) with a 2 × 2-column patch at (3, 3).
fn small(open: bool, lapse: i64, coupling: Coupling) -> Nest {
    Nest::new(8, 8, DX, stretched_levels(), open, lapse, 3, 3, 2, 2, 1_000_000, coupling)
}

/// The coarse face's flux equals the sum of its 16 sub-fluxes, for every
/// coarse–fine face, and each sub-face moved the same integers on both sides.
fn check_interface(n: &Nest, k: usize) {
    let mut sums: BTreeMap<(bool, usize), (i64, usize)> = BTreeMap::new();
    for s in &n.subs {
        let v = if s.y_axis { n.ff.fv[s.ff] } else { n.ff.fu[s.ff] };
        let e = sums.entry((s.y_axis, s.cf)).or_insert((0, 0));
        e.0 += v;
        e.1 += 1;
    }
    for ((y_axis, cf), (sum, cnt)) in &sums {
        assert_eq!(*cnt, 16);
        let coarse = if *y_axis { n.fc.fv[*cf] } else { n.fc.fu[*cf] };
        assert_eq!(coarse, *sum, "step {k}: coarse face {cf} carries {coarse}, its sub-faces {sum}");
    }
    assert_eq!(n.cross_c, n.cross_f, "step {k}: the two sides booked different crossings");
}

fn nothing_negative(n: &Nest, k: usize) {
    for a in [&n.c, &n.f] {
        assert!(a.m.iter().all(|&v| v > 0), "step {k}: a cell emptied of air");
        assert!(a.q.iter().chain(&a.qc).chain(&a.qr).all(|&v| v >= 0), "step {k}: negative water");
    }
}

/// Covered coarse cells hold their children's sums.
fn averaged_down(n: &Nest, k: usize) {
    for (ci, ch) in n.children_all() {
        assert_eq!(n.c.m[ci], ch.iter().map(|&i| n.f.m[i]).sum::<i64>(), "step {k}: air of covered cell {ci}");
        assert_eq!(n.c.e[ci], ch.iter().map(|&i| n.f.e[i]).sum::<i128>(), "step {k}: energy of covered cell {ci}");
        assert_eq!(n.c.q[ci], ch.iter().map(|&i| n.f.q[i]).sum::<i64>(), "step {k}: vapour of covered cell {ci}");
    }
}

/// A warm bubble centred on the patch's west edge, closed sides, `steps` steps.
fn straddle(coupling: Coupling, steps: usize) -> Nest {
    let mut n = small(false, 0, coupling);
    n.bubble(3 * DX, 4 * DX, 1_500_000, 1_000_000, 1_000_000, 2_000);
    // Vapour inside the bubble, so water crosses the interface too.
    for i in 0..n.c.m.len() { n.c.q[i] = (n.c.theta_mk(i).max(0) as i128 * n.c.m[i] as i128 / 100_000) as i64 }
    for i in 0..n.f.m.len() { n.f.q[i] = (n.f.theta_mk(i).max(0) as i128 * n.f.m[i] as i128 / 100_000) as i64 }
    n.average_down();
    let (m0, e0, w0) = n.totals();
    assert!(w0 > 0);
    for k in 0..steps {
        let dt = n.max_dt(4_000);
        n.step(dt);
        let (m, e, w) = n.totals();
        assert_eq!((m, e, w), (m0, e0, w0), "{}: composite books at step {k}", coupling.name());
        // The whole coarse grid (covered cells hold the sums) says the same.
        let (cm, ce, cw) = n.c.total();
        assert_eq!((cm, ce + n.c.books.work + n.f.books.work, cw), (m0, e0, w0), "{}: coarse-grid books at step {k}", coupling.name());
        assert_eq!((n.f.books.m_in, n.f.books.m_out), (0, 0));
        nothing_negative(&n, k);
        check_interface(&n, k);
        averaged_down(&n, k);
    }
    n
}

#[test]
fn a_bubble_rising_across_the_interface_keeps_exact_composite_books() {
    let n = straddle(Coupling::TwoWay, 40);
    assert!(n.cross_c[0] != 0 && n.cross_c[1] != 0 && n.cross_c[2] != 0, "nothing crossed: {:?}", n.cross_c);
    let (wmax, thmax) = n.extremes();
    assert!(wmax > 1_000, "the bubble does not rise: w max {wmax} mm/s");
    assert!(thmax > 500);
    assert!(n.unconverged * 4 <= n.steps, "{} of {} steps hit the cap", n.unconverged, n.steps);
}

#[test]
fn one_way_patches_keep_exact_books_too() {
    for c in [Coupling::OneWayCoarse, Coupling::OneWayZero] { straddle(c, 15); }
}

#[test]
fn the_nested_run_reruns_bit_identically() {
    let a = straddle(Coupling::TwoWay, 15);
    let b = straddle(Coupling::TwoWay, 15);
    assert!(a.c.m == b.c.m && a.c.e == b.c.e && a.c.u == b.c.u && a.c.w == b.c.w && a.c.psi == b.c.psi);
    assert!(a.f.m == b.f.m && a.f.e == b.f.e && a.f.q == b.f.q && a.f.u == b.f.u && a.f.v == b.f.v && a.f.w == b.f.w && a.f.psi == b.f.psi);
    assert_eq!(a.cross_c, b.cross_c);
}

#[test]
fn wind_blows_through_the_patch_with_exact_books() {
    for c in [Coupling::TwoWay, Coupling::OneWayCoarse, Coupling::OneWayZero] { wind(c) }
}

fn wind(coupling: Coupling) {
    let mut n = small(true, 3_000, coupling);
    for z in 0..n.c.nz { n.c.wind[z] = 8_000; n.c.qbase[z] = 5_000_000 }
    n.bubble(4 * DX, 4 * DX, 1_000_000, 1_000_000, 800_000, 1_500);
    let (m0, e0, w0) = n.totals();
    for k in 0..60 {
        let dt = n.max_dt(4_000);
        n.step(dt);
        let (m, e, w) = n.totals();
        let b = n.c.books;
        assert_eq!(m + b.m_out - b.m_in, m0, "{}: air at step {k}", coupling.name());
        assert_eq!(e + b.e_out - b.e_in, e0, "{}: energy at step {k}", coupling.name());
        assert_eq!(w + b.q_out - b.q_in, w0, "{}: water at step {k}", coupling.name());
        nothing_negative(&n, k);
        check_interface(&n, k);
        averaged_down(&n, k);
    }
    assert!(n.c.books.m_in > 0 && n.c.books.m_out > 0 && n.c.books.q_in > 0);
    // The wind carried air and vapour into the patch from the west.
    assert!(n.cross_c[0] != 0, "no air crossed");
    assert!(n.f.q.iter().any(|&v| v > 0), "no vapour reached the patch");
    // And through it: the patch's west faces bring air in, on the whole.
    let west: i64 = n.subs.iter().filter(|s| s.s == 1 && !s.y_axis).map(|s| n.ff.fu[s.ff]).sum();
    assert!(west > 0, "west edge net flux {west}");
}

/// The patch's multigrid (ghost rediscretised on every level) converges
/// at a rate that does not grow with the patch, cold, from a load on one edge.
#[test]
fn the_patch_multigrid_converges_flat_with_size() {
    use water::press3d::{solve, Solver};
    for p in [2usize, 4, 8] {
        let mut n = Nest::new(p + 2, p + 2, DX, stretched_levels(), true, 3_000, 1, 1, p, p, 1_000_000, Coupling::TwoWay);
        let op = n.op_f.clone();
        let b: Vec<i64> = (0..op.len()).map(|i| if (i / op.nz) % op.nx == 0 { 50_000_000_000_000 } else { 0 }).collect();
        let tol: Vec<i64> = n.f.tol.iter().map(|&t| t / 1000).collect();
        let mut psi = vec![0i64; op.len()];
        let st = solve(&op, Some(&mut n.mg_f), Solver::Mg { pre: 1, post: 1 }, &mut psi, &b, &tol, 40);
        assert!(st.converged && st.iters <= 16, "{}² patch: {st:?}", 4 * p);
    }
}

/// Work order 10, item 2: moisture through the patch. A warm, moist
/// bubble on the patch's west edge under Weisman & Klemp's (1982) sounding
/// (closed box): it condenses on both levels and its air, cloud and rain
/// cross the interface. Every step: the composite's air is unchanged; its
/// water plus what landed is unchanged; its energy plus buoyancy's work
/// plus what landed (as the air's energy) is unchanged; each coarse face
/// carries exactly its sub-faces; covered cells hold their children's sums;
/// nothing is negative.
#[test]
fn a_moist_bubble_carries_cloud_and_rain_across_the_interface_with_exact_books() {
    let th = |z: f64| { let z = z / 1e6; 300.0 + 43.0 * (z / 12.0).min(1.0).powf(1.25) };
    let rh = |z: f64| { let z = z / 1e6; (1.0 - 0.75 * (z / 12.0).min(1.0).powf(1.25)).max(0.25) };
    let mut n = Nest::new_sounding(8, 8, DX, stretched_levels(), false, &th, 3, 3, 2, 2, 1_000_000, Coupling::TwoWay);
    n.add_moisture(&rh, 14_000_000);
    n.bubble(3 * DX, 4 * DX, 1_000_000, 1_500_000, 1_000_000, 3_000);
    let (m0, e0, w0) = n.totals();
    let mut cloud_f = 0i64;
    let mut cloud_c = 0i64;
    for k in 0..300 {
        let dt = n.max_dt(4_000);
        n.step(dt);
        let (m, e, w) = n.totals();
        let (lm, le) = n.landed();
        assert_eq!(m, m0, "step {k}: air");
        assert_eq!(w + lm, w0, "step {k}: water");
        assert_eq!(e + le, e0, "step {k}: energy");
        check_interface(&n, k);
        averaged_down(&n, k);
        nothing_negative(&n, k);
        cloud_f = cloud_f.max(n.f.qc.iter().sum::<i64>());
        cloud_c = cloud_c.max((0..n.c.m.len()).filter(|&i| !n.is_covered(i)).map(|i| n.c.qc[i]).sum::<i64>());
    }
    assert!(cloud_f > 0 && cloud_c > 0, "cloud on both levels: fine {cloud_f}, coarse {cloud_c} µg");
    assert!(n.cross_c[2] != 0, "water crossed the interface");
}

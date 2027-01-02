//! Work order 10, items 1 and 4: moist convection (`water::conv3d`) and
//! sub-grid mixing with surface drag (`water::mix3d`).

use water::air3d::{stretched_levels, Air};
use water::conv3d::Conv;
use water::mix3d::Mix;
use water::moist3d::{Moist, CPD};
use water::press3d::Solver;

/// Weisman & Klemp (1982): θ(z) K and relative humidity, z in mm.
fn wk_theta(z: f64) -> f64 { let z = z / 1e6; if z <= 12.0 { 300.0 + 43.0 * (z / 12.0).powf(1.25) } else { 343.0 } }
fn wk_rh(z: f64) -> f64 { let z = z / 1e6; if z <= 12.0 { 1.0 - 0.75 * (z / 12.0).powf(1.25) } else { 0.25 } }

/// A still WK82 box, `n`² columns of `dx`, vapour capped at 14 g/kg.
fn wk_box(n: usize, dx: i64) -> Air {
    let dz = stretched_levels();
    let nz = dz.len();
    let mut air = Air::new_sounding(n, n, dx, dz, vec![false; n * n * nz], false, &wk_theta, Solver::Mg { pre: 1, post: 1 }, 1_000_000);
    air.max_iters = 8;
    let mo0 = Moist::new(&air, vec![0; nz]);
    let qv0: Vec<i64> = (0..nz).map(|k| {
        let t = (air.cpi[k] as f64 / CPD as f64) * wk_theta(air.zc[k] as f64);
        ((mo0.qsat(t as i64, k, 0) as f64 * wk_rh(air.zc[k] as f64)) as i64).min(14_000_000)
    }).collect();
    let mo = Moist::new(&air, qv0.clone());
    for i in 0..air.m.len() { let q = (air.m[i] as i128 * qv0[i % nz] as i128 / 1_000_000_000) as i64; mo.add_vapour(&mut air, i, q) }
    air.qbase = qv0;
    air.moist = Some(Box::new(mo));
    air
}

fn totals(a: &Air) -> ([i128; 4], Vec<i64>) {
    let s = |v: &Vec<i64>| v.iter().map(|&x| x as i128).sum::<i128>();
    ([s(&a.m), a.e.iter().sum(), s(&a.q) + s(&a.qc) + s(&a.qr), 0], a.m.clone())
}

fn nothing_negative(a: &Air) {
    assert!(a.m.iter().all(|&v| v > 0), "a cell emptied of air");
    assert!(a.q.iter().chain(&a.qc).chain(&a.qr).all(|&v| v >= 0), "negative water");
}

/// The energy of a wide cell of air is more than 64 bits hold from 1,638.4 m on: it used to be
/// stored wrapped round, so the air aloft was thousands of degrees off (WO31 bug 106). At every
/// width the box holds the same air, at the same temperatures.
#[test]
fn a_wide_box_holds_the_same_air_as_a_narrow_one() {
    let temps = |dx: i64| { let a = wk_box(1, dx); let mo = a.moist.as_ref().unwrap(); (0..a.nz).map(|k| mo.temp(&a, k).0).collect::<Vec<_>>() };
    let narrow = temps(409_600);
    assert!(narrow.iter().all(|t| (220_000..305_000).contains(t)), "{narrow:?}");
    for dx in [819_200, 1_638_400, 3_276_800] {
        let wide = temps(dx);
        assert!(wide.iter().zip(&narrow).all(|(a, b)| (a - b).abs() <= 1), "{dx} mm wide: {wide:?} mK, not {narrow:?}");
    }
}

/// Warms the lowest cell of column c by `mk` and moistens it by `ppb` (a sunlit surface layer).
fn heat(a: &mut Air, c: usize, mk: i64, ppb: i64) {
    let i = c * a.nz;
    a.add_theta(i, mk);
    let mo = a.moist.take().unwrap();
    let dq = (a.m[i] as i128 * ppb as i128 / 1_000_000_000) as i64;
    mo.add_vapour(a, i, dq);
    a.moist = Some(mo);
}

/// Runs one call of the scheme on every column (every = 1).
fn call(a: &mut Air, cv: &mut Conv, dt: i64) {
    let mo = a.moist.take().unwrap();
    cv.run(a, &mo, dt, None);
    a.moist = Some(mo);
}

#[test]
fn a_plume_moves_air_energy_and_water_but_makes_none() {
    // A heated, moistened surface cell under WK82: the plume lifts air,
    // every cell keeps its air, and air, energy and water are moved exactly.
    for dx in [409_600, 3_276_800] {
        let mut a = wk_box(3, dx);
        heat(&mut a, 4, 2_000, 1_000_000);
        let (t0, m0) = totals(&a);
        let mut cv = Conv::new(9);
        cv.every = 1;
        cv.tau_ms = 600_000;
        call(&mut a, &mut cv, 60_000);
        let (t1, m1) = totals(&a);
        assert_eq!(t0, t1, "books at dx {dx}");
        assert_eq!(m0, m1, "every cell keeps its air (dx {dx})");
        nothing_negative(&a);
        assert!(cv.books.lifted > 0, "no plume at dx {dx}");
        assert_eq!(cv.plumes.iter().filter(|p| p.top > 0).count(), 1, "only the heated column convects (dx {dx})");
    }
}

#[test]
fn at_409_m_a_plume_stops_at_cloud_base_and_at_3_km_it_rains() {
    // Scale awareness: σ = πR²/Δx² ≥ 1 at 409.6 m, so a condensing plume
    // stops at its cloud base and makes no rain; at 3.2 km (σ ≈ 0.3) the
    // deep plume runs to its level of neutral buoyancy and rains out.
    let run = |dx: i64| {
        let mut a = wk_box(3, dx);
        heat(&mut a, 4, 3_000, 2_000_000);
        let mut cv = Conv::new(9);
        cv.every = 1;
        cv.tau_ms = 600_000;
        call(&mut a, &mut cv, 60_000);
        let p = cv.plumes[4];
        (p, cv.books.rain, a.zc[p.top as usize])
    };
    let (p, rain, ztop) = run(409_600);
    assert!(p.top > 0 && p.base > 0, "a condensing plume at 409.6 m: {p:?}");
    assert_eq!(rain, 0, "no rain from a plume stopped at cloud base");
    assert!(ztop < 2_500_000, "409.6 m plume top {ztop} mm");
    let (p, rain, ztop) = run(3_276_800);
    assert!(rain > 0, "the deep plume at 3.2 km rains: {p:?}");
    assert!(ztop > 6_000_000, "3.2 km plume top {ztop} mm (deep)");
}

#[test]
fn still_unheated_air_does_not_convect() {
    // The trigger: without a heated surface layer nothing rises, even
    // under WK82's CAPE.
    let mut a = wk_box(3, 409_600);
    let (t0, _) = totals(&a);
    let mut cv = Conv::new(9);
    cv.every = 1;
    call(&mut a, &mut cv, 60_000);
    assert_eq!(cv.books.lifted, 0);
    assert_eq!(totals(&a).0, t0);
}

#[test]
fn mixing_keeps_the_books_and_spreads_a_heated_surface_layer() {
    // A heated, moist surface layer in still air: N² < 0 there, so K > 0
    // without shear; e, q and qc move between cells exactly, air not at all.
    let mut a = wk_box(4, 102_400);
    for c in 0..16 { heat(&mut a, c, 1_500 + 100 * c as i64, 500_000) }
    // Some cloud to carry too.
    let i = a.ci(1, 1, 8);
    let extra = a.m[i] / 1_000;
    a.qc[i] += extra; a.q[i] -= extra.min(a.q[i]);
    let (t0, m0) = totals(&a);
    let mut mx = Mix::new(&a, &[]);
    let th = a.buoyancy_mk();
    let low0 = a.theta_mk(a.ci(2, 2, 0));
    for _ in 0..20 { mx.run(&mut a, &th, 4_000, None) }
    let (t1, m1) = totals(&a);
    assert_eq!(t0, t1, "books");
    assert_eq!(m0, m1, "air is not mixed");
    nothing_negative(&a);
    assert!(mx.kh.iter().any(|&k| k > 0), "an unstable layer mixes without shear");
    let low1 = a.theta_mk(a.ci(2, 2, 0));
    assert!(low1 < low0, "the heated surface layer gives its heat upward: {low0} → {low1} mK");
}

#[test]
fn drag_slows_the_surface_wind_and_never_reverses_it() {
    let mut a = wk_box(4, 409_600);
    let nz = a.nz;
    for f in 0..a.u.len() { if f % nz == 0 { a.u[f] = 10_000 } }
    let mut mx = Mix::new(&a, &vec![100; 16]);
    mx.momentum = false;
    let th = vec![0; a.m.len()];
    let f = a.ui(2, 1, 0);
    let mut last = a.u[f];
    for _ in 0..200 {
        mx.run(&mut a, &th, 15_000, None);
        assert!(a.u[f] >= 0 && a.u[f] <= last, "drag: {last} → {}", a.u[f]);
        last = a.u[f];
    }
    // C_d ≈ (0.4/ln(60 m/0.1 m))² ≈ 3.9·10⁻³ on a 120 m cell: dU/dt =
    // −C_d·U²/dz gives U = U₀/(1 + C_d·U₀·t/dz) ≈ 5.1 m/s after 50 min.
    assert!((4_600..5_600).contains(&last), "after 50 min: {last} mm/s");
}

#[test]
fn a_plume_spread_over_a_cloud_layer_keeps_the_books_and_detrains_above_its_base() {
    // WO13 item 4: with `spread_mm` a 409.6 m plume that reaches its
    // condensation level rises up to 600 m further and detrains over that
    // layer; air, energy and water are still moved exactly, every cell keeps
    // its air, and condensate goes into more than one level.
    let run = |spread: i64| {
        let mut a = wk_box(3, 409_600);
        heat(&mut a, 4, 3_000, 2_000_000);
        let (t0, m0) = totals(&a);
        let qc0 = a.qc.clone();
        let mut cv = Conv::new(9);
        cv.every = 1;
        cv.tau_ms = 600_000;
        cv.spread_mm = spread;
        call(&mut a, &mut cv, 60_000);
        let (t1, m1) = totals(&a);
        assert_eq!(t0, t1, "books (spread {spread})");
        assert_eq!(m0, m1, "every cell keeps its air (spread {spread})");
        nothing_negative(&a);
        let p = cv.plumes[4];
        let wet = (0..a.nz).filter(|&k| a.qc[4 * a.nz + k] > qc0[4 * a.nz + k] || a.q[4 * a.nz + k] > 0 && k >= p.base as usize && k <= p.top as usize).count();
        (p, wet)
    };
    let (p0, _) = run(0);
    let (p6, wet) = run(600_000);
    assert!(p0.base > 0 && p0.top == p0.base, "WO10: stops at its base: {p0:?}");
    assert!(p6.top > p6.base, "spread: rises above its base: {p6:?}");
    assert!(wet >= 2, "detrains over more than one level ({wet})");
}

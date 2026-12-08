//! Work order 10, item 3: the ground under the 3-D air (`water::ground3d`):
//! surface energy balance, dew, infiltration and snowmelt, books exact.

use water::air3d::{stretched_levels, Air};
use water::ground3d::Ground;
use water::moist3d::{Moist, CPD};
use water::press3d::Solver;
use water::shower::Shower;
use water::Grid;

const DX: i64 = 409_600;

/// A moist box of `n`² columns over flat ground at 10 m: θ(z), relative
/// humidity `rh` ‰, standing water `water_um` µm on every column, soil at
/// `soil_wet` ‰ of field capacity, the ground on with its slab at the
/// lowest air's temperature + `dt_slab` mK, restored toward `t_deep`.
fn ground_box(n: usize, theta: &dyn Fn(f64) -> f64, rh: i64, water_um: i64, soil_wet: i64, t0: i64, dt_slab: i64, t_deep: i64) -> Shower {
    ground_box_unit(n, theta, rh, water_um, soil_wet, t0, dt_slab, t_deep, 0)
}

/// `ground_box` on a grid whose mass unit is 2^`shift` µg (WO12's units).
#[allow(clippy::too_many_arguments)]
fn ground_box_unit(n: usize, theta: &dyn Fn(f64) -> f64, rh: i64, water_um: i64, soil_wet: i64, t0: i64, dt_slab: i64, t_deep: i64, shift: u32) -> Shower {
    let dz = stretched_levels();
    let nz = dz.len();
    let mut air = Air::new_sounding(n, n, DX, dz, vec![false; n * n * nz], false, theta, Solver::Mg { pre: 1, post: 1 }, 1_000_000);
    air.max_iters = 8;
    let mo0 = Moist::new(&air, vec![0; nz]);
    let qv0: Vec<i64> = (0..nz).map(|k| {
        let t = (air.cpi[k] as f64 / CPD as f64) * theta(air.zc[k] as f64);
        mo0.qsat(t as i64, k, 0) * rh / 1_000
    }).collect();
    let mo = Moist::new(&air, qv0.clone());
    for i in 0..air.m.len() { let q = (air.m[i] as i128 * qv0[i % nz] as i128 / 1_000_000_000) as i64; mo.add_vapour(&mut air, i, q) }
    air.moist = Some(Box::new(mo));
    let samples = vec![10_000_000i64; n * n];
    let mut grid = Grid::from_samples(n, n, 1, &samples, DX, 1, 1).with_mass_unit(shift);
    for c in 0..n * n { grid.m[c] = water_um * grid.col_area() } // µm × mm² = µg, in the grid's unit
    let mut sh = Shower::new(air, grid, &vec![10_000_000; n * n], &vec![soil_wet; n * n], 288_150, t0);
    let mut g = Ground::new(&sh.air, &vec![100; n * n], t_deep);
    let a_mm2 = DX as i128 * DX as i128;
    for c in 0..n * n {
        let (ta, _) = sh.moist().temp(&sh.air, c * nz);
        g.eg[c] = g.c_slab as i128 * a_mm2 * (ta + dt_slab - t_deep) as i128 / 1_000;
    }
    sh.ground = Some(g);
    sh
}

/// Runs `secs`, checking every book each step: air, air water, ground
/// water, total water, the ground's energy against its books, and that
/// nothing is negative.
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
        assert_eq!(sh.ground_water(), gw0 + b.landed_m - sh.evaporated(), "ground water");
        assert_eq!(aw + sh.ground_water(), aw0 + gw0, "total water");
        assert_eq!(sh.ground_energy(), ge0 + sh.ground_energy_booked(), "ground energy");
        assert!(sh.air.m.iter().all(|&v| v > 0));
        assert!(sh.air.q.iter().chain(&sh.air.qc).chain(&sh.air.qr).chain(&sh.grid.m).chain(&sh.frost.snow).chain(&sh.soil.w).all(|&v| v >= 0));
    }
}

#[test]
fn the_sun_heats_and_dries_the_ground_with_exact_books() {
    // Noon, moist soil and a thin film of water: net radiation splits into
    // sensible heat, evaporation and the ground; the water soaks in.
    let th = |z: f64| 300.0 + 3.0 * z / 1e6;
    let mut sh = ground_box(4, &th, 600, 200, 700, 12 * 3_600_000, 2_000, 295_150);
    run(&mut sh, 1_800);
    let g = sh.ground.as_ref().unwrap().books;
    assert!(g.rad_in > 0 && g.sensible > 0 && g.evap_m > 0, "{g:?}");
    assert!(sh.soil.books.infiltrated > 0, "standing water soaks into the soil");
    assert!(g.sub_out > 0, "and takes its heat with it");
}

#[test]
fn cloud_shades_the_ground() {
    // The same noon, one column under 2 g/kg of cloud through 1–3 km: its
    // net radiation is lower than its clear neighbours'.
    let th = |z: f64| 300.0 + 3.0 * z / 1e6;
    let mut sh = ground_box(3, &th, 600, 0, 700, 12 * 3_600_000, 2_000, 295_150);
    let nz = sh.air.nz;
    for z in 0..nz {
        if !(1_000_000..3_000_000).contains(&sh.air.zc[z]) { continue }
        let i = 4 * nz + z;
        let d = sh.air.m[i] / 500;
        sh.air.q[i] -= d.min(sh.air.q[i]); sh.air.qc[i] += d.min(sh.air.q[i] + d);
    }
    sh.air.moist.as_mut().unwrap().vt_rain = 0;
    sh.step(1_000);
    let rn = &sh.ground.as_ref().unwrap().rn;
    assert!(rn[4] < rn[3] - 100_000, "shaded {} against clear {} mW/m²", rn[4], rn[3]);
}

#[test]
fn a_clear_night_puts_dew_on_cold_ground() {
    // 03:00, no sun, humid air over ground 6 K colder than it: vapour
    // condenses onto the ground as dew, with its latent heat.
    let th = |z: f64| 290.0 + 3.0 * z / 1e6;
    let mut sh = ground_box(3, &th, 950, 0, 700, 3 * 3_600_000, -6_000, 285_150);
    run(&mut sh, 3_600);
    let g = sh.ground.as_ref().unwrap().books;
    assert!(g.dew_m > 0, "{g:?}");
    assert!(sh.soil.books.infiltrated > 0, "and soaks into the soil");
}

#[test]
fn the_sun_melts_snow_into_the_surface_water() {
    // Noon, air at 5 °C, 5 mm of snow at 0 °C on every column: the pack
    // takes the sun, melts and drains into the surface water; books exact.
    let th = |z: f64| 278.0 + 4.0 * z / 1e6;
    let mut sh = ground_box(3, &th, 700, 0, 500, 12 * 3_600_000, 0, 278_150);
    let a = DX * DX;
    for c in 0..9 {
        let m = 5_000 * a; // 5 mm of water as snow (µm × mm² = µg)
        sh.frost.snow[c] = m;
        sh.frost.snow_e[c] = water::ice::e_im(m);
    }
    let snow0: i64 = sh.frost.snow.iter().sum();
    run(&mut sh, 3_600);
    let g = sh.ground.as_ref().unwrap().books;
    assert!(g.melt_m > 0, "{g:?}");
    assert!(sh.frost.snow.iter().sum::<i64>() < snow0);
}

/// WO14: the same ground on a grid with a coarse mass unit (2^8 µg): sun
/// and evaporation, rain landing, dew at night and snowmelt, every book
/// exact in µg (the air's) against the stores' units.
#[test]
fn the_ground_keeps_exact_books_with_a_coarse_mass_unit() {
    let sh8 = 8;
    // Noon: evaporation from water and soil, infiltration; rain falls on
    // half the columns from the lowest 3 levels.
    let th = |z: f64| 300.0 + 3.0 * z / 1e6;
    let mut sh = ground_box_unit(4, &th, 600, 200, 700, 12 * 3_600_000, 2_000, 295_150, sh8);
    assert_eq!(sh.grid.mass_shift, sh8);
    let nz = sh.air.nz;
    for c in 0..8 { for z in 0..3 { let i = c * nz + z; let d = sh.air.m[i] / 1_000 + 77; sh.air.qr[i] += d.min(sh.air.q[i]); sh.air.q[i] -= d.min(sh.air.q[i]) } }
    run(&mut sh, 1_800);
    let g = sh.ground.as_ref().unwrap().books;
    assert!(g.evap_m > 0 && sh.books.landed_m > 0, "{g:?}");
    assert!(sh.soil.books.infiltrated > 0);
    assert!(sh.owed.iter().all(|&o| (0..1 << sh8).contains(&o)));
    // Night: dew in whole units.
    let th = |z: f64| 290.0 + 3.0 * z / 1e6;
    let mut sh = ground_box_unit(3, &th, 950, 0, 700, 3 * 3_600_000, -6_000, 285_150, sh8);
    run(&mut sh, 3_600);
    let g = sh.ground.as_ref().unwrap().books;
    assert!(g.dew_m > 0 && g.dew_m % (1 << sh8) == 0, "{g:?}");
    // Snowmelt.
    let th = |z: f64| 278.0 + 4.0 * z / 1e6;
    let mut sh = ground_box_unit(3, &th, 700, 0, 500, 12 * 3_600_000, 0, 278_150, sh8);
    for c in 0..9 {
        let m = 5_000 * sh.grid.col_area(); // 5 mm, in units
        sh.frost.snow[c] = m;
        sh.frost.snow_e[c] = water::ice::e_im((m as i128 * (1 << sh8)) as i64);
    }
    let snow0: i64 = sh.frost.snow.iter().sum();
    run(&mut sh, 3_600);
    let g = sh.ground.as_ref().unwrap().books;
    assert!(g.melt_m > 0 && g.melt_m % (1 << sh8) == 0, "{g:?}");
    assert!(sh.frost.snow.iter().sum::<i64>() < snow0);
}

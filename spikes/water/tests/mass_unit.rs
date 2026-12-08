//! Work order 12: a coarse column's mass past the old i64 µg cap.
//!
//! With µg a column holds at most i64::MAX ≈ 9.2·10¹⁸ µg: 55 m of water at
//! 409.6 m, 3.4 m at 1 638.4 m. `Grid::with_mass_unit` makes the unit
//! 2^shift µg per grid (decision 16.2's power-of-two units per coarse level).

use water::ice::{Frost, Sky, T_M};
use water::soil::{Soil, SoilType};
use water::{Grid, Open};

/// A 3×3 grid of `dx` mm columns, 4×4 samples each, falling 1 % along +x.
fn slope(dx: i64) -> Grid {
    let s = 4;
    let w = 3 * s;
    let z: Vec<i64> = (0..w * w).map(|k| { let x = (k % w) as i64; 10_000_000 - x * dx / s as i64 * 10 }).collect();
    Grid::from_samples(3, 3, s, &z, dx, 16, 4)
}

#[test]
fn the_old_cap_is_below_a_lake() {
    // 100 m on a 409.6 m column and 10 m on a 1 638.4 m one are past i64 µg.
    assert!(409_600i128 * 409_600 * 100_000_000 > i64::MAX as i128);
    assert!(1_638_400i128 * 1_638_400 * 10_000_000 > i64::MAX as i128);
    // The units that hold 10 km of water: none needed at 25.6 m.
    assert_eq!(Grid::unit_for(25_600, 10_000_000_000), 0);
    assert_eq!(Grid::unit_for(409_600, 10_000_000_000), 8);
    assert_eq!(Grid::unit_for(1_638_400, 10_000_000_000), 12);
}

/// 100 m of water in one 409.6 m column (twice the old cap) runs off a
/// sloping 3×3 grid with open edges; books exact every step, nothing negative,
/// and its level is the 100 m put in.
#[test]
fn a_hundred_metres_on_a_wide_column() {
    let dx = 409_600;
    let sh = Grid::unit_for(dx, 10_000_000_000);
    let mut g = slope(dx).with_mass_unit(sh);
    g.open = Open { x0: true, x1: true, y0: true, y1: true };
    let z0 = g.cells[4].z[15];
    g.m[4] = g.mass_at(4, z0 + 100_000_000);
    assert!(g.ug(g.m[4] as i128) > i64::MAX as i128);
    assert!((g.stage(4) - (z0 + 100_000_000)).abs() <= 1);
    let l0 = g.ledger();
    for _ in 0..200 {
        let dt = g.cfl_ms();
        g.rain(30_000, dt);
        g.step(dt);
        assert_eq!(g.ledger(), l0);
        assert!(g.first_negative().is_none());
    }
    assert_eq!(g.stats.negative, 0);
    assert!(g.books.outflow > 0);
}

/// Below the old cap the shifted grid runs as the µg grid does: 10 m in the
/// middle column of a 409.6 m grid, 10 minutes, the same levels within 1 mm
/// and the same outflow within 10⁻⁶.
#[test]
fn a_coarser_unit_changes_nothing_that_fits() {
    let dx = 409_600;
    let run = |sh: u32| {
        let mut g = slope(dx).with_mass_unit(sh);
        g.open = Open { x0: true, x1: true, y0: true, y1: true };
        let z0 = g.cells[4].z[15];
        g.m[4] = g.mass_at(4, z0 + 10_000_000);
        let l0 = g.ledger();
        g.advance(600_000, 30_000);
        assert_eq!(g.ledger(), l0);
        let eta: Vec<i64> = (0..9).map(|c| g.stage(c)).collect();
        (eta, g.ug(g.books.outflow) as f64)
    };
    let (a, oa) = run(0);
    let (b, ob) = run(8);
    for c in 0..9 { assert!((a[c] - b[c]).abs() <= 1_000, "column {c}: {} against {} µm", a[c], b[c]) }
    assert!((oa / ob - 1.0).abs() < 1e-6, "outflow {oa} against {ob}");
}

/// 10 m on a 1 638.4 m column (three times the old cap), with rain: books exact.
#[test]
fn ten_metres_on_a_kilometre_column() {
    let dx = 1_638_400;
    let mut g = slope(dx).with_mass_unit(Grid::unit_for(dx, 10_000_000_000));
    let z0 = g.cells[4].z[15];
    for c in 0..9 { g.m[c] = g.mass_at(c, z0 + 10_000_000) }
    let l0 = g.ledger();
    for _ in 0..50 { let dt = g.cfl_ms(); g.rain(80_000, dt); g.step(dt); assert_eq!(g.ledger(), l0) }
    assert!(g.books.rain > 0);
    assert!(g.first_negative().is_none());
}

/// Ice and soil keep their stores in the grid's unit: 100 m of water on a
/// 409.6 m column freezes under −10 °C air with water and heat books exact;
/// soil soaks it with the water books exact.
#[test]
fn ice_and_soil_in_the_coarse_unit() {
    let dx = 409_600;
    let z = vec![0i64; 9 * 16];
    let mut g = Grid::from_samples(3, 3, 4, &z, dx, 16, 4).with_mass_unit(8);
    for c in 0..9 { g.m[c] = g.mass_at(c, 100_000_000) }
    let mut fr = Frost::new(&g, T_M);
    let sky = Sky { t_air: T_M - 10_000, sun: 0, sky_lw: 270_000, h_conv: 10_000, precip_um_per_h: 0 };
    let (w0, e0) = (fr.water_total(&g), fr.energy_total());
    for _ in 0..360 { fr.step(&mut g, sky, 10_000) }
    assert_eq!(fr.water_total(&g), w0);
    assert_eq!(fr.energy_total(), e0 + fr.books.from_air);
    let mm = fr.ice_um(&g, 4) as f64 / 1e3;
    assert!(mm > 1.0 && mm < 50.0, "ice after an hour: {mm} mm");

    let mut g = Grid::from_samples(3, 3, 4, &z, dx, 16, 4).with_mass_unit(8);
    for c in 0..9 { g.m[c] = g.mass_at(c, 100_000_000) }
    let mut soil = Soil::new(&g, SoilType::LOAM, 5_000_000, 300, 10_000);
    let w0 = soil.total(&g);
    for _ in 0..60 { soil.step(&mut g, 60_000, 200) }
    assert_eq!(soil.total(&g) + soil.books.evaporated, w0);
    assert!(soil.books.infiltrated > 0);
}

/// Nested levels with different mass units (work order 12): a 409.6 m
/// coarse level at shift 8 around a 1.6 m fine patch at shift 0 (one coarse
/// column, 256 × 256 fine columns, 256 substeps per coarse step). 60 m of
/// water upstream (past the old cap at 409.6 m) runs through the patch and on;
/// books exact in the fine unit every step, nothing negative, water crosses
/// the level edge both ways, and the register's remainders stay under one
/// coarse unit.
#[test]
fn mixed_units_across_nested_levels() {
    use water::levels::TwoLevel;
    let (cdx, fdx, r) = (409_600i64, 1_600i64, 256usize);
    // Coarse: 3×3, falling 0.5 % along +x; one sample per column.
    let cz: Vec<i64> = (0..9).map(|k| 50_000_000 - (k % 3) as i64 * cdx * 5).collect();
    let mut coarse = Grid::from_samples(3, 3, 1, &cz, cdx, 1, 1).with_mass_unit(8);
    coarse.open = Open { x1: true, ..Default::default() };
    // Fine: the middle coarse column, the same plane.
    let fz: Vec<i64> = (0..r * r).map(|k| 50_000_000 - cdx * 5 - ((k % r) as i64 * fdx + fdx / 2 - cdx / 2) * 5).collect();
    let fine = Grid::from_samples(r, r, 1, &fz, fdx, 1, 1);
    // 60 m of water in the upstream middle column.
    coarse.m[3] = coarse.mass_at(3, cz[3] + 60_000_000);
    assert!(coarse.ug(coarse.m[3] as i128) > i64::MAX as i128);
    let mut t = TwoLevel::new(coarse, fine, r, [1, 1, 1, 1]);
    t.restrict();
    let l0 = t.ledger();
    let (mut into_fine, mut out_of_fine) = (false, false);
    for k in 0..25 {
        let f0 = t.fine.total();
        let dt = t.coarse.cfl_ms().max(r as i64) / r as i64 * r as i64;
        t.step(dt);
        assert_eq!(t.ledger(), l0, "step {k}");
        assert_eq!(t.first_negative(), None, "step {k}");
        assert!(t.rem.iter().all(|&v| (0..256).contains(&v)));
        if t.fine.total() > f0 { into_fine = true }
        if t.coarse.m[5] > 0 { out_of_fine = true }
    }
    assert!(into_fine && out_of_fine, "water crossed the level edge both ways: into the patch {into_fine}, out to the next coarse column {out_of_fine}");
}

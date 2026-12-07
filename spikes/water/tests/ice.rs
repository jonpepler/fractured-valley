//! Snow and ice by enthalpy.

use water::ice::{e_ice, state, Frost, Sky, K_ICE, L_F, RHO_ICE, T_M};
use water::Grid;

fn pond(depth_um: i64) -> Grid {
    let z = vec![0i64; 9];
    let mut g = Grid::from_samples(3, 3, 1, &z, 1_000, 1, 1);
    for c in 0..9 { g.m[c] = g.mass_at(c, depth_um) }
    g
}

/// A still night at −10 °C over a pond at 0 °C, overcast (the sky's
/// longwave equals the air's): ice grows as Stefan's law with a surface
/// resistance says, h²/2k + h/H = ΔT·t/(ρL).
#[test]
fn a_pond_freezes_as_stefan_says() {
    let mut g = pond(1_000_000);
    let mut fr = Frost::new(&g, T_M);
    let t_air = T_M - 10_000;
    let sigma = 5.670374e-8f64;
    let sky = Sky { t_air, sun: 0, sky_lw: (sigma * (t_air as f64 / 1e3).powi(4) * 1e3) as i64, h_conv: 10_000, precip_um_per_h: 0 };
    let (w0, e0) = (fr.water_total(&g), fr.energy_total());
    for hours in [6i64, 24, 72] {
        let start = if hours == 6 { 0 } else if hours == 24 { 6 } else { 24 };
        for _ in 0..(hours - start) * 360 { fr.step(&mut g, sky, 10_000) }
        let h_ice = fr.ice_um(&g, 4) as f64 / 1e6;
        let hh = 10.0 + 4.0 * sigma * (t_air as f64 / 1e3).powi(3);
        let (k, rho, l) = (K_ICE as f64 / 1e3, RHO_ICE as f64, L_F as f64);
        let rhs = 10.0 * hours as f64 * 3600.0 / (rho * l);
        let a = 1.0 / (2.0 * k);
        let stefan = (-1.0 / hh + ((1.0 / hh).powi(2) + 4.0 * a * rhs).sqrt()) / (2.0 * a);
        eprintln!("ice after {hours} h at −10 °C: {:.1} mm, Stefan {:.1} mm ({:+.1} %)", h_ice * 1e3, stefan * 1e3, 100.0 * (h_ice / stefan - 1.0));
        assert!((h_ice / stefan - 1.0).abs() < 0.03);
    }
    assert_eq!(fr.water_total(&g), w0);
    assert_eq!(fr.energy_total(), e0 + fr.books.from_air);
}

/// 100 mm of snow (water equivalent) at −5 °C under +5 °C air and sun:
/// it warms to 0 °C, then melts at the rate the surface's energy allows;
/// all of it reaches the surface water, and the books balance exactly.
#[test]
fn snow_warms_then_melts_by_its_energy_budget() {
    let mut g = pond(0);
    let mut fr = Frost::new(&g, T_M);
    let a = 1_000_000i64;
    for c in 0..9 { fr.snow[c] = 100_000 * a; fr.snow_e[c] = e_ice(fr.snow[c], T_M - 5_000) }
    let (w0, e0) = (fr.water_total(&g), fr.energy_total());
    let sky = Sky { t_air: T_M + 5_000, sun: 400_000, sky_lw: 300_000, h_conv: 15_000, precip_um_per_h: 0 };
    let mut t = 0;
    let mut warm_at = None;
    while fr.snow[4] > 0 && t < 30 * 86_400_000i64 {
        fr.step(&mut g, sky, 60_000);
        t += 60_000;
        if warm_at.is_none() && state(fr.snow[4], fr.snow_e[4]).0 >= T_M { warm_at = Some(t) }
    }
    assert_eq!(fr.water_total(&g), w0);
    assert_eq!(fr.energy_total(), e0 + fr.books.from_air);
    // At 0 °C the flux into the snow is fixed, so the melt takes (ρ·L·SWE)/Q.
    let sigma = 5.670374e-8f64;
    let hh = 15.0 + 4.0 * sigma * 278.15f64.powi(3);
    let teq = 278.15 + (400.0 * 0.2 + 300.0 - sigma * 278.15f64.powi(4)) / hh;
    let q = hh * (teq - 273.15);
    let warm = 0.1 * 1000.0 * 2100.0 * 5.0 / q; // s to warm 5 K
    let melt = 0.1 * 1000.0 * 334_000.0 / q; // s to melt
    let took = t as f64 / 1e3;
    eprintln!("snow: warmed in {:.1} h (expected ~{:.1} h), gone in {:.1} h (expected {:.1} h); Q = {q:.0} W/m²", warm_at.unwrap() as f64 / 3.6e6, warm / 3600.0, took / 3600.0, (warm + melt) / 3600.0);
    assert!((took / (warm + melt) - 1.0).abs() < 0.05);
    assert!(g.m[4] > 99_000 * a, "the melt became surface water");
}

/// Ice doesn't flow: a frozen pond with an open edge keeps its ice, only
/// the liquid under it can leave (and carries its heat with it).
#[test]
fn ice_stays_put_and_flowing_water_carries_its_heat() {
    let z: Vec<i64> = (0..64).map(|p| 1_000 * (p % 8) as i64).collect();
    let mut g = Grid::from_samples(8, 8, 1, &z, 1_000, 1, 1);
    g.open.x1 = true;
    for c in 0..64 { g.m[c] = g.mass_at(c, 200_000) }
    let mut fr = Frost::new(&g, T_M + 2_000);
    // Freeze half of each column's water by hand (as if after a cold night).
    for c in 0..64 { let f = g.m[c] / 2; g.m[c] -= f; fr.water_e[c] -= water::ice::e_lm(f) + f as i128 * 4_186 * 2_000 / 1_000_000; fr.ice[c] += f; fr.ice_e[c] += water::ice::e_im(f) }
    let (ice0, e0) = (fr.ice.iter().sum::<i64>(), fr.energy_total());
    let sky = Sky { t_air: T_M, sun: 0, sky_lw: 315_000, h_conv: 0, precip_um_per_h: 0 };
    let mut left = 0i128;
    for _ in 0..600 { fr.before_flow(&g); g.step(100); left += fr.carry(&g); fr.step(&mut g, sky, 100) }
    assert_eq!(fr.ice.iter().sum::<i64>(), ice0 - 0 * ice0, "no ice left the pond");
    assert!(g.books.outflow > 0, "liquid drained");
    assert_eq!(fr.energy_total(), e0 + fr.books.from_air - left);
}

/// A thin snowpack (10 µm of water) at −2 °C under a cold clear sky never
/// overshoots its equilibrium: its temperature stays between where it
/// started and T_eq, step after step (30 s steps, as the day run uses).
#[test]
fn a_thin_snowpack_does_not_swing() {
    let mut g = pond(0);
    let mut fr = Frost::new(&g, T_M);
    let a = 1_000_000i64;
    for m in [1i64, 10, 100] {
        for c in 0..9 { fr.snow[c] = m * a; fr.snow_e[c] = e_ice(fr.snow[c], T_M - 2_000) }
        let sigma = 5.670374e-8f64;
        let t_air = T_M - 8_000;
        let sky = Sky { t_air, sun: 0, sky_lw: (0.75 * sigma * (t_air as f64 / 1e3).powi(4) * 1e3) as i64, h_conv: 8_000, precip_um_per_h: 0 };
        for _ in 0..200 {
            fr.step(&mut g, sky, 30_000);
            let (t, _) = state(fr.snow[4], fr.snow_e[4]);
            assert!(t <= T_M - 2_000 + 1 && t > T_M - 20_000, "{m} µm pack at {} mK", t);
        }
    }
}

/// Snow falling on a pond at +4 °C melts into it, cooling the water.
#[test]
fn snow_on_warm_water_melts_into_it() {
    let mut g = pond(500_000);
    let mut fr = Frost::new(&g, T_M + 4_000);
    let (w0, e0) = (fr.water_total(&g), fr.energy_total());
    let sky = Sky { t_air: T_M - 2_000, sun: 0, sky_lw: 300_000, h_conv: 0, precip_um_per_h: 10_000 };
    for _ in 0..120 { fr.step(&mut g, sky, 30_000) } // an hour of 10 mm/h snow
    let (tw, _) = state(g.m[4], fr.water_e[4]);
    eprintln!("snow on a +4 °C pond: snow left {:.2} mm, water at {:.2} °C", fr.snow[4] as f64 / 1e9, (tw - T_M) as f64 / 1e3);
    assert!(fr.snow[4] < 1_000_000_000, "almost all the snow melted into the water");
    assert!(tw < T_M + 4_000, "and cooled it");
    assert_eq!(fr.water_total(&g), w0 + fr.books.precip_m);
    assert_eq!(fr.energy_total(), e0 + fr.books.from_air + fr.books.precip_e);
}

/// The deepest water a coarse column's mass (i64 µg) can hold, 50 m on a
/// 409.6 m column, with its heat: enthalpy well past i64 (≈ 7.6·10²¹ µJ), the
/// temperature read back exactly, and the books exact while it cools and
/// freezes under a cold sky.
#[test]
fn deep_water_on_a_wide_column_keeps_exact_heat() {
    let dx = 409_600; // mm
    let mut g = water::Grid::from_samples(3, 3, 1, &[0; 9], dx, 1, 1);
    for c in 0..9 { g.m[c] = dx * dx * 50_000_000 } // 50 m, µg
    assert!(g.m[0] > 8_000_000_000_000_000_000);
    let mut fr = Frost::new(&g, T_M + 4_000);
    assert!(fr.water_e[0] > i64::MAX as i128 * 100, "enthalpy {} should be past i64", fr.water_e[0]);
    assert_eq!(state(g.m[0], fr.water_e[0]).0, T_M + 4_000);
    let (w0, e0) = (fr.water_total(&g), fr.energy_total());
    let sky = Sky { t_air: T_M - 30_000, sun: 0, sky_lw: 150_000, h_conv: 20_000, precip_um_per_h: 0 };
    for _ in 0..2_000 { fr.step(&mut g, sky, 600_000) } // ~2 weeks
    assert!(fr.ice[4] > 0, "it froze");
    assert_eq!(fr.water_total(&g), w0);
    assert_eq!(fr.energy_total() - e0, fr.books.from_air);
    let (t, _) = state(g.m[4], fr.water_e[4]);
    assert!(t >= T_M && t < T_M + 4_000, "water under the ice at {t} mK");
}

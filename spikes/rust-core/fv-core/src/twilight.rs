//! Clear-sky twilight: how much the sky lights level ground after sunset,
//! as measured, and how to send it in a [`Sky`] without whole-watt steps.
//!
//! Pure functions for whoever builds a sky over the day (fv-showcase
//! `weather::sky_at`, fv-sandbox's dusk clips and stills). Nothing in the
//! tick calls them, and no saved state or hash depends on them.
//!
//! The curve is a fit to Janiczek & DeYoung, *Computer Programs for Sun and
//! Moon Illuminance*, US Naval Observatory Circular 171 (1987): sun
//! illuminance 133 775 lux × `ATMOS(refracted altitude)` (its subroutines,
//! p. 22), itself fitted (its Appendix B) to Brown (1952), *Natural
//! Illumination Charts*: more than 12 000 measurements on average clear days
//! ("less than seven tenths overcast"), sun from the zenith to nautical
//! twilight.
use crate::rad::Sky;

/// Lumens per watt of fv-core's skylight: its packets split 45/15/17/23 %
/// between infrared, red, green and blue (`rad::sky_packets`), at band
/// efficacies 80, 576 and 95 lm/W for red, green and blue (fv-core
/// `examples/fire_budget.rs`): 0.15·80 + 0.17·576 + 0.23·95.
pub const SKY_LM_PER_W: f64 = 131.77;
/// Lumens per watt of the moon's channel: sunlight's bands at 5 778 K times
/// the moon's reflectance (`rad::moon_split`), at the same band efficacies.
pub const OVERHEAD_LM_PER_W: f64 = 80.8;
/// Lumens per watt of the sun's beam: sunlight's bands at 5 778 K.
pub const SUN_LM_PER_W: f64 = 106.3;
/// The sine of the sun's height where a sky builder's own sunlight takes
/// over from twilight (fv-showcase's 0.02, 1.15°).
pub const TOP_UP: f64 = 0.02;

/// The moonless night sky's own light on level ground, lux (stars, airglow
/// and zodiacal light): the US National Park Service's natural reference
/// for a moonless night, 0.8 mlx horizontal ("Metrics Guide to Night Skies
/// Report", nps.gov/subjects/nightskies/NSQmetrics.html); [`lux`] adds it,
/// so night past astronomical twilight doesn't fall to nothing.
pub const NIGHT_SKY_LUX: f64 = 0.0008;

/// Clear-sky illuminance on level ground, lux, with the sun `elev`° up,
/// from the horizon to 12° below it (held at the horizon's above it; down
/// to 18° below, past the source's range, it keeps falling; the night
/// sky's own light is left out). Within 10 % of the source, but 15–25 %
/// between 0.5° and 1° down, where the source's refraction cut-off at
/// 0.83° makes a 1.5× jump of its own.
pub fn clear_lux(elev: f64) -> f64 {
    let d = (-elev).clamp(0.0, 18.0);
    libm::pow(10.0, 2.9958 - 0.35744 * d - 0.013312 * d * d + 0.000496 * d * d * d)
}

/// Twilight on level ground, lux, the sun `elev`° up (at most
/// [`TOP_UP`]'s height), times `shade` (cloud's cut, 1 for clear). Between
/// the horizon and the top, evenly in log from the horizon's light to
/// `top_lux`, the builder's own sky at the top, so the sunset has no jump.
pub fn lux(elev: f64, shade: f64, top_lux: f64) -> f64 {
    let low = (clear_lux(elev.min(0.0)) + NIGHT_SKY_LUX) * shade;
    if elev <= 0.0 { return low }
    let t = (elev / libm::asin(TOP_UP).to_degrees()).min(1.0);
    libm::pow(low, 1.0 - t) * libm::pow(top_lux.max(1e-9), t)
}

/// `lux` as a sky: skylight in whole W/m², and the rest through the moon's
/// µW/m² channel from straight overhead, scaled so its lux matches, so the
/// light on level ground has no steps (walls get the whole watts only).
/// The sun's direction is kept (`sun_dir`), sending nothing, so a reader
/// can tell its height.
pub fn sky(lux: f64, sun_dir: [i64; 3], clear: bool) -> Sky {
    let w = (lux / SKY_LM_PER_W).max(0.0);
    let whole = libm::floor(w);
    Sky { sun_dir, sky_w_m2: whole as i64, moon_uw_m2: ((w - whole) * 1e6 * SKY_LM_PER_W / OVERHEAD_LM_PER_W) as i64, clear, ..Sky::NIGHT }
}

/// A clear twilight sky with the sun `elev`° up (at most [`TOP_UP`]'s
/// height) travelling along `sun_dir`, meeting at the top the clear day sky
/// the showcase and the sandbox's clips use (beam 1000·up^0.6 W/m², sky
/// 60·√up W/m², each in whole W/m²).
pub fn clear_sky(elev: f64, sun_dir: [i64; 3]) -> Sky {
    let beam = (1000.0 * libm::pow(TOP_UP, 0.6)) as i64;
    let diffuse = (60.0 * libm::sqrt(TOP_UP)) as i64;
    let top = (beam * (TOP_UP * 65_536.0) as i64 / 65_536) as f64 * SUN_LM_PER_W + diffuse as f64 * SKY_LM_PER_W;
    sky(lux(elev, 1.0, top), sun_dir, true)
}

/// The lux on level ground of a twilight sky as [`sky`] makes it, with
/// the overhead channel's moonlight counted at its cosine.
pub fn lux_of(sky: &Sky) -> f64 {
    let cos = (-sky.moon_dir[2]).max(0) as f64 / 65_536.0;
    sky.sky_w_m2.max(0) as f64 * SKY_LM_PER_W + sky.moon_uw_m2.max(0) as f64 * 1e-6 * OVERHEAD_LM_PER_W * cos
}

/// The sun's height (°) a clear twilight of `lux` stands for: the inverse
/// of [`clear_lux`], 0 at or above the horizon's light, −18 at most.
pub fn elevation_of(lux: f64) -> f64 {
    // (Less the night sky's own light, which [`lux`] adds.)
    let lux = lux - NIGHT_SKY_LUX;
    if lux >= clear_lux(0.0) { return 0.0 }
    if lux <= clear_lux(-18.0) { return -18.0 }
    let (mut hi, mut lo) = (0.0, -18.0);
    for _ in 0..40 { let m = 0.5 * (hi + lo); if clear_lux(m) > lux { hi = m } else { lo = m } }
    0.5 * (hi + lo)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// USNO Circular 171's sun illuminance, lux, clear sky (its `REFR` and
    /// `ATMOS` subroutines, p. 22, and `IS = 133775*M/SK`, SK = 1), without
    /// the night sky's 0.0003 lux.
    fn usno_lux(h: f64) -> f64 {
        let dr = core::f64::consts::PI / 180.0;
        let ha = if h < -5.0 / 6.0 { h } else { h + 1.0 / ((h + 8.6 / (h + 4.42)) * dr).tan() / 60.0 };
        let (u, x) = ((ha * dr).sin(), 753.66156);
        let s = (x * (ha * dr).cos() / (x + 1.0)).asin();
        let m = x * (s.cos() - u) + s.cos();
        133_775.0 * ((-0.21 * m).exp() * u + 0.0289 * (-0.042 * m).exp() * (1.0 + (ha + 90.0) * u / 57.295_779_51))
    }

    #[test]
    fn the_circulars_formula_is_copied_right() {
        // Its own worked example (Figure 3): sun at −10° (shown rounded), 0.0278 lux.
        let at = |h: f64| usno_lux(h) + 0.0003;
        assert!(at(-10.6) < 0.0278 && 0.0278 < at(-9.5));
    }

    #[test]
    fn twilight_matches_the_source_from_the_horizon_to_12_degrees_down() {
        // Sun height (°), USNO Circular 171 lux, as worked out by its formula.
        let table = [(0.0, 984.5), (-1.0, 386.8), (-2.0, 169.0), (-3.0, 66.4), (-4.0, 24.44), (-5.0, 8.652), (-6.0, 2.992), (-8.0, 0.3447), (-9.0, 0.1159), (-10.0, 0.03886), (-12.0, 0.004365)];
        for (h, lux) in table {
            assert!((usno_lux(h) / lux - 1.0).abs() < 0.002, "table at {h}°: {} vs {lux}", usno_lux(h));
            let r = clear_lux(h) / lux;
            assert!((0.8..=1.2).contains(&r), "{h}°: {:.4} lux against {lux} ({r:.2})", clear_lux(h));
        }
        // Every quarter degree within 10 %, but for the source's own 1.5×
        // jump at 0.83° down (refraction stops there): within 25 %.
        for i in 0..=48 {
            let h = -(i as f64) / 4.0;
            let r = clear_lux(h) / usno_lux(h);
            let tol = if (-1.0..=-0.5).contains(&h) { 0.25 } else { 0.10 };
            assert!((r - 1.0).abs() <= tol, "{h}°: {r:.3}");
        }
    }

    #[test]
    fn the_overhead_channels_efficacy_is_the_moons_bands() {
        let lm = [0.0, 80.0, 576.0, 95.0];
        let w: Vec<f64> = (0..4).map(|b| crate::tables::tables().bands[5_778][b] as f64 * crate::rad::MOON_REFLECTANCE[b] as f64).collect();
        let eff = (0..4).map(|b| w[b] * lm[b]).sum::<f64>() / w.iter().sum::<f64>();
        assert!((eff / OVERHEAD_LM_PER_W - 1.0).abs() < 0.005, "{eff}");
        let sun: f64 = (0..4).map(|b| crate::tables::tables().bands[5_778][b] as f64 * lm[b]).sum::<f64>() / (0..4).map(|b| crate::tables::tables().bands[5_778][b] as f64).sum::<f64>();
        assert!((sun / SUN_LM_PER_W - 1.0).abs() < 0.005, "{sun}");
    }

    #[test]
    fn the_sky_carries_the_lux_without_steps() {
        let mut last = f64::INFINITY;
        for i in 0..=1200 {
            let e = -(i as f64) / 100.0;
            let s = sky(lux(e, 1.0, 0.0), Sky::NIGHT.sun_dir, true);
            let got = lux_of(&s);
            // Within a µW/m² of the overhead channel (its whole unit).
            let want = clear_lux(e) + NIGHT_SKY_LUX;
            assert!((got - want).abs() < 0.002 * want + 1e-4, "{e}°: {got} for {want}");
            // 0.01° steps: the measured fall is at most 1.1 % a step, and every step sent under 2 %.
            assert!(got <= last && (last == f64::INFINITY || last / got.max(1e-9) < 1.02 || got < 0.01), "{e}°: {last} → {got}");
            last = got;
        }
    }

    #[test]
    fn the_height_reads_back_from_the_light() {
        for e in [0.0, -1.0, -2.0, -6.0, -12.0, -16.0] { assert!((elevation_of(clear_lux(e) + NIGHT_SKY_LUX) - e).abs() < 0.01, "{e}") }
        assert_eq!(elevation_of(5_000.0), 0.0);
    }

    #[test]
    fn above_the_horizon_it_meets_the_top() {
        let top = 1_300.0;
        assert!((lux(libm::asin(TOP_UP).to_degrees(), 1.0, top) / top - 1.0).abs() < 1e-9);
        assert!(((lux(0.0, 1.0, top) - NIGHT_SKY_LUX) / clear_lux(0.0) - 1.0).abs() < 1e-9);
    }
}

//! The region's weather and the sun, for the scene.
//!
//! **Weather** is mind-lab's rule (`wild::world::World::weather_step`, with
//! its `wind2` and `snaps` switches on): one state for the region, renewed
//! every 3 hours from a hash and the last state. That function is private to
//! mind-lab's World, so the rule is repeated here, read-only, with the same
//! constants (`WIND_MEAN`, `WIND_WET`, `summer`) and the same hash
//! (`wild::fixed::roll`). If mind-lab changes its rule, this copy must follow.
//!
//! **Air temperature** is fv-plants' monthly mean (`calendar::air_mc`) plus a
//! labelled stand-in day swing (±4 °C, coldest at dawn), less 6 °C during a
//! cold snap. Precipitation falls as snow below 1 °C.
//!
//! **The sun** comes from fv-plants' calendar (`sun_dir`, 50° N). Compass to
//! world: the iso camera looks from the +x+y side, so south (where the noon
//! sun stands) is put at +x+y, lighting the faces the camera sees.

use fv_core::rad::Sky;
use fv_mind_lab::wild::fixed::roll;
use fv_mind_lab::wild::world::{summer, WIND_MEAN, WIND_WET};
use fv_plants::calendar;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Weather {
    pub block: u64,
    pub wet: bool,
    /// Rain intensity, per mille (0 when dry).
    pub rain: i32,
    /// Where the wind comes from, 4096ths of a turn (0 = north, 1024 = east).
    pub wind_from: i32,
    /// Wind speed, dm/s.
    pub wind: i32,
    /// Cloud cover, per mille.
    pub cloud: i32,
    /// 3-hour blocks of cold snap left.
    pub snap: i32,
}

impl Weather {
    pub fn new() -> Weather { Weather { block: u64::MAX, wet: false, rain: 0, wind_from: 3072, wind: 40, cloud: 300, snap: 0 } }

    /// Brings the weather up to `hours` since the run's start (day 0 hour 0
    /// is `start_doy` midnight), one 3-hour block at a time.
    pub fn advance_to(&mut self, seed: u64, start_doy: u32, hours: u64) {
        let target = hours / 3;
        let first = if self.block == u64::MAX { 0 } else { self.block + 1 };
        for b in first..=target { self.block_step(seed, b, ((start_doy as u64 + b * 3 / 24) % 365) as i32) }
    }

    fn block_step(&mut self, seed: u64, b: u64, doy: i32) {
        self.block = b;
        let season = (doy as usize * 4 / 365).min(3);
        let r = |salt: u64, m: u64| roll(seed, b, 0, salt, m) as i32;
        let start = [190, 70, 210, 240][season];
        let was = self.wet;
        self.wet = if was { r(1, 1000) < 680 } else { r(1, 1000) < start };
        if self.wet && !was { self.rain = 250 + r(2, 750); }
        if !self.wet { self.rain = 0; }
        let drift = r(3, 801) - 400;
        let back = (3072 - self.wind_from + 2048).rem_euclid(4096) - 2048;
        self.wind_from = (self.wind_from + drift + back / 6).rem_euclid(4096);
        let mean = WIND_MEAN.0 - WIND_MEAN.1 * summer(doy) / 1000 + if self.wet { WIND_WET } else { 0 };
        let w = self.wind;
        let storm = if r(9, 1000) < if summer(doy) < 0 { 8 } else { 3 } { 60 + r(10, 80) } else { 0 };
        self.wind = (w + (mean - w) / 4 + r(4, 31) - 15 + storm).clamp(0, 300);
        self.cloud = if self.wet { 850 + r(5, 150) } else { r(5, 650) };
        if self.snap > 0 { self.snap -= 1; } else if (season == 3 || doy < 20) && r(6, 1000) < 9 { self.snap = 16 + r(7, 33); }
    }

    /// Air temperature (m°C) at `hour` (0..24, fractional) on `doy`.
    pub fn air_mc(&self, doy: u32, hour: f32) -> i64 {
        // Day swing stand-in: coldest at 05:00, warmest at 15:00, ±4 °C, halved under cloud.
        let swing = -(((hour - 15.0) / 24.0 * std::f32::consts::TAU).cos()) * 4_000.0 * (1.0 - 0.5 * self.cloud as f32 / 1000.0);
        calendar::air_mc(doy) + (-swing) as i64 - if self.snap > 0 { 6_000 } else { 0 }
    }

    /// Precipitation falls as snow.
    pub fn snowing(&self, doy: u32, hour: f32) -> bool { self.wet && self.air_mc(doy, hour) < 1_000 }

    /// The wind in world axes, mm/s [x, y] (blowing toward).
    pub fn wind_world_mm_s(&self) -> [i64; 2] {
        let a = self.wind_from as f64 / 4096.0 * std::f64::consts::TAU;
        // From-direction (north = 0, east = quarter turn) as a geographic vector, then reversed.
        let geo = [-(a.sin()), -(a.cos())];
        let w = geo_to_world(geo);
        let s = self.wind as f64 * 100.0;
        [(w[0] * s) as i64, (w[1] * s) as i64]
    }
}

/// Geographic (east, north) to world (x, y): south goes to +x+y.
pub fn geo_to_world(g: [f64; 2]) -> [f64; 2] {
    // A rotation by 135°: (0, −1) → (1, 1)/√2.
    let (c, s) = (-std::f64::consts::FRAC_1_SQRT_2, std::f64::consts::FRAC_1_SQRT_2);
    [c * g[0] - s * g[1], s * g[0] + c * g[1]]
}

/// The sky at `hour` (fractional) on `doy`, under this weather: the
/// calendar's sun (direction of travel, Q16), its strength from its height
/// and the cloud; at night twilight and the moon (`t_mind`: mind-lab's clock,
/// seconds, for the moon's age).
pub fn sky_at(doy: u32, hour: f32, w: &Weather, t_mind: u64) -> Sky {
    // Hour angle in 1024ths of a turn, 0 at solar noon.
    let h = (((hour - 12.0) / 24.0).rem_euclid(1.0) * 1024.0) as usize % 1024;
    let d = calendar::sun_dir(doy, h);
    let up = d[2] as f64 / 65_536.0;
    let cloud = w.cloud as f64 / 1000.0;
    if up <= 0.02 {
        // Twilight: after sunset the sky still lights the ground, falling about
        // tenfold for every 3° the sun sinks (3 W/m² at the horizon, ~0.03 W/m²
        // at civil twilight's end, 6° down; starlight by ~12°). fv-core's sky
        // light is whole W/m², so below 1 W/m² it goes through the moon's
        // µW/m² channel, from straight overhead (a seam, labelled in the design note).
        let depth = -up.asin().to_degrees(); // degrees below the horizon
        let tw = 3.0 * 10f64.powf(-depth / 3.0) * (1.0 - 0.7 * cloud);
        // Night: the moon (see `moon`), and the twilight above through the
        // same µW/m² channel, from straight overhead; the two are summed and
        // their direction weighted by strength.
        let mut sky = Sky::NIGHT;
        sky.clear = cloud < 0.85;
        if tw >= 1.0 { sky.sky_w_m2 = tw.round() as i64 }
        let tw_uw = if tw >= 1.0 { 0.0 } else { tw * 1e6 };
        let mo = moon(t_mind, doy, hour, cloud);
        let (m_uw, m_dir) = (mo.uw_m2, mo.dir);
        let total = tw_uw + m_uw;
        if total >= 1.0 {
            // Light travels from the source down: the overhead twilight is [0, 0, −1].
            let d = [-m_dir[0] * m_uw, -m_dir[1] * m_uw, -m_dir[2] * m_uw - tw_uw];
            let n = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt().max(1e-9);
            sky.moon_uw_m2 = total as i64;
            sky.moon_dir = d.map(|v| (v / n * 65_536.0) as i64);
        }
        return sky;
    }
    let g = geo_to_world([d[0] as f64 / 65_536.0, d[1] as f64 / 65_536.0]);
    let toward = [-g[0], -g[1], -up];
    let n = (toward[0] * toward[0] + toward[1] * toward[1] + toward[2] * toward[2]).sqrt();
    let dir = toward.map(|v| (v / n * 65_536.0) as i64);
    // Clear-sky beam ~ 1000 W/m² × air-mass loss; cloud cuts the beam and lifts the diffuse share.
    let beam = 1000.0 * up.powf(0.6) * (1.0 - 0.9 * cloud);
    let diffuse = (60.0 + 140.0 * cloud) * up.sqrt();
    Sky { sun_w_m2: beam.max(0.0) as i64, sun_dir: dir, sky_w_m2: diffuse as i64, clear: cloud < 0.85, ..Sky::NIGHT }
}

/// The moon at a moment: its light (µW/m², on a surface facing the light),
/// the direction the light comes from (unit, world axes; blended toward the
/// zenith by cloud's spread share, see the seam on `moon`), its true height
/// (degrees, negative below the horizon) and its age (0–1, full at 0.5).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Moon { pub uw_m2: f64, pub dir: [f64; 3], pub up_deg: f64, pub age: f64 }

/// Full moon's visible light at the zenith, µW/m² (fv-core's `Sky::moon`,
/// from the ROLO lunar model; about 0.24 lux).
pub const FULL_MOON_UW: f64 = 2_400.0;
/// mind-lab's synodic month, hours (`wild::world::sky_at`: 709 h ≈ 29.54 days).
pub const MONTH_H: f64 = 709.0;

/// The moon at mind-lab time `t_mind` (seconds), `hour` on `doy`, under
/// `cloud` (0–1): its light (µW/m², on a surface facing it) and the
/// direction toward it (world axes, unit). No light below the horizon.
///
/// - **Age** is mind-lab's (`wild::world::sky_at`): the same 709-hour month
///   from mind-lab's clock, so the village and the film share one moon. Its
///   elongation from the sun is 360° × age; full at half a month.
/// - **Brightness by phase**: Krisciunas & Schaefer (1991), the moon's
///   magnitude grows by 0.026|α| + 4×10⁻⁹α⁴ with phase angle α (degrees,
///   0 = full), scaled from the full moon at the zenith.
/// - **Place**: it trails the sun by its elongation (hour angle h − E), on
///   the ecliptic (declination from the sun's longitude plus E; the orbit's
///   5° tilt is left out), so it rises, crosses and sets by its age and the hour.
/// - **Air**: extinction 0.2 mag per air mass (Kasten–Young air mass).
/// - **Cloud**: the beam cut as the sun's is (×(1 − 0.9·cloud)) and
///   0.4·cloud of the moon's light spread from overhead; no cut-off. [U]: the
///   split mirrors this crate's sun and has no source of its own.
///
/// **Seam (lead, 25 Dec):** fv-core's sky light takes whole W/m² only, so the
/// cloud's spread share, like twilight, goes through the moon's own channel,
/// and its one direction is blended toward the zenith by that share. Under
/// cloud the light's direction is therefore higher than the moon (`dir`), and
/// moonlit shadows fall from too high. `up_deg` is the moon's true height. To
/// go when the engine has a faint-sky channel.
pub fn moon(t_mind: u64, doy: u32, hour: f32, cloud: f64) -> Moon {
    use std::f64::consts::{PI, TAU};
    let age = (t_mind as f64 / 3600.0).rem_euclid(MONTH_H) / MONTH_H;
    let e = TAU * age;
    let alpha = (180.0 - 360.0 * age).abs();
    let phase = 10f64.powf(-0.4 * (0.026 * alpha + 4e-9 * alpha.powi(4)));
    let lat = 50f64.to_radians();
    let tilt = 23.44f64.to_radians();
    let lon_sun = TAU * (doy as f64 + 10.0) / calendar::DAYS_PER_YEAR as f64;
    let sin_dec = -tilt.sin() * (lon_sun + e).cos();
    let dec = sin_dec.asin();
    let hm = TAU * (hour as f64 - 12.0) / 24.0 - e;
    let up = lat.sin() * dec.sin() + lat.cos() * dec.cos() * hm.cos();
    if up <= 0.0 { return Moon { uw_m2: 0.0, dir: [0.0, 0.0, 1.0], up_deg: up.asin().to_degrees(), age } }
    let east = -dec.cos() * hm.sin();
    let north = lat.cos() * dec.sin() - lat.sin() * dec.cos() * hm.cos();
    let g = geo_to_world([east, north]);
    let n = (g[0] * g[0] + g[1] * g[1] + up * up).sqrt();
    let dir = [g[0] / n, g[1] / n, up / n];
    let x = 1.0 / (up + 0.50572 * (up.asin().to_degrees() + 6.07995).powf(-1.6364));
    let air = 10f64.powf(-0.4 * 0.2 * (x - 1.0));
    let full = FULL_MOON_UW * phase * air;
    let beam = full * (1.0 - 0.9 * cloud);
    let spread = full * 0.4 * cloud;
    // The spread share comes from overhead: blend the direction toward the zenith by its weight.
    let tot = beam + spread;
    let up_deg = up.asin().to_degrees();
    if tot <= 0.0 { return Moon { uw_m2: 0.0, dir, up_deg, age } }
    let d = [dir[0] * beam, dir[1] * beam, dir[2] * beam + spread];
    let m = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
    let _ = PI;
    Moon { uw_m2: tot, dir: [d[0] / m, d[1] / m, d[2] / m], up_deg, age }
}

#[cfg(test)]
mod moon_tests {
    use super::*;
    /// mind-lab time at which the moon is exactly full (age 0.5).
    const FULL: u64 = (MONTH_H * 0.5 * 3600.0) as u64;
    #[test]
    fn a_summer_full_moon_at_ten_at_night_stands_low() {
        // 2 Jul (doy 182) 22:00 solar time at 50° N: about 11–12° up.
        let m = moon(FULL, 182, 22.0, 0.0);
        assert!((9.0..15.0).contains(&m.up_deg), "{}", m.up_deg);
        assert!(m.uw_m2 > 0.0);
    }
    #[test]
    fn a_winter_full_moon_at_midnight_stands_high() {
        // Late December (doy 355) at midnight, on the meridian: over 60°.
        let m = moon(FULL, 355, 0.0, 0.0);
        assert!(m.up_deg > 60.0, "{}", m.up_deg);
    }
    #[test]
    fn cloud_dims_without_a_cut_off_and_no_light_below_the_horizon() {
        let clear = moon(FULL, 355, 0.0, 0.0).uw_m2;
        let (c59, c61) = (moon(FULL, 355, 0.0, 0.59).uw_m2, moon(FULL, 355, 0.0, 0.61).uw_m2);
        assert!(c59 < clear && c61 < c59 && (c59 - c61) / c59 < 0.05, "{clear} {c59} {c61}");
        // A full moon at noon is below the horizon.
        assert_eq!(moon(FULL, 182, 12.0, 0.0).uw_m2, 0.0);
    }
}

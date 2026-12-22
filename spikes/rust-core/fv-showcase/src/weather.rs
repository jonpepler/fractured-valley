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
/// and the cloud; at night the moon or nothing.
pub fn sky_at(doy: u32, hour: f32, w: &Weather) -> Sky {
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
        // Night: a moon on clear nights in the run's half of each month (a stand-in for its phase).
        let moonlit = cloud < 0.6 && (doy % 29) < 15;
        let mut sky = if moonlit { Sky::moon() } else { Sky::NIGHT };
        sky.clear = cloud < 0.85;
        if tw >= 1.0 { sky.sky_w_m2 = tw.round() as i64 }
        else if !moonlit && tw * 1e6 >= 1.0 { sky.moon_uw_m2 = (tw * 1e6) as i64; sky.moon_dir = [0, 0, -65_536] }
        else if moonlit { sky.moon_uw_m2 += (tw * 1e6) as i64 }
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

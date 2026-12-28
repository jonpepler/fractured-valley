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
//! **The moon** is the record's own (fv-weather `moon`, WO22) for the film's
//! date on fv-weather's shared clock (`SHARED_DAY_0`: 21 Mar 1970); cloud dims
//! it here. Only the moon follows the record: the weather is mind-lab's.
//!
//! **The sun** comes from fv-plants' calendar (`sun_dir`, 50° N). Compass to
//! world: the iso camera looks from the +x+y side, so south (where the noon
//! sun stands) is put at +x+y, lighting the faces the camera sees.

use fv_core::rad::Sky;
use fv_core::twilight;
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
    /// `FV_RECORD_WEATHER` (lead, 27 Dec; film only): the record's day
    /// (fv-weather's Lyneham, on the moon's shared clock) for warmth, rain,
    /// snow and cloud; mind-lab's rule is kept for the wind only.
    pub recorded: bool,
    /// The record's day for the current block, when `recorded`.
    pub day: Option<fv_weather::Day>,
    /// This block's water from the record, µm (rain and snow together).
    pub block_um: i64,
}

impl Weather {
    pub fn new() -> Weather { Weather { block: u64::MAX, wet: false, rain: 0, wind_from: 3072, wind: 40, cloud: 300, snap: 0, recorded: false, day: None, block_um: 0 } }

    /// The weather on the record (see `recorded`).
    pub fn recorded() -> Weather { Weather { recorded: true, ..Weather::new() } }

    /// Brings the weather up to `hours` since the run's start (day 0 hour 0
    /// is `start_doy` midnight), one 3-hour block at a time.
    pub fn advance_to(&mut self, seed: u64, start_doy: u32, hours: u64) {
        let target = hours / 3;
        let first = if self.block == u64::MAX { 0 } else { self.block + 1 };
        for b in first..=target {
            self.block_step(seed, b, ((start_doy as u64 + b * 3 / 24) % 365) as i32);
            if self.recorded { self.from_record(start_doy as u64 + b * 3 / 24, (b % 8) as usize) }
        }
    }

    /// Warmth, rain, snow and cloud from the record's day; the wind stays mind-lab's.
    /// - Rain: the day's water (rain and snow) spread over its 3-hour blocks by
    ///   [`spread`], so the blocks add up to the record exactly; the drawn rate
    ///   from the block's mm/h.
    /// - Cloud: the day's diffuse share of sunlight, at every hour of the day
    ///   and night [U]: a stand-in, as the record has no cloud.
    pub fn from_record(&mut self, abs_day: u64, block: usize) {
        let d = fv_weather::Lyneham::on(record_day(abs_day));
        self.block_um = spread(record_day(abs_day), d.rain_um + d.snow_um)[block];
        self.wet = self.block_um > 0;
        let mm_h = self.block_um as f32 / 1000.0 / 3.0;
        self.rain = if self.wet { (((mm_h - 0.5) / 8.0 * 1000.0) as i32).clamp(0, 1000) } else { 0 };
        self.cloud = d.diffuse_permille.clamp(0, 1000) as i32;
        self.snap = 0;
        self.day = Some(d);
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
        // On the record: between the day's coldest and warmest, warmest at 15:00 [U: the hour].
        if let Some(d) = self.day.filter(|_| self.recorded) {
            let c = ((hour - 15.0) / 24.0 * std::f32::consts::TAU).cos();
            return (d.min_mc + d.max_mc) / 2 + ((d.max_mc - d.min_mc) as f32 / 2.0 * c) as i64;
        }
        // Day swing stand-in: coldest at 05:00, warmest at 15:00, ±4 °C, halved under cloud.
        let swing = -(((hour - 15.0) / 24.0 * std::f32::consts::TAU).cos()) * 4_000.0 * (1.0 - 0.5 * self.cloud as f32 / 1000.0);
        calendar::air_mc(doy) + (-swing) as i64 - if self.snap > 0 { 6_000 } else { 0 }
    }

    /// Precipitation falls as snow.
    pub fn snowing(&self, doy: u32, hour: f32) -> bool {
        // On the record: snow when the day's water fell mostly as snow.
        if let Some(d) = self.day.filter(|_| self.recorded) { return self.wet && d.snow_um > d.rain_um }
        self.wet && self.air_mc(doy, hour) < 1_000
    }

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

/// A day's water (µm) over its eight 3-hour blocks, fixed by the record's day:
/// one block for each 2 mm (at most eight), which blocks and their shares
/// from a hash of the day, rounded so the blocks add up to `total` exactly.
/// A stand-in [U] for the film: the record gives the day's total only.
pub fn spread(day: u32, total: i64) -> [i64; 8] {
    let mut out = [0i64; 8];
    if total <= 0 { return out }
    let h = |i: u64| fv_core::rng::hash(0x5eed_ba1e, day as u64, i, 0x5a1);
    let mut order: Vec<usize> = (0..8).collect();
    order.sort_by_key(|&i| h(i as u64));
    let k = (1 + total / 2_000).min(8) as usize;
    let w: Vec<i64> = order[..k].iter().map(|&i| 1 + (h(100 + i as u64) % 1000) as i64).collect();
    let sum: i64 = w.iter().sum();
    let mut left = total;
    let mut rem: Vec<(i64, usize)> = Vec::new();
    for (j, &i) in order[..k].iter().enumerate() {
        out[i] = total * w[j] / sum;
        left -= out[i];
        rem.push((-(total * w[j] % sum), i));
    }
    rem.sort();
    for &(_, i) in rem.iter().take(left as usize) { out[i] += 1 }
    out
}

/// Snow lying in the valley, from the scene's own weather (the snow it draws
/// falling), for the animals (WO26's `lay_snow`, 25 Dec). A labelled stand-in
/// [U], kept as water: a wet block below 1 °C lays 0.7 mm of water, times its
/// rain per mille over 625 (mind-lab's mean), so that wet blocks average the
/// 2–3 mm of rain a day of lowland southern England; it lies at a density of
/// 0.25 (4 mm of depth per mm of water). Each block above 0 °C melts 4 mm of
/// water per degree-day, and rain on snow another 0.7 mm a block. A crust
/// forms when lying snow thaws and then freezes; 2 cm of new snow covers it.
/// (The drawn falling rate, 0.5–8.5 mm/h, is a look, not a rainfall.)
/// The picture draws it too, on tops open to the sky (`fv_draw::Snow`, view
/// only).
#[derive(Clone, Debug)]
pub struct Snowpack { wx: Weather, pub water_mm: f64, pub crust: bool, thawed: bool, fresh_mm: f64, recorded: bool }

impl Snowpack {
    pub fn new() -> Snowpack { Snowpack { wx: Weather::new(), water_mm: 0.0, crust: false, thawed: false, fresh_mm: 0.0, recorded: false } }

    /// The record's snow lying instead (fv-weather's Lyneham, `snow_lying_cm`
    /// and `crust`, with the weather on the record).
    pub fn recorded() -> Snowpack { Snowpack { recorded: true, ..Snowpack::new() } }

    /// Depth lying, mm.
    pub fn depth_mm(&self) -> f64 { self.water_mm * 4.0 }

    /// Brings the pack up to `day`'s midnight (day 0 is the run's start) and
    /// gives whole centimetres and the crust.
    pub fn at_day(&mut self, seed: u64, start_doy: u32, day: u64) -> (i64, bool) {
        if self.recorded {
            let d = fv_weather::Lyneham::on(record_day(start_doy as u64 + day));
            self.water_mm = d.snow_lying_cm as f64 * 10.0 / 4.0;
            self.crust = d.crust;
            return (d.snow_lying_cm, d.crust);
        }
        let first = if self.wx.block == u64::MAX { 0 } else { self.wx.block + 1 };
        for b in first..day * 8 {
            self.wx.advance_to(seed, start_doy, b * 3);
            let doy = ((start_doy as u64 + b * 3 / 24) % 365) as u32;
            let air = self.wx.air_mc(doy, (b * 3 % 24) as f32 + 1.5) as f64 / 1000.0;
            self.block(self.wx.wet, self.wx.rain, air);
        }
        ((self.depth_mm() / 10.0).round() as i64, self.crust)
    }

    fn block(&mut self, wet: bool, rain: i32, air_c: f64) {
        let water = 0.7 * rain as f64 / 625.0;
        if wet && air_c < 1.0 {
            self.water_mm += water;
            self.fresh_mm += water * 4.0;
            if self.fresh_mm >= 20.0 { self.crust = false; self.thawed = false }
        } else if self.water_mm > 0.0 && (air_c > 0.0 || wet) {
            let melt = 4.0 * air_c.max(0.0) * 3.0 / 24.0 + if wet { water } else { 0.0 };
            self.water_mm = (self.water_mm - melt).max(0.0);
            self.thawed = true;
            self.fresh_mm = 0.0;
        } else if air_c <= 0.0 && self.thawed && self.water_mm > 0.0 {
            self.crust = true;
        }
        if self.water_mm == 0.0 { self.crust = false; self.thawed = false; self.fresh_mm = 0.0 }
    }
}

/// The 10 m wind as it blows 0.3 m up over open grass (log profile,
/// roughness 3 cm): ln(0.3/0.03)/ln(10/0.03) = 0.396 of it.
pub fn near_ground(m10: [i64; 2]) -> [i64; 2] {
    let k = (0.3f64 / 0.03).ln() / (10.0f64 / 0.03).ln();
    [(m10[0] as f64 * k).round() as i64, (m10[1] as f64 * k).round() as i64]
}

/// Geographic (east, north) to world (x, y): south goes to +x+y.
pub fn geo_to_world(g: [f64; 2]) -> [f64; 2] {
    // A rotation by 135°: (0, −1) → (1, 1)/√2.
    let (c, s) = (-std::f64::consts::FRAC_1_SQRT_2, std::f64::consts::FRAC_1_SQRT_2);
    [c * g[0] - s * g[1], s * g[0] + c * g[1]]
}

/// The calendar's sun (unit vector toward it: east, north, up) at `hour`
/// (fractional, solar) on `doy`, between its 1024ths of a turn: the light
/// and the sky's colour follow the sun smoothly, not in steps of 0.35° of
/// hour angle. The calendar's own steps are kept for everything else
/// (plants, rot): only the sky reads this.
pub fn sun_at(doy: u32, hour: f32) -> [f64; 3] {
    let f = ((hour as f64 - 12.0) / 24.0).rem_euclid(1.0) * 1024.0;
    let h = f.floor() as usize;
    let t = f - h as f64;
    let (a, b) = (calendar::sun_dir(doy, h % 1024), calendar::sun_dir(doy, (h + 1) % 1024));
    let v: [f64; 3] = core::array::from_fn(|i| (a[i] as f64 * (1.0 - t) + b[i] as f64 * t) / 65_536.0);
    let n = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt().max(1e-9);
    v.map(|x| x / n)
}

/// The day branch's light on level ground at height `up` (sine), lux.
/// In the whole W/m² it sends (as [`sky_at`] below does).
fn day_lux(up: f64, cloud: f64) -> f64 {
    let (beam, diffuse) = day_w_m2(up, cloud);
    (beam * (up * 65_536.0) as i64 / 65_536) as f64 * twilight::SUN_LM_PER_W + diffuse as f64 * twilight::SKY_LM_PER_W
}

/// The day sky's sun (on a surface facing it) and skylight, W/m².
fn day_w_m2(up: f64, cloud: f64) -> (i64, i64) {
    // Clear-sky beam ~ 1000 W/m² × air-mass loss; cloud cuts the beam and lifts the diffuse share.
    let beam = 1000.0 * up.powf(0.6) * (1.0 - 0.9 * cloud);
    let diffuse = (60.0 + 140.0 * cloud) * up.sqrt();
    (beam.max(0.0) as i64, diffuse as i64)
}

/// The way the sunlight travels (Q16, world axes), from the calendar's `d`
/// (a unit vector toward the sun, east, north, up).
fn sun_toward(d: [f64; 3], up: f64) -> [i64; 3] {
    let g = geo_to_world([d[0], d[1]]);
    let toward = [-g[0], -g[1], -up];
    let n = (toward[0] * toward[0] + toward[1] * toward[1] + toward[2] * toward[2]).sqrt();
    toward.map(|v| (v / n * 65_536.0) as i64)
}

/// The sky at `hour` (fractional) on `doy`, under this weather: the
/// calendar's sun (direction of travel, Q16), its strength from its height
/// and the cloud; at night twilight and the moon (`abs_day`: the film's start
/// day of the year plus its days, for the record's moon; see [`moon`]).
pub fn sky_at(doy: u32, hour: f32, w: &Weather, abs_day: u64) -> Sky {
    let d = sun_at(doy, hour);
    let up = d[2];
    let cloud = w.cloud as f64 / 1000.0;
    if up <= twilight::TOP_UP {
        // Twilight: the sky still lights the ground after sunset, as measured
        // (fv-core `twilight`: USNO Circular 171's fit to Brown's survey of
        // average clear days), cut under cloud by Brown's own rule of thumb
        // (÷2 for thin cloud, ÷3 for average, ÷10 for dark stratus; here
        // 1 − 0.7 × cover, ÷2.7 at 90 %). Sent as skylight in whole W/m² plus
        // the rest through the moon's µW/m² channel from straight overhead,
        // so the light on level ground falls smoothly (a seam, labelled in
        // the design note: the overhead part lights level ground, not walls).
        let elev = up.asin().to_degrees();
        let lux = twilight::lux(elev, 1.0 - 0.7 * cloud, day_lux(twilight::TOP_UP, cloud));
        // The sun's own direction, below the horizon or just above it,
        // though it sends nothing: the look reads its height from it.
        let mut sky = twilight::sky(lux, sun_toward(d, up), cloud < 0.85);
        // Night: the moon (see `moon`) added to the overhead twilight in the
        // same µW/m² channel; the two are summed and their direction
        // weighted by strength.
        let tw_uw = sky.moon_uw_m2 as f64;
        let mo = moon(abs_day, hour, cloud);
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
    let (beam, diffuse) = day_w_m2(up, cloud);
    Sky { sun_w_m2: beam, sun_dir: sun_toward(d, up), sky_w_m2: diffuse, clear: cloud < 0.85, ..Sky::NIGHT }
}

/// The moon at a moment: its light (µW/m², on a surface facing the light),
/// the direction the light comes from (unit, world axes; blended toward the
/// zenith by cloud's spread share, see the seam on `moon`), its true height
/// (degrees, negative below the horizon) and how much of it is lit (0–1).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Moon { pub uw_m2: f64, pub dir: [f64; 3], pub up_deg: f64, pub lit: f64 }

/// The record day for `abs_day` (the film's start day of the year plus its
/// days): fv-weather's shared day 0 (`SHARED_DAY_0`, 21 Mar 1970 in the
/// Lyneham record, the equinox, day of the year 79) is the film's 21 Mar, and
/// each film day is the next record day (lead and WO22, 25 Dec). Only the moon
/// reads it; the weather is mind-lab's.
pub fn record_day(abs_day: u64) -> u32 { (fv_weather::SHARED_DAY_0 as i64 - 79 + abs_day as i64) as u32 }

/// The record year of `abs_day`, for labels.
pub fn record_year(abs_day: u64) -> u32 { 1962 + record_day(abs_day) / calendar::DAYS_PER_YEAR }

/// The moon for `abs_day` (start day of the year plus the film's days) at
/// solar `hour`, under `cloud` (0–1).
///
/// - **Where and how bright, clear**: fv-weather's `moon` (WO22): the true
///   moon of the record's date (the Astronomical Almanac's low-precision
///   series, as in Vallado 2022, algorithm 31; 0.1° against PyEphem), lit
///   share, distance, phase (Krisciunas & Schaefer 1991), 0.2 mag per air
///   mass, at fv-plants' calendar place (so it shares the film's sun's place;
///   longitude 0, so solar hours are UTC).
/// - **Cloud** (this crate): the beam cut as the sun's is (×(1 − 0.9·cloud))
///   and 0.4·cloud of it spread from overhead; no cut-off. [U]: the split
///   mirrors this crate's sun and has no source of its own.
///
/// **Seam (lead, 25 Dec):** fv-core's sky light takes whole W/m² only, so the
/// cloud's spread share, like twilight, goes through the moon's own channel,
/// and its one direction is blended toward the zenith by that share. Under
/// cloud the light's direction is therefore higher than the moon (`dir`), and
/// moonlit shadows fall from too high. `up_deg` is the moon's true height. To
/// go when the engine has a faint-sky channel.
pub fn moon(abs_day: u64, hour: f32, cloud: f64) -> Moon {
    let h1024 = ((hour as f64 / 24.0) * 1024.0).floor() as i64;
    let m = fv_weather::moon(record_day(abs_day), h1024, calendar::LAT_UDEG, calendar::LON_UDEG);
    let geo = m.dir.map(|v| v as f64 / 65_536.0);
    let up_deg = geo[2].clamp(-1.0, 1.0).asin().to_degrees();
    let lit = m.lit_permille as f64 / 1000.0;
    if m.uw_m2 <= 0 || geo[2] <= 0.0 { return Moon { uw_m2: 0.0, dir: [0.0, 0.0, 1.0], up_deg, lit } }
    let g = geo_to_world([geo[0], geo[1]]);
    let n = (g[0] * g[0] + g[1] * g[1] + geo[2] * geo[2]).sqrt();
    let dir = [g[0] / n, g[1] / n, geo[2] / n];
    let full = m.uw_m2 as f64;
    // Cloud's cut, as for sunlight on the ground: the total kept is
    // 1 - 0.75 c^3.4 (Kasten and Czeplak 1980), a quarter under full cloud;
    // the direct beam keeps 1 - 0.9 c of it and the rest comes spread. It was
    // beam + 0.4 c spread, which kept over half the light under full cloud.
    // Rain doesn't cut it further here.
    let tot = full * (1.0 - 0.75 * cloud.clamp(0.0, 1.0).powf(3.4));
    let beam = (full * (1.0 - 0.9 * cloud)).min(tot).max(0.0);
    let spread = tot - beam;
    if tot <= 0.0 { return Moon { uw_m2: 0.0, dir, up_deg, lit } }
    // The spread share comes from overhead: blend the direction toward the zenith by its weight.
    let d = [dir[0] * beam, dir[1] * beam, dir[2] * beam + spread];
    let k = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
    Moon { uw_m2: tot, dir: [d[0] / k, d[1] / k, d[2] / k], up_deg, lit }
}

#[cfg(test)]
mod moon_tests {
    use super::*;
    /// The first hour (solar) of the film's year when the record's moon is up
    /// and more than half lit.
    fn up_and_bright() -> (u64, f32) {
        for day in 79..79 + 60u64 { for h in 0..24 { let m = moon(day, h as f32, 0.0); if m.uw_m2 > 0.0 && m.lit > 0.5 && m.up_deg > 20.0 { return (day, h as f32) } } }
        panic!("no bright moon up in 60 days")
    }
    #[test]
    fn cloud_dims_the_moon_without_a_cut_off() {
        let (d, h) = up_and_bright();
        let clear = moon(d, h, 0.0).uw_m2;
        let (c59, c61) = (moon(d, h, 0.59).uw_m2, moon(d, h, 0.61).uw_m2);
        assert!(c59 < clear && c61 < c59 && (c59 - c61) / c59 < 0.05, "{clear} {c59} {c61}");
    }
    #[test]
    fn full_cloud_keeps_a_quarter_of_the_moonlight() {
        let (d, h) = up_and_bright();
        let clear = moon(d, h, 0.0).uw_m2;
        let full = moon(d, h, 1.0).uw_m2;
        assert!((full / clear - 0.25).abs() < 1e-9, "{clear} {full}");
    }
    #[test]
    fn no_moonlight_below_the_horizon_and_the_true_height_is_kept() {
        let mut below = 0;
        for day in 79..79 + 30u64 { for h in 0..24 {
            let m = moon(day, h as f32, 0.6);
            if m.up_deg <= 0.0 { below += 1; assert_eq!(m.uw_m2, 0.0) }
            // Under cloud the light comes from higher than the moon, never lower.
            else if m.uw_m2 > 0.0 { assert!(m.dir[2].asin().to_degrees() >= m.up_deg - 1e-6) }
        }}
        assert!(below > 200, "{below}");
    }
    #[test]
    fn snow_lies_in_the_cold_crusts_after_a_thaw_and_melts_in_the_warm() {
        let mut p = Snowpack::new();
        for _ in 0..10 { p.block(true, 625, -3.0) }         // 10 snowy blocks: 7 mm of water, 28 mm deep
        assert!((p.water_mm - 7.0).abs() < 1e-9 && (p.depth_mm() - 28.0).abs() < 1e-9 && !p.crust);
        p.block(false, 0, 4.0);                             // a thaw: 4 × 4 × 3/24 = 2 mm of water
        assert!((p.water_mm - 5.0).abs() < 1e-9 && !p.crust);
        p.block(false, 0, -2.0);                            // then frost: a crust
        assert!(p.crust);
        for _ in 0..3 { p.block(true, 625, -1.0) }          // 8.4 mm of new snow doesn't cover it
        assert!(p.crust);
        for _ in 0..5 { p.block(true, 625, -1.0) }          // 22 mm does
        assert!(!p.crust);
        for _ in 0..20 { p.block(false, 0, 8.0) }           // two and a half warm days: all gone
        assert_eq!(p.water_mm, 0.0);
        assert!(!p.crust);
    }

    #[test]
    fn rain_above_freezing_lays_no_snow_and_washes_snow_away() {
        let mut p = Snowpack::new();
        for _ in 0..8 { p.block(true, 1000, 5.0) }
        assert_eq!(p.water_mm, 0.0);
        p.block(true, 625, -1.0);
        p.block(true, 625, 1.5);                            // rain at 1.5 °C on 0.7 mm of snow: 0.75 + 0.7 melts it
        assert_eq!(p.water_mm, 0.0);
    }

    #[test]
    fn a_days_rain_is_spread_exactly_and_the_same_each_run() {
        for (day, total) in [(3000u32, 0i64), (3001, 7), (3002, 1_999), (3003, 12_345), (3004, 40_000)] {
            let a = spread(day, total);
            assert_eq!(a.iter().sum::<i64>(), total);
            assert_eq!(a, spread(day, total));
            assert!(a.iter().all(|&v| v >= 0));
            assert_eq!(a.iter().filter(|&&v| v > 0).count() as i64, if total == 0 { 0 } else { (1 + total / 2_000).min(8) });
        }
    }

    #[test]
    fn on_the_record_the_film_takes_the_days_warmth_rain_and_snow() {
        let (start, seed) = (79u32, 1u64);
        let mut w = Weather::recorded();
        for day in 0..365u64 {
            let d = fv_weather::Lyneham::on(record_day(start as u64 + day));
            let mut water = 0;
            for b in 0..8 {
                w.advance_to(seed, start, day * 24 + b * 3);
                water += w.block_um;
                assert_eq!(w.day, Some(d));
                let air = w.air_mc(0, b as f32 * 3.0);
                assert!(air >= d.min_mc && air <= d.max_mc, "day {day}");
            }
            assert_eq!(water, d.rain_um + d.snow_um, "day {day}: the blocks add up to the record");
        }
        let mut p = Snowpack::recorded();
        let d = fv_weather::Lyneham::on(record_day(79 + 300));
        assert_eq!(p.at_day(seed, 79, 300), (d.snow_lying_cm, d.crust));
    }

    #[test]
    fn the_wind_at_a_campfire_is_four_tenths_of_the_10_m_wind() {
        assert_eq!(near_ground([2779, -338]), [1102, -134]); // 15 Sep 22:00: 2.8 m/s at 10 m, 1.1 at the flame
        assert_eq!(near_ground([0, 0]), [0, 0]);
    }

    #[test]
    fn the_film_stands_on_the_shared_day() {
        // The film's 21 Mar (day of the year 79) is fv-weather's shared day 0, 21 Mar 1970.
        assert_eq!(record_day(79), fv_weather::SHARED_DAY_0);
        assert_eq!(record_year(79), 1970);
        assert_eq!(record_year(79 + 300), 1971);
    }
}

#[cfg(test)]
mod twilight_tests {
    use super::*;

    /// The light on level ground, lux.
    fn ground_lux(s: &Sky) -> f64 {
        let sun = s.sun_w_m2 as f64 * (-s.sun_dir[2]).max(0) as f64 / 65_536.0;
        sun * twilight::SUN_LM_PER_W + twilight::lux_of(s)
    }
    fn clear() -> Weather { let mut w = Weather::new(); w.cloud = 0; w }
    /// The sun's height, degrees.
    fn elev(doy: u32, hour: f32) -> f64 { sun_at(doy, hour)[2].asin().to_degrees() }
    /// A day whose evening (17:30 to 21:00) has no moon up.
    fn moonless() -> u64 { (79..79 + 30u64).find(|&d| (0..15).all(|k| moon(d, 17.5 + k as f32 / 4.0, 0.0).uw_m2 == 0.0)).expect("a moonless dusk") }

    #[test]
    fn dusk_falls_smoothly_without_steps() {
        let (w, doy, day) = (clear(), 80, moonless());
        let mut last: Option<(f64, f64)> = None;
        // Steps of 10 s of the day: a tenth of the calendar's own. From
        // 1.5° up (the day sky above it is whole W/m², the day branch's own).
        for k in 0..2000 {
            let hour = 17.5 + k as f32 / 360.0;
            let e = elev(doy, hour);
            if e > 1.5 { continue }
            if e < -12.0 { break }
            let lux = ground_lux(&sky_at(doy, hour, &w, day));
            if let Some((e0, l0)) = last {
                // ~0.03° a step: the measured fall is at most 3.2 % a step (the
                // day sky above 1.15°, whole W/m², and the seam there: 15 %).
                let fall = l0 / lux;
                let most = if e0 > 1.1 { 1.15 } else { 1.04 };
                assert!(e < e0 && (0.999..most).contains(&fall), "{e0:.3}° → {e:.3}°: {l0:.4} → {lux:.4} lux");
            }
            last = Some((e, lux));
        }
        assert!(last.unwrap().0 < -6.0);
    }

    #[test]
    fn twilight_follows_the_source() {
        let (w, doy, day) = (clear(), 80, moonless());
        let mut seen = 0;
        for k in 0..2000 {
            let hour = 17.5 + k as f32 / 360.0;
            let e = elev(doy, hour);
            if !(-12.0..=0.0).contains(&e) { continue }
            // (The source's twilight with the moonless night sky's own light,
            // which `twilight::lux` adds.)
            let r = ground_lux(&sky_at(doy, hour, &w, day)) / (twilight::clear_lux(e) + twilight::NIGHT_SKY_LUX);
            assert!((r - 1.0).abs() < 0.03, "{e:.2}°: {r:.3}");
            seen += 1;
        }
        assert!(seen > 100);
    }

    #[test]
    fn cloud_still_dims_twilight() {
        // Brown (1952, quoted in USNO Circular 171, App. B): divide clear-day
        // light by 2 under thin cloud, 3 under average cloud, 10 under dark
        // stratus. Here 1 − 0.7 × cover: ÷2.7 at 90 %, once (not again on top).
        let (doy, day) = (80, moonless());
        let mut cloudy = clear();
        cloudy.cloud = 900;
        for k in 0..2000 {
            let hour = 17.5 + k as f32 / 360.0;
            let e = elev(doy, hour);
            if !(-10.0..=0.0).contains(&e) { continue }
            let (c, o) = (ground_lux(&sky_at(doy, hour, &clear(), day)), ground_lux(&sky_at(doy, hour, &cloudy, day)));
            let cut = c / o;
            assert!((2.6..2.8).contains(&cut), "{e:.2}°: clear {c:.4}, 90 % cloud {o:.4} lux (÷{cut:.2})");
        }
    }

    #[test]
    fn twilight_and_moon_add() {
        // A dusk with the moon up and bright: the sky's light on level ground
        // is more than the twilight's alone and more than the moon's alone.
        let (w, doy) = (clear(), 80);
        let mut found = 0;
        for day in 79..79 + 30u64 { for k in 0..12 {
            let hour = 18.5 + k as f32 / 4.0;
            let e = elev(doy, hour);
            let mo = moon(day, hour, 0.0);
            if !(-9.0..=-3.0).contains(&e) || mo.uw_m2 < 500.0 { continue }
            let both = ground_lux(&sky_at(doy, hour, &w, day));
            let tw = twilight::clear_lux(e);
            let moon_only = mo.uw_m2 * 1e-6 * twilight::OVERHEAD_LM_PER_W * mo.dir[2].max(0.0);
            assert!(both > tw && both > moon_only && both >= 0.99 * (tw + moon_only), "{e:.1}°: both {both:.4}, twilight {tw:.4}, moon {moon_only:.4} lux");
            found += 1;
        } }
        assert!(found > 0, "no moonlit dusk");
    }
}

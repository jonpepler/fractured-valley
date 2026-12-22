//! A stand-in planet until the cube planet spike (WO18c) writes real fields:
//! seeded noise on the sphere vector, so nothing depends on the cube faces
//! and nothing shows at their edges.
//!
//! - Continents: domain-warped fractal noise on the unit sphere, with a
//!   ridged term for mountain belts; sea level set so `land_fraction` of the
//!   sphere's *area* is land (cells weighted by their solid angle).
//! - Corner rule (20.9, R10 A′): the ground is pushed down around each of
//!   the 8 cube corners and forced to open ocean within `corner_ocean_deg`.
//! - Temperature: annual mean from latitude, minus a 6.5 K/km lapse rate.
//! - Moisture proxy: Earth's zonal pattern (wet ITCZ, dry subtropics, wet
//!   storm tracks, dry poles) times nearness to the sea (an ocean fraction
//!   diffused over the cube's neighbours), plus noise.
//! - Biomes from temperature, moisture and height.
//! - Clouds: [`clouds`], latitude bands whose noise drifts with the zonal
//!   winds (trades west, westerlies east).

use super::cube::*;
use super::noise::{hash01, Noise};

#[derive(Clone, Debug)]
pub struct StandIn {
    pub seed: u64,
    /// Share of the sphere's area that is land.
    pub land_fraction: f64,
    /// Around each cube corner, this many degrees are always open ocean.
    pub corner_ocean_deg: f64,
    /// Around each corner, the ground is pushed down over this many degrees.
    pub corner_push_deg: f64,
}

impl Default for StandIn {
    fn default() -> Self { StandIn { seed: 7, land_fraction: 0.32, corner_ocean_deg: 6.0, corner_push_deg: 22.0 } }
}

fn smooth(e0: f64, e1: f64, x: f64) -> f64 { let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0); t * t * (3.0 - 2.0 * t) }
fn add(a: V3, b: V3, k: f64) -> V3 { [a[0] + k * b[0], a[1] + k * b[1], a[2] + k * b[2]] }

/// Annual-mean sea-level temperature (°C) at a latitude (radians): a fit
/// to Earth's zonal mean (27 °C at the equator, ~8 °C at 45°, −23 °C at
/// the poles).
pub fn zonal_temperature(lat: f64) -> f64 { 27.0 - 50.0 * (lat.abs() / std::f64::consts::FRAC_PI_2).powf(1.4) }

/// How wet the zonal circulation makes a latitude (0–1): the ITCZ, the dry
/// subtropical highs, the storm tracks, the dry poles.
pub fn zonal_moisture(lat_deg: f64) -> f64 {
    let a = lat_deg.abs();
    let g = |c: f64, w: f64| (-((a - c) / w).powi(2)).exp();
    (0.25 + 0.85 * g(0.0, 11.0) - 0.2 * g(25.0, 7.0) + 0.5 * g(52.0, 12.0) - 0.1 * g(85.0, 10.0)).clamp(0.0, 1.0)
}

impl StandIn {
    pub fn build(&self, n: u32) -> CubePlanet {
        let grid = Grid::new(n);
        let mut p = CubePlanet::new(grid);
        let k = grid.cells();
        let warp = Noise::new(self.seed ^ 0x11);
        let cont = Noise::new(self.seed ^ 0x22);
        let ridge = Noise::new(self.seed ^ 0x33);
        let detail = Noise::new(self.seed ^ 0x44);
        let wet = Noise::new(self.seed ^ 0x55);
        let corners = corners();
        let push = self.corner_push_deg.to_radians();

        // 1. Raw elevation.
        let mut raw = vec![0.0f64; k];
        let mut area = vec![0.0f64; k];
        let mut dirs = vec![[0.0; 3]; k];
        for idx in 0..k {
            let c = grid.cell(idx);
            let v = grid.centre(c);
            dirs[idx] = v;
            area[idx] = grid.solid_angle(c);
            let s = 1.3;
            let w = [warp.fbm([v[0] * s + 3.1, v[1] * s, v[2] * s], 4, 0.5),
                     warp.fbm([v[0] * s, v[1] * s + 7.7, v[2] * s], 4, 0.5),
                     warp.fbm([v[0] * s, v[1] * s, v[2] * s - 5.3], 4, 0.5)];
            let q = add(v, w, 0.55);
            let mut h = cont.fbm([q[0] * 1.5, q[1] * 1.5, q[2] * 1.5], 7, 0.52);
            // Mountain belts: ridged noise, strongest where the ground is
            // already high-ish.
            let r = 1.0 - ridge.fbm([q[0] * 2.6, q[1] * 2.6, q[2] * 2.6], 5, 0.5).abs() * 2.2;
            h += 0.22 * r.max(0.0).powi(3) * smooth(-0.1, 0.25, h);
            h += 0.04 * detail.fbm([v[0] * 24.0, v[1] * 24.0, v[2] * 24.0], 3, 0.5);
            // The corner rule: push the ground down near the 8 corners.
            for c in &corners {
                let ang = dot(v, *c).clamp(-1.0, 1.0).acos();
                if ang < push { h -= 0.6 * (1.0 - ang / push).powi(2); }
            }
            raw[idx] = h;
        }

        // 2. Sea level by area.
        let mut order: Vec<usize> = (0..k).collect();
        order.sort_by(|a, b| raw[*b].partial_cmp(&raw[*a]).unwrap());
        let total: f64 = area.iter().sum();
        let mut acc = 0.0;
        let mut sea = raw[order[0]];
        for &i in &order {
            acc += area[i];
            if acc >= self.land_fraction * total { sea = raw[i]; break; }
        }
        let top = raw[order[0]];
        let bottom = raw[order[k - 1]];
        let ocean_deg = self.corner_ocean_deg.to_radians();
        for idx in 0..k {
            let h = raw[idx];
            let mut m = if h > sea {
                // Land: a curve that keeps most land low, with a few high ranges.
                6000.0 * ((h - sea) / (top - sea)).powf(1.6)
            } else {
                -200.0 - 5000.0 * ((sea - h) / (sea - bottom)).powf(0.6)
            };
            if h > sea && m < 1.0 { m = 1.0 }
            // Hard corner rule.
            let v = dirs[idx];
            if corners.iter().any(|c| dot(v, *c).clamp(-1.0, 1.0).acos() < ocean_deg) { m = m.min(-3000.0) }
            p.height[idx] = m as f32;
        }
        // Continental shelves: sea cells next to land are shallow.
        let mut shelf = vec![false; k];
        for idx in 0..k {
            if p.height[idx] >= 0.0 { continue }
            let c = grid.cell(idx);
            let near = SIDES.iter().any(|s| p.height[grid.index(grid.neighbour(c, *s))] > 0.0);
            if near { shelf[idx] = true }
        }
        for idx in 0..k { if shelf[idx] { p.height[idx] = p.height[idx].max(-150.0) } }

        // 3. Nearness to the sea: ocean fraction diffused over neighbours.
        let mut sea_near: Vec<f64> = (0..k).map(|i| if p.height[i] < 0.0 { 1.0 } else { 0.0 }).collect();
        let steps = (n as usize / 4).max(4);
        for _ in 0..steps {
            let next: Vec<f64> = (0..k).map(|i| {
                let c = grid.cell(i);
                let s: f64 = SIDES.iter().map(|d| sea_near[grid.index(grid.neighbour(c, *d))]).sum();
                if p.height[i] < 0.0 { 1.0 } else { 0.4 * sea_near[i] + 0.6 * s / 4.0 }
            }).collect();
            sea_near = next;
        }

        // 4. Temperature, moisture, biome, lights.
        let mut precip = vec![0.0f32; k];
        for idx in 0..k {
            let v = dirs[idx];
            let (lat, _) = lat_lon(v);
            let h = p.height[idx] as f64;
            let t = zonal_temperature(lat) - 6.5 * h.max(0.0) / 1000.0
                + 2.5 * wet.fbm([v[0] * 3.0 + 9.0, v[1] * 3.0, v[2] * 3.0], 3, 0.5);
            p.temperature[idx] = t as f32;
            let m = (zonal_moisture(lat.to_degrees()) * (0.6 + 0.6 * sea_near[idx])
                + 0.3 * wet.fbm([v[0] * 4.0, v[1] * 4.0, v[2] * 4.0], 4, 0.5)).clamp(0.0, 1.0);
            precip[idx] = (m * 8.0) as f32;
            let s = if h < 0.0 {
                if t < -2.0 { Surface::SeaIce } else if h > -160.0 { Surface::Shallow } else { Surface::Ocean }
            } else if t < -9.0 {
                Surface::IceSheet
            } else if h > 3300.0 && t < 0.0 {
                Surface::Snow
            } else if h > 2500.0 {
                Surface::Rock
            } else if t < -3.0 {
                Surface::Tundra
            } else if t < 4.0 {
                if m > 0.35 { Surface::Boreal } else { Surface::Tundra }
            } else if m < 0.23 {
                Surface::Desert
            } else if m < 0.42 {
                if t > 17.0 { Surface::Savanna } else { Surface::Grass }
            } else if t > 21.0 && m > 0.62 {
                Surface::Rainforest
            } else if m < 0.52 && t > 17.0 {
                Surface::Savanna
            } else {
                Surface::Forest
            };
            p.surface[idx] = s;
            // Towns: on mild, low, wet-enough land near the sea; sparse.
            if !s.is_water() && h < 1500.0 && (2.0..27.0).contains(&t) && s != Surface::Desert {
                let c = grid.cell(idx);
                let r = hash01(self.seed ^ 0x66, c.face as i64, c.i as i64, c.j as i64);
                let want = 0.06 + 0.35 * sea_near[idx] * m;
                if r < want * 0.5 { p.lights[idx] = (0.4 + 0.6 * (r / want)) as f32 }
            }
        }
        p.precip = Some(precip);
        p.cloud = clouds(&grid, self.seed, 0.0, 0.0);
        p
    }
}

/// The zonal wind's drift of cloud (radians of longitude per day, + east):
/// trades blow west, the westerlies east, polar easterlies west.
pub fn zonal_drift(lat_deg: f64) -> f64 {
    let a = lat_deg.abs();
    let g = |c: f64, w: f64| (-((a - c) / w).powi(2)).exp();
    (-0.10 * g(12.0, 12.0) + 0.16 * g(48.0, 12.0) - 0.05 * g(78.0, 8.0)) * 1.0
}

/// Cloud cover (0–1) per cell at time `day` (days since the start), with
/// the ITCZ following the sun by `season` (−1 = southern summer … 1 =
/// northern summer). Latitude bands: the ITCZ, clear subtropics, cloudy
/// storm tracks, thinner over the poles.
pub fn clouds(grid: &Grid, seed: u64, day: f64, season: f64) -> Vec<f32> {
    let big = Noise::new(seed ^ 0x77);
    let fine = Noise::new(seed ^ 0x88);
    let warp = Noise::new(seed ^ 0x99);
    let itcz = 6.0 * season;
    (0..grid.cells()).map(|idx| {
        let v = grid.centre(grid.cell(idx));
        let (lat, lon) = lat_lon(v);
        let ld = lat.to_degrees();
        let a = ld.abs();
        let g = |c: f64, w: f64, x: f64| (-((x - c) / w).powi(2)).exp();
        let band = 0.30 + 0.45 * g(itcz, 6.0, ld) - 0.22 * g(22.0, 8.0, a) + 0.38 * g(55.0, 13.0, a) - 0.05 * g(88.0, 8.0, a);
        // Move the pattern with the wind: sample the noise where this air
        // was some time ago. Shear would stretch any one pattern into thin
        // streaks within weeks, so two layers of limited age (at most
        // CYCLE days) cross-fade, each starting afresh from new noise when
        // its weight is zero (flow noise).
        const CYCLE: f64 = 3.0;
        let mut c = 0.0;
        let mut w2 = 0.0;
        for layer in 0..2 {
            let phase = day / CYCLE + 0.5 * layer as f64;
            let cycle = phase.floor();
            let f = phase - cycle;
            let wgt = 1.0 - (2.0 * f - 1.0).abs();
            if wgt <= 0.0 { continue }
            let age = f * CYCLE;
            let q = from_lat_lon(lat, lon - zonal_drift(ld) * age);
            let o = 13.7 * cycle + 5.1 * layer as f64;
            // Stretched east–west (clouds streak along the wind).
            let w = warp.fbm([q[0] * 2.0 + o, q[1] * 2.0, q[2] * 2.0], 3, 0.5);
            let s = [q[0] * 3.0 + 0.8 * w + o, q[1] * 3.0 - 0.8 * w, q[2] * 6.0 - o];
            let v = big.fbm(s, 5, 0.55) * 0.9 + 0.35 * fine.fbm([q[0] * 14.0 + o, q[1] * 14.0, q[2] * 22.0], 2, 0.5);
            c += wgt * v;
            w2 += wgt * wgt;
        }
        let c = c / w2.sqrt().max(1e-9);
        (((c + band - 0.45) * 2.6).clamp(0.0, 1.0)) as f32
    }).collect()
}

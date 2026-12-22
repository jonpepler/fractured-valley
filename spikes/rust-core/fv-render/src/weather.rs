//! Falling weather drawn over a finished frame: rain streaks, snow flakes
//! and sleet, an overcast dimming and a lightning flash, on the RGBA8 bytes
//! [`crate::Renderer::render`] gives (or any frame drawn for the same
//! [`Camera`] and size). View only: it reads the caller's weather and never
//! touches the simulation.
//!
//! - **Driven only by the caller.** What falls, how hard, the wind it
//!   drifts with, the cloud and any flash all come from [`Weather`]; there's
//!   no weather of its own and no randomness beyond a fixed hash.
//! - **Anchored to the world.** Every drop belongs to an emitter on a grid
//!   fixed to the world through the camera (native pixels from the
//!   camera's origin, as the sprites are), so panning the camera carries
//!   the drops with the ground rather than sliding them across it.
//! - **Deterministic.** The same pixels, size, camera, weather and
//!   `t_seconds` give the same bytes. Each emitter lets one drop fall at a
//!   time, for a short life (half a second for rain, two seconds for
//!   snow), fading in and out at its ends; whether a drop falls in a given
//!   life is a hash of the emitter and the life, at the odds the rate sets.
//! - **Crisp.** Streaks and flakes are one pixel wide at the native
//!   (sprite) resolution, drawn as `cam.scale` × `cam.scale` blocks on the
//!   same grid as the sprites; nothing is blurred.
//! - **Wind.** The drops' slant and drift follow `wind_mm_s` (world x and
//!   y, projected as the renderer projects the world). A drop's position
//!   is its emitter plus its velocity times its age, so a change in the
//!   wind moves drops by at most the change × half a life (a few pixels for
//!   rain, more for snow): pass a wind smoothed over a second or so, not
//!   every gust of a single tick.
//!
//! **Limitation:** it draws over everything. It has no depth, so drops show
//! in front of walls and roofs, indoors and under trees, and they don't
//! stop at the ground. Drawing them in the sprite passes, with the depth,
//! would fix that. It also draws no lying snow: snow on the ground waits
//! for a snowpack the simulation books.

use crate::Camera;

/// What falls.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Kind {
    /// Streaks, 3 to 6 pixels long, falling 4 to 7 m/s.
    Rain,
    /// Single-pixel flakes falling about 1 m/s, wobbling as they drift.
    Snow,
    /// Rain mixed with ice pellets (single bright pixels falling ~3 m/s).
    Sleet,
}

/// The weather to draw, from the caller's fields.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct Weather {
    pub kind: Kind,
    /// Precipitation rate, mm/h of water: about 0.5 is a drizzle, 4 steady
    /// rain, 30 a downpour. 0 (or not a number) draws no drops.
    pub rate_mm_h: f32,
    /// The wind the drops drift with, mm/s, along world x and y.
    pub wind_mm_s: [f32; 2],
    /// Cloud cover, per mille (0 … 1000): darkens and cools the frame
    /// gently. 0 leaves the frame's colours as they are.
    pub cloud_permille: u16,
    /// Lightning: how bright a flash lights this frame (0 … 1), if any.
    /// Only drawn when given; nothing here makes lightning of its own.
    pub flash: Option<f32>,
}

impl Weather {
    /// No precipitation, no cloud, no flash: draws nothing.
    pub const CLEAR: Weather = Weather { kind: Kind::Rain, rate_mm_h: 0.0, wind_mm_s: [0.0, 0.0], cloud_permille: 0, flash: None };
}

fn hash(a: u32) -> u32 {
    let mut s = a.wrapping_mul(747796405).wrapping_add(2891336453);
    s = ((s >> ((s >> 28) + 4)) ^ s).wrapping_mul(277803737);
    (s >> 22) ^ s
}

/// A hash as 0 … 1.
fn unit(a: u32) -> f32 { (a >> 8) as f32 / (1u32 << 24) as f32 }

fn srgb_to_lin(s: f32) -> f32 { if s <= 0.04045 { s / 12.92 } else { ((s + 0.055) / 1.055).powf(2.4) } }
fn lin_to_srgb(c: f32) -> f32 { if c <= 0.0031308 { c * 12.92 } else { 1.055 * c.powf(1.0 / 2.4) - 0.055 } }

/// sRGB byte → linear light.
fn to_lin() -> &'static [f32; 256] {
    static T: std::sync::OnceLock<[f32; 256]> = std::sync::OnceLock::new();
    T.get_or_init(|| std::array::from_fn(|v| srgb_to_lin(v as f32 / 255.0)))
}

/// Linear light (0 … 1 in 1/`ENC` steps) → sRGB byte; fine enough that
/// every byte value survives the round trip.
const ENC: usize = 16383;
fn to_srgb() -> &'static [u8] {
    static T: std::sync::OnceLock<Vec<u8>> = std::sync::OnceLock::new();
    T.get_or_init(|| (0..=ENC).map(|i| (lin_to_srgb(i as f32 / ENC as f32) * 255.0 + 0.5) as u8).collect())
}

/// One kind of falling thing.
struct Layer {
    /// Emitter grid spacing, native pixels.
    grid: i64,
    /// Screen velocity, native px/s.
    v: [f32; 2],
    /// A drop's life, seconds.
    life: f32,
    /// The odds an emitter drops something in a life.
    odds: f32,
    /// Streak length in pixels (1 = a flake or pellet).
    len: i32,
    /// Peak opacity.
    alpha: f32,
    /// Sideways wobble: amplitude (px) and rate (radians/s).
    wobble: (f32, f32),
    /// Which colour (0 = rain, 1 = ice).
    colour: usize,
    salt: u32,
}

/// Draw `weather` over `px` (RGBA8, `w`×`h`, row-major, drawn for `cam`)
/// at `t_seconds`. Returns without drawing if `px` isn't `w`×`h`×4 bytes or
/// either side is 0. Alpha is left as it is.
pub fn overlay(px: &mut [u8], w: u32, h: u32, cam: &Camera, weather: &Weather, t_seconds: f64) {
    let len_ok = (w as usize).checked_mul(h as usize).and_then(|n| n.checked_mul(4)) == Some(px.len());
    if w == 0 || h == 0 || !len_ok { return }
    let scale = cam.scale.max(1);
    let (nw, nh) = (w.div_ceil(scale) as i64, h.div_ceil(scale) as i64);
    // The renderer's camera origin (lib.rs `draw`): where world cell
    // (0, 0, 0) lands, in native pixels.
    let [cx, cy, cz] = cam.centre.map(|c| c as i64);
    let origin = [nw / 2 - 2 * (cx - cy) - 2, nh / 2 - (cx + cy - 2 * cz) - 2];

    let c = weather.cloud_permille.min(1000) as f32 / 1000.0;
    // Overcast: a full cover leaves ~65 % of the light, a little bluer.
    let dim = [1.0 - 0.36 * c, 1.0 - 0.32 * c, 1.0 - 0.24 * c];
    let flash = weather.flash.filter(|f| f.is_finite()).unwrap_or(0.0).clamp(0.0, 1.0);
    let tint = c > 0.0 || flash > 0.0;

    // The drops, onto a native-size coverage image (opacity per colour).
    let rate = if weather.rate_mm_h.is_finite() { weather.rate_mm_h.clamp(0.0, 500.0) } else { 0.0 };
    let t = t_seconds;
    let mut cover: Vec<[u8; 2]> = Vec::new();
    if rate > 0.0 && t.is_finite() {
        cover = vec![[0u8; 2]; (nw * nh) as usize];
        for layer in layers(weather.kind, rate, weather.wind_mm_s) {
            fall(&mut cover, nw, nh, origin, &layer, t);
        }
    }
    if cover.is_empty() && !tint { return }

    let (lin, srgb) = (to_lin(), to_srgb());
    let enc = |l: f32| srgb[(l.clamp(0.0, 1.0) * ENC as f32 + 0.5) as usize];
    // A channel's light after the cloud and flash is `l × lift[ch] + lift_add`.
    let lift = dim.map(|d| d * (1.0 - 0.5 * flash));
    let lift_add = 0.5 * flash;
    let plain: [[u8; 256]; 3] = std::array::from_fn(|ch| std::array::from_fn(|v| if tint { enc(lin[v] * lift[ch] + lift_add) } else { v as u8 }));
    // The drops' colours: pale grey-blue rain, near-white ice, dimmed by the
    // cloud and lit by a flash.
    let cols = [[0.42f32, 0.46, 0.52], [0.80, 0.83, 0.90]].map(|col| std::array::from_fn::<f32, 3, _>(|ch| (col[ch] * (1.0 - 0.35 * c) + flash).min(1.0)));

    // Under a drop, each channel's light becomes `l × mul + add`, the
    // cloud, flash and drops in one, in fixed point: `l` and `add` in
    // 1/ENC steps, `mul` in 1/65536.
    let lin_fx: [u32; 256] = std::array::from_fn(|v| (lin[v] * ENC as f32 + 0.5) as u32);
    let srgb: &[u8; ENC + 1] = srgb.try_into().expect("table size");
    let fx = |a0: u8, a1: u8| -> [u32; 6] {
        let (a0, a1) = (a0 as f32 / 255.0, a1 as f32 / 255.0);
        let keep = (1.0 - a0) * (1.0 - a1);
        let mut m = [0u32; 6];
        for ch in 0..3 {
            m[2 * ch] = (lift[ch] * keep * 65536.0) as u32;
            m[2 * ch + 1] = ((lift_add * keep + cols[0][ch] * a0 * (1.0 - a1) + cols[1][ch] * a1) * ENC as f32 + 0.5) as u32;
        }
        m
    };
    // Rain alone or ice alone, by opacity (where both fall on one pixel,
    // worked out there).
    let (only0, only1): (Vec<[u32; 6]>, Vec<[u32; 6]>) = if cover.is_empty() { (Vec::new(), Vec::new()) } else { ((0..=255).map(|a| fx(a, 0)).collect(), (0..=255).map(|a| fx(0, a)).collect()) };
    let (w, scale, nw) = (w as usize, scale as usize, nw as usize);
    for (y, row) in px.chunks_exact_mut(w * 4).enumerate() {
        let line = if cover.is_empty() { &[][..] } else { &cover[y / scale * nw..(y / scale + 1) * nw] };
        for (nx, block) in row.chunks_mut(scale * 4).enumerate() {
            let a = line.get(nx).copied().unwrap_or([0, 0]);
            if a == [0, 0] {
                if tint { for p in block.chunks_exact_mut(4) { for ch in 0..3 { p[ch] = plain[ch][p[ch] as usize] } } }
                continue;
            }
            let both;
            let m = match a { [a0, 0] => &only0[a0 as usize], [0, a1] => &only1[a1 as usize], [a0, a1] => { both = fx(a0, a1); &both } };
            for p in block.chunks_exact_mut(4) {
                for ch in 0..3 { p[ch] = srgb[(((lin_fx[p[ch] as usize] * m[2 * ch]) >> 16) + m[2 * ch + 1]).min(ENC as u32) as usize] }
            }
        }
    }
}

/// The layers a kind of weather falls in, at `rate` mm/h in `wind` mm/s.
fn layers(kind: Kind, rate: f32, wind: [f32; 2]) -> Vec<Layer> {
    // Wind in cells/s (10 cells a metre), capped at a gale (40 m/s).
    let wind = wind.map(|v| if v.is_finite() { (v / 100.0).clamp(-400.0, 400.0) } else { 0.0 });
    // World (x, y) shows at (2(x − y), x + y) native px, a fall of z at
    // −2z. `speed` is the fall speed in cells/s; `drift` how much of the
    // wind the drop takes up (all of it, near enough, for anything small).
    let vel = |speed: f32, drift: f32| [2.0 * (wind[0] - wind[1]) * drift, (wind[0] + wind[1]) * drift + 2.0 * speed];
    // How busy: a drizzle leaves most emitters idle, a downpour few.
    let busy = rate / (rate + 4.0);
    let rain = |odds: f32| {
        let v = vel(40.0 + 30.0 * busy, 1.0);
        Layer { grid: 5, v, life: 0.5, odds, len: (3.0 + 3.0 * busy).round() as i32, alpha: 0.35 + 0.3 * busy, wobble: (0.0, 0.0), colour: 0, salt: 1 }
    };
    // Snow's rate is of water; the same water as snow is far more flakes.
    let snow_busy = rate / (rate + 1.0);
    match kind {
        Kind::Rain => vec![rain(busy)],
        Kind::Snow => vec![Layer { grid: 5, v: vel(10.0, 1.0), life: 2.0, odds: 0.1 + 0.85 * snow_busy, len: 1, alpha: 0.9, wobble: (1.6, 2.6), colour: 1, salt: 2 }],
        Kind::Sleet => vec![
            rain(0.6 * busy),
            Layer { grid: 6, v: vel(30.0, 1.0), life: 1.0, odds: 0.15 + 0.6 * busy, len: 1, alpha: 0.85, wobble: (0.0, 0.0), colour: 1, salt: 3 },
        ],
    }
}

/// Lay one layer's drops at time `t` onto `cover`.
fn fall(cover: &mut [[u8; 2]], nw: i64, nh: i64, origin: [i64; 2], l: &Layer, t: f64) {
    let speed = (l.v[0] * l.v[0] + l.v[1] * l.v[1]).sqrt();
    // Each emitter's lives are a fixed length whatever the wind, so a
    // change of wind never re-picks which drops fall. A fierce wind would
    // carry a drop across the whole frame in a life: then only the middle
    // of each life is drawn, so a drop shows for at most 120 px of travel,
    // and proportionally more lives drop something, so the density holds.
    let life = l.life as f64;
    let shown = if speed * l.life > 120.0 { 120.0 / speed } else { l.life };
    let odds = (l.odds * l.life / shown).min(1.0);
    let dir = if speed > 0.0 { [l.v[0] / speed, l.v[1] / speed] } else { [0.0, 1.0] };
    // Step the streak's tail one whole pixel at a time along its longer axis.
    let major = dir[0].abs().max(dir[1].abs()).max(1e-6);
    let step = [dir[0] / major, dir[1] / major];
    // How far a drop gets from its emitter, along x and y: half a life's
    // travel, plus the streak, the wobble and the grid cell.
    let reach = l.v.map(|v| (v.abs() * shown * 0.5 + l.len as f32 + l.wobble.0 + 2.0).ceil() as i64 + l.grid);
    let g = l.grid;
    // Emitters (relative to the origin) whose drops can reach the frame.
    let (i0, i1) = ((-origin[0] - reach[0]).div_euclid(g), (nw - origin[0] + reach[0]).div_euclid(g));
    let (j0, j1) = ((-origin[1] - reach[1]).div_euclid(g), (nh - origin[1] + reach[1]).div_euclid(g));
    // Lives are counted from t = 0: how many have passed, and how far into
    // the next, in f64 so a long film keeps its precision.
    let lives_f = (t / life).floor();
    let (lives, phase) = (lives_f.rem_euclid(4294967296.0) as u32, (t / life - lives_f) as f32);
    let life = life as f32;
    let fade = 0.15 * shown;
    let (from, to) = (0.5 * (life - shown), 0.5 * (life + shown));
    let tail: Vec<f32> = (0..l.len).map(|k| (l.len - k) as f32 / l.len as f32).collect();
    for j in j0..=j1 {
        for i in i0..=i1 {
            // This emitter's lives start at its own offset; which life is
            // under way at `t`, and how far into it.
            // (Emitters repeat every 2³² pixels, lives every 2³² lives.)
            let e = hash(hash(i as u32 ^ l.salt.wrapping_mul(0x9e37_79b9)) ^ j as u32);
            let x = phase + unit(e);
            let n = lives.wrapping_add(x as u32);
            let age = x.fract() * life;
            let hn = hash(e ^ hash(n ^ 0x5bd1_e995));
            if unit(hn) >= odds { continue }
            if age <= from || age >= to { continue }
            let alpha = l.alpha * ((age - from) / fade).min((to - age) / fade).min(1.0);
            if alpha <= 0.02 { continue }
            // Where the drop is, from its emitter's corner: its spot in the
            // cell this life, moved on by its age (centred, so a change of
            // wind moves it least).
            let corner = [origin[0] + i * g, origin[1] + j * g];
            let mut p = [
                g as f32 * unit(hash(hn ^ 1)) + l.v[0] * (age - 0.5 * life),
                g as f32 * unit(hash(hn ^ 2)) + l.v[1] * (age - 0.5 * life),
            ];
            if l.wobble.0 > 0.0 {
                let wob = l.wobble.0 * (l.wobble.1 * (age + 3.0 * unit(hash(hn ^ 3))) + 6.283 * unit(hash(hn ^ 4))).sin();
                p[0] += -dir[1] * wob;
                p[1] += dir[0] * wob;
            }
            let a8 = alpha * 255.0 + 0.5;
            for k in 0..l.len {
                // The head is brightest; the tail fades.
                let a = (a8 * tail[k as usize]) as u8;
                let x = corner[0] + (p[0] - step[0] * k as f32).floor() as i64;
                let y = corner[1] + (p[1] - step[1] * k as f32).floor() as i64;
                if x < 0 || y < 0 || x >= nw || y >= nh { continue }
                let c = &mut cover[(y * nw + x) as usize][l.colour];
                *c = (*c).max(a);
            }
        }
    }
}

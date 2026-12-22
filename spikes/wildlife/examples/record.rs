//! Record a short clip of the wildlife valley as `fv-draw` figures (WO26 → WO28).
//!
//!   cargo run --release --example record -- [--out FILE] [--seconds N] [--fps N]
//!                                           [--frames-per-tick N] [--relief F] [--plain]
//!
//! Runs the sim on a small valley (8 × 5 tiles, 64 × 40 m, seed 7) at 09:00 on a June day with a
//! few animals of each species placed close together (adults and young, and one roe carcass), with
//! `drivers::Grazer` deciding (not the minds). Each tick (15 s) becomes `--frames-per-tick`
//! frames, figures blended between ticks with `Figure::lerp`.
//!
//! A thin demo layer over Grazer so there is something to see (`--plain` turns it off): grazers
//! drift slowly while they forage instead of standing on one spot, tits hop and flit between
//! points, and for a few ticks the fox chases the nearest hare, which flees, while animals near
//! the chase stop and watch (Alert).
//!
//! Drawing: `fv-render` needs a GPU (none here: no Vulkan driver) and doesn't draw figures yet, so
//! this draws on the CPU in the same 2:1 projection (screen x = k(x − y), y = k(x + y)/2 − kz,
//! nearer = larger x + y + z): the ground as 10 cm columns coloured by habitat and lit by a fixed
//! sun, each figure posed from its hint, phase, size and facing (a stand-in for the renderer's
//! own posing, using `fv_draw::Plan::bones` radii and part colours as given), with a blob
//! shadow and a dark outline. Close-ups in the empty corners follow the roe doe (top right) and
//! the vixen (bottom left) at 7 px per cell.
//!
//! `--relief F` scales the tiles' heights (relative to the lowest tile): `Tile::z` spans
//! kilometres (noise 0..1000 × 1500 cm), so the default 0.002 turns ~22 m per tile into ~4 cm (the
//! valley still rises a few metres across).
//! The figures' `at.z` is scaled the same way, so feet stay on the ground.

use fv_draw::{bird, quadruped as q, Figure, Hint, Part, Plan};
use fv_wildlife::body::Intent;
use fv_wildlife::draw::{self, ground_cm, CELL_CM};
use fv_wildlife::drivers::Grazer;
use fv_wildlife::sim::{Brain, Cause, Sim, EPOCH};
use fv_wildlife::species::*;
use fv_wildlife::units::*;
use fv_wildlife::world::Habitat;
use std::collections::HashMap;
use std::io::Write;
use std::process::{Command, Stdio};

const SEED: u64 = 7;
const TILES: (i32, i32) = (8, 5);
/// Main view: screen pixels per cell along x − y.
const K_MAIN: f32 = 1.75;
/// The close-up insets: size and scale (they sit in the empty corners of the main view).
const INSET: (usize, usize, f32) = (520, 280, 7.0);
/// When the chase runs (ticks from the start of the clip).
const CHASE: std::ops::Range<u32> = 8..12;

struct Args { out: String, seconds: u32, fps: u32, fpt: u32, relief: f32, plain: bool }

fn args() -> Args {
    let mut a = Args { out: "/home/user/fractured-valley-store/videos/wildlife/wildlife-record_meadow_day_cpu_grazer-chase.mp4".into(), seconds: 12, fps: 10, fpt: 6, relief: 0.002, plain: false };
    let raw: Vec<String> = std::env::args().skip(1).collect();
    let mut i = 0;
    while i < raw.len() {
        let v = raw.get(i + 1).cloned().unwrap_or_default();
        match raw[i].as_str() {
            "--out" => a.out = v,
            "--seconds" => a.seconds = v.parse().expect("--seconds N"),
            "--fps" => a.fps = v.parse().expect("--fps N"),
            "--frames-per-tick" => a.fpt = v.parse::<u32>().expect("--frames-per-tick N").max(1),
            "--relief" => a.relief = v.parse().expect("--relief F"),
            "--plain" => { a.plain = true; i += 1; continue }
            k => panic!("unknown option {k}"),
        }
        i += 2;
    }
    a
}

// ---------------------------------------------------------------- the demo layer over Grazer

/// Grazer, plus (unless plain) drift while foraging, tits flitting, and one scripted chase.
struct Demo { g: Grazer, plain: bool, start: u32, fox: u32, hare: Option<u32> }

fn h(seed: u64, a: u64, b: u64, salt: u64) -> u64 { fv_mind_lab::rng::hash(seed, a, b, salt) }

impl Brain for Demo {
    fn decide(&mut self, sim: &Sim, i: usize) -> Intent {
        let base = self.g.decide(sim, i);
        if self.plain { return base }
        let a = &sim.animals[i];
        let t = sim.tick - self.start;
        let (w, hh) = (sim.valley.width_cm(), sim.valley.height_cm());
        if CHASE.contains(&t) {
            let fox = sim.index_of(self.fox).map(|j| &sim.animals[j]);
            if self.hare.is_none() {
                // The nearest hare to the fox when the chase starts.
                if let Some(f) = fox {
                    self.hare = sim.animals.iter().filter(|b| b.sp == HARE_I && b.mature(sim.tick)).min_by_key(|b| dist(b.x, b.y, f.x, f.y)).map(|b| b.id);
                }
            }
            if let (Some(f), Some(hare)) = (fox, self.hare) {
                if a.id == self.fox && sim.index_of(hare).is_some() { return Intent::Chase { target: hare } }
                if a.id == hare { return Intent::Flee { from_x: f.x, from_y: f.y } }
                let d = dist(a.x, a.y, f.x, f.y);
                if a.sp == TIT_I && d < 2_500 {
                    let r = h(sim.seed, sim.tick as u64, a.id as u64, 0x717);
                    return Intent::Walk { x: (r % w as u64) as i32, y: ((r >> 20) % hh as u64) as i32 };
                }
                if a.sp != TIT_I && a.id != self.fox && d < 3_000 { return Intent::Alert }
            }
        }
        match base {
            Intent::Forage { x, y, food } if x == a.x && y == a.y => {
                if a.sp == TIT_I && h(sim.seed, sim.tick as u64, a.id as u64, 0xf11) % 4 == 0 {
                    // Flit: a short flight to another spot nearby.
                    let r = h(sim.seed, sim.tick as u64, a.id as u64, 0xf12);
                    let ang = (r % 6283) as f32 / 1000.0;
                    let d = 2_000.0 + ((r >> 16) % 2_000) as f32;
                    return Intent::Walk { x: (a.x + (ang.cos() * d) as i32).clamp(0, w - 1), y: (a.y + (ang.sin() * d) as i32).clamp(0, hh - 1) };
                }
                // Drift: graze slowly along a direction that turns every few ticks.
                let r = h(sim.seed, (sim.tick / 5) as u64, a.id as u64, 0xd71f);
                let ang = (r % 6283) as f32 / 1000.0;
                Intent::Forage { x: (x + (ang.cos() * 600.0) as i32).clamp(0, w - 1), y: (y + (ang.sin() * 600.0) as i32).clamp(0, hh - 1), food }
            }
            other => other,
        }
    }
}

// ---------------------------------------------------------------- the picture

/// The 2:1 projection: screen pixel of a world point (cells), and its depth (larger = nearer).
#[derive(Clone, Copy)]
struct Cam { k: f32, ox: f32, oy: f32 }
impl Cam {
    fn px(&self, p: [f32; 3]) -> (f32, f32) { (self.k * (p[0] - p[1]) + self.ox, self.k * (p[0] + p[1]) * 0.5 - self.k * p[2] + self.oy) }
}

struct Img { w: usize, h: usize, rgb: Vec<[f32; 3]>, depth: Vec<f32>, fig: Vec<bool> }
impl Img {
    fn new(w: usize, h: usize, bg: [f32; 3]) -> Img { Img { w, h, rgb: vec![bg; w * h], depth: vec![f32::NEG_INFINITY; w * h], fig: vec![false; w * h] } }
    fn put(&mut self, x: i32, y: i32, d: f32, c: [f32; 3], fig: bool) {
        if x < 0 || y < 0 || x as usize >= self.w || y as usize >= self.h { return }
        let i = y as usize * self.w + x as usize;
        if d >= self.depth[i] { self.depth[i] = d; self.rgb[i] = c; self.fig[i] = fig; }
    }
    /// Fill a convex polygon (screen points) at one depth.
    fn poly(&mut self, p: &[(f32, f32)], d: f32, c: [f32; 3]) {
        let (mut x0, mut x1, mut y0, mut y1) = (f32::MAX, f32::MIN, f32::MAX, f32::MIN);
        for &(x, y) in p { x0 = x0.min(x); x1 = x1.max(x); y0 = y0.min(y); y1 = y1.max(y); }
        if x1 < 0.0 || y1 < 0.0 || x0 > self.w as f32 || y0 > self.h as f32 { return }
        let area: f32 = (0..p.len()).map(|i| { let (a, b) = (p[i], p[(i + 1) % p.len()]); a.0 * b.1 - b.0 * a.1 }).sum();
        if area.abs() < 1e-6 { return }
        let s = area.signum();
        for y in (y0.floor() as i32)..=(y1.ceil() as i32) {
            for x in (x0.floor() as i32)..=(x1.ceil() as i32) {
                let (cx, cy) = (x as f32 + 0.5, y as f32 + 0.5);
                let inside = (0..p.len()).all(|i| { let (a, b) = (p[i], p[(i + 1) % p.len()]); s * ((b.0 - a.0) * (cy - a.1) - (b.1 - a.1) * (cx - a.0)) >= -0.01 });
                if inside { self.put(x, y, d, c, false) }
            }
        }
    }
    fn disc(&mut self, cx: f32, cy: f32, r: f32, d: f32, c: [f32; 3]) {
        let r = r.max(0.55);
        for y in ((cy - r).floor() as i32)..=((cy + r).ceil() as i32) {
            for x in ((cx - r).floor() as i32)..=((cx + r).ceil() as i32) {
                let (dx, dy) = (x as f32 + 0.5 - cx, y as f32 + 0.5 - cy);
                let q = (dx * dx + dy * dy) / (r * r);
                if q > 1.0 { continue }
                // A little roundness: lit from the upper left, darker at the rim.
                let lit = 1.0 + 0.18 * (-(dx + dy) / (r * 1.414)).clamp(-1.0, 1.0) - 0.15 * q;
                // Nearer toward the disc's middle, so a ball reads as a ball.
                self.put(x, y, d + (1.0 - q).sqrt() * r * 0.3, c.map(|v| v * lit), true);
            }
        }
    }
    /// A dark line round figures, where a figure meets something farther away.
    fn outline(&mut self) {
        let old = self.fig.clone();
        let dep = self.depth.clone();
        for y in 1..self.h as i32 - 1 { for x in 1..self.w as i32 - 1 {
            let i = y as usize * self.w + x as usize;
            if old[i] { continue }
            let near = [(1, 0), (-1, 0), (0, 1), (0, -1)].iter().any(|&(dx, dy)| { let j = (y + dy) as usize * self.w + (x + dx) as usize; old[j] && dep[j] > dep[i] });
            if near { self.rgb[i] = self.rgb[i].map(|v| v * 0.35 + 0.02) }
        }}
    }
    fn bytes(&self) -> Vec<u8> {
        let mut v = Vec::with_capacity(self.w * self.h * 3);
        for c in &self.rgb { for k in 0..3 { v.push((c[k].clamp(0.0, 1.0).powf(1.0 / 2.2) * 255.0 + 0.5) as u8) } }
        v
    }
    fn blit(&mut self, o: &Img, x0: usize, y0: usize) {
        for y in 0..o.h { for x in 0..o.w {
            let (sx, sy) = (x0 + x, y0 + y);
            if sx < self.w && sy < self.h { self.rgb[sy * self.w + sx] = o.rgb[y * o.w + x] }
        }}
    }
}

fn lin(c: [u8; 3]) -> [f32; 3] { c.map(|v| (v as f32 / 255.0).powf(2.2)) }

/// The ground: a height (whole cells, after `relief`) and a colour per 10 cm column.
struct Ground { nx: usize, ny: usize, z: Vec<i32>, top: Vec<[f32; 3]> }

/// Smooth value noise for blurring habitat edges (cells).
fn vnoise(x: f32, y: f32, cell: f32, salt: u64) -> f32 {
    let (gx, gy) = ((x / cell).floor(), (y / cell).floor());
    let (fx, fy) = (x / cell - gx, y / cell - gy);
    let v = |i: f32, j: f32| (h(SEED, i as i64 as u64, j as i64 as u64, salt) % 1000) as f32 / 1000.0;
    let s = |t: f32| t * t * (3.0 - 2.0 * t);
    let (sx, sy) = (s(fx), s(fy));
    let a = v(gx, gy) * (1.0 - sx) + v(gx + 1.0, gy) * sx;
    let b = v(gx, gy + 1.0) * (1.0 - sx) + v(gx + 1.0, gy + 1.0) * sx;
    a * (1.0 - sy) + b * sy
}

fn ground(sim: &Sim, relief: f32, base_cm: f32) -> Ground {
    let v = &sim.valley;
    let (nx, ny) = ((v.width_cm() as f32 / CELL_CM) as usize, (v.height_cm() as f32 / CELL_CM) as usize);
    let zf = |x: f32, y: f32| (ground_cm(v, x * CELL_CM, y * CELL_CM) - base_cm) * relief / CELL_CM;
    let mut z = vec![0; nx * ny];
    let mut top = vec![[0.0; 3]; nx * ny];
    // Sun from the upper left (screen), fairly high.
    let sun = { let s = [-0.55f32, 0.25, 0.8]; let n = (s[0] * s[0] + s[1] * s[1] + s[2] * s[2]).sqrt(); s.map(|c| c / n) };
    for y in 0..ny { for x in 0..nx {
        let (fx, fy) = (x as f32 + 0.5, y as f32 + 0.5);
        z[y * nx + x] = zf(fx, fy).round() as i32;
        // Habitat, with edges wobbled by noise (±1.6 m) so 8 m tiles don't show as squares.
        let jx = fx + (vnoise(fx, fy, 25.0, 1) - 0.5) * 32.0;
        let jy = fy + (vnoise(fx, fy, 25.0, 2) - 0.5) * 32.0;
        let (cx, cy) = ((jx * CELL_CM) as i32, (jy * CELL_CM) as i32);
        let t = v.tile_at(cx.clamp(0, v.width_cm() - 1), cy.clamp(0, v.height_cm() - 1));
        let r = (h(SEED, x as u64, y as u64, 0x6a55) % 1000) as f32 / 1000.0;
        let patch = vnoise(fx, fy, 6.0, 3);
        let c = match t.hab {
            Habitat::Water => { let c = [0x3a, 0x62, 0x78]; lin(c).map(|v| v * (0.92 + 0.12 * vnoise(fx, fy * 0.3, 3.0, 4))) }
            Habitat::Meadow => {
                // June meadow: greens, a few flowers.
                if r > 0.996 { lin([0xe8, 0xe0, 0x9a]) } else if r > 0.993 { lin([0xd8, 0x8a, 0xa8]) }
                else { let g = lin([0x5f, 0x8a, 0x36]); let d = lin([0x7c, 0x96, 0x3e]); [0, 1, 2].map(|k| (g[k] * (1.0 - patch) + d[k] * patch) * (0.92 + 0.12 * r)) }
            }
            Habitat::Open => lin([0x9a, 0x92, 0x52]).map(|c| c * (0.85 + 0.25 * r)),
            Habitat::Scrub => lin([0x4a, 0x6a, 0x2e]).map(|c| c * (0.75 + 0.4 * r)),
            Habitat::Wood => lin([0x2e, 0x4a, 0x24]).map(|c| c * (0.75 + 0.4 * r)),
        };
        // Light from the smooth slope.
        let (dzx, dzy) = ((zf(fx + 1.0, fy) - zf(fx - 1.0, fy)) / 2.0, (zf(fx, fy + 1.0) - zf(fx, fy - 1.0)) / 2.0);
        let n = { let n = [-dzx, -dzy, 1.0]; let l = (n[0] * n[0] + n[1] * n[1] + 1.0).sqrt(); n.map(|c| c / l) };
        let lit = (n[0] * sun[0] + n[1] * sun[1] + n[2] * sun[2]).max(0.0) / sun[2];
        top[y * nx + x] = c.map(|v| v * (0.35 + 0.65 * lit));
    }}
    Ground { nx, ny, z, top }
}

fn draw_ground(img: &mut Img, g: &Ground, cam: Cam) {
    let (w, hgt) = (img.w as f32, img.h as f32);
    for y in 0..g.ny { for x in 0..g.nx {
        let i = y * g.nx + x;
        let z = g.z[i] as f32;
        let (fx, fy) = (x as f32, y as f32);
        let (sx, sy) = cam.px([fx, fy, z]);
        if sx < -2.0 * cam.k || sx > w + 2.0 * cam.k || sy < -2.0 * cam.k || sy > hgt + 40.0 * cam.k { continue }
        let d = fx + fy + z;
        let c = g.top[i];
        let p = |a: f32, b: f32, c: f32| cam.px([a, b, c]);
        img.poly(&[p(fx, fy, z), p(fx + 1.0, fy, z), p(fx + 1.0, fy + 1.0, z), p(fx, fy + 1.0, z)], d, c);
        // Sides facing the camera (+x, +y) down to the neighbour's top.
        let below = |nx: usize, ny: usize| if nx < g.nx && ny < g.ny { g.z[ny * g.nx + nx] as f32 } else { z - 3.0 };
        let zx = below(x + 1, y);
        if zx < z { img.poly(&[p(fx + 1.0, fy, z), p(fx + 1.0, fy + 1.0, z), p(fx + 1.0, fy + 1.0, zx), p(fx + 1.0, fy, zx)], d, c.map(|v| v * 0.72)); }
        let zy = below(x, y + 1);
        if zy < z { img.poly(&[p(fx, fy + 1.0, z), p(fx + 1.0, fy + 1.0, z), p(fx + 1.0, fy + 1.0, zy), p(fx, fy + 1.0, zy)], d, c.map(|v| v * 0.58)); }
    }}
}

// ---------------------------------------------------------------- posing (a stand-in for WO28's)

/// Joints for a figure with none, from its hint, phase, size and facing: generic proportions per
/// plan (fv-draw has no per-species shape beyond size).
fn pose(f: &Figure, t_s: f32) -> Vec<[f32; 3]> {
    let l = f.size;
    let fw = [f.facing[0], f.facing[1]];
    let sd = [-fw[1], fw[0]];
    let th = f.phase as f32 / 256.0 * std::f32::consts::TAU;
    // Local (forward, left, up) to world; a dead body lies on its side.
    let dead = f.dead > 0;
    let w = |a: f32, b: f32, c: f32| -> [f32; 3] {
        let (b, c) = if dead { (c - 0.12 * l, 0.16 * l - b) } else { (b, c) };
        [f.at[0] + fw[0] * a + sd[0] * b, f.at[1] + fw[1] * a + sd[1] * b, f.at[2] + c]
    };
    let hint = if dead { Hint::Stand } else { f.hint };
    match f.plan {
        Plan::Quadruped => {
            let mut j = vec![[0.0; 3]; q::COUNT];
            let fast = matches!(hint, Hint::Run | Hint::Flee);
            let moving = matches!(hint, Hint::Walk | Hint::Run | Hint::Flee);
            let rest = hint == Hint::Rest;
            let leg = if rest { 0.16 * l } else { 0.55 * l };
            let bob = if fast { 0.06 * l * (2.0 * th).sin().abs() } else if moving { 0.015 * l * (2.0 * th).sin() } else { 0.0 };
            // Bounding: the back flexes, so shoulders and hips rise and fall in turn.
            let pitch = if fast { 0.05 * l * th.sin() } else { 0.0 };
            let (hip_a, sh_a) = (-0.36 * l, 0.30 * l);
            let hip = (hip_a, leg + bob - pitch);
            let sh = (sh_a, leg * 0.97 + bob + pitch);
            j[q::HIPS] = w(hip.0, 0.0, hip.1);
            j[q::SHOULDERS] = w(sh.0, 0.0, sh.1);
            j[q::MID] = w((hip.0 + sh.0) / 2.0, 0.0, (hip.1 + sh.1) / 2.0 + 0.02 * l);
            let (neck, head) = match hint {
                Hint::Graze => ((sh.0 + 0.20 * l, sh.1 - 0.12 * l), (sh.0 + 0.30 * l, 0.10 * l + 0.02 * l * (t_s * 5.0 + f.id as f32).sin().abs())),
                Hint::Alert => ((sh.0 + 0.06 * l, sh.1 + 0.30 * l), (sh.0 + 0.12 * l, sh.1 + 0.40 * l)),
                Hint::Run | Hint::Flee => ((sh.0 + 0.20 * l, sh.1 + 0.08 * l), (sh.0 + 0.34 * l, sh.1 + 0.10 * l)),
                Hint::Rest => ((sh.0 + 0.10 * l, sh.1 + 0.18 * l), (sh.0 + 0.18 * l, sh.1 + 0.22 * l)),
                _ => ((sh.0 + 0.12 * l, sh.1 + 0.20 * l), (sh.0 + 0.20 * l, sh.1 + 0.26 * l)),
            };
            j[q::NECK] = w(neck.0, 0.0, neck.1);
            j[q::HEAD] = w(head.0, 0.0, head.1);
            let down = if hint == Hint::Graze { -0.08 * l } else { -0.04 * l };
            j[q::SNOUT] = w(head.0 + 0.12 * l, 0.0, head.1 + down);
            let streams = if fast { 0.0 } else { 1.0 };
            j[q::TAIL_ROOT] = w(hip.0 - 0.06 * l, 0.0, hip.1 + 0.02 * l);
            j[q::TAIL_MID] = w(hip.0 - 0.18 * l, 0.0, hip.1 - 0.06 * l * streams);
            j[q::TAIL_TIP] = w(hip.0 - 0.30 * l, 0.0, hip.1 - 0.16 * l * streams + 0.03 * l * (1.0 - streams));
            // Gait: walk is a lateral sequence (BL, FL, BR, FR a quarter apart); running bounds
            // (front pair together, back pair together, half a cycle apart).
            let offs: [f32; 4] = if fast { [0.0, 0.08, 0.5, 0.58] } else { [0.25, 0.75, 0.0, 0.5] }; // FL FR BL BR
            let (stride, lift) = if fast { (0.42 * l, 0.16 * l) } else if moving { (0.20 * l, 0.06 * l) } else { (0.0, 0.0) };
            for (n, (legj, front, side)) in [(q::FL, true, 1.0f32), (q::FR, true, -1.0), (q::BL, false, 1.0), (q::BR, false, -1.0)].into_iter().enumerate() {
                let (ta, tz) = if front { sh } else { hip };
                let b = side * if front { 0.08 } else { 0.09 } * l;
                let ph = th + offs[n] * std::f32::consts::TAU;
                let (fa, fz) = if rest {
                    // Folded: forefeet stretched ahead, hind feet tucked under.
                    if front { (ta + 0.22 * l, 0.02 * l) } else { (ta + 0.10 * l, 0.02 * l) }
                } else if hint == Hint::Graze && front { (ta + 0.04 * l, 0.0) } else {
                    (ta + stride * ph.sin(), lift * ph.cos().max(0.0))
                };
                let lerp = |s: f32| (ta + (fa - ta) * s, tz + (fz - tz) * s);
                let (k, hk) = (lerp(0.42), lerp(0.78));
                // Elbows sit back a little, stifles forward and hocks back.
                let (ka, ha) = if rest { if front { (0.0, 0.0) } else { (0.14 * l, -0.06 * l) } } else if front { (-0.02 * l, 0.02 * l) } else { (0.07 * l, -0.08 * l) };
                let kz = if rest { 0.06 * l } else { k.1 };
                j[legj[0]] = w(ta, b, tz);
                j[legj[1]] = w(k.0 + ka, b * 1.1, kz);
                j[legj[2]] = w(hk.0 + ha, b * 1.1, if rest { 0.03 * l } else { hk.1 });
                j[legj[3]] = w(fa, b * 1.1, fz);
            }
            j
        }
        Plan::Bird => {
            let mut j = vec![[0.0; 3]; bird::COUNT];
            let fly = matches!(hint, Hint::Fly | Hint::Glide);
            // In the air: about 1.5 m up, rising and falling with the wingbeat (great tits fly in
            // bounds). `at` is the ground under it, so the height is the renderer's to choose.
            let hgt = if fly { 15.0 + 2.0 * (th * 0.25).sin() } else if hint == Hint::Rest { 0.18 * l } else { 0.32 * l + if hint == Hint::Walk { 0.25 * l * (2.0 * th).sin().abs() } else { 0.0 } };
            j[bird::BODY] = w(0.0, 0.0, hgt);
            let (hd, hz) = match hint { Hint::Graze => (0.36 * l, -0.18 * l), Hint::Alert => (0.26 * l, 0.30 * l), _ => (0.32 * l, 0.18 * l) };
            j[bird::NECK] = w(0.2 * l, 0.0, hgt + hz * 0.5);
            j[bird::HEAD] = w(hd, 0.0, hgt + hz);
            j[bird::BEAK] = w(hd + 0.12 * l, 0.0, hgt + hz - 0.02 * l);
            j[bird::TAIL] = w(-0.5 * l, 0.0, hgt + if fly { 0.0 } else { 0.08 * l });
            for (wing, side) in [(bird::L_WING, 1.0f32), (bird::R_WING, -1.0)] {
                let s0 = (0.05 * l, side * 0.12 * l, hgt + 0.06 * l);
                j[wing[0]] = w(s0.0, s0.1, s0.2);
                if fly {
                    let flap = if hint == Hint::Glide { 0.0 } else { th.sin() };
                    j[wing[1]] = w(0.0, side * 0.45 * l, hgt + 0.3 * l * flap);
                    j[wing[2]] = w(-0.1 * l, side * 0.8 * l, hgt + 0.55 * l * flap);
                } else {
                    j[wing[1]] = w(-0.15 * l, side * 0.13 * l, hgt + 0.04 * l);
                    j[wing[2]] = w(-0.42 * l, side * 0.08 * l, hgt + 0.04 * l);
                }
            }
            for (legj, side) in [(bird::L_LEG, 1.0f32), (bird::R_LEG, -1.0)] {
                if fly { j[legj[0]] = w(0.0, side * 0.05 * l, hgt - 0.1 * l); j[legj[1]] = w(-0.1 * l, side * 0.05 * l, hgt - 0.14 * l); }
                else { j[legj[0]] = w(0.02 * l, side * 0.06 * l, hgt * 0.5); j[legj[1]] = w(0.04 * l, side * 0.06 * l, 0.0); }
            }
            j
        }
        _ => vec![f.at; f.plan.joints()],
    }
}

fn part_index(p: Part) -> usize { match p { Part::Skin => 0, Part::Cloth => 1, Part::Hair => 2, Part::Fur => 3, Part::Feather => 4, Part::Scale => 5, Part::Horn => 6 } }

fn draw_figure(img: &mut Img, cam: Cam, f: &Figure, t_s: f32) {
    let joints = if f.joints.is_empty() { pose(f, t_s) } else { f.joints.clone() };
    let pale = f.dead as f32 / 255.0;
    for &(a, b, ra, rb, part) in f.plan.bones() {
        let mut c = lin(f.colours[part_index(part)]);
        if f.dead > 0 {
            // Pallor: toward a dull grey-brown, darker, as it ages.
            let g = (c[0] + c[1] + c[2]) / 3.0;
            c = c.map(|v| (v * (0.75 - 0.4 * pale) + g * (0.25 + 0.4 * pale)) * (0.8 - 0.3 * pale));
        }
        let (pa, pb) = (joints[a], joints[b]);
        let (sa, sb) = (cam.px(pa), cam.px(pb));
        let len = ((sb.0 - sa.0).powi(2) + (sb.1 - sa.1).powi(2)).sqrt();
        let n = (len / 0.5).ceil().max(1.0) as usize;
        for s in 0..=n {
            let u = s as f32 / n as f32;
            let p = [0, 1, 2].map(|k| pa[k] + (pb[k] - pa[k]) * u);
            let (x, y) = cam.px(p);
            let r = (ra + (rb - ra) * u) * f.size * cam.k;
            img.disc(x, y, r, p[0] + p[1] + p[2] + 0.5, c);
        }
    }
}

/// A soft shadow on the ground under a figure (a flat ellipse along its facing).
fn draw_shadow(img: &mut Img, cam: Cam, f: &Figure) {
    let (len, wid) = match f.plan { Plan::Bird => (0.45 * f.size, 0.3 * f.size), _ => (0.55 * f.size, 0.2 * f.size) };
    let (cx, cy) = cam.px(f.at);
    let r = (len.max(wid) * cam.k * 1.2).max(1.5);
    for y in ((cy - r).floor() as i32)..=((cy + r).ceil() as i32) {
        for x in ((cx - r).floor() as i32)..=((cx + r).ceil() as i32) {
            if x < 0 || y < 0 || x as usize >= img.w || y as usize >= img.h { continue }
            // Back to the ground plane at the figure's height.
            let (u, v) = ((x as f32 + 0.5 - cam.ox) / cam.k, (y as f32 + 0.5 - cam.oy + cam.k * f.at[2]) / cam.k * 2.0);
            let (wx, wy) = ((u + v) / 2.0 - f.at[0], (v - u) / 2.0 - f.at[1]);
            let a = wx * f.facing[0] + wy * f.facing[1];
            let b = -wx * f.facing[1] + wy * f.facing[0];
            let q = (a / len).powi(2) + (b / wid).powi(2);
            if q > 1.0 { continue }
            let i = y as usize * img.w + x as usize;
            if img.fig[i] { continue }
            img.rgb[i] = img.rgb[i].map(|c| c * (0.55 + 0.45 * q));
        }
    }
}

fn draw_scene(img: &mut Img, g: &Ground, cam: Cam, figs: &[Figure], t_s: f32) {
    draw_ground(img, g, cam);
    for f in figs { draw_shadow(img, cam, f) }
    for f in figs { draw_figure(img, cam, f, t_s) }
    img.outline();
}

// ---------------------------------------------------------------- the run

fn main() {
    let a = args();
    let mut sim = Sim::new(SEED, TILES.0, TILES.1);
    // 09:00 on 21 June (day 172): summer coats, young about.
    sim.tick = EPOCH + 172 * DAY + 9 * DAY / 24;
    let start = sim.tick;
    let place = |sim: &mut Sim, sp: u8, female: bool, age: u32, x: i32, y: i32| sim.place(sp, female, age, x, y);
    // Left bank (x < 32 m), close together. The stream is tiles 4–6.
    let doe = place(&mut sim, ROE_I, true, 1_500, 1_300, 1_600);
    place(&mut sim, ROE_I, true, 30, 1_500, 1_800);          // her fawn, a month old
    place(&mut sim, ROE_I, false, 2_000, 900, 2_700);
    let old = place(&mut sim, ROE_I, false, 4_000, 2_000, 700);
    for (x, y, age) in [(2_400, 1_000, 600), (2_700, 1_900, 400), (1_900, 3_200, 500), (2_500, 1_150, 14), (2_600, 1_050, 14)] {
        place(&mut sim, HARE_I, x % 2 == 0, age, x, y);
    }
    let fox = place(&mut sim, FOX_I, true, 900, 700, 3_500);
    place(&mut sim, FOX_I, false, 80, 1_000, 3_650);           // cubs
    place(&mut sim, FOX_I, true, 80, 850, 3_750);
    for (x, y) in [(2_900, 2_600), (3_050, 2_750), (2_950, 3_000), (2_750, 3_300)] { place(&mut sim, TIT_I, true, 500, x, y); }
    // One on the far bank.
    place(&mut sim, ROE_I, true, 1_200, 6_000, 2_200);
    sim.close_books();
    let mut brain = Demo { g: Grazer, plain: a.plain, start, fox, hare: None };
    // A carcass: the old buck dies where he stands (books exact: his body becomes the carcass).
    sim.kill(old, Cause::Age, &mut brain);

    // Ground and cameras.
    let base = sim.valley.tiles.iter().map(|t| t.z).min().unwrap() as f32;
    let g = ground(&sim, a.relief, base);
    let zmax = *g.z.iter().max().unwrap() as f32;
    let (nx, ny) = (g.nx as f32, g.ny as f32);
    let margin = 16.0;
    let (mw, mh) = (((K_MAIN * (nx + ny) + 2.0 * margin) as usize).next_multiple_of(2), ((K_MAIN * (nx + ny) / 2.0 + K_MAIN * zmax + 2.0 * margin + 8.0) as usize).next_multiple_of(2));
    let main_cam = Cam { k: K_MAIN, ox: K_MAIN * ny + margin, oy: K_MAIN * zmax + margin + 8.0 };
    let (vw, vh) = (mw, mh);
    let scaled = |f: &Figure| { let mut f = f.clone(); f.at[2] = (f.at[2] * CELL_CM - base) * a.relief / CELL_CM; f };
    let snapshot = |sim: &Sim, prev: &[Figure]| { let mut v = draw::figures(sim); draw::carry_facing(sim, prev, &mut v); v.iter().map(scaled).collect::<Vec<_>>() };
    let mut cur = snapshot(&sim, &[]);

    std::fs::create_dir_all(std::path::Path::new(&a.out).parent().unwrap()).unwrap();
    let mut ff = Command::new("ffmpeg")
        .args(["-y", "-loglevel", "error", "-f", "rawvideo", "-pix_fmt", "rgb24", "-s", &format!("{vw}x{vh}"), "-r", &a.fps.to_string(), "-i", "-",
               "-c:v", "libx264", "-pix_fmt", "yuv420p", "-crf", "18", "-preset", "veryfast", &a.out])
        .stdin(Stdio::piped()).spawn().expect("start ffmpeg");
    let frames = a.seconds * a.fps;
    let ticks = frames.div_ceil(a.fpt);
    println!("{} animals, {} carcasses; {ticks} ticks of {TICK_S} s, {frames} frames ({vw}×{vh}) → {}", sim.animals.len(), sim.valley.carcasses.len(), a.out);
    let mut follow: [Option<[f32; 3]>; 2] = [None, None];
    // Gait phase for drawing, from distance moved (the tick's u16 phase is sampled every 15 s, far
    // too seldom for a stride of a metre or two, so it can't be blended).
    let mut walked: HashMap<u64, f32> = HashMap::new();
    let mut frame = 0;
    let mut hints: HashMap<String, u32> = HashMap::new();
    'run: for _ in 0..ticks {
        sim.step(&mut brain);
        assert_eq!(sim.mass_gap(), 0);
        let next = snapshot(&sim, &cur);
        for f in &next { *hints.entry(format!("{:?} {:?}", f.plan, f.hint)).or_default() += 1; }
        for j in 0..a.fpt {
            if frame >= frames { break 'run }
            let t = j as f32 / a.fpt as f32;
            let t_s = frame as f32 / a.fps as f32;
            let mut figs: Vec<Figure> = Vec::new();
            for n in &next {
                let Some(p) = cur.iter().find(|p| p.id == n.id) else { if t > 0.5 { figs.push(n.clone()) } continue };
                let mut f = p.lerp(n, t);
                f.hint = n.hint;
                let ft = (t * 3.0).min(1.0);
                let fc = [0, 1].map(|k| p.facing[k] + (n.facing[k] - p.facing[k]) * ft);
                let l = fc[0].hypot(fc[1]).max(1e-6);
                f.facing = if l > 0.05 { [fc[0] / l, fc[1] / l] } else { n.facing };
                // Phase from distance (cells) over a stride of about the body's length (half that
                // per cycle while bounding, as a bound covers more ground per leg cycle).
                let step = ((n.at[0] - p.at[0]).hypot(n.at[1] - p.at[1])) / a.fpt as f32;
                let d = walked.entry(f.id).or_default();
                *d += step;
                let stride = f.size * if matches!(f.hint, Hint::Run | Hint::Flee) { 1.6 } else if f.plan == Plan::Bird { 4.0 } else { 0.9 };
                f.phase = if f.hint == Hint::Fly { (t_s * 18.0 * 256.0) as u32 as u8 } else { (*d / stride.max(0.1) * 256.0) as u32 as u8 };
                figs.push(f);
            }
            // Far first doesn't matter (depth-tested), but the outline wants all drawn first.
            let mut img = Img::new(vw, vh, lin([0x9c, 0xb8, 0xc4]));
            draw_scene(&mut img, &g, main_cam, &figs, t_s);
            // Close-ups: the doe in the top right corner, the vixen in the bottom left.
            let (iw, ih, k) = INSET;
            for (n, (id, x0, y0)) in [(doe, vw - iw - 6, 6), (fox, 6, vh - ih - 6)].into_iter().enumerate() {
                let Some(f) = figs.iter().find(|f| f.id == id as u64) else { continue };
                let c = follow[n].get_or_insert(f.at);
                for j in 0..3 { c[j] += (f.at[j] - c[j]) * 0.6 }
                let cam = Cam { k, ox: iw as f32 / 2.0 - k * (c[0] - c[1]), oy: ih as f32 / 2.0 - k * (c[0] + c[1]) / 2.0 + k * c[2] };
                let mut inset = Img::new(iw, ih, lin([0x9c, 0xb8, 0xc4]));
                draw_scene(&mut inset, &g, cam, &figs, t_s);
                let mut border = Img::new(iw + 4, ih + 4, lin([0x1b, 0x15, 0x20]));
                border.blit(&inset, 2, 2);
                img.blit(&border, x0 - 2, y0 - 2);
            }
            ff.stdin.as_mut().unwrap().write_all(&img.bytes()).expect("write to ffmpeg");
            frame += 1;
        }
        cur = next;
    }
    drop(ff.stdin.take());
    ff.wait().expect("ffmpeg");
    let mut hv: Vec<_> = hints.into_iter().collect();
    hv.sort();
    println!("figure-ticks by hint: {hv:?}");
    println!("kills {:?}, carcasses {}; books: mass gap {}, energy gap {}; {} frames written to {}", sim.stats.kills, sim.valley.carcasses.len(), sim.mass_gap(), sim.energy_gap(), frame, a.out);
}

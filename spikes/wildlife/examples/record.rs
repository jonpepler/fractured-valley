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
//! sun, each figure posed from its hint, phase, size, shape and facing (a stand-in for the
//! renderer's own posing, using `fv_draw::Plan::bones` radii and part colours as given, with ears,
//! antlers and `marks` drawn as patches over the bones), with a blob shadow and a dark outline.
//! A bird in flight is drawn at its `at` (above the ground), its shadow on the ground below. Close-ups in the empty corners follow the roe doe (top right) and
//! the vixen (bottom left) at 7 px per cell.
//!
//! `--relief F` scales the tiles' heights (relative to the lowest tile): `Tile::z` spans
//! kilometres (noise 0..1000 × 1500 cm), so the default 0.002 turns ~22 m per tile into ~4 cm (the
//! valley still rises a few metres across).
//! The figures' `at.z` is scaled the same way, so feet stay on the ground.
//!
//! **`--minds FILE`: real behaviour.** Loads a run saved by `save::save_run` (a valley of animals
//! each driven by its own mind, `brain::MindBrain`, e.g. from `examples/minds_warm.rs`), steps it
//! with the minds to tick `--at T`, and films `--seconds` of it with the camera centred on the
//! animal `--follow ID` (no Grazer, no demo layer: every intent is the animal's mind's). The view
//! is `--size WxH` at `--k` pixels per cell, dimmed by the time of day; a yellow marker is over
//! the followed animal and a red one over the animal it is chasing or fleeing from. Text per tick
//! (burnt in with ffmpeg's `ass` filter): game date and time, the followed animal's species, id,
//! sex, age and intent, its mind's last `why` and how long ago it thought, the same for the other
//! animal of a chase, and the command. `--fit`: while the followed animal is in a chase, the
//! camera centres between the two and zooms out (to 0.6 px per cell at most) to keep both in view.
//! Written to
//! `…/videos/wildlife/wildlife-record_minds_<--scene>.mp4` unless `--out`.
//!
//!   cargo run --release --example record -- --minds RUN.bin --at T --follow ID --scene NAME
//!       [--seconds N] [--fps N] [--frames-per-tick N] [--k PX] [--size WxH] [--title TEXT] [--fit]

use fv_draw::{bird, quadruped as q, Figure, Hint, Mark, Part, Plan};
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

struct Args {
    out: String, seconds: u32, fps: u32, fpt: u32, relief: f32, plain: bool,
    // --minds mode
    minds: Option<String>, at: u32, follow: u32, scene: String, k: f32, size: (usize, usize), title: String, out_set: bool, cmd: String, fit: bool,
}

fn args() -> Args {
    let mut a = Args { out: "/home/user/fractured-valley-store/videos/wildlife/wildlife-record_meadow_day_cpu_grazer-chase.mp4".into(), seconds: 12, fps: 10, fpt: 6, relief: 0.002, plain: false,
        minds: None, at: 0, follow: u32::MAX, scene: "scene".into(), k: 4.0, size: (960, 540), title: String::new(), out_set: false, cmd: String::new(), fit: false };
    let raw: Vec<String> = std::env::args().skip(1).collect();
    a.cmd = format!("cargo run --release --example record -- {}", raw.iter().map(|s| if s.contains(' ') { format!("'{s}'") } else { s.clone() }).collect::<Vec<_>>().join(" "));
    let mut i = 0;
    while i < raw.len() {
        let v = raw.get(i + 1).cloned().unwrap_or_default();
        match raw[i].as_str() {
            "--out" => { a.out = v; a.out_set = true }
            "--minds" => a.minds = Some(v),
            "--at" => a.at = v.parse().expect("--at TICK"),
            "--follow" => a.follow = v.parse().expect("--follow ID"),
            "--scene" => a.scene = v,
            "--k" => a.k = v.parse().expect("--k PX"),
            "--size" => { let (w, h) = v.split_once('x').expect("--size WxH"); a.size = (w.parse().unwrap(), h.parse().unwrap()) }
            "--title" => a.title = v,
            "--fit" => { a.fit = true; i += 1; continue }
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
                if a.id == hare { return Intent::Flee { from_x: f.x, from_y: f.y, far: i32::MAX } }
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
/// A window of it: cells `x0..x0 + nx`, `y0..y0 + ny` (the whole valley in the default mode).
struct Ground { x0: usize, y0: usize, nx: usize, ny: usize, z: Vec<i32>, top: Vec<[f32; 3]> }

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
    ground_window(sim, relief, base_cm, 0, 0, nx, ny)
}

/// The ground of cells `x0..x0 + nx`, `y0..y0 + ny` (clipped to the valley).
fn ground_window(sim: &Sim, relief: f32, base_cm: f32, x0: usize, y0: usize, nx: usize, ny: usize) -> Ground {
    let v = &sim.valley;
    let (vx, vy) = ((v.width_cm() as f32 / CELL_CM) as usize, (v.height_cm() as f32 / CELL_CM) as usize);
    let (x0, y0) = (x0.min(vx - 1), y0.min(vy - 1));
    let (nx, ny) = (nx.min(vx - x0), ny.min(vy - y0));
    let zf = |x: f32, y: f32| (ground_cm(v, x * CELL_CM, y * CELL_CM) - base_cm) * relief / CELL_CM;
    let mut z = vec![0; nx * ny];
    let mut top = vec![[0.0; 3]; nx * ny];
    // Sun from the upper left (screen), fairly high.
    let sun = { let s = [-0.55f32, 0.25, 0.8]; let n = (s[0] * s[0] + s[1] * s[1] + s[2] * s[2]).sqrt(); s.map(|c| c / n) };
    for y in 0..ny { for x in 0..nx {
        let (fx, fy) = ((x0 + x) as f32 + 0.5, (y0 + y) as f32 + 0.5);
        z[y * nx + x] = zf(fx, fy).round() as i32;
        // Habitat, with edges wobbled by noise (±1.6 m) so 8 m tiles don't show as squares.
        let jx = fx + (vnoise(fx, fy, 25.0, 1) - 0.5) * 32.0;
        let jy = fy + (vnoise(fx, fy, 25.0, 2) - 0.5) * 32.0;
        let (cx, cy) = ((jx * CELL_CM) as i32, (jy * CELL_CM) as i32);
        let t = v.tile_at(cx.clamp(0, v.width_cm() - 1), cy.clamp(0, v.height_cm() - 1));
        let r = (h(SEED, (x0 + x) as u64, (y0 + y) as u64, 0x6a55) % 1000) as f32 / 1000.0;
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
    Ground { x0, y0, nx, ny, z, top }
}

fn draw_ground(img: &mut Img, g: &Ground, cam: Cam) {
    let (w, hgt) = (img.w as f32, img.h as f32);
    for y in 0..g.ny { for x in 0..g.nx {
        let i = y * g.nx + x;
        let z = g.z[i] as f32;
        let (fx, fy) = ((g.x0 + x) as f32, (g.y0 + y) as f32);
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

/// Joints for a figure with none, from its hint, phase, size, shape and facing. The usual
/// proportions (shape 100) are the plan's: a quadruped stands 0.55 of its length at the shoulder,
/// with a tail 0.3 and a neck 0.2 of it (see `fv_wildlife::draw::shape`).
fn pose(f: &Figure, t_s: f32) -> Vec<[f32; 3]> {
    let l = f.size;
    let fw = [f.facing[0], f.facing[1]];
    let sd = [-fw[1], fw[0]];
    let th = f.phase as f32 / 256.0 * std::f32::consts::TAU;
    let s = |v: u8| v as f32 / 100.0;
    let (legs, neck, tail) = (s(f.shape.legs), s(f.shape.neck), s(f.shape.tail));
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
            let moving = matches!(hint, Hint::Walk | Hint::Run | Hint::Flee | Hint::Hop);
            let sleep = hint == Hint::Sleep;
            let rest = hint == Hint::Rest || sleep;
            let leg = if rest { 0.16 * l } else { 0.55 * l * legs };
            let bob = if fast { 0.06 * l * (2.0 * th).sin().abs() } else if moving { 0.015 * l * (2.0 * th).sin() } else { 0.0 };
            // Bounding: the back flexes, so shoulders and hips rise and fall in turn.
            let pitch = if fast { 0.05 * l * th.sin() } else { 0.0 };
            let (hip_a, sh_a) = (-0.36 * l, 0.30 * l);
            let hip = (hip_a, leg + bob - pitch);
            let sh = (sh_a, leg * 0.97 + bob + pitch);
            j[q::HIPS] = w(hip.0, 0.0, hip.1);
            j[q::SHOULDERS] = w(sh.0, 0.0, sh.1);
            j[q::MID] = w((hip.0 + sh.0) / 2.0, 0.0, (hip.1 + sh.1) / 2.0 + 0.02 * l);
            let low = matches!(hint, Hint::Graze | Hint::Eat);
            let nod = 0.02 * l * (t_s * 5.0 + f.id as f32).sin().abs();
            // Neck and head as offsets from the shoulders (scaled by the neck's length), except a
            // grazing head, which is at the ground.
            let (nk, hd, hz_abs) = match hint {
                Hint::Graze | Hint::Eat => ((0.20, -0.12), (0.30, 0.0), Some(0.10 * l + nod)),
                Hint::Alert => ((0.06, 0.30), (0.12, 0.40), None),
                Hint::Run | Hint::Flee => ((0.20, 0.08), (0.34, 0.10), None),
                Hint::Rest => ((0.10, 0.18), (0.18, 0.22), None),
                _ => ((0.12, 0.20), (0.20, 0.26), None),
            };
            let mut side = (0.0, 0.0);
            let (neck_p, head_p) = if sleep {
                // Curled: head turned back along the flank, chin near the ground.
                side = (0.10 * l, 0.16 * l);
                ((sh.0 - 0.02 * l, 0.14 * l), (sh.0 - 0.16 * l, 0.10 * l))
            } else {
                let n = (sh.0 + nk.0 * l * neck, sh.1 + nk.1 * l * neck);
                (n, (sh.0 + hd.0 * l * neck.max(0.8), hz_abs.unwrap_or(sh.1 + hd.1 * l * neck)))
            };
            j[q::NECK] = w(neck_p.0, side.0, neck_p.1);
            j[q::HEAD] = w(head_p.0, side.1, head_p.1);
            j[q::SNOUT] = if sleep { w(head_p.0 - 0.12 * l, side.1 + 0.03 * l, 0.06 * l) } else {
                w(head_p.0 + 0.12 * l, 0.0, head_p.1 + if low { -0.08 * l } else { -0.04 * l })
            };
            let streams = if fast { 0.0 } else { 1.0 };
            j[q::TAIL_ROOT] = w(hip.0 - 0.06 * l, 0.0, hip.1 + 0.02 * l);
            if sleep {
                // Wrapped round the body (a fox's brush over its nose).
                j[q::TAIL_MID] = w(hip.0 - 0.06 * l - 0.10 * l * tail, 0.10 * l * tail, 0.07 * l);
                j[q::TAIL_TIP] = w(hip.0 + 0.10 * l * tail, 0.18 * l * tail, 0.05 * l);
            } else {
                j[q::TAIL_MID] = w(hip.0 - 0.06 * l - 0.12 * l * tail, 0.0, hip.1 - 0.06 * l * streams * tail);
                j[q::TAIL_TIP] = w(hip.0 - 0.06 * l - 0.24 * l * tail, 0.0, hip.1 + (-0.16 * streams + 0.03 * (1.0 - streams)) * l * tail);
            }
            // Gait: walk is a lateral sequence (BL, FL, BR, FR a quarter apart); running bounds
            // (front pair together, back pair together, half a cycle apart).
            let offs: [f32; 4] = if fast { [0.0, 0.08, 0.5, 0.58] } else { [0.25, 0.75, 0.0, 0.5] }; // FL FR BL BR
            let (stride, lift) = if fast { (0.42 * l, 0.16 * l) } else if moving { (0.20 * l * legs, 0.06 * l * legs) } else { (0.0, 0.0) };
            for (n, (legj, front, side)) in [(q::FL, true, 1.0f32), (q::FR, true, -1.0), (q::BL, false, 1.0), (q::BR, false, -1.0)].into_iter().enumerate() {
                let (ta, tz) = if front { sh } else { hip };
                let b = side * if front { 0.08 } else { 0.09 } * l;
                let ph = th + offs[n] * std::f32::consts::TAU;
                let (fa, fz) = if rest {
                    // Folded: forefeet stretched ahead (tucked when asleep), hind feet under.
                    if front { (ta + if sleep { 0.08 } else { 0.22 } * l, 0.02 * l) } else { (ta + 0.10 * l, 0.02 * l) }
                } else if low && front { (ta + 0.04 * l, 0.0) } else {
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
            let fly = matches!(hint, Hint::Fly | Hint::Glide | Hint::Bound);
            let down = matches!(hint, Hint::Rest | Hint::Sleep);
            let stand = 0.32 * l * legs;
            // In the air `at` is the bird itself (the producer sets its height).
            let hgt = if fly { 0.0 } else if down { 0.18 * l } else {
                stand + if matches!(hint, Hint::Walk | Hint::Hop) { 0.25 * l * (2.0 * th).sin().abs() } else { 0.0 }
            };
            j[bird::BODY] = w(0.0, 0.0, hgt);
            let (hd, hz) = match hint {
                Hint::Graze | Hint::Eat => (0.36 * l, -0.18 * l),
                Hint::Alert => (0.26 * l, 0.30 * l),
                // Asleep: head sunk into the shoulders.
                Hint::Sleep => (0.12 * l, 0.12 * l),
                _ => (0.32 * l * neck.max(0.7), 0.18 * l),
            };
            j[bird::NECK] = w(0.2 * l * neck.max(0.6), 0.0, hgt + hz * 0.5);
            j[bird::HEAD] = w(hd, 0.0, hgt + hz);
            j[bird::BEAK] = w(hd + 0.12 * l, 0.0, hgt + hz - 0.02 * l);
            j[bird::TAIL] = w(-0.5 * l * tail, 0.0, hgt + if fly { 0.0 } else { 0.08 * l });
            for (wing, side) in [(bird::L_WING, 1.0f32), (bird::R_WING, -1.0)] {
                let s0 = (0.05 * l, side * 0.12 * l, hgt + 0.06 * l);
                j[wing[0]] = w(s0.0, s0.1, s0.2);
                if fly && hint != Hint::Bound {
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

/// A colour as drawn on this figure: toward a dull grey-brown, darker, as a dead body ages.
fn tint(f: &Figure, c: [u8; 3]) -> [f32; 3] {
    let c = lin(c);
    if f.dead == 0 { return c }
    let pale = f.dead as f32 / 255.0;
    let g = (c[0] + c[1] + c[2]) / 3.0;
    c.map(|v| (v * (0.75 - 0.4 * pale) + g * (0.25 + 0.4 * pale)) * (0.8 - 0.3 * pale))
}

fn mix3(a: [f32; 3], b: [f32; 3], u: f32) -> [f32; 3] { [0, 1, 2].map(|k| a[k] + (b[k] - a[k]) * u) }
fn add3(a: [f32; 3], b: [f32; 3], s: f32) -> [f32; 3] { [0, 1, 2].map(|k| a[k] + b[k] * s) }
fn unit3(a: [f32; 3], b: [f32; 3]) -> [f32; 3] { let d = [0, 1, 2].map(|k| b[k] - a[k]); let n = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt().max(1e-6); d.map(|v| v / n) }

/// A tube of discs from `pa` (radius `ra`, cells) to `pb` (`rb`), `bias` cells nearer than its
/// surface (so a patch sits on the bone it marks).
fn tube(img: &mut Img, cam: Cam, pa: [f32; 3], pb: [f32; 3], ra: f32, rb: f32, c: [f32; 3], bias: f32) {
    let (sa, sb) = (cam.px(pa), cam.px(pb));
    let len = ((sb.0 - sa.0).powi(2) + (sb.1 - sa.1).powi(2)).sqrt();
    let n = (len / 0.5).ceil().max(1.0) as usize;
    for s in 0..=n {
        let u = s as f32 / n as f32;
        let p = mix3(pa, pb, u);
        let (x, y) = cam.px(p);
        img.disc(x, y, (ra + (rb - ra) * u) * cam.k, p[0] + p[1] + p[2] + 0.5 + bias, c);
    }
}

fn draw_figure(img: &mut Img, cam: Cam, f: &Figure, t_s: f32) {
    let joints = if f.joints.is_empty() { pose(f, t_s) } else { f.joints.clone() };
    let l = f.size;
    let s = |v: u8| v as f32 / 100.0;
    let (girth, tail) = (s(f.shape.girth), s(f.shape.tail));
    // A bushy tail is drawn much thicker; a short one (a roe's) as a stub.
    let tail_r = if f.shape.bushy_tail { 2.4 } else { tail.clamp(0.5, 1.0) };
    let bone_r = |a: usize, b: usize| -> f32 {
        match f.plan {
            Plan::Quadruped if [q::TAIL_ROOT, q::TAIL_MID].contains(&a) => tail_r,
            Plan::Quadruped if [(q::HIPS, q::MID), (q::MID, q::SHOULDERS)].contains(&(a, b)) => girth,
            Plan::Bird if (a, b) == (bird::BODY, bird::BODY) => girth,
            _ => 1.0,
        }
    };
    for &(a, b, ra, rb, part) in f.plan.bones() {
        let k = bone_r(a, b) * l;
        tube(img, cam, joints[a], joints[b], ra * k, rb * k, tint(f, f.colours[part_index(part)]), 0.0);
    }
    let fur = tint(f, f.colours[part_index(Part::Fur)]);
    let mark = |m: Mark| f.marks.iter().find(|x| x.0 == m).map(|x| tint(f, x.1));
    // A patch sits a little nearer than the bone under it; the small ones nearer still.
    let bias = 0.10 * l;
    let up = [0.0, 0.0, 1.0];
    match f.plan {
        Plan::Quadruped => {
            let (hips, sh, head) = (joints[q::HIPS], joints[q::SHOULDERS], joints[q::HEAD]);
            let back = unit3(sh, hips);
            let fwd = unit3(head, joints[q::SNOUT]);
            let asleep = f.hint == Hint::Sleep || f.dead > 0;
            // Ears: two cones from the top of the head, laid back when running or asleep (fv-draw
            // has no ear joints, so they're drawn here). A Head mark colours their tips: fv-draw
            // has no ear-tip mark, and the hare's black tips are the only head marking here.
            let ear = 0.08 * l * s(f.shape.ears);
            if ear > 0.0 {
                let laid = asleep || matches!(f.hint, Hint::Run | Hint::Flee | Hint::Rest);
                let sd = { let s = [-fwd[1], fwd[0], 0.0]; let n = s[0].hypot(s[1]).max(1e-6); s.map(|v| v / n) };
                for side in [1.0f32, -1.0] {
                    // "Up" for the head: square to the snout, so a grazing head's ears lie back
                    // along the neck instead of standing straight up into it.
                    let hu = { let d = fwd[2]; let v = [-fwd[0] * d, -fwd[1] * d, 1.0 - fwd[2] * d]; let n = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt().max(1e-6); v.map(|x| x / n) };
                    let base = add3(add3(head, hu, 0.06 * l), sd, side * 0.035 * l);
                    let dir = if laid { add3(add3(hu, fwd, -1.0), sd, side * 0.15) } else { add3(add3(hu, fwd, -0.4), sd, side * 0.4) };
                    let dn = { let n = (dir[0] * dir[0] + dir[1] * dir[1] + dir[2] * dir[2]).sqrt(); dir.map(|v| v / n) };
                    let tip = add3(base, dn, ear);
                    let (r0, r1) = (0.022 * l * s(f.shape.ears).sqrt().min(1.3), 0.008 * l);
                    tube(img, cam, base, tip, r0, r1, fur, 0.0);
                    if let Some(c) = mark(Mark::Head) { tube(img, cam, add3(base, dn, ear * 0.72), tip, r0 * 0.55, r1 * 1.1, c, 0.02 * l) }
                }
            }
            // Antlers: two beams up and a little out, each with a tine forward (a roe's three
            // points), 0.2 of the body length at 100.
            let ant = 0.2 * l * s(f.shape.antlers);
            if ant > 0.0 {
                let c = tint(f, [0x7a, 0x66, 0x4c]);
                let sd = [-fwd[1], fwd[0], 0.0];
                for side in [1.0f32, -1.0] {
                    let base = add3(add3(head, up, 0.07 * l), sd, side * 0.02 * l);
                    let top = add3(add3(add3(base, up, ant), sd, side * 0.15 * ant), fwd, -0.1 * ant);
                    tube(img, cam, base, top, 0.012 * l, 0.006 * l, c, 0.0);
                    let mid = mix3(base, top, 0.55);
                    tube(img, cam, mid, add3(add3(mid, fwd, 0.3 * ant), up, 0.1 * ant), 0.008 * l, 0.005 * l, c, 0.0);
                }
            }
            for &(m, _) in &f.marks {
                let c = mark(m).unwrap();
                match m {
                    Mark::Rump => { let p = add3(add3(hips, back, 0.11 * l * girth), up, -0.01 * l); tube(img, cam, p, p, 0.10 * l * girth, 0.10 * l * girth, c, bias) }
                    Mark::Belly => {
                        let (a, b) = (add3(mix3(hips, sh, 0.15), up, -0.09 * l * girth), add3(mix3(hips, sh, 0.85), up, -0.09 * l * girth));
                        tube(img, cam, a, b, 0.09 * l * girth, 0.09 * l * girth, c, bias)
                    }
                    Mark::Back => tube(img, cam, add3(hips, up, 0.08 * l), add3(sh, up, 0.08 * l), 0.1 * l, 0.1 * l, c, bias),
                    Mark::Breast => { let p = add3(add3(sh, fwd, 0.08 * l), up, -0.06 * l); tube(img, cam, p, p, 0.09 * l, 0.09 * l, c, bias) }
                    Mark::Throat => {
                        let (a, b) = (add3(mix3(sh, joints[q::NECK], 0.2), up, -0.04 * l), add3(joints[q::HEAD], up, -0.035 * l));
                        tube(img, cam, a, b, 0.055 * l, 0.04 * l, c, bias)
                    }
                    Mark::Face => { let p = joints[q::SNOUT]; tube(img, cam, p, p, 0.03 * l, 0.03 * l, c, bias + 0.02 * l) }
                    Mark::Head => {}
                    Mark::TailTip => {
                        let (a, b) = (mix3(joints[q::TAIL_MID], joints[q::TAIL_TIP], 0.45), joints[q::TAIL_TIP]);
                        tube(img, cam, a, b, 0.021 * l * tail_r, 0.016 * l * tail_r, c, 0.03 * l)
                    }
                    Mark::Legs => for leg in [q::FL, q::FR, q::BL, q::BR] {
                        tube(img, cam, mix3(joints[leg[1]], joints[leg[2]], 0.3), joints[leg[2]], 0.026 * l, 0.024 * l, c, 0.01 * l);
                        tube(img, cam, joints[leg[2]], joints[leg[3]], 0.022 * l, 0.02 * l, c, 0.01 * l);
                    },
                    Mark::Wings | Mark::Spots | Mark::EarTips => {}
                }
            }
        }
        Plan::Bird => {
            let (body, head, neck) = (joints[bird::BODY], joints[bird::HEAD], joints[bird::NECK]);
            let fwd = unit3(joints[bird::TAIL], body);
            // The side toward the camera (nearer = larger x + y), for the cheek patch.
            let sd = { let s = [-fwd[1], fwd[0], 0.0]; let k = if s[0] + s[1] >= 0.0 { 1.0 } else { -1.0 }; let n = s[0].hypot(s[1]).max(1e-6); s.map(|v| v * k / n) };
            let r = 0.22 * l * girth;
            for &(m, _) in &f.marks {
                let c = mark(m).unwrap();
                match m {
                    Mark::Back => { let p = add3(add3(body, up, 0.09 * l), fwd, -0.04 * l); tube(img, cam, p, p, r * 0.75, r * 0.75, c, 0.05 * l) }
                    Mark::Belly => { let p = add3(body, up, -0.09 * l); tube(img, cam, p, p, r * 0.75, r * 0.75, c, 0.05 * l) }
                    Mark::Breast => { let p = add3(add3(body, fwd, 0.1 * l), up, -0.02 * l); tube(img, cam, p, p, r * 0.7, r * 0.7, c, 0.07 * l) }
                    Mark::Wings => for wing in [bird::L_WING, bird::R_WING] {
                        tube(img, cam, joints[wing[0]], joints[wing[1]], 0.08 * l, 0.07 * l, c, 0.03 * l);
                        tube(img, cam, joints[wing[1]], joints[wing[2]], 0.07 * l, 0.03 * l, c, 0.03 * l);
                    },
                    Mark::Head => { let p = add3(head, up, 0.02 * l); tube(img, cam, p, p, 0.105 * l, 0.105 * l, c, 0.06 * l) }
                    Mark::Face => { let p = add3(add3(head, sd, 0.06 * l), up, -0.025 * l); tube(img, cam, p, p, 0.06 * l, 0.06 * l, c, 0.08 * l) }
                    Mark::Throat => {
                        // A stripe from the chin down the breast to the belly.
                        let a = add3(head, up, -0.06 * l);
                        let b = add3(add3(body, fwd, 0.17 * l), up, -0.06 * l);
                        tube(img, cam, a, mix3(neck, b, 0.5), 0.05 * l, 0.045 * l, c, 0.1 * l);
                        tube(img, cam, mix3(neck, b, 0.5), b, 0.045 * l, 0.035 * l, c, 0.12 * l);
                    }
                    _ => {}
                }
            }
        }
        _ => {}
    }
}

/// A soft shadow on the ground under a figure (a flat ellipse along its facing), at `gz` (cells).
fn draw_shadow(img: &mut Img, cam: Cam, f: &Figure, gz: f32) {
    let (len, wid) = match f.plan { Plan::Bird => (0.45 * f.size, 0.3 * f.size), _ => (0.55 * f.size, 0.2 * f.size) };
    let at = [f.at[0], f.at[1], gz];
    let (cx, cy) = cam.px(at);
    let r = (len.max(wid) * cam.k * 1.2).max(1.5);
    for y in ((cy - r).floor() as i32)..=((cy + r).ceil() as i32) {
        for x in ((cx - r).floor() as i32)..=((cx + r).ceil() as i32) {
            if x < 0 || y < 0 || x as usize >= img.w || y as usize >= img.h { continue }
            // Back to the ground plane at the shadow's height.
            let (u, v) = ((x as f32 + 0.5 - cam.ox) / cam.k, (y as f32 + 0.5 - cam.oy + cam.k * at[2]) / cam.k * 2.0);
            let (wx, wy) = ((u + v) / 2.0 - at[0], (v - u) / 2.0 - at[1]);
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

/// The ground's height (cells) under a point.
fn ground_z(g: &Ground, x: f32, y: f32) -> f32 {
    let (i, j) = (((x - g.x0 as f32).max(0.0) as usize).min(g.nx - 1), ((y - g.y0 as f32).max(0.0) as usize).min(g.ny - 1));
    g.z[j * g.nx + i] as f32
}

fn draw_scene(img: &mut Img, g: &Ground, cam: Cam, figs: &[Figure], t_s: f32) {
    draw_ground(img, g, cam);
    for f in figs { draw_shadow(img, cam, f, if matches!(f.hint, Hint::Fly | Hint::Bound) { ground_z(g, f.at[0], f.at[1]) } else { f.at[2] }) }
    for f in figs { draw_figure(img, cam, f, t_s) }
    img.outline();
}

// ---------------------------------------------------------------- the run

fn main() {
    let a = args();
    if a.minds.is_some() { return minds::run(a) }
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
    // Scale the ground under a figure, keeping its height above it (a bird in flight).
    let scaled = |sim: &Sim, f: &Figure| {
        let mut f = f.clone();
        let gcm = ground_cm(&sim.valley, f.at[0] * CELL_CM, f.at[1] * CELL_CM);
        f.at[2] = (gcm - base) * a.relief / CELL_CM + (f.at[2] - gcm / CELL_CM);
        // This CPU stand-in poses every figure itself (on the relief-scaled ground, per frame).
        f.joints.clear();
        f
    };
    let snapshot = |sim: &Sim, prev: &[Figure]| { let mut v = draw::figures(sim); draw::carry_facing(sim, prev, &mut v); v.iter().map(|f| scaled(sim, f)).collect::<Vec<_>>() };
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
                f.phase = (*d / stride.max(0.1) * 256.0) as u32 as u8;
                // On the wing: bursts of flapping with the wings folded between, each bird on its own time.
                if f.hint == Hint::Fly { (f.hint, f.phase) = fv_draw::standin::flap_bound(f.id, t_s); }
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

// ---------------------------------------------------------------- --minds: real behaviour

mod minds {
    use super::*;
    use fv_wildlife::body::Food;
    use fv_wildlife::brain::MindBrain;
    use fv_wildlife::save::load_run;
    use std::time::Instant;

    const MONTHS: [(&str, u32); 12] = [("Jan", 31), ("Feb", 28), ("Mar", 31), ("Apr", 30), ("May", 31), ("Jun", 30), ("Jul", 31), ("Aug", 31), ("Sep", 30), ("Oct", 31), ("Nov", 30), ("Dec", 31)];

    fn date(doy: u32) -> String {
        let mut d = doy;
        for (m, n) in MONTHS { if d < n { return format!("{} {m}", d + 1) } d -= n }
        format!("doy {doy}")
    }

    /// Light on the picture (display only; the sim has no light): full by day, 0.22 at night,
    /// ramping over 1.5 h round sunrise and sunset, with day length 12 h ± 4.3 h over the year
    /// (about 51° N), noon at 12:00.
    fn daylight(doy: u32, sec: f32) -> f32 {
        let dl = 12.0 + 4.3 * ((doy as f32 - 80.0) / 365.0 * std::f32::consts::TAU).sin();
        let hr = sec / 3600.0;
        let (rise, set) = (12.0 - dl / 2.0, 12.0 + dl / 2.0);
        let up = ((hr - (rise - 0.75)) / 1.5).clamp(0.0, 1.0).min((((set + 0.75) - hr) / 1.5).clamp(0.0, 1.0));
        0.22 + 0.78 * up
    }

    const TISSUE: [&str; 6] = ["grass", "browse", "shoots", "bark", "seed and mast", "fruit"];

    fn who(sim: &Sim, id: u32) -> String {
        match sim.index_of(id) {
            Some(i) => {
                let a = &sim.animals[i];
                let age = a.age_d(sim.tick);
                let age = if age >= 365 { format!("{:.1} y", age as f32 / 365.0) } else { format!("{age} d") };
                format!("{} #{id} ({}, {age})", ALL[a.sp as usize].name, if a.female { "female" } else { "male" })
            }
            None => format!("#{id} (dead or gone)"),
        }
    }

    fn intent_text(sim: &Sim, i: usize) -> String {
        let a = &sim.animals[i];
        let m = |x: i32, y: i32| dist(a.x, a.y, x, y) as f32 / 100.0;
        match a.intent {
            Intent::Rest => "Rest".into(),
            Intent::Sleep => "Sleep".into(),
            Intent::Alert => "Alert".into(),
            Intent::Walk { x, y } => format!("Walk (to a point {:.0} m away)", m(x, y)),
            Intent::Forage { x, y, food } => {
                let f = match food { Food::Tissue(k) => TISSUE.get(k as usize).copied().unwrap_or("plants").to_string(), Food::Voles => "voles".into(), Food::Insects => "insects".into(), Food::Worms => "worms".into(), Food::Carcass(c) => format!("carcass {c}"), Food::Rabbits => "rabbits".into(), Food::Cache(c) => format!("cache {c}") };
                let d = m(x, y);
                if d < 1.0 { format!("Forage {f} (here)") } else { format!("Forage {f} (going to a patch {d:.0} m away)") }
            }
            Intent::Flee { from_x, from_y, .. } => format!("Flee (from a point {:.0} m away)", m(from_x, from_y)),
            Intent::Chase { target } => match sim.index_of(target) {
                Some(j) => format!("Chase {} #{target}, {:.0} m away", ALL[sim.animals[j].sp as usize].name, m(sim.animals[j].x, sim.animals[j].y)),
                None => format!("Chase #{target} (gone)"),
            },
        }
    }

    fn mind_text(sim: &Sim, b: &MindBrain, id: u32) -> String {
        let nestling = sim.index_of(id).is_some_and(|i| { let a = &sim.animals[i]; a.species().body.plan == fv_wildlife::species::Plan::Bird && a.age_d(sim.tick) < fv_wildlife::species::TIT.family.nest_d });
        if nestling { return "a nestling: its mind doesn't think until it fledges (Family::nest_d)".into() }
        match b.minds.iter().find(|w| w.id == id) {
            Some(w) => {
                // (`sim.tick` is after the step; the step's thinks are dated the tick before.)
                let ago = w.mind.last_think.map(|t| sim.tick.saturating_sub(t + 1)).map(|t| match t { 0 => "this tick".to_string(), 1 => "1 tick ago".into(), t => format!("{t} ticks ago") }).unwrap_or_else(|| "never".into());
                format!("mind's last why: \u{201c}{}\u{201d} (thought {ago})", w.mind.last.why)
            }
            None => "no mind".into(),
        }
    }

    /// The other animal in a chase: the one followed is chasing, or one chasing it.
    fn other(sim: &Sim, id: u32) -> Option<u32> {
        let i = sim.index_of(id)?;
        if let Intent::Chase { target } = sim.animals[i].intent { return sim.index_of(target).map(|_| target) }
        sim.animals.iter().find(|b| b.intent == Intent::Chase { target: id }).map(|b| b.id)
    }

    fn ass_time(frame: u32, fps: u32) -> String {
        let cs = frame as u64 * 100 / fps as u64;
        format!("{}:{:02}:{:02}.{:02}", cs / 360_000, cs / 6000 % 60, cs / 100 % 60, cs % 100)
    }
    fn ass_esc(t: &str) -> String { t.replace('\\', "/").replace('{', "(").replace('}', ")").replace('\n', "\\N") }

    fn marker(img: &mut Img, x: f32, y: f32, c: [f32; 3]) {
        for r in 0..9i32 {
            let half = (9 - r) as f32 * 0.6;
            for dx in (-half.ceil() as i32)..=(half.ceil() as i32) {
                let (px, py) = (x as i32 + dx, y as i32 - 14 - (9 - r));
                if px < 0 || py < 0 || px as usize >= img.w || py as usize >= img.h { continue }
                let edge = (dx as f32).abs() > half - 1.0 || r == 0;
                img.rgb[py as usize * img.w + px as usize] = if edge { [0.0, 0.0, 0.0] } else { c };
            }
        }
    }

    pub fn run(a: Args) {
        let t0 = Instant::now();
        let path = a.minds.clone().unwrap();
        let (mut sim, mut brain) = load_run(&std::fs::read(&path).expect("read the run")).expect("load the run");
        assert!(a.at >= sim.tick, "--at {} is before the run's tick {}", a.at, sim.tick);
        while sim.tick < a.at { sim.step(&mut brain); }
        let pre_s = t0.elapsed().as_secs_f64();
        let follow = a.follow;
        assert!(sim.index_of(follow).is_some(), "animal {follow} is not in the valley at tick {}", sim.tick);
        let out = if a.out_set { a.out.clone() } else { format!("/home/user/fractured-valley-store/videos/wildlife/wildlife-record_minds_{}.mp4", a.scene) };
        std::fs::create_dir_all(std::path::Path::new(&out).parent().unwrap()).unwrap();
        let (tmp, ass) = (format!("{out}.nosubs.mp4"), format!("{out}.ass"));

        let base = sim.valley.tiles.iter().map(|t| t.z).min().unwrap() as f32;
        let (vw, vh) = a.size;
        let mut k = a.k;
        // Cells round the centre that can be in view, and the slack before the ground is rebuilt.
        let half_at = |k: f32| ((vw as f32 / (2.0 * k) + vh as f32 / k) / 2.0) as usize + 40;
        let mut half = half_at(k);
        let slack = 100usize;
        let build = |sim: &Sim, c: [f32; 3], half: usize| {
            let (cx, cy) = (c[0].max(0.0) as usize, c[1].max(0.0) as usize);
            ground_window(sim, a.relief, base, cx.saturating_sub(half + slack), cy.saturating_sub(half + slack), 2 * (half + slack), 2 * (half + slack))
        };
        let scaled = |sim: &Sim, f: &Figure| {
            let mut f = f.clone();
            let gcm = ground_cm(&sim.valley, f.at[0] * CELL_CM, f.at[1] * CELL_CM);
            f.at[2] = (gcm - base) * a.relief / CELL_CM + (f.at[2] - gcm / CELL_CM);
            // This CPU stand-in poses every figure itself (on the relief-scaled ground, per frame).
            f.joints.clear();
            f
        };
        let snapshot = |sim: &Sim, prev: &[Figure]| { let mut v = draw::figures(sim); draw::carry_facing(sim, prev, &mut v); v.iter().map(|f| scaled(sim, f)).collect::<Vec<_>>() };
        let mut cur = snapshot(&sim, &[]);
        let mut centre = cur.iter().find(|f| f.id == follow as u64).unwrap().at;
        let mut g = build(&sim, centre, half);
        let mut g_at = centre;
        let mut builds = 1;

        let mut ff = Command::new("ffmpeg")
            .args(["-y", "-loglevel", "error", "-f", "rawvideo", "-pix_fmt", "rgb24", "-s", &format!("{vw}x{vh}"), "-r", &a.fps.to_string(), "-i", "-",
                   "-c:v", "libx264", "-pix_fmt", "yuv420p", "-crf", "16", "-preset", "veryfast", &tmp])
            .stdin(Stdio::piped()).spawn().expect("start ffmpeg");
        let frames = a.seconds * a.fps;
        let ticks = frames.div_ceil(a.fpt);
        let speed = a.fps as f32 * TICK_S as f32 / a.fpt as f32;
        println!("loaded {path} and stepped to tick {} (doy {}) in {pre_s:.1}s; {} animals; following {}; {ticks} ticks, {frames} frames {vw}×{vh} → {out}", sim.tick, sim.doy(), sim.animals.len(), who(&sim, follow));
        let mut walked: HashMap<u64, f32> = HashMap::new();
        let mut frame = 0u32;
        let mut events: Vec<(u32, u32, String)> = vec![];
        let mut log: Vec<String> = vec![];
        let t1 = Instant::now();
        'run: for _ in 0..ticks {
            // Chick feeds this tick: the followed animal's unweaned young whose gut grew.
            let young: Vec<(u32, i64)> = sim.animals.iter().filter(|c| c.mother == Some(follow) && c.age_d(sim.tick) < c.species().family.wean_d).map(|c| (c.id, c.gut.total())).collect();
            let tick0 = sim.tick;
            sim.step(&mut brain);
            let fed = young.iter().filter(|(id, g0)| sim.index_of(*id).is_some_and(|i| sim.animals[i].gut.total() > *g0 + 5)).count();
            let next = snapshot(&sim, &cur);
            let oth = other(&sim, follow);
            // The text for this tick.
            let secs = (tick0 - EPOCH) % DAY * TICK_S as u32;
            let mut lines = vec![];
            if !a.title.is_empty() { lines.push(format!("{{\\b1}}{}{{\\b0}}", ass_esc(&a.title))) }
            lines.push(ass_esc(&format!("{} (doy {}), {:02}:{:02}:{:02}, tick {}  ·  each 15 s tick = {} frames ({:.0}× real time)", date(sim.doy()), sim.doy(), secs / 3600, secs / 60 % 60, secs % 60, sim.tick, a.fpt, speed)));
            let ftext = match sim.index_of(follow) {
                Some(i) => format!("Following (yellow): {}: {}  [on {:?}]", who(&sim, follow), intent_text(&sim, i), sim.valley.tile_at(sim.animals[i].x, sim.animals[i].y).hab),
                None => format!("Following (yellow): #{follow}: dead or gone"),
            };
            lines.push(ass_esc(&ftext));
            lines.push(ass_esc(&format!("    {}", mind_text(&sim, &brain, follow))));
            if !young.is_empty() {
                let near = young.iter().filter_map(|(id, _)| sim.index_of(*id)).map(|j| dist(sim.animals[j].x, sim.animals[j].y, sim.animals[sim.index_of(follow).unwrap_or(j)].x, sim.animals[sim.index_of(follow).unwrap_or(j)].y)).min().unwrap_or(0);
                lines.push(ass_esc(&format!("    its unweaned young: {} (nearest {:.0} m away); fed this tick: {fed}", young.len(), near as f32 / 100.0)));
            }
            if let Some(o) = oth {
                let oi = sim.index_of(o).unwrap();
                lines.push(ass_esc(&format!("Other (red): {}: {}", who(&sim, o), intent_text(&sim, oi))));
                lines.push(ass_esc(&format!("    {}", mind_text(&sim, &brain, o))));
            }
            let text = lines.join("\\N");
            let fi = sim.index_of(follow);
            log.push(format!("tick {} {:02}:{:02} | {} | {}", sim.tick, secs / 3600, secs / 60 % 60, fi.map(|i| intent_text(&sim, i)).unwrap_or("gone".into()), mind_text(&sim, &brain, follow)));
            let f0 = frame;
            for j in 0..a.fpt {
                if frame >= frames { break }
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
                    let step = ((n.at[0] - p.at[0]).hypot(n.at[1] - p.at[1])) / a.fpt as f32;
                    let d = walked.entry(f.id).or_default();
                    *d += step;
                    let stride = f.size * if matches!(f.hint, Hint::Run | Hint::Flee) { 1.6 } else if f.plan == Plan::Bird { 4.0 } else { 0.9 };
                    f.phase = (*d / stride.max(0.1) * 256.0) as u32 as u8;
                    // On the wing: bursts of flapping with the wings folded between, each bird on its own time.
                    if f.hint == Hint::Fly { (f.hint, f.phase) = fv_draw::standin::flap_bound(f.id, t_s); }
                    figs.push(f);
                }
                let fp = figs.iter().find(|f| f.id == follow as u64).map(|f| f.at);
                let op = oth.filter(|_| a.fit).and_then(|o| figs.iter().find(|f| f.id == o as u64)).map(|f| f.at);
                match (fp, op) {
                    // --fit: both animals of a chase in view: centre between them, zoomed out
                    // as far as needed (eased a little each frame).
                    (Some(p), Some(q)) => {
                        let (dx, dy) = (q[0] - p[0], q[1] - p[1]);
                        let kt = a.k.min(0.8 * vw as f32 / (dx - dy).abs().max(1e-3)).min(1.4 * vh as f32 / (dx + dy).abs().max(1e-3)).max(0.6);
                        let mid = [(p[0] + q[0]) / 2.0, (p[1] + q[1]) / 2.0, (p[2] + q[2]) / 2.0];
                        for j in 0..3 { centre[j] += (mid[j] - centre[j]) * 0.35 }
                        k += (kt - k) * 0.35;
                    }
                    (Some(p), None) => {
                        if a.fit { for j in 0..3 { centre[j] += (p[j] - centre[j]) * 0.35 } k += (a.k - k) * 0.35 } else { centre = p }
                    }
                    _ => {}
                }
                let need = half_at(k);
                if need > half || (centre[0] - g_at[0]).abs() > slack as f32 * 0.8 || (centre[1] - g_at[1]).abs() > slack as f32 * 0.8 {
                    half = half.max(need);
                    g = build(&sim, centre, half); g_at = centre; builds += 1;
                }
                let lim = half as f32 + 20.0;
                figs.retain(|f| (f.at[0] - centre[0]).abs() < lim && (f.at[1] - centre[1]).abs() < lim);
                let cam = Cam { k, ox: vw as f32 / 2.0 - k * (centre[0] - centre[1]), oy: vh as f32 * 0.55 - k * (centre[0] + centre[1]) / 2.0 + k * centre[2] };
                let mut img = Img::new(vw, vh, lin([0x9c, 0xb8, 0xc4]));
                draw_scene(&mut img, &g, cam, &figs, t_s);
                let light = daylight(sim.doy(), secs as f32 + t * TICK_S as f32);
                for c in img.rgb.iter_mut() { *c = [c[0] * light, c[1] * light, c[2] * (light + (1.0 - light) * 0.3)] }
                for (id, col) in [(Some(follow), [1.0, 0.85, 0.05]), (oth, [0.95, 0.08, 0.05])] {
                    let Some(id) = id else { continue };
                    if let Some(f) = figs.iter().find(|f| f.id == id as u64) {
                        let (x, y) = cam.px([f.at[0], f.at[1], f.at[2] + f.size * 0.75]);
                        marker(&mut img, x, y, col);
                    }
                }
                ff.stdin.as_mut().unwrap().write_all(&img.bytes()).expect("write to ffmpeg");
                frame += 1;
            }
            events.push((f0, frame, text));
            cur = next;
            if frame >= frames { break 'run }
        }
        drop(ff.stdin.take());
        ff.wait().expect("ffmpeg");
        let render_s = t1.elapsed().as_secs_f64();
        // The text, burnt in.
        let mut s = format!("[Script Info]\nScriptType: v4.00+\nPlayResX: {vw}\nPlayResY: {vh}\nWrapStyle: 0\n\n[V4+ Styles]\nFormat: Name, Fontname, Fontsize, PrimaryColour, SecondaryColour, OutlineColour, BackColour, Bold, Italic, Underline, StrikeOut, ScaleX, ScaleY, Spacing, Angle, BorderStyle, Outline, Shadow, Alignment, MarginL, MarginR, MarginV, Encoding\n");
        s += "Style: Top,DejaVu Sans,14,&H00FFFFFF,&H000000FF,&H70000000,&H70000000,0,0,0,0,100,100,0,0,3,3,0,7,8,8,6,1\n";
        s += "Style: Cmd,DejaVu Sans Mono,10,&H00E0E0E0,&H000000FF,&H70000000,&H70000000,0,0,0,0,100,100,0,0,3,2,0,1,8,8,6,1\n";
        s += "\n[Events]\nFormat: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\n";
        for (f0, f1, t) in &events { s += &format!("Dialogue: 0,{},{},Top,,0,0,0,,{t}\n", ass_time(*f0, a.fps), ass_time(*f1, a.fps)); }
        s += &format!("Dialogue: 0,{},{},Cmd,,0,0,0,,{}\n", ass_time(0, a.fps), ass_time(frame, a.fps), ass_esc(&format!("{}\nanimals driven by their own minds (fv_wildlife::brain::MindBrain); CPU stand-in renderer; light dimmed by hour for display only", a.cmd)));
        std::fs::write(&ass, s).unwrap();
        let st = Command::new("ffmpeg").args(["-y", "-loglevel", "error", "-i", &tmp, "-vf", &format!("ass={ass}"), "-c:v", "libx264", "-pix_fmt", "yuv420p", "-crf", "20", "-preset", "veryfast", &out]).status().expect("ffmpeg (text)");
        assert!(st.success(), "ffmpeg (text) failed");
        let _ = std::fs::remove_file(&tmp);
        let _ = std::fs::remove_file(&ass);
        for l in &log { println!("  {l}") }
        println!("books: mass gap {}, energy gap {}; ground built {builds}×; {frame} frames in {render_s:.1}s render (+{pre_s:.1}s to load and step to --at), total {:.1}s → {out}", sim.mass_gap(), sim.energy_gap(), t0.elapsed().as_secs_f64());
    }
}

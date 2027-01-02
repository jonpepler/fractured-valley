//! WO32: the living-valley showcase. One engine world with every system on,
//! filmed headless. See `fractured-valley-store/research/showcase-2026-12-22/design.md`.
//!
//!   cd spikes/rust-core/fv-showcase && CARGO_TARGET_DIR=../target cargo build --release
//!   VK_ICD_FILENAMES=/usr/share/vulkan/icd.d/lvp_icd.json ../target/release/fv-showcase year \
//!       --size 256 --frames 100 --days-per-frame 3.65 --out DIR
//!
//! What is real and what is composited (said on screen too):
//! - **Engine world** (fv-core): terrain, air, the engine's light; per frame a
//!   copy is lit for a few ticks and drawn, as fv-plants' time-lapse does.
//! - **Plants** (fv-plants): grass and trees grow on the growth clock.
//! - **Rot** (fv-rot): a fallen roe deer (flesh cells) and the dead litter rot
//!   on the slow clock; live plant matter is handed over as in fv-rot's
//!   plants test.
//! - **Wildlife** (fv-wildlife, WO26): its own 2D valley of 8 m tiles, stepped
//!   alongside; positions mapped onto this world. The engine's terrain is
//!   built from that valley's own heights, so feet meet the ground. Animals
//!   eat the lab's food, not the engine's grass.
//! - **Villagers**: a scripted stand-in (hut, hearth, two foragers) until the
//!   brains worker says how to run a small mind-lab camp here.
//! - **Weather**: mind-lab's 3-hour rule (see `weather.rs`); the sun from
//!   fv-plants' calendar. Rain and snow are drawn as a labelled overlay
//!   (fv-render has no precipitation).
//! - **Fire**: the hearth is laid but unlit on the year clock; it burns in
//!   the real-time clips (50 ms ticks).
//!
//! Switches: `--plants 0`, `--rot 0`, `--wildlife 0`, `--villagers 0`,
//! `--weather 0` turn a system off; `--look B|B1|B2|B3` picks the figure look.

mod bodies;
mod camp;
mod clip;
mod dies;
mod weather;
mod scale;
use scale::{S, K, M2C, C2CM};
/// The hut's floor, cells: 2.4 × 2 m.
const HUT_X: usize = 24 * S;
const HUT_Y: usize = 20 * S;

use fv_core::cell::Cell;
use fv_core::rad::Sky;
use fv_core::sim::Sim;
use fv_core::substance::*;
use fv_core::units::celsius;
use fv_core::view::Viewer;
use fv_core::world::World;
use fv_body::wild::Posture;
use fv_draw::{Figure, Hint, Living};
use fv_plants::flora::Flora;
use fv_render::{Camera, FigureLook as Look, Renderer};
use fv_rot::Rot;
use fv_wildlife::sim::{Sim as WildSim, EPOCH};
use fv_wildlife::species::{FOX_I, HARE_I, ROE_I};
use fv_wildlife::units::{DAY, TILE_CM};
use std::collections::BTreeMap;
use std::io::Write;
use std::process::{Command, Stdio};
use std::time::Instant;
use weather::Weather;

const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
const MONTH_START: [u32; 12] = [0, 31, 59, 90, 120, 151, 181, 212, 243, 273, 304, 334];
fn month(doy: u32) -> usize { MONTH_START.iter().rposition(|&d| doy >= d).unwrap_or(0) }

struct Args {
    mode: String,
    size: usize,
    nz: usize,
    seed: u64,
    frames: u32,
    days_per_frame: f64,
    start_doy: u32,
    hour: f32,
    scale: u32,
    fps: u32,
    light_ticks: u32,
    relief: usize,
    look: Look,
    plants: bool,
    rot: bool,
    /// The fallen roe: "body" (an fv-body deer that dies, `Bodies::die`) or "cells" (flesh cells laid by hand).
    roe: String,
    wildlife: bool,
    /// mind (a mind-lab village, default), script (the stand-in) or off.
    villagers: String,
    weather: bool,
    stills: u32,
    /// Light the world once every this many simulated days, and hold it.
    light_every: u32,
    /// WO25's pre-grown trees: the folder of .fvgrown files, and their age in years.
    trees: Option<String>,
    tree_years: u32,
    /// Caption words for where the pre-grown trees came from (default "provisional").
    trees_note: String,
    /// A real-time clip instead of the time-lapse: its name (morning, night, storm),
    /// the time-lapse frame it starts at, seconds filmed, ticks before filming,
    /// and the side of the camp window (cells).
    clip: Option<String>,
    clip_frame: u32,
    clip_seconds: u32,
    /// Engine ticks per filmed frame (1 = real time at 20 fps).
    clip_speed: u32,
    /// Seconds into the mind's 240 s tick at which the clip starts.
    clip_tick_at: u32,
    clip_preroll: u32,
    clip_side: usize,
    /// The clip window's middle (cells); default between the hearth and the hut door.
    clip_centre: Option<[usize; 2]>,
    /// Only frames FROM..TO are lit, drawn and encoded.
    render: [u32; 2],
    /// The wildlife lab's valley, tiles of 8 m a side (the patch sits in its middle), and its open edge.
    wild_tiles: i32,
    wild_edge: bool,
    /// Days the wildlife lab runs before the film starts, so its minds have lived a while.
    wild_burn: u32,
    /// Ticks each body is simulated for in its window per frame.
    body_ticks: u32,
    /// Close framing: the camera's centre cell (x, y) and the native view size (px).
    centre: Option<[usize; 2]>,
    view: [usize; 2],
    out: String,
    cmd: String,
}

fn args() -> Args {
    let raw: Vec<String> = std::env::args().collect();
    let cmd = std::iter::once("fv-showcase".to_string()).chain(raw.iter().skip(1).cloned()).collect::<Vec<_>>().join(" ");
    let mut a = Args {
        mode: raw.get(1).cloned().unwrap_or_else(|| "year".into()), size: 256, nz: 64, seed: 7, frames: 100, days_per_frame: 3.65, start_doy: 79, hour: 12.0,
        scale: 1, fps: 10, light_ticks: 4, relief: 30, look: Look::PixelBare, plants: true, rot: true, wildlife: true, villagers: "mind".into(), weather: true, roe: "body".into(), stills: 4, light_every: 1, trees: None, tree_years: 10, trees_note: "provisional".into(), clip: None, clip_frame: 0, clip_seconds: 10, clip_speed: 1, clip_tick_at: 0, clip_preroll: 200, clip_side: 128, clip_centre: None, render: [0, u32::MAX], wild_tiles: 63, wild_edge: true, wild_burn: 0, body_ticks: 24, centre: None, view: [320, 180],
        out: "render".into(), cmd,
    };
    let rest: Vec<String> = raw.iter().skip(2).cloned().collect();
    for pair in rest.chunks(2) {
        let (k, v) = (pair[0].as_str(), pair.get(1).map(String::as_str).unwrap_or(""));
        let on = || v != "0" && v != "off";
        match k {
            "--size" => a.size = v.parse().unwrap(),
            "--height" => a.nz = v.parse().unwrap(),
            "--seed" => a.seed = v.parse().unwrap(),
            "--frames" => a.frames = v.parse().unwrap(),
            "--days-per-frame" => a.days_per_frame = v.parse().unwrap(),
            "--start-doy" => a.start_doy = v.parse::<u32>().unwrap() % 365,
            "--hour" => a.hour = v.parse().unwrap(),
            "--scale" => a.scale = v.parse().unwrap(),
            "--fps" => a.fps = v.parse().unwrap(),
            "--light-ticks" => a.light_ticks = v.parse::<u32>().unwrap().max(1),
            "--relief" => a.relief = v.parse().unwrap(),
            "--stills" => a.stills = v.parse().unwrap(),
            "--clip" => a.clip = Some(v.into()),
            "--trees" => a.trees = Some(v.into()),
            "--light-every" => a.light_every = v.parse().unwrap(),
            "--tree-years" => a.tree_years = v.parse().unwrap(),
            "--trees-note" => a.trees_note = v.to_string(),
            "--clip-frame" => a.clip_frame = v.parse().unwrap(),
            "--clip-seconds" => a.clip_seconds = v.parse().unwrap(),
            "--clip-speed" => a.clip_speed = v.parse().unwrap(),
            "--clip-tick-at" => a.clip_tick_at = v.parse().unwrap(),
            "--clip-preroll" => a.clip_preroll = v.parse().unwrap(),
            "--clip-side" => a.clip_side = v.parse().unwrap(),
            "--clip-centre" => { let p: Vec<usize> = v.split(',').map(|t| t.parse().unwrap()).collect(); a.clip_centre = Some([p[0], p[1]]) }
            "--render" => { let p: Vec<u32> = v.split(',').map(|t| t.parse().unwrap()).collect(); a.render = [p[0], p[1]] }
            "--wild-tiles" => a.wild_tiles = v.parse().unwrap(),
            "--wild-edge" => a.wild_edge = on(),
            "--wild-burn" => a.wild_burn = v.parse().unwrap(),
            "--body-ticks" => a.body_ticks = v.parse().unwrap(),
            "--look" => a.look = match v { "A" => Look::Current, "B" => Look::Pixel, "B2" => Look::PixelBare, "B3" => Look::PixelMin, "B3+" => Look::PixelMinBig, _ => panic!("--look is A, B, B2, B3 or B3+") },
            "--plants" => a.plants = on(),
            "--rot" => a.rot = on(),
            "--roe" => a.roe = v.to_string(),
            "--wildlife" => a.wildlife = on(),
            "--villagers" => a.villagers = match v { "mind" | "script" => v.into(), "0" | "off" => "off".into(), _ => panic!("--villagers is mind, script or off") },
            "--weather" => a.weather = on(),
            "--centre" => { let p: Vec<usize> = v.split(',').map(|t| t.parse().unwrap()).collect(); a.centre = Some([p[0], p[1]]) }
            "--view" => { let p: Vec<usize> = v.split(',').map(|t| t.parse().unwrap()).collect(); a.view = [p[0], p[1]] }
            "--out" => a.out = v.into(),
            _ => panic!("unknown option {k}"),
        }
    }
    a
}

/// The scene's fixed places, in cells.
struct Layout {
    /// Ground top (highest solid cell) per column, x fastest.
    ground: Vec<usize>,
    n: usize,
    /// Where the patch's cell (0, 0) is in the wildlife lab's valley, cm.
    off_cm: [f32; 2],
    hut: [usize; 2],
    hearth: [usize; 2],
    carcass: [usize; 2],
    /// Where the foragers go (meadow and wood edge).
    forage: Vec<[usize; 2]>,
}

impl Layout {
    fn g(&self, x: usize, y: usize) -> usize { self.ground[y.min(self.n - 1) * self.n + x.min(self.n - 1)] }
    /// Ground surface height (cells) under a point, bilinear.
    fn surface(&self, x: f32, y: f32) -> f32 {
        let (x0, y0) = (x.floor().max(0.0) as usize, y.floor().max(0.0) as usize);
        self.g(x0, y0) as f32 + 1.0
    }
}

/// Builds the engine world: terrain from the wildlife valley's heights, soil
/// and grass, a hut of dead wood, a laid hearth, and a fallen roe deer.
fn build(a: &Args, wild: &WildSim) -> (World, Layout) {
    let n = a.size;
    let off = ((wild.valley.w * TILE_CM) as f32 - n as f32 * C2CM).max(0.0) / 2.0;
    let off_cm = [off, off];
    let t = celsius(8);
    let mut w = World::new(n, n, a.nz, a.seed, t);
    let (flesh, _) = fv_rot::subs::add_local(&mut w.subs);
    let subs = w.subs.clone();
    // Heights from the wildlife valley, rescaled so the patch spans `relief` cells.
    let raw: Vec<f32> = (0..n * n).map(|i| fv_wildlife::draw::ground_cm(&wild.valley, off_cm[0] + (i % n) as f32 * C2CM + C2CM / 2.0, off_cm[1] + (i / n) as f32 * C2CM + C2CM / 2.0)).collect();
    let (lo, hi) = raw.iter().fold((f32::MAX, f32::MIN), |(l, h), &v| (l.min(v), h.max(v)));
    let span = (hi - lo).max(1.0);
    let base = 8 * S;
    // The lab's tiles are bilinear planes, so their 10 cm contour steps run as
    // straight parallel lines across the patch. Two octaves of smooth noise
    // (1.5 m and 5 m across, ±25 cm) break them into natural, wandering edges.
    let micro = |x: usize, y: usize| (value_noise(a.seed, x, y, 0xa11, 15.0 * K) - 0.5) * 2.5 * K + (value_noise(a.seed, x, y, 0xa12, 50.0 * K) - 0.5) * 2.5 * K;
    let mut ground: Vec<usize> = raw.iter().enumerate().map(|(i, &v)| (base as f32 + (v - lo) / span * a.relief as f32 + micro(i % n, i / n)).round().max(4.0 * K) as usize).collect();
    // Level the camp (hut and hearth) a little: the ground there takes the camp's mean.
    let hut = [n * 3 / 10, n * 6 / 10];
    // The hearth where mind-lab puts its village's: 6 m east of the hut's place
    // (the hut's place is the engine hut's door), so minds sitting by their fire sit by this one.
    let hearth = [hut[0] + (25 + 60) * S, hut[1] + 10 * S];
    let carcass = [n * 7 / 10, n * 3 / 10];
    let camp: Vec<usize> = (0..n * n).filter(|i| { let (x, y) = (i % n, i / n); x.abs_diff(hut[0] + 50 * S) < 50 * S && y.abs_diff(hut[1] + 8 * S) < 26 * S }).collect();
    let mean = camp.iter().map(|&i| ground[i]).sum::<usize>() / camp.len().max(1);
    // Level the camp, easing back to the natural ground over 20 cells round it
    // (no step at its edge).
    for i in 0..n * n {
        let (x, y) = ((i % n) as f32, (i / n) as f32);
        let (dx, dy) = ((x - (hut[0] + 50 * S) as f32).abs() - 50.0 * K, (y - (hut[1] + 8 * S) as f32).abs() - 26.0 * K);
        let d = dx.max(dy);
        let k = if d <= 0.0 { 1.0 } else { (1.0 - d / (20.0 * K)).max(0.0) };
        if k > 0.0 { ground[i] = (ground[i] as f32 * (1.0 - k) + mean as f32 * k).round() as usize }
    }
    let stone = Cell::solid_of(STONE, 1000, 2, t, &subs);
    let soil = Cell::solid_of(SOIL, 1000, 200, t, &subs);
    // The sward as it stands on the start date. Nov to mid-Apr: overwintered,
    // 68 g/m² alive among 150 g/m² standing dead (WO25, from a chalk meadow
    // measured on 30 Mar, Williamson & Pitman 2014; the dead share is WO25's
    // estimate). Otherwise a full summer sward, 500 g/m², all alive.
    let grass = if a.start_doy < 105 || a.start_doy >= 305 { Cell::solid_of(GRASS, 436, 477, t, &subs) } else { Cell::solid_of(GRASS, 1000, 1_200, t, &subs) };
    let litter = Cell::solid_of(LEAVES, 1000, 400, t, &subs);
    let h = |x: usize, y: usize, salt: u64| fv_core::rng::hash(a.seed, x as u64, y as u64, salt);
    let noise = |x: usize, y: usize, salt: u64, scale: f32| {
        // Smooth value noise from hashed lattice points (view of the layout only; no sim state).
        let (fx, fy) = (x as f32 / scale, y as f32 / scale);
        let (x0, y0) = (fx.floor(), fy.floor());
        let v = |i: f32, j: f32| (fv_core::rng::hash(a.seed, i as u64, j as u64, salt) % 1000) as f32 / 1000.0;
        let (tx, ty) = (fx - x0, fy - y0);
        let (sx, sy) = (tx * tx * (3.0 - 2.0 * tx), ty * ty * (3.0 - 2.0 * ty));
        let top = v(x0, y0) * (1.0 - sx) + v(x0 + 1.0, y0) * sx;
        let bot = v(x0, y0 + 1.0) * (1.0 - sx) + v(x0 + 1.0, y0 + 1.0) * sx;
        top * (1.0 - sy) + bot * sy
    };
    // A pond in a hollow on the meadow's low side: 1.8 m across, 40 cm deep.
    // South-west of the hearth, clear of where mind-lab's people stand.
    let pond = [n * 52 / 100, n * 78 / 100];
    let pond_r = 9.0 * K;
    let in_pond = |x: usize, y: usize| { let (dx, dy) = (x as f32 - pond[0] as f32, (y as f32 - pond[1] as f32) * 1.3); (dx * dx + dy * dy).sqrt() < pond_r + 3.0 * K * noise(x, y, 0x90d, 4.0 * K) };
    let pond_top = (0..n * n).filter(|&i| in_pond(i % n, i / n)).map(|i| ground[i]).min().unwrap_or(base);
    // The wood edge: leaf litter on the ground where the oaks and birches stand (the low-x, high-y corner).
    // Its edge wanders (lead, 27 Dec: a straight edge read as a data tile): up to
    // ±1.5 m from a 3 m-scale noise, so it reads as a wood's litter, not a ruled line.
    let wooded = |x: usize, y: usize| { let e = (noise(x, y, 0x1eb, 30.0 * K) - 0.5) * 30.0 * K / n as f32; (x as f32 / n as f32 + e) < 0.3 && (y as f32 / n as f32 - e) > 0.72 || noise(x, y, 0x1ea, 22.0 * K) > 0.78 };
    for y in 0..n { for x in 0..n {
        let mut top = ground[y * n + x];
        if in_pond(x, y) { top = pond_top.saturating_sub(4 * S).max(4 * S); ground[y * n + x] = top }
        // 50 cm of soil over stone (WO25's trees root up to 4 cells deep).
        for z in 0..=top { w.set(x, y, z, if z + 5 * S <= top { stone } else { soil }) }
        if in_pond(x, y) { for z in top + 1..=pond_top { w.set(x, y, z, Cell::puddle(CELL_MM as _, t, &subs)) } continue }
        // The camp's trodden floor, ragged at its edge, and a path from the door down the meadow.
        let (cdx, cdy) = (x as f32 - (hut[0] + 12 * S) as f32, y as f32 - (hut[1] + 10 * S) as f32);
        let (hdx, hdy) = (x as f32 - hearth[0] as f32, y as f32 - hearth[1] as f32);
        let ragged = 3.0 * K * noise(x, y, 0x7d, 5.0 * K);
        // Trodden round the hut, round the hearth, and between the door and the hearth.
        let trodden = (cdx.abs() < 20.0 * K + ragged && cdy.abs() < 16.0 * K + ragged) || (hdx * hdx + hdy * hdy).sqrt() < 18.0 * K + ragged || (cdy.abs() < 5.0 * K + ragged * 0.5 && x as f32 > (hut[0] + 20 * S) as f32 && (x as f32) < hearth[0] as f32);
        let path = { let (px, py) = (x as f32 - (hearth[0] + 12 * S) as f32, y as f32 - (hearth[1] as f32 - 4.0 * K)); px > 0.0 && py < 0.0 && (px + py * 0.6).abs() < 2.5 * K + 1.5 * K * noise(x, y, 0x9a, 3.0 * K) && px < 110.0 * K };
        if top + 1 >= a.nz { continue }
        if trodden || path { continue }
        // Stones: a few low boulders and scattered cobbles on the meadow.
        if h(x, y, 0x570) % 1_500 == 0 || (noise(x, y, 0x5701, 9.0) > 0.9 && h(x, y, 0x5702) % 4 == 0) { w.set(x, y, top + 1, stone); continue }
        if wooded(x, y) && h(x, y, 0x1ea7) % 3 != 0 { w.set(x, y, top + 1, litter) } else { w.set(x, y, top + 1, grass) }
    }}
    // The hut: dead-wood walls 1.6 m high round a 2.4 × 2 m floor, a door on
    // the +x side (toward the hearth), a flat roof of dead wood.
    let dry = Cell::solid_of(WOOD, 1000, 120, t, &subs);
    let (hx, hy, hz) = (hut[0], hut[1], mean + 1);
    // (Walls and roof one cell thick: at 5 cm that's 5 cm of wood, a choice left open.)
    for x in hx..hx + HUT_X { for y in hy..hy + HUT_Y {
        let edge = x == hx || x == hx + HUT_X - 1 || y == hy || y == hy + HUT_Y - 1;
        let door = x == hx + HUT_X - 1 && (hy + 8 * S..hy + 12 * S).contains(&y);
        for z in hz..hz + 16 * S { if edge && !(door && z < hz + 13 * S) { w.set(x, y, z, dry) } }
        w.set(x, y, hz + 16 * S, dry);
    }}
    // The hearth: a ring of stones, kindling and two logs laid inside.
    let (cx, cy, cz) = (hearth[0] as i64, hearth[1] as i64, mean + 1);
    // FV_HEARTH=stack: a compact campfire instead (lead, 25 Dec: a fire 0.75 m
    // across hardly raises a flame; Heskestad gives ~0.37 m for 20 kW on 0.4 m).
    // Kindling 0.3 m across, three cells high (9, 9, then 5 on top), a tight
    // stone ring at the bottom level only, below the flames; no logs.
    if std::env::var("FV_HEARTH").as_deref() == Ok("stack") {
        for dy in -3i64..=3 { for dx in -3i64..=3 {
            let r2 = dx * dx + dy * dy;
            let (x, y) = ((cx + dx) as usize, (cy + dy) as usize);
            if (5..=10).contains(&r2) { if std::env::var("FV_NO_RING").is_err() { w.set(x, y, cz, stone) } }
            if r2 <= 2 { for z in cz..cz + 2 { w.set(x, y, z, Cell::solid_of(KINDLING, 1000, 80, t, &subs)) } }
            if r2 <= 1 { w.set(x, y, cz + 2, Cell::solid_of(KINDLING, 1000, 80, t, &subs)) }
        }}
    } else {
    for dy in -4i64..=4 { for dx in -4i64..=4 {
        let r2 = dx * dx + dy * dy;
        let (x, y) = ((cx + dx) as usize, (cy + dy) as usize);
        // (FV_NO_RING=1 leaves the ring stones out: the engine worker's test of whether they shade the flames.)
        if (10..=20).contains(&r2) { if std::env::var("FV_NO_RING").is_err() { w.set(x, y, cz, stone) } }
        // Kindling, as fv-core's campfire probe lays it (moisture 80). Until
        // 24 Dec this was solid wood: held to a flame its gas never reached
        // the lean limit WO27's 7f4eb9c asks of a flame, so it never lit.
        else if r2 <= 4 { w.set(x, y, cz, Cell::solid_of(KINDLING, 1000, 80, t, &subs)) }
    }}
    // (FV_NO_LOGS=1 leaves the logs off the kindling: a check of whether they cap its plume.)
    if std::env::var("FV_NO_LOGS").is_err() { for dx in -2i64..=2 { w.set((cx + dx) as usize, cy as usize, cz + 1, dry) } }
    }
    // The fallen roe deer, lying on its side: a torso 80 × 30 cm and 20 cm
    // high, neck and head, and four legs out to one side (WO22's flesh
    // cells; ~30 kg, a full cell being ~1 kg of tissue and water).
    let body: Vec<[usize; 3]> = {
        let mut v = Vec::new();
        for dx in 0..8usize { for dy in 0..3usize { for dz in 0..2usize {
            let corner = (dx == 0 || dx == 7) && (dy != 1 || dz == 1);
            if !corner { v.push([dx + 3, dy + 1, dz]) }
        }}}
        v.extend([[2, 2, 0], [1, 2, 0], [1, 2, 1], [0, 3, 0], [0, 2, 0]]); // neck and head
        for lx in [4usize, 5, 9, 10] { v.extend([[lx, 4, 0], [lx, 5, 0], [lx, 6, 0]]) } // legs
        v
    };
    let gz = body.iter().map(|c| ground[(carcass[1] + c[1]) * n + carcass[0] + c[0]]).max().unwrap();
    if a.roe == "cells" { for c in &body {
        let (x, y) = (carcass[0] + c[0], carcass[1] + c[1]);
        // Fill any gap under it so it lies on the ground.
        for z in ground[y * n + x] + 1..=gz { w.set(x, y, z, soil) }
        w.set(x, y, gz + 1 + c[2], Cell::solid_of(flesh, 1000, 2_300, t, &subs));
    }
    for c in &body { ground[(carcass[1] + c[1]) * n + carcass[0] + c[0]] = gz } }
    fv_core::scene::bond_all(&mut w, fv_core::scene::natural_bonds);
    let forage = vec![[n * 15 / 100, n * 20 / 100], [n * 55 / 100, n * 80 / 100], [n * 80 / 100, n * 60 / 100], [n * 45 / 100, n * 35 / 100]];
    (w, Layout { ground, n, off_cm, hut, hearth, carcass, forage })
}

/// Places the wildlife: three roe, a fox and four hares.
fn stock(wild: &mut WildSim, n: usize, off_cm: [f32; 2]) {
    let cm = |c: usize| off_cm[0] as i32 + (c as f32 * C2CM) as i32;
    for (k, (fx, fy)) in [(0.25, 0.75), (0.3, 0.8), (0.8, 0.8)].iter().enumerate() {
        wild.place(ROE_I, k != 2, 900 + 300 * k as u32, cm((n as f64 * fx) as usize), cm((n as f64 * fy) as usize));
    }
    // The vixen starts at the far corner of the lab valley, not among the hares.
    let far = (wild.valley.w * TILE_CM - 1_500, wild.valley.h * TILE_CM - 1_500);
    wild.place(FOX_I, true, 800, far.0, 1_500);
    let _ = far.1;
    for (k, (fx, fy)) in [(0.5, 0.5), (0.55, 0.45), (0.6, 0.7), (0.2, 0.3)].iter().enumerate() {
        wild.place(HARE_I, k % 2 == 0, 300, cm((n as f64 * fx) as usize), cm((n as f64 * fy) as usize));
    }
    wild.close_books();
}

/// Clothes of hide, wool and plant dyes (the scene's choice, not WO30's lab):
/// tanned and smoked hide, undyed and walnut-dyed wool, ochre, a muted
/// green and grey; hair dark brown to black, greying with age.
fn earthy(seed: u64) -> [[u8; 3]; 7] {
    const CLOTH: [[u8; 3]; 7] = [[0x7a, 0x5a, 0x3c], [0x5c, 0x46, 0x32], [0xa8, 0x98, 0x78], [0x6e, 0x5a, 0x48], [0x9a, 0x72, 0x3c], [0x5e, 0x64, 0x48], [0x70, 0x6c, 0x64]];
    const HAIR: [[u8; 3]; 4] = [[0x1e, 0x16, 0x12], [0x2e, 0x22, 0x18], [0x4a, 0x34, 0x22], [0x80, 0x7a, 0x72]];
    let mut c = fv_draw::standin::person_colours(seed);
    let r = fv_core::rng::hash(seed, 0xc10, 0, 1);
    c[1] = CLOTH[(r % 7) as usize];
    c[2] = HAIR[((r >> 8) % 4) as usize];
    c
}

/// The scripted villagers (a stand-in until mind-lab drives them): four
/// people; asleep in the hut at night, at the hearth morning and evening,
/// two out foraging by day (fewer days out in winter).
fn villagers(lay: &Layout, day: u64, hour: f32, seed: u64) -> Vec<Figure> {
    let mut v = Vec::new();
    if !(6.0..21.0).contains(&hour) { return v }
    let doy = (day % 365) as u32;
    let winter = !(60..305).contains(&doy);
    let hz = lay.surface(lay.hearth[0] as f32, lay.hearth[1] as f32);
    for p in 0..4u64 {
        let colours = earthy(seed ^ (p * 7919));
        let id = 1_000 + p;
        let t = hour * 3600.0;
        let out = p < 2 && (8.0..17.0).contains(&hour) && !(winter && (day + p) % 3 != 0);
        if out {
            // Walking between two forage spots, or stooped at one.
            let k = lay.forage.len() as u64;
            let (i, j) = (((day + p) % k) as usize, ((day + p + 1) % k) as usize);
            let (a, b) = (lay.forage[i], lay.forage[j]);
            let leg = ((hour - 8.0) / 9.0 * 6.0) as u32;
            let f = (hour - 8.0) / 9.0 * 6.0 - leg as f32;
            let (s, e) = if leg % 2 == 0 { (a, b) } else { (b, a) };
            let walking = f < 0.35;
            let q = if walking { f / 0.35 } else { 1.0 };
            let x = s[0] as f32 + (e[0] as f32 - s[0] as f32) * q + p as f32 * 6.0;
            let y = s[1] as f32 + (e[1] as f32 - s[1] as f32) * q;
            let heading = (e[1] as f32 - s[1] as f32).atan2(e[0] as f32 - s[0] as f32);
            let at = [x, y, lay.surface(x, y)];
            let mut fig = if walking { fv_draw::standin::walker(id, at, heading, t, colours) } else { fv_draw::standin::stand(id, at, heading, t, colours) };
            if !walking { fig.hint = Hint::Graze }
            fig.at = at;
            v.push(fig);
        } else {
            // At the hearth, round it.
            let ang = p as f32 * 1.6 + 0.4;
            let (x, y) = (lay.hearth[0] as f32 + 7.0 * K * ang.cos(), lay.hearth[1] as f32 + 7.0 * K * ang.sin());
            let heading = (lay.hearth[1] as f32 - y).atan2(lay.hearth[0] as f32 - x);
            let mut fig = fv_draw::standin::stand(id, [x, y, hz], heading, t, colours);
            if p % 2 == 1 { fig.hint = Hint::Rest }
            v.push(fig);
        }
    }
    v
}

/// The mind-lab village's people on this world: mind-lab metres from its
/// hut, 10 cells a metre from the engine hut's door. People in the hut's
/// footprint, or asleep within 4 m of it, are inside and not drawn; anyone
/// off the patch is out of frame. Returns the figures and how many are
/// inside, out of frame.
fn mind_villagers(camp: &camp::Camp, lay: &Layout, t_s: f32, seed: u64) -> (Vec<Figure>, usize, usize) {
    use camp::Doing;
    let door = door_at(lay);
    let (mut v, mut inside, mut away) = (Vec::new(), 0, 0);
    for p in camp.people() {
        let (x, y) = (door[0] + p.x_m * M2C, door[1] + p.y_m * M2C);
        let in_hut = (lay.hut[0] as f32..lay.hut[0] as f32 + 24.0).contains(&x) && (lay.hut[1] as f32..lay.hut[1] as f32 + 20.0).contains(&y);
        if in_hut || (p.doing == Doing::Sleep && p.x_m.hypot(p.y_m) < 4.0) { inside += 1; continue }
        if x < 1.0 || y < 1.0 || x >= lay.n as f32 - 1.0 || y >= lay.n as f32 - 1.0 { away += 1; continue }
        let colours = earthy(seed ^ (p.idx as u64 * 7919));
        let at = [x, y, lay.surface(x, y)];
        let id = 1_000 + p.idx as u64;
        let mut f = match p.doing {
            Doing::Walk | Doing::Run => fv_draw::standin::walker(id, at, p.heading, t_s, colours),
            _ => fv_draw::standin::stand(id, at, p.heading, t_s, colours),
        };
        f.hint = match p.doing { Doing::Walk => Hint::Walk, Doing::Run => Hint::Run, Doing::Gather => Hint::Graze, Doing::Sit | Doing::Sleep => Hint::Rest, Doing::Stand => Hint::Stand };
        if p.doing != Doing::Walk && p.doing != Doing::Run { f.joints.clear() }
        f.at = at;
        v.push(f);
    }
    (v, inside, away)
}

/// The village's people as fv-body actors: where the mind says each is and
/// what it is doing. Walkers and runners walk; anyone standing stands;
/// gatherers stoop, sitters sit and sleepers in the open lie down (WO24's
/// postures). Returns (actors, in the hut, out of frame, left out: now none).
fn village_actors(camp: &camp::Camp, lay: &Layout, seed: u64) -> (Vec<bodies::Actor>, usize, usize, usize) {
    use camp::Doing;
    let door = door_at(lay);
    let (mut v, mut inside, mut away, mut left) = (Vec::new(), 0, 0, 0);
    // Mind-lab keeps positions in whole metres, so people together (asleep
    // side by side) share one. Within that metre, the k-th of them is set
    // 0.8 m round its middle so bodies don't stand inside each other.
    let mut seen: std::collections::HashMap<(i32, i32), u32> = std::collections::HashMap::new();
    for p in camp.people() {
        let k = { let e = seen.entry((p.x_m as i32, p.y_m as i32)).or_insert(0); *e += 1; *e - 1 };
        let (ox, oy) = if k == 0 { (0.0, 0.0) } else { let a = k as f32 * 2.1; (8.0 * K * a.cos(), 8.0 * K * a.sin()) };
        let (x, y) = (door[0] + p.x_m * M2C + ox, door[1] + p.y_m * M2C + oy);
        let in_hut = (lay.hut[0] as f32 - 1.0..(lay.hut[0] + HUT_X + 1) as f32).contains(&x) && (lay.hut[1] as f32 - 1.0..(lay.hut[1] + HUT_Y + 1) as f32).contains(&y);
        if in_hut || (p.doing == Doing::Sleep && p.x_m.hypot(p.y_m) < 4.0) { inside += 1; continue }
        if x < 3.0 || y < 3.0 || x >= lay.n as f32 - 3.0 || y >= lay.n as f32 - 3.0 { away += 1; continue }
        let want = match p.doing {
            Doing::Walk => bodies::Want::Move(1_300),
            Doing::Run => bodies::Want::Move(3_500),
            Doing::Stand => bodies::Want::Stand,
            // WO24's people's postures (cb8b336): gathering stoops, sitting sits,
            // sleeping out in the open lies down.
            Doing::Gather => bodies::Want::Pose(Posture::Stoop),
            Doing::Sit => bodies::Want::Pose(Posture::Sit),
            Doing::Sleep => bodies::Want::Pose(Posture::Lie),
        };
        // WO24's villager builds (dc2fe0a): a woman or a man of Stone Age size, by
        // the mind's own sex and age; where mind-lab keeps no sex (no `births`),
        // one from the person's id, said in the design note.
        let woman = p.woman.unwrap_or(fv_core::rng::hash(seed, p.idx as u64, 0x5e8, 1) % 2 == 0);
        let age = p.age_y.unwrap_or(30).clamp(16, 80) as u8;
        v.push(bodies::Actor { key: 1_000 + p.idx as u64, build: fv_body::body::Build::villager(woman, age), at: [x, y], heading: p.heading, want, goal: None, colours: Some(earthy(seed ^ (p.idx as u64 * 7919))), marks: Vec::new() });
    }
    (v, inside, away, left)
}

/// The wildlife lab's animals on the patch as fv-body actors, from WO26's
/// figure data (where, facing, what it is doing, its colours and marks),
/// drawn with WO30's bone radii for the style only. Carcasses and birds are
/// left out (no fv-body carcass; a bird would need its flight driven).
/// Returns (actors, left out).
/// At each of the film's midnights, before the animals' first tick of the
/// day, tell them the snow lying (WO26's `lay_snow`). Before the film's first
/// day (the wildlife's burn-in) they are told none.
fn lay_snow(wild: &mut WildSim, snow: &mut weather::Snowpack, seed: u64, start_doy: u32) {
    let base = EPOCH + 365 * DAY + start_doy * DAY;
    if wild.tick < base || (wild.tick - base) % DAY != 0 { return }
    let (cm, crust) = snow.at_day(seed, start_doy, ((wild.tick - base) / DAY) as u64);
    wild.lay_snow(cm, crust);
}

/// The hut's door (cells): one cell past its +x wall, 1 m along it.
fn door_at(lay: &Layout) -> [f32; 2] { [lay.hut[0] as f32 + 25.0 * K, lay.hut[1] as f32 + 10.0 * K] }

fn wild_actors(wild: &WildSim, lay: &Layout, radii: &mut Vec<(u64, Vec<(f32, f32)>)>) -> (Vec<bodies::Actor>, usize) {
    use fv_body::body::Build;
    let n = lay.n as f32;
    let (ox, oy) = (lay.off_cm[0] / C2CM, lay.off_cm[1] / C2CM);
    let species: Vec<u8> = wild.animals.iter().map(|a| a.sp).chain(wild.valley.carcasses.iter().map(|c| c.species)).collect();
    let (mut v, mut left) = (Vec::new(), 0);
    for (f, sp) in fv_wildlife::draw::figures(wild).into_iter().zip(species) {
        let (x, y) = (f.at[0] - ox, f.at[1] - oy);
        if x < 3.0 || y < 3.0 || x >= n - 3.0 || y >= n - 3.0 { continue }
        let build = match sp { s if s == ROE_I => Build::DEER, s if s == HARE_I => Build::HARE, s if s == FOX_I => Build::FOX, _ => { left += 1; continue } };
        if f.dead > 0 { left += 1; continue }
        let lying = match sp { s if s == FOX_I => Posture::Curled, s if s == HARE_I => Posture::Crouch, _ => Posture::Bedded };
        let want = match f.hint {
            Hint::Walk | Hint::Hop => bodies::Want::Move(if sp == HARE_I { 900 } else { 1_200 }),
            Hint::Run | Hint::Flee => bodies::Want::Move(5_000),
            Hint::Graze | Hint::Eat => bodies::Want::Pose(Posture::Graze),
            Hint::Alert => bodies::Want::Pose(Posture::Alert),
            Hint::Rest => bodies::Want::Pose(lying),
            _ => bodies::Want::Stand,
        };
        if let Some(name) = fv_figure_lab::species::wo26_name(sp) { if let Some(r) = fv_figure_lab::species::radii(name, &f) { radii.push((f.id, r)); } }
        let heading = if f.facing == [0.0, 0.0] { 0.0 } else { f.facing[1].atan2(f.facing[0]) };
        v.push(bodies::Actor { key: f.id, build, at: [x, y], heading, want, goal: None, colours: Some(f.colours), marks: f.marks.clone() });
    }
    (v, left)
}

/// Figures standing in solid matter other than grass or leaves (the hut, a
/// trunk, a stone): a clipping check like WO24's walk-fall check. Counts
/// figures whose column from the feet to 60 % of their height meets such a cell.
fn clipped(figs: &[Figure], w: &World) -> usize {
    figs.iter().filter(|f| f.dead == 0).filter(|f| {
        let (x, y) = (f.at[0].floor() as usize, f.at[1].floor() as usize);
        if x >= w.nx || y >= w.ny { return false }
        let (z0, z1) = (f.at[2].floor() as usize, (f.at[2] + f.size * 0.6).ceil() as usize);
        (z0..z1.min(w.nz)).any(|z| { let s = w.get(x, y, z).substance; s != NONE && s != GRASS && s != LEAVES })
    }).count()
}

/// Smooth value noise in [0, 1] from hashed lattice points `scale` cells apart.
fn value_noise(seed: u64, x: usize, y: usize, salt: u64, scale: f32) -> f32 {
    let (fx, fy) = (x as f32 / scale, y as f32 / scale);
    let (x0, y0) = (fx.floor(), fy.floor());
    let v = |i: f32, j: f32| (fv_core::rng::hash(seed, i as u64, j as u64, salt) % 1000) as f32 / 1000.0;
    let (tx, ty) = (fx - x0, fy - y0);
    let (sx, sy) = (tx * tx * (3.0 - 2.0 * tx), ty * ty * (3.0 - 2.0 * ty));
    let top = v(x0, y0) * (1.0 - sx) + v(x0 + 1.0, y0) * sx;
    let bot = v(x0, y0 + 1.0) * (1.0 - sx) + v(x0 + 1.0, y0 + 1.0) * sx;
    top * (1.0 - sy) + bot * sy
}

/// Splits a caption into lines that fit `w` pixels, breaking after " | " or
/// a space.
fn wrap(text: &str, w: i32, k: i32) -> Vec<String> {
    let mut lines = vec![String::new()];
    for word in text.split(' ') {
        let cur = lines.last_mut().unwrap();
        let try_ = if cur.is_empty() { word.to_string() } else { format!("{cur} {word}") };
        if fv_render::layers::text_width(&try_, k) <= w || cur.is_empty() { *cur = try_ } else { lines.push(word.to_string()) }
    }
    lines
}

fn hand_over(flora: &Flora, rot: &mut Rot, sim: &Sim, last: &mut BTreeMap<[usize; 3], i64>) {
    // WO25's exact volatile figures for live roots and seeds (WO22's ask, 23 Dec).
    let now: BTreeMap<_, _> = flora.live_soil_volatile(sim).into_iter().collect();
    for (&c, _) in last.iter() { if !now.contains_key(&c) { rot.set_live_volatile(c, 0, sim) } }
    for (&c, &m) in &now { rot.set_live_volatile(c, m, sim) }
    rot.set_covered(flora.covered_columns(sim));
    *last = now;
}

fn exact(sim: &Sim, wild: &WildSim, what: &str) {
    assert_eq!(sim.energy_gap(), 0, "{what}: engine energy gap");
    assert_eq!(sim.mass_gap(), 0, "{what}: engine mass gap");
    assert!(sim.first_impossible().is_none(), "{what}: engine impossible store {:?}", sim.first_impossible());
    assert_eq!(wild.mass_gap(), 0, "{what}: wildlife mass gap");
    assert_eq!(wild.energy_gap(), 0, "{what}: wildlife energy gap");
    assert!(wild.first_impossible().is_none(), "{what}: wildlife impossible {:?}", wild.first_impossible());
}

/// Rain or snow over the frame (view only, labelled on screen: fv-render
/// draws no precipitation yet). Streaks for rain, flakes for snow, density by
/// intensity, slanted by the wind's screen direction.
fn precipitation(px: &mut [u8], w: u32, h: u32, frame: u64, intensity: i32, snow: bool, wind: [i64; 2]) {
    let count = (w as u64 * h as u64 / 900) * intensity.max(0) as u64 / 1000;
    let slant = ((wind[0] - wind[1]) as f32 / 4000.0).clamp(-1.0, 1.0);
    for k in 0..count {
        let r = fv_core::rng::hash(frame, k, 0x5a1, 1);
        let x0 = (r % w as u64) as i32;
        let y0 = ((r >> 20) % h as u64) as i32;
        let (len, col, alpha) = if snow { (2, [240u8, 244, 250], 0.85f32) } else { (9, [190u8, 205, 225], 0.45f32) };
        for i in 0..len {
            let (x, y) = (x0 + (slant * i as f32) as i32, y0 + i);
            for dx in 0..if snow { 2 } else { 1 } {
                let (x, y) = (x + dx, y);
                if x < 0 || y < 0 || x >= w as i32 || y >= h as i32 { continue }
                let p = ((y as u32 * w + x as u32) * 4) as usize;
                for c in 0..3 { px[p + c] = (px[p + c] as f32 * (1.0 - alpha) + col[c] as f32 * alpha) as u8 }
            }
        }
    }
}

fn encoder(out: &str, w: u32, h: u32, fps: u32) -> std::process::Child {
    Command::new("ffmpeg").args(["-y", "-loglevel", "error", "-f", "rawvideo", "-pix_fmt", "rgba", "-s", &format!("{w}x{h}"), "-r", &fps.to_string(), "-i", "-",
        "-c:v", "libx264", "-pix_fmt", "yuv420p", "-crf", "16", "-preset", "veryfast", "-movflags", "+faststart", out])
        .stdin(Stdio::piped()).spawn().expect("start ffmpeg")
}

fn write_png(path: &str, w: u32, h: u32, px: &[u8]) {
    let f = std::fs::File::create(path).expect("create png");
    let mut e = png::Encoder::new(std::io::BufWriter::new(f), w, h);
    e.set_color(png::ColorType::Rgba);
    e.set_depth(png::BitDepth::Eight);
    e.write_header().unwrap().write_image_data(px).unwrap();
}

/// The leaves' solid mass in the world, µg (for FV_RELIGHT_LEAVES).
fn leaf_mass(w: &World) -> i64 {
    w.cells.iter().filter(|c| c.substance == LEAVES).map(|c| c.solid.iter().map(|m| m.0).sum::<i64>()).sum()
}

fn main() {
    let a = args();
    // campscan: step only the village, on its own clock, and list every act
    // change within 10 m of its hearth between 05:00 and 10:00 on days 0–7
    // (to pick a real-time clip with something happening). No engine world.
    if a.mode == "campscan" {
        let mut c = camp::Camp::new(a.seed, 10);
        let off = ((a.start_doy + 365 - camp::DAY0_DOY) % 365) as u64 * 86_400;
        // FV_CAMP_MOVES=1: every tick a villager moves 2–20 m and ends within
        // 10 m of the hearth (real walks), and every jump over 30 m (glitches),
        // 05:00–20:00 on days 0–7.
        if std::env::var("FV_CAMP_MOVES").is_ok() {
            let (hx, hy) = (c.hearth_m.0 as f32, c.hearth_m.1 as f32);
            let mut last: std::collections::HashMap<usize, (f32, f32)> = Default::default();
            let mut t = off;
            while t <= off + 8 * 86_400 {
                c.run_to(t);
                let (day, hour) = ((t - off) / 86_400, ((t - off) % 86_400) as f64 / 3600.0);
                for p in c.people() {
                    let (x, y) = (p.x_m - hx, p.y_m - hy);
                    if let Some(&(lx, ly)) = last.get(&p.idx) {
                        let d = (x - lx).hypot(y - ly);
                        if (5.0..20.0).contains(&hour) {
                            if d > 30.0 { println!("JUMP day {day} {:02}:{:02} person {} ({lx:+.0},{ly:+.0}) -> ({x:+.0},{y:+.0}) {d:.0} m", hour as u32, (hour.fract() * 60.0) as u32, p.idx) }
                            else if d >= 2.0 && x.hypot(y) < 10.0 { println!("walk day {day} {:02}:{:02} person {} ({lx:+.0},{ly:+.0}) -> ({x:+.0},{y:+.0}) {d:.0} m, {:?}", hour as u32, (hour.fract() * 60.0) as u32, p.idx, p.doing) }
                        }
                    }
                    last.insert(p.idx, (x, y));
                }
                t += 240;
            }
            return;
        }
        // FV_CAMP_NIGHTS=N: the region's weather each evening (19:30–22:00,
        // every 30 min) for N days, and how many villagers are within 10 m of
        // the hearth: to pick a calm, dry night for the night clip (lead, 24 Dec).
        if let Ok(v) = std::env::var("FV_CAMP_NIGHTS") {
            let n: u64 = v.parse().unwrap_or(365);
            let (hx, hy) = (c.hearth_m.0 as f32, c.hearth_m.1 as f32);
            for day in 0..n {
                for k in 0..6u64 {
                    let t = off + day * 86_400 + 19 * 3600 + 1800 + k * 1800;
                    c.run_to(t);
                    let m = &c.s.w.weather;
                    let near = c.people().iter().filter(|p| (p.x_m - hx).hypot(p.y_m - hy) < 10.0).count();
                    let (hh, mm) = (19 + (30 + k * 30) / 60, (30 + k * 30) % 60);
                    let doy_n = ((a.start_doy as u64 + day) % 365) as u32;
                    let mo = weather::moon(a.start_doy as u64 + day, hh as f32 + mm as f32 / 60.0, m.cloud as f64 / 1000.0);
                    println!("night day {day} doy {doy_n} {hh:02}:{mm:02} wind {:.1} m/s wet {} rain {} cloud {} near-hearth {near} moon lit {:.2} up {:.0}° light {:.0} µW/m² (light from {:.0}° after cloud's blend)", m.wind as f32 / 10.0, m.wet, m.rain, m.cloud, mo.lit, mo.up_deg, mo.uw_m2, mo.dir[2].asin().to_degrees());
                }
            }
            return;
        }
        // FV_CAMP_SLEEP=N (lead, 28 Dec): for N nights from the start, at 22:00 and
        // 00:30, each villager's distance from the hearth and what they are doing,
        // the moon then (lit share, height, light after cloud), cloud and rain, and per villager how many nights
        // they are within 20 m of the hearth at 00:30: to find nights with
        // someone by the fire, and for the brains worker.
        if let Ok(v) = std::env::var("FV_CAMP_SLEEP") {
            let n: u64 = v.parse().unwrap_or(365);
            let (hx, hy) = (c.hearth_m.0 as f32, c.hearth_m.1 as f32);
            let mut near_nights: BTreeMap<usize, u32> = BTreeMap::new();
            for day in 0..n {
                for (k, (hh, mm)) in [(22u64, 0u64), (24, 30)].into_iter().enumerate() {
                    c.run_to(off + day * 86_400 + hh * 3600 + mm * 60);
                    let doy_n = ((a.start_doy as u64 + day + hh / 24) % 365) as u32;
                    let mo = weather::moon(a.start_doy as u64 + day + hh / 24, (hh % 24) as f32 + mm as f32 / 60.0, c.s.w.weather.cloud as f64 / 1000.0);
                    let ppl: Vec<String> = c.people().iter().map(|p| {
                        let d = (p.x_m - hx).hypot(p.y_m - hy);
                        if k == 1 && d < 20.0 { *near_nights.entry(p.idx).or_default() += 1 }
                        format!("{}:{:.0}m:{:?}:door{:.1}m:at{:+.0},{:+.0}", p.idx, d, p.doing, p.x_m.hypot(p.y_m), p.x_m - hx, p.y_m - hy)
                    }).collect();
                    let wx = &c.s.w.weather;
                    println!("sleep day {day} doy {doy_n} {:02}:{mm:02} moon lit {:.2} up {:.0} {:.0} uW/m2 | cloud {} rain {} | {}", hh % 24, mo.lit, mo.up_deg, mo.uw_m2, wx.cloud, if wx.wet { wx.rain } else { 0 }, ppl.join(" "));
                }
            }
            println!("nights within 20 m of the hearth at 00:30, per villager: {near_nights:?} of {n}");
            return;
        }
        // FV_CAMP_AT=H1,H2,…: every villager's place and act at those hours of day 0.
        if let Ok(v) = std::env::var("FV_CAMP_AT") {
            let (hx, hy) = (c.hearth_m.0 as f32, c.hearth_m.1 as f32);
            for h in v.split(',').map(|t| t.parse::<f64>().unwrap()) {
                c.run_to(off + (h * 3600.0) as u64);
                let acts: std::collections::HashMap<usize, String> = c.acts().into_iter().collect();
                for p in c.people() { println!("{h:.2} h: person {} {:?} at ({:+.0},{:+.0}) m from the hearth, act {}", p.idx, p.doing, p.x_m - hx, p.y_m - hy, acts.get(&p.idx).cloned().unwrap_or_default()) }
            }
            return;
        }
        let (hx, hy) = (c.hearth_m.0 as f32, c.hearth_m.1 as f32);
        let mut prev: std::collections::HashMap<usize, String> = Default::default();
        let mut t = off + 5 * 3600;
        while t <= off + 7 * 86_400 + 10 * 3600 {
            c.run_to(t);
            let day = (t - off) / 86_400;
            let hour = ((t - off) % 86_400) as f64 / 3600.0;
            let pos: std::collections::HashMap<usize, (f32, f32)> = c.people().iter().map(|p| (p.idx, (p.x_m - hx, p.y_m - hy))).collect();
            for (i, act) in c.acts() {
                let Some(&(dx, dy)) = pos.get(&i) else { continue };
                let d = dx.hypot(dy);
                if let Some(old) = prev.get(&i) { if *old != act && d < 10.0 && (5.0..10.0).contains(&hour) {
                    println!("day {day} {:02}:{:02} person {i} at {d:.1} m ({dx:+.0},{dy:+.0}): {old} -> {act}", hour as u32, ((hour.fract()) * 60.0) as u32);
                } }
                prev.insert(i, act);
            }
            t += 240;
        }
        return;
    }
    if a.mode == "dies" {
        let look_name = match a.look { Look::Pixel => "B", Look::PixelBare => "B2", Look::PixelMin => "B3", Look::PixelMinBig => "B3plus", _ => "A" };
        dies::run(&dies::Spec { out: a.out.clone(), scale: a.scale, look: a.look, look_name: look_name.into(), side: a.size.min(96), nz: a.nz.min(48), seed: a.seed });
        return;
    }
    assert_eq!(a.mode, "year", "modes: `year` (the time-lapse and its real-time clips) and `dies`");
    std::fs::create_dir_all(&a.out).expect("make output directory");
    let started = Instant::now();

    // The wildlife lab, sized to cover the patch, at the run's start (midnight of start_doy).
    let tiles = a.wild_tiles.max(((a.size as f32 * C2CM) as i32 + TILE_CM - 1) / TILE_CM);
    let mut wild = WildSim::new(a.seed, tiles, tiles);
    // Start `wild_burn` days early; the minds live those days before the film.
    wild.tick = EPOCH + 365 * DAY + a.start_doy * DAY - a.wild_burn * DAY;
    let mut brain = fv_wildlife::brain::MindBrain::new();
    // The snow the animals feel: what the scene's weather lays (weather::Snowpack).
    let mut snowpack = if std::env::var("FV_RECORD_WEATHER").is_ok() { weather::Snowpack::recorded() } else { weather::Snowpack::new() };
    let (world, lay) = build(&a, &wild);
    if a.wildlife { wild.sw.open_edge = a.wild_edge; stock(&mut wild, a.size, lay.off_cm); brain.adopt(&wild); }
    let (nx, ny, nz) = (world.nx, world.ny, world.nz);
    let mut sim = Sim::new(world, Sky::afternoon());
    let mut flora = Flora::new(&sim, a.seed, a.start_doy);
    flora.climate = fv_plants::calendar::Climate::lyneham();
    flora.rot_on = a.rot;
    // WO25's advice for ~3.65 days a frame.
    flora.light_every = 7;
    flora.tree_light_every = 30;
    flora.light_ticks = 4;
    // With --trees DIR: grown trees from WO25's nursery (Grown files), placed
    // with Flora::transplant, booked as matter brought in: oaks at the wood
    // edge, birches by the hut and across the meadow. Otherwise saplings.
    let mut grown_note = String::new();
    if let (true, Some(dir)) = (a.plants, a.trees.as_ref()) {
        let load = |name: &str| fv_plants::nursery::Grown::decode_why(&std::fs::read(format!("{dir}/{name}")).unwrap_or_else(|e| panic!("read {dir}/{name}: {e}"))).unwrap_or_else(|e| panic!("{name}: {e}"));
        // WO25 lifts each tree twice: in midsummer (in leaf) and in late
        // winter (bare, to leaf out that spring). Start Nov to mid-Apr bare.
        let bare = if a.start_doy < 105 || a.start_doy >= 305 { "-bare" } else { "" };
        let (oak, birch) = (load(&format!("oak-{}y-s1{bare}.fvgrown", a.tree_years)), load(&format!("birch-{}y-s1{bare}.fvgrown", a.tree_years)));
        println!("trees: {}y{bare}", a.tree_years);
        // (Crowns reach ~3 m, so trees stand at least that far inside the patch.)
        let spots = [(0.10, 0.84, &oak), (0.26, 0.80, &oak), (0.14, 0.70, &oak), (0.92, 0.60, &birch), (0.58, 0.22, &birch), (0.80, 0.40, &birch)];
        let mut placed = 0;
        // A spot whose roots would meet stone or a neighbour's roots is
        // refused; then the tree is tried up to 60 cm aside.
        for &(fx, fy, g) in &spots {
            let (x, y) = ((a.size as f64 * fx) as i64, (a.size as f64 * fy) as i64);
            let mut why = None;
            for (dx, dy) in [(0, 0), (6, 0), (-6, 0), (0, 6), (0, -6), (6, 6), (-6, -6), (6, -6), (-6, 6)].map(|(dx, dy): (i64, i64)| (dx * S as i64, dy * S as i64)) {
                match flora.transplant_why(&mut sim, g, (x + dx) as usize, (y + dy) as usize) {
                    Ok(_) => { placed += 1; if dx != 0 || dy != 0 { println!("transplant at ({fx}, {fy}) moved ({dx}, {dy}) cells after {why:?}") } why = None; break }
                    Err(e) => why = Some(e),
                }
            }
            if let Some(e) = why { println!("transplant at ({fx}, {fy}) refused: {e:?}") }
        }
        match flora.transplant_why(&mut sim, &birch, lay.hut[0].saturating_sub(24 * S), lay.hut[1].saturating_sub(10 * S)) { Ok(_) => placed += 1, Err(e) => println!("transplant by the hut refused: {e:?}") }
        grown_note = format!(" (trees pre-grown {} years, {})", a.tree_years, a.trees_note);
        println!("{placed} grown trees transplanted at {:?}; hearth {:?}", flora.trees.iter().map(|t| (t.base[0], t.base[1])).collect::<Vec<_>>(), lay.hearth);
    } else if a.plants {
    // Saplings: two oaks and three birches, and a birch by the hut.
        for &(fx, fy, sp) in &[(0.12, 0.85, fv_plants::species::OAK), (0.2, 0.92, fv_plants::species::OAK), (0.85, 0.85, fv_plants::species::BIRCH), (0.9, 0.7, fv_plants::species::BIRCH), (0.62, 0.12, fv_plants::species::BIRCH)] {
            flora.plant_tree(&mut sim, (a.size as f64 * fx) as usize, (a.size as f64 * fy) as usize, sp);
        }
        flora.plant_tree(&mut sim, lay.hut[0] - 6 * S, lay.hut[1] + 24 * S, fv_plants::species::BIRCH);
    }
    // The mind-lab village (also the weather's source), its day 0 put on day of year 79.
    let mut camp = (a.villagers == "mind" || a.weather).then(|| camp::Camp::new(a.seed, (a.frames as f64 * a.days_per_frame) as u32 + 2));
    let camp_offset_s = ((a.start_doy + 365 - camp::DAY0_DOY) % 365) as u64 * 86_400;
    let mut rot = Rot::new();
    let mut live = BTreeMap::new();
    if a.rot { rot.adopt_all(&sim); if a.plants { hand_over(&flora, &mut rot, &sim, &mut live) } }
    // The fallen roe as a death (WO24's `Bodies::die`): a roe body placed
    // at the spot dies there, on the script (nothing in the world kills it),
    // its tissue laid as flesh where it stood, wearing its coat for fv-rot.
    let mut fallen: Option<fv_body::die::Death> = None;
    if a.roe == "body" {
        let mut deer = fv_body::Bodies::default();
        let (x, y) = (lay.carcass[0] + 7, lay.carcass[1] + 3);
        let gz = lay.ground[y * lay.n + x];
        let id = deer.place(x as i64, y as i64, gz as i64 + 1, fv_body::body::Build::DEER, &sim.world);
        let d = deer.die(id, &mut sim).expect("the roe's death was refused");
        let mut adopted = 0;
        for (c, coat) in d.flesh.iter().zip(&d.coats) {
            let at = [c[0] as usize, c[1] as usize, c[2] as usize];
            if a.rot && rot.adopt(&sim, at) { rot.set_coat(at, *coat); adopted += 1 }
        }
        println!("roe: died as a body (fv-body die), {} flesh cells, {adopted} taken by rot", d.flesh.len());
        fallen = Some(d);
    }
    exact(&sim, &wild, "start");
    // FV_COLUMN=X,Y: print the substances up each column within 3 cells of
    // (X, Y) in the start world, then stop (to find odd shapes in a frame).
    if let Ok(v) = std::env::var("FV_COLUMN") {
        let p: Vec<usize> = v.split(',').map(|t| t.parse().unwrap()).collect();
        let w = &sim.world;
        for y in p[1].saturating_sub(3)..=(p[1] + 3).min(w.ny - 1) { for x in p[0].saturating_sub(3)..=(p[0] + 3).min(w.nx - 1) {
            let col: Vec<String> = (0..w.nz).filter_map(|z| { let c = w.get(x, y, z); (c.substance != NONE).then(|| format!("{z}:{}", w.subs[c.substance as usize].name)) }).collect();
            let top = (0..w.nz).rev().find(|&z| w.get(x, y, z).substance != NONE).unwrap_or(0);
            println!("column ({x},{y}) top {top}: {}", col.iter().rev().take(6).cloned().collect::<Vec<_>>().join(" "));
        }}
        return;
    }

    // The whole patch, framed as record.rs's --focus world.
    // (or, with --centre, a close view of --view native pixels round that cell).
    let (native_w, native_h) = match a.centre { Some(_) => (a.view[0], a.view[1]), None => ((2 * (nx + ny) + 16) * 4 / 5, (nx + ny + nz + 24) * 4 / 5) };
    // (A clip draws with its own renderer; the year one is then a token size.)
    let (width, height) = if a.clip.is_some() { (64, 64) } else { ((native_w as u32 * a.scale).next_multiple_of(2), (native_h as u32 * a.scale).next_multiple_of(2)) };
    // The caption rule's sentence, fixed for the run, wrapped to the frame;
    // the band under the picture holds the date line and all of it.
    let who = match a.villagers.as_str() { "mind" => "villagers' plans (a separate sim)", "script" => "SCRIPTED villagers", _ => "" };
    let roe_note = if a.roe == "body" { " | scripted: the fallen roe's death (a deer's body that dies at the start; nothing kills it), its first days a hand-drawn picture over its cells" } else { " | placed by hand: the fallen roe (flesh cells)" };
    let rot_note = if a.rot { " | rot at each day's mean temperature, humidity and rain; no day and night swing" } else { "" };
    // On the record (FV_RECORD_WEATHER), which of the weather is recorded and which is a stand-in (lead, 27 Dec).
    let wx_note = if std::env::var("FV_RECORD_WEATHER").is_ok() { format!(" | weather: recorded at RAF Lyneham, {}-{}: day's warmth (lowest, highest), rain and snow, sunlight, snow lying; stand-ins: the wind (generated), the hours the rain falls in (spread by date), cloud (from the day's sunlight)", weather::record_year(a.start_doy as u64), weather::record_year(a.start_doy as u64 + (a.frames as f64 * a.days_per_frame as f64) as u64)) } else { " | weather: generated, not a record".to_string() };
    let line = format!("sim: ground, light, plants{grown_note}, rot, people's bodies | composited: {who}{}wildlife (a separate sim; some deaths a labelled stand-in for unmodelled predators){roe_note}{rot_note}{wx_note} | *overlay", if who.is_empty() { "" } else { ", " });
    let (kk, kk2) = (a.scale.max(1) as i32, (a.scale.max(1) as i32 * 2 / 3).max(1));
    // On screen, two short lines (lead, 27 Dec); the whole rule goes to the log for
    // the README. FV_LONG_CAPTION=1 puts it all back on screen.
    println!("caption (full, for the README): {line}");
    let short = format!("all simulated; people, animals and one deer's death added separately | falling rain and snow drawn on top, not simulated | weather: {}", if std::env::var("FV_RECORD_WEATHER").is_ok() { format!("{}-{} station record; wind and hour of rain are stand-ins", weather::record_year(a.start_doy as u64), weather::record_year(a.start_doy as u64 + (a.frames as f64 * a.days_per_frame as f64) as u64) % 100) } else { "generated, not a record".to_string() });
    let rule = wrap(if std::env::var("FV_LONG_CAPTION").is_ok() { &line } else { &short }, width as i32 - 8 * kk, kk2);
    let band = (14 * kk + 10 * kk2 * rule.len() as i32) as u32;
    let camera = match a.centre {
        Some([x, y]) => Camera { centre: [x as i32, y as i32, lay.g(x, y) as i32 + 6], scale: a.scale },
        None => Camera { centre: [nx as i32 / 2, ny as i32 / 2, lay.g(nx / 2, ny / 2) as i32 / 2], scale: a.scale },
    };
    let mut renderer = Renderer::new_headless(width, height).expect("GPU");
    renderer.set_figure_look(a.look);
    renderer.min_figure_px = 0.0;
    renderer.exposure.adapt = true;
    let info = renderer.device().adapter_info();
    let look_name = match a.look { Look::Pixel => "B", Look::PixelBare => "B2", Look::PixelMin => "B3", Look::PixelMinBig => "B3plus", _ => "A" };
    let tag = format!("showcase_year_s{}_f{}_look{look_name}{}{}", a.size, a.frames, a.centre.map_or(String::new(), |c| format!("_at{}-{}", c[0], c[1])), if a.render == [0, u32::MAX] { String::new() } else { format!("_r{}-{}", a.render[0], a.render[1].min(a.frames)) });
    let path = format!("{}/{tag}.mp4", a.out);
    println!("{nx}×{ny}×{nz} cells ({:.1} m), wildlife {tiles}×{tiles} tiles, {} animals; image {width}×{height}+{band}; GPU {} ({:?}); → {path}",
             a.size as f64 / scale::M2C64, wild.animals.len(), info.name, info.backend);
    let mut video = encoder(&path, width, height + band, a.fps);

    // FV_RECORD_WEATHER=1: the record's weather (lead, 27 Dec; for the film only), and its snow lying for the animals.
    let on_record = std::env::var("FV_RECORD_WEATHER").is_ok();
    let mut wx = if on_record { Weather::recorded() } else { Weather::new() };
    let (mut t_grow, mut t_rot, mut t_wild, mut t_light, mut t_draw, mut t_camp) = (0.0f64, 0.0f64, 0.0f64, 0.0f64, 0.0f64, 0.0f64);
    let mut clips = 0usize;
    let mut t_bodies = 0.0f64;
    let mut held: Option<(u64, fv_core::view::View, Sky)> = None;
    let mut held_light: Option<(u64, Sim, Sky)> = None;
    let mut lit_days = 0u32;
    let relight_leaves: Option<i64> = std::env::var("FV_RELIGHT_LEAVES").ok().and_then(|v| v.parse().ok());
    let (mut lit_leaf, mut relit_days) = (0i64, 0u32);
    let mut done_days = 0.0f64;
    let still_every = (a.frames / a.stills.max(1)).max(1);
    // A piece (--render FROM,TO) stops after its last frame; a clip after its frame.
    let last = if a.clip.is_some() { a.clip_frame + 1 } else { a.render[1].min(a.frames) };
    for f in 0..last {
        // Advance to this frame's day.
        let target = f as f64 * a.days_per_frame;
        let whole = (target.floor() - done_days.floor()) as u32;
        if whole > 0 {
            let first_day = flora.day;
            if a.plants {
                let t = Instant::now();
                if a.rot { flora.grow_days_with(&mut sim, whole, &mut rot) } else { flora.grow_days(&mut sim, whole) }
                t_grow += t.elapsed().as_secs_f64();
                exact(&sim, &wild, &format!("frame {f}, growth"));
            }
            if a.rot {
                let t = Instant::now();
                // Rot lives the same days the plants grew through: each day's
                // mean air, humidity and rain (WO22's weather in skips).
                rot.weather_ahead((first_day..first_day + whole as u64).map(|d| flora.weather_on_day(d)));
                rot.advance(&mut sim, whole as i64 * fv_rot::kin::DAY_MS);
                // New dead matter only: re-adopting a tracked cell restarts its rot
                // (WO22). Same as fv-wasm's adopt_new.
                { let w = &sim.world; for z in 0..w.nz { for y in 0..w.ny { for x in 0..w.nx {
                    let at = [x, y, z];
                    if !rot.patches.contains_key(&at) && Rot::dead_for_sure(&sim, at) { rot.adopt(&sim, at); }
                }}}}
                if a.plants { hand_over(&flora, &mut rot, &sim, &mut live) }
                rot.check(&sim).unwrap();
                t_rot += t.elapsed().as_secs_f64();
                exact(&sim, &wild, &format!("frame {f}, rot"));
            }
        }
        done_days = target;
        let day = target.floor() as u64;
        let doy = ((a.start_doy as u64 + day) % 365) as u32;
        // With several frames a day, the figures and weather move through the
        // working day (08:00–16:00) while the light, lit once at --hour, is held.
        let hour = if a.days_per_frame < 1.0 { 8.0 + 8.0 * (target - target.floor()) as f32 } else { a.hour };
        // Wildlife up to this frame's hour.
        if a.wildlife {
            let t = Instant::now();
            let want = EPOCH + 365 * DAY + a.start_doy * DAY + day as u32 * DAY + (hour / 24.0 * DAY as f32) as u32;
            while wild.tick < want { lay_snow(&mut wild, &mut snowpack, a.seed, a.start_doy); wild.step(&mut brain) }
            t_wild += t.elapsed().as_secs_f64();
        }
        let mut camp_note = String::new();
        if let Some(c) = camp.as_mut() {
            let t = Instant::now();
            c.run_to(camp_offset_s + day * 86_400 + (hour * 3600.0) as u64);
            t_camp += t.elapsed().as_secs_f64();
            // The region's weather, from the village's own sim.
            let m = &c.s.w.weather;
            let rec = wx.recorded;
            wx = Weather { block: m.block, wet: m.wet, rain: m.rain, wind_from: m.wind_from, wind: m.wind, cloud: m.cloud, snap: m.snap, recorded: rec, day: None, block_um: 0 };
            // On the record, all but the village's wind is the record's.
            if rec { wx.from_record(a.start_doy as u64 + day, ((hour / 3.0) as usize).min(7)) }
        } else if a.weather { wx.advance_to(a.seed, a.start_doy, day * 24 + hour as u64) }
        let air = wx.air_mc(doy, hour);
        if let (Some(name), true) = (a.clip.as_ref(), f == a.clip_frame) {
            // The real-time clip, from the year's world as it stands now.
            sim.sync();
            let sky = if a.weather { weather::sky_at(doy, hour, &wx, a.start_doy as u64 + day) } else { Sky::afternoon() };
            let mut radii = Vec::new();
            let mut actors = Vec::new();
            let mut walking_in = 0usize;
            if a.wildlife { actors.extend(wild_actors(&wild, &lay, &mut radii).0) }
            if let Some(c) = camp.as_mut() {
                // Mind-lab gives places only at its 240 s ticks. A walker is
                // set on the straight line from this tick's place to the next
                // tick's, `--clip-tick-at` seconds along it (0 = at this
                // tick's place), and walks the rest at the even pace that
                // covers the whole line in one tick (at most 1.8 m/s).
                let door = door_at(&lay);
                let prev: std::collections::HashMap<u64, [f32; 2]> = c.people().iter().map(|p| (1_000 + p.idx as u64, [door[0] + p.x_m * M2C, door[1] + p.y_m * M2C])).collect();
                let now = c.now_s();
                c.run_to(now + 240);
                let along = a.clip_tick_at as f32 / 240.0;
                let n = lay.n as f32;
                for mut x in village_actors(c, &lay, a.seed).0 {
                    let Some(&p0) = prev.get(&x.key) else { actors.push(x); continue };
                    let d = (x.at[0] - p0[0]).hypot(x.at[1] - p0[1]);
                    if d < M2C { actors.push(x); continue }
                    let at = [p0[0] + (x.at[0] - p0[0]) * along, p0[1] + (x.at[1] - p0[1]) * along];
                    if at[0] < 3.0 || at[1] < 3.0 || at[0] >= n - 3.0 || at[1] >= n - 3.0 { walking_in += 1; continue }
                    let pace = ((d * fv_core::substance::CELL_MM as f32 / 240.0) as i64).clamp(300, 1800) as u32;
                    x.goal = Some(x.at);
                    x.heading = (x.at[1] - p0[1]).atan2(x.at[0] - p0[0]);
                    x.at = at;
                    x.want = bodies::Want::Move(pace as _);
                    actors.push(x);
                }
            }
            let side = a.clip_side.min(a.size);
            // Between the hearth and the hut door, so both are in the fire's light.
            let centre = a.clip_centre.unwrap_or([lay.hearth[0] - 30 * S, lay.hearth[1]]);
            let corner = [centre[0].saturating_sub(side / 2).min(a.size - side), centre[1].saturating_sub(side / 2).min(a.size - side)];
            // The hearth's kindling and logs: dead wood within 3 cells of its middle.
            let mut light = Vec::new();
            for z in 0..sim.world.nz { for dy in 0..7 { for dx in 0..7 {
                let (x, y) = (lay.hearth[0] + dx - 3, lay.hearth[1] + dy - 3);
                if matches!(sim.world.get(x, y, z).substance, WOOD | KINDLING) { light.push([x, y, z]) }
            }}}
            let fire = name != "storm";
            // FV_WIND0=1: the clip in still air (the lead's plume check); the year keeps its weather.
            // The weather's wind is the 10 m wind (mind-lab's WIND_MEAN), and the sim box
            // blows it the same at every height. By default the clip blows the
            // wind 0.3 m up over grass instead, where a campfire's flame stands
            // (lead, 25 Dec): ln(0.3/0.03)/ln(10/0.03) = 0.40 of it, roughness
            // 3 cm. FV_WIND_10M=1 blows the full 10 m figure, as before.
            let (m10, ten) = (wx.wind_world_mm_s(), std::env::var("FV_WIND_10M").is_ok());
            let mut m = if ten { m10 } else { weather::near_ground(m10) };
            if std::env::var("FV_WIND0").is_ok() { m = Default::default() }
            println!("clip: wind {:?} mm/s (world axes){}; the weather's 10 m wind {:?} mm/s", m, if std::env::var("FV_WIND0").is_ok() { ", set to still air by FV_WIND0" } else if ten { ", the 10 m wind (FV_WIND_10M)" } else { ", the wind 0.3 m up over grass" }, m10);
            let snow = wx.snowing(doy, hour);
            // Under 5 % no falling overlay, as in the year film (lead, 27 Dec).
            let w8 = (a.weather && wx.wet && wx.rain >= 50).then(|| fv_render::weather::Weather { kind: if snow { fv_render::weather::Kind::Snow } else { fv_render::weather::Kind::Rain }, rate_mm_h: 0.5 + wx.rain as f32 / 1000.0 * 8.0, wind_mm_s: [m[0] as f32, m[1] as f32], cloud_permille: wx.cloud.clamp(0, 1000) as u16, flash: None });
            let dom = doy - MONTH_START[month(doy)] + 1;
            let look_name = match a.look { Look::Pixel => "B", Look::PixelBare => "B2", Look::PixelMin => "B3", Look::PixelMinBig => "B3plus", _ => "A" };
            println!("clip: {walking_in} walkers still outside the patch at the start (not placed)");
            // At night, the moon on screen with the other labels (lead, 25 Dec): its age, true height and light.
            let moon_note = if (hour < 6.0 || hour >= 19.0) && a.weather {
                let mo = weather::moon(a.start_doy as u64 + day, hour, wx.cloud as f64 / 1000.0);
                if mo.uw_m2 > 0.0 { format!(" | moon: as it was on this date in {}, {:.0} % lit, {:.0} degrees up, {:.0} uW/m2 after cloud{}", weather::record_year(a.start_doy as u64 + day), mo.lit * 100.0, mo.up_deg, mo.uw_m2, if std::env::var("FV_RECORD_WEATHER").is_ok() { "; the weather is that day's record (wind and the rain's hours are stand-ins)" } else { "; the weather is simulated, not that year's" }) }
                else { format!(" | moon: below the horizon ({:.0} degrees)", mo.up_deg) }
            } else { String::new() };
            let night_note = format!("{}{moon_note}", if hour < 6.0 || hour >= 19.0 { " | view: the fire's simulated light pooled by distance, energy kept" } else { "" });
            let twig_note = format!("{}{}", "", if std::env::var("FV_WIND0").is_ok() { " | wind: set to still air, not the day's weather" } else if std::env::var("FV_WIND_10M").is_ok() { " | wind: the day's 10 m wind, blown at every height" } else { " | wind: the day's wind as it blows 0.3 m over grass, at every height" }) + if std::env::var("FV_HEARTH").as_deref() == Ok("stack") { " | hearth: a test fire 0.3 m across" } else { "" };
            // Falling rain or snow is drawn on top of the picture (lead, 28 Dec: any
            // frame with it says so in words).
            let falling_note = match &w8 { Some(w) => format!(" | {} drawn on top from the {} weather, not simulated", if matches!(w.kind, fv_render::weather::Kind::Snow) { "snow" } else { "rain" }, if std::env::var("FV_RECORD_WEATHER").is_ok() { "recorded" } else { "generated" }), None => String::new() };
            let cap2 = format!("{}, a {:.1} m window | sim: ground, light, air, fire, plants (not growing in the clip), people's bodies | composited: villagers' plans and wildlife, from separate sims; walkers go straight between planned places at an even pace{night_note}{twig_note} | *overlay", if a.clip_speed > 1 { format!("{}x real time (world time shown)", a.clip_speed) } else { "real time".to_string() }, a.clip_side.min(a.size) as f32 / 10.0);
            // On screen, one short line (lead, 27 Dec); the whole caption goes to the
            // log, for the video's README row. FV_LONG_CAPTION=1 puts it all on screen.
            println!("caption (full, for the README): {cap2}{falling_note}");
            let night = hour < 6.0 || hour >= 19.0;
            // Night clips name their weather on screen: the moon is that year's, the weather may not be.
            let wx_gen = if std::env::var("FV_RECORD_WEATHER").is_ok() { "" } else { ", weather generated" };
            let cap_short = if std::env::var("FV_LONG_CAPTION").is_ok() { cap2.clone() } else { format!("all simulated; people and animals added from separate runs{}{}{}", if actors.iter().any(|x| x.goal.is_some()) { " | paths simplified" } else { "" }, if night { format!("{} | fire lit by a scripted flame, then burns on its own{}", if actors.is_empty() { "" } else { " | people's places from their plans, bodies simulated" }, if moon_note.contains("as it was") { format!(" | moon as on this night in {}{}", weather::record_year(a.start_doy as u64 + day), wx_gen) } else if moon_note.is_empty() { if wx_gen.is_empty() { String::new() } else { " | weather generated".to_string() } } else { format!(" | no moon up{}", wx_gen) }) } else { String::new() }, if std::env::var("FV_HEARTH").as_deref() == Ok("stack") { " | compact hearth 0.3 m" } else { "" }) } + &falling_note;
            // WO25's look for the plants in the window (grass by live share,
            // the season's leaves), moved into window cells.
            let foliage: Vec<fv_draw::Leafy> = if a.plants { fv_plants::foliage::leafy(&flora, &sim).into_iter().filter_map(|mut l| {
                let (x, y) = (l.at[0] - corner[0] as i32, l.at[1] - corner[1] as i32);
                if x < 0 || y < 0 || x >= side as i32 || y >= side as i32 { return None }
                l.at = [x, y, l.at[2]]; Some(l)
            }).collect() } else { Vec::new() };
            let twigs: Vec<fv_draw::Twig> = if a.plants { fv_plants::foliage::twigs(&flora, &sim).into_iter().filter_map(|mut t| {
                let (x, y) = (t.at[0] - corner[0] as i32, t.at[1] - corner[1] as i32);
                if x < 0 || y < 0 || x >= side as i32 || y >= side as i32 { return None }
                t.at = [x, y, t.at[2]]; Some(t)
            }).collect() } else { Vec::new() };
            clip::run(&sim.world, clip::Spec {
                name: format!("showcase_clip_{name}_d{day}_h{:02}_look{look_name}", hour as u32), out: a.out.clone(), corner, side, sky, wind_mm_s: m, weather: w8,
                // FV_CLIP_NOFIRE=1: the hearth is never lit (WO28's moon-versus-fire light check).
                light: if fire && std::env::var("FV_CLIP_NOFIRE").is_err() { light } else { Vec::new() }, preroll: a.clip_preroll, seconds: a.clip_seconds, speed: a.clip_speed.max(1), scale: a.scale, view: a.view, centre, look: a.look, radii, actors,
                caption: format!("{} {}  {:02}:{:02}  {:+.0}C", dom, MONTHS[month(doy)], hour as u32, (hour.fract() * 60.0) as u32, air as f32 / 1000.0),
                caption2: &cap_short,
                foliage,
                twigs,
            });
            println!("command: {}", a.cmd);
            return;
        }
        // Frames outside --render FROM,TO only advance the slow clocks (to
        // resume a long film in pieces: the run is deterministic).
        // (In clip mode no time-lapse frame is drawn: the frames before the clip only advance the clocks.)
        if f < a.render[0] || f >= a.render[1] || a.clip.is_some() {
            // FV_SCAN=1: say who of the village is near the hearth now (to pick clip times).
            if std::env::var("FV_SCAN").is_ok() { if let Some(c) = camp.as_ref() {
                let door = door_at(&lay);
                let _ = door;
                let (hx, hy) = (c.hearth_m.0 as f32, c.hearth_m.1 as f32);
                let near: Vec<String> = c.people().iter().filter_map(|p| { let d = ((p.x_m - hx).powi(2) + (p.y_m - hy).powi(2)).sqrt(); (d < 8.0).then(|| format!("{}:{:?}@{d:.1}m({:+.1},{:+.1})", p.idx, p.doing, p.x_m - hx, p.y_m - hy)) }).collect();
                println!("scan frame {f} day {day} {:02}:{:02}: {} within 8 m of mind-lab's hearth {}", hour as u32, (hour.fract() * 60.0) as u32, near.len(), near.join(" "));
            } }
            if f % 10 == 0 {
                let live_pm = { let cols: Vec<i64> = flora.columns.iter().filter(|c| c.has_grass(&sim.world)).map(|c| c.live(&sim.world)).collect(); if cols.is_empty() { 0 } else { cols.iter().sum::<i64>() / cols.len() as i64 } };
                println!("frame {f:4} day {day:3} doy {doy} (not drawn) | grass {} g (live {live_pm} ‰), {} grass columns, trees {} | roe/hare/fox {}/{}/{} | {:.0} s", flora.grass_mass(&sim) / 1_000_000,
                    flora.columns.iter().filter(|c| c.has_grass(&sim.world)).count(), flora.trees.len(), wild.count(ROE_I), wild.count(HARE_I), wild.count(FOX_I), started.elapsed().as_secs_f64());
            }
            continue;
        }
        // Light a copy for a few ticks (the run stays on the slow clocks): once
        // every --light-every days, at --hour. Each day's picture is the run's
        // own world under that held light, so the plants show every day's growth.
        let t = Instant::now();
        let period = day / a.light_every.max(1) as u64;
        // FV_RELIGHT_LEAVES=P: also light afresh when the leaves' mass has
        // changed by more than P per mille since the last lighting, so new
        // leaves aren't drawn dark under a light lit before they grew (lead, 25 Dec).
        let leaf_change = relight_leaves.map_or(false, |p| {
            let now = leaf_mass(&sim.world);
            let then = lit_leaf.max(1);
            (now - lit_leaf).abs() * 1000 > then * p
        });
        if leaf_change || held_light.as_ref().is_none_or(|h: &(u64, Sim, Sky)| h.0 != period) {
            let now_leaf = leaf_mass(&sim.world);
            if leaf_change { relit_days += 1; println!("relit day {day} ({} {}) for a leaf change: leaves {} g at the last lighting, {} g now", doy - MONTH_START[month(doy)] + 1, MONTHS[month(doy)], lit_leaf / 1_000_000, now_leaf / 1_000_000) }
            lit_leaf = now_leaf;
            let sky = if a.weather { weather::sky_at(doy, a.hour, &wx, a.start_doy as u64 + day) } else { Sky::afternoon() };
            sim.sync();
            let mut lit = Sim::new(sim.world.clone(), sky);
            if a.weather { lit.flow.wind_mean = if std::env::var("FV_WIND_10M").is_ok() { wx.wind_world_mm_s() } else { weather::near_ground(wx.wind_world_mm_s()) } }
            // A low sun gets one more tick to settle (the lead asked, 21:37; the
            // December "diagonal" turned out to be the terrain's own shadow).
            let low = -sky.sun_dir[2] < 22_400 && sky.sun_w_m2 > 0;
            let ticks = if low { a.light_ticks + 1 } else { a.light_ticks };
            for _ in 0..ticks { lit.step() }
            held_light = Some((period, lit, sky));
            lit_days += 1;
        }
        if held.as_ref().is_none_or(|h: &(u64, fv_core::view::View, Sky)| h.0 != day) {
            sim.sync();
            let hl = held_light.as_ref().unwrap();
            let mut viewer = Viewer::new();
            held = Some((day, viewer.view(&sim.world, &hl.1.light), hl.2));
        }
        let h = held.as_ref().unwrap();
        let (view, sky) = (&h.1, h.2);
        t_light += t.elapsed().as_secs_f64();
        let t = Instant::now();
        let mut figures = Vec::new();
        // Every body simulated by fv-body in a local window of this frame's world.
        let mut actors = Vec::new();
        let mut wild_left = 0;
        if a.wildlife {
            renderer.clear_figure_radii();
            let mut radii = Vec::new();
            let (v, left) = wild_actors(&wild, &lay, &mut radii);
            for (id, r) in radii { renderer.set_figure_radii(id, Some(r)) }
            wild_left = left;
            actors.extend(v);
        }
        match (a.villagers.as_str(), camp.as_ref()) {
            ("mind", Some(c)) => { let (v, inside, away, left) = village_actors(c, &lay, a.seed); let _ = left; camp_note = format!("village: {} drawn, {inside} in the hut, {away} out of frame", v.len()); actors.extend(v) }
            ("script", _) => figures.extend(villagers(&lay, day, hour, a.seed)),
            _ => {}
        }
        let tb = Instant::now();
        figures.extend(bodies::simulate(&sim.world, sky, &actors, a.body_ticks, f as u64 * 1_000));
        t_bodies += tb.elapsed().as_secs_f64();
        if std::env::var("FV_SHOW_ANIMALS").is_ok() { for g in &figures { println!("frame {f}: figure {} {:?} at ({:.0}, {:.0}, {:.0})", g.id, g.plan, g.at[0], g.at[1], g.at[2]) } }
        if wild_left > 0 { camp_note += &format!("; {wild_left} lab carcasses/birds not drawn") }
        let clip = clipped(&figures, &sim.world);
        if clip > 0 { clips += clip; println!("frame {f}: {clip} figure(s) clipping solid matter") }
        let covers = if a.rot { rot.covers(&sim) } else { Vec::new() };
        // The fallen roe's picture over its cells, while it can be told (WO30).
        if let Some(d) = fallen.as_ref().filter(|_| a.rot) {
            let state: Vec<(u8, u8)> = d.flesh.iter().map(|c| (rot.rot_state(c.map(|v| v as usize)).map_or(0, |s| s.fur), covers.iter().find(|v| v.at == c.map(|v| v as i32)).map_or(0, |v| v.wet))).collect();
            figures.extend(fv_body::lying::figure(d, state));
        }
        renderer.set_sky(&sky);
        renderer.exposure.sky_w_m2 = Some((sky.sun_w_m2 + sky.sky_w_m2) as f32);
        renderer.sky_light_w_m2 = Some(sky.sky_w_m2 as f32);
        // WO25's own view of the plants: grass by live share, autumn leaves, litter.
        let (leafy, twigs) = if a.plants { fv_plants::foliage::looks(&flora, &sim) } else { Default::default() };
        // FV_CANOPY=1: is a dark canopy its leaf colour or its light? Light
        // arriving (green band, W/m²) at tree leaf cells, open (air above) or
        // inside the crown, against the open grass tops; and the leaf look.
        if std::env::var("FV_CANOPY").is_ok() {
            let (vx, vy, vz) = (view.nx as i32, view.ny as i32, view.nz as i32);
            let vat = |p: [i32; 3]| -> Option<&fv_core::view::ViewCell> { let q = [p[0] - view.at[0], p[1] - view.at[1], p[2] - view.at[2]]; (q[0] >= 0 && q[1] >= 0 && q[2] >= 0 && q[0] < vx && q[1] < vy && q[2] < vz).then(|| &view.cells[((q[2] * vy + q[1]) * vx + q[0]) as usize]) };
            let (mut open, mut inner, mut grass) = ((0f64, 0usize, 0f64, 0f64), (0f64, 0usize), (0f64, 0usize));
            for l in &leafy {
                let g = (l.at[2] as usize) <= lay.ground[l.at[1] as usize * lay.n + l.at[0] as usize] + 2;
                let Some(c) = vat(l.at) else { continue };
                let above_air = vat([l.at[0], l.at[1], l.at[2] + 1]).map_or(true, |u| u.substance == NONE);
                if g { if above_air { grass.0 += c.light[1] as f64; grass.1 += 1 } }
                else if above_air { open.0 += c.light[1] as f64; open.1 += 1; open.2 += l.hue as f64; open.3 += l.fill as f64 }
                else { inner.0 += c.light[1] as f64; inner.1 += 1 }
            }
            let m = |s: f64, n: usize| if n > 0 { s / n as f64 } else { 0.0 };
            println!("canopy frame {f}: tree leaves open-topped {} cells, light {:.1} W/m², hue {:.0}, fill {:.0}; inside the crown {} cells, light {:.1}; open grass tops {} cells, light {:.1}; sky {:.0} + sun {:.0} W/m²",
                open.1, m(open.0, open.1), m(open.2, open.1), m(open.3, open.1), inner.1, m(inner.0, inner.1), grass.1, m(grass.0, grass.1), sky.sky_w_m2, sky.sun_w_m2);
        }
        let wind = if a.weather { let m = wx.wind_world_mm_s(); fv_draw::Wind { xy: [m[0] as f32 / 1000.0, m[1] as f32 / 1000.0], gust: 0.3 } } else { fv_draw::Wind::default() };
        // The snow lying (view only, never in the sim's cells): the pack's
        // depth, from its water at lay_snow's density, 250 kg/m³ (4 mm of
        // snow a mm of water; `Snowpack::depth_mm`). Measured densities run
        // from about 100 kg/m³ for new snow to 200–300 settled (Paterson,
        // The Physics of Glaciers, 3rd ed. 1994, table 2.1), so this is
        // settled snow, as the animals feel it.
        let snow = if a.wildlife { fv_draw::Snow::even(snowpack.depth_mm().round().min(u16::MAX as f64) as u16, snowpack.crust) } else { fv_draw::Snow::default() };
        renderer.set_living(Living { tick: f as u64, figures, covers, foliage: leafy, twigs, wind, snow });
        let mut px = renderer.render(&view, &camera);
        let snow = wx.snowing(doy, hour);
        if a.weather {
            // WO28's falling-weather overlay (view only, labelled): mind-lab's rain and cloud, snow below 1 °C.
            let m = wx.wind_world_mm_s();
            // Under 5 % the falling overlay isn't drawn (lead, 27 Dec: a light drizzle's
            // dots read as noise over a dark frame); the caption still names the rain.
            let rate = if wx.wet && wx.rain >= 50 { 0.5 + wx.rain as f32 / 1000.0 * 8.0 } else { 0.0 };
            let w8 = fv_render::weather::Weather { kind: if snow { fv_render::weather::Kind::Snow } else { fv_render::weather::Kind::Rain }, rate_mm_h: rate, wind_mm_s: [m[0] as f32, m[1] as f32], cloud_permille: wx.cloud.clamp(0, 1000) as u16, flash: None };
            let cam = fv_render::Camera { centre: camera.centre, scale: camera.scale };
            fv_render::weather::overlay(&mut px, width, height, &cam, &w8, f as f64 / a.fps as f64);
        }
        // Caption band under the picture.
        let mut img = vec![0u8; (width * (height + band) * 4) as usize];
        img[..px.len()].copy_from_slice(&px);
        for p in img[px.len()..].chunks_mut(4) { p.copy_from_slice(&[14, 14, 18, 255]) }
        let k = a.scale.max(1) as i32;
        let mut c = fv_render::layers::Canvas { w: width, h: height + band, px: img };
        let dom = doy - MONTH_START[month(doy)] + 1;
        let wtxt = if !a.weather { "weather off".to_string() } else if wx.wet { format!("{} {}%  wind {:.1} m/s at 10 m", if snow { "snow" } else { "rain" }, wx.rain / 10, wx.wind as f32 / 10.0) } else { format!("cloud {}%  wind {:.1} m/s at 10 m", wx.cloud / 10, wx.wind as f32 / 10.0) }
            + &if a.wildlife && snowpack.depth_mm() >= 5.0 { format!("  snow {:.0} cm deep ({})", snowpack.depth_mm() / 10.0, if std::env::var("FV_RECORD_WEATHER").is_ok() { "recorded, not simulated" } else { "a stand-in, not simulated" }) } else { String::new() };
        let cap = format!("{} {}  {:02}:{:02}  {:+.0}C  {wtxt}{}", dom, MONTHS[month(doy)], hour as u32, ((hour.fract()) * 60.0) as u32, air as f32 / 1000.0, if a.days_per_frame < 1.0 || a.light_every > 1 { format!("  (lit at {:02}:00{})", a.hour as u32, if a.light_every > 1 { format!(", light held {} days{}", a.light_every, if relight_leaves.is_some() { " or till leaves change" } else { "" }) } else { ", held for the day".into() }) } else { String::new() });
        c.text(4 * k, height as i32 + 3 * k, &format!("{cap}{}", if renderer.stats.adapted { "  exposure adapted" } else { "" }), [235, 235, 235], k);
// The caption rule: what is simulated, scripted, composited or overlaid.
        // The caption rule: the whole sentence on screen, wrapped at its bars.
        let k2 = (k * 2 / 3).max(1);
        for (i, part) in rule.iter().enumerate() { c.text(4 * k, height as i32 + 13 * k + 10 * k2 * i as i32, part, [150, 150, 150], k2) }
        video.stdin.as_mut().unwrap().write_all(&c.px).expect("write to ffmpeg");
        if f % still_every == 0 || f + 1 == a.frames {
            write_png(&format!("{}/{tag}-t{:04}-{}{}.png", a.out, f, dom, MONTHS[month(doy)]), width, height + band, &c.px);
        }
        // FV_PROBE_FRAME=F (lead, 25 Dec): at frame F, (1) list what lies on
        // and round the hut's roof, and (2) draw the frame again lit with the
        // sun from the opposite side (a test still, labelled): real shadows and
        // relief move with the sun; a pattern in the light or the dither doesn't.
        if std::env::var("FV_PROBE_FRAME").ok().and_then(|v| v.parse::<u32>().ok()) == Some(f) {
            let w = &sim.world;
            let (hx, hy) = (lay.hut[0], lay.hut[1]);
            let roof = (0..w.nz).rev().find(|&z| w.get(hx + 12, hy + 10, z).substance == WOOD).unwrap_or(0);
            for z in roof..(roof + 4).min(w.nz) {
                let mut n: std::collections::BTreeMap<String, (usize, i64)> = Default::default();
                for y in hy.saturating_sub(6)..(hy + 26).min(w.ny) { for x in hx.saturating_sub(6)..(hx + 30).min(w.nx) {
                    let c = w.get(x, y, z);
                    if c.substance != NONE { let e = n.entry(w.subs[c.substance as usize].name.to_string()).or_default(); e.0 += 1; e.1 += c.solid.iter().map(|m| m.0).sum::<i64>() + c.water.0 }
                }}
                println!("probe frame {f} ({dom} {}): hut roof z {roof}, level z {z} round the hut: {}", MONTHS[month(doy)], n.iter().map(|(k, v)| format!("{k} {} cells {} g", v.0, v.1 / 1_000_000)).collect::<Vec<_>>().join(", "));
            }
            // Two fresh test stills with the same sky, the sun as it is and from
            // the opposite side, so the pair differs only in the sun's side.
            for (label, sign) in [("sun-as-is", 1i64), ("sun-mirrored", -1i64)] {
                let mut s2 = sky;
                s2.sun_dir = [sign * sky.sun_dir[0], sign * sky.sun_dir[1], sky.sun_dir[2]];
                sim.sync();
                let mut lit = Sim::new(sim.world.clone(), s2);
                if a.weather { lit.flow.wind_mean = if std::env::var("FV_WIND_10M").is_ok() { wx.wind_world_mm_s() } else { weather::near_ground(wx.wind_world_mm_s()) } }
                for _ in 0..a.light_ticks + 1 { lit.step() }
                let v2 = Viewer::new().view(&sim.world, &lit.light);
                renderer.set_sky(&s2);
                let px2 = renderer.render(&v2, &camera);
                renderer.set_sky(&sky);
                let mut img = vec![0u8; (width * (height + band) * 4) as usize];
                img[..px2.len()].copy_from_slice(&px2);
                for p in img[px2.len()..].chunks_mut(4) { p.copy_from_slice(&[14, 14, 18, 255]) }
                let mut c2 = fv_render::layers::Canvas { w: width, h: height + band, px: img };
                let what = if sign > 0 { "lit afresh, the sun as it is" } else { "lit afresh with the sun from the opposite side" };
                c2.text(4 * k, height as i32 + 3 * k, &format!("{} {}  TEST STILL: the same world {what}; no weather overlay", dom, MONTHS[month(doy)]), [235, 200, 120], k);
                write_png(&format!("{}/{tag}-t{:04}-{}{}-{label}.png", a.out, f, dom, MONTHS[month(doy)]), width, height + band, &c2.px);
            }
            println!("probe frame {f}: wrote the two test stills (sun as is, sun mirrored)");
        }
        t_draw += t.elapsed().as_secs_f64();
        if f % 10 == 0 || f + 1 == a.frames {
            let live_pm = { let cols: Vec<i64> = flora.columns.iter().filter(|c| c.has_grass(&sim.world)).map(|c| c.live(&sim.world)).collect(); if cols.is_empty() { 0 } else { cols.iter().sum::<i64>() / cols.len() as i64 } };
            // The fallen roe: flesh cells left, their mass, and fv-rot's stage.
            let roe_note = {
                let w = &sim.world;
                let fid = w.subs.iter().position(|x| x.name == "flesh").map(|i| i as u8);
                let (mut n, mut ug) = (0usize, 0i64);
                if let Some(fid) = fid { for c in &w.cells { if c.substance == fid { n += 1; ug += c.solid_mass().0 } } }
                // The hut: wood cells left in its box, and their mass.
                let (mut hn, mut hg) = (0usize, 0i64);
                for z in 0..w.nz { for y in lay.hut[1]..lay.hut[1] + HUT_Y { for x in lay.hut[0]..lay.hut[0] + HUT_X {
                    let c = w.get(x, y, z); if c.substance == WOOD { hn += 1; hg += c.solid_mass().0 }
                }}}
                format!("flesh cells {n} ({} g), hut wood cells {hn} ({} kg)", ug / 1_000_000, hg / 1_000_000_000)
            };
            println!("frame {f:4} day {day:3} {cap} | trees {} grass {} g (live {live_pm} ‰), {camp_note} | {roe_note} | rot patches {}, roe/hare/fox {}/{}/{} (lab: births {:?} deaths {:?} left {:?}) | {:.0} s", flora.trees.len(), flora.grass_mass(&sim) / 1_000_000,
                     rot.patches.len(), wild.count(ROE_I), wild.count(HARE_I), wild.count(FOX_I), wild.stats.births, wild.stats.deaths, wild.stats.left, started.elapsed().as_secs_f64());
        }
    }
    drop(video.stdin.take());
    assert!(video.wait().expect("ffmpeg").success(), "ffmpeg failed");
    exact(&sim, &wild, "end");
    let days = (done_days.floor()).max(1.0);
    println!("{path}");
    println!("books exact (engine and wildlife); engine hash {:016x}, wildlife hash {:016x}", sim.hash(), wild.state_hash());
    println!("wall {:.0} s for {} frames, {:.0} simulated days. Per simulated day: growth {:.2} s, rot {:.2} s, wildlife {:.2} s, village {:.2} s. Per frame: light {:.2} s, bodies {:.2} s, draw+encode {:.2} s",
             started.elapsed().as_secs_f64(), a.frames, days, t_grow / days, t_rot / days, t_wild / days, t_camp / days, t_light / a.frames as f64, t_bodies / a.frames as f64, t_draw / a.frames as f64);
    println!("clipping: {clips} figure-frames in solid matter; lit {lit_days} distinct days ({relit_days} of them relit for a leaf change)");
    if let Some(c) = &camp { println!("village: mode {} ({}), {} people alive, hash {:016x}", camp::ARM, c.mode.len(), c.people().len(), c.s.state_hash()) }
    println!("command: {}", a.cmd);
}

#[cfg(test)]
mod snow_tests {
    use super::*;

    /// A snowy day in the scene's weather reaches the animals, and a day with
    /// none tells them none (lead, 25 Dec).
    #[test]
    fn a_snowy_day_in_the_showcase_reaches_the_animals() {
        // The first winter day of seed 1's weather with snow lying, from 1 Nov.
        let (seed, start) = (1u64, 305u32);
        let mut probe = weather::Snowpack::new();
        let day = (0..150u64).find(|&d| probe.at_day(seed, start, d).0 >= 1).expect("seed 1 has snow lying in its first winter");
        let (cm, crust) = { let mut p = weather::Snowpack::new(); p.at_day(seed, start, day) };
        let mut wild = WildSim::new(seed, 4, 4);
        let base = EPOCH + 365 * DAY + start * DAY;
        let mut snow = weather::Snowpack::new();
        wild.tick = base + day as u32 * DAY;
        lay_snow(&mut wild, &mut snow, seed, start);
        assert_eq!(wild.sw.winter, fv_wildlife::climate::Winter::Given(fv_wildlife::climate::Snow { cm, crust }));
        // The day before the snow, none.
        let mut wild = WildSim::new(seed, 4, 4);
        let mut snow = weather::Snowpack::new();
        wild.tick = base + (day as u32 - 1) * DAY;
        lay_snow(&mut wild, &mut snow, seed, start);
        assert_eq!(wild.sw.winter, fv_wildlife::climate::Winter::Given(fv_wildlife::climate::Snow { cm: 0, crust: false }));
    }
}

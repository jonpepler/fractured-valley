//! **Film a valley of minds through fv-render (WO28's GPU renderer).** The GPU twin of
//! `examples/record.rs --minds`: loads a run saved by `save::save_run` (each animal driven by its
//! own mind, `brain::MindBrain`), steps it with the minds to tick `--at`, and films `--seconds` of
//! it with the camera following the animal `--follow`. Figures come from `fv_wildlife::draw`
//! (`figures`, `carry_facing`), blended between ticks like the CPU recorder, and are drawn by
//! `fv_render::Renderer::set_living` over an fv-core world of the ground round the camera.
//!
//!   VK_ICD_FILENAMES=/usr/share/vulkan/icd.d/lvp_icd.json \
//!   cargo run --release --bin render_minds -- --minds RUN.bin --at T --follow ID --scene NAME
//!       [--seconds N] [--fps N] [--frames-per-tick N] [--scale N] [--size WxH] [--title TEXT]
//!       [--wind M/S] [--again] [--out FILE]
//!
//! (from `spikes/wildlife/render`, its own crate so the wildlife library's tests never build wgpu).
//!
//! **The ground** is built the way WO28's `living` example builds its field: 4 cells of soil and
//! a cell of grass on top (feet at z = 4), flat. The valley's tile heights are left out (they span
//! kilometres; the sim is 2D). What grows there is a stand-in from the tile's habitat (8 m tiles,
//! edges blurred with noise): meadow and open ground are grass (open ground patchier), scrub is
//! grass with bushes (leaf cells to ~0.9 m), wood is bare soil and litter with patchy grass,
//! bushes, and tree trunks **cut off at 1.5 m**, a few metres apart, so neither canopy nor trunks hide
//! the animals from the iso camera too much; water is a dip of bare soil. Bushes and trunks are placed by a hash of their place
//! in the valley, so they stay put when the window moves; the sim doesn't know about them (an
//! animal can stand in a bush). The window is `WIN` cells square round the camera and is rebuilt
//! (fv-core's packet light alone run 10 ticks over it, averaged as `Viewer` does: the ground
//! doesn't change, so no full `fv_core::sim::Sim` is stepped) when the camera nears its edge.
//!
//! **Light:** fv-core's afternoon sky by day, the moon sky at night (picked from the clip's first
//! tick by the same day-length rule the CPU recorder uses); the wildlife sim has no light.
//! **Text** (burnt in with ffmpeg's `ass` filter), as `record --minds`: date and time, the
//! followed animal's species, id, sex, age, intent and habitat, its mind's last `why`, and the
//! other animal of a chase. A yellow marker is over the followed animal, red over the other.
//! Written to `…/videos/wildlife/wildlife-render_minds_<--scene>.mp4` unless `--out`.
//! View only: nothing flows back into either simulation.
//!
//! **Bodies:** roe, hare and fox are posed every frame on their measured builds
//! (`fv_wildlife::draw::joints`, fv-draw's `pose_built`) on the flat ground, with their own limb
//! thickness (`draw::radii`, given to `Renderer::set_figure_radii`); the great tit is posed by the
//! renderer.
//!
//! **A pounce** (a fox hunting voles, illustrated: `draw::mousing`): the camera moves over to where
//! it will leap and holds still; `--again` shows the leap once more at half speed, labelled.
//!
//! **`--lineup`:** no run is loaded. A still of an adult roe doe, vixen and hare side by side on
//! a stand-in meadow, standing (back row) and mid-stride walking (front row), labelled with the
//! withers height measured off each posed body, written to `--out` (PNG).

use fv_core::cell::Cell;
use fv_core::rad::Sky;
use fv_core::substance::*;
use fv_core::view::{View, Viewer};
use fv_draw::{Figure, Hint, Living, Plan, Wind};
use fv_render::{Camera, Renderer};
use fv_wildlife::body::{Food, Intent};
use fv_wildlife::brain::MindBrain;
use fv_wildlife::draw::{self, ground_cm, CELL_CM};
use fv_wildlife::save::load_run;
use fv_wildlife::sim::{Sim, EPOCH};
use fv_wildlife::species::*;
use fv_wildlife::units::*;
use fv_wildlife::world::Habitat;
use std::collections::HashMap;
use std::io::Write;
use std::process::{Command, Stdio};
use std::time::Instant;

/// The ground window: cells square round the camera, and its height.
const WIN: usize = 240;
const NZ: usize = 32;
/// Feet stand here (the grass cell's bottom), as in WO28's `living` example.
const GROUND: f32 = 4.0;
/// Ticks of fv-core light before the first frame of a window.
const WARM: usize = 10;

struct Args {
    minds: String, at: u32, follow: u32, scene: String, seconds: u32, fps: u32, fpt: u32, scale: u32,
    size: (u32, u32), title: String, out: Option<String>, wind: f32, cmd: String, lineup: bool, again: bool,
}

/// Over a pounce shown once more.
const AGAIN: &str = "AGAIN, AT HALF SPEED";

fn args() -> Args {
    let mut a = Args { minds: String::new(), at: 0, follow: u32::MAX, scene: "scene".into(), seconds: 12, fps: 10, fpt: 6, scale: 3,
        size: (960, 540), title: String::new(), out: None, wind: 1.5, cmd: String::new(), lineup: false, again: false };
    let raw: Vec<String> = std::env::args().skip(1).collect();
    a.cmd = format!("cargo run --release --bin render_minds -- {}", raw.iter().map(|s| if s.contains(' ') { format!("'{s}'") } else { s.clone() }).collect::<Vec<_>>().join(" "));
    let mut i = 0;
    while i < raw.len() {
        let v = raw.get(i + 1).cloned().unwrap_or_default();
        match raw[i].as_str() {
            "--minds" => a.minds = v,
            "--at" => a.at = v.parse().expect("--at TICK"),
            "--follow" => a.follow = v.parse().expect("--follow ID"),
            "--scene" => a.scene = v,
            "--seconds" => a.seconds = v.parse().expect("--seconds N"),
            "--fps" => a.fps = v.parse().expect("--fps N"),
            "--frames-per-tick" => a.fpt = v.parse::<u32>().expect("--frames-per-tick N").max(1),
            "--scale" => a.scale = v.parse::<u32>().expect("--scale N").max(1),
            "--size" => { let (w, h) = v.split_once('x').expect("--size WxH"); a.size = (w.parse().unwrap(), h.parse().unwrap()) }
            "--title" => a.title = v,
            "--out" => a.out = Some(v),
            "--wind" => a.wind = v.parse().expect("--wind M/S"),
            "--again" => { a.again = true; i += 1; continue }
            "--lineup" => { a.lineup = true; i += 1; continue }
            k => panic!("unknown option {k}"),
        }
        i += 2;
    }
    assert!(a.lineup || !a.minds.is_empty(), "--minds RUN.bin is needed");
    a
}

// ---------------------------------------------------------------- the ground window

fn hash(a: i64, b: i64, salt: u64) -> u64 {
    let mut h = (a as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15) ^ (b as u64).wrapping_mul(0xc2b2_ae3d_27d4_eb4f) ^ salt.wrapping_mul(0x1656_67b1_9e37_79f9);
    h ^= h >> 31; h = h.wrapping_mul(0xbf58_476d_1ce4_e5b9); h ^= h >> 29; h = h.wrapping_mul(0x94d0_49bb_1331_11eb); h ^ (h >> 32)
}
fn unit(a: i64, b: i64, salt: u64) -> f32 { (hash(a, b, salt) >> 40) as f32 / (1u64 << 24) as f32 }

/// Smooth value noise in −1 … 1 on a grid of `cell` cells.
fn vnoise(x: f32, y: f32, cell: f32, salt: u64) -> f32 {
    let (fx, fy) = (x / cell, y / cell);
    let (x0, y0) = (fx.floor(), fy.floor());
    let (u, v) = (fx - x0, fy - y0);
    let (u, v) = (u * u * (3.0 - 2.0 * u), v * v * (3.0 - 2.0 * v));
    let g = |dx: f32, dy: f32| unit((x0 + dx) as i64, (y0 + dy) as i64, salt) * 2.0 - 1.0;
    let a = g(0.0, 0.0) + (g(1.0, 0.0) - g(0.0, 0.0)) * u;
    let b = g(0.0, 1.0) + (g(1.0, 1.0) - g(0.0, 1.0)) * u;
    a + (b - a) * v
}

/// The habitat at a valley cell, its 8 m tile's edges blurred by up to ±1.6 m of noise.
fn habitat(sim: &Sim, gx: f32, gy: f32) -> Habitat {
    let jx = vnoise(gx, gy, 23.0, 1) * 16.0;
    let jy = vnoise(gx, gy, 23.0, 2) * 16.0;
    let (x, y) = (((gx + jx) * CELL_CM) as i32, ((gy + jy) * CELL_CM) as i32);
    let (w, h) = (sim.valley.width_cm(), sim.valley.height_cm());
    sim.valley.tile_at(x.clamp(0, w - 1), y.clamp(0, h - 1)).hab
}

/// An fv-core world of the ground in the window whose corner is valley cell `(x0, y0)`.
fn ground_world(sim: &Sim, x0: i64, y0: i64) -> fv_core::world::World {
    let t = fv_core::units::celsius(15);
    let mut w = fv_core::world::World::new(WIN, WIN, NZ, 7, t);
    let subs = w.subs.clone();
    let soil = Cell::solid_of(SOIL, 1000, 150, t, &subs);
    let litter = Cell::solid_of(SOIL, 1000, 60, t, &subs);
    let grass = Cell::solid_of(GRASS, 1000, 400, t, &subs);
    let leaves = Cell::solid_of(LEAVES, 1000, 600, t, &subs);
    let wood = Cell::solid_of(WOOD, 1000, 120, t, &subs);
    let mut hab = vec![Habitat::Meadow; WIN * WIN];
    for y in 0..WIN {
        for x in 0..WIN {
            let (gx, gy) = (x0 + x as i64, y0 + y as i64);
            let hb = habitat(sim, gx as f32, gy as f32);
            hab[y * WIN + x] = hb;
            let r = unit(gx, gy, 3);
            let patch = vnoise(gx as f32, gy as f32, 9.0, 4);
            let top = match hb {
                Habitat::Meadow => Some(grass),
                Habitat::Open => if patch > 0.35 || r < 0.12 { Some(litter) } else { Some(grass) },
                Habitat::Scrub => if r < 0.08 { Some(litter) } else { Some(grass) },
                Habitat::Wood => if patch > 0.1 && r < 0.7 { Some(grass) } else { Some(litter) },
                Habitat::Water => None,
            };
            let floor = if hb == Habitat::Water { 3 } else { 4 };
            for z in 0..floor { w.set(x, y, z, soil) }
            if let Some(c) = top { if hb != Habitat::Water { w.set(x, y, 4, c) } }
        }
    }
    let inside = |x: i64, y: i64| x >= 0 && y >= 0 && (x as usize) < WIN && (y as usize) < WIN;
    // Bushes (scrub, and the wood's understorey) and trunks (wood), one candidate per grid
    // square of the valley, jittered within it.
    for (grid, salt) in [(16i64, 10u64), (26, 20)] {
        let (gx0, gy0) = ((x0 - 12).div_euclid(grid), (y0 - 12).div_euclid(grid));
        let (gx1, gy1) = ((x0 + WIN as i64 + 12).div_euclid(grid), (y0 + WIN as i64 + 12).div_euclid(grid));
        for gy in gy0..=gy1 {
            for gx in gx0..=gx1 {
                let cx = gx * grid + (unit(gx, gy, salt) * grid as f32) as i64;
                let cy = gy * grid + (unit(gx, gy, salt + 1) * grid as f32) as i64;
                let hb = habitat(sim, cx as f32, cy as f32);
                let roll = unit(gx, gy, salt + 2);
                let (lx, ly) = (cx - x0, cy - y0);
                if salt == 10 {
                    // A bush: a leafy dome 0.6–1 m across, 0.5–0.9 m tall, on a short stem.
                    let p = match hb { Habitat::Scrub => 0.75, Habitat::Wood => 0.35, Habitat::Open => 0.08, _ => 0.0 };
                    if roll >= p { continue }
                    let rad = 3.0 + unit(gx, gy, salt + 3) * 2.0;
                    let ht = 5.0 + unit(gx, gy, salt + 4) * 4.0;
                    let ri = rad.ceil() as i64;
                    for dy in -ri..=ri { for dx in -ri..=ri {
                        let (x, y) = (lx + dx, ly + dy);
                        if !inside(x, y) { continue }
                        let d = ((dx * dx + dy * dy) as f32).sqrt() / rad;
                        if d > 1.0 { continue }
                        let top = 5.0 + ht * (1.0 - d * d).sqrt();
                        let bottom = if d < 0.3 { 5.0 } else { 5.0 + ht * 0.25 * d };
                        for z in (bottom as usize)..(top as usize).min(NZ) {
                            if unit(x0 + x, y0 + y, 30 + z as u64) < 0.85 || d < 0.6 { w.set(x as usize, y as usize, z, leaves) }
                        }
                        if d < 0.2 { for z in 5..(5 + (ht * 0.3) as usize) { w.set(x as usize, y as usize, z, wood) } }
                    }}
                } else {
                    // A trunk, 0.3–0.5 m across, cut at 1.5 m; about one per 26 × 26 cells (2.6 m squares) in three of five.
                    if hb != Habitat::Wood || roll >= 0.6 { continue }
                    let rad = 1.5 + unit(gx, gy, salt + 3) * 1.0;
                    let ri = rad.ceil() as i64;
                    for dy in -ri..=ri { for dx in -ri..=ri {
                        let (x, y) = (lx + dx, ly + dy);
                        if !inside(x, y) || ((dx * dx + dy * dy) as f32).sqrt() > rad { continue }
                        for z in 4..19 { w.set(x as usize, y as usize, z, wood) }
                    }}
                }
            }
        }
    }
    fv_core::scene::bond_all(&mut w, fv_core::scene::natural_bonds);
    w
}

struct Ground { x0: i64, y0: i64, view: View }

fn build_ground(sim: &Sim, centre: [f32; 2], sky: Sky) -> Ground {
    let x0 = centre[0] as i64 - WIN as i64 / 2;
    let y0 = centre[1] as i64 - WIN as i64 / 2;
    let mut w = ground_world(sim, x0, y0);
    // Only the light is needed (the ground doesn't change): fv-core's radiation alone, a few
    // ticks of packets averaged by the viewer, as a full `Sim::step` would make it.
    let n = w.nx * w.ny * w.nz;
    let mut light = fv_core::rad::Light::new(n);
    let mut viewer = Viewer::new();
    viewer.blend = 0.1;
    let mut view = viewer.view(&w, &light);
    for _ in 0..WARM {
        fv_core::rad::radiate_by(fv_core::rad::Radiation::Packets, &mut w, &sky, &mut light);
        view = viewer.view(&w, &light);
    }
    Ground { x0, y0, view }
}

// ---------------------------------------------------------------- text, as record --minds

const MONTHS: [(&str, u32); 12] = [("Jan", 31), ("Feb", 28), ("Mar", 31), ("Apr", 30), ("May", 31), ("Jun", 30), ("Jul", 31), ("Aug", 31), ("Sep", 30), ("Oct", 31), ("Nov", 30), ("Dec", 31)];

fn date(doy: u32) -> String {
    let mut d = doy;
    for (m, n) in MONTHS { if d < n { return format!("{} {m}", d + 1) } d -= n }
    format!("doy {doy}")
}

/// Day (true) or night, by record --minds' rule: day length 12 h ± 4.3 h over the year, noon at 12:00.
fn is_day(doy: u32, sec: f32) -> bool {
    let dl = 12.0 + 4.3 * ((doy as f32 - 80.0) / 365.0 * std::f32::consts::TAU).sin();
    let hr = sec / 3600.0;
    (12.0 - dl / 2.0..12.0 + dl / 2.0).contains(&hr)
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

/// A downward triangle over a screen point, on an RGBA image.
fn marker(px: &mut [u8], w: u32, h: u32, x: f32, y: f32, c: [u8; 3]) {
    for r in 0..9i32 {
        let half = (9 - r) as f32 * 0.6;
        for dx in (-half.ceil() as i32)..=(half.ceil() as i32) {
            let (qx, qy) = (x as i32 + dx, y as i32 - 10 - (9 - r));
            if qx < 0 || qy < 0 || qx as u32 >= w || qy as u32 >= h { continue }
            let edge = (dx as f32).abs() > half - 1.0 || r == 0;
            let k = (qy as u32 * w + qx as u32) as usize * 4;
            let col = if edge { [0, 0, 0] } else { c };
            px[k..k + 3].copy_from_slice(&col);
        }
    }
}

// ---------------------------------------------------------------- main

/// Pose the four-legged figures (in the ground window's frame, on the flat ground) on their
/// measured builds and give the renderer their limb thickness; `species` maps figure ids to
/// species.
fn pose_bodies(r: &mut Renderer, figs: &mut [Figure], species: &HashMap<u64, u8>) {
    for f in figs.iter_mut() {
        let Some(&sp) = species.get(&f.id) else { continue };
        f.joints = draw::joints(sp, f, &|_, _| GROUND);
        r.set_figure_radii(f.id, draw::radii(sp, draw::growth(sp, f)));
    }
}

/// `--lineup`: an adult roe doe, vixen and hare side by side, standing and walking, one PNG.
fn lineup(a: &Args) {
    let mut sim = Sim::new(3, 10, 8);
    for t in sim.valley.tiles.iter_mut() { t.hab = Habitat::Meadow }
    sim.tick = EPOCH + 170 * DAY + 14 * 3600 / TICK_S as u32;
    // Side-on to the camera: facing and spacing along (1, −1), screen right; rows along (1, 1).
    let (cx, cy) = (4_000, 3_000);
    let mut placed = vec![];
    for (row, walk) in [(-1, false), (1, true)] {
        for (k, sp) in [(-1, ROE_I), (0, FOX_I), (1, HARE_I)] {
            let along = k * 170;
            let (x, y) = (cx + along + row * 90, cy - along + row * 90);
            let id = sim.place(sp, true, 1_200, x, y);
            let i = sim.index_of(id).unwrap();
            sim.animals[i].intent = Intent::Walk { x: x + 5_000, y: y - 5_000 };
            sim.animals[i].moved = if walk { 100 } else { 0 };
            sim.animals[i].phase = if walk { 0x4000 } else { 0 };
            placed.push((id, sp, walk));
        }
    }
    let sky = Sky::afternoon();
    let (vw, vh) = a.size;
    let mut r = Renderer::new_headless(vw, vh).expect("GPU (set VK_ICD_FILENAMES to lavapipe's icd)");
    r.exposure.sky_w_m2 = Some((sky.sun_w_m2 + sky.sky_w_m2) as f32);
    r.sky_light_w_m2 = Some(sky.sky_w_m2 as f32);
    r.set_sky(&sky);
    let centre = [cx as f32 / CELL_CM, cy as f32 / CELL_CM];
    let g = build_ground(&sim, centre, sky);
    let species: HashMap<u64, u8> = placed.iter().map(|&(id, sp, _)| (id as u64, sp)).collect();
    let mut figs: Vec<Figure> = draw::figures(&sim).into_iter().map(|mut f| {
        let gz = ground_cm(&sim.valley, f.at[0] * CELL_CM, f.at[1] * CELL_CM) / CELL_CM;
        f.at = [f.at[0] - g.x0 as f32, f.at[1] - g.y0 as f32, GROUND + (f.at[2] - gz)];
        f
    }).collect();
    pose_bodies(&mut r, &mut figs, &species);
    let cam = Camera { centre: [(centre[0] - g.x0 as f32).round() as i32, (centre[1] - g.y0 as f32).round() as i32, 5], scale: a.scale };
    r.set_living(Living { tick: g.view.tick, figures: figs.clone(), ..Living::default() });
    let px = r.render(&g.view, &cam);
    // Labels under each body, measured off its posed joints: the withers are the spine's
    // shoulder joint plus the back's radius there.
    let (nw, nh) = (vw.div_ceil(a.scale) as f32, vh.div_ceil(a.scale) as f32);
    let origin = [(nw / 2.0).floor() - 2.0 * (cam.centre[0] - cam.centre[1]) as f32 - 2.0, (nh / 2.0).floor() - (cam.centre[0] + cam.centre[1] - 2 * cam.centre[2]) as f32 - 2.0];
    let mut labels = String::new();
    for &(id, sp, walk) in &placed {
        let f = figs.iter().find(|f| f.id == id as u64).unwrap();
        let rad = draw::radii(sp, draw::growth(sp, f)).unwrap();
        let sh = f.joints[fv_draw::quadruped::SHOULDERS];
        let withers = (sh[2] + rad[1].1 - GROUND) * CELL_CM;
        let top = f.joints.iter().map(|p| p[2]).fold(f32::MIN, f32::max);
        let name = ALL[sp as usize].name;
        let what = format!("{name}, {:?}: withers {withers:.0} cm, highest joint {:.0} cm, length {:.0} cm", f.hint, (top - GROUND) * CELL_CM, f.size * CELL_CM);
        println!("{what}{}", if walk { " (mid-stride)" } else { "" });
        let x = (origin[0] + 2.0 * (f.at[0] - f.at[1]) + 2.0) * a.scale as f32;
        let y = (origin[1] + f.at[0] + f.at[1] - 2.0 * f.at[2] + 2.0) * a.scale as f32 + 10.0;
        labels += &format!("Dialogue: 0,0:00:00.00,0:00:01.00,Lab,,0,0,0,,{{\\pos({x:.0},{y:.0})}}{}\n", ass_esc(&format!("{name}\n{:?}, withers {withers:.0} cm", f.hint)));
    }
    let out = a.out.clone().unwrap_or_else(|| "lineup.png".into());
    std::fs::create_dir_all(std::path::Path::new(&out).parent().unwrap_or(std::path::Path::new("."))).unwrap();
    let (raw, ass) = (format!("{out}.rgba"), format!("{out}.ass"));
    std::fs::write(&raw, &px).unwrap();
    let mut s = format!("[Script Info]\nScriptType: v4.00+\nPlayResX: {vw}\nPlayResY: {vh}\nWrapStyle: 0\n\n[V4+ Styles]\nFormat: Name, Fontname, Fontsize, PrimaryColour, SecondaryColour, OutlineColour, BackColour, Bold, Italic, Underline, StrikeOut, ScaleX, ScaleY, Spacing, Angle, BorderStyle, Outline, Shadow, Alignment, MarginL, MarginR, MarginV, Encoding\n");
    s += "Style: Top,DejaVu Sans,16,&H00FFFFFF,&H000000FF,&H70000000,&H70000000,0,0,0,0,100,100,0,0,3,3,0,7,10,10,8,1\n";
    s += "Style: Lab,DejaVu Sans,13,&H00FFFFFF,&H000000FF,&H90000000,&H90000000,0,0,0,0,100,100,0,0,3,2,0,8,0,0,0,1\n";
    s += "Style: Cmd,DejaVu Sans Mono,11,&H00E0E0E0,&H000000FF,&H70000000,&H70000000,0,0,0,0,100,100,0,0,3,2,0,1,10,10,8,1\n";
    s += "\n[Events]\nFormat: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\n";
    let title = if a.title.is_empty() { "Roe, fox and hare at their measured proportions".to_string() } else { a.title.clone() };
    let top = format!("{{\\b1}}{}{{\\b0}}\\N{}", ass_esc(&title), ass_esc("Back row standing (the hare sits at rest), front row mid-stride walking. Targets: roe 69-70 cm, fox 37 cm at the withers; hare sitting, shoulder ~20 cm, head ~30. The grass (one 10 cm cell) hides the lowest part of the legs."));
    s += &format!("Dialogue: 0,0:00:00.00,0:00:01.00,Top,,0,0,0,,{top}\n");
    s += &labels;
    s += &format!("Dialogue: 0,0:00:00.00,0:00:01.00,Cmd,,0,0,0,,{}\n", ass_esc(&format!("{} (spikes/wildlife/render)\nSimulated: nothing. Scripted: the three adults, their places, facing and hints (stand, walk) are set by hand in a throwaway valley, not by the sim or the minds.\nDrawn by fv-render (WO28): bodies posed by fv_wildlife::draw (fv-draw pose_built on measured builds, radii from the same figure-lab values); flat stand-in meadow ground; labels composited.", a.cmd)));
    std::fs::write(&ass, s).unwrap();
    let st = Command::new("ffmpeg").args(["-y", "-loglevel", "error", "-f", "rawvideo", "-pix_fmt", "rgba", "-s", &format!("{vw}x{vh}"), "-i", &raw, "-vf", &format!("ass={ass}"), "-frames:v", "1", &out]).status().expect("ffmpeg");
    assert!(st.success(), "ffmpeg failed");
    let _ = std::fs::remove_file(&raw);
    let _ = std::fs::remove_file(&ass);
    println!("→ {out}");
}

fn main() {
    let a = args();
    if a.lineup { return lineup(&a) }
    let t0 = Instant::now();
    let (mut sim, mut brain) = load_run(&std::fs::read(&a.minds).expect("read the run")).expect("load the run");
    assert!(a.at >= sim.tick, "--at {} is before the run's tick {}", a.at, sim.tick);
    while sim.tick < a.at { sim.step(&mut brain); }
    let pre_s = t0.elapsed().as_secs_f64();
    let follow = a.follow;
    assert!(sim.index_of(follow).is_some(), "animal {follow} is not in the valley at tick {}", sim.tick);
    let out = a.out.clone().unwrap_or_else(|| format!("/home/user/fractured-valley-store/videos/wildlife/wildlife-render_minds_{}.mp4", a.scene));
    std::fs::create_dir_all(std::path::Path::new(&out).parent().unwrap()).unwrap();
    let (tmp, ass) = (format!("{out}.nosubs.mp4"), format!("{out}.ass"));

    let secs0 = (sim.tick - EPOCH) % DAY * TICK_S as u32;
    let day = is_day(sim.doy(), secs0 as f32);
    let sky = if day { Sky::afternoon() } else { Sky::moon() };
    let (vw, vh) = a.size;
    let mut r = Renderer::new_headless(vw, vh).expect("GPU (set VK_ICD_FILENAMES to lavapipe's icd)");
    r.exposure.sky_w_m2 = Some((sky.sun_w_m2 + sky.sky_w_m2) as f32);
    r.sky_light_w_m2 = Some(sky.sky_w_m2 as f32);
    r.set_sky(&sky);
    eprintln!("GPU: {}", r.device().adapter_info().name);

    // Figures in valley cells, z on the flat ground: feet at GROUND, birds in flight their height above it.
    let flat = |sim: &Sim, f: &Figure| {
        let mut f = f.clone();
        let gz = ground_cm(&sim.valley, f.at[0] * CELL_CM, f.at[1] * CELL_CM) / CELL_CM;
        f.at[2] = GROUND + (f.at[2] - gz);
        // Posed again each frame on the flat ground (`pose_bodies`).
        f.joints.clear();
        f
    };
    let mut species: HashMap<u64, u8> = HashMap::new();
    let know = |sim: &Sim, figs: &[Figure], species: &mut HashMap<u64, u8>| for f in figs { if let Some(sp) = draw::species_of(sim, f.id) { species.insert(f.id, sp); } };
    let snapshot = |sim: &Sim, prev: &[Figure]| { let mut v = draw::figures(sim); draw::carry_facing(sim, prev, &mut v); v.iter().map(|f| flat(sim, f)).collect::<Vec<_>>() };
    let mut cur = snapshot(&sim, &[]);
    know(&sim, &cur, &mut species);
    let start = cur.iter().find(|f| f.id == follow as u64).unwrap().at;
    let mut centre = [start[0], start[1]];
    let tb = Instant::now();
    let mut g = build_ground(&sim, centre, sky);
    let mut build_s = tb.elapsed().as_secs_f64();
    let mut builds = 1;

    let mut ff = Command::new("ffmpeg")
        .args(["-y", "-loglevel", "error", "-f", "rawvideo", "-pix_fmt", "rgba", "-s", &format!("{vw}x{vh}"), "-r", &a.fps.to_string(), "-i", "-",
               "-c:v", "libx264", "-pix_fmt", "yuv420p", "-crf", "16", "-preset", "veryfast", &tmp])
        .stdin(Stdio::piped()).spawn().expect("start ffmpeg");
    let frames = a.seconds * a.fps;
    let ticks = frames.div_ceil(a.fpt);
    let speed = a.fps as f32 * TICK_S as f32 / a.fpt as f32;
    println!("loaded {} and stepped to tick {} (doy {}) in {pre_s:.1}s; {} animals; following {}; {ticks} ticks, {frames} frames {vw}×{vh} at scale {} ({}) → {out}",
             a.minds, sim.tick, sim.doy(), sim.animals.len(), who(&sim, follow), a.scale, if day { "day sky" } else { "moon sky" });
    // Rebuild the window when the camera is this many cells from its middle: what the picture
    // shows reaches (native width / 4 + native height / 2) / 2 cells from the camera, plus a margin.
    let (nw, nh) = (vw.div_ceil(a.scale) as f32, vh.div_ceil(a.scale) as f32);
    let slack = WIN as f32 / 2.0 - (nw / 4.0 + nh / 2.0) / 2.0 - 8.0;
    assert!(slack > 4.0, "the picture is too big for the ground window at this scale");
    let mut walked: HashMap<u64, f32> = HashMap::new();
    let mut frame = 0u32;
    let mut events: Vec<(u32, u32, String)> = vec![];
    let mut log: Vec<String> = vec![];
    let (mut render_s, mut figs_drawn) = (0.0, 0usize);
    'run: for _ in 0..ticks {
        let tick0 = sim.tick;
        sim.step(&mut brain);
        let next = snapshot(&sim, &cur);
        know(&sim, &next, &mut species);
        let oth = other(&sim, follow);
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
        if let Some(o) = oth {
            let oi = sim.index_of(o).unwrap();
            lines.push(ass_esc(&format!("Other (red): {}: {}", who(&sim, o), intent_text(&sim, oi))));
            lines.push(ass_esc(&format!("    {}", mind_text(&sim, &brain, o))));
        }
        // Foxes hunting voles this tick, and how much each ate: the view draws them pounces.
        let mousers: HashMap<u64, i64> = draw::mousers(&sim).into_iter().map(|(id, mg)| (id as u64, mg)).collect();
        if !mousers.is_empty() {
            lines.push(ass_esc("Pounces are illustrated: the simulation tracks how much vole the fox eats, not each leap."));
            lines.push(ass_esc("No voles are drawn. The leap is higher and its shadow darker than life (filmed foxes rise about half a metre)."));
        }
        if let Some(i) = sim.index_of(follow).filter(|&i| sim.animals[i].load.total() > 0) {
            // (The load is dry matter; meat is 28 % of that.)
            lines.push(ass_esc(&format!("In its mouth: about {:.0} g of meat for its family. Drawn larger and paler than life; what kind isn't tracked.", sim.animals[i].load.total() as f32 / 280.0)));
        }
        let text = lines.join("\\N");
        let fi = sim.index_of(follow);
        log.push(format!("tick {} {:02}:{:02} | {} | {} | {}", sim.tick, secs / 3600, secs / 60 % 60, fi.map(|i| intent_text(&sim, i)).unwrap_or("gone".into()),
                         next.iter().find(|f| f.id == follow as u64).map(|f| format!("{:?}", f.hint)).unwrap_or_default(), mind_text(&sim, &brain, follow)));
        let f0 = frame;
        // The followed fox's pounce in this tick: when it crouches, leaves the ground and lands. The
        // camera holds still from the crouch on, on the middle of the leap, and with `--again` the
        // leap is shown once more at half speed.
        let shown_s = a.fpt as f32 / a.fps as f32;
        let pounce = mousers.get(&(follow as u64)).and_then(|&mg| {
            let (p, n) = (cur.iter().find(|f| f.id == follow as u64)?, next.iter().find(|f| f.id == follow as u64)?);
            let at: Vec<(f32, Figure)> = (0..a.fpt * 4).filter_map(|j| { let t = j as f32 / (a.fpt * 4) as f32; Some((t, draw::mousing(p, n, tick0, mg, shown_s, t)?)) }).collect();
            let first = |h: Hint, from: u8| at.iter().find(|x| x.1.hint == h && x.1.phase >= from);
            let (crouch, up, down) = (first(Hint::Threat, 0)?, first(Hint::Strike, 0)?, first(Hint::Strike, 128)?);
            Some((crouch.0, up.0, down.0, at.last()?.0, // (A few cells up the picture, to leave room over it.)
                [0, 1].map(|k| 0.5 * (up.1.at[k] + down.1.at[k]) - 5.0)))
        });
        let mut moments: Vec<(f32, bool)> = (0..a.fpt).map(|j| (j as f32 / a.fpt as f32, false)).collect();
        if let (true, Some((_, up, down, end, _))) = (a.again, pounce) {
            let k = draw::mousing_pace(shown_s) / shown_s;
            let (from, to) = ((up - 0.4 * k).max(0.0), (down + 0.6 * k).min(end));
            let step = 0.5 / a.fpt as f32;
            let slow = (0..((to - from) / step) as u32).map(|j| (from + j as f32 * step, true));
            let i = moments.iter().position(|m| m.0 > end).unwrap_or(moments.len());
            moments.splice(i..i, slow.collect::<Vec<_>>());
        }
        for (t, again) in moments {
            if frame >= frames { break }
            if again { match events.last_mut() { Some(e) if e.1 == frame && e.2 == AGAIN => e.1 += 1, _ => events.push((frame, frame + 1, AGAIN.into())) } }
            let t_s = frame as f32 / a.fps as f32;
            // Blend between ticks, as record --minds does: positions lerped, facing turned over
            // the first third of the tick, gait phase from the distance walked.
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
                // Lying down and getting up, between the ticks.
                if let Some(d) = species.get(&f.id).and_then(|&sp| draw::settling(sp, p, n, shown_s, t)) { f = d }
                // A fox hunting voles: creeping up and pouncing (illustrated, as the caption says).
                else if let Some(d) = mousers.get(&f.id).and_then(|&mg| draw::mousing(p, n, tick0, mg, shown_s, t)) { f = d }
                figs.push(f);
            }
            if let Some((crouch, .., aim)) = pounce.filter(|p| t <= p.3) {
                // Over to where it will leap while it creeps up, and then still.
                let creep = draw::MOUSING_S[0] * draw::mousing_pace(shown_s) / shown_s;
                let creeping = t >= crouch - creep;
                if t >= crouch { centre = aim }
                else if creeping { let k = ((t - crouch) / creep + 1.0).clamp(0.0, 1.0); for i in 0..2 { centre[i] += (aim[i] - centre[i]) * (0.05 + 0.3 * k) } }
                else if let Some(p) = figs.iter().find(|f| f.id == follow as u64) { for i in 0..2 { centre[i] += (p.at[i] - centre[i]) * 0.35 } }
            } else if let Some(p) = figs.iter().find(|f| f.id == follow as u64) {
                // Eased, but never more than 16 cells behind (a fox's rush covers ~75 m a tick).
                for k in 0..2 { centre[k] += (p.at[k] - centre[k]) * 0.35 }
                let (dx, dy) = (p.at[0] - centre[0], p.at[1] - centre[1]);
                let lag = dx.hypot(dy);
                if lag > 16.0 { centre = [p.at[0] - dx * 16.0 / lag, p.at[1] - dy * 16.0 / lag] }
            }
            let mid = [g.x0 as f32 + WIN as f32 / 2.0, g.y0 as f32 + WIN as f32 / 2.0];
            if (centre[0] - mid[0]).abs() > slack || (centre[1] - mid[1]).abs() > slack {
                let tb = Instant::now();
                g = build_ground(&sim, centre, sky);
                build_s += tb.elapsed().as_secs_f64();
                builds += 1;
            }
            // Into the window's frame; only figures over its ground.
            let mut local: Vec<Figure> = figs.iter().filter_map(|f| {
                let mut f = f.clone();
                f.at[0] -= g.x0 as f32;
                f.at[1] -= g.y0 as f32;
                (f.at[0] >= 1.0 && f.at[1] >= 1.0 && f.at[0] < WIN as f32 - 1.0 && f.at[1] < WIN as f32 - 1.0).then_some(f)
            }).collect();
            pose_bodies(&mut r, &mut local, &species);
            figs_drawn += local.len();
            let cam = Camera { centre: [(centre[0] - g.x0 as f32).round() as i32, (centre[1] - g.y0 as f32).round() as i32, 5], scale: a.scale };
            let dir = (frame as f32 * 0.002).sin() * 0.4 + 0.6;
            r.set_living(Living { tick: g.view.tick, figures: local.clone(), wind: Wind { xy: [a.wind * dir.cos(), a.wind * dir.sin()], gust: 0.5 }, ..Living::default() });
            r.time_offset_s = t_s;
            let tr = Instant::now();
            let mut px = r.render(&g.view, &cam);
            render_s += tr.elapsed().as_secs_f64();
            // Markers: native pixel of a world point is origin + (2(x − y) + 2, x + y − 2z + 2).
            let origin = [(nw / 2.0).floor() - 2.0 * (cam.centre[0] - cam.centre[1]) as f32 - 2.0, (nh / 2.0).floor() - (cam.centre[0] + cam.centre[1] - 2 * cam.centre[2]) as f32 - 2.0];
            for (id, col) in [(Some(follow), [255, 216, 12]), (oth, [242, 20, 12])] {
                let Some(id) = id else { continue };
                // (None on one in mid-leap: it would hang where its feet were.)
                if let Some(f) = local.iter().find(|f| f.id == id as u64 && f.hint != Hint::Strike) {
                    let z = f.at[2] + f.size * if f.plan == Plan::Bird { 0.6 } else { 0.75 };
                    let x = (origin[0] + 2.0 * (f.at[0] - f.at[1]) + 2.0) * a.scale as f32;
                    let y = (origin[1] + f.at[0] + f.at[1] - 2.0 * z + 2.0) * a.scale as f32;
                    marker(&mut px, vw, vh, x, y, col);
                }
            }
            ff.stdin.as_mut().unwrap().write_all(&px).expect("write to ffmpeg");
            frame += 1;
        }
        events.push((f0, frame, text));
        cur = next;
        if frame >= frames { break 'run }
    }
    drop(ff.stdin.take());
    ff.wait().expect("ffmpeg");
    // The text, burnt in.
    let mut s = format!("[Script Info]\nScriptType: v4.00+\nPlayResX: {vw}\nPlayResY: {vh}\nWrapStyle: 0\n\n[V4+ Styles]\nFormat: Name, Fontname, Fontsize, PrimaryColour, SecondaryColour, OutlineColour, BackColour, Bold, Italic, Underline, StrikeOut, ScaleX, ScaleY, Spacing, Angle, BorderStyle, Outline, Shadow, Alignment, MarginL, MarginR, MarginV, Encoding\n");
    s += "Style: Top,DejaVu Sans,14,&H00FFFFFF,&H000000FF,&H70000000,&H70000000,0,0,0,0,100,100,0,0,3,3,0,7,8,8,6,1\n";
    s += "Style: Again,DejaVu Sans,30,&H0040D8FF,&H000000FF,&H70000000,&H70000000,1,0,0,0,100,100,0,0,3,3,0,2,8,8,70,1\n";
    s += "Style: Cmd,DejaVu Sans Mono,10,&H00E0E0E0,&H000000FF,&H70000000,&H70000000,0,0,0,0,100,100,0,0,3,2,0,1,8,8,6,1\n";
    s += "\n[Events]\nFormat: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\n";
    for (f0, f1, t) in &events { s += &format!("Dialogue: 0,{},{},{},,0,0,0,,{t}\n", ass_time(*f0, a.fps), ass_time(*f1, a.fps), if t == AGAIN { "Again" } else { "Top" }); }
    s += &format!("Dialogue: 0,{},{},Cmd,,0,0,0,,{}\n", ass_time(0, a.fps), ass_time(frame, a.fps), ass_esc(&format!("{} (spikes/wildlife/render)\nanimals driven by their own minds (fv_wildlife::brain::MindBrain); drawn by fv-render (WO28) on flat stand-in ground from the tile habitats; trunks cut at 1.5 m, bushes and grass placed from the habitat, not the sim", a.cmd)));
    std::fs::write(&ass, s).unwrap();
    let st = Command::new("ffmpeg").args(["-y", "-loglevel", "error", "-i", &tmp, "-vf", &format!("ass={ass}"), "-c:v", "libx264", "-pix_fmt", "yuv420p", "-crf", "20", "-preset", "veryfast", &out]).status().expect("ffmpeg (text)");
    assert!(st.success(), "ffmpeg (text) failed");
    let _ = std::fs::remove_file(&tmp);
    let _ = std::fs::remove_file(&ass);
    for l in &log { println!("  {l}") }
    println!("books: mass gap {}, energy gap {}; ground built {builds}× ({build_s:.1}s); {frame} frames, {:.0} ms/frame render, {:.1} figures/frame; total {:.1}s → {out}",
             sim.mass_gap(), sim.energy_gap(), render_s * 1000.0 / frame.max(1) as f64, figs_drawn as f32 / frame.max(1) as f32, t0.elapsed().as_secs_f64());
}

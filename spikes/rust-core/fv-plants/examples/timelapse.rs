//! A time-lapse of growing vegetation, drawn with fv-render's pixel art.
//!
//!   VK_ICD_FILENAMES=/usr/share/vulkan/icd.d/lvp_icd.json \
//!   cargo run --release -p fv-plants --example timelapse -- --scene valley --size 48 --years 2
//!
//! Each frame runs `--days-per-frame` plant-days on the growth clock, then
//! lights a copy of the world for a few ordinary ticks (the picture needs a
//! tick's light; the copy is thrown away, so the run is the growth clock
//! alone) and draws it under the afternoon sky from a fixed camera that
//! frames the whole patch. A year/month caption and a live-grass bar
//! (green: live share of the grass mass) sit in the corner.
//!
//! Options (all optional):
//!   --scene S          valley (fv-core's valley, grass everywhere) or meadow
//!                      (gently stepped soil, a few grass patches to spread from)
//!   --size N           world is N×N cells (10 cm each), default 48
//!   --height N         world height in cells, default 48
//!   --years Y          simulated years, default 2
//!   --days-per-frame D plant-days per frame, default 7
//!   --start-doy D      day of the year the run starts, default 60 (1 March)
//!   --seed N           terrain and plant seed, default 7
//!   --light-ticks N    ticks run before each frame so the light settles, default 4
//!   --light-on W       copy (default): tick a throwaway copy for the light;
//!                      world: tick the run's own world (fine physics between
//!                      growth steps)
//!   --scale N          screen pixels per sprite pixel, default 3
//!   --fps N            video frame rate, default 12
//!   --tint T           live (default): grass drawn green to straw by its
//!                      live share, a view-only edit of the View handed to the
//!                      renderer; off: as fv-render draws it (substance colour)
//!   --out DIR          output directory, default render
//! Writes DIR/timelapse-<scene>-s<size>-y<years>[-raw].mp4 and a contact
//! sheet DIR/…_sheet.png (six stills through the last year). Asserts the
//! books are exact at the end.

use fv_core::rad::Sky;
use fv_core::cell::Cell;
use fv_core::sim::Sim;
use fv_core::substance::*;
use fv_core::view::{View, Viewer};
use fv_plants::flora::Flora;
use fv_render::layers::{tile, Canvas};
use fv_render::{Camera, Renderer};
use std::io::Write;
use std::process::{Command as Process, Stdio};
use std::time::Instant;

struct Args {
    scene: String,
    size: usize,
    height: usize,
    years: u32,
    days_per_frame: u32,
    start_doy: u32,
    seed: u64,
    light_ticks: u32,
    scale: u32,
    fps: u32,
    tint: bool,
    tick_world: bool,
    out: String,
}

fn args() -> Args {
    let mut a = Args { scene: "valley".into(), size: 48, height: 48, years: 2, days_per_frame: 7, start_doy: 60, seed: 7, light_ticks: 4, scale: 3, fps: 12, tint: true, tick_world: false, out: "render".into() };
    let raw: Vec<String> = std::env::args().skip(1).collect();
    for pair in raw.chunks(2) {
        let (key, value) = (pair[0].as_str(), pair.get(1).map(String::as_str).unwrap_or(""));
        let num = || value.parse::<u64>().unwrap_or_else(|_| panic!("{key} needs a number, got {value:?}"));
        match key {
            "--scene" => { assert!(value == "valley" || value == "meadow", "--scene is valley or meadow"); a.scene = value.into() }
            "--size" => a.size = num() as usize,
            "--height" => a.height = num() as usize,
            "--years" => a.years = num() as u32,
            "--days-per-frame" => a.days_per_frame = num().max(1) as u32,
            "--start-doy" => a.start_doy = num() as u32 % 365,
            "--seed" => a.seed = num(),
            "--light-ticks" => a.light_ticks = num().max(1) as u32,
            "--scale" => a.scale = num().max(1) as u32,
            "--fps" => a.fps = num().max(1) as u32,
            "--tint" => a.tint = match value { "live" => true, "off" => false, _ => panic!("--tint is live or off") },
            "--light-on" => a.tick_world = match value { "copy" => false, "world" => true, _ => panic!("--light-on is copy or world") },
            "--out" => a.out = value.into(),
            _ => panic!("unknown option {key}"),
        }
    }
    a
}

/// A flat-ish soil world: soil over stone, the ground stepping up and down
/// by at most one cell (grass spreads only across one-cell steps), with a
/// few small patches of grass to spread from.
fn meadow(n: usize, nz: usize, seed: u64) -> fv_core::world::World {
    let t = fv_core::units::celsius(15);
    let mut w = fv_core::world::World::new(n, n, nz, seed, t);
    let subs = w.subs.clone();
    let stone = Cell::solid_of(STONE, 1000, 2, t, &subs);
    let soil = Cell::solid_of(SOIL, 1000, 150, t, &subs);
    let grass = Cell::solid_of(GRASS, 1000, 1_200, t, &subs);
    // Gentle terraces: height from a slow diagonal ramp, 0–2 cells.
    let lift = |x: usize, y: usize| ((x + 2 * y) * 3 / (3 * n)).min(2);
    let tops: Vec<usize> = (0..n * n).map(|i| 6 + lift(i % n, i / n)).collect();
    for y in 0..n { for x in 0..n {
        let top = tops[y * n + x];
        for z in 0..=top { w.set(x, y, z, if z < 2 { stone } else { soil }) }
    }}
    // A few patches, each a plus of five cells.
    let mut patches = vec![(n / 4, n / 4), (3 * n / 4, n / 3), (n / 2, 3 * n / 4)];
    if n >= 32 { patches.push((n / 5, 4 * n / 5)) }
    for (i, &(px, py)) in patches.iter().enumerate() {
        let (px, py) = ((px + fv_core::rng::hash(seed, i as u64, 0, 1) as usize % 3) % n, py);
        for (dx, dy) in [(0i64, 0i64), (1, 0), (-1, 0), (0, 1), (0, -1)] {
            let (x, y) = ((px as i64 + dx).clamp(0, n as i64 - 1) as usize, (py as i64 + dy).clamp(0, n as i64 - 1) as usize);
            let top = tops[y * n + x];
            if top + 1 < nz { w.set(x, y, top + 1, grass) }
        }
    }
    fv_core::scene::bond_all(&mut w, fv_core::scene::natural_bonds);
    w
}

/// Grass colours from dead (straw) to fully live (the substance's own
/// green), sRGB; the renderer grades them as it grades all colours.
const LEVELS: usize = 9;
const STRAW: [u8; 3] = [178, 152, 98];

/// The view-only stop-gap: each grass cell is drawn in a colour between
/// straw and green by its live share (a colour slot appended to the view's
/// palette), and not as charred: fv-core's view reads "char" from how much
/// volatile matter a cell holds against a full cell, so grass short of a
/// full cell would otherwise look burnt.
fn tint_grass(view: &mut View, flora: &Flora, world: &fv_core::world::World) {
    let base = view.colours.len() as u8;
    let green = view.colours[GRASS as usize];
    for k in 0..LEVELS {
        let f = k as f32 / (LEVELS - 1) as f32;
        view.colours.push(std::array::from_fn(|c| (STRAW[c] as f32 + (green[c] as f32 - STRAW[c] as f32) * f).round() as u8));
    }
    let (nx, ny) = (view.nx, view.ny);
    for col in &flora.columns {
        let g = col.grass_at();
        if g[2] >= view.nz { continue }
        let c = &mut view.cells[(g[2] * ny + g[1]) * nx + g[0]];
        if c.substance != GRASS { continue }
        let level = (col.live(world) as usize * (LEVELS - 1) + 500) / 1_000;
        c.substance = base + level.min(LEVELS - 1) as u8;
        c.char = 0;
    }
}

const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
/// First day of each month (0-based day of the year).
const MONTH_START: [u32; 12] = [0, 31, 59, 90, 120, 151, 181, 212, 243, 273, 304, 334];
fn month(doy: u32) -> usize { MONTH_START.iter().rposition(|&d| doy >= d).unwrap_or(0) }

/// Contact sheet: the stills nearest these days in the last year.
const SHEET: [(u32, &str); 6] = [(79, "spring"), (135, "late spring"), (196, "summer"), (258, "autumn"), (319, "late autumn"), (15, "winter")];

fn encoder(args: &[&str]) -> std::process::Child {
    Process::new("ffmpeg").args(["-y", "-loglevel", "error"]).args(args).stdin(Stdio::piped()).spawn().expect("start ffmpeg")
}

fn write_png(path: &str, w: u32, h: u32, rgba: &[u8]) {
    let size = format!("{w}x{h}");
    let mut p = encoder(&["-f", "rawvideo", "-pix_fmt", "rgba", "-s", &size, "-i", "-", "-frames:v", "1", path]);
    p.stdin.as_mut().unwrap().write_all(rgba).expect("write png");
    drop(p.stdin.take());
    assert!(p.wait().expect("ffmpeg").success(), "ffmpeg failed writing {path}");
}

fn main() {
    let a = args();
    std::fs::create_dir_all(&a.out).expect("make output directory");
    let world = match a.scene.as_str() {
        "meadow" => meadow(a.size, a.height, a.seed),
        _ => fv_core::scene::valley(a.seed, a.size, a.height, 1_200).world,
    };
    let (nx, ny, nz) = (world.nx, world.ny, world.nz);
    let mut sim = Sim::new(world, Sky::afternoon());
    let mut flora = Flora::new(&sim, a.seed, a.start_doy);

    // The whole box, as record.rs's --focus world frames it.
    let (native_w, native_h) = (2 * (nx + ny) + 16, nx + ny + nz + 24);
    let width = (native_w as u32 * a.scale).next_multiple_of(2);
    let height = (native_h as u32 * a.scale).next_multiple_of(2);
    let camera = Camera { centre: [nx as i32 / 2, ny as i32 / 2, nz as i32 / 4], scale: a.scale };
    let mut renderer = Renderer::new_headless(width, height).expect("GPU");
    renderer.exposure.sky_w_m2 = Some((sim.sky.sun_w_m2 + sim.sky.sky_w_m2) as f32);
    renderer.sky_light_w_m2 = Some(sim.sky.sky_w_m2 as f32);
    renderer.set_sky(&sim.sky);
    let mut viewer = Viewer::new();
    viewer.blend = 1.0 / a.light_ticks as f32;
    let info = renderer.device().adapter_info();
    println!("{nx}×{ny}×{nz} cells, {} columns, image {width}×{height}, GPU: {} ({:?})", flora.columns.len(), info.name, info.backend);

    let tag = format!("timelapse-{}-s{}-y{}{}", a.scene, a.size, a.years, if a.tint { "" } else { "-raw" });
    let path = format!("{}/{tag}.mp4", a.out);
    let size = format!("{width}x{height}");
    let fps = a.fps.to_string();
    let mut video = encoder(&["-f", "rawvideo", "-pix_fmt", "rgba", "-s", &size, "-r", &fps, "-i", "-",
                              "-c:v", "libx264", "-pix_fmt", "yuv420p", "-crf", "16", "-preset", "veryfast", &path]);

    let total_days = a.years as u64 * 365;
    let frames = total_days.div_ceil(a.days_per_frame as u64);
    let last_year_from = total_days.saturating_sub(365);
    let mut sheet: Vec<Option<(u32, Vec<u8>, String)>> = vec![None; SHEET.len()];
    let (mut grow_s, mut tick_s, mut render_s) = (0.0, 0.0, 0.0);
    let started = Instant::now();
    if a.tick_world {
        // Light first, so the first frame isn't dark.
        for _ in 0..a.light_ticks { let t = Instant::now(); sim.step(); viewer.view_sim(&sim); tick_s += t.elapsed().as_secs_f64() }
    }
    for f in 0..=frames {
        if f > 0 {
            let d = a.days_per_frame.min((total_days - flora.day) as u32);
            let t = Instant::now();
            flora.grow_days(&mut sim, d);
            grow_s += t.elapsed().as_secs_f64();
            if let Some(bad) = sim.first_impossible() { panic!("day {}: impossible store after growth: {bad:?}", flora.day) }
        }
        let t = Instant::now();
        let mut view = None;
        if a.tick_world {
            for _ in 0..a.light_ticks { sim.step(); view = Some(viewer.view_sim(&sim)) }
            if let Some(bad) = sim.first_impossible() { panic!("day {}: impossible store after ticks: {bad:?}", flora.day) }
        } else {
            // View only: light a copy of the world for a few ticks and draw
            // the copy; the run itself stays on the growth clock alone.
            sim.sync();
            let mut lit = Sim::new(sim.world.clone(), sim.sky);
            let mut fresh = Viewer::new();
            fresh.blend = 1.0 / a.light_ticks as f32;
            for _ in 0..a.light_ticks { lit.step(); view = Some(fresh.view_sim(&lit)) }
        }
        tick_s += t.elapsed().as_secs_f64();
        let mut view = view.unwrap();
        let t = Instant::now();
        if a.tint { tint_grass(&mut view, &flora, &sim.world) }
        let px = renderer.render(&view, &camera);
        // Caption: year and month, and the live grass on the patch.
        let doy = flora.doy();
        let caption = format!("Year {}  {}", flora.day / 365 + 1, MONTHS[month(doy)]);
        let live_g = flora.live_grass_mass(&sim) / 1_000_000;
        let all_g = flora.grass_mass(&sim) / 1_000_000;
        let k = (a.scale as i32 / 2).max(1);
        let mut c = Canvas { w: width, h: height, px };
        c.rect(0, 0, fv_render::layers::text_width(&caption, k) + 8 * k, 12 * k, [14, 14, 18]);
        c.text(4 * k, 2 * k, &caption, [235, 235, 235], k);
        // A bar: live share of the grass on the patch.
        let bar_w = 60 * k;
        let live = if all_g > 0 { live_g as f32 / all_g as f32 } else { 0.0 };
        c.rect(0, 12 * k, bar_w + 8 * k, 6 * k, [14, 14, 18]);
        c.rect(4 * k, 13 * k, bar_w, 3 * k, STRAW);
        c.rect(4 * k, 13 * k, (bar_w as f32 * live) as i32, 3 * k, [110, 150, 60]);
        video.stdin.as_mut().unwrap().write_all(&c.px).expect("write to ffmpeg");
        render_s += t.elapsed().as_secs_f64();
        if f % 13 == 0 || f == frames {
            println!("day {:4} {caption}: grass {all_g} g, live {live_g} g, columns with grass {}, undone {}", flora.day,
                     flora.columns.iter().filter(|c| c.has_grass(&sim.world)).count(), flora.tally.undone);
        }
        if flora.day >= last_year_from {
            for (slot, &(target, name)) in sheet.iter_mut().zip(&SHEET) {
                let dist = |d: u32| { let x = d.abs_diff(target); x.min(365 - x) };
                if slot.as_ref().is_none_or(|(d, _, _)| dist(doy) < dist(*d)) {
                    *slot = Some((doy, c.px.clone(), format!("{name} (Y{} {})", flora.day / 365 + 1, MONTHS[month(doy)])));
                }
            }
        }
    }
    drop(video.stdin.take());
    assert!(video.wait().expect("ffmpeg").success(), "ffmpeg failed");
    println!("{path}");

    // The contact sheet, in calendar order from the run's start.
    let mut stills: Vec<(u32, Vec<u8>, String)> = sheet.into_iter().flatten().collect();
    stills.sort_by_key(|(d, _, _)| (d + 365 - a.start_doy) % 365);
    let refs: Vec<(&[u8], &str)> = stills.iter().map(|(_, p, l)| (&p[..], l.as_str())).collect();
    let (px, w, h) = tile(&refs, width, height, 3);
    let sheet_path = format!("{}/{tag}_sheet.png", a.out);
    write_png(&sheet_path, w, h, &px);
    println!("{sheet_path}");

    assert_eq!(sim.energy_gap(), 0, "energy gap");
    assert_eq!(sim.mass_gap(), 0, "mass gap");
    assert!(sim.first_impossible().is_none(), "impossible store {:?}", sim.first_impossible());
    let wall = started.elapsed().as_secs_f64();
    println!("books exact (energy gap 0, mass gap 0); hash {:016x}", sim.hash());
    println!("{} frames, {:.1} s wall: {:.1} s per simulated year; per frame {:.0} ms growth, {:.0} ms ticks ({} for light), {:.0} ms render+encode",
             frames + 1, wall, wall / a.years.max(1) as f64, grow_s * 1e3 / frames.max(1) as f64, tick_s * 1e3 / (frames + 1) as f64, a.light_ticks, render_s * 1e3 / (frames + 1) as f64);
}

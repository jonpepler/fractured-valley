//! Time-lapses of rot, drawn with fv-render's pixel art (a view tool: the
//! run is fv-rot's slow clock alone; floats only in the drawing).
//!
//!   VK_ICD_FILENAMES=/usr/share/vulkan/icd.d/lvp_icd.json \
//!   cargo run -p fv-rot --example scenes -- --scene carcass
//!
//! Scenes (`--scene`):
//!   carcass  a 4×3×2 carcass of flesh on soil at 20 °C for 60 days; flesh
//!            drawn from fresh red through dark brown to grey as its organic
//!            matter falls (a view-only colour edit), caption in degree-days
//!   food     two food stores (moisture 600 ‰) on a stone shelf split by a
//!            low wall, the left held at 4 °C and the right at 25 °C, for 14
//!            days; mould from `Rot::covers` (drawn by the renderer)
//!   litter   a forest floor (soil, a layer of leaf litter, a wet log) at
//!            12 °C for 5 years: litter thins and turns to soil, mould on the log
//!   pond     a still pool with leaf litter on its bank and in the water, at
//!            15 °C for 3 years (organic loading only: algae and O₂ drawdown
//!            are later work)
//!
//! Each frame advances the slow clock, then lights a throwaway copy of the
//! world for a few ticks and draws the copy (as fv-plants' timelapse does).
//! Covers go to the renderer through `set_living`. Writes
//! `<out>/<command>.mp4` and `<out>/<command>.png` (a contact sheet), where
//! `<command>` is the cargo command line as a file name. Options: `--out DIR`
//! (default /home/user/fractured-valley-store/videos/rot), `--scale N`,
//! `--fps N`. Asserts the books are exact at the end.

use fv_core::cell::{Cell, VOLATILE};
use fv_core::rad::Sky;
use fv_core::sim::Sim;
use fv_core::substance::*;
use fv_core::units::*;
use fv_core::view::{View, Viewer};
use fv_core::world::World;
use fv_render::layers::{tile, Canvas};
use fv_render::{Camera, Renderer};
use fv_rot::kin::DAY_MS;
use fv_rot::*;
use std::io::Write;
use std::process::{Command as Process, Stdio};
use std::time::Instant;

struct Args { scene: String, out: String, scale: u32, fps: u32, raw: Vec<String> }

fn args() -> Args {
    let raw: Vec<String> = std::env::args().skip(1).collect();
    let mut a = Args { scene: "carcass".into(), out: "/home/user/fractured-valley-store/videos/rot".into(), scale: 0, fps: 15, raw: raw.clone() };
    for pair in raw.chunks(2) {
        let (key, value) = (pair[0].as_str(), pair.get(1).map(String::as_str).unwrap_or(""));
        let num = || value.parse::<u32>().unwrap_or_else(|_| panic!("{key} needs a number, got {value:?}"));
        match key {
            "--scene" => { assert!(["carcass", "food", "litter", "pond"].contains(&value), "--scene is carcass, food, litter or pond"); a.scene = value.into() }
            "--out" => a.out = value.into(),
            "--scale" => a.scale = num().max(1),
            "--fps" => a.fps = num().max(1),
            _ => panic!("unknown option {key}"),
        }
    }
    a
}

/// What a scene tracks for its caption: named groups of cells whose dry
/// organic matter (`solid[VOLATILE]`) is summed against the start.
struct Group { cells: Vec<[usize; 3]>, start: i64 }

struct Scene {
    sim: Sim,
    title: &'static str,
    /// Simulated days, and days per frame.
    days: f64,
    per_frame: f64,
    groups: Vec<Group>,
    /// Temperature for the caption, °C (one scene-wide, or per group).
    temps: Vec<i64>,
    /// Camera: the cell at the picture's centre, and screen pixels per sprite pixel.
    centre: [i32; 3],
    scale: u32,
}

fn organic(sim: &Sim, cells: &[[usize; 3]]) -> i64 { cells.iter().map(|a| sim.world.get(a[0], a[1], a[2]).solid[VOLATILE].0).sum() }

fn group(sim: &Sim, cells: Vec<[usize; 3]>) -> Group { let start = organic(sim, &cells); Group { cells, start } }

fn carcass() -> Scene {
    let t = celsius(20);
    let mut w = World::new(14, 12, 8, 1, t);
    let (flesh, _) = subs::add_local(&mut w.subs);
    let soil = Cell::solid_of(SOIL, 1000, 250, t, &w.subs);
    for y in 0..w.ny { for x in 0..w.nx { for z in 0..2 { w.set(x, y, z, soil) } } }
    let mut cells = Vec::new();
    for x in 5..9 { for y in 4..7 { for z in 2..4 { w.set(x, y, z, Cell::solid_of(flesh, 1000, 2_300, t, &w.subs)); cells.push([x, y, z]) } } }
    let sim = Sim::new(w, Sky::NIGHT);
    let g = group(&sim, cells);
    Scene { sim, title: "carcass", days: 60.0, per_frame: 0.5, groups: vec![g], temps: vec![20], centre: [7, 5, 2], scale: 12 }
}

fn food() -> Scene {
    let (cold, warm) = (celsius(4), celsius(25));
    let mut w = World::new(16, 10, 6, 1, celsius(15));
    let (_, food) = subs::add_local(&mut w.subs);
    let (mut left, mut right) = (Vec::new(), Vec::new());
    for y in 0..w.ny { for x in 0..w.nx {
        let t = if x < 8 { cold } else { warm };
        w.set(x, y, 0, Cell::solid_of(STONE, 1000, 2, t, &w.subs));
        // A low insulating stone wall between the halves.
        if x == 8 { w.set(x, y, 1, Cell::solid_of(STONE, 1000, 2, celsius(15), &w.subs)) }
        // Air at each side's temperature (the slow clock keeps cells as they are).
        if x != 8 { for z in 1..w.nz { let mut a = *w.get(x, y, z); a.set_temperature(t, &w.subs); w.set(x, y, z, a) } }
    }}
    for y in 3..7 { for z in 1..3 {
        for x in 2..6 { w.set(x, y, z, Cell::solid_of(food, 1000, 600, cold, &w.subs)); left.push([x, y, z]) }
        for x in 10..14 { w.set(x, y, z, Cell::solid_of(food, 1000, 600, warm, &w.subs)); right.push([x, y, z]) }
    }}
    let sim = Sim::new(w, Sky::NIGHT);
    let groups = vec![group(&sim, left), group(&sim, right)];
    Scene { sim, title: "food stores", days: 14.0, per_frame: 0.125, groups, temps: vec![4, 25], centre: [8, 5, 1], scale: 12 }
}

fn litter() -> Scene {
    let t = celsius(12);
    let mut w = World::new(16, 12, 8, 1, t);
    let soil = Cell::solid_of(SOIL, 1000, 250, t, &w.subs);
    let wood = Cell::solid_of(WOOD, 1000, 600, t, &w.subs);
    let (mut leaf, mut log) = (Vec::new(), Vec::new());
    for y in 0..w.ny { for x in 0..w.nx {
        for z in 0..3 { w.set(x, y, z, soil) }
        // Patchy wetness (drier to soaked), so the litter rots unevenly.
        let wet = 500 + (fv_core::rng::hash(3, x as u64, y as u64, 0) % 1_500) as i64;
        w.set(x, y, 3, Cell::solid_of(LEAVES, 1000, wet, t, &w.subs));
        leaf.push([x, y, 3]);
    }}
    for x in 3..13 { w.set(x, 6, 4, wood); log.push([x, 6, 4]) }
    let sim = Sim::new(w, Sky::NIGHT);
    let groups = vec![group(&sim, leaf), group(&sim, log)];
    Scene { sim, title: "forest floor", days: 5.0 * 365.0, per_frame: 7.0, groups, temps: vec![12], centre: [8, 7, 3], scale: 10 }
}

fn pond() -> Scene {
    let t = celsius(15);
    let mut w = World::new(24, 16, 8, 1, t);
    let (nx, ny) = (w.nx, w.ny);
    let stone = Cell::solid_of(STONE, 1000, 2, t, &w.subs);
    let soil = Cell::solid_of(SOIL, 1000, 300, t, &w.subs);
    let water = Cell::puddle(100, t, &w.subs);
    let pit = |x: usize, y: usize| (6..18).contains(&x) && (5..13).contains(&y);
    let mut cells = Vec::new();
    // Soil to z = 4, the pool one cell deep (z = 4), its surface level with the bank.
    for y in 0..ny { for x in 0..nx {
        w.set(x, y, 0, stone);
        for z in 1..5 { w.set(x, y, z, if pit(x, y) && z == 4 { water } else { soil }) }
    }}
    let mut leaf = |w: &mut World, x: usize, y: usize, z: usize, wet: i64| { w.set(x, y, z, Cell::solid_of(LEAVES, 1000, wet, t, &w.subs)); cells.push([x, y, z]) };
    // Leaves drifted on the far banks, thinning away from the water.
    for y in 1..5 { for x in 3..20 { if fv_core::rng::hash(5, x as u64, y as u64, 0) % 10 < 3 + 2 * y as u64 { leaf(&mut w, x, y, 5, 1_500) } } }
    for y in 5..13 { for x in 2..6 { if fv_core::rng::hash(5, x as u64, y as u64, 1) % 10 < 3 + 2 * (x as u64 - 2) { leaf(&mut w, x, y, 5, 1_500) } } }
    // Soaked leaves in the shallows at the water's edge, and a few sunk into the bottom.
    for y in 5..13 { for x in 6..18 {
        let edge = (x - 6).min(y - 5);
        let h = fv_core::rng::hash(9, x as u64, y as u64, 0) % 10;
        if edge == 0 && h < 6 || edge == 1 && h < 3 { leaf(&mut w, x, y, 4, 2_500) }
        else if edge >= 2 && h < 2 { leaf(&mut w, x, y, 3, 2_500) }
    }}
    let sim = Sim::new(w, Sky::NIGHT);
    let groups = vec![group(&sim, cells)];
    Scene { sim, title: "pond (organic loading only; algae and O2 drawdown to come)", days: 3.0 * 365.0, per_frame: 5.0, groups, temps: vec![15], centre: [12, 8, 3], scale: 8 }
}

/// Flesh colours, fresh red → dark brown → grey, by organic matter lost.
const FLESH_RAMP: &[(f32, [u8; 3])] = &[(0.0, [176, 52, 48]), (0.3, [158, 96, 52]), (0.6, [136, 128, 100]), (1.0, [168, 164, 154])];
/// Leaf litter, fresh tan-brown → dark rotted brown, by organic matter lost
/// (up to 75 %).
const LITTER_RAMP: &[(f32, [u8; 3])] = &[(0.0, [176, 124, 58]), (0.5, [128, 86, 46]), (1.0, [78, 56, 38])];
/// Litter turned to soil (`Rot::humified`): dark humus.
const HUMUS: [u8; 3] = [52, 38, 30];
const LEVELS: usize = 16;

fn ramp(stops: &[(f32, [u8; 3])], f: f32) -> [u8; 3] {
    let f = f.clamp(0.0, 1.0);
    for w in stops.windows(2) {
        let ((a, ca), (b, cb)) = (w[0], w[1]);
        if f <= b {
            let s = (f - a) / (b - a);
            return std::array::from_fn(|k| (ca[k] as f32 + (cb[k] as f32 - ca[k] as f32) * s).round() as u8);
        }
    }
    stops[stops.len() - 1].1
}

fn level(f: f32) -> u8 { ((f.clamp(0.0, 1.0) * (LEVELS - 1) as f32).round() as usize).min(LEVELS - 1) as u8 }

/// The view-only edit (colour slots appended to the view's palette, as
/// fv-plants' timelapse does for grass): rotting cells are drawn uncharred
/// and not ashen (fv-core's view reads "char" and "left" from organic
/// matter short of a full cell, so rot would look burnt); flesh and leaf
/// litter take a colour by how much is left; litter turned to soil is drawn
/// as dark humus, a full cell.
fn tint(view: &mut View, sim: &Sim, rot: &Rot) {
    let flesh_base = view.colours.len() as u8;
    for k in 0..LEVELS { view.colours.push(ramp(FLESH_RAMP, k as f32 / (LEVELS - 1) as f32)) }
    let litter_base = view.colours.len() as u8;
    for k in 0..LEVELS { view.colours.push(ramp(LITTER_RAMP, k as f32 / (LEVELS - 1) as f32)) }
    let humus = view.colours.len() as u8;
    view.colours.push(HUMUS);
    let (nx, ny) = (view.nx, view.ny);
    for (at, p) in &rot.patches {
        let c = &mut view.cells[(at[2] * ny + at[1]) * nx + at[0]];
        if c.kind == fv_core::view::AIR { continue }
        let left = rot.rot_state(*at).map_or(1000, |s| s.left_permille);
        match p.kind {
            // Humified litter: a soil cell holding far less than a full one.
            Kind::Soil => if c.left < 128 { c.substance = humus; c.char = 0; c.left = 255 },
            Kind::Litter => { c.substance = litter_base + level((1.0 - left as f32 / 1000.0) / 0.75); c.char = 0; c.left = 255 }
            Kind::Wood | Kind::Food => c.char = 0,
            Kind::Flesh => {
                c.char = 0;
                // Most colour change over the first 70 % lost.
                c.substance = flesh_base + level((1.0 - left as f32 / 1000.0) / 0.7);
                // The carcass slumps: cells with no flesh above them drop out
                // of the drawing one by one (in a fixed scattered order) as
                // the carcass's organic matter falls from 90 % to 45 %; the
                // cells under them stay. View only: the cells keep their matter.
                let above = at[2] + 1 < sim.world.nz && subs::is_flesh(&sim.world.subs, sim.world.get(at[0], at[1], at[2] + 1).substance);
                let gone = ((900 - left) as f32 / 450.0).clamp(0.0, 1.0);
                let rank = (fv_core::rng::hash(7, at[0] as u64, at[1] as u64, at[2] as u64) % 1000) as f32 / 1000.0;
                if !above && rank < gone { *c = fv_core::view::ViewCell { light: c.light, ..Default::default() } }
            }
        }
    }
}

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

fn day_label(d: f64) -> String {
    if d >= 365.0 { format!("year {:.1} (day {:.0})", d / 365.0, d) } else if d < 20.0 { format!("day {d:.1}") } else { format!("day {d:.0}") }
}

fn main() {
    let a = args();
    std::fs::create_dir_all(&a.out).expect("make output directory");
    let mut s = match a.scene.as_str() { "food" => food(), "litter" => litter(), "pond" => pond(), _ => carcass() };
    let mut rot = Rot::new();
    let mut adopted = rot.adopt_all(&s.sim);
    // The scenes' logs are dead wood (adopt_all never takes wood itself).
    for z in 0..s.sim.world.nz { for y in 0..s.sim.world.ny { for x in 0..s.sim.world.nx {
        if s.sim.world.get(x, y, z).substance == WOOD && rot.adopt(&s.sim, [x, y, z]) { adopted += 1 }
    }}}
    let (nx, ny, nz) = (s.sim.world.nx, s.sim.world.ny, s.sim.world.nz);

    let scale = if a.scale > 0 { a.scale } else { s.scale };
    let (rw, rh) = (720u32, 480u32);
    let k = 2;
    let band = (3 * 12 * k + 8) as u32;
    let (width, height) = (rw.max(720).next_multiple_of(2), (rh + band).next_multiple_of(2));
    let camera = Camera { centre: s.centre, scale };
    let sky = Sky::afternoon();
    let mut renderer = Renderer::new_headless(rw, rh).expect("GPU");
    renderer.exposure.sky_w_m2 = Some((sky.sun_w_m2 + sky.sky_w_m2) as f32);
    renderer.sky_light_w_m2 = Some(sky.sky_w_m2 as f32);
    println!("{}: {nx}×{ny}×{nz} cells, {adopted} patches, image {width}×{height}", s.title);

    // Named after the command that made it.
    let release = if cfg!(debug_assertions) { "" } else { "-release" };
    let tag = format!("cargo-run{release}-p-fv-rot-example-scenes{}", a.raw.iter().map(|r| if r.starts_with("--") { r.clone() } else { format!("-{}", r.replace(['/', ' '], "_")) }).collect::<String>());
    let path = format!("{}/{tag}.mp4", a.out);
    let size = format!("{width}x{height}");
    let fps = a.fps.to_string();
    let mut video = encoder(&["-f", "rawvideo", "-pix_fmt", "rgba", "-s", &size, "-r", &fps, "-i", "-",
                              "-c:v", "libx264", "-pix_fmt", "yuv420p", "-crf", "20", "-preset", "veryfast", &path]);

    let frames = (s.days / s.per_frame).round() as u64;
    let step_ms = (s.per_frame * DAY_MS as f64).round() as i64;
    let sheet_at: Vec<u64> = (0..6).map(|i| i * frames / 5).collect();
    let mut sheet: Vec<(Vec<u8>, String)> = Vec::new();
    let started = Instant::now();
    for f in 0..=frames {
        if f > 0 { rot.advance(&mut s.sim, step_ms) }
        let day = f as f64 * s.per_frame;
        // Light a throwaway copy for a few ticks; the run stays on the slow clock.
        s.sim.sync();
        let mut lit = Sim::new(s.sim.world.clone(), sky);
        let mut viewer = Viewer::new();
        viewer.blend = 0.25;
        let mut view = None;
        for _ in 0..4 { lit.step(); view = Some(viewer.view_sim(&lit)) }
        let mut view = view.unwrap();
        tint(&mut view, &s.sim, &rot);
        renderer.set_living(fv_draw::Living { covers: rot.covers(&s.sim), ..Default::default() });
        let px = renderer.render(&view, &camera);

        let mut c = Canvas::new(width, height, [14, 14, 18]);
        c.blit(&px, rw, rh, ((width - rw) / 2) as i32, band as i32);
        let pct = |g: &Group| if g.start > 0 { 100.0 * organic(&s.sim, &g.cells) as f64 / g.start as f64 } else { 0.0 };
        let mut lines = vec![s.title.to_string()];
        match a.scene.as_str() {
            "carcass" => {
                lines.push(format!("{}  20C  {:.0} degree-days", day_label(day), day * 20.0));
                let st = rot.rot_state([5, 4, 3]).map(|r| format!("{:?}", r.stage)).unwrap_or_default();
                lines.push(format!("organic matter left {:.0}%  stage {st}", pct(&s.groups[0])));
            }
            "food" => {
                lines.push(format!("{}   left 4C | right 25C", day_label(day)));
                let spoiled = |g: &Group| g.cells.iter().filter(|&&at| rot.rot_state(at).is_some_and(|r| r.spoiled)).count() * 100 / g.cells.len();
                lines.push(format!("OM left {:.0}% / {:.0}%  spoiled {}% / {}%", pct(&s.groups[0]), pct(&s.groups[1]), spoiled(&s.groups[0]), spoiled(&s.groups[1])));
            }
            "litter" => {
                lines.push(format!("{}  {}C  humified cells {}", day_label(day), s.temps[0], rot.humified));
                lines.push(format!("OM left: litter {:.0}%  log {:.0}%", pct(&s.groups[0]), pct(&s.groups[1])));
            }
            _ => {
                lines[0] = "pond (organic loading only;".into();
                lines.push("  algae and O2 drawdown to come)".into());
                lines.push(format!("{}  {}C  litter OM {:.0}%  humified {}", day_label(day), s.temps[0], pct(&s.groups[0]), rot.humified));
            }
        }
        for (i, l) in lines.iter().enumerate() { c.text(4 * k, (2 + 12 * i as i32) * k, l, [235, 235, 235], k) }
        video.stdin.as_mut().unwrap().write_all(&c.px).expect("write to ffmpeg");
        if sheet_at.contains(&f) { sheet.push((c.px.clone(), day_label(day))) }
        if f % 20 == 0 || f == frames {
            // Litter share of the organic matter in litter patches (humified below `humified_below` ‰).
            let (lit, org) = rot.patches.values().filter(|p| p.kind == Kind::Litter).fold((0i128, 0i128), |(l, o), p| (l + p.litter() as i128, o + p.organic() as i128));
            println!("frame {f}/{frames} {} | litter share {} ‰ | {} s", lines[1..].join(" | "), if org > 0 { lit * 1000 / org } else { 0 }, started.elapsed().as_secs())
        }
    }
    drop(video.stdin.take());
    assert!(video.wait().expect("ffmpeg").success(), "ffmpeg failed");
    println!("{path}");
    let refs: Vec<(&[u8], &str)> = sheet.iter().map(|(p, l)| (&p[..], l.as_str())).collect();
    let (px, w, h) = tile(&refs, width, height, 3);
    let sheet_path = format!("{}/{tag}.png", a.out);
    write_png(&sheet_path, w, h, &px);
    println!("{sheet_path}");

    assert_eq!(s.sim.energy_gap(), 0, "energy gap");
    assert_eq!(s.sim.mass_gap(), 0, "mass gap");
    assert!(s.sim.first_impossible().is_none(), "impossible store {:?}", s.sim.first_impossible());
    rot.check(&s.sim).unwrap_or_else(|e| panic!("labels: {e}"));
    println!("books exact (energy gap 0, mass gap 0, labels check), refused {}, {:.1} s", rot.refused, started.elapsed().as_secs_f64());
}

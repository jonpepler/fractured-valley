//! Build a scene, run the simulation, render frames and pipe them to ffmpeg.
//!
//!   VK_ICD_FILENAMES=/usr/share/vulkan/icd.d/lvp_icd.json \
//!   cargo run --release -p fv-render --example record -- --scene night-crib --size 64 --ticks 600
//!
//! Options (all optional):
//!   --scene S       tree, dead-tree, campfire, grass, post, puddle, puddle-shade, or the valley
//!   --sky day|night|moon afternoon sun, a clear moonless night, or a clear
//!                   night under a full moon (~0.25 lux)
//!   --size N        world is N×N cells (10 cm each), default 64
//!   --height N      world height in cells, default 64
//!   --seed N        terrain seed, default 7
//!   --ticks N       ticks to simulate (50 ms each), default 600
//!   --step N        render every Nth tick, default 4
//!   --scale N       screen pixels per sprite pixel, default 3
//!   --stills N      PNG stills spread over the run, default 4
//!   --fps N         video frame rate, default 20
//!   --torch-j N     joules the torch puts into each lit cell per tick, default 250
//!   --torch-ticks N how many ticks the torch is held, default 80
//!   --focus F       world (frame the whole box, default) or crib (close up on the fire)
//!   --radiation M   packets (Monte Carlo) or field (discrete ordinates); default: the sim's
//!   --light-ticks N average packet light over about N ticks (view only), default 10;
//!                   more for time-lapses and dim light, where few packets land.
//!                   Frames start once the light has averaged over that long.
//!   --layers L,...  draw the run as these layers, each its own video, plus
//!                   all of them tiled: normal (the picture), heat, wind,
//!                   light, gas, fire, water. One run, stepped once: every
//!                   video shows the exact same ticks.
//!   --compare K=A,B run the same scene once per value of K, in lockstep,
//!                   and tile them (one row per value, a column per layer;
//!                   side by side for one layer). K is radiation (packets
//!                   or field). Settings chosen at build time, such as the
//!                   wind's block size (FV_WIND_FR), can't share a process:
//!                   fv-render/compare-builds.sh builds and runs each and
//!                   tiles them.
//!   --overlay S     several quantities in false colour on one picture, e.g.
//!                   heat:#f00:0.5,wind:#0ff:0.7,o2:#3af:0.4 (name:colour:opacity;
//!                   names: heat, wind, fire, light, water, or a gas). Adds the
//!                   layer "overlay" (its own video, and a tile with --layers).
//!   --gas S         the gas filter: each named gas in its colour, the rest
//!                   hidden, e.g. o2=#3af,fuel=#f80,soot=#ddd (gases: o2, n2,
//!                   co2, vapour, fuel, soot, drops, and o2-deficit: oxygen used
//!                   up; =colour:opacity also works).
//!                   Joins --overlay's list.
//!   --overlay-base B normal (the picture underneath, default) or none
//!   --out DIR       output directory
//! Writes DIR/<scene>-<sky>-<focus>.mp4 and stills; with --layers also
//! DIR/<…>_<layer>.mp4 per layer and DIR/<…>_layers.mp4 (tiled); with
//! --compare DIR/<…>_compare-<K>.mp4. Prints each run's final hash
//! (recording never changes it).

use fv_core::rad::{Radiation, Sky};
use fv_core::scene::valley;
use fv_core::cell::Cell;
use fv_core::sim::{Command, Scheduled, Sim};
use fv_core::substance::*;
use fv_core::units::joules;
use fv_core::view::{probe, Viewer};
use fv_render::layers::{tile, Layer, LayerViewer};
use fv_render::{Camera, Renderer};
use std::io::Write;
use std::process::{Command as Process, Stdio};
use std::time::Instant;

const DEFAULT_OUT: &str = "render";

struct Args {
    scene: String,
    sky: String,
    size: usize,
    height: usize,
    seed: u64,
    ticks: u64,
    step: u64,
    scale: u32,
    stills: u64,
    fps: u32,
    torch_j: i64,
    torch_ticks: u64,
    focus: String,
    radiation: Option<Radiation>,
    light_ticks: u64,
    layers: Vec<String>,
    compare: Option<(String, Vec<String>)>,
    overlays: Vec<fv_render::overlay::Overlay>,
    overlay_base: bool,
    out: String,
}

fn args() -> Args {
    let mut a = Args { scene: "tree".into(), sky: "day".into(), size: 64, height: 64, seed: 7, ticks: 600, step: 4, scale: 3, stills: 4, fps: 20, torch_j: 250, torch_ticks: 80, focus: "close".into(), radiation: None, light_ticks: 10, layers: Vec::new(), compare: None, overlays: Vec::new(), overlay_base: true, out: DEFAULT_OUT.into() };
    let raw: Vec<String> = std::env::args().skip(1).collect();
    for pair in raw.chunks(2) {
        let (key, value) = (pair[0].as_str(), pair.get(1).map(String::as_str).unwrap_or(""));
        let num = || value.parse::<u64>().unwrap_or_else(|_| panic!("{key} needs a number, got {value:?}"));
        match key {
            "--scene" => a.scene = value.into(),
            "--sky" => a.sky = value.into(),
            "--size" => a.size = num() as usize,
            "--height" => a.height = num() as usize,
            "--seed" => a.seed = num(),
            "--ticks" => a.ticks = num(),
            "--step" => a.step = num().max(1),
            "--scale" => a.scale = num().max(1) as u32,
            "--stills" => a.stills = num(),
            "--fps" => a.fps = num() as u32,
            "--torch-j" => a.torch_j = num() as i64,
            "--torch-ticks" => a.torch_ticks = num(),
            "--focus" => a.focus = value.into(),
            "--out" => a.out = value.into(),
            "--light-ticks" => a.light_ticks = num().max(1),
            "--layers" => {
                a.layers = value.split(',').map(str::to_string).collect();
                for l in &a.layers { assert!(l == "normal" || l == "overlay" || Layer::parse(l).is_some(), "unknown layer {l:?}: normal, overlay, heat, wind, light, gas, fire, water") }
            }
            "--overlay" => a.overlays.extend(fv_render::overlay::parse_overlays(value).unwrap_or_else(|e| panic!("--overlay: {e}"))),
            "--gas" => a.overlays.extend(fv_render::overlay::parse_gas_filter(value).unwrap_or_else(|e| panic!("--gas: {e}"))),
            "--overlay-base" => a.overlay_base = match value { "normal" => true, "none" => false, _ => panic!("--overlay-base is normal or none") },
            "--compare" => {
                let (k, v) = value.split_once('=').expect("--compare KEY=A,B");
                a.compare = Some((k.into(), v.split(',').map(str::to_string).collect()));
            }
            "--radiation" => a.radiation = Some(match value { "field" => Radiation::Field, "packets" => Radiation::Packets, _ => panic!("--radiation is packets or field") }),
            _ => panic!("unknown option {key}"),
        }
    }
    a
}

/// A scene: the world, where the torch goes, the camera's centre (cells)
/// and native image size for a close framing, and an optional stand-in for
/// slow burning (applied before each tick; its matter and energy are booked
/// as leaving).
struct Scene {
    world: fv_core::world::World,
    torch: Vec<(usize, usize, usize)>,
    centre: [i32; 3],
    frame: (usize, usize),
    char_post: Option<(usize, usize, usize)>,
}

fn build_scene(a: &Args) -> Scene {
    let ground_of = |w: &fv_core::world::World, x: usize, y: usize| (0..w.nz).rev().find(|&z| w.get(x, y, z).substance != 0).unwrap_or(0);
    match a.scene.as_str() {
        "tree" | "dead-tree" => {
            let (w, torch) = fv_core::scene::crib_and_tree(a.seed, a.size, a.height, a.scene == "dead-tree");
            let torch = torch.iter().enumerate().filter(|(i, _)| i % 3 == 0).map(|(_, p)| (p[0], p[1], p[2])).collect();
            let (n, h) = (a.size as i32, a.height as i32);
            Scene { world: w, torch, centre: [n / 2, n / 2, h / 3], frame: (2 * (a.size * 2) + 16, a.size * 2 + a.height + 24), char_post: None }
        }
        "campfire" => {
            let f = fv_core::scene::campfire(a.size, a.height);
            let (cx, cy, _) = f.fire;
            Scene { world: f.world, torch: f.torch, centre: [(cx + 2) as i32, (cy + 2) as i32, 6], frame: (200, 150), char_post: None }
        }
        "grass" => {
            // A field of dry grass on soil, lit along one edge.
            let mut w = fv_core::world::World::new(a.size, a.size, a.height, a.seed, fv_core::units::celsius(15));
            let subs = w.subs.clone();
            let t = fv_core::units::celsius(15);
            let soil = Cell::solid_of(SOIL, 1000, 150, t, &subs);
            let grass = Cell::solid_of(GRASS, 1000, 100, t, &subs);
            let n = a.size;
            for y in 0..n { for x in 0..n { for z in 0..4 { w.set(x, y, z, soil) } w.set(x, y, 4, grass) } }
            fv_core::scene::bond_all(&mut w, fv_core::scene::natural_bonds);
            let torch = (2..n - 2).map(|x| (x, 2, 4)).collect();
            Scene { world: w, torch, centre: [(n / 2) as i32, (n / 2) as i32, 4], frame: (2 * (n * 2) + 16, n * 2 + 24), char_post: None }
        }
        "puddle" | "puddle-shade" => {
            // A thin puddle on stone after rain (air 20 °C, 85 %), deepest in
            // the middle (0.3 mm), thinnest at its rim (0.02 mm), so it dries
            // from the edge inward. "puddle-shade" stands a 1.2 m L-shaped
            // stone wall on the two sunward sides, which shades all of it; the
            // wall is behind the puddle from the camera, so it hides nothing.
            let t = fv_core::units::celsius(20);
            let mut w = fv_core::world::World::new(a.size, a.size, a.height, a.seed, t);
            let subs = w.subs.clone();
            let stone = Cell::solid_of(STONE, 1000, 2, t, &subs);
            let n = a.size;
            for z in 0..4 { for y in 0..n { for x in 0..n { w.set(x, y, z, stone) } } }
            if a.scene == "puddle-shade" {
                for z in 4..16.min(a.height) { for y in 0..n { for x in 0..n { if x < 2 || y < 2 { w.set(x, y, z, stone) } } } }
            }
            fv_core::scene::bond_all(&mut w, fv_core::scene::natural_bonds);
            let humid = |c: &mut Cell| {
                let ml = c.gas_volume_ml(&subs);
                if ml <= 0 || c.gas_mass().0 == 0 { return }
                let sat = fv_core::tables::tables().saturated_at(t);
                c.gas[Gas::Vapour as usize] = fv_core::units::Mass(sat * 85 / 100 * ml / CELL_VOLUME_ML);
                c.set_temperature(t, &subs);
            };
            for c in w.cells.iter_mut() { if c.substance == NONE { humid(c) } }
            let mut outside = w.outside_air;
            humid(&mut outside);
            w.outside_air = outside;
            let (centre, r) = (n as f64 / 2.0 + 1.0, 3.5);
            for y in 0..n { for x in 0..n {
                let d = ((x as f64 + 0.5 - centre).powi(2) + (y as f64 + 0.5 - centre).powi(2)).sqrt();
                if d > r { continue }
                let mut p = Cell::puddle_um((20.0 + 280.0 * (1.0 - d / r)) as i64, t, &subs);
                humid(&mut p);
                w.set(x, y, 4, p);
            }}
            Scene { world: w, torch: vec![], centre: [(n / 2) as i32, (n / 2) as i32, 5], frame: (2 * (n * 2) + 16, n * 2 + 48), char_post: None }
        }
        "post" => {
            let mut w = fv_core::world::World::new(a.size, a.size, a.height, a.seed, fv_core::units::celsius(18));
            let subs = w.subs.clone();
            let t = fv_core::units::celsius(18);
            let stone = Cell::solid_of(STONE, 1000, 2, t, &subs);
            let grass = Cell::solid_of(GRASS, 1000, 900, t, &subs);
            let wood = Cell::solid_of(WOOD, 1000, 120, t, &subs);
            let iron = Cell::solid_of(IRON, 1000, 0, t, &subs);
            let n = a.size;
            let c = n / 2 - 1;
            for z in 0..4 { for y in 0..n { for x in 0..n { w.set(x, y, z, stone) } } }
            for y in 0..n { for x in 0..n { w.set(x, y, 4, grass) } }
            for z in 4..14 { for y in c..c + 2 { for x in c..c + 2 { w.set(x, y, z, wood) } } }
            for z in 14..17 { for y in c - 1..c + 2 { for x in c..c + 3 { w.set(x, y, z, iron) } } }
            fv_core::scene::bond_all(&mut w, fv_core::scene::natural_bonds);
            let _ = ground_of;
            Scene { world: w, torch: vec![], centre: [c as i32, c as i32, 8], frame: (200, 170), char_post: Some((c, c, 4)) }
        }
        _ => {
            let v = valley(a.seed, a.size, a.height, 120);
            let (cx, cy) = v.crib;
            let torch: Vec<(usize, usize, usize)> = [(2, 2), (6, 3), (3, 7), (8, 8)].iter()
                .filter(|&&(dx, dy)| cx + dx < a.size && cy + dy < a.size)
                .map(|&(dx, dy)| (cx + dx, cy + dy, v.ground_at(cx + dx, cy + dy) + 1))
                .filter(|&(x, y, z)| v.world.get(x, y, z).substance == GRASS)
                .collect();
            let (nx, ny, nz) = (v.world.nx, v.world.ny, v.world.nz);
            Scene { world: v.world, torch, centre: [nx as i32 / 2, ny as i32 / 2, nz as i32 / 4], frame: (2 * (nx + ny) + 16, nx + ny + nz + 24), char_post: None }
        }
    }
}

/// One configuration of the run. With `--compare` there are several,
/// stepped in lockstep; each has its own camera state (exposure) and view
/// smoothing, so none sees another.
struct Run {
    label: String,
    sim: Sim,
    char_post: Option<(usize, usize, usize)>,
    renderer: Renderer,
    viewer: Viewer,
    layers: LayerViewer,
}

/// Set one `--compare` knob on a fresh simulation.
fn configure(sim: &mut Sim, key: &str, value: &str) {
    match key {
        "radiation" => sim.radiation = match value { "field" => Radiation::Field, "packets" => Radiation::Packets, _ => panic!("radiation is packets or field") },
        _ => panic!("--compare knows radiation, not {key:?} (build-time settings such as FV_WIND_FR: fv-render/compare-builds.sh)"),
    }
}

/// Start ffmpeg encoding raw RGBA frames to `path`.
fn encoder(path: &str, width: u32, height: u32, fps: u32) -> std::process::Child {
    Process::new("ffmpeg")
        .args(["-y", "-loglevel", "error", "-f", "rawvideo", "-pix_fmt", "rgba", "-s", &format!("{width}x{height}"), "-r", &fps.to_string(), "-i", "-",
               "-c:v", "libx264", "-pix_fmt", "yuv420p", "-crf", "16", "-preset", "veryfast", path])
        .stdin(Stdio::piped())
        .spawn()
        .expect("start ffmpeg")
}

fn main() {
    let a = args();
    let sky = match a.sky.as_str() { "night" => Sky::NIGHT, "moon" => Sky::moon(), _ => Sky::afternoon() };
    std::fs::create_dir_all(&a.out).expect("make output directory");
    let mut layers: Vec<String> = if a.layers.is_empty() { vec![if a.overlays.is_empty() { "normal" } else { "overlay" }.into()] } else { a.layers.clone() };
    if !a.overlays.is_empty() && !layers.iter().any(|l| l == "overlay") { layers.push("overlay".into()) }
    assert!(a.overlays.is_empty() == !layers.iter().any(|l| l == "overlay"), "the overlay layer needs --overlay or --gas");
    let want_overlay = !a.overlays.is_empty();
    let want_light = layers.iter().any(|l| l == "light") || a.overlays.iter().any(|o| o.what == fv_render::overlay::What::Light);
    let configs: Vec<(String, Option<(String, String)>)> = match &a.compare {
        Some((k, vs)) => vs.iter().map(|v| (format!("{k}={v}"), Some((k.clone(), v.clone())))).collect(),
        None => vec![(String::new(), None)],
    };
    // The scene's geometry (camera, torch) from one build; each run builds
    // its own world the same way.
    let scene = build_scene(&a);
    let base = scene.world.cells.len();
    let (native_w, native_h, centre) = match a.focus.as_str() {
        "close" => (scene.frame.0, scene.frame.1, scene.centre),
        _ => { let (nx, ny, nz) = (scene.world.nx, scene.world.ny, scene.world.nz); (2 * (nx + ny) + 16, nx + ny + nz + 24, [nx as i32 / 2, ny as i32 / 2, nz as i32 / 4]) }
    };
    let width = (native_w as u32 * a.scale).next_multiple_of(2);
    let height = (native_h as u32 * a.scale).next_multiple_of(2);
    let camera = Camera { centre, scale: a.scale };
    let slice_at = [centre[0].max(0) as usize, centre[1].max(0) as usize, centre[2].max(0) as usize];
    let mut runs: Vec<Run> = configs.iter().map(|(label, cfg)| {
        let s = build_scene(&a);
        let mut sim = Sim::new(s.world, sky);
        if let Some(r) = a.radiation { sim.radiation = r }
        if let Some((k, v)) = cfg { configure(&mut sim, k, v) }
        let mut seq = 0;
        for tick in 0..a.torch_ticks {
            for &(x, y, z) in &scene.torch {
                sim.schedule(Scheduled { tick, peer: 0, seq, command: Command::Heat { x: x as u16, y: y as u16, z: z as u16, energy: joules(a.torch_j) } });
                seq += 1;
            }
        }
        // View only: tally absorbed light by band for the light layer.
        sim.light.record_bands = want_light;
        let mut renderer = Renderer::new_headless(width, height).expect("GPU");
        // Tell the camera how bright the sky is, so it knows day from night.
        renderer.exposure.sky_w_m2 = Some((sim.sky.sun_w_m2 + sim.sky.sky_w_m2) as f32);
        renderer.sky_light_w_m2 = Some(sim.sky.sky_w_m2 as f32);
        renderer.set_sky(&sim.sky);
        let mut viewer = Viewer::new();
        viewer.blend = 1.0 / a.light_ticks as f32;
        let mut lv = LayerViewer::new();
        lv.blend = 1.0 / a.light_ticks as f32;
        Run { label: label.clone(), sim, char_post: s.char_post, renderer, viewer, layers: lv }
    }).collect();
    let tag = match a.radiation { Some(r) => format!("{}-{}-{}-{}", a.scene, a.sky, a.focus, format!("{r:?}").to_lowercase()), None => format!("{}-{}-{}", a.scene, a.sky, a.focus) };
    let info = runs[0].renderer.device().adapter_info();
    println!("{} cells, image {width}×{height}, GPU: {} ({:?})", base, info.name, info.backend);

    // Videos: one per layer (a single run), and the tiled one.
    let compare = a.compare.is_some();
    let tiles = runs.len() * layers.len();
    let cols = if compare { if layers.len() == 1 { runs.len() } else { layers.len() } } else { tiles.div_ceil((tiles as f64).sqrt().floor().max(1.0) as usize) };
    let mut videos: Vec<(String, std::process::Child)> = Vec::new();
    if !compare {
        for l in &layers {
            let path = if layers.len() == 1 && l == "normal" { format!("{}/{tag}.mp4", a.out) } else { format!("{}/{tag}_{l}.mp4", a.out) };
            videos.push((path.clone(), encoder(&path, width, height, a.fps)));
        }
    }
    let tiled = tiles > 1;
    // The tiled image's size, as `tile` makes it (2-pixel gaps, even).
    let (tile_w, tile_h) = (((width + 2) * cols as u32 - 2).next_multiple_of(2), ((height + 2) * tiles.div_ceil(cols) as u32 - 2).next_multiple_of(2));
    let tiled_path = match &a.compare { Some((k, _)) => format!("{}/{tag}_compare-{k}.mp4", a.out), None => format!("{}/{tag}_layers.mp4", a.out) };
    let mut tiled_video = tiled.then(|| encoder(&tiled_path, tile_w, tile_h, a.fps));

    let open_water = |sim: &Sim| -> i64 { sim.world.cells.iter().filter(|c| c.open_water()).map(|c| c.water.0).sum() };
    let water_at_start = open_water(&runs[0].sim);
    let still_every = if a.stills > 0 { (a.ticks / a.stills).max(1) } else { u64::MAX };
    let want_normal = layers.iter().any(|l| l == "normal") || (want_overlay && a.overlay_base);
    let (mut sim_time, mut render_time, mut frames) = (0.0, 0.0, 0);
    for tick in 0..=a.ticks {
        let t = Instant::now();
        let still = tick > 0 && tick % still_every == 0;
        let frame = !((tick % a.step != 0 && !still) || tick < a.light_ticks);
        let mut views = Vec::new();
        for run in runs.iter_mut() {
            // Stand-in for half an hour of fire at the post's foot (one side
            // first), shown in seconds: the burnt matter and its energy are
            // booked as leaving, so the books still balance.
            if let Some((px, py, pz)) = run.char_post { if tick < 300 {
                let sim = &mut run.sim;
                for z in pz..pz + 2 { for y in py..py + 2 { for (x, rate) in [(px, 40i64), (px + 1, 20)] {
                    let c = sim.world.get_mut(x, y, z);
                    let gone = c.solid[0].0 * rate / 1000;
                    let char_gone = c.solid[1].0 * rate / 2000;
                    c.solid[0].0 -= gone;
                    c.solid[1].0 -= char_gone;
                    sim.books.commands -= (gone * 15_600 + char_gone * 32_800) as i128;
                    sim.books.commands_mass -= (gone + char_gone) as i128;
                }}}
            }}
            run.sim.step();
            // The picture's light is smoothed every tick; so is the light layer's.
            let view = if want_normal { Some(run.viewer.view_sim(&run.sim)) } else { None };
            let probe = if want_light || (frame && layers.iter().any(|l| l != "normal")) { Some(probe(&run.sim)) } else { None };
            if let Some(p) = &probe { run.layers.observe(p) }
            views.push((view, probe));
        }
        sim_time += t.elapsed().as_secs_f64();
        if !frame { continue }
        let t = Instant::now();
        // Every tile of this tick: run by run, layer by layer.
        let mut images: Vec<(Vec<u8>, String)> = Vec::new();
        for (run, (view, probe)) in runs.iter_mut().zip(&views) {
            // The picture, drawn once, if any tile shows it.
            let picture = view.as_ref().map(|v| run.renderer.render(v, &camera));
            for l in &layers {
                let px = match l.as_str() {
                    "normal" => picture.clone().unwrap(),
                    "overlay" => fv_render::overlay::draw(probe.as_ref().unwrap(), &a.overlays, if a.overlay_base { picture.as_deref() } else { None }, &camera, width, height, run.layers.absorbed()),
                    name => run.layers.render(probe.as_ref().unwrap(), Layer::parse(name).unwrap(), slice_at, width, height),
                };
                // Tiles are labelled with their run; layers carry their own header.
                let label = match (run.label.is_empty(), l.as_str()) { (true, "normal") if tiled => "normal".into(), (true, _) => String::new(), (false, l) => format!("{} {l}", run.label) };
                images.push((px, label));
            }
        }
        render_time += t.elapsed().as_secs_f64();
        frames += 1;
        let tiled_px = tiled.then(|| {
            let refs: Vec<(&[u8], &str)> = images.iter().map(|(p, l)| (&p[..], l.as_str())).collect();
            tile(&refs, width, height, cols).0
        });
        if tick % a.step == 0 {
            for ((_, v), (px, _)) in videos.iter_mut().zip(&images) { v.stdin.as_mut().unwrap().write_all(px).expect("write to ffmpeg") }
            if let (Some(v), Some(px)) = (tiled_video.as_mut(), &tiled_px) { v.stdin.as_mut().unwrap().write_all(px).expect("write to ffmpeg") }
        }
        if still {
            let (path, px, w, h) = match &tiled_px {
                Some(px) => (format!("{}/{tag}_{}-t{tick:04}.png", a.out, if compare { "compare" } else { "layers" }), px, tile_w, tile_h),
                None => (format!("{}/{tag}-t{tick:04}.png", a.out), &images[0].0, width, height),
            };
            write_png(&path, w, h, px);
            println!("tick {tick}: {:?} → {path}", runs[0].renderer.stats);
        }
    }
    if water_at_start > 0 {
        let left = open_water(&runs[0].sim);
        println!("open water: {:.2} g → {:.2} g ({:.0} % evaporated) over {:.0} simulated minutes",
                 water_at_start as f64 / 1e6, left as f64 / 1e6, 100.0 * (water_at_start - left) as f64 / water_at_start as f64, a.ticks as f64 * 0.05 / 60.0);
    }
    for (path, mut v) in videos {
        drop(v.stdin.take());
        v.wait().expect("ffmpeg");
        println!("{path}");
    }
    if let Some(mut v) = tiled_video { drop(v.stdin.take()); v.wait().expect("ffmpeg"); println!("{tiled_path}") }
    for run in &runs { println!("{}hash {:016x} after {} ticks", if run.label.is_empty() { String::new() } else { format!("{}: ", run.label) }, run.sim.hash(), a.ticks + 1) }
    println!("sim {:.0} ms/tick, render {:.0} ms/frame over {frames} frames",
             sim_time * 1000.0 / (a.ticks + 1) as f64, render_time * 1000.0 / frames.max(1) as f64);
}

fn write_png(path: &str, width: u32, height: u32, rgba: &[u8]) {
    let file = std::io::BufWriter::new(std::fs::File::create(path).expect("create png"));
    let mut enc = png::Encoder::new(file, width, height);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    enc.write_header().and_then(|mut w| w.write_image_data(rgba)).expect("write png");
}

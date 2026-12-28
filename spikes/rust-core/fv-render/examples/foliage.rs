//! Foliage in the wind and moss, lichen, mould and algae (WO28), drawn
//! from stand-ins: the simulation runs a few ticks for its light, then the
//! world is held still while the wind and the covers (view only) play.
//!
//!   VK_ICD_FILENAMES=/usr/share/vulkan/icd.d/lvp_icd.json \
//!   cargo run --release -p fv-render --example foliage -- --scene grass-tree
//!
//! Options (all optional):
//!   --scene S     grass-tree (default: a tree over grass, gusty wind, video),
//!                 grass-field (close on a field, video), covers (stone wall,
//!                 boulders, a rotting log and a puddle with moss, lichen,
//!                 mould and algae: stills and a video of them growing),
//!                 moss-wet-dry (the same moss dry and soaked, side by side),
//!                 seasons (the tree's crown from spring green through autumn
//!                 colour to bare and dead, thinning as it goes, and the
//!                 grass from lush through drought to dead straw, in a light
//!                 breeze, without the grass-tree's campfire crib: video
//!                 and stills)
//!                 coarse (the seasons' tree and grass with the far half of
//!                 the world drawn as 40 cm blocks, as a distant part of a
//!                 valley is, beside the near half in cells: stills through
//!                 the seasons, to check the two halves match)
//!   --sky day|moon
//!   --wind M      wind speed, m/s (default 4)
//!   --gust G      0 steady … 1 very gusty (default 0.7)
//!   --seconds N   video length (default 10)
//!   --fps N       frames per second (default 20; above 20, frames fall
//!                 between ticks and use the renderer's sub-tick time)
//!   --scale N     screen pixels per sprite pixel (default 3)
//!   --out DIR     output directory
//! Writes DIR/foliage_<scene>-<wind or what>-<sky>.mp4 and .png stills, and
//! prints the world's hash before and after drawing (never changes).

use fv_core::cell::Cell;
use fv_core::rad::Sky;
use fv_core::sim::Sim;
use fv_core::substance::*;
use fv_core::units::celsius;
use fv_core::view::{View, Viewer, SOLID};
use fv_core::world::World;
use fv_draw::standin_covers as sc;
use fv_draw::{Cover, Growth, Leafy, Living, Wind};
use fv_render::{Camera, Renderer};
use std::io::Write;
use std::process::{Command, Stdio};
use std::time::Instant;

struct Args { scene: String, sky: String, wind: f32, gust: f32, seconds: f32, fps: u32, scale: u32, out: String }

fn args() -> Args {
    let mut a = Args { scene: "grass-tree".into(), sky: "day".into(), wind: 4.0, gust: 0.7, seconds: 10.0, fps: 20, scale: 3, out: "render".into() };
    let raw: Vec<String> = std::env::args().skip(1).collect();
    for p in raw.chunks(2) {
        let v = p.get(1).map(String::as_str).unwrap_or("");
        let num = || v.parse::<f32>().unwrap_or_else(|_| panic!("{} needs a number", p[0]));
        match p[0].as_str() {
            "--scene" => a.scene = v.into(),
            "--sky" => a.sky = v.into(),
            "--wind" => a.wind = num(),
            "--gust" => a.gust = num(),
            "--seconds" => a.seconds = num(),
            "--fps" => a.fps = num() as u32,
            "--scale" => a.scale = num() as u32,
            "--out" => a.out = v.into(),
            k => panic!("unknown option {k}"),
        }
    }
    a
}

fn encoder(path: &str, w: u32, h: u32, fps: u32) -> std::process::Child {
    Command::new("ffmpeg")
        .args(["-y", "-loglevel", "error", "-f", "rawvideo", "-pix_fmt", "rgba", "-s", &format!("{w}x{h}"), "-r", &fps.to_string(), "-i", "-",
               "-c:v", "libx264", "-pix_fmt", "yuv420p", "-crf", "16", "-preset", "veryfast", path])
        .stdin(Stdio::piped()).spawn().expect("start ffmpeg")
}

fn write_png(path: &str, w: u32, h: u32, rgba: &[u8]) {
    let file = std::io::BufWriter::new(std::fs::File::create(path).expect("create png"));
    let mut enc = png::Encoder::new(file, w, h);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    enc.write_header().and_then(|mut wr| wr.write_image_data(rgba)).expect("write png");
    println!("{path}");
}

/// Take away the campfire crib that `crib_and_tree` lays in front of the
/// tree (a stack of logs and kindling for the fire scenes): through the
/// seasons it only reads as an unexplained brown block at the tree's foot.
fn clear_crib(w: &mut World, n: usize) {
    let (tx, ty, g) = (n / 2, n / 2 + 3, 6);
    let subs = w.subs.clone();
    let air = Cell::air(celsius(18), &subs);
    for z in g + 1..g + 11 { for y in ty - 8..ty { for x in tx - 4..tx + 6 {
        if matches!(w.get(x, y, z).substance, WOOD | KINDLING) { w.set(x, y, z, air) }
    }}}
    // The crib's logs touched the trunk and held the tree up; root it in
    // the ground instead (wood down to the floor under the trunk).
    let root = *w.get(tx, ty, g + 1);
    for z in 0..=g { for dy in 0..2 { for dx in 0..2 { w.set(tx + dx, ty + dy, z, root) } } }
    fv_core::scene::bond_all(w, fv_core::scene::natural_bonds);
}

/// A grass field on soil, `n`×`n`, with a few taller clumps (two cells).
fn grass_field(n: usize, nz: usize) -> World {
    let t = celsius(15);
    let mut w = World::new(n, n, nz, 3, t);
    let subs = w.subs.clone();
    let soil = Cell::solid_of(SOIL, 1000, 150, t, &subs);
    let grass = Cell::solid_of(GRASS, 1000, 600, t, &subs);
    for y in 0..n { for x in 0..n {
        for z in 0..4 { w.set(x, y, z, soil) }
        w.set(x, y, 4, grass);
        if fv_core::scene::noise(5, x as i64, y as i64, 6) > 620 { w.set(x, y, 5, grass) }
    }}
    fv_core::scene::bond_all(&mut w, fv_core::scene::natural_bonds);
    w
}

/// Stone ground with soil and grass on part of it, an L of dry-stone wall,
/// three boulders, a rotting log and a shallow puddle on bare stone.
/// Returns the world and the puddle's centre and radius.
fn covers_world(n: usize, nz: usize) -> (World, [f32; 2], f32) {
    let t = celsius(14);
    let mut w = World::new(n, n, nz, 5, t);
    let subs = w.subs.clone();
    let stone = Cell::solid_of(STONE, 1000, 2, t, &subs);
    let soil = Cell::solid_of(SOIL, 1000, 250, t, &subs);
    let grass = Cell::solid_of(GRASS, 1000, 600, t, &subs);
    let wood = Cell::solid_of(WOOD, 1000, 600, t, &subs);
    let pc = [n as f32 * 0.72, n as f32 * 0.7];
    let pr = 4.5;
    for y in 0..n { for x in 0..n {
        for z in 0..3 { w.set(x, y, z, stone) }
        let d = ((x as f32 + 0.5 - pc[0]).powi(2) + (y as f32 + 0.5 - pc[1]).powi(2)).sqrt();
        if d > pr + 2.0 { w.set(x, y, 3, soil); if (x * 7 + y * 3) % 5 != 0 { w.set(x, y, 4, grass) } } else { w.set(x, y, 3, stone) }
    }}
    // The wall: along x at y 8..10, and back along y at x 8..10, 0.9 m high.
    for z in 4..13 { for k in 8..n - 10 {
        for d in 8..10 { w.set(k, d, z, stone); w.set(d, k, z, stone) }
    }}
    // Boulders.
    for (c, r) in [([16.0, 22.0, 4.0], 3.6f32), ([24.0, 15.0, 3.5], 2.6), ([14.0, 33.0, 4.0], 2.8)] {
        for z in 3..nz { for y in 0..n { for x in 0..n {
            let d = [x as f32 + 0.5 - c[0], y as f32 + 0.5 - c[1], (z as f32 + 0.5 - c[2]) * 1.25];
            if d[0] * d[0] + d[1] * d[1] + d[2] * d[2] < r * r { w.set(x, y, z, stone) }
        }}}
    }
    // A log along x, 0.5 m across, lying on the grass.
    let (ly, lz) = (n as f32 * 0.46, 7.0f32);
    for z in 4..10 { for y in 0..n { for x in 18..n - 8 {
        let d = (y as f32 + 0.5 - ly).powi(2) + (z as f32 + 0.5 - lz).powi(2);
        if d < 2.6 * 2.6 { w.set(x, y, z, wood) }
    }}}
    // The puddle, 1–3 mm deep, on the bare stone.
    for y in 0..n { for x in 0..n {
        let d = ((x as f32 + 0.5 - pc[0]).powi(2) + (y as f32 + 0.5 - pc[1]).powi(2)).sqrt();
        if d < pr { w.set(x, y, 4, Cell::puddle_um((1000.0 + 2000.0 * (1.0 - d / pr)) as i64, t, &subs)) }
    }}
    fv_core::scene::bond_all(&mut w, fv_core::scene::natural_bonds);
    (w, pc, pr)
}

/// The stand-in covers for `covers_world`: moss on shaded faces (wetness
/// `wet`), lichen on sunlit tops, mould on the log's near end, moss on the
/// rest of it, algae on the stone in and round the puddle.
fn covers_for(view: &View, pc: [f32; 2], pr: f32, wet: u8) -> Vec<Cover> {
    let (nx, ny, nz) = (view.nx as i32, view.ny as i32, view.nz as i32);
    let cell = |p: [i32; 3]| (p[0] >= 0 && p[1] >= 0 && p[2] >= 0 && p[0] < nx && p[1] < ny && p[2] < nz).then(|| view.cells[((p[2] * ny + p[1]) * nx + p[0]) as usize]);
    let solid = |p: [i32; 3]| cell(p).is_some_and(|c| c.kind == SOLID);
    let stone = |p: [i32; 3]| cell(p).is_some_and(|c| c.kind == SOLID && c.substance == STONE);
    let wood = |p: [i32; 3]| cell(p).is_some_and(|c| c.kind == SOLID && c.substance == WOOD);
    let (lo, hi) = ([0, 0, 3], [nx, ny, nz]);
    // The sun comes from −x, −y (Sky::afternoon).
    let sun = [-0.47, -0.58];
    let mut out = Vec::new();
    // Moss on shaded stone (not the ground's own top).
    out.extend(sc::moss_on_shaded_faces([0, 0, 4], hi, |p| stone(p), sun, 230, 200, wet));
    // Lichen on open stone tops above the ground.
    out.extend(sc::lichen_on_open_tops([0, 0, 4], hi, |p| stone(p), 190));
    // The log: mould on its near (high-x) third, moss on the rest.
    let split = (nx - 8) - (nx - 26) / 3;
    out.extend(sc::on_cells(lo, hi, |p| wood(p), |p| p[0] >= split, Growth::Mould, 170, 200, 160));
    out.extend(sc::on_cells(lo, hi, |p| wood(p), |p| p[0] < split, Growth::Moss, 200, 170, wet));
    // Algae on the stone round the puddle's edge (in the shallows and just out).
    out.extend(sc::on_cells(lo, hi, solid, |p| {
        let d = ((p[0] as f32 + 0.5 - pc[0]).powi(2) + (p[1] as f32 + 0.5 - pc[1]).powi(2)).sqrt();
        stone(p) && p[2] == 3 && (pr - 1.5..pr + 1.5).contains(&d)
    }, Growth::Algae, 190, 30, 230));
    out
}

fn main() {
    let a = args();
    std::fs::create_dir_all(&a.out).unwrap();
    let sky = match a.sky.as_str() { "moon" => Sky::moon(), _ => Sky::afternoon() };
    let (world, centre, native, covers_scene) = match a.scene.as_str() {
        "grass-tree" | "seasons" | "coarse" => {
            let (mut w, _) = fv_core::scene::crib_and_tree(7, 48, 48, false);
            if a.scene != "grass-tree" { clear_crib(&mut w, 48) }
            (w, [24, 24, 16], (2 * 96 + 16, 96 + 48 + 24), None)
        }
        "grass-field" => (grass_field(32, 16), [16, 16, 4], (2 * 64 + 16, 64 + 24), None),
        "covers" | "moss-wet-dry" => {
            let (w, pc, pr) = covers_world(44, 24);
            (w, [22, 22, 5], (2 * 88 + 16, 88 + 24 + 24), Some((pc, pr)))
        }
        s => panic!("unknown scene {s}"),
    };
    let (width, height) = ((native.0 as u32 * a.scale).next_multiple_of(2), (native.1 as u32 * a.scale).next_multiple_of(2));
    let camera = Camera { centre, scale: a.scale };
    let mut sim = Sim::new(world, sky);
    let mut viewer = Viewer::new();
    viewer.blend = 0.2;
    // Let the light settle (packets average over a few ticks).
    for _ in 0..24 { sim.step(); viewer.view_sim(&sim); }
    let hash_before = sim.hash();
    let mut view = viewer.view_sim(&sim);
    let mut r = Renderer::new_headless(width, height).expect("GPU");
    r.exposure.sky_w_m2 = Some((sim.sky.sun_w_m2 + sim.sky.sky_w_m2) as f32);
    r.sky_light_w_m2 = Some(sim.sky.sky_w_m2 as f32);
    r.set_sky(&sim.sky);
    let sky_tag = &a.sky;
    let start = view.tick;
    let frames = (a.seconds * a.fps as f32) as u64;
    let mut render_ms = Vec::new();

    match covers_scene {
        None if a.scene == "seasons" => {
            // Every grass and leaf cell, as a plant at season `t` (0 spring
            // … 1 dead): the crown turns from fresh green through summer
            // to autumn colour and dead brown, thinning from early autumn;
            // the grass dries out through a drought and dies to straw.
            let (nx, ny) = (view.nx, view.ny);
            let plants: Vec<([i32; 3], u8)> = view.cells.iter().enumerate().filter(|(_, c)| c.kind == fv_core::view::POROUS)
                .map(|(i, c)| ([(i % nx) as i32, (i / nx % ny) as i32, (i / (nx * ny)) as i32], c.substance)).collect();
            let season = |t: f32| season_looks(&plants, t);
            let tag = format!("foliage_seasons-{sky_tag}");
            let wind = Wind { xy: [2.0, 0.8], gust: 0.4 };
            let path = format!("{}/{tag}.mp4", a.out);
            let mut video = encoder(&path, width, height, a.fps);
            let stills = [0.0f32, 0.25, 0.5, 0.62, 0.75, 0.9, 1.0];
            let mut next = 0;
            for f in 0..frames {
                let t = f as f32 / (frames - 1).max(1) as f32;
                r.set_living(Living { foliage: season(t), wind, ..Living::default() });
                view.tick = start + f;
                let tm = Instant::now();
                let px = r.render(&view, &camera);
                render_ms.push(tm.elapsed().as_secs_f64() * 1000.0);
                video.stdin.as_mut().unwrap().write_all(&px).unwrap();
                while next < stills.len() && t >= stills[next] - 1e-4 {
                    write_png(&format!("{}/{tag}-t{:03}.png", a.out, (stills[next] * 100.0) as u32), width, height, &px);
                    next += 1;
                }
            }
            drop(video.stdin.take());
            video.wait().unwrap();
            println!("{path}");
            println!("frames {:.0} ms on average ({} plant cells)", render_ms.iter().sum::<f64>() / render_ms.len().max(1) as f64, plants.len());
        }
        None if a.scene == "coarse" => {
            // The plant cells as the near half has them, then the far half
            // (x ≥ 24) swapped for 40 cm blocks.
            let (nx, ny) = (view.nx, view.ny);
            let plants: Vec<([i32; 3], u8)> = view.cells.iter().enumerate().filter(|(_, c)| c.kind == fv_core::view::POROUS)
                .map(|(i, c)| ([(i % nx) as i32, (i / nx % ny) as i32, (i / (nx * ny)) as i32], c.substance)).collect();
            coarsen(&mut view, 24);
            let tag = format!("foliage_coarse-{sky_tag}");
            r.set_living(Living::default());
            r.render(&view, &camera);
            write_png(&format!("{}/{tag}-plain.png", a.out), width, height, &r.render(&view, &camera));
            for t in [0.0f32, 0.3, 0.62, 0.75, 0.9] {
                r.set_living(Living { foliage: season_looks(&plants, t), ..Living::default() });
                r.render(&view, &camera);
                write_png(&format!("{}/{tag}-t{:03}.png", a.out, (t * 100.0) as u32), width, height, &r.render(&view, &camera));
            }
        }
        None => {
            // Wind from the west-southwest, a little toward the camera.
            let dir = [0.93f32, 0.37];
            let wind = Wind { xy: [dir[0] * a.wind, dir[1] * a.wind], gust: a.gust };
            let tag = format!("foliage_{}-wind{}-gust{}-{sky_tag}", a.scene, a.wind, a.gust);
            // Calm first: one still for comparison and a timing baseline.
            r.render(&view, &camera);
            let t = Instant::now();
            let calm = r.render(&view, &camera);
            let calm_ms = t.elapsed().as_secs_f64() * 1000.0;
            write_png(&format!("{}/{tag}_calm.png", a.out), width, height, &calm);
            r.set_living(Living { wind, ..Living::default() });
            let path = format!("{}/{tag}.mp4", a.out);
            let mut video = encoder(&path, width, height, a.fps);
            let stills = [40u64, 42, 44, 120, 160];
            for f in 0..frames {
                // Seconds since the start, as ticks and the time past the last.
                let s = f as f64 / a.fps as f64;
                view.tick = start + (s / 0.05) as u64;
                r.time_offset_s = (s - (view.tick - start) as f64 * 0.05) as f32;
                let t = Instant::now();
                let px = r.render(&view, &camera);
                render_ms.push(t.elapsed().as_secs_f64() * 1000.0);
                video.stdin.as_mut().unwrap().write_all(&px).unwrap();
                if stills.contains(&f) { write_png(&format!("{}/{tag}-f{f:03}.png", a.out), width, height, &px) }
            }
            drop(video.stdin.take());
            video.wait().unwrap();
            println!("{path}");
            println!("calm frame {calm_ms:.0} ms; windy frames {:.0} ms on average", render_ms.iter().sum::<f64>() / render_ms.len().max(1) as f64);
        }
        Some((pc, pr)) => {
            let full_wet = covers_for(&view, pc, pr, 220);
            r.render(&view, &camera);
            let bare = r.render(&view, &camera);
            write_png(&format!("{}/foliage_{}-bare-{sky_tag}.png", a.out, a.scene), width, height, &bare);
            if a.scene == "moss-wet-dry" {
                // The same moss soaked and dried out, side by side (moss
                // greens and plumps up within minutes of wetting).
                let dry = covers_for(&view, pc, pr, 0);
                let mut halves = Vec::new();
                for covers in [dry, full_wet] {
                    r.set_living(Living { covers, ..Living::default() });
                    r.render(&view, &camera);
                    halves.push(r.render(&view, &camera));
                }
                let w = width as usize * 4;
                let mut both = Vec::with_capacity(halves[0].len() * 2);
                for row in 0..height as usize { for h in &halves { both.extend_from_slice(&h[row * w..row * w + w]) } }
                write_png(&format!("{}/foliage_moss-dry-left-wet-right-{sky_tag}.png", a.out), width * 2, height, &both);
            } else {
                r.set_living(Living { covers: full_wet.clone(), ..Living::default() });
                r.render(&view, &camera);
                let t = Instant::now();
                let px = r.render(&view, &camera);
                println!("covers: {} on faces, frame {:.0} ms", full_wet.len(), t.elapsed().as_secs_f64() * 1000.0);
                write_png(&format!("{}/foliage_covers-grown-{sky_tag}.png", a.out), width, height, &px);
                // Growing: every cover's amount from 0 to its full share.
                let path = format!("{}/foliage_covers-growing-{sky_tag}.mp4", a.out);
                let mut video = encoder(&path, width, height, a.fps);
                for f in 0..frames {
                    let k = (f as f32 / (frames - 1).max(1) as f32).min(1.0);
                    let covers = full_wet.iter().map(|c| Cover { amount: (c.amount as f32 * k).round() as u8, ..*c }).collect();
                    r.set_living(Living { covers, ..Living::default() });
                    view.tick = start + f;
                    let px = r.render(&view, &camera);
                    video.stdin.as_mut().unwrap().write_all(&px).unwrap();
                    if f == frames / 3 { write_png(&format!("{}/foliage_covers-third-{sky_tag}.png", a.out), width, height, &px) }
                }
                drop(video.stdin.take());
                video.wait().unwrap();
                println!("{path}");
            }
        }
    }
    println!("world hash {:016x} before drawing, {:016x} after", hash_before, sim.hash());
    assert_eq!(hash_before, sim.hash(), "drawing changed the world");
}

/// Every grass and leaf cell (at, substance) as a plant at season `t` (0
/// spring … 1 dead): the crown turns from fresh green through summer to
/// autumn colour and dead brown, thinning from early autumn; the grass
/// dries out through a drought and dies to straw.
fn season_looks(plants: &[([i32; 3], u8)], t: f32) -> Vec<Leafy> {
    plants.iter().map(|&(at, sub)| {
        let k = |a: f32, b: f32, x: f32| a + (b - a) * x.clamp(0.0, 1.0);
        if sub == LEAVES {
            let hue = k(0.0, 255.0, t) as u8;
            let fill = if t < 0.45 { 255.0 } else { k(255.0, 8.0, (t - 0.45) / 0.5) } as u8;
            Leafy { at, hue, stress: 0, fill, litter: 0 }
        } else {
            // Lush, then drought (dull, curling, thinner), then dead.
            let stress = k(0.0, 255.0, (t - 0.25) / 0.35) as u8;
            let hue = if t < 0.6 { k(20.0, 70.0, t / 0.6) } else { k(70.0, 255.0, (t - 0.6) / 0.3) } as u8;
            let fill = k(255.0, 150.0, (t - 0.3) / 0.6) as u8;
            Leafy { at, hue, stress, fill, litter: 0 }
        }
    }).collect()
}

/// Draw the view's cells from x = `x0` on as 40 cm blocks (4 cells on a
/// side), summarised as a valley's distant bricks are (fv-wasm
/// `valley::summarise`): solid if half the block is (or it holds a trunk),
/// a tuft if a quarter of it is porous; coloured by the top layer of what
/// fills it (grass over soil looks like grass); lit by its surface cells.
fn coarsen(view: &mut View, x0: usize) {
    use fv_core::view::{Block, ViewCell, AIR, FACE_TOP_SHADED, FACE_X, FACE_Y, FACE_Z, POROUS};
    let (nx, ny, nz) = (view.nx, view.ny, view.nz);
    let idx = |x: usize, y: usize, z: usize| (z * ny + y) * nx + x;
    let (bx, by, bz) = ((nx - x0) / 4, ny / 4, nz / 4);
    let mut looks = vec![None; bx * by * bz];
    for k in 0..bz { for j in 0..by { for i in 0..bx {
        let (mut solid, mut porous, mut wood) = (0, 0, 0);
        let mut layers = [[0u16; 32]; 4];
        let (mut light, mut lit) = ([0.0f32; 3], 0);
        for z in 0..4 { for y in 0..4 { for x in 0..4 {
            let (cx, cy, cz) = (x0 + i * 4 + x, j * 4 + y, k * 4 + z);
            let c = &view.cells[idx(cx, cy, cz)];
            if c.kind == AIR { continue }
            if c.kind == SOLID { solid += 1 } else { porous += 1 }
            if c.substance == WOOD { wood += 1 }
            layers[z][(c.substance as usize).min(31)] += 1;
            let open = cz + 1 >= nz || view.cells[idx(cx, cy, cz + 1)].kind == AIR;
            if open && c.light.iter().sum::<f32>() > 0.0 { for b in 0..3 { light[b] += c.light[b] } lit += 1 }
        }}}
        let top = layers.iter().rev().find(|l| l.iter().sum::<u16>() >= 4);
        let most = top.and_then(|l| l.iter().enumerate().max_by_key(|(i, n)| (**n, usize::MAX - *i)).map(|(i, _)| i as u8)).unwrap_or(0);
        let most = if solid < 32 && wood >= 4 { WOOD } else { most };
        let kind = if solid >= 32 || wood >= 4 { SOLID } else if porous >= 16 || (porous >= 8 && solid < 16) { POROUS } else { continue };
        let light = light.map(|v| v / lit.max(1) as f32);
        looks[(k * by + j) * bx + i] = Some(ViewCell { kind, substance: most, left: 255, light, ..ViewCell::default() });
    }}}
    let look = |i: usize, j: usize, k: usize| (i < bx && j < by && k < bz).then(|| looks[(k * by + j) * bx + i]).flatten();
    for k in 0..bz { for j in 0..by { for i in 0..bx {
        let Some(cell) = look(i, j, k) else { continue };
        let solid = |l: Option<ViewCell>| l.is_some_and(|c| c.kind == SOLID);
        let mut faces = 0;
        if !solid(look(i + 1, j, k)) { faces |= FACE_X }
        if !solid(look(i, j + 1, k)) { faces |= FACE_Y }
        if !solid(look(i, j, k + 1)) { faces |= FACE_Z }
        if faces == 0 { continue }
        if faces & FACE_Z != 0 && ((i > 0 && look(i - 1, j, k + 1).is_some()) || (j > 0 && look(i, j - 1, k + 1).is_some())) { faces |= FACE_TOP_SHADED }
        view.blocks.push(Block { at: [(x0 + i * 4) as i32, (j * 4) as i32, (k * 4) as i32], size: 4, faces, cell, tint: [1.0; 3] });
    }}}
    for z in 0..nz { for y in 0..ny { for x in x0..nx { view.cells[idx(x, y, z)] = ViewCell { kind: AIR, ..view.cells[idx(x, y, z)] } } } }
}

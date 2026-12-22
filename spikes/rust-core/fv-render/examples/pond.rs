//! A pond: a bowl dug in soil and filled with open water most of the way
//! to the brim, with a thin puddle beside it, for checking how standing
//! water draws (deep and shallow). The simulation runs a few ticks for its
//! light; the picture is the view of that.
//!
//!   VK_ICD_FILENAMES=/usr/share/vulkan/icd.d/lvp_icd.json \
//!   cargo run --release -p fv-render --example pond -- --out render
//!
//! Options (all optional):
//!   --scene S   pond (default: the pond in the middle of the box) or cut
//!               (the box's near edges cut through the pond, so the water's
//!               sides show)
//!   --sky day|moon
//!   --level MM  water level above the pond's floor, mm (default 380)
//!   --scale N   screen pixels per sprite pixel (default 3)
//!   --out DIR   output directory
//! Writes DIR/pond_<scene>-<sky>.png and prints the world's hash before and
//! after drawing (never changes).

use fv_core::cell::Cell;
use fv_core::rad::Sky;
use fv_core::sim::Sim;
use fv_core::substance::*;
use fv_core::units::celsius;
use fv_core::view::Viewer;
use fv_core::world::World;
use fv_render::{Camera, Renderer};

/// Soil over stone, a bowl up to 0.5 m deep with water `level_mm` above its
/// floor, grass round it and a 2 mm puddle on a stone slab beside it.
/// `centre`: the bowl's centre (x, y), cells.
fn pond_world(n: usize, nz: usize, centre: [f32; 2], level_mm: i64) -> World {
    let t = celsius(15);
    let mut w = World::new(n, n, nz, 5, t);
    let subs = w.subs.clone();
    let stone = Cell::solid_of(STONE, 1000, 2, t, &subs);
    let soil = Cell::solid_of(SOIL, 1000, 300, t, &subs);
    let grass = Cell::solid_of(GRASS, 1000, 600, t, &subs);
    let ground = 8; // the soil's top is at z = 8 (cells 0..8 filled)
    let (rx, ry, deep) = (7.5f32, 5.5f32, 5.0f32);
    let floor = ground as f32 - deep;
    for y in 0..n { for x in 0..n {
        for z in 0..3 { w.set(x, y, z, stone) }
        // A bowl: depth falls off as (1 − r²), r the ellipse radius.
        let r2 = ((x as f32 + 0.5 - centre[0]) / rx).powi(2) + ((y as f32 + 0.5 - centre[1]) / ry).powi(2);
        let depth = if r2 < 1.0 { (deep * (1.0 - r2)).round() as usize } else { 0 };
        let top = ground - depth.min(ground - 3);
        for z in 3..top { w.set(x, y, z, soil) }
        if r2 > 1.3 && (x * 7 + y * 3) % 5 != 0 { w.set(x, y, top, grass) }
        // Water from the pond's floor up to the level, filling whole cells
        // and part of the last.
        let mut z = top;
        let surface_mm = (floor * 100.0) as i64 + level_mm;
        while (z as i64) * 100 < surface_mm && z < nz {
            let um = ((surface_mm - z as i64 * 100).min(100)) * 1_000;
            w.set(x, y, z, Cell::puddle_um(um, t, &subs));
            z += 1;
        }
    }}
    // A stone slab with a puddle 2 mm deep on it, off the pond's −x side.
    let (sx, sy) = ((centre[0] - rx - 5.0).max(1.0) as usize, (centre[1] - 2.0).max(1.0) as usize);
    for y in sy..(sy + 4).min(n) { for x in sx..(sx + 4).min(n) {
        w.set(x, y, ground, stone);
        if y > sy && y < sy + 3 && x > sx && x < sx + 3 { w.set(x, y, ground + 1, Cell::puddle_um(2_000, t, &subs)) } else { w.set(x, y, ground + 1, Cell::air(t, &subs)) }
    }}
    fv_core::scene::bond_all(&mut w, fv_core::scene::natural_bonds);
    w
}

fn main() {
    let raw: Vec<String> = std::env::args().skip(1).collect();
    let (mut scene, mut sky_name, mut level, mut scale, mut out) = ("pond".to_string(), "day".to_string(), 380i64, 3u32, "render".to_string());
    for p in raw.chunks(2) {
        let v = p.get(1).cloned().unwrap_or_default();
        match p[0].as_str() {
            "--scene" => scene = v,
            "--sky" => sky_name = v,
            "--level" => level = v.parse().expect("--level needs mm"),
            "--scale" => scale = v.parse().expect("--scale needs a number"),
            "--out" => out = v,
            k => panic!("unknown option {k}"),
        }
    }
    let n = 32;
    let centre = match scene.as_str() { "pond" => [16.0, 17.0], "cut" => [29.0, 30.0], s => panic!("unknown scene {s}") };
    let world = pond_world(n, 14, centre, level);
    let sky = match sky_name.as_str() { "day" => Sky::afternoon(), "moon" => Sky::moon(), s => panic!("unknown sky {s}") };
    let mut sim = Sim::new(world, sky);
    let mut viewer = Viewer::new();
    viewer.blend = 0.2;
    for _ in 0..24 { sim.step(); viewer.view_sim(&sim); }
    let hash_before = sim.hash();
    let view = viewer.view_sim(&sim);
    let native = (2 * 64 + 16, 64 + 2 * 14 + 16);
    let (width, height) = (native.0 * scale, native.1 * scale);
    let mut r = Renderer::new_headless(width, height).expect("GPU");
    r.exposure.sky_w_m2 = Some((sim.sky.sun_w_m2 + sim.sky.sky_w_m2) as f32);
    r.sky_light_w_m2 = Some(sim.sky.sky_w_m2 as f32);
    r.set_sky(&sim.sky);
    let camera = Camera { centre: [16, 16, 6], scale };
    let t = std::time::Instant::now();
    let mut px = r.render(&view, &camera);
    for _ in 0..4 { px = r.render(&view, &camera) }
    println!("frame {:.1} ms ({} blocks)", t.elapsed().as_secs_f64() * 1000.0 / 5.0, r.stats.blocks);
    std::fs::create_dir_all(&out).expect("out dir");
    let path = format!("{out}/pond_{scene}-{sky_name}.png");
    let file = std::io::BufWriter::new(std::fs::File::create(&path).expect("create png"));
    let mut enc = png::Encoder::new(file, width, height);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    enc.write_header().and_then(|mut w| w.write_image_data(&px)).expect("write png");
    println!("{path}");
    println!("world hash {hash_before:016x} before drawing, {:016x} after", sim.hash());
}

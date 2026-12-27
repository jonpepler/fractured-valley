//! The sky behind a small grass field with a tree, by the sun's height and
//! the cloud cover, the sky made as fv-showcase's `weather::sky_at` makes
//! it (beam 1000·sin(h)^0.6·(1 − 0.9c), skylight (60 + 140c)·√sin(h),
//! overcast from 85 %; twilight below 1° falling tenfold every 3°). For
//! looking at the sky's colour: a winter noon, clear and cloudy, and dusk.
//!
//!   VK_ICD_FILENAMES=/usr/share/vulkan/icd.d/lvp_icd.json \
//!   cargo run --release -p fv-render --example winter_sky -- OUT_DIR 15 15c40 15c80 4 1 -1
//!
//! (`15c40`: the sun 15° up under 40 % cloud.) Writes OUT_DIR/sky_<arg>.png.

use fv_core::cell::Cell;
use fv_core::rad::Sky;
use fv_core::sim::Sim;
use fv_core::substance::*;
use fv_core::view::Viewer;
use fv_render::{Camera, Renderer};

const N: usize = 48;

fn world() -> fv_core::world::World {
    let t = fv_core::units::celsius(8);
    let mut w = fv_core::world::World::new(N, N, 48, 7, t);
    let subs = w.subs.clone();
    let soil = Cell::solid_of(SOIL, 1000, 150, t, &subs);
    let grass = Cell::solid_of(GRASS, 1000, 400, t, &subs);
    let wood = Cell::solid_of(WOOD, 1000, 120, t, &subs);
    let leaves = Cell::solid_of(LEAVES, 1000, 400, t, &subs);
    for y in 0..N { for x in 0..N { for z in 0..4 { w.set(x, y, z, soil) } w.set(x, y, 4, grass) } }
    let (tx, ty) = (30usize, 16usize);
    for z in 4..24 { for x in tx..tx + 2 { for y in ty..ty + 2 { w.set(x, y, z, wood) } } }
    for x in tx - 7..tx + 9 { for y in ty - 7..ty + 9 { for z in 18..36 {
        let (dx, dy, dz) = (x as f32 - tx as f32 - 0.5, y as f32 - ty as f32 - 0.5, (z as f32 - 27.0) * 1.2);
        if dx * dx + dy * dy + dz * dz < 50.0 && (x * 31 + y * 17 + z * 7) % 4 != 0 { w.set(x, y, z, leaves) }
    } } }
    fv_core::scene::bond_all(&mut w, fv_core::scene::natural_bonds);
    w
}

/// The sky with the sun `elev` degrees up from the south-west under cloud `c`.
fn sky_at(elev: f64, c: f64) -> Sky {
    let up = elev.to_radians().sin();
    let clear = c < 0.85;
    if up <= 0.02 {
        let tw = 3.0 * 10f64.powf(up.asin().to_degrees() / 3.0) * (1.0 - 0.7 * c);
        let mut s = Sky { clear, ..Sky::NIGHT };
        if tw >= 1.0 { s.sky_w_m2 = tw.round() as i64 } else { s.moon_uw_m2 = (tw * 1e6) as i64 }
        return s;
    }
    let h = elev.to_radians().cos();
    Sky {
        sun_w_m2: (1000.0 * up.powf(0.6) * (1.0 - 0.9 * c)) as i64,
        sun_dir: [0.6 * h, 0.8 * h, -up].map(|v| (v * 65_536.0) as i64),
        sky_w_m2: ((60.0 + 140.0 * c) * up.sqrt()) as i64,
        clear,
        ..Sky::NIGHT
    }
}

fn write_png(path: &str, w: u32, h: u32, px: &[u8]) {
    let f = std::fs::File::create(path).expect("create png");
    let mut e = png::Encoder::new(std::io::BufWriter::new(f), w, h);
    e.set_color(png::ColorType::Rgba);
    e.set_depth(png::BitDepth::Eight);
    e.write_header().unwrap().write_image_data(px).unwrap();
}

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let out = &a[0];
    std::fs::create_dir_all(out).unwrap();
    for arg in &a[1..] {
        let (elev, c) = arg.split_once('c').map_or_else(|| (arg.parse::<f64>().unwrap(), 0.0), |(e, c)| (e.parse().unwrap(), c.parse::<f64>().unwrap() / 100.0));
        let sky = sky_at(elev, c);
        let mut sim = Sim::new(world(), sky);
        for _ in 0..30 { sim.step() }
        let view = Viewer::new().view_sim(&sim);
        let (w, h) = (480u32, 300u32);
        let mut r = Renderer::new_headless(w, h).expect("a GPU adapter");
        r.set_sky(&sky);
        let cam = Camera { centre: [24, 24, 10], scale: 2 };
        for _ in 0..20 { r.render(&view, &cam); }
        let px = r.render(&view, &cam);
        let path = format!("{out}/sky_{arg}.png");
        write_png(&path, w, h, &px);
        println!("{path}: {sky:?}; exposure {:.2} W/m²", r.stats.exposure);
    }
}

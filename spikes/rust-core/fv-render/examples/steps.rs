//! Natural ground in 10 cm steps beside hard edges: a gentle grass slope
//! (one-cell steps with wandering edges, as the showcase's micro-relief),
//! soil and leaf litter on it, a dressed stone wall, a rock outcrop, and a
//! grass bank three cells high. For checking that a gentle slope reads as
//! smooth ground while walls, rock and big drops stay crisp.
//!
//!   VK_ICD_FILENAMES=/usr/share/vulkan/icd.d/lvp_icd.json \
//!   cargo run --release -p fv-render --example steps -- OUT_DIR [day|dusk]
//!
//! Writes OUT_DIR/<scene>.png (native pixels) and <scene>_x3.png. Each
//! scene's simulation is kept in OUT_DIR/cache_<scene>.bin and read back on
//! the next run, so drawing changes compare on the same frame.

use fv_core::cell::Cell;
use fv_core::rad::Sky;
use fv_core::sim::Sim;
use fv_core::substance::*;
use fv_core::view::{View, ViewCell, Viewer};
use fv_render::{Camera, Renderer};

const N: usize = 96;
const NZ: usize = 30;
const SCENES: [&str; 2] = ["day", "dusk"];

/// Smooth value noise in 0 … 1, `scale` cells across.
fn noise(x: usize, y: usize, salt: u64, scale: f32) -> f32 {
    let v = |i: i64, j: i64| (fv_core::rng::hash(11, i as u64, j as u64, salt) % 1000) as f32 / 1000.0;
    let (fx, fy) = (x as f32 / scale, y as f32 / scale);
    let (x0, y0) = (fx.floor(), fy.floor());
    let (tx, ty) = (fx - x0, fy - y0);
    let (sx, sy) = (tx * tx * (3.0 - 2.0 * tx), ty * ty * (3.0 - 2.0 * ty));
    let (i, j) = (x0 as i64, y0 as i64);
    let top = v(i, j) * (1.0 - sx) + v(i + 1, j) * sx;
    let bot = v(i, j + 1) * (1.0 - sx) + v(i + 1, j + 1) * sx;
    top * (1.0 - sy) + bot * sy
}

fn world() -> fv_core::world::World {
    let t = fv_core::units::celsius(15);
    let mut w = fv_core::world::World::new(N, N, NZ, 7, t);
    let subs = w.subs.clone();
    let soil = Cell::solid_of(SOIL, 1000, 150, t, &subs);
    let grass = Cell::solid_of(GRASS, 1000, 400, t, &subs);
    let stone = Cell::solid_of(STONE, 1000, 2, t, &subs);
    let litter = Cell::solid_of(LEAVES, 1000, 400, t, &subs);
    for y in 0..N { for x in 0..N {
        // A gentle slope down toward the camera (+x, +y), about one cell in
        // six, its contours broken by noise; a bank three cells high across
        // the near part.
        let fall = (x + y) as f32 / 12.0;
        let mut top = (19.0 - fall + 2.5 * (noise(x, y, 1, 14.0) - 0.5) + 2.0 * (noise(x, y, 2, 40.0) - 0.5)).round().max(3.0) as usize;
        if x + y > 132 { top -= 3 }
        for z in 0..top { w.set(x, y, z, soil) }
        let bare = noise(x, y, 3, 9.0) > 0.72;
        let leafy = x < 30 && y > 60;
        w.set(x, y, top, if bare { soil } else if leafy { litter } else { grass });
        // A dressed stone wall 4 cells high, 2 thick, along x on the slope.
        if (24..70).contains(&x) && (20..22).contains(&y) { for z in top + 1..top + 5 { w.set(x, y, z, stone) } }
        // A rock outcrop, stepped by whole cells.
        let (dx, dy) = (x as f32 - 66.0, y as f32 - 52.0);
        let r = (dx * dx + dy * dy).sqrt();
        if r < 8.0 { let h = ((8.0 - r) / 2.0 + noise(x, y, 4, 3.0)).floor() as usize; for z in top..=top + h { w.set(x, y, z, stone) } }
    } }
    fv_core::scene::bond_all(&mut w, fv_core::scene::natural_bonds);
    w
}

fn sky_of(name: &str) -> Sky {
    let to = |az: [f64; 2], elev_deg: f64| {
        let e = elev_deg.to_radians();
        let n = (az[0] * az[0] + az[1] * az[1]).sqrt();
        let d = [-az[0] / n * e.cos(), -az[1] / n * e.cos(), -e.sin()];
        let l = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
        d.map(|v| (v / l * 65536.0) as i64)
    };
    match name {
        "day" => Sky { sun_w_m2: 800, sun_dir: to([0.3, 0.6], 40.0), sky_w_m2: 100, ..Sky::NIGHT },
        "dusk" => Sky { sun_w_m2: 250, sun_dir: to([1.0, -0.3], 6.0), sky_w_m2: 25, ..Sky::NIGHT },
        s => panic!("scene is one of {SCENES:?}, not {s:?}"),
    }
}

fn write_png(path: &str, w: u32, h: u32, px: &[u8]) {
    let f = std::fs::File::create(path).expect("create png");
    let mut e = png::Encoder::new(std::io::BufWriter::new(f), w, h);
    e.set_color(png::ColorType::Rgba);
    e.set_depth(png::BitDepth::Eight);
    e.write_header().unwrap().write_image_data(px).unwrap();
}

fn upscale(px: &[u8], w: u32, h: u32, k: u32) -> Vec<u8> {
    let mut o = vec![0u8; (w * h * k * k * 4) as usize];
    for y in 0..h * k { for x in 0..w * k {
        let s = (((y / k) * w + x / k) * 4) as usize;
        let d = ((y * w * k + x) * 4) as usize;
        o[d..d + 4].copy_from_slice(&px[s..s + 4]);
    } }
    o
}

/// The scene's view after a few ticks of light, from the cache if there is one.
fn view_of(sim: &mut Sim, cache: &str) -> View {
    let mut view = Viewer::new().view_sim(sim);
    let n = view.cells.len() * std::mem::size_of::<ViewCell>();
    if let Ok(b) = std::fs::read(cache) {
        if b.len() == n {
            // SAFETY: ViewCell is plain repr(C) data, written by this example.
            unsafe { std::ptr::copy_nonoverlapping(b.as_ptr(), view.cells.as_mut_ptr() as *mut u8, n) }
            view.tick = 30;
            return view;
        }
    }
    for _ in 0..30 { sim.step() }
    let view = Viewer::new().view_sim(sim);
    // SAFETY: as above.
    let b = unsafe { std::slice::from_raw_parts(view.cells.as_ptr() as *const u8, n) };
    std::fs::write(cache, b).expect("write cache");
    view
}

fn main() {
    let out = std::env::args().nth(1).unwrap_or("out".into());
    let only = std::env::args().nth(2);
    std::fs::create_dir_all(&out).unwrap();
    let (pw, ph) = (400u32, 230u32);
    let cam = Camera { centre: [48, 48, 10], scale: 1 };
    let day_exposure = 23.4;
    for name in SCENES {
        if only.as_deref().is_some_and(|o| o != name) { continue }
        let sky = sky_of(name);
        let mut sim = Sim::new(world(), sky);
        let view = view_of(&mut sim, &format!("{out}/cache_{name}.bin"));
        let mut r = Renderer::new_headless(pw, ph).unwrap();
        r.exposure.sky_w_m2 = Some((sky.sun_w_m2 + sky.sky_w_m2) as f32);
        r.sky_light_w_m2 = Some(sky.sky_w_m2 as f32);
        r.set_sky(&sky);
        if name == "dusk" { r.exposure.fixed = Some(day_exposure * 0.33) }
        for _ in 0..20 { r.render(&view, &cam); }
        let px = r.render(&view, &cam);
        write_png(&format!("{out}/{name}.png"), pw, ph, &px);
        write_png(&format!("{out}/{name}_x3.png"), pw * 3, ph * 3, &upscale(&px, pw, ph, 3));
    }
}

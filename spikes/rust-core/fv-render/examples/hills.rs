//! Rolling grass hills: about 3 m of relief over 25.6 m, built of 10 cm
//! steps, with soil patches and leaf litter, a stone wall and a rock, at
//! the showcase's zoom. For checking that gentle relief reads as hills
//! (slope shading on natural ground) with no contour lines.
//!
//!   VK_ICD_FILENAMES=/usr/share/vulkan/icd.d/lvp_icd.json \
//!   cargo run --release -p fv-render --example hills -- OUT_DIR [overcast|clear|winter]
//!
//! winter: mid-March noon, clear, the turf eaten and rotted almost away
//! (2 % of it left: bare soil steps, a few flecks), for checking that bare
//! ground's steps read as soil, not as pale contour lines.
//!
//! Writes OUT_DIR/hills_<scene>.png (native pixels) and a crop at ×3,
//! hills_<scene>_x3.png. Each scene's simulation is kept in
//! OUT_DIR/cache_hills_<scene>.bin and read back on the next run, so
//! drawing changes compare on the same frame.

use fv_core::cell::Cell;
use fv_core::rad::Sky;
use fv_core::sim::Sim;
use fv_core::substance::*;
use fv_core::view::{View, ViewCell, Viewer};
use fv_render::{Camera, Renderer};

const N: usize = 256;
const NZ: usize = 48;
const SCENES: [&str; 3] = ["overcast", "clear", "winter"];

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

fn world(scene: &str) -> fv_core::world::World {
    let t = fv_core::units::celsius(15);
    let mut w = fv_core::world::World::new(N, N, NZ, 7, t);
    let subs = w.subs.clone();
    let soil = Cell::solid_of(SOIL, 1000, 150, t, &subs);
    let grass = Cell::solid_of(GRASS, if scene == "winter" { 20 } else { 1000 }, 400, t, &subs);
    let stone = Cell::solid_of(STONE, 1000, 2, t, &subs);
    let litter = Cell::solid_of(LEAVES, 1000, 400, t, &subs);
    for y in 0..N { for x in 0..N {
        // Two broad hills and a hollow, ~3 m (30 cells) from low to high.
        let (fx, fy) = (x as f32, y as f32);
        let bump = |cx: f32, cy: f32, r: f32| (-((fx - cx).powi(2) + (fy - cy).powi(2)) / (r * r)).exp();
        let h = 8.0 + 22.0 * bump(80.0, 90.0, 60.0) + 16.0 * bump(190.0, 170.0, 50.0) - 6.0 * bump(170.0, 60.0, 35.0)
            + 4.0 * (noise(x, y, 1, 30.0) - 0.5);
        let top = h.round().max(2.0) as usize;
        for z in 0..top { w.set(x, y, z, soil) }
        let bare = noise(x, y, 3, 12.0) > 0.74;
        let leafy = noise(x, y, 5, 25.0) > 0.7;
        w.set(x, y, top, if bare { soil } else if leafy { litter } else { grass });
        // A dressed stone wall 4 cells high, 2 thick.
        if (120..170).contains(&x) && (110..112).contains(&y) { for z in top + 1..top + 5 { w.set(x, y, z, stone) } }
        // A rock outcrop, stepped by whole cells.
        let (dx, dy) = (fx - 60.0, fy - 200.0);
        let r = (dx * dx + dy * dy).sqrt();
        if r < 9.0 { let hh = ((9.0 - r) / 2.0 + noise(x, y, 4, 3.0)).floor() as usize; for z in top..=top + hh { w.set(x, y, z, stone) } }
    } }
    fv_core::scene::bond_all(&mut w, fv_core::scene::natural_bonds);
    w
}

fn sky_of(name: &str) -> Sky {
    // 21 May about 11:00: the sun ~55° up, from the south-east-ish.
    let to = |az: [f64; 2], elev_deg: f64| {
        let e = elev_deg.to_radians();
        let n = (az[0] * az[0] + az[1] * az[1]).sqrt();
        let d = [-az[0] / n * e.cos(), -az[1] / n * e.cos(), -e.sin()];
        let l = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
        d.map(|v| (v / l * 65536.0) as i64)
    };
    match name {
        // Thick cloud: a weak beam, a bright even sky.
        "overcast" => Sky { sun_w_m2: 90, sun_dir: to([0.2, -1.0], 55.0), sky_w_m2: 210, clear: false, ..Sky::NIGHT },
        // 17 Mar noon at 52° N: the sun ~37° up, from the south.
        "winter" => Sky { sun_w_m2: 700, sun_dir: to([0.0, -1.0], 37.0), sky_w_m2: 70, ..Sky::NIGHT },
        "clear" => Sky { sun_w_m2: 880, sun_dir: to([0.2, -1.0], 55.0), sky_w_m2: 55, ..Sky::NIGHT },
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

/// A `cw` × `ch` crop from (`x0`, `y0`), each pixel `k` × `k`.
fn crop_up(px: &[u8], w: u32, x0: u32, y0: u32, cw: u32, ch: u32, k: u32) -> Vec<u8> {
    let mut o = vec![0u8; (cw * ch * k * k * 4) as usize];
    for y in 0..ch * k { for x in 0..cw * k {
        let s = (((y0 + y / k) * w + x0 + x / k) * 4) as usize;
        let d = ((y * cw * k + x) * 4) as usize;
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
            view.tick = 20;
            return view;
        }
    }
    for _ in 0..20 { sim.step() }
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
    let (pw, ph) = (832u32, 514u32);
    let cam = Camera { centre: [128, 128, 14], scale: 1 };
    for name in SCENES {
        if only.as_deref().is_some_and(|o| o != name) { continue }
        let sky = sky_of(name);
        let mut sim = Sim::new(world(name), sky);
        let view = view_of(&mut sim, &format!("{out}/cache_hills_{name}.bin"));
        let mut r = Renderer::new_headless(pw, ph).unwrap();
        r.exposure.sky_w_m2 = Some((sky.sun_w_m2 + sky.sky_w_m2) as f32);
        r.sky_light_w_m2 = Some(sky.sky_w_m2 as f32);
        r.set_sky(&sky);
        for _ in 0..20 { r.render(&view, &cam); }
        let px = r.render(&view, &cam);
        write_png(&format!("{out}/hills_{name}.png"), pw, ph, &px);
        let (cw, ch) = (277u32, 171u32);
        write_png(&format!("{out}/hills_{name}_x3.png"), cw * 3, ch * 3, &crop_up(&px, pw, pw / 2 - cw / 2 - 120, ph / 2 - ch / 2, cw, ch, 3));
    }
}

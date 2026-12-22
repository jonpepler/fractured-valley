//! One small scene through the day: a stone hut, a tree, a lit campfire and
//! two people, at dawn, noon, dusk (and a low evening sun from the side, so
//! the long shadows fall where the camera sees them), overcast, and at night
//! by the fire. For looking at the light and colour of the picture.
//!
//!   VK_ICD_FILENAMES=/usr/share/vulkan/icd.d/lvp_icd.json \
//!   cargo run --release -p fv-render --example daylight -- OUT_DIR [SCENE]
//!
//! Writes OUT_DIR/<scene>.png and <scene>_x3.png. Each scene's simulation
//! (90 ticks, a few minutes) is kept in OUT_DIR/cache_<scene>.bin and read
//! back on the next run, so drawing changes can be compared on the same
//! frame.

use fv_core::cell::Cell;
use fv_core::rad::Sky;
use fv_core::sim::{Command, Scheduled, Sim};
use fv_core::substance::*;
use fv_core::view::{View, ViewCell, Viewer};
use fv_draw::standin::{self, Colours};
use fv_draw::{Hint, Living, Plan};
use fv_render::{Camera, Renderer};

const N: usize = 72;
const GROUND: f32 = 4.0;
const FIRE: (usize, usize) = (31, 39);
const SCENES: [&str; 6] = ["dawn", "noon", "dusk", "lowsun", "overcast", "night"];

fn world() -> fv_core::world::World {
    let t = fv_core::units::celsius(15);
    let mut w = fv_core::world::World::new(N, N, 60, 7, t);
    let subs = w.subs.clone();
    let soil = Cell::solid_of(SOIL, 1000, 150, t, &subs);
    let grass = Cell::solid_of(GRASS, 1000, 400, t, &subs);
    let stone = Cell::solid_of(STONE, 1000, 2, t, &subs);
    let wood = Cell::solid_of(WOOD, 1000, 120, t, &subs);
    let leaves = Cell::solid_of(LEAVES, 1000, 400, t, &subs);
    let kindling = Cell::solid_of(KINDLING, 1000, 80, t, &subs);
    for y in 0..N { for x in 0..N {
        for z in 0..4 { w.set(x, y, z, soil) }
        if (x * 7 + y * 13) % 5 != 0 && !(20..60).contains(&x) || !(34..50).contains(&y) { w.set(x, y, 4, grass) }
    } }
    // A stone hut with a door on its +y side and a pitched wooden roof.
    let (hx, hy) = (8, 8);
    for x in hx..hx + 30 { for y in hy..hy + 24 {
        let edge = x == hx || x == hx + 29 || y == hy || y == hy + 23;
        for z in 4..24 { if edge && !(y == hy + 23 && (hx + 12..hx + 18).contains(&x) && z < 22) { w.set(x, y, z, stone) } }
        let d = (y as i32 - (hy as i32 + 11)).abs().min((y as i32 - (hy as i32 + 12)).abs());
        let zr = 24 + (12 - d).max(0) as usize / 2;
        for z in 24..=zr { if z == zr || z == 24 { w.set(x, y, z, wood) } }
    } }
    // A tree.
    let (tx, ty) = (54usize, 14usize);
    for z in 4..30 { for x in tx..tx + 2 { for y in ty..ty + 2 { w.set(x, y, z, wood) } } }
    for x in tx - 10..tx + 12 { for y in ty - 10..ty + 12 { for z in 22..46 {
        let (dx, dy, dz) = (x as f32 - tx as f32 - 0.5, y as f32 - ty as f32 - 0.5, (z as f32 - 34.0) * 1.2);
        if dx * dx + dy * dy + dz * dz < 100.0 && (x * 31 + y * 17 + z * 7) % 4 != 0 { w.set(x, y, z, leaves) }
    } } }
    // A campfire on the bare track: kindling, wood checkered over it, two logs.
    let (cx, cy) = FIRE;
    for y in cy..cy + 4 { for x in cx..cx + 4 { w.set(x, y, 4, kindling); w.set(x, y, 5, if (x + y) % 2 == 0 { kindling } else { wood }) } }
    for x in cx..cx + 4 { w.set(x, cy, 6, wood); w.set(x, cy + 3, 6, wood) }
    fv_core::scene::bond_all(&mut w, fv_core::scene::natural_bonds);
    w
}

/// The sim's sky for each scene. `to` is the direction *to* the sun from
/// its compass direction (world x, y) and height in degrees.
fn sky_of(name: &str) -> Sky {
    let to = |az: [f64; 2], elev_deg: f64| {
        let e = elev_deg.to_radians();
        let n = (az[0] * az[0] + az[1] * az[1]).sqrt();
        let d = [-az[0] / n * e.cos(), -az[1] / n * e.cos(), -e.sin()];
        let l = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
        d.map(|v| (v / l * 65536.0) as i64)
    };
    match name {
        // Low from the front left (+y): lights the left faces.
        "dawn" => Sky { sun_w_m2: 250, sun_dir: to([-0.3, 1.0], 5.0), sky_w_m2: 30, ..Sky::NIGHT },
        "noon" => Sky { sun_w_m2: 900, sun_dir: to([0.3, 0.4], 58.0), sky_w_m2: 110, ..Sky::NIGHT },
        // Low from the right (+x): lights the right faces.
        "dusk" => Sky { sun_w_m2: 250, sun_dir: to([1.0, -0.3], 5.0), sky_w_m2: 25, ..Sky::NIGHT },
        // Low from the far left (-x): the long shadows run toward the camera's right.
        "lowsun" => Sky { sun_w_m2: 400, sun_dir: to([-1.0, 0.25], 9.0), sky_w_m2: 35, ..Sky::NIGHT },
        // No direct sun, a dim grey sky.
        "overcast" => Sky { sun_w_m2: 0, sun_dir: to([1.0, -0.3], 20.0), sky_w_m2: 60, clear: false, ..Sky::NIGHT },
        "night" => Sky::moon(),
        s => panic!("scene is one of {SCENES:?}, not {s:?}"),
    }
}

fn dress(skin: u32, cloth: u32, hair: u32) -> Colours {
    let c = |v: u32| [(v >> 16) as u8, (v >> 8) as u8, v as u8];
    [c(skin), c(cloth), c(hair), [0; 3], [0; 3], [0; 3], [0x2a, 0x22, 0x1c]]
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

/// The scene's view after 90 ticks with the fire lit, from the cache if
/// there is one (raw view cells: only drawing changes between runs).
fn view_of(sim: &mut Sim, cache: &str) -> View {
    let mut view = Viewer::new().view_sim(sim);
    let n = view.cells.len() * std::mem::size_of::<ViewCell>();
    if let Ok(b) = std::fs::read(cache) {
        if b.len() == n {
            // SAFETY: ViewCell is plain repr(C) data, written by this example.
            unsafe { std::ptr::copy_nonoverlapping(b.as_ptr(), view.cells.as_mut_ptr() as *mut u8, n) }
            view.tick = 90;
            return view;
        }
    }
    let (cx, cy) = FIRE;
    let torch = [(cx, cy, 4), (cx + 2, cy + 1, 4), (cx + 1, cy + 3, 4), (cx + 3, cy + 2, 4)];
    for t in 0..40 { for (i, p) in torch.iter().enumerate() {
        sim.schedule(Scheduled { tick: t, peer: 0, seq: i as u32, command: Command::Heat { x: p.0 as u16, y: p.1 as u16, z: p.2 as u16, energy: fv_core::units::joules(1500) } })
    } }
    let clock = std::time::Instant::now();
    for _ in 0..90 { sim.step() }
    eprintln!("sim {:.0} s", clock.elapsed().as_secs_f32());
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
    let (pw, ph) = (220u32, 150u32);
    let cam = Camera { centre: [36, 36, 14], scale: 1 };
    // The eye adapted to full day (as WO30's lab): dawn and dusk are shown
    // at a third of it, dimmer, not adapted back up.
    let day_exposure = 23.4;
    let figures = vec![
        standin::moving_on(1, Plan::Biped, [28.0, 45.0, GROUND], -0.6, 0.0, 17.0, Hint::Stand, dress(0xd9a076, 0x3f5f8a, 0x3a2618), &|_, _| GROUND),
        standin::moving_on(2, Plan::Biped, [38.0, 42.0, GROUND], 2.6, 0.0, 17.0, Hint::Stand, dress(0x8a583a, 0x9a342c, 0x1e1612), &|_, _| GROUND),
    ];
    for name in SCENES {
        if only.as_deref().is_some_and(|o| o != name) { continue }
        let sky = sky_of(name);
        let mut sim = Sim::new(world(), sky);
        let view = view_of(&mut sim, &format!("{out}/cache_{name}.bin"));
        let mut r = Renderer::new_headless(pw, ph).unwrap();
        r.min_figure_px = 0.0;
        r.exposure.sky_w_m2 = Some((sky.sun_w_m2 + sky.sky_w_m2) as f32);
        r.sky_light_w_m2 = Some(sky.sky_w_m2 as f32);
        r.set_sky(&sky);
        r.exposure.fixed = match name { "dawn" | "dusk" | "lowsun" => Some(day_exposure * 0.33), "overcast" => Some(day_exposure * 0.25), "night" => Some(0.02), _ => None };
        r.set_living(Living { tick: view.tick, figures: figures.clone(), ..Default::default() });
        for _ in 0..20 { r.render(&view, &cam); }
        let px = r.render(&view, &cam);
        let glow: f32 = view.cells.iter().map(|c| c.glow.iter().sum::<f32>()).sum();
        eprintln!("{name}: exposure {:.3}, flames {}, smoke {}, glow {glow:.1} W", r.stats.exposure, r.stats.flames, r.stats.smoke);
        write_png(&format!("{out}/{name}.png"), pw, ph, &px);
        write_png(&format!("{out}/{name}_x3.png"), pw * 3, ph * 3, &upscale(&px, pw, ph, 3));
    }
}

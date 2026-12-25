//! A dusk clip of the generated valley as the sandbox draws it, at 1× (a
//! 20-minute day) on a machine a fifth this one's speed: the view's fill
//! budget a fifth of the worker's, the sun setting from `FROM`° to `TO`°,
//! the simulation a tick a view. Raw RGBA frames go to stdout (for
//! ffmpeg); a line a frame on stderr says the sun's height and how far the
//! far land's shadows trail it (WO28).
//!
//!   VK_ICD_FILENAMES=... cargo run --release -p fv-sandbox --example dusk_clip -- 8 -2 10 \
//!     | ffmpeg -f rawvideo -pix_fmt rgba -s 960x600 -r 10 -i - -pix_fmt yuv420p out.mp4
use fv_core::rad::Sky;
use fv_sandbox::*;
use std::io::Write;

/// A clear sky with the sun `elev` degrees up, as the game's (fv-showcase
/// `weather::sky_at`, clear: the sun gone below 1.15°, the twilight after
/// in whole W/m² down to 1, then µW/m² through the moon's channel), from
/// the south-west and turning as it sets (about 1.3° of direction to a
/// degree of height).
fn sky_at(elev: f64) -> Sky {
    let up = elev.to_radians().sin();
    if up <= 0.02 {
        let tw = 3.0 * 10f64.powf(-(-up.asin().to_degrees()) / 3.0);
        let mut s = Sky::NIGHT;
        if tw >= 1.0 { s.sky_w_m2 = tw.round() as i64 } else if tw * 1e6 >= 1.0 { s.moon_uw_m2 = (tw * 1e6) as i64 }
        return s;
    }
    let h = elev.to_radians().cos();
    let az = (250.0 - 1.3 * (8.0 - elev)).to_radians();
    let toward = [az.sin() * h, az.cos() * h, -up];
    Sky { sun_w_m2: (1000.0 * up.powf(0.6)) as i64, sun_dir: toward.map(|v| (v * 65_536.0) as i64), sky_w_m2: (60.0 * up.sqrt()) as i64, ..Sky::NIGHT }
}

fn main() {
    let a: Vec<f64> = std::env::args().skip(1).map(|s| s.parse().unwrap()).collect();
    let (from, to, fps) = (a[0], a[1], a[2]);
    // 1×: 360° in 20 minutes; a fifth the speed: a fifth of the 30 ms a
    // view's fill gets natively, for each of the views a frame stands for
    // (a view each 50 ms).
    let per_frame = 0.3 / fps;
    let views = (20.0 / fps).round().max(1.0) as u32;
    let fill_ms = std::env::var("FILL_MS").map_or(30.0 / 5.0, |s| s.parse().unwrap());
    let mut s = fv_wasm::sandbox::Sandbox::generated(40, 7).unwrap();
    let size = s.size();
    let (cx, cy) = (size[0] as i32 / 2, size[1] as i32 / 2);
    let gz = s.ground(cx, cy);
    s.set_focus(cx, cy);
    let (w, h) = (480u32, 300u32);
    s.set_screen(cx, cy, gz, 0, w, h);
    for d in 0..25 { let (x, y) = (cx - 16 + d % 5 * 8, cy - 16 + d / 5 * 8); let z = s.ground(x, y); s.put_box(x, y, z + 3, x, y, z + 3, "air", 0, false, 0, 10.0).unwrap(); }
    s.sim_mut().sky = sky_at(from);
    let pending = |s: &fv_wasm::sandbox::Sandbox| { let st = s.stats(); let i = st.find("\"pending\":").unwrap() + 10; st[i..].split(|c: char| !c.is_ascii_digit()).next().unwrap().parse::<u32>().unwrap() };
    let mut t = 0;
    while pending(&s) > 0 && t < 200 { s.step(1); t += 1 }
    let mut blocks = Blocks::default();
    let mut r = fv_render::Renderer::new_headless(w * 2, h * 2).expect("GPU");
    let take = |s: &mut fv_wasm::sandbox::Sandbox, blocks: &mut Blocks, r: &mut fv_render::Renderer| {
        let f = decode_frame(&s.view()).unwrap();
        if let Some(p) = f.patch { blocks.apply(f.bricks, p) }
        let (reset, ids) = blocks.take_changed();
        if reset { r.clear_block_groups() }
        for id in ids { let (mut b, mut far) = (Vec::new(), Vec::new()); blocks.turned_brick(id, f.world, false, 0, &mut b, &mut far); r.set_block_group_far(id, b, far) }
        (f.view, f.world)
    };
    while s.unsummarised() + s.shadows_left() > 0 { take(&mut s, &mut blocks, &mut r); s.fill(1e9) }
    let cam = fv_render::Camera { centre: [cx, cy, gz], scale: 1 };
    let mut out = std::io::stdout().lock();
    let mut e = from;
    let mut frame = 0;
    while e > to {
        let mut got = None;
        for _ in 0..views {
            e -= per_frame / views as f64;
            s.sim_mut().sky = sky_at(e);
            s.step(1);
            s.fill(fill_ms);
            got = Some(take(&mut s, &mut blocks, &mut r));
        }
        let (view, world) = got.unwrap();
        let v = compose_world(None, &view, world, &[], &[], false, 1.0, 0);
        r.set_world_box(Some([world[0] as i32, world[1] as i32]));
        r.set_sky(&s.sim().sky);
        let px = r.render(&v, &cam);
        out.write_all(&px).unwrap();
        eprintln!("frame {frame}: sun {e:.2}°, shadows {:.1}° off it, {} bricks left in the sweep, exposure {:.4}", s.shadow_lag(), s.shadows_left(), r.stats.exposure);
        frame += 1;
    }
}

//! A dusk clip of the generated valley as the sandbox draws it, at 1× (a
//! 20-minute day) on a machine a fifth this one's speed: the view's fill
//! budget a fifth of the worker's, the sun setting from `FROM`° to `TO`°,
//! the simulation a tick a view, with a campfire lit in view (built of
//! kindling and wood on a cleared patch, lit by a torch as the sandbox's
//! campfire scene is) so its light shows as the sky darkens. Each frame
//! carries a legend of what is simulated, scripted and overlaid, and a tag
//! of the sun's height and the time. Raw RGBA frames go to stdout, or,
//! given a fourth argument, to ffmpeg writing that mp4; `CLIP_LABEL`
//! (e.g. "before") is drawn large in the bottom right. A line a frame on
//! stderr says the sun's height and how far the far land's shadows trail
//! it (WO28). `dusk_clip.sh` beside this renders and stacks the clips.
//! The far land's shadows are drawn as a film draws them (every sweep done
//! before each frame, `Sandbox::set_film`); `CLIP_LIVE=1` draws them as
//! the game does, with the view's fill budget.
//!
//!   VK_ICD_FILENAMES=... cargo run --release -p fv-sandbox --example dusk_clip -- 8 -2 10 out.mp4
use fv_core::rad::Sky;
use fv_core::twilight;
use fv_sandbox::*;
use fv_core::substance::{KINDLING, SOIL, WOOD};
use fv_render::layers::{text_width, Canvas};
use std::io::Write;

/// A clear sky with the sun `elev` degrees up, as fv-showcase's
/// `weather::sky_at` makes it, clear: below 1.15° the measured twilight
/// (fv-core `twilight`), in whole W/m² of skylight and the rest through the
/// moon's µW/m² channel from overhead; from the south-west and turning as
/// it sets (about 1.3° of direction to a degree of height).
fn sky_at(elev: f64) -> Sky {
    let up = elev.to_radians().sin();
    // The day sky's sun (on a surface facing it) and skylight, W/m².
    let day = |up: f64| ((1000.0 * up.powf(0.6)) as i64, (60.0 * up.sqrt()) as i64);
    if up <= twilight::TOP_UP { return twilight::clear_sky(elev, toward(elev)) }
    let (b, d) = day(up);
    Sky { sun_w_m2: b, sun_dir: toward(elev), sky_w_m2: d, ..Sky::NIGHT }
}

/// The way the sunlight travels with the sun `elev`° up (from the south-west, turning as it sets), Q16.
fn toward(elev: f64) -> [i64; 3] {
    let (h, up) = (elev.to_radians().cos(), elev.to_radians().sin());
    let az = (250.0 - 1.3 * (8.0 - elev)).to_radians();
    [az.sin() * h, az.cos() * h, -up].map(|v| (v * 65_536.0) as i64)
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let a: Vec<f64> = args.iter().take(3).map(|s| s.parse().unwrap()).collect();
    let (from, to, fps) = (a[0], a[1], a[2]);
    let label = std::env::var("CLIP_LABEL").unwrap_or_default();
    // 1×: 360° in 20 minutes; a fifth the speed: a fifth of the 30 ms a
    // view's fill gets natively, for each of the views a frame stands for
    // (a view each 50 ms).
    let per_frame = 0.3 / fps;
    let views = (20.0 / fps).round().max(1.0) as u32;
    let fill_ms = std::env::var("FILL_MS").map_or(30.0 / 5.0, |s| s.parse().unwrap());
    let mut s = fv_wasm::sandbox::Sandbox::generated(40, 7).unwrap();
    // A film: each view finishes every sweep of the far land's shadows
    // first, so near and far agree in every frame (the game fades them in).
    if std::env::var("CLIP_LIVE").is_err() { s.set_film(true) }
    let size = s.size();
    let (cx, cy) = (size[0] as i32 / 2, size[1] as i32 / 2);
    let gz = s.ground(cx, cy);
    s.set_focus(cx, cy);
    let (w, h) = (480u32, 300u32);
    s.set_screen(cx, cy, gz, 0, w, h);
    for d in 0..25 { let (x, y) = (cx - 16 + d % 5 * 8, cy - 16 + d / 5 * 8); let z = s.ground(x, y); s.put_box(x, y, z + 3, x, y, z + 3, "air", 0, false, 0, 10.0).unwrap(); }
    // The campfire, a little south-east of the centre, between the patches:
    // a 12×12 patch cleared to bare soil (the dry season's grass and litter
    // would carry it off), then the campfire scene's 4×4 of kindling and
    // wood on it.
    let (fx, fy) = (cx + 3, cy + 3);
    let mut torch = Vec::new();
    for y in fy - 4..fy + 8 { for x in fx - 4..fx + 8 {
        let z = s.ground(x, y);
        s.put_box(x, y, z, x, y, z, "solid", SOIL, false, 0, 10.0).unwrap();
        s.put_box(x, y, z + 1, x, y, z + 4, "air", 0, false, 0, 10.0).unwrap();
        let (i, j) = (x - fx, y - fy);
        if (0..4).contains(&i) && (0..4).contains(&j) {
            s.put_box(x, y, z + 1, x, y, z + 1, "solid", KINDLING, false, 0, 15.0).unwrap();
            s.put_box(x, y, z + 2, x, y, z + 2, "solid", if (x + y) % 2 == 0 { KINDLING } else { WOOD }, false, 0, 15.0).unwrap();
            if j == 0 || j == 3 { s.put_box(x, y, z + 3, x, y, z + 3, "solid", WOOD, false, 0, 15.0).unwrap(); }
            if [(0, 0), (2, 1), (1, 3), (3, 2)].contains(&(i, j)) { torch.push((x, y, z + 1)) }
        }
    }}
    s.sim_mut().sky = sky_at(from);
    let pending = |s: &fv_wasm::sandbox::Sandbox| { let st = s.stats(); let i = st.find("\"pending\":").unwrap() + 10; st[i..].split(|c: char| !c.is_ascii_digit()).next().unwrap().parse::<u32>().unwrap() };
    let mut t = 0;
    while pending(&s) > 0 && t < 200 { s.step(1); t += 1 }
    // Lit as the campfire scene lights it: 250 J into each torch cell a
    // tick for 200 ticks, the clip starting 100 ticks in.
    let mut lit = 0;
    let light = |s: &mut fv_wasm::sandbox::Sandbox, lit: &mut u32| { if *lit < 200 { for p in &torch { s.heat(p.0, p.1, p.2, 250); } *lit += 1 } };
    for _ in 0..100 { light(&mut s, &mut lit); s.step(1); }
    let mut blocks = Blocks::default();
    let mut r = fv_render::Renderer::new_headless(w * 2, h * 2).expect("GPU");
    let take = |s: &mut fv_wasm::sandbox::Sandbox, blocks: &mut Blocks, r: &mut fv_render::Renderer| {
        let f = decode_frame(&s.view()).unwrap();
        if let Some(p) = f.patch { blocks.apply(f.bricks, p) }
        r.set_far_blend(f.blend);
        let (reset, ids) = blocks.take_changed();
        if reset { r.clear_block_groups() }
        for id in ids { let (mut b, mut far) = (Vec::new(), Vec::new()); blocks.turned_brick(id, f.world, false, 0, &mut b, &mut far); r.set_block_group_far(id, b, far) }
        (f.view, f.world)
    };
    while s.unsummarised() + s.shadows_left() > 0 { take(&mut s, &mut blocks, &mut r); s.fill(1e9) }
    let cam = fv_render::Camera { centre: [cx, cy, gz], scale: 1 };
    // The eye adapts to the dark far slower than the renderer's default
    // (×4 a second, so the dusk land stayed as bright as by day): here at
    // most ×1.05 a second (×5 over the clip, while the light falls ×90), so
    // the land darkens with the sky and the fire wins slowly. `EYE_RATE`
    // sets it; 4 is the renderer's own.
    r.exposure.max_rate = std::env::var("EYE_RATE").map_or(1.05, |s| s.parse().unwrap());
    let mut ff = args.get(3).map(|path| {
        std::process::Command::new("ffmpeg").args(["-loglevel", "error", "-y", "-f", "rawvideo", "-pix_fmt", "rgba", "-s", &format!("{}x{}", w * 2, h * 2), "-r", &fps.to_string(), "-i", "-", "-pix_fmt", "yuv420p", "-crf", "20", path])
            .stdin(std::process::Stdio::piped()).spawn().expect("ffmpeg")
    });
    let mut out: Box<dyn Write> = match ff.as_mut() { Some(c) => Box::new(c.stdin.take().unwrap()), None => Box::new(std::io::stdout().lock()) };
    let mut e = from;
    let mut frame = 0;
    while e > to {
        let mut got = None;
        for _ in 0..views {
            e -= per_frame / views as f64;
            s.sim_mut().sky = sky_at(e);
            light(&mut s, &mut lit);
            s.step(1);
            // The worker's order: the tick's view, then the spare time's
            // fill (a fill straight after a step, before the view, reads
            // the refined bricks' old slots once a burning brick has come
            // or gone, and panics).
            got = Some(take(&mut s, &mut blocks, &mut r));
            s.fill(fill_ms);
        }
        let (view, world) = got.unwrap();
        let v = compose_world(None, &view, world, &[], &[], false, 1.0, 0);
        r.set_world_box(Some([world[0] as i32, world[1] as i32]));
        r.set_sky(&s.sim().sky);
        let mut c = Canvas { w: w * 2, h: h * 2, px: r.render(&v, &cam) };
        let secs = (from - e) / 0.3;
        let sky = s.sim().sky;
        let light = sky.sun_w_m2 as f64 * (-sky.sun_dir[2] as f64 / 65_536.0).max(0.0) + sky.sky_w_m2 as f64 + sky.moon_uw_m2 as f64 * 1e-6;
        overlay(&mut c, &format!("sun {e:+.2} deg  sky {light:.2} W/m2  game time +{:02}:{:04.1}", (secs / 60.0) as u32, secs % 60.0), &label);
        out.write_all(&c.px).unwrap();
        eprintln!("frame {frame}: sun {e:.2}°, sky {light:.3} W/m², shadows {:.1}° off it, {} bricks left in the sweep, exposure {:.4}", s.shadow_lag(), s.shadows_left(), r.stats.exposure);
        frame += 1;
    }
    drop(out);
    if let Some(mut c) = ff { assert!(c.wait().unwrap().success(), "ffmpeg failed") }
}

/// The overlay, drawn into the frame here and nowhere in the simulation: the
/// sun and time tag along the top, the legend in the bottom left, and the
/// clip's label, if any, in the bottom right; each on a darkened box.
fn overlay(c: &mut Canvas, tag: &str, label: &str) {
    let shade = |c: &mut Canvas, x: i32, y: i32, w: i32, h: i32| {
        for yy in y.max(0)..(y + h).min(c.h as i32) { for xx in x.max(0)..(x + w).min(c.w as i32) {
            let i = ((yy as u32 * c.w + xx as u32) * 4) as usize;
            for p in &mut c.px[i..i + 3] { *p /= 4 }
        }}
    };
    let (k, lh) = (2, 20);
    shade(c, 0, 0, text_width(tag, k) + 16, lh + 8);
    c.text(8, 6, tag, [255, 255, 255], k);
    let legend: [(&str, &str, [u8; 3]); 3] = [
        ("SIMULATED", "light on the land, the fire, its heat", [255, 190, 90]),
        ("SCRIPTED ", "sky and sun path, camera, exposure, fire laid+lit", [140, 200, 255]),
        ("OVERLAID ", "these labels", [200, 200, 200]),
    ];
    let wide = legend.iter().map(|l| text_width(l.0, k) + 8 + text_width(l.1, 1)).max().unwrap() + 16;
    let top = c.h as i32 - 3 * lh - 10;
    shade(c, 0, top, wide, 3 * lh + 10);
    for (n, (head, body, col)) in legend.iter().enumerate() {
        let y = top + 6 + n as i32 * lh;
        c.text(8, y, head, *col, k);
        c.text(8 + text_width(head, k) + 8, y + 4, body, [235, 235, 235], 1);
    }
    if !label.is_empty() {
        let kw = 4;
        let x = c.w as i32 - text_width(label, kw) - 16;
        let y = c.h as i32 - 8 * kw - 16;
        shade(c, x - 8, y, c.w as i32 - x + 8, 8 * kw + 16);
        c.text(x, y + 8, label, [255, 255, 255], kw);
    }
}

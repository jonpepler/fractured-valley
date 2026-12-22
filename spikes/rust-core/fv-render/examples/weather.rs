//! Falling weather (`fv_render::weather`) over the walkers scene: rain,
//! snow and sleet at a few rates and winds, as PNG stills and an mp4 in
//! which the camera pans slowly (the drops should move with the ground,
//! not slide across it). Also times the overlay at 1280×720.
//!
//!   VK_ICD_FILENAMES=/usr/share/vulkan/icd.d/lvp_icd.json \
//!   cargo run --release -p fv-render --example weather -- --out DIR
//!
//! Options: --bench (only time the overlay), --scale N (video, default 3), --seconds S per weather (default
//! 3), --fps N (default 20), --out DIR. Writes DIR/weather.mp4,
//! DIR/weather-<name>.png (one still each, scale 3), and
//! DIR/weather-<name>-fNN.png (four consecutive frames, close up).

use fv_core::cell::Cell;
use fv_core::rad::Sky;
use fv_core::sim::Sim;
use fv_core::substance::*;
use fv_core::view::Viewer;
use fv_draw::standin::{self, DEER, CROW};
use fv_draw::{Figure, Living};
use fv_render::weather::{overlay, Kind, Weather};
use fv_render::{Camera, Renderer};
use std::io::Write;
use std::process::{Command as Process, Stdio};
use std::time::Instant;

const N: usize = 64;
const NZ: usize = 24;
const GROUND: f32 = 4.0;

/// The walkers' field (as in the living example): grass on soil, a bare
/// patch, a low stone wall and a post.
fn world() -> fv_core::world::World {
    let t = fv_core::units::celsius(5);
    let mut w = fv_core::world::World::new(N, N, NZ, 7, t);
    let subs = w.subs.clone();
    let soil = Cell::solid_of(SOIL, 1000, 150, t, &subs);
    let grass = Cell::solid_of(GRASS, 1000, 400, t, &subs);
    let stone = Cell::solid_of(STONE, 1000, 2, t, &subs);
    let wood = Cell::solid_of(WOOD, 1000, 120, t, &subs);
    for y in 0..N { for x in 0..N { for z in 0..4 { w.set(x, y, z, soil) } w.set(x, y, 4, grass) } }
    let air = Cell::air(t, &subs);
    for y in 30..46 { for x in 20..40 { if (x as i32 - 30).pow(2) * 16 / 25 + (y as i32 - 38).pow(2) < 64 { w.set(x, y, 4, air) } } }
    for x in 10..46 { for y in 24..26 { for z in 4..7 { w.set(x, y, z, stone) } } }
    for x in 44..46 { for y in 26..34 { for z in 4..7 { w.set(x, y, z, stone) } } }
    for z in 4..20 { for y in 48..50 { for x in 16..18 { w.set(x, y, z, wood) } } }
    fv_core::scene::bond_all(&mut w, fv_core::scene::natural_bonds);
    w
}

/// People walking to and fro, deer and a crow.
fn cast(t: f32) -> Vec<Figure> {
    let flat = |_: f32, _: f32| GROUND;
    let to_and_fro = |id: u64, a: [f32; 2], b: [f32; 2], t: f32| {
        let path = move |s: f32| {
            let d = ((b[0] - a[0]).powi(2) + (b[1] - a[1]).powi(2)).sqrt();
            let u = (s / d).rem_euclid(2.0);
            let f = if u < 1.0 { u } else { 2.0 - u };
            let dir = if u < 1.0 { 1.0 } else { -1.0 };
            ([a[0] + (b[0] - a[0]) * f, a[1] + (b[1] - a[1]) * f], ((b[1] - a[1]) * dir).atan2((b[0] - a[0]) * dir))
        };
        standin::along_on(id, fv_draw::Plan::Biped, &path, t, 17.0, fv_draw::Hint::Walk, fv_draw::Shape::default(), standin::person_colours(id), &flat)
    };
    let mut v = vec![
        to_and_fro(1, [8.0, 44.0], [56.0, 40.0], t),
        to_and_fro(2, [40.0, 60.0], [36.0, 30.0], t + 3.0),
        standin::stand(5, [28.0, 36.0, GROUND], 0.3, t, standin::person_colours(5)),
        {
            let round = standin::circle([40.0, 50.0], 13.0, std::f32::consts::PI, true);
            let mut f = standin::along_on(6, fv_draw::Plan::Quadruped, &round, t, 15.0, fv_draw::Hint::Walk, standin::DEER_SHAPE, DEER, &flat);
            f.marks = standin::DEER_MARKS.to_vec();
            f
        },
        standin::quadruped(7, [58.0, 56.0, GROUND], 2.6, t, fv_draw::Hint::Graze, DEER),
        standin::bird_flying(9, [32.0, 32.0, GROUND + 26.0], 18.0, 40.0, t, 4.5, CROW),
    ];
    v.retain(|f| (0.0..N as f32).contains(&f.at[0]) && (0.0..N as f32).contains(&f.at[1]));
    v
}

/// The weathers shown, in order: (name, weather). Wind in mm/s.
fn weathers() -> Vec<(&'static str, Weather)> {
    let w = |kind, rate, wind, cloud| Weather { kind, rate_mm_h: rate, wind_mm_s: wind, cloud_permille: cloud, flash: None };
    vec![
        ("drizzle", w(Kind::Rain, 0.5, [0.0, 0.0], 400)),
        ("rain-windy", w(Kind::Rain, 4.0, [4000.0, 0.0], 750)),
        ("downpour-storm", w(Kind::Rain, 30.0, [-2000.0, 5000.0], 1000)),
        ("snow-light", w(Kind::Snow, 0.5, [600.0, 0.0], 600)),
        ("snow-heavy-windy", w(Kind::Snow, 4.0, [-2500.0, 0.0], 850)),
        ("sleet", w(Kind::Sleet, 3.0, [2500.0, 1000.0], 800)),
    ]
}

/// The storm's lightning: two flashes (one with a flicker) given by the
/// caller, as an event would drive them.
fn flash(name: &str, t: f32) -> Option<f32> {
    if name != "downpour-storm" { return None }
    for (at, peak) in [(0.8f32, 1.0f32), (1.05, 0.6), (2.2, 0.8)] {
        let d = t - at;
        if (0.0..0.3).contains(&d) { return Some(peak * (1.0 - d / 0.3)) }
    }
    None
}

fn main() {
    let raw: Vec<String> = std::env::args().skip(1).collect();
    let opt = |k: &str| raw.iter().position(|a| a == k).and_then(|i| raw.get(i + 1)).cloned();
    let out = opt("--out").unwrap_or_else(|| "render".into());
    let scale: u32 = opt("--scale").map(|s| s.parse().expect("--scale N")).unwrap_or(3);
    let seconds: f32 = opt("--seconds").map(|s| s.parse().expect("--seconds S")).unwrap_or(3.0);
    let fps: u32 = opt("--fps").map(|s| s.parse().expect("--fps N")).unwrap_or(20);
    if raw.iter().any(|a| a == "--bench") { return bench() }
    std::fs::create_dir_all(&out).expect("make output directory");

    let sky = Sky::afternoon();
    let mut sim = Sim::new(world(), sky);
    let mut viewer = Viewer::new();
    viewer.blend = 0.1;
    for _ in 0..10 { sim.step() }
    let native = (2 * (N * 2) + 16, N * 2 + 40);
    let (w, h) = ((native.0 as u32 * scale).next_multiple_of(2), (native.1 as u32 * scale).next_multiple_of(2));
    let mut wide = Renderer::new_headless(w, h).expect("GPU");
    let (cw, ch) = (480, 320);
    let mut close = Renderer::new_headless(cw, ch).expect("GPU");
    for r in [&mut wide, &mut close] {
        r.exposure.sky_w_m2 = Some((sim.sky.sun_w_m2 + sim.sky.sky_w_m2) as f32);
        r.sky_light_w_m2 = Some(sim.sky.sky_w_m2 as f32);
    }

    let path = format!("{out}/weather.mp4");
    let mut video = Process::new("ffmpeg")
        .args(["-y", "-loglevel", "error", "-f", "rawvideo", "-pix_fmt", "rgba", "-s", &format!("{w}x{h}"), "-r", &fps.to_string(), "-i", "-",
               "-c:v", "libx264", "-pix_fmt", "yuv420p", "-crf", "16", "-preset", "veryfast", &path])
        .stdin(Stdio::piped()).spawn().expect("start ffmpeg");
    let frames = (seconds * fps as f32).round() as u32;
    let mut overlay_s = 0.0;
    let mut overlaid = 0;
    let mut clock = 0.0f32;
    for (name, weather) in weathers() {
        for k in 0..frames {
            // 20 ticks a second (50 ms each), whatever the video's rate.
            let steps = ((clock + 1.0 / fps as f32) * 20.0).floor() as i64 - (clock * 20.0).floor() as i64;
            for _ in 0..steps { sim.step() }
            let t = k as f32 / fps as f32;
            let view = viewer.view_sim(&sim);
            let living = Living { tick: sim.world.tick, figures: cast(clock), ..Living::default() };
            // A slow pan, one cell along x every half second.
            let cam = Camera { centre: [N as i32 / 2 - 4 + (t * 2.0) as i32, N as i32 / 2, 8], scale };
            wide.set_living(living.clone());
            let mut px = wide.render(&view, &cam);
            let weather = Weather { flash: flash(name, t), ..weather };
            let start = Instant::now();
            overlay(&mut px, w, h, &cam, &weather, clock as f64);
            overlay_s += start.elapsed().as_secs_f64();
            overlaid += 1;
            video.stdin.as_mut().unwrap().write_all(&px).expect("write to ffmpeg");
            if k == frames / 2 { write_png(&format!("{out}/weather-{name}.png"), w, h, &px) }
            // Four consecutive close-up frames, for checking for swimming
            // and flicker (the close camera holds still).
            if (frames / 2..frames / 2 + 4).contains(&k) {
                close.set_living(living);
                let ccam = Camera { centre: [30, 36, 6], scale: 4 };
                let mut cpx = close.render(&view, &ccam);
                overlay(&mut cpx, cw, ch, &ccam, &weather, clock as f64);
                write_png(&format!("{out}/weather-{name}-f{:02}.png", k - frames / 2), cw, ch, &cpx);
            }
            clock += 1.0 / fps as f32;
        }
    }
    drop(video.stdin.take());
    video.wait().expect("ffmpeg");
    println!("{path}");
    println!("overlay {:.2} ms/frame over {overlaid} frames ({w}×{h})", overlay_s * 1000.0 / overlaid as f64);
    bench();
}

/// Times the overlay alone.
fn bench() {
    // Timing at 1280×720, one thread, at scales 1 to 3.
    let (bw, bh) = (1280u32, 720u32);
    let base: Vec<u8> = (0..bw * bh).flat_map(|i| [(i % 251) as u8, (i % 241) as u8, (i % 239) as u8, 255]).collect();
    for scale in [1, 2, 3] {
        let cam = Camera { centre: [32, 32, 8], scale };
        let mut line = format!("1280×720 scale {scale}:");
        let overcast = ("overcast only", Weather { cloud_permille: 800, ..Weather::CLEAR });
        for (name, weather) in std::iter::once(overcast).chain(weathers()) {
            let mut px = base.clone();
            let reps = 40;
            let start = Instant::now();
            for k in 0..reps { overlay(&mut px, bw, bh, &cam, &Weather { flash: flash(name, k as f32 * 0.05), ..weather }, k as f64 * 0.05) }
            line += &format!(" {name} {:.2} ms", start.elapsed().as_secs_f64() * 1000.0 / reps as f64);
        }
        println!("{line}");
    }
}

fn write_png(path: &str, width: u32, height: u32, rgba: &[u8]) {
    let file = std::io::BufWriter::new(std::fs::File::create(path).expect("create png"));
    let mut enc = png::Encoder::new(file, width, height);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    enc.write_header().and_then(|mut w| w.write_image_data(rgba)).expect("write png");
}

//! The planet as a globe (decision 20.9): a stand-in cube-sphere planet
//! drawn as a pixel-art ball. Writes stills and videos named after the mode.
//!
//!   VK_ICD_FILENAMES=/usr/share/vulkan/icd.d/lvp_icd.json \
//!   cargo run --release -p fv-render --example globe -- --spin --out DIR
//!
//! Modes (any number; default --spin --faces):
//!   --spin    one full turn of the planet, sun fixed, clouds drifting:
//!             globe_spin.mp4, and stills globe_spin_<k>.png
//!   --faces   the cube's six faces tinted, their edges and the 8 corners
//!             marked, from several sides: globe_faces.png, globe_faces_<side>.png,
//!             and a turn of it: globe_faces.mp4
//!   --close   close-ups where the cells show as pixel art, with and without
//!             cell outlines: globe_close.png, globe_close_grid.png,
//!             globe_close_edge.png (across a face edge)
//!   --year    a year of seasons from a fixed view: the terminator tilts with
//!             the sun's declination: globe_year.mp4 and stills
//!   --bench   time frames at a 256 px ball (no readback, and with readback)
//! Options:
//!   --n N         cells per face edge, default 128
//!   --size W      native image W × W pixels, default 288; the ball is 240 px across
//!   --scale S     upscale, default 4
//!   --seed S      stand-in planet seed, default 7
//!   --frames F    frames in a turn, default 240 (30 fps)
//!   --load FILE   draw a planet from an .fvcube snapshot (see cube::file)
//!                 instead of the stand-in (its clouds stay as saved)
//!   --save FILE   write the stand-in planet as an .fvcube snapshot
//!   --out DIR     output directory, default target/globe

use fv_render::globe::cube::{self, Grid};
use fv_render::globe::standin::{clouds, StandIn};
use fv_render::globe::{declination, GlobeRenderer, GlobeView};
use std::io::Write;
use std::process::{Command, Stdio};
use std::time::Instant;

fn write_png(path: &str, w: u32, h: u32, px: &[u8]) {
    let f = std::fs::File::create(path).expect("create png");
    let mut e = png::Encoder::new(std::io::BufWriter::new(f), w, h);
    e.set_color(png::ColorType::Rgba);
    e.set_depth(png::BitDepth::Eight);
    e.write_header().unwrap().write_image_data(px).unwrap();
    println!("wrote {path}");
}

struct Video { child: std::process::Child, path: String }
impl Video {
    fn new(path: &str, w: u32, h: u32, fps: u32) -> Video {
        let child = Command::new("ffmpeg")
            .args(["-y", "-loglevel", "error", "-f", "rawvideo", "-pix_fmt", "rgba", "-s", &format!("{w}x{h}"), "-r", &fps.to_string(), "-i", "-",
                   "-c:v", "libx264", "-pix_fmt", "yuv420p", "-crf", "18", "-preset", "medium", path])
            .stdin(Stdio::piped()).spawn().expect("ffmpeg");
        Video { child, path: path.to_string() }
    }
    fn frame(&mut self, px: &[u8]) { self.child.stdin.as_mut().unwrap().write_all(px).expect("ffmpeg stdin") }
    fn finish(mut self) {
        drop(self.child.stdin.take());
        assert!(self.child.wait().unwrap().success(), "ffmpeg failed");
        println!("wrote {}", self.path);
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let opt = |k: &str, d: &str| -> String { args.iter().position(|a| a == k).and_then(|i| args.get(i + 1)).cloned().unwrap_or(d.to_string()) };
    let has = |k: &str| args.iter().any(|a| a == k);
    let n: u32 = opt("--n", "128").parse().unwrap();
    let size: u32 = opt("--size", "288").parse().unwrap();
    let scale: u32 = opt("--scale", "4").parse().unwrap();
    let seed: u64 = opt("--seed", "7").parse().unwrap();
    let frames: u32 = opt("--frames", "240").parse().unwrap();
    let out = opt("--out", "target/globe");
    std::fs::create_dir_all(&out).unwrap();
    let modes: Vec<&str> = ["--spin", "--faces", "--close", "--year", "--bench"].into_iter().filter(|m| has(m)).collect();
    let modes = if modes.is_empty() { vec!["--spin", "--faces"] } else { modes };

    let t0 = Instant::now();
    let gen = StandIn { seed, ..Default::default() };
    let loaded = has("--load");
    let mut planet = if loaded {
        let path = opt("--load", "");
        cube::file::read(&std::fs::read(&path).expect("read --load file")).expect("an .fvcube file").0
    } else { gen.build(n) };
    let n = planet.grid.n;
    if has("--save") {
        std::fs::write(opt("--save", ""), cube::file::write(&planet, 0.0)).expect("write --save file");
    }
    let saved_cloud = planet.cloud.clone();
    let cloud_at = |grid: &Grid, day: f64, season: f64| if loaded { saved_cloud.clone() } else { clouds(grid, seed, day, season) };
    let grid = Grid::new(n);
    {
        // Area share of each surface among land and among all.
        let mut by = std::collections::BTreeMap::new();
        let (mut land, mut all) = (0.0, 0.0);
        for i in 0..grid.cells() {
            let a = grid.solid_angle(grid.cell(i));
            all += a;
            if planet.height[i] > 0.0 { land += a; *by.entry(format!("{:?}", planet.surface[i])).or_insert(0.0) += a; }
        }
        let parts: Vec<String> = by.iter().map(|(k, v)| format!("{k} {:.0}%", 100.0 * v / land)).collect();
        println!("land {:.0}% of the sphere; of the land: {}", 100.0 * land / all, parts.join(", "));
    }
    println!("stand-in planet: {} cells (N = {n}) in {:.2} s", grid.cells(), t0.elapsed().as_secs_f64());

    let mut r = GlobeRenderer::new_headless(size, size, scale).expect("a GPU adapter (try VK_ICD_FILENAMES=/usr/share/vulkan/icd.d/lvp_icd.json)");
    r.set_planet(&planet);
    let (w, h) = r.output_size();
    let radius = size as f32 * 120.0 / 288.0;
    // The view: from 12° above the equator, the picture turned 23.4° so the
    // axis leans as Earth's does against its orbit; northern late spring.
    let base = GlobeView { lon: 10.0, lat: 12.0, roll: -23.4, radius, sun_lon: 10.0 - 60.0, sun_lat: 15.0, ..Default::default() };
    let file = |name: &str| format!("{out}/{name}");

    for m in modes {
        match m {
            "--spin" => {
                let mut v = Video::new(&file("globe_spin.mp4"), w, h, 30);
                let mut cloud_ms = 0.0;
                for k in 0..frames {
                    let turn = k as f64 / frames as f64;
                    let view = GlobeView { lon: base.lon - 360.0 * turn, sun_lon: base.sun_lon - 360.0 * turn, ..base };
                    let t = Instant::now();
                    planet.cloud = cloud_at(&grid, turn, 0.6);
                    r.set_clouds(&planet.cloud);
                    cloud_ms += t.elapsed().as_secs_f64() * 1e3;
                    let px = r.render(&view);
                    if k % (frames / 6).max(1) == 0 { write_png(&file(&format!("globe_spin_{}.png", k / (frames / 6).max(1))), w, h, &px) }
                    v.frame(&px);
                }
                v.finish();
                println!("clouds on the CPU: {:.1} ms per frame", cloud_ms / frames as f64);
            }
            "--faces" => {
                planet.cloud = cloud_at(&grid, 0.0, 0.6);
                r.set_clouds(&planet.cloud);
                let f = GlobeView { debug_faces: true, roll: 0.0, ..base };
                write_png(&file("globe_faces.png"), w, h, &r.render(&GlobeView { lon: 45.0, lat: 35.26, sun_lon: 0.0, sun_lat: 30.0, ..f }));
                for (name, lon, lat) in [("corner", 45.0, 35.26), ("equator", 0.0, 0.0), ("edge", 45.0, 0.0), ("pole", 0.0, 90.0), ("south", 20.0, -60.0)] {
                    write_png(&file(&format!("globe_faces_{name}.png")), w, h, &r.render(&GlobeView { lon, lat, sun_lon: lon - 30.0, sun_lat: lat.clamp(-23.4, 23.4), ..f }));
                    // The same view, normal: the edges should not show.
                    write_png(&file(&format!("globe_faces_{name}_normal.png")), w, h, &r.render(&GlobeView { lon, lat, sun_lon: lon - 30.0, sun_lat: lat.clamp(-23.4, 23.4), debug_faces: false, ..f }));
                }
                let mut v = Video::new(&file("globe_faces.mp4"), w, h, 30);
                for k in 0..frames {
                    let turn = k as f64 / frames as f64;
                    v.frame(&r.render(&GlobeView { lon: 45.0 - 360.0 * turn, lat: 25.0, sun_lon: 15.0 - 360.0 * turn, sun_lat: 20.0, ..f }));
                }
                v.finish();
            }
            "--close" => {
                planet.cloud = cloud_at(&grid, 0.0, 0.6);
                r.set_clouds(&planet.cloud);
                // Find a coast near a face edge to look at: the cell nearest
                // the edge point at longitude 45° with land beside sea.
                let close = GlobeView { radius: radius * 9.0, roll: 0.0, ..base };
                let (lat, lon) = coast_near(&planet, 45.0, 20.0);
                let v = GlobeView { lon, lat, sun_lon: lon - 50.0, sun_lat: 10.0, ..close };
                write_png(&file("globe_close.png"), w, h, &r.render(&v));
                write_png(&file("globe_close_grid.png"), w, h, &r.render(&GlobeView { grid_lines: true, ..v }));
                write_png(&file("globe_close_edge.png"), w, h, &r.render(&GlobeView { grid_lines: true, debug_faces: true, ..v }));
                let mid = GlobeView { radius: radius * 3.0, ..v };
                write_png(&file("globe_close_x3.png"), w, h, &r.render(&mid));
            }
            "--year" => {
                let mut v = Video::new(&file("globe_year.mp4"), w, h, 30);
                let days = 365;
                for d in 0..days {
                    let dec = declination(d as f64, 23.4);
                    let season = dec / 23.4;
                    planet.cloud = cloud_at(&grid, d as f64 * 0.25, season);
                    r.set_clouds(&planet.cloud);
                    let view = GlobeView { sun_lat: dec, ..base };
                    let px = r.render(&view);
                    if d % 91 == 0 { write_png(&file(&format!("globe_year_day{d:03}.png")), w, h, &px) }
                    v.frame(&px);
                }
                v.finish();
            }
            "--bench" => {
                let mut b = GlobeRenderer::new_headless(288, 288, 4).unwrap();
                b.set_planet(&planet);
                let view = GlobeView { radius: 128.0, ..base };
                for _ in 0..5 { b.draw_and_wait(&view) }
                let k = 40;
                let t = Instant::now();
                for i in 0..k { b.draw_and_wait(&GlobeView { lon: base.lon + i as f64, ..view }) }
                let draw = t.elapsed().as_secs_f64() * 1e3 / k as f64;
                let t = Instant::now();
                for i in 0..k { b.render(&GlobeView { lon: base.lon + i as f64, ..view }); }
                let read = t.elapsed().as_secs_f64() * 1e3 / k as f64;
                let t = Instant::now();
                for i in 0..10 { b.set_clouds(&clouds(&grid, seed, i as f64 * 0.01, 0.0)); }
                let cl = t.elapsed().as_secs_f64() * 1e3 / 10.0;
                let info = b.device().adapter_info();
                println!("adapter: {:?}", info.name);
                println!("ball 256 px across, native 288², output 1152²: draw {draw:.2} ms/frame, with readback {read:.2} ms; cloud field on the CPU (N = {n}) {cl:.1} ms");
                let _ = cube::corners();
            }
            _ => {}
        }
    }
}

/// A coastal cell near (lon, lat) in degrees: the nearest land cell with sea beside it.
fn coast_near(p: &cube::CubePlanet, lon: f64, lat: f64) -> (f64, f64) {
    let g = p.grid;
    let target = cube::from_lat_lon(lat.to_radians(), lon.to_radians());
    let mut best = (f64::MAX, (lat, lon));
    for idx in 0..g.cells() {
        if p.height[idx] <= 0.0 { continue }
        let c = g.cell(idx);
        let coast = cube::SIDES.iter().any(|s| p.height[g.index(g.neighbour(c, *s))] < 0.0);
        if !coast { continue }
        let v = g.centre(c);
        let d = 1.0 - cube::dot(v, target);
        if d < best.0 {
            let (la, lo) = cube::lat_lon(v);
            best = (d, (la.to_degrees(), lo.to_degrees()));
        }
    }
    best.1
}

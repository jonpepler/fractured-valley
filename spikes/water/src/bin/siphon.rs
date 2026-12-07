//! A siphon drains a tank over a crest higher than its water (`src/pressure.rs`).
//!
//! `cargo run --release --bin siphon` prints the tank's level each second;
//! `cargo run --release --bin siphon -- --frames DIR` also writes side-view
//! PPM frames (every 50 ms of 24 s) to DIR: solid grey, air white, water
//! blue; water in a pressurised span shaded by its pressure at the ceiling,
//! orange under suction, purple when pushing (full colour at 1 m of head).
//!
//! The scene is `tests/pressure.rs`'s: a tank 4 m long, floor 0.5 m, water
//! to 1.3 m; a primed pipe 10 cm high from its bottom up to a crest at
//! 1.5–1.6 m and down to a free outlet at 0.7–0.8 m over a pit.

use std::io::Write;
use water::layers::Layered;

const CELL: i64 = 100_000;
const NZ: usize = 22;
const PX: usize = 8; // pixels per 10 cm column
const PZ: i64 = 10_000; // µm per pixel row

fn scene() -> Layered {
    let open = |x: usize, k: usize| match x {
        0 => false, 1..=40 => k >= 5, 41 => k == 5, 42 => (5..=15).contains(&k),
        43 | 44 => k == 15, 45 => (7..=15).contains(&k), 46 => k == 7, _ => k >= 1,
    };
    let mut w = Layered::from_solid(100, 1, NZ, 100, CELL, 0, move |x, _, k| !open(x, k));
    for (x, z) in [(41, 550_000), (42, 550_000), (43, 1_550_000), (44, 1_550_000), (45, 750_000), (46, 750_000)] {
        let s = w.span_at(x, 0, z).unwrap();
        w.m[s] = w.cap(s);
    }
    for x in 1..=40 { let s = w.span_at(x, 0, 550_000).unwrap(); w.m[s] = (1_300_000 - w.spans[s].floor) * w.area() }
    w
}

fn tank(w: &Layered) -> i64 { (1..=40).map(|x| w.level(w.span_at(x, 0, 550_000).unwrap())).sum::<i64>() / 40 }

fn frame(w: &Layered, path: &str) {
    let (wd, ht) = (w.nx * PX, (NZ as i64 * CELL / PZ) as usize);
    let mut img = vec![[150u8, 150, 150]; wd * ht];
    for s in 0..w.spans.len() {
        let sp = w.spans[s];
        let x = sp.col % w.nx;
        let top = sp.ceil.min(NZ as i64 * CELL);
        let lv = w.level(s);
        let p = w.pressurised(s) && w.full(s);
        let gauge = w.head[s] - sp.ceil; // µm of head at the ceiling
        for r in 0..ht {
            let z = (ht - 1 - r) as i64 * PZ + PZ / 2;
            if z < sp.floor || z >= top { continue }
            let c = if z < lv {
                if p {
                    let f = (gauge.abs().min(1_000_000) as f64 / 1e6) as f32;
                    let to = if gauge < 0 { [240.0, 140.0, 30.0] } else { [120.0, 30.0, 160.0] };
                    let b = [40.0, 90.0, 210.0];
                    [(b[0] + (to[0] - b[0]) * f) as u8, (b[1] + (to[1] - b[1]) * f) as u8, (b[2] + (to[2] - b[2]) * f) as u8]
                } else { [40, 90, 210] }
            } else { [250, 250, 250] };
            for dx in 0..PX { img[r * wd + x * PX + dx] = c }
        }
    }
    let mut f = std::io::BufWriter::new(std::fs::File::create(path).unwrap());
    write!(f, "P6\n{wd} {ht}\n255\n").unwrap();
    for px in &img { f.write_all(px).unwrap() }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let dir = args.iter().position(|a| a == "--frames").map(|i| args[i + 1].clone());
    if let Some(d) = &dir { std::fs::create_dir_all(d).unwrap() }
    let mut w = scene();
    let total0 = w.total();
    let crest = w.span_at(43, 0, 1_550_000).unwrap();
    let (mut t, mut n) = (0i64, 0usize);
    let end = 24_000;
    while t < end {
        if let Some(d) = &dir { if t >= n as i64 * 50 { frame(&w, &format!("{d}/f{n:04}.ppm")); n += 1 } }
        let dt = w.cfl_ms().min(50).min(50 - t % 50);
        w.step(dt);
        t += dt;
        if t % 1_000 == 0 { println!("t {:>2} s: tank {:.1} mm, crest head {:.1} mm ({}), books {}", t / 1_000, tank(&w) as f64 / 1e3, w.head[crest] as f64 / 1e3, if w.pressurised(crest) { "pressurised" } else { "vented" }, if w.total() == total0 + w.added { "exact" } else { "OFF" }) }
    }
    if dir.is_some() { println!("{n} frames") }
}

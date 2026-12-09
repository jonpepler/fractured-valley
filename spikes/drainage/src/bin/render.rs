//! Renders for decision 19.6 (D6). Usage:
//!   render continent SEED OUT.png      one whole continent at partition scale (plan space, 1.64 km cells)
//!   render world SEED OUT.png          3 × 3 continent squares around it (plan space, 6.55 km cells)
//!   render coast SEED OUT.png          the 26.2 km coastal cell at 6.4 m (hillshade with water)
//!   render close SEED OUT.png          2 km around an inland river at 40 cm (with the local fill's pools)
//!   render today SEED OUT.png          the same size of today's generator (fv-core gen.rs) at 40 cm
//!   render shift SEED OUT.png          window-shift difference (red where any window differs from the tiles)
//!   render pan SEED OUT.mp4            a pan over the coastal cell at 6.4 m
//! Shading uses floats; the terrain itself is integers.
use drainage::{fill::*, gate::*, ground::*, plan::*, probe::*};
use rayon::prelude::*;
use std::sync::Arc;

fn save(path: &str, w: usize, h: usize, rgb: &[u8]) {
    let f = std::fs::File::create(path).unwrap();
    let mut e = png::Encoder::new(std::io::BufWriter::new(f), w as u32, h as u32);
    e.set_color(png::ColorType::Rgb);
    e.set_depth(png::BitDepth::Eight);
    e.write_header().unwrap().write_image_data(rgb).unwrap();
    eprintln!("wrote {path} ({w}×{h})");
}

/// Land colour by height (m).
fn land(z: f32) -> [f32; 3] {
    let stops: [(f32, [f32; 3]); 6] = [(0.0, [0.80, 0.78, 0.60]), (3.0, [0.42, 0.62, 0.32]), (60.0, [0.55, 0.66, 0.36]), (180.0, [0.72, 0.66, 0.45]), (350.0, [0.62, 0.52, 0.42]), (700.0, [0.92, 0.92, 0.92])];
    if z <= stops[0].0 { return stops[0].1 }
    for w in stops.windows(2) {
        if z <= w[1].0 { let t = (z - w[0].0) / (w[1].0 - w[0].0); return core::array::from_fn(|i| w[0].1[i] * (1.0 - t) + w[1].1[i] * t) }
    }
    stops[5].1
}

fn water(kind: u8, depth_m: f32) -> [f32; 3] {
    match kind {
        SEA => { let t = (depth_m / 60.0).min(1.0); [0.30 - 0.22 * t, 0.55 - 0.33 * t, 0.75 - 0.25 * t] }
        LAKE => [0.22, 0.45, 0.78],
        RIVER => [0.18, 0.40, 0.80],
        _ => [0.35, 0.62, 0.90], // pools
    }
}

/// Hillshade (0..1) of a height grid (m) with spacing `s` (m), light from the north-west.
fn shade(h: &[f32], w: usize, hh: usize, s: f32, exag: f32) -> Vec<f32> {
    let mut out = vec![0.0; w * hh];
    out.par_chunks_mut(w).enumerate().for_each(|(j, row)| {
        for i in 0..w {
            let at = |a: usize, b: usize| h[b * w + a];
            let (l, r) = (at(i.saturating_sub(1), j), at((i + 1).min(w - 1), j));
            let (u, d) = (at(i, j.saturating_sub(1)), at(i, (j + 1).min(hh - 1)));
            let dzdx = (r - l) * exag / (2.0 * s);
            let dzdy = (d - u) * exag / (2.0 * s);
            let n = [-dzdx, -dzdy, 1.0];
            let len = (n[0] * n[0] + n[1] * n[1] + 1.0).sqrt();
            let light = [-0.5f32, -0.5, 0.707];
            let ll = (0.5f32 + 0.5 + 0.5).sqrt();
            row[i] = ((n[0] * light[0] + n[1] * light[1] + n[2] * light[2]) / (len * ll)).clamp(0.0, 1.0);
        }
    });
    out
}

fn compose(ground_m: &[f32], surf_m: &[f32], kind: &[u8], w: usize, h: usize, s: f32, exag: f32) -> Vec<u8> {
    let sh = shade(ground_m, w, h, s, exag);
    let mut rgb = vec![0u8; w * h * 3];
    rgb.par_chunks_mut(w * 3).enumerate().for_each(|(j, row)| {
        for i in 0..w {
            let k = j * w + i;
            let wet = kind[k] != DRY && surf_m[k] > ground_m[k];
            let c = if wet { let base = water(kind[k], surf_m[k] - ground_m[k]); let l = 0.85 + 0.15 * sh[k]; base.map(|v| v * l) } else { let l = 0.35 + 0.75 * sh[k]; land(ground_m[k]).map(|v| v * l) };
            for t in 0..3 { row[i * 3 + t] = (c[t].clamp(0.0, 1.0) * 255.0) as u8 }
        }
    });
    rgb
}

fn coastal(seed: u64) -> (Arc<Plan>, Ground, i64, i64, i64, i64) {
    let plan = Arc::new(Plan::new(Config::plane(seed)));
    let (sx, sy) = first_continent(&plan);
    let (ci, cj) = coastal_cell(&plan, sx, sy);
    let g = Ground::new(plan.clone());
    (plan, g, sx, sy, ci, cj)
}

/// The coastal cell at 6.4 m: ground and surface (m), kind.
fn coast_grid(g: &Ground, ci: i64, cj: i64, n: usize) -> (Vec<f32>, Vec<f32>, Vec<u8>) {
    let (x0, y0) = unwarp(g, ci << 18, cj << 18);
    let step = (1i64 << 18) / n as i64;
    let cols: Vec<Column> = (0..n * n).into_par_iter().map(|k| g.column(x0 + (k % n) as i64 * step, y0 + (k / n) as i64 * step)).collect();
    let gm: Vec<f32> = cols.iter().map(|c| c.ground as f32 / 1000.0).collect();
    let sm: Vec<f32> = cols.iter().map(|c| if c.water == i64::MIN { c.ground as f32 / 1000.0 } else { (c.water.max(c.ground)) as f32 / 1000.0 }).collect();
    let kd: Vec<u8> = cols.iter().map(|c| c.kind).collect();
    (gm, sm, kd)
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let (mode, seed, out) = (a[1].as_str(), a[2].parse::<u64>().unwrap(), a[3].as_str());
    match mode {
        "continent" | "world" => {
            let plan = Plan::new(Config::plane(seed));
            let (sx0, sy0) = first_continent(&plan);
            let span = if mode == "world" { 3 } else { 1 };
            let (sx, sy) = if span == 3 { (sx0 - 1, sy0 - 1) } else { (sx0, sy0) };
            let s = plan.cfg.sc * span;
            let k = if span == 3 { 2usize } else { 3 };
            let per = 1i64 << (2 * k);
            let n = (s * per) as usize;
            let px = 2usize;
            let w = n * px;
            let mut cells = vec![Cell::default(); n * n];
            let mut idx = vec![(0i64, 0i64); n * n];
            for ly in 0..s { for lx in 0..s {
                let (pi, pj) = plan.partition_of(sx, sy, lx, ly);
                for b in 0..per { for a2 in 0..per {
                    let (x, y) = ((lx * per + a2) as usize, (ly * per + b) as usize);
                    cells[y * n + x] = plan.cell(k, pi * per + a2, pj * per + b);
                    idx[y * n + x] = (pi * per + a2, pj * per + b);
                }}
            }}
            let hm: Vec<f32> = cells.iter().map(|c| if c.sea { -20.0 } else { c.level as f32 / 1000.0 }).collect();
            let sh = shade(&hm, n, n, if k == 2 { 6553.6 } else { 1638.4 }, 40.0);
            let mut rgb = vec![0u8; w * w * 3];
            let put = |x: usize, y: usize, c: [f32; 3], rgb: &mut Vec<u8>| { if x < w && y < w { for t in 0..3 { rgb[(y * w + x) * 3 + t] = (c[t].clamp(0.0, 1.0) * 255.0) as u8 } } };
            for y in 0..n { for x in 0..n {
                let c = &cells[y * n + x];
                let lake = !c.sea && c.lake.map_or(false, |l| c.level < l.water);
                let col = if c.sea { water(SEA, 40.0) } else if lake { water(LAKE, 5.0) } else { land(c.level as f32 / 1000.0).map(|v| v * (0.45 + 0.65 * sh[y * n + x])) };
                for dy in 0..px { for dx in 0..px { put(x * px + dx, y * px + dy, col, &mut rgb) } }
            }}
            // Partition edges, faint.
            for y in 0..w { for x in 0..w { if x % (per as usize * px) == 0 || y % (per as usize * px) == 0 { let o = (y * w + x) * 3; for t in 0..3 { rgb[o + t] = (rgb[o + t] as f32 * 0.8) as u8 } } } }
            // Rivers: cells draining ≥ 1 000 km², a line to the downstream cell, wider with area.
            for y in 0..n { for x in 0..n {
                let c = &cells[y * n + x];
                if c.sea || c.down == NONE { continue }
                let km2 = c.acc as f64 * 0.010_485_76;
                if km2 < 1_000.0 { continue }
                let wd = if km2 > 20_000.0 { 3 } else if km2 > 5_000.0 { 2 } else { 1 };
                let (cx, cy) = ((x * px + px / 2) as i64, (y * px + px / 2) as i64);
                for t in 0..=px as i64 { let (xx, yy) = (cx + DX[c.down as usize] * t, cy + DY[c.down as usize] * t);
                    for oy in 0..wd { for ox in 0..wd { put((xx + ox - wd / 2) as usize, (yy + oy - wd / 2) as usize, [0.10, 0.25, 0.70], &mut rgb) } } }
            }}
            let _ = idx;
            save(out, w, w, &rgb);
        }
        "coast" | "pan" => {
            let (_, g, _, _, ci, cj) = coastal(seed);
            let n = 4096;
            let (gm, sm, kd) = coast_grid(&g, ci, cj, n);
            let rgb = compose(&gm, &sm, &kd, n, n, 6.4, 1.5);
            if mode == "coast" { save(out, n, n, &rgb); return }
            let (vw, vh, frames) = (1280usize, 720usize, 360usize);
            let mut ff = std::process::Command::new("ffmpeg").args(["-y", "-loglevel", "error", "-f", "rawvideo", "-pix_fmt", "rgb24", "-s", &format!("{vw}x{vh}"), "-r", "30", "-i", "-", "-c:v", "libx264", "-pix_fmt", "yuv420p", "-crf", "20", out]).stdin(std::process::Stdio::piped()).spawn().unwrap();
            let stdin = ff.stdin.as_mut().unwrap();
            use std::io::Write;
            for f in 0..frames {
                let t = f as f64 / (frames - 1) as f64;
                let ox = ((n - vw) as f64 * t) as usize;
                let oy = ((n - vh) as f64 * (0.15 + 0.7 * t)) as usize;
                let mut fr = vec![0u8; vw * vh * 3];
                for y in 0..vh { fr[y * vw * 3..(y + 1) * vw * 3].copy_from_slice(&rgb[((oy + y) * n + ox) * 3..((oy + y) * n + ox + vw) * 3]) }
                stdin.write_all(&fr).unwrap();
            }
            drop(ff.stdin.take());
            ff.wait().unwrap();
            eprintln!("wrote {out}");
        }
        "close" | "shift" => {
            let (_, g, _, _, ci, cj) = coastal(seed);
            let (rx, ry) = inland_river(&g, ci, cj);
            if mode == "shift" {
                let size = 8192;
                let (nn, d, view, diff) = window_shift(&g, rx, ry, size);
                eprintln!("window shift: {nn} samples compared, {d} differ");
                let m = (size / SAMPLE) as usize;
                let gm: Vec<f32> = view.ground.iter().map(|&v| v as f32 / 10.0).collect();
                let sh = shade(&gm, m, m, 0.4, 1.0);
                let mut rgb = vec![0u8; m * m * 3];
                for k in 0..m * m { let v = (sh[k] * 50.0) as u8; let c = if diff[k] != 0 { [255, 0, 0] } else { [v, v, v] }; rgb[k * 3..k * 3 + 3].copy_from_slice(&c) }
                save(out, m, m, &rgb);
                return;
            }
            let size = 20_480;
            let (x0, y0) = (rx - size / 2 - (rx - size / 2).rem_euclid(SAMPLE), ry - size / 2 - (ry - size / 2).rem_euclid(SAMPLE));
            let f = from_tiles(&g, x0, y0, x0 + size, y0 + size);
            let gm: Vec<f32> = f.ground.iter().map(|&v| v as f32 / 10.0).collect();
            let sm: Vec<f32> = f.surf.iter().map(|&v| v as f32 / 10.0).collect();
            let rgb = compose(&gm, &sm, &f.kind, f.nx, f.ny, 0.4, 1.5);
            save(out, f.nx, f.ny, &rgb);
        }
        "today" => {
            use fv_core::gen::{Generator, Params};
            let gen = Generator::new(seed, Params::default());
            let size = 20_480i64;
            let (x0, y0) = (5_000 - size / 2, 0i64);
            let n = (size / SAMPLE) as usize;
            // One of today's lake tiles at a time (it keeps only four).
            let lt = gen.params().lake_tile;
            let mut cols = vec![(0i64, 0i64); n * n];
            let mut groups: std::collections::BTreeMap<(i64, i64), Vec<usize>> = Default::default();
            for k in 0..n * n { let (x, y) = (x0 + (k % n) as i64 * SAMPLE + 2, y0 + (k / n) as i64 * SAMPLE + 2); groups.entry((y.div_euclid(lt), x.div_euclid(lt))).or_default().push(k) }
            for (_, ks) in groups {
                let _ = gen.lake_tile(x0 + (ks[0] % n) as i64 * SAMPLE + 2, y0 + (ks[0] / n) as i64 * SAMPLE + 2);
                let vals: Vec<(i64, i64)> = ks.par_iter().map(|&k| { let (x, y) = (x0 + (k % n) as i64 * SAMPLE + 2, y0 + (k / n) as i64 * SAMPLE + 2); (gen.height(x, y), gen.water_top(x, y)) }).collect();
                for (k, v) in ks.into_iter().zip(vals) { cols[k] = v }
            }
            let gm: Vec<f32> = cols.iter().map(|c| (c.0 + 1) as f32 / 10.0).collect();
            let sm: Vec<f32> = cols.iter().map(|c| ((c.1 + 1).max(c.0 + 1)) as f32 / 10.0).collect();
            let kd: Vec<u8> = cols.iter().map(|c| if c.1 > c.0 { LAKE } else { DRY }).collect();
            let rgb = compose(&gm, &sm, &kd, n, n, 0.4, 1.5);
            save(out, n, n, &rgb);
        }
        _ => panic!("unknown mode"),
    }
}

//! Renders for decision 19.6 (D6). Usage:
//!   render continent SEED OUT.png      one whole continent at partition scale (plan space, 1.64 km cells)
//!   render world SEED OUT.png          3 × 3 continent squares around it (plan space, 6.55 km cells)
//!   render planet SEED OUT.png         FV_WORLD=n: the whole finite world 1.5 × across (6.55 km cells)
//! With FV_WORLD=n every mode uses a finite world of n × n partitions that
//! wraps (no continent bound unless FV_BOUND=b); else an endless plane.
//!   render coast SEED OUT.png          the 26.2 km coastal cell at 6.4 m (hillshade with water)
//!   render close SEED OUT.png          2 km around an inland river at 40 cm (with the local fill's pools)
//!   render today SEED OUT.png          the same size of today's generator (fv-core gen.rs) at 40 cm
//!   render shift SEED OUT.png          window-shift difference (red where any window differs from the tiles)
//!   render pan SEED OUT.mp4            a pan over the coastal cell at 6.4 m
//! Shading uses floats; the terrain itself is integers.
use drainage::{fill::*, gate::*, ground::*, plan::*, probe::*};
use rayon::prelude::*;
use std::sync::Arc;

/// The world: an endless plane, or with FV_WORLD=n a finite world of n × n
/// partitions that wraps (decision 20), with no continent bound unless
/// FV_BOUND=b.
fn cfg(seed: u64) -> Config {
    match std::env::var("FV_WORLD").ok().and_then(|v| v.parse::<i64>().ok()) {
        Some(n) => Config::finite(seed, n, std::env::var("FV_BOUND").ok().and_then(|v| v.parse().ok())),
        None => Config::plane(seed),
    }
}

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

/// `FV_SPOT=ci,cj,rx,ry`: render at a given coastal cell and river point
/// (to compare the same spot across versions of the plan).
fn spot() -> Option<(i64, i64, i64, i64)> {
    let v: Vec<i64> = std::env::var("FV_SPOT").ok()?.split(',').map(|t| t.trim().parse().unwrap()).collect();
    Some((v[0], v[1], v[2], v[3]))
}

fn coastal(seed: u64) -> (Arc<Plan>, Ground, i64, i64, i64, i64) {
    let plan = Arc::new(Plan::new(cfg(seed)));
    let (sx, sy) = first_continent(&plan);
    let (ci, cj) = spot().map_or_else(|| coastal_cell(&plan, sx, sy), |s| (s.0, s.1));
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
        "continent" | "world" | "planet" => {
            // Plan space. Land and sea from the same smooth coast as the
            // ground; relief a cubic B-spline over the cells' levels; rivers
            // as Catmull-Rom curves through jittered cell points (the ground
            // draws its own at 102.4 m).
            let plan = Plan::new(cfg(seed));
            // (first partition, partitions across, level drawn, pixels per cell)
            let (pi0, pj0, s, k, px) = if mode == "planet" {
                // The whole finite world, 1.5 times across, so the seam shows.
                let n = plan.cfg.world.expect("planet needs FV_WORLD");
                (0, 0, n * 3 / 2, 2usize, 1usize)
            } else if plan.global() {
                // One global plan (a finite world with no bound): "world" is the
                // whole of it, "continent" 24 partitions round the probed coast.
                let n = plan.cfg.world.unwrap();
                if mode == "world" { (0, 0, n, 2usize, 1usize) } else {
                    let (ci, cj) = spot().map_or_else(|| coastal_cell(&plan, 0, 0), |s| (s.0, s.1));
                    ((ci >> 2) - 12, (cj >> 2) - 12, 24, 3usize, 1usize)
                }
            } else {
                let (sx0, sy0) = first_continent(&plan);
                let span = if mode == "world" { 3 } else { 1 };
                let (sx, sy) = if span == 3 { (sx0 - 1, sy0 - 1) } else { (sx0, sy0) };
                let s0 = plan.cfg.sc;
                (sx * s0 - plan.cfg.sc_offset, sy * s0 - plan.cfg.sc_offset, s0 * span, if span == 3 { 2usize } else { 3 }, 2usize)
            };
            let per = 1i64 << (2 * k);
            let n = (s * per) as usize;
            let w = n * px;
            let (ci0, cj0) = (pi0 * per - 2, pj0 * per - 2);
            let m = n + 4;
            let cells: Vec<Cell> = (0..m * m).into_par_iter().map(|t| plan.cell(k, ci0 + (t % m) as i64, cj0 + (t / m) as i64)).collect();
            let cell = |i: i64, j: i64| &cells[((j - cj0) * m as i64 + (i - ci0)) as usize];
            // 6.55 km sea flags for the coast (with a margin).
            let s2 = per >> (2 * (k - 2));
            let (a0, b0) = (pi0 * 16 - 8, pj0 * 16 - 8);
            let m2 = (s * 16 + 16) as usize;
            let sea2: Vec<bool> = (0..m2 * m2).into_par_iter().map(|t| plan.coast_sea(a0 + (t % m2) as i64, b0 + (t / m2) as i64)).collect();
            let _ = s2;
            let sea_at = |i: i64, j: i64| { let (a, b) = (i - a0, j - b0); if a >= 0 && b >= 0 && (a as usize) < m2 && (b as usize) < m2 { sea2[b as usize * m2 + a as usize] } else { true } };
            let cs = 1i64 << size_log(k);
            let lvl = |i: i64, j: i64| { let c = cell(i, j); if c.sea { -20_000 } else { c.level } };
            let mut hm = vec![0f32; w * w];
            let mut coast = vec![0i64; w * w];
            hm.par_chunks_mut(w).zip(coast.par_chunks_mut(w)).enumerate().for_each(|(y, (row, crow))| {
                for x in 0..w {
                    let (qx, qy) = (pi0 * (1 << 20) + (x as i64 * cs + cs / 2) / px as i64, pj0 * (1 << 20) + (y as i64 * cs + cs / 2) / px as i64);
                    // B-spline over the cells around.
                    let (u, v) = (qx - cs / 2, qy - cs / 2);
                    let (i0, j0) = (u.div_euclid(cs), v.div_euclid(cs));
                    let (fx, fy) = (((u - i0 * cs) as f64) / cs as f64, ((v - j0 * cs) as f64) / cs as f64);
                    let b = |t: f64| [(1.0 - t).powi(3) / 6.0, (3.0 * t * t * t - 6.0 * t * t + 4.0) / 6.0, (-3.0 * t * t * t + 3.0 * t * t + 3.0 * t + 1.0) / 6.0, t * t * t / 6.0];
                    let (wx, wy) = (b(fx), b(fy));
                    let mut h = 0.0;
                    for jj in 0..4 { for ii in 0..4 { h += wx[ii] * wy[jj] * lvl(i0 + ii as i64 - 1, j0 + jj as i64 - 1) as f64 } }
                    let c = coast_mm(seed, qx, qy, plan.period(), sea_at);
                    row[x] = (h / 1000.0) as f32;
                    crow[x] = c;
                }
            });
            if std::env::var("DBG").is_ok() { let a = coast.iter().filter(|&&c| c < 0).count(); let b = hm.iter().filter(|&&h| h < 0.0).count(); let both = (0..w * w).filter(|&t| coast[t] < 0 && hm[t] < 0.0).count(); eprintln!("coast<0 {a} hm<0 {b} both {both} of {}", w * w); }
            let sh = shade(&hm, w, w, cs as f32 / 10.0 / px as f32, 40.0);
            let mut rgb = vec![0u8; w * w * 3];
            for t in 0..w * w {
                let col = if coast[t] < 0 || hm[t] < 0.0 { water(SEA, 40.0) } else { land(hm[t].min(coast[t] as f32 / 1000.0)).map(|v| v * (0.45 + 0.65 * sh[t])) };
                for c in 0..3 { rgb[t * 3 + c] = (col[c].clamp(0.0, 1.0) * 255.0) as u8 }
            }
            // Lakes: cells under their lake's water.
            let put = |x: f64, y: f64, r: f64, c: [f32; 3], rgb: &mut Vec<u8>| {
                let (x0, x1, y0, y1) = ((x - r).floor() as i64, (x + r).ceil() as i64, (y - r).floor() as i64, (y + r).ceil() as i64);
                for yy in y0..=y1 { for xx in x0..=x1 {
                    if xx < 0 || yy < 0 || xx >= w as i64 || yy >= w as i64 { continue }
                    let d = ((xx as f64 + 0.5 - x).powi(2) + (yy as f64 + 0.5 - y).powi(2)).sqrt();
                    if d <= r { let o = (yy as usize * w + xx as usize) * 3; if coast[yy as usize * w + xx as usize] >= 0 { for t in 0..3 { rgb[o + t] = (c[t] * 255.0) as u8 } } }
                }}
            };
            let jit = |i: i64, j: i64| { let h = fv_core::rng::hash(seed ^ 0x6a69, k as u64, i as u64, j as u64); (((h & 0xffff) as f64 / 65535.0 - 0.5) * 0.7, (((h >> 16) & 0xffff) as f64 / 65535.0 - 0.5) * 0.7) };
            let pt = |i: i64, j: i64| { let (a, b) = jit(i, j); (((i - pi0 * per) as f64 + 0.5 + a) * px as f64, ((j - pj0 * per) as f64 + 0.5 + b) * px as f64) };
            for j in cj0 + 1..cj0 + m as i64 - 1 { for i in ci0 + 1..ci0 + m as i64 - 1 {
                let c = cell(i, j);
                if c.sea { continue }
                if let Some(l) = c.lake { if c.level < l.water { let (x, y) = pt(i, j); put(x, y, px as f64 * 0.9, water(LAKE, 5.0), &mut rgb) } }
            }}
            // Rivers draining ≥ 1 000 km² (continent) or 3 000 km² (3 × 3).
            let min_km2 = if mode == "planet" || (k == 2 && plan.global()) { 60_000.0 } else if k == 2 { 3_000.0 } else { 1_000.0 };
            // Drawn from each river cell's children one level finer (4 to a
            // pixel or more), as the ground draws them: a quadratic B-spline
            // from the midpoint with the main tributary, round the child's
            // point, to the midpoint with its downstream child.
            let k1 = k + 1;
            let jit1 = |i: i64, j: i64| { let h = fv_core::rng::hash(seed ^ 0x6a69, k1 as u64, i as u64, j as u64); (((h & 0xffff) as f64 / 65535.0 - 0.5) * 0.8, (((h >> 16) & 0xffff) as f64 / 65535.0 - 0.5) * 0.8) };
            let pt1 = |i: i64, j: i64| { let (a, b) = jit1(i, j); (((i - pi0 * per * 4) as f64 + 0.5 + a) * px as f64 / 4.0, ((j - pj0 * per * 4) as f64 + 0.5 + b) * px as f64 / 4.0) };
            let segs: Vec<(f64, f64, f64, f64, f64, f64, f64)> = ((cj0 + 2)..(cj0 + m as i64 - 2)).into_par_iter().flat_map_iter(|j| {
                let mut v = Vec::new();
                for i in ci0 + 2..ci0 + m as i64 - 2 {
                    let c = cell(i, j);
                    if c.sea || (c.acc as f64 * 0.010_485_76) < min_km2 { continue }
                    // (Children come back wrapped on a finite world: unwrap
                    // them next to their parent.)
                    let un = |v: i64, near: i64| match plan.cfg.world { Some(nw) => { let pw = nw << (2 * k1); let d = (v - near).rem_euclid(pw); if d > pw / 2 { near + d - pw } else { near + d } } None => v };
                    for &((a, b), cc) in plan.children(k, i, j).iter() {
                        let (a, b) = (un(a, i * 4), un(b, j * 4));
                        let km2 = cc.acc as f64 * 0.010_485_76;
                        if cc.sea || cc.down >= 8 || km2 < min_km2 { continue }
                        let (da, db) = (a + DX[cc.down as usize], b + DY[cc.down as usize]);
                        let dn = plan.cell(k1, da, db);
                        let mut up = None; let mut ua = 0;
                        for dd in 0..8 { let (ui, uj) = (a + DX[dd], b + DY[dd]); let u = plan.cell(k1, ui, uj); if !u.sea && u.down < 8 && u.down as usize == (dd ^ 1) && u.acc > ua { ua = u.acc; up = Some((ui, uj)) } }
                        let p1 = pt1(a, b);
                        let p2 = pt1(da, db);
                        let s0 = up.map_or(p1, |(x, y)| { let q = pt1(x, y); ((q.0 + p1.0) / 2.0, (q.1 + p1.1) / 2.0) });
                        let e = if dn.sea { p2 } else { ((p1.0 + p2.0) / 2.0, (p1.1 + p2.1) / 2.0) };
                        let r = if km2 > 20_000.0 { 1.6 } else if km2 > 5_000.0 { 1.2 } else { 0.8 } * if mode == "planet" { 0.5 } else if k == 2 { 0.8 } else { 1.0 };
                        v.push((s0.0, s0.1, p1.0, p1.1, e.0, e.1, r));
                    }
                }
                v
            }).collect();
            for &(x0, y0, x1, y1, x2, y2, r) in &segs {
                for st in 0..=12 {
                    let t = st as f64 / 12.0;
                    let q = |a: f64, b: f64, c2: f64| (1.0 - t) * (1.0 - t) * a + 2.0 * t * (1.0 - t) * b + t * t * c2;
                    put(q(x0, x1, x2), q(y0, y1, y2), r, [0.10, 0.25, 0.70], &mut rgb);
                }
            }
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
            let (rx, ry) = spot().map_or_else(|| inland_river(&g, ci, cj), |s| (s.2, s.3));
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
                // Fill the tile once (kept), before the threads read it.
                let _ = gen.lake_top(x0 + (ks[0] % n) as i64 * SAMPLE + 2, y0 + (ks[0] / n) as i64 * SAMPLE + 2);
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

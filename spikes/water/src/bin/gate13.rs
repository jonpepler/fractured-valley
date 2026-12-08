//! Work order 13: gate a shower's summary (`shower --save`) against the
//! same-area 102.4 m reference's.
//!
//! `cargo run --release --bin gate13 -- REF.txt RUN.txt [RUN.txt …] [--md]`
//!
//! Fields at a finer dx are summed onto the coarser grid (4×4 102.4 m
//! columns per 409.6 m column) before comparing. Measures, on the coarser
//! grid except onset:
//! - onset: first cloud (q_c ≥ 0.1 g/kg in any cell) and first rain on the
//!   ground, each on the run's own grid as `shower` records them. First rain
//!   anywhere is the same on either grid; first cloud on a finer grid comes
//!   earlier (a small cell saturates before its 409.6 m block's mean);
//! - rain by the end: domain mean, max, median, 90th percentile, share of
//!   columns over 1, 5 and 10 mm;
//! - rain cells: connected regions (4-neighbour) over 5 mm, per 100 km², and
//!   their mean equivalent diameter;
//! - the fractions skill score (Roberts & Lean 2008, *Mon. Wea. Rev.* 136,
//!   78–97) against the reference, for the 1 and 5 mm thresholds and for the
//!   wettest 10 % (a percentile threshold, which ignores the total's bias),
//!   in windows of 1, 3, 5, 9 and 15 columns (0.4 to 6.1 km at 409.6 m);
//! - updraft cores at the w face nearest 3 km (409.6 m: 2.94 km, 102.4 m: 3.05 km; w > 1 m/s), sampled each minute from 11:00:
//!   per 100 km² (all, and those peaking over 5 m/s) on the run's own grid;
//!   and on the comparison grid (a finer run's w averaged onto it first),
//!   with the mean diameter and each core's peak w (median, 90th
//!   percentile, max);
//! - cloud cover on the comparison grid too;
//! - cloud: the largest cover of any level (q_c ≥ 0.01 g/kg), as a mean of
//!   the hourly profiles from 12:00, and its height;
//! - cost, µs per km² per 50 ms tick.

use std::collections::BTreeMap;

struct Sum {
    name: String,
    dx: i64,
    n: usize,
    onset: (i64, i64),
    rain: BTreeMap<i64, Vec<i64>>,
    cwp: BTreeMap<i64, Vec<i64>>,
    cores: Vec<(i64, i64, i64, Vec<i64>)>,
    cores4: Vec<(i64, i64, i64, Vec<i64>)>,
    prof: BTreeMap<i64, Vec<(i64, i64, i64)>>,
    prof4: BTreeMap<i64, Vec<(i64, i64, i64)>>,
    cost: f64,
    args: String,
    /// WO14: the generator's version word and water, and the condensed total (µg, −1 if not saved).
    word: String,
    condensed: i128,
}

fn load(path: &str) -> Sum {
    let txt = std::fs::read_to_string(path).unwrap_or_else(|e| panic!("{path}: {e}"));
    let mut s = Sum { name: path.rsplit('/').next().unwrap().trim_end_matches(".txt").to_string(), dx: 0, n: 0, onset: (-1, -1), rain: BTreeMap::new(), cwp: BTreeMap::new(), cores: vec![], cores4: vec![], prof: BTreeMap::new(), prof4: BTreeMap::new(), cost: f64::NAN, args: String::new(), word: "—".into(), condensed: -1 };
    for line in txt.lines() {
        let mut it = line.split_whitespace();
        let tag = it.next().unwrap_or("");
        match tag {
            "args" => s.args = line[5..].to_string(),
            "genword" => s.word = it.collect::<Vec<_>>().join(" "),
            "processes" => s.condensed = it.next().unwrap().parse().unwrap(),
            "grid" => { let v: Vec<i64> = it.map(|x| x.parse().unwrap()).collect(); s.dx = v[0]; s.n = v[1] as usize }
            "cost" => { let v: Vec<f64> = it.map(|x| x.parse().unwrap()).collect(); s.cost = v[1] }
            _ => {
                let v: Vec<i64> = it.map(|x| x.parse().unwrap()).collect();
                if v.is_empty() { continue }
                match tag {
                    "onset" => s.onset = (v[0], v[1]),
                    "rain" => { s.rain.insert(v[0], v[1..].to_vec()); }
                    "cwp" => { s.cwp.insert(v[0], v[1..].to_vec()); }
                    "cores" => s.cores.push((v[0], v[1], v[2], v[3..].to_vec())),
                    "cores4" => s.cores4.push((v[0], v[1], v[2], v[3..].to_vec())),
                    "cloudprof4" => { s.prof4.insert(v[0], v[1..].chunks(3).map(|c| (c[0], c[1], c[2])).collect()); }
                    "cloudprof" => { s.prof.insert(v[0], v[1..].chunks(3).map(|c| (c[0], c[1], c[2])).collect()); }
                    _ => {}
                }
            }
        }
    }
    s
}

/// Sums an n² field of side dx onto blocks of f×f.
fn coarsen(v: &[i64], n: usize, f: usize) -> Vec<i64> {
    let m = n / f;
    let mut out = vec![0i64; m * m];
    for j in 0..n { for i in 0..n { out[(j / f) * m + i / f] += v[j * n + i] } }
    out
}

fn hm(t: i64) -> String { if t < 0 { "—".into() } else { format!("{:02}:{:02}", t / 3_600_000, t / 60_000 % 60) } }

/// Fraction of each window (side w, centred, clipped at the edges) over the threshold.
fn fractions(b: &[bool], n: usize, w: usize) -> Vec<f64> {
    let h = w / 2;
    (0..n * n).map(|c| {
        let (x, y) = (c % n, c / n);
        let (x0, x1, y0, y1) = (x.saturating_sub(h), (x + h).min(n - 1), y.saturating_sub(h), (y + h).min(n - 1));
        let mut k = 0; let mut t = 0;
        for yy in y0..=y1 { for xx in x0..=x1 { t += 1; if b[yy * n + xx] { k += 1 } } }
        k as f64 / t as f64
    }).collect()
}

/// Roberts & Lean's fractions skill score.
fn fss(a: &[bool], b: &[bool], n: usize, w: usize) -> f64 {
    let (fa, fb) = (fractions(a, n, w), fractions(b, n, w));
    let mse: f64 = fa.iter().zip(&fb).map(|(x, y)| (x - y) * (x - y)).sum::<f64>();
    let refm: f64 = fa.iter().zip(&fb).map(|(x, y)| x * x + y * y).sum::<f64>();
    if refm == 0.0 { f64::NAN } else { 1.0 - mse / refm }
}

/// Connected regions over the threshold: count, mean size (columns).
fn regions(b: &[bool], n: usize) -> (usize, f64) {
    let mut seen = vec![false; n * n];
    let (mut cnt, mut cells) = (0, 0);
    for s in 0..n * n {
        if !b[s] || seen[s] { continue }
        cnt += 1;
        let mut st = vec![s]; seen[s] = true;
        while let Some(c) = st.pop() {
            cells += 1;
            let (x, y) = (c % n, c / n);
            let mut nb = |j: usize| if b[j] && !seen[j] { seen[j] = true; st.push(j) };
            if x > 0 { nb(c - 1) } if x + 1 < n { nb(c + 1) } if y > 0 { nb(c - n) } if y + 1 < n { nb(c + n) }
        }
    }
    (cnt, if cnt > 0 { cells as f64 / cnt as f64 } else { 0.0 })
}

fn pct(v: &mut Vec<f64>, p: f64) -> f64 { if v.is_empty() { return f64::NAN } v.sort_by(|a, b| a.partial_cmp(b).unwrap()); v[((v.len() - 1) as f64 * p).round() as usize] }

struct Meas {
    mm: Vec<f64>,
    n: usize,
    dx_km: f64,
}

fn meas(s: &Sum, dx_to: i64, t_end: i64) -> Meas {
    let f = (dx_to / s.dx) as usize;
    let raw = s.rain.range(..t_end + 600_000).next_back().map(|(_, v)| v.clone()).unwrap_or_else(|| vec![0; s.n * s.n]);
    let v = if f > 1 { coarsen(&raw, s.n, f) } else { raw };
    let a_m2 = (dx_to as f64 / 1000.0).powi(2);
    Meas { mm: v.iter().map(|&x| x as f64 / 1e9 / a_m2).collect(), n: s.n / f, dx_km: dx_to as f64 / 1e6 }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).filter(|a| !a.starts_with("--")).collect();
    let md = std::env::args().any(|a| a == "--md");
    let r = load(&args[0]);
    let runs: Vec<Sum> = args[1..].iter().map(|p| load(p)).collect();
    let dxc = runs.iter().map(|s| s.dx).chain([r.dx]).max().unwrap();
    // Compare at the time both reached: the earliest last rain record.
    // Rain is recorded on the hour at the first step past it (seconds late,
    // by a different amount in each run), so snap to the hour and take each
    // run's record from within 10 min after it.
    let t_end = runs.iter().chain([&r]).map(|s| *s.rain.keys().next_back().unwrap_or(&0)).min().unwrap() / 3_600_000 * 3_600_000;
    let rm = meas(&r, dxc, t_end);
    let km2 = (rm.n as f64 * rm.dx_km).powi(2);
    let thr_pct = { let mut v = rm.mm.clone(); pct(&mut v, 0.9) };
    let ws = [1usize, 3, 5, 9, 15];
    println!("gate13: reference {} ({}), compared at {} on {:.1} m columns ({}², {:.0} km²)", r.name, r.args, hm(t_end), dxc as f64 / 1000.0, rm.n, km2);
    let header = "| run | cloud | rain | mean mm | max | median | p90 | ≥1 mm | ≥5 mm | ≥10 mm | 5-mm cells /100 km², diam km | FSS 1 mm (1,3,5,9,15) | FSS 5 mm | FSS top 10 % | cores /100 km² on own grid (all, w>5) | cores /100 km² on the 409.6 m grid (all, w>5) | core diam km | core w p50/p90/max m/s | max cloud cover %, at km | low cloud (< 3 km) cover %, at km | µs/km²/tick | condensed Mt | generator word |";
    if md { println!("{header}"); println!("|{}", "---|".repeat(header.matches('|').count() - 1)) }
    for s in std::iter::once(&r).chain(runs.iter()) {
        let m = meas(s, dxc, t_end);
        let n = m.n;
        let mean = m.mm.iter().sum::<f64>() / m.mm.len() as f64;
        let mut v = m.mm.clone();
        let (mx, med, p90) = (pct(&mut v, 1.0), pct(&mut v, 0.5), pct(&mut v, 0.9));
        let share = |t: f64| 100.0 * m.mm.iter().filter(|&&x| x >= t).count() as f64 / m.mm.len() as f64;
        let b5: Vec<bool> = m.mm.iter().map(|&x| x >= 5.0).collect();
        let (rc, rs) = regions(&b5, n);
        let rdiam = 2.0 * (rs * m.dx_km * m.dx_km / std::f64::consts::PI).sqrt();
        let fs = |t: f64| -> String {
            let a: Vec<bool> = rm.mm.iter().map(|&x| x >= t).collect();
            let b: Vec<bool> = m.mm.iter().map(|&x| x >= t).collect();
            ws.iter().map(|&w| format!("{:.2}", fss(&a, &b, n, w))).collect::<Vec<_>>().join(",")
        };
        // The run's own top 10 %.
        let thr_run = p90;
        let fs_pct = {
            let a: Vec<bool> = rm.mm.iter().map(|&x| x >= thr_pct).collect();
            let b: Vec<bool> = m.mm.iter().map(|&x| x >= thr_run).collect();
            ws.iter().map(|&w| format!("{:.2}", fss(&a, &b, n, w))).collect::<Vec<_>>().join(",")
        };
        // Cores: on the run's own grid, and on the comparison grid (a finer
        // run's w averaged onto 409.6 m blocks, `cores4`).
        let stats = |cores: &Vec<(i64, i64, i64, Vec<i64>)>, dx: f64| -> (f64, f64, f64, f64, f64, f64) {
            let cs: Vec<_> = cores.iter().filter(|c| c.0 < t_end + 600_000).collect();
            let (nc, ncell): (i64, i64) = cs.iter().fold((0, 0), |(a, b), c| (a + c.1, b + c.2));
            let per100 = if cs.is_empty() { f64::NAN } else { nc as f64 / cs.len() as f64 / km2 * 100.0 };
            let strong: usize = cs.iter().map(|c| c.3.iter().filter(|&&w| w > 5_000).count()).sum();
            let per100s = if cs.is_empty() { f64::NAN } else { strong as f64 / cs.len() as f64 / km2 * 100.0 };
            let cdiam = if nc > 0 { 2.0 * (ncell as f64 / nc as f64 * (dx / 1e6).powi(2) / std::f64::consts::PI).sqrt() } else { f64::NAN };
            let mut wv: Vec<f64> = cs.iter().flat_map(|c| c.3.iter().map(|&w| w as f64 / 1000.0)).collect();
            (per100, per100s, cdiam, pct(&mut wv, 0.5), pct(&mut wv, 0.9), pct(&mut wv, 1.0))
        };
        let own = stats(&s.cores, s.dx as f64);
        let (cmp, cmp_dx) = if s.dx < dxc && !s.cores4.is_empty() { (stats(&s.cores4, dxc as f64), dxc) } else { (own, s.dx) };
        let _ = cmp_dx;
        let (per100, per100s, cdiam, w50, w90, wmx) = cmp;
        // Cloud: mean over hourly profiles from 12:00 of each level's cover.
        let pr = if s.dx < dxc && !s.prof4.is_empty() { &s.prof4 } else { &s.prof };
        let profs: Vec<_> = pr.iter().filter(|(t, _)| **t >= 12 * 3_600_000 && **t < t_end + 600_000).map(|(_, p)| p).collect();
        // Largest mean cover of any level (anvils), and of any level below 3 km (cloud base).
        let best = |zmax: f64| -> (f64, f64) {
            if profs.is_empty() { return (f64::NAN, f64::NAN) }
            let nz = profs[0].len();
            (0..nz).filter(|&k| (profs[0][k].0 as f64 / 1e6) < zmax).map(|k| (profs.iter().map(|p| p[k].1 as f64).sum::<f64>() / profs.len() as f64 / 10.0, profs[0][k].0 as f64 / 1e6)).fold((0.0, 0.0), |a, b| if b.0 > a.0 { b } else { a })
        };
        let (cov, zk) = best(1e9);
        let (lcov, lz) = best(3.0);
        let row = format!("| {} | {} | {} | {:.2} | {:.1} | {:.2} | {:.2} | {:.0} % | {:.0} % | {:.0} % | {:.1}, {:.2} | {} | {} | {} | {:.1}, {:.1} | {:.1}, {:.1} | {:.2} | {:.1}/{:.1}/{:.1} | {:.0}, {:.2} | {:.0}, {:.2} | {:.3} | {} | {} |",
            s.name, hm(s.onset.0), hm(s.onset.1), mean, mx, med, p90, share(1.0), share(5.0), share(10.0), rc as f64 / km2 * 100.0, rdiam, fs(1.0), fs(5.0), fs_pct, own.0, own.1, per100, per100s, cdiam, w50, w90, wmx, cov, zk, lcov, lz, s.cost, if s.condensed < 0 { "—".to_string() } else { format!("{:.2}", s.condensed as f64 / 1e18) }, s.word);
        if md { println!("{row}") } else { println!("{}", row.replace(" | ", "  ")) }
    }
    if !md { println!("columns: {header}") }
}

//! Plan A's light (`light::engine_absorbed`) against its replay
//! (`replay::engine_absorbed_replay`): cost, and the per-cell gate for the
//! replay's thinned scatter modes.
//!
//!   FV_THREADS=1 cargo run --release -p fv-plants --example light_fast [-- --world FILE.fvck] [--doy 172] [--ticks 8] [--no-plan-a] [--modes exact,per-part,one-part]
//!
//! Scenes: an open meadow, a forest edge and a dense woodland (built from
//! engine matter, `light::scenes`), or a saved world (`--world`, e.g. a
//! `budget --cache` plot): its grass cells and leaf cells. Gate (R2): p90
//! |rel. error| per cell ≤ 10 % over cells with ≥5 % of the brightest; also
//! shown: the worst cell among those holding ≥1 % of the scene's light.

use fv_core::rad::Sky;
use fv_core::substance::*;
use fv_core::world::World;
use fv_plants::calendar;
use fv_plants::light::{self, scenes};
use fv_plants::replay::{self, Scatter};
use std::time::Instant;

fn cpu_s() -> f64 {
    let Ok(stat) = std::fs::read_to_string("/proc/self/stat") else { return 0.0 };
    let f: Vec<&str> = stat.rsplit(')').next().unwrap_or("").split_whitespace().collect();
    let t = |k: usize| f.get(k).and_then(|v| v.parse::<f64>().ok()).unwrap_or(0.0);
    (t(11) + t(12)) / 100.0
}

fn timed<T>(f: impl FnOnce() -> T) -> (T, f64, f64) {
    let (t0, c0) = (Instant::now(), cpu_s());
    let r = f();
    (r, t0.elapsed().as_secs_f64(), cpu_s() - c0)
}

fn cells_of(w: &World, sub: u8) -> Vec<[usize; 3]> {
    let mut v = Vec::new();
    for z in 0..w.nz { for y in 0..w.ny { for x in 0..w.nx { if w.get(x, y, z).substance == sub { v.push([x, y, z]) } } } }
    v
}

/// (cells gated, median, p90 over cells ≥5 % of the brightest; cells ≥1 % of
/// the total, worst of them; total's error) of `a` against reference `r`.
pub fn gate(a: &[i64], r: &[i64]) -> (usize, f64, f64, usize, f64, f64) {
    let top = r.iter().copied().max().unwrap_or(0) as f64;
    let total: f64 = r.iter().map(|&v| v as f64).sum();
    let rel = |x: i64, y: i64| ((x - y) as f64 / y as f64).abs();
    let mut e: Vec<f64> = a.iter().zip(r).filter(|(_, &y)| y > 0 && y as f64 >= top * 0.05).map(|(&x, &y)| rel(x, y)).collect();
    e.sort_by(|x, y| x.partial_cmp(y).unwrap());
    let q = |f: f64| if e.is_empty() { 0.0 } else { e[((e.len() - 1) as f64 * f) as usize] };
    let big: Vec<f64> = a.iter().zip(r).filter(|(_, &y)| y > 0 && y as f64 >= total * 0.01).map(|(&x, &y)| rel(x, y)).collect();
    let ta: f64 = a.iter().map(|&v| v as f64).sum();
    (e.len(), q(0.5), q(0.9), big.len(), big.iter().cloned().fold(0.0, f64::max), (ta - total) / total.max(1.0))
}

fn main() {
    // `FV_THREADS=1`: one thread (beams one at a time, fv-core's pool off).
    if std::env::var("FV_THREADS").is_ok_and(|v| v == "1") { fv_core::world::THREADS.store(1, std::sync::atomic::Ordering::Relaxed) }
    let a: Vec<String> = std::env::args().skip(1).collect();
    let get = |k: &str| a.iter().position(|x| x == k).and_then(|i| a.get(i + 1).cloned());
    let doy: u32 = get("--doy").and_then(|v| v.parse().ok()).unwrap_or(172);
    let ticks: u32 = get("--ticks").and_then(|v| v.parse().ok()).unwrap_or(8);
    let plan_a = !a.iter().any(|x| x == "--no-plan-a");
    let modes: Vec<Scatter> = get("--modes").unwrap_or("exact,per-part,one-part".into()).split(',').filter(|m| !m.is_empty()).map(|m| match m {
        "exact" => Scatter::Exact,
        "per-part" => Scatter::PerPart,
        "one-part" => Scatter::OnePart,
        _ => panic!("--modes takes exact, per-part and one-part, not {m}"),
    }).collect();
    let beams = calendar::beams(doy);
    let mut cases: Vec<(String, World, Vec<u8>)> = Vec::new();
    if let Some(f) = get("--world") {
        let sim = fv_core::checkpoint::import(&std::fs::read(&f).expect("a world checkpoint"));
        cases.push((f, sim.world, vec![GRASS, LEAVES]));
    } else {
        cases.push(("48x48x16 open meadow".into(), replay::scenes::meadow(48, 16), vec![GRASS]));
        cases.push(("48x48x64 forest edge".into(), replay::scenes::edge(48, 64), vec![GRASS, LEAVES]));
        cases.push(("48x48x120 dense woodland".into(), scenes::forest(48, 48, 120, 6, 9, 1000).0, vec![GRASS, LEAVES]));
    }
    println!("day {doy}: {} beams, {ticks} ticks; load {}; wall s / CPU s", beams.len(), std::fs::read_to_string("/proc/loadavg").unwrap_or_default().trim());
    for (name, w, subs) in cases {
        let sim = fv_core::sim::Sim::new(w, Sky::afternoon());
        let w = &sim.world;
        println!("== {name}: {}×{}×{} = {} cells", w.nx, w.ny, w.nz, w.cells.len());
        let ps: Vec<[usize; 3]> = subs.iter().flat_map(|&s| cells_of(w, s)).collect();
        let reference = if plan_a {
            let (r, tw, tc) = timed(|| light::engine_absorbed(&sim, &ps, &beams, ticks));
            println!("  plan A                {:>8.2} / {:>8.2}", tw, tc);
            Some((r, tc))
        } else { None };
        let mut exact = None;
        for &mode in &modes {
            let (r, tw, tc) = timed(|| replay::engine_absorbed_replay(&sim, &ps, &beams, ticks, mode));
            let x = reference.as_ref().map_or(0.0, |(_, c)| c / tc.max(1e-3));
            print!("  replay {:<14} {:>8.2} / {:>8.2}  ×{:<6.0}", format!("{mode:?}"), tw, tc, x);
            let base = reference.as_ref().map(|(v, _)| v).or(exact.as_ref());
            if let Some(base) = base {
                for &s in &subs {
                    let k: Vec<usize> = (0..ps.len()).filter(|&k| w.get(ps[k][0], ps[k][1], ps[k][2]).substance == s).collect();
                    let (av, bv): (Vec<i64>, Vec<i64>) = k.iter().map(|&k| (r[k], base[k])).unzip();
                    let g = gate(&av, &bv);
                    print!("  {}: n {} med {:.1}% p90 {:.1}% | ≥1%: {} worst {:.1}% | total {:+.2}%", if s == GRASS { "grass" } else { "leaves" }, g.0, g.1 * 100.0, g.2 * 100.0, g.3, g.4 * 100.0, g.5 * 100.0);
                }
                if mode == Scatter::Exact && reference.is_some() { print!("  same bits: {}", r == *base) }
            }
            println!();
            if mode == Scatter::Exact { exact = Some(r) }
        }
    }
}

//! Do far kept blocks carry stale daylight into the night? A generated
//! valley, filled, then a sunset: the sky moved on every view (as a real
//! sun moves sim.sky every tick or two), one view per tick, each view with
//! its default budget. Every `every` views the screen's copy (built from
//! the patches) is held against the valley drawn from scratch under the
//! sky now.
//!
//!   cargo run --release -p fv-wasm --example stale_sunset -- 50 400 1 [step]
//!   (metres, views over the sunset, views per sky change, step the sim)
use fv_core::rad::Sky;
use fv_wasm::valley::{self, light_of, OPEN_PZ};
use std::collections::HashMap;

fn sky_at(elev_deg: f64) -> Sky {
    let up = elev_deg.to_radians().sin();
    if up <= 0.02 {
        let depth = -up.asin().to_degrees();
        let tw = 3.0 * 10f64.powf(-depth / 3.0);
        let mut s = Sky::NIGHT;
        if tw >= 1.0 { s.sky_w_m2 = tw.round() as i64 } else if tw * 1e6 >= 1.0 { s.moon_uw_m2 = (tw * 1e6) as i64 }
        return s;
    }
    // From the west-south-west, travelling east-north-east and down.
    let h = elev_deg.to_radians().cos();
    let toward = [0.8 * h, 0.6 * h, -up];
    let dir = toward.map(|v| (v * 65_536.0) as i64);
    Sky { sun_w_m2: (1000.0 * up.powf(0.6)) as i64, sun_dir: dir, sky_w_m2: (60.0 * up.sqrt()) as i64, ..Sky::NIGHT }
}

fn med(mut v: Vec<f32>) -> f32 { if v.is_empty() { return f32::NAN } v.sort_by(|a, b| a.partial_cmp(b).unwrap()); v[v.len() / 2] }

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let m: u32 = a.first().map_or(50, |s| s.parse().unwrap());
    let views: usize = a.get(1).map_or(400, |s| s.parse().unwrap());
    let per: usize = a.get(2).map_or(1, |s| s.parse().unwrap());
    let step = a.get(3).is_some_and(|s| s == "step");
    let (mut sim, mut v) = valley::build(m, 7);
    sim.sky = sky_at(12.0);
    while v.unsummarised() > 0 { v.fill(&sim, 1000.0) }
    // The screen's copy: brick -> (view it last came in, its drawn blocks).
    let mut held: HashMap<u32, (usize, Vec<valley::Drawn>)> = HashMap::new();
    let mut take = |p: Option<valley::Patch>, i: usize, held: &mut HashMap<u32, (usize, Vec<valley::Drawn>)>| {
        let Some(p) = p else { return 0 };
        if p.reset { held.clear() }
        let n = p.bricks.len();
        for (b, _, ds) in p.bricks { if ds.is_empty() { held.remove(&b); } else { held.insert(b, (i, ds)); } }
        n
    };
    let (_, p) = v.view(&sim);
    take(p, 0, &mut held);
    let (fine, coarse, gone) = v.counts(&sim);
    println!("{m} m: bricks 10 cm {fine}, 40 cm resident {coarse}, not resident {gone}; {} held bricks, {} drawn; sky changes every {per} view(s); stepping the sim: {step}", held.len(), held.values().map(|h| h.1.len()).sum::<usize>());
    println!("view  elev  sky(sun,diffuse)   relit  stale%  held_med  fresh_med  held_p90  worst_held/fresh  oldest_age  dense_med");
    let total = views + 60;
    let mut sky_since = 0usize;
    let mut relit_sum = 0usize;
    for i in 1..=total {
        // 12° to −9° over `views`, then held at full night.
        let e = if i <= views { 12.0 - 21.0 * i as f64 / views as f64 } else { -9.0 };
        if (i - 1) % per == 0 { let s = sky_at(e); if s != sim.sky { sky_since = i } sim.sky = s }
        if step { sim.step() }
        let (view, p) = v.view(&sim);
        relit_sum += take(p, i, &mut held);
        let report = i % (total / 24).max(1) == 0 || i == 1 || i == total;
        if !report { continue }
        let fresh: HashMap<(u32, u16), f32> = v.reference(&sim).into_iter().map(|(b, _, d)| ((b, d.l), d.light.iter().map(|q| light_of(*q)).sum())).collect();
        let (mut hs, mut fs, mut stale, mut n, mut worst, mut oldest) = (Vec::new(), Vec::new(), 0, 0, 0.0f32, 0usize);
        for (b, (at, ds)) in &held {
            for d in ds {
                if d.faces & OPEN_PZ == 0 { continue }
                let h: f32 = d.light.iter().map(|q| light_of(*q)).sum();
                let f = *fresh.get(&(*b, d.l)).unwrap_or(&0.0);
                n += 1;
                hs.push(h); fs.push(f);
                if (h - f).abs() > 0.05 * f.max(0.01) { stale += 1; oldest = oldest.max(i - at); worst = worst.max(h / f.max(1e-3)) }
            }
        }
        let mut h_sorted = hs.clone(); h_sorted.sort_by(|a, b| a.partial_cmp(b).unwrap());
        let p90 = h_sorted.get(h_sorted.len() * 9 / 10).copied().unwrap_or(f32::NAN);
        // The 10 cm cells' own light (the simulation's), on open tops.
        let mut dense = Vec::new();
        for z in 0..view.nz.saturating_sub(1) { for y in 0..view.ny { for x in 0..view.nx {
            let c = &view.cells[(z * view.ny + y) * view.nx + x];
            let up = &view.cells[((z + 1) * view.ny + y) * view.nx + x];
            if c.kind != fv_core::view::AIR && up.kind == fv_core::view::AIR { dense.push(c.light.iter().sum::<f32>()) }
        }}}
        println!("{i:4} {e:6.1}  {:4},{:3}  {:>8}  {:5.1}  {:8.2}  {:9.3}  {:8.2}  {:9.0}  {:10}  {:9.3}   (sky last changed view {sky_since}, {relit_sum} bricks re-sent so far)",
                 sim.sky.sun_w_m2, sim.sky.sky_w_m2, relit_sum, 100.0 * stale as f32 / n.max(1) as f32, med(hs), med(fs), p90, worst, oldest, med(dense));
    }
}

//! Plan B light (design note §3.3, ruling R2), checked three ways:
//!
//! 1. the sweep's cost on a forest-sized box (one core);
//! 2. the sweep against the per-cell march ([`absorbed_j`]) on test scenes;
//! 3. the gate: plan B against the engine's own light field (fv-core
//!    radiation with the sun matched, averaged over ticks).
//!
//! `cargo run --release -p fv-plants --example light_check`

use fv_core::rad::{self, Light, Sky, SUN_K};
use fv_core::substance::*;
use fv_core::tables::tables;
use fv_core::units::Fraction;
use fv_core::world::World;
use fv_plants::calendar::{self, Beam, ONE};
use fv_plants::light::{self, scenes, Model, Optic};
use std::time::Instant;

/// Plan B's beam energy for the gate, J/m² (large, for integer resolution).
const J: i64 = 1_000_000_000;

fn cells_of(w: &World, sub: u8) -> Vec<[usize; 3]> {
    let mut v = Vec::new();
    for z in 0..w.nz { for y in 0..w.ny { for x in 0..w.nx { if w.get(x, y, z).substance == sub { v.push([x, y, z]) } } } }
    v
}

/// Median, p90 of |rel. error| and the total's error, over pairs (test, reference)
/// whose reference is at least `floor`.
fn stats(pairs: &[(f64, f64)], floor: f64) -> (usize, f64, f64, f64) {
    let mut e: Vec<f64> = pairs.iter().filter(|p| p.1 >= floor && p.1 > 0.0).map(|p| ((p.0 - p.1) / p.1).abs()).collect();
    e.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let q = |f: f64| if e.is_empty() { f64::NAN } else { e[((e.len() - 1) as f64 * f) as usize] };
    let (ta, tb): (f64, f64) = pairs.iter().fold((0.0, 0.0), |a, p| (a.0 + p.0, a.1 + p.1));
    (e.len(), q(0.5), q(0.9), (ta - tb) / tb)
}

/// The same, after summing cells in 2×2×2 blocks (takes out the engine's
/// per-column ray aliasing).
fn blocked(ps: &[[usize; 3]], a: &[f64], b: &[f64]) -> Vec<(f64, f64)> {
    let mut m = std::collections::BTreeMap::new();
    for (k, p) in ps.iter().enumerate() {
        let e = m.entry([p[0] / 2, p[1] / 2, p[2] / 2]).or_insert((0.0, 0.0));
        e.0 += a[k];
        e.1 += b[k];
    }
    m.into_values().collect()
}

fn row(label: &str, s: (usize, f64, f64, f64)) {
    println!("  {label:<44} {:>6} {:>8.1}% {:>8.1}% {:>+8.1}%", s.0, s.1 * 100.0, s.2 * 100.0, s.3 * 100.0);
}

fn header() { println!("  {:<44} {:>6} {:>9} {:>9} {:>9}", "", "cells", "median", "p90", "total") }

/// The engine's visible light absorbed per cell (µJ per tick, averaged over
/// `TICKS_J` ticks after the steady cache fills), all scattering included.
fn engine(w: &World, sky: &Sky) -> Vec<f64> {
    let mut w = w.clone();
    let n = w.cells.len();
    let mut light = Light::new(n);
    light.record_bands = true;
    let mut abs = vec![0f64; n];
    let warm = rad::STEADY_EVERY;
    for t in 0..warm + TICKS_J {
        w.tick = t;
        rad::radiate(&mut w, sky, &mut light);
        if t < warm { continue }
        for i in 0..n { abs[i] += light.absorbed[i][1] as f64 }
    }
    abs.into_iter().map(|v| v / TICKS_J as f64).collect()
}

fn main() {
    // ---- 1. Cost ----------------------------------------------------
    println!("== 1. Sweep cost (one core) ==");
    let (w, leaf_cells) = scenes::forest(48, 48, 120, 6, 9, 1000);
    for doy in [172u32, 355] {
        let beams = calendar::beams(doy);
        let t0 = Instant::now();
        let o = Optic::of(&w, Model::ENGINE);
        let t1 = Instant::now();
        let reps = 5;
        let mut f = light::sweep_optic(&o, &beams);
        for _ in 1..reps { f = light::sweep_optic(&o, &beams) }
        let t2 = Instant::now();
        let lit = f.nonzero().count();
        let leaves = cells_of(&w, LEAVES);
        let sample: Vec<_> = leaves.iter().step_by(leaves.len() / 400 + 1).copied().collect();
        let t3 = Instant::now();
        let _: i64 = sample.iter().map(|&p| light::absorbed_j(&w, p, &beams)).sum();
        let march_per_cell = t3.elapsed().as_secs_f64() / sample.len() as f64;
        println!("  48x48x120, {leaf_cells} leaf cells, day {doy}: {} beams; gather optics {:.1} ms, sweep {:.1} ms/day ({} cells lit); march {:.1} µs/cell -> {:.0} ms for the leaf cells",
            beams.len(), (t1 - t0).as_secs_f64() * 1e3, (t2 - t1).as_secs_f64() * 1e3 / reps as f64, lit, march_per_cell * 1e6, march_per_cell * leaves.len() as f64 * 1e3);
    }

    // ---- 2. Sweep against the march ---------------------------------
    println!("\n== 2. Sweep (march model) vs march, a full day's beams (day 172 and 355); |rel. error| over cells with ≥5% of the brightest ==");
    header();
    let cases: Vec<(&str, World, u8)> = vec![
        ("lone crown, full leaves: leaf cells", scenes::lone_crown(40, 48, 1000), LEAVES),
        ("lone crown, 30% leaves: leaf cells", scenes::lone_crown(40, 48, 300), LEAVES),
        ("grass under a 30% crown: grass cells", scenes::grass_under_crown(40, 48, 300), GRASS),
        ("north-facing wall: grass cells", scenes::north_wall(40, 48, 12), GRASS),
    ];
    for doy in [172u32, 355] {
        let beams = calendar::beams(doy);
        for (name, w, sub) in &cases {
            let ps = cells_of(w, *sub);
            let f = light::sweep_march(w, &beams);
            let pairs: Vec<(f64, f64)> = ps.iter().map(|&p| (f.at(p) as f64, light::absorbed_j(w, p, &beams) as f64)).collect();
            let top = pairs.iter().map(|p| p.1).fold(0.0, f64::max);
            row(&format!("day {doy}, {name}"), stats(&pairs, top * 0.05));
        }
    }

    // ---- 3. The gate: plan B against the engine ---------------------
    let bands = tables().bands[SUN_K as usize];
    let vis = (bands[1] + bands[2] + bands[3]) as f64 / Fraction::ONE.0 as f64;
    let face_m2 = (CELL_MM * CELL_MM) as f64 / 1e6;
    let tick_s = 0.05;
    let subs = fv_core::substance::table();
    println!("\n== 3. Gate (R2): plan B vs the engine's light, sun only (sky 0) ==");
    println!("  sunlight visible share {:.3}; absorptance leaves RGB mean {:.3} / sun-weighted {:.3}; grass {:.3} / {:.3}",
        vis, light::absorptance_permille(&subs[LEAVES as usize]) as f64 / 1e3, light::absorptance_sun_permille(&subs[LEAVES as usize]) as f64 / 1e3,
        light::absorptance_permille(&subs[GRASS as usize]) as f64 / 1e3, light::absorptance_sun_permille(&subs[GRASS as usize]) as f64 / 1e3);
    println!("  Reference: the engine's absorbed visible light per cell (all scattering included), averaged over {JIT} sun directions within ~1.5°");
    println!("  ({TICKS_J} ticks each) to take out its per-column ray aliasing; plan B gets the same {JIT} beams. |rel. error| over cells with ≥5% of the brightest.");
    header();
    let noon = calendar::sun_dir(172, 0);
    let suns: [(&str, [i64; 3]); 3] = [("afternoon 35°", Sky::afternoon().sun_dir.map(|v| -v)), ("June noon 63°", noon), ("December noon 16°", calendar::sun_dir(355, 0))];
    let gate_cases: Vec<(&str, World, u8)> = vec![
        ("lone crown, full leaves", scenes::lone_crown(40, 48, 1000), LEAVES),
        ("lone crown, 30% leaves", scenes::lone_crown(40, 48, 300), LEAVES),
        ("grass under a 30% crown", scenes::grass_under_crown(40, 48, 300), GRASS),
        ("north-facing wall", scenes::north_wall(40, 48, 12), GRASS),
    ];
    let layer = Model { layer: true, sun_weighted: false, recapture_mm: 0 };
    let models: [(&str, Model); 6] = [
        ("march model (= absorbed_j)", Model::MARCH),
        ("layer", layer),
        ("layer + sun-weighted", Model { sun_weighted: true, ..layer }),
        ("layer + sun-wt + recapture 250 mm", Model { sun_weighted: true, recapture_mm: 250, ..layer }),
        ("layer + sun-wt + recapture 600 mm", Model { sun_weighted: true, recapture_mm: 600, ..layer }),
        ("ENGINE (layer, sun-wt, recapture 400 mm)", Model::ENGINE),
    ];

    let mut worst = [0f64; 6];
    for (sun_name, to_sun) in suns {
        let dirs = jitter(to_sun);
        let per_face_b = J as f64 * face_m2;
        let per_face_engine = 700.0 * vis * tick_s * 1e6 * face_m2; // µJ per tick on a face facing the sun
        let beams: Vec<Beam> = dirs.iter().map(|&d| Beam { dir: d, j_per_m2: J / JIT as i64 }).collect();
        for (name, w, sub) in &gate_cases {
            let ps = cells_of(w, *sub);
            let t0 = Instant::now();
            let mut e = vec![0f64; ps.len()];
            let mut single = vec![0f64; ps.len()];
            for (k, d) in dirs.iter().enumerate() {
                let n = calendar::isqrt(d.iter().map(|v| v * v).sum());
                let sky = Sky { sun_w_m2: 700, sun_dir: d.map(|v| -v * ONE / n), sky_w_m2: 0, ..Sky::NIGHT };
                let abs = engine(w, &sky);
                for (j, p) in ps.iter().enumerate() {
                    let v = abs[w.idx(p[0], p[1], p[2])] / per_face_engine;
                    e[j] += v / JIT as f64;
                    if k == JIT / 2 { single[j] = v }
                }
            }
            let te = t0.elapsed().as_secs_f64();
            let top = e.iter().cloned().fold(0.0, f64::max);
            let pair = |a: &[f64], r: &[f64]| a.iter().zip(r).map(|(x, y)| (*x, *y)).collect::<Vec<_>>();
            println!("  -- {sun_name}, {name}: {} cells (engine {:.1} s)", ps.len(), te);
            for (k, (mname, model)) in models.iter().enumerate() {
                let f = light::sweep_optic(&Optic::of(w, *model), &beams);
                let b: Vec<f64> = ps.iter().map(|&p| f.at(p) as f64 / per_face_b).collect();
                let s = stats(&pair(&b, &e), top * 0.05);
                row(mname, s);
                worst[k] = worst[k].max(s.2);
            }
            // Geometry alone: every visible albedo 0 in the engine (nothing
            // scatters), absorptance 1 in plan B.
            let mut wb = w.clone();
            for s in wb.subs.iter_mut() { for b in 1..4 { s.optics.albedo[b] = Fraction::ZERO } }
            let mut eb = vec![0f64; ps.len()];
            for d in &dirs {
                let n = calendar::isqrt(d.iter().map(|v| v * v).sum());
                let sky = Sky { sun_w_m2: 700, sun_dir: d.map(|v| -v * ONE / n), sky_w_m2: 0, ..Sky::NIGHT };
                let abs = engine(&wb, &sky);
                for (j, p) in ps.iter().enumerate() { eb[j] += abs[wb.idx(p[0], p[1], p[2])] / per_face_engine / JIT as f64 }
            }
            for (mname, model) in [("geometry only, march model", Model::MARCH), ("geometry only, layer model", layer)] {
                let mut o = Optic::of(w, model);
                for a in o.ab.iter_mut() { if *a != 0 { *a = 1_000 } }
                let f = light::sweep_optic(&o, &beams);
                let b: Vec<f64> = ps.iter().map(|&p| f.at(p) as f64 / per_face_b).collect();
                row(mname, stats(&pair(&b, &eb), top * 0.05));
            }
            let ab_sun = light::absorptance_sun_permille(&w.subs[*sub as usize]) as f64 / 1e3;
            println!("  {:<44} engine absorbed / (black engine x sun-weighted absorptance) = {:.3}", "scattering gain", e.iter().sum::<f64>() / (eb.iter().sum::<f64>() * ab_sun));
            let f = light::sweep_optic(&Optic::of(w, Model::ENGINE), &beams);
            let b: Vec<f64> = ps.iter().map(|&p| f.at(p) as f64 / per_face_b).collect();
            row("ENGINE, 2x2x2 blocks", stats(&blocked(&ps, &b, &e), top * 0.4));
            // The same with one engine direction only (its aliasing left in).
            let f = light::sweep_optic(&Optic::of(w, Model::ENGINE), &[Beam { dir: dirs[JIT / 2], j_per_m2: J }]);
            let b: Vec<f64> = ps.iter().map(|&p| f.at(p) as f64 / per_face_b).collect();
            row("ENGINE vs one engine direction", stats(&pair(&b, &single), top * 0.05));
            row("ENGINE vs one direction, 2x2x2 blocks", stats(&blocked(&ps, &b, &single), top * 0.4));
        }
    }
    plan_a();
    println!("\n  gate: p90 |rel. error| per cell ≤ 10 % on every scene");
    for (k, (mname, _)) in models.iter().enumerate() {
        println!("  {mname:<44} worst p90 {:>5.1}% -> {}", worst[k] * 100.0, if worst[k] <= 0.10 { "PASS" } else { "FAIL" });
    }
}

/// Sun directions averaged for the reference.
const JIT: usize = 9;
/// Engine ticks per direction (after the steady cache fills).
const TICKS_J: u64 = 12;

/// `JIT` directions around `d` (towards the light): ±~1.5° in the two
/// horizontal components.
fn jitter(d: [i64; 3]) -> Vec<[i64; 3]> {
    let n = calendar::isqrt(d.iter().map(|v| v * v).sum());
    let d = d.map(|v| v * ONE / n);
    let s = ONE * 26 / 1_000;
    let mut out = Vec::new();
    for j in -1..=1i64 { for i in -1..=1i64 { out.push([d[0] + i * s, d[1] + j * s, d[2]]) } }
    out
}

/// Plan A (the ruling): the engine's radiation in a measuring mode, a full
/// day's beams; its cost per refresh, and how far the sweep is from it.
fn plan_a() {
    println!("\n== 4. Plan A: light::engine_absorbed, a full day's beams (day 172), one refresh ==");
    let beams = calendar::beams(172);
    let cases: Vec<(&str, World, u8)> = vec![
        ("40x40x48 lone crown, full leaves", scenes::lone_crown(40, 48, 1000), LEAVES),
        ("40x40x48 lone crown, 30% leaves", scenes::lone_crown(40, 48, 300), LEAVES),
        ("40x40x48 grass under a 30% crown", scenes::grass_under_crown(40, 48, 300), GRASS),
        ("40x40x48 north wall", scenes::north_wall(40, 48, 12), GRASS),
        ("48x48x120, one crown r 12", { let (mut w, _) = scenes::forest(48, 48, 120, 0, 9, 1000); scenes::trunk(&mut w, 24, 24, 3, 90); scenes::crown(&mut w, [24, 24, 96], 12, 18, 1000, 1); w }, LEAVES),
        ("48x48x120, six crowns r 9", scenes::forest(48, 48, 120, 6, 9, 1000).0, LEAVES),
    ];
    println!("  {:<36} {:>6} {:>6} {:>10} {:>10} {:>10} {:>9} {:>9} {:>9}", "", "beams", "ticks", "refresh s", "s/tick", "sweep ms", "median", "p90", "total");
    for (name, w, sub) in cases {
        let ps = cells_of(&w, sub);
        let sim = fv_core::sim::Sim::new(w.clone(), Sky::afternoon());
        for ticks in [4u32, 12] {
            let t0 = Instant::now();
            let a = light::engine_absorbed(&sim, &ps, &beams, ticks);
            let ta = t0.elapsed().as_secs_f64();
            let t1 = Instant::now();
            let f = light::sweep(&w, &beams);
            let tb = t1.elapsed().as_secs_f64();
            let b: Vec<f64> = ps.iter().map(|&p| f.at(p) as f64).collect();
            let a: Vec<f64> = a.iter().map(|&v| v as f64).collect();
            let top = a.iter().cloned().fold(0.0, f64::max);
            let s = stats(&b.iter().zip(&a).map(|(x, y)| (*x, *y)).collect::<Vec<_>>(), top * 0.05);
            let n_ticks = beams.len() as u64 * (ticks as u64 + rad::STEADY_EVERY);
            println!("  {:<36} {:>6} {:>6} {:>10.2} {:>10.4} {:>10.1} {:>8.1}% {:>8.1}% {:>+8.1}%", name, beams.len(), n_ticks, ta, ta / n_ticks as f64, tb * 1e3, s.1 * 100.0, s.2 * 100.0, s.3 * 100.0);
        }
    }
    println!("  (median/total: the sweep (ENGINE model) against plan A per cell over the day; threads: rayon default)");
}

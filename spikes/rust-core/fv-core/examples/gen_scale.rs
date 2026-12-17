//! Cost of a generated valley on two levels, as a sandbox scene would run
//! it: a box `n` × `n` bricks (0.8 m each) round a grass spot, its full
//! height span, a 4×4 grass fire held for 60 ticks, `ticks` ticks.
//! Prints build time, ms/tick and resident bricks over time, and peak RSS.
//!
//!   cargo run --release -p fv-core --example gen_scale -- 32 200
use fv_core::gen::{Edits, Generator, Params as GenParams};
use fv_core::levels::Params;
use fv_core::rad::Sky;
use fv_core::sim::{Command, Scheduled, Sim};
use fv_core::units::joules;
use fv_core::world::B;
use std::time::Instant;

fn rss_mb() -> f64 {
    std::fs::read_to_string("/proc/self/status").ok().and_then(|s| s.lines().find(|l| l.starts_with("VmHWM")).map(|l| l.split_whitespace().nth(1).unwrap().parse::<f64>().unwrap() / 1024.0)).unwrap_or(0.0)
}

fn main() {
    let a: Vec<i64> = std::env::args().skip(1).map(|s| s.parse().unwrap()).collect();
    let (n, ticks) = (a.first().copied().unwrap_or(32) as i32, a.get(1).copied().unwrap_or(200) as u64);
    let g = Generator::new(7, GenParams::default());
    let f = (0..400i64).map(|d| { let (x, y) = (g.params().valley_x + 30 + d, 160); [x, y, g.height(x, y) + 1] })
        .find(|p| { let key = [p[0].div_euclid(8) as i32, p[1].div_euclid(8) as i32, p[2].div_euclid(8) as i32]; let l = ((p[2].rem_euclid(8) * 8 + p[1].rem_euclid(8)) * 8 + p[0].rem_euclid(8)) as usize; g.brick(key).cell(l).substance == fv_core::substance::GRASS }).expect("grass");
    let t0 = Instant::now();
    let (fx, fy) = ((f[0] / 8) as i32, (f[1] / 8) as i32);
    let (x0, y0) = (fx - n / 2, fy - n / 2);
    let (mut lo, mut hi) = (i32::MAX, i32::MIN);
    for by in y0..y0 + n { for bx in x0..x0 + n { let (a, b) = g.column_span(bx, by); lo = lo.min(a); hi = hi.max(b) } }
    let corner = [x0, y0, lo];
    let size = [n as usize, n as usize, (hi - lo + 3) as usize];
    let w = g.pool(Edits::new(), corner, size, (g.params().floor_z / 8) as i32);
    let mut sim = Sim::new(w, Sky::afternoon());
    // WIND=mm/s along +x (default: the scene's own breeze).
    if let Some(v) = std::env::var("WIND").ok().and_then(|v| v.parse().ok()) { sim.flow.wind_mean = [v, 0] }
    let p = [f[0] - corner[0] as i64 * 8, f[1] - corner[1] as i64 * 8, f[2] - corner[2] as i64 * 8].map(|v| v as usize);
    let mut fine = Vec::new();
    let mut seq = 0;
    for t in 0..60 { for dy in 0..4 { for dx in 0..4 { seq += 1; sim.schedule(Scheduled { tick: t, peer: 0, seq, command: Command::Heat { x: (p[0] + dx) as u16, y: (p[1] + dy) as u16, z: p[2] as u16, energy: joules(400) } }) } } }
    // SECOND=dx,dy: a second 4×4 heat source that many cells away (on the ground there).
    if let Some(o) = std::env::var("SECOND").ok() {
        let o: Vec<i64> = o.split(',').map(|v| v.parse().unwrap()).collect();
        let (gx, gy) = (f[0] + o[0], f[1] + o[1]);
        let q = [gx - corner[0] as i64 * 8, gy - corner[1] as i64 * 8, g.height(gx, gy) + 1 - corner[2] as i64 * 8].map(|v| v as usize);
        for t in 0..60 { for dy in 0..4 { for dx in 0..4 { seq += 1; sim.schedule(Scheduled { tick: t, peer: 0, seq, command: Command::Heat { x: (q[0] + dx) as u16, y: (q[1] + dy) as u16, z: q[2] as u16, energy: joules(400) } }) } } }
        for dy in 0..4 { for dx in 0..4 { let k = [((q[0] + dx) / B) as i32, ((q[1] + dy) / B) as i32, (q[2] / B) as i32]; if !fine.contains(&k) { fine.push(k) } } }
    }
    for dy in 0..4 { for dx in 0..4 { let k = [((p[0] + dx) / B) as i32, ((p[1] + dy) / B) as i32, (p[2] / B) as i32]; if !fine.contains(&k) { fine.push(k) } } }
    let split = std::env::var("SPLIT").ok().and_then(|v| v.parse().ok()).unwrap_or(0);
    sim.enable_levels_gen(Params { split, ..Params::default() }, &fine);
    println!("box {}×{}×{} bricks ({:.0}×{:.0}×{:.0} m), built in {:.0} ms, rss {:.0} MB", size[0], size[1], size[2], size[0] as f64 * 0.8, size[1] as f64 * 0.8, size[2] as f64 * 0.8, t0.elapsed().as_secs_f64() * 1e3, rss_mb());
    let mut last = Instant::now();
    // BURN=path: the tick each cell first burned (lit or flame), by place.
    let burn_path = std::env::var("BURN").ok();
    let mut lit_at: std::collections::BTreeMap<[usize; 3], u64> = Default::default();
    for t in 1..=ticks {
        sim.step();
        if burn_path.is_some() {
            let w = &sim.world;
            for s in 0..w.bricks() {
                let (ox, oy, oz) = w.brick_origin(s);
                for l in 0..fv_core::world::BRICK_CELLS {
                    let c = &w.cells[s * fv_core::world::BRICK_CELLS + l];
                    if c.lit || c.flame.0 > 0 {
                        let (lx, ly, lz) = fv_core::world::World::local_xyz(l);
                        lit_at.entry([ox + lx, oy + ly, oz + lz]).or_insert(t);
                    }
                }
            }
        }
        if burn_path.is_some() && t % 100 == 0 {
            // Soot and heat added per 40 cm height row (coarse fields, less the background).
            let lv = sim.levels.as_ref().unwrap();
            let rows = sim.world.bz * 2;
            let (mut soot, mut heat) = (vec![0i64; rows], vec![0i64; rows]);
            for c in 0..lv.coarse.len() {
                let p = lv.cxyz(c);
                let bg = lv.untracked_fields(&sim.world, c);
                soot[p[2]] += lv.coarse[c][5] - bg[5];
                heat[p[2]] += (lv.coarse[c][fv_core::levels::ENERGY] - bg[fv_core::levels::ENERGY]).max(0);
            }
            println!("rows {t} soot {soot:?}");
            if std::env::var("TOP").is_ok() {
                // Soot in the top two coarse rows by coarse x column, and the windows (in bricks).
                let mut col = vec![0i64; sim.world.bx * 2];
                for c in 0..lv.coarse.len() { let p = lv.cxyz(c); if p[2] + 2 >= rows { col[p[0]] += lv.coarse[c][5] - lv.untracked_fields(&sim.world, c)[5] } }
                println!("top {t} {:?}", col.iter().map(|v| v / 100).collect::<Vec<_>>());
                println!("windows {t} {:?}", lv.windows);
            }
            println!("rows {t} heat {heat:?}");
        }
        if t % std::env::var("EVERY").ok().and_then(|v| v.parse().ok()).unwrap_or(20) == 0 {
            let ms = last.elapsed().as_secs_f64() * 1e3 / std::env::var("EVERY").ok().and_then(|v| v.parse::<f64>().ok()).unwrap_or(20.0);
            last = Instant::now();
            let wins = &sim.levels.as_ref().unwrap().windows;
            let vol: i64 = wins.iter().map(|b| (0..3).map(|a| (b[1][a] - b[0][a] + 1) as i64).product::<i64>()).sum();
            println!("tick {t}: {ms:.1} ms/tick, resident bricks {}, windows {} of {vol} bricks (fill {:.0} %), gaps {}/{}, impossible {:?}, rss {:.0} MB", sim.world.bricks(), wins.len(), sim.world.bricks() as f64 * 100.0 / vol.max(1) as f64, sim.energy_gap(), sim.mass_gap(), sim.first_impossible(), rss_mb());
        }
    }
    if let Some(p) = burn_path {
        let mut out = String::new();
        for (k, t) in &lit_at { out += &format!("{} {} {} {}\n", k[0], k[1], k[2], t) }
        std::fs::write(p, out).unwrap();
    }
}

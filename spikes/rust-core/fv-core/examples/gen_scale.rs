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
    let p = [f[0] - corner[0] as i64 * 8, f[1] - corner[1] as i64 * 8, f[2] - corner[2] as i64 * 8].map(|v| v as usize);
    let mut fine = Vec::new();
    let mut seq = 0;
    for t in 0..60 { for dy in 0..4 { for dx in 0..4 { seq += 1; sim.schedule(Scheduled { tick: t, peer: 0, seq, command: Command::Heat { x: (p[0] + dx) as u16, y: (p[1] + dy) as u16, z: p[2] as u16, energy: joules(400) } }) } } }
    for dy in 0..4 { for dx in 0..4 { let k = [((p[0] + dx) / B) as i32, ((p[1] + dy) / B) as i32, (p[2] / B) as i32]; if !fine.contains(&k) { fine.push(k) } } }
    sim.enable_levels_gen(Params::default(), &fine);
    println!("box {}×{}×{} bricks ({:.0}×{:.0}×{:.0} m), built in {:.0} ms, rss {:.0} MB", size[0], size[1], size[2], size[0] as f64 * 0.8, size[1] as f64 * 0.8, size[2] as f64 * 0.8, t0.elapsed().as_secs_f64() * 1e3, rss_mb());
    let mut last = Instant::now();
    for t in 1..=ticks {
        sim.step();
        if t % 20 == 0 {
            let ms = last.elapsed().as_secs_f64() * 1e3 / 20.0;
            last = Instant::now();
            println!("tick {t}: {ms:.1} ms/tick, resident bricks {}, cells {}, gaps {}/{}, rss {:.0} MB", sim.world.bricks(), sim.world.cells.len(), sim.energy_gap(), sim.mass_gap(), rss_mb());
        }
    }
}

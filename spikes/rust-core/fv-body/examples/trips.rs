//! A measurement, not a test: how often a walker trips in 100 m of generated valley on a
//! night with no moon (`fv_body::sight`). Nothing here passes or fails: no source found yet
//! says how often people do.
//!
//! cargo run --release -p fv-body --example trips

use fv_body::body::{Build, Mode, Outcome};
use fv_body::units::*;
use fv_body::{sight, Act, Bodies};
use fv_core::gen::{Edits, Generator, Params};
use fv_core::rad::Sky;
use fv_core::sim::Sim;
use fv_core::world::B;

fn main() {
    for seed in [610_563, 1_023_932, 7, 8] {
        let g = Generator::new(seed, Params { dryness: 1_000, ..Params::default() });
        let n = ((32 * 1_000_000 / CELL as usize).div_ceil(B)) as i32;
        let (cx, cy) = ((g.params().valley_x / B as i64) as i32 + n, 160 / B as i32);
        let (x0, y0) = (cx - n / 2, cy - n / 2);
        let (mut lo, mut hi) = (i32::MAX, i32::MIN);
        for by in y0..y0 + n { for bx in x0..x0 + n { let (a, b) = g.column_span(bx, by); lo = lo.min(a); hi = hi.max(b) } }
        let w = g.pool(Edits::new(), [x0, y0, lo], [n as usize, n as usize, (hi - lo + 3) as usize], (g.params().floor_z / B as i64) as i32);
        let mut sim = Sim::new(w, Sky::NIGHT);
        sim.enable_levels_gen(fv_core::levels::Params::default(), &[]);
        let (nx, ny, nz) = (sim.world.nx as i64, sim.world.ny as i64, sim.world.nz as i64);
        let mut bodies = Bodies::default();
        bodies.eyes = true;
        let id = bodies.place(nx / 2, ny / 2, nz - 2, Build::MAN, &sim.world);
        let (mut trips, mut falls, mut far, mut rises, mut was) = (0, 0, 0f64, 0, [0i64; 3]);
        let mut k = 0u64;
        for t in 0..6_000u64 {
            let b = &mut bodies.list[0];
            (b.light, b.seen.last) = (sight::STARS, sight::STARS);
            if matches!(b.mode, Mode::Stand) {
                k += 1;
                let r = fv_core::rng::hash(seed, 1, k, 0);
                let goal = [(nx / 8 + (r >> 8) as i64 % (nx * 3 / 4)) * CELL, (ny / 8 + (r >> 30) as i64 % (ny * 3 / 4)) * CELL];
                bodies.act(id, Act::WalkTo { goal, speed: mm_s(1_300) }, &mut sim);
            }
            // (The world's own physics is of no account here.)
            sim.world.tick += 1;
            for (_, o) in bodies.step(&mut sim) { match o { Outcome::Tripped { fell } => { trips += 1; falls += fell as u32 } _ => {} } }
            let p = bodies.list[0].pos;
            if t > 0 && matches!(bodies.list[0].mode, Mode::Walk { .. }) { far += (((p[0] - was[0]).pow(2) + (p[1] - was[1]).pow(2)) as f64).sqrt() / 1e6; rises += (p[2] > was[2]) as u32 }
            was = p;
        }
        println!("seed {seed}: {far:.0} m, {rises} rises, {trips} trips ({falls} falls): {:.1} in 100 m", trips as f64 * 100.0 / far);
    }
}

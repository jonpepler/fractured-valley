//! The generated valley's dead fuel, burning in a plain box of it at 10 cm
//! (no levels): a flame held on grass (500 J a tick on a 3×3 square for
//! 120 ticks, as the page's ignite tool) with the wind along +x.
//! - `lane`: 15 m along the wind and 4 m across, from 1 m behind a flame on
//!   open grass: how far and how fast the surface fire runs.
//! - `tree`: 8 m round the tree nearest the 50 m valley's middle, the flame
//!   3 m east of its trunk and the wind along −x, toward it (west of this
//!   tree the ground drops into the river's cut): does the fire climb into
//!   the crown?
//!   cargo run --release -p fv-core --features parallel --example dead_fuel_box -- lane 1000 2000 3000
//! (mode, dryness ‰, wind mm/s, ticks)
use fv_core::gen::{Edits, Generator, Params};
use fv_core::rad::Sky;
use fv_core::sim::{Command, Scheduled, Sim};
use fv_core::substance::*;
use fv_core::units::*;

const B: i64 = 8;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mode = args.first().map(String::as_str).unwrap_or("lane");
    let num = |i: usize, d: i64| args.get(i).and_then(|v| v.parse().ok()).unwrap_or(d);
    let (dryness, wind, ticks) = (num(1, 1_000), num(2, 2_000), num(3, 3_000) as u64);
    let g = Generator::new(7, Params { dryness, ..Params::default() });
    // The tree nearest the middle of the 50 m valley (as `valley::build` places the box).
    let n = (500 + B - 1) / B;
    let (cx, cy) = (g.params().valley_x / B, 160 / B);
    let (ox, oy) = ((cx - n / 2) * B, (cy - n / 2) * B);
    let mid = [ox + n * B / 2, oy + n * B / 2];
    let r = g.params().crown_radius;
    let t = *g.trees(ox, oy, ox + n * B - 1, oy + n * B - 1).iter().filter(|t| t[0] - r >= ox && t[1] - r >= oy && t[0] + r < ox + n * B && t[1] + r < oy + n * B)
        .min_by_key(|t| (t[0] - mid[0]).pow(2) + (t[1] - mid[1]).pow(2)).expect("a tree");
    let foot = t[2] - g.params().trunk_height;
    let open = |x: i64, y: i64| (g.height(x, y) - foot).abs() <= 10 && g.water_top(x, y) <= g.height(x, y) && g.trees(x - 20, y - 20, x + 20, y + 20).is_empty();
    // The flame, and the box's corner and size in bricks along x and y.
    let (flame, corner, size) = match mode {
        "tree" => ([t[0] + 31, t[1]], [(t[0] - 40).div_euclid(B), (t[1] - 40).div_euclid(B)], [10, 10]),
        _ => {
            // Open grass round the tree's side of the valley, at its level, clear 15 m downwind.
            let f = (0..400).flat_map(|i| (0..400).map(move |j| [t[0] - 200 + i, t[1] - 200 + j])).filter(|p| (p[0] + p[1]) % 7 == 0)
                .find(|p| (-10..150).step_by(5).all(|d| (-20..=20).step_by(5).all(|e| open(p[0] + d, p[1] + e)))).expect("an open lane");
            (f, [(f[0] - 10).div_euclid(B), (f[1] - 20).div_euclid(B)], [19, 5])
        }
    };
    let (mut lo, mut hi) = (i32::MAX, i32::MIN);
    for by in 0..size[1] { for bx in 0..size[0] { let (a, b) = g.column_span((corner[0] + bx) as i32, (corner[1] + by) as i32); lo = lo.min(a); hi = hi.max(b) } }
    let bricks = [size[0] as usize, size[1] as usize, (hi - lo + 1 + 5) as usize];
    let c3 = [corner[0] as i32, corner[1] as i32, lo];
    let world = g.world(&Edits::new(), c3, bricks);
    let mut sim = Sim::new(world, Sky::afternoon());
    // The wind blows from the flame toward the tree in `tree`.
    let dir = if mode == "tree" { -1.0 } else { 1.0 };
    sim.flow.wind_mean = [wind * dir as i64, 0];
    let (bx0, by0, bz0) = (corner[0] * B, corner[1] * B, lo as i64 * B);
    let (fx, fy) = ((flame[0] - bx0) as usize, (flame[1] - by0) as usize);
    let fz = (g.height(flame[0], flame[1]) + 1 - bz0) as usize;
    let fz = if sim.world.get(fx, fy, fz + 1).substance == GRASS { fz + 1 } else { fz };
    println!("{mode}: dryness {dryness} ‰ (dead fuel {:?}), wind {wind} mm/s along {}x; box {bricks:?} bricks from {c3:?}; flame at {:?} ({:?} in the box), the tree's trunk at {:?}",
        g.params().dead_fuel(), if dir < 0.0 { "−" } else { "+" }, flame, [fx, fy, fz], [t[0] - bx0, t[1] - by0, foot - bz0]);
    // Every fuel cell in the box: ground layer (grass, litter) and above it (crowns, dead branches).
    let w = &sim.world;
    let mut fuel = Vec::new();
    for y in 0..w.ny { for x in 0..w.nx {
        let gz = g.height(x as i64 + bx0, y as i64 + by0) - bz0;
        for z in 0..w.nz {
            let c = w.get(x, y, z);
            if (c.substance == GRASS || c.substance == LEAVES) && c.solid_mass().0 > 0 { fuel.push(([x, y, z], c.solid_mass().0, z as i64 > gz + 3)) }
        }
    }}
    println!("  {} fuel cells, {} above 0.3 m", fuel.len(), fuel.iter().filter(|f| f.2).count());
    let mut seq = 0;
    for k in 0..120u64 { for d in 0..9 { seq += 1; sim.schedule(Scheduled { tick: k, peer: 0, seq, command: Command::Heat { x: (fx + d % 3 - 1) as u16, y: (fy + d / 3 - 1) as u16, z: fz as u16, energy: joules(500) } }) } }
    let mut last = sim.totals();
    let mut front = Vec::new();
    let t0 = std::time::Instant::now();
    for k in 1..=ticks {
        sim.step();
        if k % 200 == 0 || k == ticks {
            let now = sim.totals();
            let kw = (last.chemical - now.chemical) as f64 / 1e6 / (200.0 * 0.05) / 1e3;
            last = now;
            let burnt: Vec<_> = fuel.iter().filter(|f| sim.world.get(f.0[0], f.0[1], f.0[2]).solid_mass().0 * 2 < f.1).collect();
            let ahead = burnt.iter().filter(|f| !f.2).map(|f| dir * (f.0[0] as f64 - fx as f64) / 10.0).fold(0.0, f64::max);
            let area = burnt.iter().filter(|f| !f.2).map(|f| [f.0[0], f.0[1]]).collect::<std::collections::BTreeSet<_>>().len();
            let high = burnt.iter().filter(|f| f.2).count();
            let top = burnt.iter().filter(|f| f.2).map(|f| f.0[2] as i64 - (foot - bz0)).max().unwrap_or(0) as f64 / 10.0;
            let secs = k as f64 * 0.05;
            front.push((secs, ahead));
            println!("  {secs:5.0} s ({:.0} ms a tick): {kw:7.1} kW; surface burnt {:.1} m², front {ahead:.1} m downwind of the flame; above 0.3 m burnt {high} cells, up to {top:.1} m over the trunk's foot; gaps {} {}; impossible {}",
                t0.elapsed().as_secs_f64() * 1e3 / k as f64, area as f64 / 100.0, sim.energy_gap(), sim.mass_gap(), sim.first_impossible().is_some());
        }
    }
    // The front's speed over its last half.
    let (a, b) = (front[front.len() / 2], front[front.len() - 1]);
    if b.0 > a.0 { println!("  front speed over the last half: {:.2} m/min ({:.1} m in {:.0} s)", (b.1 - a.1) / (b.0 - a.0) * 60.0, b.1 - a.1, b.0 - a.0) }
}

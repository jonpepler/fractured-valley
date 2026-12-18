//! Does a fire spread through the generated valley's dead fuel? The
//! valley in a season `dryness` per mille dry (1 000 the height of a dry
//! season, 0 a wet one), a flame held on open grass near the tree nearest
//! the middle (as the page's ignite tool, brush 3: 500 J a tick on a 3×3
//! square, for 120 ticks), then: how far from it the burnt ground reaches
//! (a fuel cell that has lost half its solid), how many crowns have
//! burning or burnt foliage, the fire's power, and the books.
//!   cargo run --release -p fv-wasm --example dead_fuel -- 50 1000 6000 120 2000
//! (metres, dryness, ticks, the flame's distance from the tree in cells,
//! and optionally a wind in mm/s blowing from the flame toward the tree)
use fv_core::cell::Cell;
use fv_core::gen::{Generator, Params};
use fv_core::substance::{GRASS, LEAVES, NONE};
use fv_wasm::sandbox::Sandbox;

const B: i64 = 8;

fn cell_at(s: &Sandbox, x: i32, y: i32, z: i32) -> Option<Cell> {
    let w = &s.sim().world;
    if x < 0 || y < 0 || z < 0 || x as usize >= w.nx || y as usize >= w.ny || z as usize >= w.nz { return None }
    let (x, y, z) = (x as usize, y as usize, z as usize);
    Some(match w.try_idx(x, y, z) {
        Some(i) => w.cells[i],
        None => *w.gen.as_ref()?.cells([(x / 8) as i32, (y / 8) as i32, (z / 8) as i32]).cell(((z % 8) * 8 + y % 8) * 8 + x % 8),
    })
}

fn main() {
    let a: Vec<i64> = std::env::args().skip(1).map(|v| v.parse().unwrap()).collect();
    let (m, dryness, ticks, up) = (a.first().copied().unwrap_or(50), a.get(1).copied().unwrap_or(1_000), a.get(2).copied().unwrap_or(6_000), a.get(3).copied().unwrap_or(120));
    let g = Generator::new(7, Params { dryness, ..Params::default() });
    let n = ((m * 10 + B - 1) / B).max(4) as i32;
    let (cx, cy) = ((g.params().valley_x / B) as i32, (160 / B) as i32);
    let (x0, y0) = (cx - n / 2, cy - n / 2);
    let mut lo = i32::MAX;
    for by in y0..y0 + n { for bx in x0..x0 + n { lo = lo.min(g.column_span(bx, by).0) } }
    let (ox, oy, oz) = (x0 as i64 * B, y0 as i64 * B, lo as i64 * B);
    let r = g.params().crown_radius;
    let w = n as i64 * B;
    let mut trees: Vec<[i64; 3]> = g.trees(ox, oy, ox + w - 1, oy + w - 1).into_iter()
        .map(|t| [t[0] - ox, t[1] - oy, t[2] - oz])
        .filter(|t| t[0] >= r && t[1] >= r && t[0] < w - r && t[1] < w - r).collect();
    let mid = w / 2;
    trees.sort_by_key(|t| (t[0] - mid).pow(2) + (t[1] - mid).pow(2));
    let t = trees[0];
    let mut s = Sandbox::generated_in(m as u32, 7, dryness.clamp(-1, 1_000) as i32).unwrap();
    // On open grass at the tree's level (not down in the river's cut): the
    // first such spot round a circle `up` cells from the trunk, starting
    // upwind (−x) and working round both ways.
    let grass = |s: &Sandbox, x: i32, y: i32| cell_at(s, x, y, s.ground(x, y)).is_some_and(|c| c.substance == GRASS) && cell_at(s, x, y, s.ground(x, y) + 1).is_some_and(|c| c.water.0 < 1_000_000);
    let foot = (t[2] - g.params().trunk_height) as i32;
    let (fx, fy) = (0..180).flat_map(|d| [d, -d]).map(|d: i32| {
        let a = std::f64::consts::PI + d as f64 * std::f64::consts::PI / 180.0;
        (t[0] as i32 + (up as f64 * a.cos()).round() as i32, t[1] as i32 + (up as f64 * a.sin()).round() as i32)
    }).find(|&(x, y)| (-3..=3).all(|i| (-3..=3).all(|j| grass(&s, x + i, y + j) && (s.ground(x + i, y + j) - foot).abs() <= 10))).expect("open grass round the tree");
    let fz = s.ground(fx, fy);
    if let Some(&v) = a.get(4) {
        let (dx, dy) = ((t[0] as i32 - fx) as f64, (t[1] as i32 - fy) as f64);
        let d = (dx * dx + dy * dy).sqrt();
        s.set_wind((v as f64 * dx / d).round() as i32, (v as f64 * dy / d).round() as i32);
        println!("  wind {v} mm/s from the flame toward the tree");
    }
    println!("{m} m valley, dryness {dryness} ‰ (dead fuel {:?} ‰ moisture, cured share): {} trees; flame on grass at {:?}, {:.1} m from the tree at {:?}",
        g.params().dead_fuel(), trees.len(), [fx, fy, fz], up as f64 / 10.0, t);
    // Every fuel cell within 25 m of the flame, from the ground to above the crowns.
    let reach = 250i32;
    let mut fuel: Vec<([i32; 3], i64, bool)> = Vec::new();
    for y in (fy - reach).max(0)..(fy + reach).min(w as i32) { for x in (fx - reach).max(0)..(fx + reach).min(w as i32) {
        let gz = s.ground(x, y);
        if gz < 0 { continue }
        // The ground layer (grass, litter) is the lowest fuel cell; crowns are above it.
        let base = (0..=gz).rev().find(|&z| cell_at(&s, x, y, z).is_some_and(|c| c.substance != GRASS && c.substance != LEAVES && c.substance != NONE)).unwrap_or(0);
        for z in base + 1..=gz {
            if let Some(c) = cell_at(&s, x, y, z) {
                if (c.substance == GRASS || c.substance == LEAVES) && c.solid_mass().0 > 0 { fuel.push(([x, y, z], c.solid_mass().0, z > base + 5)) }
            }
        }
    }}
    println!("  {} fuel cells within {} m ({} above 0.5 m: crowns and the dead branches below them)", fuel.len(), reach / 10, fuel.iter().filter(|f| f.2).count());
    let start = s.sim().totals();
    let mut last = start;
    let mut front = Vec::new();
    let mut k = 0;
    while k < ticks {
        // The flame's ticks one at a time, then on to the next report in one
        // step (so the phase times, with `--features phase-timing`, are its mean).
        let n = if k < 120 { for d in 0..9 { s.heat(fx + d % 3 - 1, fy + d / 3 - 1, fz, 500); } 1 } else { ((k / 200 + 1) * 200).min(ticks) - k };
        s.step(n as u32);
        k += n;
        let k = k - 1;
        if (k + 1) % 200 == 0 || k + 1 == ticks {
            let now = s.sim().totals();
            let kw = (last.chemical - now.chemical) as f64 / 1e6 / (200.0 * 0.05) / 1e3;
            last = now;
            // Only loaded bricks can have burnt (the rest are as generated).
            let w = &s.sim().world;
            let burnt: Vec<&([i32; 3], i64, bool)> = fuel.iter().filter(|f| w.try_idx(f.0[0] as usize, f.0[1] as usize, f.0[2] as usize).is_some_and(|i| w.cells[i].solid_mass().0 * 2 < f.1)).collect();
            let dist = |p: &[i32; 3]| (((p[0] - fx).pow(2) + (p[1] - fy).pow(2)) as f64).sqrt() / 10.0;
            let ground: Vec<f64> = burnt.iter().filter(|f| !f.2).map(|f| dist(&f.0)).collect();
            let far = ground.iter().cloned().fold(0.0, f64::max);
            let (ux, uy) = { let (dx, dy) = ((t[0] as i32 - fx) as f64, (t[1] as i32 - fy) as f64); let d = (dx * dx + dy * dy).sqrt(); (dx / d, dy / d) };
            let downwind = burnt.iter().filter(|f| !f.2).map(|f| ((f.0[0] - fx) as f64 * ux + (f.0[1] - fy) as f64 * uy) / 10.0).fold(0.0, f64::max);
            let crowns = burnt.iter().filter(|f| f.2).count();
            let area = burnt.iter().filter(|f| !f.2).map(|f| [f.0[0], f.0[1]]).collect::<std::collections::BTreeSet<_>>().len();
            let secs = (k + 1) as f64 * 0.05;
            {
                let sim = s.sim();
                let (ux, uy) = { let (dx, dy) = ((t[0] as i32 - fx) as f64, (t[1] as i32 - fy) as f64); let d = (dx * dx + dy * dy).sqrt(); (dx / d, dy / d) };
                let air = |x: i32, y: i32, dz: i32| { let z = s.ground(x, y) + dz; [0, 1].map(|ax| sim.flow.face_in(&sim.world, x as i64, y as i64, z as i64, ax)) };
                let (bx, by) = (fx - (10.0 * ux).round() as i32, fy - (10.0 * uy).round() as i32);
                println!("           air (mm/s x, y): over the spot at 0.1 m {:?}, 0.5 m {:?}; 1 m upwind at 0.1 m {:?}, 0.5 m {:?}; the box's sides {:?}", air(fx, fy, 1), air(fx, fy, 5), air(bx, by, 1), air(bx, by, 5), sim.flow.wind);
            }
            // What the world holds (the sandbox's counts) and this process's resident memory.
            let st = s.stats();
            let field = |k: &str| st.split(&format!("\"{k}\":")).nth(1).map(|v| v.split([',', '}']).next().unwrap_or("").trim_matches('"').to_string()).unwrap_or_default();
            let rss_mb = std::fs::read_to_string("/proc/self/statm").ok().and_then(|v| v.split_whitespace().nth(1).and_then(|p| p.parse::<u64>().ok())).map_or(0, |p| p * 4096 / 1_000_000);
            println!("           world: fine {} coarse {} cells {} active cells {}; resident memory {rss_mb} MB", field("fine"), field("coarse"), field("cells"), field("active_cells"));
            if cfg!(feature = "phase-timing") || st.contains("\"phases\":{\"") { println!("           ms a tick by phase: {}", st.split("\"phases\":").nth(1).unwrap_or("").trim_end_matches('}')) }
            front.push((secs, far));
            println!("  {secs:6.0} s: {kw:7.1} kW; ground burnt {} cells ({:.1} m²), reaching {far:.1} m ({downwind:.1} m toward the tree); crown cells burnt {crowns}; gaps {} {}; impossible {:?}",
                ground.len(), area as f64 / 100.0, s.sim().energy_gap(), s.sim().mass_gap(), s.sim().first_impossible().is_some());
            if rss_mb > 12_000 { println!("  stopped: over 12 GB resident"); break }
        }
    }
    // Spread rate: the front's advance over its last half, m/min.
    let (a, b) = (front[front.len() / 2], front[front.len() - 1]);
    if b.0 > a.0 { println!("  spread over the last half: {:.2} m/min ({:.1} m in {:.0} s)", (b.1 - a.1) / (b.0 - a.0) * 60.0, b.1 - a.1, b.0 - a.0) }
}

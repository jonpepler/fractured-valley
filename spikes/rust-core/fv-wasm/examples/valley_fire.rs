//! Where a fire takes in the generated valley: the trees in the box, then a
//! flame held (as the page's ignite tool, brush 3: 500 J a tick on a 3×3
//! square) on grass, on a crown's top, on a crown's side and at a trunk's
//! foot, and how much burns (the drop in solid mass and chemical energy).
//!   cargo run --release -p fv-wasm --example valley_fire -- 50 120 400
use fv_core::gen::{Generator, Params};
use fv_wasm::sandbox::Sandbox;

const B: i64 = 8;

fn main() {
    let a: Vec<i64> = std::env::args().skip(1).map(|v| v.parse().unwrap()).collect();
    let (m, hold, ticks) = (a.first().copied().unwrap_or(50), a.get(1).copied().unwrap_or(120), a.get(2).copied().unwrap_or(400));
    let only = a.get(3).copied();
    // The box's corner in the generator's cells, as valley::build places it.
    let g = Generator::new(7, Params::default());
    let n = ((m * 10 + B - 1) / B).max(4) as i32;
    let (cx, cy) = ((g.params().valley_x / B) as i32, (160 / B) as i32);
    let (x0, y0) = (cx - n / 2, cy - n / 2);
    let mut lo = i32::MAX;
    for by in y0..y0 + n { for bx in x0..x0 + n { lo = lo.min(g.column_span(bx, by).0) } }
    let (ox, oy, oz) = (x0 as i64 * B, y0 as i64 * B, lo as i64 * B);
    let r = g.params().crown_radius;
    let th = g.params().trunk_height;
    let w = n as i64 * B;
    let mut trees: Vec<[i64; 3]> = g.trees(ox, oy, ox + w - 1, oy + w - 1).into_iter()
        .map(|t| [t[0] - ox, t[1] - oy, t[2] - oz])
        .filter(|t| t[0] >= r && t[1] >= r && t[0] < w - r && t[1] < w - r).collect();
    let mid = w / 2;
    trees.sort_by_key(|t| (t[0] - mid).pow(2) + (t[1] - mid).pow(2));
    println!("{m} m box: {w}×{w} cells, {} whole trees inside; nearest the middle (trunk corner x, y; crown centre z):", trees.len());
    for t in trees.iter().take(8) { println!("  {:?}  ({:.1} m, {:.1} m from the middle)", t, (t[0] - mid) as f64 / 10.0, (t[1] - mid) as f64 / 10.0) }
    let t = trees[0];
    let (tx, ty) = (t[0] as i32, t[1] as i32);
    let foot = (t[2] - th) as i32;
    let scenes: Vec<(&str, [i32; 3])> = vec![
        ("grass, 6 m from the tree", { let (x, y) = (tx + 60, ty); [x, y, -1] }),
        ("crown top", [tx, ty, -1]),
        ("crown side (its middle height)", [tx - r as i32, ty, t[2] as i32]),
        ("trunk foot", [tx - 1, ty, foot + 1]),
        ("a dry pile (log-cabin crib on kindling) by the trunk", [tx - 11, ty + 1, foot + 1]),
    ];
    if only == Some(99) {
        // Ground under candidate crib spots west of the tree (the bed goes
        // one cell above the highest ground under it).
        let s = Sandbox::generated(m as u32, 7).unwrap();
        for (ox, oy) in [(-11, 1), (28, 1), (32, 1), (1, 28), (1, 32), (1, -28), (1, -32), (24, 24), (24, -24)] {
            let (cx, cy) = (tx + ox, ty + oy);
            let hi = (-8..8).flat_map(|j| (-8..8).map(move |i| (i, j))).map(|(i, j)| s.ground(cx + i, cy + j)).max().unwrap();
            let lo = (-8..8).flat_map(|j| (-8..8).map(move |i| (i, j))).map(|(i, j)| s.ground(cx + i, cy + j)).min().unwrap();
            println!("  crib at ({ox}, {oy}) from the trunk: [{cx}, {cy}], ground under it {lo}…{hi}");
        }
    }
    for (i, (name, at)) in scenes.into_iter().enumerate() {
        if only.is_some_and(|o| o != i as i64) { continue }
        let mut s = Sandbox::generated(m as u32, 7).unwrap();
        let pile = name.starts_with("a dry pile");
        if pile {
            // A log-cabin crib 1.6 m square, as the place tool puts things
            // (bonded, dry): a kindling bed (every other cell), then six
            // layers of 20 cm logs 20 cm apart, crossing.
            let (px, py, pz) = (at[0], at[1], at[2]);
            let kd = fv_core::substance::KINDLING;
            let wd = fv_core::substance::WOOD;
            for j in -4..4 { for i in -4..4 { if (i + j) % 2 == 0 { s.put_box(px + i, py + j, pz, px + i, py + j, pz, "solid", kd, true, 0, 15.0).unwrap(); } } }
            for l in 1..=6 {
                for k in [-8, -4, 0, 4] {
                    if l % 2 == 1 { s.put_box(px - 8, py + k, pz + l, px + 7, py + k + 1, pz + l, "solid", wd, true, 0, 15.0).unwrap(); }
                    else { s.put_box(px + k, py - 8, pz + l, px + k + 1, py + 7, pz + l, "solid", wd, true, 0, 15.0).unwrap(); }
                }
            }
            s.step(1);
        }
        let at = if pile { [at[0], at[1], at[2]] } else { at };
        let z = if at[2] < 0 { s.ground(at[0], at[1]) } else { at[2] };
        // The crib: the torch moves round its kindling bed, 50 ticks a spot.
        let spots: Vec<[i32; 2]> = if pile { vec![[-2, -2], [2, 2], [-2, 2], [2, -2]] } else { vec![[0, 0]] };
        s.step(2);
        let mut t0 = s.sim().totals();
        let t_start = t0;
        let mut line = String::new();
        for k in 0..ticks {
            let sp = spots[(k as usize / 50) % spots.len()];
            if k < hold { for d in 0..9 { s.heat(at[0] + sp[0] + d % 3 - 1, at[1] + sp[1] + d / 3 - 1, z, 500); } }
            s.step(1);
            if (k + 1) % 50 == 0 {
                let t1 = s.sim().totals();
                // 50 ticks of 50 ms: 2.5 s.
                line += &format!(" t{}: {:.0} kW;", k + 1, (t0.chemical - t1.chemical) as f64 / 1e6 / 2.5 / 1e3);
                t0 = t1;
            }
        }
        let t1 = s.sim().totals();
        line += &format!(" in all {:.2} kg, {:.1} MJ;", (t_start.solid_mass - t1.solid_mass) as f64 / 1e9, (t_start.chemical - t1.chemical) as f64 / 1e12);
        if pile {
            // Where the heat is: gas and solids round the crib by
            // temperature, and how high the hot gas reaches.
            let w = &s.sim().world;
            let (mut gas, mut solid) = ([0usize; 4], [0usize; 4]);
            let (mut top_hot, mut tmax) = (0i32, f64::MIN);
            for dz in -2..60 { for dy in -14..=14 { for dx in -14..=14 {
                let (x, y, zz) = (at[0] + dx, at[1] + dy, z + dz);
                if x < 0 || y < 0 || zz < 0 { continue }
                let Some(i) = w.try_idx(x as usize, y as usize, zz as usize) else { continue };
                let c = &w.cells[i];
                let t = c.temperature(&w.subs).celsius_f64();
                tmax = tmax.max(t);
                let bin = if t > 1000.0 { 3 } else if t > 600.0 { 2 } else if t > 300.0 { 1 } else { 0 };
                if c.substance == fv_core::substance::NONE { gas[bin] += 1; if t > 300.0 { top_hot = top_hot.max(dz) } } else { solid[bin] += 1 }
            }}}
            measure_glow(&mut s, at, z);
            println!("  round the crib: gas cells ≤300/300–600/600–1000/>1000 °C {gas:?}, solid {solid:?}; hottest {tmax:.0} °C; gas over 300 °C reaches {:.1} m above the bed", top_hot as f64 / 10.0);
        }
        let st = s.stats();
        let gaps = st.split("\"first_impossible\"").next().unwrap_or("").rsplit("\"energy_gap\"").next().unwrap_or("").to_string();
        println!("{name} at {:?}, held {hold} ticks: chemical energy released, per 2.5 s:{line}  gaps{gaps}", [at[0], at[1], z]);
    }
}

/// The crib's glow against the light on the land round it, as the
/// renderer gets them: W/m² of exitance (gas: over the cube's shown area;
/// solids: over their open faces) against a high percentile of the lit
/// surfaces (the exposure's key).
fn measure_glow(s: &mut Sandbox, at: [i32; 3], _z: i32) {
    use fv_core::view::{AIR, SOLID};
    s.set_focus(at[0], at[1]);
    s.set_detail(1);
    while s.unsummarised() > 0 { s.fill(1000.0) }
    let Some(v) = s.valley_view() else { return };
    let (nx, ny, nz) = (v.nx, v.ny, v.nz);
    let mut lit: Vec<f32> = Vec::new();
    let (mut gas, mut solid): (Vec<([f32; 3], f32, f32)>, Vec<([f32; 3], f32, f32)>) = (Vec::new(), Vec::new());
    for zz in 0..nz { for y in 0..ny { for x in 0..nx {
        let c = &v.cells[(zz * ny + y) * nx + x];
        let g: f32 = c.glow.iter().sum();
        if c.kind == AIR {
            if g > 0.005 { gas.push((c.glow.map(|w| w / (4.0 * 0.0173)), g / (4.0 * 0.0173), c.temp_c)) }
            continue;
        }
        let open_top = zz + 1 >= nz || v.cells[((zz + 1) * ny + y) * nx + x].kind != SOLID;
        let l: f32 = c.light.iter().sum();
        if g > 0.0 && c.kind == SOLID { solid.push((c.glow.map(|w| w / 0.02), g / 0.02, c.temp_c)) }
        else if open_top && l > 0.0 { lit.push(l) }
    }}}
    let visible: f32 = v.cells.iter().map(|c| c.glow.iter().sum::<f32>()).sum();
    println!("  visible light given off in the view: {visible:.1} W");
    lit.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let key = lit.get(lit.len() * 3 / 4).copied().unwrap_or(0.0);
    println!("  view at {:?}: {} lit tops, key (75th pct) {:.1} W/m², median {:.1}", v.at, lit.len(), key, lit.get(lit.len() / 2).copied().unwrap_or(0.0));
    for (name, mut list) in [("flame gas", gas), ("glowing solid", solid)] {
        list.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap());
        let n = list.len();
        if n == 0 { println!("  {name}: none"); continue }
        let pct = |q: usize| list[(n * q / 100).min(n - 1)].1;
        let tot: [f32; 3] = list.iter().fold([0.0; 3], |a, c| [a[0] + c.0[0], a[1] + c.0[1], a[2] + c.0[2]]);
        let sum: f32 = tot.iter().sum();
        println!("  {name}: {n} cells, exitance max {:.2} / p10 {:.2} / p50 {:.3} W/m² (×key: {:.3} / {:.3} / {:.4}); band split r:g:b {:.3}:{:.3}:{:.3}; hottest {:.0} °C",
            list[0].1, pct(10), pct(50), list[0].1 / key, pct(10) / key, pct(50) / key, tot[0] / sum, tot[1] / sum, tot[2] / sum, list.iter().map(|c| c.2).fold(f32::MIN, f32::max));
    }
}

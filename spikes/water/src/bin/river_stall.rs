//! Work order 12, item 2: where the generator's river ponds on a coarse grid.
//! `river_stall [S]`: the plain grid of S×S 40 cm samples per column (default
//! 64, 25.6 m) with the generator's water at rest (seed 1), every edge open,
//! 5 minutes; then the deepest columns, with each face's lowest sill against
//! the column's level and its neighbour's.
use water::terrain::{generator, sample};
use water::{Grid, Open};
fn main() {
    let s: usize = std::env::args().nth(1).map(|v| v.parse().unwrap()).unwrap_or(64);
    let n = 2_560;
    let gen = generator(1);
    let lat = sample(&gen, 0, 0, n, 4);
    let c = n / s;
    // `river_stall S graded`: graded stage curves (work order 12).
    let graded = std::env::args().any(|a| a == "graded");
    let first = if std::env::args().any(|a| a == "graded16") { 16 } else { 1 };
    // `strips32` / `strips64`: equal strips, more of them.
    let k = if std::env::args().any(|a| a == "strips64") { 64 } else if std::env::args().any(|a| a == "strips32") { 32 } else { 16 };
    let graded = graded || first > 1;
    // `adaptive100`: 32 strips only where the low ground needs them, 10 cm tolerance (work order 15).
    let adaptive = std::env::args().find_map(|a| a.strip_prefix("adaptive").and_then(|v| v.parse::<i64>().ok()));
    let mut g = if let Some(t) = adaptive { Grid::from_samples_adaptive(c, c, s, &lat.ground, 400 * s as i64, 16, t * 1_000) } else if graded { Grid::from_samples_graded_from(c, c, s, &lat.ground, 400 * s as i64, 16, 16, first) } else { Grid::from_samples(c, c, s, &lat.ground, 400 * s as i64, k, 16) };
    g.open = Open { x0: true, x1: true, y0: true, y1: true };
    for j in 0..c { for i in 0..c { let mut m = 0; for yy in 0..s { for xx in 0..s { m += lat.water[(j * s + yy) * n + i * s + xx] * 160_000 } } g.m[j * c + i] = m } }
    for m in 0..5 { let o = g.books.outflow; g.advance(60_000, 0); println!("minute {}: outflow {:.0} m³", m + 1, (g.books.outflow - o) as f64 / 1e12) }
    // The river's profile: per row, the column the river is in (the generator's
    // river_x at the row's middle), its level, its lowest strip, and the
    // lowest sills of its faces toward the next row, as levels in m.
    println!("| row | column | level | lowest strip | +y face: lowest / 4th / 8th strip | next row's level | reference: the river's top here |");
    println!("|---|---|---|---|---|---|---|");
    for j in 0..c {
        let ym = (j * s * 4 + s * 2) as i64;
        let i = ((gen.river_x(ym) / 4) as usize / s).min(c - 1);
        let k = j * c + i;
        let f = &g.fy[(j + 1) * c + i];
        let nx = if j + 1 < c { format!("{:.2}", g.stage(k + c) as f64 / 1e6) } else { "edge".into() };
        println!("| {j} | {i} | {:.2} | {:.2} | {:.2} / {:.2} / {:.2} | {} | {:.2} |", g.stage(k) as f64 / 1e6, g.cells[k].z[0] as f64 / 1e6, f.z[0] as f64 / 1e6, f.z[3] as f64 / 1e6, f.z[7] as f64 / 1e6, nx, (gen.river_surface(ym) + 1) as f64 * 0.1);
    }
    if s == 64 {
        corner(&lat.ground, n, s, 17, 33);
        for (i, j) in [(17usize, 33usize), (17, 34), (18, 33), (18, 34)] {
            let k = j * c + i;
            let mut sm: Vec<i64> = (0..s * s).map(|q| lat.ground[(j * s + q / s) * n + i * s + q % s]).collect();
            sm.sort();
            println!("column ({i},{j}): strips {:?} m; its lowest samples {:?} m; level {:.2}", g.cells[k].z.iter().take(4).map(|z| *z as f64 / 1e6).collect::<Vec<_>>(), [0, 64, 128, 255].iter().map(|&q| sm[q] as f64 / 1e6).collect::<Vec<_>>(), g.stage(k) as f64 / 1e6);
        }
    }
    let mut v: Vec<usize> = (0..c * c).filter(|&k| g.m[k] > 0).collect();
    v.sort_by_key(|&k| -(g.stage(k) - g.cells[k].z[0]));
    for &k in v.iter().take(8) {
        let (i, j) = (k % c, k / c);
        let e = g.stage(k);
        let f = |cv: &water::Curve| cv.z[0];
        let nb = |di: i64, dj: i64| -> String { let (a, b) = (i as i64 + di, j as i64 + dj); if a < 0 || b < 0 || a >= c as i64 || b >= c as i64 { "edge".into() } else { format!("{:.2}", (g.stage(b as usize * c + a as usize) - e) as f64 / 1e6) } };
        println!("column ({i},{j}): depth {:.2} m over its lowest strip; lowest sill above its level: −x {:.2} +x {:.2} −y {:.2} +y {:.2} m; neighbour level − its: −x {} +x {} −y {} +y {}",
            (e - g.cells[k].z[0]) as f64 / 1e6,
            (f(&g.fx[j * (c + 1) + i]) - e) as f64 / 1e6, (f(&g.fx[j * (c + 1) + i + 1]) - e) as f64 / 1e6,
            (f(&g.fy[j * c + i]) - e) as f64 / 1e6, (f(&g.fy[(j + 1) * c + i]) - e) as f64 / 1e6,
            nb(-1, 0), nb(1, 0), nb(0, -1), nb(0, 1));
    }
}

/// The lowest raw samples either side of a face (its sill at each sample row
/// is the higher of the two), for the faces around column (i, j)'s +x+y corner.
#[allow(dead_code)]
pub fn corner(ground: &[i64], n: usize, s: usize, i: usize, j: usize) {
    let at = |x: usize, y: usize| ground[y * n + x];
    let show = |name: &str, v: Vec<i64>| { let mut w = v.clone(); w.sort(); println!("{name}: lowest sills {:?} m; along the face (every 4th) {:?}", w.iter().take(6).map(|z| *z as f64 / 1e6).collect::<Vec<_>>(), v.iter().step_by(4).map(|z| (*z as f64 / 1e5).round() / 10.0).collect::<Vec<_>>()) };
    // +x face of (i, j+1): between columns i and i+1 in row j+1.
    let xf = |jj: usize| (0..s).map(|r| { let y = jj * s + r; at((i + 1) * s - 1, y).max(at((i + 1) * s, y)) }).collect::<Vec<_>>();
    let yf = |ii: usize| (0..s).map(|r| { let x = ii * s + r; at(x, (j + 1) * s - 1).max(at(x, (j + 1) * s)) }).collect::<Vec<_>>();
    show(&format!("x face between ({i},{j}) and ({},{j})", i + 1), xf(j));
    show(&format!("x face between ({i},{}) and ({},{})", j + 1, i + 1, j + 1), xf(j + 1));
    show(&format!("y face between ({i},{j}) and ({i},{})", j + 1), yf(i));
    show(&format!("y face between ({},{j}) and ({},{})", i + 1, i + 1, j + 1), yf(i + 1));
}

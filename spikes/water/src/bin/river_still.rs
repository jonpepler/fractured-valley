//! Work order 12: a still of the river reach where equal-strip 25.6 m columns
//! pond it. Three panels: the generator's water at rest (seed 1, the 1.6 m
//! reference's start), and the 25.6 m grid after the 10-minute settle with
//! 16 equal strips, 32 equal strips, and graded strips (`--graded-from N`, default 1).
//! Each coarse column's level is drawn over the 1.6 m ground (depth where the
//! level is above it), as `valley --panels` does.
//!
//! `river_still OUT.ppm [--graded-from N]`
use water::terrain::{generator, sample};
use water::{Grid, Open};

const N: usize = 2_560;
// The crop, in 1.6 m cells: x 200..520 (320–832 m), y 320..640 (512–1 024 m).
const X0: usize = 200;
const Y0: usize = 320;
const W: usize = 320;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let out = &args[1];
    let first: usize = args.iter().position(|a| a == "--graded-from").map(|i| args[i + 1].parse().unwrap()).unwrap_or(1);
    let gen = generator(1);
    let lat = sample(&gen, 0, 0, N, 4);
    let m = N / 4;
    let g16: Vec<i64> = (0..m * m).map(|c| { let (i, j) = (c % m, c / m); let mut s = 0; for yy in 0..4 { for xx in 0..4 { s += lat.ground[(j * 4 + yy) * N + i * 4 + xx] } } s / 16 }).collect();
    let w16: Vec<i64> = (0..m * m).map(|c| { let (i, j) = (c % m, c / m); let mut s = 0; for yy in 0..4 { for xx in 0..4 { s += lat.water[(j * 4 + yy) * N + i * 4 + xx] } } s / 16 }).collect();
    let s = 64;
    let c = N / s;
    let run = |graded: usize, k: usize| -> Vec<i64> {
        let mut g = if graded > 0 { Grid::from_samples_graded_from(c, c, s, &lat.ground, 400 * s as i64, 16, 16, graded) } else { Grid::from_samples(c, c, s, &lat.ground, 400 * s as i64, k, 16) };
        g.open = Open { x0: true, x1: true, y0: true, y1: true };
        for j in 0..c { for i in 0..c { let mut mm = 0; for yy in 0..s { for xx in 0..s { mm += lat.water[(j * s + yy) * N + i * s + xx] * 160_000 } } g.m[j * c + i] = mm } }
        g.advance(600_000, 0);
        // Depth over each 1.6 m cell from its column's level.
        (0..m * m).map(|k| { let (i, j) = (k % m, k / m); let col = (j / 16) * c + i / 16; if g.m[col] == 0 { 0 } else { (g.stage(col) - g16[k]).max(0) } }).collect()
    };
    let panels = [w16.clone(), run(0, 16), run(0, 32), run(first, 16)];
    let gap = 8;
    let pw = W * 4 + gap * 3;
    let mut img = vec![[255u8, 255, 255]; pw * W];
    for (p, d) in panels.iter().enumerate() {
        for y in 0..W { for x in 0..W {
            let k = (Y0 + y) * m + X0 + x;
            // Hillshade from the 1.6 m ground (light from the north-west).
            let gx = g16[k + 1.min(m - 1 - (X0 + x))] - g16[k - 1.min(X0 + x)];
            let gy = g16[(k + m).min(m * m - 1)] - g16[k.saturating_sub(m)];
            let sh = (170.0 - (gx + gy) as f64 / 6_000.0).clamp(60.0, 235.0);
            let depth = d[k] as f64 / 1e6; // m
            let px = if depth > 0.005 {
                let t = (depth / 2.0).min(1.0);
                [(40.0 * (1.0 - t)) as u8, (140.0 - 90.0 * t) as u8, (230.0 - 80.0 * t) as u8]
            } else { [sh as u8, sh as u8, (sh * 0.92) as u8] };
            img[y * pw + p * (W + gap) + x] = px;
        }}
    }
    let mut f = format!("P6\n{} {}\n255\n", pw, W).into_bytes();
    for p in &img { f.extend_from_slice(p) }
    std::fs::write(out, f).unwrap();
    for (p, d) in panels.iter().enumerate() {
        let max = (Y0..Y0 + W).flat_map(|y| (X0..X0 + W).map(move |x| (y, x))).map(|(y, x)| d[y * m + x]).max().unwrap();
        let vol: i64 = (Y0..Y0 + W).flat_map(|y| (X0..X0 + W).map(move |x| (y, x))).map(|(y, x)| d[y * m + x]).sum();
        println!("panel {}: deepest {:.2} m, water {:.0} m³ in the crop", ["the generator's water at rest (the reference's start)", "25.6 m, 16 equal strips, after 10 min", "25.6 m, 32 equal strips, after 10 min", "25.6 m, graded strips, after 10 min"][p], max as f64 / 1e6, vol as f64 * 2.56 / 1e6);
    }
}

//! Water at rest below the finest planned level (decision 19.1, D1 C): the
//! plan's water (sea, lakes, rivers) plus today's exact local Priority-Flood
//! (Barnes et al. 2014) for the small hollows fine noise leaves, sampled
//! every 40 cm, over fixed 409.6 m tiles with a 102.4 m margin.

use crate::ground::*;
use rayon::prelude::*;

/// Cells between samples (40 cm).
pub const SAMPLE: i64 = 4;
/// Tiles: 409.6 m, filled over a 102.4 m margin.
pub const TILE: i64 = 4_096;
pub const MARGIN: i64 = 1_024;

/// Samples over a window: per sample the ground's top and the water's
/// surface at rest (cells; equal where dry) and what kind of water.
#[derive(Clone)]
pub struct Filled { pub x0: i64, pub y0: i64, pub nx: usize, pub ny: usize, pub ground: Vec<i32>, pub surf: Vec<i32>, pub kind: Vec<u8> }

impl Filled {
    pub fn at(&self, i: usize, j: usize) -> (i32, i32, u8) { let k = j * self.nx + i; (self.ground[k], self.surf[k], self.kind[k]) }
}

/// The columns at the samples' middles of x0..x1, y0..y1 (whole samples).
pub fn sample(g: &Ground, x0: i64, y0: i64, x1: i64, y1: i64) -> (usize, usize, Vec<Column>) {
    let (nx, ny) = (((x1 - x0) / SAMPLE) as usize, ((y1 - y0) / SAMPLE) as usize);
    let mut cols = vec![Column { ground: 0, water: i64::MIN, kind: DRY }; nx * ny];
    // Bands of 64 rows, each walked in blocks of 256 columns, so a thread
    // stays on the same few plan windows.
    const BAND: usize = 64;
    cols.par_chunks_mut(nx * BAND).enumerate().for_each(|(band, chunk)| {
        let rows = chunk.len() / nx;
        for xb in (0..nx).step_by(256) {
            for r in 0..rows {
                let y = y0 + (band * BAND + r) as i64 * SAMPLE + SAMPLE / 2;
                for i in xb..(xb + 256).min(nx) { chunk[r * nx + i] = g.column(x0 + i as i64 * SAMPLE + SAMPLE / 2, y) }
            }
        }
    });
    (nx, ny, cols)
}

/// Water at rest over x0..x1, y0..y1, filled over the window and `margin`
/// cells around it; the window's own samples.
pub fn fill_window(g: &Ground, x0: i64, y0: i64, x1: i64, y1: i64, margin: i64) -> Filled {
    for v in [x0, y0, x1, y1, margin] { assert_eq!(v.rem_euclid(SAMPLE), 0, "whole samples") }
    let (nx, ny, cols) = sample(g, x0 - margin, y0 - margin, x1 + margin, y1 + margin);
    let ground: Vec<i32> = cols.iter().map(|c| c.ground.div_euclid(crate::plan::MM) as i32).collect();
    let fixed: Vec<i32> = cols.iter().zip(&ground).map(|(c, &gc)| {
        if c.water == i64::MIN { return i32::MIN }
        let w = c.water.div_euclid(crate::plan::MM) as i32;
        if w > gc { w } else { i32::MIN }
    }).collect();
    let fill = priority_flood(&ground, &fixed, nx, ny);
    let m = (margin / SAMPLE) as usize;
    let (cx, cy) = (((x1 - x0) / SAMPLE) as usize, ((y1 - y0) / SAMPLE) as usize);
    let mut out = Filled { x0, y0, nx: cx, ny: cy, ground: Vec::with_capacity(cx * cy), surf: Vec::with_capacity(cx * cy), kind: Vec::with_capacity(cx * cy) };
    for j in m..m + cy { for i in m..m + cx {
        let k = j * nx + i;
        out.ground.push(ground[k]);
        out.surf.push(fill[k]);
        out.kind.push(if fixed[k] != i32::MIN { cols[k].kind } else if fill[k] > ground[k] { POOL } else { DRY });
    }}
    out
}

/// Priority-Flood: each sample's water surface at rest. Outlets: samples with
/// fixed water (at its level; never raised) and the lattice's edge (at the
/// ground). Four neighbours, a bucket queue, linear in the samples.
pub fn priority_flood(ground: &[i32], fixed: &[i32], nx: usize, ny: usize) -> Vec<i32> {
    let n = nx * ny;
    let lo = ground.iter().copied().min().unwrap_or(0) as i64;
    let hi = ground.iter().copied().chain(fixed.iter().copied().filter(|&f| f != i32::MIN)).max().unwrap_or(0) as i64;
    // Fixed water is never changed: its ground reads as unreachable.
    let gr: Vec<i32> = ground.iter().zip(fixed).map(|(&g, &f)| if f != i32::MIN { i32::MAX } else { g }).collect();
    // Buckets as linked lists through `next` (levels only rise, so a sample
    // is queued at most once, outlets included).
    const END: u32 = u32::MAX;
    let mut head = vec![END; (hi - lo + 1) as usize];
    let mut next = vec![END; n];
    let mut fill = vec![i32::MAX; n];
    let push = |k: usize, v: i32, head: &mut Vec<u32>, next: &mut Vec<u32>| { let b = (v as i64 - lo) as usize; next[k] = head[b]; head[b] = k as u32 };
    for k in 0..n {
        let (x, y) = (k % nx, k / nx);
        if fixed[k] != i32::MIN { fill[k] = fixed[k]; push(k, fixed[k], &mut head, &mut next) }
        else if x == 0 || y == 0 || x == nx - 1 || y == ny - 1 { fill[k] = ground[k]; push(k, ground[k], &mut head, &mut next) }
    }
    let mut level = 0;
    while level < head.len() {
        let k = head[level];
        if k == END { level += 1; continue }
        let k = k as usize;
        head[level] = next[k];
        let f = (level as i64 + lo) as i32;
        // Neighbours by index alone: a step left or right from an edge sample
        // lands on the far edge of the next or previous row, an outlet already
        // at its ground (or fixed), so visiting it changes nothing.
        let mut visit = |m: usize, head: &mut Vec<u32>, next: &mut Vec<u32>| {
            let g = gr[m].max(f);
            if g < fill[m] { fill[m] = g; let b = (g as i64 - lo) as usize; next[m] = head[b]; head[b] = m as u32 }
        };
        if k + 1 < n { visit(k + 1, &mut head, &mut next) }
        if k > 0 { visit(k - 1, &mut head, &mut next) }
        if k + nx < n { visit(k + nx, &mut head, &mut next) }
        if k >= nx { visit(k - nx, &mut head, &mut next) }
    }
    fill
}

/// One tile's water at rest (the grid of [`TILE`] from (0, 0)).
pub fn tile(g: &Ground, ti: i64, tj: i64) -> Filled { fill_window(g, ti * TILE, tj * TILE, (ti + 1) * TILE, (tj + 1) * TILE, MARGIN) }

/// Water at rest over x0..x1, y0..y1 assembled from tiles (as `water_top` sees it).
pub fn from_tiles(g: &Ground, x0: i64, y0: i64, x1: i64, y1: i64) -> Filled {
    let (nx, ny) = (((x1 - x0) / SAMPLE) as usize, ((y1 - y0) / SAMPLE) as usize);
    let keys: Vec<(i64, i64)> = (y0.div_euclid(TILE)..=(y1 - 1).div_euclid(TILE)).flat_map(|tj| (x0.div_euclid(TILE)..=(x1 - 1).div_euclid(TILE)).map(move |ti| (ti, tj))).collect();
    let tiles: Vec<((i64, i64), Filled)> = keys.par_iter().map(|&(ti, tj)| ((ti, tj), tile(g, ti, tj))).collect();
    let map: std::collections::HashMap<(i64, i64), Filled> = tiles.into_iter().collect();
    let mut out = Filled { x0, y0, nx, ny, ground: vec![0; nx * ny], surf: vec![0; nx * ny], kind: vec![0; nx * ny] };
    for j in 0..ny { for i in 0..nx {
        let (x, y) = (x0 + i as i64 * SAMPLE, y0 + j as i64 * SAMPLE);
        let t = &map[&(x.div_euclid(TILE), y.div_euclid(TILE))];
        let (a, b) = (((x - t.x0) / SAMPLE) as usize, ((y - t.y0) / SAMPLE) as usize);
        let (gr, s, kd) = t.at(a, b);
        let k = j * nx + i;
        out.ground[k] = gr; out.surf[k] = s; out.kind[k] = kd;
    }}
    out
}

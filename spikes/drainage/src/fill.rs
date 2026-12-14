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
/// Plan-space reach of a window's columns beyond it, for [`Plan::warm`].
const WARM_MARGIN: i64 = 1 << 13;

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

/// Sampled ground over x0..x1, y0..y1 as the flood reads it: per sample the
/// ground's top (mm), its fixed water's surface (i32::MIN where none or not
/// above the ground) and the column's kind.
pub struct Grid { pub x0: i64, pub y0: i64, pub nx: usize, pub ny: usize, pub ground: Vec<i32>, pub fixed: Vec<i32>, pub kind: Vec<u8> }

fn reading(c: &Column) -> (i32, i32, u8) {
    let gc = c.ground.div_euclid(crate::plan::MM) as i32;
    let f = if c.water == i64::MIN { i32::MIN } else { let w = c.water.div_euclid(crate::plan::MM) as i32; if w > gc { w } else { i32::MIN } };
    (gc, f, c.kind)
}

/// [`Grid`] over x0..x1, y0..y1 (whole samples), sampled as [`sample`] does.
/// With `above`, a grid ending inside this one's rows on the same columns,
/// its overlapping rows are copied instead of sampled again.
pub fn sample_grid(g: &Ground, x0: i64, y0: i64, x1: i64, y1: i64, above: Option<&Grid>) -> Grid {
    let (nx, ny) = (((x1 - x0) / SAMPLE) as usize, ((y1 - y0) / SAMPLE) as usize);
    let mut out = Grid { x0, y0, nx, ny, ground: vec![0; nx * ny], fixed: vec![i32::MIN; nx * ny], kind: vec![DRY; nx * ny] };
    // Plan what the window needs first, coarse to fine in parallel (its
    // columns reach the plan through the ground's warp and windows).
    if above.is_none() { g.plan.warm(x0, y0, x1, y1, WARM_MARGIN) }
    // Rows already sampled by the grid above.
    let mut done = 0usize;
    if let Some(a) = above {
        if a.x0 == x0 && a.nx == nx && a.y0 <= y0 && (y0 - a.y0).rem_euclid(SAMPLE) == 0 {
            let skip = ((y0 - a.y0) / SAMPLE) as usize;
            if skip < a.ny {
                done = (a.ny - skip).min(ny);
                let r = skip * nx..(skip + done) * nx;
                out.ground[..done * nx].copy_from_slice(&a.ground[r.clone()]);
                out.fixed[..done * nx].copy_from_slice(&a.fixed[r.clone()]);
                out.kind[..done * nx].copy_from_slice(&a.kind[r]);
            }
        }
    }
    // Bands of 64 rows, each walked in blocks of 256 columns, so a thread
    // stays on the same few plan windows.
    const BAND: usize = 64;
    let s = done * nx;
    out.ground[s..].par_chunks_mut(nx * BAND).zip(out.fixed[s..].par_chunks_mut(nx * BAND)).zip(out.kind[s..].par_chunks_mut(nx * BAND)).enumerate().for_each(|(band, ((gr, fx), kd))| {
        let rows = gr.len() / nx;
        for xb in (0..nx).step_by(256) {
            for r in 0..rows {
                let y = y0 + (done + band * BAND + r) as i64 * SAMPLE + SAMPLE / 2;
                for i in xb..(xb + 256).min(nx) {
                    let (a, b, c) = reading(&g.column(x0 + i as i64 * SAMPLE + SAMPLE / 2, y));
                    let k = r * nx + i;
                    gr[k] = a; fx[k] = b; kd[k] = c;
                }
            }
        }
    });
    out
}

/// Water at rest over x0..x1, y0..y1, filled over the window and `margin`
/// cells around it, from a grid holding them; the window's own samples.
pub fn fill_from(grid: &Grid, x0: i64, y0: i64, x1: i64, y1: i64, margin: i64) -> Filled {
    for v in [x0, y0, x1, y1, margin] { assert_eq!(v.rem_euclid(SAMPLE), 0, "whole samples") }
    let (wx0, wy0) = (x0 - margin, y0 - margin);
    let (nx, ny) = (((x1 - x0 + 2 * margin) / SAMPLE) as usize, ((y1 - y0 + 2 * margin) / SAMPLE) as usize);
    assert!(wx0 >= grid.x0 && wy0 >= grid.y0, "window inside the grid");
    let (ox, oy) = (((wx0 - grid.x0) / SAMPLE) as usize, ((wy0 - grid.y0) / SAMPLE) as usize);
    assert!(ox + nx <= grid.nx && oy + ny <= grid.ny, "window inside the grid");
    let whole = ox == 0 && oy == 0 && nx == grid.nx && ny == grid.ny;
    let cut = |v: &[i32]| -> Vec<i32> { let mut o = Vec::with_capacity(nx * ny); for j in 0..ny { let r = (oy + j) * grid.nx + ox; o.extend_from_slice(&v[r..r + nx]) } o };
    let (gc, fc);
    let (ground, fixed): (&[i32], &[i32]) = if whole { (&grid.ground, &grid.fixed) } else { gc = cut(&grid.ground); fc = cut(&grid.fixed); (&gc, &fc) };
    let fill = priority_flood(ground, fixed, nx, ny);
    let m = (margin / SAMPLE) as usize;
    let (cx, cy) = (((x1 - x0) / SAMPLE) as usize, ((y1 - y0) / SAMPLE) as usize);
    let mut out = Filled { x0, y0, nx: cx, ny: cy, ground: Vec::with_capacity(cx * cy), surf: Vec::with_capacity(cx * cy), kind: Vec::with_capacity(cx * cy) };
    for j in m..m + cy { for i in m..m + cx {
        let k = j * nx + i;
        out.ground.push(ground[k]);
        out.surf.push(fill[k]);
        out.kind.push(if fixed[k] != i32::MIN { grid.kind[(oy + j) * grid.nx + ox + i] } else if fill[k] > ground[k] { POOL } else { DRY });
    }}
    out
}

/// Water at rest over x0..x1, y0..y1, filled over the window and `margin`
/// cells around it; the window's own samples.
pub fn fill_window(g: &Ground, x0: i64, y0: i64, x1: i64, y1: i64, margin: i64) -> Filled {
    for v in [x0, y0, x1, y1, margin] { assert_eq!(v.rem_euclid(SAMPLE), 0, "whole samples") }
    let grid = sample_grid(g, x0 - margin, y0 - margin, x1 + margin, y1 + margin, None);
    fill_from(&grid, x0, y0, x1, y1, margin)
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

/// Samples held at once by [`tiles`] (about 9 bytes each).
const GRID_CAP: usize = 40 << 20;

/// Every tile overlapping x0..x1, y0..y1, each exactly as [`tile`] fills it,
/// but sampling each column once: rows of tiles share one grid over them and
/// their margins (as many rows at a time as [`GRID_CAP`] allows, the next
/// grid taking over the margin rows the last one already sampled).
pub fn tiles(g: &Ground, x0: i64, y0: i64, x1: i64, y1: i64) -> Vec<((i64, i64), Filled)> {
    let (ti0, ti1) = (x0.div_euclid(TILE), (x1 - 1).div_euclid(TILE));
    let (tj0, tj1) = (y0.div_euclid(TILE), (y1 - 1).div_euclid(TILE));
    let (gx0, gx1) = (ti0 * TILE - MARGIN, (ti1 + 1) * TILE + MARGIN);
    let width = ((gx1 - gx0) / SAMPLE) as usize;
    let per_row = width * (TILE / SAMPLE) as usize;
    let rows = ((GRID_CAP.saturating_sub(width * (2 * MARGIN / SAMPLE) as usize)) / per_row).max(1) as i64;
    let mut out = Vec::new();
    let mut prev: Option<Grid> = None;
    let mut tj = tj0;
    while tj <= tj1 {
        let tje = (tj + rows - 1).min(tj1);
        let grid = sample_grid(g, gx0, tj * TILE - MARGIN, gx1, (tje + 1) * TILE + MARGIN, prev.as_ref());
        let keys: Vec<(i64, i64)> = (tj..=tje).flat_map(|b| (ti0..=ti1).map(move |a| (a, b))).collect();
        out.par_extend(keys.into_par_iter().map(|(a, b)| ((a, b), fill_from(&grid, a * TILE, b * TILE, (a + 1) * TILE, (b + 1) * TILE, MARGIN))));
        prev = Some(grid);
        tj = tje + 1;
    }
    out
}

/// Water at rest over x0..x1, y0..y1 assembled from tiles (as `water_top` sees it).
pub fn from_tiles(g: &Ground, x0: i64, y0: i64, x1: i64, y1: i64) -> Filled { stitch(tiles(g, x0, y0, x1, y1), x0, y0, x1, y1) }

/// x0..x1, y0..y1 read from tiles covering it.
pub fn stitch(tiles: Vec<((i64, i64), Filled)>, x0: i64, y0: i64, x1: i64, y1: i64) -> Filled {
    let (nx, ny) = (((x1 - x0) / SAMPLE) as usize, ((y1 - y0) / SAMPLE) as usize);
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

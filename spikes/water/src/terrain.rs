//! Ground and the generator's open water, sampled from `fv_core::gen`.

use fv_core::gen::{Generator, Params};
use fv_core::substance::CELL_MM;

/// µm per generator cell.
pub const CELL_UM: i64 = CELL_MM * 1_000;

/// A square lattice of ground heights and generated water depths (µm),
/// `side` generator cells apart, `n×n` points from corner (x0, y0) (cells).
pub struct Lattice {
    pub n: usize,
    /// Spacing in mm.
    pub dx: i64,
    pub ground: Vec<i64>,
    pub water: Vec<i64>,
}

pub fn generator(seed: u64) -> Generator { Generator::new(seed, Params::default()) }

/// The top of the generator's open water over (x, y), in cells
/// (`i64::MIN` for none): its water at rest (`Generator::water_top`, since
/// fractured-valley d8d834d), every closed hollow full to its spill and the
/// river at its steady flow.
pub fn wet_top(g: &Generator, x: i64, y: i64) -> i64 { g.water_top(x, y) }

/// The water as the generator painted it before d8d834d: the river's level
/// inside its channel, else one global water level. Kept to reproduce work
/// orders 5–8 (their runs used it, on the generator as at a8fdb45).
pub fn wet_top_painted(g: &Generator, x: i64, y: i64) -> i64 {
    let p = Params::default();
    let rx = g.river_x(y);
    if (x - rx).abs() < p.river_half_width { p.water_level.max(g.river_surface(y)) } else { p.water_level }
}

/// Samples the generator at the middle cell of each `side`-cell square: the
/// ground, and the generator's water at rest (`wet_top`).
pub fn sample(g: &Generator, x0: i64, y0: i64, n: usize, side: i64) -> Lattice { sample_with(g, x0, y0, n, side, wet_top) }

/// The same with the water as painted before d8d834d (`wet_top_painted`).
pub fn sample_painted(g: &Generator, x0: i64, y0: i64, n: usize, side: i64) -> Lattice { sample_with(g, x0, y0, n, side, wet_top_painted) }

fn sample_with(g: &Generator, x0: i64, y0: i64, n: usize, side: i64, wet_top: fn(&Generator, i64, i64) -> i64) -> Lattice {
    use rayon::prelude::*;
    let rows: Vec<(Vec<i64>, Vec<i64>)> = (0..n).into_par_iter().map(|j| {
        let y = y0 + j as i64 * side + side / 2;
        let mut gr = Vec::with_capacity(n);
        let mut wa = Vec::with_capacity(n);
        for i in 0..n {
            let x = x0 + i as i64 * side + side / 2;
            let h = g.height(x, y);
            let wet = wet_top(g, x, y);
            gr.push((h + 1) * CELL_UM);
            wa.push(if wet == i64::MIN { 0 } else { (wet - h).max(0) * CELL_UM });
        }
        (gr, wa)
    }).collect();
    let mut ground = Vec::with_capacity(n * n);
    let mut water = Vec::with_capacity(n * n);
    for (a, b) in rows { ground.extend(a); water.extend(b) }
    Lattice { n, dx: side * CELL_MM, ground, water }
}

impl Lattice {
    /// Averages `f×f` blocks into a coarser lattice (ground: mean; water: the
    /// depth whose mass equals the block's, rounded down; exact masses are
    /// taken from `water_mass` instead).
    pub fn coarsen(&self, f: usize) -> Lattice {
        let n = self.n / f;
        let mut ground = vec![0; n * n];
        let mut water = vec![0; n * n];
        for j in 0..n { for i in 0..n {
            let (mut gs, mut ws) = (0, 0);
            for yy in 0..f { for xx in 0..f {
                let k = (j * f + yy) * self.n + i * f + xx;
                gs += self.ground[k]; ws += self.water[k];
            }}
            ground[j * n + i] = gs / (f * f) as i64;
            water[j * n + i] = ws / (f * f) as i64;
        }}
        Lattice { n, dx: self.dx * f as i64, ground, water }
    }
}

/// The ground with every closed hollow filled to the height where it
/// spills (Priority-Flood, Barnes et al. 2014), with every sample on the
/// lattice's edge an outlet. Water standing at this surface is at rest: no
/// two connected wet samples differ in level, and nothing sits above a sill
/// it could spill over. Deterministic: ties break by index.
pub fn fill_to_spill(ground: &[i64], n: usize) -> Vec<i64> {
    fill_to_spill_from(ground, n, |x, y| x == 0 || y == 0 || x == n - 1 || y == n - 1)
}

/// The same, with only the samples `outlet(x, y)` as outlets (e.g. a river's
/// downstream edge).
pub fn fill_to_spill_from(ground: &[i64], n: usize, outlet: impl Fn(usize, usize) -> bool) -> Vec<i64> {
    use std::cmp::Reverse;
    use std::collections::BinaryHeap;
    let mut fill = vec![i64::MAX; n * n];
    let mut heap = BinaryHeap::new();
    for k in 0..n * n {
        let (x, y) = (k % n, k / n);
        if outlet(x, y) { fill[k] = ground[k]; heap.push(Reverse((ground[k], k))) }
    }
    while let Some(Reverse((h, k))) = heap.pop() {
        if h > fill[k] { continue }
        let (x, y) = ((k % n) as i64, (k / n) as i64);
        for (dx, dy) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
            let (nx, ny) = (x + dx, y + dy);
            if nx < 0 || ny < 0 || nx >= n as i64 || ny >= n as i64 { continue }
            let m = ny as usize * n + nx as usize;
            let f = ground[m].max(h);
            if f < fill[m] { fill[m] = f; heap.push(Reverse((f, m))) }
        }
    }
    fill
}

/// The generator with other parameters (same law, other ground).
pub fn generator_with(seed: u64, p: Params) -> Generator { Generator::new(seed, p) }

/// A steeper valley for checks on ground nothing was tuned on: twice the
/// rim rise and twice every noise octave's height (slopes about twice the
/// default's). The river, lakes' level and everything else as default.
pub fn steep_params() -> Params {
    let mut p = Params::default();
    p.rim_rise *= 2;
    for o in p.octaves.iter_mut() { o.1 *= 2 }
    p
}

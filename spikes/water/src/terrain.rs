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

/// The top of the generator's open water over (x, y), in cells, if any:
/// the river's level inside its channel, else the global water level.
pub fn wet_top(g: &Generator, x: i64, y: i64) -> i64 {
    let p = Params::default();
    let rx = g.river_x(y);
    if (x - rx).abs() < p.river_half_width { p.water_level.max(g.river_surface(y)) } else { p.water_level }
}

/// Samples the generator at the middle cell of each `side`-cell square.
pub fn sample(g: &Generator, x0: i64, y0: i64, n: usize, side: i64) -> Lattice {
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
            wa.push((wet - h).max(0) * CELL_UM);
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

//! Spike: surface water as an integer, exactly-booked shallow-water layer.
//!
//! One model at every scale. Each column (cell of a 2-D grid of side `dx`)
//! stores **water mass** (µg, the only conserved quantity). Its surface level
//! is *derived* from that mass through the column's stage–volume curve: `k`
//! quantile heights of the ground inside it (sub-grid hypsometry, as in
//! CaMa-Flood). Each face carries a **velocity** (µm/s, state, not booked),
//! updated in the velocity form of the shallow-water equations (Stelling &
//! Duinmeijer 2003):
//!
//! ```text
//! u' = (u + adv + g·dt·(η_L − η_R)/dx) / (1 + g·dt·n²·|u| / h^(4/3))
//! adv = −dt·[Δ(q̄·u*) − u·Δq̄] / (h̄·dx)      (momentum conservative)
//! mass = u'·(upwind depth over the face's wet strips)·(wet width)·dt
//! ```
//!
//! The face's flow depth and wet width come from its own profile of `kf`
//! quantile sill heights (a sub-grid channel, as in Neal et al. 2012).
//! With `advect` off it is the local-inertial form (Bates et al. 2010).
//! With `energy_contraction` on (off by default), where the flow speeds up
//! into a face the advection conserves energy head instead (as in `layers`).
//!
//! Books: mass moves only as one integer per face per step, taken from one
//! column and given to the other, so the total is exact. A column never sends
//! more than it holds (above its dead storage): if a column's outflows exceed
//! it, each is scaled by what it has / outflow (rounded down), decided by the
//! sending column alone, so the result doesn't depend on order or threads.
//! Nothing goes negative.
//!
//! Units: mass µg (or 2^`mass_shift` µg per grid), heights µm, lengths mm, time ms, velocity µm/s.
//! 1 mm² × 1 µm of water = 1 µg.

use rayon::prelude::*;

pub mod air3d;
pub mod atmos;
pub mod ck;
pub mod cloudfrac;
pub mod conv3d;
pub mod ground3d;
pub mod ice;
pub mod layers;
pub mod levels;
pub mod mix3d;
pub mod moist3d;
pub mod nest3d;
pub mod pools;
pub mod press3d;
pub mod pressure;
pub mod shower;
pub mod soil;
pub mod subgrid;
pub mod terrain;
pub mod trig3d;
pub mod wx13;
pub mod wx14;

/// g in mm/s².
pub const G_MM: i64 = 9_810;
/// Faces with less flow depth than this (µm) carry nothing.
pub const H_MIN: i64 = 100;

/// Integer cube root (floor).
pub fn icbrt(v: i64) -> i64 {
    if v <= 0 { return 0 }
    // Integer bisection on the bit length: no floating point anywhere.
    let (mut lo, mut hi) = (0i64, 1i64 << ((64 - v.leading_zeros() + 2) / 3));
    while lo < hi { let mid = (lo + hi + 1) / 2; if (mid as i128).pow(3) <= v as i128 { lo = mid } else { hi = mid - 1 } }
    let mut x = lo;
    while x > 0 && (x as i128).pow(3) > v as i128 { x -= 1 }
    while ((x + 1) as i128).pow(3) <= v as i128 { x += 1 }
    x
}

/// Integer square root (floor).
pub fn isqrt(v: i64) -> i64 {
    if v <= 0 { return 0 }
    // Integer Newton from above: no floating point anywhere.
    let mut x = 1i64 << ((64 - v.leading_zeros() + 1) / 2);
    loop { let y = (x + v / x) / 2; if y >= x { break } x = y }
    while x > 0 && (x as i128) * (x as i128) > v as i128 { x -= 1 }
    while ((x + 1) as i128) * ((x + 1) as i128) <= v as i128 { x += 1 }
    x
}

/// A sorted set of heights with prefix sums: a column's ground (stage–volume
/// curve) or a face's sill profile.
#[derive(Clone, Debug)]
pub struct Curve {
    pub z: Vec<i64>,
    /// Prefix sums of weight × height.
    pub p: Vec<i64>,
    /// Cumulative weights (samples per strip), when the strips are graded
    /// (`from_samples_graded`); None: every strip weighs one.
    pub w: Option<Vec<i64>>,
}

impl Curve {
    /// From any samples: sorted, then reduced to `k` quantile means.
    pub fn from_samples(mut s: Vec<i64>, k: usize) -> Curve {
        s.sort_unstable();
        let n = s.len();
        assert!(n >= k && n % k == 0, "samples {n} not a multiple of {k}");
        let chunk = n / k;
        let z: Vec<i64> = (0..k).map(|i| s[i * chunk..(i + 1) * chunk].iter().sum::<i64>().div_euclid(chunk as i64)).collect();
        let mut p = vec![0; k + 1];
        for i in 0..k { p[i + 1] = p[i] + z[i] }
        Curve { z, p, w: None }
    }
    /// Graded strips (work order 12): sorted, then reduced to `k` strips
    /// whose sizes double from one sample at the bottom (1, 2, 4, …) until
    /// equal strips fit the rest. A column then resolves its lowest ground:
    /// a river channel crossing only a corner of a column keeps its bed in
    /// the curve, instead of being averaged with the banks into the lowest
    /// sixteenth. Each strip weighs its sample count.
    pub fn from_samples_graded(s: Vec<i64>, k: usize) -> Curve { Curve::from_samples_graded_from(s, k, 1) }

    /// The same with the lowest strip `first` samples (then 2·first, 4·first, …).
    pub fn from_samples_graded_from(mut s: Vec<i64>, k: usize, first: usize) -> Curve {
        s.sort_unstable();
        let n = s.len();
        assert!(n >= k);
        let mut sizes = Vec::with_capacity(k);
        let mut left = n;
        for i in 0..k {
            let r = k - i;
            let sz = if r == 1 { left } else { (first << i.min(40)).min(left / r).max(1) };
            sizes.push(sz);
            left -= sz;
        }
        let (mut z, mut p, mut w) = (Vec::with_capacity(k), vec![0i64; k + 1], vec![0i64; k + 1]);
        let mut at = 0;
        for (i, &sz) in sizes.iter().enumerate() {
            let zi = s[at..at + sz].iter().sum::<i64>().div_euclid(sz as i64);
            z.push(zi);
            p[i + 1] = p[i] + zi * sz as i64;
            w[i + 1] = w[i] + sz as i64;
            at += sz;
        }
        Curve { z, p, w: Some(w) }
    }
    /// The weight below `eta` (strips, or samples when graded), and Σ w·(eta − z) over them (µm).
    #[inline]
    pub fn wet(&self, eta: i64) -> (i64, i64) {
        let n = self.z.partition_point(|&z| z < eta);
        let wn = self.weight(n);
        (wn, wn * eta - self.p[n])
    }
    /// Cumulative weight of the lowest `n` strips.
    #[inline]
    /// (An empty `w` means every strip weighs 2: adaptive strips' 16-strip
    /// columns, work order 15. No table to read, and no allocation per column.)
    pub fn weight(&self, n: usize) -> i64 { match &self.w { None => n as i64, Some(w) if w.is_empty() => 2 * n as i64, Some(w) => w[n] } }
}

/// Which grid edges let water leave (free outfall at critical depth).
#[derive(Copy, Clone, Debug, Default)]
pub struct Open { pub x0: bool, pub x1: bool, pub y0: bool, pub y1: bool }

/// What crossed the books' edge, µg.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub struct Books { pub rain: i128, pub inflow: i128, pub outflow: i128 }

#[derive(Clone)]
pub struct Grid {
    pub nx: usize,
    pub ny: usize,
    /// Cell side, mm.
    pub dx: i64,
    /// Strips per column curve and per face profile.
    pub k: usize,
    pub kf: usize,
    /// Manning's n, in thousandths (s/m^⅓).
    pub n_milli: i64,
    pub cells: Vec<Curve>,
    /// Faces normal to x: (nx+1)·ny, index j·(nx+1)+i is the face on the −x side of cell i.
    pub fx: Vec<Curve>,
    /// Faces normal to y: nx·(ny+1), index j·nx+i is the face on the −y side of cell (i, j).
    pub fy: Vec<Curve>,
    /// Water mass per column, µg (conserved).
    pub m: Vec<i64>,
    /// Dead storage per column, µg: what closed hollows hold before any of
    /// it can flow out (`with_dead_storage`, `with_dead_below_spill`). The
    /// level comes from all the mass; only mass above this may leave.
    pub dead: Vec<i64>,
    /// Velocity on faces, µm/s (+ along the axis).
    pub ux: Vec<i64>,
    pub uy: Vec<i64>,
    pub open: Open,
    /// Ghost surface levels outside each edge face (a coarser level's water),
    /// `i64::MIN` for none: [x0 per row, x1 per row, y0 per column, y1 per column].
    pub ghost: Option<[Vec<i64>; 4]>,
    pub books: Books,
    /// Rain owed but not yet given, in mass units·(3.6·10⁶) per column (exact remainder).
    rain_owed: i128,
    /// Scratch.
    pub eta: Vec<i64>,
    pub fx_m: Vec<i64>,
    pub fy_m: Vec<i64>,
    /// Per column: Some((live mass, outflow)) when its outflow must be scaled.
    scale: Vec<Option<(i64, i64)>>,
    pub stats: Stats,
    /// Carry momentum with the flow (q·u flux, upwind, conservative on the
    /// staggered grid, as in Stelling & Duinmeijer 2003). Off: plain local
    /// inertial (Bates et al. 2010), which can't carry supercritical flow.
    pub advect: bool,
    /// Conserve energy head, not momentum, where the flow speeds up into a
    /// face (a contraction, the brink of a drop), as Stelling & Duinmeijer
    /// (2003) do and as `layers::Layered::energy_contraction`: there
    /// u·∂u/∂x = ∂(u²/2)/∂x, upwind; the momentum-conservative form gives
    /// u²/dx instead of u²/(2·dx), a speed 1/√2 too low. Needs `advect`.
    /// A run option, not state: off by default, not checkpointed (set it
    /// again after `load`).
    pub energy_contraction: bool,
    /// Face discharges per unit of cell width (mm²/s) and advective
    /// velocity changes, scratch.
    qf_x: Vec<i64>,
    qf_y: Vec<i64>,
    adv_x: Vec<i64>,
    adv_y: Vec<i64>,
    /// Fastest face velocity last step, µm/s (sets the step with the wave speed).
    pub umax: i64,
    /// Level-pool lakes (`with_pools`): the hollows' still water as bodies
    /// with one level each; their shares are the columns' `dead`.
    pub pools: Option<Box<pools::Pools>>,
    /// Sills taken from spill paths (`with_spill_sills`): the faces' profiles
    /// as seen from the + side (`fx`/`fy` are then from the − side); each
    /// face uses its upwind side's.
    pub fxb: Option<Vec<Curve>>,
    pub fyb: Option<Vec<Curve>>,
    /// Per-column Manning n against level (`with_subgrid`, work order 8):
    /// (level µm, n in thousandths), derived once from the fine ground; a
    /// face uses its upwind column's n at that column's level.
    pub ntab: Option<Vec<Vec<(i64, i64)>>>,
    /// The level comes from the water above the small hollows' (WO8): the
    /// grid's curves are then of the ground with those hollows filled, and
    /// their water (`pools.small`) sits in them, not in the lowest strips.
    pub lift_small: bool,
    /// Scratch: each column's n² this step.
    n2c: Vec<i64>,
    /// The grid's mass unit is 2^`mass_shift` µg (work order 12; decision
    /// 16.2's power-of-two units per coarse level). Every mass on the grid
    /// (`m`, `dead`, face masses, books, pools) is in this unit. 0 (µg) by
    /// default; `with_mass_unit` sets it before any water is put in.
    pub mass_shift: u32,
}

#[derive(Copy, Clone, Debug, Default)]
pub struct Stats { pub steps: u64, pub cell_steps: u64, pub limited: u64, /// Steps after which some column was negative (must stay 0).
    pub negative: u64 }

impl Grid {
    /// Builds a grid from per-column ground samples (µm), `s×s` samples per
    /// column on a square lattice, so faces see the sample rows along them.
    /// `samples[(y·nx·s) + x]` for x in 0..nx·s, y in 0..ny·s.
    pub fn from_samples(nx: usize, ny: usize, s: usize, samples: &[i64], dx: i64, k: usize, kf: usize) -> Grid {
        Grid::build(nx, ny, s, samples, dx, k, kf, 0)
    }

    /// The same with graded stage curves (`Curve::from_samples_graded`,
    /// work order 12): each column resolves its lowest ground. Faces keep
    /// equal strips.
    pub fn from_samples_graded(nx: usize, ny: usize, s: usize, samples: &[i64], dx: i64, k: usize, kf: usize) -> Grid {
        Grid::build(nx, ny, s, samples, dx, k, kf, 1)
    }

    /// Graded with the lowest strip `first` samples (e.g. one 1.6 m reference cell).
    #[allow(clippy::too_many_arguments)]
    pub fn from_samples_graded_from(nx: usize, ny: usize, s: usize, samples: &[i64], dx: i64, k: usize, kf: usize, first: usize) -> Grid {
        Grid::build(nx, ny, s, samples, dx, k, kf, first)
    }

    /// Adaptive strips (work order 15; the valley's default, `--strips 32` for
    /// equal strips everywhere): 32 equal strips only in the columns
    /// whose low ground needs them, 16 elsewhere. A column keeps 32 where the
    /// mean of its lowest 16th of samples stands more than `tol` (µm) above
    /// the mean of its lowest 32nd: there a channel or hollow narrower than a
    /// 16th of the column would be averaged with its banks into the lowest
    /// strip, and water reaching the column would stand on that average
    /// (work order 12's ponding at bends). The 16-strip columns weigh each
    /// strip 2 of 32 (`Curve::w`), so every column shares one strip area and
    /// the books are unchanged in form.
    pub fn from_samples_adaptive(nx: usize, ny: usize, s: usize, samples: &[i64], dx: i64, kf: usize, tol: i64) -> Grid {
        let mut g = Grid::build(nx, ny, s, samples, dx, 32, kf, 0);
        let w = nx * s;
        for j in 0..ny { for i in 0..nx {
            let c = j * nx + i;
            let mut v = Vec::with_capacity(s * s);
            for yy in 0..s { for xx in 0..s { v.push(samples[(j * s + yy) * w + i * s + xx]) } }
            let c16 = Curve::from_samples(v, 16);
            if c16.z[0] - g.cells[c].z[0] > tol { continue }
            let mut p = vec![0i64; 17];
            for k in 0..16 { p[k + 1] = p[k] + 2 * c16.z[k] }
            g.cells[c] = Curve { z: c16.z, p, w: Some(vec![]) };
        }}
        g
    }

    /// How many columns have 32 strips (the rest 16; `from_samples_adaptive`).
    pub fn strips32(&self) -> usize { self.cells.iter().filter(|c| c.z.len() == 32).count() }

    #[allow(clippy::too_many_arguments)]
    /// `graded`: 0 for equal strips, else the lowest graded strip's samples.
    fn build(nx: usize, ny: usize, s: usize, samples: &[i64], dx: i64, k: usize, kf: usize, graded: usize) -> Grid {
        let w = nx * s;
        assert_eq!(samples.len(), w * ny * s);
        let at = |x: usize, y: usize| samples[y * w + x];
        let mut cells = Vec::with_capacity(nx * ny);
        for j in 0..ny { for i in 0..nx {
            let mut v = Vec::with_capacity(s * s);
            for yy in 0..s { for xx in 0..s { v.push(at(i * s + xx, j * s + yy)) } }
            cells.push(if graded > 0 { Curve::from_samples_graded_from(v, k, graded) } else { Curve::from_samples(v, k) });
        }}
        // A face's sill at each sample row: the higher of the two samples
        // either side of it. Edge faces see only the inside sample.
        let mut fx = Vec::with_capacity((nx + 1) * ny);
        for j in 0..ny { for i in 0..=nx {
            let v = (0..s).map(|r| {
                let y = j * s + r;
                let l = if i > 0 { Some(at(i * s - 1, y)) } else { None };
                let rr = if i < nx { Some(at(i * s, y)) } else { None };
                l.max(rr).unwrap()
            }).collect();
            fx.push(Curve::from_samples(v, kf));
        }}
        let mut fy = Vec::with_capacity(nx * (ny + 1));
        for j in 0..=ny { for i in 0..nx {
            let v = (0..s).map(|r| {
                let x = i * s + r;
                let l = if j > 0 { Some(at(x, j * s - 1)) } else { None };
                let rr = if j < ny { Some(at(x, j * s)) } else { None };
                l.max(rr).unwrap()
            }).collect();
            fy.push(Curve::from_samples(v, kf));
        }}
        let n = nx * ny;
        Grid {
            nx, ny, dx, k, kf, n_milli: 35, cells, fx, fy,
            m: vec![0; n], dead: vec![0; n], ux: vec![0; (nx + 1) * ny], uy: vec![0; nx * (ny + 1)],
            open: Open::default(), ghost: None, books: Books::default(), rain_owed: 0,
            eta: vec![0; n], fx_m: vec![0; (nx + 1) * ny], fy_m: vec![0; nx * (ny + 1)],
            scale: vec![None; n], stats: Stats::default(),
            advect: true, energy_contraction: false, qf_x: vec![0; (nx + 1) * ny], qf_y: vec![0; nx * (ny + 1)], adv_x: vec![0; (nx + 1) * ny], adv_y: vec![0; nx * (ny + 1)], umax: 0,
            pools: None, fxb: None, fyb: None, ntab: None, n2c: vec![0; n], lift_small: false, mass_shift: 0,
        }
    }

    /// Sets the grid's mass unit to 2^`shift` µg (call before any water,
    /// dead storage or pools are set). A column of `dx`² holds at most
    /// i64::MAX units: with µg (shift 0) that is about 55 m of water at
    /// 409.6 m and 3.4 m at 1 638.4 m. `unit_for` gives the smallest shift
    /// for a wanted depth. The strip area must be a whole number of units
    /// per µm, so the stage curve stays exact.
    pub fn with_mass_unit(mut self, shift: u32) -> Grid {
        assert!(self.m.iter().all(|&m| m == 0) && self.dead.iter().all(|&d| d == 0) && self.pools.is_none(), "set the mass unit before any water");
        let a = self.dx * self.dx / self.cells[0].weight(self.cells[0].z.len());
        assert!(a % (1i64 << shift) == 0, "strip area {a} mm² is not a whole number of 2^{shift} µg units per µm");
        self.mass_shift = shift;
        self
    }

    /// The smallest power-of-two unit (µg) with which a column of side `dx`
    /// mm can hold `depth_um` of water in an i64.
    pub fn unit_for(dx: i64, depth_um: i64) -> u32 {
        let need = dx as i128 * dx as i128 * depth_um as i128;
        let mut s = 0;
        while (i64::MAX as i128) << s < need { s += 1 }
        s
    }

    /// µg in `v` mass units.
    #[inline]
    pub fn ug(&self, v: i128) -> i128 { v << self.mass_shift }

    /// Mass units per µm of water over a whole column (dx² mm² × 1 µm = dx² µg).
    #[inline]
    pub fn col_area(&self) -> i64 { (self.dx * self.dx) >> self.mass_shift }

    /// Level-pool lakes from a depression tree of the lattice the grid was
    /// built from (`s×s` samples of `sample_area` mm² per column). Replaces
    /// any dead storage; call `settle_pools` once after setting the water.
    pub fn with_pools(mut self, tree: std::sync::Arc<pools::Tree>, s: usize, sample_area: i64) -> Grid {
        let a = self.area_units(sample_area);
        self.pools = Some(Box::new(pools::Pools::new(tree, self.nx, self.ny, s, a)));
        self.dead.iter_mut().for_each(|d| *d = 0);
        self
    }

    /// Level pools only for lakes of at least `min_full` µm·samples (full
    /// volume); smaller hollows are dead storage per column, as in WO5.
    pub fn with_pools_min(self, tree: &pools::Tree, min_full: i64, s: usize, sample_area: i64) -> Grid {
        let hold = tree.small_hold(min_full, self.nx, self.ny, s, self.area_units(sample_area));
        let mut g = self.with_pools(std::sync::Arc::new(tree.keep_large(min_full)), s, sample_area);
        g.pools.as_mut().unwrap().hold = hold;
        g
    }

    /// A sample's area (mm²) in mass units per µm; must be whole.
    fn area_units(&self, sample_area: i64) -> i64 {
        assert!(sample_area % (1i64 << self.mass_shift) == 0, "sample area {sample_area} mm² is not a whole number of mass units per µm");
        sample_area >> self.mass_shift
    }

    /// Each column's conveyance from its fine ground (`subgrid::Fine::tables`).
    pub fn with_subgrid(mut self, t: Vec<Vec<(i64, i64)>>) -> Grid {
        assert_eq!(t.len(), self.nx * self.ny);
        self.ntab = Some(t);
        self
    }

    /// Lets the pools take what they hold of the columns' water (after the
    /// water is set by hand; `step` does this every step).
    pub fn settle_pools(&mut self) {
        if let Some(p) = self.pools.as_mut() {
            let t = std::time::Instant::now();
            p.settle(&mut self.m, &mut self.dead);
            p.nanos += t.elapsed().as_nanos();
        }
    }

    /// Starts the pools from the water standing on each lattice sample
    /// (`depth`, µm, the lattice the grid and its tree were built from);
    /// `m` must already hold each column's water.
    pub fn init_pools(&mut self, depth: &[i64]) {
        if let Some(p) = self.pools.as_mut() { p.init(depth, &mut self.m, &mut self.dead) }
    }

    /// Removes water from a column (evaporation, soaking), booked as outflow.
    pub fn take(&mut self, c: usize, m: i64) { let t = m.min(self.m[c]); self.m[c] -= t; self.books.outflow += t as i128 }

    /// Face sills taken from spill paths. For each column, the height its
    /// water must rise to before it reaches each of its samples: a
    /// priority-flood on the ground from the column's lowest body (its
    /// samples whose `fill` level is the column's lowest). A face's sill at
    /// each sample row, seen from one side, is the higher of the ground either
    /// side and that side's spill-path height, so water crosses only once
    /// the column's level could reach the crossing.
    pub fn with_spill_sills(mut self, ground: &[i64], fill: &[i64], s: usize) -> Grid {
        use std::cmp::Reverse;
        use std::collections::BinaryHeap;
        let (nx, ny) = (self.nx, self.ny);
        let w = nx * s;
        let mut p = vec![i64::MAX; ground.len()];
        for j in 0..ny { for i in 0..nx {
            let idx = |k: usize| (j * s + k / s) * w + i * s + k % s;
            let lowf = (0..s * s).map(|k| fill[idx(k)]).min().unwrap();
            let mut heap = BinaryHeap::new();
            for k in 0..s * s { if fill[idx(k)] == lowf { p[idx(k)] = ground[idx(k)]; heap.push(Reverse((ground[idx(k)], k))) } }
            while let Some(Reverse((h, k))) = heap.pop() {
                if h > p[idx(k)] { continue }
                let (x, y) = ((k % s) as i64, (k / s) as i64);
                for (dx, dy) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
                    let (qx, qy) = (x + dx, y + dy);
                    if qx < 0 || qy < 0 || qx >= s as i64 || qy >= s as i64 { continue }
                    let q = qy as usize * s + qx as usize;
                    let f = ground[idx(q)].max(h);
                    if f < p[idx(q)] { p[idx(q)] = f; heap.push(Reverse((f, q))) }
                }
            }
        }}
        let kf = self.kf;
        let prof = |a: Option<usize>, b: Option<usize>, from_a: bool| -> i64 {
            let g = a.map(|q| ground[q]).max(b.map(|q| ground[q])).unwrap();
            let side = if from_a { a.or(b) } else { b.or(a) };
            g.max(p[side.unwrap()])
        };
        let (mut fa, mut fb) = (Vec::with_capacity((nx + 1) * ny), Vec::with_capacity((nx + 1) * ny));
        for j in 0..ny { for i in 0..=nx {
            let pts = |r: usize| { let y = j * s + r; (if i > 0 { Some(y * w + i * s - 1) } else { None }, if i < nx { Some(y * w + i * s) } else { None }) };
            fa.push(Curve::from_samples((0..s).map(|r| { let (a, b) = pts(r); prof(a, b, true) }).collect(), kf));
            fb.push(Curve::from_samples((0..s).map(|r| { let (a, b) = pts(r); prof(a, b, false) }).collect(), kf));
        }}
        let (mut ga, mut gb) = (Vec::with_capacity(nx * (ny + 1)), Vec::with_capacity(nx * (ny + 1)));
        for j in 0..=ny { for i in 0..nx {
            let pts = |r: usize| { let x = i * s + r; (if j > 0 { Some((j * s - 1) * w + x) } else { None }, if j < ny { Some(j * s * w + x) } else { None }) };
            ga.push(Curve::from_samples((0..s).map(|r| { let (a, b) = pts(r); prof(a, b, true) }).collect(), kf));
            gb.push(Curve::from_samples((0..s).map(|r| { let (a, b) = pts(r); prof(a, b, false) }).collect(), kf));
        }}
        self.fx = fa; self.fy = ga; self.fxb = Some(fb); self.fyb = Some(gb);
        self
    }

    /// Face sills no lower than the column the water comes from (WO8). A
    /// column's water can't stand below its lowest strip, so seen from that
    /// column a face's strips are raised to it; each face then uses its
    /// upwind side's profile (as with `with_spill_sills`). With a full curve
    /// (one strip per sample) the lowest strip is the lowest sample, which no
    /// sill is below, so nothing changes; with quantile strips on a slope the
    /// downhill face's lowest strips sit below the column's lowest strip, and
    /// without this the face is wet to that depth as soon as the column holds
    /// any water at all.
    pub fn with_floor_sills(mut self) -> Grid {
        let (nx, ny) = (self.nx, self.ny);
        let floor = |f: &Curve, z0: Option<i64>| -> Curve {
            let z: Vec<i64> = f.z.iter().map(|&v| z0.map_or(v, |z0| v.max(z0))).collect();
            let mut p = vec![0; z.len() + 1];
            for i in 0..z.len() { p[i + 1] = p[i] + z[i] }
            Curve { z, p, w: None }
        };
        let z0 = |c: usize| self.cells[c].z[0];
        let base_x = self.fxb.clone().unwrap_or_else(|| self.fx.clone());
        let base_y = self.fyb.clone().unwrap_or_else(|| self.fy.clone());
        let (mut fa, mut fb) = (Vec::with_capacity(self.fx.len()), Vec::with_capacity(self.fx.len()));
        for j in 0..ny { for i in 0..=nx {
            let k = j * (nx + 1) + i;
            fa.push(floor(&self.fx[k], (i > 0).then(|| z0(j * nx + i - 1))));
            fb.push(floor(&base_x[k], (i < nx).then(|| z0(j * nx + i))));
        }}
        let (mut ga, mut gb) = (Vec::with_capacity(self.fy.len()), Vec::with_capacity(self.fy.len()));
        for j in 0..=ny { for i in 0..nx {
            let k = j * nx + i;
            ga.push(floor(&self.fy[k], (j > 0).then(|| z0((j - 1) * nx + i))));
            gb.push(floor(&base_y[k], (j < ny).then(|| z0(j * nx + i))));
        }}
        self.fx = fa; self.fy = ga; self.fxb = Some(fb); self.fyb = Some(gb);
        self
    }

    /// Derives each column's depression storage from its own ground samples:
    /// a priority-flood (Barnes et al. 2014) fills every hollow to the height
    /// where it would spill over the column's edge. The volume filled becomes
    /// dead storage: only water above it may leave the column.
    /// `sample_area` is mm² per sample.
    pub fn with_dead_storage(mut self, samples: &[i64], s: usize, sample_area: i64) -> Grid {
        use std::cmp::Reverse;
        use std::collections::BinaryHeap;
        let w = self.nx * s;
        for j in 0..self.ny { for i in 0..self.nx {
            let z: Vec<i64> = (0..s * s).map(|k| samples[(j * s + k / s) * w + i * s + k % s]).collect();
            let mut fill = vec![i64::MAX; s * s];
            let mut heap = BinaryHeap::new();
            for k in 0..s * s {
                let (x, y) = (k % s, k / s);
                if x == 0 || y == 0 || x == s - 1 || y == s - 1 { fill[k] = z[k]; heap.push(Reverse((z[k], k))) }
            }
            while let Some(Reverse((h, k))) = heap.pop() {
                if h > fill[k] { continue }
                let (x, y) = ((k % s) as i64, (k / s) as i64);
                for (dx, dy) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
                    let (nx, ny) = (x + dx, y + dy);
                    if nx < 0 || ny < 0 || nx >= s as i64 || ny >= s as i64 { continue }
                    let n = ny as usize * s + nx as usize;
                    let f = z[n].max(h);
                    if f < fill[n] { fill[n] = f; heap.push(Reverse((f, n))) }
                }
            }
            let c = j * self.nx + i;
            self.dead[c] = ((fill.iter().zip(&z).map(|(f, z)| f - z).sum::<i64>() as i128 * sample_area as i128) >> self.mass_shift) as i64;
        }}
        self
    }

    /// Counts the water held below the ground's spill surface
    /// (`terrain::fill_to_spill`) as dead storage: water in a closed hollow
    /// can't leave it by flowing, only by spilling once the hollow is full
    /// (or by evaporating or soaking in). The stage curves stay on the real
    /// ground, so a full lake keeps its whole depth for carrying what flows
    /// into it, and passes on whatever arrives above its spill level.
    /// `fill` and `ground` are the lattice the grid was built from;
    /// `sample_area` is mm² per sample.
    pub fn with_dead_below_spill(mut self, fill: &[i64], ground: &[i64], s: usize, sample_area: i64) -> Grid {
        let w = self.nx * s;
        for j in 0..self.ny { for i in 0..self.nx {
            let mut d = 0;
            for yy in 0..s { for xx in 0..s { let p = (j * s + yy) * w + i * s + xx; d += fill[p] - ground[p] } }
            self.dead[j * self.nx + i] = ((d as i128 * sample_area as i128) >> self.mass_shift) as i64;
        }}
        self
    }

    /// Area of one strip of a column, mm².
    #[inline]
    pub fn strip_area(&self) -> i64 { (self.dx * self.dx / self.cells[0].weight(self.cells[0].z.len())) >> self.mass_shift }

    /// Water mass that puts a column's surface at `eta` (mass units).
    pub fn mass_at(&self, c: usize, eta: i64) -> i64 {
        let (_, sum) = self.cells[c].wet(eta);
        (sum as i128 * self.strip_area() as i128) as i64
    }

    /// The surface level a mass gives (µm): the inverse of `mass_at`, rounded down.
    pub fn stage(&self, c: usize) -> i64 { stage_of(&self.cells[c], self.strip_area(), self.m[c] - self.lift(c)) }

    /// Water that doesn't count in the level: the small hollows' (with `lift_small`).
    #[inline]
    pub fn lift(&self, c: usize) -> i64 { if self.lift_small { self.pools.as_ref().map_or(0, |p| p.small[c]) } else { 0 } }

    pub fn total(&self) -> i128 { self.m.iter().map(|&m| m as i128).sum() }

    /// Total + what left − what came in: constant if the books are exact.
    pub fn ledger(&self) -> i128 { self.total() + self.books.outflow - self.books.rain - self.books.inflow }

    pub fn first_negative(&self) -> Option<usize> { self.m.iter().position(|&m| m < 0) }

    /// Deepest water above any strip, µm (sets the time step).
    pub fn max_depth(&self) -> i64 {
        (0..self.m.len()).into_par_iter().map(|c| if self.m[c] - self.lift(c) == 0 { 0 } else { self.stage(c) - self.cells[c].z[0] }).max().unwrap_or(0)
    }

    /// The longest stable step (ms) for the deepest water: dt = α·dx/√(g·h), α = 0.7.
    pub fn cfl_ms(&self) -> i64 {
        let h = self.max_depth().max(1_000);
        // √(g·h) in mm/s: g mm/s² · h µm / 1000 = mm²/s².
        let c = isqrt(G_MM * h / 1_000).max(1) + self.umax / 1_000;
        (700 * self.dx / c).max(1)
    }

    /// Adds rain at `mm_per_h` for `dt` ms to every column, exactly booked.
    pub fn rain(&mut self, um_per_h: i64, dt: i64) {
        // Per column: dx² mm² × µm/h × dt ms / 3.6e6 ms/h = µg (÷ the unit).
        self.rain_owed += self.col_area() as i128 * um_per_h as i128 * dt as i128;
        let give = (self.rain_owed / 3_600_000) as i64;
        if give > 0 {
            self.rain_owed -= give as i128 * 3_600_000;
            self.m.par_iter_mut().for_each(|m| *m += give);
            self.books.rain += give as i128 * self.m.len() as i128;
        }
    }

    /// Adds water to one column from outside the books' edge (a river's inflow).
    pub fn inject(&mut self, c: usize, m: i64) { self.m[c] += m; self.books.inflow += m as i128 }

    /// One step of `dt` ms.
    pub fn step(&mut self, dt: i64) {
        self.fluxes(dt);
        self.apply();
        self.settle_pools();
    }

    /// Computes this step's limited face masses into `fx_m`/`fy_m` (edge
    /// faces included) without moving anything.
    pub fn fluxes(&mut self, dt: i64) {
        let (nx, ny) = (self.nx, self.ny);
        let area = self.strip_area();
        let cells = &self.cells;
        let (m, dead) = (&self.m, &self.dead);
        let lift = if self.lift_small { self.pools.as_ref().map(|p| &p.small) } else { None };
        self.eta.par_iter_mut().enumerate().for_each(|(c, e)| *e = stage_of(&cells[c], area, m[c] - lift.map_or(0, |l| l[c])));
        let eta = &self.eta;
        let (dx, n2) = (self.dx, self.n_milli * self.n_milli);
        let wstrip = dx / self.kf as i64;
        let open = self.open;
        let shift = self.mass_shift;
        let none = [vec![], vec![], vec![], vec![]];
        let gh = self.ghost.as_ref().unwrap_or(&none);
        let g = |side: usize, k: usize| gh[side].get(k).copied().filter(|&v| v != i64::MIN);
        let (fx, fy) = (&self.fx, &self.fy);
        // With spill-path sills a face's profile is its upwind side's.
        let (fxb, fyb) = (self.fxb.as_ref(), self.fyb.as_ref());
        // Momentum advection (Stelling & Duinmeijer 2003, momentum
        // conservative): each face's discharge per unit of cell width from
        // its velocity and upwind depth; each column's q̄ and momentum flux
        // q̄·u* (u* from the upwind face); then each interior face's velocity
        // changes by −[Δ(q̄u*) − u·Δq̄]/(h̄·dx).
        if self.advect {
            let (ux, uy) = (&self.ux, &self.uy);
            self.qf_x.par_chunks_mut(nx + 1).enumerate().for_each(|(j, q)| for i in 1..nx {
                let k = j * (nx + 1) + i;
                let (el, er) = (eta[j * nx + i - 1], eta[j * nx + i]);
                q[i] = face_q(sel(fx, fxb, k, ux[k] < 0 || ux[k] == 0 && er > el), el, er, ux[k], wstrip, dx);
            });
            self.qf_y.par_chunks_mut(nx).enumerate().for_each(|(j, q)| if j > 0 && j < ny { for i in 0..nx {
                let k = j * nx + i;
                let (el, er) = (eta[(j - 1) * nx + i], eta[j * nx + i]);
                q[i] = face_q(sel(fy, fyb, k, uy[k] < 0 || uy[k] == 0 && er > el), el, er, uy[k], wstrip, dx);
            }});
            let (qx, qy) = (&self.qf_x, &self.qf_y);
            // A column's (q̄, q̄·u*) along x and along y.
            let col_x = |c: usize| -> (i128, i128) {
                let (i, j) = (c % nx, c / nx);
                let (a, b) = (j * (nx + 1) + i, j * (nx + 1) + i + 1);
                let qb = (qx[a] as i128 + qx[b] as i128) / 2;
                (qb, qb * if qb > 0 { ux[a] } else { ux[b] } as i128)
            };
            let col_y = |c: usize| -> (i128, i128) {
                let (i, j) = (c % nx, c / nx);
                let (a, b) = (j * nx + i, (j + 1) * nx + i);
                let qb = (qy[a] as i128 + qy[b] as i128) / 2;
                (qb, qb * if qb > 0 { uy[a] } else { uy[b] } as i128)
            };
            let adv = |f: &Curve, el: i64, er: i64, u: i64, (ql, fl): (i128, i128), (qr, fr): (i128, i128)| -> i64 {
                let (nw, _) = f.wet(el.max(er));
                if nw == 0 { return 0 }
                let hbar = (f.wet(el).1 + f.wet(er).1) / (2 * nw);
                if hbar < H_MIN { return 0 }
                (-(dt as i128) * ((fr - fl) - u as i128 * (qr - ql)) / (hbar as i128 * dx as i128)) as i64
            };
            // In a contraction (the flow speeds up into this face: the
            // upwind column's far face along the axis is slower, same sign)
            // conserve energy head instead (Stelling & Duinmeijer 2003, §2.3):
            // adv = −sign(u)·dt·(u² − up²)/(2·dx), upwind. An edge face counts as 0.
            let energy = self.energy_contraction;
            let econ = |a: i64, u: i64, up: i64| -> i64 {
                let (u, up) = (u as i128, up as i128);
                if !energy || u == 0 || up * u < 0 || u.abs() <= up.abs() { return a }
                (-u.signum() * dt as i128 * (u * u - up * up) / (2 * dx as i128 * 1_000_000)) as i64
            };
            self.adv_x.par_chunks_mut(nx + 1).enumerate().for_each(|(j, a)| for i in 1..nx {
                let k = j * (nx + 1) + i;
                let (el, er) = (eta[j * nx + i - 1], eta[j * nx + i]);
                let v = adv(sel(fx, fxb, k, er > el), el, er, ux[k], col_x(j * nx + i - 1), col_x(j * nx + i));
                let up = if ux[k] > 0 { if i > 1 { ux[k - 1] } else { 0 } } else if i + 1 < nx { ux[k + 1] } else { 0 };
                a[i] = econ(v, ux[k], up);
            });
            self.adv_y.par_chunks_mut(nx).enumerate().for_each(|(j, a)| if j > 0 && j < ny { for i in 0..nx {
                let k = j * nx + i;
                let (el, er) = (eta[(j - 1) * nx + i], eta[j * nx + i]);
                let v = adv(sel(fy, fyb, k, er > el), el, er, uy[k], col_y((j - 1) * nx + i), col_y(j * nx + i));
                let up = if uy[k] > 0 { if j > 1 { uy[k - nx] } else { 0 } } else if j + 1 < ny { uy[k + nx] } else { 0 };
                a[i] = econ(v, uy[k], up);
            }});
        }
        // Per-column n from the derived tables, at each column's level.
        if let Some(t) = &self.ntab {
            let n0 = self.n_milli;
            self.n2c.par_iter_mut().enumerate().for_each(|(c, v)| { let n = subgrid::n_at(&t[c], eta[c], n0, cells[c].z[0]); *v = n * n });
        }
        let n2c = self.ntab.as_ref().map(|_| &self.n2c);
        // A face's n²: its upwind (higher) column's.
        let nf = |a: Option<usize>, b: Option<usize>, plus: bool| -> i64 {
            match n2c { None => n2, Some(v) => { let c = if plus { b.or(a) } else { a.or(b) }; c.map_or(n2, |c| v[c]) } }
        };
        let (adx, ady) = (&self.adv_x, &self.adv_y);
        // Faces normal to x.
        self.ux.par_chunks_mut(nx + 1).zip(self.fx_m.par_chunks_mut(nx + 1)).enumerate().for_each(|(j, (u, f))| {
            for i in 0..=nx {
                let l = if i > 0 { Some(eta[j * nx + i - 1]) } else { g(0, j) };
                let r = if i < nx { Some(eta[j * nx + i]) } else { g(1, j) };
                let n2f = nf(if i > 0 { Some(j * nx + i - 1) } else { None }, if i < nx { Some(j * nx + i) } else { None }, r > l);
                let (o, mm) = face(sel(fx, fxb, j * (nx + 1) + i, r > l), l, r, u[i], adx[j * (nx + 1) + i], dt, dx, n2f, wstrip, i == 0 && open.x0 || i == nx && open.x1, shift);
                u[i] = o; f[i] = mm;
            }
        });
        self.uy.par_chunks_mut(nx).zip(self.fy_m.par_chunks_mut(nx)).enumerate().for_each(|(j, (u, f))| {
            for i in 0..nx {
                let l = if j > 0 { Some(eta[(j - 1) * nx + i]) } else { g(2, i) };
                let r = if j < ny { Some(eta[j * nx + i]) } else { g(3, i) };
                let n2f = nf(if j > 0 { Some((j - 1) * nx + i) } else { None }, if j < ny { Some(j * nx + i) } else { None }, r > l);
                let (o, mm) = face(sel(fy, fyb, j * nx + i, r > l), l, r, u[i], ady[j * nx + i], dt, dx, n2f, wstrip, j == 0 && open.y0 || j == ny && open.y1, shift);
                u[i] = o; f[i] = mm;
            }
        });
        self.umax = self.ux.par_iter().chain(self.uy.par_iter()).map(|u| u.abs()).max().unwrap_or(0);
        // Each column's outflow, and the scale if it exceeds its mass.
        let (fxm, fym) = (&self.fx_m, &self.fy_m);
        self.scale.par_iter_mut().enumerate().for_each(|(c, s)| {
            let (i, j) = (c % nx, c / nx);
            let out = (-fxm[j * (nx + 1) + i]).max(0) + fxm[j * (nx + 1) + i + 1].max(0)
                + (-fym[j * nx + i]).max(0) + fym[(j + 1) * nx + i].max(0);
            let live = (m[c] - dead[c]).max(0);
            *s = if out > live { Some((live, out)) } else { None };
        });
        let sc = &self.scale;
        self.stats.limited += sc.iter().filter(|s| s.is_some()).count() as u64;
        // Limit every face by its sender's scale (q too, so the push doesn't build).
        let lim = |f: &mut i64, q: &mut i64, from: Option<usize>| {
            if let Some(c) = from { if let Some((a, b)) = sc[c] {
                *f = (*f as i128 * a as i128 / b as i128) as i64;
                *q = (*q as i128 * a as i128 / b as i128) as i64;
            }}
        };
        self.fx_m.par_chunks_mut(nx + 1).zip(self.ux.par_chunks_mut(nx + 1)).enumerate().for_each(|(j, (f, q))| {
            for i in 0..=nx {
                let from = if f[i] > 0 { if i > 0 { Some(j * nx + i - 1) } else { None } } else if f[i] < 0 { if i < nx { Some(j * nx + i) } else { None } } else { None };
                lim(&mut f[i], &mut q[i], from);
            }
        });
        self.fy_m.par_chunks_mut(nx).zip(self.uy.par_chunks_mut(nx)).enumerate().for_each(|(j, (f, q))| {
            for i in 0..nx {
                let from = if f[i] > 0 { if j > 0 { Some((j - 1) * nx + i) } else { None } } else if f[i] < 0 { if j < ny { Some(j * nx + i) } else { None } } else { None };
                lim(&mut f[i], &mut q[i], from);
            }
        });
    }

    /// Moves what `fluxes` computed; edge faces are booked as outflow.
    pub fn apply(&mut self) {
        let (nx, ny) = (self.nx, self.ny);
        let (fxm, fym) = (&self.fx_m, &self.fy_m);
        self.m.par_iter_mut().enumerate().for_each(|(c, mc)| {
            let (i, j) = (c % nx, c / nx);
            *mc += fxm[j * (nx + 1) + i] - fxm[j * (nx + 1) + i + 1] + fym[j * nx + i] - fym[(j + 1) * nx + i];
        });
        // Edges.
        let mut out: i128 = 0;
        for j in 0..ny { out += (-fxm[j * (nx + 1)] + fxm[j * (nx + 1) + nx]) as i128 }
        for i in 0..nx { out += (-fym[i] + fym[ny * nx + i]) as i128 }
        self.books.outflow += out;
        if self.m.par_iter().any(|&m| m < 0) { self.stats.negative += 1 }
        self.stats.steps += 1;
        self.stats.cell_steps += (nx * ny) as u64;
    }

    /// Runs `ms` of game time in CFL-limited steps (deterministic: the step
    /// count follows from the integer state). Returns the steps taken.
    pub fn advance(&mut self, ms: i64, rain_um_per_h: i64) -> u64 {
        let mut left = ms;
        let mut n = 0;
        while left > 0 {
            let dt = self.cfl_ms().min(left);
            if rain_um_per_h > 0 { self.rain(rain_um_per_h, dt) }
            self.step(dt);
            left -= dt;
            n += 1;
        }
        n
    }

    /// Each column's n² (thousandths²) as the last step used it (derived tables; a diagnostic).
    pub fn n2_used(&self, c: usize) -> i64 { self.n2c[c] }

    /// A hash of the state (mass and discharge).
    pub fn hash(&self) -> u64 {
        let mut h = 0xcbf2_9ce4_8422_2325u64;
        for v in self.m.iter().chain(&self.ux).chain(&self.uy) { h = (h ^ *v as u64).wrapping_mul(0x100_0000_01b3) }
        h
    }

    /// Bytes of state per column, as stored here (i64 everywhere).
    pub fn bytes_per_cell(&self) -> usize {
        let n = (self.nx * self.ny) as f64;
        let curves = self.cells.iter().chain(&self.fx).chain(&self.fy).map(|c| (c.z.len() + c.p.len() + c.w.as_ref().map_or(0, |w| w.len())) * 8).sum::<usize>() as f64;
        ((self.m.len() + self.ux.len() + self.uy.len()) as f64 * 8.0 + curves) as usize / n as usize
    }
}

/// A face's sill profile: from the + side if that side is upwind and the
/// grid has spill-path sills, else the face's own.
#[inline]
fn sel<'a>(a: &'a [Curve], b: Option<&'a Vec<Curve>>, k: usize, plus: bool) -> &'a Curve {
    match b { Some(b) if plus => &b[k], _ => &a[k] }
}

/// Flow depth over a face's wet strips (µm), 0 if dry.
#[inline]
pub fn face_depth(f: &Curve, l: i64, r: i64) -> i64 {
    let (nw, sum) = f.wet(l.max(r));
    if nw == 0 { 0 } else { sum / nw }
}

#[inline]
pub fn stage_of(c: &Curve, area: i64, m: i64) -> i64 {
    // Volume when the surface is at strip n's height: area·(n·z[n] − P[n]).
    // The number of strips under water is the count of breakpoints at or below m.
    let k = c.z.len();
    // (graded strips: W(mid) in place of mid)
    let (mut lo, mut hi) = (1usize, k); // answer in 1..=k
    while lo < hi {
        let mid = (lo + hi + 1) / 2; // is strip mid−1's height reached?
        let v = area as i128 * (c.weight(mid) as i128 * c.z[mid - 1] as i128 - c.p[mid] as i128);
        if v <= m as i128 { lo = mid } else { hi = mid - 1 }
    }
    ((m as i128 + area as i128 * c.p[lo] as i128).div_euclid(area as i128 * c.weight(lo) as i128)) as i64
}

/// A face's discharge per unit of cell width (mm²/s): velocity × the
/// upwind side's depth over the face's wet strips × wet share of the face.
#[inline]
fn face_q(f: &Curve, el: i64, er: i64, u: i64, wstrip: i64, dx: i64) -> i64 {
    let up = if u > 0 { el } else if u < 0 { er } else { el.max(er) };
    let (nw, sum) = f.wet(up);
    if nw == 0 { return 0 }
    (u as i128 * sum as i128 * wstrip as i128 / (1_000_000 * dx as i128)) as i64
}

/// One face: returns the new velocity (µm/s) and the mass sent (mass units of 2^`shift` µg, + along
/// the axis). `l`/`r` are the surface levels either side (None outside the
/// grid). Velocity form (Stelling & Duinmeijer 2003):
/// u' = (u + adv + g·dt·(η_L − η_R)/dx) / (1 + g·dt·n²·|u| / h^(4/3)),
/// mass = u'·(upwind depth)·(wet width)·dt.
#[inline]
#[allow(clippy::too_many_arguments)]
fn face(f: &Curve, l: Option<i64>, r: Option<i64>, u: i64, adv: i64, dt: i64, dx: i64, n2: i64, wstrip: i64, open: bool, shift: u32) -> (i64, i64) {
    match (l, r) {
        (Some(el), Some(er)) => {
            let ef = el.max(er);
            let (nw, sum) = f.wet(ef);
            if nw == 0 || sum < H_MIN * nw { return (0, 0) }
            let h = sum / nw;
            // Gravity, µm/s.
            let a = G_MM as i128 * dt as i128 * (el - er) as i128 / (1_000 * dx as i128);
            // Friction: ÷(1 + g·dt·n²·|u|/h^(4/3)), in units of µm^(4/3)/100.
            let hh = h as i128 * icbrt(h * 1_000_000) as i128;
            let kk = 981 * dt as i128 * n2 as i128 * (u as i128).abs() / 10_000_000;
            let u2 = ((u as i128 + adv as i128 + a) * hh / (hh + kk)) as i64;
            // Mass from the upwind side's depth over its wet strips.
            let up = if u2 > 0 { el } else { er };
            let (nu, su) = f.wet(up);
            if nu == 0 { return (u2, 0) }
            (u2, (u2 as i128 * su as i128 * wstrip as i128 * dt as i128 / (1_000_000i128 << shift)) as i64)
        }
        // Edges: closed, or a free outfall at critical depth (outward only).
        (Some(e), None) | (None, Some(e)) => {
            if !open { return (0, 0) }
            let (nw, sum) = f.wet(e);
            if nw == 0 || sum < H_MIN * nw { return (0, 0) }
            let h = sum / nw;
            let uc = 1_000 * isqrt(G_MM * h / 1_000); // µm/s
            let sign = if l.is_some() { 1 } else { -1 };
            (sign * uc, sign * (uc as i128 * sum as i128 * wstrip as i128 * dt as i128 / (1_000_000i128 << shift)) as i64)
        }
        (None, None) => (0, 0),
    }
}

/// Checkpoints (WO14): a read-only addition. `save` writes every field of the
/// grid and `load` reads them back into a grid built the same way, so a long
/// run can resume after a restart bit for bit. Nothing here changes how the
/// grid computes. The sub-grid pools are not checkpointed: `save` refuses a
/// grid that has them.
impl Grid {
    pub fn save(&self, w: &mut Vec<u8>) {
        // Names every field: one added to `Grid` and not saved won't compile.
        let Grid { nx: _, ny: _, dx: _, k: _, kf: _, n_milli: _, cells: _, fx: _, fy: _, m: _, dead: _, ux: _, uy: _, open: _, ghost: _, books: _, rain_owed: _, eta: _, fx_m: _, fy_m: _, scale: _, stats: _, advect: _,
            // A run option, not state: not written (the format is unchanged); set by the caller after `load`.
            energy_contraction: _, qf_x: _, qf_y: _, adv_x: _, adv_y: _, umax: _, fxb: _, fyb: _, ntab: _, lift_small: _, n2c: _, mass_shift: _, pools: _ } = self;
        assert!(self.pools.is_none(), "checkpoint: sub-grid pools aren't saved");
        crate::ck::Ck::put(&self.nx, w);
        crate::ck::Ck::put(&self.ny, w);
        crate::ck::Ck::put(&self.dx, w);
        crate::ck::Ck::put(&self.k, w);
        crate::ck::Ck::put(&self.kf, w);
        crate::ck::Ck::put(&self.n_milli, w);
        crate::ck::Ck::put(&self.cells, w);
        crate::ck::Ck::put(&self.fx, w);
        crate::ck::Ck::put(&self.fy, w);
        crate::ck::Ck::put(&self.m, w);
        crate::ck::Ck::put(&self.dead, w);
        crate::ck::Ck::put(&self.ux, w);
        crate::ck::Ck::put(&self.uy, w);
        crate::ck::Ck::put(&self.open, w);
        crate::ck::Ck::put(&self.ghost, w);
        crate::ck::Ck::put(&self.books, w);
        crate::ck::Ck::put(&self.rain_owed, w);
        crate::ck::Ck::put(&self.eta, w);
        crate::ck::Ck::put(&self.fx_m, w);
        crate::ck::Ck::put(&self.fy_m, w);
        crate::ck::Ck::put(&self.scale, w);
        crate::ck::Ck::put(&self.stats, w);
        crate::ck::Ck::put(&self.advect, w);
        crate::ck::Ck::put(&self.qf_x, w);
        crate::ck::Ck::put(&self.qf_y, w);
        crate::ck::Ck::put(&self.adv_x, w);
        crate::ck::Ck::put(&self.adv_y, w);
        crate::ck::Ck::put(&self.umax, w);
        crate::ck::Ck::put(&self.fxb, w);
        crate::ck::Ck::put(&self.fyb, w);
        crate::ck::Ck::put(&self.ntab, w);
        crate::ck::Ck::put(&self.lift_small, w);
        crate::ck::Ck::put(&self.n2c, w);
        crate::ck::Ck::put(&self.mass_shift, w);
    }

    pub fn load(&mut self, r: &mut &[u8]) {
        assert!(self.pools.is_none(), "checkpoint: sub-grid pools aren't saved");
        crate::ck::Ck::take(&mut self.nx, r);
        crate::ck::Ck::take(&mut self.ny, r);
        crate::ck::Ck::take(&mut self.dx, r);
        crate::ck::Ck::take(&mut self.k, r);
        crate::ck::Ck::take(&mut self.kf, r);
        crate::ck::Ck::take(&mut self.n_milli, r);
        crate::ck::Ck::take(&mut self.cells, r);
        crate::ck::Ck::take(&mut self.fx, r);
        crate::ck::Ck::take(&mut self.fy, r);
        crate::ck::Ck::take(&mut self.m, r);
        crate::ck::Ck::take(&mut self.dead, r);
        crate::ck::Ck::take(&mut self.ux, r);
        crate::ck::Ck::take(&mut self.uy, r);
        crate::ck::Ck::take(&mut self.open, r);
        crate::ck::Ck::take(&mut self.ghost, r);
        crate::ck::Ck::take(&mut self.books, r);
        crate::ck::Ck::take(&mut self.rain_owed, r);
        crate::ck::Ck::take(&mut self.eta, r);
        crate::ck::Ck::take(&mut self.fx_m, r);
        crate::ck::Ck::take(&mut self.fy_m, r);
        crate::ck::Ck::take(&mut self.scale, r);
        crate::ck::Ck::take(&mut self.stats, r);
        crate::ck::Ck::take(&mut self.advect, r);
        crate::ck::Ck::take(&mut self.qf_x, r);
        crate::ck::Ck::take(&mut self.qf_y, r);
        crate::ck::Ck::take(&mut self.adv_x, r);
        crate::ck::Ck::take(&mut self.adv_y, r);
        crate::ck::Ck::take(&mut self.umax, r);
        crate::ck::Ck::take(&mut self.fxb, r);
        crate::ck::Ck::take(&mut self.fyb, r);
        crate::ck::Ck::take(&mut self.ntab, r);
        crate::ck::Ck::take(&mut self.lift_small, r);
        crate::ck::Ck::take(&mut self.n2c, r);
        crate::ck::Ck::take(&mut self.mass_shift, r);
    }
}

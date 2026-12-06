//! Spike: surface water as an integer, exactly-booked shallow-water layer.
//!
//! One model at every scale. Each column (cell of a 2-D grid of side `dx`)
//! stores **water mass** (µg, the only conserved quantity). Its surface level
//! is *derived* from that mass through the column's stage–volume curve: `k`
//! quantile heights of the ground inside it (sub-grid hypsometry, as in
//! CaMa-Flood). Each face carries a discharge per unit width `q` (mm²/s,
//! state, not booked) updated with the local-inertial form of the shallow
//! water equations (Bates, Horritt & Fewtrell 2010):
//!
//! ```text
//! q' = (q + g·h·dt·(η_L − η_R)/dx) / (1 + g·dt·n²·|q| / h^(7/3))
//! ```
//!
//! where `h` is the flow depth over the face's wet part, taken from the face's
//! own profile of `kf` quantile sill heights, and the face's width is its wet
//! share of `dx` (a sub-grid channel, as in Neal et al. 2012). At `k = kf = 1`
//! this is plain LISFLOOD-FP.
//!
//! Books: mass moves only as one integer per face per step, taken from one
//! column and given to the other, so the total is exact. A column never sends
//! more than it holds: if a column's outflows exceed its mass, each is scaled
//! by mass/outflow (rounded down), decided by the sending column alone, so the
//! result doesn't depend on order or threads. Nothing goes negative.
//!
//! Units: mass µg, heights µm, lengths mm, time ms, q mm²/s.
//! 1 mm² × 1 µm of water = 1 µg.

use rayon::prelude::*;

pub mod levels;
pub mod terrain;

/// g in mm/s².
pub const G_MM: i64 = 9_810;
/// Faces with less flow depth than this (µm) carry nothing.
pub const H_MIN: i64 = 100;

/// Integer cube root (floor).
pub fn icbrt(v: i64) -> i64 {
    if v <= 0 { return 0 }
    let mut x = (v as f64).cbrt() as i64; // a start only; corrected exactly below
    while x > 0 && (x as i128).pow(3) > v as i128 { x -= 1 }
    while ((x + 1) as i128).pow(3) <= v as i128 { x += 1 }
    x
}

/// Integer square root (floor).
pub fn isqrt(v: i64) -> i64 {
    if v <= 0 { return 0 }
    let mut x = (v as f64).sqrt() as i64;
    while x > 0 && (x as i128) * (x as i128) > v as i128 { x -= 1 }
    while ((x + 1) as i128) * ((x + 1) as i128) <= v as i128 { x += 1 }
    x
}

/// A sorted set of heights with prefix sums: a column's ground (stage–volume
/// curve) or a face's sill profile.
#[derive(Clone, Debug)]
pub struct Curve {
    pub z: Vec<i64>,
    pub p: Vec<i64>,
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
        Curve { z, p }
    }
    /// How many strips are below `eta`, and Σ(eta − z) over them (µm).
    #[inline]
    pub fn wet(&self, eta: i64) -> (i64, i64) {
        let n = self.z.partition_point(|&z| z < eta);
        (n as i64, n as i64 * eta - self.p[n])
    }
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
    /// Dead storage per column, µg: what the column's own closed hollows
    /// hold before any of it can flow out (see `with_dead_storage`). Only
    /// mass above this moves.
    pub dead: Vec<i64>,
    /// Discharge per unit width on faces, mm²/s (+ along the axis).
    pub qx: Vec<i64>,
    pub qy: Vec<i64>,
    pub open: Open,
    /// Ghost surface levels outside each edge face (a coarser level's water),
    /// `i64::MIN` for none: [x0 per row, x1 per row, y0 per column, y1 per column].
    pub ghost: Option<[Vec<i64>; 4]>,
    pub books: Books,
    /// Rain owed but not yet given, in µg·(3.6·10⁶) per column (exact remainder).
    rain_owed: i64,
    /// Scratch.
    pub eta: Vec<i64>,
    pub fx_m: Vec<i64>,
    pub fy_m: Vec<i64>,
    /// Per column: Some((live mass, outflow)) when its outflow must be scaled.
    scale: Vec<Option<(i64, i64)>>,
    pub stats: Stats,
}

#[derive(Copy, Clone, Debug, Default)]
pub struct Stats { pub steps: u64, pub cell_steps: u64, pub limited: u64, /// Steps after which some column was negative (must stay 0).
    pub negative: u64 }

impl Grid {
    /// Builds a grid from per-column ground samples (µm), `s×s` samples per
    /// column on a square lattice, so faces see the sample rows along them.
    /// `samples[(y·nx·s) + x]` for x in 0..nx·s, y in 0..ny·s.
    pub fn from_samples(nx: usize, ny: usize, s: usize, samples: &[i64], dx: i64, k: usize, kf: usize) -> Grid {
        let w = nx * s;
        assert_eq!(samples.len(), w * ny * s);
        let at = |x: usize, y: usize| samples[y * w + x];
        let mut cells = Vec::with_capacity(nx * ny);
        for j in 0..ny { for i in 0..nx {
            let mut v = Vec::with_capacity(s * s);
            for yy in 0..s { for xx in 0..s { v.push(at(i * s + xx, j * s + yy)) } }
            cells.push(Curve::from_samples(v, k));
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
            m: vec![0; n], dead: vec![0; n], qx: vec![0; (nx + 1) * ny], qy: vec![0; nx * (ny + 1)],
            open: Open::default(), ghost: None, books: Books::default(), rain_owed: 0,
            eta: vec![0; n], fx_m: vec![0; (nx + 1) * ny], fy_m: vec![0; nx * (ny + 1)],
            scale: vec![None; n], stats: Stats::default(),
        }
    }

    /// Derives each column's depression storage from its own ground samples:
    /// a priority-flood (Barnes et al. 2014) fills every hollow to the height
    /// where it would spill over the column's edge. The volume filled becomes
    /// dead storage, and the stage curve is rebuilt from the filled ground.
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
            self.dead[c] = fill.iter().zip(&z).map(|(f, z)| f - z).sum::<i64>() * sample_area;
            self.cells[c] = Curve::from_samples(fill, self.k);
        }}
        self
    }

    /// Area of one strip of a column, mm².
    #[inline]
    pub fn strip_area(&self) -> i64 { self.dx * self.dx / self.k as i64 }

    /// Water mass that puts a column's surface at `eta` (µg).
    pub fn mass_at(&self, c: usize, eta: i64) -> i64 {
        let (_, sum) = self.cells[c].wet(eta);
        sum * self.strip_area()
    }

    /// The surface level a mass gives (µm): the inverse of `mass_at`, rounded down.
    pub fn stage(&self, c: usize) -> i64 { stage_of(&self.cells[c], self.strip_area(), (self.m[c] - self.dead[c]).max(0)) }

    pub fn total(&self) -> i128 { self.m.iter().map(|&m| m as i128).sum() }

    /// Total + what left − what came in: constant if the books are exact.
    pub fn ledger(&self) -> i128 { self.total() + self.books.outflow - self.books.rain - self.books.inflow }

    pub fn first_negative(&self) -> Option<usize> { self.m.iter().position(|&m| m < 0) }

    /// Deepest water above any strip, µm (sets the time step).
    pub fn max_depth(&self) -> i64 {
        (0..self.m.len()).into_par_iter().map(|c| if self.m[c] == 0 { 0 } else { self.stage(c) - self.cells[c].z[0] }).max().unwrap_or(0)
    }

    /// The longest stable step (ms) for the deepest water: dt = α·dx/√(g·h), α = 0.7.
    pub fn cfl_ms(&self) -> i64 {
        let h = self.max_depth().max(1_000);
        // √(g·h) in mm/s: g mm/s² · h µm / 1000 = mm²/s².
        let c = isqrt(G_MM * h / 1_000).max(1);
        (700 * self.dx / c).max(1)
    }

    /// Adds rain at `mm_per_h` for `dt` ms to every column, exactly booked.
    pub fn rain(&mut self, um_per_h: i64, dt: i64) {
        // Per column: dx² mm² × µm/h × dt ms / 3.6e6 ms/h = µg.
        self.rain_owed += self.dx * self.dx * um_per_h * dt;
        let give = self.rain_owed / 3_600_000;
        if give > 0 {
            self.rain_owed -= give * 3_600_000;
            self.m.par_iter_mut().for_each(|m| *m += give);
            self.books.rain += give as i128 * self.m.len() as i128;
        }
    }

    /// Adds water to one column from outside the books' edge (a river's inflow).
    pub fn inject(&mut self, c: usize, m: i64) { self.m[c] += m; self.books.inflow += m as i128 }

    /// One step of `dt` ms.
    pub fn step(&mut self, dt: i64) { self.fluxes(dt); self.apply() }

    /// Computes this step's limited face masses into `fx_m`/`fy_m` (edge
    /// faces included) without moving anything.
    pub fn fluxes(&mut self, dt: i64) {
        let (nx, ny) = (self.nx, self.ny);
        let area = self.strip_area();
        let cells = &self.cells;
        let (m, dead) = (&self.m, &self.dead);
        self.eta.par_iter_mut().enumerate().for_each(|(c, e)| *e = stage_of(&cells[c], area, (m[c] - dead[c]).max(0)));
        let eta = &self.eta;
        let (dx, n2) = (self.dx, self.n_milli * self.n_milli);
        let wstrip = dx / self.kf as i64;
        let open = self.open;
        let none = [vec![], vec![], vec![], vec![]];
        let gh = self.ghost.as_ref().unwrap_or(&none);
        let g = |side: usize, k: usize| gh[side].get(k).copied().filter(|&v| v != i64::MIN);
        // Faces normal to x.
        let fx = &self.fx;
        self.qx.par_chunks_mut(nx + 1).zip(self.fx_m.par_chunks_mut(nx + 1)).enumerate().for_each(|(j, (q, f))| {
            for i in 0..=nx {
                let l = if i > 0 { Some(eta[j * nx + i - 1]) } else { g(0, j) };
                let r = if i < nx { Some(eta[j * nx + i]) } else { g(1, j) };
                let (o, mm) = face(&fx[j * (nx + 1) + i], l, r, q[i], dt, dx, n2, wstrip, i == 0 && open.x0 || i == nx && open.x1);
                q[i] = o; f[i] = mm;
            }
        });
        let fy = &self.fy;
        self.qy.par_chunks_mut(nx).zip(self.fy_m.par_chunks_mut(nx)).enumerate().for_each(|(j, (q, f))| {
            for i in 0..nx {
                let l = if j > 0 { Some(eta[(j - 1) * nx + i]) } else { g(2, i) };
                let r = if j < ny { Some(eta[j * nx + i]) } else { g(3, i) };
                let (o, mm) = face(&fy[j * nx + i], l, r, q[i], dt, dx, n2, wstrip, j == 0 && open.y0 || j == ny && open.y1);
                q[i] = o; f[i] = mm;
            }
        });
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
        self.fx_m.par_chunks_mut(nx + 1).zip(self.qx.par_chunks_mut(nx + 1)).enumerate().for_each(|(j, (f, q))| {
            for i in 0..=nx {
                let from = if f[i] > 0 { if i > 0 { Some(j * nx + i - 1) } else { None } } else if f[i] < 0 { if i < nx { Some(j * nx + i) } else { None } } else { None };
                lim(&mut f[i], &mut q[i], from);
            }
        });
        self.fy_m.par_chunks_mut(nx).zip(self.qy.par_chunks_mut(nx)).enumerate().for_each(|(j, (f, q))| {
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

    /// A hash of the state (mass and discharge).
    pub fn hash(&self) -> u64 {
        let mut h = 0xcbf2_9ce4_8422_2325u64;
        for v in self.m.iter().chain(&self.qx).chain(&self.qy) { h = (h ^ *v as u64).wrapping_mul(0x100_0000_01b3) }
        h
    }

    /// Bytes of state per column, as stored here (i64 everywhere).
    pub fn bytes_per_cell(&self) -> usize {
        let n = (self.nx * self.ny) as f64;
        let curves = self.cells.iter().chain(&self.fx).chain(&self.fy).map(|c| (c.z.len() + c.p.len()) * 8).sum::<usize>() as f64;
        ((self.m.len() + self.qx.len() + self.qy.len()) as f64 * 8.0 + curves) as usize / n as usize
    }
}

#[inline]
pub fn stage_of(c: &Curve, area: i64, m: i64) -> i64 {
    // Volume when the surface is at strip n's height: area·(n·z[n] − P[n]).
    // The number of strips under water is the count of breakpoints at or below m.
    let k = c.z.len();
    let (mut lo, mut hi) = (1usize, k); // answer in 1..=k
    while lo < hi {
        let mid = (lo + hi + 1) / 2; // is strip mid−1's height reached?
        let v = area as i128 * (mid as i128 * c.z[mid - 1] as i128 - c.p[mid] as i128);
        if v <= m as i128 { lo = mid } else { hi = mid - 1 }
    }
    let n = lo as i128;
    ((m as i128 + area as i128 * c.p[lo] as i128).div_euclid(area as i128 * n)) as i64
}

/// One face: returns the new discharge and the mass sent (+ along the axis).
/// `l`/`r` are the surface levels either side (None outside the grid).
#[inline]
#[allow(clippy::too_many_arguments)]
fn face(f: &Curve, l: Option<i64>, r: Option<i64>, q: i64, dt: i64, dx: i64, n2: i64, wstrip: i64, open: bool) -> (i64, i64) {
    match (l, r) {
        (Some(el), Some(er)) => {
            let ef = el.max(er);
            let (nw, sum) = f.wet(ef);
            if nw == 0 || sum < H_MIN * nw { return (0, 0) }
            let h = sum / nw;
            let w = nw * wstrip;
            // Gravity: g·h·dt·Δη/dx, mm²/s.
            let a = (G_MM as i128 * h as i128 * dt as i128 * (el - er) as i128 / (dx as i128 * 1_000_000_000)) as i128;
            // Friction: ÷(1 + g·dt·n²·|q|/h^(7/3)), in units of µm^(7/3)/100
            // (the cube root is taken to 1 % of a µm^⅓, so thin films aren't under-damped).
            let hh = h as i128 * h as i128 * icbrt(h * 1_000_000) as i128;
            let kk = 981 * dt as i128 * n2 as i128 * (q as i128).abs() / 10;
            let q2 = ((q as i128 + a) * hh / (hh + kk)) as i64;
            (q2, (q2 as i128 * w as i128 * dt as i128) as i64)
        }
        // Edges: closed, or a free outfall at critical depth (outward only).
        (Some(e), None) | (None, Some(e)) => {
            if !open { return (0, 0) }
            let (nw, sum) = f.wet(e);
            if nw == 0 || sum < H_MIN * nw { return (0, 0) }
            let h = sum / nw;
            let u = isqrt(G_MM * h / 1_000); // mm/s
            let qv = h * u / 1_000; // mm²/s
            let sign = if l.is_some() { 1 } else { -1 };
            (sign * qv, sign * (qv as i128 * (nw * wstrip) as i128 * dt as i128) as i64)
        }
        (None, None) => (0, 0),
    }
}

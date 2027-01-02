//! How a piece rings: the vibration modes of its own cells.
//!
//! Each 10 cm cell is one solid finite element (an eight-node brick with
//! Wilson's incompatible modes, which bends like a beam even one element
//! thick), with the engine's own density and Young's modulus. The piece's
//! lowest free vibrations come from K φ = ω² M φ, solved once per piece by
//! subspace iteration on a banded Cholesky factor.
//!
//! **Same on every machine.** A creature will hear these pitches, so they
//! may not depend on whose computer worked them out. The solve is in f64
//! but uses only + − × ÷ √, which IEEE 754 fixes to the last bit on every
//! target Rust has (no sin, exp or pow here: those come from each
//! platform's maths library), walks everything in one fixed order on one
//! thread, and what leaves this module is rounded to integers. The engine
//! rests its falling pieces on the same property of f32.

use crate::material::Material;

/// Cell side, m.
pub const H: f64 = fv_core::substance::CELL_MM as f64 / 1000.0;
/// Flexible modes kept per piece.
const KEEP: usize = 20;
/// Elements at most: a bigger piece is solved on cells twice the size (its
/// shape and size kept, its detail not), again until it fits.
pub const MAX_CELLS: usize = 48;

/// One cell of a piece: where (cells, from the piece's origin) and how much
/// of it is solid, 0 to 1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lump { pub at: [i32; 3], pub fill: f64 }

#[derive(Clone, Debug)]
pub struct Mode {
    /// Angular frequency, rad/s.
    pub omega: f64,
    /// Mass-normalised displacement at each node (m per √(kg)·m).
    pub phi: Vec<[f64; 3]>,
}

/// A piece's ringing: its modes, and the rigid-body numbers a blow needs.
#[derive(Clone, Debug)]
pub struct Ring {
    /// Corners of the elements, in m from the piece's origin.
    pub nodes: Vec<[f64; 3]>,
    pub modes: Vec<Mode>,
    pub mass: f64,
    /// Centre of mass, m from the piece's origin.
    pub com: [f64; 3],
    /// Inverse of the inertia tensor about the centre of mass.
    pub inv_inertia: [[f64; 3]; 3],
    /// Outer surface, m², and solid volume, m³.
    pub surface: f64,
    pub volume: f64,
    /// The axis its grain runs along (its longest).
    pub long: usize,
    /// The area of one cell seen from its smallest side, m².
    pub cell: f64,
    /// How thick it is beside its cells: a stick thinner than they are.
    pub slim: f64,
    /// How far its farthest corner is from its middle, m.
    pub reach: f64,
    /// How long a stretch of it each corner stands for, m.
    pub span: f64,
}

/// Corner k of an element: its offset in cells.
fn corner(k: usize) -> [i32; 3] { [(k & 1) as i32, (k >> 1 & 1) as i32, (k >> 2 & 1) as i32] }

/// The stiffness of an element with sides `h`: 24 × 24. Two by two by two
/// Gauss points; Wilson's three bubble functions condensed out.
fn element_stiffness(d: &[[f64; 6]; 6], h: [f64; 3]) -> Vec<f64> {
    const N: usize = 33;
    let mut k = vec![0.0; N * N];
    let g = 1.0 / 3f64.sqrt();
    let det = h[0] * h[1] * h[2] / 8.0;
    for gp in 0..8 {
        let s: [f64; 3] = core::array::from_fn(|a| if gp >> a & 1 == 1 { g } else { -g });
        // Gradients of the 8 corner functions and the 3 bubbles (1 − ξ²).
        let mut grad = [[0.0; 3]; 11];
        for (n, gr) in grad.iter_mut().enumerate().take(8) {
            let c = corner(n).map(|v| (2 * v - 1) as f64);
            for a in 0..3 {
                let (b, e) = ((a + 1) % 3, (a + 2) % 3);
                gr[a] = 0.125 * c[a] * (1.0 + c[b] * s[b]) * (1.0 + c[e] * s[e]) * 2.0 / h[a];
            }
        }
        for a in 0..3 { grad[8 + a][a] = -2.0 * s[a] * 2.0 / h[a] }
        // Strain–displacement, engineering shear: xx yy zz yz zx xy.
        let mut b = [[0.0; N]; 6];
        for (n, gr) in grad.iter().enumerate() {
            for a in 0..3 { b[a][3 * n + a] = gr[a] }
            b[3][3 * n + 1] = gr[2]; b[3][3 * n + 2] = gr[1];
            b[4][3 * n + 2] = gr[0]; b[4][3 * n] = gr[2];
            b[5][3 * n] = gr[1]; b[5][3 * n + 1] = gr[0];
        }
        let mut db = [[0.0; N]; 6];
        for i in 0..6 { for j in 0..N { let mut v = 0.0; for (q, row) in b.iter().enumerate() { v += d[i][q] * row[j] } db[i][j] = v } }
        for i in 0..N { for j in 0..N { let mut v = 0.0; for q in 0..6 { v += b[q][i] * db[q][j] } k[i * N + j] += v * det } }
    }
    // Condense the nine bubble unknowns out.
    for p in (24..N).rev() {
        let piv = k[p * N + p];
        for i in 0..p { let f = k[i * N + p] / piv; for j in 0..p { k[i * N + j] -= f * k[p * N + j] } }
    }
    let mut out = vec![0.0; 24 * 24];
    for i in 0..24 { for j in 0..24 { out[i * 24 + j] = 0.5 * (k[i * N + j] + k[j * N + i]) } }
    out
}

/// Invert a small symmetric positive matrix (Gauss–Jordan).
pub(crate) fn invert<const N: usize>(mut a: [[f64; N]; N]) -> [[f64; N]; N] {
    let mut inv = [[0.0; N]; N];
    for (i, r) in inv.iter_mut().enumerate() { r[i] = 1.0 }
    for p in 0..N {
        let piv = a[p][p];
        for j in 0..N { a[p][j] /= piv; inv[p][j] /= piv }
        for i in 0..N { if i != p {
            let f = a[i][p];
            for j in 0..N { a[i][j] -= f * a[p][j]; inv[i][j] -= f * inv[p][j] }
        } }
    }
    inv
}

/// Elasticity of the material with its grain (if it has one) along `grain`.
fn elasticity(m: &Material, grain: usize) -> [[f64; 6]; 6] {
    let (e, r) = (m.young, &m.grain);
    let mut s = [[0.0; 6]; 6];
    let along = |a: usize| if a == grain { e } else { e * r.across };
    for a in 0..3 { s[a][a] = 1.0 / along(a) }
    for a in 0..3 { for b in 0..3 { if a != b {
        // ν/E is symmetric: the grain's Poisson's ratio over its own E.
        s[a][b] = if a == grain || b == grain { -m.poisson / e } else { -r.poisson_across / (e * r.across) };
    } } }
    for k in 0..3 { s[3 + k][3 + k] = 1.0 / (e * if k == grain { r.shear_across } else { r.shear_along }) }
    invert(s)
}

/// Halve a piece's detail: cells twice the size, each as full as its eight.
fn coarser(cells: &[Lump]) -> Vec<Lump> {
    // (Nearly in order already: pieces list their cells row by row.)
    let mut v: Vec<Lump> = cells.iter().map(|c| Lump { at: c.at.map(|v| v.div_euclid(2)), fill: c.fill / 8.0 }).collect();
    v.sort_by_key(|c| c.at);
    v.dedup_by(|b, a| { let same = a.at == b.at; if same { a.fill += b.fill } same });
    v
}

impl Ring {
    /// The ringing of a piece of `cells`, all of one material. `None` for
    /// matter that doesn't ring (no stiffness, or no solid).
    pub fn of(cells: &[Lump], m: &Material) -> Option<Ring> { Ring::of_cells(cells, [H; 3], m) }

    /// The same for cells of any size, m: for pieces finer than the engine's.
    pub fn of_cells(cells: &[Lump], h: [f64; 3], m: &Material) -> Option<Ring> {
        let mut making = Making::new(cells, h, m, MAX_CELLS)?;
        while !making.go(&mut i64::MAX.clone()) {}
        Some(making.ring)
    }

    /// The lowest pitch, Hz.
    pub fn pitch(&self) -> f64 { self.modes.first().map_or(0.0, |m| m.omega / TAU) }
}

/// A piece's ringing as it is being worked out, a little at a time.
pub struct Making { pub ring: Ring, search: Search }

impl Making {
    /// Go on for about `work` multiplications; `true` once `ring` has its modes.
    pub fn go(&mut self, work: &mut i64) -> bool {
        if !self.search.go(work) { return false }
        if let Some(found) = self.search.found.take_if(|f| !f.is_empty()) {
            self.ring.modes = found.into_iter().map(|(l, v)| Mode { omega: l.sqrt(), phi: v.chunks_exact(3).map(|c| [c[0], c[1], c[2]]).collect() }).collect();
            self.search.found = Some(Vec::new());
        }
        true
    }

    /// Finish with what has been found so far, or little more: the lowest few
    /// notes are right and the rest rough, for a piece that lands too soon.
    pub fn hurry(mut self, work: &mut i64) -> Ring {
        self.search.span = (self.search.q.len() - self.search.free.min(self.search.q.len())).max(HURRIED);
        loop { let mut some = 20_000; let done = self.go(&mut some); *work -= 20_000 - some; if done { break } }
        self.ring
    }

    /// Start on a piece, on at most `most` elements.
    pub fn new(cells: &[Lump], mut h: [f64; 3], m: &Material, most: usize) -> Option<Making> {
        if cells.is_empty() || m.young <= 0.0 { return None }
        let mut cells = cells.to_vec();
        while cells.len() > most { cells = coarser(&cells); h = h.map(|v| v * 2.0) }
        cells.sort_unstable_by_key(|c| c.at);
        let ext: [f64; 3] = core::array::from_fn(|a| {
            let v = cells.iter().map(|c| c.at[a]);
            (v.clone().max().unwrap_or(0) - v.min().unwrap_or(0) + 1) as f64 * h[a]
        });
        // Grain runs along the longest side; nodes are numbered along it
        // too, which keeps the matrices' band narrow.
        let long = (1..3).fold(0, |best, a| if ext[a] > ext[best] * 1.000_001 { a } else { best });
        let (o1, o2) = ((long + 1) % 3, (long + 2) % 3);
        let mut index: std::collections::BTreeMap<[i32; 3], usize> = Default::default();
        for c in &cells { for k in 0..8 { let q = corner(k); let p = [c.at[0] + q[0], c.at[1] + q[1], c.at[2] + q[2]]; index.insert([p[long], p[o1], p[o2]], 0); } }
        let mut nodes = Vec::with_capacity(index.len());
        for (i, (p, slot)) in index.iter_mut().enumerate() {
            *slot = i;
            let mut q = [0.0; 3];
            q[long] = p[0] as f64 * h[long]; q[o1] = p[1] as f64 * h[o1]; q[o2] = p[2] as f64 * h[o2];
            nodes.push(q);
        }
        let n = nodes.len() * 3;
        let el: Vec<[usize; 8]> = cells.iter().map(|c| core::array::from_fn(|k| { let q = corner(k); let p = [c.at[0] + q[0], c.at[1] + q[1], c.at[2] + q[2]]; index[&[p[long], p[o1], p[o2]]] })).collect();
        let band = el.iter().map(|e| e.iter().max().unwrap_or(&0) - e.iter().min().unwrap_or(&0)).max().unwrap_or(0) * 3 + 3;

        // Lower band storage: a[i][j − i + band − 1], j ≤ i.
        let mut kk = vec![0.0; n * band];
        let mut mm = vec![0.0; n * band];
        let elastic = elasticity(m, long);
        let set: std::collections::BTreeSet<[i32; 3]> = cells.iter().map(|c| c.at).collect();
        let mut made: Vec<([f64; 3], Vec<f64>)> = Vec::new();
        let me = h[0] * h[1] * h[2] * m.density;
        let (mut mass, mut com) = (0.0, [0.0; 3]);
        for (c, e) in cells.iter().zip(&el) {
            // A part-filled cell is a thinner piece, not a spongy thick one:
            // it is narrower along the axes it stands alone on (a stick's
            // two, a board's one). Packed in on every side it is only
            // softer, as fill² (an open foam's law, Gibson and Ashby).
            let mut free = [false; 3];
            for (a, fr) in free.iter_mut().enumerate() { if a != long { *fr = [-1, 1].iter().all(|d| { let mut q = c.at; q[a] += d; !set.contains(&q) }) } }
            let (side, stiff) = match free.iter().filter(|f| **f).count() { 2 => (c.fill.sqrt(), 1.0), 1 => (c.fill, 1.0), _ => (1.0, c.fill * c.fill) };
            let dims: [f64; 3] = core::array::from_fn(|a| if free[a] { h[a] * side } else { h[a] });
            let made_at = match made.iter().position(|(d, _)| *d == dims) { Some(i) => i, None => { made.push((dims, element_stiffness(&elastic, dims))); made.len() - 1 } };
            let ke = &made[made_at].1;
            let w = c.fill * me;
            mass += w;
            for a in 0..3 { com[a] += w * (c.at[a] as f64 + 0.5) * h[a] }
            for i in 0..8 { for j in 0..8 {
                // Mean of the consistent and the lumped mass: their errors
                // in frequency are opposite, and nearly cancel.
                let mut consistent = w / 216.0;
                let (ci, cj) = (corner(i), corner(j));
                for a in 0..3 { consistent *= if ci[a] == cj[a] { 2.0 } else { 1.0 } }
                let mij = 0.5 * (consistent + if i == j { w / 8.0 } else { 0.0 });
                for a in 0..3 { for b in 0..3 {
                    let (r, s) = (e[i] * 3 + a, e[j] * 3 + b);
                    if s > r { continue }
                    let at = r * band + (s + band - 1 - r);
                    kk[at] += stiff * ke[(3 * i + a) * 24 + 3 * j + b];
                    if a == b { mm[at] += mij }
                } }
            } }
        }
        for v in com.iter_mut() { *v /= mass }
        // A line of part-filled cells is a stick thinner than they are.
        let line = cells.iter().all(|c| c.at[o1] == cells[0].at[o1] && c.at[o2] == cells[0].at[o2]);
        let slim = if line { (cells.iter().map(|c| c.fill).sum::<f64>() / cells.len() as f64).sqrt() } else { 1.0 };
        let thick = |a: usize| { let t = if a == long { h[a] } else { h[a] * slim }; t * t };
        let reach = nodes.iter().map(|n| { let r: [f64; 3] = core::array::from_fn(|a| n[a] - com[a]); dot(&r, &r) }).fold(0.0, f64::max).sqrt();
        let mut inertia = [[0.0; 3]; 3];
        for c in &cells {
            let w = c.fill * me;
            let r: [f64; 3] = core::array::from_fn(|a| (c.at[a] as f64 + 0.5) * h[a] - com[a]);
            let r2 = r[0] * r[0] + r[1] * r[1] + r[2] * r[2];
            for a in 0..3 { for b in 0..3 { inertia[a][b] += w * (if a == b { r2 + (thick((a + 1) % 3) + thick((a + 2) % 3)) / 12.0 } else { 0.0 } - r[a] * r[b]) } }
        }
        let mut surface = 0.0;
        for c in &cells { for a in 0..3 { for d in [-1, 1] { let mut q = c.at; q[a] += d; if !set.contains(&q) { surface += h[(a + 1) % 3] * h[(a + 2) % 3] * c.fill.sqrt() } } } }
        let volume = mass / m.density;

        let search = Search::new(kk, mm, n, band, &nodes.iter().map(|p| core::array::from_fn(|a| if a == long { p[a] - com[a] } else { (p[a] - com[a]) * slim })).collect::<Vec<_>>(), m);
        Some(Making { search, ring: Ring { nodes, modes: Vec::new(), mass, com, inv_inertia: invert(inertia), surface, volume, long, cell: (h[0] * h[1]).min(h[1] * h[2]).min(h[2] * h[0]), slim, reach, span: h[long] } })
    }
}

pub const TAU: f64 = 6.283_185_307_179_586;

/// y = A x for a symmetric matrix kept as its lower band.
fn mul(a: &[f64], n: usize, band: usize, x: &[f64], y: &mut [f64]) {
    y.fill(0.0);
    for i in 0..n {
        let from = (i + 1).saturating_sub(band);
        let row = &a[i * band..(i + 1) * band];
        let mut s = row[band - 1] * x[i];
        for j in from..i { let v = row[j + band - 1 - i]; s += v * x[j]; y[j] += v * x[i] }
        y[i] += s;
    }
}

/// Directions the search for the modes spans: with this many the lowest
/// [`KEEP`] come out to a part in a thousand or better (tests/modes.rs).
const SPAN: usize = 56;
/// The same for a piece in a hurry ([`Making::hurry`]).
const HURRIED: usize = 12;
/// Vectors carried along at once: as many as can share a pitch (a cube's
/// three ways of doing the same thing).
const BLOCK: usize = 3;

/// The lowest flexible modes of K φ = λ M φ, looked for a little at a time:
/// block Lanczos on (K + shift·M)⁻¹M, with the six free motions, which are
/// known, kept out of it (a piece whose cells are not all as full has no exact
/// way to turn free, and starts from those it nearly has). Every new direction is made square to all before it,
/// twice, so nothing depends on luck with rounding.
struct Search {
    n: usize,
    band: usize,
    k: Vec<f64>,
    m: Vec<f64>,
    shift: f64,
    /// K + shift·M, turned row by row into its Cholesky factor.
    l: Vec<f64>,
    rows: usize,
    /// The directions, and M times each; the first `free` are the free
    /// motions, the next `block` the ones the search starts from.
    free: usize,
    block: usize,
    q: Vec<Vec<f64>>,
    mq: Vec<Vec<f64>>,
    /// How many directions to look in, and whether no more are to be had (a
    /// small piece has few).
    span: usize,
    full: bool,
    /// Which directions have been worked on, and what that left: the operator
    /// as seen in them, SPAN square.
    done: usize,
    t: Vec<f64>,
    found: Option<Vec<(f64, Vec<f64>)>>,
}

impl Search {
    fn new(k: Vec<f64>, m: Vec<f64>, n: usize, band: usize, nodes: &[[f64; 3]], mat: &Material) -> Search {
        // About (2π·100 Hz)² scaled to the material's wave speed: well under
        // the first mode of anything a few metres long.
        let shift = mat.young / mat.density * 0.01;
        let l = k.iter().zip(&m).map(|(a, b)| a + shift * b).collect();
        let mut s = Search { n, band, k, m, shift, l, rows: 0, free: 0, block: BLOCK, q: Vec::new(), mq: Vec::new(), span: SPAN, full: false, done: 0, t: vec![0.0; SPAN * SPAN], found: None };
        // Three ways to slide and three to turn.
        let mut ways: Vec<Vec<f64>> = (0..3).map(|a| (0..n).map(|i| if i % 3 == a { 1.0 } else { 0.0 }).collect()).collect();
        for a in 0..3 { let (b, c) = ((a + 1) % 3, (a + 2) % 3); ways.push((0..n).map(|i| if i % 3 == b { -nodes[i / 3][c] } else if i % 3 == c { nodes[i / 3][b] } else { 0.0 }).collect()) }
        let mut stiff = Vec::new();
        for v in ways {
            let (mut kv, mut mv) = (vec![0.0; n], vec![0.0; n]);
            mul(&s.k, n, band, &v, &mut kv);
            mul(&s.m, n, band, &v, &mut mv);
            if dot(&v, &kv) < 1e-6 * shift * dot(&v, &mv) { if s.join(v) { s.free += 1 } } else { stiff.push(v) }
        }
        for v in stiff { if s.join(v) { s.block += 1 } }
        s
    }

    /// Add a direction, made square to the rest; `false` if there is nothing
    /// new in it.
    fn join(&mut self, mut v: Vec<f64>) -> bool {
        let mut y = vec![0.0; self.n];
        mul(&self.m, self.n, self.band, &v, &mut y);
        let was = dot(&v, &y);
        for _ in 0..2 {
            for (q, mq) in self.q.iter().zip(&self.mq) { let f = dot(mq, &v); for (v, q) in v.iter_mut().zip(q) { *v -= f * q } }
        }
        mul(&self.m, self.n, self.band, &v, &mut y);
        let is = dot(&v, &y);
        if !(is > was * 1e-20) { return false }
        let f = 1.0 / is.sqrt();
        for (v, y) in v.iter_mut().zip(y.iter_mut()) { *v *= f; *y *= f }
        self.q.push(v);
        self.mq.push(y);
        true
    }

    fn solve(&self, b: &mut [f64]) {
        let (n, band, l) = (self.n, self.band, &self.l);
        for i in 0..n {
            let from = (i + 1).saturating_sub(band);
            let row = &l[i * band + from + band - 1 - i..i * band + band];
            b[i] = (b[i] - dot(&row[..i - from], &b[from..i])) / row[i - from];
        }
        for i in (0..n).rev() {
            let from = (i + 1).saturating_sub(band);
            let row = &l[i * band + from + band - 1 - i..i * band + band];
            let v = b[i] / row[i - from];
            b[i] = v;
            for (b, r) in b[from..i].iter_mut().zip(row) { *b -= r * v }
        }
    }

    /// A fixed pseudo-random fill, to start from.
    fn any(&self, seed: usize) -> Vec<f64> {
        let mut v: Vec<f64> = (0..self.n).map(|i| (fv_core::rng::hash(0x6d6f_6465, seed as u64, i as u64, 7) >> 44) as f64 / 524_288.0 - 1.0).collect();
        let mut y = vec![0.0; self.n];
        mul(&self.m, self.n, self.band, &v, &mut y);
        self.solve(&mut y);
        v.copy_from_slice(&y);
        v
    }

    /// Go on for about `work` multiplications (but always some way); `true`
    /// once the modes are found.
    fn go(&mut self, work: &mut i64) -> bool {
        let (n, band) = (self.n, self.band);
        while self.found.is_none() {
            if self.rows < n {
                // Banded Cholesky, a row at a time.
                let i = self.rows;
                let from = (i + 1).saturating_sub(band);
                let (above, row) = self.l.split_at_mut(i * band);
                for j in from..=i {
                    let jf = (j + 1).saturating_sub(band).max(from);
                    let at = |r: usize, c: usize| c + band - 1 - r;
                    if j == i {
                        let mut s = row[band - 1];
                        for v in &row[at(i, from)..band - 1] { s -= v * v }
                        row[band - 1] = s.sqrt();
                    } else {
                        let other = &above[j * band..(j + 1) * band];
                        let s = row[at(i, j)] - dot(&row[at(i, jf)..at(i, j)], &other[at(j, jf)..band - 1]);
                        row[at(i, j)] = s / other[band - 1];
                    }
                }
                self.rows += 1;
                *work -= (band * band / 3) as i64;
            } else if self.q.len() < self.free + self.block && !self.full {
                let v = self.any(self.q.len());
                if !self.join(v) { self.full = true }
                *work -= (n * band * 5) as i64;
            } else if self.done + self.free < self.q.len() {
                // The operator on the next direction, seen in all so far, and
                // what is new in it.
                let d = self.done;
                let mut w = self.mq[self.free + d].clone();
                self.solve(&mut w);
                let have = self.q.len() - self.free;
                for i in 0..have { let v = dot(&self.mq[self.free + i], &w); self.t[i * SPAN + d] = v; self.t[d * SPAN + i] = v }
                *work -= (n * (5 * band + 5 * self.q.len())) as i64;
                self.done += 1;
                if have < self.span && !self.full && self.join(w.clone()) {
                    let i = have;
                    // (Its share of the new one, which by symmetry is all that
                    // links the two.)
                    let v = dot(&self.mq[self.free + i], &w);
                    self.t[i * SPAN + d] = v;
                    self.t[d * SPAN + i] = v;
                }
            } else {
                // What the operator does within those directions.
                let p = self.q.len() - self.free;
                // (Next to nothing solid in it: it doesn't ring.)
                if p == 0 { self.found = Some(Vec::new()); return true }
                let mut z: Vec<f64> = (0..p * p).map(|i| self.t[i / p * SPAN + i % p]).collect();
                let mut theta = vec![0.0; p];
                symmetric(&mut z, &mut theta, p);
                let mut order: Vec<usize> = (0..p).collect();
                order.sort_by(|&i, &j| theta[j].total_cmp(&theta[i]).then(i.cmp(&j)));
                self.found = Some(order.into_iter().take(KEEP).map(|c| (theta[c], c)).filter(|(t, _)| *t > 0.0).map(|(t, c)| {
                    let mut v = vec![0.0; n];
                    for i in 0..p { let f = z[i * p + c]; for (v, q) in v.iter_mut().zip(&self.q[self.free + i]) { *v += f * q } }
                    (1.0 / t - self.shift, v)
                }).filter(|(l, _)| *l > self.shift * 1e-3).collect());
                *work -= (p * p * p * 6 + KEEP * p * n) as i64;
            }
            if *work <= 0 { break }
        }
        self.found.is_some()
    }
}

/// All of a small symmetric matrix's eigenvalues (into `d`) and vectors (its
/// columns, over it): Householder to three diagonals, then QL (the classic
/// tred2 and tql2, Martin, Reinsch and Wilkinson 1968).
fn symmetric(a: &mut [f64], d: &mut [f64], n: usize) {
    let mut e = vec![0.0; n];
    for i in (1..n).rev() {
        let l = i;
        let mut h = 0.0;
        if l > 1 {
            let scale: f64 = (0..l).map(|k| a[i * n + k].abs()).sum();
            if scale == 0.0 { e[i] = a[i * n + l - 1] } else {
                for k in 0..l { a[i * n + k] /= scale; h += a[i * n + k] * a[i * n + k] }
                let f = a[i * n + l - 1];
                let g = if f >= 0.0 { -h.sqrt() } else { h.sqrt() };
                e[i] = scale * g;
                h -= f * g;
                a[i * n + l - 1] = f - g;
                let mut f = 0.0;
                for j in 0..l {
                    a[j * n + i] = a[i * n + j] / h;
                    let mut g = 0.0;
                    for k in 0..=j { g += a[j * n + k] * a[i * n + k] }
                    for k in j + 1..l { g += a[k * n + j] * a[i * n + k] }
                    e[j] = g / h;
                    f += e[j] * a[i * n + j];
                }
                let hh = f / (h + h);
                for j in 0..l {
                    let f = a[i * n + j];
                    let g = e[j] - hh * f;
                    e[j] = g;
                    for k in 0..=j { a[j * n + k] -= f * e[k] + g * a[i * n + k] }
                }
            }
        } else { e[i] = a[i * n + l - 1] }
        d[i] = h;
    }
    d[0] = 0.0;
    e[0] = 0.0;
    for i in 0..n {
        if d[i] != 0.0 {
            for j in 0..i {
                let mut g = 0.0;
                for k in 0..i { g += a[i * n + k] * a[k * n + j] }
                for k in 0..i { a[k * n + j] -= g * a[k * n + i] }
            }
        }
        d[i] = a[i * n + i];
        a[i * n + i] = 1.0;
        for j in 0..i { a[j * n + i] = 0.0; a[i * n + j] = 0.0 }
    }
    for i in 1..n { e[i - 1] = e[i] }
    e[n - 1] = 0.0;
    for l in 0..n {
        for _ in 0..60 {
            let mut m = l;
            while m + 1 < n { let dd = d[m].abs() + d[m + 1].abs(); if e[m].abs() <= f64::EPSILON * dd { break } m += 1 }
            if m == l { break }
            let mut g = (d[l + 1] - d[l]) / (2.0 * e[l]);
            let mut r = (g * g + 1.0).sqrt();
            g = d[m] - d[l] + e[l] / (g + if g >= 0.0 { r } else { -r });
            let (mut s, mut c, mut p) = (1.0, 1.0, 0.0);
            let mut cut = false;
            for i in (l..m).rev() {
                let (mut f, b) = (s * e[i], c * e[i]);
                r = (f * f + g * g).sqrt();
                e[i + 1] = r;
                if r == 0.0 { d[i + 1] -= p; e[m] = 0.0; cut = true; break }
                s = f / r;
                c = g / r;
                g = d[i + 1] - p;
                r = (d[i] - g) * s + 2.0 * c * b;
                p = s * r;
                d[i + 1] = g + p;
                g = c * r - b;
                for k in 0..n { f = a[k * n + i + 1]; let v = a[k * n + i]; a[k * n + i + 1] = s * v + c * f; a[k * n + i] = c * v - s * f }
            }
            if cut { continue }
            d[l] -= p;
            e[l] = g;
            e[m] = 0.0;
        }
    }
}

fn dot(a: &[f64], b: &[f64]) -> f64 { let mut s = 0.0; for (x, y) in a.iter().zip(b) { s += x * y } s }

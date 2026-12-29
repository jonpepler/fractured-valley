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
pub(crate) const MAX_CELLS: usize = 48;

/// One cell of a piece: where (cells, from the piece's origin) and how much
/// of it is solid, 0 to 1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lump { pub at: [i32; 3], pub fill: f64 }

/// Every corner of a piece's cells, m from its origin, each once.
pub(crate) fn corners(cells: &[Lump]) -> Vec<[f64; 3]> {
    let set: std::collections::BTreeSet<[i32; 3]> = cells.iter().flat_map(|c| (0..8).map(|k| { let q = corner(k); [c.at[0] + q[0], c.at[1] + q[1], c.at[2] + q[2]] })).collect();
    set.into_iter().map(|p| p.map(|v| v as f64 * H)).collect()
}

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
    let mut m: std::collections::BTreeMap<[i32; 3], f64> = Default::default();
    for c in cells { *m.entry(c.at.map(|v| v.div_euclid(2))).or_default() += c.fill / 8.0 }
    m.into_iter().map(|(at, fill)| Lump { at, fill }).collect()
}

impl Ring {
    /// The ringing of a piece of `cells`, all of one material. `None` for
    /// matter that doesn't ring (no stiffness, or no solid).
    pub fn of(cells: &[Lump], m: &Material) -> Option<Ring> { Ring::of_cells(cells, [H; 3], m) }

    /// The same for cells of any size, m: for pieces finer than the engine's.
    pub fn of_cells(cells: &[Lump], mut h: [f64; 3], m: &Material) -> Option<Ring> {
        if cells.is_empty() || m.young <= 0.0 { return None }
        let mut cells = cells.to_vec();
        while cells.len() > MAX_CELLS { cells = coarser(&cells); h = h.map(|v| v * 2.0) }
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

        let modes = lowest(&kk, &mm, n, band, m).into_iter().map(|(l, v)| Mode { omega: l.sqrt(), phi: v.chunks_exact(3).map(|c| [c[0], c[1], c[2]]).collect() }).collect();
        Some(Ring { nodes, modes, mass, com, inv_inertia: invert(inertia), surface, volume, long, cell: (h[0] * h[1]).min(h[1] * h[2]).min(h[2] * h[0]), slim, reach, span: h[long] })
    }

    /// The lowest pitch, Hz.
    pub fn pitch(&self) -> f64 { self.modes.first().map_or(0.0, |m| m.omega / TAU) }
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

/// The lowest flexible modes of K φ = λ M φ: subspace iteration, shifted so
/// the six free motions don't make K singular.
fn lowest(k: &[f64], m: &[f64], n: usize, band: usize, mat: &Material) -> Vec<(f64, Vec<f64>)> {
    let p = (KEEP + 6 + 8).min(n);
    let want = (KEEP + 6).min(n);
    // About (2π·100 Hz)² scaled to the material's wave speed: well under the
    // first mode of anything a few metres long.
    let shift = mat.young / mat.density * 0.01;
    // Banded Cholesky of K + shift·M.
    let mut l: Vec<f64> = k.iter().zip(m).map(|(a, b)| a + shift * b).collect();
    for i in 0..n {
        let from = (i + 1).saturating_sub(band);
        for j in from..=i {
            let jf = (j + 1).saturating_sub(band).max(from);
            let mut s = l[i * band + j + band - 1 - i];
            for q in jf..j { s -= l[i * band + q + band - 1 - i] * l[j * band + q + band - 1 - j] }
            l[i * band + j + band - 1 - i] = if i == j { s.sqrt() } else { s / l[j * band + band - 1] };
        }
    }
    let solve = |b: &mut [f64]| {
        for i in 0..n {
            let mut s = b[i];
            for j in (i + 1).saturating_sub(band)..i { s -= l[i * band + j + band - 1 - i] * b[j] }
            b[i] = s / l[i * band + band - 1];
        }
        for i in (0..n).rev() {
            let v = b[i] / l[i * band + band - 1];
            b[i] = v;
            for j in (i + 1).saturating_sub(band)..i { b[j] -= l[i * band + j + band - 1 - i] * v }
        }
    };
    // Starting vectors: a fixed pseudo-random fill.
    let mut x: Vec<Vec<f64>> = (0..p).map(|q| (0..n).map(|i| {
        let h = fv_core::rng::hash(0x6d6f_6465, q as u64, i as u64, 7);
        (h >> 44) as f64 / 524_288.0 - 1.0
    }).collect()).collect();
    let mut last = vec![0.0; want];
    let mut lam = vec![0.0; p];
    let mut y = vec![0.0; n];
    for _ in 0..40 {
        for v in x.iter_mut() { mul(m, n, band, v, &mut y); v.copy_from_slice(&y); solve(v) }
        // Rayleigh–Ritz in the subspace.
        let (mut a, mut b) = (vec![0.0; p * p], vec![0.0; p * p]);
        for i in 0..p {
            mul(k, n, band, &x[i], &mut y);
            for j in 0..=i { let s: f64 = dot(&y, &x[j]); a[i * p + j] = s; a[j * p + i] = s }
            mul(m, n, band, &x[i], &mut y);
            for j in 0..=i { let s: f64 = dot(&y, &x[j]); b[i * p + j] = s; b[j * p + i] = s }
        }
        let q = small(&mut a, &mut b, p, &mut lam);
        let mut z = vec![vec![0.0; n]; p];
        for (i, zi) in z.iter_mut().enumerate() { for (j, xj) in x.iter().enumerate() { let f = q[j * p + i]; for (zv, xv) in zi.iter_mut().zip(xj) { *zv += f * xv } } }
        x = z;
        let done = (0..want).all(|i| (lam[i] - last[i]).abs() <= 1e-7 * (lam[i].abs() + shift));
        last.copy_from_slice(&lam[..want]);
        if done { break }
    }
    // The six free motions sit at zero (to rounding); the rest ring.
    lam.into_iter().zip(x).take(want).filter(|(l, _)| *l > shift * 1e-3).take(KEEP).collect()
}

fn dot(a: &[f64], b: &[f64]) -> f64 { let mut s = 0.0; for (x, y) in a.iter().zip(b) { s += x * y } s }

/// All of A q = λ B q for a small dense pair: Cholesky of B, then cyclic
/// Jacobi. Returns the vectors (columns), λ ascending in `lam`.
fn small(a: &mut [f64], b: &mut [f64], p: usize, lam: &mut [f64]) -> Vec<f64> {
    for i in 0..p { for j in 0..=i {
        let mut s = b[i * p + j];
        for q in 0..j { s -= b[i * p + q] * b[j * p + q] }
        b[i * p + j] = if i == j { s.max(1e-300).sqrt() } else { s / b[j * p + j] };
    } }
    // C = L⁻¹ A L⁻ᵀ.
    for c in 0..p { for i in 0..p { let mut s = a[i * p + c]; for q in 0..i { s -= b[i * p + q] * a[q * p + c] } a[i * p + c] = s / b[i * p + i] } }
    for r in 0..p { for i in 0..p { let mut s = a[r * p + i]; for q in 0..i { s -= b[i * p + q] * a[r * p + q] } a[r * p + i] = s / b[i * p + i] } }
    let mut v = vec![0.0; p * p];
    for i in 0..p { v[i * p + i] = 1.0 }
    for _ in 0..30 {
        let (mut off, mut diag) = (0.0, 0.0);
        for i in 0..p { diag += a[i * p + i] * a[i * p + i]; for j in 0..i { off += a[i * p + j] * a[i * p + j] } }
        if off <= 1e-24 * diag { break }
        for i in 1..p { for j in 0..i {
            let apq = a[i * p + j];
            if apq == 0.0 { continue }
            let th = (a[j * p + j] - a[i * p + i]) / (2.0 * apq);
            let t = if th >= 0.0 { 1.0 } else { -1.0 } / (th.abs() + (th * th + 1.0).sqrt());
            let c = 1.0 / (t * t + 1.0).sqrt();
            let s = t * c;
            for q in 0..p { let (x, y) = (a[q * p + i], a[q * p + j]); a[q * p + i] = c * x - s * y; a[q * p + j] = s * x + c * y }
            for q in 0..p { let (x, y) = (a[i * p + q], a[j * p + q]); a[i * p + q] = c * x - s * y; a[j * p + q] = s * x + c * y }
            for q in 0..p { let (x, y) = (v[q * p + i], v[q * p + j]); v[q * p + i] = c * x - s * y; v[q * p + j] = s * x + c * y }
        } }
    }
    let mut order: Vec<usize> = (0..p).collect();
    order.sort_by(|&i, &j| a[i * p + i].total_cmp(&a[j * p + j]));
    // Back to the first basis: q = L⁻ᵀ v.
    let mut out = vec![0.0; p * p];
    for (c, &o) in order.iter().enumerate() {
        lam[c] = a[o * p + o];
        for i in (0..p).rev() { let mut s = v[i * p + o]; for q in i + 1..p { s -= b[q * p + i] * out[q * p + c] } out[i * p + c] = s / b[i * p + i] }
    }
    out
}

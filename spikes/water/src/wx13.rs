//! Work order 13: the measures a 409.6 m shower is gated on against the
//! same-area 102.4 m reference, and the summary file that stores them so
//! later gates compare without rerunning the reference.
//!
//! Everything here is reporting: it reads the model state and never
//! changes it, so it may use floating point.
//!
//! Summary file (`--save`), one record per line, integers unless noted:
//! - `grid dx_mm n nz`
//! - `onset first_cloud_ms first_rain_ms` (−1 if none)
//! - `rain t_ms v…`: rain landed so far per column, µg (row-major, n²), hourly and at the end
//! - `cwp t_ms v…`: cloud water path per column, µg (resolved `qc` only), hourly and at the end
//! - `cores t_ms count cells w…`: updraft cores at ~3 km (w > 1 m/s, 4-neighbour),
//!   with each core's peak w in mm/s, every simulated minute from 11:00
//! - `cloudprof t_ms zc_mm,cover_permille,qc_ppb …`: per level, the share of
//!   columns with q_c ≥ 0.01 g/kg and the mean q_c, hourly and at the end
//! - `cores4 t_ms count cells w…` and `cloudprof4 …`: the same on the w
//!   and cloud fields averaged onto 409.6 m blocks (runs finer than 409.6 m)
//! - `cost ns_per_cell_step us_per_km2_tick`

use crate::air3d::Air;
use std::io::Write;

/// Connected regions (4-neighbour) of w > `wmin` mm/s on the face nearest
/// `z_mm`: each core's cell count and peak w (mm/s).
pub fn cores(a: &Air, z_mm: i64, wmin: i64) -> Vec<(usize, i64)> {
    let (n, ny, nz) = (a.nx, a.ny, a.nz);
    let zf = face_near(a, z_mm);
    let w = |c: usize| a.w[c * (nz + 1) + zf];
    let up: Vec<bool> = (0..n * ny).map(|c| w(c) > wmin).collect();
    let mut seen = vec![false; n * ny];
    let mut out = Vec::new();
    for s in 0..n * ny {
        if !up[s] || seen[s] { continue }
        let (mut cells, mut peak) = (0usize, 0i64);
        let mut stack = vec![s];
        seen[s] = true;
        while let Some(c) = stack.pop() {
            cells += 1;
            peak = peak.max(w(c));
            let (x, y) = (c % n, c / n);
            let mut nb = |xx: usize, yy: usize| { let j = yy * n + xx; if up[j] && !seen[j] { seen[j] = true; stack.push(j) } };
            if x > 0 { nb(x - 1, y) }
            if x + 1 < n { nb(x + 1, y) }
            if y > 0 { nb(x, y - 1) }
            if y + 1 < ny { nb(x, y + 1) }
        }
        out.push((cells, peak));
    }
    out
}

/// As `cores`, on the w field averaged over blocks of f×f columns (so a
/// finer run is counted on a coarser run's grid): each core's block count
/// and peak block-mean w (mm/s).
pub fn cores_coarse(a: &Air, z_mm: i64, wmin: i64, f: usize) -> Vec<(usize, i64)> {
    if f <= 1 { return cores(a, z_mm, wmin) }
    let (n, nz) = (a.nx, a.nz);
    let m = n / f;
    let zf = face_near(a, z_mm);
    let mut wb = vec![0i64; m * m];
    for j in 0..m * f { for i in 0..m * f { wb[(j / f) * m + i / f] += a.w[(j * n + i) * (nz + 1) + zf] } }
    for v in wb.iter_mut() { *v /= (f * f) as i64 }
    regions(&wb, m, wmin)
}

/// Connected regions (4-neighbour) of an m² field over `wmin`: (cells, peak).
pub fn regions(w: &[i64], m: usize, wmin: i64) -> Vec<(usize, i64)> {
    let up: Vec<bool> = w.iter().map(|&v| v > wmin).collect();
    let mut seen = vec![false; m * m];
    let mut out = Vec::new();
    for s in 0..m * m {
        if !up[s] || seen[s] { continue }
        let (mut cells, mut peak) = (0usize, 0i64);
        let mut stack = vec![s];
        seen[s] = true;
        while let Some(c) = stack.pop() {
            cells += 1;
            peak = peak.max(w[c]);
            let (x, y) = (c % m, c / m);
            let mut nb = |j: usize| if up[j] && !seen[j] { seen[j] = true; stack.push(j) };
            if x > 0 { nb(c - 1) }
            if x + 1 < m { nb(c + 1) }
            if y > 0 { nb(c - m) }
            if y + 1 < m { nb(c + m) }
        }
        out.push((cells, peak));
    }
    out
}

/// As `cloud_profile`, on blocks of f×f columns (a block is cloudy if its
/// summed q_c is at least 0.01 g/kg of its summed air at that level).
pub fn cloud_profile_coarse(a: &Air, f: usize) -> Vec<(i64, i64, i64)> {
    if f <= 1 { return cloud_profile(a) }
    let (n, nz) = (a.nx, a.nz);
    let m = n / f;
    (0..nz).map(|z| {
        let (mut qcb, mut mb) = (vec![0i128; m * m], vec![0i128; m * m]);
        let (mut qc, mut mt) = (0i128, 0i128);
        for j in 0..m * f { for i in 0..m * f {
            let k = (j * n + i) * nz + z;
            if a.solid[k] || a.m[k] <= 0 { continue }
            let b = (j / f) * m + i / f;
            qcb[b] += a.qc[k] as i128; mb[b] += a.m[k] as i128;
            qc += a.qc[k] as i128; mt += a.m[k] as i128;
        }}
        let cnt = mb.iter().filter(|&&v| v > 0).count() as i64;
        let cov = (0..m * m).filter(|&b| mb[b] > 0 && qcb[b] * 100_000 >= mb[b]).count() as i64;
        (a.zc[z], if cnt > 0 { cov * 1000 / cnt } else { 0 }, if mt > 0 { (qc * 1_000_000_000 / mt) as i64 } else { 0 })
    }).collect()
}

/// Index of the w face nearest height `z_mm` (above the model's floor).
pub fn face_near(a: &Air, z_mm: i64) -> usize {
    let nz = a.nz;
    let mut zf = 1;
    let mut top = a.dz[0];
    while zf + 1 < nz && top < z_mm { top += a.dz[zf]; zf += 1 }
    // `top` is face zf's height, the first at or above z; take the one below
    // when it is nearer (409.6 m: 2.94 rather than 3.36 km for 3 km).
    if zf > 1 && z_mm - (top - a.dz[zf - 1]) < top - z_mm { zf - 1 } else { zf }
}

/// Resolved cloud water path per column, µg.
pub fn cwp(a: &Air) -> Vec<i64> {
    (0..a.nx * a.ny).map(|c| (0..a.nz).map(|z| a.qc[c * a.nz + z]).sum()).collect()
}

/// Per level: (zc mm, share of columns with q_c ≥ 0.01 g/kg in ‰, mean q_c ppb by mass).
pub fn cloud_profile(a: &Air) -> Vec<(i64, i64, i64)> {
    let (nc, nz) = (a.nx * a.ny, a.nz);
    (0..nz).map(|z| {
        let (mut cov, mut cnt, mut qc, mut m) = (0i64, 0i64, 0i128, 0i128);
        for c in 0..nc {
            let i = c * nz + z;
            if a.solid[i] || a.m[i] <= 0 { continue }
            cnt += 1;
            if a.qc[i] as i128 * 100_000 >= a.m[i] as i128 { cov += 1 }
            qc += a.qc[i] as i128;
            m += a.m[i] as i128;
        }
        (a.zc[z], if cnt > 0 { cov * 1000 / cnt } else { 0 }, if m > 0 { (qc * 1_000_000_000 / m) as i64 } else { 0 })
    }).collect()
}

/// Sub-grid cloud cover a viewer would see, per level: Sundqvist et al.
/// (1989)'s fraction from total-water relative humidity,
/// C = 1 − √((1 − RH) / (1 − RH_c)) above RH_c (‰), 1 where the cell holds
/// cloud. Returns (z mm, mean cover ‰, cells ≥ 50 % covered ‰). Reporting
/// and display only: nothing in the model reads it.
pub fn cloud_profile_rh(a: &Air, rhc: i64) -> Vec<(i64, i64, i64)> {
    let mo = a.moist.as_ref().unwrap();
    let (nc, nz) = (a.nx * a.ny, a.nz);
    (0..nz).map(|z| {
        let (mut sum, mut half, mut cnt) = (0i64, 0i64, 0i64);
        for c in 0..nc {
            let i = c * nz + z;
            if a.solid[i] || a.m[i] <= 0 { continue }
            cnt += 1;
            let f = cover_rh(a, mo, i, rhc);
            sum += f;
            if f >= 500 { half += 1 }
        }
        (a.zc[z], if cnt > 0 { sum / cnt } else { 0 }, if cnt > 0 { half * 1000 / cnt } else { 0 })
    }).collect()
}

/// One cell's sub-grid cover, ‰ (see `cloud_profile_rh`).
pub fn cover_rh(a: &Air, mo: &crate::moist3d::Moist, i: usize, rhc: i64) -> i64 {
    // WO14: the same formula as the function handed to fv-render (`cloudfrac`).
    if a.qc[i] as i128 * 100_000 >= a.m[i] as i128 { return 1000 }
    let (t, f) = mo.temp(a, i);
    let qs = (a.m[i] as i128 * mo.qsat(t, i % a.nz, f) as i128 / 1_000_000_000).max(1) as i64;
    crate::cloudfrac::cloud_cover_permille(a.q[i], a.qc[i], qs, rhc, i64::MAX)
}

/// Writes records of the summary file.
pub struct Saver { f: std::fs::File }

impl Saver {
    pub fn create(path: &str) -> Saver { Saver { f: std::fs::File::create(path).unwrap() } }
    pub fn line(&mut self, tag: &str, t: i64, vals: &[i64]) {
        let mut s = String::with_capacity(vals.len() * 8 + 32);
        s.push_str(tag);
        s.push(' ');
        s.push_str(&t.to_string());
        for v in vals { s.push(' '); s.push_str(&v.to_string()) }
        s.push('\n');
        self.f.write_all(s.as_bytes()).unwrap();
    }
    pub fn raw(&mut self, s: &str) { self.f.write_all(s.as_bytes()).unwrap(); self.f.write_all(b"\n").unwrap(); self.f.flush().unwrap() }
    pub fn flush(&mut self) { self.f.flush().unwrap() }
    /// Bytes written so far (WO14 checkpoints record it).
    pub fn len(&self) -> u64 { self.f.metadata().unwrap().len() }
    /// Reopens a summary to resume a run: cuts it back to `len` bytes, the
    /// length its checkpoint recorded, and appends from there.
    pub fn resume(path: &str, len: u64) -> Saver {
        use std::io::{Seek, SeekFrom};
        let mut f = std::fs::OpenOptions::new().write(true).open(path).unwrap();
        f.set_len(len).unwrap();
        f.seek(SeekFrom::End(0)).unwrap();
        Saver { f }
    }
}

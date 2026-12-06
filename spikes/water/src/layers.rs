//! Layered columns at 10 cm: water in rooms, caves and on upper floors.
//!
//! Each column is a list of **spans**: the open gaps between solid cells,
//! from a floor (the top of the solid below) to a ceiling (the bottom of the
//! solid above, or open sky). Each span holds its own water (µg), with a
//! level from its floor, never above its ceiling. Two spans in neighbouring
//! columns are **linked** where their open heights overlap: a doorway, a
//! cave mouth, the edge of a step. A link's sill is the higher of the two
//! floors and its lid the lower of the two ceilings.
//!
//! Every link carries a velocity, updated with the same law as the surface
//! layer (`crate::Grid`): gravity on the difference of levels, Manning
//! friction, and momentum advection in velocity form (Stelling & Duinmeijer
//! 2003). Mass moves as one integer per link per step, from the upwind
//! span's depth over the sill (cut at the lid).
//!
//! Books: every link debits one span and credits another. A span never
//! sends more than it holds, and never receives more than its room: each
//! link is scaled by the smaller of its sender's outflow scale and its
//! receiver's inflow scale, both decided per span, so the result is
//! independent of order and threads.
//!
//! Falling water needs nothing extra: water flowing off a floor's edge goes
//! over a link into a span below. A hole in a floor makes the two rooms one
//! span. Not modelled: pressure, so a span full to its ceiling pushes no
//! harder than its ceiling level (no siphons, no fountains).

use crate::{icbrt, G_MM, H_MIN};

#[derive(Clone, Copy, Debug)]
pub struct Span { pub col: usize, pub floor: i64, pub ceil: i64 }

#[derive(Clone, Copy, Debug)]
pub struct Link {
    /// The span on the −x (or −y) side, and the one on the + side.
    pub a: usize,
    pub b: usize,
    pub sill: i64,
    pub lid: i64,
    /// 0 for x, 1 for y.
    pub axis: u8,
}

pub const SKY: i64 = i64::MAX / 4;

pub struct Layered {
    pub nx: usize,
    pub ny: usize,
    /// Column side, mm.
    pub dx: i64,
    pub spans: Vec<Span>,
    /// The first span of each column (spans of column c are first[c]..first[c+1]), bottom up.
    pub first: Vec<usize>,
    pub links: Vec<Link>,
    /// Per span: links on its −x, +x, −y, +y sides.
    side: Vec<[Vec<usize>; 4]>,
    pub m: Vec<i64>,
    /// Velocity per link, µm/s, + from a to b.
    pub u: Vec<i64>,
    pub n_milli: i64,
    /// Rain and other water from outside the books, µg.
    pub added: i128,
    pub negative: u64,
    pub overfull: u64,
}

impl Layered {
    /// From solid occupancy: `solid(x, y, k)` for layer k of `nz`, each
    /// `dz` µm tall, starting at height `z0` µm. Above the top layer is sky.
    pub fn from_solid(nx: usize, ny: usize, nz: usize, dx: i64, dz: i64, z0: i64, solid: impl Fn(usize, usize, usize) -> bool) -> Layered {
        let mut spans = Vec::new();
        let mut first = Vec::with_capacity(nx * ny + 1);
        for c in 0..nx * ny {
            first.push(spans.len());
            let (x, y) = (c % nx, c / nx);
            let mut k = 0;
            while k < nz {
                if solid(x, y, k) { k += 1; continue }
                // An open run from k: its floor is the top of the solid below
                // (or the domain's bottom), its ceiling the next solid or sky.
                let floor = z0 + k as i64 * dz;
                let mut top = k;
                while top < nz && !solid(x, y, top) { top += 1 }
                let ceil = if top == nz { SKY } else { z0 + top as i64 * dz };
                // A run starting at the domain's bottom has no floor to stand on:
                // only runs with solid below hold water.
                if k > 0 { spans.push(Span { col: c, floor, ceil }) }
                k = top;
            }
        }
        first.push(spans.len());
        let mut links = Vec::new();
        for c in 0..nx * ny {
            let (x, y) = (c % nx, c / nx);
            for (axis, nb) in [(0u8, if x + 1 < nx { Some(c + 1) } else { None }), (1u8, if y + 1 < ny { Some(c + nx) } else { None })] {
                let Some(d) = nb else { continue };
                for a in first[c]..first[c + 1] { for b in first[d]..first[d + 1] {
                    let (sa, sb) = (spans[a], spans[b]);
                    let (sill, lid) = (sa.floor.max(sb.floor), sa.ceil.min(sb.ceil));
                    if lid > sill { links.push(Link { a, b, sill, lid, axis }) }
                }}
            }
        }
        let mut side = vec![[vec![], vec![], vec![], vec![]]; spans.len()];
        for (l, k) in links.iter().enumerate() {
            let o = 2 * k.axis as usize;
            side[k.a][o + 1].push(l);
            side[k.b][o].push(l);
        }
        let (ns, nl) = (spans.len(), links.len());
        Layered { nx, ny, dx, spans, first, links, side, m: vec![0; ns], u: vec![0; nl], n_milli: 35, added: 0, negative: 0, overfull: 0 }
    }

    pub fn area(&self) -> i64 { self.dx * self.dx }
    /// A span's capacity, µg (open sky: unlimited).
    pub fn cap(&self, s: usize) -> i64 { let p = self.spans[s]; if p.ceil >= SKY { i64::MAX } else { (p.ceil - p.floor) * self.area() } }
    /// A span's water level, µm, never above its ceiling.
    pub fn level(&self, s: usize) -> i64 { let p = self.spans[s]; (p.floor + self.m[s] / self.area()).min(p.ceil) }
    pub fn depth(&self, s: usize) -> i64 { self.level(s) - self.spans[s].floor }
    pub fn total(&self) -> i128 { self.m.iter().map(|&m| m as i128).sum() }
    /// The span of column (x, y) whose open gap holds height z, if any.
    pub fn span_at(&self, x: usize, y: usize, z: i64) -> Option<usize> {
        let c = y * self.nx + x;
        (self.first[c]..self.first[c + 1]).find(|&s| self.spans[s].floor <= z && z < self.spans[s].ceil)
    }
    /// The topmost span of a column if it is open to the sky.
    pub fn sky_span(&self, c: usize) -> Option<usize> {
        let (a, b) = (self.first[c], self.first[c + 1]);
        if b > a && self.spans[b - 1].ceil >= SKY { Some(b - 1) } else { None }
    }

    /// Adds water from outside the books' edge.
    pub fn add(&mut self, s: usize, m: i64) { self.m[s] += m; self.added += m as i128 }

    /// Rain on every column open to the sky, µm of water per column.
    pub fn rain(&mut self, um: i64) {
        let a = self.area();
        for c in 0..self.nx * self.ny { if let Some(s) = self.sky_span(c) { self.add(s, um * a) } }
    }

    /// Flow depth over a link given the two levels: the higher level, cut at
    /// the lid, above the sill.
    fn link_depth(&self, l: usize, la: i64, lb: i64) -> i64 { let k = self.links[l]; (la.max(lb).min(k.lid) - k.sill).max(0) }

    /// The stable step for the deepest water and fastest link, ms.
    pub fn cfl_ms(&self) -> i64 {
        let h = (0..self.spans.len()).map(|s| self.depth(s)).max().unwrap_or(0).max(1_000);
        let c = crate::isqrt(G_MM * h / 1_000).max(1) + self.u.iter().map(|u| u.abs()).max().unwrap_or(0) / 1_000;
        (700 * self.dx / c).max(1)
    }

    pub fn step(&mut self, dt: i64) {
        let ns = self.spans.len();
        let lv: Vec<i64> = (0..ns).map(|s| self.level(s)).collect();
        let dx = self.dx;
        let n2 = self.n_milli * self.n_milli;
        // Momentum advection: per span and axis, q̄ (mm²/s per cell width)
        // and q̄·u* from its links on that axis.
        let lq: Vec<i64> = (0..self.links.len()).map(|l| {
            let k = self.links[l];
            let u = self.u[l];
            let up = if u > 0 { lv[k.a] } else { lv[k.b] };
            let h = (up.min(k.lid) - k.sill).max(0);
            (u as i128 * h as i128 / 1_000_000) as i64
        }).collect();
        let col = |s: usize, axis: usize| -> (i128, i128) {
            let (mi, pl) = (&self.side[s][2 * axis], &self.side[s][2 * axis + 1]);
            let qm: i128 = mi.iter().map(|&l| lq[l] as i128).sum();
            let qp: i128 = pl.iter().map(|&l| lq[l] as i128).sum();
            let qb = (qm + qp) / 2;
            // u* from the upwind side: its links' velocities weighted by discharge.
            let ls = if qb > 0 { mi } else { pl };
            let (mut wq, mut wu) = (0i128, 0i128);
            for &l in ls { wq += (lq[l] as i128).abs(); wu += (lq[l] as i128).abs() * self.u[l] as i128 }
            let us = if wq > 0 { wu / wq } else { 0 };
            (qb, qb * us)
        };
        let colv: Vec<[(i128, i128); 2]> = (0..ns).map(|s| [col(s, 0), col(s, 1)]).collect();
        let n = self.links.len();
        let mut flux = vec![0i64; n];
        for l in 0..n {
            let k = self.links[l];
            let (la, lb) = (lv[k.a], lv[k.b]);
            let h = self.link_depth(l, la, lb);
            if h < H_MIN { self.u[l] = 0; continue }
            let axis = k.axis as usize;
            let (qa, fa) = colv[k.a][axis];
            let (qb, fb) = colv[k.b][axis];
            let hbar = ((la.min(k.lid) - k.sill).max(0) + (lb.min(k.lid) - k.sill).max(0)) / 2;
            let u = self.u[l];
            let adv = if hbar >= H_MIN { (-(dt as i128) * ((fb - fa) - u as i128 * (qb - qa)) / (hbar as i128 * dx as i128)) as i64 } else { 0 };
            let a = G_MM as i128 * dt as i128 * (la - lb) as i128 / (1_000 * dx as i128);
            let hh = h as i128 * icbrt(h * 1_000_000) as i128;
            let kk = 981 * dt as i128 * n2 as i128 * (u as i128).abs() / 10_000_000;
            let u2 = ((u as i128 + adv as i128 + a) * hh / (hh + kk)) as i64;
            let up = if u2 > 0 { la } else { lb };
            let hu = (up.min(k.lid) - k.sill).max(0);
            self.u[l] = u2;
            flux[l] = (u2 as i128 * hu as i128 * dx as i128 * dt as i128 / 1_000_000) as i64;
        }
        // Limits: a span's outflow ≤ its water; its inflow ≤ its room.
        let mut out = vec![0i64; ns];
        let mut inn = vec![0i64; ns];
        for (l, &f) in flux.iter().enumerate() {
            let k = self.links[l];
            if f > 0 { out[k.a] += f; inn[k.b] += f } else if f < 0 { out[k.b] -= f; inn[k.a] -= f }
        }
        let cap: Vec<i64> = (0..ns).map(|s| self.cap(s)).collect();
        // Each as a fraction (num, den): scale ≤ 1.
        let os: Vec<(i64, i64)> = (0..ns).map(|s| if out[s] > self.m[s] { (self.m[s], out[s]) } else { (1, 1) }).collect();
        let is: Vec<(i64, i64)> = (0..ns).map(|s| { let room = (cap[s] - self.m[s]).max(0); if cap[s] < i64::MAX && inn[s] > room { (room, inn[s]) } else { (1, 1) } }).collect();
        for l in 0..n {
            let f = flux[l];
            if f == 0 { continue }
            let k = self.links[l];
            let (from, to) = if f > 0 { (k.a, k.b) } else { (k.b, k.a) };
            let (a1, b1) = os[from];
            let (a2, b2) = is[to];
            // The smaller of the two fractions.
            let (a, b) = if (a1 as i128) * (b2 as i128) <= (a2 as i128) * (b1 as i128) { (a1, b1) } else { (a2, b2) };
            if b != 1 || a != 1 {
                flux[l] = (f as i128 * a as i128 / b as i128) as i64;
                self.u[l] = (self.u[l] as i128 * a as i128 / b as i128) as i64;
            }
        }
        for (l, &f) in flux.iter().enumerate() { let k = self.links[l]; self.m[k.a] -= f; self.m[k.b] += f }
        if self.m.iter().any(|&m| m < 0) { self.negative += 1 }
        if (0..ns).any(|s| self.m[s] > cap[s]) { self.overfull += 1 }
    }

    pub fn advance(&mut self, ms: i64) {
        let mut left = ms;
        while left > 0 { let dt = self.cfl_ms().min(left).min(50); self.step(dt); left -= dt }
    }
}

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
//! span.
//!
//! Pressure (`crate::pressure`, on by default): a full span's head is solved
//! so that water in it is incompressible, so full pipes pass water through,
//! push it up and siphon it over crests; air with no way out (a cave behind
//! a submerged tunnel) is incompressible too. Off, a full span pushes no
//! harder than its ceiling level (no siphons, no fountains), as before. The
//! receiver's limit counts what it passes on (inflow ≤ room + its limited
//! outflow, iterated to a fixed point), so a full span can carry flow.
//! Where the flow speeds up into a link the advection conserves energy head
//! (`energy_contraction`), so an opening passes √(2gh), not √(gh).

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
    /// Discharge coefficient of the opening, thousandths: 1000 (the default)
    /// is a rounded entrance with no extra loss; a sharp-edged hole is about
    /// 610 (USBR Water Measurement Manual, 3rd ed., 2001: 0.607–0.611). Below
    /// 1000 the link has a form loss K = 1/Cd² − 1, so it passes Cd·√(2gh).
    pub cd_milli: i64,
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
    pub(crate) side: Vec<[Vec<usize>; 4]>,
    pub m: Vec<i64>,
    /// Velocity per link, µm/s, + from a to b.
    pub u: Vec<i64>,
    pub n_milli: i64,
    /// Rain and other water from outside the books, µg.
    pub added: i128,
    pub negative: u64,
    pub overfull: u64,
    /// Solve for pressure over full spans and trapped air (`crate::pressure`).
    /// Off: a full span pushes no harder than its ceiling level.
    pub pressure: bool,
    /// Momentum advection (Stelling & Duinmeijer 2003); off: local inertial.
    pub advect: bool,
    /// Conserve energy head, not momentum, where the flow speeds up into a
    /// link (a contraction), as Stelling & Duinmeijer (2003) do.
    pub energy_contraction: bool,
    /// Each span's head last step, µm: the solved piezometric level over
    /// pressurised spans (above the ceiling when pushing, below it under
    /// suction), the water level elsewhere.
    pub head: Vec<i64>,
    /// Which spans were pressurised last step, and how their head changed
    /// over it (µm): the solve starts from head + that change.
    pub(crate) was_p: Vec<bool>,
    pub(crate) dhead: Vec<i64>,
    pub pstats: PStats,
}

/// A link's explicit part this step: velocity plus advection (µm/s), the
/// friction factor hh/(hh + kk), and the flow depth (µm; 0: dry, no flow).
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct LinkPre { pub uadv: i64, pub hh: i128, pub kk: i128, pub h: i64 }

/// Counters for the pressure solve, summed over steps.
#[derive(Clone, Copy, Debug, Default)]
pub struct PStats {
    pub steps: u64,
    /// Pressurised unknowns (a full span, or a pocket of trapped air), summed.
    pub nodes: u64,
    /// Spans in them, summed.
    pub p_spans: u64,
    /// Connected regions solved, sweeps over them, and unknown-updates (nodes × sweeps).
    pub regions: u64,
    pub sweeps: u64,
    pub node_sweeps: u64,
    pub max_sweeps: u64,
    /// Regions that stopped at the sweep cap instead of converging.
    pub capped: u64,
    /// Unknowns vented after a solve (air drawn in, or below vapour pressure), and re-solves for it.
    pub vented: u64,
    pub passes: u64,
    /// Trapped air pockets found, summed over steps.
    pub trapped: u64,
    /// Solved links the limiter had to cut, and the µg it cut: the solve's residual showing.
    pub cut_links: u64,
    pub cut_mass: i128,
    /// µg the solved links carried before limiting (to set the cuts against).
    pub p_flux: i128,
    /// Steps where the net limiter didn't settle and inflow ≤ room was used.
    pub strict: u64,
    /// Wall time inside the sweeps, ns (statistics only: changes no state).
    pub sweep_ns: u64,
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
                    if lid > sill { links.push(Link { a, b, sill, lid, axis, cd_milli: 1_000 }) }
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
        Layered {
            nx, ny, dx, spans, first, links, side, m: vec![0; ns], u: vec![0; nl], n_milli: 35, added: 0, negative: 0, overfull: 0,
            pressure: true, advect: true, energy_contraction: true, head: vec![0; ns], was_p: vec![false; ns], dhead: vec![0; ns], pstats: PStats::default(),
        }
    }

    pub fn area(&self) -> i64 { self.dx * self.dx }
    /// Sets a link's discharge coefficient (thousandths, 1..=1000): 610 for a
    /// sharp-edged opening, 1000 (the default) for a rounded one.
    pub fn set_link_cd(&mut self, l: usize, cd_milli: i64) {
        assert!((1..=1_000).contains(&cd_milli), "cd {cd_milli} out of 1..=1000");
        self.links[l].cd_milli = cd_milli;
    }
    /// A span's capacity, µg (open sky: unlimited).
    pub fn cap(&self, s: usize) -> i64 { let p = self.spans[s]; if p.ceil >= SKY { i64::MAX } else { (p.ceil - p.floor) * self.area() } }
    /// A span's water level, µm, never above its ceiling.
    pub fn level(&self, s: usize) -> i64 { let p = self.spans[s]; (p.floor + self.m[s] / self.area()).min(p.ceil) }
    pub fn depth(&self, s: usize) -> i64 { self.level(s) - self.spans[s].floor }
    /// Full to its ceiling (within `pressure::FULL_TOL`): no air left in it.
    /// Whether a span's head came from the pressure solve last step.
    pub fn pressurised(&self, s: usize) -> bool { self.was_p[s] }
    pub fn full(&self, s: usize) -> bool { let p = self.spans[s]; p.ceil < SKY && self.cap(s) - self.m[s] < crate::pressure::FULL_TOL * self.area() }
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
    pub(crate) fn link_depth(&self, l: usize, la: i64, lb: i64) -> i64 { let k = self.links[l]; (la.max(lb).min(k.lid) - k.sill).max(0) }

    /// The stable step for the deepest water and fastest link, ms.
    pub fn cfl_ms(&self) -> i64 {
        let h = (0..self.spans.len()).map(|s| self.depth(s)).max().unwrap_or(0).max(1_000);
        let c = crate::isqrt(G_MM * h / 1_000).max(1) + self.u.iter().map(|u| u.abs()).max().unwrap_or(0) / 1_000;
        (700 * self.dx / c).max(1)
    }

    pub fn step(&mut self, dt: i64) {
        let ns = self.spans.len();
        let n = self.links.len();
        let lv: Vec<i64> = (0..ns).map(|s| self.level(s)).collect();
        let dx = self.dx;
        let n2 = self.n_milli * self.n_milli;
        // Momentum advection: per span and axis, q̄ (mm²/s per cell width)
        // and q̄·u* from its links on that axis.
        let lq: Vec<i64> = (0..n).map(|l| {
            let k = self.links[l];
            let u = self.u[l];
            let up = if u > 0 { lv[k.a] } else { lv[k.b] };
            let h = (up.min(k.lid) - k.sill).max(0);
            (u as i128 * h as i128 / 1_000_000) as i64
        }).collect();
        // Per span and side: the discharge-weighted velocity of its links there.
        let uside = |s: usize, side: usize| -> i128 {
            let (mut wq, mut wu) = (0i128, 0i128);
            for &l in &self.side[s][side] { wq += (lq[l] as i128).abs(); wu += (lq[l] as i128).abs() * self.u[l] as i128 }
            if wq > 0 { wu / wq } else { 0 }
        };
        let col = |s: usize, axis: usize| -> (i128, i128) {
            let (mi, pl) = (&self.side[s][2 * axis], &self.side[s][2 * axis + 1]);
            let qm: i128 = mi.iter().map(|&l| lq[l] as i128).sum();
            let qp: i128 = pl.iter().map(|&l| lq[l] as i128).sum();
            let qb = (qm + qp) / 2;
            // u* from the upwind side: its links' velocities weighted by discharge.
            let us = uside(s, if qb > 0 { 2 * axis } else { 2 * axis + 1 });
            (qb, qb * us)
        };
        let colv: Vec<[(i128, i128); 2]> = (0..ns).map(|s| [col(s, 0), col(s, 1)]).collect();
        // Each link's explicit part: old velocity plus advection, and its
        // friction factor hh/(hh + kk); gravity comes next, from the levels
        // or, over full spans, from the solved heads.
        let mut pre = vec![LinkPre::default(); n];
        for l in 0..n {
            let k = self.links[l];
            let (la, lb) = (lv[k.a], lv[k.b]);
            let h = self.link_depth(l, la, lb);
            if h < H_MIN { continue }
            let axis = k.axis as usize;
            let u = self.u[l];
            let mut adv = 0i64;
            if self.advect {
                let (qa, fa) = colv[k.a][axis];
                let (qb, fb) = colv[k.b][axis];
                let hbar = ((la.min(k.lid) - k.sill).max(0) + (lb.min(k.lid) - k.sill).max(0)) / 2;
                if hbar >= H_MIN { adv = (-(dt as i128) * ((fb - fa) - u as i128 * (qb - qa)) / (hbar as i128 * dx as i128)) as i64 }
                // In a contraction (the flow speeds up into this link) conserve
                // energy head instead (Stelling & Duinmeijer 2003, §2.3):
                // u·∂u/∂x = ∂(u²/2)/∂x, upwind; the momentum-conservative form
                // gives u²/dx there instead of u²/(2·dx), a speed 1/√2 too low.
                if self.energy_contraction && u != 0 {
                    let up = if u > 0 { uside(k.a, 2 * axis) } else { uside(k.b, 2 * axis + 1) };
                    let u = u as i128;
                    if up * u >= 0 && u.abs() > up.abs() {
                        adv = (-u.signum() * dt as i128 * (u * u - up * up) / (2 * dx as i128 * 1_000_000)) as i64;
                    }
                }
            }
            let hh = h as i128 * icbrt(h * 1_000_000) as i128;
            let mut kk = 981 * dt as i128 * n2 as i128 * (u as i128).abs() / 10_000_000;
            // A sharp-edged opening's form loss K = 1/Cd² − 1 (thousandths),
            // implicit like the friction: du/dt = −K·u·|u|/(2·dx), i.e. a
            // factor 1/(1 + dt·K·|u|/(2·dx)), folded into kk as hh·dt·K·|u|/(2·dx)
            // (dt ms, u µm/s, dx mm: dt·|u|/dx carries 10⁻⁶). It sits in kk, so
            // it acts on full (pressurised) links too (`pressure::link_flux`).
            if k.cd_milli < 1_000 {
                let cd = k.cd_milli as i128;
                let k_milli = 1_000_000_000 / (cd * cd) - 1_000;
                kk += hh * dt as i128 * k_milli * (u as i128).abs() / (2 * dx as i128 * 1_000_000_000);
            }
            pre[l] = LinkPre { uadv: u + adv, hh, kk, h };
        }
        // Pressure: heads over full spans and trapped air (see `pressure`).
        let prev_p = self.was_p.clone();
        let (eta, implicit) = if self.pressure { crate::pressure::solve(self, &lv, &pre, dt) } else { (lv.iter().map(|&v| v << crate::pressure::HB).collect(), vec![None; n]) };
        let mut flux = vec![0i64; n];
        for l in 0..n {
            let p = pre[l];
            if p.h == 0 { self.u[l] = 0; continue }
            let k = self.links[l];
            if let Some(d) = implicit[l] {
                let (u2, f) = crate::pressure::link_flux(&p, d, dx, dt);
                self.u[l] = u2;
                flux[l] = f;
                continue;
            }
            let (la, lb) = (lv[k.a], lv[k.b]);
            let a = G_MM as i128 * dt as i128 * (la - lb) as i128 / (1_000 * dx as i128);
            let u2 = ((p.uadv as i128 + a) * p.hh / (p.hh + p.kk)) as i64;
            let up = if u2 > 0 { la } else { lb };
            let hu = (up.min(k.lid) - k.sill).max(0);
            self.u[l] = u2;
            flux[l] = (u2 as i128 * hu as i128 * dx as i128 * dt as i128 / 1_000_000) as i64;
        }
        // Limits: a span's outflow ≤ its water (the sender's scale), and what
        // it ends with ≤ its capacity (the receiver's scale), each a fraction
        // ≤ 1 per span; a link takes the smaller of its two.
        let mut out = vec![0i64; ns];
        let mut inn = vec![0i64; ns];
        for (l, &f) in flux.iter().enumerate() {
            let k = self.links[l];
            if f > 0 { out[k.a] += f; inn[k.b] += f } else if f < 0 { out[k.b] -= f; inn[k.a] -= f }
        }
        let cap: Vec<i64> = (0..ns).map(|s| self.cap(s)).collect();
        let os: Vec<(i64, i64)> = (0..ns).map(|s| if out[s] > self.m[s] { (self.m[s], out[s]) } else { (1, 1) }).collect();
        let min_frac = |(a1, b1): (i64, i64), (a2, b2): (i64, i64)| if (a1 as i128) * (b2 as i128) <= (a2 as i128) * (b1 as i128) { (a1, b1) } else { (a2, b2) };
        let ends = |l: usize| { let k = self.links[l]; if flux[l] > 0 { (k.a, k.b) } else { (k.b, k.a) } };
        // The receiver's room counts what it sends on (a full pipe passes
        // water through), as limited: iterate (Jacobi, so order-free) until no
        // scale changes; the scales only fall, so this ends. If it hasn't
        // after 64 rounds, fall back to inflow ≤ room, safe on its own.
        let mut is = vec![(1i64, 1i64); ns];
        let mut settled = false;
        for _ in 0..64 {
            let mut oact = vec![0i64; ns];
            for l in 0..n {
                if flux[l] == 0 { continue }
                let (from, to) = ends(l);
                let (a, b) = min_frac(os[from], is[to]);
                oact[from] += (flux[l].abs() as i128 * a as i128 / b as i128) as i64;
            }
            let mut changed = false;
            for s in 0..ns {
                if cap[s] == i64::MAX || inn[s] == 0 { continue }
                let allow = (cap[s] - self.m[s] + oact[s]).max(0);
                if allow < inn[s] {
                    let c = (allow, inn[s]);
                    if min_frac(c, is[s]) == c && c != is[s] { is[s] = c; changed = true }
                }
            }
            if !changed { settled = true; break }
        }
        if !settled {
            self.pstats.strict += 1;
            for s in 0..ns { let room = (cap[s] - self.m[s]).max(0); is[s] = if cap[s] < i64::MAX && inn[s] > room { (room, inn[s]) } else { (1, 1) } }
        }
        for l in 0..n {
            let f = flux[l];
            if f == 0 { continue }
            if implicit[l].is_some() { self.pstats.p_flux += f.abs() as i128 }
            let k = self.links[l];
            let (from, to) = if f > 0 { (k.a, k.b) } else { (k.b, k.a) };
            let (a, b) = min_frac(os[from], is[to]);
            if b != 1 || a != 1 {
                flux[l] = (f as i128 * a as i128 / b as i128) as i64;
                self.u[l] = (self.u[l] as i128 * a as i128 / b as i128) as i64;
                if implicit[l].is_some() && flux[l] != f { self.pstats.cut_links += 1; self.pstats.cut_mass += (f - flux[l]).abs() as i128 }
            }
        }
        for (l, &f) in flux.iter().enumerate() { let k = self.links[l]; self.m[k.a] -= f; self.m[k.b] += f }
        if self.m.iter().any(|&m| m < 0) { self.negative += 1 }
        if (0..ns).any(|s| self.m[s] > cap[s]) { self.overfull += 1 }
        for s in 0..ns {
            let h = eta[s] >> crate::pressure::HB;
            self.dhead[s] = if prev_p[s] && self.was_p[s] { h - self.head[s] } else { 0 };
            self.head[s] = h;
        }
        self.pstats.steps += 1;
    }

    pub fn advance(&mut self, ms: i64) {
        let mut left = ms;
        while left > 0 { let dt = self.cfl_ms().min(left).min(50); self.step(dt); left -= dt }
    }
}

//! Experiment (feature `wind-two-res`, research/fluid-audit-2026-11-29):
//! wind at two resolutions. A coarse flow on blocks of `COARSE` cells covers
//! the whole box; a fine flow on 2-cell blocks (today's) covers only a
//! window around activity (flame, fuel gas, hot or cold gas), regridded
//! every `REGRID` ticks. The window's edge faces take the coarse flow's
//! velocity, as a box side takes the wind (one-way nesting).
//!
//! The result is written into the sim's own `Flow` (2-cell blocks) every
//! tick, so diffusion, carrying and reactions run unchanged. Velocity isn't
//! booked, so the books hold whatever the wind is; only the fidelity can
//! change. With the window covering the whole box this is today's flow
//! exactly.
//!
//! Enabled per run with `FV_WIND2=1` (and `FV_WIND2_COARSE=4|8`, default 8).

use crate::flow::{bed_drag, Flow, FR, MAX_SPEED, PRESSURE_ROUNDS};
use crate::rng::hash;
use crate::world::{World, TICK};

const G: i64 = 9_807;

/// `f(i)` for i in 0..n, on worker threads with the `parallel` feature (each
/// value depends only on what the closure reads, so any split gives the same bits).
fn par_map<T: Send>(n: usize, f: impl Fn(usize) -> T + Sync) -> Vec<T> {
    #[cfg(feature = "parallel")]
    {
        use rayon::prelude::*;
        if crate::world::THREADS.load(core::sync::atomic::Ordering::Relaxed) != 1 { return (0..n).into_par_iter().with_min_len(64).map(&f).collect() }
    }
    (0..n).map(f).collect()
}
const KEEP: i64 = 245;
/// Ticks between regrids.
pub const REGRID: u64 = 10;
/// Gas this far from ambient tags a block, mK (`FV_WIND2_TAG_K`, default 5 K).
fn tag_dt() -> i64 { std::env::var("FV_WIND2_TAG_K").ok().and_then(|v| v.parse::<i64>().ok()).unwrap_or(5) * 1_000 }

/// A flow on blocks of `r` cells over a sub-box of the world (cells
/// `origin .. origin + r·n`).
#[derive(Clone, Debug)]
pub struct FlowR {
    pub r: usize,
    pub origin: [usize; 3],
    pub n: [usize; 3],
    pub vel: Vec<[i32; 3]>,
    pub pressure: Vec<i64>,
}

/// Where a window's edge faces get their velocity: the box's own edge rules
/// (wind at the sides, closed floor, free top), or a coarser flow.
pub struct Outer<'a> { pub wind: [i64; 2], pub coarse: Option<&'a FlowR>, pub world_n: [usize; 3] }

impl FlowR {
    pub fn new(r: usize, origin: [usize; 3], cells: [usize; 3]) -> FlowR {
        let n = [cells[0] / r, cells[1] / r, cells[2] / r];
        let len = n[0] * n[1] * n[2];
        FlowR { r, origin, n, vel: vec![[0; 3]; len], pressure: vec![0; len] }
    }
    #[inline]
    fn ci(&self, x: usize, y: usize, z: usize) -> usize { (z * self.n[1] + y) * self.n[0] + x }
    fn covers_box(&self, o: &Outer) -> bool { self.origin == [0, 0, 0] && (0..3).all(|k| self.n[k] * self.r == o.world_n[k]) }

    /// Velocity across the + face of block (x, y, z) along `axis` (block may
    /// be −1 or the last block: the window's edge).
    pub fn block_face(&self, o: &Outer, x: i64, y: i64, z: i64, axis: usize) -> i64 {
        let n = [self.n[0] as i64, self.n[1] as i64, self.n[2] as i64];
        let p = [x, y, z];
        if p[axis] < 0 || p[axis] >= n[axis] - 1 {
            // The face's cell coordinates (the + face of this cell along axis).
            let mut c = [0i64; 3];
            for k in 0..3 { c[k] = self.origin[k] as i64 + p[k].clamp(if k == axis { -1 } else { 0 }, n[k] - 1) * self.r as i64 + if k == axis { self.r as i64 - 1 } else { 0 } }
            let on_box = c[axis] < 0 || c[axis] >= o.world_n[axis] as i64 - 1;
            if on_box || o.coarse.is_none() {
                if axis == 2 {
                    if p[axis] < 0 { return 0 }
                    if on_box { return self.vel[self.ci(x as usize, y as usize, z as usize)][2] as i64 }
                }
                if on_box { return o.wind[axis] }
            }
            if p[axis] >= 0 && p[axis] < n[axis] - 1 { return self.vel[self.ci(x as usize, y as usize, z as usize)][axis] as i64 }
            return o.coarse.unwrap().cell_face(o, c[0], c[1], c[2], axis);
        }
        self.vel[self.ci(x as usize, y as usize, z as usize)][axis] as i64
    }

    /// The + face of cell (x, y, z) (world coordinates), as `Flow::face`.
    pub fn cell_face(&self, o: &Outer, x: i64, y: i64, z: i64, axis: usize) -> i64 {
        let r = self.r as i64;
        let p = [x - self.origin[0] as i64, y - self.origin[1] as i64, z - self.origin[2] as i64];
        let b = [p[0].div_euclid(r), p[1].div_euclid(r), p[2].div_euclid(r)];
        let k = (p[axis] + 1).rem_euclid(r);
        if k == 0 { return self.block_face(o, b[0], b[1], b[2], axis) }
        let mut lo = b;
        lo[axis] -= 1;
        (self.block_face(o, b[0], b[1], b[2], axis) * k + self.block_face(o, lo[0], lo[1], lo[2], axis) * (r - k)) / r
    }

    /// Whether this flow's window holds the + face of cell c along axis strictly inside.
    pub fn holds_face(&self, c: [i64; 3], axis: usize) -> bool {
        (0..3).all(|k| {
            let lo = self.origin[k] as i64;
            let hi = lo + (self.n[k] * self.r) as i64;
            if k == axis { c[k] >= lo && c[k] < hi - 1 } else { c[k] >= lo && c[k] < hi }
        })
    }

    /// One tick, exactly as `Flow::step` but on this window and block size.
    pub fn step(&mut self, w: &World, o: &Outer) {
        let r = self.r;
        let r3 = (r * r * r) as i64;
        let [cx, cy, cz] = self.n;
        let len = cx * cy * cz;
        let xyz: Vec<[usize; 3]> = (0..len).map(|i| [i % cx, i / cx % cy, i / (cx * cy)]).collect();
        let fresh: i64 = crate::substance::FRESH_AIR.iter().map(|m| m.0).sum();
        let block_face_mm2 = (r * r) as i64 * crate::substance::FACE_MM2;
        let gathered: Vec<(i64, bool, i64, i64)> = par_map(len, |i| { let [x, y, z] = xyz[i];
            let (mut sum, mut cnt, mut over, mut dr) = (0i64, 0i64, 0i64, 0i64);
            for d in 0..r3 as usize {
                let c = w.get(self.origin[0] + x * r + d % r, self.origin[1] + y * r + d / r % r, self.origin[2] + z * r + d / (r * r));
                if !c.permeable(&w.subs) { continue }
                dr += bed_drag(c, &w.subs);
                let t = c.gas_temperature().0.max(1);
                sum += t;
                cnt += 1;
                let ml = c.gas_volume_ml(&w.subs);
                let fits = crate::units::div_i128(fresh as i128 * ml as i128 * w.ambient.0 as i128, crate::substance::CELL_VOLUME_ML as i128 * t as i128) as i64;
                over += (c.gas_mass().0 - fits) * crate::substance::CELL_VOLUME_ML / fresh.max(1);
            }
            (if cnt > 0 { sum / cnt } else { w.ambient.0 }, cnt >= r3 / 2, over, dr / r3)
        });
        let temp: Vec<i64> = gathered.iter().map(|g| g.0).collect();
        let open: Vec<bool> = gathered.iter().map(|g| g.1).collect();
        let amb = w.ambient.0;
        self.vel = self.carried(o, &xyz);
        let forced: Vec<([i32; 3], [i64; 3])> = par_map(len, |i| {
            let [x, y, z] = xyz[i];
            let mut vel = self.vel[i];
            let mut give_face = [1_000i64; 3];
            for axis in 0..3 {
                let mut v = vel[axis] as i64 * KEEP / 256;
                let mut q = [x, y, z];
                q[axis] += 1;
                let up_ok = q[axis] < self.n[axis];
                let j = if up_ok { self.ci(q[0], q[1], q[2]) } else { i };
                if !(open[i] && up_ok && open[j]) { vel[axis] = 0; continue }
                let t = (temp[i] + temp[j]) / 2;
                if axis == 2 { v += G * (t - amb) / amb * TICK.0 / 1_000 }
                let hot = (t - amb).max(0) / 1_000;
                if hot > 20 {
                    // Seeded by the block's world position, so a window's blocks flicker as the whole box's would.
                    let gi = ((self.origin[2] / r + z) * (w.ny / r) + self.origin[1] / r + y) * (w.nx / r) + self.origin[0] / r + x;
                    let h = hash(w.seed, w.tick / 3, gi as u64, axis as u64);
                    v += ((h % 201) as i64 - 100) * hot.min(600) / 100;
                }
                let v = v.clamp(-MAX_SPEED, MAX_SPEED);
                let k = give(gathered[i].3 + gathered[j].3, v);
                vel[axis] = (v * k / 1_000) as i32;
                give_face[axis] = k;
            }
            (vel, give_face)
        });
        self.vel = forced.iter().map(|f| f.0).collect();
        let give_face: Vec<[i64; 3]> = forced.iter().map(|f| f.1).collect();
        let div: Vec<i64> = par_map(len, |i| { let [x, y, z] = xyz[i];
            if !open[i] { return 0 }
            let (xi, yi, zi) = (x as i64, y as i64, z as i64);
            let d = self.block_face(o, xi, yi, zi, 0) - self.block_face(o, xi - 1, yi, zi, 0)
                + self.block_face(o, xi, yi, zi, 1) - self.block_face(o, xi, yi - 1, zi, 1)
                + self.block_face(o, xi, yi, zi, 2) - self.block_face(o, xi, yi, zi - 1, 2);
            d - gathered[i].2 * 1_000_000 / (2 * TICK.0 * block_face_mm2)
        });
        // A window's floor above the box's floor is open like its sides.
        let floor_closed = self.origin[2] == 0;
        let mut p = core::mem::take(&mut self.pressure);
        if p.len() != len { p = vec![0; len] }
        for _ in 0..PRESSURE_ROUNDS {
            p = par_map(len, |i| { let [x, y, z] = xyz[i];
                if !open[i] { return 0 }
                let (mut sum, mut cnt) = (0i64, 0i64);
                for (axis, dx, dy, dz) in [(0usize, -1i64, 0i64, 0i64), (0, 1, 0, 0), (1, 0, -1, 0), (1, 0, 1, 0), (2, 0, 0, -1), (2, 0, 0, 1)] {
                    let (a, b, c) = (x as i64 + dx, y as i64 + dy, z as i64 + dz);
                    let inside = a >= 0 && b >= 0 && c >= 0 && (a as usize) < cx && (b as usize) < cy && (c as usize) < cz;
                    if !inside {
                        if c < 0 && floor_closed { continue }
                        cnt += 1_000;
                        continue;
                    }
                    let j = self.ci(a as usize, b as usize, c as usize);
                    if !open[j] { continue }
                    let k = if dx + dy + dz > 0 { give_face[i][axis] } else { give_face[j][axis] };
                    sum += p[j] * k;
                    cnt += k;
                }
                if cnt > 0 { (sum - div[i] * 1_000) / cnt } else { 0 }
            });
        }
        let top_is_box = self.origin[2] + cz * r >= o.world_n[2];
        self.vel = par_map(len, |i| { let [x, y, z] = xyz[i];
            let mut vel = self.vel[i];
            for axis in 0..3 {
                let mut q = [x, y, z];
                q[axis] += 1;
                if q[axis] >= self.n[axis] {
                    if axis == 2 && open[i] && top_is_box { vel[2] = (vel[2] as i64 + p[i]).clamp(-MAX_SPEED, MAX_SPEED) as i32 }
                    continue;
                }
                let j = self.ci(q[0], q[1], q[2]);
                if !(open[i] && open[j]) { vel[axis] = 0; continue }
                let v = vel[axis] as i64 - (p[j] - p[i]) * give_face[i][axis] / 1_000;
                vel[axis] = v.clamp(-MAX_SPEED, MAX_SPEED) as i32;
            }
            vel
        });
        self.pressure = p;
    }

    fn carried(&self, o: &Outer, xyz: &[[usize; 3]]) -> Vec<[i32; 3]> {
        const Q: i64 = 1_024;
        let block_mm = self.r as i64 * crate::substance::CELL_MM;
        let n = [self.n[0] as i64, self.n[1] as i64, self.n[2] as i64];
        let at = |p: [i64; 3], a: usize| -> i64 {
            let mut q = p;
            for k in 0..3 { q[k] = if k == a { q[k].clamp(-1, n[k] - 1) } else { q[k].clamp(0, n[k] - 1) } }
            self.block_face(o, q[0], q[1], q[2], a)
        };
        par_map(xyz.len(), |i| { let [x, y, z] = xyz[i];
            let mut out = [0i32; 3];
            for a in 0..3 {
                let p = [x as i64, y as i64, z as i64];
                let mut u = [0i64; 3];
                for b in 0..3 {
                    if b == a { u[b] = at(p, a); continue }
                    let mut s = 0;
                    for (da, db) in [(0, 0), (0, 1), (1, 0), (1, 1)] {
                        let mut q = p;
                        q[a] += da;
                        q[b] -= db;
                        s += at(q, b);
                    }
                    u[b] = s / 4;
                }
                let mut f = [0i64; 3];
                for k in 0..3 { f[k] = p[k] * Q - u[k] * TICK.0 * Q / (1_000 * block_mm) }
                let (base, frac) = (f.map(|v| v.div_euclid(Q)), f.map(|v| v.rem_euclid(Q)));
                let mut v: i128 = 0;
                for corner in 0..8 {
                    let mut q = base;
                    let mut wgt: i128 = 1;
                    for k in 0..3 {
                        let hi = corner >> k & 1 == 1;
                        if hi { q[k] += 1 }
                        wgt *= if hi { frac[k] } else { Q - frac[k] } as i128;
                    }
                    v += wgt * at(q, a) as i128;
                }
                out[a] = match i64::try_from(v) { Ok(v) => v.div_euclid(Q * Q * Q), Err(_) => v.div_euclid((Q * Q * Q) as i128) as i64 } as i32;
            }
            out
        })
    }
}

fn give(c_milli2: i64, u: i64) -> i64 {
    if c_milli2 <= 0 { return 1_000 }
    let x = c_milli2 as i128 * u.unsigned_abs() as i128 * TICK.0 as i128 / 2;
    (1_000_000_000_000i128 / (1_000_000_000 + x)) as i64
}

/// The two flows, and how much of the box the fine one covered.
pub struct TwoRes {
    pub coarse: FlowR,
    pub fine: FlowR,
    /// Σ fine blocks over ticks, and ticks, for the mean window size.
    pub fine_blocks: u64,
    pub ticks: u64,
    /// 2-cell blocks in the whole box.
    pub all: usize,
}

impl TwoRes {
    pub fn new(w: &World, coarse_r: usize) -> TwoRes {
        assert!(FR == 2, "wind-two-res mirrors into 2-cell blocks: build without FV_WIND_FR");
        let n = [w.nx, w.ny, w.nz];
        TwoRes { coarse: FlowR::new(coarse_r, [0; 3], n), fine: FlowR::new(2, [0; 3], n), fine_blocks: 0, ticks: 0, all: (n[0] / 2) * (n[1] / 2) * (n[2] / 2) }
    }

    /// The window: the box of coarse blocks holding activity, plus one
    /// coarse block around it, from the previous state.
    fn window(&self, w: &World) -> Option<([usize; 3], [usize; 3])> {
        // `FV_WIND2_FULL=1`: the whole box (the check that this is today's flow).
        if std::env::var("FV_WIND2_FULL").is_ok() { return Some(([0; 3], [w.nx, w.ny, w.nz])) }
        let r = self.coarse.r;
        let tag = tag_dt();
        let (fuel, soot) = (crate::substance::Gas::Fuel as usize, crate::substance::Gas::Soot as usize);
        let mut lo = [usize::MAX; 3];
        let mut hi = [0usize; 3];
        for z in 0..w.nz { for y in 0..w.ny { for x in 0..w.nx {
            let c = w.get(x, y, z);
            let dt = (c.gas_temperature().0 - w.ambient.0).abs();
            let active = c.lit || c.flame.0 > 0 || c.gas[fuel].0 > 0 || c.gas[soot].0 > 0 || (c.gas_capacity().0 > 0 && dt > tag);
            if !active { continue }
            let b = [x / r, y / r, z / r];
            for k in 0..3 { lo[k] = lo[k].min(b[k]); hi[k] = hi[k].max(b[k]) }
        }}}
        if lo[0] == usize::MAX { return None }
        let n = [w.nx / r, w.ny / r, w.nz / r];
        let lo = [lo[0].saturating_sub(1), lo[1].saturating_sub(1), lo[2].saturating_sub(1)];
        let hi = [(hi[0] + 2).min(n[0]), (hi[1] + 2).min(n[1]), (hi[2] + 2).min(n[2])];
        Some(([lo[0] * r, lo[1] * r, lo[2] * r], [(hi[0] - lo[0]) * r, (hi[1] - lo[1]) * r, (hi[2] - lo[2]) * r]))
    }

    /// One tick: both flows, then the result into the sim's `Flow`.
    pub fn step(&mut self, w: &World, out: &mut Flow) {
        let world_n = [w.nx, w.ny, w.nz];
        let g = (hash(w.seed, w.tick / 40, 0, 0x91) % 801) as i64 - 400;
        let wind = [out.wind_mean[0] + out.wind_mean[0] * g / 1000, out.wind_mean[1] + out.wind_mean[1] * g / 1000];
        out.wind = wind;
        let box_edge = Outer { wind, coarse: None, world_n };
        if w.tick % REGRID == 0 {
            let next = match self.window(w) { Some((o, n)) => FlowR::new(2, o, n), None => FlowR::new(2, [0; 3], [0, 0, 0]) };
            // Prolong: the old fine blocks the new window still holds keep
            // their state (both windows sit on the same 2-cell lattice);
            // the rest start from the coarse flow, pressure zero.
            let mut next = next;
            let old = &self.fine;
            for i in 0..next.vel.len() {
                let b = [i % next.n[0], i / next.n[0] % next.n[1], i / (next.n[0] * next.n[1])];
                let c = [next.origin[0] + b[0] * 2, next.origin[1] + b[1] * 2, next.origin[2] + b[2] * 2];
                let ob = [c[0] as i64 - old.origin[0] as i64, c[1] as i64 - old.origin[1] as i64, c[2] as i64 - old.origin[2] as i64];
                if (0..3).all(|k| ob[k] >= 0 && ((ob[k] / 2) as usize) < old.n[k]) {
                    let j = old.ci((ob[0] / 2) as usize, (ob[1] / 2) as usize, (ob[2] / 2) as usize);
                    next.vel[i] = old.vel[j];
                    next.pressure[i] = old.pressure[j];
                    continue;
                }
                for a in 0..3 {
                    let mut f = [c[0] as i64, c[1] as i64, c[2] as i64];
                    f[a] += 1;
                    next.vel[i][a] = self.coarse.cell_face(&box_edge, f[0], f[1], f[2], a) as i32;
                }
            }
            self.fine = next;
        }
        self.coarse.step(w, &box_edge);
        let has_fine = self.fine.vel.len() > 0;
        if has_fine {
            let o = Outer { wind, coarse: Some(&self.coarse), world_n };
            if self.fine.covers_box(&o) { self.fine.step(w, &box_edge) } else { self.fine.step(w, &o) }
        }
        self.fine_blocks += self.fine.vel.len() as u64;
        self.ticks += 1;
        // Into the sim's 2-cell blocks: the fine flow where its window
        // holds the face, else the coarse flow.
        let o = Outer { wind, coarse: Some(&self.coarse), world_n };
        let full = has_fine && self.fine.covers_box(&o);
        for i in 0..out.vel.len() {
            let b = [i % out.cx, i / out.cx % out.cy, i / (out.cx * out.cy)];
            let c = [(b[0] * 2) as i64, (b[1] * 2) as i64, (b[2] * 2) as i64];
            for a in 0..3 {
                let mut f = c;
                f[a] += 1;
                let v = if full { self.fine.vel[i][a] as i64 }
                    else if has_fine && self.fine.holds_face(f, a) { self.fine.cell_face(&o, f[0], f[1], f[2], a) }
                    else { self.coarse.cell_face(&box_edge, f[0], f[1], f[2], a) };
                out.vel[i][a] = v as i32;
            }
        }
    }

    pub fn report(&self) -> String {
        let all = self.all;
        format!("wind-two-res: coarse {} cells, fine window mean {:.0} of {} 2-cell blocks ({:.0} %)", self.coarse.r, self.fine_blocks as f64 / self.ticks.max(1) as f64, all, 100.0 * self.fine_blocks as f64 / self.ticks.max(1) as f64 / all as f64)
    }
}

impl Drop for TwoRes {
    fn drop(&mut self) { if self.ticks > 0 { eprintln!("{}", self.report()) } }
}

/// The coarse block size `FV_WIND2_COARSE` asks for (4 or 8, default 8), if
/// `FV_WIND2` is set.
pub fn requested() -> Option<usize> {
    std::env::var("FV_WIND2").ok().filter(|v| v != "0")?;
    Some(match std::env::var("FV_WIND2_COARSE").ok().as_deref() { Some("4") => 4, _ => 8 })
}

/// Makes the sim's flow two-resolution (its flow hook).
pub fn install(sim: &mut crate::sim::Sim, coarse_r: usize) {
    let mut two: Option<TwoRes> = None;
    sim.flow_hook = Some(Box::new(move |w: &World, f: &mut Flow| {
        two.get_or_insert_with(|| TwoRes::new(w, coarse_r)).step(w, f)
    }));
}

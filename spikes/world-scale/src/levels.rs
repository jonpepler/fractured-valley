//! Spike B: moving gas and fire across a level edge, integer-exact.
//!
//! Two levels, ratio 4, as brief 10 D2 option C:
//! - **coarse**: 40 cm cells, a dense grid, one step of 200 ms per coarse step;
//! - **fine**: 10 cm cells in 8³ bricks (0.8 m, 2³ coarse cells each), four
//!   substeps of 50 ms per coarse step (subcycling ×4).
//!
//! Every cell holds integers: heat (µJ), oxygen, soot, exhaust and fuel (µg).
//! The first four are carried by the air; fuel stays put and burns when hot.
//!
//! **Transport** is flux form, like fv-core's `advect`: across each face the
//! upwind cell sends `floor(content · q / 2²⁰)`, `q` being the face's volume
//! flux in 2⁻²⁰ of a fine cell per fine step. The flow comes from an integer
//! stream function, so it is divergence-free exactly at both levels, and a
//! coarse face's flux is exactly the sum of its 16 fine faces. Diffusion is
//! `trunc(Δcontent · D)` per face, truncated toward zero so a face gives
//! exactly what it takes. Every face flux is one pure function of the two
//! sides, so books can only break at the level edge.
//!
//! **Per coarse step** (Berger–Colella, with the reflux applied before the
//! coarse reaction so it cannot push a cell negative):
//! 1. coarse fluxes from the old state on faces between two uncovered coarse
//!    cells;
//! 2. four fine substeps (transport then reaction). On a fine face whose other
//!    side is uncovered coarse, the ghost is the coarse cell's *old* content
//!    spread over its 64 fine volumes; the flux is added to the register of
//!    that coarse cell;
//! 3. uncovered coarse cells get their coarse fluxes plus the register (the
//!    sum of what the fine faces actually moved) instead of their own
//!    estimate across coarse–fine faces;
//! 4. reaction in uncovered coarse cells;
//! 5. restrict: each covered coarse cell becomes the exact sum of its 64 children;
//! 6. regrid, every `regrid_every` coarse steps.
//!
//! **Positivity**: each cell's outflow shares over all its faces (advective
//! Courant number plus diffusion coefficients) add up to under 1 of its
//! start-of-step content, at both levels and across the edge (the fine pulls
//! from a ghost add up to at most the coarse face's share of the old coarse
//! content). `courant_bound` checks the flow; the runs also check every cell.
//!
//! **Remainders**:
//! - restrict: parent = Σ children, exact, nothing to place;
//! - prolong: limited linear profile. Slopes per axis are minmod of the
//!   coarse neighbours, then scaled down together so no child goes below 0.
//!   Each child's exact share is a multiple of 1/512; the floors go out and
//!   the remainder r (0 ≤ r < 64 units) goes one unit each to the r children
//!   with the largest fractional part, ties broken by a hash of the child's
//!   global coordinates and the field (not by index order, which would push
//!   every remainder toward −z, −y, −x). Deterministic, the same in any
//!   traversal order.

pub const R: usize = 4; // refinement ratio
pub const B: usize = 8; // fine brick side
pub const BC: usize = B * B * B;
pub const CPB: usize = B / R; // coarse cells per brick side
pub const NCX: usize = 24;
pub const NCY: usize = 8;
pub const NCZ: usize = 8;
pub const NC: usize = NCX * NCY * NCZ;
pub const NFX: usize = NCX * R;
pub const NFY: usize = NCY * R;
pub const NFZ: usize = NCZ * R;
pub const NFINE: usize = NFX * NFY * NFZ;
pub const NBX: usize = NFX / B;
pub const NBY: usize = NFY / B;
pub const NBZ: usize = NFZ / B;
pub const NB: usize = NBX * NBY * NBZ;

pub const HEAT: usize = 0;
pub const O2: usize = 1;
pub const SOOT: usize = 2;
pub const EXH: usize = 3;
pub const FUEL: usize = 4;
pub const NT: usize = 4; // carried fields
pub const NF: usize = 5;
pub const FIELD: [&str; NF] = ["heat", "oxygen", "soot", "exhaust", "fuel"];
pub type Cell = [i64; NF];

/// Heat capacity of a fine cell (1 L of air), µJ per mK.
pub const CAP: i64 = 1_200;
pub const T_AMB: i64 = 290_000; // mK
pub const O2_AIR: i64 = 280_000; // µg per fine cell
pub const FUEL_GRASS: i64 = 300_000; // µg per fine cell, in the bottom 10 cm (30 g/m², light dry grass)
pub const T_IGN: i64 = 600_000; // mK
pub const BURN_CAP: i64 = 8_000; // µg of fuel per fine cell per fine step (≈ 600 kW/m² of floor)
pub const HEAT_PER: i64 = 15_000; // µJ per µg of fuel (15 MJ/kg)
pub const OX_NUM: i64 = 6; // µg oxygen per µg fuel = 6/5
pub const OX_DEN: i64 = 5;
pub const SOOT_DEN: i64 = 50; // soot yield 1/50
pub const QBITS: u32 = 20;
pub const D_NUM: i64 = 1; // fine diffusion number κ·dt/dx² = 1/16
pub const D_DEN: i64 = 16;
pub const FINE_DT_MS: i64 = 50;

pub fn cidx(x: usize, y: usize, z: usize) -> usize { (z * NCY + y) * NCX + x }
pub fn cxyz(c: usize) -> (usize, usize, usize) { (c % NCX, (c / NCX) % NCY, c / (NCX * NCY)) }
pub fn bidx(x: usize, y: usize, z: usize) -> usize { (z * NBY + y) * NBX + x }
pub fn bxyz(b: usize) -> (usize, usize, usize) { (b % NBX, (b / NBX) % NBY, b / (NBX * NBY)) }
fn local(x: usize, y: usize, z: usize) -> usize { (z * B + y) * B + x }
fn lxyz(l: usize) -> (usize, usize, usize) { (l % B, (l / B) % B, l / (B * B)) }
/// The brick a coarse cell lies in.
pub fn brick_of_coarse(c: usize) -> usize { let (x, y, z) = cxyz(c); bidx(x / CPB, y / CPB, z / CPB) }

const SIDES: [(usize, i64); 6] = [(0, -1), (0, 1), (1, -1), (1, 1), (2, -1), (2, 1)];

fn step3(p: [usize; 3], axis: usize, dir: i64, n: [usize; 3]) -> Option<[usize; 3]> {
    let v = p[axis] as i64 + dir;
    if v < 0 || v >= n[axis] as i64 { return None }
    let mut q = p; q[axis] = v as usize; Some(q)
}

fn trunc_div(a: i128, b: i128) -> i64 { (a / b) as i64 } // Rust `/` truncates toward zero
fn mul_floor(n: i64, q: i64, den_shift: u32, den_mul: i128) -> i64 {
    ((n as i128 * q as i128) / (den_mul << den_shift)) as i64 // n, q ≥ 0
}

// ---------------------------------------------------------------- the flow

/// Face volume fluxes for one coarse step (the flow is held for the whole
/// coarse step so coarse and fine faces move the same volume).
pub struct Flow {
    /// x faces: index X·NFZ + z, X in 0..=NFX (face between x = X−1 and X).
    qx: Vec<i64>,
    /// z faces: index x·(NFZ+1) + Z.
    qz: Vec<i64>,
}

fn tri(t: u64, period: u64, amp: i64) -> i64 {
    if period == 0 { return 0 }
    let half = (period / 2).max(1) as i64;
    let ph = (t % period) as i64;
    if ph < half { -amp + 2 * amp * ph / half } else { amp - 2 * amp * (ph - half) / half }
}

impl Flow {
    /// One roll in the x–z plane, uniform in y, whose centre and strength move
    /// back and forth with period `period` coarse steps. Along the floor the
    /// air runs +x.
    pub fn new(t: u64, amp: i64, period: u64) -> Flow {
        let (lx, lz) = (NFX as i64, NFZ as i64);
        let w = tri(t, period, lx);
        let psi = |x: i64, z: i64| -> i64 {
            let v = (x * (lx - x)) as i128 * (z * (lz - z)) as i128 * (3 * lx * lx + w * (2 * x - lx)) as i128 * amp as i128;
            (v >> 30) as i64
        };
        let mut qx = vec![0; (NFX + 1) * NFZ];
        for x in 0..=NFX { for z in 0..NFZ { qx[x * NFZ + z] = psi(x as i64, z as i64 + 1) - psi(x as i64, z as i64) } }
        let mut qz = vec![0; NFX * (NFZ + 1)];
        for x in 0..NFX { for z in 0..=NFZ { qz[x * (NFZ + 1) + z] = -(psi(x as i64 + 1, z as i64) - psi(x as i64, z as i64)) } }
        Flow { qx, qz }
    }
    /// Volume flux across the + face of fine cell (x, y, z) along `axis`.
    pub fn fine(&self, x: usize, _y: usize, z: usize, axis: usize) -> i64 {
        match axis { 0 => self.qx[(x + 1) * NFZ + z], 2 => self.qz[x * (NFZ + 1) + z + 1], _ => 0 }
    }
    /// Volume flux across the + face of coarse cell (x, y, z): the sum of its 16 fine faces.
    pub fn coarse(&self, x: usize, _y: usize, z: usize, axis: usize) -> i64 {
        match axis {
            0 => (0..R).map(|k| self.qx[(R * x + R) * NFZ + R * z + k]).sum::<i64>() * R as i64,
            2 => (0..R).map(|k| self.qz[(R * x + k) * (NFZ + 1) + R * z + R]).sum::<i64>() * R as i64,
            _ => 0,
        }
    }
}

/// Worst outflow share of the flow over one period, fine and coarse, in
/// parts per 2²⁰ (Σ|q| over a cell's faces; |q| per subface at the coarse
/// level, which bounds what the fine level can pull from a ghost).
pub fn courant_bound(amp: i64, period: u64) -> (i64, i64) {
    let (mut f, mut c) = (0i64, 0i64);
    for t in 0..period.max(1) {
        let fl = Flow::new(t, amp, period);
        for x in 0..NFX { for z in 0..NFZ {
            let s = fl.qx[x * NFZ + z].abs() + fl.qx[(x + 1) * NFZ + z].abs() + fl.qz[x * (NFZ + 1) + z].abs() + fl.qz[x * (NFZ + 1) + z + 1].abs();
            f = f.max(s);
        }}
        for x in 0..NCX { for z in 0..NCZ {
            let mut s = 0;
            for k in 0..R {
                s += fl.qx[(R * x) * NFZ + R * z + k].abs() + fl.qx[(R * x + R) * NFZ + R * z + k].abs();
                s += fl.qz[(R * x + k) * (NFZ + 1) + R * z].abs() + fl.qz[(R * x + k) * (NFZ + 1) + R * z + R].abs();
            }
            c = c.max(s * R as i64 / 16);
        }}
    }
    (f, c)
}

// ---------------------------------------------------------------- face fluxes

/// Flux lo → hi across a fine face.
#[inline]
fn ff_flux(lo: &Cell, hi: &Cell, q: i64, diffuse: bool) -> [i64; NT] {
    let mut out = [0; NT];
    for f in 0..NT {
        let mut v = 0;
        if q > 0 { v += mul_floor(lo[f], q, QBITS, 1) } else if q < 0 { v -= mul_floor(hi[f], -q, QBITS, 1) }
        if diffuse { v += trunc_div((lo[f] - hi[f]) as i128 * D_NUM as i128, D_DEN as i128) }
        out[f] = v;
    }
    out
}

/// Flux lo → hi across a fine face whose other side is a coarse ghost
/// (`g` = the coarse cell's whole old content, spread over 64 fine volumes).
/// Diffusion distance is 2.5 fine cells (centre to centre).
#[inline]
fn fg_flux(fine: &Cell, g: &Cell, fine_is_lo: bool, q: i64, diffuse: bool) -> [i64; NT] {
    let mut out = [0; NT];
    for f in 0..NT {
        let (lo64, hi64) = if fine_is_lo { (fine[f] as i128 * 64, g[f] as i128) } else { (g[f] as i128, fine[f] as i128 * 64) };
        let mut v = 0;
        if q > 0 {
            v += if fine_is_lo { mul_floor(fine[f], q, QBITS, 1) } else { mul_floor(g[f], q, QBITS, 64) };
        } else if q < 0 {
            v -= if fine_is_lo { mul_floor(g[f], -q, QBITS, 64) } else { mul_floor(fine[f], -q, QBITS, 1) };
        }
        if diffuse { v += trunc_div((lo64 - hi64) * 2 * D_NUM as i128, 5 * 64 * D_DEN as i128) }
        out[f] = v;
    }
    out
}

/// Flux lo → hi across a coarse face, over a whole coarse step.
#[inline]
fn cc_flux(lo: &Cell, hi: &Cell, q: i64, diffuse: bool) -> [i64; NT] {
    let mut out = [0; NT];
    for f in 0..NT {
        let mut v = 0;
        if q > 0 { v += mul_floor(lo[f], q, QBITS, 16) } else if q < 0 { v -= mul_floor(hi[f], -q, QBITS, 16) }
        if diffuse { v += trunc_div((lo[f] - hi[f]) as i128 * D_NUM as i128, 4 * D_DEN as i128) }
        out[f] = v;
    }
    out
}

/// Fuel burns when the cell is at or over ignition temperature. `vol` is the
/// cell's volume in fine cells, `cap` the most fuel it may burn in this step.
/// Returns whether anything burned.
pub fn react(c: &mut Cell, vol: i64, cap: i64) -> bool {
    if c[FUEL] <= 0 || c[O2] <= 0 { return false }
    if (c[HEAT] as i128) < (T_IGN * CAP) as i128 * vol as i128 { return false }
    let b = c[FUEL].min(c[O2] * OX_DEN / OX_NUM).min(cap);
    if b <= 0 { return false }
    let ox = b * OX_NUM / OX_DEN;
    let soot = b / SOOT_DEN;
    c[FUEL] -= b; c[O2] -= ox; c[SOOT] += soot; c[EXH] += b + ox - soot; c[HEAT] += b * HEAT_PER;
    true
}

// ---------------------------------------------------------------- remainders

fn mix(mut v: u64) -> u64 {
    v = v.wrapping_add(0x9E37_79B9_7F4A_7C15);
    v = (v ^ (v >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    v = (v ^ (v >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    v ^ (v >> 31)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Remainder {
    /// The 27 Nov spike's rule: remainder units to children in index order.
    IndexOrder,
    /// Largest fractional part first, ties by a hash of global coordinates.
    Fair,
}

/// A coarse cell's content as 64 children (index (z·4+y)·4+x), summing exactly
/// to `p`. `nb[axis] = (minus, plus)` neighbour contents, None at the edge of
/// the world. `gc` is the global fine coordinate of child 0, `field` the field.
pub fn prolong(p: i64, nb: [(Option<i64>, Option<i64>); 3], gc: [usize; 3], field: usize, mode: Remainder) -> [i64; 64] {
    // Slopes in units of (content per child)·64 per coarse cell, minmod limited.
    let mut s = [0i128; 3];
    for a in 0..3 {
        let (m, pl) = nb[a];
        let (Some(m), Some(pl)) = (m, pl) else { continue };
        let (d1, d2) = ((pl - p) as i128, (p - m) as i128);
        s[a] = if d1.signum() == d2.signum() { d1.signum() * d1.abs().min(d2.abs()) } else { 0 };
    }
    // Child at offset o (−3, −1, 1, 3 eighths of a coarse cell) gets
    // (8p + Σ s·o)/512. The lowest child is (8p − 3Σ|s|)/512: keep it ≥ 0.
    let p8 = 8 * p as i128;
    let sum_abs: i128 = s.iter().map(|v| v.abs()).sum();
    if 3 * sum_abs > p8 { for v in s.iter_mut() { *v = *v * p8 / (3 * sum_abs) } }
    let mut out = [0i64; 64];
    let mut frac = [0i64; 64];
    let mut given = 0i64;
    for k in 0..64 {
        let o = [(k % 4) as i128 * 2 - 3, ((k / 4) % 4) as i128 * 2 - 3, (k / 16) as i128 * 2 - 3];
        let v = p8 + s[0] * o[0] + s[1] * o[1] + s[2] * o[2];
        debug_assert!(v >= 0);
        out[k] = (v / 512) as i64;
        frac[k] = (v % 512) as i64;
        given += out[k];
    }
    let r = p - given;
    debug_assert!((0..64).contains(&r));
    if r > 0 {
        let mut idx: Vec<usize> = (0..64).collect();
        if mode == Remainder::Fair {
            let key = |k: usize| {
                let g = [gc[0] + k % 4, gc[1] + (k / 4) % 4, gc[2] + k / 16];
                mix((g[0] as u64) | (g[1] as u64) << 20 | (g[2] as u64) << 40 | (field as u64) << 60)
            };
            idx.sort_by(|&a, &b| frac[b].cmp(&frac[a]).then(key(a).cmp(&key(b))));
        }
        for &k in idx.iter().take(r as usize) { out[k] += 1 }
    }
    out
}

// ---------------------------------------------------------------- the levels

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    /// Two-level AMR: refined bricks at 10 cm, the rest at 40 cm.
    Amr,
    /// Uniform 10 cm everywhere, but a brick is only stepped while awake
    /// (tagged by the same rule as AMR refinement). Asleep bricks hold their
    /// state; a face between awake and asleep cells still moves flux both ways.
    Sparse,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Order { Canonical, Reverse, Shuffled(u64) }

#[derive(Clone, Copy, Debug)]
pub struct Tags {
    /// Temperature difference to a face neighbour (or across a covered
    /// cell's children), mK.
    pub t_spread: i64,
    /// Soot difference, µg per fine-cell volume.
    pub soot_spread: i64,
}

#[derive(Clone, Debug)]
pub struct Params {
    pub flow_amp: i64,
    pub period: u64,
    pub diffuse: bool,
    pub react: bool,
    pub reflux: bool,
    pub regrid_every: u64,
    /// Bricks always refined (or awake).
    pub fixed: Vec<bool>,
    pub tags: Option<Tags>,
    /// A brick stays refined this many regrids after it was last tagged.
    pub keep: u32,
    /// Bricks of buffer added around tagged bricks.
    pub buffer: i64,
    pub mode: Mode,
    pub order: Order,
    pub threads: usize,
    pub remainder: Remainder,
}

impl Default for Params {
    fn default() -> Params {
        Params { flow_amp: 0, period: 0, diffuse: true, react: false, reflux: true, regrid_every: 0, fixed: vec![false; NB], tags: None, keep: 2, buffer: 1, mode: Mode::Amr, order: Order::Canonical, threads: 1, remainder: Remainder::Fair }
    }
}

#[derive(Clone)]
pub struct Brick { pub id: usize, pub cells: Vec<Cell> }

#[derive(Clone)]
pub struct Sim {
    pub p: Params,
    /// Every coarse cell; covered ones hold the exact sum of their children.
    pub coarse: Vec<Cell>,
    /// Slot in `bricks` of each fine brick, or u32::MAX.
    pub slot: Vec<u32>,
    /// Refined bricks, sorted by id.
    pub bricks: Vec<Brick>,
    pub awake: Vec<bool>,
    age: Vec<u32>,
    pub t: u64,
    pub fine_cell_steps: u64,
    pub coarse_cell_steps: u64,
    pub regrids_changed: u64,
    pub first_negative: Option<(u64, usize)>,
    /// First coarse step in which each coarse cell burned (u64::MAX: never).
    pub ignition: Vec<u64>,
    burned: Vec<bool>,
    /// Largest |register − coarse estimate| seen at one coarse cell, any field.
    pub max_correction: i64,
}

/// The outcome of stepping one brick for one fine substep.
struct BrickOut { slot: usize, cells: Vec<Cell>, reg: Vec<(usize, [i64; NT])>, burned: Vec<usize>, stepped: u64 }

impl Sim {
    /// Builds the levels from a 10 cm field. Refined (AMR) bricks keep the
    /// 10 cm data; elsewhere the coarse cell is the sum.
    pub fn new(p: Params, init: &dyn Fn(usize, usize, usize) -> Cell) -> Sim {
        let mut coarse = vec![[0i64; NF]; NC];
        for z in 0..NFZ { for y in 0..NFY { for x in 0..NFX {
            let v = init(x, y, z);
            let c = &mut coarse[cidx(x / R, y / R, z / R)];
            for f in 0..NF { c[f] += v[f] }
        }}}
        let mut s = Sim { p, coarse, slot: vec![u32::MAX; NB], bricks: vec![], awake: vec![true; NB], age: vec![u32::MAX / 2; NB], t: 0, fine_cell_steps: 0, coarse_cell_steps: 0, regrids_changed: 0, first_negative: None, ignition: vec![u64::MAX; NC], burned: vec![false; NC], max_correction: 0 };
        let want = s.wanted();
        for b in 0..NB {
            if !(want[b] || s.p.mode == Mode::Sparse) { continue }
            let (bx, by, bz) = bxyz(b);
            let cells = (0..BC).map(|l| { let (x, y, z) = lxyz(l); init(bx * B + x, by * B + y, bz * B + z) }).collect();
            s.bricks.push(Brick { id: b, cells });
        }
        s.reslot();
        if s.p.mode == Mode::Sparse { s.awake = want }
        s
    }

    fn reslot(&mut self) {
        self.slot = vec![u32::MAX; NB];
        for (i, b) in self.bricks.iter().enumerate() { self.slot[b.id] = i as u32 }
    }
    pub fn covered(&self, c: usize) -> bool { self.slot[brick_of_coarse(c)] != u32::MAX }
    pub fn refined_bricks(&self) -> usize { if self.p.mode == Mode::Sparse { self.awake.iter().filter(|&&a| a).count() } else { self.bricks.len() } }

    #[inline]
    fn fine(&self, x: usize, y: usize, z: usize) -> Option<&Cell> {
        let s = self.slot[bidx(x / B, y / B, z / B)];
        if s == u32::MAX { None } else { Some(&self.bricks[s as usize].cells[local(x % B, y % B, z % B)]) }
    }

    /// Totals over the leaf cells, per field.
    pub fn totals(&self) -> [i128; NF] {
        let mut t = [0i128; NF];
        for (c, v) in self.coarse.iter().enumerate() {
            if self.covered(c) { continue }
            for f in 0..NF { t[f] += v[f] as i128 }
        }
        for b in &self.bricks { for v in &b.cells { for f in 0..NF { t[f] += v[f] as i128 } } }
        t
    }
    /// Mass (µg) and energy (µJ, heat + chemical energy of unburnt fuel).
    pub fn books(&self) -> (i128, i128) {
        let t = self.totals();
        (t[O2] + t[SOOT] + t[EXH] + t[FUEL], t[HEAT] + t[FUEL] * HEAT_PER as i128)
    }
    pub fn min_value(&self) -> i64 {
        let a = self.coarse.iter().enumerate().filter(|(c, _)| !self.covered(*c)).flat_map(|(_, v)| v.iter().copied()).min().unwrap_or(0);
        let b = self.bricks.iter().flat_map(|b| b.cells.iter().flat_map(|v| v.iter().copied())).min().unwrap_or(0);
        a.min(b)
    }

    /// A canonical hash of the whole state (coarse cells, then bricks by id).
    pub fn hash(&self) -> u64 {
        let mut h = 0xcbf2_9ce4_8422_2325u64;
        let mut eat = |v: i64| { h = (h ^ v as u64).wrapping_mul(0x0000_0100_0000_01B3); };
        for c in &self.coarse { for &v in c { eat(v) } }
        for b in &self.bricks { eat(b.id as i64); for c in &b.cells { for &v in c { eat(v) } } }
        h
    }

    fn order(&self, n: usize) -> Vec<usize> {
        let mut v: Vec<usize> = (0..n).collect();
        match self.p.order {
            Order::Canonical => {}
            Order::Reverse => v.reverse(),
            Order::Shuffled(seed) => { let mut s = seed; for i in (1..n).rev() { s = mix(s); v.swap(i, (s % (i as u64 + 1)) as usize) } }
        }
        v
    }

    /// One coarse step (four fine substeps).
    pub fn step(&mut self) {
        let flow = Flow::new(self.t, self.p.flow_amp, self.p.period);
        let old = self.coarse.clone();
        let diffuse = self.p.diffuse;
        self.burned.iter_mut().for_each(|b| *b = false);

        // 1. Coarse fluxes (faces between uncovered cells), and the coarse
        // estimate across coarse–fine faces (used only without refluxing).
        let mut dc = vec![[0i64; NT]; NC];
        let mut est = vec![[0i64; NT]; NC];
        let mut uncovered = 0u64;
        for c in self.order(NC) {
            if self.covered(c) { continue }
            uncovered += 1;
            let (x, y, z) = cxyz(c);
            for (axis, dir) in SIDES {
                let Some(q3) = step3([x, y, z], axis, dir, [NCX, NCY, NCZ]) else { continue };
                let n = cidx(q3[0], q3[1], q3[2]);
                let (lo, hi, lo3) = if dir > 0 { (c, n, [x, y, z]) } else { (n, c, q3) };
                let fl = cc_flux(&old[lo], &old[hi], flow.coarse(lo3[0], lo3[1], lo3[2], axis), diffuse);
                let tgt = if self.covered(n) { &mut est[c] } else { &mut dc[c] };
                for f in 0..NT { tgt[f] += if dir > 0 { -fl[f] } else { fl[f] } }
            }
        }
        self.coarse_cell_steps += uncovered;

        // 2. Fine substeps.
        let mut reg = vec![[0i64; NT]; NC];
        if !self.bricks.is_empty() {
            for _ in 0..R { self.fine_substep(&old, &flow, &mut reg) }
        }

        // 3. Apply coarse fluxes plus the register (reflux).
        for c in 0..NC {
            if self.covered(c) { continue }
            let mut corr = 0;
            for f in 0..NT {
                corr = corr.max((reg[c][f] - est[c][f]).abs());
                self.coarse[c][f] += dc[c][f] + if self.p.reflux { reg[c][f] } else { est[c][f] };
            }
            self.max_correction = self.max_correction.max(corr);
        }
        // 4. Coarse reaction.
        if self.p.react {
            for c in 0..NC {
                if self.covered(c) { continue }
                if react(&mut self.coarse[c], 64, BURN_CAP * 64 * R as i64) { self.burned[c] = true }
            }
        }
        // 5. Restrict.
        self.restrict();
        for c in 0..NC { if self.burned[c] && self.ignition[c] == u64::MAX { self.ignition[c] = self.t } }
        if self.first_negative.is_none() && self.min_value() < 0 { self.first_negative = Some((self.t, 0)) }
        self.t += 1;
        // 6. Regrid.
        if self.p.regrid_every > 0 && self.t % self.p.regrid_every == 0 { self.regrid() }
    }

    fn restrict(&mut self) {
        for b in &self.bricks {
            let (bx, by, bz) = bxyz(b.id);
            for k in 0..CPB * CPB * CPB {
                let (cx, cy, cz) = (bx * CPB + k % CPB, by * CPB + (k / CPB) % CPB, bz * CPB + k / (CPB * CPB));
                let mut s = [0i64; NF];
                for l in 0..64 {
                    let (x, y, z) = ((cx % CPB) * R + l % 4, (cy % CPB) * R + (l / 4) % 4, (cz % CPB) * R + l / 16);
                    let v = &b.cells[local(x, y, z)];
                    for f in 0..NF { s[f] += v[f] }
                }
                self.coarse[cidx(cx, cy, cz)] = s;
            }
        }
    }

    fn step_brick(&self, si: usize, old: &[Cell], flow: &Flow) -> BrickOut {
        let br = &self.bricks[si];
        let (bx, by, bz) = bxyz(br.id);
        let sparse = self.p.mode == Mode::Sparse;
        let me_awake = !sparse || self.awake[br.id];
        let diffuse = self.p.diffuse;
        let mut cells = br.cells.clone();
        let mut reg: Vec<(usize, [i64; NT])> = vec![];
        let mut burned = vec![];
        let mut stepped = 0u64;
        for l in 0..BC {
            let (lx, ly, lz) = lxyz(l);
            let g = [bx * B + lx, by * B + ly, bz * B + lz];
            let me = &br.cells[l];
            let mut d = [0i64; NT];
            let mut any = me_awake;
            for (axis, dir) in SIDES {
                let Some(q3) = step3(g, axis, dir, [NFX, NFY, NFZ]) else { continue };
                let lo3 = if dir > 0 { g } else { q3 };
                let q = flow.fine(lo3[0], lo3[1], lo3[2], axis);
                match self.fine(q3[0], q3[1], q3[2]) {
                    Some(n) => {
                        if sparse && !me_awake && !self.awake[bidx(q3[0] / B, q3[1] / B, q3[2] / B)] { continue }
                        any = true;
                        let fl = if dir > 0 { ff_flux(me, n, q, diffuse) } else { ff_flux(n, me, q, diffuse) };
                        for f in 0..NT { d[f] += if dir > 0 { -fl[f] } else { fl[f] } }
                    }
                    None => {
                        let c = cidx(q3[0] / R, q3[1] / R, q3[2] / R);
                        let fl = fg_flux(me, &old[c], dir > 0, q, diffuse);
                        let mut into = [0i64; NT];
                        for f in 0..NT { let v = if dir > 0 { -fl[f] } else { fl[f] }; d[f] += v; into[f] = -v }
                        reg.push((c, into));
                    }
                }
            }
            if !any { continue }
            stepped += 1;
            let c = &mut cells[l];
            for f in 0..NT { c[f] += d[f] }
            if self.p.react && me_awake && react(c, 1, BURN_CAP) { burned.push(cidx(g[0] / R, g[1] / R, g[2] / R)) }
        }
        BrickOut { slot: si, cells, reg, burned, stepped }
    }

    fn fine_substep(&mut self, old: &[Cell], flow: &Flow, reg: &mut [[i64; NT]]) {
        let order = self.order(self.bricks.len());
        let outs: Vec<BrickOut> = if self.p.threads <= 1 {
            order.iter().map(|&si| self.step_brick(si, old, flow)).collect()
        } else {
            let chunk = order.len().div_ceil(self.p.threads);
            let me = &*self;
            std::thread::scope(|s| {
                let hs: Vec<_> = order.chunks(chunk.max(1)).map(|part| s.spawn(move || part.iter().map(|&si| me.step_brick(si, old, flow)).collect::<Vec<_>>())).collect();
                hs.into_iter().flat_map(|h| h.join().unwrap()).collect()
            })
        };
        for o in outs {
            for (c, v) in o.reg { for f in 0..NT { reg[c][f] += v[f] } }
            for c in o.burned { self.burned[c] = true }
            self.fine_cell_steps += o.stepped;
            self.bricks[o.slot].cells = o.cells;
        }
    }

    /// Which bricks the tagging rule wants refined (or awake) now.
    fn wanted(&mut self) -> Vec<bool> {
        let mut tag = vec![false; NB];
        if let Some(tg) = self.p.tags {
            let temp = |v: &Cell| v[HEAT] / (CAP * 64);
            for c in 0..NC {
                let (x, y, z) = cxyz(c);
                let mut hit = self.burned[c];
                for (axis, dir) in SIDES {
                    let Some(q3) = step3([x, y, z], axis, dir, [NCX, NCY, NCZ]) else { continue };
                    let n = &self.coarse[cidx(q3[0], q3[1], q3[2])];
                    let me = &self.coarse[c];
                    if (temp(me) - temp(n)).abs() > tg.t_spread || (me[SOOT] - n[SOOT]).abs() > tg.soot_spread * 64 { hit = true }
                }
                if !hit && self.covered(c) {
                    // Spread inside the cell, from its children.
                    let b = &self.bricks[self.slot[brick_of_coarse(c)] as usize];
                    let (mut tmin, mut tmax, mut smin, mut smax) = (i64::MAX, i64::MIN, i64::MAX, i64::MIN);
                    for l in 0..64 {
                        let v = &b.cells[local((x % CPB) * R + l % 4, (y % CPB) * R + (l / 4) % 4, (z % CPB) * R + l / 16)];
                        let t = v[HEAT] / CAP;
                        tmin = tmin.min(t); tmax = tmax.max(t); smin = smin.min(v[SOOT]); smax = smax.max(v[SOOT]);
                    }
                    if tmax - tmin > tg.t_spread || smax - smin > tg.soot_spread { hit = true }
                }
                if hit { tag[brick_of_coarse(c)] = true }
            }
        }
        // Buffer.
        let bf = self.p.buffer;
        let mut dil = vec![false; NB];
        for b in 0..NB {
            if !tag[b] { continue }
            let (x, y, z) = bxyz(b);
            for dz in -bf..=bf { for dy in -bf..=bf { for dx in -bf..=bf {
                let (a, bb, cc) = (x as i64 + dx, y as i64 + dy, z as i64 + dz);
                if a < 0 || bb < 0 || cc < 0 || a >= NBX as i64 || bb >= NBY as i64 || cc >= NBZ as i64 { continue }
                dil[bidx(a as usize, bb as usize, cc as usize)] = true;
            }}}
        }
        for b in 0..NB { if dil[b] { self.age[b] = 0 } else { self.age[b] = self.age[b].saturating_add(1) } }
        (0..NB).map(|b| self.p.fixed[b] || self.age[b] < self.p.keep.max(1)).collect()
    }

    /// Refine and coarsen to the bricks the tags want.
    pub fn regrid(&mut self) {
        let want = self.wanted();
        if self.p.mode == Mode::Sparse {
            if want != self.awake { self.regrids_changed += 1 }
            self.awake = want;
            return;
        }
        self.set_refined(&want);
    }

    /// Makes exactly the bricks in `want` refined: dropped bricks are
    /// coarsened (their coarse cells already hold the sums), new ones are
    /// prolonged from the coarse level.
    pub fn set_refined(&mut self, want: &[bool]) {
        let have: Vec<bool> = (0..NB).map(|b| self.slot[b] != u32::MAX).collect();
        if have == want { return }
        self.regrids_changed += 1;
        let mut bricks: Vec<Brick> = std::mem::take(&mut self.bricks).into_iter().filter(|b| want[b.id]).collect();
        for b in 0..NB { if want[b] && !have[b] { bricks.push(self.prolong_brick(b)) } }
        bricks.sort_by_key(|b| b.id);
        self.bricks = bricks;
        self.reslot();
    }

    fn prolong_brick(&self, b: usize) -> Brick {
        let (bx, by, bz) = bxyz(b);
        let mut cells = vec![[0i64; NF]; BC];
        for k in 0..CPB * CPB * CPB {
            let c3 = [bx * CPB + k % CPB, by * CPB + (k / CPB) % CPB, bz * CPB + k / (CPB * CPB)];
            let c = cidx(c3[0], c3[1], c3[2]);
            for f in 0..NF {
                let mut nb = [(None, None); 3];
                for a in 0..3 {
                    let get = |dir| step3(c3, a, dir, [NCX, NCY, NCZ]).map(|q| self.coarse[cidx(q[0], q[1], q[2])][f]);
                    nb[a] = (get(-1), get(1));
                }
                let gc = [c3[0] * R, c3[1] * R, c3[2] * R];
                let kids = prolong(self.coarse[c][f], nb, gc, f, self.p.remainder);
                for (l, v) in kids.iter().enumerate() {
                    let (x, y, z) = ((c3[0] % CPB) * R + l % 4, (c3[1] % CPB) * R + (l / 4) % 4, (c3[2] % CPB) * R + l / 16);
                    cells[local(x, y, z)][f] = *v;
                }
            }
        }
        Brick { id: b, cells }
    }

    pub fn cell_steps(&self) -> u64 { self.fine_cell_steps + self.coarse_cell_steps }
}

// ---------------------------------------------------------------- scenes and measures

/// Still air at 290 K with oxygen; grass in the bottom 10 cm if `grass`.
pub fn air(x: usize, y: usize, z: usize, grass: bool) -> Cell {
    let _ = x;
    [T_AMB * CAP, O2_AIR, 0, 0, if grass && z == 0 && (8..24).contains(&y) { FUEL_GRASS } else { 0 }]
}

/// Bricks with x below `bx_edge` (a level edge across the whole x = const plane).
pub fn left_bricks(bx_edge: usize) -> Vec<bool> { (0..NB).map(|b| bxyz(b).0 < bx_edge).collect() }
pub fn all_bricks() -> Vec<bool> { vec![true; NB] }

/// Error of `a` against the reference `r`, compared at 40 cm (coarse cells).
#[derive(Clone, Copy, Debug, Default)]
pub struct Err {
    /// Σ|a − r| / Σ r over coarse cells, parts per million.
    pub l1_ppm: i64,
    /// Largest |a − r| over coarse cells (field units per 40 cm cell).
    pub max: i64,
}
pub fn field_error(a: &Sim, r: &Sim, f: usize) -> Err {
    let (mut d, mut s, mut m) = (0i128, 0i128, 0i64);
    for c in 0..NC {
        let e = (a.coarse[c][f] - r.coarse[c][f]).abs();
        d += e as i128; s += r.coarse[c][f].abs() as i128; m = m.max(e);
    }
    Err { l1_ppm: if s == 0 { 0 } else { (d * 1_000_000 / s) as i64 }, max: m }
}
/// Temperature error at 40 cm, mK: (max, mean).
pub fn temp_error(a: &Sim, r: &Sim) -> (i64, i64) {
    let mut m = 0; let mut s = 0i128;
    for c in 0..NC {
        let e = ((a.coarse[c][HEAT] - r.coarse[c][HEAT]) / (CAP * 64)).abs();
        m = m.max(e); s += e as i128;
    }
    (m, (s / NC as i128) as i64)
}
/// Temperature error over the fine region of `a` only (10 cm), mK: max.
pub fn fine_temp_error(a: &Sim, r: &Sim) -> i64 {
    let mut m = 0;
    for b in &a.bricks {
        let rb = &r.bricks[r.slot[b.id] as usize];
        for (x, y) in b.cells.iter().zip(&rb.cells) { m = m.max(((x[HEAT] - y[HEAT]) / CAP).abs()) }
    }
    m
}

//! One phase of fv-core's physics, written once: `transport::diffuse_face`
//! (flame contact, conduction, mixing and pressure across one face).
//!
//! The same source runs natively on the CPU (fv-core's `transport` calls
//! it) and, compiled by rust-gpu and translated by naga, as WGSL on any
//! WebGPU (spikes/single-model). It is written against `fvm`'s integer API
//! instead of i64/i128 operators, so both give the same bits.
#![no_std]

use fvm::*;
/// The integer API the shared code is written against.
pub use fvm;

/// fv-core's constants (checked against fv-core's own by the host's tests).
pub mod c {
    pub const GAS_SH: [i32; 7] = [918, 1040, 844, 1870, 1500, 710, 4186];
    pub const VAPOUR: usize = 3;
    pub const LATENT: i32 = 3121;
    pub const TICK: i32 = 50;
    /// A cell's edge, mm (fv-core's `substance::CELL_MM`; 50 with `cell-5cm`).
    #[cfg(not(feature = "cell-5cm"))]
    pub const CELL_MM: i32 = 100;
    #[cfg(feature = "cell-5cm")]
    pub const CELL_MM: i32 = 50;
    pub const FACE_MM2: i32 = CELL_MM * CELL_MM;
    /// fv-core's `FLAME_LEAN_PERMILLE`: 500, or `FV_FLAME_LEAN_PERMILLE` at build time.
    pub const FLAME_LEAN: i32 = parse_permille(option_env!("FV_FLAME_LEAN_PERMILLE"), 500);

    /// A build-time number, or the default when it's unset.
    pub const fn parse_permille(v: Option<&str>, default: i32) -> i32 {
        let Some(v) = v else { return default };
        let b = v.as_bytes();
        let (mut i, mut n) = (0, 0i32);
        while i < b.len() {
            assert!(b[i] >= b'0' && b[i] <= b'9', "FV_FLAME_LEAN_PERMILLE must be a whole number");
            n = n * 10 + (b[i] - b'0') as i32;
            assert!(n <= 1_000, "FV_FLAME_LEAN_PERMILLE is out of 1000");
            i += 1;
        }
        n
    }
    pub const FLAME_CONTACT: i32 = 1_173_000;
    pub const FLAME_FACE_G: i32 = 80_000 * FACE_MM2 / 1_000;
    pub const FILM: i32 = 15 * FACE_MM2;
    pub const STILL_MIX: i32 = 50 * CELL_MM;
    pub const TURB_MIX: i32 = 50_000 * FACE_MM2 / 10_000;
    pub const MIX_QUANTUM: i32 = CELL_MM * CELL_MM * CELL_MM / 1_000;
    pub const SEEP: i32 = 20;
    pub const ENTRAINMENT: i32 = 100;
}

pub const GASES: usize = 7;

/// `conducted`'s divides as shift + 64-bit divide (same bits; experiment).
pub const FAST_CONDUCTED: bool = cfg!(feature = "fast-conducted");

/// fv-core's `transport::Side`, every number as an `I`.
#[derive(Copy, Clone, Default)]
pub struct Side {
    pub t: I, pub t_cond: I, pub t_skin: I, pub gas_ml: I, pub half: I, pub excess: I, pub flame_t: I,
    pub flame_heat: I, pub flame_fill: I, pub fuel_g: I, pub reached: I, pub water_g: I,
    pub cap_cond: I, pub cap_skin: I,
    pub permeable: bool, pub wet: bool,
}

/// fv-core's `transport::Flux`.
#[derive(Copy, Clone, Default)]
pub struct Flux { pub energy: I, pub carried: I, pub gas: [I; GASES], pub flame: I, pub film: bool }

/// Energy carried by gas k of mass m at temperature t.
#[inline]
pub fn carried(k: usize, m: I, t: I) -> I {
    // (One divide by 10⁶: the same as two by 10³, each truncating toward zero.)
    let e = mul_div(muli(m, c::GAS_SH[k]), t, i(1_000_000));
    if k == c::VAPOUR { add(e, muli(m, c::LATENT)) } else { e }
}

/// Heat conducted across a face in one tick, given the linear rate's
/// `g·ΔT·dt` (µJ), the face's conductance `g` (µW/K) and the heat
/// capacities of the two stores it joins (nJ/K). Taken implicitly (backward
/// Euler for two stores relaxing toward each other): `g·ΔT·dt / (1 + x)`
/// with `x = 6·g·dt·(1/C_a + 1/C_b)`, each face drawing on a sixth of each
/// cell's store. For a full cell x is ~0.001 and this is the linear rate;
/// for a store holding almost nothing (a cell drained of its gas) it can
/// never pass more heat than brings the two to one temperature, where the
/// explicit rate overshoots and drives the store below absolute zero.
#[inline]
pub fn conducted(linear: I, g: I, ca: I, cb: I) -> I {
    if !gt0(ca) || !gt0(cb) { return I::ZERO }
    let one = I::from_words(0, 1); // 2³²
    let gdt = muli(g, 6 * c::TICK);
    if FAST_CONDUCTED {
        let x = add(shl32_div(gdt, ca), shl32_div(gdt, cb));
        return shl32_div(linear, add(one, x));
    }
    let x = add(mul_div(gdt, one, ca), mul_div(gdt, one, cb));
    mul_div(linear, one, add(one, x))
}

/// Conductance × ΔT × a tick, µJ (two truncations, as fv-core's unit types do).
#[inline]
pub fn heat(g: I, dt: I) -> I { mul_div(mul_div(g, dt, i(1000)), i(c::TICK), i(1000)) }

/// √(g·l·ΔT/T), mm/s, in integers (fv-core takes an f64 square root).
#[inline]
pub fn buoyant_churn(t: I, ambient: I) -> I {
    let dt = max(sub(t, ambient), I::ZERO);
    if iszero(dt) { return I::ZERO }
    isqrt(mul_div(i(9807 * c::CELL_MM), dt, max(ambient, i(1))))
}

/// Flame contact from `from`'s flame gas into `to`'s fuel surface. Into fine
/// fuel: sideways, a flame in burning fuel leans over its neighbour part of
/// the time. Into a dense face: any flame beside it, wherever it is, over
/// the share of the face it fills.
#[inline]
fn touch(from: &Side, to: &Side, axis: u32) -> I {
    if iszero(to.fuel_g) { return I::ZERO }
    // A dense face (a log's) has no pores for flame gas to enter: a flame
    // reaches it only across the face, over the share of the face the flame
    // next to it fills. Fine fuel takes the flame through its own gas, and
    // the leaning flame of fuel beside it.
    let share = if !to.permeable { from.flame_fill }
        else if iszero(from.flame_t) { I::ZERO }
        else if axis != 2 { divi(muli(from.reached, c::FLAME_LEAN), 1000) } else { I::ZERO };
    if iszero(share) || le(i(c::FLAME_CONTACT), to.t_skin) { return I::ZERO }
    let g = divi(mul(min(to.fuel_g, i(c::FLAME_FACE_G)), share), 1000);
    min(heat(g, sub(i(c::FLAME_CONTACT), to.t_skin)), from.flame_heat)
}

/// Conduction, mixing and pressure across one face, lower cell first.
/// `lo`/`hi` are the two cells' gases; `speed` the air speed at the face.
pub fn diffuse_face(lo: &[I; GASES], a: &Side, hi: &[I; GASES], b: &Side, ambient: I, speed: I, axis: u32) -> Flux {
    let mut f = Flux::default();
    f.flame = sub(touch(a, b, axis), touch(b, a, axis));

    // Conduction: two half-cells in series; a solid meeting air goes through the film.
    let ga = widen(max(a.half, i(1)));
    let gb = widen(max(b.half, i(1)));
    let mut g = wdiv(mulw(narrow(ga), narrow(gb)), wadd(ga, gb));
    let (mut ta, mut tb) = (a.t_cond, b.t_cond);
    if a.permeable != b.permeable {
        // A surface meeting air: through the film, from the surface layer.
        let solid = if a.permeable { gb } else { ga };
        // Open water lying on a solid touches it through the water itself,
        // not an air film.
        let film = if axis == 2 && b.wet && !a.permeable { widen(b.water_g) } else { widen(i(c::FILM)) };
        g = wdiv(mulw(narrow(solid), narrow(film)), wadd(solid, film));
        f.film = true;
        if !a.permeable { ta = a.t_skin }
        if !b.permeable { tb = b.t_skin }
    }
    let ca = if f.film && !a.permeable { a.cap_skin } else { a.cap_cond };
    let cb = if f.film && !b.permeable { b.cap_skin } else { b.cap_cond };
    let g = narrow(g);
    f.energy = conducted(heat(g, sub(ta, tb)), g, ca, cb);

    // Mixing: each side sends a share of its gas, by concentration. Eddies
    // come from the wind and from heat itself: hot gas churns at about
    // √(g·l·ΔT/T) (buoyant turbulence, l = a cell), metres a second in a
    // flame. But buoyant eddies are stretched upward: a plume trades gas
    // sideways with the air around it only at its entrainment velocity, α·w
    // with α ≈ 0.1 (Morton, Taylor & Turner 1956). So the churn mixes fully
    // across horizontal faces (up and down) and at a tenth of it across
    // vertical ones.
    let both_gas = gt0(a.gas_ml) && gt0(b.gas_ml);
    if both_gas {
        let mut churn = buoyant_churn(max(a.t, b.t), ambient);
        if axis != 2 { churn = divi(muli(churn, c::ENTRAINMENT), 1000) }
        let q = i(c::MIX_QUANTUM);
        let mut ul = mul(div(add(i(c::STILL_MIX), divi(muli(add(speed, churn), c::TURB_MIX), 1000)), q), q);
        if !(a.permeable && b.permeable) { ul = mul(div(divi(ul, c::SEEP), q), q) }
        ul = min(ul, mul(div(divi(muli(min(a.gas_ml, b.gas_ml), 1000), 8), q), q));
        // Each side sends ul/1000 of its gas_ml: one divide by gas_ml × 1000
        // (the same as by 1000 then gas_ml, both positive).
        let (per_a, per_b) = (muli(a.gas_ml, 1000), muli(b.gas_ml, 1000));
        let mut k = 0;
        while k < GASES {
            let out_a = mul_div(lo[k], ul, per_a);
            let out_b = mul_div(hi[k], ul, per_b);
            f.gas[k] = add(f.gas[k], sub(out_a, out_b));
            f.carried = add(f.carried, sub(carried(k, out_a, a.t), carried(k, out_b, b.t)));
            k += 1;
        }
    }

    // Pressure: gas beyond what fits, per millilitre of room, is the
    // overpressure. The higher side pushes toward the lower, an eighth of the
    // difference over the smaller volume per tick. Into or between solid
    // pores it's a slow seep.
    if both_gas && (!iszero(a.excess) || !iszero(b.excess)) {
        let both_solid = !a.permeable && !b.permeable;
        let vol = min(a.gas_ml, b.gas_ml);
        let over = wsub(wdiv(mulw(a.excess, vol), widen(a.gas_ml)), wdiv(mulw(b.excess, vol), widen(b.gas_ml)));
        let push = narrow(wdiv(over, widen(i(if both_solid { 8 * c::SEEP } else { 8 }))));
        let up = !isneg(push);
        // By value: choosing between two references is a pointer phi, which
        // SPIR-V for WebGPU can't express (rust-gpu rejects it).
        let (from, t_from): ([I; GASES], I) = if up { (*lo, a.t) } else { (*hi, b.t) };
        let mut total = I::ZERO;
        let mut k = 0;
        while k < GASES { total = add(total, from[k]); k += 1 }
        if gt0(total) && !iszero(push) {
            let p = min(abs(push), divi(total, 8));
            let mut k = 0;
            while k < GASES {
                let m = mul_div(p, from[k], total);
                let e = carried(k, m, t_from);
                if up { f.gas[k] = add(f.gas[k], m); f.carried = add(f.carried, e) }
                else { f.gas[k] = sub(f.gas[k], m); f.carried = sub(f.carried, e) }
                k += 1;
            }
        }
    }
    f
}

// ── the buffer layout both kernels and the host share ─────────────────────
// A side: 14 numbers (2 words each), then flags (1 permeable, 2 wet): fv-gpu's.
pub const SIDE_WORDS: usize = 29;
// A cell: its 7 gases first (fv-gpu's cell layout, 20 words).
pub const CELL_WORDS: usize = 20;
// A face job: lower cell, upper cell, axis, speed (mm/s, i32).
pub const JOB_WORDS: usize = 4;
// A flux: energy, carried, gas[7], flame (2 words each), then flags (2 film).
pub const FLUX_WORDS: usize = 21;

#[inline]
fn ld(b: &[u32], o: usize) -> I {
    // Experiment (feature `unchecked`, GPU only): no bounds check per read;
    // WGSL keeps its own (clamped) access, as the hand-written kernel has.
    #[cfg(all(target_arch = "spirv", feature = "unchecked"))]
    unsafe { return I::from_words(*b.get_unchecked(o), *b.get_unchecked(o + 1)) }
    #[allow(unreachable_code)]
    I::from_words(b[o], b[o + 1])
}

pub fn load_side(s: &[u32], cell: usize) -> Side {
    let o = cell * SIDE_WORDS;
    let f = s[o + 28];
    Side {
        t: ld(s, o), t_cond: ld(s, o + 2), t_skin: ld(s, o + 4), gas_ml: ld(s, o + 6), half: ld(s, o + 8),
        excess: ld(s, o + 10), flame_t: ld(s, o + 12), flame_heat: ld(s, o + 14), flame_fill: ld(s, o + 16),
        fuel_g: ld(s, o + 18), reached: ld(s, o + 20), water_g: ld(s, o + 22), cap_cond: ld(s, o + 24), cap_skin: ld(s, o + 26),
        permeable: f & 1 != 0, wet: f & 2 != 0,
    }
}

pub fn load_gas(cells: &[u32], cell: usize) -> [I; GASES] {
    let o = cell * CELL_WORDS;
    let mut g = [I::ZERO; GASES];
    let mut k = 0;
    while k < GASES { g[k] = ld(cells, o + 2 * k); k += 1 }
    g
}

/// The whole job for face `t`: read, work out, write.
#[inline]
pub fn face_job(t: usize, sides: &[u32], cells: &[u32], jobs: &[u32], ambient: I, out: &mut [u32]) {
    let j = t * JOB_WORDS;
    let (lo, hi, axis) = (jobs[j] as usize, jobs[j + 1] as usize, jobs[j + 2]);
    let speed = abs(i(jobs[j + 3] as i32));
    let f = diffuse_face(&load_gas(cells, lo), &load_side(sides, lo), &load_gas(cells, hi), &load_side(sides, hi), ambient, speed, axis);
    let o = t * FLUX_WORDS;
    out[o] = f.energy.lo(); out[o + 1] = f.energy.hi();
    out[o + 2] = f.carried.lo(); out[o + 3] = f.carried.hi();
    let mut k = 0;
    while k < GASES { out[o + 4 + 2 * k] = f.gas[k].lo(); out[o + 5 + 2 * k] = f.gas[k].hi(); k += 1 }
    out[o + 18] = f.flame.lo(); out[o + 19] = f.flame.hi();
    out[o + 20] = if f.film { 2 } else { 0 };
}

//! What of the world's sounds reaches one listener. Integers only, like the
//! events: a creature's hearing must be the same on every machine.
//!
//! The model is cheap and plausible, not exact:
//! - spherical spreading, I = P / 4πr² (r clamped to half a metre);
//! - loss in air by frequency (ISO 9613-1 shaped: ~0.1 dB/km at 63 Hz up
//!   to ~117 dB/km at 8 kHz, 20 °C and 50 % humidity);
//! - muffling by what stands in the way: a ray is walked cell by cell and
//!   each opaque solid cell takes 3 dB (63 Hz) to 14 dB (8 kHz), at most 8
//!   cells deep — real shadows cap near 24 dB anyway [Maekawa 1968];
//! - delay at ~2.92 ms per metre (speed of sound, 343 m/s).
//!
//! Voices are capped: the loudest `max_voices` events keep their place and
//! direction; everything else of a kind folds into one diffuse voice, as a
//! far field would.

use crate::event::{band_of, isqrt, Event, How, Kind, AMBIENT, BANDS, KINDS};
use crate::strike::{Pulse, Strike};
use fv_core::substance::{self, CELL_MM};
use fv_core::world::World;

/// A source nearer than half a metre sounds as if half a metre away, cells².
const NEAREST2: i64 = (500 / CELL_MM) * (500 / CELL_MM);
/// 1/4π per square cell, in parts of 1000 (7 958 for 10 cm cells).
const SPREAD: i64 = 7_958 * 10_000 / (CELL_MM * CELL_MM);
/// Farther from the world than this (cells) a listener is held here: where
/// it stands comes from the page, and nothing below may overflow.
const FAR: i32 = 1 << 14;

/// Per-metre power factors, Q16, per band (10^(−a/10) with a in dB/m from
/// ISO 9613-1 at 20 °C, 50 % RH: 0.0001, 0.0004, 0.001, 0.0019, 0.0037,
/// 0.0097, 0.0328, 0.117 dB/m).
const AIR_Q16: [i64; BANDS] = [65534, 65530, 65521, 65507, 65480, 65390, 65043, 63794];
/// Per opaque solid cell crossed, Q16 power factors (3, 4, 5, 6, 8, 10, 12,
/// 14 dB per 10 cm cell [guess]; capped at [`WALL_CAP`] cells ≈ 24–112 dB,
/// the low bands mimicking diffraction around, after Maekawa's barrier cap).
const WALL_Q16: [i64; BANDS] = [32846, 26090, 20724, 16462, 10387, 6554, 4135, 2609];
const WALL_CAP: u32 = 8;
/// Hearing threshold: 1 pW/m² ≈ 0 dB SPL. Bands below it are dropped.
const FLOOR_PW_M2: i64 = 1;

/// One voice at the listener.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Heard {
    pub kind: Kind,
    pub material: u8,
    pub material2: u8,
    /// From the listener to the source, cells. [0, 0, 0]: no direction (an
    /// ambient or diffuse voice).
    pub towards: [i32; 3],
    /// How long the sound took to get here, µs (~2.92 ms per metre).
    pub delay_us: u32,
    /// Per band: pW/m² at the listener (continuous kinds), or pJ/m²
    /// arriving (transients).
    pub bands: [i64; BANDS],
    /// From the event (a pop's character); 0 for merged voices.
    pub seed: u64,
    /// A far-field voice folded from everything past the cap.
    pub diffuse: bool,
    /// A knock's ringing as it arrives (energies in pJ/m²).
    pub strike: Option<Box<Strike>>,
    /// What the source was doing.
    pub how: How,
}

impl Heard {
    pub fn total(&self) -> i64 { self.bands.iter().sum() }
}

/// Everything of `events` that reaches a listener at `at` (cells), loudest
/// first: at most `max_voices` placed voices, the rest folded into diffuse
/// ones (one per kind). `w` is only read, for what stands in the way.
pub fn hear_all(w: &World, at: [i32; 3], events: &[Event], max_voices: usize) -> Vec<Heard> {
    let at = [at[0].clamp(-FAR, w.nx as i32 + FAR), at[1].clamp(-FAR, w.ny as i32 + FAR), at[2].clamp(-FAR, w.nz as i32 + FAR)];
    // First pass: each event's unobstructed loudness, to rank by.
    let mut ranked: Vec<(i64, usize)> = Vec::with_capacity(events.len());
    for (i, e) in events.iter().enumerate() {
        let quick = if e.at == AMBIENT { e.strength } else {
            let r2 = dist2(e.at, at).max(NEAREST2);
            e.loud().saturating_mul(SPREAD) / (1000 * r2)
        };
        if quick > 0 { ranked.push((quick, i)) }
    }
    // Deterministic order: loudest first, ties by index.
    ranked.sort_unstable_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));

    let mut out: Vec<Heard> = Vec::new();
    // One diffuse accumulator per kind (transient energy and continuous
    // power never mix: kinds are one or the other).
    let mut diffuse: [[i64; BANDS]; KINDS] = [[0; BANDS]; KINDS];
    let mut diffuse_mat: [u8; KINDS] = [0; KINDS];
    let mut patter: Option<crate::drops::Drops> = None;
    let mut far = crate::wind::Stir { air_mm_s: 0, leaves: 0, touches: 0 };
    for (n, &(_, i)) in ranked.iter().enumerate() {
        let e = &events[i];
        if e.at == AMBIENT {
            // At the ears already: the strength is the intensity.
            out.push(Heard { kind: e.kind, material: e.material, material2: e.material2, towards: [0; 3], delay_us: 0, bands: shares(e.strength, &e.bands()), seed: e.seed, diffuse: false, strike: None, how: e.how });
            continue;
        }
        let r2 = dist2(e.at, at).max(NEAREST2);
        let r_cells = isqrt(r2).max(1);
        let base = e.loud().saturating_mul(SPREAD) / (1000 * r2);
        let shaped = shares(base, &e.bands());
        // Air absorption over r metres (r in cells).
        let metres = (r_cells * CELL_MM / 1000) as u32;
        let near = n < max_voices;
        let walls = if near { walls_between(w, e.at, at) } else { 0 };
        let mut bands = [0i64; BANDS];
        let mut any = false;
        for b in 0..BANDS {
            let mut v = shaped[b];
            v = q16_pow(v, AIR_Q16[b], metres);
            if near { v = q16_pow(v, WALL_Q16[b], walls) }
            if v >= FLOOR_PW_M2 { bands[b] = v; any = true }
        }
        if !any { continue }
        if near {
            let towards = [e.at[0] - at[0], e.at[1] - at[1], e.at[2] - at[2]];
            // 2915 µs a metre (1/343 s).
            let delay_us = (r_cells * CELL_MM * 2915 / 1000) as u32 + if let How::Pop(p) = &e.how { p.at_us } else { 0 };
            // Each pitch loses what its octave does on the way.
            let arrive = |hz: u32, pj: i64| { let b = band_of(hz); q16_pow(q16_pow(pj.saturating_mul(SPREAD) / (1000 * r2), AIR_Q16[b], metres), WALL_Q16[b], walls) };
            let strike = e.strike.as_ref().map(|s| {
                let mut s = s.clone();
                let push = |c: &mut Pulse, t: &mut Pulse| { c.pj = arrive(1_000_000 / c.us.max(1), c.pj); t.pj = arrive(500_000 / t.us.max(1), t.pj) };
                for p in s.partials.iter_mut() { p.pj = arrive(p.dhz / 10, p.pj) }
                push(&mut s.click, &mut s.thump);
                for h in s.later.iter_mut() {
                    for (pj, p) in h.ring.iter_mut().zip(&s.partials) { *pj = arrive(p.dhz / 10, *pj) }
                    push(&mut h.click, &mut h.thump);
                }
                s.later.retain(|h| h.energy() > 0);
                s
            });
            out.push(Heard { kind: e.kind, material: e.material, material2: e.material2, towards, delay_us, bands, seed: e.seed, diffuse: false, strike, how: e.how });
        } else if e.strike.is_none() && !matches!(e.how, How::Pop(_)) { // (a knock or a pop past the cap is masked)
            let k = e.kind as usize;
            for b in 0..BANDS { diffuse[k][b] = diffuse[k][b].saturating_add(bands[b]) }
            if diffuse_mat[k] == 0 { diffuse_mat[k] = e.material }
            if let How::Drops(d) = &e.how { match &mut patter { Some(p) => p.touches += d.touches, None => patter = Some(*d) } }
            // Far leaves are still leaves: how many touch adds up.
            if let How::Stir(s) = &e.how { far.leaves += s.leaves; far.touches += s.touches; far.air_mm_s = far.air_mm_s.max(s.air_mm_s) }
        }
    }
    for k in 0..KINDS {
        if diffuse[k].iter().all(|&v| v == 0) { continue }
        out.push(Heard { kind: Kind::from_u8(k as u8).expect("kind"), material: diffuse_mat[k], material2: 0, towards: [0; 3], delay_us: 0, bands: diffuse[k], seed: 0, diffuse: true, strike: None, how: if k == Kind::WindVeg as usize { How::Stir(far) } else if let (true, Some(d)) = (k == Kind::Water as usize, patter) { How::Drops(d) } else { How::Plain } });
    }
    out
}

fn dist2(a: [i32; 3], b: [i32; 3]) -> i64 {
    let d = [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
    d.iter().map(|&v| (v as i64) * (v as i64)).sum()
}

/// `total` split by `shares` (parts of 4096).
fn shares(total: i64, sh: &[u16; BANDS]) -> [i64; BANDS] {
    core::array::from_fn(|b| total.saturating_mul(sh[b] as i64) / 4096)
}

/// v × f^n, with f a Q16 power factor. n ≤ a few hundred: plain repeated
/// multiplication is cheap and exact enough, and wholly deterministic.
fn q16_pow(mut v: i64, f: i64, n: u32) -> i64 {
    for _ in 0..n {
        if v == 0 { return 0 }
        v = ((v as i128 * f as i128) >> 16) as i64;
    }
    v
}

/// Opaque solid cells on the straight line between two cells (both ends
/// left out), capped at [`WALL_CAP`]. A 3-D integer line walk (error terms,
/// no floats): cells not resident at 10 cm count as open, so coarse, far
/// terrain does not muffle — cheap, and wrong only far from the action.
fn walls_between(w: &World, from: [i32; 3], to: [i32; 3]) -> u32 {
    let d = [to[0] - from[0], to[1] - from[1], to[2] - from[2]];
    let steps = d.iter().map(|v| v.abs()).max().unwrap_or(0);
    if steps <= 1 { return 0 }
    let (d, steps) = (d.map(i64::from), steps as i64);
    let cap = WALL_CAP * 100 / CELL_MM as u32; // cells for the cap's 80 cm
    let mut walls = 0u32;
    // p + k·d/steps, rounded, for k = 1..steps−1.
    for k in 1..steps {
        let [x, y, z]: [i64; 3] = core::array::from_fn(|a| from[a] as i64 + (2 * d[a] * k + steps).div_euclid(2 * steps));
        if !w.inside(x, y, z) { continue }
        if let Some(i) = w.try_idx(x as usize, y as usize, z as usize) {
            let c = &w.cells[i];
            if c.substance != substance::NONE && c.has_solid() && !c.permeable(&w.subs) {
                walls += 1;
                if walls >= cap { return WALL_CAP }
            }
        }
    }
    walls * CELL_MM as u32 / 100
}

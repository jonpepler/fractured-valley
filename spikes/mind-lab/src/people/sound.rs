//! Round 2, stage 5 (9.6): **sound is the world sim's business.** A brain outputs speech with an
//! intended loudness (`Deed::say`: what, to whom, how loud: `WHISPER`, `LOW`, `SPEAK`, `SHOUT`);
//! the world keeps the record of sounds made last tick (`World::air`); and each brain senses only
//! what reaches it from that record (`heard`), by the loudness model in use. Round 1's stage 5
//! voice model (levels in decibels, spherical spreading, a barrier, masking by other voices,
//! intelligibility by signal-to-noise ratio) is here, moved out of `world.rs` unchanged, with the
//! older falloff (`loudness`) it replaced in the village.

use super::world::{d2, Utterance, World};
use crate::rng::hash;

/// A cry for help carries this loud (a talk is `SPEAK`).
pub const SHOUT: i32 = 2500;

// ------------------------------------------------------------------------- stage 5: the voice
/// Speech levels at 1 m, in tenths of a decibel (ANSI S3.5-1997 speech levels: normal about 60 dB,
/// raised 66, shouted 77 to 82; a whisper about 30 to 35; a muted voice about 50).
pub fn voice_db(vol: i32) -> i32 { match vol { v if v <= LOW => 500, v if v < 0 => 350, v if v >= SHOUT => 800, _ => 600 } }
/// The village's background noise by day (tenths of a dB): a lived-in rural place, 40 dB(A).
pub const AMBIENT: i32 = 400;
/// A solid landmark near the line between speaker and hearer takes this off (a barrier's insertion
/// loss: 5 to 15 dB for a low wall or a building; one barrier counted).
pub const BARRIER: i32 = 100;
/// Catching speech by signal-to-noise ratio (tenths of a dB): never below `SNR_MIN`, always at or
/// above `SNR_CLEAR`, a hashed roll in between (sentence intelligibility rises from near 0 to near
/// 100% over about -6 to +6 dB SNR for normal hearing).
pub const SNR_MIN: i32 = -60;
pub const SNR_CLEAR: i32 = 60;

/// `10·log10(x)` in tenths of a decibel, for x ≥ 1, in integers: `log2` to 8 fractional bits by
/// repeated squaring, times 10·log10(2) = 3.0103.
pub fn db10(x: u32) -> i32 {
    let x = x.max(1);
    let ip = 31 - x.leading_zeros();
    // x / 2^ip in [1, 2), held in Q30.
    let mut m: u64 = if ip <= 30 { (x as u64) << (30 - ip) } else { (x as u64) >> (ip - 30) };
    let mut frac = 0u32;
    for _ in 0..8 {
        m = (m * m) >> 30;
        frac <<= 1;
        if m >= 2 << 30 { m >>= 1; frac |= 1; }
    }
    let log2_q8 = ((ip as i64) << 8) + frac as i64;
    (log2_q8 * 30103 / 25600) as i32
}

/// The level of utterance `u` heard at `(x, y)` (tenths of a dB): its voice at 1 m, less spherical
/// spreading (6 dB per doubling of distance), less one barrier if a solid landmark stands near the
/// line between (within a cell of it, and not at either end).
pub fn voice_level(w: &World, u: &Utterance, x: i32, y: i32) -> i32 {
    let d2v = d2(u.x, u.y, x, y).max(1) as u32;
    let mut l = voice_db(u.vol) - db10(d2v);
    if w.things.iter().any(|t| t.alive && t.kind.cover() && blocks(u.x, u.y, x, y, t.x, t.y)) { l -= BARRIER; }
    l
}

/// Does a solid thing at `(tx, ty)` stand within a cell of the segment from a to b, away from both ends?
pub fn blocks(ax: i32, ay: i32, bx: i32, by: i32, tx: i32, ty: i32) -> bool {
    if (tx - ax).abs().max((ty - ay).abs()) <= 1 || (tx - bx).abs().max((ty - by).abs()) <= 1 { return false; }
    let (vx, vy, wx, wy) = ((bx - ax) as i64, (by - ay) as i64, (tx - ax) as i64, (ty - ay) as i64);
    let len2 = vx * vx + vy * vy;
    if len2 == 0 { return false; }
    let t = wx * vx + wy * vy;
    if t <= 0 || t >= len2 { return false; }
    // Squared distance from the line, times len2: cross² ≤ len2 (within one cell).
    let cross = wx * vy - wy * vx;
    cross * cross <= len2
}

/// Loudness at `d` cells: `vol · 100 / (100 + d²)` (as in `spikes/brains-talk` (deleted; last at 45e7c201)).
pub fn loudness(vol: i32, d2: i32) -> i32 {
    // Stage 4: a negative volume is a **whisper** of that strength: it falls off much faster
    // (clear at 1 cell, sometimes caught at 2 to 5, never beyond).
    if vol < 0 { return (-vol as i64 * 4 / (4 + d2 as i64)) as i32; }
    (vol as i64 * 100 / (100 + d2 as i64)) as i32
}
/// Stage 4: a whisper's strength (as a negative volume): clear within a cell, never past 5.
pub const WHISPER: i32 = -500;
/// Stage 4: a low voice (a plot): clear within about 6 cells, sometimes caught to 14.
pub const LOW: i32 = -3000;
/// Below this nothing is heard; at or above `CLEAR` everything is. In between, a hashed roll
/// decides whether it is caught or missed (never misheard: no noise is added to what is said).
pub const HEAR_MIN: i32 = 60;
pub const CLEAR: i32 = 300;
pub const SPEAK: i32 = 500;

/// The utterances in the air that person `i` catches this tick: (utterance, loudness,
/// addressed to me). A hashed roll decides the in-between loudnesses.
pub fn heard(w: &World, i: usize) -> Vec<(Utterance, i32, bool)> {
    let p = &w.people[i];
    if p.asleep { return vec![]; }
    if w.village.as_ref().is_some_and(|v| v.voice) { return heard_voice(w, i); }
    let mut out = vec![];
    for u in &w.air {
        if u.speaker == i { continue; }
        let loud = loudness(u.vol, d2(u.x, u.y, p.x, p.y));
        if loud < HEAR_MIN { continue; }
        if loud < CLEAR {
            let miss = (CLEAR - loud) * 1000 / (CLEAR - HEAR_MIN);
            if ((hash(w.seed, w.tick as u64, i as u64, 0x4ea2 ^ u.speaker as u64) % 1000) as i32) < miss { continue; }
        }
        out.push((u.clone(), loud, u.to == Some(i)));
    }
    out
}

/// Stage 5, the voice model: each utterance's level here (`voice_level`) against the noise,
/// which is the background or the loudest other voice here, whichever is louder (one attends to
/// one voice; others mask it). Caught for certain at `SNR_CLEAR`, never below `SNR_MIN`, a
/// hashed roll between. The loudness passed on is the old scale's (`CLEAR` when clear), so the
/// layers that read it are unchanged.
pub fn heard_voice(w: &World, i: usize) -> Vec<(Utterance, i32, bool)> {
    let p = &w.people[i];
    let lv: Vec<i32> = w.air.iter().map(|u| if u.speaker == i { i32::MIN } else { voice_level(w, u, p.x, p.y) }).collect();
    let mut out = vec![];
    for (k, u) in w.air.iter().enumerate() {
        if u.speaker == i { continue; }
        let masker = lv.iter().enumerate().filter(|&(j, _)| j != k).map(|(_, &l)| l).max().unwrap_or(i32::MIN).max(AMBIENT);
        let snr = lv[k] - masker;
        if snr < SNR_MIN { continue; }
        if snr < SNR_CLEAR {
            let catch = (snr - SNR_MIN) * 1000 / (SNR_CLEAR - SNR_MIN);
            if ((hash(w.seed, w.tick as u64, i as u64, 0x4ea3 ^ (k as u64) << 8 ^ u.speaker as u64) % 1000) as i32) >= catch { continue; }
        }
        let loud = HEAR_MIN + (snr - SNR_MIN).clamp(0, SNR_CLEAR - SNR_MIN) * (CLEAR - HEAR_MIN) / (SNR_CLEAR - SNR_MIN);
        out.push((u.clone(), loud, u.to == Some(i)));
    }
    out
}

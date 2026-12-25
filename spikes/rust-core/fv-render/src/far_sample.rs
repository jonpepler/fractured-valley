//! The exposure's sample of far land lit by shares (WO28, view only).
//!
//! Far blocks' light changes every frame with the sky (shader.wgsl
//! `far_lit`), so it can't be sorted once when they're set, as other kept
//! blocks' is. Instead about [`WANT`] of them stand for all: each frame
//! their light is worked out on the CPU from their shares and the sky now
//! (`fv_draw::far_light::FarLight::lit`), each counting for as many blocks
//! as it stands for.
//!
//! The sample is fixed: a block is in it by a hash of where it is in the
//! world (`Shares::key`), never the camera or the frame, so it's the same
//! for every player and frame, steady as the camera pans or turns, and
//! spread evenly over the land. It takes the blocks whose hash is below
//! 2³² / 2^k, with k the least that leaves no more than [`WANT`]: as blocks
//! come and go only a change of k changes it, and the smaller sample is
//! always within the larger.

use fv_draw::far_light::{FarLight, Shares};
use std::collections::BTreeMap;

/// About how many far blocks the sample holds (at most this, and at least
/// half of it once there are as many blocks).
pub const WANT: usize = 4096;

/// One far block, for the sample.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Entry { pub hash: u32, pub shares: Shares, pub top: bool }

impl Entry {
    /// `shares`' block, with its top open or not.
    pub fn new(shares: Shares, top: bool) -> Entry { Entry { hash: mix(shares.key), shares, top } }
}

/// A well-spread hash of a block's place.
fn mix(key: u32) -> u32 {
    let mut x = key.wrapping_mul(0x9e37_79b9) ^ 0x85eb_ca6b;
    x ^= x >> 16;
    x = x.wrapping_mul(0x7feb_352d);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846c_a68b);
    x ^ (x >> 16)
}

/// Every far block held, by group, sorted by hash.
#[derive(Default)]
pub struct FarSample { groups: BTreeMap<u32, Vec<Entry>>, n: usize }

/// The sample's light this frame: on its lit surfaces and on its tops
/// (summed bands, sorted, as the exposure's lists), and how many blocks each
/// stands for.
#[derive(Default, Debug)]
pub struct FarLights { pub lit: Vec<f32>, pub top: Vec<f32>, pub weight: f32 }

impl FarSample {
    /// Group `g`'s far blocks now (none: it holds none).
    pub fn set(&mut self, g: u32, mut entries: Vec<Entry>) {
        if let Some(old) = self.groups.remove(&g) { self.n -= old.len() }
        if entries.is_empty() { return }
        entries.sort_unstable_by_key(|e| e.hash);
        self.n += entries.len();
        self.groups.insert(g, entries);
    }

    /// Far blocks held.
    pub fn len(&self) -> usize { self.n }
    pub fn is_empty(&self) -> bool { self.n == 0 }

    /// The sample's k: it takes hashes below 2³² >> k.
    fn level(&self) -> u32 { let mut k = 0; while k < 32 && self.n >> k > WANT { k += 1 } k }

    /// The sample's light under `light` (lit: above `lit_min`, as the
    /// exposure counts surfaces lit).
    pub fn lights(&self, light: &FarLight, lit_min: f32) -> FarLights {
        if self.n == 0 { return FarLights::default() }
        let k = self.level();
        let below = if k == 0 { u64::MAX } else { (1u64 << 32) >> k };
        let mut out = FarLights { lit: Vec::with_capacity(WANT), top: Vec::with_capacity(WANT), weight: (1u64 << k) as f32 };
        for es in self.groups.values() {
            for e in es.iter().take_while(|e| (e.hash as u64) < below) {
                let l: f32 = light.lit_q(&e.shares).iter().sum();
                if l > lit_min { out.lit.push(l) }
                if e.top { out.top.push(l) }
            }
        }
        out.lit.sort_unstable_by(|a, b| a.total_cmp(b));
        out.top.sort_unstable_by(|a, b| a.total_cmp(b));
        out
    }
}

/// The `q` percentile of `samples` (any order, each counting once),
/// `sorted` (each once) and `sample` (sorted, each counting `weight`): as
/// `percentile_with` over all of them with each of `sample`'s repeated
/// `weight` times.
pub fn percentile_mixed(samples: &[f32], sorted: &[f32], sample: &[f32], weight: f32, q: f32) -> f32 {
    let mut small = samples.to_vec();
    small.sort_unstable_by(|a, b| a.total_cmp(b));
    let total = small.len() as f64 + sorted.len() as f64 + sample.len() as f64 * weight as f64;
    if total <= 0.0 { return 0.0 }
    let k = ((total - 1.0) * q.clamp(0.0, 1.0) as f64).floor();
    let (mut i, mut j, mut m) = (0, 0, 0);
    let mut seen = 0.0f64;
    loop {
        // The smallest left of the three.
        let a = small.get(i).copied().unwrap_or(f32::INFINITY);
        let b = sorted.get(j).copied().unwrap_or(f32::INFINITY);
        let c = sample.get(m).copied().unwrap_or(f32::INFINITY);
        let (v, w) = if a.total_cmp(&b).is_le() && a.total_cmp(&c).is_le() { i += 1; (a, 1.0) } else if b.total_cmp(&c).is_le() { j += 1; (b, 1.0) } else { m += 1; (c, weight as f64) };
        seen += w;
        if seen > k || (i >= small.len() && j >= sorted.len() && m >= sample.len()) { return v }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mixed_with_weight_one_is_the_plain_percentile() {
        let mut seed = 11u64;
        let mut r = || { seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407); (seed >> 40) as f32 / 1000.0 };
        for (n, m, s) in [(0, 0, 5), (5, 3, 0), (3, 0, 9), (40, 9, 17), (1, 1, 1)] {
            let a: Vec<f32> = (0..n).map(|_| r()).collect();
            let mut b: Vec<f32> = (0..m).map(|_| r()).collect();
            let mut c: Vec<f32> = (0..s).map(|_| r()).collect();
            b.sort_unstable_by(|x, y| x.total_cmp(y));
            c.sort_unstable_by(|x, y| x.total_cmp(y));
            let mut all: Vec<f32> = a.iter().chain(&b).chain(&c).copied().collect();
            all.sort_unstable_by(|x, y| x.total_cmp(y));
            for q in [0.0, 0.1, 0.5, 0.75, 1.0] {
                let want = all[((all.len() - 1) as f32 * q) as usize];
                assert_eq!(percentile_mixed(&a, &b, &c, 1.0, q), want, "n {n} m {m} s {s} q {q}");
            }
        }
    }

    #[test]
    fn the_sample_is_nested_and_steady() {
        let shares = |key: u32| Shares { sun: 200, sky: 100, moon: 0, faces: 16, key };
        let mut s = FarSample::default();
        for g in 0..40u32 { s.set(g, (0..500).map(|l| Entry::new(shares(g * 512 + l), l % 2 == 0)).collect()) }
        let f = FarLight { sun: [100.0; 3], to_sun: [0.0, 0.0, 1.0], sky: [10.0; 3], ..Default::default() };
        let a = s.lights(&f, 0.0);
        assert!(a.lit.len() <= WANT && a.lit.len() >= WANT / 3, "{}", a.lit.len());
        // The same blocks again in another order: the same sample.
        let mut t = FarSample::default();
        for g in (0..40u32).rev() { t.set(g, (0..500).rev().map(|l| Entry::new(shares(g * 512 + l), l % 2 == 0)).collect()) }
        assert_eq!(t.lights(&f, 0.0).lit, a.lit);
        assert_eq!(a.weight, 8.0);
    }
}

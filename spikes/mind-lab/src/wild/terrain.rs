//! The stand-in world's ground, from a seed: heights (hills, ridges, hollows), where water drains
//! and gathers (rivers and lakes), vegetation, the natural features that become places, and where
//! villages stand. Built once from the seed and never saved: rebuilding it gives the same bits.
//!
//! The ground is a grid of 300 m patches. Positions elsewhere in the world are in metres.

use super::fixed::{noise, roll};
use std::cmp::Reverse;
use std::collections::BinaryHeap;

/// A patch's side, in metres.
pub const PATCH: i32 = 300;
/// Patches draining this many patches (and more) are rivers; under `STREAM_DRY` they are streams
/// that can run dry.
pub const RIVER: u32 = 260;
pub const STREAM_DRY: u32 = 900;
/// Filled hollows at least this deep (m) hold lakes; shallower ones are wet ground.
pub const LAKE_DEPTH: i32 = 8;
/// One river patch in this many is a place (a stretch of river).
pub const REACH_EVERY: u64 = 9;
/// Food plant places are this much sparser than the vegetation would allow; with `plants4` (on in
/// every mode) each holds and grows this much more.
pub const PLANT_THIN: u64 = 4;

/// What a natural feature is (the world's own label; minds never see it, only what it looks like).
#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub enum Feat {
    /// A lake of this many patches.
    Lake(u16),
    /// A stretch of river or stream draining this many patches.
    Reach(u32),
    Spring,
    Rock,
    Tree,
    /// A food plant: 0 greens (spring), 1 berries (summer), 2 nuts (autumn), 3 roots (all year, lean).
    Plant(u8),
    /// Woodland with dead wood to gather.
    Wood,
}

/// A natural feature: its generator key (stable: from where it is), what it is, and where (m).
#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub struct Feature { pub key: u64, pub feat: Feat, pub x: i32, pub y: i32, pub patch: u32 }

#[derive(Clone, Debug)]
pub struct Terrain {
    pub w: i32, pub h: i32,
    /// Ground height (m), and the height with every hollow filled to its spill point.
    pub height: Vec<i16>,
    pub filled: Vec<i16>,
    /// The patch each patch drains into (`u32::MAX`: off the map), and how many patches drain
    /// through it (itself included).
    pub down: Vec<u32>,
    pub flow: Vec<u32>,
    /// 0 land, 1 river, 2 lake.
    pub water: Vec<u8>,
    /// How far (m) the patch lies below its surroundings (cold air pools here on still nights).
    pub hollow: Vec<u8>,
    /// How far (m) it stands above its surroundings, or below (wind is stronger on tops).
    pub expo: Vec<i16>,
    /// Vegetation, 0..255: food plants, fuel for fire.
    pub veg: Vec<u8>,
    pub features: Vec<Feature>,
    /// Village sites (patch index), in the order they were chosen.
    pub villages: Vec<u32>,
}

impl Terrain {
    pub fn idx(&self, x: i32, y: i32) -> usize { (y * self.w + x) as usize }
    pub fn inside(&self, x: i32, y: i32) -> bool { x >= 0 && y >= 0 && x < self.w && y < self.h }
    /// The patch a point (m) is in, clamped to the map.
    pub fn patch_of(&self, x: i32, y: i32) -> usize { self.idx((x / PATCH).clamp(0, self.w - 1), (y / PATCH).clamp(0, self.h - 1)) }
    pub fn centre(&self, p: usize) -> (i32, i32) { ((p as i32 % self.w) * PATCH + PATCH / 2, (p as i32 / self.w) * PATCH + PATCH / 2) }
    pub fn ground(&self, x: i32, y: i32) -> i32 { self.height[self.patch_of(x, y)] as i32 }

    pub fn build(seed: u64, w: i32, h: i32) -> Terrain {
        let n = (w * h) as usize;
        let mut height = vec![0i16; n];
        for y in 0..h { for x in 0..w {
            let (xx, yy) = (x as i64, y as i64);
            let o = |s: i64, salt: u64| noise(seed, salt, xx, yy, s) as i64 - 500;
            let base = 260 + (o(96, 1) * 700 + o(48, 2) * 340 + o(24, 3) * 160 + o(12, 4) * 70 + o(6, 5) * 30) / 1000;
            // Ridges: sharp crests along a noise's middle line, where a broad mask allows them.
            let r = noise(seed, 6, xx, yy, 40) as i64;
            let crest = (300 - (r - 500).abs() * 600 / 500).max(0);
            let mask = (noise(seed, 7, xx, yy, 128) as i64 - 350).clamp(0, 400);
            height[(y * w + x) as usize] = (base + crest * mask / 400).clamp(5, 3000) as i16;
        } }
        // Fill hollows to their spill points (priority flood from the edges), recording where each
        // patch drains: to the patch that flooded it.
        let mut filled = height.clone();
        let mut down = vec![u32::MAX; n];
        let mut seen = vec![false; n];
        let mut q: BinaryHeap<Reverse<(i16, u32)>> = BinaryHeap::new();
        for y in 0..h { for x in 0..w { if x == 0 || y == 0 || x == w - 1 || y == h - 1 { let i = (y * w + x) as usize; seen[i] = true; q.push(Reverse((height[i], i as u32))); } } }
        let mut order = Vec::with_capacity(n);
        const NB: [(i32, i32); 8] = [(0, -1), (1, 0), (0, 1), (-1, 0), (1, -1), (1, 1), (-1, 1), (-1, -1)];
        while let Some(Reverse((fh, i))) = q.pop() {
            order.push(i);
            let (x, y) = (i as i32 % w, i as i32 / w);
            for (dx, dy) in NB {
                let (nx, ny) = (x + dx, y + dy);
                if nx < 0 || ny < 0 || nx >= w || ny >= h { continue; }
                let j = (ny * w + nx) as usize;
                if seen[j] { continue; }
                seen[j] = true;
                filled[j] = filled[j].max(fh);
                down[j] = i;
                q.push(Reverse((filled[j], j as u32)));
            }
        }
        let mut flow = vec![1u32; n];
        for &i in order.iter().rev() { let d = down[i as usize]; if d != u32::MAX { flow[d as usize] += flow[i as usize]; } }
        let mut t = Terrain { w, h, height, filled, down, flow, water: vec![0; n], hollow: vec![0; n], expo: vec![0; n], veg: vec![0; n], features: vec![], villages: vec![] };
        t.waters(); t.relief(); t.vegetation(seed); t.find_features(seed); t.sites(seed);
        t
    }

    fn waters(&mut self) {
        let n = self.water.len();
        for i in 0..n { if self.filled[i] as i32 - self.height[i] as i32 >= LAKE_DEPTH { self.water[i] = 2; } }
        // Lakes of one or two patches are only damp hollows.
        let mut lab = vec![u32::MAX; n];
        for s in 0..n {
            if self.water[s] != 2 || lab[s] != u32::MAX { continue; }
            let comp = self.component(s, &mut lab);
            if comp.len() < 3 { for &c in &comp { self.water[c] = 0; } }
        }
        for i in 0..n { if self.water[i] == 0 && self.flow[i] >= RIVER { self.water[i] = 1; } }
    }
    /// The lake patches connected to `s` (4-neighbours), labelled `s`.
    fn component(&self, s: usize, lab: &mut [u32]) -> Vec<usize> {
        let mut out = vec![s];
        lab[s] = s as u32;
        let mut k = 0;
        while k < out.len() {
            let c = out[k]; k += 1;
            let (x, y) = (c as i32 % self.w, c as i32 / self.w);
            for (dx, dy) in [(0, -1), (1, 0), (0, 1), (-1, 0)] {
                let (nx, ny) = (x + dx, y + dy);
                if !self.inside(nx, ny) { continue; }
                let j = self.idx(nx, ny);
                if self.water[j] == 2 && lab[j] == u32::MAX { lab[j] = s as u32; out.push(j); }
            }
        }
        out
    }
    /// Hollows and tops: a patch against the mean of the 9 × 9 patches around it.
    fn relief(&mut self) {
        let (w, h) = (self.w as usize, self.h as usize);
        let mut sat = vec![0i64; (w + 1) * (h + 1)];
        for y in 0..h { for x in 0..w { sat[(y + 1) * (w + 1) + x + 1] = self.height[y * w + x] as i64 + sat[y * (w + 1) + x + 1] + sat[(y + 1) * (w + 1) + x] - sat[y * (w + 1) + x]; } }
        for y in 0..h { for x in 0..w {
            let (x0, y0, x1, y1) = (x.saturating_sub(4), y.saturating_sub(4), (x + 5).min(w), (y + 5).min(h));
            let s = sat[y1 * (w + 1) + x1] - sat[y0 * (w + 1) + x1] - sat[y1 * (w + 1) + x0] + sat[y0 * (w + 1) + x0];
            let mean = s / ((x1 - x0) * (y1 - y0)) as i64;
            let d = self.height[y * w + x] as i64 - mean;
            self.expo[y * w + x] = d.clamp(-500, 500) as i16;
            self.hollow[y * w + x] = (-d).clamp(0, 255) as u8;
        } }
    }
    fn vegetation(&mut self, seed: u64) {
        for i in 0..self.veg.len() {
            if self.water[i] != 0 { continue; }
            let (x, y) = (i as i64 % self.w as i64, i as i64 / self.w as i64);
            let wet = (64 - (self.flow[i] as i64).leading_zeros() as i64) * 18; // log2 of the catchment
            let high = (self.height[i] as i64 - 700).max(0) / 3;
            let v = noise(seed, 20, x, y, 20) as i64 * 140 / 1000 + wet + 40 - high;
            self.veg[i] = v.clamp(0, 255) as u8;
        }
    }
    fn find_features(&mut self, seed: u64) {
        let n = self.water.len();
        let mut fs = vec![];
        let put = |p: usize, feat: Feat, salt: u64, fs: &mut Vec<Feature>, t: &Terrain| {
            let (cx, cy) = t.centre(p);
            let j = |k: u64| roll(seed, p as u64, k, salt, 200) as i32 - 100;
            let key = crate::rng::hash(seed, p as u64, salt, 0xfea7);
            fs.push(Feature { key, feat, x: cx + j(1), y: cy + j(2), patch: p as u32 });
        };
        // Lakes: one place each, on the patch nearest its middle.
        let mut lab = vec![u32::MAX; n];
        for s in 0..n {
            if self.water[s] != 2 || lab[s] != u32::MAX { continue; }
            let comp = self.component(s, &mut lab);
            let (sx, sy) = comp.iter().fold((0i64, 0i64), |a, &c| (a.0 + (c as i64 % self.w as i64), a.1 + (c as i64 / self.w as i64)));
            let (mx, my) = (sx / comp.len() as i64, sy / comp.len() as i64);
            // The lake's place is on its shore: the land patch beside it nearest its middle.
            let mut shore: Vec<usize> = vec![];
            for &c in &comp { let (x, y) = (c as i32 % self.w, c as i32 / self.w); for (dx, dy) in [(0, -1), (1, 0), (0, 1), (-1, 0)] { let (nx, ny) = (x + dx, y + dy); if self.inside(nx, ny) && self.water[self.idx(nx, ny)] != 2 { shore.push(self.idx(nx, ny)); } } }
            let Some(p) = shore.into_iter().min_by_key(|&c| { let (x, y) = (c as i64 % self.w as i64, c as i64 / self.w as i64); ((x - mx).pow(2) + (y - my).pow(2), c) }) else { continue };
            let (cx, cy) = self.centre(p);
            fs.push(Feature { key: crate::rng::hash(seed, p as u64, 1, 0xfea7), feat: Feat::Lake(comp.len().min(u16::MAX as usize) as u16), x: cx, y: cy, patch: p as u32 });
        }
        for p in 0..n {
            let (x, y) = (p as i32 % self.w, p as i32 / self.w);
            if x < 2 || y < 2 || x >= self.w - 2 || y >= self.h - 2 { continue; }
            let r = |salt: u64, m: u64| roll(seed, p as u64, 0, salt, m);
            if self.water[p] == 1 { if r(2, REACH_EVERY) == 0 { put(p, Feat::Reach(self.flow[p]), 2, &mut fs, self); } continue; }
            if self.water[p] == 2 { continue; }
            if (40..RIVER).contains(&self.flow[p]) && r(3, 140) == 0 { put(p, Feat::Spring, 3, &mut fs, self); continue; }
            if self.expo[p] > 35 && r(4, 50) == 0 { put(p, Feat::Rock, 4, &mut fs, self); continue; }
            let v = self.veg[p] as u64;
            if (70..170).contains(&v) && r(5, 160) == 0 { put(p, Feat::Tree, 5, &mut fs, self); continue; }
            if r(6, 1000) < v * 2 / 3 / PLANT_THIN {
                let high = self.height[p] > 600;
                let wet = self.flow[p] >= 20;
                let s = match r(7, 4) { 0 => 0, 1 => if wet { 1 } else { 3 }, 2 => if high { 3 } else { 2 }, _ => if v > 150 { 2 } else { 1 } };
                put(p, Feat::Plant(s as u8), 6, &mut fs, self); continue;
            }
            if v >= 150 && r(8, 80) == 0 { put(p, Feat::Wood, 8, &mut fs, self); }
        }
        self.features = fs;
    }
    /// World correction (switch `lakes`): a lake can be drunk from along its shore, not at one
    /// spot. Every `REACH_EVERY`th land patch beside a lake (by hash, as river reaches are chosen)
    /// becomes a place of that lake, after the village sites are chosen (so they don't move).
    /// World correction (switch `woodland`): woodland holds dead wood where it grows. One patch in
    /// `every` of those at vegetation `veg` and over (by hash) becomes a wood stand, besides those
    /// already there, after the village sites are chosen (so they don't move).
    pub fn add_woods(&mut self, seed: u64, veg: u8, every: u64) {
        let taken: std::collections::BTreeSet<u32> = self.features.iter().map(|f| f.patch).collect();
        for p in 0..self.veg.len() {
            if self.water[p] != 0 || self.veg[p] < veg || taken.contains(&(p as u32)) { continue; }
            let (x, y) = (p as i32 % self.w, p as i32 / self.w);
            if x < 2 || y < 2 || x >= self.w - 2 || y >= self.h - 2 { continue; }
            if roll(seed, p as u64, 0, 0x3d0d, every) != 0 { continue; }
            let (cx, cy) = self.centre(p);
            let j = |k: u64| roll(seed, p as u64, k, 0x3d0e, 200) as i32 - 100;
            self.features.push(Feature { key: crate::rng::hash(seed, p as u64, 8, 0xfea7), feat: Feat::Wood, x: cx + j(1), y: cy + j(2), patch: p as u32 });
        }
    }
    pub fn add_shores(&mut self, seed: u64) {
        let n = self.water.len();
        let mut lab = vec![u32::MAX; n];
        let mut size = vec![0u16; n];
        for s in 0..n {
            if self.water[s] != 2 || lab[s] != u32::MAX { continue; }
            let comp = self.component(s, &mut lab);
            let k = comp.len().min(u16::MAX as usize) as u16;
            for &c in &comp { size[c] = k; }
        }
        let taken: std::collections::BTreeSet<u32> = self.features.iter().map(|f| f.patch).collect();
        for p in 0..n {
            if self.water[p] == 2 || taken.contains(&(p as u32)) { continue; }
            let (x, y) = (p as i32 % self.w, p as i32 / self.w);
            let lake = [(0, -1), (1, 0), (0, 1), (-1, 0)].iter().filter_map(|&(dx, dy)| { let (nx, ny) = (x + dx, y + dy); if self.inside(nx, ny) && self.water[self.idx(nx, ny)] == 2 { Some(size[self.idx(nx, ny)]) } else { None } }).max();
            let Some(sz) = lake else { continue };
            if roll(seed, p as u64, 0, 0x540e, REACH_EVERY) != 0 { continue; }
            let (cx, cy) = self.centre(p);
            self.features.push(Feature { key: crate::rng::hash(seed, p as u64, 9, 0xfea7), feat: Feat::Lake(sz), x: cx, y: cy, patch: p as u32 });
        }
    }
    /// Village sites: on dry ground near lasting water, spaced a day's walk or more apart, each
    /// within two days' walk of another.
    fn sites(&mut self, seed: u64) {
        let want = 6 + roll(seed, 0, 0, 0x5173, 5) as usize;
        let lasting: Vec<(i32, i32)> = self.features.iter().filter(|f| matches!(f.feat, Feat::Lake(s) if s >= 6) || matches!(f.feat, Feat::Reach(fl) if fl >= STREAM_DRY)).map(|f| (f.x / PATCH, f.y / PATCH)).collect();
        let mut cands: Vec<(u64, u32)> = vec![];
        for p in 0..self.water.len() {
            let (x, y) = (p as i32 % self.w, p as i32 / self.w);
            if x < 30 || y < 30 || x >= self.w - 30 || y >= self.h - 30 || self.water[p] != 0 || self.height[p] > 700 { continue; }
            if !lasting.iter().any(|&(lx, ly)| (lx - x).abs() <= 8 && (ly - y).abs() <= 8 && (lx - x).abs() + (ly - y).abs() >= 3) { continue; }
            cands.push((roll(seed, p as u64, 0, 0x5174, 1 << 40), p as u32));
        }
        cands.sort();
        for gap in [120i64, 105, 90] {
            let mut v: Vec<u32> = vec![];
            for &(_, p) in &cands {
                let (x, y) = ((p as i32 % self.w) as i64, (p as i32 / self.w) as i64);
                let d = |q: u32| { let (qx, qy) = ((q as i32 % self.w) as i64, (q as i32 / self.w) as i64); super::fixed::dist(qx - x, qy - y) };
                if v.iter().all(|&q| d(q) >= gap) && (v.is_empty() || v.iter().any(|&q| d(q) <= 2 * gap + 40)) { v.push(p); }
                if v.len() == want { break; }
            }
            if v.len() >= 6 || gap == 90 { self.villages = v; return; }
        }
    }
}

//! **Distance walked** (a measure only; never saved, hashed or read by a mind or the world): per
//! person-day, the metres each living body walked on its own legs (`world::WalkTick`, the
//! sub-steps' sum the body's energy is billed for; a carried child walks nothing), and walks to
//! water. Held by the run outside the minds and `Sim::meas`, like the habit studies
//! (`Sim::study`); off with the mode part `nostudy`.
//!
//! A day here is a run day (`Sim::day`, from 6 in the morning), so a checkpoint, always between
//! run days, closes one. The counter is not in checkpoints (their files are unchanged): a run
//! resumed from one starts it afresh there, so a month counted from a month's checkpoint is whole;
//! only a walk under way at the checkpoint is cut in two (its part after is a walk of its own).
//!
//! **A walk** is a run of ticks in which the body moved, for one thing (the handle walked to or
//! used; a walk on a bearing; a flight): it ends at the first tick without moving, or when what
//! it moves for changes. **A walk to water** is one for a drink or to a water place (lake, stream,
//! spring, well, water store), or one that ends in drinking (a drink in its last moving tick or
//! the tick after).

use super::sense::Outcome;
use super::world::{WalkTick, World, DAY_S, START};

#[derive(Clone, Copy, Debug, Default)]
struct Seg { m: i64, key: u64, water: bool, drank: bool }

/// The counter: today's metres per slot, the walks under way, and since the last `take`, every
/// closed person-day's metres and the walks.
#[derive(Clone, Debug)]
pub struct Walks {
    /// The run day being counted (`u32::MAX`: not started).
    day: u32,
    today: Vec<i64>,
    seg: Vec<Seg>,
    days: Vec<u32>,
    walks: u64, walks_m: i64, water: u64, water_m: i64,
}
impl Default for Walks { fn default() -> Walks { Walks { day: u32::MAX, today: vec![], seg: vec![], days: vec![], walks: 0, walks_m: 0, water: 0, water_m: 0 } } }

/// A stretch's summary (`Walks::summary`): person-days and their metres (mean, and nearest-rank
/// median, 90th and 99th percentiles), walks, and walks to water (how many, metres).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct WalkSum { pub person_days: u64, pub mean: f64, pub p50: u32, pub p90: u32, pub p99: u32, pub max: u32, pub walks: u64, pub walks_m: i64, pub water: u64, pub water_m: i64 }
impl WalkSum {
    pub const CSV_HEAD: &'static str = "person_days,mean_m,median_m,p90_m,p99_m,max_m,walks,walks_km,water_walks,water_km";
    pub fn csv(&self) -> String { format!("{},{:.0},{},{},{},{},{},{:.1},{},{:.1}", self.person_days, self.mean, self.p50, self.p90, self.p99, self.max, self.walks, self.walks_m as f64 / 1e3, self.water, self.water_m as f64 / 1e3) }
    pub fn line(&self) -> String {
        format!("person-days {} walked m a person-day: mean {:.0} median {} p90 {} p99 {} max {}; walks {} ({:.1} km); to water {} ({:.1} km, mean {:.0} m)", self.person_days, self.mean, self.p50, self.p90, self.p99, self.max,
            self.walks, self.walks_m as f64 / 1e3, self.water, self.water_m as f64 / 1e3, if self.water > 0 { self.water_m as f64 / self.water as f64 } else { 0.0 })
    }
    pub fn json(&self) -> String {
        format!("{{\"person_days\": {}, \"mean_m\": {:.0}, \"median_m\": {}, \"p90_m\": {}, \"p99_m\": {}, \"walks_to_water\": {}, \"water_km\": {:.1}}}", self.person_days, self.mean, self.p50, self.p90, self.p99, self.water, self.water_m as f64 / 1e3)
    }
}

impl Walks {
    fn close(&mut self, i: usize) {
        let s = std::mem::take(&mut self.seg[i]);
        if s.m <= 0 { return; }
        self.walks += 1; self.walks_m += s.m;
        if s.water || s.drank { self.water += 1; self.water_m += s.m; }
    }
    /// After a world tick: its walking (`World::walk_log`) into the counts, and a run day that
    /// has ended closed for every living body.
    pub fn tick(&mut self, w: &World) {
        let Some(log) = w.walk_log.as_ref() else { return };
        let n = w.bodies.len();
        if self.today.len() < n { self.today.resize(n, 0); self.seg.resize(n, Seg::default()); }
        // (The tick began at `t - TICK`, in the day being counted.)
        let day = |t: u64| (t.saturating_sub(START) / DAY_S) as u32;
        if self.day == u32::MAX { self.day = day(w.t - super::world::TICK); }
        for (i, b) in w.bodies.iter().enumerate() {
            if !b.alive { self.today[i] = 0; self.seg[i] = Seg::default(); continue; }
            let x: WalkTick = log.get(i).copied().unwrap_or_default();
            let drank = b.outcomes.iter().any(|o| matches!(o, Outcome::Drank { .. }));
            if x.m > 0 {
                if self.seg[i].m > 0 && self.seg[i].key != x.key { self.close(i); }
                let s = &mut self.seg[i];
                s.m += x.m; s.key = x.key; s.water = x.water; s.drank |= drank;
                self.today[i] += x.m;
            } else if self.seg[i].m > 0 {
                self.seg[i].drank |= drank;
                self.close(i);
            }
        }
        let now = day(w.t);
        if now != self.day {
            for (i, b) in w.bodies.iter().enumerate() {
                if b.alive { self.days.push(self.today[i].clamp(0, u32::MAX as i64) as u32); }
                self.today[i] = 0;
            }
            self.day = now;
        }
    }
    /// The person-days and walks since the last `take` (or the start).
    pub fn summary(&self) -> WalkSum {
        let mut v = self.days.clone();
        v.sort_unstable();
        let n = v.len();
        let rank = |p: u64| if n == 0 { 0 } else { v[((p as usize * n).div_ceil(100)).clamp(1, n) - 1] };
        WalkSum { person_days: n as u64, mean: if n == 0 { 0.0 } else { v.iter().map(|&x| x as f64).sum::<f64>() / n as f64 }, p50: rank(50), p90: rank(90), p99: rank(99), max: v.last().copied().unwrap_or(0),
            walks: self.walks, walks_m: self.walks_m, water: self.water, water_m: self.water_m }
    }
    /// `summary`, then start a new stretch (walks under way and today's metres carry on).
    pub fn take(&mut self) -> WalkSum {
        let s = self.summary();
        self.days.clear(); self.walks = 0; self.walks_m = 0; self.water = 0; self.water_m = 0;
        s
    }
}

//! What minds reacting at human speed would cost (12.34). A benchmark only: nothing here changes
//! a run, and nothing runs unless asked (`human_speed` binary, or `measure`).
//!
//! It runs a village as usual and, before each tick, times on a copy of each person what the
//! three rates of 12.34 would run:
//!
//! - **A reflex check** (every 0.1 s): sensing the world (`World::sense`, `World::heard`) and the
//!   mind's reflex test (`Mind::reflex`: pain rising, a creature in sight, something coming at me,
//!   what my intent is about in sight).
//! - **A perception and habit step** (every 0.25 s): a whole mind tick under stage E's need-change
//!   gate (`clear`) when the gate lets the glance act: senses, prediction and surprise, modulators,
//!   the habits, a one-hop glance, choosing and acting. The stand-in is the existing tick, so it
//!   is the honest cost of today's code, not of a step written to be cheap.
//! - **A full think** only when the gate holds the glance back (a need risen, a surprise, pain),
//!   and for imagining. Its cost is measured on the ticks where it happened.
//!
//! The real run's own tick is timed too (`today`), so the comparison is with the same village.

use super::checkpoint::{advance, RunSpec};
use crate::people::scenarios::DAY;
use std::hint::black_box;
use std::time::Instant;

/// Game seconds in a mind tick (4 felt minutes, 12.13).
pub const TICK_S: u64 = 240;

#[derive(Clone, Copy, Debug, Default)]
pub struct Tally { pub n: u64, pub ns: u64 }
impl Tally {
    fn add(&mut self, ns: u64) { self.n += 1; self.ns += ns; }
    pub fn us(&self) -> f64 { if self.n == 0 { 0.0 } else { self.ns as f64 / self.n as f64 / 1000.0 } }
}

/// Timings over `days` measured days (after `warm` days not measured).
#[derive(Clone, Debug, Default)]
pub struct Speed {
    pub people: usize, pub days: u32,
    /// Reflex checks (all person-ticks, asleep or not).
    pub reflex: Tally,
    /// Mind ticks on copies, by kind: awake and acting on the glance; awake and thinking it
    /// through; asleep; no think (the person's tier or gate skipped it).
    pub glance: Tally, pub full: Tally, pub asleep: Tally, pub skipped: Tally,
    /// Of those ticks, the time inside spreading activation (`think`): glance-acted, full.
    pub spread_glance: Tally, pub spread_full: Tally,
    /// Each night's sleep (consolidation), per person.
    pub night: Tally,
    /// The real run's people pass (wall time of the brains, people and animals), per person-tick.
    pub real_ns: u64,
}

/// Time a village of `spec` for `days` days after `warm` unmeasured ones.
pub fn measure(spec: &RunSpec, warm: u32, days: u32) -> Speed {
    let s = spec.setup();
    let mut v = spec.build();
    advance(&mut v, &s, warm * DAY, 1);
    measure_from(v, &s, days)
}
/// Time a valley (e.g. one loaded from a checkpoint) for `days` more days.
pub fn measure_from(mut v: crate::people::sim::Valley, s: &crate::village::runs::Setup, days: u32) -> Speed {
    let s = s.clone();
    crate::think::TIME_THINK.store(true, std::sync::atomic::Ordering::Relaxed);
    let mut out = Speed { people: v.folk.len(), days, ..Speed::default() };
    let order: Vec<usize> = (0..v.folk.len()).collect();
    for _ in 0..days * DAY {
        crate::village::runs::set_tiers(&mut v, &s);
        let night = v.w.script.iter().any(|(at, e)| *at == v.w.tick && *e == crate::people::world::Event::Night);
        // Copies step against the world as it stands at the start of the tick, as the real pass
        // does (`pre_step` has run there; here only the start-of-tick parts the senses read differ).
        let mut w = v.w.clone();
        w.pre_step();
        for i in 0..v.folk.len() {
            if w.people[i].away { continue; }
            let p = &v.folk[i];
            let t = Instant::now();
            let sense = w.sense(i, false);
            let heard = w.heard(i);
            let r = p.m.reflex(&sense);
            black_box((r, heard.len()));
            out.reflex.add(t.elapsed().as_nanos() as u64);
            if night {
                let mut q = p.clone();
                let sn = w.sense(i, true);
                let t = Instant::now();
                q.night(&sn);
                out.night.add(t.elapsed().as_nanos() as u64);
                continue;
            }
            let mut q = p.clone();
            let th0 = crate::think::THINK_NS.with(|c| c.get().0);
            let t = Instant::now();
            let d = crate::village::life::think(&mut q, &w);
            let ns = t.elapsed().as_nanos() as u64;
            let th = crate::think::THINK_NS.with(|c| c.get().0) - th0;
            black_box(d);
            let thought = q.village.as_ref().is_some_and(|l| l.thought);
            match (thought, w.people[i].asleep, q.m.last.skipped) {
                (false, _, _) => out.skipped.add(ns),
                (true, true, _) => out.asleep.add(ns),
                (true, false, true) => { out.glance.add(ns); out.spread_glance.add(th); }
                (true, false, false) => { out.full.add(ns); out.spread_full.add(th); }
            }
        }
        let b0 = v.brain_ns;
        v.step(1, &order);
        out.real_ns += v.brain_ns - b0;
        v.w.log.clear(); v.w.said.clear();
    }
    crate::think::TIME_THINK.store(false, std::sync::atomic::Ordering::Relaxed);
    out
}

/// The cost model, per mind.
#[derive(Clone, Copy, Debug)]
pub struct Model {
    /// Today: µs per mind tick (all ticks), and per game-day including the night's sleep.
    pub today_tick_us: f64, pub today_day_us: f64,
    /// Human speed: µs per mind per game-second (awake, asleep, averaged over the day), and per game-day.
    pub awake_s_us: f64, pub asleep_s_us: f64, pub mean_s_us: f64, pub day_us: f64,
    /// Of a game-day's cost: reflexes, perception steps, full thinks, sleep.
    pub parts: [f64; 4],
    /// Full thinks per person per game-day, and the share of the day awake.
    pub full_per_day: f64, pub awake_share: f64,
}
pub fn model(s: &Speed) -> Model {
    let pd = (s.people as f64 * s.days as f64).max(1.0);
    let ticks = (s.glance.n + s.full.n + s.asleep.n + s.skipped.n).max(1) as f64;
    let today_tick_us = (s.glance.ns + s.full.ns + s.asleep.ns + s.skipped.ns) as f64 / ticks / 1000.0;
    let night_day = s.night.ns as f64 / 1000.0 / pd;
    let today_day_us = today_tick_us * ticks / pd + night_day;
    let awake_ticks = (s.glance.n + s.full.n) as f64;
    let awake_share = awake_ticks / ticks;
    let full_per_day = s.full.n as f64 / pd;
    let sec_day = (DAY as u64 * TICK_S) as f64;
    // Awake: 10 reflex checks and 4 perception steps a second, plus the full thinks spread over the awake seconds.
    let awake_secs = (awake_share * sec_day).max(1.0);
    let think_extra = (s.full.us() - s.glance.us()).max(0.0);
    let awake_s_us = 10.0 * s.reflex.us() + 4.0 * s.glance.us() + full_per_day * think_extra / awake_secs;
    // Asleep: reflex checks (they return at once while asleep, but the senses are still read) and an asleep step at 4 Hz.
    let asleep_s_us = 10.0 * s.reflex.us() + 4.0 * s.asleep.us();
    let mean_s_us = awake_share * awake_s_us + (1.0 - awake_share) * asleep_s_us;
    let day_us = mean_s_us * sec_day + night_day;
    let parts = [10.0 * s.reflex.us() * sec_day, 4.0 * sec_day * (awake_share * s.glance.us() + (1.0 - awake_share) * s.asleep.us()), full_per_day * think_extra, night_day];
    Model { today_tick_us, today_day_us, awake_s_us, asleep_s_us, mean_s_us, day_us, parts, full_per_day, awake_share }
}

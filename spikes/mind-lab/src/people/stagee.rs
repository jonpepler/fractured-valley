//! Habits stage E (decisions 12.21–12.24), each behind its own switch (off by default):
//!
//! - **Acting without thinking when the choice is clear** (12.21, `S5Config::clear`): the mind's
//!   `think::Params::skip_margin` is this person's own threshold, a seed that drifts (`Clear`).
//! - **Being kept at a distance** (12.22, `distance`): "they come to me less than they used to",
//!   against my own history of each person (`Distance`); and "they came to me" is an ordinary
//!   outcome for the chains and habits (credited as finding company), with no judged code.
//! - **Body clocks** (12.23, `clock`): when sleep pressure peaks, per person, drifting (`Clock`).
//! - **Values drift with the people around you** (12.24, `mimic`, with `seeds`): smell aversion and
//!   the fire's warmth drift towards the reactions I see in others (`Mimic`).
//!
//! Every value written here by hand is listed in the stage E note.

use super::person::Person;
use super::world::d2;
use crate::rng::hash;
use std::hash::Hash;
use crate::store::Store;

const SALT: u64 = 0x57a9e;

// ------------------------------------------------------------------ 12.21 acting without thinking

/// The threshold's range (per mille ahead of the next place): seeded in `CLEAR_LO..CLEAR_HI`;
/// drifts within `CLEAR_MIN..CLEAR_MAX`.
pub const CLEAR_LO: i32 = 250;
pub const CLEAR_HI: i32 = 1000;
pub const CLEAR_MIN: i32 = 50;
pub const CLEAR_MAX: i32 = 3000;

#[derive(Clone, Debug, Default, Hash, PartialEq, Eq)]
pub struct Clear {
    pub margin: i32, pub start: i32, pub pace: i32,
    pub prev_skipped: bool,
    /// Measures: thinks, those acted on without thinking, and of those, followed by a surprise.
    pub thinks: u32, pub skips: u32, pub skip_surprised: u32,
}
impl Clear {
    pub fn new(seed: u64, i: usize) -> Clear {
        let m = CLEAR_LO + (hash(seed, i as u64, SALT, 1) % (CLEAR_HI - CLEAR_LO + 1) as u64) as i32;
        Clear { margin: m, start: m, pace: 8 + (hash(seed, i as u64, SALT, 2) % 25) as i32, ..Default::default() }
    }
}

// ------------------------------------------------------------------ 12.22 being kept at a distance

/// Days a person must have been seen before "less than they used to" is judged.
pub const DIST_DAYS: u16 = 10;
/// The long run and the recent window, as running rates: a step of 1/`SLOW` and 1/`FAST`.
pub const SLOW: i32 = 20;
pub const FAST: i32 = 4;
/// "Less": the recent rate below this share (per mille) of the long-run one.
pub const LESS: i32 = 600;
/// Only for someone who used to come at least this often (per mille of days seen).
pub const USED_TO: i32 = 300;

#[derive(Clone, Debug, Default, Hash, PartialEq, Eq)]
pub struct Distance {
    pub seen: Vec<bool>, pub came: Vec<bool>, pub last_xy: Vec<(i32, i32)>,
    /// Per person: long-run and recent rates of coming to me on days I saw them (per mille), days
    /// seen, and whether I now hold that they keep away.
    pub slow: Vec<i32>, pub fast: Vec<i32>, pub days: Vec<u16>, pub away: Vec<bool>,
    /// Someone came to me since the last think (an outcome for the chains and habits).
    pub welcomed: bool,
    /// (Review E, M4; measures) per person, each day I saw them: (night, came to me).
    pub log: Vec<Vec<(u16, bool)>>,
    /// Measures: tonight's new "kept at a distance" (who), and counts.
    pub flagged_tonight: Vec<u16>, pub flags: u32, pub checks: u32,
}

// ------------------------------------------------------------------ 12.23 body clocks

/// The extra sleep pressure (a cue to fatigue and to rest) in the part of the day my clock peaks.
pub const CLOCK_CUE: i32 = 400;

#[derive(Clone, Debug, Default, Hash, PartialEq, Eq)]
pub struct Clock {
    /// How many parts of the day before the evening my sleep pressure peaks, in thousandths of a
    /// part (0: the evening, as everyone's always has; up to 3,500: the morning).
    pub shift: i32, pub start: i32, pub pace: i32,
    /// Today: the part of the day I slept in daylight, if I did.
    pub napped: Option<u8>,
    /// Measures: ticks slept in daylight.
    pub nap_ticks: u32,
    /// (Review E, H3) like for like (`clockall`): everyone gets the cue at their own peak, the
    /// evening included.
    pub all: bool,
}
impl Clock {
    pub fn new(seed: u64, i: usize) -> Clock {
        // 60% peak in the evening; the rest earlier, up to the morning.
        let r = hash(seed, i as u64, SALT, 3) % 1000;
        let shift = if r < 600 { 0 } else { 500 + (hash(seed, i as u64, SALT, 4) % 3001) as i32 };
        Clock { shift, start: shift, pace: 8 + (hash(seed, i as u64, SALT, 5) % 25) as i32, ..Default::default() }
    }
    /// The part of the day (`api::TOD_NAMES`) my sleep pressure peaks in, if not the evening.
    pub fn peak(&self) -> Option<usize> {
        let k = ((self.shift + 500) / 1000) as usize;
        (k > 0).then(|| super::api::EVENING.saturating_sub(k))
    }
}

// ------------------------------------------------------------------ 12.24 values drift with people

/// (Review E, H2) the null's fixed share moving off (per mille): about the share seen across stage E's runs.
pub const NULL_SHARE: i32 = 7;

#[derive(Clone, Debug, Default, Hash, PartialEq, Eq)]
pub struct Mimic {
    /// (Review E, H2) the fixed-target null (`S5Config::mimic_null`).
    pub null: bool,
    pub last_xy: Vec<(i32, i32)>,
    /// Today: others I saw move away from someone dirty I could smell, or stay by them; evenings:
    /// others I saw at the fire, or away from it.
    pub averse: u32, pub tolerant: u32, pub at_fire: u32, pub away: u32,
    /// Measures, the whole run.
    pub seen_averse: u32, pub seen_tolerant: u32,
}

impl Person {
    /// Stage E, after a think: acting without thinking (12.21) drifts; being kept at a distance
    /// (12.22) and values drifting with people (12.24) watch; a body clock (12.23) notes naps.
    pub fn stage_e_after(&mut self, s: &crate::mind::Sense, w: &super::world::World) {
        let Some(s5) = self.s5.as_ref() else { return };
        let (has_clear, has_dist, has_clock, has_mimic) = (s5.clear.is_some(), s5.distance.is_some(), s5.clock.is_some(), s5.mimic.is_some());
        let tod = self.sensed_tod(w);
        let dark = super::chains::warmth_is_the_place(tod);
        if has_clear {
            let surprised = self.m.last.percepts.iter().any(|p| p.error >= crate::mind::IGNORE_BELOW) || !self.m.last.absent.is_empty();
            let skipped = self.m.last.skipped;
            let c = self.s5.as_mut().unwrap().clear.as_mut().unwrap();
            // A clear choice acted on and then a surprise: more careful; and without one, a little bolder.
            if c.prev_skipped { if surprised { c.margin += (CLEAR_MAX - c.margin) / c.pace; c.skip_surprised += 1; } else { c.margin -= (c.margin - CLEAR_MIN) / (4 * c.pace); } }
            c.prev_skipped = skipped;
            c.thinks += 1; c.skips += skipped as u32;
            let m = c.margin;
            self.m.params.skip_margin = m;
        }
        let n = self.pnode.len();
        let me = (s.body.x, s.body.y);
        let seen: Vec<(usize, i32, i32)> = self.m.last.percepts.iter().filter(|p| self.m.last.now(p)).filter_map(|p| (0..n).find(|&j| j != self.i && self.pnode[j] == p.node).map(|j| (j, p.x, p.y))).collect();
        if has_dist {
            let x = self.s5.as_mut().unwrap().distance.as_mut().unwrap();
            if x.seen.len() < n { x.seen.resize(n, false); x.came.resize(n, false); x.last_xy.resize(n, (-1, -1)); x.slow.resize(n, 0); x.fast.resize(n, 0); x.days.resize(n, 0); x.away.resize(n, false); }
            let talk2 = super::world::TALK * super::world::TALK;
            for &(j, jx, jy) in &seen {
                x.seen[j] = true;
                let (px, py) = x.last_xy[j];
                let now = d2(jx, jy, me.0, me.1);
                if px >= 0 && now <= talk2 && now < d2(px, py, me.0, me.1) { if !x.came[j] { x.welcomed = true; } x.came[j] = true; }
                x.last_xy[j] = (jx, jy);
            }
        }
        if has_clock && !dark && matches!(self.m.last.action, Some(crate::mind::Action::Sleep)) {
            let c = self.s5.as_mut().unwrap().clock.as_mut().unwrap();
            c.napped = Some(tod as u8); c.nap_ticks += 1;
        }
        if has_mimic {
            let smelt: Vec<usize> = s.smell.iter().filter_map(|&(id, _)| super::world::person_of(id, n)).filter(|&k| k != self.i).collect();
            let camp = self.lex.iter().find(|l| l.0 == super::world::CAMP).and_then(|l| self.m.store.anchor(l.1)).map(|a| a.xy());
            let x = self.s5.as_mut().unwrap().mimic.as_mut().unwrap();
            if x.last_xy.len() < n { x.last_xy.resize(n, (-1, -1)); }
            let r2 = super::rhythms::SMELL_R * super::rhythms::SMELL_R;
            for &k in &smelt {
                let Some(&(_, kx, ky)) = seen.iter().find(|q| q.0 == k) else { continue };
                for &(j, jx, jy) in &seen {
                    if j == k { continue; }
                    let (px, py) = x.last_xy[j];
                    if px < 0 || d2(px, py, kx, ky) > r2 { continue; }
                    // They were by someone dirty: did they move off, or stay?
                    if d2(jx, jy, kx, ky) > r2 { x.averse += 1; x.seen_averse += 1; } else if (jx, jy) == (px, py) { x.tolerant += 1; x.seen_tolerant += 1; }
                }
            }
            if tod == super::api::EVENING { if let Some((cx, cy)) = camp {
                let fr = super::rhythms::FIRE_R * super::rhythms::FIRE_R;
                for &(_, jx, jy) in &seen { if d2(jx, jy, cx, cy) <= fr { x.at_fire += 1; } else { x.away += 1; } }
            } }
            for &(j, jx, jy) in &seen { x.last_xy[j] = (jx, jy); }
        }
    }

    /// Stage E (12.22, 12.23, 12.24), a night.
    pub fn stage_e_night(&mut self) {
        let Some(s5) = self.s5.as_ref() else { return };
        if s5.distance.is_some() {
            let night = self.m.nights.min(u16::MAX as u32) as u16;
            let mut surprise = vec![];
            let x = self.s5.as_mut().unwrap().distance.as_mut().unwrap();
            x.flagged_tonight.clear();
            for j in 0..x.seen.len() {
                if !x.seen[j] || j == self.i { continue; }
                let c = if x.came[j] { 1000 } else { 0 };
                if x.log.len() < x.seen.len() { x.log.resize(x.seen.len(), vec![]); }
                x.log[j].push((night, x.came[j]));
                x.slow[j] += (c - x.slow[j]) / SLOW; x.fast[j] += (c - x.fast[j]) / FAST;
                if x.days[j] == 0 { x.slow[j] = c; x.fast[j] = c; }
                x.days[j] = x.days[j].saturating_add(1);
                if x.days[j] < DIST_DAYS || x.slow[j] < USED_TO { x.away[j] = false; continue; }
                x.checks += 1;
                let less = (x.fast[j] as i64) * 1000 < x.slow[j] as i64 * LESS as i64;
                if less && !x.away[j] { x.flagged_tonight.push(j as u16); x.flags += 1; surprise.push(j); }
                x.away[j] = less;
            }
            x.seen.iter_mut().for_each(|v| *v = false); x.came.iter_mut().for_each(|v| *v = false);
            for j in surprise { self.s5_surprise(j, super::tom::CH_CLOSE, false); }
        }
        if let Some(c) = self.s5.as_mut().unwrap().clock.as_mut() {
            // Drifts towards when I did sleep in daylight; without a nap, slowly back to the evening.
            match c.napped.take() {
                Some(t) => { let target = ((super::api::EVENING as i32 - t as i32).clamp(0, 4)) * 1000; c.shift += (target - c.shift) / c.pace; }
                None => { c.shift -= c.shift / (4 * c.pace); }
            }
        }
        let s5 = self.s5.as_mut().unwrap();
        if let (Some(x), Some(sd)) = (s5.mimic.as_mut(), s5.seeds.as_mut()) {
            use super::seeds::{HI, LO};
            let to = |v: i32, t: i32, k: i32| v + (t - v) / k;
            // (Review E, H2) the null (`mimicnull`): the same drift, at the same moments, towards a fixed
            // share (`NULL_SHARE`, about the share seen moving off across the runs), carrying no
            // information from anyone.
            if x.averse + x.tolerant > 0 { let t = if x.null { LO + (HI - LO) * NULL_SHARE / 1000 } else { LO + (HI - LO) * x.averse as i32 / (x.averse + x.tolerant) as i32 }; sd.smell = to(sd.smell, t, 2 * sd.pace[1]); }
            if x.at_fire + x.away > 0 { let t = LO + (HI - LO) * x.at_fire as i32 / (x.at_fire + x.away) as i32; sd.fire = to(sd.fire, t, 2 * sd.pace[0]); }
            x.averse = 0; x.tolerant = 0; x.at_fire = 0; x.away = 0;
            // (Review E, H2) a new day: where I last saw people is forgotten (no move across a night).
            x.last_xy.iter_mut().for_each(|v| *v = (-1, -1));
        }
    }

    /// Stage E (12.23) before a think: my body clock's sleep pressure, in the part of the day it peaks.
    pub fn clock_cues(&self, tod: usize, cues: &mut Vec<(u32, i32)>) {
        if let Some(c) = self.s5.as_ref().and_then(|x| x.clock.as_ref()) { if c.peak() == Some(tod) || (c.all && c.peak().is_none() && tod == super::api::EVENING) { cues.push((self.ids.fatigue, CLOCK_CUE)); cues.push((self.ids.rest, CLOCK_CUE)); } }
    }
    /// Stage E (12.22): someone came to me since the last think (taken once).
    pub fn take_welcomed(&mut self) -> bool {
        self.s5.as_mut().and_then(|x| x.distance.as_mut()).is_some_and(|d| std::mem::take(&mut d.welcomed))
    }
    /// Stage E (12.22): someone came to me since the last think (not taken).
    pub fn welcomed(&self) -> bool { self.s5.as_ref().and_then(|x| x.distance.as_ref()).is_some_and(|d| d.welcomed) }
    /// Stage E: does sleep in daylight count where it happens (a napper's seed, or a body clock that peaks by day)?
    pub fn day_sleep_counts(&self) -> bool {
        self.s5.as_ref().is_some_and(|x| x.seeds.as_ref().is_some_and(|sd| sd.naps()) || x.clock.as_ref().is_some_and(|c| c.peak().is_some()))
    }
}

/// Stage E: a person's stage E parts, by the switches on (seeded by valley and person).
pub fn found(p: &mut Person, st: &mut super::stage5::Stage5, seed: u64, i: usize) {
    // (Review E, L1) social drift moves seeds: without them it would silently do nothing.
    assert!(!st.cfg.mimic || st.cfg.seeds, "mimic needs seeds");
    if st.cfg.clear { let c = Clear::new(seed, i); p.m.params.skip_margin = c.margin; st.clear = Some(Box::new(c)); }
    if st.cfg.clock || st.cfg.clock_all { st.clock = Some(Box::new(Clock { all: st.cfg.clock_all, ..Clock::new(seed, i) })); }
    if let Some(m) = st.mimic.as_mut() { m.null = st.cfg.mimic_null; }
}

/// (Review E, M4) the "less than they used to" rule replayed over one person's days seen (came or
/// not), in the order given: for each day, (checked, raised). The same arithmetic as the night's.
pub fn replay(seq: &[bool]) -> Vec<(bool, bool)> {
    let (mut slow, mut fast, mut days, mut away) = (0i32, 0i32, 0u16, false);
    seq.iter().map(|&came| {
        let c = if came { 1000 } else { 0 };
        slow += (c - slow) / SLOW; fast += (c - fast) / FAST;
        if days == 0 { slow = c; fast = c; }
        days = days.saturating_add(1);
        if days < DIST_DAYS || slow < USED_TO { away = false; return (false, false); }
        let less = (fast as i64) * 1000 < slow as i64 * LESS as i64;
        let raised = less && !away;
        away = less;
        (true, raised)
    }).collect()
}

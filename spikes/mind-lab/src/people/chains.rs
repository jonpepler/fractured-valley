//! Habits S2 (decision 12.2 B's first step): **recording thought chains, with no habits.** Each
//! mind keeps, bounded per day, what it chose and why, so sleep could later compile what recurs:
//!
//! - **a choice** starts whenever the place the mind is going for changes (the place it walks to,
//!   or the place it stays, eats or sleeps at), or it starts or stops a danger response;
//! - **its context**: the strongest nodes of the workspace when it chose (`CTX_N`), how active the
//!   drives were (hunger, thirst, tiredness, evening, night), the people on its mind and out of
//!   sight, and where it was;
//! - **the chain**: the workspace's strongest nodes on the thinks up to and including the choice
//!   (`BACK` snapshots of `SNAP_N`);
//! - **the outcome**: whether the body got there, whether it ate, drank or slept there, whether it
//!   saw someone it had on its mind there, and whether getting there was a surprise (a prediction
//!   broken).
//!
//! In sleep the day's choices are tallied into a table of patterns (`Tally`, at most `TABLE_CAP`
//! a mind), and the day's record is cleared. The table counts, per pattern and target, how often
//! the context came up with that choice and how often the outcome was good. The patterns are S1's
//! four (by the inputs S1's habits listen to) and one generic one (the three strongest nodes of
//! the context): that is what S3 would compile from.
//!
//! Recording reads the mind and the body and writes only this record: it changes no choice.

use super::person::Person;
use super::world::World;
use crate::mind::{Action, IGNORE_BELOW, OPTION_AT};
use crate::rng::StateHasher;
use std::hash::{Hash, Hasher};

/// Workspace nodes kept as a choice's context, and per snapshot of the chain.
pub const CTX_N: usize = 6;
pub const SNAP_N: usize = 5;
/// Snapshots in a chain (the thinks up to and including the choice).
pub const BACK: usize = 3;
/// Choices kept a day (more are counted, not kept).
pub const EP_DAY: usize = 128;
/// Patterns kept a mind (the weakest goes).
pub const TABLE_CAP: usize = 512;
/// A drive counts in a context at this activation (as a habit's input fires).
pub const DRIVE_AT: i32 = OPTION_AT;

/// The drives read at a choice: hunger, thirst, fatigue, evening, night.
pub const DRIVES: usize = 5;
pub const D_HUNGER: usize = 0;
pub const D_THIRST: usize = 1;
pub const D_FATIGUE: usize = 2;
pub const D_EVENING: usize = 3;
pub const D_NIGHT: usize = 4;

/// Pattern kinds: the generic one, then S1's four.
pub const P_GENERIC: u8 = 0;
pub const P_FED: u8 = 1;
pub const P_WHERE: u8 = 2;
pub const P_HOME: u8 = 3;
pub const P_WATER: u8 = 4;
pub const P_NAMES: [&str; 5] = ["generic", "fed", "where", "home", "water"];

#[derive(Clone, Debug, Hash, PartialEq, Eq)]
pub struct Ep {
    pub start: u32,
    pub ctx: Vec<u32>,
    pub chain: Vec<Vec<u32>>,
    pub drives: [i16; DRIVES],
    /// People on the mind and out of sight when it chose.
    pub absent: Vec<u16>,
    pub from: i32,
    pub from_water: bool,
    /// 0 walk, 1 stay, 2 eat, 3 sleep, 4 a danger response.
    pub kind: u8,
    pub target: i32,
    pub arrived: bool, pub ate: bool, pub drank: bool, pub slept: bool,
    pub saw: Vec<u16>,
    pub surprised: bool,
    pub end: u32,
}
impl Ep {
    pub fn bytes(&self) -> usize { 4 + 4 * self.ctx.len() + self.chain.iter().map(|c| 4 * c.len()).sum::<usize>() + 2 * DRIVES + 2 * (self.absent.len() + self.saw.len()) + 4 + 1 + 1 + 4 + 5 + 4 }
    pub fn good(&self) -> bool { self.ate || self.drank || self.slept || !self.saw.is_empty() }
}

/// A pattern and target, and what came of it: times its context came up with this choice, times
/// the outcome was good, the first and last night.
#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub struct Tally { pub p: u8, pub target: i32, pub who: i32, pub n: u32, pub good: u32, pub first: u32, pub last: u32 }

/// Measures only (never hashed, never read by a mind).
#[derive(Clone, Debug, Default)]
pub struct ChainStats {
    pub eps: u64, pub dropped: u64, pub units: u64, pub max_day_bytes: usize, pub day_bytes_sum: u64, pub days: u64,
    /// Per pattern kind: choices whose context matched; of them, good.
    pub ctx: [u64; 5], pub ctx_good: [u64; 5],
    /// Good repeats per (pattern kind, target, who) per month (for windows in a year): (key, month, good).
    pub months: Vec<((u8, i32, i32), u16, u32)>,
    /// The generic key's recurrence: choices whose key had already come up at least 4 times before.
    pub generic_rep5: u64,
}

#[derive(Clone, Debug, Default)]
pub struct Chains {
    pub cur: Option<Ep>,
    pub done: Vec<Ep>,
    pub back: Vec<Vec<u32>>,
    pub table: Vec<Tally>,
    /// Body at the last think (hunger, thirst; −1 none), as habits S1 reads it.
    pub body: (i32, i32),
    pub stats: ChainStats,
}
impl Hash for Chains {
    fn hash<H: Hasher>(&self, h: &mut H) { self.cur.hash(h); self.done.hash(h); self.back.hash(h); self.table.hash(h); self.body.hash(h); }
}
impl Chains {
    pub fn new() -> Chains { Chains { body: (-1, -1), ..Chains::default() } }
    pub fn bytes(&self) -> usize { self.cur.as_ref().map_or(0, |e| e.bytes()) + self.done.iter().map(|e| e.bytes()).sum::<usize>() + self.back.iter().map(|b| 4 * b.len()).sum::<usize>() + self.table.len() * 21 + 8 }
    fn generic_key(ctx: &[u32]) -> i32 {
        let mut t: Vec<u32> = ctx.iter().take(3).copied().collect();
        t.sort_unstable();
        let mut h = StateHasher::new(0xc4a1);
        for x in t { h.write_u32(x); }
        (h.finish() & 0x7fff_ffff) as i32
    }
    fn bump(&mut self, p: u8, target: i32, who: i32, good: bool, night: u32) {
        self.stats.units += 1 + (usize::BITS - self.table.len().leading_zeros()) as u64;
        match self.table.iter_mut().find(|t| t.p == p && t.target == target && t.who == who) {
            Some(t) => { t.n += 1; t.good += good as u32; t.last = night; }
            None => {
                if self.table.len() >= TABLE_CAP {
                    // The weakest goes: fewest good, then fewest, then oldest.
                    let k = (0..self.table.len()).min_by_key(|&k| (self.table[k].good, self.table[k].n, self.table[k].last, k)).unwrap();
                    self.table.remove(k);
                }
                self.table.push(Tally { p, target, who, n: 1, good: good as u32, first: night, last: night });
            }
        }
        if good {
            let month = (night / 30) as u16;
            match self.stats.months.iter_mut().find(|m| m.0 == (p, target, who) && m.1 == month) { Some(m) => m.2 += 1, None => self.stats.months.push(((p, target, who), month, 1)) }
        }
    }
    /// Sleep: tally the day's choices, then clear the day's record.
    pub fn night(&mut self, night: u32) {
        if let Some(e) = self.cur.take() { self.done.push(e); }
        let day_b: usize = self.done.iter().map(|e| e.bytes()).sum();
        self.stats.max_day_bytes = self.stats.max_day_bytes.max(day_b); self.stats.day_bytes_sum += day_b as u64; self.stats.days += 1;
        let done = std::mem::take(&mut self.done);
        for e in &done {
            let g = e.good();
            let gk = Self::generic_key(&e.ctx);
            if self.table.iter().any(|t| t.p == P_GENERIC && t.target == e.target && t.who == gk && t.n >= 4) { self.stats.generic_rep5 += 1; }
            self.bump(P_GENERIC, e.target, gk, g, night);
            if e.kind == 4 || e.target < 0 { continue; }
            if e.drives[D_HUNGER] as i32 >= DRIVE_AT { self.stats.ctx[1] += 1; self.stats.ctx_good[1] += e.ate as u64; self.bump(P_FED, e.target, -1, e.ate, night); }
            for &j in &e.absent { let s = e.saw.contains(&j); self.stats.ctx[2] += 1; self.stats.ctx_good[2] += s as u64; self.bump(P_WHERE, e.target, j as i32, s, night); }
            if [D_EVENING, D_NIGHT, D_FATIGUE].iter().any(|&d| e.drives[d] as i32 >= DRIVE_AT) { self.stats.ctx[3] += 1; self.stats.ctx_good[3] += e.slept as u64; self.bump(P_HOME, e.target, -1, e.slept, night); }
            if e.drives[D_THIRST] as i32 >= DRIVE_AT && !e.from_water && e.target != e.from { self.stats.ctx[4] += 1; self.stats.ctx_good[4] += e.drank as u64; self.bump(P_WATER, e.target, -1, e.drank, night); }
        }
        self.back.clear();
        self.body = (-1, -1);
    }
}

impl Person {
    /// After a think: the chain so far, a new choice if the target changed, and the outcome.
    pub fn chain_after(&mut self, w: &World) {
        if self.s5.as_ref().is_none_or(|s| s.chains.is_none()) { return; }
        let tick = w.tick;
        let (bx, by) = (w.people[self.i].x, w.people[self.i].y);
        let here = self.m.place_index_at(bx, by).map_or(-1, |p| p as i32);
        let (kind, target) = match self.m.last.action {
            Some(Action::WalkTo { x, y }) => (0u8, self.m.place_index_at(x, y).map_or(-2, |p| p as i32)),
            Some(Action::Stay) => (1, here), Some(Action::Eat { .. }) => (2, here), Some(Action::Sleep) => (3, here),
            Some(_) => (4, -3), None => return,
        };
        let ws: Vec<u32> = self.m.last.ws.clone();
        let insight: Vec<u32> = self.m.last.percepts.iter().filter(|p| self.m.last.now(p)).map(|p| p.node).collect();
        let ids = self.ids;
        let drive = |n: u32| if n == u32::MAX { 0 } else { self.m.act(n).clamp(0, 1000) as i16 };
        let drives = [drive(ids.hunger), drive(ids.thirst), drive(ids.fatigue), drive(ids.tod[super::api::EVENING]), drive(ids.tod[super::api::NIGHT_TOD])];
        let absent: Vec<u16> = (0..self.pnode.len()).filter(|&j| j != self.i && ws.iter().take(CTX_N).any(|&n| n == self.pnode[j]) && !insight.contains(&self.pnode[j])).map(|j| j as u16).collect();
        let seen_people: Vec<u16> = (0..self.pnode.len()).filter(|&j| j != self.i && insight.contains(&self.pnode[j])).map(|j| j as u16).collect();
        let from_water = here >= 0 && self.m.expect[here as usize][crate::mind::key(super::world::Kind::Water.k(), false)] as i32 >= IGNORE_BELOW;
        let surprised = self.m.last.percepts.iter().any(|p| p.error >= IGNORE_BELOW) || !self.m.last.absent.is_empty();
        let hunger = w.village.as_ref().map_or(0, |v| v.hunger[self.i]);
        let thirst = w.people[self.i].thirst;
        let c = self.s5.as_mut().unwrap().chains.as_mut().unwrap();
        let snap: Vec<u32> = ws.iter().take(SNAP_N).copied().collect();
        c.stats.units += snap.len() as u64;
        c.back.push(snap);
        if c.back.len() > BACK { c.back.remove(0); }
        let new = c.cur.as_ref().is_none_or(|e| e.target != target || (e.kind == 4) != (kind == 4));
        if new {
            if let Some(e) = c.cur.take() { if c.done.len() < EP_DAY { c.done.push(e); } else { c.stats.dropped += 1; } }
            let e = Ep { start: tick, ctx: ws.iter().take(CTX_N).copied().collect(), chain: c.back.clone(), drives, absent, from: here, from_water, kind, target, arrived: false, ate: false, drank: false, slept: false, saw: vec![], surprised: false, end: tick };
            c.stats.units += (e.ctx.len() + e.chain.iter().map(|x| x.len()).sum::<usize>() + e.absent.len()) as u64;
            c.stats.eps += 1;
            c.cur = Some(e);
        }
        let (h0, t0) = c.body;
        let ate = h0 >= 0 && h0 - hunger >= super::bighabit::FELT_DROP;
        let drank = t0 >= 0 && t0 - thirst >= super::bighabit::FELT_DROP;
        c.body = (hunger, thirst);
        let e = c.cur.as_mut().unwrap();
        e.end = tick;
        if here >= 0 && here == e.target {
            if !e.arrived { e.arrived = true; e.surprised = surprised; }
            if ate { e.ate = true; }
            if drank { e.drank = true; }
            for &j in &e.absent.clone() { if seen_people.contains(&j) && !e.saw.contains(&j) { e.saw.push(j); } }
        }
    }

    /// A night: sleep where I lie counts for the choice under way; then the day is tallied.
    pub fn chain_night(&mut self, x: i32, y: i32) {
        if self.s5.as_ref().is_none_or(|s| s.chains.is_none()) { return; }
        let here = self.m.place_index_at(x, y).map_or(-1, |p| p as i32);
        let night = self.m.nights;
        let c = self.s5.as_mut().unwrap().chains.as_mut().unwrap();
        if let Some(e) = c.cur.as_mut() { if here >= 0 && e.target == here { e.slept = true; e.arrived = true; } }
        c.night(night);
    }
}

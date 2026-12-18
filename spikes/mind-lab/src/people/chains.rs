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

/// Habits S3: what a choice adds to S2's record: the part of the day it was made in, the rhythm
/// drives (cold, lonely, dirty), whether it warmed, met company or got clean there, and when the
/// first good outcome came. Hashed only when `hashed` (rhythms or growing on), so S2's pins stand.
#[derive(Clone, Debug, Default, Hash, PartialEq, Eq)]
pub struct EpExt { pub tod: u8, pub rd: [i16; 3], pub warmed: bool, pub met: bool, pub washed: bool, pub good_at: u32, pub hashed: bool,
    /// When the body got to the target (relief from the rhythms counts only soon after, `CONTIG`).
    pub arr_at: u32 }
/// Habits S3: relief from cold, loneliness or dirt is credited to a place only if it is felt within
/// this many ticks of getting there (temporal contiguity). Without it, the sun's warmth at dawn was
/// credited to wherever a mind stood (found on the first look: superstitious habits).
pub const CONTIG: u32 = 12;
/// Habits S3: warmth is credited to a place only when the mind senses it is evening or night: by
/// day the sun warms everyone, wherever they are. A species-level sense, hand-written (contiguity
/// alone still credited sunrise to wherever a mind arrived at dawn). (Review L1: from the sensed
/// part of the day; the first version read the world's light level.)
pub fn warmth_is_the_place(tod: usize) -> bool { tod == super::api::EVENING || tod == super::api::NIGHT_TOD }

/// The drives a grown habit can be keyed on, and the outcome that meets each: hunger (ate),
/// thirst (drank), fatigue (slept), cold (warmed up), lonely (found company), dirty (got clean).
pub const NEEDS: usize = 6;
pub const NEED_NAMES: [&str; NEEDS] = ["hunger", "thirst", "fatigue", "cold", "lonely", "dirty"];

#[derive(Clone, Debug, PartialEq, Eq)]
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
    /// (Review finding 3) people on the mind and out of sight whose last-seen place (in my own
    /// model of them) is the target: a walk towards them.
    pub toward: Vec<u16>,
    /// Habits S3: see `EpExt`.
    pub ext: EpExt,
}
impl Hash for Ep {
    fn hash<H: Hasher>(&self, h: &mut H) {
        self.start.hash(h); self.ctx.hash(h); self.chain.hash(h); self.drives.hash(h); self.absent.hash(h); self.from.hash(h); self.from_water.hash(h); self.kind.hash(h); self.target.hash(h);
        self.arrived.hash(h); self.ate.hash(h); self.drank.hash(h); self.slept.hash(h); self.saw.hash(h); self.surprised.hash(h); self.end.hash(h); self.toward.hash(h);
        if self.ext.hashed { self.ext.hash(h); }
    }
}
impl Ep {
    /// Habits S3: how active need `d` (`NEED_NAMES`) was at the choice, and whether it was met there.
    pub fn need(&self, d: usize) -> (i32, bool) {
        match d { 0 => (self.drives[D_HUNGER] as i32, self.ate), 1 => (self.drives[D_THIRST] as i32, self.drank), 2 => (self.drives[D_FATIGUE] as i32, self.slept),
            3 => (self.ext.rd[0] as i32, self.ext.warmed), 4 => (self.ext.rd[1] as i32, self.ext.met), _ => (self.ext.rd[2] as i32, self.ext.washed) }
    }
    pub fn bytes(&self) -> usize { 2 * self.toward.len() + 4 + 4 * self.ctx.len() + self.chain.iter().map(|c| 4 * c.len()).sum::<usize>() + 2 * DRIVES + 2 * (self.absent.len() + self.saw.len()) + 4 + 1 + 1 + 4 + 5 + 4 }
    pub fn good(&self) -> bool { self.ate || self.drank || self.slept || !self.saw.is_empty() }
    /// Habits S3: any need met, the rhythms' included.
    pub fn good3(&self) -> bool { self.good() || self.ext.warmed || self.ext.met || self.ext.washed }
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
    /// The generic key's recurrence: choices whose key had already come up at least 4 times before.
    pub generic_rep5: u64,
    /// (Review finding 3) walks towards someone's last-seen place: (towards, pairs) for people on
    /// the mind and out of sight, and for people not on the mind and out of sight.
    pub toward_in: u64, pub pairs_in: u64, pub toward_out: u64, pub pairs_out: u64,
}
/// The habit studies' counters (measures only: never hashed, never read by a mind), kept apart
/// from the mind's own record (R4 S2): a run may hold them outside its minds, or not at all.
/// They grow without bound, so in a long run they were the largest thing a mind held.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Study {
    /// Good repeats per (pattern kind, target, who) per month (for windows in a year): (key, month, good).
    pub months: Vec<((u8, i32, i32), u16, u32)>,
    /// (Review finding 2) exact counts, never capped, for the null model: per key, (choices, good).
    /// Keys: (pattern, target, who) in its context, for patterns 0–4; (T_ALL, target, −1) every
    /// choice of the target and how many met any need; (T_ATE / T_SLEPT / T_DRANK, target, −1)
    /// choices of the target that ate / slept / drank, in any context; (T_KEY, −1, generic key)
    /// choices with that context key; (T_N, −1, −1) choices tallied for patterns 1–4.
    pub full: std::collections::BTreeMap<(u8, i32, i32), (u32, u32)>,
    /// S3's tallies by need and part of day, for the null models with rhythms on and off
    /// (`grow::Grow`, uncapped).
    pub tod_full: super::grow::Grow,
}
pub const T_ALL: u8 = 9;
pub const T_ATE: u8 = 10;
pub const T_SLEPT: u8 = 11;
pub const T_DRANK: u8 = 12;
pub const T_KEY: u8 = 13;
pub const T_N: u8 = 14;

/// One mind's recurrence for one pattern, against a null model (review finding 2): its best
/// target in the pattern's context (by good repeats), how many good outcomes that target had in
/// any context, and the share of the mind's choices that were in the context. Under the null
/// (context labels shuffled over the mind's choices), the good repeats in context are binomial
/// over the target's good outcomes, at that share.
#[derive(Clone, Copy, Debug, Default)]
pub struct Recur { pub good_in: u32, pub n_in: u32, pub good_all: u32, pub share: f64, pub expected: f64, pub p: f64, pub targets: u32, pub top_share: f64 }

/// P(X ≥ k) for X ~ Binomial(n, p).
pub fn binom_tail(n: u32, k: u32, p: f64) -> f64 {
    if k == 0 { return 1.0; }
    if p <= 0.0 { return 0.0; }
    if p >= 1.0 { return 1.0; }
    let (mut lt, mut sum) = (0.0f64, 0.0f64);
    // log C(n, i) p^i (1-p)^(n-i), summed for i ≥ k.
    let lp = p.ln(); let lq = (1.0 - p).ln();
    let mut lc = 0.0f64; // log C(n, 0)
    for i in 0..=n {
        if i > 0 { lc += ((n - i + 1) as f64).ln() - (i as f64).ln(); }
        if i >= k { lt = lc + i as f64 * lp + (n - i) as f64 * lq; sum += lt.exp(); }
    }
    let _ = lt;
    sum.min(1.0)
}

impl Study {
    fn month(&mut self, p: u8, target: i32, who: i32, good: bool, night: u32) {
        if good {
            let month = (night / 30) as u16;
            match self.months.iter_mut().find(|m| m.0 == (p, target, who) && m.1 == month) { Some(m) => m.2 += 1, None => self.months.push(((p, target, who), month, 1)) }
        }
    }
    /// A night's choices into the counters (`s2`: S2's table was tallied, so its months are kept).
    pub fn absorb(&mut self, done: &[Ep], night: u32, s2: bool) {
        for e in done.iter().filter(|_| s2) {
            let gk = Chains::generic_key(&e.ctx);
            self.month(P_GENERIC, e.target, gk, e.good(), night);
            if e.kind == 4 || e.target < 0 { continue; }
            if e.drives[D_HUNGER] as i32 >= DRIVE_AT { self.month(P_FED, e.target, -1, e.ate, night); }
            for &j in &e.absent { self.month(P_WHERE, e.target, j as i32, e.saw.contains(&j), night); }
            if [D_EVENING, D_NIGHT, D_FATIGUE].iter().any(|&d| e.drives[d] as i32 >= DRIVE_AT) { self.month(P_HOME, e.target, -1, e.slept, night); }
            if e.drives[D_THIRST] as i32 >= DRIVE_AT && !e.from_water && e.target != e.from { self.month(P_WATER, e.target, -1, e.drank, night); }
        }
        let f = &mut self.full;
        let mut add = |k: (u8, i32, i32), good: bool| { let v = f.entry(k).or_insert((0, 0)); v.0 += 1; v.1 += good as u32; };
        for e in done {
            let gk = Chains::generic_key(&e.ctx);
            add((P_GENERIC, e.target, gk), e.good());
            add((T_ALL, e.target, -1), e.good());
            add((T_KEY, -1, gk), false);
            if e.kind == 4 || e.target < 0 { continue; }
            add((T_N, -1, -1), false);
            if e.ate { add((T_ATE, e.target, -1), true); }
            if e.slept { add((T_SLEPT, e.target, -1), true); }
            if e.drank { add((T_DRANK, e.target, -1), true); }
            if e.drives[D_HUNGER] as i32 >= DRIVE_AT { add((P_FED, e.target, -1), e.ate); add((P_FED, -1, -1), false); }
            for &j in &e.absent { add((P_WHERE, e.target, j as i32), e.saw.contains(&j)); }
            if !e.absent.is_empty() { add((P_WHERE, -1, -1), false); }
            if [D_EVENING, D_NIGHT, D_FATIGUE].iter().any(|&d| e.drives[d] as i32 >= DRIVE_AT) { add((P_HOME, e.target, -1), e.slept); add((P_HOME, -1, -1), false); }
            if e.drives[D_THIRST] as i32 >= DRIVE_AT && !e.from_water && e.target != e.from { add((P_WATER, e.target, -1), e.drank); add((P_WATER, -1, -1), false); }
        }
        for e in done { if e.kind != 4 && e.target >= 0 { self.tod_full.tally(e, u32::MAX); } }
    }
    fn get(&self, k: (u8, i32, i32)) -> (u32, u32) { self.full.get(&k).copied().unwrap_or((0, 0)) }
    /// The recurrence of pattern `p` (1–4, or 0 generic) in this mind, against the null.
    pub fn recur(&self, p: u8) -> Recur {
        let n_all = if p == 0 { self.full.iter().filter(|(k, _)| k.0 == T_ALL).map(|(_, v)| v.0).sum::<u32>() } else { self.get((T_N, -1, -1)).0 };
        if n_all == 0 { return Recur::default(); }
        let outcome = |t: i32| -> u32 { match p { 0 => self.get((T_ALL, t, -1)).1, 1 => self.get((T_ATE, t, -1)).0, 3 => self.get((T_SLEPT, t, -1)).0, 4 => self.get((T_DRANK, t, -1)).0, _ => 0 } };
        let mut best = Recur::default();
        let mut best_key: Option<(u32, u32, i32, i32)> = None;
        let mut best_k = (0i32, 0i32);
        let mut goods: Vec<u32> = vec![];
        for (k, v) in self.full.range((p, i32::MIN, i32::MIN)..=(p, i32::MAX, i32::MAX)) {
            if p != 0 && k.1 < 0 { continue; }
            goods.push(v.1);
            let key = (v.1, v.0, -k.1, -k.2);
            if best_key.is_none_or(|b| key > b) { best_key = Some(key); best_k = (k.1, k.2); best.good_in = v.1; best.n_in = v.0; }
        }
        if best_key.is_none() { return best; }
        best.good_all = outcome(best_k.0).max(best.good_in);
        // The share of the mind's choices in this context: the generic key's own count, or the
        // pattern's choices in context.
        best.share = if p == 0 { self.get((T_KEY, -1, best_k.1)).0 as f64 / n_all as f64 } else { self.get((p, -1, -1)).0 as f64 / n_all as f64 };
        best.expected = best.good_all as f64 * best.share;
        best.p = binom_tail(best.good_all, best.good_in, best.share.min(1.0));
        best.targets = goods.iter().filter(|&&g| g > 0).count() as u32;
        let tot: u32 = goods.iter().sum();
        best.top_share = if tot > 0 { best.good_in as f64 / tot as f64 } else { 0.0 };
        best
    }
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
    /// Habits S3: the rhythm levels at the last think (cold, lonely, dirty; −1 none), and whether
    /// the extension is part of the mind's state (rhythms or growing on).
    pub rbody: [i32; 3], pub ext_on: bool,
    /// Habits S3: the grower's tallies (`grow`), with growing on.
    pub grow: Option<Box<super::grow::Grow>>,
    /// The habit studies' counters (`Study`), when this mind holds them (as every mind did).
    /// `None`: held outside the mind (`out` carries each night's choices there), or not kept.
    pub study: Option<Box<Study>>,
    /// With `study` held outside: each night's choices, (night, S2's table tallied, choices),
    /// until the run takes them (after every tick, so never at a save).
    pub out: Vec<(u32, bool, Vec<Ep>)>,
    /// The run holds this mind's study outside it (else, with no `study`, none is kept).
    pub held_out: bool,
}
impl Hash for Chains {
    fn hash<H: Hasher>(&self, h: &mut H) {
        self.cur.hash(h); self.done.hash(h); self.back.hash(h); self.table.hash(h); self.body.hash(h);
        if self.ext_on { self.rbody.hash(h); }
        if let Some(g) = &self.grow { g.hash(h); }
    }
}
impl Chains {
    pub fn new() -> Chains { Chains { body: (-1, -1), rbody: [-1; 3], study: Some(Box::default()), ..Chains::default() } }
    pub fn bytes(&self) -> usize { self.grow.as_ref().map_or(0, |g| g.bytes()) + self.cur.as_ref().map_or(0, |e| e.bytes()) + self.done.iter().map(|e| e.bytes()).sum::<usize>() + self.back.iter().map(|b| 4 * b.len()).sum::<usize>() + self.table.len() * 21 + 8 }
    pub fn generic_key(ctx: &[u32]) -> i32 {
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
        let _ = (good, night);
    }
    /// Sleep: tally the day's choices, then clear the day's record.
    pub fn night(&mut self, night: u32) {
        if let Some(e) = self.cur.take() { self.done.push(e); }
        let day_b: usize = self.done.iter().map(|e| e.bytes()).sum();
        self.stats.max_day_bytes = self.stats.max_day_bytes.max(day_b); self.stats.day_bytes_sum += day_b as u64; self.stats.days += 1;
        let done = std::mem::take(&mut self.done);
        // (Habits S3: with growing on, its own tallies replace S2's table.)
        let s2 = self.grow.is_none();
        for e in done.iter().filter(|_| s2) {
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
        // (Measures only) the studies' counters, in the mind or outside it.
        match self.study.as_mut() { Some(st) => st.absorb(&done, night, s2), None => if self.held_out { self.out.push((night, s2, done.clone())); } }
        if let Some(g) = self.grow.as_mut() { for e in &done { if e.kind != 4 && e.target >= 0 { g.tally(e, super::grow::CAP); } } }
        self.back.clear();
        self.body = (-1, -1);
        self.rbody = [-1; 3];
    }
}

impl Person {
    /// After a think: the chain so far, a new choice if the target changed, and the outcome.
    pub fn chain_after(&mut self, w: &World, body: &crate::mind::Body) {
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
        // (Review finding 3) people on the mind and out of sight, by stage 5's question's own rule
        // (in the workspace, or active past `OPTION_AT`), strongest first, at most `CTX_N`. The
        // first version needed them in the six strongest nodes, which caught about 1% of the
        // questions.
        let mut on_mind: Vec<(i32, usize)> = (0..self.pnode.len()).filter(|&j| j != self.i && !insight.contains(&self.pnode[j]) && (ws.contains(&self.pnode[j]) || self.m.act(self.pnode[j]) >= OPTION_AT)).map(|j| (self.m.act(self.pnode[j]), j)).collect();
        on_mind.sort_by_key(|&(a, j)| (std::cmp::Reverse(a), j));
        let absent: Vec<u16> = on_mind.iter().take(CTX_N).map(|x| x.1 as u16).collect();
        let last_seen: Vec<i16> = self.s5.as_ref().unwrap().models.iter().map(|m| m.place).collect();
        let seen_people: Vec<u16> = (0..self.pnode.len()).filter(|&j| j != self.i && insight.contains(&self.pnode[j])).map(|j| j as u16).collect();
        let from_water = here >= 0 && self.m.expect[here as usize][crate::mind::key(super::world::Kind::Water.k(), false)] as i32 >= IGNORE_BELOW;
        let surprised = self.m.last.percepts.iter().any(|p| p.error >= IGNORE_BELOW) || !self.m.last.absent.is_empty();
        let (hunger, thirst) = (body.hunger2, body.hunger);
        // Habits S3: the part of the day, the rhythm drives, and the body's rhythm levels.
        let tod = self.sensed_tod(w) as u8;
        let rd = [drive(ids.cold), drive(ids.lonely), drive(ids.dirty)];
        let lv = if self.s5.as_ref().unwrap().cfg.rhythms { body.rh } else { [-1; 3] };
        let dark = warmth_is_the_place(tod as usize);
        let credit_free = self.s5.as_ref().unwrap().cfg.credit_free;
        // (Stage D, 12.19) a napper's sleep in the day counts where it happens, as night's does.
        let napping = !dark && matches!(self.m.last.action, Some(crate::mind::Action::Sleep));
        let nap = napping && self.day_sleep_counts();
        // (Stage E, 12.22) someone came to me: found company, an ordinary outcome.
        let welcomed = self.take_welcomed();
        if napping { if let Some(sd) = self.s5.as_mut().unwrap().seeds.as_mut() { sd.napped = true; } }
        let me = self.i;
        let pn = self.pnode.clone();
        let c = self.s5.as_mut().unwrap().chains.as_mut().unwrap();
        let snap: Vec<u32> = ws.iter().take(SNAP_N).copied().collect();
        c.stats.units += snap.len() as u64;
        c.back.push(snap);
        if c.back.len() > BACK { c.back.remove(0); }
        let new = c.cur.as_ref().is_none_or(|e| e.target != target || (e.kind == 4) != (kind == 4));
        if new {
            if let Some(e) = c.cur.take() { if c.done.len() < EP_DAY { c.done.push(e); } else { c.stats.dropped += 1; } }
            let toward: Vec<u16> = absent.iter().copied().filter(|&j| target >= 0 && last_seen.get(j as usize).is_some_and(|&p| p as i32 == target)).collect();
            // (Measures only) a walk to someone's last-seen place: for people on the mind, and for
            // people out of sight and not on it.
            if kind == 0 && target >= 0 {
                for (j, &lp) in last_seen.iter().enumerate() {
                    if j == me || lp < 0 || lp as i32 == here || insight.contains(&pn[j]) { continue; }
                    let to = lp as i32 == target;
                    if absent.contains(&(j as u16)) { c.stats.pairs_in += 1; c.stats.toward_in += to as u64; } else if !on_mind.iter().any(|x| x.1 == j) { c.stats.pairs_out += 1; c.stats.toward_out += to as u64; }
                }
            }
            let ext = EpExt { tod, rd, hashed: c.ext_on, ..EpExt::default() };
            let e = Ep { start: tick, ctx: ws.iter().take(CTX_N).copied().collect(), chain: c.back.clone(), drives, absent, from: here, from_water, kind, target, arrived: false, ate: false, drank: false, slept: false, saw: vec![], surprised: false, end: tick, toward, ext };
            c.stats.units += (e.ctx.len() + e.chain.iter().map(|x| x.len()).sum::<usize>() + e.absent.len()) as u64;
            c.stats.eps += 1;
            c.cur = Some(e);
        }
        let (h0, t0) = c.body;
        let ate = h0 >= 0 && h0 - hunger >= super::bighabit::FELT_DROP;
        let drank = t0 >= 0 && t0 - thirst >= super::bighabit::FELT_DROP;
        c.body = (hunger, thirst);
        let r0 = c.rbody;
        let felt = |k: usize| r0[k] >= 0 && lv[k] >= 0 && r0[k] - lv[k] >= super::bighabit::RH_FELT;
        let (warmed, met, washed) = (felt(0), felt(1) || welcomed, felt(2));
        c.rbody = lv;
        let e = c.cur.as_mut().unwrap();
        e.end = tick;
        if here >= 0 && here == e.target {
            if !e.arrived { e.arrived = true; e.surprised = surprised; e.ext.arr_at = tick; }
            let good0 = e.good3();
            if ate { e.ate = true; }
            if drank { e.drank = true; }
            if nap { e.slept = true; }
            // (Stage C, 12.10: with `credit_free`, no credit rules: any relief there counts.)
            let soon = credit_free || tick <= e.ext.arr_at + CONTIG;
            let dark = credit_free || dark;
            if warmed && soon && dark { e.ext.warmed = true; }
            if met && soon { e.ext.met = true; }
            if washed && soon { e.ext.washed = true; }
            if !good0 && e.good3() { e.ext.good_at = tick; }
            for &j in &e.absent.clone() { if seen_people.contains(&j) && !e.saw.contains(&j) { e.saw.push(j); } }
        }
    }

    /// A night: sleep where I lie counts for the choice under way; then the day is tallied.
    pub fn chain_night(&mut self, x: i32, y: i32, tick: u32) {
        if self.s5.as_ref().is_none_or(|s| s.chains.is_none()) { return; }
        let here = self.m.place_index_at(x, y).map_or(-1, |p| p as i32);
        let night = self.m.nights;
        let c = self.s5.as_mut().unwrap().chains.as_mut().unwrap();
        if let Some(e) = c.cur.as_mut() { if here >= 0 && e.target == here { if !e.good3() { e.ext.good_at = e.end; } e.slept = true; e.arrived = true; } }
        c.night(night);
        // Habits S3: habits grown in sleep from what recurs (with growing on).
        self.grow_night(tick);
    }
}

/// (Measures) the header and rows the studies write: per pattern over a run's minds, and per mind.
pub const CHAINS_HEADER: &str = "seed,mode,pattern,minds,ctx_choices,ctx_good,minds_good5,minds_good5_sig,minds_sig,median_best,median_expected,median_targets,median_top_share,toward_in,pairs_in,toward_out,pairs_out,generic_rep5";
pub const MINDS_HEADER: &str = "seed,mode,person,reactivity,pattern,good_in,n_in,good_all,share,expected,p,targets,top_share,best_month";
pub fn csv_rows(seed: u64, mode: &str, minds: &[(usize, i32, &Chains)]) -> (String, String) {
    let (mut cl, mut ml) = (String::new(), String::new());
    for (pk, pname) in P_NAMES.iter().enumerate() {
        let pk = pk as u8;
        fn st<'a>(c: &'a Chains, none: &'a Study) -> &'a Study { c.study.as_deref().unwrap_or(none) }
        let none = Study::default();
        let st = |c| st(c, &none);
        let rs: Vec<Recur> = minds.iter().map(|m| st(m.2).recur(pk)).collect();
        for ((i, r, c), x) in minds.iter().zip(&rs) {
            let bm = st(c).months.iter().filter(|m| (m.0).0 == pk).map(|m| m.2).max().unwrap_or(0);
            ml.push_str(&format!("{seed},{mode},{i},{r},{pname},{},{},{},{:.4},{:.2},{:.4},{},{:.3},{bm}\n", x.good_in, x.n_in, x.good_all, x.share, x.expected, x.p, x.targets, x.top_share));
        }
        let med = |mut v: Vec<f64>| { v.sort_by(|a, b| a.partial_cmp(b).unwrap()); v.get(v.len() / 2).copied().unwrap_or(0.0) };
        let s = |f: &dyn Fn(&ChainStats) -> u64| minds.iter().map(|m| f(&m.2.stats)).sum::<u64>();
        let g5 = rs.iter().filter(|x| x.good_in >= 5).count();
        let g5s = rs.iter().filter(|x| x.good_in >= 5 && x.p < 0.05).count();
        let sig = rs.iter().filter(|x| x.good_in > 0 && x.p < 0.05).count();
        cl.push_str(&format!("{seed},{mode},{pname},{},{},{},{g5},{g5s},{sig},{},{:.2},{},{:.3},{},{},{},{},{}\n", minds.len(), s(&|c| c.ctx[pk as usize]), s(&|c| c.ctx_good[pk as usize]),
            med(rs.iter().map(|x| x.good_in as f64).collect()), med(rs.iter().map(|x| x.expected).collect()), med(rs.iter().map(|x| x.targets as f64).collect()), med(rs.iter().map(|x| x.top_share).collect()),
            s(&|c| c.toward_in), s(&|c| c.pairs_in), s(&|c| c.toward_out), s(&|c| c.pairs_out), if pk == 0 { s(&|c| c.generic_rep5) } else { 0 }));
    }
    (cl, ml)
}

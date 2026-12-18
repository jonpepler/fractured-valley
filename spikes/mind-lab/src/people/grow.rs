//! Habits S3 (decision 12.2 B): **habits grown in sleep** from the mind's own thought chains.
//!
//! Each night the day's choices (S2's record, `chains`) are tallied by **need** (hunger, thirst,
//! fatigue, and with rhythms on cold, loneliness and dirt) and **part of the day** (dawn ..
//! night, as the mind senses it from the light): how often the need was active at a choice in
//! that part of the day, and for each place chosen, how often the need was met there, and how
//! long it took.
//!
//! A context (need, part of day) is compiled into a habit when its best place's good outcomes are
//! **above a null model**: given the need was active, does the part of the day predict that the
//! place meets it, beyond how often the place meets the need at any time? (the S2 review's
//! lesson: "hungry" alone barely narrows anything, so compile only what context decides). The
//! test is integer: z ≥ 4 on the binomial (`significant`, `Z2_CTX`; z ≥ 2 before the review), with
//! at least `MIN_GOOD` good repeats.
//! And **the place must matter** (`place_matters`): in that context it meets the need more often
//! than the other places the mind went to then, or relief that comes with the time itself (the
//! sun warms everyone at dawn) would be compiled as a superstition (found on the first look).
//!
//! A grown habit is an ordinary habit node in the language (felt units, 12.9; listening, 12.7):
//! it listens to the need and the part of the day, remembers where it last met the need at that
//! part of the day (seeded by replaying the chain), pushes that place, and expects the need met
//! there within a window learnt from the chains. Its strength is its link out to the place, as
//! every listening habit's (12.5: kept predictions strengthen it, at a rate set by temperament;
//! broken ones weaken it; it fades each night). The words and the card come from the language.
//!
//! The tallies are the mind's own (bounded: `CAP` entries) and part of its state when growing is
//! on; an uncapped copy (`chains::Study::tod_full`) is kept for the measures only.

use super::bighabit::{Origin, START};
use super::chains::{Ep, DRIVE_AT, NEEDS};
use super::person::Person;
use crate::habits::lang::{self, act, felt, kind, rec_of, F, TOD_WORDS};
use std::collections::BTreeMap;

/// Entries the grower's table keeps (the weakest goes).
pub const CAP: u32 = 384;
/// Good repeats a context needs before it can be compiled.
pub const MIN_GOOD: u32 = 5;
/// z² at which a context is above its null (z ≥ 2).
pub const Z2: i128 = 4;
/// (Review H1) z² for the first test (context matters): 16, z ≥ 4. A mind tests up to 36 contexts
/// every night, about a thousand tests a month; z ≥ 4 spends a one-sided 5% over them
/// (Bonferroni). Measured on smoke seeds 901–924 against the random-label control
/// (`S5Config::grow_null`): at z ≥ 2 (the first version) chance grew 0.17 habits a mind against
/// 0.92 real; at z ≥ 3, 0.02 against 0.39; at z ≥ 4, none against 0.17.
pub const Z2_CTX: i128 = 16;
/// At most this many habits grow in a night, and a mind holds at most this many grown habits.
pub const PER_NIGHT: usize = 2;
pub const MAX_GROWN: usize = 12;
/// A grown habit's push, and its strength when it is born.
pub const GAIN: i32 = 800;
pub const GROWN_START: i32 = START;
/// Its window is twice the mean wait for the need to be met in the chains, within these ticks.
pub const WINDOW_MIN: i32 = 20;
pub const WINDOW_MAX: i32 = 150;

/// Per need, the concept the habit listens to, the act that meets it, and the words.
pub const CONCEPT: [&str; NEEDS] = ["hunger", "thirst", "fatigue", "cold", "lonely", "dirty"];
pub const ACT: [i32; NEEDS] = [act::EAT, act::DRINK, act::SLEEP, act::WARM, act::MEET, act::WASH];
pub const ADJ: [&str; NEEDS] = ["hungry", "thirsty", "tired", "cold", "lonely", "dirty"];
pub const SLOT: [&str; NEEDS] = ["ate", "drank", "slept", "warmed", "met", "washed"];

/// The tallies (see the module's words). Keys: need `d`, part of day `k`, target place `t`.
#[derive(Clone, Debug, Default, Hash, PartialEq, Eq)]
pub struct Grow {
    /// Choices with need `d` active: overall, and by part of the day.
    pub dn: [u32; NEEDS],
    pub ctx: BTreeMap<(u8, u8), u32>,
    /// In context (d, k), at target t: (choices, good, ticks waited for the good ones).
    pub hit: BTreeMap<(u8, u8, i32), (u32, u32, u32)>,
    /// Need d met at t with d active (any part of day); and met at t in any context at all.
    pub out: BTreeMap<(u8, i32), u32>,
    pub out_any: BTreeMap<(u8, i32), u32>,
    /// Choices tallied.
    pub all: u32,
    /// Contexts compiled.
    pub made: Vec<(u8, u8)>,
    /// Work done (one unit about one table probe), for the cost; and how much of it, and of the
    /// chain record's own work, has been charged to sleep.
    pub units: u64, pub billed: u64, pub billed_rec: u64,
    /// (Review H1, a control: `S5Config::grow_null`) the part of the day each choice is tallied
    /// under is replaced by a hash of (this key, the choice's tick and target): the floor of what
    /// grows by chance. `None`: the real part of the day.
    pub null_key: Option<u64>,
}

fn probes(n: usize) -> u64 { 1 + (usize::BITS - n.leading_zeros()) as u64 }

impl Grow {
    pub fn bytes(&self) -> usize { 4 * NEEDS + self.ctx.len() * 6 + self.hit.len() * 18 + (self.out.len() + self.out_any.len()) * 9 + 4 + self.made.len() * 2 }
    /// Tally one choice (a non-danger choice of a place). `cap`: most `hit` entries kept.
    pub fn tally(&mut self, e: &Ep, cap: u32) {
        let t = e.target;
        let k = match self.null_key { Some(w) => (crate::rng::hash(w, e.start as u64, e.target as u64 + 7, 0x77) % 6) as u8, None => e.ext.tod };
        self.all += 1;
        self.units += 1;
        for d in 0..NEEDS {
            let (a, good) = e.need(d);
            if good { *self.out_any.entry((d as u8, t)).or_insert(0) += 1; self.units += probes(self.out_any.len()); }
            if a < DRIVE_AT { continue; }
            self.dn[d] += 1;
            *self.ctx.entry((d as u8, k)).or_insert(0) += 1;
            if good { *self.out.entry((d as u8, t)).or_insert(0) += 1; }
            let wait = if good && e.ext.good_at >= e.start { e.ext.good_at - e.start } else { 0 };
            let x = self.hit.entry((d as u8, k, t)).or_insert((0, 0, 0));
            x.0 += 1; x.1 += good as u32; x.2 += wait;
            self.units += probes(self.ctx.len()) + probes(self.hit.len()) + probes(self.out.len());
        }
        while self.hit.len() as u32 > cap {
            // The weakest goes: fewest good, then fewest, then the first key.
            let k = *self.hit.iter().min_by_key(|(k, v)| (v.1, v.0, **k)).unwrap().0;
            self.hit.remove(&k);
            self.units += self.hit.len() as u64;
        }
    }
    /// The best target of context (d, k): (target, choices, good, waited), most good first.
    pub fn best(&self, d: u8, k: u8) -> Option<(i32, u32, u32, u32)> {
        self.hit.range((d, k, i32::MIN)..=(d, k, i32::MAX)).map(|(key, v)| (key.2, v.0, v.1, v.2)).max_by_key(|x| (x.2, x.1, std::cmp::Reverse(x.0)))
    }
}

/// The integer test: `good` of the `g_all` times the place met the need (with it active) fell in
/// a context that holds `n_ctx` of the `n_need` choices with the need active. Above the null if
/// z² ≥ `Z2` (z = (good − g_all·p) / √(g_all·p·(1−p)), p = n_ctx / n_need) and good is above its
/// expectation. Returns z² × 1000 (for ranking), or `None`.
pub fn significant(good: u32, g_all: u32, n_ctx: u32, n_need: u32) -> Option<i128> {
    if good < MIN_GOOD || n_need == 0 || n_ctx == 0 || g_all == 0 { return None; }
    let (x, g, c, n) = (good as i128, g_all.max(good) as i128, n_ctx as i128, n_need as i128);
    let diff = x * n - g * c;
    if diff <= 0 { return None; }
    let var = g * c * (n - c);
    if var == 0 { return Some(i128::MAX / 4); }
    if diff * diff >= Z2_CTX * var { Some(diff * diff * 1000 / var) } else { None }
}

/// The part of the day the need is met in, for a choice made in part `k`: sleep comes only at
/// night here (a person sleeps where it is when night falls), so a tired habit remembers where it
/// slept after dark; every other need is met in the part of the day it was set out for.
pub fn met_in(d: usize, k: usize) -> usize { if d == 2 { lang::TOD_WORDS.len() - 1 } else { k } }

/// The second test: in this context, does *this place* meet the need more often than the other
/// places chosen in the same context? (`good` of `n` choices of it, against `good_ctx` of `n_ctx`
/// choices in the context.) Without it, relief that comes from the time itself (the sun warms
/// everyone at dawn) would be credited to wherever the mind happened to go: a superstition. With
/// fewer than `OTHERS_MIN` other choices there is no evidence that the place matters, and it
/// fails (a first version passed it, and the sunrise superstitions survived).
pub const OTHERS_MIN: u32 = 5;
pub fn place_matters(good: u32, n: u32, good_ctx: u32, n_ctx: u32) -> bool { place_matters_min(good, n, good_ctx, n_ctx, OTHERS_MIN) }
/// `place_matters` with a person's own least evidence (stage D, 12.19: `seeds::Seeds::others_min`).
pub fn place_matters_min(good: u32, n: u32, good_ctx: u32, n_ctx: u32, others_min: u32) -> bool {
    let (go, no) = (good_ctx.saturating_sub(good) as i128, n_ctx.saturating_sub(n) as i128);
    if no < others_min as i128 { return false; }
    let diff = good as i128 * no - n as i128 * go;
    if diff <= 0 { return false; }
    let var = n as i128 * go * (no - go);
    var == 0 || diff * diff >= Z2 * var
}
/// Good outcomes in a context, over all its places.
pub fn ctx_good(g: &Grow, d: u8, k: u8) -> u32 { g.hit.range((d, k, i32::MIN)..=(d, k, i32::MAX)).map(|(_, v)| v.1).sum() }

/// A grown habit's description, in the language (felt units): need `d`, part of day `k`, a
/// window of `minutes`.
pub fn desc_text(d: usize, k: usize, minutes: i32) -> String { desc_text_in(d, k, met_in(d, k), minutes) }
/// `desc_text` with the part of the day the need is met in given (stage D, 12.19: a napper's
/// tired habit is met in the part of the day it was set out for).
pub fn desc_text_in(d: usize, k: usize, ko: usize, minutes: i32) -> String {
    format!("(habit \"{} {}\"\n  (when all {} {})\n  (slot {} (key) last place 1)\n  (observe (if (and (and (= kind did) (= act {})) (= tod {})) (put {} () place 1)))\n  (ask (top {} () 1))\n  (push {GAIN})\n  (expect did {} (minutes {minutes})))",
        ADJ[d], crate::habits::english::tod_phrase(k as i32), CONCEPT[d], TOD_WORDS[k], SLOT[d], lang::act::NAMES[ACT[d] as usize], TOD_WORDS[ko], SLOT[d], SLOT[d], lang::act::NAMES[ACT[d] as usize])
}

impl Person {
    /// Sleep: compile the contexts whose repeats depend on them (with growing on).
    pub fn grow_night(&mut self, tick: u32) {
        let Some(s5) = self.s5.as_ref() else { return };
        if !s5.cfg.grow || s5.big.is_none() { return; }
        let Some(g) = s5.chains.as_ref().and_then(|c| c.grow.as_ref()) else { return };
        let grown = s5.big.as_ref().unwrap().origin.iter().filter(|o| o.grown).count();
        // (Stage D, 12.19) my own seeds: the least evidence that a place matters; napping.
        let (others_min, naps) = (s5.seeds.as_ref().map_or(OTHERS_MIN, |sd| sd.others_min), self.day_sleep_counts());
        let met = |d: usize, k: usize| if naps { k } else { met_in(d, k) };
        let mut work = 0u64;
        let mut cands: Vec<(i128, u8, u8, i32, u32, u32, u32)> = vec![];
        for (&(d, k), &n_ctx) in &g.ctx {
            work += 1;
            if g.made.contains(&(d, k)) { continue; }
            let Some((t, n, good, waited)) = g.best(d, k) else { continue };
            work += probes(g.hit.len());
            let g_all = g.out.get(&(d, t)).copied().unwrap_or(0);
            if let Some(z) = significant(good, g_all, n_ctx, g.dn[d as usize]) {
                if place_matters_min(good, n, ctx_good(g, d, k), n_ctx, others_min) { cands.push((z, d, k, t, n, good, waited)); }
            }
        }
        // Strongest first (then the lowest need, part of day and place: a fixed order).
        cands.sort_by_key(|c| (std::cmp::Reverse(c.0), c.1, c.2, c.3));
        let room = MAX_GROWN.saturating_sub(grown).min(PER_NIGHT);
        let night = self.m.nights;
        let mut fuel = 0i64;
        for &(_, d, k, t, n, good, waited) in cands.iter().take(room) {
            let wait = (waited / good.max(1)) as i32;
            let ticks = (2 * wait).clamp(WINDOW_MIN, WINDOW_MAX);
            // Felt minutes, rounded to a quarter of an hour.
            let minutes = ((ticks * felt::TICK_MIN + 7) / 15 * 15).max(15);
            let desc = lang::parse(&desc_text_in(d as usize, k as usize, met(d as usize, k as usize), minutes)).expect("a grown habit parses");
            let h = self.hb_add(desc, Some(t), GROWN_START, Origin { grown: true, night, drive: d, tod: k, target: t, good, n });
            // Replay the chain into its memory: it met the need there, at that part of the day.
            let b = self.s5.as_mut().unwrap().big.as_mut().unwrap();
            let r = rec_of(&[(F::Kind, kind::DID), (F::Act, ACT[d as usize]), (F::Place, t), (F::Tod, met(d as usize, k as usize) as i32), (F::Tick, tick as i32), (F::Day, night as i32)]);
            let lim = b.bounds[h].observe.max(super::bighabit::TELL_FUEL);
            fuel += b.habits[h].observe(&r, lim).unwrap_or(lim);
            self.s5.as_mut().unwrap().chains.as_mut().unwrap().grow.as_mut().unwrap().made.push((d, k));
        }
        let c = self.s5.as_mut().unwrap().chains.as_mut().unwrap();
        let rec = c.stats.units;
        let g = c.grow.as_mut().unwrap();
        g.units += work;
        // Growing (the tallies, tonight's compiling and replay) and the day's chain record are
        // charged to sleep's budget, as a habit's night is.
        let bill = (g.units - g.billed) + (rec - g.billed_rec);
        g.billed = g.units; g.billed_rec = rec;
        self.m.charged += bill as i64 + fuel;
    }
}

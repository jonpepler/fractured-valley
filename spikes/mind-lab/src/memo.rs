//! **What happened to me** (`Config::memo`; store `research/mind-lab/danger-failure-design.md`,
//! layout agreed with WO34, notes 9x7s, xwb7, eelc). One memory of how things went, for people and
//! animals alike. Step 1: the memories and the rule, with nothing reading them yet.
//!
//! - **Danger of a place** (`Memo::d_place`) and **of a kind of creature** (`Memo::d_kind`), 0-1000:
//!   how bad what happens there, or with it, is.
//! - **How an act goes** (`Memo::s`), 0-1000: how often it brings what it is for. A row is keyed by
//!   the act and either a place (people: lighting at this hearth) or a kind of thing with a cue
//!   (animals: a rush at a grown hare that had noticed me), never both.
//! - **One learning rule** (Rescorla and Wagner): each result moves a memory a share α of the way
//!   toward what just happened, v += α(λ − v). α is 300 per mille, a marked guess until a published
//!   fit is found.
//! - **Fading by time passed**, not by nights: v = target + (v − target)·τ/(τ + elapsed). Danger
//!   fades toward 0; an act toward its prior. A read fades for its answer only and writes nothing:
//!   the formula does not compose, so a mind that looked often would otherwise forget faster. People
//!   scale τ by temperament: the reactive fade more slowly. (The formula is hyperbolic, a marked
//!   choice.)
//! - **Priors** come from the species (`Priors`, not saved): a kind's danger at birth (an animal's
//!   innate fear of a carnivore), an act's odds by kind. Read only where the mind keeps no row.
//! - **Bounded**: a full table forgets the least danger (as faded to now), or for acts the least
//!   sure (fewest results), then the oldest, then by key, so the order never hangs on the table's.
//! - A place node taken over by a new place (`learn_place` with spare places) drops every row keyed
//!   by it: the id then means somewhere else.
//!
//! Integers only.

use crate::mind::{KindIx, Mind, Temperament};
use crate::store::Store;

/// No cue: people, place rows, and a result or question from one that doesn't know it.
pub const NO_CUE: u8 = 0xff;
/// Cue bits: the thing was grown (else young); it had noticed me.
pub const CUE_GROWN: u8 = 1;
pub const CUE_NOTICED: u8 = 2;
/// No kind, no place.
pub const NO_KIND: KindIx = KindIx::MAX;
pub const NO_PLACE: u32 = u32::MAX;
/// Act codes. 0-15 people's and shared; 16-63 the animals' (WO34, named in tags.md).
pub mod act {
    pub const EAT: u8 = 0;
    pub const DRINK: u8 = 1;
    pub const WOOD: u8 = 2;
    pub const LIGHT: u8 = 3;
    pub const REST: u8 = 4;
    pub const MAX: u8 = 63;
}
/// An untried act's odds with no prior given.
pub const S_PRIOR: i16 = 500;

/// The species' settings (hashed under 0x016d when on).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct MemoCfg {
    /// α, per mille.
    pub alpha: i16,
    /// Caps: place rows, kind rows, act rows.
    pub places: u8,
    pub kinds: u8,
    pub s_rows: u8,
    /// τ (seconds) for danger and for acts.
    pub fade_d_s: u32,
    pub fade_s_s: u32,
    /// α, per mille, for a meeting in which nothing happened (`Mind::memo_unharmed`): slower than for a harm. None: such meetings aren't counted.
    pub alpha_unharmed: Option<i16>,
    /// A kind's danger fades back to what it was born as (`Priors::d`), and not to nothing. Places always fade to nothing.
    pub kind_fades_to_prior: bool,
}
impl MemoCfg {
    /// People's: α 300, 48 places, 16 kinds, 48 act rows; danger fades by half in 30 days, an act's
    /// odds in 60 (marked guesses).
    pub const PEOPLE: MemoCfg = MemoCfg { alpha: 300, places: 48, kinds: 16, s_rows: 48, fade_d_s: 30 * 86_400, fade_s_s: 60 * 86_400, alpha_unharmed: None, kind_fades_to_prior: false };
}

/// A danger row: a place node id or a kind (widened), its value, results counted, last updated (s).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct DRow { pub key: u32, pub v: i16, pub n: u16, pub at: u32 }
/// An act row: the act, the cue, a kind or `NO_KIND`, a place or `NO_PLACE` (one of the two set).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct SRow { pub act: u8, pub cue: u8, pub kind: KindIx, pub place: u32, pub v: i16, pub n: u16, pub at: u32 }

/// The memory (hashed under 0x016e when on; saved by the layer that turns it on, `memo_ck`).
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Memo { pub d_place: Vec<DRow>, pub d_kind: Vec<DRow>, pub s: Vec<SRow> }

/// The species' priors: a kind's danger (default 0), an act's odds by kind (default `S_PRIOR`).
/// Each list sorted by key, no key twice. Not saved; hashed with the memory.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Priors { pub d0: Vec<(KindIx, i16)>, pub s0: Vec<((KindIx, u8), i16)> }
impl Priors {
    pub fn d(&self, k: KindIx) -> i16 { self.d0.binary_search_by_key(&k, |x| x.0).map_or(0, |i| self.d0[i].1) }
    pub fn s(&self, k: KindIx, act: u8) -> i16 { self.s0.binary_search_by_key(&(k, act), |x| x.0).map_or(S_PRIOR, |i| self.s0[i].1) }
}

/// `v` faded toward `to` over `elapsed` seconds with time constant `tau` (> 0).
pub fn faded(v: i16, to: i16, elapsed: u32, tau: u32) -> i16 {
    let (tau, el) = (tau.max(1) as i64, elapsed as i64);
    (to as i64 + (v as i64 - to as i64) * tau / (tau + el)) as i16
}
/// τ for a temperament: ×0.5 at reactivity 0 to ×1.5 at 1000 (the reactive fade more slowly).
pub fn tau_of(tau: u32, t: &Temperament) -> u32 { (tau as i64 * (500 + t.reactivity.clamp(0, 1000)) as i64 / 1000).max(1) as u32 }
/// One result: fade to now, then move α of the way to λ.
fn learn(v: i16, lam: i16, alpha: i16) -> i16 { (v as i64 + alpha as i64 * (lam.clamp(0, 1000) as i64 - v as i64) / 1000).clamp(0, 1000) as i16 }

impl Memo {
    /// Forget every row keyed by place node `pn` (its node now means another place).
    pub fn forget_place(&mut self, pn: u32) {
        self.d_place.retain(|r| r.key != pn);
        self.s.retain(|r| r.place != pn);
    }
}

impl<S: Store> Mind<S> {
    fn memo_cfg(&self) -> MemoCfg { self.cfg.memo.expect("the memory is on") }
    /// What a kind's danger fades to (the one answer for reading and for writing).
    fn kind_rest(&self, k: KindIx) -> i16 { if self.memo_cfg().kind_fades_to_prior { self.memo_priors.d(k) } else { 0 } }
    pub(crate) fn d_tau(&self) -> u32 { tau_of(self.memo_cfg().fade_d_s, &self.temperament) }
    fn s_tau(&self) -> u32 { tau_of(self.memo_cfg().fade_s_s, &self.temperament) }
    /// The danger of place node `pn` now (0 if unknown).
    pub fn memo_d_place(&self, pn: u32, now: u32) -> i32 {
        let tau = self.d_tau();
        self.memo.d_place.iter().find(|r| r.key == pn).map_or(0, |r| faded(r.v, 0, now.saturating_sub(r.at), tau) as i32)
    }
    /// The danger of kind `k` now: its row's, or else the species' prior.
    pub fn memo_d_kind(&self, k: KindIx, now: u32) -> i32 {
        let tau = self.d_tau();
        self.memo.d_kind.iter().find(|r| r.key == k as u32).map_or(self.memo_priors.d(k) as i32, |r| faded(r.v, self.kind_rest(k), now.saturating_sub(r.at), tau) as i32)
    }
    /// The odds of `act` now: with a kind, its row for exactly this cue, or else the prior (a mind
    /// that knows the cue and has none for it isn't put off by what other cues taught it); without
    /// a kind, the row for the act at place node `pn`, or else `S_PRIOR`.
    pub fn memo_s(&self, act: u8, pn: u32, k: KindIx, cue: u8, now: u32) -> i32 {
        let tau = self.s_tau();
        let (prior, row) = if k != NO_KIND {
            (self.memo_priors.s(k, act), self.memo.s.iter().find(|r| r.act == act && r.kind == k && r.cue == cue))
        } else {
            (S_PRIOR, self.memo.s.iter().find(|r| r.act == act && r.kind == NO_KIND && r.place == pn && pn != NO_PLACE))
        };
        row.map_or(prior as i32, |r| faded(r.v, prior, now.saturating_sub(r.at), tau) as i32)
    }
    /// A harm or fright of size `lam` (0-1000) at place node `pn`, or with kind `k` (either may be
    /// `NO_PLACE`/`NO_KIND`); a harmless visit is a result of 0 (extinction, by the same rule).
    pub fn memo_harm(&mut self, pn: u32, k: KindIx, lam: i32, now: u32) {
        let c = self.memo_cfg();
        let tau = self.d_tau();
        let lam = lam.clamp(0, 1000) as i16;
        if pn != NO_PLACE { let v0 = 0; put_d(&mut self.memo.d_place, pn, v0, lam, c.alpha, c.places as usize, now, tau, &|_| 0); }
        if k != NO_KIND { self.kind_result(k, lam, c.alpha, now); }
    }
    /// A meeting with kind `k` in which nothing happened (`MemoCfg::alpha_unharmed`): a result of 0, learnt at its own rate.
    pub fn memo_unharmed(&mut self, k: KindIx, now: u32) {
        if let (Some(a), true) = (self.memo_cfg().alpha_unharmed, k != NO_KIND) { self.kind_result(k, 0, a, now); }
    }
    fn kind_result(&mut self, k: KindIx, lam: i16, alpha: i16, now: u32) {
        let (c, tau, v0, priors) = (self.memo_cfg(), self.d_tau(), self.memo_priors.d(k), self.memo_priors.clone());
        put_d(&mut self.memo.d_kind, k as u32, v0, lam, alpha, c.kinds as usize, now, tau, &|k| if c.kind_fades_to_prior { priors.d(k as KindIx) } else { 0 });
    }
    /// An act's result: it worked or it didn't. With a kind (and its cue, or `NO_CUE`), else at
    /// place node `pn`.
    pub fn memo_act(&mut self, act: u8, pn: u32, k: KindIx, cue: u8, worked: bool, now: u32) {
        let c = self.memo_cfg();
        let tau = self.s_tau();
        assert!(act <= act::MAX, "an act code past 63");
        let (kind, place, prior) = if k != NO_KIND { (k, NO_PLACE, self.memo_priors.s(k, act)) } else { (NO_KIND, pn, S_PRIOR) };
        if kind == NO_KIND && place == NO_PLACE { return; }
        let cue = if kind == NO_KIND { NO_CUE } else { cue };
        let lam = if worked { 1000 } else { 0 };
        let s = &mut self.memo.s;
        if let Some(r) = s.iter_mut().find(|r| r.act == act && r.kind == kind && r.place == place && r.cue == cue) {
            r.v = learn(faded(r.v, prior, now.saturating_sub(r.at), tau), lam, c.alpha); r.n = r.n.saturating_add(1); r.at = now;
            return;
        }
        let row = SRow { act, cue, kind, place, v: learn(prior, lam, c.alpha), n: 1, at: now };
        if s.len() >= c.s_rows as usize {
            // (The least sure goes: fewest results, then the oldest, then by key.)
            let Some(j) = (0..s.len()).min_by_key(|&j| (s[j].n, s[j].at, s[j].act, s[j].cue, s[j].kind, s[j].place)) else { return };
            s.remove(j);
        }
        s.push(row);
    }
}

/// Learn into a danger table: fade the row to now and move it, or add one from `v0`; a full table
/// forgets the one nearest what it fades to (`rest`; nothing, for a place), as faded to now, then the oldest, then the key.
#[allow(clippy::too_many_arguments)]
fn put_d(t: &mut Vec<DRow>, key: u32, v0: i16, lam: i16, alpha: i16, cap: usize, now: u32, tau: u32, rest: &dyn Fn(u32) -> i16) {
    if let Some(r) = t.iter_mut().find(|r| r.key == key) {
        r.v = learn(faded(r.v, rest(key), now.saturating_sub(r.at), tau), lam, alpha); r.n = r.n.saturating_add(1); r.at = now;
        return;
    }
    if cap == 0 { return; }
    if t.len() >= cap {
        let j = (0..t.len()).min_by_key(|&j| ((faded(t[j].v, rest(t[j].key), now.saturating_sub(t[j].at), tau) - rest(t[j].key)).abs(), t[j].at, t[j].key)).unwrap();
        t.remove(j);
    }
    t.push(DRow { key, v: learn(v0, lam, alpha), n: 1, at: now });
}

/// Only when on: minds without it keep their pinned hashes.
pub(crate) fn hash_config<H: std::hash::Hasher>(c: &crate::mind::Config, h: &mut H) {
    use std::hash::Hash;
    if let Some(m) = c.memo { 0x016du16.hash(h); m.hash(h); }
}

/// The memory's saved form, written by the layer that turns it on (so files of every mode without
/// it are unchanged). `now`: the save's time, which no row may be later than. A file may come from
/// anyone: every count, value, cue, kind and place is checked, and no key twice.
pub fn memo_ck<S: Store>(m: &mut Mind<S>, c: &mut crate::long::ck::Cx, now: u32) {
    use crate::long::ck::Ck;
    let Some(cfg) = m.cfg.memo else { return };
    if c.reading && (cfg.fade_d_s == 0 || cfg.fade_s_s == 0) { c.fail("a memory that fades in no time"); return; }
    let nk = m.kinds.len();
    let places: Vec<u32> = m.place_nodes.clone();
    let Memo { d_place, d_kind, s } = &mut m.memo;
    for (t, cap, of_kind) in [(&mut *d_place, cfg.places as usize, false), (&mut *d_kind, cfg.kinds as usize, true)] {
        let n = c.len(t.len());
        if c.reading {
            if c.bad() { return; }
            if n > cap { c.fail("a memory with more danger rows than its cap"); return; }
            *t = vec![DRow::default(); n];
        }
        for r in t.iter_mut() { r.key.ck(c); r.v.ck(c); r.n.ck(c); r.at.ck(c); }
        if !c.reading || c.bad() { continue; }
        let mut keys: Vec<u32> = t.iter().map(|r| r.key).collect(); keys.sort_unstable(); keys.dedup();
        if keys.len() != t.len() { c.fail("a danger row twice"); return; }
        if !t.iter().all(|r| (0..=1000).contains(&r.v) && r.at <= now && if of_kind { (r.key as usize) < nk } else { places.contains(&r.key) }) { c.fail("a danger row out of range"); return; }
    }
    let n = c.len(s.len());
    if c.reading {
        if c.bad() { return; }
        if n > cfg.s_rows as usize { c.fail("a memory with more act rows than its cap"); return; }
        *s = vec![SRow { act: 0, cue: NO_CUE, kind: NO_KIND, place: NO_PLACE, v: 0, n: 0, at: 0 }; n];
    }
    for r in s.iter_mut() { r.act.ck(c); r.cue.ck(c); r.kind.ck(c); r.place.ck(c); r.v.ck(c); r.n.ck(c); r.at.ck(c); }
    if !c.reading || c.bad() { return; }
    let ok = |r: &SRow| r.act <= act::MAX && (0..=1000).contains(&r.v) && r.at <= now && match (r.kind == NO_KIND, r.place == NO_PLACE) {
        (false, true) => (r.kind as usize) < nk && (r.cue == NO_CUE || r.cue < 4),
        (true, false) => places.contains(&r.place) && r.cue == NO_CUE,
        _ => false,
    };
    if !s.iter().all(ok) { c.fail("an act row out of range"); return; }
    let mut keys: Vec<(u8, u8, KindIx, u32)> = s.iter().map(|r| (r.act, r.cue, r.kind, r.place)).collect(); keys.sort_unstable(); keys.dedup();
    if keys.len() != s.len() { c.fail("an act row twice"); }
}

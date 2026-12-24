//! **WO23: contests between people in the stand-in world** (mode parts `aggr`, `aggrnull`,
//! `aggrnorm0`; decision 24.4). The mind side: what starts a contest, the rounds of it, and what a
//! mind learns from contests it fights or sees. The weighing itself is the species-agnostic core
//! (`crate::conflict`). Design: the store's `research/aggression-2026-12-22/design.md`.
//!
//! - **Nothing is scripted.** A contest starts only from a want this mind has and can sense:
//!   food it is reaching for and someone else at it (food), someone its mind links to harm done to
//!   it (revenge), or a blow it has just felt from someone it sees striking (defence). Every act
//!   up the ladder is this mind's choice by the core.
//! - **Minds know only what they sense.** The rival's size is what its look shows (under `aggr`
//!   the world shows a child as smaller); a shove or blow is felt from whoever gave it (touch, at
//!   arm's length), and a grudge forms whatever that one meant by it.
//! - **What it learns is brain structure** (the owner's 10 Dec note): links from the rival's node
//!   to danger (fear of it) and to anger (a grudge), confidence (the winner/loser effect), and
//!   **norms**: links from the mind's own "fight" concept to danger (fighting brings harm:
//!   wounds, sanctions) and to food (fighting pays). Seen fights teach them too, more weakly, and
//!   they fade with disuse like seeded beliefs.
//! - **Sanctions**: a mind that has learnt fighting brings harm, seeing someone strike, may itself
//!   stand against the striker (a contest it starts with the norm as its stake), and thinks less
//!   well of the striker (reputation evidence, which the village's gossip then spreads).
//!
//! `aggrnull` keeps every sense and record but never goes past display: the null arm for the
//! vital-rate gates. `aggrnorm0` turns the norm learning off.

use super::bridge::{Villager, NO_KIND};
use super::units::FeltSecs;
use super::sense::{Act, Feed, Handle, Outcome, Posture, Speech, Stuff};
use crate::conflict::{self as core, Ability, Choice, ContestParams, Feel, Rival};
use crate::graph::lt;
use crate::people::person::{strengthen, weight};
use crate::store::Store;
use std::hash::Hash;

/// The part's modes (`BridgeCfg::aggr`).
pub const AGGR_ON: u8 = 1;
pub const AGGR_NULL: u8 = 2;
pub const AGGR_NORM0: u8 = 3;

/// What a contest is about.
pub const K_FOOD: u8 = 0;
pub const K_REVENGE: u8 = 1;
pub const K_DEFENCE: u8 = 2;
pub const K_SANCTION: u8 = 3;
pub const KINDS: usize = 4;
pub const KIND_NAMES: [&str; KINDS] = ["food", "revenge", "defence", "sanction"];

/// Measures, drained by the run each tick (`EV_*` indexes).
pub const NEV: usize = 26;
/// Contests started, by kind (4).
pub const EV_START: usize = 0;
/// Contests ended, by the highest rung reached (5).
pub const EV_TOP: usize = 4;
/// Ended by my yielding; by my rival leaving or going down (I won).
pub const EV_YIELD: usize = 9;
pub const EV_WON: usize = 10;
/// Blows struck (fight rung), shoves, threats made, armed blows.
pub const EV_BLOWS: usize = 11;
pub const EV_SHOVES: usize = 12;
pub const EV_THREATS: usize = 13;
pub const EV_ARMED: usize = 21;
/// Blows felt and whom they were from; contests seen (others').
pub const EV_BLAMED: usize = 14;
pub const EV_SEEN: usize = 15;
/// Norm learning: harm (fight → danger) and gain (fight → food) strengthenings.
pub const EV_HARM: usize = 16;
pub const EV_GAIN: usize = 17;
/// Rounds of contests, summed (for mean durations); and blows chosen (fist or armed, landed or not)
/// at a rival already down or asleep (a subset of `EV_BLOWS` + `EV_ARMED`).
pub const EV_ROUNDS: usize = 18;
pub const EV_ON_DOWN: usize = 19;
/// Shoves or blows felt.
pub const EV_FELT: usize = 20;
/// Kin or friends seen struck (a grudge formed); ambushes begun (proactive attacks).
pub const EV_KIN: usize = 22;
pub const EV_AMBUSH: usize = 23;
/// The mind's own anger snaps at a person (`mind::choose`), each at most a contest's opening.
pub const EV_SNAP: usize = 24;
/// Revenge taken: a grudge eased by an armed blow that landed.
pub const EV_SATED: usize = 25;

/// Who is in reach for a contest: face to face, a minute's walk (a quarter of a cell, about 80 m).
const NEAR: FeltSecs = FeltSecs(super::bridge::CELL / 4);
/// Hunger (felt need, per mille of its old cap) from which food is worth contesting.
const HUNGRY: i32 = 600;
/// A grudge (rival → anger link weight) and anger (activation) from which a met rival is
/// challenged.
const GRUDGE_AT: i32 = 250;
const ANGRY_AT: i32 = 250;
/// A norm (fight → danger less fight → food) from which a seen striker is stood against.
const SANCTION_AT: i32 = 250;
/// Provocation: anger roused per rung the rival has shown, and at full pain (per mille, scaled by
/// the mind's temperament).
const PROVOKE_RUNG: i32 = 250;
const PROVOKE_PAIN: i32 = 600;
/// Beside the striker (felt seconds: about 6 s' walk, some 8 m): who the blow I saw was at.
const BESIDE: FeltSecs = FeltSecs(6);
/// What a challenged mind stands to lose before hunger counts: the ground it holds.
const GROUND: i32 = 200;
/// Warmth from which someone is one of mine (kin start at `sim::KIN_WARM`, 600), and the grudge
/// rate for seeing them struck.
const KIN_AT: i32 = 500;
const RATE_KIN_GRUDGE: i32 = 200;
/// Proactive aggression (Wrangham 2018; the imbalance of power: Wrangham 1999, Manson & Wrangham
/// 1991): a grudge from which a mind weighs an armed attack on its enemy when it finds it alone or
/// asleep, skipping the ladder; the attack must still look worth its cost to this mind.
const AMBUSH_GRUDGE: i32 = 600;
/// Thinks a contest may stay on a rival lying down (asleep or felled) before it ends.
const ON_DOWN_THINKS: u8 = 8;
/// Thinks a rival may be out of reach before the contest is over (it left: I won).
const GONE_THINKS: u8 = 2;
/// Thinks spent walking away after yielding.
const AWAY_THINKS: u8 = 3;
/// Felt ticks a seen fight is followed, to see how it went for the striker.
const FOLLOW_TICKS: u32 = 40;
/// Learning rates (per mille: `person::strengthen`) for the links contests teach.
const RATE_FEAR: [i32; core::RUNGS] = [40, 80, 200, 400, 600];
const RATE_GRUDGE: i32 = 400;
const RATE_OWN_HARM: i32 = 150;
const RATE_OWN_GAIN: i32 = 120;
const RATE_SEEN: [i32; core::RUNGS] = [10, 20, 40, 60, 80];
/// Evidence against a striker (thousandths of an event): what being struck by someone costs my
/// warmth to it (as a betrayal does), and what seeing it strike costs, scaled by my norm.
const EV_STRUCK: i32 = 3330;
const EV_SEEN_STRIKE: i32 = 1500;

/// A contest under way, as this mind holds it.
#[derive(Clone, Copy, Debug, Default, Hash, PartialEq, Eq)]
pub struct Contest {
    /// The rival (person index) and its body's handle.
    pub j: u32,
    pub h: Handle,
    pub kind: u8,
    pub stake: i32,
    /// My rung and the rival's as seen (`NONE_R`: no act yet).
    pub mine: u8,
    pub theirs: u8,
    /// Rounds the contest has stood at its present level; all rounds; highest rung reached.
    pub rounds: u16,
    pub all: u16,
    pub top: u8,
    /// Thinks the rival has been out of reach.
    pub gone: u8,
    /// Felt tick it began.
    pub since: u32,
    /// Thinks in a row the rival has lain on the ground (asleep or felled).
    pub down: u8,
    /// My last act in it was an armed blow (so a blow felt landing now was that one).
    pub armed_out: bool,
}
pub const NONE_R: u8 = 255;

/// A contest seen: who stood up to someone, when, the highest rung I saw them at, and whether I
/// saw them go down or run off since.
#[derive(Clone, Copy, Debug, Default, Hash, PartialEq, Eq)]
pub struct Seen { pub j: u32, pub tick: u32, pub down: bool, pub top: u8, pub ran: bool,
    /// I have seen them strike (and weighed it: a kin's grudge, a sanction) in this contest.
    pub struck: bool }

/// The state `aggr` adds to a mind (empty, and hashing nothing, in other modes).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MentalExtAggr {
    /// Confidence (the winner/loser effect, −1000 .. 1000) and the felt day it last faded.
    pub conf: i32,
    pub day: u32,
    /// The contest under way, if any (`c.kind == NO_CONTEST` none).
    pub c: Contest,
    pub on: bool,
    /// Past contests: rival, wins less losses (−8 .. 8).
    pub record: Vec<(u32, i8)>,
    /// Thinks left walking away after yielding, and the bearing walked from.
    pub away: u8,
    pub away_from: u16,
    /// Pain at the last feed (to tell a blow felt).
    pub pain0: i32,
    /// Fights seen and being followed.
    pub seen: Vec<Seen>,
    /// Measures, drained each tick.
    pub ev: [u32; NEV],
}
impl Hash for MentalExtAggr {
    fn hash<H: std::hash::Hasher>(&self, h: &mut H) {
        if *self == MentalExtAggr::default() { return; }
        0xd3u8.hash(h); self.conf.hash(h); self.day.hash(h); self.c.hash(h); self.on.hash(h); self.record.hash(h); self.away.hash(h); self.away_from.hash(h); self.pain0.hash(h); self.seen.hash(h); self.ev.hash(h);
    }
}

/// People's contest parameters.
pub const PARAMS: ContestParams = ContestParams::PEOPLE;
/// The null arm's ladder: display only. A mind there weighs each round as a species with no
/// higher rung would, so a display that settles nothing ends by the war of attrition, as it does
/// in `aggr` (it used to hold whenever it wanted to go higher, so stand-offs ran twice as long and
/// kept thirsty people from water: gates/42fe814.md).
pub const NULL_PARAMS: ContestParams = ContestParams { rungs: 0b1, ..ContestParams::PEOPLE };

/// Someone in view: person index, handle, offset from me (felt seconds), look.
struct Other { j: usize, h: Handle, dx: i64, dy: i64, size: u8, posture: Posture }

fn others(v: &Villager) -> Vec<Other> {
    let m = &v.mental;
    let mut out: Vec<Other> = m.known.iter().filter(|k| k.view && k.look.stuff == Stuff::Skin && k.look.face != 0)
        .filter_map(|k| {
            let q = m.faces.binary_search_by_key(&k.look.face, |f| f.0).ok()?;
            let j = m.faces[q].1 as usize;
            (j != v.p.i).then(|| Other { j, h: k.h, dx: k.x - m.me.0, dy: k.y - m.me.1, size: k.look.size, posture: k.look.posture })
        }).collect();
    out.sort_by_key(|o| (o.j, o.h));
    out.dedup_by_key(|o| o.j);
    out
}
fn reach(o: &Other) -> FeltSecs { FeltSecs(o.dx.abs().max(o.dy.abs())) }

/// The look's size as a fighting size (per mille of an adult's): under `aggr` a child looks
/// smaller (`feed`), an adult 2.
fn size_of(look_size: u8) -> i32 { match look_size { 0 => 150, 1 => 450, _ => 1000 } }

/// The rung a posture shows.
fn rung_seen(p: Posture) -> Option<u8> {
    match p { Posture::Display => Some(core::DISPLAY), Posture::Threat => Some(core::THREAT), Posture::Striking => Some(core::CONTACT), _ => None }
}

/// My norm: what I've learnt fighting brings (harm less gain, −1000 .. 1000).
pub fn norm(v: &Villager) -> i32 {
    let ids = &v.p.ids;
    weight(&v.p.m, ids.fight, ids.danger, lt::ASSOC) - weight(&v.p.m, ids.fight, ids.food, lt::ASSOC)
}
/// The grudge this mind holds against person `j` (its link to anger, 0 .. 1000; a measure, and for tests).
pub fn grudge(v: &Villager, j: usize) -> i32 { match v.p.pnode.get(j) { Some(&n) if n != u32::MAX => weight(&v.p.m, n, v.p.ids.anger, lt::ASSOC), _ => 0 } }
/// Set what this mind has learnt fighting brings, harm and gain, 0 .. 1000 each (tests and tools only).
pub fn set_norm_parts(v: &mut Villager, harm: i32, gain: i32) {
    let ids = v.p.ids;
    for (t, w) in [(ids.danger, harm), (ids.food, gain)] {
        match v.p.m.store.find(ids.fight, t, lt::ASSOC) { Some(k) => v.p.m.store.set_slow(k, w.clamp(0, 1000) as i16), None if w > 0 => strengthen(&mut v.p.m, ids.fight, t, lt::ASSOC, w.clamp(0, 1000), None), None => {} }
    }
}
/// Set the grudge against `j` (tests and tools only: a mind learns its grudges).
pub fn set_grudge(v: &mut Villager, j: usize, w: i32) {
    let Some(&n) = v.p.pnode.get(j) else { return };
    if n == u32::MAX { return; }
    let a = v.p.ids.anger;
    match v.p.m.store.find(n, a, lt::ASSOC) { Some(k) => v.p.m.store.set_slow(k, w.clamp(0, 1000) as i16), None if w > 0 => strengthen(&mut v.p.m, n, a, lt::ASSOC, w.clamp(0, 1000), None), None => {} }
}
/// Its two parts: what fighting brings (harm, gain), each 0 .. 1000.
pub fn norm_parts(v: &Villager) -> (i32, i32) { let ids = &v.p.ids; (weight(&v.p.m, ids.fight, ids.danger, lt::ASSOC), weight(&v.p.m, ids.fight, ids.food, lt::ASSOC)) }
/// Its two links, for fading and inheriting (source, target, type).
pub fn norm_links(v: &Villager) -> [(u32, u32, u8); 2] { let ids = &v.p.ids; [(ids.fight, ids.danger, lt::ASSOC), (ids.fight, ids.food, lt::ASSOC)] }

fn record(x: &MentalExtAggr, j: u32) -> i32 { x.record.binary_search_by_key(&j, |r| r.0).map(|k| x.record[k].1 as i32).unwrap_or(0) }
fn add_record(x: &mut MentalExtAggr, j: u32, won: bool) {
    let d: i8 = if won { 1 } else { -1 };
    match x.record.binary_search_by_key(&j, |r| r.0) { Ok(k) => x.record[k].1 = (x.record[k].1 + d).clamp(-8, 8), Err(k) => x.record.insert(k, (j, d)) }
}

/// What the senses tell `aggr`, at every feed (before the think is scheduled): a blow felt and
/// whom it is blamed on; fights seen, and how they went for the striker.
pub fn sense(v: &mut Villager, f: &Feed, mode: u8, hunger: i32) {
    let pain = f.body.pain as i32;
    let rise = pain - v.ext_aggr.pain0;
    v.ext_aggr.pain0 = pain;
    let child = v.mental.ext.job == super::bridge::JOB_CHILD;
    let tick = v.mental.tick();
    let os = others(v);
    // A shove or blow felt, from the body that gave it (touch tells who, at arm's length).
    let hits: Vec<(Handle, bool)> = f.outcomes.iter().filter_map(|x| match x { Outcome::Hit { by, blow } => Some((*by, *blow)), _ => None }).collect();
    // Revenge taken: an armed blow of mine that landed on the one I hold a grudge against answers
    // the wrong, and the grudge eases by half (Boehm 1984; vengeance is satisfied, not renewed).
    if v.ext_aggr.on && v.ext_aggr.c.kind == K_REVENGE && v.ext_aggr.c.armed_out
        && f.outcomes.iter().any(|x| matches!(x, Outcome::Struck { h, hit: true } if *h == v.ext_aggr.c.h)) {
        let j = v.ext_aggr.c.j as usize;
        let g = grudge(v, j);
        set_grudge(v, j, g / 2);
        v.ext_aggr.ev[EV_SATED] += 1;
    }
    if let Some(&(by, blow)) = hits.iter().max_by_key(|x| (x.1, x.0)) {
        v.ext_aggr.ev[EV_FELT] += 1;
        let who = v.mental.known.iter().find(|k| k.h == by && k.look.stuff == Stuff::Skin && k.look.face != 0)
            .and_then(|k| v.mental.faces.binary_search_by_key(&k.look.face, |f| f.0).ok()).map(|q| v.mental.faces[q].1 as usize).filter(|&j| j != v.p.i);
        if let Some(j) = who {
            let hurt = if blow { 500 } else { 150 } + rise.max(0);
            v.ext_aggr.ev[EV_BLAMED] += 1;
            let node = v.p.pnode[j];
            // (A grudge, by the hurt and by temperament: a fierce mind holds one harder.)
            let rate = RATE_GRUDGE * hurt.min(500) / 500 * (500 + v.p.m.temperament.aggression.clamp(0, 1000)) / 1000;
            if node != u32::MAX { strengthen(&mut v.p.m, node, v.p.ids.anger, lt::ASSOC, rate, None); }
            v.p.feel_evidence(j, 0, 0, 0, EV_STRUCK * hurt.min(500) / 500);
            if !child && f.body.wounds < super::world::DOWN && !v.ext_aggr.on && v.ext_aggr.away == 0 {
                start(v, j as u32, by, K_DEFENCE, (400 + hurt).min(1000), tick);
            }
        }
    }
    if child || f.body.asleep { return; }
    // Challenged: a wordless shout at me, or someone in reach standing tall at me (I'm the nearest
    // to them). I'm in the contest too now: what I stand to lose is the ground I hold, more when
    // hungry (I may be at food), and I weigh answering or giving way.
    if !v.ext_aggr.on && v.ext_aggr.away == 0 && f.body.wounds < super::world::DOWN {
        let shouted = f.events.iter().filter_map(|e| match e { super::sense::Sensed::Heard { voice, words: None, to_me: true, .. } if *voice != 0 => Some(*voice), _ => None })
            .filter_map(|face| v.mental.faces.binary_search_by_key(&face, |f| f.0).ok().map(|q| v.mental.faces[q].1 as usize)).find(|&j| j != v.p.i);
        let stood = os.iter().filter(|o| o.posture == Posture::Display && reach(o) <= NEAR && o.size >= 2)
            .find(|o| !os.iter().any(|p| p.j != o.j && FeltSecs((p.dx - o.dx).abs().max((p.dy - o.dy).abs())) < reach(o))).map(|o| o.j);
        if let Some(j) = shouted.or(stood) {
            if let Some(o) = os.iter().find(|o| o.j == j) {
                let stake = (GROUND + hunger.clamp(0, 1000) * 4 / 10).min(1000);
                start(v, j as u32, o.h, K_DEFENCE, stake, tick);
            }
        }
    }
    // Contests seen (someone standing tall, menacing, shoving or striking, not at me): followed for
    // a while to see how it goes for them.
    let mine = if v.ext_aggr.on { Some(v.ext_aggr.c.j) } else { None };
    let ids_anger = v.p.ids.anger;
    let fight_harm = (v.p.ids.fight, v.p.ids.danger);
    for o in os.iter().filter(|o| rung_seen(o.posture).is_some() && Some(o.j as u32) != mine && !hits.iter().any(|x| x.0 == o.h)) {
        let r = rung_seen(o.posture).unwrap_or(0);
        // (A contest followed from its display on still has its strike weighed when it comes:
        // once per contest seen, whenever in it the blow falls.)
        let k = match v.ext_aggr.seen.iter().position(|s| s.j == o.j as u32) {
            // (Still at it: the following lasts 40 ticks from the last sight of the contest, so a
            // long contest is weighed and learnt from once, at its end, not every 40 ticks.)
            Some(k) => { let s = &mut v.ext_aggr.seen[k]; s.top = s.top.max(r); s.tick = tick; k }
            None => { v.ext_aggr.seen.push(Seen { j: o.j as u32, tick, down: false, top: r, ran: false, struck: false }); v.ext_aggr.ev[EV_SEEN] += 1; v.ext_aggr.seen.len() - 1 }
        };
        if o.posture != Posture::Striking || v.ext_aggr.seen[k].struck { continue; }
        v.ext_aggr.seen[k].struck = true;
        // Someone striking beside one of mine (kin or close friend, the nearest to the striker):
        // a grudge against the striker, as if hurt myself but less (who struck whom is judged by
        // eye, and can be wrong).
        if let Some(k) = os.iter().filter(|p| p.j != o.j && FeltSecs((p.dx - o.dx).abs().max((p.dy - o.dy).abs())) <= BESIDE).min_by_key(|p| ((p.dx - o.dx).abs().max((p.dy - o.dy).abs()), p.j)) {
            if v.p.warmth(k.j) >= KIN_AT {
                let node = v.p.pnode[o.j];
                let rate = RATE_KIN_GRUDGE * if k.posture == Posture::Lying { 3 } else { 1 } * (500 + v.p.m.temperament.aggression.clamp(0, 1000)) / 1000;
                if node != u32::MAX { strengthen(&mut v.p.m, node, ids_anger, lt::ASSOC, rate.min(1000), None); }
                v.p.feel_evidence(o.j, 0, 0, 0, EV_STRUCK / 2);
                v.ext_aggr.ev[EV_KIN] += 1;
                // (Harm seen done to one of mine teaches that fighting brings harm.)
                if mode != AGGR_NORM0 { strengthen(&mut v.p.m, fight_harm.0, fight_harm.1, lt::ASSOC, RATE_SEEN[core::FIGHT as usize] * 2, None); v.ext_aggr.ev[EV_HARM] += 1; }
            }
        }
        // Thinking less of someone seen striking, in proportion to how bad I've learnt fighting is.
        let n = norm(v);
        if n > 0 { v.p.feel_evidence(o.j, 0, 0, 0, EV_SEEN_STRIKE * n / 1000); }
        // A sanction: standing against the striker, if I've learnt fighting brings harm.
        if n >= SANCTION_AT && o.size >= 2 && f.body.wounds < super::world::DOWN && !v.ext_aggr.on && v.ext_aggr.away == 0 && reach(o) <= NEAR.mul_div(2, 1) {
            start(v, o.j as u32, o.h, K_SANCTION, n, tick);
        }
    }
    // (A contest under way keeps the mind thinking each tick: each round is its choice.)
    if v.ext_aggr.on { v.mental.wake = true; }
    for s in v.ext_aggr.seen.iter_mut() {
        if let Some(o) = os.iter().find(|o| o.j as u32 == s.j) {
            if o.posture == Posture::Lying { s.down = true; } if o.posture == Posture::Running { s.ran = true; }
            // (Seen back at rest, out of any contest posture: a strike in a fresh contest of theirs
            // is weighed afresh.)
            if matches!(o.posture, Posture::Still | Posture::Walking) { s.struck = false; }
        }
    }
    // Done following: someone seen go down, or run off, after standing up to someone teaches that
    // fighting brings harm; one still there, that it pays (it got what it stood for, as far as I
    // could see). The higher the contest went, the more it teaches.
    let learn = mode != AGGR_NORM0;
    let ids = v.p.ids;
    let mut k = 0;
    while k < v.ext_aggr.seen.len() {
        let s = v.ext_aggr.seen[k];
        if tick >= s.tick + FOLLOW_TICKS {
            v.ext_aggr.seen.remove(k);
            if learn {
                let rate = RATE_SEEN[(s.top as usize).min(core::RUNGS - 1)];
                if s.down || s.ran { strengthen(&mut v.p.m, ids.fight, ids.danger, lt::ASSOC, rate, None); v.ext_aggr.ev[EV_HARM] += 1; }
                // (A display that fizzled shows nothing either way: only a contest pressed past
                // display, and still standing, shows fighting paying.)
                else if s.top > core::DISPLAY { strengthen(&mut v.p.m, ids.fight, ids.food, lt::ASSOC, rate, None); v.ext_aggr.ev[EV_GAIN] += 1; }
            }
        } else { k += 1; }
    }
}

fn start(v: &mut Villager, j: u32, h: Handle, kind: u8, stake: i32, tick: u32) {
    v.ext_aggr.c = Contest { j, h, kind, stake: stake.clamp(0, 1000), mine: NONE_R, theirs: NONE_R, rounds: 0, all: 0, top: 0, gone: 0, since: tick, down: 0, armed_out: false };
    v.ext_aggr.on = true;
    v.ext_aggr.ev[EV_START + kind as usize] += 1;
}

/// The contest's end: what this mind learns from it.
fn end(v: &mut Villager, won: bool, mode: u8) {
    let c = v.ext_aggr.c;
    v.ext_aggr.on = false;
    v.ext_aggr.ev[EV_TOP + (c.top as usize).min(core::RUNGS - 1)] += 1;
    v.ext_aggr.ev[if won { EV_WON } else { EV_YIELD }] += 1;
    v.ext_aggr.ev[EV_ROUNDS] += c.all as u32;
    v.ext_aggr.conf = core::after_contest(&PARAMS, v.ext_aggr.conf, won);
    add_record(&mut v.ext_aggr, c.j, won);
    let ids = v.p.ids;
    let node = v.p.pnode.get(c.j as usize).copied().unwrap_or(u32::MAX);
    // Lost: fear of this rival, more the further it went.
    if !won && node != u32::MAX { strengthen(&mut v.p.m, node, ids.danger, lt::ASSOC, RATE_FEAR[(c.top as usize).min(core::RUNGS - 1)], None); }
    if mode == AGGR_NORM0 { return; }
    // Norms from my own contests that came to blows: lost (or hurt) teaches harm; won over food,
    // gain.
    if c.top >= core::CONTACT {
        if !won || v.ext_aggr.pain0 >= 400 { strengthen(&mut v.p.m, ids.fight, ids.danger, lt::ASSOC, RATE_OWN_HARM, None); v.ext_aggr.ev[EV_HARM] += 1; }
        else if c.kind == K_FOOD { strengthen(&mut v.p.m, ids.fight, ids.food, lt::ASSOC, RATE_OWN_GAIN, None); v.ext_aggr.ev[EV_GAIN] += 1; }
    }
}

/// Is this act a shove or blow at a person (a body this mind knows as one)?
fn at_person(v: &Villager, a: Act) -> bool {
    match a { Act::Strike(h) | Act::Shove(h) | Act::Attack(h) => v.mental.known.iter().any(|k| k.h == h && k.look.stuff == Stuff::Skin), _ => false }
}

/// The act for a rung, at the rival.
fn rung_act(r: u8, h: Handle) -> Act {
    match r { core::DISPLAY => Act::Display(h), core::THREAT => Act::Threaten(h), core::CONTACT => Act::Shove(h), core::FIGHT => Act::Strike(h), core::ARMED => Act::Attack(h), _ => Act::Stay }
}

/// What a food contest is worth to me: hunger, against how warm I feel to the rival (kin and
/// friends are seldom contested), when I'm at or reaching for food and the rival is at it too.
fn food_stake(v: &Villager, f: &Feed, last: Act, o: &Other, hunger: i32) -> i32 {
    // (Children aren't contested for food: a grown mind sees a smaller body as a child's.)
    if hunger < HUNGRY || o.size < 2 { return 0; }
    let target = match last { Act::Eat(h) | Act::WalkTo(h) | Act::PickUp(h) => h, _ => return 0 };
    let m = &v.mental;
    let Some(k) = m.known.iter().find(|k| k.h == target) else { return 0 };
    let food = k.look.fruit.is_some() || k.look.stuff == Stuff::Meat;
    if !food || k.kind == NO_KIND { return 0; }
    let failed = f.outcomes.iter().any(|x| matches!(x, Outcome::Failed(h) if *h == target));
    let scarce = match k.look.fruit { Some(n) => (1000 - n as i32 * 100).clamp(0, 1000), None => 500 };
    let near_it = FeltSecs((k.x - m.me.0 - o.dx).abs().max((k.y - m.me.1 - o.dy).abs())) <= NEAR;
    // Only food that's running out (the rival took the last, or little is left) is worth a contest.
    if !near_it || !(failed || scarce >= 800) { return 0; }
    let warm = v.p.warmth(o.j);
    (hunger.min(1000) * scarce / 1000) * (1000 - warm.clamp(0, 1000)) / 1000
}

/// The last step of a mind's choice under `aggr`: a contest under way goes on (or ends), or one
/// starts from a want; otherwise the act stands.
pub fn act(v: &mut Villager, f: &Feed, mode: u8, act0: Act, say: Option<Speech>, hunger: i32, seed: u64) -> (Act, Option<Speech>) {
    let tick = v.mental.tick();
    // Under `aggr` only a contest's round strikes a person: the mind's own anger reflex (a snap at
    // someone, `mind::choose`) is at most a contest's opening (below), never a blow of its own, in
    // every path out of here (a child's, an unseen target's, a contest just ended).
    v.ext_aggr.c.armed_out = false;
    let snap = at_person(v, act0);
    if snap { v.ext_aggr.ev[EV_SNAP] += 1; }
    let act = if snap { Act::Stay } else { act0 };
    // Confidence fades by the day.
    let day = tick / 300;
    while v.ext_aggr.day < day { v.ext_aggr.conf = core::decay_day(&PARAMS, v.ext_aggr.conf); v.ext_aggr.day += 1; }
    // Asleep, down or a child: no contest (one under way is dropped, and nothing learnt from it).
    if v.mental.ext.job == super::bridge::JOB_CHILD || f.body.asleep || f.body.wounds >= super::world::DOWN { v.ext_aggr.on = false; return (act, say); }
    if v.ext_aggr.away > 0 {
        v.ext_aggr.away -= 1;
        return (Act::Flee { from: v.ext_aggr.away_from, run: false }, say);
    }
    let os = others(v);
    if !v.ext_aggr.on {
        // Revenge: a rival my mind links to harm, met in reach while I'm angry.
        let anger = v.p.m.act(v.p.ids.anger);
        let mut best: Option<(i32, u8, usize)> = None;
        // The mind's own anger reflex (a snap at someone, `mind::choose`): under `aggr` it is a
        // contest's opening, not a blow, so every blow is a contest's choice.
        if let Act::Strike(h) | Act::Shove(h) | Act::Attack(h) = act0 {
            if let Some(o) = os.iter().find(|o| o.h == h) {
                let s = (anger.min(1000)).max(200);
                start(v, o.j as u32, o.h, K_REVENGE, s, tick);
            }
        }
        // An enemy found alone or asleep: an armed attack, if this mind's weighing favours it.
        if !v.ext_aggr.on && mode != AGGR_NULL {
            for o in os.iter().filter(|o| reach(o) <= NEAR && o.size >= 2) {
                let node = v.p.pnode[o.j];
                if node == u32::MAX { continue; }
                let grudge = weight(&v.p.m, node, v.p.ids.anger, lt::ASSOC);
                if grudge < AMBUSH_GRUDGE { continue; }
                let asleep = o.posture == Posture::Lying;
                let theirs = os.iter().filter(|a| a.j != o.j && FeltSecs((a.dx - o.dx).abs().max((a.dy - o.dy).abs())) <= NEAR.mul_div(2, 1) && v.p.warmth(a.j) < 300).count() as i32;
                let alone = os.iter().filter(|a| a.j != o.j && FeltSecs((a.dx - o.dx).abs().max((a.dy - o.dy).abs())) <= NEAR.mul_div(2, 1)).count() == theirs as usize && theirs == 0;
                // (A sleeper too only when alone: one asleep among their household is not caught alone.)
                if !alone { continue; }
                let mine_allies = os.iter().filter(|a| a.j != o.j && reach(a) <= NEAR && v.p.warmth(a.j) >= 300).count() as i32;
                let own = Ability { size: 1000, condition: (1000 - f.body.pain as i32 / 2).clamp(0, 1000), allies: mine_allies, confidence: v.ext_aggr.conf };
                let rival = Rival { seen: Ability { size: size_of(o.size), condition: if asleep { 0 } else { 1000 }, allies: theirs, confidence: 0 }, record: record(&v.ext_aggr, o.j as u32), told: 0, matched: 0 };
                let roused = anger.max(grudge * v.p.m.temperament.aggression.clamp(0, 1000) / 1000);
                let feel = Feel { anger: roused, fear: weight(&v.p.m, node, v.p.ids.danger, lt::ASSOC), norm: norm(v) };
                let gain = grudge * core::win_chance(&PARAMS, &own, &rival) / 1000;
                let noise = (crate::rng::roll(seed, tick, v.p.i as u32, 0xa6b5) - 500) * PARAMS.noise / 1000;
                if gain - core::felt_cost(&PARAMS, core::ARMED, &feel) > PARAMS.margin + noise {
                    start(v, o.j as u32, o.h, K_REVENGE, grudge, tick);
                    v.ext_aggr.c.mine = core::ARMED; v.ext_aggr.c.top = core::ARMED;
                    v.ext_aggr.ev[EV_AMBUSH] += 1; v.ext_aggr.ev[EV_ARMED] += 1;
                    v.ext_aggr.c.armed_out = true;
                    return (Act::Attack(o.h), say);
                }
            }
        }
        for (k, o) in os.iter().enumerate().filter(|(_, o)| !v.ext_aggr.on && reach(o) <= NEAR && o.posture != Posture::Lying && o.size >= 2) {
            let node = v.p.pnode[o.j];
            if node == u32::MAX { continue; }
            let grudge = weight(&v.p.m, node, v.p.ids.anger, lt::ASSOC);
            // (A grudge is anger at someone: meeting them rouses it, the more in a fierce temper.)
            let roused = anger.max(grudge * v.p.m.temperament.aggression.clamp(0, 1000) / 1000);
            // (What it is worth: the wrong to be answered, the grudge itself; anger lowers the cost.)
            let rev = if grudge >= GRUDGE_AT && roused >= ANGRY_AT { grudge } else { 0 };
            let food = food_stake(v, f, act, o, hunger);
            for (s, kind) in [(rev, K_REVENGE), (food, K_FOOD)] { if s > 0 && best.is_none_or(|b| s > b.0) { best = Some((s, kind, k)); } }
        }
        if !v.ext_aggr.on {
            let Some((s, kind, k)) = best else { return (act, say) };
            let o = &os[k];
            start(v, o.j as u32, o.h, kind, s, tick);
        }
    }
    // A round.
    let c = v.ext_aggr.c;
    let Some(o) = os.iter().find(|o| o.j as u32 == c.j) else {
        v.ext_aggr.c.gone += 1;
        if v.ext_aggr.c.gone >= GONE_THINKS { end(v, true, mode); }
        return (act, say);
    };
    if reach(o) > NEAR.mul_div(2, 1) { v.ext_aggr.c.gone += 1; if v.ext_aggr.c.gone >= GONE_THINKS { end(v, true, mode); return (act, say); } } else { v.ext_aggr.c.gone = 0; }
    let ids = v.p.ids;
    let node = v.p.pnode[o.j];
    let grudge = if node != u32::MAX { weight(&v.p.m, node, ids.anger, lt::ASSOC) } else { 0 };
    let anger = v.p.m.act(ids.anger);
    // The rival runs off: it has given way.
    if o.posture == Posture::Running && c.mine != NONE_R { end(v, true, mode); return (act, say); }
    if o.posture == Posture::Lying {
        // (Going on at one lying down is a few blows' choice, not a vigil: after `ON_DOWN_THINKS`
        // thinks at a rival on the ground the contest ends, landed or not, and the mind lets the
        // grudge go by half for now, so it doesn't open the same attack again at once.)
        v.ext_aggr.c.down = v.ext_aggr.c.down.saturating_add(1);
        if v.ext_aggr.c.down > ON_DOWN_THINKS {
            if c.kind == K_REVENGE { set_grudge(v, c.j as usize, grudge / 2); }
            end(v, true, mode);
            return (act, say);
        }
        // Down: the contest is won. Going on at a downed rival is a separate, rare choice: only
        // with a strong grudge and in a rage (and never in the null arm).
        if mode != AGGR_NULL && grudge >= 800 && anger >= 900 { v.ext_aggr.ev[EV_ON_DOWN] += 1; v.ext_aggr.ev[EV_BLOWS] += 1; return (Act::Strike(o.h), say); }
        // An armed attack out of a strong grudge (proactive) means to finish what it began.
        if mode != AGGR_NULL && c.kind == K_REVENGE && c.top == core::ARMED && grudge >= AMBUSH_GRUDGE { v.ext_aggr.ev[EV_ON_DOWN] += 1; v.ext_aggr.ev[EV_ARMED] += 1; v.ext_aggr.c.armed_out = true; return (Act::Attack(o.h), say); }
        end(v, true, mode);
        return (act, say);
    }
    v.ext_aggr.c.down = 0;
    let theirs = rung_seen(o.posture).map_or(c.theirs, |r| if c.theirs == NONE_R { r } else { r.max(c.theirs) });
    let fed = f.body.fed as i32;
    // (What a mind feels of its own state: pain, which every blow raises, being down, and hunger.
    // The weakness graded wounds leave (`fv-wounds`) is not felt as such, on purpose for now: the
    // body is weaker in the world (`World::strength`), but the mind only learns it by losing. A
    // known gap, listed in the gate, until the feed carries it.)
    let condition = (1000 - f.body.pain as i32 / 2 - f.body.wounds as i32 * 250).clamp(0, 1000) * (500 + fed.min(1000) / 2) / 1000;
    let allies = os.iter().filter(|a| a.j != o.j && reach(a) <= NEAR && v.p.pnode[a.j] != u32::MAX && v.p.warmth(a.j) >= 300).count() as i32;
    let own = Ability { size: 1000, condition, allies, confidence: v.ext_aggr.conf };
    let rival_allies = os.iter().filter(|a| a.j != o.j && FeltSecs((a.dx - o.dx).abs().max((a.dy - o.dy).abs())) <= NEAR && v.p.pnode[a.j] != u32::MAX && v.p.warmth(a.j) < 0).count() as i32;
    let rival = Rival { seen: Ability { size: size_of(o.size), condition: 1000, allies: rival_allies, confidence: 0 }, record: record(&v.ext_aggr, c.j), told: (-v.p.warmth(o.j)).clamp(0, 1000), matched: if theirs == NONE_R { 0 } else { theirs as i32 + 1 } };
    let fear = if node != u32::MAX { weight(&v.p.m, node, ids.danger, lt::ASSOC) } else { 0 };
    let roused = anger.max(grudge * v.p.m.temperament.aggression.clamp(0, 1000) / 1000);
    // Provocation (reactive aggression: Berkowitz 1989; Wrangham 2018): a rival's threat or shove,
    // and pain felt, rouse anger in proportion to temperament, on top of what the mind already
    // feels. A calm mind barely rises; a fierce one is quickly hot.
    let seen_level = if theirs == NONE_R { 0 } else { theirs as i32 + 1 };
    let provoked = v.p.m.temperament.aggression.clamp(0, 1000) * (seen_level * PROVOKE_RUNG + f.body.pain as i32 * PROVOKE_PAIN / 1000) / 1000;
    let feel = Feel { anger: anger.max(provoked).max(if c.kind == K_REVENGE { roused } else { 0 }).min(1000), fear, norm: norm(v) };
    let stake = match c.kind { K_REVENGE => c.stake.max(grudge), _ => c.stake };
    let mine = if c.mine == NONE_R { None } else { Some(c.mine) };
    let roll = crate::rng::roll(seed, tick, v.p.i as u32, 0xa66e);
    // The null arm: never past display (its ladder has no higher rung).
    let params = if mode == AGGR_NULL { &NULL_PARAMS } else { &PARAMS };
    let choice = core::choose(params, stake, mine, if theirs == NONE_R { None } else { Some(theirs) }, c.rounds as i32, &own, &rival, &feel, roll);
    let x = &mut v.ext_aggr;
    x.c.theirs = theirs;
    x.c.all = x.c.all.saturating_add(1);
    let level = |a: u8, b: u8| -> u8 { match (a, b) { (NONE_R, b) => b, (a, NONE_R) => a, (a, b) => a.max(b) } };
    let before = level(c.mine, c.theirs);
    let r = match choice {
        Choice::Yield => {
            let from = super::fixed::bearing(o.dx, o.dy).rem_euclid(4096) as u16;
            end(v, false, mode);
            v.ext_aggr.away = AWAY_THINKS;
            v.ext_aggr.away_from = from;
            // (Giving way is a visible retreat: backing off at a run.)
            return (Act::Flee { from, run: true }, say);
        }
        Choice::Hold => x.c.mine,
        Choice::Escalate(r) => r,
    };
    x.c.mine = r;
    x.c.top = x.c.top.max(r);
    if level(x.c.mine, x.c.theirs) == before { x.c.rounds = x.c.rounds.saturating_add(1); } else { x.c.rounds = 0; }
    match r { core::ARMED => x.ev[EV_ARMED] += 1, core::FIGHT => x.ev[EV_BLOWS] += 1, core::CONTACT => x.ev[EV_SHOVES] += 1, core::THREAT => x.ev[EV_THREATS] += 1, _ => {} }
    x.c.armed_out = r == core::ARMED;
    (rung_act(r, o.h), say)
}

/// A newborn's norms come from its mother's (as seeded beliefs pass: taught by being raised
/// among them), at half strength.
pub fn inherit(child: &mut Villager, mother: &Villager) {
    for (u, w, t) in norm_links(mother) {
        let k = weight(&mother.p.m, u, w, t) / 2;
        if k > 0 { strengthen(&mut child.p.m, u, w, t, k, None); }
    }
}

/// A slot reused by someone new (`sim::forget`): what this mind held against its last owner goes
/// (the record, a contest, fights followed, and the grudge and fear links, set to nothing).
pub fn forget(v: &mut Villager, j: usize) {
    let j32 = j as u32;
    let x = &mut v.ext_aggr;
    x.record.retain(|r| r.0 != j32);
    x.seen.retain(|s| s.j != j32);
    if x.on && x.c.j == j32 { x.on = false; }
    let node = v.p.pnode.get(j).copied().unwrap_or(u32::MAX);
    if node == u32::MAX { return; }
    let ids = v.p.ids;
    for t in [ids.anger, ids.danger] { if let Some(k) = v.p.m.store.find(node, t, lt::ASSOC) { v.p.m.store.set_slow(k, 0); } }
}

/// Grudges this mind holds (a measure): how many people it holds one against at or over `GRUDGE_AT`,
/// and at or over `AMBUSH_GRUDGE`.
pub fn grudges(v: &Villager) -> (u32, u32) {
    let mut n = (0, 0);
    for &node in v.p.pnode.iter().filter(|&&x| x != u32::MAX) {
        let g = weight(&v.p.m, node, v.p.ids.anger, lt::ASSOC);
        if g >= GRUDGE_AT { n.0 += 1; }
        if g >= AMBUSH_GRUDGE { n.1 += 1; }
    }
    n
}

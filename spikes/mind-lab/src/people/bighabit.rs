//! Habits S1 (decisions 12.1, 12.3, 12.4, 12.5): **hand-written habits as big nodes** in a
//! stage-5 person (`S5Config::big_habits`, mode `hb`).
//!
//! - **A habit is a node of the mind** (`habit: fed-nearby`), linked from the nodes it listens to
//!   (its concept inputs; "a person" for `someone`; the habits that ask it). Its **strength is the
//!   weight of those links**: it grows with each prediction kept (a delta rule towards 1000, at a
//!   rate set by temperament), falls by a quarter with each one broken, and fades each night as
//!   every learnt link does (`own_fade`). A habit whose links fade away goes dormant with the rest
//!   of the graph, and comes back when its inputs are strongly active together.
//! - **Firing** (each think, before it): how strongly a habit fires is set by its inputs'
//!   activation (the weakest of them, or the strongest for `any`); no input is a gate. Below
//!   `FIRE_FLOOR` it doesn't run (to spend nothing), and it runs at most once in `FIRE_GAP` ticks.
//! - **Output is more node weights** (12.3): the program's answer, grounded onto the mind's own
//!   nodes (a place onto its place node), is pushed as activation, `gain × score × firing ×
//!   strength`, along with the habit's own node (it comes to mind). Choice is the mind's: nothing
//!   here takes the body.
//! - **Predictions**: a firing that pushed something predicts a record (eating, drinking, sleeping,
//!   seeing someone) at the place it pushed, within a window. Kept: the habit strengthens. If the
//!   body got there and the window closed without it: broken, a surprise (the place and the habit
//!   come to mind), and the habit weakens. If the mind never went there, the prediction was never
//!   tested.
//! - **"Where is X?"** (stage 5's question): a `someone` habit that fired for the person asked
//!   about, and is strong enough (`TRUST_AT`, lowered by stress as thinking is cut), answers the
//!   question instead of thinking it through. Weaker, the question is thought through as before.
//! - **What a habit is told** comes from this person's own senses and body: people in sight now
//!   (`seen`, on a change of place or every `RETELL` ticks), a meal or a drink felt as a drop in
//!   hunger or thirst (`did eat`/`did drink`, at the place I am), sleep (`did sleep`, where I lie
//!   down), and on each drink, the places walked since the last one (`moved`, towards the water).
//!
//! Every rule above that decides an outcome is listed in the S1 note, with its value.

use super::person::{strengthen, Person};
use super::stage5::RETELL;
use super::world::World;
use crate::graph::lt;
use crate::habits::cost::{self, Bound, Brain, Ceilings};
use crate::habits::kit;
use crate::habits::lang::*;
use crate::habits::run::Habit;
use crate::mind::Action;
use crate::store::Store;
use std::hash::{Hash, Hasher};
use std::sync::Arc;

/// A habit doesn't run below this firing (the level at which a node is an option, `OPTION_AT`).
pub const FIRE_FLOOR: i32 = crate::mind::OPTION_AT;
/// A habit runs at most once in this many ticks.
pub const FIRE_GAP: u32 = 10;
/// A hand-written habit's strength when a mind is founded with it.
pub const START: i32 = 300;
/// A broken prediction keeps this much of the habit's strength (per mille).
pub const BROKEN_KEEP: i32 = 750;
/// A `someone` habit at least this strong (cut by stress as thinking is) answers "where is X?".
pub const TRUST_AT: i32 = 500;
/// Any drop in hunger or thirst is felt as a meal or a drink: between thinks they only rise
/// otherwise. (Review finding 9: the first version needed a drop of 300, so a meal eaten below
/// hunger 300, which empties to 0, was never told.)
pub const FELT_DROP: i32 = 1;
/// Places walked since the last drink, kept for the way there (at most).
pub const PATH_MAX: usize = 16;
/// A dormant habit comes back when its inputs fire it at least this strongly.
pub const REVIVE_AT: i32 = 500;
/// The least fuel a tell is given (each habit gets at least its own observe bound).
pub const TELL_FUEL: i64 = 400;
/// A broken prediction brings the place and the habit to mind this strongly (`tom::SURPRISE_CUE`).
pub const SURPRISE_CUE: i32 = super::tom::SURPRISE_CUE;
/// Habits S3 (`S5Config::stand_in`): a habit that fired and pushed something, at least this strong
/// (its record of predictions kept), stands in for part of the think, which is cut (as stress of
/// that cut would cut it) by 950 per mille times its strength past this point over the rest of
/// the way to 1000, at most `STAND_MAX`. (A first version keyed it on firing × strength from
/// 300: it bit on 140 thinks a valley-month, with cuts too small to change a think.)
pub const STAND_AT: i32 = 400;
/// (Review C, H1) a listening habit whose link out to a place has faded away and been forgotten
/// remakes it at this weight when it pushes there again: weak, so it must relearn (kept predictions
/// strengthen it, nightly fading takes it again if not). Above `mind::PRUNE_BELOW` and `FADED_AT`.
/// (Before: a faded link gave strength 0 for good, so a woken habit went straight back to sleep.)
pub const RELEARN: i32 = 60;
pub const STAND_MAX: i32 = 700;
/// Habits stage D (12.20, `S5Config::stored`): **habits are stored, not weakened.** Each habit has an
/// access weight on how it reads its inputs (it still draws no activation, 12.7): a firing is its
/// inputs' firing × access / 1000. A new habit's access, per mille.
pub const ACCESS_START: i32 = 500;
/// Each firing brings access this share (per mille) of the way to 1000: use strengthens.
pub const ACCESS_USE: i32 = 100;
/// Each night access loses this per mille: disuse fades it (~40 nights from 500 to dormant).
pub const ACCESS_FADE: i32 = 30;
/// Below this access a habit is dormant: its links out stay as they were.
pub const ACCESS_DORMANT: i32 = 150;
/// A dormant habit wakes when its inputs fire it at least `REVIVE_AT` (before access), at this access.
pub const ACCESS_WAKE: i32 = 300;
/// After waking, pushes within this many ticks count as "after waking" (three days), for measures.
pub const WAKE_WINDOW: u32 = 3 * super::stage5::DAY_LEN;
/// Habits S3: a drop of at least this much in cold, loneliness or dirt is felt (warmed up, found
/// company, got clean). Each rises or falls by more than this in a tick when it changes.
pub const RH_FELT: i32 = 5;

/// Habits S3: where a habit came from (hand-written, or grown in sleep from the mind's chains),
/// and for a grown one the context it was compiled from.
#[derive(Clone, Copy, Debug, Default, Hash, PartialEq, Eq)]
pub struct Origin { pub grown: bool, pub night: u32, pub drive: u8, pub tod: u8, pub target: i32, pub good: u32, pub n: u32 }

/// A prediction outstanding: where, about whom, until when, and whether the body got there.
#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub struct Pending { pub place: i32, pub who: i32, pub until: u32, pub arrived: bool }

/// Measures per habit (never read by the mind; not hashed).
#[derive(Clone, Copy, Debug, Default)]
pub struct HStat {
    pub fired: u64, pub fire_sum: u64, pub pushed: u64, pub followed: u64, pub overridden: u64,
    pub kept: u64, pub broken: u64, pub lapsed: u64, pub refused: u64,
    pub asks: u64, pub ask_fuel: u64, pub observe_fuel: u64, pub forget_fuel: u64, pub answered: u64, pub revived: u64,
    /// (Review finding 1) pushes to a place other than where the mind is, and of those followed.
    pub pushed_away: u64, pub followed_away: u64,
    /// Records told to this habit (only the kinds it watches).
    pub told: u64,
    /// Habits S3: thinks this habit stood in for (cut shallower), and the cut summed (per mille).
    pub stood: u64, pub stood_cut: u64,
    /// (Review C, H1) wakings followed by a push in the same firing; links remade to relearn.
    pub woke_pushed: u64, pub relearned: u64,
    /// (Stage D, 12.20) wakings: the strength each woke at (summed), and pushes and of those
    /// followed in the `WAKE_WINDOW` after; the tick of the last waking.
    pub woke_strength: u64, pub after_wake_pushed: u64, pub after_wake_followed: u64, pub woke_at: Option<u32>,
    /// (Review D, M3) of those, pushes elsewhere than where the mind is, and of them followed.
    pub after_wake_pushed_away: u64, pub after_wake_followed_away: u64,
    /// (Review D, M3) the night this habit first went dormant with strength still in its links.
    pub first_dormant: Option<u32>,
}

#[derive(Clone, Debug)]
pub struct BigHabits {
    pub habits: Vec<Habit>,
    pub bounds: Vec<Bound>,
    /// Per habit, per push, the bound of the view it pushes; and of its `expect … at` view.
    pub push_bound: Vec<Vec<i64>>, pub at_bound: Vec<i64>,
    /// The habit's node in this mind.
    pub node: Vec<u32>,
    /// The nodes whose links into the habit's node are its strength.
    pub from: Vec<Vec<u32>>,
    /// Per input: its concept node (`u32::MAX` for `someone` and `here`).
    pub ins: Vec<Vec<u32>>,
    pub last_fire: Vec<u32>,
    pub pending: Vec<Option<Pending>>,
    /// This think's firings that pushed a place: (habit, the place), for "followed".
    pub fired_now: Vec<(u8, i32)>,
    /// Per person: the place and tick of the last sighting told.
    pub seen_told: Vec<(i32, u32)>,
    /// Hunger and thirst at the last think (a drop is a meal or a drink).
    pub body: (i32, i32),
    /// Places walked since the last drink.
    pub path: Vec<i32>,
    pub stats: Vec<HStat>,
    /// (A variant, after the first comparison) the strength links run from the habit to what it
    /// listens to, not into the habit (`S5Config::big_out`).
    pub out: bool,
    /// (Review finding 4) the kinds of record each habit's observe can use (`None`: any); a record
    /// is told only to the habits that watch its kind.
    pub watch: Vec<Option<Vec<i32>>>,
    /// (Review findings 1 and 5) bit 1: pushes worked out but not given to the mind (a shadow);
    /// bit 2: the habit's own node not cued. 0: both given (`S5Config::big_quiet`).
    pub quiet: u8,
    /// Habits S3 (12.7, `S5Config::listen`): strength links run out of the habit node to the
    /// places it pushes (`from` holds those places' nodes); inputs are read and nothing more.
    pub listen: bool,
    /// Habits S3 (12.9): this mind's walking pace (thousandths of a cell a tick).
    pub pace: i32,
    /// Habits S3: cheap telling (`S5Config::cheap_tell`): per habit, the (kind, act) pairs its
    /// observe can use (`NONE` act: any), and sightings told only on a change of place.
    pub cheap: bool,
    pub acts: Vec<Option<Vec<(i32, i32)>>>,
    /// Habits S3 (rhythms on): cold, loneliness and dirt at the last think (−1: none yet).
    pub rh: bool, pub rbody: [i32; 3],
    /// Habits S3 (rhythms on): the place I am at and since when (relief is told only soon after
    /// getting somewhere: `chains::CONTIG`).
    pub here_since: (i32, u32),
    /// Habits S3: where each habit came from.
    pub origin: Vec<Origin>,
    /// Habits S3 (`S5Config::stand_in`): a strong firing cuts the think; the cut it replaced.
    pub stand: bool, pub saved_cut: Option<i32>,
    /// Habits stage D (12.20): stored, not weakened: per habit, its access weight (empty when off).
    pub stored: bool, pub access: Vec<i32>,
    /// (Measure; not hashed) whether a habit pushed anything into this think.
    pub pushed_now: bool,
}
impl Hash for BigHabits {
    fn hash<H: Hasher>(&self, h: &mut H) {
        h.write_u64(self.habits.len() as u64);
        for x in &self.habits { x.hash(h); }
        self.bounds.hash(h); self.node.hash(h); self.from.hash(h); self.ins.hash(h); self.last_fire.hash(h); self.pending.hash(h);
        self.fired_now.hash(h); self.seen_told.hash(h); self.body.hash(h); self.path.hash(h);
        if self.out { 0x0du8.hash(h); }
        if self.quiet != 0 { 0x0eu8.hash(h); self.quiet.hash(h); }
        if self.listen { 0x0fu8.hash(h); self.pace.hash(h); self.origin.hash(h); }
        if self.cheap { 0x10u8.hash(h); }
        if self.rh { 0x11u8.hash(h); self.rbody.hash(h); self.here_since.hash(h); }
        if self.stand { 0x12u8.hash(h); self.saved_cut.hash(h); }
        if self.stored { 0x13u8.hash(h); self.access.hash(h); }
    }
}
impl BigHabits {
    /// Packed bytes: descriptions, tables, and the bookkeeping (the nodes and links are the mind's).
    pub fn bytes(&self) -> usize {
        self.habits.iter().map(|x| x.desc.size() + x.bytes()).sum::<usize>() + self.habits.len() * (4 + 4 + 13) + self.seen_told.len() * 8 + 8 + self.path.len() * 4
    }
}

/// The kinds of record a description's observe statements can act on: each top-level statement
/// must sit under an `if` that requires `(= kind K)` (in either order, alone or in an `and`);
/// otherwise `None` (it may act on any record).
pub fn watched_kinds(d: &Desc) -> Option<Vec<i32>> {
    fn kinds(e: &E) -> Option<Vec<i32>> {
        match e {
            E::Op(Op::Eq, a, b) => match (&**a, &**b) { (E::F(F::Kind), E::C(k)) | (E::C(k), E::F(F::Kind)) => Some(vec![*k]), _ => None },
            E::Op(Op::And, a, b) => match (kinds(a), kinds(b)) { (Some(x), Some(y)) => Some(x.into_iter().filter(|k| y.contains(k)).collect()), (Some(x), None) | (None, Some(x)) => Some(x), _ => None },
            E::Op(Op::Or, a, b) => match (kinds(a), kinds(b)) { (Some(mut x), Some(y)) => { x.extend(y); Some(x) } _ => None },
            _ => None,
        }
    }
    let mut all = vec![];
    for s in &d.observe { match s { S::If(c, _) => { all.extend(kinds(c)?); } _ => return None } }
    all.sort_unstable(); all.dedup();
    Some(all)
}

/// Habits S3 (cheap telling): the (kind, act) pairs a description's observe can use, read as
/// `watched_kinds` reads kinds (`NONE` act: any act of that kind); `None`: any record.
pub fn watched_acts(d: &Desc) -> Option<Vec<(i32, i32)>> {
    fn leaves<'a>(e: &'a E, out: &mut Vec<&'a E>) { if let E::Op(Op::And, a, b) = e { leaves(a, out); leaves(b, out); } else { out.push(e); } }
    let is = |x: &E, f: F| -> Option<i32> { if let E::Op(Op::Eq, a, b) = x { match (&**a, &**b) { (E::F(g), E::C(k)) | (E::C(k), E::F(g)) if *g == f => return Some(*k), _ => {} } } None };
    let mut all = vec![];
    for st in &d.observe {
        let S::If(c, _) = st else { return None };
        let mut ls = vec![]; leaves(c, &mut ls);
        let k = ls.iter().find_map(|l| is(l, F::Kind))?;
        let a = ls.iter().find_map(|l| is(l, F::Act)).unwrap_or(NONE);
        all.push((k, a));
    }
    all.sort_unstable(); all.dedup();
    Some(all)
}

/// How far the mind's ceiling for a think is cut by stress, as a threshold is: `x` kept at
/// `1000 − stress × cut / 1000` per mille.
fn cut_by_stress(x: i32, stress: i32, cut: i32) -> i32 { (x as i64 * (1000 - stress.clamp(0, 1000) as i64 * cut.clamp(0, 1000) as i64 / 1000) / 1000) as i32 }

impl Person {
    /// Found this mind with S1's hand-written habits: each a node, linked from what it listens to.
    pub fn hb_install(&mut self) {
        let only = self.s5.as_ref().map_or(0, |s| s.cfg.big_only);
        let out = self.s5.as_ref().is_some_and(|s| s.cfg.big_out);
        let quiet = self.s5.as_ref().map_or(0, |s| s.cfg.big_quiet);
        let cfg = self.s5.as_ref().expect("habits live in a stage-5 person").cfg;
        if cfg.listen {
            // Habits S3 (12.7, 12.9): S1's habits in felt units, listening; or none (grown only).
            let np = self.pnode.len();
            self.s5.as_mut().unwrap().big = Some(Box::new(BigHabits { habits: vec![], bounds: vec![], push_bound: vec![], at_bound: vec![], node: vec![], from: vec![], ins: vec![], last_fire: vec![], pending: vec![], fired_now: vec![],
                seen_told: vec![(i32::MIN, 0); np], body: (-1, -1), path: vec![], stats: vec![], out: false, watch: vec![], quiet, listen: true, pace: crate::habits::lang::felt::PACE_ONE, cheap: cfg.cheap_tell, acts: vec![],
                rh: cfg.rhythms, rbody: [-1; 3], here_since: (NONE, 0), origin: vec![], stand: cfg.stand_in, saved_cut: None, stored: cfg.stored, access: vec![], pushed_now: false }));
            if !cfg.hand_off { for (k, src) in kit::S1F.iter().enumerate() { if only == 0 || only & (1 << k) != 0 { self.hb_add(kit::load(src), None, START, Origin::default()); } } }
            return;
        }
        let descs: Vec<Desc> = kit::S1.iter().enumerate().filter(|(k, _)| only == 0 || only & (1 << k) != 0).map(|(_, s)| kit::load(s)).collect();
        let env: Vec<&Desc> = descs.iter().collect();
        let bounds: Vec<Bound> = descs.iter().map(|d| cost::bound(d, &env)).collect();
        let push_bound = descs.iter().map(|d| d.node.as_ref().map_or(vec![], |n| n.push.iter().map(|p| cost::view_bound(d, &p.view, &env)).collect())).collect();
        let at_bound = descs.iter().map(|d| d.node.as_ref().and_then(|n| n.expect.as_ref()).map_or(0, |x| cost::view_bound(d, &x.at, &env))).collect();
        let watch = descs.iter().map(watched_kinds).collect();
        let node: Vec<u32> = descs.iter().map(|d| self.m.store.add_node(&format!("habit: {}", d.name), 0, 0, None, self.m.who)).collect();
        let (mut from, mut ins) = (vec![], vec![]);
        for (h, d) in descs.iter().enumerate() {
            let (mut f, mut iv) = (vec![], vec![]);
            if let Some(n) = &d.node {
                for i in &n.inputs { match i { In::Concept(c) => { let id = self.m.store.id(c); iv.push(id); f.push(id); } In::Someone => { iv.push(u32::MAX); f.push(self.ids.person); } In::Here => iv.push(u32::MAX) } }
            }
            for (k, e) in descs.iter().enumerate() { if k != h && e.uses.contains(&d.name) { f.push(node[k]); } }
            let mut seen = vec![];
            f.retain(|x| { let new = !seen.contains(x); seen.push(*x); new });
            for &u in &f { let (a, b) = if out { (node[h], u) } else { (u, node[h]) }; self.m.store.add_link(a, b, lt::ASSOC, START, 0); }
            from.push(f); ins.push(iv);
        }
        let n = descs.len();
        let np = self.pnode.len();
        let s5 = self.s5.as_mut().expect("habits S1 live in a stage-5 person");
        s5.big = Some(Box::new(BigHabits { habits: descs.into_iter().map(|d| Habit::new(Arc::new(d))).collect(), bounds, push_bound, at_bound, node, from, ins,
            last_fire: vec![u32::MAX; n], pending: vec![None; n], fired_now: vec![], seen_told: vec![(i32::MIN, 0); np], body: (-1, -1), path: vec![], stats: vec![HStat::default(); n], out, watch, quiet,
            listen: false, pace: crate::habits::lang::felt::PACE_ONE, cheap: false, acts: vec![None; n], rh: false, rbody: [-1; 3], here_since: (NONE, 0), origin: vec![Origin::default(); n], stand: false, saved_cut: None, stored: false, access: vec![], pushed_now: false }));
    }

    /// Habits S3 (listening): add a habit to this mind, as a node of its own. With a target place
    /// (a grown habit's, from its chains), its first strength link runs to that place's node at
    /// `start`; otherwise links are made as it pushes. Bounds are worked out against all its habits.
    pub fn hb_add(&mut self, d: Desc, target: Option<i32>, start: i32, origin: Origin) -> usize {
        let node = self.m.store.add_node(&format!("habit: {}", d.name), 0, 0, None, self.m.who);
        // (12.20; review D, M4) a stored habit's links out don't fade at night, at the source.
        if self.s5.as_ref().is_some_and(|x| x.cfg.stored) { if let Err(k) = self.m.stored_nodes.binary_search(&node) { self.m.stored_nodes.insert(k, node); } }
        let iv: Vec<u32> = d.node.as_ref().map_or(vec![], |n| n.inputs.iter().map(|i| match i { In::Concept(c) => self.m.store.id(c), _ => u32::MAX }).collect());
        let mut from = vec![];
        if let Some(pn) = target.and_then(|t| usize::try_from(t).ok()).and_then(|t| self.m.place_nodes.get(t).copied()) { self.m.store.add_link(node, pn, lt::ASSOC, start, 0); from.push(pn); }
        let b = self.s5.as_mut().unwrap().big.as_mut().unwrap();
        b.habits.push(Habit::new(Arc::new(d)));
        let descs: Vec<Desc> = b.habits.iter().map(|x| (*x.desc).clone()).collect();
        let env: Vec<&Desc> = descs.iter().collect();
        b.bounds = descs.iter().map(|d| cost::bound(d, &env)).collect();
        b.push_bound = descs.iter().map(|d| d.node.as_ref().map_or(vec![], |n| n.push.iter().map(|p| cost::view_bound(d, &p.view, &env)).collect())).collect();
        b.at_bound = descs.iter().map(|d| d.node.as_ref().and_then(|n| n.expect.as_ref()).map_or(0, |x| cost::view_bound(d, &x.at, &env))).collect();
        let d = descs.last().unwrap();
        b.watch.push(watched_kinds(d)); b.acts.push(watched_acts(d));
        b.node.push(node); b.from.push(from); b.ins.push(iv);
        b.last_fire.push(u32::MAX); b.pending.push(None); b.stats.push(HStat::default()); b.origin.push(origin);
        if b.stored { b.access.push(ACCESS_START); }
        b.habits.len() - 1
    }
    /// Habits S3 (listening): the strength of habit `h`'s link out to a node: `START` if it has never
    /// pushed there, 0 if its link there has faded away (review L2: the first version gave `START`
    /// for a pruned link too, and never made it again, so a faded place was pushed at 300 forever).
    fn hb_strength_to(&self, h: usize, to: u32) -> i32 {
        let b = self.s5.as_ref().unwrap().big.as_ref().unwrap();
        match self.m.store.find(b.node[h], to, lt::ASSOC) { Some(k) => self.m.store.slow(k) as i32, None => if b.from[h].contains(&to) { RELEARN } else { START } }
    }

    /// Whether habit `h` is dormant: its node gone cold; stored (12.20), its access faded.
    pub fn hb_dormant(&self, h: usize) -> bool {
        let Some(b) = self.s5.as_ref().and_then(|s| s.big.as_ref()) else { return false };
        if b.stored { b.access[h] < ACCESS_DORMANT } else { self.m.is_cold(b.node[h]) }
    }
    /// 12.20: this habit's strength as its links stand, dormant or not (its strongest link out).
    pub fn hb_stored_strength(&self, h: usize) -> i32 {
        let Some(b) = self.s5.as_ref().and_then(|s| s.big.as_ref()) else { return 0 };
        b.from[h].iter().filter_map(|&u| self.m.store.find(b.node[h], u, lt::ASSOC)).map(|k| self.m.store.slow(k) as i32).max().unwrap_or(if b.from[h].is_empty() { START } else { 0 })
    }
    /// A habit's strength: its strongest link in (0 if dormant).
    pub fn hb_strength(&self, h: usize) -> i32 {
        let Some(b) = self.s5.as_ref().and_then(|s| s.big.as_ref()) else { return 0 };
        let n = b.node[h];
        if self.m.is_cold(n) { return 0; }
        // (Habits S3, listening: its strongest link out; a habit that has pushed nothing yet holds
        // its founding strength.)
        // (Review L2: a habit whose links have all gone has no strength; only one that has never
        // pushed holds its founding strength.)
        // (Review C, H1: a habit whose links have all gone may still try again, at `RELEARN`.)
        if b.listen { if b.from[h].is_empty() { return START; } return b.from[h].iter().filter_map(|&u| self.m.store.find(n, u, lt::ASSOC)).map(|k| self.m.store.slow(k) as i32).max().unwrap_or(RELEARN); }
        b.from[h].iter().filter_map(|&u| { let (x, y) = if b.out { (n, u) } else { (u, n) }; self.m.store.find(x, y, lt::ASSOC) }).map(|k| self.m.store.slow(k) as i32).max().unwrap_or(0)
    }
    fn hb_kept(&mut self, h: usize, place: i32) {
        let (n, from, out, listen) = { let b = self.s5.as_ref().unwrap().big.as_ref().unwrap(); (b.node[h], b.from[h].clone(), b.out, b.listen) };
        if self.m.is_cold(n) { return; }
        // Temperament sets how quickly a habit forms (12.5): a reactive mind, quicker.
        let rate = 150 + self.m.temperament.reactivity / 5;
        if listen {
            // (Habits S3, 12.7) the link out to the place it predicted grows.
            if let Some(pn) = usize::try_from(place).ok().and_then(|p| self.m.place_nodes.get(p).copied()) { if self.m.store.find(n, pn, lt::ASSOC).is_some() { strengthen(&mut self.m, n, pn, lt::ASSOC, rate, None); } }
            self.s5.as_mut().unwrap().big.as_mut().unwrap().stats[h].kept += 1;
            return;
        }
        for u in from { let (x, y) = if out { (n, u) } else { (u, n) }; if self.m.store.find(x, y, lt::ASSOC).is_some() { strengthen(&mut self.m, x, y, lt::ASSOC, rate, None); } }
        self.s5.as_mut().unwrap().big.as_mut().unwrap().stats[h].kept += 1;
    }
    fn hb_broken(&mut self, h: usize, place: i32) {
        let (n, from, out, listen, quiet) = { let b = self.s5.as_ref().unwrap().big.as_ref().unwrap(); (b.node[h], b.from[h].clone(), b.out, b.listen, b.quiet) };
        // (Habits S3, 12.7) the link out to the place it predicted weakens.
        let from = if listen { usize::try_from(place).ok().and_then(|p| self.m.place_nodes.get(p).copied()).into_iter().collect() } else { from };
        if !self.m.is_cold(n) {
            for u in from { let (x, y) = if out || listen { (n, u) } else { (u, n) }; if let Some(k) = self.m.store.find(x, y, lt::ASSOC) { let w = self.m.store.slow(k) as i32; self.m.store.set_slow(k, (w * BROKEN_KEEP / 1000) as i16); } }
        }
        let pn = usize::try_from(place).ok().and_then(|p| self.m.place_nodes.get(p).copied());
        let s5 = self.s5.as_mut().unwrap();
        // (Review M3: with links out, a shadow's surprise would reach the places through the habit
        // node; listening shadows give neither cue. S1's arms are as they were, for their pins.)
        if let Some(pn) = pn { if !(listen && quiet & 1 != 0) { s5.cues.push((pn, SURPRISE_CUE)); } }
        if !(listen && quiet & 2 != 0) { s5.cues.push((n, SURPRISE_CUE)); }
        s5.big.as_mut().unwrap().stats[h].broken += 1;
    }

    /// Before a think: fire the habits whose inputs are active. Their pushes go into `cues`.
    /// Returns, for a `someone` habit that fired, (who, what it pushed, its strength).
    pub fn hb_fire(&mut self, w: &World, cues: &mut Vec<(u32, i32)>) -> Option<(usize, Vec<(u32, i32)>, i32)> {
        if self.s5.as_ref().is_none_or(|s| s.big.is_none()) { return None; }
        let tick = w.tick;
        let t = self.sensed_tod(w) as i32;
        let day = self.m.nights as i32;
        let (bx, by) = (w.people[self.i].x, w.people[self.i].y);
        let here = self.m.place_index_at(bx, by).map(|x| x as i32);
        let geo: Vec<(i32, i32)> = (0..self.m.place_nodes.len()).map(|pi| if self.m.place_learnt(pi) { self.m.place_xy(pi) } else { (-999, -999) }).collect();
        let insight: Vec<u32> = self.m.last.percepts.iter().filter(|p| self.m.last.now(p)).map(|p| p.node).collect();
        // Someone on my mind and out of sight (as stage 5's question picks them).
        let someone = (0..self.pnode.len()).filter(|&j| j != self.i && !insight.contains(&self.pnode[j])).filter(|&j| self.m.last.ws.contains(&self.pnode[j]) || self.m.act(self.pnode[j]) >= crate::mind::OPTION_AT)
            .max_by_key(|&j| (self.m.act(self.pnode[j]), std::cmp::Reverse(j)));
        let (stress, cut) = (self.m.mods.stress, self.m.temperament.stress_cut());
        let ceiling = cost::ceiling(&Ceilings::default(), Brain::Slow, stress, cut);
        let n = self.s5.as_ref().unwrap().big.as_ref().unwrap().habits.len();
        self.s5.as_mut().unwrap().big.as_mut().unwrap().pushed_now = false;
        let mut out = None;
        let mut fuel = 0u64;
        let pace = self.s5.as_ref().unwrap().big.as_ref().unwrap().pace;
        // (Habits S3, stand-in) the most confident firing that pushed something.
        let mut conf = 0i32;
        let mut conf_h = usize::MAX;
        for h in 0..n {
            let (spec, node, ins) = { let b = self.s5.as_ref().unwrap().big.as_ref().unwrap(); (b.habits[h].desc.node.clone(), b.node[h], b.ins[h].clone()) };
            let Some(spec) = spec else { continue };
            if spec.inputs.is_empty() { continue; }
            let vals: Vec<i32> = spec.inputs.iter().zip(&ins).map(|(i, &c)| match i {
                In::Concept(_) => self.m.act(c).clamp(0, 1000),
                In::Someone => someone.map_or(0, |j| self.m.act(self.pnode[j]).clamp(0, 1000)),
                In::Here => if here.is_some() { 1000 } else { 0 },
            }).collect();
            let mut f = if spec.all { vals.iter().copied().min().unwrap_or(0) } else { vals.iter().copied().max().unwrap_or(0) };
            let stored = self.s5.as_ref().unwrap().big.as_ref().unwrap().stored;
            let mut woke = false;
            if stored {
                // (12.20) how the habit reads its inputs is weighted by its access; a dormant one
                // wakes, links as they were, when its inputs fire it strongly.
                let last = self.s5.as_ref().unwrap().big.as_ref().unwrap().last_fire[h];
                if last != u32::MAX && tick < last + FIRE_GAP { continue; }
                // (Access scales the firing, and so the habit's pushes and its own cue too.)
                let acc = self.s5.as_ref().unwrap().big.as_ref().unwrap().access[h];
                let acc = if acc < ACCESS_DORMANT { if f < REVIVE_AT { continue; } woke = true; ACCESS_WAKE } else { acc };
                f = (f as i64 * acc as i64 / 1000) as i32;
                if f < FIRE_FLOOR { continue; }
                // (Review D, M4: it wakes only if it then fires: set below, once it has.)
            }
            if f < FIRE_FLOOR { continue; }
            let last = self.s5.as_ref().unwrap().big.as_ref().unwrap().last_fire[h];
            if last != u32::MAX && tick < last + FIRE_GAP { continue; }
            if !stored && self.m.is_cold(node) {
                if f < REVIVE_AT { continue; }
                self.m.revive(node);
                self.s5.as_mut().unwrap().big.as_mut().unwrap().stats[h].revived += 1;
                woke = true;
            }
            let s = self.hb_strength(h);
            if s <= 0 { continue; }
            let who = if spec.inputs.contains(&In::Someone) { someone.map_or(NONE, |j| j as i32) } else { NONE };
            let q = rec_of(&[(F::Who, who), (F::Place, here.unwrap_or(NONE)), (F::Tick, tick as i32), (F::Day, day), (F::Tod, t)]);
            let b = self.s5.as_mut().unwrap().big.as_mut().unwrap();
            if b.bounds[h].ask > ceiling { b.stats[h].refused += 1; continue; }
            b.last_fire[h] = tick;
            if woke && b.stored { b.access[h] = ACCESS_WAKE; b.stats[h].revived += 1; b.stats[h].woke_at = Some(tick); b.stats[h].woke_strength += s.max(0) as u64; }
            let fuel0 = b.stats[h].ask_fuel;
            b.stats[h].fired += 1; b.stats[h].fire_sum += f as u64;
            if b.stored { b.access[h] += (1000 - b.access[h]) * ACCESS_USE / 1000; }
            let d = b.habits[h].desc.clone();
            let mut mine: Vec<(u32, i32)> = vec![];
            let mut top: Option<i32> = None;
            // (Pushes are worked out before the strength scales them: with links out, the strength
            // is the link to the place pushed first.)
            let mut raw: Vec<(u32, i64)> = vec![];
            for (k, p) in spec.push.iter().enumerate() {
                let a = if p.view.is_empty() { &d.ask } else { &d.views.iter().find(|v| v.0 == p.view).unwrap().1 };
                let (r, used) = b.habits[h].query_paced(&p.view, &q, b.push_bound[h][k], &b.habits, &geo, pace);
                b.stats[h].asks += 1; b.stats[h].ask_fuel += used as u64;
                let ans = r.unwrap_or_default();
                if k == 0 { top = ans.first().map(|x| x.0); }
                let ty = d.ty_answer(a);
                let tops = ans.first().map_or(1, |x| x.1.max(1)) as i64;
                for (v, sc) in ans {
                    let nn = match ty { Ty::Place => usize::try_from(v).ok().filter(|&p| geo.get(p).is_some_and(|g| g.0 > -900)).map(|p| self.m.place_nodes[p]), Ty::Entity => usize::try_from(v).ok().and_then(|j| self.pnode.get(j).copied()).filter(|&x| x != u32::MAX), _ => None };
                    if let Some(nn) = nn { raw.push((nn, p.gain as i64 * sc.max(0) as i64 / tops * f as i64 / 1000)); }
                }
            }
            let listen = b.listen;
            let top_node = top.and_then(|t| usize::try_from(t).ok()).filter(|&t| geo.get(t).is_some_and(|g| g.0 > -900)).map(|t| self.m.place_nodes[t]);
            let s = match (listen, top_node) { (true, Some(tn)) => self.hb_strength_to(h, tn), _ => s };
            let b = self.s5.as_mut().unwrap().big.as_mut().unwrap();
            for (nn, r) in raw { mine.push((nn, (r * s as i64 / 1000) as i32)); }
            if let (true, Some(tn)) = (listen, top_node) {
                // (12.7) the habit's real link runs out to what it pushes: made on the first push.
                if !b.from[h].contains(&tn) { b.from[h].push(tn); self.m.store.add_link(node, tn, lt::ASSOC, START, 0); }
                // (Review C, H1) a link that faded away is remade weak, to relearn. (Stored, 12.20:
                // links out never fade from disuse, so this is off.)
                else if !b.stored && self.m.store.find(node, tn, lt::ASSOC).is_none() { self.m.store.add_link(node, tn, lt::ASSOC, RELEARN, 0); b.stats[h].relearned += 1; }
            }
            if woke && top.is_some() { b.stats[h].woke_pushed += 1; }
            let b = self.s5.as_mut().unwrap().big.as_mut().unwrap();
            if top.is_some() && s > conf { conf = s; conf_h = h; }
            let mut pend = None;
            if let (Some(x), Some(tp)) = (&spec.expect, top) {
                let place = if x.at.is_empty() { Some(tp) } else {
                    let (r, used) = b.habits[h].query_paced(&x.at, &q, b.at_bound[h], &b.habits, &geo, pace);
                    b.stats[h].asks += 1; b.stats[h].ask_fuel += used as u64;
                    r.ok().and_then(|a| a.first().map(|y| y.0))
                };
                if let Some(pl) = place { pend = Some(Pending { place: pl, who, until: tick + x.ticks() as u32, arrived: false }); }
            }
            if let Some(tp) = top { b.stats[h].pushed += 1; if here != Some(tp) { b.stats[h].pushed_away += 1; } b.fired_now.push((h as u8, tp)); if b.stats[h].woke_at.is_some_and(|t| tick <= t + WAKE_WINDOW) { b.stats[h].after_wake_pushed += 1; if here != Some(tp) { b.stats[h].after_wake_pushed_away += 1; } } }
            let mut settle = None;
            if let Some(p) = pend {
                // A firing for the same place while its prediction is open keeps it open; another
                // place replaces it. The old one was never tested unless the body got there; if it
                // did, it is settled now: broken (review finding 8; its record would have kept it).
                match b.pending[h] {
                    Some(o) if o.place == p.place && o.who == p.who && tick <= o.until => {}
                    Some(o) => { if o.arrived { settle = Some(o.place); } else { b.stats[h].lapsed += 1; } b.pending[h] = Some(p); }
                    None => b.pending[h] = Some(p),
                }
            }
            let quiet = b.quiet;
            fuel += b.stats[h].ask_fuel - fuel0;
            if quiet & 1 == 0 { cues.extend_from_slice(&mine); if !mine.is_empty() { self.s5.as_mut().unwrap().big.as_mut().unwrap().pushed_now = true; } }
            if quiet & 2 == 0 { cues.push((node, (f as i64 * s as i64 / 1000) as i32)); }
            if who != NONE && !mine.is_empty() && quiet & 1 == 0 { out = Some((who as usize, mine, s)); }
            if let Some(pl) = settle { self.hb_broken(h, pl); }
        }
        // (Review finding 4) habit work is charged to the think's budget.
        self.m.charged += fuel as i64;
        // Habits S3 (stand-in): a confident habit stands in for part of this think.
        let b = self.s5.as_mut().unwrap().big.as_mut().unwrap();
        if b.stand && conf >= STAND_AT && conf_h != usize::MAX && b.quiet & 1 == 0 {
            let cut = (((conf - STAND_AT) as i64 * 950 / (1000 - STAND_AT) as i64) as i32).min(STAND_MAX);
            b.saved_cut = Some(self.m.depth_cut);
            b.stats[conf_h].stood += 1; b.stats[conf_h].stood_cut += cut as u64;
            self.m.depth_cut = self.m.depth_cut.max(cut);
        }
        out
    }

    /// Tell every habit a record (stamped), and check open predictions against it.
    fn hb_tell(&mut self, mut r: Rec, tick: u32, day: i32, tod: i32) {
        r[F::Tick as usize] = tick as i32; r[F::Day as usize] = day; r[F::Tod as usize] = tod;
        let mut kept = vec![];
        {
            let b = self.s5.as_mut().unwrap().big.as_mut().unwrap();
            let mut fuel = 0i64;
            for h in 0..b.habits.len() {
                let routed = if b.cheap { b.acts[h].as_ref().is_none_or(|v| v.iter().any(|&(k, a)| k == r[F::Kind as usize] && (a == NONE || a == r[F::Act as usize]))) } else { b.watch[h].as_ref().is_none_or(|k| k.contains(&r[F::Kind as usize])) };
                if routed {
                    let lim = b.bounds[h].observe.max(TELL_FUEL);
                    let used = b.habits[h].observe(&r, lim).unwrap_or(lim);
                    b.stats[h].observe_fuel += used as u64; b.stats[h].told += 1;
                    fuel += used;
                }
                let Some(p) = b.pending[h] else { continue };
                let Some(x) = b.habits[h].desc.node.as_ref().and_then(|n| n.expect.clone()) else { continue };
                if r[F::Kind as usize] == x.kind && (x.act == NONE || r[F::Act as usize] == x.act) && r[F::Place as usize] == p.place && (p.who == NONE || r[F::Who as usize] == p.who) && tick <= p.until {
                    b.pending[h] = None;
                    kept.push((h, p.place));
                }
            }
            self.m.charged += fuel;
        }
        for (h, pl) in kept { self.hb_kept(h, pl); }
    }

    /// After a think: whether the mind followed what was pushed, what the senses and body tell the
    /// habits, and open predictions (arrived, or past their window).
    pub fn hb_after(&mut self, w: &World, body: &crate::mind::Body) {
        if self.s5.as_ref().is_none_or(|s| s.big.is_none()) { return; }
        // (Habits S3, stand-in) the think is over: its depth is as it was.
        if let Some(c) = self.s5.as_mut().unwrap().big.as_mut().unwrap().saved_cut.take() { self.m.depth_cut = c; }
        let tick = w.tick;
        let tod = self.sensed_tod(w) as i32;
        let day = self.m.nights as i32;
        let (bx, by) = (w.people[self.i].x, w.people[self.i].y);
        let here = self.m.place_index_at(bx, by).map(|x| x as i32);
        // Followed: the action chosen goes to the place pushed (or stays, eats or sleeps there).
        let target = match self.m.last.action { Some(Action::WalkTo { x, y }) => self.m.place_index_at(x, y).map(|p| p as i32), Some(Action::Stay | Action::Eat { .. } | Action::Sleep) => here, _ => None };
        {
            let b = self.s5.as_mut().unwrap().big.as_mut().unwrap();
            for (h, p) in std::mem::take(&mut b.fired_now) {
                let x = &mut b.stats[h as usize];
                if target == Some(p) { x.followed += 1; if here != Some(p) { x.followed_away += 1; } if x.woke_at.is_some_and(|t| tick <= t + WAKE_WINDOW) { x.after_wake_followed += 1; if here != Some(p) { x.after_wake_followed_away += 1; } } } else { x.overridden += 1; }
            }
        }
        // What the senses say: people in sight now.
        let seen: Vec<(usize, i32)> = self.m.last.percepts.iter().filter(|p| self.m.last.now(p)).filter_map(|p| (0..self.pnode.len()).find(|&j| j != self.i && self.pnode[j] == p.node).map(|j| (j, p.place.map_or(NONE, |x| x as i32)))).collect();
        for (j, pl) in seen {
            let b = self.s5.as_mut().unwrap().big.as_mut().unwrap();
            if b.seen_told[j].0 == pl && (b.cheap || tick < b.seen_told[j].1 + RETELL) { continue; }
            b.seen_told[j] = (pl, tick);
            self.hb_tell(rec_of(&[(F::Kind, kind::SEEN), (F::Who, j as i32), (F::Place, pl)]), tick, day, tod);
        }
        // What the body says: a meal or a drink (read from the body's own sense; review finding 9).
        let (hunger, thirst) = (body.hunger2, body.hunger);
        let (h0, t0) = self.s5.as_ref().unwrap().big.as_ref().unwrap().body;
        let pl = here.unwrap_or(NONE);
        if h0 >= 0 && h0 - hunger >= FELT_DROP { self.hb_tell(rec_of(&[(F::Kind, kind::DID), (F::Act, act::EAT), (F::Place, pl)]), tick, day, tod); }
        // (Stage D, 12.19) a napper's sleep in the day is told where and when it happens.
        if self.day_sleep_counts() && !super::chains::warmth_is_the_place(tod as usize) && matches!(self.m.last.action, Some(Action::Sleep)) {
            self.hb_tell(rec_of(&[(F::Kind, kind::DID), (F::Act, act::SLEEP), (F::Place, pl)]), tick, day, tod);
        }
        if t0 >= 0 && t0 - thirst >= FELT_DROP {
            self.hb_tell(rec_of(&[(F::Kind, kind::DID), (F::Act, act::DRINK), (F::Place, pl)]), tick, day, tod);
            // The way here: each step walked since the last drink, towards this water.
            if pl != NONE {
                let path = std::mem::take(&mut self.s5.as_mut().unwrap().big.as_mut().unwrap().path);
                for k in 1..path.len() { if path[k - 1] != path[k] { self.hb_tell(rec_of(&[(F::Kind, kind::MOVED), (F::Place, path[k - 1]), (F::Next, path[k]), (F::Goal, pl)]), tick, day, tod); } }
            }
        }
        // Habits S3 (rhythms on): warming up, finding company and getting clean, felt as drops.
        if self.s5.as_ref().unwrap().big.as_ref().unwrap().rh {
            let lv = body.rh;
            let (r0, hs) = { let b = self.s5.as_ref().unwrap().big.as_ref().unwrap(); (b.rbody, b.here_since) };
            let hs = if hs.0 == pl { hs } else { (pl, tick) };
            self.s5.as_mut().unwrap().big.as_mut().unwrap().here_since = hs;
            // (Relief counts for this place only soon after getting here: temporal contiguity.)
            let free = self.s5.as_ref().unwrap().cfg.credit_free;
            let soon = pl != NONE && (free || tick <= hs.1 + super::chains::CONTIG);
            let dark = free || super::chains::warmth_is_the_place(tod as usize);
            // (Stage E, 12.22) someone coming to me is found company, an ordinary outcome.
            let welcomed = self.welcomed();
            for (k, a) in [act::WARM, act::MEET, act::WASH].into_iter().enumerate() { if (k == 1 && welcomed && pl != NONE) || soon && (k != 0 || dark) && r0[k] >= 0 && r0[k] - lv[k] >= RH_FELT { self.hb_tell(rec_of(&[(F::Kind, kind::DID), (F::Act, a), (F::Place, pl)]), tick, day, tod); } }
            self.s5.as_mut().unwrap().big.as_mut().unwrap().rbody = lv;
        }
        let b = self.s5.as_mut().unwrap().big.as_mut().unwrap();
        b.body = (hunger, thirst);
        if let Some(p) = here { if b.path.last() != Some(&p) { b.path.push(p); if b.path.len() > PATH_MAX { b.path.remove(0); } } }
        // Open predictions: arrived, or out of time.
        let mut broken = vec![];
        for h in 0..b.pending.len() {
            let Some(mut p) = b.pending[h] else { continue };
            if here == Some(p.place) { p.arrived = true; }
            if tick > p.until {
                b.pending[h] = None;
                if p.arrived { broken.push((h, p.place)); } else { b.stats[h].lapsed += 1; }
            } else { b.pending[h] = Some(p); }
        }
        for (h, pl) in broken { self.hb_broken(h, pl); }
    }

    /// A night: sleep where I lie is told; what is still open is settled; each habit's forget.
    pub fn hb_night(&mut self, x: i32, y: i32, tick: u32) {
        if self.s5.as_ref().is_none_or(|s| s.big.is_none()) { return; }
        let day = self.m.nights as i32;
        let pl = self.m.place_index_at(x, y).map_or(NONE, |p| p as i32);
        self.hb_tell(rec_of(&[(F::Kind, kind::DID), (F::Act, act::SLEEP), (F::Place, pl)]), tick, day, super::api::NIGHT_TOD as i32);
        let mut broken = vec![];
        {
            let b = self.s5.as_mut().unwrap().big.as_mut().unwrap();
            for h in 0..b.pending.len() {
                if let Some(p) = b.pending[h].take() { if p.arrived || pl == p.place { broken.push((h, p.place)); } else { b.stats[h].lapsed += 1; } }
                let lim = b.bounds[h].forget.max(TELL_FUEL);
                let used = b.habits[h].forget(tick as i32, lim).unwrap_or(lim);
                b.stats[h].forget_fuel += used as u64;
                self.m.charged += used;
            }
            b.fired_now.clear();
            b.path.clear();
            b.body = (-1, -1);
            if b.rh { b.rbody = [-1; 3]; }
            if let Some(c) = b.saved_cut.take() { self.m.depth_cut = c; }
            // (12.20) disuse fades access, not the habit's links.
            for a in b.access.iter_mut() { *a -= *a * ACCESS_FADE / 1000; }
        }
        // (Measure) habits going dormant with their links holding strength.
        let nights = self.m.nights;
        let n = self.s5.as_ref().unwrap().big.as_ref().unwrap().access.len();
        for h in 0..n {
            let b = self.s5.as_ref().unwrap().big.as_ref().unwrap();
            if b.access[h] < ACCESS_DORMANT && b.stats[h].first_dormant.is_none() && self.hb_stored_strength(h) > 0 { self.s5.as_mut().unwrap().big.as_mut().unwrap().stats[h].first_dormant = Some(nights); }
        }
        for (h, p) in broken { self.hb_broken(h, p); }
    }

    /// The question's threshold for a habit's answer, under this stress.
    pub fn hb_trust_at(&self) -> i32 { cut_by_stress(TRUST_AT, self.m.mods.stress, self.m.temperament.stress_cut()) }
}

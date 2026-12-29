//! Round 2, stage 5: what a person adds when it lives through the world API (`api`), with a sense
//! of time, a theory of mind (`tom`) and, optionally, habits of its own (`habits::belt`).
//!
//! - **Strict senses** (`S5Config::strict`): the reads of the world the audit in `api` lists as
//!   replaceable go through the senses instead.
//! - **Time of day**: each think, the light (`World::light`) cues the species' time-of-day node.
//! - **Entities** (`api::Entities`): every creature and person in sight now is noted on its node.
//! - **Theory of mind**: each other person's model is fed from the sightings, and its predictions
//!   are checked; a broken one is a surprise (`tom`).
//! - **"Where is X?"** (`S5Config::questions`): a mind that has someone on its mind who is not in
//!   sight wonders where they are, at most once every `Q_GAP` ticks. It answers either by
//!   **thinking it through** (imagining that person at this time of day, three thinks, and taking
//!   the places that come to mind) or, with habits on, from **a habit** its own habit-maker made
//!   for that question in sleep. The answer comes to mind (cues on those places, `Q_GAIN`), and
//!   what it does about it is the mind's own choice.
//! - **Habits** (`S5Config::habits`): one belt per person, with the village habit-maker (its log
//!   shrunk to 1,024 records). Sightings in sight now are told to it (on a change of place or
//!   every `RETELL` ticks), stamped with the mind's own day count and sensed time of day; each question
//!   thought through is logged with its cost; the maker runs each night. Reach comes from the
//!   mind's own stress and temperament (`Reach`, the slow brain: a question is asked in a think).

use super::api::{self, Entities, TOD_CUE, TOD_N};
use super::person::Person;
use super::talk::Say;
use super::tom;
use super::world::{Kind, Utterance, World, PLACE_RADIUS};
use crate::habits::belt::{Belt, HabitConfig, Reach};
use crate::habits::cost::Brain;
use crate::habits::lang::{kind, rec_of, F, NONE};
use crate::mind::key;
use crate::store::Store;
use std::hash::{Hash, Hasher};

/// A question is asked at most once in this many ticks.
pub const Q_GAP: u32 = 20;
/// An answer's best place comes to mind this strongly (the others in proportion): the habit
/// belt's own gain.
pub const Q_GAIN: i32 = 800;
/// A sighting of someone at the same place is told to the belt again after this many ticks: the
/// maker's own freshness gap (`(gap 15)` in its grammar), so every record it is told can count.
/// (Set before any comparison; with the toolkit's 10, a villager seen continuously was never
/// "fresh" and no habit was ever made.)
pub const RETELL: u32 = 15;
/// The ticks in a day (for the habit belt's fuel settings only; it is stamped with sensed time).
pub const DAY_LEN: u32 = 301;

/// The village habit-maker: the toolkit's default maker with its log shrunk from 4,096 records
/// to 1,024 (stage 5's "shrink the maker's log").
pub fn village_maker() -> String { crate::habits::kit::MAKER.replace("(ring 4096)", "(ring 1024)") }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct S5Config {
    /// Replaceable world reads go through the senses (`api`'s audit).
    pub strict: bool,
    /// Theory of mind: models of others, checked.
    pub tom: bool,
    /// Checks are evidence about the person (warmth), as episodes are.
    pub fluency: bool,
    /// "Where is X?" questions.
    pub questions: bool,
    /// A belt of habits and a habit-maker.
    pub habits: bool,
    /// The hunting arm: a hungry villager's idea of a hunt is always a hunt of its own (never
    /// proposed), against the default, where it is proposed when someone is with it.
    pub alone: bool,
    /// Round 3 (11.1): **a repeated telling grounds once.** A told place is grounded onto water
    /// this mind holds within the claim's own uncertainty (its tolerance plus a place's radius, as
    /// the check that confirms it uses), or onto the place an earlier telling of the same spot
    /// went to, instead of a new place each time (`Person::ground`). Off: round 2's rule.
    pub ground_once: bool,
    /// Round 3 (11.3 B, provisional): **the bounded fluency rule** (`Person::s5_check`): only a
    /// check that could have failed counts, its evidence saturates per pair, and at most
    /// `tom::FLU_DAY` checks a pair count a day. Off: round 2's rule (every check counts, in full).
    pub fluency_bound: bool,
    /// Habits S1 (decisions 12.1–12.5): the hand-written habits as big nodes of the mind
    /// (`bighabit`). Off: none.
    pub big_habits: bool,
    /// Habits S2: thought chains recorded and tallied each night (`chains`); it changes no choice.
    pub chains: bool,
    /// Habits S1 (an ablation): with `big_habits`, install only the habits whose bit is set (by
    /// their place in `kit::S1`; a helper comes with any habit that asks it). 0: all.
    pub big_only: u8,
    /// Habits S1 (a variant added after the first comparison, disclosed): a habit's strength
    /// links run out of the habit node to what it listens to, so a habit no longer draws spreading
    /// away from its inputs. Off: into the habit node.
    pub big_out: bool,
    /// Habits S1 (review findings 1 and 5, ablations): bit 1, the pushes are worked out but not
    /// given to the mind (a shadow, for a baseline of "followed"); bit 2, a firing habit's own node
    /// is not cued. Hashed only when non-zero.
    pub big_quiet: u8,
    /// Habits S3, stage A (12.8): the passive rhythms (cold after dark, social need, dirt, fruit on
    /// a cycle, warmth fading without contact), sensed as drive nodes (`rhythms`). Off: none.
    pub rhythms: bool,
    /// Habits S3, stage A (12.7, 12.9): **a habit listens.** Its inputs are read like gauges and
    /// draw nothing; its strength links run out of the habit node to the places it pushes; and the
    /// hand-written habits are in felt units (`kit::S1F`). Off: S1's wiring and units.
    pub listen: bool,
    /// Habits S3, stage B: habits grown in sleep from the mind's own chains (`grow`).
    pub grow: bool,
    /// Habits S3: cheap telling: a record goes only to habits that watch its kind and act, and a
    /// sighting only on a change of place.
    pub cheap_tell: bool,
    /// Habits S3: a strong habit stands in for part of a think (the think is cut shallower).
    pub stand_in: bool,
    /// Habits S3: with `big_habits`, no hand-written habits (only grown ones).
    pub hand_off: bool,
    /// Habits S3 (review H1, a control): with `grow`, the grower tallies choices under a random
    /// part of the day (`grow::Grow::null_key`). Off: the real one.
    pub grow_null: bool,
    /// Habits S3 (review M5, an ablation): with `rhythms`, the three drives have no founded links.
    pub rh_bare: bool,
    /// Lead note vpwn (`rhwants`, 0x0152): with `rh_bare`, cold and loneliness still have their
    /// founded wants (cold wants comfort, loneliness a person); dirt stays bare.
    pub rh_wants: bool,
    /// Habits stage C (12.10): no hand-written credit rules (relief soon after arriving; warmth only
    /// in the dark): superstitions may grow.
    pub credit_free: bool,
    /// Habits stage C (12.14): consequences others perceive: dirt is smelt and cools warmth; being
    /// at the evening fire together warms it; missing it is noticed (`rhythms::Cons`).
    pub consequences: bool,
    /// Habits stage D (12.16): every person's think ends once its choice has settled
    /// (`think::Params::settle`, set to `SETTLE_HOPS`).
    pub settle: bool,
    /// (Review D, H1) the second setting of `settle` (see `SETTLE2_HOPS`).
    pub settle2: bool,
    /// Habits stage D (12.20): habits are stored, not weakened (`bighabit`'s access weight).
    pub stored: bool,
    /// Habits stage D (12.17): feeling judged, only through what the mind already has (its models
    /// of others, their prediction errors, and what is said about it).
    pub judged: bool,
    /// Habits stage D (12.19): the hand-picked values are per-person seeds that drift.
    pub seeds: bool,
    /// Habits stage E (12.21–12.24): act without thinking when the choice is clear; being kept at
    /// a distance; body clocks; values drifting with the people around (`stagee`).
    pub clear: bool, pub distance: bool, pub clock: bool, pub mimic: bool,
    /// (Review E) the body clock's like-for-like arm (`clockall`), and social drift's fixed-target null (`mimicnull`).
    pub clock_all: bool, pub mimic_null: bool,
}
/// 12.16: the same clear leader for this many hops running ends a think (`settle`: the first
/// setting, 20% ahead; it stops nearly every think at hop 2, the earliest it allows).
pub const SETTLE_HOPS: u8 = 1;
/// (Review D, H1) the second setting (`settle2`): the same leader, 50% ahead, at three hop ends
/// running, checked from the first hop, in a think of up to `SETTLE2_MAX_HOPS` hops: room to
/// settle at hop 3 or as late as hop 8.
pub const SETTLE2_HOPS: u8 = 2;
pub const SETTLE2_MARGIN: i32 = 500;
pub const SETTLE2_MAX_HOPS: usize = 8;
/// 12.16: set a person's think to end once settled, by the setting on (`settle`, `settle2`).
pub fn apply_settle(p: &mut Person, cfg: &S5Config) {
    if cfg.settle2 { p.m.params.settle = SETTLE2_HOPS; p.m.params.settle_margin = SETTLE2_MARGIN; p.m.params.hops = SETTLE2_MAX_HOPS; }
    else if cfg.settle { p.m.params.settle = SETTLE_HOPS; }
}
impl Default for S5Config { fn default() -> Self { S5Config { strict: true, tom: true, fluency: true, questions: true, habits: false, alone: false, ground_once: false, fluency_bound: false, big_habits: false, chains: false, big_only: 0, big_out: false, big_quiet: 0,
    rhythms: false, listen: false, grow: false, cheap_tell: false, stand_in: false, hand_off: false, grow_null: false, rh_bare: false, rh_wants: false, credit_free: false, consequences: false, settle: false, settle2: false, stored: false, judged: false, seeds: false, clear: false, distance: false, clock: false, mimic: false, clock_all: false, mimic_null: false } } }
// Hashed field by field, as the derive did; round 3's settings only when on (with a tag each), so
// earlier pins stand.
impl Hash for S5Config {
    fn hash<H: Hasher>(&self, h: &mut H) {
        self.strict.hash(h); self.tom.hash(h); self.fluency.hash(h); self.questions.hash(h); self.habits.hash(h); self.alone.hash(h);
        for (on, tag) in [(self.ground_once, 0x31u8), (self.fluency_bound, 0x32), (self.big_habits, 0x33), (self.chains, 0x34)] { if on { tag.hash(h); } }
        if self.big_only != 0 { 0x35u8.hash(h); self.big_only.hash(h); }
        if self.big_out { 0x36u8.hash(h); }
        if self.big_quiet != 0 { 0x37u8.hash(h); self.big_quiet.hash(h); }
        for (on, tag) in [(self.rhythms, 0x38u8), (self.listen, 0x39), (self.grow, 0x3a), (self.cheap_tell, 0x3b), (self.stand_in, 0x3c), (self.hand_off, 0x3d), (self.grow_null, 0x3e), (self.rh_bare, 0x3f), (self.credit_free, 0x40), (self.consequences, 0x41)] { if on { tag.hash(h); } }
        if self.rh_wants { 0x0152u16.hash(h); }
        for (on, tag) in [(self.settle, 0x42u8), (self.stored, 0x43), (self.judged, 0x44), (self.seeds, 0x45), (self.settle2, 0x46), (self.clear, 0x47), (self.distance, 0x48), (self.clock, 0x49), (self.mimic, 0x4a), (self.clock_all, 0x4b), (self.mimic_null, 0x4c)] { if on { tag.hash(h); } }
    }
}

/// Measures (never read by the mind).
#[derive(Clone, Copy, Debug, Default)]
pub struct S5Stats {
    /// Questions asked; answered by a habit; thought through; refused a habit (out of reach).
    pub questions: u32, pub by_habit: u32, pub thought: u32, pub refused: u32,
    /// Link reads spent thinking questions through; fuel spent by habits (asks, tells, sleep).
    pub think_visits: u64, pub habit_fuel: u64, pub tell_fuel: u64, pub sleep_fuel: u64,
    /// Answers scored against where the person really was (measures only: the world is read here
    /// for scoring, never by the mind): top answer within a place's radius, by thinking / habit.
    pub right_think: u32, pub scored_think: u32, pub right_habit: u32, pub scored_habit: u32,
    /// Answers that came to mind (in the next think's workspace).
    pub came: u32,
    /// (Measures only) on questions a habit answered, what thinking it through would have
    /// answered, scored the same way: the same questions, so habits and thinking are paired.
    /// Computed read-only (`Mind::imagine` changes nothing); its cost is not counted anywhere.
    pub right_shadow: u32, pub scored_shadow: u32,
    /// (Measures only, review) the mind's own theory-of-mind model as an answer: where I last saw
    /// them (`Model::place`), scored the same way on every question, in both arms.
    pub right_last: u32, pub scored_last: u32,
}

#[derive(Clone, Debug)]
pub struct Stage5 {
    pub cfg: S5Config,
    pub tod: [u32; TOD_N],
    pub ents: Entities,
    pub models: super::tom::Models,
    pub belt: Option<Box<Belt>>,
    /// Per person: the place and tick of the last sighting told to the belt.
    pub told: Vec<(i32, u32)>,
    pub asked_at: Option<u32>,
    /// Cues for the next think (surprises, answers).
    pub cues: Vec<(u32, i32)>,
    /// The places the last answer cued (to see whether it came to mind).
    pub answer: Vec<u32>,
    /// Per person: have I wondered where they are? Only sightings of those go to the habit belt
    /// (what a mind attends to; it keeps the maker's shrunk log about the people it asks about).
    pub wondered: Vec<bool>,
    pub stats: S5Stats,
    /// (Review E, H3; a measure, not hashed) evidence I gave myself about each person, thousandths
    /// of an event: [the fire together (good), missed at the fire (bad), their smell (bad),
    /// predictions about them kept (good), broken (bad)].
    pub ev_about: Vec<[i64; 5]>,
    /// Round 3 (`S5Config::fluency_bound`): per person, the bounded fluency rule's bookkeeping
    /// (empty with the rule off).
    pub flu: Vec<tom::Flu>,
    /// (Measures only, not hashed) fluency checks: counted, not counted (could not fail), past
    /// the day's cap; and the evidence they gave (thousandths of an event).
    pub flu_stats: [u64; 4],
    /// Habits S1: the hand-written habits as nodes (`S5Config::big_habits`; hashed only when on).
    pub big: Option<Box<super::bighabit::BigHabits>>,
    /// Habits S2: the thought-chain record (`S5Config::chains`; hashed only when on).
    pub chains: Option<Box<super::chains::Chains>>,
    /// Habits S3 (12.8, rhythms on): per person, the floor warmth fades to without contact, and
    /// whether I saw them today. Empty with rhythms off.
    pub rh_floor: Vec<i32>,
    pub met_today: Vec<bool>,
    /// Habits stage C: what I noticed of others' dirt and presence at the fire (`consequences`).
    pub cons: Option<Box<super::rhythms::Cons>>,
    /// Habits stage D (12.17): who came to me today (`judged`).
    pub judged: Option<Box<super::judged::Judged>>,
    /// Habits stage D (12.19): this person's seeds (`seeds`; set by the village's builder).
    pub seeds: Option<Box<super::seeds::Seeds>>,
    /// Habits stage E (each only with its switch; set by the village's builder where seeded).
    pub clear: Option<Box<super::stagee::Clear>>, pub distance: Option<Box<super::stagee::Distance>>, pub clock: Option<Box<super::stagee::Clock>>, pub mimic: Option<Box<super::stagee::Mimic>>,
}
impl Hash for Stage5 {
    fn hash<H: Hasher>(&self, h: &mut H) {
        self.cfg.hash(h); self.tod.hash(h); self.ents.hash(h); h.write_u64(self.models.len() as u64); for m in self.models.iter() { m.hash(h); }
        if let Some(b) = &self.belt { h.write_u64(b.state_hash()); }
        self.told.hash(h); self.wondered.hash(h); self.asked_at.hash(h); self.cues.hash(h); self.answer.hash(h);
        if self.cfg.fluency_bound { self.flu.hash(h); }
        if let Some(b) = &self.big { b.hash(h); }
        if let Some(c) = &self.chains { c.hash(h); }
        if self.cfg.rhythms { self.rh_floor.hash(h); self.met_today.hash(h); }
        if let Some(c) = &self.cons { c.hash(h); }
        if let Some(j) = &self.judged { 0x4au8.hash(h); j.hash(h); }
        if let Some(x) = &self.seeds { 0x4bu8.hash(h); x.hash(h); }
        if let Some(x) = &self.clear { 0x4cu8.hash(h); x.hash(h); }
        if let Some(x) = &self.distance { 0x4du8.hash(h); x.hash(h); }
        if let Some(x) = &self.clock { 0x4eu8.hash(h); x.hash(h); }
        if let Some(x) = &self.mimic { 0x4fu8.hash(h); x.hash(h); }
    }
}
impl Stage5 {
    pub fn new(p: &Person, cfg: S5Config) -> Stage5 {
        let n = p.pnode.len();
        let belt = cfg.habits.then(|| Box::new(Belt::with_maker(HabitConfig { on: true, day_len: DAY_LEN, ..HabitConfig::default() }, &village_maker())));
        Stage5 { cfg, tod: p.ids.tod, ents: Entities::default(), models: super::tom::Models::new(n), belt, told: vec![(i32::MIN, 0); n], asked_at: None, cues: vec![], answer: vec![], wondered: vec![false; n], stats: S5Stats::default(), ev_about: vec![[0; 5]; n],
            flu: if cfg.fluency_bound { vec![tom::Flu::default(); n] } else { vec![] }, flu_stats: [0; 4], big: None, chains: cfg.chains.then(|| { let mut c = super::chains::Chains::new(); c.ext_on = cfg.rhythms || cfg.grow; if cfg.grow { c.grow = Some(Box::new(super::grow::Grow { null_key: cfg.grow_null.then_some(p.m.who), ..Default::default() })); } Box::new(c) }),
            rh_floor: if cfg.rhythms { p.rel.iter().map(|r| if r.base_w > 0 { r.base_w / 2 } else { r.base_w }).collect() } else { vec![] }, met_today: if cfg.rhythms { vec![false; n] } else { vec![] }, cons: cfg.consequences.then(|| Box::new(super::rhythms::Cons { smelt_today: vec![false; n], fire_tonight: vec![false; n], fire_evenings: vec![0; n], ..Default::default() })),
            judged: cfg.judged.then(|| Box::new(super::judged::Judged { seen: vec![false; n], came: vec![false; n], ..Default::default() })), seeds: None,
            clear: None, distance: cfg.distance.then(|| Box::new(super::stagee::Distance::default())), clock: None, mimic: cfg.mimic.then(|| Box::new(super::stagee::Mimic::default())) }
    }
    pub fn bytes(&self) -> usize { self.ents.bytes() + self.models.held().map(|(_, m)| m.bytes()).sum::<usize>() + self.belt.as_ref().map_or(0, |b| b.bytes()) + self.big.as_ref().map_or(0, |b| b.bytes()) + self.chains.as_ref().map_or(0, |c| c.bytes()) }
}

impl Person {
    pub fn s5(&self) -> Option<&Stage5> { self.s5.as_deref() }
    pub fn strict(&self) -> bool { self.s5.as_ref().is_some_and(|s| s.cfg.strict) }
    /// The time of day as this mind senses it (from the light).
    pub fn sensed_tod(&self, w: &World) -> usize { api::tod_of(w.light()) }
    /// Is it evening or night? Strict: sensed from the light; otherwise the world's dusk flag.
    pub fn evening(&self, w: &World) -> bool { if self.strict() { matches!(self.sensed_tod(w), api::EVENING | api::NIGHT_TOD) } else { w.dusk } }
    fn person_of_node(&self, n: u32) -> Option<usize> { (0..self.pnode.len()).find(|&j| j != self.i && self.pnode[j] == n) }
    fn day(&self) -> i32 { self.m.nights as i32 }

    /// A prediction about `j` checked on `ch`: kept or broken. `could_fail`: whether this check
    /// could have gone the other way (round 3's bounded rule counts only those).
    pub fn s5_check(&mut self, j: usize, ch: usize, kept: bool, could_fail: bool) {
        let day = self.m.nights + 1;
        let Some(s5) = self.s5.as_mut() else { return };
        if !s5.cfg.tom || j == self.i || j >= s5.models.len() { return; }
        s5.models[j].check(ch, kept);
        if !kept { s5.cues.push((self.pnode[j], tom::SURPRISE_CUE)); }
        if !s5.cfg.fluency { return; }
        let ev = if s5.cfg.fluency_bound {
            if !could_fail { s5.flu_stats[1] += 1; return; }
            let ev = s5.flu[j].take(kept, day);
            if ev == 0 { s5.flu_stats[2] += 1; return; }
            s5.flu_stats[0] += 1; s5.flu_stats[3] += ev as u64;
            ev
        } else { tom::EV_PREDICT };
        if let Some(e) = self.s5.as_mut().and_then(|x| x.ev_about.get_mut(j)) { e[if kept { 3 } else { 4 }] += ev as i64; }
        if kept { self.feel_evidence(j, 0, 0, ev, 0); } else { self.feel_evidence(j, 0, 0, 0, ev); }
    }

    /// (Review D, H2 and M1) a prediction about `j` checked on `ch`, as `s5_check`, but not fed to
    /// fluency: the model counts it and a broken one is a surprise (they come to mind); the
    /// feeling is not moved. For the judged checks (12.17), whose kept ones would otherwise warm
    /// every close pair every night.
    pub fn s5_surprise(&mut self, j: usize, ch: usize, kept: bool) {
        let Some(s5) = self.s5.as_mut() else { return };
        if !s5.cfg.tom || j == self.i || j >= s5.models.len() { return; }
        s5.models[j].check(ch, kept);
        if !kept { s5.cues.push((self.pnode[j], tom::SURPRISE_CUE)); }
    }

    /// Before a think: the time of day, pending cues, and a question if one is on the mind.
    pub fn s5_before(&mut self, w: &World, body: &crate::mind::Body, cues: &mut Vec<(u32, i32)>) {
        let tick = w.tick;
        // Habits S1: the habits whose inputs are active fire, pushing their answers (with them on).
        let big = self.hb_fire(w, cues);
        let t = self.sensed_tod(w);
        // Habits S3 (12.8): the body's rhythm levels, sensed as drives are (half the level, over 100).
        // (Review L1: read from the body's own sense, not the world.)
        if self.s5.as_ref().is_some_and(|s| s.cfg.rhythms) {
            for (node, lv) in [self.ids.cold, self.ids.lonely, self.ids.dirty].into_iter().zip(body.rh) { if node != u32::MAX && lv > 100 { cues.push((node, lv / 2)); } }
        }
        // Stage E (12.23): my body clock's sleep pressure.
        self.clock_cues(t, cues);
        let Some(s5) = self.s5.as_mut() else { return };
        if s5.tod[t] != u32::MAX { cues.push((s5.tod[t], TOD_CUE)); }
        cues.append(&mut s5.cues);
        // Did the last answer come to mind?
        if !s5.answer.is_empty() { if s5.answer.iter().any(|n| self.m.last.ws.contains(n)) { s5.stats.came += 1; } s5.answer.clear(); }
        if !s5.cfg.questions || s5.asked_at.is_some_and(|a| tick < a + Q_GAP) { return; }
        // Someone on my mind, not in sight: where are they?
        let insight: Vec<u32> = self.m.last.percepts.iter().filter(|p| self.m.last.now(p)).map(|p| p.node).collect();
        // (On the mind: in the workspace, or active past `OPTION_AT`, the level at which a node is
        // an option for a danger response.)
        let Some(j) = (0..self.pnode.len()).filter(|&j| j != self.i && !insight.contains(&self.pnode[j])).filter(|&j| self.m.last.ws.contains(&self.pnode[j]) || self.m.act(self.pnode[j]) >= crate::mind::OPTION_AT)
            .max_by_key(|&j| (self.m.act(self.pnode[j]), std::cmp::Reverse(j))) else { return };
        let day = self.day();
        let s5 = self.s5.as_mut().unwrap();
        s5.asked_at = Some(tick);
        s5.wondered[j] = true;
        s5.stats.questions += 1;
        let pn = self.pnode[j];
        let reach = Reach { brain: Brain::Slow, stress: self.m.mods.stress, cut: self.m.temperament.stress_cut() };
        let mut answer: Vec<(u32, i32)> = vec![];
        let mut by_habit = false;
        // Habits S1: a `someone` habit that fired for this person this think, and is strong enough
        // under this stress, answers instead (what it pushed is already in the cues).
        let trust_at = { let x = &*self; x.hb_trust_at() };
        let s5 = self.s5.as_mut().unwrap();
        let big_answer = big.filter(|x| x.0 == j && x.2 >= trust_at);
        if let Some((_, a, _)) = &big_answer {
            answer = a.clone(); by_habit = true;
            if let Some(b) = s5.big.as_mut() { if let Some(h) = b.habits.iter().position(|x| x.desc.node.as_ref().is_some_and(|n| n.inputs.contains(&crate::habits::lang::In::Someone))) { b.stats[h].answered += 1; } }
        } else if let Some(b) = s5.belt.as_mut() {
            b.clock = Some((day, t as i32));
            if let Some(bi) = b.bound(&[pn]) {
                match b.pick(bi, reach) {
                    Some(tool) => {
                        if let Some((ans, fuel)) = b.ask(tool, rec_of(&[(F::Who, j as i32)]), tick, reach) {
                            s5.stats.habit_fuel += fuel as u64;
                            let top = ans.first().map_or(1, |x| x.1.max(1)) as i64;
                            for (v, sc) in ans { if let Some(&n) = self.m.place_nodes.get(v.max(0) as usize).filter(|_| v >= 0) { answer.push((n, (Q_GAIN as i64 * sc.max(0) as i64 / top) as i32)); } }
                            by_habit = true;
                        }
                    }
                    None => s5.stats.refused += 1,
                }
            }
        }
        // Thinking it through: imagine them now, and take the places that come to mind.
        let think = |me: &Person| -> (Vec<(u32, i32)>, u32) {
            let mut cue = vec![(pn, 1000)];
            if me.ids.tod[t] != u32::MAX { cue.push((me.ids.tod[t], 600)); }
            let (_, act, visits) = me.m.imagine(&cue, &me.m.mods, 3);
            let mut ranked: Vec<(i32, usize)> = me.m.learnt_places().iter().map(|&(pi, _, _)| (act[me.m.place_nodes[pi] as usize], pi)).filter(|x| x.0 > 0).collect();
            ranked.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
            let top = ranked.first().map_or(1, |x| x.0.max(1)) as i64;
            (ranked.iter().take(3).map(|&(a, pi)| (me.m.place_nodes[pi], (Q_GAIN as i64 * a as i64 / top) as i32)).collect(), visits)
        };
        let truth = (w.people[j].x, w.people[j].y);
        let right_of = |me: &Person, ans: &[(u32, i32)]| ans.first().map(|&(n, _)| { let (x, y) = me.m.store.anchor(n).map(|a| a.xy()).unwrap_or((-999, -999)); crate::mind::d2(x, y, truth.0, truth.1) <= PLACE_RADIUS * PLACE_RADIUS });
        if by_habit {
            let (shadow, _) = think(self);
            let r = right_of(self, &shadow);
            let s5 = self.s5.as_mut().unwrap();
            if let Some(r) = r { s5.stats.scored_shadow += 1; s5.stats.right_shadow += r as u32; }
        }
        if !by_habit {
            let (a, visits) = think(self);
            answer = a;
            let s5 = self.s5.as_mut().unwrap();
            s5.stats.thought += 1; s5.stats.think_visits += visits as u64;
            if let Some(b) = s5.belt.as_mut() { b.thought(crate::habits::study::where_is(j as i32), &[pn], visits as i32, tick); }
        } else { self.s5.as_mut().unwrap().stats.by_habit += 1; }
        // Scored (measures only: where `j` really is).
        let right = right_of(self, &answer);
        let last = self.s5.as_ref().unwrap().models[j].place;
        if last >= 0 { if let Some(r) = right_of(self, &[(self.m.place_nodes[last as usize], 0)]) { let s5 = self.s5.as_mut().unwrap(); s5.stats.scored_last += 1; s5.stats.right_last += r as u32; } }
        let s5 = self.s5.as_mut().unwrap();
        if let Some(r) = right { if by_habit { s5.stats.scored_habit += 1; s5.stats.right_habit += r as u32; } else { s5.stats.scored_think += 1; s5.stats.right_think += r as u32; } }
        s5.answer = answer.iter().map(|x| x.0).collect();
        if big_answer.is_none() { cues.extend(answer); }
    }

    /// The kind of thing my map holds at a place: water, berries or the hut (−1 none).
    fn held_kind(&self, pi: usize) -> i16 {
        let ex = &self.m.expect[pi];
        [Kind::Water, Kind::Berry, Kind::Hut].iter().map(|k| (ex.get(key(k.k(), false)).copied().unwrap_or(0), k.k() as i16)).filter(|x| x.0 as i32 >= crate::mind::IGNORE_BELOW).max().map_or(-1, |x| x.1)
    }

    /// After a think: entities, the models of others and their checks, the belt's sightings.
    pub fn s5_after(&mut self, w: &World, body: &crate::mind::Body) {
        if self.s5.is_none() || w.people[self.i].asleep { return; }
        // Habits S1 and S2 (only when on).
        self.hb_after(w, body);
        self.chain_after(w, body);
        let tick = w.tick;
        let t = self.sensed_tod(w);
        let day = self.day();
        let stamp = day as u32 + 1;
        // (Round 3: when each person in sight now was last seen before this tick, for the bounded
        // fluency rule: someone in view on the tick before was never out of sight to be predicted.)
        let last_seen: Vec<(u32, u32)> = { let s5 = self.s5.as_ref().unwrap(); if s5.cfg.fluency_bound { s5.ents.list.iter().map(|e| (e.node, e.last)).collect() } else { vec![] } };
        { let m = &self.m; self.s5.as_mut().unwrap().ents.observe(m, tick); }
        let seen: Vec<(usize, i16, i32, i32)> = self.m.last.percepts.iter().filter(|p| self.m.last.now(p)).filter_map(|p| self.person_of_node(p.node).map(|j| (j, p.place.map_or(-1, |x| x as i16), p.x, p.y))).collect();
        { let s5 = self.s5.as_mut().unwrap(); if s5.cfg.rhythms { for &(j, ..) in &seen { if let Some(x) = s5.met_today.get_mut(j) { *x = true; } } } }
        let tom_on = self.s5.as_ref().unwrap().cfg.tom;
        let mut checks: Vec<(usize, usize, bool, bool)> = vec![];
        for &(j, pi, x, y) in &seen {
            let kind = if pi >= 0 { self.held_kind(pi as usize) } else { -1 };
            if tom_on {
                let s5 = self.s5.as_ref().unwrap();
                if s5.models[j].checked[t] != stamp {
                    let pn = self.pnode[j];
                    let fresh = last_seen.iter().find(|e| e.0 == pn).is_none_or(|e| e.1 + 1 < tick);
                    if let Some((pp, _)) = tom::predict_where(&s5.models, j, t) { checks.push((j, tom::CH_WHERE, pp == pi, fresh)); self.s5.as_mut().unwrap().models[j].checked[t] = stamp; }
                }
                if let Some(k) = self.s5.as_mut().unwrap().models[j].sighting(pi, t, kind, tick) { checks.push((j, tom::CH_NEXT, k, true)); }
            }
            let s5 = self.s5.as_mut().unwrap();
            if let Some(b) = s5.belt.as_mut().filter(|_| s5.wondered[j]) {
                let p = if pi >= 0 { pi as i32 } else { NONE };
                if s5.told[j].0 != p || tick >= s5.told[j].1 + RETELL {
                    s5.told[j] = (p, tick);
                    b.clock = Some((day, t as i32));
                    let f0 = b.stats.tell_fuel;
                    b.tell(rec_of(&[(F::Kind, kind::SEEN), (F::Who, j as i32), (F::Place, p), (F::X, x), (F::Y, y)]), tick);
                    s5.stats.tell_fuel += b.stats.tell_fuel - f0;
                }
            }
        }
        // Absence: I am at the place I expect someone at, now, and they are not in sight.
        if tom_on {
            let (bx, by) = (w.people[self.i].x, w.people[self.i].y);
            if let Some(here) = self.m.place_index_at(bx, by) {
                let (hx, hy) = self.place_xy(here);
                if crate::mind::d2(bx, by, hx, hy) <= (PLACE_RADIUS / 2) * (PLACE_RADIUS / 2) {
                    for j in 0..self.pnode.len() {
                        if j == self.i || seen.iter().any(|x| x.0 == j) { continue; }
                        let s5 = self.s5.as_ref().unwrap();
                        if s5.models[j].checked[t] == stamp || tom::total(&s5.models[j].sched[t]) < tom::MIN_VOTES { continue; }
                        if tom::confident(&s5.models[j].sched[t]) == Some(here as i16) { checks.push((j, tom::CH_WHERE, false, true)); self.s5.as_mut().unwrap().models[j].checked[t] = stamp; }
                    }
                }
            }
        }
        for (j, ch, k, f) in checks { self.s5_check(j, ch, k, f); }
    }

    /// Hearing, for the model of what others know and say. `grounded`: for a claim, whether it
    /// grounded in my map (Some(conflicting with my own belief?)), or failed (None).
    pub fn s5_heard(&mut self, u: &Utterance, grounded: Option<Option<bool>>) {
        // Stage D (12.17): someone I heard came to me (within earshot).
        // (Review D, H2: only speech addressed to me, not a shout.)
        if u.speaker != self.i && u.to == Some(self.i) && u.vol < super::sound::SHOUT && self.s5.as_ref().is_some_and(|s| s.cfg.tom && s.judged.is_some()) { self.judged_heard(u.speaker); }
        // Stage E (12.22): spoken to: they came to me.
        if u.speaker != self.i && u.to == Some(self.i) && u.vol < super::sound::SHOUT { if let Some(d) = self.s5.as_mut().and_then(|s| s.distance.as_mut()) { if u.speaker < d.came.len() { if !d.came[u.speaker] { d.welcomed = true; } d.came[u.speaker] = true; } } }
        let Some(s5) = self.s5.as_ref() else { return };
        if !s5.cfg.tom { return; }
        let a = u.speaker;
        if a == self.i || a >= s5.models.len() { return; }
        match &u.say {
            Say::AskWater | Say::AskOther(_) => {
                // I expect others to know what I know (false consensus), until I've heard them ask.
                let thing = match &u.say { Say::AskOther(wd) => *wd, _ => tom::WATER };
                let i_know = if thing == tom::WATER { !self.water_things().is_empty() } else { self.lex_place(thing).is_some() };
                let asked_before = s5.models[a].asked.contains(&thing);
                self.s5_check(a, tom::CH_KNOWS, !(i_know && !asked_before), true);
                let s5 = self.s5.as_mut().unwrap();
                if !asked_before && s5.models[a].asked.len() < 16 { s5.models[a].asked.push(thing); }
            }
            Say::Tell(_) | Say::Remind(_) | Say::Correct(_) => {
                match grounded { None => self.s5_check(a, tom::CH_SAYS, false, true), Some(Some(true)) => self.s5_check(a, tom::CH_SAYS, false, true), Some(Some(false)) => self.s5_check(a, tom::CH_SAYS, true, true), Some(None) => {} }
            }
            Say::Gossip { about, good } => {
                let j = *about as usize;
                // Stage D (12.17): talk about me, checked against what I expect them to say of me.
                if j == self.i && self.s5.as_ref().is_some_and(|s| s.judged.is_some() && s.cfg.judged) { self.judged_talk(a, *good); }
                if j < self.pnode.len() && j != self.i { let wm = self.warmth(j); if wm.abs() >= 200 { self.s5_check(a, tom::CH_SAYS, (wm > 0) == *good, true); } }
            }
            _ => {}
        }
    }

    /// A night: the models fade; the habit-maker runs.
    pub fn s5_night(&mut self, tick: u32) {
        let day = self.day();
        let Some(s5) = self.s5.as_mut() else { return };
        s5.models.night();
        s5.models.shrink();
        for f in s5.flu.iter_mut() { f.night(super::person::REP_KEEP); }
        if let Some(b) = s5.belt.as_mut() {
            b.clock = Some((day, api::NIGHT_TOD as i32));
            let f0 = b.stats.sleep_fuel;
            b.sleep(tick);
            s5.stats.sleep_fuel += b.stats.sleep_fuel - f0;
        }
    }
}

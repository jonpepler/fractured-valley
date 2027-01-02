//! One mind, for any species: a slow graph (either form, through [`Store`]), sparse fast weights,
//! a few modulators, predictions per place, an episode buffer, a consolidation backlog, and sleep.
//! Ported from the fox in `spikes/thought-graph` (`mind.rs`); nothing in here knows about foxes.
//! What a species is (its concepts, the kinds of thing it can tell apart, its founding graph) comes
//! from a [`Species`]; what it senses comes in a [`Sense`] each tick. Each tick:
//!
//! 1. **Sense and predict.** Each thing in sight is compared with what the mind expects at that
//!    place. A match is ignored (a faint touch of activation). A prediction error injects
//!    activation into the thing and its place, and raises arousal. An expected landmark that is
//!    missing is an error too (absence), and may bring loss and a puzzle to search on.
//! 2. **Inject** body states (hunger, fatigue, pain) and the current place (context).
//! 3. **Think:** bounded, modulated spreading (`think::think`), as deep as stress allows.
//! 4. **Feel:** mood moves slowly toward the workspace's valence; arousal follows danger on mind.
//! 5. **Learn by day:** fast weights between co-active workspace nodes (Hebbian, scaled by
//!    arousal), extinction on absence, expectations, volatility, episodes of salient moments.
//! 6. **Act** from the workspace: snap, flee, eat, search, nap, stay or walk to a place.
//! 7. **Consolidate in idle time:** a settled tick spends the think budget it didn't use on the
//!    backlog (episodes first, then the largest fast weights).
//!
//! Sleep pressure: the backlog (fast weight plus what unreplayed episodes would still write) *is*
//! fatigue. Sleep is the same consolidation with a far bigger budget.
//!
//! **Activation is swap-in state**: the mind keeps its [`Parked`] active list between ticks; the
//! dense arrays are borrowed from the thread for the length of one `step`.

use crate::graph::{lt, tag, Anchor, LinkKey};
use crate::rng::hash;
use crate::store::{Base, Expanded, Link, Runtime, Store};
use crate::think::{self, tie, Activation, Edge, Form, Hop, Mods, Params, Parked};
use std::hash::{Hash, Hasher};
use std::sync::Arc;

thread_local! {
    /// Stage 5 (measures only, when `think::TIME_THINK` is on): (ns, steps) of mind-steps on this
    /// thread, unsurprised [0] and surprised [1].
    pub static STEP_NS: std::cell::Cell<[(u64, u64); 2]> = const { std::cell::Cell::new([(0, 0); 2]) };
}

thread_local! {
    /// Set while a file written before the last think's report and `fade_now` were hashed (wild
    /// save version 4, village checkpoint version 1) is checked: hash minds as those builds did.
    static HASH_BEFORE_REPORT: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}
/// Run `f` with minds hashed as builds before 28 Dec hashed them (without `Mind::last` and
/// `Mind::fade_now`), so a file those builds wrote is checked against its own stored hash.
pub fn hashed_as_before_report<R>(f: impl FnOnce() -> R) -> R {
    struct Back(bool);
    impl Drop for Back { fn drop(&mut self) { HASH_BEFORE_REPORT.with(|c| c.set(self.0)); } }
    let _back = Back(HASH_BEFORE_REPORT.with(|c| c.replace(true)));
    f()
}

/// Stage 5, habituation: a fully familiar kind is expected this much anywhere; familiarity grows
/// by 1/`HABIT_RATE` of what is left each tick the kind is seen, and fades by 1/`HABIT_FADE` a tick.
pub const HABIT_MAX: i32 = 900;
pub const HABIT_RATE: i16 = 64;
pub const HABIT_FADE: i16 = 4096;

/// Stage 5: links touching a spent intent fade this per mille a night (half-life about 5 nights);
/// places unseen for `PRUNE_NIGHTS` nights may be retired (`Mind::prune_places`).
pub const SPENT_FADE: i64 = 120;
pub const PRUNE_NIGHTS: u32 = 10;

// ------------------------------------------------------------------- round 2: memory and time
/// 9.4: the share of plain fast weight consolidation keeps, per mille: `KEEP_PLAIN` (nothing) on a
/// day with no surprise, rising in proportion to the day's novelty to `KEEP_NOVEL` (1/3, stage 0's
/// larger share) on a day with `NOVEL_DAY` of summed prediction error (twenty full surprises).
/// Synaptic tagging and capture (U. Frey and R. Morris, *Nature* 385, 1997) and behavioural
/// tagging (novelty lets weak learning last: D. Moncada and H. Viola, *J. Neurosci.* 27, 2007):
/// plain strengthening that nothing new marked is downscaled away (synaptic homeostasis: G.
/// Tononi and C. Cirelli, 2006). Replayed episodes (salient moments) are kept in full, as before.
pub const KEEP_PLAIN: i64 = 0;
pub const KEEP_NOVEL: i64 = 333;
pub const NOVEL_DAY: i64 = 20_000;
/// 9.8: a learnt link at or below this slow weight (and with no fast trace) no longer carries a
/// thought: even from a sender at `INTENT_HOLD` it delivers less than `min_act` after a hop's decay
/// (500 × 21 / 1000 × 550 / 1000 < 6). A node whose every learnt connection is this weak is faded.
pub const FADED_AT: i16 = 21;
/// 9.5: a think made `dt` ticks after the last one integrates at most this many ticks.
pub const MAX_DT: u32 = 64;

/// Prediction errors below this are ignored.
pub const IGNORE_BELOW: i32 = 400;
/// A matched percept still gets this much activation: seen, not attended.
pub const SEEN_TOUCH: i32 = 40;
/// Context activation for the place the mind's body is at.
pub const PLACE_CONTEXT: i32 = 300;
/// Danger activation needed to flee (if a sensed source is on the mind).
pub const FLEE_AT: i32 = 300;
/// How much of the carried-over thought a full surprise wipes, per mille.
pub const INTERRUPT: i32 = 700;
/// A walk needs at least this score (activation × feeling / 1000).
pub const WALK_AT: i32 = 60;
/// A considered place that feels bad is pushed out of mind by this per mille.
pub const REJECT_DAMP: i32 = 500;
/// A new goal must beat the current one by this per mille.
pub const SWITCH_MARGIN: i32 = 250;
/// Habits stage E (12.21): a need cued this much more than at the last think thought through is a
/// change inside, and the mind thinks again.
pub const BODY_STEP: i32 = 50;

/// Work a waking tick can afford, in link visits.
pub const THINK_BUDGET: i64 = 600;
/// Work per tick of sleep.
pub const SLEEP_BUDGET: i64 = 8000;
/// A night's sleep, in ticks; it runs inside the `Night` tick.
pub const NIGHT_TICKS: u32 = 240;
/// `Config::night_fade`: the most days' worth of work one `night` does; time past it is let go.
pub const NIGHT_FADE_MAX: u32 = 7;
/// Replaying an episode re-runs it through the graph: this many hops over its nodes' links.
pub const REPLAY_HOPS: i64 = 2;
/// Share of an episode's remaining strength one replay moves into the slow graph, per mille.
pub const REPLAY_AWAKE: i64 = 250;
pub const REPLAY_ASLEEP: i64 = 1000;
/// Budget units to consolidate one unit of fast weight.
pub const TRANSFER_COST: i64 = 60;
/// Backlog at which fatigue is full; over it, the mind compacts lossily.
pub const BACKLOG_CAP: i64 = 30000;
/// Waking encoding that happens even when calm, per mille of the arousal scale.
pub const BASE_ENCODE: i64 = 60;
/// Day learning rate (see `hebbian`).
pub const HEBB_RATE: i64 = 4000;
/// Extinction: per tick an expected thing is missing, its links gain a negative trace of error / this.
pub const EXTINCT_RATE: i32 = 6;
/// The body eats only with the need a thing answers at least this high (a precondition, kept
/// from round 1; stage 3 of round 2 checks it every tick so a body goes on eating between thinks).
pub const EAT_AT: i32 = 150;
/// Fast weights fade by 1/128 every this many ticks (a half-life of ~9 days).
pub const FAST_FADE_EVERY: u32 = 32;
/// Naps start at this fatigue, and end below `WAKE_AT` (or when surprised, hurt or very hungry).
pub const NAP_AT: i32 = 500;
pub const WAKE_AT: i32 = 100;
pub const WAKE_HUNGER: i32 = 900;
/// `Config::sleep_debt`: the circadian half (`Body::drowsy`) adds to the homeostatic half (the
/// deeper of `pressure` and `Body::debt`) about this midpoint: `fatigue = S + drowsy - 500`
/// (Daan, Beersma & Borbely 1984: the thresholds move with the hour). [U] (not fitted).
pub const DEBT_DROWSY_MID: i32 = 500;
/// `Config::sleep_debt`: a thing in reach is eaten only while its need beats tiredness scaled by
/// this (per mille): `need > fatigue x REST_OVER_FOOD / 1000`, or the need is desperate. [U]
pub const REST_OVER_FOOD: i32 = 1000;
/// `Config::sleep_debt`: hunger's pull on eating (and on the `WAKE_HUNGER` gates) fades to
/// nothing over this many ticks of eating with no fall in hunger (`Mind::eat_nogain`): about 2 h
/// at WO26's 15 s tick. [U]
pub const NOGAIN_TICKS: u32 = 480;
/// Score a surprising, not-bad thing in sight adds to its place, per mille of its error.
pub const NOVELTY_PULL: i32 = 600;
/// A fading link of the mind's own below this slow weight (with no fast trace) is forgotten
/// outright: too weak to matter (the base itself stores weights in steps of 4).
pub const PRUNE_BELOW: i16 = 8;
/// Unresolved prediction error at which the mind searches.
pub const SEARCH_AT: i32 = 300;
/// `Config::search_near` (the walking fix): the first search waypoint's distance from the puzzle's
/// place, the step out per waypoint and the farthest (cells, about 290 m each: 0.9 km, then 1.5 km,
/// out to 2.9 km), and how many times as fast the puzzle fades.
pub const SEARCH2_R0: i32 = 3;
pub const SEARCH2_STEP: i32 = 2;
pub const SEARCH2_MAX: i32 = 10;
pub const SEARCH2_FADE: i32 = 4;

// ------------------------------------------------------------------- stage 3: danger and intent
/// A held intent is topped up to this activation each tick it is in the workspace (rehearsal:
/// keeping a plan in mind). Out of the workspace it is not rehearsed and fades with everything else.
pub const INTENT_HOLD: i32 = 500;
/// An intent out of the workspace this many ticks running is dropped: the plan is gone.
pub const INTENT_LAPSE: u32 = 3;
/// Focus per mille of the intent's activation (so a fully held intent, 500, gives focus 1000).
pub const FOCUS_GAIN: i32 = 2000;
/// Matched, tracked companions (people) seen nearby: the activation they add grows with arousal,
/// `SEEN_TOUCH + arousal × COMPANY / 1000` (in alarm one looks to others; Schachter 1959).
pub const COMPANY: i32 = 1000;
/// Social buffering: the stress a tick adds is cut by the "ally" concept's activation × this / 1000.
pub const BUFFER: i32 = 1000;
/// Courage from company: the "ally" concept's activation × this / 1000 (to at most 1000) scales
/// standing and fighting up by `(1000 + courage)` and running away down by `(1000 - courage / 2)`.
pub const COURAGE: i32 = 4000;
/// A considered response (fight, call, freeze, hold, aid) needs at least this activation.
pub const OPTION_AT: i32 = 60;
/// A heard alarm is remembered (as somewhere to go or flee from) this many ticks.
pub const ALARM_KEEP: u32 = 40;
/// The five danger responses, and aid (going to someone who called).
pub const R_FLEE: u8 = 0;
pub const R_FIGHT: u8 = 1;
pub const R_CALL: u8 = 2;
pub const R_FREEZE: u8 = 3;
pub const R_HOLD: u8 = 4;
pub const R_AID: u8 = 5;
pub const R_NAMES: [&str; 6] = ["flee", "fight", "call", "freeze", "hold", "aid"];

/// A species' danger responses (stage 3): nodes in its graph, `u32::MAX` where it has none. The
/// reflex is read straight off danger (the fast path); the rest are options that thought must reach.
#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub struct Responses { pub flee: u32, pub fight: u32, pub call: u32, pub freeze: u32, pub hold: u32, pub aid: u32,
    /// "Someone who stands with me": seen companions linked to it embolden (and buffer stress).
    pub ally: u32,
    /// "A cry for help", heard.
    pub cry: u32 }
impl Responses { pub fn node(&self, r: u8) -> u32 { [self.flee, self.fight, self.call, self.freeze, self.hold, self.aid][r as usize] } }

/// Stage 3 state: the held intent, a heard alarm, the response under way.
#[derive(Clone, Debug, Default, Hash, PartialEq, Eq)]
pub struct Held {
    /// The node of the plan held in mind, if any.
    pub intent: Option<u32>,
    /// Ticks running the intent has been out of the workspace.
    pub lapse: u32,
    /// When the last intent was dropped (and which).
    pub dropped: Option<(u32, u32)>,
    /// Activation to inject next step (forming an intent).
    pub boost: Option<(u32, i32)>,
    /// The last alarm heard: (who cried, x, y, tick).
    pub alarm: Option<(u32, i32, i32, u32)>,
    /// The response chosen last tick (it keeps a margin, as a walk's goal does).
    pub response: Option<u8>,
    /// Staging and probes: hold stress at a value.
    pub pin_stress: Option<i32>,
    /// The last competition: (response, score) for each considered, and the reflex.
    pub last_scores: Vec<(u8, i32)>,
    /// The voice, a second channel beside the body: crying out this tick (the call node active
    /// enough while a threat is sensed), whatever the body does.
    pub calling: bool,
}

/// Stage 4: **a plan is a prediction.** While the intent `intent` is held, the mind expects the
/// thing it knows as `node` (a person, the deer) to be within `tol` cells of `(x, y)` from tick
/// `from`, moving no faster than `pace` cells a tick, with confidence `w`. `hidden`: it is expected
/// to be out of sight in hiding (so not seeing it is no surprise unless within `SPOT` cells).
/// What breaks a prediction is a prediction error like any other (`Mind::perceive`, absences):
/// it is injected, raises arousal, damps thought, and also activates the mind's own concept of a
/// broken plan (`PlanState::broken`), which links to danger. A broken prediction is dropped (the
/// mind falls back on ordinary expectation); a timed one that comes true is dropped too.
#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub struct Expect { pub intent: u32, pub node: u32, pub x: i32, pub y: i32, pub tol: i32, pub pace: i32, pub hidden: bool, pub from: u32,
    /// A timed prediction ("it will pass here by then"): checked against what is seen from `from`
    /// to `until`, and broken by absence only once `until` has passed. `u32::MAX`: open-ended.
    pub until: u32, pub w: i32 }
/// Stage 4: a person linked to danger at least this strongly (and disliked) is a threat.
pub const HOSTILE_AT: i32 = 300;
/// A prediction of something hidden is broken by its absence only this close.
pub const SPOT: i32 = 3;
/// Stage 4 state: the plan's predictions, the mind's "broken plan" node, and its record of the
/// breaches it noticed: (tick, node, error, kind: 0 out of place, 1 too fast, 2 missing).
#[derive(Clone, Debug, Default, Hash, PartialEq, Eq)]
pub struct PlanState { pub expects: Vec<Expect>, pub broken: Option<u32>, pub breaches: Vec<(u32, u32, i32, u8)> }
pub const BREACH_PLACE: u8 = 0;
pub const BREACH_PACE: u8 = 1;
pub const BREACH_MISSING: u8 = 2;

/// The design question for brief 09, made a setting: consolidating plain fast weight (the day's
/// routine strengthening) keeps 1/`sleep_keep` of it in the slow graph; the rest is downscaled
/// away (synaptic homeostasis). Replayed episodes are kept in full either way. The stage-0
/// spike used 8 (1/8); 3 (1/3) was the alternative it reported.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Config {
    pub sleep_keep: i64,
    /// Ablation: store the mind's own slow weights in steps of 4 too (as the base does), with
    /// consolidation's increments truncated. Off by default (the overlay keeps i16 weights).
    pub overlay_steps_of_4: bool,
    /// Day learning rounds **stochastically** (stage 2): a link's increment is the exact product
    /// `co-activation × (arousal + 60) × room`, divided once, and the remainder becomes one more
    /// unit with probability remainder / divisor, rolled from `hash(mind, tick, link, salt)`. The
    /// expected increment is exact, so a dimly held thought still learns, slowly. Off: the old
    /// chained divisions, which truncate calm learning of dim nodes to zero (stage 1's finding).
    pub stochastic_learning: bool,
    /// Forgetting: each night, every one of the mind's **own** links learnt during its life (one
    /// that touches a node added after `Mind::young_from`) loses this per mille of its slow weight,
    /// per link type (stochastically rounded, so the expected loss is exact). A link that falls
    /// below `PRUNE_BELOW`, with no fast trace, is removed. Use puts weight back through
    /// consolidation. All zero (no forgetting) unless a species sets it; the fox adds no nodes,
    /// so it is untouched.
    pub own_fade: [u16; lt::COUNT],
    /// Stage 3: **comfort is gated by need**, as food is by hunger and rest by fatigue. The pull of
    /// a place's comfort (the species' `Roles::comfort`) counts `need` per mille, where need is
    /// the largest of fatigue, stress and low mood. Off: the old rule, where comfort counted
    /// `(300 + arousal)` per mille whatever the body needed (so a thirsty person could stay home,
    /// stage 2's finding, and a surprise made home pull harder).
    pub comfort_gate: bool,
    /// Stage 3: **a cost of distance in choosing.** A place's score is discounted by
    /// `walk_cost / (walk_cost + d)` for a place `d` cells away (the value of a place halves at
    /// `walk_cost` cells: hyperbolic discounting of effort). 0: no cost (stage 2).
    pub walk_cost: i32,
    /// Stage 3: **commitment.** A goal being walked to is kept while nothing beats it by
    /// `SWITCH_MARGIN`, even when the best place is the one the body stands at (stage 2 let the
    /// place underfoot win outright, so a walk could stop one step out, which is the dithering
    /// that made stage 2 remove its walking cost). Off: the old rule.
    pub hold_goal: bool,
    /// Stage 3, ablation: a held intent biases spreading towards itself (focus). Off: the intent
    /// is still held and still predicts, but gives no focus.
    pub focus: bool,
    /// Stage 4: flee from **every** threat in sight (their positions weighted by closeness,
    /// 1/(1 + d²)) rather than the nearest alone. On for the deer; off (stage 3's rule) otherwise.
    pub flee_from_all: bool,
    /// Stage 5: **place pruning** (see `Mind::prune_places`): each night, a place of the mind's own
    /// that nothing is held at, that it has no learnt feeling for, and that it has not been near for
    /// `PRUNE_NIGHTS` nights, is retired: its links go and it is forgotten. Off: places are kept
    /// for ever (stage 2's finding: a told place, about 450 B, never fades).
    pub prune_places: bool,
    /// Stage 5 (a fix, on in the village): learn an expectation where a thing is seen even if the
    /// place's centre is out of sight (see `learn_expectations`). Off: the old rule.
    pub expect_at_edge: bool,
    /// Stage 5 (on in the village): a place learns a link to a food only while that food is seen
    /// there (see `hebbian`). Off: the old rule, where co-activation alone teaches it.
    pub food_contingent: bool,
    /// Stage 5 (on in the village): in `felt`, source links don't count. Off: the old rule.
    pub felt_without_sources: bool,
    /// Stage 5 (on in the village): **habituation** (Thompson & Spencer 1966): a moving thing of
    /// a kind seen often is expected wherever it is seen (`Mind::familiar`), so a fox crossing the
    /// valley or a neighbour met away from where they were last seen stops surprising. Off: only
    /// a place's own expectations (and, for people, tracking) predict.
    pub habituate: bool,
    /// Round 2 (9.3): **needs act only on spreading.** Off (the default): choosing reads what is
    /// on the mind. A place's look-ahead (`felt`) counts what it holds that answers a need (food,
    /// rest, comfort) by how strongly that thing is on the mind now (its activation against the
    /// strongest on the mind), and needs raise that activation only by modulating spreading
    /// (`think::Gain`). On: the old rule, where the body's drives multiplied a place's score at
    /// choice time (food by hunger, rest by fatigue, comfort by `comfort_gate`'s need).
    pub needs_in_choice: bool,
    /// Round 2 (9.3): courage from company is a **modulator on spreading** (`Mods::courage`): flows
    /// into what "someone who stands with me" links to (holding, fighting, going to help) are
    /// strengthened, by last tick's activation of that concept. Off: stage 3's multiplier on the
    /// response scores in `respond`.
    pub courage_spread: bool,
    /// Round 2 (9.4): **sleep keeps more of a novel day.** The share of plain fast weight kept in
    /// consolidation runs from nothing on a day with no surprise to 1/3 on a day of
    /// `NOVEL_DAY` worth of prediction error (`Mind::day_novelty`). Off: the fixed `sleep_keep`.
    pub novelty_keep: bool,
    /// Round 2 (9.8): **dormant memories.** A node learnt in the mind's life whose every
    /// connection has faded goes to cold storage (`Mind::cold`): kept, but out of the running
    /// graph. A cue at its place (revisiting it, being told of it, reading of it) brings it back
    /// with what was attached (`Mind::revive`). Off: faded nodes stay in the graph, linkless.
    pub dormancy: bool,
    /// Round 2 (9.4): feelings about people (a person node's valence and its links to the
    /// concepts in `Mind::rel_to`) are not moved by day learning or consolidation, only by the
    /// people layer's episodes. Off: the old rule (they drift with co-activation).
    pub protect_social: bool,
    /// Round 2, stage 2 (9.2): **think v2** (`think2`, `SPEC-think.md`): gain from per-class
    /// knots, saturating 32-bit arithmetic, links heaviest first with an exact early stop, the
    /// same step the GPU runs. Off: `think::think`, the step as it was.
    pub think_v2: bool,
    /// Round 2, stage 3 (9.5): a think after `dt` ticks injects what was sensed throughout the
    /// window weighted as persistence would have carried it (see `step_with`). Off: each input
    /// once, at full weight, as stage 1 did. Only matters for a mind thinking less than every tick.
    pub integrate_window: bool,
    /// Round 3 (11.2 C): **a thing in sight is an option in choice** (affordance competition:
    /// P. Cisek, "Cortical mechanisms of action selection: the affordance competition hypothesis",
    /// *Phil. Trans. R. Soc. B* 362, 2007). Something in sight that answers a need, under the same
    /// conditions as eating it (its kind is edible, it is available, the need for it is at least
    /// `EAT_AT`, and it or what it is is on the mind), competes with places and procedures, scored
    /// as a place is: how strongly it is on the mind × how it feels (`felt_in`) × the cost of the
    /// distance to it. If it wins, the body walks to the thing itself. Nothing is stored for it.
    /// Off: only places (and procedures) compete, and a thing seen near a place pulls that place.
    pub sight_options: bool,
    /// Long sims (12.37): **a desperate need takes any source.** When a need that only a source
    /// can meet (thirst, hunger: an appetite, `Roles::hunger`/`hunger2`) is at least
    /// `DESPERATE_AT`, every place the mind expects its object at is a candidate, crowded out of
    /// the workspace or not, and its score is at least a floor that grows with the need
    /// (`desperate_floors`), which feels only half the usual cost of distance. A thing that answers it, within reach, is eaten whether or not it is on the mind. Off:
    /// only what is in the workspace competes, so a known stream 3 km away can stay unconsidered.
    pub desperate: bool,
    /// Long sims, note 04 (12.41): **strong tiredness beats a desperate need.** The desperate
    /// floor yields to sleep pressure: it shrinks from its full size at fatigue `REST_YIELD_FROM`
    /// to nothing at `REST_YIELD_FULL` (fatigue is the backlog's pressure or the evening's
    /// drowsiness, whichever is larger), so a mind that is very tired is back to its ordinary
    /// choice and can rest. A fix to the floor, for every appetite alike. Off: the floor ignores
    /// tiredness (note 03).
    pub desperate_rest: bool,
    /// Long sims, note 04 (12.41): **a source found empty stays empty until seen full again.** A
    /// remembered thing of an appetite's kind seen with nothing to give, or not there when I am at
    /// it, is noted (`Mind::found_empty`) and gets no desperate floor until it is seen with
    /// something again; a place is judged by all its remembered sources (the nearest one not
    /// found empty), not only the nearest. Off: only what is in view now counts (note 03).
    pub empty_memory: bool,
    /// Long sims, note 05 (12.42): **a source is judged only when it can be seen.** With
    /// `empty_memory`, a thing in sight whose contents the senses can't make out (a bush too far
    /// off to see its fruit: `Seeing::unclear`) is neither noted empty nor cleared, and a spot is
    /// noted empty for having nothing in sight only when it lies within the sight I have now
    /// (`Seeing::sight`: daylight, or as far as I can see in the dark). The desperate floor's
    /// "nothing to give here now" reads the same way. Off: note 04's rule.
    pub judge_by_sight: bool,
    /// Long sims, note 05 (12.42): **darkness isn't evidence.** Day learning lowers what a place
    /// near me is expected to hold only when the place lies within the sight I have now
    /// (`Seeing::sight`), so not seeing something there is real evidence. Off: within 4 cells,
    /// light or dark.
    pub dark_no_evidence: bool,
    /// Long sims, note 05 (12.42): **sleep wins when exhausted.** At fatigue `REST_YIELD_FULL` or
    /// more (where `desperate_rest` has already taken the desperate floor away), an appetite of
    /// `WAKE_HUNGER` or more no longer keeps the mind up: after danger, and eating or drinking
    /// what is within reach, it sleeps where it is, and the need doesn't wake the nap. For every
    /// appetite alike. Off: such a mind gets neither the floor nor sleep (review 04, finding 4).
    pub exhausted_sleeps: bool,
    /// Long sims, note 06 (12.43): **sleep wins only while no need is close to killing.** With
    /// `exhausted_sleeps`, an exhausted mind still goes for what it needs (and a need still wakes
    /// its nap) when the body has fewer than `LETHAL_HOURS` hours before its nearest lethal limit
    /// (`Mind::life_h`). For every need alike. Off: note 05's rule.
    pub lethal_wakes: bool,
    /// Walking fix (part `seen2`): **not seeing isn't missing.** An expected landmark is missing
    /// from a place only when the place lies within the sight I have now (`Seeing::sight`: in the
    /// dark or at dusk, a bush I can't see isn't gone), and only when no thing of that kind is
    /// seen within the place's radius (a bush seen there but put at the place next door is there).
    /// `dark_no_evidence`'s rule, applied to surprise and puzzles. Off: within half of the daylight
    /// sight, light or dark, and only percepts put at that place count.
    pub absence_by_sight: bool,
    /// Walking fix (part `search2`): **a nearer search that gives up sooner.** Waypoints at
    /// `SEARCH2_R0` + `SEARCH2_STEP` × n cells from the puzzle's place, at most `SEARCH2_MAX`, and
    /// the puzzle fades `SEARCH2_FADE` times as fast. Off: 4 + 3n cells up to 30, and 1/400 a tick.
    pub search_near: bool,
    /// Walking fix (part `want2`): **I look for what I want.** A missing thing still surprises,
    /// but its puzzle (which drives a search) grows only while I need what it is (an edible kind,
    /// its need at `EAT_AT` or more). Off: any missing landmark grows the puzzle.
    pub search_wanted: bool,
    /// The thirst fix (`harm1`, set by the stand-in world): the felt needs reach past 1000 when a
    /// lethal limit is within the horizon (1000 at it, 2000 at the limit; one scale for every
    /// need). Where the mind weighs needs against each other (what it injects, the desperate
    /// floors, which of two things in reach it eats first) it reads that scale; its moods (the
    /// appetite's tint on thought, `Mods`) read the old one, capped at 1000; a need past the cap
    /// counts as close to killing (`harmed`), as `lethal_near` does.
    pub harm1: bool,
    /// The pull past the cap (`harm2`, set by the stand-in world, only with `harm1`): (a) a place
    /// where I stand while a need is past the cap, and see nothing there that answers it, stops
    /// counting as a source of it (its centre noted empty, `note_empties`) until I see something
    /// there that does; (b) `knows_way` is the desperate floors' own test: the places the floors
    /// would give a source (`floor_target`), whose source is within the walking time left
    /// (`knows_way_in`).
    pub harm2: bool,
    /// WO29 (for WO26): at most this many learnt places; past it the least-used own place goes
    /// dormant before a new one is added (`Mind::make_room_for_place`). 0: no cap (the default).
    /// Not saved in checkpoints (like `desperate`): whoever turns it on sets it again from the
    /// run's spec when a run is loaded.
    pub place_cap: u16,
    /// `place_cap_hard` (WO26, `pcap` in a stand-in world's mode): with `place_cap` set, the cap
    /// holds. The mind's own places, awake or dormant, never number more than the cap: to learn a
    /// new one past it, the one worth least (`Mind::place_worth`; a dormant place is worth nothing,
    /// the oldest goes first) is forgotten and its node and index serve the new place
    /// (`Mind::make_room_hard`). Kept whatever their worth: the place underfoot, every place in
    /// sight of it, home (or the den), the intent's and the walk's target, the puzzle's place, a
    /// place a plan expects something at, and a place the mind has a word for or a habit stores
    /// (so past the cap by at most the places in sight, while the body stands among them). Off (the default): the
    /// soft cap of `make_room_for_place`, every pin unchanged. Not saved (set from the spec).
    pub place_cap_hard: bool,
    /// With `place_cap_hard` (WO34, for animals): a place where something in this look is put is kept
    /// too, however far off it lies. `make_room_hard` keeps what is within a circle of sight, but a layer
    /// may show a square, and a thing may be put at a place whose centre is further still: two
    /// foods out there with one place to spare took turns forgetting each other, and a fox
    /// startled at every look lay awake until it starved. Off by default; not saved (the layer
    /// sets it); hashed `0x0185` when on.
    pub keep_seen: bool,
    /// WO29 (phase 2, `maphold`): a villager's map correction holds a place that already sits on
    /// a landmark of its kind, else moves it to the nearest (`Person::correct_map_hold`). Off by
    /// default.
    pub map_hold: bool,
    /// WO29 (phase 2, `walkonce`): a walk's arrival makes the mind think once. Before, a mind
    /// that chose to walk to the cell it stood on (another place overlapping its own) thought
    /// again every tick: ~23% of the valley's thinks. Off by default; not saved (set from the spec).
    pub walk_once: bool,
    /// WO29 (phase 2 A, `approachown`): the "something coming at the body within 2 cells"
    /// reflex fires only for a thing closing by its own motion (`Mind::closing_by_itself`), not
    /// one the body walks up to. Off by default; not saved (set from the spec).
    pub approach_own: bool,
    /// WO26 (`own_cell`): a place or goal on the very cell the body stands on counts as the place it
    /// is at. Two places can share a cell; the mind, at one, chose or kept to a walk to the other,
    /// which is no walk: it never stayed (so never searched for food, where the world does that for
    /// a staying mind) and never slept. Off by default; not saved.
    pub own_cell: bool,
    /// WO26 (`sleep_pace`): a napping mind's think interval. `Some(n)`: while the mind naps
    /// (`napping`, its chosen action `Sleep`), it thinks only every `n` ticks (the heartbeat, at
    /// most `MAX_DT`) or when something could wake it (`Mind::nap_wake`, `Mind::reflex`, a
    /// procedure or the layer reporting back), not at its waking pace. `None` (the default): the
    /// old rule, every mode and pin unchanged. Not saved (set from the spec, as `own_cell`).
    pub sleep_pace: Option<u16>,
    /// Decision 25 (`rest_here`): rest's place is here. Tiredness cues rest (`fatigue` WANTS
    /// `rest`); with this on, rest on the mind lends its pull, scaled by tiredness
    /// (`act(rest) × fatigue / 1000`), to the place the body stands at (or its own cell, when it
    /// stands at no known place), and resting there counts without a shelter in sight. So "rest
    /// here" competes in `choose` with every other place, a far den or camp included at its cost of
    /// distance, and the tireder the mind the more it weighs: sleep away from home comes to beat a
    /// long walk. The other conditions of sleeping (calm, not puzzled here, `NAP_AT`, no need past
    /// `WAKE_HUNGER`) are unchanged; how the spot feels (`felt_in`) scales it, so a spot that feels
    /// bad (exposed, cold) weighs against it. For any species (people and WO26's animals). Off by
    /// default (every mode and pin unchanged); not saved (set from the spec, as `own_cell`); hashed
    /// as `0xb0` when on. The store's `research/mind-lab/seednight-sleepless-trace.md`.
    pub rest_here: bool,
    /// The where list (`where<K>` in a stand-in world's mode, lead notes bz0y and yx8z): a choice
    /// weighs, besides the places in the workspace (`Params::ws_k`), the `where_k` most active places
    /// of this think: only places its own spreading brought up (activation above 0), so nothing the
    /// mind didn't think of. The workspace's 8 nodes are mostly needs and feelings; a hungry mind's
    /// food places, linked but many, each get a thin share and never get one of its slots. 0: none
    /// (the default; every mode without the part unchanged). Not saved (set from the spec); hashed
    /// (tag `0x014f`, then `where_k`) when on.
    pub where_k: u8,
    /// Lead note jm61 (`relief2`, `wild::bridge::relief_objects`): the nodes whose links with a
    /// place are learnt from relief only, so co-activation leaves them alone: one need, one learner.
    /// `u32::MAX` slots are empty; all empty (every mode but `relief2`) changes nothing.
    pub relief_objs: [u32; 5],
    /// Decision 25 (`sleep_debt`, store `research/mind-lab/sleep-debt-design.md`): tiredness is
    /// weighed in the mind against the drives that kept WO26's animals up, replacing its body
    /// rules (tired overrides the senses, roosting's put-to-sleep, the nap-end rule). With it on:
    /// - **fatigue** is the two-process sum: `clamp(max(pressure, Body::debt) + drowsy -
    ///   DEBT_DROWSY_MID, 0, 1000)` (off: `max(pressure, drowsy)`). Sleep comes on at `NAP_AT` and
    ///   ends under `WAKE_AT` by the nap's own rule, so waking follows the debt and the hour;
    /// - **eating competes with rest**: while rest is on offer (`Mind::rest_offered`, rest on the
    ///   mind, no need past `WAKE_HUNGER`) a thing in reach is eaten, or one in sight walked to,
    ///   only while its need beats `fatigue x REST_OVER_FOOD / 1000`, or is desperate; otherwise
    ///   `choose` runs and rest competes there. With no rest to take, the need eats;
    /// - **calm rises with tiredness**: `arousal < 300 + fatigue/4 && stress < 400 + fatigue/2`;
    /// - **hunger's pull fades when eating gains nothing**: `Mind::eat_nogain` ticks of eating
    ///   with no fall in hunger scale the drive the eat branch, sight, the moods (`Mods::hunger`)
    ///   and the `WAKE_HUNGER` gates read, to nothing at `NOGAIN_TICKS`, while rest is on offer;
    ///   it resets when hunger falls and at waking.
    /// No fallback: each is a drive weighed against another. Off by default (every mode and pin
    /// unchanged); not saved (set from the spec, as `rest_here`); hashed as `0xb2` when on.
    pub sleep_debt: bool,
    /// Decision 25 (`stand_choice`, for WO24's bodies and WO26): standing up is the mind's choice.
    /// The body reports lying (`Body::lying`: after a fall, or coming round from a faint); while it
    /// lies, an act that needs the body on its feet (`needs_standing`: a walk, a flight, a charge,
    /// a braced hold, a snap) isn't done: the mind weighs **standing** for it (`Action::GetUp`)
    /// against **resting** where it lies (`Mind::stand_worth`), as it weighs any act:
    /// - standing is worth what it is for: a flight or a fight `STAND_DANGER`, any other goal the
    ///   strongest need felt (an appetite, cold, loneliness) or at least `STAND_GOAL`, staying put
    ///   `STAND_IDLE` (an awake body's own pull to its feet), plus fear
    ///   (the larger of arousal and stress), so a frightened body rises at once;
    /// - resting is worth tiredness and pain together, `(fatigue + pain) x REST_DOWN / 1000`, so an
    ///   exhausted or badly hurt body stays down (and sleeps there, if `choose` chose sleep).
    /// What can be done lying (eating what is in reach, sleeping, calling out, keeping still) is
    /// done lying. The body refuses to stand only when it can't (a capacity it lacks, the body's
    /// side). Off by default (every mode and pin unchanged); not saved (set from the spec or mode,
    /// as `rest_here`); hashed as `0xb3` when on.
    pub stand_choice: bool,
    /// Decision 25 (`forage`, WO26's food weighing moved into the mind): `Some` turns on the
    /// mind's own **expected rate of feeding** (`Mind::forage_rate`), learnt from what eating
    /// yields (`Worth::got`), and its comparison of each food's worth (`Worth::of`, what the
    /// senses say eating it would pay, net of the walk) with that expectation in `choose`
    /// (`Forage`). Off (`None`, the default): every mode and pin unchanged; a sense's `worth` is
    /// ignored. Not saved (set from the spec, as `rest_here`); hashed as `0xba` when on.
    pub forage: Option<Forage>,
    /// `nightfade`: **a night's work goes by the time slept, not by the calls.** `Some(day)`: a
    /// full night's worth is `day` ticks of the senses (24 h in the layer's own ticks). Each
    /// `Mind::night` that sleeps does the work owed for the ticks since the last one
    /// (`Mind::sleep_for`): the consolidation budget `NIGHT_TICKS x SLEEP_BUDGET` pro rata, and
    /// one night's fading (`fade_own`, `fade_spent`, `prune_places`, the small table's
    /// forgetting and, with `dormancy`, `fade_expectations` and `go_dormant`) and one count of
    /// `Mind::nights` for each whole `day` the time passes. So an animal sleeping in two bouts
    /// forgets as fast as one sleeping once (WO26's rule of one night at most per 18 h). Integer
    /// arithmetic only; the exact rules are on `sleep_for`. Off (`None`, the default): one night's
    /// work a call, every mode and pin unchanged. Not saved (set from the spec, as `rest_here`);
    /// the time it keeps (`Mind::night_at`, `Mind::night_part`) is saved only when on; hashed as
    /// `0xdf` with `day` when on.
    pub night_fade: Option<u32>,
    /// Foraging from hunger, part 1 (`emptyfade`, store `research/mind-lab/hunger-foraging-design.md`):
    /// **a source found empty is a doubt that fades, not a fact.** With `empty_memory`, a note
    /// (`found_empty`) no longer takes a source out of the desperate floors and `knows_way`: it
    /// lowers the source's floor by how likely the mind still thinks it empty
    /// (`Mind::empty_doubt`), `1000 × 2^(-age / H)` per mille, where H is the half-life for the
    /// note's appetite (0: `Roles::food`'s kind, 1: `Roles::food2`'s). H is learnt from the mind's
    /// own sightings (`Mind::fade_h`: a note's age when its source is next seen with something, or
    /// a lower bound when seen still empty past H), starting from the seeded guesses given here
    /// (ticks, [U], set by the layer per species). A note made in another season band than the
    /// mind's now (`Mind::season`, given by the layer from the day lengths it senses; 255 none)
    /// counts for nothing. So a source is never written off: at full hunger a doubtful source
    /// still has a floor, and the doubt falls as the note ages. Off (`None`): as before. Not saved
    /// (set from the spec); hashed as `0xd5` when on.
    pub empty_fade: Option<(u32, u32)>,
    /// Foraging from hunger, part 2 (`harmwalk`, the thirst deadlock): **a need past its old
    /// cap (`harmed`) is not taken away by tiredness, and sleep is allowed when nothing can be
    /// done.** With `desperate_rest`, the floor of an appetite past 1000 doesn't yield to
    /// fatigue (the body's own pace is the world's); with `exhausted_sleeps`, an exhausted mind
    /// whose harmed need has no floor (no way known) sleeps, and the rest branches' "no need past
    /// `WAKE_HUNGER`" gives way in the same case. Before, at fatigue 850 the floors went and sleep
    /// was barred while harmed: the body stood (store `bare-starvation-trace.md`, slot 40). Off:
    /// as before. Not saved; hashed as `0xda` when on.
    pub harm_walk: bool,
    /// For animals (WO26): **with one appetite, every edible kind answers it** (`Mind::answers`, as
    /// `is_food` says), in the desperate floors, `knows_way`, `knows_way_in` and `note_empties`.
    /// Off, those take only kinds whose concept is `Roles::food`; in wildlife no food kind's concept
    /// is (grass, browse, seed, vole runs are kinds of their own), so for animals there was no
    /// desperate floor for food, no found-empty note and no known way. A mind with two appetites
    /// (people: water and food) is unchanged by it. Off by default; not saved (set by the layer);
    /// hashed as `0xe3` when on.
    pub food_by_edible: bool,
    /// The thirst trace (store `research/mind-lab/thirst-d5-trace.md`; `sightempty`): **empty is
    /// judged by what I can see from where I stand, and doubt lowers a place, never the need.**
    /// Everything here scales with how much was seen or how much is doubted; nothing steps at a
    /// fixed cut (owner decision 25). (a) A spot noted empty for want of anything there (a
    /// remembered thing's cell, a place's centre, the place underfoot past the old cap) is weighed
    /// by how much of it my sight covers now (`Mind::look_weight`: a thing's cell and its
    /// neighbours, or a place's whole region): a look that covers none of it is "not found here"
    /// and notes nothing; in dim light, where sight is short, a look counts for less. The weight
    /// is kept with the note (`Mind::empty_w`) and is the note's doubt (with `empty_fade`, the
    /// faded note times its weight): no source is written off; its floor is lowered by the doubt,
    /// never to 0. A thing seen holding nothing is seen: full weight. At a source, a look with
    /// nothing in sight lowers its floor this tick by the share seen. A renewal teaches the
    /// half-life by the look's weight. Needs the layer's `Mind::seeing` (sight 0, as when none is
    /// given, notes nothing). (b) Each appetite's floor is shared: every source gets the floor
    /// lowered by its own doubt, and the share the least doubtful source loses goes to a search
    /// round it (the mind's own search rule, `search_point`; logged as a search; keyed on the
    /// appetite's object node). So the need's whole floor is always somewhere, and grows with the
    /// need, however doubted its sources. Off: as before. Not saved in `Config` (set from the
    /// spec); hashed as `0xef` when on.
    pub sight_empty: bool,
    /// Seen water remembered (store `research/mind-lab/runs/water-choice/missing-water.md`): a
    /// thing of a kind that answers the first need (water, for people: `people::species`), seen inside a place I
    /// know and not yet one of my things, becomes one: a thing of mine at that place, as founding
    /// and being told make them. Without it, water found on a walk is only the place's
    /// expectation, and a thirsty mind walks to the place's centre and stands, short of the water.
    /// Hashed under `0x0146` when on.
    pub seen_water: bool,
    /// Seen food remembered: as `seen_water`, for kinds that answer the second need (food, for
    /// people: berries, leaves and meat are all `Berry` to a mind). Hashed under `0x0148` when on.
    pub seen_food: bool,
    /// No fading past the lethal limit's start (WO26, store `wip/wildlife-pause-25dec/
    /// starving-hares-asleep.md`): `faded` leaves a need over 1000 as it is. Without it, near
    /// starving on thin grass, where eating never lowers hunger, the need fades to nothing after
    /// `NOGAIN_TICKS` and the animal sleeps through its last hours. Only matters with
    /// `sleep_debt` (animals; people don't run it). Hashed under `0x014a` when on.
    pub starving_no_fade: bool,
    /// The place underfoot gets its context (`PLACE_CONTEXT`) in proportion to what it eases of
    /// what is felt now (`felt`, as the last think left the mind; 0..1000), not flat (lead note
    /// ryx8): being somewhere tells what is there, and is no reason to stay. A place easing nothing
    /// felt gets none; what is seen there still comes in through the senses. Hashed under `0x015a`
    /// when on.
    pub place_felt: bool,
    /// What the needs want (`WANTS` targets of positive value, as `relief_objs`; `u32::MAX` for
    /// none: off). A place learns a link to one of these by co-activation only while a thing that
    /// is it, or is of its kind, is in sight there (lead note 5kjr: blocking by the act). An act that
    /// needs a thing (eating, drinking, warming at a fire) is learnt where the thing is, as before;
    /// an act that can be done anywhere (lying down) teaches the place only where something there
    /// answers it (a hut is a kind of rest), so bare ground isn't learnt as giving rest. The
    /// stand-in's food already worked so (`food_contingent`). Hashed under `0x015d` when on.
    pub want_here: [u32; 5],
    /// Lead note hw3h (`feltthings`, part 1 of the fire's step 2): the need nodes (`u32::MAX` for
    /// none: off) whose relief-learnt links (`FEELS`, need to thing) make a thing in sight that stays
    /// put (a landmark) an option, as food in sight already is (`sight_options`): a fire for cold. A
    /// thing the body already stands at (`Mind::here_things`) is no walk. Hashed under `0x0162`
    /// when on.
    pub felt_things: [u32; 7],
    /// Where to look for food is the mind's own choice (`crate::ground`, WO34): it remembers the
    /// grounds it fed on and looked over, and a walk to one, or to ground it doesn't know, competes
    /// with the food in sight and with staying. Off (`None`, the default): every mode and pin
    /// unchanged. Not saved (set by the layer); hashed under `0x0180` when on.
    pub new_ground: Option<crate::ground::NewGround>,
    /// What happened to me (`crate::memo`): danger of places and kinds, how acts go. Off (`None`,
    /// the default): every mode and pin unchanged. Not saved (set by the layer); hashed under
    /// `0x016d` when on.
    pub memo: Option<crate::memo::MemoCfg>,
    /// Lead note bld7 (`nightmind`): where a walk under way is going is put into thought each think
    /// as the place underfoot is (`PLACE_CONTEXT`), so it stays in mind and the margin a goal keeps
    /// (`SWITCH_MARGIN`) is a margin on a choice still thought of. Without it a goal fades on the way
    /// (seed 2, body 120, 18 Sep: word 14 from 666 to 38 in half an hour of walking to it), and the
    /// place just left wins it back. Off by default; not saved (set from the spec); hashed `0x0175` when on.
    pub goal_context: bool,
    /// Lead note bld7 (`nightmind`): with `rest_here`, rest where I stand is weighed at a known place
    /// too, not only between places. Without it, at a known place rest's pull is added to how
    /// strongly the place is on the mind, then weighed by how the place feels, so at a place that
    /// feels bad at night more tiredness made staying worse (seed 2, body 173, 24 Aug: tiredness at
    /// 1000, walking between two places till dawn). Off by default; not saved; hashed `0x0176` when on.
    pub rest_at_place: bool,
    /// Lead note bld7 (`nightmind`): tiredness is the two-process model's (Daan, Beersma & Borbely
    /// 1984): the body's debt (`Body::debt`) against the body clock (`Body::drowsy`), with the
    /// mind's backlog pressure no longer a stand-in for the debt, and rest is a choice only once
    /// tiredness has reached `NAP_AT`, the model's upper threshold (sleep can't begin below it).
    /// Without it, the backlog (up to about 800 by mid-morning) and any tiredness above none gave
    /// rest a pull, and people slept away the day, then lay awake all night (seed 1, 18 of 525
    /// nights in six days). And exhausted (`REST_YIELD_FULL`) with no threat in sight, sleep wins
    /// over whatever else pulls, as `exhausted_sleeps` does over a pressing need: a walk held at
    /// its margin had beaten rest without limit (seed 3, body 121, 28 nights walking to one place).
    /// Off by default; not saved; hashed `0x0178` when on.
    pub clock_sleep: bool,
    /// Lead notes s8eh, a8rr (`restspot`): rest where I stand is felt as resting here feels: the rest
    /// node without the places it is linked to (comfort, company and whatever else it has learnt stay),
    /// and the place underfoot in full, a bad one too. Without it, rest's feeling carried every place
    /// slept at, and a body with bad nights behind it found rest itself bad everywhere: seed 1, 44
    /// sleepless winter nights with rest on the mind, calm, its feeling under +100 (`WALK_AT`'s
    /// reach), "nothing pulls" (store `research/mind-lab/rest-where-i-stand-design.md`). Off by
    /// default; not saved; hashed `0x017a` when on.
    pub rest_spot: bool,
    /// Lead notes dtk7, d5wt (`nogain`): something I go for that brings me nothing loses its pull,
    /// by degrees, and it comes back. For each thing I eat, drink or walk to, the mind keeps how
    /// far it was at the last look and my need when it last brought something (`Mind::no_gain`).
    /// Going for it, the doubt stays 0 while I get nearer or the need falls; after
    /// `NOGAIN_PATIENCE` going for it with neither (judged over that whole span, so a way round a
    /// lake or a bend that gets no nearer for a while keeps its pull once it closes again), the doubt rises by `NOGAIN_STEP` a tick to `NOGAIN_MAX`. A
    /// doubted thing pulls with its need, or its score, less that much (per mille). Not going for
    /// it, the doubt falls by `NOGAIN_BACK` a tick. A desperate walk (`Mind::walk_for`) to a
    /// remembered source not in sight is weighed by its target cell (`no_gain_cell`), and that
    /// source's desperate floor is lowered by its doubt. Off by default (the animals' minds among
    /// them); hashed `0x017b`, and saved with the mind, when on.
    pub no_gain: bool,
    /// For a layer that hides no thin food from the mind (WO34): what food must pay
    /// (`forage_bar`) is raised by the stress felt, so a frightened animal is pickier by its own
    /// weighing. Off by default; not saved; hashed under `0x0181` when on.
    pub thin_food: bool,
    /// The habit an animal is born with for walking the ground it chose to hunt (`crate::quarter`, WO34): the mind hands the body one leg at a
    /// time. It changes no choice. Off (`None`) by default; not saved (set by the layer); hashed under `0x0183` when on.
    pub quarter: Option<crate::quarter::Quarter>,
    /// When to go from what comes near, how far, and how long to stay wary (`crate::fright`, WO34), by one sum, in place of `FLEE_AT` and a flight of
    /// a set length. For minds lived by `Mind::live_near`. Off (`None`) by default; not saved (set by the layer); hashed under `0x0187` when on.
    pub fright: Option<crate::fright::Fright>,
}
/// `Config::forage`: the numbers of the mind's expected rate, set per species by the layer.
/// - `span` (ticks): the running mean's span: what it has been getting over that long, the
///   ticks it spent after food and getting none counted at nothing (the marginal value theorem's
///   habitat average, Charnov 1976 [S]); a better rate is learnt at the full span.
/// - **Felt hunger wears a rate it no longer gets off faster**: the span times the cube of
///   (1 - felt hunger), never under `floor` ticks (a forager low on reserves accepts poorer
///   food: Brown 1988 [S]; the shape [U], from WO26's `brain::wear_ticks`).
/// - `harm_settles`: past the old cap of hunger (`Body::hunger` over 1000) nothing is expected,
///   any food is worth it (WO26: all but the fox, whose average falls with its luck).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Forage { pub span: u32, pub floor: u32, pub harm_settles: bool }
/// What the senses say food is worth, for `Config::forage` (in the layer's own unit of intake
/// per tick, the same for `of` and `got`).
/// - `of`: (seen id, worth): what eating each food in sight would pay, net of the walk to it.
/// - `got`: what the body's eating paid last tick, if it was eating food the senses can price;
///   `None` when it was not (the mind counts a tick it was hungry, awake and after food, walking
///   or standing, at nothing itself).
/// - `trip`: what walking costs, at a think, for an animal that can go looking for food
///   (`Config::new_ground`; `None`: it can't now).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Worth { pub of: Vec<(u32, i64)>, pub got: Option<i64>, pub trip: Option<crate::ground::Trip> }
// (As the derive did, and `trip` only when given, so senses without it keep their pinned hashes.)
impl std::hash::Hash for Worth {
    fn hash<H: Hasher>(&self, h: &mut H) { self.of.hash(h); self.got.hash(h); if let Some(t) = &self.trip { 0x0180u16.hash(h); t.hash(h); } }
}
// Hashed field by field, as the derive did; stage 4's setting only when on (so minds that don't
// use it keep their pinned hashes).
impl std::hash::Hash for Config {
    fn hash<H: Hasher>(&self, h: &mut H) {
        self.sleep_keep.hash(h); self.overlay_steps_of_4.hash(h); self.stochastic_learning.hash(h); self.own_fade.hash(h); self.comfort_gate.hash(h);
        self.walk_cost.hash(h); self.hold_goal.hash(h); self.focus.hash(h);
        if self.flee_from_all { self.flee_from_all.hash(h); }
        // Stage 5's settings: a tag of its own for each that is on (review: hashing `true` alone
        // let two minds with different single settings hash alike).
        for (on, tag) in [(self.prune_places, 0x51u8), (self.expect_at_edge, 0x52), (self.food_contingent, 0x53), (self.felt_without_sources, 0x54), (self.habituate, 0x55)] {
            if on { tag.hash(h); }
        }
        // Round 2's settings, each with a tag of its own when it differs from the old rule.
        for (on, tag) in [(self.needs_in_choice, 0x61u8), (!self.courage_spread, 0x62), (!self.novelty_keep, 0x63), (!self.dormancy, 0x64), (!self.protect_social, 0x65), (self.think_v2, 0x66), (!self.integrate_window, 0x67)] {
            if on { tag.hash(h); }
        }
        // Round 3's, only when on.
        if self.sight_options { 0x71u8.hash(h); }
        // The long sims', only when on.
        if self.desperate { 0x81u8.hash(h); }
        if self.desperate_rest { 0x82u8.hash(h); }
        if self.empty_memory { 0x83u8.hash(h); }
        if self.judge_by_sight { 0x84u8.hash(h); }
        if self.dark_no_evidence { 0x85u8.hash(h); }
        if self.exhausted_sleeps { 0x86u8.hash(h); }
        if self.lethal_wakes { 0x87u8.hash(h); }
        // The walking fix's, only when on.
        if self.absence_by_sight { 0x91u8.hash(h); }
        if self.search_near { 0x92u8.hash(h); }
        if self.search_wanted { 0x93u8.hash(h); }
        // The thirst fix's, only when on.
        if self.harm1 { 0x94u8.hash(h); }
        if self.harm2 { 0x95u8.hash(h); }
        if self.place_cap != 0 { 0xa2u8.hash(h); self.place_cap.hash(h); }
        if self.place_cap_hard { 0xb1u8.hash(h); }
        if self.map_hold { 0xa1u8.hash(h); }
        if self.walk_once { 0xa5u8.hash(h); }
        if self.approach_own { 0xa6u8.hash(h); }
        if self.own_cell { 0xa7u8.hash(h); }
        if let Some(n) = self.sleep_pace { 0xa8u8.hash(h); n.hash(h); }
        if self.rest_here { 0xb0u8.hash(h); } if self.where_k > 0 { 0x014fu16.hash(h); self.where_k.hash(h); }
        if self.relief_objs != [u32::MAX; 5] { 0x0156u16.hash(h); self.relief_objs.hash(h); }
        if self.sleep_debt { 0xb2u8.hash(h); }
        if self.stand_choice { 0xb3u8.hash(h); }
        if let Some(f) = self.forage { 0xbau8.hash(h); f.hash(h); }
        if let Some(d) = self.night_fade { 0xdfu8.hash(h); d.hash(h); }
        if let Some(f) = self.empty_fade { 0xd5u8.hash(h); f.hash(h); }
        if self.harm_walk { 0xdau8.hash(h); }
        if self.food_by_edible { 0xe3u8.hash(h); }
        if self.sight_empty { 0xefu8.hash(h); }
        if self.seen_water { 0x0146u16.hash(h); }
        if self.seen_food { 0x0148u16.hash(h); }
        if self.starving_no_fade { 0x014au16.hash(h); }
        if self.place_felt { 0x015au16.hash(h); }
        if self.want_here != [u32::MAX; 5] { 0x015du16.hash(h); self.want_here.hash(h); }
        if self.felt_things != [u32::MAX; 7] { 0x0162u16.hash(h); self.felt_things.hash(h); }
        if self.goal_context { 0x0175u16.hash(h); }
        if self.rest_at_place { 0x0176u16.hash(h); }
        if self.clock_sleep { 0x0178u16.hash(h); } if self.rest_spot { 0x017au16.hash(h); } if self.no_gain { 0x017bu16.hash(h); }
        crate::ground::hash_config(self, h);
        crate::memo::hash_config(self, h);
        crate::fright::hash_config(self, h);
    }
}
/// Round 2 (9.6): the village's bug fix (`expect_at_edge`) is the default, and its model fixes
/// (`food_contingent`, `felt_without_sources`, `habituate`) are the default provisionally.
impl Default for Config { fn default() -> Self { Config { sleep_keep: 8, overlay_steps_of_4: false, stochastic_learning: true, own_fade: [0; lt::COUNT], comfort_gate: true, walk_cost: WALK_COST, hold_goal: true, focus: true, flee_from_all: false, prune_places: false, expect_at_edge: true, food_contingent: true, felt_without_sources: true, habituate: true,
    where_k: 0, relief_objs: [u32::MAX; 5], needs_in_choice: false, courage_spread: true, novelty_keep: true, dormancy: true, protect_social: true, think_v2: think_v2_default(), integrate_window: true, sight_options: false, desperate: false, desperate_rest: false, empty_memory: false, judge_by_sight: false, dark_no_evidence: false, exhausted_sleeps: false, lethal_wakes: false, absence_by_sight: false, search_near: false, search_wanted: false, harm1: false, harm2: false, place_cap: 0, place_cap_hard: false, keep_seen: false, map_hold: false, walk_once: false, approach_own: false, own_cell: false, sleep_pace: None, rest_here: false, sleep_debt: false, stand_choice: false, forage: None, night_fade: None, empty_fade: None, harm_walk: false, food_by_edible: false, sight_empty: false, seen_water: false, seen_food: false, starving_no_fade: false, place_felt: false, want_here: [u32::MAX; 5], felt_things: [u32::MAX; 7], new_ground: None, quarter: None, fright: None, thin_food: false, memo: None, goal_context: false, rest_at_place: false, clock_sleep: false, rest_spot: false, no_gain: false } } }
impl Config {
    /// Round 1's rules (stage 5's village settings off, choice-time gating, stage 3's courage, the
    /// fixed sleep share, no dormancy, feelings consolidated): an ablation for comparisons.
    pub fn round1() -> Config { Config { expect_at_edge: false, food_contingent: false, felt_without_sources: false, habituate: false, needs_in_choice: true, courage_spread: false, novelty_keep: false, dormancy: false, protect_social: false, think_v2: false, ..Config::default() } }
}

/// The default of `Config::think_v2`. `FV_THINK=v1` or `FV_THINK=v2` in the environment overrides
/// it, for before-and-after comparisons only (a run's hash records which step it used).
pub fn think_v2_default() -> bool {
    static D: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *D.get_or_init(|| match std::env::var("FV_THINK").as_deref() { Ok("v1") => false, Ok("v2") => true, _ => THINK_V2_DEFAULT })
}
pub const THINK_V2_DEFAULT: bool = true;

/// 12.37: a need at or above this is desperate (`Config::desperate`); the floor of a source's
/// score rises from 0 here to `DESPERATE_PULL` at a full need (above any place's ordinary score).
pub const DESPERATE_AT: i32 = 600;
/// `Config::no_gain`: how long (mind ticks, 4 felt minutes each: an hour) a thing can be gone for
/// with no step nearer and no easing of its need before it is doubted. [F] A way round a lake or a
/// river's bend, or a climb, takes a while to get nearer: long enough for those.
pub const NOGAIN_PATIENCE: u32 = 15;
/// `Config::no_gain`: how much the doubt grows each tick past that (per mille), its most, and how
/// much it falls each tick the thing isn't gone for: full in another hour, gone in about six. [F]
pub const NOGAIN_STEP: i32 = 60;
pub const NOGAIN_MAX: i32 = 900;
pub const NOGAIN_BACK: i32 = 10;
/// `Config::no_gain`: the most things kept (the least doubted, longest untouched go first).
pub const NOGAIN_KEEP: usize = 8;
/// `Config::no_gain`: how far a need must fall (per mille) to count as eased.
pub const NOGAIN_EASE: i32 = 30;
/// `Config::no_gain`: the id a desperate walk's target cell is weighed under, apart from every
/// entity's (the top bit set).
pub fn no_gain_cell(x: i32, y: i32) -> u32 { 1 << 31 | (x as u32 & 0x7fff) << 16 | (y as u32 & 0xffff) }
/// `Config::no_gain`: a thing gone for. `id` the entity; `best` how far it was at the last look
/// (cells, the larger axis); `need` my need for it when it last brought something (nearer than at
/// the look before, or the need eased), and `since` that tick; `last` the last tick it was
/// weighed; `doubt` per mille.
/// Bounds a file must keep (for `long::sound`): at most `NOGAIN_KEEP` of them; `doubt` in
/// `0..=NOGAIN_MAX`; `since` and `last` no later than the mind's own tick; `need` 0 or more, as
/// `Body::hunger` is (it can pass 1000, past the old cap: hold it to your `AMOUNT`); `best` a distance in cells, 0 or more. `id` is
/// an entity id, or a cell's (`no_gain_cell`), not a node.
#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq, Default)]
pub struct NoGain { pub id: u32, pub best: i32, pub need: i32, pub since: u32, pub last: u32, pub doubt: i32 }
pub const DESPERATE_PULL: i64 = 4000;
/// `Config::desperate_rest`: the desperate floor starts to yield to tiredness at this fatigue, and
/// is gone at `REST_YIELD_FULL` (an evening's drowsiness reaches 850 three hours after dusk, and
/// its cap of 900 twenty minutes later).
pub const REST_YIELD_FROM: i32 = 600;

/// Long-sims note 17 (12.47), **a new mind mechanism: disgust and guilt.** Set by the layer that
/// feeds the mind just before it thinks, and read back just after (transient: not hashed or saved;
/// off, the default, it changes nothing).
/// - `on`: the mechanism is in this mind; `season`: the senses say it is the fasting season.
/// - **Disgust** (`Mind::disgust`, in season only): the bad feeling the thought of food carries to
///   what is on the mind now: over food's associations that feel bad (`lval < 0`) to nodes on the
///   mind (in the workspace, or active past `OPTION_AT`), the link's weight times its bad feeling times how strongly its target is on the
///   mind. So it is felt only through such links, as strongly as they now are, and only while what
///   they lead to (for belief-fast2, a part of the day) is on the mind.
/// - **The eat rule reads it** (`choose`): food in reach is eaten only if hunger outweighs it
///   (`need - EAT_AT > disgust`), or the need is desperate (`DESPERATE_AT`, the mind's own bar for
///   "eat whatever answers it"), which always wins.
/// - **Guilt** (`Mind::guilt`): eating while disgust is felt stores an episode of food and what the
///   disgust came through, as strong as the disgust; the night's replay strengthens the links
///   between them as it does any episode's (one pending guilt episode per such set of nodes; a
///   second meal adds to it, up to 1000).
/// Out: `disgust` this think, and `outcome` (`FAST_*`).
///
/// Long-sims note 18 (12.48, `fast3`; on only with `v3`), **the same mechanism rebuilt**, labelled
/// as a new mind mechanism where it adds a rule:
/// - **The fasting time is a node in the mind** (`time`), cued by the layer that feeds the mind as
///   the light cues the parts of the day. In place of `season`, disgust is felt only while it is on
///   the mind (in the workspace, or active past `OPTION_AT`).
/// - **Disgust reads only the belief's own links** (food → `day`, the three daytime parts of the day).
/// - **Their feeling is learnable** (`Mind::replay`): replay moves it as it moves a feeling with an
///   anchored end, but only from an episode that holds the fasting time; one without it leaves
///   these links alone, weight and feeling. Guilt's episode holds it and feels worse than the
///   links do now (so it deepens them); the layer adds good episodes (a meal by day in the fasting
///   time, or a liked person seen eating then, with no harm following) that soften them.
/// - **Use out of the fasting time doesn't feed them** (`Mind::hebbian`): co-activation writes
///   them no weight unless the fasting time is on the mind.
/// Out (for measures): `time_act`, the node's activation at the think, and `time_sal`, its
/// salience if on the mind (else 0).
///
/// Long-sims note 19 (12.48, fix A, `fast4`; on only with `v3` and `v4`): out, `both`, a bit per
/// belief link (food → `day[b]`) whose two ideas were both on the mind at the think (each in the
/// workspace, or active past `OPTION_AT`), in the fasting time or out of it. The layer holds those
/// links that night rather than fading them (`bridge::fast3_after`, `bridge::fast3_night`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Fast { pub on: bool, pub season: bool, pub disgust: i32, pub outcome: u8,
    pub v3: bool, pub time: u32, pub day: [u32; 3], pub time_act: i32, pub time_sal: i32,
    pub v4: bool, pub both: u8 }
/// `Fast::outcome`: food in reach this think was refused for disgust; eaten with hunger
/// outweighing it; eaten because the need was desperate (hunger overrode it). 0: no food in reach
/// was weighed against disgust.
pub const FAST_REFUSED: u8 = 1;
pub const FAST_OUTWEIGHED: u8 = 2;
pub const FAST_DESPERATE: u8 = 3;
pub const REST_YIELD_FULL: i32 = 850;
/// `Config::stand_choice`: what standing up is worth, lying, for a flight or a fight (a braced
/// hold, a charge, a snap): the reflex's own act, so the most there is [U].
pub const STAND_DANGER: i32 = 1000;
/// ... and the least it is worth for any other goal that needs the body on its feet (a walk to a
/// place, to food in sight, to a carer); a need felt more strongly is worth that need [U].
pub const STAND_GOAL: i32 = 500;
/// ... and for nothing in particular (the mind chose to stay where it is): an awake body's own pull
/// to its feet, a preseeded drive, so a rested body doesn't lie about all day [U].
pub const STAND_IDLE: i32 = 300;
/// ... and what resting where it lies is worth, per mille of tiredness and pain together: under
/// 1000, so a body wanting something strongly always comes to stand, however tired; and under
/// `STAND_GOAL` up to a fatigue of 666, so a body no more than a day's tired gets up for any goal [U].
pub const REST_DOWN: i32 = 750;
/// Note 06 (`Config::lethal_wakes`): a need is close to killing when the body has fewer hours
/// than this before its lethal limit, at rest.
pub const LETHAL_HOURS: i32 = 24;
/// `Config::empty_memory`: at most this many sources are remembered as found empty (the oldest
/// is forgotten first).
pub const EMPTY_KEEP: usize = 64;

/// Lead notes 898e, f8h2 (`wayback`): the nights a mind expects, as `choose` reads them. A night's
/// value is how bad it is expected to be (the sum of the needs it is learnt to bring; 0 is a night
/// with no need felt). An option leaves the body at a spot after some ticks (a cell is a tick's
/// walk); its night is the best of `best` still reachable from there before dark with light in
/// hand (`left`: ticks of light left less the mind's learnt margin), else the night expected at
/// that spot (`known`, within a place's radius), else `unknown`. Nothing in it names a place.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Nights {
    /// The few best nights known: (place node, x, y, value).
    pub best: Vec<(u32, i32, i32, i32)>,
    /// Every place whose nights are known: (x, y, value).
    pub known: Vec<(i32, i32, i32)>,
    /// What a night at a place never slept at is expected to be.
    pub unknown: i32,
    /// Ticks of light left, less the margin kept in hand (negative: too late).
    pub left: i32,
    /// Ticks to the next think: what staying costs in light.
    pub gap: i32,
    /// The place the night last sent me toward, and the night it avoided then: held until I'm there,
    /// something beats it, or it is dark, so a few steps homeward don't make staying free again.
    pub hold: Option<(u32, i32)>,
    /// Set by `choose`: the place this think walks to for the night it avoids, and that gain.
    pub chosen: std::cell::Cell<Option<(u32, i32)>>,
}
/// `wayback`: once no good night is in reach, a spot this many ticks' walk away or less still
/// counts by its own nights; one further is a night out in the dark. [U]
pub const DARK_REACH: i32 = 3;
/// `wayback`: how much a night's value (the sum of needs it brings) counts in an option's score,
/// per mille: half, as `foresee`'s cue gave a need half its level. [U]
pub const NIGHT_W: i64 = 500;
impl Nights {
    /// The night an option that puts the body at (x, y) after `d` ticks leaves me with.
    /// (`d` ticks pass before the body is at (x, y); `walk` of them are walking there. Once no good
    /// night is in reach, a spot counts by its own nights only if it is minutes away (`DARK_REACH`):
    /// one further off is a night out in the dark, of what unknown places bring.)
    pub fn night_of(&self, x: i32, y: i32, d: i32, radius: i32) -> i32 { self.night_at(x, y, d, d, radius).0 }
    /// As `night_of`, and where that night is when it is one of `best` still in reach.
    pub fn night_at(&self, x: i32, y: i32, d: i32, walk: i32, radius: i32) -> (i32, Option<(i32, i32)>) {
        let budget = self.left - d;
        if budget >= 0 {
            if let Some(b) = self.best.iter().filter(|b| dist(b.1, b.2, x, y) <= budget).min_by_key(|b| (b.3, b.0)) { return (b.3, Some((b.1, b.2))); }
        }
        if walk > DARK_REACH { return (self.unknown, None); }
        (self.known.iter().filter(|k| (k.0 - x).abs().max((k.1 - y).abs()) <= radius).min_by_key(|k| (dist(k.0, k.1, x, y), k.2)).map_or(self.unknown, |k| k.2), None)
    }
}

/// Default `Config::walk_cost`: a place this many cells away counts half.
pub const WALK_COST: i32 = 120;

/// An individual's temperament: seeded per individual, and expressed as brain structure and
/// modulator parameters, never as a script.
#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub struct Temperament { pub reactivity: i32, pub aggression: i32 }
impl Temperament {
    pub const MEDIUM: Temperament = Temperament { reactivity: 500, aggression: 500 };
    /// From `hash(seed, individual, salt)`. Aggression is the mean of reactivity and its own roll.
    pub fn seeded(seed: u64, individual: u32) -> Temperament {
        let reactivity = (hash(seed, individual as u64, 1, 0x7e3f) % 1001) as i32;
        let own = (hash(seed, individual as u64, 2, 0x7e3f) % 1001) as i32;
        Temperament { reactivity, aggression: (reactivity + own) / 2 }
    }
    pub fn stress_gain(&self) -> i32 { 200 + self.reactivity * 6 / 5 }
    pub fn stress_cut(&self) -> i32 { 250 + self.reactivity * 7 / 10 }
}

/// Round 2 (9.6): a graded choice instead of a switch: the chance (per mille) of taking it at a
/// `margin` past its bar, rising linearly from 0 at `-span` through 500 at the bar to 1000 at
/// `+span`. Rolled from the mind's own hash.
pub fn graded(margin: i32, span: i32) -> i32 { (500 + margin as i64 * 500 / span.max(1) as i64).clamp(0, 1000) as i32 }
/// Round 2 (9.5): a chance `p` (per mille) per tick, as a chance over `dt` ticks: 1 − (1 − p)^dt.
pub fn per_ticks(p: i32, dt: u32) -> i32 { let mut q: i64 = 1_000_000; for _ in 0..dt { q = q * (1000 - p.clamp(0, 1000) as i64) / 1000; } (1000 - (q + 500) / 1000) as i32 }

/// The think parameters under stress: fewer hops and a smaller frontier.
pub fn stressed_params(base: &Params, stress: i32, t: &Temperament) -> Params { cut_params(base, stress as i64 * t.stress_cut() as i64 / 1000) }
/// The think parameters cut by `cut` (per mille, 950 the most): stress's cut, which stage 3 of
/// round 2 also uses for a mind set to think shallowly (`Mind::depth_cut`).
pub fn cut_params(base: &Params, cut: i64) -> Params {
    let mut p = *base;
    p.hops = (base.hops as i64 - (base.hops as i64 - 1) * cut / 950).max(1) as usize;
    p.frontier = (base.frontier as i64 * (1000 - cut * 85 / 100) / 1000).max(6) as usize;
    p
}

// ------------------------------------------------------------------------------------- species

/// The concepts every mind's machinery refers to (each species names its own nodes for them).
#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub struct Roles { pub hunger: u32, pub fatigue: u32, pub pain: u32, pub food: u32, pub danger: u32, pub rest: u32, pub anger: u32, pub loss: u32,
    /// The comfort a place can give (gated by need, `Config::comfort_gate`); `u32::MAX` if none.
    pub comfort: u32,
    /// Danger responses (stage 3); `None`: the fox's old reflex (flee or snap).
    pub resp: Option<Responses>,
    /// Stage 5: a second appetite (the village's people are hungry as well as thirsty). Its body
    /// state comes in as `Body::hunger2` and is injected into this node, as `hunger` is into
    /// `Roles::hunger`. Both drives share the one appetite modulator (`Mods::hunger` is the larger
    /// of the two), so which food thought runs to is set by which body node is active, not by the
    /// gain. `u32::MAX`: none (every earlier species).
    pub hunger2: u32,
    /// Stage 5: what the second appetite wants (the village's "food"); `u32::MAX`: none.
    pub food2: u32 }

/// A kind of thing a species can tell apart by its senses.
#[derive(Clone, Debug, Hash, PartialEq, Eq)]
pub struct KindInfo {
    pub name: &'static str,
    /// The concept a thing of this kind is an instance of.
    pub concept: u32,
    /// Fixed things that define a place (seeing one where no place is known teaches a place).
    pub landmark: bool,
    /// Can be eaten.
    pub edible: bool,
    /// Can be slept in.
    pub shelter: bool,
    /// A creature that can hurt (pain marks it as a source; it can be snapped at).
    pub creature: bool,
    /// A moving thing the mind keeps track of (a person): seen within `TRACK_NEAR` cells of where
    /// the mind last placed it, it is predicted, whatever the place.
    pub tracked: bool,
}

/// A tracked thing seen this close to where the mind last saw it is no surprise.
pub const TRACK_NEAR: i32 = 3;

/// What a mind's senses and body give it each tick.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Sense {
    pub tick: u32,
    pub seed: u64,
    pub body: Body,
    pub seen: Vec<Seen>,
    /// Activation a species' own senses add this tick, as (node, amount): what was heard or read,
    /// already grounded in this mind's own nodes. Empty for the fox.
    pub cues: Vec<(u32, i32)>,
    /// Stage 3: alarms heard this tick, located by ear: (the node of who cried, x, y).
    pub alarms: Vec<(u32, i32, i32)>,
    /// Habits stage C (12.14): people close enough to smell, and how dirty they smell (world id,
    /// level). Empty unless the world's smell is on; hashed only when not empty.
    pub smell: Vec<(u32, i32)>,
    /// `Config::forage`: what food in sight is worth and what eating paid (`Worth`). `None` from
    /// a layer that doesn't price food; hashed only when given; not kept in buffered senses.
    pub worth: Option<Worth>,
}
impl Hash for Sense {
    fn hash<H: Hasher>(&self, h: &mut H) {
        self.tick.hash(h); self.seed.hash(h); self.body.hash(h); self.seen.hash(h); self.cues.hash(h); self.alarms.hash(h);
        if !self.smell.is_empty() { self.smell.hash(h); }
        if let Some(w) = &self.worth { 0xbau8.hash(h); w.hash(h); }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Body { pub x: i32, pub y: i32, pub hunger: i32, pub pain: i32, pub asleep: bool,
    /// Time-of-day sleepiness (0..1000), the circadian half of the two-process model of sleep
    /// (Borbély 1982): fatigue is the larger of this and sleep pressure (the backlog). 0 for the fox.
    pub drowsy: i32,
    /// Stage 5: the second appetite (see `Roles::hunger2`); 0 for every earlier species.
    pub hunger2: i32 ,
    /// Habits S3 (12.8, review L1): the body's own rhythm levels (cold, lonely, dirty), sensed as
    /// hunger is; 0 without rhythms. Hashed only when not all 0, so earlier hashes stand.
    pub rh: [i32; 3],
    /// `Config::sleep_debt`: the body's true tiredness (0..1000), the homeostatic half of the
    /// two-process model (Borbely 1982): it rises while awake and falls while asleep, as the layer
    /// that feeds the mind counts it (WO26: its `awake` ticks, per mille of `SLEEP_DEBT_FULL`).
    /// `drowsy` stays the circadian half. 0 for every earlier layer. Hashed only when not 0, so
    /// earlier hashes stand; in checkpoints (the senses a mind buffers) only with `sleep_debt` on.
    pub debt: i32,
    /// `Config::stand_choice`: the body is lying on the ground (after a fall, or coming round from
    /// a faint), as the layer that feeds the mind reports it; standing is the mind's choice
    /// (`Action::GetUp`). `false` for every earlier layer. Hashed only when true, so earlier hashes
    /// stand; saved in checkpoints with `asleep` (as its second bit).
    pub lying: bool }
impl std::hash::Hash for Body {
    fn hash<H: Hasher>(&self, h: &mut H) {
        self.x.hash(h); self.y.hash(h); self.hunger.hash(h); self.pain.hash(h); self.asleep.hash(h); self.drowsy.hash(h); self.hunger2.hash(h);
        if self.rh != [0; 3] { self.rh.hash(h); }
        if self.debt != 0 { 0xdeu8.hash(h); self.debt.hash(h); }
        if self.lying { 0xd1u8.hash(h); }
    }
}
/// A kind index (`KindInfo`'s place in `Species::kinds`): two bytes, so a valley can hold more
/// than 242 people (`people::world::person_kind`). Hashed (`rng::StateHasher`) and saved (varints)
/// as the one-byte index was, so every earlier run is unchanged.
pub type KindIx = u16;
/// A thing in sight: its kind (an index into the species' kinds), where, whether it came closer.
#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub struct Seen { pub id: u32, pub kind: KindIx, pub x: i32, pub y: i32, pub approaching: bool, pub available: bool }

/// Sizes of the world as a species perceives it.
#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub struct Geometry { pub sight: i32, pub place_radius: i32, pub grid_w: i32, pub grid_h: i32 }

/// A species: its shared founding graph and what its mind's machinery needs to know about it.
#[derive(Clone)]
pub struct Species {
    pub base: Arc<Base>,
    pub roles: Roles,
    pub kinds: Arc<Vec<KindInfo>>,
    /// Founding places, then `spare_places` unlearnt slots.
    pub place_nodes: Vec<u32>,
    pub spare_places: usize,
    /// The anchor x of a place slot not yet learnt.
    pub unlearnt: i16,
    /// Near-link weight between places `d` cells apart.
    pub near_weight: fn(i32) -> i32,
    /// (entity id, node) of the things a mind is born knowing, and their kinds.
    pub entity_nodes: Vec<(u32, u32)>,
    pub entity_kinds: Vec<KindIx>,
    /// Founding expectations: (place index, kind) seen there (900).
    pub expect: Vec<(usize, KindIx)>,
    pub geo: Geometry,
    /// The founding links an individual's temperament sets: (from, to, type, weight).
    pub temperament: fn(&Roles, &Temperament) -> Vec<(u32, u32, u8, i32)>,
    /// Feelings a place the mind adds itself gets empty `feels` slots to (both ways).
    pub feelings: Vec<u32>,
}

// ------------------------------------------------------------------------------------- state

#[derive(Clone, Debug, Hash, PartialEq, Eq)]
pub struct Episode { pub tick: u32, pub place: Option<u32>, pub ws: Vec<(u32, i32)>, pub valence: i32, pub arousal: i32 }

/// What consolidation did: per tick, and in total.
#[derive(Clone, Copy, Debug, Default, Hash, PartialEq, Eq)]
pub struct Consol { pub last_units: i64, pub total_units: i64, pub idle_ticks: u32, pub replays: u32, pub moved: i64, pub lost: i64, pub forced: i64 }

/// (Cost only) episodes' link counts for `Mind::backlog`, valid for one store stamp
/// (`Store::topo_stamp`). Not part of a mind's state: never hashed or saved.
#[derive(Clone, Debug, Default)]
pub struct EpMemo(pub std::cell::RefCell<(Option<(u64, u64)>, Vec<EpLinks>)>);
#[derive(Clone, Debug)]
pub struct EpLinks { tick: u32, place: Option<u32>, ws: Vec<u32>, links: i64 }

/// An unresolved prediction error: an expected thing missing from a place.
#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub struct Puzzle { pub place: usize, pub kind: KindIx, pub strength: i32, pub since: u32 }

#[derive(Clone, Debug, Hash)]
pub struct Percept { pub entity: u32, pub kind: KindIx, pub x: i32, pub y: i32, pub place: Option<usize>, pub approaching: bool, pub node: u32, pub expected: i32, pub error: i32,
    /// Stage 4: how far it moved since last tick (cells), if it was seen last tick too; else 0.
    pub moved: i32 }

/// What a mind does this tick.
#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub enum Action {
    Stay,
    /// Walk one cell toward a point.
    WalkTo { x: i32, y: i32 },
    /// Run directly away from a point, `speed` cells a tick.
    Flee { from_x: i32, from_y: i32, speed: i32 },
    /// Stand and snap at a creature within two cells.
    Snap { entity: u32 },
    /// Eat from a thing within one cell.
    Eat { entity: u32 },
    Sleep,
    /// Stage 3. Stand one's ground facing a creature (braced).
    Hold { entity: u32 },
    /// Stage 3. Go still.
    Freeze,
    /// Stage 3. Cry out for help (the species' own layer turns it into a sound).
    Call,
    /// Stage 3. Close on a creature to fight it (a boar's charge, a person's advance).
    Charge { entity: u32, x: i32, y: i32 },
    /// `Config::stand_choice`: lying, get up onto the feet (the body answers: up, or it can't).
    GetUp,
    /// The hands (lead note q5f8): take some of a thing within one cell into one's hands or load
    /// (nuts from a tree, wood from a stand, water into a skin). No mind chooses it yet.
    Gather { entity: u32 },
    /// The hands: put what is in hand down at a thing within one cell (food in a larder, water in
    /// a store, wood on a hearth). No mind chooses it yet.
    PutDown { entity: u32 },
    /// Fire (lead note mqw1, piece 2): set a cold hearth within one cell alight, from the wood
    /// laid on it or in hand (the body answers whether it catches). No mind chooses it yet.
    Light { entity: u32 },
    /// Fire: feed a burning hearth within one cell with the wood in hand. No mind chooses it yet.
    Tend { entity: u32 },
}

/// `Config::stand_choice`: does this act need the body on its feet? A walk, a flight, a charge, a
/// braced hold, a snap, gathering and putting down do; eating what is in reach, sleeping, calling out, keeping still and
/// staying can be done lying. (A body's layer asks this too, to refuse the rest while lying.)
pub fn needs_standing(a: &Action) -> bool { matches!(a, Action::WalkTo { .. } | Action::Flee { .. } | Action::Charge { .. } | Action::Hold { .. } | Action::Snap { .. } | Action::Gather { .. } | Action::PutDown { .. } | Action::Light { .. } | Action::Tend { .. }) }

/// What happened in the mind this tick (kept for traces and tests). Hashed whole with the mind
/// (uax2): the next think reads it (`ws`, `percepts`, `absent`, `searching`, `action`), and a save
/// writes every field.
#[derive(Clone, Debug, Default, Hash)]
pub struct Report {
    pub ws: Vec<u32>,
    pub hops: Vec<Hop>,
    pub percepts: Vec<Percept>,
    pub inject: Vec<(u32, i32)>,
    pub scores: Vec<(u32, i32, i32)>,
    pub action: Option<Action>,
    pub why: String,
    /// (Review D, H1; a measure) `think::Activation::lead_at` of the last think.
    /// Stage E (12.21; a measure) the last think acted on what was already active (no hops).
    /// (Review E, H1; measures) the glance's gates (bits, see `step`), whether a glance was due, and the leading place's lead over the next after hop 1 (per mille of the next; `i32::MAX` with no other place; −1 none).
    pub gate: u8, pub glance_on: bool, pub glance_ratio: i32,
    pub skipped: bool,
    pub lead_at: u32,
    pub hops_run: u32,
    pub frontier_cap: usize,
    pub visits: u32,
    pub absent: Vec<(usize, KindIx, i32)>,
    pub learnt: Vec<u32>,
    pub backlog: i64,
    pub consolidated: i64,
    pub searching: bool,
    /// Stage 3 of round 2: after a think that took in buffered ticks, the entities in sight now
    /// (the percepts also hold things merged in from the buffer, where last seen). Empty: every
    /// percept is in sight now.
    pub in_sight: Vec<u32>,
    /// Round 2, stage 4: the offered procedure that won choice (its node), and the contest: the
    /// best offer's score against the best place's (with their margins), when anything was offered.
    pub option: Option<u32>,
    pub contest: Option<(i32, i32)>,
}
impl Report {
    /// Is this percept of something in sight now (not merged in from the ticks between thinks)?
    pub fn now(&self, p: &Percept) -> bool { self.in_sight.is_empty() || self.in_sight.contains(&p.entity) }
}

#[derive(Clone, Debug)]
pub struct Mind<S: Store = Runtime> {
    pub store: S,
    /// Who this mind is (seeds its own nodes' keys).
    pub who: u64,
    pub st: Parked,
    pub mods: Mods,
    pub params: Params,
    pub cfg: Config,
    pub roles: Roles,
    pub kinds: Arc<Vec<KindInfo>>,
    pub geo: Geometry,
    pub unlearnt: i16,
    pub spare_places: usize,
    pub near_weight: fn(i32) -> i32,
    pub place_nodes: Vec<u32>,
    pub entity_nodes: Vec<(u32, u32)>,
    pub entity_kinds: Vec<KindIx>,
    /// Per place, per key (kind × approaching): how much the mind expects to see it there.
    pub expect: Vec<Row>,
    pub episodes: Vec<Episode>,
    pub goal: Option<u32>,
    pub flee_left: i32,
    pub flee_from: (i32, i32),
    pub prev_pain: i32,
    pub trace: bool,
    pub last: Report,
    pub learn: bool,
    pub pin_arousal: Option<i32>,
    pub pin_mood: Option<i32>,
    pub skip_sleep: bool,
    pub temperament: Temperament,
    pub idle_consolidation: bool,
    pub consol: Consol,
    pub puzzle: Option<Puzzle>,
    pub search_wp: Option<(i32, i32)>,
    pub search_n: u32,
    pub napping: bool,
    /// `Config::sleep_pace`: what the body felt at the last think (drowsiness, appetite, cold), so
    /// a paced nap can tell when one of them crosses a waking threshold between thinks. Not saved,
    /// and hashed only with the pace on.
    pub nap_last: [i32; 3],
    /// `Config::sleep_debt`: ticks of eating since the appetite last fell (`eat_nogain`), and the
    /// appetite at the last think (`nogain_last`), so the mind learns that eating doesn't help now.
    /// Saved only with `sleep_debt` on (`long::ck`), and hashed only then.
    pub eat_nogain: u32,
    pub nogain_last: i32,
    /// `Config::forage`: the rate of feeding the mind expects (in `Worth`'s unit), learnt from
    /// what eating yields (`learn_rate`), and whether it has fed yet (its first meal sets it).
    /// Not in `Ck for Mind` (as `eat_nogain`): a layer that turns `forage` on saves them with
    /// `long::ck::forage_ck`; hashed only with `forage` on.
    pub forage_rate: i64,
    pub forage_fed: bool,
    /// `Config::forage`, the last think's verdict, for the layer: the food in sight it found worth
    /// its expectation, the best by worth (`None`: none was, or the think didn't weigh food).
    /// Not saved or hashed (set afresh at every think).
    pub forage_pick: Option<u32>,
    /// `Config::new_ground`: what it keeps of the grounds it knows (saved by the layer that turns it
    /// on, `long::ck::ground_ck`), and the best walk found at this think.
    pub ground: crate::ground::Grounds,
    pub ground_pick: Option<(i32, i32)>,
    /// `Config::quarter`: the leg it walks and the last few (saved by the layer that turns it on, `long::ck::legs_ck`).
    pub legs: crate::quarter::Legs,
    /// `Config::fright`: what is held ready, a flight, and how wary it still is (saved by the layer that turns it on, `fright::fright_ck`).
    pub fear: crate::fright::Fear,
    /// `Config::memo`: the memory (saved by the layer that turns it on, `memo::memo_ck`) and the
    /// species' priors (set by the layer; not saved). Hashed under `0x016e` when on.
    pub memo: crate::memo::Memo,
    pub memo_priors: std::sync::Arc<crate::memo::Priors>,
    /// (`walkcell`, read by the wild bridge) after a think whose act is a walk to a desperate
    /// floor's target: the need's object (its concept, `Roles::food` or `food2`) the walk is for.
    /// Not saved or hashed (set afresh at every think).
    pub walk_for: Option<u32>,
    /// Learnt volatility per kind (0..1000).
    pub volatility: Vec<i16>,
    pub feelings: Vec<u32>,
    /// Nodes from this id on were learnt in the mind's life (not founding): links touching them
    /// can fade (`Config::own_fade`).
    pub young_from: u32,
    /// Nights slept (seeds the rounding of forgetting). With `Config::night_fade`, whole nights'
    /// worth of time slept, not calls of `night`.
    pub nights: u32,
    /// `Config::night_fade`: the senses' tick at the last `night` that slept (`None` before the
    /// first), and the ticks counted since the last whole night's worth (under `day`). Saved and
    /// hashed only with `night_fade` on.
    pub night_at: Option<u32>,
    pub night_part: u32,
    /// Stage 3: intent, alarm, the response under way.
    pub held: Held,
    /// Stage 3: this species closes on what it fights (a boar charges); others only snap in reach.
    pub charges: bool,
    /// Stage 4: a held plan's predictions of where others will be (hashed only when in use).
    pub plan: PlanState,
    /// Stage 5: the nodes the second appetite answers (derived each step from what the mind
    /// knows; a cache, not hashed).
    pub food2: Vec<u32>,
    /// Stage 5 (`Config::habituate`): how familiar each kind of moving thing is, wherever it is
    /// seen (0..1000; hashed only when habituation is on).
    pub familiar: Vec<i16>,
    /// Stage 5: nodes of intents that are over (a hunt's plan once the hunt has ended): their
    /// links fade at `SPENT_FADE` a night, faster than facts, and go below `PRUNE_BELOW`. Hashed
    /// only when non-empty.
    pub spent: Vec<u32>,
    /// Stage 5 (`Config::prune_places`): per place, the last night it was in sight.
    pub place_seen: Vec<u32>,
    /// Stage 5: places retired and links removed by pruning, in total.
    pub pruned: (u32, u32),
    /// Round 2 (9.5): think every this many ticks (1: every tick). Between thinks the body goes on
    /// with what was chosen, the reflexes run (`Mind::reflex`), senses are buffered, and the mind
    /// does only its upkeep. `phase` staggers minds; `last_think` dates the last think, so a think
    /// integrates the ticks since (`dt`).
    pub every: u32,
    pub phase: u32,
    pub last_think: Option<u32>,
    /// What was sensed on the ticks since the last think (taken in at the next).
    pub buffered: Vec<Sense>,
    /// The action chosen at the last think, which the body goes on with between thinks.
    pub cont: Option<Action>,
    /// Ticks this step integrates (1 when thinking every tick). Transient, not hashed.
    pub dt: u32,
    /// Round 2 (9.4): summed prediction error since the last sleep (sets the share sleep keeps).
    pub day_novelty: i64,
    /// Round 2 (9.4): nodes that stand for other individuals (sorted), and the concepts whose links
    /// from them are feelings about them (trust, a debt, an ally). With `Config::protect_social`,
    /// day learning and consolidation leave these alone.
    pub social: Vec<u32>,
    pub rel_to: Vec<u32>,
    /// Round 2 (9.8): dormant nodes (cold storage), and how many went cold and came back in total.
    pub cold: Vec<Dormant>,
    pub dormancy: (u32, u32),
    /// Round 2 (9.8): nodes the mind has a word for (a person's landmarks), sorted: they never go
    /// dormant (the word keeps them).
    pub named: Vec<u32>,
    /// Habits stage D (12.20; review D, M4): habit nodes stored, not weakened (sorted): the night
    /// neither fades nor prunes their links out, and they never go dormant (their dormancy is their
    /// access weight, `bighabit`). Empty unless `S5Config::stored`.
    pub stored_nodes: Vec<u32>,
    /// Habits stage E (12.21): the body's needs as cued at the last think that was thought through
    /// (node, cue), sorted. A need risen by `BODY_STEP` since is a change inside: think again.
    pub glance_body: Vec<(u32, i32)>,
    /// Round 2, stage 3: think shallowly, every think cut as stress of this cut would cut it (per
    /// mille; 0: full depth). Hashed only when set.
    pub depth_cut: i32,
    /// Round 2, stage 3: the small brain (`habit`), when on. Hashed only when on.
    pub small: Option<Box<crate::small::Small>>,
    /// Round 2, stage 3: a candidate rate rule, "every tick while engaged": a mind holding an intent
    /// (a plan, a pursuit) thinks every tick whatever its `every`. Read only from the mind's own
    /// state, so peers agree. Hashed only when on.
    pub full_when_engaged: bool,
    /// Round 2, stage 4 (9.1): the procedures a layer offers to choice, the one running, and
    /// whether a procedure has reported back (which makes a think due). Hashed only when in use.
    pub procs: ProcState,
    /// Habits S1 (review finding 4): work a layer around the mind did for it since its last think
    /// (habit fuel, one fuel about one link read), charged to the think's budget so idle
    /// consolidation gets that much less; at night, to sleep's budget. 0 for every mind without
    /// such a layer. Hashed only when non-zero.
    pub charged: i64,
    /// Long sims, note 04 (`Config::empty_memory`): sources of an appetite's kind found empty
    /// (kind, x, y in the mind's map), oldest first, until seen with something again. Hashed only
    /// when non-empty.
    pub found_empty: Vec<(KindIx, i32, i32)>,
    /// Long sims, note 05: what the senses can and can't judge this think (set by the layer that
    /// feeds the mind just before it thinks, and cleared after; read only with
    /// `Config::judge_by_sight` or `dark_no_evidence`). Transient: not hashed or saved.
    pub seeing: Seeing,
    /// Lead note 85v4 (`herewalk`, set by the layer that feeds the mind just before it thinks, and
    /// cleared after): the cells of its map where the body already stands at something, by the
    /// world's own test. A place there counts as the place it is at, as `Config::own_cell` counts
    /// its own cell: a walk there is no walk. Transient: not hashed or saved.
    pub here_cells: Vec<(i32, i32)>,
    /// (`Config::felt_things`, set by the layer that feeds the mind just before it thinks, and
    /// cleared after) the things (entity ids) the body already stands at, by the world's own test.
    /// Transient: not hashed or saved.
    pub here_things: Vec<u32>,
    /// Lead notes 898e, f8h2 (`wayback`, set by the layer that feeds the mind just before it thinks,
    /// and cleared after): the nights this mind has learnt to expect, for weighing what an option
    /// leaves me with tonight (`Nights`). Transient: not hashed or saved; its source is.
    pub tonight: Option<Nights>,
    /// (`Config::felt_things`, read by the wild bridge) after a think whose act is a walk to a thing
    /// in sight: that thing (entity id), so the walk ends at it and not at another thing in its
    /// cell. Not saved or hashed (set afresh at every think).
    pub walk_thing: Option<u32>,
    /// Long sims, note 06 (`Config::lethal_wakes`): how many hours this body has before its
    /// nearest lethal limit at rest (thirst, starvation, cold), as its senses tell it (set by the
    /// layer that feeds the mind just before it thinks). Transient: not hashed or saved.
    pub life_h: u16,
    /// Long-sims note 17 (`Fast`): disgust and guilt, set by the layer that feeds the mind just
    /// before it thinks and read back after. Transient: not hashed or saved.
    pub fast: Fast,
    /// (Cost only) `backlog`'s memo; not state.
    pub ep_memo: EpMemo,
    /// (`Config::place_cap_hard`) Where the body stood at the last think: the place underfoot is
    /// kept when room is made. Transient: not hashed or saved.
    pub at: Option<(i32, i32)>,
    /// (`Config::keep_seen`) The places where the things in this look are put, while the look
    /// teaches new ones; empty otherwise. Transient: not hashed or saved.
    pub in_look: Vec<usize>,
    /// `Config::empty_fade`: for each note in `found_empty` (same order), the tick it was made or
    /// last renewed and the season band then. Kept in step with `found_empty` always; hashed and
    /// saved only with `empty_fade` on.
    pub empty_at: Vec<(u32, u8)>,
    /// `Config::empty_fade`: the learnt half-life (ticks) of a note, per appetite (0 none yet:
    /// the seeded guess).
    pub fade_h: [u32; 2],
    /// `Config::empty_fade`: the season band the layer gives (255: none), and the tick of the
    /// last `note_empties`. Transient (set each think): not hashed or saved.
    pub season: u8,
    pub fade_now: u32,
    /// `Config::empty_fade`, by kind (for animals, WO26): a note's half-life (ticks) for each object
    /// kind, indexed by kind; empty (the default, people's) or 0 for a kind: the appetite's
    /// (`fade_h`, else the seed). Set by the layer as a seed and then learnt per kind from the
    /// mind's own sightings, as `fade_h` is (`fade_learn`); `u32::MAX` is never: a note of that kind
    /// keeps its doubt and isn't learnt (a carcass found empty stays empty). Hashed under `0xdb`
    /// only when not empty; not saved by `long::ck` (the layer saves or sets it).
    pub fade_kind: Vec<u32>,
    /// `Config::sight_empty`: for each note in `found_empty` (same order), how much of the spot
    /// the look that made it covered (per mille; 1000 a thing seen holding nothing). Kept in step
    /// with `found_empty` always; hashed (under `0xef`) and saved only with the part on.
    pub empty_w: Vec<u16>,
    /// `Config::no_gain`: the things gone for lately, with what came of it (`NoGain`). Empty
    /// without the part; hashed and saved with it.
    pub no_gain: Vec<NoGain>,
}

/// `Seeing::covers`: half a cell's diagonal, in thousandths of a cell.
pub const CELL_SLACK: i64 = 707;
/// Long sims, note 05 (12.42): what seeing can judge now. `sight`: how far I can see now, in
/// thousandths of a cell (daylight sight shrinking with the light; 0 in the dark); `unclear`:
/// the ids of things in sight whose contents can't be made out from here (sorted).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Seeing { pub sight: i32, pub unclear: Vec<u32> }
impl Seeing {
    /// Is a spot `d2` square cells away within the sight I have now? A spot in my map is a cell,
    /// so it may lie up to `CELL_SLACK` thousandths of a cell further off than its centre: the
    /// whole of it must be in sight (in the dark, not even my own cell is).
    pub fn covers(&self, d2: i32) -> bool { self.sight > 0 && (((d2.max(0) as u64) * 1_000_000).isqrt() as i64 + CELL_SLACK) <= self.sight as i64 }
    pub fn unclear(&self, id: u32) -> bool { self.unclear.binary_search(&id).is_ok() }
}

/// Round 2, stage 4 (9.1): **a procedure is an option in choice.** A layer around the mind (the
/// hunting layer) offers each procedure it could enter or continue as an `Offer`: the node it is
/// about (a held plan) and where it leads. `choose` scores it as it scores a place, by how active
/// the node is (lifted by the held intent's focus) times how it feels, discounted by distance, and
/// the one running keeps the same margin a goal on the way does (commitment). It wins only if it
/// beats the best place; thirst, food, rest or fear can beat it, and then the mind leaves it.
#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub struct Offer { pub node: u32, pub x: i32, pub y: i32 }
#[derive(Clone, Debug, Default, Hash, PartialEq, Eq)]
pub struct ProcState {
    pub offers: Vec<Offer>,
    /// The offer chosen last (its node): it keeps the margin.
    pub running: Option<u32>,
    /// A procedure reported back (arrived, lost its target, its plan broke): think now.
    pub wake: bool,
    /// (Review sensitivity) no context injection for the running procedure.
    pub no_context: bool,
}

/// What a mind expects at one place, per key (kind × approaching): a row of `width` values, held
/// sparse (R4 S3). Almost every value is 0 (each person slot is a kind), so only the others are
/// kept, sorted by key, and a value back at 0 is dropped (one state, one form). Reads, hashing and
/// checkpoints see the dense row: a key not held reads 0.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Row { width: u16, e: Vec<(u16, i16)> }
static ZERO: i16 = 0;
impl Row {
    pub fn zeros(width: usize) -> Row { Row { width: u16::try_from(width).expect("an expectation row's width fits u16"), e: vec![] } }
    /// The dense length.
    pub fn len(&self) -> usize { self.width as usize }
    pub fn is_empty(&self) -> bool { self.width == 0 }
    /// Values held (not 0).
    pub fn held(&self) -> usize { self.e.len() }
    /// As a slice's `get`: `None` past the row's width.
    pub fn get(&self, k: usize) -> Option<&i16> {
        if k >= self.len() { return None; }
        Some(match self.e.binary_search_by_key(&(k as u16), |x| x.0) { Ok(i) => &self.e[i].1, Err(_) => &ZERO })
    }
    pub fn set(&mut self, k: usize, v: i16) {
        assert!(k < self.len(), "an expectation key past the row");
        match (self.e.binary_search_by_key(&(k as u16), |x| x.0), v) {
            (Ok(i), 0) => { self.e.remove(i); }
            (Ok(i), v) => self.e[i].1 = v,
            (Err(_), 0) => {}
            (Err(i), v) => self.e.insert(i, (k as u16, v)),
        }
    }
    /// Every value to 0.
    pub fn clear(&mut self) { self.e.clear(); }
    /// The dense values, in key order.
    pub fn iter(&self) -> impl Iterator<Item = &i16> + '_ { (0..self.len()).map(move |k| &self[k]) }
    /// Apply `f` to every value; `f(0)` must be 0 (it is checked), so only held values are visited.
    pub fn map(&mut self, mut f: impl FnMut(usize, i16) -> i16) {
        self.e.retain_mut(|x| { x.1 = f(x.0 as usize, x.1); x.1 != 0 });
    }
    /// Does `f` hold for any value (zeros included, as the dense row would be read)?
    pub fn any(&self, f: impl Fn(i16) -> bool) -> bool { self.e.iter().any(|x| f(x.1)) || (self.e.len() < self.len() && f(0)) }
    pub fn shrink(&mut self) { self.e.shrink_to_fit(); }
    pub fn bytes(&self) -> usize { 2 + self.e.len() * 4 }
}
impl std::ops::Index<usize> for Row {
    type Output = i16;
    fn index(&self, k: usize) -> &i16 { self.get(k).expect("an expectation key past the row") }
}
impl Hash for Row {
    // As `Vec<i16>` hashes: its length, then its values' bytes in one write.
    fn hash<H: Hasher>(&self, h: &mut H) {
        h.write_usize(self.len());
        let mut b = vec![0u8; self.len() * 2];
        for &(k, v) in &self.e { b[k as usize * 2..k as usize * 2 + 2].copy_from_slice(&v.to_ne_bytes()); }
        h.write(&b);
    }
}

/// Round 2 (9.8): a node in cold storage: everything that tied it into the graph, kept so a cue
/// can bring it back. It costs storage and no runtime: no links, no anchor, nothing to perceive.
///
/// R4 L2: what is only read when it wakes (its valence, expectations, entity record and links) is
/// held as one varint blob (`Cold`); the node, anchor, place index and night stay plain, for the
/// searches that never wake it. The values, their order and the hash are as the plain record's.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Dormant {
    pub node: u32,
    pub anchor: Option<Anchor>,
    /// Its place index, if it is a place.
    pub place: Option<u32>,
    /// The night it went cold.
    pub since: u32,
    blob: Box<[u8]>,
}
/// A dormant node's record unpacked (`Dormant::thaw`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Cold {
    pub val: i16,
    /// Its expectations, if it is a place.
    pub expect: Row,
    /// Its entity record (id, kind), if it stood for a thing.
    pub entity: Option<(u32, KindIx)>,
    /// Links from it and links into it: (other node, type, slow weight, link valence), in order.
    pub out: Vec<(u32, u8, i16, i16)>,
    pub inl: Vec<(u32, u8, i16, i16)>,
}
fn put_v(b: &mut Vec<u8>, x: i64) { let mut z = ((x << 1) ^ (x >> 63)) as u64; loop { let c = (z & 127) as u8; z >>= 7; if z == 0 { b.push(c); break; } b.push(c | 128); } }
fn get_v(b: &[u8], i: &mut usize) -> i64 { let (mut z, mut sh) = (0u64, 0); loop { let c = b[*i]; *i += 1; z |= ((c & 127) as u64) << sh; sh += 7; if c < 128 { break; } } (z >> 1) as i64 ^ -((z & 1) as i64) }
impl Dormant {
    pub fn new(node: u32, anchor: Option<Anchor>, place: Option<u32>, since: u32, c: &Cold) -> Dormant {
        let mut b = vec![];
        put_v(&mut b, c.val as i64);
        // Expectations: width, then (key gap, value) for each held value.
        put_v(&mut b, c.expect.len() as i64); put_v(&mut b, c.expect.held() as i64);
        let mut prev = 0i64;
        for k in 0..c.expect.len() { let v = c.expect[k]; if v != 0 { put_v(&mut b, k as i64 - prev); put_v(&mut b, v as i64); prev = k as i64; } }
        match c.entity { None => put_v(&mut b, 0), Some((id, k)) => { put_v(&mut b, 1); put_v(&mut b, id as i64); put_v(&mut b, k as i64); } }
        // Links: count, then each as (gap from the last other node, from the node itself first;
        // type; weight; valence). Distance links among neighbouring places have small gaps.
        for l in [&c.out, &c.inl] {
            put_v(&mut b, l.len() as i64);
            let mut prev = node as i64;
            for &(o, ty, w, lv) in l.iter() { put_v(&mut b, o as i64 - prev); prev = o as i64; put_v(&mut b, ty as i64); put_v(&mut b, w as i64); put_v(&mut b, lv as i64); }
        }
        Dormant { node, anchor, place, since, blob: b.into_boxed_slice() }
    }
    /// Its record, unpacked.
    pub fn thaw(&self) -> Cold {
        let (b, mut i) = (&self.blob[..], 0usize);
        let val = get_v(b, &mut i) as i16;
        let width = get_v(b, &mut i) as usize; let held = get_v(b, &mut i) as usize;
        let mut expect = Row::zeros(width);
        let mut k = 0i64;
        for _ in 0..held { k += get_v(b, &mut i); let v = get_v(b, &mut i) as i16; expect.set(k as usize, v); }
        let entity = match get_v(b, &mut i) { 0 => None, _ => { let id = get_v(b, &mut i) as u32; let k = get_v(b, &mut i) as KindIx; Some((id, k)) } };
        let mut ls = [vec![], vec![]];
        for l in ls.iter_mut() {
            let n = get_v(b, &mut i) as usize;
            l.reserve_exact(n);
            let mut prev = self.node as i64;
            for _ in 0..n { prev += get_v(b, &mut i); let ty = get_v(b, &mut i) as u8; let w = get_v(b, &mut i) as i16; let lv = get_v(b, &mut i) as i16; l.push((prev as u32, ty, w, lv)); }
        }
        let [out, inl] = ls;
        Cold { val, expect, entity, out, inl }
    }
    /// Bytes as held: the plain part and the blob.
    pub fn bytes(&self) -> usize { 4 + 12 + 8 + 4 + 16 + self.blob.len() }
    pub fn blob_len(&self) -> usize { self.blob.len() }
}
impl Hash for Dormant {
    // As the plain record hashed, field by field.
    fn hash<H: Hasher>(&self, h: &mut H) {
        let c = self.thaw();
        self.node.hash(h); self.anchor.hash(h); c.val.hash(h); self.place.hash(h); c.expect.hash(h); c.entity.hash(h); c.out.hash(h); c.inl.hash(h); self.since.hash(h);
    }
}

impl<S: Store> Hash for Mind<S> {
    fn hash<H: Hasher>(&self, h: &mut H) {
        self.temperament.hash(h); self.store.hash_into(h); self.st.hash(h); self.mods.hash(h);
        self.expect.hash(h); self.episodes.hash(h); self.goal.hash(h); self.flee_left.hash(h); self.flee_from.hash(h); self.prev_pain.hash(h);
        self.consol.hash(h); self.puzzle.hash(h); self.search_wp.hash(h); self.search_n.hash(h); self.napping.hash(h); self.volatility.hash(h);
        // Settings too: two minds that would behave differently next tick must not hash alike.
        self.cfg.hash(h); self.params.hash(h); self.learn.hash(h); self.skip_sleep.hash(h); self.pin_arousal.hash(h); self.pin_mood.hash(h); self.idle_consolidation.hash(h);
        self.place_nodes.hash(h); self.entity_nodes.hash(h);
        // (uax2: the last think's report, which the next think reads and a save brings back; not
        // while checking a file written before it was hashed, `hashed_as_before_report`.)
        let before = HASH_BEFORE_REPORT.with(|c| c.get());
        if !before { self.last.hash(h); }
        // (Kinds one by one, as the bytes they were: a `[u16]` would hash as its raw bytes.)
        h.write_usize(self.entity_kinds.len()); for &k in &self.entity_kinds { h.write_u16(k); }
        self.young_from.hash(h); self.nights.hash(h); self.held.hash(h); self.charges.hash(h);
        if self.plan != PlanState::default() { self.plan.hash(h); }
        if self.cfg.habituate { self.familiar.hash(h); }
        if self.cfg.sleep_pace.is_some() { self.nap_last.hash(h); }
        if self.cfg.sleep_debt { self.eat_nogain.hash(h); self.nogain_last.hash(h); }
        if self.cfg.forage.is_some() { self.forage_rate.hash(h); self.forage_fed.hash(h); }
        if self.cfg.night_fade.is_some() { self.night_at.hash(h); self.night_part.hash(h); }
        if self.cfg.new_ground.is_some() { 0x0182u16.hash(h); self.ground.hash(h); }
        if self.cfg.quarter.is_some() { 0x0184u16.hash(h); self.legs.hash(h); }
        if self.cfg.fright.is_some() { 0x0188u16.hash(h); self.fear.hash(h); }
        if self.cfg.memo.is_some() { 0x016eu16.hash(h); self.memo.hash(h); self.memo_priors.hash(h); }
        if !self.spent.is_empty() { self.spent.hash(h); }
        if self.cfg.prune_places { self.place_seen.hash(h); self.pruned.hash(h); }
        // Round 2's state, where it is in use.
        if self.every > 1 { self.every.hash(h); self.phase.hash(h); self.last_think.hash(h); self.cont.hash(h); }
        if self.depth_cut != 0 { 0xdc_u8.hash(h); self.depth_cut.hash(h); }
        if let Some(sm) = &self.small { 0x5b_u8.hash(h); sm.hash(h); }
        if self.full_when_engaged { 0x6e_u8.hash(h); }
        if self.procs != ProcState::default() { 0x9c_u8.hash(h); self.procs.hash(h); }
        if self.charged != 0 { 0x9d_u8.hash(h); self.charged.hash(h); }
        if !self.found_empty.is_empty() { 0xe0_u8.hash(h); self.found_empty.hash(h); }
        if self.cfg.empty_fade.is_some() { 0xdb_u8.hash(h); self.empty_at.hash(h); self.fade_h.hash(h); if !self.fade_kind.is_empty() { self.fade_kind.hash(h); } if !before { self.fade_now.hash(h); } }
        if self.cfg.sight_empty { 0xef_u8.hash(h); self.empty_w.hash(h); }
        if self.cfg.no_gain && !self.no_gain.is_empty() { 0x017bu16.hash(h); self.no_gain.hash(h); }
        if !self.buffered.is_empty() { self.buffered.hash(h); }
        if self.cfg.novelty_keep { self.day_novelty.hash(h); }
        if !self.social.is_empty() { self.social.hash(h); self.rel_to.hash(h); }
        if !self.cold.is_empty() || self.dormancy != (0, 0) { self.cold.hash(h); self.dormancy.hash(h); }
        if !self.named.is_empty() { self.named.hash(h); }
        if !self.stored_nodes.is_empty() { 0x5du8.hash(h); self.stored_nodes.hash(h); }
        if !self.glance_body.is_empty() { 0x5eu8.hash(h); self.glance_body.hash(h); }
        if self.cfg.dormancy && self.place_seen.len() > 0 && !self.cfg.prune_places { self.place_seen.hash(h); }
    }
}

/// The goal on the way, unless it is underfoot.
fn goal_of(goal: Option<u32>, here: Option<u32>) -> Option<u32> { match goal { Some(g) if Some(g) == here => None, g => g } }

/// Expectation key: kind × (approaching or not).
#[inline] pub fn key(kind: KindIx, approaching: bool) -> usize { kind as usize * 2 + approaching as usize }
#[inline] pub fn d2(ax: i32, ay: i32, bx: i32, by: i32) -> i32 { (ax - bx) * (ax - bx) + (ay - by) * (ay - by) }
#[inline] pub fn dist(ax: i32, ay: i32, bx: i32, by: i32) -> i32 { (d2(ax, ay, bx, by) as u32).isqrt() as i32 }

impl Mind<Runtime> {
    /// A new mind of a species, on the runtime form: the shared base, an overlay holding only the
    /// founding links its temperament changes.
    pub fn new(sp: &Species, temperament: Temperament, who: u64) -> Mind<Runtime> {
        let mut store = Runtime::new(sp.base.clone());
        for (u, v, ty, w) in (sp.temperament)(&sp.roles, &temperament) {
            let k = store.find(u, v, ty).expect("temperament link in the base");
            // Founding knowledge is held at the base's precision (steps of 4), so an individual's
            // temperament links are stored the same way; it differs only where that differs.
            store.set_slow(k, crate::store::quant_w(w as i16));
        }
        Mind::with_store(sp, store, temperament, who)
    }
    /// The inspectable form of this mind (every other part of it unchanged).
    pub fn expand(&self) -> Mind<Expanded> { self.map_store(self.store.expand()) }
}
impl Mind<Expanded> {
    pub fn compile(&self, base: &Arc<Base>) -> Mind<Runtime> { self.map_store(self.store.compile(base)) }
}

impl<S: Store> Mind<S> {
    pub fn with_store(sp: &Species, store: S, temperament: Temperament, who: u64) -> Mind<S> {
        let nk = sp.kinds.len();
        let mut m = Mind {
            store, who, st: Parked::default(), mods: Mods::default(), params: Params::default(), cfg: Config::default(), roles: sp.roles, kinds: sp.kinds.clone(),
            geo: sp.geo, unlearnt: sp.unlearnt, spare_places: sp.spare_places, near_weight: sp.near_weight,
            place_nodes: sp.place_nodes.clone(), entity_nodes: sp.entity_nodes.clone(), entity_kinds: sp.entity_kinds.clone(),
            expect: vec![Row::zeros(nk * 2); sp.place_nodes.len()], episodes: vec![], goal: None, flee_left: 0, flee_from: (0, 0), prev_pain: 0,
            trace: false, last: Report::default(), learn: true, pin_arousal: None, pin_mood: None, skip_sleep: false, temperament,
            idle_consolidation: true, consol: Consol::default(), puzzle: None, search_wp: None, search_n: 0, napping: false, nap_last: [0; 3], eat_nogain: 0, nogain_last: 0, forage_rate: 0, forage_fed: false, forage_pick: None, ground: Default::default(), legs: Default::default(), fear: Default::default(), ground_pick: None, memo: Default::default(), memo_priors: Default::default(), walk_for: None, volatility: vec![0; nk],
            feelings: sp.feelings.clone(), young_from: 0, nights: 0, night_at: None, night_part: 0, held: Held::default(), charges: false, plan: PlanState::default(), food2: vec![], familiar: vec![0; nk], spent: vec![], place_seen: vec![], pruned: (0, 0),
            every: 1, phase: 0, last_think: None, buffered: vec![], cont: None, dt: 1, day_novelty: 0, social: vec![], rel_to: vec![], cold: vec![], dormancy: (0, 0), named: vec![], stored_nodes: vec![], glance_body: vec![], depth_cut: 0, small: None, full_when_engaged: false, procs: ProcState::default(), charged: 0, found_empty: vec![], seeing: Seeing::default(), here_cells: vec![], here_things: vec![], tonight: None, walk_thing: None, life_h: u16::MAX, fast: Fast::default(), ep_memo: EpMemo::default(), at: None, in_look: vec![], empty_at: vec![], fade_h: [0; 2], season: u8::MAX, fade_now: 0, fade_kind: vec![], empty_w: vec![], no_gain: vec![],
        };
        m.young_from = m.store.len() as u32;
        m.store.set_near(Some(sp.near_weight));
        for &(pi, k) in &sp.expect { m.expect[pi].set(key(k, false), 900); }
        m
    }
    /// Stage 5: habituation (`Config::habituate`): each kind of moving thing seen this tick grows
    /// familiar; every kind fades slowly back (half-life `HABIT_FADE` × ln 2 ticks).
    fn habituate(&mut self, percepts: &[Percept]) {
        if self.familiar.len() < self.kinds.len() { self.familiar.resize(self.kinds.len(), 0); }
        for f in self.familiar.iter_mut() { *f -= *f / HABIT_FADE; }
        self.habituate_grow(percepts);
    }
    /// The growth half of `habituate` (round 2: also for senses buffered between thinks).
    fn habituate_grow(&mut self, percepts: &[Percept]) {
        if self.familiar.len() < self.kinds.len() { self.familiar.resize(self.kinds.len(), 0); }
        let mut ks: Vec<KindIx> = percepts.iter().filter(|p| !self.kinds[p.kind as usize].landmark).map(|p| p.kind).collect();
        ks.sort_unstable(); ks.dedup();
        for k in ks { let f = &mut self.familiar[k as usize]; *f += (1000 - *f) / HABIT_RATE; }
    }
    /// The same mind with its long-term store in another form.
    pub fn map_store<T: Store>(&self, store: T) -> Mind<T> {
        Mind { store, who: self.who, st: self.st.clone(), mods: self.mods, params: self.params, cfg: self.cfg, roles: self.roles, kinds: self.kinds.clone(), geo: self.geo,
            unlearnt: self.unlearnt, spare_places: self.spare_places, near_weight: self.near_weight, place_nodes: self.place_nodes.clone(), entity_nodes: self.entity_nodes.clone(),
            entity_kinds: self.entity_kinds.clone(), expect: self.expect.clone(), episodes: self.episodes.clone(), goal: self.goal, flee_left: self.flee_left, flee_from: self.flee_from,
            prev_pain: self.prev_pain, trace: self.trace, last: self.last.clone(), learn: self.learn, pin_arousal: self.pin_arousal, pin_mood: self.pin_mood, skip_sleep: self.skip_sleep,
            temperament: self.temperament, idle_consolidation: self.idle_consolidation, consol: self.consol, puzzle: self.puzzle, search_wp: self.search_wp, search_n: self.search_n,
            napping: self.napping, nap_last: self.nap_last, eat_nogain: self.eat_nogain, nogain_last: self.nogain_last, forage_rate: self.forage_rate, forage_fed: self.forage_fed, forage_pick: self.forage_pick, ground: self.ground.clone(), legs: self.legs.clone(), fear: self.fear.clone(), ground_pick: self.ground_pick, memo: self.memo.clone(), memo_priors: self.memo_priors.clone(), walk_for: self.walk_for, volatility: self.volatility.clone(), feelings: self.feelings.clone(), young_from: self.young_from, nights: self.nights, night_at: self.night_at, night_part: self.night_part, held: self.held.clone(), charges: self.charges, plan: self.plan.clone(), food2: self.food2.clone(), familiar: self.familiar.clone(), spent: self.spent.clone(), place_seen: self.place_seen.clone(), pruned: self.pruned,
            every: self.every, phase: self.phase, last_think: self.last_think, buffered: self.buffered.clone(), cont: self.cont, dt: self.dt, day_novelty: self.day_novelty, social: self.social.clone(), rel_to: self.rel_to.clone(), cold: self.cold.clone(), dormancy: self.dormancy, named: self.named.clone(), stored_nodes: self.stored_nodes.clone(), glance_body: self.glance_body.clone(), depth_cut: self.depth_cut, small: self.small.clone(), full_when_engaged: self.full_when_engaged, procs: self.procs.clone(), charged: self.charged, found_empty: self.found_empty.clone(), seeing: self.seeing.clone(), here_cells: self.here_cells.clone(), here_things: self.here_things.clone(), tonight: self.tonight.clone(), walk_thing: self.walk_thing, life_h: self.life_h, fast: self.fast, ep_memo: EpMemo::default(), at: self.at, in_look: vec![], empty_at: self.empty_at.clone(), fade_h: self.fade_h, season: self.season, fade_now: self.fade_now, fade_kind: self.fade_kind.clone(), empty_w: self.empty_w.clone(), no_gain: self.no_gain.clone() }
    }

    /// A hash of everything the mind holds (form-independent).
    pub fn state_hash(&self) -> u64 { let mut h = crate::rng::StateHasher::new(self.who); self.hash(&mut h); h.finish() }

    /// Bytes the mind holds between ticks, by part: (shared base, own long-term, fast weights,
    /// state: active list, expectations, episodes, volatility and the rest).
    pub fn bytes(&self) -> (usize, usize, usize, usize) {
        let b = self.store.bytes();
        let ep: usize = self.episodes.iter().map(|e| 20 + e.ws.len() * 8).sum();
        let state = self.st.bytes() + self.expect.iter().map(|e| e.bytes()).sum::<usize>() + ep + self.volatility.len() * 2
            + std::mem::size_of::<Mods>() + 64 + self.place_nodes.len() * 4 + self.entity_nodes.len() * 9
            // The last tick's report, kept for traces (could be dropped outside debugging).
            + std::mem::size_of::<Report>() + self.last.ws.len() * 4 + self.last.percepts.len() * std::mem::size_of::<Percept>()
            + self.last.inject.len() * 8 + self.last.scores.len() * 12 + self.last.why.len() + self.last.absent.len() * 16
            // Stage 3: intent, alarm, the response under way and its last scores.
            + std::mem::size_of::<Held>() + self.held.last_scores.len() * 8
            // Stage 4: a plan's predictions and the breaches noticed (only when in use).
            + if self.plan != PlanState::default() { std::mem::size_of::<PlanState>() + self.plan.expects.len() * std::mem::size_of::<Expect>() + self.plan.breaches.len() * 16 } else { 0 }
            // Round 2: senses buffered between thinks.
            + self.buffered.iter().map(|b| 32 + b.seen.len() * std::mem::size_of::<Seen>()).sum::<usize>();
        (b.shared, b.own, b.fast, state)
    }
    /// Round 2 (9.8): bytes in cold storage (not counted in `bytes`).
    pub fn cold_bytes(&self) -> usize { self.cold.iter().map(|d| d.bytes()).sum() }

    /// The appetite that sets `Mods::hunger`: the body's hunger, or the larger of its two
    /// appetites when the species has a second (stage 5).
    /// Note 06 (`Config::lethal_wakes`): is the body within `LETHAL_HOURS` of a lethal limit?
    pub fn lethal_near(&self) -> bool { self.cfg.lethal_wakes && (self.life_h as i32) < LETHAL_HOURS }
    /// The thirst fix (`Config::harm1`): a felt need past the old cap (thirst, hunger, cold): a
    /// lethal limit is within the horizon. Never without the setting.
    pub fn harmed(&self, b: &Body) -> bool { self.cfg.harm1 && (b.hunger > 1000 || b.hunger2 > 1000 || b.rh[0] > 1000) }
    /// Long sims, note 07 (12.44): does this mind know a way to meet a need, one it believes it
    /// can reach within `hours` from cell (x, y)? The need is an appetite (0: `Roles::food`'s,
    /// 1: `Roles::food2`'s) or the body's heat (2), met by a kind that can be slept in (shelter).
    /// A way is a learnt place where the mind expects (at least `IGNORE_BELOW`) a kind that meets
    /// it, not noted empty there (`Config::empty_memory`), within `hours` of walking at a cell a
    /// coarse tick (4 felt minutes). The same rule for every need: only what answers it differs,
    /// and that is the species' own (an appetite's object, a shelter).
    pub fn knows_way(&self, need: u8, hours: u16, x: i32, y: i32) -> bool {
        let want = match need { 0 => self.roles.food, 1 => self.roles.food2, _ => u32::MAX };
        let kinds: Vec<usize> = (0..self.kinds.len()).filter(|&k| if need >= 2 { self.kinds[k].shelter } else { self.answers(k, want) }).collect();
        if kinds.is_empty() { return false; }
        let reach = hours as i64 * 15;
        let mem = self.cfg.empty_memory;
        self.learnt_places().iter().any(|&(pi, px, py)| {
            (dist(px, py, x, y) as i64) <= reach
                && kinds.iter().any(|&k| self.expect[pi].get(key(k as KindIx, false)).is_some_and(|&e| e as i32 >= IGNORE_BELOW) && !(mem && need < 2 && self.cfg.empty_fade.is_none() && !self.cfg.sight_empty && self.found_empty.iter().any(|e| e.0 as usize == k && (e.1 - px).abs().max((e.2 - py).abs()) <= self.geo.place_radius)))
        })
    }
    /// The pull past the cap (`Config::harm2`): `knows_way` by the desperate floors' own test. Does
    /// this mind know a place the floors would give a source of the need (an appetite's object,
    /// 0 or 1; shelter, 2) by what it knows (`floor_target`: a learnt place where it expects such
    /// a kind, not its puzzle's, not seen empty since it was last seen holding some), whose source
    /// is within `reach` cells of (x, y) (the walking time left, at a cell a coarse tick)?
    pub fn knows_way_in(&self, need: u8, reach: i64, x: i32, y: i32) -> bool {
        let want = match need { 0 => self.roles.food, 1 => self.roles.food2, _ => u32::MAX };
        let kinds: Vec<usize> = (0..self.kinds.len()).filter(|&k| if need >= 2 { self.kinds[k].shelter } else { self.answers(k, want) }).collect();
        if kinds.is_empty() { return false; }
        let places = self.learnt_places();
        let things = self.floor_things(&kinds, &places, x, y, need < 2);
        places.iter().any(|&(pi, px, py)| self.floor_target(pi, px, py, &kinds, &things, need < 2).is_some_and(|(tx, ty)| dist(tx, ty, x, y) as i64 <= reach))
    }
    /// The desperate floors' sources by place (`desperate_floors`, `knows_way_in`): the things of
    /// these kinds I remember, by place, nearest to (x, y) first: (place, distance, x, y, found
    /// empty). (`empties`: whether found-empty notes count, `Config::empty_memory`.)
    fn floor_things(&self, kinds: &[usize], places: &[(usize, i32, i32)], x: i32, y: i32, empties: bool) -> Vec<(usize, i32, i32, i32, bool)> {
        let mem = self.cfg.empty_memory && empties;
        let mut things: Vec<(usize, i32, i32, i32, bool)> = vec![];
        for (k, &(_, n)) in self.entity_nodes.iter().enumerate() {
            let kd = self.entity_kinds[k] as usize;
            if !kinds.contains(&kd) { continue; }
            let Some((tx, ty)) = self.store.anchor_xy(n) else { continue };
            if let Some(pi) = Self::place_in(places, self.geo.place_radius, tx, ty) { things.push((pi, dist(tx, ty, x, y), tx, ty, mem && self.noted_empty(kd, tx, ty))); }
        }
        things.sort_unstable();
        things
    }
    /// Is a source of this kind at (x, y) noted empty (`Config::empty_memory`)?
    /// (`Config::empty_fade`: no source is written off; its doubt weighs it instead.)
    /// (`Config::sight_empty`: likewise; a note's weight is its doubt.)
    fn noted_empty(&self, k: usize, x: i32, y: i32) -> bool { self.cfg.empty_fade.is_none() && !self.cfg.sight_empty && self.found_empty.iter().any(|e| e.0 as usize == k && (e.1 - x).abs().max((e.2 - y).abs()) <= 1) }
    /// `Config::sight_empty`: how much (per mille) note `i`'s look covered (1000 with the part off).
    fn note_w(&self, i: usize) -> i32 { if self.cfg.sight_empty { self.empty_w.get(i).map_or(1000, |&w| w as i32) } else { 1000 } }
    /// `Config::sight_empty`: how much (per mille) of the spot round (x, y) my sight from (fx, fy)
    /// covers now (`Mind::seeing`): for `r` 1, the cell and its neighbours (a remembered thing's
    /// spot, as the notes judge it); for more, the cells within `r` (a place's region).
    pub fn look_weight(&self, x: i32, y: i32, r: i32, fx: i32, fy: i32) -> i32 {
        let (mut n, mut c) = (0i32, 0i32);
        for dy in -r..=r { for dx in -r..=r {
            if r > 1 && dx * dx + dy * dy > r * r { continue; }
            n += 1;
            if self.seeing.covers(d2(x + dx, y + dy, fx, fy)) { c += 1; }
        } }
        c * 1000 / n.max(1)
    }
    /// Does a thing of kind `k` answer the appetite whose object is `want`? An edible kind whose
    /// concept is `want`; with `Config::food_by_edible` and one appetite, any edible kind.
    fn answers(&self, k: usize, want: u32) -> bool {
        want != u32::MAX && self.kinds[k].edible && (self.kinds[k].concept == want || (self.cfg.food_by_edible && self.roles.hunger2 == u32::MAX && want == self.roles.food))
    }
    /// `Config::empty_fade`: the appetite (0, 1) whose object kind `k` is.
    fn fade_need(&self, k: usize) -> usize { usize::from(self.roles.food2 != u32::MAX && self.kinds.get(k).is_some_and(|x| x.concept == self.roles.food2)) }
    /// `Config::empty_fade`: a note's half-life for kind `k` (ticks): learnt, else the seed.
    pub fn fade_half(&self, k: usize) -> u32 {
        if let Some(&h) = self.fade_kind.get(k).filter(|&&h| h > 0) { return h; }
        let n = self.fade_need(k);
        let seed = self.cfg.empty_fade.map_or(1, |f| if n == 0 { f.0 } else { f.1 });
        (if self.fade_h[n] > 0 { self.fade_h[n] } else { seed }).max(1)
    }
    /// `Config::empty_fade`: how sure (per mille) the mind is that note `i` still holds: 1000 when
    /// just made, halving every `fade_half`; 0 for a note from another season band.
    fn note_doubt(&self, i: usize) -> i32 {
        let k = self.found_empty[i].0 as usize;
        let (t, band) = self.empty_at.get(i).copied().unwrap_or((self.fade_now, u8::MAX));
        if band != u8::MAX && self.season != u8::MAX && band != self.season { return 0; }
        let h = self.fade_half(k) as u64;
        let age = self.fade_now.saturating_sub(t) as u64;
        let q = age / h;
        if q >= 11 { return 0; }
        let p0 = 1000u64 >> q;
        (p0 - p0 * (age % h) / (2 * h)) as i32
    }
    /// `Config::empty_fade`: the doubt (per mille) that a source of kind `k` at (x, y) is still
    /// empty: the strongest note on it (0 with none, or with the part off).
    pub fn empty_doubt(&self, k: usize, x: i32, y: i32) -> i32 {
        // (`Config::sight_empty`: a note's doubt is its weight, faded with `empty_fade`.)
        let fade = self.cfg.empty_fade.is_some();
        if !fade && !self.cfg.sight_empty { return 0; }
        (0..self.found_empty.len()).filter(|&i| { let e = self.found_empty[i]; e.0 as usize == k && (e.1 - x).abs().max((e.2 - y).abs()) <= 1 }).map(|i| if fade { self.note_doubt(i) } else { 1000 } * self.note_w(i) / 1000).max().unwrap_or(0)
    }
    fn empty_doubt_any(&self, kinds: &[usize], x: i32, y: i32) -> i32 { kinds.iter().map(|&k| self.empty_doubt(k, x, y)).max().unwrap_or(0) }
    /// `Config::empty_fade`: fold a regrowth (or, `censored`, a lower bound on it) of `age` ticks
    /// into kind `k`'s half-life: a running mean over 8 [U].
    fn fade_learn(&mut self, k: usize, age: u32, censored: bool) { self.fade_learn_w(k, age, censored, 1000) }
    /// `fade_learn`, the step weighed by `w` per mille (`Config::sight_empty`: the look's weight).
    fn fade_learn_w(&mut self, k: usize, age: u32, censored: bool, w: i32) {
        let n = self.fade_need(k);
        let h = self.fade_half(k) as i64;
        let own = self.fade_kind.get(k).is_some_and(|&h| h > 0);
        if own && h == u32::MAX as i64 { return; }
        if censored && age as i64 <= h { return; }
        let to = (h + (age as i64 - h) / 8 * w as i64 / 1000).clamp(1, u32::MAX as i64 - 1) as u32;
        if own { self.fade_kind[k] = to; } else { self.fade_h[n] = to; }
    }
    /// Drop the notes of kind `kind` within a cell of (x, y), keeping `empty_at` in step; with
    /// `Config::empty_fade`, each dropped note's age (in its own season band) is a regrowth seen.
    /// Returns how many were dropped.
    pub fn drop_empty_near(&mut self, kind: KindIx, x: i32, y: i32, learn: bool) -> usize {
        let mut i = 0; let mut n = 0;
        while i < self.found_empty.len() {
            let f = self.found_empty[i];
            if f.0 == kind && (f.1 - x).abs().max((f.2 - y).abs()) <= 1 {
                let (t, band) = self.empty_at.get(i).copied().unwrap_or((self.fade_now, u8::MAX));
                self.found_empty.remove(i);
                if i < self.empty_at.len() { self.empty_at.remove(i); }
                if i < self.empty_w.len() { self.empty_w.remove(i); }
                if learn && self.cfg.empty_fade.is_some() && (band == u8::MAX || self.season == u8::MAX || band == self.season) { self.fade_learn(kind as usize, self.fade_now.saturating_sub(t), false); }
                n += 1;
            } else { i += 1; }
        }
        n
    }
    /// The desperate floors' rule for one learnt place, by what the mind knows (not by this tick's
    /// sight): where it would go for one of these kinds there, or none. The place of the mind's
    /// puzzle is in doubt and gives none; nor does a place where it expects none of the kinds. With
    /// `Config::empty_memory` a place is judged by its remembered sources (`things`), the nearest
    /// not found empty, or, knowing none there, its centre unless that was found empty.
    /// (`Config::harm2`, (a): a place whose centre is noted empty for every kind it expects
    /// gives none, whatever sources I remember there.)
    fn floor_target(&self, pi: usize, px: i32, py: i32, kinds: &[usize], things: &[(usize, i32, i32, i32, bool)], empties: bool) -> Option<(i32, i32)> {
        let mem = self.cfg.empty_memory && empties;
        if self.puzzle.is_some_and(|z| z.place == pi) { return None; }
        let expects = |k: usize| self.expect[pi].get(key(k as KindIx, false)).is_some_and(|&e| e as i32 >= IGNORE_BELOW);
        if !kinds.iter().any(|&k| expects(k)) { return None; }
        if self.cfg.harm2 && mem && kinds.iter().all(|&k| !expects(k) || self.noted_empty(k, px, py)) { return None; }
        if mem {
            let mut at = things.iter().filter(|t| t.0 == pi).peekable();
            if at.peek().is_none() { if kinds.iter().any(|&k| self.noted_empty(k, px, py)) { return None; } Some((px, py)) }
            else if self.cfg.empty_fade.is_some() || self.cfg.sight_empty { at.min_by_key(|t| (self.empty_doubt_any(kinds, t.2, t.3), t.1)).map(|t| (t.2, t.3)) }
            else { at.find(|t| !t.4).map(|t| (t.2, t.3)) }
        } else { Some(things.iter().find(|t| t.0 == pi).map_or((px, py), |t| (t.2, t.3))) }
    }
    pub fn appetite(&self, b: &Body) -> i32 { if self.roles.hunger2 == u32::MAX { b.hunger } else { b.hunger.max(b.hunger2) } }
    /// `Config::sleep_debt`: rest is a thing the mind could take now: napping, or tired enough to
    /// nap (`NAP_AT`), calm enough (`calm_for_sleep`) and not kept from sleep. The conditions every
    /// sleep branch of `choose` shares; below them nothing can yield to rest, so nothing does.
    pub fn rest_offered(&self) -> bool { self.napping || self.mods.fatigue >= NAP_AT && !self.skip_sleep && self.calm_for_sleep() }
    /// `Config::sleep_debt`: what is left of a need's pull once eating has gained nothing for
    /// `eat_nogain` ticks (all of it at 0, none at `NOGAIN_TICKS`), while rest is on offer
    /// (`rest_offered`): the lesson "eating doesn't help now" weighs a need against rest, so a
    /// mind with no rest to take feels its need in full and goes on eating (WO26: deer that
    /// grazed for hours with hunger level stopped eating, and starved). Off: the need itself.
    pub fn faded(&self, need: i32) -> i32 {
        if !self.cfg.sleep_debt || self.eat_nogain == 0 || !self.rest_offered() { return need; }
        if self.cfg.starving_no_fade && need > 1000 { return need; }
        let keep = (1000 - self.eat_nogain.min(NOGAIN_TICKS) as i64 * 1000 / NOGAIN_TICKS as i64).max(0);
        (need as i64 * keep / 1000) as i32
    }
    /// The appetite as the eat branch and the `WAKE_HUNGER` gates weigh it (`faded`).
    pub fn hunger_drive(&self, b: &Body) -> i32 { self.faded(self.appetite(b)) }
    /// `Config::sleep_debt`, napping: a need wakes the mind as it would keep it awake, by the
    /// one weighing the bite uses (`yields_to_rest`): with something to eat in sight, a need at
    /// `EAT_AT` or more that is desperate, or beats tiredness (`fatigue x REST_OVER_FOOD / 1000`)
    /// by the margin a running choice keeps (`SWITCH_MARGIN`: the nap is what it is doing). With
    /// nothing to eat in sight (a great tit in the dark), no need wakes it. (WO26: a deer a fifth
    /// fat, hunger 550-650, slept 6 h on end at fatigue 100-200, as only `WAKE_HUNGER` woke it.)
    pub fn wakes_for_food(&self, s: &Sense) -> bool {
        let need = self.hunger_drive(&s.body);
        need >= EAT_AT && s.seen.iter().any(|e| self.kinds.get(e.kind as usize).is_some_and(|k| k.edible))
            && (need >= DESPERATE_AT || (need as i64) * 1_000_000 > self.mods.fatigue.max(0) as i64 * REST_OVER_FOOD as i64 * (1000 + SWITCH_MARGIN) as i64)
    }
    /// A need presses (`WAKE_HUNGER`): it wakes a nap and keeps the mind from sleep. With
    /// `Config::sleep_debt`, only while the senses offer something to eat or drink (an edible
    /// thing in sight): a need is a pull towards food, and with none to be had now it is weighed
    /// against rest for nothing (WO26: a great tit woken hungry at 04:00, seeing no food in the
    /// dark, flew between resting places till dawn on its last fat). Off: the need alone.
    pub fn pressed(&self, s: &Sense) -> bool {
        self.hunger_drive(&s.body) >= WAKE_HUNGER && (!self.cfg.sleep_debt || s.seen.iter().any(|e| self.kinds.get(e.kind as usize).is_some_and(|k| k.edible)))
    }
    /// `Config::sleep_debt`: food answering `need` (already `faded`) yields to rest: rest is on
    /// offer and on the mind (`rest_on`), and the need neither beats `fatigue x REST_OVER_FOOD /
    /// 1000` nor is desperate. Such food is neither bitten nor walked to (in sight), so rest
    /// competes in `choose`; with no rest to take, the need is weighed against nothing and eats.
    pub(crate) fn yields_to_rest(&self, need: i32, rest_on: bool) -> bool {
        self.cfg.sleep_debt && rest_on && need < DESPERATE_AT && (need as i64) * 1000 <= self.mods.fatigue.max(0) as i64 * REST_OVER_FOOD as i64
    }
    /// Fatigue from the mind's own backlog pressure `pr` and the body: with `Config::sleep_debt`,
    /// the deeper of the two homeostatic measures (`pr`, `Body::debt`) plus the hour's drowsiness
    /// about `DEBT_DROWSY_MID`, clamped to 0..1000 (`clock_sleep`: the debt alone); off, the larger
    /// of `pr` and drowsiness.
    pub fn fatigue_of(&self, pr: i32, b: &Body) -> i32 {
        // (`clock_sleep`: the body's debt alone, against the clock.)
        let pr = if self.cfg.clock_sleep { 0 } else { pr };
        if self.cfg.sleep_debt { (pr.max(b.debt) + b.drowsy - DEBT_DROWSY_MID).clamp(0, 1000) } else { pr.max(b.drowsy) }
    }
    /// Calm enough to sleep: arousal under 300 and stress under 400; with `Config::sleep_debt`
    /// both bars rise with tiredness (`+ fatigue/4`, `+ fatigue/2`, [U]), so a tired mind sleeps
    /// under moderate steady stress but not when frightened (fleeing comes first).
    pub fn calm_for_sleep(&self) -> bool {
        let f = if self.cfg.sleep_debt { self.mods.fatigue.clamp(0, 1000) } else { 0 };
        self.mods.arousal < 300 + f / 4 && self.mods.stress < 400 + f / 2
    }
    /// Stage 5: the drive a food-tagged node answers: the second appetite for the second food (its
    /// concept, and the things the mind knows as instances of it), the first for everything else.
    fn food_drive(&self, n: u32, m: &Mods) -> i32 { if self.roles.food2 != u32::MAX && (n == self.roles.food2 || self.food2.binary_search(&n).is_ok()) { m.hunger2 } else { m.hunger } }
    /// Round 2: this mind's own chance, 0..1000, from `hash(who, tick, salt)`.
    pub fn roll(&self, tick: u32, salt: u64) -> i32 { (hash(self.who, tick as u64, 0x9a7e, salt) % 1000) as i32 }
    /// Round 2 (9.4): is `n` a node standing for another individual?
    #[inline] pub fn is_social(&self, n: u32) -> bool { !self.social.is_empty() && self.social.binary_search(&n).is_ok() }
    /// Is u → v a feeling about someone (from their node to trust, a debt, an ally)?
    #[inline] pub fn is_rel(&self, u: u32, v: u32) -> bool { self.is_social(u) && self.rel_to.contains(&v) }
    fn calm_factor(&self, k: KindIx) -> i32 { 1000 - self.volatility[k as usize] as i32 * 7 / 10 }
    fn volatile_event(&mut self, k: KindIx) { let v = &mut self.volatility[k as usize]; *v += (1000 - *v) / 4; }
    fn concept(&self, k: KindIx) -> u32 { self.kinds[k as usize].concept }
    /// Note 17: the node food is (the second appetite's object with two appetites, else the one).
    pub fn food_node(&self) -> u32 { if self.roles.hunger2 == u32::MAX { self.roles.food } else { self.roles.food2 } }
    /// Note 17: is a thing of this kind food (not water, with two appetites)?
    pub fn is_food(&self, k: KindIx) -> bool { self.kinds[k as usize].edible && (self.roles.hunger2 == u32::MAX || self.concept(k) != self.roles.food) }
    /// Note 17 (`Fast`), a new mind mechanism: the disgust the thought of food carries now (0..1000):
    /// over food's associations that feel bad to nodes on the mind (in the workspace, or active past
    /// `OPTION_AT`, as stage 5 reads "on the mind"), weight × bad feeling × the target's salience,
    /// per mille each.
    pub fn disgust(&self, st: &Activation, ws: &[u32]) -> i32 {
        let food = self.food_node();
        if food == u32::MAX { return 0; }
        let top = ws.first().map(|&n| st.act[n as usize]).unwrap_or(1).max(1);
        let mut d = 0i64;
        for l in self.store.links_vec(food) {
            if l.ty != lt::ASSOC || l.lval >= 0 || !(ws.contains(&l.to) || st.act[l.to as usize] >= OPTION_AT) { continue; }
            d += l.w().max(0) as i64 * -(l.lval as i64) / 1000 * Self::salience(st.act[l.to as usize], top) / 1000;
        }
        d.min(1000) as i32
    }
    /// Note 17 (`Fast`), a new mind mechanism: guilt after eating while disgust is felt. An episode
    /// of food and the nodes on the mind that its bad-feeling associations lead to, as strong as the
    /// disgust (its arousal; its valence as bad), for the night's replay to strengthen the links
    /// between them as it does any episode's. A pending guilt episode of the same nodes takes the
    /// new one's strength instead (up to 1000), so a day's meals don't crowd out other episodes.
    fn guilt(&mut self, tick: u32, st: &Activation, ws: &[u32]) {
        let d = self.fast.disgust;
        let food = self.food_node();
        if d <= 0 || food == u32::MAX { return; }
        let mut nodes: Vec<(u32, i32)> = vec![(food, st.act[food as usize].max(1))];
        // (Note 18, `v3`: the belief's own links only.)
        for l in self.store.links_vec(food) {
            if self.fast.v3 && !self.fast.day.contains(&l.to) { continue; }
            if l.ty == lt::ASSOC && l.lval < 0 && (ws.contains(&l.to) || st.act[l.to as usize] >= OPTION_AT) && !nodes.iter().any(|x| x.0 == l.to) { nodes.push((l.to, st.act[l.to as usize].max(1))); }
        }
        if nodes.len() < 2 { return; }
        // (Note 18, `v3`: guilt holds the fasting time and feels as bad as a feeling can (-1000),
        // as strongly as the disgust felt (its arousal): its replay deepens the links' bad feeling.
        // Note 17's `-d` was never worse than the links, so with a learnable feeling it would have
        // softened them.)
        let valence = if self.fast.v3 { nodes.push((self.fast.time, st.act[self.fast.time as usize].max(1))); -1000 } else { -d };
        let same = |e: &Episode| e.place.is_none() && e.valence < 0 && e.ws.len() == nodes.len() && nodes.iter().all(|x| e.ws.iter().any(|y| y.0 == x.0));
        if let Some(e) = self.episodes.iter_mut().find(|e| same(e)) {
            e.arousal = (e.arousal + d).min(1000); e.valence = e.valence.min(valence); e.tick = tick;
            return;
        }
        self.episodes.push(Episode { tick, place: None, ws: nodes, valence, arousal: d });
        if self.episodes.len() > 32 { self.episodes.remove(0); }
    }
    /// Note 18 (`Fast::v3`): is u → v one of the belief's own links (food → a daytime part of the day)?
    #[inline] pub fn fast3_link(&self, u: u32, v: u32) -> bool { self.fast.v3 && u == self.food_node() && self.fast.day.contains(&v) }
    /// Note 18 (`Fast::v3`): how strongly the fasting time is on the mind: its salience (0..1000)
    /// if it is on it (in the workspace, or active past `OPTION_AT`), else 0.
    pub fn time_on(&self, st: &Activation, ws: &[u32]) -> i64 {
        let t = self.fast.time;
        if !self.fast.v3 || t as usize >= st.act.len() || !(ws.contains(&t) || st.act[t as usize] >= OPTION_AT) { return 0; }
        let top = ws.first().map(|&n| st.act[n as usize]).unwrap_or(1).max(1);
        Self::salience(st.act[t as usize], top).max(1)
    }
    /// Note 19 (`Fast::v4`, fix A): a bit per belief link (food → `fast.day[b]`) whose two ideas are
    /// both on the mind now (each in the workspace, or active past `OPTION_AT`).
    pub fn fast4_both(&self, st: &Activation, ws: &[u32]) -> u8 {
        let on = |n: u32| (n as usize) < st.act.len() && (ws.contains(&n) || st.act[n as usize] >= OPTION_AT);
        if !on(self.food_node()) { return 0; }
        self.fast.day.iter().enumerate().fold(0u8, |a, (b, &n)| if on(n) { a | (1 << b) } else { a })
    }
    /// Note 18 (`Fast::v3`), a new mind mechanism: disgust from the belief's own links only, felt
    /// while the fasting time is on the mind (how strongly it is doesn't scale it: tried, it
    /// weakened disgust by about 60% at the landmark's cue alone).
    fn disgust3(&self, st: &Activation, ws: &[u32]) -> i32 {
        let food = self.food_node();
        let ton = self.time_on(st, ws);
        if food == u32::MAX || ton == 0 { return 0; }
        let top = ws.first().map(|&n| st.act[n as usize]).unwrap_or(1).max(1);
        let mut d = 0i64;
        for l in self.store.links_vec(food) {
            if l.ty != lt::ASSOC || l.lval >= 0 || !self.fast.day.contains(&l.to) || !(ws.contains(&l.to) || st.act[l.to as usize] >= OPTION_AT) { continue; }
            d += l.w().max(0) as i64 * -(l.lval as i64) / 1000 * Self::salience(st.act[l.to as usize], top) / 1000;
        }
        d.min(1000) as i32
    }
    fn tk(&self, n: u32) -> u64 { tie(&self.store, &self.params, n) }

    pub fn place_learnt(&self, pi: usize) -> bool { self.store.anchor_xy(self.place_nodes[pi]).is_some_and(|a| a.0 != self.unlearnt as i32) }
    pub fn place_xy(&self, pi: usize) -> (i32, i32) { self.store.anchor_xy(self.place_nodes[pi]).unwrap_or((-999, -999)) }

    /// The place a point is at, by the mind's own map: the nearest learnt place within the
    /// species' place radius, ties to the lower index.
    pub fn place_index_at(&self, x: i32, y: i32) -> Option<usize> {
        // (Round 3, cost only: `place_in` over `learnt_places` without building the list; the same
        // answer, ties to the lower index.)
        let r = self.geo.place_radius;
        let mut best: Option<(i32, usize)> = None;
        for pi in 0..self.place_nodes.len() {
            let Some((px, py)) = self.store.anchor_xy(self.place_nodes[pi]) else { continue };
            if px == self.unlearnt as i32 { continue; }
            let d = d2(x, y, px, py);
            if d <= r * r && best.is_none_or(|(bd, _)| d < bd) { best = Some((d, pi)); }
        }
        best.map(|b| b.1)
    }
    /// Stage 5: the learnt places and where they are (read once, for a tick's many lookups).
    pub fn learnt_places(&self) -> Vec<(usize, i32, i32)> {
        (0..self.place_nodes.len()).filter(|&pi| self.place_learnt(pi)).map(|pi| { let (x, y) = self.place_xy(pi); (pi, x, y) }).collect()
    }
    /// `place_index_at` over a list from `learnt_places` (the same answer, ties to the lower index).
    pub fn place_in(places: &[(usize, i32, i32)], r: i32, x: i32, y: i32) -> Option<usize> {
        let mut best: Option<(i32, usize)> = None;
        for &(pi, px, py) in places {
            let d = d2(x, y, px, py);
            if d <= r * r && best.is_none_or(|(bd, _)| d < bd) { best = Some((d, pi)); }
        }
        best.map(|b| b.1)
    }

    /// Where the mind believes home is: the learnt place that feels best to a tired, calm mind.
    pub fn home(&self) -> u32 {
        let tired = Mods { fatigue: 1000, ..Mods::default() };
        let places = (0..self.place_nodes.len()).filter(|&pi| self.place_learnt(pi)).map(|pi| self.place_nodes[pi]);
        if self.cfg.needs_in_choice { return places.max_by_key(|&p| (self.felt_with(&self.store, p, &tired), std::cmp::Reverse(self.tk(p)))).unwrap(); }
        // Round 2 (9.3): what a tired mind thinks of: imagine full tiredness (fatigue cued as a step
        // would inject it), and weigh places by what then comes to mind.
        let (ws, act, _) = self.imagine(&[(self.roles.fatigue, 333)], &tired, 3);
        let top = ws.first().map(|&n| act[n as usize]).unwrap_or(1).max(1);
        places.max_by_key(|&p| (self.felt_in(&self.store, p, &tired, &|n| act[n as usize], top), std::cmp::Reverse(self.tk(p)))).unwrap()
    }
    pub fn home_xy(&self) -> (i32, i32) { self.store.anchor_xy(self.home()).unwrap() }

    /// Learn a new place at a cell: take a spare slot (or forget the learnt place that matters
    /// least), anchor it there, and link it by real distance to every place already known.
    /// `Config::seen_water`: each thing in sight of a kind that answers the first need (water, for people), inside a
    /// learnt place, that no thing of mine of its kind already stands for (`recognise`'s rule: one
    /// within the place radius), becomes a thing of mine anchored where it is seen, linked to its
    /// kind and to the place as founding links them (`sim::add_far`).
    fn remember_seen_water(&mut self, s: &Sense) {
        let wants: Vec<u32> = [(self.cfg.seen_water, self.roles.food), (self.cfg.seen_food, self.roles.food2)].into_iter().filter(|&(on, w)| on && w != u32::MAX).map(|x| x.1).collect();
        if wants.is_empty() { return; }
        let r2 = self.geo.place_radius * self.geo.place_radius;
        let places = self.learnt_places();
        for e in &s.seen {
            let k = e.kind as usize;
            if e.id == 0 || !self.kinds[k].landmark || !wants.iter().any(|&w| self.answers(k, w)) { continue; }
            if self.entity_nodes.iter().any(|&(id, _)| id == e.id) { continue; }
            let mine = self.entity_nodes.iter().enumerate().any(|(j, &(_, n))| self.entity_kinds[j] == e.kind && self.store.anchor_xy(n).is_some_and(|(ax, ay)| d2(e.x, e.y, ax, ay) <= r2));
            if mine { continue; }
            let Some(pi) = Self::place_in(&places, self.geo.place_radius, e.x, e.y) else { continue };
            let pn = self.place_nodes[pi];
            let concept = self.concept(e.kind);
            let node = self.store.add_node("water seen", 200, tag::FOOD, Some(Anchor::Entity { id: e.id, x: e.x as i16, y: e.y as i16 }), self.who);
            for (a, b, ty, wt) in [(node, concept, lt::KIND, 700), (concept, node, lt::ASSOC, 600), (node, pn, lt::AT, 800), (pn, node, lt::HOLDS, 700)] { self.store.add_link(a, b, ty, wt, 0); }
            self.entity_nodes.push((e.id, node)); self.entity_kinds.push(e.kind);
        }
    }

    pub fn learn_place(&mut self, x: i32, y: i32) -> Option<usize> {
        let n0 = self.place_nodes.len() - self.spare_places;
        let pi = match (n0..self.place_nodes.len()).find(|&pi| !self.place_learnt(pi)) {
            Some(pi) => pi,
            // A species without spare slots grows a new place node instead.
            None if self.spare_places == 0 => { let n = self.place_nodes.len(); return Some(self.add_place(&format!("place {}", n + 1), x, y, None)); }
            None => {
                let here = self.place_index_at(x, y);
                let weight = |pi: usize| -> i64 { self.store.links_vec(self.place_nodes[pi]).iter().map(|l| l.slow as i64 + l.fast as i64).sum() };
                let pi = (n0..self.place_nodes.len()).filter(|&pi| Some(pi) != here).min_by_key(|&pi| (weight(pi), pi))?;
                let pn = self.place_nodes[pi];
                let mut ls = vec![];
                for u in 0..self.store.len() as u32 {
                    ls.clear(); self.store.links(u, &mut ls);
                    for l in &ls { if u == pn || l.to == pn { self.store.set_slow(l.key, 0); self.store.set_fast(l.key, 0); self.store.set_lval(l.key, 0); } }
                }
                self.store.set_val(pn, 0);
                // (`Config::memo`: what was learnt of the old place isn't this one's.)
                self.memo.forget_place(pn);
                pi
            }
        };
        let pn = self.place_nodes[pi];
        self.store.set_anchor(pn, Anchor::Place { x: x as i16, y: y as i16 });
        for qi in 0..self.place_nodes.len() {
            if qi == pi || !self.place_learnt(qi) { continue; }
            let (qx, qy) = self.place_xy(qi);
            let wgt = (self.near_weight)(dist(x, y, qx, qy)) as i16;
            let q = self.place_nodes[qi];
            for (a, b) in [(pn, q), (q, pn)] { if let Some(l) = self.store.find(a, b, lt::NEAR) { self.store.set_slow(l, wgt); } }
        }
        let nk = self.kinds.len();
        self.expect[pi] = Row::zeros(nk * 2);
        Some(pi)
    }

    /// Add a new place node of the mind's own (a place it found, or one it was told of), anchored
    /// at a cell, with empty `feels` slots to the species' feelings. It is linked by real distance
    /// (`near_weight`) to the learnt places listed in `near`, or to every learnt place if `None`.
    /// Returns its place index.
    pub fn add_place(&mut self, name: &str, x: i32, y: i32, near: Option<&[usize]>) -> usize {
        // Round 2 (9.8): a dormant place here comes back instead (being told of it, reading of it,
        // planning around it, or seeing a landmark there is a cue to it).
        if let Some(pi) = self.revive_place_at(x, y) { return pi; }
        if self.cfg.place_cap > 0 && self.cfg.place_cap_hard { if let Some(pi) = self.make_room_hard(x, y, near) { return pi; } }
        else if self.cfg.place_cap > 0 { self.make_room_for_place(x, y); }
        let pn = self.store.add_node(name, 0, tag::PLACE, Some(Anchor::Place { x: x as i16, y: y as i16 }), self.who);
        for c in self.feelings.clone() { self.store.add_link(pn, c, lt::FEELS, 0, 0); self.store.add_link(c, pn, lt::FEELS, 0, 0); }
        let pi = self.place_nodes.len();
        let others: Vec<usize> = match near { Some(v) => v.to_vec(), None => (0..pi).filter(|&q| self.place_learnt(q)).collect() };
        self.place_nodes.push(pn);
        self.expect.push(Row::zeros(self.kinds.len() * 2));
        for qi in others { self.link_near(pi, qi); }
        pi
    }
    /// `Config::place_cap` (WO29, for WO26's bounded animals): with as many learnt places of the
    /// mind's own as the cap (founding places don't count), the own place that matters least goes
    /// dormant before a new one is added (`freeze`: out of the running graph, kept in cold
    /// storage, revived if the mind comes back to it). "Matters least" is `learn_place`'s rule for
    /// spare slots: the smallest sum of its links' weights, ties to the lower index. Never the
    /// place at `(x, y)`'s radius, the intent held, the goal, the puzzle's place, a place a plan
    /// expects something at, a landmark's place (an expectation of `IGNORE_BELOW` or more), or a
    /// place on the mind or seen on the last tick. The cap is soft: a dormant place revived by a
    /// cue comes back over it, and the next new place makes room again. Unlike slots, nothing is
    /// preallocated, so a small mind stays small. Does nothing with no cap set.
    pub fn make_room_for_place(&mut self, x: i32, y: i32) {
        let cap = self.cfg.place_cap as usize;
        if cap == 0 { return; }
        let learnt: Vec<usize> = (0..self.place_nodes.len()).filter(|&pi| self.place_nodes[pi] >= self.young_from && self.place_learnt(pi)).collect();
        if learnt.len() < cap { return; }
        let here = self.place_index_at(x, y);
        let mut over = learnt.len() + 1 - cap;
        while over > 0 {
            let weight = |pi: usize| -> i64 { self.store.links_vec(self.place_nodes[pi]).iter().map(|l| l.slow as i64 + l.fast as i64).sum() };
            let Some(pi) = learnt.iter().copied().filter(|&pi| {
                let pn = self.place_nodes[pi];
                Some(pi) != here && pn >= self.young_from && self.place_learnt(pi) && self.held.intent != Some(pn) && !self.last.ws.contains(&pn) && !self.last.percepts.iter().any(|p| p.place == Some(pi))
                    && !self.is_social(pn) && self.named.binary_search(&pn).is_err() && self.stored_nodes.binary_search(&pn).is_err()
                    && self.goal != Some(pn) && self.puzzle.is_none_or(|pz| pz.place != pi)
                    && !self.plan.expects.iter().any(|e| e.node == pn || e.intent == pn)
                    && !self.expect.get(pi).is_some_and(|r| r.iter().any(|&e| e as i32 >= IGNORE_BELOW))
            }).min_by_key(|&pi| (weight(pi), pi)) else { return };
            self.freeze(self.place_nodes[pi]);
            over -= 1;
        }
    }
    /// `Config::place_cap_hard`: what a learnt place is worth to the mind, for keeping it. Its
    /// expected gain (what it expects there, per mille: a thing that answers a need, edible or a
    /// shelter, in full, another landmark at a quarter; and the place's own value if above 0), net
    /// of distance from `from` (home) as choice discounts a place, `walk_cost / (walk_cost + d)`,
    /// and decayed by the nights since it was last in sight (confirmed or visited) the same way,
    /// `PRUNE_NIGHTS / (PRUNE_NIGHTS + nights)`. Integers only.
    pub fn place_worth(&self, pi: usize, from: (i32, i32)) -> i64 {
        let pn = self.place_nodes[pi];
        let row = &self.expect[pi];
        let mut gain = self.store.val(pn).max(0) as i64;
        for (k, ki) in self.kinds.iter().enumerate() {
            if !(ki.landmark || ki.edible || ki.shelter) { continue; }
            let e = row.get(key(k as KindIx, false)).copied().unwrap_or(0).max(0) as i64;
            gain += if ki.edible || ki.shelter { e } else { e / 4 };
        }
        let (px, py) = self.place_xy(pi);
        let wc = self.cfg.walk_cost.max(1) as i64;
        let far = wc * 1000 / (wc + dist(px, py, from.0, from.1) as i64);
        let age = self.nights.saturating_sub(self.place_seen.get(pi).copied().unwrap_or(self.nights)) as i64;
        let fresh = PRUNE_NIGHTS as i64 * 1000 / (PRUNE_NIGHTS as i64 + age);
        gain * far / 1000 * fresh / 1000
    }
    /// `Config::place_cap_hard`: make room for a new place at `(x, y)` so the mind's own places
    /// (`>= young_from`), awake and dormant, stay within `place_cap`. While they fill it, the one
    /// worth least is forgotten: a dormant place first (the longest dormant; it has no live link,
    /// so it is worth nothing), else the awake place with the least `place_worth` (from home), ties
    /// to the one longest out of sight, then the lower index. Never forgotten: the place underfoot
    /// (`Mind::at`), any place in sight of it (`Geometry::sight`, as `learn_expectations` reads
    /// sight) or the place at `(x, y)`, home, the intent's or the walk's target, the puzzle's place, a
    /// place a plan expects something at, a place with a word (`named`), a habit's (`stored_nodes`)
    /// or someone's node. Home here is the learnt place of the highest own value (the den, the
    /// camp). A forgotten place keeps its node and index, unlearnt and unlinked; the
    /// new place takes the first such (anchored at `(x, y)`, linked as `add_place` links): its
    /// index, or `None` when there is no such node and room (the caller adds one). With every place
    /// kept, nothing is forgotten and the caller adds one over the cap.
    pub fn make_room_hard(&mut self, x: i32, y: i32, near: Option<&[usize]>) -> Option<usize> {
        let cap = self.cfg.place_cap as usize;
        let own = |m: &Self, pi: usize| m.place_nodes[pi] >= m.young_from;
        let held = |m: &Self| (0..m.place_nodes.len()).filter(|&pi| own(m, pi) && (m.place_learnt(pi) || m.is_cold(m.place_nodes[pi]))).count();
        let mut protect: Option<(Vec<usize>, (i32, i32))> = None;
        while held(self) >= cap.max(1) {
            let cold = self.cold.iter().filter(|d| d.place.is_some() && d.node >= self.young_from).min_by_key(|d| (d.since, d.node)).and_then(|d| d.place.map(|p| p as usize));
            let v = match cold {
                Some(pi) => pi,
                None => {
                    let (keep, home) = protect.get_or_insert_with(|| {
                        // (Home: the learnt place of the highest own value, ties to the lower
                        // index: the den or the camp founding gave its value. `Mind::home`, what a
                        // tired mind imagines, cost over half the forager's thinking here.)
                        let h = (0..self.place_nodes.len()).filter(|&pi| self.place_learnt(pi)).max_by_key(|&pi| (self.store.val(self.place_nodes[pi]), std::cmp::Reverse(pi)));
                        let mut k: Vec<usize> = [self.place_index_at(x, y), self.at.and_then(|(ax, ay)| self.place_index_at(ax, ay)), h].into_iter().flatten().collect();
                        if let Some(pz) = self.puzzle { k.push(pz.place); }
                        // (Working memory: a place whose ground is in sight from where the body
                        // stands, as `learn_expectations` reads sight, is learning from this very
                        // look. Forgetting it made the next landmark seen re-learn it from nothing
                        // on every look: two foods in sight with one place to spare took turns
                        // forgetting each other, so each surprised the mind at full error forever.)
                        if let Some((ax, ay)) = self.at {
                            let s2 = self.geo.sight * self.geo.sight;
                            k.extend((0..self.place_nodes.len()).filter(|&pi| own(self, pi) && self.place_learnt(pi) && { let (px, py) = self.place_xy(pi); d2(ax, ay, px, py) <= s2 }));
                        }
                        // (`Config::keep_seen`: or where something in this look is put.)
                        k.extend_from_slice(&self.in_look);
                        (k, h.map_or((x, y), |pi| self.place_xy(pi)))
                    }).clone();
                    let Some(pi) = (0..self.place_nodes.len()).filter(|&pi| {
                        let pn = self.place_nodes[pi];
                        own(self, pi) && self.place_learnt(pi) && !keep.contains(&pi) && self.held.intent != Some(pn) && self.goal != Some(pn)
                            && !self.plan.expects.iter().any(|e| e.node == pn || e.intent == pn)
                            && !self.is_social(pn) && self.named.binary_search(&pn).is_err() && self.stored_nodes.binary_search(&pn).is_err()
                    }).min_by_key(|&pi| (self.place_worth(pi, home), self.place_seen.get(pi).copied().unwrap_or(self.nights), pi)) else { break };
                    pi
                }
            };
            self.forget_place(v);
        }
        let pi = (0..self.place_nodes.len()).find(|&pi| own(self, pi) && !self.place_learnt(pi) && !self.is_cold(self.place_nodes[pi]))?;
        let pn = self.place_nodes[pi];
        self.store.set_anchor(pn, Anchor::Place { x: x as i16, y: y as i16 });
        for c in self.feelings.clone() { self.store.add_link(pn, c, lt::FEELS, 0, 0); self.store.add_link(c, pn, lt::FEELS, 0, 0); }
        self.expect[pi] = Row::zeros(self.kinds.len() * 2);
        if self.place_seen.len() <= pi { self.place_seen.resize(pi + 1, self.nights); }
        self.place_seen[pi] = self.nights;
        let others: Vec<usize> = match near { Some(v) => v.iter().copied().filter(|&q| q != pi).collect(), None => (0..self.place_nodes.len()).filter(|&q| q != pi && self.place_learnt(q)).collect() };
        for qi in others { self.link_near(pi, qi); }
        Some(pi)
    }
    /// `Config::place_cap_hard`: forget a place of the mind's own for good: its links of the
    /// mind's own (or its dormant record) go, with any dormant record's links to it; its value and
    /// expectations are zeroed and its anchor set to "unlearnt". The node and its index stay, for
    /// the next new place.
    fn forget_place(&mut self, pi: usize) {
        let pn = self.place_nodes[pi];
        if let Ok(i) = self.cold.binary_search_by_key(&pn, |d| d.node) { self.cold.remove(i); } else {
            let mut keys = vec![];
            let bd = self.store.base_degree(pn);
            for l in self.store.links_vec(pn).into_iter().skip(bd) { keys.push(l.key); }
            for u in self.store.own_sources() {
                if u == pn { continue; }
                let bd = self.store.base_degree(u);
                for l in self.store.links_vec(u).into_iter().skip(bd) { if l.to == pn { keys.push(l.key); } }
            }
            keys.sort_unstable(); keys.dedup();
            for k in keys.into_iter().rev() { self.store.remove_link(k); }
            self.store.set_val(pn, 0);
            self.store.set_anchor(pn, Anchor::Place { x: self.unlearnt, y: self.unlearnt });
        }
        self.expect[pi] = Row::zeros(self.kinds.len() * 2);
        self.spent.retain(|&s| s != pn);
        for i in 0..self.cold.len() {
            let mut c = self.cold[i].thaw();
            let n = c.out.len() + c.inl.len();
            c.out.retain(|l| l.0 != pn); c.inl.retain(|l| l.0 != pn);
            if c.out.len() + c.inl.len() != n { let d = &self.cold[i]; self.cold[i] = Dormant::new(d.node, d.anchor, d.place, d.since, &c); }
        }
    }
    /// Link two learnt places by their real distance (both ways), or reweigh the link if it exists.
    pub fn link_near(&mut self, pi: usize, qi: usize) {
        if pi == qi || !self.place_learnt(pi) || !self.place_learnt(qi) { return; }
        let ((x, y), (qx, qy)) = (self.place_xy(pi), self.place_xy(qi));
        let w = (self.near_weight)(dist(x, y, qx, qy));
        let (p, q) = (self.place_nodes[pi], self.place_nodes[qi]);
        for (a, b) in [(p, q), (q, p)] {
            match self.store.find(a, b, lt::NEAR) { Some(k) => self.store.set_slow(k, w as i16), None => if w > 0 { self.store.add_link(a, b, lt::NEAR, w, 0); } }
        }
    }

    pub fn node(&self, name: &str) -> u32 { self.store.id(name) }
    /// A node's name as printed. A thing seen at a known place is saved as "water seen" for food as
    /// well as water (`remember_seen_water`); it is printed by what it is.
    pub fn name(&self, n: u32) -> String {
        let s = self.store.name(n);
        if s == "water seen" { if let Some(j) = self.entity_nodes.iter().position(|&(_, m)| m == n) {
            if self.concept(self.entity_kinds[j]) != self.roles.food { return "food seen".to_string(); }
        } }
        s.to_string()
    }
    pub fn act(&self, n: u32) -> i32 { self.st.get(n) }

    /// Recognition by look and place, never by identity.
    fn recognise(&self, vis: &[Seen]) -> Vec<u32> {
        let r2 = self.geo.place_radius * self.geo.place_radius;
        let mut node: Vec<u32> = vis.iter().map(|e| self.concept(e.kind)).collect();
        for (i, &(_, n)) in self.entity_nodes.iter().enumerate() {
            let k = self.entity_kinds[i];
            let (ax, ay) = self.store.anchor_xy(n).unwrap_or((0, 0));
            let creature = self.store.tags(n) & tag::CREATURE != 0;
            let best = vis.iter().enumerate().filter(|(_, e)| e.kind == k)
                .map(|(j, e)| (d2(e.x, e.y, ax, ay), e.id, j))
                .filter(|&(d, _, _)| creature || d <= r2).min();
            if let Some((_, _, j)) = best { node[j] = n; }
        }
        node
    }

    /// Senses and predictions: what the mind sees, and how surprising each thing is.
    pub fn perceive(&self, s: &Sense) -> Vec<Percept> {
        if s.body.asleep { return vec![]; }
        let nodes = self.recognise(&s.seen);
        let places = self.learnt_places();
        let intent_links = self.held.intent.map(|i| self.store.links_vec(i)).unwrap_or_default();
        s.seen.iter().zip(nodes).map(|(e, node)| {
            let place = Self::place_in(&places, self.geo.place_radius, e.x, e.y);
            let k = key(e.kind, e.approaching);
            let mut expected = place.map_or(0, |p| self.expect[p][k] as i32);
            // Stage 5: a moving thing of a familiar kind is no surprise wherever it is seen.
            if self.cfg.habituate && !self.kinds[e.kind as usize].landmark { expected = expected.max(self.familiar.get(e.kind as usize).copied().unwrap_or(0) as i32 * HABIT_MAX / 1000); }
            // Stage 3: a held intent predicts what it is about (a hunter out for a boar expects one).
            if let Some(i) = self.held.intent {
                let ia = self.st.get(i).min(INTENT_HOLD);
                let c = self.concept(e.kind);
                let w = intent_links.iter().filter(|l| l.to == c || l.to == node).map(|l| (l.slow as i32 + l.fast as i32).max(0)).max().unwrap_or(0);
                expected = expected.max((w * ia / INTENT_HOLD).min(900));
            }
            if self.kinds[e.kind as usize].tracked {
                if let Some((ax, ay)) = self.store.anchor_xy(node) { if d2(e.x, e.y, ax, ay) <= TRACK_NEAR * TRACK_NEAR { expected = expected.max(900); } }
            }
            // Stage 4: a held plan predicts where this one should be and how fast it should move;
            // that prediction replaces the others (a friend seen where it shouldn't be surprises).
            // (Review: this read the distance from the last sighting, however old, and the breach
            // check read it after the anchor had moved, so "too fast" never fired.)
            let moved = if self.last.percepts.iter().any(|p| p.node == node) { self.store.anchor_xy(node).map(|(ax, ay)| (ax - e.x).abs().max((ay - e.y).abs())).unwrap_or(0) } else { 0 };
            if let Some(x) = self.plan_expect(s.tick, node) {
                let off = (dist(e.x, e.y, x.x, x.y) - x.tol).max(0);
                let mut ex = x.w * (1000 - (off * 150).min(1000)) / 1000;
                if x.pace >= 0 && moved > x.pace { ex = ex.min(x.w / 3); }
                expected = ex;
            }
            Percept { entity: e.id, kind: e.kind, x: e.x, y: e.y, place, approaching: e.approaching, node, expected, error: 1000 - expected, moved }
        }).collect()
    }

    /// Stage 4: the prediction a held plan makes about `node` now, if any.
    pub fn plan_expect(&self, tick: u32, node: u32) -> Option<Expect> {
        if self.plan.expects.is_empty() { return None; }
        let i = self.held.intent?;
        self.plan.expects.iter().find(|x| x.intent == i && x.node == node && tick >= x.from && tick <= x.until && x.pace >= 0).copied()
    }
    /// Stage 4: which predictions are broken by absence: expected here, in clear view (within half
    /// of sight; within `SPOT` if expected hidden), precise enough to check (`tol` at most half of
    /// sight), and not seen. (node, x, y, confidence).
    pub fn plan_absences(&self, s: &Sense, percepts: &[Percept]) -> Vec<(u32, i32, i32, i32)> {
        let Some(i) = self.held.intent else { return vec![] };
        let half = self.geo.sight / 2;
        self.plan.expects.iter().filter(|x| x.intent == i && s.tick >= x.from && (x.until == u32::MAX || s.tick >= x.until) && !percepts.iter().any(|p| p.node == x.node))
            .filter(|x| { let r = if x.hidden { SPOT } else { half }; d2(s.body.x, s.body.y, x.x, x.y) <= r * r && x.tol <= half })
            .map(|x| (x.node, x.x, x.y, x.w)).collect()
    }

    /// Absence: an expected landmark missing from a place in clear view (within half of sight).
    pub fn absences(&self, s: &Sense, percepts: &[Percept]) -> Vec<(usize, KindIx, i32)> {
        let half = self.geo.sight / 2;
        let mut out = vec![];
        for pi in 0..self.place_nodes.len() {
            if !self.place_learnt(pi) { continue; }
            let (px, py) = self.place_xy(pi);
            let d = d2(s.body.x, s.body.y, px, py);
            if d > half * half { continue; }
            // (`Config::absence_by_sight`: only where I can see now.)
            let sight = self.cfg.absence_by_sight;
            if sight && !self.seeing.covers(d) { continue; }
            let r2 = self.geo.place_radius * self.geo.place_radius;
            let at = |p: &Percept| p.place == Some(pi) || (sight && d2(p.x, p.y, px, py) <= r2);
            for k in (0..self.kinds.len() as KindIx).filter(|&k| self.kinds[k as usize].landmark) {
                let e = self.expect[pi][key(k, false)] as i32;
                if e < IGNORE_BELOW || percepts.iter().any(|p| p.kind == k && at(p)) { continue; }
                out.push((pi, k, e));
            }
        }
        out
    }

    fn missing_node(&self, pi: usize, k: KindIx) -> u32 {
        let (px, py) = self.place_xy(pi);
        let r2 = self.geo.place_radius * self.geo.place_radius;
        self.entity_nodes.iter().enumerate().find(|(i, (_, n))| self.entity_kinds[*i] == k
            && self.store.anchor_xy(*n).is_some_and(|(x, y)| d2(x, y, px, py) <= r2))
            .map(|(_, (_, n))| *n).unwrap_or_else(|| self.concept(k))
    }

    /// Unconsolidated work: fast weight plus what each unreplayed episode would still write.
    pub fn backlog(&self) -> i64 { self.store.fast_total() + self.episodes.iter().map(|e| self.episode_weight(e)).sum::<i64>() }
    fn episode_nodes(&self, ep: &Episode) -> Vec<(u32, i32)> {
        let mut nodes = ep.ws.clone();
        let top = nodes.iter().map(|x| x.1).max().unwrap_or(1).max(1);
        if let Some(p) = ep.place { if !nodes.iter().any(|x| x.0 == p) { nodes.push((p, top)) } }
        nodes
    }
    pub fn episode_weight(&self, ep: &Episode) -> i64 { self.episode_links(ep) * ep.arousal as i64 / 6 }
    /// The links among an episode's nodes. (Cost only: remembered per episode while the store's
    /// nodes and links stay the same, `EpMemo`; the count reads no weight.)
    fn episode_links(&self, ep: &Episode) -> i64 {
        let stamp = self.store.topo_stamp();
        let same = |e: &EpLinks| e.tick == ep.tick && e.place == ep.place && e.ws.len() == ep.ws.len() && e.ws.iter().zip(&ep.ws).all(|(a, b)| *a == b.0);
        if let Some(st) = stamp {
            let m = self.ep_memo.0.borrow();
            if m.0 == Some(st) { if let Some(e) = m.1.iter().find(|e| same(e)) { return e.links; } }
        }
        let nodes = self.episode_nodes(ep);
        let mut links = 0i64;
        for &(u, _) in &nodes { self.store.targets(u, &mut |to| if nodes.iter().any(|x| x.0 == to) { links += 1; }); }
        if let Some(st) = stamp {
            let mut m = self.ep_memo.0.borrow_mut();
            if m.0 != Some(st) { m.0 = Some(st); m.1.clear(); }
            if m.1.len() >= 64 { m.1.remove(0); }
            m.1.push(EpLinks { tick: ep.tick, place: ep.place, ws: ep.ws.iter().map(|x| x.0).collect(), links });
        }
        links
    }
    /// Sleep pressure: fatigue (0..1000) read from the backlog.
    pub fn pressure(&self) -> i32 { (self.backlog() * 1000 / BACKLOG_CAP).clamp(0, 1000) as i32 }

    /// Write a slow weight the mind learnt (in steps of 4 under the ablation).
    fn write_slow(&mut self, key: LinkKey, w: i64) {
        let w = w.clamp(0, 1000);
        let w = if self.cfg.overlay_steps_of_4 { w / 4 * 4 } else { w };
        self.store.set_slow(key, w as i16);
    }

    /// One tick of the mind. Reads what it senses, returns its action. Dense activation is
    /// borrowed from this thread for the length of the step.
    pub fn step(&mut self, s: &Sense) -> Action {
        let timed = think::TIME_THINK.load(std::sync::atomic::Ordering::Relaxed);
        let t0 = if timed { Some(std::time::Instant::now()) } else { None };
        let mut a = Activation::attach(&self.st, self.store.len());
        let act = self.step_with(s, &mut a);
        a.detach_into(&mut self.st);
        if let Some(t0) = t0 {
            // Stage 5 (measures only): a mind-step's cost, split by whether it was surprised.
            let dt = t0.elapsed().as_nanos() as u64;
            let surprised = self.last.percepts.iter().any(|p| p.error >= IGNORE_BELOW) || !self.last.absent.is_empty();
            STEP_NS.with(|c| { let mut v = c.get(); let k = surprised as usize; v[k].0 += dt; v[k].1 += 1; c.set(v); });
        }
        act
    }

    /// Stage 5: a tick on which a distant mind does not think (the cheap tier, 7.7): only the
    /// upkeep a tick would do whatever was thought (fast weights fade every `FAST_FADE_EVERY`
    /// ticks, volatility every 8, arousal and stress calm down), so that thinking less often does
    /// not also mean forgetting less.
    pub fn upkeep(&mut self, tick: u32) {
        if self.learn {
            if tick % FAST_FADE_EVERY == 0 { self.store.map_fast(&mut |f| f - (f / 128 + f.signum())); }
            if tick % 8 == 0 { for v in self.volatility.iter_mut() { *v -= *v / 256; } }
            // Round 2 (9.5): familiarity fades per tick, thinking or not.
            if self.cfg.habituate && self.every > 1 { for f in self.familiar.iter_mut() { *f -= *f / HABIT_FADE; } }
        }
        self.mods.arousal -= self.mods.arousal / 10;
        self.mods.stress -= self.mods.stress / 40 + (self.mods.stress > 0) as i32;
        if let Some(x) = self.held.pin_stress { self.mods.stress = x; }
    }

    /// Stage 3 of round 2: the weight (per mille) a think now would give an input present since
    /// tick `since`, over at most the ticks since the last think (Σ persist^k over them; 1000 when
    /// thinking every tick or with `Config::integrate_window` off), for layers adding lasting cues.
    pub fn window_gain(&self, tick: u32, since: u32) -> i64 {
        if self.every <= 1 || !self.cfg.integrate_window { return 1000; }
        // (Review: only the ticks of the window the input was present, from `since`.)
        let dt = self.last_think.map_or(1, |t| tick.saturating_sub(t)).clamp(1, MAX_DT).min(tick.saturating_sub(since) + 1);
        let (mut x, mut g) = (1000i64, 0i64);
        for _ in 0..dt { g += x; x = x * self.params.persist as i64 / 1000; }
        g
    }
    /// Round 2 (9.5): one tick of a mind at its thinking rate. If a think is due (`due`), it thinks
    /// (`step`) and the action is committed; otherwise the tick is idle (`idle`).
    pub fn live(&mut self, s: &Sense) -> Action {
        if self.cfg.forage.is_some() { self.learn_rate(s); }
        if self.cfg.new_ground.is_some() { self.ground_fed(s); }
        if self.due(s) { let a = self.step(s); self.commit(s, a); a } else { self.idle(s) }
    }
    /// Is a think due this tick: thinking every tick, asleep, nothing chosen yet, this mind's turn
    /// (`(tick + phase) % every == 0`), or a reflex interrupts (`reflex`).
    pub fn due(&self, s: &Sense) -> bool {
        if let Some(n) = self.nap_pace(s) {
            return (s.tick + self.phase) % n == 0 || self.reflex(s) || self.nap_wake(s) || self.procs.wake;
        }
        self.every <= 1 || s.body.asleep || self.cont.is_none() || (s.tick + self.phase) % self.every == 0 || self.reflex(s)
            || (self.full_when_engaged && self.held.intent.is_some())
            // (With a small brain, an ended procedure is the small brain's to answer.)
            || (self.small.as_ref().is_none_or(|sm| sm.shadow) && self.ended(s))
            // (Stage 4: a procedure reported back.)
            || self.procs.wake
    }
    /// `Config::sleep_pace` (WO26): the heartbeat of a paced nap, if this mind is in one: the pace
    /// is set, the mind napping by its own rules (`napping`, its action `Sleep`; a body the caller
    /// reports asleep, `Body::asleep`, keeps the old rule). Never 0, at most `MAX_DT` (a think's
    /// sleep consolidation counts at most `MAX_DT` ticks).
    pub fn nap_pace(&self, s: &Sense) -> Option<u32> {
        match self.cfg.sleep_pace {
            Some(n) if self.napping && !s.body.asleep && matches!(self.cont, Some(Action::Sleep)) => Some((n as u32).clamp(1, MAX_DT)),
            _ => None,
        }
    }
    /// `Config::sleep_pace`: the wake triggers of a paced nap read from the body alone, beyond
    /// `reflex` (pain rising, a creature in sight, something coming at the body). Each fires on the
    /// tick a signal crosses the line the nap's own waking rules (`step_with`) use, against what
    /// was felt at the last think (`nap_last`): drowsiness falling below `WAKE_AT` (dawn); hunger or
    /// the second appetite (thirst) rising to `WAKE_HUNGER`; cold (`Body::rh[0]`) rising to
    /// `WAKE_HUNGER`; and, with the appetite at `WAKE_HUNGER`, whatever ends exhausted sleep
    /// (`lethal_near`, `harmed`), on which the think wakes it.
    pub fn nap_wake(&self, s: &Sense) -> bool {
        let b = &s.body;
        let [drowsy0, app0, cold0] = self.nap_last;
        (b.drowsy < WAKE_AT && drowsy0 >= WAKE_AT)
            || (self.pressed(s) && (app0 < WAKE_HUNGER || self.lethal_near() || self.harmed(b)))
            || (b.rh[0] >= WAKE_HUNGER && cold0 < WAKE_HUNGER)
    }
    /// Stage 3 of round 2 (9.1's "a procedure reports back"): what the body was doing between
    /// thinks has ended, so the mind thinks now rather than standing idle until its turn: a walk
    /// has reached its goal, a meal can't go on (sated, or the food gone), a strike's target is out
    /// of reach, or a flight has run its course or lost sight of every creature.
    pub fn ended(&self, s: &Sense) -> bool {
        match self.cont {
            // (`Config::walk_once`: a walk chosen while already standing at its place, the
            // goal cleared in `commit`, has nothing to report; it reported when it got there.)
            Some(Action::WalkTo { x, y }) => s.body.x == x && s.body.y == y
                && !(self.cfg.walk_once && self.goal.is_none() && self.place_nodes.iter().any(|&p| self.store.anchor_xy(p) == Some((x, y)))),
            Some(Action::Eat { entity }) => !self.can_eat(s, entity),
            Some(Action::Snap { entity }) => !s.seen.iter().any(|e| e.id == entity && (e.x - s.body.x).abs().max((e.y - s.body.y).abs()) <= 2),
            // (A flight reports back when its course is run, or when nothing it could be fleeing,
            // a creature, is in sight any more: a slow deer otherwise ran on, blind, for ticks.)
            Some(Action::Flee { .. }) => (self.roles.resp.is_none() && self.flee_left == 0) || !s.seen.iter().any(|e| self.kinds.get(e.kind as usize).is_some_and(|k| k.creature)),
            // (Holding against, charging at or freezing before something: ended when it is out of sight.)
            Some(Action::Charge { entity, .. }) | Some(Action::Hold { entity }) => !s.seen.iter().any(|e| e.id == entity),
            Some(Action::Freeze) => !s.seen.iter().any(|e| self.kinds.get(e.kind as usize).is_some_and(|k| k.creature)),
            // (`Config::stand_choice`: up on its feet, the mind thinks what next.)
            Some(Action::GetUp) => !s.body.lying,
            _ => false,
        }
    }
    /// Round 2 (9.5): the reflexes, checked every tick from the senses alone (no thought): pain
    /// rising, a creature in sight, or anything coming at the body from within 2 cells. Any of
    /// them interrupts and makes the mind think now (stage 5's wake-up rules, for every mind).
    pub fn reflex(&self, s: &Sense) -> bool {
        if s.body.asleep { return false; }
        if s.body.pain > self.prev_pain || s.seen.iter().any(|e| self.kinds.get(e.kind as usize).is_some_and(|k| k.creature) || (e.approaching && dist(e.x, e.y, s.body.x, s.body.y) <= 2 && (!self.cfg.approach_own || self.closing_by_itself(s, e)))) { return true; }
        // Stage 3 of round 2: **what a held intent is about, in sight.** A hunter whose plan is the
        // deer wakes when it sees the deer, as a frightened one does for the boar (the intent's
        // links, which also make it predict the thing: `perceive`). Without this a slow hunter
        // never caught anything: the deer, for whom people are creatures, thought every tick.
        if let Some(i) = self.held.intent {
            if s.seen.is_empty() { return false; }
            let ls = self.store.links_vec(i);
            return s.seen.iter().any(|e| {
                let c = self.kinds.get(e.kind as usize).map_or(u32::MAX, |k| k.concept);
                // (Review: the thing itself, by the id its entity record holds, not any of its kind.)
                ls.iter().any(|l| l.to == c || self.entity_nodes.iter().any(|&(id, n)| id == e.id && n == l.to))
            });
        }
        false
    }
    /// `Config::approach_own` (WO29, phase 2 A): is `e` closing on the body by its own motion?
    /// Its distance to where the body is now is compared with where it was last tick (from the
    /// senses buffered since the last think, or the last think's percepts if that was last tick).
    /// Walking up to a bush moves only the body, so the bush is not closing; a thing coming at the
    /// body is. A thing not seen last tick counts as closing (it is new within reach).
    pub fn closing_by_itself(&self, s: &Sense, e: &Seen) -> bool {
        let t = s.tick.wrapping_sub(1);
        let prev = match self.buffered.last() {
            Some(b) if b.tick == t => b.seen.iter().find(|x| x.id == e.id).map(|x| (x.x, x.y)),
            _ if self.last_think == Some(t) => self.last.percepts.iter().find(|p| p.entity == e.id).map(|p| (p.x, p.y)),
            _ => None,
        };
        match prev { None => true, Some((px, py)) => d2(e.x, e.y, s.body.x, s.body.y) < d2(px, py, s.body.x, s.body.y) }
    }
    /// Round 2 (9.5): a tick without a think: the senses are buffered for the next think, the
    /// mind's upkeep runs, and the body goes on with what was last chosen (walking, running,
    /// charging, holding, keeping still, a nap), or stays.
    pub fn idle(&mut self, s: &Sense) -> Action {
        if !s.body.asleep && !s.seen.is_empty() { let mut b = s.clone(); b.cues.clear(); b.alarms.clear(); b.worth = None; self.buffered.push(b); }
        self.upkeep(s.tick);
        // Round 2, stage 3: the small brain, if this mind has one, may choose instead.
        if self.small.is_some() { if let Some(a) = self.small_choice(s) { self.cont = Some(a); return a; } }
        match self.cont {
            Some(a @ Action::Flee { .. }) => {
                // (Stage 3 of round 2: a fox's flight lasts `flee_left` ticks, not thinks.)
                if self.roles.resp.is_none() { self.flee_left = (self.flee_left - 1).max(0); }
                a
            }
            Some(a @ (Action::WalkTo { .. } | Action::Charge { .. } | Action::Hold { .. } | Action::Freeze)) => a,
            // Stage 3 of round 2: a body goes on eating (or striking) between thinks while the
            // body's own precondition holds, so a bite is per tick, not per think. Eating: the
            // thing is in sight, within a cell, available, and its own need is at least
            // `EAT_AT` (the precondition `choose` applies). Striking: the target is within reach.
            Some(a @ Action::Eat { entity }) if self.can_eat(s, entity) => a,
            Some(a @ Action::Snap { entity }) if s.seen.iter().any(|e| e.id == entity && (e.x - s.body.x).abs().max((e.y - s.body.y).abs()) <= 2) => a,
            Some(Action::Sleep) if self.napping => Action::Sleep,
            // (`Config::stand_choice`: getting up goes on while the body lies.)
            Some(Action::GetUp) if s.body.lying => Action::GetUp,
            _ => Action::Stay,
        }
    }
    /// `Config::stand_choice`: lying, with `a` wanted next, what standing up is worth against
    /// resting where it lies: (stand, rest), per mille scales summed. Standing is worth what it is
    /// for (`STAND_DANGER` for a flight or a fight; else the strongest need felt, an appetite or a
    /// rhythm, at least `STAND_GOAL`; staying put `STAND_IDLE`) plus fear (arousal); resting is worth
    /// tiredness and pain together, `REST_DOWN` per mille of them. Read from the moods the think
    /// just set (`mods`), so it is the think's own weighing.
    pub fn stand_worth(&self, b: &Body, a: &Action) -> (i32, i32) {
        let fear = self.mods.arousal.clamp(0, 1000);
        let want = if matches!(a, Action::Flee { .. } | Action::Charge { .. } | Action::Hold { .. } | Action::Snap { .. }) { STAND_DANGER } else if *a == Action::Stay { STAND_IDLE }
            else { STAND_GOAL.max(self.hunger_drive(b).min(1000)).max(b.rh.iter().copied().max().unwrap_or(0).min(1000)) };
        let rest = ((self.mods.fatigue.clamp(0, 1000) + b.pain.clamp(0, 1000)) as i64 * REST_DOWN as i64 / 1000) as i32;
        (want + fear, rest)
    }
    /// `Config::stand_choice`: the body lies and `a` was chosen as if it stood. An act that can be
    /// done lying (eating in reach, sleeping, calling, freezing) is done; staying is weighed as
    /// standing for nothing in particular (`STAND_IDLE`) against rest; one that needs the feet becomes `GetUp` if standing is worth more than
    /// resting (`stand_worth`), else it rests where it lies (`Stay`; sleep is `choose`'s own
    /// choice, made as for a standing body).
    fn stand_or_rest(&self, b: &Body, a: Action, why: String) -> (Action, String) {
        if !needs_standing(&a) && a != Action::Stay { return (a, why); }
        let (up, rest) = self.stand_worth(b, &a);
        if up > rest { return (Action::GetUp, format!("lying: stand ({up}) over rest ({rest}), for: {why}")); }
        (Action::Stay, format!("lying: rest ({rest}) over standing ({up}), for: {why}"))
    }
    /// The need a thing of this kind answers, from the body (thirst for water, hunger for food;
    /// one appetite for a species with one).
    pub fn need_for(&self, b: &Body, kind: KindIx) -> i32 {
        if self.roles.hunger2 == u32::MAX || self.concept(kind) == self.roles.food { b.hunger } else { b.hunger2 }
    }
    /// Stage 3 of round 2: the body's precondition for a bite, checked every tick from the senses.
    pub fn can_eat(&self, s: &Sense, entity: u32) -> bool {
        s.seen.iter().any(|e| e.id == entity && e.available && self.kinds.get(e.kind as usize).is_some_and(|k| k.edible)
            && (e.x - s.body.x).abs().max((e.y - s.body.y).abs()) <= 1 && self.faded(self.need_for(&s.body, e.kind)) >= EAT_AT)
            // (`Config::forage`: and still worth what it expects; else the meal ends and it thinks.)
            // (`Config::new_ground`: or no less than the best walk would pay: a poor meal chosen
            // for want of better goes on.)
            && self.forage_worth(s, entity).is_none_or(|w| { let bar = self.forage_bar(&s.body); w >= if self.cfg.new_ground.is_some() { bar.min(self.ground.net) } else { bar } })
            // (Nor while food in sight looks worth more: then it thinks, and the two compete.)
            && s.seen.iter().find(|e| e.id == entity).is_none_or(|e| self.forage_better(s, entity, e.x, e.y).is_none())
    }
    /// `Config::forage`: the worth the senses give food `entity` in `s` (`None` with `forage` off,
    /// or nothing said of it).
    pub fn forage_worth(&self, s: &Sense, entity: u32) -> Option<i64> {
        if self.cfg.forage.is_none() { return None; }
        s.worth.as_ref()?.of.iter().find(|x| x.0 == entity).map(|x| x.1)
    }
    /// `Config::forage`: what food `entity` at cell (`x`, `y`) looks worth from where the body
    /// stands: underfoot, what the senses give (what it finds there); elsewhere no more than
    /// halfway between that and the rate it expects, since others may have been there, which it
    /// can't see [the half: U, WO26's]. Food in reach (a cell or less) keeps `SWITCH_MARGIN` over
    /// food further off, as a goal on the way does (WO26's `BETTER_PM`: a quarter better).
    pub fn forage_seen_worth(&self, s: &Sense, entity: u32, x: i32, y: i32) -> Option<(i64, i64)> {
        let w = self.forage_worth(s, entity)?;
        let b = &s.body;
        let e = if (x, y) == (b.x, b.y) { w } else { w.min((w + self.forage_rate) / 2) };
        let held = if (x - b.x).abs().max((y - b.y).abs()) <= 1 { e.saturating_mul(1000 + SWITCH_MARGIN as i64) / 1000 } else { e };
        Some((e, held))
    }
    /// `Config::forage`: food in sight (other than `entity`, at `x`, `y`) that looks worth more
    /// than `entity` held as food in reach is (with its margin): (its worth, its id). Eating in
    /// reach then goes to the choice, to compete with going to it; between thinks the meal stops.
    pub fn forage_better(&self, s: &Sense, entity: u32, x: i32, y: i32) -> Option<(i64, u32)> {
        let mine = self.forage_seen_worth(s, entity, x, y)?.1;
        s.seen.iter().filter(|e| e.id != entity && e.available && self.kinds.get(e.kind as usize).is_some_and(|k| k.edible) && self.faded(self.need_for(&s.body, e.kind)) >= EAT_AT)
            .filter_map(|e| self.forage_seen_worth(s, e.id, e.x, e.y).map(|w| (w.0, e.id))).max().filter(|b| b.0 > mine)
    }
    /// `Config::forage`: what a food must be worth to be worth eating now: the expected rate, or
    /// nothing past the old cap of hunger (`Forage::harm_settles`).
    pub fn forage_bar(&self, b: &Body) -> i64 {
        let bar = match self.cfg.forage {
            // (`Config::new_ground`: nothing but what the best walk would pay.)
            Some(f) if f.harm_settles && b.hunger > 1000 => if self.cfg.new_ground.is_some() { self.ground.net } else { 0 },
            Some(_) => self.forage_rate,
            None => 0,
        };
        // (`Config::thin_food`: fear makes it pickier.)
        if self.cfg.thin_food { bar.saturating_mul(1000 + self.mods.stress.clamp(0, 1000) as i64) / 1000 } else { bar }
    }
    /// `Config::forage`: the span a rate it no longer gets wears off over: `Forage::span` times
    /// the cube of (1 - felt hunger), never under `Forage::floor`.
    pub fn forage_wear(&self) -> i64 {
        let Some(f) = self.cfg.forage else { return 1 };
        let far = 1000 - self.mods.hunger.clamp(0, 1000) as i64;
        let span = f.span.max(1) as i64;
        (span * far / 1000 * far / 1000 * far / 1000).max((f.floor as i64).min(span)).max(1)
    }
    /// `Config::forage`: learn the expected rate from this tick's sense (every tick, thought or
    /// not): what eating paid (`Worth::got`), or, hungry (`EAT_AT`), awake (drowsiness under
    /// `NAP_AT`, not napping) and after food while getting none (standing, walking, on the
    /// alert; not asleep, fleeing, chasing or eating what the senses don't price), nothing.
    /// A running mean over `Forage::span`, a lower rate over `forage_wear`; the first meal sets it.
    fn learn_rate(&mut self, s: &Sense) {
        let Some(w) = &s.worth else { return };
        let x = match w.got {
            Some(x) => x.max(0),
            None => {
                let after = !self.napping && !s.body.asleep && s.body.hunger >= EAT_AT && s.body.drowsy < NAP_AT
                    && !matches!(self.cont, Some(Action::Sleep | Action::Flee { .. } | Action::Eat { .. } | Action::Charge { .. }));
                if !after { return; }
                0
            }
        };
        if self.forage_rate == 0 && x > 0 && !self.forage_fed { self.forage_rate = x; }
        if w.got.is_some() { self.forage_fed = true; }
        let span = if x < self.forage_rate { self.forage_wear() } else { self.cfg.forage.map_or(1, |f| f.span.max(1) as i64) };
        self.forage_rate += (x - self.forage_rate) / span;
    }

    fn step_with(&mut self, s0: &Sense, st: &mut Activation) -> Action {
        // Round 2 (9.5): a think integrates the ticks since the last one (`dt`, 1 when thinking
        // every tick), and takes in what was sensed meanwhile.
        let dt = if self.every > 1 || self.cfg.sleep_pace.is_some() { self.last_think.map_or(1, |t| s0.tick.saturating_sub(t)).clamp(1, MAX_DT) } else { 1 };
        self.dt = dt; self.last_think = Some(s0.tick);
        self.at = Some((s0.body.x, s0.body.y));
        self.procs.wake = false;
        let buffered = std::mem::take(&mut self.buffered);
        let merged;
        let s: &Sense = if buffered.is_empty() || s0.body.asleep { s0 } else {
            // Things seen since the last think and not in sight now are perceived where last seen.
            let mut m = s0.clone();
            for b in buffered.iter().rev() { for e in &b.seen { if !m.seen.iter().any(|x| x.id == e.id) { m.seen.push(Seen { approaching: false, available: false, ..*e }); } } }
            merged = m; &merged
        };
        let fx = s.body;
        // (`Config::sleep_debt`: eating that gained nothing since the last think counts on.)
        if self.cfg.sleep_debt {
            let app = self.appetite(&fx);
            if app < self.nogain_last { self.eat_nogain = 0; } else if matches!(self.cont, Some(Action::Eat { .. })) { self.eat_nogain = self.eat_nogain.saturating_add(dt); }
            self.nogain_last = app;
        }
        if self.cfg.sleep_pace.is_some() { self.nap_last = [fx.drowsy, self.hunger_drive(&fx), fx.rh[0]]; }
        // (`harm1`: the moods read the old scale, capped.)
        let cap = if self.cfg.harm1 { 1000 } else { i32::MAX };
        self.mods.hunger = fx.hunger.min(cap);
        if self.roles.hunger2 != u32::MAX {
            self.mods.hunger2 = fx.hunger2.min(cap);
            let f2 = self.roles.food2;
            self.food2 = self.entity_nodes.iter().zip(&self.entity_kinds).filter(|(_, &k)| self.kinds[k as usize].concept == f2).map(|(&(_, n), _)| n).collect();
            self.food2.sort_unstable(); self.food2.dedup();
        }
        let mut rep = Report::default();
        self.walk_for = None;
        self.walk_thing = None;
        let b = self.backlog();
        self.consol.forced = if b > BACKLOG_CAP && self.learn { self.compact(b) } else { 0 };
        // (Stage 5: the backlog just read, unless compaction changed it.)
        let pr = if self.consol.forced > 0 { self.pressure() } else { (b * 1000 / BACKLOG_CAP).clamp(0, 1000) as i32 };
        self.mods.fatigue = self.fatigue_of(pr, &fx);
        // (`Config::sleep_debt`: a need that eating does nothing for fades from the moods too, as
        // the eat branch weighs it, so the places that answer it pull less and rest can win.)
        if self.cfg.sleep_debt { self.mods.hunger = self.faded(self.mods.hunger); if self.roles.hunger2 != u32::MAX { self.mods.hunger2 = self.faded(self.mods.hunger2); } }
        if fx.asleep { rep.action = Some(Action::Sleep); rep.why = "asleep".into(); rep.backlog = self.backlog(); self.last = rep; return Action::Sleep; }
        // Round 2 (9.8): standing somewhere it knows no place, at a dormant place: revisiting is a cue.
        if self.learn && !self.cold.is_empty() && self.place_index_at(fx.x, fx.y).is_none() { self.revive_place_at(fx.x, fx.y); }
        if self.napping {
            let exhausted = self.cfg.exhausted_sleeps && self.mods.fatigue >= REST_YIELD_FULL && !self.lethal_near() && !self.harmed(&fx);
            // (`Config::sleep_debt`: a need wakes it as it would keep it up, weighed against
            // tiredness, `wakes_for_food`.)
            let need_wakes = if self.cfg.sleep_debt { self.wakes_for_food(s) } else { self.pressed(s) };
            let woken = self.perceive(s).iter().any(|p| p.error >= IGNORE_BELOW) || fx.pain > self.prev_pain || (need_wakes && !exhausted);
            if woken || self.mods.fatigue < WAKE_AT { self.napping = false; if self.cfg.sleep_debt { self.eat_nogain = 0; } } else {
                self.consol.last_units = 0;
                self.consolidate(SLEEP_BUDGET * dt as i64, true);
                self.mods.fatigue = self.fatigue_of(self.pressure(), &fx);
                self.mods.arousal -= self.mods.arousal / 10; self.mods.stress -= self.mods.stress / 20;
                st.damp(900);
                rep.action = Some(Action::Sleep); rep.why = format!("napping (fatigue {})", self.mods.fatigue);
                rep.backlog = self.backlog(); rep.consolidated = self.consol.last_units;
                self.last = rep; return Action::Sleep;
            }
        }

        // Stage 3 of round 2: the ticks between thinks are taken in **in order, before the
        // present**: each buffered tick's sight is perceived against the expectations of its own
        // moment, its surprise (and any absence) is felt as it would have been then, decayed by
        // the ticks since at the rates the upkeep decays arousal (9/10 a tick) and stress (as
        // `upkeep`), and it teaches expectations and familiarity. Before, the buffer taught after
        // the think, so the present was judged against stale expectations, and a surprise seen
        // between thinks was felt once at most, wherever it was last seen.
        let (mut b_arousal, mut b_stress) = (0i64, 0i64);
        let mut b_seen: Vec<Vec<(KindIx, Option<usize>)>> = vec![];
        // Stage 3 of round 2: **inputs integrated over the window.** Thinking every tick, what is
        // sensed throughout (a sight, a need, the place one stands in) is injected every tick and
        // carried at `persist` a tick, so it builds; a think after `dt` ticks injects each input
        // weighted by the persistence it would have carried: Σ persist^age over the ticks it was
        // present (per mille; 1000 for one tick). `b_w` holds the buffered sights' weights; the
        // body's needs and the place, present throughout, get `g` = Σ_{k<dt} persist^k.
        let mut b_w: Vec<(u32, i64)> = vec![];
        let pers = self.params.persist as i64;
        let decay = move |age: u32| { let mut x = 1000i64; for _ in 0..age { x = x * pers / 1000; } x };
        let integrate = self.cfg.integrate_window;
        let g: i64 = if integrate { (0..dt).map(decay).sum() } else { 1000 };
        if !buffered.is_empty() && !s0.body.asleep {
            for b in &buffered {
                let ps = self.perceive(b);
                b_seen.push(ps.iter().map(|p| (p.kind, p.place)).collect());
                let pk = decay(s0.tick.saturating_sub(b.tick).min(MAX_DT));
                for e in &b.seen { match b_w.iter_mut().find(|x| x.0 == e.id) { Some(x) => x.1 += pk, None => b_w.push((e.id, pk)) } }
                let ab = self.absences(b, &ps);
                let sur: i64 = ps.iter().filter(|p| p.error >= IGNORE_BELOW).map(|p| (p.error / 2 * self.calm_factor(p.kind) / 1000) as i64).sum::<i64>()
                    + ab.iter().map(|x| (x.2 / 2 * self.calm_factor(x.1) / 1000) as i64).sum::<i64>();
                let age = s0.tick.saturating_sub(b.tick).min(MAX_DT);
                let (mut sa, mut ss) = (sur, sur);
                for _ in 0..age { sa -= sa / 10; ss -= ss / 40 + (ss > 0) as i64; }
                b_arousal += sa; b_stress += ss.max(0);
                if self.learn {
                    self.day_novelty = (self.day_novelty + ps.iter().filter(|p| p.error >= IGNORE_BELOW).map(|p| p.error as i64).sum::<i64>() + ab.iter().map(|x| x.2 as i64).sum::<i64>()).min(1 << 40);
                    self.learn_expectations(b, &ps);
                    if self.cfg.habituate { self.habituate_grow(&ps); }
                }
            }
        }
        // Is a percept in sight now (not merged in from the buffer, where it was last seen)?
        let in_now = |p: &Percept| buffered.is_empty() || s0.seen.iter().any(|e| e.id == p.entity);
        // Its injection weight over the window (per mille), and an injection so weighted.
        let wt = |p: &Percept| -> i64 { if buffered.is_empty() || !integrate { 1000 } else { 1000 * in_now(p) as i64 + b_w.iter().find(|x| x.0 == p.entity).map_or(0, |x| x.1) } };
        let w_of = |x: i32, w: i64| -> i32 { if w == 1000 { x } else { (x as i64 * w / 1000).min(i32::MAX as i64) as i32 } };

        // 1–2. Sense, predict, inject. A landmark where the mind knows no place teaches it one.
        if self.learn {
            for (i, e) in s.seen.iter().enumerate() {
                if self.kinds[e.kind as usize].landmark && self.place_index_at(e.x, e.y).is_none() {
                    // (`Config::keep_seen`: what stands at a place it knows keeps that place; what stands at none adds its own below.)
                    if self.cfg.keep_seen && self.in_look.is_empty() { self.in_look = s.seen[i + 1..].iter().chain(&s.seen[..i]).filter_map(|e| self.place_index_at(e.x, e.y)).collect(); }
                    if let Some(pi) = self.learn_place(e.x, e.y) { rep.learnt.push(self.place_nodes[pi]); if self.cfg.keep_seen { self.in_look.push(pi); } }
                }
            }
            self.in_look.clear();
        }
        // (`Config::seen_water`: water seen inside a place I know becomes a thing of mine there.)
        if self.learn && (self.cfg.seen_water || self.cfg.seen_food) { self.remember_seen_water(s); }
        // A species that grows place nodes may have just added one.
        st.ensure(self.store.len());
        let percepts = self.perceive(s);
        let mut inject: Vec<(u32, i32)> = vec![];
        let mut surprised: Vec<(u32, i32, i32)> = vec![];
        let mut surprise = 0;
        let mut max_error = 0;
        for p in &percepts {
            if self.entity_nodes.iter().any(|&(_, n)| n == p.node) {
                self.store.set_anchor(p.node, Anchor::Entity { id: p.entity, x: p.x as i16, y: p.y as i16 });
            }
            let w = wt(p);
            if p.error < IGNORE_BELOW {
                inject.push((p.node, w_of(SEEN_TOUCH, w)));
            } else {
                inject.push((p.node, w_of(p.error, w)));
                surprised.push((p.node, p.x, p.y));
                if let Some(pl) = p.place {
                    inject.push((self.place_nodes[pl], w_of(p.error / 2, w)));
                    surprised.push((self.place_nodes[pl], p.x, p.y));
                }
                // (Stage 3 of round 2: a thing merged in from the buffer was felt on its own tick.)
                if in_now(p) {
                    surprise += p.error / 2 * self.calm_factor(p.kind) / 1000;
                    max_error = max_error.max(p.error);
                }
                if self.kinds[p.kind as usize].landmark && rep.learnt.iter().any(|&n| p.place.is_some_and(|pi| self.place_nodes[pi] == n)) { self.volatile_event(p.kind); }
            }
        }
        // Stage 4: a broken prediction of the plan's is felt as a broken plan too, and remembered;
        // so is one broken by absence (someone not where the plan put them).
        if !self.plan.expects.is_empty() {
            let mut done: Vec<u32> = vec![];
            for p in &percepts {
                let Some(x) = self.plan_expect(s.tick, p.node) else { continue };
                if p.error >= IGNORE_BELOW {
                    if let Some(b) = self.plan.broken { inject.push((b, p.error / 2)); }
                    self.plan.breaches.push((s.tick, p.node, p.error, if x.pace >= 0 && p.moved > x.pace { BREACH_PACE } else { BREACH_PLACE }));
                    done.push(p.node);
                } else if x.until != u32::MAX { done.push(p.node); }
            }
            for (n, x, y, e) in self.plan_absences(s, &percepts) {
                inject.push((n, e));
                if let Some(b) = self.plan.broken { inject.push((b, e / 2)); }
                surprise += e / 2;
                max_error = max_error.max(e);
                surprised.push((n, x, y));
                self.plan.breaches.push((s.tick, n, e, BREACH_MISSING));
                done.push(n);
            }
            // (Round 2, stage 5: an expectation with a negative pace is held until the plan changes,
            // so its absence is felt again on every think: mounting prediction error.)
            if let Some(i) = self.held.intent { self.plan.expects.retain(|x| !(x.intent == i && done.contains(&x.node)) || x.pace < 0); }
            if self.plan.breaches.len() > 64 { self.plan.breaches.remove(0); }
        }
        // A newly learnt place: the thing seen there is linked to it (a first, fast trace).
        for p in &percepts {
            if let Some(pi) = p.place { if rep.learnt.contains(&self.place_nodes[pi]) {
                let pn = self.place_nodes[pi];
                for (a, b) in [(pn, p.node), (p.node, pn)] {
                    if let Some(l) = self.store.links_vec(a).into_iter().find(|l| l.to == b) { self.store.set_fast(l.key, (l.fast as i32 + p.error / 2).min(1000) as i16); }
                }
            }}
        }
        // Absence: something expected isn't there.
        let absent = self.absences(s, &percepts);
        for &(pi, k, e) in &absent {
            let n = self.missing_node(pi, k);
            inject.push((n, e));
            inject.push((self.place_nodes[pi], e / 2));
            let nv = self.store.val(n);
            if nv > 0 { inject.push((self.roles.loss, e * nv / 600)); }
            surprise += e / 2 * self.calm_factor(k) / 1000;
            max_error = max_error.max(e);
            // (`Config::search_wanted`: no puzzle about what I don't want now.)
            if self.cfg.search_wanted && !(self.kinds[k as usize].edible && self.need_for(&fx, k) >= EAT_AT) { continue; }
            let fresh = self.puzzle.is_none_or(|pz| pz.place != pi || pz.kind != k);
            if fresh { self.volatile_event(k); }
            let gain = e / 8 * (1000 + self.volatility[k as usize] as i32 * 2) / 1000 * dt as i32;
            let pz = self.puzzle.get_or_insert(Puzzle { place: pi, kind: k, strength: 0, since: s.tick });
            if pz.place != pi || pz.kind != k { *pz = Puzzle { place: pi, kind: k, strength: pz.strength / 2, since: s.tick }; }
            pz.strength = (pz.strength + gain).min(1000);
        }
        // Round 2 (9.4): the day's novelty is its summed prediction error.
        // (Review: per tick. What is in sight now counts here; each buffered tick's sight counts below.)
        self.day_novelty = (self.day_novelty + percepts.iter().filter(|p| p.error >= IGNORE_BELOW && (buffered.is_empty() || s0.seen.iter().any(|e| e.id == p.entity))).map(|p| p.error as i64).sum::<i64>() + absent.iter().map(|x| x.2 as i64).sum::<i64>()).min(1 << 40);
        if let Some(pz) = &mut self.puzzle {
            // (Stage 3 of round 2: once for each tick it was seen elsewhere, buffered ticks too.)
            let elsewhere = percepts.iter().any(|p| p.kind == pz.kind && p.place != Some(pz.place) && in_now(p)) as usize
                + b_seen.iter().filter(|t| t.iter().any(|&(k, pl)| k == pz.kind && pl != Some(pz.place))).count();
            for _ in 0..elsewhere { pz.strength -= pz.strength / 8 + 20; }
            let fade = if self.cfg.search_near { SEARCH2_FADE } else { 1 };
            for _ in 0..dt { pz.strength -= (pz.strength / 400 + 1) * fade; }
            if pz.strength <= 0 { self.puzzle = None; self.search_wp = None; self.search_n = 0; }
        }
        let absent_now = absent.clone();
        rep.absent = absent;
        if fx.hunger > 100 { inject.push((self.roles.hunger, w_of(fx.hunger / 2, g))); }
        if self.roles.hunger2 != u32::MAX && fx.hunger2 > 100 { inject.push((self.roles.hunger2, w_of(fx.hunger2 / 2, g))); }
        let fatigue = self.mods.fatigue;
        if fatigue > 300 { inject.push((self.roles.fatigue, w_of(fatigue / 3, g))); }
        if fx.pain > 0 { inject.push((self.roles.pain, w_of(fx.pain, g))); }
        let here = self.place_index_at(fx.x, fx.y);
        if let Some(pl) = here {
            let c = if self.cfg.place_felt { PLACE_CONTEXT * self.felt(&self.store, self.place_nodes[pl]).clamp(0, 1000) / 1000 } else { PLACE_CONTEXT };
            if c > 0 { inject.push((self.place_nodes[pl], w_of(c, g))); }
        }
        // Round 2, stage 4: what I am doing is context, as where I am is: a running procedure's
        // node is injected as the place underfoot is (that is its commitment, besides the margin).
        if let Some(r) = self.procs.running.filter(|_| !self.procs.no_context) { inject.push((r, w_of(PLACE_CONTEXT, g))); }
        // (`Config::goal_context`: and so is where I am walking to.)
        if self.cfg.goal_context { if let Some(gn) = goal_of(self.goal, here.map(|pl| self.place_nodes[pl])) { inject.push((gn, w_of(PLACE_CONTEXT, g))); } }
        inject.extend_from_slice(&s.cues);
        let pain_rise = (fx.pain - self.prev_pain).max(0);
        self.prev_pain = fx.pain;
        if pain_rise > 0 { for p in &percepts { if self.kinds[p.kind as usize].creature { surprised.push((p.node, p.x, p.y)); } } }
        let a_before = self.mods.arousal;
        self.mods.arousal = (self.mods.arousal as i64 + surprise as i64 + b_arousal + pain_rise as i64).min(1000) as i32;
        if let Some(a) = self.pin_arousal { self.mods.arousal = a; }
        if let Some(m) = self.pin_mood { self.mods.mood = m; }
        // Stage 3: a companion seen where expected draws more attention the more alarmed the mind
        // is now (in alarm one looks to others).
        for p in &percepts { if p.error < IGNORE_BELOW && self.kinds[p.kind as usize].tracked && self.mods.arousal > 0 { inject.push((p.node, w_of(self.mods.arousal * COMPANY / 1000, wt(p)))); } }

        if max_error > 0 { st.damp(1000 - max_error * INTERRUPT / 1000); }

        // Stage 3: alarms heard; the held intent rehearsed (topped up while it is in the workspace).
        for &(n, x, y) in &s.alarms { self.held.alarm = Some((n, x, y, s.tick)); }
        if self.held.alarm.is_some_and(|a| s.tick > a.3 + ALARM_KEEP) { self.held.alarm = None; }
        self.mods.focus = 0;
        if let Some(i) = self.held.intent {
            // (Round 2: what is carried has faded for every tick since the last think.)
            let mut carried = st.act[i as usize];
            for _ in 0..dt { carried = (carried as i64 * self.params.persist as i64 / 1000) as i32; }
            let mut a0 = carried;
            if let Some((n, a)) = self.held.boost.take() { inject.push((n, a)); if n == i { a0 += a; } }
            else if self.last.ws.contains(&i) {
                // Rehearsal costs the same capacity stress takes from thinking (8.4): it is cut by
                // stress in the proportion this temperament's stress cuts its thought.
                let cut = (self.mods.stress as i64 * self.temperament.stress_cut() as i64 / 1000).min(1000);
                let top = ((INTENT_HOLD - carried).max(0) as i64 * (1000 - cut) / 1000) as i32;
                // (Stage 3 of round 2: rehearsal goes on through the window, so it is integrated
                // like any sustained input, by `g`.)
                let top = w_of(top, g);
                if top > 0 { inject.push((i, top)); a0 += top; }
            }
            self.mods.intent = i;
            self.mods.focus = if self.cfg.focus { (a0 as i64 * FOCUS_GAIN as i64 / 1000).clamp(0, 1000) as i32 } else { 0 };
        }

        // Round 2 (9.3): courage from company acts on spreading: last tick's activation of "someone
        // who stands with me" strengthens flows into what it links to.
        self.mods.courage = 0; self.mods.ally = 0;
        if self.cfg.courage_spread { if let Some(r) = self.roles.resp.filter(|r| r.ally != u32::MAX) {
            self.mods.ally = r.ally;
            self.mods.courage = (st.act[r.ally as usize] as i64 * COURAGE as i64 / 1000).clamp(0, 1000) as i32;
        } }
        let tg = self.temperament.stress_gain() as i64 * (1000 + self.mods.fatigue as i64 / 2) / 1000;
        // Stage 3: companions linked to "ally" buffer the stress a tick adds (social buffering).
        let buffer = self.roles.resp.filter(|r| r.ally != u32::MAX).map_or(0, |r| st.act[r.ally as usize] as i64 * BUFFER as i64 / 1000);
        let stressor = (pain_rise as i64 + (surprise as i64 + b_stress) / 2 + (st.act[self.roles.danger as usize] as i64 / 16 - buffer) * dt as i64).max(0);
        self.mods.stress = (self.mods.stress as i64 + stressor * tg / 1000).min(1000) as i32;
        if let Some(x) = self.held.pin_stress { self.mods.stress = x; }

        // 3. Think, as deep as stress allows, in what budget compaction left.
        // (Stage 3 of round 2: a mind set to think shallowly is cut as stress would cut it, by the
        // larger of the two.)
        let stress_cut = self.mods.stress as i64 * self.temperament.stress_cut() as i64 / 1000;
        let mut p = cut_params(&self.params, stress_cut.max(self.depth_cut as i64));
        // Round 2 (9.5): what is carried into this think has faded for the ticks since the last.
        for _ in 1..dt { p.persist = (p.persist as i64 * self.params.persist as i64 / 1000) as i32; }
        if self.consol.forced > 0 {
            let left = (THINK_BUDGET - self.consol.forced).max(THINK_BUDGET / 10);
            p.frontier = (p.frontier as i64 * left / THINK_BUDGET).max(6) as usize;
        }
        // Stage E (12.21): after a surprise (an error in what was perceived, pain), think it through.
        // And after a change inside: a need risen by `BODY_STEP` since the last think thought through.
        let body: Vec<(u32, i32)> = if p.skip_margin > 0 {
            let mut b: Vec<(u32, i32)> = inject.iter().copied().filter(|&(u, _)| self.store.tags(u) & crate::graph::tag::BODY != 0).collect();
            b.sort_unstable_by_key(|x| x.0);
            let mut out: Vec<(u32, i32)> = vec![];
            for (u, a) in b { match out.last_mut() { Some(x) if x.0 == u => x.1 += a, _ => out.push((u, a)) } }
            // (And the drives the mind feels as modulators: thirst, hunger, fatigue.)
            out.extend([(u32::MAX - 3, self.mods.hunger), (u32::MAX - 2, self.mods.hunger2), (u32::MAX - 1, self.mods.fatigue)]);
            out
        } else { vec![] };
        let risen = body.iter().any(|&(u, a)| a >= self.glance_body.binary_search_by_key(&u, |x| x.0).map_or(0, |k| self.glance_body[k].1) + BODY_STEP);
        // (Review E, H1; a measure) which gates held the glance back: bit 1 a perceived error, 2 pain, 4 a creature's surprise, 8 a need risen.
        rep.gate = if p.skip_margin > 0 { (surprise > 0) as u8 | ((pain_rise > 0) as u8) << 1 | ((!surprised.is_empty()) as u8) << 2 | (risen as u8) << 3 } else { 0 };
        rep.glance_on = p.skip_margin > 0;
        if p.skip_margin > 0 && rep.gate != 0 { p.skip_margin = 0; }
        let mut hops = vec![];
        let tr = if self.trace { Some(&mut hops) } else { None };
        let ws = if self.cfg.think_v2 { crate::think2::think(&self.store, st, &self.mods, &inject, &p, tr) } else { think::think(&self.store, st, &self.mods, &inject, &p, tr) };
        rep.hops_run = st.hops_run; rep.lead_at = st.lead_at; rep.skipped = st.skipped; rep.glance_ratio = st.glance_ratio;
        if self.params.skip_margin > 0 && !st.skipped { self.glance_body = body; } rep.frontier_cap = p.frontier; rep.visits = st.visits;
        self.mods.stress -= self.mods.stress / 40 + (self.mods.stress > 0) as i32;
        if let Some(x) = self.held.pin_stress { self.mods.stress = x; }
        // Stage 3: an intent out of the workspace for long enough is dropped.
        if let Some(i) = self.held.intent {
            if ws.contains(&i) { self.held.lapse = 0; } else { self.held.lapse += dt; }
            if self.held.lapse >= INTENT_LAPSE { self.held.dropped = Some((s.tick, i)); self.held.intent = None; self.held.lapse = 0; }
        }

        // 4. Feel.
        let (mut sa, mut sv) = (0i64, 0i64);
        for &n in &ws { let a = st.act[n as usize] as i64; sa += a; sv += a * self.store.val(n) as i64; }
        let wv = if sa > 0 { (sv / sa) as i32 } else { 0 };
        for _ in 0..dt { self.mods.mood += (wv - self.mods.mood) / 32; }
        let m = &mut self.mods;
        m.arousal = (m.arousal + st.act[self.roles.danger as usize] / 64 * dt as i32).min(1000);
        m.arousal -= m.arousal / 10;
        if let Some(a) = self.pin_arousal { m.arousal = a; }
        if let Some(md) = self.pin_mood { m.mood = md; }

        // 5. Learn by day.
        if self.learn {
            // (Round 2: what was seen on the ticks between thinks taught expectations and
            // familiarity before the think, above.)
            // (Review: things merged in from the buffer were learnt twice, and at their old places
            // as if seen now. Learning reads only what is in sight now; the buffer taught the rest.)
            let now: Vec<Percept> = if buffered.is_empty() { vec![] } else { percepts.iter().filter(|p| s0.seen.iter().any(|e| e.id == p.entity)).cloned().collect() };
            let learn_from: &[Percept] = if buffered.is_empty() { &percepts } else { &now };
            if self.cfg.habituate { self.habituate(learn_from); }
            self.learn_expectations(s0, learn_from);
            // Stage 5: which foods are in sight at the place the body is at (for `food_contingent`).
            let food_here: Vec<u32> = if self.cfg.food_contingent { percepts.iter().filter(|p| p.place == here && here.is_some() && self.kinds[p.kind as usize].edible).flat_map(|p| [p.node, self.concept(p.kind)]).collect() } else { vec![] };
            // (`Config::want_here`: what is in sight at the place the body is at, as (node, concept)
            // pairs, looked up only for a link between the place and something a need wants.)
            let things_here: Vec<(u32, u32)> = if self.cfg.want_here != [u32::MAX; 5] && here.is_some() { percepts.iter().filter(|p| p.place == here).map(|p| (p.node, self.concept(p.kind))).collect() } else { vec![] };
            self.hebbian(st, &ws, here.map(|pi| self.place_nodes[pi]), s.tick, &food_here, &things_here, dt);
            for &(pi, k, e) in &absent_now {
                let (pn, n, c) = (self.place_nodes[pi], self.missing_node(pi, k), self.concept(k));
                for (a, b) in [(pn, n), (n, pn), (pn, c), (c, pn)] {
                    for l in self.store.links_vec(a) { if l.to == b {
                        let floor = -(l.slow as i32);
                        let f = self.store.fast(l.key) as i32;
                        self.store.set_fast(l.key, (f - e / EXTINCT_RATE * dt as i32).max(floor) as i16);
                    } }
                }
                if self.store.val(n) > 0 {
                    for (a, b) in [(pn, self.roles.loss), (self.roles.loss, pn)] {
                        if let Some(l) = self.store.find(a, b, lt::FEELS) {
                            let x = self.store.link(l);
                            self.store.set_fast(l, (x.fast as i32 + e / EXTINCT_RATE * dt as i32).min(1000 - x.slow as i32) as i16);
                        }
                    }
                }
            }
            if s.tick % FAST_FADE_EVERY == 0 { self.store.map_fast(&mut |f| f - (f / 128 + f.signum())); }
            if s.tick % 8 == 0 { for v in self.volatility.iter_mut() { *v -= *v / 256; } }
            if self.mods.arousal - a_before >= 250 || pain_rise >= 200 {
                self.episodes.push(Episode { tick: s.tick, place: here.map(|p| self.place_nodes[p]), ws: ws.iter().map(|&n| (n, st.act[n as usize])).collect(), valence: wv, arousal: self.mods.arousal });
                if self.episodes.len() > 32 { self.episodes.remove(0); }
            }
        }

        // 6. Act: first the danger responses (stage 3), if this species has them and danger is about.
        // (`Config::fright`: going from danger is weighed there, by how near and how it comes.)
        let resp = self.roles.resp.filter(|_| self.cfg.fright.is_none()).and_then(|rs| self.respond(&rs, st, s, &ws, &percepts));
        self.held.response = resp.as_ref().map(|r| r.2);
        // Round 2 (9.6): crying out is a graded choice, a hashed roll weighted by how far the call
        // node is past `OPTION_AT` (certain at twice it, never at 0), not a switch at the bar.
        self.held.calling = resp.is_some() && self.roles.resp.is_some_and(|rs| rs.call != u32::MAX && self.roll(s.tick, 0xca11) < graded(st.act[rs.call as usize] - OPTION_AT, OPTION_AT));
        self.held.last_scores = resp.as_ref().map(|r| r.3.clone()).unwrap_or_default();
        let mut offer_won: (Option<u32>, Option<(i32, i32)>) = (None, None);
        if self.cfg.empty_memory { self.note_empties(s); }
        // (Note 17, `Fast`: the disgust the thought of food carries now, in the fasting season.)
        if self.fast.on {
            self.fast.disgust = if self.fast.v3 { self.disgust3(st, &ws) } else if self.fast.season { self.disgust(st, &ws) } else { 0 }; self.fast.outcome = 0;
            // (Note 18, `v3`: the fasting time's node, for measures.)
            if self.fast.v3 { self.fast.time_act = st.act.get(self.fast.time as usize).copied().unwrap_or(0); self.fast.time_sal = self.time_on(st, &ws) as i32; }
            // (Note 19, `v4`: which of the belief's links had both ideas on the mind.)
            if self.fast.v3 && self.fast.v4 { self.fast.both = self.fast4_both(st, &ws); }
        }
        if self.cfg.new_ground.is_some() { self.ground_look(s); }
        let mut fast_out = 0u8;
        let mut forage_out: (Option<u32>, String) = (None, String::new());
        let mut walk_for = None;
        let mut walk_thing = None;
        let (action, mut why, scores) = match resp { Some((a, w, _, _)) => (a, w, vec![]), None => self.choose(st, s, &ws, &percepts, &surprised, &mut offer_won, &mut fast_out, &mut forage_out, &mut walk_for, &mut walk_thing) };
        // (`Config::new_ground`: the walk it is on; a flight only interrupts it.)
        if self.cfg.new_ground.is_some() && !matches!(action, Action::Flee { .. }) { self.ground.trip = if why.starts_with("trip:") { self.ground_pick } else { None }; }
        self.walk_for = walk_for;
        self.walk_thing = walk_thing;
        // (`Config::no_gain`: what came of what I go for.)
        if self.cfg.no_gain { self.weigh_no_gain(s, &percepts, &action); }
        // (`Config::forage`: the food it found worth its expectation, for the layer; what it
        // expected, what the food was worth and how they compared, in the log.)
        if self.cfg.forage.is_some() { self.forage_pick = forage_out.0; if !forage_out.1.is_empty() { why = format!("{why}; {}", forage_out.1); } }
        // (`Config::stand_choice`: lying, what needs the feet is weighed as standing against rest.)
        let (action, why) = if self.cfg.stand_choice && fx.lying { self.stand_or_rest(&fx, action, why) } else { (action, why) };
        // (Note 17: eating while disgust is felt leaves guilt.)
        if self.fast.on {
            self.fast.outcome = fast_out;
            if self.learn && matches!(fast_out, FAST_OUTWEIGHED | FAST_DESPERATE) { self.guilt(s.tick, st, &ws); }
        }
        // Round 2, stage 4: the procedure that won (if any) runs; one that lost is left.
        if !self.procs.offers.is_empty() || self.procs.running.is_some() { self.procs.running = offer_won.0; }
        rep.option = offer_won.0; rep.contest = offer_won.1;
        if let Action::Flee { from_x, from_y, .. } = action { if self.flee_left == 0 && self.roles.resp.is_none() { self.flee_left = 4; } self.flee_from = (from_x, from_y); }
        if !matches!(action, Action::Flee { .. }) {
            for &(p, a, felt) in &scores {
                if felt < 0 && a > 0 {
                    st.act[p as usize] = (st.act[p as usize] as i64 * (1000 - REJECT_DAMP) as i64 / 1000) as i32;
                    for &n in &ws {
                        let t = self.store.tags(n);
                        if t & tag::PLACE == 0 && t & tag::ANCHORED != 0 && self.store.find(n, p, lt::AT).is_some() {
                            st.act[n as usize] = (st.act[n as usize] as i64 * (1000 - REJECT_DAMP) as i64 / 1000) as i32;
                        }
                    }
                }
            }
        }
        // 7. Idle time is consolidation time.
        self.consol.last_units = 0;
        let settled = max_error < IGNORE_BELOW && pain_rise == 0 && self.flee_left == 0 && self.mods.stress < 400
            && !matches!(action, Action::Flee { .. } | Action::Snap { .. } | Action::Hold { .. } | Action::Freeze | Action::Call | Action::Charge { .. });
        if self.learn && self.idle_consolidation && settled {
            let units = THINK_BUDGET * dt as i64 - st.visits as i64 - self.consol.forced - self.charged;
            if units > 0 { self.consolidate(units, false); self.consol.idle_ticks += 1; }
        }
        self.charged = 0;
        rep.searching = why.starts_with("search");
        if !buffered.is_empty() { rep.in_sight = s0.seen.iter().map(|e| e.id).collect(); if rep.in_sight.is_empty() { rep.in_sight.push(u32::MAX); } }
        rep.ws = ws; rep.hops = hops; rep.percepts = percepts; rep.inject = inject; rep.scores = scores;
        rep.action = Some(action); rep.why = why;
        rep.backlog = self.backlog(); rep.consolidated = self.consol.last_units;
        self.last = rep;
        action
    }

    /// Spend `units` of budget on the backlog: the strongest episode first, then fast weights,
    /// largest first. Returns the units spent.
    pub fn consolidate(&mut self, mut units: i64, asleep: bool) -> i64 {
        let start = units;
        let share = if asleep { REPLAY_ASLEEP } else { REPLAY_AWAKE };
        loop {
            let Some(i) = (0..self.episodes.len()).max_by_key(|&i| (self.episodes[i].arousal, std::cmp::Reverse(self.episodes[i].tick))) else { break };
            let nodes = self.episode_nodes(&self.episodes[i]);
            let cost: i64 = nodes.iter().map(|&(u, _)| self.store.links_vec(u).len() as i64).sum::<i64>() * REPLAY_HOPS;
            if cost > units { break; }
            units -= cost;
            self.replay(i, share);
            self.consol.replays += 1;
            if self.episodes[i].arousal < 50 { self.episodes.remove(i); }
        }
        if units >= TRANSFER_COST {
            let mut dirty = self.store.fast_entries();
            dirty.sort_by_key(|&(k, f)| (std::cmp::Reverse(f.unsigned_abs()), k));
            let keep = self.cfg.sleep_keep;
            let share = self.keep_share();
            for (k, f) in dirty {
                let t = (f.unsigned_abs() as i64).min(units / TRANSFER_COST);
                if t <= 0 { break; }
                let sg = f.signum() as i64;
                self.store.set_fast(k, f - (sg * t) as i16);
                let slow = self.store.slow(k) as i64;
                if self.cfg.novelty_keep { self.write_slow(k, slow + sg * t * share / 1000); } else { self.write_slow(k, slow + sg * t / keep); }
                units -= t * TRANSFER_COST;
                self.consol.moved += t;
            }
        }
        let spent = start - units;
        self.consol.last_units += spent;
        self.consol.total_units += spent;
        spent
    }

    /// Round 2 (9.4): the share (per mille) of plain fast weight that consolidation keeps today:
    /// with no surprise nothing, rising with the day's novelty to 1/3 (`Config::novelty_keep`).
    pub fn keep_share(&self) -> i64 { if self.cfg.novelty_keep { KEEP_PLAIN + (KEEP_NOVEL - KEEP_PLAIN) * self.day_novelty.min(NOVEL_DAY) / NOVEL_DAY } else { 1000 / self.cfg.sleep_keep.max(1) } }

    /// Replay one episode into the slow links between its nodes and the feelings of its anchored
    /// places and things.
    fn replay(&mut self, i: usize, share: i64) {
        let ep = self.episodes[i].clone();
        let s = ep.arousal as i64 * share / 1000;
        let nodes = self.episode_nodes(&ep);
        let top = nodes.iter().map(|x| x.1).max().unwrap_or(1).max(1) as i64;
        for &(u, au) in &nodes {
            let anch_u = self.store.tags(u) & tag::ANCHORED != 0;
            for l in self.store.links_vec(u) {
                if !nodes.iter().any(|x| x.0 == l.to) { continue; }
                // Note 18 (`Fast::v3`), a new mind mechanism: the belief's own links learn only
                // from an episode of the fasting time (one that holds its node), and then their
                // feeling moves too, as one with an anchored end does.
                let belief = self.fast3_link(u, l.to);
                if belief && !nodes.iter().any(|x| x.0 == self.fast.time) { continue; }
                // Stage 5 (`food_contingent`): replay doesn't teach a place a food either; only
                // seeing the food there does (through the day's fast weights).
                if self.cfg.food_contingent && { let (tu, tv) = (self.store.tags(u), self.store.tags(l.to)); (tu & tag::PLACE != 0 && tv & tag::FOOD != 0) || (tv & tag::PLACE != 0 && tu & tag::FOOD != 0) } { continue; }
                // Round 2 (9.4): replay doesn't move feelings about people either.
                if self.cfg.protect_social && (self.is_rel(u, l.to) || self.is_social(l.to)) { continue; }
                if l.fast < 0 {
                    let t = (-(l.fast as i64)).min(s / 2);
                    self.store.set_fast(l.key, l.fast + t as i16);
                    self.write_slow(l.key, l.slow as i64 - t);
                    continue;
                }
                self.write_slow(l.key, l.slow as i64 + s / 6);
                if anch_u || self.store.tags(l.to) & tag::ANCHORED != 0 || belief {
                    let lv = l.lval as i64;
                    self.store.set_lval(l.key, (lv + (ep.valence as i64 - lv) * s / 1000 / 4) as i16);
                }
            }
            if anch_u && !(self.cfg.protect_social && self.is_social(u)) {
                let sh = au as i64 * 1000 / top;
                let v = self.store.val(u) as i64;
                self.store.set_val(u, (v + (ep.valence as i64 - v) * s / 1000 * sh / 1000 / 3) as i16);
            }
        }
        self.episodes[i].arousal -= s as i32;
    }

    /// Lossy compaction: scale every fast weight and episode down to 90% of capacity.
    fn compact(&mut self, b: i64) -> i64 {
        let keep = BACKLOG_CAP * 900 / b;
        let mut work = 0;
        self.store.map_fast(&mut |f| { work += 1; (f as i64 * keep / 1000) as i16 });
        for e in self.episodes.iter_mut() { e.arousal = (e.arousal as i64 * keep / 1000) as i32; work += 1; }
        self.episodes.retain(|e| e.arousal >= 50);
        self.consol.lost += b - self.backlog();
        work
    }

    /// How a place feels right now: a one-hop look-ahead over what it holds and what's attached
    /// to it, each feeling scaled by the drives and modulators (a somatic marker).
    pub fn felt<F: Form + ?Sized>(&self, f: &F, p: u32) -> i32 { self.felt_with(f, p, &self.mods) }
    /// For probes (`Config::rest_spot`): rest's feeling with its place links, without them, and the
    /// feeling of the known place where the body stood at the last think, if there is one, as the mind
    /// was left after that think.
    pub fn rest_felt_parts(&self) -> (i32, i32, Option<i32>) {
        let (x, y) = self.at.unwrap_or((i32::MIN, i32::MIN));
        let top = self.st.act.iter().map(|x| x.1).max().unwrap_or(0).max(1);
        let act = |n: u32| self.st.get(n);
        let r = self.roles.rest;
        let spot = self.place_index_at(x, y).map(|pl| self.felt_in(&self.store, self.place_nodes[pl], &self.mods, &act, top));
        (self.felt_in(&self.store, r, &self.mods, &act, top), self.felt_in_x(&self.store, r, &self.mods, &act, top, false), spot)
    }
    /// `felt` under given modulators, with what is on the mind as it was left after the last think.
    pub fn felt_with<F: Form + ?Sized>(&self, f: &F, p: u32, m: &Mods) -> i32 {
        let top = self.st.act.iter().map(|x| x.1).max().unwrap_or(0).max(1);
        self.felt_in(f, p, m, &|n| self.st.get(n), top)
    }
    /// Round 2 (9.3): **salience**, 0..1000: how strongly a node is on the mind, against the
    /// strongest thing on it (`top`). Needs reach choosing only through this: they modulate
    /// spreading, which sets what is on the mind. Being relative, it also carries the stick: when
    /// thirst is uppermost, home's comfort is not, so home feels less worth staying at. (Tried and
    /// dropped: salience against a fixed `NEED_FULL`; food then outweighed fear, and the fox went
    /// back to the dog at the henhouse 65 times in a day, `outcomes.rs` o4.)
    #[inline] pub fn salience(a: i32, top: i32) -> i64 { (a.clamp(0, top.max(1)) as i64 * 1000) / top.max(1) as i64 }
    /// How a place feels right now: a one-hop look-ahead over what it holds and what's attached to
    /// it (a somatic marker). Round 2 (9.3): what answers a need (food, rest, comfort) counts by its
    /// salience (`act`, against `top`); stage 3's version (`Config::needs_in_choice`) multiplied it
    /// by the body's drive instead (food by hunger, rest by fatigue, comfort by the need for it).
    pub fn felt_in<F: Form + ?Sized>(&self, f: &F, p: u32, m: &Mods, act: &dyn Fn(u32) -> i32, top: i32) -> i32 { self.felt_in_x(f, p, m, act, top, true) }
    /// `felt_in`, with `places` false leaving out the places the node is linked to
    /// (`Config::rest_spot`: rest where I stand is felt as resting here feels).
    fn felt_in_x<F: Form + ?Sized>(&self, f: &F, p: u32, m: &Mods, act: &dyn Fn(u32) -> i32, top: i32, places: bool) -> i32 {
        let neg_mood = (-m.mood).max(0) as i64;
        let (a, h, fa) = (m.arousal as i64, m.hunger as i64, m.fatigue as i64);
        // What comfort is worth now: tiredness, stress or a low mood (stage 3).
        let need = fa.max(m.stress as i64).max(neg_mood).min(1000);
        let comfort = if self.cfg.comfort_gate || !self.cfg.needs_in_choice { self.roles.comfort } else { u32::MAX };
        let old = self.cfg.needs_in_choice;
        // (Cost only: what a thing is a kind of is read from v2's compiled links when the form
        // has them: the same targets and types of the links with a positive weight as `edges`
        // gives, in another order, and only membership and maxima are read from them.)
        // (A node touched since the last think is read with `edges`.)
        let view = f.stale_view();
        let kinds_of = |n: u32, out: &mut dyn FnMut(u32)| match view.as_ref().and_then(|v| v.clean_node(n)) {
            Some(es) => {
                #[cfg(debug_assertions)] {
                    let (mut a, mut b) = (vec![], vec![]); f.edges(n, &mut a);
                    a.retain(|k| k.ty == lt::KIND); let mut a: Vec<u32> = a.iter().map(|k| k.to).collect(); a.sort_unstable();
                    b.extend(es.iter().filter(|e| e.class() / 8 == lt::KIND).map(|e| e.to)); b.sort_unstable();
                    assert_eq!(a, b, "a clean compiled node disagrees with its links");
                }
                for e in es { if e.class() / 8 == lt::KIND { out(e.to); } }
            }
            None => { let mut ks = vec![]; f.edges(n, &mut ks); for k in ks.iter().filter(|k| k.ty == lt::KIND) { out(k.to); } }
        };
        let good = |val: i64, tags: u8, n: u32| -> i64 {
            if !old {
                // What answers a need counts by how much it, or what it is (its kind: the water a
                // stream is, the food a bush is), is on the mind: a thirsty mind has "water"
                // uppermost, and any place holding water answers it.
                let sal = || { let mut a = act(n); kinds_of(n, &mut |k| if f.tags(k) & (tag::FOOD | tag::REST) != 0 { a = a.max(act(k)); }); Self::salience(a, top) };
                return if tags & tag::FOOD != 0 || tags & tag::REST != 0 { val * 2 * sal() / 1000 } else if n == comfort { val * sal() / 1000 } else { val * (300 + a) / 1000 };
            }
            if tags & tag::FOOD != 0 { val * 2 * if self.roles.food2 == u32::MAX { h } else { self.food_drive(n, m) as i64 } / 1000 } else if tags & tag::REST != 0 { val * 2 * fa / 1000 } else if n == comfort { val * need / 1000 } else { val * (300 + a) / 1000 }
        };
        let mut edges = vec![];
        f.edges(p, &mut edges);
        let own = f.val(p) as i64;
        let mut v = if own < 0 { own * (1000 + 2 * a + neg_mood) / 1000 } else { good(own, f.tags(p), p) };
        for &e in &edges {
            // Stage 5 (`felt_without_sources`): who told me of a place is no reason to be there
            // (found in the village: friends' tellings kept hungry people by the stream). Trust
            // still sets how strongly a told fact is held.
            if self.cfg.felt_without_sources && e.ty == lt::SOURCE { continue; }
            let val = (f.val(e.to) + e.val).clamp(-1000, 1000) as i64;
            if f.tags(e.to) & tag::PLACE != 0 { if places { v += e.w as i64 * val / 2000; } continue; }
            v += if val < 0 { e.w as i64 * val / 1000 * (1000 + 2 * a + neg_mood) / 1000 } else { e.w as i64 * good(val, f.tags(e.to), e.to) / 1000 };
        }
        // Round 2 (9.3), **the stick**: a place that holds nothing answering a need whose object is
        // on the mind (water to a thirsty mind) is felt to lack it: the need's own feeling (its body
        // node's valence, negative) counts against the place, by the salience of what it wants.
        if !old && f.tags(p) & tag::PLACE != 0 {
            let r = &self.roles;
            // (Round 3, cost only: what the place holds is `edges`, read once above, and one
            // scratch list serves every held thing's kinds; the same answers as before.)
            // (Cost only: each held thing's kinds are read once, for every need, rather than once
            // a need.)
            // (`kinds[off[i]..off[i + 1]]`: what `edges[i]`'s target is a kind of.)
            let mut kinds: Option<(Vec<u32>, Vec<u32>)> = None;
            for (body, want) in [(r.hunger, r.food), (r.hunger2, r.food2), (r.fatigue, r.rest)] {
                if body == u32::MAX || want == u32::MAX || f.val(body) >= 0 { continue; }
                let s = Self::salience(act(want), top);
                if s == 0 { continue; }
                let (ks, off) = kinds.get_or_insert_with(|| {
                    let (mut ks, mut off): (Vec<u32>, Vec<u32>) = (vec![], Vec::with_capacity(edges.len() + 1));
                    off.push(0);
                    for e in &edges { kinds_of(e.to, &mut |k| ks.push(k)); off.push(ks.len() as u32); }
                    (ks, off)
                });
                let answers = edges.iter().enumerate().any(|(i, e)| e.to == want || ks[off[i] as usize..off[i + 1] as usize].contains(&want));
                if !answers { v += f.val(body) as i64 * s / 1000; }
            }
        }
        v as i32
    }

    /// 12.37 (`Config::desperate`): for each appetite at or above `DESPERATE_AT`, every learnt
    /// place where this mind expects (at least `IGNORE_BELOW`) a kind of thing that is the
    /// appetite's object, with the floor under its score and where to go: the need's excess over
    /// `DESPERATE_AT`, scaled to `DESPERATE_PULL` at a full need (not scaled by the object's
    /// salience: tried, and a bush in sight then kept the object of a stronger need out of
    /// reach); the nearest remembered thing of that kind at the place, or else the place itself
    /// (a place is a region several cells across; what answers the need may be cells from its
    /// centre). The place of the mind's puzzle is in doubt and gets no floor. A source seen to
    /// have nothing to give now (a thing of the kind in sight there, none available; or no
    /// available one in sight when I'm at it) isn't a way of meeting the need this tick.
    /// Sorted by place node; one entry a place (the larger floor).
    pub fn desperate_floors(&self, s: &Sense, act: &dyn Fn(u32) -> i32, top: i32) -> Vec<(u32, i64, (i32, i32))> {
        self.desperate_floors_x(s, act, top).into_iter().map(|x| (x.0, x.1, x.2)).collect()
    }
    /// `desperate_floors`, each with the need's object (its concept) the floor is for.
    pub fn desperate_floors_for(&self, s: &Sense, act: &dyn Fn(u32) -> i32, top: i32) -> Vec<(u32, i64, (i32, i32), u32)> {
        self.desperate_floors_x(s, act, top).into_iter().map(|x| (x.0, x.1, x.2, x.3)).collect()
    }
    /// `desperate_floors`, with whether each floor's target is a search round its source
    /// (`Config::sight_empty`, (b)).
    pub fn desperate_floors_s(&self, s: &Sense, act: &dyn Fn(u32) -> i32, top: i32) -> Vec<(u32, i64, (i32, i32), bool)> {
        self.desperate_floors_x(s, act, top).into_iter().map(|x| (x.0, x.1, x.2, x.4)).collect()
    }
    /// `desperate_floors`, with the need's object and whether the target is a search.
    fn desperate_floors_x(&self, s: &Sense, act: &dyn Fn(u32) -> i32, top: i32) -> Vec<(u32, i64, (i32, i32), u32, bool)> {
        let fx = &s.body;
        let _ = (act, top);
        let mut out: Vec<(u32, i64, (i32, i32), u32, bool)> = vec![];
        let se = self.cfg.sight_empty;
        let r = &self.roles;
        let places = self.learnt_places();
        // (`Config::desperate_rest`: the floor yields to tiredness.)
        let rest = if self.cfg.desperate_rest { 1000 - ((self.mods.fatigue - REST_YIELD_FROM) as i64 * 1000 / (REST_YIELD_FULL - REST_YIELD_FROM) as i64).clamp(0, 1000) } else { 1000 };
        if rest == 0 && !self.cfg.harm_walk { return out; }
        for (need, want) in [(fx.hunger, r.food), (fx.hunger2, r.food2)] {
            if want == u32::MAX || need < DESPERATE_AT { continue; }
            // (`Config::harm_walk`: a need past its old cap doesn't yield to tiredness.)
            let rest = if self.cfg.harm_walk && self.cfg.harm1 && need > 1000 { 1000 } else { rest };
            if rest == 0 { continue; }
            // (`harm1`: past the old cap the floor goes on rising by the same rule, so the need
            // nearer a lethal limit pulls harder.)
            let ramp = ((need.min(if self.cfg.harm1 { i32::MAX } else { 1000 }) - DESPERATE_AT) as i64 * 1000 / (1000 - DESPERATE_AT) as i64).max(1);
            let fl = (DESPERATE_PULL * ramp / 1000 * rest / 1000).max(1);
            let kinds: Vec<usize> = (0..self.kinds.len()).filter(|&k| self.answers(k, want)).collect();
            // Things of the kind I remember, by place.
            // (With `Config::empty_memory`, each thing carries whether it was found empty.)
            let things = self.floor_things(&kinds, &places, fx.x, fx.y, true);
            // (`Config::sight_empty`, (b): this appetite's sources, (place node, floor, target,
            // doubt), before the least doubtful is given the need's whole floor.)
            let mut mine: Vec<(u32, i64, (i32, i32), i32)> = vec![];
            for &(pi, px, py) in &places {
                // A place is judged by all its remembered sources: the nearest not found empty;
                // none left, the place gives nothing (its centre, if it has no sources I know).
                let Some((tx, ty)) = self.floor_target(pi, px, py, &kinds, &things, true) else { continue };
                // (`Config::judge_by_sight`: only what can be judged from here counts.)
                let judge = self.cfg.judge_by_sight;
                let at = |e: &Seen| kinds.contains(&(e.kind as usize)) && (e.x - tx).abs().max((e.y - ty).abs()) <= 1 && !(judge && self.seeing.unclear(e.id));
                let (seen_any, seen_ok) = s.seen.iter().filter(|e| at(e)).fold((false, false), |a, e| (true, a.1 || e.available));
                let here = (tx - fx.x).abs().max((ty - fx.y).abs()) <= 1 && (!judge || self.seeing.covers(d2(tx, ty, fx.x, fx.y)));
                // (`Config::sight_empty`: at it with nothing in sight, its floor is lowered by the
                // share of its spot I can see from here; all of it seen, nothing is left.)
                let seen_here = if here && !seen_ok { if se { self.look_weight(tx, ty, 1, fx.x, fx.y) } else { 1000 } } else { 0 };
                if (seen_any && !seen_ok) || seen_here >= 1000 { continue; }
                let p = self.place_nodes[pi];
                // (`Config::empty_fade`, `sight_empty`: a doubtful source's floor is lowered by its doubt, never to 0.)
                let doubtful = self.cfg.empty_fade.is_some() || se;
                let doubt = if doubtful { self.empty_doubt_any(&kinds, tx, ty) } else { 0 };
                let fl = if doubtful { (fl * (1000 - doubt) as i64 / 1000 * (1000 - seen_here) as i64 / 1000).max(1) } else { fl };
                mine.push((p, fl, (tx, ty), doubt));
            }
            // (`Config::sight_empty`, (b): **doubt lowers a place, never the need.** What the least
            // doubtful source loses to its doubt goes to a search round it, by the mind's own
            // search rule, keyed on the appetite's object: the need's whole floor is shared out.)
            let best = if se { (0..mine.len()).min_by_key(|&i| (mine[i].3, i)) } else { None };
            let mut put = |p: u32, f: i64, t: (i32, i32), search: bool| match out.binary_search_by_key(&p, |x| x.0) { Ok(k) => if f > out[k].1 { out[k] = (p, f, t, want, search) }, Err(k) => out.insert(k, (p, f, t, want, search)) };
            for &(p, f, t, _) in &mine { put(p, f, t, false); }
            if let Some(i) = best {
                let (_, _, (tx, ty), doubt) = mine[i];
                let f = fl * doubt as i64 / 1000;
                if f > 0 {
                    let wp = match self.search_wp { Some(q) if (q.0 - fx.x).abs().max((q.1 - fx.y).abs()) > 1 => q, _ => self.search_point(s.seed, want, self.search_n, (tx, ty)) };
                    put(want, f, wp, true);
                }
            }
        }
        out
    }

    /// `Config::empty_memory`: note what this tick's sight says about sources of the appetites'
    /// kinds. A thing of such a kind seen with something to give is not empty (any note of it is
    /// dropped); seen with nothing, it is noted empty. A remembered source (or a place's centre,
    /// for a place expecting the kind) that I am at, with no thing of the kind in sight there that
    /// has something to give, is noted empty too.
    pub fn note_empties(&mut self, s: &Sense) {
        let r = &self.roles;
        let wants: Vec<u32> = [r.food, r.food2].into_iter().filter(|&w| w != u32::MAX).collect();
        let kinds: Vec<usize> = (0..self.kinds.len()).filter(|&k| wants.iter().any(|&w| self.answers(k, w))).collect();
        if kinds.is_empty() { return; }
        self.fade_now = s.tick;
        let near = |ax: i32, ay: i32, bx: i32, by: i32| (ax - bx).abs().max((ay - by).abs()) <= 1;
        // (`Config::judge_by_sight`: a thing whose contents I can't make out from here tells me
        // nothing, either way; a spot with nothing in sight is judged only within my sight now,
        // and not while something there can't be made out.)
        let judge = self.cfg.judge_by_sight;
        let seeing = if judge { self.seeing.clone() } else { Seeing::default() };
        let unclear = |id: u32| judge && seeing.unclear(id);
        let fx = s.body;
        let judged_spot = |k: usize, x: i32, y: i32| !judge || (seeing.covers(d2(x, y, fx.x, fx.y)) && !s.seen.iter().any(|e| e.kind as usize == k && unclear(e.id) && near(e.x, e.y, x, y)));
        // (`Config::sight_empty`: a spot with nothing there is weighed by how much of it my sight
        // covers from here: a thing's cell and its neighbours, a place's region (`look_weight`).
        // None of it covered: not found here, nothing noted.)
        let se = self.cfg.sight_empty;
        let pr = self.geo.place_radius;
        let mut add: Vec<(KindIx, i32, i32, i32)> = vec![];
        for e in s.seen.iter().filter(|e| kinds.contains(&(e.kind as usize)) && !unclear(e.id)) {
            if e.available { self.drop_empty_near(e.kind, e.x, e.y, true); } else { add.push((e.kind, e.x, e.y, 1000)); }
        }
        let ok_here = |k: usize, x: i32, y: i32| s.seen.iter().any(|e| e.kind as usize == k && e.available && !unclear(e.id) && near(e.x, e.y, x, y));
        for (k, &(_, n)) in self.entity_nodes.iter().enumerate() {
            let kd = self.entity_kinds[k] as usize;
            if !kinds.contains(&kd) { continue; }
            let Some((x, y)) = self.store.anchor_xy(n) else { continue };
            if near(x, y, fx.x, fx.y) && !ok_here(kd, x, y) && judged_spot(kd, x, y) { add.push((kd as KindIx, x, y, if se { self.look_weight(x, y, 1, fx.x, fx.y) } else { 1000 })); }
        }
        let places = self.learnt_places();
        for &(pi, px, py) in &places {
            if !near(px, py, fx.x, fx.y) { continue; }
            for &k in &kinds { if self.expect[pi].get(key(k as KindIx, false)).is_some_and(|&e| e as i32 >= IGNORE_BELOW) && !ok_here(k, px, py) && judged_spot(k, px, py) { add.push((k as KindIx, px, py, if se { self.look_weight(px, py, pr, fx.x, fx.y) } else { 1000 })); } }
        }
        // (`Config::harm2`, (a): while a need is past the old cap, the place I stand at (by my own
        // map, `place_index_at`) stops counting as a source of it when I see nothing there that
        // answers it (judged: with sight now, and nothing there I can't make out): its centre is
        // noted empty; and seeing such a thing there, available, drops that note.)
        if self.cfg.harm2 {
            let r = self.geo.place_radius;
            let place_of = |x: i32, y: i32| Self::place_in(&places, r, x, y);
            for e in s.seen.iter().filter(|e| kinds.contains(&(e.kind as usize)) && e.available && !unclear(e.id)) {
                if let Some(pi) = place_of(e.x, e.y) { let (px, py) = self.place_xy(pi); self.drop_empty_near(e.kind, px, py, true); }
            }
            if let Some(pi) = self.place_index_at(fx.x, fx.y) {
                let (px, py) = self.place_xy(pi);
                let sees = !judge || seeing.sight > 0;
                // (`Config::sight_empty`: by how much of the place's region I can see from here.)
                let w = if se { self.look_weight(px, py, pr, fx.x, fx.y) } else { 1000 };
                for &k in &kinds {
                    if self.need_for(&fx, k as KindIx) <= 1000 || !self.expect[pi].get(key(k as KindIx, false)).is_some_and(|&e| e as i32 >= IGNORE_BELOW) { continue; }
                    let there = |e: &Seen| e.kind as usize == k && place_of(e.x, e.y) == Some(pi);
                    if sees && !s.seen.iter().any(|e| there(e) && (e.available || unclear(e.id))) { add.push((k as KindIx, px, py, w)); }
                }
            }
        }
        let fade = self.cfg.empty_fade.is_some();
        if se { while self.empty_w.len() < self.found_empty.len() { self.empty_w.push(1000); } }
        for (k8, ax, ay, w) in add {
            let f = (k8, ax, ay);
            if se && w <= 0 { continue; }
            if let Some(i) = self.found_empty.iter().position(|g| g.0 == f.0 && near(g.1, g.2, f.1, f.2)) {
                // (`Config::sight_empty`: a look that tells less than the note does now leaves it
                // as it is; one that tells as much or more renews it at its own weight, and
                // teaches the half-life by that weight.)
                if se {
                    let now_w = if fade { self.note_doubt(i) * self.note_w(i) / 1000 } else { self.note_w(i) };
                    if w < now_w { continue; }
                    self.empty_w[i] = w as u16;
                }
                // (`Config::empty_fade`: seen empty again, the note is renewed; past its half-life,
                // a lower bound on the regrowth.)
                if fade {
                    let (t, band) = self.empty_at.get(i).copied().unwrap_or((self.fade_now, u8::MAX));
                    if band == u8::MAX || self.season == u8::MAX || band == self.season { self.fade_learn_w(f.0 as usize, self.fade_now.saturating_sub(t), true, if se { w } else { 1000 }); }
                    while self.empty_at.len() <= i { self.empty_at.push((self.fade_now, self.season)); }
                    self.empty_at[i] = (self.fade_now, self.season);
                }
                continue;
            }
            while self.empty_at.len() < self.found_empty.len() { self.empty_at.push((self.fade_now, u8::MAX)); }
            self.found_empty.push(f);
            self.empty_at.push((self.fade_now, self.season));
            if se { self.empty_w.push(w as u16); }
            if self.found_empty.len() > EMPTY_KEEP { self.found_empty.remove(0); self.empty_at.remove(0); if se { self.empty_w.remove(0); } }
        }
    }

    /// The place an anchored thing is at: its strongest link to a place.
    fn place_of(&self, n: u32) -> Option<u32> {
        let mut edges: Vec<Edge> = vec![];
        self.store.edges(n, &mut edges);
        edges.iter().filter(|e| self.store.tags(e.to) & tag::PLACE != 0).max_by_key(|e| (e.w, std::cmp::Reverse(self.tk(e.to)))).map(|e| e.to)
    }

    #[allow(clippy::too_many_arguments)]
    /// `Config::no_gain`: the doubt on entity `id` (per mille; 0 without the part).
    pub fn doubt_of(&self, id: u32) -> i32 {
        if !self.cfg.no_gain { return 0; }
        self.no_gain.iter().find(|g| g.id == id).map_or(0, |g| g.doubt)
    }
    /// `Config::no_gain`: `x` (a need or a score) less the doubt on `id`.
    fn less_doubt(&self, x: i32, id: u32) -> i32 { let d = self.doubt_of(id); if d == 0 { x } else { (x as i64 * (1000 - d) as i64 / 1000) as i32 } }
    /// `Config::no_gain`: after a choice, what came of going for the thing chosen (eaten, drunk or
    /// walked to: an entity in view), and the doubt on every other falling back.
    pub fn weigh_no_gain(&mut self, s: &Sense, percepts: &[Percept], action: &Action) {
        if !self.cfg.no_gain { return; }
        let now = s.tick;
        let fx = s.body;
        let aim = match *action {
            Action::Eat { entity } => percepts.iter().find(|p| p.entity == entity),
            Action::WalkTo { x, y } => percepts.iter().find(|p| (p.x, p.y) == (x, y) && self.kinds[p.kind as usize].edible),
            _ => None,
        };
        let aim = aim.map(|p| (p.entity, (p.x - fx.x).abs().max((p.y - fx.y).abs()), self.need_for(&fx, p.kind)));
        // (A desperate walk to where the mind expects its need's object, a place remembered and
        // not in sight, by the cell it walks to.)
        let aim = aim.or_else(|| match (*action, self.walk_for) {
            (Action::WalkTo { x, y }, Some(want)) => Some((no_gain_cell(x, y), (x - fx.x).abs().max((y - fx.y).abs()), if want == self.roles.food2 { fx.hunger2 } else { fx.hunger })),
            _ => None,
        });
        for g in self.no_gain.iter_mut() {
            let dt = now.saturating_sub(g.last) as i32;
            match aim {
                Some((id, d, need)) if id == g.id => {
                    // (Nearer than at the last look, or the need eased: it is bringing something, and
                    // the doubt eases as it would away from it.)
                    if d < g.best || need + NOGAIN_EASE < g.need { g.need = need; g.since = now; g.doubt = (g.doubt - NOGAIN_BACK * dt).max(0); }
                    else if now.saturating_sub(g.since) > NOGAIN_PATIENCE { g.doubt = (g.doubt + NOGAIN_STEP * dt.max(1)).min(NOGAIN_MAX); }
                    g.best = d;
                    g.last = now;
                }
                _ => { g.doubt = (g.doubt - NOGAIN_BACK * dt).max(0); g.last = now; }
            }
        }
        if let Some((id, d, need)) = aim { if !self.no_gain.iter().any(|g| g.id == id) { self.no_gain.push(NoGain { id, best: d, need, since: now, last: now, doubt: 0 }); } }
        if self.no_gain.len() > NOGAIN_KEEP {
            let aim_id = aim.map(|a| a.0);
            self.no_gain.sort_by_key(|g| (g.id == aim_id.unwrap_or(u32::MAX), g.doubt, std::cmp::Reverse(g.since), g.id));
            self.no_gain.remove(0);
        }
        self.no_gain.retain(|g| g.doubt > 0 || aim.is_some_and(|a| a.0 == g.id) || now.saturating_sub(g.since) <= NOGAIN_PATIENCE);
    }
    fn choose(&self, st: &Activation, s: &Sense, ws: &[u32], percepts: &[Percept], surprised: &[(u32, i32, i32)], offer_won: &mut (Option<u32>, Option<(i32, i32)>), fast_out: &mut u8, forage_out: &mut (Option<u32>, String), walk_for: &mut Option<u32>, walk_thing: &mut Option<u32>) -> (Action, String, Vec<(u32, i32, i32)>) {
        let f = &self.store;
        let fx = s.body;
        let act = |n: u32| st.act[n as usize];
        let name = |n: u32| self.name(n);
        let stress = self.mods.stress;
        let speed = if stress >= 500 { 3 } else { 2 };
        let flee_at = FLEE_AT * (1000 - stress / 2) / 1000;
        let danger = act(self.roles.danger);
        let anger = act(self.roles.anger);
        let bar = (danger as i64 * (1400 - self.temperament.aggression - self.mods.fatigue / 4) as i64 / 1000) as i32;
        if ws.contains(&self.roles.anger) && anger >= bar.max(flee_at) {
            if let Some(d) = percepts.iter().find(|p| self.kinds[p.kind as usize].creature && (p.x - fx.x).abs().max((p.y - fx.y).abs()) <= 2) {
                return (Action::Snap { entity: d.entity }, format!("anger {anger} against danger {danger} (bar {bar}): snap"), vec![]);
            }
        }
        if self.flee_left > 0 {
            return (Action::Flee { from_x: self.flee_from.0, from_y: self.flee_from.1, speed }, "still fleeing".into(), vec![]);
        }
        // (`Config::fright`: going is weighed there.)
        if self.cfg.fright.is_none() && ((ws.contains(&self.roles.danger) && danger >= flee_at) || (ws.contains(&self.roles.anger) && anger >= flee_at)) {
            let mut src = surprised.iter().filter(|x| ws.contains(&x.0) && f.val(x.0) < 0).max_by_key(|x| (act(x.0), std::cmp::Reverse(self.tk(x.0)))).copied();
            // Round 2 (a fix that habituation, now the default, needs): a familiar creature no
            // longer surprises, so it was never fled from: a fox stood snapping at a dog it knew
            // while it was bitten again and again. Flee from a creature in sight that is on the
            // mind and feels bad, surprising or not (as `respond` already does for people).
            if src.is_none() && self.cfg.habituate {
                src = percepts.iter().filter(|p| self.kinds[p.kind as usize].creature && ws.contains(&p.node) && f.val(p.node) < 0).max_by_key(|p| (act(p.node), std::cmp::Reverse(self.tk(p.node)))).map(|p| (p.node, p.x, p.y));
            }
            let src = src.as_ref();
            if let Some(&(n, x, y)) = src {
                return (Action::Flee { from_x: x, from_y: y, speed }, format!("danger {danger} on my mind (bar {flee_at}), from {}", name(n)), vec![]);
            }
        }
        // (`Config::sleep_debt`: rest the mind could take now, as every sleep branch below needs it.)
        let rest_on = self.cfg.sleep_debt && self.rest_offered() && ws.contains(&self.roles.rest) && !self.pressed(s);
        if self.hunger_drive(&fx) >= EAT_AT {
            let seen = |id: u32| s.seen.iter().find(|e| e.id == id).is_some_and(|e| e.available);
            for p in percepts {
                // (Stage 5: with two appetites, what is wanted is this thing's own concept, so a
                // thirsty person by a berry bush doesn't eat because water is on its mind.)
                let wanted = if self.roles.hunger2 == u32::MAX { ws.contains(&self.roles.food) } else { ws.contains(&self.concept(p.kind)) };
                // (And the need is this thing's: water for thirst, food for hunger.)
                let need = self.faded(self.need_for(&fx, p.kind));
                // (`Config::sleep_debt`: the need has to beat tiredness, or be desperate; else
                // the bite is skipped and rest competes in the choice below.)
                if self.yields_to_rest(need, rest_on) { continue; }
                // (`harm1`: not while the other need is past the old cap and greater: the need
                // nearer a lethal limit goes first. Body against body, unfaded: `sleep_debt`'s
                // fade weighs a need against rest, not against the other need.)
                if self.cfg.harm1 && self.appetite(&fx) > 1000 && self.need_for(&fx, p.kind) < self.appetite(&fx) { continue; }
                // (`Config::forage`: food worth less than it expects is not eaten on sight: it is
                // weighed in the choice below, against looking elsewhere.)
                if let Some(w) = self.forage_worth(s, p.entity).filter(|_| self.kinds[p.kind as usize].edible && (p.x - fx.x).abs().max((p.y - fx.y).abs()) <= 1) {
                    let bar = self.forage_bar(&fx);
                    if w < bar {
                        if forage_out.1.is_empty() { forage_out.1 = format!("forage: {} in reach worth {w}, expected {bar}: worth less", name(p.node)); }
                        continue;
                    }
                    // (Nor eaten outright while food in sight looks worth more, even with the margin
                    // food in reach keeps: then it competes in the choice below, on the scale of
                    // worth, with going to the better.)
                    let better = self.forage_better(s, p.entity, p.x, p.y);
                    if let Some((bw, be)) = better {
                        if forage_out.1.is_empty() { forage_out.1 = format!("forage: {} in reach worth {w}, expected {bar}, but {be} in sight looks worth {bw}: weighed", name(p.node)); }
                        continue;
                    }
                }
                // (12.37: a desperate need eats what answers it whether or not it is on the mind.)
                // (`Config::no_gain`: a thing that has brought nothing pulls with its need less its doubt.)
                let need = self.less_doubt(need, p.entity);
                let desperate = self.cfg.desperate && need >= DESPERATE_AT;
                if need >= EAT_AT && self.kinds[p.kind as usize].edible && (p.x - fx.x).abs().max((p.y - fx.y).abs()) <= 1
                    && (ws.contains(&p.node) || wanted || desperate) && seen(p.entity) {
                    // (Note 17, `Fast`: food is weighed against the disgust its thought carries:
                    // hunger has to outweigh it, or be desperate.)
                    // (`Config::forage`: what it is worth and what was expected, in the log.)
                    if let Some(w) = self.forage_worth(s, p.entity) { forage_out.1 = format!("forage: {} in reach worth {w}, expected {}: worth it", name(p.node), self.forage_bar(&fx)); }
                    let disgust = if self.fast.on && self.is_food(p.kind) { self.fast.disgust } else { 0 };
                    if disgust > 0 {
                        if need >= DESPERATE_AT { *fast_out = FAST_DESPERATE; }
                        else if need - EAT_AT > disgust { *fast_out = FAST_OUTWEIGHED; }
                        else { *fast_out = FAST_REFUSED; continue; }
                        return (Action::Eat { entity: p.entity }, format!("eat {} (hunger {need} against disgust {disgust})", name(p.node)), vec![]);
                    }
                    return (Action::Eat { entity: p.entity }, format!("eat {}", name(p.node)), vec![]);
                }
            }
        }
        // (`Config::exhausted_sleeps`, 12.42: exhausted while a need presses, sleep wins over
        // going for it. Danger and what is within reach to eat or drink come first, above.)
        if self.cfg.exhausted_sleeps && !self.skip_sleep && self.mods.fatigue >= REST_YIELD_FULL && self.appetite(&fx) >= WAKE_HUNGER && !self.lethal_near() && (!self.harmed(&fx) || (self.cfg.harm_walk && self.desperate_floors(s, &|n| act(n), 1).is_empty())) {
            return (Action::Sleep, format!("exhausted (fatigue {}) with a pressing need: sleep wins", self.mods.fatigue), vec![]);
        }
        // (`Config::clock_sleep`: exhausted with no threat in sight, sleep wins over whatever else
        // pulls, a walk held at its margin included: past `REST_YIELD_FULL` the debt is near where
        // sleep takes a body against its will. Danger and what is within reach come first, above.)
        if self.cfg.clock_sleep && !self.skip_sleep && self.mods.fatigue >= REST_YIELD_FULL && self.calm_for_sleep() && !percepts.iter().any(|p| self.threat(p)) && !self.lethal_near() && (!self.harmed(&fx) || (self.cfg.harm_walk && self.desperate_floors(s, &|n| act(n), 1).is_empty())) {
            return (Action::Sleep, format!("exhausted (fatigue {}): sleep wins", self.mods.fatigue), vec![]);
        }
        let here = self.place_nodes.iter().copied().find(|&p| f.anchor(p).is_some_and(|a| { let (x, y) = a.xy(); (x - fx.x).abs().max((y - fx.y).abs()) <= 1 }));
        let top = ws.first().map(|&n| act(n)).unwrap_or(1).max(1);
        let mut cands: Vec<u32> = vec![];
        for &n in ws {
            let t = f.tags(n);
            if t & tag::PLACE != 0 { cands.push(n) } else if t & tag::ANCHORED != 0 { if let Some(p) = self.place_of(n) { cands.push(p) } }
        }
        // (`Config::where_k`: the most active places of this think, beside the workspace's.)
        if self.cfg.where_k > 0 {
            let mut ap: Vec<(i32, u32)> = self.place_nodes.iter().filter_map(|&p| { let a = act(p); (a > 0).then_some((-a, p)) }).collect();
            ap.sort_unstable();
            for &(_, p) in ap.iter().take(self.cfg.where_k as usize) { cands.push(p); }
        }
        let old = self.cfg.needs_in_choice;
        // (Round 2, 9.3: a seen thing that answers a need pulls by how much it is on the mind, not
        // by the drive; stage 3's rule is kept as `Config::needs_in_choice`.)
        let drive = |n: u32| if !old { if f.tags(n) & (tag::REST | tag::FOOD) != 0 { Self::salience(act(n), top) as i32 } else { 0 } } else if f.tags(n) & tag::REST != 0 { self.mods.fatigue } else if f.tags(n) & tag::FOOD != 0 { self.food_drive(n, &self.mods) } else { 0 };
        let mut seen_pull: Vec<(u32, i32)> = vec![];
        let mut novel_pull: Vec<(u32, i32)> = vec![];
        for p in percepts {
            if f.tags(p.node) & tag::ANCHORED != 0 || f.val(p.node) <= 0 || !ws.contains(&p.node) { continue; }
            let novelty = if p.error >= IGNORE_BELOW { p.error * NOVELTY_PULL / 1000 } else { 0 };
            if let Some(pi) = p.place { let pn = self.place_nodes[pi]; cands.push(pn); seen_pull.push((pn, act(p.node) * drive(p.node) / 1000)); novel_pull.push((pn, novelty)); }
        }
        // 12.37 (`Config::desperate`): a desperate need makes every place the mind expects its
        // object at a candidate, with a floor under its score.
        let mut floors_x = if self.cfg.desperate { self.desperate_floors_x(s, &|n| act(n), top) } else { vec![] };
        // (`Config::no_gain`: a source I went to for nothing pulls with its floor less its doubt.)
        if self.cfg.no_gain { for x in floors_x.iter_mut() { let d = self.doubt_of(no_gain_cell(x.2.0, x.2.1)); if d > 0 { x.1 = (x.1 * (1000 - d) as i64 / 1000).max(1); } } }
        let floors: Vec<(u32, i64, (i32, i32), u32)> = floors_x.iter().map(|x| (x.0, x.1, x.2, x.3)).collect();
        // (`Config::harm_walk`: a need past its old cap with no way known to meet it: nothing can be
        // done, so sleep is not barred by it.)
        let stuck = self.cfg.harm_walk && self.harmed(&fx) && floors.is_empty();
        for &(p, _, _, _) in &floors { cands.push(p); }
        // (`Config::rest_here`: rest's place is here. Rest on the mind lends the place underfoot its
        // pull, by tiredness; that place is a candidate whether or not it is on the mind.)
        let rest_pull = if self.cfg.rest_here && ws.contains(&self.roles.rest) && (!self.cfg.clock_sleep || self.mods.fatigue >= NAP_AT) { (act(self.roles.rest) as i64 * self.mods.fatigue.clamp(0, 1000) as i64 / 1000) as i32 } else { 0 };
        if rest_pull > 0 { if let Some(h) = here { cands.push(h); } }
        // (`wayback`: what an option leaves me with tonight, against staying: the night avoided
        // (staying's cost less the option's) is added after the walk's discount, not discounted
        // again. At noon every cost is 0; it appears when staying would put a good night out of reach.)
        let rad = self.geo.place_radius;
        let nt = self.tonight.as_ref().map(|n| { let (v0, at) = n.night_at(fx.x, fx.y, 0, 0, rad); (n, v0, n.night_at(fx.x, fx.y, n.gap, 0, rad).0 - v0, at) });
        // (Only an option that brings me nearer the best night I can still reach gains by the night
        // it avoids, and by how much of the way there it covers; one that takes me no nearer gains
        // nothing, and loses what it costs. Having set off for a night, a step away from it is no
        // help toward it.)
        let gain_xy = |x: i32, y: i32, stay: bool| -> i32 { match nt { Some((n, v0, cs, at)) => {
            let c = if stay { cs } else { n.night_of(x, y, dist(x, y, fx.x, fx.y), rad) - v0 };
            let g = cs - c;
            // (By how much of the way it covers: a step ten metres homeward gains a sliver.)
            let part = if stay { 1000 } else { match at { None => 1000, Some((bx, by)) => { let d0 = dist(fx.x, fx.y, bx, by) as i64; if d0 <= 0 { 1000 } else { ((d0 - dist(x, y, bx, by) as i64) * 1000 / d0).clamp(0, 1000) } } } };
            let g = if g > 0 { g as i64 * part / 1000 } else { g as i64 };
            (g * NIGHT_W / 1000) as i32 } None => 0 } };
        // (The places of the best nights known are options when going there avoids a night worse
        // than theirs: never while nothing costs, so a day goes as it did.)
        if let Some((n, _, _, _)) = nt { for b in &n.best { if self.place_nodes.contains(&b.0) && gain_xy(b.1, b.2, false) > 0 { cands.push(b.0); } } }
        // (A held place stays an option until I'm there or something beats it.)
        if let Some((_, Some((h, _)))) = nt.map(|x| (x.0, x.0.hold)) { if self.place_nodes.contains(&h) { cands.push(h); } }
        cands.sort_unstable(); cands.dedup();
        let mut scores = vec![];
        for &p in &cands {
            let mut a = act(p) + seen_pull.iter().filter(|x| x.0 == p).map(|x| x.1).max().unwrap_or(0);
            if Some(p) == here { a += rest_pull; }
            for &n in ws { if n != p && f.tags(n) & tag::ANCHORED != 0 && f.tags(n) & tag::PLACE == 0 && f.val(n) > 0 && self.place_of(n) == Some(p) {
                a += if f.tags(n) & tag::REST != 0 { act(n) * if old { self.mods.fatigue } else { Self::salience(act(n), top) as i32 } / 1000 } else { act(n) };
            } }
            scores.push((p, a, self.felt_in(f, p, &self.mods, &|n| act(n), top)));
        }
        let nov = |p: u32| novel_pull.iter().filter(|x| x.0 == p).map(|x| x.1).max().unwrap_or(0);
        // The cost of distance (stage 3): a place's worth is discounted by how far it is to walk.
        let wc = self.cfg.walk_cost as i64;
        let target = |p: u32| -> (i32, i32) { floors.iter().find(|x| x.0 == p).map(|x| x.2).unwrap_or_else(|| f.anchor(p).map(|a| a.xy()).unwrap_or((fx.x, fx.y))) };
        let far = |p: u32| -> i64 { if wc <= 0 { return 1000; } let (x, y) = target(p); wc * 1000 / (wc + dist(x, y, fx.x, fx.y) as i64) };
        let floor = |p: u32| floors.iter().filter(|x| x.0 == p).map(|x| x.1).max().unwrap_or(0);
        // (12.37: a desperate need's floor feels only half the cost of distance, so a far source
        // still beats staying put; nearer sources still win among sources.)
        // (A held night is not blind: a place now felt as bad (danger there, or what made its nights
        // good seen gone) loses it, and a better place in reach wins on its own gain. It is held as
        // a goal is, with `SWITCH_MARGIN`: another walk must beat it by that much.)
        let gain = |p: u32, felt: i32| -> i32 { let Some((n, _, _, _)) = nt else { return 0 }; let (x, y) = target(p); let stay = Some(p) == here || (x, y) == (fx.x, fx.y); let g = gain_xy(x, y, stay); match n.hold { Some((h, hg)) if h == p && !stay && felt >= 0 => (g.max(hg) as i64 * (1000 + SWITCH_MARGIN) as i64 / 1000) as i32, _ => g } };
        let total = |s: &(u32, i32, i32)| gain(s.0, s.2) + ((((s.1 as i64 * s.2.max(0) as i64 / 1000) as i32 + if s.2 >= 0 { nov(s.0) } else { 0 }) as i64 * far(s.0) / 1000).max(floor(s.0) * (1000 + far(s.0)) / 2000)) as i32;
        let best = scores.iter().max_by_key(|s| (total(s), std::cmp::Reverse(self.tk(s.0)))).copied();
        // Round 3 (`Config::sight_options`): a thing in sight that answers a need is an option, as
        // a place is. (node, x, y, score); the best one.
        // (`Config::forage`: the expectation food in sight is weighed against, and the best food
        // found worth it.)
        let fbar = self.forage_bar(&fx);
        let mut fpick: Option<(i64, u32)> = None;
        // (`Config::sleep_debt`: the needs as the bite weighs them, `faded`; and food the bite
        // would yield to rest is not walked to either, or a tired deer by its food walked on the spot.)
        let sight: Option<(u32, i32, i32, i32)> = if !self.cfg.sight_options || self.hunger_drive(&fx) < EAT_AT { None } else {
            let mut b: Option<(u32, i32, i32, i32)> = None;
            let mut bp: Option<(u32, i32, i32, i32)> = None;
            let mut bw = 0i64;
            for p in percepts {
                let need = self.faded(self.need_for(&fx, p.kind));
                // (In sight now and available: `s.seen` is this tick's sight.)
                if !self.kinds[p.kind as usize].edible || need < EAT_AT || !s.seen.iter().any(|e| e.id == p.entity && e.available) { continue; }
                // (`harm1`: not while the other need is past the old cap and greater, as for a
                // bite in reach: the need nearer a lethal limit goes first.)
                if self.cfg.harm1 && self.appetite(&fx) > 1000 && self.need_for(&fx, p.kind) < self.appetite(&fx) { continue; }
                if self.yields_to_rest(need, rest_on) { continue; }
                // On the mind: the thing's own node, or what it is (as the eat branch asks).
                let n = if ws.contains(&p.node) { p.node } else if ws.contains(&self.concept(p.kind)) { self.concept(p.kind) } else { continue };
                let a = act(n) as i64;
                let felt = self.felt_in(f, n, &self.mods, &|q| act(q), top).max(0) as i64;
                // (`Config::forage`: a food the senses price is weighed by its worth, net of the walk,
                // so with no cost of distance on top; worth less than expected, its score falls in
                // proportion. Ties go to the worthier.)
                let wv = self.forage_seen_worth(s, p.entity, p.x, p.y);
                let farv = if wv.is_some() || wc <= 0 { 1000 } else { wc * 1000 / (wc + dist(p.x, p.y, fx.x, fx.y) as i64) };
                let q = wv.map_or(1000, |(w, _)| if w >= fbar || fbar <= 0 { 1000 } else { (w.max(0) as i128 * 1000 / fbar as i128) as i64 });
                if let Some((w, _)) = wv { if q >= 1000 && fpick.is_none_or(|(pw, pe)| (w, std::cmp::Reverse(p.entity)) > (pw, std::cmp::Reverse(pe))) { fpick = Some((w, p.entity)); } }
                let t = (a * felt / 1000 * farv / 1000 * q / 1000).min(i32::MAX as i64) as i32 + gain_xy(p.x, p.y, (p.x, p.y) == (fx.x, fx.y));
                // (`Config::no_gain`: less its doubt.)
                let t = self.less_doubt(t, p.entity);
                // (Priced food: the worthiest, as it looks from here with food in reach's margin,
                // is the one gone for; the rest by score, as before.)
                match wv {
                    Some((_, held)) => if bp.is_none_or(|x: (u32, i32, i32, i32)| (held, std::cmp::Reverse(p.entity)) > (bw, std::cmp::Reverse(x.0))) { bp = Some((p.entity, p.x, p.y, t)); bw = held; },
                    None => if b.is_none_or(|x| (t, std::cmp::Reverse(p.entity)) > (x.3, std::cmp::Reverse(x.0))) { b = Some((p.entity, p.x, p.y, t)); },
                }
            }
            match (b, bp) { (Some(x), Some(y)) => Some(if x.3 > y.3 { x } else { y }), (x, y) => y.or(x) }
        };
        // (`Config::felt_things`: a thing in sight that stays put, which a need felt now has
        // learnt, by relief, to ease, is an option, scored as food in sight is; not one the body
        // already stands at, where staying is what eases.)
        let mut felt_pick = None;
        let sight = if self.cfg.felt_things == [u32::MAX; 7] { sight } else {
            let mut b = sight;
            for p in percepts {
                if self.kinds[p.kind as usize].edible || !self.kinds[p.kind as usize].landmark || self.here_things.contains(&p.entity) || !s.seen.iter().any(|e| e.id == p.entity) || !ws.contains(&p.node) { continue; }
                if !self.cfg.felt_things.iter().any(|&n| n != u32::MAX && act(n) > 0 && f.find(n, p.node, lt::FEELS).is_some_and(|k| f.slow(k) > 0)) { continue; }
                let a = act(p.node) as i64;
                let felt = self.felt_in(f, p.node, &self.mods, &|q| act(q), top).max(0) as i64;
                let farv = if wc <= 0 { 1000 } else { wc * 1000 / (wc + dist(p.x, p.y, fx.x, fx.y) as i64) };
                let t = (a * felt / 1000 * farv / 1000).min(i32::MAX as i64) as i32 + gain_xy(p.x, p.y, (p.x, p.y) == (fx.x, fx.y));
                if b.is_none_or(|x: (u32, i32, i32, i32)| (t, std::cmp::Reverse(p.entity)) > (x.3, std::cmp::Reverse(x.0))) { b = Some((p.entity, p.x, p.y, t)); felt_pick = Some(p.entity); }
            }
            if b.map(|x| x.0) != felt_pick { felt_pick = None; }
            b
        };
        // (`Config::forage`: **looking elsewhere** is an option too, scored as the hunger's own
        // object would be at the expected rate: what food answers the hunger pulls, as it feels.
        // It beats the best food in sight only when that is worth less than expected and scores
        // under it; then no food in sight is gone to, and the layer's search may take the mind on.)
        // (`Config::new_ground`: looking elsewhere is a walk somewhere, weighed as such, `weigh_walk`.)
        let before = std::mem::take(&mut forage_out.1);
        let walks = self.cfg.new_ground.is_some() && s.worth.as_ref().is_some_and(|w| w.trip.is_some());
        let sight = if walks {
            let c = self.roles.food;
            let pull = (act(c) as i64 * self.felt_in(f, c, &self.mods, &|q| act(q), top).max(0) as i64 / 1000).min(i32::MAX as i64) as i32;
            let (to, said) = self.weigh_walk(s, sight, pull, fbar, rest_on);
            if to.map(|x| x.0) != felt_pick { felt_pick = None; }
            forage_out.1 = said;
            to
        } else { match sight {
            Some(x) if self.cfg.forage.is_some() => match self.forage_seen_worth(s, x.0, x.1, x.2) {
                Some((w, _)) => {
                    let c = self.roles.food;
                    let sa = (act(c) as i64 * self.felt_in(f, c, &self.mods, &|q| act(q), top).max(0) as i64 / 1000).min(i32::MAX as i64) as i32;
                    if w < fbar && sa > x.3 {
                        forage_out.1 = format!("forage: best food in sight {} worth {w}, expected {fbar}: worth less (score {} against {sa} for looking elsewhere)", x.0, x.3);
                        None
                    } else {
                        forage_out.1 = format!("forage: food in sight {} worth {w}, expected {fbar}: {} (score {} against {sa} for looking elsewhere)", x.0, if w >= fbar { "worth it" } else { "worth less" }, x.3);
                        Some(x)
                    }
                }
                None => Some(x),
            },
            x => x,
        } };
        if !before.is_empty() { forage_out.1 = if forage_out.1.is_empty() { before } else { format!("{before}; {}", forage_out.1) }; }
        forage_out.0 = fpick.map(|x| x.1);
        let best_t = best.map_or(0, |b| total(&b));
        // Round 2, stage 4 (9.1): offered procedures compete with the best place (and with a goal
        // on the way, at its margin). An offer's score is its node's activation, lifted by the
        // held intent's focus if it is the intent, times how it feels, discounted by distance as a
        // place is; the procedure running keeps `SWITCH_MARGIN`.
        if !self.procs.offers.is_empty() {
            let focus = self.mods.focus as i64;
            let mut opt: Option<(u32, i32)> = None;
            for o in &self.procs.offers {
                let a = act(o.node) as i64;
                if a <= 0 { continue; }
                let a = if Some(o.node) == self.held.intent { a * (1000 + focus) / 1000 } else { a };
                let felt = self.felt_in(f, o.node, &self.mods, &|n| act(n), top).max(0) as i64;
                let farv = if wc <= 0 { 1000 } else { wc * 1000 / (wc + dist(o.x, o.y, fx.x, fx.y) as i64) };
                let mut t = (a * felt / 1000 * farv / 1000).min(i32::MAX as i64) as i32 + gain_xy(o.x, o.y, (o.x, o.y) == (fx.x, fx.y));
                if self.procs.running == Some(o.node) { t = (t as i64 * (1000 + SWITCH_MARGIN) as i64 / 1000) as i32; }
                if opt.is_none_or(|b| t > b.1) { opt = Some((o.node, t)); }
            }
            let gs_kept = match (goal_of(self.goal, here), self.cfg.hold_goal) { (Some(g), true) => scores.iter().find(|s| s.0 == g).map(|s| (total(s) as i64 * (1000 + SWITCH_MARGIN) as i64 / 1000) as i32).filter(|&x| x >= WALK_AT).unwrap_or(0), _ => 0 };
            let place_t = best.map_or(0, |b| total(&b)).max(gs_kept).max(sight.map_or(0, |x| x.3));
            if let Some((n, t)) = opt {
                offer_won.1 = Some((t, place_t));
                if t >= WALK_AT && t > place_t {
                    offer_won.0 = Some(n);
                    return (Action::Stay, format!("procedure: {} (score {t} against the best place {place_t})", name(n)), scores);
                }
            }
        }
        if let Some(pz) = self.puzzle {
            let pp = self.place_nodes[pz.place];
            let best_ok = best.filter(|b| total(b) >= WALK_AT);
            // (`wayback`: a search walk is weighed with the night it leaves me with, as every
            // option is: one that puts a good night out of reach loses what that costs.)
            let wp = || match self.search_wp {
                Some((x, y)) if (x - fx.x).abs().max((y - fx.y).abs()) > 1 => (x, y),
                _ => self.next_waypoint(s, pz),
            };
            let night_ok = |w: (i32, i32)| nt.is_none() || pz.strength + gain_xy(w.0, w.1, false) >= SEARCH_AT;
            if pz.strength >= SEARCH_AT && best_ok.is_none_or(|b| b.0 == pp) && (nt.is_none() || night_ok(wp())) {
                let wp = wp();
                return (Action::WalkTo { x: wp.0, y: wp.1 }, format!("search for the missing {} (puzzle {})", self.kinds[pz.kind as usize].name, pz.strength), scores);
            }
        }
        let on_me = |n: u32| (self.cfg.own_cell && target(n) == (fx.x, fx.y)) || (!self.here_cells.is_empty() && self.here_cells.contains(&target(n)));
        let goal = goal_of(self.goal, here).filter(|&g| !on_me(g));
        let goal_score = goal.and_then(|g| scores.iter().find(|s| s.0 == g)).map(total);
        // A thing in sight that beats the best place (and a goal on the way, by the margin a goal
        // keeps): walk to it.
        if let Some((e, x, y, t)) = sight {
            let goal_holds = self.cfg.hold_goal && goal_score.is_some_and(|gs| gs >= WALK_AT && (t as i64) * 1000 < gs as i64 * (1000 + SWITCH_MARGIN) as i64);
            if t >= WALK_AT && t > best_t && !goal_holds {
                // (`Config::forage`: food in reach that won the choice though worth less than
                // expected is eaten, not walked to.)
                if self.forage_worth(s, e).is_some() && (x - fx.x).abs().max((y - fx.y).abs()) <= 1 {
                    return (Action::Eat { entity: e }, format!("eat what I see, {} (score {t} against the best place {best_t})", e), scores);
                }
                if felt_pick == Some(e) { *walk_thing = Some(e); }
                if walks && e == crate::ground::WALK { return (Action::WalkTo { x, y }, format!("trip: look for food at ({x}, {y}) (score {t} against the best place {best_t})"), scores); }
                return (Action::WalkTo { x, y }, format!("go to what I see, {} (score {t} against the best place {best_t})", e), scores);
            }
        }
        // Commitment (stage 3): a goal on the way is kept while nothing beats it by the margin,
        // the place underfoot included.
        let keep_goal = self.cfg.hold_goal && matches!((best, goal, goal_score), (Some(b), Some(g), Some(gs)) if b.0 != g && total(&b) * 1000 < gs * (1000 + SWITCH_MARGIN) && gs >= WALK_AT);
        // 12.37: a desperate need's source wins at the place I'm at, but what answers it is cells
        // away: go to it.
        if let Some(b) = best { if let Some(&(_, _, (tx, ty), want)) = floors.iter().find(|x| x.0 == b.0) {
            if (tx - fx.x).abs().max((ty - fx.y).abs()) > 1 && total(&b) >= WALK_AT && !keep_goal {
                *walk_for = Some(want);
                // (`Config::sight_empty`, (b): the doubted share of a need: a search round the least doubtful source.)
                if floors_x.iter().any(|x| x.0 == b.0 && x.4) {
                    return (Action::WalkTo { x: tx, y: ty }, format!("search round the least doubtful {} (desperate; score {})", name(b.0), total(&b)), scores);
                }
                return (Action::WalkTo { x: tx, y: ty }, format!("desperate: walk to {} (score {})", name(b.0), total(&b)), scores);
            }
        } }
        // (`Config::rest_here`, standing at no known place: rest here is the body's own cell, felt as
        // rest itself feels; it competes with the best place (and a goal, at its margin).
        // `Config::rest_at_place`: at a known place as well.)
        if rest_pull > 0 && (here.is_none() || self.cfg.rest_at_place) && !self.skip_sleep {
            // (`Config::rest_spot`: rest here is felt as resting here feels: rest without the places it
            // is linked to, and the place underfoot in full, a bad one too.)
            let rf = if self.cfg.rest_spot { self.felt_in_x(f, self.roles.rest, &self.mods, &|n| act(n), top, false) + here.map_or(0, |pl| self.felt_in(f, pl, &self.mods, &|n| act(n), top)) } else { self.felt_in(f, self.roles.rest, &self.mods, &|n| act(n), top) };
            let r = (rest_pull as i64 * rf.max(0) as i64 / 1000) as i32;
            let calm = self.calm_for_sleep();
            let beats = best.is_none_or(|b| r > total(&b)) && goal_score.is_none_or(|gs| (r as i64) * 1000 >= gs as i64 * (1000 + SWITCH_MARGIN) as i64);
            if r >= WALK_AT && beats && calm && self.puzzle.is_none_or(|pz| pz.strength < SEARCH_AT) && self.mods.fatigue >= NAP_AT && (!self.pressed(s) || stuck) {
                return (Action::Sleep, format!("tired (fatigue {}), rest here (score {r}): sleeps", self.mods.fatigue), scores);
            }
        }
        let at = if best.is_some_and(|b| on_me(b.0)) { here.or(best.map(|b| b.0)) } else { here };
        if let (Some(b), Some(h), false) = (best, at, keep_goal) { if b.0 == h || on_me(b.0) {
            let hi = self.place_nodes.iter().position(|&p| p == h);
            let rests_here = rest_pull > 0 || percepts.iter().any(|p| self.kinds[p.kind as usize].shelter && p.place.is_some() && (p.place == hi || p.place.is_some_and(|q| on_me(self.place_nodes[q]))));
            let calm = self.calm_for_sleep();
            let puzzled_here = self.puzzle.is_some_and(|pz| pz.strength >= SEARCH_AT && (self.place_nodes[pz.place] == h || on_me(self.place_nodes[pz.place])));
            if !self.skip_sleep && calm && !puzzled_here && self.mods.fatigue >= NAP_AT && ws.contains(&self.roles.rest) && rests_here && (!self.pressed(s) || stuck) {
                return (Action::Sleep, format!("tired (fatigue {}), resting at {}: sleeps", self.mods.fatigue, name(h)), scores);
            }
            return (Action::Stay, format!("stay at {} (score {})", name(h), total(&b)), scores);
        } }
        let pick = match (best, goal, goal_score) {
            (Some(b), Some(g), Some(gs)) if b.0 != g && total(&b) * 1000 < gs * (1000 + SWITCH_MARGIN) && gs >= WALK_AT => Some((g, gs)),
            (Some(b), _, _) if total(&b) >= WALK_AT => Some((b.0, total(&b))),
            _ => None,
        };
        let scores_out = scores.clone();
        match pick {
            Some((p, sc)) => {
                if let Some((n, _, _, _)) = nt { let fl = scores.iter().find(|x| x.0 == p).map_or(0, |x| x.2); let g = gain(p, fl); if g > 0 { n.chosen.set(Some((p, g))); } }
                let (x, y) = target(p);
                *walk_for = floors.iter().find(|x| x.0 == p).map(|x| x.3);
                (Action::WalkTo { x, y }, format!("walk to {} (score {sc})", name(p)), scores_out)
            }
            None => (Action::Stay, "nothing pulls".into(), scores_out),
        }
    }

    /// Stage 3: the danger-response competition. Every response is a node, scored by its activation.
    /// **Flee is the reflex**: one strong hop from danger, in play as soon as danger passes the flee
    /// bar, and made stronger by stress. The **options** (fight, call, freeze, hold, aid) must be
    /// reached by thought (at least `OPTION_AT` active), so they need more hops, which stress takes
    /// away. Company read off the mind's "ally" node emboldens. The response under way keeps a margin.
    /// Returns None when no threat is sensed or heard, or nothing passes its bar (ordinary life).
    pub fn respond(&self, rs: &Responses, st: &Activation, s: &Sense, ws: &[u32], percepts: &[Percept]) -> Option<(Action, String, u8, Vec<(u8, i32)>)> {
        let fx = s.body;
        let act = |n: u32| if n == u32::MAX { 0 } else { st.act[n as usize] };
        let threat = percepts.iter().filter(|p| self.threat(p))
            .min_by_key(|p| (d2(p.x, p.y, fx.x, fx.y), p.entity)).cloned();
        let alarm = self.held.alarm.filter(|a| s.tick <= a.3 + ALARM_KEEP);
        if threat.is_none() && alarm.is_none() { return None; }
        let stress = self.mods.stress;
        let speed = if stress >= 500 { 3 } else { 2 };
        let mut from = threat.as_ref().map(|t| (t.x, t.y)).or(alarm.map(|a| (a.1, a.2))).unwrap();
        if self.cfg.flee_from_all && threat.is_some() {
            let (mut sx, mut sy, mut sw) = (0i64, 0i64, 0i64);
            for p in percepts.iter().filter(|p| self.threat(p)) { let wt = 1_000_000 / (1 + d2(p.x, p.y, fx.x, fx.y) as i64); sx += p.x as i64 * wt; sy += p.y as i64 * wt; sw += wt; }
            if sw > 0 { from = ((sx / sw) as i32, (sy / sw) as i32); }
        }
        let flee_at = FLEE_AT * (1000 - stress / 2) / 1000;
        let danger = act(self.roles.danger);
        // The reflex: once danger on the mind passes the bar, "run" is in play straight away (one
        // strong hop from danger), whether or not it made the workspace; stress makes it stronger.
        let reflex = ws.contains(&self.roles.danger) && danger >= flee_at;
        let flee = if reflex || ws.contains(&rs.flee) { act(rs.flee) * (1000 + stress) / 1000 } else { 0 };
        let mut sc: Vec<(u8, i32)> = vec![(R_FLEE, if flee >= OPTION_AT { flee } else { 0 })];
        for r in [R_FIGHT, R_CALL, R_FREEZE, R_HOLD, R_AID] {
            let n = rs.node(r);
            if n == u32::MAX { continue; }
            // What the body can do here: fight, hold and freeze face a threat in sight; aid goes to
            // a cry heard with no threat in sight.
            let can = match r { R_FIGHT | R_HOLD | R_FREEZE => threat.is_some(), R_AID => threat.is_none() && alarm.is_some(), _ => true };
            if can && act(n) >= OPTION_AT { sc.push((r, act(n))); }
        }
        // Company (sensed, through the mind's own learnt links to "ally") emboldens.
        let courage = if self.cfg.courage_spread { self.mods.courage } else if rs.ally == u32::MAX { 0 } else { (act(rs.ally) as i64 * COURAGE as i64 / 1000).min(1000) as i32 };
        // (Round 2: with `Config::courage_spread` courage has already acted on spreading; stage 3's
        // multiplier on the scores is the ablation.)
        if !self.cfg.courage_spread { for x in sc.iter_mut() { match x.0 { R_FLEE => x.1 = x.1 * (1000 - courage / 2) / 1000, R_HOLD | R_FIGHT | R_AID => x.1 = x.1 * (1000 + courage) / 1000, _ => {} } } }
        if let Some(r) = self.held.response { for x in sc.iter_mut() { if x.0 == r { x.1 = x.1 * (1000 + SWITCH_MARGIN) / 1000; } } }
        let best = sc.iter().filter(|x| x.1 > 0).max_by_key(|x| (x.1, std::cmp::Reverse(x.0))).copied()?;
        let list: Vec<String> = sc.iter().map(|x| format!("{} {}", R_NAMES[x.0 as usize], x.1)).collect();
        let why = format!("{}: {} (danger {danger}, stress {stress}, reflex bar {flee_at}, courage {courage})", R_NAMES[best.0 as usize], list.join(", "));
        let a = match best.0 {
            R_FLEE => Action::Flee { from_x: from.0, from_y: from.1, speed },
            R_FIGHT => { let t = threat.as_ref().unwrap(); if (t.x - fx.x).abs().max((t.y - fx.y).abs()) <= 2 { Action::Snap { entity: t.entity } } else { Action::Charge { entity: t.entity, x: t.x, y: t.y } } }
            R_HOLD => Action::Hold { entity: threat.as_ref().unwrap().entity },
            R_FREEZE => Action::Freeze,
            R_CALL => Action::Call,
            _ => { let al = alarm.unwrap(); Action::WalkTo { x: al.1, y: al.2 } }
        };
        Some((a, why, best.0, sc))
    }

    /// Is this percept a threat to this mind: a creature that feels bad to it, or (stage 4) a
    /// person it feels badly about and has learnt to link with danger (a rival: `HOSTILE_AT`).
    pub fn threat(&self, p: &Percept) -> bool {
        let k = &self.kinds[p.kind as usize];
        if self.store.val(p.node) >= 0 { return false; }
        if k.creature { return true; }
        k.tracked && self.store.find(p.node, self.roles.danger, lt::ASSOC).is_some_and(|l| self.store.slow(l) as i32 >= HOSTILE_AT)
    }

    /// Stage 3: form an intent (a plan node of this mind's own): it is brought to mind now and held
    /// by rehearsal while it stays in the workspace.
    pub fn form_intent(&mut self, n: u32) { self.held.intent = Some(n); self.held.lapse = 0; self.held.boost = Some((n, 1000)); }

    /// The next search waypoint: a hashed bearing from the puzzle's place, at a radius that
    /// grows with each waypoint tried.
    fn next_waypoint(&self, s: &Sense, pz: Puzzle) -> (i32, i32) { self.search_point(s.seed, pz.since, self.search_n, self.place_xy(pz.place)) }
    /// The search's waypoint rule (`next_waypoint`), from any origin: the `n`th waypoint of a
    /// search begun at tick `since` round (px, py), a hashed bearing at a radius that grows with
    /// each waypoint tried (`Config::search_near`'s radii, or the old ones). The pull past the cap
    /// (`harm2`, `wild::bridge`) searches by it too.
    pub fn search_point(&self, seed: u64, since: u32, n: u32, (px, py): (i32, i32)) -> (i32, i32) {
        let n = n as i32;
        let r = if self.cfg.search_near { (SEARCH2_R0 + n * SEARCH2_STEP).min(SEARCH2_MAX) } else { (4 + n * 3).min(30) };
        let h = hash(seed, since as u64, n as u64, 0x5ea2c);
        const DIRS: [(i32, i32); 16] = [(1000, 0), (924, 383), (707, 707), (383, 924), (0, 1000), (-383, 924), (-707, 707), (-924, 383),
            (-1000, 0), (-924, -383), (-707, -707), (-383, -924), (0, -1000), (383, -924), (707, -707), (924, -383)];
        let (dx, dy) = DIRS[(h % 16) as usize];
        ((px + dx * r / 1000).clamp(0, self.geo.grid_w - 1), (py + dy * r / 1000).clamp(0, self.geo.grid_h - 1))
    }

    /// Track the action the world actually received (so commitment survives).
    pub fn commit(&mut self, s: &Sense, a: Action) {
        // (Round 2: what the body goes on with between thinks.)
        self.cont = Some(a);
        if self.last.searching {
            if let Action::WalkTo { x, y } = a { if self.search_wp != Some((x, y)) { self.search_wp = Some((x, y)); self.search_n += 1; } }
        }
        match a {
            Action::WalkTo { x, y } => {
                self.goal = self.place_nodes.iter().copied().find(|&p| self.store.anchor_xy(p) == Some((x, y)));
                // (`walk_once`: already there, so the goal is reached, as `Stay` clears it.)
                if self.cfg.walk_once && (s.body.x, s.body.y) == (x, y) { self.goal = None; }
            }
            Action::Flee { .. } => { self.flee_left = (self.flee_left - 1).max(0); self.goal = None; }
            Action::Eat { .. } | Action::Snap { .. } | Action::Gather { .. } | Action::PutDown { .. } | Action::Light { .. } | Action::Tend { .. } => {}
            Action::Hold { .. } | Action::Freeze | Action::Call | Action::Charge { .. } => { self.goal = None; }
            Action::Stay => {
                let fx = s.body;
                if self.goal.is_some_and(|g| self.store.anchor_xy(g).is_some_and(|(x, y)| (x - fx.x).abs().max((y - fx.y).abs()) <= 1)) { self.goal = None; }
            }
            Action::Sleep => { self.goal = None; if !s.body.asleep { self.napping = true; } }
            Action::GetUp => {}
        }
        if self.small.is_some() { self.distil(s, &a); }
    }

    fn learn_expectations(&mut self, s: &Sense, percepts: &[Percept]) {
        let sight = self.geo.sight;
        let mut seen: Vec<usize> = vec![];
        for pi in 0..self.place_nodes.len() {
            if !self.place_learnt(pi) { continue; }
            let (plx, ply) = self.place_xy(pi);
            let d = d2(s.body.x, s.body.y, plx, ply);
            // Stage 5 (fix): a thing seen and put at a place whose centre is out of sight (it is in
            // sight, near the place's edge) is learnt there too; before, its expectation never
            // grew, so it surprised the mind on every tick it was in view (found in the village).
            let here = percepts.iter().any(|p| p.place == Some(pi));
            if d > sight * sight && !(self.cfg.expect_at_edge && here) { continue; }
            if self.cfg.prune_places || self.cfg.dormancy { if self.place_seen.len() <= pi { self.place_seen.resize(pi + 1, self.nights); } self.place_seen[pi] = self.nights; }
            // (Stage 5: the same rule as before, without visiting every kind for every percept.)
            seen.clear();
            seen.extend(percepts.iter().filter(|p| p.place == Some(pi)).map(|p| key(p.kind, p.approaching)));
            seen.sort_unstable(); seen.dedup();
            let e = &mut self.expect[pi];
            // (`Config::dark_no_evidence`: only where I can see now; not seeing it in the dark says nothing.)
            if d <= 16 && (!self.cfg.dark_no_evidence || self.seeing.covers(d)) { e.map(|k, x| if seen.binary_search(&k).is_err() { x - x / 64 } else { x }); }
            for &k in &seen { let x = e[k]; e.set(k, x + (1000 - x) / 32); }
        }
    }

    /// Fast weights: links between co-active workspace nodes strengthen, scaled by arousal. Links
    /// touching a place learn only while the body is at that place.
    fn hebbian(&mut self, st: &Activation, ws: &[u32], here: Option<u32>, tick: u32, food_here: &[u32], things_here: &[(u32, u32)], dt: u32) {
        let a = (self.mods.arousal as i64 + BASE_ENCODE) * dt as i64;
        let mut ls: Vec<Link> = vec![];
        for &u in ws {
            ls.clear(); self.store.links(u, &mut ls);
            for l in &ls {
                let v = l.to;
                if v == u || !ws.contains(&v) || u == self.roles.loss || v == self.roles.loss { continue; }
                if l.fast < 0 { continue; }
                // Round 2 (9.4): feelings about people are moved only by episodes, not by co-activation.
                if self.cfg.protect_social && self.is_rel(u, v) { continue; }
                // (Review: a record of what was said to whom is written only by saying it.)
                if l.ty == lt::TOLD { continue; }
                // (Note 18, `Fast::v3`: use feeds the belief's own links only while the fasting
                // time is on the mind.)
                if self.fast3_link(u, v) && self.time_on(st, ws) == 0 { continue; }
                let place = |n: u32| self.store.tags(n) & tag::PLACE != 0;
                if (place(u) && Some(u) != here) || (place(v) && Some(v) != here) { continue; }
                // (`Config::relief_objs`: a place's links with what a need wants are relief's to learn.)
                if (place(u) && self.cfg.relief_objs.contains(&v)) || (place(v) && self.cfg.relief_objs.contains(&u)) { continue; }
                // (`Config::want_here`: a place learns what a need wants only where a thing answering
                // it is in sight.)
                let in_sight = |x: u32| things_here.iter().any(|&(n, c)| n == x || c == x);
                if (place(u) && self.cfg.want_here.contains(&v) && !in_sight(v)) || (place(v) && self.cfg.want_here.contains(&u) && !in_sight(u)) { continue; }
                // Stage 5 (`food_contingent`): a place learns a link to a food only while that food
                // is in sight there. Thinking of food while sitting by the stream doesn't make the
                // stream a place to eat (found in the village: hungry people stayed by the water).
                if self.cfg.food_contingent && (place(u) || place(v)) {
                    let other = if place(u) { v } else { u };
                    if self.store.tags(other) & tag::FOOD != 0 && !food_here.contains(&other) { continue; }
                }
                let co = st.act[u as usize].min(1000) as i64 * st.act[v as usize].min(1000) as i64 / 1000;
                let room = (1000 - l.fast as i64).max(0);
                let d = if self.cfg.stochastic_learning {
                    let (num, den) = (co * a * room, HEBB_RATE * 1000);
                    let r = num % den;
                    (num / den + (r > 0 && (hash(self.who, tick as u64, l.key, 0x4ebb) % den as u64) < r as u64) as i64) as i32
                } else { (co * a / HEBB_RATE * room / 1000) as i32 };
                if d != 0 { self.store.set_fast(l.key, (l.fast as i32 + d).min(1000) as i16); }
            }
        }
    }

    /// A night: asleep, a night's consolidation; lying awake (`skip_sleep`), `NIGHT_TICKS`
    /// waking ticks with the body held still.
    pub fn night(&mut self, s: &Sense) {
        // (`Config::night_fade`: the small table forgets once a whole night, in `sleep_for`.)
        if self.small.is_some() && self.cfg.night_fade.is_none() { self.small_night(); }
        if !self.skip_sleep { if let Some(day) = self.cfg.night_fade { self.sleep_for(s.tick, day); } else { self.sleep(); } return; }
        let mut wd = s.clone();
        wd.body.asleep = false;
        for _ in 0..NIGHT_TICKS { self.step(&wd); wd.tick += 1; }
        self.goal = None; self.flee_left = 0; self.search_wp = None;
    }

    /// R4 S5: give back what the mind's growing lists hold beyond what they use (vector slack),
    /// once a night. Capacity is never read, so nothing a mind does can change.
    pub fn trim(&mut self) {
        self.store.trim();
        for r in self.expect.iter_mut() { r.shrink(); }
        self.expect.shrink_to_fit();
        self.cold.shrink_to_fit();
        self.place_nodes.shrink_to_fit(); self.place_seen.shrink_to_fit(); self.episodes.shrink_to_fit();
        self.entity_nodes.shrink_to_fit(); self.entity_kinds.shrink_to_fit();
    }

    /// Sleep: a night's consolidation budget spent on the backlog, then a rested mind.
    pub fn sleep(&mut self) {
        self.consol.last_units = 0;
        let charged = std::mem::take(&mut self.charged);
        self.consolidate(NIGHT_TICKS as i64 * SLEEP_BUDGET - charged, true);
        self.day_novelty = 0;
        self.fade_own();
        if !self.spent.is_empty() { self.fade_spent(); }
        if self.cfg.prune_places { self.prune_places(); }
        if self.cfg.dormancy { self.fade_expectations(); self.go_dormant(); }
        self.trim();
        self.nights += 1;
        self.st.clear();
        self.mods.arousal = 0;
        self.mods.stress = 0;
        self.mods.mood /= 2;
        self.mods.fatigue = self.pressure();
        self.goal = None;
        self.flee_left = 0;
        self.search_wp = None;
    }

    /// `Config::night_fade`: sleep at the senses' tick `tick`, doing the work owed for the time
    /// since the last call, with `day` ticks to a full night's worth. The rules (integers only):
    /// - **the time owed** `dt` is `tick - night_at` (wrapping), at most `NIGHT_FADE_MAX` days (a
    ///   longer gap, a mind loaded into a later world, is cut: the rest is let go). The first call
    ///   (`night_at` is `None`) owes one whole night, as every call did before;
    /// - **consolidation** spends `B(t) = t x NIGHT_TICKS x SLEEP_BUDGET / day` (floored) for `t`
    ///   ticks into the night: the time from `night_part` to `night_part + dt` is cut at each
    ///   whole day, and each piece `[a, b)` spends `B(b) - B(a)`, so the budgets telescope:
    ///   any split of the same time spends the same total, exactly, a whole day exactly
    ///   `NIGHT_TICKS x SLEEP_BUDGET` (no residue). What waking consolidation already took
    ///   (`charged`) comes off the first pieces of the call;
    /// - **at each whole day** crossed: the day's novelty resets, then one night's fading (as
    ///   `sleep`, the small table's forgetting first) and `nights += 1`. Fading is per whole
    ///   night: it never runs on a part, so no rounding of a part-fade can drift (a part has no
    ///   fade; the time carries in `night_part` to the next call);
    /// - **every call**, as at the end of `sleep`: `trim`, and the mind wakes rested (activation
    ///   cleared, arousal and stress 0, mood halved, fatigue from the backlog, no goal).
    /// Residue: consolidation is greedy (the strongest episode first while its cost fits, then fast
    /// weights), so two parts of a night spend the same budget as the whole but can spend it on
    /// other things when the backlog is more than the first part's budget (the first part stops
    /// at an episode that doesn't fit and spends what is left on fast weights). With a backlog the
    /// first part clears, the parts and the whole end in the same memory. The mood halves at each
    /// call (a waking, not memory).
    pub fn sleep_for(&mut self, tick: u32, day: u32) {
        let day = day.max(1) as u64;
        let budget = NIGHT_TICKS as i64 * SLEEP_BUDGET;
        let (from, to) = match self.night_at {
            None => (0, day),
            Some(t0) => { let p = self.night_part as u64; (p, p + (tick.wrapping_sub(t0) as u64).min(NIGHT_FADE_MAX as u64 * day)) }
        };
        let b = |t: u64| (t as i128 * budget as i128 / day as i128) as i64;
        self.consol.last_units = 0;
        let mut owed = std::mem::take(&mut self.charged);
        let mut a = from;
        while a < to {
            let end = ((a / day + 1) * day).min(to);
            let units = b(end) - b(a) - owed;
            owed = (-units).max(0);
            if units > 0 { self.consolidate(units, true); }
            if end % day == 0 {
                self.day_novelty = 0;
                if self.small.is_some() { self.small_night(); }
                self.fade_own();
                if !self.spent.is_empty() { self.fade_spent(); }
                if self.cfg.prune_places { self.prune_places(); }
                if self.cfg.dormancy { self.fade_expectations(); self.go_dormant(); }
                self.nights += 1;
            }
            a = end;
        }
        self.night_part = (to % day) as u32;
        self.night_at = Some(tick);
        self.trim();
        self.st.clear();
        self.mods.arousal = 0;
        self.mods.stress = 0;
        self.mods.mood /= 2;
        self.mods.fatigue = self.pressure();
        self.goal = None;
        self.flee_left = 0;
        self.search_wp = None;
    }

    /// Stage 5: a night's fading of the links touching spent intents (`Mind::spent`): `SPENT_FADE`
    /// per mille of each, stochastically rounded; below `PRUNE_BELOW` with no fast trace, removed.
    /// A spent node with no links left is let go. Returns the links removed.
    pub fn fade_spent(&mut self) -> u32 {
        let spent = self.spent.clone();
        let mut gone = vec![];
        for u in self.store.own_sources() {
            let bd = self.store.base_degree(u);
            for l in self.store.links_vec(u).into_iter().skip(bd) {
                if !spent.contains(&u) && !spent.contains(&l.to) { continue; }
                let num = l.slow as i64 * SPENT_FADE;
                let d = num / 1000 + ((hash(self.who, self.nights as u64, l.key, 0x5be7) % 1000) < (num % 1000) as u64) as i64;
                let w = (l.slow as i64 - d).max(0);
                self.store.set_slow(l.key, w as i16);
                if w < PRUNE_BELOW as i64 && l.fast == 0 { gone.push(l.key); }
            }
        }
        let n = gone.len() as u32;
        gone.sort_unstable();
        for k in gone.into_iter().rev() { self.store.remove_link(k); }
        let st = &self.store;
        let linked = |n: u32| st.links_vec(n).len() > st.base_degree(n) || st.own_sources().iter().any(|&u| st.links_vec(u).iter().skip(st.base_degree(u)).any(|l| l.to == n));
        self.spent.retain(|&n| linked(n));
        n
    }

    /// Stage 5 (`Config::prune_places`): retire places of the mind's own that hold nothing for it.
    /// A place is retired when (1) it was learnt in the mind's life, (2) it hasn't been in sight for
    /// `PRUNE_NIGHTS` nights, (3) no expectation of it reaches `IGNORE_BELOW` (it is no known
    /// landmark's place), (4) its own valence is 0, and (5) every link of the mind's own from or to
    /// it is a distance link or an empty feeling slot (nothing is held there, nothing felt, nothing
    /// told). Its links are removed, its expectations zeroed, and its anchor set to "unlearnt", so
    /// the mind no longer knows it; the node itself (7 B) and its place index stay. Returns
    /// (places retired, links removed).
    pub fn prune_places(&mut self) -> (u32, u32) {
        if self.place_seen.len() < self.place_nodes.len() { self.place_seen.resize(self.place_nodes.len(), self.nights); }
        let mut retire = vec![];
        for pi in 0..self.place_nodes.len() {
            let pn = self.place_nodes[pi];
            if pn < self.young_from || !self.place_learnt(pi) || self.nights < self.place_seen[pi] + PRUNE_NIGHTS { continue; }
            if self.expect[pi].iter().any(|&e| e as i32 >= IGNORE_BELOW) || self.store.val(pn) != 0 { continue; }
            let st = &self.store;
            let idle = |l: &Link| l.ty == lt::NEAR || (l.ty == lt::FEELS && l.slow == 0 && l.fast == 0);
            let out_ok = st.links_vec(pn).iter().skip(st.base_degree(pn)).all(idle);
            if !out_ok { continue; }
            let in_ok = st.own_sources().iter().all(|&u| st.links_vec(u).iter().skip(st.base_degree(u)).filter(|l| l.to == pn).all(idle));
            if in_ok { retire.push(pi); }
        }
        let mut gone = vec![];
        for &pi in &retire {
            let pn = self.place_nodes[pi];
            for u in self.store.own_sources() {
                let bd = self.store.base_degree(u);
                for l in self.store.links_vec(u).into_iter().skip(bd) { if u == pn || l.to == pn { gone.push(l.key); } }
            }
            self.store.set_anchor(pn, Anchor::Place { x: self.unlearnt, y: self.unlearnt });
            self.expect[pi].clear();
        }
        gone.sort_unstable(); gone.dedup();
        let n = gone.len() as u32;
        for k in gone.into_iter().rev() { self.store.remove_link(k); }
        self.pruned.0 += retire.len() as u32; self.pruned.1 += n;
        (retire.len() as u32, n)
    }

    /// Round 2 (9.8): **going dormant.** Each night, a node learnt in the mind's life whose every
    /// connection has faded moves to cold storage (`Dormant`): kept, but out of the running graph.
    /// A connection has faded when its slow weight is at most `FADED_AT` and it has no fast trace;
    /// distance links and empty feeling slots are not connections. Never: a node standing for
    /// someone (`social`), a node the mind has a word for (`named`), the intent held, a node seen or
    /// on the mind on the last tick, or a node with a fast trace. A place must also have been out
    /// of sight for `PRUNE_NIGHTS` nights and hold no expectation of `IGNORE_BELOW` or more (it is
    /// no landmark's place). Returns how many went cold.
    pub fn go_dormant(&mut self) -> u32 {
        let (yf, n) = (self.young_from, self.store.len() as u32);
        if yf >= n { return 0; }
        if self.place_seen.len() < self.place_nodes.len() { self.place_seen.resize(self.place_nodes.len(), self.nights); }
        let mut live = vec![false; (n - yf) as usize];
        let idle = |l: &Link| l.ty == lt::NEAR || (l.ty == lt::FEELS && l.slow == 0 && l.fast == 0);
        for u in self.store.own_sources() {
            let bd = self.store.base_degree(u);
            for l in self.store.links_vec(u).into_iter().skip(bd) {
                let alive = l.fast != 0 || (!idle(&l) && l.slow > FADED_AT);
                if alive { if u >= yf { live[(u - yf) as usize] = true; } if l.to >= yf { live[(l.to - yf) as usize] = true; } }
            }
        }
        let mut cold_now = 0;
        for x in yf..n {
            if live[(x - yf) as usize] || self.cold.iter().any(|d| d.node == x) || self.is_social(x) || self.named.binary_search(&x).is_ok() || self.held.intent == Some(x) || self.stored_nodes.binary_search(&x).is_ok() { continue; }
            if self.last.ws.contains(&x) || self.last.percepts.iter().any(|p| p.node == x) || self.plan.expects.iter().any(|e| e.node == x || e.intent == x) { continue; }
            if let Some(pi) = self.place_nodes.iter().position(|&p| p == x) {
                if !self.place_learnt(pi) || self.nights < self.place_seen[pi] + PRUNE_NIGHTS || self.expect[pi].iter().any(|&e| e as i32 >= IGNORE_BELOW) { continue; }
            }
            self.freeze(x);
            cold_now += 1;
        }
        cold_now
    }
    /// Round 2 (9.8): what a place learnt in the mind's life is expected to hold fades, on nights
    /// after a day it was not in sight, at the rate its told facts fade (`own_fade` for `AT`). An
    /// expectation is a connection like a link; round 1 never faded them away from the place, so a
    /// told water place stayed "a landmark's place" for ever.
    pub fn fade_expectations(&mut self) {
        let r = self.cfg.own_fade[lt::AT as usize] as i32;
        if r == 0 { return; }
        if self.place_seen.len() < self.place_nodes.len() { self.place_seen.resize(self.place_nodes.len(), self.nights); }
        for pi in 0..self.place_nodes.len() {
            if self.place_nodes[pi] < self.young_from || self.place_seen[pi] >= self.nights { continue; }
            self.expect[pi].map(|_, e| if e > 0 { e - ((e as i32 * r + 999) / 1000) as i16 } else { e });
        }
    }
    /// Move one node to cold storage (see `go_dormant`).
    fn freeze(&mut self, x: u32) {
        let mut keys = vec![];
        let (mut out, mut inl) = (vec![], vec![]);
        let bd = self.store.base_degree(x);
        for l in self.store.links_vec(x).into_iter().skip(bd) { out.push((l.to, l.ty, l.slow, l.lval)); keys.push(l.key); }
        for u in self.store.own_sources() {
            if u == x { continue; }
            let bd = self.store.base_degree(u);
            for l in self.store.links_vec(u).into_iter().skip(bd) { if l.to == x { inl.push((u, l.ty, l.slow, l.lval)); keys.push(l.key); } }
        }
        keys.sort_unstable(); keys.dedup();
        for k in keys.into_iter().rev() { self.store.remove_link(k); }
        let anchor = self.store.anchor(x);
        let place = self.place_nodes.iter().position(|&p| p == x);
        let mut expect = Row::default();
        match place {
            Some(pi) => { expect = std::mem::replace(&mut self.expect[pi], Row::zeros(self.kinds.len() * 2)); self.store.set_anchor(x, Anchor::Place { x: self.unlearnt, y: self.unlearnt }); }
            None => self.store.remove_anchor(x),
        }
        let entity = self.entity_nodes.iter().position(|e| e.1 == x).map(|k| { let id = self.entity_nodes.remove(k).0; (id, self.entity_kinds.remove(k)) });
        let val = self.store.val(x) as i16;
        self.store.set_val(x, 0);
        self.spent.retain(|&s| s != x);
        let d = Dormant::new(x, anchor, place.map(|p| p as u32), self.nights, &Cold { val, expect, entity, out, inl });
        let at = self.cold.partition_point(|c| c.node < x);
        self.cold.insert(at, d);
        self.dormancy.0 += 1;
    }
    /// Is this node in cold storage?
    pub fn is_cold(&self, x: u32) -> bool { !self.cold.is_empty() && self.cold.binary_search_by_key(&x, |d| d.node).is_ok() }
    /// Round 2 (9.8): bring a dormant node back, with everything that was attached to it (a
    /// dormant node it was linked to comes back too). Its links return at the weights they had
    /// faded to, so a cue that strengthens them relearns from there (savings). Returns whether it
    /// was dormant.
    pub fn revive(&mut self, x: u32) -> bool {
        let Ok(i) = self.cold.binary_search_by_key(&x, |d| d.node) else { return false };
        let dd = self.cold.remove(i);
        let d = dd.thaw();
        self.dormancy.1 += 1;
        self.store.set_val(x, d.val);
        match (dd.place, dd.anchor) {
            (Some(pi), Some(a)) => { self.store.set_anchor(x, a); self.expect[pi as usize] = d.expect.clone(); self.place_seen.resize(self.place_nodes.len().max(self.place_seen.len()), self.nights); self.place_seen[pi as usize] = self.nights; }
            (None, Some(a)) => self.store.set_anchor(x, a),
            _ => {}
        }
        // (Stage 3 of round 2: unless another node came to stand for that thing while this one
        // was cold; then it comes back as a memory, not as a second record of the same thing.)
        if let Some((id, k)) = d.entity { if !self.entity_nodes.iter().any(|e| e.0 == id) { self.entity_nodes.push((id, x)); self.entity_kinds.push(k); } }
        for &(o, ..) in d.out.iter().chain(d.inl.iter()) { if self.is_cold(o) { self.revive(o); } }
        for &(to, ty, w, lv) in &d.out { self.store.add_link(x, to, ty, w as i32, lv as i32); }
        for &(src, ty, w, lv) in &d.inl { self.store.add_link(src, x, ty, w as i32, lv as i32); }
        true
    }
    /// A dormant place within the place radius of a cell, revived: its place index.
    pub fn revive_place_at(&mut self, x: i32, y: i32) -> Option<usize> {
        if self.cold.is_empty() { return None; }
        let r2 = self.geo.place_radius * self.geo.place_radius;
        let n = self.cold.iter().filter(|d| d.place.is_some()).filter_map(|d| d.anchor.map(|a| { let (ax, ay) = a.xy(); (d2(x, y, ax, ay), d.node) })).filter(|&(dd, _)| dd <= r2).min()?.1;
        self.revive(n);
        self.place_nodes.iter().position(|&p| p == n)
    }

    /// Nightly forgetting of the links the mind learnt in its life (see `Config::own_fade`).
    /// Returns (links faded, links removed).
    pub fn fade_own(&mut self) -> (u32, u32) {
        if self.cfg.own_fade.iter().all(|&f| f == 0) { return (0, 0); }
        let (mut faded, mut gone) = (0, vec![]);
        for u in self.store.own_sources() {
            // (Habits stage D, 12.20) a stored habit's links out keep their strength.
            if !self.stored_nodes.is_empty() && self.stored_nodes.binary_search(&u).is_ok() { continue; }
            let bd = self.store.base_degree(u);
            for l in self.store.links_vec(u).into_iter().skip(bd) {
                // (Round 2: a source or told link is never founding knowledge, even between two
                // founded nodes. Round 1 exempted those, so gossip's source links never faded.)
                if u < self.young_from && l.to < self.young_from && !(l.ty == lt::SOURCE || l.ty == lt::TOLD) { continue; }
                let r = self.cfg.own_fade[l.ty as usize] as i64;
                if r == 0 || l.slow <= 0 { if l.slow < PRUNE_BELOW && l.fast == 0 && r > 0 { gone.push(l.key); } continue; }
                let num = l.slow as i64 * r;
                let d = num / 1000 + ((hash(self.who, self.nights as u64, l.key, 0xfade) % 1000) < (num % 1000) as u64) as i64;
                let w = (l.slow as i64 - d).max(0);
                self.store.set_slow(l.key, w as i16);
                faded += 1;
                if w < PRUNE_BELOW as i64 && l.fast == 0 { gone.push(l.key); }
            }
        }
        let n = gone.len() as u32;
        gone.sort_unstable();
        for k in gone.into_iter().rev() { self.store.remove_link(k); }
        (faded, n)
    }

    /// Long-sims note 16 (seeded beliefs, 12.46): a night's forgetting of the named links (source,
    /// target, type) by `fade_own`'s own rule (its rate for the link's type, the same rounding, and
    /// removal below `PRUNE_BELOW` with no fast trace), for links `fade_own` passes over as founding
    /// knowledge: a seeded belief is learnt structure, so it fades with disuse like any learnt link.
    /// A link not there (never seeded, or already let go) is skipped. Returns (faded, removed).
    pub fn fade_links(&mut self, links: &[(u32, u32, u8)]) -> (u32, u32) {
        let (mut faded, mut gone) = (0, vec![]);
        for &(u, v, ty) in links {
            let Some(k) = self.store.find(u, v, ty) else { continue };
            if crate::graph::link_pos(k) < self.store.base_degree(u) { continue; }
            let l = self.store.link(k);
            let r = self.cfg.own_fade[ty as usize] as i64;
            if r == 0 { continue; }
            if l.slow <= 0 { if l.slow < PRUNE_BELOW && l.fast == 0 { gone.push(k); } continue; }
            let num = l.slow as i64 * r;
            let d = num / 1000 + ((hash(self.who, self.nights as u64, l.key, 0xfade) % 1000) < (num % 1000) as u64) as i64;
            let w = (l.slow as i64 - d).max(0);
            self.store.set_slow(l.key, w as i16);
            faded += 1;
            if w < PRUNE_BELOW as i64 && l.fast == 0 { gone.push(l.key); }
        }
        let n = gone.len() as u32;
        gone.sort_unstable();
        for k in gone.into_iter().rev() { self.store.remove_link(k); }
        (faded, n)
    }

    pub fn fast_total(&self) -> i64 { self.store.fast_total() }
    pub fn link_of(&self, u: u32, v: u32, ty: u8) -> Option<LinkKey> { self.store.find(u, v, ty) }
    /// (slow, fast) of the strongest link u → v of any type.
    pub fn weight(&self, u: u32, v: u32) -> (i32, i32) {
        self.store.links_vec(u).iter().filter(|l| l.to == v).map(|l| (l.slow as i32, l.fast as i32)).max().unwrap_or((0, 0))
    }
    /// Think from a cue on a copy of the mind's activation, without changing the mind: what
    /// comes to mind (the workspace) and how strongly each node is active after `thinks` thinks.
    pub fn imagine(&self, cue: &[(u32, i32)], mods: &Mods, thinks: usize) -> (Vec<u32>, Vec<i32>, u32) {
        let mut a = Activation::new(self.store.len());
        let mut ws = vec![];
        let mut visits = 0;
        // (Review E, M1) imagining (a question, the water question, the way home) is thought through:
        // acting on a glance (12.21) is for choices.
        let p = Params { skip_margin: 0, ..self.params };
        for _ in 0..thinks { ws = if self.cfg.think_v2 { crate::think2::think(&self.store, &mut a, mods, cue, &p, None) } else { think::think(&self.store, &mut a, mods, cue, &p, None) }; visits += a.visits; }
        (ws, a.act, visits)
    }
}

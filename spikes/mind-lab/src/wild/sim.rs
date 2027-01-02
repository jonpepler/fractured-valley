//! A stand-in run: the world, its people's minds behind the interface, the measures, the state
//! hash. Building it reads world truth once, to found each mind (what it knows at birth, as every
//! earlier stage's founding did); after that, minds only ever get feeds.
//!
//! **A run's mode** is parts joined by "+":
//! - the mind (as `village::year::YearSetup::apply_mode`): e.g. `once+sight+rh0+cons+free+grow`,
//!   and stage E's `clear`, `distance`, `clock`, `seeds`, `mimic`;
//! - the schedule: `events` (multi-rate, event-driven), `arousal` (note 03, 12.38: a background
//!   rate that follows arousal, with interrupts); the default is today's coarse tick;
//! - `chores` (the hand-written fire-and-wood layer);
//! - the world: `small` (a 300 × 240-patch map), `v<N>` (at most N villages), `p<N>` (N people in
//!   every village), `w<N>` (N wanderers), `nofire`, `nopred`, `nosnap`;
//! - long-sims note 03: `desperate` (12.37, `mind::Config::desperate`); world corrections
//!   `lakes` (drink along lake shores, walk round lakes), `fire2` (wildfire fitted to field
//!   rules), `food2` (gathering at published return rates), `wells`/`fetch`/`wellfetch`; seeded
//!   know-how `knowwater`, `knowfood`, `jobs`, `seednight` (or `know` for all four; see `Know`); the bridge's `touch` (piloting by
//!   arriving at a known place).
//! - long-sims note 16 (12.46): `fear` and its null `fearnull` (cue-keyed fear,
//!   `bridge::fear_learn`), and the seeded beliefs `bfire` and `bfasting` (`belief_villages`,
//!   `bridge::belief_links`).
//! - long-sims note 17 (12.47): `fast2`, belief-fast2 (disgust and guilt, `mind::Fast`, a new mind
//!   mechanism; the fasting season percept `fast_season`; `bridge::fast2_links`), and `fastfrom<N>`
//!   (the season's first day of the year, for tests).
//! - long-sims note 18 (12.48): `fast3`, belief-fast3 (`mind::Fast::v3`: the fasting time a node in
//!   the mind, the belief's feeling learnt, lost through others; `bridge::fast3_before` and the
//!   rest), and `fastmix` (one village of belief-fast's other half seeded in about half its
//!   founders, `fast3_villages`).
//! - long-sims note 19 (12.48, fix A): `fast4`, belief-fast3 with a belief link held on any day
//!   both its ideas are on the mind (`mind::Fast::v4`).
//! - the walking fix (`WALK2`, arm T3-base2): `want2` (`mind::Config::search_wanted`) and
//!   `hunters4` (`bridge::BridgeCfg::hunters4`); `seen2` (`mind::Config::absence_by_sight`) and
//!   `search2` (`mind::Config::search_near`) are in T3-base3 only (with `forage1`).
//! - decision 22.11 (`FORAGE1`, arm T3-base3): `forage1` (`wild::forage`, a hungry mind goes where
//!   it expects food: remembered, told or seen, or guessed), with the limits `huntcap` and
//!   `woodnear` (`bridge::BridgeCfg`).
//! - its follow-ups (`FOLLOW1`, arm T3-base4): `wander2`, `nuttell`, `herdtell` and `teach`
//!   (`bridge::BridgeCfg`, `wild::teach`), and `found2` (`founding_walk`).
//! - the wood rule (arm T3-base5): `wood2` (`bridge::BridgeCfg`).
//! - place words by showing (arm T3-base6, T3-base4 + `words2`): `words2` (`bridge::BridgeCfg`,
//!   `wild::words`; newborns' words in `found`).
//! - their fixes (arm T3-base7, T3-base6 + `store6` + `words3`): `store6` (tenders join the autumn
//!   store only when the hearth needs nothing) and `words3` (place words corrected over showings,
//!   water matched by its extent; implies `words2`), both `bridge::BridgeCfg`.
//! - the store recruits (arm T3-base8, T3-base7 + `store7`): `store7` (the store's shortfall is
//!   taken up by any adult whose own job's stock is at its goal, ahead of that job's practice),
//!   `bridge::BridgeCfg`.
//! - made places stay known when empty (arm T3-base9, T3-base8 + `made1`): `made1` (a store seen
//!   holding water is remembered as a store, so a drained store stays in its carriers' maps),
//!   `bridge::BridgeCfg`.
//! - the vital-rate fixes (`VITAL1`, arm T3-base10, T3-base9 + the four): `handover` (children
//!   fed less and less from 8 to 14, no cliff at 12), `senesce` (old age a fitted Gompertz hazard),
//!   `fecund` (a fitted fertility curve by age, times energy status) and `unshield` (care without
//!   rule-made immunity), `world::Switches`.
//! - the thirst fix (`HARM1`, arm T3-base11, T3-base10 + it): `harm1` (the felt needs go on past
//!   their old cap as a lethal limit nears, on one scale of time left at rest, and the readers that
//!   weigh needs read it), `world::Switches`, `bridge::BridgeCfg` and `mind::Config`.
//! - the pull past the cap (`HARM2`, arm T3-base12, T3-base11 + it): `harm2` (only with `harm1`: a
//!   need past the cap never stands still; a place seen empty stops counting, the nearest believed
//!   source in the walking time left, else a search), the same three.
//! - the search held (`HARM3`, arm T3-base13, T3-base12 + it): `harm3` (only with `harm1` and
//!   `harm2`: a search past the cap, once begun, holds against the mind's ordinary walks; a drink
//!   or meal in reach and a flight, strike or brace interrupt it), `world::Switches` (hashed only)
//!   and `bridge::BridgeCfg`.
//! - the walking fixes (`FORAGE2`, `WOOD3`; arms T3-base13n, T3-base13w, T3-base13nw): `forage2`
//!   (only with `forage1`: the forage layer weighs a place by its expected net return per second
//!   of the trip there and home, Charnov's rate) and `wood3` (with `hearth2`: wood brought home by
//!   anyone passing it, and a tender's dedicated run only when the stack is low and nobody brought
//!   any), both `bridge::BridgeCfg`.
//! - the child's larder and the wanderers' day stages (`LARDER8`, `STAGE2`; arms T3-base13c,
//!   T3-base13s, T3-base13cs): `larder8` (with `winter`, `store2` and `range9`: a child fed at its
//!   larder from the store kept for winter learns, from that meal, that the store is food for it)
//!   and `stage2` (with `wander2`: a wanderer walks a leg of its round in day stages of
//!   `bridge::STAGE_S`, stopping where it is between them), both `bridge::BridgeCfg`.

use super::bridge::{self, BridgeCfg, Mental, Round, Sched, Villager, CELL, GRID, ORIGIN};
use super::feed;
use super::forage;
use super::fixed::{dist, roll};
use super::units::{dist_m, Metres};
use super::sense::{Act, Do, Feed, Handle, Outcome, Stuff};
use super::world::{self, What, World, DAY_S, HEARTH_M, SHELTER_M, TICK};
use crate::graph::{lt, tag, Anchor};
use crate::hunt::hunter;
use crate::mind::{key, Temperament};
use crate::people::person::{Person, Traits};
use crate::people::species::{Founding, CALL_HABIT};
use crate::people::stage5::{S5Config, Stage5};
use crate::people::world::{self as pw, Bush, Kind, Thing, VillageState, World as Scene, CAMP, DEER_ID, OAK, ROCK, SPRING, STREAM};
use crate::rng::{hash, StateHasher};
use crate::store::Store;
use crate::think::Form;
use crate::village::life::Life;
use crate::village::runs::{feelings, unseen, BUSH0};
use crate::village::year::{bushes_for, village_seed, YearSetup};
use std::hash::{Hash, Hasher};

/// A run: its mode, seed and length in days.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Spec { pub mode: String, pub seed: u64, pub days: u32 }
impl Spec { pub fn new(mode: &str, seed: u64, days: u32) -> Spec { Spec { mode: mode.into(), seed, days } } }

/// What a mode asks for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Setup { pub cfg: S5Config, pub sight: bool, pub model: bool, pub bridge: BridgeCfg, pub map: (i32, i32), pub vcap: usize, pub per: Option<usize>, pub wanderers: Option<usize>, pub sw: world::Switches,
    /// Lead notes ghm0, 92fv (`nudge<K>x<M>`, 0x016c): a meaningless nudge, to measure how far a
    /// seed drifts by itself: body K starts M metres east of where it would. None: off.
    pub nudge: Option<(usize, i32)>,
    /// 12.37: a desperate need takes any source (`mind::Config::desperate`), mode part `desperate`.
    pub desperate: bool,
    /// R4 S2 (`nostudy`): keep no habit-study counters (measures only).
    pub nostudy: bool,
    /// Note 04 (12.41): the floor yields to tiredness (`mind::Config::desperate_rest`, part
    /// `rest`); a source found empty stays empty until seen full (`empty_memory`, part `empty`).
    pub rest: bool, pub empty: bool,
    /// Note 05 (12.42): judge a source only when it can be seen (`mind::Config::judge_by_sight`,
    /// part `judge`); darkness isn't evidence (`dark_no_evidence`, part `dark`); sleep wins when
    /// exhausted (`exhausted_sleeps`, part `rest2`); wood fed counted apart from meat and water put
    /// into stores (part `fedsplit`, a measure).
    pub judge: bool, pub dark: bool, pub rest2: bool, pub fedsplit: bool,
    /// Note 06 (12.43): sleep yields to a need close to killing (`mind::Config::lethal_wakes`, with
    /// the world's `lethal` sense and the bridge's waking; part `rest3`); person slots in all
    /// (part `cap<N>`, with `births`: the founders plus unborn slots up to N; 0 for none).
    pub rest3: bool, pub cap: usize,
    /// Note 03, seeded know-how (12.36), as ordinary beliefs that can drift and be lost:
    pub know: Know,
    /// Note 16 (12.29, 12.46): seeded beliefs in half the villages (`belief_villages`), as links
    /// of the founders' minds that strengthen with use, fade with disuse and pass to children
    /// (`bridge::belief_links`): belief-fire (part `bfire`) and belief-fast (part `bfasting`; the
    /// name `bfast` is note 06's births by a daily chance of 1 in 2).
    pub bfire: bool, pub bfasting: bool,
    /// Note 17 (12.47): belief-fast2 (part `fast2`) seeded in belief-fast's half of the villages,
    /// with disgust and guilt (`mind::Fast`, a new mind mechanism) felt in the fasting season, which
    /// starts on day `fast_from` of the year (part `fastfrom<N>`; `FAST_FROM` otherwise).
    pub fast2: bool, pub fast_from: u16,
    /// Note 18 (12.48): belief-fast3 (part `fast3`), seeded as belief-fast2 is; with `fastmix`, one
    /// more village (`fast3_villages`) is mixed: about half its founders hold it.
    pub fast3: bool, pub mix: bool,
    /// Note 19 (12.48, fix A): `fast4`, belief-fast3 (`fast3` on too) with a belief link held on
    /// any day both its ideas are on the mind (`bridge::BridgeCfg::fast4`).
    pub fast4: bool,
    /// The walking fix (`research/mind-lab/walking-fix.md` in the private store), mind parts: not
    /// seeing isn't missing (`seen2`, `mind::Config::absence_by_sight`), a nearer search that gives
    /// up sooner (`search2`, `mind::Config::search_near`), I look for what I want (`want2`,
    /// `mind::Config::search_wanted`); with the bridge's `hunters4`.
    pub seen2: bool, pub search2: bool, pub want2: bool,
    /// A follow-up to decision 22.11 (`found2`): founders know only what they were shown on a
    /// founding walk with their village (`founding_walk`): its places, and what they saw on a walk
    /// to each neighbouring village, in place of places drawn at random near those villages.
    pub found2: bool,
    /// WO29 (`maphold`, `mind::Config::map_hold`): map corrections hold a place on a landmark of
    /// its kind, else move it to the nearest.
    pub maphold: bool,
    /// WO29 (`walkonce`, `mind::Config::walk_once`; `approachown`, `mind::Config::approach_own`).
    pub walkonce: bool, pub approachown: bool,
    /// `walkcell` (`bridge::BridgeCfg::walkcell`): Sim tag `0xed` (only when on; no state).
    pub walkcell: bool,
    /// WO26 (`pcap<N>`, `mind::Config::place_cap` with `place_cap_hard`): each villager's mind
    /// holds at most N places of its own, awake or dormant, the one worth least forgotten to learn
    /// another (`Mind::make_room_hard`). 0 (no part): no cap.
    pub pcap: u16,
    /// Foraging from hunger (store `research/mind-lab/hunger-foraging-design.md`), part 1
    /// (`emptyfade`, `mind::Config::empty_fade`): a found-empty note is a doubt that fades, its
    /// half-life learnt from the mind's own sightings. Sim tag `0xd5` (only when on; its state is
    /// in the minds, saved with it).
    pub emptyfade: bool,
    /// Part 2 (`harmwalk`, `mind::Config::harm_walk`): the thirst deadlock. A need past its old cap
    /// isn't dropped by tiredness, and a mind that can do nothing sleeps. Sim tag `0xda` (only
    /// when on; no state).
    pub harmwalk: bool,
    /// `seenwater` (`mind::Config::seen_water`): water seen inside a known place is remembered as
    /// a thing of its own. Hashed under `0x0147` when on.
    pub seenwater: bool,
    /// `seenfood` (`mind::Config::seen_food`): the same for food. Hashed under `0x0149` when on.
    pub seenfood: bool,
    /// `placefelt` (`mind::Config::place_felt`): the place underfoot is context by what it eases
    /// now, not flat (lead note ryx8). Hashed under `0x015b` when on.
    pub placefelt: bool,
    /// `wanthere` (`mind::Config::want_here`, villagers only): a place learns what a need wants
    /// only while a thing answering it is in sight there (lead note 5kjr). Hashed under `0x015e`.
    pub wanthere: bool,
    /// `feltthings` (`mind::Config::felt_things`, villagers only, lead note hw3h): a thing in sight
    /// that a need felt now has learnt by relief to ease is an option, as food in sight is; and a
    /// thing that was there through a stay that didn't ease the need loses that link. Every need but
    /// pain (whose links are to what harms). Hashed `0x0163`; its state is each villager's `ext24`.
    pub feltthings: bool,
    /// `resthere` (`mind::Config::rest_here`, for villagers, not wanderers): rest where I stand is
    /// weighed against every place once tired. Hashed by the minds' Config (`0xb0`) when on.
    pub resthere: bool,
    /// `where<K>` (`mind::Config::where_k`, lead note yx8z): each villager's choice weighs the K most
    /// active places of a think besides the workspace's. 0: off.
    pub where_k: u8,
    /// `nightlinks` (lead note 6b8q, B): `seednight`'s links (the evening and the night call up
    /// rest and the camp), with the night rule left on. Changes only the founders' minds.
    pub nightlinks: bool,
    /// Founders' knowledge (`foundwater`, foraging design step 0b): a founder's water, seen on the
    /// way in, is remembered in its own cell (the 290 m cell's width the only error), not up to
    /// `pacing` (2) cells off on each axis, as stage 5's scattered landmarks are. People choose a camp
    /// by water they have seen (store `foraging-design-2026-12-26.md` §1, 0b). Off: as before, the
    /// hard case kept for tests.
    pub foundwater: bool,
    /// `emptyfade`'s seeded half-lives (`EF_SEED`, [U]) both doubled (`efx2`, Sim tag `0xdd`) or
    /// both halved (`efhalf`, Sim tag `0xe2`): the seed-sensitivity arms. Each only with
    /// `emptyfade`, and each only when on, so `emptyfade`'s own pins stand. (Its learning, a
    /// running mean over 8 [U], is the same in every arm.)
    pub efx2: bool, pub efhalf: bool,
    /// The thirst trace (store `research/mind-lab/thirst-d5-trace.md`; `sightempty`,
    /// `mind::Config::sight_empty`): empty is judged by what the body can see from where it stands
    /// (a look in the dark counts for little, one that covers nothing notes nothing), and with
    /// `emptyfade` doubt lowers a place, never the need. Turns on the minds' `seeing`. Sim tag
    /// `0xef` (only when on; its state, each note's weight, is in the minds, saved with it).
    pub sightempty: bool }
/// `emptyfade`'s seeded half-lives of a found-empty note, [U]: water 3 days, food 7 days (berries
/// come back in weeks; forage1's `RECHECK_DAYS` was 5), in mind ticks (a cell's felt time, 240 s:
/// 360 a day). The mind learns its own from what it sees (a running mean over 8, [U]).
pub const EF_SEED: (u32, u32) = (3 * 360, 7 * 360);
impl Setup {
    /// `emptyfade`'s seeded half-lives for this mode (`EF_SEED`, scaled by `efx2` or `efhalf`).
    pub fn ef_seed(&self) -> Option<(u32, u32)> {
        if !self.emptyfade { return None; }
        let (w, f) = EF_SEED;
        Some(if self.efx2 { (w * 2, f * 2) } else if self.efhalf { (w / 2, f / 2) } else { (w, f) })
    }
}
/// Seeded know-how (12.36), each a mode part. **Mind content** (beliefs at founding):
/// - `knowwater`: everyone knows the village's water, and its well or store (with `wells`);
/// - `knowfood`: everyone knows all the village's food places (25 nearest plant patches);
/// - `jobs`: a job each (hunter, wood-gatherer, fire-tender, water-carrier): hunters know where
///   the home herd winters (mind content); the others' jobs gate the hand-written rules below;
/// - `seednight`: "after dark is for rest at home" as links from the evening and night to rest
///   and to the camp, instead of the night rule (adaptation 15).
/// `know` is all four. **World rules that stay hand-written** (12.39): chores (18; with `jobs`,
/// only wood-gatherers and fire-tenders do them), the carrying practice (with `wells` 2 or 3,
/// water-carriers fill a skin at water and pour it into the hut's store), the flee reflex (17),
/// wanderers' travel (19).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Know { pub water: bool, pub food: bool, pub jobs: bool, pub night: bool }
impl Setup {
    /// Does this mode use note 04's added state (saved in checkpoints only then)?
    /// Does this mode use note 06's added state (births, winter; saved only then)?
    pub fn uses6(&self) -> bool { self.sw.births || self.sw.winter }
    /// Does this mode use note 07's added state (measures, the storers' and tenders' memory)?
    pub fn uses7(&self) -> bool { self.sw.wstats || self.bridge.store2 || self.bridge.hearth2 || self.sw.lakes2 }
    /// Does this mode use note 08's added state (the store's shared knowledge; saved only then)?
    pub fn uses8(&self) -> bool { self.sw.store3 }
    /// Does this mode use note 09's added state (refused walks, children kept close, fetching;
    /// saved and hashed only then)?
    pub fn uses9(&self) -> bool { self.sw.lakes3 || self.sw.range || self.sw.range2 || self.sw.range3 || self.sw.orphans || self.bridge.refused || self.bridge.onway }
    /// Does this mode use note 11's added state (turned walks, the shore, desperate floors' sources,
    /// older children; saved and hashed only then)?
    pub fn uses11(&self) -> bool { self.sw.range6 || self.sw.shore4 || self.sw.range7 || self.bridge.floor3 || self.sw.range8 || self.sw.heal2 }
    /// WO23 (`aggr`, `aggrnull`, `aggrnorm0`): contest state in minds and counts in the run and world.
    pub fn uses_aggr(&self) -> bool { self.bridge.aggr != 0 }
    /// Does this mode use note 12's added state (children brought to food, larder notes cleared;
    /// saved and hashed only then)?
    pub fn uses12(&self) -> bool { self.sw.range9 || self.sw.open4 }
    /// Does this mode use note 14's added state (the hunger-exposure measure; saved and hashed only
    /// then)?
    pub fn uses13(&self) -> bool { self.sw.hstats }
    /// Does this mode use note 16's added state (cue-keyed fear, the evening-at-the-hut measure;
    /// saved and hashed only then)?
    pub fn uses16(&self) -> bool { self.bridge.fear > 0 || self.bfire || self.bfasting }
    /// Does this mode use note 17's added state (disgust and guilt, eating by season and part of
    /// the day; saved and hashed only then)?
    pub fn uses17(&self) -> bool { self.fast2 || self.fast3 }
    /// Does this mode use note 18's added state (belief-fast3; saved and hashed only then)?
    pub fn uses18(&self) -> bool { self.fast3 }
    /// Does this mode use decision 22.11's added state (`forage1`; saved and hashed only then)?
    pub fn uses_forage(&self) -> bool { self.bridge.forage1 }
    /// Does this mode use the follow-ups' added state (`nuttell`, `herdtell`, `teach`; saved and
    /// hashed only then)? (`words2` uses it too: a mother's children, `MentalExt11::kids`.)
    pub fn uses_teach(&self) -> bool { self.bridge.nuttell || self.bridge.herdtell || self.bridge.teach || self.bridge.words2 }
    pub fn uses4(&self) -> bool { self.rest || self.empty || self.sw.hunt2 || self.sw.fire3 || self.sw.larder2 || self.sw.hunters || self.bridge.arousal2 || self.bridge.flee2 || self.bridge.night2 }
    pub fn of(mode: &str) -> Setup {
        let mut y = YearSetup::new(0, 1);
        y.apply_mode(mode);
        let mut s = Setup { cfg: y.cfg, sight: y.sight, model: y.model, bridge: BridgeCfg::default(), map: world::MAP, vcap: 10, per: None, wanderers: None, sw: world::Switches::default(), desperate: false, nostudy: false, rest: false, empty: false, judge: false, dark: false, rest2: false, fedsplit: false, rest3: false, cap: 0, know: Know::default(), bfire: false, bfasting: false, fast2: false, fast_from: FAST_FROM, fast3: false, mix: false, fast4: false, seen2: false, search2: false, want2: false, found2: false, maphold: false, walkonce: false, approachown: false, walkcell: false, pcap: 0, emptyfade: false, harmwalk: false, seenwater: false, seenfood: false, placefelt: false, wanthere: false, feltthings: false, resthere: false, where_k: 0, nightlinks: false, efx2: false, efhalf: false, sightempty: false, foundwater: false, nudge: None };
        // (Lead note 85v4: `herewalk` is a fault fix, on in every mode; `noherewalk` turns it off.)
        s.bridge.here_walk = true;
        // (Lead note uxhv: `plants4` is a fault fix, on in every mode; `noplants4` turns it off.)
        s.sw.plants4 = true;
        for part in mode.split('+') {
            let num = |p: &str| p[1..].parse::<usize>().ok();
            match part {
                "events" => s.bridge.sched = Sched::Events,
                "arousal" => s.bridge.sched = Sched::Arousal,
                "chores" => s.bridge.chores = true,
                "nonight" => s.bridge.no_night = true,
                "nohut" => s.bridge.no_hut = true,
                // (Lead notes wio5, ryx8, 6s7s: a hearth warms as a fire does; no rule walks sleepers to
                // the hut. The three guesses halved and doubled, for the verdict's sensitivity.)
                "touchfelt" => s.sw.touch = true,
                "fuelwet" => s.sw.fuelwet = true,
                "woodland" => s.sw.wood3 = true,
                "fvweather" => s.sw.fvweather = true,
                "riverside" => s.sw.riverside = true,
                "plants4" => s.sw.plants4 = true,
                "noplants4" => s.sw.plants4 = false,
                "warm2" => { s.sw.warm2 = true; s.bridge.no_hut = true; }
                "warmhut20" => s.sw.warm_hut = 20,
                "warmhut80" => s.sw.warm_hut = 80,
                "warmhud75" => s.sw.warm_huddle = 75,
                "warmhud300" => s.sw.warm_huddle = 300,
                "warmside2" => s.sw.warm_side = 2000,
                "warmside8" => s.sw.warm_side = 8000,
                "small" => s.map = (300, 240),
                "nofire" => s.sw.fire = false,
                "nopred" => s.sw.predators = false,
                "nosnap" => s.sw.snaps = false,
                "desperate" => s.desperate = true,
                "rest" => s.rest = true,
                "empty" => s.empty = true,
                "hunt2" => s.sw.hunt2 = true,
                "fire3" => s.sw.fire3 = true,
                "larder2" => s.sw.larder2 = true,
                "arousal2" => { s.bridge.sched = Sched::Arousal; s.bridge.arousal2 = true; }
                "flee2" => s.bridge.flee2 = true,
                "night2" => s.bridge.night2 = true,
                "hunters" => { s.sw.hunters = true; s.bridge.hunters = true; }
                "hunters2" => s.bridge.hunters2 = true,
                "judge" => s.judge = true,
                "dark" => s.dark = true,
                "rest2" => s.rest2 = true,
                "fedsplit" => s.fedsplit = true,
                // (R4 S2: keep no habit-study counters; nothing a mind does changes.)
                "nostudy" => s.nostudy = true,
                "births" => s.sw.births = true,
                "bfast" => s.sw.bfast = true,
                "winter" => { s.sw.winter = true; s.bridge.winter = true; }
                "rest3" => { s.rest3 = true; s.sw.lethal = true; s.bridge.lethal = true; }
                "wind2" => s.sw.wind2 = true,
                "snow" => s.sw.snow = true,
                "soak2" => { s.sw.soak2 = true; s.bridge.soak2 = true; }
                "hearth2" => { s.sw.hearth2 = true; s.bridge.hearth2 = true; }
                "store2" => { s.sw.store2 = true; s.bridge.store2 = true; }
                "wake2" => { s.sw.lethal2 = true; s.bridge.wake2 = true; }
                "kin2" => s.sw.kin2 = true,
                "wstats" => s.sw.wstats = true,
                "lakes2" => s.sw.lakes2 = true,
                "digest" => s.sw.digest = true,
                "ages" => s.sw.ages = true,
                "store3" => { s.sw.store3 = true; s.bridge.store3 = true; }
                "hunters3" => { s.sw.hunters3 = true; s.bridge.hunters3 = true; }
                "lakes3" => s.sw.lakes3 = true,
                "refused" => s.bridge.refused = true,
                "onway" => s.bridge.onway = true,
                "pace2" => s.sw.pace2 = true,
                "range" => s.sw.range = true,
                "range2" => s.sw.range2 = true,
                "range3" => s.sw.range3 = true,
                "shore3" => s.sw.shore3 = true,
                "range4" => s.sw.range4 = true,
                "floor2" => s.sw.floor2 = true,
                "range5" => s.sw.range5 = true,
                "range6" => s.sw.range6 = true,
                "shore4" => s.sw.shore4 = true,
                "range7" => s.sw.range7 = true,
                "range8" => s.sw.range8 = true,
                "heal2" => s.sw.heal2 = true,
                "store4" => { s.sw.store4 = true; s.bridge.store4 = true; }
                "range9" => s.sw.range9 = true,
                "open4" => s.sw.open4 = true,
                "store5" => { s.sw.store5 = true; s.bridge.store5 = true; }
                "yield5" => { s.sw.yield5 = true; s.bridge.yield5 = true; }
                "range10" => s.sw.range10 = true,
                "sight5" => s.sw.sight5 = true,
                "floor5" => { s.sw.floor5 = true; s.bridge.floor5 = true; }
                "hstats" => s.sw.hstats = true,
                "carry2" => { s.sw.carry2 = true; s.bridge.carry2 = true; }
                "shore5" => { s.sw.shore5 = true; s.bridge.shore5 = true; }
                "blocked2" => s.sw.blocked2 = true,
                "floor4" => { s.sw.floor4 = true; s.bridge.floor4 = true; }
                "floor3" => s.bridge.floor3 = true,
                "orphans" => s.sw.orphans = true,
                "fear" => s.bridge.fear = bridge::FEAR_CUE,
                "fearnull" => s.bridge.fear = bridge::FEAR_NULL,
                "bfire" => { s.bfire = true; s.bridge.bfire = true; }
                "bfasting" => { s.bfasting = true; s.bridge.bfasting = true; }
                "fast2" => { s.fast2 = true; s.bridge.fast2 = true; }
                "fast3" => { s.fast3 = true; s.bridge.fast3 = true; }
                "fast4" => { s.fast3 = true; s.bridge.fast3 = true; s.fast4 = true; s.bridge.fast4 = true; }
                "fastmix" => s.mix = true,
                "seen2" => s.seen2 = true,
                "maphold" => s.maphold = true,
                "walkonce" => s.walkonce = true,
                "approachown" => s.approachown = true,
                "walkcell" => { s.walkcell = true; s.bridge.walkcell = true; }
                "search2" => s.search2 = true,
                "want2" => s.want2 = true,
                "hunters4" => s.bridge.hunters4 = true,
                "forage1" => s.bridge.forage1 = true,
                "huntcap" => s.bridge.huntcap = true,
                "woodnear" => s.bridge.woodnear = true,
                "wander2" => s.bridge.wander2 = true,
                "nuttell" => s.bridge.nuttell = true,
                "herdtell" => s.bridge.herdtell = true,
                "teach" => s.bridge.teach = true,
                "found2" => s.found2 = true,
                "wood2" => s.bridge.wood2 = true,
                "words2" => s.bridge.words2 = true,
                "store6" => s.bridge.store6 = true,
                "words3" => { s.bridge.words2 = true; s.bridge.words3 = true; }
                "store7" => s.bridge.store7 = true,
                "made1" => s.bridge.made1 = true,
                "handover" => s.sw.handover = true,
                "senesce" => s.sw.senesce = true,
                "fecund" => s.sw.fecund = true,
                "unshield" => s.sw.unshield = true,
                "harm1" => { s.sw.harm1 = true; s.bridge.harm1 = true; }
                "harm2" => { s.sw.harm2 = true; s.bridge.harm2 = true; }
                "harm3" => { s.sw.harm3 = true; s.bridge.harm3 = true; }
                // (Decision 24, `wild::vital`.)
                "birth24" => s.sw.d24 |= super::vital::BIRTH24,
                "ill24" => s.sw.d24 |= super::vital::ILL24,
                "accid24" => s.sw.d24 |= super::vital::ACCID24,
                "emig24" => s.sw.d24 |= super::vital::EMIG24,
                // (WO22, `wild::germs`.)
                "germs22" => s.sw.d24 |= super::germs::GERMS22,
                "germs22-standin" => s.sw.d24 |= super::germs::GERMS22 | super::germs::G22_STANDIN,
                "forage2" => s.bridge.forage2 = true,
                "forage3" => s.bridge.forage3 = true,
                "wood3" => s.bridge.wood3 = true,
                // (WO23: contests between people, `wild::conflict`.)
                "aggr" => { s.sw.aggr = true; s.bridge.aggr = super::conflict::AGGR_ON; }
                // (Decision 25: bodies can lie down after a fall or a faint, and minds choose to stand.)
                "stand" => { s.sw.stand = true; }
                // (WO23, R21: fight wounds go bad: the belly; and open breaks; and every kind.)
                "bad1" => { s.sw.bad = fv_wounds::BAD_BELLY; }
                "bad2" => { s.sw.bad = fv_wounds::BAD_BELLY | fv_wounds::BAD_OPEN; }
                "bad3" => { s.sw.bad = fv_wounds::BAD_BELLY | fv_wounds::BAD_OPEN | fv_wounds::BAD_REST; }
                "badhi" => { s.sw.badhi = true; }
                // (WO23, R21: armed wounds from energy, at the deep end and the shallow end.)
                "depthlo" => { s.sw.depth_f = fv_wounds::depth::F_LOW; }
                "depthhi" => { s.sw.depth_f = fv_wounds::depth::F_HIGH; }
                "aggrnull" => { s.sw.aggr = true; s.bridge.aggr = super::conflict::AGGR_NULL; }
                "aggrnorm0" => { s.sw.aggr = true; s.bridge.aggr = super::conflict::AGGR_NORM0; }
                "larder8" => s.bridge.larder8 = true,
                "near3" => s.sw.near3 = true,
                "kidgut" => s.sw.kidgut = true,
                "refuse2" => s.sw.refuse2 = true,
                "emptyfade" => s.emptyfade = true,
                "harmwalk" => s.harmwalk = true,
                "seenwater" => s.seenwater = true,
                "seenfood" => s.seenfood = true,
                "placefelt" => s.placefelt = true,
                "wanthere" => s.wanthere = true,
                "feltthings" => s.feltthings = true,
                "resthere" => s.resthere = true,
                _ if part.strip_prefix("where").is_some_and(|x| x.parse::<u8>().is_ok_and(|n| n > 0)) => s.where_k = part[5..].parse().unwrap(),
                "nightlinks" => s.nightlinks = true,
                "debtsleep" => s.bridge.debt_sleep = true,
                "nightmind" => s.bridge.night_mind = true,
                "restspot" => s.bridge.rest_spot = true,
                "nogain" => s.bridge.no_gain = true,
                "relief2" => s.bridge.relief = true,
                "foresee" => s.bridge.foresee = true,
                "foresee2" => { s.bridge.foresee = true; s.bridge.foresee2 = true; }
                _ if part.strip_prefix("nudge").and_then(|x| x.split_once('x')).is_some_and(|(k, m)| k.parse::<usize>().is_ok() && m.parse::<i32>().is_ok()) => {
                    let (k, m) = part[5..].split_once('x').unwrap(); s.nudge = Some((k.parse().unwrap(), m.parse().unwrap()));
                }
                "wayback" => { s.bridge.foresee = true; s.bridge.foresee2 = true; s.bridge.wayback = true; }
                "reliefcl" => { s.bridge.relief = true; s.bridge.relief_only = bridge::RELIEF_CL; }
                // (`relief`, ecdd28c: a sum with no limit, replaced the same day by `relief2` before any
                // saved run or pin used it, lead note jm61.)
                // (Written as a guard, not a name, so that a list of the parts read from this source
                // doesn't take a retired name for one: life-soak's save test does.)
                p if p == "relief" => panic!("mode part relief was replaced by relief2 (lead note jm61)"),
                "hearthname" => s.bridge.hearth_name = true,
                "firechoice" => s.bridge.fire_choice = true,
                "herewalk" => s.bridge.here_walk = true,
                "noherewalk" => s.bridge.here_walk = false,
                "foundwater" => s.foundwater = true,
                "efx2" => s.efx2 = true,
                "efhalf" => s.efhalf = true,
                "sightempty" => s.sightempty = true,
                "stage2" => s.bridge.stage2 = true,
                "pilotweigh" => s.bridge.pilotweigh = true,
                "pilotmap" => { s.bridge.pilotweigh = true; s.bridge.pilotmap = true; }
                _ if part.strip_prefix("fastfrom").is_some_and(|x| x.parse::<u16>().is_ok_and(|d| d < 365)) => s.fast_from = part[8..].parse().unwrap(),
                _ if part.strip_prefix("cap").is_some_and(|x| x.parse::<usize>().is_ok()) => s.cap = part[3..].parse().unwrap(),
                _ if part.strip_prefix("pcap").is_some_and(|x| x.parse::<u16>().is_ok_and(|n| n > 0)) => s.pcap = part[4..].parse().unwrap(),
                "lakes" => s.sw.lakes = true,
                "touch" => s.bridge.touch = true,
                "fire2" => s.sw.fire2 = true,
                "food2" => s.sw.food2 = true,
                "larder" => s.sw.larder = true,
                "wells" => s.sw.wells = 1,
                "fetch" => s.sw.wells = 2,
                "wellfetch" => s.sw.wells = 3,
                "knowwater" => s.know.water = true,
                "knowfood" => s.know.food = true,
                "jobs" => s.know.jobs = true,
                "seednight" => s.know.night = true,
                "know" => s.know = Know { water: true, food: true, jobs: true, night: true },
                _ if part.starts_with('v') && num(part).is_some() => s.vcap = num(part).unwrap(),
                _ if part.starts_with('p') && num(part).is_some() => s.per = num(part),
                _ if part.starts_with('w') && num(part).is_some() => s.wanderers = num(part),
                _ => {}
            }
        }
        if s.know.night { s.bridge.no_night = true; }
        // (`harm2` reads `harm1`'s scale: without it, the part does nothing and isn't hashed.)
        if !s.sw.harm1 { s.sw.harm2 = false; s.bridge.harm2 = false; }
        // (`harm3` holds `harm2`'s search: without both, it does nothing and isn't hashed.)
        if !s.sw.harm2 { s.sw.harm3 = false; s.bridge.harm3 = false; }
        // (Decision 24's parts act on births and ages: without them, they do nothing and aren't hashed.)
        // (`ill24` reads ages and slots: likewise.)
        if !s.sw.births { s.sw.d24 = 0; }
        // (`germs22` supplies `ill24`'s loads: without it, it does nothing and isn't hashed.)
        if s.sw.d24 & super::vital::ILL24 == 0 { s.sw.d24 &= !(super::germs::GERMS22 | super::germs::G22_STANDIN); }
        // (`forage2` reweighs `forage1`'s choice, and `wood3` works with `hearth2`'s practice:
        // without them, each does nothing and isn't hashed.)
        if !s.bridge.forage1 { s.bridge.forage2 = false; s.bridge.forage3 = false; }
        if !s.bridge.hearth2 { s.bridge.wood3 = false; }
        // (`larder8` is learnt from `range9`'s meals from the store kept for winter, `winter`, seen
        // by `store2`'s look; `stage2` stages `wander2`'s round: without them, each does nothing
        // and isn't hashed.)
        if !(s.sw.winter && s.bridge.store2 && s.sw.range9) { s.bridge.larder8 = false; }
        if !s.bridge.wander2 { s.bridge.stage2 = false; }
        // (`kidgut` is about children: without `births` it does nothing and isn't hashed.)
        if !s.sw.births { s.sw.kidgut = false; }
        // (`near3` is a part of the range rules for children, `range2` or `range3`, with `births`.)
        if !(s.sw.births && (s.sw.range2 || s.sw.range3)) { s.sw.near3 = false; }
        s.bridge.jobs = s.know.jobs;
        s.bridge.seeing = s.judge || s.dark || s.seen2 || s.sightempty;
        s
    }
}

/// Needs a place can answer (for "places in play").
pub const NEED_WATER: u8 = 0;
pub const NEED_FOOD: u8 = 1;
pub const NEED_WARMTH: u8 = 2;
pub const NEED_SHELTER: u8 = 3;
pub const NEEDS: [&str; 4] = ["water", "food", "warmth", "shelter"];

/// The measures (world truth, never read by a mind).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Measures {
    /// Per person: (need, place handle, uses), sorted.
    pub uses: Vec<Vec<(u8, u64, u32)>>,
    pub bites: Vec<u32>, pub meals: Vec<u32>, pub drinks: Vec<u32>, pub warm: Vec<u32>, pub ate_last: Vec<bool>,
    /// Strangers: pairs first seen (sorted), and person-days with a stranger in view.
    pub met: Vec<(u32, u32)>, pub stranger_days: Vec<u32>,
    /// Trips into another village (entries), and which village each is visiting now (−1 none).
    pub trips: Vec<u32>, pub visiting: Vec<i32>,
    /// Person-days with fire heat felt (≥ 1 kW/m²), a predator in view, the core below 35.5 °C.
    pub fire_days: Vec<u32>, pub pred_days: Vec<u32>, pub cold_days: Vec<u32>,
    pub today: Vec<u8>, pub stranger_today: Vec<bool>,
    /// Flights the mind chose; wood fed and fires lit (and failed).
    pub flee_mind: Vec<u32>, pub fed_g: Vec<i64>, pub lit: Vec<u32>, pub lit_failed: Vec<u32>,
    pub day: u32,
    /// Note 05 (`fedsplit`): meat put into larders (kJ) and water into stores (ml), kept out of
    /// `fed_g` (then wood only). Empty, and not hashed, in other modes.
    pub fed_meat_kj: Vec<i64>, pub fed_water_ml: Vec<i64>,
}
impl Hash for Measures {
    fn hash<H: Hasher>(&self, h: &mut H) {
        // (As the derive did, field by field; note 05's split only when in use.)
        self.uses.hash(h); self.bites.hash(h); self.meals.hash(h); self.drinks.hash(h); self.warm.hash(h); self.ate_last.hash(h); self.met.hash(h); self.stranger_days.hash(h);
        self.trips.hash(h); self.visiting.hash(h); self.fire_days.hash(h); self.pred_days.hash(h); self.cold_days.hash(h); self.today.hash(h); self.stranger_today.hash(h);
        self.flee_mind.hash(h); self.fed_g.hash(h); self.lit.hash(h); self.lit_failed.hash(h); self.day.hash(h);
        if !self.fed_meat_kj.is_empty() { 0xfe_u8.hash(h); self.fed_meat_kj.hash(h); self.fed_water_ml.hash(h); }
    }
}

/// Wall-clock costs (never saved or hashed), nanoseconds; and the minds' CPU time (on one thread
/// only, where it can be read: `thread_cpu_ns`), which a loaded machine doesn't inflate as much.
#[derive(Clone, Debug, Default)]
pub struct Cost { pub feeds: u64, pub minds: u64, pub world: u64, pub measures: u64, pub ticks: u64, pub minds_cpu: u64,
    /// The distance-walked counter's share of `measures` (`Sim::walks`).
    pub walks: u64 }

/// CPU time this thread has run (ns), from the C library's per-thread clock on Linux; 0 elsewhere.
/// (A measure only: never saved, hashed or read by the run.)
#[cfg(target_os = "linux")]
pub fn thread_cpu_ns() -> u64 {
    extern "C" { fn clock_gettime(clk: i32, tp: *mut [i64; 2]) -> i32; }
    let mut t = [0i64; 2];
    // CLOCK_THREAD_CPUTIME_ID is 3 on Linux.
    let ok = unsafe { clock_gettime(3, &mut t) } == 0;
    if ok { (t[0] as u64) * 1_000_000_000 + t[1] as u64 } else { 0 }
}
#[cfg(not(target_os = "linux"))]
pub fn thread_cpu_ns() -> u64 { 0 }
/// CPU time this whole process has run (ns, all threads), as `thread_cpu_ns`; 0 elsewhere.
#[cfg(target_os = "linux")]
pub fn process_cpu_ns() -> u64 {
    extern "C" { fn clock_gettime(clk: i32, tp: *mut [i64; 2]) -> i32; }
    let mut t = [0i64; 2];
    // CLOCK_PROCESS_CPUTIME_ID is 2 on Linux.
    let ok = unsafe { clock_gettime(2, &mut t) } == 0;
    if ok { (t[0] as u64) * 1_000_000_000 + t[1] as u64 } else { 0 }
}
#[cfg(not(target_os = "linux"))]
pub fn process_cpu_ns() -> u64 { 0 }

#[derive(Clone, Debug)]
pub struct Sim {
    pub spec: Spec,
    pub setup: Setup,
    pub w: World,
    pub folk: Vec<Villager>,
    pub meas: Measures,
    /// Each person's home village (`u8::MAX` for none), and each village's hut handle.
    pub home: Vec<u8>,
    pub cost: Cost,
    /// Each village's founding size (rebuilt from the spec, never saved).
    pub sizes: Vec<usize>,
    /// Note 06 (`births`): measures of people whose slots newborns took (hashed and saved only then).
    pub gen: Gen,
    /// Note 08 (`store3`): what each village knows of its nut trees (hashed and saved only then).
    pub x8: Ext8,
    /// `store3`: each village's nut trees near home, as (place key, place), sorted by key (rebuilt
    /// from the spec, never saved).
    pub vtrees: Vec<Vec<(u64, usize)>>,
    /// Note 14 (`hstats`): hunger exposure by village (hashed and saved only then).
    pub x13: world::Ext13,
    /// Note 16 (`uses16`): evenings at the hut by village (hashed and saved only then).
    pub x16: Ext16,
    /// Note 17 (`uses17`): what each village ate by season and part of the day (hashed and saved
    /// only then).
    pub x17: Ext17,
    /// Decision 22.11 (`forage1`): the forage layer's measures, totalled (hashed and saved only then).
    pub xf: ExtF,
    /// The follow-ups' measures, totalled (hashed and saved only with `nuttell`, `herdtell` or `teach`).
    pub xt: ExtT,
    /// `words2`'s measures, totalled (hashed and saved only with `words2`).
    pub xw: ExtW,
    /// `words3`'s measures, totalled (hashed and saved only with `words3`).
    pub xw3: ExtW3,
    /// `store7`'s measures, totalled (hashed and saved only with `store7`).
    pub xs7: ExtS7,
    /// `made1`'s measures, totalled (hashed and saved only with `made1`).
    pub xm1: ExtM1,
    /// `wood3`'s measures, totalled (hashed and saved only with `wood3`).
    pub xwd3: ExtWd3,
    /// WO23's contest measures over all minds (`conflict::EV_*`), totalled (hashed and saved only
    /// with `aggr`).
    pub xa: ExtA,
    /// `larder8`'s measures, totalled (hashed and saved only with `larder8`).
    pub xl8: ExtL8,
    /// `stage2`'s measures, totalled (hashed and saved only with `stage2`).
    pub xs2: ExtS2,
    /// The made places `measure` looks at (huts and hearths), in place order, and how far into
    /// `w.places` that list has been brought up to date. Derived from the places (they are only
    /// ever appended, and never change what they are): never saved or hashed.
    pub warm_places: (Vec<usize>, usize),
    /// Measure the old way, every made place for every body (the check that the indexed way gives
    /// the same measures). Never saved or hashed.
    pub measure_full: bool,
    /// The habit studies' counters, one per slot: a lab-side recorder outside the minds (R4 S2;
    /// see `studies_out`). Measures only: never hashed or read by a mind. Off unless a tool asks
    /// for them (`record_studies`), so a run holds and saves none; when on, a save carries them
    /// after each mind's chains (`long::ck::FORM`) and a load of that save keeps recording.
    pub study: Vec<Option<Box<crate::people::chains::Study>>>,
    /// The recorder `study` is on (`record_studies`). Not part of the mode: never hashed.
    pub studies_on: bool,
    /// Distance walked per person-day, and walks to water (`walks::Walks`): a measure held by the
    /// run, as `study` is; never saved, hashed or read by a mind. `None` with `nostudy`.
    pub walks: Option<Box<super::walks::Walks>>,
}

/// Note 16 (a measure, never read by a mind): per village, living villagers' ticks in the evening
/// (by the light, as a mind tells the part of the day) and of those, ticks within `HUT_NEAR_M` of
/// their own village's hut.
#[derive(Clone, Debug, Default, Hash, PartialEq, Eq)]
pub struct Ext16 { pub eve: Vec<[u64; 2]> }
/// Note 16: "at the hut" is within this many metres of it (the camp: hut, hearth and the ground
/// round them; the predators' "by a fire" reach).
pub const HUT_NEAR_M: Metres = Metres(60);
/// Note 16: which villages are seeded with a belief: half (rounded down), chosen by a hash of the
/// seed and the village; `salt` tells the beliefs apart (each has its own half).
pub fn belief_villages(seed: u64, nv: usize, salt: u64) -> Vec<bool> {
    let mut r: Vec<(u64, usize)> = (0..nv).map(|k| (hash(seed, k as u64, salt, 0xbe11), k)).collect();
    r.sort_unstable();
    let mut v = vec![false; nv];
    for &(_, k) in r.iter().take(nv / 2) { v[k] = true; }
    v
}
/// Note 18 (`fast3`): each village's kind for belief-fast3: 1 seeded (belief-fast's half), 2 mixed
/// (with `mix`: the first of the other half in the same hashed order, `belief_villages`), 0 not.
pub fn fast3_villages(seed: u64, nv: usize, mix: bool) -> Vec<u8> {
    let mut v: Vec<u8> = belief_villages(seed, nv, SALT_BFAST).into_iter().map(|b| b as u8).collect();
    if mix {
        let mut r: Vec<(u64, usize)> = (0..nv).map(|k| (hash(seed, k as u64, SALT_BFAST, 0xbe11), k)).collect();
        r.sort_unstable();
        if let Some(&(_, k)) = r.get(nv / 2) { v[k] = 2; }
    }
    v
}
/// Note 18: in a mixed village (`k`), is founder `i` a believer? Half its founders (rounded up),
/// chosen by a hash of the seed and the person (`home`: each founder's village).
pub fn fast3_mixed_holds(seed: u64, home: &[u8], k: usize, i: usize) -> bool {
    let mut r: Vec<(u64, usize)> = (0..home.len()).filter(|&j| home[j] as usize == k).map(|j| (hash(seed, j as u64, SALT_BFAST, 0x3a1d), j)).collect();
    r.sort_unstable();
    r.iter().take(r.len().div_ceil(2)).any(|x| x.1 == i)
}
/// Note 17 (a measure, never read by a mind): per village, kJ eaten by [out of the fasting season,
/// in it] × [not by day, by day] (as `bridge::MentalExt8::ate`).
#[derive(Clone, Debug, Default, Hash, PartialEq, Eq)]
pub struct Ext17 { pub ate: Vec<[[u64; 2]; 2]> }
/// The follow-ups to decision 22.11: `wild::teach`'s measures over all minds (`teach::T_*`).
#[derive(Clone, Debug, Default, Hash, PartialEq, Eq)]
pub struct ExtT { pub n: [u64; super::teach::NT] }
/// `words2`: `wild::words`' measures over all minds (`words::W_*`).
#[derive(Clone, Debug, Default, Hash, PartialEq, Eq)]
pub struct ExtW { pub n: [u64; super::words::NW] }
/// `words3`: its measures over all minds (`words::X_*`).
#[derive(Clone, Debug, Default, Hash, PartialEq, Eq)]
pub struct ExtW3 { pub n: [u64; super::words::NX] }
/// `store7`: the ticks the store recruited an adult ahead of its job's practice, by job
/// (`bridge::JOB_*`).
#[derive(Clone, Debug, Default, Hash, PartialEq, Eq)]
pub struct ExtS7 { pub n: [u64; 6] }
/// `made1`: the ticks the water-carrying practice went to or poured into a store its carrier knew
/// only by memory (it looked empty), by job (`bridge::JOB_*`).
#[derive(Clone, Debug, Default, Hash, PartialEq, Eq)]
pub struct ExtM1 { pub n: [u64; 6] }
/// `wood3`: its measures over all minds (`bridge::W3_*`: wood fed to the home hearth by job, wood
/// picked up by passers, tenders' wood runs begun, ticks a run was held back).
#[derive(Clone, Debug, Default, Hash, PartialEq, Eq)]
pub struct ExtWd3 { pub n: [u64; bridge::W3_N] }
/// WO23 (`aggr`): the contest measures over all minds (`conflict::EV_*`).
#[derive(Clone, Debug, Default, Hash, PartialEq, Eq)]
pub struct ExtA { pub n: [u64; super::conflict::NEV] }
/// `larder8`: its measures over all minds (`bridge::L8_*`: beliefs begun, renewed, lapsed, and
/// mind-ticks one was held).
#[derive(Clone, Debug, Default, Hash, PartialEq, Eq)]
pub struct ExtL8 { pub n: [u64; bridge::L8_N] }
/// `stage2`: its measures over all minds (`bridge::S2_*`: day stages stopped short of the camp).
#[derive(Clone, Debug, Default, Hash, PartialEq, Eq)]
pub struct ExtS2 { pub n: [u64; bridge::S2_N] }
/// Decision 22.11 (`forage1`): the forage layer's measures over all minds (`forage::EV_*`).
#[derive(Clone, Debug, Default, Hash, PartialEq, Eq)]
pub struct ExtF { pub n: [u64; super::forage::NEV] }
/// Note 17 (12.47): the fasting season's first day of the year, and its length (about a month a
/// year: days 60–89, the second month after the spring equinox, outside the winter scaffolding's
/// season).
pub const FAST_FROM: u16 = 60;
pub const FAST_DAYS: i32 = 30;
/// Note 17, **the season percept** (a new sense, hand-written as the light's parts of the day are):
/// is it the fasting season? A calendar cue every mind of a `fast2` run is given alike; the minds
/// had no sense of the season before (they sense the light's height and side, not the day's
/// length; felt cold follows the fire, the place and the weather as much as the season).
pub fn fast_season(doy: i32, from: u16) -> bool { (doy - from as i32).rem_euclid(365) < FAST_DAYS }
/// Note 17: by day, as a mind tells the part of the day (morning, midday, afternoon).
pub fn by_day(tod: usize) -> bool { (1..=3).contains(&tod) }
pub const SALT_BFIRE: u64 = 0xf14e;
pub const SALT_BFAST: u64 = 0xfa57;
/// Note 16: the seeded beliefs' links are written at the night seed's weight (`NIGHT_SEED`);
/// belief-fast's bad feeling is the link's valence, as strong the other way.
pub const BFAST_VAL: i32 = -NIGHT_SEED;

/// Note 08 (`store3`, a hand-written practice, 12.39: villagers tell each other where the nuts
/// are): per village, the last judged sighting by anyone of the village of each of its nut trees
/// near home (place key, nuts then, world day), sorted by key, and a version that moves when it
/// changes; the world day the villagers' copies were last renewed.
#[derive(Clone, Debug, Default, Hash, PartialEq, Eq)]
pub struct Ext8 { pub pool: Vec<Vec<(u64, u16, u32)>>, pub ver: Vec<u32>, pub day: u32 }
/// `store3`: the store's goal for each person of the village (larder units of 1.5 MJ: 0.4 GJ),
/// and the nut trees counted as the village's (within this many metres of its hut, about the
/// storers' `bridge::STORE_REACH`).
pub const STORE3_PER: i32 = 267;
pub const STORE3_TREES_M: Metres = Metres(5_000);
/// Note 12 (`store4`, a labelled practice): the store's goal for each person of the village
/// (larder units of 1.5 MJ: 0.75 GJ). R9B's pilots drew their larders at a median 3.6 MJ a person
/// a day in winter (mean 3.7, upper quartile 4.4; 31 village-months with food left at both ends,
/// spoilage included), and dried food is eaten only from day 265 (`world::winter_season`) to the
/// spring greens about 140 days later (greens from day 10 of spring, a few weeks to grow; the
/// pilots' late-winter hunger deaths ran to day 32 of spring). 140 days at 3.7 MJ is 0.52 GJ; the
/// goal is that with a margin of about 45%, enough for 140 days at 5.4 MJ (the draw's 90th
/// percentile).
pub const STORE4_PER: i32 = 500;
/// `store4`: a village's nut trees are those within this many metres of its hut (`store3`: 5 km).
/// Within 5 km, villages had 3 to 13 nut trees; within 8 km, 9 to 32.
pub const STORE4_TREES_M: Metres = Metres(8_000);

/// Note 06: what the measures held for people whose slots were taken by newborns (so totals
/// stay whole): meals, drinks, warm ticks, trips, bites, stranger pairs.
#[derive(Clone, Debug, Default, Hash, PartialEq, Eq)]
pub struct Gen { pub retired: [u64; 6] }
/// A slot not yet anyone's (`cap<N>`): an unborn person.
pub const UNBORN: u8 = 254;

/// Note 03's parts together (the world corrections, 12.37 and the seeded know-how with a mix of
/// wells and carried water): the pinned and tested mode.
pub const NOTE3: &str = "lakes+touch+desperate+food2+fire2+know+wellfetch+larder";
/// Note 03's check-run mode R ("with the rules"): today's minds and chores, the world corrections,
/// 12.37, water know-how, jobs, wells and stores, the larder. `R_PARTS` is R without the minds'
/// and chores' parts (for the small test world).
pub const R: &str = "once+sight+rh0+cons+free+grow+chores+lakes+touch+desperate+food2+fire2+knowwater+jobs+wellfetch+larder";
pub const R_PARTS: &str = "lakes+touch+desperate+food2+fire2+knowwater+jobs+wellfetch+larder";
/// Note 04's fixes to R (12.41), each a mode part: game that can be caught (`hunt2`), the floor
/// yielding to tiredness (`rest`), empty sources remembered (`empty`), fire from the fastest
/// neighbour (`fire3`), a larder that spoils and is eaten at a gathered rate (`larder2`), fleeing
/// across the wind (`flee2`), and the hunters' practice of going out for game and carrying meat
/// home (`hunters`, a hand-written rule). R2 is `R` + these; with the arousal schedule, add
/// `arousal2`. (`night2`, the night rule's limit on walks, was tried and left out: with `rest`
/// it added almost no sleep and people lay down far from shelter, and ten died of cold in 30 days
/// against one.)
pub const FIXES4: &str = "hunt2+rest+empty+fire3+larder2+flee2+hunters";
/// Note 05's fixes (12.42), each a mode part: a source judged only when it can be seen (`judge`),
/// darkness not lowering expectations (`dark`), sleep winning when exhausted (`rest2`), hunting
/// yielding to hunger and taking meat only home (`hunters2`), and wood fed counted apart from meat
/// and water (`fedsplit`, a measure). **R3** is R2 + these with the arousal schedule (`arousal2`,
/// the trials' default, 12.42): `R3_COARSE` + `arousal2`; `R3_COARSE` keeps today's coarse tick.
pub const FIXES5: &str = "judge+dark+rest2+hunters2+fedsplit";
pub fn r3_coarse() -> String { format!("{R}+{FIXES4}+{FIXES5}") }
pub fn r3() -> String { format!("{}+arousal2", r3_coarse()) }
/// Note 06's parts (12.43): births, children and old age (`births`, world rules), the autumn
/// store and a slightly richer winter (`winter`, scaffolding), and sleep yielding to a need close
/// to killing (`rest3`). **R4** is R3 + these with person slots up to 220 (`CAP4`); `R4C` on
/// the coarse tick.
pub const FIXES6: &str = "births+winter+rest3";
pub const CAP4: &str = "cap220";
pub fn r4() -> String { format!("{}+{FIXES6}+{CAP4}", r3()) }
pub fn r4_coarse() -> String { format!("{}+{FIXES6}+{CAP4}", r3_coarse()) }
/// Note 07's fixes (12.44, the review of note 06), each a mode part: a realistic wind (`wind2`),
/// snow below freezing (`snow`), no washing in the cold and wading wetting only the legs
/// (`soak2`), hearths sheltered by their huts and fire-tenders bringing wood home (`hearth2`), the
/// winter store's trigger and goal and dried food edible after winter (`store2`), a deadly need
/// waking a sleeper only with a known way to meet it (`wake2`), children and reused slots
/// (`kin2`), measures (`wstats`), and walks round lakes that reach the far side (`lakes2`). **R5** is R4 + these; `R5C` on the coarse tick.
pub const FIXES7: &str = "wind2+snow+soak2+hearth2+store2+wake2+kin2+wstats+lakes2";
pub fn r5() -> String { format!("{}+{FIXES7}", r4()) }
pub fn r5_coarse() -> String { format!("{}+{FIXES7}", r4_coarse()) }
/// Note 08's fixes (12.44, the review of note 07), each a mode part: reserves refilled from what
/// is eaten (`digest`, a body rule), villages founded with an age pyramid (`ages`), the autumn
/// store using what the village knows, with a goal by village size and more hands in villages
/// without a well (`store3`, a hand-written practice), and hunters working by any daylight
/// (`hunters3`). **R6** is R5 + these; `R6C` on the coarse tick.
///
/// **Named modes are fixed from note 08 on:** what R5, R6 and the rest expand to never changes
/// (`tests/wild.rs` holds each one's expansion as text); new behaviour comes as a new part and a
/// new name.
pub const FIXES8: &str = "digest+ages+store3+hunters3";
pub fn r6() -> String { format!("{}+{FIXES8}", r5()) }
pub fn r6_coarse() -> String { format!("{}+{FIXES8}", r5_coarse()) }
/// Note 09's fixes (12.44, the review of note 08), each a mode part: walks round water over the
/// whole map, following the shore where there is no way and then refusing the walk, with the
/// refusal told to the mind (`lakes3`, scaffolding); a refused walk not tried again for a while
/// (`refused`, a labelled world rule); a bite or drink out of reach not turning back a walk under
/// way (`onway`, the action layer); children's pace by size (`pace2`, a body rule); children of
/// 3 to 8 kept close to home or carer (`range`, a labelled world rule); an orphaned small child
/// fetched by the nearest adult of its village (`orphans`, a labelled world practice). **R7** is R6
/// + these; `R7C` on the coarse tick.
pub const FIXES9: &str = "lakes3+refused+onway+pace2+range+orphans";
pub fn r7() -> String { format!("{}+{FIXES9}", r6()) }
pub fn r7_coarse() -> String { format!("{}+{FIXES9}", r6_coarse()) }
/// Note 09, after R7's 90-day check (children of 3 to 8 kept by home died there of thirst and
/// hunger, 21–25 a seed in 90 days): `range2` (kept by an adult of the village, who provisions
/// them) in place of `range`. **R7B** is R6 + these; `R7BC` on the coarse tick. R7 keeps its
/// meaning.
pub const FIXES9B: &str = "lakes3+refused+onway+pace2+range2+orphans";
pub fn r7b() -> String { format!("{}+{FIXES9B}", r6()) }
pub fn r7b_coarse() -> String { format!("{}+{FIXES9B}", r6_coarse()) }
/// Note 09, after R7B's first months (people died of thirst by a lake, sent to a place of it on
/// other land; children of 3 to 8 died with adults far out): `shore3` added, and `range3` (home
/// in the child's range, and only adults near home keeping children) in place of `range2`.
/// **R7D** is R6 + these; `R7DC` on the coarse tick. R7 and R7B keep their meanings.
pub const FIXES9D: &str = "lakes3+refused+onway+pace2+range3+orphans+shore3";
pub fn r7d() -> String { format!("{}+{FIXES9D}", r6()) }
pub fn r7d_coarse() -> String { format!("{}+{FIXES9D}", r6_coarse()) }
/// Note 10, after R7D's pilots (children of 3 to 8 died of thirst near home, their village's
/// water 1 to 2 km off and out of their range; lean keepers stopped feeding them in late winter):
/// `range4` (the village's nearest lasting water and the way to it in a child's range) and
/// `floor2` (keepers feed children down to 60 MJ). **R8** is R7D + these; `R8C` on the coarse
/// tick.
pub const FIXES10: &str = "range4+floor2";
pub fn r8() -> String { format!("{}+{FIXES10}", r7d()) }
pub fn r8_coarse() -> String { format!("{}+{FIXES10}", r7d_coarse()) }
/// Note 10, after R8's 90-day check (children walked back towards the village's water were let go
/// half a kilometre short of it, and died of thirst going to and fro): `range5`. **R8B** is R8 +
/// it; `R8BC` on the coarse tick. R8 keeps its meaning.
pub const FIXES10B: &str = "range4+floor2+range5";
pub fn r8b() -> String { format!("{}+{FIXES10B}", r7d()) }
pub fn r8b_coarse() -> String { format!("{}+{FIXES10B}", r7d_coarse()) }
/// Note 11, after the review of note 10 (children died going to and fro, turned back by the range
/// rule unaware; bodies stood at a lake's edge with no move and no outcome; minds "at" a desperate
/// need's source stayed 250–600 m from it in the dark): `range6` and `shore4` (scaffolding) and
/// `floor3` (the action layer); and the owner's default, `range7` (founder children of 8 to 11
/// within 5 km of home, a labelled world rule). **R9** is R8B + these; `R9C` on the coarse tick.
/// R8B keeps its meaning.
pub const FIXES11: &str = "range6+shore4+floor3+range7";
pub fn r9() -> String { format!("{}+{FIXES11}", r8b()) }
pub fn r9_coarse() -> String { format!("{}+{FIXES11}", r8b_coarse()) }
/// Note 11, after R9's pilots (children of 3 to 11 starved by home, every walk to food beyond
/// their range turned back, reported and held, with no keeper near; bodies with `DOWN` wounds lay
/// where they fell, never healing): `range8` and `heal2` (scaffolding). **R9B** is R9 + these;
/// `R9BC` on the coarse tick. R9 keeps its meaning.
pub const FIXES11B: &str = "range6+shore4+floor3+range7+range8+heal2";
pub fn r9b() -> String { format!("{}+{FIXES11B}", r8b()) }
pub fn r9b_coarse() -> String { format!("{}+{FIXES11B}", r8b_coarse()) }
/// Note 12, the owner's defaults after R9B's pilots (51 of 55 hunger deaths in the last 80 days of
/// winter, every larder empty; two starving children of 5 and 6 let be by `range8` died 41 and
/// 53 km from home), and the review of note 11: `store4` (a larger autumn store, gathered by
/// more hands from more trees; a labelled practice), `range9` (a starving child brought to food
/// by its keeper; scaffolding), `open4` (the village knows its store is open at winter's start; a
/// labelled practice) and `floor4` (the action layer: a desperate floor's empty place centre
/// walked to, rounded bearing keys, a desperate walk carried on). **R10** is R9B + these; `R10C`
/// on the coarse tick. (`R9C` is R9 on the coarse tick, so the next name is R10.) R9B keeps its
/// meaning.
pub const FIXES12: &str = "range6+shore4+floor3+range7+range8+heal2+store4+range9+open4+floor4";
pub fn r10() -> String { format!("{}+{FIXES12}", r8b()) }
pub fn r10_coarse() -> String { format!("{}+{FIXES12}", r8b_coarse()) }
/// Note 12, the one extra fix after R10's first winter (larders at half to three-quarters of the
/// goal with the trees still full; most villages' larders empty 30–50 days before spring):
/// `store5` (nuts last a month into winter, and fire-tenders store too; scaffolding). **R10B** is
/// R10 + it; `R10BC` on the coarse tick. R10 keeps its meaning.
pub const FIXES12B: &str = "range6+shore4+floor3+range7+range8+heal2+store4+range9+open4+floor4+store5";
pub fn r10b() -> String { format!("{}+{FIXES12B}", r8b()) }
pub fn r10b_coarse() -> String { format!("{}+{FIXES12B}", r8b_coarse()) }
/// Note 13, the 20-year trials (brief 18 D3), each on R10B: **T-base** is R10B; **T-think** acting
/// without thinking when the choice is clear (`clear`, 12.21 and 12.27); and two nulls, **T-grownull**
/// (habits grown from a random part of the day: the floor of what grows by chance) and
/// **T-shadow** (habits grown and firing, their pushes and cues withheld: the baseline for
/// "followed"). The avoid and seeded-belief arms are not built (note 13).
pub fn trial(name: &str) -> Option<String> {
    let extra = match name { "T-base" => "", "T-think" => "+clear", "T-grownull" => "+grownull", "T-shadow" => "+nopush+nocue", _ => return None };
    Some(format!("{}{extra}", r10b()))
}
/// Note 14, the fixes the review of note 12 asked for, all world scaffolding, labelled practices,
/// the action layer, the interface or measures (none in the mind): `yield5` (the practices step
/// aside for a pressing need with nothing in hand), `range10` (`range7` for every child of 8 to
/// 11, and a very thirsty one brought to water), `sight5` (sightings at their flat distance and
/// a rounded bearing), `floor5` (the course hold leaves centre walks alone and turns bearing
/// walks; cell walks not bound to moving things) and `hstats` (hunger exposure, a measure).
/// **R11** is R10B + these, with all `MAX_SLOTS` person slots (`cap242`), so births are not
/// capped in 20-year runs; `R11C` on the coarse tick. R10B keeps its meaning.
pub const FIXES13: &str = "range6+shore4+floor3+range7+range8+heal2+store4+range9+open4+floor4+store5+yield5+range10+sight5+floor5+hstats";
pub fn r11() -> String { format!("{}+{FIXES13}+cap242", r8b()) }
pub fn r11_coarse() -> String { format!("{}+{FIXES13}+cap242", r8b_coarse()) }
/// Note 14, the 20-year trials rebuilt on R11 (note 13's `T-` names keep R10B): **T2-base** is
/// R11; **T2-think**, **T2-grownull** and **T2-shadow** add what `T-think`, `T-grownull` and
/// `T-shadow` add to R10B.
pub fn trial2(name: &str) -> Option<String> {
    let extra = match name { "T2-base" => "", "T2-think" => "+clear", "T2-grownull" => "+grownull", "T2-shadow" => "+nopush+nocue", _ => return None };
    Some(format!("{}{extra}", r11()))
}
/// Note 15, the fixes the review of note 14 asked for before the 20-year trials, none in the
/// mind: `carry2` (water carriers take water to their own village's store; a labelled practice),
/// `shore5` (a walk to a lake arrives at that lake's water, and the course hold gives way to a
/// nearer drink or meal for the same need; the action layer and scaffolding) and `blocked2`
/// (a birth with no free slot counts once a birth gap; the births rule's measure). **R12** is
/// R11 + these; `R12C` on the coarse tick. R11 keeps its meaning.
pub const FIXES15: &str = "range6+shore4+floor3+range7+range8+heal2+store4+range9+open4+floor4+store5+yield5+range10+sight5+floor5+hstats+carry2+shore5+blocked2";
/// The vital-rate fixes (arm T3-base10 = T3-base9 + these): `handover`, `senesce`, `fecund`,
/// `unshield` (`world::Switches`).
pub const VITAL1: &str = "handover+senesce+fecund+unshield";
/// The thirst fix (arm T3-base11 = T3-base10 + this): `harm1` (`world::Switches`,
/// `bridge::BridgeCfg`, `mind::Config`): the felt needs track the body to its lethal limits, on
/// one scale of time left past the old cap, and every reader that weighs needs reads it.
pub const HARM1: &str = "harm1";
/// The pull past the cap (arm T3-base12 = T3-base11 + this): `harm2` (`world::Switches`,
/// `bridge::BridgeCfg`, `mind::Config`; only with `harm1`): a mind with a need past the cap never
/// stands still unless drinking, eating or unable to move: (a) a place it stands at and sees no
/// source at stops counting; (b) the nearest believed source in the walking time left; (c) else a
/// search as for a missing landmark; `knows_way` shares the floors' candidates and the walking time.
pub const HARM2: &str = "harm2";
/// The search held (arm T3-base13 = T3-base12 + this): `harm3` (`world::Switches`, hashed only,
/// and `bridge::BridgeCfg`; only with `harm1` and `harm2`): once `harm2`'s search has begun it
/// holds until its need is back under the cap or a source of it is seen; only a drink or meal in
/// reach and a flight, strike or brace interrupt it, not the mind's ordinary walks.
pub const HARM3: &str = "harm3";
/// WO29: map corrections without the flip-flop (`mind::Config::map_hold`).
pub const MAPHOLD: &str = "maphold";
/// The walking fixes (arms T3-base13n, T3-base13w and T3-base13nw): `forage2` (`bridge::BridgeCfg`,
/// only with `forage1`): the forage layer goes where it expects the most net return per second of
/// the trip there and home; `wood3` (`bridge::BridgeCfg`, with `hearth2`): any adult walking home
/// past dead wood with room for it brings it to the hearth, and a fire-tender's dedicated wood run
/// waits while others bring it.
pub const FORAGE2: &str = "forage2";
/// `forage3` (arm T3-base13t; only with `forage1`): `forage2`'s net return, with the walk there and
/// back to where the mind stands rather than on home.
pub const FORAGE3: &str = "forage3";
pub const WOOD3: &str = "wood3";
/// WO23 (store `research/aggression-2026-12-22/design.md`): contests between people (`aggr`;
/// `world::Switches` and `bridge::BridgeCfg`), its null arm that never goes past display
/// (`aggrnull`), and the arm without norm learning (`aggrnorm0`). Arms: **T3-aggr**,
/// **T3-aggrnull**, **T3-aggrnorm0** = T3-base13 + each.
pub const AGGR: &str = "aggr";
/// The child's larder (arm T3-base13c; `bridge::BridgeCfg`, with `winter`, `store2` and `range9`):
/// a mind fed at its own larder when the larder showed it nothing to eat (a starving child,
/// `range9`, from the store kept for winter) holds, from that meal, that the store put by is food
/// for it, until `bridge::L8_DAYS` felt days pass without another such meal.
pub const LARDER8: &str = "larder8";
/// Day stages (arm T3-base13s; `bridge::BridgeCfg`, with `wander2`): a wanderer presses on along a
/// leg of its round only until it has walked `bridge::STAGE_S` since the last night, then stops
/// where it is until the next night is over.
pub const STAGE2: &str = "stage2";
/// A small child kept near an adult (arm T3-base13k; `world::Switches`, with `range2` or `range3`):
/// a child of 3 to 5 more than `world::NEAR3_M` from every adult of its village is walked to the
/// nearest, who waits for it.
pub const NEAR3: &str = "near3";
/// A child's hunger by its own size and age (`world::Switches::kidgut`): in no arm yet.
pub const KIDGUT: &str = "kidgut";
pub fn r12() -> String { format!("{}+{FIXES15}+cap242", r8b()) }
pub fn r12_coarse() -> String { format!("{}+{FIXES15}+cap242", r8b_coarse()) }
/// Note 15, the 20-year trials rebuilt on R12 (the `T-` names keep R10B, the `T2-` names R11):
/// **T3-base** is R12; **T3-think**, **T3-grownull** and **T3-shadow** add what `T-think`,
/// `T-grownull` and `T-shadow` add to R10B.
///
/// Note 16 (brief 21, 12.46), the last arms on R12: **T3-avoid** (+`fear`, cue-keyed fear),
/// **T3-avoidnull** (+`fearnull`, the same learning credited to random recent sights),
/// **T3-bfire** (+`bfire`), **T3-bfast** (+`bfasting`) and **T3-all** (+`fear+bfire+bfasting`).
///
/// Note 17 (12.47): **T3-fast2** (+`fast2`, belief-fast2: disgust and guilt in a fasting season)
/// and **T3-all2** (+`fear+bfire+fast2`). T3-bfast and T3-all keep their meaning.
///
/// Note 18 (12.48): **T3-fast3** (+`fast3`, belief-fast3: the fasting time in the mind, the
/// feeling learnt and losable), **T3-all3** (+`fear+bfire+fast3`) and **T3-fast3mix**
/// (+`fast3+fastmix`, with one mixed village).
///
/// Note 19 (12.48, fix A): **T3-fast4** (+`fast4`: belief-fast3 with a link held on any day both
/// its ideas are on the mind), **T3-all4** (+`fear+bfire+fast4`) and **T3-fast4mix**
/// (+`fast4+fastmix`).
///
/// The walking fix (`research/mind-lab/walking-fix.md`): **T3-base2** is T3-base + `WALK2`.
/// Decision 22.11 (`research/mind-lab/forage1.md`): **T3-base3** is T3-base2 + `FORAGE1`.
/// Its follow-ups (the addendum there): **T3-base4** is T3-base3 + `FOLLOW1`.
/// The wood rule (the second addendum): **T3-base5** is T3-base4 + `wood2`.
/// Place words by showing (`research/mind-lab/place-words.md`): **T3-base6** is T3-base4 + `words2`
/// (not T3-base5: `wood2` stays out of the confirmation run).
/// Its fixes (the addenda to `place-words.md` and `cold-hearths.md`): **T3-base7** is T3-base6 +
/// `store6` (tenders join the store only when the hearth needs nothing) + `words3` (place words
/// corrected over showings, water matched by its extent).
/// The store recruits (the second addendum to `cold-hearths.md`): **T3-base8** is T3-base7 +
/// `store7`.
/// Made places stay known when empty (the third addendum to `cold-hearths.md`): **T3-base9** is
/// T3-base8 + `made1`.
/// The vital-rate fixes (`research/mind-lab/vital-rates-fixes.md`): **T3-base10** is T3-base9 +
/// `VITAL1`.
/// The thirst fix (`research/mind-lab/thirst-time-to-harm.md`): **T3-base11** is T3-base10 +
/// `HARM1`; its addendum's pull past the cap: **T3-base12** is T3-base11 + `HARM2`; the search
/// held (the harm3 addendum): **T3-base13** is T3-base12 + `HARM3`.
/// The walking fixes (`research/mind-lab/walking-fixes.md`): **T3-base13n** is T3-base13 +
/// `forage2` (net-return foraging), **T3-base13w** is T3-base13 + `wood3` (wood brought home by
/// anyone passing it), **T3-base13nw** is T3-base13 + both; **T3-base13t** is T3-base13 + `forage3`
/// (net return there and back), **T3-base13tw** is T3-base13t + `wood3`.
/// The child's larder and day stages (`research/mind-lab/child-larder-and-day-stages.md`):
/// **T3-base13c** is T3-base13 + `larder8`, **T3-base13s** is T3-base13 + `stage2`,
/// **T3-base13cs** is T3-base13 + both; **T3-base13k** is T3-base13 + `near3` (a child of 3 to 5
/// kept near an adult), **T3-base13ck** T3-base13c + `near3`.
/// **T3-base14** (WO29, lead 22 Dec) is T3-base13t + `maphold` (map corrections hold a place on a
/// landmark of its kind, else move it to the nearest).
pub fn trial3(name: &str) -> Option<String> {
    let extra = match name { "T3-base" => "", "T3-think" => "+clear", "T3-grownull" => "+grownull", "T3-shadow" => "+nopush+nocue",
        "T3-avoid" => "+fear", "T3-avoidnull" => "+fearnull", "T3-bfire" => "+bfire", "T3-bfast" => "+bfasting", "T3-all" => "+fear+bfire+bfasting",
        "T3-fast2" => "+fast2", "T3-all2" => "+fear+bfire+fast2",
        "T3-fast3" => "+fast3", "T3-all3" => "+fear+bfire+fast3", "T3-fast3mix" => "+fast3+fastmix",
        "T3-fast4" => "+fast4", "T3-all4" => "+fear+bfire+fast4", "T3-fast4mix" => "+fast4+fastmix",
        "T3-base2" => "+want2+hunters4", "T3-base3" => "+want2+hunters4+forage1+seen2+search2+huntcap+woodnear",
        "T3-base4" => "+want2+hunters4+forage1+seen2+search2+huntcap+woodnear+wander2+nuttell+herdtell+teach+found2",
        "T3-base5" => "+want2+hunters4+forage1+seen2+search2+huntcap+woodnear+wander2+nuttell+herdtell+teach+found2+wood2",
        "T3-base6" => "+want2+hunters4+forage1+seen2+search2+huntcap+woodnear+wander2+nuttell+herdtell+teach+found2+words2",
        "T3-base7" => "+want2+hunters4+forage1+seen2+search2+huntcap+woodnear+wander2+nuttell+herdtell+teach+found2+words2+store6+words3",
        "T3-base8" => "+want2+hunters4+forage1+seen2+search2+huntcap+woodnear+wander2+nuttell+herdtell+teach+found2+words2+store6+words3+store7",
        "T3-base9" => "+want2+hunters4+forage1+seen2+search2+huntcap+woodnear+wander2+nuttell+herdtell+teach+found2+words2+store6+words3+store7+made1",
        "T3-base10" => "+want2+hunters4+forage1+seen2+search2+huntcap+woodnear+wander2+nuttell+herdtell+teach+found2+words2+store6+words3+store7+made1+handover+senesce+fecund+unshield",
        "T3-base11" => "+want2+hunters4+forage1+seen2+search2+huntcap+woodnear+wander2+nuttell+herdtell+teach+found2+words2+store6+words3+store7+made1+handover+senesce+fecund+unshield+harm1",
        "T3-base12" => "+want2+hunters4+forage1+seen2+search2+huntcap+woodnear+wander2+nuttell+herdtell+teach+found2+words2+store6+words3+store7+made1+handover+senesce+fecund+unshield+harm1+harm2",
        "T3-base13" => "+want2+hunters4+forage1+seen2+search2+huntcap+woodnear+wander2+nuttell+herdtell+teach+found2+words2+store6+words3+store7+made1+handover+senesce+fecund+unshield+harm1+harm2+harm3",
        "T3-base13n" => "+want2+hunters4+forage1+seen2+search2+huntcap+woodnear+wander2+nuttell+herdtell+teach+found2+words2+store6+words3+store7+made1+handover+senesce+fecund+unshield+harm1+harm2+harm3+forage2",
        "T3-base13w" => "+want2+hunters4+forage1+seen2+search2+huntcap+woodnear+wander2+nuttell+herdtell+teach+found2+words2+store6+words3+store7+made1+handover+senesce+fecund+unshield+harm1+harm2+harm3+wood3",
        "T3-base13t" => "+want2+hunters4+forage1+seen2+search2+huntcap+woodnear+wander2+nuttell+herdtell+teach+found2+words2+store6+words3+store7+made1+handover+senesce+fecund+unshield+harm1+harm2+harm3+forage3",
        "T3-base14" => "+want2+hunters4+forage1+seen2+search2+huntcap+woodnear+wander2+nuttell+herdtell+teach+found2+words2+store6+words3+store7+made1+handover+senesce+fecund+unshield+harm1+harm2+harm3+forage3+maphold",
        "T3-base13tw" => "+want2+hunters4+forage1+seen2+search2+huntcap+woodnear+wander2+nuttell+herdtell+teach+found2+words2+store6+words3+store7+made1+handover+senesce+fecund+unshield+harm1+harm2+harm3+forage3+wood3",
        "T3-base13nw" => "+want2+hunters4+forage1+seen2+search2+huntcap+woodnear+wander2+nuttell+herdtell+teach+found2+words2+store6+words3+store7+made1+handover+senesce+fecund+unshield+harm1+harm2+harm3+forage2+wood3",
        "T3-aggr" => "+want2+hunters4+forage1+seen2+search2+huntcap+woodnear+wander2+nuttell+herdtell+teach+found2+words2+store6+words3+store7+made1+handover+senesce+fecund+unshield+harm1+harm2+harm3+aggr",
        "T3-aggrnull" => "+want2+hunters4+forage1+seen2+search2+huntcap+woodnear+wander2+nuttell+herdtell+teach+found2+words2+store6+words3+store7+made1+handover+senesce+fecund+unshield+harm1+harm2+harm3+aggrnull",
        "T3-aggrnorm0" => "+want2+hunters4+forage1+seen2+search2+huntcap+woodnear+wander2+nuttell+herdtell+teach+found2+words2+store6+words3+store7+made1+handover+senesce+fecund+unshield+harm1+harm2+harm3+aggrnorm0",
        "T3-base13c" => "+want2+hunters4+forage1+seen2+search2+huntcap+woodnear+wander2+nuttell+herdtell+teach+found2+words2+store6+words3+store7+made1+handover+senesce+fecund+unshield+harm1+harm2+harm3+larder8",
        "T3-base13s" => "+want2+hunters4+forage1+seen2+search2+huntcap+woodnear+wander2+nuttell+herdtell+teach+found2+words2+store6+words3+store7+made1+handover+senesce+fecund+unshield+harm1+harm2+harm3+stage2",
        "T3-base13k" => "+want2+hunters4+forage1+seen2+search2+huntcap+woodnear+wander2+nuttell+herdtell+teach+found2+words2+store6+words3+store7+made1+handover+senesce+fecund+unshield+harm1+harm2+harm3+near3",
        "T3-base13ck" => "+want2+hunters4+forage1+seen2+search2+huntcap+woodnear+wander2+nuttell+herdtell+teach+found2+words2+store6+words3+store7+made1+handover+senesce+fecund+unshield+harm1+harm2+harm3+larder8+near3",
        "T3-base13cs" => "+want2+hunters4+forage1+seen2+search2+huntcap+woodnear+wander2+nuttell+herdtell+teach+found2+words2+store6+words3+store7+made1+handover+senesce+fecund+unshield+harm1+harm2+harm3+larder8+stage2", _ => return None };
    Some(format!("{}{extra}", r12()))
}
/// The walking fix: the parts in the arm, `want2` (I look for what I want) and `hunters4` (an idle
/// hunter rests in the afternoon). T3-base2 is T3-base + these. `seen2` and `search2` walk less
/// still but starve people in their first spring (the walking fix's note): only T3-base3, with
/// `forage1`, uses them.
pub const WALK2: &str = "want2+hunters4";
/// Decision 22.11: the parts T3-base3 adds to T3-base2: the hungry-forage rule (`forage1`), the
/// two cuts to false searches it makes safe (`seen2`, `search2`), and the limits (`huntcap`,
/// `woodnear`).
pub const FORAGE1: &str = "forage1+seen2+search2+huntcap+woodnear";
/// The follow-ups to decision 22.11: the parts T3-base4 adds to T3-base3: wanderers walk to the
/// camp they know (`wander2`); nut trees by sight and telling at the hut (`nuttell`); herd grounds
/// told by an older hunter or seen (`herdtell`); children told their mother's places over
/// childhood, nothing copied at birth (`teach`); and founders' far knowledge from a founding walk
/// (`found2`).
pub const FOLLOW1: &str = "wander2+nuttell+herdtell+teach+found2";
/// The game's villagers (fv-showcase `camp::ARM`, and for life-soak's soak of them): the accepted arm
/// with foraging from hunger's two parts (`emptyfade`, `harmwalk`, on after the 5-seed year, store
/// `runs/windbody/`), a body that can't obey refusing at once (`refuse2`), and water and food
/// remembered from sight (`seenwater`, `seenfood`): the set that passed the lead's bar together over
/// 15 seeds for a year (store `runs/water-choice/`, 28 Dec). Change it only with a run of its own.
/// This was the game's arm until 29 Dec; tests of a part that is off in it use it.
pub const GAME_ARM_28DEC: &str = "T3-base13t+emptyfade+harmwalk+refuse2+seenwater+seenfood";
/// The game's villagers from 29 Dec to 1 Jan 2027 (lead notes 5kjr, 6nrq): the 28 Dec arm with true warmth
/// (`warm2`, which takes out the bridge's rule that walked sleepers under a roof), relief for cold and
/// loneliness (`rhwants`, `reliefcl`, `hearthname`), and a place learning what a need wants only
/// where it is (`wanthere`). Seeds 5-8, 150 days (store `runs/game-warmth/`): nights at home 13.8% to
/// 19.5%, hungry noons 1.34% to 1.49%, hours short of water 44.6% to 46.2% (over its bar of 1.5,
/// accepted), no sleeper's core under 35.5 °C, 3.7% slower.
pub const GAME_ARM_29DEC: &str = "T3-base13t+emptyfade+harmwalk+refuse2+seenwater+seenfood+warm2+rhwants+reliefcl+hearthname+wanthere";
/// The game's villagers on 1 Jan 2027 until the world's corrections (lead notes a8rr, 8hy0): the 29 Dec
/// arm (`GAME_ARM_29DEC`, the game's until then; tests of a part that is off in it use it) with sleep
/// in the mind (`nightmind`:
/// a body clock set by dusk, rest from drowsiness, the body's own exhaustion line). Seeds 1-3, a year
/// from 20 March, against the 29 Dec arm (store `runs/night-mind/turn-on.md`): about 7.9 h of sleep
/// a night in every month (11.1-11.4 h), hungry noons summed over the seeds 204 to 144,
/// sleepless adult nights 5 to 4, night deaths 3 to 3; wavering 6.4-8.5 % (6.9-9.6 %).
pub const GAME_ARM_1JAN: &str = "T3-base13t+emptyfade+harmwalk+refuse2+seenwater+seenfood+warm2+rhwants+reliefcl+hearthname+wanthere+nightmind";
/// The game's villagers since 2 Jan 2027 (lead notes 26ju, 8e3t, 9pay, dtk7, d5wt, 888y): the 1 Jan
/// arm (`GAME_ARM_1JAN`; tests of a part that is off in it use it) with a river drunk where you stand
/// in or beside it (`riverside`) and the mind's doubt of what it goes for that brings nothing
/// (`nogain`), in the truer world: fuel and dead wood wet from rain and air (`fuelwet`), dead wood
/// lying in woodland (`woodland`), and the weather station's hours with its 700 mm a year in place
/// of the old chain's 9,500 (`fvweather`). Seeds 1-3, a year from 20 March, with twins (store
/// `runs/stuck-drink/`), against the 1 Jan arm: nobody dies of thirst and the most anyone is short
/// is 5,968 ml (6,959); no drink is held an hour for nothing (11 on seed 1); hungry noons summed 144
/// to 103, thirsty noons 59 to 81. The three alone (`runs/world-corrections/`): no village dies
/// out, no sleeper's core under 35.5 °C, the busiest hour 9 % dearer, all of it more thinking;
/// saves load and run on the same. The two fixes' cost in time is not measured.
pub const GAME_ARM: &str = "T3-base13t+emptyfade+harmwalk+refuse2+seenwater+seenfood+warm2+rhwants+reliefcl+hearthname+wanthere+nightmind+riverside+nogain+fuelwet+woodland+fvweather";

/// A mode label's first part may name a combined mode: `R` (note 03), `R2` and `R2A` (note 04,
/// coarse and with the arousal schedule), `R3` (note 05, with the arousal schedule) and `R3C`
/// (R3 on the coarse tick); the rest is added as parts.
pub fn expand_mode(label: &str) -> String {
    let (head, rest) = label.split_once('+').unwrap_or((label, ""));
    let base = match head { "R" => R.to_string(), "R2" => format!("{R}+{FIXES4}"), "R2A" => format!("{R}+{FIXES4}+arousal2"), "R3" => r3(), "R3C" => r3_coarse(), "R4" => r4(), "R4C" => r4_coarse(), "R5" => r5(), "R5C" => r5_coarse(), "R6" => r6(), "R6C" => r6_coarse(), "R7" => r7(), "R7C" => r7_coarse(), "R7B" => r7b(), "R7BC" => r7b_coarse(), "R7D" => r7d(), "R7DC" => r7d_coarse(), "R8" => r8(), "R8C" => r8_coarse(), "R8B" => r8b(), "R8BC" => r8b_coarse(), "R9" => r9(), "R9C" => r9_coarse(), "R9B" => r9b(), "R9BC" => r9b_coarse(), "R10" => r10(), "R10C" => r10_coarse(), "R10B" => r10b(), "R10BC" => r10b_coarse(), "R11" => r11(), "R11C" => r11_coarse(), "R12" => r12(), "R12C" => r12_coarse(), t => match trial(t).or_else(|| trial2(t)).or_else(|| trial3(t)).or_else(|| super::vital::arm(t)) { Some(m) => m, None => return label.to_string() } };
    if rest.is_empty() { base } else { format!("{base}+{rest}") }
}

/// `seednight`: the weight of the seeded links from the evening and night to rest and the camp.
pub const NIGHT_SEED: i32 = 600;

/// The founding words of a village's things (the words every earlier stage used).
const WORDS: [u32; 4] = [STREAM, SPRING, ROCK, OAK];

impl Sim {
    pub fn build(spec: &Spec) -> Sim { Sim::build_made(spec, super::save::VERSION) }
    /// The run of `spec` as a build that wrote file version `ver` made it: before 6 without
    /// `herewalk`, before 7 without `plants4` (its places' stock set at build is the old one).
    pub fn build_made(spec: &Spec, ver: u32) -> Sim {
        let mut s = Setup::of(&spec.mode);
        if ver < 6 { s.bridge.here_walk = false; }
        if ver < 7 { s.sw.plants4 = false; }
        let seed = spec.seed;
        let mut w = World::build(seed, s.sw, s.map);
        let nv = w.terrain.villages.len().min(s.vcap).max(1);
        let mut sizes: Vec<usize> = (0..nv).map(|k| s.per.unwrap_or(15 + roll(seed, k as u64, 0, 0x5126, 16) as usize)).collect();
        let nw = s.wanderers.unwrap_or(nv / 2);
        // Founders: under 190 people, as when a look was a byte (242 slots); with more slots
        // (`cap<N>`, N > 242), as many fewer than N.
        let found_max = if s.cap > OLD_SLOTS { s.cap - (OLD_SLOTS - 190) } else { 190 };
        while sizes.iter().sum::<usize>() + nw > found_max { let k = (0..nv).max_by_key(|&k| (sizes[k], k)).unwrap(); sizes[k] -= 1; }
        let mut home = vec![];
        for k in 0..nv {
            let (hx, hy) = (w.places[w.huts[k].0].x, w.places[w.huts[k].0].y);
            for j in 0..sizes[k] {
                let (dx, dy) = (roll(seed, k as u64, j as u64, 0x5e1, 41) as i32 - 20, roll(seed, k as u64, j as u64, 0x5e2, 41) as i32 - 20);
                // (`ages`: the founder's place in its village, for its age.)
                if s.sw.ages { w.found_age = Some((j as u64, sizes[k] as u64)); }
                w.add_body(hx + dx, hy + dy, k as u8, false);
                home.push(k as u8);
            }
        }
        w.found_age = None;
        for j in 0..nw {
            let k = j % nv;
            let (hx, hy) = (w.places[w.huts[k].0].x, w.places[w.huts[k].0].y);
            w.add_body(hx + 15, hy - 15, k as u8, true);
            home.push(u8::MAX);
        }
        // Note 06 (`cap<N>`, with `births`): unborn person slots, founded as nobodies (a stranger to
        // everyone) and never alive until a child is born into one.
        let founders = w.bodies.len();
        if s.sw.births && s.cap > founders {
            assert!(s.cap <= MAX_SLOTS, "at most {MAX_SLOTS} person slots");
            let (hx, hy) = (w.places[w.huts[0].0].x, w.places[w.huts[0].0].y);
            for _ in founders..s.cap { let i = w.add_body(hx + 15, hy + 15, 0, true); w.bodies[i].alive = false; home.push(u8::MAX); }
        }
        w.fill_larders();
        let n = w.bodies.len();
        let faces: Vec<(u32, u32)> = (0..n).map(|i| (w.bodies[i].face, i as u32)).collect();
        let sp = crate::people::species::village_people_rh3(n, true, s.cfg.rhythms, crate::people::species::rh_links(s.cfg.rh_bare, s.cfg.rh_wants));
        let mut fv: Vec<(Vec<Vec<i32>>, Vec<Vec<i32>>)> = (0..nv).map(|k| feelings(village_seed(seed, k), sizes[k])).collect();
        let starts: Vec<usize> = (0..nv).map(|k| sizes[..k].iter().sum()).collect();
        if s.sw.ages && s.sw.births { found_kin(&mut w, &starts, &sizes, &mut fv); }
        let mut folk: Vec<Villager> = (0..n).map(|i| found(&w, &s, seed, i, i, &home, &starts, &sizes, &fv, &faces, &sp, None)).collect();
        for i in founders..n { home[i] = UNBORN; folk[i].mental.dead = true; }
        // (`teach`: a founding mother knows her children, as a mother knows a newborn.)
        if s.bridge.teach || s.bridge.words2 { for i in 0..founders { let c = w.ext3.carer.get(i).copied().unwrap_or(u32::MAX) as usize; if c < founders && !w.adult(i) && home[i] != u8::MAX { let d = forage::today(&folk[c]) as i32 - w.age(i); folk[c].ext11.kids.push((w.bodies[i].face, d, 0)); } } }
        // Water-carriers carry a skin (in a village that carries its water).
        if s.sw.wells != 0 { for i in 0..n { w.ext.skin[i] = folk[i].mental.ext.job == bridge::JOB_CARRIER; } }
        let meas = Measures { uses: vec![vec![]; n], bites: vec![0; n], meals: vec![0; n], drinks: vec![0; n], warm: vec![0; n], ate_last: vec![false; n], met: vec![], stranger_days: vec![0; n],
            trips: vec![0; n], visiting: vec![-1; n], fire_days: vec![0; n], pred_days: vec![0; n], cold_days: vec![0; n], today: vec![0; n], stranger_today: vec![false; n],
            flee_mind: vec![0; n], fed_g: vec![0; n], lit: vec![0; n], lit_failed: vec![0; n], day: w.day(),
            fed_meat_kj: if s.fedsplit { vec![0; n] } else { vec![] }, fed_water_ml: if s.fedsplit { vec![0; n] } else { vec![] } };
        // (`store3`: each village's nut trees near home.)
        let vtrees: Vec<Vec<(u64, usize)>> = if s.sw.store3 { (0..nv).map(|k| {
            let hut = &w.places[w.huts[k].0];
            let mut t: Vec<(u64, usize)> = (0..w.made0).filter(|&q| matches!(w.places[q].what, What::Plant(2)) && dist_m((w.places[q].x - hut.x) as i64, (w.places[q].y - hut.y) as i64) <= if s.sw.store4 { STORE4_TREES_M } else { STORE3_TREES_M }).map(|q| (w.places[q].key, q)).collect();
            t.sort_unstable(); t
        }).collect() } else { vec![] };
        let x8 = if s.sw.store3 { Ext8 { pool: vec![vec![]; nv], ver: vec![0; nv], day: u32::MAX } } else { Ext8::default() };
let mut sim = Sim { spec: spec.clone(), setup: s, w, folk, meas, home, cost: Cost::default(), sizes, gen: Gen::default(), x8, vtrees, x13: world::Ext13::default(), x16: Ext16::default(), x17: Ext17::default(), xf: ExtF::default(), xt: ExtT::default(), xw: ExtW::default(), xw3: ExtW3::default(), xs7: ExtS7::default(), xm1: ExtM1::default(), xwd3: ExtWd3::default(), xa: ExtA::default(), xl8: ExtL8::default(), xs2: ExtS2::default(), warm_places: (vec![], 0), measure_full: false, study: vec![], studies_on: false, walks: None };
        // (`nudge`: one body's start moved, nothing else.)
        if let Some((k, m)) = sim.setup.nudge { if k < sim.w.bodies.len() { sim.w.bodies[k].x += m; } }
        sim.studies_out();
        if !sim.setup.nostudy { sim.walks = Some(Box::default()); sim.w.walk_log = Some(vec![]); }
        sim
    }

    pub fn day(&self) -> u32 { ((self.w.t - world::START) / DAY_S) as u32 }
    /// Put the study counters back into the minds, where a checkpoint holds them (R4 S2).
    pub fn studies_in(&mut self) {
        for (i, v) in self.folk.iter_mut().enumerate() {
            if let Some(c) = v.p.s5.as_mut().and_then(|x| x.chains.as_mut()) { if c.study.is_none() { c.study = self.study.get_mut(i).and_then(|x| x.take()); } }
        }
    }
    /// Take the study counters out of the minds (R4 S2). With the recorder on (`record_studies`),
    /// the run keeps them, one per slot, and takes each night's choices from the minds after
    /// every tick; off (as built), or with `nostudy`, it keeps none and the minds pass on none.
    pub fn studies_out(&mut self) {
        if self.study.len() < self.folk.len() { self.study.resize_with(self.folk.len(), || None); }
        let keep = self.studies_on && !self.setup.nostudy;
        for (i, v) in self.folk.iter_mut().enumerate() {
            if let Some(c) = v.p.s5.as_mut().and_then(|x| x.chains.as_mut()) {
                let st = c.study.take();
                c.held_out = keep;
                if keep { if st.is_some() { self.study[i] = st; } else if self.study[i].is_none() { self.study[i] = Some(Box::default()); } }
            }
        }
    }
    /// Turn the study recorder on (for a tool that reads the counters): from now on each mind's
    /// nights are counted into `study`. Call it right after `build` (or a load) to count from
    /// there. It changes nothing a mind does and no hash; the run's saves then carry the counters.
    pub fn record_studies(&mut self) { self.studies_on = true; self.studies_out(); }
    /// After a tick: each mind's nights waiting for its study, into the study the run keeps (each
    /// slot's own, so the order of minds can't matter).
    fn take_studies(&mut self) {
        for (i, v) in self.folk.iter_mut().enumerate() {
            let Some(c) = v.p.s5.as_mut().and_then(|x| x.chains.as_mut()) else { continue };
            if c.out.is_empty() { continue; }
            for (night, s2, done) in std::mem::take(&mut c.out) {
                if let Some(st) = self.study.get_mut(i).and_then(|x| x.as_mut()) { st.absorb(&done, night, s2); }
            }
        }
    }
    /// Every death so far: (world day, `Cause::ix`, home village or `u8::MAX`). With `births`,
    /// from the log (slots are reused); otherwise from the bodies.
    pub fn deaths(&self) -> Vec<(u32, usize, u8)> {
        if self.setup.sw.births { return self.w.ext3.deaths.iter().map(|d| (d.day, d.cause as usize, d.village)).collect(); }
        self.w.bodies.iter().enumerate().filter_map(|(i, b)| b.died.map(|(d, c)| (d, c.ix(), self.home[i]))).collect()
    }
    pub fn people(&self) -> usize { self.folk.len() }

    /// One tick on `threads` threads, visiting people in `order` (a permutation).
    pub fn step(&mut self, threads: usize, order: &[usize]) {
        let t0 = std::time::Instant::now();
        // (Note 12, `open4`: at the first tick of winter the village knows its store is open.)
        if self.setup.sw.open4 && self.w.t % DAY_S < TICK && world::winter_season(self.w.doy()) && !world::winter_season(self.w.doy() - 1) { self.open_store(); }
        let n = self.folk.len();
        let w = &self.w;
        let feeds: Vec<(Feed, Vec<(Handle, super::sense::Felt, super::sense::Look)>, [u16; 4])> = par_map(n, threads, order, |i| feed::build(w, i));
        let mut fs: Vec<Feed> = Vec::with_capacity(n);
        for (i, (f, view, smelt)) in feeds.into_iter().enumerate() { feed::delivered(&mut self.w, i, view, smelt); fs.push(f); }
        if self.setup.sw.store3 { self.store3_tick(&fs); }
        let t1 = std::time::Instant::now();
        let mut cfg = self.setup.bridge;
        // (Note 17, `fast2`: the season percept, from the world's day of the year.)
        if self.setup.fast2 || self.setup.fast3 { cfg.fast_now = fast_season(self.w.doy(), self.setup.fast_from); }
        let alive: Vec<bool> = self.w.bodies.iter().map(|b| b.alive).collect();
        // (Note 18, `fast3`: what each body is seen doing: eating this tick (the world's outcomes, as
        // this tick's feed carries them), and fasting at its last think.)
        // (`forage1`: the same, for someone seen eating at a plant.)
        let social: Vec<u8> = if self.setup.fast3 || self.setup.bridge.forage1 { fs.iter().zip(&self.folk).zip(&alive).map(|((f, v), &a)| if !a { 0 } else {
            (f.outcomes.iter().any(|o| matches!(o, super::sense::Outcome::Ate { kj, .. } if *kj > 0)) as u8 * bridge::SOC_ATE) | (v.ext9.fasting as u8 * bridge::SOC_FASTING) }).collect() } else { vec![] };
        let (fsr, soc) = (&fs, &social);
        let c1 = if threads <= 1 { thread_cpu_ns() } else { 0 };
        let mut dos: Vec<Option<Do>> = par_mut(&mut self.folk, threads, order, |i, v| if alive[i] { bridge::step_with(v, &fsr[i], &cfg, soc) } else { None });
        if threads <= 1 { self.cost.minds_cpu += thread_cpu_ns().saturating_sub(c1); }
        // (Note 09, `refused`: walks held back this tick, counted with those the world refused.)
        if cfg.refused { for v in self.folk.iter_mut() { if std::mem::take(&mut v.ext5.held) { self.w.x9.held += 1; } } }
        // (Note 11, `floor3`: acts the action layer gave to a desperate floor's source.)
        if cfg.floor3 { for v in self.folk.iter_mut() { if std::mem::take(&mut v.ext6.fired) { self.w.x11.floor += 1; } } }
        // (`forage1`: the forage layer's measures, gathered.)
        if cfg.forage1 { for v in self.folk.iter_mut() { for (t, e) in self.xf.n.iter_mut().zip(v.ext10.ev.iter_mut()) { *t += std::mem::take(e) as u64; } } }
        // (The follow-ups' measures, gathered.)
        if self.setup.uses_teach() { for v in self.folk.iter_mut() { for (t, e) in self.xt.n.iter_mut().zip(v.ext11.ev.iter_mut()) { *t += std::mem::take(e) as u64; } } }
        // (`words2`'s measures, gathered.)
        if self.setup.bridge.words2 { for v in self.folk.iter_mut() { for (t, e) in self.xw.n.iter_mut().zip(v.ext12.ev.iter_mut()) { *t += std::mem::take(e) as u64; } } }
        if self.setup.bridge.words3 { for v in self.folk.iter_mut() { for (t, e) in self.xw3.n.iter_mut().zip(v.ext13.ev.iter_mut()) { *t += std::mem::take(e) as u64; } } }
        // (`store7`'s measures, gathered by job.)
        if self.setup.bridge.store7 { for v in self.folk.iter_mut() { let j = (v.mental.ext.job as usize).min(5); self.xs7.n[j] += std::mem::take(&mut v.ext14.ev) as u64; } }
        // (`made1`'s measures, gathered by job.)
        if self.setup.bridge.made1 { for v in self.folk.iter_mut() { let j = (v.mental.ext.job as usize).min(5); self.xm1.n[j] += std::mem::take(&mut v.ext15.ev) as u64; } }
        // (`wood3`'s measures, gathered.)
        if self.setup.bridge.wood3 { for v in self.folk.iter_mut() { for (t, e) in self.xwd3.n.iter_mut().zip(v.ext17.ev.iter_mut()) { *t += std::mem::take(e) as u64; } } }
        if self.setup.uses_aggr() { for v in self.folk.iter_mut() { for (t, e) in self.xa.n.iter_mut().zip(v.ext_aggr.ev.iter_mut()) { *t += std::mem::take(e) as u64; } } }
        // (`larder8`'s and `stage2`'s measures, gathered.)
        if self.setup.bridge.larder8 { for v in self.folk.iter_mut() { for (t, e) in self.xl8.n.iter_mut().zip(v.ext18.l8.iter_mut()) { *t += std::mem::take(e) as u64; } } }
        if self.setup.bridge.stage2 { for v in self.folk.iter_mut() { for (t, e) in self.xs2.n.iter_mut().zip(v.ext18.s2.iter_mut()) { *t += std::mem::take(e) as u64; } } }
        let t2 = std::time::Instant::now();
        for (i, d) in dos.iter().enumerate() { if let Some(Do { act: Act::Flee { .. }, .. }) = d { self.meas.flee_mind[i] += 1; } }
        let folk = &mut self.folk;
        self.w.step(&mut dos, &mut |i, d| bridge::reflex_with(&mut folk[i], d, &cfg));
        for (i, b) in self.w.bodies.iter().enumerate() { if !b.alive { self.folk[i].mental.dead = true; } }
        // (Note 12, `range9`: a child brought to food has its turn-back holds dropped.)
        if self.setup.sw.range9 { for (i, x) in self.w.fetched_now.iter_mut().enumerate() { if std::mem::take(x) { let e = &mut self.folk[i].ext5; e.refused.clear(); e.held = false; } } }
        if self.setup.sw.births { self.people_rules(); }
        let t3 = std::time::Instant::now();
        self.take_studies();
        if let Some(wk) = self.walks.as_mut() { let t = std::time::Instant::now(); let folk = &self.folk; let w = &self.w;
            // (A forage trip's walk: the body walking to the place the trip under way goes to, or
            // on a bearing to a told place not yet in the mind's map.)
            let foraging = |i: usize, v: &Villager| { let g = v.ext10.going; g != 0 && match w.bodies[i].act { Act::WalkTo(h) => h.0 == g, Act::Walk { .. } => forage::find_known(v, g).is_none(), _ => false } };
            wk.tick(&self.w, |i| folk.get(i).map_or((bridge::JOB_NONE, false), |v| (v.mental.ext.job, foraging(i, v))));
            // (`harm2`'s counts, a measure: taken from the villagers each tick.)
            if self.setup.bridge.harm2 { for v in self.folk.iter_mut() { wk.pulls(std::mem::take(&mut v.pm)); } }
            // (Wanderers' legs ended at their camp, a measure: taken from the villagers each tick.)
            for v in self.folk.iter_mut() { wk.legs(std::mem::take(&mut v.wl)); }
            self.cost.walks += t.elapsed().as_nanos() as u64; }
        self.measure(&fs);
        if self.setup.sw.hstats { self.hunger_stats(); }
        if self.setup.uses16() { self.evening_stats(); }
        if self.setup.uses17() { self.eating_stats(); }
        let t4 = std::time::Instant::now();
        self.cost.feeds += (t1 - t0).as_nanos() as u64; self.cost.minds += (t2 - t1).as_nanos() as u64; self.cost.world += (t3 - t2).as_nanos() as u64; self.cost.measures += (t4 - t3).as_nanos() as u64; self.cost.ticks += 1;
    }
    pub fn run_days(&mut self, days: u32, threads: usize) {
        let order: Vec<usize> = (0..self.folk.len()).collect();
        let ticks = days as u64 * DAY_S / TICK;
        for _ in 0..ticks { self.step(threads, &order); }
    }

    /// Note 14 (`hstats`, a measure): this tick's hunger exposure, by village (wanderers last):
    /// living people with felt hunger at `HUNGER_EXPOSED` or over, at `HUNGER_SEVERE` or over, and
    /// with less than `LEAN_H` hours of energy at rest (as `World::life_hours` counts it).
    fn hunger_stats(&mut self) {
        let nv = self.w.huts.len();
        let x = &mut self.x13.hungry;
        if x.len() < nv + 1 { x.resize(nv + 1, [0; 3]); }
        for i in 0..self.folk.len() {
            let b = &self.w.bodies[i];
            if !b.alive { continue; }
            let v = if b.wanderer { nv } else { (b.village as usize).min(nv) };
            let n = self.folk[i].mental.needs[1];
            let lean = (b.fed + b.fat).max(0) * 1000 < 95 * self.w.size(i).max(1) * world::LEAN_H * 3600;
            let e = &mut x[v];
            if n >= world::HUNGER_EXPOSED { e[0] += 1; }
            if n >= world::HUNGER_SEVERE { e[1] += 1; }
            if lean { e[2] += 1; }
        }
    }

    /// Note 16 (a measure): this tick, if it is evening by the light, each village's living
    /// villagers and those at their hut (`Ext16`).
    fn evening_stats(&mut self) {
        let sky = self.w.sky();
        let light = crate::people::api::Light { level: sky.level, east: sky.az < 2048 };
        if crate::people::api::tod_of(light) != crate::people::api::EVENING { return; }
        let nv = self.w.huts.len();
        let x = &mut self.x16.eve;
        if x.len() < nv { x.resize(nv, [0; 2]); }
        for (i, b) in self.w.bodies.iter().enumerate() {
            if !b.alive || b.wanderer || self.home[i] as usize >= nv { continue; }
            let v = self.home[i] as usize;
            let hut = &self.w.places[self.w.huts[v].0];
            x[v][0] += 1;
            if dist_m((hut.x - b.x) as i64, (hut.y - b.y) as i64) <= HUT_NEAR_M { x[v][1] += 1; }
        }
    }

    /// Note 17 (a measure): what each body ate this tick (the world's outcomes, before the next
    /// feed delivers them), by village and per person, by season and part of the day (`Ext17`).
    fn eating_stats(&mut self) {
        let sky = self.w.sky();
        let light = crate::people::api::Light { level: sky.level, east: sky.az < 2048 };
        let day = by_day(crate::people::api::tod_of(light)) as usize;
        let season = fast_season(self.w.doy(), self.setup.fast_from) as usize;
        let nv = self.w.huts.len();
        let x = &mut self.x17.ate;
        if x.len() < nv { x.resize(nv, [[0; 2]; 2]); }
        for (i, b) in self.w.bodies.iter().enumerate() {
            let kj: u64 = b.outcomes.iter().map(|o| if let super::sense::Outcome::Ate { kj, .. } = o { (*kj).max(0) as u64 } else { 0 }).sum();
            if kj == 0 { continue; }
            self.folk[i].ext8.ate[season][day] += kj;
            if b.wanderer || self.home[i] as usize >= nv { continue; }
            x[self.home[i] as usize][season][day] += kj;
        }
    }

    fn measure(&mut self, fs: &[Feed]) {
        // (Only huts and hearths count below, and made places are only ever appended, so the list
        // of them is brought up to date with the places made since the last tick.)
        {
            let (list, upto) = &mut self.warm_places;
            if *upto < self.w.made0 || *upto > self.w.places.len() { list.clear(); *upto = self.w.made0; }
            for k in *upto..self.w.places.len() { if matches!(self.w.places[k].what, What::Hearth(_) | What::Hut(_)) { list.push(k); } }
            *upto = self.w.places.len();
        }
        let all: Vec<usize>;
        let warm: &[usize] = if self.measure_full { all = (self.w.made0..self.w.places.len()).collect(); &all } else { &self.warm_places.0 };
        let w = &self.w;
        let m = &mut self.meas;
        let day = w.day();
        if day != m.day {
            for i in 0..m.today.len() {
                if m.today[i] & 1 != 0 { m.fire_days[i] += 1; }
                if m.today[i] & 2 != 0 { m.pred_days[i] += 1; }
                if m.today[i] & 4 != 0 { m.cold_days[i] += 1; }
                if m.stranger_today[i] { m.stranger_days[i] += 1; }
                m.today[i] = 0; m.stranger_today[i] = false;
            }
            m.day = day;
        }
        let mut new_met = vec![];
        for (i, f) in fs.iter().enumerate() {
            let b = &w.bodies[i];
            if !b.alive && b.died.is_some_and(|d| d.0 < day) { continue; }
            let use_ = |need: u8, h: u64, u: &mut Vec<(u8, u64, u32)>| match u.binary_search_by_key(&(need, h), |x| (x.0, x.1)) { Ok(k) => u[k].2 += 1, Err(k) => u.insert(k, (need, h, 1)) };
            let mut ate = false;
            for o in &f.outcomes {
                match *o {
                    Outcome::Ate { h, .. } => { m.bites[i] += 1; ate = true; use_(NEED_FOOD, h.0, &mut m.uses[i]); }
                    Outcome::Drank { h, ml } if ml > 0 => { m.drinks[i] += 1; use_(NEED_WATER, h.0, &mut m.uses[i]); }
                    Outcome::Fed { h, g } => {
                        // (`fedsplit`: meat into a larder and water into a store aren't wood.)
                        let into = if m.fed_meat_kj.is_empty() { None } else { match w.resolve(h) { Some(world::Target::Place(q)) => Some(w.places[q].what), _ => None } };
                        match into { Some(What::Larder(_)) => m.fed_meat_kj[i] += g as i64, Some(What::Store(_)) => m.fed_water_ml[i] += g as i64, _ => m.fed_g[i] += g as i64 }
                    }
                    Outcome::Lit { caught, .. } => if caught { m.lit[i] += 1 } else { m.lit_failed[i] += 1 },
                    _ => {}
                }
            }
            if ate && !m.ate_last[i] { m.meals[i] += 1; }
            m.ate_last[i] = ate;
            if f.danger_peak.heat >= 1_000 { m.today[i] |= 1; }
            if f.body.core_mc < 35_500 { m.today[i] |= 4; }
            for e in &f.events {
                if let super::sense::Sensed::Appeared { look, .. } = e {
                    if look.fangs { m.today[i] |= 2; }
                    if look.stuff == Stuff::Skin {
                        if let Ok(k) = self.folk[i].mental.faces.binary_search_by_key(&look.face, |x| x.0) {
                            let j = self.folk[i].mental.faces[k].1 as usize;
                            if self.home[j] != self.home[i] || self.home[i] == u8::MAX { m.stranger_today[i] = true; new_met.push((i as u32, j as u32)); }
                        }
                    }
                }
            }
            if !b.alive { continue; }
            // Warmth at a fire, shelter for the night.
            for &k in warm {
                let q = &w.places[k];
                let d = dist((q.x - b.x) as i64, (q.y - b.y) as i64);
                match q.what {
                    What::Hearth(_) if q.lit && Metres(d) < HEARTH_M => { m.warm[i] += 1; use_(NEED_WARMTH, q.key, &mut m.uses[i]); }
                    What::Hut(v) => {
                        if b.asleep && Metres(d) <= SHELTER_M { use_(NEED_SHELTER, q.key, &mut m.uses[i]); }
                        if self.home[i] != v && d <= 3_000 && m.visiting[i] != v as i32 { m.visiting[i] = v as i32; m.trips[i] += 1; }
                        if m.visiting[i] == v as i32 && d > 6_000 { m.visiting[i] = -1; }
                    }
                    _ => {}
                }
            }
        }
        new_met.sort_unstable(); new_met.dedup();
        for p in new_met { if let Err(k) = m.met.binary_search(&p) { m.met.insert(k, p); } }
    }

    pub fn state_hash(&self) -> u64 {
        let mut h = StateHasher::new(self.spec.seed);
        self.w.hash_into(&mut h);
        for v in &self.folk { v.state_hash().hash(&mut h); }
        self.meas.hash(&mut h);
        if self.setup.uses6() { self.gen.hash(&mut h); self.home.hash(&mut h); }
        if self.setup.uses8() { self.x8.hash(&mut h); }
        if self.setup.uses13() { 0xd3u8.hash(&mut h); self.x13.hash(&mut h); }
        if self.setup.uses16() { 0xd6u8.hash(&mut h); self.setup.bridge.fear.hash(&mut h); self.setup.bfire.hash(&mut h); self.setup.bfasting.hash(&mut h); self.x16.hash(&mut h); }
        if self.setup.uses17() { 0xd7u8.hash(&mut h); self.setup.fast_from.hash(&mut h); self.x17.hash(&mut h); }
        if self.setup.uses18() { 0xd8u8.hash(&mut h); self.setup.mix.hash(&mut h); }
        // (Note 19: `fast4`, only when on.)
        if self.setup.fast4 { 0xd9u8.hash(&mut h); }
        // (Note 11: `floor3`, a part of the action layer, is in the hash when on.)
        if self.setup.bridge.floor3 { 0xf3u8.hash(&mut h); }
        // (The walking fix: `hunters4`, a part of the hunting practice, when on; `seen2`, `search2`
        // and `want2` are in each mind's settings.)
        if self.setup.bridge.hunters4 { 0xe4u8.hash(&mut h); }
        // (Decision 22.11: `forage1` and its measures, `huntcap` and `woodnear`, each only when on.)
        if self.setup.uses_forage() { 0xf1u8.hash(&mut h); self.xf.hash(&mut h); }
        if self.setup.bridge.huntcap { 0xf2u8.hash(&mut h); }
        if self.setup.bridge.woodnear { 0xf4u8.hash(&mut h); }
        // (The follow-ups to decision 22.11, each only when on; their state only then.)
        if self.setup.bridge.wander2 { 0xf5u8.hash(&mut h); }
        if self.setup.bridge.nuttell { 0xf6u8.hash(&mut h); }
        if self.setup.bridge.herdtell { 0xf7u8.hash(&mut h); }
        if self.setup.bridge.teach { 0xf8u8.hash(&mut h); }
        if self.setup.found2 { 0xf9u8.hash(&mut h); }
        if self.setup.uses_teach() { 0xfau8.hash(&mut h); self.xt.hash(&mut h); }
        // (The wood rule, `wood2`, only when on.)
        if self.setup.bridge.wood2 { 0xfbu8.hash(&mut h); }
        // (Place words by showing, `words2`, only when on; its measures only then.)
        if self.setup.bridge.words2 { 0xfcu8.hash(&mut h); self.xw.hash(&mut h); }
        // (The store's order fix, `store6`, and place words corrected over showings, `words3`, each
        // only when on.)
        if self.setup.bridge.store6 { 0xfdu8.hash(&mut h); }
        if self.setup.bridge.words3 { 0xfeu8.hash(&mut h); self.xw3.hash(&mut h); }
        // (The store recruits, `store7`, only when on; its measures only then.)
        if self.setup.bridge.store7 { 0xffu8.hash(&mut h); self.xs7.hash(&mut h); }
        // (Made places stay known when empty, `made1`, only when on; its measures only then. The
        // one-byte tags are all taken, so its tag is two bytes.)
        if self.setup.bridge.made1 { 0x0100u16.hash(&mut h); self.xm1.hash(&mut h); }
        // (The walking fixes, each only when on: `forage2`, net-return foraging, adds no state;
        // `wood3`'s measures only with it.)
        if self.setup.bridge.forage2 { 0x0101u16.hash(&mut h); }
        if self.setup.bridge.wood3 { 0x0102u16.hash(&mut h); self.xwd3.hash(&mut h); }
        if self.setup.bridge.forage3 { 0x0103u16.hash(&mut h); }
        // (WO23's contests, only when on: the mode and the run's counts. Its tags are
        // 0x0120–0x012F, agreed with the brains worker.)
        if self.setup.uses_aggr() { 0x0120u16.hash(&mut h); self.setup.bridge.aggr.hash(&mut h); self.xa.hash(&mut h); }
        // (The child's larder and day stages, each only when on, with its measures.)
        if self.setup.bridge.larder8 { 0x0104u16.hash(&mut h); self.xl8.hash(&mut h); }
        if self.setup.bridge.stage2 { 0x0105u16.hash(&mut h); self.xs2.hash(&mut h); }
        // (`pilotweigh` 0x0140, `pilotmap` 0x0141; their state is each mind's `ext19`.)
        if self.setup.bridge.pilotweigh { 0x0140u16.hash(&mut h); }
        if self.setup.bridge.pilotmap { 0x0141u16.hash(&mut h); }
        // (Foraging from hunger, each only when on: `emptyfade` 0xd5 (its state is in the minds,
        // Mind tag 0xdb) and `harmwalk` 0xda, and `emptyfade`'s seed arms `efx2` 0xdd and `efhalf`
        // 0xe2. 0xd0-0xd4 are provisioning's, 0xd6-0xd9 the long sims', 0xdf night fades'.)
        if self.setup.emptyfade { 0xd5u8.hash(&mut h); }
        if self.setup.harmwalk { 0xdau8.hash(&mut h); }
        if self.setup.seenwater { 0x0147u16.hash(&mut h); }
        if self.setup.seenfood { 0x0149u16.hash(&mut h); }
        if self.setup.placefelt { 0x015bu16.hash(&mut h); }
        if self.setup.wanthere { 0x015eu16.hash(&mut h); }
        if self.setup.feltthings { 0x0163u16.hash(&mut h); }
        // (`debtsleep` 0x014c; its state is each villager's `ext20`, 0x014d.)
        if self.setup.bridge.debt_sleep { 0x014cu16.hash(&mut h); }
        // (`nightmind` 0x0174; its state is each villager's `ext20`, as `debtsleep`'s; the minds'
        // `goal_context` 0x0175.)
        if self.setup.bridge.night_mind { 0x0174u16.hash(&mut h); }
        // (`relief2` 0x0154; its state is each villager's `ext21`, 0x0155. 0x0150-0x0151 were
        // `relief`'s, retired.)
        if self.setup.bridge.relief { 0x0154u16.hash(&mut h); }
        // (`foresee` 0x0158; its state is each villager's `ext22`, 0x0159.)
        if self.setup.bridge.foresee { 0x0158u16.hash(&mut h); }
        // (`foresee2` 0x0166; its state is each villager's `ext25`, 0x0165.)
        if self.setup.bridge.foresee2 { 0x0166u16.hash(&mut h); }
        // (`nudge` 0x016c, then the body and metres.)
        if let Some(n) = self.setup.nudge { 0x016cu16.hash(&mut h); n.hash(&mut h); }
        // (`wayback` 0x016a; its state is each villager's `ext26`, 0x016b.)
        if self.setup.bridge.wayback { 0x016au16.hash(&mut h); }
        // (`reliefcl` 0x0157, then the mask.)
        if self.setup.bridge.relief_only != 0 { 0x0157u16.hash(&mut h); self.setup.bridge.relief_only.hash(&mut h); }
        // (`hearthname` 0x0153.)
        if self.setup.bridge.hearth_name { 0x0153u16.hash(&mut h); }
        // (`firechoice` 0x0160; its state is each villager's `ext23`, 0x0161.)
        if self.setup.bridge.fire_choice { 0x0160u16.hash(&mut h); }
        // (`herewalk` 0x014e.)
        if self.setup.bridge.here_walk { 0x014eu16.hash(&mut h); }
        if self.setup.efx2 { 0xddu8.hash(&mut h); }
        if self.setup.efhalf { 0xe2u8.hash(&mut h); }
        // (Founders' knowledge, `foundwater`, 0xf0.)
        if self.setup.foundwater { 0xf0u8.hash(&mut h); }
        // (`walkcell`, only when on; no state. Its tag, 0xed, as the store's
        // `research/mind-lab/tags.md` lists it.)
        if self.setup.walkcell { 0xedu8.hash(&mut h); }
        // (`sightempty` 0xef: its state, each note's weight, is in the minds, under the same tag.)
        if self.setup.sightempty { 0xefu8.hash(&mut h); }
        h.finish()
    }
}

/// Person slots at most (`cap<N>`). A look's kind is two bytes (`mind::KindIx`,
/// `people::world::person_kind`: 12 + slot, and one more from slot 243, past `bridge::NO_KIND`), so
/// slots 0-241 keep the kinds they had when it was a byte (and that cap, 242, was the limit). 500
/// is what a run can afford: at 500 people a tick costs about 4.5 times what it does at 242
/// (wip/twobyte-id). (The village's gossip "about" is still a byte, but the stand-in world never
/// gossips.)
pub const MAX_SLOTS: usize = 500;
/// The old limit, which every named mode still uses (`cap242`).
pub const OLD_SLOTS: usize = 242;

impl Sim {
    /// Note 06 (`births`): once a tick, the deaths into the log; once a day, children who come of
    /// age take a job, and the day's births (a child's mind is founded from its village's know-how
    /// and its mother's beliefs; everyone else's memory of the slot is cleared).
    fn people_rules(&mut self) {
        for i in 0..self.w.bodies.len() {
            let b = &self.w.bodies[i];
            if b.alive || self.w.ext3.logged[i] { continue; }
            let Some((d, c)) = b.died else { continue };
            let age = d as i32 - self.w.ext3.born[i];
            let r = world::DeathRec { day: d, uid: self.w.ext3.uid[i], slot: i as u32, cause: c.ix() as u8, age, village: if b.wanderer { u8::MAX } else { b.village } };
            self.w.ext3.deaths.push(r); self.w.ext3.logged[i] = true;
            // (`birth24`: an infant's death ends its mother's birth gap sooner.)
            self.w.infant_died(self.w.ext3.mother[i], d, age);
            // (`wstats`: where and how.)
            if self.w.sw.wstats {
                let b = &self.w.bodies[i];
                let hut = &self.w.places[self.w.huts[(b.village as usize).min(self.w.huts.len() - 1)].0];
                let at = world::DeathAt { dist_m: dist((b.x - hut.x) as i64, (b.y - hut.y) as i64) as i32, wet: b.wet, asleep: b.asleep, fat_mj: (b.fat / 1_000_000) as i32 };
                self.w.ext4.died_at.push(at);
            }
        }
        let day = self.w.day();
        if day == self.w.ext3.day_done { return; }
        self.w.ext3.day_done = day;
        for i in 0..self.w.bodies.len() {
            if self.w.bodies[i].alive && self.folk[i].mental.ext.job == bridge::JOB_CHILD && self.w.adult(i) { self.come_of_age(i); }
        }
        for m in self.w.births_due() {
            // (`blocked2`: a birth with no free slot is her birth lost: she waits `BIRTH_GAP` as after
            // a birth, so `blocked` counts births lost, not every day's draw.)
            let Some(slot) = self.w.free_slot() else { self.w.ext3.blocked += 1; if self.w.sw.blocked2 { self.w.ext3.last_birth[m] = day as i32; } continue };
            self.birth(m, slot);
        }
    }

    /// A child comes of age: a job, by what its village is short of against the founding mix
    /// (seeded know-how its village teaches: a hunter learns where the home herd keeps, a
    /// water-carrier gets a skin).
    fn come_of_age(&mut self, i: usize) {
        let s = &self.setup;
        let v = self.w.bodies[i].village as usize;
        let carries = s.sw.wells != 0 && !world::village_well(self.spec.seed, s.sw.wells, v);
        let mix: [u8; 5] = if carries { [bridge::JOB_CARRIER, bridge::JOB_WOOD, bridge::JOB_FIRE, bridge::JOB_HUNTER, bridge::JOB_CARRIER] } else { [bridge::JOB_HUNTER, bridge::JOB_WOOD, bridge::JOB_FIRE, bridge::JOB_HUNTER, bridge::JOB_NONE] };
        let job = if !s.know.jobs { bridge::JOB_NONE } else {
            let have = |j: u8| (0..self.folk.len()).filter(|&k| k != i && self.w.bodies[k].alive && self.home[k] == v as u8 && self.folk[k].mental.ext.job == j).count() as i64;
            let want = |j: u8| mix.iter().filter(|&&x| x == j).count() as i64;
            let mut jobs: Vec<u8> = mix.to_vec(); jobs.sort_unstable(); jobs.dedup();
            *jobs.iter().min_by_key(|&&j| (have(j) * 1000 / want(j), j)).unwrap()
        };
        self.folk[i].mental.ext.job = job;
        if s.sw.wells != 0 { self.w.ext.skin[i] = job == bridge::JOB_CARRIER; }
        // (`herdtell`: none read from the world; an older hunter tells them, or the herd is seen,
        // `wild::teach`.)
        if s.bridge.hunters && job == bridge::JOB_HUNTER && s.bridge.herdtell { self.folk[i].ext2.grounds = vec![]; self.folk[i].ext11.gsrc = vec![]; }
        else if s.bridge.hunters && job == bridge::JOB_HUNTER {
            let (hut, _) = self.w.huts[v];
            let o = (self.w.places[hut].x, self.w.places[hut].y);
            let herd = (0..self.w.herds.len()).min_by_key(|&q| (dist((self.w.herds[q].winter.0 - o.0) as i64, (self.w.herds[q].winter.1 - o.1) as i64), q)).unwrap();
            let (hd, pace) = (&self.w.herds[herd], self.w.bodies[i].pace);
            self.folk[i].ext2.grounds = vec![mental(o, pace, hd.winter.0, hd.winter.1), mental(o, pace, hd.summer.0, hd.summer.1)];
        }
    }

    /// A birth into a free slot.
    fn birth(&mut self, mother: usize, slot: usize) {
        let seed = self.spec.seed;
        let old_face = self.w.bodies[slot].face;
        let uid = self.w.give_birth(mother, slot);
        let v = self.w.bodies[mother].village;
        self.home[slot] = v;
        let n = self.folk.len();
        // The child's feelings: its mother's for everyone of its village, a stranger's for the rest.
        let mp = &self.folk[mother].p;
        let (mut warm, mut trust) = (vec![0; n], vec![500; n]);
        for j in 0..n {
            if j == slot { warm[j] = 0; trust[j] = 0; }
            else if j == mother { warm[j] = KIN_WARM; trust[j] = KIN_TRUST; }
            else if self.home[j] == v { warm[j] = mp.rel[j].base_w; trust[j] = mp.rel[j].base_t; }
        }
        let over = Over { warm, trust, job: bridge::JOB_CHILD };
        let faces: Vec<(u32, u32)> = (0..n).map(|j| (self.w.bodies[j].face, j as u32)).collect();
        let sp = crate::people::species::village_people_rh3(n, true, self.setup.cfg.rhythms, crate::people::species::rh_links(self.setup.cfg.rh_bare, self.setup.cfg.rh_wants));
        let mut child = found(&self.w, &self.setup, seed, slot, uid as usize, &self.home, &[], &self.sizes, &[], &faces, &sp, Some(&over));
        // (`teach`: her general beliefs only; her places are told over the child's childhood.)
        if self.setup.bridge.teach { inherit_links(&mut child, &self.folk[mother]); } else { inherit(&mut child, &self.folk[mother], self.w.bodies[slot].pace, self.w.bodies[mother].pace); }
        // (Note 16: and her seeded beliefs' links, as they stand in her mind now.)
        if self.setup.bfire || self.setup.bfasting { inherit_beliefs(&mut child, &self.folk[mother], self.setup.bfire, self.setup.bfasting); }
        // (WO23: a newborn is raised among its mother's norms about fighting.)
        if self.setup.uses_aggr() { super::conflict::inherit(&mut child, &self.folk[mother]); }
        // (Note 17: and belief-fast2's, likewise.)
        if self.setup.fast2 { let cl = bridge::fast2_links(&child.p); copy_links(&mut child, &self.folk[mother], &bridge::fast2_links(&self.folk[mother].p), &cl); }
        // (Note 18: and belief-fast3's; the child holds it by origin if she holds it now.)
        if self.setup.fast3 {
            let cl = bridge::fast3_links(&child.p);
            copy_links(&mut child, &self.folk[mother], &bridge::fast3_links(&self.folk[mother].p), &cl);
            child.ext9.held = bridge::fast3_holds(&self.folk[mother].p);
        }
        let (gl, gp) = belief_gap(&child, &self.folk[mother]);
        if let Some(r) = self.w.ext3.births.last_mut() { r.gap_links = gl; r.gap_places = gp; }
        self.folk[slot] = child;
        // (`teach`, `words2`: she knows her child.)
        if self.setup.bridge.teach || self.setup.bridge.words2 { let d = forage::today(&self.folk[mother]) as i32; let face = self.w.bodies[slot].face; self.folk[mother].ext11.kids.push((face, d, 0)); }
        // (Its study: a new one, held outside it as the others are.)
        if let Some(x) = self.study.get_mut(slot) { *x = None; }
        let keep = self.studies_on && !self.setup.nostudy;
        if let Some(c) = self.folk[slot].p.s5.as_mut().and_then(|x| x.chains.as_mut()) { let st = c.study.take(); c.held_out = keep; if keep && slot < self.study.len() { self.study[slot] = st; } }
        // Everyone else forgets whoever had the slot, and knows the newborn's face: its village
        // as one of their own (as warmly as they feel towards its mother), the rest as a stranger.
        let new_face = self.w.bodies[slot].face;
        for k in 0..n {
            if k == slot || !self.w.bodies[k].alive { continue; }
            let (w0, t0) = if k == mother { (KIN_WARM, KIN_TRUST) } else if self.home[k] == v { (self.folk[k].p.rel[mother].base_w, KIN_TRUST * 3 / 4) } else { (0, 500) };
            forget(&mut self.folk[k], slot, old_face, new_face, w0, t0, self.home[k] == v);
            if self.setup.uses_aggr() { super::conflict::forget(&mut self.folk[k], slot); }
            // (`kin2`: and what it expected of the slot's last owner at places, and its sightings of
            // the body.)
            if self.setup.sw.kin2 { forget_more(&mut self.folk[k], slot, old_face); }
        }
        // The slot's measures start afresh (what they held is kept in the totals).
        let m = &mut self.meas;
        let g = &mut self.gen.retired;
        g[0] += m.meals[slot] as u64; g[1] += m.drinks[slot] as u64; g[2] += m.warm[slot] as u64; g[3] += m.trips[slot] as u64; g[4] += m.bites[slot] as u64;
        let before = m.met.len();
        m.met.retain(|p| p.0 as usize != slot && p.1 as usize != slot);
        g[5] += (before - m.met.len()) as u64;
        m.uses[slot].clear();
        for x in [&mut m.bites, &mut m.meals, &mut m.drinks, &mut m.warm, &mut m.stranger_days, &mut m.trips, &mut m.fire_days, &mut m.pred_days, &mut m.cold_days, &mut m.flee_mind, &mut m.lit, &mut m.lit_failed] { x[slot] = 0; }
        m.ate_last[slot] = false; m.visiting[slot] = -1; m.today[slot] = 0; m.stranger_today[slot] = false; m.fed_g[slot] = 0;
        if !m.fed_meat_kj.is_empty() { m.fed_meat_kj[slot] = 0; m.fed_water_ml[slot] = 0; }
    }
}

impl Sim {
    /// Note 08 (`store3`, a hand-written practice, 12.39: villagers tell each other where the nuts
    /// are), each tick before minds think: every judged sighting (close enough to make out nuts)
    /// of one of its village's nut trees by anyone of the village goes into the village's
    /// knowledge; each villager's copy (`bridge::MentalExt4`) is renewed when that changes and
    /// once a day: the trees seen in the last `TOLD_DAYS` days with their nuts then and where
    /// they are in its map, the village's goal by its size, and whether it joins the store (in a
    /// village without a well).
    fn store3_tick(&mut self, fs: &[Feed]) {
        let day = self.w.day();
        let nv = self.vtrees.len();
        for (i, f) in fs.iter().enumerate() {
            let v = self.home[i] as usize;
            if v >= nv || !self.w.bodies[i].alive { continue; }
            for e in &f.events {
                let (h, look) = match e { super::sense::Sensed::Appeared { h, look, .. } | super::sense::Sensed::Changed { h, look } => (*h, *look), _ => continue };
                let (Some(fr), Stuff::Leaf, 3) = (look.fruit, look.stuff, look.size) else { continue };
                if self.vtrees[v].binary_search_by_key(&h.0, |x| x.0).is_err() { continue; }
                let p = &mut self.x8.pool[v];
                match p.binary_search_by_key(&h.0, |x| x.0) {
                    Ok(q) => if (p[q].1, p[q].2) != (fr, day) { p[q] = (h.0, fr, day); self.x8.ver[v] += 1; },
                    Err(q) => { p.insert(q, (h.0, fr, day)); self.x8.ver[v] += 1; }
                }
            }
        }
        let daily = self.x8.day != day;
        let mut alive = vec![0i32; nv];
        for i in 0..self.folk.len() { if self.w.bodies[i].alive && (self.home[i] as usize) < nv { alive[self.home[i] as usize] += 1; } }
        for i in 0..self.folk.len() {
            let v = self.home[i] as usize;
            if v >= nv || !self.w.bodies[i].alive { continue; }
            if !daily && self.folk[i].ext4.ver == self.x8.ver[v] { continue; }
            // (`nuttell`: the pool isn't read; a villager's list is its own news, `wild::teach`.)
            if self.setup.bridge.nuttell {
                let joins = self.setup.sw.store4 || (self.setup.sw.wells != 0 && !world::village_well(self.spec.seed, self.setup.sw.wells, v));
                let x = &mut self.folk[i].ext4;
                x.goal = alive[v] * if self.setup.sw.store4 { STORE4_PER } else { STORE3_PER }; x.joins = joins; x.ver = self.x8.ver[v];
                continue;
            }
            let (hut, _) = self.w.huts[v];
            let o = (self.w.places[hut].x, self.w.places[hut].y);
            let pace = self.w.bodies[i].pace;
            let told: Vec<(super::sense::Handle, u16, i64, i64)> = self.x8.pool[v].iter().filter(|e| e.2 + bridge::TOLD_DAYS >= day).map(|e| {
                let q = self.vtrees[v][self.vtrees[v].binary_search_by_key(&e.0, |x| x.0).unwrap()].1;
                let (x, y) = mental(o, pace, self.w.places[q].x, self.w.places[q].y);
                (super::sense::Handle(e.0), e.1, x, y)
            }).collect();
            // (`store4`: hunters join the store in every village.)
            let joins = self.setup.sw.store4 || (self.setup.sw.wells != 0 && !world::village_well(self.spec.seed, self.setup.sw.wells, v));
            let x = &mut self.folk[i].ext4;
            x.told = told; x.goal = alive[v] * if self.setup.sw.store4 { STORE4_PER } else { STORE3_PER }; x.joins = joins; x.ver = self.x8.ver[v];
        }
        self.x8.day = day;
    }
}

impl Sim {
    /// Note 12 (`open4`, a labelled world practice: the village knows its store is open): each
    /// living villager's found-empty notes (`Mind::found_empty`) on its own larder, as the mind
    /// places it (the larder its founding named, `BUSH0`: a note of its kind within a cell of it),
    /// are cleared. Nothing else in the mind is touched.
    pub fn open_store(&mut self) {
        for i in 0..self.folk.len() {
            if !self.w.bodies[i].alive || self.w.bodies[i].wanderer || self.home[i] as usize >= self.w.huts.len() { continue; }
            let v = &mut self.folk[i];
            let Some(k) = v.mental.known.iter().find(|k| k.fixed && k.look.stuff == super::sense::Stuff::Leaf && k.look.size == 1 && k.id == crate::village::runs::BUSH0) else { continue };
            let (kind, cx, cy) = (k.kind, bridge::cell(k.x), bridge::cell(k.y));
            let n0 = v.p.m.found_empty.len();
            v.p.m.drop_empty_near(kind, cx, cy, false);
            self.w.x12.opened += (n0 - v.p.m.found_empty.len()) as u64;
        }
    }
}

/// Note 08 (`ages`): founding children's kin. Each founder under 16 gets a mother of its village:
/// a woman who was 16 to 42 at its birth, preferring one with no other child within two years
/// of it, then one with fewer children, then one nearest 26 at its birth (with none such, any
/// adult woman of the village, then any adult). She carries it while it is small, her last birth
/// is her youngest child's, and the two feel towards each other as a newborn and its mother do.
fn found_kin(w: &mut World, starts: &[usize], sizes: &[usize], fv: &mut [(Vec<Vec<i32>>, Vec<Vec<i32>>)]) {
    const Y: i32 = 365;
    for (k, (&st, &n)) in starts.iter().zip(sizes.iter()).enumerate() {
        let age: Vec<i32> = (st..st + n).map(|i| w.age(i)).collect();
        let mut kids: Vec<Vec<i32>> = vec![vec![]; n];
        for c in 0..n {
            if age[c] >= 16 * Y { continue; }
            let woman = |m: usize| m != c && w.ext3.female[st + m] && age[m] >= 16 * Y;
            let fits = |m: usize| (16 * Y..=42 * Y).contains(&(age[m] - age[c]));
            let pick = (0..n).filter(|&m| woman(m) && fits(m)).min_by_key(|&m| (kids[m].iter().any(|&a| (a - age[c]).abs() < 2 * Y), kids[m].len(), (age[m] - age[c] - 26 * Y).abs(), m))
                .or_else(|| (0..n).filter(|&m| woman(m)).min_by_key(|&m| (kids[m].len(), m)))
                .or_else(|| (0..n).filter(|&m| m != c && age[m] >= 16 * Y).min_by_key(|&m| (kids[m].len(), m)));
            let Some(m) = pick else { continue };
            kids[m].push(age[c]);
            let x = &mut w.ext3;
            x.mother[st + c] = x.uid[st + m]; x.carer[st + c] = (st + m) as u32;
            x.last_birth[st + m] = if kids[m].len() == 1 { -age[c] } else { x.last_birth[st + m].max(-age[c]) };
            fv[k].0[c][m] = KIN_WARM; fv[k].1[c][m] = KIN_TRUST; fv[k].0[m][c] = KIN_WARM; fv[k].1[m][c] = KIN_TRUST;
        }
    }
}

/// Note 06: a mother's and child's feelings for each other (warmth, trust).
pub const KIN_WARM: i32 = 600;
pub const KIN_TRUST: i32 = 800;

/// Note 06: a child's mind takes a copy of its mother's beliefs. **General beliefs**: the strengths
/// and valences of every species-level link and the valence of every species-level node as her
/// mind holds them now (what she was seeded with, as it has drifted). **Places**: every water,
/// food and camp place she knows that the child's founding didn't give it, where she believes it
/// is (in the child's own felt frame), expecting what she expects there. Not passed down: her
/// habits, episodes, feelings about places, notes of empty sources, and what she knows of people.
pub fn inherit(child: &mut Villager, mother: &Villager, child_pace: i32, mother_pace: i32) {
    inherit_links(child, mother);
    inherit_places(child, mother, child_pace, mother_pace);
}
/// `inherit`'s general beliefs.
pub fn inherit_links(child: &mut Villager, mother: &Villager) {
    let (cm, mm) = (&mut child.p.m.store, &mother.p.m.store);
    let mut keys: Vec<u64> = mm.ov.slow.keys.iter().chain(cm.ov.slow.keys.iter()).copied().collect();
    keys.sort_unstable(); keys.dedup();
    for k in keys { let w = mm.slow(k); cm.set_slow(k, w); }
    let mut keys: Vec<u64> = mm.ov.lval.keys.iter().chain(cm.ov.lval.keys.iter()).copied().collect();
    keys.sort_unstable(); keys.dedup();
    for k in keys { let lv = mm.link(k).lval; cm.set_lval(k, lv); }
    for n in 0..mm.base.len() as u32 { let v = mm.ov.val[n as usize]; if cm.ov.val[n as usize] != v { cm.set_val(n, v); } }
}
/// `inherit`'s places.
pub fn inherit_places(child: &mut Villager, mother: &Villager, child_pace: i32, mother_pace: i32) {
    // Places.
    let conv = |x: i64| ORIGIN * CELL + (x - ORIGIN * CELL) * mother_pace as i64 / child_pace as i64;
    let kinds = [Kind::Water, Kind::Berry, Kind::Hut];
    let mut add: Vec<(Handle, i32, i32, Kind, i16)> = vec![];
    for kn in &mother.mental.known {
        let Some(&kd) = kinds.iter().find(|k| k.k() == kn.kind) else { continue };
        if !kn.fixed || child.mental.known.binary_search_by_key(&kn.h, |k| k.h).is_ok() { continue; }
        let (mx, my) = (bridge::cell(kn.x), bridge::cell(kn.y));
        let ex = mother.p.m.place_index_at(mx, my).map_or(900, |pi| mother.p.m.expect[pi][key(kd.k(), false)]);
        add.push((kn.h, bridge::cell(conv(kn.x)), bridge::cell(conv(kn.y)), kd, ex));
    }
    for (h, x, y, kd, ex) in add { add_far(&mut child.p, &mut child.mental, h, x, y, kd, ex); }
}

/// Note 16 (12.46): a child takes its mother's seeded beliefs' links as her mind holds them now
/// (strength and valence; one she has let go isn't passed on). They are links of its own, to
/// strengthen or fade as hers did.
pub fn inherit_beliefs(child: &mut Villager, mother: &Villager, fire: bool, fast: bool) {
    let (ml, cl) = (bridge::belief_links(&mother.p, fire, fast), bridge::belief_links(&child.p, fire, fast));
    copy_links(child, mother, &ml, &cl);
}
/// Note 17: a child takes these links of its mother's (`ml`, the same links in its own mind `cl`)
/// as her mind holds them now (strength and valence; one she has let go isn't passed on).
pub fn copy_links(child: &mut Villager, mother: &Villager, ml: &[(u32, u32, u8)], cl: &[(u32, u32, u8)]) {
    for (&(u, v, ty), &(cu, cv, cty)) in ml.iter().zip(cl.iter()) {
        let Some(k) = mother.p.m.store.find(u, v, ty) else { continue };
        let l = mother.p.m.store.link(k);
        if l.slow <= 0 { continue; }
        let cs = &mut child.p.m.store;
        match cs.find(cu, cv, cty) { Some(ck) => { cs.set_slow(ck, l.slow); cs.set_lval(ck, l.lval); } None => { cs.add_link(cu, cv, cty, l.slow as i32, l.lval as i32); } }
    }
}

/// Note 06: how far two minds' beliefs are apart: their species-level link strengths (the mean
/// difference, per mille, over links either has moved from its seed) and the water, food and
/// camp places they know (per mille of all those either knows that only one knows).
pub fn belief_gap(a: &Villager, b: &Villager) -> (i32, i32) {
    let (sa, sb) = (&a.p.m.store, &b.p.m.store);
    let mut keys: Vec<u64> = sa.ov.slow.keys.iter().chain(sb.ov.slow.keys.iter()).copied().collect();
    keys.sort_unstable(); keys.dedup();
    let links = if keys.is_empty() { 0 } else { (keys.iter().map(|&k| (sa.slow(k) as i64 - sb.slow(k) as i64).abs()).sum::<i64>() / keys.len() as i64) as i32 };
    let set = |v: &Villager| -> Vec<Handle> { v.mental.known.iter().filter(|k| k.fixed && [Kind::Water.k(), Kind::Berry.k(), Kind::Hut.k()].contains(&k.kind)).map(|k| k.h).collect() };
    let (pa, pb) = (set(a), set(b));
    let both = pa.iter().filter(|h| pb.binary_search(h).is_ok()).count();
    let union = pa.len() + pb.len() - both;
    let places = if union == 0 { 0 } else { (1000 - both * 1000 / union) as i32 };
    (links, places)
}

/// Note 06: forget whoever had slot `j` (a newborn has it now): feelings back to a baseline,
/// unseen, no sightings, no model of them; the newborn's face known as `j`. (Links the mind learnt
/// to or from its node for `j` are kept: they now attach to the newborn. A known shortcut.)
fn forget(v: &mut Villager, j: usize, old_face: u32, new_face: u32, warm: i32, trust: i32, _kin: bool) {
    let f = &mut v.mental.faces;
    f.retain(|x| !(x.0 == old_face && x.1 as usize == j));
    match f.binary_search(&(new_face, j as u32)) { Ok(_) => {}, Err(k) => f.insert(k, (new_face, j as u32)) }
    let p = &mut v.p;
    if p.pnode.get(j).is_some_and(|&n| n != u32::MAX) {
        p.set_base(j, Some(warm), Some(trust));
        unseen(p, j);
        p.seen_d[j] = -1;
        let node = p.pnode[j];
        if let Some(s5) = p.s5.as_mut() {
            s5.models.reset(j);
            if let Some(t) = s5.told.get_mut(j) { *t = (i32::MIN, 0); }
            if let Some(w) = s5.wondered.get_mut(j) { *w = false; }
            if let Some(e) = s5.ev_about.get_mut(j) { *e = [0; 5]; }
            if let Some(fl) = s5.flu.get_mut(j) { *fl = Default::default(); }
            s5.ents.list.retain(|e| e.node != node);
        }
    }
    if let Some(q) = v.scene.people.get_mut(j) { q.away = true; q.asleep = false; }
}

/// Note 07 (`kin2`): forget, too, the expectations at every place of seeing the slot's last owner
/// (its kind is the slot's), and what I knew of its body (a sighting by its face). Links the mind
/// learnt to or from its node for the slot are still kept (a known shortcut: removing them would
/// renumber link keys held elsewhere in the mind).
fn forget_more(v: &mut Villager, j: usize, old_face: u32) {
    let kind = pw::person_kind(j);
    for e in v.p.m.expect.iter_mut() {
        for a in [false, true] { let k = key(kind, a); if k < e.len() { e.set(k, 0); } }
    }
    v.mental.known.retain(|k| !(k.look.stuff == Stuff::Skin && k.look.face == old_face));
}

/// Map `f` over 0..n on `threads` threads in `order`; results in index order.
pub fn par_map<T: Send + Default, F: Fn(usize) -> T + Sync>(n: usize, threads: usize, order: &[usize], f: F) -> Vec<T> {
    let mut out: Vec<T> = (0..n).map(|_| T::default()).collect();
    if threads <= 1 { for &i in order { out[i] = f(i); } return out; }
    let chunk = n.div_ceil(threads).max(1);
    let res: Vec<Vec<(usize, T)>> = std::thread::scope(|sc| {
        let hs: Vec<_> = order.chunks(chunk).map(|part| { let f = &f; sc.spawn(move || part.iter().map(|&i| (i, f(i))).collect::<Vec<_>>()) }).collect();
        hs.into_iter().map(|h| h.join().unwrap()).collect()
    });
    for (i, t) in res.into_iter().flatten() { out[i] = t; }
    out
}
/// Step each villager with `f` on `threads` threads in `order`; results in index order.
pub fn par_mut<F: Fn(usize, &mut Villager) -> Option<Do> + Sync>(folk: &mut [Villager], threads: usize, order: &[usize], f: F) -> Vec<Option<Do>> {
    let n = folk.len();
    let mut slots: Vec<Option<&mut Villager>> = folk.iter_mut().map(Some).collect();
    let mut work: Vec<(usize, &mut Villager)> = order.iter().map(|&i| (i, slots[i].take().expect("order is a permutation"))).collect();
    let mut out = vec![None; n];
    if threads <= 1 { for (i, v) in work.iter_mut() { out[*i] = f(*i, v); } return out; }
    let chunk = n.div_ceil(threads).max(1);
    let res: Vec<Vec<(usize, Option<Do>)>> = std::thread::scope(|sc| {
        let hs: Vec<_> = work.chunks_mut(chunk).map(|part| { let f = &f; sc.spawn(move || part.iter_mut().map(|(i, v)| (*i, f(*i, v))).collect::<Vec<_>>()) }).collect();
        hs.into_iter().map(|h| h.join().unwrap()).collect()
    });
    for (i, d) in res.into_iter().flatten() { out[i] = d; }
    out
}

/// A felt position (felt seconds, in a mind's frame with home at `ORIGIN`) of a world point, for
/// a body of this pace whose home is at `o`: founding knowledge.
fn mental(o: (i32, i32), pace: i32, x: i32, y: i32) -> (i64, i64) {
    // (Per axis, through the one world → mind conversion, `feed::felt`.)
    (ORIGIN * CELL + super::feed::felt(Metres((x - o.0) as i64), pace).get(), ORIGIN * CELL + super::feed::felt(Metres((y - o.1) as i64), pace).get())
}

/// Knowledge of a place not founded under a word (far knowledge, or a parent's place passed to a
/// child): a place at cell (x, y) of my map, for water or food a thing there of its kind, and
/// what I expect it to hold.
fn add_far(p: &mut Person, mental_st: &mut Mental, h: Handle, x: i32, y: i32, kd: Kind, expect: i16) {
    let id = mental_st.next_id; mental_st.next_id += 1;
    let m = &mut p.m;
    let pi = m.add_place(if kd == Kind::Water { "water far off" } else if kd == Kind::Hut { "a camp far off" } else { "a bush far off" }, x, y, None);
    if kd != Kind::Hut {
        let ids = p.ids;
        let m = &mut p.m;
        let pn = m.place_nodes[pi];
        let concept = if kd == Kind::Water { ids.water } else { ids.food };
        let node = m.store.add_node("far off", 200, tag::FOOD, Some(Anchor::Entity { id, x: x as i16, y: y as i16 }), m.who);
        for (a, b2, ty, wt) in [(node, concept, lt::KIND, 700), (concept, node, lt::ASSOC, 600), (node, pn, lt::AT, 800), (pn, node, lt::HOLDS, 700)] { m.store.add_link(a, b2, ty, wt, 0); }
        m.entity_nodes.push((id, node)); m.entity_kinds.push(kd.k());
    }
    p.m.expect[pi].set(key(kd.k(), false), expect);
    mental_st.found(h, id, x as i64 * CELL, y as i64 * CELL, kd.k(), u32::MAX, u32::MAX);
}

/// A follow-up to decision 22.11 (`found2`): **the founding walk**. Founders lived in the valley
/// before the run starts; what they know of places away from home is what they saw on a walk from
/// their hut (`o`) to a neighbouring village's (`to`) and about it: water and plants within
/// `WALK_SEE_M` of the way, or within `VISIT_M` of that village's hut, each remembered with a
/// founder's own chance (`WALK_KEEP`: lasting water, other water, plants). It takes the place of
/// places drawn at random within 8 km of the neighbours' huts.
pub fn founding_walk(w: &World, seed: u64, uid: usize, o: (i32, i32), to: (i32, i32)) -> Vec<(usize, Kind)> {
    let mut out = vec![];
    for q in 0..w.made0 {
        let pl = &w.places[q];
        let keep = match pl.what { x if x.lasting() => WALK_KEEP[0], x if x.water() => WALK_KEEP[1], What::Plant(_) => WALK_KEEP[2], _ => continue };
        let near = Metres(world::to_segment(pl.x, pl.y, o.0, o.1, to.0, to.1)) <= WALK_SEE_M || dist_m((pl.x - to.0) as i64, (pl.y - to.1) as i64) <= VISIT_M;
        if near && dist((pl.x - o.0) as i64, (pl.y - o.1) as i64) > 3_000 && hash(seed, uid as u64, pl.key, 0xfa2) % 1000 < keep { out.push((q, if pl.what.water() { Kind::Water } else { Kind::Berry })); }
    }
    out
}
/// `found2`: places this near the way to a neighbouring village (m) are seen on the founding walk,
/// and those this near its hut; each kept (per mille) by kind: lasting water, other water, plants.
pub const WALK_SEE_M: Metres = Metres(300);
pub const VISIT_M: Metres = Metres(1_000);
pub const WALK_KEEP: [u64; 3] = [800, 500, 250];

/// Note 06: how a newborn's founding differs from a founder's: its number (for its chances), its
/// feelings towards each person, and its job.
pub struct Over { pub warm: Vec<i32>, pub trust: Vec<i32>, pub job: u8 }

/// Found person `i`: its mind, its scene and what its senses start with.
#[allow(clippy::too_many_arguments)]
fn found(w: &World, s: &Setup, seed: u64, i: usize, uid: usize, home: &[u8], starts: &[usize], sizes: &[usize], fv: &[(Vec<Vec<i32>>, Vec<Vec<i32>>)], faces: &[(u32, u32)], sp: &std::sync::Arc<crate::people::species::People>, over: Option<&Over>) -> Villager {
    let n = w.bodies.len();
    let b = &w.bodies[i];
    let k = b.village as usize;
    let wanderer = home[i] == u8::MAX;
    let (hut, _) = w.huts[k];
    let o = (w.places[hut].x, w.places[hut].y);
    let pace = b.pace;
    let cellof = |x: i32, y: i32| { let (a, c) = mental(o, pace, x, y); (bridge::cell(a), bridge::cell(c)) };
    let near = |pred: &dyn Fn(&world::Place) -> bool, r: i64| -> Option<usize> {
        (0..w.made0).filter(|&q| pred(&w.places[q])).map(|q| (dist((w.places[q].x - o.0) as i64, (w.places[q].y - o.1) as i64), q)).filter(|x| x.0 <= r).min().map(|x| x.1)
    };
    // The village's words: its hut, lasting water, water that can fail, a rock, a tree, its bushes.
    let mut words: Vec<(u32, usize, Kind)> = vec![(CAMP, hut, Kind::Hut)];
    let mut picks = [near(&|p| p.what.lasting(), 15_000), near(&|p| p.what.water() && !p.what.lasting(), 10_000), near(&|p| p.what == What::Rock, 10_000), near(&|p| p.what.wood(), 8_000)];
    // Note 03: the village's well or store is its "water that can fail" word.
    if s.sw.wells != 0 && !wanderer { picks[1] = (w.made0..w.places.len()).find(|&q| matches!(w.places[q].what, What::Well(v) | What::Store(v) if v as usize == k)); }
    for (q, &wd) in picks.iter().zip(WORDS.iter()) {
        if let Some(q) = *q { if !words.iter().any(|x| x.1 == q) { words.push((wd, q, if wd == STREAM || wd == SPRING { Kind::Water } else if wd == ROCK { Kind::Rock } else { Kind::Oak })); } }
    }
    let nk = if wanderer { 6 } else { sizes[k] };
    let nb = if s.know.food && !wanderer { 25 } else { bushes_for(nk).min(25) };
    let mut plants: Vec<(i64, usize)> = (0..w.made0).filter(|&q| matches!(w.places[q].what, What::Plant(_))).map(|q| (dist((w.places[q].x - o.0) as i64, (w.places[q].y - o.1) as i64), q)).filter(|x| x.0 <= 12_000).collect();
    plants.sort_unstable();
    // Note 03, `larder`: the hut's stored food is the village's first food word (all know it).
    let larder = if s.sw.larder && !wanderer { (w.made0..w.places.len()).find(|&q| matches!(w.places[q].what, What::Larder(v) if v as usize == k)) } else { None };
    if let Some(q) = larder { words.push((BUSH0, q, Kind::Berry)); }
    let off = larder.is_some() as u32;
    for (b2, &(_, q)) in plants.iter().take(nb - off as usize).enumerate() { words.push((BUSH0 + off + b2 as u32, q, Kind::Berry)); }
    // (`words2`: a newborn holds the words of what it is born at only, the hut and its larder; it
    // learns the landmarks' words by being shown them, `wild::words`.)
    if s.bridge.words2 && over.is_some() { words.retain(|x| x.0 == CAMP || (larder.is_some() && x.0 == BUSH0)); }
    // The founding scene: the village's things under their words, everyone in the world.
    let mut fw = Scene::valley(seed);
    fw.things = words.iter().map(|&(wd, q, kd)| { let (x, y) = cellof(w.places[q].x, w.places[q].y); Thing { id: wd, kind: kd, name: format!("word {wd}"), x, y, alive: true } }).collect();
    fw.people = (0..n).map(|j| { let (x, y) = cellof(w.bodies[j].x, w.bodies[j].y); pw::Person { x, y, px: x, py: y, thirst: (w.bodies[j].dry / bridge::THIRST_ML).clamp(0, 1000), asleep: false, drinks: 0, pain: 0, gored: 0, first_drink: None, away: false } }).collect();
    fw.size = (GRID, GRID);
    fw.light_drowsy = true;
    fw.smell = s.cfg.consequences;
    fw.dozing = vec![false; n];
    fw.village = Some(Box::new(VillageState { hunger: (0..n).map(|j| (1000 - (w.bodies[j].fed * 1000 / world::FED_CAP) as i32).clamp(0, 1000)).collect(), meals: vec![0; n],
        bushes: words.iter().filter(|x| x.2 == Kind::Berry).map(|x| Bush { id: x.0, servings: 1, max: 9, regrow: 0 }).collect(), foxes: vec![], voice: false, heal: false, deer_home: vec![], feasts: vec![], boar_hunger: vec![], boar_meals: vec![] }));
    if s.cfg.rhythms {
        let mut r = crate::people::rhythms::Rhythms::new(seed, n, &[]);
        if s.cfg.seeds { for j in 0..n { let sd = crate::people::seeds::Seeds::new(seed, j); r.rate.push(sd.rates); r.cold[j] = sd.levels[0]; r.lonely[j] = sd.levels[1]; r.dirty[j] = sd.levels[2]; } }
        fw.rhythms = Some(Box::new(r));
    }
    // Who knows what (stage 5's chances), feelings (stage 5's within a village; none outside).
    let h = |q: u64, m: u64| hash(seed, uid as u64, q, 0x7113) % m;
    const CHANCE: [u64; 4] = [850, 400, 600, 600];
    // (Note 03, `knowwater`: everyone knows the village's water words.)
    let sure = |wd: u32| s.know.water && !wanderer && (wd == STREAM || wd == SPRING);
    let mut knows: Vec<u32> = words.iter().filter(|x| WORDS.contains(&x.0)).filter(|x| sure(x.0) || h(WORDS.iter().position(|&wd| wd == x.0).unwrap() as u64, 1000) < CHANCE[WORDS.iter().position(|&wd| wd == x.0).unwrap()]).map(|x| x.0).collect();
    let bush_words: Vec<u32> = words.iter().filter(|x| x.2 == Kind::Berry).map(|x| x.0).collect();
    let nbk = if s.know.food && !wanderer { bush_words.len() } else { ((2 + h(10, 3) as usize) * bush_words.len() / 6).max(1).min(bush_words.len()) };
    let mut bs: Vec<u32> = bush_words.iter().copied().filter(|&b2| larder.is_none() || b2 != BUSH0).collect();
    bs.sort_by_key(|&b2| h(20 + b2 as u64, 1 << 30));
    knows.extend(bs.into_iter().take(nbk.saturating_sub(off as usize).max(1)));
    if larder.is_some() { knows.push(BUSH0); }
    let same = |j: usize| !wanderer && home[j] == home[i];
    let (warm, trust): (Vec<i32>, Vec<i32>) = match over { Some(o) => (o.warm.clone(), o.trust.clone()),
        None => (0..n).map(|j| if j == i { (0, 0) } else if same(j) { (fv[k].0[i - starts[k]][j - starts[k]], fv[k].1[i - starts[k]][j - starts[k]]) } else { (0, 500) }).unzip() };
    let ally: Vec<i32> = warm.iter().map(|&x| if x >= 400 { 300 } else { 0 }).collect();
    let calls = if h(50, 4) == 0 { 700 } else { CALL_HABIT };
    let f = Founding { knows, pacing: 2, water_pacing: s.foundwater.then_some(0), trust, warmth: warm, spring_dry: false, dry_conf: 900, ally, calls };
    let t = Temperament::seeded(seed ^ 0x5e7, uid as u32);
    let mut p = Person::new_in(sp, &fw, i, t, &f);
    p.m.geo.grid_w = GRID; p.m.geo.grid_h = GRID;
    // (The units audit, A3: the place radius stays the people valley's `PLACE_RADIUS`, 6 cells: 6 m
    // there, about 1.7 km in a wild mind's map, whose cell is about 290 m. Kept as it was: a fix is
    // a mode part of its own.)
    for j in 0..n { if j != i && !same(j) { unseen(&mut p, j); } }
    let mut mental_st = Mental::new(faces.to_vec());
    // Far knowledge: now and then a place in a neighbouring village (year runs' chances), and a
    // wanderer's round of camps.
    let mut others: Vec<(i64, usize)> = (0..w.huts.len()).filter(|&v| v != k).map(|v| { let q = &w.places[w.huts[v].0]; (dist((q.x - o.0) as i64, (q.y - o.1) as i64), v) }).collect();
    others.sort_unstable();
    let mut far: Vec<(usize, Kind)> = vec![];
    // (`found2`: what this founder saw on its walks to the two nearest villages; a newborn has
    // walked nowhere yet.)
    if s.found2 {
        if over.is_none() { for &(_, v) in others.iter().take(2) { let q = &w.places[w.huts[v].0]; far.extend(founding_walk(w, seed, uid, o, (q.x, q.y))); } }
    } else {
    for &(_, v) in others.iter().take(2) {
        let vo = (w.places[w.huts[v].0].x, w.places[w.huts[v].0].y);
        for q in 0..w.made0 {
            let pl = &w.places[q];
            if dist((pl.x - vo.0) as i64, (pl.y - vo.1) as i64) > 8_000 { continue; }
            let chance = match pl.what { x if x.lasting() => 200, x if x.water() => 100, What::Plant(_) => 20, _ => continue };
            if hash(seed, uid as u64, pl.key, 0xfa1) % 1000 < chance { far.push((q, if pl.what.water() { Kind::Water } else { Kind::Berry })); }
        }
    }
    }
    if wanderer {
        let mut camps = vec![(ORIGIN * CELL, ORIGIN * CELL)];
        for &(_, v) in others.iter().take(2) { let q = w.huts[v].0; far.push((q, Kind::Hut)); camps.push(mental(o, pace, w.places[q].x, w.places[q].y)); }
        mental_st.round = Some(Round { camps, next: 0, leave_day: 2 + (hash(seed, uid as u64, 0, 0x3a4e) % 5) as u32, going: false });
    }
    for &(q, kd) in &far {
        let pl = &w.places[q];
        let err = |kk: u64| (hash(seed, uid as u64, pl.key ^ kk, 0xfa7) % 9) as i64 - 4;
        let (mx, my) = mental(o, pace, pl.x, pl.y);
        let (x, y) = (bridge::cell(mx) + err(1) as i32, bridge::cell(my) + err(2) as i32);
        add_far(&mut p, &mut mental_st, w.handle_of_place(q), x, y, kd, 900);
    }
    p.traits = Traits { honesty: if h(30, 10) == 0 { 300 } else { 900 }, helpful: 500 + h(31, 501) as i32 };
    p.m.cfg.prune_places = false; p.m.cfg.expect_at_edge = true; p.m.cfg.food_contingent = true; p.m.cfg.felt_without_sources = true; p.m.cfg.habituate = true;
    p.m.cfg.sight_options = s.sight;
    p.m.cfg.desperate = s.desperate;
    p.m.cfg.desperate_rest = s.rest;
    p.m.cfg.empty_fade = s.ef_seed();
    p.m.cfg.harm_walk = s.harmwalk;
    p.m.cfg.seen_water = s.seenwater;
    p.m.cfg.seen_food = s.seenfood;
    p.m.cfg.place_felt = s.placefelt;
    p.m.cfg.rest_here = (s.resthere || s.bridge.night_mind) && !wanderer;
    // (`nightmind`: the mind feels the body's sleep debt, and keeps where it walks to in mind.)
    if s.bridge.night_mind { p.m.cfg.sleep_debt = true; p.m.cfg.goal_context = true; p.m.cfg.rest_at_place = !wanderer; p.m.cfg.clock_sleep = true; p.m.cfg.rest_spot = s.bridge.rest_spot; }
    // (`nogain`: what I go for that brings me nothing loses its pull.)
    p.m.cfg.no_gain = s.bridge.no_gain;
    p.m.cfg.where_k = if wanderer { 0 } else { s.where_k };
    p.m.cfg.sight_empty = s.sightempty;
    p.m.cfg.empty_memory = s.empty;
    p.m.cfg.judge_by_sight = s.judge;
    p.m.cfg.dark_no_evidence = s.dark;
    p.m.cfg.exhausted_sleeps = s.rest2;
    p.m.cfg.lethal_wakes = s.rest3;
    p.m.cfg.absence_by_sight = s.seen2;
    p.m.cfg.search_near = s.search2;
    p.m.cfg.search_wanted = s.want2;
    p.m.cfg.harm1 = s.sw.harm1;
    p.m.cfg.harm2 = s.sw.harm2;
    p.m.cfg.map_hold = s.maphold;
    p.m.cfg.walk_once = s.walkonce;
    p.m.cfg.approach_own = s.approachown;
    // (`pcap<N>`: set after founding, so the cap first bites on the next place learnt, which
    // brings the mind down to it.)
    if s.pcap > 0 { p.m.cfg.place_cap = s.pcap; p.m.cfg.place_cap_hard = true; }
    // (Decision 25, `stand`: standing up is the mind's choice.)
    p.m.cfg.stand_choice = s.sw.stand;
    // Note 03, `jobs`: a job by place in the village (fetching villages have two carriers in five).
    // (`ages`: a founder still a child has no job yet; adults take jobs in turn.)
    let job = if let Some(o) = over { o.job } else if s.sw.ages && !wanderer && !w.adult(i) { bridge::JOB_CHILD } else if !s.know.jobs || wanderer { bridge::JOB_NONE } else {
        let carries = s.sw.wells != 0 && !world::village_well(seed, s.sw.wells, k);
        let pos = if s.sw.ages { (starts[k]..i).filter(|&j| w.adult(j)).count() } else { i - starts[k] };
        match pos % 5 { 0 => if carries { bridge::JOB_CARRIER } else { bridge::JOB_HUNTER }, 1 => bridge::JOB_WOOD, 2 => bridge::JOB_FIRE, 3 => bridge::JOB_HUNTER, _ => if carries { bridge::JOB_CARRIER } else { bridge::JOB_NONE } }
    };
    // A third know where the home herd winters (hunters, with `jobs`, all do).
    let herd = (0..w.herds.len()).min_by_key(|&q| (dist((w.herds[q].winter.0 - o.0) as i64, (w.herds[q].winter.1 - o.1) as i64), q)).unwrap();
    let meadow = (h(40, 3) == 0 || job == bridge::JOB_HUNTER).then(|| cellof(w.herds[herd].winter.0, w.herds[herd].winter.1));
    hunter::found_for(&mut p, &fw, meadow, 2, Some(DEER_ID));
    let dk = p.hunt.as_ref().unwrap().k.deer_kind;
    p.m.store.add_link(dk, sp.ids.food, lt::ASSOC, 500, 0);
    p.m.young_from = p.m.store.len() as u32;
    p.village = Some(Box::new(Life { every: 1, base_every: 1, ..Life::default() }));
    p.stage4_with(true, 0, false, true); p.hunt.as_mut().unwrap().s4.as_mut().unwrap().principled = true;
    p.model_on = s.model;
    crate::people::stage5::apply_settle(&mut p, &s.cfg);
    let mut st = Stage5::new(&p, s.cfg);
    if s.cfg.seeds { st.seeds = Some(Box::new(crate::people::seeds::Seeds::new(seed, uid))); }
    crate::people::stagee::found(&mut p, &mut st, seed, uid);
    p.s5 = Some(Box::new(st));
    if s.cfg.big_habits { p.hb_install(); }
    p.m.cfg.integrate_window = true;
    // The scene starts with nothing in view: founding things are remembered, not seen.
    for t in fw.things.iter_mut() { t.alive = false; }
    for (j, q) in fw.people.iter_mut().enumerate() { if j != i { q.away = true; } }
    for (ti, &(wd, q, kd)) in words.iter().enumerate() {
        let (mx, my) = mental(o, pace, w.places[q].x, w.places[q].y);
        let bi = if kd == Kind::Berry { fw.village.as_ref().unwrap().bushes.iter().position(|b2| b2.id == wd).map_or(u32::MAX, |x| x as u32) } else { u32::MAX };
        mental_st.found(w.handle_of_place(q), wd, mx, my, kd.k(), ti as u32, bi);
    }
    mental_st.me = mental(o, pace, b.x, b.y);
    mental_st.ext.job = job;
    // Note 04, `hunters`: a hunter knows where its home herd keeps in winter and in summer (seeded
    // know-how for its hunting practice, a world-side rule).
    let mut ext2 = bridge::MentalExt2::default();
    if s.bridge.hunters && job == bridge::JOB_HUNTER {
        let hd = &w.herds[herd];
        ext2.grounds = vec![mental(o, pace, hd.winter.0, hd.winter.1), mental(o, pace, hd.summer.0, hd.summer.1)];
    }
    // Note 03, `seednight`: the evening and the night call up rest and the camp (a belief, as
    // links of the mind's own: it can fade or strengthen like any other).
    // (`nightlinks`: the same links, the night rule left on.)
    if (s.know.night || s.nightlinks) && !wanderer {
        let m = &mut p.m;
        let camp = p.lex.iter().find(|l| l.0 == CAMP).map(|l| l.1);
        for tn in ["evening", "night"] {
            let t = m.store.id(tn);
            if t == u32::MAX { continue; }
            m.store.add_link(t, sp.ids.rest, lt::ASSOC, NIGHT_SEED, 0);
            if let Some(c) = camp { m.store.add_link(t, c, lt::ASSOC, NIGHT_SEED, 0); }
        }
    }
    // Note 16 (`bfire`, `bfasting`; 12.29, 12.46): founders of a seeded village start with the
    // belief as links of their own mind (newborns take their mother's, `inherit_beliefs`).
    // Note 18 (`fast3`): every mind holds the fasting time as a node of its own (founders and
    // newborns alike); founders of a seeded village, and about half of a mixed one's, the belief.
    let mut ext9 = bridge::MentalExt9::default();
    if s.fast3 {
        ext9.time = p.m.store.add_node("the fasting time", 0, 0, None, p.m.who);
        if !wanderer && over.is_none() {
            let kind = fast3_villages(seed, sizes.len(), s.mix).get(k).copied().unwrap_or(0);
            if kind == 1 || (kind == 2 && fast3_mixed_holds(seed, home, k, i)) {
                for (u, v, ty) in bridge::fast3_links(&p) { if p.m.store.find(u, v, ty).is_none() { p.m.store.add_link(u, v, ty, NIGHT_SEED, BFAST_VAL); } }
                ext9.held = true;
            }
        }
    }
    if !wanderer && over.is_none() && (s.bfire || s.bfasting || s.fast2) {
        let nv = sizes.len();
        let mut add = vec![];
        if s.bfire && belief_villages(seed, nv, SALT_BFIRE).get(k).copied().unwrap_or(false) { add.extend(bridge::belief_links(&p, true, false).into_iter().map(|l| (l, 0))); }
        if s.bfasting && belief_villages(seed, nv, SALT_BFAST).get(k).copied().unwrap_or(false) { add.extend(bridge::belief_links(&p, false, true).into_iter().map(|l| (l, BFAST_VAL))); }
        // (Note 17, `fast2`: belief-fast2, in belief-fast's half of the villages.)
        if s.fast2 && belief_villages(seed, nv, SALT_BFAST).get(k).copied().unwrap_or(false) { add.extend(bridge::fast2_links(&p).into_iter().map(|l| (l, BFAST_VAL))); }
        for ((u, v, ty), val) in add { if p.m.store.find(u, v, ty).is_none() { p.m.store.add_link(u, v, ty, NIGHT_SEED, val); } }
    }
    // (`herdtell`: a founding hunter's grounds are its founding walk's.)
    let mut ext11 = bridge::MentalExt11::default();
    if s.bridge.herdtell { ext11.gsrc = vec![super::teach::G_FOUNDED; ext2.grounds.len()]; }
    // (`nightmind`: the body clock and debt the days before the founding leave; before the world's
    // first day, the same days a year on.)
    let (ext20, ext27) = if s.bridge.night_mind { bridge::clock_preset(|dt| { let t = w.t as i64 + dt; super::world::sky_at(if t < 0 { t + (super::world::YEAR_D * DAY_S) as i64 } else { t } as u64, 0).level }) } else { Default::default() };
    let mut v = Villager { p, scene: fw, mental: mental_st, ext2, ext3: bridge::MentalExt3::default(), ext4: bridge::MentalExt4::default(), ext5: bridge::MentalExt5::default(), ext6: bridge::MentalExt6::default(), ext7: bridge::MentalExt7::default(), ext8: bridge::MentalExt8::default(), ext9, ext10: bridge::MentalExt10::default(), ext11, ext12: bridge::MentalExt12::default(), ext13: bridge::MentalExt13::default(), ext14: bridge::MentalExt14::default(), ext15: bridge::MentalExt15::default(), ext16: bridge::MentalExt16::default(), ext17: bridge::MentalExt17::default(), ext18: bridge::MentalExt18::default(), ext19: bridge::MentalExt19::default(), ext20, ext27, ext21: bridge::MentalExt21::default(), ext22: bridge::MentalExt22::default(), ext24: bridge::MentalExt24::default(), ext25: bridge::MentalExt25::default(), ext26: if s.bridge.wayback { bridge::MentalExt26::preset() } else { bridge::MentalExt26::default() }, ext23: bridge::MentalExt23 { founder: s.bridge.fire_choice && over.is_none(), ..Default::default() }, wl: 0, pm: [0; 4], ext_aggr: Default::default() };
    // (`relief2`: a place's links with what a need wants are relief's alone, `Config::relief_objs`.)
    if s.bridge.relief && !wanderer { v.p.m.cfg.relief_objs = bridge::relief_objects(&v, s.bridge.relief_only); }
    // (`wanthere`: what the needs want, learnt by a place only where it is in sight.)
    if s.wanthere && !wanderer { v.p.m.cfg.want_here = bridge::relief_objects(&v, 0); }
    if s.feltthings && !wanderer { let mut n = bridge::relief_nodes(&v); n[5] = u32::MAX; v.p.m.cfg.felt_things = n; }
    v
}


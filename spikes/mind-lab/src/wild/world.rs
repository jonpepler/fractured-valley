//! **The stand-in world** (brief 18, D2): a 2D map several days' walk across, from a seed, with
//! terrain, water, light, wind, weather, smells on the wind, seasonal food, game, predators,
//! wildfire, hearths and bodies. Integers only; chance only from `hash(seed, time, id, salt)`.
//!
//! Minds never read this module: they get `sense::Feed`s built from it (`feed`) and hand back
//! `sense::Do`s. Everything here is "world truth".
//!
//! **Time.** The world advances in steps of `TICK` seconds (4 minutes, the minds' coarse tick);
//! inside each, hazards (fire, the danger channel, movement) advance in `SUBS` sub-steps of `SUB`
//! seconds. Hazard state only changes at sub-step boundaries, so a danger check every 1–2 physics
//! ticks (50 ms) would read exactly what a check every sub-step reads.

use super::fixed::{self, bearing, cos, dist, roll, sin};
use super::sense::{Act, Danger, Do, Handle, Outcome};
use super::terrain::{Feat, Terrain, PATCH, STREAM_DRY};
use super::sky;
use super::units::{dist_m, FeltSecs, Metres};
use crate::people::talk::Say;
use crate::rng::{hash, StateHasher};
use std::hash::{Hash, Hasher};

pub const TICK: u64 = 240;
pub const SUBS: u64 = 16;
pub const SUB: u64 = TICK / SUBS;
pub const DAY_S: u64 = 86_400;
pub const HOUR: u64 = 3_600;
pub const YEAR_D: u64 = 365;
/// The world starts at 6 in the morning of the spring equinox.
pub const START: u64 = 6 * HOUR;
/// The map, in patches (300 m): 156 × 126 km.
pub const MAP: (i32, i32) = (520, 420);
/// Latitude (4096ths of a turn): 50°.
pub const LAT: i32 = 569;
/// A smell block is this many patches square.
pub const SMELL_B: i32 = 4;
/// Reach for eating, drinking, washing, tending (m); arrival for a walk.
pub const REACH: Metres = Metres(25);
pub const ARRIVE: Metres = Metres(10);
/// A walk whose body got less than two of its own sub-steps from where it began a tick, in this
/// many ticks running, has failed: it is ended as a failed walk, as any other is (`walk_failed`),
/// and the mind chooses again. (Two: one tick may be an arrival.)
pub const STALL_TICKS: u8 = 2;
/// And a walk to a fixed goal (a place, a thing, a bearing) that, over this many ticks of walking,
/// got its body less than a third of the ground it walked from where they began, has failed: a
/// body going back and forth (a walk asked for again each tick, each time starting its way round a
/// lake afresh) is held in place as surely as one that can't step.
pub const STALL_WINDOW: u8 = 8;
/// Bearings (of 4096 to the turn) within this of each other are one walk to `STALL_WINDOW`.
pub const STALL_TURN: i64 = 64;
/// One walk's goal to `STALL_WINDOW`: a handle's raw value less its top bit, or the top bit and a
/// bearing.
fn same_goal(a: u64, b: u64) -> bool {
    if a >> 63 == 1 && b >> 63 == 1 { let d = ((a & 4095) as i64 - (b & 4095) as i64).rem_euclid(4096); d.min(4096 - d) <= STALL_TURN } else { a == b }
}
/// Shelter of a hut, and the warmth of a hearth, reach this far (m).
pub const SHELTER_M: Metres = Metres(12);
pub const HEARTH_M: Metres = Metres(20);
/// Wounds at which a body is down.
pub const DOWN: u8 = 3;
/// The short-term energy store's size (J): hunger reads how empty it is. Chosen so that hunger
/// rises at today's lab rate (about 300 per mille a day) at a resting day's burn.
pub const FED_CAP: i64 = 32_000_000;
/// Death: core below this (m°C); water short by this much (ml); a burn dose this high.
pub const DEAD_COLD: i32 = 30_000;
pub const DEAD_DRY: i32 = 9_000;
/// The body's water loss at rest (ml a tick, an adult's: `body_tick`'s floor) and its burn at rest
/// (W, an adult's), as `life_hours` counts them.
pub const REST_LOSS_ML: i64 = 7;
pub const REST_BURN_W: i64 = 95;
/// The body's walking rates (`body_tick`'s): water lost walking (ml a tick, an adult's, over the
/// resting loss; sweat in the heat aside, as at rest) and the burn walking (W, an adult's).
/// `harm2` reads them for the time left while walking (`World::harm_walk_secs`).
pub const WALK_EXTRA_ML: i64 = 3;
pub const WALK_BURN_W: i64 = 280;
/// `harm1`: the felt needs' horizon (seconds at rest): how long the body has left at rest when
/// felt thirst reaches its old cap (`bridge::THIRST_ML` × 1000 ml short) — the time the old
/// scale left unfelt, about 38 hours. Derived: (`DEAD_DRY` − 1000 × `THIRST_ML`) at `REST_LOSS_ML`.
pub const HARM_H_S: i64 = (DEAD_DRY as i64 - 1000 * super::bridge::THIRST_ML as i64) * TICK as i64 / REST_LOSS_ML;
/// `harm1`: a time to a lethal limit (seconds at rest) on the felt needs' scale past the old cap:
/// 0 at `HARM_H_S` or more (the old scale says it all), else 1000 + the share of the horizon used
/// up, per mille: 1000 at the horizon, 2000 at the limit. One scale for every need, so equal
/// values mean equal time left.
pub fn harm_felt_of(secs: i64) -> u16 {
    if secs >= HARM_H_S { 0 } else { (1000 + (HARM_H_S - secs.max(0)) * 1000 / HARM_H_S) as u16 }
}
pub const DEAD_BURN: i32 = 40;

/// What a place is (the world's own label).
#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub enum What { Lake(u16), Reach(u32), Spring, Rock, Tree, Plant(u8), Wood, Hut(u8), Hearth(u8), Carcass,
    /// Note 03 (switch `wells`): a village's well, drawing on groundwater (per mille full), and a
    /// village's water store at the hut (ml), filled by people carrying water home.
    Well(u8), Store(u8),
    /// Note 03 (switch `larder`): a village's stored food at the hut (kJ), what is left of the
    /// winter's stores at the spring equinox.
    Larder(u8) }
impl What {
    pub fn from_feat(f: Feat) -> What {
        match f { Feat::Lake(s) => What::Lake(s), Feat::Reach(fl) => What::Reach(fl), Feat::Spring => What::Spring, Feat::Rock => What::Rock, Feat::Tree => What::Tree, Feat::Plant(s) => What::Plant(s), Feat::Wood => What::Wood }
    }
    pub fn water(self) -> bool { matches!(self, What::Lake(_) | What::Reach(_) | What::Spring | What::Well(_) | What::Store(_)) }
    /// Water that never fails: big lakes and rivers.
    pub fn lasting(self) -> bool { matches!(self, What::Lake(s) if s >= 6) || matches!(self, What::Reach(f) if f >= STREAM_DRY) }
    pub fn food(self) -> bool { matches!(self, What::Plant(_) | What::Carcass | What::Larder(_)) }
    pub fn wood(self) -> bool { matches!(self, What::Wood | What::Tree) }
}

/// A place: a natural feature (generator key) or a made one (registry key).
#[derive(Clone, Debug, Hash, PartialEq, Eq)]
pub struct Place {
    pub key: u64, pub what: What, pub x: i32, pub y: i32, pub patch: u32,
    /// Water (per mille full), food (mouthfuls), dead wood or a hearth's fuel (g), meat (kJ).
    pub amount: i32, pub cap: i32,
    /// Still there (a carcass is gone once eaten or rotted).
    pub on: bool,
    /// A hearth burning, and the world time it last went out (embers relight easily).
    pub lit: bool, pub out_at: u64,
    /// The day it last dried or filled (water), was made (carcass).
    pub since: u32,
    /// Dynamic water: the groundwater below which it runs dry; a plant: days early (−) or late.
    pub thr: i32,
    /// Burnt: no regrowth before this day.
    pub burnt: u32,
}

/// Why a body died.
#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub enum Cause { Cold, Hunger, Thirst, Fire, Predator,
    /// Note 06 (`births`): old age (a lifespan drawn at birth; "senescence" in tables).
    Old,
    /// Decision 24.2: a mother dying in or soon after childbirth.
    Birth,
    /// Decision 24.2: a newborn dying in its first 28 days of birth's own risks.
    Newborn,
    /// Decision 24.1: illness by route: dirty water, spoiled food, a wound gone bad, contact
    /// with the sick, and the labelled background term for illness not yet modelled.
    IllWater, IllFood, IllWound, IllContact, IllOther,
    /// Decision 24.3: the labelled accident stand-in (removed when villages move to the engine).
    Accident,
    /// Decision 24.4: violence, from minds (WO23).
    Violence }
impl Cause {
    /// How many causes there are (the width of a by-cause table).
    pub const N: usize = 15;
    /// Every cause, in `ix` order.
    pub const ALL: [Cause; Cause::N] = [Cause::Cold, Cause::Hunger, Cause::Thirst, Cause::Fire, Cause::Predator, Cause::Old, Cause::Birth, Cause::Newborn,
        Cause::IllWater, Cause::IllFood, Cause::IllWound, Cause::IllContact, Cause::IllOther, Cause::Accident, Cause::Violence];
    /// A column for tables. The first six never change (saved logs and old tables use them).
    pub fn ix(self) -> usize { match self { Cause::Cold => 0, Cause::Hunger => 1, Cause::Thirst => 2, Cause::Fire => 3, Cause::Predator => 4, Cause::Old => 5,
        Cause::Birth => 6, Cause::Newborn => 7, Cause::IllWater => 8, Cause::IllFood => 9, Cause::IllWound => 10, Cause::IllContact => 11, Cause::IllOther => 12,
        Cause::Accident => 13, Cause::Violence => 14 } }
    /// A column header for tables and status files.
    pub fn name(self) -> &'static str { ["cold", "hunger", "thirst", "fire", "predator", "old_age", "birth", "newborn", "ill_water", "ill_food", "ill_wound", "ill_contact", "ill_other", "accident", "violence"][self.ix()] }
}

/// A person's body.
#[derive(Clone, Debug, Hash, PartialEq, Eq)]
pub struct Body {
    pub x: i32, pub y: i32, pub alive: bool, pub died: Option<(u32, Cause)>,
    /// Walking pace (mm/s), home village, look.
    pub pace: i32, pub village: u8, pub face: u32, pub wanderer: bool,
    /// Energy (J): the short-term store and reserves; water short (ml); core (m°C).
    pub fed: i64, pub fat: i64, pub dry: i32, pub core: i32,
    pub wet: i32, pub dirt: i32, pub pain: i32, pub wounds: u8, pub burn: i32,
    pub asleep: bool, pub slept_at: u64,
    pub carry: i32,
    pub act: Act,
    /// Proprioception since the last feed (m).
    pub moved: (i64, i64),
    pub posture: super::sense::Posture,
    /// The last net heat flow at the skin (W), and the danger channel's last and peak reading.
    pub skin_w: i32, pub danger: Danger, pub peak: Danger,
    pub outcomes: Vec<Outcome>,
    /// What this body's senses last delivered (for sending changes): what was in view, the smells.
    pub seen: Vec<(Handle, super::sense::Felt, super::sense::Look)>,
    pub smelt: [u16; 4],
    pub fed_at: u64,
    /// Books: energy eaten and burnt (J), water drunk and lost (ml), wood gathered and fed (g).
    pub eaten: i64, pub burnt_j: i64, pub drunk: i64, pub lost: i64, pub got_g: i64, pub fed_g: i64,
    /// The starting stores, for the books.
    pub e0: i64, pub w0: i64,
}
impl Body {
    pub fn energy_gap(&self) -> i64 { self.e0 + self.eaten - self.burnt_j - (self.fed + self.fat) }
    pub fn water_gap(&self) -> i64 { self.w0 + self.lost - self.drunk - self.dry as i64 }
    pub fn down(&self) -> bool { self.wounds >= DOWN }
}

/// A herd of game.
#[derive(Clone, Debug, Hash, PartialEq, Eq)]
pub struct Herd { pub x: i32, pub y: i32, pub n: i32, pub winter: (i32, i32), pub summer: (i32, i32), pub face: u32, pub ran: bool }
/// A pack of predators.
#[derive(Clone, Debug, Hash, PartialEq, Eq)]
pub struct Pack { pub x: i32, pub y: i32, pub den: (i32, i32), pub hunger: i32, pub face: u32, pub calm_until: u64, pub attacks: u32 }
/// A burning patch: its heat (0..1000) and the sub-steps of fuel left.
#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub struct Burn { pub patch: u32, pub heat: i32, pub left: i32 }

/// The weather: one state for the region, renewed every 3 hours from the hash and the last state.
#[derive(Clone, Debug, Hash, PartialEq, Eq)]
pub struct Weather {
    pub block: u64, pub wet: bool, pub rain: i32, pub wind_from: i32, pub wind: i32, pub cloud: i32,
    /// Blocks of cold snap left; fuel dryness (per mille); groundwater (per mille).
    pub snap: i32, pub dry: i32, pub ground: i32,
}

/// A sound made: where, how loud at 1 m (tenths of a dB), whose voice, the words, to whom.
#[derive(Clone, Debug, Hash, PartialEq, Eq)]
pub struct Sound { pub x: i32, pub y: i32, pub db10: i32, pub voice: u32, pub words: Option<Say>, pub to: u32, pub by: u32 }

/// The world's switches. The stand-in world is new; these let parts of it be studied apart.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Switches { pub fire: bool, pub predators: bool, pub snaps: bool,
    /// World corrections (long-sims note 03), each off by default and hashed only when on:
    /// `lakes`: lakes can be drunk from along their shores (`Terrain::add_shores`), and a walk
    /// blocked by water follows the shore round it (`World::move_sub`).
    /// `fire2`: wildfire spread fitted to published field rules (`World::fire_sub2`).
    /// `food2`: gathering at published return rates (Simms 1985), each patch keeping its energy;
    /// a kill is a whole deer's energy.
    /// `wells`: villages arrive with their water (12.36): 0 none, 1 a well each, 2 a store at the
    /// hut filled by carrying water, 3 one or the other by village (by the seed's hash).
    /// `larder`: each village starts with stored food at the hut (`LARDER_DAYS` of half rations).
    pub lakes: bool, pub fire2: bool, pub food2: bool, pub wells: u8, pub larder: bool,
    /// Long-sims note 04 (12.41: the stand-in's food and fire are scaffolding), each off by
    /// default and hashed only when on:
    /// `hunt2`: game that can be caught (`World::game`): a herd notices a walker at `NOTICE_WALK` (280 m), someone
    /// standing still at `NOTICE_STILL` (180 m) and a runner at 450 m (not 450 m for all); it bolts 400 m a tick for
    /// `TIRE_BURSTS` ticks, then tires and runs only `TIRED_RUN` m a tick (a walker's pace: it
    /// keeps its distance but stays near, so it can be stalked again) until it has rested; herds keep to their summer range from day `SUMMER2.0` to `SUMMER2.1` after the
    /// spring equinox (early May to late October), and regrow a head every `REGROW2_DAYS` days. A
    /// strike lands less often alone (`STRIKE_ALONE`) and more with company (`STRIKE_COMPANY`),
    /// and a miss scatters the herd (it bolts afresh).
    /// `fire3`: with `fire2`, a patch's front advances at its fastest burning neighbour's rate
    /// (the minimum travel time), not the sum of all of theirs; progress no neighbour pushes is
    /// lost.
    /// `larder2`: with `larder`, stored food spoils slowly (`LARDER_SPOIL` per mille a day) and
    /// is eaten at a gathered food's rate (`LARDER_BITE2`), not 4.3 times roots'.
    /// `hunters` (a hand-written practice, with `bridge::BridgeCfg::hunters`): a hunter can pick
    /// up meat from a carcass (`MEAT_LOAD` at most) and put it into a larder at a hut.
    pub hunt2: bool, pub fire3: bool, pub larder2: bool, pub hunters: bool,
    /// Long-sims note 06 (12.43), each off by default and hashed only when on:
    /// `births` (world rules, labelled): women of a fed village have children (`World::births_due`),
    /// a child is carried and fed by its carer (`World::care`), grows to adult size, and everyone
    /// dies of old age at a lifespan drawn at birth; a newborn takes a free person slot.
    /// `winter` (scaffolding, 12.41): nut trees look apart from bushes (size 3), nuts can be
    /// gathered into a load and put into the larder, where they keep as dried food (as does meat
    /// put in in autumn), kept for winter (`World::kept`); roots regrow faster, herds regrow faster, and carcasses keep
    /// longer, in winter.
    /// `lethal`: the body's senses say how many hours it has before its nearest lethal limit at
    /// rest (`sense::BodyState::life_h`).
    pub births: bool, pub winter: bool, pub lethal: bool,
    /// A test knob (`bfast`): births by a daily chance of 1 in 2, so tests see them in a day.
    pub bfast: bool,
    /// Long-sims note 07 (12.44: the review of note 06), each off by default and hashed only when on:
    /// `wind2`: the region's wind is pulled back each 3 hours towards a seasonal mean (`WIND_MEAN`:
    /// about 3.5 m/s at midsummer, 5.5 m/s at midwinter, more in rain), with storms now and then,
    /// instead of a random walk that drifted to the cap.
    /// `snow`: below 0 °C at a patch, what falls is snow, which wets a body a fifth as much as rain
    /// (and hardly damps tinder or a hearth).
    /// `soak2`: wading wets the legs only (wetness rises to `WADE_WET` at most), not a full soak.
    /// `hearth2`: a village's hearth is sheltered by its hut: lighting it sees a quarter of the
    /// wind (with the hand-written practice of fire-tenders bringing wood home, in the bridge).
    /// `store2`: dried food is kept for winter only while it is being stored (`dried_season`); after
    /// winter it stays edible; the larder's look shows what is kept (`Look::water`) to the storers.
    /// `kin2`: a carried child's new carer must be near (`KIN_NEAR`); with none, the child stays
    /// where it is; carrying a child costs its carer what walking costs the child's weight; a
    /// carried child is fed into its reserves too (towards `KID_FAT` per mille of its size).
    /// `lethal2`: the body's senses also say which lethal limit is nearest (`BodyState::life_need`).
    /// `wstats`: measures only (weather at the huts each hour, hearths lit, where people died).
    pub wind2: bool, pub snow: bool, pub soak2: bool, pub hearth2: bool, pub store2: bool, pub kin2: bool, pub lethal2: bool, pub wstats: bool,
    /// `lakes2` (with `lakes`): a walk blocked by water goes round it by a way found on the ground
    /// (`land_path`, `Follow`); with no way round, or after `LAKE_FOLLOW_MAX`, it fails.
    pub lakes2: bool,
    /// Long-sims note 08 (the review of note 07), each off by default and hashed only when on:
    /// `digest` (a body rule, scaffolding): energy in the short-term store above half of
    /// `FED_CAP` moves into reserves at up to `DIGEST_J_H` a hour (by size) while reserves are
    /// below `FAT_SET` (by size). Before it, reserves only grew when a meal overflowed the store,
    /// which a meal never did, so reserves could only fall.
    /// `ages` (founding): villages are founded with an age pyramid (`founding_age`): children,
    /// adults and a few elders, each child under 16 with a mother of its village who carries it
    /// while it is small, instead of adults of 16 to 50 only.
    /// `store3` (with `store2`; the autumn store, a hand-written practice, 12.39): see
    /// `wild::sim::Sim::store3_tick` and `bridge::BridgeCfg::store3`.
    /// `hunters3` (with `hunters`): the hunting practice works by any daylight, as the other
    /// practices do since note 07 (`bridge::DAYLIGHT`).
    pub digest: bool, pub ages: bool, pub store3: bool, pub hunters3: bool,
    /// Long-sims note 09 (the review of note 08), each off by default and hashed only when on:
    /// `lakes3` (with `lakes2`; scaffolding): a walk blocked by water looks for a way round over the
    /// whole map (`way_round`, not `land_path`'s box), and a way found is followed to its end; with
    /// truly no way (the goal on an island, or out in a lake), the body follows the shore (as
    /// `lakes` did) for up to `LAKE_FOLLOW_MAX`, and then the walk is refused: the outcome is
    /// `Outcome::Refused`, an act failure the mind is told of. Ticks a person's walk is refused are
    /// counted (`Ext9`).
    /// `pace2` (a body rule, 12.41): a child walks at a pace by its size (`child_pace`).
    /// `range` (a labelled world rule standing in for a parent keeping a child close, 12.39): a
    /// child of 3 to 8 (`KEEP_D`) who strays beyond `CHILD_RANGE` of both its home hut and its
    /// carer is walked back to the nearer, until within half of it.
    /// `orphans` (a labelled world practice, 12.39): when a carried child's carer dies, the nearest
    /// adult of its village, at any distance, becomes its carer and is walked to fetch it.
    /// `range2` (in place of `range`, after `range` failed R7's 90-day check: kept within reach
    /// of home, children of 3 to 8 died of thirst and hunger beside it): a child of 3 to 8 stays
    /// within `CHILD_RANGE` of an adult of its village (its keeper: the nearest, each tick), is
    /// walked to the keeper when it strays (the keeper waiting for it), and is given water when
    /// short (while the keeper isn't thirsty, `KEEP_DRY`) and food when its short-term store is
    /// below half by its keeper (its mother when she is near) while within that
    /// range, from the keeper's body as a carried child is (a labelled world practice standing
    /// in for adults provisioning young children, 12.39).
    /// `shore3` (with `lakes3`; scaffolding, after R7B's first months: people died of thirst on a
    /// lake's shore, sent to a place of the same lake on another piece of land): a walk to a
    /// lake's place with no way round goes instead to the nearest place of the same lake on my
    /// own piece of land, and stands there, by the water, rather than following the shore.
    /// `range3` (in place of `range2`, the same rule with home in it): a child of 3 to 8 stays
    /// within `CHILD_RANGE` of home or of an adult of its village who is within `KEEP_HOME` of
    /// home (forager children range with adults only within a few kilometres of camp), and is
    /// walked to the nearer of them when it strays; its keeper (who provisions it) is such an
    /// adult.
    /// `range4` (with `range3`; a labelled world rule, 12.39, after R7D's pilots: children of 3 to
    /// 8 in villages whose water is 1 to 2 km from the hut died of thirst near home, kept short of
    /// it): the village's nearest lasting water (`hut_water`) is in a child's range too: a child
    /// of 3 to 8 may be within `CHILD_RANGE` of the straight way between home and that water (so
    /// at the water itself), and one that strays is walked to the nearer of home and the water.
    /// Forager camps sit by water, and children fetch it.
    /// `floor2` (with `range3`; a labelled world practice, 12.39, after R7D's pilots: lean keepers
    /// stopped feeding children in late winter, and they starved near home): a keeper feeds a
    /// child of 3 to 8 while keeping `KID_FEED_FLOOR2`, not `KID_FEED_FLOOR`.
    pub lakes3: bool, pub pace2: bool, pub range: bool, pub orphans: bool, pub range2: bool, pub shore3: bool, pub range3: bool,
    /// `range5` (with `range4`; scaffolding, after R8's 90-day check: a child whose mind walked it
    /// to water just beyond its range was walked back towards the village's water and let go
    /// half a kilometre short of it, then set off again, to and fro, and died of thirst between
    /// the two): a child walked back to the village's water is walked until it stands by the
    /// water (`WATER_STAND`), not only until within half of `CHILD_RANGE`.
    pub range4: bool, pub floor2: bool, pub range5: bool,
    /// `range6` (with `range3`; scaffolding, after the review of note 10: children died going to
    /// and fro, turned back by the range rule each time their minds set off again, unaware): a
    /// walk the range rule turns back is reported to the child's mind as refused
    /// (`Outcome::Refused`, as the world's refusals are, so `refused` holds it back); a child
    /// walked home is walked to the hut's well while it has water (the village's water at home),
    /// else to the hut, and let go only by it (`WATER_STAND`); and a very thirsty child of 3 to 8
    /// (`KID_THIRSTY`) is brought by its keeper to the nearest lasting water on its land or the
    /// hut's well, given a drink there, and let go (a labelled world practice, 12.39).
    /// `shore4` (with `shore3`; scaffolding, after the same review: a body sent to a lake's place
    /// it couldn't reach, standing in the patch of that lake's nearest place on its land, stood
    /// there with no move and no outcome, for days): it walks straight to that place within its
    /// patch, and once within reach a drink or wash of the lake there succeeds and a walk to it
    /// arrives; if it can't move, the walk is refused. A step from a patch on the map's edge is no
    /// longer pulled out of the edge row (the clamp and the paths agree).
    /// `range7` (with `range3`; a labelled world rule, 12.39, the owner's default after the same
    /// review: founder children of 8 to 11 ranged 20–60 km out like adults and died there): a
    /// founder child of `KEEP_D` to `ADULT_D` beyond `OLDER_RANGE` of home is walked home until
    /// within `CHILD_RANGE` of it (a walk so turned back is reported as `range6` does; very
    /// thirsty, it is left be), and its keeper feeds it as a small child's does.
    pub range6: bool, pub shore4: bool, pub range7: bool,
    /// `range8` (with `range6`; scaffolding, after R9's pilots: children of 3 to 11 whose food lay
    /// beyond their range, with no keeper near, starved by home: each walk to food was turned back,
    /// reported and held): a child with less than `KID_HUNGRY_H` hours of energy at rest is let be
    /// by the range rules, so it can walk to food its mind knows; its keeper still feeds it when
    /// near. `heal2` (scaffolding, after the same pilots: a body with `DOWN` wounds could neither
    /// move nor sleep, and only sleep healed, so it lay where it fell until it died of thirst or a
    /// predator came back): a body that is down heals a wound at each day's start.
    pub range8: bool, pub heal2: bool,
    /// `store4` (with `store3`; a labelled world practice, 12.39, the owner's default after R9B's
    /// pilots: 51 of 55 hunger deaths came in the last 80 days of winter, every larder empty): the
    /// autumn store's goal is `sim::STORE4_PER` a person (sized from the winter draw measured in
    /// those pilots, to last to the spring greens with a margin), and hunters join the store in
    /// every village, not only in villages without a well; the village's nut trees are those
    /// within `sim::STORE4_TREES_M` of its hut; and a storer carries a load of `STORE4_LOAD` home.
    /// `range9` (with `range6`; scaffolding, the owner's default after the same pilots: two
    /// starving children of 5 and 6 let be by `range8` died 41 and 53 km from home): a child of 3
    /// to 11 with less than `KID_HUNGRY_H` hours of energy at rest is brought by its keeper to
    /// food, as a very thirsty one is brought to water: to its village's larder while it holds
    /// food (it is fed from what is kept for winter too), else to the nearest food plant with food
    /// on its land within `OLDER_RANGE` of home, and eats there, until its short-term store is
    /// back above half (`World::starving`). In place of `range8`'s letting it be; its turn-back
    /// holds are cleared when it is so taken; and if the world refuses a very thirsty child's walk
    /// to `range6`'s water, it is brought to the hut's well instead or left be.
    pub store4: bool, pub range9: bool,
    /// `open4` (with `store3`; a labelled world practice, 12.39, after the review of note 11: in
    /// autumn the whole store is kept, so the larder shows no food and minds note it found empty;
    /// those away when winter opens it never see it full again, and two starved with 2–4 GJ in
    /// their larder): at the start of winter (`winter_season`'s first day) each villager's
    /// found-empty notes on its own larder are cleared, as "the village knows the store is open"
    /// (`sim::Sim::open_store`).
    /// `floor4` (the action layer and the walk round water, after the same review): see
    /// `bridge::BridgeCfg::floor4`; in the world, a walk on a bearing keeps its way round water
    /// while its bearing stays within the same 1/32 of a turn (`BEARING_ROUND`), so a mind
    /// asking each think for a slightly different bearing doesn't restart it.
    pub open4: bool, pub floor4: bool,
    /// `store5` (with `store4`; scaffolding, 12.41, the one extra fix after R10's first winter:
    /// villages' larders reached 300–550 MJ a person, half to three-quarters of the goal, with
    /// their trees still half full or more in late autumn; the store was short of hands and days,
    /// not nuts): nut trees' season runs to day `NUT_END5` of the year rather than
    /// `PLANT_SEASON`'s 265. The trees don't only keep what they hold: they go on **growing** nuts
    /// at the season's rate until that day (the season test covers growth and loss alike), so this
    /// adds a month of nut growth into the scaffolding's winter, not just a month of nuts lying
    /// under the trees. That makes winter easier than "nuts last" suggests (the review of note 12).
    /// And fire-tenders join the store when the hearth needs nothing (`bridge::BridgeCfg::store5`).
    pub store5: bool,
    /// Note 14 (R11, the review of note 12; each off by default and hashed only when on):
    /// - `yield5` (labelled practices, 12.39): see `bridge::BridgeCfg::yield5`;
    /// - `range10` (with `range7`; scaffolding): `range7` for every child of `KEEP_D` to `ADULT_D`,
    ///   founders and children born in the run alike, and their keepers' feeding (`keep_fed`)
    ///   too; and a very thirsty child of those ages is brought to water by its keeper as
    ///   `range6` brings a small child (`bring_to_water`), not let go, then walked on home;
    /// - `sight5` (the interface): a thing seen is reported at its flat felt distance (no climb
    ///   term, as dead reckoning measures a walk) and at its bearing rounded to 1/256 of a turn,
    ///   not truncated (`feed::build`);
    /// - `floor5` (the action layer): see `bridge::BridgeCfg::floor5`;
    /// - `hstats` (a measure, never read by a mind): person-ticks of felt hunger at
    ///   `HUNGER_EXPOSED` and `HUNGER_SEVERE` and of reserves under `LEAN_H` hours, by village
    ///   (`Ext13`), for per-season hunger exposure.
    pub yield5: bool, pub range10: bool, pub sight5: bool, pub floor5: bool, pub hstats: bool,
    /// Note 15 (R12, the review of note 14; each off by default and hashed only when on):
    /// - `carry2` (a labelled practice, 12.39): see `bridge::BridgeCfg::carry2`;
    /// - `shore5` (with `shore4`; the action layer and scaffolding): a drink or wash at a lake's
    ///   place is done at the lake: once the body stands in a land patch beside a water patch of
    ///   that same lake (`lakes_lab`), it walks straight to the water there and, within `SHORE5_M`
    ///   of it, drinks or washes (`World::lake_side`), not on to the lake's far place round a bay;
    ///   see `bridge::BridgeCfg::shore5` for the course hold and for walks to a lake to drink;
    /// - `blocked2` (the births rule's measure): a birth that finds no free person slot counts as
    ///   her birth for the gap (`last_birth` is set), so `Ext3::blocked` counts births lost, at most
    ///   one a woman each `BIRTH_GAP`, not every day's draw.
    pub carry2: bool, pub shore5: bool, pub blocked2: bool,
    /// The vital-rate fixes (`research/mind-lab/vital-rates-fixes.md` in the private store), each
    /// a labelled world rule, off by default and hashed only when on:
    /// - `handover` (with `births`): no cliff at `ADULT_D`: from `HANDOVER_FROM` (8) to
    ///   `HANDOVER_TO` (14) a child's keeper gives it a falling share of what it burns and loses
    ///   (`handover_share`: all of it at 8, none at 14), so it must forage the rest, unless it is in
    ///   need (starving or very thirsty: then what it lacks, as before); under 8 as before;
    ///   children of 12 to 13 (engine adults) keep a keeper (`keeper`) for that share;
    /// - `senesce` (with `births`): old age is a hazard, not a uniform lifespan: a lifespan is drawn
    ///   from the Gompertz (senescent) term of the average forager's Siler fit (`SENESCE_S`), and a
    ///   founder's is drawn given the age it starts at (`senesce_life`); no wall;
    /// - `fecund` (with `births`): a woman's daily chance of a birth by her age (`FECUND_Q`, a
    ///   fitted natural-fertility curve), times her energy status (`fecund_energy`: her reserves
    ///   between lean, `LEAN_H` at rest, and the set point `FAT_SET`), past `BIRTH_GAP` since her
    ///   last; the `BIRTH_FAT`, `VILLAGE_FED`, 16-to-42 and `BIRTH_CHANCE` gates are not used;
    /// - `unshield` (with `births`): care without rule-made immunity: a carried child's core is no
    ///   longer set to its carer's; it is warmed by her body through the part of its skin held
    ///   against her (`HOLD`), heat she loses (`held_heat`); a predator's strike kills a child in
    ///   fewer strikes the smaller it is (`strikes_to_kill`), so an unguarded child can be taken.
    pub handover: bool, pub senesce: bool, pub fecund: bool, pub unshield: bool,
    /// The thirst fix (`research/mind-lab/thirst-time-to-harm.md`): `harm1`: the body's senses also
    /// say how near each lethal limit is (`sense::BodyState::harm`, `World::harm_felt`), on the
    /// felt needs' scale past their old cap, so the felt needs track the body to lethal.
    pub harm1: bool,
    /// The pull past the cap (`research/mind-lab/thirst-time-to-harm.md`, addendum): `harm2`: the
    /// body's senses also say how long it has before each lethal limit while walking
    /// (`sense::BodyState::harm_w`, `World::harm_walk_secs`). Only with `harm1` (`sim::Setup::of`
    /// turns it off without).
    pub harm2: bool,
    /// The search held (`research/mind-lab/thirst-time-to-harm.md`, the harm3 addendum): `harm3`:
    /// the world reads nothing of it; it is here to be hashed with the run (`bridge::BridgeCfg::harm3`
    /// does the work). Only with `harm1` and `harm2` (`sim::Setup::of` turns it off without).
    pub harm3: bool,
    /// A small child kept near an adult (`near3`, `research/mind-lab/child-larder-and-day-stages.md`
    /// in the store; a labelled world rule, with `range2` or `range3`): a child of 3 to 5
    /// (`CARE_D` to `NEAR3_D`) more than `NEAR3_M` from every adult of its village is walked to
    /// the nearest, until within half that (woken, if it lay down), while that adult goes no
    /// faster than half the child's pace, as a parent waits for a child; that adult is its carer
    /// (whom it may walk to unseen), and goes no faster than the child while it is near. Hunger and thirst
    /// (`range9`, `range6`) still go first. Before, such a child was walked back only beyond
    /// `CHILD_RANGE` of every adult and of home.
    pub near3: bool,
    /// A child's hunger by its own size and age (`kidgut`, with `births`; `World::fed_felt`): a
    /// body rule. Felt hunger read a child's short-term store against an adult's, so a newborn's
    /// rose by 26 per mille a day unfed and took 19 days to reach its cap; now it follows a missed
    /// feed within hours.
    pub kidgut: bool,
    /// Decision 24 (`wild::vital`): its parts, one bit each (`vital::BIRTH24`, …); hashed under a
    /// two-byte tag only when any is on.
    pub d24: u8,
    /// WO23 (`aggr`, `aggrnull`, `aggrnorm0`; `wild::conflict`): contests between people. The
    /// world's side: the contest acts (display, threat with a shout, shove) and their postures, a
    /// strike at a person that can wound and kill (`Cause::Violence`), and people seen at their
    /// size (a child looks smaller).
    pub aggr: bool,
    /// Decision 25 (`stand`; `mind::Config::stand_choice`): a body can lie on the ground (after a
    /// fall, or coming round from a faint: `World::fall`, `World::faint`); it feels it
    /// (`BodyState::lying`), and stands up only when its mind chooses to (`Act::GetUp`), unless it
    /// can't yet (a faint's lost capacity). Lying, it doesn't walk, and does only what is in reach.
    pub stand: bool,
    /// WO23 (`bad1`, `bad2`, `bad3`, with `badhi`; R21, the lead's rulings of 26 Dec): fight
    /// wounds can go bad (`fv_wounds::Wounds::draw_course`): bits `fv_wounds::BAD_BELLY`,
    /// `BAD_OPEN`, `BAD_REST`; `badhi` takes the high end of each guessed share. Hashed only when on.
    pub bad: u8, pub badhi: bool,
    /// WO23 (`depthlo`, `depthhi`; R21, the lead's ruling): an armed blow's wound from its energy
    /// and angle (`fv_wounds::depth`), against this resistance (mJ per cm: 800 or 2 200, the ends
    /// of R21's constructed range), in place of `ARMED_WOUND` and `ARMED_DEEP`. 0: off. Hashed only
    /// when on. Given both, the last wins.
    pub depth_f: u32,
    /// `refuse2` (brains, 27 Dec; store `runs/water-choice/README.md`, slot 150): an order the body
    /// can't carry out is refused the tick it is given (`Outcome::Refused`, the order dropped), as
    /// a walk the ground won't allow already is: any order while down, and a walk, or an act
    /// needing a walk, at a thing that doesn't resolve or can't be walked to (not a place, not in
    /// sight). Before, the world did nothing and told the mind nothing, so it sent the same order
    /// at each think: a woman bitten down lay 18 hours with an order to drink. Tag `0x014b`.
    pub refuse2: bool,
    /// `warm2` (lead notes wio5, ryx8, 6s7s): a hearth warms as a fire does, not in a straight line
    /// to nothing at 20 m. Its radiant share (`WARM_CHI`, from fv-core's burner) of its heat falls with
    /// the square of the distance, on the side facing it (`warm_side`, cm²; a guess) at `WARM_ABS`
    /// absorbed, and reaches the body's limits for pain and burns as burning land does. A hut's
    /// shelter warms the air `warm_hut` (d°C; a guess), and each sleeper lying within 1 m of another
    /// loses `warm_huddle` per mille less heat, for up to two (a guess, from animal huddling). A walk
    /// to a hearth ends where the body is warm (its skin's heat flow at or above nothing) or at 1 m;
    /// a sleeper within `WARM_SHIFT` of a lit hearth edges 1 m nearer when cold, and away when
    /// sweating. Hashed under `0x015c` with the three guesses when on.
    pub warm2: bool, pub warm_hut: i32, pub warm_huddle: i32, pub warm_side: i32,
    /// `touchfelt` (lead note 6nrq): a sleeper's feed carries the bodies lying against it
    /// (`Feed::touch`), so relief can credit a neighbour for the cold it eased. Hashed under `0x015f`.
    pub touch: bool,
    /// Lead notes kln3, 2zd5 (`fuelwet`, 0x0167): a hearth's fuel, its tinder and dead wood have
    /// their own wetness, wetted by rain and dried by the air (and the fire), as dead fuel's
    /// timelag classes do (`ExtWet`). Lighting reads the fuel and tinder, not the sky; a lit
    /// hearth drowns when the rain falling on it takes more heat to boil off than the fire gives;
    /// the hut no longer cuts the hearth's wind (it stands 6 m out in the open).
    pub fuelwet: bool,
    /// Lead notes kln3, 2zd5 (`woodland`, 0x0168): woodland holds dead wood where it grows. One dense
    /// patch in 8 (vegetation `WOOD3_VEG` and over) is a wood stand, holding and gaining the fine
    /// dead wood of its patch (`WOOD3_FALL_G`, `WOOD3_CAP`) and full at the start.
    pub wood3: bool,
    /// Lead notes s5fv, f557 (`fvweather`, 0x0169): one weather. The sky is fv-weather's Lyneham,
    /// hour by hour (`sky`): rain, cloud and wind each hour, the day's low and high, in place of
    /// the lab's own 3-hour chain, cold snaps and seasonal temperatures (the old chain rained in a
    /// third of all hours, some 9 500 mm a year; Lyneham has about 700 mm).
    pub fvweather: bool,
    /// Lead note uxhv (`plants4`, 0x0173): a fault fix, on in every mode (`noplants4` turns it off).
    /// Food plant places were made four times sparser (`terrain::PLANT_THIN`, about 6 Dec, a try
    /// against a full workspace in long-sims note 02) after their stock and growth were set, and
    /// nothing gave each place more. With it each holds and grows `PLANT_THIN` times as much.
    /// The source is thin: Doerfler 2022 (MAN 60) puts temperate Mesolithic foragers at about 0.11
    /// people a km2 at the land's limit, from a search summary only, not read; that needs about
    /// 0.34 GJ a km2 a year eaten. Without it the valley grows about 0.1 GJ a km2 a year, with it
    /// about 0.4 (store `research/mind-lab/runs/yield-check`).
    pub plants4: bool,
    /// Lead notes dtk7, d5wt (`riverside`, 0x0179; with `shore4`): water you stand in or beside
    /// can be drunk, a river as a lake. A drink or wash at a river's place (`What::Reach`) is done
    /// where the body stands on a river patch of the same watercourse (one drains into the other,
    /// `Terrain::down`), or on land beside one within `SHORE5_M` of its water, as `shore5` does for
    /// a lake; beside it and farther, the body walks straight to that water first. The water is
    /// the place's: a dry reach (amount 0) gives none. Before, a river was drunk only within reach
    /// of its places, one in about nine of its patches (`terrain::REACH_EVERY`): a person could
    /// stand in a river 500 m from its nearest place, thirsty, all day (seed 1, body 143).
    pub riverside: bool }
/// `warm2`: fv-core's radiant share of a wood flame's heat, per mille (its gas burner at 15 kW sends
/// 0.274 of its gross heat as flame light; cellulosic flames 0.20-0.28).
pub const WARM_CHI: i64 = 274;
/// `warm2`: the share of radiant heat a body's skin and clothes absorb, per mille (a guess).
pub const WARM_ABS: i64 = 950;
/// `warm2`: how near a lit hearth a sleeper must lie to edge nearer or away by what it feels.
pub const WARM_SHIFT: Metres = Metres(12);
impl Default for Switches { fn default() -> Self { Switches { fire: true, predators: true, snaps: true, lakes: false, fire2: false, food2: false, wells: 0, larder: false, hunt2: false, fire3: false, larder2: false, hunters: false, births: false, winter: false, lethal: false, bfast: false, wind2: false, snow: false, soak2: false, hearth2: false, store2: false, kin2: false, lethal2: false, wstats: false, lakes2: false, digest: false, ages: false, store3: false, hunters3: false, lakes3: false, pace2: false, range: false, orphans: false, range2: false, shore3: false, range3: false, range4: false, floor2: false, range5: false, range6: false, shore4: false, range7: false, range8: false, heal2: false, store4: false, range9: false, open4: false, floor4: false, store5: false, yield5: false, range10: false, sight5: false, floor5: false, hstats: false, carry2: false, shore5: false, blocked2: false, handover: false, senesce: false, fecund: false, unshield: false, harm1: false, harm2: false, harm3: false, near3: false, kidgut: false, d24: 0, aggr: false, stand: false, bad: 0, badhi: false, depth_f: 0, refuse2: false, warm2: false, warm_hut: 40, warm_huddle: 150, warm_side: 4000, touch: false, fuelwet: false, wood3: false, fvweather: false, plants4: false, riverside: false } } }
/// The wind a body's heat loss feels is the wind where the body is, not the weather's 10 m wind
/// with this sub-step's gust (store `research/mind-lab/cold-trace.md` and `wip/windbody/`).
/// - **Height.** The weather's wind (`World::wind_at`, like `fv-weather-hourly`'s) is at 10 m.
///   Over short grass the mean wind falls with height as the log profile of FAO-56 (Allen et al.
///   1998, ch. 3, eq. 47), `u(z) = u10 × ln((z - d) / z0) / ln((10 - d) / z0)`, for 12 cm grass:
///   d = 2/3 h = 0.08 m and z0 = 0.123 h = 0.01476 m for h = 0.12 m (FAO-56 ch. 2, eq. 4 and the
///   reference surface; eq. 47's 4.87 = ln(1.92/z0), 67.8 = 1/z0 and 5.42 = d/z0 are the same two
///   numbers). A body standing or walking feels it at about 1 m, its middle (×0.635; the
///   wind-chill index of JAG/TI 2001 takes 1.5 m, ×0.70 here). Lying, its middle is about 0.25 m
///   up, inside the grass's roughness sublayer (about 2-3 h deep [U]), where the log law no longer
///   holds and overstates the fall; it feels the wind at the sublayer's top, 3 h = 0.36 m
///   (×0.452), never less (`body_wind`). A carried child feels it at its carrier's height.
/// - **Which wind the heat law wants.** The conductance's wind term (+0.8 % per dm/s) has no
///   source in the code or its notes; it was not fitted to a 10 m wind (as a wind-chill index
///   is). The conductance stands for clothing (store `clothes-and-tee.md`: 3.5 W/K is about
///   3.3 clo by ISO 9920), whose wind corrections take the air's speed at the body. So the profile
///   is kept.
/// - **Mean, not gust.** Heat loss over a tick follows the mean wind: the gust term of `wind_at`
///   is left out (`World::wind_mean_at`).
/// - **Exposure.** The weather's wind is open ground's, so open ground is ×1.0. Below its
///   surroundings the patch keeps `wind_at`'s shelter (down to ×0.3); above them a top speeds the
///   wind up by 1.2 ‰ per metre (Taylor and Lee 1984, "Simple guidelines for estimating wind speed
///   variations due to small scale topographic features", Climatological Bulletin 18(2), 3-32,
///   eq. 10: ΔS_max = 1.6 h/L for a 3D hill, 2 h/L for a 2D ridge; L [U] taken as 1.35 km, half
///   the 9 × 9-patch window `expo` is measured against), up to ×1.6 at 500 m (`wind_mean_at`),
///   not `wind_at`'s 6 ‰ (×2.2 at 200 m).
/// Read only by the body's heat flow (`body_tick`) and a held child's (`held_heat`); the senses,
/// fire, drying and smell keep `wind_at`. Always on (a correction, not a part).
/// The log profile's factor, per mille of the 10 m wind, at a standing body's middle
/// (1 m: ln(0.92 / 0.01476) / ln(9.92 / 0.01476) = 0.635) and a lying one's (the roughness
/// sublayer's top, 0.36 m: 0.452).
pub const WIND_STAND: i32 = 635;
pub const WIND_LIE: i32 = 452;
/// A top's speed-up, per mille a metre above its surroundings (6/5 = 1.2), and the most it gives.
pub const TOP_PM_PER_M: i32 = 6;
pub const TOP_PM_DIV: i32 = 5;
pub const TOP_MAX: i32 = 1600;
/// The wind (dm/s) a body feels, from the 10 m mean wind at its patch.
pub fn body_wind(mean_dms: i32, lying: bool) -> i32 { mean_dms * if lying { WIND_LIE } else { WIND_STAND } / 1000 }
impl Switches {
    /// How many times the set stock and growth each food plant place holds (`plants4`).
    pub fn plant_x(&self) -> i32 { if self.plants4 { super::terrain::PLANT_THIN as i32 } else { 1 } }
}
impl Hash for Switches {
    fn hash<H: Hasher>(&self, h: &mut H) {
        self.fire.hash(h); self.predators.hash(h); self.snaps.hash(h);
        if self.lakes { 0x1au8.hash(h); }
        if self.fire2 { 0x1bu8.hash(h); }
        if self.food2 { 0x1cu8.hash(h); }
        if self.wells != 0 { (0x1du8, self.wells).hash(h); }
        if self.larder { 0x1eu8.hash(h); }
        if self.hunt2 { 0x1fu8.hash(h); }
        if self.fire3 { 0x20u8.hash(h); }
        if self.larder2 { 0x21u8.hash(h); }
        if self.hunters { 0x22u8.hash(h); }
        if self.births { 0x23u8.hash(h); }
        if self.winter { 0x24u8.hash(h); }
        if self.lethal { 0x25u8.hash(h); }
        if self.bfast { 0x26u8.hash(h); }
        for (on, tag) in [(self.wind2, 0x27u8), (self.snow, 0x28), (self.soak2, 0x29), (self.hearth2, 0x2a), (self.store2, 0x2b), (self.kin2, 0x2c), (self.lethal2, 0x2d), (self.wstats, 0x2e), (self.lakes2, 0x2f), (self.digest, 0x30), (self.ages, 0x31), (self.store3, 0x32), (self.hunters3, 0x33),
            (self.lakes3, 0x34), (self.pace2, 0x35), (self.range, 0x36), (self.orphans, 0x37), (self.range2, 0x38), (self.shore3, 0x39), (self.range3, 0x3a), (self.range4, 0x3b), (self.floor2, 0x3c), (self.range5, 0x3d), (self.range6, 0x3e), (self.shore4, 0x3f), (self.range7, 0x40), (self.range8, 0x41), (self.heal2, 0x42), (self.store4, 0x43), (self.range9, 0x44), (self.open4, 0x45), (self.floor4, 0x46), (self.store5, 0x47), (self.yield5, 0x48), (self.range10, 0x49), (self.sight5, 0x4a), (self.floor5, 0x4b), (self.hstats, 0x4c), (self.carry2, 0x4d), (self.shore5, 0x4e), (self.blocked2, 0x4f), (self.handover, 0x50), (self.senesce, 0x51), (self.fecund, 0x52), (self.unshield, 0x53), (self.harm1, 0x54), (self.harm2, 0x55), (self.harm3, 0x56), (self.near3, 0x57)] { if on { tag.hash(h); } }
        if self.d24 != 0 { (0xd24u16, self.d24).hash(h); }
        // (WO23's tags are 0x70–0x7F, agreed with the brains worker.)
        if self.aggr { 0x70u8.hash(h); }
        if self.stand { 0x58u8.hash(h); }
        if self.bad != 0 { (0x7bu8, self.bad, self.badhi).hash(h); }
        if self.depth_f != 0 { (0x7cu8, self.depth_f).hash(h); }
        if self.refuse2 { 0x014bu16.hash(h); }
        if self.warm2 { (0x015cu16, self.warm_hut, self.warm_huddle, self.warm_side).hash(h); }
        if self.touch { 0x015fu16.hash(h); }
        if self.fuelwet { 0x0167u16.hash(h); }
        if self.wood3 { 0x0168u16.hash(h); }
        if self.fvweather { 0x0169u16.hash(h); }
        if self.plants4 { 0x0173u16.hash(h); }
        if self.riverside { 0x0179u16.hash(h); }
        if self.kidgut { 0x59u8.hash(h); }
    }
}

/// Decision 25 (`stand`): one body on the ground: since when (s), and the time before which it
/// can't stand (a faint's lost capacity; `since` for a plain fall). `ups` counts its rises, and
/// `refused` its tries to stand while it couldn't.
#[derive(Clone, Copy, Debug, Default, Hash, PartialEq, Eq)]
pub struct Lie { pub down: bool, pub since: u64, pub weak_until: u64, pub ups: u32, pub refused: u32 }

/// `fuelwet`: moisture, in hundredths of a per mille of the dry wood's mass (so a slow drying still
/// moves it each tick), of each place's dead wood (a stand's or
/// tree's lying wood, a hearth's fuel), of each hearth's tinder, and of the wood each body carries.
/// Empty until first used (then every entry starts at the air's balance, `wet_emc`). A hearth's
/// pile has two (note 3kk9): `place` is its core and `skin` its outside, the first
/// `PILE_SKIN_G` g; rain wets the skin, and the core follows the skin slowly.
#[derive(Clone, Debug, Default, Hash, PartialEq, Eq)]
pub struct ExtWet { pub place: Vec<i32>, pub tinder: Vec<i32>, pub carry: Vec<i32>, pub skin: Vec<i32> }

/// World-side counts for measures (never read by a mind).
#[derive(Clone, Debug, Default, Hash, PartialEq, Eq)]
pub struct WorldStats {
    pub fires_started: u32, pub lightning: u32, pub escaped_hearths: u32, pub spotting: u32, pub patches_burnt: u32,
    pub attacks: u32, pub kills_game: u32, pub hunts_hit: u32, pub lit_ok: u32, pub lit_failed: u32, pub snaps: u32,
    pub wood_burnt_g: i64, pub heat_kj: i64,
}

/// State the world corrections and seeded know-how add (long-sims note 03). Empty unless a mode
/// uses it, and then hashed; an empty one hashes nothing, so earlier runs keep their hashes.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Ext {
    /// Per body, the side a walk blocked by water is following the shore on (−1, 0 none, +1).
    pub detour: Vec<i8>,
    /// World correction `fire2`: how far (mm) the fire front has crept into each patch not yet
    /// alight, sorted by patch.
    pub front: Vec<(u32, i64)>,
    /// Switch `wells`: who carries a water skin, the water each carries (ml), and the books of
    /// carried water (ml): filled from sources, poured into stores, spilt, drunk from stores.
    pub skin: Vec<bool>, pub water: Vec<i32>, pub filled: i64, pub poured: i64, pub spilt: i64, pub store_drunk: i64,
    /// Switch `larder`: what was put in the larders at the start, and eaten from them (kJ).
    pub larder0: i64, pub larder_eaten: i64,
}
impl Hash for Ext {
    fn hash<H: Hasher>(&self, h: &mut H) {
        if *self == Ext::default() { return; }
        0xe7u8.hash(h); self.detour.hash(h); self.front.hash(h);
        (&self.skin, &self.water, self.filled, self.poured, self.spilt, self.store_drunk, self.larder0, self.larder_eaten).hash(h);
    }
}

/// State note 04's switches add. Empty unless a mode uses it, and then hashed (and saved, by
/// `wild::save`, only for modes that use it), so earlier runs and files are unchanged.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Ext2 {
    /// `hunt2`: per herd, how tired it is from running (ticks of flight, resting off).
    pub herd_tired: Vec<i32>,
    /// `larder2`: stored food spoilt (kJ).
    pub larder_spoilt: i64,
    /// `hunters`: meat each body carries (kJ), and the books of carried meat (kJ): taken from
    /// carcasses, put into larders, dropped (put down with no larder in reach).
    pub meat: Vec<i32>, pub meat_taken: i64, pub meat_put: i64, pub meat_dropped: i64,
}
impl Hash for Ext2 {
    fn hash<H: Hasher>(&self, h: &mut H) {
        if *self == Ext2::default() { return; }
        0xe8u8.hash(h); self.herd_tired.hash(h); self.larder_spoilt.hash(h);
        (&self.meat, self.meat_taken, self.meat_put, self.meat_dropped).hash(h);
    }
}

/// Note 06: a birth (world days; persons by their unique number and slot) and how far the
/// child's beliefs were from its mother's at birth (`wild::sim::belief_gap`: concept links, mean
/// per mille difference; places, per mille of the union not shared).
#[derive(Clone, Debug, Default, Hash, PartialEq, Eq)]
pub struct BirthRec { pub day: u32, pub uid: u32, pub slot: u32, pub mother: u32, pub mother_slot: u32, pub village: u8, pub gap_links: i32, pub gap_places: i32 }
/// Note 06: a death: when, who, of what (`Cause::ix`), at what age (days), of which village.
#[derive(Clone, Debug, Default, Hash, PartialEq, Eq)]
pub struct DeathRec { pub day: u32, pub uid: u32, pub slot: u32, pub cause: u8, pub age: i32, pub village: u8 }

/// State note 06's switches add (`births`, `winter`). Empty unless a mode uses it, and then hashed.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Ext3 {
    /// `births`, per person slot: the person's unique number (founders: their slot), sex, day of
    /// birth (world days; founders before 0), lifespan (days), the day of her last birth, the
    /// slot of the one who carries and feeds this child (`NOBODY`: none), its mother's number, and
    /// whether its death is in the log.
    pub uid: Vec<u32>, pub female: Vec<bool>, pub born: Vec<i32>, pub life: Vec<i32>, pub last_birth: Vec<i32>, pub carer: Vec<u32>, pub mother: Vec<u32>, pub logged: Vec<bool>,
    pub next_uid: u32,
    /// The world day people's daily rules last ran (births, coming of age).
    pub day_done: u32,
    pub births: Vec<BirthRec>, pub deaths: Vec<DeathRec>,
    /// Births that found no free person slot.
    pub blocked: u32,
    /// The books of what carers gave children (J, ml), at birth and while carrying them, and what
    /// the children got (equal by construction: a check).
    pub given_j: i64, pub given_ml: i64, pub got_j: i64, pub got_ml: i64,
    /// `winter`: nuts each body carries (kJ), their books (gathered, put into larders, dropped),
    /// each larder's dried food (kJ, part of its amount) and what of it spoilt.
    pub nuts: Vec<i32>, pub nuts_taken: i64, pub nuts_put: i64, pub nuts_dropped: i64, pub dried: Vec<i64>, pub dried_spoilt: i64,
}
impl Hash for Ext3 {
    fn hash<H: Hasher>(&self, h: &mut H) {
        if *self == Ext3::default() { return; }
        0xe9u8.hash(h);
        (&self.uid, &self.female, &self.born, &self.life, &self.last_birth, &self.carer, &self.mother, &self.logged).hash(h);
        (self.next_uid, self.day_done, &self.births, &self.deaths, self.blocked, self.given_j, self.given_ml, self.got_j, self.got_ml).hash(h);
        (&self.nuts, self.nuts_taken, self.nuts_put, self.nuts_dropped, &self.dried, self.dried_spoilt).hash(h);
    }
}
pub const NOBODY: u32 = u32::MAX;

/// Note 07 (`lakes2`): a walk round water: the patches still to pass (empty: not going round),
/// what the walk is for (a handle, or a walk's bearing), the goal it was found for, and the
/// sub-steps spent on it.
#[derive(Clone, Debug, Default, Hash, PartialEq, Eq)]
pub struct Follow { pub path: Vec<u32>, pub key: u64, pub gx: i32, pub gy: i32, pub subs: u32 }
/// `lakes2`: a way on the ground from patch `a` to patch `b`, avoiding lake patches (8 ways, a
/// breadth-first search in a box round both with `LAND_PATH_MARGIN` patches spare), as the patches
/// to pass after `a`; `None` if there is none in the box.
/// `riverside`: do patches `a` and `b` lie on one watercourse, the one draining (through any
/// number of patches, `Terrain::down`) into the other? The drainage has no loops; a chain ends off
/// the map, and none is longer than the map has patches.
pub fn same_course(tr: &Terrain, a: usize, b: usize) -> bool {
    let reaches = |from: usize, to: usize| { let mut p = from; for _ in 0..tr.down.len() { if p == to { return true; } let d = tr.down[p]; if d == u32::MAX || d as usize == p { return false; } p = d as usize; } false };
    reaches(a, b) || reaches(b, a)
}
pub fn land_path(tr: &Terrain, a: usize, b: usize) -> Option<Vec<u32>> {
    let (ax, ay, bx, by) = (a as i32 % tr.w, a as i32 / tr.w, b as i32 % tr.w, b as i32 / tr.w);
    let m = LAND_PATH_MARGIN;
    let (x0, y0, x1, y1) = ((ax.min(bx) - m).max(0), (ay.min(by) - m).max(0), (ax.max(bx) + m).min(tr.w - 1), (ay.max(by) + m).min(tr.h - 1));
    let bw = (x1 - x0 + 1) as usize;
    let n = bw * (y1 - y0 + 1) as usize;
    let at = |x: i32, y: i32| (y - y0) as usize * bw + (x - x0) as usize;
    let mut from = vec![u32::MAX; n];
    let mut q = std::collections::VecDeque::new();
    from[at(ax, ay)] = at(ax, ay) as u32; q.push_back((ax, ay));
    while let Some((x, y)) = q.pop_front() {
        if (x, y) == (bx, by) { break; }
        for (dx, dy) in [(1, 0), (-1, 0), (0, 1), (0, -1), (1, 1), (1, -1), (-1, 1), (-1, -1)] {
            let (nx, ny) = (x + dx, y + dy);
            if nx < x0 || ny < y0 || nx > x1 || ny > y1 || from[at(nx, ny)] != u32::MAX { continue; }
            let p = tr.idx(nx, ny);
            // (A diagonal step needs both sides clear, so it can't cut a lake's corner.)
            let ok = |xx: i32, yy: i32| tr.water[tr.idx(xx, yy)] != 2 || (xx, yy) == (bx, by);
            if !ok(nx, ny) || (dx != 0 && dy != 0 && (!ok(x + dx, y) || !ok(x, y + dy))) { let _ = p; continue; }
            from[at(nx, ny)] = at(x, y) as u32; q.push_back((nx, ny));
        }
    }
    if from[at(bx, by)] == u32::MAX { return None; }
    let mut path = vec![];
    let mut c = at(bx, by);
    while c != at(ax, ay) { let (x, y) = (x0 + (c % bw) as i32, y0 + (c / bw) as i32); path.push(tr.idx(x, y) as u32); c = from[c] as usize; }
    path.reverse();
    Some(path)
}
/// Note 09 (`lakes3`): a patch that is lake, in `land_pieces`.
pub const NO_LAND: u32 = u32::MAX;
/// `lakes3`: label each patch with its piece of dry land: patches joined by a step a walk can take
/// (8 ways; a diagonal step needs both sides clear, as in `land_path`); lake is `NO_LAND`.
pub fn land_pieces(tr: &Terrain) -> Vec<u32> {
    let n = tr.water.len();
    let mut lab = vec![NO_LAND; n];
    let mut next = 0u32;
    let mut q = std::collections::VecDeque::new();
    for s in 0..n {
        if tr.water[s] == 2 || lab[s] != NO_LAND { continue; }
        lab[s] = next; q.push_back(s);
        while let Some(p) = q.pop_front() {
            let (x, y) = (p as i32 % tr.w, p as i32 / tr.w);
            for (dx, dy) in [(1, 0), (-1, 0), (0, 1), (0, -1), (1, 1), (1, -1), (-1, 1), (-1, -1)] {
                let (nx, ny) = (x + dx, y + dy);
                if nx < 0 || ny < 0 || nx >= tr.w || ny >= tr.h { continue; }
                let k = tr.idx(nx, ny);
                if tr.water[k] == 2 || lab[k] != NO_LAND { continue; }
                if dx != 0 && dy != 0 && (tr.water[tr.idx(x + dx, y)] == 2 || tr.water[tr.idx(x, y + dy)] == 2) { continue; }
                lab[k] = next; q.push_back(k);
            }
        }
        next += 1;
    }
    lab
}
/// `shore3`: label each lake patch with its lake (patches of lake joined side to side), others
/// `NO_LAND`.
pub fn lake_pieces(tr: &Terrain) -> Vec<u32> {
    let n = tr.water.len();
    let mut lab = vec![NO_LAND; n];
    let mut next = 0u32;
    let mut q = std::collections::VecDeque::new();
    for s in 0..n {
        if tr.water[s] != 2 || lab[s] != NO_LAND { continue; }
        lab[s] = next; q.push_back(s);
        while let Some(p) = q.pop_front() {
            let (x, y) = (p as i32 % tr.w, p as i32 / tr.w);
            for (dx, dy) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
                let (nx, ny) = (x + dx, y + dy);
                if nx < 0 || ny < 0 || nx >= tr.w || ny >= tr.h { continue; }
                let k = tr.idx(nx, ny);
                if tr.water[k] != 2 || lab[k] != NO_LAND { continue; }
                lab[k] = next; q.push_back(k);
            }
        }
        next += 1;
    }
    lab
}
/// `lakes3`: a way on the ground from patch `a` to patch `b` over the whole map, avoiding lake
/// patches (`b` itself may be lake, reached from the shore), as the patches to pass after `a`:
/// the shortest by an A* search (steps of 10, diagonals 14; ties broken by patch number, so the
/// same everywhere). `None` if `b` can't be reached from `a`'s piece of land (`land_pieces`).
pub fn way_round(tr: &Terrain, land: &[u32], a: usize, b: usize) -> Option<Vec<u32>> {
    if land.is_empty() || land[a] == NO_LAND || a == b { return None; }
    let piece = land[a];
    let (bx, by) = (b as i32 % tr.w, b as i32 / tr.w);
    let ok = |x: i32, y: i32| tr.water[tr.idx(x, y)] != 2 || (x, y) == (bx, by);
    if tr.water[b] == 2 {
        // (A goal out on a lake is reached only from a shore patch of my piece of land beside it.)
        let near = [(1, 0), (-1, 0), (0, 1), (0, -1), (1, 1), (1, -1), (-1, 1), (-1, -1)].iter().any(|&(dx, dy)| { let (x, y) = (bx + dx, by + dy); x >= 0 && y >= 0 && x < tr.w && y < tr.h && land[tr.idx(x, y)] == piece });
        if !near { return None; }
    } else if land[b] != piece { return None; }
    let h = |x: i32, y: i32| { let (dx, dy) = ((x - bx).abs() as u32, (y - by).abs() as u32); 10 * dx.max(dy) + 4 * dx.min(dy) };
    let n = tr.water.len();
    let mut g = vec![u32::MAX; n];
    let mut from = vec![u32::MAX; n];
    let mut open = std::collections::BinaryHeap::new();
    let (ax, ay) = (a as i32 % tr.w, a as i32 / tr.w);
    g[a] = 0; open.push(std::cmp::Reverse((h(ax, ay), a as u32)));
    while let Some(std::cmp::Reverse((fc, p))) = open.pop() {
        let p = p as usize;
        let (x, y) = (p as i32 % tr.w, p as i32 / tr.w);
        if fc > g[p] + h(x, y) { continue; }
        if p == b { break; }
        for (dx, dy) in [(1, 0), (-1, 0), (0, 1), (0, -1), (1, 1), (1, -1), (-1, 1), (-1, -1)] {
            let (nx, ny) = (x + dx, y + dy);
            if nx < 0 || ny < 0 || nx >= tr.w || ny >= tr.h || !ok(nx, ny) { continue; }
            if dx != 0 && dy != 0 && (!ok(x + dx, y) || !ok(x, y + dy)) { continue; }
            let k = tr.idx(nx, ny);
            let gk = g[p] + if dx != 0 && dy != 0 { 14 } else { 10 };
            if gk < g[k] { g[k] = gk; from[k] = p as u32; open.push(std::cmp::Reverse((gk + h(nx, ny), k as u32))); }
        }
    }
    if g[b] == u32::MAX { return None; }
    let mut path = vec![];
    let mut c = b;
    while c != a { path.push(c as u32); c = from[c] as usize; }
    path.reverse();
    Some(path)
}
/// Note 09: the added state (each part's, empty unless on; hashed and saved only then):
/// `lakes3`: per body, the walk found to have no way round (its key) and the sub-steps spent
/// following the shore for it; walks refused by the world and walks the bridge held back
/// (`bridge::BridgeCfg::refused`), in person-ticks; per body, ticks running its walk was refused,
/// and the most ever. `range`: per body, being walked back; person-ticks of it. `orphans`: per
/// carried child, the adult sent to fetch it (`NOBODY`: none); fetches started and done.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Ext9 {
    pub shore: Vec<(u64, u32)>, pub refused: u64, pub held: u64, pub run: Vec<u16>, pub run_max: u32,
    pub back: Vec<bool>, pub back_ticks: u64,
    pub fetch: Vec<u32>, pub fetches: u32, pub fetched: u32,
}
impl Hash for Ext9 {
    fn hash<H: Hasher>(&self, h: &mut H) {
        if *self == Ext9::default() { return; }
        0x9au8.hash(h);
        (&self.shore, self.refused, self.held, &self.run, self.run_max, &self.back, self.back_ticks, &self.fetch, self.fetches, self.fetched).hash(h);
    }
}
/// Note 09 (`pace2`, a body rule): a child's walking pace, per mille of its adult pace, by age:
/// half at 3 (`CARE_D`), rising evenly to the whole at 12 (`ADULT_D`). In short gait trials a
/// 3-year-old walks at about two-thirds of an adult's speed and a 7-year-old at about 85%
/// (Sutherland et al., "The development of mature gait", *J. Bone Joint Surg.* 62-A, 1980); over
/// a day's travel children tire and slow adults down (!Kung adults' complaint, Blurton Jones,
/// Hawkes and Draper, "Foraging returns of !Kung adults and children: why didn't !Kung children
/// forage?", *J. Anthropological Research* 50, 1994), so sustained pace is taken lower.
pub fn child_pace(pace: i32, age: i32) -> i32 {
    if age >= ADULT_D { return pace; }
    let a = (age - CARE_D).max(0) as i64;
    (pace as i64 * (500 + 500 * a / (ADULT_D - CARE_D) as i64) / 1000) as i32
}
/// Note 09 (`range`): children of 3 to this age (days) are kept close.
pub const KEEP_D: i32 = 8 * 365;
/// `range`: how far (m) a child under `KEEP_D` may be from both its home hut and its carer before
/// it is walked back; it is walked back until within half of it. Foragers' young children stay by
/// camp or with an adult: !Kung children foraged only where they could be kept in sight, and
/// unaccompanied Hadza children of 5 to 10 gathered mostly within 200 m of camp, though with
/// adults they went 5–6 km (Blurton Jones, Hawkes and Draper 1994, above). A kilometre is a
/// generous "in sight of camp", and within it of a carer is "with an adult".
pub const CHILD_RANGE: Metres = Metres(1_000);
/// `kidgut`: hours without food in which a fed child of this age (days) comes to its strongest
/// hunger: `INFANT_GUT_H` under a year, then evenly up to an adult's own at `ADULT_D`
/// (`FED_CAP / 2` at `REST_BURN_W`, 46 h). That the young run short sooner is sourced (van Veen et
/// al. 2011, Pediatrics, doi 10.1542/peds.2010-1706, abstract: the younger the child, the faster glucose falls and ketones
/// rise in a fast); the even rise is [U].
pub fn kid_gut_h(age: i32) -> i64 {
    let grown = FED_CAP / 2 / REST_BURN_W / HOUR as i64;
    let (from, to) = (super::vital::MILK_D as i64, ADULT_D as i64);
    INFANT_GUT_H + (grown - INFANT_GUT_H) * (age as i64 - from).clamp(0, to - from) / (to - from)
}
/// `kidgut`: an infant's: it feeds every 2 to 4 hours (CDC, "How much and how often to
/// breastfeed"), so this is about four missed feeds [U].
pub const INFANT_GUT_H: i64 = 12;
/// `near3`: a child under this age (days) is kept within `NEAR3_M` (m) of an adult, within sight
/// and call (the lead's gate from WO21: a child of 3 to 5 is never alone more than about 100 m
/// from an adult).
pub const NEAR3_D: i32 = 6 * 365;
pub const NEAR3_M: Metres = Metres(100);
/// Note 10 (`range4`): a village's nearest lasting water (`What::lasting`) among the natural
/// places, from the hut at (`hx`, `hy`), on the hut's piece of land when `land` labels them (ties
/// by place number; `usize::MAX`: none).
pub fn village_water(tr: &Terrain, land: &[u32], places: &[Place], hx: i32, hy: i32) -> usize {
    let mine = land.get(tr.patch_of(hx, hy)).copied().unwrap_or(NO_LAND);
    places.iter().enumerate().filter(|(_, q)| q.what.lasting())
        .filter(|(_, q)| mine == NO_LAND || land.get(tr.patch_of(q.x, q.y)).copied() == Some(mine))
        .map(|(k, q)| (dist((q.x - hx) as i64, (q.y - hy) as i64), k)).min().map_or(usize::MAX, |(_, k)| k)
}
/// Note 10 (`range5`): a child walked back to its village's water is let go within this many
/// metres of it (twice `REACH`, so it can drink there).
pub const WATER_STAND: Metres = REACH.mul_div(2, 1);
/// Note 11 (`range6`): a child of 3 to 8 short of this much water, per mille of what would kill
/// it (`DEAD_DRY` by its size), is brought to water by its keeper. A third of the way to death
/// is about 5% of the body's weight lost: the WHO's "some dehydration" in children begins at about
/// 5% (WHO, *The treatment of diarrhoea*, 4th revision, 2005), when a child is very thirsty and
/// restless; lethal losses are about 15% or more.
pub const KID_THIRSTY: i64 = 333;
/// Note 11 (`shore4`): a walk's `Follow::subs` when it is headed for the nearest place of the lake
/// it was sent to, within that place's patch (`Follow::gx`: the place).
pub const SHORE_MARK: u32 = u32::MAX;
/// Note 11 (`range8`): a child with less energy than this many hours at rest (its fed store and
/// reserves at a resting burn, as `life_hours` counts them) is let be by the range rules: ten days,
/// so it still has days to walk to food and eat.
pub const KID_HUNGRY_H: i64 = 240;
/// Note 11 (`range7`): how far (m) from home a founder child of 8 to 11 may go. With adults, Hadza
/// children of 6 and over went 5–6 km from camp; Hadza boys start foraging alone or in pairs at
/// about 10 (Blurton Jones, Hawkes and Draper 1994, under `CHILD_RANGE`; Hawkes, O'Connell and
/// Blurton Jones, "Hadza children's foraging: juvenile dependency, social arrangements, and
/// mobility among hunter-gatherers", *Current Anthropology* 36, 1995); Hadza women, whom children
/// mostly go with, stay nearer camp than men (Wood et al., "Gendered movement ecology and
/// landscape use in Hadza hunter-gatherers", *Nature Human Behaviour* 5, 2021). Five kilometres
/// is the owner's figure and within that range.
pub const OLDER_RANGE: Metres = Metres(5_000);
/// Note 11: added state (`range6`, `shore4`, `floor3`, `range7`; empty, hashing nothing and saved
/// only when a mode uses them): counts in person-ticks of walks the range rules turned back and
/// reported (`turned`), ticks very thirsty children were brought to water (`brought`), drinks, washes and arrivals at a lake's nearest place on my
/// land (`shore`), walks refused there for want of a move (`shore_failed`), acts the action layer
/// gave to a desperate floor's source (`floor`), and older children walked home (`older`).
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Ext11 { pub turned: u64, pub brought: u64, pub shore: u64, pub shore_failed: u64, pub floor: u64, pub older: u64 }
/// Note 12: added state (`range9`, `open4`; empty, hashing nothing and saved only when a mode uses it):
/// person-ticks very hungry children were brought to their larder (`larder`) or to a food plant
/// (`plant`), and ticks one had no food within reach of home and was kept as before (`none`);
/// `open4`: found-empty notes on villagers' own larders cleared at winter's start (`opened`).
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Ext12 { pub larder: u64, pub plant: u64, pub none: u64, pub opened: u64 }
/// WO23 (`aggr`; empty, hashing nothing and saved only when on): blows landed between people,
/// the wounds they gave, and the deaths.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct ExtAggr { pub blows: u64, pub wounds: u64, pub kills: u64, pub shoves: u64, pub armed: u64,
    /// Every blow that landed (a measure, for feuds: who, whose village, when): day, striker's and
    /// struck's person ids (the slot's uid under `births`), their villages, and bits 1 armed,
    /// 2 wound, 4 killed (bled out), 8 died later of the wound gone bad (`bad*`).
    pub log: Vec<(u32, u32, u32, u8, u8, u8)>,
    /// Each body's wounds (graded: cause, site, depth; bleeding, healing), by slot (`fv-wounds`).
    pub wd: Vec<fv_wounds::Wounds>,
    /// Each body's wounds have put it down (blood lost, or a deep head wound): its `wounds` count
    /// is held at `DOWN` or above while they do (`World::hold_down`), whatever heals in between.
    pub downed: Vec<bool>,
    /// What holding it down added to its `wounds` count, taken off again (and only that) when it
    /// is back up, so the wounds it already had (a predator's) stay.
    pub held: Vec<u8>,
    /// The log entry of the last blow that wounded it, for a killing that comes later, by bleeding.
    pub last_wound: Vec<u32> }
/// Note 14 (`hstats`, a measure; empty, hashing nothing and saved only when on): per village (and
/// a last entry for wanderers), person-ticks with felt hunger (the mind's) at or over
/// `HUNGER_EXPOSED` and `HUNGER_SEVERE`, and with the body's energy (short-term store and
/// reserves) under `LEAN_H` hours at rest. Cumulative from the start; the month tables take
/// differences.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Ext13 { pub hungry: Vec<[u64; 3]> }
/// Note 14 (`hstats`): felt hunger (0..1000) counted as exposed (the practices' "pressing",
/// `bridge::HUNT_THIRST`, and `mind::DESPERATE_AT` are both 600), and as severe.
pub const HUNGER_EXPOSED: i32 = 600;
pub const HUNGER_SEVERE: i32 = 900;
/// Note 14 (`hstats`): a body with less energy than this many hours at rest is lean (20 days).
pub const LEAN_H: i64 = 480;
/// Note 15 (`shore5`): within this many metres of a lake's water, a drink or wash at that lake's
/// place is done: as near as a lake's place (a shore patch's centre,
/// half a patch from the water) stands to its water, and within reach of that.
pub const SHORE5_M: Metres = Metres(PATCH as i64 / 2 + REACH.get());
/// Note 12 (`store4`): a load of nuts a storer carries home (kJ; about 2.4 kg of nuts, twice
/// `NUT_LOAD`): with trees out to `sim::STORE4_TREES_M`, a trip is mostly walking, and foragers
/// carry far more than 1.2 kg of nuts home (a basket or bag).
pub const STORE4_LOAD: i32 = 60_000;
/// Note 12 (`store5`): the day of the year (from the spring equinox) the nut trees' season ends
/// (they grow nuts until then, and lose them after), in place of `PLANT_SEASON`'s 265: a month
/// into the scaffolding's winter.
pub const NUT_END5: i32 = 295;
/// Note 12 (`floor4`): bearings (4096 to a turn) within the same this-many units count as one
/// walk's: 1/32 of a turn, about 11 degrees.
pub const BEARING_ROUND: u16 = 128;
/// Note 12 (`floor4`): a bearing rounded to the nearest `BEARING_ROUND` (0..32).
pub fn round_bearing(b: u16) -> u16 { ((b as u32 + BEARING_ROUND as u32 / 2) / BEARING_ROUND as u32 % (4096 / BEARING_ROUND as u32)) as u16 }
/// Note 10 (`range4`): how far (m) the point (`x`, `y`) is from the straight way between (`ax`,
/// `ay`) and (`bx`, `by`); integers only.
pub fn to_segment(x: i32, y: i32, ax: i32, ay: i32, bx: i32, by: i32) -> i64 {
    let (dx, dy) = ((bx - ax) as i64, (by - ay) as i64);
    let (px, py) = ((x - ax) as i64, (y - ay) as i64);
    let len2 = dx * dx + dy * dy;
    if len2 == 0 { return dist(px, py); }
    let t = (px * dx + py * dy).clamp(0, len2);
    dist(px - dx * t / len2, py - dy * t / len2)
}
/// Note 09 (`range3`): only adults within this many metres of home keep children of 3 to 8 (with
/// adults, Hadza children of 6 and over went 5–6 km from camp: Blurton Jones, Hawkes and Draper
/// 1994, under `CHILD_RANGE`).
pub const KEEP_HOME: Metres = Metres(6_000);
/// Note 09 (`range2`): a keeper gives a child water only while itself less than this short (ml).
pub const KEEP_DRY: i32 = 1_000;
/// Note 09 (`orphans`): a fetched child is picked up within this many metres of its new carer.
pub const FETCH_PICK: Metres = Metres(50);
/// `orphans`: the fetcher yields to its own needs when this close (hours) to a lethal limit.
pub const FETCH_YIELD_H: u16 = 24;
/// `lakes2`: patches spare round a search for a way on the ground.
pub const LAND_PATH_MARGIN: i32 = 30;
/// `lakes2`: a walk round water fails after this many sub-steps (8 hours).
pub const LAKE_FOLLOW_MAX: u32 = 8 * 15 * SUBS as u32;
/// Note 07: where and how a person died (`wstats`, one a death in `Ext3::deaths`, in order):
/// metres from its village's hut, wetness, asleep, reserves (MJ).
#[derive(Clone, Debug, Default, Hash, PartialEq, Eq)]
pub struct DeathAt { pub dist_m: i32, pub wet: i32, pub asleep: bool, pub fat_mj: i32 }
/// State note 07's switches add (measures, `wstats`). Empty unless a mode uses it, and then hashed.
/// Running totals, sampled each hour: the region's wind by whole m/s (0..=30), and at each hut's
/// patch (in the open) the wind (dm/s), the air (tenths of °C), hours with rain and with snow,
/// hours with a gale (17 m/s or more); hours each village's hearth burnt; where people died.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Ext4 {
    pub wind_hist: Vec<u32>, pub hut_wind: i64, pub hut_temp: i64, pub hut_n: i64, pub rain_h: u32, pub snow_h: u32, pub gale_h: u32, pub frost_h: u32,
    pub lit_h: Vec<u32>, pub died_at: Vec<DeathAt>,
    /// `lakes2`: each body's walk round a shore.
    pub walk: Vec<Follow>,
}
impl Hash for Ext4 {
    fn hash<H: Hasher>(&self, h: &mut H) {
        if *self == Ext4::default() { return; }
        0xeau8.hash(h);
        (&self.wind_hist, self.hut_wind, self.hut_temp, self.hut_n, self.rain_h, self.snow_h, self.gale_h, self.frost_h, &self.lit_h, &self.died_at).hash(h);
        if !self.walk.is_empty() { self.walk.hash(h); }
    }
}

#[derive(Clone, Debug)]
pub struct World {
    pub seed: u64,
    pub sw: Switches,
    pub t: u64,
    pub terrain: std::sync::Arc<Terrain>,
    pub places: Vec<Place>,
    /// The first made place (huts, hearths, then the registry of carcasses).
    pub made0: usize,
    /// Places by 8 × 8-patch bucket (natural features only), for sight.
    pub buckets: std::sync::Arc<Vec<Vec<u32>>>,
    pub bw: i32,
    pub bodies: Vec<Body>,
    pub herds: Vec<Herd>,
    pub packs: Vec<Pack>,
    pub fuel: Vec<u8>,
    pub burning: Vec<Burn>,
    pub weather: Weather,
    /// Smell traces on the wind (smoke, ripe food, people, rot), per smell block.
    pub smell: [Vec<u16>; 4],
    pub sounds: Vec<Sound>,
    pub heard_now: Vec<Sound>,
    /// Each village: its hut's and hearth's place index.
    pub huts: Vec<(usize, usize)>,
    pub stats: WorldStats,
    /// Handles to what they name, sorted (rebuilt, never saved).
    pub index: Vec<(u64, Target)>,
    pub ext: Ext,
    pub ext2: Ext2,
    pub ext3: Ext3,
    pub ext4: Ext4,
    /// `ages`, while founding (never saved or hashed): the next body's place in its village's
    /// founding and the village's size, for `founding_age`.
    pub found_age: Option<(u64, u64)>,
    /// Note 09 (`lakes3`): each patch's piece of dry land (patches joined by a step a walk can
    /// take; `NO_LAND` for lake), for `way_round` (rebuilt from the seed, never saved or hashed).
    pub land: std::sync::Arc<Vec<u32>>,
    /// Note 09 (`shore3`): each lake patch's lake (`NO_LAND` elsewhere; rebuilt, never saved).
    pub lakes_lab: std::sync::Arc<Vec<u32>>,
    /// Note 10 (`range4`): each village's nearest lasting water (a natural place's index, on the
    /// hut's piece of land when `lakes3` labels them; `usize::MAX`: none), from the seed (rebuilt,
    /// never saved or hashed).
    pub hut_water: Vec<usize>,
    /// Note 09's added state (`Ext9`; empty, and hashing nothing, unless a mode uses it).
    pub x9: Ext9,
    /// `lakes3`, within a tick only (never saved or hashed): bodies whose walk was refused.
    pub refused_now: Vec<bool>,
    /// `range`, within a tick only (never saved or hashed): a carer's pace held down (mm/s; 0
    /// none) while a child is walked back to it.
    pub pace_cap: Vec<i32>,
    /// Note 11's added state (`Ext11`; empty, and hashing nothing, unless a mode uses it).
    pub x11: Ext11,
    /// Note 12's added state (`Ext12`; empty, and hashing nothing, unless a mode uses it).
    pub x12: Ext12,
    /// Decision 24's state (`wild::vital`), empty unless a part is on.
    pub d24: super::vital::ExtD24,
    /// `germs22`'s state (`wild::germs`), empty unless the part is on.
    pub g22: super::germs::ExtG22,
    /// WO23's counts (`aggr`).
    pub x_aggr: ExtAggr,
    /// WO23 (lead, 25 Dec; a measure, not hashed): every wound a landed blow leaves, counted by
    /// cause, depth and site, and the bleed-outs by the worst wound at death ([`tally_at`]). Empty
    /// until the first wound.
    pub x_tally: Vec<u32>,
    /// Decision 25 (`stand`): who lies on the ground, by body slot (grown as needed). Saved and
    /// hashed only with the switch.
    pub x_stand: Vec<Lie>,
    /// `fuelwet`'s moisture.
    pub x_wet: ExtWet,
    /// `range9`, within a tick only (never saved or hashed): children brought to food this tick,
    /// whose turn-back holds the run then clears (`sim::Sim::step`).
    pub fetched_now: Vec<bool>,
    /// `shore4`, within a tick only (never saved or hashed): bodies standing within reach of the
    /// nearest place of the lake they were sent to.
    pub at_shore: Vec<bool>,
    /// A body rule (store `research/mind-lab/runs/pilotweigh/old/trace/stuck-walk-case.md`): per
    /// body, ticks running in which it meant to move but its body got nowhere (`STALL_TICKS`
    /// running end the walk as failed). Hashed when any is set; saved.
    pub stall: Vec<u8>,
    /// `stall`: walks failed by it, all bodies (a tally; hashed with `stall`, saved).
    pub stalls: u64,
    /// `STALL_WINDOW`, per body: where its walk stood when the window began, ticks walked in it,
    /// the ground it meant to walk (m), and the walk's goal (`stall_goal`). Saved; hashed with
    /// `stall` once the rule has acted.
    pub stall_w: Vec<(i32, i32, u8, i64, u64)>,
    /// `stall`, within a tick only (never saved or hashed): the longest sub-step each body meant to
    /// take this tick (m; 0: it meant to stay).
    pub walk_want: Vec<i64>,
    /// `stall`, within a tick only: how far each body had to go at its first step of the tick (m;
    /// a walk on a bearing, what its time left takes).
    pub walk_left: Vec<i64>,
    /// `stall`, within a tick only: the ground each body meant to walk in it, step by step (m).
    pub walk_sum: Vec<i64>,
    /// A measure (`sim::Walks`; never saved, hashed or read by the world): when on, each tick's
    /// walking per body, as `step` leaves it (`WalkTick`).
    pub walk_log: Option<Vec<WalkTick>>,
    /// `handover`, within a tick only (never saved or hashed): each body's energy burnt (J) and
    /// water lost (ml) in this tick's `body_tick`, for its keeper's share (`keep_fed`).
    pub spent_now: Vec<(i64, i32)>,
    /// `unshield`, within a tick only (never saved or hashed): heat (W) each body gains (a held
    /// child) or gives (its carer) through the child's skin held against her (`held_heat`).
    pub held_w: Vec<i64>,
}

/// One body's walking in one tick (a measure only): metres walked on its own legs (the sub-steps'
/// sum, as the body's energy is billed for), what it walked for (`key`: the handle of the thing
/// walked to or used, 0 for a walk on a bearing, 1 for a flight, 2 for anything else), and whether
/// that was water (a drink, or a walk to a lake, stream, spring, well or water store).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct WalkTick { pub m: i64, pub key: u64, pub water: bool }

pub const BUCKET: i32 = 8;

impl World {
    /// The world for a seed, with people per village from the seed (15–30 each) and `wanderers`.
    pub fn build(seed: u64, sw: Switches, map: (i32, i32)) -> World {
        let mut terrain = Terrain::build(seed, map.0, map.1);
        if sw.lakes { terrain.add_shores(seed); }
        if sw.wood3 { terrain.add_woods(seed, WOOD3_VEG, WOOD3_EVERY); }
        let land = if sw.lakes3 { land_pieces(&terrain) } else { vec![] };
        let lakes_lab = if sw.shore3 { lake_pieces(&terrain) } else { vec![] };
        let mut places: Vec<Place> = terrain.features.iter().map(|f| {
            let what = What::from_feat(f.feat);
            let (amount, cap, thr) = match what {
                What::Lake(_) | What::Reach(_) | What::Spring => (1000, 1000, if what.lasting() { -1 } else { 150 + roll(seed, f.key, 0, 0x7e1, 500) as i32 }),
                What::Plant(s) => { let cap = sw.plant_x() * if sw.food2 { PLANT_CAP[s as usize] * BITE_KJ[s as usize] / BITE_KJ2[s as usize] } else { PLANT_CAP[s as usize] }; (if s == 3 { cap } else { 0 }, cap, roll(seed, f.key, 0, 0x7e2, 31) as i32 - 15) }
                What::Wood => if sw.wood3 { (WOOD3_CAP, WOOD3_CAP, 0) } else { (30_000, 60_000, 0) },
                What::Tree => (8_000, 12_000, 0),
                _ => (0, 0, 0),
            };
            Place { key: f.key, what, x: f.x, y: f.y, patch: f.patch, amount, cap, on: true, lit: false, out_at: 0, since: 0, thr, burnt: 0 }
        }).collect();
        let made0 = places.len();
        let mut huts = vec![];
        for (k, &p) in terrain.villages.iter().enumerate() {
            let (cx, cy) = terrain.centre(p as usize);
            let hut = places.len();
            places.push(Place { key: hash(seed, k as u64, 1, 0x4a7), what: What::Hut(k as u8), x: cx, y: cy, patch: p, amount: 0, cap: 0, on: true, lit: false, out_at: 0, since: 0, thr: 0, burnt: 0 });
            places.push(Place { key: hash(seed, k as u64, 2, 0x4a7), what: What::Hearth(k as u8), x: cx + 6, y: cy, patch: p, amount: 40_000, cap: 40_000, on: true, lit: true, out_at: 0, since: 0, thr: 0, burnt: 0 });
            huts.push((hut, hut + 1));
        }
        // Note 03: each village's water know-how in the world: a well, or a store at the hut.
        if sw.wells != 0 {
            for (k, &p) in terrain.villages.iter().enumerate() {
                let (cx, cy) = terrain.centre(p as usize);
                if village_well(seed, sw.wells, k) {
                    places.push(Place { key: hash(seed, k as u64, 3, 0x4a7), what: What::Well(k as u8), x: cx + 14, y: cy + 10, patch: p, amount: 1000, cap: 1000, on: true, lit: false, out_at: 0, since: 0, thr: WELL_THR, burnt: 0 });
                } else {
                    places.push(Place { key: hash(seed, k as u64, 4, 0x4a7), what: What::Store(k as u8), x: cx - 6, y: cy + 4, patch: p, amount: STORE_START, cap: STORE_CAP, on: true, lit: false, out_at: 0, since: 0, thr: 0, burnt: 0 });
                }
            }
        }
        if sw.larder {
            for (k, &p) in terrain.villages.iter().enumerate() {
                let (cx, cy) = terrain.centre(p as usize);
                places.push(Place { key: hash(seed, k as u64, 5, 0x4a7), what: What::Larder(k as u8), x: cx + 4, y: cy - 8, patch: p, amount: 0, cap: 0, on: true, lit: false, out_at: 0, since: 0, thr: 0, burnt: 0 });
            }
        }
        let bw = (map.0 + BUCKET - 1) / BUCKET;
        let bh = (map.1 + BUCKET - 1) / BUCKET;
        let mut buckets = vec![vec![]; (bw * bh) as usize];
        for (i, p) in places.iter().enumerate().take(made0) { let (px, py) = (p.x / PATCH / BUCKET, p.y / PATCH / BUCKET); buckets[(py * bw + px) as usize].push(i as u32); }
        let fuel = terrain.veg.clone();
        let nv = terrain.villages.len();
        // Game: two herds near each village, and four roaming far from any.
        let mut herds = vec![];
        for k in 0..nv + 2 {
            for j in 0..2 {
                let (hx, hy) = if k < nv { let c = terrain.centre(terrain.villages[k] as usize); (c.0 + (roll(seed, k as u64, j, 0x4e1, 16_000) as i32 - 8_000), c.1 + (roll(seed, k as u64, j, 0x4e2, 16_000) as i32 - 8_000)) }
                    else { ((roll(seed, k as u64, j, 0x4e3, map.0 as u64 - 40) as i32 + 20) * PATCH, (roll(seed, k as u64, j, 0x4e4, map.1 as u64 - 40) as i32 + 20) * PATCH) };
                let (hx, hy) = (hx.clamp(PATCH * 5, (map.0 - 5) * PATCH), hy.clamp(PATCH * 5, (map.1 - 5) * PATCH));
                let summer = high_ground(&terrain, hx, hy, seed, k as u64 * 2 + j);
                herds.push(Herd { x: hx, y: hy, n: 8 + roll(seed, k as u64, j, 0x4e5, 12) as i32, winter: (hx, hy), summer, face: face(seed, 0x4e6, (k * 2 + j as usize) as u64), ran: false });
            }
        }
        let mut packs = vec![];
        if sw.predators {
            for k in 0..nv + 2 {
                let (ax, ay) = if k < nv { terrain.centre(terrain.villages[k] as usize) } else { ((map.0 / 2) * PATCH, (map.1 / 2) * PATCH) };
                let a = roll(seed, k as u64, 0, 0x9a1, 4096) as i32;
                let r = 12_000 + roll(seed, k as u64, 0, 0x9a2, 15_000) as i64;
                let (dx, dy) = fixed::along(a, r);
                let den = ((ax as i64 + dx).clamp(PATCH as i64 * 3, (map.0 as i64 - 3) * PATCH as i64) as i32, (ay as i64 + dy).clamp(PATCH as i64 * 3, (map.1 as i64 - 3) * PATCH as i64) as i32);
                packs.push(Pack { x: den.0, y: den.1, den, hunger: 300, face: face(seed, 0x9a3, k as u64), calm_until: 0, attacks: 0 });
            }
        }
        let sb = ((map.0 / SMELL_B) * (map.1 / SMELL_B)) as usize;
        let weather = Weather { block: 0, wet: false, rain: 0, wind_from: 3072, wind: 40, cloud: 300, snap: 0, dry: 300, ground: 700 };
        let ext2 = Ext2 { herd_tired: if sw.hunt2 { vec![0; herds.len()] } else { vec![] }, ..Ext2::default() };
        let hut_water = if sw.range4 { huts.iter().map(|&(h, _)| village_water(&terrain, &land, &places[..made0], places[h].x, places[h].y)).collect() } else { vec![] };
        World { seed, sw, t: START, terrain: std::sync::Arc::new(terrain), places, made0, buckets: std::sync::Arc::new(buckets), bw, bodies: vec![], herds, packs, fuel, burning: vec![],
            weather, smell: [vec![0; sb], vec![0; sb], vec![0; sb], vec![0; sb]], sounds: vec![], heard_now: vec![], huts, stats: WorldStats::default(), index: vec![], ext: Ext::default(), ext2, ext3: Ext3 { dried: if sw.winter { vec![0; nv] } else { vec![] }, ..Ext3::default() },
            ext4: if sw.wstats { Ext4 { wind_hist: vec![0; 31], lit_h: vec![0; nv], ..Ext4::default() } } else { Ext4::default() }, found_age: None,
            land: std::sync::Arc::new(land), lakes_lab: std::sync::Arc::new(lakes_lab), hut_water, x9: Ext9::default(), refused_now: vec![], pace_cap: vec![], x11: Ext11::default(), x12: Ext12::default(), d24: Default::default(), g22: Default::default(), x_aggr: ExtAggr::default(), x_tally: vec![], x_stand: vec![], x_wet: ExtWet::default(), fetched_now: vec![], at_shore: vec![], stall: vec![], stalls: 0, stall_w: vec![], walk_want: vec![], walk_left: vec![], walk_sum: vec![], walk_log: None, spent_now: vec![], held_w: vec![] }
    }
    /// Rebuild the handle index (after bodies or places are added, or a load).
    pub fn reindex(&mut self) {
        let mut v: Vec<(u64, Target)> = self.places.iter().enumerate().map(|(i, p)| (p.key, Target::Place(i))).collect();
        for i in 0..self.bodies.len() { v.push((self.handle_of_body(i).0, Target::Body(i))); }
        for k in 0..self.herds.len() { v.push((self.handle_of_herd(k).0, Target::Herd(k))); }
        for k in 0..self.packs.len() { v.push((self.handle_of_pack(k).0, Target::Pack(k))); }
        v.sort_by_key(|x| x.0);
        self.index = v;
    }

    /// Add a person's body at a point, of a village (or a wanderer starting there).
    pub fn add_body(&mut self, x: i32, y: i32, village: u8, wanderer: bool) -> usize {
        let i = self.bodies.len();
        let pace = 1150 + roll(self.seed, i as u64, 0, 0xba1, 201) as i32;
        let fed = FED_CAP * (500 + roll(self.seed, i as u64, 0, 0xba2, 400) as i64) / 1000;
        let mut fat = 250_000_000 + roll(self.seed, i as u64, 0, 0xba3, 100_000_000) as i64;
        // (`ages`: a founder's age by the pyramid, by its place in its village's founding; a
        // child's reserves by its size.)
        let age = if self.sw.ages && self.sw.births && !wanderer { Some(self.found_age.map_or(20 * 365, |(j, n)| founding_age(self.seed, i as u64, j, n))) } else { None };
        if let Some(a) = age { if a < ADULT_D { fat = fat * (100 + 900 * a as i64 / ADULT_D as i64) / 1000; } }
        let dry = roll(self.seed, i as u64, 0, 0xba4, 1200) as i32;
        self.bodies.push(Body { x, y, alive: true, died: None, pace, village, face: face(self.seed, 0xface, i as u64), wanderer, fed, fat, dry, core: 37_000, wet: 0, dirt: 0, pain: 0, wounds: 0, burn: 0,
            asleep: false, slept_at: 0, carry: 0, act: Act::Stay, moved: (0, 0), posture: super::sense::Posture::Still, skin_w: 0, danger: Danger::default(), peak: Danger::default(), outcomes: vec![], seen: vec![], smelt: [0; 4], fed_at: self.t,
            eaten: 0, burnt_j: 0, drunk: 0, lost: 0, got_g: 0, fed_g: 0, e0: fed + fat, w0: dry as i64 });
        if self.sw.lakes { self.ext.detour.push(0); }
        if self.sw.lakes2 { self.ext4.walk.push(Follow::default()); }
        if self.sw.lakes3 { self.x9.shore.push((0, 0)); self.x9.run.push(0); self.refused_now.push(false); }
        if self.sw.range || self.sw.range2 || self.sw.range3 { self.x9.back.push(false); self.pace_cap.push(0); }
        if self.sw.shore4 { self.at_shore.push(false); }
        if self.sw.orphans { self.x9.fetch.push(NOBODY); }
        if self.sw.wells != 0 { self.ext.skin.push(false); self.ext.water.push(0); }
        if self.sw.hunters { self.ext2.meat.push(0); }
        if self.sw.winter { self.ext3.nuts.push(0); }
        if self.sw.births {
            // Founders: adults of 16 to 50, a lifespan of 55 to 80 years, women with a last child
            // up to 3.5 years ago (so births start at the steady rate, not all at once).
            let u = i as u64;
            let (seed, sen) = (self.seed, self.sw.senesce);
            let x = &mut self.ext3;
            x.uid.push(i as u32); x.female.push(hash(self.seed, u, 0, 0x5e8) % 2 == 0);
            match age {
                // (`ages`: an elder lives on for 1 to 10 years more at least, whatever the draw.)
                // (`senesce`: a lifespan by the old-age hazard, given the age the founder starts at.)
                Some(a) if sen => { x.born.push(-a); x.life.push(senesce_life(seed, u, a)); }
                Some(a) => { x.born.push(-a); x.life.push(lifespan(seed, u).max(a + 365 + roll(seed, u, 0, 0x11ff, 9 * 365) as i32)); }
                None => { let a = 16 * 365 + roll(seed, u, 0, 0xa9e, 34 * 365) as i32; x.born.push(-a); x.life.push(if sen { senesce_life(seed, u, a) } else { lifespan(seed, u) }); }
            }
            x.last_birth.push(-(roll(self.seed, u, 0, 0xb1c, 1278) as i32)); x.carer.push(NOBODY); x.mother.push(NOBODY); x.logged.push(false);
            x.next_uid = x.next_uid.max(i as u32 + 1);
        }
        self.d24_add_slot();
        self.reindex();
        i
    }

    // ------------------------------------------------------------------ people (note 06)

    /// Age in days (`births`; 0 without).
    pub fn age(&self, i: usize) -> i32 { if self.sw.births { self.day() as i32 - self.ext3.born[i] } else { 100 * 365 } }
    /// Body size per mille of an adult's: 100 at birth, growing evenly to 1000 at `ADULT_D`.
    pub fn size(&self, i: usize) -> i64 { if !self.sw.births { return 1000; } let a = self.age(i) as i64; if a >= ADULT_D as i64 { 1000 } else { 100 + 900 * a.max(0) / ADULT_D as i64 } }
    /// How full body `i` feels (per mille; felt hunger is 1000 less this): its short-term store
    /// over `FED_CAP`. With `kidgut`, a child's below half (what it settles at when fed) falls to
    /// nothing in `kid_gut_h` hours at rest, whatever its size.
    pub fn fed_felt(&self, i: usize) -> i64 {
        let (fed, half) = (self.bodies[i].fed, FED_CAP / 2);
        if !self.sw.kidgut || fed >= half || self.adult(i) { return fed * 1000 / FED_CAP; }
        let empty = (REST_BURN_W * self.size(i) * kid_gut_h(self.age(i)) * HOUR as i64 / 1000).max(1);
        (500 - (half - fed) * 500 / empty).max(0)
    }
    /// Is this a child still carried and fed (under `CARE_D`)?
    pub fn carried(&self, i: usize) -> bool { self.sw.births && self.age(i) < CARE_D }
    pub fn adult(&self, i: usize) -> bool { self.age(i) >= ADULT_D }
    /// A free person slot: the lowest whose body is dead (its death logged) or never born.
    pub fn free_slot(&self) -> Option<usize> { (0..self.bodies.len()).find(|&i| !self.bodies[i].alive && (self.bodies[i].died.is_none() || self.ext3.logged[i])) }
    /// Is this village fed: the mean reserves of its living adults at least `VILLAGE_FED`?
    pub fn village_fed(&self, v: u8) -> bool {
        let (mut n, mut fat) = (0i64, 0i64);
        for (i, b) in self.bodies.iter().enumerate() { if b.alive && !b.wanderer && b.village == v && self.adult(i) { n += 1; fat += b.fat; } }
        n > 0 && fat >= VILLAGE_FED * n
    }
    /// The women who have a child today (`births`, a world rule): of a village, 16 to 42, with
    /// reserves of `BIRTH_FAT` or more, in a fed village, `BIRTH_GAP` days since her last child,
    /// and then by chance (`BIRTH_CHANCE` per 100,000 a day). In slot order.
    pub fn births_due(&self) -> Vec<usize> {
        if !self.sw.births { return vec![]; }
        let day = self.day() as i32;
        let nv = self.huts.len();
        // (`fecund`: by her age's chance and her energy status, past the gap; no other gate.)
        if self.sw.fecund {
            return (0..self.bodies.len()).filter(|&i| {
                let b = &self.bodies[i]; let x = &self.ext3;
                let a = self.age(i);
                if !(b.alive && !b.wanderer && x.female[i] && (0..50 * 365).contains(&a) && day - x.last_birth[i] >= BIRTH_GAP) { return false; }
                let q = if self.sw.bfast { 500_000 } else { FECUND_Q[(a / 365) as usize] as i64 * fecund_energy(b.fat) / 1000 };
                (roll(self.seed, day as u64, x.uid[i] as u64, 0xb1b, 1_000_000) as i64) < q
            }).collect();
        }
        let fed: Vec<bool> = (0..nv).map(|v| self.village_fed(v as u8)).collect();
        (0..self.bodies.len()).filter(|&i| {
            let b = &self.bodies[i]; let x = &self.ext3;
            let a = self.age(i);
            b.alive && !b.wanderer && x.female[i] && (16 * 365..=42 * 365).contains(&a) && b.fat >= BIRTH_FAT && fed.get(b.village as usize).copied().unwrap_or(false)
                && day - x.last_birth[i] >= BIRTH_GAP && (roll(self.seed, day as u64, x.uid[i] as u64, 0xb1a, 100_000) as i64) < if self.sw.bfast { 50_000 } else { BIRTH_CHANCE }
        }).collect()
    }
    /// A child is born to `mother` into person slot `slot` (free): its body (small, its energy
    /// and water from its mother's books), its sex and lifespan. Returns its number.
    pub fn give_birth(&mut self, mother: usize, slot: usize) -> u32 {
        let day = self.day();
        let uid = self.ext3.next_uid; self.ext3.next_uid += 1;
        let u = uid as u64;
        let (mx, my, v) = (self.bodies[mother].x, self.bodies[mother].y, self.bodies[mother].village);
        // What the dead body in the slot still carried is lost (its books say so).
        if let Some(w) = self.ext.water.get_mut(slot) { self.ext.spilt += *w as i64; *w = 0; }
        if let Some(m) = self.ext2.meat.get_mut(slot) { self.ext2.meat_dropped += *m as i64; *m = 0; }
        if let Some(m) = self.ext3.nuts.get_mut(slot) { self.ext3.nuts_dropped += *m as i64; *m = 0; }
        if let Some(d) = self.ext.detour.get_mut(slot) { *d = 0; }
        if let Some(f) = self.ext4.walk.get_mut(slot) { *f = Follow::default(); }
        if let Some(f) = self.x9.shore.get_mut(slot) { *f = (0, 0); }
        if let Some(f) = self.x9.run.get_mut(slot) { *f = 0; }
        if let Some(f) = self.x9.back.get_mut(slot) { *f = false; }
        if let Some(f) = self.x9.fetch.get_mut(slot) { *f = NOBODY; }
        if let Some(s) = self.ext.skin.get_mut(slot) { *s = false; }
        // The newborn's stores come out of its mother's reserves.
        let give = NEWBORN_FED + NEWBORN_FAT;
        let m = &mut self.bodies[mother];
        m.fat -= give; m.burnt_j += give;
        self.ext3.given_j += give; self.ext3.got_j += give;
        let pace = 1150 + roll(self.seed, u, 0, 0xba1, 201) as i32;
        self.bodies[slot] = Body { x: mx, y: my, alive: true, died: None, pace, village: v, face: face(self.seed, 0xface, u), wanderer: false, fed: NEWBORN_FED, fat: NEWBORN_FAT, dry: 0, core: 37_000, wet: 0, dirt: 0, pain: 0, wounds: 0, burn: 0,
            asleep: false, slept_at: 0, carry: 0, act: Act::Stay, moved: (0, 0), posture: super::sense::Posture::Lying, skin_w: 0, danger: Danger::default(), peak: Danger::default(), outcomes: vec![], seen: vec![], smelt: [0; 4], fed_at: self.t,
            eaten: 0, burnt_j: 0, drunk: 0, lost: 0, got_g: 0, fed_g: 0, e0: give, w0: 0 };
        // (WO23: a slot reused by a newborn carries none of the last owner's wounds.)
        if let Some(l) = self.x_stand.get_mut(slot) { *l = Lie { ups: l.ups, refused: l.refused, ..Lie::default() }; }
        if let Some(w) = self.x_aggr.wd.get_mut(slot) { *w = Default::default(); } if let Some(d) = self.x_aggr.downed.get_mut(slot) { *d = false; } if let Some(d) = self.x_aggr.held.get_mut(slot) { *d = 0; } if let Some(l) = self.x_aggr.last_wound.get_mut(slot) { *l = u32::MAX; }
        let gap_d = day as i32 - self.ext3.last_birth[mother];
        let x = &mut self.ext3;
        x.uid[slot] = uid; x.female[slot] = hash(self.seed, u, 0, 0x5e8) % 2 == 0; x.born[slot] = day as i32; x.life[slot] = if self.sw.senesce { senesce_life(self.seed, u, 0) } else { lifespan(self.seed, u) };
        x.last_birth[slot] = day as i32; x.carer[slot] = mother as u32; x.mother[slot] = x.uid[mother]; x.logged[slot] = false;
        x.last_birth[mother] = day as i32;
        x.births.push(BirthRec { day, uid, slot: slot as u32, mother: x.uid[mother], mother_slot: mother as u32, village: v, gap_links: 0, gap_places: 0 });
        // (Decision 24: the newborn's slot starts clean; `birth24`: the birth's own risks.)
        self.d24_born(mother, slot, gap_d);
        self.reindex();
        uid
    }
    /// Who carries child `i` now: its carer if alive, else the nearest living adult woman of its
    /// village, else the nearest living adult of it (`NOBODY`: none).
    fn carer_of(&mut self, i: usize) -> u32 {
        let c = self.ext3.carer[i];
        if c != NOBODY && self.bodies[c as usize].alive && self.adult(c as usize) { return c; }
        let (x, y, v) = (self.bodies[i].x, self.bodies[i].y, self.bodies[i].village);
        let near = |j: usize| !self.sw.kin2 || self.sw.orphans || dist_m((self.bodies[j].x - x) as i64, (self.bodies[j].y - y) as i64) <= KIN_NEAR;
        let fit = |j: usize| j != i && self.bodies[j].alive && !self.bodies[j].wanderer && self.bodies[j].village == v && self.adult(j) && near(j);
        let d = |j: usize| dist((self.bodies[j].x - x) as i64, (self.bodies[j].y - y) as i64);
        // (`orphans`: the nearest adult of the village, at any distance.)
        // (`birth24`: a child under a year goes first to a woman who nurses.)
        let milk = |j: usize| !(self.birth24() && self.age(i) < super::vital::MILK_D && self.nursing(j));
        let best = if self.sw.orphans { (0..self.bodies.len()).filter(|&j| fit(j)).min_by_key(|&j| (milk(j), d(j), j)) } else { (0..self.bodies.len()).filter(|&j| fit(j)).min_by_key(|&j| (milk(j), !self.ext3.female[j], d(j), j)) };
        let c = best.map_or(NOBODY, |j| j as u32);
        self.ext3.carer[i] = c;
        // (`orphans`: one not already by the child goes to fetch it.)
        if self.sw.orphans { self.x9.fetch[i] = if c != NOBODY && Metres(d(c as usize)) > FETCH_PICK { self.x9.fetches += 1; c } else { NOBODY }; }
        c
    }
    /// Care (`births`, a world rule): a child under `CARE_D` is carried by its carer (it is where
    /// she is, asleep when she sleeps, and its core as warm as hers) and fed from her body: from her energy stores when its own
    /// short-term store is below half (while she has `CARER_FLOOR` left), and water whenever it is
    /// short. Every joule and millilitre goes through both books.
    fn care(&mut self) {
        for i in 0..self.bodies.len() {
            if !self.bodies[i].alive || !self.carried(i) { continue; }
            let c = self.carer_of(i);
            if c == NOBODY { continue; }
            let c = c as usize;
            // (`orphans`: a child waiting to be fetched stays where it is, unfed, until its new carer
            // is by it.)
            if self.sw.orphans && self.x9.fetch[i] != NOBODY {
                let (b, cb) = (&self.bodies[i], &self.bodies[c]);
                if self.x9.fetch[i] as usize != c || dist_m((cb.x - b.x) as i64, (cb.y - b.y) as i64) > FETCH_PICK { self.bodies[i].act = Act::Stay; continue; }
                self.x9.fetch[i] = NOBODY; self.x9.fetched += 1;
            }
            let (cx, cy, asleep, slept_at, ccore) = (self.bodies[c].x, self.bodies[c].y, self.bodies[c].asleep, self.bodies[c].slept_at, self.bodies[c].core);
            let size = self.size(i);
            // (`birth24`: under a year, milk only from a nursing carer.)
            let milk = self.milk_share(i, c);
            let room = (FED_CAP / 2 - self.bodies[i].fed).max(0).min(NURSE_J * size / 1000) * milk / 1000;
            let cf = &self.bodies[c];
            let j = if cf.fed + cf.fat > CARER_FLOOR { room.min(cf.fed + cf.fat - CARER_FLOOR) } else { 0 };
            let ml = self.bodies[i].dry.clamp(0, NURSE_ML);
            let cb = &mut self.bodies[c];
            let from_fed = j.min(cb.fed); cb.fed -= from_fed; cb.fat -= j - from_fed; cb.burnt_j += j;
            cb.dry += ml; cb.lost += ml as i64;
            let b = &mut self.bodies[i];
            b.moved.0 += (cx - b.x) as i64; b.moved.1 += (cy - b.y) as i64; b.x = cx; b.y = cy;
            b.asleep = asleep; b.slept_at = slept_at; b.act = Act::Stay;
            // (Held against her body, the child is as warm as she is; `unshield`: warmed through
            // its skin held against hers instead, `held_heat`.)
            if !self.sw.unshield { b.core = b.core.max(ccore); }
            b.fed += j; b.eaten += j;
            b.dry -= ml; b.drunk += ml as i64;
            let x = &mut self.ext3;
            x.given_j += j; x.got_j += j; x.given_ml += ml as i64; x.got_ml += ml as i64;
            // (`kin2`: once its short-term store is half full, a child is fed into its reserves too,
            // more slowly, towards a store for its size, while its carer keeps `KID_FEED_FLOOR`.)
            if self.sw.kin2 && self.bodies[i].fed >= FED_CAP / 2 {
                let want = (KID_FAT_FULL * size / 1000 - self.bodies[i].fat).max(0).min(NURSE_J / 4 * size / 1000) * milk / 1000;
                let cb = &self.bodies[c];
                let k = want.min((cb.fed + cb.fat - KID_FEED_FLOOR).max(0));
                if k > 0 {
                    let cb = &mut self.bodies[c];
                    let from_fed = k.min(cb.fed); cb.fed -= from_fed; cb.fat -= k - from_fed; cb.burnt_j += k;
                    let b = &mut self.bodies[i]; b.fat += k; b.eaten += k;
                    self.ext3.given_j += k; self.ext3.got_j += k;
                }
            }
        }
    }
    /// Note 09 (`range`, a labelled world rule standing in for a parent keeping a child close): a
    /// child of 3 to `KEEP_D` beyond `CHILD_RANGE` of both its home hut and its carer (the adult
    /// who carried it, while alive and of its village) is walked back to the nearer of them, until
    /// within half that (woken, if it lay down out there). Fleeing, it is left be.
    fn keep_close(&mut self) {
        for c in self.pace_cap.iter_mut() { *c = 0; }
        for i in 0..self.bodies.len() {
            let b = &self.bodies[i];
            if !b.alive || b.wanderer { continue; }
            let a = self.age(i);
            if a < CARE_D || a >= KEEP_D { self.x9.back[i] = false; continue; }
            let v = b.village as usize;
            let Some(&(hut, _)) = self.huts.get(v) else { continue };
            let (hx, hy) = (self.places[hut].x, self.places[hut].y);
            let dh = dist((hx - b.x) as i64, (hy - b.y) as i64);
            let c = self.ext3.carer[i];
            let carer = (c != NOBODY && (c as usize) < self.bodies.len() && self.bodies[c as usize].alive && !self.bodies[c as usize].wanderer && self.bodies[c as usize].village == b.village && self.adult(c as usize)).then_some(c as usize);
            let dc = carer.map_or(i64::MAX, |c| dist((self.bodies[c].x - b.x) as i64, (self.bodies[c].y - b.y) as i64));
            let near = dh.min(dc);
            if self.x9.back[i] { if Metres(near) <= CHILD_RANGE.mul_div(1, 2) { self.x9.back[i] = false; } } else if Metres(near) > CHILD_RANGE { self.x9.back[i] = true; }
            // (Asleep out there, it is woken and walked on: no child sleeps out alone.)
            if !self.x9.back[i] || matches!(b.act, Act::Flee { .. }) || b.down() { continue; }
            // (Walked back to its carer, the carer goes no faster than half the child's pace, as a
            // parent waits for a child.)
            let to = match carer { Some(c) if dc < dh => {
                let cap = child_pace(self.bodies[i].pace, a) / 2;
                self.pace_cap[c] = if self.pace_cap[c] == 0 { cap } else { self.pace_cap[c].min(cap) };
                self.handle_of_body(c)
            } _ => Handle(self.places[hut].key) };
            let b = &mut self.bodies[i];
            b.act = Act::WalkTo(to); b.asleep = false; b.slept_at = 0;
            self.x9.back_ticks += 1;
        }
    }
    /// Note 09 (`range2`): a child's keeper: its mother while she is alive and within
    /// `CHILD_RANGE`, else the nearest living adult of its village (`NOBODY`: none); and how far.
    fn keeper(&self, i: usize) -> (u32, i64) {
        let b = &self.bodies[i];
        // (`range3`: only an adult within `KEEP_HOME` of home keeps a child.)
        let hut = self.huts.get(b.village as usize).map(|h| (self.places[h.0].x, self.places[h.0].y));
        let by_home = |j: usize| !self.sw.range3 || hut.is_some_and(|(hx, hy)| dist_m((self.bodies[j].x - hx) as i64, (self.bodies[j].y - hy) as i64) <= KEEP_HOME);
        let mu = self.ext3.mother[i];
        if mu != NOBODY {
            if let Some(m) = (0..self.bodies.len()).find(|&j| self.ext3.uid[j] == mu && self.bodies[j].alive && !self.bodies[j].wanderer && self.bodies[j].village == b.village && by_home(j)) {
                let d = dist((self.bodies[m].x - b.x) as i64, (self.bodies[m].y - b.y) as i64);
                if Metres(d) <= CHILD_RANGE { return (m as u32, d); }
            }
        }
        (0..self.bodies.len()).filter(|&j| j != i && self.bodies[j].alive && !self.bodies[j].wanderer && self.bodies[j].village == b.village && self.adult(j) && by_home(j))
            .map(|j| (dist((self.bodies[j].x - b.x) as i64, (self.bodies[j].y - b.y) as i64), j)).min().map_or((NOBODY, i64::MAX), |(d, j)| (j as u32, d))
    }
    /// Note 09 (`range2`, a labelled world rule): a child of 3 to `KEEP_D` beyond `CHILD_RANGE` of
    /// every adult of its village is walked to the nearest (its keeper), until within half that
    /// (woken, if it lay down out there), while the keeper goes no faster than half the child's
    /// pace. With no adult left in the village, to its home hut.
    fn keep_close2(&mut self) {
        for c in self.pace_cap.iter_mut() { *c = 0; }
        for i in 0..self.bodies.len() {
            let b = &self.bodies[i];
            if !b.alive || b.wanderer { continue; }
            let a = self.age(i);
            // (`range7`: a founder child of 8 to 11 stays within `OLDER_RANGE` of home.)
            // (`range10`: every child of 8 to 11, born in the run or founded.)
            if self.sw.range7 && (KEEP_D..ADULT_D).contains(&a) && (self.ext3.born[i] < 0 || self.sw.range10) { self.keep_older(i); continue; }
            if a < CARE_D || a >= KEEP_D { self.x9.back[i] = false; continue; }
            let (k, dk) = self.keeper(i);
            self.ext3.carer[i] = k;
            // (`range9`: a very hungry child, not very thirsty, is brought to food by its keeper.)
            if self.sw.range9 && !self.very_thirsty(i) && self.starving(i) && self.bring_to_food(i, k, dk) { self.x9.back[i] = false; continue; }
            // (`range8`: a very hungry child is let be, to walk to food.)
            if self.sw.range8 && !self.sw.range9 && self.very_hungry(i) { self.x9.back[i] = false; continue; }
            // (`range6`: a very thirsty child is brought to water by its keeper, and drinks there.)
            if self.sw.range6 && self.very_thirsty(i) && self.bring_to_water(i, k, dk) { continue; }
            // (`near3`: a child of 3 to 5 stays within `NEAR3_M` of the nearest adult of its village.)
            if self.sw.near3 && a < NEAR3_D {
                let b = &self.bodies[i];
                let near = (0..self.bodies.len()).filter(|&j| j != i && self.bodies[j].alive && !self.bodies[j].wanderer && self.bodies[j].village == b.village && self.adult(j))
                    .map(|j| (dist_m((self.bodies[j].x - b.x) as i64, (self.bodies[j].y - b.y) as i64), j)).min();
                if let Some((d, j)) = near {
                    // (That adult keeps it: its carer, the one it may walk to unseen, `can_walk_to`.)
                    self.ext3.carer[i] = j as u32;
                    if self.x9.back[i] { if d <= NEAR3_M.mul_div(1, 2) { self.x9.back[i] = false; } } else if d > NEAR3_M { self.x9.back[i] = true; }
                    // (With the child, the adult goes no faster than it; waiting for it, half that.)
                    let back = self.x9.back[i] && !matches!(b.act, Act::Flee { .. }) && !b.down();
                    let cap = child_pace(self.bodies[i].pace, a) / if back { 2 } else { 1 };
                    self.pace_cap[j] = if self.pace_cap[j] == 0 { cap } else { self.pace_cap[j].min(cap) };
                    if !back { continue; }
                    let to = self.handle_of_body(j);
                    if self.sw.range6 { self.report_turned(i, to); }
                    let b = &mut self.bodies[i];
                    b.act = Act::WalkTo(to); b.asleep = false; b.slept_at = 0;
                    self.x9.back_ticks += 1;
                    continue;
                }
            }
            let v = self.bodies[i].village as usize;
            let Some(&(hut, _)) = self.huts.get(v) else { continue };
            let b = &self.bodies[i];
            let dh = dist((self.places[hut].x - b.x) as i64, (self.places[hut].y - b.y) as i64);
            // (`range4`: the way from home to the village's water, and the water itself.)
            let (way, water) = match self.hut_water.get(v) {
                Some(&q) if self.sw.range3 && self.sw.range4 && q != usize::MAX => {
                    let (hx, hy, wx, wy) = (self.places[hut].x, self.places[hut].y, self.places[q].x, self.places[q].y);
                    (to_segment(b.x, b.y, hx, hy, wx, wy), (dist((wx - b.x) as i64, (wy - b.y) as i64) < dh).then_some(q))
                }
                _ => (i64::MAX, None),
            };
            // (`range3`: home is an anchor too.)
            let dhome = dh.min(way);
            let home = k == NOBODY || (self.sw.range3 && dhome < dk);
            let near = if home { dhome } else { dk };
            // (`range5`: walked to the village's water, it is let go only once it stands by it.)
            let to_water = self.sw.range5 && home && water.is_some();
            // (`range6`: walked home, it goes to the hut's well while it has water, else to the
            // hut, and is let go only by it.)
            let home_to = if self.sw.range6 && home && !to_water { Some(self.well_of(v).unwrap_or(hut)) } else { None };
            let water = water.or(home_to);
            // (If the world refuses the walk there, it is let go as before, so it never stands frozen.)
            let refused = self.x9.run.get(i).is_some_and(|&r| r > 0);
            let done = if (to_water || home_to.is_some()) && !refused { let q = water.unwrap(); dist_m((self.places[q].x - b.x) as i64, (self.places[q].y - b.y) as i64) <= WATER_STAND } else { Metres(near) <= CHILD_RANGE.mul_div(1, 2) };
            if self.x9.back[i] { if done { self.x9.back[i] = false; } } else if Metres(near) > CHILD_RANGE { self.x9.back[i] = true; }
            if !self.x9.back[i] || matches!(b.act, Act::Flee { .. }) || b.down() { continue; }
            let to = if home { Handle(self.places[water.unwrap_or(hut)].key) } else {
                let cap = child_pace(self.bodies[i].pace, a) / 2;
                let c = k as usize;
                self.pace_cap[c] = if self.pace_cap[c] == 0 { cap } else { self.pace_cap[c].min(cap) };
                self.handle_of_body(c)
            };
            if self.sw.range6 { self.report_turned(i, to); }
            let b = &mut self.bodies[i];
            b.act = Act::WalkTo(to); b.asleep = false; b.slept_at = 0;
            self.x9.back_ticks += 1;
        }
    }
    /// Note 11 (`range6`): a walk the range rules turn back to `to` is reported to the mind as
    /// refused (a walk on a bearing as `Handle(0)`, as `walk_failed` does), unless it was already
    /// to `to`; counted.
    fn report_turned(&mut self, i: usize, to: Handle) {
        let h = match self.bodies[i].act { Act::WalkTo(h) | Act::Eat(h) | Act::Drink(h) | Act::Wash(h) | Act::PickUp(h) | Act::LightFire(h) | Act::Tend(h) | Act::Strike(h) => h, Act::Walk { .. } => Handle(0), _ => return };
        if h == to { return; }
        self.bodies[i].outcomes.push(Outcome::Refused(h));
        self.x11.turned += 1;
    }
    /// Note 11 (`range6`): is this child short of `KID_THIRSTY` per mille of what would kill it?
    fn very_thirsty(&self, i: usize) -> bool {
        let lethal = DEAD_DRY as i64 * self.size(i).max(250) / 1000;
        self.bodies[i].dry as i64 * 1000 >= KID_THIRSTY * lethal
    }
    /// Note 11 (`range8`): has this child less than `KID_HUNGRY_H` hours of energy at rest?
    fn very_hungry(&self, i: usize) -> bool {
        let b = &self.bodies[i];
        (b.fed + b.fat).max(0) * 1000 < 95 * self.size(i).max(1) * KID_HUNGRY_H * 3600
    }
    /// `winter`: a load of nuts (kJ): `NUT_LOAD`, or `STORE4_LOAD` with `store4`.
    pub fn nut_load(&self) -> i32 { if self.sw.store4 { STORE4_LOAD } else { NUT_LOAD } }
    /// Note 11 (`range6`, scaffolding): a very thirsty child (fleeing or down, it is left be) is
    /// brought to water by its keeper: it drinks at `water_for`'s water, walking there (`range9`:
    /// if the world refused its walk there, at the hut's well instead, or else it is left to the
    /// range rules, not sent there again each tick), and its keeper, if within `CHILD_RANGE`,
    /// awake, not fleeing or down and not near a lethal limit itself, walks there at the child's
    /// pace. False if it was left be. (Note 14, `range10`: children of 8 to 11 too.)
    fn bring_to_water(&mut self, i: usize, k: u32, dk: i64) -> bool {
        if matches!(self.bodies[i].act, Act::Flee { .. }) || self.bodies[i].down() { return false; }
        let a = self.age(i);
        let refused = self.sw.range9 && self.x9.run.get(i).is_some_and(|&r| r > 0);
        let q = if refused { self.water_for(i).and_then(|q| self.well_of(self.bodies[i].village as usize).filter(|&w| w != q)) } else { self.water_for(i) };
        let Some(q) = q else { return false };
        let h = Handle(self.places[q].key);
        let b = &mut self.bodies[i]; b.act = Act::Drink(h); b.asleep = false; b.slept_at = 0;
        self.x11.brought += 1;
        if k != NOBODY {
            let c = k as usize;
            let cb = &self.bodies[c];
            if cb.alive && !cb.asleep && !cb.down() && !matches!(cb.act, Act::Flee { .. }) && Metres(dk) <= CHILD_RANGE && self.life_hours(c) >= FETCH_YIELD_H {
                let cap = child_pace(self.bodies[i].pace, a);
                self.pace_cap[c] = if self.pace_cap[c] == 0 { cap } else { self.pace_cap[c].min(cap) };
                self.bodies[c].act = Act::WalkTo(h);
            }
        }
        true
    }
    /// Note 12 (`range9`, scaffolding): a very hungry child is brought to food by its keeper, as a
    /// very thirsty one is to water (`range6`): it eats at `food_for`'s place, walking there, and
    /// its keeper, if within `CHILD_RANGE`, awake, not fleeing or down and not near a lethal limit
    /// itself, walks there at the child's pace. Fleeing or down, or with no food within reach of
    /// home, it is left to the range rules as before (false).
    fn bring_to_food(&mut self, i: usize, k: u32, dk: i64) -> bool {
        if matches!(self.bodies[i].act, Act::Flee { .. }) || self.bodies[i].down() { return false; }
        let Some(q) = self.food_for(i) else { self.x12.none += 1; return false };
        let h = Handle(self.places[q].key);
        if matches!(self.places[q].what, What::Larder(_)) { self.x12.larder += 1; } else { self.x12.plant += 1; }
        if self.fetched_now.len() < self.bodies.len() { self.fetched_now.resize(self.bodies.len(), false); }
        self.fetched_now[i] = true;
        let a = self.age(i);
        let b = &mut self.bodies[i]; b.act = Act::Eat(h); b.asleep = false; b.slept_at = 0;
        if k != NOBODY {
            let c = k as usize;
            let cb = &self.bodies[c];
            if cb.alive && !cb.asleep && !cb.down() && !matches!(cb.act, Act::Flee { .. }) && Metres(dk) <= CHILD_RANGE && self.life_hours(c) >= FETCH_YIELD_H {
                let cap = child_pace(self.bodies[i].pace, a);
                self.pace_cap[c] = if self.pace_cap[c] == 0 { cap } else { self.pace_cap[c].min(cap) };
                self.bodies[c].act = Act::WalkTo(h);
            }
        }
        true
    }
    /// Note 12 (`range9`): the food a very hungry child is brought to: its village's larder while
    /// it holds food that may be eaten now (beyond what is `kept`), else the nearest food plant
    /// with food on it (not burnt) on the child's piece of land within `OLDER_RANGE` of its hut
    /// (ties by index); none if there is neither.
    fn food_for(&self, i: usize) -> Option<usize> {
        let b = &self.bodies[i];
        let v = b.village as usize;
        let &(hut, _) = self.huts.get(v)?;
        if let Some(p) = (self.made0..self.places.len()).find(|&p| self.places[p].what == What::Larder(v as u8)) {
            if self.places[p].amount - self.kept_for(p, i) > 0 { return Some(p); }
        }
        let (hx, hy) = (self.places[hut].x, self.places[hut].y);
        let tr = &self.terrain;
        let day = self.day();
        let mine = self.land.get(tr.patch_of(b.x, b.y)).copied().unwrap_or(NO_LAND);
        (0..self.made0).filter(|&k| { let q = &self.places[k]; matches!(q.what, What::Plant(_)) && q.on && q.amount > 0 && day >= q.burnt && dist_m((q.x - hx) as i64, (q.y - hy) as i64) <= OLDER_RANGE })
            .filter(|&k| mine == NO_LAND || self.land.get(tr.patch_of(self.places[k].x, self.places[k].y)).copied() == Some(mine))
            .map(|k| (dist((self.places[k].x - b.x) as i64, (self.places[k].y - b.y) as i64), k)).min().map(|(_, k)| k)
    }
    /// Note 12 (`range9`): is this child starving now: less than `KID_HUNGRY_H` hours of energy at
    /// rest (`very_hungry`) and its short-term store below half (`FED_CAP / 2`, what keepers top
    /// it up to)? Once it has eaten its short-term store back above half it is let go to the
    /// range rules, so a child with spent reserves isn't held "very hungry" for months (the
    /// review of note 11, finding 2).
    fn starving(&self, i: usize) -> bool { self.very_hungry(i) && self.bodies[i].fed < FED_CAP / 2 }
    /// Note 11 (`range6`): village `v`'s hut's well, while it has water.
    fn well_of(&self, v: usize) -> Option<usize> {
        (self.made0..self.places.len()).find(|&k| self.places[k].what == What::Well(v as u8) && self.places[k].amount > 0)
    }
    /// Note 11 (`range6`): the water a very thirsty child is brought to: the nearer of the nearest
    /// lasting water on its piece of land and its hut's well while it has water (ties by index).
    fn water_for(&self, i: usize) -> Option<usize> {
        let b = &self.bodies[i];
        let tr = &self.terrain;
        let mine = self.land.get(tr.patch_of(b.x, b.y)).copied().unwrap_or(NO_LAND);
        let d = |k: usize| dist((self.places[k].x - b.x) as i64, (self.places[k].y - b.y) as i64);
        let wild = (0..self.made0).filter(|&k| self.places[k].what.lasting() && (mine == NO_LAND || self.land.get(tr.patch_of(self.places[k].x, self.places[k].y)).copied() == Some(mine)));
        wild.chain(self.well_of(b.village as usize)).map(|k| (d(k), k)).min().map(|(_, k)| k)
    }
    /// Note 11 (`range7`, a labelled world rule): a founder child of 8 to 11 beyond `OLDER_RANGE`
    /// of home is walked home until within `CHILD_RANGE` of the hut (woken, if it lay down out
    /// there), its turned walk reported as `range6` does; fleeing, down, or very thirsty, it is left
    /// be. Its keeper (as a small child's, `keeper`) feeds it as a small child's does (`keep_fed`):
    /// kept near home, it can't forage far, and foragers provision children of these ages
    /// (Hawkes, O'Connell and Blurton Jones 1995, under `OLDER_RANGE`).
    fn keep_older(&mut self, i: usize) {
        let v = self.bodies[i].village as usize;
        let Some(&(hut, _)) = self.huts.get(v) else { return };
        let b = &self.bodies[i];
        let dh = dist((self.places[hut].x - b.x) as i64, (self.places[hut].y - b.y) as i64);
        // (Its keeper, as a small child's, provisions it: `keep_fed`.)
        self.ext3.carer[i] = self.keeper(i).0;
        // (`range9`: very hungry and not very thirsty, it is brought to food by its keeper.)
        if self.sw.range9 && !self.very_thirsty(i) && self.starving(i) {
            let (k, dk) = self.keeper(i);
            if self.bring_to_food(i, k, dk) { self.x9.back[i] = false; return; }
        }
        // (`range8`: very hungry, it is let be, to walk to food.)
        if self.sw.range8 && !self.sw.range9 && self.very_hungry(i) { self.x9.back[i] = false; return; }
        // (`range10`: very thirsty, it is brought to water by its keeper, as a small child is, not
        // let go; once it has drunk, a walk home under way carries on.)
        if self.sw.range10 && self.sw.range6 && self.very_thirsty(i) {
            let (k, dk) = self.keeper(i);
            if self.bring_to_water(i, k, dk) { return; }
        }
        let b = &self.bodies[i];
        if self.x9.back[i] { if Metres(dh) <= CHILD_RANGE { self.x9.back[i] = false; } } else if Metres(dh) > OLDER_RANGE { self.x9.back[i] = true; }
        if !self.x9.back[i] || matches!(b.act, Act::Flee { .. }) || b.down() || self.very_thirsty(i) { return; }
        let to = Handle(self.places[hut].key);
        if self.sw.range6 { self.report_turned(i, to); }
        let b = &mut self.bodies[i];
        b.act = Act::WalkTo(to); b.asleep = false; b.slept_at = 0;
        self.x11.older += 1;
    }
    /// Note 09 (`range2`, a labelled world practice): a child of 3 to `KEEP_D` within
    /// `CHILD_RANGE` of its keeper is given water when short and food while its short-term store is
    /// below half, from the keeper's body (while the keeper has `KID_FEED_FLOOR` left), as a carried
    /// child is, and water only while the keeper is less than `KEEP_DRY` short itself; every joule
    /// and millilitre through both books.
    fn keep_fed(&mut self) {
        for i in 0..self.bodies.len() {
            if !self.bodies[i].alive || self.bodies[i].wanderer { continue; }
            let a = self.age(i);
            // (`range7`: founder children of 8 to 11 too; `range10`: every child of 8 to 11.)
            let older = self.sw.range7 && (self.ext3.born[i] < 0 || self.sw.range10);
            let top = if self.sw.handover { HANDOVER_TO } else if older { ADULT_D } else { KEEP_D };
            if a < CARE_D || a >= top { continue; }
            // (`handover`: a child the range rules don't keep, up to 14, is fed by its keeper too.)
            let c = if a < KEEP_D || (older && a < ADULT_D) { self.ext3.carer[i] } else { self.keeper(i).0 };
            if c == NOBODY || !self.bodies[c as usize].alive { continue; }
            let c = c as usize;
            let (b, cb) = (&self.bodies[i], &self.bodies[c]);
            if dist_m((cb.x - b.x) as i64, (cb.y - b.y) as i64) > CHILD_RANGE { continue; }
            let size = self.size(i);
            let room = (FED_CAP / 2 - b.fed).max(0).min(NURSE_J * size / 1000);
            // (`floor2`: keepers feed children down to a lower floor.)
            let floor = if self.sw.floor2 { KID_FEED_FLOOR2 } else { KID_FEED_FLOOR };
            let j = if cb.fed + cb.fat > floor { room.min(cb.fed + cb.fat - floor) } else { 0 };
            // (Water only while the keeper isn't thirsty itself.)
            let ml = if cb.dry < KEEP_DRY { b.dry.clamp(0, NURSE_ML).min(KEEP_DRY - cb.dry) } else { 0 };
            // (`handover`: from 8, at most the keeper's share of what the child spent this tick; a
            // child in need, starving or very thirsty, is given what it lacks, as a younger one is.)
            let (j, ml) = if self.sw.handover && a >= HANDOVER_FROM {
                let p = handover_share(a);
                let (sj, sml) = self.spent_now.get(i).copied().unwrap_or((0, 0));
                (if self.starving(i) { j } else { j.min(sj * p / 1000) }, if self.very_thirsty(i) { ml } else { ml.min((sml as i64 * p / 1000) as i32) })
            } else { (j, ml) };
            let cb = &mut self.bodies[c];
            let from_fed = j.min(cb.fed); cb.fed -= from_fed; cb.fat -= j - from_fed; cb.burnt_j += j;
            cb.dry += ml; cb.lost += ml as i64;
            let b = &mut self.bodies[i];
            b.fed += j; b.eaten += j; b.dry -= ml; b.drunk += ml as i64;
            let x = &mut self.ext3;
            x.given_j += j; x.got_j += j; x.given_ml += ml as i64; x.got_ml += ml as i64;
        }
    }
    /// Note 09 (`orphans`, a labelled world practice): an adult sent to fetch a carried child walks to
    /// it, unless asleep, fleeing, or within `FETCH_YIELD_H` of a lethal limit itself.
    fn fetchers(&mut self) {
        for i in 0..self.bodies.len() {
            let c = self.x9.fetch[i];
            if c == NOBODY || !self.bodies[i].alive { continue; }
            let c = c as usize;
            let cb = &self.bodies[c];
            if !cb.alive || cb.asleep || matches!(cb.act, Act::Flee { .. }) || self.life_hours(c) < FETCH_YIELD_H { continue; }
            let h = self.handle_of_body(i);
            self.bodies[c].act = Act::WalkTo(h);
        }
    }
    /// What of larder `p` body `i` can't eat now: `kept`, except that (`range9`) a starving child
    /// of 3 to 11 is fed from the store whatever is kept for winter.
    fn kept_for(&self, p: usize, i: usize) -> i32 {
        if self.sw.range9 && matches!(self.places[p].what, What::Larder(_)) && (CARE_D..ADULT_D).contains(&self.age(i)) && !self.bodies[i].wanderer && self.starving(i) { return 0; }
        self.kept(p)
    }
    /// `winter` (a labelled world rule: the winter store is kept for winter): the dried food in
    /// larder `p` that can't be eaten yet, outside `winter_season` (kJ; 0 otherwise).
    pub fn kept(&self, p: usize) -> i32 {
        match self.places[p].what { What::Larder(v) if self.sw.winter && !winter_season(self.doy()) && (!self.sw.store2 || dried_season(self.doy())) => self.ext3.dried.get(v as usize).copied().unwrap_or(0).min(self.places[p].amount as i64) as i32, _ => 0 }
    }
    /// The births book (must be 0): what carers gave less what children got.
    pub fn birth_gap(&self) -> (i64, i64) { (self.ext3.given_j - self.ext3.got_j, self.ext3.given_ml - self.ext3.got_ml) }
    /// `winter`: the carried-nuts book (must be 0): gathered, less put, dropped and still carried.
    pub fn nut_gap(&self) -> i64 { self.ext3.nuts_taken - self.ext3.nuts_put - self.ext3.nuts_dropped - self.ext3.nuts.iter().map(|&m| m as i64).sum::<i64>() }
    /// Hours this body has before its nearest lethal limit at rest (`lethal`): water short of the
    /// limit at a resting loss, energy stores at a resting burn, and the core above the cold limit
    /// at its present cooling once shivering is spent.
    pub fn life_hours(&self, i: usize) -> u16 {
        let b = &self.bodies[i];
        let size = self.size(i).max(1);
        let sw = size.max(250);
        let dry_ticks = ((DEAD_DRY as i64 * sw / 1000 - b.dry as i64).max(0)) * 1000 / (7 * sw);
        let food_ticks = (b.fed + b.fat).max(0) * 1000 / (95 * TICK as i64 * size);
        // (Cold: the core falls only once the body's own defence is spent: resting heat plus the
        // most shivering adds, `body_tick`'s 300 W.)
        let net = 95 + 300 + b.skin_w as i64;
        let cold_ticks = if net < 0 { (b.core - DEAD_COLD).max(0) as i64 * 7 / (-net * 8) } else { i64::MAX / 2 };
        (dry_ticks.min(food_ticks).min(cold_ticks) * TICK as i64 / HOUR as i64).clamp(0, u16::MAX as i64 - 1) as u16
    }

    /// `harm1`: how near each lethal limit the body is, as felt (water, energy, the core's heat).
    /// Each limit's time at rest, counted as `life_hours` counts it (water short of the limit at a
    /// resting loss; energy stores at a resting burn; the core above the cold limit at its present
    /// cooling once shivering is spent), read on the felt needs' scale past their old cap
    /// (`harm_felt_of`): 0 while the limit is `HARM_H_S` or more away, else 1000 (at that horizon)
    /// rising evenly to 2000 at the limit.
    pub fn harm_felt(&self, i: usize) -> [u16; 3] { self.harm_secs(i).map(harm_felt_of) }
    /// `harm1`: the hours left at rest before each lethal limit within the horizon (0 beyond it).
    pub fn harm_hours(&self, i: usize) -> [u16; 3] { self.harm_secs(i).map(|t| if t < HARM_H_S { (t.max(0) / HOUR as i64) as u16 } else { 0 }) }
    /// `harm2`: the seconds left before each lethal limit (water, energy, the core's heat) for a
    /// body that walks the whole time: the same sums as `harm_secs`, at the body's walking rates
    /// (`REST_LOSS_ML` + `WALK_EXTRA_ML` of water a tick, `WALK_BURN_W`; the core's heat at the
    /// walking burn). How far a source may be, in walking time, for the body to reach it before
    /// the limit. (Capped at `u32::MAX`; read only past the old cap.)
    pub fn harm_walk_secs(&self, i: usize) -> [u32; 3] {
        let b = &self.bodies[i];
        let size = self.size(i).max(1);
        let sw = size.max(250);
        let dry_s = ((DEAD_DRY as i64 * sw / 1000 - b.dry as i64).max(0)) * 1000 * TICK as i64 / ((REST_LOSS_ML + WALK_EXTRA_ML) * sw);
        let food_s = (b.fed + b.fat).max(0) * 1000 / (WALK_BURN_W * size);
        let net = WALK_BURN_W + 300 + b.skin_w as i64;
        let cold_s = if net < 0 { (b.core - DEAD_COLD).max(0) as i64 * 7 * TICK as i64 / (-net * 8) } else { u32::MAX as i64 };
        [dry_s, food_s, cold_s].map(|t| t.clamp(0, u32::MAX as i64) as u32)
    }
    /// `harm1`: the seconds left at rest before each lethal limit (water, energy, the core's heat).
    fn harm_secs(&self, i: usize) -> [i64; 3] {
        let b = &self.bodies[i];
        let size = self.size(i).max(1);
        let sw = size.max(250);
        // (In seconds, at rest: the same sums as `life_hours`, kept to the second.)
        let dry_s = ((DEAD_DRY as i64 * sw / 1000 - b.dry as i64).max(0)) * 1000 * TICK as i64 / (REST_LOSS_ML * sw);
        let food_s = (b.fed + b.fat).max(0) * 1000 / (REST_BURN_W * size);
        let net = REST_BURN_W + 300 + b.skin_w as i64;
        let cold_s = if net < 0 { (b.core - DEAD_COLD).max(0) as i64 * 7 * TICK as i64 / (-net * 8) } else { i64::MAX / 4 };
        [dry_s, food_s, cold_s]
    }

    pub fn day(&self) -> u32 { (self.t / DAY_S) as u32 }
    pub fn doy(&self) -> i32 { (self.day() as u64 % YEAR_D) as i32 }

    pub fn handle_of_place(&self, i: usize) -> Handle { Handle(self.places[i].key) }
    pub fn handle_of_body(&self, i: usize) -> Handle { let u = if self.sw.births { self.ext3.uid[i] as u64 } else { i as u64 }; Handle(hash(self.seed, u, 0, 0xb0d1)) }
    pub fn handle_of_herd(&self, k: usize) -> Handle { Handle(hash(self.seed, k as u64, 0, 0x4e7d)) }
    pub fn handle_of_pack(&self, k: usize) -> Handle { Handle(hash(self.seed, k as u64, 0, 0x9ac4)) }
    pub fn handle_of_flame(&self, patch: u32) -> Handle { Handle(hash(self.seed, patch as u64, 0, 0xf1a3)) }
    /// What a handle names, for applying acts (`None`: nothing the world knows).
    pub fn resolve(&self, h: Handle) -> Option<Target> {
        if let Ok(k) = self.index.binary_search_by_key(&h.0, |x| x.0) { return Some(self.index[k].1); }
        self.burning.iter().find(|b| self.handle_of_flame(b.patch) == h).map(|b| Target::Flame(b.patch))
    }
    pub fn target_xy(&self, t: Target) -> (i32, i32) {
        match t { Target::Place(i) => (self.places[i].x, self.places[i].y), Target::Body(i) => (self.bodies[i].x, self.bodies[i].y), Target::Herd(k) => (self.herds[k].x, self.herds[k].y),
            Target::Pack(k) => (self.packs[k].x, self.packs[k].y), Target::Flame(p) => self.terrain.centre(p as usize) }
    }

    // ------------------------------------------------------------------ sky, air, weather

    /// The sky now: the sun's height (sin, Q12), its bearing, the light level (0..1000, cloud
    /// included) and the moon's light (Q12, 0 none .. 4096 a full moon overhead).
    pub fn sky(&self) -> Sky { sky_at(self.t, self.weather.cloud) }

    /// Air temperature at a patch now (tenths of a degree C).
    pub fn temp_dc(&self, patch: usize) -> i32 {
        let s = self.sky();
        let summer = summer(self.doy());
        let tr = &self.terrain;
        // The day's swing lags the sun by about two hours.
        let h = ((self.t % DAY_S) as i64 - 43_200 - 7_200) * 4096 / DAY_S as i64;
        if self.sw.fvweather {
            // (`fvweather`: the station's day, low to high, lapsed from its height.)
            let (lo, hi) = sky::low_high_dc(sky::station_day(self.seed, self.t / DAY_S));
            let mut t = (lo + hi) / 2 + (hi - lo) / 2 * cos(h as i32) / 4096;
            t -= 65 * (tr.height[patch] as i32 - sky::STATION_M) / 1000;
            if s.sun < 0 && self.weather.cloud < 400 && self.weather.wind < 30 { t -= (tr.hollow[patch] as i32).min(60) * 2 / 3 + 10; }
            return t;
        }
        let mut t = 80 + 90 * summer / 1000;
        t += 55 * cos(h as i32) / 4096;
        t -= 65 * (tr.height[patch] as i32 - 200) / 1000;
        if s.sun < 0 && self.weather.cloud < 400 && self.weather.wind < 30 { t -= (tr.hollow[patch] as i32).min(60) * 2 / 3 + 10; }
        if self.weather.snap > 0 { t -= 130; }
        if self.weather.wet { t -= 15; }
        t
    }
    /// Wind at a patch (dm/s), with this sub-step's gust.
    pub fn wind_at(&self, patch: usize, sub: u64) -> i32 {
        let tr = &self.terrain;
        let f = (1000 + tr.expo[patch] as i32 * 6 - tr.hollow[patch] as i32 * 4).clamp(300, 2200);
        let base = self.weather.wind * f / 1000;
        let (px, py) = (patch as i32 % tr.w / 16, patch as i32 / tr.w / 16);
        let g = roll(self.seed, self.t / SUB + sub, (py * 64 + px) as u64, 0x6057, 1000) as i32;
        base + if g > 850 { base * (g - 850) / 190 } else { 0 }
    }
    /// The mean wind at a patch (dm/s): `wind_at` without the gust, open ground ×1.0, and a top's
    /// speed-up a fifth of `wind_at`'s (see `body_wind`).
    pub fn wind_mean_at(&self, patch: usize) -> i32 {
        let tr = &self.terrain;
        let e = tr.expo[patch] as i32;
        let up = if e > 0 { e * TOP_PM_PER_M / TOP_PM_DIV } else { e * 6 };
        let f = (1000 + up - tr.hollow[patch] as i32 * 4).clamp(300, TOP_MAX);
        self.weather.wind * f / 1000
    }
    /// Is this body lying, for the wind it feels: asleep, or down.
    fn lies_low(&self, i: usize) -> bool { let b = &self.bodies[i]; b.asleep || b.posture == super::sense::Posture::Lying }
    /// The wind a body's heat loss feels (dm/s): the mean wind at its patch at the body's height
    /// (`body_wind`); a carried child (`held_heat`) takes its carrier's height.
    pub fn wind_on_body(&self, i: usize, patch: usize) -> i32 { body_wind(self.wind_mean_at(patch), self.lies_low(i)) }
    /// Rain at a patch (per mille): wetter where the wind climbs, drier in a ridge's lee.
    pub fn rain_at(&self, patch: usize) -> i32 {
        if !self.weather.wet { return 0; }
        let tr = &self.terrain;
        let (x, y) = (patch as i32 % tr.w, patch as i32 / tr.w);
        let (dx, dy) = fixed::along(self.weather.wind_from, 3);
        let (ux, uy) = ((x + dx as i32).clamp(0, tr.w - 1), (y + dy as i32).clamp(0, tr.h - 1));
        let climb = tr.height[patch] as i32 - tr.height[tr.idx(ux, uy)] as i32;
        // (`fvweather`: measured hours are not cut to the old scale's top, 1 000.)
        let r = self.weather.rain * (1000 + climb * 8).clamp(250, 2500) / 1000;
        if self.sw.fvweather { r } else { r.min(1000) }
    }
    /// Note 07 (`snow`): how much what falls at a patch wets (per mille): rain as `rain_at`; below
    /// 0 °C it is snow, wetting `SNOW_WET` per mille as much.
    pub fn wetting_at(&self, patch: usize) -> i32 {
        let r = self.rain_at(patch);
        if self.sw.snow && r > 0 && self.temp_dc(patch) < 0 { r * SNOW_WET / 1000 } else { r }
    }
    /// `fvweather`: the hour's sky from fv-weather (`sky`).
    fn sky_step(&mut self) {
        let b = self.t / HOUR;
        if b == self.weather.block { return; }
        self.weather.block = b;
        let h = sky::hour(sky::station_day(self.seed, self.t / DAY_S), (self.t % DAY_S / HOUR) as u8);
        let was = self.weather.wet;
        // (An hour of 0.1 mm or more is a wet one: a tenth of a millimetre, the least a rain
        // hour is counted by.)
        self.weather.wet = h.mm100 >= 10;
        self.weather.rain = if self.weather.wet { h.mm100 * 2 } else { 0 };
        self.weather.cloud = h.cloud;
        self.weather.wind = h.wind.clamp(0, 300);
        if h.from >= 0 { self.weather.wind_from = h.from; }
        self.weather.snap = 0;
        // Dry storms light fires: a front breaking a long dry spell in summer.
        let season = (self.doy() as usize * 4 / 365).min(3);
        if self.sw.fire && self.weather.wet && !was && self.weather.dry > 650 && season == 1 {
            let k = 1 + roll(self.seed, b, 0, 8, 3) as i32;
            for j in 0..k {
                let p = roll(self.seed, b, j as u64, 0x11e, self.fuel.len() as u64) as usize;
                if self.ignite(p as u32) { self.stats.lightning += 1; }
            }
        }
    }
    fn weather_step(&mut self) {
        if self.sw.fvweather { return self.sky_step(); }
        let b = self.t / (3 * HOUR);
        if b == self.weather.block { return; }
        self.weather.block = b;
        let doy = self.doy();
        let season = (doy as usize * 4 / 365).min(3);
        let r = |salt: u64, m: u64| roll(self.seed, b, 0, salt, m) as i32;
        let start = [190, 70, 210, 240][season];
        let was = self.weather.wet;
        self.weather.wet = if was { r(1, 1000) < 680 } else { r(1, 1000) < start };
        if self.weather.wet && !was { self.weather.rain = 250 + r(2, 750); }
        if !self.weather.wet { self.weather.rain = 0; }
        // Wind wanders, pulled back towards the west.
        let drift = r(3, 801) - 400;
        let back = (3072 - self.weather.wind_from + 2048).rem_euclid(4096) - 2048;
        self.weather.wind_from = (self.weather.wind_from + drift + back / 6).rem_euclid(4096);
        if self.sw.wind2 {
            // (`wind2`: pulled a quarter of the way back to the season's mean each 3 hours, with
            // a random push; now and then a storm, mostly in winter.)
            let mean = WIND_MEAN.0 - WIND_MEAN.1 * summer(doy) / 1000 + if self.weather.wet { WIND_WET } else { 0 };
            let w = self.weather.wind;
            let storm = if r(9, 1000) < if summer(doy) < 0 { 8 } else { 3 } { 60 + r(10, 80) } else { 0 };
            self.weather.wind = (w + (mean - w) / 4 + r(4, 31) - 15 + storm).clamp(0, 300);
        } else {
            self.weather.wind = (self.weather.wind + r(4, 41) - 20 + if self.weather.wet { 6 } else { -3 }).clamp(5, 160);
        }
        self.weather.cloud = if self.weather.wet { 850 + r(5, 150) } else { r(5, 650) };
        // Cold snaps: in winter, now and then, for two to six days.
        if self.sw.snaps {
            if self.weather.snap > 0 { self.weather.snap -= 1; }
            else if (season == 3 || doy < 20) && r(6, 1000) < 9 { self.weather.snap = 16 + r(7, 33); self.stats.snaps += 1; }
        }
        // Dry storms light fires: a front breaking a long dry spell in summer.
        if self.sw.fire && self.weather.wet && !was && self.weather.dry > 650 && season == 1 {
            let k = 1 + r(8, 3);
            for j in 0..k {
                let p = roll(self.seed, b, j as u64, 0x11e, self.fuel.len() as u64) as usize;
                if self.ignite(p as u32) { self.stats.lightning += 1; }
            }
        }
    }
    /// Per tick: fuel dryness and groundwater follow rain, sun and season.
    fn moisture_step(&mut self) {
        let season = (self.doy() as usize * 4 / 365).min(3);
        let tk = self.t / TICK;
        let wt = &mut self.weather;
        if wt.wet { wt.dry = (wt.dry - 30 * wt.rain / 1000 - 2).max(0); wt.ground = (wt.ground + 3 * wt.rain / 1000 + 1).min(1000); }
        else {
            let every = [6u64, 3, 5, 18][season];
            if tk % every == 0 { wt.dry = (wt.dry + 1).min(1000); }
            let g = [20u64, 3, 9, 60][season];
            if tk % g == 0 { wt.ground = (wt.ground - 1).max(0); }
        }
    }

    // ------------------------------------------------------------------ fire

    pub fn burning_at(&self, p: u32) -> Option<usize> { self.burning.binary_search_by_key(&p, |b| b.patch).ok() }
    /// Set a patch alight. (`fire2`: a new fire, or a spot fire, takes some minutes to establish:
    /// its heat ramps up from nothing.)
    pub fn ignite(&mut self, p: u32) -> bool { self.ignite_at(p, if self.sw.fire2 { 0 } else { 200 }) }
    /// Set a patch alight with this heat (0..1000).
    pub fn ignite_at(&mut self, p: u32, heat0: i32) -> bool {
        let tr = &self.terrain;
        if (p as usize) >= self.fuel.len() || tr.water[p as usize] != 0 || self.fuel[p as usize] < 20 { return false; }
        match self.burning.binary_search_by_key(&p, |b| b.patch) {
            Ok(_) => false,
            Err(k) => {
                self.burning.insert(k, Burn { patch: p, heat: heat0, left: self.fuel[p as usize] as i32 * 2 }); self.stats.fires_started += (self.burning.len() == 1) as u32;
                if self.sw.fire2 { if let Ok(q) = self.ext.front.binary_search_by_key(&p, |x| x.0) { self.ext.front.remove(q); } }
                true
            }
        }
    }
    /// One hazard sub-step of wildfire: burning patches heat up, burn down, spread (faster
    /// downwind and uphill, slower in rain), and throw embers downwind in gusts.
    fn fire_sub(&mut self, sub: u64) {
        if self.burning.is_empty() { if self.sw.fire2 { self.ext.front.clear(); } return; }
        if self.sw.fire2 { return self.fire_sub2(sub); }
        let tr = self.terrain.clone();
        let dry = self.weather.dry;
        let wto = (self.weather.wind_from + 2048) % 4096;
        let mut new: Vec<u32> = vec![];
        let st = self.t / SUB + sub;
        for k in 0..self.burning.len() {
            let b = self.burning[k];
            let p = b.patch as usize;
            let rain = self.rain_at(p);
            let wind = self.wind_at(p, sub);
            let (x, y) = (p as i32 % tr.w, p as i32 / tr.w);
            for (n, (dx, dy)) in [(0, -1), (1, 0), (0, 1), (-1, 0), (1, -1), (1, 1), (-1, 1), (-1, -1)].into_iter().enumerate() {
                let (nx, ny) = (x + dx, y + dy);
                if !tr.inside(nx, ny) { continue; }
                let j = tr.idx(nx, ny);
                if tr.water[j] != 0 || self.fuel[j] < 20 || self.burning_at(j as u32).is_some() { continue; }
                let dir = bearing(dx as i64, dy as i64);
                let align = (cos(dir - wto)).max(0) as i64 * wind as i64 / 4096;
                let up = (tr.height[j] as i64 - tr.height[p] as i64).max(0);
                let mut c = 420i64 * dry as i64 / 1000 * (100 + align * 6) / 100 * self.fuel[j] as i64 / 128 * (1000 + up * 12) / 1000 * b.heat as i64 / 1000;
                if rain > 0 { c = c * (1000 - rain as i64) / 10_000; }
                if (roll(self.seed, st, (p * 8 + n) as u64, 0xf5e, 100_000) as i64) < c { new.push(j as u32); }
            }
            // Embers on a gust.
            if b.heat > 500 && wind > 60 {
                let c = 3 * (wind as i64 - 40) / 20 * dry as i64 / 1000;
                if (roll(self.seed, st, p as u64, 0xf5f, 100_000) as i64) < c {
                    let far = 2 + roll(self.seed, st, p as u64, 0xf60, 7) as i64;
                    let a = wto + roll(self.seed, st, p as u64, 0xf61, 601) as i32 - 300;
                    let (dx, dy) = fixed::along(a, far);
                    let (nx, ny) = (x + dx as i32, y + dy as i32);
                    if tr.inside(nx, ny) { new.push(tr.idx(nx, ny) as u32); self.stats.spotting += 1; }
                }
            }
        }
        for b in self.burning.iter_mut() {
            b.left -= 1;
            b.heat = if b.left > 40 { (b.heat + 60).min(1000) } else { (b.heat - 25).max(0) };
        }
        let raining = self.weather.wet;
        let mut out = vec![];
        for b in self.burning.iter_mut() { if raining { b.left -= 3; } if b.left <= 0 || b.heat <= 0 { out.push(b.patch); } }
        for p in out {
            if let Some(k) = self.burning_at(p) { self.burning.remove(k); }
            self.fuel[p as usize] = 0;
            self.stats.patches_burnt += 1;
            let day = self.day();
            for pl in self.places.iter_mut().filter(|q| q.patch == p) {
                if matches!(pl.what, What::Plant(_)) { pl.amount = 0; pl.burnt = day + 60; }
                if pl.what.wood() { pl.amount = pl.amount.min(2_000); }
            }
        }
        new.sort_unstable(); new.dedup();
        for p in new { self.ignite(p); }
    }
    /// Dead fine-fuel moisture (%) at a patch now (`fire2`): from the season's dryness (4 % at its
    /// driest, 24 % at its wettest), wetter by night (humidity recovers: Cruz & Alexander 2019)
    /// and in rain.
    pub fn fuel_moisture(&self, p: usize) -> i64 {
        let mut m = 4 + (1000 - self.weather.dry as i64) * 20 / 1000;
        if self.sky().sun < 0 { m += 6; }
        if self.rain_at(p) > 0 { m += 20; }
        m.clamp(0, 40)
    }
    /// Head-fire rate of spread (m/h) at a patch for a wind of `u` km/h (`fire2`). Grass: Cheney et
    /// al. 1998, R = (0.054 + 0.269 U) φM km/h (0.209 U below 5 km/h), scaled by curing (none
    /// below half cured; here the season's dryness stands for curing). Forest and scrub: the
    /// "10 % rule" (Cruz & Alexander 2019), 10 % of the wind, by the same moisture factor taken
    /// relative to 5 %, at most 3 km/h. Thin fuel spreads slower.
    pub fn head_rate(&self, p: usize, u: i64) -> i64 {
        let m = self.fuel_moisture(p) as usize;
        let phi = if u <= 10 { PHI_M_LO[m.min(40)] } else { PHI_M_HI[m.min(40)] } as i64;
        let forest = self.terrain.veg[p] >= 150;
        let r = if forest { (100 * u * phi / 583).min(3_000) } else {
            let base = if u >= 5 { 54 + 269 * u } else { 209 * u };
            let cure = ((self.weather.dry as i64 - 500) * 2).clamp(0, 1000);
            base * phi / 1000 * cure / 1000
        };
        r * (self.fuel[p] as i64).min(128) / 128
    }
    /// One hazard sub-step of wildfire, fitted to field rules (`fire2`; store's world-api.md, "Fire
    /// spread for the stand-in"). Each burning patch pushes the front into each neighbour at the
    /// rate for that direction × the time, and the neighbour catches when the front has crossed
    /// the distance between them (minimum travel time, as Phoenix and FARSITE do), not by a roll
    /// that moves a front at least a patch a step. Direction: an ellipse of length-to-breadth
    /// LB = 1 + 0.0012 U^2.154 (Alexander 1985), head at the downwind end, back rate = head / HB,
    /// spread from the rear focus. Slope: ×exp(0.069 θ) upslope, ÷ the same downslope, never below
    /// the back rate (McArthur). Spotting: none in grass; from forest only on severe days (head ≥
    /// 1.5 km/h), about 3 spot fires per km of front per hour, landing 0.3–2 km downwind, each
    /// establishing over some minutes.
    fn fire_sub2(&mut self, sub: u64) {
        let tr = self.terrain.clone();
        let wto = (self.weather.wind_from + 2048) % 4096;
        let st = self.t / SUB + sub;
        let mut add: Vec<(u32, i64)> = vec![];
        let mut spots: Vec<u32> = vec![];
        for k in 0..self.burning.len() {
            let b = self.burning[k];
            let p = b.patch as usize;
            let u = self.wind_at(p, sub) as i64 * 36 / 100;
            let (x, y) = (p as i32 % tr.w, p as i32 / tr.w);
            for (dx, dy) in [(0, -1), (1, 0), (0, 1), (-1, 0), (1, -1), (1, 1), (-1, 1), (-1, -1)] {
                let (nx, ny) = (x + dx, y + dy);
                if !tr.inside(nx, ny) { continue; }
                let j = tr.idx(nx, ny);
                if tr.water[j] != 0 || self.fuel[j] < 20 || self.burning_at(j as u32).is_some() { continue; }
                let head = self.head_rate(j, u);
                if head <= 0 { continue; }
                let lb = LB_PM[u.clamp(0, 100) as usize] as i64;
                let sq = ((lb * lb - 1_000_000).max(0) as u64).isqrt() as i64;
                let hb = (lb + sq) * 1000 / (lb - sq).max(1);
                let back = head * 1000 / hb.max(1000);
                let (a, c) = ((head + back) / 2, (head - back) / 2);
                let dir = bearing(dx as i64, dy as i64);
                let cs = cos(dir - wto) as i64;
                let mut r = (a * a - c * c) / (a - c * cs / 4096).max(1);
                // Slope.
                let d_m: i64 = if dx != 0 && dy != 0 { 424 } else { 300 };
                let grade = (tr.height[j] as i64 - tr.height[p] as i64) * 1000 / d_m;
                let sl = SLOPE_PM[(grade.unsigned_abs() as usize / 50).min(20)] as i64;
                r = if grade >= 0 { r * sl / 1000 } else { (r * 1000 / sl).max(back) };
                // An establishing fire spreads as it is: its heat per mille.
                // (Progress counts in straight-patch metres: a diagonal neighbour is 424 m off.)
                let mm = r * b.heat.clamp(0, 1000) as i64 / 1000 * SUB as i64 * 1000 / 3600 * 300 / d_m;
                if mm > 0 { add.push((j as u32, mm)); }
            }
            // Embers: forest only, on severe days, from the head (the patch downwind is unburnt).
            let (hx, hy) = fixed::along(wto, 1);
            let (hx, hy) = (x + hx as i32, y + hy as i32);
            let at_head = tr.inside(hx, hy) && { let q = tr.idx(hx, hy); self.fuel[q] >= 20 && self.burning_at(q as u32).is_none() };
            if at_head && tr.veg[p] >= 150 && b.heat > 500 {
                let head = self.head_rate(p, u);
                if head >= 1_500 {
                    // ~3 per km per hour from a 0.3 km patch, over one 15 s sub-step: 1 in 267 at 1.5 km/h.
                    let c = 375 * head / 1_500;
                    if (roll(self.seed, st, p as u64, 0xf62, 100_000) as i64) < c {
                        let mut far = 1i64;
                        while far < 7 && roll(self.seed, st, p as u64 * 8 + far as u64, 0xf63, 1000) < 500 { far += 1; }
                        let a = wto + roll(self.seed, st, p as u64, 0xf64, 341) as i32 - 170;
                        let (sx, sy) = fixed::along(a, far);
                        let (nx, ny) = (x + sx as i32, y + sy as i32);
                        if tr.inside(nx, ny) { spots.push(tr.idx(nx, ny) as u32); self.stats.spotting += 1; }
                    }
                }
            }
        }
        add.sort_unstable();
        if self.sw.fire3 {
            // (`fire3`: the fastest neighbour's push, not the sum; progress nothing pushes is lost.)
            let mut best: Vec<(u32, i64)> = vec![];
            for (j, mm) in add { match best.last_mut() { Some(b) if b.0 == j => b.1 = b.1.max(mm), _ => best.push((j, mm)) } }
            self.ext.front.retain(|f| best.binary_search_by_key(&f.0, |b| b.0).is_ok());
            add = best;
        }
        let mut catch: Vec<u32> = vec![];
        for (j, mm) in add {
            let q = match self.ext.front.binary_search_by_key(&j, |x| x.0) { Ok(q) => q, Err(q) => { self.ext.front.insert(q, (j, 0)); q } };
            self.ext.front[q].1 += mm;
            // Caught once the front has crossed from a neighbour's centre (the shortest way, 300 m).
            if self.ext.front[q].1 >= 300_000 { catch.push(j); }
        }
        for b in self.burning.iter_mut() {
            b.left -= 1;
            b.heat = if b.left > 40 { (b.heat + 40).min(1000) } else { (b.heat - 25).max(0) };
        }
        let raining = self.weather.wet;
        let mut out = vec![];
        for b in self.burning.iter_mut() { if raining { b.left -= 3; } if b.left <= 0 || (b.heat <= 0 && b.left <= 40) { out.push(b.patch); } }
        for p in out {
            if let Some(k) = self.burning_at(p) { self.burning.remove(k); }
            self.fuel[p as usize] = 0;
            self.stats.patches_burnt += 1;
            let day = self.day();
            for pl in self.places.iter_mut().filter(|q| q.patch == p) {
                if matches!(pl.what, What::Plant(_)) { pl.amount = 0; pl.burnt = day + 60; }
                if pl.what.wood() { pl.amount = pl.amount.min(2_000); }
            }
        }
        // A patch the front reaches catches at once; a spot fire establishes over some minutes.
        catch.sort_unstable(); catch.dedup();
        for p in catch { self.ignite_at(p, 600); }
        spots.sort_unstable(); spots.dedup();
        for p in spots { self.ignite_at(p, 0); }
    }
    /// `warm2`: radiant heat (W/m²) at a point from the lit hearths within 20 m: `WARM_CHI` of each
    /// one's heat over a sphere of the distance (taken as at least 0.5 m: positions are whole metres).
    pub fn hearth_flux(&self, x: i32, y: i32) -> i64 {
        self.places[self.made0..].iter().filter(|q| matches!(q.what, What::Hearth(_)) && q.lit).map(|q| {
            let d = dist((q.x - x) as i64, (q.y - y) as i64);
            if Metres(d) >= HEARTH_M { return 0; }
            let dm = (d * 10).max(5);
            // W/m² = P × χ ÷ (4π r²), r in decimetres: P × χ‰ × 100 ÷ (4π‰‰ × r²).
            hearth_power(q) * WARM_CHI * 100_000 / (12_566 * dm * dm) / 1000
        }).sum()
    }
    /// Radiant heat (W/m²) at a point from burning patches within 1.5 km, and the bearing of the
    /// strongest.
    pub fn fire_heat(&self, x: i32, y: i32) -> (i32, i32) {
        let tr = &self.terrain;
        let (mut tot, mut best, mut from) = (0i64, 0i64, 0i32);
        for b in &self.burning {
            let (cx, cy) = tr.centre(b.patch as usize);
            let (dx, dy) = ((cx - x) as i64, (cy - y) as i64);
            if dx.abs() > 1500 || dy.abs() > 1500 { continue; }
            let d = dist(dx, dy).max(150);
            let f = b.heat as i64 * 20 * 22_500 / (d * d);
            tot += f;
            if f > best { best = f; from = bearing(dx, dy); }
        }
        (tot.min(60_000) as i32, from)
    }

    // ------------------------------------------------------------------ the tick

    /// One tick (`TICK` seconds). `dos[i]`: what body `i`'s mind chose this tick (`None`: carry
    /// on). `reflex(i, danger)`: body `i`'s reflexes, read at every hazard sub-step (the danger
    /// channel); a reflex can replace what the body is doing.
    pub fn step(&mut self, dos: &mut [Option<Do>], reflex: &mut dyn FnMut(usize, &Danger) -> Option<Act>) {
        self.weather_step();
        self.moisture_step();
        if self.sw.fuelwet { self.wet_step(); }
        for x in self.at_shore.iter_mut() { *x = false; }
        let tk = self.t / TICK;
        if self.t % DAY_S < TICK { self.daily(); }
        if tk % 15 == 0 { self.hourly(); }
        // What minds chose.
        let mut said: Vec<Sound> = vec![];
        for (i, d) in dos.iter_mut().enumerate() {
            let Some(d) = d.take() else { continue };
            // (`kin2`: a carried child with nobody near to carry it stays where it is.)
            if self.sw.kin2 && self.carried(i) && (self.ext3.carer[i] == NOBODY || !self.bodies[self.ext3.carer[i] as usize].alive) { let b = &mut self.bodies[i]; if b.alive { b.act = Act::Stay; b.asleep = false; } continue; }
            if self.sw.births && self.carried(i) && self.ext3.carer[i] != NOBODY && self.bodies[self.ext3.carer[i] as usize].alive {
                // (A carried child goes where it is carried; it can still cry out.)
                let b = &self.bodies[i];
                if let (true, Some(sp)) = (b.alive, d.say) { said.push(Sound { x: b.x, y: b.y, db10: sp.loud as i32 * 10, voice: b.face, words: Some(sp.words), to: sp.to, by: i as u32 + 1 }); }
                continue;
            }
            // (WO23, `aggr`: a threat is a wordless shout at the rival.)
            if self.sw.aggr { if let Act::Threaten(h) = d.act { if let Some(Target::Body(j)) = self.resolve(h) { let (b, to) = (&self.bodies[i], self.bodies[j].face); if b.alive { said.push(Sound { x: b.x, y: b.y, db10: THREAT_DB10, voice: b.face, words: None, to, by: i as u32 + 1 }); } } } }
            let b = &mut self.bodies[i];
            if !b.alive { continue; }
            if let Some(sp) = d.say {
                said.push(Sound { x: b.x, y: b.y, db10: sp.loud as i32 * 10, voice: b.face, words: Some(sp.words), to: sp.to, by: i as u32 + 1 });
            }
            b.act = d.act;
            // (`stand`: lying, `GetUp` stands the body if it can; it then stays where it stood.)
            if self.sw.stand && matches!(d.act, Act::GetUp) {
                b.act = Act::Stay;
                let t = self.t;
                if let Some(l) = self.x_stand.get_mut(i).filter(|l| l.down) { if t >= l.weak_until { l.down = false; l.ups += 1; } else { l.refused += 1; } }
            }
            let b = &mut self.bodies[i];
            b.asleep = matches!(d.act, Act::Sleep) && !b.down();
            if b.asleep && b.slept_at == 0 { b.slept_at = self.t; }
            if !b.asleep { b.slept_at = 0; }
        }
        // (Note 09: the world rules that walk people: children kept close, carers fetching.)
        if self.sw.range { self.keep_close(); }
        if self.sw.range2 || self.sw.range3 { self.keep_close2(); }
        if self.sw.orphans { self.fetchers(); }
        // Hazard sub-steps: fire, movement, the danger channel and reflexes.
        let mut walked = vec![0i64; self.bodies.len()];
        // (`stall`: where each body began the tick, and what it means to walk.)
        let nb = self.bodies.len();
        if self.stall.len() < nb { self.stall.resize(nb, 0); self.stall_w.resize(nb, (0, 0, 0, 0, 0)); }
        self.walk_want.clear(); self.walk_want.resize(nb, 0); self.walk_left.clear(); self.walk_left.resize(nb, 0); self.walk_sum.clear(); self.walk_sum.resize(nb, 0);
        // (A walk on a bearing has as far to go as its time left takes, at its pace.)
        for (i, b) in self.bodies.iter().enumerate() { if let Act::Walk { secs, .. } = b.act { self.walk_left[i] = (secs as i64 * b.pace as i64 / 1000).max(1); } }
        let from: Vec<(i32, i32)> = self.bodies.iter().map(|b| (b.x, b.y)).collect();
        for s in 0..SUBS {
            if self.sw.fire { self.fire_sub(s); }
            for i in 0..self.bodies.len() {
                if !self.bodies[i].alive { continue; }
                let d = self.danger_at(i, s);
                let b = &mut self.bodies[i];
                let prev = b.danger;
                b.danger = Danger { growing: d.heat > prev.heat, ..d };
                b.peak = Danger { heat: b.peak.heat.max(d.heat), heat_ahead: b.peak.heat_ahead.max(d.heat_ahead), smoke: b.peak.smoke.max(d.smoke), from: if d.heat >= b.peak.heat { d.from } else { b.peak.from }, growing: b.peak.growing || b.danger.growing, chill: b.peak.chill.max(d.chill) };
                if d.any() { let dd = b.danger; if let Some(a) = reflex(i, &dd) { let b = &mut self.bodies[i]; b.act = a; b.asleep = false; b.slept_at = 0; } }
                walked[i] += self.move_sub(i, s);
                self.burn_sub(i);
            }
        }
        // (A measure, when on: the tick's walking and what it was for, before the acts are used.)
        if let Some(mut log) = self.walk_log.take() { self.log_walks(&mut log, &walked); self.walk_log = Some(log); }
        // Acts that use something, at the tick's end.
        // (WO23, `aggr`: which bodies touch a person this tick, for the striking posture below:
        // the outcomes `use_act` adds now, not ones still waiting from earlier ticks. The queue only
        // grows within a step: it is cleared only when a feed is built (`feed.rs`), never trimmed
        // from the front, so the length before `use_act` marks where this tick's entries begin.)
        let out0: Vec<usize> = if self.sw.aggr { self.bodies.iter().map(|b| b.outcomes.len()).collect() } else { Vec::new() };
        for i in 0..self.bodies.len() { if self.bodies[i].alive { self.use_act(i); } }
        // (`stall`, a body rule, once arrivals are known: a body that meant to walk this tick and got less than two of its
        // own sub-steps from where it began, `STALL_TICKS` ticks running, has a walk that fails, as
        // any failed walk does; the mind chooses again. A route that can't be walked (a lake in the
        // way, a map edge) never holds a body in place for ever.)
        for i in 0..nb {
            let w = self.walk_want[i];
            // (A walk ended this tick by an arrival or a failure isn't stalled.)
            if w == 0 || !self.bodies[i].alive || self.bodies[i].act == Act::Stay { self.stall[i] = 0; self.stall_w[i] = (0, 0, 0, 0, 0); continue; }
            // (The window: only a walk to a fixed goal, not after someone who moves.)
            // (A walk on a bearing that ran its time out is done: the window starts again.)
            // (The window follows one walk: the same place or thing, or a bearing within
            // `STALL_TURN`; a new goal starts it again.)
            let goal = match self.bodies[i].act {
                Act::Walk { bearing, secs } if secs > 0 => Some(1 << 63 | bearing as u64),
                Act::WalkTo(h) | Act::Eat(h) | Act::Drink(h) | Act::Wash(h) | Act::PickUp(h) | Act::LightFire(h) | Act::Tend(h) if matches!(self.resolve(h), Some(Target::Place(_) | Target::Flame(_))) => Some(h.raw() & (u64::MAX >> 1)),
                _ => None };
            let mut failed = false;
            if let Some(g) = goal {
                let b = &self.bodies[i];
                let sw = &mut self.stall_w[i];
                if sw.2 > 0 && !same_goal(sw.4, g) { *sw = (0, 0, 0, 0, 0); }
                if sw.2 == 0 { *sw = (from[i].0, from[i].1, 0, 0, g); }
                sw.2 += 1; sw.3 += self.walk_sum[i];
                if sw.2 >= STALL_WINDOW {
                    failed = 3 * dist((b.x - sw.0) as i64, (b.y - sw.1) as i64) < sw.3;
                    *sw = (0, 0, 0, 0, 0);
                }
            } else { self.stall_w[i] = (0, 0, 0, 0, 0); }
            // (Got two whole steps, or half of what it had left to go: not stalled this tick.)
            let b = &self.bodies[i];
            let got = dist((b.x - from[i].0) as i64, (b.y - from[i].1) as i64);
            if !failed && (got >= 2 * w || 2 * got >= self.walk_left[i]) { self.stall[i] = 0; continue; }
            if !failed { self.stall[i] += 1; }
            if failed || self.stall[i] >= STALL_TICKS {
                self.stall_w[i] = (0, 0, 0, 0, 0);
                self.stall[i] = 0; self.stalls += 1;
                if self.sw.lakes2 { self.ext4.walk[i] = Follow::default(); }
                if self.sw.lakes3 { self.x9.shore[i] = (0, 0); }
                self.walk_failed(i);
            }
        }
        let touched: Vec<bool> = (0..out0.len()).map(|i| self.bodies[i].outcomes.get(out0[i]..).unwrap_or(&[]).iter().any(|o| matches!(o, Outcome::Struck { h, .. } if matches!(self.resolve(*h), Some(Target::Body(_)))))).collect();
        // (`accid24`: the tick's accident exposure, by what each body is doing.)
        self.accid_tick();
        // (`unshield`: heat through held children's skin; `handover`: what each body spends.)
        if self.sw.unshield && self.sw.births { self.held_heat(); }
        if self.sw.handover { self.spent_now.clear(); self.spent_now.resize(self.bodies.len(), (0, 0)); }
        for i in 0..self.bodies.len() { if self.bodies[i].alive { self.body_tick(i, walked[i], touched.get(i).copied().unwrap_or(false)); } }
        if self.sw.births { self.care(); }
        if self.sw.range2 || self.sw.range3 { self.keep_fed(); }
        // (`lakes3`: walks refused this tick, and how many ticks running.)
        if self.sw.lakes3 {
            for i in 0..self.bodies.len() {
                if std::mem::take(&mut self.refused_now[i]) { self.x9.refused += 1; self.x9.run[i] = self.x9.run[i].saturating_add(1); self.x9.run_max = self.x9.run_max.max(self.x9.run[i] as u32); } else { self.x9.run[i] = 0; }
            }
        }
        self.hearths();
        self.game();
        if self.sw.predators { self.predators(&mut said); }
        self.smells();
        self.heard_now = std::mem::replace(&mut self.sounds, said);
        self.t += TICK;
    }

    /// The danger channel for a body at a sub-step: heat here and a stride ahead, smoke, chill.
    fn danger_at(&self, i: usize, sub: u64) -> Danger {
        let b = &self.bodies[i];
        let _ = sub;
        let (heat, from) = if self.burning.is_empty() { (0, 0) } else { self.fire_heat(b.x, b.y) };
        let ahead = match b.act {
            Act::Walk { bearing: br, .. } => { let (dx, dy) = fixed::along(br as i32, 300); if self.burning.is_empty() { 0 } else { self.fire_heat(b.x + dx as i32, b.y + dy as i32).0 } }
            _ => 0,
        };
        let tr = &self.terrain;
        let p = tr.patch_of(b.x, b.y);
        let blk = self.smell_block(p);
        let smoke = (self.smell[0][blk] as i32 - 150).max(0).min(1000);
        let chill = ((36_000 - b.core) / 10).clamp(0, 1000);
        Danger { heat: heat.min(60_000) as u16, heat_ahead: ahead.min(60_000) as u16, smoke: smoke as u16, from: from as u16, growing: false, chill: chill as u16 }
    }
    fn burn_sub(&mut self, i: usize) {
        // (`warm2`: a hearth's radiant heat counts against the body's limits too.)
        let f = self.bodies[i].danger.heat as i32 + if self.sw.warm2 { self.hearth_flux(self.bodies[i].x, self.bodies[i].y).min(60_000) as i32 } else { 0 };
        let b = &mut self.bodies[i];
        if f > 1_700 { b.pain = (b.pain + (f - 1_700) / 60).min(1000); }
        if f > 5_000 { b.burn += (f - 5_000) / 1_000; }
        if b.burn >= DEAD_BURN && b.alive { b.alive = false; b.died = Some(((self.t / DAY_S) as u32, Cause::Fire)); }
    }
    /// Move a body for one sub-step by its act; returns metres moved.
    fn move_sub(&mut self, i: usize, _s: u64) -> i64 {
        let b = &self.bodies[i];
        if b.asleep || b.down() || self.lying(i) {
            // (`refuse2`: any order while down is refused.)
            if self.sw.refuse2 && !b.asleep && b.down() && !matches!(b.act, Act::Stay | Act::Sleep | Act::Walk { secs: 0, .. }) { return self.refuse_order(i); }
            return 0;
        }
        // (`shore5`: a drink or wash at a lake's place, beside that lake: to the water here, and by
        // it, done.)
        let side = if self.sw.shore5 && self.sw.shore4 { self.lake_side(i) } else { None };
        // (`riverside`: likewise for a river's place, at the same river.)
        let side = if side.is_none() && self.sw.riverside && self.sw.shore4 { self.river_side(i) } else { side };
        if let Some((_, _, d)) = side { if Metres(d) <= SHORE5_M { self.at_shore[i] = true; return 0; } }
        let b = &self.bodies[i];
        let (bx, by) = (b.x, b.y);
        let (goal, run): (Option<(i32, i32)>, bool) = match b.act {
            Act::Walk { bearing: br, secs } => { if secs == 0 { (None, false) } else { let (dx, dy) = fixed::along(br as i32, 10_000); (Some((bx + dx as i32, by + dy as i32)), false) } }
            Act::WalkTo(h) | Act::Eat(h) | Act::Drink(h) | Act::Wash(h) | Act::PickUp(h) | Act::LightFire(h) | Act::Tend(h) | Act::Strike(h) | Act::Shove(h) | Act::Attack(h) => {
                // (WO23, `aggr`: a shove or blow at a person walks in to arm's reach, or weapon's.)
                let near = if matches!(b.act, Act::WalkTo(_)) { ARRIVE } else if self.sw.aggr && matches!(b.act, Act::Strike(_) | Act::Shove(_) | Act::Attack(_)) && matches!(self.resolve(h), Some(Target::Body(_))) { touch_reach(matches!(b.act, Act::Attack(_))) } else { REACH - Metres(5) };
                match self.resolve(h) { Some(t) if self.can_walk_to(i, h, t) => { let (tx, ty) = self.target_xy(t); if dist_m((tx - bx) as i64, (ty - by) as i64) <= near { (None, false) } else { (Some((tx, ty)), false) } } _ => (None, false) }
            }
            Act::Flee { from, run } => { let (dx, dy) = fixed::along(from as i32 + 2048, 10_000); (Some((bx + dx as i32, by + dy as i32)), run) }
            _ => (None, false),
        };
        // (`refuse2`: a walk at a thing that doesn't resolve, or can't be walked to, is refused.)
        if self.sw.refuse2 && side.is_none() && goal.is_none() && self.cannot_reach(i) { return self.refuse_order(i); }
        let Some((gx, gy)) = side.map(|(x, y, _)| (x, y)).or(goal) else { return 0 };
        let tr = self.terrain.clone();
        // (`pace2`: a child's pace by its size.)
        let pace0 = if self.sw.pace2 { child_pace(b.pace, self.age(i)) } else { b.pace };
        // (`range`: a carer waits for a child walked back to it.)
        let pace0 = match self.pace_cap.get(i) { Some(&c) if c > 0 => pace0.min(c), _ => pace0 };
        let pace = pace0 as i64 * if run { 25 } else { 10 } / 10;
        let carrying = b.carry > 0 || self.ext.water.get(i).is_some_and(|&w| w > 0) || self.ext2.meat.get(i).is_some_and(|&m| m > 0) || self.ext3.nuts.get(i).is_some_and(|&m| m > 0);
        let mut step = pace * SUB as i64 / 1000 * if carrying { 85 } else { 100 } / 100;
        let (dx, dy) = ((gx - bx) as i64, (gy - by) as i64);
        let d = dist(dx, dy).max(1);
        // (WO23, `aggr`: a shove or blow at a person stops at arm's or weapon's reach, as above.)
        let at_person = self.sw.aggr && matches!(b.act, Act::Strike(h) | Act::Shove(h) | Act::Attack(h) if matches!(self.resolve(h), Some(Target::Body(_))));
        let near = if side.is_some() { SHORE5_M } else { match b.act { Act::WalkTo(_) => ARRIVE, Act::Walk { .. } | Act::Flee { .. } => Metres(0), Act::Attack(_) if at_person => WEAPON_REACH, Act::Strike(_) | Act::Shove(_) if at_person => ARM_REACH, _ => REACH - Metres(5) } }.get();
        // Uphill is slower.
        let p0 = tr.patch_of(bx, by);
        let (ax, ay) = (bx as i64 + dx * step / d, by as i64 + dy * step / d);
        let p1 = tr.patch_of(ax as i32, ay as i32);
        let climb = (tr.height[p1] as i64 - tr.height[p0] as i64).max(0) * step / PATCH as i64;
        step = step * 1000 / (1000 + climb * 60);
        if tr.water[p1] == 1 { step /= 2; }
        // (`stall`: the body means to take a step, a whole one, with this much still to go.)
        if step > 0 && d > near { self.walk_want[i] = self.walk_want[i].max(step); self.walk_sum[i] += step.min(d - near); if self.walk_left[i] == 0 { self.walk_left[i] = d - near; } }
        let step = step.min((d - near).max(0));
        // (`shore5`: straight to the water beside me, if that step is clear.)
        if side.is_some() && step > 0 {
            let (sx, sy) = fixed::along(bearing(dx, dy), step);
            let (nx, ny) = ((bx as i64 + sx) as i32, (by as i64 + sy) as i32);
            if tr.water[tr.patch_of(nx, ny)] != 2 { return self.moved_to(i, bx, by, nx, ny); }
        }
        // Lakes can't be walked into: try the way straight on, then turning further and further
        // either side until one is clear.
        let b0 = bearing(dx, dy);
        let shore4 = self.sw.shore4;
        let mut to = None;
        let clear = |turn: i32| -> Option<(i32, i32)> {
            let (sx, sy) = fixed::along(b0 + turn, step);
            let (nx, ny) = ((bx as i64 + sx) as i32, (by as i64 + sy) as i32);
            // (`shore4`: a body already in an edge row or column may step within it, never out to the edge.)
            let (nx, ny) = if shore4 { (nx.clamp(PATCH.min(bx), ((tr.w - 1) * PATCH - 1).max(bx)), ny.clamp(PATCH.min(by), ((tr.h - 1) * PATCH - 1).max(by))) }
                else { (nx.clamp(PATCH, (tr.w - 1) * PATCH - 1), ny.clamp(PATCH, (tr.h - 1) * PATCH - 1)) };
            (tr.water[tr.patch_of(nx, ny)] != 2 || tr.water[p0] == 2).then_some((nx, ny))
        };
        // (`lakes3`: a walk with no way round its water follows the shore, as `lakes` did.)
        let mut shore = false;
        if self.sw.lakes2 {
            // (Note 07, `lakes2`.) Blocked by water: find a way round on the ground (a search over
            // the patches that aren't lake, `land_path`) and walk it patch by patch, then on to the
            // goal. `lakes` followed the shore only until the way ahead was clear, and in a bay that
            // walked back into the water: people paced to and fro for days, dying of thirst a
            // kilometre from water. No way round, or a way too long: the walk fails.
            let mut f = self.ext4.walk[i].clone();
            // (What the walk is for: the thing walked to, or a walk's bearing, whose goal moves on
            // with the body.)
            let key = match self.bodies[i].act { Act::WalkTo(h) | Act::Eat(h) | Act::Drink(h) | Act::Wash(h) | Act::PickUp(h) | Act::LightFire(h) | Act::Tend(h) | Act::Strike(h) => h.0, Act::Walk { bearing: br, .. } => 1 << 40 | if self.sw.floor4 { round_bearing(br) as u64 } else { br as u64 }, Act::Flee { from, .. } => 2 << 40 | from as u64, _ => 0 };
            let l3 = self.sw.lakes3;
            if l3 { if self.x9.shore[i].0 != key { self.x9.shore[i] = (0, 0); } shore = key != 0 && self.x9.shore[i].0 == key; }
            if !shore {
                if !f.path.is_empty() && (f.key != key || ((f.gx - gx).abs() > 60 || (f.gy - gy).abs() > 60) && key >> 40 == 0) { f = Follow::default(); }
                if f.path.is_empty() {
                    // (`shore4`: headed for the nearest place of the lake, within its patch, keep on to it.)
                    if self.sw.shore4 && f.subs == SHORE_MARK && f.key == key && (f.gx as usize) < self.places.len() && tr.patch_of(self.places[f.gx as usize].x, self.places[f.gx as usize].y) == p0 { return self.shore_here(i, f.gx as usize, step); }
                    if let Some(q) = clear(0) { self.ext4.walk[i] = f; return self.moved_to(i, bx, by, q.0, q.1); }
                    // (`lakes3`: over the whole map, to where a walk on a bearing means to go.)
                    let found = if l3 {
                        let (tx, ty) = match self.bodies[i].act { Act::Walk { bearing: br, secs } => { let (dx, dy) = fixed::along(br as i32, super::feed::metres(FeltSecs(secs as i64), pace0).get().clamp(PATCH as i64, 10_000)); (bx + dx as i32, by + dy as i32) } _ => (gx, gy) };
                        way_round(&tr, &self.land, p0, tr.patch_of(tx, ty))
                    } else { land_path(&tr, p0, tr.patch_of(gx, gy)) };
                    match found {
                        Some(path) if !path.is_empty() => { f = Follow { path, key, gx, gy, subs: 0 }; }
                        // (`shore3`: to a lake's place with no way round: the nearest place of the same
                        // lake on my piece of land, and there, stand by the water.)
                        _ if l3 && self.sw.shore3 && self.lake_near(i, p0).is_some() => {
                            let (q, path) = self.lake_near(i, p0).unwrap();
                            self.ext4.walk[i] = Follow::default();
                            if path.is_empty() { if self.sw.shore4 { self.ext4.walk[i] = Follow { path: vec![], key, gx: q as i32, gy: 0, subs: SHORE_MARK }; return self.shore_here(i, q, step); } let _ = q; return 0; }
                            f = Follow { path, key, gx, gy, subs: 0 };
                        }
                        _ if l3 => { self.ext4.walk[i] = Follow::default(); self.x9.shore[i] = (key, 0); shore = true; }
                        _ => { self.ext4.walk[i] = Follow::default(); return self.walk_failed(i); }
                    }
                }
            }
            if !shore {
                // The next patch on the way (passed once within 40 m of its centre).
                while let Some(&nxt) = f.path.first() {
                    let (cx, cy) = tr.centre(nxt as usize);
                    if dist((cx - bx) as i64, (cy - by) as i64) <= 40 { f.path.remove(0); } else { break; }
                }
                let Some(&nxt) = f.path.first() else { self.ext4.walk[i] = Follow::default(); return 0; };
                // (`lakes3`: a way to water ends on the bank, on the last dry patch beside it, never in
                // the lake. Here a walk on a bearing has come to the water and is done, and a walk,
                // drink or wash sent to the lake has reached its shore.)
                if l3 && f.path.len() == 1 && tr.water[nxt as usize] == 2 && tr.water[p0] != 2 {
                    self.ext4.walk[i] = Follow::default();
                    let b = &mut self.bodies[i];
                    if let Act::Walk { bearing: br, .. } = b.act { b.act = Act::Walk { bearing: br, secs: 0 }; return 0; }
                    if self.sw.shore4 { self.at_shore[i] = true; return 0; }
                    return self.walk_failed(i);
                }
                let (cx, cy) = tr.centre(nxt as usize);
                let (ex, ey) = ((cx - bx) as i64, (cy - by) as i64);
                let (sx, sy) = fixed::along(bearing(ex, ey), step.min(dist(ex, ey)));
                let (mut nx, mut ny) = ((bx as i64 + sx) as i32, (by as i64 + sy) as i32);
                f.subs += 1;
                let wet = tr.water[tr.patch_of(nx, ny)] == 2 && tr.water[p0] != 2;
                if l3 && wet {
                    // (`lakes3`: a way found is walked to its end: a step that would cut a lake's
                    // edge goes to the middle of the patch I'm on first, from where the way's next
                    // patch is a clear step.)
                    let (mx, my) = tr.centre(p0);
                    let (ex, ey) = ((mx - bx) as i64, (my - by) as i64);
                    let (sx, sy) = fixed::along(bearing(ex, ey), step.min(dist(ex, ey)));
                    (nx, ny) = ((bx as i64 + sx) as i32, (by as i64 + sy) as i32);
                } else if !l3 && (f.subs > LAKE_FOLLOW_MAX || wet) { self.ext4.walk[i] = Follow::default(); return self.walk_failed(i); }
                self.ext4.walk[i] = f;
                return self.moved_to(i, bx, by, nx, ny);
            }
            // (`lakes3`: no way round: the shore is followed for so long, then the walk is refused.)
            self.x9.shore[i].1 += 1;
            if self.x9.shore[i].1 > LAKE_FOLLOW_MAX { self.x9.shore[i] = (0, 0); return self.walk_failed(i); }
        }
        if self.sw.lakes || shore {
            // (World correction `lakes`.) Blocked by water: follow the shore on one side, turning
            // up to right round (the other side if that one is closed), keeping that side until
            // the way ahead is clear (a bug walk).
            let side = self.ext.detour[i];
            let side = if side != 0 { side } else if roll(self.seed, i as u64, self.t / HOUR, 0xde70, 2) == 0 { 1 } else { -1 };
            if let Some(q) = clear(0) { to = Some(q); self.ext.detour[i] = 0; }
            else {
                for sd in [side, -side] {
                    for k in 1..=8 { if let Some(q) = clear(sd as i32 * k * 256) { to = Some(q); break; } }
                    if to.is_some() { self.ext.detour[i] = sd; break; }
                }
            }
            let Some((nx, ny)) = to else {
                // Hemmed in: the walk fails.
                if self.sw.lakes3 { self.x9.shore[i] = (0, 0); return self.walk_failed(i); }
                let h = match self.bodies[i].act { Act::WalkTo(h) | Act::Eat(h) | Act::Drink(h) | Act::Wash(h) | Act::PickUp(h) | Act::LightFire(h) | Act::Tend(h) | Act::Strike(h) => Some(h), _ => None };
                let b = &mut self.bodies[i];
                if let Some(h) = h { b.outcomes.push(Outcome::Failed(h)); }
                b.act = Act::Stay;
                return 0;
            };
            return self.moved_to(i, bx, by, nx, ny);
        }
        for turn in [0, 256, -256, 512, -512, 768, -768, 1024, -1024] {
            if let Some(q) = clear(turn) { to = Some(q); break; }
        }
        let Some((nx, ny)) = to else { return 0 };
        self.moved_to(i, bx, by, nx, ny)
    }
    /// Note 09 (`shore3`): for a walk to a lake's place, the nearest place of the same lake on the
    /// walker's piece of land (`land_pieces`), with the way to it (empty: I'm at it). `None`: the
    /// walk isn't to a lake's place, or no place of that lake is on my land.
    fn lake_near(&self, i: usize, p0: usize) -> Option<(usize, Vec<u32>)> {
        let h = match self.bodies[i].act { Act::WalkTo(h) | Act::Drink(h) | Act::Wash(h) => h, _ => return None };
        let Some(Target::Place(q)) = self.resolve(h) else { return None };
        if !matches!(self.places[q].what, What::Lake(_)) || self.lakes_lab.is_empty() { return None; }
        let tr = &self.terrain;
        let lake_of = |p: usize| { let (x, y) = (p as i32 % tr.w, p as i32 / tr.w); [(0, -1), (1, 0), (0, 1), (-1, 0)].iter().find_map(|&(dx, dy)| { let (nx, ny) = (x + dx, y + dy); (nx >= 0 && ny >= 0 && nx < tr.w && ny < tr.h && tr.water[tr.idx(nx, ny)] == 2).then(|| self.lakes_lab[tr.idx(nx, ny)]) }) };
        let lake = lake_of(tr.patch_of(self.places[q].x, self.places[q].y))?;
        let me = self.land.get(p0).copied().unwrap_or(NO_LAND);
        if me == NO_LAND { return None; }
        let b = &self.bodies[i];
        let k = (0..self.made0).filter(|&k| matches!(self.places[k].what, What::Lake(_))).filter(|&k| { let pk = tr.patch_of(self.places[k].x, self.places[k].y); self.land[pk] == me && lake_of(pk) == Some(lake) })
            .min_by_key(|&k| (dist((self.places[k].x - b.x) as i64, (self.places[k].y - b.y) as i64), k))?;
        let pk = tr.patch_of(self.places[k].x, self.places[k].y);
        if pk == p0 { return Some((k, vec![])); }
        way_round(tr, &self.land, p0, pk).map(|p| (k, p))
    }
    /// Note 15 (`shore5`): for a drink or wash at a lake's place, with the body
    /// on a land patch beside a water patch of that same lake (side to side, as a lake's places
    /// are put): the nearest point of that water and how far it is (m). `None`: not such an act,
    /// or not beside that lake. Integers only.
    fn lake_side(&self, i: usize) -> Option<(i32, i32, i64)> {
        let b = &self.bodies[i];
        let h = match b.act { Act::Drink(h) | Act::Wash(h) => h, _ => return None };
        let Some(Target::Place(q)) = self.resolve(h) else { return None };
        if !matches!(self.places[q].what, What::Lake(_)) || self.lakes_lab.is_empty() { return None; }
        let tr = &self.terrain;
        let p0 = tr.patch_of(b.x, b.y);
        if tr.water[p0] == 2 { return None; }
        let lake_of = |p: usize| { let (x, y) = (p as i32 % tr.w, p as i32 / tr.w); [(0, -1), (1, 0), (0, 1), (-1, 0)].iter().find_map(|&(dx, dy)| { let (nx, ny) = (x + dx, y + dy); (nx >= 0 && ny >= 0 && nx < tr.w && ny < tr.h && tr.water[tr.idx(nx, ny)] == 2).then(|| self.lakes_lab[tr.idx(nx, ny)]) }) };
        let lake = lake_of(tr.patch_of(self.places[q].x, self.places[q].y))?;
        let (x0, y0) = (p0 as i32 % tr.w, p0 as i32 / tr.w);
        let mut best: Option<(i64, usize, i32, i32)> = None;
        for (dx, dy) in [(0, -1), (1, 0), (0, 1), (-1, 0)] {
            let (nx, ny) = (x0 + dx, y0 + dy);
            if nx < 0 || ny < 0 || nx >= tr.w || ny >= tr.h { continue; }
            let k = tr.idx(nx, ny);
            if tr.water[k] != 2 || self.lakes_lab[k] != lake { continue; }
            let (px, py) = (b.x.clamp(nx * PATCH, nx * PATCH + PATCH - 1), b.y.clamp(ny * PATCH, ny * PATCH + PATCH - 1));
            let d = dist((px - b.x) as i64, (py - b.y) as i64);
            if best.is_none_or(|x| (d, k) < (x.0, x.1)) { best = Some((d, k, px, py)); }
        }
        best.map(|(d, _, px, py)| (px, py, d))
    }
    /// `riverside`: for a drink or wash at a river's place, with the body on a river patch of the
    /// same watercourse (distance 0), or on land beside one (side to side, as `lake_side`): the
    /// nearest point of that water and how far it is (m). `None`: not such an act, or not by that
    /// river. Integers only.
    fn river_side(&self, i: usize) -> Option<(i32, i32, i64)> {
        let b = &self.bodies[i];
        let h = match b.act { Act::Drink(h) | Act::Wash(h) => h, _ => return None };
        let Some(Target::Place(q)) = self.resolve(h) else { return None };
        if !matches!(self.places[q].what, What::Reach(_)) { return None; }
        let tr = &self.terrain;
        let pq = tr.patch_of(self.places[q].x, self.places[q].y);
        let p0 = tr.patch_of(b.x, b.y);
        if tr.water[p0] == 1 { return same_course(tr, p0, pq).then_some((b.x, b.y, 0)); }
        if tr.water[p0] != 0 { return None; }
        let (x0, y0) = (p0 as i32 % tr.w, p0 as i32 / tr.w);
        let mut best: Option<(i64, usize, i32, i32)> = None;
        for (dx, dy) in [(0, -1), (1, 0), (0, 1), (-1, 0)] {
            let (nx, ny) = (x0 + dx, y0 + dy);
            if nx < 0 || ny < 0 || nx >= tr.w || ny >= tr.h { continue; }
            let k = tr.idx(nx, ny);
            if tr.water[k] != 1 || !same_course(tr, k, pq) { continue; }
            let (px, py) = (b.x.clamp(nx * PATCH, nx * PATCH + PATCH - 1), b.y.clamp(ny * PATCH, ny * PATCH + PATCH - 1));
            let d = dist((px - b.x) as i64, (py - b.y) as i64);
            if best.is_none_or(|x| (d, k) < (x.0, x.1)) { best = Some((d, k, px, py)); }
        }
        best.map(|(d, _, px, py)| (px, py, d))
    }
    /// Note 11 (`shore4`): standing in the patch of `q`, the nearest place on my land of the lake I
    /// was sent to: walk straight to it within the patch (dry land: the patch is on my piece of
    /// land); once within reach (`ARRIVE` for a walk, else drinking reach), the act is done there
    /// (`use_act`). A step of nothing while out of reach: the walk is refused.
    fn shore_here(&mut self, i: usize, q: usize, step: i64) -> i64 {
        let b = &self.bodies[i];
        let (bx, by) = (b.x, b.y);
        let (qx, qy) = (self.places[q].x, self.places[q].y);
        let near = if matches!(b.act, Act::WalkTo(_)) { ARRIVE } else { REACH - Metres(5) }.get();
        let d = dist((qx - bx) as i64, (qy - by) as i64);
        if d <= near { self.at_shore[i] = true; return 0; }
        let st = step.min(d - near);
        if st <= 0 { self.x11.shore_failed += 1; return self.walk_failed(i); }
        let (sx, sy) = fixed::along(bearing((qx - bx) as i64, (qy - by) as i64), st);
        let (nx, ny) = ((bx as i64 + sx) as i32, (by as i64 + sy) as i32);
        if self.terrain.water[self.terrain.patch_of(nx, ny)] == 2 { self.x11.shore_failed += 1; return self.walk_failed(i); }
        self.moved_to(i, bx, by, nx, ny)
    }
    /// `walk_log`: each body's walking this tick (read only; a measure).
    fn log_walks(&self, log: &mut Vec<WalkTick>, walked: &[i64]) {
        log.clear();
        log.extend(walked.iter().zip(&self.bodies).map(|(&m, b)| {
            if m <= 0 { return WalkTick::default(); }
            let (key, water) = match b.act {
                Act::Drink(h) => (h.0, true),
                Act::WalkTo(h) => (h.0, matches!(self.resolve(h), Some(Target::Place(k)) if self.places[k].what.water())),
                Act::Eat(h) | Act::Wash(h) | Act::PickUp(h) | Act::LightFire(h) | Act::Tend(h) | Act::Strike(h) => (h.0, false),
                Act::Walk { .. } => (0, false),
                Act::Flee { .. } => (1, false),
                _ => (2, false),
            };
            WalkTick { m, key, water }
        }));
    }
    /// `refuse2`: the body's order is refused: the mind is told (`Outcome::Refused`, the thing
    /// aimed at, or `Handle(0)`), and the body stays.
    fn refuse_order(&mut self, i: usize) -> i64 {
        let h = match self.bodies[i].act { Act::WalkTo(h) | Act::Eat(h) | Act::Drink(h) | Act::Wash(h) | Act::PickUp(h) | Act::LightFire(h) | Act::Tend(h) | Act::Strike(h) | Act::Shove(h) | Act::Attack(h) => h, _ => Handle(0) };
        if let Some(r) = self.refused_now.get_mut(i) { *r = true; }
        let b = &mut self.bodies[i];
        b.outcomes.push(Outcome::Refused(h));
        b.act = Act::Stay;
        0
    }
    /// `refuse2`: does the body's act aim at a thing it can't walk to (it doesn't resolve, or
    /// isn't a place and isn't in sight)? False for an act with no target.
    fn cannot_reach(&self, i: usize) -> bool {
        let h = match self.bodies[i].act { Act::WalkTo(h) | Act::Eat(h) | Act::Drink(h) | Act::Wash(h) | Act::PickUp(h) | Act::LightFire(h) | Act::Tend(h) | Act::Strike(h) | Act::Shove(h) | Act::Attack(h) => h, _ => return false };
        match self.resolve(h) { Some(t) => !self.can_walk_to(i, h, t), None => true }
    }
    /// A walk that can't go on: its outcome is a failure, and the body stays.
    fn walk_failed(&mut self, i: usize) -> i64 {
        let h = match self.bodies[i].act { Act::WalkTo(h) | Act::Eat(h) | Act::Drink(h) | Act::Wash(h) | Act::PickUp(h) | Act::LightFire(h) | Act::Tend(h) | Act::Strike(h) => Some(h), _ => None };
        // (`lakes3`: the walk is refused, and the mind is told, a walk on a bearing too; counted.)
        if self.sw.lakes3 {
            self.refused_now[i] = true;
            self.bodies[i].outcomes.push(Outcome::Refused(h.unwrap_or(Handle(0))));
            self.bodies[i].act = Act::Stay;
            return 0;
        }
        let b = &mut self.bodies[i];
        if let Some(h) = h { b.outcomes.push(Outcome::Failed(h)); }
        b.act = Act::Stay;
        0
    }
    fn moved_to(&mut self, i: usize, bx: i32, by: i32, nx: i32, ny: i32) -> i64 {
        let tr = &self.terrain;
        let soak2 = self.sw.soak2;
        let b = &mut self.bodies[i];
        b.moved.0 += (nx - bx) as i64; b.moved.1 += (ny - by) as i64;
        b.x = nx; b.y = ny;
        // (`soak2`: wading wets the legs, not the whole body.)
        if tr.water[tr.patch_of(nx, ny)] == 1 { b.wet = if soak2 { b.wet.max((b.wet + 40).min(WADE_WET)) } else { (b.wet + 40).min(1000) }; }
        if let Act::Walk { bearing: br, secs } = b.act { b.act = Act::Walk { bearing: br, secs: secs.saturating_sub(SUB as u32) }; }
        dist((nx - bx) as i64, (ny - by) as i64)
    }
    /// Walking to a thing: places always (they don't move, and a mind can remember them); a body
    /// or an animal only while it is in this body's view.
    fn can_walk_to(&self, i: usize, h: Handle, t: Target) -> bool {
        match t { Target::Place(_) => true,
            // (Note 09: a child kept close walks to its carer; a carer fetches its child, seen or not.)
            Target::Body(j) if ((self.sw.range || self.sw.range2 || self.sw.range3) && self.ext3.carer[i] == j as u32) || (self.sw.orphans && self.x9.fetch.get(j) == Some(&(i as u32))) => true,
            _ => self.bodies[i].seen.binary_search_by_key(&h, |s| s.0).is_ok() }
    }
    /// WO23: is body `j` within touching reach of body `i` (a weapon's if `armed`)? Whole metres, inclusive.
    pub fn in_touch(&self, i: usize, j: usize, armed: bool) -> bool { let (a, b) = (&self.bodies[i], &self.bodies[j]); super::vital::within(a.x, a.y, b.x, b.y, touch_reach(armed)) }
    /// Whether body `i` already stands where a walk to `t` ends: the world's one test for "here",
    /// read by the walk itself (a walk within it is done at once) and by the feed (`Feed::here`),
    /// so the mind is told what its body is already at.
    pub fn arrived(&self, i: usize, t: Target) -> bool {
        // (`warm2`: a walk to a hearth ends where the body is warm, or at 1 m.)
        if self.sw.warm2 { if let Target::Place(k) = t { if matches!(self.places[k].what, What::Hearth(_)) && self.places[k].lit {
            return self.within(i, t, Metres(1)) || (self.within(i, t, ARRIVE + Metres(2)) && self.bodies[i].skin_w >= 0);
        } } }
        self.within(i, t, ARRIVE + Metres(2))
    }
    fn within(&self, i: usize, t: Target, r: Metres) -> bool { let b = &self.bodies[i]; let (x, y) = self.target_xy(t); dist_m((x - b.x) as i64, (y - b.y) as i64) <= r }
    /// Acts that take or give something, if the body is within reach.
    fn use_act(&mut self, i: usize) {
        let b = &self.bodies[i];
        if b.asleep || b.down() { return; }
        // (`stand`: lying, only what is in reach: eating and drinking.)
        if self.lying(i) && !matches!(b.act, Act::Eat(_) | Act::Drink(_)) { return; }
        let act = b.act;
        let (h, kind) = match act {
            Act::Eat(h) => (h, 0), Act::Drink(h) => (h, 1), Act::Wash(h) => (h, 2), Act::PickUp(h) => (h, 3), Act::LightFire(h) => (h, 4), Act::Tend(h) => (h, 5), Act::Strike(h) => (h, 6),
            // (WO23, `aggr`: a shove at a person.)
            Act::Shove(h) if self.sw.aggr => (h, 7),
            Act::Attack(h) if self.sw.aggr => (h, 8),
            Act::WalkTo(h) => {
                // (`shore4`: by the nearest place of the lake I was sent to, the walk arrives.)
                let shore = self.sw.shore4 && std::mem::take(&mut self.at_shore[i]);
                if shore { self.x11.shore += 1; }
                if let Some(t) = self.resolve(h) { if shore || self.arrived(i, t) { self.bodies[i].outcomes.push(Outcome::Arrived(h)); self.bodies[i].act = Act::Stay; } } return; }
            Act::PutDown => {
                // (`winter`) Nuts carried go into a larder within reach (as dried food), else are dropped.
                if let Some(&nt) = self.ext3.nuts.get(i) { if nt > 0 {
                    let (bx, by) = (self.bodies[i].x, self.bodies[i].y);
                    let ld = (self.made0..self.places.len()).find(|&k| matches!(self.places[k].what, What::Larder(_)) && dist_m((self.places[k].x - bx) as i64, (self.places[k].y - by) as i64) <= REACH);
                    if let Some(k) = ld {
                        self.places[k].amount += nt; self.ext3.nuts_put += nt as i64;
                        if let What::Larder(v) = self.places[k].what { self.ext3.dried[v as usize] += nt as i64; }
                        self.bodies[i].outcomes.push(Outcome::Fed { h: Handle(self.places[k].key), g: nt });
                    } else { self.ext3.nuts_dropped += nt as i64; }
                    self.ext3.nuts[i] = 0;
                    self.bodies[i].act = Act::Stay;
                    return;
                } }
                // (`hunters`) Meat carried goes into a larder within reach, else is dropped.
                if let Some(&mt) = self.ext2.meat.get(i) { if mt > 0 {
                    let (bx, by) = (self.bodies[i].x, self.bodies[i].y);
                    let ld = (self.made0..self.places.len()).find(|&k| matches!(self.places[k].what, What::Larder(_)) && dist_m((self.places[k].x - bx) as i64, (self.places[k].y - by) as i64) <= REACH);
                    if let Some(k) = ld {
                        self.places[k].amount += mt; self.ext2.meat_put += mt as i64; self.bodies[i].outcomes.push(Outcome::Fed { h: Handle(self.places[k].key), g: mt });
                        // (`winter`: meat put in in autumn is dried or smoked.)
                        if self.sw.winter && dried_season(self.doy()) { if let What::Larder(v) = self.places[k].what { self.ext3.dried[v as usize] += mt as i64; } }
                    } else { self.ext2.meat_dropped += mt as i64; }
                    self.ext2.meat[i] = 0;
                    self.bodies[i].act = Act::Stay;
                    return;
                } }
                // Water carried is poured into a store within reach, else spilt.
                if let Some(&w) = self.ext.water.get(i) { if w > 0 {
                    let (bx, by) = (self.bodies[i].x, self.bodies[i].y);
                    let st = (self.made0..self.places.len()).find(|&k| matches!(self.places[k].what, What::Store(_)) && dist_m((self.places[k].x - bx) as i64, (self.places[k].y - by) as i64) <= REACH);
                    let room = st.map_or(0, |k| (self.places[k].cap - self.places[k].amount).max(0));
                    let into = w.min(room);
                    if let Some(k) = st { self.places[k].amount += into; self.bodies[i].outcomes.push(Outcome::Fed { h: Handle(self.places[k].key), g: into }); }
                    self.ext.poured += into as i64; self.ext.spilt += (w - into) as i64; self.ext.water[i] = 0;
                    self.bodies[i].act = Act::Stay;
                    return;
                } }
                let b = &mut self.bodies[i]; b.carry = 0; b.act = Act::Stay; return;
            }
            _ => return,
        };
        let Some(t) = self.resolve(h) else { self.bodies[i].outcomes.push(Outcome::Failed(h)); self.bodies[i].act = Act::Stay; return };
        // (WO23, `aggr`: a shove or a blow at a person needs arm's reach; a weapon a little more.)
        let at_person = self.sw.aggr && matches!(self.resolve(h), Some(Target::Body(_)));
        let reach = if at_person { touch_reach(kind == 8) } else if kind == 6 || kind == 8 { Metres(40) } else { REACH };
        // (`shore4`: by the nearest place of the lake I was sent to, I drink or wash from the lake there.)
        let shore = self.sw.shore4 && matches!(kind, 1 | 2) && std::mem::take(&mut self.at_shore[i]);
        if !shore && !self.within(i, t, reach) { return; }
        if shore { self.x11.shore += 1; }
        let day = self.day();
        let fail = |w: &mut World| { w.bodies[i].outcomes.push(Outcome::Failed(h)); w.bodies[i].act = Act::Stay; };
        match (kind, t) {
            (0, Target::Place(p)) if self.places[p].what.food() && self.places[p].on && self.places[p].amount > self.kept_for(p, i) => {
                let kept = self.kept_for(p, i);
                let pl = &mut self.places[p];
                let kj = match pl.what { What::Plant(s) => { pl.amount -= 1; if self.sw.food2 { BITE_KJ2[s as usize] } else { BITE_KJ[s as usize] } } What::Carcass => { let k = pl.amount.min(1_500); pl.amount -= k; if pl.amount <= 0 { pl.on = false; } k }
                    What::Larder(v) => { let k = (pl.amount - kept).min(if self.sw.larder2 { LARDER_BITE2 } else { 1_500 }); pl.amount -= k; self.ext.larder_eaten += k as i64;
                        // (`winter`: fresh food is eaten first; the dried is what is left over it.)
                        if let Some(d) = self.ext3.dried.get_mut(v as usize) { *d = (*d).min(pl.amount as i64); }
                        k } _ => 0 };
                let b = &mut self.bodies[i];
                b.fed += kj as i64 * 1000; b.eaten += kj as i64 * 1000;
                if b.fed > FED_CAP { b.fat += b.fed - FED_CAP; b.fed = FED_CAP; }
                b.dirt = (b.dirt + 5).min(1000);
                b.outcomes.push(Outcome::Ate { h, kj });
                // (`ill24`: what was eaten may carry illness.)
                self.ill_eat(i, p);
            }
            (1, Target::Place(p)) if matches!(self.places[p].what, What::Store(_)) && self.places[p].amount > 0 => {
                // From the store at the hut: water carried there.
                let b = &mut self.bodies[i];
                let ml = b.dry.clamp(0, 2_500).min(self.places[p].amount);
                b.dry -= ml; b.drunk += ml as i64;
                b.outcomes.push(Outcome::Drank { h, ml });
                self.places[p].amount -= ml; self.ext.store_drunk += ml as i64;
                // (`ill24`: so may what was drunk.)
                self.ill_drink(i, p);
            }
            (1, Target::Place(p)) if self.places[p].what.water() && self.places[p].amount > 0 => {
                let b = &mut self.bodies[i];
                let ml = b.dry.clamp(0, 2_500);
                b.dry -= ml; b.drunk += ml as i64;
                b.outcomes.push(Outcome::Drank { h, ml });
                let pl = &mut self.places[p];
                if !pl.what.lasting() { pl.amount = (pl.amount - ml / 400).max(0); }
                self.ill_drink(i, p);
            }
            (2, Target::Place(p)) if self.places[p].what.water() && !matches!(self.places[p].what, What::Store(_)) && self.places[p].amount > 0 => {
                let b = &mut self.bodies[i];
                b.dirt = (b.dirt - 200).max(0); b.wet = (b.wet + 300).min(1000);
                b.outcomes.push(Outcome::Washed(h)); b.act = Act::Stay;
            }
            (3, Target::Place(p)) if self.places[p].what.water() && !matches!(self.places[p].what, What::Store(_)) && self.places[p].amount > 0 && self.ext.skin.get(i) == Some(&true) && self.ext.water[i] == 0 => {
                // Filling a water skin.
                let ml = SKIN_ML;
                let pl = &mut self.places[p];
                if !pl.what.lasting() { pl.amount = (pl.amount - ml / 400).max(0); }
                self.ext.water[i] = ml; self.ext.filled += ml as i64;
                let b = &mut self.bodies[i];
                b.outcomes.push(Outcome::Got { h, g: ml }); b.act = Act::Stay;
            }
            (3, Target::Place(p)) if self.places[p].what == What::Carcass && self.places[p].on && self.places[p].amount > 0 && self.ext2.meat.get(i) == Some(&0) => {
                // (`hunters`) Taking meat from a carcass to carry home.
                let pl = &mut self.places[p];
                let kj = pl.amount.min(MEAT_LOAD);
                pl.amount -= kj; if pl.amount <= 0 { pl.on = false; }
                self.ext2.meat[i] = kj; self.ext2.meat_taken += kj as i64;
                let b = &mut self.bodies[i];
                b.outcomes.push(Outcome::Got { h, g: kj }); b.act = Act::Stay;
            }
            (3, Target::Place(p)) if self.sw.winter && self.places[p].what == What::Plant(2) && self.places[p].amount > 0 && self.ext3.nuts[i] < self.nut_load() && day >= self.places[p].burnt => {
                // (`winter`) Gathering nuts to store: a mouthful's worth a tick, at nuts' gathered
                // rate, until the load is full or the tree is bare.
                let kj = if self.sw.food2 { BITE_KJ2[2] } else { BITE_KJ[2] };
                self.places[p].amount -= 1;
                self.ext3.nuts[i] += kj; self.ext3.nuts_taken += kj as i64;
                if self.ext3.nuts[i] >= self.nut_load() || self.places[p].amount <= 0 { let g = self.ext3.nuts[i]; let b = &mut self.bodies[i]; b.outcomes.push(Outcome::Got { h, g }); b.act = Act::Stay; }
            }
            (3, Target::Place(p)) if self.places[p].what.wood() && self.places[p].amount > 0 && self.bodies[i].carry < 10_000 => {
                let g = self.places[p].amount.min(5_000).min(10_000 - self.bodies[i].carry);
                if self.sw.fuelwet { let (m, c) = (self.wet_of(p), self.bodies[i].carry); let cm = self.carry_wet(i); self.x_wet.carry[i] = mix(c, cm, g, m); }
                self.places[p].amount -= g;
                let b = &mut self.bodies[i];
                b.carry += g; b.got_g += g as i64;
                b.outcomes.push(Outcome::Got { h, g }); b.act = Act::Stay;
            }
            (5, Target::Place(p)) | (4, Target::Place(p)) if matches!(self.places[p].what, What::Hearth(_)) => {
                let g = self.bodies[i].carry;
                if g > 0 && self.sw.fuelwet { let (a, sk, co) = (self.places[p].amount, self.skin_of(p), self.wet_of(p)); let cm = self.carry_wet(i); self.wet_ready(); (self.x_wet.skin[p], self.x_wet.place[p]) = pile_add(a, sk, co, g, cm); }
                if g > 0 { self.places[p].amount += g; let b = &mut self.bodies[i]; b.carry = 0; b.fed_g += g as i64; b.outcomes.push(Outcome::Fed { h, g }); }
                if kind == 4 && !self.places[p].lit {
                    // Striking a spark or blowing on embers: whether it catches is the world's.
                    let pl = &self.places[p];
                    let rain = if self.sw.snow { self.wetting_at(pl.patch as usize) } else { self.rain_at(pl.patch as usize) };
                    let wind = self.wind_at(pl.patch as usize, 0);
                    // (`hearth2`: the hut shelters its hearth from the wind.)
                    let wind = if self.sw.hearth2 && !self.sw.fuelwet { wind / 4 } else { wind };
                    let embers = self.t.saturating_sub(pl.out_at) < HOUR;
                    let odds = if self.sw.fuelwet {
                        // (`fuelwet`: the tinder's wetness, and none at all once fuel or tinder is
                        // past the moisture at which dead fuel stops burning, `WET_OUT`; embers
                        // need no tinder, only fuel that will burn.)
                        light_odds(pl.amount, self.fuel_wet(p), self.tinder_of(p), embers, self.bodies[i].wet, wind)
                    } else {
                        let tinder = (rain * 6 / 10 + self.bodies[i].wet / 4 + wind * 3).clamp(0, 900);
                        if pl.amount < 300 { 0 } else if embers { 950 - tinder / 3 } else { 800 - tinder }
                    };
                    let ok = (roll(self.seed, self.t, i as u64, 0x11f, 1000) as i32) < odds;
                    if ok { self.places[p].lit = true; self.stats.lit_ok += 1; } else { self.stats.lit_failed += 1; }
                    self.bodies[i].outcomes.push(Outcome::Lit { h, caught: ok });
                }
                self.bodies[i].act = Act::Stay;
            }
            (6, Target::Herd(k)) => {
                let others = (0..self.bodies.len()).filter(|&j| j != i && self.bodies[j].alive && !self.bodies[j].asleep && dist((self.bodies[j].x - self.herds[k].x) as i64, (self.bodies[j].y - self.herds[k].y) as i64) <= 150).count() as i32;
                // (`hunt2`: alone, a strike seldom lands; company helps more; a miss scatters the
                // herd, which bolts afresh.)
                let odds = if self.sw.hunt2 { STRIKE_ALONE + STRIKE_COMPANY * others.min(3) } else { 250 + 150 * others.min(3) };
                let hit = self.herds[k].n > 0 && (roll(self.seed, self.t, i as u64, 0x4e8, 1000) as i32) < odds;
                if self.sw.hunt2 && !hit { self.ext2.herd_tired[k] = 0; }
                if hit {
                    self.herds[k].n -= 1; self.stats.hunts_hit += 1;
                    let (x, y) = (self.herds[k].x, self.herds[k].y);
                    self.add_carcass(x, y, day);
                }
                self.herds[k].ran = true;
                self.bodies[i].outcomes.push(Outcome::Struck { h, hit });
            }
            (6, Target::Pack(k)) => { self.packs[k].calm_until = self.t + 4 * HOUR; self.bodies[i].outcomes.push(Outcome::Struck { h, hit: true }); }
            // (WO23, `aggr`: a blow or shove is one act, not one a tick: the mind chooses each.)
            (8, Target::Body(j)) => { let hit = self.bodies[j].alive && self.blow(i, j, true); self.bodies[i].outcomes.push(Outcome::Struck { h, hit }); self.bodies[i].act = Act::Stay; }
            (6, Target::Body(j)) if self.sw.aggr => { let hit = self.bodies[j].alive && self.blow(i, j, false); self.bodies[i].outcomes.push(Outcome::Struck { h, hit }); self.bodies[i].act = Act::Stay; }
            (7, Target::Body(j)) if !self.bodies[j].alive => fail(self),
            (7, Target::Body(j)) => { self.bodies[i].act = Act::Stay; let b = &mut self.bodies[j]; b.pain = (b.pain + SHOVE_PAIN).min(1000); b.asleep = false; b.slept_at = 0; self.x_aggr.shoves += 1; let by = self.handle_of_body(i); self.bodies[j].outcomes.push(Outcome::Hit { by, blow: false }); self.bodies[i].outcomes.push(Outcome::Struck { h, hit: true }); }
            (6, Target::Body(j)) => { self.bodies[j].pain = (self.bodies[j].pain + 150).min(1000); self.bodies[i].outcomes.push(Outcome::Struck { h, hit: true }); }
            _ => fail(self),
        }
        let _ = day;
    }
    /// WO23 (`aggr`): fighting strength (size, sex, condition), per mille of a fit grown man's.
    fn strength(&self, i: usize) -> i64 {
        let b = &self.bodies[i];
        let sex = if self.ext3.female.get(i).copied().unwrap_or(false) { FEMALE_STRENGTH } else { 1000 };
        let cond = (1000 - b.pain as i64 / 2 - b.wounds as i64 * 200).clamp(150, 1000);
        // (Graded wounds: the weakness they and the blood lost leave. The floor of 150, the same
        // as `cond`'s, is [U]: even the badly hurt can still strike a little.)
        let weak = self.x_aggr.wd.get(i).map_or(0, |w| w.weakness(self.mass_g(i), fv_wounds::HUMAN) as i64);
        self.size(i) * sex / 1000 * cond / 1000 * (1000 - weak).max(150) / 1000
    }
    /// Count a wound (or, `bled`, a bleed-out by its worst wound) in `x_tally`.
    fn tally(&mut self, c: fv_wounds::Cause, d: fv_wounds::Depth, s: fv_wounds::Site, bled: bool) {
        // (Only the wound cells: the course cells come with `bad*`, so a run without it saves as before.)
        if self.x_tally.len() < 2 * TALLY_WOUNDS { self.x_tally.resize(2 * TALLY_WOUNDS, 0); }
        self.x_tally[tally_at(c, d, s, bled)] += 1;
    }
    /// Count a course gone bad (or, `died`, a death of one) in `x_tally`'s last cells.
    fn tally_course(&mut self, c: fv_wounds::Course, died: bool) {
        if self.x_tally.len() < TALLY_ALL { self.x_tally.resize(TALLY_ALL, 0); }
        self.x_tally[2 * TALLY_WOUNDS + died as usize * TALLY_COURSES + c as usize] += 1;
    }
    /// A body's mass for its wounds (g): a grown adult's 60 kg by its size [U: a stand-in for a
    /// forager adult; fv-body's own masses take over when it is joined].
    fn mass_g(&self, i: usize) -> u32 { (60_000 * self.size(i) / 1000).max(3_000) as u32 }
    /// Wound state for every slot.
    pub fn grow_wd(&mut self) {
        let n = self.bodies.len();
        if self.x_aggr.wd.len() < n { self.x_aggr.wd.resize(n, Default::default()); self.x_aggr.downed.resize(n, false); self.x_aggr.held.resize(n, 0); self.x_aggr.last_wound.resize(n, u32::MAX); }
    }
    /// While a body's wounds keep it down, its `wounds` count stays at `DOWN` or above: a night's
    /// sleep or `heal2` takes a wound off the count, and this puts it back (counting what it added),
    /// so a body bleeding out doesn't get up after one sleep.
    fn hold_down(&mut self, i: usize) {
        if !self.x_aggr.downed.get(i).copied().unwrap_or(false) { return; }
        let b = &mut self.bodies[i];
        if b.alive && b.wounds < DOWN { self.x_aggr.held[i] = self.x_aggr.held[i].saturating_add(DOWN - b.wounds); b.wounds = DOWN; }
    }
    /// WO23 (lead, 24 Dec): a body's wounds bleed, clot and heal over the tick; blood loss puts it
    /// down (until it's made good) or kills it, by violence.
    fn wounds_tick(&mut self, i: usize) {
        if self.x_aggr.wd.get(i).is_none_or(|w| w.list.is_empty() && w.lost_ul == 0) && !self.x_aggr.downed.get(i).copied().unwrap_or(false) { return; }
        let m = self.mass_g(i);
        let s = self.x_aggr.wd[i].step(m, fv_wounds::HUMAN, TICK as u32, 1000);
        let day = (self.t / DAY_S) as u32;
        if let (Some(course), false) = (s.dead_bad, s.dead) {
            // (Dead of a fight wound gone bad: a violent death, counted apart from the killed.)
            self.tally_course(course, true);
            self.x_aggr.downed[i] = false; self.x_aggr.held[i] = 0;
            let b = &mut self.bodies[i];
            b.alive = false; b.died = Some((day, Cause::Violence)); b.posture = super::sense::Posture::Lying;
            // (Counted in the tally only: `d24.ill` is saved only with `ill24`, so writing to it here
            // made a checkpoint after such a death fail to load; the report adds the two.)
            // (Bit 8 on the blow that made the wound that killed: the last wounding blow on this
            // body on the wound's day.)
            let uid = if self.sw.births { self.ext3.uid[i] as u32 } else { i as u32 };
            if let Some(since) = self.x_aggr.wd[i].list.iter().find(|w| w.fatal && w.life_s >= w.end_s).map(|w| w.since) {
                if let Some(e) = self.x_aggr.log.iter_mut().rev().find(|e| e.2 == uid && e.0 == since && e.5 & 2 != 0) { e.5 |= 8; }
            }
            self.x_aggr.wd[i] = Default::default();
            return;
        }
        if s.dead {
            // (The tally names the worst wound: a cut vessel first, then the deepest, then the
            // fastest start.)
            if let Some(w) = self.x_aggr.wd[i].list.iter().max_by_key(|w| (w.vessel, w.depth, w.b0)).copied() { self.tally(w.cause, w.depth, w.site, true); }
            self.x_aggr.downed[i] = false; self.x_aggr.held[i] = 0;
            let b = &mut self.bodies[i];
            b.alive = false; b.died = Some((day, Cause::Violence)); b.posture = super::sense::Posture::Lying;
            self.x_aggr.kills += 1;
            if let Some(e) = self.x_aggr.log.get_mut(self.x_aggr.last_wound[i] as usize) { e.5 |= 4; }
            self.x_aggr.wd[i] = Default::default();
            return;
        }
        if s.down { self.x_aggr.downed[i] = true; self.hold_down(i); }
        else if self.x_aggr.downed[i] {
            // Back up: take off only what holding it down added.
            let b = &mut self.bodies[i];
            b.wounds = b.wounds.saturating_sub(self.x_aggr.held[i]);
            self.x_aggr.held[i] = 0;
            self.x_aggr.downed[i] = false;
        }
    }
    /// WO23 (`aggr`): a blow from `i` at `j`. It lands by their strengths (an even match half the
    /// time, 0.15–0.85), hurts, and leaves a graded wound (`fv-wounds`), which may later put the
    /// body down or kill it by bleeding (`wounds_tick`). Returns whether it landed.
    fn blow(&mut self, i: usize, j: usize, armed: bool) -> bool {
        let (si, sj) = (self.strength(i).max(1), self.strength(j).max(1));
        let odds = (150 + 700 * si / (si + sj)) as i32;
        let hit = (roll(self.seed, self.t, i as u64, 0xa661, 1000) as i32) < odds;
        if !hit { return false; }
        let mut wound = (roll(self.seed, self.t, (i as u64) << 32 | j as u64, 0xa662, 1000) as i64) < if armed { ARMED_WOUND as i64 } else { BLOW_WOUND as i64 * si / 1000 };
        let day = (self.t / DAY_S) as u32;
        // (Lead, 24 Dec: a graded wound, not a count. Every landed blow leaves at least a bruise;
        // one that breaks the skin is a cut, and an armed one may go deep. A club is blunt, a
        // spear a blade; where it lands is drawn from Bill's 1862 series (`wound_site`).)
        let r = |k: u64| roll(self.seed, self.t, (i as u64) << 32 | j as u64, 0xa663 + k, 1000) as u32;
        let cause = if armed && r(0) < 500 { fv_wounds::Cause::Blade } else { fv_wounds::Cause::Blunt };
        let mut depth = if !wound { fv_wounds::Depth::Bruise } else if armed && r(1) < ARMED_DEEP { fv_wounds::Depth::Deep } else { fv_wounds::Depth::Cut };
        let site = wound_site(r(2));
        if armed && self.sw.depth_f != 0 {
            // (R21, the lead's ruling: depth from energy, in place of ARMED_WOUND and ARMED_DEEP.
            // A two-handed spear thrust carries 10–40 J (R21 §2.3, from Milks et al.'s thrusts:
            // a constructed range); a 1 kg club at 10–14 m/s 50–98 J (§2.2, constructed); both by
            // the striker's strength. The angle off straight-in is even over 0–90° [a guess].)
            let e = if cause == fv_wounds::Cause::Blade { 10_000 + 30 * r(4) } else { 50_000 + 48 * r(4) } as i64 * si.min(1000) / 1000;
            let sq = fv_wounds::depth::squareness(r(5));
            depth = if cause == fv_wounds::Cause::Blade { fv_wounds::depth::thrust(site, e as u32, sq, self.sw.depth_f) } else { fv_wounds::depth::club(site, e as u32, sq, r(6)) };
            wound = depth != fv_wounds::Depth::Bruise;
        }
        let coin = r(3);
        self.grow_wd();
        let m = self.mass_g(j);
        let k = self.x_aggr.wd[j].next_slot();
        self.x_aggr.wd[j].add(cause, site, depth, day, coin, m);
        self.tally(cause, depth, site, false);
        if self.sw.bad != 0 {
            // (Whether, how and when it goes bad: decided now, from the seeded hash.)
            let c = |k: u64| roll(self.seed, self.t, (i as u64) << 32 | j as u64, 0xa670 + k, 1_000_000) as u32;
            let coins = [c(0), c(1), c(2), c(3)];
            let bad = fv_wounds::Bad { kinds: self.sw.bad, high: self.sw.badhi };
            let course = self.x_aggr.wd[j].draw_course(k, bad, coins);
            if course != fv_wounds::Course::None { self.tally_course(course, false); }
        }
        self.x_aggr.last_wound[j] = self.x_aggr.log.len() as u32;
        let b = &mut self.bodies[j];
        b.pain = (b.pain + if armed { ARMED_PAIN } else { BLOW_PAIN }).min(1000); b.asleep = false; b.slept_at = 0;
        // (Decision 24.1, `ill24`: a fight's wound may go bad, counted by its source. WO21 owns
        // the risk; a bruise doesn't break the skin.)
        // (With `bad*` on, the wound's own course replaces this flat route: R21, the lead's ruling.)
        if wound && self.sw.bad == 0 { self.ill_wound(j, super::vital::WS_VIOLENCE); }
        let by = self.handle_of_body(i); self.bodies[j].outcomes.push(Outcome::Hit { by, blow: true });
        self.x_aggr.blows += 1; if armed { self.x_aggr.armed += 1; } if wound { self.x_aggr.wounds += 1; }
        let uid = |w: &World, k: usize| if w.sw.births { w.ext3.uid[k] as u32 } else { k as u32 };
        let e = (day, uid(self, i), uid(self, j), self.bodies[i].village, self.bodies[j].village, armed as u8 | (wound as u8) << 1);
        self.x_aggr.log.push(e);
        true
    }
    fn add_carcass(&mut self, x: i32, y: i32, day: u32) {
        let n = self.places.len();
        let key = hash(self.seed, n as u64, self.t, 0xca2c);
        let patch = self.terrain.patch_of(x, y) as u32;
        let meat = if self.sw.food2 { CARCASS_KJ2 } else { 60_000 };
        self.places.push(Place { key, what: What::Carcass, x, y, patch, amount: meat, cap: meat, on: true, lit: false, out_at: 0, since: day, thr: 0, burnt: 0 });
        self.stats.kills_game += 1;
        let k = self.index.binary_search_by_key(&key, |x| x.0).unwrap_or_else(|e| e);
        self.index.insert(k, (key, Target::Place(n)));
    }

    /// A body's tick: energy and heat, water, wetness, dirt, pain, death.
    /// `unshield`: the heat (W) a carried child held by its carer gets through the part of its skin
    /// against hers (`HOLD`), which she loses: that part of its skin faces her skin (taken as her
    /// core less 4 °C) in place of the air, so the child gains its conductance there times the
    /// difference (its conductance as `body_tick` reckons it). A child's heat terms in `body_tick`
    /// are an adult's (its burn is scaled by its size, its heat flows are not), so in an adult's
    /// watts what she loses is that gain scaled by the child's size, as its burn is. A child
    /// waiting to be fetched (`orphans`) isn't held.
    fn held_heat(&mut self) {
        let n = self.bodies.len();
        self.held_w.clear(); self.held_w.resize(n, 0);
        for i in 0..n {
            if !self.bodies[i].alive || !self.carried(i) { continue; }
            let c = self.ext3.carer[i];
            if c == NOBODY || c as usize >= n || !self.bodies[c as usize].alive { continue; }
            if self.sw.orphans && self.x9.fetch[i] != NOBODY { continue; }
            let c = c as usize;
            let b = &self.bodies[i];
            let p = self.terrain.patch_of(b.x, b.y);
            let sheltered = self.huts.iter().any(|&(h, _)| { let q = &self.places[h]; dist_m((q.x - b.x) as i64, (q.y - b.y) as i64) <= SHELTER_M });
            let (air, wind) = if sheltered { (self.temp_dc(p) + if self.sw.warm2 { self.sw.warm_hut } else { 40 }, 0) } else { (self.temp_dc(p), self.wind_on_body(c, p)) };
            let mut k = 3_500i64 * (1000 + wind as i64 * 8) / 1000 * (1000 + b.wet as i64 / 2) / 1000;
            if b.asleep { k = k * 8 / 10; }
            let skin = (self.bodies[c].core / 100 - 40) as i64;
            let w = if skin > air as i64 { k * HOLD / 1000 * (skin - air as i64) / 10_000 } else { 0 };
            self.held_w[i] += w; self.held_w[c] -= w * self.size(i) / 1000;
        }
    }
    fn body_tick(&mut self, i: usize, walked: i64, touched: bool) {
        // (WO23: graded wounds bleed and heal; blood loss may put the body down or kill it.)
        if self.sw.aggr { self.wounds_tick(i); if !self.bodies[i].alive { return; } }
        // (WO23, `aggr`: is this body shoving or striking at a person?)
        // (Only within arm's reach of a living person: a body walking after someone, or unable to
        // reach them, isn't seen to strike.)
        let at_body = self.sw.aggr && match self.bodies[i].act { Act::Shove(h) | Act::Strike(h) | Act::Attack(h) => matches!(self.resolve(h), Some(Target::Body(j)) if self.bodies[j].alive && self.in_touch(i, j, matches!(self.bodies[i].act, Act::Attack(_)))), _ => false };
        // (`touched`: a touch made this tick at a person. `use_act` has already set the act back to
        // `Stay`, so the striking posture comes from the touch itself, for this tick only, and
        // onlookers see the blow.)
        // (`births`: a child burns and loses water by its size; its water limit is by its size too.)
        let size = self.size(i);
        let sw = size.max(250);
        let tr = self.terrain.clone();
        let p = tr.patch_of(self.bodies[i].x, self.bodies[i].y);
        let temp = self.temp_dc(p);
        let rain = self.rain_at(p);
        let wetting = if self.sw.snow { self.wetting_at(p) } else { rain };
        let wind = self.wind_at(p, 0);
        // (The heat flow's wind is the body's own, `body_wind`; drying keeps `wind`.)
        let wind_b = self.wind_on_body(i, p);
        let sky = self.sky();
        let (bx, by) = (self.bodies[i].x, self.bodies[i].y);
        // (`kin2`: carrying a child costs what walking costs its weight.)
        let kid_w: i64 = if self.sw.kin2 && walked > 0 { (0..self.bodies.len()).filter(|&j| self.ext3.carer[j] == i as u32 && self.bodies[j].alive && self.carried(j)).map(|j| 280 * self.size(j) / 1000).sum() } else { 0 };
        let sheltered = self.huts.iter().any(|&(h, _)| { let q = &self.places[h]; dist_m((q.x - bx) as i64, (q.y - by) as i64) <= SHELTER_M });
        let hearth_w: i64 = if self.sw.warm2 { self.hearth_flux(bx, by) * self.sw.warm_side as i64 / 10_000 * WARM_ABS / 1000 * size / 1000 } else { self.places[self.made0..].iter().filter(|q| matches!(q.what, What::Hearth(_)) && q.lit).map(|q| {
            let d = dist((q.x - bx) as i64, (q.y - by) as i64);
            if Metres(d) >= HEARTH_M { 0 } else { hearth_power(q) / 30 * (HEARTH_M.get() - d) / HEARTH_M.get() }
        }).sum() };
        // (`warm2`: sleepers lying within 1 m of each other, up to two, shield each other.)
        let huddle: i64 = if self.sw.warm2 && self.bodies[i].asleep { (0..self.bodies.len()).filter(|&j| { let o = &self.bodies[j]; j != i && (o.x - bx).abs() <= 1 && (o.y - by).abs() <= 1 && o.alive && o.asleep && dist_m((o.x - bx) as i64, (o.y - by) as i64) <= Metres(1) }).take(2).count() as i64 } else { 0 };
        let hut_dc = if self.sw.warm2 { self.sw.warm_hut } else { 40 };
        // (`warm2`: the nearest lit hearth within `WARM_SHIFT`, for a sleeper's edging.)
        let shift_to: Option<(i32, i32, i64)> = if self.sw.warm2 && self.bodies[i].asleep { self.places[self.made0..].iter().filter(|q| matches!(q.what, What::Hearth(_)) && q.lit).map(|q| (q.x, q.y, dist((q.x - bx) as i64, (q.y - by) as i64))).filter(|h| Metres(h.2) <= WARM_SHIFT).min_by_key(|h| (h.2, h.0, h.1)) } else { None };
        let fire_w = self.bodies[i].danger.heat as i64 * 3 / 10;
        // (`unshield`: a held child's heat from its carer's body, and what she gives it.)
        let held_w = if self.sw.unshield { self.held_w.get(i).copied().unwrap_or(0) } else { 0 };
        let b = &mut self.bodies[i];
        let running = matches!(b.act, Act::Flee { run: true, .. }) && walked > 0;
        let mut m: i64 = if b.asleep { 70 } else if running { 650 } else if walked > 0 { WALK_BURN_W } else { 95 };
        if b.carry > 0 && walked > 0 { m += 60; }
        m += kid_w;
        if b.core < 36_800 { m += ((36_800 - b.core) as i64 * 600 / 1000).min(300); }
        let (air, wind) = if sheltered { (temp + hut_dc, 0) } else { (temp, wind) };
        let wind_c = if sheltered { 0 } else { wind_b };
        // Conductance of a clothed body (mW/K): more in wind, half as much again soaked.
        let mut c = 3_500i64 * (1000 + wind_c as i64 * 8) / 1000 * (1000 + b.wet as i64 / 2) / 1000;
        if b.asleep { c = c * 8 / 10; }
        if huddle > 0 { c = c * (1000 - self.sw.warm_huddle as i64 * huddle) / 1000; }
        let loss = c * (330 - air as i64) / 10_000;
        let sun = if sheltered { 0 } else { (sky.level as i64 * 120 / 1000).max(0) };
        let gain = sun + hearth_w + fire_w + held_w;
        let net = m + gain - loss;
        b.skin_w = (gain - loss) as i32;
        // Heat: a warm body sheds a surplus by loosening clothes (up to twice the loss again), and
        // sweats what is left; otherwise the core warms or cools.
        let mut sweat = 0;
        if net > 0 && b.core >= 37_000 { sweat = ((net - 2 * loss.max(0)).max(0) / 10) as i32; } else { b.core = (b.core + (net * 8 / 7) as i32).min(38_500); }
        // (`warm2`: a sleeper by a fire edges 1 m nearer when its skin loses heat as felt cold begins
        // (`skin_w` below -40 W, `bridge::step`'s felt cold), and 1 m away when it sweats.)
        if let Some((hx, hy, d)) = shift_to {
            let step = if sweat > 0 { -1 } else if b.skin_w < -40 && d > 1 { 1 } else { 0 };
            if step != 0 && d > 0 {
                // (1 m along each axis that is at least half of the way; integer division of the
                // axis over the distance would round a slant step to nothing.)
                let (dx, dy) = ((hx - b.x) as i64, (hy - b.y) as i64);
                if dx.abs() * 2 >= d { b.x += (dx.signum() * step) as i32; }
                if dy.abs() * 2 >= d { b.y += (dy.signum() * step) as i32; }
            }
        }
        // Energy: burn the short-term store first, then reserves.
        let j = m * TICK as i64 * size / 1000;
        b.burnt_j += j;
        let from_fed = j.min(b.fed);
        b.fed -= from_fed; b.fat -= j - from_fed;
        // (`digest`: what is eaten beyond half the short-term store goes into reserves, up to the
        // set point; energy moves within the body, so the books are unchanged.)
        if self.sw.digest {
            let mv = (b.fed - FED_CAP / 2).min(DIGEST_J_H * TICK as i64 / HOUR as i64 * size / 1000).min(FAT_SET * size / 1000 - b.fat);
            if mv > 0 { b.fed -= mv; b.fat += mv; }
        }
        // Water.
        let loss_ml = ((REST_LOSS_ML as i32 + sweat + if running { 10 } else if walked > 0 { WALK_EXTRA_ML as i32 } else { 0 }) as i64 * sw / 1000) as i32;
        b.dry += loss_ml; b.lost += loss_ml as i64;
        if let Some(x) = self.spent_now.get_mut(i) { *x = (j, loss_ml); }
        // Wet, dirt, pain.
        if !sheltered && wetting > 0 { b.wet = (b.wet + wetting / 20).min(1000); }
        b.wet = (b.wet - 8 - (wind / 10) - (hearth_w / 20) as i32).max(0);
        b.dirt = (b.dirt + (4 * walked / PATCH as i64) as i32 - if rain > 300 { 2 } else { 0 }).clamp(0, 1000);
        b.pain = b.pain * 9 / 10;
        let lying = self.sw.stand && self.x_stand.get(i).is_some_and(|l| l.down);
        let b = &mut self.bodies[i];
        b.posture = if b.asleep || b.down() || lying { super::sense::Posture::Lying } else if running { super::sense::Posture::Running } else if walked > 0 { super::sense::Posture::Walking } else { super::sense::Posture::Still };
        // (WO23, `aggr`: a contest's acts show in the body: standing tall, menacing, or shoving and
        // striking at someone in reach.)
        if self.sw.aggr && b.posture != super::sense::Posture::Lying {
            match b.act { Act::Display(_) => b.posture = super::sense::Posture::Display, Act::Threaten(_) => b.posture = super::sense::Posture::Threat,
                Act::Shove(_) | Act::Strike(_) | Act::Attack(_) if walked == 0 && at_body => b.posture = super::sense::Posture::Striking, _ => {} }
            if touched { b.posture = super::sense::Posture::Striking; }
        }
        let day = (self.t / DAY_S) as u32;
        let cause = if b.core < DEAD_COLD { Some(Cause::Cold) } else if b.fat <= 0 { Some(Cause::Hunger) } else if b.dry as i64 >= DEAD_DRY as i64 * sw / 1000 { Some(Cause::Thirst) } else { None };
        if let Some(c) = cause { b.alive = false; b.died = Some((day, c)); }
        // A night's sleep heals a wound.
        if b.asleep && b.slept_at > 0 && self.t - b.slept_at == 5 * HOUR - (5 * HOUR) % TICK { b.wounds = b.wounds.saturating_sub(1); }
        // (WO23: unless graded wounds still keep it down.)
        self.hold_down(i);
    }
    /// Hearths burn their fuel; rain can put out a low one; a burning hearth in a gale on dry
    /// ground can set the land alight.
    fn hearths(&mut self) {
        let wet = self.weather.wet;
        let dry = self.weather.dry;
        for k in self.made0..self.places.len() {
            if !matches!(self.places[k].what, What::Hearth(_)) || !self.places[k].lit { continue; }
            let patch = self.places[k].patch as usize;
            let rain = if self.sw.snow { self.wetting_at(patch) } else { self.rain_at(patch) };
            let gust = self.wind_at(patch, roll(self.seed, self.t, k as u64, 0x6a5, SUBS));
            let fm = if self.sw.fuelwet { self.fuel_wet(k) } else { 0 };
            let pl = &mut self.places[k];
            let g = pl.amount.min(80);
            pl.amount -= g;
            self.stats.wood_burnt_g += g as i64;
            self.stats.heat_kj += g as i64 * 16;
            // (`fuelwet`: the rain on the hearth (`HEARTH_M2`) and the water in the fuel burning
            // take the heat to boil them off; past what the fire gives this tick, it goes out.)
            let drown = if self.sw.fuelwet { drowns(rain_mm100(rain), g, fm) }
                else { wet && pl.amount < 1_000 && (roll(self.seed, self.t, k as u64, 0x6a6, 1000) as i32) < rain / 25 };
            if pl.amount <= 0 || drown { pl.lit = false; pl.out_at = self.t; continue; }
            if self.sw.fire && gust > 90 && dry > 550 && (roll(self.seed, self.t, k as u64, 0x6a7, 100_000) as i32) < (gust - 80) / 4 {
                let (x, y) = (patch as i32 % self.terrain.w, patch as i32 / self.terrain.w);
                let (dx, dy) = fixed::along((self.weather.wind_from + 2048) % 4096, 1);
                let p2 = self.terrain.idx((x + dx as i32).clamp(0, self.terrain.w - 1), (y + dy as i32).clamp(0, self.terrain.h - 1));
                if self.ignite(p2 as u32) { self.stats.escaped_hearths += 1; }
            }
        }
    }
    /// Once a day: plants fruit in their season (frost spoils), wood and fuel regrow, carcasses
    /// rot, herds grow.
    fn daily(&mut self) {
        let doy = self.doy();
        let day = self.day();
        let tr = self.terrain.clone();
        // (`heal2`: a body that is down heals a wound at each day's start.)
        if self.sw.heal2 { for b in self.bodies.iter_mut() { if b.alive && b.down() { b.wounds -= 1; } } for i in 0..self.x_aggr.downed.len() { self.hold_down(i); } }
        // Frost at dawn, by patch.
        let dawn_t = { let mut w2 = self.t; w2 -= w2 % DAY_S; w2 + 5 * HOUR };
        let snap = self.weather.snap > 0;
        let summer = summer(doy);
        let hearth2 = self.sw.hearth2;
        let wood3 = self.sw.wood3;
        for k in 0..self.made0 {
            let pl = &self.places[k];
            if let What::Plant(s) = pl.what {
                let s = s as usize;
                let shift = pl.thr + (tr.height[pl.patch as usize] as i32 - 200).max(0) / 25;
                let (a, b) = PLANT_SEASON[s];
                // (`store5`: nuts last into early winter.)
                let b = if self.sw.store5 && s == 2 { NUT_END5 } else { b };
                let d = doy - shift;
                let inside = if a <= b { d >= a && d < b } else { d >= a || d < b };
                let frost = { let t = 80 + 90 * summer / 1000 - 55 - 65 * (tr.height[pl.patch as usize] as i32 - 200) / 1000 - (tr.hollow[pl.patch as usize] as i32).min(60) * 2 / 3 - if snap { 130 } else { 0 }; t < 0 };
                let _ = dawn_t;
                let pl = &mut self.places[k];
                if day < pl.burnt { pl.amount = 0; continue; }
                let grow = self.sw.plant_x() * if self.sw.food2 { PLANT_GROW[s] * BITE_KJ[s] / BITE_KJ2[s] } else { PLANT_GROW[s] };
                // (`winter`: roots regrow half as fast again in winter.)
                let grow = if self.sw.winter && s == 3 && winter_season(doy) { grow * 3 / 2 } else { grow };
                if inside { pl.amount = (pl.amount + grow).min(pl.cap); if frost && s <= 1 { pl.amount /= 2; } }
                else if s == 3 { pl.amount = (pl.amount + self.sw.plant_x() * if self.sw.food2 { BITE_KJ[3] / BITE_KJ2[3] } else { 1 }).min(pl.cap); }
                else { pl.amount = pl.amount * 7 / 10; }
            } else if self.places[k].what.wood() {
                let pl = &mut self.places[k];
                // (`hearth2`, scaffolding: dead wood falls at a woodland's rate, about 1–4 t a
                // hectare a year, so a wood patch gives `DEADWOOD_G` a day and a lone tree a fifth.)
                // (`wood3`: a stand gains its patch's fine dead wood, `WOOD3_FALL_G` a day.)
                let g = if wood3 && pl.what == What::Wood { WOOD3_FALL_G } else if hearth2 { if pl.what == What::Wood { DEADWOOD_G } else { DEADWOOD_G / 5 } } else if pl.what == What::Wood { 2_000 } else { 400 };
                pl.amount = (pl.amount + g).min(pl.cap);
            }
        }
        for k in self.made0..self.places.len() {
            let pl = &mut self.places[k];
            // (`winter`: in the cold a carcass keeps longer.)
            let cold = self.sw.winter && winter_season(doy);
            if pl.what == What::Carcass && pl.on { pl.amount = if cold { pl.amount * 8 / 10 - 1_000 } else { pl.amount * 6 / 10 - 2_000 }; if pl.amount <= 0 || day > pl.since + if cold { 7 } else { 4 } { pl.on = false; pl.amount = 0; } }
        }
        if day % 5 == 0 { for (f, v) in self.fuel.iter_mut().zip(tr.veg.iter()) { if *f < *v { *f += 1; } } }
        let regrow = if self.sw.hunt2 { REGROW2_DAYS } else { 20 };
        // (`winter`: game drifts into the valleys for the winter: herds regrow faster.)
        let regrow = if self.sw.winter && winter_season(doy) { WINTER_REGROW_DAYS } else { regrow };
        if day % regrow == 0 { for h in self.herds.iter_mut() { if h.n < 30 { h.n += 1; } } }
        if self.sw.larder2 {
            for k in self.made0..self.places.len() {
                if !matches!(self.places[k].what, What::Larder(_)) { continue; }
                let pl = &mut self.places[k];
                // (`winter`: dried food spoils at `DRIED_SPOIL`, the rest at `LARDER_SPOIL`.)
                let v = match pl.what { What::Larder(v) => v as usize, _ => 0 };
                let dried = self.ext3.dried.get(v).copied().unwrap_or(0).min(pl.amount as i64);
                let lost_dried = dried * DRIED_SPOIL / 1000;
                let lost = ((pl.amount as i64 - dried) * LARDER_SPOIL / 1000) as i32 + lost_dried as i32;
                pl.amount -= lost; self.ext2.larder_spoilt += lost as i64;
                if let Some(d) = self.ext3.dried.get_mut(v) { *d = dried - lost_dried; self.ext3.dried_spoilt += lost_dried; }
            }
        }
        // (`births`: old age.)
        if self.sw.births {
            for i in 0..self.bodies.len() {
                if self.bodies[i].alive && self.age(i) >= self.ext3.life[i] { let b = &mut self.bodies[i]; b.alive = false; b.died = Some((day, Cause::Old)); }
            }
        }
        // (Decision 24: deaths its parts decided, on their day.)
        self.d24_daily();
    }
    /// Note 07 (`wstats`, measures): the hour's weather at the region and at each hut's patch (in
    /// the open), and which hearths burn.
    fn weather_stats(&mut self) {
        let wr = (self.weather.wind / 10).clamp(0, 30) as usize;
        self.ext4.wind_hist[wr] += 1;
        if self.weather.wind >= 170 { self.ext4.gale_h += 1; }
        for v in 0..self.huts.len() {
            let (h, hh) = self.huts[v];
            let p = self.places[h].patch as usize;
            let (w, t, r) = (self.wind_at(p, 0), self.temp_dc(p), self.rain_at(p));
            let x = &mut self.ext4;
            x.hut_wind += w as i64; x.hut_temp += t as i64; x.hut_n += 1;
            if r > 0 { if self.sw.snow && t < 0 { x.snow_h += 1; } else { x.rain_h += 1; } }
            if t < 0 { x.frost_h += 1; }
            if self.places[hh].lit { self.ext4.lit_h[v] += 1; }
        }
    }
    /// Note 07 (`lethal2`): which lethal limit is nearest at rest (as `life_hours`): 0 water, 1
    /// energy, 2 the core's heat.
    pub fn life_need(&self, i: usize) -> u8 {
        let b = &self.bodies[i];
        let size = self.size(i).max(1);
        let sw = size.max(250);
        let dry_ticks = ((DEAD_DRY as i64 * sw / 1000 - b.dry as i64).max(0)) * 1000 / (7 * sw);
        let food_ticks = (b.fed + b.fat).max(0) * 1000 / (95 * TICK as i64 * size);
        let net = 95 + 300 + b.skin_w as i64;
        let cold_ticks = if net < 0 { (b.core - DEAD_COLD).max(0) as i64 * 7 / (-net * 8) } else { i64::MAX / 2 };
        if dry_ticks <= food_ticks && dry_ticks <= cold_ticks { 0 } else if food_ticks <= cold_ticks { 1 } else { 2 }
    }
    /// Once an hour: water that can run dry follows the groundwater, with a flush after rain.
    fn hourly(&mut self) {
        if self.sw.wstats { self.weather_stats(); }
        let g = self.weather.ground;
        let wet = self.weather.wet;
        let day = self.day();
        for k in 0..self.made0 {
            let pl = &mut self.places[k];
            if !pl.what.water() || pl.what.lasting() { continue; }
            let want = ((g - pl.thr) * 1000 / (1000 - pl.thr).max(1)).clamp(0, 1000) + if wet { 150 } else { 0 };
            let was = pl.amount > 0;
            pl.amount = (pl.amount + (want.min(1000) - pl.amount).clamp(-60, 200)).clamp(0, 1000);
            if was != (pl.amount > 0) { pl.since = day; }
        }
        // Wells draw on the groundwater too, from deep down (they fail only in a drought).
        for k in self.made0..self.places.len() {
            let pl = &mut self.places[k];
            if !matches!(pl.what, What::Well(_)) { continue; }
            let want = ((g - pl.thr) * 1000 / (1000 - pl.thr).max(1)).clamp(0, 1000);
            let was = pl.amount > 0;
            pl.amount = (pl.amount + (want - pl.amount).clamp(-60, 200)).clamp(0, 1000);
            if was != (pl.amount > 0) { pl.since = day; }
        }
    }
    /// Game drifts towards its season's ground, grazes, and runs from people close by.
    fn game(&mut self) {
        let hunt2 = self.sw.hunt2;
        let summer_on = if hunt2 { (SUMMER2.0..=SUMMER2.1).contains(&self.doy()) } else { (100..=280).contains(&self.doy()) };
        let tk = self.t / TICK;
        for k in 0..self.herds.len() {
            let h = &self.herds[k];
            if h.n <= 0 { continue; }
            let (hx, hy) = (h.x, h.y);
            // (`hunt2`: how near before the herd notices someone depends on how they move.)
            let notice = |b: &Body| -> i64 { if !hunt2 { 450 } else { match b.posture { super::sense::Posture::Running => 450, super::sense::Posture::Walking => NOTICE_WALK, super::sense::Posture::Still => NOTICE_STILL, super::sense::Posture::Lying => 0,
                super::sense::Posture::Display | super::sense::Posture::Threat | super::sense::Posture::Striking => NOTICE_WALK } } };
            let near = self.bodies.iter().filter(|b| b.alive && !b.asleep && b.posture != super::sense::Posture::Lying).map(|b| ((b.x - hx) as i64, (b.y - hy) as i64, notice(b))).filter(|&(dx, dy, r)| dx.abs() < 500 && dy.abs() < 500 && dist(dx, dy) < r).map(|(dx, dy, _)| (dx, dy)).min_by_key(|&(dx, dy)| (dist(dx, dy), dx, dy));
            // (`hunt2`: a herd bolts at full speed for a few ticks, then tires.)
            let run = if hunt2 {
                let t = &mut self.ext2.herd_tired[k];
                if near.is_some() { *t = (*t + 1).min(TIRE_MAX); if *t > TIRE_BURSTS { TIRED_RUN } else { 400 } } else { if tk % TIRE_REST == 0 { *t = (*t - 1).max(0); } 400 }
            } else { 400 };
            let h = &mut self.herds[k];
            let (tx, ty) = if summer_on { h.summer } else { h.winter };
            let (mut dx, mut dy) = if let Some((ax, ay)) = near { let d = dist(ax, ay).max(1); (-ax * run / d, -ay * run / d) } else {
                let (gx, gy) = ((tx - h.x) as i64, (ty - h.y) as i64);
                let d = dist(gx, gy).max(1);
                let v = 60.min(d);
                (gx * v / d, gy * v / d)
            };
            dx += roll(self.seed, tk, k as u64, 0x4e9, 161) as i64 - 80;
            dy += roll(self.seed, tk, k as u64, 0x4ea, 161) as i64 - 80;
            let tr = &self.terrain;
            let to = |dx: i64, dy: i64| ((h.x as i64 + dx).clamp(PATCH as i64 * 2, (tr.w as i64 - 2) * PATCH as i64) as i32, (h.y as i64 + dy).clamp(PATCH as i64 * 2, (tr.h as i64 - 2) * PATCH as i64) as i32);
            let (nx, ny) = to(dx, dy);
            if tr.water[tr.patch_of(nx, ny)] != 2 { h.x = nx; h.y = ny; }
            else if hunt2 && near.is_some() {
                // (`hunt2`: a fleeing herd that meets a lake turns along its shore.)
                let (b0, r) = (bearing(dx, dy), dist(dx, dy));
                for turn in [512, -512, 1024, -1024, 1536, -1536] {
                    let (ex, ey) = fixed::along(b0 + turn, r);
                    let (nx, ny) = to(ex, ey);
                    if tr.water[tr.patch_of(nx, ny)] != 2 { h.x = nx; h.y = ny; break; }
                }
            }
            h.ran = near.is_some();
        }
    }
    /// Predators: by day at the den; by night hungry packs hunt game, and stalk a person alone,
    /// out of a fire's light. Fire, company, a shout or a blow sends them off.
    fn predators(&mut self, said: &mut Vec<Sound>) {
        let night = self.sky().sun < -200;
        let tk = self.t / TICK;
        for k in 0..self.packs.len() {
            self.packs[k].hunger = (self.packs[k].hunger + 1).min(1000);
            let (px, py) = (self.packs[k].x, self.packs[k].y);
            // Shouts near by send it off.
            if self.heard_now.iter().any(|s| s.db10 >= 850 && dist((s.x - px) as i64, (s.y - py) as i64) < 400) { self.packs[k].calm_until = self.packs[k].calm_until.max(self.t + HOUR); }
            let calm = self.t < self.packs[k].calm_until;
            let mut goal = self.packs[k].den;
            if night && !calm && self.packs[k].hunger > 250 {
                // A lone person within 700 m, not by a burning hearth, nobody awake within 150 m.
                let lone = (0..self.bodies.len()).filter(|&i| {
                    let b = &self.bodies[i];
                    if !b.alive { return false; }
                    let d = dist((b.x - px) as i64, (b.y - py) as i64);
                    if d > 700 || self.packs[k].hunger < 500 { return false; }
                    let by_fire = self.places[self.made0..].iter().any(|q| matches!(q.what, What::Hearth(_)) && q.lit && dist((q.x - b.x) as i64, (q.y - b.y) as i64) < 60);
                    let company = self.bodies.iter().enumerate().any(|(j, o)| j != i && o.alive && !o.asleep && dist((o.x - b.x) as i64, (o.y - b.y) as i64) < 150);
                    !by_fire && !company
                }).min_by_key(|&i| (dist((self.bodies[i].x - px) as i64, (self.bodies[i].y - py) as i64), i));
                if let Some(i) = lone {
                    let (bx, by) = (self.bodies[i].x, self.bodies[i].y);
                    if dist((bx - px) as i64, (by - py) as i64) <= 60 {
                        // (`unshield`: a child is killed in fewer strikes the smaller it is.)
                        let kill = if self.sw.unshield { self.bodies[i].wounds + 1 >= strikes_to_kill(self.size(i)) } else { self.bodies[i].down() };
                        let b = &mut self.bodies[i];
                        if kill { b.alive = false; b.died = Some(((self.t / DAY_S) as u32, Cause::Predator)); }
                        else { b.pain = (b.pain + 450).min(1000); b.wounds += 1; b.asleep = false; b.slept_at = 0; }
                        // (`ill24`: a wound may go bad.)
                        if !kill { self.ill_wound(i, super::vital::WS_PREDATOR); }
                        self.packs[k].hunger -= 300; self.packs[k].calm_until = self.t + 2 * HOUR; self.packs[k].attacks += 1; self.stats.attacks += 1;
                        said.push(Sound { x: px, y: py, db10: 950, voice: self.packs[k].face, words: None, to: 0, by: 0 });
                    }
                    goal = (bx, by);
                } else if let Some(h) = (0..self.herds.len()).filter(|&h| self.herds[h].n > 0).min_by_key(|&h| (dist((self.herds[h].x - px) as i64, (self.herds[h].y - py) as i64), h)) {
                    let (hx, hy) = (self.herds[h].x, self.herds[h].y);
                    if dist((hx - px) as i64, (hy - py) as i64) < 120 && (roll(self.seed, tk, k as u64, 0x9a5, 1000) as i32) < 120 {
                        self.herds[h].n -= 1; self.packs[k].hunger -= 600; self.packs[k].calm_until = self.t + 6 * HOUR;
                        let day = self.day(); self.add_carcass(hx, hy, day);
                    }
                    if dist((hx - px) as i64, (hy - py) as i64) < 8_000 { goal = (hx, hy); }
                }
                if roll(self.seed, tk, k as u64, 0x9a6, 1000) < 15 { said.push(Sound { x: px, y: py, db10: 1050, voice: self.packs[k].face, words: None, to: 0, by: 0 }); }
            }
            let pk = &mut self.packs[k];
            let (gx, gy) = ((goal.0 - pk.x) as i64, (goal.1 - pk.y) as i64);
            let d = dist(gx, gy).max(1);
            let v = (if night { 350 } else { 200 }).min(d);
            pk.x += (gx * v / d) as i32; pk.y += (gy * v / d) as i32;
        }
    }
    /// Smell traces carried downwind: emitted, moved with the wind, faded.
    fn smells(&mut self) {
        let (bw, bh) = (self.terrain.w / SMELL_B, self.terrain.h / SMELL_B);
        let blk = |x: i32, y: i32| { let (px, py) = ((x / PATCH / SMELL_B).clamp(0, bw - 1), (y / PATCH / SMELL_B).clamp(0, bh - 1)); (py * bw + px) as usize };
        let mut add = [vec![0u32; (bw * bh) as usize], vec![0u32; (bw * bh) as usize], vec![0u32; (bw * bh) as usize], vec![0u32; (bw * bh) as usize]];
        for b in &self.burning { let (x, y) = self.terrain.centre(b.patch as usize); add[0][blk(x, y)] += 2 * b.heat as u32; }
        for q in &self.places {
            match q.what {
                What::Hearth(_) if q.lit => add[0][blk(q.x, q.y)] += 60,
                What::Plant(_) if q.amount > 0 => add[1][blk(q.x, q.y)] += q.amount as u32,
                What::Carcass if q.on => { add[1][blk(q.x, q.y)] += 30; if self.day() > q.since + 1 { add[3][blk(q.x, q.y)] += 80; } }
                _ => {}
            }
        }
        for b in self.bodies.iter().filter(|b| b.alive) { add[2][blk(b.x, b.y)] += 12 + b.dirt as u32 / 50; }
        // Carried by the wind: each block takes what was upwind of it (bilinear, Q8).
        let (wx, wy) = fixed::along((self.weather.wind_from + 2048) % 4096, self.weather.wind as i64 * TICK as i64 * 256 / 10 / (PATCH * SMELL_B) as i64);
        let decay = [870i64, 720, 820, 800];
        for f in 0..4 {
            let old = &self.smell[f];
            let mut new = vec![0u16; old.len()];
            for y in 0..bh { for x in 0..bw {
                let (sx, sy) = (x as i64 * 256 - wx, y as i64 * 256 - wy);
                let (ix, iy) = (sx.div_euclid(256), sy.div_euclid(256));
                let (fx, fy) = (sx.rem_euclid(256), sy.rem_euclid(256));
                let at = |a: i64, b: i64| if a < 0 || b < 0 || a >= bw as i64 || b >= bh as i64 { 0 } else { old[(b * bw as i64 + a) as usize] as i64 };
                let v = (at(ix, iy) * (256 - fx) * (256 - fy) + at(ix + 1, iy) * fx * (256 - fy) + at(ix, iy + 1) * (256 - fx) * fy + at(ix + 1, iy + 1) * fx * fy) / 65_536;
                let k = (y * bw + x) as usize;
                new[k] = ((v * decay[f] / 1000) + add[f][k] as i64).min(60_000) as u16;
            } }
            self.smell[f] = new;
        }
    }
    pub fn smell_block(&self, patch: usize) -> usize {
        let tr = &self.terrain;
        let (bw, bh) = (tr.w / SMELL_B, tr.h / SMELL_B);
        let (x, y) = ((patch as i32 % tr.w / SMELL_B).min(bw - 1), (patch as i32 / tr.w / SMELL_B).min(bh - 1));
        (y * bw + x) as usize
    }

    /// The world's state hash (everything that changes; the terrain is rebuilt from the seed).
    pub fn hash_into(&self, h: &mut StateHasher) {
        self.seed.hash(h); self.sw.hash(h); self.t.hash(h);
        self.places.hash(h); self.made0.hash(h); self.bodies.hash(h); self.herds.hash(h); self.packs.hash(h);
        self.fuel.hash(h); self.burning.hash(h); self.weather.hash(h); self.smell.hash(h); self.sounds.hash(h); self.heard_now.hash(h); self.stats.hash(h); self.ext.hash(h); self.ext2.hash(h); self.ext3.hash(h); self.ext4.hash(h); self.x9.hash(h); if self.x11 != Ext11::default() { 0xb1u8.hash(h); self.x11.hash(h); } if self.x12 != Ext12::default() { 0xb2u8.hash(h); self.x12.hash(h); } self.d24.hash(h); self.g22.hash(h); if self.x_aggr != ExtAggr::default() { 0x71u8.hash(h); self.x_aggr.hash(h); } if self.sw.stand { 0x58u8.hash(h); self.x_stand.hash(h); } if self.sw.fuelwet { 0x0167u16.hash(h); self.x_wet.hash(h); } if self.stalls != 0 || self.stall.iter().any(|&x| x != 0) { 0x0145u16.hash(h); self.stall.hash(h); self.stalls.hash(h); self.stall_w.hash(h); }
        for &(a, b) in &self.huts { (a as u64, b as u64).hash(h); }
    }
    /// Decision 25 (`stand`): is body `i` lying on the ground?
    /// `fuelwet`: a place's dead wood's moisture (a hearth's fuel's), as `ExtWet`.
    pub fn wet_of(&self, p: usize) -> i32 { self.x_wet.place.get(p).copied().unwrap_or(wet_emc(self.weather.cloud)) }
    /// `fuelwet`: a hearth pile's skin's moisture, as `ExtWet`.
    pub fn skin_of(&self, p: usize) -> i32 { self.x_wet.skin.get(p).copied().unwrap_or(wet_emc(self.weather.cloud)) }
    /// `fuelwet`: the moisture of the sticks a fire is lit with: the core's, as anyone lighting a
    /// fire in the wet takes them from inside; a pile no bigger than its skin has only the skin.
    pub fn fuel_wet(&self, p: usize) -> i32 { if self.places[p].amount > PILE_SKIN_G { self.wet_of(p) } else { self.skin_of(p) } }
    /// `fuelwet`: a hearth's tinder's moisture, as `ExtWet`.
    pub fn tinder_of(&self, p: usize) -> i32 { self.x_wet.tinder.get(p).copied().unwrap_or(wet_emc(self.weather.cloud)) }
    /// `fuelwet`: the moisture of the wood body `i` carries (made ready to be set).
    fn carry_wet(&mut self, i: usize) -> i32 { let e = wet_emc(self.weather.cloud); if self.x_wet.carry.len() <= i { self.x_wet.carry.resize(self.bodies.len().max(i + 1), e); } self.x_wet.carry[i] }
    /// `fuelwet`, each tick: dead wood, tinder and carried wood wet and dry. A lit hearth's own heat
    /// dries its fuel and tinder within the hour (taken as the 1-hour class drying to 0); rain on
    /// a lit fire is weighed in `hearths` instead.
    /// (A measure, never read by a mind.) The weather's next year from now on flat ground: hours
    /// of rain, millimetres (as `rain_mm100`), and days with 1 mm or more.
    /// (A measure.) The next year's rain (mm) at each of `patches`, upslope included (`rain_at`).
    pub fn rain_year_at(&self, patches: &[usize]) -> Vec<i64> {
        let mut w = self.clone();
        let step = if w.sw.fvweather { 1 } else { 3 };
        let mut mm = vec![0i64; patches.len()];
        for _ in 0..(YEAR_D * 24 / step) {
            w.t += step * HOUR; w.weather_step();
            if w.weather.wet { for (k, &p) in patches.iter().enumerate() { mm[k] += step as i64 * rain_mm100(w.rain_at(p)) as i64; } }
        }
        mm.iter().map(|x| x / 100).collect()
    }
    pub fn rain_year(&self) -> (u64, i64, u32) {
        let mut w = self.clone();
        let step = if w.sw.fvweather { 1 } else { 3 };
        let (mut hours, mut mm100, mut days, mut today) = (0u64, 0i64, 0u32, 0i64);
        for b in 0..(YEAR_D * 24 / step) {
            w.t += step * HOUR; w.weather_step();
            if w.weather.wet { hours += step; today += step as i64 * rain_mm100(w.weather.rain) as i64; }
            if b % (24 / step) == 24 / step - 1 { mm100 += today; if today >= 100 { days += 1; } today = 0; }
        }
        (hours, mm100 / 100, days)
    }
    fn wet_ready(&mut self) {
        let e = wet_emc(self.weather.cloud);
        let n = self.places.len();
        if self.x_wet.place.len() < n { self.x_wet.place.resize(n, e); self.x_wet.tinder.resize(n, e); }
        if self.x_wet.skin.len() < n { self.x_wet.skin.resize(n, e); }
        if self.x_wet.carry.len() < self.bodies.len() { self.x_wet.carry.resize(self.bodies.len(), e); }
    }
    fn wet_step(&mut self) {
        let e = wet_emc(self.weather.cloud);
        let n = self.places.len();
        self.wet_ready();
        for k in 0..n {
            let pl = &self.places[k];
            let hearth = matches!(pl.what, What::Hearth(_));
            if !hearth && !pl.what.wood() { continue; }
            let r = rain_mm100(if self.sw.snow { self.wetting_at(pl.patch as usize) } else { self.rain_at(pl.patch as usize) });
            let w = &mut self.x_wet;
            if hearth && pl.lit { for m in [&mut w.place[k], &mut w.skin[k], &mut w.tinder[k]] { *m = wet_tick(*m, 0, LAG_TINDER, 0); } continue; }
            if hearth { (w.skin[k], w.place[k]) = pile_tick(w.skin[k], w.place[k], e, r); } else { w.place[k] = wet_tick(w.place[k], e, LAG_STICK, r); }
            if hearth { self.x_wet.tinder[k] = wet_tick(self.x_wet.tinder[k], e, LAG_TINDER, r); }
        }
        for i in 0..self.bodies.len() {
            let b = &self.bodies[i];
            if !b.alive || b.carry <= 0 { continue; }
            let pt = self.terrain.patch_of(b.x, b.y);
            let r = rain_mm100(if self.sw.snow { self.wetting_at(pt) } else { self.rain_at(pt) });
            self.x_wet.carry[i] = wet_tick(self.x_wet.carry[i], e, LAG_STICK, r);
        }
    }
    pub fn lying(&self, i: usize) -> bool { self.sw.stand && self.x_stand.get(i).is_some_and(|l| l.down) }
    /// Decision 25 (`stand`): body `i` falls and lies on the ground, able to stand at once.
    pub fn fall(&mut self, i: usize) { self.faint(i, 0); }
    /// Decision 25 (`stand`): body `i` faints: it lies on the ground, unable to stand for `secs`
    /// seconds (the capacity it lacks: the body's side, not the mind's). Needs the switch.
    pub fn faint(&mut self, i: usize, secs: u64) {
        assert!(self.sw.stand, "falls need the `stand` part");
        let n = self.bodies.len();
        if self.x_stand.len() < n { self.x_stand.resize(n, Lie::default()); }
        let t = self.t;
        let b = &mut self.bodies[i];
        b.act = Act::Stay; b.asleep = false; b.slept_at = 0; b.posture = super::sense::Posture::Lying;
        let l = &mut self.x_stand[i];
        *l = Lie { down: true, since: t, weak_until: t + secs, ..*l };
    }
    pub fn state_hash(&self) -> u64 { let mut h = StateHasher::new(self.seed); self.hash_into(&mut h); h.finish() }
    /// Energy and water books summed over bodies (must be 0), and wood.
    /// Note 03: the carried-water books (must both be 0): what was filled is poured, spilt or
    /// still carried; what was poured is drunk or still in the stores.
    /// Note 03, `larder`: fill each village's larder for its people (once, after bodies are added).
    pub fn fill_larders(&mut self) {
        for k in self.made0..self.places.len() {
            let What::Larder(v) = self.places[k].what else { continue };
            let n = self.bodies.iter().filter(|b| b.village == v && !b.wanderer).count() as i64;
            let kj = n * LARDER_DAYS * 5_000;
            self.places[k].amount = kj as i32; self.places[k].cap = kj as i32; self.ext.larder0 += kj;
        }
    }
    /// The larders' book (must be 0): put in, less eaten, less what is left.
    /// `hunters`: the carried-meat book (must be 0): taken, less put, dropped and still carried.
    pub fn meat_gap(&self) -> i64 { self.ext2.meat_taken - self.ext2.meat_put - self.ext2.meat_dropped - self.ext2.meat.iter().map(|&m| m as i64).sum::<i64>() }
    pub fn larder_gap(&self) -> i64 { self.ext.larder0 + self.ext2.meat_put + self.ext3.nuts_put - self.ext.larder_eaten - self.ext2.larder_spoilt - self.places[self.made0..].iter().filter(|q| matches!(q.what, What::Larder(_))).map(|q| q.amount as i64).sum::<i64>() }
    pub fn carried_gaps(&self) -> (i64, i64) {
        let carried: i64 = self.ext.water.iter().map(|&w| w as i64).sum();
        let stores: i64 = self.places[self.made0..].iter().filter(|q| matches!(q.what, What::Store(_))).map(|q| (q.amount - STORE_START) as i64).sum();
        (self.ext.filled - self.ext.poured - self.ext.spilt - carried, self.ext.poured - self.ext.store_drunk - stores)
    }
    pub fn gaps(&self) -> (i64, i64) { (self.bodies.iter().map(|b| b.energy_gap()).sum(), self.bodies.iter().map(|b| b.water_gap()).sum()) }
}

/// What a handle resolved to.
#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub enum Target { Place(usize), Body(usize), Herd(usize), Pack(usize), Flame(u32) }

pub fn hearth_power(q: &Place) -> i64 { if q.lit && q.amount > 0 { 5_300 } else { 0 } }

/// Food plants: mouthfuls at most, grown a day in season, the season (days of the year from the
/// spring equinox), and the energy of a mouthful (kJ). Greens in spring, berries in summer, nuts
/// in autumn; roots all year but lean.
/// A plant place is a patch of plants (a 300 m patch), so it holds many ticks' eating.
pub const PLANT_CAP: [i32; 4] = [80, 140, 140, 40];
pub const PLANT_GROW: [i32; 4] = [14, 20, 18, 6];
pub const PLANT_SEASON: [(i32, i32); 4] = [(10, 95), (95, 185), (175, 265), (0, 365)];
/// What a 4-minute tick of gathering and eating at a patch yields (kJ).
pub const BITE_KJ: [i32; 4] = [1_000, 2_000, 3_000, 1_500];

/// WO23 (`aggr`): a threat's shout (dB at 1 m × 10: a loud, angry voice), a shove's pain, a landed
/// blow's pain, and the chance a landed blow wounds (per mille). Labelled stand-ins until WO24's
/// bodies take blows physically.
pub const THREAT_DB10: i32 = 850;
pub const SHOVE_PAIN: i32 = 60;
/// Reach (metres, the world's unit) for a contest's touch: a shove or a fist blow at arm's length
/// (1 m, the nearest whole metre to 0.7–0.8 m), and a blow with a club or a spear thrust (2 m). The
/// body walks in to exactly that distance before acting.
pub const ARM_REACH: Metres = Metres(1);
pub const WEAPON_REACH: Metres = Metres(2);
/// The reach for a touch at a person under `aggr`: a weapon's if `armed`, else arm's reach.
pub fn touch_reach(armed: bool) -> Metres { if armed { WEAPON_REACH } else { ARM_REACH } }
pub const BLOW_PAIN: i32 = 220;
pub const BLOW_WOUND: i32 = 300;
/// A blow with a weapon to hand (a club or spear; WO23's armed rung): a predator's strike's pain,
/// and most such blows that land wound.
pub const ARMED_PAIN: i32 = 450;
pub const ARMED_WOUND: i32 = 700;
/// Of armed blows that break the skin, the share that go deep (into a body cavity, or to a limb's
/// bone and big vessels), per mille [U].
pub const ARMED_DEEP: u32 = 400;
/// Where a blow lands, from the one hand-weapon series read in full: Bill (1862), "Notes on arrow
/// wounds", *Am. J. Med. Sci.* n.s. 44: 365–387, p. 368, 80 frontier arrow wounds by site:
/// head 5 (brain 3, skull 2), neck 3 (neck 2, spine 1), chest 17, abdomen 21, upper limb 28,
/// lower limb 6. Per mille: head 62, neck 38, chest 212, abdomen 263, arm 350, leg 75.
/// Caveats: arrows, not clubs or spears in reach; a series of the wounded who reached a surgeon,
/// so those killed outright are missing. Not the US Civil War split (limbs 75%, head and neck
/// 10%, trunk 15%), which is for firearms at range.
/// `World::x_tally`'s cells for wounds: causes (blunt, blade) × depths (bruise, cut, deep) × sites.
pub const TALLY_WOUNDS: usize = 2 * 3 * 6;
/// Then courses gone bad (`fv_wounds::Course`, by its number), and deaths of each.
pub const TALLY_COURSES: usize = 6;
/// All of `World::x_tally`'s cells.
pub const TALLY_ALL: usize = 2 * TALLY_WOUNDS + 2 * TALLY_COURSES;
/// The cell of `World::x_tally` for a wound (and, `bled`, its bleed-out, in the second half).
pub fn tally_at(c: fv_wounds::Cause, d: fv_wounds::Depth, s: fv_wounds::Site, bled: bool) -> usize {
    bled as usize * TALLY_WOUNDS + (c == fv_wounds::Cause::Blade) as usize * 18 + (d as usize).min(2) * 6 + s as usize
}
pub fn wound_site(coin: u32) -> fv_wounds::Site {
    use fv_wounds::Site::*;
    match coin.min(999) { 0..=61 => Head, 62..=99 => Neck, 100..=311 => Chest, 312..=574 => Abdomen, 575..=924 => Arm, _ => Leg }
}
/// The strength of a sex in a fight, per mille of a man's (a labelled stand-in): men have about
/// 60% more upper-body muscle than women (Lassek & Gaulin, "Costs and benefits of fat-free muscle
/// mass in men", *Evolution and Human Behavior* 30, 2009), so a woman's blow lands and hurts less.
pub const FEMALE_STRENGTH: i64 = 650;

/// `food2` (note 03): what a 4-minute tick of gathering yields (kJ), at post-encounter return
/// rates from Simms 1985 (J. Calif. Great Basin Anthrop. 7(1), tables 3 and 4): roots ~1,240
/// kcal/h (bitterroot 1,237), nuts ~1,400 (pinyon 841–1,408, Gambel oak acorns 1,488); Simms has
/// no greens or berries, so greens are set lower (~500) and berries at ~1,000, between seeds and
/// roots (a judgment, not a measurement). A patch keeps its energy (more, smaller mouthfuls).
pub const BITE_KJ2: [i32; 4] = [140, 280, 390, 345];
/// `food2`: a kill is a deer's whole energy (Simms 1985 table 4: 42,900 kcal a deer or bighorn).
pub const CARCASS_KJ2: i32 = 180_000;
/// `hunt2`: how near (m) a herd notices a walker and someone standing still (a runner: 450 m);
/// ticks it can bolt before it tires, its pace when tired (m a tick; a walker makes 276-324), at most
/// this many ticks of tiredness, and a tick of it rests off every `TIRE_REST` calm ticks.
pub const NOTICE_WALK: i64 = 280;
pub const NOTICE_STILL: i64 = 180;
pub const TIRE_BURSTS: i32 = 3;
/// `hunt2`: a strike's chance (per mille) alone, and added for each other person within 150 m of
/// the herd (up to three).
pub const STRIKE_ALONE: i32 = 100;
pub const STRIKE_COMPANY: i32 = 120;
pub const TIRED_RUN: i64 = 300;
pub const TIRE_MAX: i32 = 12;
pub const TIRE_REST: u64 = 8;
/// `hunt2`: herds keep to their summer range on these days after the spring equinox (early May
/// to late October), and a herd regrows a head every this many days (game drifting in from the
/// land around: scaffolding, 12.41).
pub const SUMMER2: (i32, i32) = (45, 215);
pub const REGROW2_DAYS: u32 = 5;
/// `larder2`: stored food spoils this much a day (per mille), and a 4-minute tick of eating it
/// gives this much (kJ, nuts' gathered rate under `food2`).
pub const LARDER_SPOIL: i64 = 10;
pub const LARDER_BITE2: i32 = 390;
/// `hunters`: meat one person carries home from a kill (kJ; about 15 kg of venison).
pub const MEAT_LOAD: i32 = 60_000;
/// `wells`: a well fails when the groundwater falls below this (per mille; a spring's is 150–650).
pub const WELL_THR: i32 = 60;
/// `wells`: a hut's store (ml): what it holds at most, and at the start (a day's water for a
/// village of 25 or so); a water skin holds `SKIN_ML`.
pub const STORE_CAP: i32 = 300_000;
pub const STORE_START: i32 = 60_000;
pub const SKIN_ML: i32 = 10_000;
/// `larder`: days of half rations (5 MJ a person-day) stored at the spring equinox.
pub const LARDER_DAYS: i64 = 20;
/// Note 06 (`births`, world rules; see `World::births_due`, `give_birth`, `care`): a woman has a
/// child with reserves of at least `BIRTH_FAT` (J), in a village whose living adults hold
/// `VILLAGE_FED` (J) each on average, at least `BIRTH_GAP` days after her last, and then by a
/// daily chance of `BIRTH_CHANCE` per 100,000 (about 1 in 1.5 years: with the gap, one child
/// every 3.5 years or so while she is fed, as foragers' 3–4 years). A newborn's stores
/// (`NEWBORN_FED`, `NEWBORN_FAT`, from its mother's reserves); its carer feeds it up to
/// `NURSE_J` (J a tick, at adult size) and `NURSE_ML` (ml a tick) while she has `CARER_FLOOR`.
/// A child is carried until `CARE_D` days old and is an adult (adult size, a job, children) at
/// `ADULT_D` (12 years: childhood compressed from about 15, for 20-year runs).
pub const BIRTH_FAT: i64 = 200_000_000;
pub const VILLAGE_FED: i64 = 150_000_000;
pub const BIRTH_GAP: i32 = 730;
pub const BIRTH_CHANCE: i64 = 183;
pub const NEWBORN_FED: i64 = 8_000_000;
pub const NEWBORN_FAT: i64 = 16_000_000;
pub const NURSE_J: i64 = 2_000_000;
pub const NURSE_ML: i32 = 60;
pub const CARER_FLOOR: i64 = 20_000_000;
pub const CARE_D: i32 = 3 * 365;
pub const ADULT_D: i32 = 12 * 365;
/// A lifespan (days): 55 to 80 years (foragers who reach adulthood mostly die at 55–80).
pub fn lifespan(seed: u64, uid: u64) -> i32 { 55 * 365 + roll(seed, uid, 0, 0x11fe, 25 * 365) as i32 }
/// `senesce`: the old-age hazard, the senescent (Gompertz) term of Gurven and Kaplan's Siler fit
/// for the average forager ("Longevity among hunter-gatherers", *Population and Development
/// Review* 33, 2007, Table 2): h(x) = a3·e^(b3·x) a year, a3 = 1.47e-4, b3 = 0.086. Its other
/// terms (infant, a1 and b1; and the constant a2 = 0.013 a year) are left to the engine's other
/// causes. Baked offline as survival from birth to each whole year of age, S(x) = exp(−a3/b3 ·
/// (e^(b3·x) − 1)), times 2^30 (`research/mind-lab/vital-rates-fixes.md` shows the fit). Alone it
/// gives a median of 69.9 years, a mode of 74.1, S(80) = 0.19, S(100) = 0.0001; with a2 it gives
/// e15 = 37.5 and e45 = 21.0 (the paper: 37.7 and 20.7) and a modal adult age at death of 69.3.
pub const SENESCE_S: [i64; 121] = [
    1073741824, 1073577011, 1073397425, 1073201745, 1072988533, 1072756221, 1072503104, 1072227323,
    1071926855, 1071599500, 1071242860, 1070854327, 1070431061, 1069969974, 1069467705, 1068920597,
    1068324674, 1067675612, 1066968709, 1066198855, 1065360495, 1064447596, 1063453603, 1062371401,
    1061193264, 1059910811, 1058514950, 1056995825, 1055342756, 1053544174, 1051587559, 1049459365,
    1047144950, 1044628498, 1041892938, 1038919865, 1035689451, 1032180363, 1028369673, 1024232779,
    1019743313, 1014873071, 1009591934, 1003867807, 997666567, 990952032, 983685938, 975827960,
    967335749, 958165020, 948269678, 937602007, 926112923, 913752304, 900469411, 886213412,
    870934023, 854582278, 837111442, 818478088, 798643331, 777574247, 755245465, 731640938,
    706755877, 680598831, 653193869, 624582827, 594827530, 564011916, 532243936, 499657098,
    466411483, 432694071, 398718164, 364721723, 330964447, 297723419, 265287266, 233948799,
    203996260, 175703430, 149318994, 125055757, 103080429, 83504817, 66379309, 51689477,
    39356443, 29241369, 21154020, 14864864, 10119703, 6655451, 4215445, 2562699,
    1489843, 824953, 433175, 214671, 99885, 43390, 17489, 6497,
    2208, 681, 189, 47, 10, 2, 0, 0,
    0, 0, 0, 0, 0, 0, 0, 0,
    0,
];
/// `senesce`: a lifespan (days) by the old-age hazard, given that the person has lived `from`
/// days: a draw `u` (1..=2^30) scaled into what survival is left at `from`, then the age where
/// survival falls to it (straight lines within a year). Integers only; no wall below 120 years.
pub fn senesce_life(seed: u64, uid: u64, from: i32) -> i32 {
    let s = &SENESCE_S;
    let from = from.max(0);
    let at = |d: i32| { let k = (d / 365).clamp(0, 119) as usize; let r = (d - k as i32 * 365).clamp(0, 365) as i64; s[k] - (s[k] - s[k + 1]) * r / 365 };
    let u = ((1 + roll(seed, uid, 0, 0x11fd, 1 << 30) as i64) * at(from)) >> 30;
    // (The last whole year whose survival is still at or above `u`.)
    let k = (0..120).rev().find(|&k| s[k] >= u).unwrap_or(0);
    let d = k as i32 * 365 + if s[k] > s[k + 1] { ((s[k] - u) * 365 / (s[k] - s[k + 1])) as i32 } else { 365 };
    d.max(from + 1).min(120 * 365)
}
/// `fecund`: a woman's chance of a birth a day (per million), by her whole year of age (0..49),
/// once `BIRTH_GAP` has passed since her last: q(a) = s · shape(a). shape: Coale and Trussell's
/// natural-fertility schedule (1974, *Population Index* 40: n(a) of 0.460, 0.431, 0.396, 0.321,
/// 0.167, 0.024 for 20–24 to 45–49, joined at the groups' middles, 0 from 50), its ages after 22.5
/// compressed by k, and a straight rise from 0 at A0 to 0.460 at 22.5. Fitted offline (exact daily
/// renewal) to three forager figures: mean age at first birth 19.1 (Walker et al., "Growth rates
/// and life histories in twenty-two small-scale societies", *Am. J. Human Biology* 18, 2006,
/// Table 2: Ache, Agta, Hadza, Hiwi, Ju/'hoansi), total fertility 5.7 (Gurven and Kaplan 2007, the
/// forager average), and a mean birth interval of 3.5 years for mothers of 20 to 34 (forager
/// intervals 3–4 years): A0 = 15.20 years, s = 4,538 per million a day, k = 1.422. It gives age
/// rates of 0.162, 0.295, 0.288, 0.252, 0.136, 0.007 for 15–19 to 40–44, and a last birth at 35.6
/// on average.
pub const FECUND_Q: [i32; 50] = [
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    0, 0, 0, 0, 0, 85, 371, 657, 943, 1229,
    1515, 1802, 2088, 2050, 2013, 1975, 1934, 1889, 1844, 1799,
    1704, 1607, 1510, 1368, 1169, 970, 772, 586, 402, 217,
    83, 21, 0, 0, 0, 0, 0, 0, 0, 0,
];
/// `fecund`: a woman's energy status for conception, per mille: her reserves between lean (as
/// many as `LEAN_H` hours at rest, the hunger measure's lean, 164 MJ) and the body's set point
/// (`FAT_SET`), 0 at or below lean and 1000 at the set point. Ovarian function in women is graded
/// by energy status, not switched at a threshold (Ellison, "Energetics and reproductive effort",
/// *Am. J. Human Biology* 15, 2003): reserves stand in for the balance that built them.
pub fn fecund_energy(fat: i64) -> i64 {
    let lean = 95 * LEAN_H * HOUR as i64;
    ((fat - lean).max(0) * 1000 / (FAT_SET - lean)).min(1000)
}
/// `handover`: the keeper's share falls from all at `HANDOVER_FROM` to none at `HANDOVER_TO`.
/// Forager children feed themselves step by step through late childhood: Hadza children of 5 to
/// 10 already gather much of their own food in good seasons (Hawkes, O'Connell and Blurton Jones
/// 1995, under `OLDER_RANGE`), while !Kung and Ache children forage little before their teens
/// (Blurton Jones, Hawkes and Draper 1994, under `CHILD_RANGE`; Kaplan, Hill, Lancaster and
/// Hurtado, "A theory of human life history evolution", *Evolutionary Anthropology* 9, 2000). With
/// childhood compressed to 12 here, the handover runs from 8 to 14, straight. Sharing follows need,
/// not age alone (Gurven, "To give and to give not: the behavioral ecology of human food
/// transfers", *Behavioral and Brain Sciences* 27, 2004): a child in need (starving, `starving`;
/// very thirsty, `very_thirsty`) is given what it lacks, as a younger one is, while its keeper has
/// food to spare.
pub const HANDOVER_FROM: i32 = 8 * 365;
pub const HANDOVER_TO: i32 = 14 * 365;
/// `handover`: the keeper's share (per mille) of what a child of this age (days) burns and loses.
pub fn handover_share(age: i32) -> i64 {
    if age < HANDOVER_FROM { 1000 } else if age >= HANDOVER_TO { 0 } else { (HANDOVER_TO - age) as i64 * 1000 / (HANDOVER_TO - HANDOVER_FROM) as i64 }
}
/// `unshield`: the part of a carried child's skin held against its carer (per mille), exchanging
/// heat with her skin rather than the air. A carried infant rides front to front, in a sling or a
/// cloak: skin-to-skin carrying keeps a newborn as warm as an incubator does (WHO, *Kangaroo
/// mother care: a practical guide*, 2003). Half is a stand-in figure.
pub const HOLD: i64 = 500;
/// `unshield`: strikes a predator needs to kill a body of this size (per mille of an adult's): an
/// adult is killed by the strike after it is down (`DOWN` + 1); a child by as many as its size
/// allows, at least one, so a small child alone is taken at the first. Large carnivores take
/// children far more readily than adults (Treves and Naughton-Treves, "Risk and opportunity for
/// humans coexisting with large carnivores", *J. Human Evolution* 36, 1999).
pub fn strikes_to_kill(size: i64) -> u8 { (((DOWN as i64 + 1) * size + 999) / 1000).clamp(1, DOWN as i64 + 1) as u8 }
/// Note 08 (`digest`): reserves are refilled from the short-term store up to this (J, at adult
/// size: about 8 kg of body fat at 37 MJ a kg, a lean forager's), at up to `DIGEST_J_H` a hour
/// (about 6 MJ a day at most; the store refills by eating, which hunger then asks for).
pub const FAT_SET: i64 = 300_000_000;
pub const DIGEST_J_H: i64 = 250_000;
/// Note 08 (`ages`): the founding age pyramid, as bands of years and the share of people in each
/// (per mille). Foragers' populations are young. The stable population of Gurven and Kaplan's
/// average-forager mortality ("Longevity among hunter-gatherers", *Population and Development
/// Review* 33, 2007, Table 2: the Siler fit, e0 30.8) growing 1 % a year has 38 % under 15 and
/// 4 % at 60–69 (6 % over 60); growing 0.5 % a year, 35 % and 5 %. Here 39 % are under 15 and 5 %
/// are 60 to 69: the young end of that, for a population at the top of its 0–1 % growth. (Until
/// 22 Dec 2026 this cited that paper's tables 1 and 3, which hold no age structure.)
pub const AGE_BANDS: [(i32, i32, i32); 7] = [(0, 5, 140), (5, 12, 190), (12, 16, 80), (16, 30, 220), (30, 45, 200), (45, 60, 120), (60, 70, 50)];
/// `ages`: the age (days) of the `j`th of `n` founders of a village: spread evenly through the
/// pyramid by its place (so every village has its shape), the exact age within the band by chance.
pub fn founding_age(seed: u64, i: u64, j: u64, n: u64) -> i32 {
    let q = ((j * 1000 + roll(seed, i, 0, 0xa9f, 1000)) / n.max(1)) as i32;
    let mut acc = 0;
    for &(lo, hi, share) in &AGE_BANDS {
        if q < acc + share { return lo * 365 + roll(seed, i, 0, 0xaa0, ((hi - lo) * 365) as u64) as i32; }
        acc += share;
    }
    60 * 365
}
/// Note 07 (`wind2`): the region's mean wind (dm/s) over the year: `WIND_MEAN.0` less
/// `WIND_MEAN.1` per mille of `summer` (about 3.3 m/s at midsummer, 5.7 m/s at midwinter), and
/// `WIND_WET` more while it rains. Inland at 50° N, mean 10 m winds are about 3–5 m/s in the
/// lowlands, more on hills and in winter, and gales are a few days a year (DWD wind climatology;
/// Met Office: inland England has under six gale days a year). The patch's exposure then scales
/// it (0.3 in a hollow to 2.2 on an open top).
pub const WIND_MEAN: (i32, i32) = (45, 12);
pub const WIND_WET: i32 = 12;
/// Note 07 (`snow`): snow wets this many per mille as much as rain.
pub const SNOW_WET: i32 = 200;
/// Note 07 (`soak2`): wading wets a body this much at most (its legs).
pub const WADE_WET: i32 = 250;
/// `fuelwet` (moisture in hundredths of a per mille): dead fuel stops burning past 30 % moisture (the moisture of extinction; fv-core's
/// `dead_fuel` cites ~25–35 % for litter and cured grass, after Rothermel 1972).
pub const WET_OUT: i32 = 30_000;
/// `fuelwet`: what rain can bring dead fuel to (250 %), and how slowly (14 h): the rain model of
/// Mandel et al. 2014 (WRF-SFIRE, arXiv 1309.0159), after Van der Kamp et al.
pub const WET_RAIN_MAX: i32 = 250_000;
pub const WET_RAIN_LAG: u64 = 14 * HOUR;
/// `fuelwet`: rain below 0.05 mm/h wets nothing; 8 mm/h sets how fast more rain wets (same model;
/// hundredths of a mm an hour).
pub const WET_RAIN_MIN100: i32 = 5;
pub const WET_RAIN_SCALE100: i32 = 800;
/// `fuelwet`: dead wood in a fire that is already going burns up to about 150 % moisture (dry
/// basis): Penn State Extension, "Characteristics of biomass as a heating fuel", gives about 60 %
/// (wet basis) as the practical most for burning. Lighting needs tinder and kindling under
/// `WET_OUT`; the fuel's water is boiled off out of the fire's heat (`drowns`).
pub const WET_BURN: i32 = 150_000;
/// `fuelwet`: timelag classes (NWCG): tinder is 1-hour fuel (under 6 mm thick), sticks for the fire
/// and wood lying in a stand 10-hour fuel (6–25 mm); a timelag is the time to go 63 % of the way
/// to the balance with the air.
pub const LAG_TINDER: u64 = HOUR;
pub const LAG_STICK: u64 = 10 * HOUR;
/// `fuelwet`: a hearth's area (m²), and the heat to boil off water (kJ/kg) and in dry wood (kJ/g,
/// as the hearth's `heat_kj`).
pub const HEARTH_M2: i64 = 1;
pub const BOIL_KJ: i64 = 2_260;
pub const WOOD_KJ: i64 = 16;
/// `wood3`: patches this green and over are woodland, and one in `WOOD3_EVERY` of them is a stand.
pub const WOOD3_VEG: u8 = 150;
pub const WOOD3_EVERY: u64 = 8;
/// `wood3`: fine woody debris is about 14 % of the litter falling in temperate forests (Bray-type
/// litter studies, e.g. Biogeochemistry, "Patterns and controls of aboveground litter inputs to
/// temperate forests"), of 4–10 t/ha/yr in all: about 1 t/ha/yr of fine dead wood, over a
/// stand's 9 ha patch, 24.7 kg a day.
pub const WOOD3_FALL_G: i32 = 24_658;
/// `wood3`: a stand holds three years' fall (scaffolding: fine wood's time to rot, not yet sourced).
pub const WOOD3_CAP: i32 = WOOD3_FALL_G * 365 * 3;
/// `fuelwet`: rain at a patch (per mille, as `rain_at`) as hundredths of a mm an hour: 1 000 is
/// 5 mm/h (Met Office: slight under 0.5 mm/h, moderate 0.5-4, heavy over 4). Under `fvweather`
/// the hour's measured rain is set this way round, with no cap (Lyneham's wettest hour, 17.7 mm).
pub fn rain_mm100(rain: i32) -> i32 { rain / 2 }
/// `fuelwet`: the moisture dead fuel comes to with the air (hundredths of a per mille, as `ExtWet`): about 8 % in clear dry
/// weather to 18 % under full cloud, cloud standing in for the humidity the lab doesn't have
/// (Simard 1968's balance: about 8 % at 40 % humidity, 16-20 % at 80-90 %; rain itself wets
/// through `wet_tick`).
pub fn wet_emc(cloud: i32) -> i32 { (80 + cloud.clamp(0, 1000) / 10) * 100 }
/// `fuelwet`: a lit hearth burning `g` g this tick of fuel at moisture `fm` goes out under rain of
/// `mm100` (hundredths of a mm an hour): the water in the fuel and the rain on `HEARTH_M2` take
/// more heat to boil off than the fire gives, or the fuel is past `WET_BURN`.
pub fn drowns(mm100: i32, g: i32, fm: i32) -> bool {
    let rain_kj = mm100 as i64 * HEARTH_M2 * BOIL_KJ / 100 / (HOUR / TICK) as i64;
    let fuel_kj = g as i64 * fm as i64 * BOIL_KJ / 100_000_000;
    fm >= WET_BURN || rain_kj + fuel_kj > g as i64 * WOOD_KJ
}
/// `fuelwet`: the odds (per mille) that lighting a hearth holding `amount` g of fuel at moisture
/// `fm` with tinder at `tm` catches; `embers` within the hour of going out need no tinder. A wet
/// body and wind count as before.
/// `fuelwet`: the outer grams of a stacked pile that rain wets (scaffolding, unsourced: a layer of
/// sticks about one deep over a pile at the hearth; note 3kk9).
pub const PILE_SKIN_G: i32 = 2_000;
/// `fuelwet`: one unlit tick of a hearth pile's skin and core. The skin is sticks in the open (the
/// 10-hour class, wetted by rain); the core follows the skin with the same lag (a named gap, dated
/// 13 Jan: no source found yet for how fast water passes into stacked wood).
pub fn pile_tick(skin: i32, core: i32, emc: i32, mm10: i32) -> (i32, i32) {
    (wet_tick(skin, emc, LAG_STICK, mm10), wet_tick(core, skin, LAG_STICK, 0))
}
/// `fuelwet`: `g` g at moisture `gm` put on a pile of `a` g (skin `sk`, core `co`): it lands on
/// the skin; what no longer fits in the skin's `PILE_SKIN_G` g goes in to the core. What burns is
/// the core first (the skin is the pile's first `PILE_SKIN_G` g, whatever is left).
pub fn pile_add(a: i32, sk: i32, co: i32, g: i32, gm: i32) -> (i32, i32) {
    let s_g = a.clamp(0, PILE_SKIN_G);
    let top = mix(s_g, sk, g, gm);
    let over = s_g + g - PILE_SKIN_G;
    if over <= 0 { return (top, co); }
    (top, mix(a - s_g, co, over, top))
}
pub fn light_odds(amount: i32, fm: i32, tm: i32, embers: bool, body_wet: i32, wind: i32) -> i32 {
    if amount < 300 || fm >= WET_BURN || (!embers && tm >= WET_OUT) { return 0; }
    let damp = if embers { fm * 300 / WET_BURN } else { tm * 900 / WET_OUT };
    let t = (damp + body_wet / 4 + wind * 3).clamp(0, 900);
    if embers { 950 - t / 3 } else { 800 - t }
}
/// `fuelwet`: moisture of `a` g at `am` mixed with `b` g at `bm`.
pub fn mix(a: i32, am: i32, b: i32, bm: i32) -> i32 { let n = a as i64 + b as i64; if n <= 0 { return bm; } ((a as i64 * am as i64 + b as i64 * bm as i64) / n) as i32 }
/// `fuelwet`: one tick of moisture `m` toward the air's balance `emc` with timelag `lag`, or under
/// rain `mm100` toward `WET_RAIN_MAX` with the rain model's lag. 1 − e^(−x) is taken as
/// x(6+x)/(6+4x+x²) (within 1 % for x ≤ 2), in thousandths.
pub fn wet_tick(m: i32, emc: i32, lag: u64, mm100: i32) -> i32 {
    let towards = |m: i32, to: i32, lag: u64, f: i64| { let gap = (to - m) as i64; let s = gap * f * TICK as i64 / 1000 / lag as i64; m + if s == 0 { gap.signum() as i32 } else { s as i32 } };
    if mm100 > WET_RAIN_MIN100 {
        let x = ((mm100 - WET_RAIN_MIN100) as i64 * 1000 / WET_RAIN_SCALE100 as i64).min(4000);
        let f = x * (6000 + x) / (6000 + 4 * x + x * x / 1000);
        towards(m, WET_RAIN_MAX, WET_RAIN_LAG, f)
    } else if m != emc { towards(m, emc, lag, 1000) } else { m }
}
/// Note 07 (`hearth2`): dead wood a wood patch gives a day (g).
pub const DEADWOOD_G: i32 = 15_000;
/// Note 07 (`kin2`): a child's new carer is found within this many metres; a carried child's
/// reserves are fed up to `KID_FAT_FULL` scaled by its size; carers keep `KID_FEED_FLOOR`.
pub const KIN_NEAR: Metres = Metres(2_000);
pub const KID_FAT_FULL: i64 = 250_000_000;
pub const KID_FEED_FLOOR: i64 = 120_000_000;
/// Note 10 (`floor2`): the floor a keeper keeps while feeding a child of 3 to 8 (J): half
/// `KID_FEED_FLOOR`, so lean keepers in late winter still share.
pub const KID_FEED_FLOOR2: i64 = 60_000_000;
/// Note 06 (`winter`): a load of nuts carried home (kJ; about 1.2 kg of nuts, 5 hours' gathering
/// at nuts' rate); dried food spoils `DRIED_SPOIL` per mille a day; herds regrow a head every
/// `WINTER_REGROW_DAYS` days in winter.
pub const NUT_LOAD: i32 = 30_000;
pub const DRIED_SPOIL: i64 = 1;
pub const WINTER_REGROW_DAYS: u32 = 3;
/// Winter for the scaffolding (`winter`): from late autumn (day 265 after the spring equinox,
/// when nuts end) to day 10 of spring.
pub fn winter_season(doy: i32) -> bool { doy >= 265 || doy < 10 }
/// Meat put into a larder in this part of the year is dried or smoked for the winter store
/// (`winter`): autumn, from day 175 until winter begins.
pub fn dried_season(doy: i32) -> bool { (175..265).contains(&doy) }
/// Does village `k` have a well (else a store filled by carrying), for `Switches::wells`?
pub fn village_well(seed: u64, mode: u8, k: usize) -> bool { match mode { 1 => true, 2 => false, _ => hash(seed, k as u64, 0, 0x3e11) % 2 == 0 } }

/// `fire2`'s tables (computed once from the cited formulas): Cheney's moisture factor φM per
/// mille for dead fuel moisture 0..40 %, at winds up to 10 km/h and above; the length-to-breadth
/// ratio per mille for 0..100 km/h, capped at 8; McArthur's slope factor exp(0.069 θ) per mille
/// for grades 0, 50, .. 1000 per mille.
pub const PHI_M_LO: [i32; 41] = [1000, 898, 806, 723, 649, 583, 523, 470, 421, 378, 340, 305, 274, 239, 205, 171, 137, 103, 68, 34, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
pub const PHI_M_HI: [i32; 41] = [1000, 898, 806, 723, 649, 583, 523, 470, 421, 378, 340, 305, 273, 251, 228, 205, 182, 159, 137, 114, 91, 68, 45, 23, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
pub const LB_PM: [i32; 101] = [1000, 1001, 1005, 1013, 1024, 1038, 1057, 1079, 1106, 1136, 1171, 1210, 1253, 1301, 1353, 1410, 1471, 1536, 1607, 1682, 1761, 1846, 1935, 2029, 2128, 2231, 2340, 2453, 2572, 2695, 2823, 2957, 3095, 3239, 3388, 3542, 3701, 3865, 4034, 4209, 4389, 4574, 4764, 4960, 5161, 5367, 5579, 5796, 6019, 6246, 6480, 6719, 6963, 7213, 7468, 7729, 7995,
    8000, 8000, 8000, 8000, 8000, 8000, 8000, 8000, 8000, 8000, 8000, 8000, 8000, 8000, 8000, 8000, 8000, 8000, 8000, 8000, 8000, 8000, 8000, 8000, 8000, 8000, 8000, 8000, 8000, 8000, 8000, 8000, 8000, 8000, 8000, 8000, 8000, 8000, 8000, 8000, 8000, 8000, 8000, 8000];
pub const SLOPE_PM: [i32; 21] = [1000, 1218, 1483, 1802, 2182, 2634, 3165, 3785, 4501, 5321, 6253, 7301, 8470, 9763, 11184, 12731, 14404, 16202, 18122, 20159, 22309];

pub fn face(seed: u64, salt: u64, i: u64) -> u32 { (hash(seed, i, 0, salt) as u32) | 1 }

/// Per mille from −1000 (midwinter) to 1000 (midsummer), a triangle wave (day 0 the spring equinox).
pub fn summer(doy: i32) -> i32 {
    let p = (doy - 91).rem_euclid(365);
    let d = p.min(365 - p);
    1000 - d * 2000 / 182
}

/// The sky at a time: the sun's height (sin, Q12) and bearing, the light level, the moon.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Sky { pub sun: i32, pub az: i32, pub level: i32, pub moon: i32 }
pub fn sky_at(t: u64, cloud: i32) -> Sky {
    let doy = ((t / DAY_S) % YEAR_D) as i64;
    let dec = 267 * sin((doy * 4096 / 365) as i32) / 4096;
    let h = ((t % DAY_S) as i64 - 43_200) * 4096 / DAY_S as i64;
    let sun = (sin(LAT) as i64 * sin(dec) as i64 / 4096 + cos(LAT) as i64 * cos(dec) as i64 / 4096 * cos(h as i32) as i64 / 4096) as i32;
    let az = (2048 + h as i32).clamp(400, 3696);
    let level = ((sun + 400) as i64 * 1000 / 4100).clamp(0, 1000) as i32 * (1000 - cloud / 2) / 1000;
    let ph = ((t / HOUR) % 709) as i64 * 4096 / 709;
    let hm = h - ph;
    let alt = (cos(LAT) as i64 * cos(hm as i32) as i64 / 4096).max(0);
    let full = (4096 - cos(ph as i32)) as i64 / 2;
    let moon = (alt * full / 4096) as i32 * (1000 - cloud) / 1000;
    Sky { sun, az, level, moon }
}

/// High ground near a point (a herd's summer range): the highest of a few seeded tries.
fn high_ground(tr: &Terrain, x: i32, y: i32, seed: u64, k: u64) -> (i32, i32) {
    let mut best = (x, y, i32::MIN);
    for j in 0..12u64 {
        let a = roll(seed, k, j, 0x4eb, 4096) as i32;
        let r = 6_000 + roll(seed, k, j, 0x4ec, 12_000) as i64;
        let (dx, dy) = fixed::along(a, r);
        let (nx, ny) = ((x as i64 + dx).clamp(PATCH as i64 * 3, (tr.w as i64 - 3) * PATCH as i64) as i32, (y as i64 + dy).clamp(PATCH as i64 * 3, (tr.h as i64 - 3) * PATCH as i64) as i32);
        let h = tr.ground(nx, ny);
        if h > best.2 && tr.water[tr.patch_of(nx, ny)] == 0 { best = (nx, ny, h); }
    }
    (best.0, best.1)
}

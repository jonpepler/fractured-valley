//! **Today's minds, through the interface.** The mind side of the stand-in world: each villager's
//! existing mind (the people layer, stage 5 to stage E, unchanged) is fed only from `sense::Feed`s
//! and answers with `sense::Do`s. This file reads nothing else of the world (a test checks that it
//! names no world module).
//!
//! **How the old minds are kept.** Today's minds read a `people::world::World`. Here that is no
//! longer the world: each villager owns one, its **scene**, holding only what its own senses have
//! delivered, placed in its own felt frame:
//!
//! - **Its own frame.** A mind's map is in felt walking time: one cell is one coarse tick's walk at
//!   its own pace (4 felt minutes, about 290 m). Where it is comes from its own walking (the body's
//!   sense of how far and which way it went) and is reset whenever a landmark it already knows is
//!   in view (piloting). Things are placed where it felt them to be.
//! - **What a thing is, is a belief.** The scene's kinds come from what is sensed of a thing
//!   (`believe`): water is water, dry cracked mud a long-dry hollow, a leafy plant "a berry
//!   bush", fur with fangs "a boar", a roofed building "a hut". People are known by face.
//! - **Its own clock.** The scene's tick is felt time lived, in 4-minute steps; the light comes
//!   from the light sensed (`api::SENSED_LIGHT`), not from a clock.
//! - **Its body** in the scene is the sensed body: thirst from water short, hunger from the
//!   short-term store, cold from the heat flow at the skin, dirt, pain, wounds.
//!
//! **Scheduling is a setting** (`Sched`): `Coarse` thinks every 4-minute tick (today's minds);
//! `Events` thinks only when a sensed change, a need, the light's part of the day, an act's end, a
//! reflex or the mind's own reflexes call for it, and at least every `MAX_GAP` ticks. Both keep the
//! danger channel's reflex (`reflex`), read at every hazard sub-step.

use super::fixed::{along, bearing, dist};
use super::sense::*;
use super::units::{dist_s, FeltSecs};
use crate::mind::{Action, Seeing, Sense};
use crate::people::api::{tod_of, Light, EVENING, SENSED_LIGHT};
use crate::people::person::Person;
use crate::people::sound::{LOW, SHOUT, SPEAK, WHISPER};
use crate::people::world::{self as pw, Bush, Deer, Kind, Thing, Utterance, World as Scene, BOAR_ID, DEER_ID};
use crate::store::Store;
use std::hash::Hash;

/// Felt seconds in one cell of a mind's map (a coarse tick's walk).
pub const CELL: i64 = 240;
/// Where home is in every mind's map (cells), and the map's size.
pub const ORIGIN: i64 = 2048;
pub const GRID: i32 = 4096;
/// In `Events`, a mind thinks at least this often (coarse ticks: an hour).
pub const MAX_GAP: u32 = 15;
/// A need that moved this much since the last think wakes the mind (stage E's interrupt).
pub const NEED_WAKE: i32 = 50;
/// Deer and boar slots in a scene.
pub const SLOTS: usize = 10;
/// Ids a mind gives things it finds itself.
pub const OWN_IDS: u32 = 100_000;
/// Felt thirst: per mille for every this many ml short (a day's loss, about 2.8 l, reads as
/// today's lab's rise of about 600 a day).
pub const THIRST_ML: i32 = 5;
/// Felt seconds of darkness before a body lies down for the night (today's world: about 40 ticks
/// after the light went).
pub const NIGHT_AFTER: u64 = 40 * CELL as u64;
/// The light level (0..1000) under which it is dark, for the night rule's `dark_since` and
/// `nightmind`'s dusk (`MentalExt27`).
pub const NIGHT_DARK: i32 = 50;
/// How far (cells) a mind expects to see in full daylight (a belief, hand-written).
pub const SIGHT_DAY: i32 = 5;

#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq, Default)]
pub enum Sched { #[default] Coarse, Events,
    /// Note 03 (12.38): a background rate of thought that is always there and follows arousal
    /// (`arousal_gap`); reflexes, the danger channel and surprises interrupt at once.
    Arousal }

/// 12.38: the gap between background thinks (coarse ticks of 4 felt minutes) at no arousal, and
/// on a route walked often; the shortest gap is one tick.
pub const CALM_GAP: u32 = 8;
pub const ROUTE_GAP: u32 = 12;
/// A place arrived at this many times is on a familiar route.
pub const FAMILIAR_TRIPS: u16 = 8;
/// Situations a think came in (measures, `MentalExt::by_sit`): calm, a pressing need, stressed or
/// aroused, a predator in view, a familiar route, an interrupt.
pub const SIT_CALM: usize = 0; pub const SIT_NEED: usize = 1; pub const SIT_STRESS: usize = 2; pub const SIT_PRED: usize = 3; pub const SIT_ROUTE: usize = 4; pub const SIT_INTERRUPT: usize = 5;
pub const SITS: [&str; 6] = ["calm", "pressing need", "stress or arousal", "predator in view", "familiar route", "interrupt"];

#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq, Default)]
pub struct BridgeCfg { pub sched: Sched, pub chores: bool,
    /// Ablations of two adaptations: no lying down after dark (`nonight`), no going into the hut
    /// when staying in its cell (`nohut`).
    pub no_night: bool, pub no_hut: bool,
    /// Note 03: **piloting by touch** (`touch`): arriving at, or using, a known place says where
    /// I am, as a landmark in view does (adaptation 2). Off: only landmarks seen arriving in view.
    pub touch: bool,
    /// Note 03, `jobs`: the chores rule only for wood-gatherers and fire-tenders.
    pub jobs: bool,
    /// Note 04 (`arousal2`, with the arousal schedule): only an act's end interrupts (not every
    /// outcome, such as each mouthful), a creature or a flame interrupts only within a tick's walk
    /// (as a person does), and arrivals the world-side rules walked to (carrying water, chores)
    /// don't make a route familiar.
    pub arousal2: bool,
    /// Note 04 (`flee2`): the heat reflex (rule 17) flees across the wind from a fire upwind (out of
    /// the head's path, towards a flank), not straight downwind.
    pub flee2: bool,
    /// Note 04 (`night2`): the night rule spares a walk only in the first hours of darkness (going
    /// home at dusk); later in the night a walking body lies down too.
    pub night2: bool,
    /// Lead note 6b8q (`debtsleep`): the body's sleep debt (`MentalExt20`). A body awake far too
    /// long falls asleep where it is, whatever the mind wants, unless fleeing or striking; it
    /// sleeps until the debt has fallen. Driven by the debt alone, never by the hour.
    pub debt_sleep: bool,
    /// Lead note bld7 (`nightmind`, 0x0174): sleep is the mind's choice. The night rule below goes;
    /// the body's sleep debt (`MentalExt20`, kept as under `debtsleep`) is the mind's `Body::debt`
    /// (`mind::Config::sleep_debt` on); the evening's drowsiness lasts until the light comes back,
    /// not until the bright sky swings east; and a walk under way stays in mind
    /// (`mind::Config::goal_context`). Design: the store's `research/mind-lab/night-in-the-mind-design.md`.
    pub night_mind: bool,
    /// Lead notes s8eh, a8rr (`restspot`, with `nightmind`): rest where I stand is felt as resting
    /// here feels (`mind::Config::rest_spot`).
    pub rest_spot: bool,
    /// Lead notes dtk7, d5wt (`nogain`): the villagers' minds weigh what came of what they go
    /// for (`mind::Config::no_gain`).
    pub no_gain: bool,
    /// Lead notes vpwn, bbun and jm61 (`relief2`, 0x0154): learning from relief over each stay at a
    /// place (`relief_learn`); the links it learns are left alone by co-activation
    /// (`mind::Config::relief_objs`).
    pub relief: bool,
    /// Lead note snpo (`reliefcl`, 0x0157): the needs `relief` learns from, a mask in `RELIEF_NEEDS`
    /// order; 0 is all of them. `reliefcl` is cold and loneliness only (`RELIEF_CL`): eating and
    /// drinking keep their own learner, the needs that had none get relief's.
    pub relief_only: u8,
    /// Lead note snpo (`foresee`, 0x0158): evening brings to mind the night a person has learnt to
    /// expect at the place they're at (`foresee`, `MentalExt22`).
    pub foresee: bool,
    /// Lead notes pd3b, kln3 (`foresee2`, 0x0166, with `foresee`): what a night at a place brings is
    /// learnt and brought to mind for every felt need, in one loop over them, not cold and loneliness
    /// only (`MentalExt25`). An expectation only, never fed back as a feeling.
    pub foresee2: bool,
    /// Lead notes 898e, f8h2 (`wayback`, 0x016a, with `foresee2`'s learning and not its cue): every
    /// option is weighed by the night it leaves me with, against staying (`mind::Nights`,
    /// `MentalExt26`). Nothing in it names home or reads a clock.
    pub wayback: bool,
    /// Lead note mqw1 (`hearthname`, 0x0153): each hearth a mind knows has a name (`hearth_kind`),
    /// so relief can credit a fire and a mind can come to think of one.
    pub hearth_name: bool,
    /// Lead notes 7c0b, lfih (`firechoice`, 0x0160): lighting a hearth is the mind's to weigh
    /// (`fire_choice`), not a rule's; the chores and tend_home rules no longer light one (they still
    /// carry wood and put it on). Only a mind that knows how to light a fire may (`MentalExt23::founder`).
    pub fire_choice: bool,
    /// Lead note 85v4 (`herewalk`): one meaning of "here" for the world and the mind. The body
    /// reports what it already stands at by the world's own test (`Feed::here`, `World::arrived`);
    /// a walk to such a thing's cell isn't offered to the mind (`Mind::here_cells`), which is
    /// offered what being there allows instead (eating, drinking, staying, sleeping); and the
    /// "staying in the hut's cell means going to the hut" step goes by the same test.
    pub here_walk: bool,
    /// Note 04 (`hunters`): the hunting practice (`hunt_practice`), a hand-written world-side rule
    /// for people with the hunter's job.
    pub hunters: bool,
    /// Note 05 (`hunters2`, with `hunters`): the hunting practice yields to the mind's own choice
    /// when hungry as well as thirsty, and takes meat only to its own village's larder.
    pub hunters2: bool,
    /// Note 05 (with `judge` or `dark`): tell the mind what its seeing can judge before it thinks
    /// (`mind::Seeing`: how far it can see now, and what in sight it can't make out).
    pub seeing: bool,
    /// Note 06 (`winter`): the autumn store (`store_food`), a hand-written practice for
    /// wood-gatherers, fire-tenders and those with no job.
    pub winter: bool,
    /// Note 06 (`rest3`): the body's hours to its nearest lethal limit go to the mind before it
    /// thinks (`mind::Mind::life_h`), and a need that close wakes a sleeper.
    pub lethal: bool,
    /// Note 07 (`soak2`): standing at water washes only when the air is comfortable (`WASH_WARM`).
    pub soak2: bool,
    /// Note 07 (`hearth2`): fire-tenders bring wood to the home hearth and keep it stocked
    /// (`tend_home`, a hand-written practice, 12.39); they leave the autumn store to others.
    pub hearth2: bool,
    /// Note 07 (`store2`): "nuts are about" goes by the last sighting that could judge a tree's
    /// nuts (`MentalExt3::nuts_seen`), and the store's goal counts what is put by for winter.
    pub store2: bool,
    /// Note 07 (`wake2`, 12.44): a need close to killing counts (wakes a sleeper, beats sleep) only
    /// if the mind knows a way to meet it that it can reach in the time left (`Mind::knows_way`).
    pub wake2: bool,
    /// Note 08 (`store3`, with `store2`; the autumn store, a hand-written practice, 12.39): what
    /// the village knows of its nut trees is shared (`MentalExt4::told`: the trees near home where
    /// anyone of the village saw nuts, or saw none, in the last `TOLD_DAYS`), and a storer goes
    /// to the nearest tree with nuts by it, not only by its own sightings; the goal is the
    /// village's (`MentalExt4::goal`, by its size); and in a village without a well, water
    /// carriers (while the hut's water store was last seen at least half full) and hunters with
    /// no herd close enough to stalk join the store (`MentalExt4::joins`).
    pub store3: bool,
    /// Note 12 (`store4`): a storer's load of nuts is `world::STORE4_LOAD` (with `store2`).
    pub store4: bool,
    /// Note 08 (`hunters3`): the hunting practice works by any daylight (`DAYLIGHT`).
    pub hunters3: bool,
    /// The walking fix (`hunters4`, the labelled hunting practice): an idle hunter with no herd
    /// in view goes out to one of the herd's grounds only in the morning (the light from the east),
    /// one ground a day in turn, and waits there; in the afternoon it rests (the mind's own act
    /// stands). A herd in view is still stalked, and meat still taken home, at any hour of
    /// daylight. Off: it walks from ground to ground all day.
    pub hunters4: bool,
    /// Note 09 (`refused`, a labelled world rule like `hearth2`'s "found bare"; with the world's
    /// `lakes3`): a walk the world refused (`Outcome::Refused`, which the mind is told of as an
    /// act's end) isn't tried again for `REFUSED_S` felt seconds: asked for again, the body stays
    /// (the walk is held back, and counted), so a mind that asks again isn't woken by a fresh
    /// refusal each tick and plans again at its own rate.
    pub refused: bool,
    /// Note 09 (`onway`, the action layer): an eat or drink the mind chooses of a thing out of the
    /// body's reach is a walk to it (as before), but it doesn't turn back a walk, or another such
    /// approach, the mind chose and the body is still on (except a drink while thirst is the
    /// greater need and the walk isn't to water). In the mind's own world a thing within a cell is
    /// eaten where one stands; here reaching it is a walk of up to a cell, and between thinks that
    /// walk changed what was near, so a mind thinking each tick could turn the body to and fro
    /// between two things and reach neither (long-sims note 09, the trace).
    pub onway: bool,
    /// Note 11 (`floor3`, the action layer): the mind stays at a place because a desperate need's
    /// source is "here" (12.37's floor: in its own or a next cell), and the source is a thing it
    /// knows there of a kind that answers that need: the body eats or drinks it, walking to it
    /// first. In the mind's world a cell is being at the thing; here the thing is up to 600 m off
    /// and, in the dark or in snow, never seen, so the body stood or slept beside it (long-sims
    /// note 10's review, finding 3). A source whose act failed or was refused isn't given again for
    /// `REFUSED_S` felt seconds. Not before the mind's own choice: only in place of a stay.
    pub floor3: bool,
    /// Note 12 (`floor4`, the action layer, after the review of note 11, findings 3 and 4): (a) the
    /// mind stays at a place because a desperate need's floor points at that place's centre, where
    /// it knows no thing of the kind (so `floor3` has nothing to give): the body walks to the
    /// centre, so the mind is at it and can judge it, instead of standing (and, at night,
    /// sleeping) 100–200 m off; (b) a walk the mind asks for on a bearing is keyed by its bearing
    /// rounded to 1/32 of a turn (`round_bearing`) when held back as refused, as the world
    /// keys its way round water; (c) while a need is desperate (`mind::DESPERATE_AT`), a walk the
    /// mind chose and the body is still on is carried on to its end rather than turned for a walk
    /// elsewhere (`hold_course`), unless it is to water and hunger has become the greater need by
    /// `COURSE_MARGIN`, or the other way round: a mind thinking every few minutes turned the body
    /// to and fro between two far places for hours.
    pub floor4: bool,
    /// Note 12 (`store5`): fire-tenders join the autumn store too, when the hearth needs nothing.
    pub store5: bool,
    /// Note 14 (`yield5`, the labelled practices, 12.39; the review of note 12, finding 1): the
    /// hunting practice, the fire-tenders' hearth, the autumn store and water carrying step aside
    /// while thirst or hunger is pressing (`HUNT_THIRST`) and nothing is in hand to deliver
    /// (meat, wood, nuts, water): the mind's act stands, whatever it is: a stay ("stay at camp",
    /// "nothing pulls", a desperate stay at a place), a walk on a bearing (a search) or a walk to a
    /// thing. Before, a pressing need protected only a walk to a thing, so starving hunters whose
    /// minds stayed were sent on to the herd grounds and starving fire-tenders to fetch wood.
    pub yield5: bool,
    /// Note 14 (`floor5`, the action layer; the review of note 12, findings 5 and 7): `floor4`'s
    /// course hold (`hold_course`) never replaces `floor4` (a)'s short walk to a place's centre;
    /// a walk on a bearing under way gives way to a walk, eat or drink to a thing the mind now
    /// asks for, and otherwise turns for the other need by `COURSE_MARGIN` as a walk to a thing
    /// does; and a walk to a cell is bound only to a thing there that stays put or doesn't move
    /// of itself (not a herd, a predator or a person), so a "walk to my spot" isn't led off after
    /// a moving herd.
    pub floor5: bool,
    /// Note 15 (`carry2`, the labelled practice of water carrying, 12.39; the review of note 14,
    /// finding 1): water in the skin goes to the village's own store, the known store nearest
    /// home in the mind's map (within `HOME_STORE` of it, as `tend_home` finds the hearth), never
    /// the store last seen closest (`Known::secs`, how far it was when last seen, not now), which
    /// could be another village's tens of kilometres off; with no such store known, the practice
    /// leaves the mind's act alone. Whether the store is low is read from that store alone, for
    /// fetching and for carriers joining the autumn store.
    pub carry2: bool,
    /// Note 15 (`shore5`, the action layer, with the world's `shore5`; the review of note 14,
    /// finding 2): `floor4`'s course hold gives way to a new eat or drink for the same need (a
    /// drink while the walk under way is to water; a meal while it is to food) whose target is
    /// nearer in the mind's map than the walk's, and so does `onway`'s; while thirst is pressing
    /// (`HUNT_THIRST`) and the greater need, a walk to a lake (the mind's, or one carried on) is a
    /// walk to drink there; and drinking or washing at a
    /// lake's place doesn't put me at that place (`touch`), since the world now does them
    /// anywhere by that lake's water. (A walk that isn't to drink still arrives only at the place:
    /// told it had arrived by water elsewhere, a mind that wasn't moved there walked on for ever.)
    pub shore5: bool,
    /// Note 16 (`fear` 1, `fearnull` 2; 12.46): cue-keyed fear, learnt by the mind's own episode
    /// replay (`fear_learn`): on a felt harm, the moving things in sight at that think and the one
    /// before (not people, not landmarks) get an empty feeling slot to danger and are put in the
    /// harm's episode, so the night's replay writes the slot as it writes any link between an
    /// episode's nodes. A flame near by is believed a thing (`FLAME_NEAR_S`). `fearnull` credits the
    /// same number of cues drawn at random from what was in sight in the last day.
    pub fear: u8,
    /// Note 16 (`bfire`, `bfasting`; 12.46): the seeded beliefs' links fade each night by the rule
    /// learnt links fade by (`mind::Mind::fade_links`); they strengthen as any link does.
    pub bfire: bool, pub bfasting: bool,
    /// Note 17 (`fast2`; 12.47): belief-fast2. The mind's disgust and guilt (`mind::Fast`, a new
    /// mind mechanism) are on, and the seeded links (`fast2_links`) fade each night as learnt links
    /// do. `fast_now`: the season percept (`sim::fast_season`, a calendar cue), set each tick by the
    /// run from the world's day of the year.
    pub fast2: bool, pub fast_now: bool,
    /// Note 18 (`fast3`; 12.48): belief-fast3 (`mind::Fast::v3`). The fasting time is a node in
    /// each mind (`MentalExt9::time`), cued by the world's landmark while `fast_now` (scaffolding)
    /// and by others seen fasting; the belief's feeling is learnt (`fast3_before`, `fast3_after`,
    /// `fast3_night`).
    pub fast3: bool,
    /// Note 19 (`fast4`; 12.48, fix A): belief-fast3 (`fast3` is on too), but a belief link is
    /// held, not faded, on any day both of its ideas were on the mind at a think (`mind::Fast::v4`),
    /// not only on days it was in the workspace out of the fasting time.
    pub fast4: bool,
    /// Decision 22.11 (`forage1`, `wild::forage`): a hungry mind walks to the food place it expects
    /// most of per felt second of walking, among places it remembers, was told of or saw others eat
    /// at, or guesses at from what it knows; it asks someone near when it knows of none, and answers
    /// when asked.
    pub forage1: bool,
    /// Decision 22.11's limits on two labelled practices. `huntcap` (with `hunters4`): an idle
    /// hunter goes only to a herd ground whose round trip from home is within `HUNT_ROUND_S`
    /// (today's, else the other), and walks towards a herd in view only within it.
    /// `woodnear` (with `hearth2`): a fire-tender fetches wood from the stand it knows with the
    /// shortest way there and home (not the one nearest where it stands), holds to a wood run until
    /// it is there, and fills its load there (`WOOD_LOAD_G`) before going home.
    pub huntcap: bool, pub woodnear: bool,
    /// Follow-ups to decision 22.11 (`research/mind-lab/forage1.md`, addendum). `wander2`: a
    /// wanderer walks to the camp it knows (the hut, by name) rather than on a bearing, so a way
    /// round water is found to the camp itself; a leg the world refused ends (the wanderer waits a
    /// day and goes on to the next camp).
    pub wander2: bool,
    /// `nuttell` (with `store3`): the village's nut trees reach a villager only by its own sightings
    /// and by tellings at the hut (`wild::teach`), not by the village's pool.
    pub nuttell: bool,
    /// `herdtell` (with `hunters`): a hunter who comes of age learns the herd's grounds from an
    /// older hunter's telling at the hut, or by seeing the herd (`wild::teach`).
    pub herdtell: bool,
    /// `teach` (with `forage1`): a child's mother tells it of her food places, one a day, at the
    /// hut (`wild::teach`); nothing of her map is copied at birth.
    pub teach: bool,
    /// The wood rule (with `hearth2`; `research/mind-lab/forage1.md`, second addendum): wood is
    /// gathered mostly near camp, picked up on the way home from other trips, and fetched on a
    /// dedicated run only when the stack is low. A fire-tender makes a wood run only while the
    /// stack it last saw is under a day of burning (`WOOD2_RUN_KG`), to a stand within `WOOD2_NEAR`
    /// of home if it knows one; any other adult walking home with hands free picks up dead wood it
    /// passes and brings it to the hearth (`wood_home`). Nobody adds to a stack last seen at three
    /// days' burning or more (`WOOD2_FULL_KG`).
    pub wood2: bool,
    /// Place words learned by being shown (`wild::words`; `research/mind-lab/place-words.md`): a
    /// newborn starts with the hut's words only; a mother names a landmark in view to her child of
    /// 1–6 years, and the child binds the word to what it sees nearest her.
    pub words2: bool,
    /// The store's order fix (with `store5`; `research/mind-lab/cold-hearths.md`): a fire-tender
    /// joins the autumn store only when the hearth needs nothing, as `store5`'s note says: the
    /// tenders' practice left its act alone this tick, and the stack it last saw is at its goal
    /// (`HEARTH_GOAL`, or `WOOD2_FULL_KG` with `wood2`). Under `store5` alone the store ran after
    /// the tenders' practice and turned its walks to wood into walks to nut trees. Nuts already in
    /// hand still go to the larder.
    pub store6: bool,
    /// Place words, corrected over showings and matched by extent (`wild::words`, with `words2`;
    /// `research/mind-lab/place-words.md`, addendum): a child keeps a small tally of the things it
    /// saw near the spot each time a word was shown, and holds the word at the one that recurs, so
    /// a wrong first binding can be replaced; and a stretch of water is matched by the run of
    /// water it sees, not by its one nearest point.
    pub words3: bool,
    /// The store recruits (with `store6`; `research/mind-lab/cold-hearths.md`, second addendum):
    /// the autumn store's shortfall (the larder last seen under the village's goal, as the store
    /// reads it) is a demand that any adult takes up ahead of its own job's practice whenever that
    /// practice's own stock is at its goal, by the rule `store6` gives the fire-tenders: the hearth
    /// stack for fire-tenders and wood-gatherers (`HEARTH_GOAL`, or `WOOD2_FULL_KG` with `wood2`),
    /// the village's water store for carriers (low under half, carrying's own test; a carrier
    /// that knows no store of its own has none to fill, and water it can't pour doesn't hold it).
    /// While its own stock is under its goal, the job's practice comes first, as before.
    /// Recruited, the store runs before the job's practice, so that practice's fetching (a wood
    /// pick-up, a skin filled at water in reach) can't turn the walk to a nut tree aside; a load
    /// with somewhere to go is delivered first; nuts in hand always go to the larder. When the
    /// store has nothing to do (the larder is at its goal, no nuts are about, too dark, a pressing
    /// need), everything is as before.
    pub store7: bool,
    /// Made places stay known when empty (`research/mind-lab/cold-hearths.md`, third addendum):
    /// a mind that has seen a thing holding water in a jar (the look of a village's water store)
    /// remembers it as a store (`MentalExt15::stores`), and the practices that look for a store
    /// (carrying, the store's carriers, `store7`'s recruiting) find it by that memory as well as
    /// by its look. An empty store looks like bare earth, so before, a drained store dropped out
    /// of its carriers' maps: nobody poured into it again, and its carriers held full skins. How
    /// full it is still comes from its last sighting. Hearths and larders keep their look when
    /// empty, and a well that runs dry has no water to give, so only the store needs this.
    pub made1: bool,
    /// The thirst fix (`harm1`, `research/mind-lab/thirst-time-to-harm.md`; with the world's
    /// `harm1` and the mind's `Config::harm1`): the felt needs go on past their old cap of 1000 as
    /// the body nears a lethal limit (`BodyState::harm`: 1000 at about 38 hours left at rest, 2000
    /// at the limit; one scale of time left for thirst, hunger and cold; at or under 1000 they mean
    /// what they did), for a need the mind knows a way to meet in the time left (as `wake2`).
    /// Every reader that weighs one need against another reads that scale: the
    /// mind's own weighing, foraging (`forage::act`), `onway`, the course hold, `shore5`. And a need
    /// past the cap (`harmed`) is close to killing: it wakes a sleeper (with `wake2`, if the mind
    /// knows a way to meet it), the labelled practices leave the mind's act alone whatever is in
    /// hand, and the night rule spares a walk at any hour.
    pub harm1: bool,
    /// The pull past the cap (`harm2`, the addendum to `research/mind-lab/thirst-time-to-harm.md`;
    /// with the world's `harm2` and the mind's `Config::harm2`; only with `harm1`): a mind with a
    /// need past its old cap (by the body, `BodyState::harm`) never stands still unless it is
    /// drinking, eating or truly can't move (`pull`). In order: (a) the place it stands at stops
    /// counting as a source when it sees none there (the mind's own, `Mind::note_empties`); (b) it
    /// goes to the nearest source of the need its map believes holding some and can reach in the
    /// walking time left (`BodyState::harm_w`); (c) knowing none, it searches as for a missing
    /// landmark (`Mind::search_point`), except hunger, which rests. Whether the need weighs past the cap is `harm1`'s test
    /// with the floors' own candidates and the walking time left (`Mind::knows_way_in`); a sleeper
    /// is woken by a need past the cap; the night rule spares the pull's walks.
    pub harm2: bool,
    /// The search held (`harm3`, the harm3 addendum to `research/mind-lab/thirst-time-to-harm.md`;
    /// only with `harm1` and `harm2`): once `harm2`'s search (c) has begun, it holds until its need
    /// falls back under the cap or the mind sees a source of it (then (b), or the mind's own walk):
    /// waypoint after waypoint by the search's own rule (`Mind::search_point`). Only drinking or
    /// eating something in reach (`NEAR_S`, in view) and a flight, strike or brace interrupt it;
    /// the mind's ordinary walks (a landmark, a forage trip, chores, the practices) don't. Under
    /// `harm2` alone the mind's walks kept the body each tick they moved it, and a walk to a
    /// landmark a cell off and the search's walk alternated: the body paced to and fro.
    pub harm3: bool,
    /// Net-return foraging (`forage2`, `research/mind-lab/walking-fixes.md` in the store; only
    /// with `forage1`): the forage layer picks the place with the most expected net return per
    /// second of the whole trip (Charnov 1976; central-place, Orians and Pearson 1979): the food
    /// it expects there, less what walking there and on home costs the body (`WALK_BURN_W` over
    /// the walk from where it stands to the place and from the place to home), over the time of
    /// that walk plus `OVERHEAD_S`; a place whose expected food doesn't pay for the walk isn't
    /// gone to. What a place is expected to give is the forage layer's own belief, as under
    /// `forage1` (remembered, told or seen, guessed). Under `forage1` it was the gross food per
    /// second of the walk there alone.
    pub forage2: bool,
    /// Net-return foraging there and back (`forage3`, the same note; only with `forage1`; in place
    /// of `forage2`'s rule when both are on): as `forage2`, but the walk is there and back to where
    /// the mind stands (twice the walk there), not there and on home.
    pub forage3: bool,
    /// Wood brought home by anyone passing it (`wood3`, the same note; with `hearth2`): any adult
    /// villager (fire-tenders too) walking home by day with a hand free or room in its load (wood
    /// under `WOOD_LOAD_G`; water, meat or nuts in hand don't stop it) picks up dead wood at a
    /// stand it knows that adds at most `WOOD2_DETOUR` to its way home and feeds it to the home
    /// hearth, while the stack it last saw is under `WOOD2_FULL_KG`; wood held with another load
    /// for home (water, meat, nuts) goes to the hearth first, wherever the walk was going, since
    /// the practices that take those home wait for free hands. A fire-tender makes a
    /// dedicated wood run only while the stack it last saw is low (under `HEARTH_GOAL`, as
    /// before) and nobody else has brought wood today, as far as it saw: the stack seen higher
    /// than when it last saw it, by more than it fed itself (`MentalExt17`).
    pub wood3: bool,
    /// WO23 (`aggr` 1, `aggrnull` 2, `aggrnorm0` 3; `wild::conflict`): contests between people,
    /// from what minds want, weighed by the contest core (`crate::conflict`), learnt from as fear,
    /// grudges, confidence and norms. 0 off.
    pub aggr: u8,
    /// The child learns the larder is open to it (`larder8`,
    /// `research/mind-lab/child-larder-and-day-stages.md` in the store; with `winter`, `store2` and
    /// `range9`): a mind that eats at its own larder (`BUSH0`) when the larder last showed it
    /// nothing to eat (what is there is kept for winter: `range9` feeds a starving child from it)
    /// holds, from that meal, that the store put by is food for it: while it holds that, the
    /// larder's stored food it sees (`store2`'s look) counts as food there for its mind (the
    /// people layer's bush). The belief comes only from being fed there (22.11), is renewed by
    /// each such meal and lapses `L8_DAYS` felt days after the last (`MentalExt18`).
    pub larder8: bool,
    /// Wanderers walk their round in day stages (`stage2`, the same note; with `wander2`): a
    /// wanderer presses on along a leg only until it has walked `STAGE_S` felt seconds since the
    /// last night (a night: `STAGE_NIGHT_S` of darkness); then it stops where it is and goes on
    /// after the next night (`MentalExt18`). Before, a leg was walked whole in one day.
    pub stage2: bool,
    /// `pilotweigh` (store `research/mind-lab/slot90-jump-trace.md`): a landmark in view moves where
    /// I believe I am towards where it says, by how sure I am of the landmark against how sure I am
    /// of my own reckoning (`MentalExt19`), instead of putting me there outright. So does arriving
    /// at a known place. Off: as before (the nearest landmark in view sets my place).
    pub pilotweigh: bool,
    /// `pilotmap` (with `pilotweigh`): the same comparison also moves the landmark's remembered
    /// place towards where I see it, by the other share, so a map settles.
    pub pilotmap: bool,
    /// `walkcell` (store `research/mind-lab/wip/larder-walk/`): a desperate walk the mind chose
    /// for a need (`Mind::walk_for`) goes to a thing it knows at the target cell of a kind that
    /// answers that need, or, knowing none there, to the cell itself; before, to any thing it knew
    /// there (a plant, for a walk to water).
    pub walkcell: bool }
/// `huntcap`: an idle hunter's walk out to a herd ground and home again is at most this long (felt
/// seconds: 3 hours, about 11–13 km).
pub const HUNT_ROUND_S: FeltSecs = FeltSecs(3 * 3600);
/// `woodnear`: a full load of wood (g), as much as a body carries.
pub const WOOD_LOAD_G: u32 = 10_000;
/// `wood2`: a day of a hearth's burning (kg: 80 g a 4-minute tick), below which a tender makes a
/// dedicated wood run; three days of it, at or above which nobody adds to the stack; and the reach
/// of "near camp" for a tender's wood run, used first (felt seconds, compared in the mind's map:
/// 1 000 felt s is about 1.15–1.35 km at a walker's pace; the units audit, A2). (Two days, or a day and a half, kept
/// hearths lit more but made tenders walk more than T3-base4: the second addendum.)
pub const WOOD2_DAY_KG: i32 = 29;
pub const WOOD2_RUN_KG: i32 = WOOD2_DAY_KG;
pub const WOOD2_FULL_KG: i32 = 3 * WOOD2_DAY_KG;
pub const WOOD2_NEAR: FeltSecs = FeltSecs(1_000);
/// `wood2`: dead wood is "passed" on the way home if going by it adds at most this much to the way
/// (felt seconds in the mind's map: about 290–340 m at a walker's pace; the units audit, A2).
pub const WOOD2_DETOUR: FeltSecs = FeltSecs(250);
/// Note 15 (`carry2`): the village's own store is the known store within this many felt seconds of
/// home in the mind's map (two cells: about 550–650 m at a walker's pace; stores stand at the hut;
/// the units audit, A2).
pub const HOME_STORE: FeltSecs = FeltSecs(2 * CELL);
/// Note 12 (`floor4`): how much more pressing (needs, 0..1000) the other need must be to turn a
/// desperate walk under way.
pub const COURSE_MARGIN: i32 = 150;

/// Note 03: jobs (seeded per person with `jobs`).
pub const JOB_NONE: u8 = 0;
pub const JOB_HUNTER: u8 = 1;
pub const JOB_WOOD: u8 = 2;
pub const JOB_FIRE: u8 = 3;
pub const JOB_CARRIER: u8 = 4;
/// Note 06 (`births`): a child, with no job until it comes of age.
pub const JOB_CHILD: u8 = 5;

/// Note 03: the mind side's added state (a job; the arousal schedule's state). An empty one
/// hashes nothing, so earlier runs keep their hashes.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MentalExt { pub job: u8,
    /// 12.38: arrivals at each place (how often I walked there), sorted by handle; thinks and
    /// felt time lived by situation (measures).
    pub trips: Vec<(Handle, u16)>, pub by_sit: [u64; 6], pub time_sit: [u64; 6],
    /// The act this mind last chose (the arousal schedule only).
    pub last_act: Act }
impl Hash for MentalExt {
    fn hash<H: std::hash::Hasher>(&self, h: &mut H) {
        if *self == MentalExt::default() { return; }
        0x3eu8.hash(h); self.job.hash(h); self.trips.hash(h); self.by_sit.hash(h); self.time_sit.hash(h); self.last_act.hash(h);
    }
}

/// Note 04: the mind side's added state for its fixes (empty, and hashing nothing, in other modes).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MentalExt2 {
    /// `arousal2`: the act now under way was put there by a world-side rule (chores, carrying,
    /// travel), not chosen by the mind.
    pub rule_act: bool,
    /// `flee2`: where the wind came from at the last feed (the reflex reads it at sub-steps).
    pub wind_from: u16, pub wind: u16,
    /// `hunters`: where a hunter knows its home herd keeps, in winter and in summer (in its map;
    /// seeded know-how), and which of them it goes to look at next.
    pub grounds: Vec<(i64, i64)>, pub ground: u8,
}
impl Hash for MentalExt2 {
    fn hash<H: std::hash::Hasher>(&self, h: &mut H) {
        if *self == MentalExt2::default() { return; }
        0x4eu8.hash(h); self.rule_act.hash(h); self.wind_from.hash(h); self.wind.hash(h); self.grounds.hash(h); self.ground.hash(h);
    }
}

/// Note 07: the mind side's added state for its fixes (empty, and hashing nothing, in other modes).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MentalExt3 {
    /// `store2`: each nut tree's nuts as last seen close enough to judge, sorted by handle.
    pub nuts_seen: Vec<(Handle, u16)>,
    /// `hearth2`: the home hearth's stack of wood (kg) as last seen close enough to judge (0 until
    /// seen), and woods found bare when I went to pick up (with the felt day).
    pub stack: i32, pub bare: Vec<(Handle, u16)>,
}
impl Hash for MentalExt3 {
    fn hash<H: std::hash::Hasher>(&self, h: &mut H) {
        if *self == MentalExt3::default() { return; }
        0x5eu8.hash(h); self.nuts_seen.hash(h); self.stack.hash(h); self.bare.hash(h);
    }
}
/// Note 08 (`store3`): the store's shared knowledge, given to each villager by the world-side
/// practice (`wild::sim`): nut trees near home that someone of the village judged in the last
/// `TOLD_DAYS` (their nuts then, and where they are in my map), sorted by handle; the village's
/// store goal (larder units); whether I join the store though my job is another's; and the
/// version of the village's knowledge this copy is of (empty, hashing nothing, in other modes).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MentalExt4 { pub told: Vec<(Handle, u16, i64, i64)>, pub goal: i32, pub joins: bool, pub ver: u32 }
impl Hash for MentalExt4 {
    fn hash<H: std::hash::Hasher>(&self, h: &mut H) {
        if *self == MentalExt4::default() { return; }
        0x6eu8.hash(h); self.told.hash(h); self.goal.hash(h); self.joins.hash(h); self.ver.hash(h);
    }
}
/// Note 09: the mind side's added state for its fixes (empty, and hashing nothing, in other
/// modes). `refused`: walks the world refused (their key, `walk_key`, and the felt time). The act
/// this layer last gave the body (for a walk on a bearing, its felt seconds left), and whether it
/// was the mind's own walk or approach (not a world-side practice's), for `onway`. `held`: a walk
/// was held back this tick (counted by the run, then cleared).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MentalExt5 { pub refused: Vec<(u64, u64)>, pub going: Act, pub mind_going: bool, pub held: bool }
impl Hash for MentalExt5 {
    fn hash<H: std::hash::Hasher>(&self, h: &mut H) {
        if *self == MentalExt5::default() { return; }
        0x7eu8.hash(h); self.refused.hash(h); self.going.hash(h); self.mind_going.hash(h); self.held.hash(h);
    }
}
/// Note 11 (`floor3`; empty, and hashing nothing, in other modes): sources the action layer gave
/// whose act failed or was refused (their handle and the felt time); the source it last gave (0:
/// none); `fired`: it gave one this tick (counted by the run, then cleared).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MentalExt6 { pub tried: Vec<(u64, u64)>, pub going: u64, pub fired: bool }
impl Hash for MentalExt6 {
    fn hash<H: std::hash::Hasher>(&self, h: &mut H) {
        if *self == MentalExt6::default() { return; }
        0x8eu8.hash(h); self.tried.hash(h); self.going.hash(h); self.fired.hash(h);
    }
}
/// Long-sims note 16 (`fear`, `fearnull`; brief 21 D1 and D2, 12.46): cue-keyed fear (empty, and
/// hashing nothing, in other modes). Measures: felt harms (a rise in pain of `HARM_RISE` or more at
/// a think), cues credited with one (`credited`), danger slots made for a cue (`formed`), each
/// credited cue node and its credits (sorted by node), and thinks that chose a flight with a cue
/// this mind has learnt to fear in sight (`flights`). `fearnull` only: what was in sight in the
/// last day (node, felt tick last seen; sorted by node), the pool its random cues are drawn from.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MentalExt7 { pub harms: u32, pub credited: u32, pub formed: u32, pub cues: Vec<(u32, u16)>, pub flights: u32, pub recent: Vec<(u32, u32)> }
impl Hash for MentalExt7 {
    fn hash<H: std::hash::Hasher>(&self, h: &mut H) {
        if *self == MentalExt7::default() { return; }
        0x9eu8.hash(h); self.harms.hash(h); self.credited.hash(h); self.formed.hash(h); self.cues.hash(h); self.flights.hash(h); self.recent.hash(h);
    }
}
/// Long-sims note 17 (`fast2`; 12.47): disgust and guilt (empty, and hashing nothing, in other
/// modes). Counts of thinks at which food in reach was weighed against disgust (`weighed`), and of
/// those: refused (`refused`), eaten with hunger outweighing it (`outweighed`), eaten because the
/// need was desperate (`desperate`); each eaten one left guilt. Each by [not by day, by day] (the
/// light's part of the day at the think). And what this body ate (kJ, a
/// measure the run writes from the world's outcomes, never read by a mind), by [out of the
/// fasting season, in it] × [not by day, by day] (by day: morning, midday or afternoon by the
/// light, as a mind tells the part of the day).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MentalExt8 { pub weighed: [u32; 2], pub refused: [u32; 2], pub outweighed: [u32; 2], pub desperate: [u32; 2], pub ate: [[u64; 2]; 2] }
impl Hash for MentalExt8 {
    fn hash<H: std::hash::Hasher>(&self, h: &mut H) {
        if *self == MentalExt8::default() { return; }
        0xa8u8.hash(h); self.weighed.hash(h); self.refused.hash(h); self.outweighed.hash(h); self.desperate.hash(h); self.ate.hash(h);
    }
}
/// Long-sims note 18 (`fast3`; 12.48): belief-fast3's state (default, and hashing nothing, in other
/// modes). In the mind's terms:
/// - `time`: the node "the fasting time" in this mind (added at founding to every mind);
/// - `held`: this person holds the belief by origin (a founder seeded with it, or born of a mother
///   who held its links), for measures;
/// - `fasting`: at the last think, food in reach was left for disgust by day (what others see:
///   someone by food, not eating it);
/// - `harmed`: a harm felt since the last night (a rise in pain of `HARM_RISE`);
/// - `used`: the belief's links (morning, midday, afternoon) used out of the fasting time today
///   (both ends in the workspace with the fasting time off the mind): they are held that night,
///   not faded (`fast3_night`); with `fast4` (note 19), those whose two ideas were both on the
///   mind at a think that day, in the fasting time or out of it;
/// - `relief`: pending, a meal eaten by day in the fasting time (its arousal, per part of the day);
/// - `seen`: pending, liked people seen eating by day in the fasting time (person node, parts of the
///   day as bits, warmth, arousal), sorted by node.
/// Measures (never read by a mind): episodes stored (`n_relief`, `n_seen`, `n_guilt`), and the
/// fasting time's activation summed over thinks (`tact`) and the thinks (`tn`), each by [out of the
/// world's fasting window, in it] × [not by day, by day], with thinks it was on the mind (`ton`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MentalExt9 { pub time: u32, pub held: bool, pub fasting: bool, pub harmed: bool, pub used: u8, pub relief: [i32; 3], pub seen: Vec<(u32, u8, i32, i32)>,
    pub n_relief: u32, pub n_seen: u32, pub n_guilt: u32, pub tact: [[u64; 2]; 2], pub tn: [[u32; 2]; 2], pub ton: [[u32; 2]; 2] }
impl Hash for MentalExt9 {
    fn hash<H: std::hash::Hasher>(&self, h: &mut H) {
        if *self == MentalExt9::default() { return; }
        0xa9u8.hash(h); self.time.hash(h); self.held.hash(h); self.fasting.hash(h); self.harmed.hash(h); self.used.hash(h); self.relief.hash(h);
        (self.seen.len() as u64).hash(h); for x in &self.seen { x.hash(h); }
        self.n_relief.hash(h); self.n_seen.hash(h); self.n_guilt.hash(h); self.tact.hash(h); self.tn.hash(h); self.ton.hash(h);
    }
}
/// Decision 22.11 (`forage1`, `wild::forage`): one food place a mind knows: its name (handle) and
/// where it is in my map (for a place only told of, where I was told: `tol` is how far off that may
/// be, felt seconds; 0 once tied to a plant I know); per season band, what my own visits gave there
/// (`own`, kJ, a running mean; `own_n` visits) and what others' word or eating there says (`soc`,
/// `soc_n` counts, the last source's face `soc_src`, and by which route `soc_by`: told or seen);
/// fruit I last saw on it and the felt day (1-based; 0 never); a felt day it can't be reached; the
/// felt day I last saw someone eat there; whether it looks like stored food (the larder).
#[derive(Clone, Debug, Default, Hash, PartialEq, Eq)]
pub struct Patch { pub h: Handle, pub x: i64, pub y: i64, pub tol: i32, pub own: [i32; 4], pub own_n: [u8; 4], pub soc: [i32; 4], pub soc_n: [u8; 4], pub soc_src: [u32; 4], pub soc_by: [u8; 4],
    pub fruit: u16, pub fruit_day: u16, pub skip_day: u16, pub soc_day: u16, pub stored: bool }
/// Decision 22.11 (`forage1`): the forage layer's state (empty, and hashing nothing, in other modes):
/// felt time the light came today (0 while dark) and went last, the last `forage::LENS` day lengths
/// (felt minutes) and the season band they give (`forage::next_band`), the food places I know (sorted by handle), the place I am walking to for food
/// (0 none) and by which route, the visit under way (place, kJ got, season band, felt day), when I
/// last asked, asks to me not yet answered (face, felt time), a mouthful's worth (kJ, as I've
/// eaten), and measures drained by the run each tick (`forage::EV_*`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MentalExt10 { pub lit: u64, pub set_at: u64, pub lens: Vec<u16>, pub band: u8, pub patches: Vec<Patch>, pub going: u64, pub route: u8, pub visit: (u64, i32, u8, u16), pub asked: u64, pub asks: Vec<(u32, u64)>, pub bite: i32, pub ev: [u32; super::forage::NEV] }
impl Hash for MentalExt10 {
    fn hash<H: std::hash::Hasher>(&self, h: &mut H) {
        if *self == MentalExt10::default() { return; }
        0xaau8.hash(h); self.lit.hash(h); self.set_at.hash(h); self.lens.hash(h); self.band.hash(h); self.patches.hash(h); self.going.hash(h); self.route.hash(h); self.visit.hash(h); self.asked.hash(h); self.asks.hash(h); self.bite.hash(h); self.ev.hash(h);
    }
}
/// The follow-ups to decision 22.11 (`wild::teach`): a nut tree's news as I have it: its name, the
/// nuts seen on it, the felt day they were seen, where it is in my map, and how I have it
/// (`teach::NUT_OWN` seen myself, `NUT_TOLD` told and not yet seen where it was said to be,
/// `NUT_CHECKED` told and found there).
#[derive(Clone, Debug, Default, Hash, PartialEq, Eq)]
pub struct NutNews { pub h: u64, pub nuts: u16, pub day: u16, pub x: i64, pub y: i64, pub src: u8 }
/// The follow-ups to decision 22.11 (`wild::teach`): the state their parts add to a mind (empty,
/// and hashing nothing, in other modes):
/// - `nuttell`: nut trees' news (sorted by name), and the news I have told, to whom (face, tree,
///   felt day seen), the latest last; the felt day the store's list was last rebuilt;
/// - `herdtell`: how I came by each herd ground (`teach::G_*`, beside `MentalExt2::grounds`), the
///   next of mine to tell, when I last asked, and asks to me not yet answered (face, felt time);
/// - `teach`: my children (face, felt day born, the next of my places to tell), and the felt day I
///   last told one;
/// - measures drained by the run each tick (`teach::T_*`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MentalExt11 { pub nuts: Vec<NutNews>, pub given: Vec<(u32, u64, u16)>, pub nut_day: u16,
    pub gsrc: Vec<u8>, pub gnext: u8, pub asked: u64, pub asks: Vec<(u32, u64)>,
    pub kids: Vec<(u32, i32, u64)>, pub taught: u16, pub told_at: u64,
    pub ev: [u32; super::teach::NT] }
impl Hash for MentalExt11 {
    fn hash<H: std::hash::Hasher>(&self, h: &mut H) {
        if *self == MentalExt11::default() { return; }
        0xabu8.hash(h); self.nuts.hash(h); self.given.hash(h); self.nut_day.hash(h); self.gsrc.hash(h); self.gnext.hash(h); self.asked.hash(h); self.asks.hash(h); self.kids.hash(h); self.taught.hash(h); self.told_at.hash(h); self.ev.hash(h);
    }
}
/// Note 18, **the world's fasting landmark (scaffolding)**: in the fasting window each think is
/// cued with the fasting time at this strength, as the light cues the part of the day (`TOD_CUE`).
/// It stands for a shared calendar sign (a moon, a day count) that the stand-in world doesn't model.
pub const TIME_CUE: i32 = crate::people::api::TOD_CUE;
/// Note 18: each other person in sight seen fasting by day (`MentalExt9::fasting`) cues the fasting
/// time by this much, up to `SHARED_MAX` people: the time is partly an agreement between people.
pub const SHARED_CUE: i32 = 150;
pub const SHARED_MAX: i32 = 3;
/// Note 18: the arousal a liked person seen eating by day adds to the pending episode (per think
/// it is seen), and a meal by day in the fasting time with no harm following (per meal), each
/// episode up to 1000; and that meal's good feeling (a meal that did no harm).
pub const SEEN_AROUSAL: i32 = 100;
pub const RELIEF_AROUSAL: i32 = 100;
pub const RELIEF_VAL: i32 = 300;

/// `fear`: a felt harm is a rise in pain of at least this much at one think (the mind's own bar
/// for storing an episode on pain, `mind::Mind::step`).
pub const HARM_RISE: i32 = 200;
/// `fear`: a flame is believed a thing of its own (the kinds table's otherwise unused moving kind,
/// `Kind::Fox`, whose concept no other link touches) only this close (felt seconds of walking:
/// 20 minutes, about 1.4 km); further off it stays unnamed, as before.
pub const FLAME_NEAR_S: FeltSecs = FeltSecs(1_200);
/// `fearnull`: a sight is "recent" for this many coarse ticks (a day).
pub const RECENT_TICKS: u32 = 360;
/// `fear` modes (`BridgeCfg::fear`).
pub const FEAR_CUE: u8 = 1;
pub const FEAR_NULL: u8 = 2;
/// `refused`: a refused walk isn't tried again for this long (felt seconds: 6 hours).
pub const REFUSED_S: u64 = 6 * 3600;
/// `onway`: a thing this close (felt seconds of walking) is within reach without a walk.
pub const NEAR_S: FeltSecs = FeltSecs(30);
/// Note 09: what a walking act is for: the thing (its handle), or a walk's bearing; 0 for an act
/// that isn't a walk.
/// Note 12 (`floor4`): `walk_key`, with a walk's bearing rounded to 1/32 of a turn.
pub fn walk_key4(a: Act, four: bool) -> u64 {
    match a { Act::Walk { bearing, .. } if four => 1 << 62 | 1 << 61 | round_bearing(bearing) as u64, _ => walk_key(a) }
}
/// Note 12 (`floor4`): a bearing (4096 to a turn) rounded to 1/32 of a turn, as the world's
/// `round_bearing` (the bridge names no world module).
pub fn round_bearing(b: u16) -> u16 { ((b as u32 + 64) / 128 % 32) as u16 }
pub fn walk_key(a: Act) -> u64 {
    match a { Act::WalkTo(h) | Act::Eat(h) | Act::Drink(h) | Act::Wash(h) | Act::PickUp(h) | Act::LightFire(h) | Act::Tend(h) | Act::Strike(h) => h.0, Act::Walk { bearing, .. } => 1 << 62 | bearing as u64, _ => 0 }
}

/// `store3`: sightings older than this many days aren't passed on.
pub const TOLD_DAYS: u32 = 20;

/// `soak2`: standing at water washes only at this air temperature or more (tenths of °C).
pub const WASH_WARM: i16 = 150;
/// `hearth2`: tenders keep the home hearth stocked to this many kg, and fetch wood within
/// `STORE_REACH` of home.
pub const HEARTH_GOAL: i32 = 40;
/// `hearth2`, `store2`: "by day" for the tenders' and storers' practices: any daylight (light
/// level, 0..1000). The older practices' 300 left an overcast winter day only an hour or two.
pub const DAYLIGHT: i32 = 100;

/// 12.38: how aroused this mind is now (0..1000) and in what situation, from its own state and
/// senses only: the mind's arousal and stress, how pressing its needs are, a creature with fangs
/// in view, and, walking to a place it has often walked to, the calm of a familiar route.
/// Returns the background gap (ticks) and the situation.
pub fn arousal_gap(v: &Villager, needs: &[i32; 6], act: Act) -> (u32, usize) {
    let m = &v.p.m;
    let stress = m.mods.arousal.max(m.mods.stress).clamp(0, 1000);
    let need = needs[..2].iter().copied().max().unwrap_or(0);
    let need_a = ((need - 500) * 2).clamp(0, 1000);
    let pred = v.mental.known.iter().any(|k| k.view && k.look.fangs);
    let (mut a, mut sit) = if pred { (1000, SIT_PRED) } else if need_a >= stress { (need_a, SIT_NEED) } else { (stress, SIT_STRESS) };
    if a < 200 { sit = SIT_CALM; }
    let route = match act { Act::WalkTo(h) => v.mental.ext.trips.binary_search_by_key(&h, |x| x.0).ok().is_some_and(|k| v.mental.ext.trips[k].1 >= FAMILIAR_TRIPS), _ => false };
    if route && sit != SIT_PRED { a /= 2; sit = SIT_ROUTE; }
    let top = if route { ROUTE_GAP } else { CALM_GAP } as i32;
    // The gap shrinks from `top` at no arousal to one tick at 700 or more.
    let gap = (top - (a.min(700) * (top - 1) / 700)).max(1) as u32;
    (gap, sit)
}

/// Something this mind has sensed: its handle, the scene's ids for it (wet and dry for water) and
/// where they sit in the scene, where in my map, what I believe it is, whether it stays put,
/// whether in view now, how it last looked and how far it felt.
#[derive(Clone, Debug, Hash, PartialEq, Eq)]
pub struct Known { pub h: Handle, pub id: u32, pub dry_id: u32, pub ti: u32, pub tj: u32, pub bi: u32, pub x: i64, pub y: i64, pub kind: u16, pub fixed: bool, pub view: bool, pub look: Look, pub secs: u32, pub slot: u8 }
pub const NO_KIND: u16 = 255;
const NONE: u32 = u32::MAX;
impl Known {
    fn new(h: Handle, x: i64, y: i64, kind: u16, fixed: bool) -> Known { Known { h, id: 0, dry_id: 0, ti: NONE, tj: NONE, bi: NONE, x, y, kind, fixed, view: false, look: Look::default(), secs: 0, slot: 0 } }
}

/// A wanderer's round (a hand-written travel layer): the camps it goes between (their places in
/// its map), where it is heading, and the felt day it sets off next.
#[derive(Clone, Debug, Hash, PartialEq, Eq, Default)]
pub struct Round { pub camps: Vec<(i64, i64)>, pub next: usize, pub leave_day: u32, pub going: bool }

/// Counts of what the mind side did (measures).
#[derive(Clone, Debug, Hash, PartialEq, Eq, Default)]
pub struct MStats { pub thinks: u64, pub skipped: u64, pub reflexes: u64, pub nights: u32, pub chores: u64, pub woken_by: [u64; 8] }

/// The mind side of one villager.
#[derive(Clone, Debug, Hash, PartialEq, Eq)]
pub struct Mental {
    /// Where I am in my map (felt seconds).
    pub me: (i64, i64),
    pub known: Vec<Known>,
    pub next_id: u32,
    /// Faces I can tell apart, and who each is.
    pub faces: Vec<(u32, u32)>,
    pub deer_slots: Vec<Handle>, pub boar_slots: Vec<Handle>,
    /// Felt seconds lived.
    pub clock: u64,
    pub last_think: u64,
    pub needs: [i32; 6],
    pub tod: u8,
    pub asleep_since: u64,
    pub cold: i32, pub lonely: i32,
    pub wake: bool,
    pub round: Option<Round>,
    pub stats: MStats,
    pub dead: bool,
    /// Felt time it last got dark (0: it's light).
    pub dark_since: u64,
    pub ext: MentalExt,
}

/// `words2` (`wild::words`): the state it adds to a mind (empty, and hashing nothing, in other
/// modes): words I showed, to whom and when (face, word, felt day), to space showings; words I
/// learned by being shown (word, the thing I bound it to, felt day); measures drained by the run
/// each tick (`words::W_*`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MentalExt12 { pub shown: Vec<(u32, u32, u16)>, pub learned: Vec<(u32, u64, u16)>, pub ev: [u32; super::words::NW] }
impl Hash for MentalExt12 {
    fn hash<H: std::hash::Hasher>(&self, h: &mut H) {
        if *self == MentalExt12::default() { return; }
        0xacu8.hash(h); self.shown.hash(h); self.learned.hash(h); self.ev.hash(h);
    }
}

/// `words3` (`wild::words`): the state it adds to a mind (empty, and hashing nothing, in other
/// modes): the fixed things in my view now and where I see them (felt from me, kept from the feed's
/// changes, sorted by handle), so a point is followed in my view rather than on my map; the tally
/// of candidate things for each word shown to me (word, thing, count: at most `words::TALLY_N` a
/// word, each at most `words::TALLY_CAP`); measures drained by the run each tick (`words::X_*`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MentalExt13 { pub view: Vec<(Handle, Felt)>, pub tally: Vec<(u32, u64, u8)>, pub ev: [u32; super::words::NX] }
impl Hash for MentalExt13 {
    fn hash<H: std::hash::Hasher>(&self, h: &mut H) {
        if *self == MentalExt13::default() { return; }
        0xadu8.hash(h); self.view.hash(h); self.tally.hash(h); self.ev.hash(h);
    }
}

/// `store7`: the ticks the store recruited me ahead of my job's practice, in all, and since the run
/// last drained them (`sim::ExtS7`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MentalExt14 { pub ticks: u32, pub ev: u32 }
impl Hash for MentalExt14 {
    fn hash<H: std::hash::Hasher>(&self, h: &mut H) {
        if *self == MentalExt14::default() { return; }
        0xaeu8.hash(h); self.ticks.hash(h); self.ev.hash(h);
    }
}

/// `made1`: the things I remember as a water store (seen holding water in a jar), sorted by
/// handle; and the ticks the water-carrying practice went to or poured into a store I knew only
/// by that memory (it looked empty), in all and since the run last drained them (`sim::ExtM1`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MentalExt15 { pub stores: Vec<Handle>, pub ticks: u32, pub ev: u32 }
impl Hash for MentalExt15 {
    fn hash<H: std::hash::Hasher>(&self, h: &mut H) {
        if *self == MentalExt15::default() { return; }
        0xafu8.hash(h); self.stores.hash(h); self.ticks.hash(h); self.ev.hash(h);
    }
}

/// `harm2`: the pull past the cap's own state (empty, and hashing nothing, in other modes): the
/// search under way for a need's object (`HarmSearch`), the walk or source this layer gave last
/// (`walk_key`, 0 none) and the sources it gave that failed or were refused lately (`walk_key`,
/// felt time; kept `REFUSED_S`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MentalExt16 { pub search: Option<HarmSearch>, pub going: u64, pub tried: Vec<(u64, u64)> }
/// `harm2`: a search for a need's object: the need (0 water, 1 food, 2 shelter), where it began
/// (a cell of my map), the tick it began, how many waypoints were tried, and the waypoint now.
#[derive(Clone, Copy, Debug, Default, Hash, PartialEq, Eq)]
pub struct HarmSearch { pub need: u8, pub x: i32, pub y: i32, pub since: u32, pub n: u32, pub wp: (i32, i32) }
impl Hash for MentalExt16 {
    fn hash<H: std::hash::Hasher>(&self, h: &mut H) {
        if *self == MentalExt16::default() { return; }
        0xc0u8.hash(h); self.search.hash(h); self.going.hash(h); self.tried.hash(h);
    }
}

/// `wood3`: what a mind saw of its home hearth's stack that others brought (empty, and hashing
/// nothing, in other modes): whether it has seen the stack yet, the wood (g) it fed the hearth
/// itself since it last saw the stack, and the felt day (1-based; 0 never) it last saw the stack
/// higher than its own feeding explains; and measures (`W3_*`, drained by the run each tick, never
/// read by a mind).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MentalExt17 { pub seen: bool, pub own_g: u32, pub brought: u16, pub ev: [u32; W3_N] }
impl Hash for MentalExt17 {
    fn hash<H: std::hash::Hasher>(&self, h: &mut H) {
        if *self == MentalExt17::default() { return; }
        0xc1u8.hash(h); self.seen.hash(h); self.own_g.hash(h); self.brought.hash(h); self.ev.hash(h);
    }
}
/// `MentalExt17::ev`: wood fed to the home hearth (g) by job (`JOB_*`, 0..=5), wood picked up by a
/// passer (g: `wood_home`'s pick-ups, by anyone), the fire-tenders' dedicated wood runs begun, and
/// the ticks a tender's run was held back because others brought wood today.
pub const W3_FED: usize = 0;
pub const W3_PASSED: usize = 6;
pub const W3_RUNS: usize = 7;
pub const W3_HELD: usize = 8;
pub const W3_N: usize = 9;
/// `wood3`: a stack seen higher than my own feeding explains by more than this (g; the stack is
/// seen to the kg) was added to by someone else.
pub const W3_MARGIN_G: i64 = 1_000;

/// `larder8` and `stage2` (one slot for the two; empty, and hashing nothing, in other modes):
/// `larder8`'s belief, the felt day (1-based; 0 none held) I last ate at my own larder when it
/// had shown me nothing to eat (from the store kept for winter); `stage2`'s day stage, the felt
/// seconds walked since the last night and whether today's stage was stopped short of the camp;
/// and their measures (`L8_*`, `S2_*`, drained by the run each tick, never read by a mind).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MentalExt18 { pub fed_day: u16, pub l8: [u32; L8_N], pub walked: u32, pub stopped: bool, pub s2: [u32; S2_N] }
impl Hash for MentalExt18 {
    fn hash<H: std::hash::Hasher>(&self, h: &mut H) {
        if *self == MentalExt18::default() { return; }
        0xc2u8.hash(h); self.fed_day.hash(h); self.l8.hash(h); self.walked.hash(h); self.stopped.hash(h); self.s2.hash(h);
    }
}
/// `pilotweigh` / `pilotmap` (store `research/mind-lab/slot90-jump-trace.md`): how sure this mind
/// is of where it is and of where each landmark is, as a spread in felt seconds (one standard
/// deviation, per axis). Kept only by what the mind itself knows: how far it has walked since a fix,
/// how far off a landmark was when it placed it, and whether it learned the place by founding or
/// hearsay. Never its true error. `me`: my own spread (0: not yet set). `lm`: by landmark handle,
/// sorted; a landmark not listed has `PW_FAR` (known from founding, a far sighting or hearsay).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MentalExt19 { pub me: u32, pub lm: Vec<(Handle, u32)> }
/// `debtsleep`: the body's sleep debt, the homeostatic process S of the two-process model (Borbély
/// 1982, Human Neurobiology 1: 195-204; Daan, Beersma & Borbély 1984, Am J Physiol 246:
/// R161-R183), per million: it rises towards 1 while awake and falls towards 0 asleep, each
/// exponentially. `forced`: the body fell asleep on its debt and has not yet slept it down; `n`:
/// times it did (a count kept with the state). Kept by the bridge for the body, read by no mind.
/// Default (hashing nothing) in other modes.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MentalExt20 { pub s: i32, pub forced: bool, pub n: u32 }
impl Hash for MentalExt20 {
    fn hash<H: std::hash::Hasher>(&self, h: &mut H) {
        if *self == MentalExt20::default() { return; }
        0x014du16.hash(h); self.s.hash(h); self.forced.hash(h); self.n.hash(h);
    }
}
/// `MentalExt20`: S's time constants (seconds): 18.2 h rising while awake, 4.2 h falling asleep
/// (Daan, Beersma & Borbély 1984, the fitted values).
pub const DEBT_RISE_S: i64 = 65_520;
pub const DEBT_FALL_S: i64 = 15_120;
/// `MentalExt20`: the debt (per million) at which the body falls asleep against its will, and
/// the debt it must sleep down to before it can wake. From a night's sleep (S about 0.1), S passes
/// 0.85 after about 33 h awake; after a night of total sleep loss people fall asleep within a
/// minute or two whenever allowed (Carskadon & Dement 1979, Percept Mot Skills 48: 495-506), so
/// sleep against the will is placed past one sleepless night. 0.3 is reached after about 4.5 h of
/// sleep from 0.85, a short recovery sleep. Both [U] (judgments, not fitted).
pub const DEBT_FORCE: i32 = 850_000;
pub const DEBT_WAKE: i32 = 300_000;
/// Process S itself, the one law for people and animals: the debt (per million) after `secs` more
/// awake or asleep, with the body's own time constants `rise_s` (awake) and `fall_s` (asleep).
pub fn debt_after(s: i32, asleep: bool, secs: i64, rise_s: i64, fall_s: i64) -> i32 {
    let s = s as i64;
    let s = if asleep { s - s * secs / fall_s } else { s + (1_000_000 - s) * secs / rise_s };
    s.clamp(0, 1_000_000) as i32
}
/// `debtsleep`: one feed of the body's debt, over the `secs` the feed covers.
pub fn debt_feel(e: &mut MentalExt20, asleep: bool, secs: i64) {
    e.s = debt_after(e.s, asleep, secs, DEBT_RISE_S, DEBT_FALL_S);
    if !e.forced && e.s >= DEBT_FORCE { e.forced = true; e.n += 1; }
    if e.forced && e.s < DEBT_WAKE { e.forced = false; }
}
/// `nightmind`: the body clock, process C of the two-process model, entrained to the dusk the
/// body sees. `dusk`: the mind's clock (felt seconds) when the light last fell below
/// `NIGHT_DARK` (`i64::MIN` before it ever has); `dark`: whether it is under it now. Default
/// (hashing nothing) in other modes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MentalExt27 { pub dusk: i64, pub dark: bool }
impl Default for MentalExt27 { fn default() -> Self { MentalExt27 { dusk: i64::MIN, dark: false } } }
impl Hash for MentalExt27 {
    fn hash<H: std::hash::Hasher>(&self, h: &mut H) {
        if *self == MentalExt27::default() { return; }
        0x0177u16.hash(h); self.dusk.hash(h); self.dark.hash(h);
    }
}
/// `MentalExt27`: the two-process model's thresholds on the debt S (per mille): sleep comes when S
/// reaches the upper, about `CLOCK_H`, and ends when it has fallen to the lower, about `CLOCK_L`,
/// both moving with the hour by `CLOCK_A` either way (Daan, Beersma & Borbely 1984, fitted to
/// young adults' sleep; the values as given in Borbely et al. 2016, J Sleep Res 25: 131-143,
/// fig. 2). With `DEBT_RISE_S` and `DEBT_FALL_S` they give a sleep of about 7.9 h a night, inside
/// the 6.9-8.5 h foragers spend in their sleep period (Yetish et al. 2015, Curr Biol 25:
/// 2862-2868).
pub const CLOCK_H: i32 = 670;
pub const CLOCK_L: i32 = 170;
pub const CLOCK_A: i32 = 120;
/// `MentalExt27`: how long (seconds) before the dusk seen the thresholds are highest: placed so
/// that sleep comes about 3.3 h after dusk, as in foragers (Yetish et al. 2015: onset 3.3 h after
/// sunset on average). [F] (fitted to that onset by the model above, not a free choice).
pub const CLOCK_PEAK_BEFORE_DUSK: i64 = 15_000;
/// `nightmind`: one feed of the body clock: a dusk seen sets it.
pub fn clock_feel(e: &mut MentalExt27, clock: u64, level: i32) {
    let dark = level < NIGHT_DARK;
    if dark && !e.dark { e.dusk = clock as i64; }
    e.dark = dark;
}
/// `nightmind`: the thresholds (upper, lower; per mille) at mind clock `clock`; their means
/// before any dusk has been seen.
pub fn clock_thresholds(e: &MentalExt27, clock: u64) -> (i32, i32) {
    if e.dusk == i64::MIN { return (CLOCK_H, CLOCK_L); }
    let day = 86_400i64;
    let p = (clock as i64 - e.dusk + CLOCK_PEAK_BEFORE_DUSK).rem_euclid(day);
    let c = super::fixed::cos((p * 4096 / day) as i32);
    let m = CLOCK_A * c / 4096;
    (CLOCK_H + m, CLOCK_L + m)
}
/// `nightmind`: the drowsiness the mind feels by the clock (`Body::drowsy`), for a debt of `s`
/// (per mille). It is placed so that the mind's fatigue (`S + drowsy - DEBT_DROWSY_MID`) is
/// `WAKE_AT` at the lower threshold and `NAP_AT` at the upper, so the mind's own rules rest and
/// wake where the model does. Above the upper threshold it rises to 1000 at `DEBT_FORCE`, where
/// the body sleeps against its will, moved with the hour by the clock as the thresholds are (sleep
/// comes on fastest in the small hours: Carskadon & Dement 1979): before, it rose one for one with the debt, and a hungry
/// person deep in debt (S 0.78) felt tiredness of about 600, so eating won and they stayed up all
/// night (seed 1, April: 18 nights).
pub fn clock_drowsy(e: &MentalExt27, clock: u64, s: i32) -> i32 { levels_drowsy(clock_thresholds(e, clock), s) }
/// `clock_drowsy` for given thresholds (upper, lower; per mille), whatever moved them with the hour.
pub fn levels_drowsy((h, l): (i32, i32), s: i32) -> i32 {
    use crate::mind::{DEBT_DROWSY_MID, NAP_AT, WAKE_AT};
    // (The debt that takes a body against its will moves with the hour as the thresholds do.)
    let force = DEBT_FORCE / 1000 + h - CLOCK_H;
    let f = if s >= h { NAP_AT + (1000 - NAP_AT) * (s - h) / (force - h).max(1) } else { WAKE_AT + (NAP_AT - WAKE_AT) * (s - l) / (h - l) };
    f.clamp(0, 1000) - s + DEBT_DROWSY_MID
}
/// `nightmind`: a founding mind's clock and debt, as three days of the model's own sleeping and
/// waking under the light before it leave them: `level(dt)`, the clear sky's light `dt` seconds
/// from the founding (`dt <= 0`). The mind's clock is 0 at the founding, so the dusk is before it.
pub fn clock_preset(level: impl Fn(i64) -> i32) -> (MentalExt20, MentalExt27) {
    let (span, step) = (3 * 86_400i64, CELL as i64);
    let (mut e20, mut e27, mut asleep) = (MentalExt20::default(), MentalExt27::default(), false);
    let mut t = 0i64;
    while t <= span {
        debt_feel(&mut e20, asleep, step);
        clock_feel(&mut e27, t as u64, level(t - span));
        let (h, l) = clock_thresholds(&e27, t as u64);
        let s = e20.s / 1000;
        if asleep && s <= l { asleep = false; } else if !asleep && s >= h { asleep = true; }
        t += step;
    }
    if e27.dusk != i64::MIN { e27.dusk -= t - step; }
    (MentalExt20 { s: e20.s, forced: false, n: 0 }, e27)
}
impl Hash for MentalExt19 {
    fn hash<H: std::hash::Hasher>(&self, h: &mut H) {
        if *self == MentalExt19::default() { return; }
        0x0142u16.hash(h); self.me.hash(h); self.lm.hash(h);
    }
}
/// `MentalExt19`: a landmark's spread when known only from founding, a far sighting or hearsay: two
/// cells, the founding paces' error (`Founding::pacing`). [U]
pub const PW_FAR: u32 = 2 * CELL as u32;
/// My spread at founding, at my own camp: half a cell. [U]
pub const PW_START: u32 = CELL as u32 / 2;
/// Walking without a fix, my spread grows by this share (per mille) of the felt seconds walked, and
/// a sighting's range is off by the same share of its felt seconds: people's path integration and
/// distance judgements err by roughly a tenth of the distance. [U: order of magnitude only; no
/// study read at source for this number]
pub const PW_DRIFT_PM: i64 = 100;
/// Arriving at, or eating or drinking at, a known place: I am within its own extent, a quarter cell. [U]
pub const PW_TOUCH: i64 = CELL / 4;

/// `MentalExt18::l8`: beliefs begun (a meal from the kept store with none held), renewed (one
/// while held), lapsed, and ticks one was held.
pub const L8_FORMED: usize = 0;
pub const L8_RENEWED: usize = 1;
pub const L8_LAPSED: usize = 2;
pub const L8_HELD: usize = 3;
pub const L8_N: usize = 4;
/// `larder8`: the belief is held this many felt days after the last meal that taught it (as a
/// place found bare is a guess again after `forage::RECHECK_DAYS`).
pub const L8_DAYS: u32 = 5;
/// `MentalExt18::s2`: day stages stopped short of the camp (the leg goes on after a night from
/// where it stopped).
pub const S2_STOPS: usize = 0;
pub const S2_N: usize = 1;
/// `stage2`: a day's stage is this much walking (felt seconds at the body's own pace: 4 hours,
/// about 17–19 km at a wanderer's 1.2–1.3 m/s), the upper end of foragers' day ranges.
pub const STAGE_S: u32 = 4 * 3600;
/// `stage2`: this long dark (felt seconds) is a night, which ends a day's stage.
pub const STAGE_NIGHT_S: u64 = 3 * 3600;

/// A villager: its mind (the people layer), its scene and its senses' bookkeeping.
#[derive(Clone, Debug)]
pub struct Villager { pub p: Person, pub scene: Scene, pub mental: Mental,
    /// Note 04's added state (`MentalExt2`).
    pub ext2: MentalExt2,
    /// Note 07's added state (`MentalExt3`).
    pub ext3: MentalExt3,
    /// Note 08's added state (`MentalExt4`).
    pub ext4: MentalExt4,
    /// Note 09's added state (`MentalExt5`).
    pub ext5: MentalExt5,
    /// Note 11's added state (`MentalExt6`).
    pub ext6: MentalExt6,
    /// Note 16's added state (`MentalExt7`: cue-keyed fear).
    pub ext7: MentalExt7,
    /// Note 17's added state (`MentalExt8`: disgust and guilt).
    pub ext8: MentalExt8,
    /// Note 18's added state (`MentalExt9`: belief-fast3).
    pub ext9: MentalExt9,
    /// Decision 22.11's added state (`MentalExt10`: `forage1`).
    pub ext10: MentalExt10,
    /// The follow-ups to decision 22.11 (`MentalExt11`: `nuttell`, `herdtell`, `teach`).
    pub ext11: MentalExt11,
    /// Place words by showing (`MentalExt12`: `words2`).
    pub ext12: MentalExt12,
    /// Place words corrected over showings (`MentalExt13`: `words3`).
    pub ext13: MentalExt13,
    /// `store7`'s measures (`MentalExt14`).
    pub ext14: MentalExt14,
    /// `made1`'s memory of stores and its measures (`MentalExt15`).
    pub ext15: MentalExt15,
    pub ext16: MentalExt16,
    /// `wood3`'s view of the hearth and its measures (`MentalExt17`).
    pub ext17: MentalExt17,
    /// `larder8`'s belief, `stage2`'s day stage, and their measures (`MentalExt18`).
    pub ext18: MentalExt18,
    /// `pilotweigh`'s spreads (`MentalExt19`; empty, hashing nothing, in other modes).
    pub ext19: MentalExt19,
    /// `debtsleep`'s sleep debt (`MentalExt20`; default, hashing nothing, in other modes).
    pub ext20: MentalExt20,
    /// `relief2`'s stay under way (`MentalExt21`; default, hashing nothing, in other modes).
    pub ext21: MentalExt21,
    /// `foresee`'s nights (`MentalExt22`; default, hashing nothing, in other modes).
    pub ext22: MentalExt22,
    pub ext23: MentalExt23,
    pub ext24: MentalExt24,
    pub ext25: MentalExt25,
    /// `wayback`'s light, margin and unknown nights (`MentalExt26`; default, hashing nothing, in
    /// other modes).
    pub ext26: MentalExt26,
    /// `nightmind`'s body clock (`MentalExt27`; default, hashing nothing, in other modes).
    pub ext27: MentalExt27,
    /// A wanderer's legs that ended at their camp this tick, a measure only (never saved or
    /// hashed; taken each tick into `walks::Walks`, in every mode).
    pub wl: u32,
    /// `harm2`'s counts, a measure only (never saved or hashed; taken each tick into
    /// `walks::Walks`): `PM_STARTS` searches begun, `PM_SEARCH` thinks given a search walk,
    /// `PM_HELD` of them (`harm3`) in place of an act `harm2` would have let stand (a moving walk,
    /// a practice's act), `PM_ATE` thinks a held search let a drink or meal in reach go first.
    pub pm: [u32; 4],
    /// WO23's added state (`aggr`: `wild::conflict::MentalExtAggr`).
    pub ext_aggr: super::conflict::MentalExtAggr }
/// `Villager::pm`'s counts.
pub const PM_STARTS: usize = 0;
pub const PM_SEARCH: usize = 1;
pub const PM_HELD: usize = 2;
pub const PM_ATE: usize = 3;

pub fn cell(v: i64) -> i32 { (v + CELL / 2).div_euclid(CELL) as i32 }
pub(crate) fn offset(f: Felt) -> (i64, i64) { along(f.bearing as i32, f.secs as i64) }

/// What a sensed thing is believed to be (a kind index of the people species), or none.
pub fn believe(l: &Look) -> u16 {
    let k = match l.stuff {
        Stuff::Water => Kind::Water,
        Stuff::Earth if l.water.is_some() => if l.cracked { Kind::DryOld } else { Kind::DryFresh },
        Stuff::Stone if l.size >= 3 => Kind::Rock,
        Stuff::Wood => Kind::Oak,
        Stuff::Ash if l.size >= 4 => Kind::Oak,
        Stuff::Ash | Stuff::Leaf | Stuff::Meat => Kind::Berry,
        Stuff::Built => Kind::Hut,
        Stuff::Fur => if l.fangs { Kind::Boar } else { Kind::Deer },
        _ => return NO_KIND,
    };
    k.k()
}
/// Note 16 (`fear`): the kind a flame near by is believed to be: the kinds table's moving kind that
/// nothing else in this world is believed to be (`Kind::Fox`, "an animal"; not a creature, not a
/// landmark, edible to nobody). Its concept starts with no link to danger: only harm teaches it.
pub fn flame_kind() -> u16 { Kind::Fox.k() }
/// Lead note mqw1 (`hearthname`, 0x0153): the kind a hearth is believed to be, so that a mind
/// names each hearth it knows (before, a hearth had no kind and `Known::id` 0). It is the kinds
/// table's landmark that nothing else in this world is believed to be (`Kind::Windmill`, "a
/// landmark": not a creature, edible to nobody), so no earlier kind table changes.
pub fn hearth_kind() -> u16 { Kind::Windmill.k() }
/// Does it stay put (a place, not a creature)?
pub(crate) fn fixed(l: &Look) -> bool { !matches!(l.stuff, Stuff::Skin | Stuff::Fur | Stuff::Flame) }
/// A hearth, as sensed: a small stone ring that glows or smokes, or once did.
fn hearthlike(l: &Look) -> bool { l.stuff == Stuff::Stone && l.size <= 1 }

impl Mental {
    pub fn new(faces: Vec<(u32, u32)>) -> Mental {
        let mut faces = faces; faces.sort_unstable();
        Mental { me: (ORIGIN * CELL, ORIGIN * CELL), known: vec![], next_id: OWN_IDS, faces, deer_slots: vec![], boar_slots: vec![], clock: 0, last_think: 0, needs: [0; 6], tod: 0,
            asleep_since: 0, cold: 0, lonely: 0, wake: false, round: None, stats: MStats::default(), dead: false, dark_since: 0, ext: MentalExt::default() }
    }
    pub fn tick(&self) -> u32 { (self.clock / CELL as u64) as u32 }
    pub(crate) fn find(&self, h: Handle) -> Option<usize> { self.known.binary_search_by_key(&h, |k| k.h).ok() }
    fn by_id(&self, id: u32) -> Option<usize> { self.known.iter().position(|k| k.id == id || (k.dry_id == id && id != 0)) }
    fn who(&self, face: u32) -> Option<usize> { self.faces.binary_search_by_key(&face, |f| f.0).ok().map(|k| self.faces[k].1 as usize) }
    /// Add something known from founding (its handle, its scene id, where in my map, what it is).
    pub fn found(&mut self, h: Handle, id: u32, x: i64, y: i64, kind: u16, ti: u32, bi: u32) {
        match self.known.binary_search_by_key(&h, |k| k.h) {
            Ok(_) => {}
            Err(k) => { let mut kn = Known::new(h, x, y, kind, true); kn.id = id; kn.ti = ti; kn.bi = bi; self.known.insert(k, kn) }
        }
    }
}

/// Note 15 (`shore5`): a lake's look (water, size 4 or more: a lake, or a river's reach, which
/// this also leaves out; both are drunk from along their banks).
fn lakelike(l: &Look) -> bool { l.stuff == Stuff::Water && l.size >= 4 }

/// Why a mind was woken (measures, `MStats::woken_by`).
pub const W_SEEN: usize = 0; pub const W_HEARD: usize = 1; pub const W_NEED: usize = 2; pub const W_LIGHT: usize = 3; pub const W_DONE: usize = 4; pub const W_REFLEX: usize = 5; pub const W_GAP: usize = 6; pub const W_MIND: usize = 7;

/// Take in a feed: update my map and my scene. Returns why I should think now (`None`: nothing
/// calls for it), for the `Events` schedule.
pub fn take_in(v: &mut Villager, f: &Feed) -> Option<usize> { take_in_with(v, f, false, false, false) }
/// 12.38: count arrivals at places (familiar routes), for the arousal schedule.
/// `MentalExt19`: a landmark's spread.
fn pw_get(px: &MentalExt19, h: Handle) -> u32 { px.lm.binary_search_by_key(&h, |x| x.0).map_or(PW_FAR, |k| px.lm[k].1) }
fn pw_set(px: &mut MentalExt19, h: Handle, sp: u32) { match px.lm.binary_search_by_key(&h, |x| x.0) { Ok(k) => px.lm[k].1 = sp, Err(k) => px.lm.insert(k, (h, sp)) } }
/// `pilotweigh`: a fix from landmark `k`, seen at offset (dx, dy) with range spread `ro`. The gap
/// between where it says I am and where I believe I am is shared by our spreads: I move by my share
/// (my variance over the sum), and with `map` the landmark moves the other way by its share; each
/// spread shrinks as two estimates combined do. (The same weighing on each axis.)
fn pw_fix(m: &mut Mental, px: &mut MentalExt19, k: usize, dx: i64, dy: i64, ro: i64, map: bool) {
    let h = m.known[k].h;
    let (vm, vl, vo) = ((px.me as i64).pow(2), (pw_get(px, h) as i64).pow(2), ro * ro);
    let sum = (vm + vl + vo).max(1);
    let (gx, gy) = (m.known[k].x - dx - m.me.0, m.known[k].y - dy - m.me.1);
    m.me.0 += gx * vm / sum; m.me.1 += gy * vm / sum;
    px.me = super::fixed::isqrt((vm * (vl + vo) / sum) as u64) as u32;
    if map {
        m.known[k].x -= gx * vl / sum; m.known[k].y -= gy * vl / sum;
        pw_set(px, h, super::fixed::isqrt((vl * (vm + vo) / sum) as u64) as u32);
    }
}
fn count_trips(v: &mut Villager, f: &Feed) {
    for o in &f.outcomes {
        if let Outcome::Arrived(h) = *o {
            let t = &mut v.mental.ext.trips;
            match t.binary_search_by_key(&h, |x| x.0) { Ok(k) => t[k].1 = t[k].1.saturating_add(1), Err(k) => t.insert(k, (h, 1)) }
        }
    }
}
/// (`shore5`, note 15: drinking or washing at a lake's place doesn't put me there unless I see it
/// within reach: the world does them anywhere by that lake's water.)
/// (`flames`, note 16's `fear`: a flame within `FLAME_NEAR_S` is believed a thing, `flame_kind`.)
pub fn take_in_with(v: &mut Villager, f: &Feed, touch: bool, shore5: bool, flames: bool) -> Option<usize> { take_in_pw(v, f, touch, shore5, flames, None, false) }
/// `take_in_with`, with `pilotweigh` (`Some(pilotmap)`).
pub fn take_in_pw(v: &mut Villager, f: &Feed, touch: bool, shore5: bool, flames: bool, pw: Option<bool>, hearths: bool) -> Option<usize> {
    // (`hearthname`: a hearth is believed a thing of its own, `hearth_kind`, and so has a name.)
    let believe = |l: &Look| if hearths && hearthlike(l) { hearth_kind() } else { believe(l) };
    let i = v.p.i;
    let px = &mut v.ext19;
    let m = &mut v.mental;
    m.clock += f.felt_secs as u64;
    let tick = m.tick();
    // Dead reckoning, then piloting: the nearest landmark I already know, in view, says where I am.
    let (wx, wy) = offset(f.body.walked);
    m.me.0 += wx; m.me.1 += wy;
    // (`pilotweigh`: walking without a fix, my spread grows with the felt seconds walked.)
    if pw.is_some() {
        if px.me == 0 { px.me = PW_START; }
        px.me = px.me.saturating_add((f.body.walked.secs as i64 * PW_DRIFT_PM / 1000) as u32);
        for e in &f.events {
            let (h, at) = match e { Sensed::Appeared { h, at, .. } | Sensed::Moved { h, at } => (*h, *at), _ => continue };
            let Some(k) = m.find(h) else { continue };
            if !m.known[k].fixed || m.known[k].kind == NO_KIND { continue; }
            let (dx, dy) = offset(at);
            pw_fix(m, px, k, dx, dy, at.secs as i64 * PW_DRIFT_PM / 1000, pw == Some(true));
        }
        if touch {
            for o in &f.outcomes {
                let h = match *o { Outcome::Arrived(h) | Outcome::Ate { h, .. } | Outcome::Drank { h, .. } | Outcome::Washed(h) | Outcome::Got { h, .. } | Outcome::Fed { h, .. } => h, _ => continue };
                let at_lake = shore5 && matches!(*o, Outcome::Drank { .. } | Outcome::Washed(_));
                if let Some(k) = m.find(h) { let kn = &m.known[k]; if kn.fixed && kn.kind != NO_KIND && !(at_lake && lakelike(&kn.look) && !(kn.view && FeltSecs(kn.secs as i64) <= NEAR_S)) { pw_fix(m, px, k, 0, 0, PW_TOUCH, pw == Some(true)); } }
            }
        }
    }
    let mut best: Option<(u32, i64, i64)> = None;
    for e in &f.events {
        let (h, at) = match e { Sensed::Appeared { h, at, .. } | Sensed::Moved { h, at } => (*h, *at), _ => continue };
        let Some(k) = m.find(h) else { continue };
        let kn = &m.known[k];
        if !kn.fixed || kn.kind == NO_KIND { continue; }
        let (dx, dy) = offset(at);
        if best.is_none_or(|b| at.secs < b.0) { best = Some((at.secs, kn.x - dx, kn.y - dy)); }
    }
    if let Some((_, x, y)) = best { if pw.is_none() { m.me = (x, y); } }
    if touch && pw.is_none() {
        // Arriving at a known place, or eating, drinking or washing at it: I am there.
        for o in &f.outcomes {
            let h = match *o { Outcome::Arrived(h) | Outcome::Ate { h, .. } | Outcome::Drank { h, .. } | Outcome::Washed(h) | Outcome::Got { h, .. } | Outcome::Fed { h, .. } => h, _ => continue };
            let at_lake = shore5 && matches!(*o, Outcome::Drank { .. } | Outcome::Washed(_));
            if let Some(k) = m.find(h) { let kn = &m.known[k]; if kn.fixed && kn.kind != NO_KIND && !(at_lake && lakelike(&kn.look) && !(kn.view && FeltSecs(kn.secs as i64) <= NEAR_S)) { m.me = (kn.x, kn.y); } }
        }
    }
    let me = m.me;
    let mut why: Option<usize> = None;
    let call = |w: usize, why: &mut Option<usize>| { if why.is_none() { *why = Some(w); } };
    let mut heard: Vec<Utterance> = vec![];
    let mut touched: Vec<Handle> = vec![];
    for e in &f.events {
        match e {
            Sensed::Appeared { h, at, look } => {
                let (dx, dy) = offset(*at);
                let kind = if flames && look.stuff == Stuff::Flame && FeltSecs(at.secs as i64) <= FLAME_NEAR_S { flame_kind() } else { believe(look) };
                let fx = fixed(look);
                let k = match m.known.binary_search_by_key(h, |k| k.h) { Ok(k) => k, Err(k) => {
                    m.known.insert(k, Known::new(*h, me.0 + dx, me.1 + dy, kind, fx));
                    // (`pilotweigh`: a landmark I place myself is as sure as I am, plus its range.)
                    if pw.is_some() && fx { let r = at.secs as i64 * PW_DRIFT_PM / 1000; let sp = super::fixed::isqrt((px.me as i64).pow(2) as u64 + (r * r) as u64) as u32; pw_set(px, *h, sp); }
                    k } };
                let kn = &mut m.known[k];
                if !fx { kn.x = me.0 + dx; kn.y = me.1 + dy; }
                if kind != NO_KIND { kn.kind = kind; }
                kn.look = *look; kn.view = true; kn.secs = at.secs; kn.fixed = fx;
                if kn.kind != NO_KIND || look.stuff == Stuff::Skin { call(W_SEEN, &mut why); }
                touched.push(*h);
            }
            Sensed::Moved { h, at } => {
                let Some(k) = m.find(*h) else { continue };
                let kn = &mut m.known[k];
                if flames && kn.kind == NO_KIND && kn.look.stuff == Stuff::Flame && FeltSecs(at.secs as i64) <= FLAME_NEAR_S { kn.kind = flame_kind(); call(W_SEEN, &mut why); }
                if !kn.fixed {
                    let (dx, dy) = offset(*at);
                    kn.x = me.0 + dx; kn.y = me.1 + dy;
                    if (at.secs as i64) < CELL && at.secs < kn.secs { call(W_SEEN, &mut why); }
                    touched.push(*h);
                }
                kn.secs = at.secs;
            }
            Sensed::Changed { h, look } => {
                let Some(k) = m.find(*h) else { continue };
                let kn = &mut m.known[k];
                let kind = believe(look);
                let was = (kn.kind, kn.look.fruit.map(|x| x > 0), kn.look.glow > 0, kn.look.posture);
                kn.look = *look;
                if kind != NO_KIND { kn.kind = kind; }
                if was != (kn.kind, look.fruit.map(|x| x > 0), look.glow > 0, look.posture) { call(W_SEEN, &mut why); }
                touched.push(*h);
            }
            Sensed::Gone { h } => {
                let Some(k) = m.find(*h) else { continue };
                m.known[k].view = false;
                if m.known[k].kind != NO_KIND || m.known[k].look.stuff == Stuff::Skin { call(W_SEEN, &mut why); }
                touched.push(*h);
            }
            Sensed::Heard { at, effort, voice, words, to_me, .. } => {
                let Some(say) = words else { if *effort >= 85 { call(W_HEARD, &mut why); } continue };
                // (`forage1`'s talk is heard by the forage layer, `forage::sense`.)
                if matches!(say, crate::people::talk::Say::AskFood | crate::people::talk::Say::TellFood(_) | crate::people::talk::Say::AskPlace(_) | crate::people::talk::Say::TellPlace(_) | crate::people::talk::Say::Name(..)) { call(W_HEARD, &mut why); continue; }
                let Some(j) = m.who(*voice) else { continue };
                let (dx, dy) = offset(*at);
                let vol = if *effort >= 75 { SHOUT } else if *effort >= 58 { SPEAK } else if *effort >= 45 { LOW } else { WHISPER };
                heard.push(Utterance { tick, speaker: j, x: cell(me.0 + dx), y: cell(me.1 + dy), vol, to: to_me.then_some(i), say: say.clone() });
                call(W_HEARD, &mut why);
            }
            Sensed::Smelt { .. } => {}
        }
    }
    if !f.outcomes.is_empty() { call(W_DONE, &mut why); }
    touched.sort_unstable(); touched.dedup();
    write_scene(v, f, heard, &touched);
    why
}

fn kind_of(k: u16) -> Kind {
    match k { 4 => Kind::Water, 5 => Kind::Rock, 6 => Kind::Windmill, 7 => Kind::Oak, 8 => Kind::Hut, 9 => Kind::Note, 10 => Kind::DryFresh, 11 => Kind::DryOld, 12 => Kind::Boar, 13 => Kind::Deer, 14 => Kind::Berry, 15 => Kind::Fox, _ => Kind::Rock }
}

/// The scene, from my map and body (only what this feed touched, and my body).
fn write_scene(v: &mut Villager, f: &Feed, heard: Vec<Utterance>, touched: &[Handle]) {
    let i = v.p.i;
    let (m, s) = (&mut v.mental, &mut v.scene);
    let tick = m.tick();
    s.tick = tick;
    let n = s.people.len();
    for &h in touched {
        let Ok(k) = m.known.binary_search_by_key(&h, |k| k.h) else { continue };
        // Ids and slots for what is new.
        if m.known[k].id == 0 && m.known[k].kind != NO_KIND {
            let kind = m.known[k].kind;
            if kind == Kind::Deer.k() || kind == Kind::Boar.k() {
                let (slots, base) = if kind == Kind::Deer.k() { (&mut m.deer_slots, DEER_ID) } else { (&mut m.boar_slots, BOAR_ID) };
                let sl = match slots.iter().position(|&x| x == h) { Some(sl) => sl, None => { if slots.len() >= SLOTS { continue; } slots.push(h); slots.len() - 1 } };
                m.known[k].id = base + sl as u32; m.known[k].slot = sl as u8;
            } else { m.known[k].id = m.next_id; m.next_id += 1; }
        }
        let kn = &mut m.known[k];
        if kn.look.stuff == Stuff::Skin {
            let Some(j) = m.faces.binary_search_by_key(&kn.look.face, |f| f.0).ok().map(|q| m.faces[q].1 as usize) else { continue };
            if j == i || j >= n { continue; }
            let q = &mut s.people[j];
            q.px = q.x; q.py = q.y;
            if kn.view { q.x = cell(kn.x); q.y = cell(kn.y); q.asleep = kn.look.posture == Posture::Lying; }
            q.away = !kn.view;
            if let Some(r) = s.rhythms.as_mut() { if j < r.dirty.len() { r.dirty[j] = if kn.view { kn.look.odour as i32 } else { 0 }; } }
            if s.dozing.len() == n { s.dozing[j] = kn.view && kn.look.posture == Posture::Lying; }
            continue;
        }
        if kn.kind == NO_KIND || kn.id == 0 { continue; }
        let (x, y) = (cell(kn.x), cell(kn.y));
        if kn.kind == Kind::Deer.k() {
            let sl = kn.slot as usize;
            while s.deer.len() <= sl { s.deer.push(Deer { x: -30_000, y: -30_000, px: -30_000, py: -30_000, hunger: 300, asleep: false, caught: None, ran: 0, missed: 0, escaped: Some(0) }); }
            let d = &mut s.deer[sl];
            d.px = d.x; d.py = d.y; d.x = x; d.y = y; d.escaped = if kn.view { None } else { Some(0) };
            continue;
        }
        if kn.kind == Kind::Boar.k() {
            let sl = kn.slot as usize;
            while s.boars.len() <= sl { s.boars.push(pw::Beast { x: -30_000, y: -30_000, px: -30_000, py: -30_000, pain: 0, asleep: false, struck: 0, braced: 0, gored: 0, routed: None }); }
            let b = &mut s.boars[sl];
            b.px = b.x; b.py = b.y;
            if kn.view { b.x = x; b.y = y; } else { b.x = -30_000; b.y = -30_000; }
            continue;
        }
        // A place. Water and a dry hollow are two things at one spot, as when a spring dried.
        let dry = kn.kind == Kind::DryFresh.k() || kn.kind == Kind::DryOld.k();
        if dry && kn.dry_id == 0 { kn.dry_id = m.next_id; m.next_id += 1; }
        let wet_kind = if dry { Kind::Water } else { kind_of(kn.kind) };
        for (id, ti, kd, alive) in [(kn.id, &mut kn.ti, wet_kind, kn.view && !dry), (kn.dry_id, &mut kn.tj, kind_of(kn.kind), kn.view && dry)] {
            if id == 0 { continue; }
            if *ti == NONE { *ti = s.things.len() as u32; s.things.push(Thing { id, kind: kd, name: String::new(), x, y, alive }); continue; }
            let t = &mut s.things[*ti as usize];
            t.alive = alive;
            if alive { t.kind = kd; }
        }
        if kn.kind == Kind::Berry.k() {
            let vs = s.village.as_mut().unwrap();
            if kn.bi == NONE { kn.bi = vs.bushes.len() as u32; vs.bushes.push(Bush { id: kn.id, servings: 0, max: 9, regrow: 0 }); }
            let b = &mut vs.bushes[kn.bi as usize];
            if let Some(fr) = kn.look.fruit { b.servings = (fr as i32).min(9); }
            if kn.look.stuff == Stuff::Ash { b.servings = 0; }
        }
    }
    // My body.
    let me = (cell(m.me.0), cell(m.me.1));
    let b = &f.body;
    let q = &mut s.people[i];
    q.px = q.x; q.py = q.y; q.x = me.0; q.y = me.1;
    q.thirst = (b.dry_ml / THIRST_ML).clamp(0, 1000); q.asleep = false; q.pain = b.pain as i32; q.gored = b.wounds as u32; q.away = false;
    // (Decision 25, `stand`: lying, as the body feels it; the scene's own stand-up rule is unused.)
    if b.lying || s.stand.is_some() {
        let st = s.stand.get_or_insert_with(Box::default);
        if st.people.len() <= i { st.people.resize(i + 1, Default::default()); }
        st.people[i].down = b.lying;
    }
    let vs = s.village.as_mut().unwrap();
    vs.hunger[i] = (1000 - b.fed as i32).clamp(0, 1000);
    let steps = (f.felt_secs as i64 / CELL).max(1) as i32;
    // Felt cold is the heat flow at the skin now (and a cooling core), followed with a lag: not a
    // tally, so a long night by a fire isn't a long night in the cold.
    let want = ((-b.skin_w - 40) * 5).clamp(0, 1000) + ((36_500 - b.core_mc) / 2).max(0);
    let want = want.min(1000);
    for _ in 0..steps.min(8) { m.cold += (want - m.cold) / 4; }
    // (The units audit, A3: `COMPANY_R` is 3 cells of the people valley's 1 m grid, "with me"; in a
    // wild mind's map a cell is about 290 m, so this is "company" within about 870 m. Kept as it
    // was: a fix is a mode part of its own.)
    let cr = crate::people::rhythms::COMPANY_R;
    let company = m.known.iter().any(|k| k.view && k.look.stuff == Stuff::Skin && k.look.posture != Posture::Lying && pw::d2(cell(k.x), cell(k.y), me.0, me.1) <= cr * cr);
    if let Some(r) = s.rhythms.as_mut() {
        let rate = r.rate.get(i).map_or(1000, |x| x[1]);
        m.lonely = if company { m.lonely - crate::people::rhythms::COMPANY_EASE * steps } else { m.lonely + crate::people::rhythms::LONELY_RATE * rate / 1000 * steps }.clamp(0, 1000);
        r.cold[i] = m.cold; r.lonely[i] = m.lonely; r.dirty[i] = b.dirt as i32;
    }
    if s.dozing.len() == n { s.dozing[i] = false; }
    s.air = heard;
    let l = light_of(f);
    if l.level < pw::DIM && !l.east { if s.dim_at.is_none() { s.dim_at = Some(tick); } } else { s.dim_at = None; }
}

fn light_of(f: &Feed) -> Light { Light { level: f.light.level as i32, east: f.light.bright_from < 2048 } }

/// The needs a think listens to (thirst, hunger, cold, loneliness, dirt, pain), as the scene holds them.
/// `MentalExt21` (`relief2`): the stay under way, for learning from relief. The place node the body
/// is at (`u32::MAX` none), the felt needs on arriving (`RELIEF_NEEDS` order), the relief felt for
/// each since (the needs' falls, summed, at most 1000), who and what was there when each need eased
/// (need, node), the felt needs at the last feed (`None` before the first), and how many links a
/// stay has moved up and down (a count kept with the state). Kept by the bridge, read by no mind.
/// Default (hashing nothing) in other modes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MentalExt21 { pub at: u32, pub came: [i32; 7], pub got: [i32; 7], pub there: Vec<(u8, u32)>, pub last: Option<[i32; 7]>, pub up: u32, pub down: u32 }
impl Default for MentalExt21 { fn default() -> Self { MentalExt21 { at: u32::MAX, came: [0; 7], got: [0; 7], there: vec![], last: None, up: 0, down: 0 } } }
impl Hash for MentalExt21 {
    fn hash<H: std::hash::Hasher>(&self, h: &mut H) {
        if *self == MentalExt21::default() { return; }
        0x0155u16.hash(h); self.at.hash(h); self.came.hash(h); self.got.hash(h); self.there.hash(h); self.last.hash(h); self.up.hash(h); self.down.hash(h);
    }
}
/// `relief2`: the felt needs it watches: thirst, hunger, cold, loneliness, dirt, pain (as the scene
/// holds them, `needs`) and tiredness (the mind's own fatigue).
pub const RELIEF_NEEDS: usize = 7;
/// `reliefcl`: cold and loneliness, as a `BridgeCfg::relief_only` mask.
pub const RELIEF_CL: u8 = (1 << 2) | (1 << 3);
/// Whether `relief` learns from need `k` under mask `only` (0 all).
fn relief_on(only: u8, k: usize) -> bool { only == 0 || only & (1 << k) != 0 }
/// `relief2`: the learning rate (per mille): at the end of a stay a link moves this share of the
/// way from what it held towards the relief felt (Rescorla & Wagner 1972's form, with the relief
/// as what the outcome was worth). A declared guess, run at half and double (store
/// `runs/e-relief2/`). [U]
pub const RELIEF_RATE: i32 = 300;
/// `relief2`: a need this pressing or more on arriving, that found no relief over the stay,
/// lowers the place's links to what it wants towards nothing: it came needing it, and it didn't
/// help. [U]
pub const RELIEF_PRESSING: i32 = 500;
/// `relief2`: the needs' nodes in `RELIEF_NEEDS` order.
pub(crate) fn relief_nodes(v: &Villager) -> [u32; RELIEF_NEEDS] {
    let ids = &v.p.ids;
    [ids.thirst, ids.hunger, ids.cold, ids.lonely, ids.dirty, ids.pain, ids.fatigue]
}
/// `relief2`: what a need's node wants and is good, read from the mind itself (a `WANTS` link to a
/// node of positive value): water for thirst, rest for tiredness, comfort for cold, a person for
/// loneliness; pain's want (danger) is not good and never counts.
fn relief_wants(m: &crate::mind::Mind<crate::store::Runtime>, n: u32) -> Vec<u32> {
    use crate::think::Form as _;
    if n == u32::MAX { return vec![]; }
    m.store.links_vec(n).iter().filter(|l| l.ty == crate::graph::lt::WANTS && m.store.val(l.to) > 0).map(|l| l.to).collect()
}
/// `relief2`: every node some need wants (`relief_wants`), for `mind::Config::relief_objs`: links
/// between a place and these are learnt from relief only, not by co-activation as well (lead note
/// jm61: one need, one learner).
pub fn relief_objects(v: &Villager, only: u8) -> [u32; 5] {
    let mut o = [u32::MAX; 5];
    let mut k = 0;
    for (j, n) in relief_nodes(v).into_iter().enumerate() { if !relief_on(only, j) { continue; } for t in relief_wants(&v.p.m, n) { if k < 5 && !o.contains(&t) { o[k] = t; k += 1; } } }
    o.sort_unstable();
    o
}
/// Lead notes vpwn, bbun and jm61 (`relief2`): learning from relief, the same for every need, over
/// a stay at a place (arriving to leaving). While there, each feed's fall in a felt need is summed
/// as the relief it gave, with who and what was there as it eased: the people in sight (awake only:
/// a sleeper doesn't notice who is there) and a lit hearth in sight (with `hearthname`). On
/// leaving, for each need that eased, the links between the place and what the need wants (both
/// ways, `FEELS`) move `RELIEF_RATE` per mille of the way towards the relief felt; so do the links
/// between the need and each one who was there, and between them and what it wants (a friend comes
/// to be wanted for loneliness, a fire for cold). An expected relief teaches little, and a hundred
/// drinks at the usual lake leave its pull where ten did. A need that was pressing on arriving
/// (`RELIEF_PRESSING`) and found no relief lowers the place's links towards nothing, so a place
/// where relief stopped coming loses its hold; one that was not needed teaches nothing.
pub fn relief_learn(v: &mut Villager, asleep: bool, only: u8, touch: &[Handle]) {
    use crate::graph::lt;
    let ns = needs(v);
    let now = [ns[0], ns[1], ns[2], ns[3], ns[4], ns[5], v.p.m.mods.fatigue.clamp(0, 1000)];
    let (px, py) = (v.scene.people[v.p.i].x, v.scene.people[v.p.i].y);
    let here = v.p.m.place_index_at(px, py).map_or(u32::MAX, |pi| v.p.m.place_nodes[pi]);
    let lonely = 3;
    let Some(last) = v.ext21.last.replace(now) else { v.ext21.at = here; v.ext21.came = now; return };
    // (Who and what was there.)
    // (Built only when a need eased this feed: the same list, without the cost on every feed.)
    let eased = (0..RELIEF_NEEDS).any(|k| last[k] - now[k] > 0 && !(asleep && k == lonely) && relief_on(only, k));
    let there: Vec<u32> = if !eased { vec![] } else {
        let m = &v.p.m;
        // (The lit hearths in view, found once for the feed, not once a percept.)
        let lit: Vec<u32> = v.mental.known.iter().filter(|k| k.id != 0 && k.view && hearthlike(&k.look) && k.look.glow > 0).map(|k| k.id).collect();
        let mut there: Vec<u32> = m.last.percepts.iter().filter(|p| m.last.now(p)).filter(|p| (!asleep && v.p.pnode.contains(&p.node))
            || lit.contains(&p.entity)).map(|p| p.node).collect();
        // (`touchfelt`: asleep, the people lying against me, felt, not seen.)
        // (People are known by face: the face's slot in `faces` is the person's in `pnode`.)
        for k in v.mental.known.iter().filter(|k| k.look.face != 0 && touch.contains(&k.h)) {
            if let Some(n) = v.mental.who(k.look.face).and_then(|j| v.p.pnode.get(j).copied()).filter(|&n| n != u32::MAX) { if !there.contains(&n) { there.push(n); } }
        }
        there
    };
    for k in 0..RELIEF_NEEDS {
        let d = last[k] - now[k];
        if d <= 0 || (asleep && k == lonely) || !relief_on(only, k) { continue; }
        let x = &mut v.ext21;
        x.got[k] = (x.got[k] + d).min(1000);
        for &q in &there { if !x.there.contains(&(k as u8, q)) { x.there.push((k as u8, q)); } }
    }
    // (`feltthings`: the things in sight this stay that a need pressing on arriving is linked to.)
    if v.p.m.cfg.felt_things != [u32::MAX; 7] {
        let nodes = relief_nodes(v);
        let m = &v.p.m;
        for k in 0..RELIEF_NEEDS {
            if v.ext21.came[k] < RELIEF_PRESSING || !relief_on(only, k) || !m.cfg.felt_things.contains(&nodes[k]) { continue; }
            for p in m.last.percepts.iter().filter(|p| m.last.now(p)) {
                if !v.ext24.seen.contains(&(k as u8, p.node)) && m.store.find(nodes[k], p.node, lt::FEELS).is_some_and(|key| m.store.slow(key) > 0) { v.ext24.seen.push((k as u8, p.node)); }
            }
        }
    }
    if here == v.ext21.at { return; }
    // (Leaving: the stay is learnt.)
    let nodes = relief_nodes(v);
    let x = std::mem::take(&mut v.ext21);
    let seen = std::mem::take(&mut v.ext24.seen);
    let m = &mut v.p.m;
    let (mut up, mut down) = (0u32, 0u32);
    let mut toward = |m: &mut crate::mind::Mind<crate::store::Runtime>, a: u32, b: u32, goal: i32, make: bool| {
        let key = match m.store.find(a, b, lt::FEELS) { Some(key) => key, None if make => m.store.add_link(a, b, lt::FEELS, 0, 0), None => return };
        let w = m.store.slow(key) as i32;
        let gap = goal - w;
        let step = gap * RELIEF_RATE / 1000;
        let step = if step == 0 { gap.signum() } else { step };
        let w2 = (w + step).clamp(0, 1000);
        if w2 != w { m.store.set_slow(key, w2 as i16); if w2 > w { up += 1; } else { down += 1; } }
    };
    for k in 0..RELIEF_NEEDS {
        if !relief_on(only, k) { continue; }
        let wants = relief_wants(m, nodes[k]);
        if wants.is_empty() { continue; }
        let got = x.got[k];
        if got > 0 {
            if x.at != u32::MAX { for &t in &wants { toward(m, x.at, t, got, true); toward(m, t, x.at, got, true); } }
            for &(kk, q) in &x.there { if kk as usize != k { continue; } toward(m, nodes[k], q, got, true); for &t in &wants { toward(m, q, t, got, true); toward(m, t, q, got, true); } }
        } else if x.came[k] >= RELIEF_PRESSING {
            if x.at != u32::MAX { for &t in &wants { toward(m, x.at, t, 0, false); toward(m, t, x.at, 0, false); } }
            // (`feltthings`: a thing that was there and didn't ease the need loses its link.)
            for &(kk, q) in &seen { if kk as usize == k { toward(m, nodes[k], q, 0, false); } }
        }
    }
    v.ext21 = MentalExt21 { at: here, came: now, last: Some(now), up: x.up.saturating_add(up), down: x.down.saturating_add(down), ..MentalExt21::default() };
}

/// `MentalExt22` (`foresee`, lead note snpo): what this person has learnt to expect of a night at
/// each place, and the night under way. `exp` holds, per place node, how much cold and loneliness
/// rose over nights spent there (`FORESEE_CAP` places at most; the one least expected goes first).
/// The night under way: `at` the place where evening found me (`u32::MAX` no night watched,
/// `u32::MAX - 1` watched but found at no place I know),
/// `slept` where I first slept (`u32::MAX` not yet), the needs at evening (`c0`, `l0`) and the most
/// they reached since (`mc`, `ml`). `learnt` and `cued` count nights learnt and evening cues given.
/// Default (hashing nothing) in other modes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MentalExt22 { pub exp: Vec<(u32, [i16; 2])>, pub at: u32, pub slept: u32, pub c0: i32, pub l0: i32, pub mc: i32, pub ml: i32, pub learnt: u32, pub cued: u32 }
impl Default for MentalExt22 { fn default() -> Self { MentalExt22 { exp: vec![], at: u32::MAX, slept: u32::MAX, c0: 0, l0: 0, mc: 0, ml: 0, learnt: 0, cued: 0 } } }
impl Hash for MentalExt22 {
    fn hash<H: std::hash::Hasher>(&self, h: &mut H) {
        if *self == MentalExt22::default() { return; }
        0x0159u16.hash(h); self.exp.hash(h); self.at.hash(h); self.slept.hash(h); self.c0.hash(h); self.l0.hash(h); self.mc.hash(h); self.ml.hash(h); self.learnt.hash(h); self.cued.hash(h);
    }
}
/// `MentalExt23` (`firechoice`, lead notes 7c0b, lfih): whether this person knows how to light a
/// fire (`founder`: the founders do; nobody else learns it yet, a named gap: no way of learning a
/// skill by watching exists); counts: fires it chose to light, founding patterns given; and the
/// hearths (ids) a founder has had its founding pattern for, once each, sorted.
/// Default (hashing nothing) in other modes.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct MentalExt23 { pub founder: bool, pub lit: u32, pub founded: u32, pub known: Vec<u32> }
impl Hash for MentalExt23 {
    fn hash<H: std::hash::Hasher>(&self, h: &mut H) {
        if *self == MentalExt23::default() { return; }
        0x0161u16.hash(h); self.founder.hash(h); self.lit.hash(h); self.founded.hash(h); self.known.hash(h);
    }
}
/// `MentalExt24` (`feltthings`, lead note hw3h): over the stay under way, the things in sight that a
/// need pressing on arriving had a relief-learnt link to, as (need, node). If the need didn't ease
/// over the stay, those links move toward nothing on leaving, as the place's do: a bare hearth that
/// warms nobody loses its pull. Default (hashing nothing) in other modes.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct MentalExt24 { pub seen: Vec<(u8, u32)> }
impl Hash for MentalExt24 {
    fn hash<H: std::hash::Hasher>(&self, h: &mut H) {
        if *self == MentalExt24::default() { return; }
        0x0164u16.hash(h); self.seen.hash(h);
    }
}
/// `firechoice`: the founding pattern, "a lit hearth eases cold". The link from cold to a hearth a
/// founder knows starts at this weight (slow, per mille) and moves with relief like any other link.
/// A founding pattern, and a declared guess [U].
pub const FIRE_FOUND: i32 = 500;
/// `firechoice`: lighting's work, in felt-cold units. Lighting is worth it when the cold the hearth
/// is expected to ease (its learnt link from cold, × the cold felt now) is more than this [U].
pub const FIRE_WORK: i32 = 40;
/// `firechoice` (lead notes 7c0b, lfih): an awake person who knows how, standing at a hearth that is
/// out with wood on it, weighs lighting it as eating is weighed. The ease expected (the learnt relief
/// of that hearth for cold, `FEELS` from cold to its node, × the cold expected, as relief reads it)
/// is set against the work (`FIRE_WORK`). The cold expected is the cold felt now, or, with
/// `foresee`, the cold this mind has learnt nights here bring, if more; a mind that has learnt
/// nothing of nights here has only what it feels, and nothing reads the clock. The first time a
/// founder weighs a hearth, the link gets the founding pattern (`FIRE_FOUND`), once. Needs
/// `hearthname` (a hearth must have a name to be weighed). Lighting takes the place of a free act
/// (standing, walking, washing, lying down, a walk that isn't pressing), never of eating, drinking
/// or fleeing.
fn fire_choice(v: &mut Villager, act: Act, f: &Feed) -> Act {
    if !v.ext23.founder || f.body.asleep { return act; }
    let pressing = v.mental.needs[0] >= HUNT_THIRST || v.mental.needs[1] >= HUNT_THIRST;
    let free = matches!(act, Act::Stay | Act::Walk { .. } | Act::Wash(_) | Act::Sleep) || (matches!(act, Act::WalkTo(_)) && !pressing);
    if !free { return act; }
    let Some(k) = v.mental.known.iter().filter(|k| k.id != 0 && hearthlike(&k.look) && k.look.glow == 0 && k.look.fruit.is_some_and(|x| x > 0) && f.here.binary_search(&k.h).is_ok()).min_by_key(|k| k.h) else { return act };
    let (h, id) = (k.h, k.id);
    // (The cold relief eases, and the hearth's node as relief credits it: its percept's.)
    let felt = needs(v)[2].clamp(0, 1000);
    // (`foresee`, if on: the cold this mind has learnt nights here bring counts as felt; a mind that
    // has learnt nothing of nights here has only the cold it feels.)
    let (px, py) = (v.scene.people[v.p.i].x, v.scene.people[v.p.i].y);
    let here = v.p.m.place_index_at(px, py).map_or(u32::MAX, |pi| v.p.m.place_nodes[pi]);
    // (`foresee2`: its nights, need by need; cold is the third.)
    // (Not under `wayback`, where the night is a cost on each option and never a need felt.)
    let foreseen = if v.ext26 != MentalExt26::default() { None } else { v.ext22.exp.iter().find(|e| e.0 == here).map(|e| e.1[0] as i32).or_else(|| v.ext25.exp.iter().find(|e| e.0 == here).map(|e| e.1[2] as i32)) };
    let felt = felt.max(foreseen.unwrap_or(0).clamp(0, 1000));
    let cold = v.p.ids.cold;
    let m = &mut v.p.m;
    let Some(node) = m.last.percepts.iter().find(|p| p.entity == id).map(|p| p.node) else { return act };
    let key = match m.store.find(cold, node, crate::graph::lt::FEELS) { Some(k) => k, None => m.store.add_link(cold, node, crate::graph::lt::FEELS, 0, 0) };
    // (The founding pattern, once a hearth: the link starts no lower than `FIRE_FOUND`; relief then
    // moves it, up or down, like any other.)
    if let Err(q) = v.ext23.known.binary_search(&id) {
        v.ext23.known.insert(q, id); v.ext23.founded += 1;
        if (m.store.slow(key) as i32) < FIRE_FOUND { m.store.set_slow(key, FIRE_FOUND as i16); }
    }
    let ease = m.store.slow(key) as i32 * felt / 1000;
    if ease <= FIRE_WORK { return act; }
    v.ext23.lit += 1;
    Act::LightFire(h)
}
/// `foresee`: the places whose nights a person remembers. [U]
pub const FORESEE_CAP: usize = 96;
/// `foresee`: an expectation below this brings nothing to mind (as a felt need under 100 isn't
/// felt, stage5's rhythm cue).
pub const FORESEE_FELT: i32 = 100;
/// Lead note snpo (`foresee`): a need that rises after a cue teaches the cue to call it up. The cue
/// is evening, as the eyes see it (`api::tod_of`: the sun low in the west), never a clock. When
/// evening comes the night is watched, at the place where I first lie down to sleep: how lonely I
/// was as I fell asleep and the most cold I felt before morning (for a night not slept, the most of
/// each since evening, at the place where evening found me). On the first morning light, that place's expectation moves `RELIEF_RATE` per
/// mille of the way towards the rise, the same form as `relief_learn`. So nights by the fire at
/// home teach little dread of home, nights out alone teach much of those places, and it fades if
/// the nights there stop being cold. While evening lasts, awake, a person at a place they expect a
/// cold or lonely night of has that coming cold and loneliness brought to mind: a cue on the need's
/// node, as a felt need is given (half its level, over `FORESEE_FELT`). It is an expectation, read
/// by the mind as the thought of the need; the body is not made colder or lonelier. Children and
/// newcomers start with nothing to expect and learn it from their own nights.
/// `MentalExt25` (`foresee2`, lead notes pd3b, kln3): per place node, the most each felt need
/// (`needs`, in its order) reached over nights spent there (`FORESEE_CAP` places at most; the one
/// least expected goes first), and the most each has reached over the night under way. The night's
/// place, when it began and the counts stay in `MentalExt22`. Default (hashing nothing) in other modes.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct MentalExt25 { pub exp: Vec<(u32, [i16; 6])>, pub most: [i32; 6] }
impl Hash for MentalExt25 {
    fn hash<H: std::hash::Hasher>(&self, h: &mut H) {
        if *self == MentalExt25::default() { return; }
        0x0165u16.hash(h); self.exp.hash(h); self.most.hash(h);
    }
}
/// `MentalExt26` (`wayback`, lead notes 898e, f8h2): what a night in a place never slept at has
/// been for me (`unknown`, a running figure fed by every first night at a place); the light I keep
/// in hand (`margin`, ticks: a night worse than one I could have reached raises it, easy nights let
/// it shrink); the light as I have seen it: the tick of today's first light (`first`, felt ticks;
/// `u64::MAX` none yet), how long yesterday's light lasted (`span`, ticks; 0 not yet seen), whether
/// it is light now (`lit`); the best night still in reach the last time one was, and where
/// (`then`, `then_at`; `i32::MAX`, `u32::MAX` none since morning); counts of nights caught out and easy; the place the night last
/// sent me toward and the night it avoided then (`hold`, `held`; `u32::MAX` none), held until I'm
/// there, something else wins, or it is dark. Default (hashing nothing)
/// in other modes; a mind starts with `WAY_UNKNOWN` and `WAY_MARGIN`, the species' preset.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MentalExt26 { pub unknown: i32, pub margin: i32, pub first: u64, pub span: i32, pub lit: bool, pub then: i32, pub then_at: u32, pub caught: u32, pub easy: u32, pub hold: u32, pub held: i32 }
impl Default for MentalExt26 { fn default() -> Self { MentalExt26 { unknown: 0, margin: 0, first: u64::MAX, span: 0, lit: false, then: i32::MAX, then_at: u32::MAX, caught: 0, easy: 0, hold: u32::MAX, held: 0 } } }
impl Hash for MentalExt26 {
    fn hash<H: std::hash::Hasher>(&self, h: &mut H) {
        if *self == MentalExt26::default() { return; }
        0x016bu16.hash(h); self.unknown.hash(h); self.margin.hash(h); self.first.hash(h); self.span.hash(h); self.lit.hash(h); self.then.hash(h); self.then_at.hash(h); self.caught.hash(h); self.easy.hash(h); self.hold.hash(h); self.held.hash(h);
    }
}
impl MentalExt26 {
    /// The preset every mind starts with under `wayback`.
    pub fn preset() -> Self { MentalExt26 { unknown: WAY_UNKNOWN, margin: WAY_MARGIN, ..Default::default() } }
}
/// `wayback`, preset in the mind: a night at a place never slept at is expected to be this bad (the
/// sum of the needs it brings: cold and loneliness near the top, the rest middling). [U]
pub const WAY_UNKNOWN: i32 = 2400;
/// `wayback`, preset in the mind: ticks of light kept in hand at first (32 minutes). [U]
pub const WAY_MARGIN: i32 = 8;
/// `wayback`: a night worse than the best I could have reached by more than `WAY_TOL` raises the
/// margin `WAY_UP` ticks; an easy night lowers it one; never past `WAY_MARGIN_MAX`. [U]
pub const WAY_TOL: i32 = 300;
pub const WAY_UP: i32 = 4;
pub const WAY_MARGIN_MAX: i32 = 45;
/// `wayback`: each night, a place not slept at moves this much (per mille) of the way toward what
/// unknown places bring: half the way in about a month. [U]
pub const WAY_FADE: i32 = 23;
/// `wayback`: how many best nights a mind weighs.
pub const WAY_BEST: usize = 4;
/// `wayback`, each feed: the light as seen. First light is the sun coming up in the east; dark is
/// the light going (as `tod_of` reads night); yesterday's span is from one to the other, in felt
/// ticks. No hour is read.
fn wayback_light(v: &mut Villager, f: &Feed) {
    let light = light_of(f);
    let lit = light.level >= 50;
    let now = v.mental.clock / CELL as u64;
    let x = &mut v.ext26;
    if lit && !x.lit && light.east { x.first = now; }
    if !lit && x.lit && x.first != u64::MAX { x.span = (now - x.first).min(i32::MAX as u64) as i32; }
    x.lit = lit;
}
/// `wayback`: the nights as the mind weighs them this think (`mind::Nights`), or none while the
/// light has not yet been seen through a day.
fn wayback_nights(v: &mut Villager, gap: u32) -> Option<crate::mind::Nights> {
    use crate::store::Store;
    let x = &v.ext26;
    if x.span <= 0 || x.first == u64::MAX { return None; }
    let now = v.mental.clock / CELL as u64;
    let left = if x.lit { x.span - (now.saturating_sub(x.first)).min(i32::MAX as u64) as i32 } else { -1 } - x.margin;
    let m = &v.p.m;
    let mut known: Vec<(u32, i32, i32, i32)> = v.ext25.exp.iter().filter_map(|e| m.store.anchor_xy(e.0).map(|(ax, ay)| (e.0, ax, ay, e.1.iter().map(|&q| q as i32).sum::<i32>()))).collect();
    known.sort_unstable_by_key(|k| (k.3, k.0));
    let best = known.iter().take(WAY_BEST).copied().collect();
    let hold = (x.lit && x.hold != u32::MAX).then_some((x.hold, x.held));
    let n = crate::mind::Nights { best, known: known.iter().map(|k| (k.1, k.2, k.3)).collect(), unknown: x.unknown, left, gap: gap as i32, hold, chosen: Default::default() };
    // (While a good night is still in reach, the best of them, for the margin to learn from.)
    let (px, py) = (v.scene.people[v.p.i].x, v.scene.people[v.p.i].y);
    if left >= 0 { if let Some(b) = n.best.iter().filter(|b| crate::mind::dist(b.1, b.2, px, py) <= left).min_by_key(|b| (b.3, b.0)) { v.ext26.then = b.3; v.ext26.then_at = b.0; } }
    Some(n)
}
/// `foresee2`: the need nodes, in `needs`' order.
fn need_nodes(v: &Villager) -> [u32; 6] { let n = relief_nodes(v); [n[0], n[1], n[2], n[3], n[4], n[5]] }
/// `foresee2`: as `foresee`, for every felt need. A sleeper doesn't notice who is there, so
/// loneliness stops counting once asleep (as in `relief_learn`); every other need is felt asleep.
pub fn foresee2(v: &mut Villager, f: &Feed, way: bool) {
    let light = light_of(f);
    let tod = tod_of(light);
    let morning = light.east && light.level >= 50;
    let ns = needs(v);
    let lonely = 3;
    let (px, py) = (v.scene.people[v.p.i].x, v.scene.people[v.p.i].y);
    let here = v.p.m.place_index_at(px, py).map_or(u32::MAX, |pi| v.p.m.place_nodes[pi]);
    let (x, y, z) = (&mut v.ext22, &mut v.ext25, &mut v.ext26);
    if x.at != u32::MAX {
        let first = f.body.asleep && x.slept == u32::MAX && here != u32::MAX;
        if first { x.slept = here; }
        for n in 0..6 {
            // (Falling asleep, the night starts from how I am now; asleep, loneliness isn't felt.)
            if first { y.most[n] = ns[n]; } else if !(x.slept != u32::MAX && n == lonely) { y.most[n] = y.most[n].max(ns[n]); }
        }
        if morning {
            let p = if x.slept != u32::MAX { x.slept } else { x.at };
            if p < u32::MAX - 1 {
                // (`wayback`: the night just had, its need summed; a first night at a place feeds
                // what unknown places bring, and the place starts from that, not from nothing.)
                let had: i32 = y.most.iter().map(|&q| q.clamp(0, 1000)).sum();
                let mut fresh = false;
                let k = match y.exp.iter().position(|e| e.0 == p) { Some(k) => k, None => {
                    if y.exp.len() >= FORESEE_CAP { let (j, _) = y.exp.iter().enumerate().min_by_key(|(_, e)| (e.1.iter().map(|&q| q as i32).sum::<i32>(), e.0)).unwrap(); y.exp.swap_remove(j); }
                    fresh = true;
                    y.exp.push((p, if way { [(z.unknown / 6).clamp(0, 1000) as i16; 6] } else { [0; 6] })); y.exp.len() - 1 } };
                if way {
                    // (A place I didn't sleep at drifts toward what unknown places bring, so one
                    // left or burnt doesn't stay best for ever; where I slept leans to its latest
                    // nights, as foresee2 learns.)
                    let u = (z.unknown / 6).clamp(0, 1000);
                    for (j, e) in y.exp.iter_mut().enumerate() { if j == k { continue; } for q in e.1.iter_mut() { let g = u - *q as i32; *q += (g * WAY_FADE / 1000) as i16; } }
                    if fresh { let g = had - z.unknown; let s = g * RELIEF_RATE / 1000; z.unknown += if s == 0 { g.signum() } else { s }; }
                    // (The margin: a night spent elsewhere than the best that was still in reach,
                    // and worse than it, teaches keeping more light in hand; any other lets it
                    // shrink. A bad night at that very place is the place's, not the light's.)
                    if z.then != i32::MAX {
                        if p != z.then_at && had > z.then + WAY_TOL { z.margin = (z.margin + WAY_UP).min(WAY_MARGIN_MAX); z.caught += 1; } else { z.margin = (z.margin - 1).max(0); z.easy += 1; }
                    }
                    z.then = i32::MAX; z.then_at = u32::MAX;
                }
                for n in 0..6 {
                    let w = y.exp[k].1[n] as i32;
                    let gap = y.most[n].clamp(0, 1000) - w;
                    let s = gap * RELIEF_RATE / 1000;
                    y.exp[k].1[n] = (w + if s == 0 { gap.signum() } else { s }) as i16;
                }
                x.learnt = x.learnt.saturating_add(1);
            }
            x.at = u32::MAX; x.slept = u32::MAX;
        }
    }
    if tod == EVENING && x.at == u32::MAX && !f.body.asleep {
        x.at = if here == u32::MAX { u32::MAX - 1 } else { here }; y.most = ns;
    }
    // (Evening, awake: the night expected here is brought to mind, need by need; not under
    // `wayback`, where the night is a cost on each option instead.)
    if !way && tod == EVENING && !f.body.asleep && here != u32::MAX {
        if let Some(e) = v.ext25.exp.iter().find(|e| e.0 == here).map(|e| e.1) {
            let nodes = need_nodes(v);
            let mut gave = false;
            if let Some(s5) = v.p.s5.as_mut() {
                for n in 0..6 { let lv = e[n] as i32; if nodes[n] != u32::MAX && lv > FORESEE_FELT { s5.cues.push((nodes[n], lv / 2)); gave = true; } }
            }
            if gave { v.ext22.cued = v.ext22.cued.saturating_add(1); }
        }
    }
}
pub fn foresee(v: &mut Villager, f: &Feed) {
    let light = light_of(f);
    let tod = tod_of(light);
    let morning = light.east && light.level >= 50;
    let ns = needs(v);
    let (c, l) = (ns[2], ns[3]);
    let (px, py) = (v.scene.people[v.p.i].x, v.scene.people[v.p.i].y);
    let here = v.p.m.place_index_at(px, py).map_or(u32::MAX, |pi| v.p.m.place_nodes[pi]);
    let x = &mut v.ext22;
    if x.at != u32::MAX {
        // (The night is the place where I lie down: from the first sleep, how lonely I was as I fell
        // asleep and how cold I got. A sleeper doesn't notice who is there, as in `relief_learn`; the
        // body feels cold asleep too. Until then, and for a night not slept, the most of each since
        // evening.)
        if f.body.asleep && x.slept == u32::MAX && here != u32::MAX { x.slept = here; x.mc = c; x.ml = l; }
        else if x.slept == u32::MAX { x.mc = x.mc.max(c); x.ml = x.ml.max(l); }
        else { x.mc = x.mc.max(c); }
        if morning {
            // (The night is over: learn it.)
            let p = if x.slept != u32::MAX { x.slept } else { x.at };
            // (What the night was: the most each need reached. Not the rise from evening: out alone,
            // evening already finds me lonely, so a rise would teach that the lonely night was mild.)
            let rise = [x.mc.clamp(0, 1000), x.ml.clamp(0, 1000)];
            if p < u32::MAX - 1 {
            let k = match x.exp.iter().position(|e| e.0 == p) { Some(k) => k, None => {
                if x.exp.len() >= FORESEE_CAP { let (j, _) = x.exp.iter().enumerate().min_by_key(|(_, e)| (e.1[0] as i32 + e.1[1] as i32, e.0)).unwrap(); x.exp.swap_remove(j); }
                x.exp.push((p, [0, 0])); x.exp.len() - 1 } };
            for n in 0..2 {
                let w = x.exp[k].1[n] as i32;
                let gap = rise[n] - w;
                let s = gap * RELIEF_RATE / 1000;
                x.exp[k].1[n] = (w + if s == 0 { gap.signum() } else { s }) as i16;
            }
            x.learnt = x.learnt.saturating_add(1);
            }
            x.at = u32::MAX; x.slept = u32::MAX;
        }
    }
    if tod == EVENING && x.at == u32::MAX && !f.body.asleep {
        x.at = if here == u32::MAX { u32::MAX - 1 } else { here }; x.c0 = c; x.l0 = l; x.mc = c; x.ml = l;
    }
    // (Evening, awake: the night expected here is brought to mind.)
    if tod == EVENING && !f.body.asleep && here != u32::MAX {
        if let Some(e) = x.exp.iter().find(|e| e.0 == here).map(|e| e.1) {
            let ids = v.p.ids;
            let mut gave = false;
            if let Some(s5) = v.p.s5.as_mut() {
                for (node, lv) in [(ids.cold, e[0] as i32), (ids.lonely, e[1] as i32)] { if node != u32::MAX && lv > FORESEE_FELT { s5.cues.push((node, lv / 2)); gave = true; } }
            }
            if gave { v.ext22.cued = v.ext22.cued.saturating_add(1); }
        }
    }
}

fn needs(v: &Villager) -> [i32; 6] {
    let (s, i) = (&v.scene, v.p.i);
    let r = s.rhythms.as_ref().map_or([0; 3], |r| r.body(i));
    [s.people[i].thirst, s.village.as_ref().map_or(0, |x| x.hunger[i]), r[0], r[1], r[2], s.people[i].pain]
}

/// The thirst fix (`harm1`): the felt needs past their old cap follow the body's nearness to each
/// lethal limit (`BodyState::harm`): thirst, hunger and cold in the scene are raised to it (never
/// lowered: at or under 1000 they are as before; the lagging cold the mind keeps is untouched).
/// As `wake2` counts a need close to killing: only a need the mind knows a way to meet, that it can
/// reach in the hours left (`Mind::knows_way`); with none, it stays at the old cap, and weighs as
/// it did before.
fn felt_harm(v: &mut Villager, f: &Feed) {
    let (i, mut h) = (v.p.i, f.body.harm);
    let (x, y) = (cell(v.mental.me.0), cell(v.mental.me.1));
    // (`harm2`: the floors' own candidates, within the walking time left, at a cell a coarse tick.)
    for k in 0..3 { if h[k] > 0 && !(if v.p.m.cfg.harm2 { v.p.m.knows_way_in(k as u8, f.body.harm_w[k] as i64 / CELL, x, y) } else { v.p.m.knows_way(k as u8, f.body.harm_h[k], x, y) }) { h[k] = 0; } }
    let s = &mut v.scene;
    s.people[i].thirst = s.people[i].thirst.max(h[0] as i32);
    if let Some(vs) = s.village.as_mut() { vs.hunger[i] = vs.hunger[i].max(h[1] as i32); }
    if let Some(r) = s.rhythms.as_mut() { if let Some(c) = r.cold.get_mut(i) { *c = (*c).max(h[2] as i32); } }
}
/// The thirst fix (`harm1`): is a felt need (thirst, hunger, cold) past the old cap, that is, a
/// lethal limit within the horizon? (Never without `harm1`: the needs are capped at 1000 then.)
pub fn harmed(n: &[i32; 6]) -> bool { n[..3].iter().any(|&x| x > 1000) }
/// `harm2`: is a need past the old cap by the body (`BodyState::harm`), whether or not the mind
/// knows a way to meet it, that the pull acts on: thirst or cold; hunger only with a source in
/// reach (`pull_source`), since hunger is never searched for (`pull`)?
fn harmed_body(v: &Villager, f: &Feed) -> bool {
    let h = f.body.harm;
    h[0] > 1000 || h[2] > 1000 || (h[1] > 1000 && pull_source(v, 1, f).is_some())
}

/// `harm2`: take note of the source this layer gave last: done when eaten or drunk from or arrived
/// at; failed or refused, not given again for `REFUSED_S` (old notes dropped).
fn note_pull(v: &mut Villager, f: &Feed) {
    let now = v.mental.clock;
    let x = &mut v.ext16;
    x.tried.retain(|r| now < r.1 + REFUSED_S);
    if x.going == 0 || x.going >> 62 != 0 { return; }
    for o in &f.outcomes {
        match *o {
            Outcome::Ate { h, .. } | Outcome::Drank { h, .. } | Outcome::Arrived(h) if h.0 == x.going => { x.going = 0; }
            Outcome::Failed(h) | Outcome::Refused(h) if h.0 == x.going || h.0 == 0 => {
                let k = x.going;
                match x.tried.iter_mut().find(|r| r.0 == k) { Some(r) => r.1 = now, None => x.tried.push((k, now)) }
                x.going = 0;
            }
            _ => {}
        }
    }
}

/// `harm2`, (b): the nearest source of a need (0 water, 1 food, 2 shelter) in my map that I believe
/// holds some, within the walking time left (`pull_source_ok`), as (felt seconds away, handle).
/// Ties to the lower handle.
fn pull_source(v: &Villager, need: usize, f: &Feed) -> Option<(i64, Handle)> {
    let m = &v.mental;
    m.known.iter().filter(|k| pull_source_ok(v, need, f, k.h)).map(|k| (dist(k.x - m.me.0, k.y - m.me.1), k.h)).min()
}

/// `harm2`: a mind with a need past its old cap (by the body) never stands still unless it is
/// drinking, eating or truly can't move. For the needs past the cap, the nearest to its limit
/// first (ties: water, food, shelter): (b) the nearest source its map believes holding some that it
/// can reach in the walking time left (`pull_source`): an act already going to such a source, or
/// drinking or eating from one, stands; any other act gives way to it, unless it is a flight or a
/// strike or brace against a threat. (c) With no such source for any of them, an act that moves
/// the body or eats or drinks stands (the old movers, the mind's own walks); one that keeps the
/// body still gives way to a search for the nearest need's object, as for a missing landmark: the
/// mind's waypoint rule (`Mind::search_point`) round where the search began. Hunger is never
/// searched for: walking burns three times the resting rate (`WALK_BURN_W`), and a starving body
/// with no food it believes in within reach lives longest at rest (in the first build it searched,
/// and the traced hungry-gap deaths spent their last reserves on searches that found nothing).
/// `harm3`: a search under way holds, moving acts or not, until its need is back under the cap or
/// the mind sees a source of it (`sees_source`); a drink or meal in reach, and a flight, strike or
/// brace, go first.
fn pull(v: &mut Villager, act: Act, f: &Feed, harm3: bool) -> Act {
    let h = f.body.harm;
    let mut order: Vec<usize> = (0..3).filter(|&k| h[k] > 1000).collect();
    // (A body that truly can't move, the world holds still: its walks are refused.)
    if order.is_empty() { v.ext16.search = None; v.ext16.going = 0; return act; }
    if matches!(act, Act::Flee { .. } | Act::Strike(_) | Act::Brace) { return act; }
    order.sort_by_key(|&k| (std::cmp::Reverse(h[k]), k));
    // (b)
    let srcs: Vec<(usize, i64, Handle)> = order.iter().filter_map(|&k| pull_source(v, k, f).map(|(d, hd)| (k, d, hd))).collect();
    if let Some(&(k, d, hd)) = srcs.first() {
        v.ext16.search = None;
        // (An act already for a believed source of a need past the cap, within reach, stands.)
        let ok = |g: Handle| order.iter().any(|&j| pull_source_ok(v, j, f, g));
        if let Act::WalkTo(g) | Act::Drink(g) | Act::Eat(g) = act { if ok(g) { v.ext16.going = 0; return act; } }
        let a = match k { 0 => Act::Drink(hd), 1 => Act::Eat(hd), _ => if FeltSecs(d) <= NEAR_S { act } else { Act::WalkTo(hd) } };
        v.ext16.going = walk_key(a);
        return a;
    }
    // (c)
    let still = match act { Act::Walk { secs, .. } => secs == 0, Act::WalkTo(g) => v.mental.find(g).is_none_or(|i| dist_s(v.mental.known[i].x - v.mental.me.0, v.mental.known[i].y - v.mental.me.1) <= NEAR_S), Act::Eat(g) | Act::Drink(g) => v.ext16.tried.iter().any(|t| t.0 == g.0), _ => true };
    // (Not for hunger: with nothing known in reach, a starving body rests.)
    let next = order.iter().copied().find(|&k| k != 1);
    // (`harm3`: a search under way for that need holds until it sees a source of it; only a drink
    // or meal in reach goes first (a flight, strike or brace already has).)
    let held = harm3 && next.is_some_and(|k| v.ext16.search.is_some_and(|x| x.need as usize == k) && !sees_source(v, k));
    if held {
        let in_reach = match act { Act::Eat(g) | Act::Drink(g) => !v.ext16.tried.iter().any(|t| t.0 == g.0) && v.mental.find(g).is_some_and(|i| v.mental.known[i].view && FeltSecs(v.mental.known[i].secs as i64) <= NEAR_S), _ => false };
        if in_reach { v.pm[PM_ATE] += 1; v.ext16.going = 0; return act; }
        if !still { v.pm[PM_HELD] += 1; }
    } else if !still { v.ext16.going = 0; return act; }
    let Some(need) = next else { v.ext16.search = None; v.ext16.going = 0; return act };
    let need = need as u8;
    let me = (cell(v.mental.me.0), cell(v.mental.me.1));
    let tick = v.mental.tick();
    let seed = v.scene.seed;
    let mut st = match v.ext16.search { Some(x) if x.need == need => x, _ => { v.pm[PM_STARTS] += 1; HarmSearch { need, x: me.0, y: me.1, since: tick, n: 0, wp: v.p.m.search_point(seed, tick, 0, me) } } };
    v.pm[PM_SEARCH] += 1;
    // (A waypoint reached, or a walk to it that went nowhere or was refused: the next.)
    let stuck = v.ext16.going >> 62 != 0 && (f.body.walked.secs == 0 || f.outcomes.iter().any(|o| matches!(o, Outcome::Refused(g) if g.0 == 0)));
    let mut tries = 0;
    while ((st.wp.0 - me.0).abs().max((st.wp.1 - me.1).abs()) <= 1 || (stuck && tries == 0)) && tries < 16 {
        st.n += 1; st.wp = v.p.m.search_point(seed, st.since, st.n, (st.x, st.y)); tries += 1;
    }
    v.ext16.search = Some(st);
    let (dx, dy) = (st.wp.0 as i64 * CELL - v.mental.me.0, st.wp.1 as i64 * CELL - v.mental.me.1);
    let a = Act::Walk { bearing: bearing(dx, dy) as u16, secs: dist(dx, dy) as u32 };
    v.ext16.going = walk_key(a);
    a
}
/// `harm3`: does the mind see a source of the need (0 water, 1 food, 2 shelter) now, at any
/// distance: a thing in view, of a kind that answers it, whose look shows some (`pull_source_ok`'s
/// test without the reach and the sources tried lately)? Then the held search lets go: (b) takes
/// it if it is in reach, else the mind's own walks stand as under `harm2`.
fn sees_source(v: &Villager, need: usize) -> bool {
    let (m, mind) = (&v.mental, &v.p.m);
    let want = match need { 0 => mind.roles.food, 1 => mind.roles.food2, _ => u32::MAX };
    m.known.iter().any(|k| k.view && k.fixed && k.kind != NO_KIND && (k.kind as usize) < mind.kinds.len() && {
        let kd = &mind.kinds[k.kind as usize];
        let answers = if need == 2 { kd.shelter } else { want != u32::MAX && kd.edible && kd.concept == want };
        let holds = match need { 0 => k.look.water.is_none_or(|x| x > 0) && !k.look.cracked, 1 => k.look.fruit.is_some_and(|x| x > 0), _ => true };
        answers && holds
    })
}
/// `harm2`: is this handle a source of the need (0 water, 1 food, 2 shelter) that I believe holds
/// some, within the walking time left? A thing in my map that stays put, of a kind that answers
/// the need (the mind's own kinds: an appetite's edible object, or shelter), whose last look shows
/// some: water in it and not cracked, or nothing of what it holds (water believed by its kind, as
/// the founding walk's far lakes are); food seen on it; a shelter always. Not one this layer gave
/// in vain lately (`MentalExt16`), nor a walk the world refused lately; no further away (felt
/// seconds of walking) than the walking time left (`BodyState::harm_w`).
fn pull_source_ok(v: &Villager, need: usize, f: &Feed, g: Handle) -> bool {
    let (m, mind) = (&v.mental, &v.p.m);
    let r = &mind.roles;
    let want = match need { 0 => r.food, 1 => r.food2, _ => u32::MAX };
    let Some(i) = m.find(g) else { return false };
    let k = &m.known[i];
    if !k.fixed || k.kind == NO_KIND || (k.kind as usize) >= mind.kinds.len() { return false; }
    let kd = &mind.kinds[k.kind as usize];
    let answers = if need == 2 { kd.shelter } else { want != u32::MAX && kd.edible && kd.concept == want };
    let holds = match need { 0 => k.look.water.is_none_or(|x| x > 0) && !k.look.cracked, 1 => k.look.fruit.is_some_and(|x| x > 0), _ => true };
    let now = m.clock;
    answers && holds && !v.ext16.tried.iter().any(|t| t.0 == g.0) && !v.ext5.refused.iter().any(|t| t.0 == g.0 && now < t.1 + REFUSED_S) && dist(k.x - m.me.0, k.y - m.me.1) <= f.body.harm_w[need] as i64
}

/// The danger channel's reflex: get away from heat or thick, growing smoke. Read at every
/// hazard sub-step; a reflex also makes the mind think at its next chance.
pub fn reflex(v: &mut Villager, d: &Danger) -> Option<Act> { reflex_with(v, d, &BridgeCfg::default()) }
/// The reflex, with `flee2` (note 04): heat from upwind (within `UPWIND` of where the wind comes
/// from) means I'm in a fire's head path: flee across the wind, to the side away from the heat,
/// a little downwind of square, rather than straight downwind with the head.
pub fn reflex_with(v: &mut Villager, d: &Danger, cfg: &BridgeCfg) -> Option<Act> {
    if v.mental.dead { return None; }
    if d.heat >= 1_000 || d.heat_ahead >= 1_500 || (d.smoke >= 500 && d.growing) {
        v.mental.wake = true; v.mental.stats.reflexes += 1; v.mental.asleep_since = 0;
        let run = d.heat >= 2_500 || d.heat_ahead >= 2_500;
        if cfg.flee2 && v.ext2.wind >= 20 && d.heat > 0 {
            let wf = v.ext2.wind_from as i32;
            let off = (d.from as i32 - wf + 2048).rem_euclid(4096) - 2048;
            if off.abs() <= UPWIND {
                // Across the wind, on the side away from the heat, turned a little downwind.
                let side = if off > 0 { -1 } else { 1 };
                let go = (wf + 2048 - side * (1024 - ACROSS_TILT)).rem_euclid(4096);
                return Some(Act::Flee { from: ((go + 2048) % 4096) as u16, run });
            }
        }
        return Some(Act::Flee { from: d.from, run });
    }
    None
}
/// `flee2`: heat this close to upwind (4096ths of a turn: 60°) puts me in a head's path; the flight
/// goes this far downwind of square across (22.5°).
pub const UPWIND: i32 = 683;
pub const ACROSS_TILT: i32 = 256;
/// `night2`: a walk is spared by the night rule only this long into the darkness (felt seconds).
pub const NIGHT_WALK_MAX: u64 = 60 * CELL as u64;

/// One perception update: take in the feed and, if the schedule calls for it, think. Returns the
/// body's new act (`None`: carry on with what it is doing).
pub fn step(v: &mut Villager, f: &Feed, cfg: &BridgeCfg) -> Option<Do> { step_with(v, f, cfg, &[]) }
/// Note 18 (`fast3`): bit of `step_with`'s `social`, per body: it ate this tick.
pub const SOC_ATE: u8 = 1;
/// ... and it was fasting at its last think (`MentalExt9::fasting`).
pub const SOC_FASTING: u8 = 2;
/// `step`, with what others are seen doing (`fast3`: per body, `SOC_*` bits, read only for people
/// this mind has in view; empty otherwise).
pub fn step_with(v: &mut Villager, f: &Feed, cfg: &BridgeCfg, social: &[u8]) -> Option<Do> {
    if v.mental.dead { return None; }
    // (`larder8`: a meal at my own larder in this feed, and what the larder showed me before it.)
    let l8 = if cfg.larder8 { larder8_meal(v, f) } else { None };
    let why = take_in_pw(v, f, cfg.touch, cfg.shore5, cfg.fear > 0, cfg.pilotweigh.then_some(cfg.pilotmap), cfg.hearth_name);
    if cfg.larder8 { larder8_sense(v, l8); }
    if cfg.stage2 { stage2_sense(v, f); }
    // (`harm1`: past their old cap the felt needs follow the body to its lethal limits.)
    if cfg.harm1 { felt_harm(v, f); }
    // (`harm2`: what became of the source or walk the pull gave last.)
    if cfg.harm2 { note_pull(v, f); }
    if cfg.flee2 { v.ext2.wind_from = f.air.from; v.ext2.wind = f.air.wind; }
    // (`debtsleep`: the body's sleep debt over this feed.)
    if cfg.debt_sleep || cfg.night_mind { debt_feel(&mut v.ext20, f.body.asleep, f.felt_secs as i64); }
    // (`nightmind`: the debt is what the mind feels as its body's.)
    // (`nightmind`: the debt is what the mind feels as its body's, and the body clock, set by the
    // dusk seen, is what it feels as drowsiness.)
    if cfg.night_mind {
        clock_feel(&mut v.ext27, v.mental.clock, f.light.level as i32);
        let (i, s, dr) = (v.p.i, v.ext20.s / 1000, clock_drowsy(&v.ext27, v.mental.clock, v.ext20.s / 1000));
        let sc = &mut v.scene;
        if sc.debt.len() <= i { sc.debt.resize(i + 1, 0); sc.drowsy_by.resize(i + 1, 0); }
        sc.debt[i] = s; sc.drowsy_by[i] = dr;
    }
    // (`relief`: what eased a need over this feed is learnt.)
    if cfg.relief { relief_learn(v, f.body.asleep, cfg.relief_only, &f.touch); }
    // (`foresee`: the night expected here, and the night under way.)
    if cfg.foresee { if cfg.foresee2 { foresee2(v, f, cfg.wayback) } else { foresee(v, f) } }
    // (`wayback`: the light as seen.)
    if cfg.wayback { wayback_light(v, f); }
    if cfg.store2 || cfg.hearth2 { judge_sightings(v, f, cfg); }
    // (`made1`: a store seen holding water is remembered as a store.)
    if cfg.made1 { note_made(v, f); }
    if cfg.refused || cfg.onway { note_refused(v, f, cfg); }
    if cfg.floor3 { note_floor(v, f); }
    // (WO23, `aggr`: a blow felt and whom it is blamed on; fights seen.)
    if cfg.aggr != 0 { let hunger = needs(v)[1]; super::conflict::sense(v, f, cfg.aggr, hunger); }
    // (`forage1`: what this feed tells the forage layer.)
    if cfg.forage1 { super::forage::sense(v, f, social); }
    // (The follow-ups to 22.11: what this feed tells `wild::teach`.)
    if cfg.nuttell || cfg.herdtell || cfg.teach { super::teach::sense(v, f, cfg); }
    // (`words2`: a word shown to me.)
    if cfg.words2 { if cfg.words3 { super::words::see(v, f); super::words::sense3(v, f); } else { super::words::sense(v, f); } }
    // (`arousal2`: an arrival a world-side rule walked to doesn't make a route familiar.)
    if cfg.sched == Sched::Arousal && !(cfg.arousal2 && v.ext2.rule_act) { count_trips(v, f); }
    let light = light_of(f);
    let tick = v.mental.tick();
    // Asleep: wake at daylight after a night's sleep, when rested, or when something wakes me.
    if f.body.asleep {
        if v.mental.asleep_since == 0 { v.mental.asleep_since = v.mental.clock.saturating_sub(f.felt_secs as u64); }
        let slept = v.mental.clock - v.mental.asleep_since;
        let day = light.level >= 150;
        let nap = slept <= CELL as u64 && day;
        // (`nightmind`: waking is the body's: the debt down to the clock's lower threshold, and no
        // rule of daylight or of hours slept; the light acts only through the senses.)
        let rested = if cfg.night_mind { v.ext20.s / 1000 <= clock_thresholds(&v.ext27, v.mental.clock).1 } else { nap || (day && slept >= 4 * 3600) || slept >= 12 * 3600 };
        let woken = rested || f.events.iter().any(|e| matches!(e, Sensed::Heard { .. })) || f.body.pain > 100 || f.body.core_mc < 35_500 || v.mental.wake
            // (`rest3`: a need close to killing wakes me.)
            || (cfg.lethal && (f.body.life_h as i32) < crate::mind::LETHAL_HOURS && (!cfg.wake2 || knows_way(v, f)))
            // (`harm1`: so does a felt need past its old cap.)
            || (cfg.harm1 && harmed(&needs(v)) && (!cfg.wake2 || knows_way(v, f)))
            // (`harm2`: and a need past its old cap by the body, known way or not: it never stands still.)
            || (cfg.harm2 && harmed_body(v, f));
        if !woken { v.mental.stats.skipped += 1; return None; }
        if slept >= 3 * 3600 {
            SENSED_LIGHT.with(|c| c.set(Some(light)));
            let s: Sense = v.scene.sense(v.p.i, true);
            if cfg.fast3 { fast3_set(v); fast3_episodes(v); }
            v.p.night(&s);
            // (Note 16: seeded beliefs fade with disuse, as learnt links do.)
            if cfg.bfire || cfg.bfasting { let l = belief_links(&v.p, cfg.bfire, cfg.bfasting); v.p.m.fade_links(&l); }
            // (Note 17: and belief-fast2's.)
            if cfg.fast2 { let l = fast2_links(&v.p); v.p.m.fade_links(&l); }
            // (Note 18: belief-fast3's night.)
            if cfg.fast3 { fast3_night(v); }
            // (WO23, `aggr`: the norms fade with disuse, as seeded beliefs do.)
            if cfg.aggr != 0 { let l = super::conflict::norm_links(v); v.p.m.fade_links(&l); }
            SENSED_LIGHT.with(|c| c.set(None));
            v.mental.stats.nights += 1;
        }
        v.mental.asleep_since = 0;
    } else { v.mental.asleep_since = 0; }
    if light.level < NIGHT_DARK { if v.mental.dark_since == 0 { v.mental.dark_since = v.mental.clock.max(1); } } else { v.mental.dark_since = 0; }
    let nd = needs(v);
    let tod = tod_of(light) as u8;
    let think = match cfg.sched {
        Sched::Coarse => true,
        Sched::Events => {
            let mut w = why;
            if w.is_none() && v.mental.wake { w = Some(W_REFLEX); }
            if w.is_none() && nd.iter().zip(v.mental.needs.iter()).any(|(a, b)| (a - b).abs() >= NEED_WAKE) { w = Some(W_NEED); }
            if w.is_none() && tod != v.mental.tod { w = Some(W_LIGHT); }
            if w.is_none() && tick >= (v.mental.last_think / CELL as u64) as u32 + MAX_GAP { w = Some(W_GAP); }
            if w.is_none() {
                // The mind's own reflexes (stage 5's wake-up rules): a creature in sight, something
                // coming at me, what my intent is about, a walk ended.
                SENSED_LIGHT.with(|c| c.set(Some(light)));
                let s = v.scene.sense(v.p.i, false);
                SENSED_LIGHT.with(|c| c.set(None));
                if v.p.m.reflex(&s) || v.p.m.ended(&s) { w = Some(W_MIND); }
            }
            if let Some(k) = w { v.mental.stats.woken_by[k] += 1; }
            w.is_some()
        }
        Sched::Arousal => {
            // Interrupts (12.34): a reflex, being spoken or shouted to, an act's end, a need that
            // jumped, a creature or a person appearing close, the mind's own reflexes.
            // (`arousal2`: a creature or flame within a tick's walk, as a person; only an act's end,
            // not each mouthful or drink, interrupts.)
            let a2 = cfg.arousal2;
            let close = f.events.iter().any(|e| matches!(e, Sensed::Appeared { at, look, .. } if ((look.stuff == Stuff::Fur || look.stuff == Stuff::Flame) && (!a2 || (at.secs as i64) < CELL)) || (look.stuff == Stuff::Skin && (at.secs as i64) < CELL)));
            let ended = if a2 { f.outcomes.iter().any(|o| !matches!(o, Outcome::Ate { .. } | Outcome::Drank { .. })) } else { why == Some(W_DONE) };
            let mut w = None;
            if v.mental.wake { w = Some(W_REFLEX); }
            if w.is_none() && why == Some(W_HEARD) { w = why; }
            if w.is_none() && ended { w = Some(W_DONE); }
            if w.is_none() && close { w = Some(W_SEEN); }
            if w.is_none() && nd.iter().zip(v.mental.needs.iter()).any(|(a, b)| (a - b).abs() >= 2 * NEED_WAKE) { w = Some(W_NEED); }
            if w.is_none() {
                SENSED_LIGHT.with(|c| c.set(Some(light)));
                let s = v.scene.sense(v.p.i, false);
                SENSED_LIGHT.with(|c| c.set(None));
                if v.p.m.reflex(&s) || v.p.m.ended(&s) { w = Some(W_MIND); }
            }
            // Otherwise the background rate: a gap that follows arousal.
            let (gap, sit) = arousal_gap(v, &nd, v.mental.ext.last_act);
            v.mental.ext.time_sit[sit] += f.felt_secs as u64;
            let due = tick >= (v.mental.last_think / CELL as u64) as u32 + gap;
            if w.is_none() && due { w = Some(W_GAP); }
            if let Some(k) = w { v.mental.stats.woken_by[k] += 1; v.mental.ext.by_sit[if k == W_GAP { sit } else { SIT_INTERRUPT }] += 1; }
            w.is_some()
        }
    };
    v.mental.wake = false;
    if !think {
        v.mental.stats.skipped += 1;
        // Carry on eating while hungry and there's food (stage 3's body rule between thinks).
        return None;
    }
    // Upkeep for the ticks the mind didn't think (what an idle tick would have done).
    let last = (v.mental.last_think / CELL as u64) as u32;
    if cfg.sched != Sched::Coarse && tick > last + 1 { for t in last + 1..tick { v.p.m.upkeep(t); } }
    v.mental.last_think = v.mental.clock;
    v.mental.needs = nd; v.mental.tod = tod;
    v.mental.stats.thinks += 1;
    // How far the mind expects to see now (cells): its daylight sight, shrinking in dim light, so
    // it isn't surprised by what darkness hides.
    v.p.m.geo.sight = (SIGHT_DAY * (light.level * 3).min(1000) / 1000).max(1);
    if cfg.seeing { v.p.m.seeing = seeing(v, f); }
    if cfg.here_walk { v.p.m.here_cells = here_cells(v, f); }
    // (`wayback`: the nights this mind expects, for this think.)
    if cfg.wayback { let gap = match cfg.sched { Sched::Events => MAX_GAP, Sched::Arousal => CALM_GAP, Sched::Coarse => 1 }; v.p.m.tonight = wayback_nights(v, gap); }
    // (`feltthings`: the things the body already stands at, by the world's own test.)
    if v.p.m.cfg.felt_things != [u32::MAX; 7] { v.p.m.here_things = v.mental.known.iter().filter(|k| k.id != 0 && k.view && f.here.binary_search(&k.h).is_ok()).map(|k| k.id).collect(); }
    // (`wake2`: a need close to killing counts only with a way to meet it that I know.)
    if cfg.lethal { v.p.m.life_h = if cfg.wake2 && (f.body.life_h as i32) < crate::mind::LETHAL_HOURS && !knows_way(v, f) { u16::MAX } else { f.body.life_h }; }
    let e = match cfg.sched { Sched::Events => MAX_GAP, Sched::Arousal => CALM_GAP, Sched::Coarse => 1 };
    if let Some(l) = v.p.village.as_mut() { l.every = 1; l.base_every = e; }
    if cfg.sched != Sched::Coarse { v.p.m.phase = (e - tick % e) % e; }
    SENSED_LIGHT.with(|c| c.set(Some(light)));
    // (Note 16, `fear`: what was in sight at the think before this one, and the pain it felt.)
    let fear_pre = (cfg.fear > 0).then(|| (v.p.m.prev_pain, v.p.m.last.percepts.iter().map(|p| (p.node, p.kind)).collect::<Vec<_>>()));
    // (Note 17, `fast2`: the season percept, for disgust and guilt.)
    if cfg.fast2 { v.p.m.fast = crate::mind::Fast { on: true, season: cfg.fast_now, ..Default::default() }; }
    // (Note 18, `fast3`: the fasting time cued, from the landmark and from others seen fasting.)
    let pain3 = v.p.m.prev_pain;
    if cfg.fast3 { fast3_before(v, cfg.fast_now, social, tod); }
    // (Note 19, `fast4`: the mind reports which belief links had both ideas on the mind.)
    if cfg.fast4 { v.p.m.fast.v4 = true; }
    // (`emptyfade`: the season band the mind's own day lengths give it, `forage::season`.)
    if v.p.m.cfg.empty_fade.is_some() { v.p.m.season = v.ext10.band; }
    let deed = crate::village::life::think(&mut v.p, &v.scene);
    if let Some((pain0, before)) = fear_pre { fear_learn(v, cfg.fear, pain0, &before, tick); }
    if cfg.fast3 { fast3_after(v, cfg.fast_now, social, tod, pain3); }
    if cfg.fast2 || cfg.fast3 {
        let f = std::mem::take(&mut v.p.m.fast);
        let x = &mut v.ext8;
        let d = crate::wild::sim::by_day(tod as usize) as usize;
        if f.outcome != 0 { x.weighed[d] += 1; }
        match f.outcome { crate::mind::FAST_REFUSED => x.refused[d] += 1, crate::mind::FAST_OUTWEIGHED => x.outweighed[d] += 1, crate::mind::FAST_DESPERATE => x.desperate[d] += 1, _ => {} }
    }
    // (`floor3`: a stay at a desperate floor's source "here": the source, by the sight the mind
    // thought with.)
    let floor = if cfg.floor3 && matches!(deed.action, None | Some(Action::Stay)) { here_floor(v) } else { None };
    // (`floor4`: with no such source, the floor's place centre, when there is no thing there.)
    let centre = if cfg.floor4 && floor.is_none() && matches!(deed.action, None | Some(Action::Stay)) { here_centre(v) } else { None };
    SENSED_LIGHT.with(|c| c.set(None));
    if cfg.seeing { v.p.m.seeing = Seeing::default(); }
    if cfg.here_walk { v.p.m.here_cells.clear(); }
    v.p.m.here_things.clear();
    // (`wayback`: the place the night sent me toward this think, if any, is held; otherwise none is.)
    // (A drink, a bite or a pause on the way keeps it; a walk elsewhere, being there, or dark ends it.)
    if let Some(n) = v.p.m.tonight.take() {
        let (px, py) = (v.scene.people[v.p.i].x, v.scene.people[v.p.i].y);
        let here = v.p.m.place_index_at(px, py).map(|pi| v.p.m.place_nodes[pi]);
        let x = &mut v.ext26;
        match n.chosen.get() {
            Some((p, g)) => { x.held = if x.hold == p { x.held.max(g) } else { g }; x.hold = p; }
            None => if !x.lit || here == Some(x.hold) || matches!(deed.action, Some(Action::WalkTo { .. })) { x.hold = u32::MAX; x.held = 0; },
        }
    }
    let d = translate(v, deed, f, cfg, floor, centre);
    if cfg.sched == Sched::Arousal { v.mental.ext.last_act = d.act; }
    Some(d)
}

/// Note 05 (12.42): what this mind's seeing can judge now, from its senses only. How far it can
/// see: its daylight sight (`SIGHT_DAY`, a belief), shrinking in dim light to nothing in the dark,
/// halved in heavy rain, and nothing when the feed came while asleep; in thousandths of a cell. What it can't make out: things in view
/// whose look carries no reading of what they hold (a plant too far off to see its fruit).
fn seeing(v: &Villager, f: &Feed) -> Seeing {
    let level = (f.light.level as i32 * 3).min(1000);
    let mut sight = SIGHT_DAY * 1000 * level / 1000;
    if f.air.rain > 300 { sight /= 2; }
    // (Eyes shut: what this feed brought was sensed asleep, so nothing in it was seen.)
    if f.body.asleep { sight = 0; }
    let mut unclear: Vec<u32> = v.mental.known.iter().filter(|k| k.view && k.id != 0 && !contents_seen(&k.look)).map(|k| k.id).collect();
    unclear.sort_unstable(); unclear.dedup();
    Seeing { sight, unclear }
}
/// Does this look say what the thing holds (fruit on a plant, meat on a carcass, water in a pool)?
fn contents_seen(l: &Look) -> bool {
    match l.stuff { Stuff::Leaf | Stuff::Meat => l.fruit.is_some(), Stuff::Water => l.water.is_some(), _ => true }
}

/// `herewalk`: the cells of the mind's map holding something in view that the body already stands
/// at (`Feed::here`, by the world's own test): a walk to one of them is done before it begins.
fn here_cells(v: &Villager, f: &Feed) -> Vec<(i32, i32)> {
    let mut c: Vec<(i32, i32)> = v.mental.known.iter().filter(|k| k.view && f.here.binary_search(&k.h).is_ok()).map(|k| (cell(k.x), cell(k.y))).collect();
    c.sort_unstable(); c.dedup();
    c
}

/// A deed of today's minds, as an act on the interface.
/// (Tests, lead note q5f8: the act the bridge makes of a mind's action, as a think's deed would carry
/// it with no desperate floor, through every layer after it.)
pub fn translate_action(v: &mut Villager, a: Action, f: &Feed, cfg: &BridgeCfg) -> Act { translate(v, pw::Deed { action: Some(a), ..Default::default() }, f, cfg, None, None).act }
fn translate(v: &mut Villager, d: pw::Deed, f: &Feed, cfg: &BridgeCfg, floor: Option<Handle>, centre: Option<(i32, i32)>) -> Do {
    let m = &v.mental;
    let say = d.say.map(|(words, to, vol)| {
        let db = crate::people::sound::voice_db(vol) / 10;
        let face = to.and_then(|j| m.faces.iter().find(|x| x.1 as usize == j).map(|x| x.0)).unwrap_or(0);
        Speech { words, loud: db as i16, to: face }
    });
    // (`walkcell`: a walk the mind chose for a need goes to a thing that answers it, not to any
    // thing at that spot.)
    let mind = &v.p.m;
    let walk_for = if cfg.walkcell { mind.walk_for } else { None };
    let serves = |k: &Known| walk_for.is_none_or(|w| (k.kind as usize) < mind.kinds.len() && mind.kinds[k.kind as usize].edible && mind.kinds[k.kind as usize].concept == w);
    let walk_thing = mind.walk_thing;
    let walk_to = |x: i32, y: i32| -> Act {
        // (`feltthings`: a walk to a thing in sight goes to that thing.)
        if let Some(k) = walk_thing.and_then(|id| m.by_id(id)).map(|k| &m.known[k]).filter(|k| k.view) { return Act::WalkTo(k.h); }
        // A thing I know at that spot (in view, or a place, which stays put): walk to it.
        // (`floor5`: not a thing that moves of itself: a herd, a predator or a person.)
        let at = m.known.iter().filter(|k| k.kind != NO_KIND && cell(k.x) == x && cell(k.y) == y && (k.view || k.fixed) && !(cfg.floor5 && !k.fixed && matches!(k.look.stuff, Stuff::Fur | Stuff::Skin)) && serves(k)).min_by_key(|k| (!k.view, k.secs, k.h));
        if let Some(k) = at { return Act::WalkTo(k.h); }
        let (dx, dy) = (x as i64 * CELL - m.me.0, y as i64 * CELL - m.me.1);
        Act::Walk { bearing: bearing(dx, dy) as u16, secs: dist(dx, dy) as u32 }
    };
    let thing = |id: u32| m.by_id(id).map(|k| &m.known[k]);
    let person = |id: u32| { let j = pw::person_of(id, v.scene.people.len())?; let face = m.faces.iter().find(|x| x.1 as usize == j)?.0; m.known.iter().find(|k| k.look.stuff == Stuff::Skin && k.look.face == face && k.view).map(|k| k.h) };
    let mut act = match d.action.unwrap_or(Action::Stay) {
        Action::Stay | Action::Freeze => Act::Stay,
        Action::WalkTo { x, y } => walk_to(x, y),
        Action::Flee { from_x, from_y, speed } => Act::Flee { from: bearing(from_x as i64 * CELL - m.me.0, from_y as i64 * CELL - m.me.1) as u16, run: speed >= 3 },
        Action::Eat { entity } => match thing(entity) { Some(k) if k.kind == Kind::Water.k() => Act::Drink(k.h), Some(k) => Act::Eat(k.h), None => Act::Stay },
        Action::Snap { entity } => match thing(entity).map(|k| k.h).or_else(|| person(entity)) { Some(h) => Act::Strike(h), None => Act::Stay },
        Action::Sleep => Act::Sleep,
        Action::Hold { .. } => Act::Brace,
        Action::Call => Act::Stay,
        Action::Charge { entity, x, y } => match thing(entity).filter(|k| k.view) { Some(k) => Act::WalkTo(k.h), None => walk_to(x, y) },
        // (`stand`: lying, the mind chose to get up.)
        Action::GetUp => Act::GetUp,
        // (The hands, lead note q5f8: no mind chooses these yet. A gather is the body's pick-up of
        // that thing; a put-down at a thing is putting the load down there. A hearth has no name in
        // a mind (`Known::id` 0), so no mind can put wood on one yet.)
        Action::Gather { entity } => match thing(entity) { Some(k) => Act::PickUp(k.h), None => Act::Stay },
        Action::PutDown { entity } => match thing(entity) { Some(_) => Act::PutDown, None => Act::Stay },
        // (Fire, lead note mqw1 piece 2: no mind chooses these yet. A light or a tend is the body's own
        // act at that hearth, named since `hearthname`; at anything else, or a thing it doesn't know,
        // it is a stay. Whether it catches is the world's answer.)
        Action::Light { entity } => match thing(entity).filter(|k| hearthlike(&k.look)) { Some(k) => Act::LightFire(k.h), None => Act::Stay },
        Action::Tend { entity } => match thing(entity).filter(|k| hearthlike(&k.look)) { Some(k) => Act::Tend(k.h), None => Act::Stay },
    };
    let say = if matches!(d.action, Some(Action::Call)) && say.is_none() { Some(Speech { words: crate::people::talk::Say::Help, loud: 80, to: 0 }) } else { say };
    // (`floor3`: in place of a stay at a desperate need's source, eat or drink it, walking there.)
    let mut floor_act = false;
    if let (Some(h), Act::Stay) = (floor, act) {
        let water = m.find(h).is_some_and(|k| m.known[k].kind == Kind::Water.k());
        act = if water { Act::Drink(h) } else { Act::Eat(h) };
        floor_act = true;
    }
    // (`floor4`: in place of a stay for a desperate floor at a place's centre with nothing known
    // there, walk to the centre.)
    let mut centre_walk = false;
    if let (Some((x, y)), Act::Stay) = (centre, act) {
        let (dx, dy) = (x as i64 * CELL - v.mental.me.0, y as i64 * CELL - v.mental.me.1);
        if dist(dx, dy) > CELL / 8 { act = Act::Walk { bearing: bearing(dx, dy) as u16, secs: dist(dx, dy) as u32 }; centre_walk = true; }
    }
    // "At camp" is a cell; the hut is where shelter and the fire are. Staying or lying down in
    // the hut's cell means going to the hut.
    if matches!(act, Act::Stay | Act::Sleep) && !cfg.no_hut {
        if let Some(k) = m.known.iter().filter(|k| k.view && k.look.roof && (k.secs as i64) <= CELL * 2 / 3).min_by_key(|k| (k.secs, k.h)) { if if cfg.here_walk { f.here.binary_search(&k.h).is_err() } else { k.secs > 8 } { act = Act::WalkTo(k.h); } }
    }
    // Standing at water washes (today's minds were cleaned by the world for standing there).
    if act == Act::Stay {
        if let Some(k) = m.known.iter().filter(|k| k.view && k.kind == Kind::Water.k() && (k.secs as i64) <= CELL).min_by_key(|k| (k.secs, k.h)) { if f.body.dirt >= 100 && (!cfg.soak2 || f.air.temp_dc >= WASH_WARM) { act = Act::Wash(k.h); } }
    }
    // (`onway`: a bite or a drink out of reach doesn't turn back a walk under way.)
    if cfg.onway { act = on_way(v, act, f, cfg.shore5); }
    // (`floor4`: a desperate walk under way is carried on.)
    // (`floor5`: never in place of (a)'s walk to a place's centre.)
    if cfg.floor4 && !(cfg.floor5 && centre_walk) { act = hold_course(v, act, f, cfg.floor5, cfg.shore5); }
    // (`shore5`: while thirst is pressing and the greater need, a walk to a lake, the mind's or one
    // carried on, is a walk to drink there, which the world does anywhere by that lake's water.)
    if cfg.shore5 {
        let m = &v.mental;
        if let Act::WalkTo(h) = act { if m.needs[0] >= HUNT_THIRST && m.needs[0] >= m.needs[1] && m.find(h).is_some_and(|k| m.known[k].kind == Kind::Water.k() && lakelike(&m.known[k].look)) { act = Act::Drink(h); } }
    }
    // (`forage1`: a hungry mind free to forage walks to where it expects food; it answers an ask.)
    let mut say = say;
    if cfg.forage1 { let (a, s2) = super::forage::act(v, act, f, say, if cfg.forage3 { super::forage::NET_BACK } else if cfg.forage2 { super::forage::NET_HOME } else { super::forage::NET_OFF }); act = a; say = s2; }
    // (The follow-ups to 22.11: a ground answered, a child taught, nut news told, a ground asked.)
    if cfg.nuttell || cfg.herdtell || cfg.teach { say = super::teach::act(v, f, say, cfg); }
    // (`words2`: with nothing else to say, a landmark named to my child.)
    if cfg.words2 { say = super::words::act(v, say, cfg.words3); }
    let mind_act = act;
    // (`harm1`: a need past its old cap leaves the mind's act to the mind: no practice takes the
    // body elsewhere, whatever is in hand.)
    let harm = cfg.harm1 && harmed(&v.mental.needs);
    // (`store7`: the store's shortfall recruits an adult whose own practice's stock is at its goal;
    // the store then goes before that practice.)
    let mut recruited = false;
    if !harm && cfg.store7 && cfg.winter && v.mental.round.is_none() && recruit(v, f, cfg) {
        let a = store_food7(v, act, f, cfg.store2, cfg.store3, cfg.store4, cfg.yield5, cfg.nuttell, true);
        if a != act { act = a; recruited = true; v.ext14.ticks += 1; v.ext14.ev += 1; }
    }
    if !harm && cfg.chores && (!cfg.jobs || matches!(v.mental.ext.job, JOB_WOOD | JOB_FIRE)) { act = chores(v, act, f, cfg.fire_choice); }
    let before_tend = act;
    if !harm && cfg.hearth2 && v.mental.ext.job == JOB_FIRE { act = tend_home(v, act, f, cfg.yield5, cfg.woodnear, cfg.wood2, cfg.wood3, cfg.fire_choice); }
    // (`firechoice`: lighting a hearth is the mind's to weigh.)
    if !harm && cfg.fire_choice { act = fire_choice(v, act, f); }
    // (`store6`: a fire-tender joins the store only when the hearth needs nothing: its practice
    // left the act alone, and the stack it last saw is at its goal; nuts in hand still go home.)
    let tender_free = !(cfg.store6 && cfg.hearth2 && v.mental.ext.job == JOB_FIRE) || f.body.nuts_kj > 0
        || (act == before_tend && v.ext3.stack >= if cfg.wood2 { WOOD2_FULL_KG } else { HEARTH_GOAL });
    // (`store3`: in a village without a well, carriers, while the hut's water store was last seen
    // at least half full, and hunters join the store; a hunter's practice still goes for a herd
    // close enough to stalk.)
    let joins = cfg.store3 && v.ext4.joins && match v.mental.ext.job {
        // (`carry2`: by the village's own store alone.)
        // (`made1`: a store is known by memory as well as by its look.)
        JOB_CARRIER if cfg.carry2 => f.body.water_ml == 0 && home_store(&v.mental, made(v, cfg)).is_none_or(|k| v.mental.known[k].look.water.is_some_and(|x| x >= 500)),
        JOB_CARRIER => f.body.water_ml == 0 && v.mental.known.iter().filter(|k| storelike(k, made(v, cfg))).all(|k| k.look.water.is_some_and(|x| x >= 500)),
        JOB_HUNTER => true, _ => false };
    if !harm && cfg.winter && v.mental.round.is_none() && !recruited && (joins || (matches!(v.mental.ext.job, JOB_WOOD | JOB_FIRE | JOB_NONE) && !(cfg.hearth2 && v.mental.ext.job == JOB_FIRE && !cfg.store5) && tender_free)) { act = store_food(v, act, f, cfg.store2, cfg.store3, cfg.store4, cfg.yield5, cfg.nuttell); }
    // (`store3`: nuts in hand go home before water is fetched or game is hunted.)
    if !harm && f.body.skin && !(cfg.store3 && f.body.nuts_kj > 0) && !recruited { act = carry_water(v, act, f, cfg.yield5, cfg.carry2, cfg.made1); }
    if !harm && cfg.hunters && v.mental.ext.job == JOB_HUNTER && !(cfg.store3 && f.body.nuts_kj > 0) { act = hunt_practice(v, act, f, cfg.hunters2, cfg.hunters3, cfg.yield5, cfg.hunters4, cfg.huntcap); }
    // (`wood2`: dead wood picked up on the way home, and brought to the hearth.)
    // (`wood3`: by anyone passing, with room for it.)
    if !harm && (cfg.wood2 || cfg.wood3) && cfg.hearth2 { act = wood_home(v, act, f, cfg.wood3); }
    if !harm { act = wander(v, act, f, cfg.wander2, cfg.refused, cfg.stage2); }
    // (`harm2`: a need past its old cap never stands still: (b) the nearest believed source in
    // reach, else (c) a search.)
    let raw = cfg.harm2 && harmed_body(v, f);
    if cfg.harm2 { act = pull(v, act, f, cfg.harm3); }
    // (`refused`: a walk the world refused lately is held back: the body stays.)
    if cfg.refused {
        let k = walk_key4(act, cfg.floor4);
        let now = v.mental.clock;
        if k != 0 && v.ext5.refused.iter().any(|r| r.0 == k && now < r.1 + REFUSED_S) { act = Act::Stay; v.ext5.held = true; }
    }
    if cfg.refused || cfg.onway { v.ext5.going = act; v.ext5.mind_going = act == mind_act && walk_key(act) != 0; }
    if floor_act && walk_key(act) == floor.map_or(0, |h| h.0) { v.ext6.going = walk_key(act); v.ext6.fired = true; }
    if cfg.arousal2 { v.ext2.rule_act = act != mind_act; }
    // Night falls on the body: some hours into the dark, a body not fleeing, eating or drinking
    // lies down where it is (today's minds had a world that put everyone to sleep at night).
    let m = &v.mental;
    // (`night2`: a walk is spared only in the first hours of darkness.)
    // (`harm1`: while a need is past its old cap, any walk is spared, at any hour.)
    // (`harm2`: so, by the body, whether or not the mind knows a way.)
    let walk_spared = (matches!(act, Act::WalkTo(_)) && !(cfg.night2 && m.clock >= m.dark_since + NIGHT_WALK_MAX)) || ((harm || raw) && matches!(act, Act::Walk { .. } | Act::WalkTo(_)));
    if !cfg.no_night && !cfg.night_mind && m.dark_since > 0 && m.clock >= m.dark_since + NIGHT_AFTER && !walk_spared && !matches!(act, Act::Flee { .. } | Act::Eat(_) | Act::Drink(_) | Act::Strike(_)) { act = Act::Sleep; }
    // (`debtsleep`: a body that has fallen asleep on its debt stays asleep where it is until the
    // debt is slept down, unless fleeing or striking.)
    if cfg.debt_sleep && v.ext20.forced && !matches!(act, Act::Flee { .. } | Act::Strike(_)) { act = Act::Sleep; }
    // (WO23, `aggr`: the last word: a contest under way, or one a want starts.)
    let (act, say) = if cfg.aggr != 0 { let hunger = needs(v)[1]; let seed = v.p.m.who as u64; super::conflict::act(v, f, cfg.aggr, act, say, hunger, seed) } else { (act, say) };
    Do { act, say }
}

/// Chores (a hand-written layer, switch `chores`): today's minds have no idea of fire. Carrying
/// wood past a hearth, feed it (light it if out); passing dead wood with empty hands, pick some up.
/// (`firechoice`, `no_light`: no hearth is lit here; carried wood is still put on.)
fn chores(v: &mut Villager, act: Act, f: &Feed, no_light: bool) -> Act {
    if !matches!(act, Act::Stay | Act::Walk { .. } | Act::WalkTo(_)) { return act; }
    let m = &mut v.mental;
    let near = |k: &&Known| k.view && (k.secs as i64) <= CELL / 2;
    if f.body.carrying_g > 0 {
        if let Some(k) = m.known.iter().filter(near).filter(|k| hearthlike(&k.look)).min_by_key(|k| (k.secs, k.h)) {
            m.stats.chores += 1;
            return if k.look.glow == 0 && !no_light { Act::LightFire(k.h) } else { Act::Tend(k.h) };
        }
    } else if let Some(k) = m.known.iter().filter(near).filter(|k| !no_light && hearthlike(&k.look) && k.look.glow == 0 && k.look.fruit.is_some_and(|x| x > 0)).min_by_key(|k| (k.secs, k.h)) {
        // A cold hearth with wood stacked by it: light it.
        m.stats.chores += 1;
        return Act::LightFire(k.h);
    } else if matches!(act, Act::Stay | Act::Walk { .. }) && f.light.level >= 300 {
        if let Some(k) = m.known.iter().filter(near).filter(|k| k.look.stuff == Stuff::Wood && k.look.size >= 4).min_by_key(|k| (k.secs, k.h)) {
            m.stats.chores += 1;
            return Act::PickUp(k.h);
        }
    }
    act
}

/// Note 07: take note of what this feed let me judge (`store2`: a nut tree's nuts, seen close
/// enough to make them out; `hearth2`: the home hearth's stack of wood, seen close enough; and a
/// wood found bare when I went to pick it up).
fn judge_sightings(v: &mut Villager, f: &Feed, cfg: &BridgeCfg) {
    let home = (ORIGIN * CELL, ORIGIN * CELL);
    // (`wood3`: what I fed the home hearth myself, and wood I picked up; measures by job.)
    if cfg.wood3 && cfg.hearth2 {
        let j = (v.mental.ext.job as usize).min(5);
        for o in &f.outcomes {
            match *o {
                Outcome::Fed { h, g } if g > 0 => {
                    let Some(k) = v.mental.find(h) else { continue };
                    let kn = &v.mental.known[k];
                    if hearthlike(&kn.look) && dist(kn.x - home.0, kn.y - home.1) <= 2 * CELL {
                        let x = &mut v.ext17;
                        x.own_g = x.own_g.saturating_add(g as u32); x.ev[W3_FED + j] = x.ev[W3_FED + j].saturating_add(g as u32);
                    }
                }
                Outcome::Got { h, g } if g > 0 && !matches!(v.mental.ext.job, JOB_FIRE | JOB_WOOD) => {
                    if v.mental.find(h).is_some_and(|k| v.mental.known[k].look.stuff == Stuff::Wood) { v.ext17.ev[W3_PASSED] = v.ext17.ev[W3_PASSED].saturating_add(g as u32); }
                }
                _ => {}
            }
        }
    }
    for e in &f.events {
        let (h, look) = match e { Sensed::Appeared { h, look, .. } | Sensed::Changed { h, look } => (*h, *look), _ => continue };
        let Some(fr) = look.fruit else { continue };
        if cfg.store2 && look.stuff == Stuff::Leaf && look.size == 3 {
            let s = &mut v.ext3.nuts_seen;
            match s.binary_search_by_key(&h, |x| x.0) { Ok(k) => s[k].1 = fr, Err(k) => s.insert(k, (h, fr)) }
        }
        if cfg.hearth2 && hearthlike(&look) {
            if let Some(k) = v.mental.find(h) { let kn = &v.mental.known[k]; if dist(kn.x - home.0, kn.y - home.1) <= 2 * CELL {
                // (`wood3`: the stack higher than when I last saw it, by more than I fed it myself
                // since: someone brought wood today.)
                if cfg.wood3 {
                    let day = (v.mental.clock / 86_400) as u16 + 1;
                    let x = &mut v.ext17;
                    if x.seen && fr as i64 * 1000 > v.ext3.stack as i64 * 1000 + x.own_g as i64 + W3_MARGIN_G { x.brought = day; }
                    x.seen = true; x.own_g = 0;
                }
                v.ext3.stack = fr as i32;
            } }
        }
    }
    if cfg.hearth2 {
        let day = (v.mental.clock / 86_400) as u16;
        for o in &f.outcomes {
            if let Outcome::Failed(h) = *o {
                if v.mental.find(h).is_some_and(|k| v.mental.known[k].look.stuff == Stuff::Wood) {
                    let s = &mut v.ext3.bare;
                    match s.binary_search_by_key(&h, |x| x.0) { Ok(k) => s[k].1 = day, Err(k) => s.insert(k, (h, day)) }
                }
            }
        }
    }
}

/// Note 09: take note of walks the world refused (`refused`: their key and the felt time; old
/// notes dropped), and count down a walk on a bearing under way.
fn note_refused(v: &mut Villager, f: &Feed, cfg: &BridgeCfg) {
    let now = v.mental.clock;
    let x = &mut v.ext5;
    if let Act::Walk { bearing, secs } = x.going { x.going = Act::Walk { bearing, secs: secs.saturating_sub(f.felt_secs) }; }
    if !cfg.refused { return; }
    x.refused.retain(|r| now < r.1 + REFUSED_S);
    for o in &f.outcomes {
        let Outcome::Refused(h) = *o else { continue };
        let k = if h.0 == 0 { if matches!(x.going, Act::Walk { .. }) { walk_key4(x.going, cfg.floor4) } else { 0 } } else { h.0 };
        if k == 0 { continue; }
        match x.refused.iter_mut().find(|r| r.0 == k) { Some(r) => r.1 = now, None => x.refused.push((k, now)) }
    }
}

/// Note 11 (`floor3`): take note of the source this layer gave last: done when eaten or drunk
/// from; failed or refused, not given again for `REFUSED_S` (old notes dropped).
fn note_floor(v: &mut Villager, f: &Feed) {
    let now = v.mental.clock;
    let x = &mut v.ext6;
    x.tried.retain(|r| now < r.1 + REFUSED_S);
    if x.going == 0 { return; }
    for o in &f.outcomes {
        match *o {
            Outcome::Ate { h, .. } | Outcome::Drank { h, .. } if h.0 == x.going => { x.going = 0; }
            Outcome::Failed(h) | Outcome::Refused(h) if h.0 == x.going || h.0 == 0 => {
                let k = x.going;
                match x.tried.iter_mut().find(|r| r.0 == k) { Some(r) => r.1 = now, None => x.tried.push((k, now)) }
                x.going = 0;
            }
            _ => {}
        }
    }
}
/// Note 11 (`floor3`): after a think that chose to stay, the source of a desperate need the mind
/// counts as "here" (12.37's floor, `Mind::desperate_floors`, with a target within a cell of
/// me), as a thing it knows at that spot of a kind answering a desperate need (the most pressing
/// need first, then the highest floor, the nearest, the lowest handle), not tried in vain lately.
fn here_floor(v: &Villager) -> Option<Handle> {
    let s = v.scene.sense(v.p.i, true);
    let mind = &v.p.m;
    let fx = &s.body;
    let r = &mind.roles;
    let mut wants: Vec<(i32, u32)> = [(fx.hunger, r.food), (fx.hunger2, r.food2)].into_iter().filter(|&(n, w)| w != u32::MAX && n >= crate::mind::DESPERATE_AT).collect();
    if wants.is_empty() { return None; }
    wants.sort_by_key(|&(n, w)| (std::cmp::Reverse(n), w));
    let floors = mind.desperate_floors(&s, &|_| 0, 0);
    let mut here: Vec<(i64, (i32, i32))> = floors.iter().filter(|x| (x.2.0 - fx.x).abs().max((x.2.1 - fx.y).abs()) <= 1).map(|x| (x.1, x.2)).collect();
    if here.is_empty() { return None; }
    here.sort_by_key(|&(fl, (x, y))| (std::cmp::Reverse(fl), (x - fx.x).abs().max((y - fx.y).abs()), x, y));
    let m = &v.mental;
    let tried = |h: Handle| v.ext6.tried.iter().any(|r| r.0 == h.0);
    for &(_, want) in &wants {
        for &(_, (tx, ty)) in &here {
            let k = m.known.iter().filter(|k| k.kind != NO_KIND && (k.kind as usize) < mind.kinds.len() && mind.kinds[k.kind as usize].edible && mind.kinds[k.kind as usize].concept == want)
                .filter(|k| (k.fixed || k.view) && cell(k.x) == tx && cell(k.y) == ty && !tried(k.h))
                .min_by_key(|k| (dist(k.x - m.me.0, k.y - m.me.1), k.h));
            if let Some(k) = k { return Some(k.h); }
        }
    }
    None
}

/// Note 12 (`floor4`): after a think that chose to stay, the centre (a cell) of a place a desperate
/// need's floor points at within a cell of me, where the mind knows no thing of a kind answering
/// that need (the most pressing need first, then the highest floor, the nearest, the lowest
/// cell), as `here_floor` reads the floors; none if every such place has a thing it knows.
fn here_centre(v: &Villager) -> Option<(i32, i32)> {
    let s = v.scene.sense(v.p.i, true);
    let mind = &v.p.m;
    let fx = &s.body;
    let r = &mind.roles;
    let mut wants: Vec<(i32, u32)> = [(fx.hunger, r.food), (fx.hunger2, r.food2)].into_iter().filter(|&(n, w)| w != u32::MAX && n >= crate::mind::DESPERATE_AT).collect();
    if wants.is_empty() { return None; }
    wants.sort_by_key(|&(n, w)| (std::cmp::Reverse(n), w));
    let floors = mind.desperate_floors(&s, &|_| 0, 0);
    let mut here: Vec<(i64, (i32, i32))> = floors.iter().filter(|x| (x.2.0 - fx.x).abs().max((x.2.1 - fx.y).abs()) <= 1).map(|x| (x.1, x.2)).collect();
    if here.is_empty() { return None; }
    here.sort_by_key(|&(fl, (x, y))| (std::cmp::Reverse(fl), (x - fx.x).abs().max((y - fx.y).abs()), x, y));
    let m = &v.mental;
    for &(_, want) in &wants {
        for &(_, (tx, ty)) in &here {
            let known = m.known.iter().any(|k| k.kind != NO_KIND && (k.kind as usize) < mind.kinds.len() && mind.kinds[k.kind as usize].edible && mind.kinds[k.kind as usize].concept == want && (k.fixed || k.view) && cell(k.x) == tx && cell(k.y) == ty);
            if !known { return Some((tx, ty)); }
        }
    }
    None
}

/// Note 12 (`floor4`): while thirst or hunger is desperate, a walk the mind chose and the body is
/// still on (it moved last tick, nothing ended it, a walk on a bearing has distance left) is
/// carried on in place of a walk, eat or drink elsewhere the mind now asks for (not one within
/// reach), unless the walk under way is to water and hunger now exceeds thirst by
/// `COURSE_MARGIN`, or is to something else and thirst exceeds hunger by as much.
/// (`five`, `floor5`: a walk on a bearing under way gives way to a walk, eat or drink to a thing,
/// and otherwise turns as a walk to a thing other than water does; before, it never turned.)
/// (`nearer`, `shore5`, note 15: a new eat or drink for the same need as the walk under way gives
/// way to it when its target is nearer in my map than the walk's.)
fn hold_course(v: &Villager, act: Act, f: &Feed, five: bool, nearer: bool) -> Act {
    let x = &v.ext5;
    let m = &v.mental;
    if !matches!(act, Act::Walk { .. } | Act::WalkTo(_) | Act::Eat(_) | Act::Drink(_)) { return act; }
    if m.needs[0].max(m.needs[1]) < crate::mind::DESPERATE_AT { return act; }
    if !x.mind_going || f.body.walked.secs == 0 { return act; }
    let gk = walk_key(x.going);
    if gk == 0 || gk == walk_key(act) || walk_key4(x.going, true) == walk_key4(act, true) { return act; }
    if let Act::Walk { secs: 0, .. } = x.going { return act; }
    let ended = f.outcomes.iter().any(|o| match *o { Outcome::Arrived(g) | Outcome::Ate { h: g, .. } | Outcome::Drank { h: g, .. } | Outcome::Failed(g) | Outcome::Refused(g) => g.0 == gk || g.0 == 0, _ => false });
    if ended { return act; }
    if let Act::WalkTo(h) | Act::Eat(h) | Act::Drink(h) = act { if m.find(h).is_some_and(|k| m.known[k].view && FeltSecs(m.known[k].secs as i64) <= NEAR_S) { return act; } }
    if five && matches!(x.going, Act::Walk { .. }) && matches!(act, Act::WalkTo(_) | Act::Eat(_) | Act::Drink(_)) { return act; }
    let to_water = match x.going { Act::WalkTo(g) | Act::Eat(g) | Act::Drink(g) => m.find(g).is_some_and(|k| m.known[k].look.stuff == Stuff::Water || m.known[k].kind == Kind::Water.k()), _ => false };
    if nearer && nearer_same(v, act) { return act; }
    let turn = if to_water { m.needs[1] > m.needs[0] + COURSE_MARGIN } else { (matches!(x.going, Act::WalkTo(_) | Act::Eat(_)) || (five && matches!(x.going, Act::Walk { .. }))) && m.needs[0] > m.needs[1] + COURSE_MARGIN };
    if turn { return act; }
    x.going
}

/// Note 09 (`onway`, the action layer): the mind chose to eat or drink something out of the
/// body's reach (a walk to it), while the body is still on a walk or such an approach the mind
/// chose before (it moved last tick, and nothing ended it): the body carries on, unless this is
/// a drink, thirst is the greater need, and the walk under way isn't to water.
/// (`nearer`, `shore5`, note 15: not when the eat or drink is for the same need as the walk under
/// way and nearer, `nearer_same`.)
fn on_way(v: &Villager, act: Act, f: &Feed, nearer: bool) -> Act {
    let x = &v.ext5;
    let (Act::Eat(h) | Act::Drink(h)) = act else { return act };
    if !x.mind_going || f.body.walked.secs == 0 { return act; }
    let gk = walk_key(x.going);
    if gk == h.0 { return act; }
    if let Act::Walk { secs: 0, .. } = x.going { return act; }
    let ended = f.outcomes.iter().any(|o| match *o { Outcome::Arrived(g) | Outcome::Ate { h: g, .. } | Outcome::Drank { h: g, .. } | Outcome::Failed(g) | Outcome::Refused(g) => g.0 == gk || g.0 == 0, _ => false });
    if ended { return act; }
    let m = &v.mental;
    let near = m.find(h).is_some_and(|k| m.known[k].view && FeltSecs(m.known[k].secs as i64) <= NEAR_S);
    if near { return act; }
    let to_water = match x.going { Act::WalkTo(g) | Act::Eat(g) | Act::Drink(g) => m.find(g).is_some_and(|k| m.known[k].look.stuff == Stuff::Water || m.known[k].kind == Kind::Water.k()), _ => false };
    if matches!(act, Act::Drink(_)) && m.needs[0] > m.needs[1] && !to_water { return act; }
    if nearer && nearer_same(v, act) { return act; }
    x.going
}

/// Note 15 (`shore5`): is `act` an eat or drink for the same need as the walk under way (a drink
/// while that walk is to water; a meal while it is to food: an eat, or a walk to something else
/// while hunger is the greater need) whose target is nearer in my map than the walk's?
fn nearer_same(v: &Villager, act: Act) -> bool {
    let (m, x) = (&v.mental, &v.ext5);
    let (Act::Eat(h) | Act::Drink(h), Act::WalkTo(g) | Act::Eat(g) | Act::Drink(g)) = (act, x.going) else { return false };
    let to_water = m.find(g).is_some_and(|k| m.known[k].look.stuff == Stuff::Water || m.known[k].kind == Kind::Water.k());
    let same = match act { Act::Drink(_) => to_water, _ => !to_water && (matches!(x.going, Act::Eat(_)) || (matches!(x.going, Act::WalkTo(_)) && m.needs[1] >= m.needs[0])) };
    let far = |h: Handle| m.find(h).map(|k| dist(m.known[k].x - m.me.0, m.known[k].y - m.me.1));
    matches!((same, far(h), far(g)), (true, Some(a), Some(b)) if a < b)
}

/// Note 07 (`wake2`, 12.44): does this mind know a way to meet the need that is closest to killing
/// its body, that it can reach in the hours left (its own map, its own beliefs: `Mind::knows_way`)?
fn knows_way(v: &Villager, f: &Feed) -> bool {
    let (x, y) = (cell(v.mental.me.0), cell(v.mental.me.1));
    v.p.m.knows_way(f.body.life_need, f.body.life_h, x, y)
}

/// The fire-tenders' practice (note 07, switch `hearth2`; a hand-written world-side rule, 12.39:
/// today's minds have no idea of fire): a tender carrying wood takes it to the home hearth (the
/// hearth it knows by its hut) and feeds it, lighting it if it is out; one at the home hearth
/// lights it if it is out with wood on it, at any hour; by day, while the stack was last seen
/// under `HEARTH_GOAL`, it picks up wood in reach, or walks to the nearest wood it knows within
/// `STORE_REACH` of home that it hasn't found bare in the last 3 days. Fleeing, eating, drinking,
/// sleep and a walk while thirst or hunger is pressing come first.
/// (`yield5`, note 14: while thirst or hunger is pressing and nothing is in hand to deliver, the
/// mind's act stands, whatever it is.)
/// (`wood2`: the stack's goal is three days' burning, a dedicated run is made only while it is
/// under a day's, and to a stand within `WOOD2_NEAR` of home first.)
/// (`wood3`: a dedicated run is made only while nobody else has brought wood today, as far as the
/// tender saw: `MentalExt17::brought`.)
/// (`firechoice`, `no_light`: it no longer lights the hearth; it still brings wood and puts it on.)
fn tend_home(v: &mut Villager, act: Act, f: &Feed, yield5: bool, near: bool, wood2: bool, wood3: bool, no_light: bool) -> Act {
    let pressing = v.mental.needs[0] >= HUNT_THIRST || v.mental.needs[1] >= HUNT_THIRST;
    if yield5 && pressing && f.body.carrying_g == 0 && f.body.water_ml == 0 && f.body.meat_kj == 0 && f.body.nuts_kj == 0 { return act; }
    let free = matches!(act, Act::Stay | Act::Walk { .. } | Act::Wash(_)) || (matches!(act, Act::WalkTo(_)) && !pressing);
    if !free || f.body.water_ml > 0 || f.body.meat_kj > 0 || f.body.nuts_kj > 0 { return act; }
    let home = (ORIGIN * CELL, ORIGIN * CELL);
    let stack = v.ext3.stack;
    let day = (v.mental.clock / 86_400) as u16;
    let m = &mut v.mental;
    let Some(hk) = m.known.iter().filter(|k| k.fixed && hearthlike(&k.look) && dist(k.x - home.0, k.y - home.1) <= 2 * CELL).min_by_key(|k| (dist(k.x - home.0, k.y - home.1), k.h)) else { return act };
    let (hh, at, glow) = (hk.h, hk.view && (hk.secs as i64) <= 20, hk.look.glow);
    // (`woodnear`: a load not yet full is filled at the stand in reach before going home.)
    if near && f.body.carrying_g > 0 && f.body.carrying_g < WOOD_LOAD_G && !at {
        let bare = &v.ext3.bare;
        let ok = |k: &Known| bare.binary_search_by_key(&k.h, |x| x.0).map_or(true, |q| day >= bare[q].1 + 3);
        if let Some(k) = m.known.iter().filter(|k| k.view && (k.secs as i64) <= 20 && k.fixed && k.look.stuff == Stuff::Wood && k.look.size >= 4).filter(|k| ok(k)).min_by_key(|k| (k.secs, k.h)) { m.stats.chores += 1; return Act::PickUp(k.h); }
    }
    if f.body.carrying_g > 0 {
        m.stats.chores += 1;
        return if at { if glow == 0 && !no_light { Act::LightFire(hh) } else { Act::Tend(hh) } } else { Act::WalkTo(hh) };
    }
    if !no_light && at && glow == 0 && stack > 0 { m.stats.chores += 1; return Act::LightFire(hh); }
    if (f.light.level as i32) < DAYLIGHT || stack >= if wood2 { WOOD2_FULL_KG } else { HEARTH_GOAL } { return act; }
    let bare = &v.ext3.bare;
    let ok = |k: &Known| bare.binary_search_by_key(&k.h, |x| x.0).map_or(true, |q| day >= bare[q].1 + 3);
    let wood = |k: &&Known| k.fixed && k.look.stuff == Stuff::Wood && k.look.size >= 4 && dist_s(k.x - home.0, k.y - home.1) <= STORE_REACH;
    // (`wood2`: wood in reach is taken while the stack is under a day's burning, or on the way home;
    // otherwise it would turn a walk elsewhere into a walk home.)
    let take = !wood2 || stack < WOOD2_RUN_KG || homeward(m, act);
    if take { if let Some(k) = m.known.iter().filter(|k| k.view && (k.secs as i64) <= 20).filter(wood).filter(|k| ok(k)).min_by_key(|k| (k.secs, k.h)) { m.stats.chores += 1; return Act::PickUp(k.h); } }
    // (`woodnear`: a wood run under way is held to until the stand is reached, rather than given up
    // for the mind's walk elsewhere and taken up again when it stays: a tender went to and fro
    // between a stand and the mind's place, a tick each way, for hours.)
    if near {
        if let (Act::WalkTo(g), Act::WalkTo(_)) = (v.ext5.going, act) {
            let ended = f.outcomes.iter().any(|o| matches!(*o, Outcome::Arrived(x) | Outcome::Failed(x) | Outcome::Refused(x) | Outcome::Got { h: x, .. } if x == g));
            if !ended && m.find(g).is_some_and(|k| wood(&&m.known[k]) && ok(&m.known[k])) { m.stats.chores += 1; return Act::WalkTo(g); }
        }
    }
    if !matches!(act, Act::Stay | Act::Walk { .. } | Act::Wash(_)) { return act; }
    // (`wood2`: a dedicated run only while the stack is under a day's burning.)
    if wood2 && stack >= WOOD2_RUN_KG { return act; }
    // (`wood3`: others brought wood today: the tender waits for it rather than walks for it.)
    let today = (m.clock / 86_400) as u16 + 1;
    if wood3 && v.ext17.brought == today { v.ext17.ev[W3_HELD] = v.ext17.ev[W3_HELD].saturating_add(1); return act; }
    let me = m.me;
    // (`woodnear`: the stand with the shortest way there and home.)
    let cost = |k: &Known| if near { dist(k.x - me.0, k.y - me.1) + dist(k.x - home.0, k.y - home.1) } else { dist(k.x - me.0, k.y - me.1) };
    // (`wood2`: near camp first.)
    let pick = |r: FeltSecs| m.known.iter().filter(wood).filter(|k| ok(k) && dist_s(k.x - home.0, k.y - home.1) <= r).min_by_key(|k| (cost(k), k.h)).map(|k| k.h);
    let got = if wood2 { pick(WOOD2_NEAR).or_else(|| pick(STORE_REACH)) } else { pick(STORE_REACH) };
    if let Some(h) = got {
        m.stats.chores += 1;
        if wood3 && walk_key(v.ext5.going) != h.0 { v.ext17.ev[W3_RUNS] = v.ext17.ev[W3_RUNS].saturating_add(1); }
        return Act::WalkTo(h);
    }
    act
}

/// `wood2`: is this act a walk home (to a place the mind knows within two cells of its hut)?
fn homeward(m: &Mental, act: Act) -> bool {
    let home = (ORIGIN * CELL, ORIGIN * CELL);
    match act { Act::WalkTo(h) => m.find(h).is_some_and(|j| dist(m.known[j].x - home.0, m.known[j].y - home.1) <= 2 * CELL), _ => false }
}

/// `wood2`: wood on the way home (a hand-written world-side rule, like the tenders' practice:
/// today's minds have no idea of fire). An adult of a village other than a fire-tender (whose
/// practice does this itself), walking home from elsewhere by day with hands free, while the stack
/// it last saw is under `WOOD2_FULL_KG`, picks up dead wood it passes (a stand it knows that adds
/// at most `WOOD2_DETOUR` to its way, not found bare in the last 3 days). With wood in hand,
/// walking home or staying near home, it takes it to the home hearth and feeds it (lighting it if
/// it is out), first filling its load at a stand in reach. Fleeing, eating, drinking, sleep
/// and a walk for a pressing need other than home come first.
/// (`wood3`: fire-tenders too, after their own practice; and a hand free or room in the load is
/// enough: wood under a full load, whatever else is in hand. Wood held with another load for home
/// is taken to the hearth first, wherever the walk was going: the practices that take water, meat
/// and nuts home, and the store's gathering, wait for free hands.)
fn wood_home(v: &mut Villager, act: Act, f: &Feed, wood3: bool) -> Act {
    if v.mental.round.is_some() || v.mental.ext.job == JOB_CHILD || (!wood3 && v.mental.ext.job == JOB_FIRE) { return act; }
    if !matches!(act, Act::Stay | Act::Walk { .. } | Act::WalkTo(_)) { return act; }
    let home = (ORIGIN * CELL, ORIGIN * CELL);
    let day = (v.mental.clock / 86_400) as u16;
    let stack = v.ext3.stack;
    let bare = &v.ext3.bare;
    let m = &mut v.mental;
    let pressing = m.needs[0] >= HUNT_THIRST || m.needs[1] >= HUNT_THIRST;
    let Some(hk) = m.known.iter().filter(|k| k.fixed && hearthlike(&k.look) && dist(k.x - home.0, k.y - home.1) <= 2 * CELL).min_by_key(|k| (dist(k.x - home.0, k.y - home.1), k.h)) else { return act };
    let (hh, at, glow) = (hk.h, hk.view && (hk.secs as i64) <= 20, hk.look.glow);
    let homeward = homeward(m, act);
    let me = m.me;
    let from_home = dist(me.0 - home.0, me.1 - home.1);
    let ok = |k: &Known| bare.binary_search_by_key(&k.h, |x| x.0).map_or(true, |q| day >= bare[q].1 + 3);
    let stand = |k: &&Known| k.fixed && k.look.stuff == Stuff::Wood && k.look.size >= 4 && ok(k);
    if f.body.carrying_g > 0 {
        if pressing && !homeward { return act; }
        if at { m.stats.chores += 1; return if glow == 0 { Act::LightFire(hh) } else { Act::Tend(hh) }; }
        if homeward && f.body.carrying_g < WOOD_LOAD_G {
            if let Some(k) = m.known.iter().filter(stand).filter(|k| k.view && (k.secs as i64) <= 20).min_by_key(|k| (k.secs, k.h)) { m.stats.chores += 1; return Act::PickUp(k.h); }
        }
        // (`wood3`: with another load for home in hand too (water, meat, nuts), the wood goes to the
        // hearth first: the practices that take those home wait for free hands.)
        let other = f.body.water_ml > 0 || f.body.meat_kj > 0 || f.body.nuts_kj > 0;
        if homeward || (matches!(act, Act::Stay | Act::Walk { .. }) && from_home <= 2 * CELL) || (wood3 && other) { m.stats.chores += 1; return Act::WalkTo(hh); }
        return act;
    }
    if !homeward || pressing || stack >= WOOD2_FULL_KG || (f.light.level as i32) < DAYLIGHT || from_home <= 2 * CELL { return act; }
    if !wood3 && (f.body.water_ml > 0 || f.body.meat_kj > 0 || f.body.nuts_kj > 0) { return act; }
    let detour = |k: &Known| dist(k.x - me.0, k.y - me.1) + dist(k.x - home.0, k.y - home.1) - from_home;
    if let Some(k) = m.known.iter().filter(stand).filter(|k| FeltSecs(detour(k)) <= WOOD2_DETOUR).min_by_key(|k| (detour(k), k.h)) { m.stats.chores += 1; return Act::PickUp(k.h); }
    act
}

/// The autumn store (a hand-written practice, note 06, switch `winter`; today's minds have no idea
/// of storing): someone with nuts in hand takes them home and puts them in the larder its founding
/// named as its village's (`BUSH0`); by day, one free to (not fleeing, eating, drinking, sleeping
/// or walking for a pressing need) gathers at a nut tree in view with nuts on it while the larder
/// was last seen holding less than
/// `STORE_GOAL`; or, when free and nuts are about (a nut tree it knows was last seen with nuts),
/// walks to the nearest nut tree it knows that wasn't last seen bare (trees within
/// `STORE_REACH` of home only). A nut tree is told by its
/// look (a leafy tree, size 3); nuts only show in autumn, so the practice needs no calendar.
/// (`store3`, note 08: the goal is the village's, by its size; nuts are about when the village
/// knows of a tree near home with nuts seen on it lately (`MentalExt4::told`) as well as by my own
/// sightings; I go to the nearest such tree.)
/// (`yield5`, note 14: while thirst or hunger is pressing and nothing is in hand to deliver, the
/// mind's act stands, whatever it is.)
fn store_food(v: &mut Villager, act: Act, f: &Feed, two: bool, three: bool, four: bool, yield5: bool, nuttell: bool) -> Act { store_food7(v, act, f, two, three, four, yield5, nuttell, false) }
/// `store_food`; `water_ok` (`store7`): water in the skin that has no store to go to doesn't keep
/// the carrier from the store.
#[allow(clippy::too_many_arguments)]
fn store_food7(v: &mut Villager, act: Act, f: &Feed, two: bool, three: bool, four: bool, yield5: bool, nuttell: bool, water_ok: bool) -> Act {
    let pressing = v.mental.needs[0] >= HUNT_THIRST || v.mental.needs[1] >= HUNT_THIRST;
    if yield5 && pressing && f.body.nuts_kj == 0 { return act; }
    let free = matches!(act, Act::Stay | Act::Walk { .. } | Act::Wash(_)) || (matches!(act, Act::WalkTo(_)) && !pressing);
    if !free || f.body.carrying_g > 0 || (f.body.water_ml > 0 && !water_ok) || f.body.meat_kj > 0 { return act; }
    let m = &mut v.mental;
    let seen = &v.ext3.nuts_seen;
    // (`store3`: a tree the village told of is near home, wherever my map puts it.)
    let told_of = |h: Handle| three && v.ext4.told.binary_search_by_key(&h, |x| x.0).is_ok();
    let larder = |k: &&Known| k.fixed && k.look.stuff == Stuff::Leaf && k.look.size == 1 && k.id == crate::village::runs::BUSH0;
    if f.body.nuts_kj > 0 {
        // (`store2`: a load is gathered whole, a mouthful a tick, while a tree in reach has nuts
        // and there is daylight; only then is it taken home. The first version took each
        // mouthful home as soon as the mind's next think came.)
        if two && (f.body.nuts_kj as i32) < if four { STORE4_LOAD_KJ } else { NUT_LOAD_KJ } && (f.light.level as i32) >= DAYLIGHT {
            let home = (ORIGIN * CELL, ORIGIN * CELL);
            if let Some(k) = m.known.iter().filter(|k| k.view && (k.secs as i64) <= 20 && k.fixed && k.look.stuff == Stuff::Leaf && k.look.size == 3 && k.look.fruit.is_some_and(|x| x > 0) && (dist_s(k.x - home.0, k.y - home.1) <= STORE_REACH || told_of(k.h))).min_by_key(|k| (k.secs, k.h)) {
                m.stats.chores += 1;
                return Act::PickUp(k.h);
            }
        }
        let Some(ld) = m.known.iter().filter(larder).min_by_key(|k| (!k.view, k.secs, k.h)) else { return act };
        m.stats.chores += 1;
        return if ld.view && (ld.secs as i64) <= 20 { Act::PutDown } else { Act::WalkTo(ld.h) };
    }
    // (`store2`: "by day" is any daylight, `DAYLIGHT`, as a short, overcast autumn day still is.)
    if (f.light.level as i32) < if two { DAYLIGHT } else { 300 } { return act; }
    // (`store2`: what is put by for winter counts towards the goal.)
    let goal = if three && v.ext4.goal > 0 { v.ext4.goal } else { STORE_GOAL };
    if m.known.iter().filter(larder).any(|k| k.look.fruit.is_some_and(|x| x as i32 + if two { k.look.water.unwrap_or(0) as i32 } else { 0 } >= goal)) { return act; }
    // (Nut trees within reach of home only: a day's gathering, and home by night.)
    let home = (ORIGIN * CELL, ORIGIN * CELL);
    let tree = |k: &&Known| k.fixed && k.look.stuff == Stuff::Leaf && k.look.size == 3 && (dist_s(k.x - home.0, k.y - home.1) <= STORE_REACH || told_of(k.h));
    if let Some(k) = m.known.iter().filter(|k| k.view && k.look.fruit.is_some_and(|x| x > 0)).filter(tree).min_by_key(|k| (k.secs, k.h)) {
        m.stats.chores += 1;
        return if (k.secs as i64) <= 20 { Act::PickUp(k.h) } else { Act::WalkTo(k.h) };
    }
    if !matches!(act, Act::Stay | Act::Walk { .. } | Act::Wash(_)) { return act; }
    // Nuts are about (a tree I know was last seen with nuts on it): go to the nearest tree I know
    // that wasn't last seen bare.
    // (`store2`: by the last sighting that could judge it, not one from too far off to see nuts.)
    let last = |k: &Known| -> Option<u16> { if two { seen.binary_search_by_key(&k.h, |x| x.0).ok().map(|q| seen[q].1) } else { k.look.fruit } };
    let me = m.me;
    if three {
        // (`store3`: the nearest tree with nuts by the village's word or my own last sighting, unless
        // the village's word, newer, is that it's bare.)
        let told = &v.ext4.told;
        let word = |h: Handle| told.binary_search_by_key(&h, |x| x.0).ok().map(|q| told[q].1);
        let mut best: Option<(i64, Handle)> = told.iter().filter(|t| t.1 > 0).map(|t| (dist(t.2 - me.0, t.3 - me.1), t.0)).min();
        for k in m.known.iter().filter(tree).filter(|k| last(k).is_some_and(|x| x > 0) && word(k.h) != Some(0)) {
            let c = (dist(k.x - me.0, k.y - me.1), k.h);
            if best.is_none_or(|b| c < b) { best = Some(c); }
        }
        let Some((_, h)) = best else { return act };
        m.stats.chores += 1;
        // (`nuttell`: a told tree not in my map is walked to on a bearing, to where I was told.)
        if nuttell && m.find(h).is_none() {
            if let Ok(q) = told.binary_search_by_key(&h, |x| x.0) { let (dx, dy) = (told[q].2 - me.0, told[q].3 - me.1); return Act::Walk { bearing: bearing(dx, dy) as u16, secs: dist(dx, dy) as u32 }; }
        }
        return Act::WalkTo(h);
    }
    if !m.known.iter().filter(tree).any(|k| last(k).is_some_and(|x| x > 0)) { return act; }
    if let Some(k) = m.known.iter().filter(tree).filter(|k| last(k) != Some(0)).min_by_key(|k| (dist(k.x - me.0, k.y - me.1), k.h)) { m.stats.chores += 1; return Act::WalkTo(k.h); }
    act
}
/// `winter`: the store aims at this many units of the larder's look (1.5 MJ each: 9 GJ), and
/// uses nut trees within this many felt seconds' walk of home (about 5 km).
pub const STORE_GOAL: i32 = 6_000;
pub const STORE_REACH: FeltSecs = FeltSecs(4_000);
/// `store2`: a full load of nuts (kJ), as the world's `NUT_LOAD` (the bridge names no world module).
pub const NUT_LOAD_KJ: i32 = 30_000;
/// `store4`: a storer's load, as the world's `STORE4_LOAD`.
pub const STORE4_LOAD_KJ: i32 = 60_000;

/// `store7`: is this adult free for the store's demand? By the rule `store6` gives the
/// fire-tenders, its own job's practice comes first while that practice has a shortfall of its
/// own, and a load in hand is delivered first:
/// - fire-tenders and wood-gatherers (with `hearth2`): the hearth stack it last saw is under the
///   stack's goal;
/// - carriers: the village's water store, as it last saw it, is low (under half, carrying's own
///   test). A carrier that knows no store of its own (an empty store looks like bare earth, so a
///   store once drained drops out of its map as a store) has no stock to fill, and water in its
///   skin has nowhere to go: neither holds it back. (With `made1` a drained store stays known,
///   so this is left to a carrier that has never seen its store hold water.)
/// - hunters and those with no job have no stock of their own.
/// Nuts in hand always go home. Whether the larder is short is the store's own test
/// (`store_food`), so nothing here duplicates it.
fn recruit(v: &Villager, f: &Feed, cfg: &BridgeCfg) -> bool {
    let m = &v.mental;
    if m.ext.job == JOB_CHILD { return false; }
    if f.body.nuts_kj > 0 { return true; }
    let water_to = water_home(m, cfg.carry2, made(v, cfg));
    if f.body.carrying_g > 0 || f.body.meat_kj > 0 || (f.body.water_ml > 0 && water_to.is_some()) { return false; }
    let own_short = match m.ext.job {
        JOB_FIRE | JOB_WOOD => cfg.hearth2 && v.ext3.stack < if cfg.wood2 { WOOD2_FULL_KG } else { HEARTH_GOAL },
        JOB_CARRIER => f.body.skin && water_to.is_some_and(|k| m.known[k].look.water.is_none_or(|x| x < 500)),
        _ => false };
    !own_short
}
/// `store7`: the water store a carrier's water goes to, as `carry_water` finds it: with `carry2`,
/// the village's own (`home_store`); else the known store last seen closest (index into `known`).
/// (`made1`: a store known by memory as well as by its look, `made`.)
fn water_home(m: &Mental, carry2: bool, made: &[Handle]) -> Option<usize> {
    if carry2 { return home_store(m, made); }
    m.known.iter().enumerate().filter(|(_, k)| storelike(k, made)).min_by_key(|(_, k)| (k.secs, k.h)).map(|(j, _)| j)
}
/// `made1`: the stores I remember (empty, so nothing is found by memory, without `made1`).
fn made<'a>(v: &'a Villager, cfg: &BridgeCfg) -> &'a [Handle] { if cfg.made1 { &v.ext15.stores } else { &[] } }
/// A water store as I know it: a thing that looks like water in a jar, or (`made1`, `made`) one
/// I remember as a store, whatever it looks like now.
fn storelike(k: &Known, made: &[Handle]) -> bool { k.fixed && ((k.look.stuff == Stuff::Water && k.look.size == 0) || made.binary_search(&k.h).is_ok()) }
/// `made1`: remember as a store each thing this feed shows holding water in a jar.
fn note_made(v: &mut Villager, f: &Feed) {
    for e in &f.events {
        let (h, look) = match e { Sensed::Appeared { h, look, .. } | Sensed::Changed { h, look } => (*h, *look), _ => continue };
        if look.stuff != Stuff::Water || look.size != 0 { continue; }
        let s = &mut v.ext15.stores;
        if let Err(k) = s.binary_search(&h) { s.insert(k, h); }
    }
}

/// Carrying water home (a hand-written practice, note 03; today's minds have no idea of carrying):
/// a water-carrier with an empty skin, by day, fills it at water within reach, or, when idle and
/// the hut's store was last seen less than half full, walks to the nearest water it knows; with
/// water in the skin, it walks to the store and pours it in. Fleeing, eating, drinking, striking
/// and sleep come first.
/// (`yield5`, note 14: while thirst or hunger is pressing and nothing is in hand to deliver, the
/// mind's act stands, whatever it is.)
/// (`carry2`, note 15: to the village's own store only, `home_store`, and low by it alone.)
/// (`made1`: a store is known by memory as well as by its look; a store found only by memory
/// is counted.)
fn carry_water(v: &mut Villager, act: Act, f: &Feed, yield5: bool, carry2: bool, made1: bool) -> Act {
    if yield5 && (v.mental.needs[0] >= HUNT_THIRST || v.mental.needs[1] >= HUNT_THIRST) && f.body.water_ml == 0 { return act; }
    if !matches!(act, Act::Stay | Act::Walk { .. } | Act::WalkTo(_) | Act::Wash(_)) { return act; }
    let made: &[Handle] = if made1 { &v.ext15.stores } else { &[] };
    let m = &mut v.mental;
    let store = |k: &&Known| storelike(k, made);
    let source = |k: &&Known| k.fixed && k.kind == Kind::Water.k() && k.look.size > 0 && k.look.water.is_some_and(|x| x > 0);
    let own = if carry2 { home_store(m, made).map(|k| m.known[k].h) } else { None };
    if f.body.water_ml > 0 {
        let st = if carry2 { own.and_then(|h| m.find(h)).map(|k| &m.known[k]) } else { m.known.iter().filter(store).min_by_key(|k| (k.secs, k.h)) };
        let Some(st) = st else { return act };
        m.stats.chores += 1;
        let a = if st.view && (st.secs as i64) <= 20 { Act::PutDown } else { Act::WalkTo(st.h) };
        if st.look.stuff != Stuff::Water { v.ext15.ticks += 1; v.ext15.ev += 1; }
        return a;
    }
    if f.light.level < 300 { return act; }
    if let Some(k) = m.known.iter().filter(|k| k.view && (k.secs as i64) <= 20).filter(source).min_by_key(|k| (k.secs, k.h)) { m.stats.chores += 1; return Act::PickUp(k.h); }
    let low = if carry2 { own.and_then(|h| m.find(h)).is_none_or(|k| m.known[k].look.water.is_none_or(|x| x < 500)) } else { m.known.iter().filter(store).all(|k| k.look.water.is_none_or(|x| x < 500)) };
    if act == Act::Stay && low {
        if let Some(k) = m.known.iter().filter(source).filter(|k| k.look.water.is_some_and(|x| x >= 300)).min_by_key(|k| (dist(k.x - m.me.0, k.y - m.me.1), k.h)) { m.stats.chores += 1; return Act::WalkTo(k.h); }
    }
    act
}

/// Note 15 (`carry2`): the village's own water store in my map: the known store (water, size 0)
/// nearest home (`ORIGIN`), within `HOME_STORE` of it (index into `known`).
/// (`made1`: or one I remember as a store, `made`.)
fn home_store(m: &Mental, made: &[Handle]) -> Option<usize> {
    let home = (ORIGIN * CELL, ORIGIN * CELL);
    m.known.iter().enumerate().filter(|(_, k)| storelike(k, made) && dist_s(k.x - home.0, k.y - home.1) <= HOME_STORE)
        .min_by_key(|(_, k)| (dist(k.x - home.0, k.y - home.1), k.h)).map(|(j, _)| j)
}

/// The hunting practice (a hand-written world-side rule, note 04, switch `hunters`; today's minds
/// rarely make a hunt, and can't carry): a hunter carrying meat takes it home and puts it in the
/// larder; by day, one with a carcass in view (and meat on it) goes to it and takes meat from it;
/// one with a herd in view within `STALK_SECS` goes for it (strikes, the body closing in while it
/// is in view); one with nothing better to do walks towards a herd in view, or else to where its
/// home herd keeps in winter or in summer, in turn (seeded know-how, `MentalExt2::grounds`).
/// Fleeing, eating, drinking, sleep, and a walk while thirst is pressing come first.
/// (`hunters2`, note 05: hunger as well as thirst leaves the mind's own walks alone, and meat goes
/// only to the larder its founding named as its village's, `BUSH0`.)
/// (`hunters3`, note 08: by any daylight, `DAYLIGHT`, as the other practices.)
/// (`yield5`, note 14: while thirst or hunger is pressing and nothing is in hand to deliver, the
/// mind's act stands, whatever it is.)
fn hunt_practice(v: &mut Villager, act: Act, f: &Feed, two: bool, three: bool, yield5: bool, four: bool, cap: bool) -> Act {
    let pressing = v.mental.needs[0] >= HUNT_THIRST || (two && v.mental.needs[1] >= HUNT_THIRST);
    if yield5 && (v.mental.needs[0] >= HUNT_THIRST || v.mental.needs[1] >= HUNT_THIRST) && f.body.meat_kj == 0 { return act; }
    let free = matches!(act, Act::Stay | Act::Walk { .. } | Act::Wash(_)) || (matches!(act, Act::WalkTo(_)) && !pressing);
    if !free { return act; }
    let m = &mut v.mental;
    if f.body.meat_kj > 0 {
        let larder = |k: &&Known| k.fixed && k.look.stuff == Stuff::Leaf && k.look.size == 1 && (!two || k.id == crate::village::runs::BUSH0);
        let Some(ld) = m.known.iter().filter(larder).min_by_key(|k| (!k.view, k.secs, k.h)) else { return act };
        m.stats.chores += 1;
        return if ld.view && (ld.secs as i64) <= 20 { Act::PutDown } else { Act::WalkTo(ld.h) };
    }
    if (f.light.level as i32) < if three { DAYLIGHT } else { 300 } { return act; }
    if let Some(k) = m.known.iter().filter(|k| k.view && k.look.stuff == Stuff::Meat && k.look.fruit.is_some_and(|x| x > 0)).min_by_key(|k| (k.secs, k.h)) { m.stats.chores += 1; return if (k.secs as i64) <= 20 { Act::PickUp(k.h) } else { Act::WalkTo(k.h) }; }
    let herd = |k: &&Known| k.look.stuff == Stuff::Fur && !k.look.fangs;
    // A herd close enough to stalk: go for it. Farther off, it can't be run down: walk towards it.
    if let Some(k) = m.known.iter().filter(|k| k.view && FeltSecs(k.secs as i64) <= STALK_SECS).filter(herd).min_by_key(|k| (k.secs, k.h)) { m.stats.chores += 1; return Act::Strike(k.h); }
    if act != Act::Stay { return act; }
    let me = m.me;
    // (`huntcap`: only ground whose round trip from home is within `HUNT_ROUND_S`.)
    let home = (ORIGIN * CELL, ORIGIN * CELL);
    let within = |p: (i64, i64)| !cap || dist_s(p.0 - home.0, p.1 - home.1).mul_div(2, 1) <= HUNT_ROUND_S;
    let to = if let Some(k) = m.known.iter().filter(|k| k.view).filter(herd).filter(|k| within((k.x, k.y))).min_by_key(|k| (k.secs, k.h)) { (k.x, k.y) } else if four {
        // (`hunters4`: in the morning, today's ground, and there wait; in the afternoon, rest.)
        if !light_of(f).east { return act; }
        let x = &v.ext2;
        if x.grounds.is_empty() { return act; }
        let day = (v.mental.clock / 86_400) as usize;
        let g = x.grounds[day % x.grounds.len()];
        // (`huntcap`: today's ground if it is within reach, else the other, else rest.)
        let g = if within(g) { g } else { match (0..x.grounds.len()).map(|q| x.grounds[(day + q) % x.grounds.len()]).find(|&g2| within(g2)) { Some(g2) => g2, None => return act } };
        if dist(g.0 - me.0, g.1 - me.1) <= CELL { return act; }
        g
    } else {
        // Nothing in view: the herd's grounds, in turn (at one with no herd in sight, try the other).
        let x = &mut v.ext2;
        if x.grounds.is_empty() { return act; }
        let g = x.grounds[x.ground as usize % x.grounds.len()];
        if dist(g.0 - me.0, g.1 - me.1) <= CELL { x.ground = (x.ground + 1) % x.grounds.len() as u8; }
        x.grounds[x.ground as usize % x.grounds.len()]
    };
    let (dx, dy) = (to.0 - me.0, to.1 - me.1);
    if dist(dx, dy) > CELL { v.mental.stats.chores += 1; return Act::Walk { bearing: bearing(dx, dy) as u16, secs: dist(dx, dy) as u32 }; }
    act
}
/// `hunters`: a hunter leaves the hunt for water at this felt thirst, and goes for a herd only
/// within this many felt seconds' walk (about 600 m): a herd farther off can't be run down.
pub const HUNT_THIRST: i32 = 600;
pub const STALK_SECS: FeltSecs = FeltSecs(500);

/// A wanderer's round (hand-written travel): after some days at a camp, set off by day for the
/// next one, keeping to the mind's own choices only to eat, drink, flee or sleep on the way.
/// (`wander2`: to the camp's hut as the mind knows it, by name, so the world's way round water is
/// found to the camp itself. On a bearing the walk's goal moved with every turn on the way round a
/// lake, the way found was dropped and the body followed the shore back: wanderers walked 30–70 km
/// a day round lakes. A leg whose walk the world refused, held back by `refused`, ends: the
/// wanderer waits a day and then goes on to the next camp.)
/// (`stage2`: a leg is pressed on only until the day's stage is walked, `MentalExt18`; then the
/// wanderer stops where it is, its own mind's choices standing, and goes on after the night.)
fn wander(v: &mut Villager, act: Act, f: &Feed, two: bool, refused: bool, stage: bool) -> Act {
    let me = v.mental.me;
    let day = (v.mental.clock / 86_400) as u32;
    let camp = |m: &Mental, at: (i64, i64)| -> Option<(Handle, i64, i64)> {
        m.known.iter().filter(|k| k.fixed && k.kind == Kind::Hut.k()).map(|k| (dist(k.x - at.0, k.y - at.1), k)).filter(|x| x.0 <= 6 * CELL).min_by_key(|x| (x.0, x.1.h)).map(|x| (x.1.h, x.1.x, x.1.y))
    };
    let target = if two { v.mental.round.as_ref().filter(|r| r.going && !r.camps.is_empty()).and_then(|r| camp(&v.mental, r.camps[r.next])) } else { None };
    let held = two && refused && target.is_some_and(|t| { let now = v.mental.clock; v.ext5.refused.iter().any(|x| x.0 == t.0 .0 && now < x.1 + REFUSED_S) });
    let Some(r) = v.mental.round.as_mut() else { return act };
    if r.camps.is_empty() { return act; }
    if held { r.going = false; r.leave_day = day + 1; return act; }
    if !r.going && day >= r.leave_day && f.light.level >= 400 { r.going = true; r.next = (r.next + 1) % r.camps.len(); }
    if !r.going { return act; }
    let (tx, ty) = r.camps[r.next];
    let (dx, dy) = (tx - me.0, ty - me.1);
    let there = target.is_some_and(|t| dist(t.1 - me.0, t.2 - me.1) <= CELL);
    if dist(dx, dy) <= CELL || there {
        r.going = false;
        r.leave_day = day + 3 + (crate::rng::hash(v.p.m.who, day as u64, r.next as u64, 0x3a4d) % 8) as u32;
        // (A measure only: a leg ended at its camp.)
        v.wl += 1;
        return act;
    }
    if matches!(act, Act::Stay | Act::Walk { .. } | Act::WalkTo(_) | Act::Wash(_)) && f.light.level >= 200 {
        // (`stage2`: today's stage walked, it stops where it is until the night is over.)
        if stage && (v.ext18.stopped || v.ext18.walked >= STAGE_S) {
            if !v.ext18.stopped { v.ext18.stopped = true; v.ext18.s2[S2_STOPS] += 1; }
            return act;
        }
        if let Some((h, _, _)) = target { return Act::WalkTo(h); }
        return Act::Walk { bearing: bearing(dx, dy) as u16, secs: dist(dx, dy) as u32 };
    }
    act
}

/// `stage2`: the day's stage, from the body's own sense of walking (`Body::walked`, felt seconds at
/// its pace). A night (`STAGE_NIGHT_S` of darkness, by the mind's own `dark_since`) ends it; the
/// tick the stage is walked out on a leg the mind thinks again, so the leg stops then.
pub fn stage2_sense(v: &mut Villager, f: &Feed) {
    let m = &v.mental;
    let Some(r) = m.round.as_ref() else { return };
    let x = &mut v.ext18;
    if m.dark_since > 0 && m.clock >= m.dark_since + STAGE_NIGHT_S { x.walked = 0; x.stopped = false; return; }
    let was = x.walked;
    x.walked = x.walked.saturating_add(f.body.walked.secs);
    if r.going && was < STAGE_S && x.walked >= STAGE_S { v.mental.wake = true; }
}

/// `larder8`: is this my own larder (the one my founding named, `BUSH0`, as `sim::open_store` finds it)?
fn own_larder(k: &Known) -> bool { k.fixed && k.look.stuff == Stuff::Leaf && k.look.size == 1 && k.id == crate::village::runs::BUSH0 }
/// `larder8`, before this feed is taken in: a meal at my own larder in it (its handle), and the
/// food the larder last showed me to eat (`Look::fruit`), as I knew it before this feed.
pub fn larder8_meal(v: &Villager, f: &Feed) -> Option<(Handle, Option<u16>)> {
    f.outcomes.iter().find_map(|o| match *o {
        Outcome::Ate { h, kj } if kj > 0 => v.mental.find(h).filter(|&k| own_larder(&v.mental.known[k])).map(|k| (h, v.mental.known[k].look.fruit)),
        _ => None,
    })
}
/// `larder8`, after this feed is taken in: a meal at my own larder when it had shown me nothing to
/// eat begins or renews the belief that the store put by there is food for me; it lapses
/// `L8_DAYS` felt days after the last such meal. While it is held (and the tick it lapses), my
/// mind's larder holds what I see there to eat and what I see put by (`store2`'s look), as far as
/// the people layer counts (9 servings at most); otherwise what I see there to eat, as before.
pub fn larder8_sense(v: &mut Villager, meal: Option<(Handle, Option<u16>)>) {
    let today = (v.mental.clock / 86_400) as u32 + 1;
    let x = &mut v.ext18;
    if let Some((_, Some(0))) = meal {
        x.l8[if x.fed_day == 0 { L8_FORMED } else { L8_RENEWED }] += 1;
        x.fed_day = today.min(u16::MAX as u32) as u16;
    }
    let mut lapsed = false;
    if x.fed_day != 0 && today >= x.fed_day as u32 + L8_DAYS { x.fed_day = 0; x.l8[L8_LAPSED] += 1; lapsed = true; }
    let held = x.fed_day != 0;
    if held { x.l8[L8_HELD] += 1; }
    if !held && !lapsed { return; }
    let m = &v.mental;
    let Some(kn) = m.known.iter().find(|k| own_larder(k)) else { return };
    let Some(fr) = kn.look.fruit else { return };
    if kn.bi == NONE { return; }
    let put_by = if held { kn.look.water.unwrap_or(0) as i32 } else { 0 };
    let n = if kn.look.stuff == Stuff::Ash { 0 } else { (fr as i32 + put_by).min(9) };
    if let Some(vs) = v.scene.village.as_mut() { if let Some(b) = vs.bushes.get_mut(kn.bi as usize) { b.servings = n; } }
}

/// Note 16 (`fear`): is this percept a candidate cause of a harm: a moving thing (not a landmark
/// kind, not a person), and its node not the concept a landmark kind is seen as (a deer is "a
/// landmark" to a mind with no node of its own for deer: fearing it would make every rock fearful)?
fn fear_cue(m: &crate::mind::Mind, node: u32, kind: u16) -> bool {
    let k = &m.kinds[kind as usize];
    !k.landmark && !k.tracked && node != m.roles.danger && !m.kinds.iter().any(|x| x.landmark && x.concept == node)
}
/// Note 16 (`fear`, `fearnull`; brief 21 D1, D2; 12.46): cue-keyed fear, by the mind's own episode
/// learning. After a think: (1) `fearnull` keeps what was in sight in the last day; (2) a felt
/// harm (pain risen by `HARM_RISE` since the think before, when the mind stored an episode for it)
/// is credited to the cues in sight at this think and the one before (`fear_cue`), or with
/// `fearnull` to as many things drawn at random (a hash) from the last day's sights. Each credited
/// cue gets an empty feeling slot to danger (`lt::FEELS`, weight 0, as every place has) if it has
/// none, and is put in the harm's episode with danger; the night's replay (`Mind::replay`) then
/// writes that slot as it writes any link between an episode's nodes: one strong harm a night's
/// worth, a second more. Seeing the cue again spreads to danger, and the danger responses the mind
/// has act on it. (3) A think that chose a flight with a cue it has learnt to fear in sight is
/// counted.
pub fn fear_learn(v: &mut Villager, mode: u8, pain0: i32, before: &[(u32, u16)], tick: u32) {
    let i = v.p.i;
    let pain = v.scene.people[i].pain;
    let m = &mut v.p.m;
    let x = &mut v.ext7;
    let now: Vec<(u32, u16)> = m.last.percepts.iter().map(|p| (p.node, p.kind)).collect();
    if mode == FEAR_NULL {
        for &(n, k) in &now {
            if m.kinds[k as usize].tracked { continue; }
            match x.recent.binary_search_by_key(&n, |r| r.0) { Ok(j) => x.recent[j].1 = tick, Err(j) => x.recent.insert(j, (n, tick)) }
        }
        x.recent.retain(|r| r.1 + RECENT_TICKS > tick);
    }
    let danger = m.roles.danger;
    if pain - pain0 >= HARM_RISE && m.episodes.last().is_some_and(|e| e.tick == tick) {
        x.harms += 1;
        let mut cues: Vec<u32> = before.iter().chain(now.iter()).filter(|&&(n, k)| fear_cue(m, n, k)).map(|c| c.0).collect();
        cues.sort_unstable(); cues.dedup();
        if mode == FEAR_NULL {
            let mut pool: Vec<u32> = x.recent.iter().map(|r| r.0).filter(|&n| n != danger).collect();
            let mut drawn = vec![];
            for j in 0..cues.len() {
                if pool.is_empty() { break; }
                let at = (crate::rng::hash(m.who, tick as u64, j as u64, 0xfea2) % pool.len() as u64) as usize;
                drawn.push(pool.remove(at));
            }
            drawn.sort_unstable();
            cues = drawn;
        }
        if !cues.is_empty() {
            let ep = m.episodes.last_mut().unwrap();
            let top = ep.ws.iter().map(|w| w.1).max().unwrap_or(1000).max(1);
            for &c in cues.iter().chain(std::iter::once(&danger)) { if !ep.ws.iter().any(|w| w.0 == c) { ep.ws.push((c, top)); } }
            for &c in &cues {
                if m.store.find(c, danger, crate::graph::lt::FEELS).is_none() { m.store.add_link(c, danger, crate::graph::lt::FEELS, 0, 0); x.formed += 1; }
                x.credited += 1;
                match x.cues.binary_search_by_key(&c, |q| q.0) { Ok(j) => x.cues[j].1 = x.cues[j].1.saturating_add(1), Err(j) => x.cues.insert(j, (c, 1)) }
            }
        }
    }
    if matches!(m.last.action, Some(Action::Flee { .. })) && !x.cues.is_empty()
        && now.iter().any(|&(n, _)| x.cues.binary_search_by_key(&n, |q| q.0).is_ok() && m.store.find(n, danger, crate::graph::lt::FEELS).is_some_and(|k| m.store.link(k).w() > 0)) {
        x.flights += 1;
    }
}

/// Note 16 (`bfire`, `bfasting`; brief 21 D3, 12.29, 12.46): the seeded beliefs' links in this
/// mind (source, target, type), whether it holds them or not. **belief-fire**: the evening and the
/// night bring the camp (the village's fire) and company ("a person") to mind, and company brings
/// comfort (the camp already does, in every mind, from founding). **belief-fast**: the three
/// daytime parts of the day bring food to mind with a bad feeling (the link's valence).
pub fn belief_links(p: &Person, fire: bool, fast: bool) -> Vec<(u32, u32, u8)> {
    use crate::graph::lt;
    use crate::people::api::{EVENING, NIGHT_TOD};
    let ids = &p.ids;
    let mut v = vec![];
    if fire {
        let camp = p.lex.iter().find(|l| l.0 == pw::CAMP).map(|l| l.1);
        for t in [ids.tod[EVENING], ids.tod[NIGHT_TOD]] {
            if let Some(c) = camp { v.push((t, c, lt::ASSOC)); }
            v.push((t, ids.person, lt::ASSOC));
        }
        v.push((ids.person, ids.comfort, lt::ASSOC));
    }
    if fast { for k in [1, 2, 3] { v.push((ids.tod[k], ids.food, lt::ASSOC)); } }
    v
}

/// Note 17 (`fast2`; 12.47): belief-fast2's links in this mind (source, target, type), whether it
/// holds them or not: the thought of food brings the three daytime parts of the day to mind, with
/// a bad feeling (the link's valence). Running from food to the day, not the day to food (note 16's
/// `bfasting`), they don't bring food to mind by day; the disgust they carry is felt only in the
/// fasting season (`mind::Fast`).
pub fn fast2_links(p: &Person) -> Vec<(u32, u32, u8)> {
    use crate::graph::lt;
    [1, 2, 3].iter().map(|&k| (p.ids.food, p.ids.tod[k], lt::ASSOC)).collect()
}

/// Note 18 (`fast3`; 12.48): belief-fast3's links in this mind (source, target, type), whether it
/// holds them or not: as belief-fast2's (`fast2_links`), food → morning, midday, afternoon.
pub fn fast3_links(p: &Person) -> Vec<(u32, u32, u8)> { fast2_links(p) }
/// Note 18: does this mind hold belief-fast3 now (a link of it with a bad feeling)?
pub fn fast3_holds(p: &Person) -> bool {
    fast3_links(p).iter().any(|&(u, w, t)| p.m.store.find(u, w, t).is_some_and(|k| p.m.store.link(k).lval < 0))
}
/// Note 18: the mind's `Fast` for belief-fast3 (set before a think or a night; transient).
pub fn fast3_set(v: &mut Villager) {
    let ids = v.p.ids;
    v.p.m.fast = crate::mind::Fast { on: true, v3: true, time: v.ext9.time, day: [ids.tod[1], ids.tod[2], ids.tod[3]], ..Default::default() };
}
/// Others in view now, by person index (people this mind sees, by their faces).
fn in_view(v: &Villager) -> Vec<usize> {
    let m = &v.mental;
    let mut out: Vec<usize> = m.known.iter().filter(|k| k.view && k.look.stuff == Stuff::Skin && k.look.face != 0).filter_map(|k| m.who(k.look.face)).filter(|&j| j != v.p.i).collect();
    out.sort_unstable(); out.dedup();
    out
}
/// Note 18 (`fast3`), before a think: `Fast` set, and the fasting time cued: by the world's
/// landmark in the fasting window (`TIME_CUE`, scaffolding), and by each other person in view seen
/// fasting at their last think (`SHARED_CUE`, up to `SHARED_MAX`).
pub fn fast3_before(v: &mut Villager, window: bool, social: &[u8], tod: u8) {
    fast3_set(v);
    let t = v.ext9.time;
    let mut cue = if window { TIME_CUE } else { 0 };
    if crate::wild::sim::by_day(tod as usize) && !social.is_empty() {
        let n = in_view(v).into_iter().filter(|&j| social.get(j).is_some_and(|&b| b & SOC_FASTING != 0)).count() as i32;
        cue += SHARED_CUE * n.min(SHARED_MAX);
    }
    if cue > 0 { if let Some(s5) = v.p.s5.as_mut() { s5.cues.push((t, cue)); } }
}
/// Note 18 (`fast3`), after a think: what others can see (fasting), a harm felt, the belief's links
/// used out of the fasting time, a meal by day in the fasting time, liked people seen eating by day
/// in it; and the measures.
pub fn fast3_after(v: &mut Villager, window: bool, social: &[u8], tod: u8, pain0: i32) {
    let f = v.p.m.fast;
    let day = crate::wild::sim::by_day(tod as usize);
    let i = v.p.i;
    let x = &mut v.ext9;
    let (w, d) = (window as usize, day as usize);
    x.tact[w][d] += f.time_act.max(0) as u64; x.tn[w][d] += 1;
    if f.time_sal > 0 { x.ton[w][d] += 1; }
    x.fasting = day && f.outcome == crate::mind::FAST_REFUSED;
    if v.scene.people.get(i).is_some_and(|q| q.pain - pain0 >= HARM_RISE) { x.harmed = true; }
    if matches!(f.outcome, crate::mind::FAST_OUTWEIGHED | crate::mind::FAST_DESPERATE) { x.n_guilt += 1; }
    let m = &v.p.m;
    let food = m.food_node();
    let ws = &m.last.ws;
    let k = tod as usize;
    // (The belief's links in use with the fasting time off the mind: held tonight, not faded.
    // Note 19, `fast4`: any link whose two ideas were both on the mind, on any day.)
    if f.v4 { x.used |= f.both; }
    else if f.time_sal == 0 && ws.contains(&food) { for (b, &n) in f.day.iter().enumerate() { if ws.contains(&n) { x.used |= 1 << b; } } }
    if !day || f.time_sal == 0 || !fast3_holds(&v.p) { return; }
    // (A meal by day in the fasting time, chosen at this think with no disgust felt: guilt is
    // something bad following, so a meal eaten despite disgust doesn't count.)
    if f.outcome == 0 && matches!(m.last.action, Some(crate::mind::Action::Eat { entity }) if m.last.percepts.iter().any(|p| p.entity == entity && m.is_food(p.kind))) {
        let r = &mut v.ext9.relief[k - 1]; *r = (*r + RELIEF_AROUSAL).min(1000);
    }
    // (Liked people in view who ate this tick.)
    if social.is_empty() { return; }
    let eating: Vec<usize> = in_view(v).into_iter().filter(|&j| social.get(j).is_some_and(|&b| b & SOC_ATE != 0)).collect();
    fast3_saw(v, &eating, tod);
}
/// Note 18 (`fast3`): people (by index) seen eating by day (`tod`, the part of the day by the
/// light) in the fasting time: each one liked (warmth above 0) joins the pending episode.
pub fn fast3_saw(v: &mut Villager, eating: &[usize], tod: u8) {
    let k = tod as usize;
    if !(1..=3).contains(&k) { return; }
    for &j in eating {
        let Some(&pn) = v.p.pnode.get(j) else { continue };
        if pn == u32::MAX { continue; }
        let warm = { use crate::think::Form as _; v.p.m.store.val(pn) as i32 };
        if warm <= 0 { continue; }
        let s = &mut v.ext9.seen;
        match s.binary_search_by_key(&pn, |e| e.0) {
            Ok(q) => { s[q].1 |= 1 << (k - 1); s[q].2 = warm; s[q].3 = (s[q].3 + SEEN_AROUSAL).min(1000); }
            Err(q) => s.insert(q, (pn, 1 << (k - 1), warm, SEEN_AROUSAL)),
        }
    }
}
/// Note 18 (`fast3`), before a night's sleep: the day's pending good episodes, unless a harm
/// followed: a meal by day in the fasting time ({food, the parts of the day, the fasting time}, a
/// good feeling of `RELIEF_VAL`), and liked people seen eating by day in it ({food, the parts of
/// the day, the fasting time, those people}, valued by warmth, weighted by how much each was
/// seen). Each is one ordinary episode, which the night's replay plays as any other.
pub fn fast3_episodes(v: &mut Villager) {
    let x = &mut v.ext9;
    let (relief, seen) = (std::mem::take(&mut x.relief), std::mem::take(&mut x.seen));
    let harmed = std::mem::take(&mut x.harmed);
    if harmed { return; }
    let m = &mut v.p.m;
    let (food, t, day, tick) = (m.food_node(), m.fast.time, m.fast.day, m.last_think.unwrap_or(0));
    let push = |m: &mut crate::mind::Mind, ws: Vec<(u32, i32)>, valence: i32, arousal: i32| {
        m.episodes.push(crate::mind::Episode { tick, place: None, ws, valence, arousal });
        if m.episodes.len() > 32 { m.episodes.remove(0); }
    };
    let ra: i32 = relief.iter().sum();
    if ra > 0 {
        let mut ws = vec![(food, 1000), (t, 1000)];
        for (b, &r) in relief.iter().enumerate() { if r > 0 { ws.push((day[b], 1000)); } }
        push(m, ws, RELIEF_VAL, ra.min(1000));
        x.n_relief += 1;
    }
    if !seen.is_empty() {
        let mut ws = vec![(food, 1000), (t, 1000)];
        let bits = seen.iter().fold(0u8, |a, e| a | e.1);
        for (b, &n) in day.iter().enumerate() { if bits & (1 << b) != 0 { ws.push((n, 1000)); } }
        let a: i64 = seen.iter().map(|e| e.3 as i64).sum();
        let val = seen.iter().map(|e| e.2 as i64 * e.3 as i64).sum::<i64>() / a.max(1);
        for e in &seen { ws.push((e.0, e.2.clamp(1, 1000))); }
        push(m, ws, val as i32, a.min(1000) as i32);
        x.n_seen += 1;
    }
}
/// Note 18 (`fast3`), after a night's sleep: the belief's links fade as learnt links do
/// (`mind::Mind::fade_links`), except those used out of the fasting time that day, which are held
/// (use keeps them, but out of the fasting time it doesn't feed them). With `fast4` (note 19), the
/// held links are those whose two ideas were both on the mind at a think that day.
pub fn fast3_night(v: &mut Villager) {
    let used = std::mem::take(&mut v.ext9.used);
    let l: Vec<(u32, u32, u8)> = fast3_links(&v.p).into_iter().enumerate().filter(|(b, _)| used & (1 << b) == 0).map(|x| x.1).collect();
    v.p.m.fade_links(&l);
    v.p.m.fast = crate::mind::Fast::default();
}

impl Villager {
    pub fn state_hash(&self) -> u64 {
        let mut h = crate::rng::StateHasher::new(self.p.m.who);
        std::hash::Hasher::write_u64(&mut h, self.p.state_hash());
        self.scene.hash_into(&mut h);
        self.mental.hash(&mut h);
        self.ext2.hash(&mut h);
        self.ext3.hash(&mut h);
        self.ext4.hash(&mut h);
        self.ext5.hash(&mut h);
        self.ext6.hash(&mut h);
        self.ext7.hash(&mut h);
        self.ext8.hash(&mut h);
        self.ext9.hash(&mut h);
        self.ext10.hash(&mut h);
        self.ext11.hash(&mut h);
        self.ext12.hash(&mut h);
        self.ext13.hash(&mut h);
        self.ext14.hash(&mut h);
        self.ext15.hash(&mut h);
        self.ext16.hash(&mut h);
        self.ext17.hash(&mut h);
        self.ext_aggr.hash(&mut h);
        self.ext18.hash(&mut h);
        self.ext19.hash(&mut h);
        self.ext20.hash(&mut h);
        self.ext21.hash(&mut h);
        self.ext22.hash(&mut h);
        self.ext23.hash(&mut h);
        self.ext24.hash(&mut h);
        self.ext25.hash(&mut h);
        self.ext26.hash(&mut h);
        self.ext27.hash(&mut h);
        std::hash::Hasher::finish(&h)
    }
}

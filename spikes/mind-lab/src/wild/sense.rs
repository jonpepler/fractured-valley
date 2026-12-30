//! **The mind-facing interface** (`research/mind-lab/world-api.md`, with its engine review): what
//! a mind senses and what it can do, and nothing else. A mind (`bridge`) reads only these types.
//!
//! - **No cells, no ticks, no kind tags.** Distance is felt walking time at the body's own pace,
//!   direction is a bearing, time is felt time passing. A thing is described by what is sensed of
//!   it (`Look`: what it is made of, its size, whether it moves, fruit or water visible on it, flame,
//!   smoke, smell); "bush" or "hut" is a belief the mind forms (decision 7.3).
//! - **Changes, not snapshots.** What is sensed arrives as ordered events: what appeared, moved,
//!   changed or went out of view, what was heard, what was smelt.
//! - **A danger channel** (`Danger`), read by the body's reflexes at every hazard step of the
//!   world, between perception updates.
//! - **The body** (`BodyState`): its energy and water books, core temperature and the heat flow at
//!   its skin (felt warmth), wetness, dirt, pain, sleep, what it carries.
//! - **Acts** (`Act`) change matter and energy; their outcomes come back from the world
//!   (`Outcome`): a fire may not catch, food may be gone.
//!
//! A `Handle` is a stable name the world gives a thing (a natural feature's generator key, or a
//! made place's registry entry, or a body). Minds can only compare handles, never read them.

use crate::people::talk::Say;

/// A stable, opaque name for something sensed.
#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq, PartialOrd, Ord, Default)]
pub struct Handle(pub(crate) u64);
impl Handle {
    /// A handle from its value (tests and measures: a handle a mind's state names by value).
    pub fn from_raw(v: u64) -> Handle { Handle(v) }
    /// Its value (tests and measures: a mind's state names some handles by value).
    pub fn raw(self) -> u64 { self.0 }
}

/// Where something is, as felt: walking time at my own pace (seconds), and its bearing (4096ths
/// of a turn, 0 towards the pole star, clockwise), to 1/256 of a turn.
#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq, Default)]
pub struct Felt { pub secs: u32, pub bearing: u16 }

/// What something is made of, as seen.
#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq, Default)]
pub enum Stuff { #[default] Earth, Water, Stone, Wood, Leaf, Ash, Fur, Skin, Flame, Built, Meat }

#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq, Default)]
pub enum Posture { #[default] Still, Walking, Running, Lying,
    /// WO23 (`aggr`): a contest's postures as others see them: standing tall at someone, a
    /// menacing stance with a shout, and shoving or striking.
    Display, Threat, Striking }

/// What is sensed of a thing, a body or an animal.
#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq, Default)]
pub struct Look {
    pub stuff: Stuff,
    /// Rough size, 0 (a hand) .. 7 (a hill).
    pub size: u8,
    pub posture: Posture,
    /// An individual's look (people and animals), so it can be known again; 0 for things.
    pub face: u32,
    pub legs: u8,
    /// Big teeth or tusks.
    pub fangs: bool,
    /// Food visible on it (mouthfuls), when near enough to tell; `None` beyond that.
    pub fruit: Option<u16>,
    /// For a water surface, how full it looks (per mille); `None` for anything else.
    pub water: Option<u16>,
    /// Dry, cracked mud where water stood.
    pub cracked: bool,
    /// Flame or embers (0 none .. 1000 roaring), and smoke rising from it.
    pub glow: u16,
    pub smoke: u16,
    pub carrying: bool,
    /// How strongly it smells here (per mille).
    pub odour: u16,
    /// A roof: shelter from wind and rain.
    pub roof: bool,
}

/// What a trace on the wind smells of.
#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub enum Scent { Smoke, Ripe, People, Rot }

/// One sensed change, in the order it reached the mind.
#[derive(Clone, Debug, Hash, PartialEq, Eq)]
pub enum Sensed {
    Appeared { h: Handle, at: Felt, look: Look },
    Moved { h: Handle, at: Felt },
    Changed { h: Handle, look: Look },
    Gone { h: Handle },
    /// A sound: where it seemed to come from, how loud it was here (dB), how hard it was made (a
    /// shout sounds like a shout: dB at 1 m), whose voice (a face, 0 none), what was said (today's
    /// minds speak the lab's structured language), and whether it was said to me.
    Heard { at: Felt, loud: i16, effort: i16, voice: u32, words: Option<Say>, to_me: bool },
    /// A smell on the wind got stronger or weaker: how strong now (per mille), and where the wind
    /// comes from.
    Smelt { what: Scent, strength: u16, from: u16 },
}

/// The body, as it feels itself.
#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq, Default)]
pub struct BodyState {
    /// The short-term energy store (kJ) and how full it is (per mille): hunger reads it.
    pub fed_kj: i32, pub fed: u16,
    /// Long-term reserves (kJ).
    pub fat_kj: i32,
    /// Water short of what the body wants (ml).
    pub dry_ml: i32,
    /// Core temperature (thousandths of a degree C), and the net heat flow at the skin (W, + warming).
    pub core_mc: i32, pub skin_w: i32,
    pub wet: u16, pub dirt: u16, pub pain: u16,
    /// Wounds; at `DOWN` the body can't walk.
    pub wounds: u8,
    pub asleep: bool,
    /// Grams carried (wood).
    pub carrying_g: u32,
    /// Note 03: whether I have a water skin, and the water in it (ml).
    pub skin: bool, pub water_ml: u32,
    /// Note 04 (`hunters`): meat carried (kJ).
    pub meat_kj: u32,
    /// Note 06 (`winter`): nuts carried (kJ); (`lethal`) hours before the body's nearest lethal
    /// limit at rest (0 without the switch).
    pub nuts_kj: u32, pub life_h: u16,
    /// Note 07 (`lethal2`): which limit that is (0 water, 1 energy, 2 the core's heat; 0 without).
    pub life_need: u8,
    /// The thirst fix (`harm1`): how near each lethal limit is (water, energy, the core's heat), on
    /// the felt needs' scale past their old cap: 0 while a limit is more than the horizon away at
    /// rest (about 38 hours), else 1000 at the horizon rising to 2000 at the limit (all 0 without
    /// the switch).
    pub harm: [u16; 3],
    /// ... and the hours left at rest before each of those limits, where `harm` is past 1000 (0
    /// otherwise).
    pub harm_h: [u16; 3],
    /// `harm2`: the seconds left before each of those limits for a body walking the whole time, at
    /// its walking rates (`World::harm_walk_secs`; all 0 without the switch): how far, in walking
    /// time, a source can be and still be reached.
    pub harm_w: [u32; 3],
    /// How far and which way the body walked since the last feed (proprioception).
    pub walked: Felt,
    /// Decision 25 (`stand`): lying on the ground (after a fall, or coming round from a faint);
    /// `Act::GetUp` stands it, if it can. Always `false` without the switch.
    pub lying: bool,
}

/// Light reaching the body: brightness of the sky (0 dark .. 1000 the sun overhead), the bearing
/// of the brightest part of the sky, and whether firelight is on me.
#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq, Default)]
pub struct LightSense { pub level: u16, pub bright_from: u16, pub firelit: bool }

/// The air at the body: wind (dm/s) and where it comes from, rain (per mille), and the air's
/// temperature (tenths of a degree C).
#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq, Default)]
pub struct AirSense { pub wind: u16, pub from: u16, pub rain: u16, pub temp_dc: i16 }

/// The danger channel: radiant heat at the body and one stride ahead (W/m²), smoke (per mille),
/// where the heat comes from, whether it is growing, and how fast the core is cooling.
#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq, Default)]
pub struct Danger { pub heat: u16, pub heat_ahead: u16, pub smoke: u16, pub from: u16, pub growing: bool, pub chill: u16 }
impl Danger { pub fn any(&self) -> bool { self.heat > 0 || self.heat_ahead > 0 || self.smoke > 0 || self.chill > 0 } }

/// What a body can do. Each act changes matter or energy; the world says how it went.
#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq, Default)]
pub enum Act {
    #[default] Stay,
    /// Walk this way for this long (felt seconds at my pace), or until stopped.
    Walk { bearing: u16, secs: u32 },
    /// Walk to a thing I can sense or remember, stopping at it.
    WalkTo(Handle),
    /// Get away from a bearing, running or walking.
    Flee { from: u16, run: bool },
    Eat(Handle),
    Drink(Handle),
    Wash(Handle),
    /// Pick up what can be carried there (dead wood).
    PickUp(Handle),
    PutDown,
    /// Strike or blow on an ember at a fire's place, and feed a fire what I carry.
    LightFire(Handle),
    Tend(Handle),
    Strike(Handle),
    Sleep,
    Brace,
    /// WO23 (`aggr`): a contest's rungs at someone: stand tall at them (display), menace them with
    /// a wordless shout (threat), and shove them (contact). A fight is `Strike`.
    Display(Handle),
    Threaten(Handle),
    Shove(Handle),
    /// WO23 (`aggr`): a blow with a weapon to hand (a club or spear: a labelled stand-in until
    /// bodies carry things).
    Attack(Handle),
    /// `stand` (decision 25, `mind::Config::stand_choice`): lying on the ground, get up onto the
    /// feet. The body gets up unless it can't (`BodyState::lying` stays true).
    GetUp,
}

/// Something said: the words, how loud at the mouth (dB at 1 m), and to whom (a face, 0 anyone).
#[derive(Clone, Debug, Hash, PartialEq, Eq)]
pub struct Speech { pub words: Say, pub loud: i16, pub to: u32 }

/// A mind's choice for its body: an act, and maybe speech.
#[derive(Clone, Debug, Hash, PartialEq, Eq, Default)]
pub struct Do { pub act: Act, pub say: Option<Speech> }

/// How an act went.
#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub enum Outcome {
    Arrived(Handle),
    Ate { h: Handle, kj: i32 },
    Drank { h: Handle, ml: i32 },
    Washed(Handle),
    Got { h: Handle, g: i32 },
    Fed { h: Handle, g: i32 },
    Lit { h: Handle, caught: bool },
    Struck { h: Handle, hit: bool },
    /// It wasn't there, or was out of reach, or had nothing to give.
    Failed(Handle),
    /// Note 09 (`lakes3`): a walk the world can't make (no way over the ground, the shore followed
    /// as long as a walk round water may take): the thing walked to, or `Handle(0)` for a walk on
    /// a bearing.
    Refused(Handle),
    /// WO23 (`aggr`): I was shoved (`blow` false) or struck by a blow that landed (true), by the
    /// body with this handle (felt by touch, and seen at arm's length).
    Hit { by: Handle, blow: bool },
}

/// Everything delivered to a mind at one perception update.
#[derive(Clone, Debug, Hash, PartialEq, Eq, Default)]
pub struct Feed {
    /// Felt time since the last feed (seconds).
    pub felt_secs: u32,
    pub events: Vec<Sensed>,
    pub body: BodyState,
    pub light: LightSense,
    pub air: AirSense,
    /// The danger channel now, and the most it read since the last feed.
    pub danger: Danger,
    pub danger_peak: Danger,
    pub outcomes: Vec<Outcome>,
    /// The things in view the body already stands at, by the world's own test (`World::arrived`):
    /// a walk to one of them would be done before it began. Sorted.
    pub here: Vec<Handle>,
    /// (`touchfelt`, lead note 6nrq) The bodies lying against mine (within 1 m) while I sleep, by
    /// touch and warmth, not sight; empty awake and in other modes. In body order.
    pub touch: Vec<Handle>,
}

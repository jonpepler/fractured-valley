//! Round 2, stage 5 (9.6): **the world API for minds.** A mind links to the world through three
//! things only, and through nothing else:
//!
//! - **Places**: coordinates. A place node is anchored to a point (`Anchor::Place`), as since
//!   round 1; `Mind::place_index_at` finds the mind's own place for a point.
//! - **Entities**: a node anchored to a tracked creature or person (`Anchor::Entity`), holding
//!   what *this* mind has observed of it: when and where it was last seen, how fast it has been
//!   seen to move, how often it has been seen, and (for people, `tom::Model`) what it does when.
//!   Everything in an `Entity` is written from this mind's own percepts that are in sight now
//!   (`Report::now`), never from the world.
//! - **Sound** (`sound`): a brain outputs speech with an intended loudness; the world keeps the
//!   record of what was said; each brain senses only what reaches it from that record.
//!
//! Plus the body's own senses (where it is, its thirst and hunger, pain, sleepiness) and, new in
//! this stage, **the light** (`light`): how high the sun is and on which side. People sense the
//! time of day from it through species-level nodes (`TOD_NAMES`), not by reading a clock.
//!
//! **The audit** (stage 5): every read of the world by a person's mind outside the senses, and
//! what became of it. With `Stage5::strict` (stage 5's villages), the replaceable ones read the
//! senses instead; without it (every earlier stage and pin) they are as they were.
//!
//! | Read | Where | Now |
//! |---|---|---|
//! | the true positions of everyone within talking distance, and whether they are asleep (`near_people`) | `Person::speak` | **replaced**: people in sight now, by my own percepts (`seen_near`). A sleeper is addressed; it hears nothing |
//! | the asker's true position (`w.people[a]`) | `Person::speak` | **replaced**: where the voice came from (the utterance's position, located by ear) |
//! | `w.dusk` / `w.dusk_at` (the clock's dusk flag) | the dusk cue, gossip, the idea of a hunt | **replaced**: the evening and night nodes, from the light |
//! | the body's hunger (`w.village.hunger[i]`) | the idea of a hunt | kept: it is the body's own sense (`Body::hunger2` is the same number) |
//! | the body's own position and sleep (`w.people[i]`) | gossip, the gate | kept: the body's own state |
//! | the notes this person carries, and their contents (`w.notes`) | reading | kept: a note in hand is the body's; reading it is a sense |
//! | a note on the ground within reach | picking up | kept (it is also in sight) |
//! | `w.tick` | rolls, gaps, stamps | kept as an internal interval timer and a roll's salt. Habits' time of day no longer comes from it (stage 5 stamps the sensed time) |
//! | `w.seed` | rolls | kept: the roll's salt, not knowledge |
//! | `w.people.len()` at founding (everyone in the valley gets a node) | `species::found_in` | kept: who exists is founding knowledge; a stranger's node starts unanchored in meaning (no feeling, no history) |
//! | founding positions of the others (`w.people[j]` at tick 0) | `species::found_in` | kept: founding |
//! | the measures (`village::runs::place_class`, hunts' outcomes) | runs | not minds: never read by a mind |
//! | (review) the body's evening sleepiness (`Body::drowsy`), computed by the world from its dusk flag | the mind's fatigue | **replaced in stage 6** (`World::light_drowsy`): it rises from when the light the body senses fell low in the west, not from the clock's dusk |
//! | (review) things are seen through rocks and huts (only people and deer are occluded), and a bush's fruit is seen as available or not | `World::sense` | kept: the world's sight rules (stage 4 agreed line of sight for people and deer only) |
//! | (review) a voice is located exactly where it was spoken (`Utterance::x, y`) | hearing, asking by ear | kept: hearing gives the place exactly; a coarser ear is a world-sim change |

use super::scenarios::DAY;
use super::world::World;
use crate::mind::Mind;
use crate::store::Runtime;

/// How many time-of-day nodes the people species has, and their names.
pub const TOD_N: usize = 6;
pub const TOD_NAMES: [&str; TOD_N] = ["dawn", "morning", "midday", "afternoon", "evening", "night"];
pub const EVENING: usize = 4;
pub const NIGHT_TOD: usize = 5;

/// The light, as a body senses it: how high the sun is (0 dark .. 1000 overhead) and whether it is
/// in the east (before noon). The world's business: the sun rises at the day's first tick and sets
/// at `SUNSET`; between sunset and the next day it is dark.
#[derive(Clone, Copy, Debug, Default, Hash, PartialEq, Eq)]
pub struct Light { pub level: i32, pub east: bool }
pub const SUNSET: u32 = 260;

/// The sun at a tick (a parabola over the day, in integers).
pub fn light_at(tick: u32) -> Light {
    let t = (tick % DAY) as i64;
    let s = SUNSET as i64;
    if t >= s { return Light { level: 0, east: false }; }
    Light { level: (4000 * t * (s - t) / (s * s)) as i32, east: 2 * t < s }
}
thread_local! {
    /// Long sims (the stand-in world, `wild::bridge`): while a mind's own scene is stepped on this
    /// thread, the light it senses through the interface. `None` (always, outside the stand-in
    /// world): the light comes from the scene's clock as before.
    pub static SENSED_LIGHT: std::cell::Cell<Option<Light>> = const { std::cell::Cell::new(None) };
}
impl World {
    /// Round 2, stage 5: the light now (`light_at`).
    /// Round 2, stage 6: with seasons, the day's light follows them (`seasons::Seasons::light`).
    /// Long sims: the sensed light, while a stand-in world's scene is being stepped (`SENSED_LIGHT`).
    pub fn light(&self) -> Light {
        if let Some(l) = SENSED_LIGHT.with(|c| c.get()) { return l; }
        match &self.seasons { Some(s) => s.light(self.tick), None => light_at(self.tick) }
    }
}

/// The species' sense of time: which time-of-day node the light points to. Hand-written, as the
/// kinds a species tells apart are: dark is night; a low sun in the east is dawn, high in the east
/// morning, overhead midday, high in the west afternoon, low in the west evening.
pub fn tod_of(l: Light) -> usize {
    if l.level < 50 { NIGHT_TOD } else if l.level >= 900 { 2 } else if l.east { if l.level < 500 { 0 } else { 1 } } else if l.level < 500 { EVENING } else { 3 }
}
/// The cue the light gives the time-of-day nodes: the node it points to, strongly.
pub const TOD_CUE: i32 = 500;

/// What this mind has observed of one tracked entity (9.6's entity node).
#[derive(Clone, Debug, Default, Hash, PartialEq, Eq)]
pub struct Entity {
    /// The mind's node for it, and the world id it is anchored to.
    pub node: u32, pub id: u32,
    /// When first and last seen (tick), and where last.
    pub first: u32, pub last: u32, pub at: (i32, i32),
    /// Ticks it was in sight, and the cells and ticks between consecutive sightings (its speed).
    pub seen: u32, pub cells: u32, pub gaps: u32,
}
impl Entity {
    /// Observed speed, in cells per 100 ticks (`None` until it has been seen moving).
    pub fn speed(&self) -> Option<u32> { (self.gaps > 0).then(|| self.cells * 100 / self.gaps) }
}

/// The entities a mind tracks, kept sorted by node.
#[derive(Clone, Debug, Default, Hash, PartialEq, Eq)]
pub struct Entities { pub list: Vec<Entity> }
impl Entities {
    pub fn get(&self, node: u32) -> Option<&Entity> { self.list.binary_search_by_key(&node, |e| e.node).ok().map(|k| &self.list[k]) }
    /// Note this tick's percepts that are in sight now (`Report::now`).
    pub fn observe(&mut self, m: &Mind<Runtime>, tick: u32) {
        for p in m.last.percepts.iter().filter(|p| m.last.now(p) && !m.kinds[p.kind as usize].landmark) {
            let k = match self.list.binary_search_by_key(&p.node, |e| e.node) {
                Ok(k) => k,
                Err(k) => { self.list.insert(k, Entity { node: p.node, id: p.entity, first: tick, last: tick, at: (p.x, p.y), ..Entity::default() }); k }
            };
            let e = &mut self.list[k];
            if e.seen > 0 && tick > e.last && tick - e.last <= 10 {
                e.cells += (p.x - e.at.0).unsigned_abs().max((p.y - e.at.1).unsigned_abs());
                e.gaps += tick - e.last;
            }
            if e.seen == 0 || tick > e.last { e.seen += 1; }
            e.last = tick; e.at = (p.x, p.y); e.id = p.entity;
        }
    }
    pub fn bytes(&self) -> usize { self.list.len() * std::mem::size_of::<Entity>() }
}

/// Strict senses: the people in sight now within `r` cells of `(x, y)`, nearest first, by this
/// mind's own percepts (`who` maps a node to a person).
pub fn seen_near(m: &Mind<Runtime>, who: &dyn Fn(u32) -> Option<usize>, x: i32, y: i32, r: i32) -> Vec<usize> {
    let mut v: Vec<(i32, usize)> = m.last.percepts.iter().filter(|p| m.last.now(p)).filter_map(|p| who(p.node).map(|j| (crate::mind::d2(p.x, p.y, x, y), j))).filter(|x| x.0 <= r * r).collect();
    v.sort(); v.dedup_by_key(|x| x.1);
    v.into_iter().map(|x| x.1).collect()
}

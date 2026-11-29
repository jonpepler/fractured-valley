//! Round 2, stage 4 (9.6): **the hunting world's rules, agreed before any strategy is compared,
//! and frozen.** Every rule a hunt's outcome hangs on is named here once, with why it is what it
//! is. The world (`people::world`) applies them; this module only gathers and fixes them, and
//! `fingerprint` pins them, so a later change can't slip in unnoticed (`tests/procedures.rs`,
//! `the_world_rules_are_frozen`). If a rule must change, every comparison is rerun and the note
//! says so.
//!
//! None was chosen by looking at which strategy it favours. Round 1's values are kept where they
//! had a reason; the one new rule is line of sight (round 1's open question 6).
//!
//! | Rule | Value | Why |
//! |---|---|---|
//! | A person walks | 1 cell a tick, charging too | one pace; nobody outruns a deer |
//! | A frightened person runs | 2 cells a tick | as stage 3 |
//! | A deer walks / runs | 1 / 2 cells a tick | a deer is much faster than a person over ground |
//! | Sight | 10 cells (a circle) | the people valley's sight since stage 1 |
//! | **Line of sight (new)** | a rock, windmill, oak or hut within a cell of the line, strictly between, blocks the view of people and deer (not of landmarks) | round 1's open question 6: hiding was a radius rule; big things block a view |
//! | Hiding | kept still a tick within 2 cells of such a thing: unseen beyond 3 cells | round 1's rule, kept: keeping still by cover hides you even in the open on its side |
//! | Strike | within 2 cells (a spear's reach); lands 700‰ on a hashed roll; a landed strike catches the deer | round 1's, kept |
//! | A deer's flight | 2 cells a tick, away from every person it sees weighted by closeness, 6 cells of look-ahead, never into a corner; it ends when no person is in sight | round 1 and stage 3 of round 2, kept |
//! | The deer's senses | sight only (no smell, no hearing) | downwind approach was considered and left out: one sense, so the planner's job is about sight |
//! | A hunt | 220 ticks, or until the deer is caught | round 1's |
//! | What hunters know | where the deer grazes (its meadow, paced: up to 2 cells off), the landmarks, nothing else | round 1's staging, the same in every condition |

use crate::people::world;

/// Cells a tick.
pub const PERSON_WALK: i32 = 1;
pub const PERSON_RUN: i32 = 2;
pub const DEER_WALK: i32 = 1;
pub const DEER_RUN: i32 = 2;
pub const SIGHT: i32 = world::SIGHT;
/// Line of sight on (`World::los`).
pub const LINE_OF_SIGHT: bool = true;
pub const COVER_R: i32 = world::COVER_R;
pub const SPOT_R: i32 = world::SPOT_R;
/// A strike reaches this far (cells, the larger of the two axes) and lands this often (per mille).
pub const STRIKE_R: i32 = world::STRIKE_R;
pub const HIT: i32 = world::HIT;
pub const FLEE_LOOK: i32 = world::FLEE_LOOK;
pub const HUNT_TICKS: u32 = super::runs::HUNT_TICKS;
/// The deer's knowledge given to every hunter: its meadow, off by up to this many cells.
pub const DEER_PACING: i32 = super::runs::DEER_PACING;

/// Every rule above as one number.
pub fn fingerprint() -> u64 {
    let vals: [i64; 14] = [PERSON_WALK as i64, PERSON_RUN as i64, DEER_WALK as i64, DEER_RUN as i64, SIGHT as i64, LINE_OF_SIGHT as i64, COVER_R as i64, SPOT_R as i64,
        STRIKE_R as i64, HIT as i64, FLEE_LOOK as i64, HUNT_TICKS as i64, DEER_PACING as i64, world::corner(3, 0) as i64];
    let mut h: u64 = 0xcbf29ce484222325;
    let mut put = |v: i64| { for b in v.to_le_bytes() { h ^= b as u64; h = h.wrapping_mul(0x100000001b3); } };
    for v in vals { put(v); }
    // (Review: the constants alone missed rules written as code.) What blocks a view, and line of
    // sight and flight on a fixed set of cases.
    for k in world::Kind::ALL { put(k.cover() as i64); }
    for (a, b, t) in [((0, 0), (10, 0), (5, 0)), ((0, 0), (10, 0), (9, 1)), ((0, 0), (10, 0), (5, 2)), ((3, 4), (12, 9), (8, 6)), ((0, 0), (10, 0), (10, 0))] { put(world::occludes(a.0, a.1, b.0, b.1, t.0, t.1) as i64); }
    for (x, y, fx, fy) in [(30, 20, 28, 20), (2, 2, 6, 6), (60, 5, 55, 5), (32, 38, 32, 30)] { let (a, b) = world::flee_step(x, y, fx, fy); put(a as i64); put(b as i64); }
    h
}

/// Frozen on 29 Nov, before the comparison was run (0xbb518caa5c7c4da2). Re-frozen after review
/// with the same rules, when the fingerprint was widened to cover rules written as code (what
/// blocks a view, line of sight, flight) and the world was made to read the strike reach and
/// pacing from these constants. No rule's value changed.
pub const FROZEN: u64 = 0xaa8e4852d4ca79f7;

/// Put the rules on a valley's world.
pub fn apply(w: &mut world::World) { w.cover = true; w.los = LINE_OF_SIGHT; }

/// Round 2, stage 5: **the mind's mechanisms a hunting comparison rests on, frozen** (stage 4's
/// review finding 1 and open question 8: freeze role strength before comparing). How strongly a
/// role holds (the margin a running choice keeps, the context a running procedure injects, how an
/// intent is held and focuses thought), how a plan is joined, how breaches become beliefs, what
/// gives a villager the idea of a hunt, and the stage-5 settings that feed choice (questions,
/// time of day, theory of mind). `the_mind_mechanisms_are_frozen` fails on any change. Frozen on
/// 29 Nov, before the stage-5 comparisons were run.
pub fn mind_fingerprint() -> u64 {
    use crate::hunt::{hunter as h, procs as p};
    use crate::mind as m;
    use crate::people::{api, stage5 as s5, tom};
    use crate::village::life as l;
    let vals: [i64; 30] = [m::SWITCH_MARGIN as i64, m::PLACE_CONTEXT as i64, m::INTENT_HOLD as i64, m::INTENT_LAPSE as i64, m::FOCUS_GAIN as i64, m::OPTION_AT as i64, m::WALK_COST as i64,
        h::ACCEPT_AT as i64, h::JOIN_SPAN as i64, h::LOYAL as i64, h::LOYAL_SPAN as i64, h::PLAN_MEMBER as i64, h::PLAN_TARGET as i64, h::PLAN_PLACE as i64, h::REACT_WINDOW as i64,
        p::CLOSE_IN as i64, p::REPLAN_MOVED as i64, p::BREACH_BELIEF as i64, p::REPORT_CUE as i64,
        l::HUNT_HUNGER as i64, l::HUNT_GAP as i64, l::PLAN_OVER as i64,
        s5::Q_GAP as i64, s5::Q_GAIN as i64, s5::RETELL as i64, tom::MIN_VOTES as i64, tom::VOTE_GAP as i64, tom::EV_PREDICT as i64, tom::SURPRISE_CUE as i64, api::TOD_CUE as i64];
    let mut x: u64 = 0xcbf29ce484222325;
    let mut put = |v: i64| { for b in v.to_le_bytes() { x ^= b as u64; x = x.wrapping_mul(0x100000001b3); } };
    for v in vals { put(v); }
    // (Review: constants alone miss rules written as code.) Fixed cases of the code: the light and
    // the time of day it gives, the thresholds a check uses, and the waiter's held expectation.
    for t in (0..301).step_by(7) { let l = api::light_at(t); put(l.level as i64); put(l.east as i64); put(api::tod_of(l) as i64); }
    for v in [m::IGNORE_BELOW as i64, crate::people::person::KNOWS_AT as i64, api::SUNSET as i64, api::EVENING as i64, api::NIGHT_TOD as i64, tom::CHANNELS as i64] { put(v); }
    let mut votes: tom::Votes = [(-1, 0); 3];
    for p in [3i16, 3, 5, 3, 7, 5, 3] { tom::vote(&mut votes, p); put(tom::confident(&votes).unwrap_or(-9) as i64); }
    let d = s5::S5Config::default();
    for b in [d.strict, d.tom, d.fluency, d.questions, d.habits, d.alone] { put(b as i64); }
    x
}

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
pub const STRIKE_R: i32 = 2;
pub const HIT: i32 = world::HIT;
pub const FLEE_LOOK: i32 = world::FLEE_LOOK;
pub const HUNT_TICKS: u32 = super::runs::HUNT_TICKS;
/// The deer's knowledge given to every hunter: its meadow, off by up to this many cells.
pub const DEER_PACING: i32 = 2;

/// Every rule above as one number.
pub fn fingerprint() -> u64 {
    let vals: [i64; 14] = [PERSON_WALK as i64, PERSON_RUN as i64, DEER_WALK as i64, DEER_RUN as i64, SIGHT as i64, LINE_OF_SIGHT as i64, COVER_R as i64, SPOT_R as i64,
        STRIKE_R as i64, HIT as i64, FLEE_LOOK as i64, HUNT_TICKS as i64, DEER_PACING as i64, world::corner(3, 0) as i64];
    let mut h: u64 = 0xcbf29ce484222325;
    for v in vals { for b in v.to_le_bytes() { h ^= b as u64; h = h.wrapping_mul(0x100000001b3); } }
    h
}

/// Frozen on 29 Nov, before the comparison was run.
pub const FROZEN: u64 = 0xbb518caa5c7c4da2;

/// Put the rules on a valley's world.
pub fn apply(w: &mut world::World) { w.cover = true; w.los = LINE_OF_SIGHT; }

//! **The stand-in world for the long trials** (brief 18, D1 option C and D2; decisions 12.30,
//! 12.34, 12.35). A 2D world several days' walk across, fed to today's minds only through the
//! mind-facing interface the engine will provide later (`research/mind-lab/world-api.md`).
//!
//! - `sense`: **the interface**: what a mind senses (ordered changes, a danger channel, the body)
//!   and what it can do. No cells, ticks or kind tags.
//! - `terrain`, `world`, `feed`: the world (hills, ridges, hollows, rivers, lakes, villages, light,
//!   wind, weather, smells on the wind, seasonal food, game, predators, wildfire, hearths, bodies
//!   with energy and water books, sound) and what each body's senses deliver.
//! - `bridge`: today's minds behind the interface, each with its own scene in its own felt frame;
//!   scheduling is a setting (`Sched::Coarse` or `Sched::Events`).
//! - `sim`: building a world and its people, stepping both, measures, the state hash.
//! - `save`, `harness`: checkpoints of a stand-in run, resumed exactly (damaged files refused),
//!   and `long_run --world wild`.
//! - `conflict`: WO23's contests between people (`aggr`): what starts one, its rounds, and what
//!   minds learn from them.
//! - `units`: the two distance units, `Metres` (the world) and `FeltSecs` (a mind's map).
//! - `walks`: distance walked per person-day and walks to water (a measure held by the run).
//!
//! Nothing here is used by any earlier stage; every earlier pin is untouched.

pub mod bridge;
pub mod conflict;
pub mod feed;
pub mod forage;
pub mod germs;
pub mod teach;
pub mod words;
pub mod harness;
pub mod fixed;
pub mod save;
pub mod sense;
pub mod sim;
pub mod sky;
pub mod terrain;
pub mod walks;
pub mod units;
pub mod vital;
pub mod world;

//! Round 2's toolkit (decision 9.10): habits a mind makes and uses instead of thinking something
//! through. A habit is **data** (a description in a small, typed, integer language) run by one
//! deterministic, fuel-bounded interpreter. The foundational habits, the schedule alternatives
//! and the habit-maker are all written in it; the habit-maker builds new descriptions from the
//! questions a mind keeps asking and what it has seen; the belt is the brain-tick interface.
//!
//! - `lang`: the description language (types, text and binary forms, hashing, plain words).
//! - `run`: the interpreter (state, fuel).
//! - `kit`: the foundational set, the schedule alternatives and the makers, as text.
//! - `cost`: static worst-case cost from a description, and which brain may reach for what.
//! - `maker`: the habit-maker's search (the `make` primitive).
//! - `belt`: a mind's habits and the calls a brain tick makes (`tell`, `ask`, `bind`, `tick`, `sleep`).
//! - `data`: observation streams (a generated routine valley, and a real village run).
//! - `study`: scoring habits against the truth.

pub mod belt;
pub mod cost;
pub mod data;
pub mod english;
pub mod card;
pub mod kit;
pub mod lang;
pub mod maker;
pub mod run;
pub mod study;

/// The toolkit's determinism runs: (name, hash). The first three use only generated worlds (pinned
/// in the tests); the last runs a real village (compared across builds, not pinned, as the
/// village's own code moves).
pub fn hashes() -> Vec<(&'static str, u64)> {
    use std::hash::{Hash, Hasher};
    let mut out = vec![];
    let st = data::routine(1, 8, 10, &[1, 2, 3], 100);
    let descs: Vec<lang::Desc> = kit::SCHEDULES.iter().map(|s| kit::load(s)).collect();
    let mut h = crate::rng::StateHasher::new(0x7a51);
    for s in study::schedules(&st, &descs, None, None, false) { h.write_u64(s.hash); }
    out.push(("habits: six schedule habits, routine valley, 10 days", h.finish()));
    let st = data::routine(2, 8, 16, &[1, 2], 100);
    let mut h = crate::rng::StateHasher::new(0x7a52);
    for r in study::with_maker(&st, kit::MAKER, 0, 400) { r.hash(&mut h); }
    out.push(("habits: the habit-maker on a routine valley, 16 days", h.finish()));
    let mut h = crate::rng::StateHasher::new(0x7a54);
    for src in kit::FOUNDATION.iter().chain(kit::SCHEDULES.iter()).chain([kit::MAKER, kit::FRUGAL_MAKER, kit::GO_FIND].iter()) { let d = kit::load(src); h.write_u64(d.digest()); h.write_u64(cost::bound(&d, &[]).ask as u64); }
    out.push(("habits: every kit description and its static bound", h.finish()));
    let st = data::village(3, 10, 3, &[1, 2], 4);
    let mut h = crate::rng::StateHasher::new(0x7a55);
    for s in study::schedules(&st, &descs, None, None, false) { h.write_u64(s.hash); }
    out.push(("habits (village): six schedule habits, 3 days", h.finish()));
    out
}

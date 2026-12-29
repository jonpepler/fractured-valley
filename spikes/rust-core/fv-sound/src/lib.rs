//! Sound from the simulation.
//!
//! Two parts, kept apart:
//!
//! - **Sound events** ([`event`], [`sense`], [`hear`]): what sounded, where,
//!   how loud and in which frequency bands. Worked out in integers from the
//!   world's own numbers, so every machine and thread count gets the same
//!   events, and creatures can one day act on them. [`sense::Ears`] reads a
//!   [`fv_core::sim::Sim`] after each tick and never changes it; [`hear`]
//!   says what of those events reaches a listener (spreading loss, loss in
//!   air by frequency, muffling by what stands in the way, and the ~3 ms/m
//!   delay of sound in air).
//! - **Playback** ([`synth`], [`wav`]): turns heard events into audio for a
//!   player. Floating point is fine here; nothing the simulation computes
//!   depends on it.
//!
//! Nothing here is recorded: every sound is synthesised from the events.
//! What each sounds like comes from what caused it: knocks ([`strike`]) from
//! the piece's own vibrations and the blow, fire ([`fire`]) from its heat, gas
//! and steam, wind ([`wind`]) from the air at the leaves, rain ([`drops`])
//! from its drops and what they hit. Breaking and boiling are still fixed
//! shapes over filtered noise. Left out, because the simulation
//! cannot yet cause them: flowing and dripping water (liquid water does not
//! yet move between cells), footsteps (fv-body is outside this crate), and
//! real rainfall (there are no falling drops; rain is poured water, see
//! [`sense`]).

pub mod drops;
pub mod event;
pub mod fire;
pub mod hear;
pub mod landing;
pub mod material;
pub mod modes;
pub mod scenes;
pub mod sense;
pub mod strike;
pub mod synth;
pub mod wav;
pub mod wind;

pub use event::{Event, Kind, AMBIENT, BANDS, BAND_HZ};
pub use hear::{hear_all, Heard};
pub use sense::Ears;

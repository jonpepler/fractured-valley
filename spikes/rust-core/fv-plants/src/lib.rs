//! WO25 spike: plants, trees, moss and lichen grown as booked engine matter.
//!
//! Design: `fractured-valley-store/research/plants-2026-12-22/design.md`.
//!
//! - Every gram of a plant is ordinary engine matter in ordinary cells
//!   (GRASS, LEAVES, WOOD, and organic mass in SOIL). Fire, rot, browsing and
//!   structure act on it as they act on any matter.
//! - The [`flora::Flora`] holds no matter: only what plants know of
//!   themselves (live shares, light received, the calendar).
//! - The growth clock ([`flora::Flora::grow_days`]) runs whole plant-days
//!   with the fine physics held, and books every exchange with the air
//!   ([`book`]), so the engine's books stay exact.
//!
//! Nothing here runs unless a caller asks: fv-core's ticks are unchanged.

pub mod book;
pub mod calendar;
pub mod flora;
pub mod foliage;
pub mod food;
pub mod grass;
pub mod ground;
pub mod light;
pub mod live;
pub mod near;
pub mod nitrogen;
pub mod nursery;
pub mod perch;
/// The weather interface, shared with rot and wildlife.
pub use fv_weather as planet;
pub mod replay;
pub mod save;
pub mod season;
pub mod species;
pub mod tree;
pub mod water;

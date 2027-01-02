//! Fractured Valley simulation core (spike).
//!
//! Energy-first: every transfer moves energy or mass from one place to
//! another, and [`ledger::Books`] checks that nothing is made or lost.

pub mod bodies;
pub mod cell;
pub mod checkpoint;
pub mod chem;
pub mod day;
pub mod ext_tags;
pub mod field;
pub mod flow;
pub mod gen;
pub mod hide;
pub mod ledger;
pub mod levels;
pub mod rad;
pub mod rng;
pub mod scene;
pub mod sim;
pub mod sleep;
pub mod snow;
pub mod structure;
pub mod substance;
pub mod statics;
pub mod support;
pub mod tables;
pub mod transport;
pub mod twilight;
pub mod units;
pub mod view;
pub mod weather;
pub mod world;
#[cfg(feature = "wind-two-res")]
pub mod wind2;

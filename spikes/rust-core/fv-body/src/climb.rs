//! Climbing (WO24): four contacts, holds found in cells, an exact friction
//! check. Being built; see the design note.

use crate::body::*;
use fv_core::world::World;

/// A climb in progress.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Climbing {
    /// Where the climber wants to get to, µm.
    pub goal: [i64; 3],
}

/// One tick of climbing.
pub fn step(_b: &mut Body, _w: &World, _c: &Climbing) -> Option<Outcome> { Some(Outcome::Refused) }

//! Eating (WO24): the hand takes food to the mouth, bite by bite, and its
//! mass and energy move into the stomach exactly. Being built.

/// An eat in progress.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Eating {
    pub hand: usize,
    pub tick: u32,
}

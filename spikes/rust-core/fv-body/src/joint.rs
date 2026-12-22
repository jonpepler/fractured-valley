//! Two-body acts: hugging, carrying, handing over (WO24). Being built.

/// A joint act with another body.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Joint {
    pub partner: u64,
    pub start: u64,
}

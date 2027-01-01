//! The tags of [`crate::sim::Sim::ext`], the extension slot: state kept by
//! crates outside fv-core (plants, bodies, animals) that must go into
//! checkpoints and [`crate::sim::Sim::hash`]. fv-core never reads or changes
//! the bytes under a tag; each tag belongs to one crate, which alone writes
//! and reads it.
//!
//! Every tag is listed here, with its owner, so two crates can't take the
//! same one. A tag is the four ASCII bytes of its name, little-endian (so it
//! reads as its name in a hex dump). Add a tag here before using it; never
//! change or reuse one, since saved checkpoints keep the number.

const fn tag(b: &[u8; 4]) -> u32 { u32::from_le_bytes(*b) }

/// Plants (`fv-plants`, work order WO25).
pub const PLANTS: u32 = tag(b"PLNT");
/// Creatures' bodies (work order WO24).
pub const BODIES: u32 = tag(b"BODY");
/// Animals (work order WO26).
pub const ANIMALS: u32 = tag(b"ANML");
/// Microbes (work order WO22).
pub const MICROBES: u32 = tag(b"MCRB");

/// Minds living in bodies in the blocks (`fv-lives`, work order WO35).
pub const LIVES: u32 = tag(b"LIVE");

/// Every registered tag, for the check that no two are the same.
pub const ALL: [u32; 5] = [PLANTS, BODIES, ANIMALS, MICROBES, LIVES];

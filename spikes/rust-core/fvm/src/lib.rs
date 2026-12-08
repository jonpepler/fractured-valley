//! Exact 64- and 128-bit integers with one API on every target.
//!
//! WebGPU's shading language has only 32-bit integers, so on the GPU an
//! `I` (i64) is two u32 words and a `W` (i128) four, with every operation
//! giving exactly Rust's i64/i128 bits (where Rust's wouldn't overflow).
//! On the CPU the same API is native i64/i128, unless the `soft` feature
//! forces the word version there too (to test it against native, and to
//! measure what it costs).
//!
//! Physics written against this API is written once: the CPU runs it
//! natively, rust-gpu compiles the soft version to SPIR-V, naga turns that
//! into WGSL for WebGPU.
#![no_std]

// The word version is always built on the CPU too (as `fvm::soft`), and the
// native one too (as `fvm::native`), so the host can check one against the
// other and against the GPU (`host -- ops`). The crate root is whichever
// this build uses.
#[cfg(target_arch = "spirv")]
mod soft;
#[cfg(not(target_arch = "spirv"))]
pub mod soft;
#[cfg(any(target_arch = "spirv", feature = "soft"))]
pub use soft::*;

#[cfg(not(target_arch = "spirv"))]
pub mod native;
#[cfg(not(any(target_arch = "spirv", feature = "soft")))]
pub use native::*;

/// Whether this build uses the u32-word version.
pub const SOFT: bool = cfg!(any(target_arch = "spirv", feature = "soft"));

//! Any row-4 strip (a grass fire refining ahead of itself on two levels),
//! with its size, wind and length from the environment: NX, NZ (cells),
//! WIND (mm/s), TICKS, FROM (the brick x the coarse level starts at),
//! SPARSE (0 or 1). E.g. `NX=256 TICKS=1000 cargo run --release -p fv-core
//! --example explore_strip`. Its helpers are the levels tests' own.
#[allow(dead_code, unused_imports)]
#[path = "../tests/levels.rs"]
mod levels;

fn main() { levels::explore_strip() }

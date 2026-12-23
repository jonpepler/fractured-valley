//! A body's own units, all integers.
//!
//! - length: µm; time: ticks (50 ms); velocity: µm/tick; mass: µg (fv-core's).
//! - energy inside a body: the quantum `q` = ½ µg (µm/tick)² = 2×10⁻¹⁹ J.
//!   Then kinetic energy is exactly `m·v²` q and potential energy exactly
//!   `2·m·g·z` q, so a body's books never round (R2 Q6).
//! - at the world boundary, energy crosses in whole µJ (fv-core's unit):
//!   1 µJ = [`Q_PER_UJ`] q. What doesn't make a whole µJ stays in the body.

/// q per µJ: 1 µJ / 2×10⁻¹⁹ J.
pub const Q_PER_UJ: i128 = 5_000_000_000_000;

/// Gravity, µm/tick² (9.8072 m/s²). Even on purpose: a ballistic step
/// moves `v − G/2` µm, an integer, and then the change in kinetic energy
/// equals the change in potential energy exactly (see `fall`).
pub const G: i64 = 24_518;
const _: () = assert!(G % 2 == 0);

/// One cell's edge, µm: fv-core's [`fv_core::substance::CELL_MM`] (10 cm,
/// or 5 cm with the `cell-5cm` feature). Every size a body has is a length
/// in µm; it becomes a count of cells only where a cell is looked up
/// ([`cells_floor`], [`cells_ceil`]).
pub const CELL: i64 = fv_core::substance::CELL_MM * 1_000;

/// How many whole cells fit in `um` µm (⌊um / CELL⌋): for a limit a body
/// may not exceed (a step up, a step down, how far it looks).
pub const fn cells_floor(um: i64) -> i64 { um.div_euclid(CELL) }

/// How many cells it takes to cover `um` µm (⌈um / CELL⌉): for room a body
/// needs clear (its height, a foot's head room).
pub const fn cells_ceil(um: i64) -> i64 { (um + CELL - 1).div_euclid(CELL) }

/// µm per tick from mm/s.
pub const fn mm_s(v: i64) -> i64 { v * 50 }

/// Kinetic energy, q: m·|v|².
pub fn kinetic(m: i64, v: [i64; 3]) -> i128 {
    let v2: i128 = v.iter().map(|&c| c as i128 * c as i128).sum();
    m as i128 * v2
}

/// Potential energy at height `z` µm, q: 2·m·G·z.
pub fn potential(m: i64, z: i64) -> i128 { 2 * m as i128 * G as i128 * z as i128 }

/// µJ → q.
pub fn q_of_uj(uj: i64) -> i128 { uj as i128 * Q_PER_UJ }

/// Joules (for display only) of an amount in q.
pub fn joules(q: i128) -> f64 { q as f64 * 2e-19 }

/// ⌊√n⌋ for n ≥ 0 (0 for n < 0), exact: integer Newton from a seed at or
/// above the root (a power of two from the bit length), which falls
/// monotonically to the floor root. No floats.
pub fn isqrt(n: i128) -> i128 {
    if n <= 0 { return 0 }
    if n < 1 << 62 { return isqrt_u64(n as u64) as i128 }
    let n = n as u128;
    let bits = 128 - n.leading_zeros();
    let mut x: u128 = 1 << bits.div_ceil(2);
    loop {
        let y = (x + n / x) >> 1;
        if y >= x { break }
        x = y;
    }
    x as i128
}

/// ⌊√n⌋ in 64-bit arithmetic (the same method as [`isqrt`]).
#[inline]
pub fn isqrt_u64(n: u64) -> u64 {
    if n == 0 { return 0 }
    let bits = 64 - n.leading_zeros();
    let mut x: u64 = 1 << bits.div_ceil(2);
    loop {
        let y = (x + n / x) >> 1;
        if y >= x { break }
        x = y;
    }
    x
}

/// Euclidean floor division of a 3-vector of µm into cells.
pub fn cell_of(p: [i64; 3]) -> [i64; 3] { p.map(|c| c.div_euclid(CELL)) }

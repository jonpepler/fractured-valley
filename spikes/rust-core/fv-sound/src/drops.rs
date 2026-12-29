//! What rain sounds like on what it falls on. The engine lays rain down as
//! so much water a tick; real rain that heavy comes in drops of a known
//! size, and what one drop does depends on where it lands:
//!
//! - in **a pond** it traps a bubble, which rings: 14 kHz and up for the
//!   small drops of a drizzle, lower for the big ones of a downpour (Medwin
//!   and others 1992; pitch by Minnaert 1933);
//! - on **bare soil** it flattens and soaks in: a dull pat;
//! - on **a leaf or a blade** it makes it flap, as a neighbour does in the
//!   wind; on **stone** it splashes, with nothing to ring.
//!
//! Integers only.

use crate::event::{Event, How, Kind, BANDS};
use fv_core::substance::{CELL_MM, GRASS, LEAVES, MOSS, SOIL};
use fv_core::world::B;

/// Drops landing in one place.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Drops {
    /// How many a second.
    pub touches: i64,
    /// Across, µm.
    pub um: i64,
    /// How much of its loudness each has lost after one cycle, in hundredths
    /// of an e-fold: 20 rings, 300 is a pat.
    pub fade: i64,
}

/// Sound power a tick's µg of rain gives off, pW, where it all sounds
/// [guess: moderate rain over 0.64 m² is then ~35 dB at 2 m].
const PW_PER_UG: i64 = 4;
/// A brick seen from above, mm² (0.64 m²).
const BRICK_MM2: i128 = (B as i64 * CELL_MM * B as i64 * CELL_MM) as i128;

/// Rain on 0.64 m² (a brick) arriving at `ug` a tick on `surface`
/// (a substance; 0 is open water).
pub fn patter(surface: u8, ug: i64, at: [i32; 3]) -> Option<Event> {
    if ug <= 0 { return None }
    // mm an hour: µg/tick × 20 × 3600 / 640 000 mm² × 10⁻³ mm³/µg; × 1000.
    let r_milli = ug as i128 * 72 * 1_000 / BRICK_MM2;
    // Marshall and Palmer (1948): drops of diameter D come as e^(−ΛD) with
    // Λ = 4.1 R^(−0.21) per mm; by volume the middling one is near 4/Λ. The
    // power is taken as 1/5.
    let mut fifth = 0i64; // of R, × 1000
    for step in [2_048, 1_024, 512, 256, 128, 64, 32, 16, 8, 4, 2, 1] { let t = (fifth + step) as i128; if t.pow(5) <= r_milli * 1_000_000_000_000 { fifth += step } }
    let um = (976 * fifth / 1_000).max(300);
    // Drops a second: µg × 20 over π/6 D³ (1 µg of water is 10⁶ µm³).
    let touches = ((ug as i128 * 20 * 1_000_000 * 1_910) / (um as i128).pow(3) / 1_000).max(1) as i64;
    // How much of a drop's blow is heard, ‰, by what it lands on [guesses].
    let (share, fade) = match surface { 0 => (1_000, 20), SOIL => (100, 300), GRASS | LEAVES | MOSS => (1_000, 120), _ => (300, 200) };
    let mut e = Event::new(Kind::Water, surface, at, (ug * PW_PER_UG * share / 1_000).max(1), 0);
    e.how = How::Drops(Drops { touches, um, fade });
    Some(e)
}

/// How that is shared between octaves, of 4096.
pub fn bands(surface: u8, d: &Drops) -> [u16; BANDS] {
    match surface {
        // Bubbles: drops of 0.8 to 1.1 mm ring at 14 kHz (the top octave
        // here is the nearest there is), those over 2.2 mm between 1 and
        // 10 kHz; between the two sizes, none. The bigger the rain's drops,
        // the more of it is the second kind.
        0 => {
            let low = ((d.um - 800).clamp(0, 2_400) * 4_096 / 2_400) as u16; // 0.8 mm: none; 3.2 mm: all
            let high = 4_096 - low;
            [0, 0, 0, 0, low / 5, low / 5 * 2, low / 5 * 2 + high / 5, high / 5 * 4]
        }
        // A drop is stopped in the time it takes to fall its own width, ~0.3 ms
        // at 6 m/s, so it presses at up to 1 to 2 kHz; soil gives on top of that.
        SOIL => [40, 120, 500, 1_200, 1_300, 700, 200, 36],
        GRASS | LEAVES | MOSS => crate::wind::FLAP,
        _ => [0, 20, 100, 400, 900, 1_200, 1_000, 476],
    }
}

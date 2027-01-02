//! What a fire sounds like, from what it is doing. Two separate things:
//!
//! - the **roar** is hot gas swelling as its burning speeds up and slows
//!   down. A flame burning at a steady rate is silent; what is heard is the
//!   rate of change of its heat, p = (γ − 1)/(4πc²r) · dQ/dt (as used by
//!   Chadwick & James 2011, eq. 3);
//! - a **pop** is one pocket of gas or steam bursting out of closed wood,
//!   because it was made faster than the wood lets it seep away.
//!
//! Integers only: these are events, the same on every machine.

use crate::event::{isqrt, BANDS};
use fv_core::cell::Cell;
use fv_core::rng;
use fv_core::substance::{Substance, CELL_MM, KINDLING, WOOD};

// ---- the roar -----------------------------------------------------------

/// A brick's flame as a sound source.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Flame {
    /// Heat it gives off, W.
    pub watts: i64,
    /// How much that changed since the last tick, W.
    pub change: i64,
    /// Across the fire it belongs to, mm (the circle of the same area).
    pub across_mm: i64,
    /// How often that fire puffs, thousandths of a Hz.
    pub puff_mhz: i64,
    /// Where its smallest eddies are and the roar ends, Hz.
    pub top_hz: i64,
    /// Sound power in each octave band, pW.
    pub bands: [i64; BANDS],
}

/// A fire more than this across burns as several side by side, each puffing
/// on its own [guess: pool fires stop necking in as one at a few metres].
const WIDEST_MM2: i64 = 7_000_000; // 3 m across

/// The part of a fire's heat that comes and goes with each puff, ‰ (rms)
/// [guess: the light of puffing pool fires swings by a few tenths].
const SWING_PERMILLE: i64 = 300;

/// A brick's share of a fire. `watts` and `change` are the brick's,
/// `fire_watts` and `fire_mm2` (seen from above) the whole connected fire's.
pub fn flame(watts: i64, change: i64, fire_watts: i64, fire_mm2: i64) -> Flame {
    // Too big to puff as one: only a part of it moves together.
    let area = fire_mm2.clamp(10_000, WIDEST_MM2);
    let together = (fire_watts as i128 * area as i128 / fire_mm2.max(10_000) as i128) as i64;
    let across_mm = isqrt(area * 1_273 / 1_000).max(1); // √(4A/π)
    // Buoyant fires puff at 1.68/√D Hz, D in m (Malalasekera, Versteeg &
    // Gilchrist 1996): 1680 mHz × √(1000/D mm).
    let puff_mhz = 1_680 * isqrt(1_000_000_000 / across_mm) / 1_000;
    // Gas in a flame rises at about 1.9 Q^(1/5) m/s, Q in kW (McCaffrey
    // 1979); its eddies end √Re times faster than the largest, with hot
    // gas's viscosity 1.2·10⁻⁴ m²/s (air at ~1000 K).
    let u_mm = 1_900 * fifth_root_milli(together / 1_000) / 1_000;
    let re = u_mm * across_mm / 120;
    let top_hz = (puff_mhz * isqrt(re) / 1_000).max(1);
    // Bricks of one fire swell together: their pressures add, so each one's
    // power is its heat times the whole fire's.
    let q = isqrt((watts.max(0) as i128 * together.max(0) as i128).min(i64::MAX as i128) as i64);
    // dQ/dt, W/s: the puffing the engine cannot resolve, 2πf·swing·Q, and
    // the change it did work out, over a 50 ms tick; unrelated, so they add
    // as squares.
    let puffing = (q as i128 * SWING_PERMILLE as i128 * 6_283 * puff_mhz as i128 / 1_000_000_000).min(1 << 40) as i64;
    let seen = (change.abs() * 20).min(1 << 40);
    // Power 4πr²p²/ρc with p as above: (dQ/dt)² × 2.31·10⁻¹⁵ W, in pW ×10⁻³.
    // ((γ−1)/(4πc²) = 2.75·10⁻⁷; 4π/413 of its square is 2.31·10⁻¹⁵.)
    let sq = puffing as i128 * puffing as i128 + seen as i128 * seen as i128;
    // Above the puffing the power falls as f^(−5/2) (Abugov & Obrezkov 1978;
    // Clavin & Siggia 1991, both as given by Chadwick & James), so what is
    // left above f is (f₀/f)^(3/2).
    let above = |hz10: i64| -> i64 { let x = (puff_mhz * 10_486 / hz10.max(1)).min(1 << 20); isqrt(x * x * x) }; // Q30
    const EDGES: [i64; BANDS + 1] = [442, 884, 1_768, 3_536, 7_071, 14_142, 28_284, 56_569, 113_137]; // tenths of Hz
    let bands = core::array::from_fn(|b| {
        let part = (above(EDGES[b]) - above(EDGES[b + 1])).max(0) as i128;
        let mut p = sq * part * 231 / 100 / 1_000 / (1 << 30);
        // Past the smallest eddies there is nothing left to burn unevenly:
        // −18 dB an octave more, the steep end of a turbulent cascade [guess].
        let mid = EDGES[b] as i128 * 141 / 1_000;
        let top = top_hz as i128;
        if mid > top { p = p * top * top / mid / mid * top * top / mid / mid * top * top / mid / mid }
        p.min(1 << 50) as i64
    });
    Flame { watts, change, across_mm, puff_mhz, top_hz, bands }
}

/// 1000 × the fifth root of n, by halving.
fn fifth_root_milli(n: i64) -> i64 {
    let (mut lo, mut hi) = (0i64, 100_000i64);
    let want = n.max(0) as i128 * 1_000_000_000_000_000;
    while lo < hi { let m = (lo + hi + 1) / 2; if (m as i128).pow(5) <= want { lo = m } else { hi = m - 1 } }
    lo
}

// ---- pops ---------------------------------------------------------------

/// One pocket of gas bursting out of wood.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pop {
    /// Across the pocket, µm.
    pub um: i64,
    /// How long it takes to empty through its crack, µs.
    pub us: i64,
    /// When in the tick it bursts, µs.
    pub at_us: u32,
    /// Share of the gas behind it that was steam, ‰.
    pub steam: u16,
}

/// Pockets that burst for each gram of gas closed wood gives off without
/// letting any seep: more than 1000 bursts a minute were counted by a
/// microphone on a burning fir board giving about a kilowatt of flame
/// (Grosshandler & Jackson 1992), and a kilowatt is about 0.08 g of wood gas
/// a second at 13 kJ/g. Those are bursts of every size down to [`LEAST_UM`].
const POPS_PER_GRAM: i64 = 200;
/// The smallest pockets: a softwood's resin canals and vessels are about a
/// tenth of a millimetre across [guess that these are what was counted].
const LEAST_UM: i64 = 100;
/// Smaller than this is not worth a voice: a 0.3 mm pocket is at the edge of
/// hearing from 2 m.
const HEARD_UM: i64 = 300;
/// The largest: no pocket is bigger than half the stick, nor than 20 mm.
const MOST_UM: i64 = 20_000;

/// Wood, whose cells are closed tubes that hold gas in. (Dry leaves crackle
/// too, by curling and tearing, which the engine does not work out.)
pub fn closed_wood(c: &Cell) -> bool { matches!(c.substance, WOOD | KINDLING) && c.solid[0].0 > 0 }

/// Where gas comes out of a wood cell: (area mm², way out from the middle in
/// tenths of a mm). Loose sticks breathe over all their surface; a log cell
/// chars from one face (as the engine's own charring has it).
fn way_out(c: &Cell, subs: &[Substance]) -> (i64, i64) {
    if c.permeable(subs) {
        let sigma = subs[c.substance as usize].surface_per_volume.max(1);
        (c.inner_surface_mm2(subs).max(1), (20_000 / sigma).clamp(1, 500)) // radius of a round stick, 2/σ
    } else { (CELL_MM * CELL_MM, CELL_MM * 5) }
}

/// How far gas made in wood is trapped rather than let out, in 1/4096: the
/// pressure it would take to push it out through the pores against the
/// pressure that splits the wood.
///
/// Darcy: p = u·μ·L/k, with u the gas's speed at the splitting pressure.
/// Wood gas at 600 K (M 30): RT/M 1.66·10⁵; viscosity 3·10⁻⁵ Pa·s; Douglas
/// fir splits along its grain at 2.3 MPa (Wood Handbook, tension across the
/// grain; from memory) and lets gas across it at ~10⁻¹⁶ m² (measured
/// softwoods span 10⁻¹⁷–10⁻¹⁵ [guess in the middle]). Together
/// p/split = 9.4 × flux (kg/m²s) × way out (mm).
///
/// `run` is how far it is to the nearer end of the log along its grain, cells
/// (0: not known). Gas has that way out too: along its tubes wood passes
/// [`ALONG`] times what it does across them, so in a short log most of it goes
/// there, and nothing bursts.
fn trapped_q12(c: &Cell, subs: &[Substance], gas_ug: i64, run: i64) -> i64 {
    let (area, out) = way_out(c, subs);
    // Water in the pores is in the way: what is open to gas falls as the
    // cube of the share left dry (Corey's relation).
    // Dry wood (500 kg/m³, its walls 1500) holds at most 4/3 of its weight.
    let cap = (c.solid_mass().0 * 4 / 3).max(1);
    let dry = (4096 - (c.water.0 as i128 * 4096 / cap as i128).min(3_900) as i64).clamp(196, 4096);
    let open = (dry * dry / 4096 * dry / 4096).max(1);
    // Charcoal is open where wood is shut: its permeability is about a
    // thousand times wood's across the grain [guess from the range measured],
    // reached as the square of how far the cell has charred, since a skin of
    // wood left shut still holds the gas behind it.
    let [wood, char, _] = subs[c.substance as usize].composition;
    let left = (c.solid[0].0 as i128 * char as i128 * 4096 / (c.solid[1].0.max(1) as i128 * wood.max(1) as i128)).min(4096) as i64;
    let gone = 4096 - left;
    let open = open * (4096 + 1_000 * (gone * gone / 4096)) / 4096;
    // flux = µg × 0.02 / mm²; × 9.4 × mm: 0.0188 per tenth of a mm.
    let r = (gas_ug.max(0) as i128 * out as i128 * 77 * 4096 / open as i128 / area as i128).min(1 << 40) as i64;
    // (Both ways side by side, each by how easily it passes: the way along is as
    // wide as a cell.)
    let r = if run > 0 && !c.permeable(subs) { let far = run * CELL_MM * 10; r / (1 + ALONG * out / far) } else { r };
    (r as i128 * 4096 / (r as i128 + 4096)) as i64
}

/// How much better wood passes gas along its grain than across it. Comstock
/// (1970, abstract) found 500 to 80,000 times in softwoods [guess: near the
/// low end, as the valves between its tubes close in drying].
const ALONG: i64 = 1_000;

/// The pockets that burst in one wood cell this tick, given the wood that
/// turned to gas and the water that boiled inside it, µg.
pub fn pops(c: &Cell, subs: &[Substance], gas_ug: i64, steam_ug: i64, seed: u64, tick: u64, place: u64, each: impl FnMut(Pop)) { pops_in(c, subs, gas_ug, steam_ug, 0, seed, tick, place, each) }

/// The same in a log whose nearer end is `run` cells away along the grain.
#[allow(clippy::too_many_arguments)]
pub fn pops_in(c: &Cell, subs: &[Substance], gas_ug: i64, steam_ug: i64, run: i64, seed: u64, tick: u64, place: u64, mut each: impl FnMut(Pop)) {
    // By volume: a gram of steam (M 18) is 5/3 of a gram of wood gas (M 30).
    let all = gas_ug.max(0) + steam_ug.max(0) * 5 / 3;
    if all <= 0 { return }
    let trapped = trapped_q12(c, subs, all, run);
    // Pocket sizes: the energies of cracks in brittle things fall as a power
    // law with exponent 2/3 (the Gutenberg–Richter one), and a pocket's energy
    // goes as its size cubed, so the count above a size goes as size⁻².
    let due = (all as i128 * POPS_PER_GRAM as i128 * (LEAST_UM * LEAST_UM) as i128 * trapped as i128 * (1i128 << 32)
        / ((HEARD_UM * HEARD_UM) as i128 * 1_000_000 * 4096)) as u64;
    let h = rng::hash(seed, tick, place, 0x50_4f_50);
    let n = (due + (h & 0xffff_ffff)) >> 32;
    let most = (way_out(c, subs).1 * 100).min(MOST_UM);
    for k in 0..n.min(4) {
        let h = rng::hash(seed, tick, place, 0x50_4f_51 + k);
        let u = ((h & 0xffff_ffff) as i64).max(1);
        let um = isqrt(((HEARD_UM * HEARD_UM) as i128 * (1i128 << 32) / u as i128).min(1 << 40) as i64).min(most);
        each(Pop {
            um,
            // The crack opens by its strain, ~2 × 2.3 MPa over 0.8 GPa (the
            // engine's wood, across the grain) = 1/170 of its length, and gas
            // at 600 K leaves at the speed of sound: size³ through
            // size × size/170 at 270 m/s is 0.63 µs per µm.
            us: (um * 63 / 100).max(1),
            at_us: ((h >> 32) % 50_000) as u32,
            steam: (steam_ug.max(0) * 5 / 3 * 1000 / all) as u16,
        });
    }
}

// ---- the hiss of a wet log ------------------------------------------------

/// How the ends of a wet log sizzle, by octave: bubbles about a millimetre
/// across ring near 6.5 kHz (Minnaert, 3.26 m/s over the radius).
pub const SIZZLE: [u16; BANDS] = [0, 0, 0, 0, 96, 700, 1_600, 1_700];

/// The sound of `steam_ug` of steam made in a tick in a wood cell and let out
/// along its grain, pW. 0 once the wood holds no more water than its walls do
/// (300 ‰): then it leaves dry, through the open tubes, unheard.
///
/// While the tubes hold water the steam pushes it out ahead of it and bubbles
/// through it at the log's end. A µg of steam is 1.7 µl, some three bubbles a
/// millimetre across [guess], each with 1.9·10⁻⁷ J in its skin (π·d²·σ, 0.06 N/m
/// near the boil); the part of that which is heard when it bursts is taken as of
/// other small soft things (10⁻⁵ [guess]). A gram a second is 57 dB a metre off.
pub fn sizzle(c: &Cell, subs: &[Substance], steam_ug: i64, run: i64) -> i64 {
    if c.permeable(subs) || steam_ug <= 0 || run <= 0 || c.water.0 * 10 < c.solid_mass().0 * 3 { return 0 }
    let free = 4096 - trapped_q12(c, subs, steam_ug * 5 / 3, run);
    (steam_ug as i128 * 124 * free as i128 / 4096).min(1 << 50) as i64
}

impl Pop {
    /// The pitch the pocket rings at as it empties, Hz: air in a hollow behind
    /// a slot (Helmholtz), c/2π·√(slot/(hollow × wall)), with the hollow's
    /// size cubed, a slot as long and 1/170 as wide, and as much wall again;
    /// c is 490 m/s in gas at 600 K. That is 6 m/s over the size.
    pub fn hz(&self) -> i64 { 6_000_000 / self.um.max(1) }

    /// Sound energy, pJ. The pocket's gas swells 23-fold (2.3 MPa to
    /// 0.1 MPa) as it leaves, a flow of 36 × size² m³/s (size in m) that
    /// starts in a quarter of a ring, size/24; a flow starting radiates
    /// ρU²/(4πc·t): 8.65 × size³ J.
    pub fn energy(&self) -> i64 { ((self.um as i128).pow(3) * 865 / 100_000_000).max(1) as i64 }

    /// Shared between octaves, of 4096: a third at its pitch; its sharp start,
    /// its short life and its jet spread the rest, more above than below.
    pub fn bands(&self) -> [u16; BANDS] {
        let b = crate::event::band_of(self.hz().min(20_000) as u32);
        let mut s = [0u16; BANDS];
        for (step, part) in [(-2i32, 300u16), (-1, 800), (0, 1_400), (1, 1_000), (2, 596)] { s[(b as i32 + step).clamp(0, BANDS as i32 - 1) as usize] += part }
        s
    }
}

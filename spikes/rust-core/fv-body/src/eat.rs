//! Taking matter into a hand, and eating it (WO24).
//!
//! ## Take
//!
//! A standing, still body reaches a cell (the hand within `Build::arm` of
//! the shoulder, which can stoop from 1.4 m down to 0.6 m above the soles:
//! a crouch, DESIGN) and takes up to a hand's load, [`HAND_LOAD`], of its
//! matter: each solid part (volatile, char, mineral) and its water by the
//! same share, and that share of the solid's heat (`skin`, `solid_energy`)
//! and of its decay energy. The chemical energy goes with the volatile and
//! char parts it sits in (fv-core counts it from them, `Cell::chemical`).
//! The cell is written directly and the world's books take the other side
//! (`commands -= µJ`, `commands_mass -= µg`); the body books the same
//! amounts as taken (`taken`, `taken_mass`). The body is still, so its
//! growing mass changes no kinetic energy. Lifting the piece from the cell
//! to the hand is muscle work at 25 % efficiency, all ending as heat (the
//! body's books hold no potential energy of what it holds, so the lift's
//! work is not stored).
//!
//! ## Eat
//!
//! The hand cycles to the mouth and back ([`CYCLE`] ticks a bite). At the
//! mouth ([`BITE_AT`]) one bite, [`BITE`] µg, moves from the hand to the
//! stomach: its share of each part and of the water, the exact chemical
//! energy of the parts bitten (µJ, as fv-core counts it) to `stomach`, and
//! its share of the piece's heat to the body's `heat`. All inside the body,
//! so its books don't move. Digestion ([`digest`]) then moves the stomach's
//! food energy to the store at [`DIGEST_Q`] a tick; the stomach's mass stays
//! (breathing and waste are a known gap, design note).
//!
//! Timing (DESIGN, from the brief): reach 0.7 s (Flash & Hogan 1985 minimum
//! jerk, drawn only), a bite of 8 g (prior-art §10: adult default 8 g), one
//! bite every 2.5 s. Real chewing of a solid 8 g bite takes 10–25 s
//! (prior-art §10, ~1 chew/s, 20–25 chews); 2.5 s is a game-speed choice.

use crate::body::*;
use crate::units::*;
use fv_core::cell::{CHAR, VOLATILE};
use fv_core::sim::Sim;
use fv_core::substance::{Substance, CHAR_CHEMICAL};

/// The most a hand takes at once, µg (2 kg).
pub const HAND_LOAD: i64 = 2_000_000_000;
/// One bite, µg (8 g).
pub const BITE: i64 = 8_000_000;
/// Ticks from the hand leaving to its reaching the mouth (0.7 s).
pub const REACH: u32 = 14;
/// The tick of a bite cycle at which the bite is taken (hand at mouth).
pub const BITE_AT: u32 = REACH;
/// Ticks the hand stays at the mouth.
pub const AT_MOUTH: u32 = 4;
/// Ticks per bite cycle (2.5 s): reach, bite, hand back, chew.
pub const CYCLE: u32 = 50;
/// Digestion, q per tick: 200 W × 50 ms = 10 J. Intestinal absorption of
/// carbohydrate tops out near 1 g/min of glucose (~270 W); 200 W is a
/// round figure under it (ESTIMATE).
pub const DIGEST_Q: i128 = 10 * 1_000_000 * Q_PER_UJ;
/// Shoulder height range above the soles, µm: standing to stooping.
pub const SHOULDER_HIGH: i64 = 1_400_000;
pub const SHOULDER_LOW: i64 = 600_000;
/// Where a hand holds a piece, above the soles, µm.
pub const HAND_Z: i64 = 800_000;

/// An eat in progress.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Eating {
    /// The hand holding the food.
    pub hand: usize,
    /// Tick within the current bite cycle, 0..CYCLE.
    pub tick: u32,
    /// Bites taken so far.
    pub bites: u32,
    /// What has gone into the stomach so far: µg, and food energy µJ.
    pub mass: i64,
    pub energy: i64,
}

/// How far the hand is from its rest toward the mouth, 0..=1000 (render
/// side: a minimum-jerk curve out, a pause at the mouth, the same back,
/// then rest while chewing).
pub fn hand_at_mouth(e: &Eating) -> u16 {
    let mj = |t: u32| -> i64 {
        // 10τ³ − 15τ⁴ + 6τ⁵ with τ in ‰, → ‰.
        let tau = (t.min(REACH) as i64) * 1000 / REACH as i64;
        (10 * tau.pow(3) * 1_000_000 - 15 * tau.pow(4) * 1000 + 6 * tau.pow(5)) / 1_000_000_000_000
    };
    let t = e.tick;
    let v = if t <= REACH { mj(t) } else if t <= REACH + AT_MOUTH { 1000 } else if t <= 2 * REACH + AT_MOUTH { 1000 - mj(t - REACH - AT_MOUTH) } else { 0 };
    v.clamp(0, 1000) as u16
}

/// The chemical energy of parts of substance `s`, µJ (as fv-core counts it).
fn chemical(s: &Substance, solid: [i64; 3]) -> i64 { solid[VOLATILE] * s.volatile_chemical.0 + solid[CHAR] * CHAR_CHEMICAL.0 }

/// Whether `s` is something a body can eat: it holds food (chemical)
/// energy and nothing radioactive. (fv-core has no food substance yet:
/// leaves, grass, wood and kindling stand in.)
pub fn edible(s: &Substance) -> bool { s.volatile_chemical.0 > 0 && s.nuclear.0 == 0 }

/// The distance², µm², from the nearest shoulder point (a vertical segment
/// over the soles, standing to stooping) to the nearest point of cell `c`.
pub fn reach2(b: &Body, c: [i64; 3]) -> i128 {
    let lo = [c[0] * CELL, c[1] * CELL, c[2] * CELL];
    let hi = [lo[0] + CELL, lo[1] + CELL, lo[2] + CELL];
    let gap = |p: i64, l: i64, h: i64| if p < l { l - p } else if p > h { p - h } else { 0 };
    let dx = gap(b.pos[0], lo[0], hi[0]) as i128;
    let dy = gap(b.pos[1], lo[1], hi[1]) as i128;
    let (z0, z1) = (b.pos[2] + SHOULDER_LOW, b.pos[2] + SHOULDER_HIGH);
    let dz = (if z1 < lo[2] { lo[2] - z1 } else if z0 > hi[2] { z0 - hi[2] } else { 0 }) as i128;
    dx * dx + dy * dy + dz * dz
}

/// Take matter from cell `c` into `hand` (module docs): `Took` or `Refused`.
pub fn take(b: &mut Body, c: [i64; 3], hand: usize, sim: &mut Sim) -> Outcome {
    if b.mode != Mode::Stand || b.vel != [0; 3] || hand > 1 || b.hands[hand].is_some() { return Outcome::Refused }
    let w = &mut sim.world;
    if c.iter().any(|&v| v < 0) || c[0] >= w.nx as i64 || c[1] >= w.ny as i64 || c[2] >= w.nz as i64 { return Outcome::Refused }
    if reach2(b, c) > b.build.arm as i128 * b.build.arm as i128 { return Outcome::Refused }
    let (x, y, z) = (c[0] as usize, c[1] as usize, c[2] as usize);
    let cell = *w.get(x, y, z);
    let solid = cell.solid_mass().0;
    if solid <= 0 { return Outcome::Refused }
    let all = solid + cell.water.0;
    // Share num/den of everything: all of it, or a hand's load.
    let (num, den) = (all.min(HAND_LOAD) as i128, all as i128);
    let share = |v: i64| (v as i128 * num / den) as i64;
    let parts = cell.solid.map(|m| share(m.0));
    let water = share(cell.water.0);
    let (skin, core, nuclear) = (share(cell.skin.0), share(cell.solid_energy.0), share(cell.nuclear.0));
    let chem = chemical(&w.subs[cell.substance as usize], parts);
    let mass = parts.iter().sum::<i64>() + water;
    if mass <= 0 { return Outcome::Refused }
    let uj = skin + core + nuclear + chem;
    let cm = w.get_mut(x, y, z);
    for k in 0..3 { cm.solid[k].0 -= parts[k] }
    cm.water.0 -= water;
    cm.skin.0 -= skin;
    cm.solid_energy.0 -= core;
    cm.nuclear.0 -= nuclear;
    sim.books.commands -= uj as i128;
    sim.books.commands_mass -= mass as i128;
    b.hands[hand] = Some(Held { substance: cell.substance, solid: parts, water, energy: q_of_uj(uj) });
    b.taken += q_of_uj(uj);
    b.taken_mass += mass;
    // Lifting it to the hand: muscle work at 25 % efficiency, to heat.
    let lift = potential(mass, b.pos[2] + HAND_Z - (c[2] * CELL + CELL / 2));
    if lift > 0 { b.burn(4 * lift) }
    Outcome::Took { mass }
}

/// Start eating what `hand` holds. Refused if not standing, the hand is
/// empty, or what it holds isn't food.
pub fn start(b: &mut Body, hand: usize, subs: &[Substance]) -> Option<Outcome> {
    if b.mode != Mode::Stand || hand > 1 { return Some(Outcome::Refused) }
    let Some(h) = b.hands[hand] else { return Some(Outcome::Refused) };
    if !edible(&subs[h.substance as usize]) { return Some(Outcome::Refused) }
    b.mode = Mode::Eat(Eating { hand, tick: 0, bites: 0, mass: 0, energy: 0 });
    None
}

/// One tick of eating. `Ate` once the hand is empty and the last bite's
/// cycle is done.
pub fn step(b: &mut Body, mut e: Eating, subs: &[Substance]) -> Option<Outcome> {
    if b.hands[e.hand].is_none() && e.bites == 0 { b.mode = Mode::Stand; return Some(Outcome::Refused) }
    e.tick += 1;
    if e.tick == BITE_AT { bite(b, &mut e, subs) }
    if e.tick >= CYCLE {
        e.tick = 0;
        if b.hands[e.hand].is_none() {
            b.mode = Mode::Stand;
            return Some(Outcome::Ate { mass: e.mass, energy: e.energy });
        }
    }
    b.mode = Mode::Eat(e);
    None
}

/// One bite: hand → stomach (mass and food energy) and → body heat (the
/// piece's warmth). Exact, inside the body.
fn bite(b: &mut Body, e: &mut Eating, subs: &[Substance]) {
    let Some(mut h) = b.hands[e.hand] else { return };
    let s = &subs[h.substance as usize];
    let m = h.mass();
    if m <= 0 { b.hands[e.hand] = None; return }
    let (num, den) = (BITE.min(m) as i128, m as i128);
    let share = |v: i64| (v as i128 * num / den) as i64;
    let parts = h.solid.map(share);
    let water = share(h.water);
    let mass = parts.iter().sum::<i64>() + water;
    let chem = chemical(s, parts);
    // The piece's heat (all it holds but food energy), the bite's share.
    let heat_all = h.energy - q_of_uj(chemical(s, h.solid));
    let heat = if num == den { heat_all } else { heat_all * mass as i128 / m as i128 };
    for k in 0..3 { h.solid[k] -= parts[k] }
    h.water -= water;
    h.energy -= q_of_uj(chem) + heat;
    b.stomach_mass += mass;
    b.stomach += q_of_uj(chem);
    b.heat += heat;
    b.hands[e.hand] = if h.mass() == 0 { debug_assert_eq!(h.energy, 0); None } else { Some(h) };
    e.bites += 1;
    e.mass += mass;
    e.energy += chem;
}

/// Digestion: the stomach's food energy into the store, [`DIGEST_Q`] a
/// tick. The mass stays in the stomach (no breathing or waste yet).
pub fn digest(b: &mut Body) {
    let d = b.stomach.min(DIGEST_Q);
    if d > 0 { b.stomach -= d; b.store += d }
}

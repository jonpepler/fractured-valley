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
//! A take is not instant ([`Taking`], `Mode::Take`): the body turns to the
//! cell (its feet replanted across the new heading), the hand travels out
//! to the cell's near face over [`reach_ticks`], closes on the matter for
//! [`GRASP`] ticks, and comes back over the return ticks. The matter moves
//! into the hand **at contact** (the first tick of the grasp, booked as
//! above, the lift paid then); the outcome comes **at the return**, when
//! the hand is home and the body stands again: `Took { mass }`, or
//! `Refused` if by contact there was nothing left to take (or the store
//! could no longer pay for the lift). Everything that can be judged at the
//! start (standing still, a free hand, in reach, matter there, a store that
//! can pay for the lift) is judged then and refused at once. A `Stand` or
//! `WalkTo` cuts a take short (`Interrupted`, and `Took` if the hand
//! already holds the matter); so does the ground going (it falls, the
//! matter in hand).
//!
//! Timing (Fitts 1954, in MacKenzie's 1992 Shannon form): the reach takes
//! `a + b·log₂(D/W + 1)` with D the hand's travel from where it hangs to
//! the cell's near face, W the cell's edge (10 cm), a = 0.25 s and b = 0.15 s a
//! bit ([`FITTS_A_MS`], [`FITTS_B_MS`]; ESTIMATE, in the range fitted to
//! reach-to-grasp movements, whose times run ~0.5–1 s: Jeannerod 1984,
//! Marteniuk et al. 1987); a target below the hips adds a stoop, up to
//! [`STOOP_MS`] at the ground (DESIGN), out and back. The return is
//! [`BACK_MS`] plus the stoop's rise. Clamped to 0.5–0.9 s out. A table
//! 0.45 m ahead at 0.8 m: 0.6 s out, 0.2 s grasp, 0.5 s back; a cell at the
//! feet: 0.9 s out, 0.7 s back.
//!
//! ## Eat
//!
//! Each bite is a cycle: the hand reaches to the mouth ([`REACH`] ticks,
//! minimum jerk, drawn only); at the mouth ([`BITE_AT`]) one bite, [`BITE`]
//! µg, moves from the hand to the **mouth** (`Eating::mouth_mass`, its exact
//! digestible energy µJ, by the table in `food`, to `Eating::mouth`), and its
//! share of the piece's heat to the body's `heat`. The hand goes back while
//! the bite is chewed for [`chew_ticks`] (chews from the bite's mass and the
//! food's toughness, at [`CHEWS_PER_S10`]/10 a second); then it is
//! swallowed: mouth → stomach in one tick, and the next cycle starts. All
//! inside the body, so its books don't move. An eat cut short swallows
//! what's in the mouth at once. Digestion ([`digest`]) then moves the
//! stomach's food energy to the store at [`DIGEST_Q`] a tick, and its dry
//! matter goes with it, as fat or breathed out (`breath`). What can't be digested
//! (`food`) leaves as dung, with the mineral (`graze`). Eating stops at
//! [`STOMACH_MAX`].
//!
//! Timing (prior-art §10): reach 0.7 s (Flash & Hogan 1985), a bite of 8 g
//! (adult default), 8–40 chews a bite at 1.2 a second (about 1–1.5 Hz):
//! an 8 g bite of a default food is 18 chews, 15 s; soft leaves and grass
//! fewer, wood and kindling more. About 30 g a minute.

use crate::body::*;
use crate::units::*;
use fv_core::cell::{CHAR, MINERAL, VOLATILE};
use fv_core::sim::Sim;
use fv_core::substance::{ice_chemical, Substance, CHAR_CHEMICAL, GRASS, KINDLING, LEAVES, WOOD};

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
/// Chewing rate, chews per 10 s (1.2 Hz; prior-art §10: 1–1.5 Hz).
pub const CHEWS_PER_S10: u32 = 12;
/// Chews a bite takes: at least, at most (prior-art §10).
pub const CHEWS_MIN: u32 = 8;
pub const CHEWS_MAX: u32 = 40;
/// The most the stomach holds, µg (2 kg): eating stops there.
pub const STOMACH_MAX: i64 = 2_000_000_000;
/// Digestion, q per tick: 200 W × 50 ms = 10 J. Intestinal absorption of
/// carbohydrate tops out near 1 g/min of glucose (~270 W); 200 W is a
/// round figure under it (ESTIMATE).
pub const DIGEST_Q: i128 = 10 * 1_000_000 * Q_PER_UJ;
/// Shoulder height range above the soles, µm: standing to stooping.
pub const SHOULDER_HIGH: i64 = 1_400_000;
pub const SHOULDER_LOW: i64 = 600_000;
/// Where a hand holds a piece, above the soles, µm.
pub const HAND_Z: i64 = 800_000;
/// Fitts's law for the reach (module docs): ms, and ms per bit.
pub const FITTS_A_MS: i64 = 250;
pub const FITTS_B_MS: i64 = 150;
/// The extra a stoop to the ground adds, ms (out, and again back up),
/// scaled by how far below [`STOOP_FROM`] above the soles the target is.
pub const STOOP_MS: i64 = 250;
pub const STOOP_FROM: i64 = 700_000;
/// The hand's return, ms, before any stoop.
pub const BACK_MS: i64 = 500;
/// The reach's bounds, ticks (0.5–0.9 s).
pub const REACH_MIN: u32 = 10;
pub const REACH_MAX: u32 = 18;
/// Ticks the hand closes on the matter at the cell (0.2 s).
pub const GRASP: u32 = 4;
/// Ticks the body takes to turn to the cell (drawn only: the sim's facing
/// changes at the start).
pub const TURN: u32 = 6;

/// A take in progress (module docs, "Take").
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Taking {
    /// The cell reached for, and the hand reaching.
    pub cell: [i64; 3],
    pub hand: usize,
    /// Ticks since the take began: contact at `reach`, home at [`Taking::total`].
    pub tick: u32,
    /// Ticks out to the cell, and back.
    pub reach: u32,
    pub back: u32,
    /// The facing before the body turned to the cell (for drawing the turn).
    pub from: [i64; 2],
    /// µg taken at contact (0 before it, or if there was nothing to take).
    pub took: i64,
}

impl Taking {
    /// Ticks the whole take lasts: out, grasp, back.
    pub fn total(&self) -> u32 { self.reach + GRASP + self.back }
    /// How far the hand is out toward the cell, 0..=1000: a minimum-jerk
    /// curve out, held through the grasp, the same back.
    pub fn out(&self) -> u16 {
        let t = self.tick;
        let v = if t <= self.reach { min_jerk_permille(t, self.reach) }
            else if t <= self.reach + GRASP { 1000 }
            else { 1000 - min_jerk_permille(t - self.reach - GRASP, self.back) };
        v.clamp(0, 1000) as u16
    }
}

/// 10τ³ − 15τ⁴ + 6τ⁵ (Flash & Hogan 1985) at τ = t/n, in ‰.
pub fn min_jerk_permille(t: u32, n: u32) -> i64 {
    let tau = (t.min(n.max(1)) as i64) * 1000 / n.max(1) as i64;
    (10 * tau.pow(3) * 1_000_000 - 15 * tau.pow(4) * 1000 + 6 * tau.pow(5)) / 1_000_000_000_000
}

/// log₂(x/y) ‰ for x ≥ y > 0, by repeated squaring (integer, exact to the ‰).
pub fn log2_permille(x: i64, y: i64) -> i64 {
    if y <= 0 || x <= y { return 0 }
    let mut n = 0i64;
    let (x, mut y) = (x as i128, y as i128);
    while x >= 2 * y { y *= 2; n += 1 }
    // x/y in [1, 2), as a 2^30 fixed point; ten fractional bits.
    let one: i128 = 1 << 30;
    let mut f = x * one / y;
    let mut frac = 0i64;
    for k in (0..10).rev() {
        f = f * f / one;
        if f >= 2 * one { f /= 2; frac |= 1 << k }
    }
    n * 1000 + frac * 1000 / 1024
}

/// Where the hand hangs before a reach, µm: under the shoulders, at
/// [`HAND_Z`] above the soles.
fn hand_home(b: &Body) -> [i64; 3] { [b.pos[0], b.pos[1], b.pos[2] + b.build.scaled(HAND_Z)] }

/// The point of cell `c` nearest the hanging hand, µm: where the hand
/// meets it (its near face).
pub fn near_point(b: &Body, c: [i64; 3]) -> [i64; 3] {
    let h = hand_home(b);
    [0, 1, 2].map(|k| h[k].clamp(c[k] * CELL, c[k] * CELL + CELL))
}

/// The reach out and back, ticks (module docs: Fitts, plus a stoop).
pub fn reach_ticks(b: &Body, c: [i64; 3]) -> (u32, u32) {
    let (h, p) = (hand_home(b), near_point(b, c));
    let d = [0, 1, 2].map(|k| (p[k] - h[k]) as i128);
    let dist = isqrt(d[0] * d[0] + d[1] * d[1] + d[2] * d[2]) as i64;
    let fitts = FITTS_A_MS + FITTS_B_MS * log2_permille(dist + CELL, CELL) / 1000;
    let from = b.build.scaled(STOOP_FROM);
    let low = (from - (p[2] - b.pos[2])).clamp(0, from);
    let stoop = STOOP_MS * low / from;
    let out = ((fitts + stoop + 25) / 50) as u32;
    (out.clamp(REACH_MIN, REACH_MAX), ((BACK_MS + stoop + 25) / 50) as u32)
}

/// An eat in progress.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Eating {
    /// The hand holding the food.
    pub hand: usize,
    /// Tick within the current bite cycle, 0..CYCLE.
    pub tick: u32,
    /// Bites taken so far.
    pub bites: u32,
    /// What has been bitten so far: µg, and food energy µJ.
    pub mass: i64,
    pub energy: i64,
    /// The bite in the mouth being chewed: µg and its food energy, q.
    pub mouth_mass: i64,
    pub mouth: i128,
    /// Of `mouth_mass`, the dry matter that can be digested, µg: the rest is
    /// its water, its mineral and what can't be digested.
    pub mouth_dry: i64,
    /// Ticks the current bite is chewed for, from the bite (0 before it).
    pub chew: u32,
}

impl Eating {
    pub fn new(hand: usize) -> Eating { Eating { hand, tick: 0, bites: 0, mass: 0, energy: 0, mouth_mass: 0, mouth: 0, mouth_dry: 0, chew: 0 } }
    /// Ticks this bite cycle lasts: reach, then chewing to the swallow.
    pub fn cycle(&self) -> u32 { BITE_AT + self.chew.max(2 * REACH + AT_MOUTH - BITE_AT) }
}

/// Chews per gram ×10 for a food (DESIGN, prior-art §10: 2–4 a gram for
/// bread-like food): leaves and grass soft, wood and kindling tough.
pub fn chews_per_g10(substance: u8) -> u32 {
    match substance { LEAVES | GRASS => 15, WOOD | KINDLING => 35, _ => 22 }
}

/// Ticks to chew a bite of `mass` µg of `substance`: its chews (from the
/// mass and toughness, 8 to 40) at [`CHEWS_PER_S10`].
pub fn chew_ticks(substance: u8, mass: i64) -> u32 {
    // To the nearest chew (a bite's share of each part rounds down a µg or two).
    let chews = ((mass.max(0) as i128 * chews_per_g10(substance) as i128 + 5_000_000) / 10_000_000).clamp(CHEWS_MIN as i128, CHEWS_MAX as i128) as u32;
    // ticks = chews ÷ (rate/10 per s) × 20 ticks per s.
    chews * 200 / CHEWS_PER_S10
}

/// Whether the jaw is working (a bite in the mouth), and where it is in a
/// chew, 0..=1000 (render side: open 0 → closed 1000 → open).
pub fn chewing(e: &Eating) -> bool { e.mouth_mass > 0 }
pub fn jaw(e: &Eating) -> u16 {
    if !chewing(e) || e.tick <= BITE_AT { return 0 }
    let period = (200 / CHEWS_PER_S10).max(2);
    let k = (e.tick - BITE_AT) % period;
    let half = period / 2;
    (if k <= half { k * 1000 / half } else { (period - k) * 1000 / (period - half) }).min(1000) as u16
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
pub(crate) fn chemical(s: &Substance, solid: [i64; 3]) -> i64 { solid[VOLATILE] * s.volatile_chemical.0 + solid[CHAR] * CHAR_CHEMICAL.0 }

/// The distance², µm², from the nearest shoulder point (a vertical segment
/// over the soles, standing to stooping) to the nearest point of cell `c`.
pub fn reach2(b: &Body, c: [i64; 3]) -> i128 {
    let lo = [c[0] * CELL, c[1] * CELL, c[2] * CELL];
    let hi = [lo[0] + CELL, lo[1] + CELL, lo[2] + CELL];
    let gap = |p: i64, l: i64, h: i64| if p < l { l - p } else if p > h { p - h } else { 0 };
    let dx = gap(b.pos[0], lo[0], hi[0]) as i128;
    let dy = gap(b.pos[1], lo[1], hi[1]) as i128;
    let (z0, z1) = (b.pos[2] + b.build.scaled(SHOULDER_LOW), b.pos[2] + b.build.scaled(SHOULDER_HIGH));
    let dz = (if z1 < lo[2] { lo[2] - z1 } else if z0 > hi[2] { z0 - hi[2] } else { 0 }) as i128;
    dx * dx + dy * dy + dz * dz
}

/// What a hand would take from cell `c` now, and the lift's cost (q), or
/// `None` if there's nothing it can take there.
/// `water` counts the ice taken (`ice`, out of it): a hand holds no ice,
/// so it goes as water with its heat and its freezing offset (in `chem`),
/// the same energy as the water it melts to, and the books stay exact.
struct Piece { parts: [i64; 3], water: i64, ice: i64, skin: i64, core: i64, nuclear: i64, chem: i64, mass: i64, lift: i128 }

fn piece(b: &Body, c: [i64; 3], sim: &Sim) -> Option<Piece> {
    let w = &sim.world;
    if c.iter().any(|&v| v < 0) || c[0] >= w.nx as i64 || c[1] >= w.ny as i64 || c[2] >= w.nz as i64 { return None }
    let (x, y, z) = (c[0] as usize, c[1] as usize, c[2] as usize);
    let cell = w.get(x, y, z);
    let solid = cell.solid_mass().0;
    if solid <= 0 { return None }
    let all = solid + cell.water.0 + cell.ice.0;
    // Share num/den of everything: all of it, or a hand's load.
    let (num, den) = (all.min(HAND_LOAD) as i128, all as i128);
    let share = |v: i64| (v as i128 * num / den) as i64;
    let parts = cell.solid.map(|m| share(m.0));
    let (ice, water) = (share(cell.ice.0), share(cell.water.0) + share(cell.ice.0));
    let chem = chemical(&w.subs[cell.substance as usize], parts) + (ice_chemical(cell.ice) - ice_chemical(cell.ice - fv_core::units::Mass(ice))).0;
    let mass = parts.iter().sum::<i64>() + water;
    if mass <= 0 { return None }
    // Lifting it to the hand: muscle work at 25 % efficiency, to heat.
    let lift = potential(mass, b.pos[2] + b.build.scaled(HAND_Z) - (c[2] * CELL + CELL / 2));
    Some(Piece { parts, water, ice, skin: share(cell.skin.0), core: share(cell.solid_energy.0), nuclear: share(cell.nuclear.0), chem, mass, lift })
}

/// Start taking matter from cell `c` into `hand` (module docs): `Refused`
/// at once, or `None` and the body reaches (`Mode::Take`); the outcome
/// comes from [`take_step`].
pub fn take(b: &mut Body, c: [i64; 3], hand: usize, sim: &mut Sim) -> Option<Outcome> {
    if b.mode != Mode::Stand || b.vel != [0; 3] || hand > 1 || b.hands[hand].is_some() { return Some(Outcome::Refused) }
    if reach2(b, c) > b.build.arm as i128 * b.build.arm as i128 { return Some(Outcome::Refused) }
    let Some(p) = piece(b, c, sim) else { return Some(Outcome::Refused) };
    // The store must pay for the lift, or the hand can't lift it.
    if p.lift > 0 && b.store < 4 * p.lift { return Some(Outcome::Refused) }
    let (reach, back) = reach_ticks(b, c);
    let from = b.facing;
    // Turn to the cell (unless it's under the body), feet replanted.
    let to = crate::walk::toward([b.pos[0], b.pos[1]], [c[0] * CELL + CELL / 2, c[1] * CELL + CELL / 2], 1000);
    if to.1 > CELL / 2 && to.0 != [0, 0] { b.facing = to.0; crate::walk::stand_feet(b, &sim.world) }
    b.mode = Mode::Take(Taking { cell: c, hand, tick: 0, reach, back, from, took: 0 });
    None
}

/// One tick of a take: at contact the matter moves into the hand; at the
/// return, `Took` (or `Refused`, nothing taken) and the body stands.
pub fn take_step(b: &mut Body, mut t: Taking, sim: &mut Sim) -> Option<Outcome> {
    t.tick += 1;
    if t.tick == t.reach { t.took = grasp(b, t.cell, t.hand, sim) }
    if t.tick >= t.total() {
        b.mode = Mode::Stand;
        return Some(if t.took > 0 { Outcome::Took { mass: t.took } } else { Outcome::Refused });
    }
    b.mode = Mode::Take(t);
    None
}

/// The hand closes on the matter: it moves from the cell into the hand,
/// exact (module docs). Returns the µg taken (0: nothing there now, the
/// hand full, or the store can't pay for the lift).
fn grasp(b: &mut Body, c: [i64; 3], hand: usize, sim: &mut Sim) -> i64 {
    if b.hands[hand].is_some() { return 0 }
    let Some(p) = piece(b, c, sim) else { return 0 };
    if p.lift > 0 && b.store < 4 * p.lift { return 0 }
    let mut cm = *sim.world.get(c[0] as usize, c[1] as usize, c[2] as usize);
    let substance = cm.substance;
    for k in 0..3 { cm.solid[k].0 -= p.parts[k] }
    cm.water.0 -= p.water - p.ice;
    cm.ice.0 -= p.ice;
    cm.skin.0 -= p.skin;
    cm.solid_energy.0 -= p.core;
    cm.nuclear.0 -= p.nuclear;
    crate::write_cell(sim, c, cm);
    let uj = p.skin + p.core + p.nuclear + p.chem;
    sim.books.commands -= uj as i128;
    sim.books.commands_mass -= p.mass as i128;
    b.hands[hand] = Some(Held { substance, solid: p.parts, water: p.water, energy: q_of_uj(uj) });
    b.taken += q_of_uj(uj);
    b.taken_mass += p.mass;
    if p.lift > 0 { b.burn(4 * p.lift) }
    p.mass
}

/// End a take early (a new act, or a fall): `Took` if the hand already
/// holds the matter. The body's mode is the caller's to set.
pub fn stop_take(b: &Body) -> Option<Outcome> {
    match &b.mode { Mode::Take(t) if t.took > 0 => Some(Outcome::Took { mass: t.took }), _ => None }
}

/// Start eating what `hand` holds. Refused if not standing, the hand is
/// empty, or what it holds isn't food.
pub fn start(b: &mut Body, hand: usize, subs: &[Substance], month: u8) -> Option<Outcome> {
    if b.mode != Mode::Stand || hand > 1 { return Some(Outcome::Refused) }
    let Some(h) = b.hands[hand] else { return Some(Outcome::Refused) };
    if crate::food::worth(&b.build, &subs[h.substance as usize], month).is_none() || b.stomach_mass >= STOMACH_MAX { return Some(Outcome::Refused) }
    b.mode = Mode::Eat(Eating::new(hand));
    None
}

/// One tick of eating. `Ate` once the hand is empty (or the stomach full)
/// and the last bite is swallowed.
pub fn step(b: &mut Body, mut e: Eating, subs: &[Substance], month: u8) -> Option<Outcome> {
    if b.hands[e.hand].is_none() && e.bites == 0 { b.mode = Mode::Stand; return Some(Outcome::Refused) }
    e.tick += 1;
    if e.tick == BITE_AT {
        if b.stomach_mass < STOMACH_MAX { bite(b, &mut e, subs, month) }
        if e.mouth_mass == 0 {
            // Nothing bitten (the stomach is full): done.
            b.mode = Mode::Stand;
            return Some(Outcome::Ate { mass: e.mass, energy: e.energy });
        }
    }
    if e.tick >= e.cycle() {
        swallow(b, &mut e);
        e.tick = 0;
        e.chew = 0;
        if b.hands[e.hand].is_none() || b.stomach_mass >= STOMACH_MAX {
            b.mode = Mode::Stand;
            return Some(Outcome::Ate { mass: e.mass, energy: e.energy });
        }
    }
    b.mode = Mode::Eat(e);
    None
}

/// Mouth → stomach (mass and food energy), exact, inside the body.
pub fn swallow(b: &mut Body, e: &mut Eating) {
    b.stomach_mass += e.mouth_mass;
    b.stomach += e.mouth;
    e.mouth_mass = 0;
    e.mouth_dry = 0;
    e.mouth = 0;
}

/// End an eat early (a new act, or a fall): what's in the mouth is
/// swallowed, and the totals so far are reported. The body's mode is the
/// caller's to set.
pub fn stop(b: &mut Body) -> Option<Outcome> {
    let Mode::Eat(mut e) = b.mode.clone() else { return None };
    // Swallow with the mode still Eat, so the books see one move inside.
    b.stomach_mass += e.mouth_mass;
    b.stomach += e.mouth;
    e.mouth_mass = 0;
    e.mouth_dry = 0;
    e.mouth = 0;
    b.mode = Mode::Eat(e.clone());
    Some(Outcome::Ate { mass: e.mass, energy: e.energy })
}

/// One bite: hand → mouth (mass, food energy, and its warmth brought to
/// 37 °C with the body's heat). Exact, inside the body.
fn bite(b: &mut Body, e: &mut Eating, subs: &[Substance], month: u8) {
    let Some(mut h) = b.hands[e.hand] else { return };
    let s = &subs[h.substance as usize];
    // (`start` has refused what isn't food.)
    let Some(worth) = crate::food::worth(&b.build, s, month) else { return };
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
    e.mouth_mass += mass;
    // What it can't digest is counted in the gut from now, as its water is.
    let (food, waste, given_off) = crate::food::share_out(s, parts, worth);
    e.mouth_dry += parts[VOLATILE] + parts[CHAR] - waste[0] - waste[1];
    e.mouth += q_of_uj(food);
    crate::food::keep(b, waste, given_off);
    // The bite goes to 37 °C: its own warmth, and what that lacks from the
    // body's heat (a cold meal chills; what's over warms it).
    let warm = q_of_uj(crate::die::warmth_uj(parts, water, s.specific_heat));
    b.gut_heat += warm;
    b.gut_water += water;
    b.gut_ash += parts[MINERAL];
    b.heat += heat - warm;
    // What the body's spare heat can't cover is burnt from its store; with
    // none, the bite stays cooler.
    if b.heat < 0 { b.burn((-b.heat).min(b.store.max(0))) }
    if b.heat < 0 { b.gut_heat += b.heat; b.heat = 0 }
    b.hands[e.hand] = if h.mass() == 0 { debug_assert_eq!(h.energy, 0); None } else { Some(h) };
    e.bites += 1;
    e.mass += mass;
    e.energy += food;
    e.chew = chew_ticks(h.substance, mass);
}

/// Digestion: the stomach's food energy into the store, [`DIGEST_Q`] a
/// tick, and its dry matter with it ([`crate::breath::digest`]). Poor food goes through
/// the gut no faster than rich, so of the 200 W it gives the share that isn't residue:
/// 30 W for grass in a person, and eating more of it doesn't help \[U\].
pub fn digest(b: &mut Body) {
    let residue = q_of_uj(crate::graze::chemical(b.waste));
    let d = if residue == 0 || b.stomach <= 0 { DIGEST_Q } else { (DIGEST_Q * (b.stomach / Q_PER_UJ) / ((b.stomach + residue) / Q_PER_UJ).max(1)).max(Q_PER_UJ) };
    crate::breath::digest(b, d)
}

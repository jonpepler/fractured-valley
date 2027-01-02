//! Urine (WO24), for one whose [`Body::dries`] is on: the water the kidneys
//! take, kept in the bladder ([`Body::bladder`]) and let out on the ground.
//!
//! ## How much
//!
//! A mammal of W grams makes 0.0064·W^0.82 mL an hour (Mordenti 1986, J. Pharm.
//! Sci. 75:1028-1040, table 1, read in full, which has it from Adolph 1949): 1.4 L a day
//! for a person of 70 kg, 0.6 L for a roe. Here W^(5/6), equal at 70 kg and
//! within 4 % down to a hare.
//!
//! One short of water makes less, down to [`LEAST`] of it once it lacks
//! [`SAVES_AT`] of its mass: the 0.5 L a day a person needs to be rid of 600
//! mOsm of salts and urea at the most the kidneys can concentrate, 1200 mOsm
//! a litre (a physiology textbook's worked example). It can't go lower, so
//! thirst goes on growing.
//!
//! With it goes urea, which clears the body's nitrogen: 7.4e-5·W^0.735 g of that
//! an hour (the same table), 6.5 g a day for that person, in 14 g of urea,
//! about 10 g a litre (9.3 is often given); here W^¾, within 5 % down to a
//! hare. It goes on however little water there is, so a thirsty one's is
//! stronger.
//!
//! **What it is made of:** what is left of digested food once its energy is in
//! the store, which else is breathed out (`breath`). One who hasn't eaten for
//! [`OWES`] makes it of its lean tissue: that much dry matter, whose energy the
//! muscles then have, and the water it held goes to the bladder.
//!
//! ## When
//!
//! A mind's choice: it feels the need ([`Body::urge`], ‰ of a full bladder,
//! [`BLADDER`]), and says when and where ([`crate::Act::Relieve`]). By itself
//! the body lets go only at [`HOLDS`] of that, a reflex.
//!
//! **To be replaced:** no mind feels it yet, so for now one that is awake, still
//! and on the ground empties a full bladder too ([`kidneys`]). That line goes
//! when the need is in the minds' shared machinery (the lead, 24 Dec 2026).
//!
//! All at once \[approx\] (it takes most mammals about 21 s), into the soil under
//! it as blood goes (`bleed`), at 37 °C.
//!
//! ## For rot
//!
//! The urea is matter in the soil cell, counted there as mineral (soil has no
//! better place for it, and rot counts ammonium in that).
//! [`crate::Bodies::wetted`] says how much there is. The caller takes those after
//! each step and tells fv-rot, which breaks it down over some hours to ammonium and carbon
//! dioxide (`fv_rot::Rot::add_urea`): the sandbox does. A caller that has no rot
//! empties the list itself.
//!
//! Gaps: no salts; urea's own energy (10.5 kJ/g burnt) isn't lost, and lean
//! tissue lost to hunger doesn't grow back; one who has drunk more than it needed
//! keeps the rest in its stomach; nothing is drawn; an infant holds on as an
//! adult does; birds make none (theirs is a paste, with their droppings). Known
//! gap: where there is no soil in reach it is held without limit, until liquid
//! can lie on a surface.

use crate::body::*;
use crate::units::*;
use fv_core::sim::Sim;

/// 0.0064·W^0.82 mL an hour as a µg a second for each W/W^(1/6), W in g,
/// ×1000.
const RATE: i128 = 1_532;
/// The least, ‰ of the usual: 0.5 L of 1.44.
pub const LEAST: i64 = 347;
/// Short of this much of its mass in water, ‰, the kidneys save all they can
/// \[U\].
pub const SAVES_AT: i64 = 20;
/// A full bladder, µg a g of body: 4.6 mL a kg (Yang, Pham, Choo & Hu 2014,
/// PNAS 111:11932-11937, table 1, 4.6·M^0.97 mL, nine kinds; read in full).
pub const BLADDER: i64 = 4_600;

/// What a bladder holds at the very most, ‰ of a full one \[U\].
pub const HOLDS: i64 = 2_000;
/// 7.4e-5·W^0.735 g of nitrogen an hour as ng a second for each W^¾, W in g,
/// ×1000.
const NITROGEN: i128 = 17_390;

/// Urea to its nitrogen, by mass, ‰ (60.06 / 28.01). fv-rot has its own
/// `UREA_OF_N`: change both together.
const UREA_OF_N: i64 = 2_144;
/// How long a body waits for food to make its urea of, s, before it takes its
/// own tissue: a day \[U\].
pub const OWES: i64 = 86_400;

/// Urine in one soil cell, µg: for fv-rot (module docs).
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub struct Wetted { pub at: [i64; 3], pub water: i64, pub urea: i64 }

/// The nitrogen its kidneys clear in one [`crate::HEAT_EVERY`] ticks, ng.
pub fn nitrogen(b: &Body) -> i64 {
    if matches!(b.build.plan, Plan::Bird(_)) { return 0 }
    let g = (b.build.mass / 1_000_000) as i128;
    let three_quarters = isqrt(isqrt(g * g * g * 1_000_000_000_000));
    (three_quarters * NITROGEN * crate::HEAT_EVERY as i128 / 20 / 1_000_000) as i64
}

/// What its kidneys take in one [`crate::HEAT_EVERY`] ticks, µg.
pub fn made(b: &Body) -> i64 {
    if matches!(b.build.plan, Plan::Bird(_)) { return 0 }
    let g = (b.build.mass / 1_000_000) as i128;
    let sixth = crate::water::icbrt(isqrt(g * 1_000_000_000_000_000_000)).max(1);
    let usual = g * RATE * crate::HEAT_EVERY as i128 / 20 / sixth;
    let lack = b.build.mass as i128 * SAVES_AT as i128 / 1000;
    let short = (b.thirst as i128).clamp(0, lack);
    (usual * 1000 - usual * (1000 - LEAST as i128) * short / lack.max(1)) as i64 / 1000
}

/// One [`crate::HEAT_EVERY`]'s urine into the bladder, and out of it when it
/// can hold no more.
pub(crate) fn kidneys(b: &mut Body, sim: &mut Sim, wetted: &mut Vec<Wetted>, soaked: &mut i128, pours: &mut u64) {
    let m = made(b).min(crate::die::water_left(&b.build, b.lean, b.fat(), b.thirst, b.thirst)).max(0);
    // (Its warmth goes with it, to the last bit: `Body::warm_q`.)
    b.thirst += m;
    b.frame -= m;
    b.bladder += m;
    let each = nitrogen(b) * UREA_OF_N / 1000;
    b.urea_owed += each;
    let over = (b.urea_owed - each * OWES * 20 / crate::HEAT_EVERY as i64) / 1000;
    if over > 0 { from_tissue(b, over) }
    let urge = b.urge();
    // To be replaced: a mind's choice (module docs).
    let no_mind_yet = urge >= 1000 && can(b) && !b.asleep;
    if urge >= HOLDS || no_mind_yet { empty(b, sim, wetted, soaked, pours) }
}

/// `ug` µg of urea made of its lean tissue: as much dry matter, and the water it
/// held, to the bladder; its energy to the store.
fn from_tissue(b: &mut Body, ug: i64) {
    use crate::die::{water_left, FLESH_MOISTURE};
    let wet = ug * (1000 + FLESH_MOISTURE) / 1000;
    if wet > b.lean / 2 || water_left(&b.build, b.lean - wet, b.fat(), b.thirst, b.thirst) < 0 { return }
    let was = b.warm_q();
    b.lean -= wet;
    b.frame -= wet;
    b.bladder += wet - ug;
    b.urea += ug;
    b.urea_owed -= ug * 1000;
    b.store += was - b.warm_q();
}

/// The urea it can make of `rest` µg of digested food's leavings (`breath`), µg,
/// taken off what it owes.
pub(crate) fn from_food(b: &mut Body, rest: i64) -> i64 {
    let m = rest.min(b.urea_owed / 1000);
    b.urea_owed -= m * 1000;
    b.urea += m;
    m
}

/// Whether it can choose to now: still, on the ground.
fn can(b: &Body) -> bool { matches!(b.mode, Mode::Stand | Mode::Posture(_) | Mode::Rest(_)) && b.vel == [0; 3] }

/// [`crate::Act::Relieve`]: what is in its bladder, out at once. It goes on with
/// what it was doing.
pub(crate) fn relieve(b: &mut Body, sim: &mut Sim, wetted: &mut Vec<Wetted>, soaked: &mut i128, pours: &mut u64) -> Outcome {
    if !can(b) { return Outcome::Refused }
    crate::fresh_cells(sim);
    let had = b.bladder;
    empty(b, sim, wetted, soaked, pours);
    if b.bladder == had { Outcome::Refused } else { Outcome::Relieved { mass: had - b.bladder } }
}

/// The bladder into the soil under it, as much as fits.
fn empty(b: &mut Body, sim: &mut Sim, wetted: &mut Vec<Wetted>, soaked: &mut i128, pours: &mut u64) {
    let (from, had) = (b.pos, b.bladder);
    for at in crate::bleed::runs(sim, from, b.id) {
        if b.bladder == 0 { break }
        let c = sim.world.get(at[0] as usize, at[1] as usize, at[2] as usize);
        let room = (c.water_capacity(&sim.world.subs).0 as i128 * crate::bleed::SOAK_TO as i128 / 1000) as i64 - c.water.0 - c.ice.0;
        let m = b.bladder.min(room);
        if m <= 0 { continue }
        let u = (b.urea as i128 * m as i128 / b.bladder as i128) as i64;
        let Some(beyond) = crate::bleed::put(b, sim, at, [0, 0, u], m, from[2], &|b, s| { b.bladder -= s * m; b.urea -= s * u }) else { continue };
        *soaked += beyond;
        wetted.push(Wetted { at, water: m, urea: u });
    }
    *pours += (b.bladder < had) as u64;
}

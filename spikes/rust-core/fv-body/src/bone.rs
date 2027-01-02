//! Broken bones: the load of a landing (`land`) against that body's own strength.
//!
//! - **Strength is drawn once, at birth** ([`draw`], [`Body::bone`]): how strong its bones are for one of its
//!   sex, age and size. Nothing is thrown at impact: the same fall by the same body on the same ground always
//!   ends the same way, and when two people fall alike one may break a leg and the other not.
//! - **Load.** Coming down on its feet, each bone carries what it takes to stop what is above it ([`BONES`]).
//! - **A bone breaks** when its load is more than its strength ([`broken`]); `fv-wounds` holds it, bleeds it and heals it.
//! - **One who can't bear weight** (a broken leg or pelvis, `Wounds::bears_weight`) can't stand, walk, leap or start to climb:
//!   it lies where it is, and can get up when the bone bears again ([`crate::Bodies::act`]). It can be carried.
//! - **Into a wall** ([`into_wall`]) a person puts out their arms, and what those don't take is the chest's.
//!
//! Known gaps (29 Dec 2026): `fv-wounds` has no spine and no heel: the spine, the bone most often
//! broken in falls, doesn't break, and a broken heel or ankle is a broken shin. One who comes down harder than their
//! legs hold doesn't go on to hit seat, hands or head. Both legs are as strong as each other and break as one. A break never
//! opens the skin: no threshold is known. Children's bones bend more than they break: not here. All one body's
//! bones are strong or weak together. An arm that is broken still climbs and carries. Someone with a broken leg can't
//! crawl, or eat or drink where they lie. Animals and birds stop at a wall unhurt. Falling sideways into a
//! wall breaks nothing.

use crate::body::*;
use crate::ground;
use crate::land::{self, Landing};
use crate::units::*;
use fv_core::world::World;
use fv_wounds::{Bone, Cause};

/// How much people of an age differ in strength, ‰ of the median (one standard deviation): one in twenty breaks at
/// 8.1 kN at 25 where one in two does at 10.4 (Yoganandan et al. 2014, as below). Their paper of 2015
/// has twice the spread; by that one in sixty young men would break a leg off a table.
pub const SPREAD: i64 = 134;

/// The force along the lower leg that breaks half of all men's heels, ankles or shins, N, at each age: 10.4, 8.3 and 6.6
/// kN at 25, 45 and 65 (Yoganandan et al. 2014, Traffic Inj Prev, doi 10.1080/15389588.2014.935357, abstract:
/// donors of 58 ± 15 years and 74.9 ± 13.8 kg). Straight between, the same before 25, on
/// down at the last rate to 85 \[U\]. The abstract doesn't give the donors' sex: taken as men's \[U\].
const AGES: [[i64; 2]; 4] = [[25, 10_400], [45, 8_300], [65, 6_600], [85, 4_900]];
/// The donors' weight, µg.
const DONOR: i64 = 74_900_000_000;
/// A woman's bones for a man's of her weight, ‰: the load that breaks a shin, worked out from scans, is 9.88 kN at
/// 60.9 kg and 14.58 at 73.0 at its best (PMC9719438, tables 1 and 2); with weight as [`by_mass`] has it that leaves this. It comes in evenly from 10 to 18 \\[U\\]: before
/// that girls' bones are taken as strong as boys' of their weight.
pub const WOMAN: i64 = 772;

/// Each bone that bears a landing on the feet: how much of what is on the foot it carries, ‰, and how strong it is
/// for the lower leg, ‰.
///
/// Loads: all of it on the shin, what is above the knee on the thigh, and above the hip on the pelvis (a foot and shin
/// 6.1 % of the body each, a thigh 10 %: Winter, as `rest` has them). Strengths: a thigh pushed along its length breaks at 7.59 ± 1.58 kN,
/// the hip's socket at 5.70 ± 1.38 (Rupp et al. 2002, SAE 2002-22-0011, abstract), in donors taken to
/// be 68, where a shin breaks at 6.35 \[U: that they age as the shin does\].
pub const BONES: [(Bone, i64, i64); 3] = [(Bone::Tibia, 1_000, 1_000), (Bone::Femur, 878, 1_196), (Bone::Pelvis, 678, 898)];
/// The chest, for the lower leg, ‰: blows to the chests of the dead with something 15 cm across came to 2.2 to 6.23 kN, and
/// broke ribs at the fastest (8.9 m/s; SAE 740589, abstract). So 6.23 kN, against a shin's 7.0 at an age taken as 60 \[U\].
pub const RIBS: i64 = 890;

/// How strong the bones of body `id` of world `seed` are for one of its kind: thousandths of a
/// standard deviation over the middle one's, or under it ([`strength`]). The sum of twelve even throws, near enough a bell curve, and
/// never more than six.
pub fn draw(seed: u64, id: u64) -> i32 {
    (0..12).map(|k| (fv_core::rng::hash(seed ^ 0x626f_6e65, id, k, 0) % 1_001) as i32).sum::<i32>() - 6_000
}

/// (m / [`DONOR`])^(23/32), ×2²⁰: bones' cross-section goes with mass^0.716 from mice to elephants, and what a mm²
/// of them bears doesn't change with size (Biewener 1982, J Exp Biol 98:289). By square roots of square roots, in
/// whole numbers. For children too: at ten a boy's shin is 57 % of a man's across (PMC8185261), this gives 53.
fn by_mass(m: i64) -> i64 {
    const ONE: i128 = 1 << 40;
    let root = |x: i128| isqrt(x * ONE);
    let half = root(m.max(1) as i128 * ONE / DONOR as i128);
    let eighth = root(root(half));
    let sixteenth = root(eighth);
    let x = [eighth, sixteenth, root(sixteenth)].into_iter().fold(half, |a, b| a * b / ONE);
    (x >> 20) as i64
}

/// The force along the lower leg that breaks it, N, for the middle one of `build`'s kind.
fn middle(build: &Build) -> i64 {
    let age = match build.who { Who::Woman { age } | Who::Man { age } => age, Who::Reference => 30 };
    // (No figure for how animals' bones age.)
    let age = if build.plan == Plan::Biped { age as i64 } else { 25 }.clamp(AGES[0][0], AGES[3][0]);
    let k = AGES.windows(2).position(|w| age <= w[1][0]).unwrap_or(2);
    let ([a, x], [b, y]) = (AGES[k], AGES[k + 1]);
    let n = x + (y - x) * (age - a) / (b - a);
    let n = (n as i128 * by_mass(build.mass) as i128 >> 20) as i64;
    let grown = match build.who { Who::Woman { age } => (age as i64 - 10).clamp(0, 8), _ => 0 };
    n * (1_000 - (1_000 - WOMAN) * grown / 8) / 1_000
}

/// The load that breaks one of body `b`'s bones, µN, as strong as `of` ‰ of its lower leg.
pub fn strength(b: &Body, of: i64) -> i64 {
    let own = (1_000_000 + b.bone as i64 * SPREAD).max(100_000);
    (middle(&b.build) as i128 * own as i128 * of as i128 / 1_000) as i64
}

/// The bones that the landing `l` breaks in body `b`, those of them that are whole.
pub fn broken(b: &Body, l: &Landing) -> Vec<Bone> {
    let whole = |k: Bone| !b.wounds.list.iter().any(|w| w.bone == k && !w.usable());
    if l.wall { return if l.foot > strength(b, RIBS) && whole(Bone::Ribs) { vec![Bone::Ribs] } else { Vec::new() } }
    BONES.iter().filter(|(k, bears, of)| (l.foot as i128 * *bears as i128 / 1_000) as i64 > strength(b, *of) && whole(*k)).map(|k| k.0).collect()
}

/// A number of this body's own, 0 to 999, for what else differs between people (how much a break bleeds): the same every time.
pub fn coin(b: &Body, what: u64) -> u32 { (fv_core::rng::hash(b.bone as i64 as u64, b.id, what, 0x636f_696e) % 1_000) as u32 }

/// Breaks what `l` breaks. How many.
pub fn breaks(b: &mut Body, l: &Landing, since: u32, grams: u32) -> usize {
    let bones = broken(b, l);
    for &k in &bones {
        let coin = coin(b, k as u64);
        b.wounds.add_break(if l.wall { Cause::Blunt } else { Cause::Fall }, k, false, since, coin, grams);
    }
    bones.len()
}

/// How hard arms push back, both together, as `land::LEG`: at the deepest bend (the elbow at 68°, so [`FOLD`] of the
/// arm) 0.72 body weights on a hand, in people falling forward onto their hands at 3.2 m/s (PMC7054927: the right hand's
/// plate, as it seems).
pub const ARM: i128 = 3_270;
/// How far an arm folds, ‰ of its length: 1 − sin 34°.
pub const FOLD: i64 = 440;

/// Body `b`, a person going at `v` (µm/tick, x and y), is stopped at `at` by the wall in column `c`: arms out, and what those
/// don't take is the chest's, which gives as a folded body does. Kept as its landing. Something lower than their hips, or the
/// world's edge, stops them unhurt \[approx\].
pub fn into_wall(b: &mut Body, w: &World, v: [i64; 2], at: [i64; 2], c: [i64; 2]) {
    if b.build.plan != Plan::Biped || !ground::inside_xy(w, c[0], c[1]) { return }
    let from = [at[0].div_euclid(CELL), at[1].div_euclid(CELL)];
    let axis = if c[0] != from[0] { 0 } else { 1 };
    let z = b.feet_cell()[2];
    let Some(row) = (cells_floor(b.build.leg)..b.build.rows()).find(|r| ground::firm(w, [c[0], c[1], z + r])) else { return };
    let cell = [c[0], c[1], z + row];
    let mut on = [0; 3];
    on[axis] = (c[axis] - from[axis]).signum();
    let m = b.mass().max(1);
    let weight = (4 * m as i128 * G as i128 / 10_000_000_000).max(1);
    let gives = |k: i128, long: i64| long.max(1) as i128 * 1_000_000_000 / (k * weight);
    let speed = v[axis].abs();
    // (It is stopped level: its weight does no work.)
    let (layers, holds) = land::layers(w, cell, on, land::soles_mm2(&b.build));
    let s = land::sum_to(0, kinetic(m, [speed, 0, 0]) / land::Q_PER_PJ, gives(ARM, b.build.arm), b.build.arm as i128 * FOLD as i128, land::limp(b), land::Fold { gives: gives(land::FOLDED, b.build.leg), most: b.build.leg as i128 * land::SHUT as i128, hard: gives(land::LUMP, b.build.leg) }, &layers, holds);
    let force = (s.force * 1000).min(i64::MAX as i128) as i64;
    b.landed = Some(Landing { tick: w.tick, until: w.tick + 1, cell, wall: true, force, foot: force, speed, way: (s.way / 1000) as i64, ground: 0 });
}

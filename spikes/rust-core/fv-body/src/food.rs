//! What a body can digest: one table, who eats by what is eaten.
//!
//! At each bite a share of the food ([`worth`], ‰) is digestible. Its energy goes to
//! the stomach. The rest stays in the gut as residue ([`Body::waste`]) and leaves as dung
//! (`graze`). The residue is what is left by subtraction, so both books stay exact.
//! An empty place in the table is no food: the body refuses it, and [`worth`] says so
//! to whoever asks first.
//!
//! Residue holds [`PLANT_CHEMICAL`] a gram, as dung in soil does. Fat holds more; what
//! the residue of a bite of it can't hold is given off as heat in the gut, at the bite.
//!
//! ## Marks
//!
//! \[R\] seen second-hand, \[U\] a guess. The guesses are to be put right from sources,
//! never to make somebody survive.
//!
//! Gaps: every two-footed body is a person and every four-footed one a roe (a hare
//! digests 550 ‰ of grass; a fox is refused meat); food is as good raw as cooked; what
//! ferments in the gut should give methane and some of it does in a real roe, but here
//! all that is digested is breathed out as CO2, vapour and heat.
//!
//! Foods are known by their substance's name, as fv-rot's are added to a world's table
//! at no fixed number.

use crate::body::{Body, Build};
use crate::eat::chemical as burns;
use crate::graze::{chemical as holds, PLANT_CHEMICAL};
use crate::units::*;
use fv_core::cell::{CHAR, VOLATILE};
use fv_core::substance::Substance;

/// Grass and leaves to a roe, ‰, January to December: `wildlife`'s `ROE_DIGEST_PM` \[R\].
pub const LEAF_BY_MONTH: [i64; 12] = [500, 500, 600, 610, 610, 600, 600, 600, 540, 540, 540, 500];

/// What a table of months holds on day `day` of the year (0 to 364): each month's own number in
/// its middle, and straight from one middle to the next, so nothing is worth a fifth less from
/// one midnight to the next. Months are twelfths of a year, as `wildlife`'s are. (Near a peak or
/// a dip a month's mean is then a little off its number.)
pub fn by_day(day: u16, of: impl Fn(usize) -> i64) -> i64 {
    // In 24ths of a day: a year is 8,760, a month 730, and the middle of January is at 365.
    let at = day as i64 % 365 * 24 + 365;
    let (k, f) = ((at / 730) as usize, at % 730);
    (of((k + 11) % 12) * (730 - f) + of(k % 12) * f) / 730
}

/// The day bodies digest by until somebody who knows the date sets it: the middle of June.
pub const MID_JUNE: u16 = 167;

/// The day of the year, 0 to 364 ([`crate::Bodies::day`]): set by the caller before each step if
/// it knows the date. It is given, not kept: no part of the digest or of a save.
#[derive(Copy, Clone, Debug)]
pub struct Day(pub u16);
impl Default for Day { fn default() -> Day { Day(MID_JUNE) } }
impl PartialEq for Day { fn eq(&self, _: &Day) -> bool { true } }
impl Eq for Day {}
impl std::hash::Hash for Day { fn hash<H: std::hash::Hasher>(&self, _: &mut H) {} }

/// What of `food` a body of this build digests on day `day` of the year, ‰. `None`: not food to it.
pub fn worth(build: &Build, food: &Substance, day: u16) -> Option<i64> {
    if food.volatile_chemical.0 <= 0 || food.nuclear.0 != 0 { return None }
    let leaf = by_day(day, |m| LEAF_BY_MONTH[m]);
    //               a person, a roe
    let (person, roe) = match food.name {
        "grass" | "leaves" => (Some(150), Some(leaf)), // [U], [R]
        "food" => (Some(950), Some(800)),              // bread [U]
        "flesh" | "fat" => (Some(950), None),          // [U]
        // (No such cells yet.)
        "nut" => (Some(900), Some(900)),               // kernel [U]
        "berry" => (Some(700), Some(700)),             // pips and fibre pass [U]
        "shoot" => (Some(600), Some(leaf)),            // young nettle [U]
        "root" => (Some(500), Some(600)),              // starch, raw [U]
        // (Wood, kindling, moss, soil, and flesh gone to remains.)
        _ => (None, None),
    };
    if build.quad().is_some() { roe } else { person }
}

/// A bite of `parts` of `s` shared out at `worth` ‰: the energy it can digest, µJ; the
/// residue, µg (volatile, char); and the energy given off at once, µJ. The three hold
/// what the bite did.
pub(crate) fn share_out(s: &Substance, parts: [i64; 3], worth: i64) -> (i64, [i64; 2], i64) {
    let waste = [VOLATILE, CHAR].map(|k| parts[k] - parts[k] * worth / 1000);
    let all = burns(s, parts);
    debug_assert!(s.volatile_chemical.0 >= PLANT_CHEMICAL, "{} holds less than its residue would", s.name);
    let left = all - holds(waste);
    let food = ((all as i128 * worth as i128 / 1000) as i64).min(left);
    (food, waste, left - food)
}

/// Takes a bite's residue and the heat given off into the body.
pub(crate) fn keep(b: &mut Body, waste: [i64; 2], heat: i64) {
    for k in 0..2 { b.waste[k] += waste[k] }
    b.heat += q_of_uj(heat);
}

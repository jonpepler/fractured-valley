//! `germs22` (work order WO22, design: store `research/microbiology-2026-12-22/design.md` §6): the
//! loads illness reads (`vital::Loads`) from simple kinetics in the world, replacing `ill24`'s
//! stand-in for FOOD and WATER. Wounds and people still read the stand-in (v1, labelled).
//!
//! Illness here is an abstract game model with four labelled routes (water, food, wound, contact):
//! no real organisms and no organism-specific parameters. This part supplies only LOADS; exposure,
//! dose-response, the course and the fit stay `ill24`'s (WO21).
//!
//! - **Food, per larder**: once a day the moist (not dried) stock is diffed against yesterday's; a
//!   rise is fresh stock at age 0, mixed in by mass. The stock's age is kept on a log-count clock
//!   `L` (1/256 natural-log units) that runs at the square-root (Ratkowsky) rate
//!   μ(T) = μ0·((T − Tmin)/(Tref − Tmin))², Tmin −10 °C, at the larder's patch day-mean temperature,
//!   capped at `L_MAX`. Dried stock (`Ext3::dried`: low water activity) holds a fixed low load.
//!   A carcass's clock runs from its `since` the same way. Plants: the stand-in's value.
//! - **Water, per water place**: a count (milli-per-mille of the reference dose) fed each day by a
//!   background (wild animals, run-off) and by drinks there (`Ill::drinks_now`, which `ill24`
//!   keeps), lost by first-order die-off per day, fastest in springs and wells, then flowing
//!   reaches, then large lakes, then small still lakes and stores (labelled game parameters).
//! - Loads are per mille of a reference dose, by an integer exp table built at compile time.
//!
//! **Calibration**: the constants are chosen so that, over a run, the mean load per exposure on
//! each route is about the stand-in's (WO21's rates were fitted on its scale); `germs22` adds the
//! spread (fresh against old food, warm against cold, used against unused water). Check with
//! `cargo run --release --example germs22_loads`.
//!
//! Off: no state, no draws, no hash input. The part needs `ill24`. Its switch bits sit in
//! `Switches::d24`'s spare top bits until WO21 assigns one (`GERMS22`, `G22_STANDIN`); moving them
//! is a change of these two constants only. `germs22-standin` (test only) answers exactly as the
//! stand-in and keeps no state. Hash tag 0xd280; no draws.

use super::fixed::cos;
use super::vital::{Loads, StandIn};
use super::world::{What, World, DAY_S};
use crate::long::ck::fresh;
use std::hash::{Hash, Hasher};

/// `Switches::d24` bits (spare ones, until WO21 assigns `germs22` its own).
pub const GERMS22: u8 = 0x40;
/// `germs22-standin` (tests): the part on, answering exactly as `vital::StandIn`, with no state.
pub const G22_STANDIN: u8 = 0x80;

/// The part's state in the world (`World::g22`): empty unless `germs22` is on.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ExtG22 {
    /// Per place index: a water place's count (milli-per-mille of the reference dose; 0 for
    /// places that are not water), and the drinks there `Ill::drinks_now` held at the last day.
    pub water: Vec<i64>, pub drinks_seen: Vec<u32>,
    /// Per village (its larder): the moist stock at the last day (kJ) and its age on the
    /// log-count clock (1/256 ln-units).
    pub moist: Vec<i32>, pub age: Vec<i32>,
}
impl Hash for ExtG22 {
    fn hash<H: Hasher>(&self, h: &mut H) {
        if *self == ExtG22::default() { return; }
        0xd280u16.hash(h);
        (&self.water, &self.drinks_seen, &self.moist, &self.age).hash(h);
    }
}
fresh!(ExtG22 { water, drinks_seen, moist, age });

// ------------------------------------------------------------------ constants (game parameters)

/// Tmin of the square-root clock (−10 °C) and the reference temperature (15 °C), in tenths.
pub const T_MIN_DC: i64 = -100;
pub const T_REF_DC: i64 = 150;
/// Above this the clock runs no faster (tenths of °C).
pub const T_TOP_DC: i64 = 350;
/// The log-count clock's rate at `T_REF_DC`, 1/256 ln-units a day: a larder's moist stock
/// (0.4 ln a day) and a carcass in the open (1.0 ln a day).
pub const MU_LARDER: i64 = 102;
pub const MU_CARCASS: i64 = 256;
/// The clock stops here (stationary phase): 4 ln-units, ×55.
pub const L_MAX: i64 = 4 * 256;
/// A larder's moist stock at age 0, a carcass at age 0 (per mille of the reference dose), and
/// dried stock at any age (low water activity: held near zero). Calibrated (module docs).
pub const A_LARDER: i64 = 33;
pub const A_CARCASS: i64 = 58;
pub const DRY_PM: i64 = 5;

/// Water: the background fed to every water place each day (milli-per-mille), each drink's
/// deposit (milli-per-mille), the cap, and the die-off a day by kind (per mille).
pub const W_BACKGROUND: i64 = 30_000;
pub const W_DEPOSIT: i64 = 10_000;
pub const W_CAP: i64 = 4_000_000;
pub fn die_off_pm(what: What) -> i64 {
    match what { What::Spring | What::Well(_) => 600, What::Reach(_) => 200, What::Lake(s) if s >= 6 => 150, What::Lake(_) => 75, What::Store(_) => 100, _ => 1000 }
}
/// The water count's scale onto the load (per mille; calibrated, module docs).
pub const W_SCALE: i64 = 1250;

// ------------------------------------------------------------------ integer exp

const Q: u32 = 40;
/// e^(k/256) for k in 0..256 and e^n for n in 0..=16, Q40, by integer Taylor series (compile time).
const fn exp_q40(num: i128, den: i128) -> i128 {
    // e^(num/den) for 0 ≤ num/den ≤ 1, Q60, 30 terms.
    let one: i128 = 1 << 60;
    let y = one * num / den;
    let (mut term, mut sum, mut n) = (one, one, 1i128);
    while n < 30 { term = term * y / one / n; sum += term; n += 1; }
    (sum + (1 << 19)) >> 20
}
const fn frac_table() -> [i64; 256] {
    let mut t = [0i64; 256];
    let mut k = 0;
    while k < 256 { t[k] = exp_q40(k as i128, 256) as i64; k += 1; }
    t
}
const fn int_table() -> [i64; 17] {
    let e = exp_q40(1, 1);
    let mut t = [0i64; 17];
    let mut v: i128 = 1 << Q;
    let mut n = 0;
    while n < 17 { t[n] = v as i64; v = (v * e + (1 << (Q - 1))) >> Q; n += 1; }
    t
}
const E_FRAC: [i64; 256] = frac_table();
const E_INT: [i64; 17] = int_table();
// The largest entry read is e^15 (x < 16 ln): it must not have wrapped.
const _: () = assert!(E_INT[15] > 0 && E_INT[15] > E_INT[14]);
/// 1000·e^(x/256), x in 1/256 ln-units, clamped to ±(16 ln − 1/256): e^16 in
/// Q40 doesn't fit 64 bits, so the table's last entry is never read
/// (review, 22 Dec).
pub fn exp_pm(x: i64) -> i64 {
    let x = x.clamp(-(16 * 256 - 1), 16 * 256 - 1);
    let a = x.abs();
    let q = E_INT[(a / 256) as usize] as i128 * E_FRAC[(a % 256) as usize] as i128 >> Q; // e^|x|, Q40
    let one = 1i128 << Q;
    if x >= 0 { ((q * 1000 + one / 2) / one) as i64 } else { ((one * 1000 + q / 2) / q) as i64 }
}

// ------------------------------------------------------------------ the clock

/// The log-count clock's rate (1/256 ln-units a day) at `t_dc` for `mu0` at `T_REF_DC`.
pub fn mu(t_dc: i64, mu0: i64) -> i64 {
    let d = t_dc.clamp(T_MIN_DC, T_TOP_DC) - T_MIN_DC;
    let r = T_REF_DC - T_MIN_DC;
    mu0 * d * d / (r * r)
}
/// A patch's temperature now without the day's swing (tenths of °C): `World::temp_dc` less its
/// diurnal term, so a once-a-day reading is the day's level.
pub fn level_dc(w: &World, patch: usize) -> i64 {
    let h = ((w.t % DAY_S) as i64 - 43_200 - 7_200) * 4096 / DAY_S as i64;
    w.temp_dc(patch) as i64 - 55 * cos(h as i32) as i64 / 4096
}
/// A water place's count before any day has been kept: the background's steady state.
fn steady(what: What) -> i64 { W_BACKGROUND * 1000 / die_off_pm(what) }

/// The part's `Loads`.
pub struct Germs;
pub const GERMS: Germs = Germs;

impl World {
    pub fn germs22(&self) -> bool { self.sw.d24 & GERMS22 != 0 }
    fn g22_standin(&self) -> bool { self.sw.d24 & G22_STANDIN != 0 }
    /// The day's kinetics (called from the decision-24 daily rules, before `ill24`'s, so the
    /// drinks counters are read before their 30-day window turns).
    pub fn germs_daily(&mut self) {
        if !self.germs22() || self.g22_standin() { return; }
        let day = self.day();
        let n = self.places.len();
        // Water.
        while self.g22.water.len() < n { let p = self.g22.water.len(); let w = &self.places[p]; self.g22.water.push(if w.what.water() { steady(w.what) } else { 0 }); }
        if self.g22.drinks_seen.len() < n { self.g22.drinks_seen.resize(n, 0); }
        for p in 0..n {
            let what = self.places[p].what;
            if !what.water() { continue; }
            let now = self.d24.ill.drinks_now.get(p).copied().unwrap_or(0);
            let seen = self.g22.drinks_seen[p];
            let new = if now >= seen { now - seen } else { now } as i64;
            // (`ill24` starts a new window after this, on these days.)
            self.g22.drinks_seen[p] = if day % 30 == 0 { 0 } else { now };
            let c = self.g22.water[p];
            self.g22.water[p] = (c - c * die_off_pm(what) / 1000 + W_BACKGROUND + W_DEPOSIT * new).min(W_CAP);
        }
        // Food: each larder's moist stock and its age.
        for p in self.made0..n {
            let What::Larder(v) = self.places[p].what else { continue };
            let v = v as usize;
            if self.g22.moist.len() <= v { self.g22.moist.resize(v + 1, 0); self.g22.age.resize(v + 1, 0); }
            let amount = self.places[p].amount.max(0) as i64;
            let dried = self.ext3.dried.get(v).copied().unwrap_or(0).clamp(0, amount);
            let moist = amount - dried;
            let (prev, mut age) = (self.g22.moist[v] as i64, self.g22.age[v] as i64);
            if moist <= 0 { age = 0; } else {
                // Fresh stock (a rise) comes in at age 0, mixed by mass.
                if moist > prev { age = age * prev.max(0) / moist; }
                age = (age + mu(level_dc(self, self.places[p].patch as usize), MU_LARDER)).min(L_MAX);
            }
            self.g22.moist[v] = moist as i32; self.g22.age[v] = age as i32;
        }
    }
}

impl Loads for Germs {
    fn water(&self, w: &World, p: usize) -> i64 {
        if w.g22_standin() { return StandIn.water(w, p); }
        let what = w.places[p].what;
        if !what.water() { return 0; }
        let c = w.g22.water.get(p).copied().unwrap_or_else(|| steady(what));
        c * W_SCALE / 1_000_000
    }
    fn food(&self, w: &World, p: usize) -> i64 {
        if w.g22_standin() { return StandIn.food(w, p); }
        let pl = &w.places[p];
        match pl.what {
            What::Larder(v) => {
                let v = v as usize;
                let amount = pl.amount.max(0) as i64;
                let dried = w.ext3.dried.get(v).copied().unwrap_or(0).clamp(0, amount);
                let age = w.g22.age.get(v).copied().unwrap_or(0) as i64;
                if amount == 0 { return A_LARDER * exp_pm(age) / 1000; }
                A_LARDER * ((amount - dried) * exp_pm(age) + dried * DRY_PM) / (1000 * amount)
            }
            What::Carcass => {
                let age_s = w.t.saturating_sub(pl.since as u64 * DAY_S) as i64;
                let l = (mu(level_dc(w, pl.patch as usize), MU_CARCASS) * age_s / DAY_S as i64).min(L_MAX);
                A_CARCASS * exp_pm(l) / 1000
            }
            // (Plants: the stand-in's, v1.)
            _ => StandIn.food(w, p),
        }
    }
    // (v1: wounds and people read the stand-in, labelled.)
    fn wound(&self, w: &World, i: usize) -> i64 { StandIn.wound(w, i) }
    fn person(&self, w: &World, i: usize) -> i64 { StandIn.person(w, i) }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn exp_table_is_right() {
        assert_eq!(exp_pm(0), 1000);
        assert_eq!(exp_pm(256), 2718);
        assert_eq!(exp_pm(-256), 368);
        assert_eq!(exp_pm(5 * 256), 148_413);
        assert_eq!(exp_pm(128), 1649);
        assert_eq!(mu(T_REF_DC, 256), 256);
        assert_eq!(mu(-100, 256), 0);
        assert_eq!(mu(-200, 256), 0);
    }
}

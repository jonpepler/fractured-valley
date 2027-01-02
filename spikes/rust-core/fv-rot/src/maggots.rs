//! Maggots on a carcass: when they feed, grow up and leave, and what kills them. One clock
//! for everyone (its numbers are in `fv-rot-rates`, with their sources): rot's own carcasses, and any other game that keeps bodies of its own
//! (the wildlife's) calls [`grown`] with the warmth they had.
//!
//! The clock counts degree-days above [`COLD`] since the first eggs were laid, in
//! 1/[`DD`] of one, so that steps of a minute and of a day come to the same.

use crate::kin::ONE;
use fv_core::units::{celsius, Temperature};
use fv_rot_rates::maggots::{clock_after, warmth};
pub use fv_rot_rates::maggots::{hump_mean, CLUTCH, COLD, DD, DIE, FED_FROM, FED_FULL, FED_LESS, FED_TO, HOT, LAID_FROM, LAID_OVER, LARVAE_LEAVE, WARM};

/// A brood's clock after `ms` at `t`, from `clock` (0: no eggs yet, which stays so): None if
/// that killed it. `coin` rounds it (`kin::dither`). It goes on past [`LARVAE_LEAVE`], when
/// all have gone ([`all_gone`]) and nothing kills them any more.
pub fn grown(clock: i64, t: Temperature, ms: i64, coin: u32) -> Option<i64> {
    if clock <= 0 || all_gone(clock) { return Some(clock) }
    if t >= celsius(DIE) { return None }
    Some(clock_after(clock, t.0, ms, coin).unwrap_or(clock)) // (too hot to grow: it stands)
}

/// Whether the last of a brood have left by `clock`.
pub fn all_gone(clock: i64) -> bool { clock >= LARVAE_LEAVE * DD }

/// How hard a brood feeds between two times of its clock, at the warmth `t`: of what it does
/// at its fullest at 25 °C (Q32). In a day at 1, it eats `Params::larvae_rate` ‰ of what the body had.
pub fn feeding(l0: i64, l1: i64, t: Temperature) -> i64 {
    if l0 >= FED_TO * DD || l1 <= FED_FROM * DD { return 0 }
    hump_mean(l0, l1, DD) * (warmth(t.0) as i64 * ONE / ((WARM - COLD) * 1_000))
}

/// A clock kept before 25 December 2026, when the maggots were a greenbottle's (degree-days
/// above 9 °C: fed from 10 to 120, then gone), at the same point of their life by this one.
pub(crate) fn clock_from_before(old: i64) -> i64 {
    const DD: i64 = 1 << 15;
    if old <= 0 { 0 }
    else if old < 10 * DD { (old * FED_FROM / 10).max(1) }
    else if old < 120 * DD { FED_FROM * DD + (old - 10 * DD) * (FED_TO - FED_FROM) / 110 }
    else { LARVAE_LEAVE * DD }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kin::DAY_MS;

    /// What a brood has eaten by each point of its clock, against the maggots measured
    /// by Limsopatham et al. 2018 (S1 Data): 120 at each age, half at 16 °C and half at
    /// 25 °C, half from Frankfurt and half from London. Their weight (as their length
    /// cubed) as ‰ of the most they came to; the brood is batches of eggs growing like
    /// that, laid evenly over [`LAID_OVER`].
    #[test]
    fn a_brood_eats_as_maggots_were_measured_to_grow() {
        const GROWN: [(i64, i64); 7] = [(24, 0), (48, 47), (58, 121), (71, 392), (81, 640), (95, 908), (105, 1_000)];
        let grown = |x: i64| GROWN.windows(2).find(|w| x < w[1].0).map_or(1_000, |w| w[0].1 + (w[1].1 - w[0].1) * (x - w[0].0).max(0) / (w[1].0 - w[0].0));
        let all = hump_mean(0, LARVAE_LEAVE, 1) * LARVAE_LEAVE;
        for x in (10..=LARVAE_LEAVE).step_by(10) {
            let theirs = (0..LAID_OVER).map(|laid| grown(x - laid)).sum::<i64>() / LAID_OVER;
            let ours = hump_mean(0, x, 1) * x * 1_000 / all;
            assert!((ours - theirs).abs() <= 15, "at {x}: {ours} ‰ eaten, {theirs} ‰ grown");
        }
    }

    /// An old clock's maggots are as far through their feeding by the new one, and stay in order.
    #[test]
    fn an_old_maggots_clock_keeps_its_place() {
        const DD: i64 = 1 << 15;
        assert_eq!([0, 10, 120, 254].map(|o| clock_from_before(o * DD)), [0, FED_FROM * DD, LARVAE_LEAVE * DD, LARVAE_LEAVE * DD]);
        assert!(clock_from_before(1) > 0, "eggs laid stay laid");
        assert!((0..130 * 4).all(|q| clock_from_before(q * DD / 4) <= clock_from_before((q + 1) * DD / 4)));
    }

    /// They stop above 34 °C and go on when it cools; at 46 °C they die, whatever their
    /// age, but for those that have left; and no eggs stay none.
    #[test]
    fn heat_stops_maggots_and_more_of_it_kills_them() {
        let day = |clock, tc| grown(clock, celsius(tc), DAY_MS, 1 << 31);
        assert_eq!([20, 25, 30, 34].map(|tc| day(DD, tc)), [20, 25, 25, 25].map(|v| Some(v * DD)));
        assert_eq!([35, 45].map(|tc| day(50 * DD, tc)), [Some(50 * DD); 2]);
        assert_eq!([46, 90].map(|tc| day(50 * DD, tc)), [None; 2]);
        assert_eq!((day(0, 90), day(LARVAE_LEAVE * DD, 90)), (Some(0), Some(LARVAE_LEAVE * DD)));
        assert_eq!(day(50 * DD, -4), Some(50 * DD), "frost only holds them");
    }
}

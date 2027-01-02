//! **How fast a dead body rots: the one place that says so.**
//!
//! `fv-rot` rots bodies cell by cell; the wildlife's valley (`spikes/wildlife`) rots each as one lump of fat and lean, a day at a time. Both
//! call what is here, so a change of a rate reaches both. No cells, no world and nothing of the engine, so that a small simulation can use it.
//!
//! Integers only while a world runs: the temperature curve is worked out once, with `libm`, which gives every machine the same bits.

use std::sync::OnceLock;

/// Fixed point for modifiers: 1.0 = 2¹⁶.
pub const ONE: i64 = 1 << 16;
/// A Julian year in ms.
pub const YEAR_MS: i128 = 31_557_600_000;
/// A day in ms.
pub const DAY_MS: i64 = 86_400_000;

/// A rate per year, Q16 (1.0 / yr = 65 536).
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct PerYear(pub i64);
pub const fn per_year_milli(k_milli: i64) -> PerYear { PerYear(k_milli * ONE / 1_000) }

/// First-order decay of `pool` over `dt_ms` at `k` × `f` (f in Q16), with a
/// remainder carried in `acc` so a small pool or a slow rate still decays
/// on average at exactly its rate (no truncation stall). Never more than
/// the pool.
pub fn decay(pool: i64, k: PerYear, f: i64, dt_ms: i64, dither: u32) -> i64 {
    decay_at(pool, Rate::of(k, dt_ms), f, dither)
}

/// A rate over one step: the share of a pool it takes at f = 1, in Q48
/// (k·dt with k per year), worked out once per step so each cell's decay is
/// multiplies and shifts only (no 128-bit division per cell).
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub struct Rate(pub i128);

impl Rate {
    pub fn of(k: PerYear, dt_ms: i64) -> Rate {
        if k.0 <= 0 || dt_ms <= 0 { return Rate(0) }
        // k in Q16 per year: share = k/2¹⁶ · dt/YEAR; × 2⁴⁸.
        Rate(((k.0 as i128 * dt_ms as i128) << 32) / YEAR_MS)
    }
}

/// [`decay`] with a precomputed [`Rate`]: `pool · rate · f`, rounded by the
/// coin (`f` in Q16, so the product is Q64; the low 64 bits are the
/// fraction). Never more than the pool. Products stay under 2⁹⁷.
pub fn decay_at(pool: i64, r: Rate, f: i64, dither: u32) -> i64 {
    if pool <= 0 || f <= 0 || r.0 <= 0 { return 0 }
    let q64 = pool as i128 * r.0 * f as i128;
    let whole = q64 >> 64;
    let frac = ((q64 >> 32) & 0xFFFF_FFFF) as u32;
    (whole + (frac > dither) as i128).min(pool as i128) as i64
}

/// `total / den` (both ≥ 0), rounded up with probability equal to the
/// fraction left over, the coin being `dither` (a hash of where, when and
/// which flow: `fv-rot`'s `kin::dither`). Unbiased, so a small pool or a slow rate still
/// decays on average at exactly its rate, and it needs no stored remainder.
pub fn round(total: i128, den: i128, dither: u32) -> i128 {
    // The usual case (µg amounts, a denominator under 2³¹) in 64-bit
    // hardware divides: the same result, several times faster.
    if (0..1 << 62).contains(&total) && (1..1 << 31).contains(&den) {
        let (t, d) = (total as u64, den as u64);
        let frac = ((t % d) << 32) / d;
        return (t / d + (frac > dither as u64) as u64) as i128;
    }
    let q = total / den;
    let frac = (((total % den) << 32) / den) as u64;
    q + (frac > dither as u64) as i128
}

/// Soft tissue of a carcass once microbes have bloomed on it, at 25 °C, thousandths a year: `fv-rot`'s `Params::k_flesh`, with its sources.
pub const FLESH_A_YEAR_MILLI: i64 = 20_000;
/// Body fat, with air: `Params::k_fat`.
pub const FAT_A_YEAR_MILLI: i64 = 5_000;
/// Food or a store once mould has bloomed on it: `Params::k_food`.
pub const FOOD_A_YEAR_MILLI: i64 = 5_000;
/// What a brood of maggots eats a day at its fullest at 25 °C, per mille of the soft tissue the body died with: `Params::larvae_rate`.
pub const LARVAE_RATE_PM: i64 = 212;

/// Decomposer activity against temperature, 1 at 25 °C: Lloyd & Taylor
/// 1994 (Functional Ecology 8:315), exp(308.56·(1/56.02 − 1/(T − 227.13)))
/// with T in kelvin, the standard fit to soil respiration; its apparent
/// Q₁₀ rises in the cold (≈ 4.5 at 5–15 °C, ≈ 2.4 at 25–35 °C), as
/// Kirschbaum 1995 found. None below −5 °C (frozen water), a plateau from
/// 35 °C, falling to none at 55 °C (mesophiles die off; thermophilic
/// compost phases are a labelled gap).
pub fn soil_temperature_response(c: f64) -> f64 {
    if c <= -5.0 { return 0.0 }
    let lt = |c: f64| libm::exp(308.56 * (1.0 / 56.02 - 1.0 / (c + 273.15 - 227.13)));
    let q = lt(c.min(35.0)) / lt(25.0);
    // Fade in over the last degrees above freezing point of pore water.
    let fade_in = ((c + 5.0) / 5.0).min(1.0);
    let fade_out = if c <= 40.0 { 1.0 } else { ((55.0 - c) / 15.0).max(0.0) };
    q * fade_in * fade_out
}

const T0: i64 = 200;
const TN: usize = 200;

/// [`soil_temperature_response`] at `mk` (thousandths of a kelvin above absolute zero, as the engine's temperatures), Q16, by whole kelvin.
pub fn f_temp(mk: i64) -> i64 {
    static T: OnceLock<Vec<i64>> = OnceLock::new();
    let k = mk.div_euclid(1_000) - T0;
    if k < 0 { return 0 }
    T.get_or_init(|| (0..TN).map(|i| (soil_temperature_response((T0 + i as i64) as f64 - 273.15) * ONE as f64).round() as i64).collect())[(k as usize).min(TN - 1)]
}

/// `c` °C as those thousandths of a kelvin.
pub const fn celsius(c: i64) -> i64 { c * 1_000 + 273_150 }

pub mod maggots {
    //! A brood of blowfly maggots on a body: how fast it grows and what it eats.

    use super::{celsius, round, DAY_MS, ONE};

    /// A degree-day, as the brood's clock counts.
    pub const DD: i64 = 1 << 15;
    /// The coolest air eggs are laid in (°C): *Calliphora vicina* still lays at 10 °C (Ody, Bulling & Barnes 2017).
    pub const LAID_FROM: i64 = 10;

    /// The maggots' clock, for the bluebottle *Calliphora vicina*, which lays and grows in
    /// cooler weather than other blowflies: degree-days above [`COLD`] since the
    /// first eggs were laid.
    ///
    /// - **Lowest warmth they grow in:** 1 °C (Donovan et al. 2006, flies from London;
    ///   abstract).
    /// - **No faster above [`WARM`]:** they grew in a straight line with warmth from 10
    ///   to 25 °C (Rivers 2024), and from egg to fly took 388 hours at 25 °C and 385 at 28
    ///   (Chen et al. 2026). Both abstracts.
    /// - **Not at all above [`HOT`]:** at 34 °C, the hottest tried, they fed to the
    ///   end and died after it (Chen et al. 2026). That they stop above it is [own]; a
    ///   brood that cools again goes on, unless it got to [`DIE`].
    /// - **Dead at [`DIE`]:** maggots of this fly in a water bath died at a mean of
    ///   46.4 °C (47.0 to 47.1 after a spell at 32 °C; Gbenonsi & Higley 2025, Insects 16:660,
    ///   read; for how long isn't said). Others' halves were gone at 42.9 to 50.1 °C in an hour or less
    ///   (Richards 2007, thesis, read). Frost doesn't kill them: all lived through 8 days at
    ///   −4 °C (Saunders & Hayward 1998, as PMC4511429 restates it, read). `fv-rot` has its fires kill
    ///   them; the valley's air never gets there.
    /// - **One batch of eggs** eats nearly all it will between 40 and 105 after it was
    ///   laid, most of it from 65 to 90, and leaves at 126. From the lengths of 792
    ///   maggots kept at 16 and 25 °C, flies from Frankfurt and London, weight going as
    ///   their cube, and the days they stopped feeding (Limsopatham et al. 2018, S1 Data
    ///   and table 2; test `a_brood_eats_as_maggots_were_measured_to_grow`).
    /// - **Laid evenly over the first [`LAID_OVER`]:** the flies are there in numbers while
    ///   a body is fresh and bloated (Woolf, Simmons & Singh 2016), which ends about 80
    ///   degree-days above 0 °C (Megyesi et al. 2005; `fv-rot`'s `spoil::stage`), 76 above 1 °C at
    ///   20 °C. That they lay evenly, and stop then, is [own].
    ///
    /// Batches laid so and growing so give a brood whose feeding starts at 46, is at the
    /// full from 104 to 122 and is over at 178 (the four straight lines nearest to them,
    /// within 1 % of all it eats). The last have left at 202.
    pub const COLD: i64 = 1;
    pub const WARM: i64 = 25;
    pub const HOT: i64 = 34;
    pub const DIE: i64 = 46;
    pub const LAID_OVER: i64 = 76;
    pub const FED_FROM: i64 = 46;
    pub const FED_FULL: i64 = 104;
    pub const FED_LESS: i64 = 122;
    pub const FED_TO: i64 = 178;
    pub const LARVAE_LEAVE: i64 = 126 + LAID_OVER;

    /// The least soft tissue a brood eats as if there were of it, µg: one fly's
    /// batch of eggs, however small the body. 150 to 200 eggs, each to become a
    /// 104 mg maggot, 32 % dry, that has eaten three times what it is made of: 17.5 g
    /// of dry tissue. A brood eats two thirds of what it lies on before it leaves,
    /// so 26 g. A mouse or a small bird is far less than that: its maggots
    /// are crowded and eat it all, as Putman 1977 found.
    pub const CLUTCH: i64 = 26_000_000;

    /// The mean over [l0, l1] (degree-days × `dd`) of a brood's feeding hump (Q16): 0 until
    /// [`FED_FROM`], rising to 1 at [`FED_FULL`], 1 to [`FED_LESS`], falling to 0 at
    /// [`FED_TO`]; piecewise linear, so integrated exactly.
    pub fn hump_mean(l0: i64, l1: i64, dd: i64) -> i64 {
        // ∫ of the hump from 0 to x (x in dd units), in Q16 × dd units.
        let integral = |x: i64| -> i128 {
            let [x, from, full, less, to] = [x, FED_FROM * dd, FED_FULL * dd, FED_LESS * dd, FED_TO * dd].map(i128::from);
            let one = ONE as i128;
            let up = (x - from).clamp(0, full - from);
            let down = (x - less).clamp(0, to - less);
            up * up * one / (2 * (full - from)) + (x.min(less) - full).max(0) * one + down * one - down * down * one / (2 * (to - less))
        };
        if l1 <= l0 { return 0 }
        ((integral(l1) - integral(l0)) / (l1 - l0) as i128) as i64
    }

    /// The brood's clock (degree-days above [`COLD`] × [`DD`]) after `dt` ms at `mk`, from `from`. `None` where it is too hot for them
    /// ([`HOT`]): the clock stands and they don't eat. `coin`: for the fraction ([`round`]).
    pub fn clock_after(from: i64, mk: i64, dt: i64, coin: u32) -> Option<i64> {
        if mk > celsius(HOT) { return None }
        Some((from + round(warmth(mk) * dt as i128 * DD as i128, 1_000 * DAY_MS as i128, coin) as i64).min(255 * DD))
    }

    /// What a brood wants to eat over `dt` ms at `mk` while its clock runs from `l0` to `l1` (µg dry), of a body that died with `start` µg of
    /// soft tissue; `rate`: per mille of that a day at 25 °C, at its fullest ([`super::LARVAE_RATE_PM`]). A hump in their clock: its exact mean
    /// over the span, so long and short steps eat alike.
    pub fn appetite(start: i64, rate: i64, l0: i64, l1: i64, mk: i64, dt: i64) -> i64 {
        if l0 >= FED_TO * DD || l1 <= FED_FROM * DD { return 0 }
        let h = hump_mean(l0, l1, DD);
        let temp = (warmth(mk) * ONE as i128 / ((WARM - COLD) as i128 * 1_000)) as i64; // 1 at 25 °C
        (start.max(CLUTCH) as i128 * rate as i128 * h as i128 * temp as i128 * dt as i128 / (1_000 * ONE as i128 * ONE as i128 * DAY_MS as i128)) as i64
    }

    /// The warmth they grow by at `mk`: thousandths of a degree above [`COLD`], no more than at [`WARM`].
    pub fn warmth(mk: i64) -> i128 { (mk.min(celsius(WARM)) - celsius(COLD)).max(0) as i128 }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A whole brood's clock and meals come out the same in steps of any length, and it eats about two thirds of the body.
    #[test]
    fn a_brood_eats_the_same_in_long_steps_and_short() {
        let eats = |hours: i64| {
            let (mut clock, mut eaten, start) = (0, 0, 1_000_000_000);
            for _ in 0..40 * 24 / hours {
                let to = maggots::clock_after(clock, celsius(12), hours * 3_600_000, 0).unwrap();
                eaten += maggots::appetite(start, LARVAE_RATE_PM, clock, to, celsius(12), hours * 3_600_000);
                clock = to;
            }
            eaten / 1_000_000
        };
        let (day, hour) = (eats(24), eats(1));
        println!("a brood at 12 C eats {day} per mille of a body by days, {hour} by hours");
        assert!((day - hour).abs() <= 2 && (640..=700).contains(&day), "{day} and {hour}");
    }
}

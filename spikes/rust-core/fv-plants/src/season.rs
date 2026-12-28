//! One year's weather at one place, as trees read it: the day's air, the
//! warmth since New Year, the light. Read once a year from the flora's
//! [`Climate`], so a tree and the grass under it have the same year.

use crate::calendar::{self, Climate, DAYS_PER_YEAR};

/// Days over which real weather is averaged for what follows the season and
/// not the day (leaf fall, wood growth stopping): the day and those before
/// it. [U] ours: one cold day in September doesn't strip a tree.
pub const TREND_DAYS: u32 = 14;

/// A year's days (index: day of year, 0 = 1 January; the last entry stands
/// for any day past the end).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Season {
    air: Vec<i64>,
    trend: Vec<i64>,
    global: Vec<i64>,
    reference: Vec<i64>,
    /// Σ (air − 5 °C) over the warmer days before this one, m°C·days.
    warmth: Vec<i64>,
}

impl Season {
    /// Year `year` of `climate`.
    pub fn of(climate: &Climate, year: u32) -> Season {
        let days: Vec<(i64, i64)> = (0..DAYS_PER_YEAR).map(|d| climate.air_and_light(year, d)).collect();
        let air: Vec<i64> = days.iter().map(|d| d.0).collect();
        // The stand-ins are smooth already: their trend is the day's own air.
        let trend = if let Climate::Planet(_) = climate {
            (0..DAYS_PER_YEAR).map(|d| {
                let back = |k: u32| if k <= d { air[(d - k) as usize] } else if year > 0 { climate.air_and_light(year - 1, DAYS_PER_YEAR + d - k).0 } else { air[0] };
                (0..TREND_DAYS).map(back).sum::<i64>().div_euclid(TREND_DAYS as i64)
            }).collect()
        } else { air.clone() };
        let mut n = 0;
        let mut warmth: Vec<i64> = air.iter().map(|a| { let was = n; n += (a - 5_000).max(0); was }).collect();
        warmth.push(n);
        Season { air, trend, global: days.iter().map(|d| d.1).collect(), reference: (0..DAYS_PER_YEAR).map(|d| climate.day_of(year, d).reference_um).collect(), warmth }
    }
    fn at(v: &[i64], doy: u32) -> i64 { v[(doy % DAYS_PER_YEAR) as usize] }
    /// The day's mean air temperature, m°C.
    pub fn air_mc(&self, doy: u32) -> i64 { Self::at(&self.air, doy) }
    /// The season's air temperature about now, m°C ([`TREND_DAYS`]).
    pub fn trend_mc(&self, doy: u32) -> i64 { Self::at(&self.trend, doy) }
    /// The day's global radiation on the horizontal, J/m².
    pub fn global_j(&self, doy: u32) -> i64 { Self::at(&self.global, doy) }
    /// The most water the day's weather can draw, µm ([`crate::water::reference_um`]).
    pub fn reference_um(&self, doy: u32) -> i64 { Self::at(&self.reference, doy) }
    /// The day's PAR on the horizontal, J/m².
    pub fn par_j(&self, doy: u32) -> i64 { self.global_j(doy) * calendar::PAR_PERMILLE / 1_000 }
    /// Degree-days above 5 °C from 1 January to `doy`.
    pub fn degree_days(&self, doy: u32) -> i64 { self.warmth[doy.min(DAYS_PER_YEAR) as usize] / 1_000 }
}

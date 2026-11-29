//! Round 2, stage 6: **the seasons**, as the world sim's business (nothing here reads or writes a
//! mind). A year is `YEAR` days; day 0 is the spring equinox.
//!
//! - **The light's length.** Noon is fixed at tick `NOON` of the day. The day's light lasts
//!   `daylight(d)` ticks: 280 at midsummer (day 91), 200 at midwinter (day 274), 240 at the
//!   equinoxes, varying linearly between (a triangle wave, in integers). The sun's height is the
//!   same parabola as stage 5's (`api::light_at`), over sunrise..sunset.
//! - **Fruit.** Each bush regrows a serving every `regrow` ticks, up to `max`, by season: spring
//!   (90, 3), summer (45, 4), autumn (30, 5), winter (240, 2). Each bush is early or late by up to
//!   `SHIFT` days (seeded), so bushes don't all turn at once. Stage 5's bushes were (40, 4) all month.
//! - **Water.** Springs dry in high summer and fill again in autumn (on seeded days; scripted as
//!   world events by the year's builder, `village::year`). Streams flow all year.
//!
//! Hand-written (listed in the stage note): every number above. No person has a routine, a
//! schedule or a job; whatever routine appears comes from needs meeting this world.

use super::api::Light;
use super::scenarios::DAY;
use super::world::World;

pub const YEAR: u32 = 365;
pub const NOON: i32 = 140;
pub const MIDSUMMER: u32 = 91;
/// Daylight at the equinoxes, and how far it swings either way at the solstices.
pub const DAYLIGHT: i32 = 240;
pub const SWING: i32 = 40;
/// A bush is early or late by up to this many days.
pub const SHIFT: i32 = 20;
/// (regrow ticks, servings at most) for spring, summer, autumn and winter.
pub const FRUIT: [(u32, i32); 4] = [(90, 3), (45, 4), (30, 5), (240, 2)];
pub const SEASON_NAMES: [&str; 4] = ["spring", "summer", "autumn", "winter"];

#[derive(Clone, Debug, Hash, PartialEq, Eq)]
pub struct Seasons {
    /// Each bush's world id and how many days early (+) or late (−) it is.
    pub bushes: Vec<(u32, i32)>,
}

/// The day of the year for a tick.
pub fn doy(tick: u32) -> u32 { (tick / DAY) % YEAR }
/// The season (0 spring .. 3 winter) of a day of the year.
pub fn season(doy: i32) -> usize { (doy.rem_euclid(YEAR as i32) as usize * 4 / YEAR as usize).min(3) }
/// Per mille from −1000 (midwinter) to 1000 (midsummer), a triangle wave.
pub fn summer(doy: u32) -> i32 {
    let p = ((doy + YEAR - MIDSUMMER) % YEAR) as i32;
    let d = p.min(YEAR as i32 - p);
    1000 - d * 2000 / (YEAR as i32 / 2)
}
/// Ticks of daylight on a day of the year.
pub fn daylight(doy: u32) -> i32 { DAYLIGHT + SWING * summer(doy) / 1000 }
/// (sunrise, sunset), ticks of the day.
pub fn sun(doy: u32) -> (i32, i32) { let l = daylight(doy); (NOON - l / 2, NOON - l / 2 + l) }
impl Seasons {
    /// The light at a tick (stage 5's parabola over this day's sunrise..sunset).
    pub fn light(&self, tick: u32) -> Light {
        let (r, s) = sun(doy(tick));
        let t = (tick % DAY) as i32;
        let east = 2 * t < r + s;
        if t < r || t >= s { return Light { level: 0, east }; }
        let (a, b, l) = ((t - r) as i64, (s - t) as i64, (s - r) as i64);
        Light { level: (4000 * a * b / (l * l)) as i32, east }
    }
    /// A bush's (regrow, max) on a day of the year.
    pub fn fruit(&self, id: u32, doy: u32) -> (u32, i32) {
        let shift = self.bushes.iter().find(|b| b.0 == id).map_or(0, |b| b.1);
        FRUIT[season(doy as i32 + shift)]
    }
}

/// At the start of each day: the bushes take their season's growth (fruit beyond the new most is
/// gone).
pub fn pre_step(w: &mut World) {
    if w.tick % DAY != 0 { return; }
    let d = doy(w.tick);
    let Some(s) = w.seasons.as_ref() else { return };
    let fruit: Vec<(u32, (u32, i32))> = s.bushes.iter().map(|b| (b.0, s.fruit(b.0, d))).collect();
    if let Some(v) = w.village.as_mut() {
        for b in v.bushes.iter_mut() {
            if let Some(&(_, (regrow, max))) = fruit.iter().find(|f| f.0 == b.id) { b.regrow = regrow; b.max = max; b.servings = b.servings.min(max); }
        }
    }
}

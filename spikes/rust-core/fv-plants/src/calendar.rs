//! The year a plant lives through: day length, the sun's path, light,
//! temperature and rain, in integers.
//!
//! **Labelled stand-in** (design note §3.2, ruling R3): the engine has no day
//! or season cycle yet, so the flora carries this calendar for a temperate
//! valley near 50° N (central Europe). It goes when the engine has seasons.
//!
//! Sources for the monthly means: global radiation and air temperature are
//! typical of central Germany (DWD climate normals 1991–2020, e.g. Kassel,
//! ~51° N: 2.4–18 MJ/m²/day, 0.5–18 °C); rain is spread evenly, ~800 mm/yr.

use crate::planet;
use fv_core::rad::trig_q16;
use fv_weather::light::monthly;
use std::sync::Arc;

pub use fv_weather::DAYS_PER_YEAR;
/// Q16 one.
pub const ONE: i64 = 1 << 16;

/// Mean air temperature, milli-°C, mid-month.
const AIR_MC: [i64; 12] = [500, 1_200, 4_600, 8_700, 13_200, 16_200, 18_200, 17_700, 13_900, 9_400, 4_700, 1_600];
/// Rain, µm per day (2.2 mm/day ≈ 800 mm a year).
pub const RAIN_UM_PER_DAY: i64 = 2_200;
/// PAR share of global radiation, per mille (McCree 1972: ~0.48 of solar energy).
pub const PAR_PERMILLE: i64 = 480;
pub use fv_weather::light::DIFFUSE_PERMILLE;
/// sin and cos of the latitude, 50° N, Q16.
pub const SIN_LAT: i64 = 50_203;
pub const COS_LAT: i64 = 42_126;
/// sin of the Earth's tilt, 23.44°, Q16.
pub const SIN_TILT: i64 = 26_070;

/// The day's mean air temperature in milli-°C.
pub fn air_mc(doy: u32) -> i64 { monthly(&AIR_MC, doy) }
pub use fv_weather::light::global_j;
/// The day's global radiation that grass's light is measured for, J/m²
/// ([`crate::grass::Column::par_j`]): what it takes on any day is in
/// proportion.
pub const MEASURED_FOR_J: i64 = 10_000_000;
/// The day's PAR on the horizontal, J/m².
pub fn par_j(doy: u32) -> i64 { global_j(doy) * PAR_PERMILLE / 1_000 }

/// sin of the sun's declination, Q16.
pub fn sin_decl(doy: u32) -> i64 {
    let (cos, _) = trig_q16();
    let a = ((doy as usize + 10) * 1024 / DAYS_PER_YEAR as usize) % 1024;
    -SIN_TILT * cos[a] / ONE
}

pub fn isqrt(v: i64) -> i64 {
    if v <= 0 { return 0 }
    let mut x = 1i64 << ((64 - (v as u64).leading_zeros() + 1) / 2);
    loop { let y = (x + v / x) / 2; if y >= x { return x } x = y }
}

/// The direction to the sun (x east, y north, z up), Q16, at hour angle
/// `h` (1024ths of a turn, 0 = solar noon) on day `doy`.
pub fn sun_dir(doy: u32, h: usize) -> [i64; 3] {
    let (cos, sin) = trig_q16();
    let sd = sin_decl(doy);
    let cd = isqrt(ONE * ONE - sd * sd);
    let (ch, sh) = (cos[h % 1024], sin[h % 1024]);
    let east = -cd * sh / ONE;
    let north = (COS_LAT * sd - SIN_LAT * cd / ONE * ch) / ONE;
    let up = (SIN_LAT * sd + COS_LAT * cd / ONE * ch) / ONE;
    [east, north, up]
}

/// One direction light arrives from, and the day's PAR energy it carries
/// per m² of a surface facing it (J/m²).
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Beam { pub dir: [i64; 3], pub j_per_m2: i64 }

/// Hour angles sampled for the sun: every 30° (1024/12 ≈ 85 steps).
pub const HOUR_STEP: usize = 85;

/// The day's light as beams: the direct sun at hourly-ish samples (weighted
/// by the sine of its elevation), and the diffuse sky as 6 directions at
/// 35° elevation plus the zenith (a cosine-weighted sky).
pub fn beams(doy: u32) -> Vec<Beam> { beams_from(par_j(doy), DIFFUSE_PERMILLE, |h| sun_dir(doy, h)) }

/// [`beams`] for any day's PAR (J/m² on the horizontal), diffuse share
/// (per mille) and sun (`sun(h)`: Q16 direction at hour angle `h`, 1024ths
/// of a turn, 0 = solar noon).
pub fn beams_from(par: i64, diffuse_permille: i64, sun: impl Fn(usize) -> [i64; 3]) -> Vec<Beam> {
    let direct = par * (1_000 - diffuse_permille) / 1_000;
    let diffuse = par - direct;
    let mut out = Vec::new();
    // Direct: energy on the horizontal shared by sin(elevation); per m²
    // facing the beam that is E·w / sin(h).
    let suns: Vec<[i64; 3]> = (0..12).map(|k| sun((k * HOUR_STEP + 1024 - 6 * HOUR_STEP) % 1024)).filter(|d| d[2] > ONE / 20).collect();
    let total_up: i64 = suns.iter().map(|d| d[2]).sum();
    if total_up > 0 {
        for d in &suns {
            // E·(up/Σup)/(up/ONE) = E·ONE/Σup.
            out.push(Beam { dir: *d, j_per_m2: direct * ONE / total_up });
        }
    }
    // Diffuse: a cosine-weighted sky, on the horizontal Σ E_k·sin(h_k) = diffuse.
    let (cos, sin) = trig_q16();
    let el = 100usize; // ~35°
    let (ce, se) = (cos[el], sin[el]);
    let mut sky = vec![[0, 0, ONE]];
    for k in 0..6 { let a = k * 1024 / 6 + 85; sky.push([ce * cos[a % 1024] / ONE, ce * sin[a % 1024] / ONE, se]) }
    let up_sum: i64 = sky.iter().map(|d| d[2]).sum();
    for d in sky { out.push(Beam { dir: d, j_per_m2: diffuse * ONE / up_sum }) }
    out
}

/// The weather of one day, as plants feel it.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Day {
    pub air_mc: i64,
    pub rain_um: i64,
    /// Global radiation on the horizontal, J/m² (what the day can evaporate,
    /// and how well leaves use light: `grass::lue_x10k`).
    pub global_j: i64,
    /// The most water the day's weather can draw from ground under green
    /// plants, µm ([`crate::water::reference_um`]).
    pub reference_um: i64,
    /// Mean air temperature of the ten days up to this one, m°C: the top
    /// soil's warmth, which grass grows by (LINGRA's estimate of it).
    pub ten_day_mc: i64,
}

/// The stand-in's place on the planet: 50° N, 0° E (micro-degrees).
pub const LAT_UDEG: i64 = 50_000_000;
pub const LON_UDEG: i64 = 0;
/// The stand-in's surface relative humidity, per mille (central Europe,
/// annual mean ~80 %). Labelled stand-in.
pub const RH_PERMILLE: i64 = 800;

/// What grass and trees take from a planet day: the mean air temperature,
/// and all the water that falls (rain and snow alike, on the day it falls,
/// unless lying snow holds it back: [`crate::flora::Flora::grow_days_watered`]). `ra_j`: the
/// day's light above the air ([`crate::water::above_air_j`]).
pub fn day_from(d: planet::Day, ra_j: i64) -> Day {
    Day { air_mc: d.air_mc, rain_um: d.rain_um + d.snow_um, global_j: d.global_j, reference_um: crate::water::reference_um(&d, ra_j, crate::water::WIND_MM_S), ten_day_mc: d.air_mc }
}

/// A climate from the planet ([`planet::Climate`]), read at one place.
#[derive(Clone)]
pub struct PlanetSite {
    /// What a save calls this climate ([`crate::save`]): only named ones can
    /// be saved, since a save can't hold the climate itself.
    pub name: Option<&'static str>,
    pub source: Arc<dyn planet::Climate + Send + Sync>,
    pub lat_udeg: i64,
    pub lon_udeg: i64,
}

impl std::fmt::Debug for PlanetSite {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PlanetSite").field("name", &self.name).field("lat_udeg", &self.lat_udeg).field("lon_udeg", &self.lon_udeg).finish_non_exhaustive()
    }
}

/// The same source (the same allocation) at the same place.
impl PartialEq for PlanetSite {
    fn eq(&self, o: &PlanetSite) -> bool {
        (self.name.is_some() && self.name == o.name || Arc::as_ptr(&self.source) as *const u8 == Arc::as_ptr(&o.source) as *const u8) && self.lat_udeg == o.lat_udeg && self.lon_udeg == o.lon_udeg
    }
}
impl Eq for PlanetSite {}

/// Where a flora's weather comes from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Climate {
    /// The labelled ~50° N stand-in (ruling R3).
    Temperate,
    /// The same day every day: for comparing the clocks in fixed weather.
    Constant(Day),
    /// The planet's climate ([`planet::Climate`]) at a place.
    Planet(PlanetSite),
}

impl Climate {
    /// Weather from the planet's climate interface at a place (micro-degrees).
    pub fn planet(source: Box<dyn planet::Climate + Send + Sync>, lat_udeg: i64, lon_udeg: i64) -> Climate {
        Climate::Planet(PlanetSite { name: None, source: Arc::from(source), lat_udeg, lon_udeg })
    }

    /// 21 real years at RAF Lyneham in southern England, over and over
    /// ([`fv_weather::Lyneham`], 51.50° N, 1.99° W): year 0 is 1962. What the
    /// game runs on.
    pub fn lyneham() -> Climate {
        Climate::Planet(PlanetSite { name: Some("lyneham"), source: Arc::new(fv_weather::Lyneham), lat_udeg: 51_500_000, lon_udeg: -1_990_000 })
    }

    /// The day's weather as plants feel it (year 0 of a planet climate).
    pub fn day(&self, doy: u32) -> Day { self.day_of(0, doy) }

    /// The weather of day `doy` of `year` as plants feel it. The stand-ins
    /// have no years.
    pub fn day_of(&self, year: u32, doy: u32) -> Day {
        let (lat, lon) = match self {
            Climate::Constant(d) => return *d,
            Climate::Temperate => (LAT_UDEG, LON_UDEG),
            Climate::Planet(p) => (p.lat_udeg, p.lon_udeg),
        };
        let d = (doy % DAYS_PER_YEAR) as u16;
        let ra = crate::water::above_air_j(d as u32, |h| planet::Climate::sun_dir(self, d, h, lat)[2]);
        day_from(planet::Climate::day(self, year, d, lat, lon), ra)
    }

    /// The mean weather of `days` days from `doy`: the same totals as living
    /// them one by one, so a wet day in a week's step counts once. (The
    /// stand-ins take the first day's, as they always have.)
    pub fn mean_of(&self, year: u32, doy: u32, days: u32) -> Day {
        let Climate::Planet(_) = self else { return self.day_of(year, doy) };
        let n = days.max(1);
        let all: Vec<Day> = (doy..doy + n).map(|d| self.day_of(year + d / DAYS_PER_YEAR, d % DAYS_PER_YEAR)).collect();
        let mean = |f: fn(&Day) -> i64| all.iter().map(f).sum::<i64>().div_euclid(n as i64);
        // The ten days up to the last of these (from year 0 on).
        let end = year as u64 * DAYS_PER_YEAR as u64 + (doy + n) as u64;
        let from = end.saturating_sub(10);
        let ten: i64 = (from..end).map(|d| self.day_of((d / DAYS_PER_YEAR as u64) as u32, (d % DAYS_PER_YEAR as u64) as u32).air_mc).sum();
        Day { air_mc: mean(|d| d.air_mc), rain_um: mean(|d| d.rain_um), global_j: mean(|d| d.global_j), reference_um: mean(|d| d.reference_um), ten_day_mc: ten.div_euclid((end - from) as i64) }
    }

    /// A day's mean air temperature (m°C) and global radiation (J/m²).
    pub fn air_and_light(&self, year: u32, doy: u32) -> (i64, i64) {
        let light = match self {
            Climate::Temperate | Climate::Constant(_) => global_j(doy),
            Climate::Planet(p) => p.source.day(year, (doy % DAYS_PER_YEAR) as u16, p.lat_udeg, p.lon_udeg).global_j,
        };
        (self.day_of(year, doy).air_mc, light)
    }

    /// The day's light as beams ([`beams`]): the stand-ins use the
    /// calendar's own light and sun; a planet climate its global radiation,
    /// diffuse share and sun.
    pub fn beams_of(&self, year: u32, doy: u32) -> Vec<Beam> {
        match self {
            Climate::Temperate | Climate::Constant(_) => beams(doy),
            Climate::Planet(p) => {
                let d = (doy % DAYS_PER_YEAR) as u16;
                let day = p.source.day(year, d, p.lat_udeg, p.lon_udeg);
                beams_from(day.global_j * PAR_PERMILLE / 1_000, day.diffuse_permille, |h| p.source.sun_dir(d, (h as i64 + 512) % 1024, p.lat_udeg))
            }
        }
    }

    /// The light of `days` days from `doy` as the beams of one day of
    /// [`MEASURED_FOR_J`]: the first day's sun, and the diffuse share of all
    /// their light together. How a canopy shares light out hangs on these,
    /// and hardly on how bright the day is.
    pub fn beams_measured(&self, year: u32, doy: u32, days: u32) -> Vec<Beam> {
        let par = MEASURED_FOR_J * PAR_PERMILLE / 1_000;
        match self {
            Climate::Temperate | Climate::Constant(_) => beams_from(par, DIFFUSE_PERMILLE, |h| sun_dir(doy, h)),
            Climate::Planet(p) => {
                let (mut all, mut diffuse) = (0i64, 0i64);
                for k in doy..doy + days.max(1) {
                    let day = p.source.day(year + k / DAYS_PER_YEAR, (k % DAYS_PER_YEAR) as u16, p.lat_udeg, p.lon_udeg);
                    all += day.global_j;
                    diffuse += day.global_j * day.diffuse_permille / 1_000;
                }
                beams_from(par, if all > 0 { (diffuse as i128 * 1_000 / all as i128) as i64 } else { 1_000 }, |h| p.source.sun_dir((doy % DAYS_PER_YEAR) as u16, (h as i64 + 512) % 1024, p.lat_udeg))
            }
        }
    }
}

/// The calendar as the planet's interface. The stand-ins know one place
/// only (~50° N, ruling R3): they ignore `year`, `lat` and `lon`, and keep
/// the calendar's own sun ([`sun_dir`], which differs slightly from the
/// planet's: see `tests/climate.rs`). Fields the calendar has no data for
/// are labelled stand-ins: min = max = mean air temperature, no snow,
/// [`RH_PERMILLE`].
impl planet::Climate for Climate {
    fn day(&self, year: u32, doy: u16, lat_udeg: i64, lon_udeg: i64) -> planet::Day {
        let doy32 = doy as u32 % DAYS_PER_YEAR;
        let (air, rain, global, diffuse) = match self {
            Climate::Temperate => (air_mc(doy32), RAIN_UM_PER_DAY, global_j(doy32), DIFFUSE_PERMILLE),
            Climate::Constant(d) => (d.air_mc, d.rain_um, global_j(doy32), DIFFUSE_PERMILLE),
            Climate::Planet(p) => return p.source.day(year, doy, lat_udeg, lon_udeg),
        };
        planet::Day { air_mc: air, min_mc: air, max_mc: air, global_j: global, diffuse_permille: diffuse, rain_um: rain, snow_um: 0, rel_humidity_permille: RH_PERMILLE, snow_lying_cm: 0, crust: false }
    }

    fn sun_dir(&self, doy: u16, hour_1024: i64, lat_udeg: i64) -> [i64; 3] {
        match self {
            Climate::Planet(p) => p.source.sun_dir(doy, hour_1024, lat_udeg),
            _ => sun_dir(doy as u32 % DAYS_PER_YEAR, (hour_1024 - 512).rem_euclid(1024) as usize),
        }
    }
}

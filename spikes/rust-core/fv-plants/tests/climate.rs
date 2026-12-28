//! The flora's weather through the planet's climate interface ([`fv_plants::planet::Climate`]).

use fv_plants::calendar::{self, Climate, ONE};
use fv_core::rad::Sky;
use fv_core::sim::Sim;
use fv_core::units::celsius;
use fv_core::world::World;
use fv_plants::flora::Flora;
use fv_plants::planet;

const DAYS: [u32; 8] = [0, 31, 79, 120, 172, 200, 266, 355];

/// The stand-in through the planet trait gives the calendar's numbers.
#[test]
fn trait_matches_calendar() {
    let c = Climate::Temperate;
    for doy in DAYS {
        let d = planet::Climate::day(&c, 3, doy as u16, calendar::LAT_UDEG, calendar::LON_UDEG);
        assert_eq!(d.air_mc, calendar::air_mc(doy));
        assert_eq!((d.min_mc, d.max_mc), (d.air_mc, d.air_mc));
        assert_eq!(d.rain_um, calendar::RAIN_UM_PER_DAY);
        assert_eq!(d.snow_um, 0);
        assert_eq!(d.global_j, calendar::global_j(doy));
        assert_eq!(d.diffuse_permille, calendar::DIFFUSE_PERMILLE);
        assert_eq!(calendar::Day::from(d), c.day(doy));
        assert_eq!(c.day(doy), calendar::Day { air_mc: calendar::air_mc(doy), rain_um: calendar::RAIN_UM_PER_DAY, global_j: calendar::global_j(doy), ten_day_mc: calendar::air_mc(doy) });
        // The stand-in keeps the calendar's own sun and light.
        for h in [0usize, 85, 300, 512, 939] {
            assert_eq!(planet::Climate::sun_dir(&c, doy as u16, (h as i64 + 512) % 1024, calendar::LAT_UDEG), calendar::sun_dir(doy, h));
        }
        assert_eq!(c.beams_of(0, doy), calendar::beams(doy));
    }
}

/// A flora given the stand-in back through the planet interface (boxed)
/// sees the same weather and light as the stand-in itself.
#[test]
fn boxed_planet_climate_feeds_the_flora() {
    let c = Climate::planet(Box::new(Climate::Temperate), calendar::LAT_UDEG, calendar::LON_UDEG);
    for doy in DAYS {
        assert_eq!(c.day(doy), Climate::Temperate.day(doy));
        assert_eq!(c.day_of(2, doy), Climate::Temperate.day(doy));
        assert_eq!(c.beams_of(0, doy), calendar::beams(doy));
    }
    assert_eq!(c.clone(), c);
    assert_ne!(c, Climate::Temperate);
}

fn elevation_deg(d: [i64; 3]) -> f64 {
    let n = ((d[0] * d[0] + d[1] * d[1] + d[2] * d[2]) as f64).sqrt();
    (d[2] as f64 / n).asin().to_degrees()
}

/// The planet's sun is a Q16 unit vector (±1 %) at any day, hour and latitude.
#[test]
fn planet_sun_is_unit() {
    for doy in (0..365u16).step_by(13) {
        for hour in (0..1024i64).step_by(37) {
            for lat in [-89_000_000i64, -50_000_000, 0, 23_440_000, 50_000_000, 89_900_000] {
                let d = planet::sun_dir(doy, hour, lat);
                let n = ((d[0] * d[0] + d[1] * d[1] + d[2] * d[2]) as f64).sqrt();
                assert!((n / ONE as f64 - 1.0).abs() < 0.01, "{doy} {hour} {lat}: {d:?} |{n}|");
            }
        }
    }
}

/// Noon at 50° N on the planet's solstices (days 170 and 353: March
/// equinox on day 79): 90 − 50 ± 23.44 = 63.44° and 16.56°.
#[test]
fn planet_noon_elevation_at_50n() {
    let june = elevation_deg(planet::sun_dir(170, 512, 50_000_000));
    let dec = elevation_deg(planet::sun_dir(353, 512, 50_000_000));
    assert!((june - 63.4).abs() < 0.5, "June noon {june}");
    assert!((dec - 16.6).abs() < 0.5, "December noon {dec}");
}

/// The calendar's sun against the planet's at noon, midsummer, 50° N
/// (printed with `--nocapture`). Both put the noon sun due south.
#[test]
fn sun_dir_comparison() {
    for doy in [170u32, 172, 353, 355] {
        let a = calendar::sun_dir(doy, 0);
        let b = planet::sun_dir(doy as u16, 512, 50_000_000);
        println!("day {doy} noon 50N: calendar {a:?} ({:.3}°), planet {b:?} ({:.3}°)", elevation_deg(a), elevation_deg(b));
        assert!(a[0].abs() < 50 && b[0].abs() < 50 && a[1] < 0 && b[1] < 0);
        assert!((elevation_deg(a) - elevation_deg(b)).abs() < 1.0);
    }
}

/// Trees read the default weather exactly as the calendar gives it, and a
/// real climate's days as they fall: warmth adds up day by day, and one cold
/// day in September doesn't bring the season's trend under leaf fall.
#[test]
fn a_season_is_the_climates_own_year() {
    use fv_plants::season::Season;
    let s = Season::of(&Climate::Temperate, 3);
    let mut warmth = 0;
    for d in 0..365 {
        assert_eq!((s.air_mc(d), s.trend_mc(d), s.global_j(d), s.par_j(d)), (calendar::air_mc(d), calendar::air_mc(d), calendar::global_j(d), calendar::par_j(d)));
        assert_eq!(s.degree_days(d), warmth / 1_000);
        warmth += (calendar::air_mc(d) - 5_000).max(0);
    }
    let c = Climate::planet(Box::new(Spells), calendar::LAT_UDEG, calendar::LON_UDEG);
    let s = Season::of(&c, 0);
    assert_eq!((s.air_mc(250), s.air_mc(251)), (-2_000, 15_000));
    assert!(s.trend_mc(250) > 13_000);
}

/// Mild and dry but for one downpour (day 103) and one hard night (day 250).
struct Spells;
impl planet::Climate for Spells {
    fn day(&self, _year: u32, doy: u16, _lat: i64, _lon: i64) -> planet::Day {
        planet::Day { air_mc: if doy == 250 { -2_000 } else { 15_000 }, rain_um: if doy == 103 { 21_000 } else { 0 }, global_j: 10_000_000, diffuse_permille: 500, ..Default::default() }
    }
}

/// A week's step takes the week's weather: a wet day in it counts once,
/// whichever day it is.
#[test]
fn a_weeks_step_adds_up_its_rain() {
    let c = Climate::planet(Box::new(Spells), calendar::LAT_UDEG, calendar::LON_UDEG);
    assert_eq!(c.mean_of(0, 100, 7).rain_um * 7, 21_000);
    assert_eq!(c.mean_of(0, 103, 7).rain_um * 7, 21_000);
    assert_eq!(c.mean_of(0, 104, 7).rain_um, 0);
    assert_eq!(Climate::Temperate.mean_of(0, 100, 7), Climate::Temperate.day(100), "the even drizzle is as it was");
}

/// A climate that tells where and when it was asked about.
struct Where;
impl planet::Climate for Where {
    fn day(&self, year: u32, doy: u16, lat_udeg: i64, lon_udeg: i64) -> planet::Day {
        planet::Day { air_mc: lat_udeg, rain_um: lon_udeg, snow_um: (year * 1_000 + doy as u32) as i64, ..Default::default() }
    }
}

/// The weather handed to rot is the flora's own place's, from its first day.
#[test]
fn the_floras_weather_is_its_own_places() {
    let sim = Sim::new(World::new(8, 8, 8, 1, celsius(15)), Sky::NIGHT);
    let mut f = Flora::new(&sim, 1, 300);
    f.climate = Climate::planet(Box::new(Where), 12_000_000, -7_000_000);
    let d = f.weather_on_day(100);
    assert_eq!((d.air_mc, d.rain_um, d.snow_um), (12_000_000, -7_000_000, 1_035));
}

//! The station's record as everyone reads it.

use fv_weather::{light, lyneham::*, Climate, Day, Lyneham};

fn all() -> impl Iterator<Item = Day> { (0..DAYS as u32).map(Lyneham::on) }

#[test]
fn the_record_is_the_stations() {
    // As in the Met Office's files: 1 to 3 January 1962.
    let d = |i| { let d = Lyneham::on(i); (d.rain_um + d.snow_um, d.min_mc, d.max_mc, d.snow_lying_cm, d.crust) };
    assert_eq!([d(0), d(1), d(2)], [(0, -7_400, -2_400, 8, false), (0, -7_200, -1_200, 8, false), (200, -7_600, 1_700, 8, false)]);
    // All its precipitation, to the 0.1 mm: about 707 mm a year.
    assert_eq!(all().map(|d| d.rain_um + d.snow_um).sum::<i64>(), 14_840_500);
    let mean = all().map(|d| d.air_mc).sum::<i64>() / DAYS as i64;
    eprintln!("mean {mean} m°C, snow {} mm a year, humidity {} ‰", all().map(|d| d.snow_um).sum::<i64>() / 21_000, all().map(|d| d.rel_humidity_permille).sum::<i64>() / DAYS as i64);
    assert!((9_000..=9_600).contains(&mean), "{mean}");
    // WO26's hard winter of 1962/63: 46 days with 10 cm or more.
    assert_eq!((181..546).filter(|&i| Lyneham::on(i).snow_lying_cm >= 10).count(), 46);
}

#[test]
fn it_repeats_after_21_years_and_year_and_day_agree() {
    assert_eq!(Lyneham::on(DAYS as u32 + 40), Lyneham::on(40));
    assert_eq!(Lyneham.day(3, 200, 0, 0), Lyneham::on(3 * 365 + 200));
    assert_eq!(Lyneham.day(21, 0, 50_000_000, 0), Lyneham::on(0));
}

#[test]
fn missing_readings_are_filled_between_their_neighbours_and_flagged() {
    let count = |bit: u8| (0..DAYS as u32).filter(|&i| Lyneham::filled(i) & bit != 0).count();
    assert_eq!((count(FILLED_MIN), count(FILLED_MAX), count(FILLED_SNOW), count(FILLED_SUN)), (1, 3, 3, 2));
    let mut lone = 0;
    for i in 1..DAYS as u32 - 1 {
        let (a, d, b) = (Lyneham::on(i - 1), Lyneham::on(i), Lyneham::on(i + 1));
        if [i - 1, i, i + 1].map(|k| Lyneham::filled(k) & FILLED_MIN) == [0, FILLED_MIN, 0] && d.min_mc < d.max_mc {
            assert!((d.min_mc - (a.min_mc + b.min_mc) / 2).abs() <= 1, "day {i}");
            lone += 1;
        }
        // The three lost snow depths: bare ground before and after.
        if Lyneham::filled(i) & FILLED_SNOW != 0 { assert_eq!((a.snow_lying_cm, d.snow_lying_cm, b.snow_lying_cm), (0, 0, 0)) }
    }
    assert!(lone > 0);
}

#[test]
fn every_day_makes_sense() {
    for (i, d) in all().enumerate() {
        assert!(d.min_mc <= d.air_mc && d.air_mc <= d.max_mc, "day {i}: {d:?}");
        assert!(d.rain_um >= 0 && d.snow_um >= 0 && d.rain_um.min(d.snow_um) == 0, "day {i}: {d:?}");
        assert!((200..=1_000).contains(&d.rel_humidity_permille), "day {i}: {d:?}");
        assert!(d.global_j > 0 && d.snow_lying_cm < 40);
        assert!(!d.crust || d.snow_lying_cm > 0, "day {i}: a crust on no snow");
    }
}

#[test]
fn saturation_follows_its_formula() {
    for mc in (-39_500..50_000).step_by(250) {
        let t = mc as f64 / 1_000.0;
        let want = 610_800.0 * (17.27 * t / (t + 237.3)).exp();
        assert!((saturation_mpa(mc) as f64 / want - 1.0).abs() < 2e-3, "{t} °C");
    }
}

/// Summer days with 5 mm of rain or more get under three quarters of the light of
/// the rest.
#[test]
fn wet_days_are_duller_than_dry_ones() {
    let mean = |wet: bool| { let v: Vec<i64> = (0..DAYS as u32).filter(|d| (150..240).contains(&(d % 365))).map(Lyneham::on).filter(|d| (d.rain_um >= 5_000) == wet).map(|d| d.global_j).collect(); v.iter().sum::<i64>() / v.len() as i64 };
    let (wet, dry) = (mean(true), mean(false));
    eprintln!("a wet summer day {wet} J/m², a dry one {dry}");
    assert!(wet * 4 < dry * 3, "wet days are duller than dry ones: {wet} and {dry} J/m² a summer day");
}

/// The sums as written, worked here in floating point (FAO-56's sun, Cowley's
/// light, Saluja and Muneer's share), for every day of the year and every hour of
/// sunshine.
#[test]
fn light_follows_its_formulas() {
    use std::f64::consts::PI;
    let lat = 51.503f64.to_radians();
    for doy in 0..365u32 {
        let year = 2.0 * PI * (doy + 1) as f64 / 365.0;
        let dec = 0.409 * (year - 1.39).sin();
        let (flat, tilt) = (lat.sin() * dec.sin(), lat.cos() * dec.cos());
        let ws = (-flat / tilt).acos();
        let top = 1_353.0 * 86_400.0 / PI * (1.0 + 0.033 * year.cos()) * (ws * flat + tilt * ws.sin());
        let daylight = 24.0 / PI * (((-34.0f64 / 60.0).to_radians().sin() - flat) / tilt).acos();
        let b = 0.462 + 0.072 * (0.5 - 0.5 * (2.0 * PI * (doy + 11) as f64 / 365.0).cos());
        for sun_dh in 0..=170 {
            let k = if sun_dh == 0 { 0.160 } else { 0.245 + b * (sun_dh as f64 / 10.0 / daylight).min(1.0) };
            let got = light::from_sunshine(doy, sun_dh);
            assert!((got as f64 / (k * top) - 1.0).abs() < 2e-3, "day {doy}, {sun_dh} tenths of an hour: {got} and {}", k * top);
            let sky = if k < 0.2 { 0.98 } else { 0.962 + 0.779 * k - 4.375 * k * k + 2.716 * k * k * k };
            let share = light::diffuse_permille(doy, got);
            assert!((share as f64 - 1_000.0 * sky).abs() < 2.0, "day {doy}, {sun_dh}: {share} ‰ and {sky}");
        }
    }
}

/// How bright the station's days are: by the month close to the German table the
/// growth was first judged against, and from dull to bright within one.
#[test]
fn the_months_are_as_bright_as_they_were_and_their_days_differ() {
    let june: Vec<i64> = (0..DAYS as u32).filter(|d| (151..181).contains(&(d % 365))).map(|d| Lyneham::on(d).global_j).collect();
    let (dull, bright) = (*june.iter().min().unwrap(), *june.iter().max().unwrap());
    assert!(dull * 4 < bright && bright < light::top_of_air_j(171) * 8 / 10, "{dull} to {bright}");
    let (ours, table) = (all().map(|d| d.global_j).sum::<i64>() / DAYS as i64, (0..365).map(light::global_j).sum::<i64>() / 365);
    eprintln!("June from {dull} to {bright} J/m² a day; the year's mean {ours}, the table's {table}");
    assert!((ours - table).abs() * 20 < table, "{ours} and {table} J/m² a day");
    // No sun at all: 1 January 1975.
    assert_eq!((Lyneham::sunshine_dh(13 * 365), Lyneham::on(13 * 365).diffuse_permille), (0, 980));
}

/// Every day's dew point, as the humidity uses it, is at or below saturation:
/// ERA5's, capped at the station's mean temperature that day (on 434 days: it was
/// 654 while the highs stood a day early, so a jump in this is worth a look).
#[test]
fn every_days_dew_point_is_at_or_below_saturation() {
    let mut capped = 0;
    for i in 0..DAYS as u32 {
        let d = Lyneham::on(i);
        let dew = Lyneham::dew_point_mc(i).min(d.air_mc);
        assert!(dew <= d.air_mc && d.rel_humidity_permille <= 1_000, "day {i}: {d:?}");
        assert_eq!(d.rel_humidity_permille, humidity_permille(dew, d.air_mc), "day {i}");
        if Lyneham::dew_point_mc(i) > d.air_mc { capped += 1; assert_eq!(d.rel_humidity_permille, 1_000) }
    }
    assert_eq!(capped, 434);
}

/// Each month's mean dew point is the packed ERA5 file's own, read here
/// straight from `data/dew.bin`; and two days read back from the source:
/// 1 January 1975 (24 hours from 4.60 to 7.75 °C, mean 6.01) and 1 July 1975
/// (mean 9.85).
#[test]
fn each_months_mean_dew_point_is_the_packed_eras() {
    const STARTS: [u32; 13] = [0, 31, 59, 90, 120, 151, 181, 212, 243, 273, 304, 334, 365];
    let file = std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/data/dew.bin")).unwrap();
    assert_eq!(file.len(), DAYS * 2);
    let packed = |i: u32| i16::from_le_bytes([file[2 * i as usize], file[2 * i as usize + 1]]) as i64 * 100;
    for m in 0..12 {
        let days: Vec<u32> = (0..21).flat_map(|y| (STARTS[m]..STARTS[m + 1]).map(move |d| y * 365 + d)).collect();
        let mean = |f: &dyn Fn(u32) -> i64| days.iter().map(|&d| f(d)).sum::<i64>() / days.len() as i64;
        assert_eq!(mean(&Lyneham::dew_point_mc), mean(&packed), "month {}", m + 1);
    }
    assert_eq!((Lyneham::dew_point_mc(13 * 365), Lyneham::dew_point_mc(13 * 365 + 181)), (6_000, 9_800));
    assert_eq!(Lyneham::dew_point_mc(DAYS as u32 + 5), Lyneham::dew_point_mc(5));
}

/// FNV-1a over every day of the 21 years (little-endian i64s, then the crust
/// and the filled flags), with or without the humidity, and with the station's
/// light or the monthly table's.
fn days_hash(with_humidity: bool, own_light: bool) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    let mut eat = |b: &[u8]| for &x in b { h = (h ^ x as u64).wrapping_mul(0x100_0000_01b3) };
    for i in 0..DAYS as u32 {
        let mut d = Lyneham::on(i);
        if !own_light { (d.global_j, d.diffuse_permille) = (light::global_j(i), light::DIFFUSE_PERMILLE) }
        for v in [d.air_mc, d.min_mc, d.max_mc, d.global_j, d.diffuse_permille, d.rain_um, d.snow_um, d.snow_lying_cm] { eat(&v.to_le_bytes()) }
        if with_humidity { eat(&d.rel_humidity_permille.to_le_bytes()) }
        eat(&[d.crust as u8, Lyneham::filled(i) & !FILLED_SUN]);
    }
    h
}

/// The weather everyone reads is this and no other: a change to the data or to how
/// it is read shows here.
#[test]
fn the_weather_is_the_same_as_ever() {
    eprintln!("hash {:#018x}", days_hash(true, true));
    // All but the light, as it was before the station's sunshine came in.
    assert_eq!(days_hash(false, false), 0xb2b8_b7af_b933_fbd5);
    assert_eq!(days_hash(true, false), 0x5b66_e5f0_431d_94d3);
    assert_eq!(days_hash(true, true), 0x98a7_437f_9f57_89e0);
}

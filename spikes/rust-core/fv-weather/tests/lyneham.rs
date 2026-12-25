//! The station's record as everyone reads it.

use fv_weather::{lyneham::*, Climate, Day, Lyneham};

fn all() -> impl Iterator<Item = Day> { (0..DAYS as u32).map(Lyneham::on) }

#[test]
fn the_record_is_the_stations() {
    // Checked against WO26's table: 1 to 3 January 1962.
    let d = |i| { let d = Lyneham::on(i); (d.rain_um + d.snow_um, d.min_mc, d.max_mc, d.snow_lying_cm, d.crust) };
    assert_eq!([d(0), d(1), d(2)], [(0, -7_400, -1_200, 8, false), (0, -7_200, 1_700, 8, true), (200, -7_600, 1_600, 8, true)]);
    // All its precipitation, to the 0.1 mm: about 707 mm a year.
    assert_eq!(all().map(|d| d.rain_um + d.snow_um).sum::<i64>(), 14_840_800);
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
    assert_eq!((count(FILLED_MIN), count(FILLED_MAX), count(FILLED_SNOW)), (153, 141, 3));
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

/// A known gap: sunshine comes from a table by the month, not from the
/// station, so a wet day is as bright as a dry one.
#[test]
#[should_panic(expected = "wet days are duller than dry ones")] // known-gaps/
fn wet_days_are_duller_than_dry_ones() {
    let mean = |wet: bool| { let v: Vec<i64> = (0..DAYS as u32).filter(|d| (150..240).contains(&(d % 365))).map(Lyneham::on).filter(|d| (d.rain_um >= 5_000) == wet).map(|d| d.global_j).collect(); v.iter().sum::<i64>() / v.len() as i64 };
    let (wet, dry) = (mean(true), mean(false));
    assert!(wet * 10 < dry * 9, "wet days are duller than dry ones: {wet} and {dry} J/m² a summer day");
}

/// Every day's dew point, as the humidity uses it, is at or below saturation:
/// ERA5's, capped at the station's mean temperature that day (on 654 days).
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
    assert_eq!(capped, 654);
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
/// and the filled flags), with or without the humidity.
fn days_hash(with_humidity: bool) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    let mut eat = |b: &[u8]| for &x in b { h = (h ^ x as u64).wrapping_mul(0x100_0000_01b3) };
    for i in 0..DAYS as u32 {
        let d = Lyneham::on(i);
        for v in [d.air_mc, d.min_mc, d.max_mc, d.global_j, d.diffuse_permille, d.rain_um, d.snow_um, d.snow_lying_cm] { eat(&v.to_le_bytes()) }
        if with_humidity { eat(&d.rel_humidity_permille.to_le_bytes()) }
        eat(&[d.crust as u8, Lyneham::filled(i)]);
    }
    h
}

/// The ERA5 dew point changed the humidity and nothing else: every other
/// field of every day hashes as on origin/main at d2928dd. With the humidity
/// the hash was 0x90f7_22ef_0542_d4b9 there (the old dew points, fitted by the month).
#[test]
fn only_the_humidity_moved() {
    eprintln!("hash without humidity {:#018x}, with {:#018x}", days_hash(false), days_hash(true));
    assert_eq!(days_hash(false), 0xba50_1f5f_abaa_f55f);
    assert_eq!(days_hash(true), 0x6a11_cf28_951d_f761);
}

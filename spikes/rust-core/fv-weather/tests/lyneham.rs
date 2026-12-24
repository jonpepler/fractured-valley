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

/// Each month's mean humidity is the one measured at Lyneham in 1973-1982
/// (NOAA Global Summary of the Day, station 03740), within 2 points.
#[test]
fn each_months_humidity_is_the_measured_one() {
    const MEASURED: [f64; 12] = [88.5, 87.4, 82.7, 76.7, 76.7, 76.1, 76.0, 77.2, 82.1, 87.3, 87.0, 88.8];
    const STARTS: [u32; 13] = [0, 31, 59, 90, 120, 151, 181, 212, 243, 273, 304, 334, 365];
    for m in 0..12 {
        let v: Vec<i64> = (11..21).flat_map(|y| (STARTS[m]..STARTS[m + 1]).map(move |d| y * 365 + d)).map(|d| Lyneham::on(d).rel_humidity_permille).collect();
        let got = v.iter().sum::<i64>() as f64 / v.len() as f64 / 10.0;
        eprintln!("month {}: {got:.1} %, measured {}", m + 1, MEASURED[m]);
        assert!((got - MEASURED[m]).abs() < 2.0, "month {}: {got:.1} %, measured {}", m + 1, MEASURED[m]);
    }
}

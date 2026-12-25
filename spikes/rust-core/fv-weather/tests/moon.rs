//! The moon over the station, against a full ephemeris.

use fv_weather::{lyneham::DAYS, moon, sun_dir, Moon, SHARED_DAY_0};

/// RAF Lyneham, as its record gives it.
const PLACE: (i64, i64) = (51_503_000, -1_991_000);
fn at(day: u32, h: i64) -> Moon { moon(day, h, PLACE.0, PLACE.1) }

/// Moments picked at random, eight with the moon up and four with it down: day,
/// 1/1024ths of a day, the way to the moon (Q16) and how much is lit (‰), from
/// PyEphem 4.2.1 seen from the ground with no air. Within 0.4°, under the moon's own
/// width of half a degree; and 4 ‰.
#[test]
fn it_stands_where_the_ephemeris_puts_it() {
    let known: [(u32, i64, [i64; 3], i64); 12] = [
        (679, 384, [-6968, -46426, 45728], 207),
        (959, 384, [9309, 29846, -57598], 789),
        (1278, 768, [-23735, -39818, 46327], 278),
        (1460, 640, [58561, -16772, 24173], 654),
        (2142, 512, [32394, 49352, -28460], 937),
        (2739, 384, [-60767, -23285, 7752], 729),
        (3912, 512, [34956, 33244, -44361], 909),
        (4836, 256, [-11586, -62005, 17779], 627),
        (5080, 640, [-48084, -44191, 5483], 2),
        (5322, 512, [60913, -23830, 4089], 340),
        (6105, 0, [60986, 441, 23988], 618),
        (6717, 512, [15416, 38634, -50644], 978),
    ];
    for (day, h, dir, lit) in known {
        let m = at(day, h);
        let apart = (0..3).map(|k| (m.dir[k] - dir[k]).pow(2)).sum::<i64>();
        assert!(apart < 458 * 458, "day {day}, {h}: {:?} and {dir:?}", m.dir);
        assert!((m.lit_permille - lit).abs() <= 4, "day {day}, {h}: {} and {lit} permille", m.lit_permille);
        assert_eq!(m.uw_m2 > 0, dir[2] > 0 && lit > 100, "day {day}, {h}: {}", m.uw_m2);
    }
}

/// Every moment by the hour: a unit vector, no light from under the horizon, never
/// brighter than a full moon overhead at its nearest, and 260 full moons in the 21
/// years (365-day years: the five nights of 29 February are left out).
#[test]
fn every_night_makes_sense() {
    let (mut full, mut before) = (0, [0; 2]);
    for day in 0..DAYS as u32 {
        for hour in 0..24 {
            let m = at(day, hour * 1_024 / 24);
            let long = m.dir.iter().map(|v| v * v).sum::<i64>();
            assert!((long - (1 << 32)).abs() < 1 << 19, "day {day}, {hour} h: {m:?}");
            assert!((0..=1_000).contains(&m.lit_permille) && m.uw_m2 <= 3_100 && (m.uw_m2 == 0 || m.dir[2] >= 0), "day {day}, {hour} h: {m:?}");
        }
        let lit = at(day, 512).lit_permille;
        if before[1] > 900 && before[1] >= before[0] && before[1] > lit { full += 1 }
        before = [before[1], lit];
    }
    assert_eq!(full, 260);
}

/// The shared day 0 is the sun's equinox: at noon there it stands as high as the
/// place is far from the pole.
#[test]
fn the_shared_first_day_is_the_spring_equinox() {
    assert_eq!(SHARED_DAY_0, 2_999);
    let up = sun_dir((SHARED_DAY_0 % 365) as u16, 512, PLACE.0)[2];
    assert!((up - 40_794).abs() < 50, "{up}"); // cos 51.503° in Q16
}

/// The full moon rides high in winter and low in summer, opposite the sun; more so
/// in 1969, when its tilted path (19 years to come round) added most to the sun's,
/// than in 1962 or 1978. The highest that a moon 99 % lit or more stood on any hour of
/// December and of the next June, against PyEphem's (Q16).
#[test]
fn a_winter_full_moon_stands_higher_than_a_summer_one() {
    let highest = |days: std::ops::Range<u32>| days.flat_map(|d| (0..24).map(move |h| at(d, h * 1_024 / 24))).filter(|m| m.lit_permille >= 990).map(|m| m.dir[2]).max().unwrap();
    for (year, december, june) in [(1962, 55_807, 20_993), (1969, 59_802, 11_056), (1978, 54_355, 22_638)] {
        let d = (year - 1962) * 365;
        let ours = (highest(d + 334..d + 365), highest(d + 365 + 151..d + 365 + 181));
        assert!((ours.0 - december).abs() < 458 && (ours.1 - june).abs() < 458, "{year}: {ours:?} and {december}, {june}");
    }
}

/// The same everywhere: FNV-1a over one moment a day.
#[test]
fn the_moon_is_the_same_as_ever() {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for day in 0..DAYS as u32 {
        let m = at(day, (day as i64 * 37) % 1_024);
        for v in [m.dir[0], m.dir[1], m.dir[2], m.lit_permille, m.uw_m2] { for x in v.to_le_bytes() { h = (h ^ x as u64).wrapping_mul(0x100_0000_01b3) } }
    }
    assert_eq!(h, 0x6962_2409_5928_f2d2, "{h:#018x}");
}

//! The station's hours.

use fv_weather::{lyneham::DAYS, Lyneham};
use fv_weather_hourly::*;

#[test]
fn there_is_an_hour_for_every_hour_of_the_21_years() {
    assert_eq!(HOURS, 183_960);
    let all: Vec<Hour> = (0..HOURS as u32).map(Lyneham::hour_at).collect();
    assert!(all.iter().all(|h| h.flag & MISSING == 0 && h.source() == SOURCE_ERA5 && h.height_m == 10));
    assert!(all.iter().all(|h| (0..=8).contains(&h.okta) && (0..=201).contains(&h.wind_dms)));
    assert!(all.iter().all(|h| if h.wind_dms == 0 { h.from_deg == -1 } else { h.from_deg % 10 == 0 && (0..360).contains(&h.from_deg) }));
    assert_eq!(Lyneham::hour(DAYS as u32 + 3, 5), Lyneham::hour(3, 5));
    assert_eq!(Lyneham::hour(4_745, 7), Lyneham::hour_at(4_745 * 24 + 7));
}

#[test]
fn hours_unpack_and_pack_again_to_the_same_word() {
    for i in 0..HOURS {
        let h = Lyneham::hour_at(i as u32);
        let okta = h.okta as u16;
        let dir = if h.from_deg < 0 { 0 } else { h.from_deg / 10 };
        assert_eq!(h.wind_dms as u16 * 324 + dir as u16 * 9 + okta, packed(i), "hour {i}");
    }
}

/// Read from Open-Meteo's archive API for 1975 (`models=era5`), a separate
/// copy of the same ERA5 cell: speed rounded to 0.1 m/s, direction to 10°,
/// cover to okta by the packer's rule.
#[test]
fn known_hours_are_eras() {
    let d = 13 * 365; // 1 January 1975
    // 4.92 m/s from 243°, 100 % cover
    assert_eq!(Lyneham::hour(d, 0), Hour { wind_dms: 49, from_deg: 240, okta: 8, height_m: 10, flag: SOURCE_ERA5 });
    // 4.84 m/s from 210°, 100 %
    assert_eq!(Lyneham::hour(d, 12), Hour { wind_dms: 48, from_deg: 210, okta: 8, height_m: 10, flag: SOURCE_ERA5 });
    // 16 June 1975, 16 UTC: 3.61 m/s from 256°, 38 %
    assert_eq!(Lyneham::hour(d + 166, 16), Hour { wind_dms: 36, from_deg: 260, okta: 3, height_m: 10, flag: SOURCE_ERA5 });
}

#[test]
fn no_hour_is_corrected_yet_and_the_rain_day_wraps() {
    assert!((0..HOURS as u32).all(|i| Lyneham::hour_at(i).flag & (CORRECTED | MISSING) == 0));
    assert_eq!(rain_day_hours(0)[0], (0, 9));
    assert_eq!(rain_day_hours(0)[23], (1, 8));
    assert_eq!(rain_day_hours(DAYS as u32 - 1)[23], (0, 8));
}

/// fv-weather's days are byte for byte as before: this crate changes nothing
/// there. FNV-1a over every day (each field as a little-endian i64, then the
/// crust and filled flags): a change to the station's days shows here too.
#[test]
fn lynehams_days_are_as_before() {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    let mut eat = |b: &[u8]| for &x in b { h = (h ^ x as u64).wrapping_mul(0x100_0000_01b3) };
    for i in 0..DAYS as u32 {
        let d = Lyneham::on(i);
        for v in [d.air_mc, d.min_mc, d.max_mc, d.global_j, d.diffuse_permille, d.rain_um, d.snow_um, d.rel_humidity_permille, d.snow_lying_cm] { eat(&v.to_le_bytes()) }
        eat(&[d.crust as u8, Lyneham::filled(i)]);
    }
    assert_eq!(h, 0x82bd_53e9_4867_475f);
}

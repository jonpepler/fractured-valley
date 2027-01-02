//! A day's eight 3-hour blocks.

use fv_weather::{blocks::{self, spread, Block, PER_DAY, SNOW_BELOW_MC, WARMTH}, lyneham::{self, saturation_mpa, DAYS}, sun_dir, Day, Lyneham};

const LAT: i64 = Lyneham::LAT_UDEG;

fn sum(b: &[Block; PER_DAY], f: impl Fn(&Block) -> i64) -> i64 { b.iter().map(f).sum() }

fn fnv(h: &mut u64, v: i64) { for x in v.to_le_bytes() { *h = (*h ^ x as u64).wrapping_mul(0x100_0000_01b3) } }
const FNV: u64 = 0xcbf2_9ce4_8422_2325;

/// Every day on record: water and light to the last µm and joule, none negative.
#[test]
fn the_blocks_add_up_to_the_day() {
    let (mut water, mut light) = (0, 0);
    for i in 0..DAYS as u32 {
        let (d, b) = (Lyneham::on(i), Lyneham::blocks(i));
        assert_eq!(sum(&b, |b| b.rain_um + b.snow_um), d.rain_um + d.snow_um, "day {i}");
        assert_eq!(sum(&b, |b| b.global_j), d.global_j, "day {i}");
        assert!(b.iter().all(|b| b.rain_um >= 0 && b.snow_um >= 0 && b.global_j >= 0), "day {i}: {b:?}");
        water += sum(&b, |b| b.rain_um + b.snow_um);
        light += sum(&b, |b| b.global_j);
    }
    // The station's whole record (tests/lyneham.rs).
    assert_eq!(water, 14_840_500);
    assert_eq!(light, (0..DAYS as u32).map(|i| Lyneham::on(i).global_j).sum::<i64>());
}

#[test]
fn the_temperature_stays_within_the_day_and_near_its_mean() {
    for i in 0..DAYS as u32 {
        let (d, b) = (Lyneham::on(i), Lyneham::blocks(i));
        let range = d.max_mc - d.min_mc;
        assert!(b.iter().all(|b| d.min_mc <= b.air_mc && b.air_mc <= d.max_mc), "day {i}: {b:?}");
        // 6 % of the range below halfway, to the rounding.
        let mean = sum(&b, |b| b.air_mc) / PER_DAY as i64;
        assert!((d.air_mc - mean - range * 6 / 100).abs() <= 3, "day {i}: {mean} and {}", d.air_mc);
        // Coldest before dawn (03 to 06), warmest early in the afternoon (12 to 15).
        assert!(b.iter().all(|x| b[1].air_mc <= x.air_mc && x.air_mc <= b[4].air_mc), "day {i}: {b:?}");
    }
}

/// The table is the curve's mean over each block, worked here in floating point.
#[test]
fn the_warmth_follows_its_formula() {
    use std::f64::consts::PI;
    let curve = |t: f64| 0.44 - 0.46 * (0.9 + PI * t / 12.0).sin() + 0.11 * (0.9 + PI * t / 6.0).sin();
    for (b, &w) in WARMTH.iter().enumerate() {
        let mean = (0..3_000).map(|k| curve(b as f64 * 3.0 + (k as f64 + 0.5) / 1_000.0)).sum::<f64>() / 3_000.0;
        assert_eq!(w, (mean * 10_000.0).round() as i64, "block {b}");
    }
}

#[test]
fn rain_or_snow_goes_by_the_blocks_own_temperature() {
    let (mut mixed, mut snow, mut days_rule) = (0, 0, 0);
    for i in 0..DAYS as u32 {
        let b = Lyneham::blocks(i);
        for x in &b { assert_eq!(if x.air_mc < SNOW_BELOW_MC { x.rain_um } else { x.snow_um }, 0, "day {i}: {x:?}") }
        mixed += (sum(&b, |b| b.rain_um) > 0 && sum(&b, |b| b.snow_um) > 0) as u32;
        snow += sum(&b, |b| b.snow_um);
        days_rule += Lyneham::on(i).snow_um;
    }
    eprintln!("snow {} mm a year by the block, {} by the day; {mixed} days with both", snow / 21_000, days_rule / 21_000);
    assert!(mixed > 0);
    // At the line itself it rains; a thousandth of a degree below, it snows.
    let at = |mc| blocks::of(&Day { air_mc: mc, min_mc: mc, max_mc: mc, rain_um: 5_000, ..Default::default() }, 0, LAT);
    let (over, under) = (at(SNOW_BELOW_MC), at(SNOW_BELOW_MC - 1));
    assert_eq!((sum(&over, |b| b.rain_um), sum(&over, |b| b.snow_um)), (5_000, 0));
    assert_eq!((sum(&under, |b| b.rain_um), sum(&under, |b| b.snow_um)), (0, 5_000));
    // How the day was split doesn't matter, only the sum.
    let d = Day { air_mc: 500, min_mc: -3_000, max_mc: 4_000, rain_um: 20_000, ..Default::default() };
    assert_eq!(blocks::of(&d, 9, LAT), blocks::of(&Day { rain_um: 0, snow_um: 20_000, ..d }, 9, LAT));
    let b = blocks::of(&d, 9, LAT);
    assert!(b[1].snow_um > 0 && b[4].rain_um > 0, "{b:?}");
}

#[test]
fn the_light_follows_the_sun() {
    for doy in 0..365u32 {
        let total = 10_000_000;
        let b = blocks::of(&Day { global_j: total, ..Default::default() }, doy, LAT);
        assert_eq!(sum(&b, |b| b.global_j), total);
        for k in 0..4 {
            assert!((b[k].global_j - b[7 - k].global_j).abs() <= 1, "day {doy}: noon is the middle: {b:?}");
            if k > 0 { assert!(b[k].global_j >= b[k - 1].global_j, "day {doy}: {b:?}") }
            // Dark for just as long as the sun is down the whole block.
            let (from, to) = (k as i64 * 128, k as i64 * 128 + 128);
            let up = (from..=to).filter(|&h| sun_dir(doy as u16, h, LAT)[2] > 0).count();
            if up == 0 { assert_eq!(b[k].global_j, 0, "day {doy}, block {k}") }
            if up > 16 { assert!(b[k].global_j > 0, "day {doy}, block {k}") }
        }
    }
    // 21 June: light from 03 to 21, none in the dead of night. 21 December: 09 to 15
    // has nearly all of it.
    let (june, december) = (Lyneham::blocks(171), Lyneham::blocks(354));
    assert_eq!((june[0].global_j, june[7].global_j), (0, 0));
    assert!(june[1].global_j > 0 && june[6].global_j > 0);
    assert!((december[3].global_j + december[4].global_j) * 10 > Lyneham::on(354).global_j * 9);
}

/// The block's air holds the day's vapour, or as much as it can.
#[test]
fn the_humidity_keeps_the_days_vapour() {
    for i in 0..DAYS as u32 {
        let d = Lyneham::on(i);
        let vapour = d.rel_humidity_permille * saturation_mpa(d.air_mc);
        for b in Lyneham::blocks(i) {
            assert!((1..=1_000).contains(&b.rel_humidity_permille), "day {i}: {b:?}");
            let (has, full) = (b.rel_humidity_permille * saturation_mpa(b.air_mc), saturation_mpa(b.air_mc));
            if b.rel_humidity_permille < 1_000 { assert!(has <= vapour && vapour < has + full, "day {i}: {b:?}") } else { assert!(vapour >= has) }
            assert_eq!(b.diffuse_permille, d.diffuse_permille);
        }
    }
}

#[test]
fn a_dry_day_one_drop_and_a_downpour() {
    for day in [0, 77, 7_664] {
        assert_eq!(spread(day, 0), [0; PER_DAY]);
        // The smallest amount there is falls whole, in one block.
        let drop = spread(day, 1);
        assert_eq!((drop.iter().sum::<i64>(), drop.iter().max()), (1, Some(&1)));
        // As much as anything could ask for, without overflow.
        let flood = spread(day, i64::MAX / 2);
        assert_eq!(flood.iter().map(|&v| v as i128).sum::<i128>(), (i64::MAX / 2) as i128);
        assert!(flood.iter().all(|&v| v > 0));
    }
    let dry = blocks::of(&Day { air_mc: 9_000, min_mc: 4_000, max_mc: 14_000, global_j: 1, ..Default::default() }, 100, LAT);
    assert!(dry.iter().all(|b| b.rain_um == 0 && b.snow_um == 0));
    // One joule isn't lost either.
    assert_eq!(sum(&dry, |b| b.global_j), 1);
}

/// 80° N: no sun at midwinter, no night at midsummer.
#[test]
fn a_polar_day_adds_up_too() {
    let north = 80_000_000;
    let dark = Day { air_mc: -30_000, min_mc: -34_000, max_mc: -26_000, snow_um: 300, rel_humidity_permille: 800, ..Default::default() };
    let b = blocks::of(&dark, 354, north);
    assert!(b.iter().all(|b| b.global_j == 0));
    assert_eq!(sum(&b, |b| b.snow_um), 300);
    // A little light with the sun below the horizon all day: around noon.
    let b = blocks::of(&Day { global_j: 1_001, ..dark }, 354, north);
    assert_eq!(b.map(|b| b.global_j), [0, 0, 0, 501, 500, 0, 0, 0]);
    let b = blocks::of(&Day { global_j: 20_000_000, ..dark }, 171, north);
    assert!(b.iter().all(|b| b.global_j > 1_000_000));
    assert_eq!(sum(&b, |b| b.global_j), 20_000_000);
}

#[test]
fn the_blocks_start_again_after_21_years() {
    assert_eq!(Lyneham::blocks(DAYS as u32 + 40), Lyneham::blocks(40));
    assert_eq!(Lyneham::blocks(40), blocks::of(&Lyneham::on(40), 40, LAT));
}

/// The hours of the rain as the film had them, before they moved here: worked out
/// with the film's own code and fv-core's hash.
#[test]
fn the_rain_falls_in_the_hours_it_always_did() {
    assert_eq!(spread(3_001, 7), [0, 0, 7, 0, 0, 0, 0, 0]);
    assert_eq!(spread(3_003, 12_345), [1_858, 0, 1_055, 3_294, 1_941, 2_731, 412, 1_054]);
    assert_eq!(spread(3_004, 40_000), [4_275, 2_712, 10_113, 4_624, 2_364, 4_611, 3_836, 7_465]);
    let mut h = FNV;
    for day in 0..DAYS as u32 { for total in [0, 1, 7, 1_999, 2_000, 12_345, 40_000, 87_654] { for v in spread(day, total) { fnv(&mut h, v) } } }
    assert_eq!(h, 0x9144_2dcc_211b_a6e5);
}

/// FNV-1a over every block of the 21 years, field by field (little-endian i64s):
/// every machine gets these and no others.
#[test]
fn the_blocks_are_the_same_everywhere() {
    let mut h = FNV;
    for i in 0..DAYS as u32 {
        for b in Lyneham::blocks(i) { for v in [b.air_mc, b.global_j, b.diffuse_permille, b.rain_um, b.snow_um, b.rel_humidity_permille] { fnv(&mut h, v) } }
    }
    eprintln!("hash {h:#018x}");
    assert_eq!(h, 0x72b6_b474_de5d_5d41);
}

/// The day's own split is as it was: only those who read blocks get the new rule.
#[test]
fn the_days_own_split_still_goes_by_its_mean() {
    for i in 0..DAYS as u32 {
        let d = Lyneham::on(i);
        assert_eq!(if d.air_mc < lyneham::SNOW_BELOW_MC { d.rain_um } else { d.snow_um }, 0, "day {i}");
    }
}

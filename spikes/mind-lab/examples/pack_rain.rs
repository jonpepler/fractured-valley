//! Packs `data/rain_hours.bin`, the lab's hourly rain at Lyneham (lead notes f557, s5fv): each of
//! fv-weather's measured station days (09 to 09 UTC) shared over its hours in the proportions of
//! ERA5's hourly precipitation; where ERA5 has none in the window, over the window's cloudiest
//! hours. Hundredths of a mm in each hour, as little-endian u16, for fv-weather's 7 665 days × 24
//! hours, day 0 hour 0 first.
//!
//! Usage: `cargo run --release --example pack_rain -- hourly.csv data/rain_hours.bin`, where
//! `hourly.csv` is written by fv-weather-hourly's `data/era5_hourly.py` (its `precip_um` column).
use fv_weather::{lyneham::DAYS, Lyneham};
use fv_weather_hourly::rain_day_hours;
/// A tipping-bucket gauge's least count (µm): the Met Office's tip 0.2 mm.
const MIN_UM: i64 = 200;
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let text = std::fs::read_to_string(&a[1]).expect("the hourly table");
    let n = DAYS * 24;
    let (mut era, mut okta) = (vec![0i64; n], vec![0i64; n]);
    for line in text.lines().skip(1) {
        let f: Vec<&str> = line.split(',').collect();
        let (d, h): (usize, usize) = (f[0].parse().unwrap(), f[1].parse().unwrap());
        era[d * 24 + h] = f[5].parse::<f64>().unwrap().round().max(0.0) as i64;
        okta[d * 24 + h] = f[4].parse().unwrap();
    }
    let mut out = vec![0i64; n];
    let (mut fallback, mut wet_days, mut dropped) = (0u32, 0u32, 0u64);
    for d in 0..DAYS as u32 {
        let day = Lyneham::on(d);
        let total = day.rain_um + day.snow_um; // micrometres of water in the window, rain or snow
        if total <= 0 { continue; }
        wet_days += 1;
        let hs: Vec<usize> = rain_day_hours(d).iter().map(|&(dd, h)| dd as usize * 24 + h as usize).collect();
        let mut w: Vec<i64> = hs.iter().map(|&i| era[i]).collect();
        if w.iter().sum::<i64>() <= 0 {
            fallback += 1;
            let top = hs.iter().map(|&i| okta[i]).max().unwrap();
            w = hs.iter().map(|&i| (okta[i] == top) as i64).collect();
        }
        // (ERA5 rains lightly too often: an hour it gives less than a gauge's least count, a
        // 0.2 mm tip, is dropped, its share going to the day's other hours, unless it is the last.)
        loop {
            let sum: i64 = w.iter().sum();
            let faint = (0..w.len()).filter(|&k| w[k] > 0 && total * w[k] / sum < MIN_UM).min_by_key(|&k| (w[k], k));
            match faint { Some(k) if w.iter().filter(|&&x| x > 0).count() > 1 => { w[k] = 0; dropped += 1; } _ => break }
        }
        let sum: i64 = w.iter().sum();
        // (Hundredths of a mm, the day's total kept: largest remainders get the leftover.)
        let want = (total + 5) / 10;
        let mut got: Vec<(i64, i64, usize)> = w.iter().enumerate().map(|(k, &x)| (want * x / sum, want * x % sum, k)).collect();
        let left = want - got.iter().map(|g| g.0).sum::<i64>();
        got.sort_by_key(|g| (std::cmp::Reverse(g.1), g.2));
        for g in got.iter_mut().take(left as usize) { g.0 += 1; }
        for g in got { out[hs[g.2]] += g.0; }
    }
    let bytes: Vec<u8> = out.iter().flat_map(|&x| (x.min(u16::MAX as i64) as u16).to_le_bytes()).collect();
    std::fs::write(&a[2], bytes).expect("written");
    let years = DAYS as f64 / 365.0;
    let rain_h = out.iter().filter(|&&x| x >= 10).count();
    let mut sorted: Vec<i64> = out.iter().copied().filter(|&x| x >= 10).collect(); sorted.sort();
    println!("wet hours: median {} hundredths of a mm, 90 % {}, most {}", sorted[sorted.len() / 2], sorted[sorted.len() * 9 / 10], sorted[sorted.len() - 1]);
    println!("{dropped} faint ERA5 hours dropped");
    println!("{wet_days} station days with rain, {fallback} of them dry in ERA5 (spread over the cloudiest hours)");
    println!("a year: {:.0} mm; hours of 0.1 mm or more {:.1} %; hours over 4 mm {:.1}; over 5 mm {:.1}", out.iter().sum::<i64>() as f64 / 100.0 / years, rain_h as f64 * 100.0 / n as f64, out.iter().filter(|&&x| x > 400).count() as f64 / years, out.iter().filter(|&&x| x > 500).count() as f64 / years);
}

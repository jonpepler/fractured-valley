//! What a meadow's soil gives in nitrogen, and how it holds its organic matter, on real
//! days (`tests/real_days`): beside `Rot::quiet_release`, what ground nobody tracks is
//! said to give.
//!
//!   cargo run --release -p fv-rot --example meadow_supply -- [years] [cells a side] [even]
//!
//! `even`: 6 % organic all the way down, as worlds of before 28 December 2026 are.
#[path = "../tests/real_days/mod.rs"]
mod real_days;
use real_days::*;

fn main() {
    let arg = |k: usize, or: usize| std::env::args().nth(k).and_then(|a| a.parse().ok()).unwrap_or(or);
    let organic = if std::env::args().nth(3).as_deref() == Some("even") { EVEN } else { BY_DEPTH };
    let (began, years, rot) = meadow(arg(1, 13) as u32, arg(2, 2), organic);
    println!("carbon at first, t/ha at 0-30, 30-50, 50-70, 70-100 cm: {began:.1?}");
    println!("year | nitrogen given Apr-Sep, whole year | quiet_release the same | pace of humus 0-20, 40-60 cm (10 °C and moist = 1) | summer water, ‰ of pores | carbon gained by layer, %");
    let mut was = began;
    for (k, y) in years.iter().enumerate() {
        let gain: [f64; 4] = std::array::from_fn(|l| (y.carbon[l] / was[l] - 1.0) * 100.0);
        println!("{} | {:.0} {:.0} | {:.0} {:.0} | {:.2} {:.2} | {:.0} | {gain:+.2?}", 1962 + k, y.given[0], y.given[1], y.quiet[0], y.quiet[1], y.pace[0], y.pace[1], y.summer);
        was = y.carbon;
    }
    if years.len() < 2 { return }
    let m = |of: fn(&Year) -> f64| mean(&years, 1, of);
    println!("mean after the first year: given {:.0} Apr-Sep, {:.0} a year; quiet_release {:.0}, {:.0}; pace {:.2}, {:.2}", m(|y| y.given[0]), m(|y| y.given[1]), m(|y| y.quiet[0]), m(|y| y.quiet[1]), m(|y| y.pace[0]), m(|y| y.pace[1]));
    println!("carbon at last: {:.1?}; ammonia lost {} µg", was, rot.volatilised);
}

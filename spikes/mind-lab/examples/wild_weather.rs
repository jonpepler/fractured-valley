//! Note 07: the stand-in world's weather alone (no people) over a year, by season: the region's
//! wind (mean, median, share of hours at 10 m/s and more, gale hours), and at the huts' patches
//! the wind, the air, hours of rain and of snow, and frost hours.
//! `cargo run --release --example wild_weather -- SEED [DAYS] [old]` (`old`: without `wind2`/`snow`)
use fv_mind_lab::wild::world::{Switches, World, DAY_S, MAP, TICK};

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let seed: u64 = a.get(1).and_then(|x| x.parse().ok()).unwrap_or(1);
    let days: u64 = a.get(2).and_then(|x| x.parse().ok()).unwrap_or(365);
    let old = a.get(3).is_some_and(|x| x == "old");
    let sw = Switches { wind2: !old, snow: !old, wstats: true, fire: false, ..Switches::default() };
    let mut w = World::build(seed, sw, MAP);
    let per = 91;
    println!("| days | region wind mean m/s | median | hours ≥10 m/s % | gale hours (≥17 m/s) | wind at huts m/s | air at huts °C | rain h / snow h a hut | frost h a hut |\n|---|---|---|---|---|---|---|---|---|");
    let mut prev = w.ext4.clone();
    let nv = w.huts.len() as f64;
    for d in 1..=days {
        let ticks = DAY_S / TICK;
        for _ in 0..ticks { let mut dos = vec![]; w.step(&mut dos, &mut |_, _| None); }
        if d % per == 0 || d == days {
            let x = &w.ext4;
            let h: Vec<u32> = x.wind_hist.iter().zip(prev.wind_hist.iter()).map(|(a, b)| a - b).collect();
            let n: u32 = h.iter().sum();
            let mean = h.iter().enumerate().map(|(k, &c)| (k as f64 + 0.5) * c as f64).sum::<f64>() / n.max(1) as f64;
            let mut acc = 0; let mut med = 0; for (k, &c) in h.iter().enumerate() { acc += c; if acc * 2 >= n { med = k; break; } }
            let strong = h.iter().skip(10).sum::<u32>() as f64 * 100.0 / n.max(1) as f64;
            let hn = (x.hut_n - prev.hut_n).max(1) as f64;
            println!("| {}–{} | {:.1} | {} | {:.0} | {} | {:.1} | {:.1} | {:.0} / {:.0} | {:.0} |", d - (d - 1) % per, d, mean, med, strong, x.gale_h - prev.gale_h,
                (x.hut_wind - prev.hut_wind) as f64 / hn / 10.0, (x.hut_temp - prev.hut_temp) as f64 / hn / 10.0, (x.rain_h - prev.rain_h) as f64 / nv, (x.snow_h - prev.snow_h) as f64 / nv, (x.frost_h - prev.frost_h) as f64 / nv);
            prev = x.clone();
        }
    }
}

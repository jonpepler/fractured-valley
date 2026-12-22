//! Roe deer home ranges through a year (WO26 range check): the perf valley with patch foraging
//! (`off` turns it off), hourly fixes, and at every 30 days the median 95 % MCP and kernel of the
//! roe deer alive since the start (from day 0, and over the last 30 days only), roe condition and
//! share of ticks feeding over those 30 days, and the other species' counts, condition and deaths.
use fv_wildlife::body::Intent;
use fv_wildlife::brain::MindBrain;
use fv_wildlife::measure::{kde95_area, mcp95_area};
use fv_wildlife::sim::Sim;
use fv_wildlife::species::*;
use fv_wildlife::units::*;
use std::collections::BTreeMap;
fn med(mut v: Vec<f64>) -> f64 { v.sort_by(|a, b| a.partial_cmp(b).unwrap()); if v.is_empty() { f64::NAN } else { v[v.len() / 2] } }
fn main() {
    let args: Vec<String> = std::env::args().collect();
    let days: u32 = args.get(1).and_then(|s| s.parse().ok()).unwrap_or(365);
    let seed: u64 = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(1);
    let size = 125;
    let mut s = Sim::new(seed, size, size);
    let (w, h) = (s.valley.width_cm(), s.valley.height_cm());
    let km2 = (size as i64 * 8).pow(2) / 1_000_000;
    let mut k = 0u64;
    for (sp, per_km2) in [(ROE_I, 10i64), (HARE_I, 15), (FOX_I, 1), (TIT_I, 40)] {
        for j in 0..(per_km2 * km2).max(2) {
            k += 1;
            let x = (fv_mind_lab::rng::hash(seed, k, 1, 0xf0) % w as u64) as i32; let y = (fv_mind_lab::rng::hash(seed, k, 2, 0xf0) % h as u64) as i32;
            s.place(sp, j % 2 == 0, ALL[sp as usize].mature_d + 100, x, y);
        }
    }
    s.close_books();
    s.sw.patch_foraging = !args.iter().any(|a| a == "off");
    let mut b = MindBrain::new();
    b.adopt(&s);
    let founders: Vec<u32> = s.animals.iter().filter(|a| a.sp == ROE_I).map(|a| a.id).collect();
    let mut fixes: BTreeMap<u32, Vec<(i32, i32)>> = BTreeMap::new();
    let (mut feed, mut all) = (0u64, 0u64);
    for d in 0..days {
        for _ in 0..DAY {
            s.step(&mut b);
            let hourly = s.tick % (DAY / 24) == 0;
            for a in s.animals.iter().filter(|a| a.sp == ROE_I) {
                all += 1; if matches!(a.intent, Intent::Forage { .. }) { feed += 1; }
                if hourly && founders.contains(&a.id) { fixes.entry(a.id).or_default().push((a.x, a.y)); }
            }
        }
        if (d + 1) % 30 == 0 || d + 1 == days {
            let alive: Vec<u32> = s.animals.iter().filter(|a| a.sp == ROE_I).map(|a| a.id).collect();
            let (mut m0, mut k0, mut m30, mut k30) = (vec![], vec![], vec![], vec![]);
            for (id, f) in &fixes {
                if !alive.contains(id) { continue; }
                m0.push(mcp95_area(f) / 1e8); k0.push(kde95_area(f) / 1e8);
                let l = &f[f.len().saturating_sub(30 * 24)..];
                m30.push(mcp95_area(l) / 1e8); k30.push(kde95_area(l) / 1e8);
            }
            let mut line = format!("day {:3}: roe range from day 0 MCP {:5.1} ha kernel {:5.1} ha | last 30 d MCP {:5.1} kernel {:5.1} | roe feeding {:4.1}% |",
                d + 1, med(m0), med(k0), med(m30), med(k30), feed as f64 * 100.0 / all.max(1) as f64);
            for sp in 0..4u8 {
                let v: Vec<_> = s.animals.iter().filter(|a| a.sp == sp).collect();
                let c = if v.is_empty() { 0 } else { v.iter().map(|a| a.condition()).sum::<i64>() / v.len() as i64 };
                line += &format!(" {}:{} c{}", &ALL[sp as usize].name[..3], v.len(), c);
            }
            println!("{line} | births {:?} deaths [hunger, age, killed, left] {:?}", s.stats.births, s.stats.deaths);
            feed = 0; all = 0;
        }
    }
    println!("state hash {:016x}", s.state_hash());
}

//! Diagnosis (WO26): why great tits never sleep and forage while full.
//! `diag_tit DAYS [TRACE_TICKS]`: run DAYS, tallying per hour of day each tit's intent and the
//! head of `mind.last.why` at thinks; then trace the first tit tick by tick for TRACE_TICKS.
use fv_wildlife::body::Intent;
use fv_wildlife::brain::MindBrain;
use fv_wildlife::sim::{Sim, EPOCH};
use fv_wildlife::species::*;
use fv_wildlife::units::*;
use std::collections::BTreeMap;

pub fn setup(seed: u64, size: i32) -> (Sim, MindBrain) {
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
    let mut b = MindBrain::new();
    b.adopt(&s);
    (s, b)
}

fn head(w: &str) -> String { w.split(|c: char| c == '(' || c.is_ascii_digit() || c == ',' || c == ':').next().unwrap_or("").trim().to_string() }

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let days: u32 = a.get(1).and_then(|s| s.parse().ok()).unwrap_or(30);
    let trace: u32 = a.get(2).and_then(|s| s.parse().ok()).unwrap_or(0);
    let (mut s, mut b) = setup(1, 125);
    // hour -> [ticks, sleep, forage, walk, rest/alert]
    let mut by_h = [[0u64; 5]; 24];
    let mut whys: BTreeMap<(u32, String), u64> = Default::default();
    let mut gotsum = [0i64; 24];
    let mut gut_pm = [0i64; 24];
    let mut fat_pm = [0i64; 24];
    let mut hung = [0i64; 24];
    let mut fatig = [0i64; 24];
    let start_tally = days.saturating_sub(10) * DAY;
    for t in 0..days * DAY {
        let pre: Vec<(u32, i64)> = s.animals.iter().filter(|x| x.sp == TIT_I).map(|x| (x.id, x.gut.total())).collect();
        let thinks0 = b.thinks;
        let _ = thinks0;
        let last_think: Vec<(u32, Option<u32>)> = b.minds.iter().map(|w| (w.id, w.mind.last_think)).collect();
        s.step(&mut b);
        if t < start_tally { continue; }
        let hour = ((s.tick - 1 - EPOCH) % DAY) * 24 / DAY;
        let h = hour as usize;
        for x in s.animals.iter().filter(|x| x.sp == TIT_I) {
            let r = &mut by_h[h];
            r[0] += 1;
            match x.intent { Intent::Sleep => r[1] += 1, Intent::Forage { .. } => r[2] += 1, Intent::Walk { .. } | Intent::Flee { .. } => r[3] += 1, _ => r[4] += 1 }
            if let Some(&(_, g0)) = pre.iter().find(|p| p.0 == x.id) { gotsum[h] += x.gut.total() - g0; }
            let sp = x.species();
            gut_pm[h] += x.gut.total() * 1000 / sp.gut_mg;
            fat_pm[h] += x.condition();
            if let Ok(k) = b.minds.binary_search_by_key(&x.id, |w| w.id) {
                let w = &b.minds[k];
                hung[h] += w.mind.mods.hunger as i64; fatig[h] += w.mind.mods.fatigue as i64;
                let lt0 = last_think.iter().find(|p| p.0 == x.id).and_then(|p| p.1);
                if w.mind.last_think != lt0 { *whys.entry((hour, head(&w.mind.last.why))).or_default() += 1; }
            }
        }
    }
    println!("last 10 days, tits by hour: ticks sleep% forage% walk% rest%  | mean gut‰ cond‰ mind.hunger mind.fatigue  net gut change/tick");
    for h in 0..24 {
        let r = by_h[h]; let n = r[0].max(1) as f64;
        println!("h{h:02} {:7} {:5.1} {:5.1} {:5.1} {:5.1} | gut {:4} cond {:4} hunger {:4} fatigue {:4} dgut {:6.2}", r[0], r[1] as f64 * 100.0 / n, r[2] as f64 * 100.0 / n, r[3] as f64 * 100.0 / n, r[4] as f64 * 100.0 / n,
            gut_pm[h] / r[0].max(1) as i64, fat_pm[h] / r[0].max(1) as i64, hung[h] / r[0].max(1) as i64, fatig[h] / r[0].max(1) as i64, gotsum[h] as f64 / n);
    }
    println!("think reasons (hour, why-head): count");
    let mut hh: BTreeMap<String, u64> = Default::default();
    for ((_, w), c) in &whys { *hh.entry(w.clone()).or_default() += c; }
    let mut v: Vec<_> = hh.into_iter().collect(); v.sort_by_key(|x| std::cmp::Reverse(x.1));
    for (w, c) in v.iter().take(15) { println!("  {c:7} {w}"); }
    println!("night (h22-h03) think reasons:");
    let mut nn: BTreeMap<String, u64> = Default::default();
    for ((h, w), c) in &whys { if *h >= 22 || *h < 4 { *nn.entry(w.clone()).or_default() += c; } }
    let mut v: Vec<_> = nn.into_iter().collect(); v.sort_by_key(|x| std::cmp::Reverse(x.1));
    for (w, c) in v.iter().take(12) { println!("  {c:7} {w}"); }
    if trace > 0 {
        let id = a.get(3).and_then(|s| s.parse().ok()).unwrap_or_else(|| s.animals.iter().find(|x| x.sp == TIT_I).unwrap().id);
        { let w = b.minds.iter().find(|w| w.id == id).unwrap(); println!("places {:?}", (0..w.mind.place_nodes.len()).map(|i| (w.mind.name(w.mind.place_nodes[i]), w.mind.place_xy(i))).collect::<Vec<_>>()); }
        for _ in 0..trace {
            let lt0 = b.minds.iter().find(|w| w.id == id).and_then(|w| w.mind.last_think);
            let g0 = s.index_of(id).map(|i| s.animals[i].gut.total()).unwrap_or(0);
            s.step(&mut b);
            let Some(i) = s.index_of(id) else { println!("dead"); break };
            let x = &s.animals[i];
            let w = b.minds.iter().find(|w| w.id == id).unwrap();
            let hour = ((s.tick - 1 - EPOCH) % DAY) as f64 * 24.0 / DAY as f64;
            let t_ = s.valley.tile_at(x.x, x.y);
            let thought = w.mind.last_think != lt0;
            println!("h{hour:5.2} ({},{}) cont {:?} {} gut {:4} (+{:3}) fat {:4} hunger {:4} fatigue {:4} sated {} nap {} {:?} tile {:?} ins {} seed {} | {}",
                x.x, x.y, w.mind.cont, if thought { "T" } else { " " }, x.gut.total(), x.gut.total() - g0, x.fat, w.mind.mods.hunger, w.mind.mods.fatigue, w.sated, w.mind.napping, x.intent, t_.hab, t_.insects, t_.veg[4],
                if thought { format!("{} | seen {:?}", w.mind.last.why, w.mind.last.percepts.iter().map(|p| (p.kind, p.x, p.y)).collect::<Vec<_>>()) } else { String::new() });
        }
    }
}

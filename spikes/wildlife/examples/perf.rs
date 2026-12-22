//! Cost and outcomes of a valley with minds over N days (perf work): wall time per day, thinks,
//! and per species counts, mean condition, share of ticks asleep, births, deaths, kills.
use fv_wildlife::body::Intent;
use fv_wildlife::brain::MindBrain;
use fv_wildlife::sim::Sim;
use fv_wildlife::species::*;
use fv_wildlife::units::*;
use std::time::Instant;
fn main() {
    let args: Vec<String> = std::env::args().collect();
    let days: u32 = args.get(1).and_then(|s| s.parse().ok()).unwrap_or(30);
    let size: i32 = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(125);
    let seed: u64 = args.get(3).and_then(|s| s.parse().ok()).unwrap_or(1);
    let every: u32 = args.get(4).and_then(|s| s.parse().ok()).unwrap_or(5);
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
    // Flags after the numbers: `bounded` (home range), `foraging` (`Switches::patch_foraging`).
    b.bounded = args.iter().skip(5).any(|s| s == "bounded");
    s.sw.patch_foraging = args.iter().skip(5).any(|s| s == "foraging");
    b.adopt(&s);
    let mut step_s = 0f64;
    // Per species: animal-ticks, asleep, eating, moving (walk/flee/chase).
    let mut tally = [[0u64; 4]; 4];
    // Sleep bouts per species: count and total ticks (ended bouts), and the longest.
    let mut bouts = [[0u64; 3]; 4];
    let mut lay: std::collections::BTreeMap<u32, u32> = Default::default();
    // Real travel from positions each tick (cm per species: all, and while fleeing or chasing), and
    // hourly fixes per animal for its 95 % home range over the run (`measure`).
    let mut walked = [[0i64; 2]; 4];
    let mut pos: std::collections::BTreeMap<u32, (i32, i32, u8)> = Default::default();
    let mut fixes: std::collections::BTreeMap<u32, Vec<(i32, i32)>> = Default::default();
    let mut ticks_of = [0u64; 4];
    for d in 0..days {
        let t = Instant::now();
        for _ in 0..DAY {
            let t1 = Instant::now();
            s.step(&mut b);
            step_s += t1.elapsed().as_secs_f64();
            let hourly = s.tick % (DAY / 24) == 0;
            for a in &s.animals {
                if let Some(&(x, y, _)) = pos.get(&a.id) {
                    let d = isqrt(((a.x - x) as i64).pow(2) + ((a.y - y) as i64).pow(2));
                    walked[a.sp as usize][0] += d;
                    if matches!(a.intent, Intent::Flee { .. } | Intent::Chase { .. }) { walked[a.sp as usize][1] += d; }
                }
                pos.insert(a.id, (a.x, a.y, a.sp));
                ticks_of[a.sp as usize] += 1;
                if hourly { fixes.entry(a.id).or_default().push((a.x, a.y)); }
                let r = &mut tally[a.sp as usize];
                r[0] += 1;
                let sl = matches!(a.intent, Intent::Sleep);
                match (sl, lay.get(&a.id).copied()) {
                    (true, None) => { lay.insert(a.id, s.tick); }
                    (false, Some(t)) => { lay.remove(&a.id); let n = (s.tick - t) as u64; let bb = &mut bouts[a.sp as usize]; bb[0] += 1; bb[1] += n; bb[2] = bb[2].max(n); }
                    _ => {}
                }
                match a.intent { Intent::Sleep => r[1] += 1, Intent::Forage { .. } => r[2] += 1, Intent::Walk { .. } | Intent::Flee { .. } | Intent::Chase { .. } => r[3] += 1, _ => {} }
            }
        }
        if (d + 1) % every == 0 || d + 1 == days {
            let mut line = format!("day {:3} {:6.3}s/day:", d + 1, t.elapsed().as_secs_f64());
            for sp in 0..4u8 {
                let v: Vec<_> = s.animals.iter().filter(|a| a.sp == sp).collect();
                let c = if v.is_empty() { 0 } else { v.iter().map(|a| a.condition()).sum::<i64>() / v.len() as i64 };
                line += &format!(" {}:{} c{}", &ALL[sp as usize].name[..3], v.len(), c);
            }
            let n = b.minds.len().max(1);
            let eps: usize = b.minds.iter().map(|m| m.mind.episodes.len()).sum::<usize>() / n;
            let bl: i64 = b.minds.iter().map(|m| m.mind.backlog()).sum::<i64>() / n as i64;
            line += &format!(" | episodes/mind {eps} backlog {bl} nights {}", b.nights);
            println!("{line} | thinks {} idles {} | births {:?} deaths [hunger, age, killed, left] {:?} kills {:?}", b.thinks, b.idles, s.stats.births, s.stats.deaths, s.stats.kills);
        }
    }
    let decides = (b.thinks + b.idles).max(1);
    println!("steps {step_s:.2}s over {days} days = {:.3}s/day; {:.0} ns/animal-tick; thinks {:.1}% of animal-ticks; state hash {:016x}",
        step_s / days as f64, step_s * 1e9 / decides as f64, b.thinks as f64 * 100.0 / decides as f64, s.state_hash());
    for sp in 0..4 { let r = tally[sp]; let n = r[0].max(1) as f64;
        let bb = bouts[sp];
        println!("  {:10} asleep {:4.1}%  foraging {:4.1}%  moving {:4.1}%  | sleeps ended {} mean {:.1} h longest {:.1} h", ALL[sp].name, r[1] as f64 * 100.0 / n, r[2] as f64 * 100.0 / n, r[3] as f64 * 100.0 / n,
            bb[0], bb[1] as f64 / bb[0].max(1) as f64 / 240.0, bb[2] as f64 / 240.0); }
    // Travel per animal-day and 95 % home ranges (animals with at least 10 days of fixes; ha).
    let alive: std::collections::BTreeMap<u32, u8> = s.animals.iter().map(|a| (a.id, a.sp)).collect();
    for sp in 0..4u8 {
        let ad = ticks_of[sp as usize] as f64 / DAY as f64;
        let mut mcp = vec![]; let mut kde = vec![];
        for (id, f) in &fixes { if alive.get(id) == Some(&sp) && f.len() >= 240 { mcp.push(fv_wildlife::measure::mcp95_area(f) / 1e8); kde.push(fv_wildlife::measure::kde95_area(f) / 1e8); } }
        let med = |v: &mut Vec<f64>| { v.sort_by(|a, b| a.partial_cmp(b).unwrap()); if v.is_empty() { f64::NAN } else { v[v.len() / 2] } };
        println!("  {:10} travel {:5.0} m/animal-day (fleeing or chasing {:4.0}) | 95% home range over the run, median of {}: MCP {:.1} ha, kernel {:.1} ha",
            ALL[sp as usize].name, walked[sp as usize][0] as f64 / 100.0 / ad.max(1e-9), walked[sp as usize][1] as f64 / 100.0 / ad.max(1e-9), mcp.len(), med(&mut mcp), med(&mut kde));
    }
}

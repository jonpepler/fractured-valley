//! The measures of a stand-in run, from one of its checkpoints, as Markdown tables.
//! `cargo run --release --example wild_report -- runs/wild-1/ck-000090.bin [wall-seconds]`
use fv_mind_lab::wild::save::load;
use fv_mind_lab::wild::sim::{NEEDS, Sim};
use fv_mind_lab::wild::world::{Cause, What};

fn q(v: &mut [f64], p: usize) -> f64 { if v.is_empty() { return 0.0; } v.sort_by(|a, b| a.partial_cmp(b).unwrap()); v[(v.len() - 1) * p / 100] }

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let b = std::fs::read(&a[0]).expect("a checkpoint");
    let s: Sim = load(&b).unwrap_or_else(|e| panic!("{e}")).sim;
    let wall: Option<f64> = a.get(1).and_then(|x| x.parse().ok());
    let days = s.day() as f64;
    let n = s.folk.len();
    let alive_days: Vec<f64> = s.w.bodies.iter().map(|b| b.died.map_or(days, |d| (d.0 as f64 - 0.25).max(0.0).min(days))).collect();
    let pd: f64 = alive_days.iter().sum();
    let py = pd / 365.0;
    println!("**{}**, seed {}, {} days, {} people in {} villages ({} wanderers), {:.0} person-days lived ({:.1} person-years)\n", s.spec.mode, s.spec.seed, days, n, s.w.huts.len(), s.w.bodies.iter().filter(|b| b.wanderer).count(), pd, py);
    // Places in play.
    println!("| need | places used a person (median, 10th–90th) | used 3+ times | share of uses at the person's top place | per person-year (median, scaled by days lived) |\n|---|---|---|---|---|");
    for need in 0..4u8 {
        let (mut d, mut d3, mut top, mut per) = (vec![], vec![], vec![], vec![]);
        for i in 0..n {
            let u: Vec<u32> = s.meas.uses[i].iter().filter(|x| x.0 == need).map(|x| x.2).collect();
            if alive_days[i] < 1.0 { continue; }
            d.push(u.len() as f64); d3.push(u.iter().filter(|&&c| c >= 3).count() as f64);
            let tot: u32 = u.iter().sum();
            if tot > 0 { top.push(*u.iter().max().unwrap() as f64 / tot as f64); }
            per.push(u.len() as f64 * 365.0 / alive_days[i].max(1.0));
        }
        let (m, lo, hi) = (q(&mut d.clone(), 50), q(&mut d.clone(), 10), q(&mut d, 90));
        println!("| {} | {:.0} ({:.0}–{:.0}) | {:.1} | {:.0}% | {:.0} |", NEEDS[need as usize], m, lo, hi, d3.iter().sum::<f64>() / d3.len().max(1) as f64, q(&mut top, 50) * 100.0, q(&mut per, 50));
    }
    let m = &s.meas;
    let sum = |v: &[u32]| v.iter().map(|&x| x as f64).sum::<f64>();
    let mut deaths = [0usize; 5];
    for b in &s.w.bodies { if let Some((_, c)) = b.died { deaths[match c { Cause::Cold => 0, Cause::Hunger => 1, Cause::Thirst => 2, Cause::Fire => 3, Cause::Predator => 4 }] += 1; } }
    let thinks: u64 = s.folk.iter().map(|v| v.mental.stats.thinks).sum();
    let reflex: u64 = s.folk.iter().map(|v| v.mental.stats.reflexes).sum();
    let woken: Vec<u64> = (0..8).map(|k| s.folk.iter().map(|v| v.mental.stats.woken_by[k]).sum()).collect();
    println!("\n| measure | total | per person-day lived |\n|---|---|---|");
    for (k, v) in [("meals (eating bouts)", sum(&m.meals)), ("mouthfuls", sum(&m.bites)), ("drinks", sum(&m.drinks)), ("hours warmed at a fire", sum(&m.warm) / 15.0), ("trips into another village", sum(&m.trips)),
        ("person-days with a stranger in view", sum(&m.stranger_days)), ("days with fire heat felt (≥ 1 kW/m²)", sum(&m.fire_days)), ("days with a predator in view", sum(&m.pred_days)), ("days with the core below 35.5 °C", sum(&m.cold_days)),
        ("flights the mind chose", sum(&m.flee_mind)), ("reflex flights (danger channel)", reflex as f64), ("wood fed to fires (kg)", m.fed_g.iter().sum::<i64>() as f64 / 1000.0), ("fires lit / failed", sum(&m.lit)), ("mind thinks", thinks as f64)] {
        println!("| {k} | {:.0} | {:.3} |", v, v / pd.max(1.0));
    }
    println!("| strangers met (distinct pairs) | {} | |", m.met.len());
    println!("\ndeaths: cold {}, hunger {}, thirst {}, fire {}, predator {} (of {n}); alive {}", deaths[0], deaths[1], deaths[2], deaths[3], deaths[4], s.w.bodies.iter().filter(|b| b.alive).count());
    let mut dd: Vec<u32> = s.w.bodies.iter().filter_map(|b| b.died.map(|d| d.0)).collect(); dd.sort();
    if !dd.is_empty() { println!("death days: median {} (first {}, last {})", dd[dd.len() / 2], dd[0], dd[dd.len() - 1]); }
    let st = &s.w.stats;
    println!("world: fires started {} (lightning {}, escaped hearths {}), ember jumps {}, patches burnt {}, predator attacks {}, game killed {} (by people {}), cold snaps {}, hearths lit now {}", st.fires_started, st.lightning, st.escaped_hearths, st.spotting, st.patches_burnt, st.attacks, st.kills_game, st.hunts_hit, st.snaps,
        s.w.places.iter().filter(|p| matches!(p.what, What::Hearth(_)) && p.lit).count());
    println!("woken by (events): seen {} heard {} need {} light {} done {} reflex {} gap {} mind {}", woken[0], woken[1], woken[2], woken[3], woken[4], woken[5], woken[6], woken[7]);
    let (e, w) = s.w.gaps();
    println!("books: energy gap {e} J, water gap {w} ml; checkpoint {} bytes ({} a person)", b.len(), b.len() / n);
    if let Some(wall) = wall { println!("cost: {wall:.0} s wall for {:.1} person-years: {:.1} s a person-year", py, wall / py.max(1e-9)); }
}

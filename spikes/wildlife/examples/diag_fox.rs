//! Diagnosis (WO26): what foxes eat and how their chases go. `diag_fox DAYS [VERBOSE_CHASES]`.
//! Per fox tick: intent tally; mg into the gut by food (voles, insects, seed, carrion, kills
//! eaten as carrion); every chase: prey species and state at the start, distances, length, and
//! how it ended (caught, prey gone, the fox's mind changed, and its why).
use fv_wildlife::body::{Food, Intent};
use fv_wildlife::brain::MindBrain;
use fv_wildlife::sim::{Sim, EPOCH};
use fv_wildlife::species::*;
use fv_wildlife::units::*;
use std::collections::BTreeMap;

struct Chase { fox: u32, prey: u32, psp: u8, pstate: String, d0: i64, dmin: i64, t0: u32, why0: String }

fn st(i: &Intent) -> String { format!("{:?}", i).split(|c: char| c == ' ' || c == '{').next().unwrap().to_string() }

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let days: u32 = a.get(1).and_then(|s| s.parse().ok()).unwrap_or(30);
    let verbose: usize = a.get(2).and_then(|s| s.parse().ok()).unwrap_or(20);
    let seed = 1u64; let size = 125;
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
    let mut intents: BTreeMap<String, u64> = Default::default();
    let mut diet: BTreeMap<String, i64> = Default::default();
    let mut whys: BTreeMap<String, u64> = Default::default();
    let mut open: Vec<Chase> = vec![];
    let mut ends: BTreeMap<String, u64> = Default::default();
    let mut by_prey: BTreeMap<(u8, String), (u64, u64)> = Default::default();
    let mut shown = 0usize;
    let mut seen_prey: BTreeMap<u16, u64> = Default::default();
    let mut fox_ticks = 0u64;
    let mut killed_log: Vec<String> = vec![];
    let mut hunger_sum = 0i64;
    let mut cond_sum = 0i64;
    for _ in 0..days * DAY {
        let pre: Vec<(u32, i64)> = s.animals.iter().filter(|x| x.sp == FOX_I).map(|x| (x.id, x.gut.total())).collect();
        let lt: Vec<(u32, Option<u32>)> = b.minds.iter().filter(|w| pre.iter().any(|p| p.0 == w.id)).map(|w| (w.id, w.mind.last_think)).collect();
        let kills0 = s.stats.kills[FOX_I as usize];
        let prey_before: Vec<(u32, u8, u32, String, i64)> = s.animals.iter().filter(|x| x.sp != FOX_I).map(|x| (x.id, x.sp, x.age_d(s.tick), st(&x.intent), x.live_g())).collect();
        let ob0 = b.obits.len();
        s.step(&mut b);
        for o in &b.obits[ob0..] {
            if o.1 == fv_wildlife::sim::Cause::Killed {
                if let Some(p) = prey_before.iter().find(|p| p.0 == o.0) { killed_log.push(format!("{} id {} age {} d, {} g, was {}", ALL[p.1 as usize].name, p.0, p.2, p.4, p.3)); }
            }
        }
        let caught = s.stats.kills[FOX_I as usize] - kills0;
        for &(id, g0) in &pre {
            let Some(i) = s.index_of(id) else {
                open.retain(|c| { if c.fox == id { *ends.entry("fox died".into()).or_default() += 1; false } else { true } });
                continue;
            };
            let f = &s.animals[i];
            fox_ticks += 1;
            cond_sum += f.condition();
            *intents.entry(st(&f.intent)).or_default() += 1;
            let got = f.gut.total() - g0;
            if let Intent::Forage { food, .. } = f.intent {
                let key = match food { Food::Voles => "voles".to_string(), Food::Insects => "insects".into(), Food::Worms => "worms".into(), Food::Tissue(t) => format!("plant{t}"), Food::Carcass(_) => "carcass".into(), Food::Rabbits => "rabbits".into(), Food::Cache(_) => "cache".into() };
                if got > 0 { *diet.entry(key.clone()).or_default() += got; }
                *diet.entry(format!("ticks foraging {key}")).or_default() += 1;
                if got <= 0 { *diet.entry(format!("ticks foraging {key} with nothing got")).or_default() += 1; }
            }
            let wd = b.minds.iter().find(|w| w.id == id).unwrap();
            hunger_sum += wd.mind.mods.hunger as i64;
            let thought = lt.iter().find(|p| p.0 == id).map(|p| p.1) != Some(wd.mind.last_think);
            if thought { let k: String = wd.mind.last.why.split(|c: char| c == '(' || c.is_ascii_digit() || c == ':').next().unwrap_or("").trim().to_string(); *whys.entry(k).or_default() += 1; }
            for p in &wd.mind.last.percepts { if p.kind < 4 && thought { *seen_prey.entry(p.kind).or_default() += 1; } }
            // Chases.
            let chasing = if let Intent::Chase { target } = f.intent { Some(target) } else { None };
            let cur = open.iter().position(|c| c.fox == id);
            if let Some(ci) = cur {
                let c = &mut open[ci];
                let still = chasing == Some(c.prey);
                let prey_i = s.index_of(c.prey);
                if let Some(pi) = prey_i { c.dmin = c.dmin.min(dist(f.x, f.y, s.animals[pi].x, s.animals[pi].y)); }
                if !still {
                    let c = open.remove(ci);
                    let why = if prey_i.is_none() { if caught > 0 { "caught".to_string() } else { "prey gone (died/other)".into() } } else { format!("fox switched to {} ({})", st(&f.intent), wd.mind.last.why.split('(').next().unwrap_or("").trim()) };
                    let dend = prey_i.map(|pi| dist(f.x, f.y, s.animals[pi].x, s.animals[pi].y)).unwrap_or(0);
                    let key = if why.starts_with("fox switched") { why.split(" (").next().unwrap().to_string() } else { why.clone() };
                    *ends.entry(key.clone()).or_default() += 1;
                    let e = by_prey.entry((c.psp, c.pstate.clone())).or_default(); e.0 += 1; if why == "caught" { e.1 += 1; }
                    if shown < verbose {
                        shown += 1;
                        let day = (s.tick - EPOCH) / DAY; let hr = (s.tick - EPOCH) % DAY * 24 / DAY;
                        println!("chase d{day} h{hr}: fox {} -> {} {} (was {}), start {:.0} m, closest {:.0} m, end {:.0} m, {} ticks; start why: {} | end: {}",
                            c.fox, ALL[c.psp as usize].name, c.prey, c.pstate, c.d0 as f64 / 100.0, c.dmin as f64 / 100.0, dend as f64 / 100.0, s.tick - c.t0, c.why0, why);
                    }
                }
            }
            if let Some(t) = chasing {
                if !open.iter().any(|c| c.fox == id) {
                    if let Some(pi) = s.index_of(t) {
                        let p = &s.animals[pi];
                        let d = dist(f.x, f.y, p.x, p.y);
                        open.push(Chase { fox: id, prey: t, psp: p.sp, pstate: st(&p.intent), d0: d, dmin: d, t0: s.tick, why0: wd.mind.last.why.clone() });
                    }
                }
            }
        }
    }
    let n = fox_ticks.max(1) as f64;
    println!("\nfox-ticks {fox_ticks}; mean condition {} mind.hunger {}", cond_sum / fox_ticks.max(1) as i64, hunger_sum / fox_ticks.max(1) as i64);
    println!("intents: {}", intents.iter().map(|(k, v)| format!("{k} {:.1}%", *v as f64 * 100.0 / n)).collect::<Vec<_>>().join(", "));
    println!("diet (mg into gut, and forage ticks):");
    for (k, v) in &diet { println!("  {k:40} {v}"); }
    println!("kills by fox {}: {:?} (deaths by cause per species [hunger, age, killed, left]: {:?})", s.stats.kills[FOX_I as usize], s.stats.kills, s.stats.deaths);
    println!("killed: {:#?}", killed_log);
    println!("chase ends: {:?}", ends);
    println!("chases by (prey species, prey state at start): (n, caught) {:?}", by_prey);
    println!("think reasons: {:?}", whys);
    println!("creatures in percepts at thinks (kind 0 roe,1 hare,2 fox,3 tit): {:?}", seen_prey);
}

//! Diagnosis (WO26): the life of every fox in a gate-scenario run (long.rs founders, open edge):
//! per fox per 10 days, mg eaten by food (voles, insects, carrion by origin, kills), condition,
//! lean; conceptions, births, deaths with cause; distance between mature male and female; the vole
//! field. `diag_foxlife SEED DAYS [CKPT]` (from a long.rs checkpoint if given; prints state hashes
//! at multiples of 30 days to compare with long.rs).
use fv_wildlife::body::{Food, Intent};
use fv_wildlife::brain::MindBrain;
use fv_wildlife::save::load_run;
use fv_wildlife::sim::{Cause, Sim};
use fv_wildlife::species::*;
use fv_wildlife::units::*;
use std::collections::BTreeMap;

fn founders(seed: u64, size: i32) -> (Sim, MindBrain) {
    let mut s = Sim::new(seed, size, size);
    s.sw.open_edge = true;
    let (w, h) = (s.valley.width_cm(), s.valley.height_cm());
    let km2 = (size as i64 * 8).pow(2) / 1_000_000;
    let mut k = 0u64;
    for (sp, per_km2) in [(ROE_I, 10i64), (HARE_I, 15), (FOX_I, 1), (TIT_I, 40)] {
        for j in 0..(per_km2 * km2).max(2) {
            k += 1;
            let x = (fv_mind_lab::rng::hash(seed, k, 1, 0xf0) % w as u64) as i32;
            let y = (fv_mind_lab::rng::hash(seed, k, 2, 0xf0) % h as u64) as i32;
            s.place(sp, j % 2 == 0, ALL[sp as usize].mature_d + 100, x, y);
        }
    }
    s.close_books();
    let mut b = MindBrain::new();
    b.adopt(&s);
    (s, b)
}

#[derive(Default, Clone)]
struct Tally { food: BTreeMap<&'static str, i64>, ticks: BTreeMap<&'static str, i64>, cond: i64, n: i64 }

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let seed: u64 = a[1].parse().unwrap();
    let days: u32 = a[2].parse().unwrap();
    let (mut s, mut b) = match a.get(3) { Some(p) => load_run(&std::fs::read(p).unwrap()).unwrap(), None => founders(seed, 125) };
    // Carcass id -> origin ("kill <sp>", "dead <sp>").
    let mut origin: BTreeMap<u32, String> = BTreeMap::new();
    for c in &s.valley.carcasses { origin.insert(c.id, format!("old {}", ALL[c.species as usize].name)); }
    let mut tally: BTreeMap<u32, Tally> = BTreeMap::new();
    let mut ob = b.obits.len();
    let mut cause_of: BTreeMap<u32, Cause> = BTreeMap::new();
    let end = s.day() + days;
    while s.day() < end {
        let day0 = s.day();
        if (s.tick - fv_wildlife::sim::EPOCH) % DAY == 0 {
            if day0 % 30 == 0 { println!("HASH day {} {:016x}", day0, s.state_hash()); }
            if day0 % 10 == 0 {
                let v: i64 = s.valley.tiles.iter().map(|t| t.voles).sum();
                let ins: i64 = s.valley.tiles.iter().map(|t| t.insects).sum();
                let gud = s.valley.tiles.iter().filter(|t| t.voles > FOX.bite_mg / 4).count();
                println!("VOLES day {day0}: voles {:.2} kg dry, tiles>GUD {gud}, insects {:.1} kg, foxes {}", v as f64 / 1e6, ins as f64 / 1e6, s.count(FOX_I));
                // Fox status.
                let foxes: Vec<_> = s.animals.iter().filter(|x| x.sp == FOX_I).collect();
                for f in &foxes {
                    let mate = foxes.iter().filter(|g| g.female != f.female && g.mature(s.tick)).map(|g| dist(f.x, f.y, g.x, g.y) / 100).min();
                    let t = tally.remove(&f.id).unwrap_or_default();
                    let tot: i64 = t.food.values().sum();
                    println!("d{day0:3} fox {} {} age {:3} cond {:3}‰ (mean {:3}) lean {:4}‰ preg {} mature-mate {:?} m | 10-d eaten {:.0} g dry: {} | forage ticks {}",
                        f.id, if f.female {"F"} else {"M"}, f.age_d(s.tick), f.condition(), t.cond / t.n.max(1), f.lean * 1000 / FOX.lean_mg, f.preg_n, mate, tot as f64 / 1000.0,
                        t.food.iter().map(|(k, v)| format!("{k} {:.0}", *v as f64 / 1000.0)).collect::<Vec<_>>().join(", "),
                        t.ticks.iter().map(|(k, v)| format!("{k} {v}")).collect::<Vec<_>>().join(", "));
                }
            }
        }
        let pre: Vec<(u32, Mass, u8)> = s.animals.iter().filter(|x| x.sp == FOX_I).map(|x| (x.id, x.gut, x.preg_n)).collect();
        let ncar: Vec<u32> = s.valley.carcasses.iter().map(|c| c.id).collect();
        s.step(&mut b);
        let mut new_obits = vec![];
        while ob < b.obits.len() { cause_of.insert(b.obits[ob].0, b.obits[ob].1); if b.obits[ob].1 != Cause::Left { new_obits.push(b.obits[ob].1); } ob += 1; }
        let fresh: Vec<(u32, u8)> = s.valley.carcasses.iter().filter(|c| !ncar.contains(&c.id) && !origin.contains_key(&c.id)).map(|c| (c.id, c.species)).collect();
        for (k, (cid, sp)) in fresh.iter().enumerate() {
            let cause = if fresh.len() == new_obits.len() { Some(new_obits[k]) } else { None };
            let k = match cause { Some(Cause::Killed) => "kill", Some(_) => "dead", None => "dead?" };
            origin.insert(*cid, format!("{k} {}", ALL[*sp as usize].name));
        }
        for (id, g0, p0) in pre {
            let Some(i) = s.index_of(id) else {
                let c = cause_of.get(&id).copied();
                let f = s.valley.carcasses.iter().rev().find(|c| c.species == FOX_I);
                println!("DEATH d{} fox {id} {:?} (carcass {:?} g dry)", s.day(), c, f.map(|f| f.body.total() / 1000));
                continue;
            };
            let f = &s.animals[i];
            if f.preg_n > 0 && p0 == 0 { println!("CONCEIVE d{} fox {id} litter {}", s.day(), f.preg_n); }
            if f.preg_n == 0 && p0 > 0 { println!("BIRTH/LOSS d{} fox {id} (was {p0}) fat {}", s.day(), f.fat); }
            let t = tally.entry(id).or_default();
            t.cond += f.condition(); t.n += 1;
            if let Intent::Forage { food, .. } = f.intent {
                let key: &'static str = match food {
                    Food::Voles => "voles", Food::Insects => "insects", Food::Worms => "worms", Food::Tissue(5) => "fruit", Food::Tissue(_) => "plant",
                    Food::Carcass(cid) => match origin.get(&cid).map(|s| s.as_str()) {
                        Some(o) if o.starts_with("kill brown") => "kill hare", Some(o) if o.starts_with("kill great") => "kill tit", Some(o) if o.starts_with("kill roe") => "kill roe",
                        Some(o) if o.starts_with("kill") => "kill other", Some(o) if o.contains("fox") => "fox carrion", Some(_) => "carrion", None => "carcass?" },
                    Food::Rabbits => "rabbits", Food::Cache(_) => "cache",
                };
                *t.ticks.entry(key).or_default() += 1;
                // Eaten ≈ gut after − gut before + what passed (estimated on the gut after).
                let mut e = 0;
                for sub in [Sub::Plant, Sub::Lean, Sub::Fat] {
                    let g = f.gut.get(sub);
                    let passed = if g > 0 { (g * 693 / 1000 / FOX.gut_half_ticks).max(10).min(g) } else { 0 };
                    e += g - g0.get(sub) + passed;
                }
                if e > 0 { *t.food.entry(key).or_default() += e; }
            }
        }
    }
    println!("END d{} hash {:016x} births {:?} deaths {:?} arrived {:?} left {:?} kills {:?}", s.day(), s.state_hash(), s.stats.births, s.stats.deaths, s.stats.arrived, s.stats.left, s.stats.kills);
}

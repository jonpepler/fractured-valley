//! What foxes walk for: CKPT DAYS. Km a day by whether a search is under way and by the mind's own reason.
use fv_wildlife::{body::Intent, save::load_run, species::FOX_I, units::*};
use std::collections::BTreeMap;
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let (mut s, mut b) = load_run(&std::fs::read(&a[1]).unwrap()).expect("ckpt");
    for _ in 0..a[2].parse::<u32>().unwrap() {
        let mut m: BTreeMap<(u32, bool, String), (u32, i64)> = BTreeMap::new(); let mut all: BTreeMap<u32, i64> = BTreeMap::new();
        for _ in 0..DAY { s.step(&mut b);
            for x in s.animals.iter().filter(|x| x.sp == FOX_I) {
                *all.entry(x.id).or_default() += x.moved as i64;
                if !matches!(x.intent, Intent::Walk { .. }) { continue; }
                let Some(w) = b.minds.iter().find(|w| w.id == x.id) else { continue };
                let e = m.entry((x.id, w.quest.is_some(), w.mind.last.why.chars().take(60).filter(|c| !c.is_ascii_digit()).collect())).or_default(); e.0 += 1; e.1 += x.moved as i64; } }
        println!("day {} km {:?} fat {:?}", s.day(), all.iter().map(|(i, c)| (*i, *c / 10_000)).collect::<Vec<_>>().iter().map(|(i, c)| format!("{i}: {}.{}", c / 10, c % 10)).collect::<Vec<_>>(), s.animals.iter().filter(|x| x.sp == FOX_I).map(|x| x.condition()).collect::<Vec<_>>());
        for ((id, q, k), (n, cm)) in m { if cm > 300_000 { println!("  {id} search {q} {k}: {n} ticks {:.1} km", cm as f64 / 1e5); } }
    }
}

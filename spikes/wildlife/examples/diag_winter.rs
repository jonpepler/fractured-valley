//! The old pair day by day through a window: CKPT SKIP DAYS. Hours by activity and food, grams by food, remembered rate.
use fv_wildlife::{body::{Food, Intent}, save::load_run, sim::Cause, species::FOX_I, units::*};
use std::collections::BTreeMap;
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let (mut s, mut b) = load_run(&std::fs::read(&a[1]).unwrap()).expect("ckpt");
    let mut f: Vec<(u32, u32)> = s.animals.iter().filter(|x| x.sp == FOX_I).map(|x| (x.born, x.id)).collect(); f.sort();
    for &(_, id) in f.iter().skip(2) { s.kill(id, Cause::Left, &mut b); }
    for _ in 0..a[2].parse::<u32>().unwrap() * DAY { s.step(&mut b); }
    println!("hours: vole rabb worm ins other | walk rest sleep chase | g: vole rabb worm");
    for _ in 0..a[3].parse::<u32>().unwrap() {
        let mut h: BTreeMap<u32, ([u32; 9], i64)> = BTreeMap::new(); let e0 = s.diag.eaten[2];
        for _ in 0..DAY { s.step(&mut b);
            for x in s.animals.iter().filter(|x| x.sp == FOX_I) { let e = h.entry(x.id).or_default();
                let k = match x.intent { Intent::Forage { food, .. } => match food { Food::Voles => 0, Food::Rabbits => 1, Food::Worms => 2, Food::Insects => 3, _ => 4 }, Intent::Walk { .. } => 5, Intent::Rest | Intent::Alert => 6, Intent::Sleep => 7, _ => 8 };
                e.0[k] += 1; e.1 += x.moved as i64; } }
        let g: Vec<i64> = (0..e0.len()).map(|k| (s.diag.eaten[2][k] - e0[k]) / 1000).collect();
        println!("day {} both ate {g:?} g (seed,insect.. order of sim::Diag)", s.day());
        for (id, (v, cm)) in &h { let (fat, prot) = s.index_of(*id).map_or((-1, 0), |i| (s.animals[i].condition(), s.animals[i].protein_short()));
            let w = b.minds.iter().find(|w| w.id == *id);
            println!("   fox {id} fat {fat} protein short {prot} | {} | {:.1} km | avg rate {:?} fed {:?} quest {:?}", v.iter().map(|q| format!("{:4.1}", *q as f64 / 240.)).collect::<Vec<_>>().join(" "), *cm as f64 / 1e5, w.map(|w| w.rate_avg), w.map(|w| w.fed.iter().map(|e| e.1).max()), w.map(|w| w.quest.is_some())); }
    }
}

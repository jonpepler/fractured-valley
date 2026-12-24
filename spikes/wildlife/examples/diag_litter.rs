//! A litter day by day: who feeds it. CKPT DAYS. Each grown fox: sex, age, condition, hours hunting, km, distance from the den, load.
use fv_wildlife::{body::Intent, save::load_run, species::FOX_I, units::*};
use std::collections::BTreeMap;
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let (mut s, mut b) = load_run(&std::fs::read(&a[1]).unwrap()).expect("ckpt");
    for _ in 0..a[2].parse::<u32>().unwrap() {
        let c0 = s.diag.carried[2]; let mut h: BTreeMap<u32, [i64; 6]> = BTreeMap::new();
        for _ in 0..DAY { s.step(&mut b);
            let den = s.animals.iter().find(|x| x.sp == FOX_I && x.mother.is_some() && x.age_d(s.tick) < 60).map(|x| (x.x as i64, x.y as i64));
            for (i, x) in s.animals.iter().enumerate().filter(|(_, x)| x.sp == FOX_I && !(x.mother.is_some() && x.age_d(s.tick) < 120)) {
                let e = h.entry(x.id).or_default(); e[0] += matches!(x.intent, Intent::Forage { .. }) as i64; e[1] += x.moved as i64; e[2] += matches!(x.intent, Intent::Sleep) as i64;
                if let Some((dx, dy)) = den { e[3] += (((dx - x.x as i64).pow(2) + (dy - x.y as i64).pow(2)) as f64).sqrt() as i64 / 100; }
                e[4] += s.family_need(i).is_some() as i64; e[5] = e[5].max(x.load.total() / 1000); } }
        let cubs: Vec<(u32, i64, i64)> = s.animals.iter().filter(|x| x.sp == FOX_I && x.mother.is_some() && x.age_d(s.tick) < 120).map(|x| (x.mother.unwrap(), x.age_d(s.tick) as i64, x.condition())).collect();
        println!("day {} brought to cubs {} g, vixen {} g; cubs (mother, age, fat) {cubs:?}", s.day(), (s.diag.carried[2][0] - c0[0]) / 1000, (s.diag.carried[2][1] - c0[1]) / 1000);
        for (id, v) in &h { if let Some(i) = s.index_of(*id) { let x = &s.animals[i]; println!("    {} {id} {:4} d fat {:3} hunts {:4.1} h sleeps {:4.1} h {:5.1} km, {:4} m from den, feeds family {:4.1} h, load up to {} g", if x.female { "f" } else { "m" }, x.age_d(s.tick), x.condition(), v[0] as f64 / 240., v[2] as f64 / 240., v[1] as f64 / 1e5, v[3] / DAY as i64, v[4] as f64 / 240., v[5]); } }
    }
}

//! A fox pair at the den, day by day: who is fat, how near they keep, and what he brings her. CKPT DAYS.
use fv_wildlife::{body::Intent, save::load_run, species::FOX_I, units::*};
use std::collections::BTreeMap;
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let (mut s, mut b) = load_run(&std::fs::read(&a[1]).unwrap()).expect("ckpt");
    for _ in 0..a[2].parse::<u32>().unwrap() {
        let c0: Vec<i64> = s.diag.carried[2].to_vec();
        let mut h: BTreeMap<u32, [i64; 9]> = BTreeMap::new();
        for _ in 0..DAY {
            let gut0: BTreeMap<u32, i64> = s.animals.iter().filter(|x| x.sp == FOX_I).map(|x| (x.id, x.gut.total())).collect();
            s.step(&mut b);
            let den = s.animals.iter().find(|x| x.sp == FOX_I && x.mother.is_some() && x.age_d(s.tick) < 60).map(|x| (x.x as i64, x.y as i64));
            for x in s.animals.iter().filter(|x| x.sp == FOX_I && x.mother.is_none()) {
                let e = h.entry(x.id).or_default();
                let k = match x.intent { Intent::Forage { .. } => 0, Intent::Walk { .. } => 1, Intent::Rest | Intent::Alert => 2, Intent::Sleep => 3, _ => 4 };
                e[k] += 1;
                if x.gut.total() > gut0.get(&x.id).copied().unwrap_or(0) { e[5] += x.gut.total() - gut0[&x.id]; }
                if let Some((dx, dy)) = den { let d2 = (dx - x.x as i64).pow(2) + (dy - x.y as i64).pow(2); e[6] += (d2 as f64).sqrt() as i64 / 100; e[7] += (d2 <= 20_000i64.pow(2)) as i64; }
            }
        }
        for (id, v) in &h { let Some(i) = s.index_of(*id) else { println!("day {} fox {id} dead", s.day()); continue }; let x = &s.animals[i];
            println!("day {} {} {} preg {} fat {:3} pm lean {:3} % | h forage {:.1} walk {:.1} rest {:.1} sleep {:.1} other {:.1} | into gut {} g | mean {} m from den, {:.1} h within 200 m", s.day(), if x.female { "vixen" } else { "dog" }, id, x.preg_n, x.condition(), x.lean * 100 / 1_500_000,
                v[0] as f64 / 240., v[1] as f64 / 240., v[2] as f64 / 240., v[3] as f64 / 240., v[4] as f64 / 240., v[5] / 1000, v[6] / DAY as i64, v[7] as f64 / 240.); }
        let cubs: Vec<i64> = s.animals.iter().filter(|x| x.sp == FOX_I && x.mother.is_some()).map(|x| x.condition()).collect();
        println!("      carried to cubs {} g, to vixen {} g; cubs {cubs:?}", (s.diag.carried[2][0] - c0[0]) / 1000, (s.diag.carried[2][1] - c0[1]) / 1000);
    }
}

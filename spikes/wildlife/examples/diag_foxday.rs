//! What each fox does with its days: hours by activity, food got, and the food within its reach. CKPT DAYS.
use fv_wildlife::{body::{Food, Intent}, save::load_run, species::FOX_I, units::DAY, world::VOLE_K};
use std::collections::BTreeMap;
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let (mut s, mut b) = load_run(&std::fs::read(&a[1]).unwrap()).expect("ckpt");
    let days: u32 = a[2].parse().unwrap(); let step = 5;
    println!("day fox age | hours a day: voles rabbits worms insects fruit other-food walk rest sleep chase | g a day voles rabb worms ins fruit | fat% lean% prot-short km/day | voles/ha 300 m, best tile g within 300 m");
    let mut done = 0;
    while done < days {
        let mut h: BTreeMap<u32, ([u32; 10], i64)> = BTreeMap::new(); let mut g: BTreeMap<u32, [i64; 5]> = BTreeMap::new();
        for _ in 0..step * DAY {
            let before: Vec<(u32, i64, [i64; 5])> = vec![]; let _ = before;
            let gut0: BTreeMap<u32, i64> = s.animals.iter().filter(|x| x.sp == FOX_I).map(|x| (x.id, x.gut.total())).collect();
            s.step(&mut b);
            for x in s.animals.iter().filter(|x| x.sp == FOX_I) {
                let k = match x.intent { Intent::Forage { food, .. } => match food { Food::Voles => 0, Food::Rabbits => 1, Food::Worms => 2, Food::Insects => 3, Food::Tissue(5) => 4, _ => 5 }, Intent::Walk { .. } => 6, Intent::Rest | Intent::Alert => 7, Intent::Sleep => 8, _ => 9 };
                let e = h.entry(x.id).or_default(); e.0[k] += 1; e.1 += x.moved as i64;
                let got = (x.gut.total() - gut0.get(&x.id).copied().unwrap_or(0)).max(0); if k < 5 { g.entry(x.id).or_default()[k] += got; }
            }
        }
        done += step;
        for (id, (v, cm)) in &h {
            let Some(i) = s.index_of(*id) else { println!("{:3} {id} died", s.day()); continue };
            let x = &s.animals[i]; let f = g.get(id).copied().unwrap_or_default();
            let (mut mg, mut n, mut best) = (0i64, 0i64, 0i64);
            for (k, t) in s.valley.tiles.iter().enumerate() { let (tx, ty) = ((k as i64 % s.valley.w as i64) * 800 + 400, (k as i64 / s.valley.w as i64) * 800 + 400);
                if (tx - x.x as i64).pow(2) + (ty - x.y as i64).pow(2) < 30_000i64.pow(2) { mg += t.voles; n += 1; best = best.max(t.voles - VOLE_K[t.hab as usize] / 10); } }
            println!("{:3} {id} {:3} | {} | {} | {} {} {} {:.1} | {} {:.1}", s.day(), x.age_d(s.tick), v.map(|q| format!("{:4.1}", q as f64 / 240.0 / step as f64)).join(" "), f.map(|q| format!("{:4}", q / 1000 / step as i64)).join(" "),
                x.fat / 9000, x.lean * 100 / 1_500_000, x.protein_short(), *cm as f64 / 1e5 / step as f64, mg * 10_000 / (7_500 * 64 * n.max(1)), best as f64 / 1000.0);
        }
    }
}

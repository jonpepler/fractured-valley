//! Do foxes find and use a dead deer in winter? CKPT DAYS N: a pair kept; N grown roe die on day 5, 15, 25...
use fv_wildlife::{save::load_run, sim::Cause, species::*, units::*};
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let (mut s, mut b) = load_run(&std::fs::read(&a[1]).unwrap()).expect("ckpt");
    let mut f: Vec<(u32, u32)> = s.animals.iter().filter(|x| x.sp == FOX_I).map(|x| (x.born, x.id)).collect(); f.sort();
    for &(_, id) in f.iter().skip(2) { s.kill(id, Cause::Left, &mut b); }
    let n: u32 = a[3].parse().unwrap(); let mut e0 = s.diag.eaten[2];
    for d in 1..=a[2].parse::<u32>().unwrap() {
        if d % 10 == 5 && d / 10 < n { if let Some(x) = s.animals.iter().find(|x| x.sp == ROE_I && x.mature(s.tick)) { let (id, x, y, kg) = (x.id, x.x / 100, x.y / 100, (x.fat + x.lean) / 1_000_000); println!("day {} roe {id} dies at {x},{y}: {kg} kg dry", s.day()); s.kill(id, Cause::Other, &mut b); } }
        for _ in 0..DAY { s.step(&mut b); }
        if d % 5 == 0 { let e = s.diag.eaten[2]; let g: Vec<i64> = (0..e.len()).map(|k| (e[k] - e0[k]) / 1000).collect(); e0 = e;
            let c: Vec<i64> = s.valley.carcasses.iter().filter(|c| c.species == 0).map(|c| (c.body.get(Sub::Fat) + c.body.get(Sub::Lean)) / 1000).collect();
            println!("day {} foxes {:?} | 5 days: voles {} worms {} rabbits {} roe {} hare {} g | roe carcasses left {c:?} g", s.day(), s.animals.iter().filter(|x| x.sp == FOX_I).map(|x| x.condition()).collect::<Vec<_>>(), g[2], g[4], g[9], g[5], g[6]); }
    }
}

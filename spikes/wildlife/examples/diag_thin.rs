//! Does a pair winter where a whole family starves? CKPT DAYS KEEP: keep the KEEP oldest foxes, send the rest away.
use fv_wildlife::{save::load_run, sim::Cause, species::FOX_I, units::*};
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let (mut s, mut b) = load_run(&std::fs::read(&a[1]).unwrap()).expect("ckpt");
    let keep: usize = a[3].parse().unwrap();
    let mut f: Vec<(u32, u32)> = s.animals.iter().filter(|x| x.sp == FOX_I).map(|x| (x.born, x.id)).collect(); f.sort();
    for &(_, id) in f.iter().skip(keep) { s.kill(id, Cause::Left, &mut b); }
    for d in 0..a[2].parse::<u32>().unwrap() {
        for _ in 0..DAY { s.step(&mut b); }
        if d % 10 == 9 { let (v, r): (i64, i64) = s.valley.tiles.iter().fold((0, 0), |x, t| (x.0 + t.voles, x.1 + t.rabbits));
            println!("keep {keep} day {} foxes {:?} voles {} kg rabbits {} kg", s.day(), s.animals.iter().filter(|x| x.sp == FOX_I).map(|x| (x.id, x.condition())).collect::<Vec<_>>(), v / 1_000_000, r / 1_000_000); }
    }
}

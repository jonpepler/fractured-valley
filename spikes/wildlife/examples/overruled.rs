//! How often a rule outside the mind has the last word over what an animal's mind chose (`brain::Rule`). `overruled CKPT DAYS`
use fv_wildlife::{brain::RULES, save::load_run, species::*, units::*};
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let (mut s, mut b) = load_run(&std::fs::read(&a[1]).unwrap()).unwrap();
    let (days, start) = (a[2].parse::<u32>().unwrap(), s.day());
    while s.day() < start + days { s.step(&mut b); }
    println!("day {start} to {}", s.day());
    for sp in 0..fv_wildlife::species::N { for young in 0..2 {
        let o = &b.overruled[sp][young];
        // (Out of the ticks its mind chose anything but sleep.)
        let awake: u64 = o.chose.iter().sum::<u64>() - o.chose[1];
        if awake == 0 { continue; }
        let pc = |x: u64| 100.0 * x as f64 / awake as f64;
        let all: u64 = o.by.iter().flatten().sum();
        println!("{} {}: {:.0} animal-days awake; a rule had the last word in {:.1} % of them", ALL[sp].name, ["grown", "young"][young], awake as f64 / DAY as f64, pc(all));
        for (q, by) in RULES.iter().zip(&o.by) { let n: u64 = by.iter().sum(); if n > 0 { println!("  {q:?} {:.1} %: over staying {:.1}, sleeping {:.1}, walking {:.1}, eating {:.1}, other {:.1}", pc(n), pc(by[0]), pc(by[1]), pc(by[2]), pc(by[3]), pc(by[4])); } }
    } }
}

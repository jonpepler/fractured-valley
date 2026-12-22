//! Diagnosis (WO26): from a long-run checkpoint, what foxes do about leverets for N days: ticks
//! spent chasing young and grown hares, kills, what the leverets were doing, fox condition.
//! `diag_leverets CKPT DAYS`
use fv_wildlife::body::Intent;
use fv_wildlife::save::load_run;
use fv_wildlife::species::*;
use fv_wildlife::units::*;
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let (mut s, mut b) = load_run(&std::fs::read(&a[1]).unwrap()).unwrap();
    let days: u32 = a.get(2).and_then(|x| x.parse().ok()).unwrap_or(10);
    let (mut chase_young, mut chase_adult, mut chase_other) = (0u64, 0u64, 0u64);
    let mut fox_int = std::collections::BTreeMap::<String, u64>::new();
    let mut lev_int = std::collections::BTreeMap::<String, u64>::new();
    let mut lev_near = 0u64;
    let k0 = s.stats.kills[FOX_I as usize];
    for _ in 0..days * DAY {
        s.step(&mut b);
        for f in s.animals.iter().filter(|a| a.sp == FOX_I) {
            let key = format!("{:?}", f.intent).split([' ', '{']).next().unwrap().to_string();
            *fox_int.entry(key).or_default() += 1;
            if let Intent::Chase { target } = f.intent {
                match s.index_of(target).map(|j| &s.animals[j]) {
                    Some(h) if h.sp == HARE_I && h.lean * 2 < HARE.lean_mg => chase_young += 1,
                    Some(h) if h.sp == HARE_I => chase_adult += 1,
                    _ => chase_other += 1,
                }
            }
            for h in s.animals.iter().filter(|h| h.sp == HARE_I && h.lean * 2 < HARE.lean_mg) {
                if dist(f.x, f.y, h.x, h.y) <= 5_000 { lev_near += 1; }
            }
        }
        for h in s.animals.iter().filter(|h| h.sp == HARE_I && h.lean * 2 < HARE.lean_mg) {
            let key = format!("{:?}", h.intent).split([' ', '{']).next().unwrap().to_string();
            *lev_int.entry(key).or_default() += 1;
        }
    }
    let foxes: Vec<String> = s.animals.iter().filter(|a| a.sp == FOX_I).map(|f| format!("{}:c{}", f.id, f.condition())).collect();
    println!("day {} foxes {:?} | fox ticks {:?}", s.day(), foxes, fox_int);
    println!("chase ticks: young hare {chase_young} grown hare {chase_adult} other {chase_other} | fox–leveret pairs within 50 m (ticks) {lev_near} | fox kills {}", s.stats.kills[FOX_I as usize] - k0);
    println!("leveret ticks {:?}", lev_int);
    println!("hares: {} young {}", s.animals.iter().filter(|a| a.sp == HARE_I).count(), s.animals.iter().filter(|h| h.sp == HARE_I && h.lean * 2 < HARE.lean_mg).count());
}

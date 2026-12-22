//! Diagnosis (WO26): foxes, carcasses and caches from a long.rs checkpoint, hourly: each fox's
//! intent and last thought, the nearest carcass and its own nearest cache. `diag_carrion CKPT HOURS`.
use fv_wildlife::save::load_run;
use fv_wildlife::species::*;
use fv_wildlife::units::*;
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let (mut s, mut b) = load_run(&std::fs::read(&a[1]).unwrap()).unwrap();
    let hours: u32 = a[2].parse().unwrap();
    for h in 0..hours {
        for _ in 0..DAY / 24 { s.step(&mut b); }
        for f in s.animals.iter().filter(|f| f.sp == FOX_I) {
            let w = b.minds.iter().find(|w| w.id == f.id).unwrap();
            let car = s.valley.carcasses.iter().map(|c| (dist(f.x, f.y, c.x, c.y) / 100, (c.body.get(Sub::Fat) + c.body.get(Sub::Lean)) / 1000, c.species)).min();
            let cache = s.valley.caches.iter().filter(|c| c.owner == f.id).map(|c| (dist(f.x, f.y, c.x, c.y) / 100, c.body.total() / 1000)).min();
            let cap = FOX.gut_mg * f.lean / FOX.lean_mg;
            println!("h{h:4} fox {} cond {} gut {}‰ {:?} | carc (m, g, sp) {:?} | own cache (m, g) {:?} known {} | {}", f.id, f.condition(), f.gut.total() * 1000 / cap.max(1), f.intent, car, cache, w.caches.len(), w.mind.last.why);
        }
    }
}

//! Diagnosis (WO26): foxes, carcasses and caches from a long.rs checkpoint, hourly: each fox's
//! intent and last thought, the nearest carcass and its own nearest cache. `diag_carrion CKPT HOURS`.
use fv_wildlife::save::load_run;
use fv_wildlife::species::*;
use fv_wildlife::units::*;
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let (mut s, mut b) = load_run(&std::fs::read(&a[1]).unwrap()).unwrap();
    let hours: u32 = a[2].parse().unwrap();
    // (Optional: from hour FROM, a line every tick for TICKS ticks: `diag_carrion CKPT HOURS FROM TICKS`.)
    let from: u32 = a.get(3).and_then(|x| x.parse().ok()).unwrap_or(u32::MAX);
    let ticks: u32 = a.get(4).and_then(|x| x.parse().ok()).unwrap_or(0);
    let mut fine = 0u32;
    for h in 0..hours + ticks {
        if h >= from && fine < ticks { fine += 1; s.step(&mut b); } else if h < hours { for _ in 0..DAY / 24 { s.step(&mut b); } } else { break; }
        for f in s.animals.iter().filter(|f| f.sp == FOX_I) {
            let w = b.minds.iter().find(|w| w.id == f.id).unwrap();
            let car = s.valley.carcasses.iter().map(|c| (dist(f.x, f.y, c.x, c.y) / 100, (c.body.get(Sub::Fat) + c.body.get(Sub::Lean)) / 1000, c.species)).min();
            let cache = s.valley.caches.iter().filter(|c| c.owner == f.id).map(|c| (dist(f.x, f.y, c.x, c.y) / 100, c.body.total() / 1000)).min();
            let cap = FOX.gut_mg * f.lean / FOX.lean_mg;
            let rt = s.valley.tile_at(f.x, f.y).rabbits;
            let p = b.patches.as_ref().unwrap();
            let (tx, ty) = s.valley.tile_of(f.x, f.y);
            let pi = ((ty / 4) * p.pw + tx / 4) as usize;
            let (bt, bm) = p.best[pi][8];
            let rt = format!("{rt} (patch best tile {bt} cached {bm} now {})", s.valley.tiles[bt as usize].rabbits);
            println!("h{h:4} at ({}, {}) fox {} rabbits underfoot {rt} mg cond {} gut {}‰ {:?} | carc (m, g, sp) {:?} | own cache (m, g) {:?} known {} | {}", f.x, f.y, f.id, f.condition(), f.gut.total() * 1000 / cap.max(1), f.intent, car, cache, w.caches.len(), w.mind.last.why);
        }
    }
}

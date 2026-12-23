//! Diagnosis (WO26): the rabbit field alone (no animals) over `YEARS` years, monthly: total kg,
//! capacity kg. `diag_rabbits SEED YEARS [low]`, or `diag_rabbits CKPT DAYS [full]`: from a long.rs
//! checkpoint, the valley alone (or, with `full`, the whole run with minds), daily.
use fv_wildlife::units::*;
use fv_wildlife::world::Valley;
fn main() {
    let a: Vec<String> = std::env::args().collect();
    if a[1].ends_with(".bin") {
        let (mut s, mut b) = fv_wildlife::save::load_run(&std::fs::read(&a[1]).unwrap()).unwrap();
        let days: u32 = a[2].parse().unwrap();
        let full = a.get(3).is_some_and(|x| x == "full");
        // Where the rabbits are: mass by tile fill (tenths of capacity), and tiles short of grass.
        let mut by = [0i64; 11]; let mut short = 0i64;
        for (t, k) in s.valley.tiles.iter().zip(&s.valley.rabbit_k) {
            if *k == 0 { continue; }
            by[(t.rabbits * 10 / k).clamp(0, 10) as usize] += t.rabbits;
            if t.veg[0] + t.veg[4] < t.rabbits / 5 { short += t.rabbits; }
        }
        println!("rabbit g by fill (tenths of K): {:?}; on tiles short of grass {} g", by.map(|x| x / 1000), short / 1000);
        for _ in 0..days {
            if full { for _ in 0..DAY { s.step(&mut b); } } else { let (y, d) = (s.year(), s.doy()); s.valley.day(y, d); s.tick += DAY; }
            let n: i64 = s.valley.tiles.iter().map(|t| t.rabbits).sum();
            let k: i64 = s.valley.rabbit_k.iter().sum();
            println!("day {}: rabbits {} g of {} kg capacity | foxes {} ate rabbits {} g", s.day(), n / 1000, k / 1_000_000, s.count(fv_wildlife::species::FOX_I), s.diag.eaten[2][9] / 1000);
        }
        return;
    }
    let seed: u64 = a.get(1).and_then(|s| s.parse().ok()).unwrap_or(2);
    let years: u32 = a.get(2).and_then(|s| s.parse().ok()).unwrap_or(1);
    let mut v = Valley::new(seed, 125, 125);
    // `low` as a third argument: start at a tenth of capacity.
    if a.get(3).is_some_and(|x| x == "low") { let k = v.rabbit_k.clone(); for (t, k) in v.tiles.iter_mut().zip(k) { let d = t.rabbits - k / 10; t.rabbits -= d; t.litter.0[fv_wildlife::units::Sub::Lean as usize] += d; } }
    let k: i64 = v.rabbit_k.iter().sum();
    for d in 0..years * YEAR_D {
        v.day(d / YEAR_D, d % YEAR_D);
        if d % 30 == 29 {
            let n: i64 = v.tiles.iter().map(|t| t.rabbits).sum();
            let grass: i64 = v.tiles.iter().map(|t| t.veg[0]).sum();
            let voles: i64 = v.tiles.iter().map(|t| t.voles).sum();
            let vk: i64 = v.tiles.iter().map(|t| fv_wildlife::world::VOLE_K[t.hab as usize]).sum();
            println!("day {:4}: rabbits {} kg of capacity {} kg ({} rabbits) | voles {} kg of {} kg | grass {} kg", d + 1, n / 1_000_000, k / 1_000_000, n / fv_wildlife::world::RABBIT_MG, voles / 1_000_000, vk / 1_000_000, grass / 1_000_000);
        }
    }
}

//! How evenly rabbits lie, in per mille of what each tile could hold: on the opening day, and on the second to sixth January with no animals there.
use fv_wildlife::{drivers::Grazer, sim::Sim, world::*};
fn main() {
    for years in [0..=0, 2..=6] { for (kk, name) in [(RABBIT_K_EDGE, "edge"), (RABBIT_K_OPEN, "away"), (RABBIT_K_WOOD, "wood")] {
        let (mut n, mut d, mut q) = (0i64, 0i64, vec![]);
        for seed in 1..=4 {
            let mut s = Sim::new(seed, 200, 200);
            s.close_books();
            let k = rabbit_k(&s.valley.tiles, 200, 200);
            for y in years.clone() {
                while s.day() < y * 365 { s.step(&mut Grazer); }
                for (t, &c) in s.valley.tiles.iter().zip(&k) { if c == kk { n += t.rabbits; d += c; q.push(1000 * t.rabbits / c); } }
            }
        }
        q.sort();
        let at = |p: usize| q[(q.len() - 1) * p / 100];
        println!("{years:?} {name}: mean {} ‰; tiles at 5/25/50/75/95 %: {} {} {} {} {}", 1000 * n / d, at(5), at(25), at(50), at(75), at(95));
    } }
}

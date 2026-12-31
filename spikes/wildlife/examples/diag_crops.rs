//! The autumn crops of twelve valleys, year by year: wood's mast, the ground plants' seed, fruit (per mille of a middling year); and the kg of seed that
//! stand on 6 November 1962 and 4 February 1963 with no animals there. `diag_crops`
use fv_wildlife::{drivers::Grazer, sim::Sim, world::*};
fn main() {
    for seed in 1..=12 {
        let y: Vec<_> = (0..4).map(|y| autumn_crops(seed, y)).collect();
        let mut s = Sim::new(seed, 200, 200);
        s.close_books();
        let mut kg = vec![];
        for d in [310, 400] {
            while s.day() < d { s.step(&mut Grazer); }
            let by = |w: bool| s.valley.tiles.iter().filter(|t| (t.hab == Habitat::Wood) == w).map(|t| t.veg[4]).sum::<i64>() / 1_000_000;
            kg.push((by(true), by(false)));
        }
        let wood = s.valley.tiles.iter().filter(|t| t.hab == Habitat::Wood).count() * 64 / 10_000;
        println!("seed {seed}: wood {wood} ha; crops {y:?}; seed in wood, elsewhere: {kg:?} kg");
    }
}

//! What stands on each kind of ground in January with no animals there, in per mille of its peak (insects: of `INSECT_K`; reserve: of all peaks together): the opening day, and the
//! second to sixth January of four valleys.
use fv_wildlife::{drivers::Grazer, sim::Sim, units::TILE_M2, world::*};
fn main() {
    for years in [0..=0, 2..=6] {
        let (mut n, mut d) = ([[0i64; 9]; 5], [[0i64; 9]; 5]);
        let mut fruit = vec![];
        for seed in 1..=4 {
            let mut s = Sim::new(seed, 200, 200);
            s.close_books();
            for y in years.clone() {
                while s.day() < y * 365 { s.step(&mut Grazer); }
                let mut f = (0, 0);
                for t in &s.valley.tiles {
                    let h = t.hab as usize;
                    for k in 0..6 { n[h][k] += t.veg[k]; d[h][k] += peak_mg_m2(h, k) * TILE_M2; }
                    n[h][6] += t.insects; d[h][6] += INSECT_K[h];
                    n[h][7] += t.reserve; d[h][7] += (0..6).map(|k| peak_mg_m2(h, k)).sum::<i64>() * TILE_M2;
                    n[h][8] += t.litter.total(); d[h][8] += TILE_M2 * 1000;
                    f.0 += t.veg[5]; f.1 += peak_mg_m2(h, 5) * TILE_M2;
                }
                fruit.push(1000 * f.0 / f.1);
            }
        }
        println!("{years:?} fruit each year {fruit:?}");
        for (h, name) in [(1, "meadow"), (2, "open"), (3, "scrub"), (4, "wood")] {
            let pm = |k: usize| if d[h][k] > 0 { (1000 * n[h][k] / d[h][k]).to_string() } else { "-".into() };
            println!("{years:?} {name}: grass {} browse {} shoots {} bark {} seed {} fruit {} insects {} reserve {} litter {} mg/m2", pm(0), pm(1), pm(2), pm(3), pm(4), pm(5), pm(6), pm(7), pm(8));
        }
    }
}

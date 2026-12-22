//! Diagnosis (WO26): a fox foraging voles and getting nothing: where it is, where it is going,
//! the voles on both tiles, its gut, and the mind's think. `diag_fox_voles DAYS N`.
use fv_wildlife::body::{Food, Intent};
use fv_wildlife::brain::MindBrain;
use fv_wildlife::sim::Sim;
use fv_wildlife::species::*;
use fv_wildlife::units::*;
fn main() {
    let days: u32 = std::env::args().nth(1).and_then(|s| s.parse().ok()).unwrap_or(5);
    let n: usize = std::env::args().nth(2).and_then(|s| s.parse().ok()).unwrap_or(30);
    let seed = 1u64; let size = 125;
    let mut s = Sim::new(seed, size, size);
    let (w, h) = (s.valley.width_cm(), s.valley.height_cm());
    let km2 = (size as i64 * 8).pow(2) / 1_000_000;
    let mut k = 0u64;
    for (sp, per_km2) in [(ROE_I, 10i64), (HARE_I, 15), (FOX_I, 1), (TIT_I, 40)] {
        for j in 0..(per_km2 * km2).max(2) {
            k += 1;
            let x = (fv_mind_lab::rng::hash(seed, k, 1, 0xf0) % w as u64) as i32; let y = (fv_mind_lab::rng::hash(seed, k, 2, 0xf0) % h as u64) as i32;
            s.place(sp, j % 2 == 0, ALL[sp as usize].mature_d + 100, x, y);
        }
    }
    s.close_books();
    let mut b = MindBrain::new();
    b.adopt(&s);
    let mut shown = 0;
    for _ in 0..days * DAY {
        let pre: Vec<(u32, i64)> = s.animals.iter().filter(|x| x.sp == FOX_I).map(|x| (x.id, x.gut.total())).collect();
        s.step(&mut b);
        if s.tick < fv_wildlife::sim::EPOCH + DAY * days.saturating_sub(2) { continue; }
        for &(id, g0) in &pre {
            let Some(i) = s.index_of(id) else { continue };
            let f = &s.animals[i];
            if let Intent::Forage { x, y, food: Food::Voles } = f.intent {
                if f.gut.total() - g0 <= 0 && shown < n {
                    shown += 1;
                    let wd = b.minds.iter().find(|w| w.id == id).unwrap();
                    println!("fox {id} at ({},{}) voles here {} -> target ({},{}) voles there {} | gut {} room {} | cont {:?} why {}", f.x, f.y, s.valley.tile_at(f.x, f.y).voles, x, y, s.valley.tile_at(x, y).voles,
                        f.gut.total(), f.species().gut_mg - f.gut.total(), wd.mind.cont, wd.mind.last.why);
                }
            }
        }
    }
}

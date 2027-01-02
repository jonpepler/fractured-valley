use fv_wildlife::brain::MindBrain;
use fv_wildlife::sim::{Brain, Sim};
use fv_wildlife::species::*;
use fv_wildlife::units::*;
fn main() {
    let watch: u8 = std::env::args().nth(1).and_then(|s| s.parse().ok()).unwrap_or(HARE_I);
    let n: u32 = std::env::args().nth(2).and_then(|s| s.parse().ok()).unwrap_or(4000);
    let every: u32 = std::env::args().nth(3).and_then(|s| s.parse().ok()).unwrap_or(120);
    let seed = 1u64; let size = 125;
    let mut s = Sim::new(seed, size, size);
    let (w, h) = (s.valley.width_cm(), s.valley.height_cm());
    let km2 = (size as i64 * 8).pow(2) / 1_000_000;
    let mut k = 0u64;
    for (sp, per_km2) in [(ROE_I, 10i64), (HARE_I, 15), (FOX_I, 1), (TIT_I, 40)] {
        for j in 0..(per_km2 * km2).max(2) {
            k += 1;
            let x = (fv_mind_lab::rng::hash(seed, k, 1, 0xf0) % w as u64) as i32; let y = (fv_mind_lab::rng::hash(seed, k, 2, 0xf0) % h as u64) as i32;
            s.place(sp, j % 2 == 0, ALL[sp as usize].family.mature_d + 100, x, y);
        }
    }
    s.close_books();
    let mut b = MindBrain::new();
    b.adopt(&s);
    let pick: u32 = std::env::args().nth(4).and_then(|s| s.parse().ok()).unwrap_or(u32::MAX);
    let id = if pick != u32::MAX { pick } else { s.animals.iter().find(|a| a.sp == watch).unwrap().id };
    for t in 0..n {
        if t % every == 0 {
            if let Some(i) = s.index_of(id) {
                let a = &s.animals[i];
                let w = b.minds.iter().find(|w| w.id == id).unwrap();
                let t_ = s.valley.tile_at(a.x, a.y);
                println!("t{t} at ({},{}) {:?} gut {} fat {} lean {} intent {:?} | why: {} | veg {:?} | seen {:?}", a.x / 800, a.y / 800, t_.hab, a.gut.total(), a.fat, a.lean, a.intent, w.mind.last.why, t_.veg, w.mind.last.percepts.iter().map(|p| (p.kind, p.x, p.y)).collect::<Vec<_>>());
                println!("   scores {:?} hunger-ish cond {}", w.mind.last.scores.iter().take(6).map(|(n, a, b)| (w.mind.name(*n), *a, *b)).collect::<Vec<_>>(), a.condition());
            } else { println!("t{t} dead: {:?}", b.obits.iter().find(|o| o.0 == id)); break; }
        }
        s.step(&mut b);
    }
}

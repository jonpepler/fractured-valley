//! Simple drivers for tests of the body and world books. **Not behaviour:** they see world truth
//! (which no mind may, 22.11) and exist only to exercise the books before minds are wired in.

use crate::body::{Food, Intent};
use crate::sim::{best_tissue, Brain, Sim};
use crate::units::*;
use fv_mind_lab::rng::hash;

/// Grazes the best tissue where it stands; when the tile is poor, walks to a random nearby point.
/// Rests at night.
pub struct Grazer;
impl Brain for Grazer {
    fn decide(&mut self, sim: &Sim, i: usize) -> Intent {
        let a = &sim.animals[i];
        let sp = a.species();
        let hour = ((sim.tick - crate::sim::EPOCH) % DAY) * 24 / DAY;
        if a.gut.total() * 10 > sp.food.gut_mg * 9 { return Intent::Rest; }
        let t = sim.valley.tile_at(a.x, a.y);
        // Worm-eaters go worming on a night the worms are up.
        if sp.food.diet.worms > 0 && sim.valley.worms_out(sim.day(), hour) && crate::world::Valley::worms_up(t) > 100 {
            return Intent::Forage { x: a.x, y: a.y, food: Food::Worms };
        }
        if !(5..21).contains(&hour) { return Intent::Rest; }
        let food = if sp.food.diet.voles > 0 && t.voles > 100 { Some(Food::Voles) }
            else if sp.food.diet.insects > 0 && t.insects > 100 { Some(Food::Insects) }
            else { best_tissue(sp, &sim.valley, a.x, a.y).filter(|&k| t.veg[k as usize] > sp.food.bite_mg * 20).map(|k| Food::Tissue(k as u8)) };
        match food {
            Some(f) => Intent::Forage { x: a.x, y: a.y, food: f },
            None => {
                let r = hash(sim.seed, sim.tick as u64 / 40, a.id as u64, 0xd71);
                let dx = (r % 4001) as i32 - 2000; let dy = ((r >> 16) % 4001) as i32 - 2000;
                Intent::Walk { x: a.x + dx, y: a.y + dy }
            }
        }
    }
}

/// A small wood in May, for checks of saves and hashes in the breeding season: great tits on eggs that hatch within days, with deer, hares
/// and foxes about, all with minds. (The valley is run to May empty, which is quick.)
pub fn nesting(seed: u64) -> (Sim, crate::brain::MindBrain) {
    use crate::species::*;
    let mut s = Sim::new(seed, 64, 64);
    while s.day() < 125 { s.step(&mut Grazer); }
    let (w, h) = (s.valley.width_cm() as u64, s.valley.height_cm() as u64);
    let mut k = 0u64;
    for (sp, n) in [(ROE_I, 3u32), (HARE_I, 4), (FOX_I, 2), (TIT_I, 10)] {
        for j in 0..n {
            k += 1;
            let at = |i, m: u64| (hash(seed, k, i, 0xf0) % m) as i32;
            s.place(sp, j % 2 == 0, ALL[sp as usize].family.mature_d + 100, at(1, w), at(2, h));
        }
    }
    let t = s.tick;
    for (j, a) in s.animals.iter_mut().filter(|a| a.sp == TIT_I && a.female).enumerate() { a.preg_n = 7; a.preg_due = t + DAY * (1 + j as u32 % 3); }
    s.close_books();
    let mut b = crate::brain::MindBrain::new();
    b.adopt(&s);
    (s, b)
}

/// **The gate valley**, which every valley result comes from (`examples/long.rs`): per km² 10 roe, 15 hares, 1 fox and 40 great tits (2 of each at the
/// least), grown, half of them female, placed by the seed, with the edge open. `minds` is `MindBrain::new()`, the game's animals, but in a trial.
pub fn gate_valley(seed: u64, size: i32, winter: crate::climate::Winter, mut minds: crate::brain::MindBrain) -> (Sim, crate::brain::MindBrain) {
    use crate::species::*;
    let mut s = Sim::new(seed, size, size);
    s.sw.open_edge = true;
    s.sw.winter = winter;
    let (w, h) = (s.valley.width_cm(), s.valley.height_cm());
    let km2 = (size as i64 * 8).pow(2) / 1_000_000;
    let mut k = 0u64;
    for (sp, per_km2) in [(ROE_I, 10i64), (HARE_I, 15), (FOX_I, 1), (TIT_I, 40)] {
        for j in 0..(per_km2 * km2).max(2) {
            k += 1;
            let x = (hash(seed, k, 1, 0xf0) % w as u64) as i32;
            let y = (hash(seed, k, 2, 0xf0) % h as u64) as i32;
            s.place(sp, j % 2 == 0, ALL[sp as usize].family.mature_d + 100, x, y);
        }
    }
    s.close_books();
    minds.adopt(&s);
    (s, minds)
}

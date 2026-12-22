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
        if a.gut.total() * 10 > sp.gut_mg * 9 { return Intent::Rest; }
        let t = sim.valley.tile_at(a.x, a.y);
        // Worm-eaters go worming on a night the worms are up.
        if sp.diet.worms > 0 && sim.valley.worms_out(sim.day(), hour) && crate::world::Valley::worms_up(t) > 100 {
            return Intent::Forage { x: a.x, y: a.y, food: Food::Worms };
        }
        if !(5..21).contains(&hour) { return Intent::Rest; }
        let food = if sp.diet.voles > 0 && t.voles > 100 { Some(Food::Voles) }
            else if sp.diet.insects > 0 && t.insects > 100 { Some(Food::Insects) }
            else { best_tissue(sp, &sim.valley, a.x, a.y).filter(|&k| t.veg[k as usize] > sp.bite_mg * 20).map(|k| Food::Tissue(k as u8)) };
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

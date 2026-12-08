//! Note 07: why people die of thirst, from a checkpoint: for each body dead of thirst still in its
//! slot, how far it was from the nearest water that had water, whether its mind knew a water place
//! within 24 hours' walk (as it believed), and how far its belief of where it was had drifted
//! from where it was (km). `cargo run --release --example wild_thirst -- CHECKPOINT`
use fv_mind_lab::wild::bridge::{cell, CELL, ORIGIN};
use fv_mind_lab::wild::world::Cause;
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let s = fv_mind_lab::wild::save::load(&std::fs::read(&a[1]).unwrap()).unwrap().sim;
    let w = &s.w;
    for (i, b) in w.bodies.iter().enumerate() {
        let Some((day, Cause::Thirst)) = b.died else { continue };
        let water = w.places.iter().filter(|q| q.what.water() && q.amount > 0).map(|q| ((q.x - b.x) as f64).hypot((q.y - b.y) as f64)).fold(f64::MAX, f64::min);
        let v = &s.folk[i];
        let (cx, cy) = (cell(v.mental.me.0), cell(v.mental.me.1));
        let knows = v.p.m.knows_way(0, 24, cx, cy);
        // Drift: where it believes it is against where it is, both from home (felt seconds × pace).
        let hut = &w.places[w.huts[b.village as usize].0];
        let (tx, ty) = ((b.x - hut.x) as f64, (b.y - hut.y) as f64);
        let k = b.pace as f64 / 1000.0;
        let (bx, by) = ((v.mental.me.0 - ORIGIN * CELL) as f64 * k, (v.mental.me.1 - ORIGIN * CELL) as f64 * k);
        println!("slot {i} uid {} day {day}", w.ext3.uid[i]); println!("   village {} {:.1} km from home, nearest water {:.1} km, knows water within 24 h {knows}, belief off by {:.1} km, wet {}", b.village, tx.hypot(ty) / 1000.0, water / 1000.0, (tx - bx).hypot(ty - by) / 1000.0, b.wet);
    }
}

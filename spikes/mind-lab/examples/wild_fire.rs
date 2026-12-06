//! A fire test: dry, windy weather, a fire lit 1.5 km upwind of village 0. Does the danger
//! channel's reflex move people, does the fire spread and jump, who is burnt?
//! `cargo run --release --example wild_fire -- MODE`
use fv_mind_lab::wild::sim::{Sim, Spec};
use fv_mind_lab::wild::fixed;
fn main() {
    let mode = std::env::args().nth(1).unwrap_or("once+sight+rh0+cons+free+grow+chores".into());
    let mut s = Sim::build(&Spec::new(&mode, 1, 1));
    let order: Vec<usize> = (0..s.folk.len()).collect();
    s.w.weather.dry = 950; s.w.weather.wind = 90;
    let hut = s.w.places[s.w.huts[0].0].clone();
    let (dx, dy) = fixed::along(s.w.weather.wind_from, 1_500);
    let p = s.w.terrain.patch_of(hut.x + dx as i32, hut.y + dy as i32) as u32;
    println!("lit: {}", s.w.ignite(p));
    for t in 0..240 {
        s.w.weather.dry = 950; s.w.weather.wind = 90; s.w.weather.wet = false;
        s.step(1, &order);
        if t % 30 == 29 {
            let refl: u64 = s.folk.iter().map(|v| v.mental.stats.reflexes).sum();
            let near = s.w.bodies.iter().filter(|b| b.village == 0 && b.alive && fixed::dist((b.x - hut.x) as i64, (b.y - hut.y) as i64) < 1500).count();
            let burnt = s.w.bodies.iter().filter(|b| b.died.is_some_and(|d| d.1 == fv_mind_lab::wild::world::Cause::Fire)).count();
            println!("{:>4} min: burning {} patches, burnt out {}, ember jumps {}, reflex flights {}, village 0 people within 1.5 km of the hut {}, burnt to death {}, pain>300 {}", (t + 1) * 4, s.w.burning.len(), s.w.stats.patches_burnt, s.w.stats.spotting, refl, near, burnt, s.w.bodies.iter().filter(|b| b.pain > 300).count());
        }
    }
}

//! The same hash on 1/2/4/8 threads and three orders, for any mode (a quick check for new modes).
//! `cargo run --release --example wild_det -- MODE SEED TICKS`
use fv_mind_lab::wild::sim::{Sim, Spec};
fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let mode = a.first().cloned().unwrap_or("once+sight+rh0+cons+free+grow+chores".into());
    let seed: u64 = a.get(1).and_then(|x| x.parse().ok()).unwrap_or(1);
    let ticks: usize = a.get(2).and_then(|x| x.parse().ok()).unwrap_or(200);
    let n = Sim::build(&Spec::new(&mode, seed, 1)).people();
    let id: Vec<usize> = (0..n).collect();
    let rev: Vec<usize> = (0..n).rev().collect();
    let mut shuf = id.clone();
    for i in 0..n { let j = (fv_mind_lab::rng::hash(9, i as u64, 0, 0x5f) % n as u64) as usize; shuf.swap(i, j); }
    let mut hs = vec![];
    for (t, o) in [(1, &id), (4, &id), (2, &rev), (8, &shuf)] {
        let mut s = Sim::build(&Spec::new(&mode, seed, 1));
        // `FIRE=1`: a fire lit 1.5 km upwind of village 0 in dry, windy weather (as wild_fire).
        let fire = std::env::var("FIRE").is_ok();
        if fire {
            let hut = s.w.places[s.w.huts[0].0].clone();
            let (dx, dy) = fv_mind_lab::wild::fixed::along(s.w.weather.wind_from, 1_500);
            let p = s.w.terrain.patch_of(hut.x + dx as i32, hut.y + dy as i32) as u32;
            s.w.ignite(p);
        }
        for _ in 0..ticks { if fire { s.w.weather.dry = 950; s.w.weather.wind = 90; s.w.weather.wet = false; } s.step(t, o); }
        hs.push(s.state_hash());
        println!("{t} threads: {:016x}", s.state_hash());
    }
    assert!(hs.iter().all(|&h| h == hs[0]), "hashes differ");
    println!("same");
}

//! Note 07: the autumn storers (`store2`) from a checkpoint: each hour, for each storer of a
//! village, its act, light, nuts carried, what it believes of nuts about, and how far from home.
//! `cargo run --release --example wild_storer -- CHECKPOINT [VILLAGE] [HOURS]`
use fv_mind_lab::wild::bridge::{JOB_NONE, JOB_WOOD};
use fv_mind_lab::wild::world::DAY_S;
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let mut s = fv_mind_lab::wild::save::load(&std::fs::read(&a[1]).unwrap()).unwrap().sim;
    let v: u8 = a.get(2).and_then(|x| x.parse().ok()).unwrap_or(0);
    let hours: u64 = a.get(3).and_then(|x| x.parse().ok()).unwrap_or(24);
    let who: Vec<usize> = (0..s.folk.len()).filter(|&i| s.w.bodies[i].alive && !s.w.bodies[i].wanderer && s.w.adult(i) && matches!(s.folk[i].mental.ext.job, JOB_NONE | JOB_WOOD) && s.w.bodies[i].village == v).collect();
    let order: Vec<usize> = (0..s.folk.len()).collect();
    let put0 = s.w.ext3.nuts_put;
    for t in 0..hours * 15 {
        s.step(1, &order);
        if t % 15 != 0 { continue; }
        let hut = &s.w.places[s.w.huts[v as usize].0];
        let line: Vec<String> = who.iter().filter(|&&i| s.w.bodies[i].alive).map(|&i| {
            let b = &s.w.bodies[i]; let f = &s.folk[i];
            let about = f.ext3.nuts_seen.iter().filter(|x| x.1 > 0).count();
            format!("[{:?} nuts {} about {}/{} {}m th{} hu{}]", b.act, s.w.ext3.nuts[i] / 1000, about, f.ext3.nuts_seen.len(), (((b.x - hut.x) as f64).hypot((b.y - hut.y) as f64)) as i64, f.mental.needs[0], f.mental.needs[1])
        }).collect();
        println!("h {:.0} light {}: {}", (s.w.t % DAY_S) as f64 / 3600.0, s.w.sky().level, line.join(" "));
    }
    println!("nuts put in all larders: {} MJ", (s.w.ext3.nuts_put - put0) / 1000);
}

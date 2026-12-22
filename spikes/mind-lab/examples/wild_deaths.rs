//! Note 07 (`wstats`): every death in a run's last checkpoint: day, cause, age, village, metres
//! from its hut, wetness, asleep, reserves. `cargo run --release --example wild_deaths -- CHECKPOINT [FROM_DAY]`
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let s = fv_mind_lab::wild::save::load(&std::fs::read(&a[1]).unwrap()).unwrap().sim;
    let from: u32 = a.get(2).and_then(|x| x.parse().ok()).unwrap_or(0);
    let off = s.w.day() - s.day();
    // (`senesce`: its old-age deaths are labelled senescence.)
    let c = |k: usize| if k == 5 && s.w.sw.senesce { "senescence" } else if k == 5 { "old" } else { fv_mind_lab::wild::world::Cause::ALL[k].name() };
    for (d, at) in s.w.ext3.deaths.iter().zip(s.w.ext4.died_at.iter()) {
        if d.day < from + off { continue; }
        println!("day {} {} age {:.0} village {} {:.1} km wet {} asleep {} fat {} MJ", d.day - off, c(d.cause as usize), d.age as f64 / 365.0, d.village, at.dist_m as f64 / 1000.0, at.wet, at.asleep, at.fat_mj);
    }
}

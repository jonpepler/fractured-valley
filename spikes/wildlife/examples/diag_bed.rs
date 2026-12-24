//! Where adults sleep: share of sleeping ticks by habitat, by species, over DAYS from CKPT.
use fv_wildlife::{body::Intent, save::load_run, species::ALL, units::DAY};
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let (mut s, mut b) = load_run(&std::fs::read(&a[1]).unwrap()).expect("ckpt");
    let mut t = [[0u64; 5]; 4]; let mut land = [0u64; 5];
    for x in &s.valley.tiles { land[x.hab as usize] += 1; }
    for _ in 0..a[2].parse::<u32>().unwrap() * DAY as u32 { s.step(&mut b);
        for x in s.animals.iter().filter(|x| x.age_d(s.tick) >= 100 && matches!(x.intent, Intent::Sleep)) { t[x.sp as usize][s.valley.tile_at(x.x, x.y).hab as usize] += 1; } }
    println!("per mille asleep in: water meadow open scrub wood");
    let sh = |v: &[u64; 5]| { let n: u64 = v.iter().sum::<u64>().max(1); v.map(|x| x * 1000 / n) };
    println!("  land         {:?}", sh(&land));
    for (i, sp) in ALL.iter().enumerate() { println!("  {:12} {:?}", sp.name, sh(&t[i])); }
}

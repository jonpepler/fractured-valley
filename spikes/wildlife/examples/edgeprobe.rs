//! The open edge's effect: the gate scenario for N days, open or closed, printing counts,
//! arrivals, departures and deaths every 15 days.
use fv_wildlife::brain::MindBrain;
use fv_wildlife::sim::Sim;
use fv_wildlife::species::*;
use fv_wildlife::units::*;
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let days: u32 = a.get(1).and_then(|s| s.parse().ok()).unwrap_or(120);
    let open = a.get(2).map(|s| s == "open").unwrap_or(true);
    let seed: u64 = a.get(3).and_then(|s| s.parse().ok()).unwrap_or(1);
    let size = 125;
    let mut s = Sim::new(seed, size, size);
    s.sw.open_edge = open;
    let (w, h) = (s.valley.width_cm(), s.valley.height_cm());
    let km2 = (size as i64 * 8).pow(2) / 1_000_000;
    let mut k = 0u64;
    for (sp, per) in [(ROE_I, 10i64), (HARE_I, 15), (FOX_I, 1), (TIT_I, 40)] {
        for j in 0..(per * km2).max(2) {
            k += 1;
            let x = (fv_mind_lab::rng::hash(seed, k, 1, 0xf0) % w as u64) as i32; let y = (fv_mind_lab::rng::hash(seed, k, 2, 0xf0) % h as u64) as i32;
            s.place(sp, j % 2 == 0, ALL[sp as usize].family.mature_d + 100, x, y);
        }
    }
    s.close_books();
    let mut b = MindBrain::new(); b.adopt(&s);
    for d in 1..=days {
        for _ in 0..DAY { s.step(&mut b); }
        if d % 15 == 0 { println!("day {d}: counts {:?} arrived {:?} left {:?} deaths {:?} births {:?}", [0u8,1,2,3].map(|x| s.count(x)), s.stats.arrived, s.stats.left, s.stats.deaths, s.stats.births); }
    }
}

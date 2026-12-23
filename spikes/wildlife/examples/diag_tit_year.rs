//! Diagnosis (WO26): when and at what age great tits starve. `diag_tit_year SEED SIZE DAYS`:
//! the gate founders (open edge, minds) run DAYS; every 15 days, the tits alive (young under
//! 300 days, adults), their mean fat (per mille of `fat_max`), the valley's insects and the seed
//! in scrub and wood (g dry), and tit hunger deaths since the last line by age (nestlings under
//! 20 days, fledglings 20–39, juveniles 40–299, adults).
use fv_wildlife::brain::MindBrain;
use fv_wildlife::sim::{Cause, Sim};
use fv_wildlife::species::*;
use fv_wildlife::units::*;
use fv_wildlife::world::{Habitat, Tissue};

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let seed: u64 = a.get(1).and_then(|s| s.parse().ok()).unwrap_or(3);
    let size: i32 = a.get(2).and_then(|s| s.parse().ok()).unwrap_or(64);
    let days: u32 = a.get(3).and_then(|s| s.parse().ok()).unwrap_or(365);
    let mut s = Sim::new(seed, size, size);
    s.sw.open_edge = true;
    let (w, h) = (s.valley.width_cm(), s.valley.height_cm());
    let km2 = ((size as i64 * 8).pow(2) / 1_000_000).max(1);
    let mut k = 0u64;
    for (sp, per_km2) in [(ROE_I, 10i64), (HARE_I, 15), (FOX_I, 1), (TIT_I, 40)] {
        for j in 0..(per_km2 * km2).max(2) {
            k += 1;
            let x = (fv_mind_lab::rng::hash(seed, k, 1, 0xf0) % w as u64) as i32;
            let y = (fv_mind_lab::rng::hash(seed, k, 2, 0xf0) % h as u64) as i32;
            s.place(sp, j % 2 == 0, ALL[sp as usize].mature_d + 100, x, y);
        }
    }
    s.close_books();
    let mut b = MindBrain::new();
    b.adopt(&s);
    let mut seen = 0usize;
    let (mut born, mut died) = (0u32, [0u32; 4]);
    println!("day  young adults fat‰  insects_g seed_g | born | starved nest fledg juv adult");
    for d in 0..days {
        for _ in 0..DAY { s.step(&mut b); }
        for e in &s.diag.life[seen..] {
            if e.sp != TIT_I { continue; }
            match e.cause {
                None => born += 1,
                Some(Cause::Hunger) => died[if e.age_d < 20 { 0 } else if e.age_d < 40 { 1 } else if e.age_d < 300 { 2 } else { 3 }] += 1,
                _ => {}
            }
        }
        seen = s.diag.life.len();
        if (d + 1) % 15 == 0 {
            let t = &ALL[TIT_I as usize];
            let tits: Vec<_> = s.animals.iter().filter(|x| x.sp == TIT_I).collect();
            let young = tits.iter().filter(|x| x.age_d(s.tick) < 300).count();
            let fat = if tits.is_empty() { 0 } else { tits.iter().map(|x| x.fat * 1000 / t.fat_max_mg).sum::<i64>() / tits.len() as i64 };
            let ins: i64 = s.valley.tiles.iter().map(|t| t.insects).sum();
            let seed_g: i64 = s.valley.tiles.iter().filter(|t| matches!(t.hab, Habitat::Scrub | Habitat::Wood)).map(|t| t.veg[Tissue::Seed as usize]).sum();
            println!("{:4} {:5} {:6} {:4} {:9} {:7} | {:4} | {:4} {:4} {:4} {:4}", s.doy(), young, tits.len() - young, fat, ins / 1000, seed_g / 1000, born, died[0], died[1], died[2], died[3]);
            born = 0; died = [0; 4];
        }
    }
}

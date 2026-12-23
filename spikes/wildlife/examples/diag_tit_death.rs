//! Diagnosis (WO26): what a great tit was doing in its last days before it starved.
//! `diag_tit_death SEED SIZE FROM_DAY DAYS CKPT`: the gate founders (open edge, minds) run to
//! FROM_DAY (saved to, or loaded from, CKPT), then DAYS on, tallying per tit and day the ticks of
//! each intent (forage insects / seed / other, walk, sleep, rest or alert, flee) and its fat at
//! the day's end; at each tit's death of hunger its age, sex, lean against its peak and its last
//! three days.
use fv_wildlife::body::{Food, Intent};
use fv_wildlife::brain::MindBrain;
use fv_wildlife::save::{load_run, save_run};
use fv_wildlife::sim::{Cause, Sim};
use fv_wildlife::species::*;
use fv_wildlife::units::*;
use std::collections::BTreeMap;

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let seed: u64 = a.get(1).and_then(|s| s.parse().ok()).unwrap_or(3);
    let size: i32 = a.get(2).and_then(|s| s.parse().ok()).unwrap_or(64);
    let from: u32 = a.get(3).and_then(|s| s.parse().ok()).unwrap_or(145);
    let days: u32 = a.get(4).and_then(|s| s.parse().ok()).unwrap_or(30);
    let ck = a.get(5).cloned().unwrap_or_else(|| "tit.ckpt".into());
    let (mut s, mut b) = if let Ok(bytes) = std::fs::read(&ck) { load_run(&bytes).expect("ckpt") } else {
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
        while s.day() < from { s.step(&mut b); }
        std::fs::write(&ck, save_run(&s, &b)).unwrap();
        (s, b)
    };
    // id -> days of [ins, seed, other food, walk, sleep, rest/alert, flee, fat at end]
    let mut log: BTreeMap<u32, Vec<[i64; 8]>> = BTreeMap::new();
    let mut seen = s.diag.life.len();
    let mut deaths = 0;
    let mut by_age: BTreeMap<u32, u32> = BTreeMap::new();
    for _ in 0..days {
        let mut today: BTreeMap<u32, [i64; 8]> = BTreeMap::new();
        for _ in 0..DAY {
            s.step(&mut b);
            for x in s.animals.iter().filter(|x| x.sp == TIT_I) {
                let r = today.entry(x.id).or_default();
                let c = match x.intent {
                    Intent::Forage { food: Food::Insects, .. } => 0,
                    Intent::Forage { food: Food::Tissue(4), .. } => 1,
                    Intent::Forage { .. } => 2,
                    Intent::Walk { .. } => 3,
                    Intent::Sleep => 4,
                    Intent::Rest | Intent::Alert => 5,
                    _ => 6,
                };
                r[c] += 1; r[7] = x.fat;
            }
            for e in &s.diag.life[seen..] {
                if e.sp != TIT_I || e.cause != Some(Cause::Hunger) { continue; }
                deaths += 1;
                *by_age.entry(e.age_d / 10 * 10).or_default() += 1;
                if deaths <= 12 {
                    let tod = (s.tick - fv_wildlife::sim::EPOCH) % DAY * 24 / DAY;
                    println!("day {} {:02}h: tit {} died aged {} d", s.day(), tod, e.id, e.age_d);
                    if let Some(v) = log.get(&e.id) { for d in v.iter().rev().take(3) { println!("   ins {:4} seed {:4} oth {:4} walk {:4} sleep {:4} rest {:4} flee {:4} fat {:5}", d[0], d[1], d[2], d[3], d[4], d[5], d[6], d[7]); } }
                    if let Some(d) = today.get(&e.id) { println!("   today ins {:4} seed {:4} oth {:4} walk {:4} sleep {:4} rest {:4} flee {:4} fat {:5}", d[0], d[1], d[2], d[3], d[4], d[5], d[6], d[7]); }
                }
            }
            seen = s.diag.life.len();
        }
        for (id, r) in today { log.entry(id).or_default().push(r); }
    }
    println!("hunger deaths {deaths}; by age (10-day classes) {by_age:?}");
}

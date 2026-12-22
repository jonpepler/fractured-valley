//! Every kill in a gate-scenario run: prey species, age, what it and the fox were doing the tick
//! before, and how far apart they started.
use fv_wildlife::body::Intent;
use fv_wildlife::brain::MindBrain;
use fv_wildlife::sim::{Cause, Sim};
use fv_wildlife::species::*;
use fv_wildlife::units::*;
fn main() {
    let days: u32 = std::env::args().nth(1).and_then(|s| s.parse().ok()).unwrap_or(60);
    let seed = 1u64; let size = 125;
    let mut s = Sim::new(seed, size, size);
    let (w, h) = (s.valley.width_cm(), s.valley.height_cm());
    let km2 = (size as i64 * 8).pow(2) / 1_000_000;
    let mut k = 0u64;
    for (sp, per) in [(ROE_I, 10i64), (HARE_I, 15), (FOX_I, 1), (TIT_I, 40)] {
        for j in 0..(per * km2).max(2) { k += 1;
            let x = (fv_mind_lab::rng::hash(seed, k, 1, 0xf0) % w as u64) as i32; let y = (fv_mind_lab::rng::hash(seed, k, 2, 0xf0) % h as u64) as i32;
            s.place(sp, j % 2 == 0, ALL[sp as usize].mature_d + 100, x, y); }
    }
    s.close_books();
    let mut b = MindBrain::new(); b.adopt(&s);
    let mut seen = 0;
    for _ in 0..days * DAY {
        let before = s.animals.clone();
        s.step(&mut b);
        while seen < b.obits.len() {
            let (id, cause, _) = b.obits[seen].clone(); seen += 1;
            if cause != Cause::Killed { continue; }
            let p = before.iter().find(|a| a.id == id).unwrap();
            let f = before.iter().filter(|a| a.sp == FOX_I && matches!(s.animals.iter().find(|x| x.id == a.id).map(|x| x.intent), Some(Intent::Chase { target }) if target == id)).next();
            let fd = f.map(|f| dist(f.x, f.y, p.x, p.y) / 100);
            println!("day {} {} age {} d lean {}‰ was {:?} wounds {} | fox before {:?} start {:?} m", s.day(), ALL[p.sp as usize].name, p.age_d(s.tick), p.lean * 1000 / ALL[p.sp as usize].lean_mg, p.intent, p.wounds, f.map(|f| f.intent), fd);
        }
    }
}

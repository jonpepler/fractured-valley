//! Diagnosis (WO26): at 23:00 on day N, every great tit: asleep or not, its habitat, whether a
//! thicket patch is in its percepts at its own cell, its last think's why and mods.
use fv_wildlife::body::Intent;
use fv_wildlife::brain::{MindBrain, PATCH};
use fv_wildlife::sim::Sim;
use fv_wildlife::species::*;
use fv_wildlife::units::*;
fn main() {
    let days: u32 = std::env::args().nth(1).and_then(|s| s.parse().ok()).unwrap_or(10);
    let seed = 1u64; let size = 125;
    let mut s = Sim::new(seed, size, size);
    let (w, h) = (s.valley.width_cm(), s.valley.height_cm());
    let km2 = (size as i64 * 8).pow(2) / 1_000_000;
    let mut k = 0u64;
    for (sp, per_km2) in [(ROE_I, 10i64), (HARE_I, 15), (FOX_I, 1), (TIT_I, 40)] {
        for j in 0..(per_km2 * km2).max(2) {
            k += 1;
            let x = (fv_mind_lab::rng::hash(seed, k, 1, 0xf0) % w as u64) as i32; let y = (fv_mind_lab::rng::hash(seed, k, 2, 0xf0) % h as u64) as i32;
            s.place(sp, j % 2 == 0, ALL[sp as usize].mature_d + 100, x, y);
        }
    }
    s.close_books();
    let mut b = MindBrain::new();
    b.adopt(&s);
    for _ in 0..days * DAY + DAY * 23 / 24 { s.step(&mut b); }
    let p = b.patches.as_ref().unwrap();
    for a in s.animals.iter().filter(|a| a.sp == TIT_I) {
        let wd = b.minds.iter().find(|w| w.id == a.id).unwrap();
        let (tx, ty) = s.valley.tile_of(a.x, a.y);
        let pi = ((ty / PATCH) * p.pw + tx / PATCH) as usize;
        let cov_here = p.cover[pi];
        let shelter_seen = wd.mind.last.percepts.iter().any(|q| q.kind == 10);
        println!("tit {:3} {:5} {:?} cover-here {:3} thicket-percept {} nap {} hunger {} fatigue {} arousal {} stress {} | {}", a.id, if matches!(a.intent, Intent::Sleep) { "SLEEP" } else { "awake" },
            s.valley.tile_at(a.x, a.y).hab, cov_here, shelter_seen, wd.mind.napping, wd.mind.mods.hunger, wd.mind.mods.fatigue, wd.mind.mods.arousal, wd.mind.mods.stress, wd.mind.last.why);
        if !matches!(a.intent, Intent::Sleep) {
            let m = &wd.mind;
            println!("    ws {:?}", m.last.ws.iter().map(|&n| m.name(n)).collect::<Vec<_>>());
            println!("    scores {:?}", m.last.scores.iter().map(|(n, a, f)| (m.name(*n), *a, *f)).collect::<Vec<_>>());
            println!("    percepts {:?}", m.last.percepts.iter().map(|q| (q.kind, q.x, q.y, q.place)).collect::<Vec<_>>());
        }
    }
}

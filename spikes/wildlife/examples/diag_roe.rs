//! Roe deer under patch foraging, day by day (WO26 diagnosis): feeding ticks, what a bite finds,
//! estimated intake against need, food and habitat use by time of day, patches used, gut full.
use fv_wildlife::body::{Food, Intent};
use fv_wildlife::brain::MindBrain;
use fv_wildlife::sim::Sim;
use fv_wildlife::species::*;
use fv_wildlife::units::*;
use std::collections::BTreeSet;
fn main() {
    let args: Vec<String> = std::env::args().collect();
    let days: u32 = args.get(1).and_then(|s| s.parse().ok()).unwrap_or(30);
    let seed: u64 = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(1);
    let size = 125;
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
    s.sw.patch_foraging = !args.iter().any(|a| a == "off");
    let mut b = MindBrain::new();
    b.bounded = args.iter().any(|a| a == "bounded");
    b.adopt(&s);
    // Habitat by period: night (21–4), dawn (4–8), day (8–16), dusk (16–21); x [meadow, open, scrub, wood] x [forage, other].
    for d in 0..days {
        let mut forage = 0u64; let mut full = 0u64; let mut pm_sum = 0i64; let mut est = 0i64; let mut ticks = 0u64;
        let mut kinds = [0u64; 5]; let mut hab = [[[0u64; 2]; 4]; 4];
        let mut patches: BTreeSet<(u32, u32)> = BTreeSet::new();
        for _ in 0..DAY {
            s.step(&mut b);
            let hr = ((s.tick - fv_wildlife::sim::EPOCH) % DAY) * 24 / DAY;
            let per = match hr { 4..=7 => 1, 8..=15 => 2, 16..=20 => 3, _ => 0 };
            for a in s.animals.iter().filter(|a| a.sp == ROE_I) {
                ticks += 1;
                let (tx, ty) = s.valley.tile_of(a.x, a.y);
                let ti = s.valley.idx(tx, ty);
                let hb = s.valley.tiles[ti].hab as usize;
                let fo = matches!(a.intent, Intent::Forage { .. });
                if hb >= 1 { hab[per][hb - 1][if fo { 0 } else { 1 }] += 1; }
                patches.insert((a.id, (ty / 4 * 1000 + tx / 4) as u32));
                if let Intent::Forage { food: Food::Tissue(t), .. } = a.intent {
                    forage += 1;
                    let sp = a.species();
                    let room = (sp.gut_mg - a.gut.total()).max(0);
                    let bite = (sp.bite_mg * a.lean / sp.lean_mg.max(1)).max(1).min(room);
                    if bite == 0 { full += 1; }
                    let fk = [0usize, 1, 1, 1, 2][t as usize];
                    kinds[fk] += 1;
                    let dd = findable(s.valley.tiles[ti].veg[t as usize], s.valley.searched_at(ti, search_slot(ROE_I, fk), s.tick));
                    let pm = intake_pm(ROE_I, fk, dd);
                    pm_sum += pm; est += bite * pm / 1000;
                }
            }
        }
        let roe: Vec<_> = s.animals.iter().filter(|a| a.sp == ROE_I).collect();
        let n = roe.len().max(1) as f64;
        let cond = roe.iter().map(|a| a.condition()).sum::<i64>() as f64 / n;
        let need_g = ALL[0].fmr_j_day as f64 / (Sub::Plant.energy() as f64 * ALL[0].assim_plant as f64 / 1000.0) / 1000.0 * 1000.0;
        let fed: f64 = b.minds.iter().filter(|m| roe.iter().any(|a| a.id == m.id)).map(|m| m.fed.len() as f64).sum::<f64>() / n;
        println!("day {:2}: cond {:.0} | forage {:.1} h/roe, gut full {:.0}%, bite finds {:.0}‰, est intake {:.0} g/roe (need ~{:.0} g) | kinds g/b/s {:?} | patches/roe {:.1} fed {:.1}",
            d + 1, cond, forage as f64 / n / 240.0, full as f64 * 100.0 / forage.max(1) as f64, pm_sum as f64 / forage.max(1) as f64, est as f64 / n / 1000.0, need_g, [kinds[0], kinds[1], kinds[2]], patches.len() as f64 / n, fed);
        if d + 1 == days || d == 0 { println!("   habitat [night, dawn, day, dusk] x [meadow, open, scrub, wood] x [forage, other] share of roe-ticks %: {:?}", hab.iter().map(|p| p.iter().map(|x| [(x[0] * 1000 / ticks.max(1)) as f64 / 10.0, (x[1] * 1000 / ticks.max(1)) as f64 / 10.0]).collect::<Vec<_>>()).collect::<Vec<_>>()); }
    }
}

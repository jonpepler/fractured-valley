//! Diagnosis: what foxes try to eat and get, with or without patch foraging.
//! `diag_pfox DAYS SEED [foraging]`. Per fox per day: ticks by intent/food, mg got by food,
//! mean intake share and searched share on vole ticks, rate_avg, condition.
use fv_wildlife::body::{Food, Intent};
use fv_wildlife::brain::MindBrain;
use fv_wildlife::sim::{Sim, EPOCH};
use fv_wildlife::species::*;
use fv_wildlife::units::*;
use std::collections::BTreeMap;
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let days: u32 = a.get(1).and_then(|s| s.parse().ok()).unwrap_or(20);
    let seed: u64 = a.get(2).and_then(|s| s.parse().ok()).unwrap_or(1);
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
    let mut b = MindBrain::new();
    s.sw.patch_foraging = a.iter().skip(3).any(|x| x == "foraging");
    b.adopt(&s);
    for d in 0..days {
        let mut tally: BTreeMap<String, u64> = Default::default();
        let mut got: BTreeMap<String, i64> = Default::default();
        let (mut vt, mut vpm, mut vs, mut vd) = (0i64, 0i64, 0i64, 0i64);
        let mut hours = [0u32; 24];
        for _ in 0..DAY {
            let pre: Vec<(u32, i64, Intent)> = s.animals.iter().filter(|x| x.sp == FOX_I).map(|x| (x.id, x.gut.total(), x.intent)).collect();
            s.step(&mut b);
            let hr = ((s.tick - EPOCH) % DAY * 24 / DAY) as usize;
            for &(id, g0, _) in &pre {
                let Some(i) = s.index_of(id) else { continue };
                let f = &s.animals[i];
                let wl = b.minds.iter().find(|m| m.id == id);
                let quest = wl.is_some_and(|m| m.quest.is_some());
                let key = match f.intent {
                    Intent::Forage { food, .. } => format!("F:{:?}", food).split('(').next().unwrap().to_string(),
                    Intent::Walk { .. } => if quest { "Walk/quest".into() } else { "Walk".into() },
                    other => format!("{:?}", other).split(|c: char| c == ' ' || c == '{').next().unwrap().to_string(),
                };
                if matches!(f.intent, Intent::Forage { .. }) { hours[hr] += 1; }
                *tally.entry(key.clone()).or_default() += 1;
                let dg = f.gut.total() - g0;
                if dg > 0 { *got.entry(key).or_default() += dg; }
                if let Intent::Forage { food: Food::Voles, .. } = f.intent {
                    let t = s.valley.tile_at(f.x, f.y);
                    let (tx, ty) = s.valley.tile_of(f.x, f.y);
                    let sh = s.valley.searched_at(s.valley.idx(tx, ty), 3, s.tick);
                    let dd = findable(t.voles, sh);
                    vt += 1; vpm += intake_pm(FOX_I, 3, dd); vs += sh; vd += t.voles;
                }
            }
        }
        let foxes: Vec<String> = s.animals.iter().filter(|x| x.sp == FOX_I).map(|x| { let ra = b.minds.iter().find(|m| m.id == x.id).map_or(0, |m| m.rate_avg); format!("id{} c{} ra{}", x.id, x.condition(), ra) }).collect();
        println!("day {} {:?}", d + 1, foxes);
        println!("  ticks {:?}", tally);
        println!("  got   {:?}", got);
        if vt > 0 { println!("  voles: ticks {} mean pm {} searched {} live mg {}", vt, vpm / vt, vs / vt, vd / vt); }
        println!("  forage by hour {:?}", hours);
        println!("  eaten {:?}", s.diag.eaten[FOX_I as usize]);
    }
}

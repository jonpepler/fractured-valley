//! Diagnosis (WO26 fox foods): what foxes do on nights the worms are up, in the gate scenario
//! (long.rs founders). `diag_worms SEED DAYS`.
use fv_wildlife::body::{Food, Intent};
use fv_wildlife::brain::{kind, MindBrain};
use fv_wildlife::sim::{Sim, EPOCH};
use fv_wildlife::species::*;
use fv_wildlife::units::*;
use fv_wildlife::world::Valley;
use std::collections::BTreeMap;

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let seed: u64 = a[1].parse().unwrap();
    let days: u32 = a[2].parse().unwrap();
    let size = 125;
    let mut s = Sim::new(seed, size, size);
    s.sw.open_edge = true;
    let (w, h) = (s.valley.width_cm(), s.valley.height_cm());
    let km2 = (size as i64 * 8).pow(2) / 1_000_000;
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
    let mut c: BTreeMap<String, u64> = Default::default();
    let mut why: BTreeMap<String, u64> = Default::default();
    for _ in 0..days * DAY {
        s.step(&mut b);
        let hour = (s.tick - EPOCH) % DAY * 24 / DAY;
        let out = s.valley.worms_out(s.day(), hour);
        for f in s.animals.iter().filter(|x| x.sp == FOX_I) {
            let n = if out { "out" } else if fv_wildlife::world::worm_hour(hour) { "dry night" } else { "day" };
            *c.entry(format!("{n}: ticks")).or_default() += 1;
            let t = s.valley.tile_at(f.x, f.y);
            *c.entry(format!("{n}: on {:?}", t.hab)).or_default() += 1;
            let it = match f.intent { Intent::Forage { food: Food::Worms, .. } => "forage worms".to_string(), Intent::Forage { food, .. } => format!("forage {food:?}"), i => format!("{i:?}").split([' ', '{']).next().unwrap().to_string() };
            *c.entry(format!("{n}: {it}")).or_default() += 1;
            *c.entry(format!("fox {} {n}: {it}", f.id)).or_default() += 1;
            if s.tick % (DAY / 2) == 0 && s.day() >= 10 { let wd = b.minds.iter().find(|w| w.id == f.id).unwrap(); let t = s.valley.tile_at(f.x, f.y); let (tx, ty) = s.valley.tile_of(f.x, f.y); let mut pf = [0i64; 4]; for yy in (ty/4)*4..(ty/4)*4+4 { for xx in (tx/4)*4..(tx/4)*4+4 { if xx < size && yy < size { let u = &s.valley.tiles[s.valley.idx(xx, yy)]; pf[0] = pf[0].max(u.voles); pf[1] = pf[1].max(u.insects); pf[2] = pf[2].max(u.veg[5]); pf[3] = pf[3].max(Valley::worms_up(u)); } } } println!("d{} h{hour} fox {} fat {} hunger {} at ({},{}) {:?} intent {:?} patch best voles/ins/fruit/worms {:?} why {} | percepts {:?}", s.day(), f.id, f.fat, wd.mind.mods.hunger, f.x/3200, f.y/3200, t.hab, f.intent, pf, wd.mind.last.why, wd.mind.last.percepts.iter().map(|p| (p.kind, p.x, p.y)).collect::<Vec<_>>()); }
            if out && Valley::worms_up(t) > 0 { *c.entry(format!("{n}: worms underfoot")).or_default() += 1; }
            let wd = b.minds.iter().find(|w| w.id == f.id).unwrap();
            if out && wd.mind.last.percepts.iter().any(|p| p.kind == u16::from(kind::WORMS)) { *c.entry(format!("{n}: worms in last percepts")).or_default() += 1; }
            if out { let k: String = wd.mind.last.why.split(|c: char| c == '(' || c.is_ascii_digit() || c == ':').next().unwrap_or("").trim().to_string(); *why.entry(k).or_default() += 1; }
        }
    }
    for (k, v) in &c { println!("{k:40} {v}"); }
    println!("why (worm nights): {why:?}");
    let fx = FOX_I as usize;
    println!("eaten g {:?} carried {:?} deaths {:?}", s.diag.eaten[fx].map(|x| x / 1000), s.diag.carried[fx], s.stats.deaths[fx]);
    for f in s.animals.iter().filter(|x| x.sp == FOX_I) { println!("fox {} fat {} cond {}", f.id, f.fat, f.condition()); }
}

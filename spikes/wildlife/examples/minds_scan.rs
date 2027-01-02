//! Find stretches worth filming in a warmed-up valley of minds (from `minds_warm`): loads
//! `dir/day-<from>.bin`, steps to `to`, and lists for each kind of scene the longest runs of
//! one animal doing it, with the tick to start `record --minds` at and its mind's `why`.
//!
//! ```bash
//! cargo run --release --example minds_scan -- <dir> <from doy> <to doy>
//! ```
//! Scenes: `fox-voles` (a fox foraging voles), `chase` (a fox chasing an animal; the prey's
//! intents during it), `hare-graze` (a hare grazing grass by day), `roe-edge` (a roe deer
//! browsing in scrub or wood within 16 m of open ground or meadow, by day), `tit-roost` (a tit
//! going to sleep in cover between 17:00 and 23:00, the run counted back over the ticks before it),
//! `fox-carry` (a fox with food in its mouth for its family, on the move),
//! `pounce` (each tick in which a view draws a fox pouncing on a vole, `draw::mousing`),
//! `tit-feed` (a tit with nestlings foraging insects, by day; chick feeds counted).
use fv_wildlife::body::{Food, Intent};
use fv_draw::Figure;
use fv_wildlife::brain::MindBrain;
use fv_wildlife::save::load_run;
use fv_wildlife::sim::{Sim, EPOCH};
use fv_wildlife::species::*;
use fv_wildlife::units::*;
use fv_wildlife::world::{Habitat, COVER};
use std::collections::HashMap;

#[derive(Clone)]
struct Run { scene: &'static str, id: u32, sp: u8, start: u32, len: u32, moved: u32, extra: String, why: String, other: Option<u32> }

fn hour(t: u32) -> u32 { (t - EPOCH) % DAY * 24 / DAY }
fn clock(t: u32) -> String { let s = (t - EPOCH) % DAY * TICK_S as u32; format!("{:02}:{:02}", s / 3600, s / 60 % 60) }
fn why(b: &MindBrain, id: u32) -> String { b.minds.iter().find(|w| w.id == id).map(|w| w.mind.last.why.clone()).unwrap_or_default() }

fn edge(s: &Sim, x: i32, y: i32) -> bool {
    let (tx, ty) = s.valley.tile_of(x, y);
    let h = s.valley.tiles[s.valley.idx(tx, ty)].hab;
    if !matches!(h, Habitat::Scrub | Habitat::Wood) { return false }
    for dy in -2..=2 { for dx in -2..=2 {
        let (nx, ny) = (tx + dx, ty + dy);
        if nx < 0 || ny < 0 || nx >= s.valley.w || ny >= s.valley.h { continue }
        if matches!(s.valley.tiles[s.valley.idx(nx, ny)].hab, Habitat::Meadow | Habitat::Open) { return true }
    }}
    false
}

fn scene_of(s: &Sim, i: usize) -> Option<(&'static str, Option<u32>)> {
    let a = &s.animals[i];
    let day = (6..20).contains(&hour(s.tick));
    match (a.sp, a.intent) {
        (FOX_I, _) if a.load.total() > 0 && a.moved > 0 => Some(("fox-carry", None)),
        (FOX_I, Intent::Forage { food: Food::Voles, .. }) => Some(("fox-voles", None)),
        (FOX_I, Intent::Chase { target }) => Some(("chase", Some(target))),
        (HARE_I, Intent::Forage { food: Food::Tissue(0), .. }) if day => Some(("hare-graze", None)),
        (ROE_I, Intent::Forage { food: Food::Tissue(1..=3), .. }) if day && edge(s, a.x, a.y) => Some(("roe-edge", None)),
        (ROE_I, Intent::Forage { .. }) if day => Some(("roe-forage", None)),
        (TIT_I, Intent::Forage { .. }) if day && a.mature(s.tick) && s.animals.iter().any(|c| c.mother == Some(a.id) && c.age_d(s.tick) < fv_wildlife::species::TIT.family.nest_d) => Some(("tit-feed", None)),
        _ => None,
    }
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let dir = std::path::PathBuf::from(&a[1]);
    let (from, to): (u32, u32) = (a[2].parse().unwrap(), a[3].parse().unwrap());
    let (mut s, mut b) = load_run(&std::fs::read(dir.join(format!("day-{from}.bin"))).unwrap()).unwrap();
    let mut open: HashMap<u32, Run> = HashMap::new();
    let mut done: Vec<Run> = vec![];
    let mut feeds: HashMap<u32, u32> = HashMap::new();
    let mut prev_sleep: HashMap<u32, bool> = HashMap::new();
    while s.doy() < to {
        let guts: Vec<(u32, Option<u32>, i64)> = s.animals.iter().filter(|c| c.sp == TIT_I && c.age_d(s.tick) < fv_wildlife::species::TIT.family.nest_d).map(|c| (c.id, c.mother, c.gut.total())).collect();
        let tick0 = s.tick;
        let from: HashMap<u32, (i32, i32, Figure)> = s.animals.iter().filter(|c| c.sp == FOX_I).map(|c| (c.id, (c.x, c.y, fv_wildlife::draw::animal_figure(&s, c)))).collect();
        s.step(&mut b);
        for (id, mg) in fv_wildlife::draw::mousers(&s) {
            let an = &s.animals[s.index_of(id).unwrap()];
            let Some((x, y, was)) = from.get(&id) else { continue };
            let (dx, dy) = ((an.x - x) as f32, (an.y - y) as f32);
            let f = fv_wildlife::draw::animal_figure(&s, an);
            if fv_wildlife::draw::mousing(was, &f, tick0, mg, 12.0, 0.5).is_some() {
                done.push(Run { scene: "pounce", id, sp: FOX_I, start: tick0, len: 1, moved: 0, extra: format!("ate {mg} mg, on {:?}, went {} m, {}", s.valley.tile_at(an.x, an.y).hab, dx.hypot(dy).round() / 100.0, if (dx - dy).abs() > 2.0 * (dx + dy).abs() { "across the view" } else { "toward or away" }), why: why(&b, id), other: None });
            }
        }
        // Chick feeds this tick, by parent.
        for (cid, m, g0) in &guts {
            if let (Some(m), Some(ci)) = (m, s.index_of(*cid)) { if s.animals[ci].gut.total() > *g0 + 5 { *feeds.entry(*m).or_default() += 1 } }
        }
        let tick = s.tick;
        let mut seen = vec![];
        for i in 0..s.animals.len() {
            let an = &s.animals[i];
            let id = an.id;
            // Tit roosting: asleep in cover in the evening, having been awake last tick.
            let asleep = matches!(an.intent, Intent::Sleep);
            let was = prev_sleep.insert(id, asleep).unwrap_or(true);
            if an.sp == TIT_I && asleep && !was && (17..23).contains(&hour(tick)) {
                let cov = COVER[s.valley.tile_at(an.x, an.y).hab as usize];
                done.push(Run { scene: "tit-roost", id, sp: TIT_I, start: tick.saturating_sub(20), len: 20, moved: 0, extra: format!("cover {cov} on {:?}", s.valley.tile_at(an.x, an.y).hab), why: why(&b, id), other: None });
            }
            let sc = scene_of(&s, i);
            seen.push(id);
            let cont = matches!((open.get(&id), sc), (Some(r), Some((n, o))) if r.scene == n && r.other == o);
            if cont {
                let r = open.get_mut(&id).unwrap();
                r.len += 1;
                if an.moved > 0 { r.moved += 1 }
                if let Some(o) = r.other { if let Some(j) = s.index_of(o) { r.extra += &format!("{:?}/", short(&s.animals[j].intent)) } else { r.extra += "gone/" } }
                if r.scene == "fox-carry" { r.extra = format!("{} mg, moved {} cm this tick, {:?}", an.load.total(), an.moved, s.valley.tile_at(an.x, an.y).hab) }
                if r.scene == "tit-feed" { r.extra = format!("feeds {} food {:?}", feeds.get(&id).copied().unwrap_or(0), an.intent) }
                if r.scene == "roe-forage" { r.extra = format!("{:?} on {:?} edge {}", an.intent, s.valley.tile_at(an.x, an.y).hab, edge(&s, an.x, an.y)) }
            } else {
                if let Some(r) = open.remove(&id) { done.push(r) }
                if let Some((n, o)) = sc {
                    let mut extra = String::new();
                    if let Some(o) = o { if let Some(j) = s.index_of(o) { extra = format!("prey {} {}: {:?}/", ALL[s.animals[j].sp as usize].name, o, short(&s.animals[j].intent)) } }
                    if n == "tit-feed" { feeds.insert(id, 0); }
                    open.insert(id, Run { scene: n, id, sp: an.sp, start: tick, len: 1, moved: (an.moved > 0) as u32, extra, why: why(&b, id), other: o });
                }
            }
        }
        open.retain(|id, r| { let keep = seen.contains(id); if !keep { done.push(r.clone()) } keep });
    }
    done.extend(open.into_values());
    for scene in ["fox-voles", "fox-carry", "pounce", "chase", "hare-graze", "roe-edge", "roe-forage", "tit-roost", "tit-feed"] {
        let mut v: Vec<&Run> = done.iter().filter(|r| r.scene == scene).collect();
        v.sort_by_key(|r| std::cmp::Reverse(if scene == "chase" { r.len * 10 + r.extra.matches("Flee").count() as u32 * 20 } else { r.moved * 2 + r.len }));
        println!("== {scene}: {} runs", v.len());
        for r in v.iter().take(if scene == "pounce" { 60 } else { 8 }) {
            let d = (r.start - EPOCH) / DAY % YEAR_D;
            let e: String = r.extra.chars().take(160).collect();
            println!("  start tick {} (doy {d} {}) id {} {} len {} moved {} | {e} | why: {}", r.start, clock(r.start), r.id, ALL[r.sp as usize].name, r.len, r.moved, r.why);
        }
    }
}

fn short(i: &Intent) -> String { format!("{:?}", i).split(|c: char| c == ' ' || c == '{').next().unwrap().to_string() }

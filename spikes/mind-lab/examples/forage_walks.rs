//! forage_walks: two counters for foraging from hunger (store
//! `research/mind-lab/hunger-foraging-design.md`; a measure: reads the sim between ticks, changes
//! nothing, so every hash is unchanged). Run a mode with and without `emptyfade` to compare.
//!
//! (a) **Walks that end at a place found empty.** A walk is a villager's body act `WalkTo(h)` to a
//!     place (`World::places`); it ends when the act changes. One that ends within `AT_M` of its
//!     place is an arrival, and an arrival where the place holds nothing (`amount <= 0` or gone) is
//!     found empty. Counted per day, food places (`What::food`) and water (lakes, reaches, springs,
//!     wells, stores) apart.
//! (b) **Morning departures at a season turn.** A food walk set off is a `WalkTo` a food place
//!     from any other act. Each sim day starts at 06:00 (the world's start); its morning is the
//!     first `MORNING_H` hours. Per village and day: adults (12+, not wanderers) alive, adults whose
//!     season band (`MentalExt10::band`, the mind's own, from the day lengths it senses: what
//!     `emptyfade`'s notes are kept by) changed since the day before, adults who set off on a food
//!     walk that morning, and their first departures (minutes after 06:00: first, median, last,
//!     and the interquartile range). The world's own turns (equinoxes and solstices, `doy` 0, 91,
//!     182, 274) are marked too. Bunched: many set off, inside a short span; spread: few, or a long
//!     span.
//!
//! usage: forage_walks new:MODE:SEED DAYS
use fv_mind_lab::wild::sense::Act;
use fv_mind_lab::wild::sim::{expand_mode, Sim, Spec};
use fv_mind_lab::wild::world::{What, ADULT_D, DAY_S, TICK, YEAR_D};
use std::collections::HashMap;

/// An arrival: the walk ended within this of its place (m; the world's units are metres).
const AT_M: i64 = 50;
/// The morning: the first hours of a sim day (from 06:00).
const MORNING_H: u64 = 6;

#[derive(Default, Clone, Copy)]
struct Walk { food: u64, food_at: u64, food_empty: u64, water: u64, water_at: u64, water_empty: u64 }

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let days: u64 = a[2].parse().unwrap();
    let (m, seed) = a[1].strip_prefix("new:").expect("new:MODE:SEED").rsplit_once(':').unwrap();
    let mut s = Sim::build(&Spec::new(&expand_mode(m), seed.parse().unwrap(), days as u32));
    let per_day = DAY_S / TICK;
    let morning = MORNING_H * 3600 / TICK;
    // Per body: the place being walked to (index), as last seen.
    let mut going: Vec<Option<usize>> = vec![];
    let mut keys: HashMap<u64, usize> = HashMap::new();
    let mut band: Vec<Option<u8>> = vec![];
    let mut tot = Walk::default();
    // (turn day?, adults, set off, span of departures (min)) per village-day, for the summary.
    let mut vd: Vec<(bool, usize, usize, Option<u64>)> = vec![];
    println!("# forage_walks {} seed {seed} {days} days (AT_M {AT_M} m, morning {MORNING_H} h from 06:00)", m);
    for d in 0..days {
        let order: Vec<usize> = (0..s.folk.len()).collect();
        let mut wk = Walk::default();
        let n = s.w.bodies.len();
        going.resize(n, None); band.resize(n, None);
        // The season band at the day's start, and whose turned overnight.
        let turned: Vec<bool> = (0..n).map(|i| {
            let b = s.folk.get(i).map(|v| v.ext10.band);
            let t = matches!((band[i], b), (Some(x), Some(y)) if x != y);
            band[i] = b; t
        }).collect();
        // Per body: the tick in the day of its first food walk set off.
        let mut first: Vec<Option<u64>> = vec![None; n];
        for t in 0..per_day {
            s.step(1, &order);
            let w = &s.w;
            if keys.len() != w.places.len() { keys = w.places.iter().enumerate().map(|(k, p)| (p.key, k)).collect(); }
            if going.len() < w.bodies.len() { going.resize(w.bodies.len(), None); first.resize(w.bodies.len(), None); band.resize(w.bodies.len(), None); }
            for (i, b) in w.bodies.iter().enumerate() {
                if i >= s.folk.len() || b.wanderer { continue; }
                let now = if !b.alive { None } else if let Act::WalkTo(h) = b.act { keys.get(&h.raw()).copied() } else { None };
                if now == going[i] { continue; }
                if let Some(q) = going[i] {
                    let p = &w.places[q];
                    let at = ((b.x - p.x) as f64).hypot((b.y - p.y) as f64) <= AT_M as f64;
                    let empty = !p.on || p.amount <= 0;
                    if p.what.food() { wk.food += 1; if at { wk.food_at += 1; if empty { wk.food_empty += 1; } } }
                    else if matches!(p.what, What::Lake(_) | What::Reach(_) | What::Spring | What::Well(_) | What::Store(_)) { wk.water += 1; if at { wk.water_at += 1; if empty { wk.water_empty += 1; } } }
                }
                if let Some(q) = now {
                    let was_food = going[i].is_some_and(|g| w.places[g].what.food());
                    if w.places[q].what.food() && !was_food && first[i].is_none() && b.alive && w.age(i) >= ADULT_D { first[i] = Some(t); }
                }
                going[i] = now;
            }
        }
        let w = &s.w;
        let doy = (d % YEAR_D) as i32;
        let world_turn = [0, 91, 182, 274].contains(&doy);
        println!("day {} hash={:#018x} food walks {} arrived {} found_empty {} | water walks {} arrived {} found_empty {}{}", d + 1, s.state_hash(),
            wk.food, wk.food_at, wk.food_empty, wk.water, wk.water_at, wk.water_empty, if world_turn { " | world season turn" } else { "" });
        let nv = w.huts.len();
        for v in 0..nv {
            let adults: Vec<usize> = (0..w.bodies.len().min(s.folk.len())).filter(|&i| { let b = &w.bodies[i]; b.alive && !b.wanderer && b.village as usize == v && w.age(i) >= ADULT_D }).collect();
            if adults.is_empty() { continue; }
            let nturn = adults.iter().filter(|&&i| turned.get(i).copied().unwrap_or(false)).count();
            let mut dep: Vec<u64> = adults.iter().filter_map(|&i| first.get(i).copied().flatten()).filter(|&t| t < morning).map(|t| t * TICK / 60).collect();
            dep.sort_unstable();
            let q = |f: f64| dep[((dep.len() - 1) as f64 * f).round() as usize];
            let span = (!dep.is_empty()).then(|| q(0.75) - q(0.25));
            let turn = nturn > 0;
            if turn || world_turn {
                let ds = if dep.is_empty() { "-".to_string() } else { format!("first {} median {} last {} iqr {}", q(0.0), q(0.5), q(1.0), span.unwrap()) };
                println!("  village {v}: adults {} band turned {nturn} set off this morning {} ({ds}){}", adults.len(), dep.len(), if world_turn { " [world turn]" } else { "" });
            }
            vd.push((turn, adults.len(), dep.len(), span));
        }
        for (k, x) in [&mut tot.food, &mut tot.food_at, &mut tot.food_empty, &mut tot.water, &mut tot.water_at, &mut tot.water_empty].into_iter().enumerate() {
            *x += [wk.food, wk.food_at, wk.food_empty, wk.water, wk.water_at, wk.water_empty][k];
        }
    }
    let f = days as f64;
    println!("\nTOTAL over {days} days (per day): food walks {} ({:.1}), arrived {} ({:.1}), found empty {} ({:.2}); water walks {} ({:.1}), arrived {} ({:.1}), found empty {} ({:.2})",
        tot.food, tot.food as f64 / f, tot.food_at, tot.food_at as f64 / f, tot.food_empty, tot.food_empty as f64 / f, tot.water, tot.water as f64 / f, tot.water_at, tot.water_at as f64 / f, tot.water_empty, tot.water_empty as f64 / f);
    for (lab, turn) in [("band-turn village-days", true), ("other village-days", false)] {
        let xs: Vec<&(bool, usize, usize, Option<u64>)> = vd.iter().filter(|x| x.0 == turn).collect();
        if xs.is_empty() { println!("{lab}: none"); continue; }
        let share = xs.iter().map(|x| x.2 as f64 / x.1 as f64).sum::<f64>() / xs.len() as f64;
        let spans: Vec<u64> = xs.iter().filter_map(|x| x.3).collect();
        let mspan = if spans.is_empty() { f64::NAN } else { spans.iter().sum::<u64>() as f64 / spans.len() as f64 };
        println!("{lab}: {} | adults setting off on a morning food walk: {:.1}% (mean) | departures' IQR {:.0} min (mean over {} with any)", xs.len(), share * 100.0, mspan, spans.len());
    }
}

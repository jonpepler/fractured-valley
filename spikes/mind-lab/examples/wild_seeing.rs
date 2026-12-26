//! Note 05's probes (12.42), for comparing modes over a window of days:
//! - **empty sources**: each new noting in a mind's list of sources found empty, checked against
//!   the world's truth (the source the mind's own map puts there, and what it holds now); how full
//!   the 64-entry list runs; and how entries leave it (cleared by a sighting, or the oldest dropped);
//! - **landmark expectations** by part of the day (places within 4 cells, kinds they hold);
//! - **the rest gap**: person-ticks exhausted (fatigue 850+) and starving or parched (900+), awake
//!   and asleep;
//! - **hunters**: meat put into their own village's larder or another's, and how often the
//!   practice overrode the mind while the hunter was hungry.
//! `cargo run --release --example wild_seeing -- MODE SEED DAYS [THREADS] [FROM]` (MODE may start
//! with R, R2, R2A, R3 or R3C).
use fv_mind_lab::mind::{key, EMPTY_KEEP};
use fv_mind_lab::people::world::Kind;
use fv_mind_lab::wild::bridge::{cell, JOB_HUNTER, THIRST_ML};
use fv_mind_lab::wild::sense::Outcome;
use fv_mind_lab::wild::sim::{expand_mode, Sim, Spec};
use fv_mind_lab::wild::world::{Target, What, DAY_S, FED_CAP, TICK};

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let label = a.first().cloned().unwrap_or("R2A".into());
    let mode = expand_mode(&label);
    let seed: u64 = a.get(1).and_then(|x| x.parse().ok()).unwrap_or(1);
    let days: u32 = a.get(2).and_then(|x| x.parse().ok()).unwrap_or(10);
    let threads: usize = a.get(3).and_then(|x| x.parse().ok()).unwrap_or(4);
    let from: u32 = a.get(4).and_then(|x| x.parse().ok()).unwrap_or(0);
    let mut s = Sim::build(&Spec::new(&mode, seed, days));
    let n = s.people();
    let order: Vec<usize> = (0..n).collect();
    let mut prev: Vec<Vec<(u16, i32, i32)>> = vec![vec![]; n];
    // Notings: [water, food] × [true empty, false (it held something), no source known there]; and
    // by light [day, dusk, dark] × [notings, false]; by distance from the source: [< 300 m, 300–600,
    // 600+] × [notings, false].
    let mut note = [[0u64; 4]; 2];
    let mut by_light = [[[0u64; 2]; 3]; 2];
    let mut by_far = [[[0u64; 2]; 3]; 2];
    let mut why_awake: std::collections::BTreeMap<String, u64> = Default::default();
    let (mut cleared, mut dropped) = (0u64, 0u64);
    let (mut len_sum, mut full, mut samples) = (0u64, 0u64, 0u64);
    // Expectations by part of the day: sum, count.
    let mut expect = [[0i64; 2]; 6];
    // Rest gap: exhausted and pressing (awake, asleep); exhausted (awake, asleep).
    let mut gap = [0u64; 4];
    // Meat put: own larder, another's (kJ). Hunters hungry: ticks, overridden.
    let (mut meat_own, mut meat_other, mut hungry, mut overridden) = (0i64, 0i64, 0u64, 0u64);
    let per_day = DAY_S / TICK;
    let mut pd = 0u64;
    for t in 0..days as u64 * per_day {
        s.step(threads, &order);
        let day = (t / per_day) as u32;
        let measuring = day >= from;
        let level = s.w.sky().level;
        let li = if level >= 300 { 0 } else if level >= 50 { 1 } else { 2 };
        for i in 0..n {
            let fe = s.folk[i].p.m.found_empty.clone();
            let old = std::mem::replace(&mut prev[i], fe.clone());
            if !measuring { continue; }
            let b = &s.w.bodies[i];
            // (Outcomes of this tick: meat put into a larder.)
            for o in &b.outcomes {
                if let Outcome::Fed { h, g } = *o {
                    if let Some(Target::Place(q)) = s.w.resolve(h) { if let What::Larder(v) = s.w.places[q].what { if v == b.village && !b.wanderer { meat_own += g as i64 } else { meat_other += g as i64 } } }
                }
            }
            if !b.alive { continue; }
            if t % per_day == 0 { pd += 1; }
            let v = &s.folk[i];
            let added: Vec<_> = fe.iter().filter(|e| !old.contains(e)).copied().collect();
            let removed = old.iter().filter(|e| !fe.contains(e)).count() as u64;
            let drop = (old.len() + added.len()).saturating_sub(EMPTY_KEEP) as u64;
            dropped += drop.min(removed); cleared += removed - drop.min(removed);
            samples += 1; len_sum += fe.len() as u64; if fe.len() >= EMPTY_KEEP { full += 1; }
            for &(k, x, y) in &added {
                let water = k == Kind::Water.k();
                let ok_kind = |kk: u16| if water { kk == Kind::Water.k() || kk == Kind::DryFresh.k() || kk == Kind::DryOld.k() } else { kk == Kind::Berry.k() };
                let src = v.mental.known.iter().filter(|kn| kn.fixed && ok_kind(kn.kind) && (cell(kn.x) - x).abs() <= 1 && (cell(kn.y) - y).abs() <= 1)
                    .min_by_key(|kn| ((cell(kn.x) - x).abs().max((cell(kn.y) - y).abs()), kn.h)).and_then(|kn| match s.w.resolve(kn.h) { Some(Target::Place(q)) => Some(q), _ => None });
                let w = water as usize;
                // (A noting covers every source within a cell of the spot: did any of them hold something?)
                let any_full = v.mental.known.iter().filter(|kn| kn.fixed && ok_kind(kn.kind) && (cell(kn.x) - x).abs() <= 1 && (cell(kn.y) - y).abs() <= 1)
                    .any(|kn| matches!(s.w.resolve(kn.h), Some(Target::Place(q)) if s.w.places[q].amount > 0));
                if src.is_some() && any_full { note[w][3] += 1; }
                match src {
                    None => note[w][2] += 1,
                    Some(q) => {
                        let p = &s.w.places[q];
                        let wrong = p.amount > 0;
                        note[w][wrong as usize] += 1;
                        by_light[w][li][0] += 1; if wrong { by_light[w][li][1] += 1; }
                        let d = fv_mind_lab::wild::fixed::dist((p.x - b.x) as i64, (p.y - b.y) as i64);
                        let fi = if d < 300 { 0 } else if d < 600 { 1 } else { 2 };
                        by_far[w][fi][0] += 1; if wrong { by_far[w][fi][1] += 1; }
                    }
                }
            }
            // Fatigue (as the mind last felt it) against the body's hunger and thirst now.
            let hunger = (1000 - b.fed * 1000 / FED_CAP).clamp(0, 1000) as i32;
            let thirst = (b.dry / THIRST_ML).clamp(0, 1000);
            let m = &v.p.m;
            if m.mods.fatigue >= 850 {
                gap[2 + b.asleep as usize] += 1;
                if hunger.max(thirst) >= 900 { gap[b.asleep as usize] += 1; if !b.asleep { let w: String = m.last.why.split_whitespace().take(2).collect::<Vec<_>>().join(" "); *why_awake.entry(format!("{:?}: {w}", b.act).chars().filter(|c| !c.is_ascii_digit()).collect()).or_default() += 1; } }
            }
            if v.mental.ext.job == JOB_HUNTER && hunger >= 600 && !b.asleep { hungry += 1; if v.ext2.rule_act { overridden += 1; } }
            if !b.asleep && v.mental.last_think == v.mental.clock {
                let me = (v.scene.people[i].x, v.scene.people[i].y);
                let tod = (v.mental.tod as usize).min(5);
                for pi in 0..m.place_nodes.len() {
                    if !m.place_learnt(pi) { continue; }
                    let (px, py) = m.place_xy(pi);
                    if (px - me.0).pow(2) + (py - me.1).pow(2) > 16 { continue; }
                    for kd in 0..m.kinds.len() {
                        if !m.kinds[kd].landmark { continue; }
                        let e = m.expect[pi][key(kd as u16, false)] as i64;
                        if e >= 100 { expect[tod][0] += e; expect[tod][1] += 1; }
                    }
                }
            }
        }
    }
    let pc = |a: u64, b: u64| if b == 0 { 0.0 } else { a as f64 * 100.0 / b as f64 };
    let pdf = pd.max(1) as f64;
    println!("{label} ({mode}) seed {seed}, days {from}-{days}: {:.0} person-days", pdf);
    for (w, name) in [(1, "water"), (0, "food")] {
        let tot = note[w][0] + note[w][1] + note[w][2];
        println!("  {name} notings: {} ({:.2} a person-day); at a known source {}: false (it held something) {:.0}%; at no known source {}; a source within the cell it covers held something {:.0}%", tot, tot as f64 / pdf, note[w][0] + note[w][1], pc(note[w][1], note[w][0] + note[w][1]), note[w][2], pc(note[w][3], note[w][0] + note[w][1]));
    }
    for (w, name) in [(1, "water"), (0, "food")] {
        let (bl, bf) = (&by_light[w], &by_far[w]);
        println!("  {name} at a known source, by light (day / dusk / dark): notings {} / {} / {}, false {:.0}% / {:.0}% / {:.0}%", bl[0][0], bl[1][0], bl[2][0], pc(bl[0][1], bl[0][0]), pc(bl[1][1], bl[1][0]), pc(bl[2][1], bl[2][0]));
        println!("  {name} at a known source, by the body's true distance from it (< 300 m / 300-600 / 600+): notings {} / {} / {}, false {:.0}% / {:.0}% / {:.0}%", bf[0][0], bf[1][0], bf[2][0], pc(bf[0][1], bf[0][0]), pc(bf[1][1], bf[1][0]), pc(bf[2][1], bf[2][0]));
    }
    println!("  list: mean length {:.1} of {EMPTY_KEEP}, full {:.0}% of person-ticks; entries leaving: cleared by a sighting {cleared}, oldest dropped {dropped}", len_sum as f64 / samples.max(1) as f64, pc(full, samples));
    println!("  landmark expectations near by (mean, places within 4 cells): {}", (0..6).filter(|&k| expect[k][1] > 0).map(|k| format!("{} {}", fv_mind_lab::people::api::TOD_NAMES[k], expect[k][0] / expect[k][1])).collect::<Vec<_>>().join(", "));
    println!("  rest gap, person-hours a person-day: exhausted and starving or parched awake {:.2}, asleep {:.2}; exhausted awake {:.2}, asleep {:.2}", gap[0] as f64 * TICK as f64 / 3600.0 / pdf, gap[1] as f64 * TICK as f64 / 3600.0 / pdf, gap[2] as f64 * TICK as f64 / 3600.0 / pdf, gap[3] as f64 * TICK as f64 / 3600.0 / pdf);
    let mut wa: Vec<_> = why_awake.into_iter().collect(); wa.sort_by_key(|x| std::cmp::Reverse(x.1));
    println!("  exhausted and starving or parched, awake: acts and the mind's last reason (person-ticks): {}", wa.iter().take(8).map(|(k, v)| format!("{k} {v}")).collect::<Vec<_>>().join("; "));
    println!("  hunters: meat into their own larder {:.0} MJ, into another village's {:.0} MJ; hungry waking ticks {hungry}, practice overrode the mind {:.0}%", meat_own as f64 / 1000.0, meat_other as f64 / 1000.0, pc(overridden, hungry));
}

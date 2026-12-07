//! A stand-in run's lives, for comparing modes: who is alive at days 10/30/60/90, deaths by cause,
//! drinks and meals per person-day, places in play per need, fire-tending, thinks and cost.
//! `cargo run --release --example wild_survive -- MODE SEED DAYS [THREADS]`
//! Prints one human-readable block and a last `csv,` line (mode, seed, the numbers).
use fv_mind_lab::wild::sim::{Sim, Spec, NEEDS};
use fv_mind_lab::wild::world::{Cause, DAY_S, TICK};
fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let mode = a.first().cloned().unwrap_or("once+sight+rh0+cons+free+grow+chores".into());
    let seed: u64 = a.get(1).and_then(|x| x.parse().ok()).unwrap_or(1);
    let days: u32 = a.get(2).and_then(|x| x.parse().ok()).unwrap_or(30);
    let threads: usize = a.get(3).and_then(|x| x.parse().ok()).unwrap_or(1);
    let t0 = std::time::Instant::now();
    let mut s = Sim::build(&Spec::new(&mode, seed, days));
    let n = s.people();
    let order: Vec<usize> = (0..n).collect();
    let mut alive_at = vec![];
    let mut person_days = 0u64;
    let per_day = DAY_S / TICK;
    let daily = std::env::var("DAILY").is_ok();
    let mut walk_ticks = 0u64;
    for d in 1..=days {
        // (`DAILY=1`: a line a day: alive, energy eaten from plants, kills and larders, MJ a person
        // alive, and the mean fat left.)
        let mut by = [0i64; 3];
        for _ in 0..per_day {
            s.step(threads, &order);
            walk_ticks += s.w.bodies.iter().filter(|b| b.alive && matches!(b.posture, fv_mind_lab::wild::sense::Posture::Walking | fv_mind_lab::wild::sense::Posture::Running)).count() as u64;
            if daily { for b in &s.w.bodies { for o in &b.outcomes { if let fv_mind_lab::wild::sense::Outcome::Ate { h, kj } = *o { let k = match s.w.resolve(h) { Some(fv_mind_lab::wild::world::Target::Place(q)) => match s.w.places[q].what { fv_mind_lab::wild::world::What::Plant(_) => 0, fv_mind_lab::wild::world::What::Carcass => 1, _ => 2 }, _ => 0 }; by[k] += kj as i64; } } } }
        }
        if daily {
            let al: Vec<_> = s.w.bodies.iter().filter(|b| b.alive).collect();
            let n = al.len().max(1) as i64;
            println!("day {d}: alive {}, eaten MJ a person: plants {:.1} kills {:.1} larder {:.1}; fat left {} MJ, thirst-short {} ml (means)", al.len(), by[0] as f64 / 1000.0 / n as f64, by[1] as f64 / 1000.0 / n as f64, by[2] as f64 / 1000.0 / n as f64, al.iter().map(|b| b.fat).sum::<i64>() / n / 1_000_000, al.iter().map(|b| b.dry as i64).sum::<i64>() / n);
        }
        person_days += s.w.bodies.iter().filter(|b| b.alive || b.died.is_some_and(|x| x.0 as u64 >= s.w.day() as u64)).count() as u64;
        if [10, 30, 60, 90].contains(&d) || d == days { alive_at.push((d, s.w.bodies.iter().filter(|b| b.alive).count())); }
    }
    let wall = t0.elapsed().as_secs_f64();
    let pd = person_days.max(1) as f64;
    let mut causes = [0u32; 5];
    for b in &s.w.bodies { if let Some((_, c)) = b.died { causes[match c { Cause::Cold => 0, Cause::Hunger => 1, Cause::Thirst => 2, Cause::Fire => 3, Cause::Predator => 4 }] += 1; } }
    let m = &s.meas;
    let drinks: u64 = m.drinks.iter().map(|&x| x as u64).sum();
    let meals: u64 = m.meals.iter().map(|&x| x as u64).sum();
    let bites: u64 = m.bites.iter().map(|&x| x as u64).sum();
    let warm: u64 = m.warm.iter().map(|&x| x as u64).sum();
    let fed_kg: i64 = m.fed_g.iter().sum::<i64>() / 1000;
    let eaten_mj: i64 = s.w.bodies.iter().map(|b| b.eaten).sum::<i64>() / 1_000_000;
    let thinks: u64 = s.folk.iter().map(|v| v.mental.stats.thinks).sum();
    let chores: u64 = s.folk.iter().map(|v| v.mental.stats.chores).sum();
    // Places in play: per person, distinct places used per need (median over people who lived 5+ days).
    let mut inplay = [vec![], vec![], vec![], vec![]];
    for (i, u) in m.uses.iter().enumerate() {
        let lived = s.w.bodies[i].died.map_or(days, |d| d.0.saturating_sub(s.w.day().saturating_sub(days)));
        if lived < 5 { continue; }
        for (k, v) in inplay.iter_mut().enumerate() { v.push(u.iter().filter(|x| x.0 as usize == k && x.2 >= 3).count()); }
    }
    let med = |v: &mut Vec<usize>| { v.sort_unstable(); if v.is_empty() { 0 } else { v[v.len() / 2] } };
    let lit_hearths = (s.w.made0..s.w.places.len()).filter(|&k| matches!(s.w.places[k].what, fv_mind_lab::wild::world::What::Hearth(_)) && s.w.places[k].lit).count();
    let burnt_mj: i64 = s.w.bodies.iter().map(|b| b.burnt_j).sum::<i64>() / 1_000_000;
    println!("  energy burnt {:.1} MJ a person-day (eaten {:.1}); hours walking a person-day {:.1}", burnt_mj as f64 / pd, eaten_mj as f64 / pd, walk_ticks as f64 * TICK as f64 / 3600.0 / pd);
    let (eg, wg) = s.w.gaps();
    let hours = s.cost.minds as f64 / 1e9;
    let pyears = pd / 365.0;
    println!("mode {mode} seed {seed} days {days}: {n} people, {:.0} person-days", pd);
    println!("  alive at {:?}", alive_at);
    println!("  deaths: cold {} hunger {} thirst {} fire {} predator {}", causes[0], causes[1], causes[2], causes[3], causes[4]);
    println!("  per person-day: drinks {:.2} meals {:.2} mouthfuls {:.2} eaten {:.1} MJ, hours at a fire {:.2}", drinks as f64 / pd, meals as f64 / pd, bites as f64 / pd, eaten_mj as f64 / pd, warm as f64 * TICK as f64 / 3600.0 / pd);
    println!("  places in play (median, used 3+ times): {}", NEEDS.iter().enumerate().map(|(k, nm)| format!("{nm} {}", med(&mut inplay[k].clone()))).collect::<Vec<_>>().join(", "));
    println!("  fire: wood fed {fed_kg} kg, chores {chores}, hearths lit at the end {lit_hearths}/{}", s.w.huts.len());
    println!("  thinks per person-day {:.0}; minds {:.1} s, wall {:.1} s; one core per person-year {:.2} s (minds only)", thinks as f64 / pd, hours, wall, hours / pyears);
    let (c1, c2) = s.w.carried_gaps();
    println!("  books: energy gap {eg} J, water gap {wg} ml, carried water gaps {c1} / {c2} ml, larder gap {} kJ; state {:016x}", s.w.larder_gap(), s.state_hash());
    // The arousal schedule: background thinks per person-day spent in each situation, and interrupts.
    let mut bs = [0u64; 6]; let mut ts = [0u64; 6];
    for v in &s.folk { for k in 0..6 { bs[k] += v.mental.ext.by_sit[k]; ts[k] += v.mental.ext.time_sit[k]; } }
    if ts.iter().sum::<u64>() > 0 {
        let tot_days = ts.iter().sum::<u64>() as f64 / 86_400.0;
        println!("  arousal schedule: {}; interrupts {:.0} per person-day", (0..5).map(|k| format!("{} {:.0}% of waking time, {:.0} thinks/day", fv_mind_lab::wild::bridge::SITS[k], ts[k] as f64 * 100.0 / ts.iter().sum::<u64>() as f64, if ts[k] > 0 { bs[k] as f64 / (ts[k] as f64 / 86_400.0) } else { 0.0 })).collect::<Vec<_>>().join("; "), bs[5] as f64 / tot_days);
    }
    let al = |d: u32| alive_at.iter().find(|x| x.0 == d).map_or(-1, |x| x.1 as i64);
    println!("csv,{mode},{seed},{days},{n},{},{},{},{},{},{},{},{},{},{},{},{:.3},{:.3},{:.2},{:.0},{:.3},{},{}", al(10), al(30), al(60), al(90), causes[0], causes[1], causes[2], causes[3], causes[4], pd as u64, drinks, drinks as f64 / pd, meals as f64 / pd, eaten_mj as f64 / pd, thinks as f64 / pd, hours / pyears, fed_kg, lit_hearths);
}

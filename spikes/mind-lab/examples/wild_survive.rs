//! A stand-in run's lives, for comparing modes: who is alive at days 10/30/60/90, deaths by cause,
//! sleep and walking, energy burnt and eaten, drinks and meals per person-day, kills made and
//! eaten, places in play per need, fire-tending, thinks and cost (also within a matched window,
//! days 1 to `WINDOW`, default 10, when populations are still alike).
//! `cargo run --release --example wild_survive -- MODE SEED DAYS [THREADS]`
//! Modes may name `R`, `R2` and `R2A` (note 03's R; R with note 04's fixes; that with the arousal
//! schedule's fixes) as their first part. Cost is the minds' CPU time on one thread (`THREADS` 1),
//! with the machine's load at the start and end. `DAILY=1` prints a line a day.
//! Prints one human-readable block and a last `csv,` line (mode, seed, the numbers).
use fv_mind_lab::wild::sense::{Outcome, Posture};
use fv_mind_lab::wild::sim::{thread_cpu_ns, Sim, Spec, NEEDS};
use fv_mind_lab::wild::world::{Target, What, DAY_S, TICK};
use fv_mind_lab::wild::bridge::{JOB_FIRE, JOB_WOOD};

fn expand(mode: &str) -> String { fv_mind_lab::wild::sim::expand_mode(mode) }
fn load() -> String { std::fs::read_to_string("/proc/loadavg").map(|s| s.split_whitespace().take(3).collect::<Vec<_>>().join(" ")).unwrap_or_default() }

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let label = a.first().cloned().unwrap_or("once+sight+rh0+cons+free+grow+chores".into());
    let mode = expand(&label);
    let seed: u64 = a.get(1).and_then(|x| x.parse().ok()).unwrap_or(1);
    let days: u32 = a.get(2).and_then(|x| x.parse().ok()).unwrap_or(30);
    let threads: usize = a.get(3).and_then(|x| x.parse().ok()).unwrap_or(1);
    let window: u32 = std::env::var("WINDOW").ok().and_then(|x| x.parse().ok()).unwrap_or(10);
    let load0 = load();
    let t0 = std::time::Instant::now();
    let cpu0 = thread_cpu_ns();
    let mut s = Sim::build(&Spec::new(&mode, seed, days));
    let n = s.people();
    let order: Vec<usize> = (0..n).collect();
    let mut alive_at = vec![];
    let mut person_days = 0u64;
    let per_day = DAY_S / TICK;
    let daily = std::env::var("DAILY").is_ok();
    let (mut walk_ticks, mut sleep_ticks) = (0u64, 0u64);
    // Kills: strikes at game, hits, carcass energy eaten by people (kJ), carcasses eaten from.
    let (mut strikes, mut kill_kj) = (0u64, 0i64);
    let mut carcasses_eaten: Vec<u64> = vec![];
    let mut win: Option<(f64, u64, u64, u64)> = None; // person-days, thinks, cpu ns, wall ns
    let mut eaten_by = [0i64; 3];
    // Put into stores, by what: wood into hearths (g), meat into larders (kJ), water into stores (ml).
    let mut put = [0i64; 3];
    // Places in play at matched days: per need, the median over people alive that day.
    let mut inplay_at: Vec<(u32, usize, [usize; 4])> = vec![];
    for d in 1..=days {
        let mut by = [0i64; 3];
        let (mut sl, mut wk) = (0u64, 0u64);
        let burnt0: i64 = s.w.bodies.iter().map(|b| b.burnt_j).sum();
        for _ in 0..per_day {
            s.step(threads, &order);
            for b in s.w.bodies.iter().filter(|b| b.alive) {
                if matches!(b.posture, Posture::Walking | Posture::Running) { wk += 1; }
                if b.asleep { sl += 1; }
                for o in &b.outcomes {
                    match *o {
                        Outcome::Ate { h, kj } => {
                            let k = match s.w.resolve(h) { Some(Target::Place(q)) => match s.w.places[q].what { What::Plant(_) => 0, What::Carcass => { if !carcasses_eaten.contains(&h_key(q, &s)) { carcasses_eaten.push(h_key(q, &s)); } 1 } _ => 2 }, _ => 0 };
                            by[k] += kj as i64;
                        }
                        Outcome::Struck { h, .. } => if matches!(s.w.resolve(h), Some(Target::Herd(_))) { strikes += 1; },
                        Outcome::Fed { h, g } => { let k = match s.w.resolve(h) { Some(Target::Place(q)) => match s.w.places[q].what { What::Larder(_) => 1, What::Store(_) => 2, _ => 0 }, _ => 0 }; put[k] += g as i64; }
                        _ => {}
                    }
                }
            }
        }
        walk_ticks += wk; sleep_ticks += sl;
        kill_kj += by[1];
        for k in 0..3 { eaten_by[k] += by[k]; }
        let al: Vec<_> = s.w.bodies.iter().filter(|b| b.alive).collect();
        if daily {
            let na = al.len().max(1) as f64;
            let burnt: i64 = s.w.bodies.iter().map(|b| b.burnt_j).sum::<i64>() - burnt0;
            println!("day {d}: alive {}, eaten MJ a person: plants {:.1} kills {:.1} larder {:.1}; burnt {:.1}; asleep {:.1} h, walking {:.1} h; fat left {} MJ, thirst-short {} ml (means); kills so far {}",
                al.len(), by[0] as f64 / 1000.0 / na, by[1] as f64 / 1000.0 / na, by[2] as f64 / 1000.0 / na, burnt as f64 / 1e6 / na, sl as f64 * TICK as f64 / 3600.0 / na, wk as f64 * TICK as f64 / 3600.0 / na,
                al.iter().map(|b| b.fat).sum::<i64>() / al.len().max(1) as i64 / 1_000_000, al.iter().map(|b| b.dry as i64).sum::<i64>() / al.len().max(1) as i64, s.w.stats.hunts_hit);
        }
        person_days += s.w.bodies.iter().filter(|b| b.alive || b.died.is_some_and(|x| x.0 as u64 >= s.w.day() as u64)).count() as u64;
        if [10, 30, 60, 90].contains(&d) || d == days {
            alive_at.push((d, al.len()));
            let mut per = [vec![], vec![], vec![], vec![]];
            for (i, u) in s.meas.uses.iter().enumerate() { if !s.w.bodies[i].alive { continue; } for (k, v) in per.iter_mut().enumerate() { v.push(u.iter().filter(|x| x.0 as usize == k && x.2 >= 3).count()); } }
            let md = |v: &mut Vec<usize>| { v.sort_unstable(); if v.is_empty() { 0 } else { v[v.len() / 2] } };
            inplay_at.push((d, al.len(), [md(&mut per[0]), md(&mut per[1]), md(&mut per[2]), md(&mut per[3])]));
        }
        if d == window { win = Some((person_days as f64, s.folk.iter().map(|v| v.mental.stats.thinks).sum(), s.cost.minds_cpu, s.cost.minds)); }
    }
    let wall = t0.elapsed().as_secs_f64();
    let cpu_all = thread_cpu_ns().saturating_sub(cpu0) as f64 / 1e9;
    let pd = person_days.max(1) as f64;
    let mut causes = [0u32; fv_mind_lab::wild::world::Cause::N];
    for (_, c, _) in s.deaths() { causes[c] += 1; }
    let m = &s.meas;
    let drinks: u64 = m.drinks.iter().map(|&x| x as u64).sum();
    let meals: u64 = m.meals.iter().map(|&x| x as u64).sum();
    let bites: u64 = m.bites.iter().map(|&x| x as u64).sum();
    let warm: u64 = m.warm.iter().map(|&x| x as u64).sum();
    let fed_kg: i64 = m.fed_g.iter().sum::<i64>() / 1000;
    let eaten_mj: i64 = s.w.bodies.iter().map(|b| b.eaten).sum::<i64>() / 1_000_000;
    let burnt_mj: i64 = s.w.bodies.iter().map(|b| b.burnt_j).sum::<i64>() / 1_000_000;
    let thinks: u64 = s.folk.iter().map(|v| v.mental.stats.thinks).sum();
    let chores: u64 = s.folk.iter().map(|v| v.mental.stats.chores).sum();
    // Places in play: per person, distinct places used 3+ times per need (median over people who
    // lived 5+ days); warmth also without the wood-gatherers and fire-tenders, whom a world-side
    // rule (chores) sends to hearths.
    let mut inplay = [vec![], vec![], vec![], vec![]];
    let mut warm_mind = vec![];
    for (i, u) in m.uses.iter().enumerate() {
        let lived = s.w.bodies[i].died.map_or(days, |d| d.0.saturating_sub(s.w.day().saturating_sub(days)));
        if lived < 5 { continue; }
        for (k, v) in inplay.iter_mut().enumerate() { v.push(u.iter().filter(|x| x.0 as usize == k && x.2 >= 3).count()); }
        if !matches!(s.folk[i].mental.ext.job, JOB_FIRE | JOB_WOOD) { warm_mind.push(u.iter().filter(|x| x.0 == 2 && x.2 >= 3).count()); }
    }
    let med = |v: &mut Vec<usize>| { v.sort_unstable(); if v.is_empty() { 0 } else { v[v.len() / 2] } };
    let lit_hearths = (s.w.made0..s.w.places.len()).filter(|&k| matches!(s.w.places[k].what, What::Hearth(_)) && s.w.places[k].lit).count();
    let (eg, wg) = s.w.gaps();
    let mind_cpu = s.cost.minds_cpu as f64 / 1e9;
    let mind_wall = s.cost.minds as f64 / 1e9;
    let pyears = pd / 365.0;
    let kills = s.w.stats.hunts_hit;
    println!("mode {label} ({mode}) seed {seed} days {days}: {n} people, {:.0} person-days", pd);
    println!("  alive at {:?}", alive_at);
    println!("  deaths: cold {} hunger {} thirst {} fire {} predator {} {} {}", causes[0], causes[1], causes[2], causes[3], causes[4], if s.setup.sw.senesce { "senescence" } else { "old age" }, causes[5]);
    if s.setup.sw.births {
        let x = &s.w.ext3;
        let infants = x.deaths.iter().filter(|d| d.age < 365).count();
        let children = x.deaths.iter().filter(|d| d.age < fv_mind_lab::wild::world::ADULT_D).count();
        println!("  births {} (blocked {}), deaths under 1 year {infants}, under 12 {children}; children alive {}; carers gave {:.0} MJ and {:.0} l", x.births.len(), x.blocked, (0..s.w.bodies.len()).filter(|&i| s.w.bodies[i].alive && !s.w.adult(i)).count(), x.given_j as f64 / 1e6, x.given_ml as f64 / 1e3);
    }
    if s.setup.sw.winter {
        let x = &s.w.ext3;
        println!("  winter: nuts gathered {:.0} MJ, put in larders {:.0} MJ; dried food in larders now {:.0} MJ (spoilt {:.0} MJ); larders hold {:.0} MJ", x.nuts_taken as f64 / 1e3, x.nuts_put as f64 / 1e3, x.dried.iter().sum::<i64>() as f64 / 1e3, x.dried_spoilt as f64 / 1e3,
            s.w.places[s.w.made0..].iter().filter(|q| matches!(q.what, What::Larder(_))).map(|q| q.amount as f64).sum::<f64>() / 1e3);
    }
    println!("  per person-day: hours asleep {:.1}, walking {:.1}; energy burnt {:.1} MJ, eaten {:.1} MJ (plants {:.1}, kills {:.1}, larder {:.1})", sleep_ticks as f64 * TICK as f64 / 3600.0 / pd, walk_ticks as f64 * TICK as f64 / 3600.0 / pd,
        burnt_mj as f64 / pd, eaten_mj as f64 / pd, eaten_by[0] as f64 / 1000.0 / pd, eaten_by[1] as f64 / 1000.0 / pd, eaten_by[2] as f64 / 1000.0 / pd);
    println!("  per person-day: drinks {:.2} meals {:.2} mouthfuls {:.2}, hours at a fire {:.2}", drinks as f64 / pd, meals as f64 / pd, bites as f64 / pd, warm as f64 * TICK as f64 / 3600.0 / pd);
    println!("  hunting: strikes at game {strikes}, kills by people {kills}, kills by predators {}, carcasses people ate from {}, meat eaten {:.0} MJ", s.w.stats.kills_game - kills, carcasses_eaten.len(), kill_kj as f64 / 1000.0);
    println!("  places in play (median, used 3+ times): {}; warmth without fire-tenders and wood-gatherers {}", NEEDS.iter().enumerate().map(|(k, nm)| format!("{nm} {}", med(&mut inplay[k].clone()))).collect::<Vec<_>>().join(", "), med(&mut warm_mind));
    println!("  places in play at matched days (median over people alive that day; water, food, warmth, shelter): {}", inplay_at.iter().map(|(d, n, v)| format!("day {d} ({n} alive) {}/{}/{}/{}", v[0], v[1], v[2], v[3])).collect::<Vec<_>>().join("; "));
    println!("  fire: wood fed {} kg (the run measure 'wood fed': {fed_kg} units), meat put into larders {:.0} MJ, water put into stores {:.0} l; chores {chores}, hearths lit at the end {lit_hearths}/{}", put[0] / 1000, put[1] as f64 / 1000.0, put[2] as f64 / 1000.0, s.w.huts.len());
    {
        // Deaths by village (wanderers last), with the village's people.
        let nv = s.w.huts.len();
        let mut by = vec![[0u32; fv_mind_lab::wild::world::Cause::N + 1]; nv + 1];
        for i in 0..s.w.bodies.len() { if s.home[i] as usize <= nv || s.home[i] == u8::MAX { let v = if s.home[i] == u8::MAX { nv } else { s.home[i] as usize }; by[v][fv_mind_lab::wild::world::Cause::N] += 1; } }
        for (_, c, h) in s.deaths() { let v = if h as usize >= nv { nv } else { h as usize }; by[v][c] += 1; }
        println!("  deaths by village (of its people: cold/hunger/thirst/fire/predator): {}", by.iter().enumerate().map(|(v, x)| format!("{}{} of {}: {}/{}/{}/{}/{}", if v == nv { "wanderers" } else { "v" }, if v == nv { String::new() } else { v.to_string() }, x[fv_mind_lab::wild::world::Cause::N], x[0], x[1], x[2], x[3], x[4])).collect::<Vec<_>>().join("; "));
    }
    println!("  thinks per person-day {:.0}; minds CPU {:.1} s (wall {:.1} s), run CPU {:.1} s, wall {:.1} s; minds CPU per person-year {:.2} s; load {load0} -> {}", thinks as f64 / pd, mind_cpu, mind_wall, cpu_all, wall, mind_cpu / pyears, load());
    if let Some((wpd, wth, wcpu, wwall)) = win {
        println!("  window days 1-{window}: {:.0} person-days, thinks per person-day {:.0}, minds CPU per person-year {:.2} s (wall {:.2} s)", wpd, wth as f64 / wpd, wcpu as f64 / 1e9 / (wpd / 365.0), wwall as f64 / 1e9 / (wpd / 365.0));
    }
    let (c1, c2) = s.w.carried_gaps();
    println!("  books: energy gap {eg} J, water gap {wg} ml, carried water gaps {c1} / {c2} ml, larder gap {} kJ, meat gap {} kJ, nut gap {} kJ, births gap {:?}; state {:016x}", s.w.larder_gap(), s.w.meat_gap(), s.w.nut_gap(), s.w.birth_gap(), s.state_hash());
    let mut bs = [0u64; 6]; let mut ts = [0u64; 6];
    for v in &s.folk { for k in 0..6 { bs[k] += v.mental.ext.by_sit[k]; ts[k] += v.mental.ext.time_sit[k]; } }
    if ts.iter().sum::<u64>() > 0 {
        let tot_days = ts.iter().sum::<u64>() as f64 / 86_400.0;
        println!("  arousal schedule: {}; interrupts {:.0} per person-day", (0..5).map(|k| format!("{} {:.0}% of waking time, {:.0} thinks/day", fv_mind_lab::wild::bridge::SITS[k], ts[k] as f64 * 100.0 / ts.iter().sum::<u64>() as f64, if ts[k] > 0 { bs[k] as f64 / (ts[k] as f64 / 86_400.0) } else { 0.0 })).collect::<Vec<_>>().join("; "), bs[5] as f64 / tot_days);
        let wb: Vec<u64> = (0..8).map(|k| s.folk.iter().map(|v| v.mental.stats.woken_by[k]).sum()).collect();
        println!("  woken by (seen, heard, need, light, done, reflex, gap, mind): {:?}", wb);
    }
    let al = |d: u32| alive_at.iter().find(|x| x.0 == d).map_or(-1, |x| x.1 as i64);
    let w = win.unwrap_or((1.0, 0, 0, 0));
    println!("csv,{label},{seed},{days},{n},{},{},{},{},{},{},{},{},{},{},{},{:.3},{:.3},{:.2},{:.0},{:.3},{},{},{:.2},{:.2},{:.1},{},{},{:.0},{:.0},{:.3}", al(10), al(30), al(60), al(90), causes[0], causes[1], causes[2], causes[3], causes[4], pd as u64, drinks, drinks as f64 / pd, meals as f64 / pd, eaten_mj as f64 / pd, thinks as f64 / pd, mind_cpu / pyears, fed_kg, lit_hearths,
        sleep_ticks as f64 * TICK as f64 / 3600.0 / pd, walk_ticks as f64 * TICK as f64 / 3600.0 / pd, burnt_mj as f64 / pd, kills, carcasses_eaten.len(), kill_kj as f64 / 1000.0, w.1 as f64 / w.0, w.2 as f64 / 1e9 / (w.0 / 365.0));
}

/// A carcass's key (places are only ever added, so its index names it).
fn h_key(q: usize, s: &Sim) -> u64 { s.w.places[q].key }

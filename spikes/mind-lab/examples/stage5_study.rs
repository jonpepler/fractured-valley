//! Round 2, stage 5's village study: many valleys (seeds), each lived for a month, in each mode.
//! `cargo run --release --example stage5_study -- <seeds> <people> <days> <modes> [tag]`
//! (modes: a comma list of village modes, e.g. `s5,s5+habits,s5+stranger,s5+local,s5+away15`).
//! Writes `out/stage5/{runs,days,habits}<tag>.csv`. Seeds run in parallel, one thread each;
//! every run is single-threaded and deterministic. `FV_SEED_FROM` starts at another seed.
//!
//! Everything measured here reads the world and the minds from outside; no mind reads it.
use fv_mind_lab::people::tom::{self, CHANNELS};
use fv_mind_lab::village::runs::{run_with, stats, Setup, ARRIVE};
use fv_mind_lab::people::person::{SAID_REMIND, SAID_TELL};
use std::io::Write;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;

const DAY: u32 = 301;
const ASH: usize = 0;
const BRYN: usize = 1;

/// One night's stage-5 measures.
#[derive(Default, Clone)]
struct Night { warm_in: f64, warm_out: f64, odd_new: f64, odd_local: f64, miss_new: u32, check_new: u32, miss_local: u32, check_local: u32,
    ash_miss: u32, ash_check: u32, bryn_ash_miss: u32, ash_right: u32, ash_right_notod: u32, ash_right_last: u32, ash_scored: u32,
    /// (Review) the same, only on ticks when Ash is out of Bryn's sight.
    o_right: u32, o_notod: u32, o_last: u32, o_scored: u32 }

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let seeds: usize = a.get(1).and_then(|x| x.parse().ok()).unwrap_or(8);
    let n: usize = a.get(2).and_then(|x| x.parse().ok()).unwrap_or(20);
    let days: u32 = a.get(3).and_then(|x| x.parse().ok()).unwrap_or(30);
    let modes: Vec<String> = a.get(4).map(|m| m.split(',').map(String::from).collect()).unwrap_or(vec!["s5".into(), "s5+habits".into()]);
    let tag = a.get(5).cloned().unwrap_or_default();
    std::fs::create_dir_all("out/stage5").unwrap();
    let f = |name: &str| Mutex::new(std::fs::File::create(format!("out/stage5/{name}{tag}.csv")).unwrap());
    let (runs, daysf, habitsf) = (f("runs"), f("days"), f("habits"));
    writeln!(runs.lock().unwrap(), "seed,mode,n,days,hash,brain_us_per_mind_tick,visits_per_mind_tick,thinks,meals,drinks,gossip,help,proposals,caught,gored,surprised,said,heard_per_tick,trust1,warmth1,warm_sat,total_b,places,danger_ticks,surprised_per_1000_thinks,\
questions,by_habit,thought,refused,think_visits,habit_ask_fuel,habit_tell_fuel,habit_sleep_fuel,right_think,scored_think,right_habit,scored_habit,came,habits_made,habit_shapes,people_with_habits,belt_b,s5_b,\
tom_hits_where,tom_miss_where,tom_hits_next,tom_miss_next,tom_hits_knows,tom_miss_knows,tom_hits_says,tom_miss_says,tells,reminds,joiners,breach_beliefs,breach_pairs,hunts_led,solo_hunts,strikes,right_shadow,scored_shadow,right_last,scored_last,run_s").unwrap();
    writeln!(daysf.lock().unwrap(), "seed,mode,day,warmth_to_newcomer,newcomer_warmth_out,odd_newcomer,odd_locals,miss_newcomer,checks_newcomer,miss_locals,checks_locals,ash_miss,ash_checks,bryn_ash_miss,ash_right,ash_right_notod,ash_right_last,ash_scored,meals,drinks,gossip,out_right,out_right_notod,out_right_last,out_scored").unwrap();
    writeln!(habitsf.lock().unwrap(), "seed,mode,person,night,role,shape,asked_after,score,acc,bytes,fuel_per_ask").unwrap();
    let from: u64 = std::env::var("FV_SEED_FROM").ok().and_then(|x| x.parse().ok()).unwrap_or(1);
    let jobs: Vec<(u64, String)> = (from..from + seeds as u64).flat_map(|s| modes.iter().map(move |m| (s, m.clone()))).collect();
    let next = AtomicUsize::new(0);
    let threads = std::env::var("FV_THREADS").ok().and_then(|x| x.parse().ok()).unwrap_or_else(|| std::thread::available_parallelism().map(|x| x.get()).unwrap_or(4));
    std::thread::scope(|sc| {
        for _ in 0..threads {
            sc.spawn(|| loop {
                let k = next.fetch_add(1, Ordering::Relaxed);
                let Some((seed, mode)) = jobs.get(k).cloned() else { break };
                let mut s = Setup::new(seed, n, days);
                s.apply_mode(&mode);
                let newcomer = s.stage5.and_then(|x| x.newcomer).map(|_| n - 1);
                let mut nights: Vec<Night> = vec![];
                let mut cur = Night::default();
                // Cumulative checks seen so far, to take per-day differences.
                let mut prev_new = (0u32, 0u32); let mut prev_loc = (0u32, 0u32); let mut prev_ash = (0u32, 0u32); let mut prev_bryn = 0u32;
                let mut after = |v: &fv_mind_lab::people::sim::Valley, night: bool| {
                    let t = v.w.tick.saturating_sub(1);
                    // Bryn predicts Ash (measures only): its schedule at the sensed time of day, its
                    // schedule ignoring the time, and the last place it saw Ash, against where Ash is
                    // (in Bryn's own places).
                    let b = &v.folk[BRYN];
                    if let Some(s5) = b.s5() { if !v.w.people[BRYN].asleep && !v.w.people[ASH].away {
                        let ash = &v.w.people[ASH];
                        if let Some(truth) = b.m.place_index_at(ash.x, ash.y) {
                            let tt = b.sensed_tod(&v.w);
                            let m = &s5.models[ASH];
                            if let Some((p, own)) = tom::predict_where(&s5.models, ASH, tt) { if own {
                                let mut all: tom::Votes = [(-1, 0); 3];
                                let mut acc: Vec<(i16, i32)> = vec![];
                                for x in m.sched.iter() { for &(pl, w) in x { if w > 0 { match acc.iter_mut().find(|y| y.0 == pl) { Some(y) => y.1 += w as i32, None => acc.push((pl, w as i32)) } } } }
                                acc.sort_by_key(|y| (std::cmp::Reverse(y.1), y.0));
                                if let Some(x) = acc.first() { all[0] = (x.0, x.1 as i16); }
                                cur.ash_scored += 1;
                                cur.ash_right += (p == truth as i16) as u32;
                                cur.ash_right_notod += (all[0].0 == truth as i16) as u32;
                                cur.ash_right_last += (m.place == truth as i16) as u32;
                                if !b.m.last.percepts.iter().any(|p| p.node == b.pnode[ASH] && b.m.last.now(p)) {
                                    cur.o_scored += 1; cur.o_right += (p == truth as i16) as u32; cur.o_notod += (all[0].0 == truth as i16) as u32; cur.o_last += (m.place == truth as i16) as u32;
                                }
                            } }
                        }
                    } }
                    let _ = t;
                    if !night { return; }
                    // Per night: the newcomer, the locals, and Ash.
                    let (mut wi, mut wk) = (0i64, 0i64);
                    let (mut on, mut onk, mut ol, mut olk) = (0i64, 0i64, 0i64, 0i64);
                    let (mut cn, mut ln, mut ca, mut cb) = ((0u32, 0u32), (0u32, 0u32), (0u32, 0u32), 0u32);
                    for p in &v.folk {
                        let Some(s5) = p.s5() else { continue };
                        for (j, m) in s5.models.iter().enumerate() {
                            if j == p.i { continue; }
                            let miss: u32 = m.misses.iter().sum(); let all = m.checks();
                            if Some(j) == newcomer { cn.0 += miss; cn.1 += all; if all > 0 { on += m.odd as i64; onk += 1; } }
                            else if Some(p.i) != newcomer { ln.0 += miss; ln.1 += all; if all > 0 { ol += m.odd as i64; olk += 1; } }
                            if j == ASH { ca.0 += m.misses[tom::CH_WHERE]; ca.1 += m.hits[tom::CH_WHERE] + m.misses[tom::CH_WHERE]; if p.i == BRYN { cb = m.misses[tom::CH_WHERE]; } }
                        }
                        if let Some(k) = newcomer { if p.i != k { wi += p.warmth(k) as i64; wk += 1; } }
                    }
                    if let Some(k) = newcomer { let q = &v.folk[k]; cur.warm_out = (0..n).filter(|&j| j != k).map(|j| q.warmth(j) as i64).sum::<i64>() as f64 / (n - 1) as f64; }
                    cur.warm_in = wi as f64 / wk.max(1) as f64;
                    cur.odd_new = on as f64 / onk.max(1) as f64; cur.odd_local = ol as f64 / olk.max(1) as f64;
                    cur.miss_new = cn.0 - prev_new.0; cur.check_new = cn.1 - prev_new.1; prev_new = cn;
                    cur.miss_local = ln.0 - prev_loc.0; cur.check_local = ln.1 - prev_loc.1; prev_loc = ln;
                    cur.ash_miss = ca.0 - prev_ash.0; cur.ash_check = ca.1 - prev_ash.1; prev_ash = ca;
                    cur.bryn_ash_miss = cb - prev_bryn; prev_bryn = cb;
                    nights.push(std::mem::take(&mut cur));
                };
                let t_run = std::time::Instant::now();
                let (rec, v) = run_with(&s, 1, None, &mut after);
                // (Review) the whole run, nights (and the habit-maker) included: wall time, rough.
                let run_s = t_run.elapsed().as_secs_f64();
                let st = stats(&v);
                let mut trust1 = 0i64; let mut warm1 = 0i64; let mut hot = 0;
                for p in &v.folk { for j in 0..n { if j == p.i { continue; } trust1 += p.trust(j) as i64; let w = p.warmth(j); warm1 += w as i64; if w >= 900 { hot += 1 } } }
                let pairs = (n * (n - 1)) as f64;
                let last = rec.after.last().unwrap();
                let mean = |f: &dyn Fn(&fv_mind_lab::village::runs::Storage) -> usize| last.iter().map(f).sum::<usize>() as f64 / n as f64;
                let tot = |f: &dyn Fn(&fv_mind_lab::village::life::Stats) -> u32| st.iter().map(f).sum::<u32>();
                let sum_day = |f: &dyn Fn(&fv_mind_lab::village::runs::DayRec) -> u32| rec.day.iter().map(f).sum::<u32>();
                let s5s: Vec<&fv_mind_lab::people::stage5::Stage5> = v.folk.iter().filter_map(|p| p.s5()).collect();
                let ss = |f: &dyn Fn(&fv_mind_lab::people::stage5::S5Stats) -> u64| s5s.iter().map(|x| f(&x.stats)).sum::<u64>();
                let mut shapes: Vec<u64> = vec![]; let mut made = 0; let mut with = 0;
                {
                    let mut hf = habitsf.lock().unwrap();
                    for p in &v.folk { if let Some(b) = p.s5().and_then(|x| x.belt.as_ref()) {
                        if !b.made.is_empty() { with += 1; }
                        for m in &b.made { made += 1; let sh = b.habits[m.2].desc.shape(); if !shapes.contains(&sh) { shapes.push(sh); }
                            writeln!(hf, "{seed},{mode},{},{},{},\"{}\",{},{},{},{},{}", p.i, m.0 / DAY, b.habits[m.2].desc.name, m.4, b.habits[m.2].uses.asks, m.1.score, m.1.acc, m.1.bytes, m.1.fuel_per_ask).unwrap(); }
                    } }
                }
                let belt_b: usize = s5s.iter().map(|x| x.belt.as_ref().map_or(0, |b| b.bytes())).sum();
                let s5_b: usize = s5s.iter().map(|x| x.bytes()).sum();
                let mut th = [0u64; CHANNELS]; let mut tm = [0u64; CHANNELS];
                for x in &s5s { for m in x.models.iter() { for c in 0..CHANNELS { th[c] += m.hits[c] as u64; tm[c] += m.misses[c] as u64; } } }
                let tells: u32 = v.folk.iter().map(|p| p.said[SAID_TELL]).sum(); let reminds: u32 = v.folk.iter().map(|p| p.said[SAID_REMIND]).sum();
                let (mut joiners, mut breaches) = (0u32, 0u32); let mut bpairs: Vec<(usize, u8)> = vec![];
                for p in &v.folk { if let Some(h) = p.hunt.as_ref() {
                    joiners += h.log.decisions.iter().filter(|d| d.2).count() as u32;
                    if let Some(s4) = h.s4.as_ref() { breaches += s4.log.blamed_breach.len() as u32; for b in &s4.log.blamed_breach { if !bpairs.contains(&(p.i, b.1)) { bpairs.push((p.i, b.1)); } } }
                } }
                let line = format!("{seed},{mode},{n},{days},{:016x},{:.2},{:.2},{},{},{},{},{},{},{},{},{},{},{:.3},{:.1},{:.1},{:.4},{:.0},{:.2},{},{:.2},{},{},{},{},{},{},{},{},{},{},{},{},{},{made},{},{with},{belt_b},{s5_b},{},{},{},{},{},{},{},{},{tells},{reminds},{joiners},{breaches},{},{},{},{},{},{},{},{},{:.2}",
                    rec.hash, rec.brain_ns as f64 / 1e3 / (rec.ticks as f64 * n as f64), rec.visits as f64 / (rec.ticks as f64 * n as f64), tot(&|s| s.thinks),
                    sum_day(&|d| d.meals), sum_day(&|d| d.drinks), sum_day(&|d| d.gossip), sum_day(&|d| d.help), sum_day(&|d| d.proposals), sum_day(&|d| d.caught), sum_day(&|d| d.gored), sum_day(&|d| d.surprised), sum_day(&|d| d.said),
                    rec.heard as f64 / (rec.ticks as f64 * n as f64), trust1 as f64 / pairs, warm1 as f64 / pairs, hot as f64 / pairs, mean(&|s| s.total()), mean(&|s| s.place_count), rec.danger.iter().sum::<u32>(),
                    sum_day(&|d| d.surprised) as f64 * 1000.0 / tot(&|s| s.thinks).max(1) as f64,
                    ss(&|x| x.questions as u64), ss(&|x| x.by_habit as u64), ss(&|x| x.thought as u64), ss(&|x| x.refused as u64), ss(&|x| x.think_visits), ss(&|x| x.habit_fuel), ss(&|x| x.tell_fuel), ss(&|x| x.sleep_fuel),
                    ss(&|x| x.right_think as u64), ss(&|x| x.scored_think as u64), ss(&|x| x.right_habit as u64), ss(&|x| x.scored_habit as u64), ss(&|x| x.came as u64), shapes.len(),
                    th[0], tm[0], th[1], tm[1], th[2], tm[2], th[3], tm[3], bpairs.len(), tot(&|s| s.hunts_led), tot(&|s| s.solo), v.w.deer.iter().map(|d| d.missed).sum::<u32>(), ss(&|x| x.right_shadow as u64), ss(&|x| x.scored_shadow as u64), ss(&|x| x.right_last as u64), ss(&|x| x.scored_last as u64), run_s);
                writeln!(runs.lock().unwrap(), "{line}").unwrap();
                {
                    let mut df = daysf.lock().unwrap();
                    for (d, x) in nights.iter().enumerate() {
                        let dr = rec.day.get(d).copied().unwrap_or_default();
                        writeln!(df, "{seed},{mode},{d},{:.1},{:.1},{:.1},{:.1},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{}", x.warm_in, x.warm_out, x.odd_new, x.odd_local, x.miss_new, x.check_new, x.miss_local, x.check_local,
                            x.ash_miss, x.ash_check, x.bryn_ash_miss, x.ash_right, x.ash_right_notod, x.ash_right_last, x.ash_scored, dr.meals, dr.drinks, dr.gossip, x.o_right, x.o_notod, x.o_last, x.o_scored).unwrap();
                    }
                }
                let _ = ARRIVE;
                eprintln!("seed {seed} {mode} done");
            });
        }
    });
}

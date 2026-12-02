//! Habits S1 and S2: stage 5's village (round 3's `once` and `sight`, fluency as it was), many
//! valleys, each lived for a month, in each mode.
//! `cargo run --release --example habits_s1 -- <seeds> <people> <days> <modes> [tag]`
//! e.g. modes `s5+once+sight,s5+once+sight+hb,s5+once+sight+chains`.
//! Writes `out/habits/{runs,habits,chains,minds}<tag>.csv`, and (with `hb`) the gallery of S1's
//! habits with their strengths and records from the run, `out/habits/s1-gallery<tag>.html`.
//! Seeds run in parallel, one thread each; every run is single-threaded and deterministic.
//! `FV_SEED_FROM` starts at another seed; `FV_THREADS` sets how many at once.
//!
//! Everything here reads the world and the minds from outside, after the fact; no mind reads it.
use fv_mind_lab::habits::{card, kit, lang};
use fv_mind_lab::people::chains::{P_NAMES, TABLE_CAP};
use fv_mind_lab::village::runs::{run_with, stats, Setup};
use std::io::Write;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;

/// One habit's numbers over a run (summed over minds), for the gallery.
#[derive(Default, Clone)]
struct Agg { live: card::Live, slot_e: Vec<f64>, slot_b: Vec<f64>, minds: usize }

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let seeds: usize = a.get(1).and_then(|x| x.parse().ok()).unwrap_or(8);
    let n: usize = a.get(2).and_then(|x| x.parse().ok()).unwrap_or(20);
    let days: u32 = a.get(3).and_then(|x| x.parse().ok()).unwrap_or(30);
    let modes: Vec<String> = a.get(4).map(|m| m.split(',').map(String::from).collect()).unwrap_or(vec!["s5+once+sight".into(), "s5+once+sight+hb".into()]);
    let tag = a.get(5).cloned().unwrap_or_default();
    std::fs::create_dir_all("out/habits").unwrap();
    let f = |name: &str| Mutex::new(std::fs::File::create(format!("out/habits/{name}{tag}.csv")).unwrap());
    let (runs, habitsf, chainsf, mindsf) = (f("runs"), f("habits"), f("chains"), f("minds"));
    writeln!(runs.lock().unwrap(), "seed,mode,n,days,hash,run_s,thinks,meals,drinks,gossip,help,proposals,caught,gored,surprised,said,heard_per_tick,trust,warmth,warm_sat,bytes_per_person,places,danger_ticks,surprised_per_1000_thinks,\
slept_at_camp,think_reads,question_reads,habit_fuel,consol_units,total_cost,questions,by_habit,thought,right_think,scored_think,right_habit,scored_habit,right_shadow,scored_shadow,right_last,scored_last,came,habit_b,chain_b,chain_units,chain_eps,chain_dropped,chain_day_b_max,chain_day_b_mean").unwrap();
    writeln!(habitsf.lock().unwrap(), "seed,mode,habit,minds,fired,fire_mean,pushed,followed,overridden,kept,broken,lapsed,refused,answered,asks,ask_fuel,observe_fuel,forget_fuel,strength_mean,strength_min,strength_max,dormant,revived").unwrap();
    writeln!(chainsf.lock().unwrap(), "seed,mode,pattern,ctx_choices,ctx_good,keys,keys_good1,keys_good3,keys_good5,keys_good10,minds_good3,minds_good5,minds_good10,best_good_median,generic_rep5").unwrap();
    writeln!(mindsf.lock().unwrap(), "seed,mode,person,reactivity,pattern,keys,best_n,best_good,best_good_month,keys_good5").unwrap();
    let from: u64 = std::env::var("FV_SEED_FROM").ok().and_then(|x| x.parse().ok()).unwrap_or(1);
    let jobs: Vec<(u64, String)> = (from..from + seeds as u64).flat_map(|s| modes.iter().map(move |m| (s, m.clone()))).collect();
    let next = AtomicUsize::new(0);
    let threads = std::env::var("FV_THREADS").ok().and_then(|x| x.parse().ok()).unwrap_or_else(|| std::thread::available_parallelism().map(|x| x.get()).unwrap_or(4));
    let descs: Vec<lang::Desc> = kit::S1.iter().map(|s| kit::load(s)).collect();
    let agg: Mutex<Vec<Agg>> = Mutex::new(vec![Agg::default(); descs.len()]);
    let gallery_runs = AtomicUsize::new(0);
    std::thread::scope(|sc| {
        for _ in 0..threads {
            sc.spawn(|| loop {
                let k = next.fetch_add(1, Ordering::Relaxed);
                let Some((seed, mode)) = jobs.get(k).cloned() else { break };
                let mut s = Setup::new(seed, n, days);
                s.apply_mode(&mode);
                let t_run = std::time::Instant::now();
                let (rec, v) = run_with(&s, 1, None, &mut |_, _| {});
                let run_s = t_run.elapsed().as_secs_f64();
                let st = stats(&v);
                let (mut trust1, mut warm1, mut hot) = (0i64, 0i64, 0);
                for p in &v.folk { for j in 0..n { if j == p.i { continue; } trust1 += p.trust(j) as i64; let w = p.warmth(j); warm1 += w as i64; if w >= 900 { hot += 1 } } }
                let pairs = (n * (n - 1)) as f64;
                let last = rec.after.last().unwrap();
                let mean = |f: &dyn Fn(&fv_mind_lab::village::runs::Storage) -> usize| last.iter().map(f).sum::<usize>() as f64 / n as f64;
                let tot = |f: &dyn Fn(&fv_mind_lab::village::life::Stats) -> u32| st.iter().map(f).sum::<u32>();
                let sum_day = |f: &dyn Fn(&fv_mind_lab::village::runs::DayRec) -> u32| rec.day.iter().map(f).sum::<u32>();
                let s5s: Vec<&fv_mind_lab::people::stage5::Stage5> = v.folk.iter().filter_map(|p| p.s5()).collect();
                let ss = |f: &dyn Fn(&fv_mind_lab::people::stage5::S5Stats) -> u64| s5s.iter().map(|x| f(&x.stats)).sum::<u64>();
                let slept: usize = rec.slept.iter().map(|x| x.iter().filter(|&&c| c == 0).count()).sum();
                let slept_n: usize = rec.slept.iter().map(|x| x.len()).sum();
                let hfuel: u64 = s5s.iter().filter_map(|x| x.big.as_ref()).map(|b| b.stats.iter().map(|h| h.ask_fuel + h.observe_fuel + h.forget_fuel).sum::<u64>()).sum();
                let consol: i64 = v.folk.iter().map(|p| p.m.consol.total_units).sum();
                let qreads = ss(&|x| x.think_visits);
                let total = rec.visits + qreads + hfuel + consol.max(0) as u64;
                let habit_b: usize = s5s.iter().map(|x| x.big.as_ref().map_or(0, |b| b.bytes())).sum();
                let chain_b: usize = s5s.iter().map(|x| x.chains.as_ref().map_or(0, |c| c.bytes())).sum();
                let cst = |f: &dyn Fn(&fv_mind_lab::people::chains::ChainStats) -> u64| s5s.iter().filter_map(|x| x.chains.as_ref()).map(|c| f(&c.stats)).sum::<u64>();
                let cmax = s5s.iter().filter_map(|x| x.chains.as_ref()).map(|c| c.stats.max_day_bytes).max().unwrap_or(0);
                let cdays = cst(&|c| c.days).max(1);
                let line = format!("{seed},{mode},{n},{days},{:016x},{run_s:.2},{},{},{},{},{},{},{},{},{},{},{:.4},{:.1},{:.1},{:.5},{:.0},{:.2},{},{:.3},{:.4},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{:.0}",
                    rec.hash, tot(&|s| s.thinks), sum_day(&|d| d.meals), sum_day(&|d| d.drinks), sum_day(&|d| d.gossip), sum_day(&|d| d.help), sum_day(&|d| d.proposals), sum_day(&|d| d.caught), sum_day(&|d| d.gored), sum_day(&|d| d.surprised), sum_day(&|d| d.said),
                    rec.heard as f64 / (rec.ticks as f64 * n as f64), trust1 as f64 / pairs, warm1 as f64 / pairs, hot as f64 / pairs, mean(&|s| s.total()), mean(&|s| s.place_count), rec.danger.iter().sum::<u32>(),
                    sum_day(&|d| d.surprised) as f64 * 1000.0 / tot(&|s| s.thinks).max(1) as f64, slept as f64 / slept_n.max(1) as f64,
                    rec.visits, qreads, hfuel, consol, total,
                    ss(&|x| x.questions as u64), ss(&|x| x.by_habit as u64), ss(&|x| x.thought as u64), ss(&|x| x.right_think as u64), ss(&|x| x.scored_think as u64), ss(&|x| x.right_habit as u64), ss(&|x| x.scored_habit as u64),
                    ss(&|x| x.right_shadow as u64), ss(&|x| x.scored_shadow as u64), ss(&|x| x.right_last as u64), ss(&|x| x.scored_last as u64), ss(&|x| x.came as u64),
                    habit_b, chain_b, cst(&|c| c.units), cst(&|c| c.eps), cst(&|c| c.dropped), cmax, cst(&|c| c.day_bytes_sum) as f64 / cdays as f64);
                writeln!(runs.lock().unwrap(), "{line}").unwrap();
                // Per habit.
                if s5s.iter().any(|x| x.big.is_some()) {
                    let mut hl = String::new();
                    let mut g0 = agg.lock().unwrap();
                    // The gallery shows the full set only (mode ending in "+hb"), not the ablations.
                    let full = mode.ends_with("+hb");
                    if full { gallery_runs.fetch_add(1, Ordering::Relaxed); }
                    let mut scratch = vec![Agg::default(); descs.len()];
                    let g: &mut Vec<Agg> = if full { &mut g0 } else { &mut scratch };
                    for (hk, d) in descs.iter().enumerate() {
                        let mut x = fv_mind_lab::people::bighabit::HStat::default();
                        let mut str_: Vec<i32> = vec![];
                        let (mut dormant, mut minds) = (0, 0);
                        let (mut se, mut sb) = (vec![0f64; d.slots.len()], vec![0f64; d.slots.len()]);
                        for p in &v.folk {
                            let Some(b) = p.s5().and_then(|s| s.big.as_ref()) else { continue };
                            // (Ablations hold only some habits: matched by name.)
                            let Some(h) = b.habits.iter().position(|x| x.desc.name == d.name) else { continue };
                            minds += 1;
                            let y = b.stats[h];
                            x.fired += y.fired; x.fire_sum += y.fire_sum; x.pushed += y.pushed; x.followed += y.followed; x.overridden += y.overridden; x.kept += y.kept; x.broken += y.broken; x.lapsed += y.lapsed; x.refused += y.refused;
                            x.answered += y.answered; x.asks += y.asks; x.ask_fuel += y.ask_fuel; x.observe_fuel += y.observe_fuel; x.forget_fuel += y.forget_fuel; x.revived += y.revived;
                            str_.push(p.hb_strength(h));
                            if p.m.is_cold(b.node[h]) { dormant += 1; }
                            for (k, st) in b.habits[h].slots.iter().enumerate() {
                                let (e, by) = match st { fv_mind_lab::habits::run::St::T(t) => (t.keys.len(), t.keys.len() * 4 * (d.slots[k].key.len() + fv_mind_lab::habits::run::cell_ints(d.slots[k].cell))), fv_mind_lab::habits::run::St::R(r) => (r.recs.len(), r.recs.len() * 4 * lang::NF) };
                                se[k] += e as f64; sb[k] += by as f64;
                            }
                        }
                        let sm = str_.iter().map(|&s| s as f64).sum::<f64>() / str_.len().max(1) as f64;
                        hl.push_str(&format!("{seed},{mode},{},{minds},{},{:.0},{},{},{},{},{},{},{},{},{},{},{},{},{sm:.1},{},{},{dormant},{}\n", d.name, x.fired, x.fire_sum as f64 / x.fired.max(1) as f64, x.pushed, x.followed, x.overridden, x.kept, x.broken, x.lapsed, x.refused, x.answered, x.asks, x.ask_fuel, x.observe_fuel, x.forget_fuel,
                            str_.iter().min().unwrap_or(&0), str_.iter().max().unwrap_or(&0), x.revived));
                        if minds == 0 { continue; }
                        let a = &mut g[hk];
                        let l = &mut a.live;
                        l.strengths.extend(&str_); l.fired += x.fired; l.pushed += x.pushed; l.followed += x.followed; l.overridden += x.overridden; l.refused += x.refused; l.kept += x.kept; l.broken += x.broken; l.lapsed += x.lapsed;
                        l.asks += x.asks; l.observe_fuel += x.observe_fuel; l.answered += x.answered; l.dormant += dormant; l.revived += x.revived;
                        l.fuel_per_fire += x.ask_fuel as f64;
                        if a.slot_e.is_empty() { a.slot_e = vec![0.0; d.slots.len()]; a.slot_b = vec![0.0; d.slots.len()]; }
                        for k in 0..d.slots.len() { a.slot_e[k] += se[k]; a.slot_b[k] += sb[k]; }
                        a.minds += minds;
                    }
                    habitsf.lock().unwrap().write_all(hl.as_bytes()).unwrap();
                }
                // Thought chains (S2): per pattern kind, how often a choice recurs with a good outcome.
                if s5s.iter().any(|x| x.chains.is_some()) {
                    let (mut cl, mut ml) = (String::new(), String::new());
                    for (pk, pname) in P_NAMES.iter().enumerate() {
                        let pk = pk as u8;
                        let (mut keys, mut k1, mut k3, mut k5, mut k10, mut m3, mut m5, mut m10) = (0, 0, 0, 0, 0, 0, 0, 0);
                        let mut bests: Vec<u32> = vec![];
                        let (mut ctx, mut ctxg, mut rep5) = (0u64, 0u64, 0u64);
                        for p in &v.folk {
                            let Some(c) = p.s5().and_then(|s| s.chains.as_ref()) else { continue };
                            ctx += c.stats.ctx[pk as usize]; ctxg += c.stats.ctx_good[pk as usize];
                            if pk == 0 { rep5 += c.stats.generic_rep5; }
                            let ts: Vec<_> = c.table.iter().filter(|t| t.p == pk).collect();
                            keys += ts.len();
                            k1 += ts.iter().filter(|t| t.good >= 1).count(); k3 += ts.iter().filter(|t| t.good >= 3).count(); k5 += ts.iter().filter(|t| t.good >= 5).count(); k10 += ts.iter().filter(|t| t.good >= 10).count();
                            let best = ts.iter().max_by_key(|t| (t.good, t.n));
                            let bg = best.map_or(0, |t| t.good);
                            m3 += (bg >= 3) as u32; m5 += (bg >= 5) as u32; m10 += (bg >= 10) as u32;
                            bests.push(bg);
                            let bm = c.stats.months.iter().filter(|m| (m.0).0 == pk).map(|m| m.2).max().unwrap_or(0);
                            ml.push_str(&format!("{seed},{mode},{},{},{pname},{},{},{bg},{bm},{}\n", p.i, p.m.temperament.reactivity, ts.len(), best.map_or(0, |t| t.n), ts.iter().filter(|t| t.good >= 5).count()));
                        }
                        bests.sort_unstable();
                        let med = bests.get(bests.len() / 2).copied().unwrap_or(0);
                        cl.push_str(&format!("{seed},{mode},{pname},{ctx},{ctxg},{keys},{k1},{k3},{k5},{k10},{m3},{m5},{m10},{med},{rep5}\n"));
                    }
                    chainsf.lock().unwrap().write_all(cl.as_bytes()).unwrap();
                    mindsf.lock().unwrap().write_all(ml.as_bytes()).unwrap();
                    let _ = TABLE_CAP;
                }
                eprintln!("seed {seed} {mode} done ({run_s:.1} s)");
            });
        }
    });
    // The gallery: S1's habits with their strengths and records from this study.
    let runs_n = gallery_runs.load(Ordering::Relaxed);
    if runs_n > 0 {
        let env: Vec<&lang::Desc> = descs.iter().collect();
        let g = agg.lock().unwrap();
        let cards: Vec<String> = descs.iter().enumerate().map(|(h, d)| {
            let mut l = g[h].live.clone();
            l.fuel_per_fire = if l.fired > 0 { l.fuel_per_fire / l.fired as f64 } else { 0.0 };
            l.slots = (0..d.slots.len()).map(|k| (g[h].slot_e[k] / g[h].minds.max(1) as f64, g[h].slot_b[k] / g[h].minds.max(1) as f64)).collect();
            l.note = format!("From {runs_n} valleys × {days} days × {n} people (stage 5's village with round 3's once and sight; fluency as it was). Strengths at the end of the month.");
            card::card(d, &env, Some(&l))
        }).collect();
        let intro = format!("<p>Habits S1: five hand-written habits, each a node of the mind with node inputs, a program with its own memory, and outputs that push activation onto the mind's own nodes. The mind still chooses.</p><p>Each card is drawn the same way from the habit's description: what it listens to, what it keeps, each decision it makes, what it pushes and predicts, its strength and record, and its worst-case cost. The numbers come from {runs_n} simulated valleys.</p>");
        std::fs::write(format!("out/habits/s1-gallery{tag}.html"), card::page("Habits S1: the hand-written habits", &intro, &cards)).unwrap();
    }
}

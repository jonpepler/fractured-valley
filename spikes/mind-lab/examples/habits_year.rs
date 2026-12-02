//! Habits S2 in a year: round 3's year in three villages (`once`, `sight`, fluency as it was), with
//! thought chains recorded (`chains`). Per run, per pattern: how often a choice recurs with a good
//! outcome, in all and within a month.
//! `cargo run --release --example habits_year -- <seeds> <days> <modes> [tag]`
//! Writes `out/habits/{year_runs,year_chains,year_minds}<tag>.csv`. `FV_SEED_FROM`, `FV_THREADS`.
use fv_mind_lab::people::chains::P_NAMES;
use fv_mind_lab::village::year::{run_measured, YearSetup};
use std::io::Write;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let seeds: usize = a.get(1).and_then(|x| x.parse().ok()).unwrap_or(4);
    let days: u32 = a.get(2).and_then(|x| x.parse().ok()).unwrap_or(365);
    let modes: Vec<String> = a.get(3).map(|m| m.split(',').map(String::from).collect()).unwrap_or(vec!["s5+once+sight+chains".into()]);
    let tag = a.get(4).cloned().unwrap_or_default();
    std::fs::create_dir_all("out/habits").unwrap();
    let f = |name: &str| Mutex::new(std::fs::File::create(format!("out/habits/{name}{tag}.csv")).unwrap());
    let (runs, chainsf, mindsf) = (f("year_runs"), f("year_chains"), f("year_minds"));
    writeln!(runs.lock().unwrap(), "seed,mode,days,people,hash,run_s,chain_b,chain_units,chain_eps,chain_dropped,chain_day_b_max,chain_day_b_mean,table_b_max").unwrap();
    writeln!(chainsf.lock().unwrap(), "seed,mode,pattern,ctx_choices,ctx_good,keys,keys_good1,keys_good3,keys_good5,keys_good10,minds_good3,minds_good5,minds_good10,best_good_median,minds_month_good5,generic_rep5").unwrap();
    writeln!(mindsf.lock().unwrap(), "seed,mode,person,reactivity,pattern,keys,best_n,best_good,best_good_month,keys_good5").unwrap();
    let from: u64 = std::env::var("FV_SEED_FROM").ok().and_then(|x| x.parse().ok()).unwrap_or(1);
    let jobs: Vec<(u64, String)> = (from..from + seeds as u64).flat_map(|s| modes.iter().map(move |m| (s, m.clone()))).collect();
    let next = AtomicUsize::new(0);
    let threads = std::env::var("FV_THREADS").ok().and_then(|x| x.parse().ok()).unwrap_or(4);
    std::thread::scope(|sc| {
        for _ in 0..threads {
            sc.spawn(|| loop {
                let k = next.fetch_add(1, Ordering::Relaxed);
                let Some((seed, mode)) = jobs.get(k).cloned() else { break };
                let mut s = YearSetup::new(seed, days);
                s.apply_mode(&mode);
                let t = std::time::Instant::now();
                let (rec, v, _) = run_measured(&s, 1, None, false);
                let run_s = t.elapsed().as_secs_f64();
                let cs: Vec<&fv_mind_lab::people::chains::Chains> = v.folk.iter().filter_map(|p| p.s5().and_then(|x| x.chains.as_deref())).collect();
                let sum = |f: &dyn Fn(&fv_mind_lab::people::chains::ChainStats) -> u64| cs.iter().map(|c| f(&c.stats)).sum::<u64>();
                let days_n = sum(&|c| c.days).max(1);
                writeln!(runs.lock().unwrap(), "{seed},{mode},{days},{},{:016x},{run_s:.1},{},{},{},{},{},{:.0},{}", v.folk.len(), rec.hash, cs.iter().map(|c| c.bytes()).sum::<usize>(), sum(&|c| c.units), sum(&|c| c.eps), sum(&|c| c.dropped),
                    cs.iter().map(|c| c.stats.max_day_bytes).max().unwrap_or(0), sum(&|c| c.day_bytes_sum) as f64 / days_n as f64, cs.iter().map(|c| c.table.len() * 21).max().unwrap_or(0)).unwrap();
                let (mut cl, mut ml) = (String::new(), String::new());
                for (pk, pname) in P_NAMES.iter().enumerate() {
                    let pk = pk as u8;
                    let (mut keys, mut k1, mut k3, mut k5, mut k10, mut m3, mut m5, mut m10, mut mm5) = (0, 0, 0, 0, 0, 0, 0, 0, 0);
                    let (mut ctx, mut ctxg, mut rep5) = (0u64, 0u64, 0u64);
                    let mut bests = vec![];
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
                        mm5 += (bm >= 5) as u32;
                        ml.push_str(&format!("{seed},{mode},{},{},{pname},{},{},{bg},{bm},{}\n", p.i, p.m.temperament.reactivity, ts.len(), best.map_or(0, |t| t.n), ts.iter().filter(|t| t.good >= 5).count()));
                    }
                    bests.sort_unstable();
                    let med = bests.get(bests.len() / 2).copied().unwrap_or(0);
                    cl.push_str(&format!("{seed},{mode},{pname},{ctx},{ctxg},{keys},{k1},{k3},{k5},{k10},{m3},{m5},{m10},{med},{mm5},{rep5}\n"));
                }
                chainsf.lock().unwrap().write_all(cl.as_bytes()).unwrap();
                mindsf.lock().unwrap().write_all(ml.as_bytes()).unwrap();
                eprintln!("seed {seed} {mode} done ({run_s:.0} s)");
            });
        }
    });
}

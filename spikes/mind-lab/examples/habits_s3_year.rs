//! Habits S3 in a year: round 3's year in three villages (`once`, `sight`), with the passive
//! rhythms, and habits grown in sleep against none. Per run: lives and cost; per grown habit: what
//! it is, when it grew, how strong it ended, whether it went dormant; the part-of-day null model.
//! `cargo run --release --example habits_s3_year -- <seeds> <days> <modes> [tag]`
//! Writes `out/habits/s3y-{runs,habits,tod}<tag>.csv`. `FV_SEED_FROM`, `FV_THREADS`.
use fv_mind_lab::people::chains::{NEED_NAMES, NEEDS};
use fv_mind_lab::village::year::{run_measured, YearSetup};
use std::io::Write;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let seeds: usize = a.get(1).and_then(|x| x.parse().ok()).unwrap_or(2);
    let days: u32 = a.get(2).and_then(|x| x.parse().ok()).unwrap_or(365);
    let modes: Vec<String> = a.get(3).map(|m| m.split(',').map(String::from).collect()).unwrap_or(vec!["s5+once+sight+rh".into(), "s5+once+sight+rh+grow".into()]);
    let tag = a.get(4).cloned().unwrap_or_default();
    std::fs::create_dir_all("out/habits").unwrap();
    let f = |name: &str| Mutex::new(std::fs::File::create(format!("out/habits/s3y-{name}{tag}.csv")).unwrap());
    let (runs, habitsf, todf) = (f("runs"), f("habits"), f("tod"));
    writeln!(runs.lock().unwrap(), "seed,mode,days,people,hash,run_s,meals,drinks,gossip,thinks,reads,bytes_end,warm_in_end,fire_fuel,tell_fuel,grow_units,chain_units,grown,grown_dormant,grown_by_quarter").unwrap();
    writeln!(habitsf.lock().unwrap(), "seed,mode,person,habit,need,tod,born,good,n,strength,dormant,fired,pushed_away,followed_away,kept,broken,revived,last_fire_day,woke_pushed,relearned,stored_strength,access,woke_strength,after_wake_pushed,after_wake_followed,after_wake_pushed_away,after_wake_followed_away,ever_dormant_day").unwrap();
    writeln!(todf.lock().unwrap(), "seed,mode,person,need,need_choices,contexts,contexts_above_null_int,contexts_place_matters").unwrap();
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
                let (rec, v, _) = run_measured(&s, 1, None, true);
                let run_s = t.elapsed().as_secs_f64();
                let sum = |f: &dyn Fn(&fv_mind_lab::village::year::DayV) -> u64| rec.days.iter().map(|d| d.iter().map(f).sum::<u64>()).sum::<u64>();
                let last = rec.days.last().unwrap();
                let ppl: usize = last.iter().map(|d| d.people).sum::<usize>().max(1);
                let bytes_end = last.iter().map(|d| d.bytes * d.people as f64).sum::<f64>() / ppl as f64;
                let warm_end = last.iter().map(|d| d.warm_in * d.people as f64).sum::<f64>() / ppl as f64;
                let s5s: Vec<&fv_mind_lab::people::stage5::Stage5> = v.folk.iter().filter_map(|p| p.s5()).collect();
                let hs = |f: &dyn Fn(&fv_mind_lab::people::bighabit::HStat) -> u64| s5s.iter().filter_map(|x| x.big.as_ref()).map(|b| b.stats.iter().map(f).sum::<u64>()).sum::<u64>();
                let grow_u: u64 = s5s.iter().filter_map(|x| x.chains.as_ref().and_then(|c| c.grow.as_ref())).map(|g| g.units).sum();
                let chain_u: u64 = s5s.iter().filter_map(|x| x.chains.as_ref()).map(|c| c.stats.units).sum();
                let (mut grown, mut dorm) = (0, 0);
                let mut quarters = [0u32; 4];
                let mut hl = String::new();
                let mut tl = String::new();
                for p in &v.folk {
                    if let Some(c) = p.s5().and_then(|x| x.chains.as_ref()) {
                        let g = &c.study.as_ref().expect("studies kept").tod_full;
                        for d in 0..NEEDS {
                            if g.dn[d] == 0 { continue; }
                            let (mut ctxs, mut sig, mut both) = (0, 0, 0);
                            for kk in 0..6u8 {
                                let Some(&n_ctx) = g.ctx.get(&(d as u8, kk)) else { continue };
                                let Some((t, nt, good, _)) = g.best(d as u8, kk) else { continue };
                                ctxs += 1;
                                let gall = g.out.get(&(d as u8, t)).copied().unwrap_or(0).max(good);
                                if fv_mind_lab::people::grow::significant(good, gall, n_ctx, g.dn[d]).is_some() { sig += 1; if fv_mind_lab::people::grow::place_matters(good, nt, fv_mind_lab::people::grow::ctx_good(g, d as u8, kk), n_ctx) { both += 1; } }
                            }
                            tl.push_str(&format!("{seed},{mode},{},{},{},{ctxs},{sig},{both}\n", p.i, NEED_NAMES[d], g.dn[d]));
                        }
                    }
                    let Some(b) = p.s5().and_then(|x| x.big.as_ref()) else { continue };
                    for h in 0..b.habits.len() {
                        let o = b.origin[h];
                        if !o.grown { continue; }
                        let dormant = p.hb_dormant(h);
                        grown += 1; if dormant { dorm += 1; }
                        quarters[((o.night * 4) / days.max(1)).min(3) as usize] += 1;
                        let x = b.stats[h];
                        hl.push_str(&format!("{seed},{mode},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{}\n", p.i, b.habits[h].desc.name, NEED_NAMES[o.drive as usize], fv_mind_lab::habits::lang::TOD_WORDS[o.tod as usize], o.night, o.good, o.n, p.hb_strength(h), dormant as u8, x.fired, x.pushed_away, x.followed_away, x.kept, x.broken, x.revived, if b.last_fire[h] == u32::MAX { -1 } else { (b.last_fire[h] / fv_mind_lab::people::scenarios::DAY) as i64 }, x.woke_pushed, x.relearned, p.hb_stored_strength(h), b.access.get(h).copied().unwrap_or(-1), x.woke_strength, x.after_wake_pushed, x.after_wake_followed, x.after_wake_pushed_away, x.after_wake_followed_away, x.first_dormant.map_or(-1, |d| d as i64)));
                    }
                }
                writeln!(runs.lock().unwrap(), "{seed},{mode},{days},{},{:016x},{run_s:.0},{},{},{},{},{},{bytes_end:.0},{warm_end:.1},{},{},{grow_u},{chain_u},{grown},{dorm},{}", v.folk.len(), rec.hash, sum(&|d| d.meals as u64), sum(&|d| d.drinks as u64), sum(&|d| d.gossip as u64), sum(&|d| d.thinks), sum(&|d| d.reads),
                    hs(&|h| h.ask_fuel), hs(&|h| h.observe_fuel), quarters.iter().map(|q| q.to_string()).collect::<Vec<_>>().join("/")).unwrap();
                habitsf.lock().unwrap().write_all(hl.as_bytes()).unwrap();
                todf.lock().unwrap().write_all(tl.as_bytes()).unwrap();
                eprintln!("seed {seed} {mode} done ({run_s:.0} s)");
            });
        }
    });
}

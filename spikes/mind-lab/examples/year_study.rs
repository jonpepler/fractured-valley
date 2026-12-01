//! Round 2, stage 6: a year in three villages, over many seeds.
//! `cargo run --release --example year_study -- <seeds> <days> <modes> [tag]`
//! (modes: a comma list, e.g. `s5,s5+nofluency`; see `YearSetup::apply_mode`).
//! Writes `out/year/{runs,days,people,culture}<tag>.csv`, one seed at a time per thread, each run
//! single-threaded and deterministic. A seed and mode already in `runs<tag>.csv` is skipped, so
//! an interrupted study resumes. `FV_SEED_FROM` starts at another seed; `FV_THREADS` sets how many
//! runs at once.
//!
//! Everything measured reads the world and the minds from outside; no mind reads it.
use fv_mind_lab::village::year::{run, YearSetup, DAY_HEADER, VILLAGES};
use std::io::Write;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let seeds: usize = a.get(1).and_then(|x| x.parse().ok()).unwrap_or(4);
    let days: u32 = a.get(2).and_then(|x| x.parse().ok()).unwrap_or(365);
    let modes: Vec<String> = a.get(3).map(|m| m.split(',').map(String::from).collect()).unwrap_or(vec!["s5".into()]);
    let tag = a.get(4).cloned().unwrap_or_default();
    std::fs::create_dir_all("out/year").unwrap();
    let path = |name: &str| format!("out/year/{name}{tag}.csv");
    let done: Vec<(u64, String)> = std::fs::read_to_string(path("runs")).unwrap_or_default().lines().skip(1)
        .filter_map(|l| { let f: Vec<&str> = l.split(',').collect(); Some((f.first()?.parse().ok()?, f.get(1)?.to_string())) }).collect();
    let open = |name: &str, header: &str| {
        let p = path(name);
        let fresh = !std::path::Path::new(&p).exists();
        let mut f = std::fs::OpenOptions::new().create(true).append(true).open(&p).unwrap();
        if fresh { writeln!(f, "{header}").unwrap(); }
        Mutex::new(f)
    };
    let runs = open("runs", "seed,mode,days,people,sizes,hash,wall_s,brain_us_per_mind_tick,reads_per_mind_tick,thinks,meals,drinks,gossip,trips,away_ticks,notes,bytes_end,s5_b_end,cold_b_end,flu_counted,flu_could_not_fail,flu_capped,flu_ev,bytes_max_end");
    let daysf = open("days", DAY_HEADER);
    let peoplef = open("people", "seed,mode,village,person,reactivity,aggression,honesty,helpful,walked,surprised,danger,at_camp,awake,away,trips,meals,drinks,gossip_said,gossip_heard,warm_in_end,warm_out_end,warm_from_in,bytes_end,places_end,told_end,thinks");
    let culturef = open("culture", "seed,mode,day,group,minds,bytes,distinct,distinct_coarse,learnt,learnt_distinct,jac_in,jac_out,jac_in_learnt,jac_out_learnt");
    let pairsf = open("pairs", "seed,mode,scope,seen_more_from,pairs,warm_then,warm_end");
    let from: u64 = std::env::var("FV_SEED_FROM").ok().and_then(|x| x.parse().ok()).unwrap_or(1);
    let jobs: Vec<(u64, String)> = (from..from + seeds as u64).flat_map(|s| modes.iter().map(move |m| (s, m.clone()))).filter(|j| !done.contains(j)).collect();
    let next = AtomicUsize::new(0);
    let threads = std::env::var("FV_THREADS").ok().and_then(|x| x.parse().ok()).unwrap_or_else(|| std::thread::available_parallelism().map(|x| x.get()).unwrap_or(4));
    std::thread::scope(|sc| {
        for _ in 0..threads {
            sc.spawn(|| loop {
                let k = next.fetch_add(1, Ordering::Relaxed);
                let Some((seed, mode)) = jobs.get(k).cloned() else { break };
                let mut s = YearSetup::new(seed, days);
                s.apply_mode(&mode);
                let (rec, v, info) = run(&s, 1, None);
                let n = rec.n;
                let sizes: Vec<String> = s.sizes().iter().map(|x| x.to_string()).collect();
                let mut lines = String::new();
                for (d, row) in rec.days.iter().enumerate() { for (vk, x) in row.iter().enumerate() { lines.push_str(&x.csv(seed, &mode, d as u32, vk)); lines.push('\n'); } }
                daysf.lock().unwrap().write_all(lines.as_bytes()).unwrap();
                let mut pl = String::new();
                for (i, p) in v.folk.iter().enumerate() {
                    let k = info.village[i];
                    let r = &rec.people[i];
                    let l = p.village.as_ref().unwrap().stats;
                    let (mut wi, mut ni, mut wo, mut no, mut wf, mut nf) = (0i64, 0, 0i64, 0, 0i64, 0);
                    for j in 0..n { if j == i { continue; } if info.village[j] == k { wi += p.warmth(j) as i64; ni += 1; wf += v.folk[j].warmth(i) as i64; nf += 1; } else { wo += p.warmth(j) as i64; no += 1; } }
                    let st = fv_mind_lab::village::runs::storage(p, n);
                    pl.push_str(&format!("{seed},{mode},{k},{i},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{:.1},{:.1},{:.1},{},{},{},{}\n", p.m.temperament.reactivity, p.m.temperament.aggression, p.traits.honesty, p.traits.helpful,
                        r.walked, r.surprised, r.danger, r.at_camp, r.awake, r.away, r.trips, r.meals, r.drinks, l.gossip_said, l.gossip_heard,
                        wi as f64 / ni.max(1) as f64, wo as f64 / no.max(1) as f64, wf as f64 / nf.max(1) as f64, st.total(), st.place_count, st.told, l.thinks));
                }
                peoplef.lock().unwrap().write_all(pl.as_bytes()).unwrap();
                let mut cl = String::new();
                for c in &rec.culture { for g in &c.groups { cl.push_str(&format!("{seed},{mode},{},{},{},{},{},{},{},{},{:.4},{:.4},{:.4},{:.4}\n", c.day, g.0, g.1, g.2, g.3, g.4, g.5, g.6, c.jac_in, c.jac_out, c.jac_in_l, c.jac_out_l)); } }
                culturef.lock().unwrap().write_all(cl.as_bytes()).unwrap();
                let mut prl = String::new();
                for x in &rec.pairs { prl.push_str(&format!("{seed},{mode},{},{},{},{:.1},{:.1}\n", x.0, fv_mind_lab::village::year::SEEN_BINS[x.1], x.2, x.3, x.4)); }
                pairsf.lock().unwrap().write_all(prl.as_bytes()).unwrap();
                let sum = |f: &dyn Fn(&fv_mind_lab::village::year::DayV) -> u64| rec.days.iter().flat_map(|r| r.iter()).map(f).sum::<u64>();
                let thinks = sum(&|d| d.thinks); let reads = sum(&|d| d.reads);
                let last = rec.days.last().map(|r| r.clone()).unwrap_or_default();
                let mean_last = |f: &dyn Fn(&fv_mind_lab::village::year::DayV) -> f64| (0..VILLAGES).map(|k| f(&last[k]) * last[k].people as f64).sum::<f64>() / n as f64;
                let line = format!("{seed},{mode},{days},{n},{},{:016x},{:.1},{:.2},{:.1},{thinks},{},{},{},{},{},{},{:.0},{:.0},{:.0}", sizes.join("/"), rec.hash, rec.wall_s,
                    rec.brain_ns as f64 / 1e3 / (rec.ticks as f64 * n as f64), reads as f64 / thinks.max(1) as f64,
                    sum(&|d| d.meals as u64), sum(&|d| d.drinks as u64), sum(&|d| d.gossip as u64), sum(&|d| d.trips as u64), sum(&|d| d.away as u64), v.w.notes.len(),
                    mean_last(&|d| d.bytes), mean_last(&|d| d.s5), mean_last(&|d| d.cold));
                let fl = v.folk.iter().fold([0u64; 4], |mut a, p| { if let Some(x) = p.s5() { for k in 0..4 { a[k] += x.flu_stats[k]; } } a });
                let line = format!("{line},{},{},{},{},{}", fl[0], fl[1], fl[2], fl[3], last.iter().map(|d| d.bytes_max).max().unwrap_or(0));
                writeln!(runs.lock().unwrap(), "{line}").unwrap();
                eprintln!("seed {seed} {mode} done in {:.0} s", rec.wall_s);
            });
        }
    });
}

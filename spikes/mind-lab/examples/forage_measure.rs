//! Round 3 (11.2 A): does a hungry person go to fruit it can see? A measure only.
//! `cargo run --release --example forage_measure -- <year|month> <seeds> <days> <mode> [from_day] [seed_from]`
//! `year`: the three villages (`village::year`, mode as `YearSetup::apply_mode`); `month`: stage 5's
//! village of 20 (`village::runs`, mode as `Setup::apply_mode`). Episodes are counted from
//! `from_day` on. Runs seeds in parallel; prints the report per seed and pooled, and a CSV
//! (`out/forage/<kind>_<mode>.csv`).
use fv_mind_lab::people::scenarios::DAY;
use fv_mind_lab::village::forage::Forage;
use fv_mind_lab::village::{runs, year};
use std::sync::Mutex;

fn add(a: &mut Forage, b: &Forage) {
    for k in 0..a.by_choice.len() { for q in 0..5 { a.by_choice[k][q] += b.by_choice[k][q]; } }
    for (x, y) in [(&mut a.at_place, &b.at_place), (&mut a.on_mind, &b.on_mind), (&mut a.thirsty, &b.thirsty), (&mut a.here, &b.here)] { for k in 0..2 { for q in 0..2 { x[k][q] += y[k][q]; } } }
    a.episodes += b.episodes; a.ate += b.ate; a.reached += b.reached; a.closer += b.closer; a.d0_sum += b.d0_sum;
    a.hungry_fruit_ticks += b.hungry_fruit_ticks; a.hungry_fruit_on_mind += b.hungry_fruit_on_mind;
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let kind = a.get(1).cloned().unwrap_or("year".into());
    let seeds: u64 = a.get(2).and_then(|x| x.parse().ok()).unwrap_or(2);
    let days: u32 = a.get(3).and_then(|x| x.parse().ok()).unwrap_or(30);
    let mode = a.get(4).cloned().unwrap_or("s5".into());
    let from_day: u32 = a.get(5).and_then(|x| x.parse().ok()).unwrap_or(0);
    let seed_from: u64 = a.get(6).and_then(|x| x.parse().ok()).unwrap_or(1);
    let all = Mutex::new((Forage::default(), String::new(), 0u64, 0u64));
    let next = std::sync::atomic::AtomicU64::new(seed_from);
    let threads = std::env::var("FV_THREADS").ok().and_then(|x| x.parse().ok()).unwrap_or(4);
    std::thread::scope(|sc| {
        for _ in 0..threads {
            sc.spawn(|| loop {
                let seed = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                if seed >= seed_from + seeds { break; }
                let (f, meals, pd) = if kind == "year" {
                    let mut s = year::YearSetup::new(seed, days);
                    s.apply_mode(&mode);
                    let (mut v, _) = year::build(&s);
                    let n = v.folk.len();
                    let ord: Vec<usize> = (0..n).collect();
                    let mut f = Forage::new(n);
                    let mut meals0 = 0u64;
                    for _ in 0..days * DAY {
                        f.before(&v);
                        v.step(1, &ord);
                        if v.w.tick == from_day * DAY { meals0 = v.w.village.as_ref().unwrap().meals.iter().map(|&x| x as u64).sum(); }
                        if v.w.tick >= from_day * DAY { f.tick(&v); }
                        v.w.log.clear(); v.w.said.clear();
                    }
                    let meals: u64 = v.w.village.as_ref().unwrap().meals.iter().map(|&x| x as u64).sum::<u64>() - meals0;
                    (f, meals, n as u64 * (days - from_day) as u64)
                } else {
                    let mut s = runs::Setup::new(seed, 20, days);
                    s.apply_mode(&mode);
                    let mut f = Forage::new(s.people);
                    let mut v = runs::build(&s);
                    let ord: Vec<usize> = (0..v.folk.len()).collect();
                    // (As `runs::run_with` steps it, with `before` ahead of each tick.)
                    let mut meals0 = 0u64;
                    for _ in 0..days * DAY { runs::set_tiers(&mut v, &s); f.before(&v); v.step(1, &ord); if v.w.tick == from_day * DAY { meals0 = v.w.village.as_ref().unwrap().meals.iter().map(|&x| x as u64).sum(); } if v.w.tick >= from_day * DAY { f.tick(&v); } v.w.log.clear(); v.w.said.clear(); }
                    let meals: u64 = v.w.village.as_ref().unwrap().meals.iter().map(|&x| x as u64).sum::<u64>() - meals0;
                    (f, meals, 20 * (days - from_day) as u64)
                };
                let mut g = all.lock().unwrap();
                add(&mut g.0, &f);
                g.1 += &f.csv(&format!("{kind},{mode},{seed}"));
                g.2 += meals; g.3 += pd;
                eprintln!("seed {seed}: meals a person a day {:.3}\n{}", meals as f64 / pd as f64, f.report());
            });
        }
    });
    let g = all.into_inner().unwrap();
    println!("== {kind} {mode}, {seeds} seeds, days {from_day}..{days}: meals a person a day {:.3}\n{}", g.2 as f64 / g.3.max(1) as f64, g.0.report());
    std::fs::create_dir_all("out/forage").unwrap();
    std::fs::write(format!("out/forage/{kind}_{mode}_{from_day}_{days}.csv"), format!("kind,mode,seed,choice,episodes,ate,reached,closer,cells_at_start_sum\n{}", g.1)).unwrap();
}

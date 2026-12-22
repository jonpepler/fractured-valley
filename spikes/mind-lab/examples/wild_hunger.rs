//! A measure only: replays a wild run tick by tick and, for every hunger death, prints the dead
//! person's last 30 days (reserves, what they ate and burnt, illness, wounds, how far from home,
//! what they spent the day doing, their job) and their village's food on the death day and 30 days
//! before (larder, ripe plants and meat near the hut), and how their village-mates were faring.
//! Every 5 days it also prints each village's line (`food`): people alive, their mean fat, the
//! larder and its dried part, ripe plants and meat near the hut, and the world's meat and nuts put
//! into larders and larder food eaten so far.
//! It changes nothing in the run: the same mode and seed give the same world as `long_run`.
//! `cargo run --release --example wild_hunger -- MODE SEED [DAYS] [--ck DIR]`
//! With `--ck DIR` the report goes to `DIR/out.txt`, and every 30 days the world and this tool's
//! own records (each person's last 30 days, each village's food, the report's length) are saved
//! to `DIR/ck-DDDDDD.bin` (the last two kept). Run the same command again after a stop and it
//! carries on from the latest: the report is cut back to that point, so it comes out the same as
//! an unbroken run's. `DIR/out.txt` ends with `#done` when all days are in.
use fv_mind_lab::wild::fixed::dist;
use fv_mind_lab::wild::sense::Act;
use fv_mind_lab::wild::sim::{expand_mode, Sim, Spec};
use fv_mind_lab::wild::vital::{within, Metres};
use fv_mind_lab::wild::world::{winter_season, Cause, What, DAY_S, TICK};
use std::collections::VecDeque;
use std::io::Write;

/// One person's day, as measured.
#[derive(Clone, Default)]
struct Day { day: u32, doy: i32, fat_kj: i64, fed_kj: i64, ate_kj: i64, burnt_kj: i64, sick: u8, wounds: u8, pain: i32,
    home_m: i64, far_m: i64, eat: u32, walk: u32, stay: u32, sleep: u32, other: u32, job: u8 }

/// A village's food near its hut (within `NEAR`).
#[derive(Clone, Copy, Default)]
struct Food { larder_kj: i64, plant_mouthfuls: i64, plants_ripe: i64, meat_kj: i64 }

/// Positions are in metres: food counts as near within 3 km of the hut.
const NEAR: Metres = Metres(3_000);
const KEEP: usize = 30;

fn village_food(s: &Sim, v: usize) -> Food {
    let w = &s.w;
    let Some(&(hut, _)) = w.huts.get(v) else { return Food::default() };
    let (hx, hy) = (w.places[hut].x as i64, w.places[hut].y as i64);
    let mut f = Food::default();
    for p in &w.places {
        if !p.on { continue; }
        match p.what {
            What::Larder(u) if u as usize == v => f.larder_kj += p.amount as i64,
            What::Plant(_) | What::Carcass if within(p.x, p.y, hx as i32, hy as i32, NEAR) => {
                if matches!(p.what, What::Carcass) { f.meat_kj += p.amount as i64 } else if p.amount > 0 { f.plant_mouthfuls += p.amount as i64; f.plants_ripe += 1; }
            }
            _ => {}
        }
    }
    f
}

/// This tool's own records, as kept between days (and saved with the world in a checkpoint).
struct Rec { ring: Vec<VecDeque<Day>>, cur: Vec<Day>, eaten0: Vec<i64>, burnt0: Vec<i64>, food_hist: Vec<VecDeque<Food>>, dead_seen: Vec<bool> }

fn day_to(d: &Day, x: &mut Vec<i64>) {
    x.extend([d.day as i64, d.doy as i64, d.fat_kj, d.fed_kj, d.ate_kj, d.burnt_kj, d.sick as i64, d.wounds as i64, d.pain as i64,
        d.home_m, d.far_m, d.eat as i64, d.walk as i64, d.stay as i64, d.sleep as i64, d.other as i64, d.job as i64]);
}
fn day_from(x: &mut impl Iterator<Item = i64>) -> Day {
    let mut g = || x.next().expect("checkpoint records end early");
    Day { day: g() as u32, doy: g() as i32, fat_kj: g(), fed_kj: g(), ate_kj: g(), burnt_kj: g(), sick: g() as u8, wounds: g() as u8, pain: g() as i32,
        home_m: g(), far_m: g(), eat: g() as u32, walk: g() as u32, stay: g() as u32, sleep: g() as u32, other: g() as u32, job: g() as u8 }
}
/// The records as numbers, after `days_done` days and `out_len` bytes of report.
fn rec_to(r: &Rec, days_done: u32, out_len: u64) -> Vec<i64> {
    let mut x = vec![days_done as i64, out_len as i64, r.ring.len() as i64];
    for i in 0..r.ring.len() {
        x.extend([r.eaten0[i], r.burnt0[i], r.dead_seen[i] as i64]);
        day_to(&r.cur[i], &mut x);
        x.push(r.ring[i].len() as i64); for d in &r.ring[i] { day_to(d, &mut x); }
    }
    x.push(r.food_hist.len() as i64);
    for h in &r.food_hist { x.push(h.len() as i64); for f in h { x.extend([f.larder_kj, f.plant_mouthfuls, f.plants_ripe, f.meat_kj]); } }
    x
}
fn rec_from(x: &[i64]) -> (Rec, u32, u64) {
    let mut it = x.iter().copied();
    let g = |it: &mut std::iter::Copied<std::slice::Iter<i64>>| it.next().expect("checkpoint records end early");
    let (days_done, out_len, n) = (g(&mut it) as u32, g(&mut it) as u64, g(&mut it) as usize);
    let mut r = Rec { ring: Vec::with_capacity(n), cur: Vec::with_capacity(n), eaten0: vec![], burnt0: vec![], food_hist: vec![], dead_seen: vec![] };
    for _ in 0..n {
        r.eaten0.push(g(&mut it)); r.burnt0.push(g(&mut it)); r.dead_seen.push(g(&mut it) != 0);
        r.cur.push(day_from(&mut it));
        let k = g(&mut it) as usize; r.ring.push((0..k).map(|_| day_from(&mut it)).collect());
    }
    let v = g(&mut it) as usize;
    for _ in 0..v { let k = g(&mut it) as usize;
        r.food_hist.push((0..k).map(|_| Food { larder_kj: g(&mut it), plant_mouthfuls: g(&mut it), plants_ripe: g(&mut it), meat_kj: g(&mut it) }).collect()); }
    assert!(it.next().is_none(), "checkpoint records run on past their end");
    (r, days_done, out_len)
}
/// The latest checkpoint in `dir`, if any: (day, path).
fn latest_ck(dir: &std::path::Path) -> Option<(u32, std::path::PathBuf)> {
    std::fs::read_dir(dir).ok()?.filter_map(|e| e.ok()).filter_map(|e| {
        let n = e.file_name().into_string().ok()?;
        let d = n.strip_prefix("ck-")?.strip_suffix(".bin")?.parse::<u32>().ok()?;
        Some((d, e.path()))
    }).max_by_key(|x| x.0)
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let (mode, seed) = (a[1].clone(), a[2].parse::<u64>().expect("seed"));
    let days: u32 = a.get(3).filter(|d| !d.starts_with("--")).map_or(730, |d| d.parse().expect("days"));
    let ck_dir = a.iter().position(|x| x == "--ck").map(|k| std::path::PathBuf::from(a.get(k + 1).expect("--ck needs a folder")));
    let (mut s, mut rec, start, mut out): (Sim, Rec, u32, Box<dyn Write>) = match &ck_dir {
        Some(dir) if latest_ck(dir).is_some() => {
            let (d, path) = latest_ck(dir).unwrap();
            let l = fv_mind_lab::wild::save::load_owned(std::fs::read(&path).expect("read checkpoint")).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
            let (rec, done, out_len) = rec_from(&l.extra);
            assert_eq!(done, d, "checkpoint {} holds day {done}", path.display());
            let f = std::fs::OpenOptions::new().write(true).open(dir.join("out.txt")).expect("open out.txt");
            f.set_len(out_len).expect("cut out.txt back to the checkpoint");
            drop(f);
            eprintln!("wild_hunger: carrying on from day {d} ({})", path.display());
            let f = std::fs::OpenOptions::new().append(true).open(dir.join("out.txt")).expect("open out.txt");
            (l.sim, rec, d, Box::new(std::io::BufWriter::new(f)))
        }
        _ => {
            let s = Sim::build(&Spec::new(&expand_mode(&mode), seed, 1));
            let n0 = s.folk.len();
            let rec = Rec { ring: vec![VecDeque::new(); n0], cur: vec![Day::default(); n0],
                eaten0: s.w.bodies.iter().map(|b| b.eaten).collect(), burnt0: s.w.bodies.iter().map(|b| b.burnt_j).collect(),
                food_hist: vec![VecDeque::new(); s.w.huts.len()], dead_seen: s.w.bodies.iter().map(|b| b.died.is_some()).collect() };
            let mut out: Box<dyn Write> = match &ck_dir {
                Some(dir) => { std::fs::create_dir_all(dir).expect("make --ck folder");
                    Box::new(std::io::BufWriter::new(std::fs::File::create(dir.join("out.txt")).expect("make out.txt"))) }
                None => Box::new(std::io::BufWriter::new(std::io::stdout())),
            };
            writeln!(out, "# wild_hunger {mode} seed {seed} days {days}").unwrap();
            (s, rec, 0, out)
        }
    };
    let Rec { ring, cur, eaten0, burnt0, food_hist, dead_seen } = &mut rec;
    let ticks_day = DAY_S / TICK;
    for done in start..days {
        for _ in 0..ticks_day {
            let order: Vec<usize> = (0..s.folk.len()).collect();
            s.step(1, &order);
            let n = s.w.bodies.len();
            if ring.len() < n { ring.resize(n, VecDeque::new()); cur.resize(n, Day::default()); eaten0.resize(n, 0); burnt0.resize(n, 0); dead_seen.resize(n, false);
                for i in 0..n { if eaten0[i] == 0 && burnt0[i] == 0 { eaten0[i] = s.w.bodies[i].eaten; burnt0[i] = s.w.bodies[i].burnt_j; } } }
            for i in 0..n {
                let b = &s.w.bodies[i];
                if !b.alive && b.died.is_none() { continue; }
                let c = &mut cur[i];
                if b.asleep { c.sleep += 1 } else { match b.act { Act::Eat(_) => c.eat += 1, Act::Walk { .. } | Act::WalkTo(_) => c.walk += 1, Act::Stay => c.stay += 1, _ => c.other += 1 } }
                if let Some(&(hut, _)) = s.w.huts.get(b.village as usize) {
                    let m = dist(b.x as i64 - s.w.places[hut].x as i64, b.y as i64 - s.w.places[hut].y as i64);
                    c.far_m = c.far_m.max(m); c.home_m = m;
                }
            }
        }
        let n = s.w.bodies.len();
        let day = s.w.day() as u32;
        for v in 0..food_hist.len() { let f = village_food(&s, v); let h = &mut food_hist[v]; h.push_back(f); if h.len() > KEEP + 1 { h.pop_front(); }
            if day % 5 == 0 {
                let folk: Vec<i64> = s.w.bodies.iter().filter(|b| b.alive && !b.wanderer && b.village as usize == v).map(|b| b.fat / 1000).collect();
                let mean = if folk.is_empty() { 0 } else { folk.iter().sum::<i64>() / folk.len() as i64 };
                writeln!(out, "food day {day} doy {} v {v} alive {} mean_fat_kJ {mean} larder_kJ {} dried_kJ {} ripe_plants {} mouthfuls {} meat_kJ {} | world meat_put {} nuts_put {} larder_eaten {}",
                    s.w.doy(), folk.len(), f.larder_kj, s.w.ext3.dried.get(v).copied().unwrap_or(0), f.plants_ripe, f.plant_mouthfuls, f.meat_kj,
                    s.w.ext2.meat_put, s.w.ext3.nuts_put, s.w.ext.larder_eaten).unwrap();
            } }
        for i in 0..n {
            let b = &s.w.bodies[i];
            if !b.alive && (b.died.is_none() || dead_seen[i]) { continue; }
            let mut c = std::mem::take(&mut cur[i]);
            c.day = day; c.doy = s.w.doy(); c.fat_kj = b.fat / 1000; c.fed_kj = b.fed / 1000;
            c.ate_kj = (b.eaten - eaten0[i]) / 1000; c.burnt_kj = (b.burnt_j - burnt0[i]) / 1000; eaten0[i] = b.eaten; burnt0[i] = b.burnt_j;
            c.sick = s.w.d24.ill.sick.get(i).copied().unwrap_or(0); c.wounds = b.wounds; c.pain = b.pain;
            c.job = s.folk.get(i).map_or(0, |v| v.mental.ext.job);
            let r = &mut ring[i]; r.push_back(c); if r.len() > KEEP { r.pop_front(); }
            if let Some((dd, cause)) = b.died { if !dead_seen[i] {
                dead_seen[i] = true;
                if cause == Cause::Hunger { report(&mut out, &s, i, dd, &ring[i], food_hist); }
            } }
        }
        if let Some(dir) = &ck_dir { if (done + 1) % 30 == 0 && done + 1 < days {
            out.flush().unwrap();
            let out_len = std::fs::metadata(dir.join("out.txt")).unwrap().len();
            let r = Rec { ring: ring.clone(), cur: cur.clone(), eaten0: eaten0.clone(), burnt0: burnt0.clone(), food_hist: food_hist.clone(), dead_seen: dead_seen.clone() };
            fv_mind_lab::wild::save::save_file(&mut s, &rec_to(&r, done + 1, out_len), &dir.join(format!("ck-{:06}.bin", done + 1))).expect("save checkpoint");
            let mut old: Vec<u32> = std::fs::read_dir(dir).unwrap().filter_map(|e| e.ok()?.file_name().into_string().ok()?.strip_prefix("ck-")?.strip_suffix(".bin")?.parse().ok()).collect();
            old.sort(); for d in old.iter().rev().skip(2) { let _ = std::fs::remove_file(dir.join(format!("ck-{d:06}.bin"))); }
        } }
    }
    if ck_dir.is_some() { writeln!(out, "#done").unwrap(); }
    out.flush().unwrap();
}

fn report(out: &mut Box<dyn Write>, s: &Sim, i: usize, dd: u32, r: &VecDeque<Day>, food: &[VecDeque<Food>]) {
    let w = &s.w;
    let b = &w.bodies[i];
    let v = b.village as usize;
    let age_y = w.age(i) as f64 / 365.0;
    let sex = if w.ext3.female.get(i).copied().unwrap_or(false) { "F" } else { "M" };
    let mother = w.ext3.mother.get(i).copied().unwrap_or(u32::MAX);
    let mother_alive = w.ext3.uid.iter().position(|&u| u == mother).map(|m| w.bodies[m].alive);
    let doy = w.doy();
    writeln!(out, "\n## hunger death: day {dd} (doy {doy}, {}), uid {}, slot {i}, {sex}, age {age_y:.1}, village {v}{}, mother alive {:?}, job {}",
        if winter_season(doy) { "winter" } else { "not winter" }, w.ext3.uid.get(i).copied().unwrap_or(0), if b.wanderer { " (wanderer)" } else { "" }, mother_alive,
        s.folk.get(i).map_or(0, |x| x.mental.ext.job)).unwrap();
    writeln!(out, "  day doy fat_kJ fed_kJ ate_kJ burnt_kJ sick wounds pain home_m far_m | ticks eat walk stay sleep other | job").unwrap();
    for d in r { writeln!(out, "  {:4} {:3} {:6} {:6} {:6} {:8} {:4} {:6} {:4} {:6} {:5} | {:4} {:4} {:4} {:4} {:4} | {}",
        d.day, d.doy, d.fat_kj, d.fed_kj, d.ate_kj, d.burnt_kj, d.sick, d.wounds, d.pain, d.home_m, d.far_m, d.eat, d.walk, d.stay, d.sleep, d.other, d.job).unwrap(); }
    let deficit = r.iter().filter(|d| d.ate_kj < d.burnt_kj).count();
    let zero = r.iter().filter(|d| d.ate_kj == 0).count();
    let ate: i64 = r.iter().map(|d| d.ate_kj).sum();
    let burnt: i64 = r.iter().map(|d| d.burnt_kj).sum();
    let ill_days = r.iter().filter(|d| d.sick != 0).count();
    let first_sick = r.iter().position(|d| d.sick != 0);
    writeln!(out, "  last {} days: deficit days {deficit}, days eating nothing {zero}, ate {ate} kJ, burnt {burnt} kJ, days ill {ill_days} (first at row {:?}), wounded on last day {}",
        r.len(), first_sick, r.back().map_or(0, |d| d.wounds)).unwrap();
    if let Some(h) = food.get(v) {
        let (now, then) = (h.back().copied().unwrap_or_default(), h.front().copied().unwrap_or_default());
        writeln!(out, "  village {v} food within {} km of hut: now larder {} kJ, ripe plants {} ({} mouthfuls), meat {} kJ; {} days before: larder {} kJ, ripe plants {} ({} mouthfuls), meat {} kJ",
            NEAR.0 / 1_000, now.larder_kj, now.plants_ripe, now.plant_mouthfuls, now.meat_kj, h.len() - 1, then.larder_kj, then.plants_ripe, then.plant_mouthfuls, then.meat_kj).unwrap();
    }
    let mut mates: Vec<(i64, usize)> = (0..w.bodies.len()).filter(|&j| j != i && w.bodies[j].alive && w.bodies[j].village as usize == v).map(|j| (w.bodies[j].fat / 1000, j)).collect();
    mates.sort();
    let adults: Vec<i64> = mates.iter().filter(|&&(_, j)| w.age(j) >= 15 * 365).map(|&(f, _)| f).collect();
    let q = |xs: &[i64], p: usize| if xs.is_empty() { 0 } else { xs[(xs.len() - 1) * p / 100] };
    writeln!(out, "  village-mates alive {}: fat kJ min {} p25 {} median {} p75 {} max {}; adults {} (median {}); mates under 5,000 kJ {}",
        mates.len(), q(&mates.iter().map(|m| m.0).collect::<Vec<_>>(), 0), q(&mates.iter().map(|m| m.0).collect::<Vec<_>>(), 25), q(&mates.iter().map(|m| m.0).collect::<Vec<_>>(), 50),
        q(&mates.iter().map(|m| m.0).collect::<Vec<_>>(), 75), q(&mates.iter().map(|m| m.0).collect::<Vec<_>>(), 100), adults.len(), q(&adults, 50), mates.iter().filter(|m| m.0 < 5_000).count()).unwrap();
    let hungry_near = w.ext3.deaths.iter().filter(|d| d.cause as usize == Cause::Hunger.ix() && (d.day as i64 - dd as i64).abs() <= 30).count();
    writeln!(out, "  hunger deaths in the whole world within 30 days: {hungry_near}").unwrap();
}

//! `long_run` for the stand-in world (`long_run --world wild`): a run in its own directory, a
//! checkpoint every in-game month (`ck-DDDDDD.bin`), resumed from the latest one that loads, and a
//! small `status.json`; unless `nostudy`, `walks.csv` too (the distance walked a person-day, a
//! line a checkpoint, all people and then adults, children and wanderers apart; its stand-stills
//! under way kept in the checkpoints after the caller's numbers, `walks::Walks::carry`) and
//! `long-walks.csv` (each person-day of 30 km or more: who, age, job, village). The same rules as
//! `long::harness` (kill-safe writes, refused checkpoints named, a directory holding another run
//! refused).

use super::save::load_owned;
use super::sim::{Sim, Spec};
use super::world::Cause;
use crate::long::harness::{checkpoints, write_atomic, MONTH};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug)]
pub struct Opts { pub dir: PathBuf, pub spec: Option<Spec>, pub threads: usize, pub every: u32, pub keep: usize, pub stop_at: Option<u32>,
    /// Write each closed person-day to `days.csv` (`walks::DayRow`; a measure, off by default).
    pub days_log: bool }
impl Opts { pub fn new(dir: impl Into<PathBuf>) -> Opts { Opts { dir: dir.into(), spec: None, threads: 1, every: MONTH, keep: 3, stop_at: None, days_log: false } } }

/// The live numbers the status file shows (cumulative).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Live { pub people: u32, pub alive: u32,
    /// Deaths by `Cause::ix` (`Cause::name`); births (note 06).
    pub deaths: [u32; Cause::N], pub births: u32,
    /// Births refused for want of a free person slot (`Ext3::blocked`): the run sat on its cap.
    pub births_blocked: u32, pub meals: u64, pub drinks: u64, pub warm_hours: u64, pub thinks: u64, pub trips: u64, pub strangers: u64, pub flights: u64 }
pub fn live(s: &Sim) -> Live {
    let m = &s.meas;
    let mut deaths = [0u32; Cause::N];
    // (Note 06, `births`: slots are reused, so deaths are read from the log.)
    if s.setup.sw.births { for d in &s.w.ext3.deaths { deaths[d.cause as usize] += 1; } }
    else { for b in &s.w.bodies { if let Some((_, c)) = b.died { deaths[c.ix()] += 1; } } }
    let g = &s.gen.retired;
    Live { people: s.folk.len() as u32, alive: s.w.bodies.iter().filter(|b| b.alive).count() as u32, deaths, births: s.w.ext3.births.len() as u32, births_blocked: s.w.ext3.blocked, meals: m.meals.iter().map(|&x| x as u64).sum::<u64>() + g[0], drinks: m.drinks.iter().map(|&x| x as u64).sum::<u64>() + g[1],
        warm_hours: (m.warm.iter().map(|&x| x as u64).sum::<u64>() + g[2]) / 15, thinks: s.folk.iter().map(|v| v.mental.stats.thinks).sum(), trips: m.trips.iter().map(|&x| x as u64).sum::<u64>() + g[3], strangers: m.met.len() as u64 + g[5],
        flights: s.folk.iter().map(|v| v.mental.stats.reflexes).sum::<u64>() + m.flee_mind.iter().map(|&x| x as u64).sum::<u64>() }
}

/// A loud line for a run's summary when births were refused for want of a free person slot: its
/// numbers sat on the slot cap (`cap<N>`), not on the valley's own limits. `None` when none were.
pub fn births_blocked_line(s: &Sim) -> Option<String> {
    let n = s.w.ext3.blocked;
    (n > 0).then(|| format!("!!! BIRTHS BLOCKED: {n} births refused for want of a free person slot (all {} slots full at times): this run sat on its slot cap !!!", s.folk.len()))
}

fn ck_name(day: u32) -> String { format!("ck-{day:06}.bin") }
fn spec_text(s: &Spec) -> String { format!("world wild\nmode {}\nseed {}\ndays {}\n", s.mode, s.seed, s.days) }
fn parse_spec(t: &str) -> Option<Spec> {
    let get = |k: &str| t.lines().find_map(|l| l.strip_prefix(k).and_then(|r| r.strip_prefix(' ')).map(|r| r.trim().to_string()));
    if get("world")? != "wild" { return None; }
    Some(Spec { mode: get("mode")?, seed: get("seed")?.parse().ok()?, days: get("days")?.parse().ok()? })
}
/// Is this directory a stand-in world run?
pub fn is_wild(dir: &Path) -> bool { fs::read_to_string(dir.join("spec.txt")).is_ok_and(|t| t.lines().any(|l| l.trim() == "world wild")) }

#[derive(Clone, Debug)]
pub struct Outcome { pub spec: Spec, pub resumed_from: Option<u32>, pub refused: Vec<(u32, String)>, pub day: u32, pub hash: u64, pub done: bool, pub live: Live }

pub fn run(o: &Opts) -> Result<Outcome, String> {
    fs::create_dir_all(&o.dir).map_err(|e| format!("can't make {}: {e}", o.dir.display()))?;
    let spec_path = o.dir.join("spec.txt");
    let on_disk = fs::read_to_string(&spec_path).ok().map(|t| parse_spec(&t).ok_or_else(|| format!("{} doesn't read as a stand-in world run", spec_path.display()))).transpose()?;
    let spec = match (&on_disk, &o.spec) {
        (Some(a), Some(b)) if a != b => return Err(format!("{} holds another run ({a:?}, asked {b:?})", o.dir.display())),
        (Some(a), _) => a.clone(),
        (None, Some(b)) => { write_atomic(&spec_path, spec_text(b).as_bytes()).map_err(|e| e.to_string())?; b.clone() }
        (None, None) => return Err(format!("no run in {} and no spec given", o.dir.display())),
    };
    let mut refused = vec![];
    let mut start: Option<(u32, Sim, Vec<i64>)> = None;
    for (day, path) in checkpoints(&o.dir) {
        match fs::read(&path).map_err(|e| e.to_string()).and_then(|b| load_owned(b).map_err(|e| e.0)) {
            Ok(l) if l.sim.spec == spec && l.sim.day() == day => { start = Some((day, l.sim, l.extra)); break; }
            Ok(_) => refused.push((day, "another run's checkpoint, or the wrong day".to_string())),
            Err(e) => refused.push((day, e)),
        }
    }
    let resumed_from = start.as_ref().map(|s| s.0);
    let (mut day, mut s, extra) = start.unwrap_or_else(|| (0, Sim::build(&spec), vec![]));
    // (`walks`: the stand-stills under way at the checkpoint go on, after the caller's three numbers.)
    if let Some(w) = s.walks.as_mut() { w.resume(extra.get(3..).unwrap_or(&[])); }
    if let Some(w) = s.walks.as_mut() { w.log_days = o.days_log; }
    let mut month0 = if extra.len() >= 3 { (extra[0] as u64, extra[1] as u64, extra[2] as u32) } else { let l = live(&s); (l.meals, l.drinks, day) };
    let end = o.stop_at.map_or(spec.days, |x| x.min(spec.days));
    let t0 = std::time::Instant::now();
    let day0 = day;
    let mut last_ck = resumed_from.map(|d| (d, s.state_hash()));
    let status = |s: &Sim, day: u32, last_ck: Option<(u32, u64)>, month0: (u64, u64, u32)| {
        let l = live(s);
        let secs = t0.elapsed().as_secs_f64();
        let rate = if secs > 0.0 { (day - day0) as f64 / secs * 3600.0 } else { 0.0 };
        let eta = if rate > 0.0 { (spec.days - day) as f64 / rate } else { -1.0 };
        let pd = ((day - month0.2).max(1) * l.alive.max(1)) as f64;
        let ck = last_ck.map_or("null".to_string(), |(d, h)| format!("{{\"day\": {d}, \"hash\": \"{h:#018x}\"}}"));
        let rf: Vec<String> = refused.iter().map(|(d, e)| format!("{{\"day\": {d}, \"why\": \"{}\"}}", e.replace('"', "'"))).collect();
        // (The distance walked since the last checkpoint, when counted: `walks`.)
        let walked = s.walks.as_ref().map_or(String::new(), |w| format!(", \"walked\": {}", w.summary().json()));
        // (Decision 24: the causes after old age, shown only once one has happened.)
        let more: Vec<String> = Cause::ALL[6..].iter().filter(|c| l.deaths[c.ix()] > 0).map(|c| format!("\"{}\": {}", c.name(), l.deaths[c.ix()])).collect();
        let more = if more.is_empty() { String::new() } else { format!("  \"more_deaths\": {{{}}},\n", more.join(", ")) };
        let gen = if s.setup.sw.births { format!("  \"births\": {}, \"old_age\": {}, \"births_blocked\": {}, \"slots\": {},\n", l.births, l.deaths[5], s.w.ext3.blocked, s.folk.len()) } else { String::new() };
        // (Births refused: a loud key of its own, which every reader of the file sees.)
        let gen = match births_blocked_line(s) { Some(t) => format!("{gen}  \"BIRTHS_BLOCKED\": \"{t}\",\n"), None => gen };
        let txt = format!("{{\n  \"world\": \"wild\", \"mode\": \"{}\", \"seed\": {}, \"days\": {},\n  \"day\": {day}, \"date\": \"year {}, month {} ({} days done)\", \"done\": {},\n  \"hash\": \"{:#018x}\",\n  \"last_checkpoint\": {ck},\n  \"resumed_from\": {},\n  \"refused\": [{}],\n  \"game_days_per_hour\": {:.1}, \"hours_left\": {:.1},\n  \"people\": {}, \"alive\": {}, \"deaths\": {{\"cold\": {}, \"hunger\": {}, \"thirst\": {}, \"fire\": {}, \"predator\": {}}},\n{more}{gen}  \"meals\": {}, \"drinks\": {}, \"warm_hours\": {}, \"thinks\": {}, \"trips\": {}, \"strangers_met\": {}, \"flights\": {},\n  \"since_last_checkpoint\": {{\"meals_per_person_day\": {:.2}, \"drinks_per_person_day\": {:.2}{walked}}}\n}}\n",
            spec.mode, spec.seed, spec.days, day / 360 + 1, day % 360 / MONTH + 1, day, day >= spec.days, s.state_hash(), resumed_from.map_or("null".to_string(), |d| d.to_string()), rf.join(", "), rate, eta,
            l.people, l.alive, l.deaths[0], l.deaths[1], l.deaths[2], l.deaths[3], l.deaths[4], l.meals, l.drinks, l.warm_hours, l.thinks, l.trips, l.strangers, l.flights,
            (l.meals - month0.0) as f64 / pd, (l.drinks - month0.1) as f64 / pd);
        let _ = write_atomic(&o.dir.join("status.json"), txt.as_bytes());
    };
    status(&s, day, last_ck, month0);
    while day < end {
        s.run_days(1, o.threads);
        day += 1;
        if day % o.every == 0 || day == spec.days {
            let l = live(&s);
            let mut extra = vec![l.meals as i64, l.drinks as i64, day as i64];
            // (`walks`: and the stand-stills under way, a measure's, never hashed; none with `nostudy`.)
            if let Some(w) = s.walks.as_ref() { extra.extend(w.carry()); }
            let blen = super::save::save_file(&mut s, &extra, &o.dir.join(ck_name(day))).map_err(|e| format!("checkpoint at day {day}: {e}"))?;
            for (_, old) in checkpoints(&o.dir).into_iter().skip(o.keep.max(1)) { let _ = fs::remove_file(old); }
            last_ck = Some((day, s.state_hash()));
            status(&s, day, last_ck, month0);
            // A line a checkpoint in `months.csv` (measures of the run's cost, never read back).
            let mem = |k: &str| fs::read_to_string("/proc/self/status").ok().and_then(|t| t.lines().find(|l| l.starts_with(k)).and_then(|l| l.split_whitespace().nth(1)).and_then(|x| x.parse::<u64>().ok())).unwrap_or(0);
            let path = o.dir.join("months.csv");
            let head = if path.exists() { "" } else { "day,alive,wall_s,process_cpu_s,threads,rss_kb,peak_rss_kb,checkpoint_bytes,started_at_day\n" };
            let line = format!("{head}{day},{},{:.1},{:.1},{},{},{},{},{}\n", l.alive, t0.elapsed().as_secs_f64(), super::sim::process_cpu_ns() as f64 / 1e9, o.threads, mem("VmRSS:"), mem("VmHWM:"), blen, day0);
            if let Ok(mut f) = fs::OpenOptions::new().create(true).append(true).open(&path) { use std::io::Write; let _ = f.write_all(line.as_bytes()); }
            // (`walks.csv`: the distance walked a person-day, and walks to water, since the last
            // checkpoint, when counted; a measure, never read back.)
            // Columns are only ever added: a file begun by an older build keeps its header, and
            // its lines keep its columns. (`long-walks.csv`: each person-day of `LONG_M` or more.)
            if let Some(w) = s.walks.as_mut() {
                use std::io::Write;
                let path = o.dir.join("long-walks.csv");
                let head = if path.exists() { String::new() } else { format!("{}\n", super::walks::LongDay::CSV_HEAD) };
                let lines: String = w.long_days().iter().map(|x| format!("{}\n", x.csv())).collect();
                if let Ok(mut f) = fs::OpenOptions::new().create(true).append(true).open(&path) { let _ = f.write_all(format!("{head}{lines}").as_bytes()); }
                // (`days.csv`: each closed person-day, when asked for.)
                if w.log_days {
                    let path = o.dir.join("days.csv");
                    let head = if path.exists() { String::new() } else { format!("{}\n", super::walks::DayRow::CSV_HEAD) };
                    let lines: String = w.day_rows().iter().map(|x| format!("{}\n", x.csv())).collect();
                    if let Ok(mut f) = fs::OpenOptions::new().create(true).append(true).open(&path) { let _ = f.write_all(format!("{head}{lines}").as_bytes()); }
                }
                let path = o.dir.join("walks.csv");
                let cols = fs::read_to_string(&path).ok().and_then(|t| t.lines().next().map(|h| h.split(',').count()));
                let head = if cols.is_some() { String::new() } else { format!("day,from_day,{}\n", super::walks::WalkSum::CSV_HEAD) };
                let row = format!("{day},{},{}", month0.2, w.take().csv());
                let row = match cols { Some(n) => row.split(',').take(n).collect::<Vec<_>>().join(","), None => row };
                if let Ok(mut f) = fs::OpenOptions::new().create(true).append(true).open(&path) { let _ = f.write_all(format!("{head}{row}\n").as_bytes()); }
            }
            month0 = (l.meals, l.drinks, day);
        } else { status(&s, day, last_ck, month0); }
    }
    let l = live(&s);
    Ok(Outcome { spec: spec.clone(), resumed_from, refused, day, hash: s.state_hash(), done: day >= spec.days, live: l })
}

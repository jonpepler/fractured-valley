//! A harness for village runs that take days of wall-clock time (brief 18, D4).
//!
//! - A run lives in its own directory: `spec.txt` (the run spec), checkpoints `ck-DDDDDD.bin`
//!   (the game day they were taken at, one every in-game month), and `status.json`.
//! - Started again on the same directory, it resumes from the latest checkpoint that loads (a
//!   refused one is skipped and named in the status), or starts afresh if there is none.
//! - Every file is written to a temporary name, flushed to disk and renamed over the old one, so
//!   a run killed at any moment leaves either the old file or the new one, never half of one.
//! - The status file is small and plain, for pushing to the store now and then.

use super::checkpoint::{advance, load, save, RunSpec};
use crate::people::scenarios::DAY;
use crate::people::sim::Valley;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

/// An in-game month, in days.
pub const MONTH: u32 = 30;

#[derive(Clone, Debug)]
pub struct Opts {
    pub dir: PathBuf,
    /// The spec for a new run (a run already in `dir` keeps its own; they must agree if both given).
    pub spec: Option<RunSpec>,
    pub threads: usize,
    /// Days between checkpoints, and how many checkpoints to keep.
    pub every: u32,
    pub keep: usize,
    /// Stop (as if killed, but cleanly) once this game day is reached.
    pub stop_at: Option<u32>,
    /// Write the status every this many game days (and at every checkpoint).
    pub status_every: u32,
}
impl Opts {
    pub fn new(dir: impl Into<PathBuf>) -> Opts { Opts { dir: dir.into(), spec: None, threads: 1, every: MONTH, keep: 3, stop_at: None, status_every: 1 } }
}

/// The live measures the status file shows (cumulative over the run so far).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Live { pub people: u32, pub up: u32, pub meals: u64, pub drinks: u64, pub grown: u32, pub habits: u32 }
pub fn live(v: &Valley) -> Live {
    let w = &v.w;
    let people = w.people.len() as u32;
    let up = w.people.iter().filter(|p| !p.away && p.gored < crate::people::world::DOWN_AFTER).count() as u32;
    let meals = w.village.as_ref().map_or(0, |x| x.meals.iter().map(|&m| m as u64).sum());
    let drinks = w.people.iter().map(|p| p.drinks as u64).sum();
    let (mut grown, mut habits) = (0, 0);
    for p in &v.folk {
        if let Some(b) = p.s5.as_ref().and_then(|s| s.big.as_ref()) { habits += b.habits.len() as u32; grown += b.origin.iter().filter(|o| o.grown).count() as u32; }
    }
    Live { people, up, meals, drinks, grown, habits }
}

/// Write `bytes` to `path` so that a kill at any moment leaves the old file or the new one.
pub fn write_atomic(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let tmp = path.with_extension(format!("{}.tmp", path.extension().and_then(|e| e.to_str()).unwrap_or("")));
    {
        let mut f = fs::File::create(&tmp)?;
        f.write_all(bytes)?;
        f.sync_all()?;
    }
    fs::rename(&tmp, path)?;
    if let Some(d) = path.parent() { if let Ok(d) = fs::File::open(d) { let _ = d.sync_all(); } }
    Ok(())
}

fn ck_name(day: u32) -> String { format!("ck-{day:06}.bin") }
/// The checkpoints in a run directory, newest first.
pub fn checkpoints(dir: &Path) -> Vec<(u32, PathBuf)> {
    let mut v: Vec<(u32, PathBuf)> = fs::read_dir(dir).into_iter().flatten().flatten().filter_map(|e| {
        let n = e.file_name().into_string().ok()?;
        let d = n.strip_prefix("ck-")?.strip_suffix(".bin")?.parse().ok()?;
        Some((d, e.path()))
    }).collect();
    v.sort_by(|a, b| b.0.cmp(&a.0));
    v
}

fn spec_text(s: &RunSpec) -> String { format!("mode {}\nseed {}\npeople {}\ndays {}\n", s.mode, s.seed, s.people, s.days) }
fn parse_spec(t: &str) -> Option<RunSpec> {
    let get = |k: &str| t.lines().find_map(|l| l.strip_prefix(k).and_then(|r| r.strip_prefix(' ')).map(|r| r.trim().to_string()));
    Some(RunSpec { mode: get("mode")?, seed: get("seed")?.parse().ok()?, people: get("people")?.parse().ok()?, days: get("days")?.parse().ok()? })
}

/// What a call to `run` did.
#[derive(Clone, Debug)]
pub struct Outcome { pub spec: RunSpec, pub resumed_from: Option<u32>, pub refused: Vec<(u32, String)>, pub day: u32, pub hash: u64, pub done: bool, pub live: Live }

/// Run (or resume) the run in `o.dir` until its last day, or `o.stop_at`.
pub fn run(o: &Opts) -> Result<Outcome, String> {
    fs::create_dir_all(&o.dir).map_err(|e| format!("can't make {}: {e}", o.dir.display()))?;
    let spec_path = o.dir.join("spec.txt");
    let on_disk = fs::read_to_string(&spec_path).ok().map(|t| parse_spec(&t).ok_or_else(|| format!("{} doesn't read", spec_path.display()))).transpose()?;
    let spec = match (&on_disk, &o.spec) {
        (Some(a), Some(b)) if a != b => return Err(format!("{} holds another run ({a:?}, asked {b:?})", o.dir.display())),
        (Some(a), _) => a.clone(),
        (None, Some(b)) => { write_atomic(&spec_path, spec_text(b).as_bytes()).map_err(|e| e.to_string())?; b.clone() }
        (None, None) => return Err(format!("no run in {} and no spec given", o.dir.display())),
    };
    let setup = spec.setup();
    // Resume from the latest checkpoint that loads.
    let mut refused = vec![];
    let mut start: Option<(u32, Valley, Vec<i64>)> = None;
    for (day, path) in checkpoints(&o.dir) {
        match fs::read(&path).map_err(|e| e.to_string()).and_then(|b| load(&b).map_err(|e| e.0)) {
            Ok(l) if l.spec == spec && l.valley.w.tick == day * DAY => { start = Some((day, l.valley, l.extra)); break; }
            Ok(_) => refused.push((day, "another run's checkpoint, or the wrong day".to_string())),
            Err(e) => refused.push((day, e)),
        }
    }
    let resumed_from = start.as_ref().map(|s| s.0);
    let (mut day, mut v, extra) = start.unwrap_or_else(|| (0, spec.build(), vec![]));
    // The last checkpoint's day, hash and live measures (kept in the checkpoint's extra numbers).
    let mut month0 = if extra.len() >= 3 { (extra[0] as u64, extra[1] as u64, extra[2] as u32) } else { let l = live(&v); (l.meals, l.drinks, day) };
    let end = o.stop_at.map_or(spec.days, |s| s.min(spec.days));
    let t0 = std::time::Instant::now();
    let day0 = day;
    let mut last_ck = resumed_from.map(|d| (d, v.state_hash()));
    let status = |v: &Valley, day: u32, last_ck: Option<(u32, u64)>, month0: (u64, u64, u32)| {
        let l = live(v);
        let secs = t0.elapsed().as_secs_f64();
        let rate = if secs > 0.0 { (day - day0) as f64 / secs * 3600.0 } else { 0.0 };
        let left = spec.days - day;
        let eta_h = if rate > 0.0 { left as f64 / rate } else { -1.0 };
        let pd = ((day - month0.2).max(1) * l.people.max(1)) as f64;
        let ck = last_ck.map_or("null".to_string(), |(d, h)| format!("{{\"day\": {d}, \"hash\": \"{h:#018x}\"}}"));
        let refused_s: Vec<String> = refused.iter().map(|(d, e)| format!("{{\"day\": {d}, \"why\": \"{}\"}}", e.replace('"', "'"))).collect();
        let txt = format!(
            "{{\n  \"mode\": \"{}\", \"seed\": {}, \"people\": {}, \"days\": {},\n  \"day\": {day}, \"date\": \"year {}, month {} ({} days done)\", \"done\": {},\n  \"hash\": \"{:#018x}\",\n  \"last_checkpoint\": {ck},\n  \"resumed_from\": {},\n  \"refused\": [{}],\n  \"game_days_per_hour\": {:.1}, \"hours_left\": {:.1},\n  \"people_up\": {}, \"meals\": {}, \"drinks\": {}, \"grown_habits\": {}, \"habits\": {},\n  \"since_last_checkpoint\": {{\"meals_per_person_day\": {:.2}, \"drinks_per_person_day\": {:.2}}}\n}}\n",
            spec.mode, spec.seed, spec.people, spec.days, day / 360 + 1, day % 360 / MONTH + 1, day, day >= spec.days,
            v.state_hash(), resumed_from.map_or("null".to_string(), |d| d.to_string()), refused_s.join(", "), rate, eta_h,
            l.up, l.meals, l.drinks, l.grown, l.habits, (l.meals - month0.0) as f64 / pd, (l.drinks - month0.1) as f64 / pd);
        let _ = write_atomic(&o.dir.join("status.json"), txt.as_bytes());
    };
    status(&v, day, last_ck, month0);
    while day < end {
        let next = (day + o.status_every.max(1)).min(end).min((day / o.every + 1) * o.every);
        advance(&mut v, &setup, (next - day) * DAY, o.threads);
        day = next;
        if day % o.every == 0 || day == spec.days {
            let l = live(&v);
            let b = save(&spec, &mut v, &[l.meals as i64, l.drinks as i64, day as i64]);
            write_atomic(&o.dir.join(ck_name(day)), &b).map_err(|e| format!("checkpoint at day {day}: {e}"))?;
            for (_, old) in checkpoints(&o.dir).into_iter().skip(o.keep.max(1)) { let _ = fs::remove_file(old); }
            last_ck = Some((day, v.state_hash()));
            status(&v, day, last_ck, month0);
            month0 = (l.meals, l.drinks, day);
        } else { status(&v, day, last_ck, month0); }
    }
    let l = live(&v);
    Ok(Outcome { spec: spec.clone(), resumed_from, refused, day, hash: v.state_hash(), done: day >= spec.days, live: l })
}

//! A long run with minds that survives being stopped: a gate scenario (founders at the gate
//! densities, open edge, `MindBrain`) run for some years, checkpointed every game month, resumed
//! from the newest good checkpoint when started again with the same arguments.
//!
//! ```bash
//! cargo run --release --example long -- <seed> <size tiles> <years> <out dir>
//! cargo run --release --example long -- 1 125 10 runs/s1     # stop it any time; run it again to go on
//! ```
//!
//! Writes `out/ckpt-<day>.bin` every 30 game days (keeping the newest 3), and `out/status.json`
//! (day, animals per species, minds, wall seconds of this process and of the whole run) after each.
//! A checkpoint is written to a temporary name and renamed, so a stop mid-write leaves the last
//! good one; one that fails to load (damaged, or from other arguments) is skipped for an older one.
//!
//! **Records for the gates** (`examples/gate_report.rs` reads them), append-only and restart-safe:
//! - `out/rec-YYYY.csv`, one per game year. A `D` row at the start of each day (the state at the
//!   day's first tick): `D,day,` living juveniles and adults per species (roe, hare, fox, tit),
//!   fox live g, prey live g (hares, roe young, voles; `measure::biomass_before`), animal-ticks so far,
//!   then `sim.stats` so far: births ×4, deaths ×16 (species-major, causes hunger, age, killed,
//!   other: agents not modelled), arrived ×4, left ×4, kills ×4, then fox and
//!   prey g by `measure::biomass` (with rabbits). Then one `F,id,species,adult,x,y` row per living animal
//!   (cm), all taken at one tick of the day chosen by the seed ([`fix_tick`]): a fix per animal
//!   per day for home ranges. An `E` row: what foxes ate the day before, mg dry by `sim::NDIAG` class.
//!   A `C` row, for the day before, per species: young and grown under half condition at the day's end, metres walked by all of them,
//!   and thinks in which the search rules chose instead of the mind.
//!   A `W` row for each grown fox, for the day before: `W,day,id,` female, metres walked, ticks startled (arousal 800 or more), turns back.
//!   (A turn back: a step of `TURN_CM` or more heading more than a right angle off the last such step, if that was within the hour.)
//!   A `G` row for each grown fox that rushed at prey or walked `LONG_CM` or more the day before: `G,day,id,` rushes, metres run in them, then
//!   for a long day what it went for, `what=metres` each, most first (what it was doing, and its mind's reason up to the first number).
//!   An `S` row, for the day before, for roe and then hares: animal-ticks startled (arousal 800 or more), flights begun partway through a tick
//!   (`Diag::starts`); then the ticks with such a flight after which either book was out (`S,day,` roe two, hare two, books).
//!   An `R` row each time a hare a fox rushed at feeds again: `R,day,age in days,` ticks since the rush's last tick.
//!   In the trial `newground`, an `H` row for the first grown hare and fox: `H,id,species,` what it hopes of unknown ground and the rate
//!   it expects (per mille of the hope it was born with), condition, gut filled (per mille), whether it is on a walk for food.
//! - `out/rec-meta.csv`: the valley's area and each species' suitable habitat (km², as
//!   `measure::Areas`).
//! - `out/cost.csv`: per checkpointed stretch, game days, wall seconds stepping, animal-ticks.
//! - `out/life.csv`: each birth and death (not leaving), `day,id,species,age_d,cause` (cause
//!   `born`, `hunger`, `age`, `killed`, `other`, or a hunter's name, `fv_kinds::Family::hunters`), written at each checkpoint (a measure: a run
//!   resumed from a checkpoint repeats the rows of the stretch it steps again).
//!
//! Records are flushed and synced before each checkpoint. On a resume from day D everything after
//! day D's `D` row is cut, so a stopped-and-resumed run writes the same bytes as an unbroken one.
//! `WILD_THREADS=N` asks the minds on N threads (1 unless set), with the same results: for one valley on a machine with cores to spare.
//! `WILD_STOP_DAY=<day>` stops (with a checkpoint) at that day, for testing resumes.
use fv_wildlife::body::Intent;
use fv_wildlife::brain::MindBrain;
use fv_wildlife::save::{load_run, save_run};
use fv_wildlife::sim::{Cause, Sim, NDIAG};
use fv_wildlife::species::*;
use fv_wildlife::units::*;
use std::fs;
use std::io::{BufRead, BufWriter, Write};
use std::path::{Path, PathBuf};
use std::time::Instant;

/// (Minds make and drop many small lists: with this a valley takes some 7 % less time.)
#[cfg(not(target_family = "wasm"))]
#[global_allocator]
static ALLOC: mimalloc::MiMalloc = mimalloc::MiMalloc;

/// Game days between checkpoints.
const MONTH_D: u32 = 30;
/// Checkpoints kept.
const KEEP: usize = 3;

/// (`WILD_NUDGE=n` starts the first animal n tiles further east: the same valley but for chance, to measure how far two runs part by chance alone.)
/// The gate valley with the game's animals, or the trials named in `WILD_TRIAL` (split by commas); `WILD_WINTER=lyneham` for the recorded winters.
fn founders(seed: u64, size: i32) -> (Sim, MindBrain) {
    let winter = if std::env::var("WILD_WINTER").is_ok_and(|v| v == "lyneham") { fv_wildlife::climate::Winter::Lyneham } else { fv_wildlife::climate::Winter::None };
    let b = match std::env::var("WILD_TRIAL") { Ok(t) if !t.is_empty() => t.split(',').fold(MindBrain::new(), |b, t| b.trial(t)), _ => MindBrain::new() };
    let (mut s, b) = fv_wildlife::drivers::gate_valley(seed, size, winter, b);
    // (`coverground` is the mind's half: `WILD_COVER=100,23` or `100,23,extra` is the world's: the width searched in cm, voles caught in %.)
    s.sw.cover = std::env::var("WILD_COVER").ok().filter(|v| !v.is_empty()).map(|v| fv_wildlife::cover::Cover::parse(&v).expect("WILD_COVER: a width in cm (tens, to 630), a catch in %, and perhaps `extra`"));
    assert_eq!(s.sw.cover.is_some(), b.covers_ground(), "WILD_COVER and the trial `coverground` go together");
    let n: i32 = std::env::var("WILD_NUDGE").ok().and_then(|v| v.parse().ok()).unwrap_or(0);
    if n != 0 {
        let w = s.valley.width_cm();
        let a = &mut s.animals[0];
        a.x = (a.x + n * TILE_CM).rem_euclid(w);
        println!("nudged: the first animal starts {n} tiles east");
    }
    (s, b)
}

fn write_atomic(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let tmp = path.with_extension("tmp");
    fs::write(&tmp, bytes)?;
    fs::File::open(&tmp)?.sync_all()?;
    fs::rename(&tmp, path)
}

/// Checkpoints in `dir`, newest first.
fn checkpoints(dir: &Path) -> Vec<(u32, PathBuf)> {
    let mut v: Vec<(u32, PathBuf)> = fs::read_dir(dir).into_iter().flatten().flatten().filter_map(|e| {
        let name = e.file_name().into_string().ok()?;
        let day = name.strip_prefix("ckpt-")?.strip_suffix(".bin")?.parse().ok()?;
        Some((day, e.path()))
    }).collect();
    v.sort_by(|a, b| b.0.cmp(&a.0));
    v
}

/// Wall seconds spent on the run before this process (kept in status.json).
fn wall_before(dir: &Path) -> f64 {
    let t = fs::read_to_string(dir.join("status.json")).unwrap_or_default();
    t.split("\"run_wall_s\":").nth(1).and_then(|r| r.split([',', '}']).next()).and_then(|x| x.trim().parse().ok()).unwrap_or(0.0)
}

fn status(dir: &Path, s: &Sim, b: &MindBrain, seed: u64, size: i32, years: f64, wall: f64, run_wall: f64, done: bool) -> std::io::Result<()> {
    let counts: Vec<String> = (0..fv_wildlife::species::N as u8).map(|sp| format!("\"{}\": {}", ALL[sp as usize].name, s.count(sp))).collect();
    let j = format!(
        "{{\"seed\": {seed}, \"size\": {size}, \"years\": {years}, \"day\": {}, \"tick\": {}, \"counts\": {{{}}}, \"minds\": {}, \"thinks\": {}, \"state_hash\": \"{:016x}\", \"wall_s\": {wall:.1}, \"run_wall_s\": {run_wall:.1}, \"done\": {done}}}\n",
        s.day(), s.tick, counts.join(", "), b.minds.len(), b.thinks, s.state_hash());
    write_atomic(&dir.join("status.json"), j.as_bytes())
}

fn main() -> std::io::Result<()> {
    let args: Vec<String> = std::env::args().collect();
    if args.len() != 5 { eprintln!("usage: long <seed> <size tiles> <years> <out dir>"); std::process::exit(2); }
    let seed: u64 = args[1].parse().expect("seed");
    let size: i32 = args[2].parse().expect("size");
    let years: f64 = args[3].parse().expect("years (a decimal: 0.25 is 91 days)");
    let dir = PathBuf::from(&args[4]);
    fs::create_dir_all(&dir)?;
    let t0 = Instant::now();
    let before = wall_before(&dir);

    // The newest checkpoint that loads and is of this run; else a fresh start.
    let mut resumed = None;
    for (day, p) in checkpoints(&dir) {
        match fs::read(&p).map_err(|e| e.to_string()).and_then(|b| load_run(&b)) {
            Ok((s, b)) if s.seed == seed && s.valley.w == size && s.valley.h == size && s.day() == day => { resumed = Some((s, b)); break; }
            Ok(_) => eprintln!("{}: another run's checkpoint, skipped", p.display()),
            Err(e) => eprintln!("{}: {e}, skipped", p.display()),
        }
    }
    let (mut s, mut b) = match resumed {
        Some(x) => { eprintln!("resumed at day {} ({:.2}s to load)", x.0.day(), t0.elapsed().as_secs_f64()); x }
        None => { eprintln!("fresh start: seed {seed}, {size}×{size} tiles"); founders(seed, size) }
    };
    let goal = (years * YEAR_D as f64).round() as u32;
    let end = std::env::var("WILD_STOP_DAY").ok().and_then(|v| v.parse().ok()).map_or(goal, |d: u32| d.min(goal));
    b.threads = std::env::var("WILD_THREADS").ok().and_then(|v| v.parse().ok()).unwrap_or(1);
    println!("animals: {}; winters: {:?}", b.differs(), s.sw.winter);
    let mut rec = Rec::open(&dir, &s)?;
    // On a fresh start the life log starts empty; on a resume it keeps only events before the
    // checkpoint's day, so events written after the checkpoint and before a stop aren't doubled.
    if s.day() == 0 { let _ = fs::remove_file(dir.join("life.csv")); } else if let Ok(t) = fs::read_to_string(dir.join("life.csv")) {
        let d0 = s.day();
        let kept: String = t.lines().filter(|l| l.split(',').next().and_then(|d| d.parse::<u32>().ok()).is_some_and(|d| d < d0)).map(|l| format!("{l}\n")).collect();
        fs::write(dir.join("life.csv"), kept)?;
    }
    let mut eaten0 = s.diag.eaten[FOX_I as usize];
    let mut carried0 = s.diag.carried[FOX_I as usize];
    let mut cached0 = s.diag.cached[FOX_I as usize];
    let mut fc0 = s.diag.from_cache[FOX_I as usize];
    while s.day() < end {
        let t = Instant::now();
        let to = (s.day() / MONTH_D + 1) * MONTH_D;
        let (d0, at0) = (s.day(), rec.animal_ticks);
        for _ in s.day()..to.min(end) { for _ in 0..DAY { rec.tick(&s, &b)?; s.step(&mut b); } rec.day_row(&s, ruled(&b))?; }
        rec.sync()?;
        {
            let mut f = BufWriter::new(fs::OpenOptions::new().create(true).append(true).open(dir.join("life.csv"))?);
            for e in s.diag.life.drain(..) {
                let c = match e.cause { None => "born", Some(c) => match c { Cause::Hunger => "hunger", Cause::Age => "age", Cause::Killed => "killed", Cause::Left => "left", Cause::Other => e.taken_by.unwrap_or("other") } };
                writeln!(f, "{},{},{},{},{c}", e.day, e.id, e.sp, e.age_d)?;
            }
            f.flush()?;
        }
        let step_s = t.elapsed().as_secs_f64();
        rec.cost(d0, s.day(), step_s, rec.animal_ticks - at0)?;
        let t = Instant::now();
        let bytes = save_run(&s, &b);
        write_atomic(&dir.join(format!("ckpt-{}.bin", s.day())), &bytes)?;
        for (_, p) in checkpoints(&dir).into_iter().skip(KEEP) { let _ = fs::remove_file(p); }
        let wall = t0.elapsed().as_secs_f64();
        status(&dir, &s, &b, seed, size, years, wall, before + wall, s.day() >= goal)?;
        let counts: Vec<String> = (0..fv_wildlife::species::N as u8).map(|sp| format!("{} {}", &ALL[sp as usize].name, s.count(sp))).collect();
        eprintln!("day {:5}: {} | minds {} | {:.1}s stepping, checkpoint {} kB in {:.2}s", s.day(), counts.join(", "), b.minds.len(), step_s, bytes.len() / 1000, t.elapsed().as_secs_f64());
        // Foxes this month (a measure; the diet counters start at zero on a resume): adults and
        // young, what foxes ate by food (g dry), what they carried to young and to a vixen, the
        // fields, and the year's cubs still alive.
        let fx = FOX_I as usize;
        let e = s.diag.eaten[fx]; let c = s.diag.carried[fx];
        let d: Vec<i64> = (0..fv_wildlife::sim::NDIAG).map(|k| (e[k] - eaten0[k]) / 1000).collect();
        let ca = s.diag.cached[fx];
        let cached: i64 = (0..fv_wildlife::sim::NDIAG).map(|k| ca[k] - cached0[k]).sum::<i64>() / 1000;
        let foxes: Vec<_> = s.animals.iter().filter(|a| a.sp == FOX_I).collect();
        let adults = foxes.iter().filter(|a| a.mature(s.tick)).count();
        let year_start = fv_wildlife::sim::EPOCH + s.year() * YEAR;
        let cubs = foxes.iter().filter(|a| a.mother.is_some() && a.born >= year_start).count();
        let kg = |f: &dyn Fn(&fv_wildlife::world::Tile) -> i64| s.valley.tiles.iter().map(f).sum::<i64>() / 1_000_000;
        let cond: Vec<String> = foxes.iter().map(|a| format!("{}", a.condition())).collect();
        eprintln!("  fox: adults {adults} young {} cubs-this-year alive {cubs} condition‰ [{}] | ate g: plant {} fruit {} voles {} insects {} worms {} carc roe {} hare {} fox {} tit {} rabbits {} | carried to young {} to vixen {} | cached {} eaten from caches own {} others' {} (caches now {}, carcasses {}) | births {} deaths hunger {} age {} killed {} left {} arrived {} | kg voles {} worms {} fruit {} rabbits {}",
            foxes.len() - adults, cond.join(" "), d[0], d[1], d[2], d[3], d[4], d[5], d[6], d[7], d[8], d[9], (c[0] - carried0[0]) / 1000, (c[1] - carried0[1]) / 1000,
            cached, (s.diag.from_cache[fx][0] - fc0[0]) / 1000, (s.diag.from_cache[fx][1] - fc0[1]) / 1000, s.valley.caches.len(), s.valley.carcasses.len(),
            s.stats.births[fx], s.stats.deaths[fx][0], s.stats.deaths[fx][1], s.stats.deaths[fx][2], s.stats.left[fx], s.stats.arrived[fx],
            kg(&|t| t.voles), kg(&|t| t.worms), kg(&|t| t.veg[5]), kg(&|t| t.rabbits));
        let hi = HARE_I as usize;
        eprintln!("  hare: {} | births {} deaths hunger {} age {} killed {} other {} left {} arrived {} (totals)", s.count(HARE_I), s.stats.births[hi], s.stats.deaths[hi][0], s.stats.deaths[hi][1], s.stats.deaths[hi][2], s.stats.deaths[hi][3], s.stats.left[hi], s.stats.arrived[hi]);
        eaten0 = e; carried0 = c; cached0 = ca; fc0 = s.diag.from_cache[fx];
    }
    let wall = t0.elapsed().as_secs_f64();
    status(&dir, &s, &b, seed, size, years, wall, before + wall, s.day() >= goal)?;
    println!("done: day {} state hash {:016x} minds hash {:016x}", s.day(), s.state_hash(), fv_wildlife::save::minds_hash(&b));
    Ok(())
}

/// The tick of game day `day` (0..DAY) at which every animal's position is fixed, chosen by the
/// seed: one fix a day at a time that wanders over the whole day, as a collar schedule would.
fn fix_tick(seed: u64, day: u32) -> u32 { (fv_mind_lab::rng::hash(seed, day as u64, 0, 0xf1c5) % DAY as u64) as u32 }

/// The gate records in a run's directory (see the module comment).
/// Thinks so far, by species, in which the search rules chose instead of the mind.
fn ruled(b: &MindBrain) -> [u64; 4] {
    use fv_wildlife::brain::Rule;
    std::array::from_fn(|sp| b.overruled[sp].iter().flat_map(|o| [Rule::Search, Rule::SearchKept].map(|r| o.by[r as usize].iter().sum::<u64>())).sum())
}

struct Rec { dir: PathBuf, seed: u64, out: Option<(u32, BufWriter<fs::File>)>, animal_ticks: u64, budget: [[u64; 6]; 4], eaten: [i64; NDIAG], walked: [i64; 4], ruled: [u64; 4], foxes: std::collections::BTreeMap<u32, (bool, i64, u32, u32)>, went: std::collections::BTreeMap<u32, (u32, bool, std::collections::BTreeMap<String, i64>)>, steps: std::collections::BTreeMap<u32, Step>, startled: [u64; 2], starts: [u32; 4], starts_seen: u32, books_out: u32, rushed: std::collections::BTreeMap<u32, u32>, fed_again: Vec<(u32, u32)> }
/// A grown fox's last place, and its last step of `TURN_CM` or more (by x, y, and when).
#[derive(Clone, Copy)]
struct Step { at: (i32, i32), by: (i64, i64), tick: u32 }
/// A step this long is walking, not hunting about (a fox hunts at 6 m a tick and walks at 18) [D].
const TURN_CM: i64 = 800;
/// A long day for a fox: 30 km.
const LONG_CM: i64 = 3_000_000;

fn rec_path(dir: &Path, year: u32) -> PathBuf { dir.join(format!("rec-{year:04}.csv")) }

/// Record files in `dir` by year.
fn rec_files(dir: &Path) -> Vec<(u32, PathBuf)> {
    let mut v: Vec<(u32, PathBuf)> = fs::read_dir(dir).into_iter().flatten().flatten().filter_map(|e| {
        let name = e.file_name().into_string().ok()?;
        Some((name.strip_prefix("rec-")?.strip_suffix(".csv")?.parse().ok()?, e.path()))
    }).collect();
    v.sort();
    v
}

impl Rec {
    /// Open the records for a run at `s` (fresh at day 0, or resumed): cut what comes after the
    /// state at `s.day()`, or start them with day 0's row.
    fn open(dir: &Path, s: &Sim) -> std::io::Result<Rec> {
        let a = fv_wildlife::measure::Areas::of(s);
        let meta = format!("valley_km2,{}\nhabitat_km2,{},{},{},{}\nseed,{}\nsize,{}\n", a.valley_km2, a.habitat_km2[0], a.habitat_km2[1], a.habitat_km2[2], a.habitat_km2[3], s.seed, s.valley.w);
        write_atomic(&dir.join("rec-meta.csv"), meta.as_bytes())?;
        let day = s.day();
        let mut r = Rec { dir: dir.to_path_buf(), seed: s.seed, out: None, animal_ticks: 0, budget: [[0; 6]; 4], eaten: s.diag.eaten[FOX_I as usize], walked: [0; 4], ruled: [0; 4], foxes: Default::default(), went: Default::default(), steps: Default::default(), startled: [0; 2], starts: s.diag.starts, starts_seen: s.diag.starts.iter().sum(), books_out: 0, rushed: Default::default(), fed_again: vec![] };
        // Cost rows past this day are from a stretch that will be stepped again.
        let cost = fs::read_to_string(dir.join("cost.csv")).unwrap_or_default();
        let kept: String = cost.lines().filter(|l| l.split(',').nth(1).and_then(|d| d.parse::<u32>().ok()).map_or(false, |d| d <= day)).map(|l| format!("{l}\n")).collect();
        write_atomic(&dir.join("cost.csv"), kept.as_bytes())?;
        for (y, p) in rec_files(dir) { if y > day / YEAR_D || day == 0 { fs::remove_file(p)?; } }
        if day == 0 { r.day_row(s, [0; 4])?; return Ok(r); }
        // Keep everything up to and including day `day`'s D row.
        let p = rec_path(dir, day / YEAR_D);
        let mut keep = 0u64; let mut found = None;
        if let Ok(f) = fs::File::open(&p) {
            let mut rd = std::io::BufReader::new(f);
            let mut line = String::new();
            let mut pos = 0u64;
            loop {
                line.clear();
                let n = rd.read_line(&mut line)?;
                if n == 0 || !line.ends_with('\n') { break; }
                pos += n as u64;
                let mut it = line.trim_end().split(',');
                if it.next() == Some("D") {
                    let d: u32 = it.next().and_then(|d| d.parse().ok()).unwrap_or(u32::MAX);
                    if d > day { break; }
                    keep = pos;
                    if d == day { found = it.nth(10).and_then(|v| v.parse::<u64>().ok()); break; }
                } else { keep = pos; }
            }
        }
        let f = fs::OpenOptions::new().create(true).write(true).open(&p)?;
        f.set_len(keep)?;
        drop(f);
        r.out = Some((day / YEAR_D, BufWriter::new(fs::OpenOptions::new().append(true).open(&p)?)));
        match found {
            Some(at) => r.animal_ticks = at,
            None => {
                // Records do not reach the checkpoint (lost or from an older build): a gap.
                eprintln!("records: no row for day {day} in {}; the record has a gap here", p.display());
                r.day_row(s, [0; 4])?;
            }
        }
        Ok(r)
    }

    fn w(&mut self, year: u32) -> std::io::Result<&mut BufWriter<fs::File>> {
        if self.out.as_ref().map(|o| o.0) != Some(year) {
            if let Some((_, mut w)) = self.out.take() { w.flush()?; }
            let p = rec_path(&self.dir, year);
            let mut w = BufWriter::new(fs::OpenOptions::new().create(true).append(true).open(&p)?);
            if fs::metadata(&p)?.len() == 0 {
                writeln!(w, "# D,day,roe_j,roe_a,hare_j,hare_a,fox_j,fox_a,tit_j,tit_a,fox_g,prey_g,animal_ticks,births x4,deaths x16,arrived x4,left x4,kills x4,fox_g and prey_g by measure::biomass | B,day,(per species: sleep,rest,forage,walk,run,alert animal-ticks,adult condition sum,adults) x4 | E,day,foxes' food that day (mg dry: plants, fruit, voles, insects, worms, carcasses of roe, hare, fox, tit, rabbits) | F,id,species,adult,x_cm,y_cm")?;
            }
            self.out = Some((year, w));
        }
        Ok(&mut self.out.as_mut().unwrap().1)
    }

    /// The `D` row for the day `s` is at the start of.
    fn day_row(&mut self, s: &Sim, ruled: [u64; 4]) -> std::io::Result<()> {
        let mut c = [[0u32; 2]; 4];
        for a in &s.animals { c[a.sp as usize][a.mature(s.tick) as usize] += 1; }
        let (mut fox_g, mut prey_g) = (0i64, 0i64);
        for a in &s.animals {
            match a.sp { FOX_I => fox_g += a.live_g(), HARE_I => prey_g += a.live_g(), ROE_I if !a.mature(s.tick) => prey_g += a.live_g(), _ => {} }
        }
        prey_g += s.valley.tiles.iter().map(|t| t.voles).sum::<i64>() * 4 / MG;
        let st = &s.stats;
        let mut l = format!("D,{}", s.day());
        for k in c { let _ = std::fmt::Write::write_fmt(&mut l, format_args!(",{},{}", k[0], k[1])); }
        let _ = std::fmt::Write::write_fmt(&mut l, format_args!(",{fox_g},{prey_g},{}", self.animal_ticks));
        let nums = st.births.iter().chain(st.deaths.iter().flatten()).chain(&st.arrived).chain(&st.left).chain(&st.kills);
        for v in nums { let _ = std::fmt::Write::write_fmt(&mut l, format_args!(",{v}")); }
        let (fox, prey) = fv_wildlife::measure::biomass(s);
        let _ = std::fmt::Write::write_fmt(&mut l, format_args!(",{fox:.0},{prey:.0}"));
        let y = s.day() / YEAR_D;
        // The day's time budget per species (animal-ticks asleep, resting, foraging, walking,
        // fleeing or chasing, alert) and the adults' summed condition (per mille) and count.
        let mut b = format!("B,{}", s.day());
        for sp in 0..fv_wildlife::species::N {
            let (mut cs, mut n) = (0i64, 0u32);
            for a in s.animals.iter().filter(|a| a.sp as usize == sp && a.mature(s.tick)) { cs += a.condition() as i64; n += 1; }
            for v in self.budget[sp] { let _ = std::fmt::Write::write_fmt(&mut b, format_args!(",{v}")); }
            let _ = std::fmt::Write::write_fmt(&mut b, format_args!(",{cs},{n}"));
        }
        self.budget = [[0; 6]; 4];
        // What foxes ate that day, by `sim::NDIAG` class (a measure that starts at 0 on loading).
        let now = s.diag.eaten[FOX_I as usize];
        let mut e = format!("E,{}", s.day());
        for k in 0..NDIAG { let _ = std::fmt::Write::write_fmt(&mut e, format_args!(",{}", now[k] - self.eaten[k])); }
        self.eaten = now;
        // Animals under half condition now (young, grown), metres walked by all and searches sent by rule, that day.
        self.walk(s);
        let mut c = format!("C,{}", s.day());
        for sp in 0..fv_wildlife::species::N {
            let mut thin = [0u32; 2];
            for a in s.animals.iter().filter(|a| a.sp as usize == sp && a.condition() < 500) { thin[a.mature(s.tick) as usize] += 1; }
            let _ = std::fmt::Write::write_fmt(&mut c, format_args!(",{},{},{},{}", thin[0], thin[1], self.walked[sp] / 100, ruled[sp] - self.ruled[sp]));
        }
        (self.walked, self.ruled) = ([0; 4], ruled);
        writeln!(self.w(y)?, "{c}")?;
        // Each grown fox's metres that day.
        for (id, (rushes, _, by)) in std::mem::take(&mut self.went) {
            let run = by.iter().filter(|e| e.0.starts_with("Chase")).map(|e| e.1).sum::<i64>();
            let mut l = format!("G,{},{id},{rushes},{}", s.day(), run / 100);
            if by.values().sum::<i64>() >= LONG_CM {
                let mut by: Vec<_> = by.into_iter().filter(|e| e.1 >= 100).collect();
                by.sort_by_key(|e| std::cmp::Reverse(e.1));
                for (what, cm) in by { l += &format!(",{what}={}", cm / 100); }
            } else if rushes == 0 { continue }
            writeln!(self.w(y)?, "{l}")?;
        }
        let (was, now) = (std::mem::replace(&mut self.starts, s.diag.starts), s.diag.starts);
        let n = std::mem::take(&mut self.startled);
        let l2 = format!("S,{},{},{},{},{},{}", s.day(), n[0], now[ROE_I as usize] - was[ROE_I as usize], n[1], now[HARE_I as usize] - was[HARE_I as usize], std::mem::take(&mut self.books_out));
        writeln!(self.w(y)?, "{l2}")?;
        for (age, ticks) in std::mem::take(&mut self.fed_again) { writeln!(self.w(y)?, "R,{},{age},{ticks}", s.day())?; }
        for (id, (female, cm, startled, turns)) in std::mem::take(&mut self.foxes) { writeln!(self.w(y)?, "W,{},{id},{},{},{startled},{turns}", s.day(), female as u8, cm / 100)?; }
        writeln!(self.w(y)?, "{e}")?;
        // (B, C and E before D: a resume keeps rows up to and including the day's D row.)
        writeln!(self.w(y)?, "{b}")?;
        writeln!(self.w(y)?, "{l}")
    }

    /// Before each step: count animal-ticks, and take the day's fixes at its fix tick.
    fn tick(&mut self, s: &Sim, b: &MindBrain) -> std::io::Result<()> {
        self.animal_ticks += s.animals.len() as u64;
        for a in &s.animals {
            let k = match a.intent { Intent::Sleep => 0, Intent::Rest => 1, Intent::Forage { .. } => 2, Intent::Walk { .. } => 3, Intent::Flee { .. } | Intent::Chase { .. } => 4, Intent::Alert => 5 };
            self.budget[a.sp as usize][k] += 1;
        }
        let (day, t) = (s.day(), (s.tick - fv_wildlife::sim::EPOCH) % DAY);
        if t != 0 { self.walk(s); }
        for a in s.animals.iter().filter(|a| a.sp == FOX_I && a.mature(s.tick)) {
            if b.minds.iter().any(|w| w.id == a.id && w.mind.mods.arousal >= 800) { self.foxes.entry(a.id).or_insert((a.female, 0, 0, 0)).2 += 1; }
        }
        for w in b.minds.iter().filter(|w| w.mind.mods.arousal >= 800) {
            if let Some(k) = s.index_of(w.id).and_then(|i| [ROE_I, HARE_I].iter().position(|&sp| sp == s.animals[i].sp)) { self.startled[k] += 1; }
        }
        let starts = s.diag.starts.iter().sum::<u32>();
        if starts != self.starts_seen { self.starts_seen = starts; self.books_out += ((s.mass_gap(), s.energy_gap()) != (0, 0)) as u32; }
        for f in s.animals.iter().filter(|a| a.sp == FOX_I) {
            if let Intent::Chase { target } = f.intent { if s.index_of(target).is_some_and(|i| s.animals[i].sp == HARE_I) { self.rushed.insert(target, s.tick); } }
        }
        let (fed, tick) = (&mut self.fed_again, s.tick);
        self.rushed.retain(|&id, last| {
            let Some(h) = s.index_of(id).map(|i| &s.animals[i]) else { return false };
            let feeds = tick > *last && matches!(h.intent, Intent::Forage { .. });
            if feeds { fed.push((h.age_d(tick), tick - *last)); }
            !feeds
        });
        for a in s.animals.iter().filter(|a| a.sp == FOX_I && a.mature(s.tick)) {
            let g = self.went.entry(a.id).or_default();
            let rush = matches!(a.intent, Intent::Chase { .. });
            if rush && !g.1 { g.0 += 1; }
            g.1 = rush;
            if a.moved == 0 { continue }
            let does = format!("{:?}", a.intent);
            let does = does.split(|c: char| !c.is_alphabetic()).next().unwrap_or("").to_string();
            let why = b.minds.iter().find(|w| w.id == a.id).map_or("", |w| &w.mind.last.why);
            let why = why.split(|c: char| c.is_ascii_digit() || ";(,=".contains(c)).next().unwrap_or("").trim();
            *g.2.entry(format!("{does}: {why}")).or_default() += a.moved as i64;
        }
        if t != fix_tick(self.seed, day) { return Ok(()); }
        let w = self.w(day / YEAR_D)?;
        for a in &s.animals { writeln!(w, "F,{},{},{},{},{}", a.id, a.sp, a.mature(s.tick) as u8, a.x, a.y)?; }
        // (The trial `newground`: what the first grown hare and fox hope for, by day.)
        for sp in [HARE_I, FOX_I] {
            let Some(a) = s.animals.iter().find(|a| a.sp == sp && a.mature(s.tick)) else { continue };
            let Some(m) = b.minds.iter().find(|m| m.id == a.id).map(|m| &m.mind).filter(|m| m.cfg.new_ground.is_some()) else { continue };
            let born = m.cfg.new_ground.map_or(1, |g| g.hope).max(1);
            writeln!(w, "H,{},{sp},{},{},{},{},{}", a.id, m.hope(s.tick) * 1000 / born, m.forage_rate * 1000 / born, a.condition(), a.gut.total() * 1000 / a.species().food.gut_mg, m.ground.trip.is_some() as u8)?;
        }
        Ok(())
    }

    /// Add what each animal walked in the last step (cm).
    fn walk(&mut self, s: &Sim) {
        for a in &s.animals {
            self.walked[a.sp as usize] += a.moved as i64;
            if a.sp == FOX_I && a.mature(s.tick) { let f = self.foxes.entry(a.id).or_insert((a.female, 0, 0, 0)); f.1 += a.moved as i64;
                let last = self.steps.entry(a.id).or_insert(Step { at: (a.x, a.y), by: (0, 0), tick: s.tick });
                let by = ((a.x - last.at.0) as i64, (a.y - last.at.1) as i64);
                last.at = (a.x, a.y);
                if by.0 * by.0 + by.1 * by.1 >= TURN_CM * TURN_CM {
                    if by.0 * last.by.0 + by.1 * last.by.1 < 0 && s.tick - last.tick <= 3600 / TICK_S as u32 { f.3 += 1; }
                    (last.by, last.tick) = (by, s.tick);
                }
            }
        }
    }

    /// Flush and sync (before a checkpoint, so the records always reach it).
    fn sync(&mut self) -> std::io::Result<()> {
        if let Some((_, w)) = self.out.as_mut() { w.flush()?; w.get_ref().sync_all()?; }
        Ok(())
    }

    fn cost(&self, from: u32, to: u32, step_s: f64, animal_ticks: u64) -> std::io::Result<()> {
        let mut f = fs::OpenOptions::new().create(true).append(true).open(self.dir.join("cost.csv"))?;
        writeln!(f, "{from},{to},{step_s:.2},{animal_ticks}")
    }
}

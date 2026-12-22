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
use fv_wildlife::brain::MindBrain;
use fv_wildlife::save::{load_run, save_run};
use fv_wildlife::sim::Sim;
use fv_wildlife::species::*;
use fv_wildlife::units::*;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Instant;

/// Game days between checkpoints.
const MONTH_D: u32 = 30;
/// Checkpoints kept.
const KEEP: usize = 3;

/// The gate scenario's founders: per km² roe 10, hare 15, fox 1, tit 40 (at least 2 of each),
/// adults, half female, placed by the seed; the edge open.
fn founders(seed: u64, size: i32) -> (Sim, MindBrain) {
    let mut s = Sim::new(seed, size, size);
    s.sw.open_edge = true;
    let (w, h) = (s.valley.width_cm(), s.valley.height_cm());
    let km2 = (size as i64 * 8).pow(2) / 1_000_000;
    let mut k = 0u64;
    for (sp, per_km2) in [(ROE_I, 10i64), (HARE_I, 15), (FOX_I, 1), (TIT_I, 40)] {
        for j in 0..(per_km2 * km2).max(2) {
            k += 1;
            let x = (fv_mind_lab::rng::hash(seed, k, 1, 0xf0) % w as u64) as i32;
            let y = (fv_mind_lab::rng::hash(seed, k, 2, 0xf0) % h as u64) as i32;
            s.place(sp, j % 2 == 0, ALL[sp as usize].mature_d + 100, x, y);
        }
    }
    s.close_books();
    let mut b = MindBrain::new();
    b.bounded = std::env::var("WILD_BOUNDED").is_ok_and(|v| v == "1");
    b.adopt(&s);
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
    let counts: Vec<String> = (0..4u8).map(|sp| format!("\"{}\": {}", ALL[sp as usize].name, s.count(sp))).collect();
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
    let end = (years * YEAR_D as f64).round() as u32;
    let mut eaten0 = s.diag.eaten[FOX_I as usize];
    let mut carried0 = s.diag.carried[FOX_I as usize];
    while s.day() < end {
        let t = Instant::now();
        let to = (s.day() / MONTH_D + 1) * MONTH_D;
        for _ in s.day()..to.min(end) { for _ in 0..DAY { s.step(&mut b); } }
        let step_s = t.elapsed().as_secs_f64();
        let t = Instant::now();
        let bytes = save_run(&s, &b);
        write_atomic(&dir.join(format!("ckpt-{}.bin", s.day())), &bytes)?;
        for (_, p) in checkpoints(&dir).into_iter().skip(KEEP) { let _ = fs::remove_file(p); }
        let wall = t0.elapsed().as_secs_f64();
        status(&dir, &s, &b, seed, size, years, wall, before + wall, s.day() >= end)?;
        let counts: Vec<String> = (0..4u8).map(|sp| format!("{} {}", &ALL[sp as usize].name, s.count(sp))).collect();
        eprintln!("day {:5}: {} | minds {} | {:.1}s stepping, checkpoint {} kB in {:.2}s", s.day(), counts.join(", "), b.minds.len(), step_s, bytes.len() / 1000, t.elapsed().as_secs_f64());
        // Foxes this month (a measure; the diet counters start at zero on a resume): adults and
        // young, what foxes ate by food (g dry), what they carried to young and to a vixen, the
        // fields, and the year's cubs still alive.
        let fx = FOX_I as usize;
        let e = s.diag.eaten[fx]; let c = s.diag.carried[fx];
        let d: Vec<i64> = (0..9).map(|k| (e[k] - eaten0[k]) / 1000).collect();
        let foxes: Vec<_> = s.animals.iter().filter(|a| a.sp == FOX_I).collect();
        let adults = foxes.iter().filter(|a| a.mature(s.tick)).count();
        let year_start = fv_wildlife::sim::EPOCH + s.year() * YEAR;
        let cubs = foxes.iter().filter(|a| a.mother.is_some() && a.born >= year_start).count();
        let kg = |f: &dyn Fn(&fv_wildlife::world::Tile) -> i64| s.valley.tiles.iter().map(f).sum::<i64>() / 1_000_000;
        eprintln!("  fox: adults {adults} young {} cubs-this-year alive {cubs} | ate g: plant {} fruit {} voles {} insects {} worms {} carc roe {} hare {} fox {} tit {} | carried to young {} to vixen {} | births {} deaths hunger {} age {} killed {} left {} arrived {} | kg voles {} worms {} fruit {}",
            foxes.len() - adults, d[0], d[1], d[2], d[3], d[4], d[5], d[6], d[7], d[8], (c[0] - carried0[0]) / 1000, (c[1] - carried0[1]) / 1000,
            s.stats.births[fx], s.stats.deaths[fx][0], s.stats.deaths[fx][1], s.stats.deaths[fx][2], s.stats.left[fx], s.stats.arrived[fx],
            kg(&|t| t.voles), kg(&|t| t.worms), kg(&|t| t.veg[5]));
        eaten0 = e; carried0 = c;
    }
    let wall = t0.elapsed().as_secs_f64();
    status(&dir, &s, &b, seed, size, years, wall, before + wall, true)?;
    println!("done: day {} state hash {:016x} minds hash {:016x}", s.day(), s.state_hash(), fv_wildlife::save::minds_hash(&b));
    Ok(())
}

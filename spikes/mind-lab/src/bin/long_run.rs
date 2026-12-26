//! Run or resume a long village run in a directory (`fv_mind_lab::long::harness`).
//!
//! `long_run --dir runs/base-1 --mode s5+once+sight+rh0+cons+free+grow --seed 1 --people 20 --days 720 [--threads 4] [--every 30] [--keep 3] [--stop-at 90]`
//!
//! Started again with just `--dir`, it resumes from the latest good checkpoint. It prints the
//! final day and hash; `status.json` in the directory says how it is going meanwhile.
//!
//! The stand-in world (`fv_mind_lab::wild`): `long_run --world wild --dir runs/wild-1 --mode once+sight+rh0+cons+free+grow+chores --seed 1 --days 90 [--threads 4] [--days-log]`
//! (no `--people`: the world's seed sets its villages; a named mode such as `R6` is expanded). Resumed with just `--dir`.
use fv_mind_lab::long::checkpoint::RunSpec;
use fv_mind_lab::long::harness::{run, Opts};

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let get = |k: &str| a.iter().position(|x| x == k).and_then(|i| a.get(i + 1)).cloned();
    let num = |k: &str| get(k).map(|v| v.parse::<u64>().unwrap_or_else(|_| { eprintln!("{k} wants a number"); std::process::exit(2) }));
    let Some(dir) = get("--dir") else { eprintln!("usage: long_run --dir DIR [--mode M --seed S --people N --days D] [--threads T] [--every DAYS] [--keep N] [--stop-at DAY]"); std::process::exit(2) };
    if get("--world").as_deref() == Some("wild") || (get("--mode").is_none() && fv_mind_lab::wild::harness::is_wild(std::path::Path::new(&dir))) {
        let mut o = fv_mind_lab::wild::harness::Opts::new(dir);
        if let Some(m) = get("--mode") { o.spec = Some(fv_mind_lab::wild::sim::Spec::new(&fv_mind_lab::wild::sim::expand_mode(&m), num("--seed").unwrap_or(1), num("--days").unwrap_or(90) as u32)); }
        o.threads = num("--threads").unwrap_or(1).max(1) as usize;
        if let Some(e) = num("--every") { o.every = e.max(1) as u32; }
        if let Some(k) = num("--keep") { o.keep = k.max(1) as usize; }
        o.stop_at = num("--stop-at").map(|d| d as u32);
        o.days_log = a.iter().any(|x| x == "--days-log");
        match fv_mind_lab::wild::harness::run(&o) {
            Ok(out) => {
                for (d, why) in &out.refused { eprintln!("refused the checkpoint of day {d}: {why}"); }
                println!("day {} hash {:#018x} done {} resumed_from {:?} alive {}/{}", out.day, out.hash, out.done, out.resumed_from, out.live.alive, out.live.people);
                if out.live.births_blocked > 0 { let t = format!("!!! BIRTHS BLOCKED: {} births refused for want of a free person slot (all {} slots full at times): this run sat on its slot cap !!!", out.live.births_blocked, out.live.people); println!("{t}"); eprintln!("{t}"); }
            }
            Err(e) => { eprintln!("{e}"); std::process::exit(1); }
        }
        return;
    }
    let mut o = Opts::new(dir);
    if let Some(m) = get("--mode") {
        o.spec = Some(RunSpec::new(&m, num("--seed").unwrap_or(1), num("--people").unwrap_or(20) as usize, num("--days").unwrap_or(360) as u32));
    }
    o.threads = num("--threads").unwrap_or(1).max(1) as usize;
    if let Some(e) = num("--every") { o.every = e.max(1) as u32; }
    if let Some(k) = num("--keep") { o.keep = k.max(1) as usize; }
    o.stop_at = num("--stop-at").map(|d| d as u32);
    match run(&o) {
        Ok(out) => {
            for (d, why) in &out.refused { eprintln!("refused the checkpoint of day {d}: {why}"); }
            println!("day {} hash {:#018x} done {} resumed_from {:?}", out.day, out.hash, out.done, out.resumed_from);
        }
        Err(e) => { eprintln!("{e}"); std::process::exit(1); }
    }
}

//! fv-soak: the WO31 soak and fuzz tester.
//!
//!   fv-soak soak --out DIR [--from N] [--minutes M] [--profile short|soak] [--no-threads] [--shrink-runs R]
//!       Generate and play scenarios from seed N on (or from DIR/checkpoint),
//!       until M minutes pass. Each failure is shrunk and written to
//!       DIR/repros/<date>-<slug>-seed<N>/ (scenario.txt, shrunk.txt, failure.txt, test.rs);
//!       DIR/log.tsv gets one line per scenario. Resumes from DIR/checkpoint.
//!       --interior-plants: trees 3+ cells from the edges (while the edge-stem
//!       bug is open; logged in the profile).
//!       --valleys N: N per mille of scenarios in the generated valley.
//!   fv-soak run FILE        Play one scenario file; exit 1 if it fails.
//!   fv-soak hashes FILE     The hash after each action (native vs wasm32).
//!   fv-soak seed-hashes A B [short]  Per-seed hash lists (ci/soak/wasm-hashes.mjs compares wasm32).
//!   fv-soak meta FROM [TO] | 'meta-place …'  Placement metamorphic check (tick 0 vs later).
//!   fv-soak loads A B     More load never makes a structure safer (seeds A to B).
//!   fv-soak twins A B [edge]  Shift, mirror and seed-control temperatures (a measurement, not a gate).
//!   fv-soak twin-fires A B [ticks]  Mirrored kindling fires: mg burnt in each arm.
//!   fv-soak twin-strip SEED LEN WIDE MOIST WIND TICKS EVERY seed|x|y  A strip fire and its twin: reach/cells/mg.
//!   fv-soak shrink FILE     Shrink a failing scenario file; print the result.
//!   fv-soak gen SEED [short|soak]  Print the scenario a seed makes.

use fv_soak::*;
use std::time::Instant;

fn arg(args: &[String], k: &str) -> Option<String> { args.iter().position(|a| a == k).and_then(|i| args.get(i + 1).cloned()) }

fn commit() -> String {
    std::process::Command::new("git").args(["rev-parse", "--short=10", "HEAD"]).output().ok()
        .and_then(|o| String::from_utf8(o.stdout).ok()).map(|s| s.trim().to_string()).unwrap_or_else(|| "unknown".into())
}

fn slug(f: &Failure) -> String {
    // The invariant plus what broke it, e.g. impossible-wood or temp_range-gas.
    let what = f.detail.split(|c: char| !c.is_ascii_alphanumeric()).find(|w| ["WOOD", "GRASS", "SOIL", "STONE", "LEAVES", "gas", "solid", "surface", "Cell", "Coarse", "Piece"].contains(w)).unwrap_or("x");
    let what = if f.kind == "panic" { f.detail.split(|c: char| !c.is_ascii_alphabetic()).filter(|w| w.len() > 2).take(3).collect::<Vec<_>>().join("-") } else { what.to_lowercase() };
    // The substance ("(leaves)") and the sign of a temperature tell apart
    // failures of one check that have different causes.
    let sub = f.detail.split_once('(').and_then(|(_, r)| r.split_once(')')).map(|(n, _)| n).filter(|n| n.len() < 20 && f.kind.ends_with("range")).unwrap_or("");
    let cold = if f.kind == "temp_range" && f.detail.contains(&format!("{what} -")) { "cold" } else { "" };
    [f.kind.as_str(), &what.to_lowercase(), sub, cold].iter().filter(|p| !p.is_empty()).map(|p| p.replace(['_', ' '], "-")).collect::<Vec<_>>().join("-")
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let cmd = args.get(1).map(String::as_str).unwrap_or("");
    let opts = Opts::default();
    match cmd {
        "gen" => {
            let seed: u64 = args.get(2).and_then(|s| s.parse().ok()).expect("seed");
            let p = Profile::named(args.get(3).map(String::as_str));
            print!("{}", generate(seed, p).to_text());
        }
        "run" => {
            note_panics();
            let sc = Scenario::parse(&std::fs::read_to_string(args.get(2).expect("file")).unwrap()).unwrap();
            let t = Instant::now();
            let r = if args.iter().any(|a| a == "--threads") { run_both(&sc, &opts) } else { run(&sc, &opts) };
            match r {
                Ok(o) => {
                    println!("ok: {} actions, {} ticks, final hash {:016x}, {:.1} s, {}", sc.actions.len(), o.ticks, o.hashes.last().copied().unwrap_or(0), t.elapsed().as_secs_f64(), if o.reloaded { "saved, loaded and played on the same" } else { "couldn't be saved just then: reload not checked" });
                    print_slowest(o.slowest.iter().map(|t| (t, None)));
                }
                Err(f) => { println!("FAIL {f:#?}"); std::process::exit(1) }
            }
        }
        "twin-strip" => {
            // fv-soak twin-strip SEED LEN WIDE MOIST WIND TICKS EVERY seed|x|y
            let n = |i: usize| args[i].parse::<i64>().unwrap();
            let tw = match args[9].as_str() { "x" => meta::Twin::Mirror, "y" => meta::Twin::MirrorY, _ => meta::Twin::Seed };
            let (a, b) = meta::twin_strip(n(2) as u32, n(3) as u16, n(4) as u16, n(5), n(6), n(7) as u16, n(8) as u16, tw).unwrap();
            for (k, (a, b)) in a.iter().zip(&b).enumerate() { println!("{tw:?}\t{}\tt{}\t{}/{}/{}\t{}/{}/{}", n(2), (k as i64 + 1) * n(8), a.reach, a.cells, a.mg, b.reach, b.cells, b.mg) }
        }
        "twin-fires" => {
            // fv-soak twin-fires FROM TO [ticks]: kindling burnt (mg) in each arm.
            let f: u64 = args[2].parse().unwrap(); let t: u64 = args[3].parse().unwrap();
            let ticks: u16 = args.get(4).and_then(|s| s.parse().ok()).unwrap_or(120);
            for seed in f..t {
                let mut r = Rng::new(seed ^ 0xf12e);
                // The bed anywhere in a 16-cell box, against an edge half the time.
                let c = [r.pick(&[0u16, 0, 4, 9]), r.pick(&[0u16, 4, 9, 9])];
                let l = [r.range(0, 6) as u16, r.range(0, 6) as u16];
                for tw in [meta::Twin::Seed, meta::Twin::Mirror, meta::Twin::MirrorY] {
                    match meta::twin_fire(16, seed as u32 + 1, c, l, 40, ticks, tw) {
                        Ok((a, b)) => println!("{tw:?}\t{seed}\t{c:?}\t{l:?}\t{a}\t{b}\t{:.3}", (b - a) as f64 / a.max(b).max(1) as f64),
                        Err(e) => println!("{tw:?}\t{seed}\tFAIL {e}"),
                    }
                }
            }
        }
        "twins" => {
            // fv-soak twins FROM TO [edge]: each case's mean temperatures, for the
            // seed control, the shift and the mirror.
            let f: u64 = args[2].parse().unwrap(); let t: u64 = args[3].parse().unwrap();
            for seed in f..t {
                let mut r = Rng::new(seed ^ 0x7419);
                // `edge`: a 16-cell box, the piece on or next to the x edge
                // (seed control and mirror only: a shift would leave it).
                let edge = args.get(4).map(String::as_str) == Some("edge");
                let n = if edge { 16u16 } else { 32 };
                let at = if edge { [r.range(0, 1) as u16, r.range(0, 15) as u16, r.pick(&[4u16, 5])] } else { [r.range(10, 13) as u16, r.range(10, 21) as u16, r.pick(&[4u16, 5])] };
                let (sub, mg) = (r.pick(&[1u8, 2, 3, 4, 5, 10]), r.pick(&[0u32, 100, 1_000, 10_000]));
                for tw in [meta::Twin::Seed, meta::Twin::Shift, meta::Twin::Mirror] {
                    if edge && tw == meta::Twin::Shift { continue }
                    match meta::twin_means(n, seed as u32 + 1, at, sub, mg, tw, 40) {
                        Ok((a, b)) => println!("{tw:?}\t{seed}\t{at:?}\t{sub}\t{mg}\t{:.2}\t{:.2}\t{:.2}", (a - 273_150) as f64 / 1e3, (b - 273_150) as f64 / 1e3, (b - a) as f64 / 1e3),
                        Err(e) => println!("{tw:?}\t{seed}\t{at:?}\t{sub}\t{mg}\tFAIL {e}"),
                    }
                }
            }
        }
        "seed-hashes" => {
            let n = |i: usize| args.get(i).and_then(|s| s.parse().ok()).expect("fv-soak seed-hashes FROM TO [short]");
            print!("{}", seed_hashes(n(2), n(3), args.get(4).map(String::as_str) == Some("short")));
        }
        "loads" => {
            let n = |i: usize| args.get(i).and_then(|s| s.parse::<u64>().ok()).expect("fv-soak loads FROM TO");
            let (mut alone, mut never, mut breaks, mut bad) = (0, 0, 0, 0);
            for seed in n(2)..n(3) {
                match loads::check(&loads::Frame::random(seed)) {
                    Ok(loads::Outcome::FallsAlone) => alone += 1,
                    Ok(loads::Outcome::NeverBreaks) => never += 1,
                    Ok(loads::Outcome::BreaksFrom(_)) => breaks += 1,
                    Err(e) => { bad += 1; println!("seed {seed}: {e}") }
                }
            }
            println!("{breaks} break and stay broken under more, {never} hold 1,024 kN, {alone} fall under their own weight, {bad} FAIL");
            if bad > 0 { std::process::exit(1) }
        }
        "meta" => {
            // fv-soak meta SEED..   or   fv-soak meta 'meta-place ...'
            let a = args.get(2).expect("fv-soak meta FROM [TO] | 'meta-place ...'");
            let cases: Vec<meta::Placement> = match meta::Placement::parse(a) {
                Some(p) => vec![p],
                None => { let f: u64 = a.parse().unwrap(); let t: u64 = args.get(3).and_then(|s| s.parse().ok()).unwrap_or(f + 1); (f..t).map(meta::gen_placement).collect() }
            };
            let mut bad = 0;
            for p in cases { match meta::check_placement(&p) { Ok(()) => println!("ok   {}", p.text()), Err(e) => { bad += 1; println!("FAIL {e}") } } }
            if bad > 0 { std::process::exit(1) }
        }
        "scraps" => {
            // fv-soak scraps FROM [TO]: one bit of burning fuel of any size a seed.
            let f: u64 = args.get(2).and_then(|s| s.parse().ok()).expect("fv-soak scraps FROM [TO]");
            let t: u64 = args.get(3).and_then(|s| s.parse().ok()).unwrap_or(f + 1);
            let bad = (f..t).filter_map(|seed| meta::check_scrap(&meta::Scrap::random(seed)).map_err(|e| meta::full_scrap_seed(e, seed)).err()).inspect(|e| println!("FAIL {e}")).count();
            println!("{} scraps, {bad} FAIL", t - f);
            if bad > 0 { std::process::exit(1) }
        }
        "hashes" => {
            // The hash after every action, one per line (no checks: for
            // comparing builds, e.g. native against wasm32).
            let sc = Scenario::parse(&std::fs::read_to_string(args.get(2).expect("file")).unwrap()).unwrap();
            let fast = Opts { every_tick: false, floats: false, threads: 1, timed: true };
            match run(&sc, &fast) {
                Ok(o) => for h in o.hashes { println!("{h:016x}") },
                Err(f) => { println!("FAIL {f:?}"); std::process::exit(1) }
            }
        }
        "shrink" => {
            note_panics();
            let sc = Scenario::parse(&std::fs::read_to_string(args.get(2).expect("file")).unwrap()).unwrap();
            let f = run_both(&sc, &opts).expect_err("the scenario passes; nothing to shrink");
            let (s, g) = shrink(&sc, &f, &opts, 400);
            print!("{}", s.to_text());
            eprintln!("{g:#?}");
        }
        "soak" => soak(&args, opts),
        "speed" => speed_check(&args),
        _ => { eprintln!("usage: fv-soak soak|run|shrink|gen (see src/main.rs)"); std::process::exit(2) }
    }
}

fn soak(args: &[String], opts: Opts) {
    let out = std::path::PathBuf::from(arg(args, "--out").expect("--out DIR"));
    std::fs::create_dir_all(out.join("repros")).unwrap();
    let ckpt = out.join("checkpoint");
    // Whichever is later, so repeating the same command carries on from the
    // checkpoint and never replays its seeds (use `gen` and `run` for that).
    let saved: Option<u64> = std::fs::read_to_string(&ckpt).ok().and_then(|s| s.trim().parse().ok());
    let from = arg(args, "--from").and_then(|s| s.parse().ok()).max(saved).unwrap_or(0);
    let minutes: f64 = arg(args, "--minutes").and_then(|s| s.parse().ok()).unwrap_or(5.0);
    let mut prof = Profile::named(arg(args, "--profile").as_deref());
    prof.interior_plants = args.iter().any(|a| a == "--interior-plants");
    if let Some(v) = arg(args, "--valleys").and_then(|s| s.parse().ok()) { prof.valley_per_mille = v }
    let threads = !args.iter().any(|a| a == "--no-threads");
    let shrink_runs: usize = arg(args, "--shrink-runs").and_then(|s| s.parse().ok()).unwrap_or(300);
    let commit = commit();
    let t0 = Instant::now();
    let mut log = std::fs::OpenOptions::new().create(true).append(true).open(out.join("log.tsv")).unwrap();
    use std::io::Write;
    let mut seen = std::collections::BTreeSet::new();
// One repro per kind of failure per round (`slug`: the check, what broke
    // it, hot or cold); later seeds of a kind are logged only. Folders carry
    // the seed, so no repro ever overwrites another.
    let (mut n, mut fails, mut known_hits) = (0u64, 0u64, 0u64);
    let mut spills = Spills::default();
    // The dearest ticks of the runs that played to the end, with their seeds.
    // The ten scenes with the dearest ticks (slow.tsv keeps each run's three), and
    // how many scenes had one over the softer limit.
    let mut over = 0u64;
    let mut slowest: Vec<(SlowTick, u64)> = Vec::new();
    let mut slow_log = std::fs::OpenOptions::new().create(true).append(true).open(out.join("slow.tsv")).unwrap();
    let (mut passed, mut reloaded) = (0u64, 0u64);
    // (The deepest a sleeper lay in new matter, with the most ticks running, and its seed.)
    let mut in_new_matter = ((0u64, 0u64), 0u64);
    let known = known();
    let mut seed = from;
    // Quiet panics: they're caught and reported as failures.
    note_panics();
    while t0.elapsed().as_secs_f64() < minutes * 60.0 {
        let sc = generate(seed, prof);
        let t = Instant::now();
        // Frost is known and common: the other checks still run, and it's
        // reported only when nothing else fails.
        let mut frost = None;
        let r = if threads { run_both_past_frost(&sc, &opts) } else { run_past_frost(&sc, &opts) }.map(|(o, f)| { frost = f; o });
        let its = last_slowest();
        for t in &its { writeln!(slow_log, "{commit}\t{seed}\t{}\t{}\t{}", t.ms, t.tick, t.doing).unwrap() }
        if let Some(t) = its.first() {
            if t.ms > bounds::TICK_SLOW_MS {
                over += 1;
                println!("SLOW seed {seed}: over {} s, {:.2} s of CPU time at tick {}, {}", bounds::TICK_SLOW_MS / 1000, t.ms as f64 / 1e3, t.tick, t.doing);
            }
            slowest.push((t.clone(), seed));
            slowest.sort_by(|a, b| b.cmp(a));
            slowest.truncate(10);
        }
        // (Not when only campfires and rot are wanted.)
        let r = if prof.campfires { r } else {
            // The placement metamorphic check (tick 0 vs later) on this seed too.
            let r = r.and_then(|o| match meta::check_placement(&meta::gen_placement(seed)) {
                Ok(()) => Ok(o),
                Err(e) => Err(Failure { action: usize::MAX, tick: 0, kind: if e.contains(": arm ") { "meta_arm".into() } else { "meta_place".into() }, detail: e }),
            });
            // A mirrored fire on this seed too.
            let r = r.and_then(|o| meta::check_mirror_fire(seed).map(|_| o).map_err(|e| Failure { action: usize::MAX, tick: 0, kind: "meta_mirror".into(), detail: e }));
            // And every eighth seed, a mirrored fire that spreads (about 25 s).
            let r = r.and_then(|o| if seed % 8 != 0 { Ok(o) } else { meta::check_mirror_strip(seed).map(|_| o).map_err(|e| Failure { action: usize::MAX, tick: 0, kind: "meta_strip".into(), detail: e }) });
            // One random structure: more load must never make it safer.
            let r = r.and_then(|o| loads::check(&loads::Frame::random(seed)).map(|_| o).map_err(|e| Failure { action: usize::MAX, tick: 0, kind: "meta_load".into(), detail: format!("loads {seed} {}: {e}", seed + 1) }));
            // Four bits of burning fuel, from a scrap to a full cell.
            let r = r.and_then(|o| (seed * 4..seed * 4 + 4).try_for_each(|k| meta::check_scrap(&meta::Scrap::random(k)).map_err(|e| meta::full_scrap_seed(e, k))).map(|_| o).map_err(|e| Failure { action: usize::MAX, tick: 0, kind: "meta_scrap".into(), detail: e }));
            r
        };
        let r = r.and_then(|o| frost.take().map_or(Ok(o), Err));
        let secs = t.elapsed().as_secs_f64();
        match r {
            Ok(o) => { spills = spills.plus(o.spills); if o.in_new_matter > in_new_matter.0 { in_new_matter = (o.in_new_matter, seed) } passed += 1; reloaded += o.reloaded as u64; writeln!(log, "{commit}\t{seed}\tok\t{}\t{}\t{secs:.2}", sc.actions.len(), o.ticks).unwrap(); }
            Err(f) if known_match(&f, &known).is_some() => {
                let k = known_match(&f, &known).unwrap();
                known_hits += 1;
                // With what failed, so a hit that doesn't fit its bug can be seen.
                let what = f.detail.chars().take(600).collect::<String>().replace(['\t', '\n'], " ");
                writeln!(log, "{commit}\t{seed}\tKNOWN {} ({})\t{}\t{}\t{secs:.2}\t{} at tick {}: {what}", k.test, k.owner, sc.actions.len(), sc.ticks(), f.kind, f.tick).unwrap();
            }
            Err(f) => {
                fails += 1;
                let s = slug(&f);
                writeln!(log, "{commit}\t{seed}\tFAIL {}\t{}\t{}\t{secs:.2}\t{}", f.kind, sc.actions.len(), sc.ticks(), f.detail.chars().take(200).collect::<String>().replace(['\t', '\n'], " ")).unwrap();
                eprintln!("seed {seed}: {} {}", f.kind, f.detail.chars().take(200).collect::<String>());
                if f.kind.starts_with("meta") && seen.insert(s.clone()) {
                    let dir = out.join("repros").join(format!("{}-{s}-seed{seed}", date()));
                    std::fs::create_dir_all(&dir).unwrap();
                    std::fs::write(dir.join("failure.txt"), format!("fractured-valley commit: {commit}\nseed: {seed}\n{f:#?}\n\nreplay: cargo run --release -p fv-soak -- {}\n", { let what = f.detail.split(':').next().unwrap_or(""); if f.kind == "meta_load" || f.kind == "meta_scrap" { what.to_string() } else { format!("meta '{what}'") } })).unwrap();
                } else if seen.insert(s.clone()) {
                    // (Not a slow tick: each try would take minutes.)
                    let (small, g) = if f.kind == "slow_tick" { (sc.clone(), f.clone()) } else { shrink(&sc, &f, &Opts { threads: if f.kind == "thread_hash" { 0 } else { 1 }, ..opts }, shrink_runs) };
                    let dir = out.join("repros").join(format!("{}-{s}-seed{seed}", date()));
                    std::fs::create_dir_all(&dir).unwrap();
                    std::fs::write(dir.join("scenario.txt"), sc.to_text()).unwrap();
                    std::fs::write(dir.join("shrunk.txt"), small.to_text()).unwrap();
                    std::fs::write(dir.join("failure.txt"), format!(
                        "fractured-valley commit: {commit}\nseed: {seed} (profile {prof:?})\noriginal: {f:#?}\nshrunk: {g:#?}\n\nreplay:\n  cd spikes/rust-core && cargo run --release -p fv-soak -- run <this dir>/shrunk.txt\n  regenerate: cargo run --release -p fv-soak -- gen {seed}{}\n",
                        prof.name())).unwrap();
                    std::fs::write(dir.join("test.rs"), test_source(&format!("soak_{}", s.replace('-', "_")), &small, &g, &commit)).unwrap();
                    eprintln!("  shrunk to {} actions, {} ticks -> {}", small.actions.len(), small.ticks(), dir.display());
                }
            }
        }
        n += 1;
        seed += 1;
        std::fs::write(&ckpt, seed.to_string()).unwrap();
    }
    let hours = t0.elapsed().as_secs_f64() / 3600.0;
    println!("soak: {n} scenarios from seed {from} (next {seed}), {fails} new failures, {known_hits} known (known-failures.tsv), {hours:.3} soak-hours, commit {commit}");
    // In the runs that passed; J, and mg for the mass.
    let j = |q: i128| q as f64 / fv_body::units::Q_PER_UJ as f64 / 1e6;
    println!("reload: {reloaded} of the {passed} that passed were saved, loaded and played on the same (the rest couldn't be saved just then)");
    println!("new matter: in the runs that passed, the deepest a sleeping piece lay in matter new in its cells was {:.1} mm, and one lay over 1 mm in it for up to {} ticks running (seed {}; no bar: what the depth checks leave out)", in_new_matter.0.0 as f64 / 1e3, in_new_matter.0.1, in_new_matter.1);
    println!("slow: {over} of {n} scenes had a tick over {} s of CPU time; the dearest of each of the ten slowest:", bounds::TICK_SLOW_MS / 1000);
    print_slowest(slowest.iter().map(|(t, seed)| (t, Some(*seed))));
    println!("bodies: {} pours, {:.3} J into the soil's line; {} deaths, {:.3} J of fat, {:.3} J and {:.3} mg unplaced", spills.pours, j(spills.soaked_q), spills.died.deaths, j(spills.died.fat_q), j(spills.died.unplaced_q), spills.died.unplaced_mass as f64 / 1e3);
    writeln!(std::fs::OpenOptions::new().create(true).append(true).open(out.join("hours.tsv")).unwrap(), "{commit}\t{from}\t{seed}\t{n}\t{fails}\t{hours:.4}\t{known_hits}").unwrap();
    if fails > 0 && args.iter().any(|a| a == "--fail") { std::process::exit(1) }
}

fn date() -> String {
    std::process::Command::new("date").args(["-u", "+%Y-%m-%d"]).output().ok()
        .and_then(|o| String::from_utf8(o.stdout).ok()).map(|s| s.trim().to_string()).unwrap_or_else(|| "undated".into())
}

/// The dearest ticks, one a line.
fn print_slowest<'a>(ticks: impl Iterator<Item = (&'a SlowTick, Option<u64>)>) {
    for (t, seed) in ticks {
        println!("slow tick: {:.2} s of CPU time, {}tick {}, {}", t.ms as f64 / 1e3, seed.map_or(String::new(), |s| format!("seed {s}, ")), t.tick, t.doing);
    }
}

/// `speed [--out FILE] [--only NAME]`: the nightly speed check (see
/// `fv_soak::speed`). Limits from `ci/speed/limits.tsv`, last week's
/// ratios from `ci/speed/baseline.tsv` (both from the repo's root). One
/// line a scene to stdout, to FILE and to the run's summary. Fails on a
/// work limit passed (unless the scene is known) or a ratio twice last
/// week's; warns at 1.3 times.
fn speed_check(args: &[String]) {
    use fv_soak::speed::*;
    let root = std::env::var("FV_ROOT").unwrap_or_else(|_| "../..".into());
    let read = |f: &str| std::fs::read_to_string(format!("{root}/ci/speed/{f}")).unwrap_or_default();
    let rows = |t: String| t.lines().filter(|l| !l.starts_with('#') && !l.trim().is_empty()).map(|l| l.split('\t').map(String::from).collect::<Vec<_>>()).collect::<Vec<_>>();
    let limits = rows(read("limits.tsv"));
    let baseline = rows(read("baseline.tsv"));
    let opt = |k: &str| args.iter().position(|a| a == k).and_then(|i| args.get(i + 1)).cloned();
    let only = opt("--only");
    let commit = std::env::var("GITHUB_SHA").map(|s| s[..10.min(s.len())].to_string()).unwrap_or_else(|_| "local".into());
    let sum = fixed_sum_ms();
    println!("speed: the fixed sum takes {sum:.1} ms on this machine");
    let (mut lines, mut failed, mut notes) = (Vec::new(), false, Vec::new());
    for sc in scenes().into_iter().filter(|s| only.as_deref().map_or(true, |o| o == s.name)) {
        let l = limits.iter().find(|r| r[0] == sc.name);
        let n = |i: usize| l.and_then(|r| r.get(i)).and_then(|v| v.parse().ok()).unwrap_or(usize::MAX);
        let limit = Limit { level: n(1), held: n(2), awake: n(3) };
        let known = l.and_then(|r| r.get(4)).filter(|k| !k.is_empty() && k.as_str() != "-").cloned();
        let m = run_scene(&sc, limit, sum, 900.0);
        let line = m.tsv(&commit);
        println!("{line}");
        lines.push(line);
        if let Some(why) = &m.stopped {
            if why.starts_with("wall") { notes.push(format!("{}: stopped by the wall clock", sc.name)) }
            else if let Some(k) = &known { notes.push(format!("{}: KNOWN ({k}): {why}", sc.name)) }
            else { failed = true; notes.push(format!("{}: FAIL: {why}", sc.name)) }
        }
        // (Time is compared only where a tick takes long enough to measure.)
        if let Some(b) = baseline.iter().find(|r| r[0] == sc.name).and_then(|r| r.get(1)).and_then(|v| v.parse::<f64>().ok()).filter(|_| m.median_ms >= 0.1) {
            let x = m.ratio() / b;
            if x >= 2.0 && m.stopped.is_none() { failed = true; notes.push(format!("{}: FAIL: {x:.2} times last week's time", sc.name)) }
            else if x >= 1.3 && m.stopped.is_none() { notes.push(format!("{}: warning: {x:.2} times last week's time", sc.name)) }
        }
    }
    for n in &notes { println!("{n}") }
    let head = "commit\tscene\tticks\tlevel_most\theld_most\tfine_most\tmedian_ms\tworst_ms\tsum_ms\tratio\tstopped";
    let text = format!("{head}\n{}\n", lines.join("\n"));
    if let Some(f) = opt("--out") { std::fs::write(f, &text).expect("write the speed file") }
    if let Ok(f) = std::env::var("GITHUB_STEP_SUMMARY") {
        use std::io::Write;
        let md = format!("## Speed check\n\nfixed sum {sum:.1} ms\n\n```\n{text}```\n\n{}\n", notes.iter().map(|n| format!("- {n}")).collect::<Vec<_>>().join("\n"));
        let _ = std::fs::OpenOptions::new().append(true).open(f).and_then(|mut h| h.write_all(md.as_bytes()));
    }
    if failed { std::process::exit(1) }
}

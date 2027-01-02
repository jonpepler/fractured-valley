//! The population gates from long runs' records (`examples/long.rs` writes them): per seed and
//! across seeds, with the literature targets (`fv_kinds::Marks`, design note §6) beside each value.
//!
//! ```bash
//! cargo run --release --example gate_report -- runs/s1 runs/s2 ... [--closed runs/c1 ...] [--burn-in 5] [--out DIR]
//! ```
//!
//! Each run directory holds `rec-YYYY.csv`, `rec-meta.csv`, `cost.csv` and `status.json`. Prints
//! the report as markdown and writes `gate-report.md` and `gate-report.json` to `--out` (default:
//! the first run directory). `--closed` runs (edge closed) are reported as a group of their own.
//!
//! - Census: adults on `measure::CENSUS_DOY` (late winter) each year; density per km² of suitable
//!   habitat (great tit: pairs, half the adults).
//! - Home ranges: per animal and year, 95 % MCP and 95 % kernel over its daily fixes (at least
//!   `measure::MIN_FIXES`), adults only in the gate (tit in ha).
//! - Statistics after `--burn-in` years: `measure::Recorder::report` and `measure::SeedSweep`.
//! - Extinction (lead's ruling, 24 Dec 2026): none of a species for more than a year on end. Every shorter spell
//!   without one is listed: the valley refills only by the modelled inflow over its border (`fv_kinds::Edge`).
//! - What foxes ate, by calendar year (`E` rows), against the food gate of the same day: `fox_food`.
//! - Roe have no births in the first year (they are placed in January, and conceive in summer): an artefact of
//!   founding, named in the report. The second year must show births. Explosion: a census density above three
//!   times the gate's upper bound (no carrying capacity from the books yet).
//! - Cost: ns of wall time stepping per animal-tick, per year (`cost.csv`) and over the run
//!   (`status.json` wall time, which includes checkpoints and loading).
use fv_wildlife::measure::*;
use fv_wildlife::sim::NDIAG;
use fv_wildlife::species::{ALL, TIT_I};
use fv_wildlife::units::YEAR_D;
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::fs;
use std::io::BufRead;
use std::path::{Path, PathBuf};

const NSTAT: usize = 32;

/// One `D` row.
#[derive(Clone)]
struct DayRow { day: u32, c: [[u32; 2]; 4], fox_g: i64, prey_g: i64, before: [i64; 2], animal_ticks: u64, stats: [u32; NSTAT] }

/// One run's records, read.
struct Run {
    dir: PathBuf,
    seed: u64,
    size: i32,
    areas: Areas,
    days: Vec<DayRow>,
    ranges: Vec<HomeRange>,
    /// Per year: (game days, wall s stepping, animal-ticks) from `cost.csv`.
    cost: BTreeMap<u32, (u32, f64, u64)>,
    run_wall_s: Option<f64>,
    /// Per year and species: time budget animal-ticks (sleep, rest, forage, walk, run, alert),
    /// adult condition sum (per mille) and adult-days, from `B` rows (runs recorded since they
    /// were added; empty before).
    budget: BTreeMap<u32, [[u64; 8]; 4]>,
    /// Per calendar year: what foxes ate (mg dry, by `sim::NDIAG` class), from `E` rows.
    fox_ate: BTreeMap<u32, [i64; NDIAG]>,
    /// Grown great tits' home ranges in the breeding season alone ([`SPRING`]), by year (ha, 95 % kernel).
    spring_ha: BTreeMap<u32, Vec<f64>>,
}

/// **When great tits hold their territories, as days of the year:** April to June. The gate on their home range is a breeding territory's
/// (design note §6); a year's fixes hold their winter wandering too.
const SPRING: std::ops::Range<u32> = 90..181;
/// **When last year's young great tits count as breeders:** 30 April, before the first of the year's broods hatch. The gate is in breeding pairs,
/// and great tits breed at a year old. The census (`measure::CENSUS_DOY`, in early March) counts birds of 300 days and more (`Species::mature_d`), and
/// all but the first hatched in May are under that by then: it leaves out most of last year's, who breed that spring.
const BREEDERS_DOY: u32 = 119;

/// The spells with none of species `sp` in the valley: (first day, days).
fn absences(days: &[DayRow], sp: usize) -> Vec<(u32, u32)> {
    let mut out: Vec<(u32, u32)> = vec![];
    let mut open = false;
    for r in days {
        let none = r.c[sp][0] + r.c[sp][1] == 0;
        if none { if open { let l = out.last_mut().unwrap(); l.1 = r.day - l.0 + 1; } else { out.push((r.day, 1)); } }
        open = none;
    }
    out
}

/// **The fox food gate**, from the second year on (the first is founding). Small rodents and rabbits together at least 60 %
/// of the dry mass eaten, and one of the two groups, rabbits and hares or small rodents, the commonest food. In
/// lowland England it is often lagomorphs, not voles, that lead (Reynolds & Tapper 1995; Baker et al.), so the first
/// form, voles at least 35 %, asked for a continental fox: it was missed in both years of eight valleys (7 % and
/// 18 %), and replaced by the lead's ruling of 24 December 2026.
fn fox_food(ate: &[i64; NDIAG]) -> Option<(f64, &'static str, bool)> {
    let all: i64 = ate.iter().sum();
    if all <= 0 { return None; }
    // (`NDIAG`: plants, fruit, voles, insects, worms, carcasses of roe, hare, fox, tit, rabbits. A hare it killed is eaten
    // as a carcass, so hares found dead count too.)
    let groups = [("rabbits and hares", ate[9] + ate[6]), ("small rodents", ate[2]), ("fruit", ate[1]), ("worms", ate[4]), ("insects", ate[3]), ("roe", ate[5]), ("other", ate[0] + ate[7] + ate[8])];
    let top = groups.iter().max_by_key(|g| g.1).unwrap();
    let both = (ate[2] + ate[9]) as f64 / all as f64;
    Some((both, top.0, both >= 0.6 && (top.0 == groups[0].0 || top.0 == groups[1].0)))
}

fn json_num(t: &str, key: &str) -> Option<f64> {
    t.split(&format!("\"{key}\":")).nth(1)?.split([',', '}']).next()?.trim().parse().ok()
}

fn close_tracks(tracks: &mut BTreeMap<(u32, u32, bool), (u8, Vec<(i32, i32)>)>, ranges: &mut Vec<HomeRange>) {
    for ((year, id, adult), (sp, fixes)) in std::mem::take(tracks) {
        if fixes.len() < MIN_FIXES { continue; }
        ranges.push(HomeRange { id, sp, year, adult, fixes: fixes.len(), mcp95_km2: mcp95_area(&fixes) / CM2_PER_KM2, kde95_km2: kde95_area(&fixes) / CM2_PER_KM2 });
    }
}

fn read_run(dir: &Path) -> Result<Run, String> {
    let meta = fs::read_to_string(dir.join("rec-meta.csv")).map_err(|e| format!("{}: {e}", dir.display()))?;
    let mut areas = Areas::default();
    let (mut seed, mut size) = (0u64, 0i32);
    for l in meta.lines() {
        let f: Vec<&str> = l.split(',').collect();
        match f[0] {
            "valley_km2" => areas.valley_km2 = f[1].parse().unwrap_or(0.0),
            "habitat_km2" => for k in 0..4 { areas.habitat_km2[k] = f[k + 1].parse().unwrap_or(0.0); },
            "seed" => seed = f[1].parse().unwrap_or(0),
            "size" => size = f[1].parse().unwrap_or(0),
            _ => {}
        }
    }
    let mut files: Vec<(u32, PathBuf)> = fs::read_dir(dir).map_err(|e| e.to_string())?.flatten().filter_map(|e| {
        let n = e.file_name().into_string().ok()?;
        Some((n.strip_prefix("rec-")?.strip_suffix(".csv")?.parse().ok()?, e.path()))
    }).collect();
    files.sort();
    let mut days = vec![];
    let mut ranges = vec![];
    let mut budget: BTreeMap<u32, [[u64; 8]; 4]> = BTreeMap::new();
    let mut fox_ate: BTreeMap<u32, [i64; NDIAG]> = BTreeMap::new();
    // Tracks per (year, id, adult); closed at the end of each file (a year).
    let mut tracks: BTreeMap<(u32, u32, bool), (u8, Vec<(i32, i32)>)> = BTreeMap::new();
    let mut spring_ha: BTreeMap<u32, Vec<f64>> = BTreeMap::new();
    for (_, p) in files {
        let f = fs::File::open(&p).map_err(|e| e.to_string())?;
        let (mut year, mut doy) = (0u32, 0u32);
        let mut spring: BTreeMap<u32, Vec<(i32, i32)>> = BTreeMap::new();
        for line in std::io::BufReader::new(f).lines() {
            let line = line.map_err(|e| e.to_string())?;
            let mut it = line.split(',');
            match it.next() {
                Some("D") => {
                    let v: Vec<u64> = it.map(|x| x.parse().unwrap_or(0)).collect();
                    if v.len() < 12 + NSTAT { continue; }
                    let mut c = [[0u32; 2]; 4];
                    for k in 0..4 { c[k] = [v[1 + 2 * k] as u32, v[2 + 2 * k] as u32]; }
                    let mut stats = [0u32; NSTAT];
                    for k in 0..NSTAT { stats[k] = v[12 + k] as u32; }
                    (year, doy) = (v[0] as u32 / YEAR_D, v[0] as u32 % YEAR_D);
                    // (Runs from before 27 December 2026 lack these: 0, which is no value.)
                    let late = |k: usize| v.get(12 + NSTAT + k).map_or(0, |&g| g as i64);
                    days.push(DayRow { day: v[0] as u32, c, fox_g: late(0), prey_g: late(1), before: [v[9] as i64, v[10] as i64], animal_ticks: v[11], stats });
                }
                Some("F") => {
                    let v: Vec<i64> = it.map(|x| x.parse().unwrap_or(0)).collect();
                    if v.len() < 5 { continue; }
                    let t = tracks.entry((year, v[0] as u32, v[2] != 0)).or_insert_with(|| (v[1] as u8, vec![]));
                    t.1.push((v[3] as i32, v[4] as i32));
                    // (An `F` row is of the day whose `D` row came before it.)
                    if v[1] == TIT_I as i64 && v[2] != 0 && SPRING.contains(&doy) { spring.entry(v[0] as u32).or_default().push((v[3] as i32, v[4] as i32)); }
                }
                Some("E") => {
                    let v: Vec<i64> = it.map(|x| x.parse().unwrap_or(0)).collect();
                    if v.len() < 1 + NDIAG || v[0] == 0 { continue; }
                    // (Written at a day's start, of the day before.)
                    let e = fox_ate.entry((v[0] as u32 - 1) / YEAR_D).or_insert([0; NDIAG]);
                    for k in 0..NDIAG { e[k] += v[1 + k]; }
                }
                Some("B") => {
                    let v: Vec<u64> = it.map(|x| x.parse().unwrap_or(0)).collect();
                    if v.len() < 1 + 32 { continue; }
                    let e = budget.entry(v[0] as u32 / YEAR_D).or_insert([[0u64; 8]; 4]);
                    for sp in 0..fv_wildlife::species::N { for k in 0..8 { e[sp][k] += v[1 + sp * 8 + k]; } }
                }
                _ => {}
            }
        }
        close_tracks(&mut tracks, &mut ranges);
        for f in spring.values().filter(|f| f.len() >= MIN_FIXES) { spring_ha.entry(year).or_default().push(kde95_area(f) / CM2_PER_HA); }
    }
    let mut cost = BTreeMap::new();
    for l in fs::read_to_string(dir.join("cost.csv")).unwrap_or_default().lines() {
        let f: Vec<&str> = l.split(',').collect();
        if f.len() < 4 { continue; }
        let (a, b): (u32, u32) = (f[0].parse().unwrap_or(0), f[1].parse().unwrap_or(0));
        let e = cost.entry(a / YEAR_D).or_insert((0, 0.0, 0));
        e.0 += b - a; e.1 += f[2].parse::<f64>().unwrap_or(0.0); e.2 += f[3].parse::<u64>().unwrap_or(0);
    }
    let status = fs::read_to_string(dir.join("status.json")).unwrap_or_default();
    Ok(Run { dir: dir.to_path_buf(), seed, size, areas, days, ranges, cost, run_wall_s: json_num(&status, "run_wall_s"), budget, fox_ate, spring_ha })
}

impl Run {
    /// Year records as `measure::Recorder` keeps them: census at `CENSUS_DOY`, flux from the
    /// cumulative stats between the first rows of consecutive years.
    fn years(&self) -> Vec<YearRec> {
        let Some(last) = self.days.last() else { return vec![] };
        let mut out = vec![];
        // A year whose only row is the closing one (the run ended on its first day) is not a year.
        for y in 0..(last.day + YEAR_D - 1) / YEAR_D {
            let at = |d: u32| self.days.iter().find(|r| r.day == d);
            let first = self.days.iter().find(|r| r.day / YEAR_D == y);
            let next = self.days.iter().find(|r| r.day / YEAR_D > y).or_else(|| self.days.iter().rev().find(|r| r.day / YEAR_D == y));
            let mut yr = YearRec { year: y, ..Default::default() };
            if let Some(c) = at(y * YEAR_D + CENSUS_DOY) {
                yr.census = Some([c.c[0][1], c.c[1][1], c.c[2][1], c.c[3][1]]);
                yr.fox_g = c.fox_g as f64; yr.prey_g = c.prey_g as f64; yr.fox_before_g = c.before[0] as f64; yr.prey_before_g = c.before[1] as f64;
            }
            if let (Some(a), Some(b)) = (first, next) {
                let d = |k: usize| b.stats[k] - a.stats[k];
                for sp in 0..fv_wildlife::species::N {
                    yr.births[sp] = d(sp);
                    for c in 0..4 { yr.deaths[sp][c] = d(4 + sp * 4 + c); }
                    yr.arrived[sp] = d(20 + sp); yr.left[sp] = d(24 + sp);
                }
            }
            out.push(yr);
        }
        out
    }
    fn recorder(&self, burn_in: usize) -> Recorder {
        let mut r = Recorder::from_records(self.areas, self.years(), self.ranges.clone());
        r.burn_in = burn_in;
        if !self.days.is_empty() { r.longest_absence = Some(std::array::from_fn(|sp| absences(&self.days, sp).iter().map(|s| s.1).max().unwrap_or(0))); }
        r
    }
}

fn f(v: Option<f64>) -> String {
    match v { None => "–".into(), Some(v) => { let a = v.abs(); if a == 0.0 { "0".into() } else if a >= 100.0 { format!("{v:.0}") } else if a >= 1.0 { format!("{v:.2}") } else { format!("{v:.3}") } } }
}
fn q(v: Option<(f64, f64, f64)>) -> String { v.map_or("–".into(), |q| format!("{} ({}–{})", f(Some(q.1)), f(Some(q.0)), f(Some(q.2)))) }
fn jf(v: Option<f64>) -> String { v.filter(|x| x.is_finite()).map_or("null".into(), |x| format!("{x}")) }
fn jq(v: Option<(f64, f64, f64)>) -> String { v.map_or("null".into(), |q| format!("[{}, {}, {}]", q.0, q.1, q.2)) }

/// Per-year detail for one run: (markdown, json).
fn run_detail(run: &Run, burn_in: usize) -> (String, String) {
    let mut md = String::new();
    let mut js = String::new();
    let years = run.years();
    let _ = writeln!(md, "#### Seed {} by year ({}, {}×{} tiles, burn-in {} years)\n", run.seed, run.dir.display(), run.size, run.size, burn_in);
    let _ = writeln!(md, "| Species | Year | Census adults | Density /km² habitat (gate) | Mean daily count | HR kernel 95 % median (IQR) (gate) | HR MCP 95 % median (IQR) | n HR | Births | Deaths hunger/age/killed | Arrived / left |");
    let _ = writeln!(md, "|---|---|---|---|---|---|---|---|---|---|---|");
    let mut jspecies = vec![];
    for sp in 0..fv_wildlife::species::N as u8 {
        let k = sp as usize;
        let g = gate(k as u8);
        let (per, scale, unit) = if sp == TIT_I { (0.5, CM2_PER_HA / CM2_PER_KM2, "ha") } else { (1.0, 1.0, "km²") };
        let hab = run.areas.habitat_km2[k].max(1e-12);
        let mut jy = vec![];
        for yr in &years {
            let y = yr.year;
            let census = yr.census.map(|c| c[k] as f64);
            let dens = census.map(|n| n * per / hab);
            let dd: Vec<f64> = run.days.iter().filter(|r| r.day / YEAR_D == y).map(|r| (r.c[k][0] + r.c[k][1]) as f64).collect();
            let hr: Vec<&HomeRange> = run.ranges.iter().filter(|r| r.sp == sp && r.adult && r.year == y).collect();
            let kde: Vec<f64> = hr.iter().map(|r| r.kde95_km2 / scale).collect();
            let mcp: Vec<f64> = hr.iter().map(|r| r.mcp95_km2 / scale).collect();
            let (qk, qm) = (quartiles(&kde), quartiles(&mcp));
            let tag = if (y as usize) < burn_in { " (burn-in)" } else { "" };
            let _ = writeln!(md, "| {} | {}{} | {} | {} ({}–{}) | {} | {} {unit} ({}–{}) | {} | {} | {} | {}/{}/{} | {} / {} |",
                ALL[k].name, y + 1, tag, f(census), f(dens), g.density.0, g.density.1, f(mean(&dd)), q(qk), g.home_range.0, g.home_range.1, q(qm), kde.len(),
                yr.births[k], yr.deaths[k][0], yr.deaths[k][1], yr.deaths[k][2], yr.arrived[k], yr.left[k]);
            jy.push(format!("{{\"year\": {}, \"burn_in\": {}, \"census\": {}, \"density_hab\": {}, \"mean_daily\": {}, \"hr_kde\": {}, \"hr_mcp\": {}, \"hr_n\": {}, \"births\": {}, \"deaths\": [{}, {}, {}, {}], \"arrived\": {}, \"left\": {}}}",
                y + 1, (y as usize) < burn_in, jf(census), jf(dens), jf(mean(&dd)), jq(qk), jq(qm), kde.len(), yr.births[k], yr.deaths[k][0], yr.deaths[k][1], yr.deaths[k][2], yr.deaths[k][3], yr.arrived[k], yr.left[k]));
        }
        // Extinction and explosion.
        let census: Vec<f64> = years.iter().filter_map(|y| y.census.map(|c| c[k] as f64)).collect();
        let last = run.days.last().map(|r| r.c[k][0] + r.c[k][1]);
        let gone = absences(&run.days, k);
        let extinct = gone.iter().any(|s| s.1 > YEAR_D);
        let max_dens = census.iter().cloned().fold(f64::NAN, f64::max) * per / hab;
        let explosion = max_dens.is_finite() && max_dens > 3.0 * g.density.1;
        jspecies.push(format!("{{\"species\": \"{}\", \"unit_hr\": \"{unit}\", \"gate_density\": [{}, {}], \"gate_hr\": [{}, {}], \"extinct\": {extinct}, \"absent\": [{}], \"explosion\": {explosion}, \"max_census_density\": {}, \"last_count\": {}, \"years\": [{}]}}",
            ALL[k].name, g.density.0, g.density.1, g.home_range.0, g.home_range.1, gone.iter().map(|s| format!("[{}, {}]", s.0, s.1)).collect::<Vec<_>>().join(", "), jf(Some(max_dens)), last.map_or("null".into(), |v| v.to_string()), jy.join(", ")));
    }
    let _ = writeln!(md, "\n| Species | Extinct (none for over a year) | Spells with none (from day, days) | Explosion (census density > 3× gate top) | Max census density | Last day's count |\n|---|---|---|---|---|---|");
    for sp in 0..fv_wildlife::species::N {
        let census: Vec<f64> = years.iter().filter_map(|y| y.census.map(|c| c[sp] as f64)).collect();
        let last = run.days.last().map(|r| r.c[sp][0] + r.c[sp][1]);
        let gone = absences(&run.days, sp);
        let per = if sp == TIT_I as usize { 0.5 } else { 1.0 };
        let mx = census.iter().cloned().fold(f64::NAN, f64::max) * per / run.areas.habitat_km2[sp].max(1e-12);
        let _ = writeln!(md, "| {} | {} | {} | {} | {} | {} |", ALL[sp].name,
            if gone.iter().any(|s| s.1 > YEAR_D) { "**yes**" } else { "no" },
            if gone.is_empty() { "–".into() } else { gone.iter().map(|s| format!("{}, {}", s.0, s.1)).collect::<Vec<_>>().join("; ") },
            if mx.is_finite() && mx > 3.0 * gate(sp as u8).density.1 { "**yes**" } else { "no" }, f(Some(mx).filter(|v| v.is_finite())), last.map_or("–".into(), |v| v.to_string()));
    }
    let _ = writeln!(md, "\nA valley that has lost a species refills only by the modelled inflow over its border (`fv_kinds::Edge`: about 2.3 young foxes a year, September to February, two males to a female).");
    if let Some(y1) = years.first() { let _ = writeln!(md, "Roe births in year 1: {} (none are expected: the founders are placed in January and conceive in summer). Year 2: {}.", y1.births[0], years.get(1).map_or("–".into(), |y| y.births[0].to_string())); }
    if !run.fox_ate.is_empty() {
        let _ = writeln!(md, "\n| Foxes' food | kg dry | Voles % | Rabbits % | Hares % | Fruit % | Worms % | Roe % | Rodents + rabbits (gate: 60 % or more) | Commonest (gate: rabbits and hares, or small rodents) | Gate |\n|---|---|---|---|---|---|---|---|---|---|---|");
        for (y, e) in &run.fox_ate {
            let Some((both, top, ok)) = fox_food(e) else { let _ = writeln!(md, "| year {} | 0 | – | – | – | – | – | – | – | – | – |", y + 1); continue };
            let all: i64 = e.iter().sum();
            let pc = |k: usize| format!("{:.0}", e[k] as f64 * 100.0 / all as f64);
            let _ = writeln!(md, "| year {} | {:.0} | {} | {} | {} | {} | {} | {} | {:.0} % | {top} | {} |", y + 1, all as f64 / 1e6, pc(2), pc(9), pc(6), pc(1), pc(4), pc(5), both * 100.0, if *y == 0 { "founding" } else if ok { "pass" } else { "**fail**" });
        }
    }
    // What two gates compare, shown another way too (never gated).
    let _ = writeln!(md, "\nShown beside the gates, not gated: great tits' pairs per km² of wood and scrub as the census counts them (300 days old and more in early March), as all alive that day, and as grown on 30 April, when last year's young are; their home range from April to June alone, the season of the gate's breeding territory ({}–{} ha); and foxes' weight against their prey's at each census ({:.4}–{:.4}).\n", gate(TIT_I).home_range.0, gate(TIT_I).home_range.1, FOX_PREY_RATIO / 3., FOX_PREY_RATIO * 3.);
    let _ = writeln!(md, "| Year | Tit pairs /km², census | all alive that day | grown on 30 April | Tit range, April to June, ha | n | Foxes, kg | Prey, kg | Foxes / prey |\n|---|---|---|---|---|---|---|---|---|");
    for yr in &years {
        let row = |doy: u32| run.days.iter().find(|r| r.day == yr.year * YEAR_D + doy);
        let per_km2 = |n: u32| Some(n as f64 / 2. / run.areas.habitat_km2[TIT_I as usize].max(1e-12));
        let (census, spring) = (row(CENSUS_DOY), row(BREEDERS_DOY));
        let ha = run.spring_ha.get(&yr.year).cloned().unwrap_or_default();
        let of = |r: Option<&DayRow>, all: bool| f(r.and_then(|r| { let c = r.c[TIT_I as usize]; per_km2(c[1] + if all { c[0] } else { 0 }) }));
        // (No prey weighed: no census yet that year, or records older than the sum.)
        let kg = |g: f64, places: usize| if yr.prey_g > 0. { format!("{:.places$}", g / 1000.) } else { "–".into() };
        let _ = writeln!(md, "| {} | {} | {} | {} | {} | {} | {} | {} | {} |", yr.year + 1, of(census, false), of(census, true), of(spring, false), q(quartiles(&ha)), ha.len(),
            kg(yr.fox_g, 1), kg(yr.prey_g, 0), f(Some(yr.fox_g / yr.prey_g).filter(|x| x.is_finite())));
    }
    // Time budgets and condition (from B rows, when recorded).
    if !run.budget.is_empty() {
        let _ = writeln!(md, "\n| Species | Year | Asleep % | Resting % | Foraging % | Walking % | Fleeing or chasing % | Alert % | Mean adult condition ‰ |\n|---|---|---|---|---|---|---|---|---|");
        for (y, b) in &run.budget {
            for sp in 0..fv_wildlife::species::N {
                let t: u64 = b[sp][..6].iter().sum();
                if t == 0 { continue; }
                let pc = |k: usize| format!("{:.1}", b[sp][k] as f64 * 100.0 / t as f64);
                let cond = if b[sp][7] > 0 { format!("{:.0}", b[sp][6] as f64 / b[sp][7] as f64) } else { "–".into() };
                let _ = writeln!(md, "| {} | {} | {} | {} | {} | {} | {} | {} | {} |", ALL[sp].name, y + 1, pc(0), pc(1), pc(2), pc(3), pc(4), pc(5), cond);
            }
        }
    }
    // Cost.
    let _ = writeln!(md, "\n| Cost | Game days | Wall s stepping | Animal-ticks | ns / animal-tick |\n|---|---|---|---|---|");
    let mut jc = vec![];
    for (y, (d, s, at)) in &run.cost {
        let ns = if *at > 0 { Some(s * 1e9 / *at as f64) } else { None };
        let _ = writeln!(md, "| year {} | {} | {:.0} | {} | {} |", y + 1, d, s, at, f(ns));
        jc.push(format!("{{\"year\": {}, \"days\": {d}, \"step_s\": {s}, \"animal_ticks\": {at}, \"ns_per_animal_tick\": {}}}", y + 1, jf(ns)));
    }
    let total_at = run.days.last().map_or(0, |r| r.animal_ticks);
    let whole = run.run_wall_s.filter(|_| total_at > 0).map(|w| w * 1e9 / total_at as f64);
    let _ = writeln!(md, "| whole run (status.json, with checkpoints) | {} | {} | {} | {} |", run.days.last().map_or(0, |r| r.day), f(run.run_wall_s), total_at, f(whole));
    let _ = writeln!(js, "{{\"seed\": {}, \"dir\": \"{}\", \"size\": {}, \"valley_km2\": {}, \"habitat_km2\": [{}, {}, {}, {}], \"days\": {}, \"species\": [{}], \"cost\": {{\"years\": [{}], \"run_wall_s\": {}, \"animal_ticks\": {total_at}, \"ns_per_animal_tick\": {}}}}}",
        run.seed, run.dir.display().to_string().replace('\\', "/").replace('"', "'"), run.size, run.areas.valley_km2, run.areas.habitat_km2[0], run.areas.habitat_km2[1], run.areas.habitat_km2[2], run.areas.habitat_km2[3],
        run.days.last().map_or(0, |r| r.day), jspecies.join(", "), jc.join(", "), jf(run.run_wall_s), jf(whole));
    (md, js.trim_end().to_string())
}

fn gate_json(r: &GateReport) -> String {
    let sp: Vec<String> = r.species.iter().map(|s| {
        let checks: Vec<String> = s.checks.iter().map(|c| format!("{{\"check\": \"{}\", \"value\": {}, \"gate\": \"{}\", \"result\": \"{}\"}}", c.name, jf(c.value), c.limit, match c.verdict { Verdict::Pass => "pass", Verdict::Fail => "fail", Verdict::NA => "n/a" })).collect();
        format!("{{\"species\": \"{}\", \"census\": {:?}, \"density_hab\": {}, \"density_valley\": {}, \"hr_kde\": {}, \"hr_mcp\": {}, \"hr_n\": {}, \"hr_unit\": \"{}\", \"cv\": {}, \"trend\": {}, \"dd_slope\": {}, \"passed\": {}, \"checks\": [{}]}}",
            s.name, s.census, jf(s.density_hab), jf(s.density_valley), jq(s.hr_kde), jq(s.hr_mcp), s.hr_n, s.hr_unit, jf(s.stats.cv), jf(s.stats.trend), jf(s.stats.dd.map(|d| d.slope)), s.passed(), checks.join(", "))
    }).collect();
    format!("{{\"seed\": {}, \"years\": {}, \"species\": [{}]}}", r.seed, r.years, sp.join(", "))
}

fn sweep_json(s: &SeedSweep) -> String {
    let sp: Vec<String> = s.species.iter().map(|x| format!("{{\"species\": \"{}\", \"seeds_passed\": {}, \"seeds\": {}, \"mean_ratio\": {}, \"dd_slope\": {}, \"dd_ci95\": {}, \"pass\": {}}}",
        x.name, x.seeds_passed, x.seeds, jf(x.mean_ratio), jf(x.dd.map(|d| d.slope)), x.dd.map_or("null".into(), |d| format!("[{}, {}]", d.ci95.0, d.ci95.1)), x.pass)).collect();
    format!("{{\"required\": {}, \"species\": [{}]}}", SeedSweep::required(s.reports.len().max(1)), sp.join(", "))
}

/// A group of runs: markdown and json.
fn group(title: &str, dirs: &[PathBuf], burn_in: usize) -> (String, String) {
    let mut md = format!("## {title}\n\n");
    let mut reports = vec![];
    let (mut jruns, mut jgates) = (vec![], vec![]);
    let mut details = String::new();
    for d in dirs {
        match read_run(d) {
            Ok(run) => {
                let r = run.recorder(burn_in).report(run.seed, None);
                let _ = writeln!(md, "{}", r.markdown());
                let (dm, dj) = run_detail(&run, burn_in);
                let _ = writeln!(details, "{dm}");
                jruns.push(dj); jgates.push(gate_json(&r));
                reports.push(r);
            }
            Err(e) => { let _ = writeln!(md, "{}: could not read ({e})\n", d.display()); }
        }
    }
    let _ = writeln!(md, "Gates (design note §6): density per km² of suitable habitat (tit: pairs) roe {}–{}, hare {}–{}, fox {}–{}, tit {}–{}; 95 % kernel home range roe {}–{} km², hare {}–{} km², fox {}–{} km², tit {}–{} ha.\n",
        gate(0).density.0, gate(0).density.1, gate(1).density.0, gate(1).density.1, gate(2).density.0, gate(2).density.1, gate(3).density.0, gate(3).density.1,
        gate(0).home_range.0, gate(0).home_range.1, gate(1).home_range.0, gate(1).home_range.1, gate(2).home_range.0, gate(2).home_range.1, gate(3).home_range.0, gate(3).home_range.1);
    let sweep = SeedSweep::new(reports);
    let _ = writeln!(md, "{}\n{}", sweep.markdown(), details);
    let js = format!("{{\"title\": \"{title}\", \"burn_in_years\": {burn_in}, \"sweep\": {}, \"gates\": [{}], \"runs\": [{}]}}", sweep_json(&sweep), jgates.join(", "), jruns.join(", "));
    (md, js)
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (mut open, mut closed, mut out, mut burn_in) = (vec![], vec![], None, BURN_IN_YEARS);
    let mut in_closed = false;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--closed" => in_closed = true,
            "--burn-in" => { i += 1; burn_in = args.get(i).and_then(|v| v.parse().ok()).expect("--burn-in <years>"); }
            "--out" => { i += 1; out = Some(PathBuf::from(args.get(i).expect("--out <dir>"))); }
            a => if in_closed { closed.push(PathBuf::from(a)) } else { open.push(PathBuf::from(a)) },
        }
        i += 1;
    }
    if open.is_empty() && closed.is_empty() { eprintln!("usage: gate_report <run dir>... [--closed <run dir>...] [--burn-in <years>] [--out <dir>]"); std::process::exit(2); }
    let mut md = String::from("# Population gates\n\n");
    let mut js = vec![];
    if !open.is_empty() { let (m, j) = group("Open edge", &open, burn_in); md += &m; js.push(j); }
    if !closed.is_empty() { let (m, j) = group("Closed edge", &closed, burn_in); md += &m; js.push(j); }
    print!("{md}");
    let out = out.unwrap_or_else(|| open.first().or(closed.first()).unwrap().clone());
    let _ = fs::create_dir_all(&out);
    fs::write(out.join("gate-report.md"), &md).expect("write gate-report.md");
    fs::write(out.join("gate-report.json"), format!("{{\"groups\": [{}]}}\n", js.join(", "))).expect("write gate-report.json");
    eprintln!("wrote {}/gate-report.{{md,json}}", out.display());
}

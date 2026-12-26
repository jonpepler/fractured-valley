//! A demography report for stand-in world runs with births (note 06): from each run directory's
//! latest checkpoint, its vital records (`ext3.births`, `ext3.deaths`) and the living. Several
//! directories (seeds) are pooled, and each also gets its own line.
//! 1. Person-years, births, deaths, crude death and birth rates (per 1,000 a year), natural growth
//!    (% a year), births blocked for want of a slot, alive at the end.
//! 2. Infant and under-5 mortality (deaths under 1 and under 5 years / births with full follow-up).
//! 3. A period life table (0, 1-4, 5-9, ..., 75-79, 80+): e0, l15, e15, e45; and e0, e15 with
//!    hunger's deaths taken out (cause-deleted).
//! 4. Deaths per 1,000 a year by age band and cause.
//! 5. Cause shares: overall, under 15, 15-59 (ill_other and the illness total marked).
//! 6. Births a woman-year by 5-year band 15-49, and the TFR.
//! Each person counts from max(born, window start) to min(death day or the checkpoint day, window
//! end). A dead person's birth day is the death's day less its age; a living one's is `ext3.born`.
//! Sex is the engine's rule (`hash(seed, uid, 0, 0x5e8)` even: female), checked against the
//! living's `ext3.female`.
//! `cargo run --release --example wild_vitals -- DIR [DIR...] [--from DAY] [--to DAY] [--csv]`
use fv_mind_lab::long::harness::checkpoints;
use fv_mind_lab::rng::hash;
use fv_mind_lab::wild::save::load_owned;
use fv_mind_lab::wild::world::Cause;
use std::collections::HashMap;

const Y: f64 = 365.0;
const NC: usize = Cause::N;
/// The life table's bands (years): 0, 1-4, 5-9, ..., 75-79, 80+ (open).
const LT: [i32; 18] = [0, 1, 5, 10, 15, 20, 25, 30, 35, 40, 45, 50, 55, 60, 65, 70, 75, 80];
/// The cause table's bands (years): 0, 1-2, 3-7, 8-11, 12-14, 15-29, 30-44, 45-59, 60-69, 70-79, 80+.
const CB: [i32; 11] = [0, 1, 3, 8, 12, 15, 30, 45, 60, 70, 80];
const CB_NAME: [&str; 11] = ["0", "1-2", "3-7", "8-11", "12-14", "15-29", "30-44", "45-59", "60-69", "70-79", "80+"];
/// Fertility bands: 15-19 ... 45-49.
const FB: usize = 7;
/// Illness codes (ill_water .. ill_other) and ill_other.
// (Illness is the causes from `IllWater` to `IllOther`, `wild::world::Cause::ix`.)
const ILL: std::ops::RangeInclusive<usize> = 8..=12;
const ILL_OTHER: usize = 12;
const _: () = assert!(ILL_OTHER == 12 && fv_mind_lab::wild::world::Cause::N == 15);

/// The band (index into `edges`, years) of an age in days; the last band is open.
fn band(edges: &[i32], age_d: i64) -> usize { let a = age_d.max(0); edges.iter().rposition(|&e| a >= e as i64 * 365).unwrap_or(0) }

/// Add a person's days in [b, e) (world days) to `py` by age band (born at `born`).
fn expose(py: &mut [f64], edges: &[i32], born: i64, b: i64, e: i64) {
    if e <= b { return; }
    for k in 0..edges.len() {
        let lo = born + edges[k] as i64 * 365;
        let hi = if k + 1 < edges.len() { born + edges[k + 1] as i64 * 365 } else { i64::MAX };
        let (s, t) = (b.max(lo), e.min(hi));
        if t > s { py[k] += (t - s) as f64 / Y; }
    }
}

/// Counts that add over runs.
#[derive(Clone, Default)]
struct Acc {
    /// `emig24`: people who left in the window (not deaths).
    left: u64,
    runs: usize,
    py: f64, births: u64, deaths: u64, blocked: i64, blocked_exact: bool, alive_end: u64,
    /// Infants and under-5s: (births followed, deaths under the age).
    imr: (u64, u64), u5: (u64, u64),
    lt_py: Vec<f64>, lt_d: Vec<f64>,
    /// Life-table deaths of hunger (for the table without them).
    lt_hunger: Vec<f64>,
    cb_py: Vec<f64>, cb_d: Vec<Vec<u64>>,
    /// Deaths by cause: all, under 15, 15-59.
    by_cause: [Vec<u64>; 3],
    w_py: Vec<f64>, w_b: Vec<u64>,
    /// Births to mothers outside 15-49, or of unknown age.
    b_outside: u64,
    sex_mismatch: u64, unlogged: u64, wanderers_end: u64,
}
impl Acc {
    fn new() -> Acc {
        Acc { blocked_exact: true, lt_py: vec![0.0; LT.len()], lt_d: vec![0.0; LT.len()], lt_hunger: vec![0.0; LT.len()], cb_py: vec![0.0; CB.len()], cb_d: vec![vec![0; NC]; CB.len()],
            by_cause: [vec![0; NC], vec![0; NC], vec![0; NC]], w_py: vec![0.0; FB], w_b: vec![0; FB], ..Default::default() }
    }
    fn add(&mut self, o: &Acc) {
        self.runs += o.runs; self.py += o.py; self.births += o.births; self.deaths += o.deaths; self.blocked += o.blocked; self.blocked_exact &= o.blocked_exact;
        self.alive_end += o.alive_end; self.imr.0 += o.imr.0; self.imr.1 += o.imr.1; self.u5.0 += o.u5.0; self.u5.1 += o.u5.1;
        for k in 0..LT.len() { self.lt_py[k] += o.lt_py[k]; self.lt_d[k] += o.lt_d[k]; self.lt_hunger[k] += o.lt_hunger[k]; }
        for k in 0..CB.len() { self.cb_py[k] += o.cb_py[k]; for c in 0..NC { self.cb_d[k][c] += o.cb_d[k][c]; } }
        for j in 0..3 { for c in 0..NC { self.by_cause[j][c] += o.by_cause[j][c]; } }
        for k in 0..FB { self.w_py[k] += o.w_py[k]; self.w_b[k] += o.w_b[k]; }
        self.b_outside += o.b_outside; self.sex_mismatch += o.sex_mismatch; self.unlogged += o.unlogged; self.wanderers_end += o.wanderers_end; self.left += o.left;
    }
}

/// One person: birth day, end day (death or the checkpoint), cause of death, female.
struct Person { born: i64, end: i64, cause: Option<usize>, female: bool }

/// Read a run directory: the window it covers, and its counts.
fn read_run(dir: &str, from: u32, to: u32) -> Result<(u32, u32, u64, Acc), String> {
    let cks = checkpoints(std::path::Path::new(dir));
    let Some((_, last)) = cks.first() else { return Err(format!("{dir}: no checkpoints")) };
    let bytes = std::fs::read(last).map_err(|e| format!("{}: {e}", last.display()))?;
    let s = load_owned(bytes).map_err(|e| format!("{}: {e}", last.display()))?.sim;
    if !s.w.sw.births { return Err(format!("{dir}: its mode has no births (no vital records)")); }
    let (w, x) = (&s.w, &s.w.ext3);
    let day = w.day();
    let (w0, w1) = (from as i64, (to.min(day)) as i64);
    if w1 < w0 { return Err(format!("{dir}: the window {from}..{to} is past its checkpoint (day {day})")); }
    let mut a = Acc::new(); a.runs = 1;
    let female_of = |uid: u32| hash(w.seed, uid as u64, 0, 0x5e8) % 2 == 0;

    // Everyone, by number: the dead from the log, then the living (and any dead not yet logged).
    let mut people: HashMap<u32, Person> = HashMap::new();
    for d in &x.deaths {
        people.insert(d.uid, Person { born: d.day as i64 - d.age as i64, end: d.day as i64, cause: Some(d.cause as usize), female: female_of(d.uid) });
    }
    for (i, b) in w.bodies.iter().enumerate() {
        if b.alive {
            let f = female_of(x.uid[i]);
            if f != x.female[i] { a.sex_mismatch += 1; }
            people.insert(x.uid[i], Person { born: x.born[i] as i64, end: day as i64, cause: None, female: x.female[i] });
            if w1 == day as i64 { a.alive_end += 1; if b.wanderer { a.wanderers_end += 1; } }
        } else if let (Some((d, c)), false) = (b.died, x.logged[i]) {
            a.unlogged += 1;
            people.insert(x.uid[i], Person { born: x.born[i] as i64, end: d as i64, cause: Some(c.ix()), female: x.female[i] });
        }
    }
    // (With a window ending before the checkpoint: alive at its end.)
    if w1 < day as i64 { a.alive_end = people.values().filter(|p| p.born <= w1 && p.end > w1).count() as u64; }
    // Check the births' days against the people's.
    for r in &x.births {
        if let Some(p) = people.get(&r.uid) { if p.born != r.day as i64 { eprintln!("{dir}: uid {} born day {} in births, {} from its record", r.uid, r.day, p.born); } }
        else { eprintln!("{dir}: uid {} born day {} is neither alive nor dead (left? not counted)", r.uid, r.day); }
    }
    // (`emig24`: one who left ends at the day they left: person-years stop there, with no death.)
    for r in &w.d24.left {
        people.insert(r.uid, Person { born: r.day as i64 - r.age as i64, end: r.day as i64, cause: None, female: female_of(r.uid) });
        if (r.day as i64) >= w0 && (r.day as i64) <= w1 { a.left += 1; }
    }

    for p in people.values() {
        let (b, e) = (p.born.max(w0), p.end.min(w1));
        if e > b { a.py += (e - b) as f64 / Y; }
        expose(&mut a.lt_py, &LT, p.born, b, e);
        expose(&mut a.cb_py, &CB, p.born, b, e);
        if p.female {
            let mut f = [0.0; 10];
            expose(&mut f, &[0, 15, 20, 25, 30, 35, 40, 45, 50, 1000], p.born, b, e);
            for k in 0..FB { a.w_py[k] += f[k + 1]; }
        }
        if let Some(c) = p.cause {
            if p.end >= w0 && p.end <= w1 {
                let age = p.end - p.born;
                a.deaths += 1;
                a.lt_d[band(&LT, age)] += 1.0;
                if c == Cause::Hunger.ix() { a.lt_hunger[band(&LT, age)] += 1.0; }
                a.cb_d[band(&CB, age)][c] += 1;
                a.by_cause[0][c] += 1;
                if age < 15 * 365 { a.by_cause[1][c] += 1; } else if age < 60 * 365 { a.by_cause[2][c] += 1; }
            }
        }
        // Cohort measures: births in the window with a full year (five) of follow-up.
        if p.born >= w0 && p.born <= w1 && p.born > 0 {
            let died_by = |n: i64| p.cause.is_some() && p.end - p.born < n * 365;
            if p.born + 365 <= w1 { a.imr.0 += 1; if died_by(1) { a.imr.1 += 1; } }
            if p.born + 5 * 365 <= w1 { a.u5.0 += 1; if died_by(5) { a.u5.1 += 1; } }
        }
    }
    // Births in the window, by the mother's age.
    for r in &x.births {
        let d = r.day as i64;
        if d < w0 || d > w1 { continue; }
        a.births += 1;
        match people.get(&r.mother).map(|m| d - m.born) {
            Some(age) if (15 * 365..50 * 365).contains(&age) => a.w_b[(age / 365 - 15) as usize / 5] += 1,
            _ => a.b_outside += 1,
        }
    }
    // Births blocked: the end's count less the count at the window's start, where a checkpoint
    // there says it (day 0: none yet); otherwise the end's count.
    a.blocked = x.blocked as i64;
    if w0 > 0 {
        match cks.iter().find(|(d, _)| *d as i64 == w0) {
            Some((_, p)) => match std::fs::read(p).ok().and_then(|b| load_owned(b).ok()) {
                Some(l) => a.blocked -= l.sim.w.ext3.blocked as i64,
                None => a.blocked_exact = false,
            },
            None => a.blocked_exact = false,
        }
    }
    if w1 < day as i64 { a.blocked_exact = false; }
    Ok((w0 as u32, w1 as u32, w.seed, a))
}

fn per(n: f64, d: f64) -> f64 { if d > 0.0 { n / d } else { f64::NAN } }

/// The life table: per band, (age, m, q, l, L), and e.
struct Life { rows: Vec<(i32, f64, f64, f64, f64)>, e: Vec<f64> }
fn life(a: &Acc) -> Life { life_of(a, &a.lt_d) }
/// The life table without hunger's deaths (cause-deleted, the same person-years): what e0 would
/// be if the stand-in world's hunger (the base arm's, not decision 24's) killed no one.
fn life_no_hunger(a: &Acc) -> Life { let d: Vec<f64> = a.lt_d.iter().zip(&a.lt_hunger).map(|(d, h)| d - h).collect(); life_of(a, &d) }
fn life_of(a: &Acc, deaths: &[f64]) -> Life {
    let k = LT.len();
    let mut rows = vec![]; let mut l = 1.0;
    for i in 0..k {
        let m = per(deaths[i], a.lt_py[i]);
        let m0 = if m.is_nan() { 0.0 } else { m };
        let (q, big_l) = if i + 1 < k {
            let n = (LT[i + 1] - LT[i]) as f64;
            let ax = if i == 0 { 0.3 } else { n / 2.0 };
            let q = (n * m0 / (1.0 + (n - ax) * m0)).min(1.0);
            let d = l * q;
            (q, n * (l - d) + ax * d)
        } else {
            // (The open band: everyone dies; L = l / m, or 5 years a head with no deaths seen.)
            (1.0, if m0 > 0.0 { l / m0 } else { 5.0 * l })
        };
        rows.push((LT[i], m, q, l, big_l));
        l *= 1.0 - q;
    }
    let mut e = vec![0.0; k]; let mut t = 0.0;
    for i in (0..k).rev() { t += rows[i].4; e[i] = if rows[i].3 > 0.0 { t / rows[i].3 } else { f64::NAN }; }
    Life { rows, e }
}
fn lt_at(lf: &Life, age: i32) -> (f64, f64) { let i = LT.iter().position(|&x| x == age).unwrap(); (lf.rows[i].3, lf.e[i]) }

fn f1(x: f64) -> String { if x.is_nan() { "-".into() } else { format!("{x:.1}") } }
fn f2(x: f64) -> String { if x.is_nan() { "-".into() } else { format!("{x:.2}") } }
fn f3(x: f64) -> String { if x.is_nan() { "-".into() } else { format!("{x:.3}") } }
fn pct(n: u64, d: u64) -> String { if d == 0 { "-".into() } else { format!("{:.1}%", 100.0 * n as f64 / d as f64) } }

/// The headline numbers: (label, value) for the summary lines and the csv.
fn headline(a: &Acc) -> Vec<(&'static str, String)> {
    let lf = life(a);
    let tfr = 5.0 * (0..FB).map(|k| per(a.w_b[k] as f64, a.w_py[k])).filter(|x| !x.is_nan()).sum::<f64>();
    let (l15, e15) = lt_at(&lf, 15); let (_, e45) = lt_at(&lf, 45);
    let mut v = vec![
        ("py", f1(a.py)), ("births", a.births.to_string()), ("deaths", a.deaths.to_string()),
        ("cbr", f1(1000.0 * per(a.births as f64, a.py))), ("cdr", f1(1000.0 * per(a.deaths as f64, a.py))),
        ("growth_pct", f2(100.0 * per(a.births as f64 - a.deaths as f64, a.py))),
        ("blocked", format!("{}{}", a.blocked, if a.blocked_exact { "" } else { "*" })), ("alive_end", a.alive_end.to_string()),
        ("imr", f1(1000.0 * per(a.imr.1 as f64, a.imr.0 as f64))), ("imr_n", a.imr.0.to_string()),
        ("u5mr", f1(1000.0 * per(a.u5.1 as f64, a.u5.0 as f64))), ("u5_n", a.u5.0.to_string()),
        ("e0", f1(lf.e[0])), ("l15", f3(l15)), ("e15", f1(e15)), ("e45", f1(e45)), ("tfr", f2(tfr)),
        ("e0_no_hunger", f1(life_no_hunger(a).e[0])), ("e15_no_hunger", f1(lt_at(&life_no_hunger(a), 15).1)),
    ];
    for c in Cause::ALL { v.push((c.name(), a.by_cause[0][c.ix()].to_string())); }
    v
}

fn report(label: &str, a: &Acc) {
    let lf = life(a);
    println!("\n=== {label} ({} run{}) ===", a.runs, if a.runs == 1 { "" } else { "s" });
    // 1.
    let h = headline(a); let g = |k: &str| h.iter().find(|x| x.0 == k).unwrap().1.clone();
    println!("1. person-years {}  births {}  deaths {}  CBR {} /1000  CDR {} /1000  natural growth {} %/yr  births blocked {}  alive at end {}",
        g("py"), g("births"), g("deaths"), g("cbr"), g("cdr"), g("growth_pct"), g("blocked"), g("alive_end"));
    if a.blocked > 0 { println!("!!! BIRTHS BLOCKED: {} births refused for want of a free person slot: these numbers sat on the slot cap (cap<N>) !!!", a.blocked); }
    if a.left > 0 || a.runs > 0 { println!("   left (emig24, not deaths) {}  growth with them {:.2} %/yr", a.left, if a.py > 0.0 { (a.births as f64 - a.deaths as f64 - a.left as f64) / a.py * 100.0 } else { 0.0 }); }
    if !a.blocked_exact { println!("   (* blocked: the end's cumulative count; no checkpoint at the window's start, or the window ends before the checkpoint)"); }
    if a.wanderers_end > 0 { println!("   (alive at end includes {} wanderer{}; wanderers are counted in the person-years too)", a.wanderers_end, if a.wanderers_end == 1 { "" } else { "s" }); }
    if a.unlogged > 0 { println!("   ({} dead not yet in the death log, counted from their slots)", a.unlogged); }
    if a.sex_mismatch > 0 { println!("   WARNING: {} living people whose ext3.female disagrees with the hash rule", a.sex_mismatch); }
    // 2.
    println!("2. infant mortality {} /1000 births (n {} births with a year's follow-up, {} died under 1)  under-5 {} /1000 (n {}, {} died under 5)",
        g("imr"), a.imr.0, a.imr.1, g("u5mr"), a.u5.0, a.u5.1);
    // 3.
    println!("3. period life table");
    println!("   {:>6} {:>9} {:>6} {:>9} {:>7} {:>7} {:>6}", "age", "PY", "deaths", "m", "q", "l", "e");
    for (i, r) in lf.rows.iter().enumerate() {
        let name = if i + 1 < LT.len() { if LT[i + 1] - LT[i] == 1 { format!("{}", LT[i]) } else { format!("{}-{}", LT[i], LT[i + 1] - 1) } } else { format!("{}+", LT[i]) };
        println!("   {:>6} {:>9.1} {:>6} {:>9} {:>7.4} {:>7.4} {:>6}", name, a.lt_py[i], a.lt_d[i], if r.1.is_nan() { "-".into() } else { format!("{:.5}", r.1) }, r.2, r.3, f1(lf.e[i]));
    }
    println!("   e0 {}  l15 {}  e15 {}  e45 {}", g("e0"), g("l15"), g("e15"), g("e45"));
    println!("   without hunger's deaths (cause-deleted: the base arm's share): e0 {}  e15 {}", g("e0_no_hunger"), g("e15_no_hunger"));
    if a.lt_d[LT.len() - 1] == 0.0 { println!("   (no deaths at 80+: the open band's L is taken as 5 years a head)"); }
    // 4.
    let used: Vec<Cause> = Cause::ALL.iter().copied().filter(|c| a.by_cause[0][c.ix()] > 0).collect();
    println!("4. deaths per 1,000 person-years by age band and cause");
    print!("   {:>6} {:>9}", "age", "PY"); for c in &used { print!(" {:>11}", c.name()); } println!(" {:>9}", "all");
    for k in 0..CB.len() {
        print!("   {:>6} {:>9.1}", CB_NAME[k], a.cb_py[k]);
        let mut all = 0; for c in &used { let d = a.cb_d[k][c.ix()]; all += d; print!(" {:>11}", f1(1000.0 * per(d as f64, a.cb_py[k]))); }
        println!(" {:>9}", f1(1000.0 * per(all as f64, a.cb_py[k])));
    }
    if used.is_empty() { println!("   (no deaths in the window)"); }
    // 5.
    println!("5. cause shares");
    for (j, name) in ["all ages", "under 15", "15-59"].iter().enumerate() {
        let v = &a.by_cause[j]; let n: u64 = v.iter().sum();
        let mut s = format!("   {name:>8} (n {n}):");
        for c in &used { s += &format!(" {} {}", c.name(), pct(v[c.ix()], n)); }
        let ill: u64 = v[ILL].iter().sum();
        s += &format!("  | ILL_OTHER {}  ILLNESS TOTAL (codes 8-12) {}", pct(v[ILL_OTHER], n), pct(ill, n));
        println!("{s}");
    }
    // 6.
    println!("6. births a woman-year by mother's age");
    let mut s = String::from("  ");
    for k in 0..FB { s += &format!(" {}-{}: {} ({} / {:.1} wy)", 15 + 5 * k, 19 + 5 * k, f3(per(a.w_b[k] as f64, a.w_py[k])), a.w_b[k], a.w_py[k]); }
    println!("{s}");
    println!("   TFR {}{}", g("tfr"), if a.b_outside > 0 { format!("  ({} births to mothers outside 15-49 or of unknown age, not in the TFR)", a.b_outside) } else { String::new() });
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (mut dirs, mut from, mut to, mut csv) = (vec![], 0u32, u32::MAX, false);
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--from" => { i += 1; from = args.get(i).and_then(|x| x.parse().ok()).expect("--from DAY"); }
            "--to" => { i += 1; to = args.get(i).and_then(|x| x.parse().ok()).expect("--to DAY"); }
            "--csv" => csv = true,
            d => dirs.push(d.to_string()),
        }
        i += 1;
    }
    if dirs.is_empty() { eprintln!("usage: wild_vitals DIR [DIR...] [--from DAY] [--to DAY] [--csv]"); std::process::exit(2); }
    let mut pool = Acc::new();
    let mut runs = vec![];
    for d in &dirs {
        match read_run(d, from, to) {
            Ok((w0, w1, seed, a)) => { pool.add(&a); runs.push((d.clone(), w0, w1, seed, a)); }
            Err(e) => eprintln!("skipped: {e}"),
        }
    }
    if runs.is_empty() { std::process::exit(1); }
    println!("per seed:");
    for (d, w0, w1, seed, a) in &runs {
        let h = headline(a); let g = |k: &str| h.iter().find(|x| x.0 == k).unwrap().1.clone();
        println!("  seed {seed} days {w0}-{w1} {d}: PY {} B {} D {} CBR {} CDR {} growth {}%/yr blocked {} alive {} IMR {} (n {}) e0 {} TFR {}",
            g("py"), g("births"), g("deaths"), g("cbr"), g("cdr"), g("growth_pct"), g("blocked"), g("alive_end"), g("imr"), g("imr_n"), g("e0"), g("tfr"));
    }
    let label = if runs.len() == 1 { format!("{} (seed {}, days {}-{})", runs[0].0, runs[0].3, runs[0].1, runs[0].2) } else { "pool".to_string() };
    report(&label, &pool);
    if csv {
        let h = headline(&pool);
        println!("csv,dir,seed,from,to,{}", h.iter().map(|x| x.0).collect::<Vec<_>>().join(","));
        for (d, w0, w1, seed, a) in &runs { println!("csv,{d},{seed},{w0},{w1},{}", headline(a).iter().map(|x| x.1.clone()).collect::<Vec<_>>().join(",")); }
        println!("csv,pool,,{from},{},{}", runs.iter().map(|r| r.2).max().unwrap_or(0), h.iter().map(|x| x.1.clone()).collect::<Vec<_>>().join(","));
    }
}

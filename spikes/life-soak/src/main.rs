//! WO31: soak and fuzz the wildlife (bodies, minds, ecology) through its own
//! `Sim`, which the browser sandbox can't reach yet.
//!
//!   fv-life-soak soak FROM MINUTES OUTDIR   Random runs from seed FROM (or OUTDIR/checkpoint).
//!   fv-life-soak run FILE                   Play one scenario file.
//!                                           (LIFE_STATS=1: each day's sleepless animals, by id.)
//!   fv-life-soak gen SEED                   Print the scenario a seed makes.
//!   fv-life-soak shrink FILE                Cut a failing scenario down.
//!   fv-life-soak people FROM MINUTES OUTDIR Villagers and their minds (see villagers.rs).
//!   fv-life-soak people one SEED            One villagers run, with what it did.
//!
//! Checked after every tick (every 97th in the long spring runs): the mass and energy books exact, nothing
//! negative, ids unique and in order, and one mind per animal. Checked at the
//! end: the same run saved and loaded at each `reload` line hashes the same
//! (world and minds) as the run that never stopped. After each day: every
//! kind of animal sleeps (see `Sleep`).
mod villagers;
use fv_wildlife::body::Intent;
use fv_wildlife::brain::MindBrain;
use fv_wildlife::save::{load_run, minds_hash, save_run};
use fv_wildlife::sim::{Brain, Cause, Sim};
use fv_wildlife::species::{ALL, FOX_I, HARE_I, ROE_I, TIT_I};
use fv_wildlife::units::DAY;
use std::fmt::Write as _;
use std::time::Instant;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Act {
    /// Species, female, age (days), place (per mille of the valley each way).
    Place(u8, bool, u32, u16, u16),
    Step(u32),
    /// The n-th living animal (modulo how many there are) dies of a cause.
    Kill(u16, u8),
    /// Save, load, and go on from the loaded run.
    Reload,
}
#[derive(Clone, Debug, PartialEq)]
struct Sc { w: i32, h: i32, seed: u64, open_edge: bool,
    /// Once a switch (patch foraging, now always on); read and written so that old scenarios still play, and drawn so that
    /// a seed still makes the same scenario.
    foraging: bool,
    /// The recorded winters' snow (`climate::Winter::Lyneham`); off, as by default, when false.
    snow: bool, acts: Vec<Act> }

const CAUSES: [Cause; 5] = [Cause::Hunger, Cause::Age, Cause::Killed, Cause::Left, Cause::Other];

struct Rng(u64);
impl Rng {
    fn u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }
    fn range(&mut self, lo: u64, hi: u64) -> u64 { lo + self.u64() % (hi - lo + 1) }
    fn pick<T: Copy>(&mut self, xs: &[T]) -> T { xs[(self.u64() % xs.len() as u64) as usize] }
}

/// A 40 × 40 tile valley with no wood and 20 tiles of scrub.
const TREELESS: u64 = 963_582;

fn generate(seed: u64) -> Sc {
    let mut r = Rng(seed ^ 0x11fe_50a6);
    let side = [1, 2, 3, 8, 8, 20, 20, 40];
    let mut acts = vec![];
    // An edge or corner about half the time.
    let at = |r: &mut Rng| if r.range(0, 1) == 0 { r.pick(&[0u16, 1, 999, 1000]) } else { r.range(0, 1000) as u16 };
    let place = |r: &mut Rng| {
        let sp = r.range(0, 3) as u8;
        let s = &ALL[sp as usize];
        // Newborn, weaning age, just grown, old, and past the oldest age.
        let age = r.pick(&[0, 1, 30, s.family.mature_d, s.family.mature_d + 200, s.family.max_age_d - 1, s.family.max_age_d + 1]);
        let (x, y) = (at(r), at(r));
        Act::Place(sp, r.range(0, 1) == 0, age, x, y)
    };
    for _ in 0..r.range(1, 12) { let a = place(&mut r); acts.push(a) }
    for _ in 0..r.range(3, 14) {
        let a = match r.range(0, 9) {
            0..=4 => Act::Step(r.pick(&[1, 7, 240, 240, DAY / 2, DAY, DAY, DAY + 1, 3 * DAY])),
            5 | 6 => place(&mut r),
            7 => Act::Kill(r.range(0, 30) as u16, r.range(0, 4) as u8),
            _ => Act::Reload,
        };
        acts.push(a);
        if r.range(0, 1) == 0 { acts.push(Act::Step(r.pick(&[1, 5, 60]))) }
    }
    // One in twenty: grown animals for 16 days from 1 January, enough of each
    // kind for the sleep check ([`Sleep`]). By turns crowded (0.1 km², where
    // most tits starve within ten days) and at about natural numbers (0.41
    // km²: 29 roe, 49 hares and 44 tits a km²), where all kinds last.
    if seed % 20 == 9 {
        acts.clear();
        let (side, n) = if seed % 40 == 9 { (40, [14, 20, 16]) } else { (80, [12, 20, 18]) };
        for (sp, n) in [ROE_I, HARE_I, TIT_I].into_iter().zip(n) {
            for k in 0..n { let (x, y) = (r.range(0, 1000) as u16, r.range(0, 1000) as u16); acts.push(Act::Place(sp, k % 2 == 0, ALL[sp as usize].family.mature_d + 100, x, y)) }
        }
        acts.push(Act::Step(16 * DAY));
        // Every third crowd: a valley with no wood and hardly any scrub, where
        // an animal that only sleeps in cover never sleeps (WO26, 23 Dec).
        let valley = if seed % 120 == 49 { TREELESS } else { r.range(1, 1 << 20) };
        return Sc { w: side, h: side, seed: valley, open_edge: false, foraging: r.range(0, 1) == 0, snow: false, acts }
    }
    // One in twenty: 0.1 km² with grown founders of both sexes, hares most of
    // all, from 1 January to mid-April: long enough for hares to breed (from
    // mid-February), with saves on the way. Later seasons aren't reached: a
    // half-year with real minds in a full-size valley takes over 5 minutes.
    if seed % 20 == 19 {
        acts.clear();
        for (sp, n) in [(0u8, 2), (1, 10), (2, 2), (3, 4)] {
            for k in 0..n { let (x, y) = (at(&mut r), at(&mut r)); acts.push(Act::Place(sp, k % 2 == 0, ALL[sp as usize].family.mature_d + 100, x, y)) }
        }
        for d in [35, 35, 34] { acts.push(Act::Step(d * DAY)); acts.push(Act::Reload); acts.push(Act::Kill(r.range(0, 60) as u16, 2)) }
        acts.push(Act::Step(DAY));
        return Sc { w: 40, h: 40, seed: r.range(1, 1 << 20), open_edge: r.range(0, 1) == 0, foraging: r.range(0, 1) == 0, snow: false, acts }
    }
    // One in twenty: the hard winter of 1962/63 (WO26, 24 Dec). The valley
    // stands empty until the end of December, then grown animals of every kind live
    // through 17 to 21 days of its deep snow (days 360 to 412), with saves on the
    // way: the books, resuming and sleep must hold in snow too.
    if seed % 20 == 14 {
        acts.clear();
        acts.push(Act::Step(r.range(355, 368) as u32 * DAY));
        for (sp, n) in [(FOX_I, 2), (ROE_I, 12), (HARE_I, 14), (TIT_I, 12)] {
            for k in 0..n { let (x, y) = (r.range(0, 1000) as u16, r.range(0, 1000) as u16); acts.push(Act::Place(sp, k % 2 == 0, ALL[sp as usize].family.mature_d + 100, x, y)) }
        }
        for _ in 0..4 { acts.push(Act::Step(4 * DAY + r.range(0, DAY as u64) as u32)); acts.push(Act::Reload) }
        acts.push(Act::Step(DAY));
        return Sc { w: 40, h: 40, seed: r.range(1, 1 << 20), open_edge: false, foraging: r.range(0, 1) == 0, snow: true, acts }
    }
    Sc { w: r.pick(&side), h: r.pick(&side), seed: r.range(1, 1 << 20), open_edge: r.range(0, 1) == 0, foraging: r.range(0, 1) == 0, snow: false, acts }
}

impl Sc {
    /// A long run (not counting an empty valley): check every 97th tick only.
    fn long(&self) -> bool { self.acts.iter().skip_while(|a| !matches!(a, Act::Place(..))).map(|a| if let Act::Step(n) = a { *n } else { 0 }).sum::<u32>() > 60 * DAY }
    fn text(&self) -> String {
        let mut s = format!("valley {} {} {} {} {}{}\n", self.w, self.h, self.seed, self.open_edge as u8, self.foraging as u8, if self.snow { " 1" } else { "" });
        for a in &self.acts {
            match a {
                Act::Place(sp, f, age, x, y) => writeln!(s, "place {sp} {} {age} {x} {y}", *f as u8),
                Act::Step(n) => writeln!(s, "step {n}"),
                Act::Kill(i, c) => writeln!(s, "kill {i} {c}"),
                Act::Reload => writeln!(s, "reload"),
            }.unwrap();
        }
        s
    }
    fn parse(t: &str) -> Result<Sc, String> {
        let mut sc = None::<Sc>;
        for l in t.lines().map(|l| l.split('#').next().unwrap().trim()).filter(|l| !l.is_empty()) {
            let w: Vec<&str> = l.split_whitespace().collect();
            let n = |i: usize| w.get(i).and_then(|v| v.parse::<u64>().ok()).ok_or_else(|| format!("bad line: {l}"));
            if w[0] == "valley" { sc = Some(Sc { w: n(1)? as i32, h: n(2)? as i32, seed: n(3)?, open_edge: n(4)? == 1, foraging: n(5)? == 1, snow: w.len() > 6 && n(6)? == 1, acts: vec![] }); continue }
            sc.as_mut().ok_or("no valley line")?.acts.push(match w[0] {
                "place" => Act::Place(n(1)? as u8, n(2)? == 1, n(3)? as u32, n(4)? as u16, n(5)? as u16),
                "step" => Act::Step(n(1)? as u32),
                "kill" => Act::Kill(n(1)? as u16, n(2)? as u8),
                "reload" => Act::Reload,
                _ => return Err(format!("bad line: {l}")),
            });
        }
        sc.ok_or("empty".into())
    }
}

#[derive(Clone, Debug, PartialEq)]
struct Fail { kind: String, act: usize, tick: u32, detail: String }

fn check(s: &Sim, b: &MindBrain) -> Option<(&'static str, String)> {
    let g = s.mass_gap(); if g != 0 { return Some(("mass_gap", format!("{g} mg"))) }
    let g = s.energy_gap(); if g != 0 { return Some(("energy_gap", format!("{g} mJ"))) }
    if let Some(i) = s.first_impossible() { return Some(("impossible", i)) }
    if let Some(w) = s.animals.windows(2).find(|w| w[0].id >= w[1].id) { return Some(("ids", format!("{} then {}", w[0].id, w[1].id))) }
    let (a, m): (Vec<u32>, Vec<u32>) = (s.animals.iter().map(|a| a.id).collect(), b.minds.iter().map(|w| w.id).collect());
    if a != m { return Some(("minds", format!("animals {a:?}, minds {m:?}"))) }
    None
}

/// WO26's sleep check: a kind of animal fails when more than a tenth of its
/// adults that were there for a whole day never slept in it. The first ten
/// days with animals don't count (minds are still learning the place), nor groups
/// under ten (one animal would be enough to trip it).
#[derive(Default)]
struct Sleep { day_start: u32, start: Option<u32>, adults: std::collections::BTreeMap<u32, (u8, bool)>,
    /// The first failing day of each kind, told at the run's end: one kind
    /// failing neither hides another nor cuts the run's other checks short.
    found: std::collections::BTreeMap<usize, String> }
const SLEEP_SKIP_DAYS: u32 = 10;
const SLEEP_GROUP: usize = 10;
impl Sleep {
    /// Called after every tick.
    fn tick(&mut self, s: &Sim) {
        if self.start.is_none() && s.animals.is_empty() { return }
        let start = *self.start.get_or_insert(s.tick);
        for a in &s.animals { if matches!(a.intent, Intent::Sleep) { if let Some(e) = self.adults.get_mut(&a.id) { e.1 = true } } }
        if s.tick - self.day_start < DAY && !self.adults.is_empty() { return }
        // A day is over: who was grown at its start, is still here, and slept?
        let mut by = [(0usize, 0usize); ALL.len()];
        for a in &s.animals { if let Some(&(sp, slept)) = self.adults.get(&a.id) { by[sp as usize].0 += 1; by[sp as usize].1 += !slept as usize } }
        let day = (s.tick - start) / DAY;
        if std::env::var_os("LIFE_STATS").is_some() {
            let ids = |k: usize| s.animals.iter().filter(|a| matches!(self.adults.get(&a.id), Some(&(sp, false)) if sp as usize == k)).map(|a| a.id.to_string()).collect::<Vec<_>>().join(" ");
            let each: Vec<String> = by.iter().enumerate().filter(|(_, (n, _))| *n > 0).map(|(k, (n, never))| format!("{} {never} of {n} never slept (ids {})", ALL[k].name, ids(k))).collect();
            eprintln!("day {day}, ticks {} to {}: {}", self.day_start - start, s.tick - start, each.join("; "));
        }
        self.day_start = s.tick;
        self.adults = s.animals.iter().filter(|a| a.age_d(s.tick) >= a.species().family.mature_d).map(|a| (a.id, (a.sp, false))).collect();
        if day <= SLEEP_SKIP_DAYS { return }
        for (sp, (n, never)) in by.iter().enumerate() {
            if *n >= SLEEP_GROUP && never * 10 > *n { self.found.entry(sp).or_insert_with(|| {
                // Nobody at all is told apart, so a line for a few can't hide it.
                if never == n { format!("day {day}: not one of {n} grown {} slept", ALL[sp].name) } else { format!("day {day}: {never} of {n} grown {} never slept", ALL[sp].name) }
            }); }
        }
    }
    fn fault(&self) -> Option<(&'static str, String)> { (!self.found.is_empty()).then(|| ("sleepless", self.found.values().cloned().collect::<Vec<_>>().join("; "))) }
}

/// Filed bugs the soak still hits (`known-failures.tsv`, the same rules as
/// fv-soak's): reported each run, but only a failure not listed fails it.
/// Columns: kind, text the detail contains, owner, bug number, date filed.
fn known() -> Vec<[&'static str; 5]> {
    include_str!("../known-failures.tsv").lines().filter(|l| !l.starts_with('#') && !l.trim().is_empty())
        .map(|l| l.split('\t').collect::<Vec<_>>().try_into().unwrap_or_else(|_| panic!("known-failures.tsv: not five columns: {l}"))).collect()
}

/// The filed bugs that cover all of `f` (a sleep failure can name several kinds of animal).
fn known_match(f: &Fail, list: &[[&'static str; 5]]) -> Option<Vec<[&'static str; 5]>> {
    f.detail.split("; ").map(|part| list.iter().find(|k| k[0] == f.kind && part.contains(k[1])).copied()).collect()
}

/// [`check`] into `found`; true when something failed.
fn let_check(s: &Sim, b: &MindBrain, found: &mut Option<(&'static str, String)>) -> bool { *found = check(s, b); found.is_some() }

fn play(sc: &Sc, reloads: bool) -> Result<(u64, u64, u32), Fail> {
    let at = std::cell::Cell::new((0usize, 0u32));
    let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let mut s = Sim::new(sc.seed, sc.w, sc.h);
        s.sw.open_edge = sc.open_edge;
        if sc.snow { s.sw.winter = fv_wildlife::climate::Winter::Lyneham }
        let mut b = MindBrain::new();
        let start = s.tick;
        let mut found = None;
        let mut sleep = Sleep::default();
        for (i, a) in sc.acts.iter().enumerate() {
            at.set((i, s.tick - start));
            let fail = |s: &Sim, (k, d): (&str, String)| Fail { kind: k.into(), act: i, tick: s.tick - start, detail: d };
            match *a {
                Act::Place(sp, f, age, x, y) => {
                    let (w, h) = (s.valley.width_cm() as i64 - 1, s.valley.height_cm() as i64 - 1);
                    let id = s.place(sp, f, age, (w * x as i64 / 1000) as i32, (h * y as i64 / 1000) as i32);
                    b.born(&s, id);
                }
                Act::Step(n) => for _ in 0..n {
                    s.step(&mut b);
                    at.set((i, s.tick - start));
                    if (!sc.long() || s.tick % 97 == 0) && let_check(&s, &b, &mut found) { return Err(fail(&s, found.take().unwrap())) }
                    sleep.tick(&s);
                },
                Act::Kill(k, c) => if !s.animals.is_empty() {
                    let id = s.animals[k as usize % s.animals.len()].id;
                    s.kill(id, CAUSES[c as usize % 5], &mut b);
                },
                Act::Reload => if reloads {
                    let (h, m) = (s.state_hash(), minds_hash(&b));
                    let (s2, b2) = load_run(&save_run(&s, &b)).map_err(|e| fail(&s, ("load", e)))?;
                    if (s2.state_hash(), minds_hash(&b2)) != (h, m) { return Err(fail(&s, ("reload_hash", "the loaded run hashes differently at once".into()))) }
                    s = s2; b = b2;
                },
            }
            if let Some(f) = check(&s, &b) { return Err(fail(&s, f)) }
        }
        if let Some((k, d)) = sleep.fault() { return Err(Fail { kind: k.into(), act: sc.acts.len() - 1, tick: s.tick - start, detail: d }) }
        if std::env::var_os("LIFE_STATS").is_some() { eprintln!("alive {} births {:?} deaths {:?} arrived {:?} left {:?} carcasses {} thinks {}", s.animals.len(), s.stats.births, s.stats.deaths, s.stats.arrived, s.stats.left, s.valley.carcasses.len(), b.thinks) }
        Ok((s.state_hash(), minds_hash(&b), s.tick - start))
    }));
    r.unwrap_or_else(|p| {
        let d = p.downcast_ref::<String>().cloned().or_else(|| p.downcast_ref::<&str>().map(|s| s.to_string())).unwrap_or_default();
        Err(Fail { kind: "panic".into(), act: at.get().0, tick: at.get().1, detail: d })
    })
}

fn verdict(sc: &Sc) -> Result<u32, Fail> {
    let a = play(sc, true)?;
    if sc.acts.contains(&Act::Reload) {
        let b = play(sc, false)?;
        if (a.0, a.1) != (b.0, b.1) { return Err(Fail { kind: "reload_diverges".into(), act: sc.acts.len() - 1, tick: a.2, detail: format!("reloaded {:016x}/{:016x}, unbroken {:016x}/{:016x}", a.0, a.1, b.0, b.1) }) }
    }
    Ok(a.2)
}

fn shrink(sc: &Sc, f: &Fail, secs: f64) -> (Sc, Fail) {
    let t = Instant::now();
    let (mut best, mut bf) = (sc.clone(), f.clone());
    let go = |c: Sc, best: &mut Sc, bf: &mut Fail| -> bool {
        if t.elapsed().as_secs_f64() > secs { return false }
        match verdict(&c) { Err(g) if g.kind == bf.kind => { *best = c; *bf = g; true } _ => false }
    };
    let mut c = best.clone(); c.acts.truncate(f.act + 1); go(c, &mut best, &mut bf);
    loop {
        let before = best.clone();
        let mut chunk = best.acts.len().div_ceil(2).max(1);
        loop {
            let mut i = 0;
            while i < best.acts.len() {
                let mut c = best.clone(); let e = (i + chunk).min(c.acts.len()); c.acts.drain(i..e);
                if !go(c, &mut best, &mut bf) { i += chunk }
            }
            if chunk == 1 { break } chunk = chunk.div_ceil(2);
        }
        for i in 0..best.acts.len() {
            if let Act::Step(n) = best.acts[i] { for m in [1, n / 4, n / 2, n - 1] { if m >= 1 && m < n { let mut c = best.clone(); c.acts[i] = Act::Step(m); if go(c, &mut best, &mut bf) { break } } } }
        }
        for (w, h) in [(8, 8), (best.w / 2, best.h), (best.w, best.h / 2)] { if w >= 1 && h >= 1 && w * h < best.w * best.h { let mut c = best.clone(); c.w = w; c.h = h; go(c, &mut best, &mut bf); } }
        for k in 0..2 { let mut c = best.clone(); if k == 0 { c.open_edge = false } else { c.foraging = false } if c != best { go(c, &mut best, &mut bf); } }
        if best == before || t.elapsed().as_secs_f64() > secs { return (best, bf) }
    }
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let file = |i: usize| Sc::parse(&std::fs::read_to_string(&a[i]).unwrap()).unwrap();
    match a.get(1).map(String::as_str) {
        Some("gen") => print!("{}", generate(a[2].parse().unwrap()).text()),
        Some("run") => match verdict(&file(2)) { Ok(t) => println!("ok: {t} ticks"), Err(f) => { println!("FAIL {f:#?}"); std::process::exit(1) } },
        Some("shrink") => { let sc = file(2); let f = verdict(&sc).expect_err("it passes"); let (s, g) = shrink(&sc, &f, 50.0); print!("{}", s.text()); eprintln!("{g:#?}") }
        Some("soak") => {
            let out = std::path::PathBuf::from(&a[4]); std::fs::create_dir_all(&out).unwrap();
            let ck = out.join("checkpoint");
            let mut seed: u64 = std::fs::read_to_string(&ck).ok().and_then(|s| s.trim().parse().ok()).unwrap_or(a[2].parse().unwrap());
            let (t0, mins): (Instant, f64) = (Instant::now(), a[3].parse().unwrap());
            std::panic::set_hook(Box::new(|_| {}));
            use std::io::Write;
            let mut log = std::fs::OpenOptions::new().create(true).append(true).open(out.join("log.tsv")).unwrap();
            let (mut n, mut bad, mut old, mut ticks) = (0, 0, 0, 0u64);
            let known = known();
            let mut seen = std::collections::BTreeSet::new();
            while t0.elapsed().as_secs_f64() < mins * 60.0 {
                let sc = generate(seed); let t = Instant::now(); let v = verdict(&sc); let secs = t.elapsed().as_secs_f64();
                match v {
                    Ok(k) => { ticks += k as u64; writeln!(log, "{seed}\tok\t{k}\t{secs:.2}").unwrap() }
                    Err(f) if known_match(&f, &known).is_some() => {
                        let k = known_match(&f, &known).unwrap()[0];
                        old += 1;
                        writeln!(log, "{seed}\tKNOWN bug {} ({}, filed {})\t{}\t{secs:.2}\t{}", k[3], k[2], k[4], f.tick, f.detail).unwrap();
                        println!("seed {seed}: KNOWN bug {} ({}, filed {}): {}", k[3], k[2], k[4], f.detail);
                    }
                    Err(f) => {
                        bad += 1;
                        writeln!(log, "{seed}\tFAIL {}\t{}\t{secs:.2}\t{}", f.kind, f.tick, f.detail.replace(['\t', '\n'], " ")).unwrap();
                        eprintln!("seed {seed}: {} at tick {}: {}", f.kind, f.tick, f.detail.chars().take(200).collect::<String>());
                        if seen.insert(f.kind.clone()) {
                            let (s, g) = shrink(&sc, &f, 40.0);
                            let d = out.join(format!("repro-{}-{seed}", f.kind)); std::fs::create_dir_all(&d).unwrap();
                            std::fs::write(d.join("scenario.txt"), sc.text()).unwrap(); std::fs::write(d.join("shrunk.txt"), s.text()).unwrap(); std::fs::write(d.join("failure.txt"), format!("{f:#?}\nshrunk: {g:#?}\n")).unwrap();
                        }
                    }
                }
                n += 1; seed += 1; std::fs::write(&ck, seed.to_string()).unwrap();
            }
            println!("life soak: {n} runs, {ticks} checked ticks in passing runs, {bad} failing, {old} known, next seed {seed}");
            if bad > 0 { std::process::exit(1) }
        }
        Some("people") => villagers::soak(&a[2..]),
        _ => { eprintln!("usage: fv-life-soak soak|run|gen|shrink (see src/main.rs)"); std::process::exit(2) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn world() -> (Sim, MindBrain) {
        let (mut s, mut b) = (Sim::new(3, 20, 20), MindBrain::new());
        for sp in 0..fv_wildlife::species::N as u8 { let id = s.place(sp, true, ALL[sp as usize].family.mature_d + 50, 5_000, 5_000); b.born(&s, id); }
        for _ in 0..50 { s.step(&mut b) }
        assert_eq!(check(&s, &b), None);
        (s, b)
    }
    fn kind(s: &Sim, b: &MindBrain) -> &'static str { check(s, b).map_or("none", |f| f.0) }

    /// Every check fires on the fault it is for.
    #[test]
    fn each_check_can_fail() {
        let (mut s, b) = world(); s.valley.books.heat_out += 1; assert_eq!(kind(&s, &b), "energy_gap");
        let (mut s, b) = world(); s.animals[0].lean += 1; assert_eq!(kind(&s, &b), "mass_gap");
        // One mg moved from an animal's fat (now below zero) to the ground: the books still close.
        let (mut s, b) = world(); let f = s.animals[0].fat + 1; s.animals[0].fat -= f; s.animals[1].fat += f; assert_eq!(kind(&s, &b), "impossible");
        let (s, mut b) = world(); b.minds.pop(); assert_eq!(kind(&s, &b), "minds");
        let (mut s, b) = world(); s.animals.swap(0, 1); assert_eq!(kind(&s, &b), "ids");
    }

    /// Grown hares that never sleep are caught from day 11, not before; a
    /// tenth awake, or a group of nine, is let through.
    #[test]
    fn the_sleep_check_can_fail() {
        let days = |n: usize, awake: usize, day: u32| {
            let mut s = Sim::new(3, 20, 20);
            for k in 0..n { s.place(HARE_I, k % 2 == 0, ALL[HARE_I as usize].family.mature_d + 50, 5_000, 5_000); }
            let mut sl = Sleep::default();
            let start = s.tick;
            for d in 0..=day {
                // The day's first tick, then one with everyone else asleep.
                s.tick = start + d * DAY;
                for a in &mut s.animals { a.intent = Intent::Rest }
                sl.tick(&s);
                for a in s.animals.iter_mut().skip(awake) { a.intent = Intent::Sleep }
                s.tick += 1;
                sl.tick(&s);
            }
            sl.fault().map(|f| f.0)
        };
        assert_eq!(days(20, 3, 11), Some("sleepless"));
        assert_eq!(days(20, 3, 10), None);
        assert_eq!(days(20, 2, 11), None);
        assert_eq!(days(9, 9, 11), None);
        // A known kind of animal doesn't cover for another.
        let f = |d: &str| Fail { kind: "sleepless".into(), act: 0, tick: 0, detail: d.into() };
        let list = [["sleepless", "grown roe deer never slept", "o", "1", "2026-12-23"]];
        assert!(known_match(&f("day 11: 4 of 14 grown roe deer never slept"), &list).is_some());
        assert!(known_match(&f("day 11: not one of 14 grown roe deer slept"), &list).is_none());
        assert!(known_match(&f("day 11: 4 of 14 grown roe deer never slept; day 12: 9 of 20 grown brown hare never slept"), &list).is_none());
    }

    #[test]
    fn every_known_failure_has_an_owner_a_bug_and_a_date() {
        for k in known() { assert!(k.iter().all(|c| !c.is_empty()) && k[3].parse::<u32>().is_ok() && k[4].len() == 10, "{k:?}") }
    }

    #[test]
    fn scenarios_round_trip_and_replay() {
        for seed in 0..100 { let sc = generate(seed); assert_eq!(Sc::parse(&sc.text()).unwrap(), sc) }
        let sc = generate(4); assert_eq!(play(&sc, true), play(&sc, true));
    }
}

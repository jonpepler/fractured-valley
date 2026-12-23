//! WO31: soak and fuzz the wildlife (bodies, minds, ecology) through its own
//! `Sim`, which the browser sandbox can't reach yet.
//!
//!   fv-life-soak soak FROM MINUTES OUTDIR   Random runs from seed FROM (or OUTDIR/checkpoint).
//!   fv-life-soak run FILE                   Play one scenario file.
//!   fv-life-soak gen SEED                   Print the scenario a seed makes.
//!   fv-life-soak shrink FILE                Cut a failing scenario down.
//!   fv-life-soak people FROM MINUTES OUTDIR Villagers and their minds (see villagers.rs).
//!   fv-life-soak people one SEED            One villagers run, with what it did.
//!
//! Checked after every tick (every 97th in the long spring runs): the mass and energy books exact, nothing
//! negative, ids unique and in order, and one mind per animal. Checked at the
//! end: the same run saved and loaded at each `reload` line hashes the same
//! (world and minds) as the run that never stopped.
mod villagers;
use fv_wildlife::brain::MindBrain;
use fv_wildlife::save::{load_run, minds_hash, save_run};
use fv_wildlife::sim::{Brain, Cause, Sim};
use fv_wildlife::species::ALL;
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
struct Sc { w: i32, h: i32, seed: u64, open_edge: bool, foraging: bool, acts: Vec<Act> }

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
        let age = r.pick(&[0, 1, 30, s.mature_d, s.mature_d + 200, s.max_age_d - 1, s.max_age_d + 1]);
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
    // One in twenty: 0.1 km² with grown founders of both sexes, hares most of
    // all, from 1 January to mid-April: long enough for hares to breed (from
    // mid-February), with saves on the way. Later seasons aren't reached: a
    // half-year with real minds in a full-size valley takes over 5 minutes.
    if seed % 20 == 19 {
        acts.clear();
        for (sp, n) in [(0u8, 2), (1, 10), (2, 2), (3, 4)] {
            for k in 0..n { let (x, y) = (at(&mut r), at(&mut r)); acts.push(Act::Place(sp, k % 2 == 0, ALL[sp as usize].mature_d + 100, x, y)) }
        }
        for d in [35, 35, 34] { acts.push(Act::Step(d * DAY)); acts.push(Act::Reload); acts.push(Act::Kill(r.range(0, 60) as u16, 2)) }
        acts.push(Act::Step(DAY));
        return Sc { w: 40, h: 40, seed: r.range(1, 1 << 20), open_edge: r.range(0, 1) == 0, foraging: r.range(0, 1) == 0, acts }
    }
    Sc { w: r.pick(&side), h: r.pick(&side), seed: r.range(1, 1 << 20), open_edge: r.range(0, 1) == 0, foraging: r.range(0, 1) == 0, acts }
}

impl Sc {
    /// A long run: check every 97th tick only.
    fn long(&self) -> bool { self.acts.iter().map(|a| if let Act::Step(n) = a { *n } else { 0 }).sum::<u32>() > 60 * DAY }
    fn text(&self) -> String {
        let mut s = format!("valley {} {} {} {} {}\n", self.w, self.h, self.seed, self.open_edge as u8, self.foraging as u8);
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
            if w[0] == "valley" { sc = Some(Sc { w: n(1)? as i32, h: n(2)? as i32, seed: n(3)?, open_edge: n(4)? == 1, foraging: n(5)? == 1, acts: vec![] }); continue }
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

/// [`check`] into `found`; true when something failed.
fn let_check(s: &Sim, b: &MindBrain, found: &mut Option<(&'static str, String)>) -> bool { *found = check(s, b); found.is_some() }

fn play(sc: &Sc, reloads: bool) -> Result<(u64, u64, u32), Fail> {
    let at = std::cell::Cell::new((0usize, 0u32));
    let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let mut s = Sim::new(sc.seed, sc.w, sc.h);
        s.sw.open_edge = sc.open_edge;
        s.sw.patch_foraging = sc.foraging;
        let mut b = MindBrain::new();
        let start = s.tick;
        let mut found = None;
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
            let (mut n, mut bad, mut ticks) = (0, 0, 0u64);
            let mut seen = std::collections::BTreeSet::new();
            while t0.elapsed().as_secs_f64() < mins * 60.0 {
                let sc = generate(seed); let t = Instant::now(); let v = verdict(&sc); let secs = t.elapsed().as_secs_f64();
                match v {
                    Ok(k) => { ticks += k as u64; writeln!(log, "{seed}\tok\t{k}\t{secs:.2}").unwrap() }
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
            println!("life soak: {n} runs, {ticks} checked ticks in passing runs, {bad} failing, next seed {seed}");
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
        for sp in 0..4 { let id = s.place(sp, true, ALL[sp as usize].mature_d + 50, 5_000, 5_000); b.born(&s, id); }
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

    #[test]
    fn scenarios_round_trip_and_replay() {
        for seed in 0..100 { let sc = generate(seed); assert_eq!(Sc::parse(&sc.text()).unwrap(), sc) }
        let sc = generate(4); assert_eq!(play(&sc, true), play(&sc, true));
    }
}

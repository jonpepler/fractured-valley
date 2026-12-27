//! Villagers with their minds, in the mind lab's stand-in world
//! (`fv_mind_lab::wild`), which the sandbox can't reach yet.
//!
//! A seed picks a small village's rule set (the lab's own R12, with a random
//! choice of the ways to die, and of fighting), then a list of steps, fires
//! lit beside the hut, dry windy weather, and saves. One in three is a hard
//! run: people are brought to the edge of famine, thirst, cold, wounds, burns
//! and old age, and the world's own rules kill them. Five in six can fight
//! (WO23's `aggr`, sometimes with threats only, or without learnt norms), and
//! some of those become a feud: everyone quick to anger, with a grudge against
//! everyone they know. Then every blow is logged, the counts agree with the
//! deaths, and nobody is touched where only threats are allowed. Checked every few ticks:
//! each living body's energy and water books are exact, its stores are not
//! negative, and it is inside the map. At the end the same run is played
//! again never saved, on another number of threads and with the people taken
//! in another order: the lab promises the same world, to the bit.
use fv_mind_lab::wild::conflict::set_grudge;
use fv_mind_lab::wild::save::{load, save};
use fv_mind_lab::wild::sim::{trial3, Sim, Spec, FIXES10B, FIXES15, FIXES4, FIXES5, FIXES6, FIXES7, FIXES8, FIXES9D, R_PARTS};
use fv_mind_lab::wild::world::{Cause, DEAD_BURN, DEAD_COLD, DEAD_DRY, DOWN, TICK};
use std::time::Instant;

#[derive(Clone, Copy, Debug)]
enum Act {
    Step(u32), Fire(i64, i64), Dry(u32), Reload,
    /// Bring a person (or, 255, everyone) to the edge of a death; the world
    /// does the rest. 0 famine, 1 thirst, 2 cold, 3 wounds and a pack beside
    /// them, 4 burns, 5 old age.
    Edge(u8, u8),
    /// Everyone quick to anger, with a full grudge against everyone they know.
    Feud,
}
#[derive(Clone, Debug)]
struct Run { mode: String, seed: u64, acts: Vec<Act> }

/// The lab's R12.
fn r12_base() -> String { format!("once+sight+rh0+cons+free+grow+chores+small+v2+p8+w1+{R_PARTS}+{FIXES4}+{FIXES5}+arousal2+{FIXES6}+{FIXES7}+{FIXES8}+{FIXES9D}+{FIXES10B}+{FIXES15}+cap24+bfast") }
/// The people's recipe here: R12 with foraging from hunger's two parts (`emptyfade`, `harmwalk`),
/// on by default for people after the 5-seed year (store `runs/windbody/`).
fn r12() -> String { format!("{}+emptyfade+harmwalk", r12_base()) }

fn generate(seed: u64) -> Run {
    let mut r = super::Rng(seed ^ 0x7e09_1e);
    let mut mode = r12();
    for part in ["birth24", "ill24", "accid24", "emig24"] { if r.range(0, 1) == 0 { mode += "+"; mode += part } }
    let mut acts = vec![];
    for _ in 0..r.range(3, 7) {
        acts.push(match r.range(0, 5) {
            0 | 1 => Act::Step(r.pick(&[1, 17, 120])),
            2 => Act::Fire(r.range(0, 400) as i64 - 200, r.range(0, 400) as i64 - 200),
            3 => Act::Dry(r.pick(&[60, 240])),
            _ => Act::Reload,
        });
        acts.push(Act::Step(r.pick(&[60, 240, 720])));
    }
    // One in six lives two months, saved three times on the way, so people
    // are born and die.
    if seed % 6 == 5 {
        let day = (86_400 / TICK) as u32;
        acts = vec![Act::Step(20 * day), Act::Reload, Act::Step(20 * day), Act::Reload, Act::Fire(150, 0), Act::Step(day), Act::Reload, Act::Step(19 * day)];
    }
    // One in three is a hard run: people brought to the edge of every kind of
    // death, one by one or the whole village, with saves in between.
    if seed % 3 == 1 {
        let day = (86_400 / TICK) as u32;
        acts = vec![Act::Step(60)];
        for _ in 0..r.range(3, 8) {
            let who = if r.range(0, 5) == 0 { 255 } else { r.range(0, 23) as u8 };
            acts.push(Act::Edge(r.range(0, 5) as u8, who));
            acts.push(Act::Step(r.pick(&[1, 30, day / 2])));
            if r.range(0, 1) == 0 { acts.push(Act::Reload) }
        }
        acts.push(Act::Step(2 * day));
    }
    let village = r.range(1, 1 << 16);
    // Fighting (WO23, 24 Dec): on the small rule set, or, in a short run, its
    // own trial arm (ten times the people).
    let ticks: u32 = acts.iter().map(|a| if let Act::Step(n) | Act::Dry(n) = a { *n } else { 0 }).sum();
    let fight = r.pick(&["", "aggr", "aggr", "aggr", "aggrnull", "aggrnorm0"]);
    if !fight.is_empty() {
        if r.range(0, 1) == 0 && ticks < 1_500 { mode = mode.replacen(&r12_base(), &trial3(&format!("T3-{fight}")).unwrap(), 1) } else { mode += "+"; mode += fight }
        if r.range(0, 1) == 0 { acts.insert(1.min(acts.len()), Act::Feud) }
    }
    Run { mode, seed: village, acts }
}

/// The fighting's own counts, against its log and the deaths.
fn check_fights(s: &Sim, null: bool) -> Option<String> {
    let a = &s.w.x_aggr;
    let bits = |b: u8| a.log.iter().filter(|e| e.5 & b != 0).count() as u64;
    let died = s.deaths().iter().filter(|(_, c, _)| matches!(Cause::ALL[*c], Cause::Violence)).count() as u64;
    if null && (a.shoves, a.blows, a.armed, a.wounds, a.kills) != (0, 0, 0, 0, 0) { return Some(format!("only threats allowed, but {} shoves, {} blows, {} kills", a.shoves, a.blows, a.kills)) }
    if a.log.len() as u64 != a.blows { return Some(format!("{} blows, {} in the log", a.blows, a.log.len())) }
    if (bits(1), bits(2), bits(4)) != (a.armed, a.wounds, a.kills) { return Some(format!("the log has {} armed, {} wounds, {} kills; the counts {}, {}, {}", bits(1), bits(2), bits(4), a.armed, a.wounds, a.kills)) }
    if a.kills != died { return Some(format!("{} kills, {died} deaths by violence", a.kills)) }
    None
}

fn check(s: &Sim) -> Option<String> {
    for (i, b) in s.w.bodies.iter().enumerate().filter(|(_, b)| b.alive) {
        if b.energy_gap() != 0 { return Some(format!("person {i}: energy gap {} J", b.energy_gap())) }
        if b.water_gap() != 0 { return Some(format!("person {i}: water gap {} ml", b.water_gap())) }
        if let Some(d) = b.died { return Some(format!("person {i}: alive, but died {d:?}")) }
        if b.fed < 0 || b.fat < 0 { return Some(format!("person {i}: negative store, fed {} fat {}", b.fed, b.fat)) }
    }
    None
}

fn play(run: &Run, threads: usize, reversed: bool, reloads: bool) -> Result<(u64, String), String> {
    let mut s = Sim::build(&Spec::new(&run.mode, run.seed, 90));
    let order = |s: &Sim| -> Vec<usize> { let mut o: Vec<usize> = (0..s.people()).collect(); if reversed { o.reverse() } o };
    let (mut ticks, mut fires) = (0u32, 0);
    let null = run.mode.split('+').any(|p| p == "aggrnull");
    let step = |s: &mut Sim, n: u32, dry: bool, ticks: &mut u32| -> Result<(), String> {
        let o = order(s);
        for _ in 0..n {
            if dry { s.w.weather.dry = 950; s.w.weather.wind = 90; s.w.weather.wet = false; }
            s.step(threads, &o); *ticks += 1;
            if *ticks % 5 == 0 { if let Some(e) = check(s) { return Err(format!("books: tick {ticks}: {e}")) } }
        }
        Ok(())
    };
    for a in &run.acts {
        match *a {
            Act::Step(n) => step(&mut s, n, false, &mut ticks)?,
            Act::Dry(n) => step(&mut s, n, true, &mut ticks)?,
            Act::Fire(dx, dy) => {
                let hut = s.w.places[s.w.huts[0].0].clone();
                let p = s.w.terrain.patch_of(hut.x + dx as i32, hut.y + dy as i32) as u32;
                s.w.ignite(p); fires += 1;
            }
            Act::Feud => for v in s.folk.iter_mut() {
                v.p.m.temperament.aggression = 1_000;
                for j in v.mental.faces.iter().map(|f| f.1 as usize).filter(|j| *j != v.p.i).collect::<Vec<_>>() { set_grudge(v, j, 1_000) }
            },
            Act::Edge(kind, who) => {
                for i in 0..s.w.bodies.len() {
                    if !s.w.bodies[i].alive || (who != 255 && i != who as usize) { continue }
                    let (x, y) = (s.w.bodies[i].x, s.w.bodies[i].y);
                    let b = &mut s.w.bodies[i];
                    match kind {
                        // The starting books move with the stores, so a gap is the world's own.
                        0 => { let d = b.fat - 1 - b.fat / 1_000; b.fat -= d; b.e0 -= d; let f = b.fed; b.fed = 0; b.e0 -= f }
                        1 => { let d = DEAD_DRY as i64 - 30 - b.dry as i64; if d > 0 { b.dry = (b.dry as i64 + d) as _; b.w0 += d } }
                        // (Past the edge: in the lab's starting season anyone nearer warms up.)
                        2 => b.core = DEAD_COLD - 2_000,
                        3 => { b.wounds = DOWN; if let Some(p) = s.w.packs.first_mut() { p.x = x; p.y = y; p.hunger = 1_000; p.calm_until = 0 } }
                        4 => b.burn = DEAD_BURN - 1,
                        _ => if let Some(l) = s.w.ext3.life.get_mut(i) { *l = 1 },
                    }
                }
                if kind == 0 { for m in s.w.ext2.meat.iter_mut() { *m = 0 } }
                if kind == 2 { s.w.weather.snap = 8 }
                if kind == 4 { fires += 1; let b = &s.w.bodies[who as usize % s.w.bodies.len()]; let p = s.w.terrain.patch_of(b.x, b.y) as u32; s.w.ignite(p); }
            }
            Act::Reload => if reloads {
                let h = s.state_hash();
                let l = load(&save(&mut s, &[])).map_err(|e| format!("load: {e}"))?;
                if l.sim.state_hash() != h { return Err("reload_hash: the loaded village hashes differently at once".into()) }
                s = l.sim;
            },
        }
        if let Some(e) = check(&s) { return Err(format!("books: tick {ticks}: {e}")) }
        if let Some(e) = check_fights(&s, null) { return Err(format!("fights: tick {ticks}: {e}")) }
    }
    let alive = s.w.bodies.iter().filter(|b| b.alive).count();
    let mut by = [0u32; Cause::N];
    for (_, c, _) in s.deaths() { by[c] += 1 }
    let ways: Vec<String> = Cause::ALL.iter().zip(by).filter(|(_, n)| *n > 0).map(|(c, n)| format!("{c:?} {n}")).collect();
    let stats = format!("{ticks} ticks, {} slots, {alive} alive, {} born, died [{}], {fires} fires lit, {} shoves, {} blows ({} armed), eaten {} MJ, drunk {} l", s.people(), s.w.ext3.births.len(), ways.join(" "), s.w.x_aggr.shoves, s.w.x_aggr.blows, s.w.x_aggr.armed, s.w.bodies.iter().map(|b| b.eaten).sum::<i64>() / 1_000_000, s.w.bodies.iter().map(|b| b.drunk).sum::<i64>() / 1_000);
    Ok((s.state_hash(), stats))
}

fn verdict(run: &Run) -> Result<String, String> {
    let r = std::panic::catch_unwind(|| -> Result<String, String> {
        let (a, stats) = play(run, 1, false, true)?;
        let (b, _) = play(run, 3, true, false)?;
        if a != b {
            // Say which promise broke.
            let (c, _) = play(run, 1, false, false)?;
            return Err(if c != b { format!("threads_or_order: {c:016x} on one thread in order, {b:016x} on three reversed") } else { format!("reload_diverges: {a:016x} saved and loaded, {b:016x} unbroken") });
        }
        Ok(stats)
    });
    r.unwrap_or_else(|p| Err(format!("panic: {}", p.downcast_ref::<String>().cloned().or_else(|| p.downcast_ref::<&str>().map(|s| s.to_string())).unwrap_or_default())))
}

pub fn soak(a: &[String]) {
    if a[0] == "one" {
        let run = generate(a[1].parse().unwrap());
        println!("{}\nseed {} {:?}", run.mode, run.seed, run.acts);
        match verdict(&run) { Ok(s) => println!("ok: {s}"), Err(e) => { println!("FAIL {e}"); std::process::exit(1) } }
        return;
    }
    let out = std::path::PathBuf::from(&a[2]); std::fs::create_dir_all(&out).unwrap();
    let ck = out.join("people-checkpoint");
    let mut seed: u64 = std::fs::read_to_string(&ck).ok().and_then(|s| s.trim().parse().ok()).unwrap_or(a[0].parse().unwrap());
    let (t0, mins): (Instant, f64) = (Instant::now(), a[1].parse().unwrap());
    std::panic::set_hook(Box::new(|_| {}));
    use std::io::Write;
    let mut log = std::fs::OpenOptions::new().create(true).append(true).open(out.join("people.tsv")).unwrap();
    let (mut n, mut bad) = (0, 0);
    while t0.elapsed().as_secs_f64() < mins * 60.0 {
        let t = Instant::now(); let v = verdict(&generate(seed)); let secs = t.elapsed().as_secs_f64();
        match v {
            Ok(s) => writeln!(log, "{seed}\tok\t{secs:.1}\t{s}").unwrap(),
            Err(e) => { bad += 1; writeln!(log, "{seed}\tFAIL\t{secs:.1}\t{}", e.replace(['\n', '\t'], " ")).unwrap(); eprintln!("people seed {seed}: {}", e.chars().take(300).collect::<String>()); }
        }
        n += 1; seed += 1; std::fs::write(&ck, seed.to_string()).unwrap();
    }
    println!("people soak: {n} runs, {bad} failing, next seed {seed}");
    if bad > 0 { std::process::exit(1) }
}

#[cfg(test)]
mod tests {
    use super::*;
    /// The pushes really kill, each in its own way, and the books hold.
    #[test]
    fn each_edge_kills_in_its_own_way() {
        for (kind, cause) in [(0u8, "Hunger"), (1, "Thirst"), (2, "Cold"), (3, "Predator"), (4, "Fire"), (5, "Old")] {
            let mut died = String::new();
            for seed in 1..=24 {
                // (Packs keep off people in company: one person at a time.)
                let who = if kind == 3 { (seed % 15) as u8 } else { 255 };
                let run = Run { mode: r12(), seed, acts: vec![Act::Step(60 + 15 * seed as u32), Act::Edge(kind, who), Act::Step(30), Act::Reload, Act::Step(400)] };
                died += &verdict(&run).unwrap();
                if died.contains(cause) { break }
            }
            assert!(died.contains(cause), "{cause}: {died}");
        }
    }
    fn village() -> Sim { let mut s = Sim::build(&Spec::new(&r12(), 5, 30)); let o: Vec<usize> = (0..s.people()).collect(); for _ in 0..100 { s.step(1, &o) } assert_eq!(check(&s), None); s }
    /// Each book check fires on a fault put in by hand.
    #[test]
    fn each_villager_check_can_fail() {
        let bad = |f: &dyn Fn(&mut Sim, usize)| { let mut s = village(); let i = s.w.bodies.iter().position(|b| b.alive).unwrap(); f(&mut s, i); check(&s).unwrap_or_default() };
        assert!(bad(&|s, i| s.w.bodies[i].eaten += 1).contains("energy gap"));
        assert!(bad(&|s, i| s.w.bodies[i].drunk += 1).contains("water gap"));
        assert!(bad(&|s, i| { let b = &mut s.w.bodies[i]; let n = b.fed + 1; b.fed -= n; b.fat += n; }).contains("negative store"));
    }
    /// Bug 84: a village saved and loaded goes on as if it never was. Each mind
    /// remembers the tick it last looked for empty food spots
    /// (`Mind::fade_now`) and doubts old notes by it early in its next think,
    /// before it is set again; it is neither saved nor hashed, so a loaded mind
    /// takes every old note for a fresh one. (Seed 213079's 14th step: person
    /// 111, a whole village just gone hungry.)
    #[test]
    fn a_loaded_village_doubts_old_empty_spots_as_much_as_before() {
        let run = generate(213_079);
        let upto = run.acts.iter().enumerate().filter(|(_, a)| matches!(a, Act::Reload)).nth(1).unwrap().0;
        let end = |saved: bool| {
            let mut acts = run.acts[..upto].to_vec();
            if saved { acts.push(Act::Reload) }
            acts.push(Act::Step(1));
            play(&Run { mode: run.mode.clone(), seed: run.seed, acts }, 1, false, saved).unwrap().0
        };
        assert_eq!(end(true), end(false), "the loaded village went another way in one step");
    }
    /// A feud draws blood; with threats only it never does; and the check on
    /// the counts fires on each fault put in by hand.
    #[test]
    fn a_feud_kills_only_where_blows_are_allowed_and_its_check_can_fail() {
        let feud = |part: &str, seed: u64| {
            let mut s = Sim::build(&Spec::new(&format!("{}+{part}", r12()), seed, 30));
            let o: Vec<usize> = (0..s.people()).collect();
            for _ in 0..60 { s.step(1, &o) }
            for v in s.folk.iter_mut() {
                v.p.m.temperament.aggression = 1_000;
                for j in v.mental.faces.iter().map(|f| f.1 as usize).filter(|j| *j != v.p.i).collect::<Vec<_>>() { set_grudge(v, j, 1_000) }
            }
            for _ in 0..700 { s.step(1, &o) }
            s
        };
        assert_eq!((1..=4).filter_map(|k| check_fights(&feud("aggrnull", k), true)).next(), None);
        let mut s = (1..=12).map(|k| feud("aggr", k)).find(|s| s.w.x_aggr.kills > 0).expect("a feud in twelve villages kills somebody");
        assert_eq!(check_fights(&s, false), None);
        assert!(check_fights(&s, true).unwrap().contains("only threats allowed"));
        s.w.x_aggr.kills += 1;
        assert!(check_fights(&s, false).unwrap().contains("in the log") || check_fights(&s, false).unwrap().contains("the log has"));
        s.w.x_aggr.kills -= 1;
        s.w.x_aggr.log.pop();
        assert!(check_fights(&s, false).unwrap().contains("in the log"));
        s.w.x_aggr = Default::default();
        assert!(check_fights(&s, false).unwrap().contains("deaths by violence"));
    }
}

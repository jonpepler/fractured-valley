//! Villagers with their minds, in the mind lab's stand-in world
//! (`fv_mind_lab::wild`), which the sandbox can't reach yet.
//!
//! A seed picks a small village of the game's own people (`GAME_ARM`, with a random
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
use fv_mind_lab::wild::sim::{expand_mode, Sim, Spec, GAME_ARM};
#[cfg(test)]
use fv_mind_lab::wild::sim::trial3;
use fv_mind_lab::wild::world::{Cause, DEAD_BURN, DEAD_COLD, DEAD_DRY, DOWN, TICK};
use std::time::Instant;

#[derive(Clone, Copy, Debug)]
enum Act {
    Step(u32), Fire(i64, i64), Dry(u32), Reload,
    /// Bring a person (or, 255, everyone) to the edge of a death; the world
    /// does the rest. 0 famine, 1 thirst, 2 cold, 3 wounds and a pack beside
    /// them, 4 burns, 5 old age.
    Edge(u8, u8),
    /// For the rest of the run, the first other grown person alive is kept beside this one (5 m off),
    /// awake and downed too (so it can't flee the pack, which it otherwise does within the tick):
    /// company, which a pack keeps away from.
    Company(u8),
    /// Everyone quick to anger, with a full grudge against everyone they know.
    Feud,
}
#[derive(Clone, Debug)]
struct Run { mode: String, seed: u64, acts: Vec<Act> }

/// The people the game runs (the lead, 28 Dec: until then this soaked R12, which nobody plays
/// with), from the same constant as the game, in two small villages of eight and one wanderer.
fn people() -> String { expand_mode(&format!("{GAME_ARM}+{SMALL}")) }
const SMALL: &str = "small+v2+p8+w1";

fn generate(seed: u64) -> Run {
    let mut r = super::Rng(seed ^ 0x7e09_1e);
    let mut mode = people();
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
    // Fighting (WO23, 24 Dec): in the small villages, or, in a short run, in the
    // game's full ones (ten times the people).
    let ticks: u32 = acts.iter().map(|a| if let Act::Step(n) | Act::Dry(n) = a { *n } else { 0 }).sum();
    let fight: &str = r.pick(&["", "aggr", "aggr", "aggr", "aggrnull", "aggrnorm0"]);
    if !fight.is_empty() {
        if r.range(0, 1) == 0 && ticks < 1_500 { mode = mode.replacen(&people(), &expand_mode(GAME_ARM), 1) }
        mode += "+"; mode += fight;
        if r.range(0, 1) == 0 { acts.insert(1.min(acts.len()), Act::Feud) }
    }
    // Wounds that go bad, are drawn less or more deep, and falls (27 Dec). Drawn apart, and only
    // from here on, so that earlier seeds keep their runs.
    if seed >= 230_000 && fight == "aggr" { let more = super::Rng(seed ^ 0xbad1).pick(&["", "", "+bad1", "+bad3", "+bad3+stand", "+depthlo", "+depthhi+bad2"]); mode += more }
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
    // (`bad1` and its like: a wound can kill days after the blow, which the log then marks.)
    if a.kills + bits(8) != died { return Some(format!("{} kills, {} died later of a wound, {died} deaths by violence", a.kills, bits(8))) }
    None
}

/// Where person `i` can be set down alone, as a pack needs it (`World::predators`): the pack's
/// 150 m to anyone else awake and 60 m to a lit hearth, each plus a 20 m margin (170, 80), on the
/// same piece of land; the nearest such spot on eight bearings, out to 4 km in steps of 50 m.
fn alone_spot(s: &Sim, i: usize) -> Option<(i32, i32)> {
    use fv_mind_lab::wild::fixed::dist;
    use fv_mind_lab::wild::world::What;
    let w = &s.w;
    let (x0, y0) = (w.bodies[i].x, w.bodies[i].y);
    let piece = |x: i32, y: i32| w.land.get(w.terrain.patch_of(x, y)).copied();
    let home = piece(x0, y0);
    let (mx, my) = (w.terrain.w * fv_mind_lab::wild::terrain::PATCH, w.terrain.h * fv_mind_lab::wild::terrain::PATCH);
    let ok = |x: i32, y: i32| {
        x > 0 && y > 0 && x < mx && y < my && piece(x, y) == home
            && !w.bodies.iter().enumerate().any(|(j, o)| j != i && o.alive && !o.asleep && dist((o.x - x) as i64, (o.y - y) as i64) < 170)
            && !w.places.iter().any(|q| matches!(q.what, What::Hearth(_)) && q.lit && dist((q.x - x) as i64, (q.y - y) as i64) < 80)
    };
    const B: [(i32, i32); 8] = [(1000, 0), (707, 707), (0, 1000), (-707, 707), (-1000, 0), (-707, -707), (0, -1000), (707, -707)];
    (0..=80).flat_map(|k| B.iter().map(move |&(bx, by)| (x0 + bx * 50 * k / 1000, y0 + by * 50 * k / 1000))).find(|&(x, y)| ok(x, y))
}

/// `Act::Company`: the first other grown person alive (a carried child goes where its carer is) lies 5 m from person `i`, awake and downed.
fn keep_company(s: &mut Sim, i: usize) {
    let (x, y) = (s.w.bodies[i].x, s.w.bodies[i].y);
    if let Some(j) = (0..s.w.bodies.len()).find(|&j| j != i && s.w.bodies[j].alive && s.w.size(j) == 1000) { let o = &mut s.w.bodies[j]; o.x = x + 5; o.y = y; o.asleep = false; o.wounds = o.wounds.max(DOWN); }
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
    let mut company: Option<usize> = None;
    let step = |s: &mut Sim, n: u32, dry: bool, ticks: &mut u32, company: Option<usize>| -> Result<(), String> {
        let o = order(s);
        for _ in 0..n {
            if let Some(i) = company { keep_company(s, i) }
            if dry { s.w.weather.dry = 950; s.w.weather.wind = 90; s.w.weather.wet = false; }
            s.step(threads, &o); *ticks += 1;
            if *ticks % 5 == 0 { if let Some(e) = check(s) { return Err(format!("books: tick {ticks}: {e}")) } }
        }
        Ok(())
    };
    for a in &run.acts {
        match *a {
            Act::Step(n) => step(&mut s, n, false, &mut ticks, company)?,
            Act::Dry(n) => step(&mut s, n, true, &mut ticks, company)?,
            Act::Company(who) => company = Some(who as usize % s.w.bodies.len()),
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
                    // (3: the person is set down alone, the edge's premise: no one awake within
                    // 150 m, no lit hearth within 60 m, on the same land. With the body clock
                    // people are up in the evening, so where they stood was seldom alone.)
                    if kind == 3 { if let Some((ax, ay)) = alone_spot(&s, i) { s.w.bodies[i].x = ax; s.w.bodies[i].y = ay; } }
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
    /// The pushes really kill, each in its own way, and the books hold. The pack's edge sets the
    /// downed person down alone (no one awake within 150 m, out of a hearth's light), its premise:
    /// with the body clock people are up in the evening, and where they stood a pack found no one
    /// alone (1 Jan 2027). And its other half: the same downed person with company kept near is
    /// not taken.
    #[test]
    fn each_edge_kills_in_its_own_way() {
        let run = |kind: u8, who: u8, seed: u64, company: bool| {
            let mut acts = vec![Act::Step(60 + 15 * seed as u32), Act::Edge(kind, who)];
            if company { acts.push(Act::Company(who)) }
            acts.extend([Act::Step(30), Act::Reload, Act::Step(400)]);
            Run { mode: people(), seed, acts }
        };
        for (kind, cause) in [(0u8, "Hunger"), (1, "Thirst"), (2, "Cold"), (3, "Predator"), (4, "Fire"), (5, "Old")] {
            let mut died = String::new();
            for seed in 1..=24 {
                // (Packs keep off people in company: one person at a time.)
                let who = if kind == 3 { (seed % 15) as u8 } else { 255 };
                died += &verdict(&run(kind, who, seed, false)).unwrap();
                if died.contains(cause) {
                    println!("{cause}: first at seed {seed}");
                    if kind == 3 {
                        let with = verdict(&run(kind, who, seed, true)).unwrap();
                        assert!(!with.contains(cause), "seed {seed}, company kept near, still taken: {with}");
                    }
                    break
                }
            }
            assert!(died.contains(cause), "{cause}: {died}");
        }
    }
    /// Every part the villagers' rules know (`Setup::of`'s names, read from the source, so that a
    /// new one is covered from the day it's there).
    fn every_part() -> Vec<&'static str> {
        let source = include_str!("../../mind-lab/src/wild/sim.rs");
        let parts: Vec<&str> = source.lines().filter_map(|l| l.strip_prefix("                \"")?.split_once("\" =>")).map(|(names, _)| names).flat_map(|n| n.split("\" | \"")).collect();
        assert!(parts.len() > 150 && ["bad1", "stand", "ill24", "kin2"].iter().all(|p| parts.contains(p)), "{} parts found: is the list still written the same way?", parts.len());
        parts
    }
    /// A village through every kind of death and, where people fight, a feud, saved in between and
    /// `after` ticks later. Each load must give the saved hash, and the village play on the same.
    fn saved_and_loaded(mode: &str, seed: u64, after: u32) -> Result<String, String> {
        let mut acts = vec![Act::Step(60)];
        if mode.split('+').any(|p| p == "aggr") { acts.extend([Act::Feud, Act::Step(240), Act::Reload]) }
        for kind in 0..6 { acts.extend([Act::Edge(kind, (seed as u8 * 3 + kind * 2) % 20), Act::Step(15)]) }
        acts.extend([Act::Reload, Act::Step(after), Act::Reload, Act::Step(60)]);
        let run = Run { mode: mode.into(), seed, acts };
        std::panic::catch_unwind(|| {
            let (a, stats) = play(&run, 1, false, true)?;
            if a != play(&run, 1, false, false)?.0 { return Err("plays on differently once loaded".to_string()) }
            Ok(stats)
        }).unwrap_or_else(|p| Err(format!("panic: {:?}", p.downcast_ref::<String>().map(String::as_str).or(p.downcast_ref::<&str>().copied()))))
    }
    /// Run them all, four at a time; what went wrong.
    fn all_saved(runs: &[(String, u64, u32)]) -> Vec<String> {
        let next = std::sync::atomic::AtomicUsize::new(0);
        let bad = std::sync::Mutex::new(vec![]);
        std::thread::scope(|s| for _ in 0..4 { s.spawn(|| while let Some((mode, seed, after)) = runs.get(next.fetch_add(1, std::sync::atomic::Ordering::Relaxed)) {
            if let Err(e) = saved_and_loaded(mode, *seed, *after) { bad.lock().unwrap().push(format!("{mode}, village {seed}: {e}")) }
        }); });
        bad.into_inner().unwrap()
    }
    /// WO23's ask (27 Dec): what the hash covers but a save keeps only under a switch must not be
    /// written while that switch is off. So each part of the rules alone, and on top of the recipe.
    #[test]
    fn a_village_with_any_part_of_the_rules_can_be_saved() {
        const BARE: &str = "once+sight+rh0+cons+free+grow+chores+small+v2+p8+w1";
        let runs: Vec<_> = every_part().iter().flat_map(|p| {
            // (`kin2` is about children: it can't run without births.)
            let alone = if *p == "kin2" { format!("{BARE}+births+kin2") } else { format!("{BARE}+{p}") };
            [(alone, 1, 240), (format!("{}+{p}", people()), 1, 240)]
        }).collect();
        let bad = all_saved(&runs);
        assert!(bad.is_empty(), "{} of {} failed:\n{}", bad.len(), runs.len(), bad.join("\n"));
    }
    /// The same for what fighting adds, over eleven days: a wound gone bad kills days after the blow
    /// (it was counted in a record saved only with `ill24`: such a save didn't load, until `b36e7e7`).
    #[test]
    fn a_village_whose_wounds_go_bad_can_be_saved() {
        const BARE: &str = "once+sight+rh0+cons+free+grow+chores+small+v2+p8+w1";
        let mut runs = vec![];
        for extra in ["", "+bad1", "+bad2", "+bad3", "+bad3+badhi", "+depthlo", "+depthhi", "+bad3+depthlo+stand", "+bad3+birth24+ill24+accid24+emig24"] {
            for seed in [1, 2] { runs.push((format!("{BARE}+aggr{extra}"), seed, 4_000)); runs.push((format!("{}+aggr{extra}", people()), seed, 4_000)) }
        }
        let bad = all_saved(&runs);
        assert!(bad.is_empty(), "{} of {} failed:\n{}", bad.len(), runs.len(), bad.join("\n"));
    }
    fn village() -> Sim { let mut s = Sim::build(&Spec::new(&people(), 5, 30)); let o: Vec<usize> = (0..s.people()).collect(); for _ in 0..100 { s.step(1, &o) } assert_eq!(check(&s), None); s }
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
        // (With the people the seed was found with: with others it is another village.)
        let mut run = generate(213_079);
        run.mode = format!("{}+emptyfade+harmwalk+birth24+ill24", trial3("T3-aggr").unwrap());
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
            let mut s = Sim::build(&Spec::new(&format!("{}+{part}", people()), seed, 30));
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

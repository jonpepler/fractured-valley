//! Villagers with their minds, in the mind lab's stand-in world
//! (`fv_mind_lab::wild`), which the sandbox can't reach yet.
//!
//! A seed picks a small village's rule set (the lab's own R12, with a random
//! choice of the ways to die, and of fighting), then a list of steps, fires
//! lit beside the hut, dry windy weather, and saves. Checked every few ticks:
//! each living body's energy and water books are exact, its stores are not
//! negative, and it is inside the map. At the end the same run is played
//! again never saved, on another number of threads and with the people taken
//! in another order: the lab promises the same world, to the bit.
use fv_mind_lab::wild::save::{load, save};
use fv_mind_lab::wild::sim::{Sim, Spec, FIXES10B, FIXES15, FIXES4, FIXES5, FIXES6, FIXES7, FIXES8, FIXES9D, R_PARTS};
use std::time::Instant;

#[derive(Clone, Copy, Debug)]
enum Act { Step(u32), Fire(i64, i64), Dry(u32), Reload }
#[derive(Clone, Debug)]
struct Run { mode: String, seed: u64, acts: Vec<Act> }

fn r12() -> String { format!("once+sight+rh0+cons+free+grow+chores+small+v2+p8+w1+{R_PARTS}+{FIXES4}+{FIXES5}+arousal2+{FIXES6}+{FIXES7}+{FIXES8}+{FIXES9D}+{FIXES10B}+{FIXES15}+cap24+bfast") }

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
        let day = (86_400 / fv_mind_lab::wild::world::TICK) as u32;
        acts = vec![Act::Step(20 * day), Act::Reload, Act::Step(20 * day), Act::Reload, Act::Fire(150, 0), Act::Step(day), Act::Reload, Act::Step(19 * day)];
    }
    Run { mode, seed: r.range(1, 1 << 16), acts }
}

fn check(s: &Sim) -> Option<String> {
    for (i, b) in s.w.bodies.iter().enumerate().filter(|(_, b)| b.alive) {
        if b.energy_gap() != 0 { return Some(format!("person {i}: energy gap {} J", b.energy_gap())) }
        if b.water_gap() != 0 { return Some(format!("person {i}: water gap {} ml", b.water_gap())) }
        if b.fed < 0 || b.fat < 0 { return Some(format!("person {i}: negative store, fed {} fat {}", b.fed, b.fat)) }
    }
    None
}

fn play(run: &Run, threads: usize, reversed: bool, reloads: bool) -> Result<(u64, String), String> {
    let mut s = Sim::build(&Spec::new(&run.mode, run.seed, 90));
    let order = |s: &Sim| -> Vec<usize> { let mut o: Vec<usize> = (0..s.people()).collect(); if reversed { o.reverse() } o };
    let (mut ticks, mut fires) = (0u32, 0);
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
            Act::Reload => if reloads {
                let h = s.state_hash();
                let l = load(&save(&mut s, &[])).map_err(|e| format!("load: {e}"))?;
                if l.sim.state_hash() != h { return Err("reload_hash: the loaded village hashes differently at once".into()) }
                s = l.sim;
            },
        }
        if let Some(e) = check(&s) { return Err(format!("books: tick {ticks}: {e}")) }
    }
    let alive = s.w.bodies.iter().filter(|b| b.alive).count();
    let stats = format!("{ticks} ticks, {} slots, {alive} alive, {} born, {} died, {fires} fires lit, eaten {} MJ, drunk {} l", s.people(), s.w.ext3.births.len(), s.w.ext3.deaths.len(), s.w.bodies.iter().map(|b| b.eaten).sum::<i64>() / 1_000_000, s.w.bodies.iter().map(|b| b.drunk).sum::<i64>() / 1_000);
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
    fn village() -> Sim { let mut s = Sim::build(&Spec::new(&r12(), 5, 30)); let o: Vec<usize> = (0..s.people()).collect(); for _ in 0..100 { s.step(1, &o) } assert_eq!(check(&s), None); s }
    /// Each book check fires on a fault put in by hand.
    #[test]
    fn each_villager_check_can_fail() {
        let bad = |f: &dyn Fn(&mut Sim, usize)| { let mut s = village(); let i = s.w.bodies.iter().position(|b| b.alive).unwrap(); f(&mut s, i); check(&s).unwrap_or_default() };
        assert!(bad(&|s, i| s.w.bodies[i].eaten += 1).contains("energy gap"));
        assert!(bad(&|s, i| s.w.bodies[i].drunk += 1).contains("water gap"));
        assert!(bad(&|s, i| { let b = &mut s.w.bodies[i]; let n = b.fed + 1; b.fed -= n; b.fat += n; }).contains("negative store"));
    }
}

//! Why people walk: from day `FROM` to day `DAYS`, each walking tick of a living person is put down
//! to the reason its mind gave at its last think (the first words of `Report::why`), with its act,
//! and the mean need levels while walking. `cargo run --release --example wild_walks -- MODE SEED FROM DAYS`
use fv_mind_lab::wild::sense::{Act, Posture};
use fv_mind_lab::wild::sim::{Sim, Spec, FIXES4, R};
use fv_mind_lab::wild::world::{DAY_S, TICK};
use std::collections::BTreeMap;
fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let label = a.first().cloned().unwrap_or("R".into());
    let mode = match label.as_str() { "R" => R.to_string(), "R2" => format!("{R}+{FIXES4}"), x if x.starts_with("R+") => format!("{R}{}", &x[1..]), x if x.starts_with("R2+") => format!("{R}+{FIXES4}{}", &x[2..]), x => x.to_string() };
    let seed: u64 = a.get(1).and_then(|x| x.parse().ok()).unwrap_or(1);
    let from: u64 = a.get(2).and_then(|x| x.parse().ok()).unwrap_or(12);
    let days: u64 = a.get(3).and_then(|x| x.parse().ok()).unwrap_or(16);
    let mut s = Sim::build(&Spec::new(&mode, seed, days as u32));
    let order: Vec<usize> = (0..s.folk.len()).collect();
    let mut why: BTreeMap<String, u64> = BTreeMap::new();
    let mut acts: BTreeMap<&str, u64> = BTreeMap::new();
    let (mut n, mut th, mut hu, mut fa, mut dark) = (0u64, 0i64, 0i64, 0i64, 0u64);
    for t in 0..days * DAY_S / TICK {
        s.step(4, &order);
        if t < from * DAY_S / TICK { continue; }
        for (i, b) in s.w.bodies.iter().enumerate() {
            if !b.alive || !matches!(b.posture, Posture::Walking | Posture::Running) { continue; }
            let v = &s.folk[i];
            let w = v.p.m.last.why.split(|c: char| c == '(' || c == ':').next().unwrap_or("").split_whitespace().take(3).collect::<Vec<_>>().join(" ");
            *why.entry(w).or_default() += 1;
            *acts.entry(match b.act { Act::WalkTo(_) => "walk to", Act::Walk { .. } => "walk", Act::Flee { .. } => "flee", Act::Strike(_) => "strike", Act::Eat(_) => "eat", Act::Drink(_) => "drink", Act::PickUp(_) => "pick up", _ => "other" }).or_default() += 1;
            n += 1; th += v.mental.needs[0] as i64; hu += v.mental.needs[1] as i64; fa += v.p.m.mods.fatigue as i64;
            if v.mental.dark_since > 0 { dark += 1; }
        }
    }
    let nd = (days - from) as f64;
    let alive = s.w.bodies.iter().filter(|b| b.alive).count();
    println!("{label} seed {seed}, days {from}-{days}: {:.1} walking hours a living person-day (alive at the end {alive}); in the dark {:.0}%; mean thirst {} hunger {} fatigue {} while walking", n as f64 * TICK as f64 / 3600.0 / nd / alive.max(1) as f64, dark as f64 * 100.0 / n.max(1) as f64, th / n.max(1) as i64, hu / n.max(1) as i64, fa / n.max(1) as i64);
    let mut v: Vec<_> = why.into_iter().collect(); v.sort_by_key(|x| std::cmp::Reverse(x.1));
    for (w, c) in v.iter().take(12) { println!("  {:5.1}%  {w}", *c as f64 * 100.0 / n.max(1) as f64); }
    println!("  acts: {:?}", acts.iter().map(|(k, c)| format!("{k} {:.0}%", *c as f64 * 100.0 / n.max(1) as f64)).collect::<Vec<_>>());
}

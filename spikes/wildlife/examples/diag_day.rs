//! One animal's day, line by line where its reason changes: CKPT SKIP_DAYS ID DAYS.
use fv_wildlife::{save::load_run, units::*};
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let (mut s, mut b) = load_run(&std::fs::read(&a[1]).unwrap()).expect("ckpt");
    let n = |i: usize| a[i].parse::<u32>().unwrap();
    for _ in 0..n(2) * DAY { s.step(&mut b); }
    let mut last = String::new(); let mut since = s.tick;
    for _ in 0..n(4) * DAY { s.step(&mut b);
        let Some(i) = s.index_of(n(3)) else { println!("gone"); break }; let x = &s.animals[i];
        let Some(w) = b.minds.iter().find(|w| w.id == n(3)) else { continue };
        let k = format!("{} | {} search {}", format!("{:?}", x.intent).chars().take_while(|c| *c != '{').collect::<String>(), w.mind.last.why.chars().take(90).collect::<String>(), w.quest.is_some());
        if k != last { if w.mind.last.why.contains("what I see") { println!("     seen {:?}", w.mind.last.percepts.iter().map(|p| (p.entity, p.kind, p.x, p.y)).collect::<Vec<_>>()); } println!("  {} ticks | {:5.2} h fat {} arousal {} stress {} searched {} m at {},{} avg {} {k}", s.tick - since, (s.tick % DAY) as f64 / 240., x.condition(), w.mind.mods.arousal, w.mind.mods.stress, w.searched / 100, x.x / 800, x.y / 800, w.rate_avg); last = k; since = s.tick; } }
}

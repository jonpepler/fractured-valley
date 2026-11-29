//! Round 2, stage 4: trace one hunter's choices (exploration).
//! `cargo run --release --example stage4_trace -- seed arm(0 planned,1 alone) who ticks`
use fv_mind_lab::hunt::runs4::*;

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let seed: u64 = a.get(1).and_then(|x| x.parse().ok()).unwrap_or(1);
    let arm = if a.get(2).map(|x| x == "1").unwrap_or(false) { Arm::Alone } else { Arm::Planned };
    let who: usize = a.get(3).and_then(|x| x.parse().ok()).unwrap_or(0);
    let ticks: u32 = a.get(4).and_then(|x| x.parse().ok()).unwrap_or(40);
    let set: usize = std::env::var("FV_SET").ok().and_then(|x| x.parse().ok()).unwrap_or(1); let c = Case4::new(seed, set, arm, true);
    let mut v = build4(&c);
    let order: Vec<usize> = (0..4).collect();
    for _ in 0..ticks {
        v.step(1, &order);
        let p = &v.folk[who];
        let m = &p.m;
        let hp = p.hunt.as_ref().unwrap().plan.as_ref().map(|h| h.node);
        let node = hp.unwrap_or(0);
        println!("t{:>3} at {:?} deer {:?} intent {:?} plan {:?} act {} felt {} focus {} contest {:?} opt {:?} | {} | stress {} thirst {}", v.w.tick, (v.w.people[who].x, v.w.people[who].y), (v.w.deer[0].x, v.w.deer[0].y), m.held.intent, hp, m.st.get(node), m.felt(&m.store, node), m.mods.focus, m.last.contest, m.last.option, m.last.why, m.mods.stress, v.w.people[who].thirst);
        if std::env::var("FV_SCORES").is_ok() { for &(n, a, f) in &m.last.scores { println!("      place {} act {a} felt {f}", m.name(n)); } }
    }

}
// (scores printed by the main loop when FV_SCORES is set)

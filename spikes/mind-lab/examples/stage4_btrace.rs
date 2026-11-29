//! Round 2, stage 4: trace the betrayal with procedures (exploration). `-- seed lean(0..3) who ticks routes`
use fv_mind_lab::hunt::runs::*;
use fv_mind_lab::hunt::runs4::*;
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let g = |i: usize, d: u64| a.get(i).and_then(|x| x.parse().ok()).unwrap_or(d);
    let (seed, lean, who, ticks, routes) = (g(1, 1), g(2, 1) as usize, g(3, 0) as usize, g(4, 160) as u32, g(5, 1) == 1);
    let c = BCase::new(seed, 1, LEANS[lean]);
    let mut v = build_betrayal4(&c, routes);
    let order: Vec<usize> = (0..4).collect();
    for _ in 0..ticks {
        v.step(1, &order);
        let p = &v.folk[who]; let m = &p.m; let h = p.hunt.as_ref().unwrap();
        let ppl: Vec<(i32, i32)> = v.w.people.iter().map(|q| (q.x, q.y)).collect();
        println!("t{:>3} {:?} intent {:?} plan {:?} contest {:?} opt {:?} resp {:?} | {} | thirst {} stress {}", v.w.tick, ppl, m.held.intent, h.plan.as_ref().map(|x| (x.node, x.role, x.at, x.signal)), m.last.contest, m.last.option, m.held.response, m.last.why, v.w.people[who].thirst, m.mods.stress);
    }
    for p in &v.folk { if let Some(s4) = p.hunt.as_ref().unwrap().s4.as_ref() { println!("{} plans {:?} route {:?}", p.i, s4.log.plans, s4.proc.as_ref().map(|x| x.route.clone())); } }
    for l in v.w.log.iter().filter(|l| !l.1.contains("drinks")) { println!("{:?}", l); }
}

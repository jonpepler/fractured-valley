//! Round 2, stage 4: a quick sweep of the hunt arms (exploration; the tests hold the claims).
//! `cargo run --release --example stage4_sweep -- 50`
use fv_mind_lab::hunt::runs4::*;
fn main() {
    let n: u64 = std::env::args().nth(1).and_then(|a| a.parse().ok()).unwrap_or(50);
    let set: usize = std::env::args().nth(2).and_then(|a| a.parse().ok()).unwrap_or(1);
    for (name, arm, routes, procs, rules, every) in [("planned, routes", Arm::Planned, true, true, true, 1), ("planned, no routes", Arm::Planned, false, true, true, 1), ("alone", Arm::Alone, false, true, true, 1), ("alone, routes", Arm::Alone, true, true, true, 1),
        ("r1 layer planned", Arm::Planned, false, false, true, 1), ("r1 layer alone", Arm::Alone, false, false, true, 1)] {
        let (mut caught, mut eff, mut x) = (0, 0u64, Extra::default());
        for seed in 1..=n {
            let mut c = Case4::new(seed, set, arm, routes); c.procs = procs; c.rules = rules; c.every = every;
            let (o, e, _) = hunt4(&c);
            if o.caught.is_some() { caught += 1; } eff += o.effort as u64;
            x.entered += e.entered; x.re_entered += e.re_entered; for k in 0..5 { x.left[k] += e.left[k]; } for k in 0..4 { x.plans[k] += e.plans[k]; } x.plan_fuel += e.plan_fuel; x.won += e.won; x.lost += e.lost; x.ops += e.ops; x.proc_ticks += e.proc_ticks;
        }
        println!("{name:<22} caught {caught:>3}/{n} effort {:>4} | entered {} re {} left {:?} plans {:?} fuel {} won {} lost {} ops/tick {}", eff / n, x.entered, x.re_entered, x.left, x.plans, x.plan_fuel / (x.plans.iter().sum::<u32>().max(1) as u64), x.won, x.lost, x.ops / x.proc_ticks.max(1) as u64);
    }
}

//! Round 2, stage 4: the studies, one row per valley, written as CSVs.
//! `cargo run --release --example stage4_study -- [valleys] [out dir]`
//! (defaults: 300 valleys; `out/stage4`). The note's tables are printed and recomputable from the CSVs.

use fv_mind_lab::hunt::procs::LEFT_THIRST;
use fv_mind_lab::hunt::runs::{BCase, Outcome, LEANS};
use fv_mind_lab::hunt::runs4::*;
use fv_mind_lab::people::world::Event;
use std::fmt::Write as _;

/// Run `f` over seeds 1..=n on 4 threads; rows come back in seed order.
fn par<T: Send>(n: u64, f: impl Fn(u64) -> T + Sync) -> Vec<T> {
    let seeds: Vec<u64> = (1..=n).collect();
    let chunk = seeds.len().div_ceil(4).max(1);
    std::thread::scope(|s| {
        let hs: Vec<_> = seeds.chunks(chunk).map(|c| { let f = &f; s.spawn(move || c.iter().map(|&x| f(x)).collect::<Vec<T>>()) }).collect();
        hs.into_iter().flat_map(|h| h.join().unwrap()).collect()
    })
}

fn row(o: &Outcome, x: &Extra) -> String {
    format!("{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{}", x.stress_sum / x.person_ticks.max(1) as u64, x.stress_max, o.joiners,
        o.caught.is_some() as u8, o.caught.map_or(-1, |c| c.0 as i64), o.caught.map_or(-1, |c| c.1 as i64), o.effort, o.deer_ran, o.joined, o.declined, o.silent,
        x.entered, x.re_entered, x.left[0], x.left[1], x.left[2], x.left[3], x.left[4], x.plans[0], x.plans[1], x.plans[2], x.plans[3], x.plan_fuel, x.won, x.lost, x.ops, x.proc_ticks, x.idle_ticks)
}
const HEAD: &str = "mean_stress,peak_stress,joiners,caught,tick,catcher,effort,deer_ran,joined,declined,silent,entered,re_entered,left_thirst,left_fear,left_place,left_intent,left_asleep,plans_direct,plans_around,plans_refused,plans_failed,plan_fuel,won,lost,ops,proc_ticks,idle_proc_ticks";

fn sign(name: &str, a: &[bool], b: &[bool]) {
    let (mut ao, mut bo, mut both) = (0, 0, 0);
    for (x, y) in a.iter().zip(b) { match (x, y) { (true, true) => both += 1, (true, false) => ao += 1, (false, true) => bo += 1, _ => {} } }
    println!("  {name}: {} against {} of {}; both {both}, only the first {ao}, only the second {bo}; sign test p = {:.4}", a.iter().filter(|&&x| x).count(), b.iter().filter(|&&x| x).count(), a.len(), sign_test(ao, bo));
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let n: u64 = a.get(1).and_then(|x| x.parse().ok()).unwrap_or(300);
    let dir = a.get(2).cloned().unwrap_or("out/stage4".into());
    std::fs::create_dir_all(&dir).unwrap();
    let save = |name: &str, s: &str| std::fs::write(format!("{dir}/{name}"), s).unwrap();

    // ---------------------------------------------------------------- 1. the main comparison
    // Arms: (name, arm, routes, procedures). The first two are the pass.
    // (name, arm, routes, procedures, deer as food, procedure as context). The first two are the pass;
    // the last six are the sensitivity runs the review asked for.
    let arms: [(&str, Arm, bool, bool, bool, bool); 12] = [("planned", Arm::Planned, true, true, true, true), ("alone", Arm::Alone, false, true, true, true), ("planned_no_routes", Arm::Planned, false, true, true, true),
        ("alone_routes", Arm::Alone, true, true, true, true), ("round1_layer_planned", Arm::Planned, false, false, true, true), ("round1_layer_alone", Arm::Alone, false, false, true, true),
        ("planned_not_food", Arm::Planned, true, true, false, true), ("alone_not_food", Arm::Alone, false, true, false, true), ("planned_no_context", Arm::Planned, true, true, true, false), ("alone_no_context", Arm::Alone, false, true, true, false),
        ("round1_layer_planned_not_food", Arm::Planned, false, false, false, true), ("round1_layer_alone_not_food", Arm::Alone, false, false, false, true)];
    let mut csv = format!("seed,arm,{HEAD}\n");
    let mut caught: Vec<Vec<bool>> = vec![vec![]; arms.len()];
    let res = par(n, |seed| arms.iter().map(|&(_, arm, routes, procs, food, context)| { let mut c = Case4::new(seed, 1, arm, routes); c.procs = procs; c.food = food; c.context = context; let (o, x, _) = hunt4(&c); (o, x) }).collect::<Vec<_>>());
    let mut tot: Vec<(u64, u64, u64, u64, Extra)> = vec![(0, 0, 0, 0, Extra::default()); arms.len()];
    for (k, r) in res.iter().enumerate() { for (j, (o, x)) in r.iter().enumerate() {
        writeln!(csv, "{},{},{}", k + 1, arms[j].0, row(o, x)).unwrap();
        caught[j].push(o.caught.is_some());
        let t = &mut tot[j]; t.0 += o.effort as u64; t.1 += o.caught.map_or(0, |c| c.0 as u64); t.2 += o.deer_ran as u64; t.3 += o.joined as u64;
        for i in 0..5 { t.4.left[i] += x.left[i]; } for i in 0..4 { t.4.plans[i] += x.plans[i]; } t.4.plan_fuel += x.plan_fuel; t.4.entered += x.entered; t.4.re_entered += x.re_entered; t.4.won += x.won; t.4.lost += x.lost; t.4.exposed += x.exposed;
    } }
    save("04-hunt-main.csv", &csv);
    println!("1. The main comparison, {n} valleys (seeded temperaments), agreed rules:");
    for (j, (name, ..)) in arms.iter().enumerate() {
        let c = caught[j].iter().filter(|&&x| x).count() as u64;
        let t = &tot[j];
        println!("  {name:<22} caught {c:>3} ({}‰) | mean catch tick {} | cells walked a hunt {} | per catch {} | deer ran {} ticks | entered {} re-entered {} | left {:?} | plans d/a/r/f {:?}, mean fuel {} | role won {} lost {}",
            c * 1000 / n, t.1 / c.max(1), t.0 / n, t.0 / c.max(1), t.2 / n, t.4.entered, t.4.re_entered, t.4.left, t.4.plans, t.4.plan_fuel / (t.4.plans.iter().sum::<u32>() as u64).max(1), t.4.won, t.4.lost);
    }
    sign("PASS? planned (with routes) against alone", &caught[0], &caught[1]);
    sign("planned without routes against alone", &caught[2], &caught[1]);
    sign("planned with routes against without", &caught[0], &caught[2]);
    sign("alone with routes against alone", &caught[3], &caught[1]);
    sign("round 1's layer, planned against alone", &caught[4], &caught[5]);
    sign("deer not food: planned against alone", &caught[6], &caught[7]);
    sign("no context injection: planned against alone", &caught[8], &caught[9]);
    sign("round 1's layer, deer not food: planned against alone", &caught[10], &caught[11]);
    // (Review) Only valleys where someone joined Ash's plan.
    let some: Vec<usize> = (0..n as usize).filter(|&i| res[i][0].0.joiners > 0).collect();
    sign(&format!("planned against alone, only the {} valleys where someone joined", some.len()), &some.iter().map(|&i| caught[0][i]).collect::<Vec<_>>(), &some.iter().map(|&i| caught[1][i]).collect::<Vec<_>>());
    for k in 0..4 { let v: Vec<usize> = (0..n as usize).filter(|&i| res[i][0].0.joiners as usize == k).collect(); println!("  people who joined {k}: {} valleys, planned caught {}, alone caught {}", v.len(), v.iter().filter(|&&i| caught[0][i]).count(), v.iter().filter(|&&i| caught[1][i]).count()); }

    // ---------------------------------------------------------------- 2. temperament
    let mut csv = format!("seed,set,arm,{HEAD}\n");
    println!("2. Temperament sets (calm, seeded, reactive), {n} valleys:");
    for (name, arm, routes) in [("planned", Arm::Planned, true), ("alone", Arm::Alone, false)] {
        let res = par(n, |seed| (0..3).map(|set| hunt4(&Case4::new(seed, set, arm, routes))).map(|(o, x, _)| (o, x)).collect::<Vec<_>>());
        let mut by: Vec<Vec<bool>> = vec![vec![]; 3];
        let mut lt = [[0u32; 5]; 3]; let mut pl = [[0u32; 4]; 3]; let mut stv = [(0u64, 0u64, 0i64); 3];
        for (k, r) in res.iter().enumerate() { for (set, (o, x)) in r.iter().enumerate() {
            writeln!(csv, "{},{set},{name},{}", k + 1, row(o, x)).unwrap();
            by[set].push(o.caught.is_some()); for i in 0..5 { lt[set][i] += x.left[i]; } for i in 0..4 { pl[set][i] += x.plans[i]; }
            stv[set].0 += x.stress_sum; stv[set].1 += x.person_ticks as u64; stv[set].2 += x.stress_max as i64;
        } }
        let ident = (0..n as usize).filter(|&i| by[0][i] == by[1][i] && by[1][i] == by[2][i]).count();
        let sig: Vec<String> = res.iter().map(|r| r.iter().map(|(o, _)| format!("{:?}", o.caught)).collect::<Vec<_>>().join("/")).collect();
        let same = (0..n as usize).filter(|&i| { let v: Vec<&str> = sig[i].split('/').collect(); v[0] == v[1] && v[1] == v[2] }).count();
        for set in 0..3 { println!("  {name:<8} set {set}: caught {} | left {:?} | plans d/a/r/f {:?} | mean stress {} (mean of each hunt's peak {})", by[set].iter().filter(|&&x| x).count(), lt[set], pl[set], stv[set].0 / stv[set].1.max(1), stv[set].2 / n as i64); }
        println!("  {name:<8}: same caught-or-not in all three sets {ident}/{n}; identical outcome (tick and catcher) {same}/{n}");
        sign(&format!("{name}: calm against reactive"), &by[0], &by[2]);
    }
    save("04-hunt-temperament.csv", &csv);

    // ---------------------------------------------------------------- 3. thirst during a hunt
    let mut csv = String::from("seed,thirst,bryn_joined,bryn_left_for_thirst,bryn_drank,bryn_held_at_end,caught\n");
    println!("3. Thirst: Bryn made thirsty at tick 12 (planned hunts with routes), {n} valleys:");
    for dose in [0, 600, 950] {
        let res = par(n, |seed| {
            let evs = if dose > 0 { vec![(12, Event::SetThirst { who: 1, v: dose })] } else { vec![] };
            let (o, _, v) = hunt4_ev(&Case4::new(seed, 1, Arm::Planned, true), &evs);
            let b = &v.folk[1]; let h = b.hunt.as_ref().unwrap();
            let joined = h.log.decisions.iter().any(|d| d.2);
            let left_thirst = h.s4.as_ref().unwrap().log.left.iter().any(|l| l.1 == LEFT_THIRST && l.0 >= 12);
            let held = b.m.held.intent.is_some() && h.plan.as_ref().map(|p| p.node) == b.m.held.intent;
            (joined, left_thirst, v.w.people[1].drinks > 0, held, o.caught.is_some())
        });
        let j: Vec<_> = res.iter().filter(|r| r.0).collect();
        for (k, r) in res.iter().enumerate() { writeln!(csv, "{},{dose},{},{},{},{},{}", k + 1, r.0 as u8, r.1 as u8, r.2 as u8, r.3 as u8, r.4 as u8).unwrap(); }
        println!("  thirst {dose:>3}: Bryn joined in {}; of those it left its role for water in {}, drank in {}, still held the plan at the end in {}; caught {}",
            j.len(), j.iter().filter(|r| r.1).count(), j.iter().filter(|r| r.2).count(), j.iter().filter(|r| r.3).count(), res.iter().filter(|r| r.4).count());
    }
    save("04-hunt-thirst.csv", &csv);

    // ---------------------------------------------------------------- 4. lone hunting by thinking rate
    let mut csv = String::from("seed,rules,every,procedures,caught,tick,effort,thinks,visits,proc_ticks,idle_proc_ticks\n");
    println!("4. Lone hunting by thinking rate, {n} valleys (stage 3, round 1's rules and layer: 74% every tick, 54% every 4):");
    let mut keep: Vec<(String, Vec<bool>)> = vec![];
    for rules in [false, true] { for procs in [false, true] { for every in [1u32, 4] {
        let res = par(n, |seed| { let mut c = Case4::new(seed, 1, Arm::Alone, false); c.rules = rules; c.procs = procs; c.food = procs; c.every = every; let (o, x, _) = hunt4(&c); (o, x) });
        let mut th = 0u64; let mut vi = 0u64; let mut it = 0u64; let mut pt = 0u64;
        for (k, (o, x)) in res.iter().enumerate() {
            writeln!(csv, "{},{},{every},{},{},{},{},{},{},{},{}", k + 1, if rules { "agreed" } else { "round1" }, procs as u8, o.caught.is_some() as u8, o.caught.map_or(-1, |c| c.0 as i64), o.effort, x.thinks, x.visits, x.proc_ticks, x.idle_ticks).unwrap();
            th += x.thinks as u64; vi += x.visits; it += x.idle_ticks as u64; pt += x.proc_ticks as u64;
        }
        let c: Vec<bool> = res.iter().map(|r| r.0.caught.is_some()).collect();
        println!("  {} rules, {}, every {every}: caught {} ({}‰); thinks a hunt {}, link visits a hunt {}; procedure ticks {} of which between thinks {}",
            if rules { "agreed" } else { "round 1" }, if procs { "procedures" } else { "round 1's layer (deer not food)" }, c.iter().filter(|&&x| x).count(), c.iter().filter(|&&x| x).count() as u64 * 1000 / n, th / n, vi / n, pt / n, it / n);
        keep.push((format!("{rules}/{procs}/{every}"), c));
    } } }
    let g = |k: &str| keep.iter().find(|x| x.0 == k).unwrap().1.clone();
    sign("round 1 rules, procedures: every 1 against every 4", &g("false/true/1"), &g("false/true/4"));
    sign("round 1 rules, every 4: procedures against round 1's layer", &g("false/true/4"), &g("false/false/4"));
    sign("agreed rules, procedures: every 1 against every 4", &g("true/true/1"), &g("true/true/4"));
    save("04-hunt-rate.csv", &csv);

    // ---------------------------------------------------------------- 5. the cost a procedure saves
    let mut csv = String::from("seed,steer,caught,trace_hash,plan_calls,plan_fuel,steer_fuel,ops,proc_ticks,brain_us\n");
    println!("5. Following a planned route against steering every step (re-planning every tick), planned hunts with routes, {n} valleys:");
    let res = par(n, |seed| [0u8, 1, 2].map(|steer| { let mut c = Case4::new(seed, 1, Arm::Planned, true); c.steer = steer; let (o, x, _) = hunt4(&c); (o, x) }));
    let (mut same, mut same2, mut f, mut s, mut ops, mut pt, mut ns) = (0, 0, [0u64; 3], [0u64; 3], [0u64; 3], [0u64; 3], [0u64; 3]);
    let mut cs: Vec<Vec<bool>> = vec![vec![], vec![], vec![]];
    for (k, r) in res.iter().enumerate() {
        if r[0].1.trace_hash == r[1].1.trace_hash { same += 1; }
        if r[0].1.trace_hash == r[2].1.trace_hash { same2 += 1; }
        for (j, (o, x)) in r.iter().enumerate() {
            writeln!(csv, "{},{j},{},{:#x},{},{},{},{},{},{}", k + 1, o.caught.is_some() as u8, x.trace_hash, x.plans.iter().sum::<u32>(), x.plan_fuel, x.steer_fuel, x.ops, x.proc_ticks, x.brain_ns / 1000).unwrap();
            f[j] += x.plan_fuel; s[j] += x.steer_fuel; ops[j] += x.ops; pt[j] += x.proc_ticks as u64; ns[j] += x.brain_ns; cs[j].push(o.caught.is_some());
        }
    }
    println!("  identical behaviour (every body, every tick): shadow steering {same}/{n} valleys, live steering {same2}/{n}");
    for j in 0..3 { println!("  {}: planning fuel a hunt {} (+ {} re-planning every tick), procedure ops a tick {}, brains' pass {} µs a hunt", ["follow", "steer (shadow)", "steer (live)"][j], f[j] / n, s[j] / n, ops[j] / pt[j].max(1), ns[j] / n / 1000); }
    sign("follow against live steering", &cs[0], &cs[2]);
    save("04-hunt-cost.csv", &csv);

    // ---------------------------------------------------------------- 6. the betrayal
    let bn = (n / 6).max(8);
    let mut csv = String::from("seed,set,lean,routes,teller,whisperer,warned_at,counter,counter_joined,dee_struck,group_struck,first_blow_dee_side,verdict_right,verdict_wrong,undecided,breach_beliefs,breach_beliefs_on_innocent,plans_direct,plans_around,plans_refused\n");
    println!("6. The betrayal, {bn} seeds × 3 temperament sets per row:");
    for routes in [false, true] { for lean in LEANS {
        let res = par(bn, |seed| (0..3).map(|set| { let c = BCase::new(seed, set, lean); let (o, x, _) = betrayal4(&c, routes); (o, x) }).collect::<Vec<_>>());
        let (mut warned, mut counter, mut dee, mut grp, mut first, mut right, mut wrong, mut und, mut bb, mut bbi, mut runs) = (0, 0, 0, 0, [0u32; 2], 0, 0, 0, 0, 0, 0);
        let mut pl = [0u32; 4];
        for (k, r) in res.iter().enumerate() { for (set, (o, x)) in r.iter().enumerate() {
            runs += 1;
            let (mut rt, mut wr, mut un) = (0, 0, 0);
            for (_, v, _) in &o.verdicts { match (v, o.whisperer) { (Some(a), Some(t)) if *a == t => rt += 1, (Some(_), _) => wr += 1, _ => un += 1 } }
            let innocent = x.breach_beliefs.iter().filter(|b| Some(b.1) != o.whisperer && b.1 != fv_mind_lab::people::scenarios::DEE).count();
            writeln!(csv, "{},{set},{lean:?},{},{},{},{},{},{},{},{},{},{rt},{wr},{un},{},{innocent},{},{},{}", k + 1, routes as u8, o.teller.map_or(-1, |t| t as i64), o.whisperer.map_or(-1, |t| t as i64), o.warned_at.map_or(-1, |t| t as i64),
                o.counter as u8, o.counter_joined as u8, o.dee_struck, o.group_struck, x.first_blow_by_dee_side.map_or(-1, |b| b as i64), x.breach_beliefs.len(), x.plans[0], x.plans[1], x.plans[2]).unwrap();
            if o.warned_at.is_some() { warned += 1; } if o.counter { counter += 1; }
            dee += o.dee_struck; grp += o.group_struck; if let Some(b) = x.first_blow_by_dee_side { first[b as usize] += 1; }
            right += rt; wrong += wr; und += un; bb += x.breach_beliefs.len(); bbi += innocent; for i in 0..4 { pl[i] += x.plans[i]; }
        } }
        println!("  routes {} {:<9}: warned {warned}/{runs}, counter-plan {counter} | blows on Dee {dee}, on the group {grp} | first blow by the group {} / by Dee's side {} | verdicts right {right} wrong {wrong} undecided {und} | breach beliefs {bb}, on innocent members {bbi} | plans d/a/r {:?}",
            if routes { "on " } else { "off" }, format!("{lean:?}"), first[0], first[1], &pl[..3]);
    } }
    save("04-betrayal.csv", &csv);
}

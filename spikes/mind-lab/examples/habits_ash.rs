//! Bryn finds Ash: thinking it through, wandering, or asking a habit it built in its sleep.
//! `cargo run --release --example tools_ash -- [seeds] [days] [people]`
use fv_mind_lab::habits::ash::*;
use fv_mind_lab::habits::kit;

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let seeds: u64 = a.get(1).and_then(|s| s.parse().ok()).unwrap_or(4);
    let days: u32 = a.get(2).and_then(|s| s.parse().ok()).unwrap_or(16);
    let people: usize = a.get(3).and_then(|s| s.parse().ok()).unwrap_or(12);
    let (mut all_w, mut all_t, mut all_k, mut n_all, mut wins, mut losses) = (vec![], vec![], vec![], 0, 0, 0);
    let quiet = seeds > 20;
    let mut csv = String::from("seed,sightings,made_night,first_habit,questions_after,wander,think,habit,think_cost,habit_fuel,think_ns,habit_ns,came_to_mind\n");
    let (mut vw, mut vl, mut no_habit) = (0, 0, 0);
    let mut tools_seen: Vec<(String, u32)> = vec![];
    for seed in 1..=seeds {
        let maker = if std::env::var("MAKER").is_ok_and(|m| m == "frugal") { kit::FRUGAL_MAKER } else { kit::MAKER };
        let d = run(seed, people, days, maker);
        let after: Vec<&Question> = d.qs.iter().filter(|q| q.habit.is_some()).collect();
        let f = |q: &Question, o: &[usize]| time_to_find(&d, q, o).unwrap_or(GIVE_UP);
        let (mut w, mut t, mut k) = (vec![], vec![], vec![]);
        for q in &after { w.push(f(q, &[])); t.push(f(q, &q.think)); let kk = f(q, q.habit.as_ref().unwrap()); k.push(kk); if kk < *t.last().unwrap() { wins += 1; } else if kk > *t.last().unwrap() { losses += 1; } }
        let mean = |v: &[u32]| if v.is_empty() { 0 } else { v.iter().sum::<u32>() / v.len() as u32 };
        let found = |v: &[u32]| v.iter().filter(|&&x| x < GIVE_UP).count();
        let tc: u64 = d.qs.iter().map(|q| q.think_cost as u64).sum::<u64>() / d.qs.len().max(1) as u64;
        let tf: i64 = after.iter().map(|q| q.habit_fuel).sum::<i64>() / after.len().max(1) as i64;
        let tns: u64 = d.qs.iter().map(|q| q.think_ns).sum::<u64>() / d.qs.len().max(1) as u64;
        let kns: u64 = after.iter().map(|q| q.habit_ns).sum::<u64>() / after.len().max(1) as u64;
        let sv: u64 = after.iter().map(|q| q.step_visits as u64).sum::<u64>() / after.len().max(1) as u64;
        let fired = after.iter().filter(|q| q.fired).count();
        let cm = after.iter().filter(|q| q.came_to_mind == Some(true)).count();
        csv.push_str(&format!("{seed},{},{},{},{},{},{},{},{tc},{tf},{tns},{kns},{cm}\n", d.sightings, d.made.first().map_or(-1, |m| m.0 as i64), d.made.first().map_or("", |m| m.1.as_str()), after.len(), mean(&w), mean(&t), mean(&k)));
        if after.is_empty() { no_habit += 1; } else if mean(&k) < mean(&t) { vw += 1; } else if mean(&k) > mean(&t) { vl += 1; }
        if let Some(m) = d.made.first() { match tools_seen.iter_mut().find(|x| x.0 == m.1) { Some(x) => x.1 += 1, None => tools_seen.push((m.1.clone(), 1)) } }
        if !quiet { println!("seed {seed}: {} sightings of Ash, {} questions, habit from night {:?}; on the {} questions after: mean ticks to find (found of {}): wander {} ({}), think {} ({}), habit {} ({}); habit's binding fired {fired}, answer came to mind {cm}",
            d.sightings, d.qs.len(), d.made.first().map(|m| m.0), after.len(), after.len(), mean(&w), found(&w), mean(&t), found(&t), mean(&k), found(&k)); }
        if !quiet { println!("    cost a question: thinking {tc} link reads ({tns} ns); habit {tf} fuel ({kns} ns, the whole brain-tick call); the clone's two steps {sv} link reads; a link read {:.1} ns; belt {} B", d.link_ns, d.belt_bytes);
        for m in &d.made { println!("    night {}: {}", m.0, m.1); }
        if seed == 1 { if let Some(m) = d.made.last() { println!("{}", m.2); } } }
        all_w.extend(w); all_t.extend(t); all_k.extend(k); n_all += after.len();
    }
    let mean = |v: &[u32]| if v.is_empty() { 0 } else { v.iter().sum::<u32>() / v.len() as u32 };
    tools_seen.sort_by(|a, b| b.1.cmp(&a.1));
    println!("\nvalleys: habit faster than thinking (valley means) in {vw}, slower in {vl}, no habit made in {no_habit}; first habits made: {tools_seen:?}");
    if let Ok(p) = std::env::var("FV_CSV") { std::fs::write(&p, &csv).unwrap(); println!("wrote {p}"); }
    println!("\nall seeds, {n_all} questions after a habit: mean ticks to find: wander {}, think {}, habit {}; habit faster than thinking on {wins}, slower on {losses}", mean(&all_w), mean(&all_t), mean(&all_k));
}

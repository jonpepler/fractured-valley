//! A long stand-in run month by month, from the checkpoints in its directory (run `long_run` with
//! `--keep` large enough to keep them all) and its `months.csv`. Per month: who is alive, deaths
//! by cause, places in play per need **within the month** (per person alive all month: places used
//! 3+ times that month; and places used for the first time), habits grown, what minds hold, trips,
//! strangers, danger days, and cost.
//! `cargo run --release --example wild_months -- RUN_DIR`
use fv_mind_lab::wild::save::load;
use fv_mind_lab::wild::sim::Sim;
use fv_mind_lab::wild::world::Cause;
use std::collections::HashMap;

fn med(v: &mut [f64]) -> f64 { if v.is_empty() { return 0.0; } v.sort_by(|a, b| a.partial_cmp(b).unwrap()); v[v.len() / 2] }
fn mean(v: &[f64]) -> f64 { if v.is_empty() { 0.0 } else { v.iter().sum::<f64>() / v.len() as f64 } }

fn main() {
    let dir = std::env::args().nth(1).expect("a run directory");
    let mut cks: Vec<(u32, std::path::PathBuf)> = std::fs::read_dir(&dir).unwrap().flatten().filter_map(|e| {
        let n = e.file_name().into_string().ok()?;
        Some((n.strip_prefix("ck-")?.strip_suffix(".bin")?.parse().ok()?, e.path()))
    }).collect();
    cks.sort();
    let costs: HashMap<u32, Vec<String>> = std::fs::read_to_string(format!("{dir}/months.csv")).unwrap_or_default().lines().skip(1)
        .map(|l| l.split(',').map(|x| x.to_string()).collect::<Vec<_>>()).filter(|v| v.len() >= 9).map(|v| (v[0].parse().unwrap_or(0), v)).collect();
    println!("| month (days) | alive at end | deaths (cold/hunger/thirst/fire/predator) | water: places used 3+ times a person (median, mean) | food | warmth | shelter | new places a person (water/food) | habits grown (this month / all; a person) | places known a person | trips | strangers met (new pairs) | person-days with fire / predator / cold | checkpoint MB | wall min | CPU min | RSS MB |");
    println!("|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|");
    let mut prev: Option<Sim> = None;
    let mut prev_day = 0u32;
    let mut prev_cost: Option<(f64, f64, u32)> = None;
    for (day, path) in &cks {
        let bytes = std::fs::read(path).unwrap();
        let s = load(&bytes).unwrap_or_else(|e| panic!("{}: {e}", path.display())).sim;
        let n = s.folk.len();
        let d0 = prev_day;
        let alive = s.w.bodies.iter().filter(|b| b.alive).count();
        let mut deaths = [0u32; 5];
        for b in &s.w.bodies { if let Some((d, c)) = b.died { if d >= d0 && d < *day { deaths[match c { Cause::Cold => 0, Cause::Hunger => 1, Cause::Thirst => 2, Cause::Fire => 3, Cause::Predator => 4 }] += 1; } } }
        // Within the month, per person alive all month.
        let mut inplay = [vec![], vec![], vec![], vec![]];
        let mut mean_in = [vec![], vec![], vec![], vec![]];
        let (mut new_w, mut new_f) = (vec![], vec![]);
        let mut known = vec![];
        for i in 0..n {
            if !s.w.bodies[i].alive { continue; }
            let old: HashMap<(u8, u64), u32> = prev.as_ref().map(|p| p.meas.uses[i].iter().map(|x| ((x.0, x.1), x.2)).collect()).unwrap_or_default();
            let mut c = [0usize; 4];
            let mut nw = [0usize; 2];
            for &(need, h, k) in &s.meas.uses[i] {
                let was = old.get(&(need, h)).copied().unwrap_or(0);
                if k - was >= 3 { c[need as usize] += 1; }
                if was == 0 && need <= 1 { nw[need as usize] += 1; }
            }
            for k in 0..4 { inplay[k].push(c[k] as f64); mean_in[k].push(c[k] as f64); }
            new_w.push(nw[0] as f64); new_f.push(nw[1] as f64);
            let m = &s.folk[i].p.m;
            known.push((0..m.place_nodes.len()).filter(|&pi| m.place_learnt(pi)).count() as f64);
        }
        let habits = |s: &Sim| -> (usize, usize) {
            let mut all = 0; let mut grown = 0;
            for v in &s.folk { if let Some(b) = v.p.s5.as_ref().and_then(|x| x.big.as_ref()) { all += b.habits.len(); grown += b.origin.iter().filter(|o| o.grown).count(); } }
            (all, grown)
        };
        let (_, g1) = habits(&s);
        let g0 = prev.as_ref().map_or(0, |p| habits(p).1);
        let sum = |s: &Sim, f: &dyn Fn(&Sim) -> &Vec<u32>| f(s).iter().map(|&x| x as u64).sum::<u64>();
        let dsum = |f: &dyn Fn(&Sim) -> &Vec<u32>| sum(&s, f) - prev.as_ref().map_or(0, |p| sum(p, f));
        let trips = dsum(&|s| &s.meas.trips);
        let fire = dsum(&|s| &s.meas.fire_days); let pred = dsum(&|s| &s.meas.pred_days); let cold = dsum(&|s| &s.meas.cold_days);
        let met = s.meas.met.len() - prev.as_ref().map_or(0, |p| p.meas.met.len());
        let (wall, cpu, rss) = match costs.get(day) {
            Some(v) => {
                let (w, c, st): (f64, f64, u32) = (v[2].parse().unwrap_or(0.0), v[3].parse().unwrap_or(0.0), v[8].parse().unwrap_or(0));
                let (pw, pc) = match prev_cost { Some((pw, pc, pst)) if pst == st => (pw, pc), _ => (0.0, 0.0) };
                prev_cost = Some((w, c, st));
                (format!("{:.1}", (w - pw) / 60.0), format!("{:.1}", (c - pc) / 60.0), format!("{:.0}", v[5].parse::<f64>().unwrap_or(0.0) / 1024.0))
            }
            None => ("–".into(), "–".into(), "–".into()),
        };
        let f = |k: usize, v: &mut [Vec<f64>; 4], m: &[Vec<f64>; 4]| format!("{:.0} ({:.1})", med(&mut v[k]), mean(&m[k]));
        println!("| {} ({}–{}) | {alive} | {}/{}/{}/{}/{} | {} | {} | {} | {} | {:.1} / {:.1} | {} / {} ({:.2}) | {:.0} | {trips} | {met} | {fire} / {pred} / {cold} | {:.1} | {wall} | {cpu} | {rss} |",
            day / 30, d0, day, deaths[0], deaths[1], deaths[2], deaths[3], deaths[4], f(0, &mut inplay, &mean_in), f(1, &mut inplay, &mean_in), f(2, &mut inplay, &mean_in), f(3, &mut inplay, &mean_in),
            mean(&new_w), mean(&new_f), g1 as i64 - g0 as i64, g1, g1 as f64 / alive.max(1) as f64, mean(&known), bytes.len() as f64 / 1e6);
        prev_day = *day;
        prev = Some(s);
    }
}

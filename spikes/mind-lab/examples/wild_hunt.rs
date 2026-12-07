//! What hunters do: over a run, for people with the hunter's job (`jobs`), the share of their
//! waking time with a herd in view, the nearest herd's distance, the share with a hunt under way,
//! strikes and kills; and for all people, how often anyone has a herd in view within 300 m.
//! `cargo run --release --example wild_hunt -- MODE SEED DAYS`
use fv_mind_lab::wild::bridge::JOB_HUNTER;
use fv_mind_lab::wild::sense::{Outcome, Stuff};
use fv_mind_lab::wild::sim::{Sim, Spec, FIXES4, R};
use fv_mind_lab::wild::world::{DAY_S, TICK};
use fv_mind_lab::wild::fixed::dist;
fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let label = a.first().cloned().unwrap_or("R".into());
    let mode = match label.as_str() { "R" => R.to_string(), "R2" => format!("{R}+{FIXES4}"), x if x.starts_with("R+") => format!("{R}{}", &x[1..]), x if x.starts_with("R2+") => format!("{R}+{FIXES4}{}", &x[2..]), x => x.to_string() };
    let seed: u64 = a.get(1).and_then(|x| x.parse().ok()).unwrap_or(1);
    let days: u64 = a.get(2).and_then(|x| x.parse().ok()).unwrap_or(10);
    let mut s = Sim::build(&Spec::new(&mode, seed, days as u32));
    let order: Vec<usize> = (0..s.folk.len()).collect();
    let hunters: Vec<usize> = (0..s.folk.len()).filter(|&i| s.folk[i].mental.ext.job == JOB_HUNTER).collect();
    let (mut awake, mut inview, mut planning, mut near300, mut strikes, mut hits) = (0u64, 0u64, 0u64, 0u64, 0u64, 0u64);
    let mut dsum = 0i64;
    let mut herd_d = 0i64; let mut herd_n = 0i64;
    let mut hist: Vec<(i32, i64, bool, usize)> = vec![];
    for t in 0..days * DAY_S / TICK {
        let before: Vec<(i32, i32)> = s.w.bodies.iter().map(|b| (b.x, b.y)).collect();
        let hb: Vec<(i32, i32, i32, bool)> = s.w.herds.iter().enumerate().map(|(k, h)| (h.x, h.y, s.w.ext2.herd_tired.get(k).copied().unwrap_or(-1), h.ran)).collect();
        s.step(4, &order);
        for (i, b) in s.w.bodies.iter().enumerate() { for o in &b.outcomes { if let Outcome::Struck { h, hit: true } = *o { if let Some(fv_mind_lab::wild::world::Target::Herd(k)) = s.w.resolve(h) {
            let others = s.w.bodies.iter().enumerate().filter(|(j, o)| *j != i && o.alive && dist((o.x - s.w.herds[k].x) as i64, (o.y - s.w.herds[k].y) as i64) <= 300).count();
            hist.push((hb[k].2, dist((before[i].0 - hb[k].0) as i64, (before[i].1 - hb[k].1) as i64), hb[k].3, others)); } } } }
        for &i in &hunters {
            let b = &s.w.bodies[i];
            if !b.alive || b.asleep { continue; }
            awake += 1;
            let v = &s.folk[i];
            if let Some(k) = v.mental.known.iter().filter(|k| k.view && k.look.stuff == Stuff::Fur && !k.look.fangs).min_by_key(|k| k.secs) { inview += 1; dsum += k.secs as i64; }
            if v.p.hunt.as_ref().is_some_and(|h| h.plan.is_some() || h.lead.is_some() || h.solo) { planning += 1; }
            for o in &b.outcomes { if let Outcome::Struck { hit, .. } = o { strikes += 1; if *hit { hits += 1; } } }
            // The nearest herd to this hunter (world truth).
            let d = s.w.herds.iter().filter(|h| h.n > 0).map(|h| dist((h.x - b.x) as i64, (h.y - b.y) as i64)).min().unwrap_or(0);
            herd_d += d; herd_n += 1;
            if d <= 300 { near300 += 1; }
        }
        let _ = t;
    }
    let aw = awake.max(1) as f64;
    println!("{label} seed {seed}, {days} days: {} hunters; awake hunter-hours {:.0}", hunters.len(), awake as f64 * TICK as f64 / 3600.0);
    println!("  herd in view {:.1}% of waking time (mean felt distance {:.0} s); hunt under way {:.1}%; a herd within 300 m {:.2}%; mean distance to the nearest herd {:.1} km", inview as f64 * 100.0 / aw, dsum as f64 / inview.max(1) as f64, planning as f64 * 100.0 / aw, near300 as f64 * 100.0 / aw, herd_d as f64 / herd_n.max(1) as f64 / 1000.0);
    println!("  hunters' strikes {strikes}, hits {hits}; all kills by people {}", s.w.stats.hunts_hit);
    hist.sort();
    println!("  kills: (herd tiredness before, hunter's distance before the tick (m), herd ran last tick, others within 300 m): {:?}", hist);
}

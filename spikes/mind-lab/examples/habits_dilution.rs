//! Habits S1, review finding 5: hunger's and thirst's outgoing links, with habits off, in, and out
//! (the share of a node's flow a link carries is its weight over the larger of 1000 and the node's
//! weight sum, `think2`). After founding, and after a 10-day run.
use fv_mind_lab::store::Store;
use fv_mind_lab::village::runs::{build, run, Setup};
fn main() {
    for days in [0u32, 10] {
        for mode in ["s5+once+sight", "s5+once+sight+hb", "s5+once+sight+hbout"] {
            let mut s = Setup::new(1, 20, days.max(1)); s.apply_mode(mode);
            let v = if days == 0 { build(&s) } else { run(&s, 1, None).1 };
            let (mut hs, mut hf, mut ts, mut tw) = (0f64, 0f64, 0f64, 0f64);
            for p in &v.folk {
                let ls = p.m.store.links_vec(p.ids.hunger);
                let sum: i32 = ls.iter().map(|l| (l.slow as i32 + l.fast as i32).max(0)).sum();
                let food: i32 = ls.iter().filter(|l| l.to == p.ids.food).map(|l| (l.slow as i32 + l.fast as i32).max(0)).sum();
                hs += sum as f64; hf += food as f64 / sum.max(1000) as f64;
                let lt = p.m.store.links_vec(p.ids.thirst);
                let tsum: i32 = lt.iter().map(|l| (l.slow as i32 + l.fast as i32).max(0)).sum();
                let water: i32 = lt.iter().filter(|l| l.to == p.ids.water).map(|l| (l.slow as i32 + l.fast as i32).max(0)).sum();
                ts += tsum as f64; tw += water as f64 / tsum.max(1000) as f64;
            }
            let n = v.folk.len() as f64;
            println!("day {days:>2} {mode:<24} hunger: out sum {:.0}, share to food {:.3}; thirst: out sum {:.0}, share to water {:.3}", hs / n, hf / n, ts / n, tw / n);
        }
    }
}

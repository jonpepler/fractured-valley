//! starve_detail: for each adult (12+) who dies of hunger, what food there was in its last 5
//! days (a measure: reads only). Sampled every hour: its village's larder (MJ, the most in those
//! days), hours with a food place in its view holding food (a known thing it sees now, `Known::view`,
//! matched to the world's place, amount > 0) and the nearest such (m), the nearest food place in the
//! world holding food (m, the least), kJ eaten per day, and whether it carried a child at any sample.
//! (No act gives food to another in these modes: a child is fed only by its mother's milk.)
//! usage: starve_detail new:MODE:SEED DAYS
use fv_mind_lab::wild::world::{Cause, What, ADULT_D, DAY_S, TICK};
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let days: u64 = a[2].parse().unwrap();
    let (m, seed) = a[1].strip_prefix("new:").unwrap().rsplit_once(':').unwrap();
    use fv_mind_lab::wild::sim::{expand_mode, Sim, Spec};
    let mut s = Sim::build(&Spec::new(&expand_mode(m), seed.parse().unwrap(), days as u32));
    // per body, per day: (larder max kJ, view hours, nearest seen m, nearest world m, eaten so far, carried)
    let mut hist: Vec<Vec<(i64, u32, i64, i64, i64, bool)>> = vec![];
    let mut done = vec![false; s.w.bodies.len()];
    let per_h = 3600 / TICK;
    for d in 0..days {
        let n = s.w.bodies.len();
        if hist.len() < n { hist.resize(n, vec![]); done.resize(n, false); }
        for h in hist.iter_mut() { h.push((0, 0, i64::MAX, i64::MAX, 0, false)); }
        let order: Vec<usize> = (0..s.folk.len()).collect();
        for _ in 0..24 {
            for _ in 0..per_h { s.step(1, &order); }
            let w = &s.w;
            if hist.len() < w.bodies.len() { let dd = hist[0].len(); hist.resize(w.bodies.len(), vec![(0, 0, i64::MAX, i64::MAX, 0, false); dd]); done.resize(w.bodies.len(), false); }
            for (i, b) in w.bodies.iter().enumerate() {
                if !b.alive || b.wanderer || i >= s.folk.len() { continue; }
                let e = hist[i].last_mut().unwrap();
                let lard: i64 = w.places.iter().filter(|q| q.what == What::Larder(b.village)).map(|q| q.amount as i64).sum();
                e.0 = e.0.max(lard);
                let dm = |x: i32, y: i32| ((b.x as f64 - x as f64)).hypot(b.y as f64 - y as f64) as i64;
                let mut seen = false;
                for kn in s.folk[i].mental.known.iter().filter(|k| k.view) {
                    if let Some(p) = w.places.iter().find(|p| p.key == kn.h.raw() && p.on && p.amount > 0 && p.what.food()) { seen = true; e.2 = e.2.min(dm(p.x, p.y)); }
                }
                if seen { e.1 += 1; }
                if let Some(p) = w.places.iter().filter(|p| p.on && p.amount > 0 && matches!(p.what, What::Plant(_) | What::Carcass) || p.what == What::Larder(b.village) && p.amount > 0).min_by_key(|p| dm(p.x, p.y)) { e.3 = e.3.min(dm(p.x, p.y)); }
                e.4 = b.eaten;
                if (0..w.bodies.len()).any(|j| j != i && w.bodies[j].alive && w.carried(j) && w.ext3.carer[j] as usize == i) { e.5 = true; }
            }
        }
        let w = &s.w;
        for (i, b) in w.bodies.iter().enumerate() {
            if b.alive || done[i] || b.wanderer { continue; }
            done[i] = true;
            let Some((_, c)) = b.died else { continue };
            println!("death day {} slot {} uid {} {} age {:.1} village {}", d + 1, i, w.ext3.uid.get(i).copied().unwrap_or(0), c.name(), w.age(i) as f64 / 365.0, b.village);
            if !matches!(c, Cause::Hunger) || w.age(i) < ADULT_D { continue; }
            let h = &hist[i]; let k = h.len();
            let last: Vec<&(i64, u32, i64, i64, i64, bool)> = h[k.saturating_sub(6)..k].iter().filter(|x| x.4 > 0 || x.0 > 0).collect();
            let fmt = |v: i64| if v == i64::MAX { "-".to_string() } else { v.to_string() };
            let eat: Vec<i64> = (k.saturating_sub(5)..k).map(|j| (h[j].4 - if j > 0 { h[j - 1].4 } else { 0 }).max(0) / 1000).collect();
            println!("day {} slot {} age {:.1} village {} | larder_mj {:?} | view_h {:?} seen_m {:?} | world_m {:?} | eaten_kj {:?} | carried {} uid {}", d + 1, i, w.age(i) as f64 / 365.0, b.village,
                last.iter().map(|x| x.0 / 1000).collect::<Vec<_>>(), last.iter().map(|x| x.1).collect::<Vec<_>>(), last.iter().map(|x| fmt(x.2)).collect::<Vec<_>>(), last.iter().map(|x| fmt(x.3)).collect::<Vec<_>>(), eat, h.iter().any(|x| x.5), w.ext3.uid.get(i).copied().unwrap_or(0));
        }
        let _ = DAY_S;
        if d + 1 == days { println!("end day {} hash={:#018x}", d + 1, s.state_hash()); }
    }
}

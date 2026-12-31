//! Walks out and back for nothing: how often an animal leaves the place it last ate at, goes at least one and a half times as far as it sees
//! food, and next eats back within half that sight of where it started, with nothing eaten between. By species, for grown animals, with
//! how far they walk a day. `diag_outback CKPT DAYS`
use fv_wildlife::{body::Intent, save::load_run, species::*, units::*};
use std::collections::BTreeMap;
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let (mut s, mut b) = load_run(&std::fs::read(&a[1]).unwrap()).unwrap();
    let (days, start) = (a[2].parse::<u32>().unwrap(), s.day());
    // Id: where it last ate, and how far from there it has been since.
    let mut out: BTreeMap<u32, (i32, i32, i64)> = BTreeMap::new();
    let (mut ticks, mut cm, mut trips, mut back, mut metres) = ([0u64; 4], [0i64; 4], [0u64; 4], [0u64; 4], [0i64; 4]);
    while s.day() < start + days {
        s.step(&mut b);
        for x in &s.animals {
            let (k, sp) = (x.sp as usize, x.species());
            if x.age_d(s.tick) < sp.mature_d { continue; }
            ticks[k] += 1; cm[k] += x.moved as i64;
            let d = |e: &(i32, i32, i64)| { let (dx, dy) = ((x.x - e.0) as i64, (x.y - e.1) as i64); isqrt(dx * dx + dy * dy) };
            if matches!(x.intent, Intent::Forage { .. }) {
                if let Some(e) = out.get(&x.id) {
                    if e.2 * 2 >= sp.sight_cm as i64 * 3 { trips[k] += 1; if d(e) * 2 <= sp.sight_cm as i64 { back[k] += 1; metres[k] += e.2 / 100; } }
                }
                out.insert(x.id, (x.x, x.y, 0));
            } else if let Some(e) = out.get_mut(&x.id) { e.2 = e.2.max(d(e)); }
        }
    }
    println!("{}, day {start} to {}", b.differs(), s.day());
    for k in 0..4 {
        let n = ticks[k] as f64 / DAY as f64;
        if n < 1. { continue; }
        println!("{}: {n:.0} animal-days, {:.2} km a day; walks past its sight between meals {:.2} a day, out and back for nothing {:.3} a day ({} in all, {} m out on average)",
            ALL[k].name, cm[k] as f64 / 1e5 / n, trips[k] as f64 / n, back[k] as f64 / n, back[k], metres[k] / back[k].max(1) as i64);
    }
}

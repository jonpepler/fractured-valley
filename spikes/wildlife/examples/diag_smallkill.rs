//! Diagnosis (WO26, from WO32's report): one vixen in a 13 × 13-tile valley with the edge open
//! kills all four adult hares within hours. Prints every tick a hare dies or the fox chases.
use fv_wildlife::body::Intent;
use fv_wildlife::brain::MindBrain;
use fv_wildlife::sim::{Sim, EPOCH};
use fv_wildlife::species::*;
use fv_wildlife::units::*;
fn main() {
    let mut s = Sim::new(7, 13, 13);
    s.sw.open_edge = true;
    s.tick = EPOCH + 79 * DAY;
    let m = |x: f64| (x * 100.0) as i32;
    for (x, y) in [(45.6, 58.4), (46.9, 59.7), (59.7, 59.7)] { s.place(ROE_I, true, 1200, m(x), m(y)); }
    s.place(FOX_I, true, 800, m(61.0), m(43.0));
    for (i, (x, y)) in [(52.0, 52.0), (53.0, 50.7), (54.6, 57.1), (44.3, 46.9)].into_iter().enumerate() { s.place(HARE_I, i % 2 == 0, 300, m(x), m(y)); }
    s.close_books();
    let mut b = MindBrain::new(); b.adopt(&s);
    for t in 0..DAY / 2 {
        let before = s.animals.clone();
        s.step(&mut b);
        let fox = s.animals.iter().find(|a| a.sp == FOX_I);
        let chasing = fox.is_some_and(|f| matches!(f.intent, Intent::Chase { .. }));
        let gone: Vec<_> = before.iter().filter(|a| a.sp == HARE_I && s.index_of(a.id).is_none()).collect();
        if chasing || !gone.is_empty() {
            let f = fox.unwrap();
            let hares: Vec<String> = s.animals.iter().filter(|a| a.sp == HARE_I).map(|h| format!("{}:{:?}@{}m h({},{}) f({},{}) mv{}", h.id, h.intent, dist(f.x, f.y, h.x, h.y) / 100, h.x/100, h.y/100, f.x/100, f.y/100, h.moved/100)).collect();
            let prev: Vec<String> = before.iter().filter(|a| a.sp == HARE_I).map(|h| { let pf = before.iter().find(|a| a.sp == FOX_I).unwrap(); format!("{}:{:?}@{}m", h.id, h.intent, dist(pf.x, pf.y, h.x, h.y) / 100) }).collect();
            println!("t{:5} {:02}:{:02} fox {:?} | gone {:?} | before {:?} | now {:?}", t, (t * 15 / 3600) % 24, (t * 15 / 60) % 60, f.intent, gone.iter().map(|a| a.id).collect::<Vec<_>>(), prev, hares);
        }
    }
    println!("deaths {:?} kills {:?} left {:?}", s.stats.deaths, s.stats.kills, s.stats.left);
}

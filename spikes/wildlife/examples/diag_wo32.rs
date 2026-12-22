//! Diagnosis (WO26, from WO32's report): a vixen alone in a 63 × 63-tile valley (504 m) with the
//! edge open, three roe and four hares, from 21 March of year 2. Prints the fox's condition, what
//! it ate by food class and its intents every 10 days, until it dies or a year passes.
use fv_wildlife::brain::MindBrain;
use fv_wildlife::sim::{Sim, EPOCH};
use fv_wildlife::species::*;
use fv_wildlife::units::*;
fn main() {
    let mut s = Sim::new(7, 63, 63);
    s.sw.open_edge = true;
    s.tick = EPOCH + 365 * DAY + 79 * DAY;
    let m = |x: f64| (x * 100.0) as i32;
    for (x, y) in [(250.0, 250.0), (255.0, 245.0), (245.0, 260.0)] { s.place(ROE_I, true, 1200, m(x), m(y)); }
    for (i, (x, y)) in [(252.0, 252.0), (248.0, 255.0), (258.0, 251.0), (244.0, 246.0)].into_iter().enumerate() { s.place(HARE_I, i % 2 == 0, 300, m(x), m(y)); }
    s.place(FOX_I, true, 800, m(489.0), m(15.0));
    s.close_books();
    let mut b = MindBrain::new(); b.adopt(&s);
    let rk: i64 = s.valley.tiles.iter().map(|t| t.rabbits).sum();
    println!("rabbits at start {:.1} kg dry, voles {:.1} kg", rk as f64 / 1e6, s.valley.tiles.iter().map(|t| t.voles).sum::<i64>() as f64 / 1e6);
    let mut ints = std::collections::BTreeMap::<String, u64>::new();
    for d in 0..365u32 {
        for _ in 0..DAY {
            s.step(&mut b);
            if let Some(f) = s.animals.iter().find(|a| a.sp == FOX_I) { *ints.entry(format!("{:?}", f.intent).split([' ', '{']).next().unwrap().to_string()).or_default() += 1; }
        }
        if d % 10 == 0 || !s.animals.iter().any(|a| a.sp == FOX_I) {
            let f = s.animals.iter().find(|a| a.sp == FOX_I);
            println!("d{d:3} fox {:?} ate[fox] {:?} rabbits {:.1} kg | intents {:?}", f.map(|f| f.condition()), s.diag.eaten[FOX_I as usize], s.valley.tiles.iter().map(|t| t.rabbits).sum::<i64>() as f64 / 1e6, ints);
            ints.clear();
            if f.is_none() { println!("fox gone: deaths {:?}", s.stats.deaths[FOX_I as usize]); break; }
        }
    }
}

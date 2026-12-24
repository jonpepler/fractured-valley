//! A hungry fox set down near hidden young: does it find, chase and kill it? Fawns against leverets.
use fv_wildlife::{body::Intent, brain::MindBrain, sim::Sim, species::*, units::*};
fn main() {
    let apart: i32 = std::env::args().nth(1).map_or(1_500, |x| x.parse().unwrap());
    for (sp, name) in [(ROE_I, "fawn"), (HARE_I, "leveret")] {
        for with_mother in [true, false] {
            let mut driven = 0;
            let (mut killed, mut chased, mut near, mut fox_near_ticks, mut sample) = (0, 0, 0, 0u32, String::new());
            let n = 24;
            for seed in 0..n {
                let mut s = Sim::new(seed, 40, 40);
                let (cx, cy) = (16_000, 16_000);
                let m = s.place(sp, true, 800, cx + if with_mother { 300 } else { 14_000 }, cy);
                let y = s.place(sp, false, 5, cx, cy);
                let f = s.place(FOX_I, false, 500, cx + apart, cy);
                if let Some(i) = s.index_of(y) { s.animals[i].mother = Some(m); }
                if let Some(i) = s.index_of(f) { let half = s.animals[i].fat * 6 / 10; s.animals[i].fat -= half; s.valley.air += half; s.valley.books.heat_out += half * Sub::Fat.energy(); }
                s.close_books();
                let mut b = MindBrain::new(); b.adopt(&s);
                let (mut c, mut k) = (false, false);
                for t in 0..DAY { s.step(&mut b);
                    let Some(fi) = s.index_of(f) else { break };
                    let Some(yi) = s.index_of(y) else { k = s.diag.life.iter().any(|e| e.id == y && format!("{:?}", e.cause).contains("Kill")); break };
                    let (fx, yy) = (&s.animals[fi], &s.animals[yi]);
                    let d = (((fx.x - yy.x) as f64).powi(2) + ((fx.y - yy.y) as f64).powi(2)).sqrt();
                    if d <= 2_000.0 { fox_near_ticks += 1; }
                    if matches!(fx.intent, Intent::Chase { target } if target == y) { c = true; }
                    if seed == 1 && t < 12 { sample += &format!("   t{t} fox {:?} d {:.0} m, young {:?} live {} g\n", fx.intent, d / 100.0, yy.intent, yy.live_g()); }
                }
                driven += s.diag.driven_off; if c { chased += 1; } if k { killed += 1; } near += 1;
            }
            println!("{name}, mother {}: {near} trials, chased {chased}, killed {killed}, driven off {driven} times, fox within 20 m {} ticks a trial\n{sample}", if with_mother { "3 m away" } else { "140 m away" }, fox_near_ticks / n as u32);
        }
    }
}

use fv_wildlife::brain::MindBrain;
use fv_wildlife::body::newborn;
use fv_wildlife::sim::{Sim, EPOCH};
use fv_wildlife::species::*;
use fv_wildlife::units::*;
fn main() {
    let mut s = Sim::new(5, 60, 60);
    s.tick = EPOCH + 125 * DAY + DAY / 4;
    let (x, y) = (300 * 80, 300 * 80);
    let m = s.place(TIT_I, true, 400, x, y);
    for k in 0..6 { let id = s.next_id; s.next_id += 1; s.animals.push(newborn(id, TIT_I, k % 2 == 0, s.tick, x, y, m, ALL[3].family.born_lean_mg, ALL[3].family.born_fat_mg)); }
    s.close_books();
    let mut b = MindBrain::new(); b.adopt(&s);
    for t in 0..(2 * DAY) {
        if t % 240 == 0 {
            let line: Vec<String> = s.animals.iter().map(|a| format!("{}:{:?} g{} f{} d{}m", a.id, if a.id == m { "M" } else { "c" }, a.gut.total(), a.fat, dist(a.x, a.y, x, y) / 100)).collect();
            let mi = b.minds.iter().find(|w| w.id == m).map(|w| w.mind.last.why.clone()).unwrap_or_default();
            println!("t{t} {} | {mi} | deaths {:?} | abs {:?}", line.join(" "), s.stats.deaths, s.animals.get(1).map(|a| (a.absorbed, a.lean, a.lean_peak, a.owed_mj)));
        }
        s.step(&mut b);
    }
}

use fv_wildlife::brain::MindBrain;
use fv_wildlife::sim::{Brain, Sim};
use fv_wildlife::species::*;
fn main() {
    let sp: u8 = std::env::args().nth(1).and_then(|s| s.parse().ok()).unwrap_or(HARE_I);
    let n: u32 = std::env::args().nth(2).and_then(|s| s.parse().ok()).unwrap_or(400);
    let mut s = Sim::new(3, 60, 60);
    s.place(sp, true, ALL[sp as usize].family.mature_d + 100, 200 * 8 * 10, 200 * 8 * 10);
    s.close_books();
    let mut b = MindBrain::new();
    b.adopt(&s);
    for t in 0..n {
        let intent = b.decide(&s, 0);
        let w = &b.minds[0];
        let a = &s.animals[0];
        if t % 240 == 0 {
            println!("t{t} at ({},{}) gut {} fat {} intent {:?} | why: {} | seen {:?}", a.x / 800, a.y / 800, a.gut.total(), a.fat, intent, w.mind.last.why, w.mind.last.percepts.iter().map(|p| (p.kind, p.x, p.y)).collect::<Vec<_>>());
        }
        s.step(&mut b);
        if s.animals.is_empty() { println!("died"); break; }
    }
}

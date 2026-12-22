//! Diagnosis (WO26): a vixen due tomorrow, alone in a small valley with minds: her cubs' fat,
//! lean, gut and distance from her, hourly. `diag_cubs HOURS`.
use fv_wildlife::brain::MindBrain;
use fv_wildlife::sim::Sim;
use fv_wildlife::species::*;
use fv_wildlife::units::*;
fn main() {
    let hours: u32 = std::env::args().nth(1).and_then(|s| s.parse().ok()).unwrap_or(48);
    let mut s = Sim::new(2, 60, 60);
    // Day 74 of the year: births are due on day 75.
    s.tick += 74 * DAY;
    let id = s.place(FOX_I, true, 450, 24_000, 24_000);
    s.close_books();
    { let a = &mut s.animals[0]; a.fat = FOX.fat_max_mg * 8 / 10; a.preg_n = 4; a.preg_due = s.tick + DAY / 2; }
    let mut b = MindBrain::new();
    b.adopt(&s);
    for h in 0..hours {
        for _ in 0..DAY / 24 { s.step(&mut b); }
        let m = s.animals.iter().find(|a| a.id == id).cloned();
        let line: Vec<String> = s.animals.iter().filter(|a| a.mother == Some(id)).map(|c| format!("[{} fat {} lean {} gut {} absorbed {} d {} m {:?}]", c.id, c.fat, c.lean, c.gut.total(), c.absorbed.total(), m.as_ref().map(|m| dist(m.x, m.y, c.x, c.y) / 100).unwrap_or(-1), c.intent)).collect();
        println!("h{h:3} mother fat {:?} intent {:?} | cubs {} deaths {:?} | {}", m.as_ref().map(|m| m.fat), m.as_ref().map(|m| m.intent), line.len(), s.stats.deaths[FOX_I as usize], line.join(" "));
    }
}

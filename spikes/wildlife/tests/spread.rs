//! Animals on ground that is the same everywhere don't all drift one way. Every great tit once went to the furthest north-west of
//! the patches that looked equally good: in full valleys all 80 crowded towards one edge, moved 500 m in 18 days on
//! average, picked that ground over, and in January a third of them starved with most of the woods hardly searched.
use fv_wildlife::{brain::MindBrain, sim::Sim, species::*, units::*, world::Habitat};

#[test]
fn great_tits_in_an_even_wood_do_not_drift() {
    let mut s = Sim::new(8, 100, 100);
    for t in &mut s.valley.tiles { t.hab = Habitat::Wood; t.veg[4] = 1_000_000; t.insects = 300; }
    let w = s.valley.width_cm();
    for k in 0..36 { s.place(TIT_I, k % 2 == 0, 400, w * (k % 6 + 1) / 7, w * (k / 6 + 1) / 7); }
    s.close_books();
    let mut b = MindBrain::new();
    b.bounded = true;
    b.adopt(&s);
    let from: Vec<(u32, i32, i32)> = s.animals.iter().map(|a| (a.id, a.x, a.y)).collect();
    for _ in 0..12 * DAY { s.step(&mut b); }
    let v: Vec<(i64, i64)> = s.animals.iter().filter_map(|a| from.iter().find(|f| f.0 == a.id).map(|f| (((a.x - f.1) / 100) as i64, ((a.y - f.2) / 100) as i64))).collect();
    let n = v.len() as i64;
    let (dx, dy) = (v.iter().map(|d| d.0).sum::<i64>() / n, v.iter().map(|d| d.1).sum::<i64>() / n);
    let each = v.iter().map(|d| ((d.0 * d.0 + d.1 * d.1) as f64).sqrt()).sum::<f64>() / n as f64;
    println!("{n} birds moved {each:.0} m each, {dx} m east and {dy} m south on average");
    // (Moving at random, `n` birds' average is off by about `each / sqrt(n)`, 17 % of it, one time in three; three times that is luck
    // once in hundreds.)
    let luck = (each / (n as f64).sqrt() * 3.).max(20.) as i64;
    assert!(n >= 30 && dx.abs() <= luck && dy.abs() <= luck, "all drift one way: {dx}, {dy} m, luck gives {luck}");
}

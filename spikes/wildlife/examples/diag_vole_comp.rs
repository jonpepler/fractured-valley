//! How much of what foxes take of voles and rabbits stands in for a natural death (`Valley::day`), over DAYS from CKPT.
use fv_wildlife::{save::load_run, units::DAY};
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let (mut s, mut b) = load_run(&std::fs::read(&a[1]).unwrap()).expect("ckpt");
    let days: u32 = a[2].parse().unwrap(); let mut r = [[0i64; 3]; 2]; // taken, stood in for, natural
    for _ in 0..days { for t in 0..DAY {
        // Just before the day turns over, what each tile lost to hunters and would lose naturally.
        if t == DAY - 1 { for x in &s.valley.tiles {
            let br = (59..305).contains(&s.doy()); let n = x.voles * if br { 10 } else { 8 } / 1000; r[0][0] += x.vole_taken; r[0][1] += x.vole_taken.min(n); r[0][2] += n;
            let n = x.rabbits * 6 / 1000; r[1][0] += x.rabbit_taken; r[1][1] += x.rabbit_taken.min(n); r[1][2] += n; } }
        s.step(&mut b); } }
    for (n, r) in ["voles", "rabbits"].iter().zip(r) { println!("{n}: taken {} g, of it standing in for a natural death {} g ({} %); natural deaths due {} g", r[0] / 1000, r[1] / 1000, 100 * r[1] / r[0].max(1), r[2] / 1000); }
}

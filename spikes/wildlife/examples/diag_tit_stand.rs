//! How much of the day tits spend "walking" to the spot they stand on, and how many never sleep.
use fv_wildlife::body::Intent;
use fv_wildlife::save::load_run;
use fv_wildlife::species::ALL;
use fv_wildlife::units::DAY;
use std::collections::BTreeMap;
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let days: u32 = a[2].parse().unwrap();
    let (mut s, mut b) = load_run(&std::fs::read(&a[1]).unwrap()).expect("ckpt");
    let on = |k: &str| std::env::var(k).is_ok_and(|v| v == "1");
    b.set_cfg(on("WILD_WALK_ONCE"), on("WILD_APPROACH_OWN"));
    for _ in 0..days {
        let mut m: BTreeMap<u32, (u8, [u32; 6])> = BTreeMap::new();
        for _ in 0..DAY {
            s.step(&mut b);
            for x in s.animals.iter().filter(|x| x.age_d(s.tick) >= std::env::var("AGE").map_or(100, |v| v.parse().unwrap())) {
                let r = &mut m.entry(x.id).or_insert((x.sp, [0; 6])).1;
                r[4] += 1;
                match x.intent { Intent::Walk { x: wx, y: wy } => { if wx == x.x && wy == x.y { r[0] += 1 } else { r[1] += 1 } } Intent::Sleep => r[2] += 1, Intent::Forage { .. } => r[3] += 1, Intent::Rest => r[5] += 1, _ => {} }
            }
        }
        println!("day {}", s.day());
        for (i, sp) in ALL.iter().enumerate() {
            let v: Vec<_> = m.values().filter(|r| r.0 as usize == i && r.1[4] == DAY as u32).collect();
            if v.is_empty() { continue; }
            let n = v.len(); let mean = |k: usize| v.iter().map(|r| r.1[k] as u64).sum::<u64>() * 1000 / (n as u64 * DAY as u64);
            println!("  {:12} n {n:3} | per mille of the day: standing walk {:3} real walk {:3} sleep {:3} rest {:3} forage {:3} | no sleep {:3} | standing walk > 1/4 day {:3}", sp.name, mean(0), mean(1), mean(2), mean(5), mean(3), v.iter().filter(|r| r.1[2] == 0).count(), v.iter().filter(|r| r.1[0] * 4 > DAY as u32).count());
        }
    }
}

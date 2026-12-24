//! Adult hares that never sleep in a day: what they do by hour, and hunger at rest.
use fv_wildlife::{body::Intent, save::load_run, units::DAY};
use std::collections::BTreeMap;
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let (mut s, mut b) = load_run(&std::fs::read(&a[1]).unwrap()).expect("ckpt");
    let mut h: BTreeMap<u32, Vec<[u32; 5]>> = BTreeMap::new();
    for t in 0..DAY { s.step(&mut b);
        if t >= 2400 && t < 2430 { for x in s.animals.iter().filter(|x| x.id == 10 || x.id == 14) { println!("t {t} hare {} at {},{} patch {},{} {:?} gut {} fat {} hab {:?}", x.id, x.x, x.y, x.x / 3200, x.y / 3200, x.intent, x.gut.total(), x.fat, s.valley.tile_at(x.x, x.y).hab); } }
        for x in s.animals.iter().filter(|x| x.sp == 1 && x.age_d(s.tick) >= 100) {
            let r = &mut h.entry(x.id).or_insert_with(|| vec![[0; 5]; 24])[(t * 24 / DAY) as usize];
            r[match x.intent { Intent::Forage { .. } => 0, Intent::Walk { .. } => 1, Intent::Rest => 2, Intent::Sleep => 3, _ => 4 }] += 1; } }
    for (id, v) in h { let sl: u32 = v.iter().map(|r| r[3]).sum(); let c = |r: &[u32; 5]| ["F", "W", "r", "S", "."][(0..5).max_by_key(|&k| r[k]).unwrap()];
        println!("hare {id:4} slept {:4.1} h  by hour {}", sl as f32 / 240.0, v.iter().map(c).collect::<String>()); }
}

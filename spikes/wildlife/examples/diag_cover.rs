//! How much of a small valley is each habitat, and how much offers cover to sleep in: W H SEED...
use fv_wildlife::{sim::Sim, world::COVER};
fn main() {
    let a: Vec<u64> = std::env::args().skip(1).map(|x| x.parse().unwrap()).collect();
    for &seed in &a[2..] {
        let s = Sim::new(seed, a[0] as i32, a[1] as i32);
        let mut n = std::collections::BTreeMap::new();
        for t in &s.valley.tiles { *n.entry(format!("{:?} (cover {})", t.hab, COVER[t.hab as usize])).or_insert(0) += 1; }
        println!("seed {seed}: {n:?}");
    }
}

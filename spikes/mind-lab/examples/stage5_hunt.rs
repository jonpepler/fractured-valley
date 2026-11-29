//! Round 2, stage 5: stage 4's hunt valley rerun with the waiting ambusher's prediction
//! (`Case4::principled`), against stage 4's arms, the mechanisms frozen first
//! (`rules::mind_fingerprint`). One row per valley and arm.
//! `cargo run --release --example stage5_hunt -- [valleys] [out.csv]`
use fv_mind_lab::hunt::runs4::*;
use std::fmt::Write as _;

fn par<T: Send>(n: u64, f: impl Fn(u64) -> T + Sync) -> Vec<T> {
    let seeds: Vec<u64> = (1..=n).collect();
    let chunk = seeds.len().div_ceil(4).max(1);
    std::thread::scope(|s| {
        let hs: Vec<_> = seeds.chunks(chunk).map(|c| { let f = &f; s.spawn(move || c.iter().map(|&x| f(x)).collect::<Vec<T>>()) }).collect();
        hs.into_iter().flat_map(|h| h.join().unwrap()).collect()
    })
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let n: u64 = a.get(1).and_then(|x| x.parse().ok()).unwrap_or(300);
    let out = a.get(2).cloned().unwrap_or("out/stage5/hunt.csv".into());
    println!("mind fingerprint {:#018x}", fv_mind_lab::hunt::rules::mind_fingerprint());
    let arms: [(&str, Arm, bool, bool); 4] = [("planned_s4", Arm::Planned, true, false), ("alone_s4", Arm::Alone, false, false), ("planned_s5", Arm::Planned, true, true), ("alone_s5", Arm::Alone, false, true)];
    let res = par(n, |seed| arms.iter().map(|&(_, arm, routes, pr)| { let mut c = Case4::new(seed, 1, arm, routes); c.principled = pr; let (o, x, v) = hunt4(&c);
        // How the plans ended for waiters: signals called on a missing deer, and procedures left.
        let replans: u32 = v.folk.iter().map(|p| p.hunt.as_ref().unwrap().log.replan_at.len() as u32).sum();
        (o, x, replans) }).collect::<Vec<_>>());
    let mut csv = String::from("seed,arm,caught,tick,joiners,declined,silent,signal,replans,left_thirst,left_fear,left_place,left_intent,left_asleep,effort,deer_ran\n");
    let mut caught = vec![vec![false; n as usize]; arms.len()];
    for (k, r) in res.iter().enumerate() { for (j, (o, x, rp)) in r.iter().enumerate() {
        caught[j][k] = o.caught.is_some();
        writeln!(csv, "{},{},{},{},{},{},{},{},{rp},{},{},{},{},{},{},{}", k + 1, arms[j].0, o.caught.is_some() as u8, o.caught.map_or(-1, |c| c.0 as i64), o.joiners, o.declined, o.silent, o.signal.is_some() as u8,
            x.left[0], x.left[1], x.left[2], x.left[3], x.left[4], o.effort, o.deer_ran).unwrap();
    } }
    std::fs::write(&out, csv).unwrap();
    let pair = |i: usize, j: usize| { let (mut a, mut b) = (0, 0); for k in 0..n as usize { match (caught[i][k], caught[j][k]) { (true, false) => a += 1, (false, true) => b += 1, _ => {} } } (a, b) };
    for (i, j) in [(0, 1), (2, 3), (2, 0)] {
        let (a, b) = pair(i, j);
        println!("{} {} against {} {} of {n}: only the first {a}, only the second {b}, sign test p = {:.4}", arms[i].0, caught[i].iter().filter(|&&x| x).count(), arms[j].0, caught[j].iter().filter(|&&x| x).count(), sign_test(a, b));
    }
}

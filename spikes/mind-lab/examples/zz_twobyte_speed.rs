//! Throwaway (not in the patch): ms per tick, and how many others each mind knows.
use fv_mind_lab::wild::sim::{expand_mode, Sim, Spec};
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let mode = expand_mode(&a[1]);
    let warm: u32 = a[2].parse().unwrap();
    let ticks: u32 = a[3].parse().unwrap();
    let threads: usize = a.get(4).and_then(|x| x.parse().ok()).unwrap_or(1);
    let mut s = Sim::build(&Spec::new(&mode, 1, 7300));
    let order: Vec<usize> = (0..s.folk.len()).collect();
    for _ in 0..warm { s.step(threads, &order); }
    let alive = (0..s.folk.len()).filter(|&i| s.w.bodies[i].alive).count();
    let c0 = s.cost.clone();
    let t1 = std::time::Instant::now();
    for _ in 0..ticks { s.step(threads, &order); }
    let dt = t1.elapsed().as_secs_f64();
    let c = &s.cost;
    let rss = std::fs::read_to_string("/proc/self/status").unwrap().lines().find(|l| l.starts_with("VmHWM")).unwrap().split_whitespace().nth(1).unwrap().to_string();
    println!("{} slots {} alive {} | {:.1} ms/tick wall, minds {:.1} feeds {:.1} world {:.1} | peak {} MB", a[1], s.folk.len(), alive, dt * 1000.0 / ticks as f64,
        (c.minds - c0.minds) as f64 / 1e6 / ticks as f64, (c.feeds - c0.feeds) as f64 / 1e6 / ticks as f64, (c.world - c0.world) as f64 / 1e6 / ticks as f64, rss.parse::<u64>().unwrap() / 1024);
}

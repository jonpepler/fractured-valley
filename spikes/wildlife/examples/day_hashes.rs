//! **The same animals, bit for bit?** Runs a gate valley and prints, for each day, the hash of the world and of every mind, so two builds can
//! be compared with `diff`. Use it before and after any change that is only meant to be faster.
//!
//! ```bash
//! WILD_WINTER=lyneham cargo run --release --example day_hashes -- SEED SIZE FROM_CKPT|- DAYS [SAVE_TO] > new.txt
//! ```
//!
//! With a save (`ckpt-<day>.bin` of `long`) it starts from there; `SAVE_TO` keeps the state it ends in. Seconds go to stderr, so the
//! output holds nothing that differs between machines. `WILD_THREADS=N` asks the minds on N threads: the output is the same.
use fv_wildlife::brain::MindBrain;
use fv_wildlife::save::{load_run, minds_hash, save_run};
use fv_wildlife::units::*;

/// (Minds make and drop many small lists: with this a valley takes some 7 % less time.)
#[cfg(not(target_family = "wasm"))]
#[global_allocator]
static ALLOC: mimalloc::MiMalloc = mimalloc::MiMalloc;
fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() < 5 { eprintln!("usage: day_hashes SEED SIZE FROM_CKPT|- DAYS [SAVE_TO]"); std::process::exit(2); }
    let (seed, size, days): (u64, i32, u32) = (args[1].parse().expect("seed"), args[2].parse().expect("size"), args[4].parse().expect("days"));
    let (mut s, mut b) = if args[3] == "-" {
        let winter = if std::env::var("WILD_WINTER").is_ok_and(|v| v == "lyneham") { fv_wildlife::climate::Winter::Lyneham } else { fv_wildlife::climate::Winter::None };
        fv_wildlife::drivers::gate_valley(seed, size, winter, MindBrain::new())
    } else { load_run(&std::fs::read(&args[3]).expect("read the save")).expect("load the save") };
    b.threads = std::env::var("WILD_THREADS").ok().and_then(|v| v.parse().ok()).unwrap_or(1);
    let (mut ticks, t0) = (0u64, std::time::Instant::now());
    for _ in 0..days {
        for _ in 0..DAY { ticks += s.animals.len() as u64; s.step(&mut b); }
        println!("{} {} {:016x} {:016x}", s.day(), s.animals.len(), s.state_hash(), minds_hash(&b));
    }
    let wall = t0.elapsed().as_secs_f64();
    assert_eq!((s.mass_gap(), s.energy_gap(), s.first_impossible()), (0, 0, None), "the books");
    eprintln!("{days} days, {ticks} animal-ticks, {wall:.2} s, {:.0} ns an animal-tick, {} thinks", wall * 1e9 / ticks.max(1) as f64, b.thinks);
    if let Some(p) = args.get(5) { std::fs::write(p, save_run(&s, &b)).expect("save"); }
}

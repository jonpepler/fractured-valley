//! The valley's timing table on this machine:
//!   cargo run --release -p fv-gpu-time            every valley
//!   cargo run --release -p fv-gpu-time -- fire    those with "fire" in their name
//! Exits non-zero if the CPU and the card ever disagree.

use fv_gpu_time::{last_words, scenes::SCENES, time};

fn main() {
    let which = std::env::args().nth(1).unwrap_or_default();
    let threads = std::thread::available_parallelism().map_or(1, |n| n.get());
    println!("the valley's tick, natively; the CPU's side on {threads} threads");
    let (mut told, mut same, mut all, mut any) = (false, true, true, false);
    for sc in SCENES.iter().filter(|s| s.name.contains(&which)) {
        let r = fv_gpu::wait::block(time(sc, async |s| eprint!("\r{s:<60}")));
        eprint!("\r{:<60}\r", "");
        match r {
            Ok(r) => {
                if !told { println!("{}", r.card); told = true }
                println!("\n{}", r.text());
                same &= r.same();
                all &= r.all_on_card();
                any |= r.any_on_card();
            }
            Err(e) => { println!("{e}"); std::process::exit(2) }
        }
    }
    if !told { println!("no valley's name has \"{which}\" in it: {}", SCENES.map(|s| s.name).join(", ")); std::process::exit(2) }
    println!("{}", last_words(same, all, any));
    if !same { std::process::exit(1) }
}

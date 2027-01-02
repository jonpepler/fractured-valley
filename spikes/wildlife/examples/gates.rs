//! Exercises the gate measures (`fv_wildlife::measure`) end to end. **Driven by the Grazer test
//! driver: NOT behaviour.** The numbers it prints say nothing about the gates; three years is
//! inside burn-in and the valley (120 × 120 tiles, under 1 km²) is far smaller than a gate run.
//!
//! ```bash
//! cargo run --release --example gates
//! ```
use fv_wildlife::drivers::Grazer;
use fv_wildlife::measure::{Recorder, SeedSweep};
use fv_wildlife::sim::Sim;
use fv_wildlife::species::*;
use fv_wildlife::units::*;

fn main() {
    let seed = 7;
    let mut s = Sim::new(seed, 120, 120);
    let (w, h) = (s.valley.width_cm(), s.valley.height_cm());
    let mut k = 0u32;
    for (sp, n) in [(ROE_I, 6u32), (HARE_I, 10), (FOX_I, 2), (TIT_I, 10)] {
        for j in 0..n {
            k += 1;
            let x = (k as i64 * 7919 % w as i64) as i32;
            let y = (k as i64 * 104_729 % h as i64) as i32;
            s.place(sp, j % 2 == 0, ALL[sp as usize].family.mature_d + 100, x, y);
        }
    }
    s.close_books();
    let mut rec = Recorder::new(&s);
    let mut b = Grazer;
    rec.record_day(&s);
    for _ in 0..(3 * 365) {
        for _ in 0..DAY { s.step(&mut b); }
        rec.record_day(&s);
    }
    rec.finish();
    println!("**Test driver (Grazer), NOT behaviour: these numbers exercise the code path only.**\n");
    let r = rec.report(seed, None);
    println!("{}", r.markdown());
    for y in &rec.years {
        println!("year {}: births {:?} deaths {:?} fox {:.0} g prey {:.0} g", y.year, y.births, y.deaths, y.fox_g, y.prey_g);
    }
    println!("home ranges closed: {}", rec.ranges.len());
    println!("\n{}", SeedSweep::new(vec![r]).markdown());
}

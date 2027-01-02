//! Warm up a valley of minds for filming (`record --minds`): the valley alone from 1 January to
//! `start_doy` (plants, voles and insects through the spring), then the gate founders (per km²
//! roe 10, hare 15, fox 1, tit 40, at least 2 of each, adults, half female, open edge) with
//! `MindBrain`, run to `end_doy`, writing `out/day-<doy>.bin` (`save::save_run`) at the start of
//! every day from `save_from_doy`.
//!
//! ```bash
//! cargo run --release --example minds_warm -- <seed> <size tiles> <start doy> <end doy> <save from doy> <out dir>
//! cargo run --release --example minds_warm -- 1 125 95 150 120 runs/film
//! ```
use fv_wildlife::brain::MindBrain;
use fv_wildlife::drivers::Grazer;
use fv_wildlife::save::save_run;
use fv_wildlife::sim::{Sim, EPOCH};
use fv_wildlife::species::*;
use fv_wildlife::units::*;
use std::time::Instant;

fn main() {
    let a: Vec<String> = std::env::args().collect();
    if a.len() != 7 { eprintln!("usage: minds_warm <seed> <size> <start doy> <end doy> <save from doy> <out dir>"); std::process::exit(2) }
    let seed: u64 = a[1].parse().unwrap();
    let size: i32 = a[2].parse().unwrap();
    let (start, end, save_from): (u32, u32, u32) = (a[3].parse().unwrap(), a[4].parse().unwrap(), a[5].parse().unwrap());
    let dir = std::path::PathBuf::from(&a[6]);
    std::fs::create_dir_all(&dir).unwrap();
    let t0 = Instant::now();
    let mut s = Sim::new(seed, size, size);
    s.sw.open_edge = true;
    // The valley alone through the winter and spring (no animals yet: the edge is shut meanwhile so
    // none arrive before the founders).
    s.sw.open_edge = false;
    let mut g = Grazer;
    while s.doy() < start { s.step(&mut g); }
    s.sw.open_edge = true;
    assert!(s.animals.is_empty());
    let (w, h) = (s.valley.width_cm(), s.valley.height_cm());
    let km2 = (size as i64 * 8).pow(2) / 1_000_000;
    let mut k = 0u64;
    for (sp, per_km2) in [(ROE_I, 10i64), (HARE_I, 15), (FOX_I, 1), (TIT_I, 40)] {
        for j in 0..(per_km2 * km2).max(2) {
            k += 1;
            let x = (fv_mind_lab::rng::hash(seed, k, 1, 0xf0) % w as u64) as i32;
            let y = (fv_mind_lab::rng::hash(seed, k, 2, 0xf0) % h as u64) as i32;
            s.place(sp, j % 2 == 0, ALL[sp as usize].family.mature_d + 100, x, y);
        }
    }
    s.close_books();
    let mut b = MindBrain::new();
    b.adopt(&s);
    eprintln!("founders on doy {} ({:.1}s for the empty valley)", s.doy(), t0.elapsed().as_secs_f64());
    while s.doy() < end {
        if s.doy() >= save_from {
            std::fs::write(dir.join(format!("day-{}.bin", s.doy())), save_run(&s, &b)).unwrap();
        }
        for _ in 0..DAY { s.step(&mut b); }
        let counts: Vec<String> = (0..fv_wildlife::species::N as u8).map(|sp| format!("{} {}", ALL[sp as usize].name, s.count(sp))).collect();
        eprintln!("doy {:3} {:6.1}s: {} | thinks {} | kills {:?} | gap {} {}", s.doy(), t0.elapsed().as_secs_f64(), counts.join(", "), b.thinks, s.stats.kills, s.mass_gap(), s.energy_gap());
    }
    let _ = EPOCH;
}

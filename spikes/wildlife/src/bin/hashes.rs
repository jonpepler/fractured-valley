//! Prints the pinned determinism hashes. Built natively and for wasm32 (run under node), the
//! output must be identical: `tools/wasm-hashes.sh`. Each line: the state hash after the run, then
//! the hash of the checkpoint bytes (so the save format is pinned too; for runs with minds, the minds' hash comes before it), then the run's name.
use fv_wildlife::brain::MindBrain;
use fv_wildlife::drivers::Grazer;
use fv_wildlife::save;
use fv_wildlife::sim::Sim;
use fv_wildlife::species::*;
use fv_wildlife::units::*;

fn run(seed: u64, days: u32, open_edge: bool) -> Sim {
    let mut s = Sim::new(seed, 120, 120);
    s.sw.open_edge = open_edge;
    let (w, h) = (s.valley.width_cm(), s.valley.height_cm());
    let mut k = 0u32;
    for (sp, n) in [(ROE_I, 12u32), (HARE_I, 20), (FOX_I, 4), (TIT_I, 20)] {
        for j in 0..n {
            k += 1;
            let x = (k as i64 * 7919 % w as i64) as i32; let y = (k as i64 * 104_729 % h as i64) as i32;
            s.place(sp, j % 2 == 0, ALL[sp as usize].family.mature_d + 100, x, y);
        }
    }
    s.close_books();
    let mut b = Grazer;
    for _ in 0..days * DAY { s.step(&mut b); }
    s
}

/// The same check with minds: every species, eight days of January: feeding by rate, sleep, hunts and caches.
/// `cover`: foxes hunt by covering ground (a trial).
fn run_minds(seed: u64, cover: bool) -> (Sim, MindBrain) {
    let mut s = Sim::new(seed, 64, 64);
    let (w, h) = (s.valley.width_cm(), s.valley.height_cm());
    let mut k = 0u32;
    for (sp, n) in [(ROE_I, 6u32), (HARE_I, 8), (FOX_I, 2), (TIT_I, 10)] {
        for j in 0..n {
            k += 1;
            let x = (k as i64 * 7919 % w as i64) as i32; let y = (k as i64 * 104_729 % h as i64) as i32;
            s.place(sp, j % 2 == 0, ALL[sp as usize].family.mature_d + 100, x, y);
        }
    }
    s.close_books();
    let mut b = MindBrain::new();
    if cover { s.sw.cover = fv_wildlife::cover::Cover::new(10, 23, true, false); b = b.trial("coverground"); }
    b.adopt(&s);
    for _ in 0..8 * DAY { s.step(&mut b); }
    (s, b)
}

fn main() {
    {
        let (mut s, mut b) = fv_wildlife::drivers::nesting(31);
        for _ in 0..8 * DAY { s.step(&mut b); }
        println!("{:#018x}  {:#018x}  {:#018x}  minds 64x64 seed 31 8 days of May, eggs hatching (state, minds, save)", s.state_hash(), save::minds_hash(&b), save::check_word(&save::save_run(&s, &b)));
    }
    for (seed, cover) in [(3u64, false), (4, false), (3, true)] {
        let (s, b) = run_minds(seed, cover);
        println!("{:#018x}  {:#018x}  {:#018x}  minds 64x64 seed {seed} 8 days{} (state, minds, save)", s.state_hash(), save::minds_hash(&b), save::check_word(&save::save_run(&s, &b)), if cover { ", foxes cover ground" } else { "" });
    }
    for (seed, edge) in [(1u64, false), (2, true)] {
        let s = run(seed, 30, edge);
        let bytes = save::save(&s);
        println!("{:#018x}  {:#018x}  grazer 120x120 seed {seed} open_edge {edge} 30 days", s.state_hash(), save::check_word(&bytes));
    }
}

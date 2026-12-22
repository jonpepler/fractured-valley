//! M0 gate: the books close exactly every tick, nothing goes negative, and runs are deterministic.

use fv_wildlife::drivers::Grazer;
use fv_wildlife::sim::Sim;
use fv_wildlife::species::*;
use fv_wildlife::units::*;

fn founders(s: &mut Sim) {
    let (w, h) = (s.valley.width_cm(), s.valley.height_cm());
    let mut k = 0u32;
    for (sp, n) in [(ROE_I, 12u32), (HARE_I, 20), (FOX_I, 4), (TIT_I, 20)] {
        for j in 0..n {
            k += 1;
            let x = (k as i64 * 7919 % w as i64) as i32; let y = (k as i64 * 104_729 % h as i64) as i32;
            s.place(sp, j % 2 == 0, ALL[sp as usize].mature_d + 100, x, y);
        }
    }
    s.close_books();
}

fn run(seed: u64, days: u32, check_every: u32) -> (Sim, u64) {
    let mut s = Sim::new(seed, 120, 120);
    founders(&mut s);
    let mut b = Grazer;
    for t in 0..days * DAY {
        s.step(&mut b);
        if t % check_every == 0 || t + 1 == days * DAY {
            assert_eq!(s.mass_gap(), 0, "mass gap at tick {t}");
            assert_eq!(s.energy_gap(), 0, "energy gap at tick {t}");
            assert_eq!(s.first_impossible(), None, "negative pool at tick {t}");
        }
    }
    let h = s.state_hash();
    (s, h)
}

#[test]
fn books_exact_every_tick_for_ten_days() {
    run(1, 10, 1);
}

#[test]
fn books_exact_over_a_year_and_runs_repeat() {
    let (s, h1) = run(7, 365, 97);
    let (_, h2) = run(7, 365, 1_000_000);
    assert_eq!(h1, h2);
    let (_, h3) = run(8, 30, 1_000_000);
    assert_ne!(h1, h3);
    println!("after a year: roe {} hare {} fox {} tit {}; births {:?}; deaths {:?}", s.count(ROE_I), s.count(HARE_I), s.count(FOX_I), s.count(TIT_I), s.stats.births, s.stats.deaths);
}

//! M0 gate: the books close exactly every tick, nothing goes negative, and runs are deterministic.

use fv_wildlife::body::{Food, Intent};
use fv_wildlife::drivers::Grazer;
use fv_wildlife::sim::Brain;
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

/// The dog fox: a mature male in good condition near a vixen with cubs in their den days carries
/// what he catches to her, and the books stay exact.
#[test]
fn dog_fox_provisions_the_vixen() {
    struct Hunt(u32);
    impl Brain for Hunt {
        fn decide(&mut self, sim: &Sim, i: usize) -> Intent {
            let a = &sim.animals[i];
            if a.id == self.0 { Intent::Forage { x: a.x, y: a.y, food: Food::Voles } } else { Intent::Rest }
        }
    }
    let mut s = Sim::new(5, 40, 40);
    let (x, y) = (20 * 800 + 400, 20 * 800 + 400);
    let vixen = s.place(FOX_I, true, 700, x, y);
    let dog = s.place(FOX_I, false, 700, x + 1_000, y);
    s.valley.tile_at_mut(x + 1_000, y).voles = 1_000_000;
    { let a = &mut s.animals[0]; a.fat = FOX.fat_max_mg * 8 / 10; a.preg_n = 4; a.preg_due = s.tick + 5; }
    s.animals[1].fat = FOX.fat_max_mg * 8 / 10;
    s.close_books();
    let mut b = Hunt(dog);
    for _ in 0..10 { s.step(&mut b); }
    assert!(s.count(FOX_I) > 2, "cubs born");
    let vi = s.index_of(vixen).unwrap();
    let di = s.index_of(dog).unwrap();
    let g0 = s.animals[vi].gut.get(Sub::Lean);
    let d0 = s.animals[di].gut.get(Sub::Lean);
    for _ in 0..40 { s.step(&mut b); }
    assert!(s.animals[vi].gut.get(Sub::Lean) > g0 + 20_000, "vixen fed: {} → {}", g0, s.animals[vi].gut.get(Sub::Lean));
    // (He fed himself before the cubs were born; since then his gut has only emptied.)
    assert!(s.animals[di].gut.get(Sub::Lean) < d0, "the dog gave it all away");
    assert_eq!(s.mass_gap(), 0);
    assert_eq!(s.energy_gap(), 0);
    assert_eq!(s.first_impossible(), None);
}

//! Checkpoints: a saved sim loads to the same state, a run resumed from a checkpoint ends where the
//! unbroken run does, and damaged files are refused.

use fv_wildlife::drivers::Grazer;
use fv_wildlife::save::{self, Section};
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

fn start(seed: u64, open_edge: bool) -> Sim {
    let mut s = Sim::new(seed, 120, 120);
    s.sw.open_edge = open_edge;
    founders(&mut s);
    s
}

fn days(s: &mut Sim, n: u32) {
    let mut b = Grazer;
    for _ in 0..n * DAY { s.step(&mut b); }
}

#[test]
fn round_trip_is_exact() {
    let mut s = start(3, false);
    days(&mut s, 5);
    // Mid-day, so intents, guts and moves are not at rest.
    let mut b = Grazer;
    for _ in 0..DAY / 2 + 17 { s.step(&mut b); }
    let x = save::save(&s);
    let l = save::load(&x).expect("loads");
    assert_eq!(l.state_hash(), s.state_hash());
    assert_eq!(save::save(&l), x, "save(load(x)) == x");
    assert_eq!(l.mass_gap(), 0);
    assert_eq!(l.energy_gap(), 0);
}

fn resume_equals_unbroken(seed: u64, open_edge: bool) {
    let (n, k) = (60, 23);
    let mut unbroken = start(seed, open_edge);
    days(&mut unbroken, n);

    let mut first = start(seed, open_edge);
    days(&mut first, k);
    let bytes = save::save(&first);
    drop(first);
    let mut resumed = save::load(&bytes).expect("loads");
    days(&mut resumed, n - k);

    assert_eq!(resumed.tick, unbroken.tick);
    assert_eq!(resumed.state_hash(), unbroken.state_hash(), "resumed run differs (open_edge {open_edge})");
    assert_eq!(save::save(&resumed), save::save(&unbroken));
    assert_eq!(resumed.mass_gap(), 0);
    assert_eq!(resumed.energy_gap(), 0);
}

#[test]
fn resume_equals_unbroken_closed_edge() { resume_equals_unbroken(11, false); }

#[test]
fn resume_equals_unbroken_open_edge() {
    resume_equals_unbroken(12, true);
}

#[test]
fn damaged_files_are_refused() {
    let mut s = start(5, true);
    days(&mut s, 2);
    let x = save::save(&s);
    assert!(save::load(&x).is_ok());
    // Every byte flipped somewhere along the file (a stride keeps this quick), and the last ones.
    let mut at: Vec<usize> = (0..x.len()).step_by(977).collect();
    at.extend(x.len() - 20..x.len());
    for i in at {
        let mut y = x.clone(); y[i] ^= 0x40;
        assert!(save::load(&y).is_err(), "flipped byte {i} accepted");
    }
    // Truncated anywhere, or with bytes added.
    for cut in [0, 7, 8, 16, 40, x.len() / 2, x.len() - 9, x.len() - 1] {
        assert!(save::load(&x[..cut]).is_err(), "truncated at {cut} accepted");
    }
    let mut longer = x.clone(); longer.push(0);
    assert!(save::load(&longer).is_err());
    // Wrong magic or version, even with a good check word.
    let reseal = |mut y: Vec<u8>| { let n = y.len() - 8; let c = save::check_word(&y[..n]); y[n..].copy_from_slice(&c.to_le_bytes()); y };
    let mut y = x.clone(); y[7] = b'2';
    assert!(save::load(&reseal(y)).err().unwrap().contains("magic"));
    let mut y = x.clone(); y[8] = 99;
    assert!(save::load(&reseal(y)).err().unwrap().contains("version"));
    // A changed field with a good check word is caught by the state hash.
    let mut y = x.clone(); let i = x.len() / 2; y[i] ^= 1;
    assert!(save::load(&reseal(y)).is_err());
}

#[test]
fn extra_sections_round_trip() {
    let mut s = start(9, false);
    days(&mut s, 1);
    let extra = vec![Section { tag: *b"BRN1", data: vec![1, 2, 3, 4, 5] }];
    let x = save::save_with(&s, &extra);
    let (l, got) = save::load_with(&x).expect("loads");
    assert_eq!(got, extra);
    assert_eq!(l.state_hash(), s.state_hash());
    assert!(save::load(&x).is_err(), "plain load refuses sections it would drop");
}

//! Round 3 of the mind lab: a repeated telling grounds once (11.1), a thing in sight is an option
//! in choice (11.2 C), and the bounded fluency rule (11.3 B). Determinism (pinned; threads and
//! orders; native against wasm32 is in determinism.rs, which runs `hashes::round3_runs`), and
//! each rule's direction on a few small villages. The many-seed numbers are made by
//! `--example year_study` and `--example forage_measure`.
//! `cargo test --release --test round3 -- --nocapture`
use fv_mind_lab::hashes::round3_runs;
use fv_mind_lab::people::tom::{Flu, EV_PREDICT, FLU_DAY, FLU_MAX};
use fv_mind_lab::store::Store;
use fv_mind_lab::village::runs::{run, run_with, Setup};
use fv_mind_lab::village::year::{run_measured, YearSetup};

const PINNED: [u64; 3] = [0xa75764afe1e4a35d, 0xa3605343d4ccf77b, 0x721fcf8c0c342865];

#[test]
fn round3_runs_give_identical_pinned_hashes() {
    let (a, b) = (round3_runs(), round3_runs());
    for (n, x) in &a { println!("{x:#018x}  {n}"); }
    assert_eq!(a, b);
    assert_eq!(a.iter().map(|x| x.1).collect::<Vec<_>>(), PINNED, "a pinned hash moved: behaviour changed");
}

#[test]
fn round3_same_hash_on_any_thread_count_and_any_order() {
    let mut s = YearSetup::new(5, 3); s.apply_mode("s5+r3+n5");
    let n = 15;
    let fwd: Vec<usize> = (0..n).collect();
    let rev: Vec<usize> = (0..n).rev().collect();
    let mut shuf = fwd.clone();
    for i in (1..n).rev() { let j = (fv_mind_lab::rng::hash(13, i as u64, 0, 0x5f) % (i as u64 + 1)) as usize; shuf.swap(i, j); }
    let reference = run_measured(&s, 1, None, false).0.hash;
    for t in [1, 2, 4, 8] { for (name, o) in [("in order", &fwd), ("reversed", &rev), ("shuffled", &shuf)] {
        let h = run_measured(&s, t, Some(o), false).0.hash;
        println!("{t} thread(s), minds {name}: {h:#018x}");
        assert_eq!(h, reference);
    } }
    // Each switch is in the hash (each hashes a tag of its own when on). That alone can't show it
    // changes behaviour (review finding 4); the tests below check what each one does.
    let base = { let mut s = YearSetup::new(5, 3); s.apply_mode("s5+n5"); run_measured(&s, 1, None, false).0.hash };
    for m in ["once", "sight", "bounded"] {
        let mut s = YearSetup::new(5, 3); s.apply_mode(&format!("s5+n5+{m}"));
        assert_ne!(run_measured(&s, 1, None, false).0.hash, base, "{m} is not in the hash");
    }
}

/// The told places ("water place, told by …") minds made over a short year (live or cold): in
/// total, and the most in one mind.
fn told_places(seed: u64, days: u32, mode: &str) -> (usize, usize) {
    let mut s = YearSetup::new(seed, days); s.apply_mode(mode);
    let v = fv_mind_lab::village::year::run(&s, 1, None).1;
    let per: Vec<usize> = v.folk.iter().map(|p| p.m.place_nodes.iter().filter(|&&n| p.m.store.name(n).starts_with("water place")).count()).collect();
    (per.iter().sum(), per.iter().copied().max().unwrap_or(0))
}

/// 11.1: a repeated telling grounds onto water already known within the claim's uncertainty, or
/// where an earlier telling of the spot went, so minds make fewer told places. Seed 8 is round 2's
/// worst runaway (a mind of 33 MB by the year's end); its runaway had begun by day 12.
#[test]
fn a_repeated_telling_grounds_once() {
    let ((a, am), (b, bm)) = (told_places(8, 12, "s5"), told_places(8, 12, "s5+once"));
    println!("seed 8, 12 days: told places made {a} (most in one mind {am}) with round 2's rule; {b} (most {bm}) grounded once");
    assert!(b < a, "grounding once should make fewer told places ({b} against {a})");
    assert!(bm < am);
}

/// 11.2 C: with food in sight an option, a village eats more, and minds walk to what they see.
#[test]
fn a_thing_in_sight_is_an_option() {
    for seed in 1..=3 {
        let meals = |mode: &str| {
            let mut s = Setup::new(seed, 20, 8); s.apply_mode(mode);
            let mut went = 0u32;
            // (Review: walks to fruit only; water in sight is an option too.)
            let fruit = |w: &str| w.strip_prefix("go to what I see, ").and_then(|r| r.split(' ').next()).and_then(|x| x.parse::<u32>().ok()).is_some_and(|id| id >= fv_mind_lab::village::runs::BUSH0);
            let (rec, _) = run_with(&s, 1, None, &mut |v, _| { for p in &v.folk { if fruit(&p.m.last.why) { went += 1; } } });
            (rec.day.iter().map(|d| d.meals).sum::<u32>(), went)
        };
        let ((m0, w0), (m1, w1)) = (meals("s5"), meals("s5+sight"));
        println!("seed {seed}: meals {m0} → {m1}; walks to fruit seen {w0} → {w1}");
        assert_eq!(w0, 0);
        assert!(w1 > 0);
        assert!(m1 > m0, "meals should rise with food in sight an option");
    }
}

/// 11.3 B: the bounded rule's bookkeeping saturates and is capped per day.
#[test]
fn the_bounded_fluency_rule_saturates_and_is_capped() {
    let mut f = Flu::default();
    let evs: Vec<i32> = (0..10).map(|_| f.take(true, 1)).collect();
    println!("day 1: {evs:?}");
    assert_eq!(evs.iter().filter(|&&e| e > 0).count(), FLU_DAY as usize, "at most FLU_DAY checks a day count");
    assert_eq!(evs[0], EV_PREDICT);
    assert!(evs[1] < evs[0], "it saturates");
    // A new day counts again; held evidence never passes FLU_MAX, however long it runs.
    let mut f = Flu::default();
    for d in 1..=2000 { for _ in 0..FLU_DAY { f.take(true, d); f.take(false, d); } assert!(f.r <= FLU_MAX && f.s <= FLU_MAX); }
    println!("after 2,000 days without fading: kept {} broken {} (cap {FLU_MAX})", f.r, f.s);
    // With the nightly fade, it levels off below the cap.
    let mut f = Flu::default();
    for d in 1..=400 { for _ in 0..FLU_DAY { f.take(true, d); } f.night(fv_mind_lab::people::person::REP_KEEP); }
    println!("after 400 days with fading: kept {}", f.r);
    assert!(f.r < FLU_MAX);
}

/// 11.3 B in a village: checks of someone who stood in view all along don't count, and the rule
/// warms a village less than round 2's.
#[test]
fn the_bounded_fluency_rule_counts_only_checks_that_could_fail() {
    let warmth = |mode: &str| {
        let mut s = Setup::new(2, 20, 6); s.apply_mode(mode);
        let v = run(&s, 1, None).1;
        let n = v.folk.len();
        let w: i64 = v.folk.iter().map(|p| (0..n).filter(|&j| j != p.i).map(|j| p.warmth(j) as i64).sum::<i64>()).sum();
        let st = v.folk.iter().fold([0u64; 4], |mut a, p| { for k in 0..4 { a[k] += p.s5().unwrap().flu_stats[k]; } a });
        (w as f64 / (n * (n - 1)) as f64, st)
    };
    let ((w0, s0), (w1, s1), (w2, _)) = (warmth("s5"), warmth("s5+bounded"), warmth("s5+nofluency"));
    println!("mean warmth: round 2's rule {w0:.1}, bounded {w1:.1}, off {w2:.1}; bounded checks counted {}, could not fail {}, past the day's cap {}, evidence {}", s1[0], s1[1], s1[2], s1[3]);
    assert_eq!(s0, [0; 4], "round 2's rule keeps no bounded bookkeeping");
    assert!(s1[0] > 0 && s1[1] > 0, "some checks count and some could not fail");
    assert!(w1 < w0, "bounded warms less than unbounded");
    assert!(w1 > w2, "bounded still warms more than off");
}

//! Round 2, stage 5: the world API, the sense of time, theory of mind, habits in the full mind,
//! outsiders, and the principled hunting decisions. Determinism (pinned, threads and orders; the
//! native and wasm32 comparison is in determinism.rs, which runs `hashes::stage5_runs` too), the
//! frozen mechanisms, and the stage's small behavioural checks. The 200-valley numbers are made by
//! `--example stage5_study` and `--example stage5_hunt`.
//! `cargo test --release --test stage5 -- --nocapture`
use fv_mind_lab::hashes::stage5_runs;
use fv_mind_lab::people::api::{light_at, tod_of, TOD_NAMES};
use fv_mind_lab::village::runs::{run, Setup};

const PINNED: [u64; 4] = [0xefcef50419f36c2e, 0x1abae0c812e61f2b, 0xb8b23cf9147b855b, 0x41794034e86b2aa1];
const MIND_FINGERPRINT: u64 = 0xa53de664b4d4a68d;

#[test]
fn stage5_runs_give_identical_pinned_hashes() {
    let (a, b) = (stage5_runs(), stage5_runs());
    for (n, x) in &a { println!("{x:#018x}  {n}"); }
    assert_eq!(a, b);
    assert_eq!(a.iter().map(|x| x.1).collect::<Vec<_>>(), PINNED, "a pinned hash moved: behaviour changed");
}

#[test]
fn the_mind_mechanisms_are_frozen() {
    let f = fv_mind_lab::hunt::rules::mind_fingerprint();
    println!("mind fingerprint {f:#018x}");
    assert_eq!(f, MIND_FINGERPRINT, "a frozen mechanism changed: rerun every stage-5 comparison");
}

#[test]
fn stage5_same_hash_on_any_thread_count_and_any_order() {
    let n = 16;
    let fwd: Vec<usize> = (0..n).collect();
    let rev: Vec<usize> = (0..n).rev().collect();
    let mut shuf = fwd.clone();
    for i in (1..n).rev() { let j = (fv_mind_lab::rng::hash(11, i as u64, 0, 0x5f) % (i as u64 + 1)) as usize; shuf.swap(i, j); }
    let mut s = Setup::new(7, n, 4); s.apply_mode("s5+habits+stranger");
    let reference = run(&s, 1, None).0.hash;
    for t in [1, 2, 4, 8] { for (name, o) in [("in order", &fwd), ("reversed", &rev), ("shuffled", &shuf)] {
        let h = run(&s, t, Some(o)).0.hash;
        println!("{t} thread(s), minds {name}: {h:#018x}");
        assert_eq!(h, reference);
    } }
}

#[test]
fn stage5_hash_is_not_blind() {
    let m = |x: &str| { let mut s = Setup::new(4, 12, 2); s.apply_mode(x); run(&s, 1, None).0.hash };
    let base = m("s5");
    for x in ["s5+habits", "s5+nofluency", "s5+noq", "s5+alone", "s5+local", "s5+nomodel"] { let h = m(x); println!("{x}: {h:#018x} vs {base:#018x}"); assert_ne!(h, base, "{x} must move the hash"); }
    // ...and stage 5 off is the earlier village exactly (its pins are in village_determinism.rs).
    assert_ne!(run(&Setup::new(4, 12, 2), 1, None).0.hash, base);
}

/// The light gives every time of day in order, and night is dark.
#[test]
fn the_light_tells_the_time_of_day() {
    let mut seen = vec![];
    for t in 0..301 { let k = tod_of(light_at(t)); if seen.last() != Some(&k) { seen.push(k); } }
    println!("{:?}", seen.iter().map(|&k| TOD_NAMES[k]).collect::<Vec<_>>());
    // (Dark at the first tick of a day: the sun is on the horizon.)
    assert_eq!(seen, vec![5, 0, 1, 2, 3, 4, 5]);
}

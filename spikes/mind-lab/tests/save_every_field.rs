//! Bug 84's brothers: a save must give back every field of every mind and of the world, not
//! only a run that hashes the same. `long::ck`'s `inplace!` makes each field be named, written or
//! skipped, but a skipped field is the writer's word that it is rebuilt or set again before it is
//! read, and nothing checked that word: `Mind::fade_now` was skipped and never saved (bug 84).
//!
//! Here a village with many mode parts on runs 6 days, is saved and loaded, and each top-level
//! field (as `Debug` prints it) of each mind and of the world is compared with the unbroken run's.
//! A new field that a save loses fails this test as soon as the mode gives it a value. Only the
//! fields below may differ, each because it is a cache or is set again before it is read.

use fv_mind_lab::wild::save::{load, save};
use fv_mind_lab::wild::sim::{Sim, Spec};

/// May differ after a load, and why.
const MIND_MAY_DIFFER: [(&str, &str); 5] = [
    ("store", "its compiled cache is rebuilt on first use"),
    ("ep_memo", "a memo of `backlog`, cleared by clone too"),
    ("at", "set at the start of each think, before anything reads it"),
    ("season", "set by the bridge just before each think"),
    ("life_h", "set by the bridge just before each think"),
];
const WORLD_MAY_DIFFER: [(&str, &str); 4] = [
    ("walk_want", "within a tick only"),
    ("walk_left", "within a tick only"),
    ("walk_sum", "within a tick only"),
    ("walk_log", "a measure, never read by the world"),
];

/// The top-level fields of a struct's `Debug` print, as (name, value).
fn fields(s: &str) -> Vec<(String, String)> {
    let b = s.find('{').expect("a struct") + 1;
    let body = &s[b..s.len() - 1];
    let (mut out, mut d, mut st, mut q) = (vec![], 0i32, 0usize, false);
    let bs = body.as_bytes();
    for (i, &c) in bs.iter().enumerate() {
        if c == b'"' && (i == 0 || bs[i - 1] != b'\\') { q = !q; }
        if q { continue; }
        match c {
            b'{' | b'[' | b'(' => d += 1,
            b'}' | b']' | b')' => d -= 1,
            b',' if d == 0 => { out.push(body[st..i].trim().to_string()); st = i + 1; }
            _ => {}
        }
    }
    out.push(body[st..].trim().to_string());
    out.into_iter().filter_map(|f| { let k = f.find(':')?; Some((f[..k].trim().to_string(), f[k + 1..].to_string())) }).collect()
}

fn differing(a: &str, b: &str, may: &[(&str, &str)], what: &str, bad: &mut Vec<String>) {
    let (fa, fb) = (fields(a), fields(b));
    assert_eq!(fa.iter().map(|x| &x.0).collect::<Vec<_>>(), fb.iter().map(|x| &x.0).collect::<Vec<_>>());
    for (n, _) in may { assert!(fa.iter().any(|x| x.0 == *n), "{what}.{n} is allowed to differ but is no longer a field"); }
    for ((k, v), (_, w)) in fa.iter().zip(&fb) {
        if v != w && !may.iter().any(|m| m.0 == k) && !bad.contains(&format!("{what}.{k}")) { bad.push(format!("{what}.{k}")); }
    }
}

#[test]
fn a_save_gives_back_every_field_of_the_minds_and_the_world() {
    let mode = "T3-base13t+emptyfade+harmwalk+empty+seenwater+seenfood+pcap8+walkcell+maphold+walkonce+approachown+sightempty+foundwater+judge+rest3";
    let mut s = Sim::build(&Spec::new(mode, 10, 8));
    s.run_days(6, 1);
    let l = load(&save(&mut s, &[])).expect("the save loads").sim;
    assert!(s.folk.len() > 50 && s.folk.len() == l.folk.len());
    let mut bad = vec![];
    for (x, y) in s.folk.iter().zip(&l.folk) { differing(&format!("{:?}", x.p.m), &format!("{:?}", y.p.m), &MIND_MAY_DIFFER, "mind", &mut bad); }
    differing(&format!("{:?}", s.w), &format!("{:?}", l.w), &WORLD_MAY_DIFFER, "world", &mut bad);
    assert!(bad.is_empty(), "lost or changed by a save and load: {bad:?}");
}

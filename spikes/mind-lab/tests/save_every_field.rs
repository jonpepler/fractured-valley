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

/// Saved but not in the state hash, and why. A saved field missing from both the hash and this
/// list fails `every_saved_field_is_hashed_or_named`.
const MIND_SAVED_NOT_HASHED: [(&str, &str); 8] = [
    ("who", "seeds the hasher (`StateHasher::new(self.who)`)"),
    ("geo", "set when the mind is made, from its species, and never changed"),
    ("unlearnt", "set when the mind is made, from its species, and never changed"),
    ("spare_places", "set when the mind is made, from its species, and never changed"),
    ("feelings", "set when the mind is made, from its species, and never changed"),
    ("food2", "set when the mind is made, from its species, and never changed"),
    ("trace", "a debugging switch that only prints"),
    ("dt", "the ticks a step integrates, set before each step"),
];
const WORLD_SAVED_NOT_HASHED: [(&str, &str); 1] = [
    ("x_tally", "a measure: wounds counted for reports, never read by the world"),
];

/// The names `self.NAME` within `src` from `start` to the first `end` after it.
fn hashed(src: &str, start: &str, end: &str) -> Vec<String> {
    let b = src.find(start).unwrap_or_else(|| panic!("no `{start}`"));
    let body = &src[b..b + src[b..].find(end).expect("its end")];
    after(body, "self.")
}
/// The identifiers just after each `pre` not itself inside an identifier.
fn after(s: &str, pre: &str) -> Vec<String> {
    let id = |c: char| c.is_ascii_alphanumeric() || c == '_';
    let mut out = vec![];
    for (i, _) in s.match_indices(pre) {
        if s[..i].chars().next_back().is_some_and(id) { continue; }
        let n: String = s[i + pre.len()..].chars().take_while(|&c| id(c)).collect();
        if !n.is_empty() { out.push(n); }
    }
    out
}
/// The fields an `inplace!(NAME { .. } skip ..)` writes.
fn written(src: &str, name: &str) -> Vec<String> {
    let b = src.find(&format!("inplace!({name} {{")).unwrap_or_else(|| panic!("no inplace! for {name}")) + name.len() + 10;
    src[b..b + src[b..].find('}').unwrap()].split(',').map(|f| f.trim().to_string()).filter(|f| !f.is_empty()).collect()
}
/// Names saved by a later `PRE.NAME.ck(c)` or `PRE.NAME.part.ck(c)`.
fn saved_later(src: &str, pre: &str) -> Vec<String> {
    let id = |c: char| c.is_ascii_alphanumeric() || c == '_' || c == '.';
    let mut out = vec![];
    for (i, _) in src.match_indices(pre) {
        if src[..i].chars().next_back().is_some_and(|c| c.is_ascii_alphanumeric() || c == '_') { continue; }
        let tail: String = src[i + pre.len()..].chars().take_while(|&c| id(c)).collect();
        if tail.ends_with(".ck") { out.push(tail.split('.').next().unwrap().to_string()); }
    }
    out
}
fn check(what: &str, fields: &[String], saved: &[String], hashed: &[String], named: &[(&str, &str)], bad: &mut Vec<String>) {
    for (n, _) in named {
        assert!(fields.iter().any(|f| f == n), "{what}.{n} is named but is no longer a field");
        assert!(saved.iter().any(|f| f == n) && !hashed.iter().any(|f| f == n), "{what}.{n} is named as saved and not hashed, but isn't");
    }
    for f in fields {
        if saved.contains(f) && !hashed.contains(f) && !named.iter().any(|x| x.0 == f) { bad.push(format!("{what}.{f}")); }
    }
}

/// uax2's brothers: every field a save writes is in the state hash or named above with its reason,
/// so two runs that hash alike can't differ in something a load brings back. Read from the source:
/// the hash's `self.NAME`s, and the `inplace!` lists and later `.ck(c)`s of the save.
#[test]
fn every_saved_field_is_hashed_or_named() {
    let (mind, ck, save_rs, world) = (include_str!("../src/mind.rs"), include_str!("../src/long/ck.rs"), include_str!("../src/wild/save.rs"), include_str!("../src/wild/world.rs"));
    let s = Sim::build(&Spec::new("T3-base13t+emptyfade+harmwalk", 10, 1));
    let names = |d: String| fields(&d).into_iter().map(|x| x.0).collect::<Vec<_>>();
    let (mf, wf) = (names(format!("{:?}", s.folk[0].p.m)), names(format!("{:?}", s.w)));
    let mut ms = written(ck, "crate::mind::Mind");
    ms.extend(saved_later(ck, "m.")); ms.extend(saved_later(save_rs, "m."));
    let mut ws = written(save_rs, "World");
    ws.extend(saved_later(save_rs, "self.w."));
    let mh = hashed(mind, "impl<S: Store> Hash for Mind<S> {", "\n}\n");
    let wh = hashed(world, "pub fn hash_into(&self, h: &mut StateHasher) {", "\n    }\n");
    for f in ms.iter().filter(|f| mf.contains(f)) { assert!(!f.is_empty()); }
    let mut bad = vec![];
    check("mind", &mf, &ms, &mh, &MIND_SAVED_NOT_HASHED, &mut bad);
    check("world", &wf, &ws, &wh, &WORLD_SAVED_NOT_HASHED, &mut bad);
    assert!(bad.is_empty(), "saved but neither hashed nor named with a reason: {bad:?}");
}

//! A villager's mind from a damaged file, or one made to do harm: refused with a reason, or read
//! and then lived with. Never a crash, a hang, or memory asked for by a number in the file.
//!
//! By hand, for the long run: `CASES=100000 DAYS=20 cargo test --release --test damaged_minds`.

use fv_mind_lab::graph::{link_key, Anchor};
use fv_mind_lab::long::ck::{Ck, Cx, FORM};
use fv_mind_lab::mind::{Mind, Puzzle};
use fv_mind_lab::rng::hash;
use fv_mind_lab::wild::save::{load, save};
use fv_mind_lab::wild::sim::{expand_mode, Sim, Spec, GAME_ARM};
use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::panic::{catch_unwind, AssertUnwindSafe};

/// The system's allocator, noting the largest single request each thread makes.
struct Noting;
thread_local! { static LARGEST: Cell<usize> = const { Cell::new(0) }; }
fn note(n: usize) { let _ = LARGEST.try_with(|l| l.set(l.get().max(n))); }
unsafe impl GlobalAlloc for Noting {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 { note(l.size()); unsafe { System.alloc(l) } }
    unsafe fn alloc_zeroed(&self, l: Layout) -> *mut u8 { note(l.size()); unsafe { System.alloc_zeroed(l) } }
    unsafe fn realloc(&self, p: *mut u8, l: Layout, n: usize) -> *mut u8 { note(n); unsafe { System.realloc(p, l, n) } }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) { unsafe { System.dealloc(p, l) } }
}
#[global_allocator]
static NOTING: Noting = Noting;

fn from_env(name: &str, or: u64) -> u64 { std::env::var(name).ok().and_then(|v| v.parse().ok()).unwrap_or(or) }

/// The game's villagers, 24 of them, some days in.
fn village() -> Sim {
    let mut s = Sim::build(&Spec::new(&expand_mode(&format!("{GAME_ARM}+small+v2+p8+w1+cap24")), 1, 6));
    s.run_days(from_env("DAYS", 1) as _, 1);
    s
}
fn written(m: &mut impl Ck) -> Vec<u8> { let mut c = Cx::writer().in_form(FORM); m.ck(&mut c); c.buf }
/// Read into `m`, as from a file saved at tick `now`.
fn read(m: &mut impl Ck, b: Vec<u8>, now: u32) -> Result<(), String> {
    let mut c = Cx::reader(b).in_form(FORM);
    c.now = now;
    m.ck(&mut c);
    match c.error() { Some(e) => Err(e.into()), None if !c.at_end() => Err("bytes left over".into()), None => Ok(()) }
}
/// One byte changed; in a third of cases up to three.
fn damaged(good: &[u8], k: u64) -> Vec<u8> {
    let r = |j| hash(0x5afe, k, j, 0x0189);
    let mut b = good.to_vec();
    for j in 0..if r(0) % 3 == 0 { 1 + r(9) % 3 } else { 1 } {
        let at = (r(1 + 8 * j) % b.len() as u64) as usize;
        b[at] = match r(2 + 8 * j) % 5 { 0 => r(3 + 8 * j) as u8, 1 => b[at] ^ 1, 2 => b[at] ^ 2, 3 => b[at] ^ (1 << (r(4 + 8 * j) % 7)), _ => b[at].wrapping_add(2) };
    }
    b
}

#[test]
fn a_villagers_damaged_mind_is_refused_or_lived_with() {
    let good = village();
    let order: Vec<usize> = (0..good.folk.len()).collect();
    let (mut refused, mut lived) = (0, 0);
    for k in 0..from_env("CASES", 2_000) {
        let i = k as usize % good.folk.len();
        // (The villager's own number, then the mind, then what it holds of it: only the mind is damaged.)
        let now = good.folk[i].mental.tick();
        let mut p = good.folk[i].p.clone();
        let (all, from) = (written(&mut p), written(&mut p.i).len());
        let to = from + written(&mut p.m).len();
        let b = [&all[..from], &damaged(&all[from..to], k), &all[to..]].concat();
        let got = catch_unwind(AssertUnwindSafe(|| read(&mut p, b, now))).unwrap_or_else(|_| panic!("case {k} crashed as it was read"));
        if got.is_err() { refused += 1; continue; }
        lived += 1;
        let mut sim = good.clone();
        sim.folk[i].p = p;
        catch_unwind(AssertUnwindSafe(|| for _ in 0..40 { sim.step(1, &order) })).unwrap_or_else(|_| panic!("case {k} was read, then crashed"));
    }
    println!("{refused} refused, {lived} lived with");
    assert!(refused > 0 && lived > 0);
}

/// The same through the whole file, its outer check made good again, as someone who means harm would.
#[test]
fn a_damaged_village_is_refused_or_lived_with() {
    let mut s = village();
    let (file, order) = (save(&mut s, &[]), (0..s.folk.len()).collect::<Vec<_>>());
    let end = file.len() - 16;
    let seal = |b: &mut Vec<u8>| { let e = b.len() - 8; let v = check(&b[..e]); b[e..].copy_from_slice(&v.to_le_bytes()); };
    let (mut refused, mut lived) = (0, 0);
    for k in 0..from_env("FILES", 100) {
        let mut b = file[..20].to_vec();
        b.extend(damaged(&file[20..end], k)); b.extend(&file[end..]);
        seal(&mut b);
        let mut got = load(&b);
        // (The refusal names the hash the run would have needed.)
        if let Some(h) = got.as_ref().err().and_then(|e| e.0.strip_prefix("the loaded run's hash 0x")).map(|h| u64::from_str_radix(&h[..16], 16).unwrap()) {
            b[end..end + 8].copy_from_slice(&h.to_le_bytes());
            seal(&mut b);
            got = load(&b);
        }
        match got { Err(_) => refused += 1, Ok(mut l) => { lived += 1; for _ in 0..40 { l.sim.step(1, &order); } } }
    }
    println!("{refused} refused, {lived} lived with");
    assert!(refused > 0 && lived > 0);
}
/// A place a villager knows points at its thing in the villager's own picture of the world. One that isn't there crashed two of 12,000 damaged files.
#[test]
fn a_place_without_its_thing_is_refused() {
    let mut s = village();
    for _ in 0..40 { let order: Vec<usize> = (0..s.folk.len()).collect(); s.step(1, &order); }
    assert!(load(&save(&mut s, &[])).is_ok());
    let who = s.folk.iter().position(|v| !v.mental.known.is_empty()).expect("somebody knows a place");
    let (good, things) = (s.folk[who].mental.known[0].clone(), s.folk[who].scene.things.len() as u32);
    for which in 0..3 {
        let k = &mut s.folk[who].mental.known[0];
        *match which { 0 => &mut k.ti, 1 => &mut k.tj, _ => &mut k.bi } = things + 1_000_000;
        let e = load(&save(&mut s, &[])).err().map(|e| e.0).unwrap_or_default();
        assert!(e.contains("a place whose thing isn't in its picture"), "{which}: {e}");
        s.folk[who].mental.known[0] = good.clone();
    }
    assert!(load(&save(&mut s, &[])).is_ok());
}
/// The file's outer check (`wild::save`).
fn check(b: &[u8]) -> u64 {
    let mix = fv_mind_lab::rng::mix;
    b.chunks(8).fold(mix(0x3a1d_c4ec_0b17_f11e ^ b.len() as u64), |h, p| { let mut a = [0u8; 8]; a[..p.len()].copy_from_slice(p); mix(h ^ u64::from_le_bytes(a)) })
}

/// A number in a file can't make the reader ask for more memory than the file could fill. An anchor
/// on node 4,294,967,294 once asked for 25 GB.
#[test]
fn no_number_in_a_file_asks_for_memory() {
    let mut s = village();
    let m = &mut s.folk[0].p.m;
    let good = written(m);
    let most = |m: &Mind, b: Vec<u8>| { let mut m = m.clone(); LARGEST.with(|l| l.set(0)); let r = read(&mut m, b, u32::MAX); (r, LARGEST.with(|l| l.get())) };
    let (r, plain) = most(m, good.clone());
    assert_eq!(r, Ok(()));

    let mut far = m.clone();
    far.store.ov.anchors.last_mut().unwrap().0 = u32::MAX - 1;
    let (r, asked) = most(m, written(&mut far));
    assert!(r.as_ref().is_err_and(|e| e.contains("an anchor for a node that isn't there")), "{r:?}");
    assert!(asked <= 2 * plain, "asked for {asked} bytes");

    // Every number in the mind in turn, made huge.
    let huge: Vec<Vec<u8>> = [1 << 20, i32::MAX as i64, u32::MAX as i64 - 1, 1 << 40, i64::MAX].iter().map(|&x| { let mut c = Cx::writer(); c.v(x); c.buf }).collect();
    let (mut n, mut worst) = (0u64, 0);
    for at in 0..good.len() {
        // (A number starts where the one before it ended.)
        if at > 0 && good[at - 1] & 128 != 0 { continue; }
        let end = at + good[at..].iter().position(|b| b & 128 == 0).unwrap() + 1;
        let mut b = good[..at].to_vec();
        b.extend(&huge[n as usize % huge.len()]); b.extend(&good[end..]);
        n += 1;
        worst = worst.max(most(m, b).1);
    }
    println!("{n} numbers; the largest request {worst} bytes, {plain} for the good mind of {} bytes", good.len());
    assert!(worst <= 2 * plain, "asked for {worst} bytes");
}

/// In range, but senseless: refused by name, not mended.
#[test]
fn a_mind_that_makes_no_sense_is_refused() {
    let mut s = village();
    // (By its own clock, which isn't the world's.)
    let now = s.folk[0].mental.tick();
    assert!(load(&save(&mut s, &[])).is_ok());
    let mut ahead = s.clone();
    ahead.folk[0].p.m.last_think = Some(now + 1);
    let e = load(&save(&mut ahead, &[])).err().expect("a village with a memory from after the save is refused").0;
    assert!(e.contains("a memory from after the save"), "{e}");
    // (Found by the long run: a child fetched by villager 4,294,959,103 of 24.)
    let mut fetched = s.clone();
    let who = &mut fetched.w.x9.fetch;
    assert!(!who.is_empty(), "nobody's fetchers are kept");
    who[0] = 4_294_959_103;
    let e = load(&save(&mut fetched, &[])).err().expect("a village whose child is fetched by nobody there is refused").0;
    assert!(e.contains("a carer who isn't there"), "{e}");
    // (Found the same way: another villager last seen at place 51 of 18.)
    let mut lost = s.clone();
    lost.folk[0].p.s5.as_mut().expect("the village's people model each other").models[1].place = i16::MAX;
    let e = load(&save(&mut lost, &[])).err().expect("a village where one was last seen nowhere there is is refused").0;
    assert!(e.contains("a place that isn't there"), "{e}");
    let m = &mut s.folk[0].p.m;
    assert_eq!(read(&mut m.clone(), written(m), now), Ok(()));
    let (nodes, places) = (m.store.ov.val.len() as u32, m.place_nodes.len());
    let refused = |m: &Mind, why: &str, f: &dyn Fn(&mut Mind)| {
        let mut x = m.clone();
        f(&mut x);
        let r = read(&mut m.clone(), written(&mut x), now);
        assert!(r.as_ref().is_err_and(|e| e.contains(why)), "wanted \"{why}\", got {r:?}");
    };
    refused(m, "a memory from after the save", &|x| x.last_think = Some(now + 1));
    refused(m, "a memory from after the save", &|x| x.puzzle = Some(Puzzle { place: 0, kind: 0, strength: 1, since: now + 1 }));
    refused(m, "a place that isn't there", &|x| x.puzzle = Some(Puzzle { place: places, kind: 0, strength: 1, since: now }));
    refused(m, "a node that isn't there", &|x| x.goal = Some(nodes));
    refused(m, "a node that isn't there", &|x| x.place_nodes[0] = nodes);
    refused(m, "two places that are one", &|x| x.place_nodes[0] = x.place_nodes[1]);
    refused(m, "an unknown kind of thing", &|x| x.entity_kinds[0] = x.kinds.len() as u16);
    refused(m, "places and expectations that disagree", &|x| { x.expect.pop(); });
    refused(m, "anchors out of order", &|x| x.store.ov.anchors.swap(0, 1));
    refused(m, "an anchor off the map", &|x| x.store.ov.anchors[0].1 = Anchor::Place { x: i16::MIN, y: 0 });
    refused(m, "a mind's own nodes disagree", &|x| { x.store.ov.new_keys.push(0); });
    refused(m, "a weight for a link that isn't there", &|x| { x.store.fast.keys = vec![link_key(0, 60_000)]; x.store.fast.vals = vec![1]; });
    refused(m, "a place seen on a night still to come", &|x| x.place_seen = vec![x.nights + 1]);
    refused(m, "thinking's settings", &|x| x.params.min_act = 0);
    refused(m, "thinking's settings", &|x| x.params.hops = 1 << 40);
    refused(m, "a mood past its range", &|x| x.mods.stress = 1_001);
    // (`Config::no_gain`, a mind's doubt of things it went for.)
    use fv_mind_lab::mind::{NoGain, NOGAIN_KEEP, NOGAIN_MAX};
    let mut g = m.clone();
    g.cfg.no_gain = true;
    g.no_gain = vec![NoGain { id: 7, best: 3, need: 600, since: now, last: now, doubt: NOGAIN_MAX }];
    assert_eq!(read(&mut g.clone(), written(&mut g.clone()), now), Ok(()));
    refused(&g, "a memory from after the save", &|x| x.no_gain[0].since = now + 1);
    refused(&g, "a memory from after the save", &|x| x.no_gain[0].last = now + 1);
    refused(&g, "a thing gone for past its range", &|x| x.no_gain[0].doubt = NOGAIN_MAX + 1);
    refused(&g, "a thing gone for past its range", &|x| x.no_gain[0].best = -1);
    refused(&g, "more things gone for than a mind keeps", &|x| x.no_gain = vec![x.no_gain[0]; NOGAIN_KEEP + 1]);
}

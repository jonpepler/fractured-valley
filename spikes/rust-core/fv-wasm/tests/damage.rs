//! Damaged saves (lead, 25 Dec): real saves, changed as a disk, a network
//! or a hostile peer might change them, never panic the readers, never take
//! more than 10 s, and never take more memory than a few times what the
//! largest real save a peer can send takes. Each case is refused, saying
//! why, or loads and steps 10 ticks.
//!
//! The corpus: a whole box, a generated world and a sandbox save with
//! people, plants and rot, each as the build before wrote it (the old-save
//! fixtures: FVRB, FVS8 and an FVRB inside the sandbox's frame) and as this
//! one does (FVRD, FVSA, FVRI, FVSI; a sandbox save with and without the build id in
//! its frame), read on the peer path (`checkpoint::try_import`,
//! `Sandbox::load_bytes`) and the local one (`try_import_local` for the
//! whole boxes, `Sandbox::load_bytes_local`). And two worlds with people from
//! before today's layout of them, through fv-body's own reader. And a valley
//! from before 27 Dec opened as one and saved again (its generator tag FVGR),
//! on both paths. (A bare generated checkpoint
//! on the local path has no reader in the page yet: its limits are its own
//! box's, a follow-up.)
//!
//! Each case's damage comes from its seed (`case`: the case number), so any
//! failure repeats: one to four bytes changed; a cut; a count or length
//! (the header's, each section's after its tag, the extension slot's
//! entries' and the sandbox frame's) set to 0, 1, one less or more, a u32's
//! or u64's most, or huge; a word anywhere set so; or a format's version
//! (a magic's last byte, the frame's, the sandbox state's) made another. Most cases then give
//! the bytes their length again (and the sandbox frame its digest), so the
//! damage reaches the readers past those checks.
//!
//! Memory is counted by this binary's allocator; a case that allocates past
//! the limit fails (past four times it, the allocator refuses, and the
//! process stops: `FV_DAMAGE_CASE_FILE` names the case it was on).
//!
//! `damage_sampled` runs a few minutes (`FV_DAMAGE_SECS`, 150); the nightly
//! `damage_for_an_hour` 3 600 s (`slow-tests.yml`). `FV_DAMAGE_FROM` starts
//! at another case number.
#![cfg(all(feature = "bodies", feature = "rot", feature = "plants"))]

use fv_core::checkpoint;
use fv_wasm::sandbox::Sandbox;
use std::alloc::{GlobalAlloc, Layout, System};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::time::{Duration, Instant};

struct Counting;
static NOW: AtomicUsize = AtomicUsize::new(0);
static PEAK: AtomicUsize = AtomicUsize::new(0);
/// Past this, allocation fails (the process stops: a case far past the limit).
static HARD: AtomicUsize = AtomicUsize::new(usize::MAX);

unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        let n = NOW.fetch_add(l.size(), Relaxed) + l.size();
        if n > HARD.load(Relaxed) { NOW.fetch_sub(l.size(), Relaxed); return std::ptr::null_mut() }
        PEAK.fetch_max(n, Relaxed);
        unsafe { System.alloc(l) }
    }
    unsafe fn alloc_zeroed(&self, l: Layout) -> *mut u8 {
        let n = NOW.fetch_add(l.size(), Relaxed) + l.size();
        if n > HARD.load(Relaxed) { NOW.fetch_sub(l.size(), Relaxed); return std::ptr::null_mut() }
        PEAK.fetch_max(n, Relaxed);
        unsafe { System.alloc_zeroed(l) }
    }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) { NOW.fetch_sub(l.size(), Relaxed); unsafe { System.dealloc(p, l) } }
    unsafe fn realloc(&self, p: *mut u8, l: Layout, new: usize) -> *mut u8 {
        if new > l.size() {
            let n = NOW.fetch_add(new - l.size(), Relaxed) + new - l.size();
            if n > HARD.load(Relaxed) { NOW.fetch_sub(new - l.size(), Relaxed); return std::ptr::null_mut() }
            PEAK.fetch_max(n, Relaxed);
        } else { NOW.fetch_sub(l.size() - new, Relaxed); }
        unsafe { System.realloc(p, l, new) }
    }
}

#[global_allocator]
static ALLOC: Counting = Counting;

/// Where the last panic was.
static WHERE: std::sync::Mutex<String> = std::sync::Mutex::new(String::new());

/// The longest a case may take.
const CASE_LIMIT: Duration = Duration::from_secs(10);

fn fnv(b: &[u8]) -> u64 { b.iter().fold(0xcbf2_9ce4_8422_2325u64, |h, &x| (h ^ x as u64).wrapping_mul(0x0100_0000_01b3)) }

/// SplitMix64.
struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 { self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15); let mut z = self.0; z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9); z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb); z ^ (z >> 31) }
    fn below(&mut self, n: usize) -> usize { (self.next() % n.max(1) as u64) as usize }
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Kind { Checkpoint, People, Sandbox }

struct Save { name: &'static str, kind: Kind, bytes: Vec<u8>, local_only: bool, counts: Vec<usize>, versions: Vec<usize> }

/// Where its formats' versions are: each magic's last byte (the
/// checkpoint's, the generator save's and edit log's, the bodies', rot's
/// and plants' in the extension slot), the sandbox frame's version byte and
/// the sandbox state's (its first byte after its tag and length).
fn versions_in(b: &[u8]) -> Vec<usize> {
    let mut out = Vec::new();
    for m in [&b"FVR"[..], b"FVS", b"FVG", b"FVE", b"FVB", b"FVM", b"FVP"] { for (i, w) in b.windows(3).enumerate() { if w == m && i + 3 < b.len() { out.push(i + 3) } } }
    if b.starts_with(b"FVSB") { out.push(4) }
    let sbx = u32::from_le_bytes(*b"SBX1") as u64;
    for (i, w) in b.windows(8).enumerate() { if u64::from_le_bytes(w.try_into().unwrap()) == sbx && i + 16 < b.len() { out.push(i + 16) } }
    out
}

fn message(p: &(dyn std::any::Any + Send)) -> String { p.downcast_ref::<String>().cloned().or_else(|| p.downcast_ref::<&str>().map(|s| s.to_string())).unwrap_or_else(|| "?".into()) }

/// Where a checkpoint (from `at`) holds counts and lengths: its header's
/// words, the word after each section's tag, and the extension slot's
/// entries' tags and lengths (and their first words).
fn counts_in(b: &[u8], at: usize) -> Vec<usize> {
    let c = &b[at..];
    let head = if c.len() > 12 && matches!(&c[..4], b"FVRD" | b"FVSA" | b"FVRI" | b"FVSI" | b"FVRC" | b"FVS9") { 12 } else { 4 };
    let mut out: Vec<usize> = (0..6).map(|k| at + head + 8 * k).collect();
    for tag in [&b"NID1"[..], b"RST1", b"RSP1", b"BOD2", b"UNH1", b"NEW1", b"AIR1", b"EXT1", b"CFK1", b"CLF1", b"CNB1", b"CBF1", b"LVL1", b"FVG2", b"FVG3", b"FVGR", b"FVE2", b"FVGH"] {
        for (i, w) in c.windows(4).enumerate() { if w == tag { out.push(at + i + 4) } }
    }
    if let Some(e) = c.windows(4).rposition(|w| w == b"EXT1") {
        let mut p = e + 4;
        let n = c.get(p..p + 8).map_or(0, |w| u64::from_le_bytes(w.try_into().unwrap()));
        p += 8;
        for _ in 0..n.min(16) {
            let Some(len) = c.get(p + 8..p + 16).map(|w| u64::from_le_bytes(w.try_into().unwrap()) as usize) else { break };
            out.extend([at + p, at + p + 8, at + p + 16, at + p + 20, at + p + 24]);
            p += 16 + len;
        }
    }
    out.retain(|&p| p + 8 <= b.len());
    out
}

fn corpus() -> Vec<Save> {
    let core = |f: &str| std::fs::read(format!("{}/../fv-core/tests/old-saves/{f}", env!("CARGO_MANIFEST_DIR"))).unwrap();
    let mine = |f: &str| std::fs::read(format!("{}/tests/old-saves/{f}", env!("CARGO_MANIFEST_DIR"))).unwrap();
    let mut out = Vec::new();
    let mut add = |name, kind, bytes: Vec<u8>, local_only| { let counts = counts_in(&bytes, if kind == Kind::Sandbox { checkpoint_at(&bytes) } else { 0 }); let versions = versions_in(&bytes); out.push(Save { name, kind, bytes, local_only, counts, versions }) };
    add("an old whole box (FVRB)", Kind::Checkpoint, core("box.fvrb"), true);
    add("an old generated world (FVS8)", Kind::Checkpoint, core("generated.fvs8"), true);
    add("an old sandbox save with people, plants and rot", Kind::Sandbox, mine("ground-people-plants-rot.fvsb"), true);
    add("a sandbox save from before plants' 'C' (plants and rot)", Kind::Sandbox, mine("ground-plants-rot-45abc34.fvsb"), true);
    for (name, f) in [("a world with people of 24 December ('F')", "people-F"), ("a world with people of 25 December ('S')", "people-S")] {
        let gz = std::fs::File::open(format!("{}/../fv-body/tests/saves/{f}.save.gz", env!("CARGO_MANIFEST_DIR"))).unwrap();
        let mut b = Vec::new();
        std::io::Read::read_to_end(&mut flate2::read::GzDecoder::new(gz), &mut b).unwrap();
        add(name, Kind::People, b, true);
    }
    // A valley of 27 Dec from before e9c6e32, opened as one and saved
    // again: its generator tag FVGR, which a peer may send too.
    let mut old = Sandbox::load_bytes_local_before_27_dec(&mine("valley-touched-grass-61157fe.fvsb")).unwrap_or_else(|e| panic!("{e}"));
    add("a valley from before 27 Dec, saved again (FVGR)", Kind::Sandbox, old.save_bytes().unwrap_or_else(|e| panic!("{e}")), false);
    // This build's: the same worlds, as it writes them.
    let up = |b: Vec<u8>| checkpoint::upgrade_old(&b).unwrap().into_owned();
    add("a whole box (FVRC)", Kind::Checkpoint, checkpoint::export(&checkpoint::try_import_local(&up(core("box.fvrb"))).unwrap()), false);
    add("a generated world (FVS9)", Kind::Checkpoint, checkpoint::export(&checkpoint::try_import_local(&up(core("generated.fvs8"))).unwrap()), false);
    let mut s = Sandbox::new("ground", 8, 8, 16, 4).unwrap_or_else(|_| panic!("a box"));
    s.step(2);
    assert!(s.plant(4, 4, 5, "oak") > 0);
    assert!(s.grow_days(10));
    s.place_body(2, 2, 15, "person");
    for _ in 0..10 { s.step(1); }
    assert!(s.advance_rot(86_400.0));
    s.step(2);
    add("a sandbox save with people, plants and rot", Kind::Sandbox, loop { match s.save_bytes() { Ok(b) => break b, Err(_) => { s.step(1); } } }, false);
    // The same with the page's build id in its frame (version 2).
    s.set_build_text(&"5a".repeat(32)).unwrap_or_else(|e| panic!("{e}"));
    add("a sandbox save with people, plants and rot, and a build id", Kind::Sandbox, loop { match s.save_bytes() { Ok(b) => break b, Err(_) => { s.step(1); } } }, false);
    let mut v = Sandbox::generated(16, 7).unwrap_or_else(|_| panic!("a valley"));
    v.step(2);
    add("a sandbox valley, 16 m", Kind::Sandbox, loop { match v.save_bytes() { Ok(b) => break b, Err(_) => { v.step(1); } } }, false);
    out
}

/// Case `case`'s damage to `s`.
fn damage(s: &Save, case: u64) -> Vec<u8> {
    let mut r = Rng(case ^ 0xDA3A_6E00_0000_0000);
    let mut b = s.bytes.clone();
    let n = b.len();
    const EXTREMES: [u64; 9] = [0, 1, u32::MAX as u64, 1 << 32, 1 << 40, 1 << 62, i64::MAX as u64, u64::MAX, 1 << 20];
    let mut extreme = |b: &mut Vec<u8>, r: &mut Rng, at: usize| {
        let old = u64::from_le_bytes(b[at..at + 8].try_into().unwrap());
        let v = match r.below(12) { 9 => old.wrapping_add(1), 10 => old.wrapping_sub(1), 11 => old.wrapping_mul(2), k => EXTREMES[k] };
        if r.below(3) == 0 { b[at..at + 4].copy_from_slice(&(v as u32).to_le_bytes()) } else { b[at..at + 8].copy_from_slice(&v.to_le_bytes()) }
    };
    match r.below(7) {
        0 | 1 => for _ in 0..1 + r.below(4) { let at = r.below(n); b[at] = r.next() as u8 },
        6 => { let at = s.versions[r.below(s.versions.len())]; b[at] = [b'A', b'B', b'C', b'Z', b'a', 0, 255, b[at].wrapping_add(1), b[at].wrapping_sub(1)][r.below(9)] }
        2 => b.truncate(r.below(n)),
        3 | 4 => { let at = s.counts[r.below(s.counts.len())]; extreme(&mut b, &mut r, at) }
        _ => { let at = r.below(n - 8); extreme(&mut b, &mut r, at); if r.below(2) == 0 { let at = r.below(n); b[at] ^= 1 << r.below(8) } }
    }
    // Its length again (and the frame's digest), most of the time.
    if r.below(4) != 0 {
        match s.kind {
            Kind::Checkpoint | Kind::People => if b.len() >= 12 && matches!(&b[..4], b"FVRD" | b"FVSA" | b"FVRI" | b"FVSI" | b"FVRC" | b"FVS9") { let l = b.len() as u64; b[4..12].copy_from_slice(&l.to_le_bytes()) },
            Kind::Sandbox => if b.len() >= 21 {
                let c = b.len() as u64 - 21;
                b[5..13].copy_from_slice(&c.to_le_bytes());
                let at = checkpoint_at(&b);
                let k = b.len().saturating_sub(at) as u64;
                if k >= 12 && matches!(&b[at..at + 4], b"FVRD" | b"FVSA" | b"FVRI" | b"FVSI" | b"FVRC" | b"FVS9") { b[at + 4..at + 12].copy_from_slice(&k.to_le_bytes()) }
                let h = fnv(&b[21..]);
                b[13..21].copy_from_slice(&h.to_le_bytes());
            },
        }
    }
    b
}

/// Where a sandbox save's checkpoint starts: after the frame's header, and
/// the build id in a version 2 frame.
fn checkpoint_at(b: &[u8]) -> usize { if b.get(4) == Some(&2) { 21 + 32 } else { 21 } }

/// What a read did: refused, or loaded and stepped 10 ticks.
enum Outcome { Refused, Stepped }

fn read(s: &Save, b: &[u8], local: bool) -> Outcome {
    match (s.kind, local) {
        (Kind::Checkpoint, false) => match checkpoint::try_import(b) { Err(e) => { assert!(!e.is_empty()); Outcome::Refused } Ok(mut sim) => { for _ in 0..10 { sim.step() } Outcome::Stepped } },
        (Kind::Checkpoint, true) => match checkpoint::try_import_local(b) { Err(e) => { assert!(!e.is_empty()); Outcome::Refused } Ok(mut sim) => { for _ in 0..10 { sim.step() } Outcome::Stepped } },
        // (A world and its people, as fv-body's own readers have them: the sandbox's frame is newer.)
        (Kind::People, _) => match checkpoint::try_import_local(b).and_then(|mut sim| fv_body::save::take(&mut sim).map(|p| (sim, p))) {
            Err(e) => { assert!(!e.is_empty()); Outcome::Refused }
            Ok((mut sim, people)) => { let mut p = people.unwrap_or_default(); for _ in 0..10 { p.write_loads(&mut sim.world); sim.step(); p.step(&mut sim); } Outcome::Stepped }
        },
        (Kind::Sandbox, _) => match if local { Sandbox::load_bytes_local(b) } else { Sandbox::load_bytes(b) } {
            Err(e) => { assert!(!e.is_empty()); Outcome::Refused }
            Ok(mut sb) => { let _ = sb.view(); sb.step(10); let _ = sb.state_digest(); Outcome::Stepped }
        },
    }
}

/// Runs and measures one read: (outcome or panic, time, bytes allocated
/// past what was before it, at most).
fn measure(f: impl FnOnce() -> Outcome) -> (Result<Outcome, String>, Duration, usize) {
    let base = NOW.load(Relaxed);
    PEAK.store(base, Relaxed);
    let t = Instant::now();
    let r = catch_unwind(AssertUnwindSafe(f)).map_err(|p| message(&*p));
    (r, t.elapsed(), PEAK.load(Relaxed).saturating_sub(base))
}

fn run(secs: u64) {
    let from: u64 = std::env::var("FV_DAMAGE_FROM").ok().and_then(|v| v.parse().ok()).unwrap_or(0);
    let case_file = std::env::var("FV_DAMAGE_CASE_FILE").ok();
    let saves = corpus();
    std::panic::set_hook(Box::new(|i| { *WHERE.lock().unwrap() = i.location().map_or(String::new(), |l| l.to_string()) }));
    // The memory limit: four times the most a real save a peer can send
    // takes to read and step (the corpus as it is, and the page's widest
    // valley, 256 m, which fills its lake tiles).
    let mut real = 0usize;
    for s in &saves { for local in [false, true] { if s.local_only && !local { continue } let (r, t, m) = measure(|| read(s, &s.bytes, local)); assert!(matches!(r, Ok(Outcome::Stepped)), "{} ({}): {:?}", s.name, if local { "local" } else { "peer" }, r.err()); eprintln!("real: {} ({}): {:?}, {} MB", s.name, if local { "local" } else { "peer" }, t, m >> 20); real = real.max(m) } }
    let mut wide = Sandbox::generated(256, 11).unwrap_or_else(|_| panic!("the widest valley"));
    wide.step(1);
    let widest = loop { match wide.save_bytes() { Ok(b) => break b, Err(_) => { wide.step(1); } } };
    drop(wide);
    let (r, t, m) = measure(|| match Sandbox::load_bytes(&widest) { Ok(mut s) => { s.step(10); Outcome::Stepped } Err(e) => panic!("the widest valley refused: {e}") });
    assert!(r.is_ok(), "{:?}", r.err());
    eprintln!("real: the page's widest valley, 256 m (peer): {t:?}, {} MB (its lake tiles were filled making it)", m >> 20);
    real = real.max(m).max(64 << 20);
    let limit = 4 * real;
    HARD.store(NOW.load(Relaxed) + 4 * limit, Relaxed);
    eprintln!("memory limit {} MB a case", limit >> 20);
    let t0 = Instant::now();
    let (mut cases, mut refused, mut stepped, mut slowest, mut most) = (0u64, 0u64, 0u64, (Duration::ZERO, String::new()), (0usize, String::new()));
    let mut fails = Vec::new();
    let mut case = from;
    while t0.elapsed() < Duration::from_secs(secs) {
        for s in &saves {
            let b = damage(s, case);
            for local in [false, true] {
                if s.local_only && !local { continue }
                let what = format!("case {case}: {} ({})", s.name, if local { "local" } else { "peer" });
                if let Some(f) = &case_file { let _ = std::fs::write(f, &what); }
                let (r, t, m) = measure(|| read(s, &b, local));
                cases += 1;
                match r { Ok(Outcome::Refused) => refused += 1, Ok(Outcome::Stepped) => stepped += 1, Err(p) => fails.push(format!("{what}: panicked at {}: {p}", WHERE.lock().unwrap())) }
                if t > CASE_LIMIT { fails.push(format!("{what}: took {t:?}")) }
                if m > limit { fails.push(format!("{what}: allocated {} MB", m >> 20)) }
                if t > slowest.0 { slowest = (t, what.clone()) }
                if m > most.0 { most = (m, what.clone()) }
            }
        }
        case += 1;
    }
    let _ = std::panic::take_hook();
    eprintln!("{cases} cases (case numbers {from}..{case}) in {:?}: {refused} refused, {stepped} loaded and stepped 10 ticks; slowest {:?} ({}); most memory {} MB ({})", t0.elapsed(), slowest.0, slowest.1, most.0 >> 20, most.1);
    assert!(fails.is_empty(), "{} failed, the first: {:#?}", fails.len(), &fails[..fails.len().min(20)]);
}

#[test]
fn damage_sampled() { run(std::env::var("FV_DAMAGE_SECS").ok().and_then(|v| v.parse().ok()).unwrap_or(150)) }

#[test]
#[ignore = "nightly: an hour of damaged saves (slow-tests.yml)"]
fn damage_for_an_hour() { run(std::env::var("FV_DAMAGE_SECS").ok().and_then(|v| v.parse().ok()).unwrap_or(3_600)) }

//! Checkpoints of a village run (`village::runs`): everything that changes during a run (the
//! world, every mind, habits, chains, seeds, the stage E state), as integers, so a run saved and
//! resumed in a fresh process ends exactly where an unbroken one does.
//!
//! **The file** (all fixed-width numbers little-endian):
//!
//! | bytes | what |
//! |---|---|
//! | 8 | `FVMINDCK` |
//! | 4 | format version (`VERSION`) |
//! | 8 | body length |
//! | body | varints: the run spec (mode, seed, people, days), the tick, the valley's state, then the caller's extra numbers |
//! | 8 | the valley's state hash (`Valley::state_hash`) at the save |
//! | 8 | a check over everything before it |
//!
//! **Loading** refuses a file that is short, long, of a version it doesn't read, fails its check, does not
//! read back cleanly, or whose valley, once rebuilt from its spec and filled, doesn't give the
//! state hash stored in it. The last test also catches state a future change forgets to save.

use super::ck::{Ck, Cx};
use crate::people::sim::Valley;
use crate::rng::mix;
use crate::village::runs::{build, Setup};

pub const MAGIC: &[u8; 8] = b"FVMINDCK";
/// 1: the first format (6 Dec).
/// 1: the first format. 2 (28 Dec, uax2): the body is version 1's, byte for byte; the stored hash
/// now covers each mind's last think's report and `fade_now` (`Mind::hash`). A version 1 file is
/// checked against the hash version 1 builds made (`mind::hashed_as_before_report`).
pub const VERSION: u32 = 2;
/// The oldest version this build reads.
pub const VERSION_OLDEST: u32 = 1;

/// What a run is: the arm (a `Setup::apply_mode` string, e.g. `s5+once+sight+rh0+cons+free+grow`),
/// the valley's seed, its people, and the days it runs for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RunSpec { pub mode: String, pub seed: u64, pub people: usize, pub days: u32 }
impl RunSpec {
    pub fn new(mode: &str, seed: u64, people: usize, days: u32) -> RunSpec { RunSpec { mode: mode.to_string(), seed, people, days } }
    pub fn setup(&self) -> Setup { let mut s = Setup::new(self.seed, self.people, self.days); s.apply_mode(&self.mode); s }
    pub fn build(&self) -> Valley { build(&self.setup()) }
    fn ck(&mut self, c: &mut Cx) { self.mode.ck(c); self.seed.ck(c); self.people.ck(c); self.days.ck(c); }
}

/// A loaded checkpoint: the spec, the valley as it was, and the caller's extra numbers.
pub struct Loaded { pub spec: RunSpec, pub valley: Valley, pub extra: Vec<i64>, pub hash: u64 }

/// Why a file was refused.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Refused(pub String);
impl std::fmt::Display for Refused { fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { write!(f, "checkpoint refused: {}", self.0) } }

fn check(b: &[u8]) -> u64 {
    let mut h = mix(0xc4ec_4b01_17f1_1e00 ^ b.len() as u64);
    for ch in b.chunks(8) { let mut w = [0u8; 8]; w[..ch.len()].copy_from_slice(ch); h = mix(h ^ u64::from_le_bytes(w)); }
    h
}

/// Save a valley mid-run (between ticks), with up to any number of the caller's own numbers.
pub fn save(spec: &RunSpec, v: &mut Valley, extra: &[i64]) -> Vec<u8> { save_version(spec, v, extra, VERSION) }

/// `save`, in a version this build still reads (`VERSION_OLDEST`..=`VERSION`): a version 1 file is
/// the one earlier builds wrote, byte for byte. For tests and for handing a file to an older build.
pub fn save_version(spec: &RunSpec, v: &mut Valley, extra: &[i64], ver: u32) -> Vec<u8> {
    assert!((VERSION_OLDEST..=VERSION).contains(&ver), "format version {ver} isn't written by this build");
    let mut c = Cx::writer();
    let mut sp = spec.clone(); sp.ck(&mut c);
    let mut tick = v.w.tick; tick.ck(&mut c);
    v.ck(&mut c);
    let mut ex = extra.to_vec(); ex.ck(&mut c);
    let body = c.buf;
    let mut out = Vec::with_capacity(body.len() + 36);
    out.extend_from_slice(MAGIC);
    out.extend_from_slice(&ver.to_le_bytes());
    out.extend_from_slice(&(body.len() as u64).to_le_bytes());
    out.extend_from_slice(&body);
    let hash = if ver < 2 { crate::mind::hashed_as_before_report(|| v.state_hash()) } else { v.state_hash() };
    out.extend_from_slice(&hash.to_le_bytes());
    let ch = check(&out);
    out.extend_from_slice(&ch.to_le_bytes());
    out
}

/// Load a checkpoint: rebuild the valley from its spec, read its state into place, and check it.
pub fn load(b: &[u8]) -> Result<Loaded, Refused> {
    let no = |s: &str| Err(Refused(s.to_string()));
    if b.len() < 36 { return no("shorter than a header"); }
    if &b[..8] != MAGIC { return no("not a mind-lab checkpoint"); }
    let ver = u32::from_le_bytes(b[8..12].try_into().unwrap());
    if !(VERSION_OLDEST..=VERSION).contains(&ver) { return Err(Refused(format!("format version {ver}, this build reads {VERSION_OLDEST} to {VERSION}"))); }
    let n = u64::from_le_bytes(b[12..20].try_into().unwrap());
    if n != (b.len() - 36) as u64 { return Err(Refused(format!("body of {} bytes where the header says {n} (truncated or padded)", b.len() as i64 - 36))); }
    let end = b.len() - 8;
    if check(&b[..end]) != u64::from_le_bytes(b[end..].try_into().unwrap()) { return no("its check doesn't match (corrupted)"); }
    let hash = u64::from_le_bytes(b[end - 8..end].try_into().unwrap());
    let mut c = Cx::reader(b[20..end - 8].to_vec());
    let mut spec = RunSpec::new("", 0, 0, 0);
    spec.ck(&mut c);
    let mut tick = 0u32; tick.ck(&mut c);
    if c.bad() { return Err(Refused(format!("its spec doesn't read: {}", c.error().unwrap_or("")))); }
    if !(1..=200).contains(&spec.people) { return no("a village of 1 to 200 people"); }
    let mut v = spec.build();
    v.ck(&mut c);
    let mut extra: Vec<i64> = vec![]; extra.ck(&mut c);
    if let Some(e) = c.error() { return Err(Refused(format!("its state doesn't read: {e}"))); }
    if !c.at_end() { return no("bytes left over after the state"); }
    if v.w.tick != tick { return no("its tick disagrees with its world"); }
    let got = if ver < 2 { crate::mind::hashed_as_before_report(|| v.state_hash()) } else { v.state_hash() };
    if got != hash { return Err(Refused(format!("the loaded valley's hash {got:#018x} isn't the saved {hash:#018x}"))); }
    Ok(Loaded { spec, valley: v, extra, hash })
}

/// Step a valley `ticks` ticks as `village::runs::run` does (people in index order, on a pool
/// when `threads` > 1, the tier set each tick, the world's logs kept short).
pub fn advance(v: &mut Valley, s: &Setup, ticks: u32, threads: usize) {
    let order: Vec<usize> = (0..v.folk.len()).collect();
    let pool = (threads > 1).then(|| crate::people::sim::Pool::new(threads));
    for _ in 0..ticks {
        crate::village::runs::set_tiers(v, s);
        match &pool { Some(p) => v.step_pooled(p, &order), None => v.step(1, &order) }
        v.w.log.clear(); v.w.said.clear();
    }
}

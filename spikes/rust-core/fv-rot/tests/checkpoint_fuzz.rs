//! A corrupt checkpoint holding fv-rot's substances never panics the
//! importer (`checkpoint::try_import_with`, given `subs::local()`), as
//! fv-core's `checkpoint_fuzz.rs` checks of the engine's own: a body of
//! flesh with fat on it, and its rot saved in the extension slot. Every
//! length cut short, its declared length made the cut's so the readers
//! meet the cut (an error; but a cut exactly where an optional section,
//! `EXT1` or `AIR1`, begins is a whole checkpoint without it, which reads
//! and must step), a few cuts with the whole length left (the header
//! refuses them), and every byte flipped, XOR 0x01, 0x80 and 0xFF (an error or
//! a simulation, never a panic; a sample of those that read stepped two
//! ticks). Without fv-rot's substances it is refused, saying so. (Here,
//! not in fv-core's tests: fv-rot depends on fv-core.)

use fv_core::cell::Cell;
use fv_core::checkpoint;
use fv_core::rad::Sky;
use fv_core::sim::Sim;
use fv_core::substance::SOIL;
use fv_core::units::celsius;
use fv_core::world::World;
use fv_rot::{save, subs, Rot};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::atomic::{AtomicUsize, Ordering};

/// An 8 × 8 × 8 box: soil, a body of flesh with fat on it, a few ticks
/// on, its rot saved into the checkpoint.
fn body() -> Sim {
    let t = celsius(17);
    let mut w = World::new(8, 8, 8, 7, t);
    let (flesh, _food) = subs::add_to_world(&mut w);
    let fat = subs::fat_id(&w.subs).unwrap();
    let table = w.subs.clone();
    for y in 0..w.ny { for x in 0..w.nx { w.set(x, y, 0, Cell::solid_of(SOIL, 1000, 250, t, &table)) } }
    for x in 2..5 { for y in 2..4 { for z in 1..3 { w.set(x, y, z, Cell::solid_of(flesh, 1000, 2_300, t, &table)) } } }
    w.set(5, 2, 1, Cell::solid_of(fat, 1000, subs::FAT_WATER as _, t, &table));
    let mut sim = Sim::new(w, Sky::NIGHT);
    let mut rot = Rot::new();
    rot.adopt_all(&sim);
    // (With someone's urine soaking in, half broken down.)
    rot.add_urea(&mut sim, [7, 7, 0], 1_000_000);
    rot.step(&mut sim, 3 * 3_600_000, fv_rot::book::Clock::Climate);
    assert!(rot.whole_urea([7, 7, 0]) > 0 && rot.patches[&[7, 7, 0]].alkali > 0);
    for _ in 0..3 { sim.step(); rot.after_tick(&mut sim) }
    save::put(&mut sim, &rot);
    sim
}

/// The sections a checkpoint may end before (each optional, after the
/// next piece id).
const OPTIONAL: [&[u8; 4]; 9] = [b"RST1", b"RSP1", b"BOD2", b"UNH1", b"NEW1", b"AIR1", b"EXT1", b"CFK1", b"LVL1"];

fn message(p: &(dyn std::any::Any + Send)) -> String {
    p.downcast_ref::<String>().cloned().or_else(|| p.downcast_ref::<&str>().map(|s| s.to_string())).unwrap_or_else(|| "?".into())
}

#[test]
fn a_corrupt_checkpoint_with_rot_substances_never_panics_the_importer() {
    let sim = body();
    let more = subs::local();
    let bytes = checkpoint::export(&sim);
    let back = checkpoint::try_import_with(&bytes, &more).unwrap_or_else(|e| panic!("its own checkpoint refused: {e}"));
    assert_eq!(back.hash(), sim.hash(), "the same hash through a checkpoint");
    assert!(back.first_impossible().is_none());
    // Without fv-rot's substances: refused, saying what to do.
    let why = checkpoint::try_import(&bytes).err().expect("refused without them");
    assert!(why.contains("holds substance") && why.contains("import_with"), "{why}");

    std::panic::set_hook(Box::new(|_| {}));
    let (panics, odd, oks, stepped, ends) = (AtomicUsize::new(0), AtomicUsize::new(0), AtomicUsize::new(0), AtomicUsize::new(0), AtomicUsize::new(0));
    let first = std::sync::Mutex::new(Vec::new());
    let note = |s: String| { let mut v = first.lock().unwrap(); if v.len() < 12 { v.push(s) } };
    let n = bytes.len();
    let threads = std::thread::available_parallelism().map_or(1, |n| n.get()).clamp(1, 16);
    let next = AtomicUsize::new(0);
    std::thread::scope(|s| for _ in 0..threads {
        s.spawn(|| loop {
            let i = next.fetch_add(1, Ordering::Relaxed);
            if i >= n { break }
            // Cut short at i, its declared length made i (so each reader
            // meets the cut); and, at a few, left whole (the header's refusal).
            let plain = i == n - 1 || i % (n / 16).max(1) == 0;
            for relength in [true, false].into_iter().filter(|&r| r || plain) {
                let mut b = bytes[..i].to_vec();
                if relength && i >= 12 { b[4..12].copy_from_slice(&(i as u64).to_le_bytes()) }
                match catch_unwind(AssertUnwindSafe(|| checkpoint::try_import_with(&b, &more))) {
                    Err(p) => { panics.fetch_add(1, Ordering::Relaxed); note(format!("cut at {i} ({relength}): panicked: {}", message(&*p))) }
                    Ok(Ok(mut s)) if relength && OPTIONAL.iter().any(|t| bytes[i..].starts_with(&t[..])) => {
                        ends.fetch_add(1, Ordering::Relaxed);
                        if let Err(p) = catch_unwind(AssertUnwindSafe(|| { s.step(); s.step() })) { panics.fetch_add(1, Ordering::Relaxed); note(format!("cut at {i}, whole up to an optional section: a step panicked: {}", message(&*p))) }
                    }
                    Ok(Ok(_)) => { odd.fetch_add(1, Ordering::Relaxed); note(format!("cut at {i} ({relength}): read as a checkpoint")) }
                    Ok(Err(_)) => {}
                }
            }
            // Byte i flipped.
            for m in [0x01u8, 0x80, 0xFF] {
                let mut b = bytes.clone();
                b[i] ^= m;
                match catch_unwind(AssertUnwindSafe(|| checkpoint::try_import_with(&b, &more))) {
                    Err(p) => { panics.fetch_add(1, Ordering::Relaxed); note(format!("{i} ^{m:#04x}: import panicked: {}", message(&*p))) }
                    Ok(Err(_)) => {}
                    Ok(Ok(mut s)) => {
                        oks.fetch_add(1, Ordering::Relaxed);
                        // (More water than room it may hold: `world::unsound`.)
                        if s.world.first_where(fv_core::world::unsound).is_some() { odd.fetch_add(1, Ordering::Relaxed); note(format!("{i} ^{m:#04x}: read with an impossible cell")) }
                        if i % 16 == 0 {
                            stepped.fetch_add(1, Ordering::Relaxed);
                            if let Err(p) = catch_unwind(AssertUnwindSafe(|| { s.step(); s.step() })) { panics.fetch_add(1, Ordering::Relaxed); note(format!("{i} ^{m:#04x}: read, then a step panicked: {}", message(&*p))) }
                        }
                    }
                }
            }
        });
    });
    let _ = std::panic::take_hook();
    let (panics, odd) = (panics.into_inner(), odd.into_inner());
    eprintln!("rot body: {n} bytes; {n} cuts ({} whole up to an optional section, read and stepped) and {n} positions × 3 flips ({} read, {} stepped 2 ticks); {panics} panicked, {odd} otherwise wrong", ends.into_inner(), oks.into_inner(), stepped.into_inner());
    assert_eq!((panics, odd), (0, 0), "the first: {:#?}", first.into_inner().unwrap());
}

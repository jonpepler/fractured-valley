//! Sound in the sandbox: turning it on changes no hash and no digest,
//! packets flow while something sounds, and the same session gives the same
//! packets byte for byte.
#![cfg(feature = "sound")]

use fv_core::substance::*;
use fv_wasm::sandbox::Sandbox;

/// The kinds of the voices in one packet. A record is 52 bytes, and after it
/// what its flags say: a knock's ringing (4), or two more numbers (8 to 32).
fn kinds(p: &[u8]) -> Vec<u8> {
    let (mut at, mut out) = (8, Vec::new());
    while at < p.len() {
        let flags = p[at + 2];
        out.push(p[at]);
        at += 52;
        if flags & 0b11_1000 != 0 { at += 8 }
        if flags & 4 != 0 { let n = |at: usize| u32::from_le_bytes(p[at..at + 4].try_into().unwrap()) as usize; let (modes, blows) = (n(at), n(at + 4)); at += 8 + 8 * modes + blows * (24 + 4 * modes) }
    }
    assert!(p.is_empty() || (at == p.len() && out.len() == u16::from_le_bytes([p[2], p[3]]) as usize), "a packet isn't what its records say");
    out
}

/// A session with a dropped block and a fire; `sound`: on from the start.
fn session(ticks: u64, sound: bool) -> (Vec<String>, Vec<Vec<u8>>, Sandbox) {
    let mut s = Sandbox::new("ground", 24, 24, 24, 3).unwrap();
    if sound {
        s.sound_on(true);
        s.sound_listener(12, 12, 8);
    }
    let (mut hashes, mut packets) = (Vec::new(), Vec::new());
    for t in 0..ticks {
        match t {
            3 => { s.put_box(12, 12, 5, 15, 15, 5, "solid", KINDLING, false, 0, 15.0).unwrap(); }
            9 => { s.put_box(18, 6, 16, 19, 7, 17, "solid", WOOD, true, 0, 15.0).unwrap(); }
            _ => {}
        }
        if (10..60).contains(&t) { assert!(s.heat(13, 13, 5, 500)) }
        s.step(1);
        hashes.push(format!("{} {}", s.hash(), s.state_digest()));
        packets.push(s.sound_take());
    }
    assert_eq!(s.sim().energy_gap(), 0);
    assert_eq!(s.sim().mass_gap(), 0);
    assert!(s.sim().first_impossible().is_none());
    (hashes, packets, s)
}

#[test]
fn sound_changes_no_hash_and_no_digest() {
    let (silent, none, _) = session(120, false);
    let (heard, packets, _) = session(120, true);
    assert_eq!(silent, heard, "sound changed the world or the digest");
    assert!(none.iter().all(|p| p.is_empty()), "packets with sound off");
    // Something sounded: a packet with at least one voice (count > 0).
    let voices = packets.iter().filter(|p| p.len() > 8).count();
    assert!(voices > 20, "only {voices} ticks had voices in a session with a fire and a fall");
}

#[test]
fn the_same_session_sounds_the_same_byte_for_byte() {
    let (_, a, _) = session(80, true);
    let (_, b, _) = session(80, true);
    assert_eq!(a, b);
}

#[test]
fn sound_off_mid_run_keeps_the_world_and_stops_the_packets() {
    let (_, _, mut s) = session(60, true);
    let h = s.hash();
    s.sound_on(false);
    assert_eq!(s.hash(), h, "turning sound off changed the world");
    s.step(5);
    assert!(s.sound_take().is_empty());
    // And on again: packets flow once more.
    s.sound_on(true);
    s.step(5);
    assert!(!s.sound_take().is_empty());
}

/// The generated valley in a wind, with a fire and a person walking: the
/// same hash and digest all along with sound on or off, on one thread or
/// all of them, and the same packets whatever the threads. (Threads: only
/// with `fv-core/parallel`; the browser's threaded build has it.)
#[cfg(feature = "bodies")]
#[test]
fn the_valley_is_the_same_heard_or_not_on_any_threads() {
    let run = |sound: bool, threads: usize| {
        fv_core::world::THREADS.store(threads, std::sync::atomic::Ordering::Relaxed);
        let mut s = Sandbox::generated(16, 7).unwrap();
        let size = s.size();
        let (x, y) = (size[0] as i32 / 2, size[1] as i32 / 2);
        let z = s.ground(x, y);
        s.set_wind(4_000, 1_000);
        if sound { s.sound_on(true); s.sound_listener(x, y, z + 16) }
        s.place_body(x - 20, y, size[2] as i32 - 1, "person");
        let (mut world, mut packets) = (Vec::new(), Vec::new());
        for t in 0..100 {
            if t == 5 { s.put_box(x, y, z + 1, x + 1, y + 1, z + 1, "solid", KINDLING, false, 0, 15.0).unwrap(); }
            if (10..60).contains(&t) { s.heat(x, y, z + 1, 500); }
            if t == 20 { s.walk_to(x - 20, y + 15, false); }
            s.step(1);
            if t % 10 == 9 { world.push(format!("{} {}", s.hash(), s.state_digest())) }
            packets.push(s.sound_take());
        }
        assert_eq!((s.sim().energy_gap(), s.sim().mass_gap()), (0, 0));
        assert!(s.sim().first_impossible().is_none());
        (world, packets)
    };
    let (deaf, none) = run(false, 1);
    let (one, heard) = run(true, 1);
    let (all, heard_all) = run(true, 0);
    assert_eq!(deaf, one, "sound changed the valley");
    assert_eq!(deaf, all, "sound changed the valley on all threads");
    assert!(heard == heard_all, "the threads changed the sound");
    assert!(none.iter().all(|p| p.is_empty()));
    // Fire (kind 0), wind in the open (2) and in the plants (3) were heard.
    for kind in [0u8, 2, 3] { assert!(heard.iter().any(|p| kinds(p).contains(&kind)), "no sound of kind {kind}") }
}

/// A generated valley works out its air only where something stirs it, yet the
/// grass it holds (here round a small fire) rustles in the wind, and is
/// silent in a calm. (Grass in bricks it doesn't hold isn't heard at all yet.)
#[test]
fn a_valley_rustles_in_the_wind_and_not_in_a_calm() {
    let rustles = |mm_s: i32| {
        let mut s = Sandbox::generated(16, 7).unwrap();
        let size = s.size();
        let (x, y) = (size[0] as i32 / 2, size[1] as i32 / 2);
        s.set_wind(mm_s, 0);
        s.sound_on(true);
        s.sound_listener(x, y, s.ground(x, y) + 16);
        let z = s.ground(x, y) + 1;
        s.put_box(x, y, z, x + 1, y + 1, z, "solid", KINDLING, false, 0, 15.0).unwrap();
        let mut n = 0;
        for t in 0..160 { if (5..55).contains(&t) { s.heat(x, y, z, 500); } s.step(1); if kinds(&s.sound_take()).contains(&3) { n += 1 } }
        n
    };
    assert!(rustles(3_000) > 40, "a valley's wind is silent");
    assert_eq!(rustles(0), 0, "a calm valley rustles");
}

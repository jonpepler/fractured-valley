//! Sound in the sandbox: turning it on changes no hash and no digest,
//! packets flow while something sounds, and the same session gives the same
//! packets byte for byte.
#![cfg(feature = "sound")]

use fv_core::substance::*;
use fv_wasm::sandbox::Sandbox;

/// The kinds of the voices in one packet. A record is 52 bytes, and after it
/// five numbers if something stands round it (byte 3, 4), then
/// what its flags say: a knock's ringing (4) and its cracks (64), two more
/// numbers (8 to 32), or a voice (128).
fn kinds(p: &[u8]) -> Vec<u8> { round(p).into_iter().map(|r| r.0).collect() }
/// And whether something stands round each.
fn round(p: &[u8]) -> Vec<(u8, bool)> {
    let (mut at, mut out) = (8, Vec::new());
    while at < p.len() {
        let flags = p[at + 2];
        // (A frame is 11 numbers of a breath, or 4 and 40 bytes of a mumble.)
        let each = if p[at + 3] & 2 != 0 { 56 } else { 44 };
        out.push((p[at], p[at + 3] & 4 != 0));
        at += if p[at + 3] & 4 != 0 { 72 } else { 52 };
        if flags & 0b11_1000 != 0 { at += 8 }
        if flags & 128 != 0 { let n = u32::from_le_bytes(p[at + 16..at + 20].try_into().unwrap()); at += if each == 56 { 64 } else { 20 } + if n == 0 || n == u32::MAX { 0 } else { (n as usize * 5 + 1) * each } }
        if flags & 4 != 0 { let n = |at: usize| u32::from_le_bytes(p[at..at + 4].try_into().unwrap()) as usize; let (modes, blows) = (n(at), n(at + 4)); at += 8 + 8 * modes + blows * (24 + 4 * modes); if flags & 64 != 0 { at += 16 * blows } }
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
/// silent in a calm.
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

/// How loud one kind is in a packet, over all its voices, pW/m².
fn level(p: &[u8], kind: u8) -> f64 {
    let f = |at: usize| f32::from_le_bytes(p[at..at + 4].try_into().unwrap()) as f64;
    let n = |at: usize| u32::from_le_bytes(p[at..at + 4].try_into().unwrap()) as usize;
    let (mut at, mut total) = (8, 0.0);
    while at < p.len() {
        let (flags, head, each) = (p[at + 2], if p[at + 3] & 2 != 0 { 64 } else { 20 }, if p[at + 3] & 2 != 0 { 56 } else { 44 });
        if p[at] == kind { total += (0..8).map(|b| f(at + 20 + 4 * b)).sum::<f64>() }
        at += if p[at + 3] & 4 != 0 { 72 } else { 52 };
        if flags & 0b11_1000 != 0 { at += 8 }
        if flags & 128 != 0 { let more = n(at + 16); at += head + if more == 0 || more == u32::MAX as usize { 0 } else { (more * 5 + 1) * each } }
        if flags & 4 != 0 { let (modes, blows) = (n(at), n(at + 4)); at += 8 + 8 * modes + blows * (24 + 4 * modes) + if flags & 64 != 0 { 16 * blows } else { 0 } }
    }
    total
}

/// A valley nothing has touched, listened to for `ticks`: the rustle's level at
/// each, and the most bricks the world held. From `wake` on, bricks round the listener are woken (a chip of stone
/// put down here and there).
fn quiet_valley(mm_s: i32, ticks: u64, wake: u64) -> (Vec<f64>, usize) {
    let mut s = Sandbox::generated(24, 7).unwrap();
    let size = s.size();
    let (x, y) = (size[0] as i32 / 2, size[1] as i32 / 2);
    s.set_wind(mm_s, 0);
    s.sound_on(true);
    s.sound_listener(x, y, s.ground(x, y) + 16);
    let (mut out, mut held) = (Vec::new(), 0);
    for t in 0..ticks {
        if t == wake { for (dx, dy) in [(-20, 0), (20, 4), (0, -24), (4, 24), (9, 9)] { let z = s.ground(x + dx, y + dy) + 1; s.put_box(x + dx, y + dy, z, x + dx, y + dy, z, "solid", STONE, false, 0, 15.0).unwrap(); } }
        s.step(1);
        out.push(level(&s.sound_take(), 3));
        held = held.max(s.sim().world.bricks());
    }
    (out, held)
}

/// A still meadow rustles in a breeze though the world holds none of it, and is
/// silent in a calm.
#[test]
fn a_meadow_nothing_has_touched_rustles_in_a_breeze() {
    let (breeze, held) = quiet_valley(2_000, 120, u64::MAX);
    assert_eq!(held, 0, "something woke the valley");
    assert!(breeze[20..].iter().all(|v| *v > 10.0), "a still meadow is silent in a breeze");
    assert!(quiet_valley(0, 60, u64::MAX).0.iter().all(|v| *v == 0.0), "it rustles in a calm");
}

/// Waking a brick changes who reads it, not what is heard of it.
#[test]
fn waking_the_ground_does_not_make_its_rustle_jump() {
    let ((still, _), (woken, held)) = (quiet_valley(2_000, 260, u64::MAX), quiet_valley(2_000, 260, 160));
    assert!(held > 0, "nothing woke");
    assert_eq!(still[..160], woken[..160]);
    let off: Vec<f64> = still.iter().zip(&woken).skip(160).map(|(a, b)| 10.0 * (b / a).log10()).collect();
    let most = off.iter().fold(0.0f64, |m, v| m.max(v.abs()));
    assert!(most < 1.5, "{most:.1} dB off after waking {held} bricks");
}

/// Trees upwind keep the wind off, by about as much as a row of them does on a
/// farm. (The land shelters too, everywhere: so on average, against places with
/// no tree near.)
#[test]
fn trees_upwind_shelter_what_is_behind_them() {
    use fv_sound::country::Country;
    let s = Sandbox::generated(100, 7).unwrap();
    let w = &s.sim().world;
    let g = w.gen.as_ref().unwrap();
    let c = g.corner.map(|v| v as i64 * 8);
    let trees: Vec<[i64; 2]> = g.gen.trees(c[0] - 400, c[1] - 400, c[0] + w.nx as i64 + 400, c[1] + w.ny as i64 + 400).iter().map(|t| [t[0] - c[0], t[1] - c[1]]).collect();
    let inside = |p: [i64; 2]| p[0] > 160 && p[1] > 60 && p[0] < w.nx as i64 - 10 && p[1] < w.ny as i64 - 60;
    let behind: Vec<[i64; 2]> = trees.iter().map(|t| [t[0] + 100, t[1]]).filter(|p| inside(*p)).take(8).collect();
    let open: Vec<[i64; 2]> = (0..400).map(|k| [170 + k % 20 * 40, 70 + k / 20 * 42]).filter(|p| inside(*p) && trees.iter().all(|t| !((-20..=250).contains(&(p[0] - t[0])) && (p[1] - t[1]).abs() < 90))).step_by(5).take(8).collect();
    assert!(behind.len() > 3 && open.len() > 3, "{} trees, {} open places", behind.len(), open.len());
    let mean = |at: &[[i64; 2]]| at.iter().map(|p| {
        let z = s.ground(p[0] as i32, p[1] as i32) as i64 + 5;
        let mut land = Country::default();
        while !land.done() { land.read(w, [p[0] as i32, p[1] as i32, z as i32], 1_000, |_, _| {}); }
        land.shelter([p[0], p[1], z], [2_000, 0])
    }).sum::<i64>() / at.len() as i64;
    let (behind, open) = (mean(&behind), mean(&open));
    assert!(behind > 100 && behind + 150 < open, "10 m behind trees {behind} ‰ of the wind gets by, in the open {open}");
}

/// A person, a deer and a bird on the move in a valley: heard (kinds 10 to 13),
/// the world and their bodies the same as unheard, the same packets on one
/// thread and on four, and nothing more of theirs once they are gone.
#[cfg(feature = "bodies")]
#[test]
fn creatures_are_heard_and_change_nothing_on_one_thread_or_four() {
    use fv_body::{body::Build, units::*, Act};
    let run = |sound: bool, threads: usize| {
        fv_core::world::THREADS.store(threads, std::sync::atomic::Ordering::Relaxed);
        let mut s = Sandbox::generated(16, 7).unwrap();
        let size = s.size();
        let (x, y) = (size[0] as i32 / 2, size[1] as i32 / 2);
        let z = s.ground(x, y);
        if sound { s.sound_on(true); s.sound_listener(x, y, z + 16) }
        s.place_body(x - 20, y, size[2] as i32 - 1, "person");
        let mut others = Vec::new();
        for (build, dy) in [(Build::DEER, 14), (Build::GREAT_TIT, -14)] {
            let w = s.sim().world.clone();
            others.push(s.bodies_mut().unwrap().place((x - 20) as i64, (y + dy) as i64, size[2] as i64 - 1, build, &w));
        }
        let (mut world, mut packets) = (Vec::new(), Vec::new());
        for t in 0..140 {
            if t == 40 {
                s.walk_to(x + 20, y, false);
                let mut b = s.bodies_mut().unwrap().clone();
                let goal = |dy: i32| [(x + 20) as i64 * CELL + CELL / 2, (y + dy) as i64 * CELL + CELL / 2];
                b.act(others[0], Act::WalkTo { goal: goal(14), speed: mm_s(1_500) }, s.sim_mut());
                b.act(others[1], Act::FlyTo { goal: [goal(-14)[0], goal(-14)[1], (z as i64 + 10) * CELL] }, s.sim_mut());
                *s.bodies_mut().unwrap() = b;
            }
            if t == 110 { s.bodies_mut().unwrap().list.clear() }
            s.step(1);
            if t % 10 == 9 { world.push(format!("{} {}", s.hash(), s.state_digest())) }
            packets.push(s.sound_take());
        }
        (world, packets)
    };
    let (deaf, _) = run(false, 1);
    let (one, heard) = run(true, 1);
    let (four, heard_four) = run(true, 4);
    assert_eq!(deaf, one, "sound changed the world or a body");
    assert_eq!(one, four);
    assert!(heard == heard_four, "the threads changed the sound");
    let theirs = |p: &Vec<u8>| kinds(p).iter().any(|k| *k >= 10);
    for kind in [10u8, 12] { assert!(heard.iter().any(|p| kinds(p).contains(&kind)), "no sound of kind {kind}") }
    assert!(!heard[..40].iter().skip(20).any(theirs) && !heard[111..].iter().any(theirs), "a sound of nobody's");
}

/// What each packet tells of voices: whose, begun when, from which of its ticks,
/// and each of those as it stands there.
#[cfg(feature = "bodies")]
fn voices(p: &[u8]) -> Vec<(u32, u32, u32, Vec<Vec<u8>>)> {
    kinds(p);
    let n = |at: usize| u32::from_le_bytes(p[at..at + 4].try_into().unwrap());
    let (mut at, mut out) = (8, Vec::new());
    while at < p.len() {
        let (flags, each) = (p[at + 2], if p[at + 3] & 2 != 0 { 56 } else { 44 });
        at += if p[at + 3] & 4 != 0 { 72 } else { 52 };
        if flags & 0b11_1000 != 0 { at += 8 }
        if flags & 128 != 0 {
            let (who, began, from, more) = (n(at), n(at + 8), n(at + 12), if n(at + 16) == u32::MAX { 0 } else { n(at + 16) as usize });
            at += if each == 56 { 64 } else { 20 };
            out.push((who, began, from, (0..more).map(|k| p[at + 5 * each * k..at + (5 * k + 6) * each].to_vec()).collect()));
            if more > 0 { at += (more * 5 + 1) * each }
        }
        if flags & 4 != 0 { let (modes, blows) = (n(at) as usize, n(at + 4) as usize); at += 8 + 8 * modes + blows * (24 + 4 * modes); if flags & 64 != 0 { at += 16 * blows } }
    }
    out
}

/// Someone in the sandbox who says a sentence, or cries for help, in tick 20.
/// (By hand: here nobody has a mind.) Its packets, and how many ticks it takes.
#[cfg(feature = "bodies")]
fn says(cry: bool) -> (Vec<Vec<u8>>, u32) {
    use fv_speech::{Intent, Manner, Meaning, Topic, Utterance};
    let mut s = Sandbox::new("ground", 32, 32, 32, 3).unwrap();
    s.sound_on(true);
    s.place_body(16, 16, 31, "person");
    let z = s.ground(16, 16);
    s.sound_listener(16, 6, z + 16);
    let (mut packets, mut long) = (Vec::new(), 0);
    for t in 0..70 {
        if t == 20 {
            let who = s.bodies().unwrap().list[0].id;
            let (what, how) = if cry { (Meaning::of(Intent::CallForHelp, Topic::Nothing), Manner { stirred: 900, ..Manner::plain(80) }) } else { (Meaning::of(Intent::Ask, Topic::Food), Manner::plain(60)) };
            assert!(s.say(Utterance::new(who, None, 0, what, how)));
            long = s.talk().lately()[0].what.ticks();
        }
        s.step(1);
        packets.push(s.sound_take());
    }
    (packets, long)
}

/// All of a voice is told as soon as it is heard, in one piece: nobody knows how
/// long the next tick will take, and a voice keeps its own pace. The page's test
/// plays these packets at every speed (web/tests/sound-pace-node.mjs); here they are
/// held to what the sandbox says now. (FV_WRITE_VOICES=1 writes them.)
#[cfg(feature = "bodies")]
#[test]
fn a_voice_is_told_whole_as_soon_as_it_is_heard() {
    for (cry, file) in [(false, "sentence.bin"), (true, "cry.bin")] {
        let (packets, long) = says(cry);
        let mut told: std::collections::BTreeMap<u32, Vec<(usize, u32, usize)>> = Default::default();
        for (t, p) in packets.iter().enumerate() { for (_, began, from, ticks) in voices(p) { if !ticks.is_empty() { told.entry(began).or_default().push((t, from, ticks.len())) } } }
        assert!(told.values().all(|v| v.len() == 1), "told in pieces: {told:?}");
        let said = told.values().flatten().find(|v| (20..23).contains(&v.0)).expect("nothing was said");
        // (Longer than the thirteen ticks that used to be told ahead at most.)
        assert!(long > 13 && said.1 + said.2 as u32 == long && said.1 < 3, "{said:?} of {long} ticks");
        let bytes: Vec<u8> = packets.iter().flat_map(|p| (p.len() as u32).to_le_bytes().into_iter().chain(p.iter().copied())).collect();
        let at = format!("{}/../web/tests/voices/{file}", env!("CARGO_MANIFEST_DIR"));
        if std::env::var("FV_WRITE_VOICES").is_ok() { std::fs::write(&at, &bytes).unwrap() }
        assert!(std::fs::read(&at).unwrap() == bytes, "{file} isn't what the sandbox says now: write it again (FV_WRITE_VOICES=1)");
    }
}

/// Breaths too, each told once and whole.
#[cfg(feature = "bodies")]
#[test]
fn a_breath_is_told_once() {
    let mut s = Sandbox::new("ground", 32, 32, 32, 3).unwrap();
    s.sound_on(true);
    s.place_body(16, 16, 31, "person");
    let z = s.ground(16, 16);
    s.sound_listener(16, 12, z + 16);
    let mut told = std::collections::BTreeMap::new();
    for _ in 0..240 { s.step(1); for (who, began, _, ticks) in voices(&s.sound_take()) { *told.entry((who, began)).or_insert(0) += ticks.len() } }
    assert!(told.len() >= 2 && told.values().all(|&n| (20..200).contains(&n)), "{told:?}");
}

/// What is being said can be read without any sound, and is the same with it: who, to
/// whom, what is meant, and how far they have got. Whoever falls senseless says no
/// more, in both.
#[cfg(feature = "bodies")]
#[test]
fn what_is_said_can_be_read_with_sound_or_without() {
    use fv_speech::{Intent, Manner, Meaning, Topic, Utterance};
    let run = |sound: bool| {
        let mut s = Sandbox::new("ground", 32, 32, 32, 3).unwrap();
        s.sound_on(sound);
        s.place_body(12, 16, 31, "person");
        s.place_body(20, 16, 31, "person");
        s.sound_listener(16, 6, 24);
        s.step(5);
        let ids: Vec<u64> = s.bodies().unwrap().list.iter().map(|b| b.id).collect();
        assert!(!s.say(Utterance::new(99, None, 0, Meaning::of(Intent::Ask, Topic::Water), Manner::plain(60))), "nobody by that name");
        assert_eq!(s.talk_json(), "[]");
        assert!(s.say(Utterance::new(ids[0], Some(ids[1]), 0, Meaning::of(Intent::Ask, Topic::Water), Manner { warmth: 250, ..Manner::plain(60) })));
        assert!(s.say(Utterance::new(ids[1], None, 0, Meaning::of(Intent::CallForHelp, Topic::Nothing), Manner::plain(80))));
        let (mut read, mut heard) = (Vec::new(), Vec::new());
        for t in 0..40 {
            // (The one who called is struck down in the middle of it.)
            if t == 6 { let mut all = s.bodies_mut().unwrap().clone(); assert!(all.collapse(ids[1], s.sim_mut())); all.get_mut(ids[1]).unwrap().faint = fv_body::wounds::Faint::Dying; *s.bodies_mut().unwrap() = all }
            s.step(1);
            read.push(s.talk_json());
            heard.push(s.sound_events().iter().filter_map(|e| e.cause).filter(|c| matches!(c.act, fv_sound::Act::Speaks | fv_sound::Act::CriesOut)).map(|c| c.who).collect::<Vec<_>>());
        }
        (ids, read, heard, s.talk().lately().to_vec())
    };
    let ((ids, read, heard, lately), quiet) = (run(true), run(false));
    eprintln!("{}\n{}", read[2], read[10]);
    assert_eq!(read, quiet.1, "sound changed what is said");
    assert!(read[2].contains(&format!(r#""who":{},"to":{}"#, ids[0], ids[1])) && read[2].contains(r#""intent":"Ask","about":"Water","plain":"asks about water","db":60"#) && read[2].contains(r#""intent":"CallForHelp""#));
    assert!(!read[7].contains("CallForHelp") && lately[1].broken_off && !lately[0].broken_off);
    for (t, (r, h)) in read.iter().zip(&heard).enumerate() {
        // (A word is heard in the ticks in which it is being said, but for its fading end.)
        for who in &ids { let (says, sounds) = (r.contains(&format!(r#""who":{who},"#)), h.contains(who)); assert!(!sounds || says || t as u64 + 6 > lately[0].ends - 1, "tick {t}: {who} is heard and says nothing") }
    }
    assert!(heard[2].len() == 2 && heard[8] == [ids[0]] && heard[39].is_empty() && read[39] == "[]");
}

/// The more zoomed in, the louder and clearer: the same words at every zoom the page has,
/// on a screen 1,100 pixels wide. The wind is as loud at all of them.
#[cfg(feature = "bodies")]
#[test]
fn zoomed_in_is_louder_and_clearer() {
    use fv_speech::{Intent, Manner, Meaning, Topic, Utterance};
    let hear = |width: u32| {
        let mut s = Sandbox::new("ground", 32, 32, 32, 3).unwrap();
        s.sound_on(true);
        s.set_wind(4_000, 0);
        s.place_body(16, 16, 31, "person");
        let z = s.ground(16, 16);
        s.sound_view(16, 16, z + 16, width);
        s.step(3);
        let who = s.bodies().unwrap().list[0].id;
        assert!(s.say(Utterance::new(who, None, 0, Meaning::of(Intent::Ask, Topic::Food), Manner::plain(60))));
        s.sound_take();
        let (mut voice, mut wind) = (0.0, 0.0);
        for _ in 0..20 {
            s.step(1);
            let p = s.sound_take();
            (voice, wind) = (voice + level(&p, 14), wind + level(&p, 2));
        }
        (10.0 * (voice / 20.0f64).max(1e-3).log10(), 10.0 * (wind / 20.0f64).max(1e-3).log10())
    };
    let widths = [5_500, 2_200, 1_100, 550, 275, 138, 92];
    let all: Vec<(f64, f64)> = widths.iter().map(|w| hear(*w)).collect();
    for (w, (v, wind)) in widths.iter().zip(&all) { eprintln!("{w} pixels across: the voice {v:.1} dB, the wind at the ears {wind:.1}") }
    assert!(all.windows(2).all(|w| w[1].0 > w[0].0 + 2.0), "nearer isn't louder");
    assert!(all[6].0 > all[0].0 + 28.0 && all[6].0 > 52.0);
    assert!(all.iter().all(|a| (a.1 - all[0].1).abs() < 0.1));
}

/// Someone in a small world who can speak, two seconds after they came down.
#[cfg(feature = "bodies")]
fn someone(sound: bool) -> (Sandbox, u64) {
    let mut s = Sandbox::new("ground", 32, 32, 32, 3).unwrap();
    s.sound_on(sound);
    s.place_body(16, 16, 31, "person");
    let z = s.ground(16, 16);
    s.sound_listener(16, 10, z + 16);
    s.step(40);
    let who = s.bodies().unwrap().list[0].id;
    (s, who)
}
#[cfg(feature = "bodies")]
fn speaks(s: &Sandbox, who: u64) -> bool { s.sound_events().iter().filter_map(|e| e.cause).any(|c| c.who == who && c.act == fv_sound::Act::Speaks) }

/// What is shown over a head and what is heard from it agree, whatever comes in between.
#[cfg(feature = "bodies")]
#[test]
fn what_is_heard_is_what_is_shown() {
    use fv_speech::{Intent, Manner, Meaning, Topic, Utterance};
    let asks = |who| Utterance::new(who, None, 0, Meaning::of(Intent::Ask, Topic::Water), Manner::plain(60));
    // A sign given in the middle of a sentence ends it, in both.
    let (mut s, who) = someone(true);
    assert!(s.say(asks(who)));
    s.step(5);
    assert!(speaks(&s, who) && s.talk_json().contains(r#""intent":"Ask""#));
    assert!(s.say(Utterance::new(who, None, 0, Meaning::of(Intent::Signal, Topic::Nothing), Manner::plain(60))));
    let (mut shown, mut heard) = (0, 0);
    for _ in 0..30 { s.step(1); shown += s.talk_json().contains(r#""intent":"Ask""#) as u32; heard += speaks(&s, who) as u32 }
    assert_eq!((shown, heard), (0, 0), "still at it after a sign");
    // Said in the very moment in which sound comes on, or in which they are put there.
    let (mut s, who) = someone(false);
    s.sound_on(true);
    assert!(s.say(asks(who)));
    s.step(3);
    assert!(speaks(&s, who), "said before the ears had their first tick, and not heard");
    let mut s = Sandbox::new("ground", 32, 32, 32, 3).unwrap();
    s.sound_on(true);
    s.sound_listener(16, 10, 24);
    s.place_body(16, 16, 31, "person");
    let who = s.bodies().unwrap().list[0].id;
    assert!(s.say(asks(who)));
    s.step(3);
    assert!(speaks(&s, who), "said before their first tick, and not heard");
    // Sound that comes on in the middle of a sentence finds them at the same place in it.
    let (mut s, who) = someone(false);
    assert!(s.say(asks(who)));
    let long = s.talk().lately()[0].what.ticks();
    s.step(6);
    s.sound_on(true);
    s.sound_listener(16, 10, 24);
    let mut heard = 0;
    for t in 6..long + 20 { s.step(1); if speaks(&s, who) { heard += 1; assert!(t < long + 6, "heard {t} ticks after it began; it is {long} long") } }
    assert!(heard + 12 > long && heard < long + 1, "{heard} of {long} ticks heard from the sixth on");
}

/// Who has run is out of breath in what is shown, whether or not anyone listens; and
/// nobody can be told to speak louder or more warmly than there are numbers for.
#[cfg(feature = "bodies")]
#[test]
fn a_runner_is_as_breathless_with_sound_as_without() {
    use fv_speech::{Intent, Manner, Meaning, Topic, Utterance};
    let run = |sound: bool| {
        let mut s = Sandbox::new("ground", 64, 32, 32, 3).unwrap();
        s.sound_on(sound);
        s.place_body(8, 16, 31, "person");
        s.step(40);
        let who = s.bodies().unwrap().list[0].id;
        for k in 0..12 { s.walk_to(if k % 2 == 0 { 56 } else { 8 }, 16, true); s.step(40); }
        assert!(s.say(Utterance::new(who, None, 0, Meaning::of(Intent::Ask, Topic::Water), Manner::plain(60))));
        s.talk().lately()[0].what.how
    };
    let (with, without) = (run(true), run(false));
    eprintln!("after 24 s of running: {with:?}");
    assert_eq!(with, without);
    assert!(with.breathless > 50);
    let (mut s, who) = someone(true);
    let wild = Utterance { how: Manner { db: 900, breathless: 1 << 20, warmth: -40_000, mood: i32::MAX, stirred: -7 }, ..Utterance::new(who, None, 0, Meaning::of(Intent::Ask, Topic::Water), Manner::plain(60)) };
    let told = wild.how;
    assert!(s.say(wild));
    let how = s.talk().lately()[0].what.how;
    assert_eq!(how, how.held());
    assert!(how != told);
    s.step(20);
}

/// Everything in a hut rings there, steps and breath too, though nobody told the sound
/// that there is one; over the meadow nothing does.
#[cfg(feature = "bodies")]
#[test]
fn a_hut_rings_and_the_meadow_does_not() {
    let run = |hut: bool| {
        let mut s = Sandbox::generated(16, 7).unwrap();
        let (x, y) = (s.size()[0] as i32 / 2, s.size()[1] as i32 / 2);
        s.place_body(x, y, s.size()[2] as i32 - 1, "person");
        s.step(40);
        let z = s.ground(x, y);
        if hut {
            let mut put = |a: [i32; 3], b: [i32; 3]| { s.put_box(a[0], a[1], a[2], b[0], b[1], b[2], "solid", BRICK, true, 0, 15.0).unwrap(); };
            put([x - 16, y - 16, z - 3], [x + 16, y - 15, z + 26]);
            put([x - 16, y + 15, z - 3], [x + 16, y + 16, z + 26]);
            put([x - 16, y - 14, z - 3], [x - 15, y + 14, z + 26]);
            put([x + 15, y - 14, z - 3], [x + 16, y + 14, z + 26]);
            put([x - 16, y - 16, z + 27], [x + 16, y + 16, z + 28]);
        }
        s.sound_on(true);
        s.sound_listener(x + 8, y, z + 16);
        s.walk_to(x - 8, y, false);
        let mut rings: std::collections::BTreeMap<u8, [u32; 2]> = Default::default();
        let who = s.bodies().unwrap().list[0].id;
        for t in 0..80 {
            if t == 20 { use fv_speech::*; assert!(s.say(Utterance::new(who, None, 0, Meaning::of(Intent::Ask, Topic::Water), Manner::plain(60)))) }
            s.step(1);
            for (kind, round) in round(&s.sound_take()) { rings.entry(kind).or_default()[round as usize] += 1 }
        }
        rings
    };
    let (out, hut) = (run(false), run(true));
    eprintln!("by kind, [without, with] something round it: meadow {out:?}, hut {hut:?}");
    for kind in [10, 14] { assert!(out[&kind][1] == 0 && hut[&kind][0] == 0 && hut[&kind][1] > 2, "kind {kind}") }
}

//! `Config::sleep_pace` (WO26's request, 24 Dec): a mind napping by its own rules thinks at its
//! waking pace, so a great tit thinking every 8 ticks spent a quarter of its thinks asleep. With
//! the pace set, a napping mind thinks only on its heartbeat (every `n` ticks) or when something
//! could wake it (`Mind::nap_wake`, `Mind::reflex`). Off by default: every mode, pin and hash
//! stands (`determinism.rs`, `think_rate.rs` and the rest pass unchanged).

use fv_mind_lab::fox::found;
use fv_mind_lab::fox::scenarios::SEED;
use fv_mind_lab::fox::sim::Sim;
use fv_mind_lab::fox::world::{Kind, Place, World};
use fv_mind_lab::mind::{Action, Mind, Sense, Temperament, WAKE_HUNGER};
use fv_mind_lab::store::Runtime;
use std::sync::Arc;

const EVERY: u32 = 8;
const PACE: u16 = 48;
const NIGHT: u32 = 600;

/// A drowsy, sated fox lying on its burrow's cell (as in `own_cell.rs`), thinking every 8 ticks
/// with the given sleep pace, and what it senses there with no creature in sight. It has chosen to
/// sleep (napping) when this returns.
fn napper(pace: Option<u16>) -> (Mind<Runtime>, Sense) {
    let mut w = World::valley(SEED);
    w.places.insert(1, Place { name: "hollow", x: 8, y: 31, home: false });
    let fox = Arc::new(found::species(&w));
    let mut s = Sim::with_fox(SEED, Temperament::MEDIUM, fox);
    s.w = w;
    s.m.cfg.own_cell = true;
    s.m.cfg.sleep_pace = pace;
    s.m.every = EVERY;
    s.m.phase = 0;
    s.w.foxes[0].x = 8; s.w.foxes[0].y = 31;
    s.w.foxes[0].hunger = 0;
    let mut sense = s.w.sense(0);
    sense.body.drowsy = 1000;
    sense.seen.retain(|e| e.kind != Kind::Dog.k());
    for t in 0..40 {
        sense.tick = t;
        if matches!(s.m.live(&sense), Action::Sleep) && s.m.napping { return (s.m, sense); }
    }
    panic!("the fox never fell asleep");
}

/// Runs the napper `ticks` more ticks from `from`; returns the ticks it thought on.
fn night(m: &mut Mind<Runtime>, sense: &mut Sense, from: u32, ticks: u32) -> Vec<u32> {
    let mut thought = vec![];
    for t in from..from + ticks {
        sense.tick = t;
        m.live(sense);
        if m.last_think == Some(t) { thought.push(t); }
    }
    thought
}

/// The tick after the napper fell asleep that is neither its waking turn nor its heartbeat.
fn off_beat(from: u32) -> u32 { (from..).find(|t| t % EVERY != 0 && t % PACE as u32 != 0).unwrap() }

#[test]
fn a_paced_nap_thinks_far_less() {
    let (mut m0, mut s0) = napper(None);
    let (mut m1, mut s1) = napper(Some(PACE));
    let from = s0.tick + 1;
    assert_eq!(from, s1.tick + 1, "the same mind falls asleep on the same tick either way");
    let off = night(&mut m0, &mut s0, from, NIGHT);
    let on = night(&mut m1, &mut s1, from, NIGHT);
    println!("thinks over a {NIGHT}-tick nap: pace off {}, pace {PACE} {}", off.len(), on.len());
    assert!(m0.napping && m1.napping, "both still asleep");
    assert_eq!(off.len() as u32, NIGHT / EVERY, "off: the waking pace, asleep or not");
    assert!(on.iter().all(|t| t % PACE as u32 == 0), "on: only the heartbeat: {on:?}");
    assert!(on.len() * 5 < off.len(), "on: far fewer thinks ({} vs {})", on.len(), off.len());
    // The night's sleep consolidation is not lost to the slower pace: each think counts the
    // ticks since the last (`dt`, at most `MAX_DT`), so the backlog falls as far.
    println!("backlog after the nap: off {}, on {}", m0.backlog(), m1.backlog());
    assert!(m1.backlog() <= m0.backlog() + m0.backlog() / 10 + 1000, "consolidation kept pace");
}

/// Off: the old rule (every mode and pin has it off): a napping mind thinks on its turn.
#[test]
fn off_is_the_old_rule() {
    let (m, mut s) = napper(None);
    s.tick = off_beat(s.tick + 1) / EVERY * EVERY + EVERY;
    assert!(m.due(&s), "its turn");
    assert!(m.nap_pace(&s).is_none());
}

/// Each wake trigger makes a paced nap think on the tick it fires, off its heartbeat.
#[test]
fn each_wake_trigger_thinks_on_the_tick_it_fires() {
    type Poke = fn(&mut Sense);
    let triggers: [(&str, Poke); 6] = [
        ("pain", |s| s.body.pain += 300),
        ("a hunter in sight", |s| {
            let d = s.body;
            s.seen.push(fv_mind_lab::mind::Seen { id: 1, kind: Kind::Dog.k(), x: d.x + 5, y: d.y, approaching: false, available: false });
        }),
        ("something coming at the body", |s| {
            let d = s.body;
            s.seen.push(fv_mind_lab::mind::Seen { id: 999, kind: Kind::Berry.k(), x: d.x + 1, y: d.y, approaching: true, available: false });
        }),
        ("dawn", |s| s.body.drowsy = 0),
        ("hunger", |s| s.body.hunger = WAKE_HUNGER),
        ("cold", |s| s.body.rh[0] = WAKE_HUNGER),
    ];
    for (name, poke) in triggers {
        let (mut m, mut s) = napper(Some(PACE));
        let from = s.tick + 1;
        let t = off_beat(from);
        // (The ticks up to it are quiet: no think.)
        assert!(night(&mut m, &mut s, from, t - from).is_empty(), "{name}: quiet before");
        s.tick = t;
        assert!(m.nap_pace(&s).is_some(), "{name}: in a paced nap");
        assert!(!m.due(&s), "{name}: not due before the trigger");
        poke(&mut s);
        assert!(m.due(&s), "{name}: due on the tick it fires");
        m.live(&s);
        assert_eq!(m.last_think, Some(t), "{name}: thought on tick {t}");
        println!("{name}: thought on tick {t}, then {:?} ({})", m.last.action, m.last.why);
    }
}

/// Only a crossing fires: hunger just below the line leaves the nap on its heartbeat, and
/// drowsiness already below `WAKE_AT` at the last think is not dawn again.
#[test]
fn a_crossing_fires_once() {
    let (mut m, mut s) = napper(Some(PACE));
    s.body.hunger = WAKE_HUNGER - 1;
    let from = s.tick + 1;
    let thought = night(&mut m, &mut s, from, 3 * PACE as u32);
    assert!(thought.iter().all(|t| t % PACE as u32 == 0), "below the line: heartbeat only: {thought:?}");
    // Drowsiness below WAKE_AT already at the last think does not count as dawn again.
    let mut m2 = m.clone();
    m2.nap_last[0] = 0;
    let mut s2 = s.clone();
    s2.tick = off_beat(s.tick + 1);
    s2.body.drowsy = 0;
    assert!(!m2.nap_wake(&s2));
}

/// The pace is part of the mind's hash; off, the hash is as before (no new field hashed).
#[test]
fn the_pace_is_hashed_only_when_on() {
    use std::hash::{Hash, Hasher};
    let h = |m: &Mind<Runtime>| { let mut x = fv_mind_lab::rng::StateHasher::new(1); m.hash(&mut x); x.finish() };
    let (m, _) = napper(None);
    let mut m2 = m.clone();
    m2.nap_last = [5, 6, 7];
    assert_eq!(h(&m), h(&m2), "off: nap_last is not hashed");
    m2.cfg.sleep_pace = Some(PACE);
    assert_ne!(h(&m), h(&m2), "on: the pace is hashed");
}

/// The pinned-style runs (`hashes::sleep_pace_runs`, also built for wasm32 in `determinism.rs`)
/// repeat, and the pace changes the run.
#[test]
fn the_hash_runs_repeat_and_differ() {
    let a = fv_mind_lab::hashes::sleep_pace_runs();
    let b = fv_mind_lab::hashes::sleep_pace_runs();
    for (x, y) in a.iter().zip(&b) { println!("{:#018x}  {}", x.1, x.0); assert_eq!(x.1, y.1, "{}", x.0); }
    assert_ne!(a[0].1, a[1].1);
}

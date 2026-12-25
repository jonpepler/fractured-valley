//! `Config::night_fade` (`nightfade`): a night's work goes by the time slept, not by the calls of
//! `Mind::night`, so an animal sleeping in two bouts forgets no faster than one sleeping once.
//! `cargo test --release --test night_fade -- --nocapture`
//!
//! The first two tests fail with the switch off (`FV_NIGHTFADE_OFF=1` runs them so): there, each
//! call is a whole night's fading. The third guards the off path.
//! - two calls 12 h apart end in the memory of one call after 24 h;
//! - one call after 48 h ends in the memory of two calls 24 h apart;
//! - with the switch off, `night` is the old `sleep` at every call, whatever the ticks;
//! - a mind saved and loaded between two half-nights ends as an unbroken one.

use fv_mind_lab::long::ck::{Ck, Cx};
use fv_mind_lab::mind::{Consol, Mind, NIGHT_TICKS, SLEEP_BUDGET, TRANSFER_COST};
use fv_mind_lab::people::scenarios::{Setup, ASH};
use fv_mind_lab::think::Mods;

/// A full night's worth in the senses' ticks, for these tests (the layer's own 24 h).
const DAY: u32 = 1200;
/// When the last night was.
const T0: u32 = 10_000;

fn on() -> bool { std::env::var("FV_NIGHTFADE_OFF").is_err() }

/// A villager after a morning in the valley (a backlog to consolidate and learnt links to fade,
/// fading 200 per mille a night so a night shows), its last night at `T0`; and its senses.
fn lived(on: bool) -> (Mind, fv_mind_lab::mind::Sense) {
    let mut v = Setup::new(1).temper(0).build();
    v.run(400);
    let s = v.w.sense(ASH, true);
    let mut m = v.folk[ASH].m.clone();
    for f in m.cfg.own_fade.iter_mut() { if *f > 0 { *f = 200; } }
    m.cfg.night_fade = if on { Some(DAY) } else { None };
    m.night_at = Some(T0);
    (m, s)
}
fn at(s: &fv_mind_lab::mind::Sense, tick: u32) -> fv_mind_lab::mind::Sense { let mut s = s.clone(); s.tick = tick; s }
/// What the mind remembers: its whole state but its moods (a waking halves the mood) and the
/// consolidation's counters.
fn memory(m: &Mind) -> u64 { let mut c = m.clone(); c.mods = Mods::default(); c.consol = Consol::default(); c.state_hash() }

#[test]
fn two_half_nights_end_as_one_whole_night() {
    let (m, s) = lived(on());
    let backlog = m.backlog();
    let mut halves = m.clone();
    halves.night(&at(&s, T0 + DAY / 2));
    halves.night(&at(&s, T0 + DAY));
    let mut whole = m.clone();
    whole.night(&at(&s, T0 + DAY));
    println!("backlog {backlog} (x{TRANSFER_COST} = {} units; half a night's budget {}); nights {} → halves {}, whole {}; memory {:x} vs {:x}",
        backlog * TRANSFER_COST, NIGHT_TICKS as i64 * SLEEP_BUDGET / 2, m.nights, halves.nights, whole.nights, memory(&halves), memory(&whole));
    assert!(backlog > 0 && memory(&whole) != memory(&m), "there was something to consolidate and to fade");
    assert_eq!(whole.nights, m.nights + 1);
    assert_eq!(halves.nights, whole.nights, "a night is counted by time, not calls");
    assert_eq!(memory(&halves), memory(&whole), "two halves of a night remember as the whole (backlog within the first half's budget: no residue)");
    assert_eq!((halves.night_at, halves.night_part), (Some(T0 + DAY), 0));
}

#[test]
fn one_call_after_two_days_ends_as_two_calls_a_day_apart() {
    let (m, s) = lived(on());
    let mut daily = m.clone();
    daily.night(&at(&s, T0 + DAY));
    daily.night(&at(&s, T0 + 2 * DAY));
    let mut once = m.clone();
    once.night(&at(&s, T0 + 2 * DAY));
    println!("nights {} → daily {}, once {}; memory {:x} vs {:x}", m.nights, daily.nights, once.nights, memory(&daily), memory(&once));
    assert_eq!(daily.nights, m.nights + 2);
    assert_eq!(once.nights, daily.nights, "two days slept are two nights, in one call");
    assert_eq!(memory(&once), memory(&daily), "and fade as two");
    // And a part carries: a day and a half, then half a day, is two days.
    let mut parts = m.clone();
    parts.night(&at(&s, T0 + DAY + DAY / 2));
    assert_eq!((parts.nights, parts.night_part), (m.nights + 1, DAY / 2));
    parts.night(&at(&s, T0 + 2 * DAY));
    assert_eq!(parts.nights, once.nights);
}

/// The off path: `night` is the old `sleep` at every call, whatever the senses' ticks, and the
/// time fields stay untouched. (This one passes with the switch off: it is the guard.)
#[test]
fn off_each_call_is_a_whole_night_as_before() {
    let (mut m, s) = lived(false);
    m.night_at = None;
    let mut old = m.clone();
    for t in [T0, T0 + 1, T0 + DAY / 2, T0 + DAY / 2] { m.night(&at(&s, t)); old.sleep(); }
    assert_eq!(m.state_hash(), old.state_hash(), "off: each call is one night's work, as before");
    assert_eq!((m.night_at, m.night_part), (None, 0));
    // On, the same four calls are not four nights.
    let (mut n, _) = lived(true);
    n.night_at = None;
    for t in [T0, T0 + 1, T0 + DAY / 2, T0 + DAY / 2] { n.night(&at(&s, t)); }
    assert_eq!(n.nights, m.nights - 3, "on: the first call is a night, the rest half of one");
}

#[test]
fn saved_between_two_half_nights_ends_as_unbroken() {
    let (m, s) = lived(on());
    let mut a = m.clone();
    a.night(&at(&s, T0 + DAY / 2));
    let mut w = Cx::writer(); a.ck(&mut w); assert!(!w.bad());
    let mut b = m.clone();
    let mut r = Cx::reader(w.buf); b.ck(&mut r); assert!(!r.bad());
    assert_eq!(b.state_hash(), a.state_hash(), "the time of the last night and the part are saved");
    a.night(&at(&s, T0 + DAY)); b.night(&at(&s, T0 + DAY));
    assert_eq!(memory(&a), memory(&b));
}

/// The pinned-style runs (`hashes::night_fade_runs`, also built for wasm32 in `determinism.rs`)
/// repeat; off, a nap at noon is a second night; on, the nap and the night are one night's work.
#[test]
fn night_fade_runs_repeat() {
    let (a, b) = (fv_mind_lab::hashes::night_fade_runs(), fv_mind_lab::hashes::night_fade_runs());
    assert_eq!(a, b);
    assert_ne!(a[0].1, a[1].1, "off: the nap fades");
    assert_ne!(a[0].1, a[2].1, "the switch is in the hash");
    for (n, h) in &a { println!("{h:#018x}  {n}"); }
}

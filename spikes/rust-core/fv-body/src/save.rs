//! Save and restore every body exactly, as bytes, for the engine's shared
//! checkpoint slot (tag BODIES).
//!
//! The encoding is deterministic: a fixed field order, integers only,
//! little-endian, no floats and no map iteration. `decode(encode(b))` gives
//! back the same state to the bit, so a run restored from a checkpoint
//! steps exactly as the original would have.
//!
//! - **To save:** [`put`] it in the world, then `fv_core::checkpoint::export`.
//! - **To load:** import the checkpoint, then [`take`] them out.
//!
//! Between them, whoever drives the bodies keeps what [`crate::Bodies::step`]
//! last gave it: outcomes are given out once.
//!
//! ## Layout (version 34, the byte 'Y': as v33, with whether it `dries` at a body's end, which until
//! then was one byte for them all (after `Bodies::pours`, from 'I'). Version 33, 'X', was v32 with `Bodies::airs` after `eyes`. Version 32, 'W', was v31 with a body's `bone` after its `asleep`, and whether it
//! landed on a `wall`. Version 31, 'V', was v30 with a body's landing (`land`) after its
//! `asleep`. Version 30, 'U', was v29 with grazing, mode 14 and act 13, and a body's
//! `dung` and `waste` after its `gut_ash`. Version 29, 'T', was v28 with what a body has `seen` and how long
//! it `stumbles` after its `light`. Version 28, 'S', was v27 with where a body turns `toward`
//! after its `next`. Version 27, 'R', was v26 with a body's `light` after its
//! `next`, `Bodies::eyes` after `dries` and outcome 22. Version 26, 'Q', was v25
//! with what a body does `next` after its `mode`. Version 25, 'P', was v24 with `Bodies::bloodied` at the end.
//! Version 24, 'O', was v23 with how far a body `turn`ed
//! after its `facing`. Version 23, 'N', was v22 with a body's `rise` after its
//! `faint`. Version 22, 'M', was v21 with how far each foot `went`
//! after its gait's `step`, and `duty_was` after its `duty`. Version 21, 'L', was v20 with a body's
//! wounds (a length and `fv-wounds`'s own bytes), `bleeds`, `unbled` and `faint` after its
//! `urea_owed`, and outcome 21. Version 20, 'K', was v19 with
//! `Bodies::pours` after `soaked_q` (and, from 24 Dec 2026, urea where
//! `Bodies::wetted` had had its nitrogen: that should have been a version). Version 19, 'J', was v18 with a body's `bladder`,
//! `urea` and `urea_owed` after its `thirst`, `Bodies::wetted` at the end, and outcome 20. Version 18, 'I', was v17 with `Bodies::dries` at the end. Version 17, 'H', was v16 with drinking, mode
//! 13, and its outcome, 19. Version 16, 'G', was v15 with a body's `thirst`
//! after its `gut_ash`, and `Bodies::soaked_q` after the deaths. Version 15, 'F', was v14, but fat counts its own energy
//! and warmth (39.15 MJ/kg), so an older body's books wouldn't close.
//! Version 14, 'E', was v13 with the collapse, mode 12, and its outcome, 18. Version 13, 'D', was v12 with `gut_ash`, `absorbed` and
//! `absorbed_q` after a body's `gut_heat`, and an eater's `mouth_dry` after
//! its `mouth`. Version 12, 'C', was v11 with where the body goes in a
//! climber's search, after its limb (which now runs to 8), and the limb it
//! moved last, after its tabu holds. Version 11, 'B', was v10 with a build's `fat` after its
//! mass, a body's `lean` after its frame, `gut_water` and `gut_heat` after
//! its stomach,
//! and the deaths' fat before their unplaced total. Version 10, 'A', was v9
//! with a climber's search, climb phase tag 3. Version 9 was v8 with the next id and the deaths' total at the
//! end. Version 8 was v7 with `who` in a build, after its mass: whose
//! basal rate a person pays (tag 0–2, then an age in years for 1 and 2).
//! Version 7 was v6 with a person's postures (WO24, `rest`):
//! posture tags 5–8 (stoop, kneel, sit, lie) and mode tag 11,
//! `Mode::Rest` and its `Resting`. Version 6 was v5 with a build's `height`, `step_up` and
//! `step_down` in µm, not cells (the units audit A5: any cell size).
//! Version 5 was v4 with birds (WO26): a build's plan tag 2,
//! `Plan::Bird` and its `Wing`; mode tag 10, `Mode::Fly`; outcome tag 17,
//! `Landed`. Version 4 was v3 with a body's day mean of activity,
//! `active_sum`, and `asleep`, after `gait` (`tee`). Version 3 was v2 with a quadruped's gait ladder and stride
//! frequency cap in place of its two gait switches, the hare's hop (gait
//! tag 8), postures and pounces (mode tags 8, 9; outcomes 15, 16). Version
//! 2 was v1 plus a build's mass and plan, and a body's fore feet and gait)
//!
//! ```text
//! "FVBY"                       magic: "FVB" + version byte b'Y' (thirty-four)
//! u32 n, then n × Body          in list order
//! u32 m, then m × ([i64;3] cell, i64 µN)   Bodies::loads, as is
//! u32 k, then k × (u64 id, Outcome)        Bodies::pending, in order
//! u64 next id, u64 deaths, i128 q, i128 q, i128 µg  Bodies::next_id, Bodies::died
//! i128 q, u64                              Bodies::soaked_q, Bodies::pours
//! u8 0 or 1                                Bodies::eyes
//! u8 0 or 1                                Bodies::airs
//! u32 w, then w × ([i64;3] cell, i64 µg, i64 µg)  Bodies::wetted
//! u32 s, then s × ([i64;3] cell, i64 µg, i64 µg)  Bodies::bloodied
//! ```
//!
//! A body is its fields in declaration order (see [`put_body`]). Integers
//! are little-endian at their own width; `usize` is written as u64; `bool`
//! and `Option` tags are one byte (0 or 1, anything else is refused); enum
//! variants are one tag byte then their fields; a `Vec` is a u32 length
//! then its items. Decoding refuses an unknown version, a bad tag, an index
//! out of range (hand, swing, limb), short input and trailing bytes.
//!
//! Every struct is destructured exhaustively when written, so a new field
//! anywhere in the body's state fails to compile here until it is saved.

use crate::body::*;
use crate::collapse::{Collapse, JOINTS};
use crate::climb::{ONE as GRIP_ONE, Climbing, Grip, Hold, At, Phase, Search, Way};
use crate::drink::{Drinking, Stage as DStage};
use crate::eat::{Eating, Taking};
use crate::fly::{Flying, Stage as FStage};
use crate::graze::Grazing;
use crate::joint::{Joint, Role, Stage};
use crate::land::Landing;
use crate::rest::{Resting, Stage as RStage, Then};
use crate::wild::{Posing, Posture, Pouncing, Stage as PStage};
use crate::wounds::Faint;
use crate::{Act, Bodies};
use crate::units::CELL;
use fv_core::ext_tags::BODIES;
use fv_core::sim::Sim;

/// The format's magic: "FVB" and the version.
pub const MAGIC: &[u8; 4] = b"FVBY";
/// The first version [`decode`] still reads (24 December 2026, 07:48 UTC; the browser's worlds
/// have kept their people since 06:55). Every one since only added fields. What an older save
/// hasn't got is given the value of a healthy person who was doing nothing of the kind: see
/// [`R::since`], each where it is read. (Before 'F' a body's fat had no energy of its own, so
/// its books wouldn't close.)
pub const OLDEST: u8 = b'F';

/// Every body and the loads, as bytes.
pub fn encode(b: &Bodies) -> Vec<u8> { encode_as(b, MAGIC[3]) }

/// [`encode`] as an earlier version, from [`OLDEST`] on, wrote it, to test that those still
/// load. (What that version didn't have is left out. Wounds are in `fv-wounds`'s layout of
/// today whatever the version; its older ones it reads by itself.)
#[doc(hidden)]
pub fn encode_as(b: &Bodies, version: u8) -> Vec<u8> {
    let Bodies { list, loads, pending, next_id, died, soaked_q, pours, eyes, airs, wetted, bloodied, month: _ } = b;
    let crate::Died { deaths, fat_q, unplaced_q, unplaced_mass } = died;
    let mut w = W(Vec::with_capacity(16 + list.len() * 400));
    w.0.extend_from_slice(&MAGIC[..3]);
    w.u8(version);
    w.len(list.len());
    for body in list { put_body(&mut w, body, version) }
    w.len(loads.len());
    for (c, f) in loads { w.i64s(c); w.i64(*f) }
    w.len(pending.len());
    for (id, o) in pending { w.u64(*id); put_outcome(&mut w, o) }
    w.u64(*next_id);
    w.u64(*deaths);
    for v in [fat_q, unplaced_q, unplaced_mass] { w.i128(*v) }
    if version >= b'G' { w.i128(*soaked_q) }
    if version >= b'K' { w.u64(*pours) }
    // (Before 'Y' everybody's together.)
    if (b'I'..b'Y').contains(&version) { w.bool(list.iter().any(|b| b.dries)) }
    if version >= b'R' { w.bool(*eyes) }
    if version >= b'X' { w.bool(*airs) }
    if version >= b'J' {
        w.len(wetted.len());
        for x in wetted { w.i64s(&x.at); w.i64(x.water); w.i64(x.urea) }
    }
    if version >= b'P' {
        w.len(bloodied.len());
        for x in bloodied { w.i64s(&x.at); w.i64(x.volatile); w.i64(x.mass) }
    }
    w.0
}

/// The bodies saved by [`encode`]. Refuses (never panics on) any input it
/// didn't write: another version, a bad tag or index, too few or too many
/// bytes.
pub fn decode(bytes: &[u8]) -> Result<Bodies, String> {
    if bytes.len() < 4 || &bytes[..3] != b"FVB" { return Err("fv-body save: not a bodies save (no FVB magic)".into()) }
    if !(OLDEST..=MAGIC[3]).contains(&bytes[3]) { return Err(format!("fv-body save: unknown version {:?} (this build reads {:?} to {:?})", bytes[3] as char, OLDEST as char, MAGIC[3] as char)) }
    let mut r = R { b: bytes, at: 4, version: bytes[3] };
    let n = r.len()?;
    let mut list = Vec::with_capacity(n.min(1 << 16));
    for _ in 0..n { list.push(get_body(&mut r)?) }
    let m = r.len()?;
    let mut loads = Vec::with_capacity(m.min(1 << 16));
    for _ in 0..m { loads.push((r.i64s()?, r.i64()?)) }
    let k = r.len()?;
    let mut pending = Vec::with_capacity(k.min(1 << 16));
    for _ in 0..k { pending.push((r.u64()?, get_outcome(&mut r)?)) }
    let next_id = r.u64()?;
    let died = crate::Died { deaths: r.u64()?, fat_q: r.i128()?, unplaced_q: r.i128()?, unplaced_mass: r.i128()? };
    // (Nobody had bled into the ground yet.)
    let soaked_q = r.since(b'G', 0, R::i128)?;
    // (Counted from nothing: only whether it changes matters.)
    let pours = r.since(b'K', 0, R::u64)?;
    // (Everybody's, until each had its own. Off where there was none, as `eyes`.)
    if r.version < b'Y' && r.since(b'I', false, R::bool)? { for b in &mut list { b.dries = true } }
    let eyes = r.since(b'R', false, R::bool)?;
    let airs = r.since(b'X', false, R::bool)?;
    // (Nothing was waiting to go into the ground.)
    let n = r.since(b'J', 0, R::len)?;
    let mut wetted = Vec::with_capacity(n.min(1 << 12));
    for _ in 0..n { wetted.push(crate::urine::Wetted { at: r.i64s()?, water: r.i64()?, urea: r.i64()? }) }
    let n = r.since(b'P', 0, R::len)?;
    let mut bloodied = Vec::with_capacity(n.min(1 << 12));
    for _ in 0..n { bloodied.push(crate::bleed::Soaked { at: r.i64s()?, volatile: r.i64()?, mass: r.i64()? }) }
    if r.at != bytes.len() { return Err(format!("fv-body save: {} trailing bytes", bytes.len() - r.at)) }
    Ok(Bodies { list, loads, pending, next_id, died, soaked_q, pours, eyes, airs, wetted, bloodied, month: Default::default() })
}

/// Put the bodies in the world's extension slot, for its next checkpoint.
/// (They are part of `Sim::hash` while they lie there: [`take`] clears them.)
pub fn put(sim: &mut Sim, bodies: &Bodies) { sim.ext.insert(BODIES, encode(bodies)); }

/// The bodies a loaded world holds, taken out of it; `None` if it was saved
/// without any. Refuses, and leaves in place, what [`put`] didn't write, a
/// hand holding a substance the world's table hasn't, and urine or blood
/// waiting for rot in a cell outside the world (rot reads that cell when it
/// takes them).
pub fn take(sim: &mut Sim) -> Result<Option<Bodies>, String> {
    let Some(b) = sim.ext.get(&BODIES) else { return Ok(None) };
    let bodies = decode(b)?;
    sound_all(&bodies, &sim.world)?;
    for b in &bodies.list { for h in b.hands.iter().flatten() {
        if h.substance as usize >= sim.world.subs.len() { return Err(format!("fv-body save: body {} holds substance {}, which this world hasn't", b.id, h.substance)) }
    } }
    let size = [sim.world.nx, sim.world.ny, sim.world.nz];
    let inside = |at: &[i64; 3]| (0..3).all(|k| (0..size[k] as i64).contains(&at[k]));
    if let Some(u) = bodies.wetted.iter().find(|u| !inside(&u.at)) { return Err(format!("fv-body save: urine in cell {:?}, outside the world {size:?}", u.at)) }
    if let Some(s) = bodies.bloodied.iter().find(|s| !inside(&s.at)) { return Err(format!("fv-body save: blood in cell {:?}, outside the world {size:?}", s.at)) }
    sim.ext.remove(&BODIES);
    Ok(Some(bodies))
}

/// [`sound`] of every body, and that they go together: each its own id, nobody holding on to
/// themself, all of them inside the world's sides (what they spilt: see [`take`]), and totals that can go on
/// being added to.
fn sound_all(bodies: &Bodies, w: &fv_core::world::World) -> Result<(), String> {
    let mut ids = std::collections::BTreeSet::new();
    for b in &bodies.list {
        sound(b)?;
        if !ids.insert(b.id) { return Err(format!("fv-body save: two bodies with the id {}", b.id)) }
        // (Or within an arm's reach of it, should one ever be pushed over the edge.)
        let near = |k: usize, n: usize| (-1_000_000..=n as i64 * CELL + 1_000_000).contains(&b.pos[k]);
        if !near(0, w.nx) || !near(1, w.ny) { return Err(format!("fv-body save: body {} is outside the world", b.id)) }
    }
    for v in bodies.wetted.iter().flat_map(|x| [x.water, x.urea]).chain(bodies.bloodied.iter().flat_map(|x| [x.volatile, x.mass])) {
        if !(0..=1 << 50).contains(&v) { return Err(format!("fv-body save: {v} µg spilt")) }
    }
    let died = &bodies.died;
    if bodies.next_id > 1 << 63 || bodies.pours > 1 << 62 || died.deaths > 1 << 62 { return Err("fv-body save: more bodies, deaths or spills than could have been".into()) }
    for v in [bodies.soaked_q, died.fat_q, died.unplaced_q, died.unplaced_mass] {
        if v.unsigned_abs() > 1 << 120 { return Err(format!("fv-body save: a total of {v}")) }
    }
    Ok(())
}

/// Whether `b` is one that could have been: refuses a damaged save's numbers before they are
/// used as a length of time, a count or something to divide by, or grow past what a number
/// holds. Wide bounds, not what is likely: no place further than ten thousand kilometres, no act
/// longer than an hour (but for those that go on till something ends them), no body heavier than two tonnes or taller than five metres. ([`take`]
/// asks. [`decode`] doesn't: it gives back whatever [`encode`] was given.)
#[doc(hidden)]
pub fn sound(b: &Body) -> Result<(), String> {
    const FAR: i128 = 10_000_000_000_000; // µm
    const TALL: i128 = 5_000_000; // µm
    const FAST: i128 = 10_000_000; // µm a tick
    const HOUR: i128 = 72_000; // ticks
    const HEAVY: i128 = 2_000_000_000_000; // µg
    const MUCH: i128 = 1 << 100; // q
    let ok = |what: &str, v: i128, lo: i128, hi: i128| if (lo..=hi).contains(&v) { Ok(()) } else { Err(format!("fv-body save: body {}: {what} of {v}", b.id)) };
    let at = |what: &str, v: &[i64]| v.iter().try_for_each(|v| ok(what, *v as i128, -FAR, FAR));
    ok("an id", b.id as i128, 0, 1 << 62)?;
    let u = &b.build;
    ok("a height", u.height as i128, 10_000, TALL)?;
    ok("a leg", u.leg as i128, 1_000, u.height as i128)?;
    for (what, v) in [("an arm", u.arm), ("a step up", u.step_up), ("a step down", u.step_down)] { ok(what, v as i128, 0, TALL)? }
    ok("a build's mass", u.mass as i128, 1_000_000, HEAVY)?;
    ok("a build's fat", u.fat as i128, 0, u.mass as i128)?;
    match &u.plan {
        // (A baby's leg is 38 % of its height, a man's 53 %. Far outside that a knee has no bend.)
        Plan::Biped => ok("a person's leg", u.leg as i128 * 100, u.height as i128 * 20, u.height as i128 * 80)?,
        Plan::Quadruped(q) => {
            for (what, v) in [("a back", q.body), ("a half width", q.half_width)] { ok(what, v as i128, 0, TALL)? }
            ok("a count of gaits", q.ladder.n as i128, 1, 4)?;
            ok("a share on the forefeet", q.fore_share as i128, 0, 500)?;
            ok("a stride rate", q.max_hz as i128, 0, 1_000_000)?;
            for r in &q.ladder.rungs[..q.ladder.n as usize] {
                ok("a gait's start", r.fr as i128, 0, 1 << 40)?;
                for d in r.duty { ok("a duty", d as i128, 1, 1000)? }
            }
        }
        Plan::Bird(w) => {
            for (what, v) in [("a bird's length", w.length), ("a wingspan", w.span), ("a hop", w.hop)] { ok(what, v as i128, 1, TALL)? }
            ok("a hop's duty", w.hop_duty as i128, 1, 1000)?;
            ok("a cruise", w.cruise as i128, 1, FAST)?;
            ok("a wingbeat", w.flap_mhz as i128, 0, 1_000_000)?;
            ok("a spell of flapping", w.flap_ticks as i128, 1, HOUR)?;
            ok("a glide", w.bound_ticks as i128, 0, HOUR)?;
            ok("a bird's upkeep", w.bmr_mw as i128, 0, 1_000_000)?;
            ok("a flight's cost", w.flight_x as i128, 0, 1_000)?;
        }
    }
    ok("a frame", b.frame as i128, 1, HEAVY)?;
    ok("lean tissue", b.lean as i128, 0, HEAVY)?;
    for (what, v) in [("a stomach", b.stomach_mass), ("a gut's water", b.gut_water), ("a gut's mineral", b.gut_ash), ("dung", b.dung[0]), ("dung's char", b.dung[1]), ("waste", b.waste[0]), ("waste's char", b.waste[1]), ("a thirst", b.thirst), ("a bladder", b.bladder), ("urea", b.urea), ("digested food", b.absorbed), ("blood", b.bleeds), ("blood kept", b.unbled)] { ok(what, v as i128, 0, HEAVY)? }
    ok("urea to come", b.urea_owed as i128, -HEAVY * 1000, HEAVY * 1000)?;
    for (what, v) in [("a store", b.store), ("heat", b.heat), ("food", b.stomach), ("a gut's heat", b.gut_heat), ("digested energy", b.absorbed_q), ("energy at first", b.start_energy), ("energy taken", b.taken), ("energy given", b.given), ("gravity's work", b.gravity_work), ("a day's effort", b.active_sum)] { ok(what, v, -MUCH, MUCH)? }
    for (what, v) in [("a mass at first", b.start_mass), ("mass taken", b.taken_mass), ("mass given", b.given_mass)] { ok(what, v as i128, 0, 1 << 60)? }
    ok("hunger", b.starving as i128, 0, 1 << 60)?;
    at("a place", &b.pos)?;
    for v in b.vel { ok("a speed", v as i128, -FAST, FAST)? }
    for v in b.facing { ok("a heading", v as i128, -1_010, 1_010)? }
    // (A heading is a unit to rounding, so the sine of a turn may come to a little over one.)
    ok("a turn", b.turn as i128, -2_100_000, 2_100_000)?;
    ok("harm", b.harm as i128, 0, 1 << 30)?;
    ok("a stride", b.phase as i128, -FAR, FAR)?;
    ok("light", b.light as i128, 0, 1 << 60)?;
    if let Some(t) = &b.toward { at("a place to turn to", t)? }
    for p in b.feet.iter().chain(&b.fore).flatten() { at("a foothold", &p.cell)?; at("a foot", &p.at)? }
    for h in b.hands.iter().flatten() {
        for v in h.solid.iter().chain([&h.water]) { ok("a handful", *v as i128, 0, HEAVY)? }
        ok("a handful's energy", h.energy, -MUCH, MUCH)?;
    }
    ok("a bone's strength", b.bone as i128, -6_000, 6_000)?;
    if let Some(l) = &b.landed {
        ok("a landing's time", l.tick as i128, 0, 1 << 62)?;
        ok("how long a landing lasts", l.until as i128 - l.tick as i128, 1, crate::land::KEPT as i128)?;
        at("where it landed", &l.cell)?;
        for v in [l.force, l.foot, l.ground] { ok("a landing", v as i128, 0, 1 << 50)? }
        ok("a landing's speed", l.speed as i128, 0, FAST)?;
        ok("a landing's way", l.way as i128, 0, 10 * TALL)?;
    }
    let g = &b.gait;
    ok("a place in a stride", g.cycle as i128, 0, crate::walk::GAIT_P as i128 - 1)?;
    let p = crate::walk::GAIT_P as i128;
    for v in [g.step].iter().chain(&g.went).chain(&g.offsets) { ok("a part of a stride", *v as i128, -2 * p, 2 * p)? }
    for v in [g.duty, g.duty_was] { ok("a duty", v as i128, 1, p)? }
    let taking = |t: &Taking| {
        at("a cell to take from", &t.cell)?;
        for v in [t.tick, t.reach, t.back] { ok("a reach", v as i128, 0, HOUR)? }
        ok("what it took", t.took as i128, 0, HEAVY)
    };
    let hold = |h: &Hold| { at("a hold's cell", &h.cell)?; at("a hold", &h.at)?; ok("a hold's face", h.face as i128, 0, 5) };
    match &b.mode {
        Mode::Stand => {}
        Mode::Walk { goal, speed } => { at("a goal", goal)?; ok("a pace", *speed as i128, 0, FAST)? }
        Mode::Fall { from_z } => at("a fall's start", &[*from_z])?,
        Mode::Lie { ticks } => ok("a time to lie", *ticks as i128, 0, HOUR)?,
        Mode::Climb(c) => {
            at("a goal", &c.goal)?;
            if ![[1, 0], [-1, 0], [0, 1], [0, -1]].contains(&c.into) { return Err(format!("fv-body save: body {}: a wall to the {:?}", b.id, c.into)) }
            for h in c.limbs.iter().flatten() { hold(h)? }
            for v in c.load.iter().chain(&c.hand_force) { ok("a load", *v as i128, -(1 << 50), 1 << 50)? }
            at("a climb's foot", &[c.floor_z, c.best_z])?;
            for v in [c.rem_up, c.rem_down] { ok("work to come", v, -MUCH, MUCH)? }
            for (q, _) in c.broken.iter().chain(&c.tabu).chain(&c.felt) { at("a cell of the wall", q)? }
            match &c.phase {
                Phase::Idle { wait } => ok("a rest on the wall", *wait as i128, 0, HOUR)?,
                Phase::Move { from, to, t, start, mid, z1, .. } => { for h in from.iter().chain([to]) { hold(h)? } ok("a move", *t as i128, 0, 3 * HOUR)?; at("a move's start", start)?; at("a shift", mid)?; at("a rise", &[*z1])? }
                Phase::Mantle { t, start, end } => { ok("a climb over the top", *t as i128, 0, crate::climb::MANTLE_TICKS as i128 - 1)?; at("its start", start)?; at("its end", end)? }
                Phase::Search(s) => {
                    ok("a search", s.t as i128, 0, HOUR)?;
                    at("a place to look", &s.at.place)?;
                    for h in s.at.holds.iter().flatten() { hold(h)? }
                    for w in &s.ways { hold(&w.to)?; at("a shift", &w.mid)?; at("a rise", &[w.z1])? }
                }
            }
        }
        Mode::Joint(j) => { if j.partner == b.id { return Err(format!("fv-body save: body {} holds on to itself", b.id)) } at("a place together", &j.anchor)?; at("where it came from", &j.from)?; if let Some(g) = &j.goal { at("a goal", g)? } ok("a hold on someone", j.t as i128, 0, 1 << 31)?; ok("a pace", j.speed as i128, 0, FAST)?; ok("a lift", j.rise as i128, -TALL, TALL)? }
        Mode::Eat(e) => {
            for v in [e.tick, e.chew] { ok("a mouthful's time", v as i128, 0, HOUR)? }
            for v in [e.mass, e.mouth_mass, e.mouth_dry] { ok("a mouthful", v as i128, 0, HEAVY)? }
            ok("a count of bites", e.bites as i128, 0, 1 << 30)?;
            ok("a meal", e.energy as i128, 0, 1 << 60)?;
            ok("a mouthful's energy", e.mouth, -MUCH, MUCH)?;
        }
        Mode::Take(t) => taking(t)?,
        Mode::Posture(p) => { ok("a time at rest", p.t as i128, 0, 1 << 31)?; for c in p.under.iter().flatten() { at("a cell under it", c)? } }
        Mode::Rest(r) => {
            for v in [r.t, r.n] { ok("a time to get down or up", v as i128, 0, HOUR)? }
            for v in [r.low0, r.low] { ok("a way down", v as i128, 0, TALL)? }
            for c in r.under.iter().flatten() { at("a cell under it", c)? }
            if let Then::Walk { goal, speed } = &r.then { at("a goal", goal)?; ok("a pace", *speed as i128, 0, FAST)? }
            if let Some(t) = &r.take { taking(t)? }
        }
        Mode::Drink(d) => { at("water", &d.cell)?; ok("a wish to drink", d.want as i128, 0, i64::MAX as i128)?; ok("a drink", d.mass as i128, 0, HEAVY)?; for v in [d.t, d.down] { ok("a time to drink", v as i128, 0, HOUR)? } }
        Mode::Graze(g) => {
            at("leaves", &g.cell)?;
            ok("a wish to eat", g.want as i128, 0, i64::MAX as i128)?;
            for v in [g.dry, g.mass] { ok("a meal", v as i128, 0, HEAVY)? }
            ok("a meal's energy", g.energy as i128, 0, 1 << 60)?;
            ok("a time to graze", g.t as i128, 0, 1 << 31)?;
        }
        Mode::Collapse(c) => {
            // (Both go on being counted for as long as it lies there, days perhaps.)
            for v in [c.t, c.still] { ok("a collapse", v as i128, 0, 1 << 31)? }
            // Its joints are about it, and went no further in a tick than anything can.
            for p in c.at.iter().chain(&c.was).chain(&c.from) { for k in 0..3 { ok("a joint's way from the body", p[k] as i128 - b.pos[k] as i128, -4 * TALL, 4 * TALL)? } }
            for (p, q) in c.at.iter().zip(&c.was) { for k in 0..3 { ok("a joint's speed", p[k] as i128 - q[k] as i128, -FAST, FAST)? } }
        }
        Mode::Fly(f) => { at("a goal", &f.goal)?; ok("a flight", f.t as i128, 0, 1 << 31)?; at("a flight's start", &[f.from_z])? }
        Mode::Pounce(q) => { at("prey", &q.target)?; for v in [q.t, q.n] { ok("a pounce", v as i128, 0, HOUR)? } at("a pounce's start", &[q.from_z])? }
    }
    match &b.next {
        Some(Act::WalkTo { goal, speed }) => { at("a goal", goal)?; ok("a pace", *speed as i128, 0, FAST) }
        Some(Act::ClimbTo { goal } | Act::FlyTo { goal }) => at("a goal", goal),
        Some(Act::Take { cell, .. }) => at("a cell to take from", cell),
        Some(Act::Drink { cell, mass }) => { at("water", cell)?; ok("a wish to drink", *mass as i128, 0, i64::MAX as i128) }
        Some(Act::Graze { cell, dry }) => { at("leaves", cell)?; ok("a wish to eat", *dry as i128, 0, i64::MAX as i128) }
        Some(Act::Pounce { target }) => at("prey", target),
        Some(Act::Stand | Act::LetGo | Act::Hug { .. } | Act::Carry { .. } | Act::Eat { .. } | Act::Relieve | Act::Posture(_)) | None => Ok(()),
    }
}

/// The engine's hash, for [`crate::Bodies::digest`]: every number by its
/// value, whatever a machine's word size. (Arrays come as their bytes, so
/// little-endian machines agree, wasm among them; no array here is of `usize`.)
pub(crate) struct Digest(fv_core::rng::Hasher);
impl Digest { pub(crate) fn new() -> Digest { Digest(fv_core::rng::Hasher::new(0x464f_4459)) } }
impl std::hash::Hasher for Digest {
    fn finish(&self) -> u64 { self.0.finish() }
    fn write(&mut self, b: &[u8]) { self.0.u64(b.len() as u64); for &x in b { self.0.u64(x as u64) } }
    fn write_u8(&mut self, v: u8) { self.0.u64(v as u64) }
    fn write_u16(&mut self, v: u16) { self.0.u64(v as u64) }
    fn write_u32(&mut self, v: u32) { self.0.u64(v as u64) }
    fn write_u64(&mut self, v: u64) { self.0.u64(v) }
    fn write_u128(&mut self, v: u128) { self.0.u64(v as u64); self.0.u64((v >> 64) as u64) }
    fn write_usize(&mut self, v: usize) { self.0.u64(v as u64) }
    fn write_i8(&mut self, v: i8) { self.0.u64(v as u64) }
    fn write_i16(&mut self, v: i16) { self.0.u64(v as u64) }
    fn write_i32(&mut self, v: i32) { self.0.u64(v as u64) }
    fn write_i64(&mut self, v: i64) { self.0.u64(v as u64) }
    fn write_i128(&mut self, v: i128) { self.write_u128(v as u128) }
    fn write_isize(&mut self, v: isize) { self.0.u64(v as i64 as u64) }
}

// ── Writing ───────────────────────────────────────────────────────────────

struct W(Vec<u8>);
impl W {
    fn u8(&mut self, v: u8) { self.0.push(v) }
    fn u32(&mut self, v: u32) { self.0.extend_from_slice(&v.to_le_bytes()) }
    fn u64(&mut self, v: u64) { self.0.extend_from_slice(&v.to_le_bytes()) }
    fn i64(&mut self, v: i64) { self.0.extend_from_slice(&v.to_le_bytes()) }
    fn i128(&mut self, v: i128) { self.0.extend_from_slice(&v.to_le_bytes()) }
    fn bool(&mut self, v: bool) { self.u8(v as u8) }
    fn usize(&mut self, v: usize) { self.u64(v as u64) }
    fn len(&mut self, n: usize) { self.u32(u32::try_from(n).expect("fewer than 2³² items")) }
    fn i64s<const N: usize>(&mut self, v: &[i64; N]) { for x in v { self.i64(*x) } }
    fn opt<T>(&mut self, v: &Option<T>, f: impl FnOnce(&mut W, &T)) {
        match v { None => self.u8(0), Some(x) => { self.u8(1); f(self, x) } }
    }
}

fn put_body(w: &mut W, b: &Body, version: u8) {
    let Body {
        id, build, frame, lean, pos, vel, facing, turn, mode, next, toward, drawn: _, light, seen, stumbles, feet, phase, swing, hands, store, heat, stomach_mass, stomach, gut_water, gut_heat, gut_ash, dung, waste, thirst, bladder, urea, urea_owed, wounds, bleeds, unbled, faint, rise, absorbed, absorbed_q, harm,
        start_energy, start_mass, taken, given, taken_mass, given_mass, gravity_work, starving, fore, gait,
        active_sum, asleep, twigs: _, bone, landed, dries,
    } = b;
    w.u64(*id);
    put_build(w, build);
    w.i64(*frame);
    w.i64(*lean);
    w.i64s(pos);
    w.i64s(vel);
    w.i64s(facing);
    if version >= b'O' { w.i64(*turn) }
    put_mode(w, mode);
    if version >= b'Q' { w.opt(next, put_act) }
    if version >= b'S' { w.opt(toward, |w, t| w.i64s(t)) }
    if version >= b'R' { w.i64(*light) }
    if version >= b'T' { w.i64s(&[seen.sum, seen.ticks, seen.last]) }
    if version >= b'T' { w.u32(*stumbles) }
    for f in feet { w.opt(f, put_plant) }
    w.i64(*phase);
    w.usize(*swing);
    for h in hands { w.opt(h, put_held) }
    w.i128(*store);
    w.i128(*heat);
    w.i64(*stomach_mass);
    w.i128(*stomach);
    w.i64(*gut_water);
    w.i128(*gut_heat);
    w.i64(*gut_ash);
    if version >= b'U' { w.i64s(dung); w.i64s(waste) }
    if version >= b'G' { w.i64(*thirst) }
    if version >= b'J' { w.i64(*bladder) }
    if version >= b'J' { w.i64(*urea) }
    if version >= b'J' { w.i64(*urea_owed) }
    if version >= b'L' {
        let v = wounds.to_bytes();
        w.len(v.len());
        w.0.extend_from_slice(&v);
        w.i64(*bleeds);
        w.i64(*unbled);
        w.u8(match faint { Faint::No => 0, Faint::Down => 1, Faint::Dying => 2 });
    }
    if version >= b'N' { w.u8(match rise { Rise::ByItself => 0, Rise::Chosen => 1, Rise::Asked => 2 }) }
    w.i64(*absorbed);
    w.i128(*absorbed_q);
    w.u32(*harm);
    w.i128(*start_energy);
    w.i64(*start_mass);
    w.i128(*taken);
    w.i128(*given);
    w.i64(*taken_mass);
    w.i64(*given_mass);
    w.i128(*gravity_work);
    w.u64(*starving);
    for f in fore { w.opt(f, put_plant) }
    put_gait(w, gait, version);
    w.i128(*active_sum);
    w.bool(*asleep);
    if version >= b'W' { w.u32(*bone as u32) }
    if version >= b'V' { w.opt(landed, |w, l| put_landing(w, l, version)) }
    if version >= b'Y' { w.bool(*dries) }
}

fn put_gait(w: &mut W, g: &Gait, version: u8) {
    let Gait { kind, cycle, step, went, offsets, duty, duty_was } = g;
    w.u8(gait_tag(*kind));
    w.i64(*cycle);
    w.i64(*step);
    if version >= b'M' { w.i64s(went) }
    w.i64s(offsets);
    w.i64(*duty);
    if version >= b'M' { w.i64(*duty_was) }
}

fn gait_tag(k: GaitKind) -> u8 {
    match k {
        GaitKind::Walk => 0, GaitKind::Trot => 1, GaitKind::Pace => 2, GaitKind::Canter => 3,
        GaitKind::Transverse => 4, GaitKind::Rotary => 5, GaitKind::Bound => 6, GaitKind::HalfBound => 7, GaitKind::Hop => 8,
    }
}

const GAITS: [GaitKind; 9] = [
    GaitKind::Walk, GaitKind::Trot, GaitKind::Pace, GaitKind::Canter, GaitKind::Transverse, GaitKind::Rotary, GaitKind::Bound, GaitKind::HalfBound,
    GaitKind::Hop,
];

fn posture_tag(p: Posture) -> u8 {
    match p {
        Posture::Graze => 0, Posture::Bedded => 1, Posture::Curled => 2, Posture::Crouch => 3, Posture::Alert => 4,
        Posture::Stoop => 5, Posture::Kneel => 6, Posture::Sit => 7, Posture::Lie => 8,
    }
}

const POSTURES: [Posture; 9] = [
    Posture::Graze, Posture::Bedded, Posture::Curled, Posture::Crouch, Posture::Alert, Posture::Stoop, Posture::Kneel, Posture::Sit, Posture::Lie,
];

fn put_resting(w: &mut W, r: &Resting) {
    let Resting { posture, from, stage, t, n, low0, low, under, then, take, up_after } = r;
    w.u8(posture_tag(*posture));
    w.opt(from, |w, p| w.u8(posture_tag(*p)));
    w.u8(match stage { RStage::Settle => 0, RStage::Hold => 1, RStage::Rise => 2 });
    w.u32(*t);
    w.u32(*n);
    w.i64(*low0);
    w.i64(*low);
    for c in under { w.opt(c, |w, c| w.i64s(c)) }
    match then {
        Then::Stand => w.u8(0),
        Then::Walk { goal, speed } => { w.u8(1); w.i64s(goal); w.i64(*speed) }
    }
    w.opt(take, put_taking);
    w.bool(*up_after);
}

fn put_posing(w: &mut W, p: &Posing) {
    let Posing { posture, t, under } = p;
    w.u8(posture_tag(*posture));
    w.u32(*t);
    for c in under { w.opt(c, |w, c| w.i64s(c)) }
}

fn put_pouncing(w: &mut W, p: &Pouncing) {
    let Pouncing { target, stage, t, n, from_z } = p;
    w.i64s(target);
    w.u8(match stage { PStage::Crouch => 0, PStage::Flight => 1, PStage::Land => 2 });
    w.u32(*t);
    w.u32(*n);
    w.i64(*from_z);
}

fn put_build(w: &mut W, b: &Build) {
    let Build { height, leg, arm, step_up, step_down, mass, fat, plan, who } = b;
    for v in [height, leg, arm, step_up, step_down, mass, fat] { w.i64(*v) }
    match who { Who::Reference => w.u8(0), Who::Woman { age } => { w.u8(1); w.u8(*age) } Who::Man { age } => { w.u8(2); w.u8(*age) } }
    match plan {
        Plan::Biped => w.u8(0),
        Plan::Quadruped(q) => {
            let Quad { body, half_width, ladder, fore_share, max_hz } = q;
            let Ladder { n, rungs } = ladder;
            w.u8(1);
            for v in [body, half_width] { w.i64(*v) }
            w.u8(*n);
            for r in rungs {
                let Rung { kind, fr, duty } = r;
                w.u8(gait_tag(*kind));
                w.i64(*fr);
                w.i64s(duty);
            }
            w.i64(*fore_share);
            w.i64(*max_hz);
        }
        Plan::Bird(g) => {
            let Wing { length, span, hop, hop_duty, cruise, flap_mhz, flap_ticks, bound_ticks, bmr_mw, flight_x } = g;
            w.u8(2);
            for v in [length, span, hop, hop_duty, cruise, flap_mhz] { w.i64(*v) }
            w.u32(*flap_ticks);
            w.u32(*bound_ticks);
            w.i64(*bmr_mw);
            w.i64(*flight_x);
        }
    }
}

fn put_flying(w: &mut W, f: &Flying) {
    let Flying { goal, stage, t, bound, from_z } = f;
    w.i64s(goal);
    w.u8(match stage { FStage::Crouch => 0, FStage::Push => 1, FStage::Air => 2, FStage::Land => 3 });
    w.u32(*t);
    w.bool(*bound);
    w.i64(*from_z);
}

fn put_plant(w: &mut W, p: &Plant) {
    let Plant { cell, at } = p;
    w.i64s(cell);
    w.i64s(at);
}

fn put_held(w: &mut W, h: &Held) {
    let Held { substance, solid, water, energy } = h;
    w.u8(*substance);
    w.i64s(solid);
    w.i64(*water);
    w.i128(*energy);
}

fn put_mode(w: &mut W, m: &Mode) {
    match m {
        Mode::Stand => w.u8(0),
        Mode::Walk { goal, speed } => { w.u8(1); w.i64s(goal); w.i64(*speed) }
        Mode::Fall { from_z } => { w.u8(2); w.i64(*from_z) }
        Mode::Lie { ticks } => { w.u8(3); w.u32(*ticks) }
        Mode::Climb(c) => { w.u8(4); put_climbing(w, c) }
        Mode::Joint(j) => { w.u8(5); put_joint(w, j) }
        Mode::Eat(e) => { w.u8(6); put_eating(w, e) }
        Mode::Take(t) => { w.u8(7); put_taking(w, t) }
        Mode::Posture(p) => { w.u8(8); put_posing(w, p) }
        Mode::Pounce(p) => { w.u8(9); put_pouncing(w, p) }
        Mode::Fly(f) => { w.u8(10); put_flying(w, f) }
        Mode::Rest(r) => { w.u8(11); put_resting(w, r) }
        Mode::Drink(Drinking { cell, want, mass, t, down, stage }) => {
            w.u8(13);
            w.i64s(cell);
            w.i64(*want);
            w.i64(*mass);
            w.u32(*t);
            w.u32(*down);
            w.u8(match stage { DStage::Down => 0, DStage::Drink => 1, DStage::Up => 2 });
        }
        Mode::Graze(Grazing { cell, want, dry, mass, energy, t, stage }) => {
            w.u8(14);
            w.i64s(cell);
            for v in [want, dry, mass, energy] { w.i64(*v) }
            w.u32(*t);
            w.u8(match stage { DStage::Down => 0, DStage::Drink => 1, DStage::Up => 2 });
        }
        Mode::Collapse(Collapse { t, still, at, was, from }) => {
            w.u8(12);
            w.u32(*t);
            w.u32(*still);
            for v in [at, was, from] { for p in v { w.i64s(p) } }
        }
    }
}

fn put_landing(w: &mut W, l: &Landing, version: u8) {
    let Landing { tick, until, cell, wall, force, foot, speed, way, ground } = l;
    w.u64(*tick);
    w.u64(*until);
    w.i64s(cell);
    if version >= b'W' { w.bool(*wall) }
    for v in [force, foot, speed, way, ground] { w.i64(*v) }
}

fn put_hold(w: &mut W, h: &Hold) {
    let Hold { cell, face, at, desc } = h;
    w.i64s(cell);
    w.u8(*face);
    w.i64s(at);
    w.u8(*desc);
}

fn put_grip(w: &mut W, g: &Grip) {
    let Grip { ma, mf } = g;
    w.i64(*ma);
    w.i64(*mf);
}

fn put_phase(w: &mut W, p: &Phase) {
    match p {
        Phase::Idle { wait } => { w.u8(0); w.u32(*wait) }
        Phase::Move { limb, from, to, t, dur, start, mid, z1 } => {
            w.u8(1);
            w.usize(*limb);
            w.opt(from, put_hold);
            put_hold(w, to);
            w.u32(*t);
            for d in dur { w.u32(*d) }
            w.i64s(start);
            w.i64s(mid);
            w.i64(*z1);
        }
        Phase::Mantle { t, start, end } => { w.u8(2); w.u32(*t); w.i64s(start); w.i64s(end) }
        Phase::Search(s) => {
            let Search { t, stage, order, at: At { limb, place, holds }, ways, judged } = s;
            w.u8(3);
            w.u32(*t);
            w.u8(*stage);
            for l in order { w.u8(*l) }
            w.u8(*limb);
            w.i64s(place);
            w.opt(holds, |w, v| { w.len(v.len()); for h in v { put_hold(w, h) } });
            w.len(ways.len());
            for Way { strain, limb, to, dur, mid, z1 } in ways {
                w.i64(*strain);
                w.usize(*limb);
                put_hold(w, to);
                for d in dur { w.u32(*d) }
                w.i64s(mid);
                w.i64(*z1);
            }
            w.u32(*judged);
        }
    }
}

fn put_cell_faces(w: &mut W, v: &[([i64; 3], u8)]) {
    w.len(v.len());
    for (c, f) in v { w.i64s(c); w.u8(*f) }
}

fn put_climbing(w: &mut W, c: &Climbing) {
    let Climbing { goal, into, limbs, phase, grip, load, hand_force, floor_z, stuck, broken, rem_up, rem_down, best_z, tabu, last, felt } = c;
    w.i64s(goal);
    w.i64s(into);
    for l in limbs { w.opt(l, put_hold) }
    put_phase(w, phase);
    for g in grip { put_grip(w, g) }
    w.i64s(load);
    w.i64s(hand_force);
    w.i64(*floor_z);
    w.bool(*stuck);
    put_cell_faces(w, broken);
    w.i128(*rem_up);
    w.i128(*rem_down);
    w.i64(*best_z);
    put_cell_faces(w, tabu);
    w.opt(last, |w, l| w.usize(*l));
    put_cell_faces(w, felt);
}

fn put_joint(w: &mut W, j: &Joint) {
    let Joint { partner, start, role, anchor, t, stage, goal, speed, rise, from } = j;
    w.u64(*partner);
    w.u64(*start);
    w.u8(match role { Role::Hug => 0, Role::Carrier => 1, Role::Carried => 2 });
    w.i64s(anchor);
    w.u32(*t);
    w.u8(match stage { Stage::Lift => 0, Stage::Hold => 1, Stage::Lower => 2 });
    w.opt(goal, |w, g| w.i64s(g));
    w.i64(*speed);
    w.i64(*rise);
    w.i64s(from);
}

fn put_eating(w: &mut W, e: &Eating) {
    let Eating { hand, tick, bites, mass, energy, mouth_mass, mouth, mouth_dry, chew } = e;
    w.usize(*hand);
    w.u32(*tick);
    w.u32(*bites);
    w.i64(*mass);
    w.i64(*energy);
    w.i64(*mouth_mass);
    w.i128(*mouth);
    w.i64(*mouth_dry);
    w.u32(*chew);
}

fn put_taking(w: &mut W, t: &Taking) {
    let Taking { cell, hand, tick, reach, back, from, took } = t;
    w.i64s(cell);
    w.usize(*hand);
    w.u32(*tick);
    w.u32(*reach);
    w.u32(*back);
    w.i64s(from);
    w.i64(*took);
}

fn put_act(w: &mut W, a: &Act) {
    match a {
        Act::Stand => w.u8(0),
        Act::WalkTo { goal, speed } => { w.u8(1); w.i64s(goal); w.i64(*speed) }
        Act::ClimbTo { goal } => { w.u8(2); w.i64s(goal) }
        Act::LetGo => w.u8(3),
        Act::Hug { partner } => { w.u8(4); w.u64(*partner) }
        Act::Carry { partner } => { w.u8(5); w.u64(*partner) }
        Act::Eat { hand } => { w.u8(6); w.u64(*hand as u64) }
        Act::Take { cell, hand } => { w.u8(7); w.i64s(cell); w.u64(*hand as u64) }
        Act::Drink { cell, mass } => { w.u8(8); w.i64s(cell); w.i64(*mass) }
        Act::Relieve => w.u8(9),
        Act::Posture(p) => { w.u8(10); w.u8(posture_tag(*p)) }
        Act::Pounce { target } => { w.u8(11); w.i64s(target) }
        Act::FlyTo { goal } => { w.u8(12); w.i64s(goal) }
        Act::Graze { cell, dry } => { w.u8(13); w.i64s(cell); w.i64(*dry) }
    }
}

fn put_outcome(w: &mut W, o: &Outcome) {
    match o {
        Outcome::Arrived => w.u8(0),
        Outcome::Stopped => w.u8(1),
        Outcome::Interrupted => w.u8(2),
        Outcome::Exhausted => w.u8(3),
        Outcome::SetDown => w.u8(4),
        Outcome::Blocked => w.u8(5),
        Outcome::Slipped { caught } => { w.u8(6); w.bool(*caught) }
        Outcome::Fell { drop, speed, harm } => { w.u8(7); w.i64(*drop); w.i64(*speed); w.u32(*harm) }
        Outcome::Up => w.u8(8),
        Outcome::Climbed => w.u8(9),
        Outcome::Hugged => w.u8(10),
        Outcome::Ate { mass, energy } => { w.u8(11); w.i64(*mass); w.i64(*energy) }
        Outcome::Took { mass } => { w.u8(12); w.i64(*mass) }
        Outcome::Lifted { mass } => { w.u8(13); w.i64(*mass) }
        Outcome::Refused => w.u8(14),
        Outcome::Posed(p) => { w.u8(15); w.u8(posture_tag(*p)) }
        Outcome::Pounced { hit, miss } => { w.u8(16); w.bool(*hit); w.i64(*miss) }
        Outcome::Landed { miss } => { w.u8(17); w.i64(*miss) }
        Outcome::Collapsed => w.u8(18),
        Outcome::Drank { mass } => { w.u8(19); w.i64(*mass) }
        Outcome::Relieved { mass } => { w.u8(20); w.i64(*mass) }
        Outcome::Down => w.u8(21),
        Outcome::Tripped { fell } => { w.u8(22); w.bool(*fell) }
    }
}

// ── Reading ───────────────────────────────────────────────────────────────

struct R<'a> { b: &'a [u8], at: usize, version: u8 }
impl R<'_> {
    /// What `f` reads, in a save of version `v` or later; `old` in one from before it was saved.
    fn since<T>(&mut self, v: u8, old: T, f: impl FnOnce(&mut Self) -> Result<T, String>) -> Result<T, String> {
        if self.version >= v { f(self) } else { Ok(old) }
    }
    fn take<const N: usize>(&mut self) -> Result<[u8; N], String> {
        let end = self.at.checked_add(N).filter(|&e| e <= self.b.len())
            .ok_or_else(|| format!("fv-body save: ends early (need {N} bytes at {})", self.at))?;
        let v = self.b[self.at..end].try_into().unwrap();
        self.at = end;
        Ok(v)
    }
    fn u8(&mut self) -> Result<u8, String> { Ok(self.take::<1>()?[0]) }
    fn u32(&mut self) -> Result<u32, String> { Ok(u32::from_le_bytes(self.take()?)) }
    fn u64(&mut self) -> Result<u64, String> { Ok(u64::from_le_bytes(self.take()?)) }
    fn i64(&mut self) -> Result<i64, String> { Ok(i64::from_le_bytes(self.take()?)) }
    fn i128(&mut self) -> Result<i128, String> { Ok(i128::from_le_bytes(self.take()?)) }
    fn tag(&mut self, what: &str, max: u8) -> Result<u8, String> {
        let t = self.u8()?;
        if t > max { return Err(format!("fv-body save: bad {what} tag {t} at {}", self.at - 1)) }
        Ok(t)
    }
    fn bool(&mut self) -> Result<bool, String> { Ok(self.tag("bool", 1)? == 1) }
    /// A usize index below `n`.
    fn index(&mut self, what: &str, n: usize) -> Result<usize, String> {
        let v = self.u64()?;
        if v >= n as u64 { return Err(format!("fv-body save: {what} {v} out of range (< {n})")) }
        Ok(v as usize)
    }
    fn len(&mut self) -> Result<usize, String> { Ok(self.u32()? as usize) }
    fn i64s<const N: usize>(&mut self) -> Result<[i64; N], String> {
        let mut v = [0; N];
        for x in v.iter_mut() { *x = self.i64()? }
        Ok(v)
    }
    fn opt<T>(&mut self, f: impl FnOnce(&mut Self) -> Result<T, String>) -> Result<Option<T>, String> {
        if self.tag("option", 1)? == 0 { Ok(None) } else { f(self).map(Some) }
    }
}

fn get_body(r: &mut R) -> Result<Body, String> {
    let id = r.u64()?;
    Ok(Body {
        id,
        build: get_build(r)?,
        frame: r.i64()?,
        lean: r.i64()?,
        pos: r.i64s()?,
        vel: r.i64s()?,
        facing: r.i64s()?,
        // (Going straight on.)
        turn: r.since(b'O', 0, R::i64)?,
        mode: get_mode(r)?,
        // (Nothing to do once it has stopped, and nothing to turn to: it did both at once.)
        next: r.since(b'Q', None, |r| r.opt(get_act))?,
        toward: r.since(b'S', None, |r| r.opt(|r| r.i64s()))?,
        drawn: Default::default(),
        // (It sees all there is, has yet to look round, and has its footing.)
        light: r.since(b'R', crate::sight::BRIGHT, R::i64)?,
        seen: r.since(b'T', Default::default(), |r| { let [sum, ticks, last] = r.i64s()?; if !(0..crate::sight::SPELL).contains(&ticks) || !(0..=1 << 50).contains(&sum) || !(-1..=1 << 50).contains(&last) { return Err(format!("fv-body save: eyes at {sum}, {ticks}")) } Ok(crate::sight::Seen { sum, ticks, last }) })?,
        stumbles: r.since(b'T', 0, |r| { let n = r.u32()?; if n > crate::sight::CATCHES + 1 { return Err(format!("fv-body save: stumbles for {n} ticks")) } Ok(n) })?,
        feet: [r.opt(get_plant)?, r.opt(get_plant)?],
        phase: r.i64()?,
        swing: r.index("swing foot", 2)?,
        hands: [r.opt(get_held)?, r.opt(get_held)?],
        store: r.i128()?,
        heat: r.i128()?,
        stomach_mass: r.i64()?,
        stomach: r.i128()?,
        gut_water: r.i64()?,
        gut_heat: r.i128()?,
        gut_ash: r.i64()?,
        // (Nothing in it that it can't digest: everything eaten was.)
        dung: r.since(b'U', [0; 2], R::i64s)?,
        waste: r.since(b'U', [0; 2], R::i64s)?,
        // (Short of no water, its bladder empty, and nothing owed to it.)
        thirst: r.since(b'G', 0, R::i64)?,
        bladder: r.since(b'J', 0, R::i64)?,
        urea: r.since(b'J', 0, R::i64)?,
        urea_owed: r.since(b'J', 0, R::i64)?,
        // (Unhurt.)
        wounds: r.since(b'L', Default::default(), get_wounds)?,
        bleeds: r.since(b'L', 0, R::i64)?,
        unbled: r.since(b'L', 0, R::i64)?,
        faint: r.since(b'L', Faint::No, |r| Ok(match r.tag("faint", 2)? { 0 => Faint::No, 1 => Faint::Down, _ => Faint::Dying }))?,
        // (It gets up by itself, as it did.)
        rise: r.since(b'N', Rise::ByItself, |r| Ok(match r.tag("rise", 2)? { 0 => Rise::ByItself, 1 => Rise::Chosen, _ => Rise::Asked }))?,
        absorbed: r.i64()?,
        absorbed_q: r.i128()?,
        harm: r.u32()?,
        start_energy: r.i128()?,
        start_mass: r.i64()?,
        taken: r.i128()?,
        given: r.i128()?,
        taken_mass: r.i64()?,
        given_mass: r.i64()?,
        gravity_work: r.i128()?,
        starving: r.u64()?,
        fore: [r.opt(get_plant)?, r.opt(get_plant)?],
        gait: {
            let (kind, cycle, step) = (GAITS[r.tag("gait", 8)? as usize], r.i64()?, r.i64()?);
            // (In no change of gait: each foot goes on as the stride does.)
            let went = r.since(b'M', [step; 4], R::i64s)?;
            let (offsets, duty) = (r.i64s()?, r.i64()?);
            Gait { kind, cycle, step, went, offsets, duty, duty_was: r.since(b'M', duty, R::i64)? }
        },
        active_sum: r.i128()?,
        asleep: r.bool()?,
        twigs: Vec::new(),
        // (Drawn as for a body that is made, by its id.)
        bone: { let old = crate::bone::draw(0, id); r.since(b'W', old, |r| Ok(r.u32()? as i32))? },
        // (Its force had gone into the ground at once.)
        landed: r.since(b'V', None, |r| r.opt(get_landing))?,
        dries: r.since(b'Y', false, R::bool)?,
    })
}

fn get_build(r: &mut R) -> Result<Build, String> {
    let (height, leg, arm, step_up, step_down, mass, fat) = (r.i64()?, r.i64()?, r.i64()?, r.i64()?, r.i64()?, r.i64()?, r.i64()?);
    let who = match r.tag("who", 2)? { 0 => Who::Reference, 1 => Who::Woman { age: r.u8()? }, _ => Who::Man { age: r.u8()? } };
    let plan = match r.tag("plan", 2)? {
        0 => Plan::Biped,
        2 => Plan::Bird(Wing {
            length: r.i64()?, span: r.i64()?, hop: r.i64()?, hop_duty: r.i64()?, cruise: r.i64()?, flap_mhz: r.i64()?,
            flap_ticks: r.u32()?, bound_ticks: r.u32()?, bmr_mw: r.i64()?, flight_x: r.i64()?,
        }),
        _ => {
            let (body, half_width) = (r.i64()?, r.i64()?);
            let n = r.u8()?;
            if !(1..=4).contains(&n) { return Err(format!("fv-body save: gait ladder of {n} rungs (1 to 4)")) }
            let mut rungs = [Rung::NONE; 4];
            for g in rungs.iter_mut() { *g = Rung { kind: GAITS[r.tag("gait", 8)? as usize], fr: r.i64()?, duty: r.i64s()? } }
            Plan::Quadruped(Quad { body, half_width, ladder: Ladder { n, rungs }, fore_share: r.i64()?, max_hz: r.i64()? })
        }
    };
    Ok(Build { height, leg, arm, step_up, step_down, mass, fat, plan, who })
}

fn get_landing(r: &mut R) -> Result<Landing, String> {
    Ok(Landing { tick: r.u64()?, until: r.u64()?, cell: r.i64s()?, wall: r.since(b'W', false, R::bool)?, force: r.i64()?, foot: r.i64()?, speed: r.i64()?, way: r.i64()?, ground: r.i64()? })
}

fn get_plant(r: &mut R) -> Result<Plant, String> { Ok(Plant { cell: r.i64s()?, at: r.i64s()? }) }

fn get_held(r: &mut R) -> Result<Held, String> {
    Ok(Held { substance: r.u8()?, solid: r.i64s()?, water: r.i64()?, energy: r.i128()? })
}

/// `fv-wounds` has its own layout, with its version.
fn get_wounds(r: &mut R) -> Result<fv_wounds::Wounds, String> {
    let n = r.len()?;
    let mut v = Vec::with_capacity(n.min(1 << 12));
    for _ in 0..n { v.push(r.u8()?) }
    fv_wounds::Wounds::from_bytes(&v).ok_or_else(|| "fv-body save: bad wounds".into())
}

fn get_mode(r: &mut R) -> Result<Mode, String> {
    Ok(match r.tag("mode", 14)? {
        0 => Mode::Stand,
        1 => Mode::Walk { goal: r.i64s()?, speed: r.i64()? },
        2 => Mode::Fall { from_z: r.i64()? },
        3 => Mode::Lie { ticks: r.u32()? },
        4 => Mode::Climb(get_climbing(r)?),
        5 => Mode::Joint(get_joint(r)?),
        6 => Mode::Eat(get_eating(r)?),
        7 => Mode::Take(get_taking(r)?),
        8 => Mode::Posture(Posing { posture: get_posture(r)?, t: r.u32()?, under: [r.opt(|r| r.i64s())?, r.opt(|r| r.i64s())?, r.opt(|r| r.i64s())?] }),
        13 => Mode::Drink(Drinking {
            cell: r.i64s()?, want: r.i64()?, mass: r.i64()?, t: r.u32()?, down: r.u32()?,
            stage: match r.tag("drink stage", 2)? { 0 => DStage::Down, 1 => DStage::Drink, _ => DStage::Up },
        }),
        14 => Mode::Graze(Grazing {
            cell: r.i64s()?, want: r.i64()?, dry: r.i64()?, mass: r.i64()?, energy: r.i64()?, t: r.u32()?,
            stage: match r.tag("graze stage", 2)? { 0 => DStage::Down, 1 => DStage::Drink, _ => DStage::Up },
        }),
        12 => {
            let (t, still) = (r.u32()?, r.u32()?);
            let mut three = [[[0i64; 3]; JOINTS]; 3];
            for v in three.iter_mut() { for p in v.iter_mut() { *p = r.i64s()? } }
            let [at, was, from] = three;
            Mode::Collapse(Collapse { t, still, at, was, from })
        }
        11 => Mode::Rest(Resting {
            posture: get_posture(r)?,
            from: r.opt(get_posture)?,
            stage: match r.tag("rest stage", 2)? { 0 => RStage::Settle, 1 => RStage::Hold, _ => RStage::Rise },
            t: r.u32()?,
            n: r.u32()?,
            low0: r.i64()?,
            low: r.i64()?,
            under: [r.opt(|r| r.i64s())?, r.opt(|r| r.i64s())?, r.opt(|r| r.i64s())?, r.opt(|r| r.i64s())?],
            then: match r.tag("rest then", 1)? { 0 => Then::Stand, _ => Then::Walk { goal: r.i64s()?, speed: r.i64()? } },
            take: r.opt(get_taking)?,
            up_after: r.bool()?,
        }),
        10 => Mode::Fly(Flying {
            goal: r.i64s()?,
            stage: match r.tag("flight stage", 3)? { 0 => FStage::Crouch, 1 => FStage::Push, 2 => FStage::Air, _ => FStage::Land },
            t: r.u32()?, bound: r.bool()?, from_z: r.i64()?,
        }),
        _ => Mode::Pounce(Pouncing {
            target: r.i64s()?,
            stage: match r.tag("pounce stage", 2)? { 0 => PStage::Crouch, 1 => PStage::Flight, _ => PStage::Land },
            t: r.u32()?, n: r.u32()?, from_z: r.i64()?,
        }),
    })
}

fn get_posture(r: &mut R) -> Result<Posture, String> { Ok(POSTURES[r.tag("posture", 8)? as usize]) }

fn get_hold(r: &mut R) -> Result<Hold, String> {
    Ok(Hold { cell: r.i64s()?, face: r.u8()?, at: r.i64s()?, desc: r.u8()? })
}

/// A grip's muscle shares: each 0 to 1 ([`GRIP_ONE`]), the two no more.
fn get_grip(r: &mut R) -> Result<Grip, String> {
    let g = Grip { ma: r.i64()?, mf: r.i64()? };
    let one = 0..=GRIP_ONE;
    if !one.contains(&g.ma) || !one.contains(&g.mf) || g.ma + g.mf > GRIP_ONE { return Err(format!("fv-body save: a grip of {g:?}")) }
    Ok(g)
}

/// A move's three parts, ticks: no more than an hour each, so sums of them
/// can't overflow.
fn get_dur(r: &mut R) -> Result<[u32; 3], String> {
    let d = [r.u32()?, r.u32()?, r.u32()?];
    if d.iter().any(|&v| v > 72_000) { return Err(format!("fv-body save: a move of {d:?} ticks")) }
    Ok(d)
}

fn get_phase(r: &mut R) -> Result<Phase, String> {
    Ok(match r.tag("climb phase", 3)? {
        0 => Phase::Idle { wait: r.u32()? },
        1 => Phase::Move {
            limb: r.index("limb", 4)?,
            from: r.opt(get_hold)?,
            to: get_hold(r)?,
            t: r.u32()?,
            dur: get_dur(r)?,
            start: r.i64s()?,
            mid: r.i64s()?,
            z1: r.i64()?,
        },
        2 => Phase::Mantle { t: r.u32()?, start: r.i64s()?, end: r.i64s()? },
        _ => Phase::Search(Search {
            t: r.u32()?,
            stage: r.tag("search stage", 3)?,
            order: {
                let o = [r.tag("limb", 3)?, r.tag("limb", 3)?, r.tag("limb", 3)?, r.tag("limb", 3)?];
                if (0..4).any(|l| !o.contains(&l)) { return Err(format!("fv-body save: search order {o:?} isn't each limb once")) }
                o
            },
            at: At { limb: r.tag("search limb", 8)?, place: r.i64s()?, holds: r.opt(|r| { let n = r.len()?; let mut v = Vec::with_capacity(n.min(1 << 12)); for _ in 0..n { v.push(get_hold(r)?) } Ok(v) })? },
            ways: {
                let n = r.len()?;
                let mut v = Vec::with_capacity(n.min(1 << 12));
                for _ in 0..n {
                    v.push(Way { strain: r.i64()?, limb: r.index("limb", 4)?, to: get_hold(r)?, dur: get_dur(r)?, mid: r.i64s()?, z1: r.i64()? })
                }
                v
            },
            judged: r.u32()?,
        }),
    })
}

fn get_cell_faces(r: &mut R) -> Result<Vec<([i64; 3], u8)>, String> {
    let n = r.len()?;
    let mut v = Vec::with_capacity(n.min(1 << 16));
    for _ in 0..n { v.push((r.i64s()?, r.u8()?)) }
    Ok(v)
}

fn get_climbing(r: &mut R) -> Result<Climbing, String> {
    Ok(Climbing {
        goal: r.i64s()?,
        into: r.i64s()?,
        limbs: [r.opt(get_hold)?, r.opt(get_hold)?, r.opt(get_hold)?, r.opt(get_hold)?],
        phase: get_phase(r)?,
        grip: [get_grip(r)?, get_grip(r)?],
        load: r.i64s()?,
        hand_force: r.i64s()?,
        floor_z: r.i64()?,
        stuck: r.bool()?,
        broken: get_cell_faces(r)?,
        rem_up: r.i128()?,
        rem_down: r.i128()?,
        best_z: r.i64()?,
        tabu: get_cell_faces(r)?,
        last: r.opt(|r| r.index("last limb", 4))?,
        felt: get_cell_faces(r)?,
    })
}

fn get_joint(r: &mut R) -> Result<Joint, String> {
    Ok(Joint {
        partner: r.u64()?,
        start: r.u64()?,
        role: match r.tag("joint role", 2)? { 0 => Role::Hug, 1 => Role::Carrier, _ => Role::Carried },
        anchor: r.i64s()?,
        t: r.u32()?,
        stage: match r.tag("carry stage", 2)? { 0 => Stage::Lift, 1 => Stage::Hold, _ => Stage::Lower },
        goal: r.opt(|r| r.i64s())?,
        speed: r.i64()?,
        rise: r.i64()?,
        from: r.i64s()?,
    })
}

fn get_eating(r: &mut R) -> Result<Eating, String> {
    Ok(Eating {
        hand: r.index("eating hand", 2)?,
        tick: r.u32()?,
        bites: r.u32()?,
        mass: r.i64()?,
        energy: r.i64()?,
        mouth_mass: r.i64()?,
        mouth: r.i128()?,
        mouth_dry: r.i64()?,
        chew: r.u32()?,
    })
}

fn get_taking(r: &mut R) -> Result<Taking, String> {
    Ok(Taking {
        cell: r.i64s()?,
        hand: r.index("taking hand", 2)?,
        tick: r.u32()?,
        reach: r.u32()?,
        back: r.u32()?,
        from: r.i64s()?,
        took: r.i64()?,
    })
}

fn get_act(r: &mut R) -> Result<Act, String> {
    Ok(match r.tag("act", 13)? {
        0 => Act::Stand,
        1 => Act::WalkTo { goal: r.i64s()?, speed: r.i64()? },
        2 => Act::ClimbTo { goal: r.i64s()? },
        3 => Act::LetGo,
        4 => Act::Hug { partner: r.u64()? },
        5 => Act::Carry { partner: r.u64()? },
        6 => Act::Eat { hand: r.index("hand", 2)? },
        7 => Act::Take { cell: r.i64s()?, hand: r.index("hand", 2)? },
        8 => Act::Drink { cell: r.i64s()?, mass: r.i64()? },
        9 => Act::Relieve,
        10 => Act::Posture(get_posture(r)?),
        11 => Act::Pounce { target: r.i64s()? },
        12 => Act::FlyTo { goal: r.i64s()? },
        _ => Act::Graze { cell: r.i64s()?, dry: r.i64()? },
    })
}

fn get_outcome(r: &mut R) -> Result<Outcome, String> {
    Ok(match r.tag("outcome", 22)? {
        0 => Outcome::Arrived,
        1 => Outcome::Stopped,
        2 => Outcome::Interrupted,
        3 => Outcome::Exhausted,
        4 => Outcome::SetDown,
        5 => Outcome::Blocked,
        6 => Outcome::Slipped { caught: r.bool()? },
        7 => Outcome::Fell { drop: r.i64()?, speed: r.i64()?, harm: r.u32()? },
        8 => Outcome::Up,
        9 => Outcome::Climbed,
        10 => Outcome::Hugged,
        11 => Outcome::Ate { mass: r.i64()?, energy: r.i64()? },
        12 => Outcome::Took { mass: r.i64()? },
        13 => Outcome::Lifted { mass: r.i64()? },
        14 => Outcome::Refused,
        15 => Outcome::Posed(get_posture(r)?),
        16 => Outcome::Pounced { hit: r.bool()?, miss: r.i64()? },
        17 => Outcome::Landed { miss: r.i64()? },
        18 => Outcome::Collapsed,
        19 => Outcome::Drank { mass: r.i64()? },
        20 => Outcome::Relieved { mass: r.i64()? },
        21 => Outcome::Down,
        _ => Outcome::Tripped { fell: r.bool()? },
    })
}

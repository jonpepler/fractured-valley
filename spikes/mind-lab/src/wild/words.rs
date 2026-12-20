//! **Place words learned by being shown** (`words2`; `research/mind-lab/place-words.md` in the
//! store; the sketch: `place-words-sketch.md`). It closes the audit's path 7, the last way a mind
//! "just knew" a place: a newborn no longer starts with its village's landmark words.
//!
//! - **The newborn** (`sim::found` with `Over`): its word list holds the hut (`CAMP`, where it is
//!   born) and, with `larder`, the hut's larder (`BUSH0`, at the hut) only. No stream, spring, rock
//!   or tree word, and no bush words: plants reach a child by sight and by `teach`.
//! - **The showing** (a world-side practice of the mother, like `teach`): a mother with her child of
//!   1–6 years awake in talking distance, says the word of a landmark she knows by word
//!   (`Say::Name`), pointing at it, while it is in her view and close (`SHOW_S`). The thing is the one
//!   she calls by the word: the founding's, or the one she was shown. Each word to each child at
//!   most once in `SHOW_GAP_DAYS`.
//! - **The hearing** (the child's mind): the child doesn't know what the word picks out. It follows
//!   the point: from where it sees the speaker, along her bearing, as far as she looks, to a spot;
//!   it takes the thing in its own view nearest that spot (within `SPOT_S`). That can be the wrong
//!   thing (a bush by the water). Binding adds the word to its people layer's word list
//!   (`Person::lex`) at its own place for that thing; nothing else is copied. A word it already
//!   holds isn't moved (no cross-situational correction yet: a showing at another spot is counted).
//!
//! `Say::Name`'s second field is the world handle of the thing the mother meant. The child's
//! hearing doesn't read it; it is there only to count wrong bindings (a measure). The third and
//! fourth are the bearing she points along and how far she looks (felt seconds), which the child
//! sees.
//!
//! Everything is an integer. The state is `MentalExt12`, empty (and hashing nothing) in other modes.

use super::bridge::{cell, Villager, NO_KIND};
use super::fixed::{along, bearing, dist};
use super::forage::{today, TALK_S};
use super::sense::*;
use crate::people::talk::Say;
use crate::store::Store;
use crate::people::world::{OAK, PLACE_RADIUS, ROCK, SPRING, STREAM};

/// The landmark words a mother shows.
pub const SHOWN_WORDS: [u32; 4] = [STREAM, SPRING, ROCK, OAK];
/// A landmark is shown only while it is this close to the mother (felt seconds).
pub const SHOW_S: u32 = 60;
/// A child is shown words from this felt age (days), until `SHOW_TO`.
pub const SHOW_FROM: i32 = 365;
pub const SHOW_TO: i32 = 7 * 365;
/// The same word to the same child at most once in this many felt days.
pub const SHOW_GAP_DAYS: u16 = 3;
/// The child takes the thing in its view nearest the spot pointed at, if it is within this many felt
/// seconds of the spot, or half the spot's distance from the speaker.
pub const SPOT_S: i64 = 20;
/// Measures (`MentalExt12::ev`, drained by the run each tick; never read by a mind): words shown,
/// heard, bound (a new word), bound to another thing than the one meant, heard and already held,
/// of those held at a place away from the thing nearest the speaker now, heard with nothing in
/// view to bind to.
pub const W_SHOWN: usize = 0;
pub const W_HEARD: usize = 1;
pub const W_BOUND: usize = 2;
pub const W_WRONG: usize = 3;
pub const W_HAD: usize = 4;
pub const W_ELSEWHERE: usize = 5;
pub const W_NONE: usize = 6;
pub const NW: usize = 7;
pub const W_NAMES: [&str; NW] = ["shown", "heard", "bound", "bound wrong", "already held", "held elsewhere", "nothing in view"];

fn d2(a: (i32, i32), b: (i32, i32)) -> i64 { let (x, y) = ((a.0 - b.0) as i64, (a.1 - b.1) as i64); x * x + y * y }

/// The child's hearing: a word said to me, bound to the thing in my view nearest the speaker.
pub fn sense(v: &mut Villager, f: &Feed) {
    let day = today(v);
    for e in &f.events {
        let Sensed::Heard { at, words: Some(Say::Name(wd, meant, pt, pd)), to_me: true, voice, .. } = e else { continue };
        let (wd, meant, pt, pd) = (*wd, *meant, *pt as i32, *pd);
        v.ext12.ev[W_HEARD] += 1;
        let m = &v.mental;
        // Where the speaker stands: as I see them, or where the voice came from.
        let sp = m.known.iter().find(|k| k.view && k.look.stuff == Stuff::Skin && k.look.face == *voice).map(|k| (k.x, k.y))
            .unwrap_or_else(|| { let (dx, dy) = super::bridge::offset(*at); (m.me.0 + dx, m.me.1 + dy) });
        // The spot she points at: along her point, as far as she looks; the thing in my view nearest it.
        let (dx, dy) = along(pt, pd as i64);
        let spot = (sp.0 + dx, sp.1 + dy);
        let Some((dd, k)) = m.known.iter().filter(|k| k.view && k.fixed && k.kind != NO_KIND && k.look.stuff != Stuff::Skin).map(|k| (dist(k.x - spot.0, k.y - spot.1), k)).min_by_key(|x| (x.0, x.1.h)) else { v.ext12.ev[W_NONE] += 1; continue };
        if dd > SPOT_S.max(pd as i64 / 2) { v.ext12.ev[W_NONE] += 1; continue; }
        let (h, c) = (k.h.0, (cell(k.x), cell(k.y)));
        if let Some(pn) = v.p.lex_place(wd) {
            v.ext12.ev[W_HAD] += 1;
            let at = v.p.m.store.anchor(pn).unwrap().xy();
            if d2(at, c) > (PLACE_RADIUS as i64).pow(2) { v.ext12.ev[W_ELSEWHERE] += 1; }
            continue;
        }
        let pm = &mut v.p.m;
        let pi = match pm.place_index_at(c.0, c.1) { Some(pi) => pi, None => pm.add_place(&format!("landmark {wd} (shown)"), c.0, c.1, None) };
        let pn = pm.place_nodes[pi];
        v.p.lex.push((wd, pn));
        v.p.sync_named();
        v.ext12.learned.push((wd, h, day));
        v.ext12.ev[W_BOUND] += 1;
        if h != meant { v.ext12.ev[W_WRONG] += 1; }
    }
}

/// `words3`: a word's tally holds at most this many candidate things, each counted to at most
/// `TALLY_CAP` (then the word's counts are halved, so later showings still count).
pub const TALLY_N: usize = 3;
pub const TALLY_CAP: u8 = 15;
/// `words3`'s measures (`MentalExt13::ev`, drained by the run each tick; never read by a mind):
/// showings heard, matched at a thing's point, matched on the stretch between two pieces of one
/// extended landmark, a count added to a candidate already tallied, a new candidate (replacing the
/// weakest when the tally is full), a word bound for the first time, a word moved to the thing that
/// now leads its tally, heard with nothing in view near the spot.
pub const X_HEARD: usize = 0;
pub const X_POINT: usize = 1;
pub const X_EXTENT: usize = 2;
pub const X_AGAIN: usize = 3;
pub const X_NEW: usize = 4;
pub const X_BOUND: usize = 5;
pub const X_MOVED: usize = 6;
pub const X_NONE: usize = 7;
/// ... and, read from the utterance's measure field as `W_WRONG` is: words moved onto the thing the
/// speaker meant, and moved off it.
pub const X_MOVED_ON: usize = 8;
pub const X_MOVED_OFF: usize = 9;
pub const NX: usize = 10;
pub const X_NAMES: [&str; NX] = ["heard", "matched at a point", "matched on an extent", "tallied again", "new candidate", "bound", "moved", "nothing in view", "moved onto the meant thing", "moved off the meant thing"];

/// `words3`: which extended landmark a look belongs to, if any: a lake's or river's water, a wood
/// stand, a ridge's rock. (Springs, wells, stores and single trees are points.)
pub fn extent_class(l: &Look) -> Option<u8> {
    match l.stuff { Stuff::Water if l.size >= 4 => Some(0), Stuff::Wood | Stuff::Ash if l.size >= 5 => Some(1), Stuff::Stone if l.size >= 3 => Some(2), _ => None }
}

/// `words3`: keep the fixed things in my view and where I see them now (felt from me), from the
/// feed's changes. Sleep empties the view.
pub fn see(v: &mut Villager, f: &Feed) {
    let view = &mut v.ext13.view;
    for e in &f.events {
        match e {
            Sensed::Appeared { h, at, look } => {
                if !super::bridge::fixed(look) { continue; }
                match view.binary_search_by_key(h, |x| x.0) { Ok(k) => view[k].1 = *at, Err(k) => view.insert(k, (*h, *at)) }
            }
            Sensed::Moved { h, at } => { if let Ok(k) = view.binary_search_by_key(h, |x| x.0) { view[k].1 = *at; } }
            Sensed::Gone { h } => { if let Ok(k) = view.binary_search_by_key(h, |x| x.0) { view.remove(k); } }
            _ => {}
        }
    }
}

/// The distance from `p` to the segment `a`–`b` (felt seconds, integer).
fn to_seg(p: (i64, i64), a: (i64, i64), b: (i64, i64)) -> i64 {
    let (vx, vy) = (b.0 - a.0, b.1 - a.1);
    let l2 = vx * vx + vy * vy;
    if l2 == 0 { return dist(p.0 - a.0, p.1 - a.1); }
    let t = (((p.0 - a.0) * vx + (p.1 - a.1) * vy) * 1024 / l2).clamp(0, 1024);
    dist(p.0 - a.0 - vx * t / 1024, p.1 - a.1 - vy * t / 1024)
}

/// `words3`, the child's hearing: the word is tallied against the thing in my view that the point
/// lands on, and held at the thing that recurs.
/// - **In my view, not on my map.** The speaker is where I hear her now (`at`), and things are
///   where I see them now (`MentalExt13::view`). Under `words2` both came from my map: a person
///   walking with me keeps the place my map last gave her, and a thing seen long ago keeps the
///   place my map gave it then, so the point often landed far from both.
/// - **Extended landmarks by their extent.** The water of a lake or river, a wood stand and a
///   ridge's rock are seen as pieces; each piece is joined to the nearest piece of the same kind in
///   my view, and a spot on the stretch between them matches the pair. The piece counted is one the
///   word already has in its tally, or else the piece nearer the spot.
/// - **Correction over showings** (cross-situational learning: Smith and Yu 2008). Each showing
///   adds one to its thing's count in the word's tally (`TALLY_N` candidates; a new one replaces
///   the weakest that isn't the bound one). An unheld word is bound to the thing that leads; a word
///   learned by showing is moved when another thing's count passes the bound thing's. Founding
///   words aren't moved.
pub fn sense3(v: &mut Villager, f: &Feed) {
    let day = today(v);
    for e in &f.events {
        let Sensed::Heard { at, words: Some(Say::Name(wd, meant, pt, pd)), to_me: true, .. } = e else { continue };
        let (wd, meant, pt, pd) = (*wd, *meant, *pt as i32, *pd);
        v.ext12.ev[W_HEARD] += 1;
        v.ext13.ev[X_HEARD] += 1;
        // Where the speaker is, and the spot she points at, from me now.
        let sp = super::bridge::offset(*at);
        let (dx, dy) = along(pt, pd as i64);
        let spot = (sp.0 + dx, sp.1 + dy);
        // The things in my view (known, fixed, of a kind), where I see them.
        let m = &v.mental;
        let seen: Vec<(u64, (i64, i64), Option<u8>)> = v.ext13.view.iter().filter_map(|&(h, ft)| {
            let k = &m.known[m.find(h)?];
            if !k.fixed || k.kind == NO_KIND || k.look.stuff == Stuff::Skin { return None; }
            Some((h.0, super::bridge::offset(ft), extent_class(&k.look)))
        }).collect();
        // The match: the nearest thing's point, or the nearest stretch between two pieces of one
        // extended landmark (each piece to its nearest like piece).
        let mut best: Option<(i64, u64, Option<u64>)> = None;
        for (q, &(h, p, cls)) in seen.iter().enumerate() {
            let d = dist(p.0 - spot.0, p.1 - spot.1);
            if best.is_none_or(|b| (d, h) < (b.0, b.1)) { best = Some((d, h, None)); }
            let Some(c) = cls else { continue };
            let Some((_, o)) = seen.iter().enumerate().filter(|&(r, x)| r != q && x.2 == Some(c)).map(|(_, x)| (dist(x.1 .0 - p.0, x.1 .1 - p.1), x)).min_by_key(|x| (x.0, x.1 .0)) else { continue };
            let ds = to_seg(spot, p, o.1);
            // (The stretch is counted from its nearer piece; a tie keeps the point.)
            let near_me = dist(p.0 - spot.0, p.1 - spot.1) <= dist(o.1 .0 - spot.0, o.1 .1 - spot.1);
            if near_me && best.is_none_or(|b| (ds, h) < (b.0, b.1)) { best = Some((ds, h, Some(o.0))); }
        }
        let Some((dd, h, other)) = best else { v.ext12.ev[W_NONE] += 1; v.ext13.ev[X_NONE] += 1; continue };
        if dd > SPOT_S.max(pd as i64 / 2) { v.ext12.ev[W_NONE] += 1; v.ext13.ev[X_NONE] += 1; continue; }
        v.ext13.ev[if other.is_some() { X_EXTENT } else { X_POINT }] += 1;
        // A founding word I hold isn't tallied or moved.
        let held = v.p.lex_place(wd);
        let bound = v.ext12.learned.iter().find(|l| l.0 == wd).map(|l| l.1);
        if let Some(pn) = held { v.ext12.ev[W_HAD] += 1; if let Some(k) = m_find(v, h) { let at = v.p.m.store.anchor(pn).unwrap().xy(); let kk = &v.mental.known[k]; if d2(at, (cell(kk.x), cell(kk.y))) > (PLACE_RADIUS as i64).pow(2) { v.ext12.ev[W_ELSEWHERE] += 1; } } }
        if held.is_some() && bound.is_none() { continue; }
        // The tally: a piece of this extent already counted for the word takes the count.
        let x13 = &mut v.ext13;
        let hit = x13.tally.iter().position(|t| t.0 == wd && (t.1 == h || Some(t.1) == other));
        match hit {
            Some(q) => { x13.ev[X_AGAIN] += 1; x13.tally[q].2 = x13.tally[q].2.saturating_add(1); if x13.tally[q].2 >= TALLY_CAP { for t in x13.tally.iter_mut().filter(|t| t.0 == wd) { t.2 /= 2; } } }
            None => {
                x13.ev[X_NEW] += 1;
                let mine: Vec<usize> = (0..x13.tally.len()).filter(|&q| x13.tally[q].0 == wd).collect();
                if mine.len() >= TALLY_N {
                    // The weakest candidate that isn't the bound thing (ties: the later one).
                    if let Some(&q) = mine.iter().filter(|&&q| Some(x13.tally[q].1) != bound).min_by_key(|&&q| (x13.tally[q].2, std::cmp::Reverse(q))) { x13.tally.remove(q); }
                }
                x13.tally.push((wd, h, 1));
            }
        }
        // The leader (ties: the bound thing, then the earlier candidate).
        let mut lead: Option<(u64, u8)> = None;
        for t in x13.tally.iter().filter(|t| t.0 == wd) {
            if lead.is_none_or(|l| t.2 > l.1 || (t.2 == l.1 && Some(t.1) == bound && Some(l.0) != bound)) { lead = Some((t.1, t.2)); }
        }
        let Some((lh, lc)) = lead else { continue };
        match bound {
            Some(b) => {
                // A word learned by showing moves to the thing that now leads its tally.
                let bc = v.ext13.tally.iter().find(|t| t.0 == wd && t.1 == b).map_or(0, |t| t.2);
                if lh == b || lc <= bc { continue; }
                let Some(pn2) = place_for(v, lh, wd) else { continue };
                if let Some(l) = v.p.lex.iter_mut().find(|l| l.0 == wd) { l.1 = pn2; }
                v.p.sync_named();
                if let Some(l) = v.ext12.learned.iter_mut().find(|l| l.0 == wd) { l.1 = lh; l.2 = day; }
                v.ext13.ev[X_MOVED] += 1;
                if lh == meant { v.ext13.ev[X_MOVED_ON] += 1; }
                if b == meant { v.ext13.ev[X_MOVED_OFF] += 1; }
            }
            None => {
                let Some(pn) = place_for(v, lh, wd) else { continue };
                v.p.lex.push((wd, pn));
                v.p.sync_named();
                v.ext12.learned.push((wd, lh, day));
                v.ext12.ev[W_BOUND] += 1;
                v.ext13.ev[X_BOUND] += 1;
                if lh != meant { v.ext12.ev[W_WRONG] += 1; }
            }
        }
    }
}
fn m_find(v: &Villager, h: u64) -> Option<usize> { super::forage::find_known(v, h) }
/// `words3`: my people-layer place for a thing I know (made if new), to hold a word at.
fn place_for(v: &mut Villager, h: u64, wd: u32) -> Option<u32> {
    let k = m_find(v, h)?;
    let c = (cell(v.mental.known[k].x), cell(v.mental.known[k].y));
    let pm = &mut v.p.m;
    let pi = match pm.place_index_at(c.0, c.1) { Some(pi) => pi, None => pm.add_place(&format!("landmark {wd} (shown)"), c.0, c.1, None) };
    Some(pm.place_nodes[pi])
}

/// The mother's showing, with nothing else to say: a landmark she knows by word, in her view and
/// close, named to her child of 1–6 years awake in talking distance.
/// (`words3`: she points where she sees it now, not along her map.)
pub fn act(v: &mut Villager, say: Option<Speech>, three: bool) -> Option<Speech> {
    if say.is_some() || v.ext11.kids.is_empty() { return say; }
    let day = today(v);
    let me_face = v.mental.faces.iter().find(|x| x.1 as usize == v.p.i).map_or(0, |x| x.0);
    let near = |face: u32| v.mental.known.iter().any(|k| k.view && k.look.stuff == Stuff::Skin && k.look.posture != Posture::Lying && k.secs <= TALK_S && k.look.face == face && face != me_face);
    let kids: Vec<u32> = v.ext11.kids.iter().filter(|k| (SHOW_FROM..SHOW_TO).contains(&(day as i32 - k.1)) && near(k.0)).map(|k| k.0).collect();
    if kids.is_empty() { return None; }
    // Landmarks I know by word, in view and close: the thing I call by the word (as my village showed
    // it me at founding, or as I was shown it).
    let mut marks: Vec<(u32, u64, u16, u16)> = vec![];
    for &(wd, _) in &v.p.lex {
        if !SHOWN_WORDS.contains(&wd) || marks.iter().any(|x| x.0 == wd) { continue; }
        let h = v.mental.known.iter().find(|k| k.fixed && k.id == wd).map(|k| k.h.0).or_else(|| v.ext12.learned.iter().find(|l| l.0 == wd).map(|l| l.1));
        let Some(k) = h.and_then(|h| super::forage::find_known(v, h)).map(|k| &v.mental.known[k]) else { continue };
        if !(k.view && k.secs <= SHOW_S) { continue; }
        let seen = if three { v.ext13.view.binary_search_by_key(&k.h, |x| x.0).ok().map(|q| v.ext13.view[q].1) } else { None };
        match seen { Some(ft) => marks.push((wd, k.h.0, ft.bearing, ft.secs as u16)), None => marks.push((wd, k.h.0, bearing(k.x - v.mental.me.0, k.y - v.mental.me.1) as u16, k.secs as u16)) }
    }
    if marks.is_empty() { return None; }
    let x12 = &mut v.ext12;
    x12.shown.retain(|s| s.2 + SHOW_GAP_DAYS > day);
    let pick = kids.iter().find_map(|&face| marks.iter().find(|m| !x12.shown.iter().any(|s| s.0 == face && s.1 == m.0)).map(|m| (face, *m)));
    let (face, (wd, h, b, d)) = pick?;
    x12.shown.push((face, wd, day));
    x12.ev[W_SHOWN] += 1;
    Some(Speech { words: Say::Name(wd, h, b, d), loud: crate::people::sound::voice_db(crate::people::sound::SPEAK) as i16 / 10, to: face })
}

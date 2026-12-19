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

/// The mother's showing, with nothing else to say: a landmark she knows by word, in her view and
/// close, named to her child of 1–6 years awake in talking distance.
pub fn act(v: &mut Villager, say: Option<Speech>) -> Option<Speech> {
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
        if k.view && k.secs <= SHOW_S { marks.push((wd, k.h.0, bearing(k.x - v.mental.me.0, k.y - v.mental.me.1) as u16, k.secs as u16)); }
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

//! **The follow-ups to decision 22.11** ("never 'just know"; `research/mind-lab/forage1.md`,
//! addendum): three paths by which food or game places reached minds with no route are replaced by
//! telling, showing and learning. A layer of the mind side, as `wild::forage` is, that reads only
//! what this mind has sensed, heard and remembered. Each part is off by default.
//!
//! - **`nuttell`** (with `store3`): a villager knows a nut tree's nuts by its own sightings (close
//!   enough to make out nuts, of a leafy tree within `NUT_REACH` of home in its map) and by tellings
//!   at the hut: a villager at the hut tells someone in talking distance of a tree it saw lately
//!   (`Say::TellPlace`, `W_NUTS`: the tree's name, landmarks near it, the nuts seen and how many days
//!   ago). The listener grounds it in its own map, as `forage1`'s tellings are grounded, so a telling
//!   can be misplaced, or out of date. Only what the teller saw itself is told. The store practice's
//!   list (`MentalExt4::told`) is built from this news (seen in the last `TOLD_DAYS` days); the
//!   village's pool, which gave every villager every tree's true place daily, is no longer read.
//!   A told tree the mind hasn't seen is walked to on a bearing, to where it was said to be.
//! - **`herdtell`** (with `hunters`): a hunter who comes of age holds no herd grounds. It asks at
//!   the hut (`Say::AskPlace(W_GROUND)`); a hunter asked answers with one of its grounds in turn
//!   (`W_GROUND`: a spot, by landmarks), grounded in the listener's map. A hunter with fewer than two
//!   grounds also takes a place where it sees the herd as a ground (learned). Founding hunters'
//!   grounds are the founding walk's (`sim::found`).
//! - **`teach`** (with `forage1`): nothing of a mother's map is copied at birth. A mother tells her
//!   child of one of her food places a day, from its third year, when it is near and awake: the
//!   place, landmarks near it, what she got there and in which season band (`W_FOOD`), heard by the
//!   child's forage layer as a telling (`forage::hear_tell_in`). What a child sees with her
//!   (`range9`'s walks to food, someone seen eating) is the forage layer's own.
//!
//! Everything is an integer. The state is `MentalExt11`, empty (and hashing nothing) in other modes.

use super::bridge::{cell, BridgeCfg, Known, NutNews, Villager, CELL, JOB_HUNTER, NO_KIND, ORIGIN, STORE_REACH, TOLD_DAYS};
use super::fixed::dist;
use super::units::{dist_s, FeltSecs};
use super::forage::{self, find_known, today};
use super::sense::*;
use crate::people::talk::{band_dir, FoodTell, PlaceTell, Say};
use crate::people::world::Kind;

/// What a telling is of (`PlaceTell::what`).
pub const W_NUTS: u8 = 1;
pub const W_GROUND: u8 = 2;
pub const W_FOOD: u8 = 3;
/// How a nut tree's news is had (`NutNews::src`).
pub const NUT_OWN: u8 = 0;
pub const NUT_TOLD: u8 = 1;
pub const NUT_CHECKED: u8 = 2;
/// How a herd ground was had (`MentalExt11::gsrc`): the founding walk, seen, told.
pub const G_FOUNDED: u8 = 0;
pub const G_SEEN: u8 = 1;
pub const G_TOLD: u8 = 2;
/// `nuttell`: a leafy tree within this many felt seconds of home is one of my village's nut trees
/// (`store3`'s 5 km, in felt seconds). (The units audit, A1: `STORE_REACH` is already the 5 km in
/// felt seconds, so this is about 6.25 km; it looks as if the 5 000 m of `sim::STORE3_TREES_M` was
/// carried over as felt seconds. Kept as it was: a fix is a mode part of its own.)
pub const NUT_REACH: FeltSecs = STORE_REACH.mul_div(5, 4);
/// At the hut: within this many felt seconds of home.
pub const HOME_S: FeltSecs = FeltSecs(CELL);
/// One telling in this many felt seconds, at most.
pub const TELL_GAP_S: u64 = 600;
/// Tellings given, kept (so the same news isn't told twice to one person).
pub const GIVEN_MAX: usize = 64;
/// `herdtell`: a herd seen this close (felt seconds) to a ground I hold is at that ground.
pub const GROUND_NEAR: FeltSecs = FeltSecs(8 * CELL);
/// `teach`: a child is told from this felt age (days).
pub const TEACH_FROM: i32 = 3 * 365;
/// Measures (`MentalExt11::ev`, drained by the run each tick; never read by a mind): nut news told,
/// heard and grounded, heard and not grounded, a told tree found where it was said, a told tree not
/// there, a told tree with nuts found bare (out of date), own nut sightings; ground asks made,
/// grounds told, heard and grounded, not grounded, learned by sight; places taught, heard.
pub const T_NUT_TOLD: usize = 0;
pub const T_NUT_HEARD: usize = 1;
pub const T_NUT_UNGROUNDED: usize = 2;
pub const T_NUT_RIGHT: usize = 3;
pub const T_NUT_NOT_FOUND: usize = 4;
pub const T_NUT_STALE: usize = 5;
pub const T_NUT_SEEN: usize = 6;
pub const T_G_ASKED: usize = 7;
pub const T_G_TOLD: usize = 8;
pub const T_G_HEARD: usize = 9;
pub const T_G_UNGROUNDED: usize = 10;
pub const T_G_SEEN: usize = 11;
pub const T_TEACH_TOLD: usize = 12;
pub const T_TEACH_HEARD: usize = 13;
pub const NT: usize = 14;
pub const T_NAMES: [&str; NT] = ["nut told", "nut heard", "nut ungrounded", "nut right", "nut not found", "nut stale", "nut seen", "ground asked", "ground told", "ground heard",
    "ground ungrounded", "ground seen", "taught", "taught heard"];

fn home() -> (i64, i64) { (ORIGIN * CELL, ORIGIN * CELL) }
fn at_home(v: &Villager) -> bool { let (h, me) = (home(), v.mental.me); dist_s(me.0 - h.0, me.1 - h.1) <= HOME_S }

/// Take in one feed (after `forage::sense`): my own nut sightings, herds seen, what was asked of me
/// or told me, and told trees checked where they were said to be.
pub fn sense(v: &mut Villager, f: &Feed, cfg: &BridgeCfg) {
    let day = today(v);
    let mut changed = false;
    if cfg.nuttell {
        let h0 = home();
        for e in &f.events {
            let (h, look) = match e { Sensed::Appeared { h, look, .. } | Sensed::Changed { h, look } => (*h, *look), _ => continue };
            let Some(fr) = look.fruit else { continue };
            if look.stuff != Stuff::Leaf || look.size != 3 { continue; }
            let Some(k) = find_known(v, h.0) else { continue };
            let kn = &v.mental.known[k];
            if !kn.fixed || dist_s(kn.x - h0.0, kn.y - h0.1) > NUT_REACH { continue; }
            let (x, y) = (kn.x, kn.y);
            let x11 = &mut v.ext11;
            let n = NutNews { h: h.0, nuts: fr, day, x, y, src: NUT_OWN };
            match x11.nuts.binary_search_by_key(&h.0, |e| e.h) {
                Ok(i) => {
                    let o = &x11.nuts[i];
                    if o.src != NUT_OWN { if o.nuts > 0 && fr == 0 { x11.ev[T_NUT_STALE] += 1; } if o.src == NUT_TOLD { x11.ev[T_NUT_RIGHT] += 1; } }
                    if *o != n { if o.day != day || o.src != NUT_OWN { x11.ev[T_NUT_SEEN] += 1; } x11.nuts[i] = n; changed = true; }
                }
                Err(i) => { x11.nuts.insert(i, n); x11.ev[T_NUT_SEEN] += 1; changed = true; }
            }
        }
    }
    // Asked, or told, to me.
    for e in &f.events {
        let Sensed::Heard { words: Some(w), to_me: true, voice, .. } = e else { continue };
        match w {
            Say::AskPlace(W_GROUND) if cfg.herdtell => { let a = &mut v.ext11.asks; a.retain(|x| x.0 != *voice); a.push((*voice, v.mental.clock)); }
            Say::TellPlace(t) if t.what == W_NUTS && cfg.nuttell => { changed |= hear_nuts(v, t, *voice, day); }
            Say::TellPlace(t) if t.what == W_GROUND && cfg.herdtell => hear_ground(v, t),
            Say::TellPlace(t) if t.what == W_FOOD && cfg.teach && cfg.forage1 => {
                v.ext11.ev[T_TEACH_HEARD] += 1;
                let ft = FoodTell { place: t.place, refs: t.refs.clone(), kj: t.n, via: false };
                forage::hear_tell_in(v, &ft, *voice, (t.band as usize).min(forage::SEASONS - 1));
            }
            _ => {}
        }
    }
    if cfg.nuttell {
        // Told trees: the tree seen where it was said to be, or at the spot and it isn't there.
        let me = v.mental.me;
        let mut i = 0;
        while i < v.ext11.nuts.len() {
            let e = v.ext11.nuts[i].clone();
            if e.src == NUT_TOLD {
                if let Some(k) = find_known(v, e.h) {
                    let kn = &v.mental.known[k];
                    if kn.view { let (x, y) = (kn.x, kn.y); let n = &mut v.ext11.nuts[i]; n.x = x; n.y = y; n.src = NUT_CHECKED; v.ext11.ev[T_NUT_RIGHT] += 1; changed = true; }
                } else if dist(me.0 - e.x, me.1 - e.y) <= CELL / 2 {
                    v.ext11.nuts.remove(i); v.ext11.ev[T_NUT_NOT_FOUND] += 1; changed = true; continue;
                }
            }
            i += 1;
        }
        // The store practice's list: the trees' news of the last `TOLD_DAYS` days.
        if changed || v.ext11.nut_day != day {
            v.ext11.nuts.retain(|e| e.day as u32 + 2 * TOLD_DAYS >= day as u32);
            v.ext11.nut_day = day;
            v.ext4.told = v.ext11.nuts.iter().filter(|e| e.day as u32 + TOLD_DAYS >= day as u32).map(|e| (Handle(e.h), e.nuts, e.x, e.y)).collect();
        }
    }
    if cfg.herdtell && v.mental.ext.job == JOB_HUNTER && v.ext2.grounds.len() < 2 {
        // A herd seen away from my grounds: a ground (learned).
        let seen = v.mental.known.iter().filter(|k| k.view && k.look.stuff == Stuff::Fur && !k.look.fangs).min_by_key(|k| (k.secs, k.h)).map(|k| (k.x, k.y));
        if let Some(at) = seen { if !v.ext2.grounds.iter().any(|g| dist_s(g.0 - at.0, g.1 - at.1) <= GROUND_NEAR) { v.ext2.grounds.push(at); v.ext11.gsrc.push(G_SEEN); v.ext11.ev[T_G_SEEN] += 1; } }
    }
}

/// Nut news heard: grounded in my own map, kept unless I have newer.
fn hear_nuts(v: &mut Villager, t: &PlaceTell, _face: u32, day: u16) -> bool {
    let Some((x, y, tol)) = forage::ground(v, t.place, &t.refs) else { v.ext11.ev[T_NUT_UNGROUNDED] += 1; return false };
    v.ext11.ev[T_NUT_HEARD] += 1;
    let seen = day.saturating_sub(t.age);
    let n = NutNews { h: t.place, nuts: t.n.clamp(0, u16::MAX as i32) as u16, day: seen, x, y, src: if tol == 0 { NUT_CHECKED } else { NUT_TOLD } };
    let x11 = &mut v.ext11;
    match x11.nuts.binary_search_by_key(&t.place, |e| e.h) {
        Ok(i) => { if x11.nuts[i].day < seen { let src = if x11.nuts[i].src == NUT_TOLD { n.src } else { x11.nuts[i].src.max(NUT_CHECKED) }; let (ox, oy) = (x11.nuts[i].x, x11.nuts[i].y); x11.nuts[i] = NutNews { x: if src == NUT_TOLD { x } else { ox }, y: if src == NUT_TOLD { y } else { oy }, src, ..n }; true } else { false } }
        Err(i) => { x11.nuts.insert(i, n); true }
    }
}

/// A herd ground heard: grounded in my map, taken if I hold fewer than two and none near it.
fn hear_ground(v: &mut Villager, t: &PlaceTell) {
    if v.mental.ext.job != JOB_HUNTER || v.ext2.grounds.len() >= 2 { return; }
    let Some((x, y, _)) = forage::ground(v, 0, &t.refs) else { v.ext11.ev[T_G_UNGROUNDED] += 1; return };
    v.ext11.ev[T_G_HEARD] += 1;
    if v.ext2.grounds.iter().any(|g| dist_s(g.0 - x, g.1 - y) <= GROUND_NEAR) { return; }
    v.ext2.grounds.push((x, y)); v.ext11.gsrc.push(G_TOLD);
}

/// Landmarks to describe a spot by: the two I know nearest it (rocks, trees, water, huts), and home.
fn refs_for(v: &Villager, h: u64, at: (i64, i64)) -> Vec<(u64, u8, u8)> {
    let home = v.mental.known.iter().filter(|k| k.fixed && k.look.roof).min_by_key(|k| (dist(k.x - ORIGIN * CELL, k.y - ORIGIN * CELL), k.h)).map(|k| k.h.0);
    let marks = |k: &&Known| k.fixed && k.h.0 != h && k.kind != NO_KIND && (k.kind == Kind::Rock.k() || k.kind == Kind::Oak.k() || k.kind == Kind::Hut.k() || (k.kind == Kind::Water.k() && k.look.size > 0)) && k.look.stuff != Stuff::Leaf;
    let mut lm: Vec<(i64, &Known)> = v.mental.known.iter().filter(marks).map(|k| (dist(k.x - at.0, k.y - at.1), k)).filter(|x| x.0 <= forage::REF_CELLS as i64 * CELL).collect();
    lm.sort_by_key(|x| (x.0, x.1.h));
    lm.truncate(2);
    if let Some(hh) = home { if !lm.iter().any(|x| x.1.h.0 == hh) { if let Some(k) = find_known(v, hh) { lm.push((0, &v.mental.known[k])); } } }
    lm.iter().map(|(_, k)| { let (band, dir) = band_dir(cell(at.0) - cell(k.x), cell(at.1) - cell(k.y)); (k.h.0, dir, band) }).collect()
}

fn speech(words: Say, to: u32) -> Speech { Speech { words, loud: crate::people::sound::voice_db(crate::people::sound::SPEAK) as i16 / 10, to } }

/// After the mind's think and the forage layer: with nothing else to say, answer a ground asked of
/// me, tell my child of a place, tell nut news at the hut, or ask where the herd keeps.
pub fn act(v: &mut Villager, _f: &Feed, say: Option<Speech>, cfg: &BridgeCfg) -> Option<Speech> {
    if say.is_some() { return say; }
    let clock = v.mental.clock;
    if v.ext11.told_at > 0 && clock < v.ext11.told_at + TELL_GAP_S { return None; }
    let me_face = v.mental.faces.iter().find(|x| x.1 as usize == v.p.i).map_or(0, |x| x.0);
    // People awake in talking distance, nearest first.
    let mut near: Vec<(u32, u32)> = v.mental.known.iter().filter(|k| k.view && k.look.stuff == Stuff::Skin && k.look.posture != Posture::Lying && k.secs <= forage::TALK_S && k.look.face != me_face)
        .filter(|k| v.mental.faces.binary_search_by_key(&k.look.face, |x| x.0).is_ok()).map(|k| (k.secs, k.look.face)).collect();
    near.sort_unstable();
    let day = today(v);
    let mut out: Option<Speech> = None;
    // A ground asked of me (answered within an hour, to the one who asked, still near).
    if cfg.herdtell && !v.ext11.asks.is_empty() {
        v.ext11.asks.retain(|a| clock < a.1 + forage::ANSWER_S);
        if let Some(&(face, _)) = v.ext11.asks.first() {
            v.ext11.asks.remove(0);
            let grounds = &v.ext2.grounds;
            if !grounds.is_empty() && near.iter().any(|x| x.1 == face) {
                let g = grounds[v.ext11.gnext as usize % grounds.len()];
                v.ext11.gnext = v.ext11.gnext.wrapping_add(1);
                let refs = refs_for(v, 0, g);
                v.ext11.ev[T_G_TOLD] += 1;
                out = Some(speech(Say::TellPlace(PlaceTell { what: W_GROUND, place: 0, refs, n: 0, age: 0, band: 0 }), face));
            }
        }
    }
    // My child near: one of my places, a day.
    if out.is_none() && cfg.teach && cfg.forage1 && !v.ext11.kids.is_empty() && v.ext11.taught != day {
        v.ext11.kids.retain(|k| day as i32 - k.1 < 16 * 365);
        let kid = v.ext11.kids.iter().position(|k| day as i32 - k.1 >= TEACH_FROM && near.iter().any(|x| x.1 == k.0));
        if let Some(q) = kid {
            let cursor = v.ext11.kids[q].2;
            // My own places worth telling of: the band each gave most in.
            let mine: Vec<(u64, usize, i32)> = v.ext10.patches.iter().filter(|p| p.tol == 0).filter_map(|p| {
                let b = (0..forage::SEASONS).filter(|&b| p.own_n[b] > 0).max_by_key(|&b| (p.own[b], std::cmp::Reverse(b)))?;
                (p.own[b] >= forage::TELL_MIN && find_known(v, p.h.0).is_some()).then_some((p.h.0, b, p.own[b]))
            }).collect();
            if let Some(&(h, b, kj)) = mine.iter().find(|x| x.0 >= cursor).or(mine.first()) {
                let k = find_known(v, h).unwrap();
                let at = (v.mental.known[k].x, v.mental.known[k].y);
                let refs = refs_for(v, h, at);
                let face = v.ext11.kids[q].0;
                v.ext11.kids[q].2 = h + 1; v.ext11.taught = day;
                v.ext11.ev[T_TEACH_TOLD] += 1;
                out = Some(speech(Say::TellPlace(PlaceTell { what: W_FOOD, place: h, refs, n: kj, age: 0, band: b as u8 }), face));
            }
        }
    }
    // At the hut: a tree I saw lately, to someone I haven't told it.
    if out.is_none() && cfg.nuttell && at_home(v) && !near.is_empty() {
        let fresh: Vec<&NutNews> = { let mut x: Vec<&NutNews> = v.ext11.nuts.iter().filter(|e| e.src == NUT_OWN && e.day as u32 + TOLD_DAYS >= day as u32).collect(); x.sort_by_key(|e| (std::cmp::Reverse(e.day), e.h)); x };
        let pick = near.iter().find_map(|&(_, face)| fresh.iter().find(|e| !v.ext11.given.iter().any(|g| g.0 == face && g.1 == e.h && g.2 >= e.day)).map(|e| (face, (*e).clone())));
        if let Some((face, e)) = pick {
            let refs = refs_for(v, e.h, (e.x, e.y));
            let x11 = &mut v.ext11;
            x11.given.push((face, e.h, e.day)); if x11.given.len() > GIVEN_MAX { x11.given.remove(0); }
            x11.ev[T_NUT_TOLD] += 1;
            out = Some(speech(Say::TellPlace(PlaceTell { what: W_NUTS, place: e.h, refs, n: e.nuts as i32, age: day.saturating_sub(e.day), band: 0 }), face));
        }
    }
    // A hunter short of grounds at the hut asks where the herd keeps.
    if out.is_none() && cfg.herdtell && v.mental.ext.job == JOB_HUNTER && v.ext2.grounds.len() < 2 && at_home(v) && (v.ext11.asked == 0 || clock >= v.ext11.asked + forage::ASK_GAP_S) {
        if let Some(&(_, face)) = near.first() {
            v.ext11.asked = clock; v.ext11.ev[T_G_ASKED] += 1;
            out = Some(speech(Say::AskPlace(W_GROUND), face));
        }
    }
    if out.is_some() { v.ext11.told_at = clock; }
    out
}

//! **`forage1`: a hungry mind goes where it expects food** (decision 22.11 in the private store;
//! `research/mind-lab/forage1.md`). A layer of the mind side, as the practices in `bridge` are, that
//! reads only what this mind has sensed, heard and remembered.
//!
//! **Three ways a food place gets into a mind, and only these:**
//! - **Remembered**: its own outcomes at a place: what it ate or gathered there on a visit (`Ate`,
//!   `Got`), finding it empty (fruit seen to be none, or an eat that failed), and fruit it saw there
//!   in the last `SIGHT_DAYS` days. Scored per season band (`Patch::own`).
//! - **Told or seen**: asking is an act (`Say::AskFood` to one person in talking distance); the one
//!   asked answers with the place it expects most of now (`Say::TellFood`), described by the place's
//!   name and landmarks near it, grounded by the listener in its own map, so it can be wrong (put in
//!   the wrong spot) or out of date (empty now). Seeing someone eat at a plant I know counts too.
//!   Each count carries its source (R7 §2.2): own and observed counts are kept apart and weighed
//!   2 : 1, and one source repeating itself isn't counted again.
//! - **Guessed**: from what the mind knows already: a plant it has seen but never tried is guessed
//!   at half what its own places of the same look (leafy bush or leafy tree) and setting (by water
//!   or not) gave it in this season band; with no such places, at `PRIOR_KJ` (a leafy plant is
//!   food: the people layer's belief); stored food (the larder's look) is guessed at half what it
//!   gave in other season bands. A guess is weaker than a memory and the first visit replaces
//!   it; a place found bare is a guess again after `RECHECK_DAYS` unseen, as plants grow back.
//!
//! **The choice.** By day, a mind whose hunger is at least `FORAGE_AT` (and the greater need, or
//! thirst not pressing), whose own act leaves it free (a stay, a walk on a bearing, a wash, or a walk
//! to something that isn't food in sight or water it needs), walks to the place with the most
//! expected food per felt second of walking (`E_CAP` at most, `OVERHEAD_S` added to the walk), and
//! holds to it until it is there, sees it bare, or the walk ends. With nothing known, the mind's
//! own act stands, and it asks someone near. A search for a food plant the mind found missing
//! is foraging's to replace (plants don't move): short of hunger it becomes a stay, hungry a trip;
//! only with nothing to go to does it stand. Searches for what truly moves (water drying up, game)
//! stand.
//!
//! **`forage2`** (net-return foraging, `research/mind-lab/walking-fixes.md`): the same places and
//! beliefs, weighed instead by expected net return per second of the trip there and home
//! (`net_value`): the food expected less the body's walking burn over the walk, over the walk's
//! time and `OVERHEAD_S`; a place whose food doesn't pay for the walk isn't gone to.
//! **`forage3`**: the same, with the walk back to where the mind stands, not on home: the trip
//! there and back (Charnov's travel time), not a central place's.
//!
//! **The season band** is the mind's own: from the length of its days (the light it senses, light
//! to dark) and whether they are getting longer: long and lengthening, long and shortening, short
//! and shortening, short and lengthening (`next_band`, kept from day to day).
//!
//! Everything is an integer. The state is `MentalExt10`, empty (and hashing nothing) in other modes.

use super::bridge::{cell, Known, MentalExt10, Patch, Villager, CELL, DAYLIGHT, HUNT_THIRST, JOB_CHILD, NO_KIND, ORIGIN};
use super::fixed::{bearing, dist};
use super::units::{dist_s, FeltSecs};
use super::sense::*;
use crate::people::talk::{band_dir, FoodTell, Say, BANDS, DIRS};
use crate::people::world::Kind;

/// Season bands (`season`).
pub const SEASONS: usize = 4;
/// Felt hunger (0..1000) at which a mind forages.
pub const FORAGE_AT: i32 = 300;
/// Light (0..1000) at which a day starts or ends, for the day's length.
pub const LIGHT_AT: u16 = 100;
/// A day at least this long (felt minutes, light to dark by `LIGHT_AT`: about 690 at the
/// equinoxes) is a long one.
pub const LONG_DAY_MIN: i32 = 700;
/// Day lengths kept, the latest last.
pub const LENS: usize = 16;
/// Felt seconds added to every trip's walk (looking about, picking), so a near place isn't worth
/// without bound.
pub const OVERHEAD_S: i64 = 600;
/// A forage walk goes at most this far (felt seconds: 2 hours out, about 8 km), or 3 hours when
/// hunger is desperate.
pub const FORAGE_MAX_S: FeltSecs = FeltSecs(2 * 3600);
pub const FORAGE_MAX_DESPERATE_S: FeltSecs = FeltSecs(3 * 3600);
/// Expected food counts for at most this much (kJ: a large meal).
pub const E_CAP: i32 = 6_000;
/// The guess for a leafy plant with nothing better to go on (kJ).
pub const PRIOR_KJ: i32 = 600;
/// Fruit seen on a plant stands for what is there now for this many days.
pub const SIGHT_DAYS: u32 = 2;
/// A place found bare is a guess again after this many days unseen (plants grow back).
pub const RECHECK_DAYS: u32 = 5;
/// A mouthful's worth (kJ) until the mind has eaten.
pub const BITE0: i32 = 300;
/// What a visit is taken to give (kJ) when a mind has no visits of its own to go by.
pub const VISIT0: i32 = 2_000;
/// Asking: at most once in this many felt seconds; within this walk (felt seconds) of the one
/// asked, who must be awake (not lying down).
pub const ASK_GAP_S: u64 = 3 * 3600;
pub const TALK_S: u32 = 90;
/// An ask is answered within this many felt seconds, or not at all.
pub const ANSWER_S: u64 = 3600;
/// A place worth telling of: at least this much expected (kJ).
pub const TELL_MIN: i32 = 500;
/// Landmarks used to describe a place: within this many cells of it.
pub const REF_CELLS: i32 = 25;
/// A plant is "by water" if water I know is within this many felt seconds of it.
pub const WET_S: FeltSecs = FeltSecs(2 * CELL);

/// `forage2`, `forage3`: what a second of walking costs the body (W), as the mind takes it: a
/// belief, hand-copied from the body model's adult walking burn (`world::WALK_BURN_W`; a test
/// checks they agree), as `bridge::SIGHT_DAY` is of seeing. The mind side reads nothing of the world.
pub const WALK_COST_W: i64 = 280;

/// Routes (`Patch` evidence, trips): remembered, told, seen, guessed.
pub const R_OWN: u8 = 1;
pub const R_TOLD: u8 = 2;
pub const R_SEEN: u8 = 3;
pub const R_GUESS: u8 = 4;
/// Measures (`MentalExt10::ev`, drained by the run each tick; never read by a mind): trips started
/// by route (`EV_TRIP + route - 1`), trips that found food by route (`EV_OK + ..`), trips that found
/// none by route (`EV_WRONG + ..`), trips dropped for another act, asks made, answers given, tellings
/// heard and grounded, tellings that couldn't be grounded (no landmark known), told places that were
/// another plant (`EV_MISPLACED`) or no plant at all (`EV_NOT_FOUND`), sightings of someone eating
/// credited, and told places that were the plant named (`EV_TOLD_RIGHT`).
pub const EV_TRIP: usize = 0;
pub const EV_OK: usize = 4;
pub const EV_WRONG: usize = 8;
pub const EV_DROPPED: usize = 12;
pub const EV_ASKED: usize = 13;
pub const EV_ANSWERED: usize = 14;
pub const EV_HEARD: usize = 15;
pub const EV_UNGROUNDED: usize = 16;
pub const EV_MISPLACED: usize = 17;
pub const EV_NOT_FOUND: usize = 18;
pub const EV_SEEN_EAT: usize = 19;
pub const EV_TOLD_RIGHT: usize = 20;
pub const NEV: usize = 21;
pub const EV_NAMES: [&str; NEV] = ["trip own", "trip told", "trip seen", "trip guess", "ok own", "ok told", "ok seen", "ok guess", "wrong own", "wrong told", "wrong seen", "wrong guess",
    "dropped", "asked", "answered", "heard", "ungrounded", "misplaced", "not found", "seen eat", "told right"];

/// `step_with`'s `social` bit: that body ate this tick (`bridge::SOC_ATE`).
const SOC_ATE: u8 = super::bridge::SOC_ATE;

/// The felt day (1-based, so 0 means never).
pub fn today(v: &Villager) -> u16 { (v.mental.clock / 86_400) as u16 + 1 }

/// This mind's season band (0 long and lengthening, 1 long and shortening, 2 short and shortening,
/// 3 short and lengthening), from the day lengths it has felt.
pub fn season(x: &MentalExt10) -> usize { x.band as usize }
/// The season band after another day, from the day lengths felt (the latest last) and the band
/// before: the mean of the last 4 days against `LONG_DAY_MIN`, and against the mean of the first 4
/// of the last `LENS` for the trend. Each half of the band changes only past a margin
/// (`BAND_MARGIN_MIN`), so the days' noise near a solstice or an equinox doesn't flip it to and fro.
pub fn next_band(lens: &[u16], prev: u8) -> u8 {
    let n = lens.len();
    if n == 0 { return prev; }
    let mean = |a: usize, b: usize| -> i32 { let s = &lens[a..b]; s.iter().map(|&v| v as i32).sum::<i32>() / s.len().max(1) as i32 };
    let k = n.min(4);
    let now = mean(n - k, n);
    let (was_long, was_longer) = (prev <= 1, prev == 0 || prev == 3);
    let long = if now >= LONG_DAY_MIN + BAND_MARGIN_MIN { true } else if now < LONG_DAY_MIN - BAND_MARGIN_MIN { false } else { was_long };
    let longer = if n < 8 { was_longer } else { let d = now - mean(0, k); if d >= BAND_MARGIN_MIN { true } else if d <= -BAND_MARGIN_MIN { false } else { was_longer } };
    match (long, longer) { (true, true) => 0, (true, false) => 1, (false, false) => 2, (false, true) => 3 }
}
/// `next_band`'s margin (felt minutes).
pub const BAND_MARGIN_MIN: i32 = 6;

/// Is this a leafy plant (a bush, a leafy tree, or the stored food that looks like one)?
pub fn leafy(k: &Known) -> bool { k.fixed && k.look.stuff == Stuff::Leaf }
/// A plant's look class for guessing: 1 a bush (size 2), 2 a leafy tree (size 3); 0 none (stored
/// food, or not seen as a plant).
fn look_class(k: &Known) -> u8 { if !leafy(k) { 0 } else { match k.look.size { 2 => 1, 3 => 2, _ => 0 } } }
/// Water a plant may grow by: water I know that isn't a jar (a store).
fn water_spots(v: &Villager) -> Vec<(i64, i64)> {
    v.mental.known.iter().filter(|k| k.fixed && (k.kind == Kind::Water.k() || k.look.stuff == Stuff::Water) && k.look.size > 0).map(|k| (k.x, k.y)).collect()
}
/// A plant's class for guessing: look class × by water (0: none).
fn class_of(k: &Known, wet: &[(i64, i64)]) -> u8 {
    let c = look_class(k);
    if c == 0 { return 0; }
    let by = wet.iter().any(|w| dist_s(w.0 - k.x, w.1 - k.y) <= WET_S);
    c * 2 - 1 + by as u8
}

pub fn find_known(v: &Villager, h: u64) -> Option<usize> { v.mental.known.binary_search_by_key(&h, |k| k.h.0).ok() }
pub fn find_patch(x: &MentalExt10, h: u64) -> Option<usize> { x.patches.binary_search_by_key(&h, |p| p.h.0).ok() }
/// The patch for a place I know (made if new).
fn patch_mut<'a>(x: &'a mut MentalExt10, k: &Known) -> &'a mut Patch {
    let i = match x.patches.binary_search_by_key(&k.h.0, |p| p.h.0) {
        Ok(i) => i,
        Err(i) => { x.patches.insert(i, Patch { h: k.h, x: k.x, y: k.y, ..Patch::default() }); i }
    };
    // (Stored food looks like a small leafy thing, hand-sized: the larder.)
    if k.look.stuff == Stuff::Leaf && k.look.size <= 1 { x.patches[i].stored = true; }
    &mut x.patches[i]
}
/// A visit's yield into a place's memory for a season band: a running mean over the last few.
fn record(p: &mut Patch, s: usize, kj: i32) {
    let n = p.own_n[s].min(3) as i32;
    p.own[s] = if p.own_n[s] == 0 { kj } else { (p.own[s] * n + kj) / (n + 1) };
    p.own_n[s] = p.own_n[s].saturating_add(1);
}
/// Close the visit under way (its yield into memory).
fn close_visit(v: &mut Villager) {
    let (h, kj, s, _) = v.ext10.visit;
    if h == 0 { return; }
    v.ext10.visit = (0, 0, 0, 0);
    let Some(k) = find_known(v, h) else { return };
    let kn = v.mental.known[k].clone();
    let p = patch_mut(&mut v.ext10, &kn);
    record(p, s as usize, kj);
}
/// Food got at a place (eaten or gathered): onto this visit, or a new one.
fn add_visit(v: &mut Villager, h: Handle, kj: i32) {
    let (s, day) = (season(&v.ext10) as u8, today(v));
    let x = &v.ext10.visit;
    if x.0 == h.0 && x.3 == day { v.ext10.visit.1 += kj; return; }
    close_visit(v);
    v.ext10.visit = (h.0, kj, s, day);
}
/// A place found with nothing on it: a visit that gave nothing (unless food was got there today).
fn found_empty(v: &mut Villager, h: Handle) {
    let day = today(v);
    if v.ext10.visit.0 == h.0 && v.ext10.visit.3 == day && v.ext10.visit.1 > 0 { close_visit(v); }
    else {
        if v.ext10.visit.0 == h.0 { v.ext10.visit = (0, 0, 0, 0); }
        let s = season(&v.ext10);
        if let Some(k) = find_known(v, h.0) { let kn = v.mental.known[k].clone(); let p = patch_mut(&mut v.ext10, &kn); record(p, s, 0); p.fruit = 0; p.fruit_day = day; }
    }
    if v.ext10.going == h.0 { end_trip(v, false); }
}
/// The trip under way ends: it found food or not (measures by its route).
fn end_trip(v: &mut Villager, ok: bool) {
    let x = &mut v.ext10;
    if x.going == 0 { return; }
    let r = x.route.clamp(1, 4) as usize - 1;
    x.ev[if ok { EV_OK } else { EV_WRONG } + r] += 1;
    x.going = 0; x.route = 0;
}

/// Take in one feed (before any think): the day's light, what my acts got, fruit seen, someone seen
/// eating, what was asked of me or told me, and told places checked where they were said to be.
pub fn sense(v: &mut Villager, f: &Feed, social: &[u8]) {
    let clock = v.mental.clock;
    // The day's length.
    {
        let x = &mut v.ext10;
        let lit = f.light.level >= LIGHT_AT;
        if lit && x.lit == 0 {
            // (Light again soon after a day ended: a dark spell late in that day, not a new day.)
            if x.set_at > 0 && clock < x.set_at + 3 * 3600 && !x.lens.is_empty() { x.lit = x.lens.pop().map_or(clock, |l| x.set_at.saturating_sub(l as u64 * 60)); } else { x.lit = clock; x.band = next_band(&x.lens, x.band); }
        } else if !lit && x.lit > 0 {
            // (A dark spell early in a day, under heavy cloud, doesn't end it.)
            let len = ((clock - x.lit) / 60).min(u16::MAX as u64) as u16;
            if len >= 360 { x.lens.push(len); if x.lens.len() > LENS { x.lens.remove(0); } x.lit = 0; x.set_at = clock; }
        }
    }
    let day = today(v);
    // What my acts got.
    for o in &f.outcomes {
        match *o {
            Outcome::Ate { h, kj } if kj > 0 => {
                let Some(k) = find_known(v, h.0) else { continue };
                if !leafy(&v.mental.known[k]) { continue; }
                v.ext10.bite = if v.ext10.bite == 0 { kj } else { (v.ext10.bite * 7 + kj) / 8 };
                add_visit(v, h, kj);
                if v.ext10.going == h.0 { end_trip(v, true); }
            }
            Outcome::Got { h, g } if g > 0 => {
                // (Nuts gathered at a leafy tree: food got there.)
                let Some(k) = find_known(v, h.0) else { continue };
                if look_class(&v.mental.known[k]) != 2 { continue; }
                add_visit(v, h, g);
                if v.ext10.going == h.0 { end_trip(v, true); }
            }
            Outcome::Failed(h) => {
                let Some(k) = find_known(v, h.0) else { continue };
                if leafy(&v.mental.known[k]) { found_empty(v, h); }
            }
            Outcome::Refused(h) => {
                let x = &mut v.ext10;
                if x.going != 0 && (h.0 == x.going || h.0 == 0) {
                    if let Some(p) = find_patch(x, x.going) { x.patches[p].skip_day = day; }
                    x.ev[EV_DROPPED] += 1; x.going = 0; x.route = 0;
                }
            }
            Outcome::Arrived(h) if h.0 == v.ext10.going => {
                // There: fruit seen (or none), as the sightings below say; otherwise the mind eats.
                if let Some(k) = find_known(v, h.0) { if v.mental.known[k].look.fruit.is_some_and(|x| x > 0) { end_trip(v, true); } }
            }
            _ => {}
        }
    }
    // Fruit seen on plants close enough to make it out.
    for e in &f.events {
        let (h, look) = match e { Sensed::Appeared { h, look, .. } | Sensed::Changed { h, look } => (*h, *look), _ => continue };
        if look.stuff != Stuff::Leaf { continue; }
        let Some(fr) = look.fruit else { continue };
        let Some(k) = find_known(v, h.0) else { continue };
        if !v.mental.known[k].fixed { continue; }
        if fr == 0 && v.ext10.going == h.0 { found_empty(v, h); continue; }
        let kn = v.mental.known[k].clone();
        let p = patch_mut(&mut v.ext10, &kn);
        p.fruit = fr; p.fruit_day = day;
        if fr > 0 && v.ext10.going == h.0 { end_trip(v, true); }
    }
    // Someone of mine seen eating at a plant I know (each eater once a season band at a place).
    if !social.is_empty() {
        let s = season(&v.ext10);
        let typical = typical_visit(&v.ext10);
        let mut credit: Vec<(usize, u32)> = vec![];
        for kn in v.mental.known.iter().filter(|k| k.view && k.look.stuff == Stuff::Skin && k.look.posture != Posture::Lying) {
            let Ok(q) = v.mental.faces.binary_search_by_key(&kn.look.face, |x| x.0) else { continue };
            let j = v.mental.faces[q].1 as usize;
            if j == v.p.i || social.get(j).is_none_or(|b| b & SOC_ATE == 0) { continue; }
            if let Some((pk, _)) = v.mental.known.iter().enumerate().filter(|(_, p)| leafy(p) && p.view).map(|(pk, p)| (pk, dist(p.x - kn.x, p.y - kn.y))).filter(|x| x.1 <= CELL / 2).min_by_key(|x| (x.1, x.0)) {
                credit.push((pk, kn.look.face));
            }
        }
        for (pk, face) in credit {
            let kn = v.mental.known[pk].clone();
            let p = patch_mut(&mut v.ext10, &kn);
            if p.soc_src[s] == face || p.soc_day == day { continue; }
            p.soc_day = day;
            let n = p.soc_n[s].min(3) as i32;
            p.soc[s] = if p.soc_n[s] == 0 { typical } else { (p.soc[s] * n + typical) / (n + 1) };
            p.soc_n[s] = p.soc_n[s].saturating_add(1); p.soc_src[s] = face; p.soc_by[s] = R_SEEN;
            v.ext10.ev[EV_SEEN_EAT] += 1;
        }
    }
    // Asked, or told, to me.
    for e in &f.events {
        let Sensed::Heard { words: Some(w), to_me: true, voice, .. } = e else { continue };
        match w {
            Say::AskFood => { let a = &mut v.ext10.asks; a.retain(|x| x.0 != *voice); a.push((*voice, clock)); }
            Say::TellFood(t) => hear_tell(v, t, *voice),
            _ => {}
        }
    }
    // Told places: the named plant seen where it was said to be, or at the spot and it isn't there.
    resolve_told(v);
}

/// What one of my own visits gives, on the whole (kJ): the mean of my places' scores, or `VISIT0`.
fn typical_visit(x: &MentalExt10) -> i32 {
    let (mut sum, mut n) = (0i64, 0i64);
    for p in &x.patches { for s in 0..SEASONS { if p.own_n[s] > 0 && p.own[s] > 0 { sum += p.own[s] as i64; n += 1; } } }
    if n == 0 { VISIT0 } else { (sum / n) as i32 }
}

/// A telling heard: grounded in my own map (the place itself if I know it, else the landmarks I
/// know, each put where my map has it), kept as a told count with its source.
fn hear_tell(v: &mut Villager, t: &FoodTell, face: u32) {
    if t.kj <= 0 { return; }
    let s = season(&v.ext10);
    hear_tell_in(v, t, face, s);
}
/// A place described by its name and landmarks, put where my own map has it: the place itself if I
/// know it (`tol` 0), else where my landmarks put it, with a tolerance from the bands and how far
/// the landmarks disagree; `None` if I know none of them.
pub fn ground(v: &Villager, place: u64, refs: &[(u64, u8, u8)]) -> Option<(i64, i64, i64)> {
    if place != 0 { if let Some(k) = find_known(v, place) { return Some((v.mental.known[k].x, v.mental.known[k].y, 0)); } }
    let mut ests: Vec<(i64, i64, i64)> = vec![];
    for &(lh, dir, band) in refs {
        let Some(k) = find_known(v, lh) else { continue };
        let kn = &v.mental.known[k];
        if !kn.fixed { continue; }
        let (_, c, hw) = BANDS[(band as usize).min(BANDS.len() - 1)];
        let (dx, dy) = DIRS[(dir as usize) % 8];
        ests.push((kn.x + dx as i64 * c as i64 * CELL / 1000, kn.y + dy as i64 * c as i64 * CELL / 1000, (hw as i64 + c as i64 * 383 / 1000) * CELL));
    }
    if ests.is_empty() { return None; }
    let n = ests.len() as i64;
    let (ex, ey) = (ests.iter().map(|e| e.0).sum::<i64>() / n, ests.iter().map(|e| e.1).sum::<i64>() / n);
    let spread = ests.iter().map(|e| dist(e.0 - ex, e.1 - ey)).max().unwrap_or(0);
    Some((ex, ey, (ests.iter().map(|e| e.2).sum::<i64>() / n + spread / 2).max(CELL / 2)))
}
/// `hear_tell` for season band `s` (the follow-ups' `teach`: the band the teller names).
pub fn hear_tell_in(v: &mut Villager, t: &FoodTell, face: u32, s: usize) {
    if t.kj <= 0 { return; }
    let (x, y, tol) = if let Some(k) = find_known(v, t.place) { (v.mental.known[k].x, v.mental.known[k].y, 0) } else {
        let mut ests: Vec<(i64, i64, i64)> = vec![];
        for &(lh, dir, band) in &t.refs {
            let Some(k) = find_known(v, lh) else { continue };
            let kn = &v.mental.known[k];
            if !kn.fixed { continue; }
            let (_, c, hw) = BANDS[(band as usize).min(BANDS.len() - 1)];
            let (dx, dy) = DIRS[(dir as usize) % 8];
            ests.push((kn.x + dx as i64 * c as i64 * CELL / 1000, kn.y + dy as i64 * c as i64 * CELL / 1000, (hw as i64 + c as i64 * 383 / 1000) * CELL));
        }
        if ests.is_empty() { v.ext10.ev[EV_UNGROUNDED] += 1; return; }
        let n = ests.len() as i64;
        let (ex, ey) = (ests.iter().map(|e| e.0).sum::<i64>() / n, ests.iter().map(|e| e.1).sum::<i64>() / n);
        let spread = ests.iter().map(|e| dist(e.0 - ex, e.1 - ey)).max().unwrap_or(0);
        (ex, ey, (ests.iter().map(|e| e.2).sum::<i64>() / n + spread / 2).max(CELL / 2))
    };
    v.ext10.ev[EV_HEARD] += 1;
    let x10 = &mut v.ext10;
    let i = match x10.patches.binary_search_by_key(&t.place, |p| p.h.0) {
        Ok(i) => i,
        Err(i) => { x10.patches.insert(i, Patch { h: Handle(t.place), x, y, tol: tol as i32, ..Patch::default() }); i }
    };
    let p = &mut x10.patches[i];
    if p.tol > 0 { p.x = x; p.y = y; p.tol = tol as i32; }
    if p.soc_src[s] != face { p.soc_n[s] = p.soc_n[s].saturating_add(1); }
    let n = p.soc_n[s].min(4) as i32;
    p.soc[s] = if n <= 1 { t.kj } else { (p.soc[s] * (n - 1) + t.kj) / n };
    p.soc_src[s] = face; p.soc_by[s] = R_TOLD;
}

/// Told places not yet tied to a plant I know: the plant named, seen within the telling's spread of
/// where it was said to be, is that place; at the spot itself with no such plant in sight, the
/// nearest plant in sight within the spread is taken for it (the telling misplaced it), or none is
/// (the telling was wrong).
fn resolve_told(v: &mut Villager) {
    if !v.ext10.patches.iter().any(|p| p.tol > 0) { return; }
    let me = v.mental.me;
    let mut k = 0;
    while k < v.ext10.patches.len() {
        let p = v.ext10.patches[k].clone();
        if p.tol == 0 { k += 1; continue; }
        let tol = p.tol as i64;
        if let Some(kk) = find_known(v, p.h.0) {
            let kn = &v.mental.known[kk];
            if dist(kn.x - p.x, kn.y - p.y) <= tol + CELL {
                let pp = &mut v.ext10.patches[k];
                pp.x = kn.x; pp.y = kn.y; pp.tol = 0;
                v.ext10.ev[EV_TOLD_RIGHT] += 1;
                k += 1; continue;
            }
        }
        if dist(me.0 - p.x, me.1 - p.y) > CELL / 2 { k += 1; continue; }
        // At the spot: the plant in sight nearest it, within the spread.
        let near = v.mental.known.iter().filter(|q| leafy(q) && q.view && q.h != p.h && dist(q.x - p.x, q.y - p.y) <= tol).min_by_key(|q| (dist(q.x - p.x, q.y - p.y), q.h)).cloned();
        v.ext10.patches.remove(k);
        let going = v.ext10.going == p.h.0;
        match near {
            Some(q) => {
                v.ext10.ev[EV_MISPLACED] += 1;
                let t = patch_mut(&mut v.ext10, &q);
                for s in 0..SEASONS { if p.soc_n[s] > 0 && t.soc_n[s] == 0 { t.soc[s] = p.soc[s]; t.soc_n[s] = p.soc_n[s]; t.soc_src[s] = p.soc_src[s]; t.soc_by[s] = p.soc_by[s]; } }
                if going { v.ext10.going = q.h.0; }
            }
            None => { v.ext10.ev[EV_NOT_FOUND] += 1; if going { end_trip(v, false); } }
        }
    }
}

/// What I expect at a place now (kJ, capped) and by which route, for season band `s` on felt day
/// `day`; `class_mean`: per class, half the mean of my own scores in this band (or none).
fn expect(p: Option<&Patch>, class: u8, s: usize, day: u16, bite: i32, class_mean: &[Option<i32>; 5]) -> (i32, u8) {
    if let Some(p) = p {
        if p.fruit_day > 0 && (day as u32) < p.fruit_day as u32 + SIGHT_DAYS { return ((p.fruit as i32 * bite.max(1)).min(E_CAP), R_OWN); }
        let (on, sn) = (p.own_n[s].min(8) as i64, p.soc_n[s].min(8) as i64);
        if on > 0 || sn > 0 {
            let e = (2 * on * p.own[s] as i64 + sn * p.soc[s] as i64) / (2 * on + sn);
            // (Found bare in this band and not seen since for `RECHECK_DAYS`: plants grow back, so
            // it is a guess again.)
            let stale = e == 0 && p.fruit_day > 0 && day as u32 >= p.fruit_day as u32 + RECHECK_DAYS;
            if !stale { return ((e as i32).min(E_CAP), if on > 0 { R_OWN } else { p.soc_by[s].max(R_TOLD) }); }
        }
        if p.tol > 0 { return (0, 0); }
    }
    // (Stored food, which no season empties: half what it gave me in other bands.)
    if class == 0 {
        if let Some(p) = p.filter(|p| p.tol == 0 && p.stored) {
            let (sum, n) = (0..SEASONS).filter(|&b| b != s && p.own_n[b] > 0).fold((0i64, 0i64), |a, b| (a.0 + p.own[b] as i64, a.1 + 1));
            if n > 0 && sum > 0 { return (((sum / n / 2) as i32).min(E_CAP), R_GUESS); }
        }
        return (0, 0);
    }
    match class_mean[class as usize] { Some(m) => (m.min(E_CAP), R_GUESS), None => (PRIOR_KJ, R_GUESS) }
}

/// Per class (1..=4), half the mean of my own remembered scores for plants of that class in band
/// `s`, when I remember at least two.
fn class_means(v: &Villager, s: usize, wet: &[(i64, i64)]) -> [Option<i32>; 5] {
    let mut sum = [(0i64, 0i64); 5];
    for p in v.ext10.patches.iter().filter(|p| p.tol == 0 && p.own_n[s] > 0) {
        let Some(k) = find_known(v, p.h.0) else { continue };
        let c = class_of(&v.mental.known[k], wet) as usize;
        if c == 0 { continue; }
        sum[c].0 += p.own[s] as i64; sum[c].1 += 1;
    }
    let mut out = [None; 5];
    for c in 1..5 { if sum[c].1 >= 2 { out[c] = Some((sum[c].0 / sum[c].1 / 2) as i32); } }
    out
}

/// A candidate: (value, handle, route, where).
type Cand = (i64, u64, u8, (i64, i64));

/// `forage2`: a place's worth by net return (Charnov 1976's rate, for a central place: Orians and
/// Pearson 1979): the food expected there (`e`, kJ) less what the walk costs the body, over the
/// trip's time, for a trip `out` felt seconds there and `back` from there home. The cost is the
/// body's walking burn as the mind takes it (`WALK_COST_W`, an adult's) over the walk; the time
/// is that walk and `OVERHEAD_S` (looking about, picking). Scaled as `forage1`'s value (×1024, in
/// J a second); `None` when the food doesn't pay for the walk.
pub fn net_value(e: i32, out: i64, back: i64) -> Option<i64> {
    let walk = out.max(0) + back.max(0);
    let net = e as i64 * 1000 - WALK_COST_W * walk;
    if net <= 0 { None } else { Some(net * 1024 / (walk + OVERHEAD_S)) }
}

/// How `best` weighs a place: `forage1`'s gross food per second of the walk there (`NET_OFF`); net
/// return over the walk there and on home (`NET_HOME`, `forage2`); net return over the walk there
/// and back to where I stand (`NET_BACK`, `forage3`).
pub const NET_OFF: u8 = 0;
pub const NET_HOME: u8 = 1;
pub const NET_BACK: u8 = 2;

/// The best place to go for food now, if any: most expected food per felt second of walking
/// (`net`: by net return, `net_value`, with the walk back home or to where I stand).
fn best(v: &Villager, guesses: bool, net: u8) -> Option<Cand> {
    let x = &v.ext10;
    let (s, day, me) = (season(x), today(v), v.mental.me);
    let bite = if x.bite > 0 { x.bite } else { BITE0 };
    let wet = water_spots(v);
    let cm = class_means(v, s, &wet);
    let mut top: Option<Cand> = None;
    let reach = if v.mental.needs[1] >= crate::mind::DESPERATE_AT { FORAGE_MAX_DESPERATE_S } else { FORAGE_MAX_S };
    let consider = |e: i32, r: u8, h: u64, at: (i64, i64), top: &mut Option<Cand>| {
        if e <= 0 { return; }
        let d = dist(at.0 - me.0, at.1 - me.1);
        if d <= CELL / 2 || FeltSecs(d) > reach { return; }
        let val = if net != NET_OFF {
            // (Home is where my map begins.)
            let back = if net == NET_BACK { d } else { dist(at.0 - ORIGIN * CELL, at.1 - ORIGIN * CELL) };
            match net_value(e, d, back) { Some(x) => x, None => return }
        } else { e as i64 * 1024 / (d + OVERHEAD_S) };
        if top.is_none_or(|t| (val, std::cmp::Reverse(h)) > (t.0, std::cmp::Reverse(t.1))) { *top = Some((val, h, r, at)); }
    };
    // Plants I know (in my map).
    for k in v.mental.known.iter().filter(|k| leafy(k)) {
        let p = find_patch(x, k.h.0).map(|i| &x.patches[i]);
        if p.is_some_and(|p| p.skip_day == day) { continue; }
        let class = class_of(k, &wet);
        let (e, r) = expect(p, class, s, day, bite, &cm);
        if r == R_GUESS && !guesses { continue; }
        consider(e, r, k.h.0, (k.x, k.y), &mut top);
    }
    // Places I was told of and haven't tied to a plant yet.
    for p in x.patches.iter().filter(|p| p.tol > 0 && p.skip_day != day) {
        let (e, r) = expect(Some(p), 0, s, day, bite, &cm);
        consider(e, r, p.h.0, (p.x, p.y), &mut top);
    }
    top
}

/// The walk to a candidate: to the thing if I know it, else on a bearing to where I was told.
fn walk_to(v: &Villager, h: u64, at: (i64, i64)) -> Act {
    if find_known(v, h).is_some() { return Act::WalkTo(Handle(h)); }
    let (dx, dy) = (at.0 - v.mental.me.0, at.1 - v.mental.me.1);
    Act::Walk { bearing: bearing(dx, dy) as u16, secs: dist(dx, dy) as u32 }
}

/// Is the mind's own act one a forage trip may take the place of?
fn free(v: &Villager, act: Act) -> bool {
    let m = &v.mental;
    match act {
        Act::Stay | Act::Walk { .. } | Act::Wash(_) => true,
        Act::WalkTo(h) => match find_known(v, h.0) {
            Some(k) => { let kn = &m.known[k];
                let food_seen = kn.view && kn.look.fruit.is_some_and(|x| x > 0);
                let water = kn.kind == Kind::Water.k() || kn.look.stuff == Stuff::Water;
                !(food_seen || (water && m.needs[0] >= HUNT_THIRST) || kn.look.stuff == Stuff::Skin) }
            None => true,
        },
        _ => false,
    }
}

/// Answer an ask (the place I expect most of now, from what I know myself or was told, described by
/// its name and the landmarks I know near it), if I can.
fn answer(v: &mut Villager, net: u8) -> Option<Speech> {
    let clock = v.mental.clock;
    v.ext10.asks.retain(|a| clock < a.1 + ANSWER_S);
    if v.ext10.asks.is_empty() { return None; }
    let (face, _) = v.ext10.asks.remove(0);
    // (Only someone in sight and near: the one who asked.)
    let near = v.mental.known.iter().any(|k| k.view && k.look.stuff == Stuff::Skin && k.look.face == face && k.secs <= TALK_S * 2);
    if !near { return None; }
    let (_, h, r, at) = best(v, false, net)?;
    let s = season(&v.ext10);
    let (s_day, bite) = (today(v), if v.ext10.bite > 0 { v.ext10.bite } else { BITE0 });
    let p = find_patch(&v.ext10, h).map(|i| &v.ext10.patches[i]);
    let (kj, _) = expect(p, 0, s, s_day, bite, &[None; 5]);
    if kj < TELL_MIN { return None; }
    // Landmarks: the two I know nearest the place (rocks, trees, water, huts), and home.
    let home = v.mental.known.iter().filter(|k| k.fixed && k.look.roof).min_by_key(|k| (dist(k.x - ORIGIN * CELL, k.y - ORIGIN * CELL), k.h)).map(|k| k.h.0);
    let marks = |k: &&Known| k.fixed && k.h.0 != h && k.kind != NO_KIND && (k.kind == Kind::Rock.k() || k.kind == Kind::Oak.k() || k.kind == Kind::Hut.k() || (k.kind == Kind::Water.k() && k.look.size > 0)) && k.look.stuff != Stuff::Leaf;
    let mut lm: Vec<(i64, &Known)> = v.mental.known.iter().filter(marks).map(|k| (dist(k.x - at.0, k.y - at.1), k)).filter(|x| x.0 <= REF_CELLS as i64 * CELL).collect();
    lm.sort_by_key(|x| (x.0, x.1.h));
    lm.truncate(2);
    if let Some(hh) = home { if !lm.iter().any(|x| x.1.h.0 == hh) { if let Some(k) = find_known(v, hh) { lm.push((0, &v.mental.known[k])); } } }
    let refs: Vec<(u64, u8, u8)> = lm.iter().map(|(_, k)| { let (band, dir) = band_dir(cell(at.0) - cell(k.x), cell(at.1) - cell(k.y)); (k.h.0, dir, band) }).collect();
    v.ext10.ev[EV_ANSWERED] += 1;
    Some(Speech { words: Say::TellFood(FoodTell { place: h, refs, kj, via: r != R_OWN }), loud: crate::people::sound::voice_db(crate::people::sound::SPEAK) as i16 / 10, to: face })
}

/// After the mind's think: answer an ask, and forage if hungry and free. Returns the act and
/// anything to say (`say`: what the mind already says, which goes first). `net` (`NET_*`:
/// `forage2`, `forage3`): places are weighed by net return (`net_value`).
pub fn act(v: &mut Villager, act: Act, f: &Feed, say: Option<Speech>, net: u8) -> (Act, Option<Speech>) {
    let mut say = say;
    if say.is_none() { say = answer(v, net); }
    let m = &v.mental;
    let hunger = m.needs[1];
    let hungry = hunger >= FORAGE_AT && (m.needs[0] < HUNT_THIRST || hunger >= m.needs[0]);
    // (Whatever is in hand: the practices that take a load home come after this and go first; a
    // load no practice takes home, such as a carrier's water with no store known, or a
    // wood-gatherer's wood, may be carried for days, and mustn't stop a hungry mind foraging.)
    let ok = hungry && v.mental.ext.job != JOB_CHILD && (f.light.level as i32) >= DAYLIGHT && free(v, act);
    // (A search for a food plant found missing: plants don't move, so foraging takes its place.
    // Short of hunger the mind stays; hungry with no trip to make, its search stands.)
    let food_search = v.p.m.last.searching && v.p.m.puzzle.is_some_and(|z| z.kind == Kind::Berry.k()) && matches!(act, Act::Walk { .. } | Act::WalkTo(_));
    let act = if food_search && !hungry { Act::Stay } else { act };
    if !ok {
        // (A trip ends when the mind turns to eating; it is dropped for anything else.)
        if v.ext10.going != 0 { if matches!(act, Act::Eat(_)) { end_trip(v, true); } else if !hungry { end_trip(v, true); } else { v.ext10.ev[EV_DROPPED] += 1; v.ext10.going = 0; v.ext10.route = 0; } }
        return (act, say);
    }
    // A trip under way is held to.
    if v.ext10.going != 0 {
        let g = v.ext10.going;
        let at = find_known(v, g).map(|k| (v.mental.known[k].x, v.mental.known[k].y)).or_else(|| find_patch(&v.ext10, g).map(|p| (v.ext10.patches[p].x, v.ext10.patches[p].y)));
        if let Some(at) = at { return (walk_to(v, g, at), say); }
        v.ext10.going = 0; v.ext10.route = 0;
    }
    let real = best(v, false, net);
    let pick = real.or_else(|| best(v, true, net));
    // With nothing I know of myself or from others, ask someone near (one ask in `ASK_GAP_S`).
    if real.is_none() && say.is_none() && (v.ext10.asked == 0 || v.mental.clock >= v.ext10.asked + ASK_GAP_S) {
        let me_face = v.mental.faces.iter().find(|x| x.1 as usize == v.p.i).map_or(0, |x| x.0);
        let who = v.mental.known.iter().filter(|k| k.view && k.look.stuff == Stuff::Skin && k.look.posture != Posture::Lying && k.secs <= TALK_S && k.look.face != me_face)
            .filter(|k| v.mental.faces.binary_search_by_key(&k.look.face, |x| x.0).is_ok()).min_by_key(|k| (k.secs, k.look.face)).map(|k| k.look.face);
        if let Some(face) = who {
            v.ext10.asked = v.mental.clock; v.ext10.ev[EV_ASKED] += 1;
            say = Some(Speech { words: Say::AskFood, loud: crate::people::sound::voice_db(crate::people::sound::SPEAK) as i16 / 10, to: face });
        }
    }
    let Some((_, h, r, at)) = pick else { return (act, say) };
    close_visit(v);
    v.ext10.going = h; v.ext10.route = r;
    v.ext10.ev[EV_TRIP + r as usize - 1] += 1;
    (walk_to(v, h, at), say)
}

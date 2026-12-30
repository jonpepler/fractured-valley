//! Perception: what each body's senses deliver, as changes since its last delivery. Built from
//! the world as it stands at the start of a tick, for every body independently (so any number of
//! threads, in any order, gives the same feeds), then written back in body order.
//!
//! - **Sight** reaches by what a thing is and by the light: far for lakes and fires, less for
//!   people and plants, and at night only as far as moonlight or firelight allows. Ridges block
//!   it (a line of sight over the ground, sampled every patch).
//! - **Hearing**: last tick's sounds, falling 6 dB a doubling of distance, 15 dB more behind a
//!   ridge; heard from 20 dB (45 dB to wake a sleeper).
//! - **Smell**: the trace fields at the body's block, with the wind's bearing.

use super::fixed::{bearing, db20, dist};
use super::sense::*;
use super::terrain::PATCH;
use super::units::{FeltSecs, Metres};
use super::world::*;

/// Day sight by what is seen.
pub const SEE_WATER: Metres = Metres(3_000);
pub const SEE_MARK: Metres = Metres(2_400);
pub const SEE_PLANT: Metres = Metres(1_500);
pub const SEE_BODY: Metres = Metres(1_500);
pub const SEE_FRUIT: Metres = Metres(600);
pub const SEE_FLAME: Metres = Metres(6_000);
pub const SEE_HEARTH: Metres = Metres(4_000);
/// `woodland`: dead wood lying under trees is seen from about this far (sight lines in a wood are
/// short; a stand stands for its patch's lying wood, not a landmark).
pub const SEE_DEADWOOD: Metres = Metres(300);

/// **The world → mind conversion** (the units audit, D2): a distance in the world felt as seconds
/// of walking at a body's own pace (mm/s). The only place metres become felt seconds; a signed
/// offset is converted as one (truncating toward zero, as `i64` division does).
#[inline] pub fn felt(m: Metres, pace_mm_s: i32) -> FeltSecs { FeltSecs(m.get() * 1000 / pace_mm_s as i64) }
/// **The mind → world conversion**: how far a body walks (m) for an act's felt seconds at its own
/// pace (mm/s); the only place felt seconds become metres.
#[inline] pub fn metres(s: FeltSecs, pace_mm_s: i32) -> Metres { Metres(s.get() * pace_mm_s as i64 / 1000) }
/// A sound is heard from this loudness (tenths of a dB); a sleeper wakes from the second.
pub const HEAR_DB10: i32 = 200;
pub const WAKE_DB10: i32 = 450;

/// The feed for body `i`, with the new view and smells to write back (read-only on the world).
pub fn build(w: &World, i: usize) -> (Feed, Vec<(Handle, Felt, Look)>, [u16; 4]) {
    let b = &w.bodies[i];
    let sky = w.sky();
    let tr = &w.terrain;
    let p = tr.patch_of(b.x, b.y);
    let mut view: Vec<(Handle, Felt, Look)> = vec![];
    if !b.asleep && b.alive {
        let rain = w.rain_at(p);
        let by_fire = w.places[w.made0..].iter().any(|q| matches!(q.what, What::Hearth(_)) && q.lit && dist((q.x - b.x) as i64, (q.y - b.y) as i64) < 40);
        let night_r = Metres((30 + 300 * sky.moon as i64 / 4096).max(if by_fire { 40 } else { 0 }));
        let range = |day: Metres| { let r = day.mul_div((sky.level as i64 * 3).min(1000), 1000).max(night_r); if rain > 300 { r.mul_div(1, 2) } else { r } };
        let felt = |x: i32, y: i32| -> Felt {
            let (dx, dy) = ((x - b.x) as i64, (y - b.y) as i64);
            let d = dist(dx, dy);
            let climb = (tr.ground(x, y) - tr.ground(b.x, b.y)).max(0) as i64;
            // (`sight5`, note 14: the flat distance, as dead reckoning measures a walk, and the
            // bearing rounded, not truncated. Before, climb added to the felt distance placed
            // things uphill too far off in the mind's map, and the map drifted.)
            if w.sw.sight5 { Felt { secs: felt(Metres(d), b.pace).get() as u32, bearing: ((bearing(dx, dy) + 8) / 16 * 16 % 4096) as u16 } }
            else { Felt { secs: (felt(Metres(d), b.pace).get() + climb * 6) as u32, bearing: (bearing(dx, dy) / 16 * 16) as u16 } }
        };
        let sees = |x: i32, y: i32, r: Metres, top: i32| -> bool {
            let (dx, dy) = ((x - b.x) as i64, (y - b.y) as i64);
            if dx.abs() > r.get() || dy.abs() > r.get() { return false; }
            let d = dist(dx, dy);
            if Metres(d) > r { return false; }
            if d <= 600 { return true; }
            let eye = tr.ground(b.x, b.y) as i64 + 2;
            let tgt = tr.ground(x, y) as i64 + top as i64;
            let n = d / PATCH as i64;
            (1..n).all(|k| { let (sx, sy) = (b.x as i64 + dx * k / n, b.y as i64 + dy * k / n); let line = eye + (tgt - eye) * k / n; (tr.ground(sx as i32, sy as i32) as i64) <= line + 3 })
        };
        let day = w.day();
        let look_place = |q: &Place, d: i64| -> Look {
            let mut l = Look::default();
            match q.what {
                What::Lake(s) => { l.stuff = Stuff::Water; l.size = if s >= 6 { 6 } else { 4 }; l.water = Some(q.amount as u16); }
                What::Reach(f) => { l.stuff = Stuff::Water; l.size = if f >= 2_000 { 5 } else { 4 }; l.water = Some(q.amount as u16); }
                What::Spring => { l.stuff = Stuff::Water; l.size = 2; l.water = Some(q.amount as u16); }
                What::Rock => { l.stuff = Stuff::Stone; l.size = 4; }
                What::Tree => { l.stuff = if w.fuel[q.patch as usize] == 0 { Stuff::Ash } else { Stuff::Wood }; l.size = 4; }
                What::Wood => { l.stuff = if w.fuel[q.patch as usize] == 0 { Stuff::Ash } else { Stuff::Wood }; l.size = 5; }
                What::Plant(s) => { l.stuff = if day < q.burnt { Stuff::Ash } else { Stuff::Leaf }; l.size = if w.sw.winter && s == 2 { 3 } else { 2 }; if Metres(d) <= SEE_FRUIT { l.fruit = Some(q.amount as u16); } }
                What::Hut(_) => { l.stuff = Stuff::Built; l.size = 3; l.roof = true; }
                What::Hearth(_) => { l.stuff = Stuff::Stone; l.size = 1; l.glow = if q.lit { 400 } else if w.t.saturating_sub(q.out_at) < HOUR && q.out_at > 0 { 40 } else { 0 }; l.smoke = if q.lit { 300 } else { 0 }; if d <= 300 { l.fruit = Some((q.amount / 1_000).min(u16::MAX as i32) as u16); } }
                What::Well(_) => { l.stuff = Stuff::Water; l.size = 1; l.water = Some(q.amount as u16); }
                // (A store looks like water in a jar: the only water a hand's size.)
                What::Store(_) => { l.stuff = Stuff::Water; l.size = 0; l.water = Some((q.amount as i64 * 1000 / q.cap.max(1) as i64) as u16); }
                // (Stored food looks like food on a plant: what today's minds call a bush.)
                What::Larder(v) => { l.stuff = Stuff::Leaf; l.size = 1;
                    // (`winter`: what is kept for winter isn't on show as food to eat.)
                    let kept = if w.sw.winter && !winter_season(w.doy()) && (!w.sw.store2 || dried_season(w.doy())) { w.ext3.dried.get(v as usize).copied().unwrap_or(0).min(q.amount as i64) as i32 } else { 0 };
                    if Metres(d) <= SEE_FRUIT { l.fruit = Some(((q.amount - kept) / 1_500).min(u16::MAX as i32) as u16);
                        // (`store2`: the storers can see what is put by for winter, in the same units.)
                        if w.sw.store2 { l.water = Some((kept / 1_500).min(u16::MAX as i32) as u16); } } }
                What::Carcass => { l.stuff = Stuff::Meat; l.size = 2; if d <= 300 { l.fruit = Some((q.amount / 1_500) as u16); } l.odour = if day > q.since + 1 { 600 } else { 100 }; }
            }
            if q.what.water() && q.amount == 0 { l.stuff = Stuff::Earth; l.cracked = day > q.since + 30; }
            l
        };
        // Natural features near by.
        let rmax = range(SEE_WATER);
        let rmax = rmax.get();
        let (bx0, by0) = (((b.x as i64 - rmax) / (PATCH * BUCKET) as i64).max(0) as i32, ((b.y as i64 - rmax) / (PATCH * BUCKET) as i64).max(0) as i32);
        let (bx1, by1) = ((((b.x as i64 + rmax) / (PATCH * BUCKET) as i64) as i32).min(w.bw - 1), (((b.y as i64 + rmax) / (PATCH * BUCKET) as i64) as i32).min(w.buckets.len() as i32 / w.bw - 1));
        for by in by0..=by1 { for bx in bx0..=bx1 {
            for &k in &w.buckets[(by * w.bw + bx) as usize] {
                let q = &w.places[k as usize];
                // (`woodland`: dead wood lying in a wood is seen from `SEE_DEADWOOD`, not as a landmark.)
                let (r, top) = match q.what { What::Wood if w.sw.wood3 => (range(SEE_DEADWOOD), 3), What::Lake(_) | What::Reach(_) => (range(SEE_WATER), 0), What::Spring | What::Plant(_) => (range(SEE_PLANT), 3), What::Rock | What::Tree | What::Wood => (range(SEE_MARK), 15), _ => (range(SEE_MARK), 5) };
                if !sees(q.x, q.y, r, top) { continue; }
                let d = dist((q.x - b.x) as i64, (q.y - b.y) as i64);
                view.push((w.handle_of_place(k as usize), felt(q.x, q.y), look_place(q, d)));
            }
        } }
        // Made places.
        for k in w.made0..w.places.len() {
            let q = &w.places[k];
            if !q.on { continue; }
            let r = match q.what { What::Hearth(_) if q.lit => SEE_HEARTH.max(range(SEE_MARK)), What::Carcass => range(Metres(800)), _ => range(SEE_MARK) };
            if !sees(q.x, q.y, r, 4) { continue; }
            let d = dist((q.x - b.x) as i64, (q.y - b.y) as i64);
            view.push((w.handle_of_place(k), felt(q.x, q.y), look_place(q, d)));
        }
        // Other bodies.
        for (j, o) in w.bodies.iter().enumerate() {
            if j == i || !sees(o.x, o.y, range(SEE_BODY), 2) { continue; }
            // (`emig24`: one who left, or a slot not yet born into, isn't there to see.)
            if !o.alive && o.died.is_none() && w.emig24() { continue; }
            let d = dist((o.x - b.x) as i64, (o.y - b.y) as i64);
            let odour = if d <= 40 { (o.dirt as i64 * (40 - d + 10) / 50).min(1000) as u16 } else { 0 };
            // (WO23, `aggr`: people are seen at their size: a small child 0, an older child 1, else 2.)
            let size = if w.sw.aggr { match w.size(j) { s if s < 400 => 0, s if s < 800 => 1, _ => 2 } } else { 2 };
            let posture = if w.sw.aggr && !o.alive { Posture::Lying } else { o.posture };
            let l = Look { stuff: Stuff::Skin, size, posture, face: o.face, legs: 2, carrying: o.carry > 0, odour, ..Look::default() };
            view.push((w.handle_of_body(j), felt(o.x, o.y), l));
        }
        for (k, h) in w.herds.iter().enumerate() {
            if h.n <= 0 || !sees(h.x, h.y, range(SEE_BODY), 2) { continue; }
            let l = Look { stuff: Stuff::Fur, size: 3, posture: if h.ran { Posture::Running } else { Posture::Still }, face: h.face, legs: 4, ..Look::default() };
            view.push((w.handle_of_herd(k), felt(h.x, h.y), l));
        }
        for (k, pk) in w.packs.iter().enumerate() {
            if !sees(pk.x, pk.y, range(SEE_BODY).mul_div(2, 3), 1) { continue; }
            let l = Look { stuff: Stuff::Fur, size: 2, posture: Posture::Walking, face: pk.face, legs: 4, fangs: true, ..Look::default() };
            view.push((w.handle_of_pack(k), felt(pk.x, pk.y), l));
        }
        for f in &w.burning {
            let (x, y) = tr.centre(f.patch as usize);
            if !sees(x, y, SEE_FLAME, 60) { continue; }
            let l = Look { stuff: Stuff::Flame, size: 6, glow: f.heat as u16, smoke: f.heat as u16, ..Look::default() };
            view.push((w.handle_of_flame(f.patch), felt(x, y), l));
        }
    }
    view.sort_by_key(|v| v.0);
    view.dedup_by_key(|v| v.0);
    // Changes against the last delivery.
    let mut events = vec![];
    let old = &b.seen;
    for o in old { if view.binary_search_by_key(&o.0, |v| v.0).is_err() { events.push(Sensed::Gone { h: o.0 }); } }
    for v in &view {
        match old.binary_search_by_key(&v.0, |o| o.0) {
            Err(_) => events.push(Sensed::Appeared { h: v.0, at: v.1, look: v.2 }),
            Ok(k) => {
                if old[k].1 != v.1 { events.push(Sensed::Moved { h: v.0, at: v.1 }); }
                if old[k].2 != v.2 { events.push(Sensed::Changed { h: v.0, look: v.2 }); }
            }
        }
    }
    // Sounds.
    for s in &w.heard_now {
        if s.by == i as u32 + 1 || !b.alive { continue; }
        let (dx, dy) = ((s.x - b.x) as i64, (s.y - b.y) as i64);
        if dx.abs() > 12_000 || dy.abs() > 12_000 { continue; }
        let d = dist(dx, dy).max(1);
        let blocked = d > 600 && { let eye = tr.ground(b.x, b.y) as i64 + 2; let src = tr.ground(s.x, s.y) as i64 + 2; let n = d / PATCH as i64; (1..n).any(|k| (tr.ground((b.x as i64 + dx * k / n) as i32, (b.y as i64 + dy * k / n) as i32) as i64) > eye + (src - eye) * k / n + 10) };
        let lv = s.db10 - db20(d as u64) - if blocked { 150 } else { 0 };
        if lv < if b.asleep { WAKE_DB10 } else { HEAR_DB10 } { continue; }
        events.push(Sensed::Heard { at: Felt { secs: felt(Metres(d), b.pace).get() as u32, bearing: (bearing(dx, dy) / 16 * 16) as u16 }, loud: (lv / 10) as i16, effort: (s.db10 / 10) as i16, voice: s.voice, words: s.words.clone(), to_me: s.to == b.face });
    }
    // Smells.
    let blk = w.smell_block(p);
    let mut smelt = [0u16; 4];
    for (f, sc) in [Scent::Smoke, Scent::Ripe, Scent::People, Scent::Rot].into_iter().enumerate() {
        let v = ((w.smell[f][blk] as i64 / 4).min(1000) / 100 * 100) as u16;
        smelt[f] = v;
        if v != b.smelt[f] && b.alive { events.push(Sensed::Smelt { what: sc, strength: v, from: (w.weather.wind_from / 16 * 16) as u16 }); }
    }
    let (mx, my) = b.moved;
    let md = dist(mx, my);
    let body = BodyState {
        fed_kj: (b.fed / 1000) as i32, fed: w.fed_felt(i) as u16, fat_kj: (b.fat / 1000) as i32,
        // (`births`: a child feels its water short as an adult would at its size.)
        dry_ml: if w.sw.births { (b.dry as i64 * 1000 / w.size(i).max(250)) as i32 } else { b.dry }, core_mc: b.core, skin_w: b.skin_w,
        wet: b.wet as u16, dirt: b.dirt as u16, pain: b.pain as u16, wounds: b.wounds, asleep: b.asleep, carrying_g: b.carry as u32,
        skin: w.ext.skin.get(i).copied().unwrap_or(false), water_ml: w.ext.water.get(i).copied().unwrap_or(0) as u32, meat_kj: w.ext2.meat.get(i).copied().unwrap_or(0) as u32,
        nuts_kj: w.ext3.nuts.get(i).copied().unwrap_or(0) as u32, life_h: if w.sw.lethal && b.alive { w.life_hours(i) } else { 0 },
        life_need: if w.sw.lethal2 && b.alive { w.life_need(i) } else { 0 },
        harm: if w.sw.harm1 && b.alive { w.harm_felt(i) } else { [0; 3] },
        harm_h: if w.sw.harm1 && b.alive { w.harm_hours(i) } else { [0; 3] },
        harm_w: if w.sw.harm2 && b.alive { w.harm_walk_secs(i) } else { [0; 3] },
        walked: Felt { secs: felt(Metres(md), b.pace).get() as u32, bearing: if md > 0 { bearing(mx, my) as u16 } else { 0 } },
        lying: w.lying(i),
    };
    let lit = w.places[w.made0..].iter().any(|q| matches!(q.what, What::Hearth(_)) && q.lit && dist((q.x - b.x) as i64, (q.y - b.y) as i64) < 30);
    let light = LightSense { level: sky.level as u16, bright_from: sky.az as u16, firelit: lit };
    let air = AirSense { wind: w.wind_at(p, 0) as u16, from: w.weather.wind_from as u16, rain: w.rain_at(p) as u16, temp_dc: w.temp_dc(p) as i16 };
    let feed = Feed { felt_secs: (w.t - b.fed_at) as u32, events, body, light, air, danger: b.danger, danger_peak: b.peak, outcomes: b.outcomes.clone(), here: view.iter().filter(|v| w.resolve(v.0).is_some_and(|t| w.arrived(i, t))).map(|v| v.0).collect(),
        touch: if w.sw.touch && b.asleep { (0..w.bodies.len()).filter(|&j| { let o = &w.bodies[j]; j != i && o.alive && (o.x - b.x).abs() <= 1 && (o.y - b.y).abs() <= 1 && dist((o.x - b.x) as i64, (o.y - b.y) as i64) <= 1 }).map(|j| w.handle_of_body(j)).collect() } else { vec![] } };
    (feed, view, smelt)
}

/// Write back what a feed delivered.
pub fn delivered(w: &mut World, i: usize, view: Vec<(Handle, Felt, Look)>, smelt: [u16; 4]) {
    let t = w.t;
    let b = &mut w.bodies[i];
    b.seen = view; b.smelt = smelt; b.outcomes.clear(); b.moved = (0, 0); b.peak = Danger::default(); b.fed_at = t;
}

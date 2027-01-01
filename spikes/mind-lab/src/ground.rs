//! **Where to look for food** (`Config::new_ground`, WO34; store `wip/wo34/group1-food-design.md`).
//!
//! A hungry mind with nothing good beside it weighs three things: the food in sight, a walk to ground
//! it knows or doesn't know, and staying where it is. This part gives it the second.
//!
//! - **Grounds it fed on** (`Grounds::known`): cell, what it paid, when. Learnt from what eating
//!   yields (`Worth::got`); lowered when it sees the ground holds less.
//! - **Ground it has looked over** (`Grounds::looked`): cell, the best it saw from there, when.
//! - **Hope** (`Grounds::hope`): what it expects of ground it doesn't know, a running mean of what
//!   such ground turned out to hold. It fades back to the hope it was born with, so a mind that
//!   found nothing looks again some day.
//! - What it remembers of a ground fades towards hope, not towards nothing: old ground recovers.
//!
//! **A walk is worth** `(expected pay x a stay - what the walk burns - the fear of the place) / (the stay + the walk's time)`
//! (Charnov 1976 [S], with the walk's energy counted). Lying up burns the body's resting share, which
//! every choice burns, so it counts for nothing: a walk that wouldn't pay is no option, and the
//! animal stays. No rule sends it out or keeps it in.
//!
//! **Its pull is hunger's own**, as food in sight is scored, so it competes with rest, fear and home.
//! For minds with one appetite. Integers only.

use crate::mind::{Config, Mind, Sense, DESPERATE_AT, DESPERATE_PULL, EAT_AT, REST_YIELD_FROM, REST_YIELD_FULL, SWITCH_MARGIN, dist};
use crate::store::Store;

/// How the memory of a ground fades with the ticks since (`left`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Fade {
    /// Half gone every so many ticks, straight between halvings.
    Half(u32),
    /// `n / (n + age)`: half gone after `n` ticks, then ever slower.
    Slow(u32),
}
impl Fade {
    /// What is left after `age` ticks, per mille.
    pub fn left(self, age: u32) -> i64 {
        match self {
            Fade::Half(h) => {
                let h = h.max(1);
                let k = age / h;
                if k >= 10 { return 0; }
                let full = 1000i64 >> k;
                full - full * (age % h) as i64 / (2 * h as i64)
            }
            Fade::Slow(n) => { let n = n.max(1) as i64; 1000 * n / (n + age as i64) }
        }
    }
}

/// `Config::new_ground`: what a species is born with for it, set by the layer.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct NewGround {
    /// How long it expects to feed where it goes (ticks).
    pub stay: u32,
    /// How far it makes out food, in cells: nearer ground is judged by sight. New ground is looked for at twice this.
    pub sight: i32,
    pub fade: Fade,
    /// The hope it is born with, in the unit of `Worth`.
    pub hope: i64,
    /// After so many ticks a look at the same ground counts as a new one for its hope.
    pub again: u32,
}

/// What the senses say of walking (`Worth::trip`), at a think, for an animal that can go looking now.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Trip {
    /// What walking a cell burns, in the unit of `Worth` times ticks (today's snow in it).
    pub cost: i64,
    /// How long walking a cell takes, in thousandths of a tick.
    pub time: i64,
    /// Where its young wait to be fed, and how many cells from there it can go: it has to come back.
    pub home: Option<(i32, i32, i32)>,
    /// How far it makes out food now, in cells (0: it can't, so what it doesn't see teaches it nothing).
    pub sight: i32,
    /// The ground's size in cells.
    pub size: (i32, i32),
    /// A kind of food that comes and goes with the weather (worms after rain), if any: seeing it says
    /// nothing of what ground holds, so it teaches no hope and no memory, as `Worth::got` leaves it out.
    pub fleeting: Option<crate::mind::KindIx>,
}

/// What a mind keeps for `Config::new_ground`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Grounds {
    /// (x, y, what it paid, tick last fed there or seen worse), at most `GROUNDS_MAX`.
    pub known: Vec<(i32, i32, i64, u32)>,
    /// (x, y, the best in sight from there, tick), at most `GROUNDS_MAX`.
    pub looked: Vec<(i32, i32, i64, u32)>,
    /// Its hope and when it was last learnt; `None`: as born.
    pub hope: Option<(i64, u32)>,
    /// Where it is walking to look for food.
    pub trip: Option<(i32, i32)>,
    /// What the best walk would pay, as of the last think (0: none would).
    pub net: i64,
}
/// Grounds a mind keeps of each sort [U: as the wildlife layer kept: with 6 a deer's were full within a week].
pub const GROUNDS_MAX: usize = 16;
/// Of so many looks at unknown ground its hope is the running mean [U].
const HOPE_LOOKS: i64 = 8;
/// The foods in sight elsewhere the senses show at most; fewer shown, and there is nothing else.
const SHOWN: usize = 4;

const BEARINGS: [(i32, i32); 8] = [(1000, 0), (707, 707), (0, 1000), (-707, 707), (-1000, 0), (-707, -707), (0, -1000), (707, -707)];
/// `v` fading to `to`, with `left` per mille of it left.
fn fading(v: i64, to: i64, left: i64) -> i64 { to + (v - to) * left / 1000 }
fn apart(ax: i32, ay: i32, bx: i32, by: i32) -> i32 { (ax - bx).abs().max((ay - by).abs()) }

/// Put (`x`, `y`) into a full list in place of the entry worth least by `by`.
fn put(v: &mut Vec<(i32, i32, i64, u32)>, e: (i32, i32, i64, u32), by: impl Fn(&(i32, i32, i64, u32)) -> i64) {
    if v.len() < GROUNDS_MAX { v.push(e); return; }
    let j = (0..v.len()).min_by_key(|&j| (by(&v[j]), j)).unwrap();
    if by(&e) >= by(&v[j]) { v[j] = e; }
}

impl<S: Store> Mind<S> {
    /// What it hopes of ground it doesn't know, now.
    pub fn hope(&self, tick: u32) -> i64 {
        let Some(g) = self.cfg.new_ground else { return 0 };
        self.ground.hope.map_or(g.hope, |(h, t)| fading(h, g.hope, g.fade.left(tick.saturating_sub(t))))
    }
    /// Every tick: what eating paid here goes into its memory of the ground underfoot.
    pub(crate) fn ground_fed(&mut self, s: &Sense) {
        let Some(g) = self.cfg.new_ground else { return };
        let Some(x) = s.worth.as_ref().and_then(|w| w.got) else { return };
        let (at, x) = ((s.body.x, s.body.y), x.max(0));
        if let Some(e) = self.ground.known.iter_mut().find(|e| (e.0, e.1) == at) { e.2 = (e.2 * 7 + x) / 8; e.3 = s.tick; return; }
        let hope = self.hope(s.tick);
        put(&mut self.ground.known, (at.0, at.1, x, s.tick), |e| fading(e.2, hope, g.fade.left(s.tick.saturating_sub(e.3))));
    }
    /// At a think: what is in sight corrects its memory and teaches its hope, and it finds the best
    /// walk there is (`ground_pick`, `Grounds::net`).
    pub(crate) fn ground_look(&mut self, s: &Sense) {
        self.ground_pick = None;
        self.ground.net = 0;
        let Some(g) = self.cfg.new_ground else { return };
        let Some((of, trip)) = s.worth.as_ref().and_then(|w| w.trip.as_ref().map(|t| (&w.of, *t))) else { self.ground.trip = None; return };
        let (bx, by) = (s.body.x, s.body.y);
        if trip.sight > 0 {
            // What each food in sight pays there, the walk taken back off: (x, y, distance, pay).
            let all: Vec<(i32, i32, i32, i64, bool)> = of.iter().filter_map(|&(id, w)| s.seen.iter().find(|e| e.id == id).map(|e| {
                let d = apart(e.x, e.y, bx, by);
                (e.x, e.y, d, w.max(0) * (g.stay as i64 * 1000 + (d - 1).max(0) as i64 * trip.time) / (g.stay.max(1) as i64 * 1000), Some(e.kind) != trip.fleeting)
            })).collect();
            // (The senses show the best few, nearer ones first by so much: what isn't shown can't hold
            // more than this, times its distance and one.)
            let away: Vec<i64> = all.iter().filter(|e| e.2 > 0).map(|e| e.3 / (1 + e.2 as i64)).collect();
            let least = if away.len() < SHOWN { 0 } else { away.iter().copied().min().unwrap_or(0) + 1 };
            let lasting = || all.iter().filter(|e| e.4);
            for k in self.ground.known.iter_mut() {
                let d = apart(k.0, k.1, bx, by);
                if d == 0 || d > trip.sight { continue; }
                let there = lasting().filter(|e| (e.0, e.1) == (k.0, k.1)).map(|e| e.3).max().unwrap_or(least * (1 + d as i64));
                if there < k.2 { k.2 = there; k.3 = s.tick; }
            }
            // The ground round here is looked over: the best in sight.
            let best = lasting().map(|e| e.3).max().unwrap_or(0);
            let near = (g.sight / 2).max(0);
            let old = (0..self.ground.looked.len()).filter(|&j| apart(self.ground.looked[j].0, self.ground.looked[j].1, bx, by) <= near).min_by_key(|&j| (dist(self.ground.looked[j].0, self.ground.looked[j].1, bx, by), j));
            let new = old.is_none_or(|j| s.tick.saturating_sub(self.ground.looked[j].3) >= g.again);
            if new { let h = self.hope(s.tick); self.ground.hope = Some((h + (best - h) / HOPE_LOOKS, s.tick)); }
            match old {
                // (When it was looked over counts from the first look of the day, or standing there would never be a new one.)
                Some(j) => { let e = &mut self.ground.looked[j]; e.2 = best; if new { e.3 = s.tick; } }
                None => put(&mut self.ground.looked, (bx, by, best, s.tick), |e| e.3 as i64),
            }
        }
        if s.body.hunger < EAT_AT { self.ground.trip = None; return; }
        if self.ground.trip == Some((bx, by)) { self.ground.trip = None; }
        if let Some((x, y, net)) = self.best_walk(s, &g, &trip) { self.ground_pick = Some((x, y)); self.ground.net = net; }
    }
    /// The walk that would pay best, if any pays: (x, y, what it pays a tick). The one under way keeps
    /// a goal's margin; equal ones go by an order of the animal's own, so no direction is favoured.
    fn best_walk(&self, s: &Sense, g: &NewGround, t: &Trip) -> Option<(i32, i32, i64)> {
        let (bx, by) = (s.body.x, s.body.y);
        let left = |tick: u32| g.fade.left(s.tick.saturating_sub(tick));
        let hope = self.hope(s.tick);
        // What ground it hasn't fed on should pay: as it looked from nearest by, if it has looked it over.
        let unknown = |x: i32, y: i32| self.ground.looked.iter().filter(|e| apart(e.0, e.1, x, y) <= g.sight)
            .min_by_key(|e| (dist(e.0, e.1, x, y), std::cmp::Reverse(e.3), e.0, e.1)).map_or(hope, |e| fading(e.2, hope, left(e.3)));
        let mut best: Option<(i64, u64, i32, i32, i64)> = None;
        let mut weigh = |x: i32, y: i32, pays: i64, far: i32| {
            // (With young waiting: the way there and home again, less the way home from here.)
            let far = match t.home { Some((hx, hy, reach)) => { if dist(x, y, hx, hy) > reach { return; } (far + dist(x, y, hx, hy) - dist(bx, by, hx, hy)).max(0) } None => far } as i64;
            let stay = g.stay.max(1) as i64;
            let net = ((pays as i128 * stay as i128 - t.cost as i128 * far as i128 - self.fear_of(x, y) as i128) * 1000 / (stay as i128 * 1000 + t.time.max(0) as i128 * far as i128)) as i64;
            if net <= 0 { return; }
            let held = if self.ground.trip == Some((x, y)) { net.saturating_mul(1000 + SWITCH_MARGIN as i64) / 1000 } else { net };
            let own = crate::rng::hash(s.seed ^ self.who, x as u64, y as u64, 0x6d07);
            if best.is_none_or(|b| (held, own) > (b.0, b.1)) { best = Some((held, own, x, y, net)); }
        };
        for k in &self.ground.known {
            if apart(k.0, k.1, bx, by) > g.sight { weigh(k.0, k.1, fading(k.2, hope, left(k.3)), dist(k.0, k.1, bx, by)); }
        }
        let reach = 2 * g.sight;
        // (An animal that can go only so far from its young looks round them.)
        let (ox, oy) = match t.home { Some((hx, hy, r)) if r < i32::MAX => (hx, hy), _ => (bx, by) };
        for (dx, dy) in BEARINGS {
            let r = match t.home { Some((_, _, r)) => reach.min(r), None => reach };
            let (rx, ry) = (ox + dx * r / 1000, oy + dy * r / 1000);
            let (x, y) = (rx.clamp(0, (t.size.0 - 1).max(0)), ry.clamp(0, (t.size.1 - 1).max(0)));
            if apart(x, y, bx, by) < g.sight.max(1) || self.ground.known.iter().any(|k| (k.0, k.1) == (x, y)) { continue; }
            // (All bearings count as equally far, or rounding would favour the slanting ones.)
            let far = if (x, y) == (rx, ry) && (ox, oy) == (bx, by) { r } else { dist(x, y, bx, by) };
            weigh(x, y, unknown(x, y), far);
        }
        // The walk under way, to ground it doesn't know, is still one when its bearing has changed.
        if let Some((x, y)) = self.ground.trip {
            if (x, y) != (bx, by) && !self.ground.known.iter().any(|k| (k.0, k.1) == (x, y)) { weigh(x, y, unknown(x, y), dist(x, y, bx, by)); }
        }
        best.map(|b| (b.2, b.3, b.4))
    }
    /// What the fear of ground at a cell costs a stay there, in the unit of `Worth` times ticks: nothing until a mind can fear a place
    /// (the store's `danger-failure-design.md`), and then the same sum weighs it.
    fn fear_of(&self, _x: i32, _y: i32) -> i64 { 0 }
    /// Hunger's own pull goes to what pays more, the food in sight `sight` (id, x, y, score) or the
    /// best walk: what to compete with home, rest and the rest, and why. `pull`: how hunger's object
    /// pulls now. Desperate, the one it goes to has the floor any source has (`Config::desperate`).
    pub(crate) fn weigh_walk(&self, s: &Sense, sight: Option<(u32, i32, i32, i32)>, pull: i32, bar: i64, rest_on: bool) -> (Option<(u32, i32, i32, i32)>, String) {
        let need = s.body.hunger;
        if need < EAT_AT || self.yields_to_rest(self.faded(need), rest_on) { return (sight, String::new()); }
        let far = |x: i32, y: i32| { let wc = self.cfg.walk_cost as i64; if wc <= 0 { 1000 } else { wc * 1000 / (wc + dist(x, y, s.body.x, s.body.y) as i64) } };
        let share = |w: i64| if w >= bar || bar <= 0 { 1000 } else { (w.max(0) as i128 * 1000 / bar as i128) as i64 };
        // (As `desperate_floors`.)
        let floor = if !self.cfg.desperate || need < DESPERATE_AT { 0 } else {
            let rest = if !self.cfg.desperate_rest || (self.cfg.harm_walk && self.cfg.harm1 && need > 1000) { 1000 } else { 1000 - ((self.mods.fatigue - REST_YIELD_FROM) as i64 * 1000 / (REST_YIELD_FULL - REST_YIELD_FROM) as i64).clamp(0, 1000) };
            DESPERATE_PULL * ((need.min(if self.cfg.harm1 { i32::MAX } else { 1000 }) - DESPERATE_AT) as i64 * 1000 / (1000 - DESPERATE_AT) as i64).max(1) / 1000 * rest / 1000
        };
        let lift = |t: i32, x: i32, y: i32, q: i64| (t as i64).max(floor * (1000 + far(x, y)) / 2000 * q / 1000).min(i32::MAX as i64) as i32;
        let seen = sight.map(|(id, x, y, t)| { let w = self.forage_seen_worth(s, id, x, y).map(|w| w.1); ((id, x, y, lift(t, x, y, w.map_or(1000, share))), w) });
        let Some((x, y)) = self.ground_pick else { return (seen.map(|x| x.0), String::new()) };
        let net = self.ground.net;
        let q = share(net);
        let mut t = lift((pull.max(0) as i64 * q / 1000) as i32, x, y, q);
        if self.ground.trip == Some((x, y)) { t = (t as i64 * (1000 + SWITCH_MARGIN) as i64 / 1000).min(i32::MAX as i64) as i32; }
        let stays = match seen { Some((_, Some(w))) => w >= net, Some((e, None)) => e.3 >= t, None => false };
        let said = |by: &str| format!("a walk to ({x}, {y}) would pay {net}, expected {bar}{by}");
        match seen {
            Some((e, w)) if stays => (Some(e), said(&w.map_or(String::from(": less than what I see"), |w| format!(": less than the {w} I see")))),
            _ => (Some((WALK, x, y, t)), said("")),
        }
    }
}
/// The id `weigh_walk` gives a walk: no thing seen has it.
pub(crate) const WALK: u32 = u32::MAX;

/// Only when on: minds without it keep their pinned hashes.
pub(crate) fn hash_config<H: std::hash::Hasher>(c: &Config, h: &mut H) {
    use std::hash::Hash;
    if let Some(g) = c.new_ground { 0x0180u16.hash(h); g.hash(h); }
    if c.thin_food { 0x0181u16.hash(h); }
    if let Some(q) = c.quarter { 0x0183u16.hash(h); q.hash(h); }
    if c.keep_seen { 0x0185u16.hash(h); }
}

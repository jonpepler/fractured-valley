//! **How an animal walks the ground it has chosen to hunt** (`Config::quarter`, WO34; store `wip/wo34/hunting-is-walking-design.md`).
//!
//! A habit it is born with, running under the choice `choose` has made: which patch, and when to leave it, stay that choice's. The mind hands the
//! body one short leg at a time over the patch. Any other act drops the leg.
//!
//! - It goes by what the animal knows: the ground it walked over itself (its last `LEGS_MAX` legs), and what it smells near by, which the
//!   layer gives it.
//! - Legs bend and may cross. They never go in rows: of a few ways on, each of a length of its own, it takes the one that promises most, give or
//!   take.
//! - Its chance is a hash of the mind's own seed and the leg's number, so nothing else in the mind draws differently for it.
//!
//! Places are in the layer's own fine unit, not in cells. Integers only.

use crate::{mind::Mind, rng::hash, store::Store};

/// `Config::quarter`: what a species is born with for it, set by the layer.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Quarter {
    /// The shortest and the longest leg.
    pub leg: (i32, i32),
    /// The furthest it turns from one leg to the next, in sixteenths of a circle, unless there is no other way on.
    pub turn: i32,
    /// For how long it keeps off ground it walked over (ticks).
    pub keep: u32,
    /// Ground this near its own track counts as walked over.
    pub near: i32,
}

/// A stretch it walked, or walks: from, to, and when it set out.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Leg { pub from: (i32, i32), pub to: (i32, i32), pub at: u32 }

/// What a mind keeps for `Config::quarter`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Legs {
    /// The food it is after and the leg under way.
    pub now: Option<(u32, Leg)>,
    /// The legs before it, the oldest first, at most `LEGS_MAX`.
    pub past: Vec<Leg>,
    /// Legs begun in its life.
    pub n: u32,
}
/// Legs a mind remembers [U].
pub const LEGS_MAX: usize = 8;

/// A sixteenth of a circle at a time, per mille.
const ROUND: [(i64, i64); 16] = [(1000, 0), (924, 383), (707, 707), (383, 924), (0, 1000), (-383, 924), (-707, 707), (-924, 383), (-1000, 0), (-924, -383), (-707, -707), (-383, -924), (0, -1000), (383, -924), (707, -707), (924, -383)];

/// How far (squared) `p` lies from the stretch `l`.
fn off(p: (i32, i32), l: &Leg) -> i64 {
    let (ax, ay, px, py) = (l.from.0 as i64, l.from.1 as i64, p.0 as i64, p.1 as i64);
    let (dx, dy) = (l.to.0 as i64 - ax, l.to.1 as i64 - ay);
    let len = dx * dx + dy * dy;
    let t = if len == 0 { 0 } else { (((px - ax) * dx + (py - ay) * dy) * 1000 / len).clamp(0, 1000) };
    let (ex, ey) = (px - ax - dx * t / 1000, py - ay - dy * t / 1000);
    ex * ex + ey * ey
}

impl<S: Store> Mind<S> {
    /// Where the body goes now, hunting `food` over the ground `area` (its least and greatest corner, both in it) from `at`. `step`: how far it goes
    /// in a tick; a leg with less than that left is done. `smell`: what it makes out of a spot near by, 0 to 1000.
    /// `None` without `Config::quarter`.
    pub fn next_leg(&mut self, tick: u32, food: u32, at: (i32, i32), area: ((i32, i32), (i32, i32)), step: i32, smell: impl Fn((i32, i32)) -> i64) -> Option<(i32, i32)> {
        let q = self.cfg.quarter?;
        let far = |a: (i32, i32), b: (i32, i32)| { let (dx, dy) = (a.0 as i64 - b.0 as i64, a.1 as i64 - b.1 as i64); dx * dx + dy * dy };
        let inside = |p: (i32, i32)| p.0 >= area.0.0 && p.0 <= area.1.0 && p.1 >= area.0.1 && p.1 <= area.1.1;
        if let Some((f, l)) = self.legs.now {
            if f == food && inside(l.to) && far(at, l.to) >= step as i64 * step as i64 { return Some(l.to); }
            self.leg_done(at);
        }
        let n = self.legs.n;
        let roll = |k: u64, m: i64| (hash(self.who, n as u64, k, 0x0183) % m.max(1) as u64) as i64;
        // The way it was going; the first leg goes any way.
        let was = self.legs.past.last().filter(|l| tick.saturating_sub(l.at) < q.keep && l.to != l.from).map(|l| {
            let (dx, dy) = ((l.to.0 - l.from.0) as i64, (l.to.1 - l.from.1) as i64);
            (0..16).max_by_key(|&j| (ROUND[j].0 * dx + ROUND[j].1 * dy, std::cmp::Reverse(j))).unwrap() as i32
        });
        let spot = |j: i32| {
            let len = q.leg.0 as i64 + roll(j as u64, (q.leg.1 - q.leg.0) as i64 + 1);
            let (cx, cy) = ROUND[j as usize];
            ((at.0 as i64 + cx * len / 1000) as i32, (at.1 as i64 + cy * len / 1000) as i32)
        };
        let past = || self.legs.past.iter().filter(|l| tick.saturating_sub(l.at) < q.keep);
        let near = (q.near.max(1) as i64).pow(2);
        // What a spot promises: what it smells there, less for ground it walked over, give or take a quarter.
        let good = |p: (i32, i32), j: i32| {
            let fresh = past().map(|l| off(p, l) * 1000 / near).min().unwrap_or(1000).min(1000);
            (smell(p).clamp(0, 1000) + 100) * (fresh + 100) * (750 + roll(100 + j as u64, 501)) / 1000
        };
        let best = |ways: &mut dyn Iterator<Item = i32>| ways.map(|j| (j, spot(j))).filter(|&(_, p)| inside(p)).max_by_key(|&(j, p)| (good(p, j), roll(200 + j as u64, 1 << 20), j)).map(|x| x.1);
        let ahead = was.and_then(|w| best(&mut (-q.turn..=q.turn).map(|d| (w + d).rem_euclid(16))));
        // (No way on within its turn: any way. None at all, at the patch's edge or outside it: in over the ground, to a spot of its own.)
        let to = ahead.or_else(|| best(&mut (0..16))).unwrap_or_else(|| {
            let of = |lo: i32, hi: i32, k: u64| lo + roll(k, (hi - lo).max(0) as i64 + 1) as i32;
            (of(area.0.0, area.1.0, 300), of(area.0.1, area.1.1, 301))
        });
        self.legs.n = n.wrapping_add(1);
        self.legs.now = Some((food, Leg { from: at, to, at: tick }));
        Some(to)
    }
    /// The leg under way ends here: done, or the mind chose something else.
    pub fn leg_done(&mut self, at: (i32, i32)) {
        let Some((_, l)) = self.legs.now.take() else { return };
        if self.legs.past.len() >= LEGS_MAX { self.legs.past.remove(0); }
        self.legs.past.push(Leg { to: at, ..l });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mind::Temperament;
    fn mind(seed: u64) -> Mind<crate::store::Runtime> {
        let mut m = Mind::new(&crate::fox::found::species(&crate::fox::world::World::valley(crate::fox::scenarios::SEED)).species, Temperament::MEDIUM, seed);
        m.cfg.quarter = Some(Quarter { leg: (1_000, 2_400), turn: 3, keep: 2_880, near: 400 });
        m
    }
    const AREA: ((i32, i32), (i32, i32)) = ((6_400, 6_400), (9_599, 9_599));
    fn walk(m: &mut Mind<crate::store::Runtime>, ticks: u32, smell: impl Fn((i32, i32)) -> i64 + Copy) -> Vec<(i32, i32)> {
        let mut at = (8_000, 8_000);
        (0..ticks).map(|t| {
            let to = m.next_leg(t, 7, at, AREA, 600, smell).unwrap();
            let (dx, dy) = ((to.0 - at.0) as i64, (to.1 - at.1) as i64);
            let d = ((dx * dx + dy * dy) as f64).sqrt().max(1.0);
            let s = 600f64.min(d) / d;
            at = (at.0 + (dx as f64 * s) as i32, at.1 + (dy as f64 * s) as i32);
            at
        }).collect()
    }
    /// It keeps moving, stays on the ground it chose, and covers most of it; two animals go two ways.
    #[test]
    fn a_hunter_walks_all_over_the_ground_it_chose() {
        let (mut a, mut b) = (mind(1), mind(2));
        let (p, q) = (walk(&mut a, 200, |_| 500), walk(&mut b, 200, |_| 500));
        assert_ne!(p, q);
        let mut tiles = std::collections::BTreeSet::new();
        for w in p.windows(2) { let d = (((w[1].0 - w[0].0) as f64).powi(2) + ((w[1].1 - w[0].1) as f64).powi(2)).sqrt(); assert!(d > 590.0, "{w:?}"); }
        for &(x, y) in &p { assert!((6_400..9_600).contains(&x) && (6_400..9_600).contains(&y)); tiles.insert((x / 800, y / 800)); }
        assert!(tiles.len() >= 14, "{} tiles of 16", tiles.len());
        assert!(a.legs.past.len() == LEGS_MAX);
    }
    /// It spends more of its walk where it smells more.
    #[test]
    fn it_goes_where_it_smells_most() {
        let left = |s: fn((i32, i32)) -> i64| (1..=6).map(|k| walk(&mut mind(k), 200, s).iter().filter(|p| p.0 < 8_000).count()).sum::<usize>();
        let (rich, even) = (left(|p| if p.0 < 8_000 { 900 } else { 50 }), left(|_| 500));
        assert!(rich > even * 5 / 4, "{rich} of 1200 on the rich side, {even} when both are the same");
    }
    #[test]
    fn without_the_habit_there_is_no_leg() { let mut m = mind(1); m.cfg.quarter = None; assert_eq!(m.next_leg(0, 7, (0, 0), AREA, 600, |_| 0), None); assert_eq!(m.legs, Legs::default()); }
}

//! A person's still postures (WO24): stoop, kneel, sit on the ground and
//! lie down, through `Act::Posture` as a quadruped's (`wild`), with the
//! same outcomes (`Posed(p)` once settled, `Interrupted` if a new act comes
//! first).
//!
//! - [`Posture::Stoop`]: standing, the trunk bent forward ~50°, knees a
//!   little bent (as a person looks at something on the ground).
//! - [`Posture::Kneel`]: on both knees, the shins and the tops of the feet
//!   on the ground behind, the trunk upright.
//! - [`Posture::Sit`]: on the ground, legs out forward, the trunk upright.
//! - [`Posture::Lie`]: on the back along its heading, legs forward, the
//!   head behind where it sat.
//!
//! ## Getting down and up (`Mode::Rest`, [`Resting`])
//!
//! Each takes time to get into ([`Posture::down_ticks`]) and out of
//! ([`Posture::up_ticks`]), and the body's centre of mass goes down by
//! [`Posture::drop_permille`] of the hip height, and back up, linearly
//! over those ticks (integer: the drop at tick `t` of `n` is
//! `from + (to − from)·t/n`, so it ends exactly on `to`). The soles don't
//! move. The change in potential energy is booked exactly, tick by tick,
//! in the body's own books as gravity's work (`Body::gravity_work`), as
//! `Body::lift` books a step: going down, `2·m·G·dz` q to heat (the legs
//! brake it) and the store pays half as much again (negative work is
//! cheap, as `wild`'s lying down); going up, the store pays the work and
//! three times it as heat (muscle ~25 % efficient doing positive work;
//! Smith, Barclay & Loiselle 2005, as `wild` cites). A store that can't
//! pay a tick of rising holds where it is that tick.
//!
//! One posture to another goes straight there (sit → lie, lie → sit), the
//! time scaled by the part of the drop it covers. Anything else first
//! stands up: `Act::Stand` (the outcome is `Up` once on its feet) or
//! `Act::WalkTo` (walking once up, no outcome then). Other acts (climb,
//! hug, carry, eat) are `Refused` until it stands. A posture cut short
//! before it settled ends `Interrupted`.
//!
//! **Room.** Kneeling, sitting and lying need the ground along the heading
//! open over a support where the body will be ([`room`]): else `Refused`.
//! Soft plants (grass, moss, leaves: [`crate::ground::soft`]) are no obstacle:
//! the body goes down through them to the firm ground they grow on, up to
//! [`crate::ground::PRESS`] below its soles if it stood on top of them, and
//! that further way is booked with the rest of the drop. It rests on the
//! highest ground along it ([`sink`]): one stone as high as the tips, or one
//! spot with nothing firm under it, keeps it up on them. Settled below its
//! soles, it is what bears it that holds it up, not the tips it stood on.
//! Known gaps: one who dies lying in grass is laid on top of it (`die`), and
//! one who faints sitting or kneeling in it has the legs start under the hips
//! (`collapse`); a hedge or a hut's wall of nothing but leaves stops nobody
//! lying down; the plants aren't left flattened.
//!
//! **Loads** ([`loads`]). Getting down, getting up and stooping, the
//! weight is on the feet as standing (`lib::loads`). Settled, it goes on
//! the support cells under the points that bear it, found as it got down
//! ([`Resting::under`]), by shares from Dempster's segment masses (Winter
//! 2009, *Biomechanics and Motor Control of Human Movement*, 4th ed.,
//! Table 4.1: head and neck 8.1 %, trunk 49.7 %, each arm 5.0 %, thigh
//! 10.0 %, leg 4.65 %, foot 1.45 % of body mass) [U: how the segments
//! split over the points]:
//! - kneel: knees 850 ‰, shins 100 ‰ (the two legs, 9.3 %), feet 50 ‰
//!   (the two feet, 2.9 %);
//! - sit: buttocks 850 ‰, heels 150 ‰ (about half the legs' weight);
//! - lie: head 80 ‰, back and arms 360 ‰, buttocks 400 ‰, legs and heels
//!   160 ‰.
//!
//! A point with no support takes no share (the others take it in
//! proportion); every tick sums to exactly the weight (remainder µN to the
//! first points).
//!
//! **Resting cost** ([`rate_permille`]): settled, `tee::resting_q` (BMR +
//! N') is scaled by the posture's rate, ‰ of standing (standing is the
//! rate fv-body has always paid, so standing and walking are unchanged):
//! - standing is 5.7 ± 1.2 % above sitting (22 young adults, 10 min,
//!   ventilated hood; Miles-Chan et al. 2013, PLoS ONE 8:e65827,
//!   doi:10.1371/journal.pone.0065827): sit = 1000/1.057 = **946**;
//! - sitting is within 2 % of lying, not significantly different (19
//!   adults; Miles-Chan et al. 2014, Clin Nutr 33:175–178,
//!   doi:10.1016/j.clnu.2013.11.009): lie = 946/1.02 = **927** (standing
//!   1.08 × lying, at the low end of the 1.1–1.2 × of activity tables);
//! - kneeling, the trunk upright on a narrow base, as sitting and a
//!   little over it, **950** [U];
//! - stooping, the trunk's weight held forward of the hips by the back
//!   extensors, above standing, **1150** [U: no measurement of quiet
//!   stooping found; trunk flexion is the classic costly work posture].
//!
//! ## A take at the feet
//!
//! `Act::Take` of a cell at floor level ([`at_feet`]: its top within
//! [`FLOOR_HIGH`] of the soles) by a standing person kneels first: the
//! take is judged as ever (`eat::take`: reach, a free hand, matter there,
//! the store; the body turns to it), then it kneels, takes it from the
//! kneel (the reach, grasp and return of `eat`), and stands up; `Took`
//! (or `Refused`) once on its feet. No room to kneel: the stooping take of
//! `eat`, as before. A person already kneeling takes from the kneel and
//! stays kneeling (`Took` when the hand is back); one stooping, sitting or
//! lying goes to the kneel for it, and stands up after.

use crate::body::*;
use crate::units::*;
use crate::walk;
use crate::wild::Posture;
use fv_core::sim::Sim;
use fv_core::world::World;

/// Where a rest is.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub enum Stage {
    /// Going to the posture (down, or up from a lower one).
    Settle,
    /// Settled in it.
    Hold,
    /// Getting up to stand, then [`Resting::then`].
    Rise,
}

/// What a body does once it has got up.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub enum Then {
    /// Stands (`Up`, or the take's outcome).
    Stand,
    /// Walks to `goal` at `speed`, µm/tick.
    Walk { goal: [i64; 2], speed: i64 },
}

/// A person in a posture, or getting into or out of one.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Resting {
    /// The posture it is in or going to.
    pub posture: Posture,
    /// The posture it came from (`None`: standing), for the drawing.
    pub from: Option<Posture>,
    pub stage: Stage,
    /// Ticks into the stage, and the stage's length (Hold: 0).
    pub t: u32,
    pub n: u32,
    /// The centre of mass's drop below standing, µm: at the stage's start,
    /// and now (booked).
    pub low0: i64,
    pub low: i64,
    /// The support cells under the points that bear it settled
    /// ([`Posture::points`]), found as it got down.
    pub under: [Option<[i64; 3]>; 4],
    pub then: Then,
    /// A take from the kneel: under way (`tick < total`), or done (its
    /// outcome given at the end of the rise when `up_after`).
    pub take: Option<crate::eat::Taking>,
    /// Stand up once the take is done (a take at the feet from standing).
    pub up_after: bool,
}

impl Resting {
    pub fn settled(&self) -> bool { self.stage == Stage::Hold }
}

/// A cell's top within this of the soles is at the feet, µm (20 cm).
pub const FLOOR_HIGH: i64 = 200_000;

impl Posture {
    /// A person's postures.
    pub const PERSON: [Posture; 4] = [Posture::Stoop, Posture::Kneel, Posture::Sit, Posture::Lie];
    /// A person's posture (as against a quadruped's).
    pub fn person(self) -> bool { matches!(self, Posture::Stoop | Posture::Kneel | Posture::Sit | Posture::Lie) }
    /// How far the centre of mass goes down from standing, ‰ of hip height
    /// [U: from the drawn poses with Winter's segment masses (module docs);
    /// standing, the centre is ~0.94 m up at 1.7 m]: stoop ~0.23 m, kneel
    /// ~0.40 m, sit ~0.66 m, lie ~0.86 m at a 0.9 m hip height.
    pub fn person_drop_permille(self) -> i64 {
        match self { Posture::Stoop => 250, Posture::Kneel => 440, Posture::Sit => 730, Posture::Lie => 950, _ => 0 }
    }
    /// Ticks to get down into it from standing [U]: 0.6 s, 1.2 s, 2 s, 3 s.
    pub fn down_ticks(self) -> u32 { match self { Posture::Stoop => 12, Posture::Kneel => 24, Posture::Sit => 40, Posture::Lie => 60, _ => 1 } }
    /// Ticks to get up from it to standing [U]: 0.6 s, 1.2 s, 2.5 s, 3.5 s
    /// (rising from the floor is slower than getting down to it).
    pub fn up_ticks(self) -> u32 { match self { Posture::Stoop => 12, Posture::Kneel => 24, Posture::Sit => 50, Posture::Lie => 70, _ => 1 } }
    /// The points that bear the weight settled: (µm along the heading
    /// from the soles' point, share ‰). Empty: on the feet (stoop).
    pub fn points(self) -> &'static [(i64, i64)] {
        match self {
            Posture::Kneel => &[(150_000, 850), (-75_000, 100), (-300_000, 50)],
            Posture::Sit => &[(-150_000, 850), (750_000, 150)],
            Posture::Lie => &[(-850_000, 80), (-500_000, 360), (-150_000, 400), (750_000, 160)],
            _ => &[],
        }
    }
    /// The stretch along the heading the body needs open, µm (from, to), on
    /// the reference person ([`Build::scaled`] for another).
    pub fn reach(self) -> Option<(i64, i64)> {
        match self {
            Posture::Kneel => Some((-350_000, 200_000)),
            Posture::Sit => Some((-250_000, 850_000)),
            Posture::Lie => Some((-950_000, 850_000)),
            _ => None,
        }
    }
}

/// The settled resting rate, ‰ of standing (module docs).
pub fn posture_rate(p: Posture) -> i128 {
    match p { Posture::Stoop => 1150, Posture::Kneel => 950, Posture::Sit => 946, Posture::Lie => 927, _ => 1000 }
}

/// The resting rate a body pays now, ‰ of standing: its posture's,
/// settled; else 1000.
pub fn rate_permille(b: &Body) -> i128 {
    match &b.mode { Mode::Rest(r) if r.settled() => posture_rate(r.posture), _ => 1000 }
}

/// Whether `b` lies settled (for the heat it gives the air over it).
pub fn lying(b: &Body) -> bool { matches!(&b.mode, Mode::Rest(r) if r.settled() && r.posture == Posture::Lie) }

/// The drop for posture `p`, µm.
pub fn drop(b: &Body, p: Posture) -> i64 { b.build.leg * p.person_drop_permille() / 1000 }

/// A point `along` µm ahead of the soles' point on the heading.
fn ahead(b: &Body, along: i64) -> [i64; 2] { [b.pos[0] + b.facing[0] * along / 1000, b.pos[1] + b.facing[1] * along / 1000] }

/// The support cell under a point: the firm ground there under any soft
/// plants ([`crate::ground::bed`]), or else what a foot would stand on, within a
/// stand's search of the soles' row.
fn support_at(b: &Body, w: &World, at: [i64; 2]) -> Option<[i64; 3]> {
    use crate::ground::{bed, inside_xy, open, support};
    let c = [at[0].div_euclid(CELL), at[1].div_euclid(CELL)];
    if !inside_xy(w, c[0], c[1]) { return None }
    let (r, under) = (cells_floor(walk::STAND_SEARCH), b.feet_cell()[2] - 1);
    // (In dense plants with nothing firm under them there is no resting.)
    let foot = || open(w, [c[0], c[1], under + 1]).then(|| support(w, c[0], c[1], under, r, r)).flatten();
    bed(w, c[0], c[1], under, r).or_else(foot).map(|z| [c[0], c[1], z])
}

/// The points along the heading posture `p` needs, each half a cell on.
fn along(b: &Body, p: Posture) -> impl Iterator<Item = [i64; 2]> + '_ {
    let (a, z) = p.reach().map_or((0, -1), |(a, z)| (b.build.scaled(a), b.build.scaled(z)));
    let step = (CELL / 2).max(1);
    (0..).map(move |k| a + k * step).take_while(move |s| *s <= z).map(|s| ahead(b, s))
}

/// How far below its soles a body in posture `p` comes to rest, µm: on the
/// highest of the ground along it, so none where any of that is level with them.
pub fn sink(b: &Body, w: &World, p: Posture) -> i64 {
    along(b, p).filter_map(|at| support_at(b, w, at)).map(|c| b.pos[2] - crate::ground::top_um(c[2])).min().unwrap_or(0).max(0)
}

/// How much of a drop `low` in posture `p` was the way down through grass, µm, if it had settled
/// there: no more than the ground there lets it be, so none on bare ground.
pub fn had(b: &Body, w: &World, p: Posture, low: i64) -> i64 { (low - drop(b, p)).clamp(0, sink(b, w, p)) }

/// How much of a rest's drop so far is the way down through grass, µm: settled, all it went
/// beyond its posture's own drop; on the way, in proportion, from what it had to what it goes to.
/// None on bare ground, unless that has itself just given way. (Reckoned from the grass as it is now: if that has burnt away on the way
/// down, or the way down was broken off for the way up, less than was booked.)
fn sunk_by(b: &Body, w: &World, r: &Resting) -> i64 {
    let part = match r.stage {
        Stage::Hold => r.low - drop(b, r.posture),
        Stage::Settle => {
            let a = r.from.map_or(0, |p| had(b, w, p, r.low0));
            a + (sink(b, w, r.posture) - a) * r.t as i64 / r.n.max(1) as i64
        }
        Stage::Rise => (had(b, w, r.posture, r.low0) as i128 * r.low as i128 / r.low0.max(1) as i128) as i64,
    };
    part.clamp(0, r.low.max(0))
}

/// How far below its soles a settled body rests, µm ([`sink`], as it settled).
pub fn sunk(b: &Body) -> i64 { match &b.mode { Mode::Rest(r) if r.settled() => (r.low - drop(b, r.posture)).max(0), _ => 0 } }

/// Whether there is room for posture `p` where the body stands: every
/// half cell along [`Posture::reach`], open or soft in the soles' row and
/// over a support within a stand's search.
pub fn room(b: &Body, w: &World, p: Posture) -> bool {
    let row = b.feet_cell()[2];
    along(b, p).all(|at| {
        let c = [at[0].div_euclid(CELL), at[1].div_euclid(CELL), row];
        crate::ground::inside_xy(w, c[0], c[1]) && crate::ground::yields(w, c) && support_at(b, w, at).is_some()
    })
}

/// The support cells under posture `p`'s points.
fn under_cells(b: &Body, w: &World, p: Posture) -> [Option<[i64; 3]>; 4] {
    let mut out = [None; 4];
    for (k, &(along, _)) in p.points().iter().enumerate() { out[k] = support_at(b, w, ahead(b, b.build.scaled(along))) }
    out
}

/// Ticks to go from a drop of `low0` µm (less any way down through grass: [`sunk_by`]) to
/// posture `to` (`None`: standing), the time scaled by the part of the way it
/// covers. As on bare ground, however far it goes down through grass.
fn ticks(b: &Body, from: Option<Posture>, low0: i64, to: Option<Posture>) -> u32 {
    let target = to.map_or(0, |p| drop(b, p));
    let n = if target >= low0 {
        let p = to.unwrap_or(Posture::Stoop);
        if target == 0 { 1 } else { p.down_ticks() as i64 * (target - low0) / target }
    } else {
        let p = from.unwrap_or(Posture::Lie);
        p.up_ticks() as i64 * (low0 - target) / low0.max(1)
    };
    n.max(1) as u32
}

/// Start posture `p` from standing (the caller has ended what came
/// before). `Refused` with no room.
pub fn start(b: &mut Body, w: &World, p: Posture) -> Option<Outcome> {
    b.set_velocity_muscle([0; 3]);
    walk::stand_feet(b, w);
    if !room(b, w, p) { b.mode = Mode::Stand; return Some(Outcome::Refused) }
    let n = ticks(b, None, 0, Some(p));
    b.mode = Mode::Rest(Resting {
        posture: p, from: None, stage: Stage::Settle, t: 0, n, low0: 0, low: 0, under: under_cells(b, w, p), then: Then::Stand, take: None, up_after: false,
    });
    None
}

/// Whether cell `c` is at the feet of a standing body (module docs).
pub fn at_feet(b: &Body, c: [i64; 3]) -> bool { (c[2] + 1) * CELL - b.pos[2] <= b.build.sized(FLOOR_HIGH) }

/// A take at the feet by a standing person (module docs): judged and
/// turned to as `eat::take`, then it kneels first. No room to kneel: the
/// stooping take.
pub fn take_kneeling(b: &mut Body, c: [i64; 3], hand: usize, sim: &mut Sim) -> Option<Outcome> {
    let r = crate::eat::take(b, c, hand, sim);
    if r.is_some() { return r }
    let Mode::Take(t) = b.mode.clone() else { return r };
    if !room(b, &sim.world, Posture::Kneel) { return None }
    let p = Posture::Kneel;
    b.mode = Mode::Rest(Resting {
        posture: p, from: None, stage: Stage::Settle, t: 0, n: ticks(b, None, 0, Some(p)), low0: 0, low: 0,
        under: under_cells(b, &sim.world, p), then: Then::Stand, take: Some(t), up_after: true,
    });
    None
}

/// Begin getting up, then `then`.
fn rise(b: &Body, w: &World, r: &mut Resting, then: Then) {
    if r.stage != Stage::Rise {
        r.n = ticks(b, Some(r.posture), r.low - sunk_by(b, w, r), None);
        r.stage = Stage::Rise;
        r.t = 0;
        r.low0 = r.low;
    }
    r.then = then;
}

/// A take under way is cut short: `Interrupted`, and `Took` if the hand
/// holds it already; a finished one waiting for the rise gives its
/// outcome now.
fn cut_take(r: &mut Resting, pending: &mut Vec<(u64, Outcome)>, id: u64) {
    if let Some(t) = r.take.take() {
        if t.tick < t.total() { pending.push((id, Outcome::Interrupted)) }
        if t.took > 0 { pending.push((id, Outcome::Took { mass: t.took })) } else if t.tick >= t.total() { pending.push((id, Outcome::Refused)) }
    }
    r.up_after = false;
}

/// An act for a person in `Mode::Rest` (module docs).
pub fn act(b: &mut Body, act: &crate::Act, sim: &mut Sim, pending: &mut Vec<(u64, Outcome)>) -> Option<Outcome> {
    use crate::Act;
    let Mode::Rest(mut r) = b.mode.clone() else { return None };
    let id = b.id;
    let busy = matches!(&r.take, Some(t) if t.tick < t.total());
    let out = match *act {
        Act::Posture(p) if p.person() => {
            if busy { return Some(Outcome::Refused) }
            if r.posture == p && r.stage != Stage::Rise { return r.settled().then_some(Outcome::Posed(p)) }
            if !room(b, &sim.world, p) { return Some(Outcome::Refused) }
            cut_take(&mut r, pending, id);
            if r.stage == Stage::Settle { pending.push((id, Outcome::Interrupted)) }
            r = go(b, &sim.world, &r, p);
            None
        }
        Act::Stand | Act::WalkTo { .. } => {
            cut_take(&mut r, pending, id);
            if r.stage == Stage::Settle { pending.push((id, Outcome::Interrupted)) }
            let then = match *act { Act::WalkTo { goal, speed } => Then::Walk { goal, speed }, _ => Then::Stand };
            rise(b, &sim.world, &mut r, then);
            None
        }
        Act::Take { cell, hand } if r.posture == Posture::Kneel && r.settled() && r.take.is_none() => {
            // Judged as from standing; the body may turn (the support
            // under the knees found again).
            let facing = b.facing;
            b.mode = Mode::Stand;
            let o = crate::eat::take(b, cell, hand, sim);
            let t = match &b.mode { Mode::Take(t) => Some(t.clone()), _ => None };
            if b.facing != facing { r.under = under_cells(b, &sim.world, r.posture) }
            if t.is_some() { r.take = t; r.up_after = false }
            b.mode = Mode::Rest(r);
            return o;
        }
        // A take at the feet from another posture: to the kneel first, the
        // take judged now (as from standing), up again after it.
        Act::Take { cell, hand } if !busy && at_feet(b, cell) && room(b, &sim.world, Posture::Kneel) => {
            let saved = b.clone();
            b.mode = Mode::Stand;
            let o = crate::eat::take(b, cell, hand, sim);
            let Mode::Take(t) = b.mode.clone() else { *b = saved; return o };
            // It may have turned: room to kneel that way too.
            if !room(b, &sim.world, Posture::Kneel) { *b = saved; return Some(Outcome::Refused) }
            cut_take(&mut r, pending, id);
            if r.stage == Stage::Settle { pending.push((id, Outcome::Interrupted)) }
            r = Resting { take: Some(t), up_after: true, ..go(b, &sim.world, &r, Posture::Kneel) };
            None
        }
        _ => return Some(Outcome::Refused),
    };
    b.mode = Mode::Rest(r);
    out
}

/// From where a rest is now straight to posture `p`.
fn go(b: &Body, w: &World, r: &Resting, p: Posture) -> Resting {
    let from = Some(r.posture);
    Resting {
        posture: p, from, stage: Stage::Settle, t: 0, n: ticks(b, from, r.low - sunk_by(b, w, r), Some(p)), low0: r.low, low: r.low,
        under: under_cells(b, w, p), then: Then::Stand, take: None, up_after: false,
    }
}

/// Spend up to `q` of the store as heat.
fn pay(b: &mut Body, q: i128) { let q = q.min(b.store.max(0)); if q > 0 { b.burn(q) } }

/// One tick of a rest. Its footing gone, it falls (`Interrupted` if not
/// settled).
pub fn step(b: &mut Body, sim: &mut Sim) -> Option<Outcome> {
    let Mode::Rest(mut r) = b.mode.clone() else { return None };
    // (Settled, its weight is off its feet: once what bore half of it or more has gone, a
    // seat burnt away or a branch that broke, its heels don't hold it up.)
    let bore = |gone: bool| r.posture.points().iter().zip(r.under.iter()).filter(|(_, c)| c.is_some_and(|c| !gone || !crate::ground::solid(&sim.world, c))).map(|(p, _)| p.1).sum::<i64>();
    // (Settled below its soles, down through grass, its feet hold nothing up either.)
    let on_feet = !(r.settled() && sunk(b) > 0);
    if on_feet && !crate::supported(b, &sim.world) || r.settled() && bore(false) > 0 && 2 * bore(true) >= bore(false) {
        b.lift_feet();
        // (It falls from where it has got to: the way down through the grass is booked already.)
        b.pos[2] -= sunk_by(b, &sim.world, &r);
        b.mode = Mode::Fall { from_z: b.pos[2] };
        // (What the hand has already is told, as when it is cut short.)
        if let Some(t) = r.take.as_ref().filter(|t| t.took > 0) { return Some(Outcome::Took { mass: t.took }) }
        return (!r.settled() || r.take.is_some()).then_some(Outcome::Interrupted);
    }
    match r.stage {
        Stage::Settle | Stage::Rise => {
            let target = if r.stage == Stage::Settle { drop(b, r.posture) + sink(b, &sim.world, r.posture) } else { 0 };
            let t = r.t + 1;
            let low = r.low0 + (target - r.low0) * t as i64 / r.n.max(1) as i64;
            let dz = low - r.low;
            let m = b.mass();
            if dz < 0 {
                // Up: the store pays the work and its waste, or holds.
                let w = potential(m, -dz);
                if b.store < 4 * w { b.mode = Mode::Rest(r); return None }
                b.gravity_work -= w;
                b.store -= w;
                b.burn(3 * w);
            } else if dz > 0 {
                // Down: gravity's work to heat, and half as much again.
                let w = potential(m, dz);
                b.gravity_work += w;
                b.heat += w;
                pay(b, w / 2);
            }
            r.low = low;
            r.t = t;
            if t < r.n { b.mode = Mode::Rest(r); return None }
            if r.stage == Stage::Settle {
                r.stage = Stage::Hold;
                r.t = 0;
                r.n = 0;
                r.low0 = r.low;
                let p = r.posture;
                let quiet = r.take.is_some();
                b.mode = Mode::Rest(r);
                return (!quiet).then_some(Outcome::Posed(p));
            }
            // On its feet.
            walk::stand_feet(b, &sim.world);
            b.mode = match r.then { Then::Stand => Mode::Stand, Then::Walk { goal, speed } => Mode::Walk { goal, speed } };
            match r.take {
                Some(t) => Some(if t.took > 0 { Outcome::Took { mass: t.took } } else { Outcome::Refused }),
                None => (r.then == Then::Stand).then_some(Outcome::Up),
            }
        }
        Stage::Hold => {
            let Some(t) = r.take.clone().filter(|t| t.tick < t.total()) else { b.mode = Mode::Rest(r); return None };
            // The take from the kneel, as `eat` steps it.
            b.mode = Mode::Take(t.clone());
            let o = crate::eat::take_step(b, t.clone(), sim);
            let t2 = match &b.mode {
                Mode::Take(t2) => t2.clone(),
                _ => {
                    let took = match o { Some(Outcome::Took { mass }) => mass, _ => 0 };
                    crate::eat::Taking { tick: t.total(), took, ..t }
                }
            };
            // (It has dug out the ground it leant on: it leans on what is under that.)
            if o.is_some() || t2.tick == t2.reach { r.under = under_cells(b, &sim.world, r.posture) }
            let done = t2.tick >= t2.total();
            if done && !r.up_after {
                r.take = None;
                b.mode = Mode::Rest(r);
                return o;
            }
            r.take = Some(t2);
            if done { rise(b, &sim.world, &mut r, Then::Stand) }
            b.mode = Mode::Rest(r);
            None
        }
    }
}

/// Each tick's load of a settled kneeling, sitting or lying body: its
/// weight `w` µN over the cells under its points by their shares (points
/// with no support leave theirs to the others; none at all: `fallback`,
/// the cell under the soles), to the µN. `false`: on its feet (getting
/// down or up, stooping), for `lib::loads`. A point presses on a patch
/// [`PATCH`] across ([`patch`]).
pub fn loads(r: &Resting, w: i64, fallback: [i64; 3], world: &World, out: &mut Vec<([i64; 3], i64)>) -> bool {
    if !r.settled() || r.posture.points().is_empty() { return false }
    let parts: Vec<([i64; 3], i64)> = r.posture.points().iter().zip(r.under.iter()).filter_map(|(&(_, s), c)| c.map(|c| (c, s))).collect();
    if parts.is_empty() { out.push((fallback, w)); return true }
    let total: i64 = parts.iter().map(|p| p.1).sum();
    let each: Vec<i64> = parts.iter().map(|p| (w as i128 * p.1 as i128 / total as i128) as i64).collect();
    let rem = w - each.iter().sum::<i64>();
    for (k, (p, e)) in parts.iter().zip(&each).enumerate() {
        press(world, p.0, e + if (k as i64) < rem { 1 } else { 0 }, out);
    }
    true
}

/// `f` µN pressing on support cell `c`, over the [`patch`] it is in, to the µN.
pub fn press(w: &World, c: [i64; 3], f: i64, out: &mut Vec<([i64; 3], i64)>) {
    let on = patch(w, c);
    let n = on.len() as i64;
    for (i, a) in on.into_iter().enumerate() { out.push((a, f / n + if (i as i64) < f % n { 1 } else { 0 })) }
}

/// How wide a patch of ground a knee, a seat, a back or one who has fallen presses on, µm (10 cm) \[U\]: the same however
/// small the cells are.
pub const PATCH: i64 = 100_000;

/// The cells of the patch that support cell `c` is in: those level with it that are footing, under
/// nothing or under what gives; not what gives itself, unless `c` does. In 10 cm cells that is `c`
/// alone, in 5 cm ones up to four.
fn patch(w: &World, c: [i64; 3]) -> Vec<[i64; 3]> {
    use crate::ground::{gives, inside_xy, solid, yields};
    let n = (PATCH / CELL).max(1);
    let low = [0, 1].map(|k| c[k].div_euclid(n) * n);
    let bears = |a: [i64; 3]| inside_xy(w, a[0], a[1]) && solid(w, a) && (!gives(w, a) || gives(w, c)) && yields(w, [a[0], a[1], a[2] + 1]);
    (0..n * n).map(|i| [low[0] + i % n, low[1] + i / n, c[2]]).filter(|&a| a == c || bears(a)).collect()
}

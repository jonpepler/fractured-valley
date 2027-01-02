//! A landing that takes time: the force of coming down, from how far
//! the legs bend and the ground gives.
//!
//! One sum for each landing, in whole numbers, within the tick it happens in
//! ([`sum`]). The body comes down with some energy. The same force goes through
//! the legs and the ground, and rises as both give, until the energy is spent;
//! the most it comes to is the landing's load ([`Landing::force`]).
//!
//! - **The legs** push back in proportion to how far they have bent. How hard
//!   comes from how far people bend their knees, never from measured forces
//!   ([`LEG`]). They bend no further than [`DEEPEST`]; what is left comes down on the
//!   folded legs, which give about as a seat does ([`FOLDED`]). One whose legs do nothing
//!   for it (fainted, dying, asleep, one broken) comes down as if folded already.
//! - **The ground** gives as its substance does: it bends (its stiffness), and past
//!   its crushing strength it is pressed together, till the air is out of its
//!   pores ([`layers`]).
//! - **Every joule is booked**: what the ground took is heat in the ground (at least
//!   [`crate::IMPACT_GROUND_PERMILLE`] of it all, as before \[U\]), the rest heat in the body. The body also goes down by the bend and gets up again out of
//!   it; that way up is paid for there and then ([`strike`]).
//!
//! It is not a spring: nothing is given back.
//!
//! **Checked, not fitted**, from 0.3 to 1.3 m, against the ground force measured on one foot (Niu et al.
//! 2014, BioMed Res Int, PMC4160626: studies up to 1.03 m, their curve held against one at 1.28 m): `tests/landing.rs`.
//!
//! Known gaps (29 Dec 2026): a body lands as it falls, on its feet, legs ready: how to
//! land (soft, stiff, rolling, on the hands) is for its mind to choose, later. The
//! heel's way down to the ground from the ball of the foot (some 7 cm) isn't counted, so
//! landings are a little hard. The ground's dent isn't kept. Both feet are
//! taken to come down on what is under the body's middle. A branch or a plank doesn't bend.

use crate::body::*;
use crate::ground;
use crate::units::*;
use fv_core::world::World;

/// How hard legs push back, all of them together: body weights for each leg's length they are bent by,
/// ×1000. From knees, not forces. A bend of θ lowers the hips by
/// (the leg above the ankle) × (cos of half the bend at touch-down − cos θ/2), and stopping
/// from `h` over `s` by a push that grows evenly takes 2(h + s)/s² body weights a metre:
///
/// | from | knees bent to | hips down | push, a metre |
/// |---|---|---|---|
/// | 0.15 m | 61.8° | 10.7 cm | 45 |
/// | 0.30 m | 70.4° | 14.1 cm | 44 |
/// | 0.45 m | 73.2° | 15.3 cm | 52 |
/// | 0.60 m | 79.9° | 18.3 cm | 47 |
/// | 0.40 m | 72.7° | 15.1 cm | 49 |
///
/// (The first four Caster, "The effect of height...", table 3, seven people on both feet; the last Tamura
/// et al. 2021, PMC8151821, twenty women. The knee is bent 20° at touch-down: Dai et al. 2020, table 2,
/// 18.5° to 21.9°. Legs of 0.90 m with ankles at 6 cm, as `collapse` has them.) Their mean,
/// 47.3, on legs of 0.90 m. So the push hardly depends on the height, which is
/// what makes one figure do. For other bodies it goes with weight and the leg's length. \[approx\]
/// Animals' too: running, a leg's stiffness in these terms is much the same from cockroaches to
/// horses (Blickhan & Full 1993, J Comp Physiol A 173:509); landing, no figure found \[U\].
pub const LEG: i128 = 42_570;
/// The furthest legs bend under load, ‰ of their length: knees at 126°, the bottom of a
/// heavy squat (an included angle of 51 to 57°: Giustino et al. 2024, PMC11565377, table 1),
/// by the same sum. Animals' \[U\].
pub const DEEPEST: i64 = 495;
/// How hard a folded body stops, in [`LEG`]'s terms. Ten people of 80.7 kg on average, dropped on their
/// seats at 3.5 m/s, meet a rigid floor (400 kN/m) with 7.8 kN in a model made from falls onto softer floors (Van Toen et
/// al. 2012, Spine, PMC3438202). One sum like this one that stops them with that force has 56 kN/m
/// for the body itself (its seat alone is stiffer, 180 kN/m, and damped). \[U\] that folded legs give as a seat does.
pub const FOLDED: i128 = 63_700;
/// Folded up, a body gives by no more than what is left of its legs' length, ‰ of it; then it is a lump, ten times as hard
/// \[U, both\]. (A hare dropped from 10 m went on folding for a third more than its legs are long.)
pub const SHUT: i64 = 1000 - DEEPEST;
pub const LUMP: i128 = 10 * FOLDED;

/// A foot's length and breadth, ‰ of stature, and how much of that box bears, ‰: 27.12 and 10.19 cm at
/// 175.62 cm (ANSUR II, men), and 165 cm² of it on the ground (PubMed 24220205, abstract) \[approx\].
pub const FOOT: [i64; 2] = [154, 58];
pub const BEARS: i64 = 600;

/// The longest a landing's force is kept, ticks, however seldom the engine looks at its joints: a save that says longer is
/// damaged.
pub const KEPT: u64 = 1_000;

/// What a body met the ground with, for a landing it has just made: kept until the engine has
/// looked at its joints with that force on them ([`crate::Bodies::write_loads`]). This tick's
/// (`tick` is the world's) are [`crate::Bodies::landings`].
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub struct Landing {
    pub tick: u64,
    /// From this tick on its force is no longer on the ground.
    pub until: u64,
    /// The cell it came down on.
    pub cell: [i64; 3],
    /// A wall it ran into (`bone::into_wall`): its force is level, and no weight on that cell.
    pub wall: bool,
    /// The peak force on the ground, µN, and on the foot that takes most of it (against a wall, the chest).
    pub force: i64,
    pub foot: i64,
    /// Speed as it met the ground, µm/tick.
    pub speed: i64,
    /// How far it took to stop, µm: the bend of the legs and the give of the ground.
    pub way: i64,
    /// What the ground took of the energy, µJ (no more than the landing's heat).
    pub ground: i64,
}

/// Something that gives under a landing: by `soft` pm for each mN, and once the force is
/// `yields` mN, by up to `crush` nm more without pushing back harder.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Layer { pub soft: i128, pub yields: i128, pub crush: i128 }

/// What [`sum`] found: the peak force, mN; the way it took, nm; what of the energy the
/// ground took, pJ; and what it still had, pJ, if what it came down on gave way first ([`sum_to`]).
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Sum { pub force: i128, pub way: i128, pub ground: i128, pub left: i128 }

/// How a body gives once its legs are folded: `gives` pm for each mN, by `most` nm, and then `hard` pm.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Fold { pub gives: i128, pub most: i128, pub hard: i128 }

/// Something of weight `w` mN that comes down with `energy` pJ on legs that give `leg` pm for each mN, as far
/// as `deepest` nm (not at all, if they are `limp`), then folded up (`fold`), over ground of these `layers`.
///
/// The force F through them all rises from nothing. Between two forces at which something changes (a layer
/// crushes, the legs are at their deepest) everything gives evenly, so what is taken up on the way from `a` to
/// `b` is C((b − w)² − (a − w)²)/2, C all that gives together: the last such stretch is one square root.
pub fn sum(w: i128, energy: i128, leg: i128, deepest: i128, limp: bool, fold: Fold, layers: &[Layer]) -> Sum {
    sum_to(w, energy, leg, deepest, limp, fold, layers, i128::MAX)
}

/// [`sum`], over once the force has come to `holds` mN: what is under it breaks there.
#[allow(clippy::too_many_arguments)]
pub fn sum_to(w: i128, energy: i128, leg: i128, deepest: i128, limp: bool, fold: Fold, layers: &[Layer], holds: i128) -> Sum {
    let mut left = energy.max(0);
    let (mut way, mut ground, mut at) = (0i128, 0i128, 0i128);
    let bends: i128 = layers.iter().map(|l| l.soft).sum();
    let mut legs = leg.max(1);
    // Where they are at their deepest.
    let mut full = Some(deepest * 1000 / legs);
    // (Folded up from a force `at` on, and where that ends.)
    let folded = |at: i128| (fold.gives.max(1), Some(at + fold.most.max(0) * 1000 / fold.gives.max(1)));
    let mut up = limp;
    if limp { (legs, full) = folded(0) }
    let mut to_crush: Vec<Layer> = layers.iter().filter(|l| l.crush > 0).copied().collect();
    to_crush.sort_by_key(|l| (l.yields, l.crush));
    let mut next = to_crush.into_iter().peekable();
    loop {
        let c = legs + bends;
        let crush = next.peek().map(|l| l.yields);
        let stop = match (full, crush) { (Some(a), Some(b)) => Some(a.min(b)), (a, b) => a.or(b) };
        let stop = if holds == i128::MAX { stop } else { Some(stop.map_or(holds, |s| s.min(holds))) };
        // (A force already past: at once.)
        let stop = stop.map(|s| s.max(at));
        let takes = |b: i128| c * ((b - w).pow(2) - (at - w).pow(2)) / 2000;
        let end = match stop { Some(b) if takes(b) < left => b, _ => (w + isqrt((at - w).pow(2) + 2000 * left / c)).max(at) };
        let done = stop.is_none_or(|b| takes(b) >= left);
        left -= takes(end);
        way += c * (end - at) / 1000;
        ground += bends * (end * end - at * at) / 2000;
        at = end;
        if done { return Sum { force: at, way, ground, left: 0 } }
        if at >= holds { return Sum { force: at, way, ground, left } }
        if crush == Some(at) || crush.is_some_and(|y| y < at) {
            let l = next.next().expect("it was there");
            // At this force it gives and gives.
            let net = at - w;
            if net > 0 && net * l.crush >= left {
                let d = left / net;
                return Sum { force: at, way: way + d, ground: ground + at * d, left: 0 };
            }
            left -= net * l.crush;
            way += l.crush;
            ground += at * l.crush;
        } else {
            (legs, full) = if up { (fold.hard.max(1), None) } else { folded(at) };
            up = true;
        }
    }
}

/// The most of the weight one foot takes, ‰ of what all do together.
fn most(b: &Build) -> i64 { match &b.plan { Plan::Quadruped(q) => q.fore_share.clamp(0, 500).max(500 - q.fore_share.clamp(0, 500)), _ => 500 } }

/// How much of a body's sole bears on the ground, all its feet together, mm². An animal's
/// foot: a square of a twelfth of its leg \[U\].
pub fn soles_mm2(b: &Build) -> i64 {
    let mm = |um: i64| um / 1000;
    match b.plan {
        Plan::Biped => 2 * (mm(b.height) * FOOT[0] / 1000) * (mm(b.height) * FOOT[1] / 1000) * BEARS / 1000,
        _ => (b.feet() as i64 * (b.leg / 12).pow(2) / 1_000_000).max(1),
    }
}

/// What gives under a body that comes down on cell `top`, each layer in turn along `on` (down, or into a wall): soft plants, right through, up
/// to [`ground::PRESS`] of them; then firm matter, as deep as [`crate::rest::PATCH`], which is about as far down as a
/// foot's pressure reaches, one foot's breadth. Each by its substance's own stiffness and strength over
/// `area` mm². What can be pressed out of it is the air in its pores: water stays.
///
/// And the most that it all can push back with, mN: soft plants with nothing behind them (a wall of leaves, a crown) no more than
/// they are crushed by.
pub fn layers(w: &World, top: [i64; 3], on: [i64; 3], area: i64) -> (Vec<Layer>, i128) {
    let area = area.max(1) as i128;
    let mut out = Vec::new();
    let (mut soft, mut firm) = (0, 0);
    let mut c = top;
    while soft < ground::PRESS && firm < crate::rest::PATCH && ground::inside_xy(w, c[0], c[1]) && (0..w.nz as i64).contains(&c[2]) {
        let cell = w.get(c[0] as usize, c[1] as usize, c[2] as usize);
        let s = &w.subs[cell.substance as usize];
        if s.full_mass.0 <= 0 || cell.solid_mass().0 <= 0 { break }
        let nm = CELL as i128 * 1000;
        // (Room for air, once its water has its own; who comes down through it is in it already, and takes none of it: `air`.)
        let ml = fv_core::substance::CELL_VOLUME_ML as i128;
        let air = (cell.open_volume_ml(&w.subs) as i128 - if cell.open_water() { 0 } else { cell.water.0 as i128 / 1_000_000 }).clamp(0, ml);
        // (kPa × mm² is mN; nm / (MPa × mm²) is pm a mN. What has no stiffness only crushes.)
        out.push(Layer {
            soft: if s.strength.stiffness_mpa > 0 { nm / (s.strength.stiffness_mpa as i128 * area) } else { 0 },
            yields: s.strength.compressive_kpa.max(0) as i128 * area,
            crush: nm * air / ml,
        });
        if ground::gives(w, c) { soft += CELL } else { firm += CELL }
        for k in 0..3 { c[k] += on[k] }
    }
    let nothing = firm == 0 && soft > 0 && soft < ground::PRESS && ground::inside_xy(w, c[0], c[1]) && c[2] >= 0;
    let holds = if nothing { out.iter().map(|l| l.yields).max().unwrap_or(0) } else { i128::MAX };
    (out, holds)
}

/// Whether its muscles do nothing for it.
pub fn limp(b: &Body) -> bool { b.faint != crate::wounds::Faint::No || b.asleep || !b.wounds.bears_weight() }

/// q in a pJ.
pub(crate) const Q_PER_PJ: i128 = Q_PER_UJ / 1_000_000;

/// The sum for body `b` coming down on cell `cell` at `speed` µm/tick.
pub fn weigh(b: &Body, w: &World, cell: [i64; 3], speed: i64) -> Sum { weigh_to(b, w, cell, speed, i128::MAX) }

/// [`weigh`] on something that breaks under `holds` mN.
pub fn weigh_to(b: &Body, w: &World, cell: [i64; 3], speed: i64, holds: i128) -> Sum {
    let m = b.mass().max(1);
    // (2·m·G q a µm; a q a µm is 2×10⁻¹⁰ mN.)
    let weight = (4 * m as i128 * G as i128 / 10_000_000_000).max(1);
    let leg = b.build.leg.max(1) as i128 * 1000; // nm
    let gives = |k: i128| leg * 1_000_000 / (k * weight);
    // (Through the grass or leaves on it first: what it gained by falling the last bit through them is counted there.)
    let mut top = cell;
    while ground::rooted(w, [top[0], top[1], top[2] + 1]) { top[2] += 1 }
    let through = potential(m, (top[2] - cell[2]) * CELL) / Q_PER_PJ;
    let (layers, most) = layers(w, top, [0, 0, -1], soles_mm2(&b.build));
    sum_to(weight, (kinetic(m, [0, 0, speed]) / Q_PER_PJ - through).max(0), gives(LEG), leg * DEEPEST as i128 / 1000, limp(b), Fold { gives: gives(FOLDED), most: leg * SHUT as i128 / 1000, hard: gives(LUMP) }, &layers, holds.min(most))
}

/// Body `b` has come down on cell `cell` at `speed` µm/tick, its motion booked as its heat already.
/// Works out the landing and keeps it ([`Body::landed`]).
pub fn strike(b: &mut Body, w: &World, cell: [i64; 3], speed: i64) {
    let s = weigh(b, w, cell, speed);
    let way = (s.way / 1000) as i64;
    // Down by the bend, and up again out of it: gravity's work on the way down is heat, and the way up takes
    // that much of the store. (What of it the ground took goes to the ground with the rest.)
    if !limp(b) { let up = potential(b.mass(), way).min(b.store.max(0)); b.burn(up) }
    let force = (s.force * 1000).min(i64::MAX as i128) as i64;
    b.landed = Some(Landing {
        tick: w.tick, until: w.tick + 1, cell, wall: false, force, foot: (force as i128 * most(&b.build) as i128 / 1000) as i64, speed, way,
        ground: (s.ground / 1_000_000) as i64,
    });
}

/// Where body `b` would come down in the next tick, if it is falling and would: the landing, as things are now.
pub fn next(b: &Body, w: &World) -> Option<Landing> {
    let mut then = b.clone();
    then.landed = None;
    match &b.mode {
        Mode::Fall { from_z } => { crate::fall::step(&mut then, w, *from_z); }
        Mode::Pounce(p) if p.stage == crate::wild::Stage::Flight => { crate::fall::step(&mut then, w, p.from_z); }
        Mode::Fly(_) if crate::fly::airborne(b) => { crate::fly::step(&mut then, w); }
        _ => return None,
    }
    then.landed
}

/// Body `b` goes through what it would have landed on (`l`), which breaks under `holds` µN: it is slowed by what
/// its legs and that took until then, which is heat in it, and falls on.
pub fn through(b: &mut Body, w: &World, l: &Landing, holds: i64) {
    let s = weigh_to(b, w, l.cell, l.speed, holds.max(0) as i128 / 1000);
    let m = b.mass().max(1);
    // (Gravity's work over the bend with it: the body isn't put lower by that, so has yet to fall it.)
    let took = (kinetic(m, [0, 0, l.speed]) - s.left * Q_PER_PJ + potential(m, (s.way / 1000) as i64)).max(0);
    let v = b.vel[2];
    if v >= 0 { return }
    let slower = isqrt(v as i128 * v as i128 - took / m as i128) as i64;
    let now = [b.vel[0], b.vel[1], -slower];
    b.heat += kinetic(m, b.vel) - kinetic(m, now);
    b.vel = now;
}

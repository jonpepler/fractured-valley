//! A quadruped's still postures and its pounce (WO26): body states the sim
//! knows, so a mind can choose them and the renderer shows them.
//!
//! ## Postures (`Act::Posture`, `Mode::Posture`)
//!
//! - [`Posture::Graze`]: standing, head down to feed (roe, hare).
//! - [`Posture::Alert`]: standing still, head up, watching.
//! - [`Posture::Bedded`]: lying on the belly, legs folded under, head up
//!   (a roe in its bed).
//! - [`Posture::Curled`]: lying curled round, nose to tail (a fox asleep).
//! - [`Posture::Crouch`]: pressed low on the ground, still (a hare in its
//!   form: the freeze).
//!
//! Each starts from wherever the body stands (a walk is stopped: its
//! velocity to heat through the legs), takes [`Posture::settle_ticks`] to
//! settle, and then ends its act `Posed(p)`. The body stays in it until a
//! new act (stand, walk, another posture, a pounce); one that comes before
//! it settled ends the posture act `Interrupted`.
//!
//! **Loads.** Standing postures stand on the four feet as `Stand` does.
//! Lying ones, once settled, put the weight on the ground under the body:
//! the support cells under its hips, middle and shoulders ([`Posing::under`],
//! found when it lies down), split evenly to the µN (the remainder to the
//! first), so every tick sums to exactly the weight.
//! That is the firm ground under any grass, moss or leaves, and the animal goes
//! down to it ([`sink`]).
//!
//! **Costs.** The body's books stay exact: every cost is store → heat.
//! - Lying (settled) the resting rate is [`LYING_PERMILLE`] of the standing
//!   one (`Body::basal_q`, Kleiber's, taken as standing at rest): standing
//!   costs ~1.3 × lying in ungulates (Svalbard reindeer 1.64 vs 1.25 W/kg,
//!   Can J Zool 71:1993 "Metabolic strategies for winter survival by
//!   Svalbard reindeer"; moose +22 % winter, Alces 1986, and +29 %,
//!   Renecker & Hudson 1983), so lying is 1/1.3 ≈ 0.77 of standing.
//! - Lying down lowers the body's centre by ~45 % of hip height (a crouch
//!   35 %) [U]: lowering it costs half that work (negative work is cheap),
//!   getting up again four times it (muscle ~25 % efficient doing positive
//!   work; Smith, Barclay & Loiselle 2005). Paid from the store as far as it
//!   goes; the soles don't move, so no gravity work is booked (nor for the
//!   way down through grass, [`sink`], which the costs count too).
//! - Grazing and alert stand at the standing rate.
//!
//! ## Pounce (`Act::Pounce`, `Mode::Pounce`)
//!
//! A red fox's mousing leap: it crouches ([`CROUCH_TICKS`], 0.3 s) facing
//! the target, then leaps on a high arc and comes down forefeet first on
//! it. Red foxes mouse with high, steep jumps (592 jumps by 84 foxes,
//! Červený et al. 2011, Biol Lett 7:355–357, doi:10.1098/rsbl.2010.1145;
//! that paper reports direction, not height). The apex here is ~1 m for a
//! leap of 1.5 m or more, two thirds of the distance for shorter ones, at
//! least 0.4 m [U: popular accounts of ~1 m; not verified in the
//! literature]; the furthest leap is [`REACH`] (2.5 m) [U].
//!
//! - **Launch.** The flight time `n` ticks is the arc's: 2·√(2H/g). The
//!   launch velocity is chosen in integers so that after `n` exact
//!   ballistic ticks (`fall`'s integration: each moves `v − G/2`) the soles
//!   are just below the target's height (≤ `n` µm short horizontally) and
//!   the forefeet (half the hip–shoulder length ahead of the soles' point)
//!   on the target. The store pays the launch kinetic energy exactly
//!   (`set_velocity_muscle`) and the muscles' waste, three times it, as
//!   heat (25 % efficiency). It can't pay: `Exhausted`, back to standing.
//! - **Flight** is `fall::step`, unchanged: gravity's work booked exactly,
//!   a wall stops the sideways motion (to heat).
//! - **Landing**, as a fall's: the kinetic energy and the last part-tick of
//!   gravity's work to heat (and what the ground took of it, `land`, to the
//!   ground cells), harm only above `fall::SAFE_SPEED` (a 1 m arc lands at
//!   ~4.4 m/s: none). The act ends `Pounced { hit, miss }`: `miss` is the
//!   distance from the forefeet's point to the target, `hit` within
//!   [`HIT_RADIUS`]. A target beyond reach is leapt at as far as it can,
//!   and missed. It then stands on its landing for [`LAND_TICKS`] and is
//!   back to `Stand` (no further outcome).

use crate::body::*;
use crate::units::*;
use crate::walk;
use fv_core::world::World;

/// A still posture (module docs). The last four are a person's (`rest`):
/// a quadruped is refused them, and a person the first five.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub enum Posture { Graze, Bedded, Curled, Crouch, Alert, Stoop, Kneel, Sit, Lie }

impl Posture {
    /// Every quadruped posture (a person's: `Posture::PERSON`, `rest`).
    pub const ALL: [Posture; 5] = [Posture::Graze, Posture::Bedded, Posture::Curled, Posture::Crouch, Posture::Alert];
    /// Lying on the ground (bedded, curled, crouched), as against standing.
    pub fn lying(self) -> bool { matches!(self, Posture::Bedded | Posture::Curled | Posture::Crouch) }
    /// Ticks to settle into it: lying down ~1.5 s [U], a crouch 0.3 s,
    /// head down to graze 0.5 s, head up alert 0.2 s.
    pub fn settle_ticks(self) -> u32 {
        match self { Posture::Graze => 10, Posture::Bedded | Posture::Curled => 30, Posture::Crouch => 6, Posture::Alert => 4, p => p.down_ticks() }
    }
    /// How far the body's centre goes down, ‰ of hip height [U].
    pub fn drop_permille(self) -> i64 { match self { Posture::Bedded | Posture::Curled => 450, Posture::Crouch => 350, _ => 0 } }
}

/// A body in a posture.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Posing {
    pub posture: Posture,
    /// Ticks since it began (stops counting once settled).
    pub t: u32,
    /// The support cells under the hips, middle and shoulders (lying),
    /// found as it lay down; `None` where there was none (then the others
    /// take its share).
    pub under: [Option<[i64; 3]>; 3],
}

impl Posing {
    pub fn settled(&self) -> bool { self.t >= self.posture.settle_ticks() }
}

/// The lying resting rate, ‰ of the standing one (module docs).
pub const LYING_PERMILLE: i128 = 770;

/// Whether `b` lies settled in a lying posture (it pays [`LYING_PERMILLE`]).
pub fn lying_settled(b: &Body) -> bool { matches!(&b.mode, Mode::Posture(p) if p.posture.lying() && p.settled()) }

/// The ground under column `c` for a lying animal: firm, under any soft plants
/// ([`crate::ground::bed`]), or else what a foot would stand on.
fn under_at(w: &World, c: [i64; 2], z: i64, r: i64) -> Option<i64> {
    if !crate::ground::inside_xy(w, c[0], c[1]) { return None }
    crate::ground::bed(w, c[0], c[1], z, r).or_else(|| crate::ground::support(w, c[0], c[1], z, r, r))
}

/// How far below its soles a lying animal rests, µm, as a person does (`rest::sink`): on the
/// highest of the ground from its hips to its shoulders.
pub fn sink(b: &Body, w: &World, p: Posture) -> i64 {
    let Some(q) = b.build.quad().filter(|_| p.lying()) else { return 0 };
    let (z, r, step) = (b.feet_cell()[2] - 1, cells_floor(walk::STAND_SEARCH), (CELL / 2).max(1));
    (0..=q.body / step).map(|k| k * step - q.body / 2)
        .map(|s| [0, 1].map(|k| (b.pos[k] + b.facing[k] * s / 1000).div_euclid(CELL)))
        .filter_map(|c| under_at(w, c, z, r)).map(|fz| b.pos[2] - crate::ground::top_um(fz)).min().unwrap_or(0).max(0)
}

/// The support cells under a body's hips, middle and shoulders, each
/// within a step of the soles' row.
fn under_cells(b: &Body, w: &World) -> [Option<[i64; 3]>; 3] {
    let Some(q) = b.build.quad() else { return [None; 3] };
    let z = b.feet_cell()[2] - 1;
    let mut out = [None; 3];
    for (k, along) in [-q.body / 2, 0, q.body / 2].into_iter().enumerate() {
        let at = [b.pos[0] + b.facing[0] * along / 1000, b.pos[1] + b.facing[1] * along / 1000];
        let c = [at[0].div_euclid(CELL), at[1].div_euclid(CELL)];
        let r = cells_floor(walk::STAND_SEARCH);
        let cell = under_at(w, c, z, r).map(|fz| [c[0], c[1], fz]);
        if cell.is_some() && !out[..k].contains(&cell) { out[k] = cell }
    }
    out
}

/// The work of the centre's drop for posture `p`, q.
fn drop_work(b: &Body, w: &World, p: Posture) -> i128 { potential(b.mass(), b.build.leg * p.drop_permille() / 1000 + sink(b, w, p)) }

/// Spend up to `q` of the store as heat (what it has).
fn pay(b: &mut Body, q: i128) { let q = q.min(b.store.max(0)); if q > 0 { b.burn(q) } }

/// Start posture `p` (the caller has ended what came before: [`leave`]).
pub fn start(b: &mut Body, w: &World, p: Posture) -> Option<Outcome> {
    b.set_velocity_muscle([0; 3]);
    walk::stand_feet(b, w);
    let under = under_cells(b, w);
    pay(b, drop_work(b, w, p) / 2);
    b.mode = Mode::Posture(Posing { posture: p, t: 0, under });
    None
}

/// A new act replaces the posture: getting up from a lying one costs four
/// times the work of the drop (as far down as it got). `Interrupted` if it
/// hadn't settled.
pub fn leave(b: &mut Body, w: &World) -> Option<Outcome> {
    let Mode::Posture(p) = b.mode.clone() else { return None };
    let s = p.posture.settle_ticks().max(1) as i128;
    pay(b, drop_work(b, w, p.posture) * 4 * (p.t as i128).min(s) / s);
    b.mode = Mode::Stand;
    (!p.settled()).then_some(Outcome::Interrupted)
}

/// One tick in a posture: settling, then still. Its footing gone, it falls
/// (`Interrupted` if not yet settled).
pub fn step(b: &mut Body, w: &World) -> Option<Outcome> {
    let Mode::Posture(mut p) = b.mode.clone() else { return None };
    // (Lying below its soles, down through grass, its feet hold nothing up: what bears it does, as
    // long as more than half of that is there, as for a person in `rest::step`.)
    let borne = || {
        let firm = |c: &&[i64; 3]| crate::ground::top_um(c[2]) < b.pos[2] && !crate::ground::yields(w, **c);
        p.posture.lying() && p.settled() && 2 * p.under.iter().flatten().filter(firm).count() > p.under.iter().flatten().count()
    };
    if !crate::supported(b, w) && !borne() {
        b.lift_feet();
        b.mode = Mode::Fall { from_z: b.pos[2] };
        return (!p.settled()).then_some(Outcome::Interrupted);
    }
    if p.settled() { return None }
    p.t += 1;
    let done = p.settled();
    let posture = p.posture;
    b.mode = Mode::Posture(p);
    done.then_some(Outcome::Posed(posture))
}

/// Each tick's load of a settled lying body (module docs): its weight `w`
/// µN over the cells under it (`fallback`, the cell under the soles, if
/// none), to the µN.
pub fn lying_loads(p: &Posing, w: i64, fallback: [i64; 3], out: &mut Vec<([i64; 3], i64)>) {
    let cells: Vec<[i64; 3]> = p.under.iter().flatten().copied().collect();
    if cells.is_empty() { out.push((fallback, w)); return }
    let n = cells.len() as i64;
    for (k, c) in cells.into_iter().enumerate() { out.push((c, w / n + if (k as i64) < w % n { 1 } else { 0 })) }
}

// ── Pounce ────────────────────────────────────────────────────────────────

/// Where a pounce is.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub enum Stage { Crouch, Flight, Land }

/// A pounce in progress.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Pouncing {
    /// What it leaps at, µm (on the ground's top).
    pub target: [i64; 3],
    pub stage: Stage,
    /// Ticks into this stage.
    pub t: u32,
    /// The planned flight, ticks (0 until launch).
    pub n: u32,
    /// The soles' height at launch, µm.
    pub from_z: i64,
}

/// The crouch before the leap, ticks (0.3 s).
pub const CROUCH_TICKS: u32 = 6;
/// Standing on the landing before it's over, ticks (0.4 s).
pub const LAND_TICKS: u32 = 8;
/// The furthest leap, µm, horizontally [U].
pub const REACH: i64 = 2_500_000;
/// A landing within this of the target is a hit, µm (forepaws on a vole).
pub const HIT_RADIUS: i64 = 50_000;
/// Muscle efficiency of the leap, ‰: the store pays the launch kinetic
/// energy × 1000 / this.
pub const EFFICIENCY_PERMILLE: i128 = 250;

/// Begin a pounce at `target` (the caller has ended what came before):
/// stop, plant the feet, face it, crouch.
pub fn pounce(b: &mut Body, w: &World, target: [i64; 3]) -> Option<Outcome> {
    b.set_velocity_muscle([0; 3]);
    let (dir, d) = walk::toward([b.pos[0], b.pos[1]], [target[0], target[1]], 1000);
    if d > 0 && dir != [0, 0] { b.facing = dir }
    walk::stand_feet(b, w);
    b.mode = Mode::Pounce(Pouncing { target, stage: Stage::Crouch, t: 0, n: 0, from_z: b.pos[2] });
    None
}

/// The launch for a body at its place now: (velocity µm/tick, flight
/// ticks). See the module docs.
pub fn launch_velocity(b: &Body, target: [i64; 3]) -> ([i64; 3], u32) {
    let half = b.build.quad().map_or(0, |q| q.body / 2);
    let f = b.facing;
    // Where the soles' point must come down for the forefeet to be on it.
    let mut aim = [target[0] - f[0] * half / 1000, target[1] - f[1] * half / 1000];
    let here = [b.pos[0], b.pos[1]];
    let (dir, d) = walk::toward(here, aim, REACH);
    let d = if d > REACH { aim = [here[0] + dir[0], here[1] + dir[1]]; REACH } else { d };
    let h = (d * 2 / 3).clamp(400_000, 1_000_000) as i128;
    // n = 2·√(2H/g), rounded: √(800·H/G) is ten times it.
    let n = ((isqrt(800 * h / G as i128) + 5) / 10).max(4) as i64;
    let dz = target[2] - b.pos[2];
    let vz = (dz - 1 + G * n * n / 2).div_euclid(n);
    ([(aim[0] - here[0]) / n, (aim[1] - here[1]) / n, vz], n as u32)
}

/// One tick of a pounce. `Pounced` on landing; `Exhausted` if the store
/// can't pay the leap; `Interrupted` if the ground goes from under the
/// crouch.
pub fn pounce_step(b: &mut Body, w: &World) -> Option<Outcome> {
    let Mode::Pounce(mut p) = b.mode.clone() else { return None };
    match p.stage {
        Stage::Crouch | Stage::Land if !crate::supported(b, w) => {
            b.lift_feet();
            b.mode = Mode::Fall { from_z: b.pos[2] };
            (p.stage == Stage::Crouch).then_some(Outcome::Interrupted)
        }
        Stage::Crouch => {
            p.t += 1;
            if p.t < CROUCH_TICKS { b.mode = Mode::Pounce(p); return None }
            let (v, n) = launch_velocity(b, p.target);
            let ke = kinetic(b.mass(), v);
            let cost = ke * 1000 / EFFICIENCY_PERMILLE;
            if b.store < cost { b.mode = Mode::Stand; return Some(Outcome::Exhausted) }
            b.set_velocity_muscle(v);
            b.burn(cost - ke);
            b.lift_feet();
            b.mode = Mode::Pounce(Pouncing { stage: Stage::Flight, t: 0, n, from_z: b.pos[2], ..p });
            None
        }
        Stage::Flight => {
            let o = crate::fall::step(b, w, p.from_z);
            p.t += 1;
            match o {
                Some(Outcome::Fell { .. }) => {
                    let half = b.build.quad().map_or(0, |q| q.body / 2);
                    let fore = [b.pos[0] + b.facing[0] * half / 1000, b.pos[1] + b.facing[1] * half / 1000, b.pos[2]];
                    let d: i128 = (0..3).map(|k| { let x = (fore[k] - p.target[k]) as i128; x * x }).sum();
                    let miss = isqrt(d) as i64;
                    walk::stand_feet(b, w);
                    b.mode = Mode::Pounce(Pouncing { stage: Stage::Land, t: 0, ..p });
                    Some(Outcome::Pounced { hit: miss <= HIT_RADIUS, miss })
                }
                o => { b.mode = Mode::Pounce(p); o }
            }
        }
        Stage::Land => {
            p.t += 1;
            b.mode = if p.t >= LAND_TICKS { Mode::Stand } else { Mode::Pounce(p) };
            None
        }
    }
}

/// Whether the body is in the air in a pounce, or a bird's flight
/// (`fly::airborne`).
pub fn flying(b: &Body) -> bool { matches!(&b.mode, Mode::Pounce(p) if p.stage == Stage::Flight) || crate::fly::airborne(b) }

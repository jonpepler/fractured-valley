//! A small bird on the ground and in the air (WO26): the great tit
//! (*Parus major*, [`Build::GREAT_TIT`]). Hops on the ground, flies by
//! flap-bounding, perches on any top face it can stand on.
//!
//! Sources are marked as the research notes mark them: [V] checked, [S]
//! from a secondary source or abstract, [U] unverified (our choice).
//!
//! ## The bird
//!
//! - **Size.** 18 g, 14 cm long, wingspan 22.5–25.5 cm (BTO BirdFacts,
//!   *Great Tit*: 18 g, 14 cm, 24 cm) [S]. Standing it fills one cell
//!   (~7 cm tall) [U]; hip height ~3 cm (tarsus ~2 cm, the tibiotarsus
//!   folded over it) [U].
//! - **Basal rate.** Passerines run above mammals of their size: Lasiewski
//!   & Dawson (1967, Condor 69:13–23) 129·M^0.724 kcal/day (M in kg) gives
//!   0.34 W at 18 g [S] (Kleiber's mammal line would give 0.17 W). Winter
//!   great tits vary around this with season and population (Broggi et al.
//!   2007, Funct Ecol; 2022, Oecologia) [S]. `Wing::bmr_mw` = 340,
//!   scaled by frame mass.
//!
//! ## On the ground: hopping (`Act::WalkTo`)
//!
//! Most passerines hop, both feet together; hopping goes with living in
//! trees (Stanford Birds essay "Walking vs. Hopping"; Dryad "To hop or not
//! to hop?") [S]. A hop is a two-footed bound: both feet share phase 0 and
//! the duty factor is 0.3–0.5 (locomotion-body-plans.md §2.4) [U]; here
//! 0.4. One hop is ~6 cm and a foraging tit makes ~3 a second (~0.2 m/s)
//! [U: no measured hop kinematics for tits were found]. The body moves as
//! `walk` moves any body (the same trace and footing rules, the same
//! Taylor et al. 1982 cost per metre, which fitted birds too); the gait
//! phase runs by distance over [`hop_of`] (longer, not quicker, with speed), and at each hop's touch-down
//! both feet are planted together under the body at mid-stance. Loads are
//! `crate::loads`'s half-sine per stance with a flight phase between.
//!
//! ## In the air (`Act::FlyTo { goal }`)
//!
//! **Take-off is a jump** (Earls 2000, J Exp Biol 203:725–739 [S]): in
//! starlings and quail the hind limbs give 80–90 % of the take-off
//! velocity, pushing with ~4 (starling) to 7.8 (quail) body weights; the
//! wings carry on the movement and hold the body up. Here: a crouch of
//! [`CROUCH_TICKS`], then one push tick that gives the body [`LEG_SPEED`]
//! (2 m/s, 45° up toward the goal; ~85 % of the ~2.4 m/s it has after the
//! first wingbeats) [U]. The store pays its kinetic energy at 25 % muscle
//! efficiency (as `wild`'s pounce); the cells under the feet feel the
//! weight plus the push, `m·v/Δt` (~3.9 body weights), that tick.
//!
//! **Flight is flap-bounding** (Tobalske, Peacock & Dial 1999, J Exp Biol
//! 202:1725–1739 [S]: zebra finches flap-bound at every speed from 0 to
//! 14 m/s; free-flying finches at ~6 m/s flap ~50 % of the time at
//! 28.5 Hz, in a wind tunnel ~69 % at 24 Hz, Davis & Tobalske, SICB
//! abstract [S]). Here: [`Wing::flap_ticks`] flapping (0.2 s, ~4
//! wingbeats at 22 Hz [U]; drawn only), then [`Wing::bound_ticks`] bounding (0.1 s,
//! wings folded): 67 % flapping. Birds flap without bounds leaving a
//! perch and when landing (Wang et al. 2018 [S]), so there's no bound in
//! the first [`CLIMB_TICKS`] or within [`APPROACH`] of the goal. Cruising
//! airspeed [`Wing::cruise`] 6 m/s, inside small passerines' 4–8 m/s [U
//! for the tit itself; no measured great tit airspeed was found].
//!
//! **The aerodynamics, simplified (integer, exact books).**
//! - *Flapping*: the wings give whatever lift and thrust the flight
//!   controller asks for, within limits ([`ACC`] along, [`ACC_V`] up or
//!   down, climb at most [`VZ_UP`], descend at most [`VZ_DOWN`]). In level
//!   flight lift equals weight exactly and thrust equals drag exactly, so
//!   altitude and speed hold. The body's velocity is set each tick by
//!   muscle (`Body::set_velocity_muscle`: the store pays a gain in kinetic
//!   energy, three times it again as waste heat; a loss goes to heat). The
//!   body moves by that velocity; going up the store pays the work against
//!   gravity (and three times it as waste), going down it goes to heat
//!   (`Body::lift`'s booking). All the aerodynamic work (induced, profile
//!   and parasite power: drag) is inside the aerobic power below and ends
//!   as heat: nothing is lost.
//! - *Bounding*: the wings are folded. No lift and no drag (body lift,
//!   real above ~7 m/s, is left out): the body is ballistic exactly as a
//!   falling one (`fall`): `v' = v − G`, moving `v − G/2`, so the change in
//!   kinetic energy is gravity's work to the last q. A 0.1 s bound from
//!   level flight drops ~5 cm, which the next flap phase climbs back.
//! - *The path*: straight toward the goal horizontally, at the cruise speed
//!   or less (slowing at [`DEC`] to arrive at walking pace, and slowing so
//!   that at [`VZ_UP`] it gains the goal's height a cell before it: a
//!   steep climb is a slow one); no bounds while it is still below the
//!   goal's height (birds climb flapping). Height: aimed
//!   at the goal's height plus [`LAND_ABOVE`] plus a hump of a third of the
//!   horizontal distance left, at most [`HUMP`]. Over the goal it descends
//!   at [`LAND_VZ`] until it touches down.
//!
//! **Energy.** Small passerines in steady flight run at about 10× BMR or
//! more: Nudds & Bryant (2000, J Exp Biol 203:1561–1572) measured short
//! flights (with take-offs and landings) at 27.8× BMR in zebra finches,
//! ~3× what aerodynamic models give for steady flight [S]. A great tit's
//! flights are almost all short hops between perches and feeding spots,
//! so (WO26, 22 Dec) [`Wing::flight_x`] = 28, the measured short-flight
//! figure: over a flap-bound cycle the bird spends 28× its BMR, all of it
//! while flapping (bounding costs only BMR, which `basal` already pays):
//! each flapping tick burns `BMR·(28·(f+b) − (f+b))/f` on top. For a tit
//! that is ~9.5 W averaged. (No measured cruise figure for long flights
//! yet; when one is found it can apply past a flight length.) Climbing and speeding up are paid on top at 25 % efficiency.
//! Store → heat throughout; the heat leaves to the air cells around it
//! (none to the ground while it flies).
//!
//! **Landing**: the flight comes down on a top face (moving down into a
//! solid cell through its top: a perch, any standable top, a branch of
//! wood or leaves; the box's floor too). The body stops on the face: its
//! kinetic energy to heat (what the perch gave by into the cell at
//! once, as a fall's: `land`), harm by `fall::harm` on the speed (none at these
//! speeds). Its feet are planted on the cell, its weight loads it, and the
//! act ends `Landed { miss }` (µm from the goal, 3D). It stands folding
//! its wings for [`LAND_TICKS`], then stands.
//!
//! **Collisions**: any other contact with a solid (a wall's side, a
//! ceiling, the box's side) ends the flight: the speed to heat at the face
//! (and harm), and the bird falls from there (`Mode::Fall`); the act ends
//! with the fall's `Fell`. Contacts are found exactly along each tick's
//! move (an integer 3-D grid walk, [`first_solid`]); the bird is its feet's
//! point (the figure is kept out of solids on the render side).
//!
//! **Loads**: none while airborne; the push tick books the weight plus the
//! push on the cells under the feet; standing, perched or landing, its
//! weight on them as any standing body's.
//!
//! Can't pay a flapping tick (an empty store): it stops flapping and falls
//! (`Exhausted`, then the fall's `Fell`).

use crate::body::*;
use crate::ground;
use crate::units::*;
use crate::walk::{self, foot_phase, GAIT_P};
use fv_core::world::World;

/// Where a flight is.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub enum Stage { Crouch, Push, Air, Land }

/// A flight in progress.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Flying {
    /// Where it is flying to, µm (a point on, or over, a top face).
    pub goal: [i64; 3],
    pub stage: Stage,
    /// Ticks into this stage.
    pub t: u32,
    /// Whether the last airborne tick was a bound (wings folded).
    pub bound: bool,
    /// The soles' height at take-off, µm.
    pub from_z: i64,
}

/// Crouching before the push, ticks (0.1 s) [U].
pub const CROUCH_TICKS: u32 = 2;
/// Folding the wings after touch-down, ticks (0.2 s) [U].
pub const LAND_TICKS: u32 = 4;
/// Flapping without bounds after leaving, ticks (0.3 s) [U].
pub const CLIMB_TICKS: u32 = 6;
/// No bounds within this horizontal distance of the goal, µm [U].
pub const APPROACH: i64 = 1_000_000;
/// The legs' take-off speed, µm/tick per axis (along and up): 1.41 m/s
/// each, 2 m/s at 45° [U].
pub const LEG_SPEED: i64 = mm_s(1_414);
/// Muscle efficiency, ‰ (legs and wings doing positive work).
pub const EFFICIENCY_PERMILLE: i128 = 250;
/// Horizontal acceleration while flapping, µm/tick² (10 m/s²) [U].
pub const ACC: i64 = 25_000;
/// The deceleration it plans its arrival with, µm/tick² (6 m/s²) [U].
pub const DEC: i64 = 15_000;
/// Vertical acceleration while flapping, µm/tick² (20 m/s²) [U].
pub const ACC_V: i64 = 50_000;
/// Fastest climb and descent while flapping, µm/tick (1.5 and 2 m/s) [U].
pub const VZ_UP: i64 = mm_s(1_500);
pub const VZ_DOWN: i64 = mm_s(2_000);
/// Descent onto the goal, µm/tick (0.5 m/s) [U].
pub const LAND_VZ: i64 = mm_s(500);
/// The height over the goal it arrives at, µm (then it settles down).
pub const LAND_ABOVE: i64 = 20_000;
/// The highest hump of the path over the straight line, µm [U].
pub const HUMP: i64 = 300_000;
/// Each foot's distance out from the midline, µm.
pub const HALF_WIDTH: i64 = 10_000;
/// Climbing to the goal's height, it aims to have it this far short of
/// the goal, horizontally, µm [U].
pub const CLIMB_SHORT: i64 = 100_000;

/// Whether `b` is in the air in a flight (no foot down).
pub fn airborne(b: &Body) -> bool { matches!(&b.mode, Mode::Fly(f) if f.stage == Stage::Air) }

/// Plant a bird's two feet side by side on the cell under its soles (any
/// solid: a branch with leaves over it is a perch). None there: unplanted.
pub fn stand_feet(b: &mut Body, w: &World) {
    let side = [-b.facing[1], b.facing[0]];
    for (k, s) in [(0usize, 1i64), (1, -1)] {
        let at = [b.pos[0] + side[0] * s * HALF_WIDTH / 1000, b.pos[1] + side[1] * s * HALF_WIDTH / 1000];
        b.feet[k] = plant_at(b, w, at, b.pos[2]);
    }
}

/// A foot at (x, y) on the top face at height `z` µm, if the cell under it
/// holds it.
fn plant_at(b: &Body, w: &World, at: [i64; 2], z: i64) -> Option<Plant> {
    let cell = cell_of([at[0], at[1], z - 1]);
    ground::holds(b, w, cell).then(|| Plant { cell, at: [at[0], at[1], ground::top_um(cell[2])] })
}

/// How long a hop a bird makes at the speed it goes, µm: its slow hop
/// ([`Wing::hop`]) up to [`HOP_TICKS`] a hop, then longer the faster it goes,
/// no quicker, to [`LONGEST`] of its own lengths; past that, quicker.
/// (Magpies: "stride frequencies during hopping barely change with velocity",
/// Verstappen & Aerts 2000, Motor Control 4:150-164, 0.4 to 4 m/s, abstract.)
pub fn hop_of(b: &Body, wing: &Wing) -> i64 {
    let v = match b.mode { Mode::Walk { speed, .. } => crate::walk::pace(b, speed), _ => 0 };
    (v * HOP_TICKS).clamp(wing.hop, wing.hop.max(wing.length * LONGEST / 1000))
}
/// Ticks a hop takes from the speed it lengthens at: 0.3 s, a foraging tit's
/// three or so a second (module docs) [U].
pub const HOP_TICKS: i64 = 6;
/// The longest hop, ‰ of the bird's length [U].
pub const LONGEST: i64 = 1_100;

/// A bird's hops over `d` µm, standing on support row `z` (module docs):
/// the phase advanced by distance, both feet planted at each touch-down.
pub fn hops(b: &mut Body, w: &World, wing: &Wing, d: i64, z: i64) {
    let hop = hop_of(b, wing);
    let g = &mut b.gait;
    g.kind = GaitKind::Hop;
    g.offsets = [0; 4];
    g.duty = wing.hop_duty * (GAIT_P / 1000);
    g.duty_was = g.duty;
    let was = foot_phase(g, 0).1;
    let adv = d as i128 * GAIT_P as i128 / hop.max(1) as i128;
    let adv = adv.min(i64::MAX as i128) as i64;
    g.step = adv.min(GAIT_P);
    g.went = [g.step; 4];
    g.cycle = (g.cycle + adv).rem_euclid(GAIT_P);
    let (u, now) = foot_phase(&b.gait, 0);
    if now && (!was || b.feet.iter().any(|f| f.is_none())) {
        let ahead = ((b.gait.duty / 2 - u) as i128 * hop as i128 / GAIT_P as i128) as i64;
        let side = [-b.facing[1], b.facing[0]];
        for (k, s) in [(0usize, 1i64), (1, -1)] {
            let at = [b.pos[0] + (b.facing[0] * ahead + side[0] * s * HALF_WIDTH) / 1000,
                      b.pos[1] + (b.facing[1] * ahead + side[1] * s * HALF_WIDTH) / 1000];
            let c = [at[0].div_euclid(CELL), at[1].div_euclid(CELL)];
            b.feet[k] = ground::support_of(b, w, c[0], c[1], z, b.build.up_rows(), b.build.down_rows())
                .map(|fz| Plant { cell: [c[0], c[1], fz], at: [at[0], at[1], ground::top_um(fz)] });
        }
    }
}

/// Start a flight to `goal` (the caller has ended what came before): face
/// it, plant the feet, crouch. A goal outside the box: `Refused`.
pub fn start(b: &mut Body, w: &World, goal: [i64; 3]) -> Option<Outcome> {
    let g = cell_of(goal);
    if !ground::inside_xy(w, g[0], g[1]) { return Some(Outcome::Refused) }
    b.set_velocity_muscle([0; 3]);
    let (dir, d) = walk::toward([b.pos[0], b.pos[1]], [goal[0], goal[1]], 1000);
    if d > 0 && dir != [0, 0] { b.facing = dir }
    stand_feet(b, w);
    b.mode = Mode::Fly(Flying { goal, stage: Stage::Crouch, t: 0, bound: false, from_z: b.pos[2] });
    None
}

/// The extra a flapping tick burns on top of BMR (module docs), q.
pub fn flap_q(b: &Body, wing: &Wing) -> i128 {
    let n = (wing.flap_ticks + wing.bound_ticks) as i128;
    b.basal_q() * (wing.flight_x as i128 * n - n) / (wing.flap_ticks.max(1) as i128)
}

/// Pay the waste of `work` (q) of positive muscle work: three times it
/// at 25 % efficiency, store → heat.
fn waste(b: &mut Body, work: i128) {
    if work > 0 { b.burn(work * (1000 - EFFICIENCY_PERMILLE) / EFFICIENCY_PERMILLE) }
}

/// Set the velocity by muscle, paying the waste on any gain.
fn muscle_velocity(b: &mut Body, v: [i64; 3]) {
    let m = b.mass();
    let d = kinetic(m, v) - kinetic(m, b.vel);
    b.set_velocity_muscle(v);
    waste(b, d);
}

/// Move up or down `dz` µm under muscle (flapping): work against gravity
/// paid from the store with its waste going up, to heat going down.
fn muscle_lift(b: &mut Body, dz: i64) {
    let w = potential(b.mass(), dz);
    b.lift(dz);
    waste(b, w);
}

/// One tick of a flight. `Landed` on a top face; `Exhausted` if the store
/// can't pay the push or a flapping tick (then it falls); `Interrupted` if
/// the ground goes from under the crouch.
pub fn step(b: &mut Body, w: &World) -> Option<Outcome> {
    let Mode::Fly(mut f) = b.mode.clone() else { return None };
    let Some(wing) = b.build.wing().copied() else { b.mode = Mode::Stand; return None };
    match f.stage {
        Stage::Crouch | Stage::Land | Stage::Push if !crate::supported(b, w) => {
            b.lift_feet();
            b.mode = Mode::Fall { from_z: b.pos[2] };
            (f.stage != Stage::Land).then_some(Outcome::Interrupted)
        }
        Stage::Crouch => {
            f.t += 1;
            if f.t >= CROUCH_TICKS {
                // The push: the legs give the take-off velocity.
                let (dir, _) = walk::toward([b.pos[0], b.pos[1]], [f.goal[0], f.goal[1]], LEG_SPEED);
                let v = [dir[0], dir[1], LEG_SPEED];
                let ke = kinetic(b.mass(), v);
                if b.store < ke * 1000 / EFFICIENCY_PERMILLE { b.mode = Mode::Stand; return Some(Outcome::Exhausted) }
                muscle_velocity(b, v);
                f = Flying { stage: Stage::Push, t: 0, from_z: b.pos[2], ..f };
            }
            b.mode = Mode::Fly(f);
            None
        }
        Stage::Push => {
            b.lift_feet();
            f.stage = Stage::Air;
            f.t = 0;
            air(b, w, &wing, f)
        }
        Stage::Air => air(b, w, &wing, f),
        Stage::Land => {
            f.t += 1;
            b.mode = if f.t >= LAND_TICKS { Mode::Stand } else { Mode::Fly(f) };
            None
        }
    }
}

/// `a` moved toward `b` by at most `step` (2-D, integer).
fn approach2(a: [i64; 2], b: [i64; 2], step: i64) -> [i64; 2] {
    let d = [b[0] - a[0], b[1] - a[1]];
    let n = walk::sqrt_floor(d[0] as i128 * d[0] as i128 + d[1] as i128 * d[1] as i128) as i64;
    if n <= step { return b }
    [a[0] + (d[0] as i128 * step as i128 / n as i128) as i64, a[1] + (d[1] as i128 * step as i128 / n as i128) as i64]
}

/// One airborne tick (module docs).
fn air(b: &mut Body, w: &World, wing: &Wing, mut f: Flying) -> Option<Outcome> {
    let m = b.mass();
    let here = b.pos;
    let gxy = [f.goal[0] - here[0], f.goal[1] - here[1]];
    let dh = walk::sqrt_floor(gxy[0] as i128 * gxy[0] as i128 + gxy[1] as i128 * gxy[1] as i128) as i64;
    let n = wing.flap_ticks + wing.bound_ticks;
    // Height still to gain to come in over the goal.
    let below = f.goal[2] + LAND_ABOVE - here[2];
    let bound = f.t >= CLIMB_TICKS && dh > APPROACH && below <= 0 && n > 0 && (f.t - CLIMB_TICKS) % n >= wing.flap_ticks;
    let (v_new, mv) = if bound {
        ([b.vel[0], b.vel[1], b.vel[2] - G], [b.vel[0], b.vel[1], b.vel[2] - G / 2])
    } else {
        // Along: toward the goal at the speed it can still stop from, and
        // slowly enough to gain the height first (a steep climb is a slow
        // one), [`CLIMB_SHORT`] short of the goal.
        let mut want = wing.cruise.min(walk::sqrt_floor(2 * DEC as i128 * dh as i128) as i64);
        if below > 0 { want = want.min(((dh - CLIMB_SHORT).max(0) as i128 * VZ_UP as i128 / below as i128) as i64) }
        let vh_des = if dh <= want { gxy } else { [(gxy[0] as i128 * want as i128 / dh as i128) as i64, (gxy[1] as i128 * want as i128 / dh as i128) as i64] };
        let vh = approach2([b.vel[0], b.vel[1]], vh_des, ACC);
        // Up and down: toward the path's height; over the goal, down.
        let vz_des = if dh == 0 { -LAND_VZ } else {
            let z_ref = f.goal[2] + LAND_ABOVE + HUMP.min(dh / 3);
            let err = z_ref - here[2];
            // No faster than it can stop by the height it wants (no overshoot).
            let brake = walk::sqrt_floor(2 * ACC_V as i128 * err.unsigned_abs() as i128) as i64;
            err.signum() * err.abs().min(brake).min(if err > 0 { VZ_UP } else { VZ_DOWN })
        };
        let vz = b.vel[2] + (vz_des - b.vel[2]).clamp(-ACC_V, ACC_V);
        let v = [vh[0], vh[1], vz];
        (v, v)
    };
    if !bound {
        // The wings' work this tick, and the speed change, before it flies.
        let need = flap_q(b, wing) + (kinetic(m, v_new) - kinetic(m, b.vel)).max(0) * 1000 / EFFICIENCY_PERMILLE
            + potential(m, mv[2]).max(0) * 1000 / EFFICIENCY_PERMILLE;
        if b.store < need {
            // Too spent to flap: it drops (the fall's own `Fell` follows).
            b.mode = Mode::Fall { from_z: here[2] };
            return Some(Outcome::Exhausted);
        }
        b.burn(flap_q(b, wing));
        muscle_velocity(b, v_new);
    }
    f.bound = bound;
    f.t = f.t.saturating_add(1);
    let to = [here[0] + mv[0], here[1] + mv[1], here[2] + mv[2]];
    match first_of(w, here, to, |c| b.twigs.iter().any(|t| t.0 == c && t.1)) {
        None => {
            b.pos = to;
            if bound {
                let ke0 = kinetic(m, b.vel);
                b.vel = v_new;
                let gw = potential(m, -mv[2]);
                b.gravity_work += gw;
                debug_assert_eq!(kinetic(m, b.vel) - ke0, gw);
            } else {
                b.pos[2] = here[2];
                muscle_lift(b, mv[2]);
            }
            b.mode = Mode::Fly(f);
            None
        }
        Some(hit) => {
            let dz = hit.at[2] - here[2];
            // The speed it meets the face at, for harm.
            let speed = walk::sqrt_floor(v_new.iter().map(|&c| c as i128 * c as i128).sum()) as i64;
            b.pos = [hit.at[0], hit.at[1], here[2]];
            if bound {
                let gw = potential(m, -dz);
                b.gravity_work += gw;
                b.heat += kinetic(m, b.vel) + gw;
                b.pos[2] = hit.at[2];
            } else {
                muscle_lift(b, dz);
                b.heat += kinetic(m, b.vel);
            }
            b.vel = [0; 3];
            let h = crate::fall::harm(speed);
            b.harm = (b.harm + h).min(1000);
            if hit.axis == 2 && mv[2] < 0 {
                // Down onto a top face: landed.
                stand_feet(b, w);
                crate::land::strike(b, w, hit.cell, -mv[2]);
                let miss = walk::sqrt_floor((0..3).map(|k| { let x = (b.pos[k] - f.goal[k]) as i128; x * x }).sum()) as i64;
                b.mode = Mode::Fly(Flying { stage: Stage::Land, t: 0, bound: false, ..f });
                Some(Outcome::Landed { miss })
            } else {
                // Into a wall or under a ceiling: the flight ends; it falls.
                b.lift_feet();
                b.mode = Mode::Fall { from_z: b.pos[2] };
                None
            }
        }
    }
}

/// The first solid a straight move meets: the cell, the axis it is entered
/// along (0 x, 1 y, 2 z), and the point just short of it.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub struct Hit { pub cell: [i64; 3], pub axis: usize, pub at: [i64; 3] }

/// Walk every cell a straight move from `a` to `b` (µm) passes through,
/// in order (an integer 3-D grid walk, Amanatides & Woo, compared by
/// cross-multiplication: exact), and return the first that blocks: solid
/// (`ground::solid`: under the box is solid) or beside the box. `at` is
/// where the move meets it, pulled back inside the cell before (on a top
/// face, exactly on it).
pub fn first_solid(w: &World, a: [i64; 3], b: [i64; 3]) -> Option<Hit> { first_of(w, a, b, |_| false) }

/// [`first_solid`], or the first cell come down on from above that is a `perch`.
fn first_of(w: &World, a: [i64; 3], b: [i64; 3], perch: impl Fn([i64; 3]) -> bool) -> Option<Hit> {
    let blocked = |c: [i64; 3]| !ground::inside_xy(w, c[0], c[1]) || ground::solid(w, c);
    let mut c = cell_of(a);
    let end = cell_of(b);
    let d = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
    let s = d.map(|x| x.signum());
    let n: i64 = (0..3).map(|k| (end[k] - c[k]).abs()).sum();
    for _ in 0..n {
        // Distance to the next boundary along each axis that still moves,
        // as a fraction num/|d| of the move: the smallest is crossed first.
        let num = |k: usize| -> i128 { if s[k] > 0 { ((c[k] + 1) * CELL - a[k]) as i128 } else { (a[k] - c[k] * CELL + 1) as i128 } };
        let mut best: Option<usize> = None;
        for k in 0..3 {
            if c[k] == end[k] { continue }
            best = match best {
                None => Some(k),
                Some(j) if num(k) * (d[j].unsigned_abs() as i128) < num(j) * (d[k].unsigned_abs() as i128) => Some(k),
                x => x,
            };
        }
        let Some(k) = best else { break };
        let (tn, td) = (num(k), d[k].unsigned_abs() as i128);
        let prev = c;
        c[k] += s[k];
        if blocked(c) || k == 2 && s[2] < 0 && perch(c) {
            let mut at = [0i64; 3];
            for j in 0..3 {
                at[j] = if j == k {
                    if s[k] > 0 { c[k] * CELL - 1 } else { (c[k] + 1) * CELL }
                } else {
                    (a[j] + (d[j] as i128 * tn / td) as i64).clamp(prev[j] * CELL, prev[j] * CELL + CELL - 1)
                };
            }
            return Some(Hit { cell: c, axis: k, at });
        }
    }
    None
}

/// The vertical force on the feet the push tick, µN: the weight plus
/// `m·vz/Δt` (µg·µm/tick², × 4·10⁻⁷ µN).
pub fn push_force(b: &Body) -> i64 {
    b.weight_un() + (b.mass() as i128 * b.vel[2].max(0) as i128 * 4 / 10_000_000) as i64
}

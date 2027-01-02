//! Two levels: 10 cm cells and 40 cm cells, with Berger–Colella refluxing
//! (decision 10.2; spike B, research/world-scale-2026-11-27).
//!
//! # What is coarse
//!
//! Each 8³ brick of the world is either **refined** (its 10 cm cells are the
//! state and are stepped by every phase, as today) or **coarse**. A coarse
//! brick's *gas* lives on the coarse level: its 2³ coarse cells of 40 cm,
//! each holding the exact sum of its 64 children's gas masses (every
//! species) and gas energy (`Cell::energy`, with the vapour's latent heat).
//! Its *solids* stay at 10 cm in the world's cells, frozen: substance,
//! bonds, solid parts, water and ice, the solid's two energies, the nuclear store,
//! `lit` and `front` are kept as they were when the brick went coarse, and
//! nothing changes them until it is refined again. A coarse brick's world
//! cells hold those kept solids plus a *ghost* of the coarse gas (see
//! below); the ghost is derived, so the books, the hash and a checkpoint
//! count the coarse cells, not the ghost.
//!
//! The coarse level covers the whole box: a coarse cell over a refined
//! brick ("covered") holds the exact integer sum of its children
//! (restriction), refreshed after every coarse step.
//!
//! # A coarse step (every [`SUBCYCLE`] = 4 fine ticks, 200 ms)
//!
//! In Berger–Colella's order:
//! 1. at the start: the coarse flow steps, and the coarse fluxes are worked
//!    out from the *old* coarse state on every face between two uncovered
//!    coarse cells (and between an uncovered cell and the box's outside);
//! 2. four fine ticks. Every fine phase skips coarse bricks. A fine face
//!    whose other side is in a coarse brick sees a ghost there: the kept
//!    solid of that 10 cm cell, with the coarse cell's *old* gas and gas
//!    energy spread over its children by gas room. The fine phase's own
//!    face rule runs unchanged; what the ghost side would have gained or
//!    lost goes into that coarse cell's **register** (one signed i64 per
//!    conserved field: each gas, and energy, which takes every thermal store
//!    the face touches on the ghost side, so the kept solids stay frozen).
//!    Radiation runs over the whole box with the ghosts as cells; whatever
//!    it changes in a coarse brick's cells (any energy store, the nuclear
//!    store) is folded into the register's energy and the cells are put
//!    back, so coarse cells exchange light as volumes of their ghost cells.
//! 3. at the end: uncovered coarse cells get their coarse fluxes plus the
//!    register (refluxing);
//! 4. coarse local sources: none. No reactions and no flames at 40 cm (a lit
//!    40 cm cell burns 64 L at once and overshoots: spike B);
//! 5. restrict: covered coarse cells become the exact sum of their children;
//! 6. regrid, every [`Params::regrid_every`] coarse steps.
//!
//! # Positivity, by construction
//!
//! A coarse cell beside the fine level lets its own coarse faces take at
//! most 7/8 of each gas it holds, less what the fine faces will pull
//! (`edge_reserve`), plus what they bring in (its flux limiter), and the
//! fine faces pulling from its ghost what the coarse faces left of 7/8
//! (`edge_share`), over the whole coarse step:
//! before each fine phase, each ghost cell's limiter (diffusion) or outflow
//! scaling (carrying) is tightened so that this phase cannot take more of
//! any gas than is left of the coarse cell's budget, shared among its ghost
//! cells on the level edge. So no coarse cell can be emptied, whatever the
//! wind does. Energy follows its gas (carried heat is the gas's share of
//! it); conduction and light are checked, every coarse step.
//!
//! # The coarse level's physics (near field, reduced)
//!
//! Per face between two coarse cells, from the old state, over 200 ms:
//! heat conduction through the gas, gas mixing (still air, turbulence from
//! the face's speed, buoyant churn), the pressure push of gas beyond what
//! fits, and carrying by the coarse flow (upwind, a share |u|·dt/dx of the
//! donor). Each uses fv-core's per-face rule with the 40 cm cell's sizes
//! (face 16×, edge 4×, volume 64×, step 4×; see [`coarse_face`]). One flux
//! limiter over all of a cell's faces keeps ≥ 1/8 of each gas (beside the
//! fine level, with the fine faces' pulls, above).
//!
//! **Wind follows the levels** (decision 10.7 A): the coarse level has its
//! own flow on blocks of 2³ coarse cells (80 cm), stepped once per coarse
//! step with the coarse cells' temperatures, openness, over-volume and fuel
//! drag ([`CoarseFlow`], `Flow::step`'s rules at the coarse sizes). There is
//! no velocity register: fine faces on the level edge use the fine flow, coarse
//! faces the coarse flow. In a whole box the fine flow covers the whole box
//! (it reads the ghosts where the gas is coarse); on the sparse pool
//! (`Params::sparse`) it covers the pool's window, with the coarse flow as
//! its boundary condition beyond it (see "Sparse pool" below).
//!
//! # Regrid (from the previous state, bricks in key order)
//!
//! A brick is *tagged* (wanted at 10 cm) when, at the regrid:
//! - it is refined and holds an active fire: a lit cell, a cell whose fuel
//!   gas could hold a flame ([`crate::chem::flammable`]: a plume's trace of
//!   fuel gas, far downwind, can't), or volatile or char hotter
//!   than [`Tags::hot_solid`] (ignition), or a bond (bonded solids never go
//!   coarse: structure and falling bodies work at 10 cm only);
//! - the gas temperature or soot across its own cells spreads more than
//!   [`Tags::t_spread`] / [`Tags::soot_spread`];
//! - one of its coarse cells differs from a face neighbour by as much;
//! - it is coarse and one of its coarse cells holds fuel (kept solid fuel or
//!   fuel gas) whose gas warmed by more than [`Tags::rise`] since the last
//!   regrid (fire refines ahead of itself);
//! - a command touched it.
//!
//! Tags grow by [`Params::buffer`] bricks (so a fire's bricks refine the
//! bricks ahead of it), and a brick stays refined [`Params::keep`] regrids
//! after its last tag. Everything else goes coarse, moving air included.
//!
//! **Prolong** (coarse → fine): each gas and the gas's sensible heat
//! (energy less the vapour's latent heat, which then follows each child's
//! vapour exactly) by spike B's limited linear profile with the fair
//! remainder, when the coarse cell and its neighbours are all open air;
//! where kept solids take room, flat by each child's gas room, with the
//! same fair remainder. Solids are the kept ones. Restriction is the exact
//! sum.

use crate::cell::{Cell, CHAR, VOLATILE};
use crate::gen::Rd;
use crate::ledger::{Books, Totals};
use crate::rng::{mix, Hasher};
use crate::sim::Command;
use crate::substance::*;
use crate::transport::{self, carried, scale_gas, Flux, FaceVelocity, FULL, ENTRAINMENT_PERMILLE, AIR_CONDUCTIVITY, MIX_QUANTUM_UL, SEEP_DIVISOR, STILL_MIX_UL, TURBULENT_MIX_NL_PER_MM_S};
use crate::units::*;
use crate::world::{Tally, World, B, BRICK_CELLS, TICK};

/// Refinement ratio.
pub const R: usize = 4;
/// Coarse cells along a brick's edge.
pub const CPB: usize = B / R;
/// Children of a coarse cell.
pub const KIDS: usize = R * R * R;
/// Fine ticks per coarse step.
pub const SUBCYCLE: u64 = 4;
/// Conserved fields on the coarse level: each gas, then the gas energy.
pub const NF: usize = GASES + 1;
pub const ENERGY: usize = GASES;
/// A coarse cell's edge, mm.
pub const COARSE_MM: i64 = CELL_MM * R as i64;
/// A coarse step.
pub const COARSE_DT: Duration = Duration(TICK.0 * SUBCYCLE as i64);

pub type Fields = [i64; NF];

/// When a brick is wanted at 10 cm (see the module docs).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Tags {
    /// Gas temperature spread inside a brick, or between face-neighbour coarse cells, mK.
    pub t_spread: i64,
    /// Soot spread, µg per litre of gas room.
    pub soot_spread: i64,
    /// A coarse cell holding fuel solid that warmed this much since the last regrid (and is [`RISE_ABOVE_AMBIENT`] above the ambient), mK.
    pub rise: i64,
    /// Solid fuel at or above this surface (or core) temperature stays fine.
    pub hot_solid: Temperature,
}

impl Default for Tags {
    fn default() -> Tags { Tags { t_spread: 10_000, soot_spread: 2_000, rise: 1_000, hot_solid: crate::chem::IGNITION } }
}

/// The order bricks are visited in by the regrid and the level edge (the
/// results must not depend on it: tests run all three).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Order { Canonical, Reverse, Shuffled(u64) }

/// The rise tag ([`Tags::rise`]) counts fuel solids warming only once they
/// are this far above the ambient, mK: fuel in the sun, or under air that
/// came in warmer, warms by more than the rise between regrids with no
/// fire near; fuel a fire heats passes this on its way to ignition.
pub const RISE_ABOVE_AMBIENT: i64 = 20_000;

/// The most heat (either way) one command may put into a cell in a tick
/// and still be a small source, booked coarse without refining
/// ([`Levels::command`]): 50 J, 1 kW (a person gives off ~100 W, a candle
/// ~80 W; lighting fuel takes several kW a cell).
pub const SMALL_HEAT: Energy = Energy(50_000_000);
/// The most gas one command may add in a tick and still be a small
/// source: 1 mg (a person breathes out ~0.7 mg of CO₂ a tick at rest;
/// a fire gives off grams).
pub const SMALL_GAS: Mass = Mass(1_000);
/// How many coarse cells (40 cm each) up its column a small source's heat
/// is spread over, at most ([`Levels::command`]): 1.6 m, a person's height.
/// Into one 40 cm cell, a standing person's 100 W tags its brick within
/// 15 s; spread over 1.6 m it doesn't, and a closed room's air warms
/// within 3 % of all 10 cm (over 3.2 m, 26 % short: the warmth sits under
/// the ceiling and leaks out through it).
pub const SMALL_COLUMN: usize = 4;
/// What a small source's column, open above, may hand to the climate
/// store ([`Levels::command`]): 10 J a tick, 200 W, saved up for at most
/// [`SMALL_RISE_SAVED`] ticks (its purse, [`Levels::purse`]). It stands in for
/// what the source's plume carries up and away, which still air at 40 cm
/// can't (it has no buoyant rise: a standing person's column would warm
/// without end and tag its brick). A free plume carries its source's
/// convected heat up undiminished (Morton, Taylor & Turner: the buoyancy
/// flux is conserved with height), so out of a 1.6 m column goes about
/// what goes in: a person's 100 W, with twice that for headroom (two people
/// in one column). A body gives its warmth once every 20 ticks, 100 J at a
/// time: an allowance of 10 J in the tick of the giving alone let out a
/// tenth of it, and the rest spread through the valley's coarse air until
/// one person standing still cost 167 ms a tick (row 151); saved up over
/// the 20 ticks between two givings, it lets out all of it, and never more
/// than 200 W on average. It never swallows a fire: a hearth's 5 kW, or many small
/// sources in one column, overrun it, warm the column and refine as before;
/// fires themselves are refined by their own tags, not through here. To be
/// replaced by a coarse buoyant rise from brief 17's column physics.
pub const SMALL_RISE: Energy = Energy(10_000_000);
/// How many ticks of [`SMALL_RISE`] a column's purse saves up, at most: a
/// body's heat comes every 20 ticks (`fv_body::HEAT_EVERY`).
pub const SMALL_RISE_SAVED: u64 = 20;
/// A full purse: [`SMALL_RISE`] for [`SMALL_RISE_SAVED`] ticks.
pub const SMALL_RISE_FULL: i64 = SMALL_RISE.0 * SMALL_RISE_SAVED as i64;
/// A purse entry's bytes in a save ([`Levels::export_purse`]): the top coarse
/// cell's x, y, z (u16 each), what it holds (i64) and the tick it was last
/// filled to (u64).
pub const PURSE_BYTES: usize = 22;


/// How far ahead of a fire, in bricks (0.8 m each), the world is always at
/// 10 cm: a fire is never held coarse within its reach (decision 10.2, "fire
/// refines ahead of itself"). fv-core's flames burn fuel gas aloft in a
/// leaning plume 2–3 bricks ahead of the ground front (stage 4, row 4).
/// This is the reach sideways and upward; downward it is
/// [`FIRE_REACH_DOWN_BRICKS`].
pub const FIRE_REACH_BRICKS: i32 = 3;

/// How far below a fire, in bricks, the world is always at 10 cm (decision
/// 10.9, ruling 5: reach 3 sideways, 1 down, 3 up). Fire and its heat rise:
/// the ground under a fire warms by conduction, which one brick covers. On
/// the 12.8 m strip (row 4) this gives the same fire as a reach of 3 down;
/// in open terrain it cuts the resident bricks by 30 % and the peak memory
/// by a third.
pub const FIRE_REACH_DOWN_BRICKS: i32 = 1;

/// The fire reach in generated worlds, in bricks, every way (decision
/// 10.9.5: the owner took reach 1 for big maps). Against reach 3,1,3 on the
/// 64 m generated fire it costs about ⅜ of the time and ⅓ of the live memory,
/// for 2–3 points more soot error on the row 4 strip; every cell that burns
/// at all-10 cm still burns. The small fire reality scenes keep 3,1,3.
pub const GEN_FIRE_REACH_BRICKS: i32 = 1;

/// The running limits (WO19, 28 Dec 2026): how far a sparse pool's world
/// may grow while it runs. Each is a count of state that is already hashed,
/// read at the same phase of every tick (a coarse step's end, before the
/// regrid: [`Levels::read_limits`]), never memory or time, so every peer
/// decides the same on the same tick. They are constants of the build
/// ([`LIMITS`]): a join between different builds is refused (#33). One set
/// for every box size.
///
/// The counts held to are the resident bricks, the windows' box bricks and
/// the windows; the level bricks are a reading only ([`Limits::level`]).
///
/// - From 75 % of any count the world goes coarser: the regrid keeps a
///   brick refined 1 regrid after its last tag, not [`Params::keep`], and
///   grows tags by no buffer. The fire's own reach stays at 10 cm.
/// - At 100 % no new 10 cm brick is made past the count for the fire or the
///   tags: a fire that reaches the limit waits at its edge, and refines on
///   only as bricks behind it are let go. Every fire takes a share
///   ([`Levels::hold_at_limit`]): the bricks of its reach and the tagged
///   bricks round it, nearest first, the fires taking turns, so the cap
///   makes every fire coarser (its edge back to 40 cm) before it stops any
///   one; a fire's own burning bricks stay at 10 cm. What must be at 10 cm
///   whatever the count still is (a falling piece and the ground under it,
///   a command's bricks, ground that no longer stands).
/// - Pieces that come loose: past [`Limits::falling_tick`] cells let go in
///   a tick, or [`Limits::falling_flight`] in flight, the rest stay where
///   they are and are let go at the next ticks' structure checks, lowest
///   first ([`admit_falling`]).
///
/// The world is never paused, and nothing is dropped: a held brick keeps
/// its matter and heat in its 40 cm cells. Old saves step by these limits
/// too (nothing of them is saved).
///
/// Known gaps (WO19, 29 Dec 2026; each to be closed or accepted by the lead):
/// - *falling-waits-10-ticks*: pieces past 500 cells come down at the next
///   structure check, which runs every [`crate::sim::Sim::structure_every`]
///   ticks (10), not on the next tick: so a held piece waits up to 10 ticks
///   (doing it the next tick needs a saved "pieces waiting" flag).
/// - *must-passes-cap*: what must be at 10 cm (a command's bricks, falling
///   pieces and the ground under them, ground that no longer stands, and a
///   fire's own burning bricks) refines whatever the count: the resident
///   count can pass the cap by those (361 at a cap of 300 under a moving torch).
/// - *level-a-reading*: level bricks hold nothing (ruled 30 Dec): they grow
///   with air off the background (in the burning 256 m valley 77 % of them
///   are displaced air, its O₂ and N₂ off by more than the tolerance's
///   0.009 %), not with refining. At the window counts the cap is the
///   resident bricks then, so the fire can only take the room of bricks
///   let go.
/// - *hearth-passes-level-count* (bug 120): an ordinary evening in the
///   256 m valley (the mind lab's hearth, 5.3 kW steady, as heat on a stone
///   bed, and a person carrying a 300 W torch) stays well under the resident
///   count (682 at most in 1,200 ticks, 23 %; 1,353, 45 %, with two
///   hearths), but its level bricks pass 60,000 at about tick 1,040 (880
///   with two) and reach 86,543 by tick 1,200 (113,961). As a reading
///   only, that holds nothing; the growth itself is bug 120 (store
///   wip/wo19/bug120/).
/// - *let-go-window-recompute*: the coarse step that starts after a big
///   let-go (the limit taking a burning valley from 3,073 resident bricks
///   to ~1,900) works its coarse fluxes out again for the new windows
///   ([`Levels::window_fluxes_again`]: the fire's window splits in five),
///   as a load's first tick does. Quiet wasm, the 256 m four-fire valley
///   from tick 240 (7472cf9, 30 Dec): that tick takes 18.4–19.6 s against
///   13.4–14.1 s with the limits off, and the next coarse-step start
///   14.7–15.0 s against 12.9–13.2 s (3.5–4.9 s of it the flux recompute),
///   while the ticks between take 4.1–5.6 s against 7.3–9.6 s, so ticks
///   249–254 together take 51 s against 59 s. Spreading the let-go would
///   change the windows more often, not less: the cost is per change of
///   windows, so the cure is a cheaper recompute (an engine change).
/// - *full-reads-coarser*: a fire held just under the resident count reads
///   as "coarser", not "full"; the stats line still says it is held.
/// - *held-not-saved*: which bricks were held is not state: after a load the
///   stats line shows nothing until the next coarse step's end.
/// - *counts-before-g1*: the counts were measured before the G1 levels
///   rewrite and the heat and steam set: measure again after both.
/// - *no-import-ceiling*: the design's step 3 (an import ceiling set from
///   these counts) is not done.
/// - *haze-not-drawn*: air held at 40 cm isn't drawn as haze (the valley
///   view draws smoke from 10 cm air only), so a held fire's smoke vanishes
///   from view though it is all still there (1.8 g of soot held against 1.7 g
///   free in the picture's run). WO28's to fix.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Limits {
    /// Resident bricks (the sparse pool's 10 cm bricks and their ring).
    pub resident: usize,
    /// Level bricks (the bricks whose coarse air the levels hold): a reading
    /// only, never a reason to hold (ruled 30 Dec 2026; their endless growth
    /// under a steady fire is bug 120).
    pub level: usize,
    /// Bricks inside the windows' boxes, all windows together.
    pub window_bricks: usize,
    /// Windows.
    pub windows: usize,
    /// Cells let go to fall in one tick.
    pub falling_tick: usize,
    /// Cells of pieces in flight.
    pub falling_flight: usize,
    /// Resident bricks above which a window's box lets go of its cells
    /// between ticks ([`WindowBox::release`]); at or below it, it holds them
    /// as before (cheaper: no allocation and first touch each tick).
    pub release_window_above: usize,
}

/// The limits this build steps by (see [`Limits`]). Provisional: measured
/// on main 7472cf9 (30 Dec 2026: the heat and steam set and WO27's torch
/// fix in), before the G1 levels rewrite and the sky patch, so all to be
/// measured again after them: the page's 256 m valley, seed 7, four torches
/// (3 × 3 cells, 500 J a tick, 20 ticks each, 5 m apart), 240 ticks, natively.
/// At tick 240 it held 3,073 resident bricks (the most), 44,135 level
/// bricks, one or two windows over 5,460 box bricks, and nothing falling;
/// it passed 3,000 resident at about tick 215, with some 40,400 level bricks.
/// - resident 3,000: the design's (about 230 kB each while stepping);
/// - level 60,000: a reading only (the level bricks 3,000 resident brought
///   were some 40,400; the design's 40,000 was passed before 3,000 resident);
/// - window bricks 8,000: counted as the windows' boxes (hashed), which run
///   about twice the resident bricks (the design's 4,000 counted the box's
///   held bricks, 3,933 at 3,097 resident);
/// - windows 64, falling 500 a tick and 5,000 in flight: the design's (the
///   burning valley drops nothing; `tests/limits.rs` drops 750 cells at once);
/// - the window box let go above 1,500 resident: half the resident limit.
pub const LIMITS: Limits = Limits { resident: 3_000, level: 60_000, window_bricks: 8_000, windows: 64, falling_tick: 500, falling_flight: 5_000, release_window_above: 1_500 };

/// Where the counts stand against the limits ([`Levels::read_limits`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum LimitNow {
    /// Under 75 % of every count: as without limits.
    Under,
    /// At 75 % of a count or more: the world goes coarser sooner.
    Coarser,
    /// At a count or past it: no new 10 cm bricks for the fire.
    Full,
}

/// Of `loose` pieces (each a group of cells the structure check let go, in
/// the order it found them), those to let go this tick under `lim`, in the
/// same order; the others stay in the world, and the next structure check
/// finds them again. Under the limits every piece goes, as before. Past
/// them: lowest first (by its lowest cell, then its cells' order), each
/// while fewer than `falling_tick` cells went this tick and fewer than
/// `falling_flight` are in flight (`flying`), so a piece bigger than the
/// limit still falls on its own.
pub fn admit_falling(loose: Vec<Vec<[usize; 3]>>, flying: usize, lim: &Limits) -> Vec<Vec<[usize; 3]>> {
    let total: usize = loose.iter().map(|p| p.len()).sum();
    if total <= lim.falling_tick && flying + total <= lim.falling_flight { return loose }
    let lowest = |p: &Vec<[usize; 3]>| { let mut q: Vec<[usize; 3]> = p.clone(); q.sort_unstable_by_key(|c| (c[2], c[1], c[0])); q };
    let mut order: Vec<usize> = (0..loose.len()).collect();
    let keys: Vec<Vec<[usize; 3]>> = loose.iter().map(lowest).collect();
    order.sort_by(|&a, &b| keys[a].iter().map(|c| (c[2], c[1], c[0])).cmp(keys[b].iter().map(|c| (c[2], c[1], c[0]))).then(a.cmp(&b)));
    let mut go = vec![false; loose.len()];
    let mut went = 0usize;
    for i in order {
        if went >= lim.falling_tick || flying + went >= lim.falling_flight { break }
        go[i] = true;
        went += loose[i].len();
    }
    loose.into_iter().zip(go).filter(|(_, g)| *g).map(|(p, _)| p).collect()
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Params {
    /// Apply the register at the end of a coarse step (refluxing). Off is a
    /// test switch: the coarse side then ignores what crossed the level
    /// edge, and the books show the leak.
    pub reflux: bool,
    /// Coarse steps between regrids (0: never). The regrid must fall on a
    /// coarse step's end (registers empty, covered cells restricted).
    pub regrid_every: u64,
    /// Regrids a brick stays refined after its last tag.
    pub keep: u32,
    /// Bricks of buffer around tagged bricks.
    pub buffer: i32,
    pub tags: Tags,
    /// If set, the bricks wanted at 10 cm at every regrid (a fixed patch),
    /// instead of the tags.
    pub fixed: Option<Vec<bool>>,
    pub order: Order,
    /// The sparse pool: only refined bricks and the ring of coarse bricks
    /// around them (their ghosts) hold 10 cm cells; every other coarse
    /// brick keeps only its kept solids ([`crate::world::Kept`]), and the
    /// fine flow, radiation, structure and falling bodies run over the
    /// window of the world those bricks span (see "Sparse pool" above).
    pub sparse: bool,
    /// Sparse pool: bricks of coarse ring kept resident around refined
    /// bricks (1: the ghosts the fine phases read; more widens the window
    /// and what the fine flow and radiation see at 10 cm).
    pub ring: i32,
    /// Generated world: how far a coarse cell's air may be off the
    /// background climate and still relax into the climate store when its
    /// brick is let go (see "Generated world" below), in intensive terms
    /// ([`Levels::deviation`]): each gas in µg per litre of gas room, then
    /// the gas temperature in mK. Zero: exact.
    pub tol: Fields,
    /// Sparse pool: split a window whose resident bricks fill less than
    /// this percentage of its box into smaller boxes (0: never, the default is 50; see
    /// "Split windows" below).
    pub split: u32,
}

/// [`Params::tol`]'s default, measured, not tuned, in intensive terms (µg
/// per litre of gas room for each gas, then mK): what quiet 10 cm ground
/// does to the coarse air round it on its own. In the generated valley
/// (`examples/gen_valley.rs` with `NOISE=1 HEAT=0 TOL=0`), 2 × 2 bricks of
/// grass, soil and air by the river are refined and go coarse again with
/// nothing happening; their 10 cm physics (moist soil breathing vapour and
/// its latent heat, pressure settling, the 10 cm air at one ambient) leaves
/// the coarse cells round them off the background. Over 3.2–3.7 M samples
/// per run (every uncovered coarse cell, every coarse step from tick 40 to
/// 240), the 99.9th percentile of each field's deviation
/// ([`Levels::deviation`]) for seeds 7, 11 and 23, each in three climates
/// (15 °C afternoon at ~50 % humidity, a dry 25 °C afternoon at 26 %, a
/// humid 5 °C night at 88 % under a night sky), was at most: O₂ 25 µg/L
/// (0.009 % of air's), N₂ 82 µg/L, CO₂ 0, vapour 1 µg/L, temperature 1 mK.
/// Those maxima are the tolerance, with 1 (the measure's smallest step)
/// where none was measured. Without a tolerance the remainder never reaches
/// zero and spreads: the exact record covered 16–21 k bricks after 10 s with
/// nothing happening, and kept growing.
pub const DEFAULT_TOL: Fields = [25, 82, 1, 1, 1, 1, 1, 1];

/// What a coarse cell beside the fine level has for it ([`Levels::edge_budget`]):
/// its stores now (its coarse step's change and register so far in), what
/// the edge may still take of each gas this coarse step, and its ghosts.
#[derive(Clone, Copy, Debug)]
pub struct EdgeBudget { pub now: Fields, pub gas: [i64; GASES], pub ghosts: u32 }

/// A level state's sub-step and step counts, or why not: fine ticks into the
/// coarse step (`end_tick` turns it over at [`SUBCYCLE`]), and coarse steps
/// done (one each SUBCYCLE ticks, and a checkpoint's tick is under 2^48).
fn check_counts(sub: u64, steps: u64) -> Result<(), String> {
    if sub >= SUBCYCLE { return Err(format!("level state {sub} ticks into a coarse step of {SUBCYCLE}")) }
    if steps >= 1 << 48 { return Err(format!("level state after {steps} coarse steps")) }
    Ok(())
}

/// A sparse pool's ring as read, or why not: bricks of coarse ring round
/// the refined, 1 by default, 2 in `gen_world.rs`, 99 in `levels.rs`'s
/// every-brick-resident test, the most anything sets. Each brick's ring is
/// (2·ring + 1)³ bricks walked.
fn check_ring(ring: i64) -> Result<i32, String> {
    if !(0..=MAX_RING).contains(&ring) { return Err(format!("a sparse pool's ring of {ring} bricks (0 to {MAX_RING})")) }
    Ok(ring as i32)
}

/// A coarse cell's field `f` as read, or an error in `r`: its energy within
/// 2^56 µJ (`Rd::amount`), and a gas within what its KIDS cells may hold,
/// each `world::MAX_CELL_MASS` (6.4 × 10^12 µg), so its latent heat and
/// chemical energy stay within an i64 (a gas's mass at 2^56 overflowed
/// times its latent heat).
fn coarse_amount(r: &mut Rd, f: usize, v: i64) -> i64 {
    let most = if f == ENERGY { 1 << 56 } else { KIDS as i64 * crate::world::MAX_CELL_MASS };
    if v.unsigned_abs() > most as u64 { r.fail(format!("a coarse amount of {v} out of bounds")); return 0 }
    v
}

/// What crossed the level edge so far this coarse step (SUBCYCLE ticks at
/// most), booked at its end: within 2^60 µJ or µg either way, some
/// 1.2 × 10^12 J (a box's whole sides in a few ticks carry far less),
/// leaving the rest of the step room in an i64. Else an error in `r`.
fn edge_tally(r: &mut Rd, v: i64) -> i64 {
    if v.unsigned_abs() > 1 << 60 { r.fail(format!("an edge tally of {v} out of bounds")); return 0 }
    v
}

/// The widest ring or buffer a generated world's level state may hold,
/// bricks: 3, above the 2 the generated scenes use at most.
const MAX_GEN_RING: i64 = 3;

/// The most level bricks a generated world's level state may hold: 2^17
/// (131 072), some 20 times the most measured: the page's widest valley,
/// 256 m (320 × 320 × 27 bricks), with four fires spreading for 60 ticks,
/// held at most 6 437 (2026-12-25). Each costs some 10 kB to make again on
/// reading (its coarse cells and background), so this keeps a crafted
/// level state to some 1.4 GB.
pub const MAX_GEN_LEVEL_BRICKS: u64 = 1 << 17;

/// The widest buffer round tagged bricks a level state may hold, bricks
/// (`Params::buffer`: see `read_head`). 99, as [`MAX_RING`]: walking
/// (2·99 + 1)³ bricks round each costs well under a second a tick.
const MAX_BUFFER: i64 = 99;
/// The widest coarse ring a sparse pool's level state may hold, bricks
/// (`Params::ring`): 99, the most anything sets (`levels.rs`'s test of a
/// pool with every brick resident).
const MAX_RING: i64 = 99;

impl Default for Params {
    fn default() -> Params { Params { reflux: true, regrid_every: 2, keep: 3, buffer: 1, tags: Tags::default(), fixed: None, order: Order::Canonical, sparse: false, ring: 1, tol: DEFAULT_TOL, split: 50 } }
}

/// One face between a refined cell and a ghost, seen from the refined
/// cell: the cells' world indices, the ghost's coarse cell, the refined
/// cell's place, and the face (axis, −1 or +1).
#[derive(Clone, Copy, Debug)]
pub struct Edge { pub fine: u32, pub ghost: u32, pub c: u32, pub x: u16, pub y: u16, pub z: u16, pub axis: u8, pub dir: i8 }

/// What [`Levels::diffuse_prep`] changed in the prepared phase, so a GPU
/// running the bulk of the phase can be told: edge faces whose gas and
/// carried heat were zeroed (as the + face of its lower cell, with the
/// axis), and the ghost cells whose limiter was tightened (with the final
/// value, to be used in place of the one worked out from the faces).
#[derive(Clone, Debug, Default)]
pub struct EdgePrep { pub zeroed: Vec<(usize, u8)>, pub tightened: Vec<(usize, i64)> }

/// What a coarse cell's faces need of it.
#[derive(Clone, Copy, Debug, Default)]
pub struct CSide {
    /// Gas temperature, mK.
    pub t: i64,
    /// Gas room, mL (the children's).
    pub room: i64,
    /// Every child lets air through.
    pub permeable: bool,
    /// Gas beyond what the cell's background air would hold at this
    /// temperature, µg (fresh air at the ambient in a box; the climate's
    /// air in a generated world): negative when short of it. For a coarse
    /// step it is shared among the cell's open coarse faces (see
    /// `Levels::start_step`); `coarse_side` gives it unshared and ≥ 0.
    pub excess: i64,
    /// The gas's heat capacity, nJ/K.
    pub cap: i64,
    /// Mean fuel-bed drag of the children (as `flow::bed_drag`).
    pub drag: i64,
    /// Children air is carried through (of `KIDS`): the gas is theirs, so
    /// a face carries of it as its open children's faces do at 10 cm.
    pub kids: i64,
}

/// Coarse cells per brick.
pub const CC: usize = CPB * CPB * CPB;

/// The bricks the level state covers (the *level bricks*), each by its
/// slot: coarse cell `c` is the `c % 8`th (x fastest) of slot `c / 8`'s
/// 2³ coarse cells, and the coarse flow's block of 2³ coarse cells (80 cm)
/// is the brick. A whole box covers every brick, its slot its place in the
/// box (x fastest); a generated world covers only some (see "Generated
/// world" below), in the order they were added, sorted by key at every
/// coarse step's end.
#[derive(Clone, Debug, Default)]
pub struct Slots {
    pub keys: Vec<[i32; 3]>,
    /// The box, in bricks.
    pub nb: [usize; 3],
    /// Some: only some bricks (slot by key). None: every brick of the box.
    map: Option<rustc_hash::FxHashMap<[i32; 3], u32>>,
}

impl PartialEq for Slots { fn eq(&self, o: &Slots) -> bool { self.nb == o.nb && self.keys == o.keys } }
impl Eq for Slots {}
impl core::hash::Hash for Slots { fn hash<H: core::hash::Hasher>(&self, h: &mut H) { self.nb.hash(h); self.keys.hash(h) } }

impl Slots {
    /// Every brick of a box `nb` bricks.
    pub fn dense(nb: [usize; 3]) -> Slots {
        let keys = (0..nb[2] as i32).flat_map(|z| (0..nb[1] as i32).flat_map(move |y| (0..nb[0] as i32).map(move |x| [x, y, z]))).collect();
        Slots { keys, nb, map: None }
    }
    /// No brick yet, of a box `nb` bricks.
    pub fn sparse(nb: [usize; 3]) -> Slots { Slots { keys: Vec::new(), nb, map: Some(Default::default()) } }
    /// From keys (sparse), in this order.
    fn of(nb: [usize; 3], keys: Vec<[i32; 3]>) -> Slots {
        let map = keys.iter().enumerate().map(|(s, k)| (*k, s as u32)).collect();
        Slots { keys, nb, map: Some(map) }
    }
    #[inline]
    pub fn len(&self) -> usize { self.keys.len() }
    pub fn is_empty(&self) -> bool { self.keys.is_empty() }
    pub fn is_dense(&self) -> bool { self.map.is_none() }
    /// The slot of brick `k`, if the box holds it and the levels cover it.
    #[inline]
    pub fn get(&self, k: [i32; 3]) -> Option<usize> {
        if !(0..3).all(|a| k[a] >= 0 && (k[a] as usize) < self.nb[a]) { return None }
        match &self.map {
            None => Some((k[2] as usize * self.nb[1] + k[1] as usize) * self.nb[0] + k[0] as usize),
            Some(m) => m.get(&k).map(|&s| s as usize),
        }
    }
    fn push(&mut self, k: [i32; 3]) -> usize {
        let s = self.keys.len();
        self.keys.push(k);
        self.map.as_mut().expect("a sparse set of slots").insert(k, s as u32);
        s
    }
}

/// The coarse level's flow: `Flow::step`'s rules on blocks of 2³ coarse
/// cells (80 cm), one step per coarse step (200 ms). A block is a brick,
/// numbered by its slot ([`Slots`]); a brick the levels don't cover is
/// still air, closed to its neighbours.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct CoarseFlow {
    pub n: [usize; 3],
    pub vel: Vec<[i32; 3]>,
    pub pressure: Vec<i64>,
    pub wind: [i64; 2],
    pub slots: std::sync::Arc<Slots>,
    /// Derived from the blocks' openness and open areas, kept while they
    /// are unchanged (recomputed only when the terrain changes): each
    /// block's distance from air the box's wind reaches (`flow::exposure`).
    pub exposure: CoarseExposure,
}

/// [`CoarseFlow::exposure`]: the distances and what they were worked out
/// from. Derived, not state, so never compared or hashed.
#[derive(Clone, Debug, Default)]
pub struct CoarseExposure { key: (Vec<bool>, Vec<[i64; 6]>), pub dist: Vec<u8>,
    /// Per block, its faces on the box's sides (bit `axis · 2 + upper`)
    /// that no air goes through: no wind there (a wall along the box's side).
    pub shut: Vec<u8>,
    /// The leaves in each coarse cell ([`leaf_layers`]) at the coarse step's
    /// start, none if there are none anywhere; and worked out from them, per
    /// coarse cell, all from the sky down through its own floor (as
    /// `flow::leaf_fade` counts them), and how much of the wind's push gets
    /// down to each block, of `flow::FADE_ONE`.
    leaf: Vec<u64>, through: Vec<i64>, fade: Vec<i64>,
    /// The slots they are worked out over.
    leaf_slots: Option<std::sync::Arc<Slots>>,
    /// The slots `key` (and so `dist`, `shut` and `agg`) were worked out
    /// over, at the coarse step's start: a brick covered since has none
    /// until the next (WO31 bug 96: a save names them, see
    /// [`Levels::export_flow_key`]).
    key_slots: Option<std::sync::Arc<Slots>>,
    /// The pressure solve's coarse correction over the blocks (`flow::Aggregates`).
    pub agg: crate::flow::Aggregates }
/// Bytes a brick waiting to be refined takes in a checkpoint (`CRS1`: its key).
pub const WAITING_BYTES: usize = 12;

/// [`Levels::export_flow_key`]'s openness byte for a brick covered since
/// the key was worked out (within a coarse step).
pub const NEW_SINCE_KEY: u8 = 2;

impl PartialEq for CoarseExposure { fn eq(&self, _: &CoarseExposure) -> bool { true } }
impl Eq for CoarseExposure {}
impl core::hash::Hash for CoarseExposure { fn hash<H: core::hash::Hasher>(&self, _: &mut H) {} }

/// Exposure to the wind on the coarse level, of `flow::EXPOSE_ONE`: 1 in
/// air open to the wind, (1/4)⁴ = 1/256 of it for each 80 cm block in (as
/// the 10 cm flow's quarter per 20 cm), 0 two blocks in.
pub const EXPOSE_REACH_C: usize = 2;
pub const EXPOSED_C: [i64; EXPOSE_REACH_C + 1] = {
    let mut t = [0i64; EXPOSE_REACH_C + 1];
    let mut e = crate::flow::EXPOSE_ONE;
    let mut d = 0;
    while d <= EXPOSE_REACH_C { t[d] = e; e = e * 256 / 65536; d += 1 }
    assert!(t[EXPOSE_REACH_C] == 0 && t[EXPOSE_REACH_C - 1] > 0);
    t
};

/// Coarse cells along a coarse-flow block's edge.
const CR: usize = 2;
const BLOCK_MM: i64 = CR as i64 * COARSE_MM;
const BLOCK_FACE_MM2: i64 = BLOCK_MM * BLOCK_MM;
/// 10 cm faces on a coarse-flow block's face (its open area's whole).
pub const FLOW_FACES: i64 = (CR * R * CR * R) as i64;
/// 10 cm faces on a coarse cell's face.
pub const FACE16: i64 = (R * R) as i64;
/// Rounds of the coarse flow's pressure solve per coarse step: twice the
/// 10 cm flow's, as a coarse step is four ticks (still five a tick). With
/// ten, a wind switched on over still air left the coarse level 0.26 % off
/// its background on average after its first step (issue #36); twenty
/// converge it (forty and eighty give the same bits).
pub const COARSE_PRESSURE_ROUNDS: usize = 2 * crate::flow::PRESSURE_ROUNDS;
/// The coarse level's over term sends a cell's excess gas out over this
/// many coarse steps. (`flow::OVER_TICKS` was four, as this; it is six
/// fine ticks now, against the ringing of a hut through a 10 cm hole,
/// which the coarse level doesn't resolve, so its own stays as it was.)
pub const OVER_STEPS: i64 = 4;
/// Share of motion kept per coarse step, of 256: (245/256)⁴, as four fine ticks.
const KEEP_C: i64 = 215;
const G: i64 = 9_807;

impl CoarseFlow {
    pub fn new(nc: [usize; 3]) -> CoarseFlow {
        let n = [nc[0] / CR, nc[1] / CR, nc[2] / CR];
        let len = n[0] * n[1] * n[2];
        CoarseFlow { n, vel: vec![[0; 3]; len], pressure: vec![0; len], wind: [0, 0], slots: std::sync::Arc::new(Slots::dense(n)), exposure: CoarseExposure::default() }
    }
    fn zero(&mut self) { self.vel.fill([0; 3]); self.pressure.fill(0); self.wind = [0, 0] }
    #[inline]
    fn ci(&self, x: usize, y: usize, z: usize) -> Option<usize> { self.slots.get([x as i32, y as i32, z as i32]) }

    /// The slots the key was worked out over, if bricks were covered since
    /// (within a coarse step: until the next, they have no key).
    fn key_slots_since(&self) -> Option<&std::sync::Arc<Slots>> {
        self.exposure.key_slots.as_ref().filter(|ks| !self.exposure.key.0.is_empty() && ks.len() == self.exposure.key.0.len() && !std::sync::Arc::ptr_eq(ks, &self.slots) && ***ks != *self.slots)
    }

    /// Block `b`'s distance from air the box's wind reaches (`exposure`),
    /// if it is a block of the flow and that has been worked out.
    pub fn exposure_at(&self, b: [i64; 3]) -> Option<u8> {
        if (0..3).any(|a| b[a] < 0 || b[a] >= self.n[a] as i64) { return None }
        self.ci(b[0] as usize, b[1] as usize, b[2] as usize).and_then(|i| self.exposure.dist.get(i).copied())
    }

    /// Velocity across the + face of block (x, y, z) (−1 or the last block:
    /// the box's edge: wind at the sides, closed floor, free top).
    pub fn block_face(&self, x: i64, y: i64, z: i64, axis: usize) -> i64 { self.face_of(x, y, z, axis, true) }

    /// [`CoarseFlow::block_face`]; on the box's sides, with the last solve's
    /// push across them (`pushed`) or as given (the wind), as `Flow`'s.
    fn face_of(&self, x: i64, y: i64, z: i64, axis: usize, pushed: bool) -> i64 {
        let n = [self.n[0] as i64, self.n[1] as i64, self.n[2] as i64];
        let p = [x, y, z];
        if p[axis] < 0 || p[axis] >= n[axis] - 1 {
            if axis == 2 {
                if p[axis] < 0 { return 0 }
                return self.ci(x as usize, y as usize, z as usize).map_or(0, |i| self.vel[i][2] as i64);
            }
            let mut q = p;
            q[axis] = q[axis].clamp(0, n[axis] - 1);
            // A side no air goes through (all its 10 cm faces closed): no wind.
            if let Some(i) = self.ci(q[0] as usize, q[1] as usize, q[2] as usize) {
                if self.exposure.shut.get(i).is_some_and(|&m| m >> (axis * 2 + (p[axis] >= 0) as usize) & 1 == 1) { return 0 }
            }
            let given = self.wind[axis];
            if !pushed { return given }
            // The solve counts open air at zero pressure beyond the sides,
            // so a side takes its push as any face does (as `Flow`'s).
            let Some(pr) = self.ci(q[0] as usize, q[1] as usize, q[2] as usize).and_then(|i| self.pressure.get(i).copied()) else { return given };
            let m = crate::flow::MAX_SPEED.max(given.abs());
            let pr = pr / crate::flow::PRESSURE_UNIT;
            return (if p[axis] < 0 { given - pr } else { given + pr }).clamp(-m, m);
        }
        self.ci(x as usize, y as usize, z as usize).map_or(0, |i| self.vel[i][axis] as i64)
    }

    /// The + face of coarse cell (x, y, z) along `axis`, mm/s (as `Flow::face`).
    pub fn cell_face(&self, x: i64, y: i64, z: i64, axis: usize) -> i64 {
        let r = CR as i64;
        let p = [x, y, z];
        let b = [x.div_euclid(r), y.div_euclid(r), z.div_euclid(r)];
        let k = (p[axis] + 1).rem_euclid(r);
        if k == 0 { return self.block_face(b[0], b[1], b[2], axis) }
        let mut lo = b;
        lo[axis] -= 1;
        (self.block_face(b[0], b[1], b[2], axis) * k + self.block_face(lo[0], lo[1], lo[2], axis) * (r - k)) / r
    }

    /// What the flow derives from its blocks' openness and open areas
    /// (`exposure`: distances from the wind, shut box sides, the pressure
    /// solve's coarse correction), worked out again only when they have
    /// changed. (After a restore, from the world: [`Levels::derive_flow`].)
    fn derive(&mut self, open: &[bool], area: &[[i64; 6]]) {
        let [cx, cy, cz] = self.n;
        let len = self.slots.len();
        // (Over the same slots: a coarse step's end lets bricks go and sorts
        // new ones in, and the same openness could then fall on others: bug 107.)
        if self.exposure.key.0 == open && self.exposure.key.1 == area && self.exposure.dist.len() == len
            && self.exposure.key_slots.as_ref().is_some_and(|s| std::sync::Arc::ptr_eq(s, &self.slots) || **s == *self.slots) { return }
        let xyz: Vec<[usize; 3]> = self.slots.keys.iter().map(|k| k.map(|v| v as usize)).collect();
        let src: Vec<bool> = (0..len).map(|i| {
            let [x, y, z] = xyz[i];
            if !open[i] { return false }
            let side = (x == 0 && area[i][0] > 0) || (x + 1 == cx && area[i][1] > 0) || (y == 0 && area[i][2] > 0) || (y + 1 == cy && area[i][3] > 0);
            let mut k = i;
            for zz in z + 1..=cz {
                if area[k][5] == 0 { return side }
                if zz == cz { return true }
                match self.ci(x, y, zz) { Some(j) if open[j] => k = j, _ => return side }
            }
            side
        }).collect();
        let nb = |i: usize, side: usize| -> Option<usize> {
            let (axis, up) = (side / 2, side % 2 == 1);
            let mut q = xyz[i];
            if up { if q[axis] + 1 >= self.n[axis] { return None } q[axis] += 1 } else { if q[axis] == 0 { return None } q[axis] -= 1 }
            self.ci(q[0], q[1], q[2])
        };
        let dist = crate::flow::exposure_by(&src, &open, area, EXPOSE_REACH_C, &nb);
        let shut = (0..len).map(|i| {
            let [x, y, _] = xyz[i];
            let edge = [x == 0, x + 1 == cx, y == 0, y + 1 == cy];
            (0..4).fold(0u8, |m, side| m | ((edge[side] && area[i][side] == 0) as u8) << side)
        }).collect();
        let coord: Vec<[u32; 3]> = xyz.iter().map(|q| q.map(|v| v as u32)).collect();
        let dirichlet = |i: usize, side: usize| { let (axis, up) = (side / 2, side % 2 == 1); let q = xyz[i]; (if up { q[axis] + 1 >= self.n[axis] } else { q[axis] == 0 }) && side != 4 };
        let agg = crate::flow::build_aggregates_by(&open, area, coord, &nb, &dirichlet);
        let old = core::mem::take(&mut self.exposure);
        self.exposure = CoarseExposure { key: (open.to_vec(), area.to_vec()), dist, shut, leaf: old.leaf, through: old.through, fade: old.fade, leaf_slots: old.leaf_slots, key_slots: Some(self.slots.clone()), agg };
    }

    /// Works out how much of the wind's push the leaves let down to each
    /// block, from each coarse cell's (`leaf`: [`leaf_layers`]). Column by
    /// column of coarse cells, layer by 10 cm layer, as the 10 cm flow does by
    /// 20 cm, so a window's wind and the coarse one fade alike.
    fn shade(&mut self, leaf: &[u64]) {
        let e = &mut self.exposure;
        if leaf.iter().all(|&l| l == 0) { e.leaf.clear(); e.through.clear(); e.fade.clear(); return }
        if e.leaf == leaf && e.leaf_slots.as_ref().is_some_and(|s| std::sync::Arc::ptr_eq(s, &self.slots)) { return }
        let mut order: Vec<usize> = (0..self.slots.len()).collect();
        order.sort_by_key(|&i| (core::cmp::Reverse(self.slots.keys[i][2]), i));
        let (mut through, mut fade) = (vec![0i64; leaf.len()], vec![crate::flow::FADE_ONE; self.slots.len()]);
        for i in order {
            let [x, y, z] = self.slots.keys[i];
            let up = self.slots.get([x, y, z + 1]);
            let mut sum = 0;
            for d in (0..CC).rev() {
                let mut s = if d < CC / 2 { through[i * CC + d + CC / 2] } else { up.map_or(0, |u| through[u * CC + d - CC / 2]) };
                for k in (0..R).rev() {
                    let l = (leaf[i * CC + d] >> (16 * k) & 0xffff) as i64;
                    sum += crate::flow::leaf_fade(s + l);
                    s += 2 * l;
                }
                through[i * CC + d] = s;
            }
            fade[i] = sum / (CC * R) as i64;
        }
        (self.exposure.leaf, self.exposure.through, self.exposure.fade) = (leaf.to_vec(), through, fade);
        self.exposure.leaf_slots = Some(self.slots.clone());
    }

    /// The slots have changed (new ones at the end, or kept ones in the order
    /// `kept`): the same leaves in their new places, none in the new.
    fn move_leaves(&mut self, kept: Option<&[usize]>) {
        let mut leaf = core::mem::take(&mut self.exposure.leaf);
        if leaf.is_empty() { return }
        if let Some(order) = kept { leaf = order.iter().flat_map(|&s| (0..CC).map(move |d| s * CC + d)).map(|c| leaf.get(c).copied().unwrap_or(0)).collect() }
        leaf.resize(self.slots.len() * CC, 0);
        self.shade(&leaf);
    }

    /// The leaves above the box's 10 cm cell `p`'s floor, from the sky down
    /// (as `flow::leaf_fade` counts them): what a window whose top is there
    /// has over it. `p` lies on a coarse cell's floor.
    pub fn leaves_above(&self, p: [usize; 3]) -> i64 {
        let e = &self.exposure;
        if e.through.is_empty() { return 0 }
        let c = p.map(|v| v / R);
        if (0..3).any(|a| c[a] >= self.n[a] * CR) { return 0 }
        self.ci(c[0] / CR, c[1] / CR, c[2] / CR).map_or(0, |i| e.through[i * CC + c[0] % CR + c[1] % CR * CR + c[2] % CR * CR * CR])
    }

    /// One coarse step from the coarse cells (`Flow::step` at 80 cm and 200 ms).
    /// `leaf`: each coarse cell's leaves ([`leaf_layers`]).
    /// `bg`: a generated world's background (its coarse cells' sides and
    /// fields): buoyancy and overpressure are then counted from it, so still
    /// background air stays still.
    /// `area`: each block's faces' open 10 cm faces, of `FLOW_FACES`, and
    /// `cell_air`: whether air is carried through any child of each coarse
    /// cell ([`Levels::flow_areas`]). A face's velocity is the air's through
    /// its open part, so it carries velocity × area, as `Flow`'s.
    #[allow(clippy::too_many_arguments)]
    fn step(&mut self, sides: &[CSide], fields: &[Fields], bg: Option<(&[CSide], &[Fields])>, leaf: &[u64], area: &[[i64; 6]], cell_air: &[bool], ambient: Temperature, seed: u64, tick: u64, wind_mean: [i64; 2]) {
        let [cx, cy, cz] = self.n;
        let len = self.slots.len();
        let g = (crate::rng::hash(seed, tick / 40, 0, 0x91) % 801) as i64 - 400;
        self.wind = [wind_mean[0] + wind_mean[0] * g / 1000, wind_mean[1] + wind_mean[1] * g / 1000];
        let fresh: i64 = FRESH_AIR.iter().map(|m| m.0).sum();
        let amb = ambient.0;
        let dt = COARSE_DT.0;
        let xyz: Vec<[usize; 3]> = self.slots.keys.iter().map(|k| k.map(|v| v as usize)).collect();
        let gather = |sides: &[CSide], fields: &[Fields]| -> Vec<(i64, bool, i64, i64)> { (0..len).map(|i| {
            let (mut sum, mut cnt, mut over, mut dr) = (0i64, 0i64, 0i64, 0i64);
            for d in 0..CR * CR * CR {
                // The block's coarse cells are its slot's, in the same order.
                let c = i * CC + d;
                let s = &sides[c];
                if !cell_air[c] { continue }
                dr += s.drag;
                let t = s.t.max(1);
                sum += t;
                cnt += 1;
                let mass: i64 = fields[c][..GASES].iter().sum();
                // (Below 0 K is impossible: a debug build stops here, as the 10 cm flow's `measure`.)
                debug_assert!(s.t >= 0 || mass == 0, "coarse flow measured gas at {} mK: an impossible state", s.t);
                // (No gas, so no temperature: it holds fresh air's mass for
                // its room, as `Levels::start_step` counts it. At "1 mK" an
                // emptied cell asked for 10⁵ × its air and the flow poured in
                // over twice what it held.)
                let fits = if s.t > 0 { div_i128(fresh as i128 * s.room as i128 * amb as i128, CELL_VOLUME_ML as i128 * t as i128) as i64 } else { div_i128(fresh as i128 * s.room as i128, CELL_VOLUME_ML as i128) as i64 };
                over += (mass - fits) * CELL_VOLUME_ML / fresh.max(1);
            }
            let r3 = (CR * CR * CR) as i64;
            // Open if air is carried through any of its 10 cm cells (its faces carry by their open area).
            (if cnt > 0 { sum / cnt } else { amb }, cnt > 0, over, dr / r3)
        }).collect() };
        let mut gathered = gather(sides, fields);
        // A generated world: temperature against the background's (as if the
        // background were at the ambient), overpressure beyond the background's.
        if let Some((bs, bf)) = bg {
            for (g, b) in gathered.iter_mut().zip(gather(bs, bf)) { g.0 = g.0 - b.0 + amb; g.2 -= b.2 }
        }
        let temp: Vec<i64> = gathered.iter().map(|g| g.0).collect();
        let open: Vec<bool> = gathered.iter().map(|g| g.1).collect();
        // How exposed each block is to the box's wind (`flow::exposure`),
        // worked out again only when the blocks' openness has changed: open
        // to it where an open path runs straight up to the sky or an open
        // face lies on the box's sides (a brick the levels don't cover is closed).
        self.derive(&open, area);
        let exposed: Vec<i64> = self.exposure.dist.iter().map(|&d| EXPOSED_C[d as usize]).collect();
        // The wind's push on it: that, less what the leaves above take.
        self.shade(leaf);
        let fade = &self.exposure.fade;
        let pushed: Vec<i64> = if fade.is_empty() { exposed.clone() } else { exposed.iter().zip(fade).map(|(e, f)| e * f / crate::flow::FADE_ONE).collect() };
        self.vel = self.carried(&xyz);
        let forced: Vec<([i32; 3], [i64; 3])> = (0..len).map(|i| {
            let [x, y, z] = xyz[i];
            let mut vel = self.vel[i];
            let mut give_face = [1_000i64; 3];
            for axis in 0..3 {
                let mut q = [x, y, z];
                q[axis] += 1;
                let up_ok = q[axis] < self.n[axis];
                let j = if up_ok { self.ci(q[0], q[1], q[2]) } else { Some(i) };
                // Damping of the motion beyond the background flow, as `Flow`'s:
                // the wind × how exposed the air on both sides is to it, less
                // what leaves above take.
                let bg = if axis < 2 { self.wind[axis] * (pushed[i] + j.map_or(0, |j| pushed[j])) / (2 * crate::flow::EXPOSE_ONE) } else { 0 };
                let keep = if crate::flow::KEEP_INDOORS == crate::flow::KEEP { KEEP_C } else { crate::flow::keep_at_coarse(exposed[i] + j.map_or(0, |j| exposed[j]), KEEP_C) };
                let mut v = bg + (vel[axis] as i64 - bg) * keep / 256;
                let Some(j) = j.filter(|&j| open[i] && up_ok && open[j] && area[i][axis * 2 + 1] > 0) else { vel[axis] = 0; continue };
                let t = (temp[i] + temp[j]) / 2;
                if axis == 2 { v += G * (t - amb) / amb * dt / 1_000 }
                let hot = (t - amb).max(0) / 1_000;
                if hot > 20 {
                    let h = crate::rng::hash(seed, tick / 3, i as u64, axis as u64);
                    v += ((h % 201) as i64 - 100) * hot.min(600) / 100;
                }
                let v = v.clamp(-crate::flow::MAX_SPEED, crate::flow::MAX_SPEED);
                let k = give(gathered[i].3 + gathered[j].3, v, dt);
                vel[axis] = (v * k / 1_000) as i32;
                give_face[axis] = k;
            }
            (vel, give_face)
        }).collect();
        self.vel = forced.iter().map(|f| f.0).collect();
        let give_face: Vec<[i64; 3]> = forced.iter().map(|f| f.1).collect();
        let div: Vec<i64> = (0..len).map(|i| {
            let [x, y, z] = xyz[i];
            if !open[i] { return 0 }
            let (xi, yi, zi) = (x as i64, y as i64, z as i64);
            // (The box's sides as given: the solve adds their push.)
            // Each face by its open area (of FLOW_FACES).
            let f = |x, y, z, a: usize, side: usize| self.face_of(x, y, z, a, false) * area[i][side];
            let d = f(xi, yi, zi, 0, 1) - f(xi - 1, yi, zi, 0, 0)
                + f(xi, yi, zi, 1, 3) - f(xi, yi - 1, zi, 1, 2)
                + f(xi, yi, zi, 2, 5) - f(xi, yi, zi - 1, 2, 4);
            let want = gathered[i].2 * 1_000_000 * FLOW_FACES / (OVER_STEPS * dt * BLOCK_FACE_MM2);
            // At most what its open faces carry at the clamp (as the 10 cm
            // flow's, `Flow::step_with`).
            let most = crate::flow::MAX_SPEED * area[i].iter().sum::<i64>();
            d - want.clamp(-most, most)
        }).collect();
        let mut p = core::mem::take(&mut self.pressure);
        if p.len() != len { p = vec![0; len] }
        for (i, o) in open.iter().enumerate() { if !o { p[i] = 0 } }
        let xyz16: Vec<[u16; 3]> = xyz.iter().map(|q| q.map(|v| v as u16)).collect();
        let colours = crate::flow::colours_of(&xyz16, &open);
        let gs = |i: usize, p: &[i64]| -> i64 {
            let [x, y, z] = xyz[i];
            let (mut sum, mut cnt) = (0i64, 0i64);
            for (axis, dx, dy, dz) in [(0usize, -1i64, 0i64, 0i64), (0, 1, 0, 0), (1, 0, -1, 0), (1, 0, 1, 0), (2, 0, 0, -1), (2, 0, 0, 1)] {
                let (a, b, c) = (x as i64 + dx, y as i64 + dy, z as i64 + dz);
                let ar = area[i][axis * 2 + (dx + dy + dz > 0) as usize];
                let inside = a >= 0 && b >= 0 && c >= 0 && (a as usize) < cx && (b as usize) < cy && (c as usize) < cz;
                if !inside {
                    if c < 0 { continue }
                    cnt += 1_000 * ar;
                    continue;
                }
                let Some(j) = self.ci(a as usize, b as usize, c as usize) else { continue };
                if !open[j] { continue }
                let k = if dx + dy + dz > 0 { give_face[i][axis] } else { give_face[j][axis] } * ar;
                sum += p[j] * k;
                cnt += k;
            }
            if cnt > 0 { (sum - div[i] * 1_000 * crate::flow::PRESSURE_UNIT) / cnt } else { p[i] }
        };
        crate::flow::red_black_sor(&mut p, &colours, COARSE_PRESSURE_ROUNDS, &gs, &|ids, f| ids.iter().map(|&i| f(i)).collect());
        // The coarse correction (as the 10 cm flow's): each open block's
        // residual, the V-cycle's correction, then a round of smoothing.
        {
            let r: Vec<i64> = (0..len).map(|i| if !open[i] { 0 } else {
                let [x, y, z] = xyz[i];
                let (mut sum, mut cnt) = (0i64, 0i64);
                for (axis, dx, dy, dz) in [(0usize, -1i64, 0i64, 0i64), (0, 1, 0, 0), (1, 0, -1, 0), (1, 0, 1, 0), (2, 0, 0, -1), (2, 0, 0, 1)] {
                    let (a, b, c) = (x as i64 + dx, y as i64 + dy, z as i64 + dz);
                    let ar = area[i][axis * 2 + (dx + dy + dz > 0) as usize];
                    let inside = a >= 0 && b >= 0 && c >= 0 && (a as usize) < cx && (b as usize) < cy && (c as usize) < cz;
                    if !inside { if c < 0 { continue } cnt += 1_000 * ar; continue }
                    let Some(j) = self.ci(a as usize, b as usize, c as usize) else { continue };
                    if !open[j] { continue }
                    let k = if dx + dy + dz > 0 { give_face[i][axis] } else { give_face[j][axis] } * ar;
                    sum += p[j] * k;
                    cnt += k;
                }
                (sum - div[i] * 1_000 * crate::flow::PRESSURE_UNIT) - cnt * p[i]
            }).collect();
            let e = self.exposure.agg.correct(&r);
            for i in 0..len { if open[i] { p[i] += e[i] } }
            crate::flow::red_black_sor(&mut p, &colours, 1, &gs, &|ids, f| ids.iter().map(|&i| f(i)).collect());
        }
        self.vel = (0..len).map(|i| {
            let [x, y, z] = xyz[i];
            let mut vel = self.vel[i];
            for axis in 0..3 {
                let mut r = [x, y, z];
                r[axis] += 1;
                if r[axis] >= self.n[axis] {
                    if axis == 2 && open[i] { vel[2] = (vel[2] as i64 + p[i] / crate::flow::PRESSURE_UNIT).clamp(-crate::flow::MAX_SPEED, crate::flow::MAX_SPEED) as i32 }
                    continue;
                }
                let Some(j) = self.ci(r[0], r[1], r[2]).filter(|&j| open[i] && open[j] && area[i][axis * 2 + 1] > 0) else { vel[axis] = 0; continue };
                let v = vel[axis] as i64 - (p[j] - p[i]) * give_face[i][axis] / (1_000 * crate::flow::PRESSURE_UNIT);
                vel[axis] = v.clamp(-crate::flow::MAX_SPEED, crate::flow::MAX_SPEED) as i32;
            }
            vel
        }).collect();
        self.pressure = p;
    }

    /// Self-advection over one coarse step (as `Flow::carried`).
    fn carried(&self, xyz: &[[usize; 3]]) -> Vec<[i32; 3]> {
        const Q: i64 = 1_024;
        let n = [self.n[0] as i64, self.n[1] as i64, self.n[2] as i64];
        let at = |p: [i64; 3], a: usize| -> i64 {
            let mut q = p;
            for k in 0..3 { q[k] = if k == a { q[k].clamp(-1, n[k] - 1) } else { q[k].clamp(0, n[k] - 1) } }
            self.block_face(q[0], q[1], q[2], a)
        };
        xyz.iter().map(|&[x, y, z]| {
            let mut out = [0i32; 3];
            for a in 0..3 {
                let p = [x as i64, y as i64, z as i64];
                let mut u = [0i64; 3];
                for b in 0..3 {
                    if b == a { u[b] = at(p, a); continue }
                    let mut s = 0;
                    for (da, db) in [(0, 0), (0, 1), (1, 0), (1, 1)] {
                        let mut q = p;
                        q[a] += da;
                        q[b] -= db;
                        s += at(q, b);
                    }
                    u[b] = s / 4;
                }
                let mut f = [0i64; 3];
                for k in 0..3 { f[k] = p[k] * Q - u[k] * COARSE_DT.0 * Q / (1_000 * BLOCK_MM) }
                let (base, frac) = (f.map(|v| v.div_euclid(Q)), f.map(|v| v.rem_euclid(Q)));
                let mut v: i128 = 0;
                for corner in 0..8 {
                    let mut q = base;
                    let mut wgt: i128 = 1;
                    for k in 0..3 {
                        let hi = corner >> k & 1 == 1;
                        if hi { q[k] += 1 }
                        wgt *= if hi { frac[k] } else { Q - frac[k] } as i128;
                    }
                    v += wgt * at(q, a) as i128;
                }
                out[a] = v.div_euclid((Q * Q * Q) as i128) as i32;
            }
            out
        }).collect()
    }
}

/// `flow::give` over `dt_ms`.
fn give(c_milli2: i64, u: i64, dt_ms: i64) -> i64 {
    if c_milli2 <= 0 { return 1_000 }
    let x = c_milli2 as i128 * u.unsigned_abs() as i128 * dt_ms as i128 / 2;
    (1_000_000_000_000i128 / (1_000_000_000 + x)) as i64
}

/// `transport::conducted` over a coarse step.
fn conducted(linear: i64, g: i64, ca: i64, cb: i64) -> i64 {
    if ca <= 0 || cb <= 0 { return 0 }
    let gdt = (6 * g * COARSE_DT.0) as i128 * (1i128 << 32);
    let x = div_i128(gdt, ca as i128) + div_i128(gdt, cb as i128);
    div_i128(linear as i128 * (1i128 << 32), (1i128 << 32) + x) as i64
}

/// `transport::buoyant_churn` with a coarse cell's edge as the eddy (an
/// exact integer square root).
fn churn(t: i64, ambient: i64) -> i64 {
    let dt = (t - ambient).max(0) as i128;
    if dt == 0 { return 0 }
    let v2 = div_i128(9_807i128 * COARSE_MM as i128 * dt, ambient.max(1) as i128);
    crate::tables::isqrt(v2 as u64) as i64
}

/// |u|·dt/dx at the coarse level, of 2³², over one of `steps` sub-steps of
/// a coarse step's carrying.
#[inline]
fn share_c(u: i64, steps: i64) -> u64 { div_u128(u.unsigned_abs() as u128 * COARSE_DT.0 as u128 * (1u128 << 32), COARSE_MM as u128 * 1_000 * steps as u128) as u64 }

/// The most sub-steps a coarse step's carrying takes ([`Levels`]' CFL, as
/// the 10 cm level's `transport::advect_steps`): each carries at most a
/// cell's worth, so 8 × 40 cm per 200 ms, 16 m/s of outflow from a cell.
pub const COARSE_MAX_STEPS: i64 = 8;

#[inline]
fn face_share_c(total: u64, s: u64) -> Fraction {
    if total <= Fraction::ONE.0 { return Fraction(s) }
    Fraction(div_u128(s as u128 * Fraction::ONE.0 as u128, total as u128) as u64)
}

/// Coarse faces a window's flow gives, as [`Levels::window_faces`] finds
/// them: (the face's lower coarse cell, its axis) → (its 16 10 cm faces'
/// mean velocity, mm/s; where both sides' cells are in the world, the
/// velocities summed over the 10 cm faces air is carried through, and how
/// many those are).
type WindowFaces = std::collections::BTreeMap<([i64; 3], u8), (i64, Option<(i64, i64)>)>;

/// A coarse step's inputs to its coarse fluxes (`Levels::step_inputs`).
#[derive(Clone, Debug)]
struct StepInputs { sides: Vec<CSide>, bg_sides: Vec<CSide>, masks: Vec<u64>, faces16: Vec<[i64; 6]>, gas16: Vec<[i64; 6]>, counts: [u64; 2] }

/// [`share_c`] through a face with `open` of its `FACE16` 10 cm faces open,
/// from a cell with `kids` open children: each open 10 cm face carries
/// |u|·dt/(10 cm) of an open child's gas, as at 10 cm. `flow` is the face's
/// flow, velocity × open 10 cm faces (mm/s · faces, `Levels::gas_flows`).
/// The whole face of an all-open cell carrying `u · FACE16`: `share_c(u)`,
/// the same bits as before the open areas.
#[inline]
fn share_open(u: i64, flow: i64, open: i64, kids: i64, steps: i64) -> u64 {
    if open <= 0 || kids <= 0 || flow == 0 { return 0 }
    if open == FACE16 && kids == KIDS as i64 && flow == u * FACE16 { return share_c(u, steps) }
    div_u128(share_c(flow, steps) as u128 * R as u128, kids as u128) as u64
}

/// `transport::carry_from` for a coarse cell.
fn carry_c(f: &Fields, t: i64, share: Fraction, sign: i64) -> Flux {
    let mut out = Flux::default();
    for k in 0..GASES {
        let m = share.of_mass(Mass(f[k]));
        out.gas[k] = Mass(m.0 * sign);
        out.carried += Energy(carried(k, m, Temperature(t)).0 * sign);
    }
    out
}

fn add_flux(a: &mut Flux, b: &Flux) {
    a.energy += b.energy;
    a.carried += b.carried;
    for k in 0..GASES { a.gas[k] += b.gas[k] }
}

/// A cell's bytes in [`Levels::export_noted`].
pub const NOTED_BYTES: usize = 4 + (NF + 7) * 8;
/// A block's bytes in [`Levels::export_leaves`].
pub const LEAF_BLOCK_BYTES: usize = 4 + CC * 8;

/// Why a coarse cell's [`Geo`] read from a save isn't one `geo_of` or
/// `bg_geo` could make, if it isn't: the gas room of its KIDS cells, each
/// at most a cell's volume, and their mean drag, each at most the most
/// porous substance's whole-volume `flow::bed_drag`: its surface per
/// volume × 1 000 / 8 (2 500 000). Grass's and leaves' drag,
/// `flow::leaf_drag`, stays within it too: at most `foliage_drag` of
/// grass's one-sided leaf area, σ × 1 000 / 2 (σ 11 500: some 374 000), or
/// 0.15 of leaves' (σ 9 000: 675 000); a whole cell of either, as made,
/// some 5 000. (Its leaves and children's masks are
/// any bits: `leaf_layers` clamps each layer to 16 bits, and a mask holds
/// KIDS of them.)
fn geo_out_of_bounds(g: &Geo, subs: &[crate::substance::Substance]) -> Option<String> {
    let most_drag = subs.iter().map(|s| s.surface_per_volume as i64).max().unwrap_or(0) * 1_000 / 8;
    (!(0..=CELL_VOLUME_ML * KIDS as i64).contains(&g.room) || !(0..=most_drag).contains(&g.drag)).then(|| format!("a coarse cell's gas room {} ml or drag {} out of bounds", g.room, g.drag))
}

/// The leaves in coarse cell `c3`: the drag (`flow::leaf_drag`) of each of its
/// four 10 cm layers, over four cells of it, from the bottom (16 bits each).
fn leaf_layers(w: &World, c3: [usize; 3]) -> u64 {
    let mut l = [0i64; R];
    for k in 0..KIDS {
        let g = kid_xyz(c3, k);
        let cell = w.get(g[0], g[1], g[2]);
        if cell.substance == GRASS || cell.substance == LEAVES { l[k / (R * R)] += crate::flow::leaf_drag(cell, &w.subs) }
    }
    l.iter().enumerate().fold(0, |m, (k, &v)| m | (crate::flow::layer(v, R * R).clamp(0, 0xffff) as u64) << (16 * k))
}

/// A coarse cell's side, from its fields.
pub fn coarse_side(f: &Fields, room: i64, permeable: bool, drag: i64, ambient: Temperature) -> CSide {
    let mut cap = 0i64;
    for k in 0..GASES { cap += (Mass(f[k]) * GAS_SPECIFIC_HEAT[k]).0 }
    let latent = (Mass(f[Gas::Vapour as usize]) * LATENT_HEAT_VAPOUR).0;
    let t = if cap > 0 { (Energy(f[ENERGY] - latent) / HeatCapacity(cap)).0 } else { 0 };
    let fresh: i64 = FRESH_AIR.iter().map(|m| m.0).sum();
    let mass: i64 = f[..GASES].iter().sum();
    let fits = if t > 0 { div_i128(fresh as i128 * room as i128 * ambient.0 as i128, CELL_VOLUME_ML as i128 * t as i128) as i64 } else { i64::MAX };
    CSide { t, room, permeable, excess: (mass - fits).max(0), cap, drag, kids: KIDS as i64 }
}

/// Conduction, mixing, pressure and carrying across one face between two
/// coarse cells over a coarse step, lower cell first: fv-core's face rules
/// (`transport::diffuse_face`, `advect`) at 40 cm and 200 ms. `u` is the
/// coarse flow's velocity across the face (mm/s, + toward the upper
/// cell); `total_lo`/`total_hi` each side's whole outflow share; `outside`
/// marks the box's surroundings on the upper or lower side (−1 / +1, 0: none),
/// which gives as a large reservoir does. `open16`: the face's 10 cm faces
/// air is carried through (both children across it open), of `FACE16`:
/// mixing and carrying go through those; `gas16`: its 10 cm faces through
/// which the two cells' gas meets (`Levels::cell_faces_pores`: open
/// children, or a ground cell's pores): with none, the face is closed and
/// no gas mixes or pushes across it (a wall of solid children between a
/// room's air and the air outside). `flow`: what it carries,
/// velocity × open 10 cm faces (`Levels::gas_flows`). Carrying is one of
/// `steps` sub-steps (`total_lo`/`total_hi` for one sub-step);
/// `carry_only`: a later sub-step, carrying alone.
#[allow(clippy::too_many_arguments)]
pub fn coarse_face(lo: &Fields, a: &CSide, hi: &Fields, b: &CSide, u: i64, axis: usize, open16: i64, gas16: i64, flow: i64, total_lo: u64, total_hi: u64, outside: i64, ambient: Temperature, gen: bool, steps: i64, carry_only: bool) -> Flux {
    let mut f = Flux::default();
    if !carry_only { coarse_face_still(&mut f, lo, a, hi, b, u, axis, open16, gas16, ambient) }
    // Carrying, upwind from the old state.
    let (sign, s) = carry_src(a, b, u, open16, flow, total_lo, total_hi, outside, gen, steps);
    if sign > 0 { add_flux(&mut f, &carry_c(lo, a.t, s, 1)) }
    if sign < 0 { add_flux(&mut f, &carry_c(hi, b.t, s, -1)) }
    f
}

/// [`coarse_face`]'s carrying, split from the donor's fields: which side
/// gives (+1: the lower, −1: the upper, 0: nothing is carried) and the
/// donor's share. `carry_c(donor, donor's t, share, sign)` is exactly the
/// carry `coarse_face` adds; everything here is fixed over a coarse step's
/// sub-steps (the flow, the open faces and each cell's whole outflow share
/// don't change between them), only the donor's fields and temperature move.
/// (`gen`, a generated world: open water lets air over it but has no
/// room for any, so nothing is carried into it.)
#[allow(clippy::too_many_arguments)]
fn carry_src(a: &CSide, b: &CSide, u: i64, open16: i64, flow: i64, total_lo: u64, total_hi: u64, outside: i64, gen: bool, steps: i64) -> (i64, Fraction) {
    if flow == 0 || open16 <= 0 || (gen && !(a.room > 0 && b.room > 0)) { return (0, Fraction(0)) }
    if flow > 0 {
        // The outside below gives speed·dt/dx of itself; a cell its scaled share.
        let s = if outside < 0 { Fraction(share_open(u, flow, open16, KIDS as i64, steps).min(Fraction::ONE.0)) } else { face_share_c(total_lo, share_open(u, flow, open16, a.kids, steps)) };
        (1, s)
    } else {
        let s = if outside > 0 { Fraction(share_open(u, flow, open16, KIDS as i64, steps).min(Fraction::ONE.0)) } else { face_share_c(total_hi, share_open(u, flow, open16, b.kids, steps)) };
        (-1, s)
    }
}

/// [`coarse_face`]'s conduction, mixing and pressure (once a coarse step).
#[allow(clippy::too_many_arguments)]
fn coarse_face_still(f: &mut Flux, lo: &Fields, a: &CSide, hi: &Fields, b: &CSide, u: i64, axis: usize, open16: i64, gas16: i64, ambient: Temperature) {
    // Conduction through the gas: two half-cells of 2·k·L in series is k·L.
    let g = AIR_CONDUCTIVITY * COARSE_MM;
    let linear = ((Conductance(g) * (Temperature(a.t) - Temperature(b.t))) * COARSE_DT).0;
    f.energy = Energy(conducted(linear, g, a.cap, b.cap));
    if a.room > 0 && b.room > 0 && gas16 > 0 {
        // Mixing: still-air exchange grows with the edge, turbulent with the
        // face, both over four fine ticks; counted in thousandths of a cell.
        let ch = churn(a.t.max(b.t), ambient.0);
        let ch = if axis == 2 { ch } else { ch * ENTRAINMENT_PERMILLE / 1_000 };
        let q = MIX_QUANTUM_UL * KIDS as i64;
        let per_tick = STILL_MIX_UL * R as i64 + (u.abs() + ch) * TURBULENT_MIX_NL_PER_MM_S * (R * R) as i64 / 1_000;
        let mut ul = per_tick * SUBCYCLE as i64 / q * q;
        if open16 <= 0 { ul = ul / SEEP_DIVISOR / q * q } else if open16 < FACE16 { ul = ul * open16 / FACE16 / q * q }
        let ul = ul.min(a.room.min(b.room) * 1_000 / 8 / q * q) as i128;
        for k in 0..GASES {
            let out_a = Mass(div_i128(lo[k] as i128 * ul, a.room as i128 * 1_000) as i64);
            let out_b = Mass(div_i128(hi[k] as i128 * ul, b.room as i128 * 1_000) as i64);
            f.gas[k] += out_a - out_b;
            f.carried += carried(k, out_a, Temperature(a.t)) - carried(k, out_b, Temperature(b.t));
        }
        // Pressure: the overpressure relaxes as it does over four fine
        // ticks of an eighth each (1 − (7/8)⁴ = 1695/4096).
        if a.excess != 0 || b.excess != 0 {
            let both_solid = !a.permeable && !b.permeable;
            let vol = a.room.min(b.room) as i128;
            let over = div_i128(a.excess as i128 * vol, a.room as i128) - div_i128(b.excess as i128 * vol, b.room as i128);
            let push = div_i128(over * 1_695, 4_096 * if both_solid { SEEP_DIVISOR as i128 } else { 1 }) as i64;
            let (from, from_side, sign) = if push >= 0 { (lo, a, 1) } else { (hi, b, -1) };
            let total: i64 = from[..GASES].iter().sum();
            if total > 0 && push != 0 {
                let push = push.abs().min(total / 8);
                for k in 0..GASES {
                    let m = Mass(mul_div(push, from[k], total) as i64);
                    f.gas[k] += Mass(m.0 * sign);
                    f.carried += Energy(carried(k, m, Temperature(from_side.t)).0 * sign);
                }
            }
        }
    }
}

/// One coarse face's carrying over a coarse step's later sub-steps
/// ([`Levels::coarse_fluxes_into`]): built once in the first sub-step, since
/// the flow, each donor's share and the background's own carrying (a
/// generated world) are fixed over the step — only the donor's fields and
/// temperature move between sub-steps. So are a window's faces: the map of
/// them (`window_faces`) is made before the first sub-step and only read in
/// it, and the background they net moves by the same flow and shares; where
/// the window's flow is solved within a step, `window_fluxes_again` works
/// the whole step out again, these with it. `donor` is the cell whose fields are
/// carried (`NO_CELL`: none, or the box's outside, whose carrying is fixed);
/// `fixed` is that fixed carrying net of the background's own.
struct CarryFace { lo: u32, hi: u32, donor: u32, sign: i8, share: Fraction, fixed: Flux }
const NO_CELL: u32 = u32::MAX;

/// Children of a coarse cell, as a cell's 64 children are numbered:
/// (z·4 + y)·4 + x within the coarse cell.
#[inline]
fn kid_xyz(c3: [usize; 3], k: usize) -> [usize; 3] { [c3[0] * R + k % R, c3[1] * R + k / R % R, c3[2] * R + k / (R * R)] }

/// The fair remainder: `r` units to the children with the largest
/// fractional parts (`frac`), ties broken by a hash of the child's global
/// coordinates and the field, so any traversal gives the same.
fn place_remainder(out: &mut [i64; KIDS], frac: &[i128; KIDS], r: i64, gc: [usize; 3], field: usize) {
    if r <= 0 { return }
    let key = |k: usize| {
        let g = [gc[0] + k % R, gc[1] + k / R % R, gc[2] + k / (R * R)];
        mix((g[0] as u64) | (g[1] as u64) << 20 | (g[2] as u64) << 40 | (field as u64) << 60)
    };
    let mut idx: Vec<usize> = (0..KIDS).collect();
    idx.sort_by(|&a, &b| frac[b].cmp(&frac[a]).then(key(a).cmp(&key(b))));
    for &k in idx.iter().take(r as usize) { out[k] += 1 }
}

/// How a remainder is placed (spike B; `IndexOrder` only to measure its bias).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Remainder { IndexOrder, Fair }

/// A coarse cell's content `p` as 64 children summing exactly to it: a
/// limited linear profile (spike B). `nb[axis] = (minus, plus)` neighbour
/// contents (None: no slope on that axis). `gc` is the global fine
/// coordinate of child 0.
pub fn prolong(p: i64, nb: [(Option<i64>, Option<i64>); 3], gc: [usize; 3], field: usize, mode: Remainder) -> [i64; KIDS] {
    let mut s = [0i128; 3];
    for a in 0..3 {
        let (Some(m), Some(pl)) = nb[a] else { continue };
        let (d1, d2) = ((pl - p) as i128, (p - m) as i128);
        s[a] = if d1.signum() == d2.signum() { d1.signum() * d1.abs().min(d2.abs()) } else { 0 };
    }
    let p8 = 8 * p as i128;
    let sum_abs: i128 = s.iter().map(|v| v.abs()).sum();
    if 3 * sum_abs > p8 { for v in s.iter_mut() { *v = if p8 > 0 { *v * p8 / (3 * sum_abs) } else { 0 } } }
    let mut out = [0i64; KIDS];
    let mut frac = [0i128; KIDS];
    let mut given = 0i64;
    for k in 0..KIDS {
        let o = [(k % 4) as i128 * 2 - 3, ((k / 4) % 4) as i128 * 2 - 3, (k / 16) as i128 * 2 - 3];
        let v = p8 + s[0] * o[0] + s[1] * o[1] + s[2] * o[2];
        out[k] = v.div_euclid(512) as i64;
        frac[k] = v.rem_euclid(512);
        given += out[k];
    }
    let r = p - given;
    match mode {
        Remainder::Fair => place_remainder(&mut out, &frac, r, gc, field),
        Remainder::IndexOrder => for k in 0..r.max(0) as usize { out[k] += 1 },
    }
    out
}

/// `p` shared by gas room: child k gets ⌊p·room_k/Σroom⌋, and the
/// remainder by the fair rule.
fn share_by_room(p: i64, rooms: &[i64; KIDS], gc: [usize; 3], field: usize) -> [i64; KIDS] {
    let total: i128 = rooms.iter().map(|&r| r as i128).sum();
    let mut out = [0i64; KIDS];
    // No room at all (water filled the pores round the gas): shared evenly,
    // so nothing is lost (the fine level then pushes it out).
    if total <= 0 { return share_by_room(p, &[1; KIDS], gc, field) }
    let mut frac = [0i128; KIDS];
    let mut given = 0i64;
    for k in 0..KIDS {
        let v = p as i128 * rooms[k] as i128;
        out[k] = v.div_euclid(total) as i64;
        frac[k] = v.rem_euclid(total);
        given += out[k];
    }
    // Only children with room take a remainder (a zero fraction sorts last;
    // with r < the number of children with room it never reaches them).
    place_remainder(&mut out, &frac, p - given, gc, field);
    out
}

/// The two levels' state (see the module docs).
#[derive(Clone, Debug)]
pub struct Levels {
    pub p: Params,
    /// Coarse cells per axis.
    pub nc: [usize; 3],
    /// Bricks per axis.
    pub nb: [usize; 3],
    /// Every coarse cell's gases and gas energy: uncovered ones are state,
    /// covered ones the sum of their children (as of the last coarse step).
    pub coarse: Vec<Fields>,
    /// Per brick: coarse.
    pub is_coarse: Vec<bool>,
    /// Per brick: regrids since it was last tagged.
    pub age: Vec<u32>,
    /// Per coarse cell: gas temperature at the last regrid, mK.
    pub last_t: Vec<i64>,
    pub flow: CoarseFlow,
    /// Fine ticks done in the current coarse step.
    pub sub: u64,
    /// Coarse steps done.
    pub steps: u64,
    /// What the fine level moved across the level edge this coarse step,
    /// per coarse cell (from the coarse side).
    pub register: Vec<Fields>,
    /// Each gas pulled from each coarse cell's ghost so far this step (gross).
    pub pulled: Vec<[i64; GASES]>,
    /// The coarse fluxes of this step, from its old state.
    pub dc: Vec<Fields>,
    /// What this step's coarse faces exchange with the outside (booked at its end).
    pub edge_tally: Tally,
    /// Per brick: a command reached it while coarse.
    pub touched: Vec<bool>,
    /// Why each brick was wanted at 10 cm at the last regrid (`WHY_*` bits,
    /// by brick key, sorted): a diagnostic only, never read by the step.
    pub why: Vec<([i32; 3], u8)>,
    // Derived within a coarse step.
    edges: Vec<Edge>,
    ghosts_of: Vec<u32>,
    beside: Vec<bool>,
    /// The ghost cells of coarse bricks (brick by brick, in `coarse_list` order).
    saved: Vec<Cell>,
    coarse_list: Vec<usize>,
    /// Counters for cost measurements (not state).
    pub fine_cell_steps: u64,
    pub coarse_cell_steps: u64,
    pub regrids_changed: u64,
    /// The first coarse cell found negative after a coarse step: (step, cell).
    pub first_negative: Option<(u64, usize)>,
    /// Windows hold every brick of their box (a test switch: the sparse
    /// windows, which leave out coarse bricks of clear air, give the same
    /// bits). Not state.
    pub dense_windows: bool,
    /// Sparse pool: what each coarse cell's kept solids give its faces and
    /// the regrid (gas room, openness, drag, solid fuel), worked out when
    /// its brick went coarse (kept solids don't change while coarse).
    geo: Vec<Geo>,
    /// Sparse pool: the windows (lowest and highest brick key, inclusive)
    /// that the fine flow, radiation and structure cover: one per cluster
    /// of resident bricks, in key order of their corners.
    pub windows: Vec<[[i32; 3]; 2]>,
    /// Where pieces' cells are, falling or asleep (cells): the bricks around
    /// them and below them are refined at every coarse step's end, so a
    /// piece always lands in 10 cm cells, and a sleeping one exchanges heat
    /// and gas with 10 cm cells.
    pub hold: Vec<[usize; 3]>,
    /// Sparse pool: bricks to refine at the next coarse step's end (coarse
    /// cells the structure check found in a loose piece).
    pub refine_soon: Vec<[i32; 3]>,
    /// Loose pieces the structure check found holding coarse cells, waiting
    /// for their bricks to refine (a count, for tests; not state).
    pub deferred: u64,
    /// The running limits this build steps by ([`LIMITS`]; a test may set
    /// lower ones, on every peer alike). Not state: a constant of the build.
    pub limits: Limits,
    /// Where the counts stood against [`Levels::limits`] when they were last
    /// read, at a coarse step's end ([`Levels::read_limits`]): derived from
    /// hashed state there, before the regrid that uses it. Not state.
    pub limit_now: LimitNow,
    /// The most resident bricks the fire and the tags may refine up to,
    /// read with [`Levels::limit_now`]: the resident limit, or the resident
    /// bricks then if another count is full. Not state.
    pub limit_cap: usize,
    /// The bricks the fire or the tags wanted at 10 cm that the limit held
    /// at 40 cm at the last coarse step's end, in the order they were held
    /// (for the stats line and tests; not state).
    pub limit_held: Vec<[i32; 3]>,
    /// A window's box let go between ticks ([`WindowBox::release`]) keeps
    /// its cells' block and lends it to the next tick's diffusion
    /// ([`WindowBox::lent`]); off, it frees the block and its ghosts' copy
    /// (more memory off every phase, but allocated and first touched again
    /// each tick). The same bits either way; not state.
    pub window_lend: bool,
    /// The level bricks ([`Slots`]): every brick of a whole box.
    pub slots: Slots,
    /// A generated world: heat this tick that coarse air without room
    /// couldn't take, booked to the climate store at the tick's end.
    pub to_climate: i128,
    /// A generated world: gas this tick's fine/coarse faces moved as the
    /// background's own exchange (`background_face_at`), booked to the climate
    /// store at the tick's end.
    pub to_climate_gas: [i128; GASES],
    /// Diagnostics, never read by the step: the coarse faces moved so far,
    /// and those the limiter scaled.
    pub limiter_counts: [u64; 2],
    /// This coarse step's inputs to its coarse fluxes, kept within its
    /// first tick (for [`Levels::window_fluxes_again`]; never saved).
    step_inputs: Option<Box<StepInputs>>,
    /// A generated world: the coarse flow of its background air alone (the
    /// wind over the terrain, no fire), solved each coarse step beside
    /// `flow`. Each face's steady exchange between two cells' background
    /// air is netted with it, not with `flow`: where the fire's flow drives
    /// air into a cell it has drained, netting with that flow cancelled the
    /// refill from its neighbours' background air, and cells beside the
    /// fine level emptied step after step. State (saved and hashed).
    pub bg_flow: Option<CoarseFlow>,
    /// Each small source's column's purse ([`SMALL_RISE`]) that isn't full,
    /// by its top coarse cell (x, y, z in the box's coarse cells, sorted):
    /// what it holds, µJ, and the level tick it was last filled to. A
    /// column with no entry holds a full purse. State (saved and hashed).
    pub purse: Vec<([u16; 3], i64, u64)>,
    /// A generated world's extra state (see "Generated world" below).
    pub gen: Option<Box<GenLevels>>,
}

/// A coarse cell's kept solids, as its faces and the regrid see them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Geo { room: i64, permeable: bool, drag: i64, fuel: bool,
    /// Its leaves ([`leaf_layers`]).
    leaf: u64,
    /// Which children air is carried through (bit `k` for child `k`, as
    /// `kid_xyz` numbers them): the flows' open faces are counted from these
    /// (derived from the kept solids, as the rest).
    open: u64,
    /// Which children have any room for gas (open air or a solid's pores):
    /// gas mixes and pushes across a coarse face only between two of these.
    pores: u64 }

/// A transfer `q` stopped at `limit`, what brings the two sides to their
/// shared temperature: none where the limit is the other way (rounding at
/// the shared temperature), else the smaller.
fn toward(q: Energy, limit: Energy) -> Energy {
    if q.0 == 0 || (q.0 > 0) != (limit.0 > 0) { return Energy::ZERO }
    if q.0.abs() > limit.0.abs() { limit } else { q }
}

/// Whether a coarse brick's kept solid keeps what radiation gives or takes
/// ([`Levels::kept_heat`] then trades it with the air): ground, walls and
/// open water, and blades, leaves and twigs. (Open water is permeable and
/// has no surface, so it was left out, and its change went to its 40 cm
/// cell's air; the water, kept as it was, took the same again each tick.
/// A pool on soil, its cell's only air the soil's pores, by a hot stone:
/// that air 462 K off its ground in 200 ticks, in a box held whole.)
fn keeps_heat(c: &Cell, subs: &[Substance]) -> bool { c.opaque(subs) || c.open_water() || c.has_solid() && subs[c.substance as usize].surface_per_volume > 0 }

/// Changes to the kept solids of brick `k` of a box (not a generated
/// world) that the pool doesn't hold, its `w.kept`: each (place in the
/// brick, core, surface). Its cells are read from there afresh each tick,
/// so a change given to the air instead came again every tick, and in
/// ground whose only air is its pores that air went hundreds of degrees
/// off its stone (WO31 bug 47's pattern; a generated world's goes to the
/// climate store, [`Levels::heat_ground`]).
fn heat_kept(w: &mut World, k: [i32; 3], d: &[(usize, i64, i64)]) {
    if d.is_empty() { return }
    let kept = w.kept.get_mut(&k).expect("a coarse brick without cells has kept solids");
    let mut cells = kept.expand();
    for &(l, ds, dk) in d {
        cells[l].solid_energy.0 += ds;
        cells[l].skin.0 += dk;
        // (Past 0 °C its water freezes or melts, as a resident brick's does: `kept_heat`.)
        crate::chem::freeze_and_melt(&mut cells[l], &w.subs);
    }
    *kept = crate::world::Kept::of(&cells);
}

/// The kept solids' surface heat transfer to the coarse air beside them, per
/// open 10 cm face: 10 W/(m²·K) (still air), as µW/K.
const KEPT_H: i64 = 10 * FACE_MM2;

/// Of 16ths of the old content: the most a coarse cell beside the fine
/// level keeps back for the fine level's pulls over a coarse step
/// (`edge_reserve`), and of its sensible heat gives through its coarse
/// faces (with what they bring in).
const EDGE_SHARE_16: i64 = 7;

/// Why a brick was wanted at 10 cm (`Levels::why`): flames, burning fuel or
/// fuel gas; a spread of temperature (or fuel warming up); a spread of soot;
/// within the buffer of a tagged brick; kept by the hysteresis; other
/// (edited, pinned, fallen ground).
pub const WHY_FLAME: u8 = 1;
pub const WHY_HEAT: u8 = 2;
pub const WHY_SMOKE: u8 = 4;
pub const WHY_BUFFER: u8 = 8;
pub const WHY_KEPT: u8 = 16;
pub const WHY_OTHER: u8 = 32;

/// The coarse limiter's slot for a cell's sensible heat (after the gases).
const SENSIBLE: usize = GASES;

/// Below this many items the bookkeeping loops stay on the calling thread.
#[cfg_attr(not(feature = "parallel"), allow(dead_code))]
const PAR_MIN: usize = 256;

/// `f(i)` for every `i` in `0..n`, in index order (on worker threads with
/// the `parallel` feature: each item depends only on what `f` reads, so
/// any split gives the same bits).
fn per_index<T: Send>(n: usize, f: impl Fn(usize) -> T + Sync) -> Vec<T> {
    #[cfg(feature = "parallel")]
    {
        use rayon::prelude::*;
        if crate::world::parallel() && n >= PAR_MIN { return (0..n).into_par_iter().with_min_len(32).map(|i| f(i)).collect() }
    }
    (0..n).map(f).collect()
}

/// [`per_index`] for heavy items: on worker threads from `min` items.
fn per_index_min<T: Send>(n: usize, min: usize, f: impl Fn(usize) -> T + Sync) -> Vec<T> {
    #[cfg(feature = "parallel")]
    {
        use rayon::prelude::*;
        if crate::world::parallel() && n >= min { return (0..n).into_par_iter().map(|i| f(i)).collect() }
    }
    let _ = min;
    (0..n).map(f).collect()
}

/// `f(i, chunk)` for each `len`-long chunk of `v` (as `per_index`: each
/// chunk is written only from what `f` reads).
fn per_chunk<T: Send>(v: &mut [T], len: usize, f: impl Fn(usize, &mut [T]) + Sync) {
    #[cfg(feature = "parallel")]
    {
        use rayon::prelude::*;
        if crate::world::parallel() && v.len() / len >= 8 { v.par_chunks_mut(len).enumerate().for_each(|(i, c)| f(i, c)); return }
    }
    for (i, c) in v.chunks_mut(len).enumerate() { f(i, c) }
}

/// `a × b / c` of a gas or energy and a room (truncated toward 0), as the
/// 128-bit sum gives it: in 64 bits when the product fits (the same quotient).
#[inline]
fn share_room(a: i64, b: i64, c: i64) -> i64 {
    debug_assert!(c > 0, "share_room divides by a positive total");
    match a.checked_mul(b) { Some(p) => p / c, None => (a as i128 * b as i128 / c as i128) as i64 }
}

/// What a coarse cell's gas holds as sensible heat (its energy less its
/// vapour's latent heat), not below 0.
fn sensible(f: &Fields) -> i64 {
    (f[ENERGY] - (Mass(f[Gas::Vapour as usize].max(0)) * LATENT_HEAT_VAPOUR).0).max(0)
}

/// `v × ppm / FULL`, rounded toward 0.
fn scaled_toward_0(v: i64, ppm: i64) -> i64 { v.signum() * mul_div(v.abs(), ppm, FULL) as i64 }

/// A coarse face scaled by the limiter: its gas by `p`, the heat its gas
/// carries latent heat first (the scaled vapour's, exactly) and its
/// sensible heat by `p`, its conduction by `ph`. Sensible heat rounds toward
/// 0, so a face never takes more of a cell's sensible heat than `p` (or
/// `ph`) of what it would have, nor turns from giving to taking.
fn scale_face(f: &mut Flux, p: i64, ph: i64) {
    if p < FULL {
        let vap = Gas::Vapour as usize;
        let sensible = f.carried.0 - (f.gas[vap] * LATENT_HEAT_VAPOUR).0;
        for k in 0..GASES { f.gas[k] = Mass(mul_div(f.gas[k].0, p, FULL) as i64) }
        f.carried = Energy(scaled_toward_0(sensible, p) + (f.gas[vap] * LATENT_HEAT_VAPOUR).0);
    }
    if ph < FULL { f.energy = Energy(scaled_toward_0(f.energy.0, ph)) }
}

impl Levels {
    /// The levels over `w`, with the bricks in `coarse` held coarse (their
    /// gas folded into coarse cells: exact sums).
    pub fn new(w: &World, p: Params, coarse: &[bool]) -> Levels {
        assert!(w.index.full, "levels need a whole box");
        let nb = [w.bx, w.by, w.bz];
        let nc = [w.nx / R, w.ny / R, w.nz / R];
        let n = nc[0] * nc[1] * nc[2];
        let bricks = nb[0] * nb[1] * nb[2];
        assert_eq!(coarse.len(), bricks);
        let mut lv = Levels {
            slots: Slots::dense(nb), gen: None, to_climate: 0, to_climate_gas: [0; GASES], limiter_counts: [0; 2], step_inputs: None, bg_flow: None, purse: Vec::new(),
            p, nc, nb, coarse: vec![[0; NF]; n], is_coarse: coarse.to_vec(), age: vec![u32::MAX / 2; bricks], last_t: vec![0; n],
            flow: CoarseFlow::new(nc), sub: 0, steps: 0, register: vec![[0; NF]; n], pulled: vec![[0; GASES]; n], dc: vec![[0; NF]; n],
            edge_tally: Tally::default(), touched: vec![false; bricks], why: Vec::new(), edges: Vec::new(), ghosts_of: vec![0; n], beside: vec![false; n],
            saved: Vec::new(), coarse_list: Vec::new(), fine_cell_steps: 0, coarse_cell_steps: 0, regrids_changed: 0, first_negative: None, dense_windows: dense_windows_asked(),
            geo: Vec::new(), windows: vec![[[0; 3], [nb[0] as i32 - 1, nb[1] as i32 - 1, nb[2] as i32 - 1]]], hold: Vec::new(), refine_soon: Vec::new(), deferred: 0, limits: LIMITS, limit_now: LimitNow::Under, limit_cap: usize::MAX, limit_held: Vec::new(), window_lend: true,
        };
        for b in 0..bricks { assert!(!coarse[b] || lv.may_coarsen(w, b), "brick {b} holds bonded solids or a fire: it can't be coarse") }
        lv.restrict_all(w);
        if lv.p.sparse { lv.geo = (0..n).map(|c| lv.geo_of(w, c)).collect() }
        let sides = lv.sides(w);
        for c in 0..n { lv.last_t[c] = sides[c].t }
        lv
    }

    /// The levels' arrays for `w`'s box, nothing worked out (a checkpoint fills them).
    fn blank(w: &World, p: Params) -> Levels {
        let nb = [w.bx, w.by, w.bz];
        let nc = [w.nx / R, w.ny / R, w.nz / R];
        let n = nc[0] * nc[1] * nc[2];
        let bricks = nb[0] * nb[1] * nb[2];
        Levels {
            slots: Slots::dense(nb), gen: None, to_climate: 0, to_climate_gas: [0; GASES], limiter_counts: [0; 2], step_inputs: None, bg_flow: None, purse: Vec::new(),
            p, nc, nb, coarse: vec![[0; NF]; n], is_coarse: vec![false; bricks], age: vec![u32::MAX / 2; bricks], last_t: vec![0; n],
            flow: CoarseFlow::new(nc), sub: 0, steps: 0, register: vec![[0; NF]; n], pulled: vec![[0; GASES]; n], dc: vec![[0; NF]; n],
            edge_tally: Tally::default(), touched: vec![false; bricks], why: Vec::new(), edges: Vec::new(), ghosts_of: vec![0; n], beside: vec![false; n],
            saved: Vec::new(), coarse_list: Vec::new(), fine_cell_steps: 0, coarse_cell_steps: 0, regrids_changed: 0, first_negative: None, dense_windows: dense_windows_asked(),
            geo: vec![Geo::default(); n], windows: vec![[[0; 3], [nb[0] as i32 - 1, nb[1] as i32 - 1, nb[2] as i32 - 1]]], hold: Vec::new(), refine_soon: Vec::new(), deferred: 0, limits: LIMITS, limit_now: LimitNow::Under, limit_cap: usize::MAX, limit_held: Vec::new(), window_lend: true,
        }
    }

    /// A coarse cell's [`Geo`] from its children's cells (resident).
    fn geo_of(&self, w: &World, c: usize) -> Geo {
        let subs = &w.subs;
        let (mut room, mut permeable, mut drag, mut fuel, mut open, mut pores) = (0i64, true, 0i64, false, 0u64, 0u64);
        let c3 = self.cxyz(c);
        for k in 0..KIDS {
            let g = kid_xyz(c3, k);
            let cell = w.get(g[0], g[1], g[2]);
            room += cell.gas_volume_ml(subs);
            permeable &= cell.permeable(subs);
            open |= (transport::airy(cell, subs) as u64) << k;
            pores |= ((cell.gas_volume_ml(subs) > 0) as u64) << k;
            drag += crate::flow::bed_drag(cell, subs);
            fuel |= cell.solid[VOLATILE].0 > 0 || cell.solid[CHAR].0 > 0;
        }
        Geo { room, permeable, drag: drag / KIDS as i64, fuel, leaf: leaf_layers(w, c3), open, pores }
    }

    /// Level brick `g`'s key (a whole box's are numbered over the box, x fastest).
    #[inline]
    pub fn gkey(&self, g: usize) -> [i32; 3] { self.slots.keys[g] }
    /// The level brick at key `k` (one the levels cover).
    #[inline]
    pub fn gidx(&self, k: [i32; 3]) -> usize { self.slots.get(k).expect("a brick the levels cover") }
    /// The level brick at key `k`, if the levels cover it.
    #[inline]
    pub fn slot_of(&self, k: [i32; 3]) -> Option<usize> { self.slots.get(k) }
    /// Whether brick `k` is coarse (a brick the levels don't cover is).
    #[inline]
    pub fn is_coarse_key(&self, k: [i32; 3]) -> bool { self.slots.get(k).map_or(true, |g| self.is_coarse[g]) }
    /// Every level brick: every brick of a whole box.
    pub fn box_bricks(&self) -> usize { self.slots.len() }
    /// The box brick held in world slot `s` (the same number in a whole box).
    #[inline]
    fn g_of(&self, w: &World, s: usize) -> usize { if w.index.full { s } else { self.gidx(w.index.keys[s]) } }

    /// Coarse cell (x, y, z) (coarse coordinates), if the levels cover its brick.
    #[inline]
    pub fn cidx_opt(&self, x: usize, y: usize, z: usize) -> Option<usize> {
        let s = self.slots.get([(x / CPB) as i32, (y / CPB) as i32, (z / CPB) as i32])?;
        Some(s * CC + ((z % CPB) * CPB + y % CPB) * CPB + x % CPB)
    }
    #[inline]
    pub fn cidx(&self, x: usize, y: usize, z: usize) -> usize { self.cidx_opt(x, y, z).expect("a coarse cell the levels cover") }
    #[inline]
    pub fn cxyz(&self, c: usize) -> [usize; 3] {
        let k = self.slots.keys[c / CC];
        let j = c % CC;
        [k[0] as usize * CPB + j % CPB, k[1] as usize * CPB + j / CPB % CPB, k[2] as usize * CPB + j / (CPB * CPB)]
    }
    #[inline]
    pub fn brick_of_coarse(&self, c: usize) -> usize { c / CC }
    #[inline]
    pub fn covered(&self, c: usize) -> bool { !self.is_coarse[self.brick_of_coarse(c)] }
    pub fn any_coarse(&self) -> bool { self.is_coarse.iter().any(|&c| c) }
    pub fn coarse_bricks(&self) -> usize { self.is_coarse.iter().filter(|&&c| c).count() }
    /// The coarse cell over fine cell (x, y, z).
    #[inline]
    pub fn coarse_of(&self, x: usize, y: usize, z: usize) -> usize { self.cidx(x / R, y / R, z / R) }

    fn order(&self, n: usize) -> Vec<usize> {
        let mut v: Vec<usize> = (0..n).collect();
        match self.p.order {
            Order::Canonical => {}
            Order::Reverse => v.reverse(),
            Order::Shuffled(seed) => { let mut s = seed; for i in (1..n).rev() { s = mix(s); v.swap(i, (s % (i as u64 + 1)) as usize) } }
        }
        v
    }

    /// The world cells of coarse cell `c` (its 64 children), in child order.
    fn kids(&self, w: &World, c: usize) -> [usize; KIDS] {
        let c3 = self.cxyz(c);
        core::array::from_fn(|k| { let g = kid_xyz(c3, k); w.idx(g[0], g[1], g[2]) })
    }

    /// Whether brick `b` may be held coarse: no bonded solid, no fire.
    /// Bricks with fire: a lit cell, a flame, or fuel at or above the hot-solid tag.
    pub fn fire_bricks(&self, w: &World) -> Vec<bool> {
        let subs = &w.subs;
        let hot = self.p.tags.hot_solid;
        per_index(w.bricks(), |b| w.cells[b * BRICK_CELLS..(b + 1) * BRICK_CELLS].iter().any(|c| c.lit || c.flame.0 != 0
            || ((c.solid[VOLATILE].0 > 0 || c.solid[CHAR].0 > 0) && (c.surface_temperature(subs) >= hot || c.solid_temperature(subs) >= hot))))
    }

    /// Bricks within the fire reach ([`Levels::fire_reach`]) of a brick with
    /// fire (Chebyshev distance, in brick keys): these are always at 10 cm.
    pub fn near_fire(&self, w: &World) -> Vec<bool> {
        let fire = self.fire_bricks(w);
        let (r, down) = self.fire_reach();
        let mut near = vec![false; self.box_bricks()];
        for b in 0..w.bricks() {
            if !fire[b] { continue }
            let k = w.index.keys[b];
            for dz in -down..=r { for dy in -r..=r { for dx in -r..=r {
                if let Some(g) = self.in_box([k[0] + dx, k[1] + dy, k[2] + dz]) { near[g] = true }
            }}}
        }
        near
    }

    /// The fire reach (sideways and up, down), in bricks: 3,1,3 in a box,
    /// [`GEN_FIRE_REACH_BRICKS`] every way in a generated world.
    pub fn fire_reach(&self) -> (i32, i32) {
        if self.gen.is_some() { (GEN_FIRE_REACH_BRICKS, GEN_FIRE_REACH_BRICKS) } else { (FIRE_REACH_BRICKS, FIRE_REACH_DOWN_BRICKS) }
    }

    /// The box brick at key `k`, if it is inside the box.
    #[inline]
    fn in_box(&self, k: [i32; 3]) -> Option<usize> { self.slots.get(k) }

    /// Refines every coarse brick within reach of a fire (at a coarse step's end).
    pub fn refine_near_fire(&mut self, w: &mut World) {
        let near = self.near_fire(w);
        let n = self.box_bricks();
        if !(0..n).any(|b| near[b] && self.is_coarse[b]) { return }
        let want: Vec<bool> = (0..n).map(|b| self.is_coarse[b] && !near[b]).collect();
        let cap = self.limit_cap;
        // (A command's bricks since the last regrid stay at 10 cm: a torch
        // lighting a new fire keeps the brick it lights.)
        let must = self.touched.clone();
        self.set_coarse_within(w, &want, cap, &must);
    }

    /// (`b`: a brick of the box.)
    pub fn may_coarsen(&self, w: &World, b: usize) -> bool {
        let Some(s) = w.index.slot(self.gkey(b)) else { return true }; // already coarse, without cells
        let cells = &w.cells[s * BRICK_CELLS..(s + 1) * BRICK_CELLS];
        if self.p.sparse {
            // The sparse pool: bonded cells only as rigid ground; no decay
            // (a coarse brick's kept solids don't change).
            return cells.iter().all(|c| !c.lit && c.flame.0 == 0 && c.nuclear.0 == 0) && (self.rigid_ground(w, s) || self.stands_coarse_above(w, self.gkey(b)));
        }
        cells.iter().all(|c| c.bonds == 0 && !c.lit && c.flame.0 == 0)
    }

    /// Whether box brick `k` of a generated world stands as it was generated:
    /// it, and each resident brick under it to the bottom of the world, has
    /// every cell shaped as generated (the same matter, solids and bonds as
    /// the generator made it: heat and water may differ), or loose (without
    /// a bond of its own now, and as generated: a dug trunk's cell had one),
    /// or bonded ground on bonded ground to the floor (whatever is on it). A
    /// brick under it held coarse stands already. Such a brick stands as a
    /// brick never loaded does (`fallen_ground`): a tree that a dig loaded
    /// but didn't reach, once found standing, can go coarse again on ground
    /// that rotted (bug 69). A brick held up from the side only (a branch
    /// off a trunk) is judged by its own column, as `fallen_ground` judges
    /// one never loaded: a change to what holds it loads it first.
    pub fn stands_as_generated(&self, w: &World, k: [i32; 3]) -> bool {
        let Some(g) = w.gen.as_deref() else { return false };
        let fits = |kz: [i32; 3]| {
            let gb = g.gen.brick(g.gkey(kz));
            let same = |c: &Cell, e: &Cell| c.substance == e.substance && c.solid == e.solid && c.bonds == e.bonds;
            // Loose before and after (no bond of its own either time).
            let loose = |c: &Cell, e: &Cell| c.bonds == 0 && c.substance == e.substance && c.solid == e.solid;
            let Some(s) = w.index.slot(kz) else {
                // Held coarse: under `k`, it stands already; `k` itself by its
                // kept solids (its ground's support is the column's).
                if kz != k { return true }
                let kept = g.kept(kz);
                return (0..BRICK_CELLS).all(|l| { let (c, e) = (kept.cell(l), gb.cell(l)); same(c, e) || loose(c, e) || is_ground(c) });
            };
            let (ox, oy, oz) = w.brick_origin(s);
            (0..BRICK_CELLS).all(|l| {
                let (c, e) = (&w.cells[s * BRICK_CELLS + l], gb.cell(l));
                if same(c, e) || loose(c, e) { return true }
                let (lx, ly, lz) = World::local_xyz(l);
                let (x, y, z) = (ox + lx, oy + ly, oz + lz);
                is_ground(c) && has_bond(w, x, y, z) && if lz == 0 { self.floor_below(w, x, y, z, None) } else { bonded_ground_below(w, x, y, z) }
            })
        };
        (0..=k[2]).rev().all(|z| fits([k[0], k[1], z]))
    }

    /// `stands_as_generated`, for a brick with a coarse brick above it (or
    /// the top of the world): a column so shaped goes coarse from the top
    /// down. From the bottom up, the fine air over it was left floating
    /// between coarse bricks, and the flow there piled it up (in soak scene
    /// s72 fine open air reached twice its background in one tick).
    pub fn stands_coarse_above(&self, w: &World, k: [i32; 3]) -> bool {
        self.is_coarse_key([k[0], k[1], k[2] + 1]) && self.stands_as_generated(w, k)
    }

    /// Whether resident brick `s`'s bonded cells are all rigid ground,
    /// which may go coarse on the sparse pool: rock, soil or ore, each
    /// standing on ground (or the bottom of the world) and under nothing
    /// heavier than loose grass. Such ground carries only its own weight,
    /// which never changes while it is coarse (anything that would load it
    /// refines it first: a command, a fire within reach, a falling piece),
    /// so the structure check can hold it fixed (`structure::settle_with`).
    pub fn rigid_ground(&self, w: &World, s: usize) -> bool {
        let (ox, oy, oz) = w.brick_origin(s);
        for l in 0..BRICK_CELLS {
            let c = &w.cells[s * BRICK_CELLS + l];
            let (lx, ly, lz) = World::local_xyz(l);
            let (x, y, z) = (ox + lx, oy + ly, oz + lz);
            if !has_bond(w, x, y, z) { continue }
            if !is_ground(c) { return false }
            // Standing on bonded ground all the way down to the floor.
            if lz == 0 { if !self.floor_below(w, x, y, z, None) { return false } }
            else if !bonded_ground_below(w, x, y, z) { return false }
            if !loose_above(w, x, y, z) { return false }
        }
        true
    }

    /// Whether the ground cell at (x, y, z) stands on bonded ground down to
    /// the bottom of the world (a column of rock, soil or ore, each bonded to
    /// the one above). `valid` (by box brick) shortens the walk: a coarse
    /// brick already found standing is enough.
    pub fn floor_below(&self, w: &World, x: usize, y: usize, z: usize, valid: Option<&[u8]>) -> bool {
        let mut z = z;
        while z > 0 {
            if !bonded_ground_below(w, x, y, z) { return false }
            z -= 1;
            if z % B == B - 1 {
                let k = [(x / B) as i32, (y / B) as i32, (z / B) as i32];
                // A generated world's ground, as generated, stands to the
                // bottom of the world (the terrain is a height field).
                if w.gen.as_ref().is_some_and(|g| w.index.slot(k).is_none() && g.kept_shaped_as_generated(k)) { return true }
                if let (Some(v), Some(g)) = (valid, self.slot_of(k)) {
                    if self.is_coarse[g] && v[g] == 1 { return true }
                }
            }
        }
        true
    }

    /// At a regrid: coarse bricks of bonded ground whose ground no longer
    /// stands on ground to the floor, or has something heavier than grass
    /// on it (a refined brick below or above changed), bottom up.
    pub fn fallen_ground(&self, w: &World) -> Vec<usize> {
        let n = self.box_bricks();
        // 0: not checked (or nothing bonded), 1: standing, 2: not.
        let mut valid = vec![0u8; n];
        let mut out = Vec::new();
        let mut gs: Vec<usize> = (0..n).filter(|&g| self.is_coarse[g]).collect();
        // Generated world: bricks found fallen in this pass (bottom up).
        let mut fell: std::collections::HashSet<[i32; 3]> = Default::default();
        gs.sort_by_key(|&g| { let k = self.gkey(g); (k[2], k[1], k[0]) });
        for g in gs {
            let k = self.gkey(g);
            let (ox, oy, oz) = (k[0] as usize * B, k[1] as usize * B, k[2] as usize * B);
            let mut bonded = false;
            let mut ok = true;
            // A generated world's brick under a brick, both as generated:
            // whatever stands on its top is as generated (a tree on the ground).
            // (Shaped as generated: its heat and water may have changed.)
            let as_generated = |k: [i32; 3]| w.gen.as_ref().is_some_and(|g| w.index.slot(k).is_none() && g.kept_shaped_as_generated(k));
            let top_generated = as_generated(k) && as_generated([k[0], k[1], k[2] + 1]);
            // ...and one standing on a brick as generated stands as it was
            // generated (a tree's trunk on its trunk, its crown on the trunk).
            let below = [k[0], k[1], k[2] - 1];
            if as_generated(k) && (k[2] == 0 || (as_generated(below) && !fell.contains(&below))) && top_generated { continue }
            for j in 0..B * B {
                let (x, y) = (ox + j % B, oy + j / B);
                if has_bond(w, x, y, oz) {
                    bonded = true;
                    if !self.floor_below(w, x, y, oz, Some(&valid)) { ok = false; break }
                }
                let top = w.get(x, y, oz + B - 1);
                if is_ground(top) && !top_generated && !loose_above(w, x, y, oz + B - 1) { ok = false; break }
            }
            if !bonded && ok { continue }
            // One that stands as generated under a coarse brick
            // (`stands_coarse_above`: a tree whose heat or water changed, on
            // ground that stands) stands, unless the brick under it was just
            // found fallen: what lets it go coarse keeps it so.
            if !ok && !fell.contains(&below) && self.stands_coarse_above(w, k) { ok = true }
            valid[g] = if ok { 1 } else { 2 };
            if !ok { out.push(g); fell.insert(k); }
        }
        out
    }

    /// Sum of each child's gas and gas energy into every covered coarse cell
    /// (`all`: every coarse cell, from the world's cells).
    fn restrict_cells(&mut self, w: &World, all: bool) {
        for c in 0..self.coarse.len() {
            if !all && !self.covered(c) { continue }
            let mut s = [0i64; NF];
            for i in self.kids(w, c) {
                let cell = &w.cells[i];
                for k in 0..GASES { s[k] += cell.gas[k].0 }
                s[ENERGY] += cell.energy.0;
            }
            self.coarse[c] = s;
        }
    }
    fn restrict_all(&mut self, w: &World) { self.restrict_cells(w, true) }

    /// Every coarse cell's side (gas room, openness and drag from its children).
    pub fn sides(&self, w: &World) -> Vec<CSide> {
        let subs = &w.subs;
        per_index(self.coarse.len(), |c| {
            if self.p.sparse && !self.covered(c) {
                let g = &self.geo[c];
                return coarse_side(&self.coarse[c], g.room, g.permeable, g.drag, w.ambient);
            }
            let (mut room, mut perm, mut drag) = (0i64, true, 0i64);
            for i in self.kids(w, c) {
                let cell = &w.cells[i];
                room += cell.gas_volume_ml(subs);
                perm &= cell.permeable(subs);
                drag += crate::flow::bed_drag(cell, subs);
            }
            coarse_side(&self.coarse[c], room, perm, drag / KIDS as i64, w.ambient)
        })
    }

    /// Every coarse cell's leaves ([`leaf_layers`]), as [`Levels::sides`]
    /// reads its drag.
    fn leaves(&self, w: &World) -> Vec<u64> {
        per_index(self.coarse.len(), |c| if self.p.sparse && !self.covered(c) { self.geo[c].leaf } else { leaf_layers(w, self.cxyz(c)) })
    }

    /// The children of coarse cell `c3` air is carried through (whoever
    /// stands there: the coarse level sees no bodies), and those
    /// with any room for gas (bit `k` for child `k`), from the world's cells.
    fn kid_masks(w: &World, c3: [usize; 3]) -> (u64, u64) {
        (0..KIDS).fold((0u64, 0u64), |(m, p), k| {
            let g = kid_xyz(c3, k);
            let cell = w.get(g[0], g[1], g[2]);
            (m | (transport::airy(cell, &w.subs) as u64) << k, p | ((cell.gas_volume_ml(&w.subs) > 0) as u64) << k)
        })
    }

    /// Coarse cell `c`'s open children and those with room for gas: from
    /// its kept solids where the pool holds it coarse (or a generated
    /// world's), else its 10 cm cells. Both read the same 10 cm solids.
    fn kid_open(&self, w: &World, c: usize) -> (u64, u64) {
        if self.gen.is_some() || (self.p.sparse && !self.covered(c)) { let g = &self.geo[c]; return (g.open, g.pores) }
        Levels::kid_masks(w, self.cxyz(c))
    }

    /// Each coarse cell's open children (`kid_open`) and, for each of its
    /// faces (−x, +x, −y, +y, −z, +z), the 10 cm faces across it that air
    /// is carried through, of `FACE16`: both children open; at the box's
    /// sides and top, its own child open; none through the floor or to a
    /// brick the levels don't cover (still background air, closed).
    pub fn cell_faces(&self, w: &World) -> (Vec<u64>, Vec<[i64; 6]>) { let (m, f, _) = self.cell_faces_pores(w); (m, f) }

    /// [`Levels::cell_faces`], and each face's 10 cm faces through which the
    /// two cells' gas meets (`gas16`): both children hold their cell's gas,
    /// that is, are open where the cell has open air, or have pores where
    /// it has none (ground); at the box's sides and top, its own child.
    /// Gas mixes and pushes across a coarse face only through these. A
    /// solid child of a cell with open air (a wall at the cell's side) holds
    /// little gas behind solid at 10 cm, not the cell's open air: through a
    /// wall the fine level trades only a seep, a room's coarse cell none.
    fn cell_faces_pores(&self, w: &World) -> (Vec<u64>, Vec<[i64; 6]>, Vec<[i64; 6]>) {
        let (masks, body): (Vec<u64>, Vec<u64>) = per_index(self.coarse.len(), |c| { let (o, p) = self.kid_open(w, c); (o, if o != 0 { o } else { p }) }).into_iter().unzip();
        let faces = self.face_counts(&masks);
        let gas16 = self.face_counts(&body);
        (masks, faces, gas16)
    }

    /// For each coarse cell's faces, the 10 cm faces whose two children are
    /// both in `masks` (at the box's sides and top, its own child).
    fn face_counts(&self, masks: &[u64]) -> Vec<[i64; 6]> {
        let n = self.coarse.len();
        let nc = self.nc;
        let bit = |l: [usize; 3]| l[0] + l[1] * R + l[2] * R * R;
        per_index(n, |c| {
            let c3 = self.cxyz(c);
            let mut f = [0i64; 6];
            if masks[c] == 0 { return f }
            for axis in 0..3 { for dir in [-1i64, 1] {
                let mut q = [c3[0] as i64, c3[1] as i64, c3[2] as i64];
                q[axis] += dir;
                let inside = q.iter().zip(nc).all(|(&v, m)| v >= 0 && (v as usize) < m);
                let other = if inside {
                    match self.cidx_opt(q[0] as usize, q[1] as usize, q[2] as usize) { Some(o) => Some(o), None => continue }
                } else if axis == 2 && dir < 0 { continue } else { None };
                let (b1, b2) = ((axis + 1) % 3, (axis + 2) % 3);
                let mut cnt = 0;
                for u in 0..R { for v in 0..R {
                    let mut l = [0usize; 3];
                    l[b1] = u;
                    l[b2] = v;
                    l[axis] = if dir > 0 { R - 1 } else { 0 };
                    if masks[c] >> bit(l) & 1 == 0 { continue }
                    let ok = match other { Some(o) => { let mut m = l; m[axis] = if dir > 0 { 0 } else { R - 1 }; masks[o] >> bit(m) & 1 == 1 }, None => true };
                    if ok { cnt += 1 }
                }}
                f[axis * 2 + (dir > 0) as usize] = cnt;
            }}
            f
        })
    }

    /// The coarse flow's open area: per level brick (an 80 cm block), each
    /// face's count of 10 cm faces air is carried through, of `FLOW_FACES`
    /// (its coarse cells' there, `cell_faces`), and per coarse cell whether
    /// any child is open. One rule with `Flow`'s, from the 10 cm cells.
    pub fn flow_areas(&self, w: &World) -> (Vec<[i64; 6]>, Vec<bool>) { let (m, f) = self.cell_faces(w); self.flow_areas_from(&m, &f) }

    fn flow_areas_from(&self, masks: &[u64], faces: &[[i64; 6]]) -> (Vec<[i64; 6]>, Vec<bool>) {
        let cell_air: Vec<bool> = masks.iter().map(|&m| m != 0).collect();
        let area = (0..self.slots.len()).map(|s| {
            let mut a = [0i64; 6];
            for c in s * CC..(s + 1) * CC {
                let c3 = self.cxyz(c);
                for axis in 0..3 { for upper in [false, true] {
                    if (c3[axis] % CPB == CPB - 1) != upper { continue }
                    a[axis * 2 + upper as usize] += faces[c][axis * 2 + upper as usize];
                }}
            }
            a
        }).collect();
        (area, cell_air)
    }

    /// The flows (velocity × open 10 cm faces, mm/s · faces) across each
    /// uncovered 80 cm block's inner 40 cm faces, per coarse cell: its + face
    /// along each axis where that face is inside its block (else 0).
    ///
    /// The flow solve balances each block by its faces' open areas, but the
    /// 40 cm faces inside a block take velocities between the block's faces,
    /// and where those faces' open areas differ the 40 cm cells don't
    /// balance (as `flow::balance_block` at 10 cm). So the inner faces start
    /// from those velocities × their open faces and are then made to
    /// balance: each of the block's connected open cells takes its share of
    /// the block's net outflow (by open children, the remainder to the
    /// first), and what a cell is off is passed along a spanning tree of the
    /// inner open faces (breadth first from the lowest cell, leaves first),
    /// so every cell's net is exactly its share. Integers, the same for any
    /// order of blocks. A block whose cells and faces are all open is
    /// balanced already (its inner faces are left as they were).
    fn gas_flows(&self, masks: &[u64], kids: &[i64], faces16: &[[i64; 6]], face_u: &impl Fn(usize, usize, i64) -> i64) -> Vec<[i64; 3]> {
        let mut inner = vec![[0i64; 3]; self.coarse.len()];
        for s in 0..self.slots.len() {
            let cs: [usize; CC] = core::array::from_fn(|d| s * CC + d);
            if self.covered(cs[0]) { continue }
            // The block's cells by their place in it (bit x + 2y + 4z).
            let mut at = [0usize; CC];
            for &c in &cs { let c3 = self.cxyz(c); at[c3[0] % CPB + (c3[1] % CPB) * 2 + (c3[2] % CPB) * 4] = c }
            let mut out = [0i64; CC];
            let mut g = [[0i64; 3]; CC];
            let mut wgt = [[0i64; 3]; CC];
            let mut whole = true;
            for d in 0..CC {
                let c = at[d];
                whole &= masks[c] == u64::MAX;
                for axis in 0..3 {
                    let bit = 1 << axis;
                    // Its outer face along this axis.
                    let (dir, sign) = if d & bit == 0 { (-1, -1) } else { (1, 1) };
                    let a = faces16[c][axis * 2 + (dir > 0) as usize];
                    whole &= a == FACE16;
                    out[d] += sign * face_u(c, axis, dir) * a;
                    if d & bit != 0 { continue }
                    // Its inner + face, to cell d | bit.
                    let a = faces16[c][axis * 2 + 1];
                    wgt[d][axis] = a;
                    g[d][axis] = face_u(c, axis, 1) * a;
                    out[d] += g[d][axis];
                    out[d | bit] -= g[d][axis];
                }
            }
            if !whole {
                let edges = |d: usize| (0..3).filter_map(move |axis| { let bit = 1 << axis; let lo = d & !bit; (wgt[lo][axis] > 0).then_some((d ^ bit, lo, axis)) });
                let mut seen = [false; CC];
                for root in 0..CC {
                    if seen[root] || kids[at[root]] == 0 { continue }
                    let (mut order, mut len) = ([0usize; CC], 1);
                    order[0] = root;
                    let mut parent = [(usize::MAX, 0usize, 0usize); CC];
                    seen[root] = true;
                    let mut i = 0;
                    while i < len {
                        let d = order[i];
                        i += 1;
                        for (e, lo, axis) in edges(d) {
                            if seen[e] { continue }
                            seen[e] = true;
                            parent[e] = (d, lo, axis);
                            order[len] = e;
                            len += 1;
                        }
                    }
                    let order = &order[..len];
                    let net: i64 = order.iter().map(|&d| out[d]).sum();
                    let ck: i64 = order.iter().map(|&d| kids[at[d]]).sum();
                    let mut r = [0i64; CC];
                    let mut given = 0i64;
                    for &d in order { let want = net * kids[at[d]] / ck.max(1); given += want; r[d] = out[d] - want }
                    r[root] += given - net; // the remainder to the first
                    for &d in order.iter().skip(1).rev() {
                        let (p, lo, axis) = parent[d];
                        // Change d's outflow by −r[d] through its parent face.
                        if lo == d { g[lo][axis] -= r[d] } else { g[lo][axis] += r[d] }
                        r[p] += r[d];
                        r[d] = 0;
                    }
                    debug_assert_eq!(r[root], 0, "a block's cells balance");
                }
            }
            for d in 0..CC { for axis in 0..3 { if d & (1 << axis) == 0 { inner[at[d]][axis] = g[d][axis] } } }
        }
        inner
    }

    // ───────────────────────────────────────────── a coarse step's start

    /// Called before each fine tick's first phase.
    pub fn begin_tick(&mut self, w: &mut World, fine: &mut crate::flow::Flow) {
        if self.sub == 0 {
            self.start_step(w, fine);
            // The window's fine flow sees the coarse flow beyond its sides.
            if let Some(e) = fine.edge.as_mut() {
                e.coarse = self.flow.clone();
                for o in e.others.iter_mut() { if let Some(oe) = o.edge.as_mut() { oe.coarse = self.flow.clone() } }
            }
        }
        self.set_skip(w);
    }

    fn set_skip(&self, w: &mut World) {
        let any = self.any_coarse();
        w.any_skip = any;
        let coarse: Vec<bool> = (0..w.bricks()).map(|s| self.is_coarse[self.g_of(w, s)]).collect();
        w.skip.copy_from_slice(&coarse);
        if any {
            for b in 0..w.bricks() {
                w.skip_needed[b] = !coarse[b] || w.index.neighbours[b].iter().any(|&n| n != crate::world::NO_SLOT && !coarse[n as usize]);
            }
        } else { w.skip_needed.fill(true) }
        // Sparse pool: of a coarse brick beside the fine level, only the
        // cells within 2 of a refined brick are worked out (see `needed_cells`).
        if self.p.sparse && any {
            let mut m = vec![[0u64; 8]; w.bricks()];
            for b in 0..w.bricks() {
                if !coarse[b] || !w.skip_needed[b] { m[b] = [u64::MAX; 8]; continue }
                for (j, d) in crate::world::NEIGHBOUR_STEPS.iter().enumerate() {
                    let nb = w.index.neighbours[b][j];
                    if nb == crate::world::NO_SLOT || coarse[nb as usize] { continue }
                    let range = |a: usize| match d[a] { -1 => 0..2, 1 => B - 2..B, _ => 0..B };
                    for z in range(2) { for y in range(1) { for x in range(0) {
                        let l = (z * B + y) * B + x;
                        m[b][l / 64] |= 1 << (l % 64);
                    }}}
                }
            }
            w.needed_cells = m;
        } else { w.needed_cells.clear() }
    }

    fn start_step(&mut self, w: &mut World, fine: &crate::flow::Flow) {
        let n = self.coarse.len();
        self.register.iter_mut().for_each(|r| *r = [0; NF]);
        self.pulled.iter_mut().for_each(|r| *r = [0; GASES]);
        self.dc.iter_mut().for_each(|r| *r = [0; NF]);
        self.edge_tally = Tally::default();
        self.step_inputs = None;
        self.find_edges(w);
        if !self.any_coarse() { self.flow.zero(); if let Some(b) = self.bg_flow.as_mut() { b.zero() } self.saved.clear(); self.coarse_list.clear(); return }
        self.refresh_refined(w);
        let mut sides = self.sides(w);
        let mut bg_sides = self.bg_sides(w);
        // Overpressure is air beyond what the cell's background air would
        // hold at its temperature. In a box the background is fresh air at
        // the ambient (`coarse_side` already measures it so); in a generated
        // world it is the climate's air at the cell's height (the lapse rate
        // and the climate's humidity), and the background's own is none.
        // It is signed: air short of it (underpressure) draws air in as
        // overpressure pushes it out (one-way, thinned air came back only by
        // mixing, too slowly to come within the tolerance).
        let fresh: i64 = FRESH_AIR.iter().map(|m| m.0).sum();
        for c in 0..sides.len() {
            let mass: i64 = self.coarse[c][..GASES].iter().sum();
            let t = sides[c].t;
            // The background air for the cell's room, and its temperature.
            let (bg_mass, tb) = match self.gen.as_ref() {
                Some(g) => (g.bg[c][..GASES].iter().sum::<i64>(), bg_sides[c].t),
                None => (div_i128(fresh as i128 * sides[c].room as i128, CELL_VOLUME_ML as i128) as i64, w.ambient.0),
            };
            // One rule on every path: what the background air would hold at
            // the cell's temperature; a cell with no gas (no heat capacity,
            // so no temperature) or background air with none holds the
            // background's mass, so an emptied cell draws air in.
            let fits = if t > 0 && tb > 0 { div_i128(bg_mass as i128 * tb as i128, t as i128) as i64 } else { bg_mass };
            sides[c].excess = if sides[c].room > 0 { mass - fits } else { 0 };
            if let Some(b) = bg_sides.get_mut(c) { b.excess = 0 }
        }
        // Every coarse face pushes 1695/4096 of the excess it is shown (as
        // four fine ticks of an eighth), so a cell's excess is shared among
        // its open coarse faces: together they push under half of it. Shown
        // whole to each of up to 6 faces, it pushed up to 2.5× it and the air
        // rang (seed 11, ±40 % every coarse step). Faces to the fine level
        // aren't coarse faces: the fine phases pull through the ghosts within
        // the edge budget (`edge_share`, at most 7/16 kept back for them),
        // so a cell beside the fine level gives up to 1695/4096 + 7/16 ≈
        // 0.85 of its own excess in a coarse step. Neighbours short of air draw on it too, so a cell can
        // overshoot below zero excess: in a checkerboard of ±E each face moves
        // 1695/4096 × 2E/6, about 1.27E in all, leaving −0.27E, and the next
        // step −0.27 of that again: it decays (test
        // `a_checkerboard_of_pressure_decays`).
        let nc = self.nc;
        for c in 0..sides.len() {
            if sides[c].excess == 0 || self.covered(c) { continue }
            // (Signed: the face pushes from the higher to the lower.)
            let c3 = self.cxyz(c);
            let mut open = 0i64;
            for axis in 0..3 { for dir in [-1i64, 1] {
                let mut q = [c3[0] as i64, c3[1] as i64, c3[2] as i64];
                q[axis] += dir;
                if !q.iter().zip(nc).all(|(&v, m)| v >= 0 && (v as usize) < m) { open += 1; continue }
                if let Some(nn) = self.cidx_opt(q[0] as usize, q[1] as usize, q[2] as usize) { if !self.covered(nn) && sides[nn].room > 0 { open += 1 } }
            }}
            sides[c].excess /= open.max(1);
        }
        let bg = self.gen.as_ref().map(|g| (&bg_sides[..], &g.bg[..]));
        let (masks, faces16, gas16) = self.cell_faces_pores(w);
        let (area, cell_air) = self.flow_areas_from(&masks, &faces16);
        let leaf = self.leaves(w);
        self.flow.step(&sides, &self.coarse, bg, &leaf, &area, &cell_air, w.ambient, w.seed, w.tick, fine.wind_base());
        // The background air's own flow (see `bg_flow`), under the same wind.
        if let (Some(bf), Some(g)) = (self.bg_flow.as_mut(), self.gen.as_ref()) {
            bf.slots = self.flow.slots.clone();
            bf.step(&bg_sides, &g.bg, Some((&bg_sides[..], &g.bg[..])), &leaf, &area, &cell_air, w.ambient, w.seed, w.tick, fine.wind_base());
        }
        let win = self.window_faces(w, fine);
        let reserve = self.edge_reserve(w, fine, &sides);
        let counts = self.coarse_fluxes(w, &sides, &bg_sides, &masks, &faces16, &gas16, &win, &reserve);
        let _ = n;
        self.write_ghosts(w, &sides);
        self.step_inputs = Some(Box::new(StepInputs { sides, bg_sides, masks, faces16, gas16, counts }));
    }

    /// The coarse fluxes of this coarse step worked out again from its
    /// start, by the windows' flow as it now is: called once the windows'
    /// first flow of a step whose windows changed has been solved, before
    /// carrying. A new window's flow is the coarse flow's until it is
    /// solved, and the coarse step works its faces out before then: the
    /// coarse cells beside a new window carried by the coarse flow, ten
    /// times slower there, for the whole step while the window drew air at
    /// its own, and emptied to 55 % (WO31 bug 19, round a walker). The
    /// fluxes are worked out from the step's start alone (its old state),
    /// so this changes nothing else; the coarse flow isn't stepped again.
    pub fn window_fluxes_again(&mut self, w: &World, fine: &crate::flow::Flow) {
        if self.sub != 0 { return }
        let Some(si) = self.step_inputs.take() else { return };
        // (A command this tick may have added coarse cells: the step's
        // inputs no longer cover them, and its fluxes stand.)
        if si.sides.len() != self.coarse.len() { return }
        for i in 0..2 { self.limiter_counts[i] -= si.counts[i] }
        self.dc.iter_mut().for_each(|r| *r = [0; NF]);
        self.edge_tally = Tally::default();
        let win = self.window_faces(w, fine);
        let mut reserve = self.edge_reserve(w, fine, &si.sides);
        // This tick's diffusion has already pulled through the ghosts (by
        // the first fluxes' budget): the coarse faces leave the fine level
        // at least that, so it still keeps an eighth.
        for (c, r) in reserve.iter_mut().enumerate() {
            if !self.beside[c] { continue }
            for k in 0..GASES {
                let (held, got) = (self.coarse[c][k].max(0), self.pulled[c][k].max(0));
                if got > 0 { *r = (*r).max(if held > 0 { ((got as i128 * FULL as i128 + held as i128 - 1) / held as i128).min((FULL * 7 / 8) as i128) as i64 } else { FULL * 7 / 8 }) }
            }
        }
        self.coarse_fluxes(w, &si.sides, &si.bg_sides, &si.masks, &si.faces16, &si.gas16, &win, &reserve);
    }


    /// The coarse faces a window's flow covers, each with the mean of the
    /// window's 16 10 cm faces on it: the faces of the uncovered coarse
    /// cells inside a window carry by the window's flow, not the coarse
    /// flow's. A fine cell on the fine level's edge inside a window
    /// trades air with the coarse cell beside it at the window's speed,
    /// so that coarse cell must pass it on at the window's speed too: by
    /// the coarse flow, up to 9 times slower or 3 times faster there, the
    /// coarse cells beside the fine level piled to 187 % or emptied, and
    /// the fine cells beside them with them (WO31 bug 19, round a walker).
    /// The window's flow balances every 10 cm cell, so it balances every
    /// 40 cm one in it too.
    /// The coarse face takes the window's flow through the 10 cm faces air
    /// is carried through where it can tell them (both sides' cells in the
    /// world: the fine level's edge): an edge fine cell carries through
    /// grass the coarse level counts as closed, so by the coarse faces'
    /// open count the coarse cell beside it passed on 12 of the 16 faces'
    /// air the fine cells gave it.
    fn window_faces(&self, w: &World, fine: &crate::flow::Flow) -> WindowFaces {
        let mut m = WindowFaces::new();
        // (Nothing held finely: no edge for the coarse level to meet, and its
        // own flow is the one it carries by.)
        if self.edges.is_empty() { return m }
        let r = R as i64;
        for c in 0..self.coarse.len() {
            if self.covered(c) { continue }
            let c3 = self.cxyz(c).map(|v| v as i64);
            for side in 0..6 {
                let (axis, up) = (side / 2, side % 2 == 1);
                let mut p = c3;
                if !up { p[axis] -= 1 }
                if m.contains_key(&(p, axis as u8)) { continue }
                let (a1, a2) = ((axis + 1) % 3, (axis + 2) % 3);
                let (mut sum, mut carried, mut open, mut known) = (0i64, 0i64, 0i64, true);
                let dims = [w.nx as i64, w.ny as i64, w.nz as i64];
                // Each side's cell as the window's flow sees it (a coarse
                // brick's without 10 cm cells: its ghost, `window_cell`).
                let cell = |q: [i64; 3]| -> Option<Cell> {
                    if (0..3).any(|a| q[a] < 0 || q[a] >= dims[a]) { return None }
                    Some(self.window_cell(w, q[0] as usize, q[1] as usize, q[2] as usize))
                };
                let mut all = true;
                'f: for i in 0..r { for j in 0..r {
                    let mut q = [0i64; 3];
                    q[axis] = p[axis] * r + r - 1;
                    q[a1] = p[a1] * r + i;
                    q[a2] = p[a2] * r + j;
                    let Some(v) = fine.any_window_face(q[0], q[1], q[2], axis) else { all = false; break 'f };
                    sum += v;
                    let mut hi = q;
                    hi[axis] += 1;
                    match (cell(q), cell(hi)) {
                        (Some(a), Some(b)) => if transport::carries(&a, &w.subs) && transport::carries(&b, &w.subs) { carried += v; open += 1 },
                        _ => known = false,
                    }
                }}
                if all { m.insert((p, axis as u8), (sum.div_euclid(r * r), known.then_some((carried, open)))); }
            }
        }
        m
    }

    /// The faces between refined cells and ghosts, in brick order.
    fn find_edges(&mut self, w: &World) {
        let n = self.coarse.len();
        self.edges.clear();
        self.ghosts_of = vec![0; n];
        self.beside = vec![false; n];
        if !self.any_coarse() { return }
        let mut seen = std::collections::BTreeSet::new();
        for b in 0..w.bricks() {
            if self.is_coarse[self.g_of(w, b)] { continue }
            let (ox, oy, oz) = w.brick_origin(b);
            for (k, &f) in crate::world::FACE_STEPS.iter().enumerate() {
                let nbr = w.index.neighbours[b][f];
                if nbr == crate::world::NO_SLOT || !self.is_coarse[self.g_of(w, nbr as usize)] { continue }
                let (axis, dir) = (k / 2, if k % 2 == 1 { 1i64 } else { -1 });
                let layer = if dir > 0 { B - 1 } else { 0 };
                for j in 0..B * B {
                    let (u, v) = (j % B, j / B);
                    let l = match axis { 0 => [layer, u, v], 1 => [u, layer, v], _ => [u, v, layer] };
                    let (x, y, z) = (ox + l[0], oy + l[1], oz + l[2]);
                    let mut g = [x as i64, y as i64, z as i64];
                    g[axis] += dir;
                    let (gx, gy, gz) = (g[0] as usize, g[1] as usize, g[2] as usize);
                    let ghost = w.idx(gx, gy, gz);
                    let c = self.coarse_of(gx, gy, gz);
                    self.edges.push(Edge { fine: w.idx(x, y, z) as u32, ghost: ghost as u32, c: c as u32, x: x as u16, y: y as u16, z: z as u16, axis: axis as u8, dir: dir as i8 });
                    if seen.insert(ghost) { self.ghosts_of[c] += 1 }
                    self.beside[c] = true;
                }
            }
        }
    }

    /// The coarse fluxes of this step, from the old state, on faces between
    /// two uncovered coarse cells and between an uncovered cell and the
    /// outside; limited so each cell keeps ≥ 1/8 of each gas (beside the
    /// fine level, with the fine faces' pulls: `edge_reserve`). Returns the
    /// limiter's counts (faces, faces scaled).
    #[allow(clippy::too_many_arguments)]
    fn coarse_fluxes(&mut self, w: &World, sides: &[CSide], bg_sides: &[CSide], masks: &[u64], faces16: &[[i64; 6]], gas16: &[[i64; 6]], win: &WindowFaces, reserve: &[i64]) -> [u64; 2] {
        let mut dc = core::mem::take(&mut self.dc);
        let mut edge_tally = core::mem::take(&mut self.edge_tally);
        let counts = self.coarse_fluxes_into(w, sides, bg_sides, masks, faces16, gas16, win, reserve, &mut dc, &mut edge_tally);
        for i in 0..2 { self.limiter_counts[i] += counts[i] }
        self.dc = dc;
        self.edge_tally = edge_tally;
        counts
    }

    #[allow(clippy::too_many_arguments)]
    fn coarse_fluxes_into(&self, w: &World, sides: &[CSide], bg_sides: &[CSide], masks: &[u64], faces16: &[[i64; 6]], gas16: &[[i64; 6]], win: &WindowFaces, reserve: &[i64], dc: &mut [Fields], edge_tally: &mut Tally) -> [u64; 2] {
        let n = self.coarse.len();
        let nc = self.nc;
        let amb = w.ambient;
        let gen = self.gen.is_some();
        let out_cell = w.outside_air;
        let mut outside: Fields = [0; NF];
        for k in 0..GASES { outside[k] = out_cell.gas[k].0 * KIDS as i64 }
        outside[ENERGY] = out_cell.energy.0 * KIDS as i64;
        let out_side = coarse_side(&outside, CELL_VOLUME_ML * KIDS as i64, true, 0, amb);
        // Each uncovered cell's faces' velocities (−x, +x, −y, +y, −z, +z), looked up once.
        let fu: Vec<[i64; 6]> = per_index(n, |c| {
            if self.covered(c) { return [0; 6] }
            let c3 = self.cxyz(c).map(|v| v as i64);
            core::array::from_fn(|side| { let (axis, up) = (side / 2, side % 2 == 1); let mut p = c3; if !up { p[axis] -= 1 } self.flow.cell_face(p[0], p[1], p[2], axis) })
        });
        // The coarse flow's own faces (`fu_c`) feed the 80 cm blocks'
        // balancing (`gas_flows`) and the background's netting; a face a
        // window gives carries by the window's (`window_faces`), balanced
        // already. (Fed the window's faces, a block across the window's
        // side balanced its inner faces against both flows at once, and
        // moved a sixth of a coarse cell's air in a step: WO31 bug 19.)
        let fu_c = fu;
        let fu: Vec<[i64; 6]> = per_index(n, |c| {
            if self.covered(c) { return [0; 6] }
            let c3 = self.cxyz(c).map(|v| v as i64);
            core::array::from_fn(|side| { let (axis, up) = (side / 2, side % 2 == 1); let mut p = c3; if !up { p[axis] -= 1 } win.get(&(p, axis as u8)).map_or(fu_c[c][side], |v| v.0) })
        });
        let face_u = |c: usize, axis: usize, dir: i64| -> i64 { fu[c][axis * 2 + (dir > 0) as usize] };
        let face_uc = |c: usize, axis: usize, dir: i64| -> i64 { fu_c[c][axis * 2 + (dir > 0) as usize] };
        // The same of the background's own flow (`bg_flow`), for the netting.
        let bgf = self.bg_flow.as_ref().filter(|_| gen);
        let fu_bg: Vec<[i64; 6]> = match bgf { None => Vec::new(), Some(bf) => per_index(n, |c| {
            if self.covered(c) { return [0; 6] }
            let c3 = self.cxyz(c).map(|v| v as i64);
            core::array::from_fn(|side| { let (axis, up) = (side / 2, side % 2 == 1); let mut p = c3; if !up { p[axis] -= 1 } bf.cell_face(p[0], p[1], p[2], axis) })
        }) };
        let use_bg = !fu_bg.is_empty();
        // (Where the two flows differ by at most the velocity's last unit,
        // the face nets under the cell's own flow: a unit's difference is
        // the two solves' rounding, not the fire, and under it a face moved
        // a twentieth of a percent of its background air a coarse step,
        // which grew a decaying ripple again. Each face still moves one
        // flux, so nothing is made or lost.)
        let face_ub = |c: usize, axis: usize, dir: i64| -> i64 { let k = axis * 2 + (dir > 0) as usize; if (fu_bg[c][k] - fu_c[c][k]).abs() <= 1 { fu_c[c][k] } else { fu_bg[c][k] } };
        // A face a window gives through the 10 cm faces it can tell carry air: those.
        let win_of = |c: usize, axis: usize, dir: i64| -> Option<(i64, i64)> {
            let mut p = self.cxyz(c).map(|v| v as i64);
            if dir < 0 { p[axis] -= 1 }
            win.get(&(p, axis as u8)).and_then(|v| v.1)
        };
        let open16 = |c: usize, axis: usize, dir: i64| -> i64 { win_of(c, axis, dir).map_or(faces16[c][axis * 2 + (dir > 0) as usize], |v| v.1) };
        let kids: Vec<i64> = masks.iter().map(|m| m.count_ones() as i64).collect();
        // The faces' flows: each 80 cm block's inner 40 cm faces balanced
        // against its outer ones (`gas_flows`); outer faces, velocity × open faces.
        let inner = self.gas_flows(masks, &kids, faces16, &face_uc);
        let inner_bg = if use_bg { self.gas_flows(masks, &kids, faces16, &face_ub) } else { Vec::new() };
        let flow_of_bg = |c: usize, c3: [usize; 3], axis: usize, dir: i64| -> i64 {
            let mut lo = c;
            if dir < 0 {
                if c3[axis] % CPB == 1 { let mut q = c3; q[axis] -= 1; lo = self.cidx(q[0], q[1], q[2]) } else { return face_ub(c, axis, -1) * open16(c, axis, -1) }
            } else if c3[axis] % CPB != 0 { return face_ub(c, axis, 1) * open16(c, axis, 1) }
            inner_bg[lo][axis]
        };
        let flow_of = |c: usize, c3: [usize; 3], axis: usize, dir: i64| -> i64 {
            // A face a window gives: balanced already, at 10 cm (`window_faces`).
            let mut p = c3.map(|v| v as i64);
            if dir < 0 { p[axis] -= 1 }
            if let Some(v) = win.get(&(p, axis as u8)) { return v.1.map_or(face_u(c, axis, dir) * open16(c, axis, dir), |k| k.0) }
            let mut lo = c;
            if dir < 0 {
                // The lower face: the + face of the cell below, if in the same block.
                if c3[axis] % CPB == 1 { let mut q = c3; q[axis] -= 1; lo = self.cidx(q[0], q[1], q[2]) } else { return face_u(c, axis, -1) * open16(c, axis, -1) }
            } else if c3[axis] % CPB != 0 { return face_u(c, axis, 1) * open16(c, axis, 1) }
            inner[lo][axis]
        };
        // Each uncovered cell's whole outflow share over one of `steps`
        // sub-steps (as `outflow_share`).
        let total_for = |steps: i64| -> Vec<u64> { per_index(n, |c| {
            if self.covered(c) { return 0 }
            let c3 = self.cxyz(c);
            let mut t = 0u64;
            for axis in 0..3 {
                let (plus, minus) = (face_u(c, axis, 1), face_u(c, axis, -1));
                let (fp, fm) = (flow_of(c, c3, axis, 1), flow_of(c, c3, axis, -1));
                if fp > 0 { t += share_open(plus, fp, open16(c, axis, 1), kids[c], steps) }
                if fm < 0 { t += share_open(minus, fm, open16(c, axis, -1), kids[c], steps) }
            }
            t
        }) };
        // Carrying in as few sub-steps as keep every cell's outflow share
        // at or under all it holds (CFL, as the 10 cm level's): one in air
        // under ~2 m/s. (In one, a 5 m/s wind's share was scaled down to it:
        // air left a cell slower than it came in, and the coarse level piled
        // up air at the wind's speed; #36b.) The later sub-steps carry from
        // the state the earlier left, and nothing else crosses the faces.
        // The background flow's outflow shares (its netted term carries by
        // them), the same way.
        let total_bg_for = |steps: i64| -> Vec<u64> { if !use_bg { Vec::new() } else { per_index(n, |c| {
            if self.covered(c) { return 0 }
            let c3 = self.cxyz(c);
            let mut t = 0u64;
            for axis in 0..3 {
                let (plus, minus) = (face_ub(c, axis, 1), face_ub(c, axis, -1));
                let (fp, fm) = (flow_of_bg(c, c3, axis, 1), flow_of_bg(c, c3, axis, -1));
                if fp > 0 { t += share_open(plus, fp, open16(c, axis, 1), kids[c], steps) }
                if fm < 0 { t += share_open(minus, fm, open16(c, axis, -1), kids[c], steps) }
            }
            t
        }) } };
        // (The sub-steps keep both flows' shares in hand: the background's
        // can be the faster where the fire slows the air.)
        let total1 = total_for(1);
        let total_bg1 = total_bg_for(1);
        let worst = (0..n).filter(|&c| !self.covered(c)).map(|c| total1[c].max(total_bg1.get(c).copied().unwrap_or(0))).max().unwrap_or(0);
        let most = COARSE_MAX_STEPS;
        #[cfg(test)]
        let most = tests::MOST_STEPS.with(|m| m.get()).unwrap_or(most);
        let steps = (worst.div_ceil(Fraction::ONE.0) as i64).clamp(1, most);
        let total = if steps == 1 { total1 } else { total_for(steps) };
        let total_bg = if steps == 1 { total_bg1 } else { total_bg_for(steps) };
        let sides: Vec<CSide> = sides.iter().zip(&kids).map(|(s, &k)| CSide { kids: k, ..*s }).collect();
        let bg_sides: Vec<CSide> = bg_sides.iter().zip(&kids).map(|(s, &k)| CSide { kids: k, ..*s }).collect();
        let (sides, bg_sides) = (&sides[..], &bg_sides[..]);
        // Raw face fluxes: (lower cell or usize::MAX for outside, upper cell or MAX, flux).
        // The first sub-step's face fluxes, worked out cell by cell (on
        // worker threads in chunks, flattened back in cell order, so the
        // list and its bits match the one-thread walk); each face that any
        // flow crosses also leaves a `CarryFace` for the later sub-steps.
        // (`carry_only`: a later sub-step's walk, that the faces kept are
        // checked against in tests and debug builds.)
        let fluxes = |fields: &[Fields], sides: &[CSide], carry_only: bool| -> (Vec<(usize, usize, Flux)>, Vec<CarryFace>) {
            let cell_faces = |c: usize, faces: &mut Vec<(usize, usize, Flux)>, carry: &mut Vec<CarryFace>| {
                if self.covered(c) { return }
                let c3 = self.cxyz(c);
                for axis in 0..3 {
                    for dir in [-1i64, 1] {
                        let mut q = [c3[0] as i64, c3[1] as i64, c3[2] as i64];
                        q[axis] += dir;
                        let inside = q.iter().zip(nc).all(|(&v, m)| v >= 0 && (v as usize) < m);
                        let u = face_u(c, axis, dir);
                        let a16 = open16(c, axis, dir);
                        let g16 = gas16[c][axis * 2 + (dir > 0) as usize];
                        let fl = flow_of(c, c3, axis, dir);
                        // A face a window gives nets its background air's
                        // exchange under the same flow (see `window_faces`):
                        // what it moves beyond the background is what the
                        // window's wind carries beyond it, as the fine
                        // level's faces net it (`background_face_at`).
                        let wf = { let mut p = c3.map(|v| v as i64); if dir < 0 { p[axis] -= 1 } win.contains_key(&(p, axis as u8)) };
                        let (ub, flb) = if use_bg && !wf { (face_ub(c, axis, dir), flow_of_bg(c, c3, axis, dir)) } else { (u, fl) };
                        if carry_only && ((fl == 0 && flb == 0) || a16 <= 0) { continue }
                        if inside {
                            if dir < 0 { continue } // each inside face once, from its lower cell
                            // A brick the levels don't cover: still background air, closed.
                            let Some(nn) = self.cidx_opt(q[0] as usize, q[1] as usize, q[2] as usize) else { continue };
                            if self.covered(nn) { continue } // the fine level's
                            let mut f = coarse_face(&fields[c], &sides[c], &fields[nn], &sides[nn], u, axis, a16, g16, fl, total[c], total[nn], 0, amb, gen, steps, carry_only);
                            // A generated world: what the face would move between
                            // the two cells' background air is the climate's own
                            // steady exchange (moist ground's vapour, the lapse
                            // rate), not counted: background air stays background.
                            if let Some(g) = self.gen.as_ref() {
                                // (Under the background's own flow: see `bg_flow`.)
                                let (tc, tn) = if use_bg && !wf { (total_bg[c], total_bg[nn]) } else { (total[c], total[nn]) };
                                let b = coarse_face(&g.bg[c], &bg_sides[c], &g.bg[nn], &bg_sides[nn], ub, axis, a16, g16, flb, tc, tn, 0, amb, gen, steps, carry_only);
                                for k in 0..GASES { f.gas[k] -= b.gas[k] }
                                f.energy -= b.energy;
                                f.carried -= b.carried;
                            }
                            faces.push((c, nn, f));
                            if (fl != 0 || flb != 0) && a16 > 0 {
                                let (sign, share) = carry_src(&sides[c], &sides[nn], u, a16, fl, total[c], total[nn], 0, gen, steps);
                                let donor = if sign > 0 { c as u32 } else if sign < 0 { nn as u32 } else { NO_CELL };
                                let mut fixed = Flux::default();
                                if let Some(g) = self.gen.as_ref() {
                                    let (tc, tn) = if use_bg && !wf { (total_bg[c], total_bg[nn]) } else { (total[c], total[nn]) };
                                    let (sb, shb) = carry_src(&bg_sides[c], &bg_sides[nn], ub, a16, flb, tc, tn, 0, gen, steps);
                                    let b = if sb > 0 { carry_c(&g.bg[c], bg_sides[c].t, shb, 1) } else if sb < 0 { carry_c(&g.bg[nn], bg_sides[nn].t, shb, -1) } else { Flux::default() };
                                    for k in 0..GASES { fixed.gas[k] -= b.gas[k] }
                                    fixed.energy -= b.energy;
                                    fixed.carried -= b.carried;
                                }
                                carry.push(CarryFace { lo: c as u32, hi: nn as u32, donor, sign: sign as i8, share, fixed });
                            }
                        } else {
                            // The box's edge: outside the top, or a side next to open air; the floor is closed.
                            let floor = axis == 2 && dir < 0;
                            let top = axis == 2 && dir > 0;
                            if floor || (!top && a16 == 0) { continue }
                            let mut f = if dir > 0 { coarse_face(&fields[c], &sides[c], &outside, &out_side, u, axis, a16, g16, fl, total[c], 0, 1, amb, gen, steps, carry_only) } else { coarse_face(&outside, &out_side, &fields[c], &sides[c], u, axis, a16, g16, fl, 0, total[c], -1, amb, gen, steps, carry_only) };
                            // A generated world: beyond the box is more of the
                            // world, at the background; its steady exchange with
                            // the cell's background air isn't counted either.
                            if let Some(g) = self.gen.as_ref() {
                                let tc = if use_bg && !wf { total_bg[c] } else { total[c] };
                                let b = if dir > 0 { coarse_face(&g.bg[c], &bg_sides[c], &outside, &out_side, ub, axis, a16, g16, flb, tc, 0, 1, amb, gen, steps, carry_only) } else { coarse_face(&outside, &out_side, &g.bg[c], &bg_sides[c], ub, axis, a16, g16, flb, 0, tc, -1, amb, gen, steps, carry_only) };
                                for k in 0..GASES { f.gas[k] -= b.gas[k] }
                                f.energy -= b.energy;
                                f.carried -= b.carried;
                            }
                            if dir > 0 { faces.push((c, usize::MAX, f)) } else { faces.push((usize::MAX, c, f)) }
                            if (fl != 0 || flb != 0) && a16 > 0 {
                                let (sign, share) = if dir > 0 { carry_src(&sides[c], &out_side, u, a16, fl, total[c], 0, 1, gen, steps) } else { carry_src(&out_side, &sides[c], u, a16, fl, 0, total[c], -1, gen, steps) };
                                // The box's outside as the donor: its carrying is fixed.
                                let (donor, mut fixed) = match (sign, dir > 0) {
                                    (1, true) => (c as u32, Flux::default()),
                                    (-1, true) => (NO_CELL, carry_c(&outside, out_side.t, share, -1)),
                                    (1, false) => (NO_CELL, carry_c(&outside, out_side.t, share, 1)),
                                    (-1, false) => (c as u32, Flux::default()),
                                    _ => (NO_CELL, Flux::default()),
                                };
                                if let Some(g) = self.gen.as_ref() {
                                    let tc = if use_bg && !wf { total_bg[c] } else { total[c] };
                                    let (sb, shb) = if dir > 0 { carry_src(&bg_sides[c], &out_side, ub, a16, flb, tc, 0, 1, gen, steps) } else { carry_src(&out_side, &bg_sides[c], ub, a16, flb, 0, tc, -1, gen, steps) };
                                    let b = match (sb, dir > 0) {
                                        (1, true) => carry_c(&g.bg[c], bg_sides[c].t, shb, 1),
                                        (-1, true) => carry_c(&outside, out_side.t, shb, -1),
                                        (1, false) => carry_c(&outside, out_side.t, shb, 1),
                                        (-1, false) => carry_c(&g.bg[c], bg_sides[c].t, shb, -1),
                                        _ => Flux::default(),
                                    };
                                    for k in 0..GASES { fixed.gas[k] -= b.gas[k] }
                                    fixed.energy -= b.energy;
                                    fixed.carried -= b.carried;
                                }
                                let (lo, hi) = if dir > 0 { (c as u32, NO_CELL) } else { (NO_CELL, c as u32) };
                                carry.push(CarryFace { lo, hi, donor, sign: sign as i8, share, fixed });
                            }
                        }
                    }
                }
            };
            #[cfg(feature = "parallel")]
            {
                use rayon::prelude::*;
                if crate::world::parallel() && n >= PAR_MIN {
                    const CHUNK: usize = 1024;
                    let chunks: Vec<(Vec<(usize, usize, Flux)>, Vec<CarryFace>)> = (0..n.div_ceil(CHUNK)).into_par_iter().map(|j| {
                        let (mut v, mut cr) = (Vec::new(), Vec::new());
                        for c in j * CHUNK..((j + 1) * CHUNK).min(n) { cell_faces(c, &mut v, &mut cr) }
                        (v, cr)
                    }).collect();
                    let mut faces = Vec::with_capacity(chunks.iter().map(|(v, _)| v.len()).sum());
                    let mut carry = Vec::with_capacity(chunks.iter().map(|(_, c)| c.len()).sum());
                    for (v, cr) in chunks { faces.extend(v); carry.extend(cr) }
                    return (faces, carry);
                }
            }
            let mut faces: Vec<(usize, usize, Flux)> = Vec::new();
            let mut carry: Vec<CarryFace> = Vec::new();
            for c in 0..n { cell_faces(c, &mut faces, &mut carry) }
            (faces, carry)
        };
        // The limiter: gross outflow of each gas against what each cell may
        // give (`can`); the scaled faces go into `dc` (and `state`, the
        // fields as the sub-steps leave them). Returns each cell's gross
        // outflow as scaled.
        let covered: Vec<bool> = (0..n).map(|c| self.covered(c)).collect();
        // Slot `SENSIBLE` of `can`, `leaving` and `gone`: a cell's sensible
        // heat (its gas's energy less its vapour's latent heat), budgeted as
        // each gas is, so no cell gives more than it holds. A face's sensible
        // heat out of a cell is what it carries (less the latent heat of the
        // vapour it carries) and what it conducts, each counted when it
        // leaves: net of the background's own exchange (a generated world),
        // a face's energy need not go with its gas.
        // (A face is scaled latent heat first, `scale_face`: its sensible
        // heat never grows or changes sign.)
        let sensible_out = |f: &Flux, side: i64| -> i64 {
            let carry = side * (f.carried.0 - (f.gas[Gas::Vapour as usize] * LATENT_HEAT_VAPOUR).0);
            carry.max(0) + (side * f.energy.0).max(0)
        };
        let mut counts = [0u64; 2];
        // A generated world: each cell holding less gas than its background
        // air at the coarse step's start (drained, as beside a fire's
        // plume): its inflow isn't scaled by its own budget (below).
        let drained: Vec<bool> = match self.gen.as_ref() { None => Vec::new(), Some(g) => per_index(n, |c| {
            !self.covered(c) && self.coarse[c][..GASES].iter().sum::<i64>() < g.bg[c][..GASES].iter().sum::<i64>()
        }) };
        let mut limit = |mut faces: Vec<(usize, usize, Flux)>, can: &(dyn Fn(usize, usize) -> i64 + Sync), state: Option<&mut Vec<Fields>>| -> (Vec<[i64; SENSIBLE + 1]>, Vec<[i64; SENSIBLE + 1]>) {
            let mut leaving = vec![[0i64; SENSIBLE + 1]; n];
            for (lo, hi, f) in &faces {
                for k in 0..GASES {
                    let g = f.gas[k].0;
                    if g > 0 && *lo != usize::MAX { leaving[*lo][k] += g }
                    if g < 0 && *hi != usize::MAX { leaving[*hi][k] -= g }
                }
                if *lo != usize::MAX { leaving[*lo][SENSIBLE] += sensible_out(f, 1) }
                if *hi != usize::MAX { leaving[*hi][SENSIBLE] += sensible_out(f, -1) }
            }
            let share = |c: usize, k: usize| { let can = can(c, k); if leaving[c][k] > can { mul_div(can, FULL, leaving[c][k]) as i64 } else { FULL } };
            // Each cell's scale for its gases, and for its sensible heat.
            let ppm: Vec<(i64, i64)> = per_index(n, |c| {
                if covered[c] { return (FULL, FULL) }
                ((0..GASES).map(|k| share(c, k)).min().unwrap_or(FULL), share(c, SENSIBLE))
            });
            // Each face's scale reads only its own flux and the two cells'
            // scales, so the faces are scaled in place on worker threads
            // (the same bits in the same slots as one thread writes).
            let scale = |lo: usize, hi: usize, f: &mut Flux| -> bool {
                // A face's gas by both cells' gas scales (but see below); its heat by the scale
                // of each cell it takes sensible heat from (not of one it
                // gives to, so a drained cell still fills), and its gas and
                // carried heat by that too (energy goes with its gas).
                let heat = |c: usize, side: i64| if c != usize::MAX && sensible_out(f, side) > 0 { ppm[c].1 } else { FULL };
                let ph = heat(lo, 1).min(heat(hi, -1));
                // Gas by the scale of each cell it flows out of (its donor:
                // `lo` for a gas going up, `hi` for one coming down) and of
                // one it flows into, unless that one is drained: a drained
                // cell still fills. (Scaling only by donors everywhere piled
                // air up where a 5 m/s wind's outflow was scaled and its
                // inflow not, as #36b: 6.8 % off the background against 2.7.)
                let gas = |c: usize, side: i64| {
                    if c == usize::MAX { return FULL }
                    let gives = (0..GASES).any(|k| side * f.gas[k].0 > 0);
                    if gives || !drained.get(c).copied().unwrap_or(false) { ppm[c].0 } else { FULL }
                };
                let p = gas(lo, 1).min(gas(hi, -1)).min(ph);
                // One scale for the whole face, its conduction too.
                scale_face(f, p, p);
                p < FULL
            };
            counts[0] += faces.len() as u64;
            #[allow(unused_labels)]
            'scaled: {
                #[cfg(feature = "parallel")]
                {
                    use rayon::prelude::*;
                    if crate::world::parallel() && faces.len() >= PAR_MIN {
                        counts[1] += faces.par_iter_mut().with_min_len(64).map(|(lo, hi, f)| scale(*lo, *hi, f) as u64).sum::<u64>();
                        break 'scaled;
                    }
                }
                for (lo, hi, f) in faces.iter_mut() { counts[1] += scale(*lo, *hi, f) as u64 }
            }
            let mut gone = vec![[0i64; SENSIBLE + 1]; n];
            let mut got = vec![[0i64; SENSIBLE + 1]; n];
            let mut state = state;
            for (lo, hi, f) in faces {
                if lo != usize::MAX { gone[lo][SENSIBLE] += sensible_out(&f, 1); got[lo][SENSIBLE] += sensible_out(&f, -1) }
                if hi != usize::MAX { gone[hi][SENSIBLE] += sensible_out(&f, -1); got[hi][SENSIBLE] += sensible_out(&f, 1) }
                let e = f.energy.0 + f.carried.0;
                for k in 0..GASES {
                    let g = f.gas[k].0;
                    if g > 0 && lo != usize::MAX { gone[lo][k] += g }
                    if g < 0 && hi != usize::MAX { gone[hi][k] -= g }
                    if g > 0 && hi != usize::MAX { got[hi][k] += g }
                    if g < 0 && lo != usize::MAX { got[lo][k] -= g }
                }
                if lo != usize::MAX {
                    for k in 0..GASES { dc[lo][k] -= f.gas[k].0 }
                    dc[lo][ENERGY] -= e;
                    if let Some(st) = state.as_deref_mut() { for k in 0..GASES { st[lo][k] -= f.gas[k].0 } st[lo][ENERGY] -= e }
                } else { transport::tally_edge(edge_tally, &f, 1) }
                if hi != usize::MAX {
                    for k in 0..GASES { dc[hi][k] += f.gas[k].0 }
                    dc[hi][ENERGY] += e;
                    if let Some(st) = state.as_deref_mut() { for k in 0..GASES { st[hi][k] += f.gas[k].0 } st[hi][ENERGY] += e }
                } else { transport::tally_edge(edge_tally, &f, -1) }
            }
            (gone, got)
        };
        let coarse = &self.coarse;
        let beside = &self.beside;
        // What a cell may give in the coarse step: 7/8 of each gas, less,
        // beside the fine level, what the fine level's faces will pull
        // through its ghosts (`edge_reserve`).
        // Its sensible heat, beside the fine level, 7/16 as before (and what
        // its coarse faces bring in, below): the fine level's pulls are
        // budgeted by gas, and the gas they draw takes its heat with it.
        let can0 = |c: usize, k: usize| { let v = if k == SENSIBLE { sensible(&coarse[c]) } else { coarse[c][k].max(0) }; if !beside[c] { v * 7 / 8 } else if k == SENSIBLE { v * EDGE_SHARE_16 / 16 } else { mul_div(v, FULL * 7 / 8 - reserve[c], FULL) as i64 } };
        let (first, carry) = fluxes(coarse, sides, false);
        if steps == 1 {
            limit(first, &can0, None);
        } else {
            let mut state = coarse.clone();
            let (gone, got) = limit(first, &can0, Some(&mut state));
            // Beside the fine level, the rest of the budget over the later
            // sub-steps, and each gas its coarse faces have brought in so
            // far: it passes on what the wind brings, as each 10 cm cell
            // does. By the budget alone, a 2.4 m/s wind's coarse cells
            // beside the fine level passed on a third of what came in, and
            // piled to 187 % (WO31 bug 19, round a walker). It still keeps
            // an eighth: its coarse faces take at most 7/8 of what it held
            // less the fine level's reserve, and what they brought, and the
            // fine level's what they left of 7/8 (`edge_share`). Its
            // sensible heat the same way: by the budget alone, the later
            // sub-steps' outflow was scaled to nothing once the first had
            // spent it, while air still came in.
            // Elsewhere 7/8 of what each sub-step starts with.
            let mut left: Vec<[i64; SENSIBLE + 1]> = (0..n).map(|c| core::array::from_fn(|k| (can0(c, k) - gone[c][k] + if beside[c] { got[c][k] } else { 0 }).max(0))).collect();
            for _ in 1..steps {
                // Each donor's gas at its temperature as the last sub-step
                // left it; each face from its `CarryFace` (the same faces, in
                // the same order and bits, as walking every cell again).
                let now_t: Vec<i64> = per_index(n, |c| { let s = &sides[c]; if covered[c] { s.t } else { coarse_side(&state[c], s.room, s.permeable, s.drag, amb).t } });
                let st = &state;
                let faces: Vec<(usize, usize, Flux)> = per_index_min(carry.len(), 2048, |i| {
                    let cf = &carry[i];
                    let mut f = if cf.donor != NO_CELL { carry_c(&st[cf.donor as usize], now_t[cf.donor as usize], cf.share, cf.sign as i64) } else { Flux::default() };
                    add_flux(&mut f, &cf.fixed);
                    let at = |v: u32| if v == NO_CELL { usize::MAX } else { v as usize };
                    (at(cf.lo), at(cf.hi), f)
                });
                // The faces kept give what walking every cell again would.
                #[cfg(any(test, debug_assertions))]
                {
                    let now: Vec<CSide> = (0..n).map(|c| CSide { t: now_t[c], ..sides[c] }).collect();
                    assert!(fluxes(&state, &now, true).0 == faces, "the carrying kept from the first sub-step");
                    #[cfg(test)]
                    {
                        // A window's faces of cells that would send out more than they hold.
                        let over = |c: usize| total[c].max(total_bg.get(c).copied().unwrap_or(0)) > Fraction::ONE.0;
                        let scaled = win.keys().filter(|(p, _)| p.iter().all(|&v| v >= 0) && self.cidx_opt(p[0] as usize, p[1] as usize, p[2] as usize).is_some_and(|c| !covered[c] && over(c))).count();
                        tests::KEPT_CHECKED.with(|k| { let v = k.get(); k.set([v[0] + 1, v[1] + faces.len() as u64, v[2] + win.len() as u64, v[3] + scaled as u64]) });
                    }
                }
                let can: Vec<[i64; SENSIBLE + 1]> = (0..n).map(|c| core::array::from_fn(|k| if beside[c] { left[c][k] } else if k == SENSIBLE { sensible(&state[c]) * 7 / 8 } else { state[c][k].max(0) * 7 / 8 })).collect();
                let (gone, got) = limit(faces, &|c, k| can[c][k], Some(&mut state));
                for c in 0..n { for k in 0..=SENSIBLE { left[c][k] = (left[c][k] - gone[c][k] + if beside[c] { got[c][k] } else { 0 }).max(0) } }
            }
        }
        drop(limit);
        counts
    }

    /// Writes each coarse brick's ghost cells: the kept solids, with the
    /// coarse cell's gas and gas energy shared by gas room.
    fn write_ghosts(&mut self, w: &mut World, sides: &[CSide]) {
        self.coarse_list = (0..w.bricks()).filter(|&b| self.is_coarse[self.g_of(w, b)]).collect();
        // Each ghost from its own cell and the coarse level only: worked
        // out brick by brick into `saved` (on worker threads), then written.
        let mut saved = core::mem::take(&mut self.saved);
        saved.clear();
        saved.resize(self.coarse_list.len() * BRICK_CELLS, w.outside_air);
        {
            let (lv, wr): (&Levels, &World) = (self, w);
            per_chunk(&mut saved, BRICK_CELLS, |j, out| {
                let b = lv.coarse_list[j];
                let (ox, oy, oz) = wr.brick_origin(b);
                for l in 0..BRICK_CELLS {
                    let (lx, ly, lz) = World::local_xyz(l);
                    let c = lv.coarse_of(ox + lx, oy + ly, oz + lz);
                    let mut cell = wr.cells[b * BRICK_CELLS + l];
                    let room = cell.gas_volume_ml(&wr.subs);
                    let total = sides[c].room;
                    for k in 0..GASES { cell.gas[k] = Mass(if total > 0 { share_room(lv.coarse[c][k], room, total) } else { 0 }) }
                    cell.energy = Energy(if total > 0 { share_room(lv.coarse[c][ENERGY], room, total) } else { 0 });
                    cell.flame = Energy::ZERO;
                    out[l] = cell;
                }
            });
        }
        for (j, &b) in self.coarse_list.iter().enumerate() {
            let ghosts = &saved[j * BRICK_CELLS..(j + 1) * BRICK_CELLS];
            w.cells[b * BRICK_CELLS..(b + 1) * BRICK_CELLS].copy_from_slice(ghosts);
            w.next[b * BRICK_CELLS..(b + 1) * BRICK_CELLS].copy_from_slice(ghosts);
        }
        self.saved = saved;
        self.coarse_cell_steps += self.coarse.iter().enumerate().filter(|(c, _)| !self.covered(*c)).count() as u64;
    }

    // ───────────────────────────────────────────── the fine phases

    /// The faces between refined cells and ghosts (for a port of
    /// [`Levels::diffuse`] and [`Levels::advect`]).
    pub fn edge_faces(&self) -> &[Edge] { &self.edges }

    /// What [`Levels::allowance`] is made of for coarse cell `c`: its gas
    /// the edge may take ([`Levels::edge_share`]), what
    /// the edge has pulled from it this coarse step, and its ghosts (at
    /// least 1). The allowance is `max(min(share − pulled, live / 2), 0) / ghosts`,
    /// where `live` (the cell's gas now: coarse, step change and register) is
    /// not among these parts.
    pub fn allowance_parts(&self, c: usize) -> ([i64; GASES], [i64; GASES], i64) {
        (core::array::from_fn(|k| self.edge_share(c, k)), self.pulled[c], self.ghosts_of[c].max(1) as i64)
    }

    /// Whether the levels are a generated world's.
    pub fn generated(&self) -> bool { self.gen.is_some() }

    /// Books the ghost side `d` of an edge face's flux into coarse cell `c`
    /// (as [`Levels::diffuse`] and [`Levels::advect`] do).
    pub fn book_edge(&mut self, c: usize, d: &Cell) { self.book(c, d) }

    /// What the edge's carrying starts from at coarse cell `c`, for a port of
    /// [`Levels::carry_scale`] and [`Levels::carry_edges`].
    pub fn edge_budget(&self, c: usize) -> EdgeBudget {
        EdgeBudget {
            now: core::array::from_fn(|f| self.coarse[c][f] + self.dc[c][f] + self.register[c][f]),
            gas: core::array::from_fn(|k| self.edge_share(c, k) - self.pulled[c][k]),
            ghosts: self.ghosts_of[c].max(1),
        }
    }

    /// The least energy coarse cell `c` may hold once this step's change and
    /// register so far are in: its vapour's latent heat (its gas at 0 K).
    /// An energy-only booking (radiation, a ghost's heat) that would take it
    /// lower goes elsewhere: the gas can't give heat it doesn't hold.
    fn energy_floor(&self, c: usize, add: i64) -> bool {
        let now = |f: usize| self.coarse[c][f] + self.dc[c][f] + self.register[c][f];
        now(ENERGY) + add < (Mass(now(Gas::Vapour as usize).max(0)) * LATENT_HEAT_VAPOUR).0
    }

    /// Gives a change `d` of heat alone (light taken in or given off) to
    /// coarse cell `c`'s air, after any solid there that keeps its own has
    /// taken its share. In a generated world, what that air can't take goes
    /// to the climate store, as the deep ground's: cooling below what its
    /// gas holds, and warming where there is no gas (ground without pores,
    /// deep water), from which it could never come out again (WO31 bug 118).
    fn heat_air(&mut self, c: usize, d: i64) {
        let cant = if d < 0 { self.energy_floor(c, d) } else { !self.has_gas(c) };
        if self.gen.is_some() && cant { self.to_climate += d as i128 } else { self.register[c][ENERGY] += d }
    }

    /// Gives a change `d` of heat in coarse cell `c`'s solids that no
    /// resident cell keeps (a generated world's ground the pool doesn't
    /// hold, its solids read afresh each tick) to its air, where it has
    /// open air. Ground with only pores gives it to the climate store, as
    /// ground without any ([`Levels::heat_air`]): its few millilitres of
    /// pore air would take the heat of 64 cells of solid tick after tick,
    /// and be thousands of degrees off its stone when the brick is refined
    /// (WO31 bug 47).
    fn heat_ground(&mut self, c: usize, d: i64) {
        if self.gen.is_some() && self.geo[c].open == 0 { self.to_climate += d as i128 } else { self.heat_air(c, d) }
    }

    /// Coarse cell `c`'s gas's sensible heat as its coarse step will leave
    /// it so far (its change and register so far in), not below 0.
    fn live_sensible(&self, c: usize) -> i64 {
        let now = |f: usize| self.coarse[c][f] + self.dc[c][f] + self.register[c][f];
        (now(ENERGY) - (Mass(now(Gas::Vapour as usize).max(0)) * LATENT_HEAT_VAPOUR).0).max(0)
    }

    /// Each gas's budget left for pulls from coarse cell `c`, per ghost cell.
    /// (Also never more, a tick, than half of what the cell holds now, its
    /// coarse step's change and register so far in: the coarse step can
    /// have taken air from it before the fine level pulls.)
    fn allowance(&self, c: usize) -> [i64; GASES] {
        let g = self.ghosts_of[c].max(1) as i64;
        core::array::from_fn(|k| {
            let live = self.coarse[c][k] + self.dc[c][k] + self.register[c][k];
            ((self.edge_share(c, k) - self.pulled[c][k]).min(live / 2)).max(0) / g
        })
    }

    /// What the fine level's faces may pull of gas `k` from coarse cell `c`
    /// over a coarse step: 7/8 of what it held, and what its coarse faces
    /// brought it this step less what they took (`dc`, worked out from the
    /// old state at the step's start). Its coarse faces took at most 7/8 of
    /// it less what was left for the fine level (`edge_reserve`), and what
    /// they brought: so it keeps an eighth. (A fixed 7/16 for each side
    /// starved the fine edge upwind of a wind, which carries several cells'
    /// air a coarse step through each face, and piled air in the coarse
    /// cells the fine level blew into: WO31 bug 19, round a walker.)
    fn edge_share(&self, c: usize, k: usize) -> i64 {
        (self.coarse[c][k].max(0) * 7 / 8 + self.dc.get(c).map_or(0, |d| d[k])).max(0)
    }

    /// Of each coarse cell beside the fine level, the share of its air
    /// (of `FULL`) its coarse faces leave the fine level's this coarse
    /// step: what the fine faces' flow out of its ghosts carries over the
    /// step, by the fine flow at its start, and a quarter more (the flow
    /// changes over the step), at least 1/16 (diffusion) and at most 7/16.
    /// Its coarse faces may give 7/8 less this, and what they bring in; the
    /// fine level's what they leave of 7/8 ([`Levels::edge_share`]): it
    /// keeps an eighth. (A fixed 7/16 each held back half the air of a
    /// coarse cell the fine level blew air into, which piled up at 160 %:
    /// WO31 bug 19, round a walker.)
    fn edge_reserve(&self, w: &World, fine: &crate::flow::Flow, sides: &[CSide]) -> Vec<i64> {
        let n = self.coarse.len();
        let mut pull = vec![0u128; n];
        for e in &self.edges {
            let u = transport::signed_face_velocity(w, fine, e.x as usize, e.y as usize, e.z as usize, e.axis as usize, e.dir as i64);
            // Air leaves the ghost toward the fine cell.
            if !((e.dir > 0 && u < 0) || (e.dir < 0 && u > 0)) { continue }
            let room = w.cells[e.ghost as usize].gas_volume_ml(&w.subs).max(0) as u128;
            let s = transport::share_of_speed(u.abs(), 1) as u128 * SUBCYCLE as u128;
            pull[e.c as usize] += s * room;
        }
        (0..n).map(|c| {
            if !self.beside[c] { return 0 }
            let total = sides[c].room.max(1) as u128;
            let share = pull[c] * FULL as u128 / (total * Fraction::ONE.0 as u128);
            ((share * 5 / 4).min(i64::MAX as u128) as i64).clamp(FULL / 16, FULL * EDGE_SHARE_16 / 16)
        }).collect()
    }

    /// Books the ghost side of an edge face's flux: gas to the register,
    /// every thermal store to its energy.
    fn book(&mut self, c: usize, d: &Cell) {
        let r = &mut self.register[c];
        for k in 0..GASES {
            r[k] += d.gas[k].0;
            if d.gas[k].0 < 0 { self.pulled[c][k] -= d.gas[k].0 }
        }
        r[ENERGY] += d.energy.0 + d.solid_energy.0 + d.skin.0;
    }

    /// The diffusion phase with the level edge.
    pub fn diffuse(&mut self, w: &mut World, vel: &dyn FaceVelocity) { self.diffuse_in(w, vel, &mut []) }

    /// [`Levels::diffuse`], with what it can of its working arrays in
    /// `lent` (memory nothing else holds now: [`transport::prepare_in`]).
    pub fn diffuse_in(&mut self, w: &mut World, vel: &dyn FaceVelocity, lent: &mut [core::mem::MaybeUninit<u8>]) {
        let mut p = if lent.is_empty() { transport::prepare(w, vel) } else { transport::prepare_in(w, vel, lent) };
        self.diffuse_prep(w, &mut p);
        let p = p;
        w.run_phase(|w, b, out, tally| transport::diffuse_brick(w, &p, b, out, tally));
        self.diffuse_book(w, &p);
    }

    /// The level edge's changes to a prepared diffusion phase, before the
    /// bulk of the phase runs (see [`Levels::diffuse`]): edge faces where a
    /// wall keeps gas from crossing are zeroed (the two cells' limiters
    /// worked out again without them), and each ghost's limiter is
    /// tightened to its coarse cell's budget. Returns what changed, so a
    /// GPU running the bulk of the phase can be told ([`EdgePrep`]).
    pub fn diffuse_prep(&self, w: &World, p: &mut transport::Prepared) -> EdgePrep {
        let mut prep = EdgePrep::default();
        if !self.edges.is_empty() {
            // Gas crosses the edge only between the two sides' gas: a cell
            // holds its 40 cm cell's gas where it is open and the 40 cm cell
            // has open air, or has pores and the 40 cm cell has none (ground),
            // as the coarse faces (`cell_faces_pores`). A wall's solid cell
            // beside a room's air, fine or ghost, trades heat across the edge
            // but no gas: the ghost's air is the coarse cell's, not the
            // wall's other side. (The limiter of the cells on such a face is
            // worked out again without it.)
            let mut has_air = vec![0u8; self.coarse.len()];
            let mut redo: std::collections::BTreeSet<(usize, [usize; 3])> = Default::default();
            for e in &self.edges {
                let fxyz = [e.x as usize, e.y as usize, e.z as usize];
                let mut gxyz = fxyz;
                gxyz[e.axis as usize] = (gxyz[e.axis as usize] as i64 + e.dir as i64) as usize;
                if self.holds_gas(w, &mut has_air, e.fine as usize, fxyz) && self.holds_gas(w, &mut has_air, e.ghost as usize, gxyz) { continue }
                let Some(f) = p.faces.get_mut(w, e.fine as usize, fxyz[0], fxyz[1], fxyz[2], e.axis as usize, e.dir as i64) else { continue };
                if f.gas.iter().all(|m| m.0 == 0) && f.carried.0 == 0 { continue }
                f.gas = [Mass::ZERO; GASES];
                f.carried = Energy::ZERO;
                prep.zeroed.push((if e.dir > 0 { e.fine } else { e.ghost } as usize, e.axis));
                redo.insert((e.fine as usize, fxyz));
                redo.insert((e.ghost as usize, gxyz));
            }
            for (i, q) in redo { p.limits[i] = transport::gas_limit(w, &p.faces, &p.sides, i, q[0], q[1], q[2]) }
            // Tighten each ghost's limiter to what its coarse cell has left:
            // each gas's edge budget, and its sensible heat (half of what it
            // holds now, its coarse step's change and register so far in,
            // shared by its ghosts: drawn tick by tick, never all of it).
            let mut gross: std::collections::BTreeMap<u32, ([i64; GASES], i64, u32)> = Default::default();
            for e in &self.edges {
                let Some((f, _)) = p.faces.get(w, e.fine as usize, e.x as usize, e.y as usize, e.z as usize, e.axis as usize, e.dir as i64) else { continue };
                let g = gross.entry(e.ghost).or_insert(([0; GASES], 0, e.c));
                for k in 0..GASES { let ch = f.gas[k].0 * e.dir as i64; if ch < 0 { g.0[k] -= ch } }
                // As `book` takes it from the coarse air: conduction too where
                // it lands in the ghost's solid but goes to the coarse air (not
                // a generated world's, nor an opaque ghost's, which keep it).
                let gs = &p.sides[e.ghost as usize];
                let to_air = self.gen.is_none() && !w.cells[e.ghost as usize].opaque(&w.subs) && !(gs.permeable && !gs.wet);
                g.1 += transport::sensible_out(&f, gs, e.dir as i64) + if to_air { (-(e.dir as i64) * f.energy.0).max(0) } else { 0 };
            }
            for (ghost, (gr, heat, c)) in gross {
                let allow = self.allowance(c as usize);
                let mut ppm = FULL;
                for k in 0..GASES { if gr[k] > allow[k] { ppm = ppm.min(mul_div(allow[k], FULL, gr[k]) as i64) } }
                let can = self.live_sensible(c as usize) / 2 / self.ghosts_of[c as usize].max(1) as i64;
                if heat > can { ppm = ppm.min(mul_div(can, FULL, heat) as i64) }
                let l = &mut p.limits[ghost as usize];
                *l = (*l).min(ppm);
                prep.tightened.push((ghost as usize, *l));
            }
        }
        prep
    }

    /// Books the edge faces' ghost sides from the prepared phase, after the
    /// bulk of the phase ran (see [`Levels::diffuse`]): heat conducted into
    /// an opaque ghost's solid stays the ghost's own, the rest goes to its
    /// coarse cell's register.
    pub fn diffuse_book(&mut self, w: &mut World, p: &transport::Prepared) {
        for idx in self.order(self.edges.len()) {
            let e = self.edges[idx];
            let Some((mut f, ni)) = p.faces.get(w, e.fine as usize, e.x as usize, e.y as usize, e.z as usize, e.axis as usize, e.dir as i64) else { continue };
            debug_assert_eq!(ni, e.ghost as usize);
            scale_gas(&mut f, p.limits[e.fine as usize].min(p.limits[e.ghost as usize]));
            let mut d = Cell::default();
            transport::apply(&mut d, &p.sides[e.ghost as usize], &f, e.dir as i64);
            if (d.solid_energy.0 != 0 || d.skin.0 != 0) && (self.gen.is_some() || w.cells[e.ghost as usize].opaque(&w.subs)) {
                // Heat conducted through a ghost's solid goes to the ghost's
                // own solid (its kept solid, which is resident), not to the
                // coarse air: ground without pores has no air to take it
                // from, and a wall's heat is the wall's (issue #51). On a
                // generated world every ghost keeps it, as before #51;
                // elsewhere only an opaque solid (as in `window_back`): one
                // air blows through gives it to the coarse air.
                let g = e.ghost as usize;
                for c in [&mut w.cells[g], &mut w.next[g]] { c.solid_energy += d.solid_energy; c.skin += d.skin }
                d.solid_energy = Energy::ZERO;
                d.skin = Energy::ZERO;
            }
            self.book(e.c as usize, &d);
        }
    }

    /// Whether cell `i` at `xyz` holds its 40 cm cell's gas, for the edge's
    /// diffusion: open, where the 40 cm cell has open air; with pores, where
    /// it has none. `has_air`: each 40 cm cell's answer, once worked out
    /// (0: not yet, 1: no open air, 2: open air).
    fn holds_gas(&self, w: &World, has_air: &mut [u8], i: usize, xyz: [usize; 3]) -> bool {
        let c = self.coarse_of(xyz[0], xyz[1], xyz[2]);
        if has_air[c] == 0 { has_air[c] = 1 + (Levels::kid_masks(w, self.cxyz(c)).0 != 0) as u8 }
        let cell = &w.cells[i];
        if has_air[c] == 2 { transport::airy(cell, &w.subs) } else { cell.gas_volume_ml(&w.subs) > 0 }
    }

    /// Carrying with the level edge (as `transport::advect`).
    pub fn advect(&mut self, w: &mut World, vel: &dyn FaceVelocity, steps: i64) {
        let cv = transport::CellVelocity::new(w, vel);
        self.advect_cv(w, &cv, steps)
    }

    /// [`Levels::advect`] with the cells' face velocities already gathered.
    pub fn advect_cv(&mut self, w: &mut World, cv: &transport::CellVelocity, steps: i64) {
        let cv: &transport::CellVelocity = cv;
        let mut total = transport::advect_totals_cv(w, cv, steps);

        let outside_t = w.outside_air.gas_temperature();
        let mut was = Default::default();
        for _ in 0..steps {
            Levels::carry_put_back(w, &mut was);
            let mut air = transport::advect_air(w);
            self.carry_scale(w, cv, steps, &mut air, &mut total, &mut was);
            let wr: &World = w;
            let booked = self.carry_edges(wr, cv, steps, &air, &total, |e| {
                let got = transport::advect_face(wr, cv, &total, &air, steps, outside_t, e.fine as usize, e.x as usize, e.y as usize, e.z as usize, e.axis as usize, e.dir as i64);
                got.map(|(f, edge)| { debug_assert!(!edge); f })
            });
            transport::advect_substep(w, cv, steps, &total, &air);
            for (c, d) in booked { self.book(c, &d) }
        }
        Levels::carry_put_back(w, &mut was);
    }

    /// Holds each edge ghost's outflow to what its coarse cell's budget
    /// allows for one carrying sub-step (see [`Levels::advect_cv`]), in two
    /// parts. Its outflow total is raised to what the coarse cell's air as a
    /// whole, and its sensible heat, allow (it slows all the ghost gives).
    /// Then the ghost shows no more of each gas than its coarse cell may
    /// give of that one: what it can't give stays with the coarse cell and
    /// holds nothing else back. (By the scarcest gas alone, a single
    /// microgram of smoke droplets or soot, whose share for each ghost
    /// rounds to none, stopped all the air across the edge, and the fine
    /// cells beside it drained: WO31 bug 19.)
    ///
    /// `was` holds the ghosts so changed as they really are: put back here
    /// before the next sub-step's look, and by the caller after the last
    /// ([`Levels::carry_put_back`]). Returns the ghosts whose totals it
    /// raised, so a GPU holding its own totals can be told; what it shows of
    /// those in `was` it must be told too.
    pub fn carry_scale(&self, w: &mut World, cv: &dyn FaceVelocity, steps: i64, air: &mut [transport::Air], total: &mut [u64], was: &mut std::collections::BTreeMap<usize, Cell>) -> Vec<(usize, u64)> {
        Levels::carry_put_back(w, was);
        let mut raised = Vec::new();
        if !self.edges.is_empty() {
            // Each ghost's outflow into the fine level.
            let mut out: std::collections::BTreeMap<u32, (u128, u32)> = Default::default();
            for e in &self.edges {
                let (fi, gi) = (e.fine as usize, e.ghost as usize);
                if !air[fi].permeable || !air[gi].permeable { continue }
                let u = transport::signed_face_velocity(w, cv, e.x as usize, e.y as usize, e.z as usize, e.axis as usize, e.dir as i64);
                // Air leaves the ghost toward the fine cell.
                if !((e.dir > 0 && u < 0) || (e.dir < 0 && u > 0)) { continue }
                let o = out.entry(e.ghost).or_insert((0, e.c));
                o.0 += transport::share_of_speed(u.abs(), steps) as u128;
            }
            for (ghost, (s, c)) in out {
                let ghost = ghost as usize;
                if s == 0 { continue }
                let allow = self.allowance(c as usize);
                let real = w.cells[ghost];
                // The air as a whole.
                let (held, may) = (0..GASES).fold((0u128, 0u128), |(h, m), k| if real.gas[k].0 > 0 { (h + real.gas[k].0 as u128, m + allow[k].max(0) as u128) } else { (h, m) });
                let mut need = if held == 0 { 0 } else if may == 0 { u64::MAX as u128 } else { (held * s).div_ceil(may) };
                // And the sensible heat it carries, within half what the
                // coarse cell holds now, shared by its ghosts, as the
                // diffusion phase bounds it: the fine level may draw
                // 7/8 of its gas, which leaves at the ghost's heat while
                // its coarse faces may have brought it colder air.
                let heat = (real.energy.0 - (real.gas[Gas::Vapour as usize] * LATENT_HEAT_VAPOUR).0).max(0) as u128 * s;
                if heat > 0 {
                    let can = self.live_sensible(c as usize) / 2 / self.ghosts_of[c as usize].max(1) as i64;
                    need = need.max(if can <= 0 { u64::MAX as u128 } else { heat.div_ceil(can as u128) });
                }
                let need = need.min(u64::MAX as u128) as u64;
                let t = &mut total[ghost];
                if need > Fraction::ONE.0 && need > *t { *t = need; raised.push((ghost, need)) }
                // Then each gas by itself, at the ghost's own temperature.
                let sent = (*t).max(Fraction::ONE.0) as u128;
                let mut shown = real;
                for k in 0..GASES {
                    if real.gas[k].0 as i128 > 0 { shown.gas[k] = Mass((real.gas[k].0 as u128).min(allow[k].max(0) as u128 * sent / s) as i64) }
                }
                if shown.gas == real.gas { continue }
                shown.energy = shown.gas_capacity() * real.gas_temperature() + shown.latent();
                was.insert(ghost, real);
                (w.cells[ghost], w.next[ghost]) = (shown, shown);
                air[ghost].t = shown.gas_temperature();
            }
        }
        raised
    }

    /// Puts the ghosts [`Levels::carry_scale`] changed back as they really are.
    pub fn carry_put_back(w: &mut World, was: &mut std::collections::BTreeMap<usize, Cell>) {
        for (g, c) in core::mem::take(was) { (w.cells[g], w.next[g]) = (c, c) }
    }

    /// The edge faces' bookings for one carrying sub-step: `flux` gives each
    /// edge face's carried flux from the sub-step's starting state (the
    /// phase's own face rule, wherever it ran; `None` where nothing
    /// crosses). What the ghost side would have gained or lost goes to its
    /// coarse cell's register, applied after the sub-step
    /// (see [`Levels::advect_cv`]). `total`: the cells' outflow totals, the
    /// ghosts' raised ([`Levels::carry_scale`]); only the edge faces' two
    /// cells are read.
    pub fn carry_edges(&mut self, w: &World, cv: &dyn FaceVelocity, steps: i64, air: &[transport::Air], total: &[u64], flux: impl Fn(&Edge) -> Option<transport::Flux>) -> Vec<(usize, Cell)> {
        // The edge faces' fluxes, from this sub-step's starting state.
        let mut booked: Vec<(usize, Cell)> = Vec::new();
        for idx in self.order(self.edges.len()) {
            let e = self.edges[idx];
            if !air[e.fine as usize].permeable { continue }
            let Some(f) = flux(&e) else { continue };
            let mut d = Cell::default();
            transport::carry_apply(&mut d, &f, e.dir as i64);
            // A generated world: the coarse cell takes only what the
            // face moves beyond its background exchange, as each coarse
            // face does (`coarse_fluxes_into`); the background part
            // comes from (or goes to) the climate store, the world
            // around that the background stands for. Taking it all from
            // the coarse cell, a window in a wind drew the cells beside
            // it empty and blew the air out of the box (WO31 bug 19).
            // (Under the fine flow and the face's own share, as the
            // coarse faces a window gives: `background_face_at`.)
            let u = transport::signed_face_velocity(w, cv, e.x as usize, e.y as usize, e.z as usize, e.axis as usize, e.dir as i64);
            let (lower, upper) = if e.dir > 0 { (e.fine, e.ghost) } else { (e.ghost, e.fine) };
            let donor = if u > 0 { lower } else { upper } as usize;
            if let Some(b) = self.background_face_at(w, &e, u, transport::face_share(total[donor], steps, u)) {
                let mut db = Cell::default();
                transport::carry_apply(&mut db, &b, e.dir as i64);
                for k in 0..GASES { d.gas[k] -= db.gas[k]; self.to_climate_gas[k] += db.gas[k].0 as i128 }
                d.energy -= db.energy;
                self.to_climate += db.energy.0 as i128;
            }
            booked.push((e.c as usize, d));
        }
        // Netted, a face out of a fine cell thinner than its background
        // (a fire's hot plume) takes from the coarse cell what the
        // background would have brought: within what the coarse cell
        // may give the fine level this sub-step, the rest booked to the
        // climate store, as the background part is. (Unclipped, a plume
        // drew a coarse cell beside it below nothing.)
        if self.gen.is_some() {
            let mut pull: std::collections::BTreeMap<usize, ([i64; GASES], i64)> = Default::default();
            for (c, d) in &booked { let p = pull.entry(*c).or_default(); for k in 0..GASES { p.0[k] += (-d.gas[k].0).max(0) } p.1 += (-d.energy.0).max(0) }
            let mut keep: std::collections::BTreeMap<usize, i64> = Default::default();
            for (c, (p, heat)) in pull {
                let avail = self.allowance(c).map(|a| a * self.ghosts_of[c].max(1) as i64);
                let mut ppm = (0..GASES).filter(|&k| p[k] > avail[k]).map(|k| mul_div(avail[k], FULL, p[k]) as i64).min().unwrap_or(FULL);
                // (Its heat within half what the cell holds now, as above.)
                let can = self.live_sensible(c) / 2;
                if heat > can { ppm = ppm.min(mul_div(can.max(0), FULL, heat) as i64) }
                if ppm < FULL { keep.insert(c, ppm); }
            }
            if !keep.is_empty() {
                for (c, d) in booked.iter_mut() {
                    let Some(&ppm) = keep.get(c) else { continue };
                    if (0..GASES).all(|k| d.gas[k].0 >= 0) && d.energy.0 >= 0 { continue }
                    for k in 0..GASES { let v = mul_div(d.gas[k].0, ppm, FULL) as i64; self.to_climate_gas[k] += (d.gas[k].0 - v) as i128; d.gas[k] = Mass(v) }
                    let v = mul_div(d.energy.0, ppm, FULL) as i64;
                    self.to_climate += (d.energy.0 - v) as i128;
                    d.energy = Energy(v);
                }
            }
        }
        booked
    }

    /// A generated world: of the coarse cells beside the fine level (not
    /// covered, a face to a covered one), the one whose air is furthest from
    /// its background's mass: (its index, its air, its background air), µg.
    /// What the fine level's faces book into them shows here (WO31 bug 19).
    pub fn worst_beside_fine(&self) -> Option<(usize, i64, i64)> {
        let g = self.gen.as_ref()?;
        let mut worst: Option<(usize, i64, i64)> = None;
        for c in 0..self.coarse.len() {
            if self.covered(c) { continue }
            let p = self.cxyz(c);
            let beside = (0..6).any(|side| {
                let (a, up) = (side / 2, side % 2 == 1);
                let mut q = p.map(|v| v as i64);
                q[a] += if up { 1 } else { -1 };
                q.iter().all(|&v| v >= 0) && self.cidx_opt(q[0] as usize, q[1] as usize, q[2] as usize).is_some_and(|n| self.covered(n))
            });
            if !beside { continue }
            let (air, bg): (i64, i64) = ((0..GASES).map(|k| self.coarse[c][k] + self.register[c][k]).sum(), (0..GASES).map(|k| g.bg[c][k]).sum());
            if bg <= 0 { continue }
            let off = |(_, a, b): (usize, i64, i64)| ((a - b) as i128 * 1_000 / b as i128).abs();
            if worst.map_or(true, |w| off((c, air, bg)) > off(w)) { worst = Some((c, air, bg)) }
        }
        worst
    }

    /// A generated world: the background air of 10 cm cell (x, y, z) (its
    /// coarse cell's, shared by the cell's gas room), as a cell holding only
    /// that gas and its energy. `None` elsewhere.
    pub fn background_air(&self, w: &World, x: usize, y: usize, z: usize) -> Option<Cell> {
        let g = self.gen.as_ref()?;
        let c = self.cidx_opt(x / R, y / R, z / R)?;
        let i = w.try_idx(x, y, z)?;
        let (room, total) = (w.cells[i].gas_volume_ml(&w.subs) as i128, self.geo[c].room as i128);
        if total <= 0 { return None }
        let mut d = Cell::default();
        for k in 0..GASES { d.gas[k] = Mass((g.bg[c][k] as i128 * room / total) as i64) }
        d.energy = Energy((g.bg[c][ENERGY] as i128 * room / total) as i64);
        Some(d)
    }




    /// A generated world: what fine/coarse face `e` moves in a carrying
    /// sub-step of the background air of its two cells (each its coarse
    /// cell's, shared by its gas room): the face's own share `share` (as
    /// the fine face carries the real air) at its velocity `u`, from the
    /// donor's side. `None` elsewhere, or when nothing moves. (Netted
    /// under the background's own flow instead, the fine level's edge and
    /// the window-given coarse faces beside it took a different background
    /// exchange each, and the coarse cells there stood a quarter short of
    /// their air: WO31 bug 19.)
    fn background_face_at(&self, w: &World, e: &Edge, u: i64, share: Fraction) -> Option<transport::Flux> {
        let donor = self.background_donor(w, e, u)?;
        Some(transport::carry_from(&donor, donor.gas_temperature(), share, if u > 0 { 1 } else { -1 }))
    }

    /// The cell of background air that `background_face_at` carries from:
    /// the background's, in the room of the face's donor.
    pub fn background_donor(&self, w: &World, e: &Edge, u: i64) -> Option<Cell> {
        let g = self.gen.as_ref()?;
        if u == 0 { return None }
        let fine = (u > 0) == (e.dir > 0);
        let (i, c) = if fine { (e.fine as usize, self.cidx_opt(e.x as usize / R, e.y as usize / R, e.z as usize / R).expect("a fine cell outside the levels")) } else { (e.ghost as usize, e.c as usize) };
        let mut d = Cell::default();
        let (room, total) = (w.cells[i].gas_volume_ml(&w.subs) as i128, self.geo[c].room as i128);
        if total <= 0 { return Some(d) }
        for k in 0..GASES { d.gas[k] = Mass((g.bg[c][k] as i128 * room / total) as i64) }
        d.energy = Energy((g.bg[c][ENERGY] as i128 * room / total) as i64);
        Some(d)
    }

    /// After radiation (which runs over every brick, the ghosts as cells):
    /// what it changed in a coarse brick's kept solids stays there, the
    /// rest goes to the register's energy, and the ghosts' air is put back.
    pub fn after_radiation(&mut self, w: &mut World) {
        for s in 0..self.coarse_list.len() {
            let b = self.coarse_list[s];
            for l in 0..BRICK_CELLS {
                let i = b * BRICK_CELLS + l;
                let was = self.saved[s * BRICK_CELLS + l];
                let now = w.cells[i];
                debug_assert_eq!((now.gas, now.water, now.ice, now.solid), (was.gas, was.water, was.ice, was.solid), "radiation moved mass in a coarse brick");
                let mut was = was;
                // The kept solid keeps its own change (a roof cooling to the
                // night sky cools the roof, not the 40 cm cell's air, whose
                // heat capacity is about a hundredth of the stone's; given
                // to the air, a closed room's top drew air and stirred it,
                // issue #51), nor do blades (`kept_heat` gives the air what
                // is its); the rest goes to the coarse cell.
                if keeps_heat(&now, &w.subs) {
                    let (ds, dk) = (now.solid_energy.0 - was.solid_energy.0, now.skin.0 - was.skin.0);
                    was.solid_energy.0 += ds;
                    was.skin.0 += dk;
                }
                self.saved[s * BRICK_CELLS + l] = was;
                let d = (now.thermal().0 + now.nuclear.0) - (was.thermal().0 + was.nuclear.0);
                if d != 0 {
                    let (ox, oy, oz) = w.brick_origin(b);
                    let (lx, ly, lz) = World::local_xyz(l);
                    let c = self.coarse_of(ox + lx, oy + ly, oz + lz);
                    self.heat_air(c, d);
                }
                w.cells[i] = was;
                w.next[i] = was;
            }
        }
    }

    /// A command to a cell of a coarse brick goes to its coarse cell (and
    /// the brick is refined at the next regrid). Returns false for a cell
    /// of a refined brick (the caller applies it as usual).
    pub fn command(&mut self, w: &World, books: &mut Books, cmd: Command) -> bool {
        let (x, y, z) = cmd.at();
        let (x, y, z) = (x as usize, y as usize, z as usize);
        if x >= w.nx || y >= w.ny || z >= w.nz { return false }
        let k = [(x / B) as i32, (y / B) as i32, (z / B) as i32];
        // A player's edit (`Put`) is applied to fine cells only. On a coarse
        // brick it is refused (nothing changes, nothing is booked) and the
        // brick is marked to refine at the next regrid, so a retry lands.
        if let Command::Put { .. } = cmd {
            let b = match self.slot_of(k) { Some(b) => b, None => self.track(w, k) };
            if !self.is_coarse[b] { return false }
            self.touched[b] = true;
            return true;
        }
        // A command that changes nothing (no heat, no gas) is no event, and
        // refines nothing.
        // So is gas aimed at a cell with no room for it (rock, a cell full of
        // water): applying it changes nothing.
        let noop = match cmd {
            Command::Heat { energy, .. } => energy.0 == 0,
            Command::Gas { mass, .. } => mass.0 <= 0 || w.get(x, y, z).gas_volume_ml(&w.subs) == 0,
            Command::Put { .. } => unreachable!(),
        };
        if noop && self.slot_of(k).is_none_or(|b| self.is_coarse[b]) { return true }
        let b = match self.slot_of(k) { Some(b) => b, None => self.track(w, k) };
        if !self.is_coarse[b] { return false }
        // A small source (a person's warmth, a candle) is no event: it is
        // booked into its coarse cell and refines only through the tags
        // (temperature spread, rise, fuel gas), like anything else there.
        let small = match cmd {
            Command::Heat { energy, .. } => energy.0.abs() <= SMALL_HEAT.0,
            Command::Gas { mass, .. } => mass.0 <= SMALL_GAS.0,
            Command::Put { .. } => unreachable!(),
        };
        if !small { self.touched[b] = true }
        let c = self.coarse_of(x, y, z);
        // Heat goes to the coarse air: into a coarse cell without any (rock,
        // deep water) it could never come out again (WO31 bug 118). A flame
        // held there gives nothing, and none is booked, until its brick is
        // fine (it refines now, as for a `Put`): then the flame meets the
        // rock or the water itself. A small source's heat goes to the air
        // over it, below.
        if matches!(cmd, Command::Heat { .. }) && !small && !self.has_gas(c) { return true }
        match cmd {
            Command::Heat { energy, .. } if small => {
                // A small source's heat rises: it goes up its coarse column,
                // shared by gas room, to the first cell with no open air (a
                // ceiling, an overhang) or a refined brick. Exact: the
                // source's own cell takes the remainder.
                let mut column = self.column_above(w, c);
                let open_above = column.len() == SMALL_COLUMN;
                // Only cells holding gas take any (bug 118). None in the
                // whole column (someone deep under water): nothing is given
                // or booked, and the brick refines, so the water takes it.
                column.retain(|&(q, _)| self.has_gas(q));
                let Some(&(c, _)) = column.first() else { self.touched[b] = true; return true };
                let room: i64 = column.iter().map(|&(_, r)| r).sum();
                let mut rest = energy.0;
                for &(q, r) in column.iter().skip(1) {
                    let share = div_i128(energy.0 as i128 * r as i128, room.max(1) as i128) as i64;
                    self.register[q][ENERGY] += share;
                    rest -= share;
                }
                self.register[c][ENERGY] += rest;
                books.commands += energy.0 as i128;
                // Open above (on a generated world, over the background):
                // what the plume carries away leaves the column's air from
                // the top down, at most [`SMALL_RISE`] a tick, to the climate
                // store. A column under a ceiling keeps its heat.
                if open_above && self.gen.is_some() {
                    let top = column[column.len() - 1].0;
                    let now = self.level_tick();
                    let key = self.cxyz(top).map(|v| v as u16);
                    let at = match self.purse.binary_search_by_key(&(key[2], key[1], key[0]), |p| (p.0[2], p.0[1], p.0[0])) {
                        Ok(i) => i,
                        Err(i) => { self.purse.insert(i, (key, SMALL_RISE_FULL, now)); i }
                    };
                    let p = &mut self.purse[at];
                    p.1 = (p.1 + SMALL_RISE.0 * (now - p.2) as i64).min(SMALL_RISE_FULL);
                    p.2 = now;
                    // (Under a roof too, for now: a hut's coarse air can't
                    // hold its warmth without running away, row 155.)
                    let mut room = p.1;
                    for &(q, _) in column.iter().rev() {
                        if room <= 0 { break }
                        let bg = self.gen.as_ref().unwrap().bg[q][ENERGY];
                        let over = self.coarse[q][ENERGY] + self.dc[q][ENERGY] + self.register[q][ENERGY] - bg;
                        let hand = over.clamp(0, room);
                        self.register[q][ENERGY] -= hand;
                        self.to_climate += hand as i128;
                        room -= hand;
                        self.purse[at].1 -= hand;
                    }
                }
            }
            Command::Heat { energy, .. } => {
                // (No held-flame cap, `sim::held_flame`: a 40 cm cell's
                // capacity keeps it far below the flame's 1 500 K.)
                self.register[c][ENERGY] += energy.0;
                books.commands += energy.0 as i128;
            }
            Command::Gas { mass, .. } => {
                let ghost = &if self.p.sparse && w.try_idx(x, y, z).is_none() { self.ghost_cell(w, x, y, z) } else { *w.get(x, y, z) };
                if ghost.gas_volume_ml(&w.subs) > 0 && mass.0 > 0 {
                    let fuel = Gas::Fuel as usize;
                    let heat = (mass * GAS_SPECIFIC_HEAT[fuel]) * ghost.gas_temperature();
                    self.register[c][fuel] += mass.0;
                    self.register[c][ENERGY] += heat.0;
                    books.commands += (heat + mass * GAS_CHEMICAL[fuel]).0 as i128;
                    books.commands_mass += mass.0 as i128;
                }
            }
            Command::Put { .. } => unreachable!(),
        }
        true
    }

    /// The level's own tick count (saved with it: `steps` and `sub`).
    fn level_tick(&self) -> u64 { self.steps * SUBCYCLE + self.sub }

    /// Coarse cell `c` and the open coarse cells above it, with their gas
    /// room: up to [`SMALL_COLUMN`] cells, stopping under one without open
    /// air or of a refined brick. A generated world covers the bricks it
    /// reaches (coarse, their air the background).
    fn column_above(&mut self, w: &World, c: usize) -> Vec<(usize, i64)> {
        let open = if self.p.sparse { CELL_VOLUME_ML * KIDS as i64 / 4 } else { 1 };
        let c3 = self.cxyz(c);
        let mut column = vec![(c, self.coarse_room(w, c))];
        for z in c3[2] + 1..(c3[2] + SMALL_COLUMN).min(self.nc[2]) {
            let k = [(c3[0] / CPB) as i32, (c3[1] / CPB) as i32, (z / CPB) as i32];
            let b = match self.slot_of(k) {
                Some(b) => b,
                None if self.gen.is_some() && w.index.slot(k).is_none() => self.track(w, k),
                None => break,
            };
            if !self.is_coarse[b] { break }
            let q = self.cidx(c3[0], c3[1], z);
            let room = self.coarse_room(w, q);
            if room < open { break }
            column.push((q, room));
        }
        column
    }

    /// Heat between the kept solids of the coarse bricks with cells and
    /// the coarse air, once a coarse step: what radiation and the edge give
    /// a kept solid stays in it (`after_radiation`, `Levels::window_back`),
    /// so it must reach the air too, as a 10 cm solid's does, or ground in
    /// the sun warms without end.
    /// - Neighbouring kept solids (both opaque) conduct as at 10 cm, by
    ///   `transport::diffuse_face`'s conduction (the solid-share-weighted
    ///   conductivity, two half cells in series), over the coarse step; so
    ///   the ground's top shares the sun's heat with the ground below.
    /// - Each kept solid's surface layer trades with its core as at 10 cm.
    /// - Through each of its faces to an open cell, its surface trades with
    ///   the air of that open cell's 40 cm cell (not its own, which may be
    ///   all ground) at `KEPT_H`.
    /// - A solid air blows through (grass, leaves, twigs) trades with its own
    ///   40 cm cell's air over its own surface ([`Levels::thin_heat`]).
    ///
    /// A solid that this, or the sun and sky since the last step, took past
    /// 0 °C freezes or melts its water, as at 10 cm (`chem::freeze_and_melt`).
    ///
    /// Faces on the box's edge trade nothing. On a sparse pool, a face to a brick that
    /// isn't resident trades nothing either, so the result equals the whole
    /// box's only when every brick it touches is resident.
    /// Each transfer stops at the two sides' shared temperature. Exact
    /// (energy moves between stores the books count: a resident coarse
    /// brick's solids and the coarse cells' air), integer, in brick order.
    fn kept_heat(&mut self, w: &mut World) {
        let subs = w.subs.clone();
        let dims = [w.nx, w.ny, w.nz];
        let bg_ground = w.gen.as_ref().map(|g| g.gen.params().climate.ground);
        let kept = |lv: &Levels, w: &World, j: usize| lv.is_coarse[lv.g_of(w, j / BRICK_CELLS)];
        // Core to core, each face once (from its lower cell).
        for b in 0..w.bricks() {
            if !self.is_coarse[self.g_of(w, b)] { continue }
            let (ox, oy, oz) = w.brick_origin(b);
            for l in 0..BRICK_CELLS {
                let i = b * BRICK_CELLS + l;
                let a = w.cells[i];
                if !a.has_solid() || a.permeable(&subs) || a.core_capacity(&subs).0 <= 0 { continue }
                let (lx, ly, lz) = World::local_xyz(l);
                let p = [ox + lx, oy + ly, oz + lz];
                for axis in 0..3 {
                    // As it is now (after its transfers along earlier axes).
                    let a = w.cells[i];
                    let sa = transport::side(&a, &subs, w.ambient);
                    if p[axis] + 1 >= dims[axis] { continue }
                    let mut q = p;
                    q[axis] += 1;
                    let Some(j) = w.try_idx(q[0], q[1], q[2]) else { continue };
                    if !kept(self, w, j) { continue }
                    let n = w.cells[j];
                    if !n.has_solid() || n.permeable(&subs) || n.core_capacity(&subs).0 <= 0 { continue }
                    let sn = transport::side(&n, &subs, w.ambient);
                    // The 10 cm face's conduction, from a to n, over the coarse step.
                    let f = transport::diffuse_face(&a, &sa, &n, &sn, 0, axis);
                    let e = Energy(f.energy.0 * SUBCYCLE as i64);
                    let (ca, cn) = (a.core_capacity(&subs), n.core_capacity(&subs));
                    let shared = (a.solid_energy + n.solid_energy) / (ca + cn);
                    let e = toward(e, a.solid_energy - ca * shared);
                    if e.0 == 0 { continue }
                    for (k, d) in [(i, -e.0), (j, e.0)] {
                        w.cells[k].solid_energy.0 += d;
                        w.next[k].solid_energy.0 += d;
                    }
                }
            }
        }
        for b in 0..w.bricks() {
            if !self.is_coarse[self.g_of(w, b)] { continue }
            let (ox, oy, oz) = w.brick_origin(b);
            for l in 0..BRICK_CELLS {
                let i = b * BRICK_CELLS + l;
                // Blades, leaves and twigs, with the coarse air round them.
                if w.cells[i].has_solid() && !w.cells[i].opaque(&subs) && w.cells[i].permeable(&subs) {
                    let (lx, ly, lz) = World::local_xyz(l);
                    let cell = self.coarse_of(ox + lx, oy + ly, oz + lz);
                    let mut c = w.cells[i];
                    // The faces of its own that fresh air mixes in through:
                    // onto open air, not onto more grass (at least one, or
                    // the inside of a thicket would never cool).
                    let p = [ox + lx, oy + ly, oz + lz];
                    let open = (0..6).filter(|&f| {
                        let (axis, v) = (f / 2, p[f / 2] as i64 + if f % 2 == 0 { -1 } else { 1 });
                        if v < 0 || v >= dims[axis] as i64 { return false }
                        let mut q = p;
                        q[axis] = v as usize;
                        let n = w.get(q[0], q[1], q[2]);
                        !n.has_solid() && transport::airy(n, &subs)
                    }).count().max(1) as i64;
                    self.thin_heat(&mut c, &subs, cell, open, w.ambient);
                    crate::chem::freeze_and_melt(&mut c, &subs);
                    w.cells[i] = c;
                    w.next[i] = c;
                    continue;
                }
                // Opaque solids.
                if !w.cells[i].has_solid() || !w.cells[i].opaque(&subs) || w.cells[i].solid_capacity(&subs).0 <= 0 { continue }
                let (lx, ly, lz) = World::local_xyz(l);
                let p = [ox + lx, oy + ly, oz + lz];
                let mut c = w.cells[i];
                // The surface layer and the core.
                let (ck, cc) = (c.skin_capacity(&subs), c.core_capacity(&subs));
                let surface = ck.0 > 0 && c.opaque(&subs);
                if surface && cc.0 > 0 {
                    let g = Conductance(subs[c.substance as usize].conductivity * 2 * CELL_MM);
                    let q = (g * (c.surface_temperature(&subs) - c.solid_temperature(&subs))) * COARSE_DT;
                    let shared = (c.skin + c.solid_energy) / (ck + cc);
                    let q = toward(q, c.skin - ck * shared);
                    c.solid_energy += q;
                    c.skin -= q;
                }
                // Through each face to an open cell, with that cell's coarse air.
                for axis in 0..3 { for dir in [-1i64, 1] {
                    let v = p[axis] as i64 + dir;
                    if v < 0 || v >= dims[axis] as i64 { continue }
                    let mut q = p;
                    q[axis] = v as usize;
                    if !transport::airy(w.get(q[0], q[1], q[2]), &subs) { continue }
                    // An open cell of a refined brick: the edge's (`Levels::diffuse`).
                    if let Some(j) = w.try_idx(q[0], q[1], q[2]) { if !kept(self, w, j) { continue } }
                    let Some(cell) = self.cidx_opt(q[0] / R, q[1] / R, q[2] / R) else { continue };
                    if self.covered(cell) { continue }
                    let f = &self.coarse[cell];
                    let side = coarse_side(f, 0, true, 0, w.ambient);
                    if side.cap <= 0 { continue }
                    let (cs, ts, held) = if surface { (ck, c.surface_temperature(&subs), c.skin) } else { (c.solid_capacity(&subs), c.solid_temperature(&subs), c.solid_energy) };
                    let cg = HeatCapacity(side.cap);
                    let latent = (Mass(f[Gas::Vapour as usize]) * LATENT_HEAT_VAPOUR).0;
                    let air = Energy(f[ENERGY] - latent);
                    // Into the solid, from the air.
                    let mut e = (Conductance(KEPT_H) * (Temperature(side.t) - ts)) * COARSE_DT;
                    // A generated world: what quiet ground (at the climate's
                    // ground temperature) would trade with the cell's
                    // background air (the lapse rate's) is the climate's own
                    // steady exchange, not counted, as at the 40 cm faces:
                    // background ground stays background.
                    if let (Some(g), Some(ground)) = (self.gen.as_ref(), bg_ground) {
                        let b = coarse_side(&g.bg[cell], 0, true, 0, w.ambient);
                        if b.cap > 0 { e -= (Conductance(KEPT_H) * (Temperature(b.t) - ground)) * COARSE_DT }
                    }
                    let shared = (air + held) / (cs + cg);
                    let e = toward(e, air - cg * shared);
                    if e.0 == 0 { continue }
                    if surface { c.skin += e } else { c.solid_energy += e }
                    self.coarse[cell][ENERGY] -= e.0;
                }}
                crate::chem::freeze_and_melt(&mut c, &subs);
                w.cells[i] = c;
                w.next[i] = c;
            }
        }
        self.pore_heat(w, bg_ground);
    }

    /// A 40 cm cell none of whose 10 cm cells carries air (all stone, say)
    /// holds only pore air, and that air touches its solids alone. At 10 cm
    /// a dense solid's pore gas takes its solid's temperature each tick
    /// (`chem`'s pore exchange); here the coarse cell's air does the same
    /// with its opaque solids' cores, the energy shared out by heat
    /// capacity. (Without it the pore air of stone placed at 400 °C fell to
    /// about 300 K in 200 ticks, its stone still at 400 °C, bug 135: the
    /// solids trade only across faces onto open cells, with those cells'
    /// air.) On a generated world the air's quiet offset from the ground
    /// (its background air against the climate's ground temperature) is
    /// kept, so quiet ground stays background. Exact and in brick order.
    fn pore_heat(&mut self, w: &mut World, bg_ground: Option<Temperature>) {
        let subs = &w.subs;
        for b in 0..w.bricks() {
            if !self.is_coarse[self.g_of(w, b)] { continue }
            let (ox, oy, oz) = w.brick_origin(b);
            for k in 0..(B / R).pow(3) {
                let c3 = [ox / R + k % (B / R), oy / R + k / (B / R) % (B / R), oz / R + k / (B / R).pow(2)];
                let Some(cell) = self.cidx_opt(c3[0], c3[1], c3[2]) else { continue };
                if self.covered(cell) { continue }
                let mut cores: Vec<(usize, i64)> = Vec::new();
                let (mut held, mut cs, mut open) = (0i64, 0i64, false);
                for kid in 0..KIDS {
                    let p = kid_xyz(c3, kid);
                    let i = w.idx(p[0], p[1], p[2]);
                    let c = &w.cells[i];
                    if transport::carries(c, subs) { open = true; break }
                    if !c.has_solid() || !c.opaque(subs) { continue }
                    let cc = c.core_capacity(subs).0;
                    if cc <= 0 { continue }
                    cores.push((i, cc));
                    held += c.solid_energy.0;
                    cs += cc;
                }
                if open || cores.is_empty() { continue }
                let f = &self.coarse[cell];
                let side = coarse_side(f, 0, true, 0, w.ambient);
                if side.cap <= 0 { continue }
                let cg = HeatCapacity(side.cap);
                let air = Energy(f[ENERGY] - (Mass(f[Gas::Vapour as usize]) * LATENT_HEAT_VAPOUR).0);
                let mut shared = (air + Energy(held)) / (HeatCapacity(cs) + cg);
                if let (Some(g), Some(ground)) = (self.gen.as_ref(), bg_ground) {
                    let q = coarse_side(&g.bg[cell], 0, true, 0, w.ambient);
                    if q.cap > 0 { shared = shared + (Temperature(q.t) - ground) }
                }
                // What the air gives its solids.
                let e = (air - cg * shared).0;
                if e == 0 { continue }
                self.coarse[cell][ENERGY] -= e;
                let (mut left, last) = (e, cores.len() - 1);
                for (n, &(i, cc)) in cores.iter().enumerate() {
                    let d = if n == last { left } else { (e as i128 * cc as i128 / cs as i128) as i64 };
                    left -= d;
                    w.cells[i].solid_energy.0 += d;
                    w.next[i].solid_energy.0 += d;
                }
            }
        }
    }

    /// The same for a kept solid air blows through (grass, leaves, twigs) in
    /// coarse cell `cell`: over its own surface, as at 10 cm
    /// (`chem::surface_h`), and then between its surface and its core.
    /// (Without it, straw in the sun warmed without end on a generated world,
    /// until it was taken for fuel near a fire, bug 85; and in a box, where
    /// what the night sky took from grass went straight to the air, the
    /// blades never cooled and the air got far too cold.)
    fn thin_heat(&mut self, c: &mut Cell, subs: &[Substance], cell: usize, open: i64, ambient: Temperature) {
        let s = &subs[c.substance as usize];
        let (ck, cc) = (c.skin_capacity(subs), c.core_capacity(subs));
        if ck.0 <= 0 { return }
        let side = coarse_side(&self.coarse[cell], 0, true, 0, ambient);
        if side.cap > 0 {
            let cg = HeatCapacity(side.cap);
            let air = Energy(self.coarse[cell][ENERGY] - (Mass(self.coarse[cell][Gas::Vapour as usize]) * LATENT_HEAT_VAPOUR).0);
            let g = crate::chem::surface_h(s.surface_per_volume, Temperature(side.t), ambient) as i128 * s.surface_per_volume as i128 * c.inner_surface_mm2(subs) as i128 / 1_000;
            // It warms or cools the air among the blades, and gets fresh air
            // only as fast as this mixes in: through its 10 cm cell's open
            // faces as at 10 cm (`transport`'s still and turbulent mixing)
            // and with the coarse wind through it. In still air a full
            // cell of grass (37 W/K over its blades) gets 0.6 W/K.
            let c3 = self.cxyz(cell).map(|v| v as i64);
            let through: i64 = (0..3).map(|axis| {
                let mut lo = c3;
                lo[axis] -= 1;
                (self.flow.cell_face(lo[0], lo[1], lo[2], axis).abs() + self.flow.cell_face(c3[0], c3[1], c3[2], axis).abs()) / 2
            }).sum();
            // µL a second, then µW/K (a cell of fresh air holds `per_cell` nJ/K,
            // less when it is warm and thin).
            let ticks = 1_000 / TICK.0;
            let fresh = (open * (STILL_MIX_UL + through * TURBULENT_MIX_NL_PER_MM_S / 1_000)) * ticks + through * FACE_MM2;
            let per_cell: i64 = (0..GASES).map(|k| (FRESH_AIR[k] * GAS_SPECIFIC_HEAT[k]).0).sum();
            let g_air = per_cell as i128 * fresh as i128 * ambient.0 as i128 / (CELL_VOLUME_ML as i128 * 1_000 * 1_000 * side.t.max(1) as i128);
            let g = if g + g_air > 0 { g * g_air / (g + g_air) } else { 0 };
            let e = (Conductance(g as i64) * (Temperature(side.t) - c.surface_temperature(subs))) * COARSE_DT;
            let e = toward(e, air - cg * ((air + c.skin) / (ck + cg)));
            c.skin += e;
            self.coarse[cell][ENERGY] -= e.0;
        }
        if cc.0 > 0 {
            let q = (crate::chem::blade_core(c, subs) * (c.surface_temperature(subs) - c.solid_temperature(subs))) * COARSE_DT;
            let q = toward(q, c.skin - ck * ((c.skin + c.solid_energy) / (ck + cc)));
            c.solid_energy += q;
            c.skin -= q;
        }
    }

    /// The gas room of coarse cell `c` of a coarse brick, ml.
    fn coarse_room(&self, w: &World, c: usize) -> i64 {
        if self.p.sparse { return self.geo[c].room }
        self.kids(w, c).iter().map(|&i| w.cells[i].gas_volume_ml(&w.subs)).sum()
    }

    // ───────────────────────────────────────────── a coarse step's end

    /// Called after each fine tick (its tallies booked).
    pub fn end_tick(&mut self, w: &mut World, books: &mut Books) {
        self.fine_cell_steps += (self.box_bricks() - self.coarse_bricks()) as u64 * BRICK_CELLS as u64;
        books.climate_thermal += core::mem::take(&mut self.to_climate);
        for (k, g) in core::mem::take(&mut self.to_climate_gas).into_iter().enumerate() { books.climate_gas[k] += g }
        // A purse full again is as none (no entry).
        let next = self.level_tick() + 1;
        self.purse.retain(|p| p.1 + SMALL_RISE.0 * ((next - p.2) as i64) < SMALL_RISE_FULL);
        self.sub += 1;
        if self.sub < SUBCYCLE { return }
        self.sub = 0;
        // Reflux: old + coarse fluxes + what the fine level moved across the edge.
        for c in 0..self.coarse.len() {
            if self.covered(c) { continue }
            for f in 0..NF {
                let v = self.coarse[c][f] + self.dc[c][f] + if self.p.reflux { self.register[c][f] } else { 0 };
                self.coarse[c][f] = v;
                if v < 0 && self.first_negative.is_none() { self.first_negative = Some((self.steps, c)) }
            }
            // Gas below 0 K (less energy than its vapour's latent heat) is as impossible.
            if self.coarse[c][ENERGY] < (Mass(self.coarse[c][Gas::Vapour as usize]) * LATENT_HEAT_VAPOUR).0 && self.first_negative.is_none() { self.first_negative = Some((self.steps, c)) }
        }
        self.kept_heat(w);
        books.record(&self.edge_tally);
        self.edge_tally = Tally::default();
        self.register.iter_mut().for_each(|r| *r = [0; NF]);
        self.pulled.iter_mut().for_each(|r| *r = [0; GASES]);
        self.dc.iter_mut().for_each(|r| *r = [0; NF]);
        // Restrict.
        self.restrict_cells(w, false);
        self.steps += 1;
        // A generated world: let go of quiet level bricks, cover what the margin wants.
        self.gen_step_end(w, books, true);
        // The running limits, read once here for this coarse step's regrid
        // and refining (the same phase on every peer).
        self.read_limits(w);
        if self.p.regrid_every > 0 && self.steps % self.p.regrid_every == 0 { self.regrid(w) }
        // Decision 10.2: fire refines ahead of itself, whatever the regrid
        // settings (a fixed patch, or no regrid) say.
        self.refine_near_fire(w);
        self.refine_held(w);
        self.gen_step_end(w, books, false);
        // The generator's cache of kept solids is derived: bounded by what
        // the levels cover (it is filled again as bricks are read).
        let bound = 4 * self.slots.len() + 65_536;
        if let Some(g) = w.gen.as_mut() { if g.cached() > bound { g.forget_all() } }
        self.evict_edits(w);
    }

    /// A generated world whose edit log has a store: the edit regions no
    /// resident or level brick is in, or next to, go back to their files
    /// (they are read again when a brick in them is). Changes no result.
    fn evict_edits(&self, w: &mut World) {
        let Some(g) = w.gen.as_deref() else { return };
        if !g.edits.stored() { return }
        let mut keep = std::collections::HashSet::new();
        for &k in w.index.keys.iter().chain(self.slots.keys.iter()) {
            let gk = g.gkey(k);
            for dy in -1..=1 { for dx in -1..=1 { keep.insert(crate::gen::region_of([gk[0] + dx, gk[1] + dy, gk[2]])); } }
        }
        w.gen.as_mut().unwrap().edits.evict_or_note(|r| keep.contains(&r));
    }

    // ───────────────────────────────────────────── regrid

    /// Which bricks the tags want at 10 cm now (and the ages updated).
    /// (Also which of them must be at 10 cm whatever the limits.)
    fn wanted(&mut self, w: &World) -> (Vec<bool>, Vec<bool>) {
        let nbk = self.box_bricks();
        let subs = &w.subs;
        let t = self.p.tags;
        let sides = self.sides(w);
        let mut tag = vec![false; nbk];
        let mut why = vec![0u8; nbk];
        let mut pinned = vec![false; nbk];
        let density = |m: i64, room: i64| if room > 0 { div_i128(m as i128 * 1_000, room as i128) as i64 } else { 0 };
        // The spreads are the air's. On the sparse pool the gas in the pores
        // of rock and soil (under a quarter of a cell's or coarse cell's
        // volume) doesn't count: it follows its solid, and its temperature,
        // from a few millilitres of gas, wanders by tens of kelvin.
        let open_fine = if self.p.sparse { CELL_VOLUME_ML / 4 } else { 1 };
        let open_coarse = if self.p.sparse { CELL_VOLUME_ML * KIDS as i64 / 4 } else { 1 };
        let soot = Gas::Soot as usize;
        for b in self.order(nbk) {
            if self.touched[b] { tag[b] = true; why[b] |= WHY_OTHER }
            if !self.is_coarse[b] {
                let s = w.index.slot(self.gkey(b)).expect("a refined brick is resident");
                let cells = &w.cells[s * BRICK_CELLS..(s + 1) * BRICK_CELLS];
                let (mut tmin, mut tmax, mut smin, mut smax) = (i64::MAX, i64::MIN, i64::MAX, i64::MIN);
                // (As `may_coarsen`: rigid ground, or standing as generated under coarse.)
                let rigid = self.p.sparse && cells.iter().any(|c| c.bonds != 0) && (self.rigid_ground(w, s) || self.stands_coarse_above(w, self.gkey(b)));
                for c in cells.iter() {
                    if c.bonds != 0 && !rigid { pinned[b] = true }
                    let room = c.gas_volume_ml(subs);
                    let fuel_solid = c.solid[VOLATILE].0 > 0 || c.solid[CHAR].0 > 0;
                    // Fuel gas enough to hold a flame sheet (not a plume's
                    // trace, far downwind).
                    let fuel_gas = crate::chem::flammable(c, subs);
                    if c.lit || c.flame.0 != 0 || fuel_gas
                        || (fuel_solid && (c.surface_temperature(subs) >= t.hot_solid || c.solid_temperature(subs) >= t.hot_solid)) {
                        tag[b] = true;
                        why[b] |= WHY_FLAME;
                    }
                    if room >= open_fine {
                        let tg = c.gas_temperature().0;
                        let s = density(c.gas[soot].0, room);
                        tmin = tmin.min(tg); tmax = tmax.max(tg); smin = smin.min(s); smax = smax.max(s);
                    }
                }
                if tmax > tmin && (tmax - tmin > t.t_spread || smax - smin > t.soot_spread) {
                    tag[b] = true;
                    if tmax - tmin > t.t_spread { why[b] |= WHY_HEAT }
                    if smax - smin > t.soot_spread { why[b] |= WHY_SMOKE }
                }
            }
        }
        // The fuel solids' own temperature per coarse cell where the rise
        // tag looks (a coarse brick's cells holding fuel): its hottest fuel
        // child's surface. The air over fuel warms and cools with the
        // weather; fuel warming up is the solid's (see `RISE_ABOVE_AMBIENT`).
        // A brick without cells keeps its solids as they were while it is
        // coarse: nothing there warms.
        let mut resident = vec![false; if w.index.full { 0 } else { nbk }];
        if !w.index.full { for s in 0..w.bricks() { resident[self.g_of(w, s)] = true } }
        let solid_t: Vec<Option<i64>> = (0..self.coarse.len()).map(|c| {
            let b = self.brick_of_coarse(c);
            if !self.is_coarse[b] || (self.p.sparse && !self.geo[c].fuel) { return None }
            if !w.index.full && !resident[b] { return None }
            self.kids(w, c).iter().map(|&i| &w.cells[i]).filter(|c| c.solid[VOLATILE].0 > 0 || c.solid[CHAR].0 > 0).map(|c| c.surface_temperature(subs).0).max()
        }).collect();
        let ambient = w.ambient.0;
        // Coarse cells: differences to face neighbours, and fuel warming up.
        for c in self.order(self.coarse.len()) {
            let b = self.brick_of_coarse(c);
            let c3 = self.cxyz(c);
            let me = &sides[c];
            if me.room >= open_coarse {
                for axis in 0..3 {
                    for dir in [-1i64, 1] {
                        let mut q = [c3[0] as i64, c3[1] as i64, c3[2] as i64];
                        q[axis] += dir;
                        if !q.iter().zip(self.nc).all(|(&v, m)| v >= 0 && (v as usize) < m) { continue }
                        let Some(nn) = self.cidx_opt(q[0] as usize, q[1] as usize, q[2] as usize) else { continue };
                        let o = &sides[nn];
                        if o.room < open_coarse { continue }
                        let heat = (me.t - o.t).abs() > t.t_spread;
                        let smoke = (density(self.coarse[c][soot], me.room) - density(self.coarse[nn][soot], o.room)).abs() > t.soot_spread;
                        if heat || smoke {
                            tag[b] = true;
                            if heat { why[b] |= WHY_HEAT }
                            if smoke { why[b] |= WHY_SMOKE }
                        }
                    }
                }
            }
            if self.is_coarse[b] {
                if let Some(ts) = solid_t[c] {
                    if ts - self.last_t[c] > t.rise && ts > ambient + RISE_ABOVE_AMBIENT { tag[b] = true; why[b] |= WHY_HEAT }
                }
            }
        }
        for c in 0..self.coarse.len() { self.last_t[c] = solid_t[c].unwrap_or(sides[c].t) }
        // What must be at 10 cm whatever the limits: a command's bricks, and
        // ground that no longer stands.
        let mut must = self.touched.clone();
        self.touched.fill(false);
        if self.p.sparse { for g in self.fallen_ground(w) { tag[g] = true; why[g] |= WHY_OTHER; must[g] = true } }
        // Buffer, then the hysteresis (near a limit, none and 1 regrid:
        // the ground behind the fire goes back to 40 cm sooner).
        let coarser = self.limit_now >= LimitNow::Coarser;
        let bf = if coarser { 0 } else { self.p.buffer };
        let keep = if coarser { 1 } else { self.p.keep.max(1) };
        let mut dil = vec![false; nbk];
        for b in 0..nbk {
            if !tag[b] { continue }
            let k = self.gkey(b);
            for dz in -bf..=bf { for dy in -bf..=bf { for dx in -bf..=bf {
                if let Some(s) = self.in_box([k[0] + dx, k[1] + dy, k[2] + dz]) { dil[s] = true }
            }}}
        }
        for b in 0..nbk { if dil[b] { self.age[b] = 0 } else { self.age[b] = self.age[b].saturating_add(1) } }
        let want: Vec<bool> = (0..nbk).map(|b| pinned[b] || self.age[b] < keep).collect();
        for b in 0..nbk {
            if pinned[b] { why[b] |= WHY_OTHER }
            if dil[b] && !tag[b] { why[b] |= WHY_BUFFER }
            if !dil[b] && want[b] { why[b] |= WHY_KEPT }
        }
        self.why = (0..nbk).filter(|&b| why[b] != 0).map(|b| (self.gkey(b), why[b])).collect();
        self.why.sort_unstable();
        (want, must)
    }

    /// Regrid now (at a coarse step's end).
    pub fn regrid(&mut self, w: &mut World) {
        assert_eq!(self.sub, 0, "a regrid falls between coarse steps");
        let (want_fine, must) = match &self.p.fixed { Some(f) => { let f = f.clone(); let _ = self.wanted(w); (f, Vec::new()) } None => self.wanted(w) };
        let want_coarse: Vec<bool> = want_fine.iter().map(|&f| !f).collect();
        let cap = self.limit_cap;
        self.set_coarse_within(w, &want_coarse, cap, &must);
    }

    /// The counts the running limits are of, now: resident bricks, level
    /// bricks, bricks inside the windows, windows (all hashed state).
    pub fn limit_counts(&self, w: &World) -> [usize; 4] {
        let win: usize = self.windows.iter().map(|[lo, hi]| (0..3).map(|a| (hi[a] - lo[a] + 1).max(0) as usize).product::<usize>()).sum();
        [w.bricks(), self.box_bricks(), win, self.windows.len()]
    }

    /// Reads the counts against [`Levels::limits`] (a sparse pool only; a
    /// whole box's cells are its box, whatever is refined): sets
    /// [`Levels::limit_now`] and [`Levels::limit_cap`].
    pub fn read_limits(&mut self, w: &World) {
        self.limit_held.clear();
        if !self.p.sparse { self.limit_now = LimitNow::Under; self.limit_cap = usize::MAX; return }
        let c = self.limit_counts(w);
        let l = &self.limits;
        // (The level bricks are a reading only, ruled 30 Dec: they grow with
        // air off the background, not with refining, bug 120.)
        let of = [l.resident, usize::MAX, l.window_bricks, l.windows];
        let full = (0..4).any(|i| c[i] >= of[i]);
        // (75 %: 4 × count against 3 × limit, in integers.)
        let near = (0..4).any(|i| c[i] as u128 * 4 >= of[i] as u128 * 3);
        self.limit_now = if full { LimitNow::Full } else if near { LimitNow::Coarser } else { LimitNow::Under };
        let others_full = (1..4).any(|i| c[i] >= of[i]);
        self.limit_cap = if others_full { l.resident.min(c[0]) } else { l.resident };
    }

    /// Whether the limit held a brick the fire or the tags wanted at 10 cm
    /// at the last coarse step's end (the stats line's "fire held back").
    pub fn held_by_limit(&self) -> bool { !self.limit_held.is_empty() }

    /// Holds the change `want` (by box brick, true: coarse) to the resident
    /// limit `cap`: the resident bricks after it (each refined brick and its
    /// ring) stay at most `cap`. A change that can't reach the cap is left
    /// as it is. Past it, what must be at 10 cm stays or goes there whatever
    /// the count (`must`, by box brick, may be empty; a brick with fire in
    /// it, or one that may not go coarse); every other
    /// brick at 10 cm after the change, refined now or to be, takes a share:
    /// each is given to its nearest fire (fires: bricks with fire within 2
    /// bricks of each other, by Chebyshev distance; bricks no fire is near
    /// share last), ranked there by distance and then key (z, y, x), and the
    /// fires take turns rank by rank, so the cap makes every fire coarser
    /// before it stops any one of them (a fire lit last gets its nearest
    /// bricks as soon as the oldest does). Bricks past the cap stay coarse
    /// (held: [`Levels::limit_held`]) or go coarse now.
    fn hold_at_limit(&mut self, w: &World, want: &mut [bool], cap: usize, must: &[bool]) {
        if cap == usize::MAX { return }
        let n = self.box_bricks();
        let refine = |b: usize, want: &[bool]| self.is_coarse[b] && !want[b];
        let cand = (0..n).filter(|&b| refine(b, want) && !must.get(b).copied().unwrap_or(false)).count();
        if cand == 0 { return }
        let r = self.p.ring.max(1);
        let side = (2 * r + 1) as usize;
        // (Cheap: each new 10 cm brick brings at most its ring.)
        if w.bricks() + cand * side * side * side <= cap { return }
        let nb = self.nb;
        let ring = |k: [i32; 3], out: &mut Vec<[i32; 3]>| {
            out.clear();
            for dz in -r..=r { for dy in -r..=r { for dx in -r..=r {
                let q = [k[0] + dx, k[1] + dy, k[2] + dz];
                if (0..3).all(|a| q[a] >= 0 && (q[a] as usize) < nb[a]) { out.push(q) }
            }}}
        };
        // Fixed at 10 cm (what must be, the flames' own bricks, what may
        // not go coarse), and the bricks that share what is left: the rest
        // of each fire's reach among them, so a fire's edge goes coarse
        // before another fire is stopped.
        let burning = self.fire_bricks(w);
        let mut flames = vec![false; n];
        for s in 0..w.bricks() { if burning[s] { flames[self.g_of(w, s)] = true } }
        // (A command's bricks at the last regrid stay to the next: a torch
        // lighting a fire keeps the brick it lights till it burns.)
        let commanded: std::collections::HashSet<[i32; 3]> = self.why.iter().filter(|(_, y)| y & WHY_OTHER != 0).map(|(k, _)| *k).collect();
        let mut fixed = Vec::new();
        let mut shared = Vec::new();
        for b in 0..n {
            if want[b] { continue }
            let m = must.get(b).copied().unwrap_or(false) || commanded.contains(&self.gkey(b));
            if self.is_coarse[b] { if m { fixed.push(b) } else { shared.push(b) } }
            else if m || flames[b] || !self.may_coarsen(w, b) { fixed.push(b) } else { shared.push(b) }
        }
        let mut res: std::collections::HashSet<[i32; 3]> = Default::default();
        let mut buf = Vec::new();
        for &b in &fixed { ring(self.gkey(b), &mut buf); res.extend(buf.iter().copied()) }
        let mut all = res.clone();
        for &b in &shared { ring(self.gkey(b), &mut buf); all.extend(buf.iter().copied()) }
        if all.len() <= cap { return }
        // The fires, each a cluster of fire bricks (and of bricks that must
        // be at 10 cm: a torch's, lighting one), in key order of its first.
        let mut fire: Vec<[i32; 3]> = burning.iter().enumerate().filter(|(_, &f)| f).map(|(s, _)| w.index.keys[s]).collect();
        fire.extend((0..n).filter(|&b| must.get(b).copied().unwrap_or(false)).map(|b| self.gkey(b)));
        fire.extend(commanded.iter().copied());
        fire.sort_unstable_by_key(|k| (k[2], k[1], k[0]));
        fire.dedup();
        let cheb = |a: [i32; 3], b: [i32; 3]| (0..3).map(|i| (a[i] - b[i]).abs()).max().unwrap_or(0);
        let mut of = vec![usize::MAX; fire.len()];
        let mut fires = 0;
        for i in 0..fire.len() {
            if of[i] != usize::MAX { continue }
            of[i] = fires;
            let mut stack = vec![i];
            while let Some(j) = stack.pop() {
                for k in 0..fire.len() { if of[k] == usize::MAX && cheb(fire[j], fire[k]) <= 2 { of[k] = fires; stack.push(k) } }
            }
            fires += 1;
        }
        // Each shared brick's fire and distance (no fire: after every fire).
        let mut per: Vec<Vec<(i32, i32, i32, i32, usize)>> = vec![Vec::new(); fires + 1];
        for &b in &shared {
            let k = self.gkey(b);
            let (d, f) = fire.iter().enumerate().map(|(i, &q)| (cheb(q, k), of[i])).min().unwrap_or((i32::MAX, fires));
            per[f].push((d, k[2], k[1], k[0], b));
        }
        for v in per.iter_mut() { v.sort_unstable() }
        let most = per.iter().map(|v| v.len()).max().unwrap_or(0);
        let mut kept = vec![false; n];
        for rank in 0..most {
            for v in &per {
                let Some(&(_, _, _, _, b)) = v.get(rank) else { continue };
                ring(self.gkey(b), &mut buf);
                let new = buf.iter().filter(|q| !res.contains(*q)).count();
                if res.len() + new <= cap { res.extend(buf.iter().copied()); kept[b] = true }
            }
        }
        for &b in &shared {
            if kept[b] { continue }
            want[b] = true;
            if self.is_coarse[b] { self.limit_held.push(self.gkey(b)) }
        }
    }

    /// Makes exactly the bricks in `want` coarse (those that may be): new
    /// coarse bricks fold into their coarse cells (already their sums), new
    /// refined ones are prolonged from the coarse level.
    pub fn set_coarse(&mut self, w: &mut World, want: &[bool]) { self.set_coarse_within(w, want, usize::MAX, &[]) }

    /// [`Levels::set_coarse`], the bricks it would refine held to the
    /// resident limit `cap` ([`Levels::hold_at_limit`]; `usize::MAX`: none)
    /// unless `must` says they must be at 10 cm.
    fn set_coarse_within(&mut self, w: &mut World, want: &[bool], cap: usize, must: &[bool]) {
        assert_eq!(self.sub, 0, "the levels change between coarse steps");
        // Never coarse within reach of a fire (decision 10.2), whatever is asked.
        let near = self.near_fire(w);
        let n = self.box_bricks();
        let mut want: Vec<bool> = (0..n).map(|b| want[b] && !near[b] && (self.is_coarse[b] || self.may_coarsen(w, b))).collect();
        self.hold_at_limit(w, &mut want, cap, must);
        if want == self.is_coarse { return }
        // A generated world: the ring round every refined brick is covered
        // (a brick the levels don't cover can't be resident).
        let mut n = n;
        if self.gen.is_some() {
            let r = self.p.ring.max(1);
            let mut add = std::collections::BTreeSet::new();
            for b in 0..n {
                if want[b] { continue }
                let k = self.slots.keys[b];
                for dz in -r..=r { for dy in -r..=r { for dx in -r..=r {
                    let q = [k[0] + dx, k[1] + dy, k[2] + dz];
                    if (0..3).all(|a| q[a] >= 0 && (q[a] as usize) < self.nb[a]) && self.slots.get(q).is_none() { add.insert((q[2], q[1], q[0])); }
                }}}
            }
            let add: Vec<[i32; 3]> = add.into_iter().map(|(z, y, x)| [x, y, z]).collect();
            // `track_all` appends a slot per key of `add`, in `add`'s order.
            self.track_all(w, &add);
            want.resize(want.len() + add.len(), true);
            n = self.slots.len();
        }
        self.regrids_changed += 1;
        for b in 0..n { if want[b] && !self.is_coarse[b] { if let Some(s) = w.index.slot(self.gkey(b)) { w.unfill_brick(s) } } }
        let refine: Vec<usize> = self.order(n).into_iter().filter(|&b| self.is_coarse[b] && !want[b]).collect();
        // New coarse bricks' cells: the exact sums of their children.
        self.restrict_cells(w, false);
        // Prolong reads only the coarse level, so the order doesn't matter.
        let sides = self.sides(w);
        if self.p.sparse {
            // New coarse bricks' kept solids, then the pool: refined bricks
            // and the ring around them.
            for b in 0..n { if want[b] && !self.is_coarse[b] { self.note_geo(w, b) } }
            self.repool(w, &want);
        }
        for b in refine { self.prolong_brick(w, b, &sides) }
        self.is_coarse = want;
        self.find_edges(w);
        self.set_skip(w);
    }

    /// Refines brick `b`: its kept solids, with its coarse cells' gas and
    /// gas energy prolonged into them.
    fn prolong_brick(&self, w: &mut World, b: usize, sides: &[CSide]) {
        let k = self.gkey(b);
        let (ox, oy, oz) = (k[0] as usize * B, k[1] as usize * B, k[2] as usize * B);
        let full_room = CELL_VOLUME_ML * KIDS as i64;
        let vap = Gas::Vapour as usize;
        let latent = |m: i64| (Mass(m) * LATENT_HEAT_VAPOUR).0;
        let subs = w.subs.clone();
        for k in 0..CPB * CPB * CPB {
            let c3 = [ox / R + k % CPB, oy / R + k / CPB % CPB, oz / R + k / (CPB * CPB)];
            let c = self.cidx(c3[0], c3[1], c3[2]);
            let kids = self.kids(w, c);
            let rooms: [i64; KIDS] = core::array::from_fn(|j| w.cells[kids[j]].gas_volume_ml(&subs));
            let gc = [c3[0] * R, c3[1] * R, c3[2] * R];
            // The value of each field: gases, then the gas's sensible heat
            // (its whole energy in the unphysical case of less than its
            // vapour's latent heat, shared flat).
            let sensible = |f: &Fields| f[ENERGY] - latent(f[vap]);
            let raw = sensible(&self.coarse[c]) < 0;
            let value = |c: usize, f: usize| if f < GASES { self.coarse[c][f] } else { sensible(&self.coarse[c]) };
            let flat = raw || sides[c].room != full_room || rooms.iter().any(|&r| r != CELL_VOLUME_ML);
            let mut out = [[0i64; KIDS]; NF];
            for f in 0..NF {
                let p = if raw && f == ENERGY { self.coarse[c][ENERGY] } else { value(c, f) };
                out[f] = if flat { share_by_room(p, &rooms, gc, f) } else {
                    let mut nb = [(None, None); 3];
                    for a in 0..3 {
                        let get = |dir: i64| {
                            let mut q = [c3[0] as i64, c3[1] as i64, c3[2] as i64];
                            q[a] += dir;
                            if !q.iter().zip(self.nc).all(|(&v, m)| v >= 0 && (v as usize) < m) { return None }
                            let nn = self.cidx_opt(q[0] as usize, q[1] as usize, q[2] as usize)?;
                            (sides[nn].room == full_room && (f < GASES || sensible(&self.coarse[nn]) >= 0)).then(|| value(nn, f))
                        };
                        nb[a] = (get(-1), get(1));
                    }
                    prolong(p, nb, gc, f, Remainder::Fair)
                };
            }
            for j in 0..KIDS {
                let i = kids[j];
                let mut cell = w.cells[i];
                for g in 0..GASES { cell.gas[g] = Mass(out[g][j]) }
                cell.energy = Energy(if raw { out[ENERGY][j] } else { out[ENERGY][j] + latent(out[vap][j]) });
                w.cells[i] = cell;
                w.next[i] = cell;
            }
            debug_assert!((0..GASES).all(|f| out[f].iter().sum::<i64>() == self.coarse[c][f]));
        }
    }

    // ───────────────────────────────────────────── books, hash, checks

    /// The totals with the coarse level: a coarse brick's gas and gas energy
    /// are its coarse cells' (old, plus the register mid-step), not its ghosts'.
    pub fn adjust_totals(&self, w: &World, t: &mut Totals) {
        // A sparse pool's coarse bricks without cells: their kept solids.
        for kept in w.kept.values() { kept.each(|c, n| t.add_n(c, &w.subs, n)) }
        // A generated world counts what differs from the generated world:
        // each level brick's kept solids (resident ones are in the pool's
        // cells) and coarse air, less its generated cells; the bricks the
        // levels don't cover differ only by their edits.
        if let Some(g) = &self.gen {
            for (s, k) in self.slots.keys.iter().enumerate() {
                if w.index.slot(*k).is_none() { add_totals(t, &g.kept_totals[s], 1) }
                add_totals(t, &g.gen_totals[s], -1);
            }
            add_totals(t, &g.untracked, 1);
        }
        if !self.any_coarse() { return }
        for b in 0..w.bricks() {
            if !self.is_coarse[self.g_of(w, b)] { continue }
            for c in &w.cells[b * BRICK_CELLS..(b + 1) * BRICK_CELLS] {
                t.thermal -= c.energy.0 as i128;
                for k in 0..GASES { t.gas_mass[k] -= c.gas[k].0 as i128; t.chemical -= (c.gas[k] * GAS_CHEMICAL[k]).0 as i128 }
            }
        }
        for (c, f) in self.coarse.iter().enumerate() {
            if self.covered(c) { continue }
            let r = if self.p.reflux { self.register[c] } else { [0; NF] };
            t.thermal += (f[ENERGY] + r[ENERGY]) as i128;
            for k in 0..GASES {
                t.gas_mass[k] += (f[k] + r[k]) as i128;
                t.chemical += (Mass(f[k] + r[k]) * GAS_CHEMICAL[k]).0 as i128;
            }
        }
    }

    /// The first uncovered coarse cell holding a negative amount, or gas
    /// with less energy than its vapour's latent heat (below 0 K), as the
    /// coarse step will leave it so far (its own change `dc` and the
    /// register so far, as the reflux sums them); or the first found after
    /// any coarse step.
    pub fn first_impossible(&self) -> Option<usize> {
        if let Some((_, c)) = self.first_negative { return Some(c) }
        (0..self.coarse.len()).find(|&c| !self.covered(c) && {
            let now: [i64; NF] = core::array::from_fn(|f| self.coarse[c][f] + self.dc[c][f] + if self.p.reflux { self.register[c][f] } else { 0 });
            now.iter().any(|&v| v < 0) || now[ENERGY] < (Mass(now[Gas::Vapour as usize]) * LATENT_HEAT_VAPOUR).0
        })
    }

    /// Each gas's mass and the gas's heat in coarse cell `c` as the coarse
    /// step will leave it so far (its own change `dc` and the register in).
    fn live(&self, c: usize) -> Fields { core::array::from_fn(|f| self.coarse[c][f] + self.dc[c][f] + if self.p.reflux { self.register[c][f] } else { 0 }) }

    /// Whether coarse cell `c` holds any gas now: heat given to one that
    /// doesn't (rock, a cell full of water) could never come out again.
    fn has_gas(&self, c: usize) -> bool { self.live(c)[..GASES].iter().any(|&m| m != 0) }

    /// The first uncovered coarse cell holding heat but no gas, and the
    /// heat (µJ): as `world::stranded` for a grid cell.
    pub fn first_stranded(&self) -> Option<(usize, i64)> {
        (0..self.coarse.len()).find_map(|c| { let h = self.live(c)[ENERGY]; (h != 0 && !self.covered(c) && !self.has_gas(c)).then_some((c, h)) })
    }

    /// A hash of the level state (folded into `Sim::hash` while any brick is coarse).
    pub fn hash(&self) -> u64 {
        let mut h = Hasher::new(self.steps ^ self.sub << 56);
        let (bricks, cells) = (self.brick_order(), self.cell_order());
        for (i, &b) in bricks.iter().enumerate() { if self.is_coarse[b] { h.u64(i as u64) } }
        for &b in &bricks { h.u64(self.age[b] as u64) }
        for &c in &cells {
            if self.covered(c) { continue }
            for f in 0..NF { h.u64(self.coarse[c][f] as u64); h.u64(self.register[c][f] as u64); h.u64(self.dc[c][f] as u64) }
            for k in 0..GASES { h.u64(self.pulled[c][k] as u64) }
        }
        for &c in &cells { h.u64(self.last_t[c] as u64) }
        for &b in &bricks { for a in self.flow.vel[b] { h.u64(a as u64) } }
        for &b in &bricks { h.u64(self.flow.pressure[b] as u64) }
        debug_assert!(self.bg_flow.as_ref().is_none_or(|bf| bf.vel.len() == self.flow.vel.len()), "the background flow's blocks as the flow's");
        if let Some(bf) = self.bg_flow.as_ref().filter(|bf| bf.vel.len() == self.flow.vel.len()) {
            for &b in &bricks { for a in bf.vel[b] { h.u64(a as u64) } h.u64(bf.pressure[b] as u64) }
            h.u64(bf.wind[0] as u64); h.u64(bf.wind[1] as u64);
        }
        // What the coarse flow's derived data was worked out from (at the
        // coarse step's start: until the next, the shut box sides and the
        // exposure a window reads are from it).
        let key = &self.flow.exposure.key;
        if key.0.len() == self.flow.slots.len() && !key.0.is_empty() {
            h.u64(1);
            for &b in &bricks { h.u64(key.0[b] as u64); for a in key.1[b] { h.u64(a as u64) } }
            // (And the leaves a window reads its wind's shelter from.)
            let leaf = &self.flow.exposure.leaf;
            if !leaf.is_empty() { for &b in &bricks { for l in &leaf[b * CC..(b + 1) * CC] { h.u64(*l) } } }
        }
        // A generated world: which bricks the levels cover.
        if self.gen.is_some() {
            h.u64(bricks.len() as u64);
            for &b in &bricks { for v in self.slots.keys[b] { h.u64(v as u64) } h.u64(self.touched[b] as u64) }
            // What the edited bricks the levels don't cover add to the books (saved, not derived).
            for v in self.gen.as_ref().unwrap().untracked.words() { h.u64(v as u64); h.u64((v >> 64) as u64) }
            // Small sources' purses that aren't full (saved, not derived;
            // none, as before they were, adds nothing).
            if !self.purse.is_empty() {
                h.u64(self.purse.len() as u64);
                for (k, held, at) in &self.purse { for v in k { h.u64(*v as u64) } h.u64(*held as u64); h.u64(*at) }
            }
        }
        // A sparse pool's window (a whole box's is the whole box: no change).
        let whole = [[0; 3], [self.nb[0] as i32 - 1, self.nb[1] as i32 - 1, self.nb[2] as i32 - 1]];
        if self.p.sparse && self.windows != [whole] { h.u64(self.windows.len() as u64); for k in self.windows.iter().flatten().flatten() { h.u64(*k as u64) } }
        // The bricks waiting to be refined at the coarse step's end (bug 98).
        let soon = self.waiting();
        if !soon.is_empty() { h.u64(soon.len() as u64); for k in soon.iter().flatten() { h.u64(*k as u64) } }
        h.finish()
    }

    /// The level bricks waiting to be refined at the coarse step's end
    /// (`refine_soon`, a set), in key order (z, y, x).
    pub fn waiting(&self) -> Vec<[i32; 3]> {
        let mut v: Vec<[i32; 3]> = self.refine_soon.iter().copied().filter(|&k| self.slot_of(k).is_some()).collect();
        v.sort_unstable_by_key(|k| (k[2], k[1], k[0]));
        v.dedup();
        v
    }

    /// [`Levels::waiting`] as bytes (WO31 bug 98: a load forgot them): how
    /// many, then each key's x, y, z.
    pub fn export_waiting(&self, out: &mut Vec<u8>) {
        let soon = self.waiting();
        out.extend_from_slice(&(soon.len() as u64).to_le_bytes());
        for k in soon.iter().flatten() { out.extend_from_slice(&k.to_le_bytes()) }
    }

    /// [`Levels::export_waiting`] read back, or why the bytes aren't bricks
    /// these levels could be waiting to refine: never panics. At most one a
    /// level brick, each a level brick in the box, in key order, none twice.
    pub fn try_import_waiting(&mut self, bytes: &[u8]) -> Result<(), String> {
        let mut r = Rd::new(bytes);
        let n = r.u64();
        r.ok()?;
        if n > self.slots.len() as u64 { return Err(format!("{n} bricks waiting to be refined, for {} level bricks", self.slots.len())) }
        let n = r.count(n, WAITING_BYTES, "bricks waiting to be refined");
        r.ok()?;
        let mut soon: Vec<[i32; 3]> = Vec::with_capacity(n);
        for _ in 0..n {
            let k: [i32; 3] = core::array::from_fn(|_| i32::from_le_bytes(r.take()));
            r.ok()?;
            if !(0..3).all(|a| k[a] >= 0 && (k[a] as usize) < self.nb[a]) { return Err(format!("a brick waiting to be refined {k:?} outside the box")) }
            if self.slot_of(k).is_none() { return Err(format!("a brick waiting to be refined {k:?} that isn't a level brick")) }
            if soon.last().is_some_and(|l| (l[2], l[1], l[0]) >= (k[2], k[1], k[0])) { return Err("bricks waiting to be refined out of order, or one twice".into()) }
            soon.push(k);
        }
        self.refine_soon = soon;
        Ok(())
    }

    /// [`Levels::purse`] as bytes: how many, then each entry's top coarse
    /// cell (x, y, z), what it holds and the level tick it was filled to.
    pub fn export_purse(&self, out: &mut Vec<u8>) {
        out.extend_from_slice(&(self.purse.len() as u64).to_le_bytes());
        for (k, held, at) in &self.purse {
            for v in k { out.extend_from_slice(&v.to_le_bytes()) }
            out.extend_from_slice(&held.to_le_bytes());
            out.extend_from_slice(&at.to_le_bytes());
        }
    }

    /// [`Levels::export_purse`] read back, or why the bytes aren't purses
    /// these levels could hold: never panics. At most one a coarse cell of
    /// the box, in the box, in cell order, none twice; each holding less
    /// than a full purse and no less than nothing, filled to a tick no later
    /// than now and recent enough not to be full again.
    pub fn try_import_purse(&mut self, bytes: &[u8]) -> Result<(), String> {
        let mut r = Rd::new(bytes);
        let n = r.u64();
        r.ok()?;
        let cells = (self.nc[0] * self.nc[1] * self.nc[2]) as u64;
        if n > cells { return Err(format!("{n} small sources' purses, for {cells} coarse cells")) }
        let n = r.count(n, PURSE_BYTES, "small sources' purses");
        r.ok()?;
        let now = self.level_tick();
        let mut purse: Vec<([u16; 3], i64, u64)> = Vec::with_capacity(n);
        for _ in 0..n {
            let k: [u16; 3] = core::array::from_fn(|_| u16::from_le_bytes(r.take()));
            let held = i64::from_le_bytes(r.take());
            let at = u64::from_le_bytes(r.take());
            r.ok()?;
            if !(0..3).all(|a| (k[a] as usize) < self.nc[a]) { return Err(format!("a small source's purse at {k:?} outside the box")) }
            if purse.last().is_some_and(|l| (l.0[2], l.0[1], l.0[0]) >= (k[2], k[1], k[0])) { return Err("small sources' purses out of order, or one twice".into()) }
            if !(0..SMALL_RISE_FULL).contains(&held) { return Err(format!("a small source's purse holding {held} µJ, of at most {SMALL_RISE_FULL}")) }
            if at > now { return Err(format!("a small source's purse filled to tick {at}, after now ({now})")) }
            // (Let go at a tick's end once it would be full by the next: the
            // level's count is then one on, so a kept one is short still.)
            if held as i128 + SMALL_RISE.0 as i128 * (now - at) as i128 >= SMALL_RISE_FULL as i128 { return Err(format!("a small source's purse filled to tick {at} that would be full again by now ({now})")) }
            purse.push((k, held, at));
        }
        self.purse = purse;
        Ok(())
    }

    // ───────────────────────────────────────────── checkpoints

    /// What the coarse flow's derived data was last worked out from (each
    /// block's openness and open areas, at the coarse step's start), as
    /// bytes, in brick order: none before the first coarse step.
    ///
    /// Within a coarse step, bricks covered since its start have no key
    /// until the next, and the window's flow sees the coarse flow without
    /// them: each is then written as [`NEW_SINCE_KEY`] (WO31 bug 96).
    pub fn export_flow_key(&self, out: &mut Vec<u8>) {
        let key = &self.flow.exposure.key;
        if let Some(ks) = self.flow.key_slots_since().filter(|_| self.sub != 0) {
            out.extend_from_slice(&(self.flow.slots.len() as u64).to_le_bytes());
            for b in self.brick_order() {
                match ks.get(self.slots.keys[b]) {
                    Some(i) => { out.push(key.0[i] as u8); for a in key.1[i] { out.push(a as u8) } }
                    None => out.extend_from_slice(&[NEW_SINCE_KEY, 0, 0, 0, 0, 0, 0]),
                }
            }
            return;
        }
        let n = if key.0.len() == self.flow.slots.len() { key.0.len() } else { 0 };
        out.extend_from_slice(&(n as u64).to_le_bytes());
        if n == 0 { return }
        for b in self.brick_order() { out.push(key.0[b] as u8); for a in key.1[b] { out.push(a as u8) } }
    }

    /// The coarse flow a window's fine flow sees beyond its sides until the
    /// next coarse step (`FlowEdge::coarse`), worked out again at a load:
    /// as of the coarse step's start, so without the bricks covered since
    /// (WO31 bug 96: with them, and with no key, a load played on otherwise).
    pub fn window_coarse_flow(&self) -> CoarseFlow {
        let f = &self.flow;
        let Some(ks) = f.key_slots_since().filter(|_| self.sub != 0) else { return f.clone() };
        let Some(at) = ks.keys.iter().map(|k| f.slots.get(*k)).collect::<Option<Vec<usize>>>() else { return f.clone() };
        if at.iter().any(|&b| b >= f.vel.len() || b >= f.pressure.len()) { return f.clone() }
        let mut e = CoarseFlow { n: f.n, vel: at.iter().map(|&b| f.vel[b]).collect(), pressure: at.iter().map(|&b| f.pressure[b]).collect(), wind: f.wind, slots: ks.clone(), exposure: CoarseExposure::default() };
        let key = &f.exposure.key;
        e.derive(&key.0, &key.1);
        if f.exposure.leaf.len() == f.slots.len() * CC {
            let leaf: Vec<u64> = at.iter().flat_map(|&b| f.exposure.leaf[b * CC..(b + 1) * CC].iter().copied()).collect();
            e.shade(&leaf);
        }
        e
    }

    /// The leaves the wind's shelter was last worked out from (at the coarse
    /// step's start) as bytes: how many blocks have any, then each one's
    /// place in brick order and its coarse cells' ([`leaf_layers`]).
    pub fn export_leaves(&self, out: &mut Vec<u8>) {
        let leaf = &self.flow.exposure.leaf;
        if leaf.len() != self.flow.slots.len() * CC { out.extend_from_slice(&0u64.to_le_bytes()); return }
        let with: Vec<(usize, usize)> = self.brick_order().into_iter().enumerate().filter(|&(_, b)| leaf[b * CC..(b + 1) * CC].iter().any(|&v| v != 0)).collect();
        out.extend_from_slice(&(with.len() as u64).to_le_bytes());
        for (k, b) in with {
            out.extend_from_slice(&(k as u32).to_le_bytes());
            for v in &leaf[b * CC..(b + 1) * CC] { out.extend_from_slice(&v.to_le_bytes()) }
        }
    }

    /// [`Levels::export_leaves`] read back.
    pub fn import_leaves(&mut self, bytes: &[u8]) { self.try_import_leaves(bytes).unwrap_or_else(|e| panic!("{e}")) }

    /// [`Levels::import_leaves`], or why the bytes aren't these levels'
    /// leaves: never panics. At most one block a level brick, each named
    /// once, in brick order, as `export_leaves` writes them; any layers
    /// (each 16 bits, as [`leaf_layers`] makes them).
    pub fn try_import_leaves(&mut self, bytes: &[u8]) -> Result<(), String> {
        let order = self.brick_order();
        let mut r = Rd::new(bytes);
        let n = r.u64();
        r.ok()?;
        if n > order.len() as u64 { return Err(format!("{n} blocks of leaves, for {} level bricks", order.len())) }
        let n = r.count(n, LEAF_BLOCK_BYTES, "blocks of leaves");
        r.ok()?;
        let mut leaf = vec![0u64; self.flow.slots.len() * CC];
        let mut last = None;
        for _ in 0..n {
            let k = u32::from_le_bytes(r.take()) as usize;
            let layers: [u64; CC] = core::array::from_fn(|_| r.u64());
            r.ok()?;
            if k >= order.len() { return Err(format!("leaves for level brick {k} of {}", order.len())) }
            if last.is_some_and(|l| l >= k) { return Err("blocks of leaves out of order".into()) }
            last = Some(k);
            let b = order[k];
            if (b + 1) * CC > leaf.len() { return Err("leaves for a block the coarse flow doesn't hold".into()) }
            leaf[b * CC..(b + 1) * CC].copy_from_slice(&layers);
        }
        self.flow.shade(&leaf);
        Ok(())
    }

    /// The refined bricks' coarse cells whose background air and [`Geo`] are
    /// not what their solids would give now: both are noted when a brick
    /// turns fine and stay so while its solids grow or burn, and the coarse
    /// cells beside them are read against that. How many, then each one's
    /// place in brick order and what is noted (a load works out the rest).
    pub fn export_noted(&self, w: &World, out: &mut Vec<u8>) {
        let at = out.len();
        out.extend_from_slice(&0u64.to_le_bytes());
        let (Some(gen), mut n) = (self.gen.as_ref(), 0u64) else { return };
        for (k, b) in self.brick_order().into_iter().enumerate() {
            if self.is_coarse[b] { continue }
            for j in 0..CC {
                let (c, bg) = (b * CC + j, gen.bg[b * CC + j]);
                let g = self.geo[c];
                if (bg, g) == self.bg_geo(w, self.cxyz(c)) { continue }
                n += 1;
                out.extend_from_slice(&((k * CC + j) as u32).to_le_bytes());
                for v in bg { out.extend_from_slice(&v.to_le_bytes()) }
                for v in [g.room as u64, g.permeable as u64, g.drag as u64, g.fuel as u64, g.leaf, g.open, g.pores] { out.extend_from_slice(&v.to_le_bytes()) }
            }
        }
        out[at..at + 8].copy_from_slice(&n.to_le_bytes());
    }

    /// [`Levels::export_noted`] read back, over what the load worked out.
    pub fn import_noted(&mut self, bytes: &[u8], subs: &[crate::substance::Substance]) { self.try_import_noted(bytes, subs).unwrap_or_else(|e| panic!("{e}")) }

    /// [`Levels::import_noted`], or why the bytes aren't what these levels
    /// noted: never panics. A generated world's only; at most one entry a
    /// coarse cell of a refined level brick, in order, as `export_noted`
    /// writes them; its background air's amounts as a coarse cell's
    /// (`coarse_amount`), its [`Geo`] one `bg_geo` could make
    /// ([`geo_out_of_bounds`], against `subs`: the world's), and its two
    /// flags 0 or 1.
    pub fn try_import_noted(&mut self, bytes: &[u8], subs: &[crate::substance::Substance]) -> Result<(), String> {
        let order = self.brick_order();
        let mut r = Rd::new(bytes);
        let n = r.u64();
        r.ok()?;
        if n == 0 { return Ok(()) }
        if self.gen.is_none() { return Err("noted coarse cells in a world that isn't generated".into()) }
        let cells = order.len() * CC;
        if n > cells as u64 { return Err(format!("{n} noted coarse cells, for {cells} level cells")) }
        let n = r.count(n, NOTED_BYTES, "noted coarse cells");
        r.ok()?;
        let mut last = None;
        for _ in 0..n {
            let at = u32::from_le_bytes(r.take()) as usize;
            let bg: Fields = core::array::from_fn(|f| { let v = r.i64(); coarse_amount(&mut r, f, v) });
            let v: [u64; 7] = core::array::from_fn(|_| r.u64());
            r.ok()?;
            if at >= cells { return Err(format!("a noted coarse cell {at} of {cells}")) }
            if last.is_some_and(|l| l >= at) { return Err("noted coarse cells out of order".into()) }
            last = Some(at);
            let b = order[at / CC];
            if self.is_coarse[b] { return Err("a noted coarse cell in a level brick that isn't refined".into()) }
            if v[1] > 1 || v[3] > 1 { return Err("a noted coarse cell's flag neither 0 nor 1".into()) }
            if v[0] > i64::MAX as u64 || v[2] > i64::MAX as u64 { return Err("a noted coarse cell's gas room or drag out of bounds".into()) }
            let g = Geo { room: v[0] as i64, permeable: v[1] != 0, drag: v[2] as i64, fuel: v[3] != 0, leaf: v[4], open: v[5], pores: v[6] };
            if let Some(why) = geo_out_of_bounds(&g, subs) { return Err(why) }
            let c = b * CC + at % CC;
            let gen = self.gen.as_mut().expect("generated");
            if c >= gen.bg.len() || c >= self.geo.len() { return Err("a noted coarse cell the levels don't hold".into()) }
            gen.bg[c] = bg;
            self.geo[c] = g;
        }
        Ok(())
    }

    /// A generated world's background flow (`bg_flow`) as bytes, in brick
    /// order: its wind, then each block's velocity and pressure (none
    /// without one).
    pub fn export_bg_flow(&self, out: &mut Vec<u8>) {
        let order = self.brick_order();
        debug_assert!(self.bg_flow.as_ref().is_none_or(|bf| bf.vel.len() == self.flow.vel.len()), "the background flow's blocks as the flow's");
        let bf = self.bg_flow.as_ref().filter(|bf| bf.vel.len() == self.flow.vel.len() && !order.is_empty());
        let n = if bf.is_some() { order.len() } else { 0 };
        out.extend_from_slice(&(n as u64).to_le_bytes());
        let Some(bf) = bf else { return };
        let mut put = |v: i64| out.extend_from_slice(&v.to_le_bytes());
        put(bf.wind[0]); put(bf.wind[1]);
        for b in order { for a in bf.vel[b] { put(a as i64) } put(bf.pressure[b]) }
    }

    /// A save without the background flow (from before it): it starts as
    /// the coarse flow, which is the background's own wherever the air is
    /// at its background (from still air, it would lag the wind for some
    /// ten coarse steps, and the netting cancel little meanwhile).
    pub fn seed_bg_flow(&mut self) {
        if let Some(bf) = self.bg_flow.as_mut() {
            bf.vel = self.flow.vel.clone();
            bf.pressure = self.flow.pressure.clone();
            bf.wind = self.flow.wind;
            bf.slots = self.flow.slots.clone();
        }
    }

    /// [`Levels::export_bg_flow`]'s bytes back.
    pub fn import_bg_flow(&mut self, bytes: &[u8]) { self.try_import_bg_flow(bytes).unwrap_or_else(|e| panic!("{e}")) }

    /// [`Levels::import_bg_flow`], or why the bytes don't fit these
    /// levels: never panics.
    pub fn try_import_bg_flow(&mut self, bytes: &[u8]) -> Result<(), String> {
        let mut r = Rd::new(bytes);
        let n = r.u64();
        r.ok()?;
        if n == 0 { return Ok(()) }
        let order = self.brick_order();
        let Some(bf) = self.bg_flow.as_mut() else { return Ok(()) };
        if n != order.len() as u64 || bf.vel.len() != order.len() || bf.pressure.len() != order.len() { return Err(format!("the background flow's {n} blocks as saved, for {} level bricks", order.len())) }
        // (Its wind, then four words a block.)
        if (r.left() as u64) / 32 < n || r.left() - 32 * (n as usize) < 16 { return Err("the background flow ends early".into()) }
        bf.wind = [r.i64(), r.i64()];
        if bf.wind.iter().any(|v| v.unsigned_abs() > crate::flow::MAX_WIND as u64) { r.ok()?; return Err("a background wind out of bounds".into()) }
        for b in order { bf.vel[b] = core::array::from_fn(|_| r.speed()); bf.pressure[b] = r.pressure() }
        r.ok()
    }

    /// The coarse flow's derived data from [`Levels::export_flow_key`]'s
    /// bytes, worked out as it was (the same shut box sides, exposure and
    /// coarse correction as before the save). The bytes it read.
    pub fn import_flow_key(&mut self, bytes: &[u8]) -> usize { self.try_import_flow_key(bytes).unwrap_or_else(|e| panic!("{e}")) }

    /// [`Levels::import_flow_key`], or why the bytes don't fit these
    /// levels: never panics.
    pub fn try_import_flow_key(&mut self, bytes: &[u8]) -> Result<usize, String> {
        let Some(n) = bytes.get(..8) else { return Err("the coarse flow's key ends early".into()) };
        let n = u64::from_le_bytes(n.try_into().expect("8 bytes"));
        if n == 0 { return Ok(8) }
        if n != self.flow.slots.len() as u64 { return Err(format!("the coarse flow's {n} blocks as saved, for {} level bricks", self.flow.slots.len())) }
        let n = n as usize;
        if (bytes.len() - 8) / 7 < n { return Err("the coarse flow's key ends early".into()) }
        let (mut open, mut area) = (vec![false; n], vec![[0i64; 6]; n]);
        let mut since = vec![false; n];
        for (k, b) in self.brick_order().into_iter().enumerate() {
            let r = &bytes[8 + k * 7..8 + k * 7 + 7];
            if r[0] > NEW_SINCE_KEY { return Err(format!("a coarse flow block's openness {} (0, 1, or {NEW_SINCE_KEY}: covered since the key)", r[0])) }
            since[b] = r[0] == NEW_SINCE_KEY;
            open[b] = r[0] == 1;
            for a in 0..6 { area[b][a] = r[1 + a] as i64 }
        }
        if !since.iter().any(|&v| v) { self.flow.derive(&open, &area); return Ok(8 + n * 7) }
        if self.sub == 0 { return Err("bricks covered since the coarse flow's key at a coarse step's boundary".into()) }
        // Some covered since the coarse step's start (WO31 bug 96): the key
        // and what it gives over the others, as the running world has it
        // (the bricks covered since have none: no shut box side).
        let keep: Vec<usize> = self.brick_order().into_iter().filter(|&b| !since[b]).collect();
        let ks = std::sync::Arc::new(Slots::of(self.flow.slots.nb, keep.iter().map(|&b| self.slots.keys[b]).collect()));
        let mut e = CoarseFlow { n: self.flow.n, vel: Vec::new(), pressure: Vec::new(), wind: self.flow.wind, slots: ks.clone(), exposure: CoarseExposure::default() };
        e.derive(&keep.iter().map(|&b| open[b]).collect::<Vec<_>>(), &keep.iter().map(|&b| area[b]).collect::<Vec<_>>());
        let x = core::mem::take(&mut e.exposure);
        let fx = &mut self.flow.exposure;
        fx.dist = (0..n).map(|b| ks.get(self.slots.keys[b]).map_or(EXPOSE_REACH_C as u8, |i| x.dist[i])).collect();
        fx.shut = (0..n).map(|b| ks.get(self.slots.keys[b]).map_or(0, |i| x.shut[i])).collect();
        (fx.key, fx.key_slots, fx.agg) = (x.key, x.key_slots, x.agg);
        Ok(8 + n * 7)
    }

    /// The level state as bytes (appended to a checkpoint).
    pub fn export(&self, out: &mut Vec<u8>) {
        let mut put = |v: i64| out.extend_from_slice(&v.to_le_bytes());
        let p = &self.p;
        put(p.reflux as i64); put(p.regrid_every as i64); put(p.keep as i64); put(p.buffer as i64);
        // (The third was the fuel-gas tag, now `chem::flammable`: kept as 0.)
        for v in [p.tags.t_spread, p.tags.soot_spread, 0, p.tags.rise, p.tags.hot_solid.0] { put(v) }
        match &p.fixed { None => put(-1), Some(f) => { put(f.len() as i64); for &v in f { put(v as i64) } } }
        match p.order { Order::Canonical => { put(0); put(0) } Order::Reverse => { put(1); put(0) } Order::Shuffled(s) => { put(2); put(s as i64) } }
        put(self.sub as i64); put(self.steps as i64);
        if self.gen.is_some() { self.export_gen(out); return }
        let mut put = |v: i64| out.extend_from_slice(&v.to_le_bytes());
        let (bricks, cells) = (self.brick_order(), self.cell_order());
        for &b in &bricks { put(self.is_coarse[b] as i64) }
        for &b in &bricks { put(self.age[b] as i64) }
        for &b in &bricks { put(self.touched[b] as i64) }
        for &c in &cells {
            for f in 0..NF { put(self.coarse[c][f]); put(self.register[c][f]); put(self.dc[c][f]) }
            for k in 0..GASES { put(self.pulled[c][k]) }
            put(self.last_t[c]);
        }
        let t = &self.edge_tally;
        put(t.energy_in); for v in t.gas_in { put(v) } put(t.radiation_in); put(t.radiation_out);
        for &b in &bricks { for a in self.flow.vel[b] { put(a as i64) } }
        for &b in &bricks { put(self.flow.pressure[b]) }
        put(self.flow.wind[0]); put(self.flow.wind[1]);
        // The sparse pool: its ring, window and coarse cells' kept solids.
        if self.p.sparse {
            // (Ring r with splitting at s %: -1 - r, then s; without: r, as before.)
            put(1); if self.p.split == 0 { put(self.p.ring as i64) } else { put(-1 - self.p.ring as i64); put(self.p.split as i64) }
            put(self.windows.len() as i64);
            for k in self.windows.iter().flatten().flatten() { put(*k as i64) }
            for &c in &cells { let g = &self.geo[c]; put(g.room); put(g.permeable as i64); put(g.drag); put(g.fuel as i64) }
        }
    }

    /// The level state from `export`'s bytes, over the world it was saved with.
    pub fn import(bytes: &[u8], w: &mut World) -> Levels { Levels::import_with(bytes, w, false) }

    /// [`Levels::import`], of a sparse pool's levels when `sparse`.
    pub fn import_with(bytes: &[u8], w: &mut World, sparse: bool) -> Levels { Levels::try_import_with(bytes, w, sparse).unwrap_or_else(|e| panic!("{e}")) }

    /// [`Levels::import_with`], or why the bytes aren't level state for
    /// `w`: never panics, and allocates nothing the bytes couldn't fill
    /// (`w` itself, its box and its resident keys, must be sound: see
    /// `checkpoint::try_import`).
    pub fn try_import_with(bytes: &[u8], w: &mut World, sparse: bool) -> Result<Levels, String> {
        if w.gen.is_some() { return Levels::try_import_gen(bytes, w) }
        let mut r = Rd::new(bytes);
        let (reflux, regrid_every, keep, buffer, tags, fixed, order) = Levels::read_head(&mut r)?;
        let p = Params { reflux, regrid_every, keep, buffer, tags, fixed, order, sparse: false, ring: 1, tol: DEFAULT_TOL, split: 0 };
        // Three words a brick and 3 NF + GASES + 1 a coarse cell follow:
        // nothing is sized for more than the bytes hold.
        let bricks = w.bx.checked_mul(w.by).and_then(|v| v.checked_mul(w.bz)).ok_or("a level box too large")?;
        let cells = (w.nx / R).checked_mul(w.ny / R).and_then(|v| v.checked_mul(w.nz / R)).ok_or("a level box too large")?;
        if r.left() / 24 < bricks || r.left() / ((3 * NF + GASES + 1) * 8) < cells { return Err(format!("level state for {bricks} bricks in {} bytes", r.left())) }
        if p.fixed.as_ref().is_some_and(|f| f.len() < bricks) { return Err("fixed levels for fewer bricks than the box's".into()) }
        let mut lv = if w.index.full { Levels::new(w, p, &vec![false; bricks]) } else { Levels::blank(w, p) };
        lv.sub = r.i64() as u64;
        lv.steps = r.i64() as u64;
        r.ok()?;
        check_counts(lv.sub, lv.steps)?;
        let (border, corder) = (lv.brick_order(), lv.cell_order());
        for &b in &border { lv.is_coarse[b] = r.i64() != 0 }
        r.ok()?;
        // A refined brick's cells are the world's own: it is resident (a
        // whole box's all are; a sparse pool's refined bricks and their ring).
        if let Some(&b) = border.iter().find(|&&b| !lv.is_coarse[b] && w.index.slot(lv.gkey(b)).is_none()) { return Err(format!("a refined level brick {:?} that isn't resident", lv.gkey(b))) }
        for &b in &border { lv.age[b] = r.i64() as u32 }
        for &b in &border { lv.touched[b] = r.i64() != 0 }
        for &c in &corder {
            for f in 0..NF { let v = r.i64(); lv.coarse[c][f] = coarse_amount(&mut r, f, v); let v = r.i64(); lv.register[c][f] = coarse_amount(&mut r, f, v); let v = r.i64(); lv.dc[c][f] = coarse_amount(&mut r, f, v) }
            for k in 0..GASES { let v = r.i64(); lv.pulled[c][k] = coarse_amount(&mut r, k, v) }
            let v = r.i64();
            lv.last_t[c] = r.temperature(v);
        }
        let edge = |r: &mut Rd| { let v = r.i64(); edge_tally(r, v) };
        lv.edge_tally.energy_in = edge(&mut r);
        for k in 0..GASES { lv.edge_tally.gas_in[k] = edge(&mut r) }
        lv.edge_tally.radiation_in = edge(&mut r);
        lv.edge_tally.radiation_out = edge(&mut r);
        for &b in &border { for a in lv.flow.vel[b].iter_mut() { *a = r.speed() } }
        for &b in &border { lv.flow.pressure[b] = r.pressure() }
        lv.flow.wind = [r.i64(), r.i64()];
        if lv.flow.wind.iter().any(|v| v.unsigned_abs() > crate::flow::MAX_WIND as u64) { r.ok()?; return Err("a coarse wind out of bounds".into()) }
        if sparse {
            if r.i64() != 1 { r.ok()?; return Err("not a sparse pool's level state".into()) }
            lv.p.sparse = true;
            let ring = r.i64();
            let ring = if ring < 0 { lv.p.split = r.i64() as u32; -1 - ring } else { ring };
            r.ok()?;
            lv.p.ring = check_ring(ring)?;
            let n = r.i64() as u64;
            let n = r.count(n, 48, "the level windows");
            lv.windows = (0..n).map(|_| { let mut win = [[0i32; 3]; 2]; for k in win.iter_mut().flatten() { *k = r.i64() as i32 } win }).collect();
            r.ok()?;
            lv.check_windows()?;
            lv.geo = vec![Geo::default(); lv.coarse.len()];
            for &c in &corder { lv.geo[c] = Geo { room: r.i64(), permeable: r.i64() != 0, drag: r.i64(), fuel: r.i64() != 0, leaf: 0, open: 0, pores: 0 } }
            r.ok()?;
            if let Some(why) = lv.geo.iter().find_map(|g| geo_out_of_bounds(g, &w.subs)) { return Err(why) }
            // (Which children are open, and their leaves: from the kept solids, as saved.)
            for &c in &corder { lv.geo[c].leaf = leaf_layers(w, lv.cxyz(c)) }
            for &c in &corder { (lv.geo[c].open, lv.geo[c].pores) = Levels::kid_masks(w, lv.cxyz(c)) }
        }
        r.done("the level state")?;
        // Derived: the edge, and (mid-step) the ghosts as the world holds them.
        lv.find_edges(w);
        lv.coarse_list = (0..w.bricks()).filter(|&b| lv.is_coarse[lv.g_of(w, b)]).collect();
        lv.saved = lv.coarse_list.iter().flat_map(|&b| w.cells[b * BRICK_CELLS..(b + 1) * BRICK_CELLS].to_vec()).collect();
        // A skipped brick's `next` holds its cells.
        for &b in &lv.coarse_list { let r = b * BRICK_CELLS..(b + 1) * BRICK_CELLS; let (c, n) = (&w.cells, &mut w.next); n[r.clone()].copy_from_slice(&c[r]) }
        lv.set_skip(w);
        Ok(lv)
    }

    /// The parameters every level state begins with, from `r`.
    #[allow(clippy::type_complexity)]
    fn read_head(r: &mut Rd) -> Result<(bool, u64, u32, i32, Tags, Option<Vec<bool>>, Order), String> {
        let reflux = r.i64() != 0;
        let regrid_every = r.i64() as u64;
        let keep = r.i64() as u32;
        let buffer = r.i64();
        // (Bricks of buffer round tagged bricks: 1 by default, 2 in
        // world-scale's spike, the most anything sets; each tagged brick's
        // buffer is (2·buffer + 1)³ bricks walked.)
        if !(0..=MAX_BUFFER).contains(&buffer) { r.ok()?; return Err(format!("a level buffer of {buffer} bricks (0 to {MAX_BUFFER})")) }
        let buffer = buffer as i32;
        // (The third was the fuel-gas tag, now `chem::flammable`: read and dropped.)
        let (t_spread, soot_spread, _was_fuel_gas, rise, hot) = (r.i64(), r.i64(), r.i64(), r.i64(), r.i64());
        let tags = Tags { t_spread, soot_spread, rise, hot_solid: Temperature(hot) };
        let fixed = match r.i64() {
            -1 => None,
            n if n < 0 => { r.ok()?; return Err("level state with a negative count of fixed bricks".into()) }
            n => { let n = r.count(n as u64, 8, "fixed level bricks"); Some((0..n).map(|_| r.i64() != 0).collect()) }
        };
        let order = match (r.i64(), r.i64()) { (0, _) => Order::Canonical, (1, _) => Order::Reverse, (_, s) => Order::Shuffled(s as u64) };
        r.ok()?;
        Ok((reflux, regrid_every, keep, buffer, tags, fixed, order))
    }

    /// The windows of the level state that `bytes` begin with, read without
    /// making anything else of it: a checkpoint's window lights come before
    /// its levels, and each is as large as its window (its flow may be
    /// larger, over the windows that touch it: [`airs`]). `None` if `bytes`
    /// don't begin with a level state of `n` windows in a box of `nb` bricks.
    /// (Whether it is this checkpoint's is for the caller to check: the
    /// windows read must come out the levels' own.)
    pub(crate) fn peek_windows(bytes: &[u8], gen: bool, nb: [usize; 3], n: usize) -> Option<Vec<[[i32; 3]; 2]>> {
        let mut r = Rd::new(bytes);
        let fixed = Levels::read_head(&mut r).ok()?.5;
        let (sub, _) = (r.i64(), r.i64());
        let bricks = nb.iter().try_fold(1u64, |v, &k| v.checked_mul(k as u64))?;
        let whole = |r: &mut Rd, per: usize, of: u64| { r.bytes(of.saturating_mul(8 * per as u64)); };
        if gen {
            if fixed.is_some() { return None }
            for _ in 0..NF { r.zig(); }
            if r.zig() < 0 { r.zig(); }
            // (The edge's tally, the coarse wind.)
            for _ in 0..1 + GASES + 2 + 2 { r.zig(); }
            let m = r.var();
            if r.failed() || m > MAX_GEN_LEVEL_BRICKS { return None }
            for _ in 0..m {
                for _ in 0..3 { r.zig(); }
                let covered = r.var() & 1 == 0;
                for _ in 0..1 + 3 + 1 { r.var(); }
                for _ in 0..CC * (1 + if covered { NF } else { 0 } + if sub != 0 { 2 * NF + GASES } else { 0 }) { r.var(); }
                if r.failed() { return None }
            }
            if r.var() != n as u64 { return None }
        } else {
            // (As [`Levels::try_import_with`] reads it: each brick's three
            // words, each coarse cell's, the tally, the coarse flow's four a
            // brick, its wind, the sparse pool's mark.)
            whole(&mut r, 3, bricks);
            whole(&mut r, 3 * NF + GASES + 1, bricks.checked_mul(CC as u64)?);
            whole(&mut r, 1 + GASES + 2, 1);
            whole(&mut r, 4, bricks);
            whole(&mut r, 2, 1);
            if r.i64() != 1 { return None }
            if r.i64() < 0 { r.i64(); }
            if r.i64() != n as i64 { return None }
        }
        if r.failed() || r.left() / 6 < n { return None }
        let wins: Vec<[[i32; 3]; 2]> = (0..n).map(|_| { let mut win = [[0i32; 3]; 2]; for k in win.iter_mut().flatten() { *k = if gen { r.zig() } else { r.i64() } as i32 } win }).collect();
        (!r.failed() && wins.iter().all(|w| boxed(w, nb))).then_some(wins)
    }

    /// Every window a box of bricks within the levels' box.
    fn check_windows(&self) -> Result<(), String> {
        for [lo, hi] in &self.windows {
            if !boxed(&[*lo, *hi], self.nb) { return Err(format!("a level window {lo:?}..{hi:?} outside the box")) }
        }
        Ok(())
    }
}

// ───────────────────────────────────────────── the sparse pool

/// # Sparse pool (`Params::sparse`)
///
/// The world's 10 cm cells cover only the refined bricks and the ring of
/// coarse bricks around them (every brick within one, the 26 neighbours):
/// the ring holds the ghosts the fine phases read across the level edge,
/// exactly as in a whole box. Every other coarse brick has no slot; the
/// world keeps its kept solids ([`crate::world::Kept`]: one cell for a
/// uniform brick, else the most common cell and the ones that differ),
/// and the coarse level its gas. Slots are rebuilt in key order at each
/// regrid that changes the levels ([`World::repool`]). A coarse cell's gas
/// room, openness, drag and solid fuel are noted when its brick goes coarse
/// (its kept solids don't change while it is coarse).
///
/// Phases that work brick by brick (diffusion, carrying, the reaction,
/// flame reach) run over the pool; a ring cell's face to a brick without
/// cells is closed (no refined cell reads that far).
///
/// The fine flow, radiation and the structure check need a box: they run
/// over **windows**, one per cluster of resident bricks (bricks joined
/// through their 26 neighbours; clusters within a brick of each other
/// share one), each the smallest box of bricks holding its cluster. So two
/// fires far apart cost what each costs alone, not the ground between them.
/// Coarse bricks inside a window without cells take part as their ghosts
/// (kept solids, with the coarse gas spread by gas room). A window's box is
/// kept between ticks and refreshed from the pool (derived state).
/// Beyond a window:
/// - its fine flow takes the coarse flow as its boundary: the coarse
///   velocity across the window's faces, and open air at zero pressure
///   (the box's own sides, floor and top as always, where the window
///   reaches them). Turbulence is numbered by place in the box;
/// - radiation sees what it sees beyond the box: still air at the ambient
///   temperature, sky and sun (a trade: coarse matter outside the windows
///   neither shades nor shines);
/// - the structure check sees the window's sides as the box's; coarse
///   bricks inside it are fixed anchors (`structure::settle_with`).
///
/// **Split windows** ([`Params::split`]): a cluster's box that its
/// resident bricks fill less than `split` % is cut in two at the upright
/// plane between bricks leaving the least volume, again while a part is
/// under it, so a fire's window follows the fire, not the ground it has
/// burnt. Never within [`SPLIT_CLEAR`] bricks of a fire, nor through a
/// bond unless both cells are ground standing on the floor
/// ([`Levels::cut_holds`]): the structure check sees the same either side.
/// The parts share one fine flow, over the box round them all ([`airs`]):
/// solved apart, each into its neighbour by a brick, the two gave different
/// winds for the face they share, and air packed there (WO31 bug 112).
/// Radiation and the structure check run over the parts themselves. Depends only on the world.
///
/// Falling pieces move in the box's own coordinates on the pool (so the
/// windows may move while they fall); the bricks around and below them are
/// refined at every coarse step's end, so they land in 10 cm cells.
///
/// **Quiet ground.** Bonded cells may go coarse when they are rigid ground
/// ([`Levels::rigid_ground`]): rock, soil or ore standing on ground and
/// under nothing heavier than loose grass, with no decay store. It carries
/// only its own weight, which can't change while coarse (whatever would
/// load it refines it first), so the structure check holds it fixed. A
/// bond from a refined cell into the ring that breaks is kept in the ring's
/// kept solid, and that brick refines at the next regrid. The regrid's
/// temperature and soot spreads count only open gas (cells and coarse
/// cells at least a quarter gas room): the few millilitres of gas in rock's
/// pores follow the rock, and their temperature wanders by tens of kelvin.
///
/// Checkpoints carry the resident keys and cells, the kept solids, the
/// windows and each window's flow and light.
///
/// What radiation should do instead (rad.rs, not changed here): run over
/// the pool's slots, with every column's sky and sun entering at the box's
/// top whatever is resident, and coarse cells taking part as volumes of
/// 40 cm (absorbing and emitting by their kept solids and gas), so nothing
/// depends on where the window falls.
impl Levels {
    /// Refines the bricks within one of a falling piece's cells, and every
    /// brick below them down to the floor (at a coarse step's end).
    fn refine_held(&mut self, w: &mut World) {
        if self.hold.is_empty() && self.refine_soon.is_empty() { return }
        let n = self.box_bricks();
        let mut fine = vec![false; n];
        for k in core::mem::take(&mut self.refine_soon) { if let Some(g) = self.slot_of(k) { fine[g] = true } }
        for p in &self.hold {
            let k = p.map(|v| (v / B) as i32);
            for dz in -1..=1 { for dy in -1..=1 { for dx in -1..=1 {
                for z in 0..=(k[2] + dz) { if let Some(g) = self.in_box([k[0] + dx, k[1] + dy, z]) { fine[g] = true } }
            }}}
        }
        if !(0..n).any(|g| fine[g] && self.is_coarse[g]) { return }
        let want: Vec<bool> = (0..n).map(|g| self.is_coarse[g] && !fine[g]).collect();
        self.set_coarse(w, &want);
    }

    /// Notes the kept solids of brick `g`'s coarse cells (it is resident).
    fn note_geo(&mut self, w: &World, g: usize) {
        let k = self.gkey(g);
        for j in 0..CPB * CPB * CPB {
            let c = self.cidx(k[0] as usize * CPB + j % CPB, k[1] as usize * CPB + j / CPB % CPB, k[2] as usize * CPB + j / (CPB * CPB));
            self.geo[c] = self.geo_of(w, c);
            // A generated world: the background air for its kept solids now.
            if self.gen.is_some() { let f = self.bg_geo(w, self.cxyz(c)).0; self.gen.as_mut().unwrap().bg[c] = f }
        }
    }

    /// Writes changes to coarse bricks' solids back ([`crate::sim::Sim::edit_kept`]),
    /// in key order, and what is worked out from them. The caller has booked
    /// what it changed in the solids; the coarse air doesn't change. A
    /// generated world's brick the levels don't cover has the background air
    /// for its solids as they are: what that gains or loses with their pore
    /// room is the climate's, and booked to it. Returns whether a window
    /// holds one of the bricks.
    pub fn write_kept(&mut self, w: &mut World, books: &mut Books, e: crate::world::KeptEdits) -> bool {
        let windowed = {
            let inside = |k: [i32; 3]| self.windows.iter().any(|[lo, hi]| (0..3).all(|a| k[a] >= lo[a] && k[a] <= hi[a]));
            e.away.keys().any(|k| inside(*k)) || e.ghosts.keys().any(|&b| inside(w.index.keys[b]))
        };
        let mut away: Vec<_> = e.away.into_iter().collect();
        away.sort_unstable_by_key(|(k, _)| (k[2], k[1], k[0]));
        for (k, cells) in away {
            let slot = self.slots.get(k);
            let air = |lv: &Levels, w: &World| {
                let mut t = Totals::default();
                for j in 0..CC {
                    let c3 = [k[0] as usize * CPB + j % CPB, k[1] as usize * CPB + j / CPB % CPB, k[2] as usize * CPB + j / (CPB * CPB)];
                    fields_totals(&lv.bg_geo(w, c3).0, &mut t, 1);
                }
                t
            };
            let before = (w.gen.is_some() && slot.is_none()).then(|| (Levels::kept_totals_of(w, k), air(self, w)));
            let mut all = match w.gen.as_ref() { Some(g) => g.kept(k).expand(), None => w.kept.get(&k).expect("a coarse brick without cells has kept solids").expand() };
            for (l, c) in cells {
                debug_assert!(!crate::world::impossible(&c, &w.subs), "an impossible solid for brick {k:?}: {c:?}");
                all[l as usize] = c
            }
            match w.gen.as_mut() { Some(g) => g.record(k, &all), None => { w.kept.insert(k, crate::world::Kept::of(&all)); } }
            match (slot, before) {
                (Some(s), _) => { if w.gen.is_some() { self.note_kept_totals(w, s) } self.note_geo(w, s) }
                (None, Some((solids, was))) => {
                    let now = air(self, w);
                    let solids_now = Levels::kept_totals_of(w, k);
                    let u = &mut self.gen.as_mut().expect("generated").untracked;
                    add_totals(u, &solids_now, 1);
                    add_totals(u, &solids, -1);
                    add_totals(u, &now, 1);
                    add_totals(u, &was, -1);
                    for g in 0..GASES { books.climate_gas[g] -= now.gas_mass[g] - was.gas_mass[g] }
                    books.climate_thermal -= now.thermal - was.thermal;
                }
                (None, None) => unreachable!("a box's levels cover every brick"),
            }
        }
        for (b, air) in e.ghosts {
            let r = b * BRICK_CELLS..(b + 1) * BRICK_CELLS;
            // Its air is the coarse level's: a change here would be booked
            // by the caller and then lost.
            assert!(w.cells[r.clone()].iter().zip(&air).all(|(c, a)| (c.gas, c.energy) == *a), "the air of a coarse brick isn't open to change (slot {b})");
            // A coarse brick isn't stepped: its cells and scratch stay the same.
            w.next[r.clone()].copy_from_slice(&w.cells[r.clone()]);
            // Mid coarse step, radiation puts a ghost back as it was noted.
            if let Ok(s) = self.coarse_list.binary_search(&b) { self.saved[s * BRICK_CELLS..(s + 1) * BRICK_CELLS].copy_from_slice(&w.cells[r]) }
            if self.p.sparse { let g = self.g_of(w, b); self.note_geo(w, g) }
        }
        windowed
    }

    /// The air (gases and their heat) of the resident coarse bricks around
    /// cells `near` (each one's brick and the bricks beside it), for
    /// [`Levels::take_written_air`]: where pieces may land this tick.
    pub fn note_air(&self, w: &World, near: impl Iterator<Item = [usize; 3]>) -> Vec<(usize, Vec<([Mass; GASES], Energy)>)> {
        let b = crate::world::B as i64;
        let mut slots = std::collections::BTreeSet::new();
        for q in near {
            let k = [q[0] as i64 / b, q[1] as i64 / b, q[2] as i64 / b];
            // (One brick round: how far a heap's leaves may push air, `bodies::APART_AIR`, counts on it.)
            for dz in -1..=1 { for dy in -1..=1 { for dx in -1..=1 {
                if let Some(s) = w.index.slot([(k[0] + dx) as i32, (k[1] + dy) as i32, (k[2] + dz) as i32]) { if self.is_coarse[self.g_of(w, s)] { slots.insert(s); } }
            }}}
        }
        slots.into_iter().map(|s| (s, w.cells[s * BRICK_CELLS..(s + 1) * BRICK_CELLS].iter().map(|c| (c.gas, c.energy)).collect())).collect()
    }

    /// The air pieces wrote into coarse bricks noted by [`Levels::note_air`]
    /// (a piece landing writes its cells whole, its gas with them) goes to the
    /// coarse level, whose air it is, and the cells' air is put back as it
    /// was noted. A coarse brick's cells' air is only a view of the coarse
    /// level's: written over, it was lost to the books, and a landing piece's
    /// air went missing (WO31 bug 59, ~0.5 g for a cell of soil).
    pub fn take_written_air(&mut self, w: &mut World, noted: Vec<(usize, Vec<([Mass; GASES], Energy)>)>) {
        for (s, air) in noted {
            let (ox, oy, oz) = w.brick_origin(s);
            for (l, &(g0, e0)) in air.iter().enumerate() {
                let i = s * BRICK_CELLS + l;
                let c = w.cells[i];
                if c.gas == g0 && c.energy == e0 { continue }
                let (lx, ly, lz) = World::local_xyz(l);
                let ci = self.cidx((ox + lx) / R, (oy + ly) / R, (oz + lz) / R);
                for k in 0..GASES { self.coarse[ci][k] += c.gas[k].0 - g0[k].0 }
                self.coarse[ci][ENERGY] += c.energy.0 - e0.0;
                w.cells[i].gas = g0;
                w.cells[i].energy = e0;
            }
            // As `write_kept`'s ghosts: unstepped, and mid coarse step put back
            // as noted, whatever was written (a landing's solids too).
            let r = s * BRICK_CELLS..(s + 1) * BRICK_CELLS;
            w.next[r.clone()].copy_from_slice(&w.cells[r.clone()]);
            if let Ok(k) = self.coarse_list.binary_search(&s) { self.saved[k * BRICK_CELLS..(k + 1) * BRICK_CELLS].copy_from_slice(&w.cells[r]) }
            if self.p.sparse { let g = self.g_of(w, s); self.note_geo(w, g) }
        }
    }

    /// Which of the world's resident bricks (by slot) are coarse.
    pub fn coarse_slots(&self, w: &World) -> Vec<bool> { (0..w.bricks()).map(|s| self.is_coarse[self.g_of(w, s)]).collect() }

    /// Makes the pool the bricks refined in `coarse`'s complement and the
    /// ring around them; bricks leaving it keep only their kept solids, and
    /// bricks joining it get theirs back (their gas is written as ghosts at
    /// the next coarse step, or prolonged if they are being refined).
    fn repool(&mut self, w: &mut World, coarse: &[bool]) {
        let n = self.box_bricks();
        let mut res = vec![false; n];
        for g in 0..n {
            if coarse[g] { continue }
            let k = self.gkey(g);
            let r = self.p.ring.max(1);
            for dz in -r..=r { for dy in -r..=r { for dx in -r..=r {
                if let Some(h) = self.in_box([k[0] + dx, k[1] + dy, k[2] + dz]) { res[h] = true }
            }}}
        }
        let mut leaving = Vec::new();
        for s in 0..w.bricks() {
            let k = w.index.keys[s];
            if !res[self.gidx(k)] {
                let cells = &w.cells[s * BRICK_CELLS..(s + 1) * BRICK_CELLS];
                match w.gen.as_mut() {
                    // A generated world: only what differs from the generator, as edits.
                    Some(g) => { g.record(k, cells); leaving.push(k) }
                    None => { let kept = crate::world::Kept::of(cells); w.kept.insert(k, kept); }
                }
            }
        }
        let mut keys: Vec<[i32; 3]> = (0..n).filter(|&g| res[g]).map(|g| self.gkey(g)).collect();
        keys.sort_unstable_by_key(|k| (k[2], k[1], k[0]));
        if keys == w.index.keys { return }
        if w.gen.is_some() {
            let g = w.gen.take().expect("generated");
            w.repool(keys, |_, k| g.cells(k).to_cells().iter().map(crate::world::kept_of).collect());
            w.gen = Some(g);
            // The kept solids of the bricks that left (for the books).
            for k in leaving { let s = self.gidx(k); self.note_kept_totals(w, s) }
            return;
        }
        let mut kept = core::mem::take(&mut w.kept);
        w.repool(keys, |_, k| kept.remove(&k).expect("a coarse brick without cells has kept solids").expand());
        w.kept = kept;
    }

    /// Turns a whole box into the sparse pool (at `Sim::enable_levels`).
    pub fn sparsify(&mut self, w: &mut World) {
        assert!(self.p.sparse);
        let coarse = self.is_coarse.clone();
        self.repool(w, &coarse);
        self.find_edges(w);
        self.set_skip(w);
    }

    /// A ghost cell of a coarse brick: its kept solid, with the coarse
    /// cell's gas and gas energy shared by gas room (as at a coarse step's start).
    pub fn ghost_cell(&self, w: &World, x: usize, y: usize, z: usize) -> Cell {
        let mut cell = crate::world::kept_of(w.get(x, y, z));
        let room = cell.gas_volume_ml(&w.subs) as i128;
        let (fields, total) = match self.cidx_opt(x / R, y / R, z / R) {
            Some(c) => (self.coarse[c], self.geo[c].room as i128),
            // A generated world's brick the levels don't cover: background air.
            None => { let (f, g) = self.untracked_cell(w, [x / R, y / R, z / R]); (f, g.room as i128) }
        };
        for k in 0..GASES { cell.gas[k] = Mass(if total > 0 { (fields[k] as i128 * room / total) as i64 } else { 0 }) }
        cell.energy = Energy(if total > 0 { (fields[ENERGY] as i128 * room / total) as i64 } else { 0 });
        cell
    }

    /// [`Levels::ghost_cell`] for every cell of box brick `k`, into `out`
    /// (the same cells: its brick and each of its coarse cells looked up
    /// once).
    pub fn ghost_brick(&self, w: &World, k: [i32; 3], out: &mut [Cell]) { self.ghost_brick_from(w, k, &self.ghost_fields(k), true, out) }

    /// What brick `k`'s ghosts are made of besides its kept solids: each of
    /// its coarse cells' stores and gas room, or none where the levels don't
    /// cover it (background air). While these and the kept solids stay the
    /// same, so do its cells as the window sees them (for a port that keeps
    /// what it made of them).
    pub fn ghost_fields(&self, k: [i32; 3]) -> [Option<(Fields, i64)>; CC] {
        let o = k.map(|v| v as usize * CPB);
        core::array::from_fn(|j| self.cidx_opt(o[0] + j % CPB, o[1] + j / CPB % CPB, o[2] + j / (CPB * CPB)).map(|c| (self.coarse[c], self.geo[c].room)))
    }

    /// [`Levels::window_cell`] for every cell of box brick `k`, which holds
    /// no 10 cm cells, into `out`.
    pub fn window_brick_away(&self, w: &World, k: [i32; 3], from: &[Option<(Fields, i64)>; CC], out: &mut [Cell]) { self.ghost_brick_from(w, k, from, false, out) }

    /// (`booked`: its energy with what the register holds.)
    fn ghost_brick_from(&self, w: &World, k: [i32; 3], from: &[Option<(Fields, i64)>; CC], booked: bool, out: &mut [Cell]) {
        let brick = w.brick_ref(k[0] as usize, k[1] as usize, k[2] as usize);
        let o = [k[0] as usize * B, k[1] as usize * B, k[2] as usize * B];
        const _: () = assert!(B % R == 0);
        for cz in 0..B / R { for cy in 0..B / R { for cx in 0..B / R {
            let c3 = [o[0] / R + cx, o[1] / R + cy, o[2] / R + cz];
            let (fields, total) = match from[(cz * CPB + cy) * CPB + cx] {
                // Its energy with what the register holds so far this step:
                // the windows' radiation books a ghost's heat there, and a
                // ghost made from the step's start gave the same heat again
                // every tick (a drained cell's down below 0 K; derived from
                // saved state, so a save carries on identically).
                Some((mut f, room)) => { if booked { f[ENERGY] += self.register[self.cidx(c3[0], c3[1], c3[2])][ENERGY] } (f, room) }
                None => { let (f, g) = self.untracked_cell(w, c3); (f, g.room) }
            };
            for dz in 0..R { for dy in 0..R { for dx in 0..R {
                let l = ((cz * R + dz) * B + cy * R + dy) * B + cx * R + dx;
                let mut cell = crate::world::kept_of(brick.cell(l));
                let room = cell.gas_volume_ml(&w.subs);
                for g in 0..GASES { cell.gas[g] = Mass(if total > 0 { share_room(fields[g], room, total) } else { 0 }) }
                cell.energy = Energy(if total > 0 { share_room(fields[ENERGY], room, total) } else { 0 });
                out[l] = cell;
            }}}
        }}}
    }

    /// The cell at (x, y, z) as the window sees it: a resident cell (a
    /// coarse brick's is its ghost), or a ghost made from kept solids.
    #[inline]
    pub fn window_cell(&self, w: &World, x: usize, y: usize, z: usize) -> Cell {
        match w.try_idx(x, y, z) { Some(i) => w.cells[i], None => self.ghost_cell(w, x, y, z) }
    }

    /// The windows the pool's bricks need: the bounding boxes of its
    /// clusters (bricks joined through any of their 26 neighbours), merged
    /// while two lie within a brick of each other, in key order.
    pub fn clusters(&self, w: &World) -> Vec<[[i32; 3]; 2]> {
        let n = w.bricks();
        let mut seen = vec![false; n];
        let mut boxes: Vec<[[i32; 3]; 2]> = Vec::new();
        for s0 in 0..n {
            if seen[s0] { continue }
            seen[s0] = true;
            let mut stack = vec![s0];
            let (mut lo, mut hi) = (w.index.keys[s0], w.index.keys[s0]);
            while let Some(s) = stack.pop() {
                let k = w.index.keys[s];
                for a in 0..3 { lo[a] = lo[a].min(k[a]); hi[a] = hi[a].max(k[a]) }
                for &m in &w.index.neighbours[s] { if m != crate::world::NO_SLOT && !seen[m as usize] { seen[m as usize] = true; stack.push(m as usize) } }
            }
            boxes.push([lo, hi]);
        }
        // Merge boxes that overlap or lie within a brick of each other.
        'merge: loop {
            for i in 0..boxes.len() { for j in i + 1..boxes.len() {
                if near(&boxes[i], &boxes[j]) {
                    let b = boxes.remove(j);
                    for k in 0..3 { boxes[i][0][k] = boxes[i][0][k].min(b[0][k]); boxes[i][1][k] = boxes[i][1][k].max(b[1][k]) }
                    continue 'merge;
                }
            }}
            break;
        }
        if self.p.split > 0 {
            let keys = &w.index.keys;
            let fire = self.fire_bricks(w);
            let mut out = Vec::new();
            for b in boxes {
                let inside: Vec<[i32; 3]> = keys.iter().copied().filter(|k| (0..3).all(|a| k[a] >= b[0][a] && k[a] <= b[1][a])).collect();
                self.split_box(w, &fire, inside, &mut out);
            }
            boxes = out;
        }
        boxes.sort_by_key(|b| (b[0][2], b[0][1], b[0][0], b[1][2], b[1][1], b[1][0]));
        boxes
    }

    /// Where the flow of a window `win` lies that is solved over `air`
    /// ([`airs`]; `None`: another window's flow covers it): its first cell,
    /// its blocks, which of its sides are the box's, and its core. A window
    /// another's flow covers has a flow of no blocks, its core the window.
    fn air_place(&self, win: &[[i32; 3]; 2], air: &Option<[[i32; 3]; 2]>) -> ([i64; 3], [usize; 3], [bool; 6], Option<[[i64; 3]; 2]>) {
        let cell = |v: i32| v as i64 * B as i64;
        match air {
            Some([lo, hi]) => {
                let domain = core::array::from_fn(|k| if k % 2 == 0 { lo[k / 2] == 0 } else { hi[k / 2] as usize == self.nb[k / 2] - 1 });
                (lo.map(cell), core::array::from_fn(|a| (hi[a] - lo[a] + 1).max(0) as usize * B / crate::flow::FR), domain, None)
            }
            None => (win[0].map(cell), [0; 3], [false; 6], Some([win[0].map(cell), win[1].map(|v| cell(v + 1))])),
        }
    }

    /// Whether `flow` and the others in its edge lie where [`airs`] puts the
    /// windows' (a save from before touching windows shared one doesn't).
    fn airs_fit(&self, flow: &crate::flow::Flow, wins: &[[[i32; 3]; 2]], airs: &[Option<[[i32; 3]; 2]>]) -> bool {
        let Some(e0) = flow.edge.as_deref() else { return false };
        if wins.is_empty() { return true }
        1 + e0.others.len() == wins.len() && core::iter::once(flow).chain(&e0.others).zip(wins.iter().zip(airs)).all(|(f, (win, air))| {
            f.edge.as_deref().is_some_and(|e| (e.origin, [f.cx, f.cy, f.cz], e.domain, e.core) == self.air_place(win, air))
        })
    }

    /// Brings the windows up to the pool. Windows that touch, or whose
    /// margins would, share one flow over the box round them all ([`airs`]):
    /// the first of them holds it, the rest an empty one. Each flow keeps
    /// the velocity and pressure of whichever old window held its blocks
    /// (the coarse flow's velocity and zero pressure elsewhere), and its
    /// light if it covers the same box (else the light starts afresh). The
    /// first window's flow and light are `flow` and `light`; the others'
    /// flows ride in its edge, and their lights in `lights`. Returns
    /// whether anything changed.
    pub fn update_window(&mut self, w: &World, flow: &mut crate::flow::Flow, light: &mut crate::rad::Light, lights: &mut Vec<crate::rad::Light>, bodies_in_flight: bool) -> bool {
        let _ = bodies_in_flight; // pieces fall in the box's own coordinates
        let wins = self.clusters(w);
        let airs = airs(&wins);
        if flow.edge.is_some() && wins == self.windows && self.airs_fit(flow, &wins, &airs) { return false }
        let fr = crate::flow::FR;
        let (wind, wind_mean, wind_now) = (flow.wind, flow.wind_mean, flow.wind_now);
        let mut first = core::mem::replace(flow, crate::flow::Flow { cx: 0, cy: 0, cz: 0, vel: Vec::new(), wind, wind_mean, wind_now, pressure: Vec::new(), edge: None, exposure: Default::default(), agg: Default::default() });
        let mut olds: Vec<crate::flow::Flow> = first.edge.as_mut().map(|e| core::mem::take(&mut e.others)).unwrap_or_default();
        olds.insert(0, first);
        let old_wins = if olds[0].edge.is_some() { self.windows.clone() } else { Vec::new() };
        let mut old_lights: Vec<Option<crate::rad::Light>> = core::iter::once(core::mem::replace(light, crate::rad::Light::new(0))).chain(lights.drain(..)).map(Some).collect();
        let bands = old_lights[0].as_ref().map_or(false, |l| l.record_bands);
        let mut flows = Vec::new();
        let mut new_lights = Vec::new();
        for (win, air) in wins.iter().zip(&airs) {
            let [wlo, whi] = *win;
            let wdims: [usize; 3] = core::array::from_fn(|a| ((whi[a] - wlo[a] + 1).max(0) as usize) * B);
            let (origin, [cx, cy, cz], domain, core) = self.air_place(win, air);
            let edge = crate::flow::FlowEdge { origin, domain, coarse: self.flow.clone(), others: Vec::new(), core };
            let mut vel = vec![[0i32; 3]; cx * cy * cz];
            let mut pressure = vec![0i64; cx * cy * cz];
            // An old flow over this very box (a window that hasn't changed)
            // gives it all, its pressure included. Otherwise each block's
            // velocity comes from the first old flow holding it, and the
            // pressure starts at 0: last tick's, solved with other open
            // sides, is wrong for this box.
            let twin = olds.iter().find(|o| o.edge.as_ref().map_or([0i64; 3], |e| e.origin) == origin && [o.cx, o.cy, o.cz] == [cx, cy, cz] && o.vel.len() == cx * cy * cz);
            for z in 0..cz { for y in 0..cy { for x in 0..cx {
                let i = (z * cy + y) * cx + x;
                let gb = [origin[0] / fr as i64 + x as i64, origin[1] / fr as i64 + y as i64, origin[2] / fr as i64 + z as i64];
                // The old flow holding this block (a whole box's flow, or a window's).
                let from = match twin {
                    Some(o) => Some((o.vel[i], o.pressure.get(i).copied().unwrap_or(0))),
                    None => olds.iter().find_map(|o| {
                        let oo = o.edge.as_ref().map_or([0i64; 3], |e| e.origin);
                        let ob = [gb[0] - oo[0] / fr as i64, gb[1] - oo[1] / fr as i64, gb[2] - oo[2] / fr as i64];
                        let on = [o.cx as i64, o.cy as i64, o.cz as i64];
                        ((0..3).all(|a| ob[a] >= 0 && ob[a] < on[a]) && o.vel.len() == o.cx * o.cy * o.cz).then(|| { let j = ((ob[2] as usize * o.cy) + ob[1] as usize) * o.cx + ob[0] as usize; (o.vel[j], 0) })
                    }),
                };
                match from {
                    Some((v, p)) => { vel[i] = v; pressure[i] = p }
                    None => for a in 0..3 {
                        let mut c = [gb[0] * fr as i64, gb[1] * fr as i64, gb[2] * fr as i64];
                        c[a] += fr as i64 - 1;
                        vel[i][a] = edge.cell_face(c[0], c[1], c[2], a) as i32;
                    },
                }
            }}}
            flows.push(crate::flow::Flow { cx, cy, cz, vel, wind, wind_mean, wind_now, pressure, edge: Some(Box::new(edge)), exposure: Default::default(), agg: Default::default() });
            let kept = old_wins.iter().position(|o| o == win).and_then(|j| old_lights.get_mut(j).and_then(|l| l.take()));
            new_lights.push(kept.unwrap_or_else(|| { let mut l = crate::rad::Light::new(wdims[0] * wdims[1] * wdims[2]); l.record_bands = bands; l }));
        }
        if flows.is_empty() {
            let edge = crate::flow::FlowEdge { origin: [0; 3], domain: [true; 6], coarse: self.flow.clone(), others: Vec::new(), core: None };
            flows.push(crate::flow::Flow { cx: 0, cy: 0, cz: 0, vel: Vec::new(), wind, wind_mean, wind_now, pressure: Vec::new(), edge: Some(Box::new(edge)), exposure: Default::default(), agg: Default::default() });
            new_lights.push(crate::rad::Light::new(0));
        }
        let mut it = flows.into_iter();
        *flow = it.next().unwrap();
        flow.edge.as_mut().unwrap().others = it.collect();
        let mut lit = new_lights.into_iter();
        *light = lit.next().unwrap();
        *lights = lit.collect();
        self.windows = wins;
        true
    }

    /// Whether a checkpoint's window flows and lights fit these windows
    /// as [`Levels::update_window`] makes them (else why not): one flow
    /// and one light a window (the first window's are `flow` and `light`,
    /// the others' in `flow`'s edge and in `lights`), each flow where
    /// [`airs`] puts it (its origin, blocks, sides and core), and each
    /// light over its window's cells. A step relies on all of it, and
    /// `update_window` leaves windows that haven't changed as they are.
    /// Import only: changes nothing.
    pub(crate) fn check_window_flows(&self, flow: &crate::flow::Flow, light: &crate::rad::Light, lights: &[crate::rad::Light]) -> Result<(), String> {
        let Some(e0) = flow.edge.as_deref() else { return Err("a sparse pool's flow without its window".into()) };
        let others = &e0.others[..];
        if self.windows.is_empty() {
            // (No resident brick: one empty flow and light, as `update_window` leaves them.)
            if !(others.is_empty() && lights.is_empty() && [flow.cx, flow.cy, flow.cz] == [0; 3] && light.incident.is_empty()) { return Err("window flows or light in a checkpoint whose levels have no windows".into()) }
            return Ok(());
        }
        if 1 + others.len() != self.windows.len() || lights.len() != others.len() { return Err(format!("{} window flows and {} lights in a checkpoint whose levels have {} windows", 1 + others.len(), 1 + lights.len(), self.windows.len())) }
        // (A save from before touching windows shared a flow has one a
        // window, each reaching a brick beyond it when there were several:
        // read as it is, and the next tick's `update_window` joins them.)
        let airs = airs(&self.windows);
        let old = |win: &[[i32; 3]; 2]| {
            let [lo, hi] = [win[0].map(|v| (v - OLD_FLOW_PAD).max(0)), core::array::from_fn(|a| (win[1][a] + OLD_FLOW_PAD).min(self.nb[a] as i32 - 1))];
            let (origin, blocks, domain, _) = self.air_place(win, &Some([lo, hi]));
            (origin, blocks, domain, Some([win[0].map(|v| v as i64 * B as i64), win[1].map(|v| (v as i64 + 1) * B as i64)]))
        };
        let as_now = self.airs_fit(flow, &self.windows, &airs);
        let as_then = || self.p.split > 0 && self.windows.len() > 1;
        for (i, win) in self.windows.iter().enumerate() {
            let [wlo, whi] = *win;
            let (f, l) = if i == 0 { (flow, light) } else { (&others[i - 1], &lights[i - 1]) };
            let Some(e) = f.edge.as_deref() else { return Err(format!("window {i}'s flow without its window")) };
            if !as_now && !(as_then() && (e.origin, [f.cx, f.cy, f.cz], e.domain, e.core) == old(win)) {
                let (origin, blocks, ..) = self.air_place(win, &airs[i]);
                return Err(format!("window {i}'s flow of {:?} blocks at {:?} with sides {:?} and core {:?}, not the {blocks:?} at {origin:?} its window {wlo:?}..{whi:?} has", [f.cx, f.cy, f.cz], e.origin, e.domain, e.core));
            }
            let cells: usize = (0..3).map(|a| (whi[a] - wlo[a] + 1) as usize * B).product();
            if l.incident.len() != cells { return Err(format!("window {i}'s light over {} cells, not its window's {cells}", l.incident.len())) }
        }
        Ok(())
    }

    /// Brings window `i`'s box up to date in `cache` (kept between ticks):
    /// the pool's bricks copied in, and the ghosts of coarse bricks without
    /// cells, worked out again only when a coarse step or a regrid changed
    /// them (and the box allocated again only when the window moved).
    pub fn refresh_window(&self, w: &World, i: usize, cache: &mut Option<WindowBox>) {
        let key = (self.windows[i], self.steps, self.regrids_changed);
        let [lo, _] = self.windows[i];
        if let Some(c) = cache.as_mut() { c.restore(w.outside_air) }
        match cache {
            // A sparse box holds no light from decay: a pool brick that gained
            // a nuclear store since it was built rebuilds it (as a full box).
            Some(c) if c.key == key && (c.world.index.full || !c.keys.iter().any(|k| w.index.slot(key_of_k(lo, *k)).is_some_and(|ws| w.cells[ws * BRICK_CELLS..(ws + 1) * BRICK_CELLS].iter().any(|x| x.nuclear.0 != 0)))) => {
                let ww = &mut c.world;
                ww.tick = w.tick;
                ww.subs.clone_from(&w.subs); // any added since it was made
                ww.tallies.iter_mut().for_each(|t| *t = Tally::default());
                // The pool's bricks, and the ghosts as the register has them
                // now (`ghost_brick`); each brick from the pool and the levels only.
                let keys = &c.keys;
                per_chunk(&mut ww.cells, BRICK_CELLS, |s, out| self.window_brick(w, key_of_k(lo, ww_key(keys, s)), out));
                let cells = &ww.cells;
                for s in 0..keys.len() {
                    if w.index.slot(key_of_k(lo, ww_key(keys, s))).is_some() { continue }
                    c.saved[c.at[s]..c.at[s] + BRICK_CELLS].copy_from_slice(&cells[s * BRICK_CELLS..(s + 1) * BRICK_CELLS]);
                }
            }
            _ => {
                let old = cache.take();
                *cache = Some(self.build_window(w, i, key, old));
            }
        }
    }

    /// The bricks a sparse window holds ([`Levels::window_world`]): the
    /// pool's, and the coarse ghosts light meets something in, by local
    /// key in key order; `None` where light from decay needs the full box.
    /// (The ghosts are `ghost_brick`'s: their gas, solids and decay are
    /// `ghost_cell`'s, all that decides.)
    fn window_held(&self, w: &World, lo: [i32; 3], d: [usize; 3]) -> Option<Vec<[i32; 3]>> {
        let nd = d[0] * d[1] * d[2];
        let lk = |db: usize| [(db % d[0]) as i32, (db / d[0] % d[1]) as i32, (db / (d[0] * d[1])) as i32];
        let flag = |buf: &mut Vec<Cell>, db: usize| -> (bool, bool) {
            let k = key_of_k(lo, lk(db));
            let cells: &[Cell] = match w.index.slot(k) { Some(ws) => &w.cells[ws * BRICK_CELLS..(ws + 1) * BRICK_CELLS], None => { self.ghost_brick(w, k, buf); buf } };
            let ionising = cells.iter().any(|c| c.nuclear.0 != 0);
            (w.index.slot(k).is_some() || !cells.iter().all(|c| crate::rad::clear_cell(c, &w.subs)), ionising)
        };
        let new_buf = || vec![w.outside_air; BRICK_CELLS];
        #[allow(unused_labels)]
        let flags: Vec<(bool, bool)> = 'f: {
            #[cfg(feature = "parallel")]
            {
                use rayon::prelude::*;
                if crate::world::parallel() && nd >= 8 { break 'f (0..nd).into_par_iter().with_min_len(4).map_init(new_buf, |b, db| flag(b, db)).collect() }
            }
            let mut b = new_buf();
            (0..nd).map(|db| flag(&mut b, db)).collect()
        };
        if flags.iter().any(|f| f.1) { return None }
        Some((0..nd).filter(|&db| flags[db].0).map(lk).collect())
    }

    /// Brick `k` of a window's box: the pool's cells, else its ghosts (`ghost_brick`).
    #[inline]
    fn window_brick(&self, w: &World, k: [i32; 3], out: &mut [Cell]) {
        match w.index.slot(k) {
            Some(ws) => out.copy_from_slice(&w.cells[ws * BRICK_CELLS..(ws + 1) * BRICK_CELLS]),
            None => self.ghost_brick(w, k, out),
        }
    }

    /// Window `i`'s box built again (the bricks [`Levels::window_world`]
    /// holds, their cells as `refresh_window` writes them, bit for bit):
    /// `old`'s box when it is a full one of the same box (kept, as
    /// before), or a sparse one holding the same bricks (its cells
    /// written over, the rest as a new pool's); else a new one.
    fn build_window(&self, w: &World, i: usize, key: ([[i32; 3]; 2], u64, u64), old: Option<WindowBox>) -> WindowBox {
        let [lo, hi] = self.windows[i];
        let d: [usize; 3] = core::array::from_fn(|a| (hi[a] - lo[a] + 1) as usize);
        let (old_key, old_world, mut keep_at, mut keep_saved) = match old {
            Some(c) => (Some(c.key), Some(c.world), c.at, c.saved),
            None => (None, None, Vec::new(), Vec::new()),
        };
        let mut ww = match old_world {
            // A full box over the same window: kept (its cells written over below).
            Some(mut ow) if old_key.is_some_and(|k| k.0 == key.0) && ow.index.full => {
                ow.tick = w.tick;
                ow.subs.clone_from(&w.subs); // any added since it was made
                ow.tallies.iter_mut().for_each(|t| *t = Tally::default());
                ow
            }
            old_world => match if self.dense_windows { None } else { self.window_held(w, lo, d) } {
                None => {
                    let mut ww = World::new(d[0] * B, d[1] * B, d[2] * B, w.seed, w.ambient);
                    ww.tick = w.tick;
                    ww.subs = w.subs.clone();
                    // No next-cell buffer: radiation settles a window in place (`rad::settle`).
                    ww.next = Vec::new();
                    ww
                }
                Some(held) => {
                    // A sparse box holding the same bricks lends its cells' allocation.
                    let reuse = old_world.filter(|ow| !ow.index.full && [ow.bx, ow.by, ow.bz] == d && ow.seed == w.seed && ow.ambient == w.ambient && ow.gen.is_none() && ow.index.keys == held);
                    let mut ww = match reuse {
                        Some(ow) => ow,
                        None => { let mut ww = World::new_pool(d[0] * B, d[1] * B, d[2] * B, w.seed, w.ambient); ww.cells = vec![ww.outside_air; held.len() * BRICK_CELLS]; ww }
                    };
                    // As `World::repool` leaves a new pool (every brick awake,
                    // nothing skipped), without its second copy of the cells.
                    let n = held.len();
                    ww.subs.clone_from(&w.subs); // the box's own, with any added to it
                    ww.index = crate::world::BrickIndex::build_in(held, [ww.bx, ww.by, ww.bz]);
                    ww.tallies.clear();
                    ww.tallies.resize(n, Tally::default());
                    ww.skip.clear();
                    ww.skip.resize(n, false);
                    ww.skip_needed.clear();
                    ww.skip_needed.resize(n, true);
                    ww.needed_cells = Vec::new();
                    ww.any_skip = false;
                    ww.kept.clear();
                    ww.sleep = crate::sleep::Sleep::new(n);
                    ww.wake_all();
                    ww.tick = w.tick;
                    ww.next = Vec::new();
                    // A new pool's body loads are empty (they are set and
                    // cleared around each window's settle).
                    ww.body_loads.clear();
                    ww.body_loads_was.clear();
                    // Cells written through set/get_mut: derived, and only the
                    // main world's count is compared, so a window's starts at 0.
                    ww.writes = 0;
                    // Only the sim's own world collects kept edits or steps on two
                    // levels; a window does neither.
                    ww.kept_edits = None;
                    ww.levelled = false;
                    // Fat burns in the reaction, which windows don't run.
                    ww.fat_bricks.clear();
                    // Read by the reaction only, which runs on the sim's own
                    // world: a new pool's.
                    ww.daylight_w_m2 = 0; ww.held_flames.clear();
                    // (A window's cells are filled as the world's are; only the
                    // sim's own world is asked which.)
                    ww.forget_filled();
                    // Every field of `World` is named here, so one added later
                    // fails to compile until it is reset above (or shown not to
                    // need it): set by `new_pool` and matched by `reuse`, or
                    // reset above.
                    let World { nx: _, ny: _, nz: _, bx: _, by: _, bz: _, subs: _, cells, next: _, tallies: _, seed: _, tick: _, ambient: _, outside_air: _, index: _, sleep: _, skip: _, skip_needed: _, any_skip: _, needed_cells: _, kept: _, gen: _, body_loads: _, body_loads_was: _, lying: _, lying_touch: _, lying_key: _, radiate_as: _, writes: _, kept_edits: _, levelled: _, fat_bricks: _, daylight_w_m2: _, held_flames: _, filled_at: _ } = &ww;
                    debug_assert_eq!(cells.len(), n * BRICK_CELLS, "a reused window pool has a cell per held brick");
                    ww
                }
            },
        };
        let keys = ww.index.keys.clone();
        per_chunk(&mut ww.cells, BRICK_CELLS, |s, out| self.window_brick(w, key_of_k(lo, keys[s]), out));
        keep_at.clear();
        keep_at.resize(keys.len(), usize::MAX);
        keep_saved.clear();
        for s in 0..keys.len() {
            if w.index.slot(key_of_k(lo, keys[s])).is_some() { continue }
            keep_at[s] = keep_saved.len();
            keep_saved.extend_from_slice(&ww.cells[s * BRICK_CELLS..(s + 1) * BRICK_CELLS]);
        }
        WindowBox { world: ww, keys, at: keep_at, saved: keep_saved, key, released: None }
    }

    /// A coarse cell's background: the gas its children's kept solids hold
    /// as fresh air at the ambient temperature (what it holds when nothing
    /// has happened there).
    pub fn background(&self, w: &World, c: usize) -> Fields {
        let c3 = self.cxyz(c);
        let mut f = [0i64; NF];
        for k in 0..KIDS {
            let g = kid_xyz(c3, k);
            let mut cell = crate::world::kept_of(w.get(g[0], g[1], g[2]));
            let vol = cell.gas_volume_ml(&w.subs);
            for j in 0..GASES { cell.gas[j] = Mass(FRESH_AIR[j].0 * vol / CELL_VOLUME_ML) }
            cell.energy = cell.gas_capacity() * w.ambient + cell.latent();
            for j in 0..GASES { f[j] += cell.gas[j].0 }
            f[ENERGY] += cell.energy.0;
        }
        f
    }

    /// The first window, if the pool holds any brick.
    pub fn window_opt(&self) -> Option<[[i32; 3]; 2]> { self.windows.first().copied() }

    /// Window `i` as a box of its own (its cells: the pool's, and ghosts
    /// for coarse bricks without cells), for radiation and the structure check.
    pub fn window_world(&self, w: &World, i: usize) -> World {
        let [lo, hi] = self.windows[i];
        let d: [usize; 3] = core::array::from_fn(|a| (hi[a] - lo[a] + 1) as usize);
        if !self.dense_windows {
            // Sparse: the pool's bricks, and the coarse ghosts light meets
            // something in; the rest is clear air, which radiation crosses
            // and sources as the full box's (`rad::held`). Light from decay
            // (ionising, which clear air stops too) keeps the full box.
            let mut held: Vec<[i32; 3]> = Vec::new();
            let mut cells: Vec<Cell> = Vec::new();
            let mut buf = vec![w.outside_air; BRICK_CELLS];
            let mut ionising = false;
            for z in 0..d[2] { for y in 0..d[1] { for x in 0..d[0] {
                let lk = [x as i32, y as i32, z as i32];
                let k = [lk[0] + lo[0], lk[1] + lo[1], lk[2] + lo[2]];
                let pool = w.index.slot(k);
                match pool {
                    Some(ws) => buf.copy_from_slice(&w.cells[ws * BRICK_CELLS..(ws + 1) * BRICK_CELLS]),
                    None => for (l, o) in buf.iter_mut().enumerate() {
                        let (lx, ly, lz) = World::local_xyz(l);
                        *o = self.ghost_cell(w, k[0] as usize * B + lx, k[1] as usize * B + ly, k[2] as usize * B + lz);
                    },
                }
                ionising |= buf.iter().any(|c| c.nuclear.0 != 0);
                if pool.is_some() || !buf.iter().all(|c| crate::rad::clear_cell(c, &w.subs)) { held.push(lk); cells.extend_from_slice(&buf) }
            } } }
            if !ionising {
                let at: std::collections::HashMap<[i32; 3], usize> = held.iter().enumerate().map(|(j, k)| (*k, j)).collect();
                let mut ww = World::new_pool(d[0] * B, d[1] * B, d[2] * B, w.seed, w.ambient);
                ww.subs = w.subs.clone(); // the box's own, with any added to it
                ww.repool(held, |_, k| { let j = at[&k] * BRICK_CELLS; cells[j..j + BRICK_CELLS].to_vec() });
                ww.tick = w.tick;
                ww.next = Vec::new();
                return ww;
            }
        }
        let mut ww = World::new(d[0] * B, d[1] * B, d[2] * B, w.seed, w.ambient);
        ww.tick = w.tick;
        ww.subs = w.subs.clone();
        for s in 0..ww.bricks() {
            let lk = ww.index.keys[s];
            let k = [lk[0] + lo[0], lk[1] + lo[1], lk[2] + lo[2]];
            let out = &mut ww.cells[s * BRICK_CELLS..(s + 1) * BRICK_CELLS];
            match w.index.slot(k) {
                Some(ws) => out.copy_from_slice(&w.cells[ws * BRICK_CELLS..(ws + 1) * BRICK_CELLS]),
                None => for (l, o) in out.iter_mut().enumerate() {
                    let (lx, ly, lz) = World::local_xyz(l);
                    *o = self.ghost_cell(w, k[0] as usize * B + lx, k[1] as usize * B + ly, k[2] as usize * B + lz);
                },
            }
        }
        // No next-cell buffer: radiation settles a window in place (`rad::settle`).
        ww.next = Vec::new();
        ww
    }

    /// Takes back what radiation, structure and bodies did in the window:
    /// refined bricks' cells as they are; whatever changed a coarse
    /// brick's cells goes to its coarse cells' registers (energy only:
    /// radiation moves no mass, and coarse bricks hold no bonds).
    /// Walks the windows' own light that left their boxes by a side or the
    /// floor ([`crate::rad::HandBack`], in the valley's cells, in order) on
    /// to the valley's ground ([`crate::rad::walk_outside`]). Read through
    /// the valley's cells (a coarse brick all clear air in one step); what
    /// it absorbs goes to the cell it lands in, a resident one's own stores,
    /// else the coarse cell's register, as `window_back` gives a window's
    /// changes; another window's cells take theirs for its next tick.
    /// Returns what was absorbed (booked back from the light gone out), how
    /// the rest ended, and the visible light each valley cell outside the
    /// windows received (red, green, blue µJ), by cell.
    pub fn walk_hand_backs(&mut self, w: &mut World, hbs: &[crate::rad::HandBack]) -> (i64, crate::rad::WalkedOut, Vec<([u16; 3], [i64; 3])>) {
        let mut out = crate::rad::WalkedOut::default();
        let mut deps: Vec<([i64; 3], i64, i64, usize, i64)> = Vec::new();
        {
            let wr: &World = w;
            let full_room = (R * R * R) as i64 * crate::substance::CELL_VOLUME_ML;
            let cell_at = |c: [i64; 3]| -> Option<Cell> { wr.inside(c[0], c[1], c[2]).then(|| *wr.get(c[0] as usize, c[1] as usize, c[2] as usize)) };
            let clear_brick = |c: [i64; 3]| -> bool {
                if !wr.inside(c[0], c[1], c[2]) { return false }
                let k = [(c[0] / B as i64) as i32, (c[1] / B as i64) as i32, (c[2] / B as i64) as i32];
                if wr.index.slot(k).is_some() || !self.p.sparse { return false }
                let c0 = [k[0] as usize * CPB, k[1] as usize * CPB, k[2] as usize * CPB];
                (0..CC).all(|j| self.cidx_opt(c0[0] + j % CPB, c0[1] + j / CPB % CPB, c0[2] + j / (CPB * CPB)).is_some_and(|cc| { let g = &self.geo[cc]; g.room == full_room && g.open == u64::MAX && g.leaf == 0 }))
            };
            // Each walk only reads; what they leave is applied below in the
            // hand-backs' order, so walking them side by side changes nothing.
            let walk = |hb: &crate::rad::HandBack| {
                let mut d = Vec::new();
                let o = crate::rad::walk_outside(hb, &wr.subs, &cell_at, &clear_brick, &mut |c, solid, gas, band, arrived| d.push((c, solid, gas, band, arrived)));
                (o, d)
            };
            #[cfg(feature = "parallel")]
            let walked: Vec<_> = if crate::world::parallel() { use rayon::prelude::*; hbs.par_iter().with_min_len(32).map(walk).collect() } else { hbs.iter().map(walk).collect() };
            #[cfg(not(feature = "parallel"))]
            let walked: Vec<_> = hbs.iter().map(walk).collect();
            for (o, d) in walked {
                out.gone += o.gone;
                out.limit += o.limit;
                deps.extend(d);
            }
        }
        let subs = w.subs.clone();
        let mut absorbed = 0i64;
        let mut seen: std::collections::BTreeMap<[u16; 3], [i64; 3]> = Default::default();
        for (c, solid, gas, band, arrived) in deps {
            let (x, y, z) = (c[0] as usize, c[1] as usize, c[2] as usize);
            absorbed += solid + gas;
            if solid + gas != 0 {
                // Where it goes, as `window_back` gives a window's changes:
                // a refined brick's cell keeps it; in a coarse brick a
                // resident cell's solid keeps its share where it keeps heat
                // (a generated world's, or `keeps_heat`) and the coarse
                // cell's register takes the rest (its air lives there).
                let k = [(x / B) as i32, (y / B) as i32, (z / B) as i32];
                let g = match self.slot_of(k) { Some(g) => g, None => self.track(w, k) };
                let resident = w.try_idx(x, y, z);
                let gen = self.gen.is_some();
                if !self.is_coarse[g] {
                    let i = resident.expect("a refined brick is resident");
                    let has_next = w.next.len() == w.cells.len();
                    let cell = w.get_mut(x, y, z);
                    cell.surface_store(&subs).0 += solid;
                    cell.energy.0 += gas;
                    if has_next { let n = &mut w.next[i]; n.surface_store(&subs).0 += solid; n.energy.0 += gas }
                } else {
                    let mut rest = solid + gas;
                    if let Some(i) = resident.filter(|&i| solid != 0 && (gen || keeps_heat(&w.cells[i], &subs))) {
                        for cell in [&mut w.cells[i], &mut w.next[i]] { cell.solid_energy.0 += solid }
                        rest -= solid;
                    } else if gen && resident.is_none() && solid != 0 {
                        let cc = self.coarse_of(x, y, z);
                        self.heat_ground(cc, solid);
                        rest -= solid;
                    } else if resident.is_none() && solid != 0 {
                        // A box's brick the pool doesn't hold: its kept solid (`heat_kept`).
                        heat_kept(w, k, &[(((z % B) * B + y % B) * B + x % B, solid, 0)]);
                        rest -= solid;
                    }
                    if rest != 0 { let cc = self.coarse_of(x, y, z); self.heat_air(cc, rest) }
                }
            }
            // Every cell it reached, inside a window too: the light left its
            // own window, so a window's own light never holds it, and the
            // ground of a window beside the fire's would read dark without it.
            if (1..=3).contains(&band) && arrived > 0 {
                seen.entry([x as u16, y as u16, z as u16]).or_default()[band - 1] += arrived;
            }
        }
        (absorbed, out, seen.into_iter().collect())
    }

    pub fn window_back(&mut self, w: &mut World, wb: &WindowBox, i: usize, implicit: &[(u32, i64)]) {
        let ww = &wb.world;
        let [lo, _] = self.windows[i];
        // Every brick of the box in order (x fastest, as a full box's), held
        // or not: the levels track each.
        for db in 0..ww.dense_bricks() {
            let lk = [(db % ww.bx) as i32, (db / ww.bx % ww.by) as i32, (db / (ww.bx * ww.by)) as i32];
            let k = [lk[0] + lo[0], lk[1] + lo[1], lk[2] + lo[2]];
            let g = match self.slot_of(k) { Some(g) => g, None => self.track(w, k) };
            let Some(s) = (if ww.index.full { Some(db) } else { ww.try_idx(lk[0] as usize * B, lk[1] as usize * B, lk[2] as usize * B).map(|i| i / BRICK_CELLS) }) else { continue };
            debug_assert_eq!(ww.index.keys[s], lk);
            let now = &ww.cells[s * BRICK_CELLS..(s + 1) * BRICK_CELLS];
            let ws = w.index.slot(k);
            if !self.is_coarse[g] {
                let ws = ws.expect("a refined brick is resident");
                w.cells[ws * BRICK_CELLS..(ws + 1) * BRICK_CELLS].copy_from_slice(now);
                continue;
            }
            let mut kept = Vec::new();
            for (l, c) in now.iter().enumerate() {
                let (lx, ly, lz) = World::local_xyz(l);
                let (x, y, z) = (k[0] as usize * B + lx, k[1] as usize * B + ly, k[2] as usize * B + lz);
                let was = match ws { Some(ws) => w.cells[ws * BRICK_CELLS + l], None => wb.saved[wb.at[s] + l] };
                assert_eq!((c.gas, c.water, c.ice, c.solid, c.substance), (was.gas, was.water, was.ice, was.solid, was.substance), "the window changed matter in a coarse brick");
                if c.bonds != was.bonds {
                    // A bond from a refined cell into the ring's rigid ground broke:
                    // the kept solid keeps the change, and the brick is refined next.
                    let ws = ws.expect("only the ring touches refined cells");
                    w.cells[ws * BRICK_CELLS + l].bonds = c.bonds;
                    w.next[ws * BRICK_CELLS + l].bonds = c.bonds;
                    self.touched[g] = true;
                }
                let mut d = (c.thermal().0 + c.nuclear.0) - (was.thermal().0 + was.nuclear.0);
                if d == 0 { continue }
                let cc = self.coarse_of(x, y, z);
                // A resident ring cell's solid keeps its own change: a roof
                // cooling to the night sky cools the roof, not the 40 cm
                // cell's air, whose heat capacity is a hundredth of the
                // stone's (given to the air, a sealed room's top drew air
                // and stirred it; issue #51), and blades warm and cool
                // themselves (`kept_heat` then gives the air what is its).
                let gen = self.gen.is_some();
                if let Some(ws) = ws.filter(|_| gen || keeps_heat(c, &w.subs)) {
                    let (ds, dk) = (c.solid_energy.0 - was.solid_energy.0, c.skin.0 - was.skin.0);
                    let i = ws * BRICK_CELLS + l;
                    for cell in [&mut w.cells[i], &mut w.next[i]] { cell.solid_energy.0 += ds; cell.skin.0 += dk }
                    d -= ds + dk;
                    if d == 0 { continue }
                } else if gen && ws.is_none() {
                    // Ground the pool doesn't hold: its solids' change
                    // (`heat_ground`), the rest to the air.
                    let s = (c.solid_energy.0 - was.solid_energy.0) + (c.skin.0 - was.skin.0);
                    if s != 0 { self.heat_ground(cc, s); d -= s }
                    if d == 0 { continue }
                } else if ws.is_none() {
                    // A box's: its kept solids keep it (`heat_kept`), the rest to the air.
                    let (ds, dk) = (c.solid_energy.0 - was.solid_energy.0, c.skin.0 - was.skin.0);
                    if ds != 0 || dk != 0 { kept.push((l, ds, dk)); d -= ds + dk }
                    if d == 0 { continue }
                }
                self.heat_air(cc, d);
            }
            heat_kept(w, k, &kept);
        }
        // What radiation left in the box's cells the window doesn't hold
        // (clear coarse air, by dense index: `rad::Light::implicit`) goes to
        // the coarse cell's register, as a held ghost's change would.
        // Summed per cell, in cell order, as a held ghost's one change would be.
        let mut by_cell = implicit.to_vec();
        by_cell.sort_unstable_by_key(|p| p.0);
        by_cell.dedup_by(|b, a| if a.0 == b.0 { a.1 += b.1; true } else { false });
        for &(d, e) in &by_cell {
            if e == 0 { continue }
            let (db, l) = (d as usize / BRICK_CELLS, d as usize % BRICK_CELLS);
            let (bx, by, bz) = (db % ww.bx, db / ww.bx % ww.by, db / (ww.bx * ww.by));
            let (lx, ly, lz) = World::local_xyz(l);
            let at = |b: usize, o: i32, l: usize| (b as i64 + o as i64) as usize * B + l;
            let cc = self.coarse_of(at(bx, lo[0], lx), at(by, lo[1], ly), at(bz, lo[2], lz));
            self.heat_air(cc, e);
        }
    }

    /// Bytes the level state holds (for memory reports): the coarse level's arrays.
    pub fn bytes(&self) -> usize {
        let n = self.coarse.len();
        let gen = self.gen.as_ref().map_or(0, |g| g.bg.len() * core::mem::size_of::<Fields>() + (g.gen_totals.len() + g.kept_totals.len()) * core::mem::size_of::<Totals>() + g.margin.len() * 24);
        n * (3 * core::mem::size_of::<Fields>() + core::mem::size_of::<[i64; GASES]>() + 8 + core::mem::size_of::<Geo>() + 4 + 1)
            + self.flow.vel.len() * 12 + self.flow.pressure.len() * 8 + self.is_coarse.len() * 6
            + self.bg_flow.as_ref().map_or(0, |b| b.vel.len() * 12 + b.pressure.len() * 8)
            + if self.slots.is_dense() { 0 } else { self.slots.len() * (12 + 24) } + gen
    }
}

/// A window's box, kept between ticks (derived: not in the hash or a
/// checkpoint; rebuilt from the pool whenever it is missing or stale).
pub struct WindowBox {
    pub world: World,
    keys: Vec<[i32; 3]>,
    /// Per brick of the box: where its ghost cells start in `saved` (a
    /// coarse brick without cells), else `usize::MAX`.
    at: Vec<usize>,
    saved: Vec<Cell>,
    key: ([[i32; 3]; 2], u64, u64),
    /// Between ticks the box's cells and ghosts are let go
    /// ([`WindowBox::release`]): how many of each to allocate again.
    released: Option<(usize, usize)>,
}

impl WindowBox {
    /// Bytes of the coarse ghosts it keeps to compare against (memory reports).
    pub fn saved_bytes(&self) -> usize { self.saved.capacity() * core::mem::size_of::<Cell>() + self.at.capacity() * 8 + self.keys.capacity() * 12 }

    /// Lets go of the box's cells (and, unless `lend`, its ghosts' copy)
    /// once a tick is done with them: the next [`Levels::refresh_window`]
    /// writes every one of them again, so holding them between ticks only
    /// kept the memory (some 111 kB a brick of the pool) under the rest of
    /// the step. With `lend` the cells' block is kept, empty, and the next
    /// tick's diffusion works in it ([`WindowBox::lent`]): it then allocates
    /// and first touches less than before, not more (measured 29 Dec on the
    /// burning 256 m valley: 160 k page faults a tick against 213 k; freeing
    /// both took 296 k).
    pub fn release(&mut self, lend: bool) {
        if self.released.is_some() { return }
        self.released = Some((self.world.cells.len(), self.saved.len()));
        if lend {
            // Lent: the cells' block kept, empty, for the next tick's phases
            // before the refresh to work in ([`WindowBox::lent`]).
            self.world.cells.clear();
            return;
        }
        self.world.cells = Vec::new();
        self.saved = Vec::new();
    }

    /// The room a box let go of with its cells' block kept lends (bytes,
    /// nothing in them): empty unless it was let go so.
    pub fn lent(&mut self) -> &mut [core::mem::MaybeUninit<u8>] {
        if self.released.is_none() { return &mut [] }
        let spare = self.world.cells.spare_capacity_mut();
        let n = core::mem::size_of_val(spare);
        // SAFETY: the spare room of a Vec<Cell> as bytes, none initialised.
        unsafe { core::slice::from_raw_parts_mut(spare.as_mut_ptr() as *mut core::mem::MaybeUninit<u8>, n) }
    }

    /// Back from [`WindowBox::release`]: the cells and ghosts allocated
    /// again (or the kept block filled), to be written over in full.
    fn restore(&mut self, fill: Cell) {
        if let Some((nc, ns)) = self.released.take() {
            if self.world.cells.capacity() >= nc { self.world.cells.clear(); self.world.cells.resize(nc, fill) } else { self.world.cells = vec![fill; nc] }
            if self.saved.len() != ns { self.saved = vec![fill; ns] }
        }
    }
}

#[inline]
fn ww_key(keys: &[[i32; 3]], s: usize) -> [i32; 3] { keys[s] }
#[inline]
/// `FV_DENSE_WINDOWS` set: windows hold every brick of their box (the test
/// switch [`Levels::dense_windows`], for comparing runs; never on in a browser).
fn dense_windows_asked() -> bool { std::env::var_os("FV_DENSE_WINDOWS").is_some() }

fn key_of_k(lo: [i32; 3], lk: [i32; 3]) -> [i32; 3] { [lk[0] + lo[0], lk[1] + lo[1], lk[2] + lo[2]] }

fn is_ground(c: &Cell) -> bool { c.substance == STONE || c.substance == SOIL || c.substance == ORE }

/// The cell under (x, y, z) is ground bonded to it.
fn bonded_ground_below(w: &World, x: usize, y: usize, z: usize) -> bool {
    let b = w.get(x, y, z - 1);
    is_ground(b) && b.bonds & crate::cell::BOND_Z != 0
}

/// Nothing heavier than loose grass rests on (x, y, z).
fn loose_above(w: &World, x: usize, y: usize, z: usize) -> bool {
    if z + 1 >= w.nz { return true }
    let a = w.get(x, y, z + 1);
    a.substance == NONE || is_ground(a) || (a.substance == GRASS && a.bonds == 0)
}

/// Whether (x, y, z) is bonded to any neighbour (its own bits are its + faces').
fn has_bond(w: &World, x: usize, y: usize, z: usize) -> bool {
    use crate::cell::{BOND_X, BOND_Y, BOND_Z};
    w.get(x, y, z).bonds != 0
        || (x > 0 && w.get(x - 1, y, z).bonds & BOND_X != 0)
        || (y > 0 && w.get(x, y - 1, z).bonds & BOND_Y != 0)
        || (z > 0 && w.get(x, y, z - 1).bonds & BOND_Z != 0)
}

fn add_totals(t: &mut Totals, o: &Totals, sign: i128) {
    t.thermal += sign * o.thermal;
    t.chemical += sign * o.chemical;
    t.nuclear += sign * o.nuclear;
    t.bodies += sign * o.bodies;
    t.solid_mass += sign * o.solid_mass;
    t.water_mass += sign * o.water_mass;
    for k in 0..GASES { t.gas_mass[k] += sign * o.gas_mass[k] }
}

/// A coarse cell's gas and gas energy as the books count them.
fn fields_totals(f: &Fields, t: &mut Totals, sign: i128) {
    t.thermal += sign * f[ENERGY] as i128;
    for k in 0..GASES {
        t.gas_mass[k] += sign * f[k] as i128;
        t.chemical += sign * (Mass(f[k]) * GAS_CHEMICAL[k]).0 as i128;
    }
}

// ───────────────────────────────────────────── a generated world

/// # Generated world ([`Levels::new_gen`])
///
/// The world is [`crate::gen`]'s: a seed, an edit log and the coarse air's
/// deviations from the background climate. The box may be kilometres
/// across; what it costs follows what happens in it, not its size.
///
/// - **Matter.** A brick that isn't resident is the generator's, with its
///   edits on top ([`crate::world::GenSource`]): nothing is stored for a
///   brick as generated, and an edited one keeps only its edited cells.
/// - **Coarse air.** The level state covers only the *level bricks*
///   ([`Slots`]): the resident bricks, every brick within [`MARGIN`] of
///   one and of the windows, and every brick whose coarse air is off the
///   background (and its 26 neighbours). Every other brick's coarse air is
///   the background climate for its kept solids
///   ([`crate::gen::Generator::quiet`]), and isn't stored or stepped; a
///   face between a level brick and one of those is closed, and the coarse
///   flow there is still air.
/// - **The background is still.** The background climate isn't a fixed
///   point of the coarse physics (moist ground's saturated pores give
///   vapour, and its latent heat, to the air; the lapse rate against one
///   ambient drives buoyancy): left alone, a covered region's air drifts
///   off it by kelvins and grams within seconds. So each coarse face moves
///   what it would move between the two cells' air less what it would move
///   between their background air (the climate's own steady exchange),
///   and the coarse flow's buoyancy and overpressure are counted from the
///   background's. Background air then stays exactly background; books
///   are exact either way (a face's flux is still antisymmetric).
/// - **The tolerance.** Quiet air on the coarse level never comes back to
///   the background exactly (pressure, the lapse rate against one ambient,
///   and the coarse flow keep it a little off), so exact storage would
///   keep every brick it ever touched. At each coarse step's end, a level
///   brick that holds no cells, isn't wanted for the margin, and whose 8
///   coarse cells are all within [`Params::tol`] of the background (as
///   are its covered neighbours') is let go: what its air held beyond the
///   background goes to the climate store in the [`Books`]
///   (`climate_thermal`, `climate_gas`), so the books stay exact and only
///   the field is approximated.
/// - **The books** count what differs from the generated world: per level
///   brick, its cells or kept solids and coarse air, less the generated
///   brick; and, for the bricks the levels don't cover, what their edits
///   change (kept up to date as bricks come and go).
/// - **Saves** hold the seed and parameters, the edit log, the coarse
///   record (the level bricks' coarse air as deviations from the
///   background, [`crate::gen::Coarse`]), and the resident state.
#[derive(Clone, Debug, Default)]
pub struct GenLevels {
    /// Per coarse cell: the background air for its kept solids (gas, gas energy).
    pub bg: Vec<Fields>,
    /// Per level brick: the generated brick's totals.
    pub gen_totals: Vec<Totals>,
    /// Per level brick: its kept solids' totals, while it isn't resident.
    pub kept_totals: Vec<Totals>,
    /// The bricks the levels don't cover: what their kept solids and
    /// background air differ from the generated bricks by (their edits).
    pub untracked: Totals,
    /// Bricks within [`MARGIN`] of a resident brick, inside a window, or
    /// against a side of a windows' flow (derived; worked out when the pool
    /// or the windows change).
    pub margin: std::collections::HashSet<[i32; 3]>,
    /// What `margin` was worked out from: the regrids, the bricks in the
    /// pool, and the windows ([`Levels::clusters`]), which follow the fire
    /// while the pool stays; last, the windows the flow was last solved over.
    margin_for: Option<(u64, usize, [Vec<[[i32; 3]; 2]>; 2])>,
    /// Counters (not state): level bricks let go and added.
    pub released: u64,
    pub added: u64,
}

/// Bricks around each resident brick the levels always cover: a fire's
/// reach ([`FIRE_REACH_BRICKS`]) and the regrid's buffer beyond it.
pub const MARGIN: i32 = FIRE_REACH_BRICKS + 1;

impl Levels {
    /// The levels of a generated world (`w.gen`): no brick refined, none
    /// covered yet. Use [`Levels::refine_keys`] to refine bricks.
    pub fn new_gen(w: &World, p: Params) -> Levels {
        let mut lv = Levels::new_gen_bare(w, p);
        // Edits made before the levels started: every edited brick the
        // levels don't cover (an import reads this total from its bytes).
        let u = lv.untracked_quick(w);
        lv.gen.as_mut().unwrap().untracked = u;
        lv
    }

    /// [`Levels::new_gen`] without the edits' total (`untracked` zero).
    fn new_gen_bare(w: &World, mut p: Params) -> Levels {
        assert!(w.gen.is_some(), "a generated world");
        p.sparse = true;
        let nb = [w.bx, w.by, w.bz];
        let nc = [w.nx / R, w.ny / R, w.nz / R];
        assert!(w.nx <= 1 << 16 && w.ny <= 1 << 16 && w.nz <= 1 << 16, "a box at most 65 536 cells along each axis (commands and the level edge hold u16 coordinates)");
        let slots = Slots::sparse(nb);
        let flow = CoarseFlow { n: nb, vel: Vec::new(), pressure: Vec::new(), wind: [0, 0], slots: std::sync::Arc::new(slots.clone()), exposure: CoarseExposure::default() };
        let lv = Levels {
            slots, gen: Some(Box::default()), to_climate: 0, to_climate_gas: [0; GASES], limiter_counts: [0; 2], step_inputs: None, bg_flow: Some(flow.clone()), purse: Vec::new(),
            p, nc, nb, coarse: Vec::new(), is_coarse: Vec::new(), age: Vec::new(), last_t: Vec::new(),
            flow, sub: 0, steps: 0, register: Vec::new(), pulled: Vec::new(), dc: Vec::new(),
            edge_tally: Tally::default(), touched: Vec::new(), why: Vec::new(), edges: Vec::new(), ghosts_of: Vec::new(), beside: Vec::new(),
            saved: Vec::new(), coarse_list: Vec::new(), fine_cell_steps: 0, coarse_cell_steps: 0, regrids_changed: 0, first_negative: None, dense_windows: dense_windows_asked(),
            geo: Vec::new(), windows: Vec::new(), hold: Vec::new(), refine_soon: Vec::new(), deferred: 0, limits: LIMITS, limit_now: LimitNow::Under, limit_cap: usize::MAX, limit_held: Vec::new(), window_lend: true,
        };
        lv
    }

    /// A generated world, at a coarse step's start: the background air and
    /// [`Geo`] of each refined level brick from its cells now (its solids
    /// change while refined; the coarse flow reads both).
    fn refresh_refined(&mut self, w: &World) {
        if self.gen.is_none() { return }
        for s in 0..self.slots.len() {
            if self.is_coarse[s] { continue }
            for c in s * CC..(s + 1) * CC {
                let (f, geo) = self.bg_geo(w, self.cxyz(c));
                self.gen.as_mut().unwrap().bg[c] = f;
                self.geo[c] = geo;
            }
        }
    }

    /// The level bricks in their canonical order: a whole box's slots, a
    /// generated world's sorted by key (z, y, x).
    pub fn brick_order(&self) -> Vec<usize> {
        let mut v: Vec<usize> = (0..self.slots.len()).collect();
        if self.gen.is_some() { v.sort_unstable_by_key(|&s| { let k = self.slots.keys[s]; (k[2], k[1], k[0]) }) }
        v
    }

    /// The coarse cells in their canonical order: a whole box's over the
    /// box (x fastest), a generated world's brick by brick in key order.
    pub fn cell_order(&self) -> Vec<usize> {
        if self.gen.is_some() { return self.brick_order().into_iter().flat_map(|s| s * CC..(s + 1) * CC).collect() }
        let nc = self.nc;
        let mut v = Vec::with_capacity(self.coarse.len());
        for z in 0..nc[2] { for y in 0..nc[1] { for x in 0..nc[0] { v.push(self.cidx(x, y, z)) } } }
        v
    }

    /// Coarse cell `c3`'s background air for its kept solids, and its [`Geo`].
    fn bg_geo(&self, w: &World, c3: [usize; 3]) -> (Fields, Geo) {
        let g = w.gen.as_ref().expect("a generated world");
        let subs = &w.subs;
        let z0 = g.corner[2] as i64 * B as i64;
        let (mut f, mut geo) = ([0i64; NF], Geo { room: 0, permeable: true, drag: 0, fuel: false, leaf: leaf_layers(w, c3), open: 0, pores: 0 });
        for k in 0..KIDS {
            let p = kid_xyz(c3, k);
            let cell = crate::world::kept_of(w.get(p[0], p[1], p[2]));
            let q = g.gen.quiet(&cell, z0 + p[2] as i64);
            for j in 0..GASES { f[j] += q.gas[j].0 }
            f[ENERGY] += q.energy.0;
            geo.room += cell.gas_volume_ml(subs);
            geo.permeable &= cell.permeable(subs);
            geo.open |= (transport::airy(&cell, subs) as u64) << k;
            geo.pores |= ((cell.gas_volume_ml(subs) > 0) as u64) << k;
            geo.drag += crate::flow::bed_drag(&cell, subs);
            geo.fuel |= cell.solid[VOLATILE].0 > 0 || cell.solid[CHAR].0 > 0;
        }
        geo.drag /= KIDS as i64;
        (f, geo)
    }

    /// A coarse cell of a brick the levels don't cover: background air.
    fn untracked_cell(&self, w: &World, c3: [usize; 3]) -> (Fields, Geo) { self.bg_geo(w, c3) }

    /// What coarse cell `c` would hold if the levels didn't cover it
    /// (the background air of a brick the levels don't cover): for measuring what a run added.
    pub fn untracked_fields(&self, w: &World, c: usize) -> Fields { self.bg_geo(w, self.cxyz(c)).0 }

    /// Brick `k`'s kept solids' totals (as the world reads them).
    fn kept_totals_of(w: &World, k: [i32; 3]) -> Totals {
        let mut t = Totals::default();
        let o = k.map(|v| v as usize * B);
        for l in 0..BRICK_CELLS {
            let (x, y, z) = World::local_xyz(l);
            t.add(&crate::world::kept_of(w.get(o[0] + x, o[1] + y, o[2] + z)), &w.subs);
        }
        t
    }

    fn note_kept_totals(&mut self, w: &World, s: usize) {
        let t = Levels::kept_totals_of(w, self.slots.keys[s]);
        self.gen.as_mut().expect("generated").kept_totals[s] = t;
    }

    /// What brick `s` adds to the books beyond its generated cells when its
    /// air is the background: its kept solids and background air, less the
    /// generated brick (zero unless it is edited).
    fn released_delta(&self, s: usize) -> Totals {
        let g = self.gen.as_ref().expect("generated");
        let mut t = g.kept_totals[s];
        for j in 0..CC { fields_totals(&g.bg[s * CC + j], &mut t, 1) }
        add_totals(&mut t, &g.gen_totals[s], -1);
        t
    }

    /// Covers brick `k` (not resident): a new level brick, coarse, its air
    /// the background. Returns its slot.
    pub fn track(&mut self, w: &World, k: [i32; 3]) -> usize {
        let t = self.track_reads(w, k);
        self.track_with(w, k, t, true)
    }

    /// [`Levels::track`] for each of `keys` in turn (what each reads of the
    /// world worked out first, on worker threads: it reads only the world).
    fn track_all(&mut self, w: &World, keys: &[[i32; 3]]) {
        let reads = per_index_min(keys.len(), 4, |i| self.track_reads(w, keys[i]));
        for (&k, t) in keys.iter().zip(reads) { self.track_with(w, k, t, false); }
        if !keys.is_empty() { self.sync_flow_slots() }
    }

    /// What tracking brick `k` reads of the world (only the world): its
    /// generated and kept totals, and each coarse cell's background air and [`Geo`].
    fn track_reads(&self, w: &World, k: [i32; 3]) -> (Totals, Totals, [(Fields, Geo); CC]) {
        let gw = w.gen.as_ref().expect("a generated world");
        let gen_totals = gw.gen.brick(gw.gkey(k)).totals(&w.subs);
        let kept = Levels::kept_totals_of(w, k);
        let cells = core::array::from_fn(|j| {
            let c3 = [k[0] as usize * CPB + j % CPB, k[1] as usize * CPB + j / CPB % CPB, k[2] as usize * CPB + j / (CPB * CPB)];
            self.bg_geo(w, c3)
        });
        (gen_totals, kept, cells)
    }

    /// The flows' slots: the levels' (after bricks were tracked).
    fn sync_flow_slots(&mut self) {
        self.flow.slots = std::sync::Arc::new(self.slots.clone());
        self.flow.move_leaves(None);
        if let Some(bf) = self.bg_flow.as_mut() { bf.slots = self.flow.slots.clone() }
    }

    /// Covers brick `k` from what [`Levels::track_reads`] read (`sync`: the
    /// flows' slots brought up to date too; else the caller does, once).
    fn track_with(&mut self, w: &World, k: [i32; 3], (gen_totals, kept, cells): (Totals, Totals, [(Fields, Geo); CC]), sync: bool) -> usize {
        assert!(self.gen.is_some() && self.slots.get(k).is_none() && w.index.slot(k).is_none());
        let s = self.slots.push(k);
        self.is_coarse.push(true);
        self.age.push(u32::MAX / 2);
        self.touched.push(false);
        for (f, geo) in cells {
            self.coarse.push(f);
            self.last_t.push(coarse_side(&f, geo.room, geo.permeable, geo.drag, w.ambient).t);
            self.register.push([0; NF]);
            self.pulled.push([0; GASES]);
            self.dc.push([0; NF]);
            self.geo.push(geo);
            self.ghosts_of.push(0);
            self.beside.push(false);
            self.gen.as_mut().unwrap().bg.push(f);
        }
        self.flow.vel.push([0; 3]);
        self.flow.pressure.push(0);
        if let Some(bf) = self.bg_flow.as_mut() { bf.vel.push([0; 3]); bf.pressure.push(0) }
        if sync { self.sync_flow_slots() }
        let g = self.gen.as_mut().unwrap();
        g.gen_totals.push(gen_totals);
        g.kept_totals.push(kept);
        g.added += 1;
        let d = self.released_delta(s);
        add_totals(&mut self.gen.as_mut().unwrap().untracked, &d, -1);
        s
    }

    /// Each level cell's background air's side (empty unless generated).
    fn bg_sides(&self, w: &World) -> Vec<CSide> {
        let Some(g) = self.gen.as_ref() else { return Vec::new() };
        (0..self.coarse.len()).map(|c| { let o = &self.geo[c]; coarse_side(&g.bg[c], o.room, o.permeable, o.drag, w.ambient) }).collect()
    }

    /// Whether level brick `s` is coarse with its air all within the
    /// tolerance of the background (a refined brick never is: its
    /// background isn't kept up to date while its solids change).
    fn quiet_brick(&self, s: usize, ambient: Temperature) -> bool {
        let tol = &self.p.tol;
        self.is_coarse[s] && (s * CC..(s + 1) * CC).all(|c| { let d = self.deviation(c, ambient); (0..NF).all(|f| d[f] <= tol[f]) })
    }

    /// How far coarse cell `c`'s air is off the background, in the
    /// tolerance's terms ([`Params::tol`]): each gas as µg per litre of the
    /// cell's gas room (at least a litre), and the gas temperature, mK. Air
    /// with no heat capacity at all counts any energy as off (`i64::MAX`).
    pub fn deviation(&self, c: usize, ambient: Temperature) -> Fields {
        let g = self.gen.as_ref().expect("generated");
        let (now, bg) = (&self.coarse[c], &g.bg[c]);
        let room = self.geo[c].room.max(1_000) as i128;
        let mut d = [0i64; NF];
        for k in 0..GASES { d[k] = ((now[k] - bg[k]).unsigned_abs() as i128 * 1_000 / room) as i64 }
        let geo = &self.geo[c];
        let (a, b) = (coarse_side(now, geo.room, geo.permeable, geo.drag, ambient), coarse_side(bg, geo.room, geo.permeable, geo.drag, ambient));
        d[ENERGY] = if a.cap > 0 && b.cap > 0 { (a.t - b.t).abs() } else if now[ENERGY] == bg[ENERGY] { 0 } else { i64::MAX };
        d
    }

    /// The bricks within [`MARGIN`] of a resident brick, and inside a
    /// window (worked out again only when the pool or the windows changed).
    /// The windows are split round the fire (`split_box`), so they change
    /// while the pool doesn't: a margin kept through that covered other
    /// ground than a world loaded from the save, which works it out afresh
    /// (WO31 bug 117).
    ///
    /// And the bricks against each side of the windows' flow ([`airs`]),
    /// as it is and as it will be next tick. The wind across those sides
    /// is the coarse flow's there: 0 in a brick the levels don't cover,
    /// whatever blows. A brick is let go by its air alone, not its wind, so
    /// beside a window whose corner holds no resident brick near, one was
    /// let go in a 600 mm/s wind; the running world still had its wind in
    /// the windows' copy of the coarse flow at the next step's start, a
    /// loaded one didn't (WO31 bug 119).
    fn update_margin(&mut self, w: &World) {
        let key = (self.regrids_changed, w.bricks(), [self.clusters(w), self.windows.clone()]);
        if self.gen.as_ref().is_some_and(|g| g.margin_for.as_ref() == Some(&key)) { return }
        let mut m = std::collections::HashSet::new();
        let r = MARGIN;
        for k in &w.index.keys {
            for dz in -r..=r { for dy in -r..=r { for dx in -r..=r {
                let q = [k[0] + dx, k[1] + dy, k[2] + dz];
                if (0..3).all(|a| q[a] >= 0 && (q[a] as usize) < self.nb[a]) { m.insert(q); }
            }}}
        }
        for [lo, hi] in &key.2[0] {
            for z in lo[2]..=hi[2] { for y in lo[1]..=hi[1] { for x in lo[0]..=hi[0] { m.insert([x, y, z]); } } }
        }
        for [lo, hi] in key.2.iter().flat_map(|wins| airs(wins)).flatten() {
            for a in 0..3 { for side in [lo[a] - 1, hi[a] + 1] {
                if side < 0 || side as usize >= self.nb[a] { continue }
                let (b, c) = ((a + 1) % 3, (a + 2) % 3);
                for v in lo[b]..=hi[b] { for u in lo[c]..=hi[c] {
                    let mut q = [side; 3];
                    (q[b], q[c]) = (v, u);
                    m.insert(q);
                }}
            }}
        }
        let g = self.gen.as_mut().unwrap();
        g.margin = m;
        g.margin_for = Some(key);
    }

    /// A generated world at a coarse step's end: lets go of the level
    /// bricks that are quiet (their air within the tolerance of the
    /// background, booked to the climate store), and covers every brick
    /// the margin wants and the neighbours of air that is off the
    /// background. Slots are then sorted by key.
    fn gen_step_end(&mut self, w: &World, books: &mut Books, release: bool) {
        if self.gen.is_none() { return }
        assert_eq!(self.sub, 0);
        self.update_margin(w);
        let n = self.slots.len();
        let quiet: Vec<bool> = per_index(n, |s| self.quiet_brick(s, w.ambient));
        let mut add: std::collections::BTreeSet<(i32, i32, i32)> = Default::default();
        let mut drop = vec![false; n];
        let g = self.gen.as_ref().unwrap();
        for s in 0..n {
            let k = self.slots.keys[s];
            if !quiet[s] {
                // Air off the background: cover its neighbours.
                for d in crate::world::NEIGHBOUR_STEPS {
                    let q = [k[0] + d[0], k[1] + d[1], k[2] + d[2]];
                    if (0..3).all(|a| q[a] >= 0 && (q[a] as usize) < self.nb[a]) && self.slots.get(q).is_none() { add.insert((q[2], q[1], q[0])); }
                }
                continue;
            }
            if !release || !self.is_coarse[s] || self.touched[s] || g.margin.contains(&k) || w.index.slot(k).is_some() { continue }
            let calm = crate::world::NEIGHBOUR_STEPS.iter().all(|d| self.slots.get([k[0] + d[0], k[1] + d[1], k[2] + d[2]]).map_or(true, |t| quiet[t]));
            if calm { drop[s] = true }
        }
        for k in &g.margin { if self.slots.get(*k).is_none() { add.insert((k[2], k[1], k[0])); } }
        if add.is_empty() && !drop.iter().any(|&d| d) && self.sorted() { return }
        // Let go: the air beyond the background to the climate store.
        for s in 0..n {
            if !drop[s] { continue }
            let g = self.gen.as_ref().unwrap();
            for c in s * CC..(s + 1) * CC {
                for k in 0..GASES { books.climate_gas[k] += (self.coarse[c][k] - g.bg[c][k]) as i128 }
                books.climate_thermal += (self.coarse[c][ENERGY] - g.bg[c][ENERGY]) as i128;
            }
            let d = self.released_delta(s);
            let g = self.gen.as_mut().unwrap();
            add_totals(&mut g.untracked, &d, 1);
            g.released += 1;
        }
        let add: Vec<[i32; 3]> = add.into_iter().map(|(z, y, x)| [x, y, z]).collect();
        self.track_all(w, &add);
        let keep: Vec<bool> = (0..self.slots.len()).map(|s| s >= n || !drop[s]).collect();
        self.compact(&keep);
    }

    fn sorted(&self) -> bool { self.slots.keys.windows(2).all(|p| (p[0][2], p[0][1], p[0][0]) < (p[1][2], p[1][1], p[1][0])) }

    /// Keeps the level bricks in `keep`, sorted by key (between coarse
    /// steps: the registers are empty; the edge is found again at the next
    /// step's start).
    fn compact(&mut self, keep: &[bool]) {
        let mut order: Vec<usize> = (0..self.slots.len()).filter(|&s| keep[s]).collect();
        order.sort_unstable_by_key(|&s| { let k = self.slots.keys[s]; (k[2], k[1], k[0]) });
        fn per<T: Clone>(v: &mut Vec<T>, order: &[usize]) { *v = order.iter().map(|&s| v[s].clone()).collect() }
        fn per_c<T: Clone>(v: &mut Vec<T>, order: &[usize]) {
            let mut out = Vec::with_capacity(order.len() * CC);
            for &s in order { out.extend_from_slice(&v[s * CC..(s + 1) * CC]) }
            *v = out;
        }
        let keys: Vec<[i32; 3]> = order.iter().map(|&s| self.slots.keys[s]).collect();
        // The first negative cell found keeps pointing at the same cell.
        if let Some((step, c)) = self.first_negative {
            let to = order.iter().position(|&s| s == c / CC).unwrap_or(0);
            self.first_negative = Some((step, to * CC + c % CC));
        }
        self.slots = Slots::of(self.nb, keys);
        per(&mut self.is_coarse, &order);
        per(&mut self.age, &order);
        per(&mut self.touched, &order);
        per(&mut self.flow.vel, &order);
        per(&mut self.flow.pressure, &order);
        if let Some(bf) = self.bg_flow.as_mut() { per(&mut bf.vel, &order); per(&mut bf.pressure, &order) }
        per_c(&mut self.coarse, &order);
        per_c(&mut self.last_t, &order);
        per_c(&mut self.register, &order);
        per_c(&mut self.pulled, &order);
        per_c(&mut self.dc, &order);
        per_c(&mut self.geo, &order);
        per_c(&mut self.ghosts_of, &order);
        per_c(&mut self.beside, &order);
        let g = self.gen.as_mut().unwrap();
        per_c(&mut g.bg, &order);
        per(&mut g.gen_totals, &order);
        per(&mut g.kept_totals, &order);
        self.flow.slots = std::sync::Arc::new(self.slots.clone());
        self.flow.move_leaves(Some(&order));
        if let Some(bf) = self.bg_flow.as_mut() { bf.slots = self.flow.slots.clone() }
        self.edges.clear();
    }

    /// For an edit between ticks that needs 10 cm cells (planting, a body,
    /// rot on coarse ground): refines `keys` ([`Levels::refine_keys`]) and
    /// says `true` if the levels are at a coarse step's boundary, else does
    /// nothing and says `false`: keep the edit and ask again after the next
    /// tick (a boundary comes within one coarse step). No state is kept
    /// here, so a save between asks carries on identically. Bricks no
    /// tracked slot covers are covered first, so untouched ground refines
    /// too (`refine_soon` passes them over).
    pub fn refine_at_boundary(&mut self, w: &mut World, books: &mut Books, keys: &[[i32; 3]]) -> bool {
        if self.sub != 0 { return false }
        self.refine_keys(w, books, keys);
        true
    }

    /// Refines the bricks `keys` of a generated world (between coarse
    /// steps): covers them and the margin around them, then refines them.
    pub fn refine_keys(&mut self, w: &mut World, books: &mut Books, keys: &[[i32; 3]]) {
        assert_eq!(self.sub, 0);
        let r = MARGIN + self.p.ring.max(1);
        let mut add = std::collections::BTreeSet::new();
        for k in keys {
            for dz in -r..=r { for dy in -r..=r { for dx in -r..=r {
                let q = [k[0] + dx, k[1] + dy, k[2] + dz];
                if (0..3).all(|a| q[a] >= 0 && (q[a] as usize) < self.nb[a]) && self.slots.get(q).is_none() && w.index.slot(q).is_none() { add.insert((q[2], q[1], q[0])); }
            }}}
        }
        let add: Vec<[i32; 3]> = add.into_iter().map(|(z, y, x)| [x, y, z]).collect();
        self.track_all(w, &add);
        let keep = vec![true; self.slots.len()];
        self.compact(&keep);
        let want: Vec<bool> = (0..self.slots.len()).map(|s| self.is_coarse[s] && !keys.contains(&self.slots.keys[s])).collect();
        self.set_coarse(w, &want);
        self.gen_step_end(w, books, false);
        self.find_edges(w);
        self.set_skip(w);
    }

    /// Recomputes what's derived for a generated world's level bricks after
    /// an import: background air, generated and kept totals (what the
    /// edits of the bricks not covered change is saved: it would take
    /// reading every edit region).
    fn regen_derived(&mut self, w: &World) {
        let n = self.slots.len();
        let mut g = GenLevels::default();
        let gw = w.gen.as_ref().expect("generated");
        for s in 0..n {
            let k = self.slots.keys[s];
            g.gen_totals.push(gw.gen.brick(gw.gkey(k)).totals(&w.subs));
            g.kept_totals.push(if w.index.slot(k).is_none() { Levels::kept_totals_of(w, k) } else { Totals::default() });
            for j in 0..CC {
                let c3 = [k[0] as usize * CPB + j % CPB, k[1] as usize * CPB + j / CPB % CPB, k[2] as usize * CPB + j / (CPB * CPB)];
                g.bg.push(self.bg_geo(w, c3).0);
            }
        }
        let untracked = self.gen.as_ref().map_or_else(Totals::default, |g| g.untracked);
        g.untracked = untracked;
        self.gen = Some(Box::new(g));
    }

    /// [`Levels::untracked_edits`] from the edit index: a region wholly
    /// inside the box, with no resident brick, counts its saved total (it
    /// isn't read) while no brick is covered; any other region is read.
    pub fn untracked_quick(&self, w: &World) -> Totals {
        let gw = w.gen.as_ref().expect("generated");
        let (c, nb) = (gw.corner, self.nb.map(|v| v as i32));
        // A resident brick counts its cells as they are now: its region is read.
        let resident: std::collections::HashSet<[i32; 2]> = w.index.keys.iter().map(|&k| crate::gen::region_of(gw.gkey(k))).collect();
        let mut untracked = Totals::default();
        for s in gw.edits.summaries() {
            let lo = [s.region[0] * crate::gen::REGION_BRICKS - c[0], s.region[1] * crate::gen::REGION_BRICKS - c[1], s.z[0] - c[2]];
            let hi = [lo[0] + crate::gen::REGION_BRICKS - 1, lo[1] + crate::gen::REGION_BRICKS - 1, s.z[1] - c[2]];
            if (0..3).any(|a| hi[a] < 0 || lo[a] >= nb[a]) { continue }
            if self.slots.len() == 0 && !resident.contains(&s.region) && (0..3).all(|a| lo[a] >= 0 && hi[a] < nb[a]) {
                for (t, d) in untracked.words_mut().into_iter().zip(s.delta.words()) { *t += d }
                continue;
            }
            for k in gw.edits.keys_in(s.region) { add_totals(&mut untracked, &self.untracked_brick(w, [k[0] - c[0], k[1] - c[1], k[2] - c[2]]), 1) }
        }
        untracked
    }

    /// What box brick `k` adds to the books if it is in the box and the
    /// levels don't cover it: its kept solids and background air, less its
    /// generated brick.
    fn untracked_brick(&self, w: &World, k: [i32; 3]) -> Totals {
        let gw = w.gen.as_ref().expect("generated");
        if !(0..3).all(|a| k[a] >= 0 && (k[a] as usize) < self.nb[a]) || self.slots.get(k).is_some() { return Totals::default() }
        let mut t = Levels::kept_totals_of(w, k);
        for j in 0..CC {
            let c3 = [k[0] as usize * CPB + j % CPB, k[1] as usize * CPB + j / CPB % CPB, k[2] as usize * CPB + j / (CPB * CPB)];
            fields_totals(&self.bg_geo(w, c3).0, &mut t, 1);
        }
        add_totals(&mut t, &gw.gen.brick(gw.gkey(k)).totals(&w.subs), -1);
        t
    }

    /// What the edited bricks the levels don't cover add to the books:
    /// their kept solids and background air, less their generated bricks
    /// (worked out from every edited brick: the levels keep this total as
    /// bricks come and go, and tests check it against this).
    pub fn untracked_edits(&self, w: &World) -> Totals {
        let gw = w.gen.as_ref().expect("generated");
        let c = gw.corner;
        let mut untracked = Totals::default();
        for k in gw.edits.keys() { add_totals(&mut untracked, &self.untracked_brick(w, [k[0] - c[0], k[1] - c[1], k[2] - c[2]]), 1) }
        untracked
    }

    /// The coarse record: the uncovered level cells' air as deviations
    /// from the background, keyed in the generator's coarse cells (40 cm).
    pub fn coarse_record(&self, w: &World) -> crate::gen::Coarse {
        let g = self.gen.as_ref().expect("generated");
        let corner = w.gen.as_ref().expect("generated").corner;
        let mut out = crate::gen::Coarse::new(R as i64);
        for c in self.cell_order() {
            if self.covered(c) { continue }
            let mut d = crate::gen::Dev::default();
            for k in 0..GASES { d.gas[k] = self.coarse[c][k] - g.bg[c][k] }
            d.energy = self.coarse[c][ENERGY] - g.bg[c][ENERGY];
            if d.is_zero() { continue }
            let c3 = self.cxyz(c);
            out.add(core::array::from_fn(|a| c3[a] as i32 + corner[a] * CPB as i32), d);
        }
        out
    }

    /// A generated world's level state (after `sub` and `steps`): the
    /// level bricks and their flags and flow, the covered cells' sums (the
    /// uncovered ones are the coarse record's, in the save), and the
    /// registers mid-step. Zigzag varints.
    fn export_gen(&self, out: &mut Vec<u8>) {
        fn var(out: &mut Vec<u8>, mut v: u64) { while v >= 0x80 { out.push(v as u8 | 0x80); v >>= 7 } out.push(v as u8) }
        fn zig(out: &mut Vec<u8>, v: i64) { var(out, ((v << 1) ^ (v >> 63)) as u64) }
        let p = &self.p;
        for v in p.tol { zig(out, v) }
        // (Ring r with splitting at s %: -1 - r, then s; without: r, as before.)
        if p.split == 0 { zig(out, p.ring as i64) } else { zig(out, -1 - p.ring as i64); zig(out, p.split as i64) }
        let t = &self.edge_tally;
        zig(out, t.energy_in); for v in t.gas_in { zig(out, v) } zig(out, t.radiation_in); zig(out, t.radiation_out);
        zig(out, self.flow.wind[0]); zig(out, self.flow.wind[1]);
        let bricks = self.brick_order();
        var(out, bricks.len() as u64);
        let mut last = [0i64; 3];
        for &b in &bricks {
            let k = self.slots.keys[b];
            for a in 0..3 { zig(out, k[a] as i64 - last[a]); last[a] = k[a] as i64 }
            var(out, self.is_coarse[b] as u64 | (self.touched[b] as u64) << 1);
            var(out, self.age[b] as u64);
            for v in self.flow.vel[b] { zig(out, v as i64) }
            zig(out, self.flow.pressure[b]);
            for c in b * CC..(b + 1) * CC {
                zig(out, self.last_t[c]);
                if self.covered(c) { for f in 0..NF { zig(out, self.coarse[c][f]) } }
                if self.sub != 0 {
                    for f in 0..NF { zig(out, self.register[c][f]); zig(out, self.dc[c][f]) }
                    for k in 0..GASES { zig(out, self.pulled[c][k]) }
                }
            }
        }
        var(out, self.windows.len() as u64);
        for k in self.windows.iter().flatten().flatten() { zig(out, *k as i64) }
        // What the edited bricks the levels don't cover add to the books.
        let u = self.gen.as_ref().expect("generated").untracked;
        for v in u.words() { var128(out, ((v << 1) ^ (v >> 127)) as u128) }
    }

    /// [`Levels::export_gen`]'s bytes back, over the world they were saved
    /// with (its pool, edits and the coarse record in `w`… see
    /// `checkpoint`): the record is applied by the caller.
    fn try_import_gen(bytes: &[u8], w: &mut World) -> Result<Levels, String> {
        let mut r = Rd::new(bytes);
        let (reflux, regrid_every, keep, buffer, tags, fixed, order) = Levels::read_head(&mut r)?;
        let sub = r.i64() as u64;
        let steps = r.i64() as u64;
        let tol: Fields = core::array::from_fn(|_| r.zig());
        let (ring, split) = match r.zig() { v if v < 0 => (-1 - v, r.zig() as u32), v => (v, 0) };
        r.ok()?;
        check_counts(sub, steps)?;
        let ring = check_ring(ring)?;
        // A generated world's ring and buffer make bricks resident across a
        // valley at its first regrid, each some 140 kB: within what the
        // generated scenes use (ring 1, or 2 in `gen_world.rs`; buffer 1),
        // [`MAX_GEN_RING`]. And no fixed levels: nothing sets them on a
        // generated world (`Sim::enable_levels_gen` takes none), and a regrid
        // adds level bricks they wouldn't cover.
        if ring as i64 > MAX_GEN_RING || buffer as i64 > MAX_GEN_RING { return Err(format!("a generated world's ring of {ring} or buffer of {buffer} bricks (0 to {MAX_GEN_RING})")) }
        if fixed.is_some() { return Err("fixed levels in a generated world".into()) }
        if !(w.nx <= 1 << 16 && w.ny <= 1 << 16 && w.nz <= 1 << 16) { return Err("a level box over 65 536 cells along an axis".into()) }
        let p = Params { reflux, regrid_every, keep, buffer, tags, fixed, order, sparse: true, ring, tol, split };
        let mut lv = Levels::new_gen_bare(w, p);
        lv.sub = sub;
        lv.steps = steps;
        let edge = |r: &mut Rd| { let v = r.zig(); edge_tally(r, v) };
        lv.edge_tally.energy_in = edge(&mut r);
        for k in 0..GASES { lv.edge_tally.gas_in[k] = edge(&mut r) }
        lv.edge_tally.radiation_in = edge(&mut r);
        lv.edge_tally.radiation_out = edge(&mut r);
        lv.flow.wind = [r.zig(), r.zig()];
        if lv.flow.wind.iter().any(|v| v.unsigned_abs() > crate::flow::MAX_WIND as u64) { r.ok()?; return Err("a coarse wind out of bounds".into()) }
        let n = r.var();
        // (At most MAX_GEN_LEVEL_BRICKS, before any is made.)
        if n > MAX_GEN_LEVEL_BRICKS { r.ok()?; return Err(format!("{n} level bricks, more than a generated world may hold ({MAX_GEN_LEVEL_BRICKS})")) }
        // (A brick takes 9 bytes at least, and one more for each coarse cell.)
        let n = r.count(n, 9 + CC, "level bricks");
        let mut last = [0i64; 3];
        let mut keys: Vec<[i32; 3]> = Vec::with_capacity(n);
        for _ in 0..n {
            for a in 0..3 { last[a] = last[a].wrapping_add(r.zig()) }
            let k = last.map(|v| v as i32);
            if r.failed() { break }
            if !(0..3).all(|a| last[a] >= 0 && last[a] < lv.nb[a] as i64) { return Err(format!("a level brick {last:?} outside the box")) }
            if keys.last().is_some_and(|l| (l[2], l[1], l[0]) >= (k[2], k[1], k[0])) { return Err("level bricks out of order".into()) }
            keys.push(k);
            let flags = r.var();
            lv.is_coarse.push(flags & 1 != 0);
            lv.touched.push(flags & 2 != 0);
            lv.age.push(r.var() as u32);
            lv.flow.vel.push(core::array::from_fn(|_| { let v = r.zig(); r.speed_of(v) }));
            lv.flow.pressure.push({ let v = r.zig(); r.pressure_of(v) });
            for _ in 0..CC {
                let v = r.zig();
                lv.last_t.push(r.temperature(v));
                let covered = flags & 1 == 0;
                lv.coarse.push(if covered { core::array::from_fn(|f| { let v = r.zig(); coarse_amount(&mut r, f, v) }) } else { [0; NF] });
                let (mut reg, mut dc, mut pulled) = ([0; NF], [0; NF], [0; GASES]);
                if sub != 0 {
                    for f in 0..NF { let v = r.zig(); reg[f] = coarse_amount(&mut r, f, v); let v = r.zig(); dc[f] = coarse_amount(&mut r, f, v) }
                    for k in 0..GASES { let v = r.zig(); pulled[k] = coarse_amount(&mut r, k, v) }
                }
                lv.register.push(reg);
                lv.dc.push(dc);
                lv.pulled.push(pulled);
                lv.ghosts_of.push(0);
                lv.beside.push(false);
            }
        }
        r.ok()?;
        let nw = r.var();
        let nw = r.count(nw, 6, "the level windows");
        lv.windows = (0..nw).map(|_| { let mut win = [[0i32; 3]; 2]; for k in win.iter_mut().flatten() { *k = r.zig() as i32 } win }).collect();
        let mut words = [0i128; Totals::WORDS];
        // (What edits add to the books: within `ledger::MAX_BOOK`, as they.)
        for v in words.iter_mut() { *v = r.zig128(); if v.unsigned_abs() > crate::ledger::MAX_BOOK as u128 { r.fail(format!("a total of the books of {v} out of bounds")) } }
        let untracked = Totals::from_words(&words);
        r.done("the level state")?;
        lv.check_windows()?;
        if lv.p.fixed.as_ref().is_some_and(|f| f.len() < n) { return Err("fixed levels for fewer bricks than the level's".into()) }
        // Every resident brick is a level brick, and every refined level
        // brick resident (its cells are the world's own).
        if let Some(k) = w.index.keys.iter().find(|k| keys.binary_search_by_key(&(k[2], k[1], k[0]), |l| (l[2], l[1], l[0])).is_err()) { return Err(format!("a resident brick {k:?} the levels don't cover")) }
        if let Some(k) = keys.iter().zip(&lv.is_coarse).find(|(k, &c)| !c && w.index.slot(**k).is_none()).map(|(k, _)| k) { return Err(format!("a refined level brick {k:?} that isn't resident")) }
        lv.slots = Slots::of(lv.nb, keys);
        lv.flow.slots = std::sync::Arc::new(lv.slots.clone());
        // (Sized here; `import_bg_flow`, or `seed_bg_flow` for a save from
        // before it, fills it in.)
        if let Some(bf) = lv.bg_flow.as_mut() { bf.vel = vec![[0; 3]; n]; bf.pressure = vec![0; n]; bf.slots = lv.flow.slots.clone() }
        // Derived: background air, totals, each coarse cell's kept solids.
        lv.gen.as_mut().expect("generated").untracked = untracked;
        lv.regen_derived(w);
        lv.geo = (0..lv.coarse.len()).map(|c| lv.bg_geo(w, lv.cxyz(c)).1).collect();
        Ok(lv)
    }

    /// After an import: the uncovered cells' air, from the coarse record
    /// (the background plus each deviation), and the derived edge state.
    pub fn finish_import_gen(&mut self, w: &mut World, record: &crate::gen::Coarse) {
        let corner = w.gen.as_ref().expect("generated").corner;
        let g = self.gen.as_ref().expect("generated");
        for c in 0..self.coarse.len() {
            if self.covered(c) { continue }
            let c3 = self.cxyz(c);
            let d = record.get(core::array::from_fn(|a| c3[a] as i32 + corner[a] * CPB as i32));
            for k in 0..GASES { self.coarse[c][k] = g.bg[c][k] + d.gas[k] }
            self.coarse[c][ENERGY] = g.bg[c][ENERGY] + d.energy;
        }
        self.find_edges(w);
        self.coarse_list = (0..w.bricks()).filter(|&b| self.is_coarse[self.g_of(w, b)]).collect();
        self.saved = self.coarse_list.iter().flat_map(|&b| w.cells[b * BRICK_CELLS..(b + 1) * BRICK_CELLS].to_vec()).collect();
        for &b in &self.coarse_list { let r = b * BRICK_CELLS..(b + 1) * BRICK_CELLS; let (c, n) = (&w.cells, &mut w.next); n[r.clone()].copy_from_slice(&c[r]) }
        self.set_skip(w);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Ground a box's pool doesn't hold thaws and freezes as heat comes and
    /// goes ([`heat_kept`]), its energy exact: never left as ice above 0 °C
    /// or water below it.
    #[test]
    fn kept_ground_thaws_and_freezes_with_the_heat_it_is_given() {
        use crate::{cell::Cell, substance::*, units::*, world::{Kept, World}};
        let mut w = World::new(16, 8, 8, 3, celsius(-5));
        let subs = w.subs.clone();
        let mut soil = Cell::solid_of(SOIL, 1000, 200, celsius(-5), &subs);
        (soil.ice, soil.water) = (soil.water, Mass(0));
        soil.set_temperature(celsius(-5), &subs);
        w.kept.insert([1, 0, 0], Kept::of(&vec![soil; crate::world::BRICK_CELLS]));
        let past = |c: &Cell| { let t = c.solid_temperature(&subs); c.ice.0 > 0 && t.0 > celsius(0).0 + 500 || c.water.0 > 0 && t.0 < celsius(0).0 - 500 };
        let held = |w: &World| (0..crate::world::BRICK_CELLS).map(|l| w.kept[&[1, 0, 0]].cell(l)).fold((0i128, 0i64, 0i64, 0), |a, c| (a.0 + (c.thermal() + c.chemical(&subs)).0 as i128, a.1 + c.ice.0, a.2 + c.water.0, a.3 + past(&c) as i32));
        let start = held(&w);
        let mut given = 0i128;
        // (The core's share and the surface's by their capacities: 40 kJ, then back.)
        let (cs, ct) = (soil.skin_capacity(&subs).0, soil.solid_capacity(&subs).0);
        let mut seen = [false; 2];
        for t in 0..80 {
            let e = if t < 40 { 1_000_000_000i64 } else { -1_000_000_000 };
            let k = (e as i128 * cs as i128 / ct as i128) as i64;
            heat_kept(&mut w, [1, 0, 0], &[(7, e - k, k), (300, e - k, k)]);
            given += 2 * e as i128;
            let now = held(&w);
            assert_eq!((now.0 - start.0, now.1 + now.2, now.3), (given, start.1, 0), "step {t}");
            seen[0] |= now.2 > 0;
            seen[1] |= t > 40 && now.1 > start.1 / 2 && now.2 < start.1 / 256;
        }
        assert_eq!(seen, [true, true], "it thawed, and froze again: {:?}", held(&w));
    }

    thread_local! {
        /// Later carrying sub-steps whose kept faces were checked against
        /// the full walk (`coarse_fluxes_into`), the faces checked, the
        /// windows' faces there were, and those of them whose lower cell's
        /// outflow shares are scaled down (past all it holds in a sub-step).
        pub(super) static KEPT_CHECKED: std::cell::Cell<[u64; 4]> = const { std::cell::Cell::new([0; 4]) };
        /// Instead of `COARSE_MAX_STEPS`, where a test sets it.
        pub(super) static MOST_STEPS: std::cell::Cell<Option<i64>> = const { std::cell::Cell::new(None) };
    }

    /// The coarse step keeps each face's carrying parts from its first
    /// sub-step (`CarryFace`). A windy generated valley with ground held
    /// finely has windows' faces, netted against the background under the
    /// window's own flow: in every later sub-step, the faces kept are those
    /// that walking every cell again gives (asserted in
    /// `coarse_fluxes_into`, in tests; this makes sure it is reached).
    #[test]
    fn faces_kept_over_the_sub_steps_hold_in_a_windy_valley_with_windows() {
        use crate::gen::{Edits, Generator, Params as GenParams};
        // As the game steps, then in the strongest wind the flow carries with
        // only two sub-steps allowed: cells then send out more than they hold
        // in one, and their shares are scaled down (a window's faces' by the
        // window's flow). No wind tried takes more sub-steps than the game
        // allows, so only this shows the scaling.
        for (most, wind) in [(None, [6_000, 2_000]), (Some(2), [crate::flow::MAX_SPEED; 2])] {
            MOST_STEPS.with(|m| m.set(most));
            let g = Generator::new(7, GenParams { lake_tile: 1_024, tile_margin: 256, ..GenParams::default() });
            let (x, y) = (g.params().valley_x + 60, 160);
            let z = g.height(x, y) + 1;
            let n = 10;
            let (x0, y0) = ((x / 8) as i32 - n / 2, (y / 8) as i32 - n / 2);
            let (mut lo, mut hi) = (i32::MAX, i32::MIN);
            for by in y0..y0 + n { for bx in x0..x0 + n { let (a, b) = g.column_span(bx, by); lo = lo.min(a); hi = hi.max(b) } }
            let w = g.pool(Edits::new(), [x0, y0, lo], [n as usize, n as usize, (hi - lo + 3) as usize], (g.params().floor_z / 8) as i32);
            let mut sim = crate::sim::Sim::new(w, crate::rad::Sky::afternoon());
            sim.flow.wind_mean = wind;
            sim.enable_levels_gen(Params::default(), &[[(x / 8) as i32 - x0, (y / 8) as i32 - y0, (z / 8) as i32 - lo]]);
            KEPT_CHECKED.with(|k| k.set([0; 4]));
            for _ in 0..80 { sim.step(); }
            assert_eq!((sim.energy_gap(), sim.mass_gap()), (0, 0));
            let [subs, faces, windows, scaled] = KEPT_CHECKED.with(|k| k.get());
            eprintln!("most sub-steps {most:?}: {subs} later sub-steps, {faces} faces kept, {windows} windows' faces, {scaled} of them scaled");
            assert!(subs > 0 && faces > 0 && windows > 0, "nothing was checked");
            assert!(most.is_none() || scaled > 0, "no window's face was scaled");
        }
        MOST_STEPS.with(|m| m.set(None));
    }

    /// Bug 107: the coarse flow's wind exposure (its distances, shut box
    /// sides and coarse correction) is worked out again only when the
    /// blocks' openness and open areas change, as compared slot by slot. At
    /// a coarse step's end `compact` lets go of level bricks and sorts in new
    /// ones, so the slots move; where the openness and open areas then
    /// happened to line up with the key slot by slot (built by hand here:
    /// the next step's are the key's), the next step kept the exposure
    /// worked out for the bricks there before. A save made just after the
    /// move works it out afresh over the bricks as they are, so a load
    /// played on differently.
    #[test]
    fn bug_107_slots_moved_at_a_steps_end_work_the_wind_exposure_out_afresh() {
        use crate::gen::{Edits, Generator, Params as GenParams};
        let g = Generator::new(7, GenParams { lake_tile: 1_024, tile_margin: 256, ..GenParams::default() });
        // Ground refined beside the river, as `checkpoint_fuzz.rs`'s valley.
        let f = (0..400i64).map(|d| { let (x, y) = (g.params().valley_x + 30 + d, 160); [x, y, g.height(x, y) + 1] }).find(|&[x, y, z]| {
            let k = [x.div_euclid(8) as i32, y.div_euclid(8) as i32, z.div_euclid(8) as i32];
            g.brick(k).cell(((z.rem_euclid(8) * 8 + y.rem_euclid(8)) * 8 + x.rem_euclid(8)) as usize).substance == crate::substance::GRASS
        }).expect("grass beside the river");
        let n = 10;
        let (x0, y0) = ((f[0] / 8) as i32 - n / 2, (f[1] / 8) as i32 - n / 2);
        let (mut lo, mut hi) = (i32::MAX, i32::MIN);
        for by in y0..y0 + n { for bx in x0..x0 + n { let (a, b) = g.column_span(bx, by); lo = lo.min(a); hi = hi.max(b) } }
        let w = g.pool(Edits::new(), [x0, y0, lo], [n as usize, n as usize, (hi - lo + 3) as usize], (g.params().floor_z / 8) as i32);
        let mut sim = crate::sim::Sim::new(w, crate::rad::Sky::afternoon());
        sim.enable_levels_gen(Params::default(), &[[(f[0] / 8) as i32 - x0, (f[1] / 8) as i32 - y0, (f[2] / 8) as i32 - lo]]);
        // A coarse step's end, the key worked out over the level bricks as
        // they are (most of the box let go by now).
        let boundary = |sim: &mut crate::sim::Sim| loop { sim.step(); if sim.levels.as_ref().unwrap().sub == 0 { break } };
        loop { boundary(&mut sim); let lv = sim.levels.as_ref().unwrap(); if lv.steps >= 4 && lv.flow.exposure.key.0.len() == lv.slots.len() { break } }
        let lv = sim.levels.as_mut().unwrap();
        let key = lv.flow.exposure.key.clone();
        let len = lv.slots.len();
        // The last level brick let go and the lowest not covered sorted in:
        // as many bricks, all but the first and last moved one slot on.
        let nb = lv.nb.map(|v| v as i32);
        let b = (0..nb[2]).flat_map(|z| (0..nb[1]).flat_map(move |y| (0..nb[0]).map(move |x| [x, y, z])))
            .find(|&q| lv.slots.get(q).is_none() && sim.world.index.slot(q).is_none()).expect("a brick not covered");
        lv.track_all(&sim.world, &[b]);
        let keep: Vec<bool> = (0..lv.slots.len()).map(|i| i != len - 1).collect();
        lv.compact(&keep);
        assert_eq!(lv.slots.len(), len, "as many level bricks");
        assert_ne!(lv.slots.keys[..], lv.flow.exposure.key_slots.as_ref().unwrap().keys[..], "the slots moved");
        let saved = crate::checkpoint::export(&sim);
        // The next step's openness and open areas line up with the key, slot by slot.
        let lv = sim.levels.as_mut().unwrap();
        lv.flow.derive(&key.0, &key.1);
        let mut fresh = CoarseFlow { n: lv.flow.n, vel: Vec::new(), pressure: Vec::new(), wind: lv.flow.wind, slots: lv.flow.slots.clone(), exposure: CoarseExposure::default() };
        fresh.derive(&key.0, &key.1);
        let same = |x: &CoarseExposure, f: &CoarseExposure| x.dist == f.dist && x.shut == f.shut && format!("{:?}", x.agg) == format!("{:?}", f.agg);
        assert!(same(&lv.flow.exposure, &fresh.exposure), "the wind exposure worked out over the slots as they are, not as they were");
        // A load of the save made just after the move has the same.
        let mut j = crate::checkpoint::import(&saved);
        let jl = j.levels.as_mut().unwrap();
        assert_eq!(jl.slots.keys, lv.slots.keys, "the load's level bricks");
        jl.flow.derive(&key.0, &key.1);
        assert!(same(&lv.flow.exposure, &jl.flow.exposure), "the running world's wind exposure as a load's");
    }

    /// The bound on a coarse cell's drag read from a save
    /// (`geo_out_of_bounds`: the most porous substance's whole-volume bed
    /// drag) holds whatever grass and leaves make: their drag at a whole
    /// cell of solid, `flow::leaf_drag` from `FOLIAGE_DRAG` and
    /// `TREE_LEAF_DRAG`, stays within it. If those tables grow past it, this
    /// fails, and the bound must grow with them (or honest saves are refused).
    #[test]
    fn leaves_and_grass_drag_stays_within_what_a_save_may_hold() {
        use crate::substance::{GRASS, LEAVES};
        let subs = crate::substance::table();
        let most_drag = subs.iter().map(|s| s.surface_per_volume).max().unwrap() * 1_000 / 8;
        let one_sided = |k: u8| (subs[k as usize].surface_per_volume as i128 * crate::units::Fraction::ONE.0 as i128 * 1_000 / (2 * (1i128 << 32))) as i64;
        let grass = crate::flow::foliage_drag(one_sided(GRASS));
        let leaves = one_sided(LEAVES) * crate::flow::TREE_LEAF_DRAG / 1_000;
        assert!(grass <= most_drag && leaves <= most_drag, "grass {grass}, leaves {leaves}: past the {most_drag} a save's coarse cell may hold");
        // And with room to spare, as the bound's doc says (some 374 000 and 675 000).
        assert!(grass.max(leaves) * 2 <= most_drag, "grass {grass}, leaves {leaves}: within half of {most_drag} no longer");
    }

    /// The v3 review: a non-generated sparse pool's checkpoint holds each
    /// coarse cell's gas room and drag as `geo_of` noted them; past what
    /// its cells can have (room past KIDS cells' volume, drag past the most
    /// porous substance's whole-volume bed drag, or below zero), refused.
    #[test]
    fn a_sparse_pools_coarse_room_or_drag_past_its_cells_is_refused() {
        use crate::cell::Cell;
        use crate::rad::Sky;
        use crate::sim::Sim;
        let w = World::new(64, 16, 16, 3, celsius(15));
        let mut sim = Sim::new(w, Sky::NIGHT);
        let subs = sim.world.subs.clone();
        let grass = Cell::solid_of(GRASS, 1000, 100, celsius(15), &subs);
        for y in 0..16 { for x in 0..64 { sim.world.set(x, y, 0, grass) } }
        sim.books = Books::open(&sim.world);
        let start: Vec<bool> = sim.world.index.keys.iter().map(|k| k[0] >= 2).collect();
        sim.enable_levels(Params { sparse: true, ..Params::default() }, &start);
        for _ in 0..5 { sim.step() }
        let back = crate::checkpoint::try_import(&crate::checkpoint::export(&sim)).expect("its own reads");
        assert_eq!(back.hash(), sim.hash());
        let most = sim.world.subs.iter().map(|s| s.surface_per_volume as i64).max().unwrap() * 1_000 / 8;
        let c = (0..sim.levels.as_ref().unwrap().geo.len()).find(|&c| sim.levels.as_ref().unwrap().geo[c].room > 0).expect("a coarse cell with room");
        for (room, drag, ok) in [(CELL_VOLUME_ML * KIDS as i64, most, true), (CELL_VOLUME_ML * KIDS as i64 + 1, 0, false), (-1, 0, false), (i64::MAX, 0, false), (0, most + 1, false), (0, -1, false)] {
            let g = &mut sim.levels.as_mut().unwrap().geo[c];
            let was = (g.room, g.drag);
            (g.room, g.drag) = (room, drag);
            let r = crate::checkpoint::try_import(&crate::checkpoint::export(&sim));
            match r { Ok(_) => assert!(ok, "{room} ml, drag {drag}: read"), Err(e) => assert!(!ok && e.contains("gas room"), "{room} ml, drag {drag}: {e}") }
            let g = &mut sim.levels.as_mut().unwrap().geo[c];
            (g.room, g.drag) = was;
        }
    }

    /// Over a coarse step the fine level draws from a coarse cell beside it
    /// no more than its share ([`Levels::edge_share`]: the coarse cell keeps
    /// an eighth), by diffusion and by carrying, however hard it pulls: the
    /// box's fine half is thinned to a hundredth of its air every tick (air
    /// pushes in at once), first in still air, then in the strongest wind
    /// the flow carries, blowing from the coarse half. Both budgets are made
    /// to bind: a ghost's limiter lowered, a ghost's outflow raised past one.
    #[test]
    fn the_fine_level_draws_within_its_share_of_a_coarse_cell() {
        let t = celsius(15);
        for wind in [[0, 0], [-crate::flow::MAX_SPEED, 0]] {
            let mut sim = crate::sim::Sim::new(World::new(32, 16, 16, 3, t), crate::rad::Sky::NIGHT);
            sim.flow.wind_mean = wind;
            let coarse: Vec<bool> = sim.world.index.keys.iter().map(|k| k[0] >= 2).collect();
            let fixed = coarse.iter().map(|c| !c).collect();
            sim.enable_levels(Params { fixed: Some(fixed), ..Params::default() }, &coarse);
            let mut most = 0i64;
            for tick in 0..40 {
                for z in 0..16 { for y in 0..16 { for x in 0..16 {
                    let i = sim.world.idx(x, y, z);
                    let c = &mut sim.world.cells[i];
                    for g in c.gas.iter_mut() { g.0 /= 100 }
                    c.energy.0 /= 100;
                }}}
                sim.step();
                let lv = sim.levels.as_ref().unwrap();
                if lv.sub == 0 { continue } // the next step's budget
                for c in 0..lv.coarse.len() {
                    if lv.covered(c) { continue }
                    for k in 0..GASES {
                        let (drawn, share) = (lv.pulled[c][k], lv.edge_share(c, k));
                        assert!(drawn <= share, "wind {wind:?}, tick {tick}: {drawn} µg of gas {k} drawn from coarse cell {c}, whose share for the fine level is {share}");
                        if share > 1_000_000 { most = most.max(drawn * 100 / share) }
                    }
                }
            }
            eprintln!("wind {wind:?}: at most {most} % of a share drawn");
            assert!(most > 50, "wind {wind:?}: the fine level never pulled hard: {most} % of its share at most");
        }
    }

    /// A trace of one gas too small to share among a coarse cell's ghosts (a
    /// microgram of soot from a fire far off) stays behind without holding up
    /// the rest: the fine level draws the same air as with none, and the trace
    /// is still there. (It stopped all the air, and the fine cells beside it
    /// drained: WO31 bug 19.)
    #[test]
    fn a_microgram_of_soot_stops_no_air_at_the_edge() {
        // The least air a fine cell beside the coarse half holds, each tick.
        let least = |soot: i64| -> Vec<i64> {
            let mut w = World::new(32, 16, 16, 3, celsius(15));
            // (One cell of each 40 cm cell: less than a microgram for each ghost.)
            for z in (0..16).step_by(R) { for y in (0..16).step_by(R) { for x in (16..32).step_by(R) { w.get_mut(x, y, z).gas[Gas::Soot as usize] = Mass(soot) } } }
            let mut sim = crate::sim::Sim::new(w, crate::rad::Sky::NIGHT);
            sim.flow.wind_mean = [-4_000, 0];
            let coarse: Vec<bool> = sim.world.index.keys.iter().map(|k| k[0] >= 2).collect();
            let fixed = coarse.iter().map(|c| !c).collect();
            sim.enable_levels(Params { fixed: Some(fixed), ..Params::default() }, &coarse);
            (0..24).map(|tick| {
                sim.step();
                assert_eq!((sim.mass_gap(), sim.energy_gap(), sim.first_impossible()), (0, 0, None), "tick {tick}");
                (0..256).map(|j| { let c = sim.world.get(15, j % 16, j / 16); (0..Gas::Soot as usize).map(|k| c.gas[k].0).sum() }).min().unwrap()
            }).collect()
        };
        let (clean, sooty) = (least(0), least(40));
        for (tick, (c, s)) in clean.iter().zip(&sooty).enumerate() { assert!((c - s).abs() * 20 < *c, "tick {tick}: a fine cell at the edge holds {s} µg of air beside a trace of soot, {c} beside none") }
    }

    /// Air at its background blowing over the fine level's edge books nothing
    /// to the coarse cells beside it: the whole exchange is the background's,
    /// at each face's own share. A ghost sends out less than its faces ask
    /// where its outflow is raised to its budget (`carry_scale`): then the
    /// background's part shrinks with it, by the ghost's total, not the fine
    /// cell's.
    #[test]
    fn background_air_over_a_scaled_edge_books_nothing_to_the_coarse_level() {
        use crate::gen::{Edits, Generator, Params as GenParams};
        let g = Generator::new(7, GenParams { lake_tile: 1_024, tile_margin: 256, ..GenParams::default() });
        let (x, y) = (g.params().valley_x + 60, 160);
        let z = g.height(x, y) + 1;
        let (x0, y0, z0) = ((x / 8) as i32 - 4, (y / 8) as i32 - 4, z.div_euclid(8) as i32 - 3);
        let mut sim = crate::sim::Sim::new(g.pool(Edits::new(), [x0, y0, z0], [8, 8, 8], (g.params().floor_z / 8) as i32), crate::rad::Sky::afternoon());
        sim.flow.wind_mean = [6_000, 2_000];
        sim.enable_levels_gen(Params::default(), &[[4, 4, 4]]);
        for _ in 0..6 { sim.step() }
        let (w, flow) = (&sim.world, &sim.flow);
        let lv = sim.levels.as_mut().unwrap();
        let steps = 1;
        let air = transport::advect_air(w);
        let mut total = vec![Fraction::ONE.0; w.cells.len()];
        for e in &lv.edges { total[e.ghost as usize] = 4 * Fraction::ONE.0 }
        // What each face carries if its two cells hold their background air.
        let (mut flux, mut scaled) = (std::collections::BTreeMap::new(), 0);
        for e in &lv.edges {
            let u = transport::signed_face_velocity(w, flow, e.x as usize, e.y as usize, e.z as usize, e.axis as usize, e.dir as i64);
            let from_ghost = (u > 0) == (e.dir < 0);
            let donor = if from_ghost { e.ghost } else { e.fine } as usize;
            if let Some(f) = lv.background_face_at(w, e, u, transport::face_share(total[donor], steps, u)) {
                scaled += (from_ghost && f.gas.iter().any(|m| m.0 != 0)) as u32;
                flux.insert((e.fine, e.ghost), f);
            }
        }
        assert!(scaled > 100, "air blows out of {scaled} scaled ghosts");
        let before = lv.to_climate_gas;
        let booked = lv.carry_edges(w, flow, steps, &air, &total, |e| flux.get(&(e.fine, e.ghost)).cloned());
        assert!(booked.len() > 100 && lv.to_climate_gas != before, "nothing was carried");
        for (c, d) in booked { assert!(d.gas.iter().all(|m| m.0 == 0) && d.energy.0 == 0, "coarse cell {c} is booked {:?} and {:?}", d.gas, d.energy) }
    }

    /// Gas in a coarse cell whose children have no room at all (water
    /// filled their pores) is shared evenly, not dropped (review finding 3:
    /// before, `share_by_room` returned zeros and the gas left the books).
    #[test]
    fn gas_with_no_room_is_shared_not_lost() {
        for p in [0i64, 1, 63, 64, 1_000_003, -5] {
            let out = share_by_room(p, &[0; KIDS], [4, 8, 12], 0);
            assert_eq!(out.iter().sum::<i64>(), p);
        }
    }
}

fn var128(out: &mut Vec<u8>, mut v: u128) { while v >= 0x80 { out.push(v as u8 | 0x80); v >>= 7 } out.push(v as u8) }

/// Bricks either side of a window's cut kept clear of fire (split windows).
pub const SPLIT_CLEAR: i32 = 2;

/// Bricks a window's flow reached beyond it, where there were several, in
/// saves from before touching windows shared one flow (29 Dec 2026).
const OLD_FLOW_PAD: i32 = 1;

/// The bricks each window's air is solved over: windows that touch or lie
/// within two bricks of each other share one flow over the box round them
/// all, given to the first of them (`None` for the rest). Solved apart, two
/// windows that touch disagree about the wind between them, and air packed
/// on the downwind side to 189 % of its background (WO31 bug 112). Depends
/// only on the windows, so no save holds it.
fn airs(wins: &[[[i32; 3]; 2]]) -> Vec<Option<[[i32; 3]; 2]>> {
    let mut out: Vec<Option<[[i32; 3]; 2]>> = wins.iter().copied().map(Some).collect();
    // (A box that grew may reach one before it: round again until none joins.)
    loop {
        let mut joined = false;
        for i in 0..out.len() { for j in i + 1..out.len() {
            let (Some(a), Some(b)) = (out[i], out[j]) else { continue };
            if !near(&a, &b) { continue }
            out[i] = Some([core::array::from_fn(|k| a[0][k].min(b[0][k])), core::array::from_fn(|k| a[1][k].max(b[1][k]))]);
            out[j] = None;
            joined = true;
        }}
        if !joined { return out }
    }
}

/// Whether two boxes of bricks (corners inclusive) overlap or lie within two
/// bricks of each other, a brick's margin round each touching.
fn near(a: &[[i32; 3]; 2], b: &[[i32; 3]; 2]) -> bool { (0..3).all(|k| a[0][k] - 1 <= b[1][k] + 1 && b[0][k] - 1 <= a[1][k] + 1) }

/// Whether a window is a box of bricks within a box of `nb` bricks.
fn boxed([lo, hi]: &[[i32; 3]; 2], nb: [usize; 3]) -> bool { (0..3).all(|a| lo[a] >= 0 && lo[a] <= hi[a] && (hi[a] as i64) < nb[a] as i64) }

/// The bounding box of `keys` (not empty).
fn bbox(keys: &[[i32; 3]]) -> [[i32; 3]; 2] {
    let (mut lo, mut hi) = (keys[0], keys[0]);
    for k in keys { for a in 0..3 { lo[a] = lo[a].min(k[a]); hi[a] = hi[a].max(k[a]) } }
    [lo, hi]
}

fn volume(b: &[[i32; 3]; 2]) -> i64 { (0..3).map(|a| (b[1][a] - b[0][a] + 1) as i64).product() }

impl Levels {
    /// Splits the bounding box of resident bricks `keys` while its fill is
    /// under `p.split` %: at the plane (between whole bricks) that leaves
    /// the smallest total volume, if that is smaller than the box's, and
    /// only where the structure check sees the same on both sides
    /// ([`Levels::cut_holds`]). Ties go to the lower axis, then the lower
    /// plane. Depends only on the world.
    fn split_box(&self, w: &World, fire: &[bool], keys: Vec<[i32; 3]>, out: &mut Vec<[[i32; 3]; 2]>) {
        let b = bbox(&keys);
        let vol = volume(&b);
        if keys.len() as i64 * 100 >= self.p.split as i64 * vol { out.push(b); return }
        let mut cuts: Vec<(i64, usize, i32)> = Vec::new();
        for a in 0..2 { // upright planes only: a plume keeps its column
            for c in b[0][a] + 1..=b[1][a] {
                let (l, r): (Vec<[i32; 3]>, Vec<[i32; 3]>) = keys.iter().partition(|k| k[a] < c);
                if l.is_empty() || r.is_empty() { continue }
                let v = volume(&bbox(&l)) + volume(&bbox(&r));
                if v < vol { cuts.push((v, a, c)) }
            }
        }
        cuts.sort_unstable();
        // No cut within SPLIT_CLEAR bricks of a fire: radiation sees still
        // air beyond a window's sides, so a fire and the fuel it heats stay
        // in one window.
        let clear = |a: usize, c: i32| !keys.iter().any(|k| k[a] >= c - SPLIT_CLEAR && k[a] < c + SPLIT_CLEAR && w.index.slot(*k).is_some_and(|s| fire[s]));
        match cuts.into_iter().find(|&(_, a, c)| clear(a, c) && self.cut_holds(w, &keys, a, c)) {
            Some((_, a, c)) => {
                let (l, r): (Vec<[i32; 3]>, Vec<[i32; 3]>) = keys.into_iter().partition(|k| k[a] < c);
                self.split_box(w, fire, l, out);
                self.split_box(w, fire, r, out);
            }
            None => out.push(b),
        }
    }

    /// Whether windows may meet at the plane before brick `c` along `a`:
    /// no bond crosses it between resident bricks, other than between two
    /// ground cells each standing on bonded ground down to the floor. Each
    /// window's structure check sees its sides as the box's, so a piece
    /// held only through a bond across the plane would come loose; ground
    /// standing on the floor is held on either side by itself.
    pub fn cut_holds(&self, w: &World, keys: &[[i32; 3]], a: usize, c: i32) -> bool {
        let bit = [crate::cell::BOND_X, crate::cell::BOND_Y, crate::cell::BOND_Z][a];
        for k in keys.iter().filter(|k| k[a] == c - 1) {
            let mut n = *k;
            n[a] += 1;
            if w.index.slot(n).is_none() { continue }
            let o = [k[0] as usize * B, k[1] as usize * B, k[2] as usize * B];
            for i in 0..B { for j in 0..B {
                let mut p = o;
                p[a] += B - 1;
                p[(a + 1) % 3] += i;
                p[(a + 2) % 3] += j;
                if w.get(p[0], p[1], p[2]).bonds & bit == 0 { continue }
                let mut q = p;
                q[a] += 1;
                let standing = |p: [usize; 3]| is_ground(w.get(p[0], p[1], p[2])) && self.floor_below(w, p[0], p[1], p[2], None);
                if !(standing(p) && standing(q)) { return false }
            }}
        }
        true
    }
}


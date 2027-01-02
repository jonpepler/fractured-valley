//! Climbing (WO24): four contacts on holds found in cells, an exact integer
//! friction check, grip fatigue, slips and falls, topping out.
//!
//! Integer only, deterministic order. Nothing in the world is labelled
//! climbable: a body looks at the cells in its reach and decides.
//!
//! ## Holds (R9 Q3)
//!
//! Every exposed face of a solid cell is a possible hold. Its sub-cell
//! quality is a one-byte **descriptor** (depth class, angle class, feature)
//! drawn from `fv_core::rng::hash(world seed, cell, face)` and the cell's
//! material through R9's per-material weight tables; nothing is stored. A
//! top face with open air over it is a real ledge, as deep as the flat top
//! is across its narrower way, to 10 cm (depth class 7; a 5 cm cell's top
//! alone is class 6, 50 mm: [`top_depth`]). R9's tables are per 10 cm
//! face, so a smaller side face has a feature only as often as its share
//! of one (a quarter at 5 cm), else it is smooth: as many holds to the
//! square metre whatever a cell is. Two holds on the same kind of face
//! less than 10 cm apart are one place to a hand or foot ([`same_place`]).
//! The descriptor sets the hold's tilted normal (R9's Pythagorean triples:
//! incut, flat, −20°, −40°), a hand's capacity (R9's untrained depth table
//! × the angle table × H_max) and whether a foot can use it. Friction is
//! R9's table per material for a bare hand and a bare foot, dry and wet,
//! blended by the face's water film (from the cell's water above its
//! typical moisture, or open water outside the face). Smooth and smear
//! faces of rock use R9's "smooth rock" row, so wet smooth faces are bad.
//!
//! Only two face kinds are used: the wall's faces toward the climber and
//! top faces (no underclings, no faces round a corner; no pinches, cracks
//! or chimneys: pockets, pinch-ribs and cracks count as edges of their
//! drawn depth).
//!
//! ## Statics
//!
//! Each tick the current contacts (a hand is a point; a foot is a patch of
//! two points, heel and toe across a top face or 8 cm wide across an edge)
//! go to `fv_core::statics::held` with the friction of each, the body's
//! weight (µN) and its centre of mass: the exact integer friction-pyramid
//! check. `held` takes no per-contact capacities, so hand capacity is a
//! second, simpler check (see [`split`]): a two-level sagittal model gives
//! the hands' outward pull `H = W·d/Δz` (moments about the feet, `d` the
//! centre of mass out from the hands, `Δz` hands over feet) and the
//! vertical share the feet can't take (their footholds' depth, or friction
//! on smears), plus the vertical load a non-incut hand needs to make `H` by
//! friction. Each hand's load `|(H, V_h)| / n_hands` must stay under its
//! capacity. This is conservative where the LP would find a cleverer split,
//! and it is what the loads on hold cells and the fatigue are read from.
//! The hands share their load by what each can hold now, evenly if neither
//! can: a climber leans on the hand with the good hold.
//!
//! ## Moving
//!
//! A stance is up to four holds (LH, RH, LF, RF). Greedy, one limb at a
//! time: for each limb in turn (empty limbs first, then the lowest relative
//! to where it belongs) the best K holds in its reach box, scored by height
//! gained, quality and staying on its side, are tried; a move is taken if
//! the three-contact stance without the limb holds with the centre of mass
//! shifted over it, at both the start and the end height, the four-contact
//! stance after it holds its hand loads, and every limb still reaches.
//! A move has three parts, each its own length ([`durations`]): a
//! **look** with all four contacts on (finding and testing the next hold),
//! the **shift** of the weight over the three that stay, then the limb is
//! off while it travels to its hold and the body rises to its new height
//! (both ends checked, so every height between holds too: the feasible
//! centres of mass of a stance form a convex set).
//!
//! The body isn't kept midway between its holds. Each limb is
//! tried with the body in its usual place first, then in others
//! ([`places`]): its hips over one foot or straight under its hands, and in
//! as close to the rock as its trunk fits.
//!
//! **Known gap (23 Dec 2026, owner WO24):** hands read only one move ahead;
//! hangs from small edges on ledged overhangs. One hand is left needing 290
//! to 350 N on edges good for 190 to 220 N, so it tops out on
//! few of them (tests/climb.rs, `most_ledged_overhangs_are_climbed`).
//!
//! ## Searching: testing and rejecting holds
//!
//! While it looks, the climber ranks the holds in the moving limb's reach
//! ([`considering`] gives the renderer the same list, to turn the head to
//! them). A hand going to a side face that isn't a jug, and a foot going
//! to a smear or an edge under 20 mm, tests the hold before weighting it
//! ([`test_ticks`], carved out of the look: it is the "touching holds not
//! used" time of Seifert et al. below): the limb travels, then pats and
//! pulls on the hold while the other three still hold the body. The hold
//! is then felt (its true friction is known, `Climbing::felt`), and
//! [`tested`] decides:
//!
//! - **crumbles**: pulled at its share of the four-contact stance's load
//!   (as a plan splits it), the hold's flake breaks off for real (as under
//!   load, see "Crumbling");
//! - **slick**: it grips worse than it looked — its true friction is under
//!   7/8 of what the climber planned with ([`mu_planned`]: the film seen,
//!   [`mu_seen`]), or some stance of three with it in held at that
//!   friction and none does at the friction it feels: a wet face that
//!   looked drier than it is (how much drier is the person's own
//!   misjudgement, [`film_seen_q8`]);
//! - else it is **good** and the limb weights it.
//!
//! A rejected hold is tabu (as a hold let go of to get unstuck) until the
//! climber gains height, and the limb goes back to the hold it came from,
//! the body back down to where it was (a move with no look and no shift,
//! [`rejecting`]), and the climber plans again: the next best hold. Tops,
//! jugs and good footholds are taken at a glance and weighted untested,
//! so a foot on a wet ledge that looked dry is only found out when more
//! weight goes onto it: a slip (`Slipped { caught: true }` if the other
//! three hold).
//!
//! A climber in a dead end weighs every hold in reach, and the move after
//! each: too much for one tick, so it hangs still and looks for a few
//! ([`Phase::Search`], [`WORK_PER_TICK`]), and that time comes off the
//! look of the move it settles on.
//!
//! ## How long a move takes
//!
//! Kozma & Pontzer (2021, J Exp Biol 224 jeb234567) timed twelve
//! experienced climbers on a vertical 9.5 m gym wall at self-selected
//! "normal" speed: 0.16 ± 0.03 m/s on a 5.6 route, 0.13 ± 0.02 on a 5.8,
//! 0.11 ± 0.03 on a 5.10 (averages over 4–6 laps, ~15 % of it being
//! lowered); the fastest trial was 0.28 m/s. Harder routes (smaller
//! holds) were climbed more slowly, and that alone made them cost more.
//! Climbers spend much of a route still: Seifert, Cordier, Orth, Courtine
//! & Croft (2017, PLoS ONE 12(4) e0176306) measured immobility at 28–44 %
//! of climbing time and limb exploration (touching holds not used) at
//! 8–13 %, the more fluent (experienced) climbers at the low end. So each
//! part of a move is set from the move, the look being that still time:
//!
//! - **look** [`LOOK_TICKS`] + [`TEST_TICKS`] × (1 − the hold's quality):
//!   a jug or a top face is taken at a glance, a 4 mm edge is felt for;
//! - **shift**: the weight moves at [`SHIFT_V`], at least [`SHIFT_MIN`];
//! - **reach**: the longer of the body's rise at [`RISE_V`] and the limb's
//!   placement by Fitts' law (Fitts 1954), `MT = a + b·log2(2D/W)`, D the
//!   limb's travel, W the hold's depth (a top face as deep as its flat top,
//!   to 100 mm; a smear 20),
//!   a = [`FITTS_A`], b = [`FITTS_B`] (ESTIMATE, calibrated so a person on
//!   an easy stone wall with ledges climbs at about 0.13–0.16 m/s);
//! - all three × (1 + the hold's water film) — wet holds are placed and
//!   tested with care — and × (1 + the hands' fatigue, `mf`): a tired
//!   climber is slower;
//! - but the look is cut by the hands' strain now (their load ÷ their full
//!   capacity, down to a quarter): climbers rest and read the route on
//!   good holds, not hanging off poor ones.
//!
//! Measured (tests/climb.rs): a person on the 3 m stone test wall with
//! ledges every 60 cm climbs at 0.14 m/s (seed 7; seeds 1–4 0.10–0.13),
//! against 0.46 m/s when every move took 0.5 s. With more time on the wall
//! the grip tires, so a climber with tiring hands (`mf` over 1/32) moves a
//! hand first when it has to reposition, and weighs a hold's quality up
//! to ×9 (at `mf` ½) when choosing: pumped climbers go for jugs.
//!
//! ## Books
//!
//! Height changes go through `Body::lift` (the store pays the potential
//! energy exactly). Metabolic cost (R9 Q4, Kozma & Pontzer): ΔPE ÷ 0.245
//! going up, so a further ΔPE × 151/49 is burnt to heat; |ΔPE| × 5/6 going
//! down; plus the on-wall cost 5.98 W/kg every tick on the wall, moving or
//! still, all store → heat via `Body::burn`. Remainders are carried. That
//! is Kozma & Pontzer's measured net power, 40.1·v_up + 5.98 W/kg, term
//! for term (ΔPE ÷ 0.245 is g ÷ 0.245 = 40.0 J/kg per vertical metre,
//! their slope to 0.2 %; the intercept is their postural cost, over and
//! above standing, which `basal` pays). R9 suggested scaling the intercept
//! by the hands' share of the weight ÷ h_ref (0.45); that was dropped for
//! the measured line as is (their climbers were on a 90° gym wall with no
//! ledges, so a ledge stance may in fact cost less: unknown).
//!
//! ## Fatigue
//!
//! R9's three-compartment model per hand, Q30, grip constants. Target load
//! = hand load ÷ its full capacity (halved on a jug: the hand wraps it);
//! capacity now = full × (M_A + M_R). A hand off its hold rests (R × 2).
//!
//! ## Slips
//!
//! A hold crumbles when its load passes R9's cantilever strength
//! `σ_t·w·t²/(6d)` (thickness from a fourth hash byte), and the flake
//! really breaks off (see "Crumbling" below); a hand lets go
//! when its load passes its capacity now; the whole stance goes when the
//! friction check fails. The failing contact is dropped; if two or more
//! remain and hold (the real check, with the body as it is or swung in
//! under them: a foot sliding off a wet ledge leaves the climber sagging
//! onto its hands, see `catch`), the climber is caught (`Slipped {
//! caught: true }`; the empty limb is the next one planned), else it falls
//! (`Mode::Fall`, `Slipped { caught: false }`).

//!
//! ## Crumbling
//!
//! A crumbled hold's flake leaves the world's cell for real
//! ([`step_sim`], [`flake_share`]): a rock or wood edge is a slab of the
//! cell as wide as the face (a cell's edge: 100 mm at 10 cm), its depth `d`
//! and its thickness `t` deep, `edge·d·t` mm³; a soil or grass hold is a clod the face's size and
//! `max(d, 20 mm)` deep. That share (of a full cell's mass; the whole cell
//! if it is half what's left or more) of each solid part, of the water,
//! and of the solid's heat (`skin`, `solid_energy`) and decay energy, moves
//! as is to the open air cell in front of the face (or, with none, the
//! climber's own air cell; with neither, nothing breaks off but the hold
//! still fails), unbonded. Its chemical energy goes with its volatile and
//! char parts. The matter stays in the world, so its books don't move;
//! fv-core's structure check then finds the loose flake unheld and drops
//! it as a falling piece (`fv_core::bodies`), booking its fall.
//! `Climbing::broken` remembers the hold.

use crate::body::*;
use crate::ground;
use crate::units::*;
use fv_core::rng::hash;
use fv_core::statics::held_counted;
use fv_core::substance::*;
use fv_core::support::Contact;
use fv_core::world::World;

/// Limb indices.
pub const LH: usize = 0;
pub const RH: usize = 1;
pub const LF: usize = 2;
pub const RF: usize = 3;

/// A move's look before it, ticks: at least (0.3 s), and more by up to
/// this for the worst hold (1.2 s), × the slowing factors ([`durations`]).
pub const LOOK_TICKS: u32 = 8;
pub const TEST_TICKS: u32 = 32;
/// The weight shift's speed, µm/tick (0.25 m/s), and its least, ticks.
pub const SHIFT_V: i64 = 12_500;
pub const SHIFT_MIN: u32 = 4;
/// The body's speed rising on a move, µm/tick (0.3 m/s).
pub const RISE_V: i64 = 15_000;
/// Fitts' law for placing a hand or foot: a, ticks; b, ticks per bit, Q8
/// (0.2 s + 0.15 s a bit; ESTIMATE, Fitts 1954 tapping b ≈ 0.1 s/bit,
/// slower for a careful grasp).
pub const FITTS_A: i64 = 4;
pub const FITTS_B_Q8: i64 = 768;
/// Ticks to mantle onto the top (2 s; ESTIMATE).
pub const MANTLE_TICKS: u32 = 40;
/// Ways out of a dead end a climber reads one move past ([`search`]). Set by
/// trial on tests/climb.rs's walls, not measured in people.
pub const LOOKAHEAD: usize = 64;
/// Holds tried per limb.
pub const K: usize = 6;
/// Testing a hold before weighting it ([`test_ticks`]): at least this many
/// ticks of patting and pulling (0.2 s), and up to this many more for the
/// poorest hold (0.6 s more).
pub const TEST_MIN: u32 = 4;
pub const TEST_MORE: u32 = 12;
/// A hand or foot patting a hold it tests draws this far out and back, µm
/// (drawn only).
const PAT_OUT: i64 = 30_000;

/// A climb starts only with a wall this far ahead, µm (in whole cells,
/// from the next column on), rising within this height of the soles.
pub const WALL_AHEAD: i64 = 400_000;
pub const WALL_UP: i64 = 2_000_000;
/// With no hold yet, a hand looks from this far under the shoulder, µm.
const HAND_BELOW_SHOULDER: i64 = 300_000;
/// A move's gain the planner tries first, then second, µm (then, in a
/// dead end, any hold: [`ANY_GAIN`]).
const GAINS: [i64; 2] = [200_000, 100_000];
const ANY_GAIN: i64 = -10_000_000;
/// A top this far under the goal, or less, is the goal's top, µm.
const TOP_SLACK: i64 = 100_000;
/// A move up by less than this from a hold makes that hold tabu, µm.
const TABU_GAIN: i64 = 100_000;
/// How much of a face a hand or foot covers, µm: two holds on the same
/// kind of face closer than this (their cells' centres, along each axis)
/// are one place to a limb ([`same_place`]). At 10 cm cells that is the
/// same cell; at 5 cm, a cell and its neighbours.
const HOLD_SPAN: i64 = 100_000;
/// A mantle's two hand holds are at most this far apart in height, µm (a
/// coping and the top behind it).
const MANTLE_DZ: i64 = 100_000;
/// Stepping off the wall: a support this far above the soles at most, µm.
const STEP_OFF_UP: i64 = 100_000;
/// An arm's or leg's swing out from the wall at mid-reach (drawn), µm.
const SWING_OUT: i64 = 100_000;

/// The centre of mass sits this far out from the hands' plane (or over the
/// feet if they are further out), µm.
const COM_OFF: i64 = 150_000;
/// The furthest in from its usual place a climber brings its trunk, µm [U].
const MOST_IN: i64 = 500_000;
/// Hanging from the hands alone: this far out.
const HANG_OFF: i64 = 100_000;
/// Half the shoulder and hip widths, µm.
const SHOULDER_W: i64 = 200_000;
const HIP_W: i64 = 100_000;
/// A hand's maximum vertical force on a good edge, ‰ of body weight
/// (R9 Q2: untrained adult 0.40–0.60 BW; ESTIMATE).
pub const H_MAX_PERMILLE: i64 = 500;
/// The on-wall cost, q per µg per tick: 5.98 W/kg × 0.05 s / 2e-19 J × 1e-9 kg/µg.
const ON_WALL_Q_PER_UG: i128 = 1_495_000_000;

/// A hold in use: the cell, the face (0..6: +x −x +y −y +z −z), the point
/// the hand or foot is on (µm) and the hold's descriptor.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub struct Hold { pub cell: [i64; 3], pub face: u8, pub at: [i64; 3], pub desc: u8 }

impl Hold {
    pub fn depth(&self) -> u8 { self.desc & 7 }
    pub fn angle(&self) -> u8 { (self.desc >> 3) & 3 }
    pub fn feature(&self) -> u8 { self.desc >> 5 }
    /// Smooth or smear: friction only.
    pub fn smooth(&self) -> bool { self.face != 4 && self.polished() }
    /// A smooth surface (on a top face too): smooth-rock friction.
    pub fn polished(&self) -> bool { matches!(self.feature(), 0 | 7) }
    /// A jug: the whole hand wraps it (R9 Q2).
    pub fn jug(&self) -> bool { self.depth() >= 6 || self.feature() == 6 }
}

/// Three-compartment grip state, Q30 fractions (resting = 1 − ma − mf).
#[derive(Copy, Clone, Debug, PartialEq, Eq, Default, Hash)]
pub struct Grip { pub ma: i64, pub mf: i64 }

/// What the climber is doing between plans.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Phase {
    /// Holding still; plans when `wait` is 0.
    Idle { wait: u32 },
    /// Moving `limb` from `from` to `to`; `t` ticks in. `dur` is the look,
    /// the shift and the reach, ticks ([`durations`]). The body holds
    /// still for the look, goes from `start` to `mid` (x, y) during the
    /// shift, then to height `z1` while the limb is off.
    Move { limb: usize, from: Option<Hold>, to: Hold, t: u32, dur: [u32; 3], start: [i64; 3], mid: [i64; 2], z1: i64 },
    /// Pulling up and over onto the top, from `start` to `end` (soles).
    Mantle { t: u32, start: [i64; 3], end: [i64; 3] },
    /// Holding still, looking for the next move: a search too long for one
    /// tick goes on where it left off ([`WORK_PER_TICK`]).
    Search(Search),
}

/// A look for the next move, partway ([`Phase::Search`]).
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Search {
    /// Ticks spent looking already (they come off the move's own look).
    pub t: u32,
    /// 0, 1: for a move up by [`GAINS`]; 2: for any way out of a dead end;
    /// 3: for the way out that a move up can follow.
    pub stage: u8,
    /// The limbs in the order they are tried.
    pub order: [u8; 4],
    /// Where the stage has got to.
    pub at: At,
    /// The ways out found so far; in stage 3 easiest first.
    pub ways: Vec<Way>,
    /// Ways out looked past already (stage 3).
    pub judged: u32,
}

/// Where a search has got to among the limbs and their holds.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct At {
    /// The limb: its place in the order, 0 to 3 with the body in its usual
    /// place, 4 to 7 the limbs again with it elsewhere ([`places`]), 8 all
    /// done.
    pub limb: u8,
    /// Where the body goes to free it, µm (x, y), once found.
    pub place: [i64; 2],
    /// Its holds still to be weighed, best last; none if they haven't been
    /// looked for yet. Kept, not looked up again: the order they came in
    /// changes as the hands tire.
    pub holds: Option<Vec<Hold>>,
}

/// A way out of a dead end: `limb` to hold `to`, the body to `mid`, `z1`.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Way {
    /// What the stance it makes asks of the harder-worked hand, Q30.
    pub strain: i64,
    pub limb: usize,
    pub to: Hold,
    pub dur: [u32; 3],
    pub mid: [i64; 2],
    pub z1: i64,
}

/// A climb in progress.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Climbing {
    /// Where the climber wants to get to, µm (its soles, on top).
    pub goal: [i64; 3],
    /// The horizontal axis toward the wall (a unit axis).
    pub into: [i64; 2],
    /// LH, RH, LF, RF: the hold each is on (the renderer places limbs on
    /// `Hold::at`; see [`points`] for a limb in the air).
    pub limbs: [Option<Hold>; 4],
    pub phase: Phase,
    pub grip: [Grip; 2],
    /// Downward force on each limb's hold cell this tick, µN (sums to the
    /// body's weight while on the wall).
    pub load: [i64; 4],
    /// Each hand's load (|pull|, µN) this tick.
    pub hand_force: [i64; 2],
    /// The soles' height when the climb began, µm.
    pub floor_z: i64,
    /// Planning has failed since the last move (it reports `Blocked` each
    /// time it re-plans and fails, every [`BLOCKED_EVERY`] ticks).
    pub stuck: bool,
    /// Holds that crumbled under this climber (cell, face), in order.
    pub broken: Vec<([i64; 3], u8)>,
    /// Carried remainders of the metabolic divisions, q.
    pub rem_up: i128,
    pub rem_down: i128,
    /// The highest the soles have been on this climb, µm.
    pub best_z: i64,
    /// Holds let go of to get unstuck since the last gain in height (not
    /// to be taken again until then), and how many such moves.
    pub tabu: Vec<([i64; 3], u8)>,
    /// The limb moved last while getting out of a dead end: not moved again
    /// next if another can be, or it would only go back and forth.
    pub last: Option<usize>,
    /// The last [`FELT`] holds felt (cell, face), oldest first: a hold is
    /// felt once it has borne its limb's share through a whole move of
    /// another limb (placing a hand or foot only touches it; the next
    /// move's shift presses it). Plans use the true friction there
    /// ([`mu_planned`]). The holds stood on when the climb starts are felt.
    pub felt: Vec<([i64; 3], u8)>,
}

/// Holds remembered by touch (a ring: the oldest goes first).
pub const FELT: usize = 8;

/// Remember that a limb is on `h`.
fn feel(c: &mut Climbing, h: &Hold) {
    let k = (h.cell, h.face);
    c.felt.retain(|&f| f != k);
    c.felt.push(k);
    if c.felt.len() > FELT { c.felt.remove(0); }
}

/// Whether holds `a` and `b` (cell, face) are one place to a hand or foot:
/// the same kind of face and their cells less than [`HOLD_SPAN`] apart
/// along every axis. A limb doesn't take a hold where another limb already
/// is, or one where it is already, and a hold let go of to get unstuck
/// makes the place tabu, not just its cell.
pub fn same_place(a: ([i64; 3], u8), b: ([i64; 3], u8)) -> bool {
    a.1 == b.1 && (0..3).all(|k| (a.0[k] - b.0[k]).abs() * CELL < HOLD_SPAN)
}

/// Moves that don't gain height, to get out of a dead end, before the
/// climber gives up (Refused on the ground, Blocked on the wall).
/// Set by trial on tests/climb.rs's walls: how long people try isn't measured.
pub const MAX_REPOSITION: usize = 12;
/// How much a climber's search does in a tick before it stops till the
/// next, the climber holding still meanwhile. Everything it does counts, in
/// numbers worked out by the exact friction check
/// (`fv_core::statics::held_counted`), about 0.16 µs each: 10 ms. Most plans
/// fit in one tick. Chosen for the worst tick (about 20 ms with the tick's
/// own check), not from how fast people look.
pub const WORK_PER_TICK: i64 = 60_000;
/// What one load split without the friction check counts for (0.3 µs).
const SPLIT_WORK: i64 = 2;
/// Cells looked at for one, finding how far in a trunk fits ([`places`]).
const TRUNK_CELLS: i64 = 8;
/// Looking a limb's reach over: one for this many cells of it (15 µs for
/// the 5 000 to 12 000 of a 10 cm world), and two for each hold found.
const SCAN_CELLS: i64 = 100;
/// A stuck climber re-plans (and says `Blocked` again) every this many ticks.
pub const BLOCKED_EVERY: u32 = 20;

// ── Frames ────────────────────────────────────────────────────────────────

/// The climber's frame: `out` (away from the wall), `left`, up.
#[derive(Copy, Clone)]
struct Frame { out: [i64; 3], left: [i64; 3] }
impl Frame {
    fn new(into: [i64; 2]) -> Frame { Frame { out: [-into[0], -into[1], 0], left: [-into[1], into[0], 0] } }
    fn o(&self, p: [i64; 3]) -> i64 { p[0] * self.out[0] + p[1] * self.out[1] }
    fn s(&self, p: [i64; 3]) -> i64 { p[0] * self.left[0] + p[1] * self.left[1] }
    fn xy(&self, o: i64, s: i64) -> [i64; 2] { [self.out[0] * o + self.left[0] * s, self.out[1] * o + self.left[1] * s] }
    fn out_face(&self) -> u8 { face_of(self.out) }
}

const FACE_N: [[i64; 3]; 6] = [[1, 0, 0], [-1, 0, 0], [0, 1, 0], [0, -1, 0], [0, 0, 1], [0, 0, -1]];
fn face_of(n: [i64; 3]) -> u8 { FACE_N.iter().position(|&f| f == n).unwrap_or(4) as u8 }
fn add(a: [i64; 3], b: [i64; 3]) -> [i64; 3] { [a[0] + b[0], a[1] + b[1], a[2] + b[2]] }
fn scale(a: [i64; 3], k: i64) -> [i64; 3] { [a[0] * k, a[1] * k, a[2] * k] }
fn dist2(a: [i64; 3], b: [i64; 3]) -> i128 { (0..3).map(|i| { let d = (a[i] - b[i]) as i128; d * d }).sum() }
fn lerp(a: i64, b: i64, k: i64, n: i64) -> i64 { a + ((b - a) as i128 * k as i128 / n as i128) as i64 }
fn in_box(w: &World, c: [i64; 3]) -> bool { c.iter().all(|&v| v >= 0) && c[0] < w.nx as i64 && c[1] < w.ny as i64 && c[2] < w.nz as i64 }

/// ⌊√n⌋, integer Newton ([`crate::units::isqrt`]).
pub fn isqrt(n: i128) -> i128 { crate::units::isqrt(n) }

// ── Hold descriptor (R9 Q3) ───────────────────────────────────────────────

#[derive(Copy, Clone, PartialEq, Eq, Hash)]
enum Class { Granite, Sandstone, Soil, Wood, Sheer, Grass }

fn class_of(sub: u8) -> Class {
    match sub {
        STONE | ORE => Class::Granite,
        BRICK | MORTAR => Class::Sandstone,
        SOIL => Class::Soil,
        WOOD | KINDLING => Class::Wood,
        IRON => Class::Sheer,
        _ => Class::Grass,
    }
}

/// Feature weights (Q8) on side faces: smooth, edge, sloper, pocket,
/// pinch-rib, crack, horn/jug, smear (R9; ESTIMATE). Iron: all smooth.
const FEATURE: [[u32; 8]; 6] = [
    [120, 26, 64, 2, 8, 10, 2, 24],
    [50, 90, 40, 30, 10, 16, 8, 12],
    [180, 30, 30, 0, 0, 0, 0, 16],
    [70, 60, 40, 10, 30, 16, 20, 10],
    [256, 0, 0, 0, 0, 0, 0, 0],
    [180, 30, 30, 0, 0, 0, 0, 16],
];
/// Depth weights (Q8) for classes 1..=6 (4, 8, 12, 20, 30, 50 mm).
const DEPTH: [[u32; 6]; 6] = [
    [90, 70, 45, 30, 15, 6],
    [40, 50, 55, 55, 36, 20],
    [60, 80, 60, 40, 16, 0],
    [40, 60, 60, 50, 30, 16],
    [90, 70, 45, 30, 15, 6],
    [60, 80, 60, 40, 16, 0],
];
const ANGLE_EDGE: [u32; 4] = [50, 130, 56, 20];
const ANGLE_SLOPER: [u32; 4] = [0, 0, 128, 128];
/// The face R9's feature tables are drawn for, mm²: 10 cm by 10 cm.
pub const HOLD_FACE_MM2: i64 = 100 * 100;
/// Hold depth per class, mm.
pub const DEPTH_MM: [i64; 8] = [0, 4, 8, 12, 20, 30, 50, 100];
/// R9 D_untrained per depth class, Q8.
pub const D_UNTRAINED: [i64; 8] = [0, 38, 102, 141, 166, 205, 256, 256];

fn pick(weights: &[u32], byte: u32) -> u8 {
    let mut cum = 0;
    for (i, &w) in weights.iter().enumerate() { cum += w; if byte < cum { return i as u8 } }
    (weights.len() - 1) as u8
}

fn cell_key(c: [i64; 3]) -> u64 { (c[0] as u64 & 0x1f_ffff) | ((c[1] as u64 & 0x1f_ffff) << 21) | ((c[2] as u64 & 0x1f_ffff) << 42) }
const SALT: u64 = 0x686f_6c64; // "hold"

fn hold_hash(w: &World, cell: [i64; 3], face: u8) -> u64 { hash(w.seed, cell_key(cell), face as u64, SALT) }

/// The one-byte hold descriptor of `face` of `cell`: bits 0..2 depth class,
/// 3..4 angle class (incut, flat, −20°, −40°), 5..7 feature. A top face is
/// a full ledge, flat, its surface drawn smooth (polished: the smooth-rock
/// friction row) as often as a side face is smooth or a smear, else rough.
pub fn descriptor(w: &World, cell: [i64; 3], face: u8) -> u8 {
    let sub = if in_box(w, cell) { w.get(cell[0] as usize, cell[1] as usize, cell[2] as usize).substance } else { STONE };
    let k = class_of(sub) as usize;
    let h = hold_hash(w, cell, face);
    let mut feat = pick(&FEATURE[k], (h & 0xff) as u32);
    // R9's tables are per 10 cm face: a smaller face has a feature on it
    // only as often as its share of one (a quarter at 5 cm), else it is
    // smooth, so the rock has as many holds to the square metre whatever a
    // cell is ([`HOLD_FACE_MM2`]).
    if face != 4 && FACE_MM2 < HOLD_FACE_MM2 && ((h >> 32) & 0xffff) as i64 * HOLD_FACE_MM2 >= 65_536 * FACE_MM2 { feat = 0 }
    if face == 4 { return top_depth(w, cell) | (1 << 3) | (if matches!(feat, 0 | 7) { 0 } else { 1 << 5 }) }
    let depth = match feat { 0 | 7 => 0, 6 => 6, _ => 1 + pick(&DEPTH[k], ((h >> 8) & 0xff) as u32) };
    let angle = match feat { 0 | 7 => 1, 2 => pick(&ANGLE_SLOPER, ((h >> 16) & 0xff) as u32), _ => pick(&ANGLE_EDGE, ((h >> 16) & 0xff) as u32) };
    depth | (angle << 3) | (feat << 5)
}

/// A top face's depth class: the flat top it is part of (solid cells with
/// open air over them, in a line through `cell`) measured along x and
/// along y, the narrower of the two, up to 100 mm; the deepest class no
/// deeper than that. A cell's own top is a cell's edge deep, so at 10 cm
/// every top face is class 7 (100 mm); at 5 cm a lone cell's top is class
/// 6 (50 mm) and a ledge two cells deep class 7.
fn top_depth(w: &World, cell: [i64; 3]) -> u8 {
    let full = cells_ceil(DEPTH_MM[7] * 1000);
    let flat = |c: [i64; 3]| ground::solid(w, c) && ground::open(w, add(c, [0, 0, 1]));
    let mut n = full;
    if full > 1 {
        for axis in 0..2 {
            let mut run = 1;
            for dir in [1i64, -1] {
                let mut k = 1;
                while run < full && { let mut c = cell; c[axis] += dir * k; flat(c) } { run += 1; k += 1 }
            }
            n = n.min(run);
        }
    }
    let mm = (n * CELL / 1000).min(DEPTH_MM[7]);
    (0..8).rev().find(|&k| DEPTH_MM[k] <= mm).unwrap_or(0) as u8
}

/// A hold's flake thickness, mm, from a fourth hash byte (R9: granite
/// 10–60, sandstone 5–40, wood 5–30; ESTIMATE).
fn thickness_mm(w: &World, cell: [i64; 3], face: u8, class: Class) -> i64 {
    let b = ((hold_hash(w, cell, face) >> 24) & 0xff) as i64;
    let (lo, hi) = match class { Class::Granite => (10, 60), Class::Sandstone => (5, 40), _ => (5, 30) };
    lo + b * (hi - lo) / 255
}

/// The width of a side-face hold a hand loads, mm: 80, or the face's
/// width if a cell is narrower.
pub const HOLD_W_MM: i64 = if CELL_MM < 80 { CELL_MM } else { 80 };

/// The force a hold breaks at, µN (R9 Q3): a side-face flake is a
/// cantilever, breaking at σ·w·t²/(6·arm), w 80 mm ([`HOLD_W_MM`]: no
/// wider than the cell's face). The load sits at half
/// the hold's depth (arm d/2), and the bending strength is taken as 1.5 ×
/// the direct tensile strength (R9: tensile is conservative by 1.5–2×).
/// Soil shears at c_u × w × 30 mm. Top faces (whole cells) don't crumble
/// here. A substance's strength is a full cell's: one part gone (a bush's
/// few twigs, half-burnt wood) has that much less, as in the structure
/// check (`fv_core::structure::bond`).
fn break_force(w: &World, h: &Hold) -> i64 {
    // (The world's own floor and sides don't break.)
    if h.face == 4 || h.smooth() || h.depth() == 0 || !in_box(w, h.cell) { return i64::MAX }
    let c = w.get(h.cell[0] as usize, h.cell[1] as usize, h.cell[2] as usize);
    let class = class_of(c.substance);
    let sigma = w.subs[c.substance as usize].strength.tensile_kpa as i128;
    let left = |full: i128| (full * c.integrity_permille(&w.subs) as i128 / 1000).min(i64::MAX as i128) as i64;
    if class == Class::Soil || class == Class::Grass { return left(sigma * 1000 * HOLD_W_MM as i128 * 30) }
    let t = thickness_mm(w, h.cell, h.face, class) as i128;
    let d = DEPTH_MM[h.depth() as usize] as i128;
    // σ·1.5 · w · t² / (6 · d/2) = σ · w · t² / (2d).
    left(sigma * 1000 * HOLD_W_MM as i128 * t * t / (2 * d))
}

/// A face's water film, 0..=255: open water outside it, or the cell's
/// water above its material's typical moisture, as a share of the room
/// left in its pores.
pub fn film(w: &World, cell: [i64; 3], face: u8) -> u8 {
    let outside = add(cell, FACE_N[face as usize]);
    if in_box(w, outside) {
        let oc = w.get(outside[0] as usize, outside[1] as usize, outside[2] as usize);
        if oc.open_water() { return 255 }
    }
    // (The world's own floor and sides are dry stone, as [`descriptor`] has it.)
    if !in_box(w, cell) { return 0 }
    let c = w.get(cell[0] as usize, cell[1] as usize, cell[2] as usize);
    let typical = c.solid_mass().0 as i128 * w.subs[c.substance as usize].typical_moisture as i128 / 1000;
    let cap = c.water_capacity(&w.subs).0 as i128;
    let wet = (c.water.0 + c.ice.0) as i128 - typical;
    if wet <= 0 { return 0 }
    if cap <= typical { return 255 }
    (wet * 255 / (cap - typical)).min(255) as u8
}

/// Friction, Q6 (μ × 64): R9's table, bare hand or bare foot, dry and wet,
/// blended by the film. Rock faces drawn smooth use the smooth-rock row.
pub fn mu_q6(w: &World, h: &Hold, foot: bool) -> i64 { mu_film(w, h, foot, film(w, h.cell, h.face) as i64) }

/// The friction a climber plans with: the water film it believes is
/// there, a share [`film_seen_q8`] of the real one. People judge how
/// slippery footing is from how it looks and feels before they step, and
/// get it wrong toward the middle: Joh, Adolph, Narayanan & Dietz (2007,
/// J Exp Psychol Hum Percept Perform 33(5):1145–1157) had adults judge,
/// without touching it, the steepest slope they could stand on, standing
/// on slippery vinyl, carpet or rubber; they overestimated their ability
/// on the low-friction surface and underestimated it on the high-friction
/// one, until they felt the slope with their feet (source note:
/// fractured-valley-store research/bodies-animation-2026-12-22/
/// wetness-judgement.md). Dry, belief and world agree; wet, a planned
/// stance can slip when tried. The real check uses [`mu_q6`].
pub fn mu_seen(w: &World, body: u64, h: &Hold, foot: bool) -> i64 {
    let f = film(w, h.cell, h.face) as i64;
    mu_film(w, h, foot, f * film_seen_q8(w, body, h) / 256)
}

/// The friction a plan uses for `h`: the true one for a hold felt lately
/// (`Climbing::felt`: pressing on it corrects the judgement, Joh et al.
/// 2007 Experiment 5), else what the climber sees ([`mu_seen`]). So a
/// hand or foot just placed on a wet hold is still trusted at its looks
/// for the next plan, and that is where wet stances slip.
pub fn mu_planned(w: &World, body: u64, c: &Climbing, h: &Hold, foot: bool) -> i64 {
    if c.felt.contains(&(h.cell, h.face)) { mu_q6(w, h, foot) } else { mu_seen(w, body, h, foot) }
}

/// How much of a hold's water film a climber takes in, Q8 (256 all of it):
/// 128 (half: the bias, ESTIMATE — the direction is Joh et al.'s, the size
/// isn't theirs) + the person's own bias, ±64, fixed for the body + this
/// judgement's error, ±38, drawn afresh per hold per tick of planning;
/// clamped to 13..=243 (5–95 %). Both from `fv_core::rng::hash` of the
/// world seed, the body id, the hold (cell, face) and the tick: integer
/// and deterministic. So one climber reads wet rock well and another
/// badly, and each misjudges some holds more than others.
pub fn film_seen_q8(w: &World, body: u64, h: &Hold) -> i64 {
    const SEEN: u64 = 0x7365_656e; // "seen"
    let person = (hash(w.seed ^ SEEN, body, u64::MAX, 0) & 0xff) as i64 * 129 / 256 - 64;
    let now = (hash(w.seed ^ SEEN, body, cell_key(h.cell), h.face as u64 | w.tick << 3) & 0xff) as i64 * 77 / 256 - 38;
    (128 + person + now).clamp(13, 243)
}

fn mu_film(w: &World, h: &Hold, foot: bool, f: i64) -> i64 {
    let sub = if in_box(w, h.cell) { w.get(h.cell[0] as usize, h.cell[1] as usize, h.cell[2] as usize).substance } else { STONE };
    let class = class_of(sub);
    let smooth = h.polished();
    // (hand dry, hand wet, foot dry, foot wet)
    let row: [i64; 4] = match (class, smooth) {
        (Class::Granite, false) => [45, 32, 42, 38],
        (Class::Sandstone, false) => [45, 45, 42, 38],
        (Class::Granite | Class::Sandstone, true) => [35, 16, 35, 10],
        (Class::Soil, _) => [38, 16, 38, 16],
        (Class::Wood, _) => [42, 45, 35, 29],
        (Class::Sheer, _) => [35, 10, 35, 8],
        (Class::Grass, _) => [26, 16, 22, 13],
    };
    let (dry, wet) = if foot { (row[2], row[3]) } else { (row[0], row[1]) };
    (dry * (255 - f) + wet * f + 127) / 255
}

/// R9's angle factor, Q8.
fn angle_factor(angle: u8, depth: u8) -> i64 {
    match angle { 0 | 1 => 256, 2 => if depth <= 3 { 220 } else { 256 }, _ => if depth <= 3 { 128 } else if depth <= 5 { 179 } else { 205 } }
}

/// How good a hold is for a hand (Q16: D × A), 0 for smooth.
fn hand_quality(h: &Hold) -> i64 { if h.smooth() { 0 } else { D_UNTRAINED[h.depth() as usize] * angle_factor(h.angle(), h.depth()) } }

/// The hold's normal (pushing on the climber), R9's tilted triples.
fn normal(h: &Hold, fr: &Frame) -> [i128; 3] {
    if h.face == 4 { return [0, 0, 1] }
    if h.smooth() { return fr.out.map(|v| v as i128) }
    let (a, b) = match h.angle() { 0 => (63, -16), 1 => (1, 0), 2 => (35, 12), _ => (55, 48) };
    [(b * fr.out[0]) as i128, (b * fr.out[1]) as i128, a as i128]
}

// ── Geometry of a stance ──────────────────────────────────────────────────

fn com_h(b: &Body) -> i64 { b.build.height * 55 / 100 }
fn shoulder_h(b: &Body) -> i64 { b.build.height * 80 / 100 }

/// Where the body is (soles reference: x, y under the centre of mass; z the
/// lower foot) for a stance.
fn body_pos(b: &Body, fr: &Frame, limbs: &[Option<Hold>; 4]) -> Option<[i64; 3]> {
    let hands: Vec<[i64; 3]> = limbs[..2].iter().flatten().map(|h| h.at).collect();
    let feet: Vec<[i64; 3]> = limbs[2..].iter().flatten().map(|h| h.at).collect();
    let n = (hands.len() + feet.len()) as i64;
    if n == 0 { return None }
    let s = hands.iter().chain(feet.iter()).map(|&p| fr.s(p)).sum::<i64>().div_euclid(n);
    let mean_o = |v: &Vec<[i64; 3]>| v.iter().map(|&p| fr.o(p)).sum::<i64>().div_euclid(v.len() as i64);
    let o = if feet.is_empty() { mean_o(&hands) + b.build.sized(HANG_OFF) } else if hands.is_empty() { mean_o(&feet) } else { mean_o(&feet).max(mean_o(&hands) + b.build.sized(COM_OFF)) };
    let z = if feet.is_empty() {
        hands.iter().map(|p| p[2]).sum::<i64>().div_euclid(hands.len() as i64) - shoulder_h(b) - b.build.arm
    } else { feet.iter().map(|p| p[2]).min().unwrap() };
    let xy = fr.xy(o, s);
    Some([xy[0], xy[1], z])
}

/// Where the body could stand or hang for a stance, on the way to a move
/// (as [`body_pos`]'s x, y), the usual place first. A climber isn't kept
/// midway between its holds: it can bring its hips over one foot, and in
/// under its hands as far as the rock in front of its trunk lets it. With
/// the cells it looked at.
fn places(b: &Body, w: &World, fr: &Frame, limbs: &[Option<Hold>; 4], z: i64) -> (Vec<[i64; 2]>, i64) {
    let Some(p) = body_pos(b, fr, limbs) else { return (Vec::new(), 0) };
    let mut cells = 0;
    let mut out = vec![[p[0], p[1]]];
    let usual = fr.o(p);
    let mut sides = vec![fr.s(p)];
    sides.extend(limbs[2..].iter().flatten().map(|h| fr.s(h.at)));
    // Straight below or above the hands' middle, too: hanging without feet.
    let hands: Vec<i64> = limbs[..2].iter().flatten().map(|h| fr.s(h.at)).collect();
    if !hands.is_empty() { sides.push(hands.iter().sum::<i64>().div_euclid(hands.len() as i64)) }
    for s in sides {
        let (near, n) = trunk_clear(b, w, fr, s, z, usual);
        cells += n;
        for o in [usual, near] {
            let xy = fr.xy(o, s);
            if !out.contains(&xy) { out.push(xy) }
        }
    }
    (out, cells)
}

/// The nearest to the rock a trunk can be at side `s` with the soles at
/// `z`, no further out than `usual`: half its depth ([`COM_OFF`]) clear of
/// the solid cells in front of the hips to the chest, and as far again as a
/// move may lift them (a third of a leg). With the cells it looked at.
///
/// Known limit: only the column at the trunk's middle is looked at, not its
/// width, so a shoulder or hip can be drawn into a rib of rock beside it.
fn trunk_clear(b: &Body, w: &World, fr: &Frame, s: i64, z: i64, usual: i64) -> (i64, i64) {
    let (lo, hi) = (cell_of([0, 0, z + b.build.leg])[2], cell_of([0, 0, z + b.build.height * 7 / 10 + b.build.leg / 3])[2]);
    let clear = |o: i64| {
        let p = fr.xy(o, s);
        let c = cell_of([p[0], p[1], 0]);
        (lo..=hi).all(|k| !in_box(w, [c[0], c[1], k]) || ground::open(w, [c[0], c[1], k]))
    };
    // In from the usual place a cell at a time to the last clear one.
    let mut o = usual;
    let deepest = usual - b.build.sized(MOST_IN);
    let mut looks = 0;
    while o - CELL >= deepest && { looks += 1; clear(o - CELL) } { o -= CELL }
    // `o`'s cell is clear and the next in isn't (or is out of range): half
    // the trunk's depth from that face, never further out than usual.
    let face = o.div_euclid(CELL) * CELL;
    ((face + b.build.sized(COM_OFF)).min(usual), looks * (hi - lo + 1))
}

/// The point a limb reaches from (shoulder or hip) with the body at `pos`.
fn root(b: &Body, fr: &Frame, limb: usize, pos: [i64; 3]) -> [i64; 3] {
    let (h, wdt) = if limb < 2 { (shoulder_h(b), b.build.sized(SHOULDER_W)) } else { (b.build.leg, b.build.sized(HIP_W)) };
    let side = if limb % 2 == 0 { wdt } else { -wdt };
    add(add(pos, [0, 0, h]), scale(fr.left, side))
}

fn reach(b: &Body, limb: usize) -> i64 { if limb < 2 { b.build.arm + b.build.sized(50_000) } else { b.build.leg + b.build.sized(100_000) } }

fn reaches(b: &Body, fr: &Frame, limb: usize, pos: [i64; 3], at: [i64; 3]) -> bool {
    let r = reach(b, limb) as i128;
    dist2(root(b, fr, limb, pos), at) <= r * r
}

/// The hold a hand or foot would take on `face` of `cell`: where it goes.
fn make_hold(w: &World, fr: &Frame, cell: [i64; 3], face: u8, foot: bool) -> Hold {
    let centre = [cell[0] * CELL + CELL / 2, cell[1] * CELL + CELL / 2, cell[2] * CELL + CELL / 2];
    let at = if face == 4 {
        let lip = ground::open(w, add(cell, fr.out));
        let off = if lip && !foot { CELL / 2 - 20_000 } else { 0 };
        let p = add(centre, scale(fr.out, off));
        [p[0], p[1], (cell[2] + 1) * CELL]
    } else {
        let p = add(centre, scale(fr.out, CELL / 2));
        [p[0], p[1], (cell[2] + 1) * CELL - 10_000]
    };
    Hold { cell, face, at, desc: descriptor(w, cell, face) }
}

/// The contacts a stance puts on the climber, with their friction.
fn contacts(fr: &Frame, limbs: &[Option<Hold>; 4], mu_of: &dyn Fn(&Hold, bool) -> i64) -> Vec<(Contact, (i64, i64))> {
    let mut v = Vec::new();
    for (l, h) in limbs.iter().enumerate() {
        let Some(h) = h else { continue };
        let n = normal(h, fr);
        let mu = (mu_of(h, l >= 2), 64);
        if l < 2 {
            v.push((Contact { at: h.at, normal: n }, mu));
        } else {
            // Heel and toe across a top face, or the foot's width across an edge.
            let d = if h.face == 4 { scale(fr.out, 40_000) } else { scale(fr.left, 40_000) };
            v.push((Contact { at: add(h.at, d), normal: n }, mu));
            v.push((Contact { at: add(h.at, scale(d, -1)), normal: n }, mu));
        }
    }
    v
}

// ── The statics check ─────────────────────────────────────────────────────

/// What a stance does with the weight.
#[derive(Clone, Debug, Default)]
pub struct Split {
    pub ok: bool,
    /// The limb that gives way first, if not ok.
    pub fail: Option<usize>,
    /// Whether the failure is a hold crumbling.
    pub crumbled: bool,
    /// Whether it is a hand asked for more than it has now.
    pub tired: bool,
    /// Downward load per limb, µN (sums to the weight).
    pub vert: [i64; 4],
    /// Each hand's load, µN.
    pub hand: [i64; 2],
    /// Each hand's target load for fatigue, Q30.
    pub tl: [i64; 2],
    /// The hands' share of the weight, ‰.
    pub share: i64,
    /// What the exact friction check cost (`fv_core::statics::held_counted`).
    pub work: u32,
}

pub const ONE: i64 = 1 << 30;
/// Rounds to settle the hands' pull against their load ([`split`]).
/// (Settles to under 1 % on incut hands. On flat hands it may still be
/// moving: the pull is then what the last round gives, never unbounded.)
const PULL_ROUNDS: u32 = 8;

/// A hand's full capacity (no fatigue), µN.
fn hand_cap(weight: i64, h: &Hold) -> i64 { (weight as i128 * H_MAX_PERMILLE as i128 / 1000 * hand_quality(h) as i128 / 65_536) as i64 }

/// The load split and the checks for a stance with the body at `pos`.
/// `exec`: this is the tick's real check (crumbling too, the world's
/// friction); otherwise a plan (the friction the climber believes, [`mu_seen`]).
/// `lp`: run the exact friction check (a plan skips it where a subset of
/// the contacts already passed: more contacts never hold less).
///
/// Two feet share their load evenly; if that asks more of a hand than it
/// has, the climber keeps its weight on one of them (the left first) when
/// that asks less: a foot put on a poor hold never makes a stance worse.
pub fn split(b: &Body, c: &Climbing, w: &World, limbs: &[Option<Hold>; 4], pos: [i64; 3], exec: bool, lp: bool) -> Split {
    let even = split_on(b, c, w, limbs, pos, exec, lp);
    let hand_gives = !even.ok && !even.crumbled && matches!(even.fail, Some(LH | RH)) && even.tired;
    if !hand_gives || limbs[LF].is_none() || limbs[RF].is_none() { return even }
    for off in [RF, LF] {
        let mut on_one = *limbs;
        on_one[off] = None;
        let mut s = split_on(b, c, w, &on_one, pos, exec, false);
        if !s.ok { continue }
        // All four still press on the rock, for the friction check.
        let mu_of = |h: &Hold, foot: bool| if exec { mu_q6(w, h, foot) } else { mu_planned(w, b.id, c, h, foot) };
        let (holds, work) = if lp { held_counted(&contacts(&Frame::new(c.into), limbs, &mu_of), add(pos, [0, 0, com_h(b)]), b.weight_un() as i128, &[]) } else { (true, 0) };
        s.work = work;
        if !holds {
            s.ok = false;
            s.fail = (0..4).filter(|&l| limbs[l].is_some()).min_by_key(|&l| (mu_of(&limbs[l].unwrap(), l >= 2), l));
        }
        return s;
    }
    even
}

/// `total` µN shared between two hands by what each can hold (`can`, µN;
/// `None` for no hand there), evenly if neither can hold anything: whole µN
/// that sum to `total` exactly, the first hand taking the remainder. So no
/// hand is over what it can hold unless the two together are.
fn shares(total: i128, can: [Option<i64>; 2]) -> [i128; 2] {
    let all: i128 = can.iter().flatten().map(|&c| c as i128).sum();
    let n = can.iter().flatten().count().max(1) as i128;
    let mut out = can.map(|c| c.map_or(0, |c| if all > 0 { total * c as i128 / all } else { total / n }));
    if let Some(first) = (0..2).find(|&l| can[l].is_some_and(|c| c > 0)).or((0..2).find(|&l| can[l].is_some())) { out[first] += total - out[0] - out[1] }
    out
}

/// [`split`] with the feet sharing their load evenly.
fn split_on(b: &Body, c: &Climbing, w: &World, limbs: &[Option<Hold>; 4], pos: [i64; 3], exec: bool, lp: bool) -> Split {
    let fr = Frame::new(c.into);
    let wt = b.weight_un();
    let wt_i = wt as i128;
    let mut out = Split::default();
    // The world's friction for the real check; the climber's belief for a plan.
    let mu_of = |h: &Hold, foot: bool| if exec { mu_q6(w, h, foot) } else { mu_planned(w, b.id, c, h, foot) };
    let hands: Vec<usize> = (0..2).filter(|&l| limbs[l].is_some()).collect();
    // What each hand can hold now, µN: the hands share their load by it (a
    // climber leans on the hand with the good hold), evenly if neither can.
    let can = |l: usize| limbs[l].map_or(0, |h| if b.store <= 0 { 0 } else { (hand_cap(wt, &h) as i128 * (ONE - c.grip[l].mf) as i128 / ONE as i128) as i64 });
    let cans = [0, 1].map(|l| limbs[l].is_some().then(|| can(l)));
    let feet: Vec<usize> = (2..4).filter(|&l| limbs[l].is_some()).collect();
    if hands.is_empty() && feet.is_empty() { return out }
    let com = add(pos, [0, 0, com_h(b)]);
    let at = |l: usize| limbs[l].unwrap().at;
    // The hands' outward pull, from moments about the feet: the weight tips
    // the body out by how far its centre is out from the feet; what the
    // hands carry down (`v`) is carried further in than the feet, and adds
    // that arm: P·dz = W·(com − feet) + v·(feet − hands).
    let lever = (!hands.is_empty() && !feet.is_empty()).then(|| {
        let n_h = hands.len() as i64;
        let n_f = feet.len() as i64;
        let ho = hands.iter().map(|&l| fr.o(at(l))).sum::<i64>().div_euclid(n_h);
        let fo = feet.iter().map(|&l| fr.o(at(l))).sum::<i64>().div_euclid(n_f);
        let hz = hands.iter().map(|&l| at(l)[2]).sum::<i64>().div_euclid(n_h);
        let fz = feet.iter().map(|&l| at(l)[2]).sum::<i64>().div_euclid(n_f);
        ((fr.o(com) - fo) as i128, (fo - ho) as i128, (hz - fz).max(b.build.sized(200_000)) as i128)
    });
    let pull_at = |v: i128| lever.map_or(0, |(tip, arm, dz)| ((wt_i * tip + v * arm) / dz).max(0));
    // What the feet can carry down, given the pull that presses them on.
    let caps = |pull: i128| -> Vec<i128> { feet.iter().map(|&l| {
        let h = limbs[l].unwrap();
        if h.face == 4 { wt_i } else if h.smooth() || h.depth() < 2 {
            mu_of(&h, true) as i128 * pull / (64 * feet.len() as i128)
        } else {
            wt_i * (2 * D_UNTRAINED[h.depth() as usize]).min(256) as i128 * angle_factor(h.angle(), h.depth()) as i128 / 65_536
        }
    }).collect() };
    // A hand that isn't incut makes its pull by friction: it needs that
    // much load down on it.
    let flat: Vec<usize> = hands.iter().copied().filter(|&l| { let h = limbs[l].unwrap(); h.face == 4 || h.angle() != 0 || h.smooth() }).collect();
    let flat_mu = flat.iter().map(|&l| mu_of(&limbs[l].unwrap(), false)).min().unwrap_or(1).max(1) as i128;
    // The hands' load down for a pull: what the feet can't take, or the
    // flat hands' need if that is more.
    let down = |pull: i128, sum_f: i128| -> i128 {
        let v = if hands.is_empty() { 0 } else if feet.is_empty() { wt_i } else { wt_i - sum_f.min(wt_i) };
        if flat.is_empty() || pull <= 0 { return v }
        v.max(({ let p = shares(pull, cans); flat.iter().map(|&l| p[l]).sum::<i128>() } * 64 / flat_mu).min(wt_i))
    };
    // The two depend on each other: a few rounds, from nothing on the hands.
    let mut v_h = 0;
    let mut pull = pull_at(0);
    for _ in 0..PULL_ROUNDS {
        v_h = down(pull, caps(pull).iter().sum());
        pull = pull_at(v_h);
    }
    let cap_f = caps(pull);
    let sum_f: i128 = cap_f.iter().sum();
    v_h = v_h.max(down(pull, sum_f));
    if hands.is_empty() && sum_f < wt_i {
        // The feet can't take it all and there are no hands.
        out.fail = (0..feet.len()).min_by_key(|&k| (cap_f[k], feet[k])).map(|k| feet[k]);
        return out;
    }
    let v_f = wt_i - v_h;
    // Downward loads, the feet's split evenly (the first takes the remainder).
    // The hands' by what each can hold.
    if !hands.is_empty() {
        let v = shares(v_h, cans);
        for &l in &hands { out.vert[l] = v[l] as i64 }
    }
    if !feet.is_empty() {
        let n = feet.len() as i128;
        for (k, &l) in feet.iter().enumerate() { out.vert[l] = (v_f / n + if k == 0 { v_f % n } else { 0 }) as i64 }
    }
    if !hands.is_empty() {
        let all = isqrt(pull * pull + v_h * v_h);
        out.share = ((all * 1000 / wt_i) as i64).min(1000);
        let f = shares(all, cans);
        for &l in &hands { out.hand[l] = f[l] as i64 }
    }
    // Crumbling (the world decides: the body can't see a flake's thickness).
    if exec {
        for l in 0..4 {
            let Some(h) = limbs[l] else { continue };
            let load = if l < 2 { out.hand[l] } else { out.vert[l] };
            if load > break_force(w, &h) { out.fail = Some(l); out.crumbled = true; return out }
        }
    }
    // Hand capacity, with fatigue.
    let mut worst: Option<(i128, usize)> = None;
    for &l in &hands {
        let h = limbs[l].unwrap();
        let full = hand_cap(wt, &h);
        let now = can(l);
        let tl = if full > 0 { (out.hand[l] as i128 * ONE as i128 / full as i128).min(ONE as i128) as i64 } else { ONE };
        out.tl[l] = if h.jug() { tl / 2 } else { tl };
        if out.hand[l] > now {
            let strain = out.hand[l] as i128 * 1000 / (now as i128).max(1);
            if worst.map_or(true, |(s, _)| strain > s) { worst = Some((strain, l)) }
        }
    }
    if let Some((_, l)) = worst { out.fail = Some(l); out.tired = true; return out }
    // The exact friction check.
    let (holds, work) = if lp { held_counted(&contacts(&fr, limbs, &mu_of), com, wt_i, &[]) } else { (true, 0) };
    out.work = work;
    if !holds {
        out.fail = (0..4).filter(|&l| limbs[l].is_some()).min_by_key(|&l| (mu_of(&limbs[l].unwrap(), l >= 2), l));
        return out;
    }
    out.ok = true;
    out
}

// ── Starting ──────────────────────────────────────────────────────────────

/// Begin a climb toward `goal` (µm, where the soles should end up). Refused
/// if the goal isn't up, or no wall stands within a few cells ahead.
pub fn start(b: &mut Body, w: &World, goal: [i64; 3]) -> Option<Outcome> {
    if let Mode::Climb(c) = &mut b.mode { c.goal = goal; return None }
    let d = [goal[0] - b.pos[0], goal[1] - b.pos[1]];
    if goal[2] <= b.pos[2] || d == [0, 0] { return Some(Outcome::Refused) }
    let into = if d[0].abs() >= d[1].abs() { [d[0].signum(), 0] } else { [0, d[1].signum()] };
    let fc = b.feet_cell();
    let wall = (1..=cells_floor(WALL_AHEAD)).any(|k| (0..cells_floor(WALL_UP)).any(|z| ground::solid(w, [fc[0] + into[0] * k, fc[1] + into[1] * k, fc[2] + z])));
    if !wall { return Some(Outcome::Refused) }
    if b.feet.iter().any(|f| f.is_none()) { crate::walk::stand_feet(b, w) }
    b.set_velocity_muscle([0; 3]);
    b.facing = [into[0] * 1000, into[1] * 1000];
    let mut limbs = [None; 4];
    for k in 0..2 {
        // A foot over an edge (unplanted) starts off the ground.
        limbs[2 + k] = b.feet[k].map(|p| Hold { cell: p.cell, face: 4, at: p.at, desc: descriptor(w, p.cell, 4) });
    }
    b.mode = Mode::Climb(Climbing {
        goal, into, limbs, phase: Phase::Idle { wait: 0 }, grip: [Grip::default(); 2], load: [0; 4], hand_force: [0; 2],
        floor_z: b.pos[2], stuck: false, broken: Vec::new(), rem_up: 0, rem_down: 0, best_z: b.pos[2], tabu: Vec::new(), last: None, felt: Vec::new(),
    });
    if let Mode::Climb(c) = &mut b.mode { for h in c.limbs.into_iter().flatten() { feel(c, &h) } }
    None
}

// ── Planning ──────────────────────────────────────────────────────────────

/// The best holds for `limb` in its reach from `pos` that gain at least
/// `min_gain` µm, best first: at most K, or all of them when the gain may be
/// negative (a way out of a dead end).
fn candidates(b: &Body, c: &Climbing, w: &World, fr: &Frame, limb: usize, pos: [i64; 3], min_gain: i64) -> Vec<Hold> {
    let foot = limb >= 2;
    let r0 = root(b, fr, limb, pos);
    let rc = reach(b, limb) / CELL + 1;
    let rcell = cell_of(r0);
    let cur = c.limbs[limb];
    let base = match cur { Some(h) => h.at[2], None => if foot { pos[2] } else { pos[2] + shoulder_h(b) - b.build.sized(HAND_BELOW_SHOULDER) } };
    let side = if limb % 2 == 0 { 1 } else { -1 };
    let body_s = fr.s(pos);
    let goal_bias = (fr.s(c.goal) - body_s).clamp(-100_000, 100_000);
    let ideal_s = body_s + side * b.build.sized(if foot { 120_000 } else { 200_000 }) + goal_bias;
    let partner = c.limbs[limb ^ 1];
    let out_face = fr.out_face();
    let mut found: Vec<(i64, Hold)> = Vec::new();
    for z in (rcell[2] - rc).max(0)..=(rcell[2] + rc).min(w.nz as i64 - 1) {
        for y in (rcell[1] - rc).max(0)..=(rcell[1] + rc).min(w.ny as i64 - 1) {
            for x in (rcell[0] - rc).max(0)..=(rcell[0] + rc).min(w.nx as i64 - 1) {
                let cell = [x, y, z];
                if !ground::solid(w, cell) { continue }
                for face in [out_face, 4] {
                    if !ground::open(w, add(cell, FACE_N[face as usize])) { continue }
                    if face == 4 && !(2..=ground::FOOT_ROWS).all(|k| ground::open(w, add(cell, [0, 0, k]))) { continue }
                    let h = make_hold(w, fr, cell, face, foot);
                    if h.at[2] < base + min_gain { continue }
                    if cur.map_or(false, |o| same_place((o.cell, o.face), (cell, face))) { continue }
                    if foot {
                        if face != 4 && !h.smooth() && h.depth() < 2 { continue }
                        if h.at[2] > pos[2] + b.build.leg - b.build.sized(200_000) { continue }
                    } else {
                        if hand_quality(&h) == 0 { continue }
                        if h.at[2] < pos[2] + b.build.leg { continue }
                    }
                    if !reaches(b, fr, limb, pos, h.at) { continue }
                    if c.limbs.iter().flatten().any(|o| same_place((o.cell, o.face), (cell, face))) { continue }
                    if c.broken.contains(&(cell, face)) || c.tabu.iter().any(|&t| same_place(t, (cell, face))) { continue }
                    // Keep left limbs left of right ones.
                    if let Some(p) = partner { if side * (fr.s(h.at) - fr.s(p.at)) < -50_000 { continue } }
                    let gain = (h.at[2] - base) / 1000;
                    let quality = if foot {
                        if face == 4 { 150 } else if h.smooth() { 0 } else { (2 * D_UNTRAINED[h.depth() as usize]).min(256) * 100 / 256 }
                    } else {
                        // Tiring hands look for better holds (to ×9 at mf ½).
                        let mf = c.grip[0].mf.max(c.grip[1].mf) as i128;
                        (hand_quality(&h) as i128 * 150 * (ONE as i128 + 16 * mf) / (65_536 * ONE as i128)) as i64
                    };
                    let top = if face == 4 && !foot && ground::top_um(z) >= c.goal[2] - TOP_SLACK { 500 } else { 0 };
                    let score = gain + quality + top - (fr.s(h.at) - ideal_s).abs() / 2000;
                    found.push((score, h));
                }
            }
        }
    }
    found.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cell.cmp(&b.1.cell)).then(a.1.face.cmp(&b.1.face)));
    // Going up, the best few; out of a dead end, every one: the hold that
    // gets it out may score badly (a ledge lower down, beside the other foot).
    if min_gain >= 0 { found.truncate(K) }
    found.into_iter().map(|(_, h)| h).collect()
}

/// Where a search has got to at the end of a tick.
enum Found { Move(Phase), Nothing, More(Search) }

/// Look for the next move, going on from `s` for as much work as
/// a tick allows ([`WORK_PER_TICK`]).
///
/// The next move is one up by 20 cm or more, else by 10 cm. Else (a dead
/// end) any other hold not let go of already, a few times before giving up.
/// Every hold in reach is weighed, by what the stance it makes asks of the
/// hands (moments about the feet, [`split`]); of the [`LOOKAHEAD`] easiest,
/// the first that a move up can follow is taken (the climber reads one move
/// past it), else the easiest.
/// (R2 Q8: a greedy search one move deep dead-ends; this is its escape.)
fn search(b: &Body, c: &Climbing, w: &World, mut s: Search) -> Found {
    let mut left = WORK_PER_TICK;
    if s.t == 0 {
        // Empty limbs first, then the lowest relative to where each belongs.
        let mut order: Vec<(i64, usize)> = (0..4).map(|l| match c.limbs[l] {
            None => (i64::MIN, l),
            Some(h) => (h.at[2] - b.pos[2] - if l < 2 { shoulder_h(b) } else { 0 }, l),
        }).collect();
        order.sort();
        s.order = std::array::from_fn(|i| order[i].1 as u8);
    }
    s.t += 1;
    let phase = |s: &Search, y: Way| {
        // The time spent looking is part of the move's look.
        let look = (y.dur[0] + 1).saturating_sub(s.t).max(1);
        Phase::Move { limb: y.limb, from: c.limbs[y.limb], to: y.to, t: 0, dur: [look, y.dur[1], y.dur[2]], start: b.pos, mid: y.mid, z1: y.z1 }
    };
    let mut found = Vec::new();
    while s.stage < 2 {
        let gain = GAINS[s.stage as usize];
        let limbs = s.order.map(|l| (l as usize, gain));
        let done = moves(b, c, w, &limbs, &mut s.at, &mut left, true, &mut found);
        if let Some(y) = found.pop() { return Found::Move(phase(&s, y)) }
        if !done { return Found::More(s) }
        (s.stage, s.at) = (s.stage + 1, At::default());
        if s.stage < 2 { continue }
        if c.tabu.len() >= MAX_REPOSITION { return Found::Nothing }
        // Out of a dead end with tiring hands, move a hand first (to a better
        // hold, see `candidates`): shuffling feet while the hands pump helps
        // nothing.
        if c.grip[0].mf.max(c.grip[1].mf) > ONE / 32 { s.order.sort_by_key(|&l| l >= 2) }
    }
    if s.stage == 2 {
        // Every way out, the stances that ask least of the hands first.
        let limbs = s.order.map(|l| (l as usize, ANY_GAIN));
        if !moves(b, c, w, &limbs, &mut s.at, &mut left, false, &mut s.ways) { return Found::More(s) }
        // (The limb moved last comes after all the others.)
        s.ways.sort_by_key(|y| (Some(y.limb) == c.last, y.strain));
        (s.stage, s.at) = (3, At::default());
    }
    while (s.judged as usize) < s.ways.len().min(LOOKAHEAD) {
        let y = &s.ways[s.judged as usize];
        let from = c.limbs[y.limb];
        let (mut after, mut on) = (b.clone(), c.clone());
        after.pos = [y.mid[0], y.mid[1], y.z1];
        on.limbs[y.limb] = Some(y.to);
        if let Some(f) = from { on.tabu.push((f.cell, f.face)) }
        // Another limb up; or this one, past where it is now (not only back).
        let back = from.map_or(0, |f| (f.at[2] - y.to.at[2]).max(0)) + TABU_GAIN;
        let mut limbs = [(y.limb, back); 4];
        for (k, l) in (0..4).filter(|&l| l != y.limb).enumerate() { limbs[k] = (l, TABU_GAIN) }
        let done = moves(&after, &on, w, &limbs, &mut s.at, &mut left, true, &mut found);
        if !found.is_empty() {
            // (It was found some ticks ago: the hands have tired since.)
            if lasts(b, c, w, y.limb, &y.to, y.mid, y.z1, y.dur).is_some() { let y = y.clone(); return Found::Move(phase(&s, y)) }
            found.clear();
            (s.judged, s.at) = (s.judged + 1, At::default());
            continue;
        }
        if !done { return Found::More(s) }
        (s.judged, s.at) = (s.judged + 1, At::default());
    }
    // Nothing leads up: the easiest that the hands, as they are now, can do.
    match s.ways.iter().position(|y| lasts(b, c, w, y.limb, &y.to, y.mid, y.z1, y.dur).is_some()) {
        Some(k) => { let y = s.ways.swap_remove(k); Found::Move(phase(&s, y)) }
        None => Found::Nothing,
    }
}

/// Whether the hands, as tired as they are now, last through a move of
/// `limb` to `to` (they tire while it is off) and hold the stance it ends
/// in: if so, what that stance asks of the harder-worked hand, Q30.
fn lasts(b: &Body, c: &Climbing, w: &World, limb: usize, to: &Hold, mid: [i64; 2], z1: i64, dur: [u32; 3]) -> Option<i64> {
    let at = [mid[0], mid[1], z1];
    let (mut s3, mut s4) = (c.limbs, c.limbs);
    s3[limb] = None;
    s4[limb] = Some(*to);
    let four = split(b, c, w, &s4, at, false, false);
    if !four.ok { return None }
    let three = split(b, c, w, &s3, at, false, false);
    let mut after = c.clone();
    for k in 0..2 { for _ in 0..dur.iter().sum::<u32>() { grip_step(&mut after.grip[k], three.tl[k], three.tl[k] == 0) } }
    (split(b, &after, w, &s3, at, false, false).ok && split(b, &after, w, &s4, at, false, false).ok).then_some(four.tl[0].max(four.tl[1]))
}

/// Moves that the climber believes will hold, limb by limb (each with the
/// least it must gain, µm), with the body in its usual place; only if that
/// finds nothing at all, the limbs again with it elsewhere ([`places`]: each
/// limb in the one place that asks least of the hands). Best hold first,
/// added to `out` (empty at the start); only the first if `one`. It goes on
/// from `at` and stops when no work is `left`: then false, and `at` is where
/// to go on. All of it counts: finding places, looking over the reach, every
/// hold, every split and friction check.
///
/// `left` is looked at before each limb and each hold, not within one, and
/// it always gets one of them further. So a tick's work is at most
/// [`WORK_PER_TICK`] and one step more: a limb's (up to seven places, a load
/// split each, an exact friction check for the easiest three, and one look
/// over the reach) or a hold's (one exact check).
fn moves(b: &Body, c: &Climbing, w: &World, limbs: &[(usize, i64); 4], at: &mut At, left: &mut i64, one: bool, out: &mut Vec<Way>) -> bool {
    let fr = Frame::new(c.into);
    let pos = b.pos;
    // (Something done this tick already, here or by a call before.)
    let mut further = *left < WORK_PER_TICK;
    while at.limb < 8 {
        let (limb, min_gain) = limbs[at.limb as usize % 4];
        let elsewhere = at.limb >= 4;
        // (Nowhere else unless every limb in the usual place found nothing.
        // What pass two finds comes after this limb's first look, below.)
        if at.limb == 4 && at.holds.is_none() && !out.is_empty() { break }
        if *left <= 0 && further { return false }
        let mut s3 = c.limbs;
        s3[limb] = None;
        if at.holds.is_none() {
            // Off this limb: does the body stay on the other three, in its
            // usual place, or else where that asks least of the hands?
            let mut stand: Vec<(i64, [i64; 3])> = Vec::new();
            let at_places = if elsewhere {
                let (mut v, cells) = places(b, w, &fr, &s3, pos[2]);
                *left -= cells / TRUNK_CELLS;
                if !v.is_empty() { v.remove(0); }
                v
            } else { body_pos(b, &fr, &s3).map(|p| vec![[p[0], p[1]]]).unwrap_or_default() };
            *left -= 1;
            for p in at_places {
                *left -= 1;
                let q = [p[0], p[1], pos[2]];
                if !(0..4).all(|l| s3[l].map_or(true, |h| reaches(b, &fr, l, q, h.at))) { continue }
                *left -= SPLIT_WORK;
                let t = split(b, c, w, &s3, q, false, false);
                if t.ok { stand.push((t.tl[0].max(t.tl[1]), q)) }
            }
            stand.sort_by_key(|x| x.0);
            // (The three easiest: a check each.)
            let found = stand.into_iter().take(3).map(|x| x.1).find(|&q| {
                let three = split(b, c, w, &s3, q, false, true);
                *left -= SPLIT_WORK + three.work as i64;
                three.ok
            });
            further = true;
            let Some(at_z0) = found else { *at = At { limb: at.limb + 1, ..At::default() }; continue };
            at.place = [at_z0[0], at_z0[1]];
            let mut holds = candidates(b, c, w, &fr, limb, at_z0, min_gain);
            *left -= (2 * (reach(b, limb) / CELL + 1) + 1).pow(3) / SCAN_CELLS + 2 * holds.len() as i64;
            holds.reverse();
            at.holds = Some(holds);
        }
        let mid = at.place;
        while let Some(h) = at.holds.as_mut().and_then(|v| v.pop()) {
            if *left <= 0 && further { at.holds.as_mut().unwrap().push(h); return false }
            further = true;
            *left -= 1;
            // (It may have gone since it was found.)
            if !ground::solid(w, h.cell) { continue }
            let mut s4 = s3;
            s4[limb] = Some(h);
            let Some(p4) = body_pos(b, &fr, &s4) else { continue };
            let z1 = p4[2];
            let at_z1 = [mid[0], mid[1], z1];
            if !(0..4).all(|l| s4[l].map_or(true, |h| reaches(b, &fr, l, at_z1, h.at))) { continue }
            // Four splits, and the hands' tiring a tick at a time.
            let dur = durations(b, c, w, &fr, limb, c.limbs[limb], &h, pos, mid, z1);
            *left -= 4 * SPLIT_WORK + dur.iter().sum::<u32>() as i64 / 16;
            let Some(strain) = lasts(b, c, w, limb, &h, mid, z1, dur) else { continue };
            // The exact friction check last: it costs the most by far.
            if z1 != pos[2] {
                let up = split(b, c, w, &s3, at_z1, false, true);
                *left -= SPLIT_WORK + up.work as i64;
                if !up.ok { continue }
            }
            out.push(Way { strain, limb, to: h, dur, mid, z1 });
            if one { return true }
        }
        *at = At { limb: at.limb + 1, ..At::default() };
    }
    true
}

/// ⌊log2(x)⌋ in Q8 (x ≥ 1), integer: the whole part from the bit length,
/// eight fraction bits by repeated squaring.
fn log2_q8(x: i128) -> i64 {
    let x = x.max(1) as u128;
    let n = 127 - x.leading_zeros() as i64;
    // y in [1, 2), Q32.
    let mut y: u128 = if n >= 32 { x >> (n - 32) } else { x << (32 - n) };
    let mut frac = 0;
    for i in 0..8 {
        y = (y * y) >> 32;
        if y >= 2 << 32 { y >>= 1; frac |= 1 << (7 - i) }
    }
    n * 256 + frac
}

/// How good a hold is for where it's going, Q8 (256 a jug or a top face).
fn quality_q8(h: &Hold, foot: bool) -> i64 {
    if h.face == 4 { return 256 }
    if foot {
        if h.smooth() { 64 } else { (2 * D_UNTRAINED[h.depth() as usize]).min(256) * angle_factor(h.angle(), h.depth()) / 256 }
    } else { hand_quality(h) / 256 }
}

/// A move's look, shift and reach, ticks (module docs, "How long a move
/// takes"): from the hold's quality and size, the limb's travel, the
/// shift's and the rise's lengths, the hold's water film and the hands'
/// fatigue.
pub fn durations_of(to: &Hold, foot: bool, travel: i64, shift: i64, rise: i64, film_q8: i64, fatigue: i64, strain: i64) -> [u32; 3] {
    // Slowing factors, Q10: wet ×(1 + film), tired ×(1 + mf).
    let fat = 1024 + (fatigue.clamp(0, ONE) >> 20);
    let k = (1024 + film_q8.clamp(0, 255) * 1024 / 255) * fat / 1024;
    let tq = quality_q8(to, foot);
    // Hanging on hard holds, the look is cut short (to a quarter at most).
    let comfort = 1024 - (strain.clamp(0, ONE * 3 / 4) >> 20);
    let look = (LOOK_TICKS as i64 * 256 + TEST_TICKS as i64 * (256 - tq)) * k / (256 * 1024) * comfort / 1024;
    let sh = ((shift.abs() + SHIFT_V - 1) / SHIFT_V).max(SHIFT_MIN as i64) * fat / 1024;
    // Fitts: W the hold's depth (a top face its flat top's, a smear 20 mm).
    let w_um = if to.face == 4 { DEPTH_MM[to.depth() as usize] * 1000 } else if to.smooth() { 20_000 } else { DEPTH_MM[to.depth() as usize].max(4) * 1000 };
    let bits = (log2_q8(2 * travel as i128 * 256 / w_um as i128) - 8 * 256).max(0);
    let mt = (FITTS_A * 65_536 + FITTS_B_Q8 * bits) * k / (65_536 * 1024);
    let up = (rise.abs() + RISE_V - 1) / RISE_V * fat / 1024;
    [look.max(1) as u32, sh.max(1) as u32, mt.max(up).max(2) as u32]
}

/// How long a hand or foot tests `to` once on it, before it is weighted,
/// ticks (module docs, "Searching"): 0 for a top face or a jug (taken at a
/// glance) and for a foot on an edge 20 mm deep or more (placed by eye);
/// else [`TEST_MIN`] and up to [`TEST_MORE`] more, the poorer the hold
/// looks. From the hold's descriptor only (what the climber sees), so the
/// same every tick of the move.
pub fn test_ticks(to: &Hold, foot: bool) -> u32 {
    if to.face == 4 || (!foot && to.jug()) { return 0 }
    if foot && !(to.smooth() || to.depth() <= 3) { return 0 }
    let q = quality_q8(to, foot).clamp(0, 256);
    TEST_MIN + (TEST_MORE as i64 * (256 - q) / 256) as u32
}

/// A move's look, shift and reach as [`durations_of`] makes them, the
/// hold's test ([`test_ticks`]) moved from the look (the still time it is
/// part of) to the end of the reach, where the limb does it on the hold.
fn durations(b: &Body, c: &Climbing, w: &World, fr: &Frame, limb: usize, from: Option<Hold>, to: &Hold, start: [i64; 3], mid: [i64; 2], z1: i64) -> [u32; 3] {
    let [look, shift, reach] = durations_raw(b, c, w, fr, limb, from, to, start, mid, z1);
    let test = test_ticks(to, limb >= 2);
    [look.saturating_sub(test).max(1), shift, reach + test]
}

fn durations_raw(b: &Body, c: &Climbing, w: &World, fr: &Frame, limb: usize, from: Option<Hold>, to: &Hold, start: [i64; 3], mid: [i64; 2], z1: i64) -> [u32; 3] {
    let a = from.map_or(root(b, fr, limb, start), |h| h.at);
    let travel = isqrt(dist2(a, to.at)) as i64;
    let shift = isqrt(dist2([start[0], start[1], 0], [mid[0], mid[1], 0])) as i64;
    let fatigue = c.grip[0].mf.max(c.grip[1].mf);
    // The hands' load now against their full capacity, Q30.
    let strain = (0..2).filter_map(|k| c.limbs[k].map(|h| {
        let full = hand_cap(b.weight_un(), &h);
        if full > 0 { (c.hand_force[k] as i128 * ONE as i128 / full as i128).min(ONE as i128) as i64 } else { ONE }
    })).max().unwrap_or(0);
    durations_of(to, limb >= 2, travel, shift, z1 - start[2], film(w, to.cell, to.face) as i64, fatigue, strain)
}

/// Whether both hands are on a top the climber wants and can stand on,
/// low enough to pull over: the mantle, if so.
fn mantle(b: &Body, c: &Climbing, w: &World) -> Option<Phase> {
    let (Some(l), Some(r)) = (c.limbs[LH], c.limbs[RH]) else { return None };
    // Both on tops, or on the front edge of one (the same lip, a finger
    // below), at most 10 cm apart in height (a coping and the top behind it);
    // the body stands up on one of them.
    let lip = |h: &Hold| h.face == 4 || ground::open(w, add(h.cell, [0, 0, 1]));
    if !lip(&l) || !lip(&r) || (l.cell[2] - r.cell[2]).abs() * CELL > MANTLE_DZ { return None }
    let into = [c.into[0], c.into[1], 0];
    for cell in [add(l.cell, into), l.cell, add(r.cell, into), r.cell] {
        let z = cell[2];
        let top = ground::top_um(z);
        if top < c.goal[2] - TOP_SLACK || top > b.pos[2] + shoulder_h(b) + b.build.sized(300_000) { continue }
        if ground::solid(w, cell) && ground::clear(w, cell[0], cell[1], z, b.build.rows()) {
            let end = [cell[0] * CELL + CELL / 2, cell[1] * CELL + CELL / 2, top];
            return Some(Phase::Mantle { t: 0, start: b.pos, end });
        }
    }
    None
}

// ── Testing a hold ────────────────────────────────────────────────────────

/// The test at the end of a move's reach, ticks: [`test_ticks`] of its
/// hold; none for a limb going back from a rejected hold (a move with no
/// look, `dur[0] == 0`: every planned move looks for a tick at least).
pub fn move_test(p: &Phase) -> u32 {
    match p { Phase::Move { limb, to, dur, .. } if dur[0] > 0 => test_ticks(to, *limb >= 2).min(dur[2].saturating_sub(1)), _ => 0 }
}

/// What a test found.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub enum Test {
    /// Taken: weighted from now on.
    Good,
    /// Grips worse than it looked (its film, felt now), and that matters:
    /// its true friction is under 7/8 of what the climber planned with, or
    /// some three of the stance with it held at its looks and none does at
    /// its true friction.
    Slick,
    /// Pulled at its share of the stance's load, it breaks off.
    Crumbles,
}

/// Test `to` for `limb` at the body's place now (module docs, "Searching").
/// The pull is the hold's share of the four-contact stance's load (as a
/// plan splits it); the feel is its true friction ([`mu_q6`]) against the
/// one it was planned with.
pub fn tested(b: &Body, c: &Climbing, w: &World, limb: usize, to: &Hold) -> Test {
    let fr = Frame::new(c.into);
    let mut s4 = c.limbs;
    s4[limb] = Some(*to);
    let pull = split(b, c, w, &s4, b.pos, false, false);
    let load = if limb < 2 { pull.hand[limb] } else { pull.vert[limb] };
    if load > break_force(w, to) { return Test::Crumbles }
    // Each stance of three with the new hold in it, the body shifted over it.
    let holds = |c: &Climbing| (0..4).filter(|&l| l != limb && s4[l].is_some()).any(|l| {
        let mut s3 = s4;
        s3[l] = None;
        body_pos(b, &fr, &s3).is_some_and(|p| split(b, c, w, &s3, [p[0], p[1], b.pos[2]], false, true).ok)
    });
    // Much slicker than it looked: the plan's margin is gone whatever stance comes next.
    let (seen, real) = (mu_planned(w, b.id, c, to, limb >= 2), mu_q6(w, to, limb >= 2));
    if real * 8 < seen * 7 { return Test::Slick }
    let mut felt = c.clone();
    feel(&mut felt, to);
    if holds(c) && !holds(&felt) { Test::Slick } else { Test::Good }
}

/// The holds the planner ranks for the moving limb (best first, the one
/// taken among them), while it looks: for the renderer, which turns the
/// head to them. Read-only: the sim never calls it.
pub fn considering(b: &Body, c: &Climbing, w: &World) -> Vec<Hold> {
    let Phase::Move { limb, to, dur, start, mid, .. } = c.phase else { return Vec::new() };
    if dur[0] == 0 { return vec![to] }
    let fr = Frame::new(c.into);
    let at = [mid[0], mid[1], start[2]];
    let mut gains = GAINS.to_vec();
    gains.push(ANY_GAIN);
    for g in gains {
        let v = candidates(b, c, w, &fr, limb, at, g);
        if v.contains(&to) { return v }
    }
    vec![to]
}

/// The limb testing its hold now, and how far into its test (ticks in, of
/// how many): for the renderer.
pub fn testing(c: &Climbing) -> Option<(usize, u32, u32)> {
    let Phase::Move { limb, t, dur: [look, shift, reach], .. } = c.phase else { return None };
    let test = move_test(&c.phase);
    let from = look + shift + reach - test;
    (test > 0 && t >= from).then(|| (limb, t - from, test))
}

/// Whether the climber is taking a limb back from a hold it rejected.
pub fn rejecting(c: &Climbing) -> bool { matches!(c.phase, Phase::Move { dur: [0, 0, _], .. }) }

// ── Each tick ─────────────────────────────────────────────────────────────

/// Move the body to `to`: horizontally as is (slow, quasi-static), up or
/// down through `lift`, with the metabolic cost of climbing on top.
fn move_to(b: &mut Body, c: &mut Climbing, to: [i64; 3]) {
    b.pos[0] = to[0];
    b.pos[1] = to[1];
    let dz = to[2] - b.pos[2];
    if dz == 0 { return }
    let pe = potential(b.mass(), dz);
    b.lift(dz);
    if dz > 0 {
        // ΔPE ÷ 0.245 in all: the rest (ΔPE × 151/49) to heat.
        c.rem_up += pe * 151;
        b.burn(c.rem_up / 49);
        c.rem_up %= 49;
    } else {
        // |ΔPE| ÷ 1.2 (the eccentric rule).
        c.rem_down += -pe * 5;
        b.burn(c.rem_down / 6);
        c.rem_down %= 6;
    }
}

fn grip_step(g: &mut Grip, tl: i64, rest: bool) {
    // R9 Q5, hand/grip constants at Δt = 0.05 s; rest doubles recovery (ESTIMATE r).
    const F_DT: i64 = 526_133;
    const R_DT: i64 = 34_360;
    const L_DT: i64 = 1 << 29;
    let mr = ONE - g.ma - g.mf;
    let need = tl - g.ma;
    let ctl = if need > 0 { (L_DT * need.min(mr)) >> 30 } else { (L_DT * need) >> 30 };
    let fat = (F_DT * g.ma) >> 30;
    let r = if rest { R_DT * 2 } else { R_DT };
    let rec = (r * g.mf) >> 30;
    g.ma = (g.ma + ctl - fat).clamp(0, ONE);
    g.mf = (g.mf + fat - rec).clamp(0, ONE - g.ma);
}

/// One tick of climbing, with the world read-only: a hold that crumbles
/// fails, but its flake isn't broken off (see [`step_sim`]).
pub fn step(b: &mut Body, w: &World) -> Option<Outcome> { step_inner(b, w, &mut Vec::new()) }

/// One tick of climbing; a hold that crumbles breaks off its flake
/// ([`break_off`]) after the tick.
pub fn step_sim(b: &mut Body, sim: &mut fv_core::sim::Sim) -> Option<Outcome> {
    let mut flakes = Vec::new();
    let o = step_inner(b, &sim.world, &mut flakes);
    for h in flakes { break_off(b, sim, &h); }
    o
}

/// After a contact fails: whether what still holds catches the climber
/// (two contacts at least, the real check). As it is, or with the body
/// swung in under those holds (`body_pos` of what's left, never higher:
/// a foot gone, the body sags onto the hands), which it then is
/// (`move_to`: the drop paid as any other).
fn catch(b: &mut Body, c: &mut Climbing, w: &World) -> Split {
    if c.limbs.iter().flatten().count() < 2 { return Split::default() }
    let fr = Frame::new(c.into);
    let limbs = c.limbs;
    let here = split(b, c, w, &limbs, b.pos, true, true);
    if here.ok { return here }
    let Some(p) = body_pos(b, &fr, &limbs) else { return here };
    let p = [p[0], p[1], p[2].min(b.pos[2])];
    if !(0..4).all(|l| limbs[l].map_or(true, |h| reaches(b, &fr, l, p, h.at))) { return here }
    let swung = split(b, c, w, &limbs, p, true, true);
    if swung.ok { move_to(b, c, p) }
    swung
}

/// The hold of the limb a failed real check names, if a crumble.
fn crumbled(e: &Split, limbs: &[Option<Hold>; 4]) -> Option<Hold> { if e.crumbled { e.fail.and_then(|l| limbs[l]) } else { None } }

fn step_inner(b: &mut Body, w: &World, flakes: &mut Vec<Hold>) -> Option<Outcome> {
    let Mode::Climb(mut c) = std::mem::replace(&mut b.mode, Mode::Stand) else { return None };
    let mut out = None;
    let looking = match &mut c.phase {
        Phase::Idle { wait: 0 } => Some(Search::default()),
        Phase::Idle { wait } => { *wait -= 1; None }
        Phase::Search(s) => Some(std::mem::take(s)),
        _ => None,
    };
    if let Some(s) = looking {
        // (A search leaves the climber as it was: a mantle is there at its
        // start or not at all.)
        let over = if s.t == 0 { mantle(b, &c, w) } else { None };
        match over.map_or_else(|| search(b, &c, w, s), Found::Move) {
            // (A way found some ticks ago may have gone since: look again.)
            Found::Move(Phase::Move { to, .. }) if !ground::solid(w, to.cell) => c.phase = Phase::Idle { wait: 0 },
            Found::Move(m) => {
                if let Phase::Move { limb, from: Some(f), to, .. } = &m {
                    // (Once stuck, every hold let go of until it gains height.)
                    if to.at[2] < f.at[2] + TABU_GAIN || !c.tabu.is_empty() { c.tabu.push((f.cell, f.face)); c.last = Some(*limb) }
                }
                if matches!(m, Phase::Move { .. }) { c.stuck = false }
                c.phase = m;
            }
            Found::More(s) => c.phase = Phase::Search(s),
            Found::Nothing if b.pos[2] <= c.floor_z => {
                // Never left the ground: the wall can't be climbed from here.
                b.mode = Mode::Stand;
                crate::walk::stand_feet(b, w);
                return Some(Outcome::Refused);
            }
            Found::Nothing => {
                c.stuck = true;
                out = Some(Outcome::Blocked);
                c.phase = Phase::Idle { wait: BLOCKED_EVERY - 1 };
            }
        }
    }
    // Motion.
    let mut done = false;
    match c.phase.clone() {
        Phase::Move { limb, from, to, t, dur, start, mid, z1 } => {
            let [look, shift, reach] = dur;
            let test = move_test(&c.phase);
            let travel = (reach - test).max(1);
            if t < look {
                // Looking: all four on, still.
            } else if t < look + shift {
                let k = (t - look + 1) as i64;
                move_to(b, &mut c, [lerp(start[0], mid[0], k, shift as i64), lerp(start[1], mid[1], k, shift as i64), start[2]]);
            } else {
                if t == look + shift { c.limbs[limb] = None; if limb >= 2 { b.feet[limb - 2] = None } }
                // The body rises while the limb travels, and holds still for its test.
                move_to(b, &mut c, [mid[0], mid[1], lerp(start[2], z1, ((t - look - shift + 1).min(travel)) as i64, travel as i64)]);
            }
            if t + 1 >= look + shift + reach {
                // The holds that bore this move are felt; the new one only
                // touched, unless the limb tested it.
                for l in (0..4).filter(|&l| l != limb) { if let Some(h) = c.limbs[l] { feel(&mut c, &h) } }
                let verdict = if test > 0 { tested(b, &c, w, limb, &to) } else { Test::Good };
                if test > 0 { feel(&mut c, &to) }
                if verdict == Test::Good {
                    c.limbs[limb] = Some(to);
                    if limb >= 2 { b.feet[limb - 2] = Some(Plant { cell: to.cell, at: to.at }) }
                    c.phase = Phase::Idle { wait: 0 };
                } else {
                    // Rejected: not taken again until the climber gains
                    // height; a flake pulled off breaks off for real.
                    if verdict == Test::Crumbles { c.broken.push((to.cell, to.face)); flakes.push(to) }
                    c.tabu.push((to.cell, to.face));
                    c.phase = match from.filter(|f| ground::solid(w, f.cell)) {
                        // Back to the hold it came from, the body down to
                        // where it was (a move with no look and no shift).
                        Some(f) => Phase::Move { limb, from: Some(to), to: f, t: 0, dur: [0, 0, travel], start: b.pos, mid: [b.pos[0], b.pos[1]], z1: start[2] },
                        None => Phase::Idle { wait: 0 },
                    };
                }
            } else {
                c.phase = Phase::Move { limb, from, to, t: t + 1, dur, start, mid, z1 };
            }
        }
        Phase::Mantle { t, start, end } => {
            let k = (t + 1) as i64;
            let n = MANTLE_TICKS as i64;
            move_to(b, &mut c, [lerp(start[0], end[0], k, n), lerp(start[1], end[1], k, n), lerp(start[2], end[2], k, n)]);
            if t + 1 == MANTLE_TICKS { done = true } else { c.phase = Phase::Mantle { t: t + 1, start, end } }
        }
        Phase::Idle { .. } | Phase::Search(_) => {}
    }
    if b.pos[2] > c.best_z { c.best_z = b.pos[2]; c.tabu.clear(); c.last = None }
    if done {
        b.mode = Mode::Stand;
        crate::walk::stand_feet(b, w);
        return Some(Outcome::Climbed);
    }
    // A hold whose cell has gone (taken, burnt, fallen) holds nothing: that
    // contact fails first.
    let mut lost = false;
    for l in 0..4 {
        if c.limbs[l].is_some_and(|h| !ground::solid(w, h.cell)) {
            c.limbs[l] = None;
            if l >= 2 { b.feet[l - 2] = None }
            lost = true;
        }
    }
    // The hold it was going to has gone: it never bore anything, so the
    // climber stays on the others and looks again.
    if let Phase::Move { to, .. } = &c.phase { if !ground::solid(w, to.cell) { c.phase = Phase::Idle { wait: 0 } } }
    if matches!(c.phase, Phase::Mantle { .. }) && c.limbs[LH].is_none() && c.limbs[RH].is_none() { c.phase = Phase::Idle { wait: 0 } }
    if lost {
        if matches!(c.phase, Phase::Move { .. } | Phase::Search(_)) { c.phase = Phase::Idle { wait: 0 } }
        let caught = catch(b, &mut c, w);
        flakes.extend(crumbled(&caught, &c.limbs));
        if caught.ok {
            out = Some(Outcome::Slipped { caught: true });
        } else {
            b.feet = [None, None];
            b.mode = Mode::Fall { from_z: b.pos[2] };
            return Some(Outcome::Slipped { caught: false });
        }
    }
    // The world decides: the real check on the contacts as they are.
    let mut e = if matches!(c.phase, Phase::Mantle { .. }) {
        // Over the lip: the hands' jugs take the weight (scripted; no LP).
        let mut s = split(b, &c, w, &[c.limbs[0], c.limbs[1], None, None], b.pos, false, false);
        s.ok = true;
        s
    } else {
        split(b, &c, w, &c.limbs.clone(), b.pos, true, true)
    };
    if !e.ok {
        let l = e.fail.unwrap_or(0);
        if let Some(h) = crumbled(&e, &c.limbs) { c.broken.push((h.cell, h.face)); flakes.push(h) }
        c.limbs[l] = None;
        if l >= 2 { b.feet[l - 2] = None }
        // A move under way is abandoned (its limb stays off).
        if matches!(c.phase, Phase::Move { .. } | Phase::Search(_)) { c.phase = Phase::Idle { wait: 0 } }
        let caught = catch(b, &mut c, w);
        flakes.extend(crumbled(&caught, &c.limbs));
        if caught.ok {
            e = caught;
            out = Some(Outcome::Slipped { caught: true });
        } else {
            b.feet = [None, None];
            b.mode = Mode::Fall { from_z: b.pos[2] };
            return Some(Outcome::Slipped { caught: false });
        }
    }
    // Fatigue, loads, the cost of being on the wall.
    for k in 0..2 {
        let on = c.limbs[k].is_some();
        grip_step(&mut c.grip[k], if on { e.tl[k] } else { 0 }, !on || e.tl[k] == 0);
    }
    c.load = e.vert;
    c.hand_force = e.hand;
    // On the wall: Kozma & Pontzer's postural cost, moving or still.
    b.burn(b.mass() as i128 * ON_WALL_Q_PER_UG);
    b.mode = Mode::Climb(c);
    out
}

/// A crumbled hold's flake as a share `num/den` of what its cell holds
/// (module docs, "Crumbling"): face width (a cell's edge, `CELL_MM`) ×
/// d × t of a full cell for rock and wood, face × face × max(d, 20 mm) for
/// soil and grass, over the cell's volume; the whole cell if
/// that is half what's left or more. None if the cell holds no solid.
pub fn flake_share(w: &World, h: &Hold) -> Option<(i128, i128)> {
    if !in_box(w, h.cell) { return None }
    let c = w.get(h.cell[0] as usize, h.cell[1] as usize, h.cell[2] as usize);
    let solid = c.solid_mass().0 as i128;
    if c.substance == NONE || solid <= 0 { return None }
    let class = class_of(c.substance);
    let d = DEPTH_MM[h.depth() as usize].max(4) as i128;
    let e = CELL_MM as i128;
    let mm3: i128 = if matches!(class, Class::Soil | Class::Grass) { e * e * d.max(20) } else { e * d * thickness_mm(w, h.cell, h.face, class) as i128 };
    let want = w.subs[c.substance as usize].full_mass.0 as i128 * mm3 / (e * e * e);
    Some(if 2 * want >= solid { (solid, solid) } else { (want.max(1), solid) })
}

/// Break a crumbled hold's flake off its cell (module docs, "Crumbling"):
/// its share of the cell moves, exactly, to the open air cell in front of
/// the face, or else the climber's own air cell, unbonded, to fall. False
/// if it had nowhere to go (nothing moves).
pub fn break_off(b: &Body, sim: &mut fv_core::sim::Sim, h: &Hold) -> bool {
    let w = &sim.world;
    let Some((num, den)) = flake_share(w, h) else { return false };
    let free = |q: [i64; 3]| -> bool {
        if !in_box(w, q) || w.try_idx(q[0] as usize, q[1] as usize, q[2] as usize).is_none() { return false }
        let a = w.get(q[0] as usize, q[1] as usize, q[2] as usize);
        a.substance == NONE && a.solid_mass().0 == 0 && a.water.0 == 0 && a.ice.0 == 0
    };
    let own = cell_of(add(b.pos, [0, 0, com_h(b)]));
    let Some(dest) = [add(h.cell, FACE_N[h.face as usize]), own].into_iter().find(|&q| free(q)) else { return false };
    if w.try_idx(h.cell[0] as usize, h.cell[1] as usize, h.cell[2] as usize).is_none() { return false }
    let src = *w.get(h.cell[0] as usize, h.cell[1] as usize, h.cell[2] as usize);
    let mut to = *w.get(dest[0] as usize, dest[1] as usize, dest[2] as usize);
    let share = |v: i64| (v as i128 * num / den) as i64;
    let parts = src.solid.map(|m| share(m.0));
    let (water, ice, skin, core, nuclear) = (share(src.water.0), share(src.ice.0), share(src.skin.0), share(src.solid_energy.0), share(src.nuclear.0));
    let mut from = src;
    for k in 0..3 { from.solid[k].0 -= parts[k]; to.solid[k].0 += parts[k] }
    from.water.0 -= water;
    from.ice.0 -= ice;
    from.skin.0 -= skin;
    from.solid_energy.0 -= core;
    from.nuclear.0 -= nuclear;
    to.substance = src.substance;
    to.bonds = 0;
    to.water.0 += water;
    to.ice.0 += ice;
    to.skin.0 += skin;
    to.solid_energy.0 += core;
    to.nuclear.0 += nuclear;
    // (Ice's chemical energy rounds down in each cell: the odd µJ is heat.)
    let chem = |c: &fv_core::cell::Cell| ice_chemical(c.ice).0;
    to.solid_energy.0 += chem(&src) - chem(&from) - chem(&to);
    // Within the world: nothing crosses its edge, so its books don't move.
    // `place` refuses solid where a piece lies, which `free` can't rule
    // out: then nothing moves. Taking matter away is never refused. Both
    // mark Rapier's ground for rebuilding.
    if !crate::bleed::write(sim, dest, to) { return false }
    crate::write_cell(sim, h.cell, from);
    sim.bodies.dirty = true;
    true
}

/// Step off the wall onto the ground (`Act::Stand` while climbing): only
/// if there is standing room under the body within a step down of its
/// soles (or a step up). Then it stands there (the drop paid as `lift`
/// does: to heat, the legs brake). False if not: the climber stays on.
pub fn step_off(b: &mut Body, w: &World) -> bool {
    let Mode::Climb(c) = &b.mode else { return false };
    let fc = b.feet_cell();
    let Some(z) = ground::support(w, fc[0], fc[1], fc[2] - 1, cells_floor(STEP_OFF_UP), b.build.down_rows()) else { return false };
    if !ground::clear(w, fc[0], fc[1], z, b.build.rows()) { return false }
    let _ = c;
    let dz = ground::top_um(z) - b.pos[2];
    // A step up is paid from the store; with nothing to pay, stay on.
    if dz > 0 && b.store < potential(b.mass(), dz) { return false }
    b.set_velocity_muscle([0; 3]);
    b.lift(dz);
    b.mode = Mode::Stand;
    crate::walk::stand_feet(b, w);
    true
}

// ── For the world and the renderer ────────────────────────────────────────

/// The force a climbing body puts on its hold cells this tick: (cell, µN
/// downward), in limb order (vertical only; the wall's sideways share isn't
/// passed on).
pub fn loads(c: &Climbing) -> Vec<([i64; 3], i64)> {
    (0..4).filter_map(|l| c.limbs[l].filter(|_| c.load[l] > 0).map(|h| (h.cell, c.load[l]))).collect()
}

/// Where each limb's end is, µm: on its hold, or for the limb in the air
/// partway from its old hold to its new one. For the renderer only.
pub fn points(c: &Climbing) -> [Option<[i64; 3]>; 4] {
    let mut p = c.limbs.map(|h| h.map(|h| h.at));
    let test = move_test(&c.phase);
    if let Phase::Move { limb, from, to, t, dur: [look, shift, reach], .. } = c.phase {
        let n = (reach - test).max(1) as i64;
        if t > look + shift && (t - look - shift) as i64 >= n {
            // On the hold, testing it: patting out from it and back.
            let k = (t - look - shift) as i64 - n;
            let out = Frame::new(c.into).out;
            let d = PAT_OUT * [0, 2, 3, 2][(k % 4) as usize] / 3;
            p[limb] = Some(add(to.at, scale(out, d)));
        } else if t > look + shift {
            let k = (t - look - shift) as i64;
            let a = from.map_or(to.at, |h| h.at);
            // An arc: out from the wall at mid-swing.
            let lift = SWING_OUT * k * (n - k) * 4 / (n * n);
            p[limb] = Some([lerp(a[0], to.at[0], k, n), lerp(a[1], to.at[1], k, n), lerp(a[2], to.at[2], k, n) + lift]);
        }
    }
    p
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Two hands' shares are whole µN that sum to the load: what both can
    /// just hold, they hold, and one µN more is over what one of them can.
    #[test]
    fn hands_share_every_micronewton() {
        for can in [[300_000_000, 300_000_000], [300_000_001, 299_999_999], [190_000_000, 350_000_003], [7, 1], [0, 5]] {
            let all = can[0] as i128 + can[1] as i128;
            let over = |total: i128| {
                let s = shares(total, can.map(Some));
                assert_eq!(s[0] + s[1], total, "{can:?} {total}");
                (0..2).any(|l| s[l] > can[l] as i128)
            };
            for total in [0, 1, all / 3, all / 2, all - 1, all] { assert!(!over(total), "{can:?} hold {total}") }
            for more in 1..4 { assert!(over(all + more), "{can:?} don't hold {}", all + more) }
        }
        // One hand takes it all; none that can hold share it evenly.
        assert_eq!(shares(9, [None, Some(4)]), [0, 9]);
        assert_eq!(shares(9, [Some(0), Some(0)]), [5, 4]);
        assert_eq!(shares(9, [None, None]), [0, 0]);
    }

    /// A cell of twigs (or anything else) a third full holds a third as much.
    #[test]
    fn a_part_full_cell_is_as_much_weaker_a_hold() {
        use fv_core::cell::Cell;
        let mut w = World::new(8, 8, 8, 1, fv_core::units::celsius(15));
        let subs = w.subs.clone();
        for sub in [KINDLING, WOOD, SOIL, STONE] {
            // A side face with an edge to pull on.
            let cell = (0..8).flat_map(|z| (0..8).map(move |y| [3i64, y, z])).find(|&c| {
                w.set(3, c[1] as usize, c[2] as usize, Cell::solid_of(sub, 1000, 0, fv_core::units::celsius(15), &subs));
                let h = Hold { cell: c, face: 0, at: [0; 3], desc: descriptor(&w, c, 0) };
                h.depth() > 0 && !h.smooth()
            }).expect("an edge on one of 64 faces");
            let hold = Hold { cell, face: 0, at: [0; 3], desc: descriptor(&w, cell, 0) };
            let full = break_force(&w, &hold);
            assert!(full > 0 && full < i64::MAX, "{sub}");
            for fill in [500, 333, 200] {
                let c = Cell::solid_of(sub, fill, 0, fv_core::units::celsius(15), &subs);
                w.set(cell[0] as usize, cell[1] as usize, cell[2] as usize, c);
                let part = break_force(&w, &hold) as i128;
                let want = full as i128 * fill as i128 / 1000;
                assert!((part - want).abs() * 200 <= full as i128, "{sub} at {fill} per mille: {part} of {full}");
            }
        }
    }
}

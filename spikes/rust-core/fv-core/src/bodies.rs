//! Falling pieces: groups of cells that came loose move as rigid bodies
//! (Rapier, built for cross-platform determinism), then settle back into
//! the grid where they come to rest.
//!
//! The books stay exact through all of it:
//! - while a piece falls, gravity does work on it (`Books::gravity_work`);
//!   what doesn't stay as motion (friction, impact, the solver's damping)
//!   becomes heat in the piece's own cells, so heat + motion = work done;
//! - when it comes to rest, its remaining motion becomes heat too;
//! - the space a piece leaves fills with air from the surroundings (counted
//!   as crossing the edge), and the air a landing piece displaces goes into
//!   its own pores as far as they hold it, and the rest into the open space
//!   round it, shared by the room there (`displace_air`).
//!
//! A piece that tips off its support pivots on its real contact edge, so a
//! post burnt through at its foot leans and falls, rather than snapping
//! sideways.

use crate::cell::{Cell, BOND_X, BOND_Y, BOND_Z};
use crate::ledger::Books;
use crate::scene::natural_bonds;
use crate::substance::{CELL_MM, CELL_VOLUME_ML, FACE_MM2, GASES, GRASS, KINDLING, LEAVES, NONE, WATER_PER_CELL, WOOD};
use crate::units::*;
use crate::world::{Tally, World};
use rapier3d::prelude::*;
/// The pose types pieces are placed with (for tests and tools).
pub use rapier3d::prelude::{Pose, Rotation, Vector};

/// The most a piece at rest may be off square and still go into the grid,
/// rad (10°): squared, it barely moves. Further off, it sleeps where it
/// lies (see [`Asleep`]).
const MAX_SNAP: f32 = 0.174_532_93;
/// The furthest settling may move any point of a piece along any axis, µm:
/// half a cell, as far as snapping to the nearest cell ever moves one. The
/// whole placement counts (the turn to square, and the offset `settle`
/// picks to rest it on something). Further (a long piece lying across a
/// slope, its low end lifted 20 cm into its row), it sleeps where it lies
/// instead (the lead's ruling of #52).
const MAX_SQUARE_MOVE_UM: i64 = CELL_MM * 500;
/// How far into the ground a piece may fall asleep before it is lifted out
/// to rest on it, µm (`lift_to_rest`).
const REST_UM: i64 = 1_000;
/// How many steps a piece at rest waits in flight for another piece in
/// flight over its place to move, at most.
const MAX_WAITS: u32 = 32;
/// How far past the box's sides Rapier's ground goes, in cells: the
/// grid's mirrored ground (see `rebuild_ground`). 60 cm: a piece whose
/// centre of mass is inside the box reaches no further out than that.
const MARGIN: i32 = 600 / CELL_MM as i32;
/// How far in from its cells' outer side faces a falling piece's collider
/// sits, along x and y, m: 4 mm (a piece's boxes shrink by that over its
/// whole width), so side faces and edges flush in the grid don't touch: a
/// piece the shape of a hole drops into it, rather than hanging on its rim,
/// and a piece flush against a wall doesn't rub on it. Its bottom and top
/// stay flush with its cells: inset there too, a big piece landed on flat
/// ground kept rocking (a 768-cell hearth: still at tick 44, not 19).
/// (4 mm of a 10 cm cell; the same share of any other, so that a piece fits a hole of
/// its own shape as loosely at any size \[U\]: Rapier's 5 mm tolerance doesn't shrink.)
const INSET: f32 = CELL_MM as f32 / 25_000.0;
/// `INSET` in µm: the band at the edge of what a piece rests on where its
/// colliders (inset) and its cells (not) disagree on whether it is held
/// (#48). In it the statics check, on the colliders, decides.
#[doc(hidden)]
pub const INSET_UM: i64 = CELL_MM * 40;
const _: () = assert!((INSET * 1e6) as i64 == INSET_UM);
/// Friction at a contact, for the statics check (`crate::statics`): as
/// Rapier combines it (the average of the two colliders': pieces 0.7, the
/// ground 0.8).
const MU_GROUND: (i64, i64) = (3, 4);
const MU_PIECES: (i64, i64) = (7, 10);
/// A piece Rapier brings to rest where the grid's balance rule says it
/// tips over (its centre of mass past what it rests on; held up by
/// contact beside it, or leaning) is turned this far about the support
/// edge the rule found, toward its overhang, and let move again: the rule
/// decides whether a piece tips, Rapier only moves it. Rad; 0.1 rad turns a
/// 10 cm cell's far edge 1 cm, under Rapier's contact tolerance. The turn's axis
/// lies along the edge, so it never pushes the piece into a wall it was
/// held against.
const TIP_STEP: f32 = 0.1;
/// At most this many turns for one piece (6 rad in all): past that it
/// settles where Rapier left it.
const MAX_TIPS: u32 = 60;
/// Gravity, m/s².
const G: f32 = 9.806_65;
/// Physics sub-steps per tick (4 at 10 cm: Rapier is steadier at 12.5 ms). How fast a
/// piece lands doesn't depend on the size of its cells, so the steps shrink with them: a
/// piece one cell across goes the same share of its width in a step at any size (half of
/// it after a fall of 1 m; faster than that is CCD's to catch). (At 5 cm with four, a
/// small piece went a whole cell into the ground.)
const SUBSTEPS: usize = 4 * 100 / CELL_MM as usize;
/// Ticks a piece must be nearly still before it settles into the grid.
const SETTLE_TICKS: u32 = 10;
/// Rapier's CCD substeps per physics step (#54): a step in which a piece
/// strikes something is split at the impact, up to this many times, so a
/// fast piece lands on what it hits instead of a step's travel into it.
const CCD_SUBSTEPS: usize = 4;
/// A piece moving but kept within `ROCK_M` of where its centre of mass
/// was, and turned at most `ROCK_TURN` from it, for `ROCK_TICKS` ticks, is
/// at rest (`still`): rocking in place. (From one rocking column of 10 cm cells \[U\].)
const ROCK_TICKS: u32 = 20;
/// And for so long one that counts as pushed past friction (`pushed_past_friction`), which looks
/// only at what the ground and the sleeping hold: one that really is slides off. A few leaves
/// lying on each other, all awake, else kept each other so for half a minute and more. (Three seconds \[U\]: kept
/// within a centimetre, it creeps by 3 mm/s at the most.)
const PUSHED_TICKS: u32 = 60;
/// How many times heavier a piece resting on another must be for the one
/// under it to dominate it in the solver (see `step`).
const DOMINANT_RATIO: f32 = 4.0;
/// How deep, µm, a moving piece may be left in the ground after a tick's
/// physics before it is moved back out (see `step`): what Rapier itself leaves alone, at
/// any size of cell.
const PUSH_UM: i64 = 5_000;
/// How far off a point where two things meet may be and still bear, m (see `Bearing`): as far as a
/// piece may lie in the ground before `push_out` raises it, so it touches before that.
const BEARS_M: f32 = PUSH_UM as f32 * 1e-6;
/// How often `push_out` raises a piece out of what it lies in before the solver is given only
/// points that bear for it \[U\]. (A fall ends with two or three.)
const SINKS: u32 = 4;
/// The same into a sleeping piece: the most one may fall asleep in another (the lead's
/// bound, 13 Dec 2026). Not `PUSH_UM`: Rapier leaves two things 5 mm into each other and
/// comes down to that from above, so in any pile that would push every tick and use up
/// `PUSH_CAP`. In metres at any size of cell, as Rapier's 5 mm is.
const PIECE_PUSH_UM: u64 = 10_000;
/// The most times `push_out` moves one piece out of the ground or a sleeping one before it
/// is left to the solver alone (a piece pushed out of a wedge it falls back
/// into would otherwise never come to rest): it then sleeps where it lies if
/// the rule holds it there, and tips or slips on if not.
const PUSH_CAP: u32 = 60;
/// The most times one piece at rest has itself and what it lies in parted (`part`) before
/// they are left as they are \[U\]: each time it falls back into the same place it comes to
/// the same end.
const PART_CAP: u32 = 8;
/// How far off a place clear of everything is looked for, and in what steps, µm: past the
/// height of a small pile \[U\].
const PART_UM: i64 = 1_000_000;
const PART_STEP_UM: i64 = 5_000;
/// How many cells off a wisp of litter may be pushed (`push_litter_aside`) \[U\].
const LITTER_REACH: usize = 6;
/// The most cells of burning leaves or grass that come apart at once (`come_apart`), few enough
/// that the air they put out of their places spreads; a bigger heap sheds as many (`shed`) \[U\].
const APART: usize = 8;
/// And how often it does, ticks \[U\]. (A crown of 2,400 cells is all in the grid in a minute.)
const APART_EVERY: u64 = 4;
/// And how far each may go, cells: as far round it as `settle` looks for other pieces, and few
/// enough that the air it puts out of its place stays within what the levels take note of.
const APART_REACH: usize = 3;
/// And how far that air may go, cells \[U\].
const APART_AIR: usize = 5;
// (From a leaf's place to where its air ends up it is a brick at the most: air let into a coarse
// brick further off than the next isn't noted, `Levels::note_air`, and would be lost.)
const _: () = assert!(APART_REACH + APART_AIR <= crate::world::B);
/// The most one push-out move takes a piece, m (half a cell: never past a
/// wall or floor cell).
const PUSH_MAX_M: f32 = CELL_M / 2.0;
const ROCK_M: f32 = 0.01;
const ROCK_TURN: f32 = 5.0 * core::f32::consts::PI / 180.0;
/// A cell's edge, m: what makes a piece in Rapier its real size, whatever the
/// cells are. (Written as 0.1 until 25 Dec 2026: at 5 cm every piece fell at
/// twice its size, with twice the energy.)
const CELL_M: f32 = CELL_MM as f32 / 1_000.0;
/// How far a piece let go resting on something starts into it, m (0.1 mm;
/// see `detach`): within Rapier's slop, far under the 1 mm a piece may lie
/// in the ground, and the settle's 2 mm.
const SINK: f32 = 0.000_1;

pub struct Piece {
    pub handle: RigidBodyHandle,
    /// Cells with their offset (in cells) from the piece's origin.
    pub cells: Vec<([i32; 3], Cell)>,
    /// Mass, kg.
    pub mass: f32,
    /// Height of the centre of mass when it came loose, m.
    pub start_z: f32,
    /// Work gravity has done on it so far, µJ.
    pub gravity_work: i64,
    /// Kinetic energy at the end of the last tick, µJ.
    pub kinetic: i64,
    pub still: u32,
    /// Steps it has stayed in flight because its place was under another
    /// piece still in flight.
    pub waits: u32,
    /// At rest and settling this step (see `settle`).
    pub ready: bool,
    /// Its place in the order pieces were let go.
    pub id: u64,
    /// At rest well off square and held where it is (see [`Asleep`]).
    pub asleep: Option<Asleep>,
    /// Squared into the grid because it got hot while asleep: only the plain
    /// balance rule holds it there, not what holds a settled piece.
    pub heated: bool,
    /// Asleep after squaring it up on heat failed (it couldn't fit): no
    /// new try until what holds it changes.
    pub heat_blocked: bool,
    /// Times it was turned about its support edge as it came to rest
    /// (see [`TIP_STEP`]).
    pub tips: u32,
    /// Its rotation before its last turn about an edge: at rest again
    /// within half a turn of it, the turn didn't take (see `step`).
    pub turned_from: Option<Rotation>,
    /// Rocking in place (see [`ROCK_TICKS`]): ticks it has kept within
    /// reach of where its centre of mass and rotation were at the start.
    /// Awake pieces only, so not in the hash or checkpoints.
    pub rock: Option<(u32, Vector, Rotation)>,
    /// Times `push_out` has moved it out of the ground or a sleeping piece since it was let go
    /// or last woke (at most `Bodies::push_cap`). Awake pieces only.
    pub pushes: u32,
    /// Times it had itself and a piece it lay in parted (`part`), since it was let go or last
    /// woke (at most `PART_CAP`). Awake pieces only.
    pub parts: u32,
    /// Ticks it has stood at rest, held by nothing the rule knows and with nowhere to go, since
    /// it last moved. Of a piece awake only.
    pub stays: u32,
}

impl Piece {
    /// Asleep, nothing of its flight is left to it but its turns (`tips`): so it goes on the
    /// same if it is handed back awake, whether or not it went through a checkpoint between.
    fn landed(&mut self) { (self.still, self.rock, self.pushes, self.parts, self.stays, self.turned_from, self.heated) = (0, None, 0, 0, 0, None, false) }
}

/// A piece that fell and settled (its cells, sorted), with `around`, a
/// digest of the solids within a cell of it (their substance, bonds and
/// mass). While nothing there changes (no edit, no load put on or taken
/// off, no piece landing, no bond breaking, no crushing or burning away),
/// the structure check also holds it by what it came to rest on: crushed
/// cells under it, and a cell beside it within friction
/// ([`crate::structure::settle_full`]). The balance rule decides whether
/// a piece tips; Rapier only moves it: where the rule says a piece at rest
/// tips, it is turned about the edge the rule found ([`TIP_STEP`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Settled { pub cells: Vec<[usize; 3]>, pub around: u64, pub rest: Option<RestPose> }

/// Where a settled piece lay as a body before it went into the grid: its
/// pose (the bits of its translation and rotation) and, for each cell it
/// took, the cell's offset in the piece. If the structure check lets it go
/// again with nothing round it changed (the grid, squared, not holding what
/// the balance rule held: a block leaning on a prop beside it), it doesn't
/// fall again: it is rebuilt there, exactly, asleep (see `detach`).
/// State: in the hash and checkpoints.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RestPose { pub pose: [u32; 7], pub map: Vec<([usize; 3], [i32; 3])> }

impl RestPose {
    fn of(pose: &Pose, map: Vec<([usize; 3], [i32; 3])>) -> RestPose {
        let (t, r) = (pose.translation, pose.rotation);
        RestPose { pose: [t.x.to_bits(), t.y.to_bits(), t.z.to_bits(), r.x.to_bits(), r.y.to_bits(), r.z.to_bits(), r.w.to_bits()], map }
    }
    fn pose(&self) -> Pose {
        let f = |i: usize| f32::from_bits(self.pose[i]);
        Pose::from_parts(Vector::new(f(0), f(1), f(2)), Rotation::from_xyzw(f(3), f(4), f(5), f(6)))
    }
}

/// A digest of the solids (substance, bonds) within a cell of `cells`.
fn around(w: &World, cells: &[[usize; 3]]) -> u64 {
    let lo = [0, 1, 2].map(|a| cells.iter().map(|p| p[a]).min().unwrap_or(0).saturating_sub(1));
    let hi = [(0, w.nx), (1, w.ny), (2, w.nz)].map(|(a, n)| (cells.iter().map(|p| p[a]).max().unwrap_or(0) + 1).min(n - 1));
    let mut h = 0xcbf2_9ce4_8422_2325u64;
    for z in lo[2]..=hi[2] { for y in lo[1]..=hi[1] { for x in lo[0]..=hi[0] {
        let c = w.get(x, y, z);
        let solid = c.substance != NONE && c.solid_mass().0 > 0;
        let (sub, bonds, mass) = if solid { (c.substance as u64, c.bonds as u64, c.solid_mass().0 as u64) } else { (0, 0, 0) };
        for v in [sub, bonds, mass] { h ^= v; h = h.wrapping_mul(0x100_0000_01b3) }
    }}}
    // Bodies' loads round it (`World::body_loads`): one starting, ending or
    // changing is a change. (None: the value as it always was.)
    for (p, f) in &w.body_loads {
        if (0..3).all(|a| p[a] >= lo[a] && p[a] <= hi[a]) { for v in [p[0] as u64, p[1] as u64, p[2] as u64, *f as u64] { h ^= v; h = h.wrapping_mul(0x100_0000_01b3) } }
    }
    h
}

/// A grid cell standing for a sleeping piece's cell during radiation (see
/// [`Bodies::occupy`]): where, whose, the grid's own cell kept aside, and
/// the piece cell as it stood in (a piece cell may stand in two grid cells,
/// one holding its centre and one it half fills: it takes back what
/// radiation did to each, summed).
#[derive(Clone, Debug)]
pub struct Occupied { pub i: usize, pub at: [usize; 3], pub piece: usize, pub cell: usize, pub own: Cell, pub was: Cell }

/// Where sleeping pieces lie in one grid cell ([`World::lying`]): each piece
/// cell is sampled at 4×4×4 points (the centres of its sub-cubes, placed by
/// its pose) and the points binned into grid cells by floor.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Lying {
    /// How much of the cell pieces fill, of 1024 (16 a sample, all
    /// pieces, at most 1024).
    pub share: u16,
    /// The piece with the most samples here, and its cell (index into its
    /// `cells`); ties to the first in piece order.
    pub piece: u64,
    pub cell: u32,
    /// That cell's samples here.
    pub samples: u8,
}

/// A piece cell's 64 sample points in the world, m: the centres of its
/// 4×4×4 sub-cubes, placed by the piece's pose (as [`cells_at`] places its
/// centre).
fn samples(pose: &Pose, off: [i32; 3]) -> impl Iterator<Item = Vector> + '_ {
    let at = |o: i32, i: usize| (o as f32 + (i as f32 + 0.5) / 4.0) * CELL_M;
    (0..64).map(move |s| *pose * Vector::new(at(off[0], s % 4), at(off[1], s / 4 % 4), at(off[2], s / 16)))
}

/// The grid cell a point lies in, if inside the box, and how far up its cell it is, of 1.
fn grid_of(w: &World, v: Vector) -> Option<([usize; 3], f32)> {
    let q = [(v.x / CELL_M).floor(), (v.y / CELL_M).floor(), (v.z / CELL_M).floor()];
    if q.iter().any(|c| *c < 0.0) || q[0] as usize >= w.nx || q[1] as usize >= w.ny || q[2] as usize >= w.nz { return None }
    Some(([q[0] as usize, q[1] as usize, q[2] as usize], v.z / CELL_M - q[2]))
}

/// A sample touches the solid of the grid cell it is in (grass, or ground
/// it sank into), and the top of solid ground below, through open air or
/// grass, when it is within this much of a cell above it (the lowest
/// samples of a cell lying flat are an eighth of a cell up).
const TOUCH_ABOVE: f32 = 0.25;

/// Conductance of the contact between a piece and the ground it rests on,
/// mW/(m²·K), in series with the two half cells: rough rock on rock or soil
/// in air at a few kPa, of the order of 10² to 10³ W/m²K (Madhusudana,
/// Thermal Contact Conductance, 2nd ed. 2014, ch. 3, rough surfaces at low
/// contact pressure; gas in the gaps carrying most of it). [U] at 200.
pub const CONTACT_H: i64 = 200_000;

/// How deep a piece may fall asleep in what it treats as ground, µm
/// ([`Bodies::ground_skip`]): the engine's own bound (#54; lead, 13 Dec),
/// checked as it falls asleep (debug builds), every tick by the soak, and on
/// reading a checkpoint (bug 145).
pub const SLEEP_MAX_UM: u64 = 10_000;

/// A piece at rest more than `MAX_SNAP` off square, which the balance rule
/// (on its real pose) says is held where it lies, leaning or propped:
/// squared into the grid it would visibly stand up or lie down, so it stays
/// a rigid body, fixed, asleep, until what holds it changes (`support`:
/// each cell beside its cells, not its own, with its substance and solid
/// mass when it fell asleep: a solid one gone, turned to another substance,
/// or burnt to under half, or something landing where there was nothing).
/// Its cells keep their state and exchange
/// heat and pore gas with the grid cells they lie in (`map`, by each cell's
/// centre when it fell asleep: integers from then on; see
/// [`Bodies::exchange`]); when one of them reaches ignition, or touches a
/// lit or flaming cell, it is squared into the grid where it lies, so the
/// fire burns it there (`heat_snaps`).
///
/// `leans`: the sleeping pieces it may rest or lean on (by id, sorted):
/// each with a cell within a cell of one of its cells, level with it or
/// below, when it fell asleep. Their cells aren't grid cells, so `support` can't see
/// them; when one of them is no longer asleep (woken, squared into the
/// grid, gone), this one wakes too, down the chain (#54).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Asleep { pub map: Vec<[usize; 3]>, pub support: Vec<([usize; 3], u8, i64)>, pub leans: Vec<u64> }

impl Asleep {
    fn new(w: &World, map: Vec<[usize; 3]>) -> Asleep {
        let own: std::collections::BTreeSet<[usize; 3]> = map.iter().copied().collect();
        let mut support: Vec<([usize; 3], u8, i64)> = Vec::new();
        for q in &own {
            for d in [[1i64, 0, 0], [-1, 0, 0], [0, 1, 0], [0, -1, 0], [0, 0, 1], [0, 0, -1]] {
                let r = [q[0] as i64 + d[0], q[1] as i64 + d[1], q[2] as i64 + d[2]];
                if !w.inside(r[0], r[1], r[2]) { continue }
                let r = r.map(|v| v as usize);
                if own.contains(&r) || support.iter().any(|s| s.0 == r) { continue }
                let c = w.get(r[0], r[1], r[2]);
                let m = if c.substance != NONE { c.solid_mass().0 } else { 0 };
                support.push((r, c.substance, m));
            }
        }
        support.sort_unstable();
        Asleep { map, support, leans: Vec::new() }
    }

    /// Whether what holds it changed (see [`Asleep`]).
    fn shaken(&self, w: &World) -> bool {
        self.support.iter().any(|(r, sub, m)| {
            let c = w.get(r[0], r[1], r[2]);
            let now = if c.substance != NONE { c.solid_mass().0 } else { 0 };
            if *m > 0 { now == 0 || c.substance != *sub || now * 2 < *m } else { now > 0 }
        })
    }
}

pub struct Bodies {
    pub physics: PhysicsWorld,
    pub pieces: Vec<Piece>,
    /// Pieces that fell and settled, nothing within a cell of them changed
    /// since (see [`Settled`]): the structure check also
    /// holds these by what they came to rest on ([`crate::structure::settle_full`]).
    /// State: in the hash and checkpoints.
    pub settled: Vec<Settled>,
    /// The opaque solid cells the last structure check found nothing holds
    /// ([`crate::structure::Report::unheld`]): not ground for falling pieces,
    /// nor support or prop to [`tips_at`], as they aren't to the rule. Set
    /// by each structure check (the same tick pieces are let go); in
    /// checkpoints (UNH1) and the hash.
    pub unheld: std::collections::BTreeSet<[usize; 3]>,
    /// The cells pieces lie in that were open while one lay there (see
    /// `track_cells_lain_in`, `new_matter`).
    lain_in: std::collections::BTreeSet<[usize; 3]>,
    /// How many times a settled piece was let go a second time with nothing
    /// in its chain of support changed since it was first let go so (a run
    /// statistic: a piece the rule and Rapier disagree about would be let
    /// go again and again; tests expect 0).
    pub rereleased: u64,
    /// Settled pieces let go once with nothing round them changed (cells,
    /// sorted): a second time is a loop.
    suspects: Vec<Vec<[usize; 3]>>,
    /// How many times a piece was held by a prop beside it within
    /// friction (a run statistic, for tests).
    pub propped: u64,
    /// Times a settled record held a piece the plain check didn't
    /// (`structure::Report::record_only`): asserted 0 in tests.
    pub record_only: u64,
    /// Ticks a sleeping piece woke (and Rapier's world was built again):
    /// a run statistic.
    pub wakes: u64,
    /// The pieces or Rapier's ground changed: a piece let go (`detach`),
    /// settled into the grid, left the box, fell asleep (`rebody`), or was
    /// restored asleep; a checkpoint imported; the cells the structure check
    /// leaves unheld changed; or solid matter put or taken away by
    /// `Sim::place`. At the step, a piece waking sets it too, and so does a
    /// grid cell near a piece in flight going into or out of the ground by
    /// itself (burning away, crushing; see `ground_moved`). Rapier's world
    /// is then built again from the pieces as they are before the next
    /// physics step (`rebuild_physics`).
    pub dirty: bool,
    /// Times Rapier's world was built again (a run statistic).
    pub rebuilds: u64,
    /// The grid cells in Rapier's ground as last built (in the box).
    ground_cells: std::collections::HashSet<[i32; 3]>,
    /// Steps Rapier's world was built again because grid cells near a
    /// piece in flight went into or out of the ground by themselves
    /// (burning away, crushing): a run statistic.
    pub ground_changes: u64,
    /// Cells sleeping pieces mustn't exchange with this tick: those in a
    /// coarse brick on the dense levels, until it is refined (set by the
    /// caller before `step`).
    pub no_exchange: std::collections::BTreeSet<[usize; 3]>,
    /// Sleeping piece cells (piece id, cell) that stood in the grid for this
    /// tick's radiation ([`Bodies::occupy`]): they radiate for themselves,
    /// so what they trade with their cell's gas is convection alone.
    /// Written by `vacate`, emptied when `step` has used it.
    pub radiated: std::collections::BTreeSet<(u64, u32)>,
    /// Pieces that settled with cells past the box's sides, their centre of
    /// mass inside, put back in (a run statistic), and the largest shift,
    /// in cells.
    pub clamps: u64,
    pub max_clamp: u64,
    /// Pieces booked as leaving the box (a run statistic).
    pub left: u64,
    /// Pieces put in the nearest free cells after waiting `MAX_WAITS` steps
    /// for a piece in flight over their place to move (a run statistic; a
    /// backstop, which tests expect never to fire). One the backstop finds
    /// no room for sleeps where it lies and isn't counted here.
    pub forced: u64,
    /// Test only: cells counted as taken by a piece in flight when a piece
    /// settles, as if another piece's centre lay in them. Reaching the
    /// wait and the backstop otherwise needs two pieces' centres in one
    /// cell, which play all but never gives (solid matter can't be put
    /// where a piece lies: `Sim::place`).
    #[doc(hidden)]
    pub taken_for_test: std::collections::BTreeSet<[i64; 3]>,
    /// Cells of settling pieces put somewhere other than their own rounded
    /// place (past cells taken, or a lone cell let down onto what's under
    /// it), and the largest such shift, in cells (run statistics).
    pub displaced: u64,
    pub max_displace: u64,
    /// Pieces squared up on settling (run statistics; see `max_snap`).
    pub snaps: u64,
    /// Pieces fallen asleep, and squared into the grid because they or
    /// what they touch got hot (run statistics).
    pub slept: u64,
    pub heat_snaps: u64,
    /// Pieces at rest that couldn't go into the grid, asleep instead; and
    /// tries to square up a hot sleeping piece that couldn't fit (run
    /// statistics: the second must stay 0, or a piece that should burn
    /// can't).
    pub unfit_slept: u64,
    /// Pieces asleep as bodies because squaring them up into the grid
    /// would move some point of them more than half a cell along an axis
    /// (`MAX_SQUARE_MOVE_UM`), and the most any settling piece's would
    /// have, µm (run statistics).
    pub far_slept: u64,
    /// Pieces lifted out of the ground as they fell asleep (`lift_to_rest`;
    /// a run statistic).
    pub lifted: u64,
    pub max_square_move_um: u64,
    /// Pieces fallen asleep held by leaning only, within friction (#42 (1)).
    pub slept_leaning: u64,
    /// Pieces refused the grid that way but not held where they lay at that
    /// moment: given back to the solver instead of put to sleep.
    pub far_unheld: u64,
    /// Pieces that would have slipped down 1 cm into solid matter, and
    /// stayed instead (a run statistic).
    pub stayed: u64,
    /// Pieces turned about what they stand on, leaning past friction with
    /// no other way to move (a run statistic).
    pub tipped_on_foot: u64,
    /// Pieces fallen asleep with their collider more than 1 mm into the
    /// ground (the grid's opaque cells, not `unheld`), and the most any
    /// was, µm (run statistics; exact separating axes). Debug builds
    /// check none is more than 10 mm in (the lead's ruling, 13 Dec): the
    /// solver presses a wedged or jammed piece 1–8 mm into walls (a
    /// known gap, logged).
    pub slept_in_ground: u64,
    /// Settled pieces let go again with nothing round them changed, put
    /// back asleep where they lay as bodies (`RestPose`; a run statistic).
    pub restored: u64,
    /// The cells of the batch being let go (`detach_batch`); empty between.
    pub detaching: std::collections::BTreeSet<[usize; 3]>,
    /// For the restored: the most ticks one spent squared in the grid
    /// before (from its settling to its release), the most it was turned
    /// off square where it lay (rad), and when each settled (run
    /// statistics, not state).
    pub restore_delay_max: u64,
    pub restore_turn_max: f32,
    pub settled_at: std::collections::BTreeMap<Vec<[usize; 3]>, u64>,
    pub max_sleep_depth_um: u64,
    /// The deepest a piece's collider was in another piece's as it fell
    /// asleep, µm (exact separating axes; a run statistic).
    pub max_sleep_pair_um: u64,
    /// Pieces of a batch squaring up together that couldn't fit around
    /// the cells an earlier one of the batch took inside them: back to the
    /// solver awake, pushed out of those cells (#54; a run statistic).
    pub batch_woken: u64,
    /// The grid cells pieces settling this step have taken so far (empty
    /// between steps; not state): what a later piece of the same batch
    /// mustn't be left asleep inside (see `unfit_or_wake`).
    batch_cells: std::collections::BTreeSet<[usize; 3]>,
    /// Pieces of this step's batch sent back to the solver awake (ids;
    /// empty between steps).
    batch_wake: Vec<u64>,
    /// Sleeping pieces woken because one they leant on woke or went (see
    /// [`Asleep`]'s `leans`; a run statistic).
    pub chain_wakes: u64,
    /// Piece-ticks a light piece dominated a heavy one resting on it (a
    /// run statistic).
    pub dominant: u64,
    /// Moving pieces moved back out of the ground or a sleeper after a tick's physics,
    /// and the deepest one was, µm (run statistics).
    pub pushed_out: u64,
    pub max_push_um: u64,
    /// Pieces that reached `push_cap` (a run statistic), and the cap itself
    /// (`PUSH_CAP`; lower only in tests).
    pub push_capped: u64,
    /// Pieces moved out of one they lay in (`part`), and those that had that done as often as
    /// may be and sleep in it all the same (run statistics).
    pub parted: u64,
    pub part_capped: u64,
    /// Cells of grass and fallen leaves pushed out of a hot piece's place (a run statistic),
    /// and whether that has just been done for the piece settling now.
    pub litter_moved: u64,
    cleared: bool,
    #[doc(hidden)]
    pub push_cap: u32,
    /// Water displaced by settling pieces into the open cells round them,
    /// µg (a run statistic).
    pub water_displaced: i64,
    /// Air the displaced water squeezed out of the cells it went into,
    /// moved on, µg (a run statistic).
    pub gas_displaced: i64,
    pub heat_snap_failed: u64,
    /// Hot leaves or grass with no room as one block that came apart instead.
    pub came_apart: u64,
    /// Times a big one shed some of its cells (`shed`), and while one does, the rest of it
    /// and where those shed go.
    pub sheds: u64,
    /// What raising pieces took that their motion didn't pay for, µJ, less what lowering them
    /// gave: out of what they lie too deep in, by the solver, `push_out` or `lift_to_rest`, and
    /// by the rule's turns and slips.
    pub raised: i64,
    /// Solver steps after which a piece's speed was scaled down (`solver_step`).
    pub unpaid: u64,
    /// Leaves of one that fell by themselves (`no_place`).
    pub fell_off: u64,
    shedding: Option<(u64, Vec<[i64; 3]>)>,
    /// Hot sleeping pieces squared up into the grid two cells from where
    /// they lay, there being no room within one (a run statistic; the
    /// exception, in fires only).
    ///
    /// Known gap (8 Dec 2026): a sleeping piece doesn't burn as a body; it
    /// goes into the grid to burn, two cells away if it must, and squared
    /// to the nearest quarter turn: a plank leaning 38° stands up straight
    /// as it catches (a visible jump; store 1b42fae,
    /// videos/rust-core/leaning-plank_heat-snap_before-burn-in-body.mp4).
    /// Next, straight after gap B: burning in the body (its cells'
    /// chemistry run in place, the grid cells it lies in as the gas it
    /// burns in), which removes this and the squaring up on heat.
    pub heat_reach2: u64,
    /// Pieces that fell asleep while the balance rule, on their real pose,
    /// doesn't hold them (`rule_holds`): their `MAX_TIPS` edge turns spent,
    /// or nothing to turn about. Asserted 0 in tests.
    pub slept_unheld: u64,
    /// Cells of pieces that left the box, by substance (for tests' counts
    /// of matter: grid, asleep, in flight and left).
    pub left_cells: std::collections::BTreeMap<u8, u64>,
    /// When set, the bonds that broke in the last tick or two, as (tick, cell):
    /// a probe for listeners (fv-sound), like `Sim::flames`. Not part of the
    /// state: no hash, checkpoint or step reads it.
    pub broken: Option<Vec<(u64, [usize; 3])>>,
    /// The next piece's place in the order pieces are let go.
    next_id: u64,
    /// The largest turn a settling piece was squared up by (rad).
    pub max_snap: f32,
    /// How many times a piece at rest was turned about its support edge
    /// (a run statistic: see [`TIP_STEP`]).
    pub tipped: u64,
    /// The ground the pieces collide with: solid cells near them.
    ground: Option<ColliderHandle>,
}

impl Default for Bodies { fn default() -> Self { Self::new() } }

impl Bodies {
    pub fn new() -> Bodies {
        let mut physics = PhysicsWorld::new();
        physics.gravity = Vector::new(0.0, 0.0, -G);
        physics.integration_parameters.dt = 0.05 / SUBSTEPS as f32; physics.integration_parameters.max_ccd_substeps = CCD_SUBSTEPS;
        Bodies { physics, pieces: Vec::new(), ground: None, settled: Vec::new(), unheld: Default::default(), lain_in: Default::default(), rereleased: 0, suspects: Vec::new(), propped: 0, record_only: 0, wakes: 0, dirty: false, rebuilds: 0, ground_cells: Default::default(), ground_changes: 0, no_exchange: Default::default(), radiated: Default::default(), clamps: 0, max_clamp: 0, left: 0, forced: 0, taken_for_test: Default::default(), displaced: 0, max_displace: 0, snaps: 0, slept: 0, heat_snaps: 0, unfit_slept: 0, lifted: 0, far_slept: 0, max_square_move_um: 0, slept_leaning: 0, far_unheld: 0, stayed: 0, tipped_on_foot: 0, slept_in_ground: 0, max_sleep_depth_um: 0, max_sleep_pair_um: 0, batch_woken: 0, batch_cells: Default::default(), batch_wake: Vec::new(), chain_wakes: 0, dominant: 0, pushed_out: 0, max_push_um: 0, push_capped: 0, parted: 0, part_capped: 0, litter_moved: 0, cleared: false, push_cap: PUSH_CAP, restored: 0, detaching: Default::default(), restore_delay_max: 0, restore_turn_max: 0.0, settled_at: Default::default(), water_displaced: 0, gas_displaced: 0, heat_snap_failed: 0, came_apart: 0, sheds: 0, fell_off: 0, raised: 0, unpaid: 0, shedding: None, heat_reach2: 0, slept_unheld: 0, left_cells: Default::default(), broken: None, next_id: 0, max_snap: 0.0, tipped: 0 }
    }

    /// The cells pieces lie in, falling or asleep (each cell's centre, on
    /// the grid).
    pub fn occupied(&self, w: &World) -> std::collections::BTreeSet<[usize; 3]> {
        self.pieces.iter().flat_map(|p| cells_at(w, self.physics.bodies[p.handle].position(), &p.cells).into_iter().map(|c| c.0)).collect()
    }

    /// Whether any piece's colliders reach into cell `q`: its box, less
    /// half a millimetre each side (a piece resting on a cell, or flush
    /// beside one, touches it without reaching in). Solid matter can't be
    /// put there (`Sim::place`): a piece offset from the grid or leaning
    /// lies partly in cells its centres aren't in, and the ground there
    /// would be inside it.
    pub fn reaches(&self, q: [usize; 3]) -> bool {
        let half = CELL_M / 2.0 - 0.0005;
        let cell = rapier3d::parry::shape::Cuboid::new(Vector::new(half, half, half));
        let at = Pose::from_translation(Vector::new((q[0] as f32 + 0.5) * CELL_M, (q[1] as f32 + 0.5) * CELL_M, (q[2] as f32 + 0.5) * CELL_M));
        self.pieces.iter().any(|p| {
            let b = &self.physics.bodies[p.handle];
            b.colliders().iter().any(|&ch| {
                let c = &self.physics.colliders[ch];
                let pose = *b.position() * c.position_wrt_parent().copied().unwrap_or(Pose::IDENTITY);
                rapier3d::parry::query::intersection_test(&pose, c.shape(), &at, &cell).map_or(true, |i| i.intersecting)
            })
        })
    }

    /// The deepest any sleeping piece's collider is now in anything: the
    /// ground (as [`Self::depth_in_solid_mm`]) or another piece's collider,
    /// µm, with what it is (for the 10 mm bound's check in tests, #54).
    #[doc(hidden)]
    pub fn deepest_asleep_um(&self, w: &World) -> (u64, String) {
        let boxes: Vec<Vec<[crate::support::P3; 8]>> = self.pieces.iter().map(|p| piece_boxes(self.physics.bodies[p.handle].position(), &p.cells, false)).collect();
        let mut worst = (0u64, String::new());
        for (i, p) in self.pieces.iter().enumerate().filter(|(_, p)| p.asleep.is_some()) {
            let pose = self.physics.bodies[p.handle].position();
            let what = |q: &Piece| { let mut s: Vec<u8> = q.cells.iter().map(|c| c.1.substance).collect(); s.sort(); s.dedup(); format!("piece {} ({} cells, substances {:?})", q.id, q.cells.len(), s) };
            let g = self.depth_in_ground(w, pose, &p.cells, false).um().round() as u64;
            if g > worst.0 { worst = (g, format!("{} into the ground at {:?}", what(p), pose.translation)) }
            for (j, o) in self.pieces.iter().enumerate() {
                if j == i { continue }
                let d = depth_among(&boxes[i], &boxes[j]).um().round() as u64;
                if d > worst.0 { worst = (d, format!("{} into {}{}", what(p), what(o), if o.asleep.is_some() { " asleep" } else { " moving" })) }
            }
        }
        worst
    }

    /// How deep piece `i`'s collider reaches into the ground (the grid's
    /// opaque cells, not `unheld` nor matter new in a cell a piece lies in:
    /// Rapier's ground), at the most, mm (exact separating axes); `cells`: its cells' own boxes
    /// instead. For tests.
    #[doc(hidden)]
    pub fn depth_in_solid_mm(&self, w: &World, i: usize, cells: bool) -> f64 { let p = &self.pieces[i]; self.depth_in_ground(w, self.physics.bodies[p.handle].position(), &p.cells, cells).um() / 1000.0 }

    /// What a piece at `pose` treats as ground, and so the one rule every
    /// depth check uses (bug 145): the grid's opaque cells, not `unheld`,
    /// nor matter new in a cell a piece lies in ([`Self::new_matter`], and
    /// this piece's own, for one taken out of `pieces` while it moves), as
    /// Rapier's ground leaves them out (`rebuild_ground`). (Until 1 Jan 2027
    /// the falling-asleep checks and the soak's counted new matter as
    /// ground: a plank woken in a save with stone put in its cells "fell
    /// asleep 85 mm into the ground", lying 0.2 mm on what it rests on.)
    pub(crate) fn ground_skip(&self, w: &World, pose: &Pose, cells: &[([i32; 3], Cell)]) -> std::collections::BTreeSet<[usize; 3]> {
        ground_skip(w, &self.unheld, &self.lain_in, self.new_matter(w), pose, cells)
    }

    /// How deep a piece at `pose` reaches into what it treats as ground
    /// ([`Self::ground_skip`]); `with_cells`: its cells' own boxes instead.
    pub(crate) fn depth_in_ground(&self, w: &World, pose: &Pose, cells: &[([i32; 3], Cell)], with_cells: bool) -> crate::support::Depth {
        depth_in_solid(w, &self.ground_skip(w, pose, cells), pose, cells, with_cells)
    }

    /// The first sleeping piece more than [`SLEEP_MAX_UM`] into what it
    /// treats as ground, and how deep, mm: one a checkpoint must not hold.
    pub fn buried_asleep(&self, w: &World) -> Option<(u64, f64)> {
        self.pieces.iter().filter(|p| p.asleep.is_some()).map(|p| (p.id, self.depth_in_ground(w, self.physics.bodies[p.handle].position(), &p.cells, false))).find(|(_, d)| d.over_um(SLEEP_MAX_UM)).map(|(id, d)| (id, d.um() / 1000.0))
    }

    /// Puts sleeping pieces' cells into the grid for one radiation phase
    /// (bug 88): light then stops at a lying stone or log, it takes the
    /// light in and radiates from its own faces at its own temperature, as
    /// a cell of the grid does. Call [`Bodies::vacate`] straight after.
    ///
    /// A grid cell stands for a piece cell where the cell's centre lies in
    /// it (`Asleep.map`), or, failing that, where sleepers fill at least
    /// half of it (`World::lying`: its main piece cell stands there). The
    /// first in piece order wins a cell two would take. Ground a piece
    /// sank into stays itself (an opaque cell already stops light). The
    /// grid's own cell is kept aside, hidden from light both ways, and its
    /// energy stays in it (the lead's ruling, 31 Dec, point 8).
    pub fn occupy(&self, w: &mut World, chosen: Vec<Occupied>) -> Vec<Occupied> {
        // (Chosen by `occupants` at the start of the tick: the grid's own
        // cells as they are now are kept aside.)
        let mut out = chosen;
        for o in out.iter_mut() { o.own = w.cells[o.i] }
        for o in &out { w.cells[o.i] = self.pieces[o.piece].cells[o.cell].1 }
        w.wake_for_radiation(out.iter().map(|o| o.i));
        out
    }

    /// The cells [`Bodies::occupy`] puts in the grid (chosen at the start of
    /// a tick, once its commands are in: `Sim::stand_ins`), without putting
    /// them there (so also for a radiation done elsewhere: `World::radiate_as`).
    pub fn occupants(&self, w: &World) -> Vec<Occupied> {
        let mut out: Vec<Occupied> = Vec::new();
        if w.lying.is_empty() { return out }
        let mut taken = std::collections::BTreeSet::new();
        let mut take = |out: &mut Vec<Occupied>, g: [usize; 3], piece: usize, cell: usize| {
            let Some(i) = w.try_idx(g[0], g[1], g[2]) else { return };
            if w.cells[i].opaque(&w.subs) || !taken.insert(i) { return }
            out.push(Occupied { i, at: g, piece, cell, own: w.cells[i], was: self.pieces[piece].cells[cell].1 });
        };
        for (pi, p) in self.pieces.iter().enumerate() {
            let Some(a) = p.asleep.as_ref() else { continue };
            for (k, g) in a.map.iter().enumerate().take(p.cells.len()) { take(&mut out, *g, pi, k) }
        }
        for (g, l) in &w.lying {
            if (l.share as u32) * 2 < 1024 { continue }
            // (Built at the end of last tick: a piece woken or burnt smaller since is passed over.)
            let Some(pi) = self.pieces.iter().position(|p| p.id == l.piece && p.asleep.is_some() && (l.cell as usize) < p.cells.len()) else { continue };
            take(&mut out, *g, pi, l.cell as usize);
        }
        out
    }

    /// The end of [`Bodies::occupy`]: each piece cell takes back the heat
    /// radiation left in its stand-in (what it took in less what it sent
    /// out), and the grid's own cells go back.
    pub fn vacate(&mut self, w: &mut World, held: Vec<Occupied>) {
        self.radiated = held.iter().map(|o| (self.pieces[o.piece].id, o.cell as u32)).collect();
        for o in held.into_iter().rev() {
            let c = w.cells[o.i];
            self.take_back(&o, &c);
            // Its flame's light stays unsent, its heat in its gas (a flame is
            // zero between ticks).
            w.cells[o.i] = Cell { flame: Energy::ZERO, ..o.own };
        }
    }

    /// The end of a radiation done elsewhere on [`Bodies::occupants`]: each
    /// piece cell takes back its heat from `World::radiate_as`, as
    /// [`Bodies::vacate`] from the grid.
    pub fn vacate_elsewhere(&mut self, w: &mut World, held: Vec<Occupied>) {
        let settled = core::mem::take(&mut w.radiate_as);
        assert_eq!(settled.len(), held.len(), "the radiation settled each cell it was given");
        self.take_settled(held.into_iter().zip(settled.into_iter().map(|(_, c)| c)).collect());
    }

    /// Each piece cell of `settled` takes back its heat from its settled
    /// stand-in (a radiation done on other worlds: the level windows' boxes).
    pub fn take_settled(&mut self, settled: Vec<(Occupied, Cell)>) {
        self.radiated = settled.iter().map(|(o, _)| (self.pieces[o.piece].id, o.cell as u32)).collect();
        for (o, c) in &settled { self.take_back(o, c) }
    }

    fn take_back(&mut self, o: &Occupied, c: &Cell) {
        let bc = &mut self.pieces[o.piece].cells[o.cell].1;
        bc.energy += c.energy - o.was.energy;
        bc.solid_energy += c.solid_energy - o.was.solid_energy;
        bc.skin += c.skin - o.was.skin;
        bc.nuclear += c.nuclear - o.was.nuclear;
    }

    /// The deepest any sleeping piece lies in matter new in a cell it lies
    /// in, µm (what [`Self::ground_skip`] leaves out of the depth checks;
    /// 0 with none). The soak prints it, with no bar, so that matter put into
    /// a piece and never resolved would show.
    pub fn deepest_in_new_matter_um(&self, w: &World) -> u64 {
        let nm = self.new_matter(w);
        if nm.is_empty() { return 0 }
        self.pieces.iter().filter(|p| p.asleep.is_some()).map(|p| {
            let boxes = piece_boxes(self.physics.bodies[p.handle].position(), &p.cells, false);
            nm.iter().map(|q| depth_into(&boxes, [q[0] as i64, q[1] as i64, q[2] as i64])).fold(crate::support::Depth::NONE, |a, b| if b > a { b } else { a }).um().round() as u64
        }).max().unwrap_or(0)
    }

    /// How deep piece `i`'s collider reaches into the grid's opaque cells
    /// (not `unheld`; matter new in a cell a piece lies in included), at
    /// the most, mm (exact separating axes). For tests.
    #[doc(hidden)]
    pub fn depth_in_grid_mm(&self, w: &World, i: usize) -> f64 { let p = &self.pieces[i]; depth_in_solid(w, &self.unheld, self.physics.bodies[p.handle].position(), &p.cells, false).um() / 1000.0 }

    /// Rapier's world built again now (as at the start of a step after a
    /// change). For tests.
    #[doc(hidden)]
    pub fn rebuild_now(&mut self, w: &World) { self.rebuild_physics(w) }

    /// What piece `i` lies on, exactly, where it lies now: the support's
    /// hull in plan (µm, with heights), its centre of mass in plan (µm), and
    /// how far inside the hull that is (mm; negative outside). For tests and
    /// stills.
    #[doc(hidden)]
    pub fn support_of(&self, w: &World, i: usize) -> (Vec<[i64; 3]>, [i64; 2], f64) {
        let p = &self.pieces[i];
        let pose = *self.physics.bodies[p.handle].position();
        let (h, com) = exact_support(w, &self.unheld, &pose, &p.cells, &self.sleeping_boxes(Some(p.id)));
        let n = h.len();
        let margin = if n < 3 { -1.0 } else {
            (0..n).map(|k| { let (a, b) = (h[k], h[(k + 1) % n]); let cr = (b[0] - a[0]) as f64 * (com[1] - a[1]) as f64 - (b[1] - a[1]) as f64 * (com[0] - a[0]) as f64; cr / (((b[0] - a[0]) as f64).hypot((b[1] - a[1]) as f64)).max(1.0) / 1_000.0 }).fold(f64::INFINITY, f64::min)
        };
        (h, com, margin)
    }

    /// Pieces square on the grid (turned under 0.1°, off the grid under
    /// 0.5 mm) where the engine's decision (the rule, or else the statics
    /// check) and the old cell rule disagree on whether they are held: there
    /// should be none, but in the inset band (lead's ruling on #48). There,
    /// with its centre of mass within `INSET_UM` of the edge of what it
    /// rests on, the colliders, inset that far from its cells' outer faces,
    /// are what touch: the statics check on them decides, and the cell rule
    /// may say otherwise; the band is under a visible size. Exempt, so (see
    /// `square_band`). For tests.
    #[doc(hidden)]
    pub fn square_disagreements(&self, w: &World) -> Vec<u64> { self.square_compare(w).0 }

    /// The pieces [`Self::square_disagreements`] exempts: in the band, and
    /// judged differently there. For tests.
    #[doc(hidden)]
    pub fn square_band(&self, w: &World) -> Vec<u64> { self.square_compare(w).1 }

    fn square_compare(&self, w: &World) -> (Vec<u64>, Vec<u64>) {
        let resting = self.sleeping_cells();
        let (mut out, mut band) = (Vec::new(), Vec::new());
        for p in &self.pieces {
            let pose = *self.physics.bodies[p.handle].position();
            if square(&pose, &p.cells).1 > 0.1f32.to_radians() { continue }
            let t = pose.translation / CELL_M;
            if [t.x, t.y, t.z].iter().any(|v| (v - v.round()).abs() * CELL_M > 0.0005) { continue }
            let at = cells_at(w, &pose, &p.cells);
            let mut res = resting.clone();
            if let Some(a) = p.asleep.as_ref() { for q in &a.map { res.remove(q); } }
            let solid = |q: [usize; 3]| res.contains(&q) || { let c = w.get(q[0], q[1], q[2]); c.substance != NONE && c.solid_mass().0 > 0 && !self.unheld.contains(&q) };
            let own: Vec<[usize; 3]> = at.iter().map(|c| c.0).collect();
            let rests = own.iter().any(|q| q[2] > 0 && !own.contains(&[q[0], q[1], q[2] - 1]) && solid([q[0], q[1], q[2] - 1]));
            let old = (rests && tips_at(w, &self.unheld, &res, &at).is_none()) || (!rests && wedged_on_pose(w, &solid, &pose, &p.cells));
            let others = self.sleeping_boxes(Some(p.id));
            let in_band = in_inset_band(w, &self.unheld, &pose, &p.cells, &others);
            let rule = holds_at(w, &self.unheld, &res, &at, &pose, &p.cells, &others) && !in_band;
            let new = rule || self.statics_holds(w, &pose, p, &[]);
            if old != new { if in_band { band.push(p.id) } else { out.push(p.id) } }
        }
        (out, band)
    }

    /// Whether piece `i`'s centre of mass is in the inset band (#48; see
    /// `in_inset_band`). For tests.
    #[doc(hidden)]
    pub fn in_band(&self, w: &World, i: usize) -> bool {
        let p = &self.pieces[i];
        in_inset_band(w, &self.unheld, self.physics.bodies[p.handle].position(), &p.cells, &self.sleeping_boxes(Some(p.id)))
    }

    /// The exact support rule for piece `i` where it lies now: whether it
    /// is held, and if not, its tip (pivot, m; axis). For tests.
    #[doc(hidden)]
    pub fn exact_rule(&self, w: &World, i: usize) -> (bool, Option<(Vector, Vector)>) {
        let p = &self.pieces[i];
        let pose = *self.physics.bodies[p.handle].position();
        let (h, com) = exact_support(w, &self.unheld, &pose, &p.cells, &self.sleeping_boxes(Some(p.id)));
        (!h.is_empty() && crate::support::past_edge(&h, com).is_none(), exact_tip(&h, com))
    }

    /// Whether piece `i`, slipped down 1 cm as the rule moves a piece with
    /// nothing under it, would have a collider in solid matter (then it
    /// stays). For tests.
    #[doc(hidden)]
    pub fn slip_would_overlap(&self, w: &World, i: usize) -> bool {
        let p = &self.pieces[i];
        let pose = *self.physics.bodies[p.handle].position();
        let resting = self.sleeping_cells();
        let solid = |q: [usize; 3]| resting.contains(&q) || { let c = w.get(q[0], q[1], q[2]); c.substance != NONE && c.solid_mass().0 > 0 && !self.unheld.contains(&q) };
        let own: Vec<[usize; 3]> = cells_at(w, &pose, &p.cells).iter().map(|c| c.0).collect();
        overlaps_solid(w, &solid, &pose, &Pose::from_parts(pose.translation - Vector::new(0.0, 0.0, 0.01), pose.rotation), &p.cells, &own)
    }

    /// Whether a piece is moving (not asleep).
    pub fn in_flight(&self) -> bool { self.pieces.iter().any(|p| p.asleep.is_none()) }

    /// Cells of the pieces in flight (the running limits' count, `levels::Limits::falling_flight`).
    pub fn cells_in_flight(&self) -> usize { self.pieces.iter().filter(|p| p.asleep.is_none()).map(|p| p.cells.len()).sum() }

    /// Kinetic energy of everything moving, µJ.
    pub fn kinetic(&self) -> i64 { self.pieces.iter().map(|p| p.kinetic).sum() }

    /// Lift a loose group of cells out of the grid and let it move.
    pub fn detach(&mut self, w: &mut World, cells: &[[usize; 3]], tally: &mut Tally) {
        let mut sorted = cells.to_vec();
        sorted.sort_unstable();
        // A settled piece let go with nothing in its chain of support
        // changed: once, a suspect; twice, a loop (`rereleased`).
        let again = self.is_settled(&sorted);
        // Let go again with nothing round it changed since it settled: the
        // grid's check doesn't hold it squared, though the balance rule held
        // it where it lay. Back where it lay, asleep.
        let back = if again { self.settled.iter().find(|r| r.cells == sorted).and_then(|r| r.rest.clone()) } else { None };
        if let Some(rest) = back.filter(|r| self.pose_is_clear(w, r)) { self.restore_asleep_at(w, &sorted, rest, tally); return }
        let looped = again && self.suspects.contains(&sorted);
        if looped { self.rereleased += 1 }
        // Something let go changes what holds the settled pieces in its
        // chain of support and contact: they are looked at afresh (counting a
        // piece let go again first, with nothing round it changed).
        self.forget_chain(cells);
        if again && !looped { self.suspects.push(sorted) }
        let (min_x, min_y, min_z) = (cells.iter().map(|p| p[0]).min().unwrap(), cells.iter().map(|p| p[1]).min().unwrap(), cells.iter().map(|p| p[2]).min().unwrap());
        let mut parts = Vec::with_capacity(cells.len());
        let by_sub = ();
        let mut mass = 0f32;
        for p in cells {
            let c = lift_out(w, *p, tally);
            let off = [(p[0] - min_x) as i32, (p[1] - min_y) as i32, (p[2] - min_z) as i32];
            let m = (c.solid_mass().0 + c.water.0 + c.ice.0) as f32 * 1e-9;
            mass += m;
            parts.push((off, c));
        }
        // Resting on the ground (a cell of it right over an opaque ground
        // cell, not unheld), it starts `SINK` down into it: flush, Rapier
        // finds no contact between a piece's boxes and the ground's voxels
        // (nor looks again soon, its contact recycling keeping the empty pair
        // for up to 2 cm), so the piece fell freely a whole tick, 12 mm, into
        // the ground and was thrown back (#39, #45). Boxes on boxes (a piece
        // let go on another) find their contact flush: no sink.
        let own: std::collections::BTreeSet<[usize; 3]> = cells.iter().copied().collect();
        // (Not on cells being let go in the same batch, in whatever order:
        // they are pieces too, not ground; see `detach_batch`.)
        let rests = cells.iter().any(|p| p[2] > 0 && { let q = [p[0], p[1], p[2] - 1]; !own.contains(&q) && !self.detaching.contains(&q) && { let c = w.get(q[0], q[1], q[2]); c.substance != NONE && c.opaque(&w.subs) && !self.unheld.contains(&q) } });
        let origin = Vector::new(min_x as f32 * CELL_M, min_y as f32 * CELL_M, min_z as f32 * CELL_M - if rests { SINK } else { 0.0 });
        let _ = by_sub;
        let handle = self.build_body(origin, &parts);
        let start_z = self.physics.bodies[handle].center_of_mass().z;
        self.pieces.push(Piece { handle, cells: parts, mass, start_z, gravity_work: 0, kinetic: 0, still: 0, waits: 0, ready: false, id: self.next_id, tips: 0, asleep: None, heated: false, heat_blocked: false, turned_from: None, rock: None, pushes: 0, parts: 0, stays: 0 });
        self.next_id += 1;
        let _ = w;
        self.dirty = true;
    }

    /// A rigid body for a piece's cells (offsets from `origin`, m): its
    /// collider boxes, each cell's a little smaller than the cell, its
    /// outer faces `INSET` in on every side, so a piece flush with cells
    /// beside it (in the grid, cells touch face to face and edge to edge)
    /// doesn't rest on their edges, which hold nothing in the grid (a piece
    /// the shape of a hole would hang over it on its rim). Boxes, not
    /// Rapier's voxel shape: its voxel-against-voxel contact takes a piece's
    /// voxels as whole cells on the grid, so they would rest on such edges
    /// however small.
    fn build_body(&mut self, origin: Vector, parts: &[([i32; 3], Cell)]) -> RigidBodyHandle {
        let body = RigidBodyBuilder::dynamic().translation(origin).ccd_enabled(true).build();
        let handle = self.physics.bodies.insert(body);
        let mut by_sub: std::collections::BTreeMap<u8, (Vec<IVector>, f32)> = Default::default();
        for (off, c) in parts {
            let e = by_sub.entry(c.substance).or_insert((Vec::new(), 0.0));
            e.0.push(IVector::new(off[0], off[1], off[2]));
            e.1 += (c.solid_mass().0 + c.water.0 + c.ice.0) as f32 * 1e-9;
        }
        let ext = [0usize, 1, 2].map(|a| parts.iter().map(|(o, _)| o[a]).max().unwrap() as f32 + 1.0);
        let size = Vector::new(CELL_M - 2.0 * INSET / ext[0], CELL_M - 2.0 * INSET / ext[1], CELL_M);
        let shift = Vector::new(INSET, INSET, 0.0);
        for (_, (voxels, m)) in by_sub {
            let density = m / (voxels.len() as f32 * size.x * size.y * size.z);
            let boxes: Vec<(Pose, SharedShape)> = voxels.iter().map(|v| (Pose::from_translation(shift + Vector::new((v.x as f32 + 0.5) * size.x, (v.y as f32 + 0.5) * size.y, (v.z as f32 + 0.5) * size.z)), SharedShape::cuboid(size.x / 2.0, size.y / 2.0, size.z / 2.0))).collect();
            let col = ColliderBuilder::compound(boxes).density(density.max(1.0)).friction(0.7).restitution(0.1).build();
            self.physics.colliders.insert_with_parent(col, handle, &mut self.physics.bodies);
        }
        handle
    }

    /// The next piece's place in the order pieces are let go (for checkpoints).
    pub fn next_id(&self) -> u64 { self.next_id }
    pub fn set_next_id(&mut self, id: u64) { self.next_id = id }

    /// A sleeping piece as a checkpoint has it: its body rebuilt, fixed,
    /// exactly where it lay.
    #[allow(clippy::too_many_arguments)]
    pub fn restore_asleep(&mut self, t: [f32; 3], r: [f32; 4], mass: f32, start_z: f32, id: u64, gravity_work: i64, tips: u32, cells: Vec<([i32; 3], Cell)>, asleep: Asleep, heat_blocked: bool) {
        let handle = self.build_body(Vector::ZERO, &cells);
        let b = &mut self.physics.bodies[handle];
        b.set_position(Pose::from_parts(Vector::new(t[0], t[1], t[2]), Rotation::from_xyzw(r[0], r[1], r[2], r[3])), false);
        b.set_body_type(RigidBodyType::Fixed, false);
        self.pieces.push(Piece { handle, cells, mass, start_z, gravity_work, kinetic: 0, still: 0, waits: 0, ready: false, id, tips, asleep: Some(asleep), heated: false, heat_blocked, turned_from: None, rock: None, pushes: 0, parts: 0, stays: 0 });
        self.dirty = true;
        self.pieces.sort_by_key(|p| p.id);
    }

    /// Records `cells` (sorted) as a settled piece, as settling would (for
    /// tests and tools).
    pub fn record_settled(&mut self, w: &World, cells: Vec<[usize; 3]>) {
        let a = around(w, &cells);
        self.settled.retain(|r| r.cells != cells);
        self.settled.push(Settled { cells, around: a, rest: None });
    }

    /// Whether the statics check holds piece `i` where it lies, with no
    /// load on it but its weight (#42 (1)). For tests.
    #[doc(hidden)]
    pub fn statics_hold(&self, w: &World, i: usize) -> bool {
        let p = &self.pieces[i];
        self.statics_holds(w, self.physics.bodies[p.handle].position(), p, &[])
    }

    /// Whether the balance rule, on piece `i`'s real pose, holds it where
    /// it lies: it rests on something (solid below one of its cells, or a
    /// sleeping piece) and doesn't tip (see `tips_at`).
    pub fn rule_holds(&self, w: &World, i: usize) -> bool {
        let p = &self.pieces[i];
        let pose = self.physics.bodies[p.handle].position();
        let at = cells_at(w, pose, &p.cells);
        let mut resting = self.sleeping_cells();
        if let Some(a) = p.asleep.as_ref() { for q in &a.map { resting.remove(q); } }
        holds_at(w, &self.unheld, &resting, &at, pose, &p.cells, &self.sleeping_boxes(Some(p.id)))
    }

    /// Piece `i`'s centre of mass (m) and how far it is off square (rad).
    pub fn rest_of(&self, i: usize) -> (Vector, f32) {
        let p = &self.pieces[i];
        let b = &self.physics.bodies[p.handle];
        (b.center_of_mass(), square(b.position(), &p.cells).1)
    }

    /// The cells sleeping pieces lie in (see [`Asleep`]).
    /// Sleeping pieces as boxes: their poses and cells, less piece `but`
    /// (by id), for what a piece lies on ([`exact_support`]).
    fn sleeping_boxes(&self, but: Option<u64>) -> Vec<(Pose, Vec<[i32; 3]>)> {
        self.pieces.iter().filter(|p| p.asleep.is_some() && Some(p.id) != but).map(|p| (*self.physics.bodies[p.handle].position(), p.cells.iter().map(|c| c.0).collect())).collect()
    }

    /// The first cell of a piece, moving or asleep, holding an impossible
    /// amount ([`crate::world::impossible`], the test grid cells get): its
    /// piece's id and its offset in the piece, and the cell.
    pub fn first_impossible(&self, subs: &[crate::substance::Substance]) -> Option<(u64, [i32; 3], Cell)> {
        self.first_where(|c| crate::world::impossible(c, subs) || crate::world::wrong_phase(c, subs))
    }

    /// [`Bodies::first_impossible`], but for ice a hot thing beside it may warm
    /// for a tick ([`World::wrong_phase_at`], where each cell lies).
    pub fn first_impossible_in(&self, w: &World) -> Option<(u64, [i32; 3], Cell)> {
        let bad = |c: &Cell| crate::world::impossible(c, &w.subs) || crate::world::wrong_phase(c, &w.subs);
        self.pieces.iter().find_map(|p| {
            if !p.cells.iter().any(|(_, c)| bad(c)) { return None }
            let at = cells_at(w, self.physics.bodies[p.handle].position(), &p.cells);
            p.cells.iter().zip(at).find(|((_, c), (q, _))| crate::world::impossible(c, &w.subs) || w.wrong_phase_at(*q, c)).map(|((o, c), _)| (p.id, *o, *c))
        })
    }

    /// The first cell of a piece that is `bad`, as [`Bodies::first_impossible`].
    pub fn first_where(&self, bad: impl Fn(&Cell) -> bool) -> Option<(u64, [i32; 3], Cell)> {
        self.pieces.iter().find_map(|p| p.cells.iter().find(|(_, c)| bad(c)).map(|(o, c)| (p.id, *o, *c)))
    }

    /// The sleeping pieces other than `id` that a piece lying in `map` may
    /// rest or lean on (see [`Asleep`]'s `leans`): a cell of theirs within
    /// a cell of one of `map`'s (edges and corners too: pieces lie turned,
    /// and `map` is by cell centres), level with it or below. Sorted.
    fn leans_of(&self, id: u64, map: &[[usize; 3]]) -> Vec<u64> {
        let mut out: Vec<u64> = self.pieces.iter().filter(|o| o.id != id).filter_map(|o| o.asleep.as_ref().map(|a| (o.id, a))).filter(|(_, a)| a.map.iter().any(|q| map.iter().any(|r| q[2] <= r[2] && (0..3).all(|k| (q[k] as i64 - r[k] as i64).abs() <= 1)))).map(|(oid, _)| oid).collect();
        out.sort_unstable();
        out
    }

    pub fn sleeping_cells(&self) -> std::collections::BTreeSet<[usize; 3]> { self.pieces.iter().filter_map(|p| p.asleep.as_ref()).flat_map(|a| a.map.iter().copied()).collect() }

    /// Counts a piece falling asleep in the ground (see `slept_in_ground`).
    fn note_sleep_depth(&mut self, w: &World, pose: &Pose, cells: &[([i32; 3], Cell)]) {
        let d = self.depth_in_ground(w, pose, cells, false);
        debug_assert!(!d.over_um(SLEEP_MAX_UM), "a piece falls asleep {:.1} mm into the ground", d.um() / 1000.0);
        if d.over_um(1000) { self.slept_in_ground += 1 }
        self.max_sleep_depth_um = self.max_sleep_depth_um.max(d.um().round() as u64);
        let me = piece_boxes(pose, cells, false);
        let others: Vec<Vec<[crate::support::P3; 8]>> = self.pieces.iter().map(|o| piece_boxes(self.physics.bodies[o.handle].position(), &o.cells, false)).collect();
        let pd = others.iter().filter(|o| o.as_slice() != me.as_slice()).map(|o| depth_among(&me, o)).fold(crate::support::Depth::NONE, |a, b| if b > a { b } else { a });
        self.max_sleep_pair_um = self.max_sleep_pair_um.max(pd.um().round() as u64);
    }

    /// A heap of burning leaves with no room for all of it sheds `some` of its cells, which go
    /// into the grid one by one, each where `come_apart` found. The rest sleeps where it lay, to
    /// shed more `APART_EVERY` ticks on; held or not till then, since it falls once none of it
    /// has a place (`settle`). (Gap, 27 Dec 2026, WO24: should its fire go out before then, nothing
    /// makes it try, and what is left lies there held or not.) Returns those shed if they had no
    /// room.
    fn shed(&mut self, w: &mut World, books: &mut Books, p: Piece, pose: &Pose, some: &std::collections::BTreeMap<usize, [i64; 3]>) -> Option<Piece> {
        let own = self.next_id;
        self.next_id += 1;
        let id = p.id;
        let (mut shed, mut rest) = self.split(p, pose, &|k| some.contains_key(&k), own);
        self.dirty = true;
        shed.heated = true;
        // (Lying there, so that none of those shed is put inside it.)
        rest.asleep = Some(Asleep::new(w, cells_at(w, pose, &rest.cells).into_iter().map(|c| c.0).collect()));
        self.lean_on(&rest, own);
        self.pieces.push(rest);
        self.shedding = Some((id, some.values().copied().collect()));
        let left = self.settle(w, books, shed);
        let i = self.pieces.iter().position(|o| o.id == id).expect("the rest of the heap");
        let mut rest = self.pieces.remove(i);
        rest.asleep = None;
        let rest = self.sleep_where_it_lies(w, books, rest, pose);
        self.shedding = None;
        self.pieces.push(rest);
        self.sheds += 1;
        left
    }

    /// `p`, lying at `pose`, as two: its cells that are `out`, with the id `own`, and the rest,
    /// with its own. What gravity has done and its motion are shared by mass; each cell keeps its
    /// heat. Neither is in `pieces`, nor asleep.
    fn split(&mut self, p: Piece, pose: &Pose, out: &dyn Fn(usize) -> bool, own: u64) -> (Piece, Piece) {
        let kg = |c: &[([i32; 3], Cell)]| c.iter().map(|(_, c)| (c.solid_mass().0 + c.water.0 + c.ice.0) as f32 * 1e-9).sum::<f32>();
        let z = |c: &[([i32; 3], Cell)]| piece_com(pose, c)[2] as f32 * 1e-6;
        let (a, b): (Vec<_>, Vec<_>) = p.cells.iter().cloned().enumerate().partition(|(k, _)| out(*k));
        let [a, b] = [a, b].map(|v| v.into_iter().map(|c| c.1).collect::<Vec<_>>());
        let (ma, mb) = (kg(&a), kg(&b));
        let part = |v: i64| (v as f64 * ma as f64 / (ma + mb).max(f32::MIN_POSITIVE) as f64).round() as i64;
        let (ga, ka) = (part(p.gravity_work), part(p.kinetic));
        self.physics.bodies.remove(p.handle, &mut self.physics.islands, &mut self.physics.colliders, &mut self.physics.impulse_joints, &mut self.physics.multibody_joints, &mut self.physics.soft_bodies, true);
        let mut new = |cells: Vec<([i32; 3], Cell)>, mass: f32, gravity_work: i64, kinetic: i64, id: u64| {
            let handle = self.build_body(Vector::ZERO, &cells);
            self.physics.bodies[handle].set_position(*pose, false);
            let start_z = z(&cells) + (gravity_work as f64 / (mass as f64 * G as f64 * 1e6)) as f32;
            Piece { handle, cells, mass, start_z, gravity_work, kinetic, still: 0, waits: 0, ready: false, id, tips: p.tips, asleep: None, heated: false, heat_blocked: false, turned_from: None, rock: None, pushes: 0, parts: 0, stays: 0 }
        };
        (new(a, ma, ga, ka, own), new(b, mb, p.gravity_work - ga, p.kinetic - ka, p.id))
    }

    /// After some of a heap has gone from `rest`, which sleeps: what leaned only on those
    /// (`leans_of`: on cells level with its own or below) leans on `gone`, a piece awake or
    /// about to go, and so wakes.
    fn lean_on(&mut self, rest: &Piece, gone: u64) {
        let near: std::collections::BTreeSet<[usize; 3]> = rest.asleep.as_ref().map(|a| a.map.iter().copied().collect()).unwrap_or_default();
        for o in self.pieces.iter_mut().filter_map(|o| o.asleep.as_mut()) {
            if !o.leans.contains(&rest.id) || o.map.iter().any(|q| (-1..=0i64).any(|z| (-1..=1i64).any(|y| (-1..=1i64).any(|x| { let r = [q[0] as i64 + x, q[1] as i64 + y, q[2] as i64 + z]; r.iter().all(|v| *v >= 0) && near.contains(&r.map(|v| v as usize)) })))) { continue }
            for l in o.leans.iter_mut().filter(|l| **l == rest.id) { *l = gone }
        }
    }

    /// A hot heap of leaves lying at `pose` (its cells' middles `at`, in cells) with no place in
    /// the grid for any of them. Held by nothing, it goes back to the solver and falls, at the
    /// cost of one of its turns. Else, caught among branches say, up to `APART` of its lowest
    /// leaves that have nothing under them fall, each by itself, square from the cell it lies in
    /// or, if that is a branch's, from one beside it; the rest sleeps on, to lose more later.
    /// `dry`: whether a leaf could be in a cell. Back comes the heap, if any of it is left, or
    /// what to do is as for any piece (`Err`).
    fn no_place(&mut self, w: &World, books: &mut Books, mut p: Piece, pose: &Pose, at: &[[f32; 3]], dry: &dyn Fn([i64; 3]) -> bool) -> Result<Option<Piece>, Piece> {
        if p.tips < MAX_TIPS && !holds_at(w, &self.unheld, &self.sleeping_cells(), &cells_at(w, pose, &p.cells), pose, &p.cells, &self.sleeping_boxes(Some(p.id))) && !self.statics_holds(w, pose, &p, &[]) {
            (p.still, p.waits, p.heated) = (0, 0, false);
            p.tips += 1;
            self.far_unheld += 1;
            self.dirty = true;
            return Ok(Some(p));
        }
        let from: Vec<[i64; 3]> = at.iter().map(|a| a.map(|v| v.floor() as i64)).collect();
        let mut order: Vec<usize> = (0..at.len()).collect();
        order.sort_by_key(|&k| (from[k][2], p.cells[k].0));
        // (Not from where another of them lies, nor from over one.)
        let mut lie = std::collections::BTreeMap::<[i64; 3], usize>::new();
        for q in &from { *lie.entry(*q).or_default() += 1 }
        let (mut falls, mut used) = (std::collections::BTreeMap::new(), std::collections::BTreeSet::new());
        for k in order {
            if falls.len() == APART { break }
            let q = from[k];
            let start = [[0i64, 0], [-1, 0], [1, 0], [0, -1], [0, 1]].iter().map(|o| [q[0] + o[0], q[1] + o[1], q[2]]).find(|r| {
                let u = [r[0], r[1], r[2] - 1];
                let others = |c: [i64; 3]| lie.get(&c).copied().unwrap_or(0) - (c == q) as usize;
                r[2] > 0 && dry(*r) && dry(u) && !used.contains(r) && !used.contains(&u) && others(*r) == 0 && others(u) == 0
            });
            if let Some(r) = start { used.insert(r); *lie.get_mut(&q).expect("counted") -= 1; falls.insert(k, r); }
        }
        if falls.is_empty() { return Err(p) }
        // (A leaf by itself, let go and back as it was, gets only so many turns.)
        let tips = if p.cells.len() == 1 { p.tips + 1 } else { 0 };
        if tips > MAX_TIPS { return Err(p) }
        let (all, id) = (falls.len() == p.cells.len(), p.id);
        let first = self.next_id;
        self.next_id += 1;
        let starts: std::collections::BTreeMap<[i32; 3], [i64; 3]> = falls.iter().map(|(&k, &r)| (p.cells[k].0, r)).collect();
        let (mut out, rest) = if all { p.id = first; (p, None) } else { let (a, b) = self.split(p, pose, &|k| falls.contains_key(&k), first); (a, Some(b)) };
        self.dirty = true;
        // Each by itself, its box square in its cell.
        loop {
            let (one, left) = if out.cells.len() > 1 { let own = self.next_id; self.next_id += 1; let (a, b) = self.split(out, pose, &|k| k == 0, own); (a, Some(b)) } else { (out, None) };
            let r = starts[&one.cells[0].0];
            let cells = vec![([0; 3], one.cells[0].1)];
            self.physics.bodies.remove(one.handle, &mut self.physics.islands, &mut self.physics.colliders, &mut self.physics.impulse_joints, &mut self.physics.multibody_joints, &mut self.physics.soft_bodies, true);
            let handle = self.build_body(Vector::ZERO, &cells);
            self.physics.bodies[handle].set_position(Pose::from_parts(Vector::new(r[0] as f32 * CELL_M, r[1] as f32 * CELL_M, r[2] as f32 * CELL_M), Rotation::IDENTITY), true);
            self.pieces.push(Piece { handle, cells, tips, heated: false, ..one });
            self.fell_off += 1;
            match left { Some(l) => out = l, None => break }
        }
        let Some(mut rest) = rest else {
            // (What leaned on it leans on nothing now that sleeps.)
            debug_assert!(self.pieces.iter().all(|o| o.id != id));
            return Ok(None);
        };
        rest.heated = false;
        let rest = self.sleep_where_it_lies(w, books, rest, pose);
        self.lean_on(&rest, first);
        Ok(Some(rest))
    }

    /// A piece at rest that can't go into the grid within a cell of where
    /// it lies (crowded rubble): asleep where it lies, like a leaning piece
    /// (see [`Asleep`]). One squared up because it got hot that can't fit
    /// stays asleep and goes on exchanging heat; it tries again only once
    /// what holds it changes (`heat_blocked`).
    fn sleep_unfit(&mut self, w: &World, books: &mut Books, p: Piece, pose: &Pose) -> Piece {
        if p.heated {
            self.heat_snap_failed += 1;
        } else {
            self.unfit_slept += 1;
        }
        self.sleep_where_it_lies(w, books, p, pose)
    }

    /// [`Self::sleep_unfit`], unless the piece lies more than `PUSH_UM`
    /// into cells an earlier piece of this step's batch took (#54: two hot
    /// posts asleep crossed, squared up in one batch: the first went into
    /// the grid inside the second, which then couldn't fit and fell asleep
    /// 91.8 mm into it). Then it goes back to the solver awake, pushed out
    /// of those cells (`batch_wake`); it never sleeps inside them.
    fn unfit_or_wake(&mut self, w: &World, books: &mut Books, p: Piece, pose: &Pose) -> Piece {
        if self.in_batch_cells(w, pose, &p.cells) { return self.batch_wake(p) }
        self.sleep_unfit(w, books, p, pose)
    }

    /// Whether a piece lying at `pose` is more than `PUSH_UM` into cells
    /// pieces settling this step took (exactly; as `depth_in_solid`, over
    /// those cells only): more than `lift_to_rest` lifts a piece falling
    /// asleep out of.
    fn in_batch_cells(&self, w: &World, pose: &Pose, cells: &[([i32; 3], Cell)]) -> bool {
        if self.batch_cells.is_empty() { return false }
        let s = (CELL_M as f64 * 1e6).round() as i64;
        piece_boxes(pose, cells, false).iter().any(|b| {
            let lo: [i64; 3] = core::array::from_fn(|i| b.iter().map(|q| q[i]).min().unwrap().div_euclid(s));
            let hi: [i64; 3] = core::array::from_fn(|i| b.iter().map(|q| q[i]).max().unwrap().div_euclid(s));
            self.batch_cells.iter().any(|q| (0..3).all(|a| (lo[a]..=hi[a]).contains(&(q[a] as i64))) && {
                let c = w.get(q[0], q[1], q[2]);
                c.substance != NONE && c.opaque(&w.subs) && !self.unheld.contains(q) && depth_into(&[*b], q.map(|v| v as i64)).over_um(PUSH_UM as u64)
            })
        })
    }

    /// A piece of this step's batch that couldn't fit around the cells an
    /// earlier one took inside it: back to the solver awake, from where it
    /// lies (its body is already dynamic, still). Once the batch is done
    /// those cells are Rapier's ground, not new matter in a cell it lies
    /// in, and it is pushed out of them (see `step`).
    fn batch_wake(&mut self, mut p: Piece) -> Piece {
        p.still = 0;
        p.waits = 0;
        p.heated = false;
        p.rock = None;
        p.turned_from = None;
        (p.pushes, p.parts, p.stays) = (0, 0, 0);
        self.batch_woken += 1;
        self.batch_wake.push(p.id);
        p
    }

    /// A piece about to fall asleep, lifted out of the ground to rest on it
    /// (`lift_to_rest`), its gravity work booked again; where it lies now.
    fn rest_on_top(&mut self, w: &World, books: &mut Books, p: &mut Piece, pose: Pose) -> Pose {
        let mut skip = self.new_matter(w);
        skip.extend(self.unheld.iter().copied());
        let sleepers: Vec<Vec<[crate::support::P3; 8]>> = self.pieces.iter().filter(|o| o.asleep.is_some() && o.id != p.id).map(|o| piece_boxes(self.physics.bodies[o.handle].position(), &o.cells, false)).collect();
        let Some(up) = lift_to_rest(w, &skip, &pose, &p.cells, &sleepers.iter().collect::<Vec<_>>()) else { return pose };
        let b = &mut self.physics.bodies[p.handle];
        b.set_position(up, true);
        let z = b.center_of_mass().z;
        self.raised += p.gravity_work - gravity_to(p, z);
        rebook_gravity(p, z, books);
        self.lifted += 1;
        up
    }

    /// Whether a moving piece is more than PUSH_UM into a piece of `cells`
    /// lying at `pose` (`id` itself aside).
    fn pressed_by_moving(&self, pose: &Pose, cells: &[([i32; 3], Cell)], id: u64) -> bool {
        let me = piece_boxes(pose, cells, false);
        self.pieces.iter().filter(|o| o.asleep.is_none() && o.id != id).any(|o| depth_among(&me, &piece_boxes(self.physics.bodies[o.handle].position(), &o.cells, false)).over_um(PUSH_UM as u64))
    }

    /// A piece at rest that doesn't go into the grid asleep where it lies
    /// (see `Asleep`): its motion becomes heat in its cells.
    fn sleep_where_it_lies(&mut self, w: &World, books: &mut Books, mut p: Piece, pose: &Pose) -> Piece {
        let pose = &self.rest_on_top(w, books, &mut p, *pose);
        p.heat_blocked = p.heated;
        p.heated = false;
        p.waits = 0;
        let at = cells_at(w, pose, &p.cells);
        if !holds_at(w, &self.unheld, &self.sleeping_cells(), &at, pose, &p.cells, &self.sleeping_boxes(Some(p.id))) && self.shedding.is_none() { self.slept_unheld += 1 }
        let map: Vec<[usize; 3]> = at.iter().map(|c| c.0).collect();
        self.note_sleep_depth(w, pose, &p.cells);
        heat_cells(&mut p.cells, p.kinetic);
        p.kinetic = 0;
        let leans = self.leans_of(p.id, &map);
        p.asleep = Some(Asleep { leans, ..Asleep::new(w, map) });
        p.landed();
        self.rebody(&mut p);
        p
    }

    /// Rapier's world built afresh: each piece's body as it is now (pose,
    /// velocities, fixed or not), in the order pieces were let go, then the
    /// ground. Done before the physics step whenever Rapier's world changed
    /// (`dirty`) or a piece woke: so Rapier's history (its contacts and
    /// their impulses, islands, the order its arenas hand out slots) runs
    /// only from one such change to the next, and a checkpoint, taken with
    /// nothing in flight, is followed by the same rebuild in the original
    /// and the restored run. Pieces in flight lose their contacts' warm
    /// start at each such change.
    fn rebuild_physics(&mut self, w: &World) {
        // (Forces applied to a piece, which persist in Rapier until reset,
        // are kept too: a rebuild dropped them for its tick, and a piece
        // pushed along the ground lost the push, and its motion to
        // friction, on its first tick. The engine applies no force itself,
        // so a force is caller input, set again each tick, and stays out of
        // the hash and checkpoints. If the engine ever applies forces itself,
        // wind on pieces say, the force becomes state and must go into both.)
        let states: Vec<(Pose, Vector, Vector, RigidBodyType, f32, Vector, AngVector)> = self.pieces.iter().map(|p| { let b = &self.physics.bodies[p.handle]; (*b.position(), b.linvel(), b.angvel(), b.body_type(), b.gravity_scale(), b.user_force(), b.user_torque()) }).collect();
        let mut physics = PhysicsWorld::new();
        physics.gravity = Vector::new(0.0, 0.0, -G);
        physics.integration_parameters.dt = 0.05 / SUBSTEPS as f32; physics.integration_parameters.max_ccd_substeps = CCD_SUBSTEPS;
        self.physics = physics;
        self.ground = None;
        for (i, (pose, lv, av, ty, gs, f, t)) in states.into_iter().enumerate() {
            let cells = self.pieces[i].cells.clone();
            let handle = self.build_body(Vector::ZERO, &cells);
            let b = &mut self.physics.bodies[handle];
            b.set_position(pose, false);
            b.set_body_type(ty, false);
            b.set_gravity_scale(gs, false);
            if ty == RigidBodyType::Dynamic { b.set_linvel(lv, true); b.set_angvel(av, true); b.add_force(f, true); b.add_torque(t, true) }
            self.pieces[i].handle = handle;
        }
        self.rebuild_ground(w);
    }

    /// Lets go each of `pieces` (cells, as the structure check found them
    /// loose), one batch: a piece resting on cells another of them takes
    /// isn't resting on the ground (`detach`'s sink), whatever the order.
    pub fn detach_batch(&mut self, w: &mut World, pieces: &[Vec<[usize; 3]>], tally: &mut Tally) {
        self.detaching = pieces.iter().flatten().copied().collect();
        for piece in pieces { self.detach(w, piece, tally) }
        self.detaching.clear();
    }

    /// Whether a recorded resting pose is clear of every piece now: no
    /// piece's collider box more than 1 mm into the body there (exact
    /// separating axes). If one is, the piece falls as any let go does.
    fn pose_is_clear(&self, w: &World, rest: &RestPose) -> bool {
        let parts: Vec<([i32; 3], Cell)> = rest.map.iter().map(|(q, o)| (*o, *w.get(q[0], q[1], q[2]))).collect();
        let mine = piece_boxes(&rest.pose(), &parts, false);
        self.pieces.iter().all(|o| {
            let theirs = piece_boxes(self.physics.bodies[o.handle].position(), &o.cells, false);
            mine.iter().all(|a| theirs.iter().all(|b| !crate::support::depth_between(a, b).0.over_um(1000)))
        })
    }

    /// Drops the resting pose of settled records within a cell of `cells`
    /// (a piece moving, sleeping or settling there): what it lay against
    /// may have changed, so it falls if let go again, not put back.
    fn drop_rest_near(&mut self, cells: &[[usize; 3]]) {
        for r in self.settled.iter_mut().filter(|r| r.rest.is_some()) {
            if r.cells.iter().any(|q| cells.iter().any(|c| (0..3).all(|a| (q[a] as i64 - c[a] as i64).abs() <= 1))) { r.rest = None }
        }
    }

    /// `cells`, let go again unchanged since they settled from a body
    /// resting at `rest`: rebuilt there exactly (the recorded bits), asleep,
    /// each cell at its offset in the piece as it was.
    fn restore_asleep_at(&mut self, w: &mut World, cells: &[[usize; 3]], rest: RestPose, tally: &mut Tally) {
        self.forget_chain(cells);
        self.restored += 1;
        let mut parts = Vec::with_capacity(rest.map.len());
        let mut mass = 0f32;
        for (q, off) in &rest.map {
            let c = lift_out(w, *q, tally);
            mass += (c.solid_mass().0 + c.water.0 + c.ice.0) as f32 * 1e-9;
            parts.push((*off, c));
        }
        let pose = rest.pose();
        if let Some(t) = self.settled_at.get(cells) { self.restore_delay_max = self.restore_delay_max.max(w.tick - t) }
        self.restore_turn_max = self.restore_turn_max.max(square(&pose, &parts).1);
        let handle = self.build_body(Vector::ZERO, &parts);
        self.physics.bodies[handle].set_position(pose, false);
        let start_z = self.physics.bodies[handle].center_of_mass().z;
        let mut p = Piece { handle, cells: parts, mass, start_z, gravity_work: 0, kinetic: 0, still: 0, waits: 0, ready: false, id: self.next_id, tips: 0, asleep: None, heated: false, heat_blocked: false, turned_from: None, rock: None, pushes: 0, parts: 0, stays: 0 };
        self.next_id += 1;
        let at = cells_at(w, &pose, &p.cells);
        if !holds_at(w, &self.unheld, &self.sleeping_cells(), &at, &pose, &p.cells, &self.sleeping_boxes(None)) { self.slept_unheld += 1 }
        self.note_sleep_depth(w, &pose, &p.cells);
        let map: Vec<[usize; 3]> = at.iter().map(|c| c.0).collect();
        let leans = self.leans_of(p.id, &map);
        p.asleep = Some(Asleep { leans, ..Asleep::new(w, map) });
        self.rebody(&mut p);
        self.pieces.push(p);
        self.slept += 1;
        self.dirty = true;
    }

    /// A piece falling asleep gets a new body, fixed, exactly where it
    /// lies, as a checkpoint rebuilds it (`restore_asleep`): nothing of how
    /// it got there (contacts, their impulses, its island) stays with it,
    /// so a run restored from a checkpoint wakes it the same.
    fn rebody(&mut self, p: &mut Piece) {
        let pose = *self.physics.bodies[p.handle].position();
        self.physics.bodies.remove(p.handle, &mut self.physics.islands, &mut self.physics.colliders, &mut self.physics.impulse_joints, &mut self.physics.multibody_joints, &mut self.physics.soft_bodies, true);
        let handle = self.build_body(Vector::ZERO, &p.cells);
        let b = &mut self.physics.bodies[handle];
        b.set_position(pose, false);
        b.set_body_type(RigidBodyType::Fixed, false);
        p.handle = handle;
        self.dirty = true;
    }

    /// Bonds broke at `cells` in tick `tick`: forgets the settled pieces they
    /// held (`forget_chain`) and tells the `broken` probe.
    pub fn bonds_broke(&mut self, tick: u64, cells: &[[usize; 3]]) {
        self.note_broken(tick, cells);
        self.forget_chain(cells);
    }

    /// Adds to the `broken` probe, if it is on, and drops what is older than
    /// the tick before `tick`, so it never grows.
    pub fn note_broken(&mut self, tick: u64, cells: &[[usize; 3]]) {
        if let Some(b) = self.broken.as_mut() {
            b.retain(|(t, _)| *t + 1 >= tick);
            b.extend(cells.iter().map(|c| (tick, *c)));
        }
    }

    /// Forgets the settled pieces in the chain of support and contact of
    /// `cells` (a piece let go, woken or squared up, or a bond broken
    /// there): those within a cell of them, then those within a cell of
    /// those, and on. Settled pieces elsewhere keep what holds them.
    pub fn forget_chain(&mut self, cells: &[[usize; 3]]) {
        let mut front: Vec<[usize; 3]> = cells.to_vec();
        loop {
            let near = |q: &[usize; 3]| front.iter().any(|c| (0..3).all(|a| (q[a] as i64 - c[a] as i64).abs() <= 1));
            let (hit, keep): (Vec<Settled>, Vec<Settled>) = std::mem::take(&mut self.settled).into_iter().partition(|r| r.cells.iter().any(near));
            self.settled = keep;
            self.suspects.retain(|c| !c.iter().any(near));
            if hit.is_empty() { break }
            front = hit.into_iter().flat_map(|r| r.cells).collect();
        }
    }

    /// Lets go of the settled pieces something round has changed for.
    pub fn forget_changed(&mut self, w: &World) { self.settled.retain(|r| around(w, &r.cells) == r.around) }

    /// Whether `cells` (sorted) is a settled piece (see `settled`).
    pub fn is_settled(&self, cells: &[[usize; 3]]) -> bool { self.settled.iter().any(|r| r.cells == cells) }

    /// The loads on a moving piece other than its weight (#42 (1)): a
    /// force applied to it (`add_force`; the engine applies none itself),
    /// at its centre of mass; and each lean force on it. A lean force is
    /// the push of an awake piece touching it (Rapier's contact impulses
    /// over the last substep, along their normals) that has no upward part:
    /// one leaning on it from the side, or pressing down on it. A piece
    /// holding it up is not a load: what holds a piece is the support
    /// rule's, through sleeping pieces and the ground only. A lean force
    /// acts at the middle of the two pieces' exact contacts, or at the
    /// centre of mass if they are more than 1 cm apart. µN and µm.
    fn lean_loads(&self, i: usize) -> Vec<crate::statics::Load> {
        use crate::statics::Load;
        let p = &self.pieces[i];
        let b = &self.physics.bodies[p.handle];
        let um = |v: Vector| [(v.x as f64 * 1e6).round() as i64, (v.y as f64 * 1e6).round() as i64, (v.z as f64 * 1e6).round() as i64];
        let un = |v: Vector| [(v.x as f64 * 1e6).round() as i128, (v.y as f64 * 1e6).round() as i128, (v.z as f64 * 1e6).round() as i128];
        let com = um(b.center_of_mass());
        let mut out = Vec::new();
        let f = b.user_force();
        if f != Vector::ZERO { out.push(Load { at: com, force: un(f) }) }
        let dt = self.physics.integration_parameters.dt;
        let mine = piece_boxes(b.position(), &p.cells, false);
        for &c in b.colliders() {
            for pair in self.physics.narrow_phase.contact_pairs_with(c) {
                if !pair.has_any_active_contact() { continue }
                let other = if pair.collider1 == c { pair.collider2 } else { pair.collider1 };
                let Some(ob) = self.physics.colliders.get(other).and_then(|oc| oc.parent()) else { continue };
                if ob == p.handle || !self.physics.bodies[ob].is_dynamic() { continue }
                // (Pushing the two apart: on collider 2 along the normal.)
                let imp = pair.total_impulse() / dt;
                let force = if pair.collider1 == c { -imp } else { imp };
                if force.z > 0.0 || force == Vector::ZERO { continue }
                let at = match self.pieces.iter().find(|o| o.handle == ob) {
                    Some(o) => {
                        let theirs = piece_boxes(self.physics.bodies[o.handle].position(), &o.cells, false);
                        // (Only boxes within 1 cm can touch: `near_box_pairs`.)
                        let pts: Vec<crate::support::P3> = near_box_pairs(&mine, &theirs, crate::support::GAP_UM + 1_000).into_iter().flat_map(|(a, t)| crate::support::contacts(&mine[a], &theirs[t])).map(|c| c.at).collect();
                        if pts.is_empty() { com } else { core::array::from_fn(|k| (pts.iter().map(|q| q[k] as i128).sum::<i128>() / pts.len() as i128) as i64) }
                    }
                    None => com,
                };
                out.push(Load { at, force: un(force) });
            }
        }
        out
    }

    /// Whether a moving piece is pushed past what holds it: with its loads
    /// (`lean_loads`) on it, its contacts with the ground and sleeping
    /// pieces couldn't hold it (`statics_holds`). Its net force isn't zero,
    /// so it isn't coming to rest. With no loads, never.
    fn pushed_past_friction(&self, w: &World, i: usize) -> bool {
        let loads = self.lean_loads(i);
        if loads.is_empty() { return false }
        let p = &self.pieces[i];
        let pose = *self.physics.bodies[p.handle].position();
        !self.statics_holds(w, &pose, p, &loads)
    }

    /// Whether the contacts of piece `p` at `pose` with the ground (solid
    /// cells, less `unheld`) and the sleeping pieces other than it can hold
    /// it with `loads` on it too, exactly (`crate::statics`): leaning
    /// included, within friction.
    fn statics_holds(&self, w: &World, pose: &Pose, p: &Piece, loads: &[crate::statics::Load]) -> bool {
        let sleepers: Vec<(Pose, Vec<[i32; 3]>)> = self.sleeping_boxes(Some(p.id));
        let contacts = holding_contacts(w, &self.unheld, pose, &p.cells, &sleepers);
        let com = piece_com(pose, &p.cells);
        crate::statics::held(&contacts, com, (p.mass as f64 * G as f64 * 1e6).round() as i128, loads)
    }

    /// [`World::lying`] and what each sleeper touches, built again if the
    /// sleepers (ids, cell counts, poses) changed since last built: a pure
    /// function of them, so a loaded world builds the same.
    pub fn rebuild_lying(&self, w: &mut World) {
        let key: Vec<(u64, usize, [u32; 7])> = self.pieces.iter().filter(|p| p.asleep.is_some()).map(|p| {
            let pose = self.physics.bodies[p.handle].position();
            let (t, r) = (pose.translation, pose.rotation);
            (p.id, p.cells.len(), [t.x, t.y, t.z, r.x, r.y, r.z, r.w].map(f32::to_bits))
        }).collect();
        let solid = |c: &Cell| c.substance != NONE && c.solid_mass().0 > 0;
        if key == w.lying_key.0 && w.lying_key.1.iter().all(|&(g, s, m)| { let c = w.get(g[0], g[1], g[2]); c.substance == s && solid(c) == m }) { return }
        let mut seen: std::collections::BTreeMap<[usize; 3], (u8, bool)> = Default::default();
        let mut lying: std::collections::BTreeMap<[usize; 3], Lying> = Default::default();
        let mut touch: std::collections::BTreeMap<u64, Vec<(u32, [usize; 3], u8)>> = Default::default();
        for p in self.pieces.iter().filter(|p| p.asleep.is_some()) {
            let pose = *self.physics.bodies[p.handle].position();
            let mut t = Vec::new();
            for (k, (off, _)) in p.cells.iter().enumerate() {
                let mut here: std::collections::BTreeMap<[usize; 3], u8> = Default::default();
                let mut on: std::collections::BTreeMap<[usize; 3], u8> = Default::default();
                for v in samples(&pose, *off) {
                    let Some((g, up)) = grid_of(w, v) else { continue };
                    *here.entry(g).or_insert(0) += 1;
                    let c = w.get(g[0], g[1], g[2]);
                    seen.insert(g, (c.substance, solid(c)));
                    if solid(c) { *on.entry(g).or_insert(0) += 1 }
                    // The ground under it, through open air or the grass it lies in.
                    if (!solid(c) || c.permeable(&w.subs)) && g[2] > 0 && up < TOUCH_ABOVE {
                        let b = w.get(g[0], g[1], g[2] - 1);
                        seen.insert([g[0], g[1], g[2] - 1], (b.substance, solid(b)));
                        if solid(b) && !(b.permeable(&w.subs) && b.substance == c.substance) { *on.entry([g[0], g[1], g[2] - 1]).or_insert(0) += 1 }
                    }
                }
                for (g, n) in here {
                    let e = lying.entry(g).or_insert(Lying { share: 0, piece: p.id, cell: k as u32, samples: 0 });
                    e.share = (e.share + 16 * n as u16).min(1024);
                    if n > e.samples { (e.piece, e.cell, e.samples) = (p.id, k as u32, n) }
                }
                t.extend(on.into_iter().map(|(g, n)| (k as u32, g, n)));
            }
            if !t.is_empty() { touch.insert(p.id, t); }
        }
        (w.lying, w.lying_touch, w.lying_key) = (lying, touch, (key, seen.into_iter().map(|(g, (s, m))| (g, s, m)).collect()));
    }

    /// How many pieces lie in each cell (as [`Self::occupied`], counted),
    /// or None while `lain_in` is empty ([`Self::new_matter`] is then
    /// empty, whoever lies where).
    fn lying(&self, w: &World) -> Option<std::collections::HashMap<[usize; 3], u32>> {
        if self.lain_in.is_empty() { return None }
        let mut m = std::collections::HashMap::new();
        for p in &self.pieces { for (q, _) in cells_at(w, self.physics.bodies[p.handle].position(), &p.cells) { *m.entry(q).or_insert(0) += 1 } }
        Some(m)
    }

    /// A moving piece the solver (or a tip or slip) left more than
    /// `PUSH_UM` into the ground (a light piece under a heavy one at
    /// impact; #54), or more than `PIECE_PUSH_UM` into a sleeping piece
    /// (pressed in by others coming down on it, #58, or let go inside it,
    /// #46), is moved back out: by its depth (or twice it, at most
    /// `PUSH_MAX_M` a move), up first, then sideways, the first move that
    /// leaves it within `PUSH_UM` of the ground and of every sleeping piece
    /// (exact separating axes), else the least deep; up to 4 moves while
    /// each is shallower. The ground is Rapier's (not unheld cells, nor
    /// new matter in a cell a piece lies in). The move is booked as
    /// any is (gravity work, paid from its cells' heat). `lying` is
    /// [`Self::lying`], kept up here as piece `i` moves, so a loop over
    /// every piece doesn't gather every piece's cells for each.
    fn push_out(&mut self, w: &World, i: usize, lying: &mut Option<std::collections::HashMap<[usize; 3], u32>>) {
        if self.pieces[i].asleep.is_some() || self.pieces[i].pushes >= self.push_cap { return }
        // What counts as ground is Rapier's: not unheld cells, nor matter
        // new in a cell a piece lies in (`rebuild_ground`; `new_matter`).
        let mut skip: std::collections::BTreeSet<[usize; 3]> = match lying.as_ref() {
            None => Default::default(),
            Some(m) => self.lain_in.iter().copied().filter(|q| m.contains_key(q) && { let c = w.get(q[0], q[1], q[2]); c.substance != NONE && c.opaque(&w.subs) }).collect(),
        };
        skip.extend(self.unheld.iter().copied());
        let pose = *self.physics.bodies[self.pieces[i].handle].position();
        let d = depth_in_solid(w, &skip, &pose, &self.pieces[i].cells, false);
        // A move is scored by its depth in the ground and in any sleeping
        // piece, so it isn't moved into one.
        let id = self.pieces[i].id;
        // One at rest that has waited its longest for this one to move off, and sleeps or
        // settles next, counts as asleep; of two that wait so for each other the lighter
        // goes (the later, if alike). (`waits` is kept if it moves again, so at rest too.)
        let me = &self.pieces[i];
        let waited = |p: &Piece| p.waits >= MAX_WAITS && (p.still >= SETTLE_TICKS || self.physics.bodies[p.handle].is_sleeping());
        let yields = |o: &Piece| waited(o) && (!waited(me) || (o.mass, me.id) > (me.mass, o.id));
        // (Only those the moves below could bring it to: `reach` is as far as any point of
        // a piece is from its origin.)
        let reach = |p: &Piece| (0..3).map(|a| p.cells.iter().map(|(o, _)| o[a].abs() + 1).max().unwrap_or(0).pow(2) as f32).sum::<f32>().sqrt() * CELL_M;
        let far = reach(me) + 5.0 * PUSH_MAX_M;
        let near = |o: &Piece| (self.physics.bodies[o.handle].position().translation - pose.translation).length() <= far + reach(o);
        let sleepers: Vec<Vec<[crate::support::P3; 8]>> = self.pieces.iter().filter(|o| o.id != id && (o.asleep.is_some() || yields(o)) && near(o)).map(|o| piece_boxes(self.physics.bodies[o.handle].position(), &o.cells, false)).collect();
        if sleepers.is_empty() && !d.over_um(PUSH_UM as u64) { return }
        let cells = self.pieces[i].cells.clone();
        // (With its depth in the ground, `g`, already found.)
        let depth = |p: &Pose, g: crate::support::Depth| -> crate::support::Depth {
            if sleepers.is_empty() { return g }
            let me = piece_boxes(p, &cells, false);
            sleepers.iter().map(|o| depth_among(&me, o)).fold(g, |a, b| if b > a { b } else { a })
        };
        let start = depth(&pose, d);
        if !d.over_um(PUSH_UM as u64) && !start.over_um(PIECE_PUSH_UM) { return }
        let box_um = (CELL_M as f64 * 1e6).round() as i64;
        let mut best = (start, pose);
        let here = piece_com(&pose, &cells);
        for _ in 0..4 {
            if !best.0.over_um(PUSH_UM as u64) { break }
            let (d0, p0) = best;
            // By its depth, up to twice it in quarter steps, never more than
            // PUSH_MAX_M a move.
            let m = (d0.um() as f32 * 1e-6 + 0.000_5).min(PUSH_MAX_M);
            // Up first, then sideways; the first move that leaves it within
            // PUSH_UM wins (the least change to where it lies), else the
            // least deep. (Lifted further than it needs, a piece wedged
            // between a pillar and posts fell back into the same wedge for
            // ever.)
            'find: for k in [1.0f32, 1.25, 1.5, 2.0] {
                for dir in [Vector::new(0.0, 0.0, 1.0), Vector::new(1.0, 0.0, 0.0), Vector::new(-1.0, 0.0, 0.0), Vector::new(0.0, 1.0, 0.0), Vector::new(0.0, -1.0, 0.0)] {
                    let moved = Pose::from_parts(p0.translation + dir * (m * k).min(PUSH_MAX_M), p0.rotation);
                    let g = depth_in_solid(w, &skip, &moved, &cells, false);
                    // (Never out of a piece by going into the ground, nor further out of the box
                    // than it is: the ground goes on past its sides, which `g` doesn't see.)
                    if g.over_um(PUSH_UM as u64) && g > d { continue }
                    let com = piece_com(&moved, &cells);
                    if (0..2).any(|a| com[a] < here[a].min(0) || com[a] > here[a].max([w.nx, w.ny][a] as i64 * box_um - 1)) { continue }
                    let e = depth(&moved, g);
                    if !e.over_um(PUSH_UM as u64) { best = (e, moved); break 'find }
                    if e < best.0 { best = (e, moved) }
                }
            }
            if best.0 >= d0 { break }
        }
        // Moved only if that leaves it less deep in the ground and the
        // sleeping pieces together than it was.
        if best.0 < start {
            if let Some(m) = lying.as_mut() {
                for (q, _) in cells_at(w, &pose, &cells) { if let Some(n) = m.get_mut(&q) { *n -= 1; if *n == 0 { m.remove(&q); } } }
                for (q, _) in cells_at(w, &best.1, &cells) { *m.entry(q).or_insert(0) += 1 }
            }
            self.physics.bodies[self.pieces[i].handle].set_position(best.1, true);
            self.pieces[i].pushes += 1;
            // (Out of a sleeper it comes to rest anew, where the solver has yet to see it.)
            if start.over_um(PIECE_PUSH_UM) && !d.over_um(PUSH_UM as u64) { self.pieces[i].still = 0 }
            if self.pieces[i].pushes == self.push_cap { self.push_capped += 1 }
            self.pushed_out += 1;
            self.max_push_um = self.max_push_um.max(start.um().round() as u64);
        }
    }

    /// Grass and fallen leaves hold nothing up, so a block falls through them and lies in
    /// their cells, which the grid can't give to both. They go out of the place nearest to
    /// where `block` lies that they alone fill (each to the nearest open cell with something under
    /// it, up first, whole, and the air there comes back in its stead). Lifting them is work the
    /// block's heat pays. False, and nothing moved, if there's no such place or no room for them.
    #[allow(clippy::too_many_arguments)]
    fn push_litter_aside(&mut self, w: &mut World, books: &mut Books, p: &mut Piece, block: &[[i64; 3]], d0: [i64; 3], at: &[[f32; 3]], occupied: &std::collections::BTreeSet<[i64; 3]>) -> bool {
        let get = |w: &World, q: [i64; 3]| *w.get(q[0] as usize, q[1] as usize, q[2] as usize);
        let bare = |c: &Cell| c.substance == NONE || c.solid_mass().0 == 0;
        let soft = |c: &Cell| !bare(c) && (c.substance == GRASS || c.substance == LEAVES && !c.living);
        // Leaves that hang on a twig, a dead tree's say, straight or by way of other leaves, are
        // the tree's. (Looked for through as many as a crown's clump holds, 256 \[U\].)
        // (More than that, and they are taken to hang.)
        let known = std::cell::RefCell::new(std::collections::BTreeMap::<[i64; 3], bool>::new());
        let hangs = |w: &World, q: [i64; 3]| {
            if let Some(h) = known.borrow().get(&q) { return *h }
            let (mut seen, mut left) = (std::collections::BTreeSet::from([q]), vec![q]);
            while let Some(at) = left.pop() {
                for (k, bit) in [BOND_X, BOND_Y, BOND_Z].into_iter().enumerate() { for d in [1, -1] {
                    let mut n = at;
                    n[k] += d;
                    if !w.inside(n[0], n[1], n[2]) || get(w, if d > 0 { at } else { n }).bonds & bit == 0 { continue }
                    let c = get(w, n);
                    if matches!(c.substance, WOOD | KINDLING) && !bare(&c) || c.substance == LEAVES && seen.len() >= 256 { known.borrow_mut().extend(seen.into_iter().map(|n| (n, true))); return true }
                    if c.substance == LEAVES && seen.insert(n) { left.push(n) }
                } }
            }
            // (Nor do any it is joined to.)
            known.borrow_mut().extend(seen.into_iter().map(|n| (n, false)));
            false
        };
        let litter = |w: &World, q: [i64; 3]| { let c = get(w, q); soft(&c) && (c.substance == GRASS || !hangs(w, q)) };
        // Where it can go from where it lies: through anything that lets air through, as its fall
        // went, but no wall (`reached`: as many steps as the search below may take it).
        let mut reached: std::collections::BTreeSet<[i64; 3]> = at.iter().map(|a| a.map(|v| v.floor() as i64)).collect();
        let mut front: Vec<[i64; 3]> = reached.iter().copied().collect();
        for _ in 0..6 {
            let mut next = Vec::new();
            for f in &front { for o in [[0i64, 0, 1], [-1, 0, 0], [1, 0, 0], [0, -1, 0], [0, 1, 0], [0, 0, -1]] {
                let r = [f[0] + o[0], f[1] + o[1], f[2] + o[2]];
                if w.inside(r[0], r[1], r[2]) && !get(w, r).opaque(&w.subs) && reached.insert(r) { next.push(r) }
            } }
            front = next;
        }
        let mut best: Option<(i64, [i64; 3])> = None;
        // (As far as `settle` looks for room for a hot piece. Looking only on from the cell it lies in,
        // and not back, it missed the one side with room beside a living stem: bug 93.)
        for dz in -2..=2 { for dy in -1..=2 { for dx in -1..=2 {
            let d = [d0[0] + dx, d0[1] + dy, d0[2] + dz];
            let to: Vec<[i64; 3]> = block.iter().map(|q| [q[0] + d[0], q[1] + d[1], q[2] + d[2]]).collect();
            if !to.iter().all(|q| w.inside(q[0], q[1], q[2]) && !occupied.contains(q) && (bare(&get(w, *q)) || litter(w, *q))) { continue }
            if !to.iter().all(|q| reached.contains(q)) { continue }
            // (On something, as `settle` will have it.)
            if !to.iter().any(|q| { let u = [q[0], q[1], q[2] - 1]; !to.contains(&u) && (q[2] == 0 || !bare(&get(w, u))) }) { continue }
            let far: f32 = to.iter().zip(at).map(|(q, a)| (0..3).map(|i| (q[i] as f32 + 0.5 - a[i]).powi(2)).sum::<f32>()).sum();
            let far = (far * 1000.0) as i64;
            if best.is_none_or(|b| far < b.0) { best = Some((far, d)) }
        }}}
        let Some((_, d)) = best else { return false };
        let to: std::collections::BTreeSet<[i64; 3]> = block.iter().map(|q| [q[0] + d[0], q[1] + d[1], q[2] + d[2]]).collect();
        let mut used = std::collections::BTreeSet::new();
        let mut moves = Vec::new();
        for q in to.iter().rev().filter(|q| litter(w, **q)) {
            let (mut seen, mut front, mut goes) = (std::collections::BTreeSet::from([*q]), vec![*q], None);
            'far: for _ in 0..LITTER_REACH {
                let mut next = Vec::new();
                for f in &front { for o in [[0i64, 0, 1], [-1, 0, 0], [1, 0, 0], [0, -1, 0], [0, 1, 0]] {
                    let r = [f[0] + o[0], f[1] + o[1], f[2] + o[2]];
                    if !w.inside(r[0], r[1], r[2]) || !seen.insert(r) { continue }
                    let c = get(w, r);
                    if !bare(&c) && !litter(w, r) { continue }
                    // (On something: a lone tuft with nothing over or under it would hang there.)
                    let u = [r[0], r[1], r[2] - 1];
                    let on = r[2] == 0 || to.contains(&u) || used.contains(&u) || !bare(&get(w, u));
                    if bare(&c) && c.water.0 == 0 && c.ice.0 == 0 && on && w.try_idx(r[0] as usize, r[1] as usize, r[2] as usize).is_some() && !to.contains(&r) && !occupied.contains(&r) && used.insert(r) { goes = Some(r); break 'far }
                    next.push(r);
                }}
                front = next;
            }
            let Some(r) = goes else { return false };
            moves.push((*q, r));
        }
        if moves.is_empty() { return false }
        for (q, r) in moves {
            let (mut a, b) = (get(w, q), get(w, r));
            (a.bonds, a.living) = (0, false);
            let work = ((a.solid_mass().0 + a.water.0 + a.ice.0) as f64 * 1e-9 * G as f64 * (r[2] - q[2]) as f64 * CELL_M as f64 * 1e6).round() as i64;
            books.gravity_work -= work as i128;
            heat_cells(&mut p.cells, -work);
            w.set(q[0] as usize, q[1] as usize, q[2] as usize, b);
            w.set(r[0] as usize, r[1] as usize, r[2] as usize, a);
            // (Bonds are kept by the lower of two cells: none reaches into its old place, or its new.)
            for at in [q, r] { for (k, bit) in [BOND_X, BOND_Y, BOND_Z].into_iter().enumerate() {
                let mut n = at;
                n[k] -= 1;
                if n[k] >= 0 && w.try_idx(n[0] as usize, n[1] as usize, n[2] as usize).is_some() { w.get_mut(n[0] as usize, n[1] as usize, n[2] as usize).bonds &= !bit }
            } }
            self.litter_moved += 1;
        }
        self.dirty = true;
        true
    }

    /// Parts two pieces at rest that lie further in each other than the solver and `push_out`
    /// can put right (a twig wedged under another, #73; a plank and the post it fell with, each
    /// waiting for the other, #46). The lighter, or the higher if neither is `DOMINANT_RATIO`
    /// times the other, is put in the nearest place where it is clear of everything, straight up
    /// or level, a step at a time; if it has none, the other. It goes on from there awake and
    /// still, and both have their pushes again. Never through the ground or out of the box; in a
    /// tight pile other pieces may lie between where it was and where it goes, as there is no
    /// way round them. With no place for either they stay. (Booked as `push_out`'s moves are.)
    fn part(&mut self, w: &World, a: u64, b: u64) {
        let find = |s: &Bodies, id: u64| s.pieces.iter().position(|p| p.id == id);
        let (Some(i), Some(j)) = (find(self, a), find(self, b)) else { return };
        let boxes = |s: &Bodies, i: usize| piece_boxes(s.physics.bodies[s.pieces[i].handle].position(), &s.pieces[i].cells, false);
        // (Another pair's parting may have done it.)
        if !depth_among(&boxes(self, i), &boxes(self, j)).over_um(PIECE_PUSH_UM) { return }
        let (mi, mj) = (self.pieces[i].mass, self.pieces[j].mass);
        let top = |s: &Bodies, i: usize| ((s.physics.bodies[s.pieces[i].handle].center_of_mass().z as f64 * 1e6).round() as i64, s.pieces[i].id);
        let first = if mi >= DOMINANT_RATIO * mj { j } else if mj >= DOMINANT_RATIO * mi { i } else if top(self, i) > top(self, j) { i } else { j };
        let mut skip = self.new_matter(w);
        skip.extend(self.unheld.iter().copied());
        for (k, other) in [(first, i + j - first), (i + j - first, first)] {
            let Some(at) = self.clear_place(w, &skip, k) else { continue };
            // (What lies on it rests on something moving, as when any piece wakes.)
            if let Some(a) = &self.pieces[k].asleep {
                let map = a.map.clone();
                self.forget_chain(&map);
                self.wakes += 1;
                self.dirty = true;
            }
            let p = &mut self.pieces[k];
            (p.asleep, p.heat_blocked, p.still, p.stays, p.waits, p.rock, p.turned_from) = (None, false, 0, 0, 0, None, None);
            let b = &mut self.physics.bodies[p.handle];
            b.set_body_type(RigidBodyType::Dynamic, true);
            b.set_position(at, true);
            b.set_linvel(Vector::ZERO, true);
            b.set_angvel(Vector::ZERO, true);
            self.parted += 1;
            (self.pieces[k].pushes, self.pieces[other].pushes) = (0, 0);
            return;
        }
    }

    /// The nearest place straight up or level of piece `i`, `PART_STEP_UM` at a time and
    /// `PART_UM` at most, where it is within `PUSH_UM` of the ground and every piece, and no
    /// further out of the box than it is; none through ground (deeper in it than it is now).
    fn clear_place(&self, w: &World, skip: &std::collections::BTreeSet<[usize; 3]>, i: usize) -> Option<Pose> {
        let pose = *self.physics.bodies[self.pieces[i].handle].position();
        let cells = &self.pieces[i].cells;
        let ends = |b: &[[crate::support::P3; 8]]| -> [[i64; 2]; 3] { core::array::from_fn(|k| [b.iter().flat_map(|c| c.iter().map(|q| q[k])).min().unwrap_or(0), b.iter().flat_map(|c| c.iter().map(|q| q[k])).max().unwrap_or(0)]) };
        let near = |a: &[[i64; 2]; 3], b: &[[i64; 2]; 3], by: i64| (0..3).all(|k| a[k][0] - by < b[k][1] && b[k][0] < a[k][1] + by);
        let here = ends(&piece_boxes(&pose, cells, false));
        let others: Vec<([[i64; 2]; 3], Vec<[crate::support::P3; 8]>)> = self.pieces.iter().enumerate().filter(|(k, _)| *k != i)
            .map(|(_, o)| piece_boxes(self.physics.bodies[o.handle].position(), &o.cells, false)).map(|b| (ends(&b), b)).filter(|(e, _)| near(&here, e, PART_UM)).collect();
        let size = [w.nx, w.ny].map(|n| n as i64 * CELL_MM * 1_000);
        let start = depth_in_solid(w, skip, &pose, cells, false);
        let mut ways = vec![Vector::Z, Vector::X, -Vector::X, Vector::Y, -Vector::Y];
        for k in 1..=PART_UM / PART_STEP_UM {
            let mut found = None;
            ways.retain(|dir| {
                if found.is_some() { return true }
                let at = Pose::from_parts(pose.translation + *dir * ((k * PART_STEP_UM) as f32 * 1e-6), pose.rotation);
                let me = piece_boxes(&at, cells, false);
                let e = ends(&me);
                // (No further out than it is.)
                if (0..2).any(|a| e[a][0] < here[a][0].min(0) || e[a][1] > here[a][1].max(size[a])) { return false }
                let g = depth_in_solid(w, skip, &at, cells, false);
                if g.over_um(PUSH_UM as u64) { return g <= start }
                if others.iter().all(|(f, o)| !near(&e, f, 0) || !depth_among(&me, o).over_um(PUSH_UM as u64)) { found = Some(at) }
                true
            });
            if found.is_some() { return found }
        }
        None
    }

    /// The solid cells pieces can hit: every opaque cell near a piece.
    fn rebuild_ground(&mut self, w: &World) {
        if let Some(h) = self.ground.take() { self.physics.remove_collider(h); }
        let mut voxels = Vec::new();
        if w.index.full {
            for z in 0..w.nz { for y in 0..w.ny { for x in 0..w.nx {
                let c = w.get(x, y, z);
                if c.substance != NONE && c.opaque(&w.subs) && !self.unheld.contains(&[x, y, z]) { voxels.push(IVector::new(x as i32, y as i32, z as i32)) }
            }}}
        } else {
            // A sparse pool: its resident bricks' cells and the kept solids of the rest.
            let unheld = &self.unheld;
            let mut add = |k: [i32; 3], cell: &dyn Fn(usize) -> Cell| for l in 0..crate::world::BRICK_CELLS {
                let c = cell(l);
                if c.substance != NONE && c.opaque(&w.subs) {
                    let (lx, ly, lz) = World::local_xyz(l);
                    let b = crate::world::B as i32;
                    let p = [k[0] * b + lx as i32, k[1] * b + ly as i32, k[2] * b + lz as i32];
                    if !unheld.contains(&p.map(|v| v as usize)) { voxels.push(IVector::new(p[0], p[1], p[2])) }
                }
            };
            for (s, k) in w.index.keys.iter().enumerate() { add(*k, &|l| w.cells[s * crate::world::BRICK_CELLS + l]) }
            for (k, kept) in &w.kept { add(*k, &|l| *kept.cell(l)) }
            // A generated world: the generated (and edited) bricks round the
            // pool, which pieces fall onto (the levels refine the bricks
            // below a falling piece as it falls).
            if w.gen.is_some() {
                let mut near = std::collections::BTreeSet::new();
                for k in &w.index.keys { for d in crate::world::NEIGHBOUR_STEPS {
                    let q = [k[0] + d[0], k[1] + d[1], k[2] + d[2]];
                    if q.iter().all(|&v| v >= 0) && w.index.slot(q).is_none() && (q[0] as usize) < w.bx && (q[1] as usize) < w.by && (q[2] as usize) < w.bz { near.insert((q[2], q[1], q[0])); }
                }}
                let b = crate::world::B;
                for (z, y, x) in near { add([x, y, z], &|l| { let (lx, ly, lz) = World::local_xyz(l); *w.get(x as usize * b + lx, y as usize * b + ly, z as usize * b + lz) }) }
            }
            voxels.sort_unstable_by_key(|v| (v.z, v.y, v.x));
        }
        // Not matter new in a cell a piece lies in (a wall built against a
        // falling piece): it isn't ground the piece is inside of and would
        // be thrown out of; it settles round it, or waits. Ground that was
        // there before the piece came stays ground, a piece pressed into
        // it or not (see `new_matter`).
        self.track_cells_lain_in(w);
        let new = self.new_matter(w);
        if !new.is_empty() { voxels.retain(|v| !new.contains(&[v.x as usize, v.y as usize, v.z as usize])) }
        self.ground_cells = voxels.iter().map(|v| [v.x, v.y, v.z]).collect();
        // Beyond the box's sides, the ground continues as the grid has it
        // ([`World::neighbour`]: past an opaque edge cell, its mirror): the
        // edge cell repeated `MARGIN` cells out, so a piece toppling at the
        // edge lands on it as it would on the grid's ground.
        let (nx, ny, nz) = (w.nx as i32, w.ny as i32, w.nz as i32);
        let mirrors = |x: i32, y: i32, z: i32| { let c = w.get(x as usize, y as usize, z as usize); c.substance != NONE && c.opaque(&w.subs) && !self.unheld.contains(&[x as usize, y as usize, z as usize]) };
        let mut ring = Vec::new();
        for z in 0..nz {
            for (x, dx) in [(0, -1), (nx - 1, 1)] { for y in 0..ny { if mirrors(x, y, z) { for k in 1..=MARGIN { ring.push(IVector::new(x + dx * k, y, z)) } } } }
            for (y, dy) in [(0, -1), (ny - 1, 1)] { for x in 0..nx { if mirrors(x, y, z) { for k in 1..=MARGIN { ring.push(IVector::new(x, y + dy * k, z)) } } } }
            for (x, dx) in [(0, -1), (nx - 1, 1)] { for (y, dy) in [(0, -1), (ny - 1, 1)] { if mirrors(x, y, z) { for i in 1..=MARGIN { for j in 1..=MARGIN { ring.push(IVector::new(x + dx * i, y + dy * j, z)) } } } } }
        }
        voxels.extend(ring);
        voxels.sort_unstable_by_key(|v| (v.z, v.y, v.x));
        voxels.dedup();
        if voxels.is_empty() { return }
        let col = ColliderBuilder::voxels(Vector::splat(CELL_M), &voxels).friction(0.8).build();
        self.ground = Some(self.physics.colliders.insert(col));
    }

    /// The cells pieces lie in (a cell of a piece's centre in each) that were
    /// open, not opaque, at some time while a piece lay in them since: kept
    /// up at the start and end of each step, and before Rapier's ground is
    /// built. A cell leaves the
    /// set once no piece lies in it.
    fn track_cells_lain_in(&mut self, w: &World) {
        let now = self.occupied(w);
        self.lain_in.retain(|q| now.contains(q));
        for q in now {
            let c = w.get(q[0], q[1], q[2]);
            if !(c.substance != NONE && c.opaque(&w.subs)) { self.lain_in.insert(q); }
        }
    }

    /// Matter new in a cell a piece lies in: the opaque cells among those
    /// pieces lay in while they were open. Left out of Rapier's ground;
    /// every other opaque cell is ground, whatever lies in it (a piece a
    /// heavy landing pressed into the floor is pushed back out, not let
    /// sink through). The state is these cells only: the rest of
    /// `lain_in`, the open cells pieces lie in, is the grid's and the
    /// pieces' (see `restore_new_matter`).
    pub fn new_matter(&self, w: &World) -> std::collections::BTreeSet<[usize; 3]> {
        // (Only cells a piece lies in now: `lain_in` is kept up at the end
        // of each step too, so this is only a guard.)
        let now = if self.lain_in.is_empty() { Default::default() } else { self.occupied(w) };
        self.lain_in.iter().copied().filter(|q| now.contains(q) && { let c = w.get(q[0], q[1], q[2]); c.substance != NONE && c.opaque(&w.subs) }).collect()
    }

    /// `lain_in` as it was, from a checkpoint's `new_matter`: the open cells
    /// pieces lie in, and those.
    pub fn restore_new_matter(&mut self, w: &World, new: &[[usize; 3]]) {
        self.lain_in = new.iter().copied().collect();
        self.track_cells_lain_in(w);
    }

    /// Whether a grid cell near a piece in flight went into or out of
    /// Rapier's ground by itself since the ground was built (burnt away,
    /// crushed, or anything else that changes a cell's matter without
    /// marking `dirty`): around each piece in flight, out to 2 cells plus
    /// as far as it moves in a step. Only resident cells change by
    /// themselves.
    fn ground_moved(&self, w: &World) -> bool {
        let new = self.new_matter(w);
        let b = crate::world::B;
        for p in self.pieces.iter().filter(|p| p.asleep.is_none()) {
            let body = &self.physics.bodies[p.handle];
            let at = cells_at(w, body.position(), &p.cells);
            let reach = 2 + (body.linvel().length() * 0.05 / CELL_M).ceil() as usize + (body.angvel().length() * 0.05 * p.cells.len() as f32).ceil().min(8.0) as usize;
            let lo = [0usize, 1, 2].map(|a| at.iter().map(|c| c.0[a]).min().unwrap().saturating_sub(reach));
            let dims = [w.nx, w.ny, w.nz];
            let hi = [0usize, 1, 2].map(|a| (at.iter().map(|c| c.0[a]).max().unwrap() + reach).min(dims[a] - 1));
            for z in lo[2]..=hi[2] { for y in lo[1]..=hi[1] { for x in lo[0]..=hi[0] {
                if !w.index.full && w.index.slot([(x / b) as i32, (y / b) as i32, (z / b) as i32]).is_none() { continue }
                let q = [x, y, z];
                let c = w.get(x, y, z);
                let ground = c.substance != NONE && c.opaque(&w.subs) && !self.unheld.contains(&q) && !new.contains(&q);
                if ground != self.ground_cells.contains(&[x as i32, y as i32, z as i32]) { return true }
            }}}
        }
        false
    }

    /// One step of the solver; and no piece comes out of it with more motion than it had and what
    /// its weight did over the way it really went, those touching each other taken together, as
    /// one may hand its motion to another. (Rapier's contacts count: up to 2 cm apart. Two that
    /// struck and flew further apart than that within the step are taken singly.) Rapier can
    /// leave more: its guard against passing through the ground cuts a fast body's move short,
    /// but not its gain in speed, and a tree toppling on its stump is cut short at every step;
    /// and an impact can push out faster than it was struck. Booked as motion, the difference
    /// would be taken from the piece's heat (bug 89). So the speed and the turning of those that
    /// sped up are scaled down to what was paid for.
    fn solver_step(&mut self) {
        let look = |b: &rapier3d::dynamics::RigidBody| (b.kinetic_energy(), b.center_of_mass());
        let was: Vec<Option<(f32, Vector)>> = self.pieces.iter().map(|p| p.asleep.is_none().then(|| look(&self.physics.bodies[p.handle]))).collect();
        self.physics.step_with_events(&Bearing, &());
        // Which touch: each piece's group goes by its first piece.
        let mut group: Vec<usize> = (0..self.pieces.len()).collect();
        fn first(g: &[usize], mut i: usize) -> usize { while g[i] != i { i = g[i] } i }
        if was.iter().flatten().count() > 1 {
            let at: std::collections::HashMap<RigidBodyHandle, usize> = self.pieces.iter().enumerate().filter(|(i, _)| was[*i].is_some()).map(|(i, p)| (p.handle, i)).collect();
            let of = |c| self.physics.colliders.get(c).and_then(|c| c.parent()).and_then(|h| at.get(&h)).copied();
            for pair in self.physics.narrow_phase.contact_pairs() {
                if !pair.has_any_active_contact() { continue }
                if let (Some(a), Some(b)) = (of(pair.collider1), of(pair.collider2)) {
                    let (a, b) = (first(&group, a), first(&group, b));
                    let lo = a.min(b);
                    group[a] = lo;
                    group[b] = lo;
                }
            }
        }
        // (Motion before, what weight and any force from outside did, motion after; and what those
        // that sped up gained.)
        let mut sums = std::collections::BTreeMap::<usize, (f64, f64, f64, f64)>::new();
        let mut now = vec![0f64; self.pieces.len()];
        for (i, p) in self.pieces.iter().enumerate() {
            let Some((ke, at)) = was[i] else { continue };
            let b = &self.physics.bodies[p.handle];
            let (has, to) = look(b);
            now[i] = has as f64;
            // (A turning force from outside would be caller input; nothing applies one. It isn't held to this.)
            let free = if b.user_torque() == AngVector::ZERO { 0.0 } else { f64::INFINITY };
            let e = sums.entry(first(&group, i)).or_default();
            *e = (e.0 + ke as f64, e.1 + (b.mass() * G * b.gravity_scale() * (at.z - to.z) + b.user_force().dot(to - at)) as f64 + free, e.2 + now[i], e.3 + (now[i] - ke as f64).max(0.0));
        }
        // (Height the solver gave that their motion didn't pay for: out of an overlap. That isn't
        // taken from their speed: stopped dead, a small piece sinks through what it lies on.)
        self.raised += sums.values().map(|e| (e.2 - e.0 - e.1).min(-e.1).max(0.0) * 1e6).sum::<f64>().round() as i64;
        // Taken from those that sped up, each in proportion to what it gained.
        for i in 0..self.pieces.len() {
            let Some((ke, _)) = was[i] else { continue };
            let (had, paid, has, gained) = sums[&first(&group, i)];
            let over = has - had - paid.max(0.0);
            let gain = now[i] - ke as f64;
            if over <= 0.0 || gain <= 0.0 { continue }
            let share = ((now[i] - over * gain / gained).max(0.0) / now[i]).sqrt() as f32;
            let b = &mut self.physics.bodies[self.pieces[i].handle];
            let (v, w) = (b.linvel() * share, b.angvel() * share);
            b.set_linvel(v, false);
            b.set_angvel(w, false);
            self.unpaid += 1;
        }
    }

    /// One tick of motion. Heat from friction and impacts goes into the
    /// pieces' cells; pieces that have come to rest go back into the grid.
    pub fn step(&mut self, w: &mut World, books: &mut Books) {
        self.step_pieces(w, books);
        // (And after: a piece that woke, slept or was squared up this step
        // is on the map, or off it, for whatever reads the grid next.)
        self.rebuild_lying(w);
    }

    fn step_pieces(&mut self, w: &mut World, books: &mut Books) {
        // (A loaded world's map, before its first step.)
        self.rebuild_lying(w);
        if self.pieces.is_empty() { self.lain_in.clear(); return }
        self.track_cells_lain_in(w);
        // Sleeping pieces: woken if anything round them changed; squared into
        // the grid if they or what they touch got hot; else their heat and
        // pore gas exchanged with the cells they lie in.
        let mut heat_settle = Vec::new();
        let mut woke = false;
        // Which wake: what holds them in the grid changed, or a sleeping
        // piece they lean on isn't asleep any more; and so on down the
        // chain, each piece once (a cycle, A on B and B on A, ends).
        let mut wake: std::collections::BTreeSet<u64> = self.pieces.iter().filter(|p| p.asleep.as_ref().is_some_and(|a| a.shaken(w))).map(|p| p.id).collect();
        let asleep_ids: std::collections::BTreeSet<u64> = self.pieces.iter().filter(|p| p.asleep.is_some()).map(|p| p.id).collect();
        loop {
            let more: Vec<u64> = self.pieces.iter().filter(|p| !wake.contains(&p.id)).filter(|p| p.asleep.as_ref().is_some_and(|a| a.leans.iter().any(|l| !asleep_ids.contains(l) || wake.contains(l)))).map(|p| p.id).collect();
            if more.is_empty() { break }
            self.chain_wakes += more.len() as u64;
            wake.extend(more);
        }
        for i in 0..self.pieces.len() {
            if self.pieces[i].asleep.is_none() { continue }
            if wake.contains(&self.pieces[i].id) {
                // What rests on it, up its chain, rests on something moving
                // again: as when a piece is let go.
                self.pieces[i].heat_blocked = false;
                let map = self.pieces[i].asleep.as_ref().unwrap().map.clone();
                self.forget_chain(&map);
                let p = &mut self.pieces[i];
                p.asleep = None;
                p.still = 0;
                p.rock = None;
                (p.pushes, p.parts, p.stays) = (0, 0, 0);
                p.turned_from = None;
                self.physics.bodies[p.handle].set_body_type(RigidBodyType::Dynamic, true);
                woke = true;
                continue;
            }
            // (A heap of more than `APART` leaves tries every `APART_EVERY` ticks: see `shed`.)
            let big = self.pieces[i].cells.len() > APART && foliage(&self.pieces[i]);
            if !self.pieces[i].heat_blocked && (!big || w.tick % APART_EVERY == 0) && hot(w, &self.pieces[i]) {
                let map = self.pieces[i].asleep.as_ref().unwrap().map.clone();
                self.forget_chain(&map);
                self.heat_snaps += 1;
                self.pieces[i].heated = true;
                heat_settle.push(i);
                continue;
            }
            exchange(w, &mut self.pieces[i], &self.no_exchange, &self.radiated);
        }
        self.radiated.clear();
        // What woke them changed the grid round them: Rapier's ground too,
        // and the whole of Rapier's world is built again from the pieces
        // as they are (see `rebuild_physics`).
        if woke { self.wakes += 1 }
        if !woke && !self.dirty && self.pieces.iter().any(|p| p.asleep.is_none()) && self.ground_moved(w) {
            self.dirty = true;
            self.ground_changes += 1;
        }
        if woke || self.dirty { self.rebuild_physics(w); self.dirty = false; self.rebuilds += 1 }
        // A light piece with a much heavier one resting on it (a cell of
        // the heavy one's just above one of its own, within a cell across)
        // gets the higher dominance group: toward that piece it acts as if
        // infinitely heavy, so the solver doesn't press it into the ground
        // under the heavy one's weight (#54: a 4-cell leg under a 32-cell
        // piece went 40 mm into stone while awake). Derived from where the
        // pieces lie each tick, so not state.
        let maps: Vec<(f32, bool, Vec<[usize; 3]>)> = self.pieces.iter().map(|p| (p.mass, p.asleep.is_none(), cells_at(w, self.physics.bodies[p.handle].position(), &p.cells).into_iter().map(|c| c.0).collect())).collect();
        for i in 0..self.pieces.len() {
            if !maps[i].1 { continue }
            let under_heavy = (0..maps.len()).any(|j| j != i && maps[j].0 >= DOMINANT_RATIO * maps[i].0 && maps[j].2.iter().any(|q| maps[i].2.iter().any(|r| q[2] == r[2] + 1 && (q[0] as i64 - r[0] as i64).abs() <= 1 && (q[1] as i64 - r[1] as i64).abs() <= 1)));
            let g: i8 = if under_heavy { 1 } else { 0 };
            let b = &mut self.physics.bodies[self.pieces[i].handle];
            if b.dominance_group() != g { b.set_dominance_group(g) }
            if under_heavy { self.dominant += 1 }
        }
        // (`raised`: moved since they were last booked, and then by `push_out`.)
        let height = |b: &Self, p: &Piece| gravity_to(p, b.physics.bodies[p.handle].center_of_mass().z);
        self.raised += self.pieces.iter().filter(|p| p.asleep.is_none()).map(|p| p.gravity_work - height(self, p)).sum::<i64>();
        // One that has sunk and been raised over and over since it was let go, or last woke, is held
        // up at a point that bears nothing: from now on at those that bear (`Bearing`).
        for p in self.pieces.iter().filter(|p| p.asleep.is_none()) {
            let hooks = if p.pushes >= SINKS { ActiveHooks::MODIFY_SOLVER_CONTACTS } else { ActiveHooks::empty() };
            for c in self.physics.bodies[p.handle].colliders() {
                if self.physics.colliders[*c].active_hooks() != hooks { self.physics.colliders[*c].set_active_hooks(hooks) }
            }
        }
        for _ in 0..SUBSTEPS { self.solver_step() }
        let solved: i64 = self.pieces.iter().filter(|p| p.asleep.is_none()).map(|p| height(self, p)).sum();
        { let mut lying = self.lying(w); for i in 0..self.pieces.len() { self.push_out(w, i, &mut lying) } }
        self.raised += solved - self.pieces.iter().filter(|p| p.asleep.is_none()).map(|p| height(self, p)).sum::<i64>();
        // A piece moving, coming to rest, sleeping or settling within a cell
        // of a settled piece takes away its resting pose (`RestPose`).
        if self.settled.iter().any(|r| r.rest.is_some()) {
            let near: Vec<[usize; 3]> = self.pieces.iter().filter(|p| p.asleep.is_none()).flat_map(|p| cells_at(w, self.physics.bodies[p.handle].position(), &p.cells).into_iter().map(|c| c.0)).collect();
            if !near.is_empty() { self.drop_rest_near(&near) }
        }
        // When each settled, for the restored only: kept while its record
        // still has a pose to restore to.
        if self.settled_at.len() > self.settled.iter().filter(|r| r.rest.is_some()).count() {
            let live: std::collections::BTreeSet<&Vec<[usize; 3]>> = self.settled.iter().filter(|r| r.rest.is_some()).map(|r| &r.cells).collect();
            self.settled_at.retain(|k, _| live.contains(k));
        }
        let boxes: Vec<(u64, Pose, Vec<[i32; 3]>)> = self.pieces.iter().filter(|p| p.asleep.is_some()).map(|p| (p.id, *self.physics.bodies[p.handle].position(), p.cells.iter().map(|c| c.0).collect())).collect();
        // Every piece's collider boxes, by id (for the slip: see `presses_into`).
        let mut all_boxes: Vec<(u64, Vec<[crate::support::P3; 8]>)> = self.pieces.iter().map(|p| (p.id, piece_boxes(self.physics.bodies[p.handle].position(), &p.cells, false))).collect();
        let mut moving_ids: std::collections::BTreeSet<u64> = self.pieces.iter().filter(|p| p.asleep.is_none()).map(|p| p.id).collect();
        let rest_skip = { let mut s = self.new_matter(w); s.extend(self.unheld.iter().copied()); s };
        let resting = self.sleeping_cells();
        // (Only where it counts: a piece slow enough to be still, or rocking
        // in place; see below.)
        let pushed: Vec<bool> = (0..self.pieces.len()).map(|i| {
            let p = &self.pieces[i];
            if p.asleep.is_some() { return false }
            let b = &self.physics.bodies[p.handle];
            let slow = b.linvel().length() <= 0.05 && b.angvel().length() <= 0.1;
            let rocks = p.rock.is_some_and(|(_, c, r)| (b.center_of_mass() - c).length() <= ROCK_M && r.angle_between(*b.rotation()) <= ROCK_TURN);
            (slow || rocks) && self.pushed_past_friction(w, i)
        }).collect();
        let mut settled = Vec::new();
        let mut slept_now = Vec::new();
        let mut turned_now = Vec::new();
        let mut part = Vec::new();
        // Which move no more than a piece at rest does.
        let slow_ids: std::collections::BTreeSet<u64> = self.pieces.iter().filter(|p| { let b = &self.physics.bodies[p.handle]; b.linvel().length() <= 0.05 && b.angvel().length() <= 0.1 }).map(|p| p.id).collect();
        // Whether a piece within a cell of `id` is still on the move.
        let ends: Vec<(u64, [[i64; 2]; 3])> = all_boxes.iter().filter(|o| !o.1.is_empty()).map(|o| (o.0, core::array::from_fn(|k| [o.1.iter().flatten().map(|q| q[k]).min().unwrap(), o.1.iter().flatten().map(|q| q[k]).max().unwrap()]))).collect();
        let stirs = |id: u64, moving: &std::collections::BTreeSet<u64>| {
            let near = CELL_MM * 1_000;
            let Some((_, me)) = ends.iter().find(|e| e.0 == id) else { return false };
            ends.iter().any(|(o, e)| *o != id && moving.contains(o) && !slow_ids.contains(o) && (0..3).all(|k| e[k][0] <= me[k][1] + near && me[k][0] <= e[k][1] + near))
        };
        // (What the pieces treat as ground, for the falling-asleep check below.)
        let new_before = self.new_matter(w);
        'pieces: for (i, p) in self.pieces.iter_mut().enumerate() {
            if p.asleep.is_some() { if heat_settle.contains(&i) { settled.push(i) } continue }
            let b = &self.physics.bodies[p.handle];
            let z = b.center_of_mass().z;
            let gw = (p.mass * G * (p.start_z - z) * 1e6).round() as i64;
            let ke = (real_kinetic(b, p.mass) * 1e6).round() as i64;
            let (dgw, dke) = (gw - p.gravity_work, ke - p.kinetic);
            books.gravity_work += dgw as i128;
            heat_cells(&mut p.cells, dgw - dke);
            p.gravity_work = gw;
            p.kinetic = ke;
            // Pushed sideways past what friction under it can hold, it isn't
            // at rest however slowly it moves yet (`pushed_past_friction`).
            let moving = b.linvel().length() > 0.05 || b.angvel().length() > 0.1 || pushed[i];
            // Rocking in place: Rapier can keep a piece lying on two edges
            // rocking for ever, never slow enough to be still (an L-shaped
            // column, 0.6 rad/s at 2.5 Hz, its centre within 8 mm and its
            // turn within 3 degrees peak to peak). Kept within ROCK_M and
            // ROCK_TURN of where it was for ROCK_TICKS, it counts as still;
            // anything else starts the count again from where it is. (One pushed past
            // friction takes `PUSHED_TICKS`.)
            let (com, rot) = (b.center_of_mass(), *b.rotation());
            let rocking = match p.rock {
                Some((n, c, r)) if (com - c).length() <= ROCK_M && r.angle_between(rot) <= ROCK_TURN => { p.rock = Some((n + 1, c, r)); n + 1 >= if pushed[i] { PUSHED_TICKS } else { ROCK_TICKS } }
                _ => { p.rock = Some((0, com, rot)); false }
            };
            p.still = if moving && !rocking { 0 } else { p.still + 1 };
            // (It moves after all: that wait is over, and has cost it one of its turns.)
            if p.still == 0 && !pushed[i] && p.stays > 0 { p.stays = 0; p.tips += 1 }
            if p.still >= SETTLE_TICKS || b.is_sleeping() {
                // At rest with its centre of mass past a side: it has left the
                // box (`settle` books it so).
                let com = b.center_of_mass();
                if com.x < 0.0 || com.y < 0.0 || com.x > w.nx as f32 * CELL_M || com.y > w.ny as f32 * CELL_M { settled.push(i); continue }
                // At rest where the grid's rule (on its real pose) doesn't
                // hold it: move it as the rule says, and on.
                let pose = *b.position();
                // But first out of whatever else at rest it is still in, if that is more than
                // `push_out` leaves (`part`).
                let deep_in = |rest_only: bool| {
                    let me = piece_boxes(&pose, &p.cells, false);
                    all_boxes.iter().find(|o| o.0 != p.id && (!rest_only || !moving_ids.contains(&o.0) || slow_ids.contains(&o.0)) && depth_among(&me, &o.1).over_um(PIECE_PUSH_UM)).map(|o| o.0)
                };
                if let Some(other) = deep_in(true) {
                    if p.parts < PART_CAP { p.parts += 1; p.still = 0; p.rock = None; part.push((p.id, other)); continue }
                }
                let at = cells_at(w, &pose, &p.cells);
                let others: Vec<(Pose, Vec<[i32; 3]>)> = boxes.iter().filter(|b| b.0 != p.id).map(|b| (b.1, b.2.clone())).collect();
                // Held by the rule, or else leaning, within friction (#42 (1)).
                // (Its centre of mass within `INSET_UM` of the edge of what
                // it rests on: the colliders decide, the statics check alone.)
                let rule = holds_at(w, &self.unheld, &resting, &at, &pose, &p.cells, &others) && !in_inset_band(w, &self.unheld, &pose, &p.cells, &others);
                let leans = !rule && crate::statics::held(&holding_contacts(w, &self.unheld, &pose, &p.cells, &others), piece_com(&pose, &p.cells), (p.mass as f64 * G as f64 * 1e6).round() as i128, &[]);
                'tip: { if p.tips < MAX_TIPS && !rule && !leans {
                    let solid_r = |q: [usize; 3]| resting.contains(&q) || { let c = w.get(q[0], q[1], q[2]); c.substance != NONE && c.solid_mass().0 > 0 && !self.unheld.contains(&q) };
                    let own_at: Vec<[usize; 3]> = at.iter().map(|c| c.0).collect();
                    let bodies_near: Vec<[crate::support::P3; 8]> = all_boxes.iter().filter(|b| b.0 != p.id).flat_map(|b| b.1.iter().copied()).collect();
                    // The tip: about the exact support's edge, or, lying on
                    // nothing, as the cells it touches have it.
                    let (h, com) = exact_support(w, &self.unheld, &pose, &p.cells, &others);
                    let tip = if h.is_empty() { tips_at(w, &self.unheld, &resting, &at) } else { exact_tip(&h, com) };
                    let moved = match tip {
                        Some((pivot, axis)) => {
                            // It tips: turn it about the support edge. If the
                            // last turn didn't take (back within half a turn
                            // of where it was turned from: it leans on
                            // something past friction), its foot slides out
                            // instead: the same turn about its highest contact
                            // on the side it overhangs.
                            let undone = p.turned_from.is_some_and(|r| r.angle_between(pose.rotation) < TIP_STEP / 2.0);
                            let pivot = if undone { slide_pivot(w, &self.unheld, &resting, &at, axis).unwrap_or(pivot) } else { pivot };
                            let q = Rotation::from_scaled_axis(axis * TIP_STEP);
                            p.turned_from = Some(pose.rotation);
                            Pose::from_parts(q * (pose.translation - pivot) + pivot, q * pose.rotation)
                        }
                        // Nothing under it and no way to tip (held by its
                        // sides past friction): it slips down, 1 cm a step;
                        // but never into solid matter (`overlaps_solid`): then
                        // it stays.
                        None => {
                            let down = Pose::from_parts(pose.translation - Vector::new(0.0, 0.0, 0.01), pose.rotation);
                            if overlaps_solid(w, &solid_r, &pose, &down, &p.cells, &own_at) || presses_into(&pose, &down, &p.cells, &bodies_near) {
                                // Its foot on something and its side leaning
                                // on something that can't hold it by friction
                                // (the statics check said so): it turns
                                // about what it stands on, the way it
                                // overhangs that alone.
                                // (Contacts pushing mostly up, nz² > nx² + ny²:
                                // not the lean against a block's top edge.)
                                let up = |n: &[i128; 3]| n[2] > 0 && n[2] * n[2] > n[0] * n[0] + n[1] * n[1];
                                let contacts = holding_contacts(w, &self.unheld, &pose, &p.cells, &others);
                                let under: Vec<crate::support::P3> = contacts.iter().filter(|(c, _)| up(&c.normal)).map(|(c, _)| c.at).collect();
                                // Else its foot slides out: 1 cm level, away from
                                // what it leans on (its contacts' normals point
                                // into the piece).
                                let away = contacts.iter().filter(|(c, _)| !up(&c.normal)).fold([0f64; 2], |a, (c, _)| [a[0] + c.normal[0] as f64, a[1] + c.normal[1] as f64]);
                                let len = (away[0] * away[0] + away[1] * away[1]).sqrt();
                                let slid = (len > 0.0).then(|| Pose::from_parts(pose.translation + Vector::new((0.01 * away[0] / len) as f32, (0.01 * away[1] / len) as f32, 0.0), pose.rotation));
                                let turned = exact_tip(&crate::support::hull(&under), com).map(|(pivot, axis)| {
                                    let q = Rotation::from_scaled_axis(axis * TIP_STEP);
                                    Pose::from_parts(q * (pose.translation - pivot) + pivot, q * pose.rotation)
                                });
                                // Turned, or slid, but not into what it leans on or stands in.
                                let free = |t: &Pose| !overlaps_solid(w, &solid_r, &pose, t, &p.cells, &own_at) && !presses_into(&pose, t, &p.cells, &bodies_near);
                                match turned.filter(|t| free(t)).or_else(|| slid.filter(|t| free(t))) {
                                    Some(t) => { p.turned_from = Some(pose.rotation); self.tipped_on_foot += 1; t }
                                    None => { self.stayed += 1; pose }
                                }
                            } else { down }
                        }
                    };
                    // (Nowhere to go, and nothing round it moving that might yet hold it, or let
                    // it: it looks again next tick, for `MAX_TIPS` of them, not after another
                    // `SETTLE_TICKS` each time. Or two that hold each other up, which the rule sees
                    // only once one of them sleeps, stay awake for half a minute.)
                    if moved == pose && !stirs(p.id, &moving_ids) {
                        if p.stays >= MAX_TIPS { break 'tip }
                        p.stays += 1;
                        self.tipped += 1;
                        continue 'pieces;
                    }
                    let b = &mut self.physics.bodies[p.handle];
                    b.set_position(moved, true);
                    b.set_linvel(Vector::ZERO, true);
                    b.set_angvel(Vector::ZERO, true);
                    p.tips += 1;
                    p.still = 0;
                    p.rock = None;
                    self.tipped += 1;
                    turned_now.push(i);
                    continue 'pieces;
                } }
                // Held from under it, nearly square: into the grid. Held
                // beside it or leaning, never (lead's ruling on (1)): it
                // sleeps as a body.
                if square(&pose, &p.cells).1 <= MAX_SNAP && held_from_under(w, &self.unheld, &pose, &p.cells, &others) { settled.push(i); continue }
                // Held where it lies by the rule: asleep (see `Asleep`). Its
                // motion becomes heat in its cells. Not while a moving piece
                // is more than PUSH_UM into it, though: it waits for it to
                // move off, MAX_WAITS steps at most.
                let me = piece_boxes(&pose, &p.cells, false);
                let pressed = all_boxes.iter().any(|o| o.0 != p.id && moving_ids.contains(&o.0) && depth_among(&me, &o.1).over_um(PUSH_UM as u64));
                if pressed && p.waits < MAX_WAITS { p.waits += 1; continue }
                p.waits = 0;
                // (One that never comes to rest, wedged under it: out of that too.)
                if let Some(other) = deep_in(false) {
                    if p.parts < PART_CAP { p.parts += 1; p.still = 0; p.rock = None; part.push((p.id, other)); continue }
                    self.part_capped += 1;
                }
                // Lifted out of the ground to rest on it (`lift_to_rest`).
                let sleepers: Vec<&Vec<[crate::support::P3; 8]>> = all_boxes.iter().filter(|o| o.0 != p.id && !moving_ids.contains(&o.0)).map(|o| &o.1).collect();
                let pose = match lift_to_rest(w, &rest_skip, &pose, &p.cells, &sleepers) {
                    Some(up) => { let b = &mut self.physics.bodies[p.handle]; b.set_position(up, true); let z = b.center_of_mass().z; self.raised += p.gravity_work - gravity_to(p, z); rebook_gravity(p, z, books); self.lifted += 1; up }
                    None => pose,
                };
                let at = cells_at(w, &pose, &p.cells);
                let me_now = |x: &Pose| piece_boxes(x, &p.cells, false);
                let map: Vec<[usize; 3]> = at.iter().map(|c| c.0).collect();
                { let d = depth_in_solid(w, &ground_skip(w, &self.unheld, &self.lain_in, new_before.clone(), &pose, &p.cells), &pose, &p.cells, false); debug_assert!(!d.over_um(SLEEP_MAX_UM), "a piece falls asleep {:.1} mm into the ground", d.um() / 1000.0); if d.over_um(1000) { self.slept_in_ground += 1 } self.max_sleep_depth_um = self.max_sleep_depth_um.max(d.um().round() as u64);
                  let me = piece_boxes(&pose, &p.cells, false); let pd = all_boxes.iter().filter(|o| o.0 != p.id).map(|o| depth_among(&me, &o.1)).fold(crate::support::Depth::NONE, |a, b| if b > a { b } else { a }); self.max_sleep_pair_um = self.max_sleep_pair_um.max(pd.um().round() as u64); }
                // Asleep from here on, where it lies now, for the pieces after
                // it in this pass.
                moving_ids.remove(&p.id);
                if let Some(o) = all_boxes.iter_mut().find(|o| o.0 == p.id) { o.1 = me_now(&pose) }
                heat_cells(&mut p.cells, p.kinetic);
                p.kinetic = 0;
                p.asleep = Some(Asleep::new(w, map));
                p.landed();
                slept_now.push(i);
                self.slept += 1;
                // (Counted where it sleeps: `lift_to_rest` may have moved it.)
                let rule_now = holds_at(w, &self.unheld, &resting, &at, &pose, &p.cells, &others) && !in_inset_band(w, &self.unheld, &pose, &p.cells, &others);
                let statics_now = !rule_now && crate::statics::held(&holding_contacts(w, &self.unheld, &pose, &p.cells, &others), piece_com(&pose, &p.cells), (p.mass as f64 * G as f64 * 1e6).round() as i128, &[]);
                if !rule_now && !statics_now { self.slept_unheld += 1 }
                if statics_now && !held_from_under(w, &self.unheld, &pose, &p.cells, &others) { self.slept_leaning += 1 }
            }
        }
        // What each piece that fell asleep this tick leans on, among all the
        // sleeping pieces now (those asleep this tick included).
        for &i in &slept_now {
            let (id, map) = { let p = &self.pieces[i]; (p.id, p.asleep.as_ref().unwrap().map.clone()) };
            let leans = self.leans_of(id, &map);
            self.pieces[i].asleep.as_mut().unwrap().leans = leans;
        }
        for i in slept_now { let mut piece = self.pieces.remove(i); self.rebody(&mut piece); self.pieces.insert(i, piece) }
        // (Not one that goes into the grid this tick: that settles it.)
        let settling: std::collections::BTreeSet<u64> = settled.iter().map(|&i| self.pieces[i].id).collect();
        for (a, b) in part { if !settling.contains(&a) && !settling.contains(&b) { self.part(w, a, b) } }
        // A tip or slip can turn a corner into the ground: out again.
        { let mut lying = if turned_now.is_empty() { None } else { self.lying(w) }; for i in turned_now { self.push_out(w, i, &mut lying) } }
        // Pieces at rest settle this step, one after another (in reverse
        // order of letting go), each around the cells the earlier ones took:
        // no physics step comes between, so none is left with ground inside it.
        for p in self.pieces.iter_mut() { p.ready = false }
        for &i in &settled { self.pieces[i].ready = true; if self.pieces[i].asleep.take().is_some() { let h = self.pieces[i].handle; self.physics.bodies[h].set_body_type(RigidBodyType::Dynamic, false) } }
        // In release order: a cell two pieces would take goes to the first.
        let mut out: Vec<Piece> = settled.iter().rev().map(|&i| self.pieces.remove(i)).collect();
        out.sort_by_key(|p| p.id);
        // Pieces of the batch where squaring alone would put one of them
        // in cells another lies in (two hot posts asleep crossed, #54)
        // settle together, all cleared from where they lie first (as every
        // piece of the batch is): lowest centre of mass first, so what
        // the others rest on goes into the grid first and they are placed
        // around its cells. One that then can't fit goes back to the solver
        // awake if it lies in cells an earlier one took (`unfit_or_wake`).
        if out.len() > 1 {
            let lies: Vec<std::collections::BTreeSet<[i64; 3]>> = out.iter().map(|p| cells_at(w, self.physics.bodies[p.handle].position(), &p.cells).into_iter().map(|c| c.0.map(|v| v as i64)).collect()).collect();
            let crossed = out.iter().enumerate().any(|(a, p)| {
                let target = squared_cells(self.physics.bodies[p.handle].position(), &p.cells);
                lies.iter().enumerate().any(|(b, l)| b != a && target.iter().any(|q| l.contains(q)))
            });
            if crossed { out.sort_by_key(|p| (piece_com(self.physics.bodies[p.handle].position(), &p.cells)[2], p.id)) }
        }
        for p in out { if let Some(p) = self.settle(w, books, p) { self.pieces.push(p) } }
        self.pieces.sort_by_key(|p| p.id);
        // A piece of the batch that went back to the solver from inside
        // cells an earlier one took: those cells are ground to it (not new
        // matter in a cell it lies in), and it is pushed out of them now,
        // before any physics step.
        if !self.batch_wake.is_empty() {
            let cells = std::mem::take(&mut self.batch_cells);
            self.lain_in.retain(|q| !cells.contains(q));
            self.dirty = true;
            let mut lying = self.lying(w);
            for id in std::mem::take(&mut self.batch_wake) {
                // (Each push_out up to 4 moves of at most PUSH_MAX_M; again
                // while it moves, as far as `push_cap` lets it.)
                let Some(i) = self.pieces.iter().position(|p| p.id == id) else { continue };
                loop {
                    let was = *self.physics.bodies[self.pieces[i].handle].position();
                    self.push_out(w, i, &mut lying);
                    if *self.physics.bodies[self.pieces[i].handle].position() == was { break }
                }
            }
        }
        self.batch_cells.clear();
        // A piece that has gone past the box's edge has left the bounded
        // space: it and everything it holds are booked as leaving.
        let (ex, ey) = (w.nx as f32 * CELL_M, w.ny as f32 * CELL_M);
        let mut i = 0;
        while i < self.pieces.len() {
            let t = self.physics.bodies[self.pieces[i].handle].center_of_mass();
            let outside = t.z < -1.0 || t.x < -1.0 || t.y < -1.0 || t.x > ex + 1.0 || t.y > ey + 1.0;
            if !outside { i += 1; continue }
            let p = self.pieces.remove(i);
            self.leave(w, books, p);
        }
        // What pieces lie in now (a piece settled into the grid lies in
        // nothing any more), so the state is always tracked up to date.
        self.track_cells_lain_in(w);
    }

    /// A piece that has left the box: it and everything it holds are booked
    /// as leaving.
    fn leave(&mut self, w: &World, books: &mut Books, p: Piece) {
        self.dirty = true;
        let mut energy = p.kinetic as i128;
        let mut mass = 0i128;
        for (_, c) in &p.cells {
            energy += (c.thermal().0 + c.chemical(&w.subs).0 + c.nuclear.0) as i128;
            mass += (c.solid_mass().0 + c.water.0 + c.ice.0 + c.gas_mass().0) as i128;
        }
        books.edge_matter_energy += energy;
        books.edge_matter_mass += mass;
        self.left += 1;
        for (_, c) in &p.cells { *self.left_cells.entry(c.substance).or_default() += 1 }
        self.physics.bodies.remove(p.handle, &mut self.physics.islands, &mut self.physics.colliders, &mut self.physics.impulse_joints, &mut self.physics.multibody_joints, &mut self.physics.soft_bodies, true);
    }

    /// Put a piece back into the grid where it lies, rounding each cell to
    /// the nearest place (a quarter-turn on its side lands square).
    fn settle(&mut self, w: &mut World, books: &mut Books, mut p: Piece) -> Option<Piece> {
        let b = self.physics.bodies[p.handle].clone();
        let pose = *b.position();
        // Its centre of mass past a side: it has left the box. (Not a few leaves of a heap that
        // hasn't.)
        let com = b.center_of_mass();
        if self.shedding.is_none() && (com.x < 0.0 || com.y < 0.0 || com.x > w.nx as f32 * CELL_M || com.y > w.ny as f32 * CELL_M) {
            self.leave(w, books, p);
            return None;
        }
        // Squared up: turned to the nearest quarter turn, its cells as one
        // block, placed where they lie (see `square`).
        let (block, snap, q) = square(&pose, &p.cells);
        let dims = [w.nx as i64, w.ny as i64, w.nz as i64];
        // The cells other pieces still moving are over are taken: placed
        // there, the grid (and Rapier's ground) would hold this piece inside
        // one that is still moving.
        let occupied: std::collections::BTreeSet<[i64; 3]> = self.pieces.iter().filter(|o| !o.ready).flat_map(|o| {
            let pose = *self.physics.bodies[o.handle].position();
            o.cells.iter().map(move |(off, _)| {
                let at = pose * Vector::new((off[0] as f32 + 0.5) * CELL_M, (off[1] as f32 + 0.5) * CELL_M, (off[2] as f32 + 0.5) * CELL_M);
                [(at.x / CELL_M).floor() as i64, (at.y / CELL_M).floor() as i64, (at.z / CELL_M).floor() as i64]
            })
        }).chain(self.taken_for_test.iter().copied()).collect();
        let inside = |q: [i64; 3]| q.iter().zip(dims).all(|(v, n)| *v >= 0 && *v < n);
        let solid_at = |q: [i64; 3]| inside(q) && { let c = w.get(q[0] as usize, q[1] as usize, q[2] as usize); c.substance != NONE && c.solid_mass().0 > 0 };
        // And the cells another piece's colliders reach into more than
        // 2 mm past how far it is in this one there already (exactly),
        // though no centre of its cells is in them (one leaning, or off the
        // grid): matter put there would be inside it. (The 2 mm: a piece
        // resting on this one is pressed into it by the solver, a stone on
        // a stone by about 1.07 mm, and still reaches into the cell this
        // one squares into.) Asleep or still moving, apart: waiting is for
        // a moving one (at most `MAX_WAITS` steps).
        let (mut reached_asleep, mut reached_moving) = (std::collections::BTreeSet::new(), std::collections::BTreeSet::new());
        {
            // Round where its cells lie, as far as `best` and the backstop look.
            let mid: Vec<[i64; 3]> = p.cells.iter().map(|(off, _)| { let a = pose * Vector::new((off[0] as f32 + 0.5) * CELL_M, (off[1] as f32 + 0.5) * CELL_M, (off[2] as f32 + 0.5) * CELL_M); [a.x, a.y, a.z].map(|v| (v / CELL_M).floor() as i64) }).collect();
            let lo: [i64; 3] = core::array::from_fn(|a| mid.iter().map(|q| q[a]).min().unwrap_or(0) - 3);
            let hi: [i64; 3] = core::array::from_fn(|a| mid.iter().map(|q| q[a]).max().unwrap_or(0) + 3);
            let s = (CELL_M as f64 * 1e6).round() as i64;
            // Its cells' own boxes where it lies (what of it is in a cell).
            let mine = piece_boxes(&pose, &p.cells, true);
            // (Not the rest of a heap that sheds them, which lies off the grid's cells and so reaches
            // into all those round it: its leaves and theirs give way to each other.)
            for o in self.pieces.iter().filter(|o| !o.ready && self.shedding.as_ref().is_none_or(|s| s.0 != o.id)) {
                let boxes = piece_boxes(self.physics.bodies[o.handle].position(), &o.cells, false);
                let blo: [i64; 3] = core::array::from_fn(|a| boxes.iter().flat_map(|b| b.iter().map(move |q| q[a])).min().unwrap_or(0).div_euclid(s).max(lo[a]));
                let bhi: [i64; 3] = core::array::from_fn(|a| boxes.iter().flat_map(|b| b.iter().map(move |q| q[a])).max().unwrap_or(0).div_euclid(s).min(hi[a]));
                for z in blo[2]..=bhi[2] { for y in blo[1]..=bhi[1] { for x in blo[0]..=bhi[0] {
                    let q = [x, y, z];
                    if !inside(q) || solid_at(q) || occupied.contains(&q) { continue }
                    let reach = depth_into(&boxes, q);
                    if !reach.over_um(2000) { continue }
                    // How far the two are in each other already in this
                    // cell (the solver's doing: a light piece pressed under
                    // a heavy one): the deepest the other's collider is in
                    // those of this one's cells' boxes that are in the cell.
                    // Squared up, its matter there may be at most 2 mm
                    // deeper in it than that. Per cell, so an overlap at one
                    // corner licenses nothing elsewhere; and a piece let go
                    // again from these cells starts as their boxes, the
                    // overlap in each what it was placed with, so settling
                    // over and over can't deepen it.
                    let mut here = crate::support::Depth::NONE;
                    for a in mine.iter().filter(|a| depth_into(&[**a], q) > crate::support::Depth::NONE) {
                        for b in &boxes { let (d, _) = crate::support::depth_between(a, b); if d > here { here = d } }
                    }
                    if reach.over_um(here.floor_um() + 2000) { if o.asleep.is_some() { reached_asleep.insert(q); } else { reached_moving.insert(q); } }
                }}}
            }
        }
        let moving: std::collections::BTreeSet<[i64; 3]> = self.pieces.iter().filter(|o| !o.ready && o.asleep.is_none()).flat_map(|o| cells_at(w, self.physics.bodies[o.handle].position(), &o.cells).into_iter().map(|c| c.0.map(|v| v as i64))).chain(reached_moving.iter().copied()).chain(self.taken_for_test.iter().copied()).collect();
        let occupied: std::collections::BTreeSet<[i64; 3]> = occupied.into_iter().chain(reached_asleep).chain(reached_moving).collect();
        let free = |q: [i64; 3]| inside(q) && !solid_at(q) && !occupied.contains(&q);
        // Where it lies, in cells: each cell's centre.
        let at: Vec<[f32; 3]> = p.cells.iter().map(|(off, _)| { let a = pose * Vector::new((off[0] as f32 + 0.5) * CELL_M, (off[1] as f32 + 0.5) * CELL_M, (off[2] as f32 + 0.5) * CELL_M); [a.x / CELL_M, a.y / CELL_M, a.z / CELL_M] }).collect();
        // The block's offset: within a cell of where it lies; on something
        // (a cell of its bottom over solid), then the fewest cells it can't
        // have, then nearest to where its cells lie, then lowest.
        let mean = |v: &dyn Fn(usize) -> f32| (0..p.cells.len()).map(v).sum::<f32>() / p.cells.len() as f32;
        let d0 = [0usize, 1, 2].map(|a| (mean(&|k| at[k][a]) - mean(&|k| block[k][a] as f32 + 0.5)).floor() as i64);
        let mut best: Option<((bool, usize, i64, i64, [i64; 3]), [i64; 3], [i64; 3])> = None;
        let own: std::collections::BTreeSet<[i64; 3]> = block.iter().copied().collect();
        // (A hot piece may go two cells out: see `heat_reach2`.)
        let (lo, hi) = if p.heated { (-2i64, 2i64) } else { (-1, 1) };
        let (lxy, hxy) = if p.heated { (-1i64, 2i64) } else { (0, 1) };
        for dz in lo..=hi { for dy in lxy..=hxy { for dx in lxy..=hxy {
            let mut d = [d0[0] + dx, d0[1] + dy, d0[2] + dz];
            // Inside the box's sides (a piece settling across one, its
            // centre of mass inside, comes in by the smallest shift).
            for a in 0..2 {
                let lo = block.iter().map(|q| q[a] + d[a]).min().unwrap();
                let hi = block.iter().map(|q| q[a] + d[a]).max().unwrap();
                if lo < 0 { d[a] -= lo } else if hi > dims[a] - 1 { d[a] -= hi - (dims[a] - 1) }
            }
            let cells: Vec<[i64; 3]> = block.iter().map(|q| [q[0] + d[0], q[1] + d[1], q[2] + d[2]]).collect();
            if cells.iter().any(|q| q[2] < 0) { continue }
            // Its bottom cells over something solid: at least one, and as
            // many as can be (the footprint it bears on most fully, not a
            // corner of it).
            let on = cells.iter().any(|q| !own.contains(&[q[0] - d[0], q[1] - d[1], q[2] - d[2] - 1]) && (q[2] == 0 || solid_at([q[0], q[1], q[2] - 1])));
            let misses = cells.iter().filter(|q| !free(**q)).count();
            let dist: f32 = cells.iter().zip(&at).map(|(q, a)| (0..3).map(|i| (q[i] as f32 + 0.5 - a[i]).powi(2)).sum::<f32>()).sum();
            let key = (!on, misses, (dist * 1000.0) as i64, d[2], [d[1], d[0], 0]);
            if best.as_ref().is_none_or(|b| key < b.0) { best = Some((key, d, [dx, dy, dz])) }
        }}}
        let Some((key, d, step)) = best else { return Some(self.unfit_or_wake(w, books, p, &pose)) };
        // How far settling it there moves a point of it along any axis, at
        // the most: each corner of each of its cells, from where it lies to
        // where the squared block, at the offset picked, puts it (#52).
        // Past half a cell, it sleeps where it lies instead: the grid would
        // show it somewhere it isn't. (A hot
        // piece with something in it to burn still goes into the grid, to
        // burn there; one with nothing to burn, a soil wall on burning
        // grass, sleeps as a body like any other, kept from trying again
        // until what holds it changes: squared in, it would only be let go
        // again from where it floats, and fall, and be hot again.)
        let moved = square_move_um(&pose, &p.cells, &block, &q, d);
        self.max_square_move_um = self.max_square_move_um.max(moved as u64);
        let burns = p.cells.iter().any(|(_, c)| c.solid[crate::cell::VOLATILE].0 > 0 || c.solid[crate::cell::CHAR].0 > 0);
        // (A piece that has used up its `MAX_TIPS` turns is the tip rule's
        // backstop: it goes into the grid as before, held or not.)
        if moved > MAX_SQUARE_MOVE_UM && !(p.heated && burns) && p.tips < MAX_TIPS {
            // Not held where it lies (what it lay on settled elsewhere or
            // was itself refused this step): back to the solver, to come to
            // its decision again where it ends up.
            let at = cells_at(w, &pose, &p.cells);
            if !holds_at(w, &self.unheld, &self.sleeping_cells(), &at, &pose, &p.cells, &self.sleeping_boxes(Some(p.id))) {
                p.still = 0;
                p.waits = 0;
                p.heated = false;
                self.far_unheld += 1;
                return Some(p);
            }
            // Not while a moving piece is more than PUSH_UM into it: it
            // waits for it to move off, MAX_WAITS steps at most.
            if p.waits < MAX_WAITS && self.pressed_by_moving(&pose, &p.cells, p.id) { p.waits += 1; return Some(p) }
            if self.in_batch_cells(w, &pose, &p.cells) { return Some(self.batch_wake(p)) }
            self.far_slept += 1;
            return Some(self.sleep_where_it_lies(w, books, p, &pose));
        }
        let shift_xy = [d[0] - (d0[0]), d[1] - (d0[1])];
        // Past the usual offsets (a hot piece only; a shift in from past
        // the box's side isn't one).
        if !(0..=1).contains(&step[0]) || !(0..=1).contains(&step[1]) || step[2].abs() > 1 { self.heat_reach2 += 1 }
        if shift_xy[0].abs() > 1 || shift_xy[1].abs() > 1 {
            self.clamps += 1;
            self.max_clamp = self.max_clamp.max((shift_xy[0].abs().max(shift_xy[1].abs()) - 1) as u64);
        }
        // Each cell in its place, or one face neighbour (up first) if that
        // is taken; a piece that doesn't fit so waits a step, and after
        // `MAX_WAITS` steps goes to the first free cells up (the backstop).
        let mut plan: Vec<[i64; 3]> = Vec::with_capacity(block.len());
        let mut mine = std::collections::BTreeSet::new();
        let mut over = false;
        // The block's places that aren't solid: a cell moved off its own
        // place goes only to a neighbour of one of these (never through a
        // wall or the ground to the far side of it).
        let open: std::collections::BTreeSet<[i64; 3]> = block.iter().map(|q0| [q0[0] + d[0], q0[1] + d[1], q0[2] + d[2]]).filter(|q| inside(*q) && !solid_at(*q)).collect();
        let reachable = |r: [i64; 3]| open.contains(&r) || [[1i64, 0, 0], [-1, 0, 0], [0, 1, 0], [0, -1, 0], [0, 0, 1], [0, 0, -1]].iter().any(|o| open.contains(&[r[0] + o[0], r[1] + o[1], r[2] + o[2]]));
        for q0 in &block {
            let q = [q0[0] + d[0], q0[1] + d[1], q0[2] + d[2]];
            let order = [[0i64, 0, 0], [0, 0, 1], [-1, 0, 0], [1, 0, 0], [0, -1, 0], [0, 1, 0]];
            match order.iter().map(|o| [q[0] + o[0], q[1] + o[1], q[2] + o[2]]).find(|r| free(*r) && !mine.contains(r) && (*r == q || reachable(*r))) {
                Some(r) => { mine.insert(r); plan.push(r) }
                None => { over = true; break }
            }
        }
        let near_moving = over && block.iter().any(|q0| { let q = [q0[0] + d[0], q0[1] + d[1], q0[2] + d[2]]; [[0i64, 0, 0], [0, 0, 1], [-1, 0, 0], [1, 0, 0], [0, -1, 0], [0, 1, 0]].iter().any(|o| moving.contains(&[q[0] + o[0], q[1] + o[1], q[2] + o[2]])) });
        // Leaves and grass alight aren't one block: with no room for them as one they come
        // apart, each cell to the nearest dry, free place with something under it. (Those that
        // end up side by side hold together again, as any do.)
        // (A big heap, a whole crown, sheds its lowest few at a time, so that the air they put
        // out of their places spreads before the next: `shed`.)
        let soft = foliage(&p);
        let mut apart = false;
        if let Some((_, to)) = &self.shedding {
            (plan, over, apart) = (to.clone(), false, true);
        } else if over && !near_moving && p.heated && burns && soft {
            let dry = |q: [i64; 3]| free(q) && w.try_idx(q[0] as usize, q[1] as usize, q[2] as usize).is_some_and(|i| w.cells[i].water.0 == 0 && w.cells[i].ice.0 == 0);
            let leafy = |q: [i64; 3]| { let s = w.get(q[0] as usize, q[1] as usize, q[2] as usize).substance; s == GRASS || s == LEAVES };
            let to = come_apart(&at, dims, &dry, &solid_at, &leafy);
            if to.len() == p.cells.len() {
                (over, apart) = (false, true);
                plan = vec![[0; 3]; to.len()];
                for (k, r) in to { plan[k] = r }
            } else if !to.is_empty() {
                let some = to.into_iter().collect();
                return self.shed(w, books, p, &pose, &some);
            } else {
                p = match self.no_place(w, books, p, &pose, &at, &dry) { Ok(back) => return back, Err(p) => p };
            }
        }
        // (One with something moving by it, a leaf of its own on the way down perhaps, sleeps
        // on, and tries again.)
        if over && near_moving && p.heated && burns && soft {
            p.heated = false;
            return Some(self.sleep_where_it_lies(w, books, p, &pose));
        }
        if over {
            // Blocked by a piece still moving: wait for it. At rest among
            // things at rest that leave it no room: asleep where it lies.
            if !near_moving {
                // A hot one with something to burn, lying in grass or fallen leaves: they are
                // pushed out of its place, and it tries once more.
                if p.heated && burns && !self.cleared && self.push_litter_aside(w, books, &mut p, &block, d0, &at, &occupied) {
                    self.cleared = true;
                    let left = self.settle(w, books, p);
                    self.cleared = false;
                    return left;
                }
                return Some(self.unfit_or_wake(w, books, p, &pose));
            }
            if p.waits < MAX_WAITS { p.waits += 1; return Some(p) }
        }
        let _ = key;
        self.snaps += 1;
        self.max_snap = self.max_snap.max(snap);
        let mut placed: Vec<([usize; 3], Cell)> = Vec::new();
        let mut taken: std::collections::BTreeSet<[usize; 3]> = occupied.iter().filter(|q| inside(**q)).map(|q| q.map(|v| v as usize)).collect();
        let mut blocked = false;
        let mut gw = 0f64;
        for (k, (_, c)) in p.cells.iter().enumerate() {
            let mut q = if over { let r = block[k]; [(r[0] + d[0]).clamp(0, dims[0] - 1) as usize, (r[1] + d[1]).clamp(0, dims[1] - 1) as usize, (r[2] + d[2]).clamp(0, dims[2] - 1) as usize] } else { plan[k].map(|v| v as usize) };
            if over {
                // The backstop: this place, or the first free one above it
                // past cells other pieces are taking, never through a solid.
                while q[2] + 1 < w.nz && taken.contains(&q) && !solid_at(q.map(|v| v as i64)) { q[2] += 1 }
                if taken.contains(&q) || solid_at(q.map(|v| v as i64)) { blocked = true; break }
            }
            taken.insert(q);
            placed.push((q, *c));
        }
        // Nowhere to put it: asleep where it lies.
        if blocked { return Some(self.unfit_or_wake(w, books, p, &pose)) }
        let raw: Vec<[i64; 3]> = block.iter().map(|q| [q[0] + d[0], q[1] + d[1], q[2] + d[2]]).collect();
        // Squared, it rests on something: a cell of its bottom over solid.
        let spots_all: std::collections::BTreeSet<[usize; 3]> = placed.iter().map(|(q, _)| *q).collect();
        // (On the grid, or on another piece: one asleep, still moving, or
        // settling after it this step.)
        let others: std::collections::BTreeSet<[i64; 3]> = self.pieces.iter().flat_map(|o| {
            let pose = *self.physics.bodies[o.handle].position();
            o.cells.iter().map(move |(off, _)| { let a = pose * Vector::new((off[0] as f32 + 0.5) * CELL_M, (off[1] as f32 + 0.5) * CELL_M, (off[2] as f32 + 0.5) * CELL_M); [(a.x / CELL_M).floor() as i64, (a.y / CELL_M).floor() as i64, (a.z / CELL_M).floor() as i64] })
        }).collect();
        // Placed resting on nothing (squared up over a gap it was wedged
        // in): it can't go into the grid here; asleep where it lies.
        if !placed.iter().any(|(q, _)| q[2] == 0 || (!spots_all.contains(&[q[0], q[1], q[2] - 1]) && (solid_at([q[0] as i64, q[1] as i64, q[2] as i64 - 1]) || others.contains(&[q[0] as i64, q[1] as i64, q[2] as i64 - 1])))) {
            // (Leaves alight fall instead.)
            if p.heated && burns && soft {
                let dry = |q: [i64; 3]| free(q) && w.try_idx(q[0] as usize, q[1] as usize, q[2] as usize).is_some_and(|i| w.cells[i].water.0 == 0 && w.cells[i].ice.0 == 0);
                p = match self.no_place(w, books, p, &pose, &at, &dry) { Ok(back) => return back, Err(p) => p };
            }
            return Some(self.unfit_or_wake(w, books, p, &pose));
        }
        // A cell of the piece with none of the piece beside it (it lands
        // unbonded) comes to rest on what is below it: rounded to the grid
        // over a gap, it would stay there in the air (the structure check
        // leaves loose matter that touches nothing where it is).
        let spots: std::collections::BTreeSet<[usize; 3]> = placed.iter().map(|(q, _)| *q).collect();
        let alone = |q: &[usize; 3]| (0..3).all(|a| [-1i64, 1].iter().all(|&d| {
            let mut r = q.map(|v| v as i64);
            r[a] += d;
            r[a] < 0 || !spots.contains(&r.map(|v| v as usize))
        }));
        let lone: Vec<usize> = (0..placed.len()).filter(|&k| alone(&placed[k].0)).collect();
        for k in lone {
            let mut q = placed[k].0;
            taken.remove(&q);
            let free = |r: &[usize; 3], taken: &std::collections::BTreeSet<[usize; 3]>| !taken.contains(r) && !(w.get(r[0], r[1], r[2]).substance != NONE && w.get(r[0], r[1], r[2]).solid_mass().0 > 0);
            while q[2] > 0 && free(&[q[0], q[1], q[2] - 1], &taken) { q[2] -= 1 }
            taken.insert(q);
            placed[k].0 = q;
        }
        // Every cell back, each in a cell of its own (or, if not, asleep
        // where it lies).
        if placed.iter().map(|(q, _)| *q).collect::<std::collections::BTreeSet<_>>().len() != p.cells.len() { return Some(self.unfit_or_wake(w, books, p, &pose)) }
        // Water where a cell settles goes into its pores up to what they
        // hold (`Cell::water_capacity`); the rest is displaced into open
        // cells round it (see `displace`). With no room for it within
        // `DISPLACE_REACH` cells, the piece can't go in here: asleep where
        // it lies.
        let spots_now: std::collections::BTreeSet<[usize; 3]> = placed.iter().map(|(q, _)| *q).collect();
        // (Air put out by leaves a heap sheds may go where the rest of the heap still lies: it
        // lies in air.)
        if let Some(rest) = self.shedding.as_ref().and_then(|s| self.pieces.iter().find(|o| o.id == s.0)) {
            for q in &rest.asleep.as_ref().expect("the rest lies there").map { if !spots_now.contains(q) { taken.remove(q); } }
        }
        let Some((moves, air_moves)) = displace(w, &placed.iter().enumerate().map(|(k, (q, _))| (*q, p.cells[k].1)).collect::<Vec<_>>(), &taken, &spots_now, if apart { APART_AIR } else { AIR_REACH }) else { return Some(self.unfit_or_wake(w, books, p, &pose)) };
        // Counted only once the piece really goes into the grid here.
        if over { self.forced += 1 }
        if apart { self.came_apart += 1 }
        self.water_displaced += moves.iter().map(|m| m.iter().map(|d| d.1).sum::<i64>()).sum::<i64>();
        // Cells not in their own place.
        for (k, (q, _)) in placed.iter().enumerate() {
            let own = raw[k];
            let d = (q[2] as i64 - own[2]).unsigned_abs() + (q[0] as i64 - own[0]).unsigned_abs() + (q[1] as i64 - own[1]).unsigned_abs();
            if d > 0 && !apart {
                self.displaced += 1;
                self.max_displace = self.max_displace.max(d);
            }
        }
        // Work done by gravity from where it started to where its cells lie.
        let mut m_total = 0f64;
        let mut mz = 0f64;
        for (q, c) in &placed {
            let m = (c.solid_mass().0 + c.water.0 + c.ice.0) as f64 * 1e-9;
            m_total += m;
            mz += m * (q[2] as f64 + 0.5) * CELL_M as f64;
        }
        if m_total > 0.0 { gw = m_total * G as f64 * (p.start_z as f64 - mz / m_total) * 1e6 }
        let gw = gw.round() as i64;
        books.gravity_work += (gw - p.gravity_work) as i128;
        // Its motion and the last of the fall become heat in its cells.
        heat_cells(&mut p.cells, gw - p.gravity_work + p.kinetic);
        p.kinetic = 0;
        // The cells' heat was updated above; place the updated cells.
        for (k, (q, _)) in placed.iter().enumerate() {
            let mut c = p.cells[k].1;
            // The air and water that were there go into the piece's pores
            // (with their heat).
            let there = *w.get(q[0], q[1], q[2]);
            // What is displaced takes its share of the water's heat (an open
            // water cell's water keeps it in `solid_energy` and `skin`, by
            // heat capacity with any ice there); the last cell it goes to
            // takes the remainder, so it sums exactly.
            let out: i64 = moves[k].iter().map(|d| d.1).sum();
            let (mut se_out, mut sk_out) = (0i64, 0i64);
            if out > 0 {
                use crate::substance::{ICE_SPECIFIC_HEAT, WATER_SPECIFIC_HEAT};
                let part = out as i128 * WATER_SPECIFIC_HEAT.0 as i128;
                let of = there.water.0 as i128 * WATER_SPECIFIC_HEAT.0 as i128 + there.ice.0 as i128 * ICE_SPECIFIC_HEAT.0 as i128;
                se_out = (there.solid_energy.0 as i128 * part / of) as i64;
                sk_out = (there.skin.0 as i128 * part / of) as i64;
                let (mut se_left, mut sk_left, mut m_left) = (se_out, sk_out, out);
                for (i, (r, m)) in moves[k].iter().enumerate() {
                    let (se, sk) = if i + 1 == moves[k].len() { (se_left, sk_left) } else {
                        ((se_out as i128 * *m as i128 / out as i128) as i64, (sk_out as i128 * *m as i128 / out as i128) as i64)
                    };
                    let d = w.get_mut(r[0], r[1], r[2]);
                    d.water.0 += *m;
                    d.solid_energy.0 += se;
                    d.skin.0 += sk;
                    se_left -= se; sk_left -= sk; m_left -= *m;
                }
                debug_assert_eq!((se_left, sk_left, m_left), (0, 0, 0));
            }
            for g in 0..c.gas.len() { c.gas[g] += there.gas[g] }
            c.water.0 += there.water.0 - out;
            // Ice there goes into the pores too (`displace` found it room).
            // (Its chemical energy rounds down in each cell: the odd µJ is heat.)
            let chem = |ice: Mass| crate::substance::ice_chemical(ice).0;
            let odd = chem(c.ice) + chem(there.ice) - chem(c.ice + there.ice);
            c.ice += there.ice;
            c.energy += there.energy;
            // The water it took in joins its surface and core as their
            // capacities share it (`Cell::skin_capacity`: a fixed share of
            // the solid's, water and all), at the water's own temperature.
            // (All into the core, a tuft landing in a pool had a core near
            // 7 000 °C and a surface near no heat at all: WO31 bug 27.)
            let e_in = (there.solid_energy.0 - se_out) as i128 + (there.skin.0 - sk_out) as i128 + odd as i128;
            let (cs, cc) = (c.skin_capacity(&w.subs).0.max(0) as i128, c.core_capacity(&w.subs).0.max(0) as i128);
            let to_skin = if cs + cc > 0 { (e_in * cs / (cs + cc)) as i64 } else { 0 };
            c.skin.0 += to_skin;
            c.solid_energy.0 += e_in as i64 - to_skin;
            c.nuclear += there.nuclear;
            c.flame += there.flame;
            c.bonds = 0;
            c.living = false; // torn from its plant
            // (What it took in freezes in a cold piece's pores, or thaws its ice.)
            crate::chem::freeze_and_melt(&mut c, &w.subs);
            w.set(q[0], q[1], q[2], c);
            self.batch_cells.insert(*q);
        }
        // The air put out of its place moves on with its heat: from each cell it leaves, each of
        // its gases and its energy in proportion, together, and shared out as `displace_air`
        // found, the last cell taking the remainder, so it sums exactly.
        for m in &air_moves {
            let (mut gas, mut heat) = ([0i64; GASES], 0i64);
            for (q, out) in &m.from {
                let s = w.get_mut(q[0], q[1], q[2]);
                let (all, out) = (s.gas_mass().0 as i128, *out as i128);
                for k in 0..GASES { let v = (s.gas[k].0 as i128 * out / all) as i64; s.gas[k].0 -= v; gas[k] += v }
                let v = (s.energy.0 as i128 * out / all) as i64;
                s.energy.0 -= v;
                heat += v;
            }
            self.gas_displaced += gas.iter().sum::<i64>();
            let total: i128 = m.to.iter().map(|t| t.1 as i128).sum();
            let (all_gas, all_heat) = (gas, heat);
            for (i, (t, share)) in m.to.iter().enumerate() {
                let part = |all: i64, left: i64| if i + 1 == m.to.len() { left } else { (all as i128 * *share as i128 / total) as i64 };
                let d = w.get_mut(t[0], t[1], t[2]);
                for k in 0..GASES { let v = part(all_gas[k], gas[k]); d.gas[k].0 += v; gas[k] -= v }
                let v = part(all_heat, heat);
                d.energy.0 += v;
                heat -= v;
            }
        }
        // Cells of the piece that lie next to each other stay joined.
        let spots: std::collections::BTreeSet<[usize; 3]> = placed.iter().map(|(q, _)| *q).collect();
        for q in &spots {
            let a = w.get(q[0], q[1], q[2]).substance;
            let mut bits = 0;
            for (axis, bit) in [(0usize, BOND_X), (1, BOND_Y), (2, BOND_Z)] {
                let mut r = *q;
                r[axis] += 1;
                if spots.contains(&r) && natural_bonds(a, w.get(r[0], r[1], r[2]).substance) { bits |= bit }
            }
            w.get_mut(q[0], q[1], q[2]).bonds = bits;
        }
        // Settled (see `settled`), unless squared in by heat.
        if !p.heated {
            let mut here: Vec<[usize; 3]> = placed.iter().map(|(q, _)| *q).collect();
            here.sort_unstable();
            let a = around(w, &here);
            self.settled.retain(|r| r.cells != here);
            let map: Vec<([usize; 3], [i32; 3])> = placed.iter().enumerate().map(|(k, (q, _))| (*q, p.cells[k].0)).collect();
            self.settled_at.insert(here.clone(), w.tick);
            self.settled.push(Settled { cells: here, around: a, rest: Some(RestPose::of(&pose, map)) });
        }
        self.physics.bodies.remove(p.handle, &mut self.physics.islands, &mut self.physics.colliders, &mut self.physics.impulse_joints, &mut self.physics.multibody_joints, &mut self.physics.soft_bodies, true);
        self.dirty = true;
        None
    }

    /// The cell (of the box) a point lies in, as a settling piece maps its
    /// cells to the grid.
    pub fn cell_of(p: [f32; 3]) -> [usize; 3] { p.map(|v| (v / CELL_M).floor().max(0.0) as usize) }

    /// Every cell in flight, for the books and for drawing: (world position
    /// of the cell's centre in metres, rotation as a quaternion [x, y, z, w], cell).
    pub fn cells(&self) -> impl Iterator<Item = ([f32; 3], [f32; 4], &Cell)> + '_ {
        self.pieces.iter().flat_map(move |p| {
            let pose = *self.physics.bodies[p.handle].position();
            p.cells.iter().map(move |(off, c)| {
                let local = Vector::new((off[0] as f32 + 0.5) * CELL_M, (off[1] as f32 + 0.5) * CELL_M, (off[2] as f32 + 0.5) * CELL_M);
                let at = pose * local;
                let r = pose.rotation;
                ([at.x, at.y, at.z], [r.x, r.y, r.z, r.w], c)
            })
        })
    }
}

/// A piece about to fall asleep more than REST_UM into the ground (Rapier
/// rests a small piece up to about 2 mm in): the pose straight above, just
/// out of it, if that is at most PUSH_UM up and leaves it no more than
/// REST_UM into the ground or any sleeping piece (`sleepers`).
fn lift_to_rest(w: &World, skip: &std::collections::BTreeSet<[usize; 3]>, pose: &Pose, cells: &[([i32; 3], Cell)], sleepers: &[&Vec<[crate::support::P3; 8]>]) -> Option<Pose> {
    let d = depth_in_solid(w, skip, pose, cells, false);
    if !d.over_um(REST_UM as u64) || d.over_um(PUSH_UM as u64) { return None }
    let up = Pose::from_parts(pose.translation + Vector::Z * ((d.um() + 50.0) as f32 * 1e-6), pose.rotation);
    if depth_in_solid(w, skip, &up, cells, false).over_um(REST_UM as u64) { return None }
    let me = piece_boxes(&up, cells, false);
    if sleepers.iter().any(|o| depth_among(&me, o).over_um(REST_UM as u64)) { return None }
    Some(up)
}

/// A body's kinetic energy, J, at the piece's own mass (`mass`, kg). Its
/// colliders are never lighter than 1 kg/m³ (Rapier needs a mass), so a
/// piece of a microgram's speck moved as a gram: its motion took ~300 µJ a
/// tick from heat its 1 µg couldn't hold (WO31 bug 17). Scaled where that
/// floor makes the body more than 0.1 % heavier than its matter; elsewhere
/// (the floor not reached) Rapier's own figure, unchanged.
fn real_kinetic(b: &rapier3d::dynamics::RigidBody, mass: f32) -> f32 {
    let (ke, m) = (b.kinetic_energy(), b.mass());
    if m > mass * 1.001 && m > 0.0 { ke * (mass / m) } else { ke }
}

/// What gravity has done on a piece whose middle is now at `z`, µJ.
fn gravity_to(p: &Piece, z: f32) -> i64 { (p.mass * G * (p.start_z - z) * 1e6).round() as i64 }

/// A piece's gravity work booked again where it lies now (after a move
/// outside the solver): the change becomes heat in its cells, as each step's
/// does.
fn rebook_gravity(p: &mut Piece, z: f32, books: &mut Books) {
    let gw = gravity_to(p, z);
    let dgw = gw - p.gravity_work;
    books.gravity_work += dgw as i128;
    heat_cells(&mut p.cells, dgw);
    p.gravity_work = gw;
}

/// Lifts the cell at `q` out of the grid into a piece: its solid and water, with the air shut in
/// its pores. The space it leaves fills with air from the surroundings.
///
/// Air that blows through a cell (grass, leaves, twigs: `Cell::permeable`) isn't the piece's: it
/// stays where it is, whatever gas and heat it holds, and only the room the solid and water leave
/// fills from outside. (Such a cell used to take its litre of air along, and bring it down with
/// it: bug 28.)
fn lift_out(w: &mut World, q: [usize; 3], tally: &mut Tally) -> Cell {
    let mut c = *w.get(q[0], q[1], q[2]);
    let (mut left, mut ml) = (Cell::default(), CELL_VOLUME_ML);
    if c.permeable(&w.subs) {
        ml -= c.gas_volume_ml(&w.subs);
        left = Cell { gas: c.gas, energy: c.energy, flame: c.flame, lit: c.lit, ..left };
        (c.gas, c.energy, c.flame) = ([Mass::ZERO; GASES], Energy::ZERO, Energy::ZERO);
    }
    let part = |v: i64| (v as i128 * ml as i128 / CELL_VOLUME_ML as i128) as i64;
    let outside = w.outside_air;
    for k in 0..GASES { let v = part(outside.gas[k].0); left.gas[k].0 += v; tally.gas_in[k] += v }
    let v = part(outside.energy.0);
    left.energy.0 += v;
    tally.energy_in += v;
    w.set(q[0], q[1], q[2], left);
    c
}

/// Add (or, rarely, take) heat across a piece's cells by mass, exactly: the
/// last cell with mass takes the remainder. A piece with no mass at all gets
/// it in its gas.
fn heat_cells(cells: &mut [([i32; 3], Cell)], energy: i64) {
    if cells.is_empty() || energy == 0 { return }
    // Into the solid it holds, by each cell's mass (solid and water), so
    // they warm (or cool) alike. Not into a cell with none: an air cell in
    // a falling tree took an equal share as solid heat it can't hold, and
    // went to −0.28 J (WO31 bug 17). A piece with no solid at all: its air.
    let mass = |c: &Cell| (c.solid_mass().0 + c.water.0 + c.ice.0).max(0) as i128;
    let total: i128 = cells.iter().map(|(_, c)| mass(c)).sum();
    if total == 0 {
        let n = cells.len() as i64;
        let each = energy / n;
        for (_, c) in cells.iter_mut() { c.energy += Energy(each) }
        cells.last_mut().unwrap().1.energy += Energy(energy - each * n);
        return;
    }
    let (mut given, mut last) = (0i64, 0);
    for (k, (_, c)) in cells.iter_mut().enumerate() {
        let m = mass(c);
        if m == 0 { continue }
        let share = (energy as i128 * m / total) as i64;
        c.solid_energy += Energy(share);
        given += share;
        last = k;
    }
    cells[last].1.solid_energy += Energy(energy - given);
}

/// Where a piece's cells lie in the grid at `pose` (box cells, rounded as
/// [`Bodies::settle`] rounds them), with each cell's mass (µg).
fn cells_at(w: &World, pose: &Pose, cells: &[([i32; 3], Cell)]) -> Vec<([usize; 3], i64)> {
    cells.iter().map(|(off, c)| {
        let at = *pose * Vector::new((off[0] as f32 + 0.5) * CELL_M, (off[1] as f32 + 0.5) * CELL_M, (off[2] as f32 + 0.5) * CELL_M);
        let q = [(at.x / CELL_M).floor().max(0.0) as usize, (at.y / CELL_M).floor().max(0.0) as usize, (at.z / CELL_M).floor().max(0.0) as usize];
        ([q[0].min(w.nx - 1), q[1].min(w.ny - 1), q[2].min(w.nz - 1)], c.solid_mass().0 + c.water.0 + c.ice.0)
    }).collect()
}

/// How far (in steps from cell to open cell) water a settling piece
/// displaces may go.
const DISPLACE_REACH: usize = 4;
/// And the air, cells: as far as it may be from where a cell of the piece was at the start of the
/// step (`settle` puts a hot one up to two cells off, and each of its cells up to one further) and
/// still be air the levels take note of (`Levels::note_air`: a brick) \[U\].
const AIR_REACH: usize = crate::world::B - 3;
/// How far past the open air's density displaced air presses the cells it goes into, while
/// there is room for it in reach: a tenth more \[U\]. (Sound would spread it over 17 m in a tick.)
const AIR_PRESSED_PERMILLE: i128 = 1_100;

/// How much of the water where a cell settles its pores take in: what they have room for. None
/// if with it the cell would still be past water's critical point, where nothing is liquid: steam
/// comes off its face, and keeps the water out (a stone at 900 °C landed in a river, its pores
/// filled, and the 10 g were liquid at the stone's own heat, 881 °C, till the next tick's boiling:
/// bug 108). Below that the water is shut in under its steam, and boils as fast as that leaves.
///
/// Ice there doesn't make way: it goes into the pores first, and the water into what room is
/// left. None if it can't go in, for want of room or because it would be past the critical point
/// there: the piece then lies on it till it melts.
fn soaks_up(c: &Cell, there: &Cell, subs: &[crate::substance::Substance]) -> Option<i64> {
    use crate::substance::{ICE_SPECIFIC_HEAT, WATER_SPECIFIC_HEAT};
    let room = c.water_capacity(subs).0 - c.water.0 - c.ice.0 - there.ice.0;
    if there.ice.0 > 0 && room < 0 { return None }
    let m = room.clamp(0, there.water.0);
    if m == 0 && there.ice.0 == 0 { return Some(0) }
    let of = |water: i64| Mass(water) * WATER_SPECIFIC_HEAT + there.ice * ICE_SPECIFIC_HEAT;
    let past = |m: i64| {
        let heat = c.solid_energy.0 as i128 + c.skin.0 as i128 + (there.solid_energy.0 as i128 + there.skin.0 as i128) * of(m).0 as i128 / of(there.water.0).0 as i128;
        heat > ((c.solid_capacity(subs) + of(m)) * crate::tables::CRITICAL).0 as i128
    };
    if !past(m) { Some(m) } else if there.ice.0 > 0 && past(0) { None } else { Some(0) }
}

/// Where the water goes that a settling piece's cells displace: for each
/// cell (`at`, the piece's cell `c`), the water there beyond what its pores
/// take in (`soaks_up`), as (open cell, mass) shares. It goes into open cells (no solid,
/// no piece, not one of the cells settling) round it, up first, then
/// −x, +x, −y, +y, never down, each filled to its room (a whole cell of
/// water), out from those cells in the same order, at most
/// `DISPLACE_REACH` steps; and what is left, so many steps from any cell of
/// the piece that touches it, past the others. None if it can't all go, or if ice there can't
/// go into the pores (a stone lies on a frozen puddle).
///
/// The water's lift (a cell up, at most) isn't booked as work against
/// gravity, as no move of open water is today. If water's potential energy
/// is ever booked for open-water moves, this walk must change in the same
/// commit.
///
/// And where the air goes that they put out: see `displace_air` (at most `reach` steps).
fn displace(w: &World, at: &[([usize; 3], Cell)], taken: &std::collections::BTreeSet<[usize; 3]>, spots: &std::collections::BTreeSet<[usize; 3]>, reach: usize) -> Option<(Vec<Vec<([usize; 3], i64)>>, Vec<AirMove>)> {
    let (out, added) = displace_water(w, at, taken, spots, &mut 0)?;
    let water_of = |r: [usize; 3]| { let c = w.get(r[0], r[1], r[2]); c.water.0 + c.ice.0 + added.get(&r).copied().unwrap_or(0) };
    let air = displace_air(w, at, &out, &added.keys().copied().collect(), &water_of, taken, spots, reach)?;
    Some((out, air))
}

/// Where the water goes of [`displace`], and how much each open cell gets in all. `looked` counts
/// the cells it looks at.
#[allow(clippy::type_complexity)]
fn displace_water(w: &World, at: &[([usize; 3], Cell)], taken: &std::collections::BTreeSet<[usize; 3]>, spots: &std::collections::BTreeSet<[usize; 3]>, looked: &mut u64) -> Option<(Vec<Vec<([usize; 3], i64)>>, std::collections::BTreeMap<[usize; 3], i64>)> {
    let mut added: std::collections::BTreeMap<[usize; 3], i64> = Default::default();
    let mut out = Vec::with_capacity(at.len());
    let mut ways: Vec<WaysOut> = Vec::new();
    let open = |r: [usize; 3]| { let c = w.get(r[0], r[1], r[2]); c.substance == NONE && c.solid_mass().0 == 0 && !taken.contains(&r) && !spots.contains(&r) };
    for (q, c) in at {
        let there = w.get(q[0], q[1], q[2]);
        let mut excess = there.water.0 - soaks_up(c, there, &w.subs)?;
        let mut moves: Vec<([usize; 3], i64)> = Vec::new();
        let room = |r: [usize; 3], added: &std::collections::BTreeMap<[usize; 3], i64>| { let c = w.get(r[0], r[1], r[2]); (WATER_PER_CELL.0 - c.water.0 - c.ice.0 - added.get(&r).copied().unwrap_or(0)).max(0) };
        let mut give = |r: [usize; 3], excess: &mut i64, added: &mut std::collections::BTreeMap<[usize; 3], i64>| {
            let take = room(r, added).min(*excess);
            if take == 0 { return }
            match moves.iter_mut().find(|m| m.0 == r) { Some(m) => m.1 += take, None => moves.push((r, take)) }
            *added.entry(r).or_default() += take;
            *excess -= take;
        };
        // From the cell itself.
        let (mut front, mut seen) = (vec![*q], std::collections::BTreeSet::from([*q]));
        for _ in 0..DISPLACE_REACH {
            if excess == 0 { break }
            let mut next = Vec::new();
            for f in &front {
                for d in NOT_DOWN {
                    *looked += 1;
                    let Some(r) = step_to(w, *f, d) else { continue };
                    if !seen.insert(r) || !open(r) { continue }
                    give(r, &mut excess, &mut added);
                    next.push(r);
                }
            }
            front = next;
        }
        // And what finds no room so, from under the rest of the piece, out past its other cells.
        // (Under a wide piece on a puddle it had no way out, and the piece no place in the grid.)
        if excess > 0 {
            let k = ways.iter().position(|o| o.index.contains_key(q)).unwrap_or_else(|| { ways.push(WaysOut::new(w, *q, spots, &open, looked)); ways.len() - 1 });
            for layer in 0..DISPLACE_REACH {
                while excess > 0 {
                    let Some(r) = ways[k].nearest(w, *q, layer, &|r| room(r, &added) > 0, looked) else { break };
                    give(r, &mut excess, &mut added);
                }
            }
        }
        if excess > 0 { return None }
        out.push(moves);
    }
    Some((out, added))
}

/// The ways displaced water may go on from a cell, in order.
const NOT_DOWN: [[i64; 3]; 5] = [[0, 0, 1], [-1, 0, 0], [1, 0, 0], [0, -1, 0], [0, 1, 0]];

fn step_to(w: &World, f: [usize; 3], d: [i64; 3]) -> Option<[usize; 3]> {
    let r = [f[0] as i64 + d[0], f[1] as i64 + d[1], f[2] as i64 + d[2]];
    w.inside(r[0], r[1], r[2]).then(|| r.map(|v| v as usize))
}

/// The ways out from under a settling piece, past its own cells, for the water of any of them:
/// the piece's cells that touch one another, walked once.
///
/// Water goes to the nearest open cell with room, as a walk out from its own cell, step by step,
/// comes on them (up, −x, +x, −y, +y, down): the fewest steps through the piece, then the way
/// whose first step comes first in that order, then its second, and so on. Such a walk for each wet
/// cell took the square of their number (2.5 s for a slab of 32 x 32 on a puddle). Instead `far`
/// holds how far each cell is from a way out, at least. Room only ever goes, so that only grows: a
/// cell that proves farther is put up, for all that come after. (Learning real-time A*, Korf 1990.)
struct WaysOut {
    index: std::collections::BTreeMap<[usize; 3], usize>,
    /// Each cell, and which cells of the piece it touches.
    cells: Vec<([usize; 3], [Option<usize>; 6])>,
    /// The open cells round it by how many steps out they are, less one; and each one's number.
    layers: [Vec<[usize; 3]>; DISPLACE_REACH],
    layer_of: std::collections::BTreeMap<[usize; 3], usize>,
    /// For each number of steps out: how many cells of the piece there are, at least, between a
    /// cell and one with a way so far out to a cell with room; and open cells with none.
    far: [Vec<usize>; DISPLACE_REACH],
    shut: [std::collections::BTreeSet<[usize; 3]>; DISPLACE_REACH],
}

impl WaysOut {
    fn new(w: &World, q: [usize; 3], spots: &std::collections::BTreeSet<[usize; 3]>, open: &dyn Fn([usize; 3]) -> bool, looked: &mut u64) -> WaysOut {
        let mut o = WaysOut { index: [(q, 0)].into(), cells: vec![(q, [None; 6])], layers: Default::default(), layer_of: Default::default(), far: Default::default(), shut: Default::default() };
        let mut k = 0;
        while k < o.cells.len() {
            for (i, d) in NOT_DOWN.into_iter().chain([[0, 0, -1]]).enumerate() {
                *looked += 1;
                let Some(r) = step_to(w, o.cells[k].0, d) else { continue };
                if !spots.contains(&r) { continue }
                let n = *o.index.entry(r).or_insert(o.cells.len());
                if n == o.cells.len() { o.cells.push((r, [None; 6])) }
                o.cells[k].1[i] = Some(n);
            }
            k += 1;
        }
        let mut front: Vec<[usize; 3]> = o.cells.iter().map(|c| c.0).collect();
        for layer in 0..DISPLACE_REACH {
            let mut next = Vec::new();
            for f in &front {
                for d in NOT_DOWN {
                    *looked += 1;
                    let Some(r) = step_to(w, *f, d) else { continue };
                    if o.layer_of.contains_key(&r) || !open(r) { continue }
                    o.layer_of.insert(r, layer);
                    next.push(r);
                }
            }
            o.layers[layer] = next.clone();
            front = next;
        }
        o.far = std::array::from_fn(|_| vec![0; o.cells.len()]);
        o
    }

    /// The nearest open cell with room to the piece's cell `q`, of those `layer` + 1 steps out.
    fn nearest(&mut self, w: &World, q: [usize; 3], layer: usize, room: &dyn Fn([usize; 3]) -> bool, looked: &mut u64) -> Option<[usize; 3]> {
        // (While one has room, every cell of the piece has a way to it.)
        while let Some(r) = self.layers[layer].last() { *looked += 1; if room(*r) { break } self.layers[layer].pop(); }
        if self.layers[layer].is_empty() { return None }
        let mut way = vec![self.index[&q]];
        loop {
            let k = *way.last().expect("it starts at `q`");
            let far = self.far[layer][k];
            if far == 0 { if let Some(r) = self.out_from(w, self.cells[k].0, 0, layer, room, looked) { return Some(r) } }
            let mut least = usize::MAX;
            let mut on = None;
            for n in self.cells[k].1.into_iter().flatten() {
                *looked += 1;
                let f = self.far[layer][n];
                if f < far && on.is_none() { on = Some(n) }
                least = least.min(f);
            }
            if let Some(n) = on { way.push(n); continue }
            // It is farther than it was held to be: back to where the way came from.
            self.far[layer][k] = least.saturating_add(1);
            if way.len() > 1 { way.pop(); }
        }
    }

    /// The first cell with room `layer` + 1 steps out, by way of the open cells `step` + 1 steps
    /// out that touch `f`.
    fn out_from(&mut self, w: &World, f: [usize; 3], step: usize, layer: usize, room: &dyn Fn([usize; 3]) -> bool, looked: &mut u64) -> Option<[usize; 3]> {
        for d in NOT_DOWN {
            *looked += 1;
            let Some(r) = step_to(w, f, d) else { continue };
            if self.layer_of.get(&r) != Some(&step) || self.shut[layer].contains(&r) { continue }
            if step == layer { if room(r) { return Some(r) } } else if let Some(r) = self.out_from(w, r, step + 1, layer, room, looked) { return Some(r) }
            self.shut[layer].insert(r);
        }
        None
    }
}

/// Air put out of its place: how much leaves each cell (µg), and how much each open cell takes in.
struct AirMove { from: Vec<([usize; 3], i64)>, to: Vec<([usize; 3], i64)> }

/// Where the air goes that a settling piece, and the water it displaces, put out of their place.
///
/// One rule: what a cell's room (less its water) no longer holds at the open air's density goes
/// into the open space round it, shared by the room there. Cells that touch, of the piece and
/// under the water it pushed up, are one place, and their air goes as one (from inside a thick
/// block, out past its other cells). The space round it is what air reaches from there through
/// open cells, step by step, only as far as it takes for none to be pressed more than
/// `AIR_PRESSED_PERMILLE` past the open air (warm air presses as cold air of its volume would),
/// at most `reach` steps; each takes in proportion to what it has left up to that. With no room
/// enough so near, they share the rest by volume. Every machine walks it in the same order, and
/// the last cell takes the remainder.
///
/// (Each cell's air used to go on its own to the nearest open cell up to twice the open air's
/// density, then to the very nearest whatever that held: bugs 12, 28, 56 and 110.)
///
/// What a cell of the piece can't get rid of, shut in all round, stays in it. None if the air
/// where the water goes can't go anywhere but into twice its density or more.
#[allow(clippy::too_many_arguments)]
fn displace_air(w: &World, at: &[([usize; 3], Cell)], water_moves: &[Vec<([usize; 3], i64)>], wet: &std::collections::BTreeSet<[usize; 3]>, water_of: &dyn Fn([usize; 3]) -> i64, taken: &std::collections::BTreeSet<[usize; 3]>, spots: &std::collections::BTreeSet<[usize; 3]>, reach: usize) -> Option<Vec<AirMove>> {
    let open_air = w.outside_air.gas_mass().0 as i128; // µg in a whole cell of open air
    let open_t = w.outside_air.gas_temperature().0.max(1) as i128;
    // (As `Cell::gas_volume_ml`, with the water it will have: less what a living body fills.)
    let room = |share: Fraction, water: i64, filled: u8| Cell::beside_body((CELL_VOLUME_ML - (water / 1_000_000).min(CELL_VOLUME_ML) - share.of(CELL_VOLUME_ML)).max(0), filled) as i128;
    // What each cell has too much of.
    let mut excess: std::collections::BTreeMap<[usize; 3], i64> = Default::default();
    for r in wet {
        let c = w.get(r[0], r[1], r[2]);
        excess.insert(*r, (c.gas_mass().0 - (open_air * room(c.solid_share(&w.subs), water_of(*r), c.filled) / CELL_VOLUME_ML as i128) as i64).max(0));
    }
    for (k, (q, c)) in at.iter().enumerate() {
        let there = w.get(q[0], q[1], q[2]);
        let water = (c.water.0 + c.ice.0 + there.water.0 + there.ice.0 - water_moves[k].iter().map(|d| d.1).sum::<i64>()).max(0);
        excess.insert(*q, (c.gas_mass().0 + there.gas_mass().0 - (open_air * room(c.solid_share(&w.subs), water, there.filled) / CELL_VOLUME_ML as i128) as i64).max(0));
    }
    const ROUND: [[i64; 3]; 6] = [[0, 0, 1], [-1, 0, 0], [1, 0, 0], [0, -1, 0], [0, 1, 0], [0, 0, -1]];
    let beside = |f: [usize; 3], d: [i64; 3]| { let t = [f[0] as i64 + d[0], f[1] as i64 + d[1], f[2] as i64 + d[2]]; w.inside(t[0], t[1], t[2]).then(|| t.map(|v| v as usize)) };
    let mut out = Vec::new();
    let mut given: std::collections::BTreeMap<[usize; 3], i64> = Default::default();
    let mut placed = std::collections::BTreeSet::new();
    for first in excess.keys() {
        if !placed.insert(*first) { continue }
        // One place: the cells that touch.
        let mut place = vec![*first];
        let mut k = 0;
        while k < place.len() {
            for d in ROUND { if let Some(t) = beside(place[k], d) { if excess.contains_key(&t) && placed.insert(t) { place.push(t) } } }
            k += 1;
        }
        let total: i64 = place.iter().map(|q| excess[q]).sum();
        if total == 0 { continue }
        // The space round it: each cell with what it can take before it is pressed, and its
        // room; and apart, those another piece lies in or is falling through.
        let (mut free, mut lain_in): (Vec<([usize; 3], i64, i128)>, Vec<([usize; 3], i64, i128)>) = Default::default();
        let mut seen: std::collections::BTreeSet<[usize; 3]> = place.iter().copied().collect();
        let mut front = place.clone();
        let mut fits = 0i128;
        for _ in 0..reach {
            if fits >= total as i128 { break }
            let mut next = Vec::new();
            for f in &front {
                for d in ROUND {
                    let Some(t) = beside(*f, d) else { continue };
                    if !seen.insert(t) || w.try_idx(t[0], t[1], t[2]).is_none() { continue }
                    let c = w.get(t[0], t[1], t[2]);
                    if spots.contains(&t) { next.push(t); continue }
                    if !c.permeable(&w.subs) { continue }
                    next.push(t);
                    let ml = room(c.solid_share(&w.subs), if c.open_water() { water_of(t) } else { 0 }, c.filled);
                    if ml == 0 || excess.contains_key(&t) { continue }
                    let holds = c.gas_mass().0 as i128 * c.gas_temperature().0.max(0) as i128 / open_t + given.get(&t).copied().unwrap_or(0) as i128;
                    let takes = (open_air * ml * AIR_PRESSED_PERMILLE / 1_000 / CELL_VOLUME_ML as i128 - holds).max(0);
                    if taken.contains(&t) { lain_in.push((t, takes as i64, ml)) } else { fits += takes; free.push((t, takes as i64, ml)) }
                }
            }
            front = next;
        }
        if fits < total as i128 {
            free.extend(lain_in);
            // (And what room the water leaves where it goes: a pocket of air under a lake.)
            free.extend(place.iter().filter(|q| !spots.contains(*q)).map(|q| { let c = w.get(q[0], q[1], q[2]); (*q, 0, room(c.solid_share(&w.subs), water_of(*q), c.filled)) }).filter(|f| f.2 > 0));
        }
        let (fits, ml) = free.iter().fold((0i128, 0i128), |a, f| (a.0 + f.1 as i128, a.1 + f.2));
        let over = (total as i128 - fits).max(0);
        // Water isn't pushed in where the air it puts out would be pressed to more than twice the
        // open air's density.
        let by_water: i64 = place.iter().filter(|q| !spots.contains(*q)).map(|q| excess[q]).sum();
        if (by_water as i128 - fits).max(0) * CELL_VOLUME_ML as i128 > open_air * ml { return None }
        if free.is_empty() { continue }
        let mut to: Vec<([usize; 3], i64)> = free.iter().map(|&(t, takes, room)| (t, (if over > 0 { takes as i128 + over * room / ml } else { total as i128 * takes as i128 / fits }) as i64)).collect();
        let last = to.iter().rposition(|t| t.1 > 0).unwrap_or(to.len() - 1);
        to[last].1 += total - to.iter().map(|t| t.1).sum::<i64>();
        to.retain(|t| t.1 > 0);
        for (t, m) in &to { *given.entry(*t).or_default() += m }
        out.push(AirMove { from: place.iter().map(|q| (*q, excess[q])).filter(|f| f.1 > 0).collect(), to });
    }
    Some(out)
}

/// The structure check's balance rule ([`crate::structure`]) for a piece
/// whose cells lie at `cells` (with their mass) as a settled piece: if it
/// rests on solid cells below it (not its own; crushed ones too) with its
/// centre of mass past them, and no solid cell beside it on that side
/// props it within friction ([`crate::structure::propped`]), it tips.
/// Returns the point of the support edge it tips over (m, at the
/// support's top) and the axis to turn about (unit, the sense that drops
/// the overhanging side); None if it is held or rests on nothing.
fn tips_at(w: &World, unheld: &std::collections::BTreeSet<[usize; 3]>, resting: &std::collections::BTreeSet<[usize; 3]>, cells: &[([usize; 3], i64)]) -> Option<(Vector, Vector)> {
    // What holds, as the structure check has it: solid cells, less those it
    // found nothing holds (crushed cells under a settling piece hold it, as
    // they do a settled one).
    let solid = |p: [usize; 3]| resting.contains(&p) || { let c = w.get(p[0], p[1], p[2]); c.substance != NONE && c.solid_mass().0 > 0 && !unheld.contains(&p) };
    let own: Vec<[usize; 3]> = cells.iter().map(|c| c.0).collect();
    let mut rests: Vec<[usize; 3]> = own.iter().copied().filter(|p| p[2] > 0 && !own.contains(&[p[0], p[1], p[2] - 1]) && solid([p[0], p[1], p[2] - 1])).collect();
    if rests.is_empty() {
        // Nothing under any of its cells (stopped on an edge or a corner):
        // its cells beside the lowest solid cells it touches stand in as
        // what it rests on, for which way it tips.
        let touching = |p: [usize; 3]| -> Vec<[usize; 3]> {
            [[-1i64, 0, 0], [1, 0, 0], [0, -1, 0], [0, 1, 0], [0, 0, -1]].into_iter().filter_map(|d| {
                let q = [p[0] as i64 + d[0], p[1] as i64 + d[1], p[2] as i64 + d[2]];
                (q.iter().zip([w.nx, w.ny, w.nz]).all(|(v, n)| *v >= 0 && (*v as usize) < n)).then(|| q.map(|v| v as usize))
            }).filter(|q| !own.contains(q) && solid(*q)).collect()
        };
        let low = own.iter().flat_map(|p| touching(*p)).map(|q| q[2]).min()?;
        rests = own.iter().copied().filter(|p| touching(*p).iter().any(|q| q[2] == low)).collect();
    }
    let ((axis, sign), past, m) = crate::structure::overhang(cells, &rests)?;
    if crate::structure::propped(w, &own, &rests, (axis, sign), past, m, |q| solid(q), &|q| q[2] == 0) { return None }
    let (x0, x1) = (rests.iter().map(|p| p[0]).min().unwrap() as f32, rests.iter().map(|p| p[0]).max().unwrap() as f32 + 1.0);
    let (y0, y1) = (rests.iter().map(|p| p[1]).min().unwrap() as f32, rests.iter().map(|p| p[1]).max().unwrap() as f32 + 1.0);
    let mf = m as f32;
    let (mut cx, mut cy) = (0f32, 0f32);
    for (p, cm) in cells { cx += *cm as f32 * (p[0] as f32 + 0.5); cy += *cm as f32 * (p[1] as f32 + 0.5) }
    let (cx, cy) = (cx / mf.max(1.0), cy / mf.max(1.0));
    let z = rests.iter().map(|p| p[2]).min().unwrap() as f32 * CELL_M;
    let pivot = Vector::new(cx.clamp(x0, x1) * CELL_M, cy.clamp(y0, y1) * CELL_M, z);
    // About +y, +x goes down; about +x, +y goes up.
    let turn = if axis == 0 { Vector::new(0.0, sign as f32, 0.0) } else { Vector::new(-(sign as f32), 0.0, 0.0) };
    Some((pivot, turn))
}

/// A box's 8 corners, µm, for local corner `o` (cells) of a piece at `pose`
/// (bit k of the index: +1 along axis k).
fn cell_corners(pose: &Pose, o: [i32; 3]) -> [crate::support::P3; 8] {
    core::array::from_fn(|k| {
        let l = Vector::new((o[0] + (k & 1) as i32) as f32 * CELL_M, (o[1] + ((k >> 1) & 1) as i32) as f32 * CELL_M, (o[2] + ((k >> 2) & 1) as i32) as f32 * CELL_M);
        let p = *pose * l;
        [(p.x as f64 * 1e6).round() as i64, (p.y as f64 * 1e6).round() as i64, (p.z as f64 * 1e6).round() as i64]
    })
}

/// The solid grid cell (less `unheld`) a piece meets at `q`: the one there, or past the box's
/// sides, where the solver's ground goes on for `MARGIN` cells (`rebuild_ground`), the opaque edge
/// cell that goes on there. (Seen only inside, a table with a leg past the side stood on its
/// other leg alone to the rule, and was tipped again and again: bug 92.)
fn ground_at(w: &World, unheld: &std::collections::BTreeSet<[usize; 3]>, q: [i64; 3]) -> Option<[usize; 3]> {
    let (nx, ny, m) = (w.nx as i64, w.ny as i64, MARGIN as i64);
    if q[2] < 0 || q[2] >= w.nz as i64 || q[0] < -m || q[1] < -m || q[0] >= nx + m || q[1] >= ny + m { return None }
    let e = [q[0].clamp(0, nx - 1) as usize, q[1].clamp(0, ny - 1) as usize, q[2] as usize];
    let c = w.get(e[0], e[1], e[2]);
    let past = !w.inside(q[0], q[1], q[2]);
    (c.substance != NONE && c.solid_mass().0 > 0 && !unheld.contains(&e) && (!past || c.opaque(&w.subs))).then_some(e)
}

/// What a piece at `pose` lies on, exactly (see [`crate::support`]): the
/// convex hull, in plan (µm, with each corner's support height), of where
/// its cells' bottoms lie on the tops of solid grid cells (less `unheld`;
/// past the box's sides too: `ground_at`) and of sleeping pieces' boxes (`others`: pose and cells), within 1 cm;
/// and its centre of mass in plan (µm). Empty if it lies on nothing.
fn exact_support(w: &World, unheld: &std::collections::BTreeSet<[usize; 3]>, pose: &Pose, piece: &[([i32; 3], Cell)], others: &[(Pose, Vec<[i32; 3]>)]) -> (Vec<crate::support::P3>, crate::support::P2) {
    use crate::support::*;
    let um = CELL_M as f64 * 1e6;
    let (mut m, mut mx, mut my) = (0i128, 0i128, 0i128);
    let mut bottoms = Vec::with_capacity(piece.len());
    let (mut lo, mut hi) = ([i64::MAX; 3], [i64::MIN; 3]);
    for (o, c) in piece {
        let k = cell_corners(pose, *o);
        for q in &k { for a in 0..3 { lo[a] = lo[a].min(q[a]); hi[a] = hi[a].max(q[a]) } }
        let cm = (c.solid_mass().0 + c.water.0 + c.ice.0).max(0) as i128;
        let cx: i128 = k.iter().map(|q| q[0] as i128).sum::<i128>() / 8;
        let cy: i128 = k.iter().map(|q| q[1] as i128).sum::<i128>() / 8;
        m += cm; mx += cm * cx; my += cm * cy;
        bottoms.push(box_face(&k, true));
    }
    let com = if m > 0 { [(mx / m) as i64, (my / m) as i64] } else { [(lo[0] + hi[0]) / 2, (lo[1] + hi[1]) / 2] };
    let zb_hi = bottoms.iter().flat_map(|f| f.corners.iter().map(|q| q[2])).max().unwrap_or(lo[2]);
    let cell = |v: i64| (v as f64 / um).floor() as i64;
    let mut tops: Vec<Face> = Vec::new();
    let dims = [w.nx as i64, w.ny as i64, w.nz as i64];
    for z in (cell(lo[2] - 10_000) - 1).max(0)..=(cell(zb_hi + 10_000)).min(dims[2] - 1) {
        for y in cell(lo[1]).max(-(MARGIN as i64))..=cell(hi[1]).min(dims[1] - 1 + MARGIN as i64) {
            for x in cell(lo[0]).max(-(MARGIN as i64))..=cell(hi[0]).min(dims[0] - 1 + MARGIN as i64) {
                let Some(q) = ground_at(w, unheld, [x, y, z]) else { continue };
                // Only a top that is open: not one inside the ground, under
                // another opaque solid cell (grass or leaves over it, or in
                // the cell where the piece lies, leave it open).
                if z + 1 < dims[2] { let u = w.get(q[0], q[1], q[2] + 1); if u.substance != NONE && u.solid_mass().0 > 0 && u.opaque(&w.subs) && !unheld.contains(&[q[0], q[1], q[2] + 1]) { continue } }
                let (x0, y0, zt) = ((x as f64 * um) as i64, (y as f64 * um) as i64, ((z + 1) as f64 * um) as i64);
                let s = um as i64;
                tops.push(Face { corners: vec![[x0, y0, zt], [x0 + s, y0, zt], [x0 + s, y0 + s, zt], [x0, y0 + s, zt]] });
            }
        }
    }
    for (op, oc) in others {
        for o in oc {
            let k = cell_corners(op, *o);
            let (ox, oy) = (k.iter().map(|q| q[0]).min().unwrap(), k.iter().map(|q| q[1]).min().unwrap());
            let (ux, uy) = (k.iter().map(|q| q[0]).max().unwrap(), k.iter().map(|q| q[1]).max().unwrap());
            if ux < lo[0] || ox > hi[0] || uy < lo[1] || oy > hi[1] { continue }
            // Its outer tops only: the face that points most up, unless
            // another of its own cells is across it (in its own frame: a
            // piece on its side has its tops along local x or y).
            let (top, axis, side) = box_face_side(&k, false);
            let mut across = *o;
            across[axis] += side;
            if oc.contains(&across) { continue }
            tops.push(top);
        }
    }
    let mut pts = Vec::new();
    // Only pairs that can meet (`may_lie_on`), in the same order.
    let tb: Vec<_> = tops.iter().map(face_bounds).collect();
    for b in &bottoms {
        let bb = face_bounds(b);
        for (t, tb) in tops.iter().zip(&tb) { if may_lie_on(&bb, tb) { pts.extend(lies_on(b, t)) } }
    }
    (hull(&pts), com)
}

/// The tip, from the exact support: about the hull edge its centre of
/// mass is furthest past, at the point of the edge nearest it (at the
/// support's height there), turning the side past the edge down. None if
/// it is over the hull (held) or lies on nothing.
fn exact_tip(h: &[crate::support::P3], com: crate::support::P2) -> Option<(Vector, Vector)> {
    let (a, b) = crate::support::past_edge(h, com)?;
    let (ax, ay, bx, by) = (a[0] as f64, a[1] as f64, b[0] as f64, b[1] as f64);
    let (dx, dy) = (bx - ax, by - ay);
    let len2 = (dx * dx + dy * dy).max(1.0);
    let t = (((com[0] as f64 - ax) * dx + (com[1] as f64 - ay) * dy) / len2).clamp(0.0, 1.0);
    let z = a[2] as f64 + (b[2] - a[2]) as f64 * t;
    let pivot = Vector::new(((ax + dx * t) * 1e-6) as f32, ((ay + dy * t) * 1e-6) as f32, (z * 1e-6) as f32);
    // Outward from the hull (its right, counter-clockwise), or straight to
    // the centre of mass past a point or a segment.
    let (mut nx, mut ny) = (dy, -dx);
    if h.len() < 3 || (nx == 0.0 && ny == 0.0) { nx = com[0] as f64 - (ax + dx * t); ny = com[1] as f64 - (ay + dy * t) }
    let l = (nx * nx + ny * ny).sqrt();
    if l == 0.0 { return None }
    let (nx, ny) = ((nx / l) as f32, (ny / l) as f32);
    // About up × outward, the outward side goes down.
    Some((pivot, Vector::new(-ny, nx, 0.0)))
}

/// Whether the old cell rule holds it by a prop beside it (the exact
/// support takes over the rest of the rule).
fn propped_by_cells(w: &World, unheld: &std::collections::BTreeSet<[usize; 3]>, resting: &std::collections::BTreeSet<[usize; 3]>, cells: &[([usize; 3], i64)]) -> bool {
    let solid = |p: [usize; 3]| resting.contains(&p) || { let c = w.get(p[0], p[1], p[2]); c.substance != NONE && c.solid_mass().0 > 0 && !unheld.contains(&p) };
    let own: Vec<[usize; 3]> = cells.iter().map(|c| c.0).collect();
    let rests: Vec<[usize; 3]> = own.iter().copied().filter(|p| p[2] > 0 && !own.contains(&[p[0], p[1], p[2] - 1]) && solid([p[0], p[1], p[2] - 1])).collect();
    if rests.is_empty() { return false }
    match crate::structure::overhang(cells, &rests) {
        None => false,
        Some((axis, past, m)) => crate::structure::propped(w, &own, &rests, axis, past, m, |q| solid(q), &|q| q[2] == 0),
    }
}

/// Whether grid cell `q` is bonded down, cell by cell through vertical
/// bonds, to the bottom of the world.
fn bonded_down(w: &World, q: [usize; 3]) -> bool {
    let mut z = q[2];
    loop {
        if z == 0 { return true }
        if w.get(q[0], q[1], z - 1).bonds & BOND_Z == 0 { return false }
        z -= 1;
    }
}

/// Whether a piece at `pose` has its centre of mass within `INSET_UM` of
/// the edge of what it rests on (the exact support's hull; #48's band).
fn in_inset_band(w: &World, unheld: &std::collections::BTreeSet<[usize; 3]>, pose: &Pose, piece: &[([i32; 3], Cell)], others: &[(Pose, Vec<[i32; 3]>)]) -> bool {
    let (h, com) = exact_support(w, unheld, pose, piece, others);
    crate::support::near_edge(&h, com, INSET_UM)
}

/// Whether a piece at `pose` is held from under it alone: its centre of
/// mass over what its bottom lies on (the exact support), with no prop
/// beside it or wedge. Only such a piece goes into the grid (lead's ruling
/// on #42 (1)).
fn held_from_under(w: &World, unheld: &std::collections::BTreeSet<[usize; 3]>, pose: &Pose, piece: &[([i32; 3], Cell)], others: &[(Pose, Vec<[i32; 3]>)]) -> bool {
    let (h, com) = exact_support(w, unheld, pose, piece, others);
    !h.is_empty() && crate::support::past_edge(&h, com).is_none()
}

/// A piece's centre of mass at `pose`, µm: its cells' centres weighted by
/// their mass (solid and water), as `exact_support` weighs them.
fn piece_com(pose: &Pose, piece: &[([i32; 3], Cell)]) -> crate::support::P3 {
    let (mut m, mut s) = (0i128, [0i128; 3]);
    let mut box_sum = [0i128; 3];
    for (o, c) in piece {
        let k = cell_corners(pose, *o);
        let centre: [i128; 3] = core::array::from_fn(|a| k.iter().map(|q| q[a] as i128).sum::<i128>() / 8);
        let cm = (c.solid_mass().0 + c.water.0 + c.ice.0).max(0) as i128;
        m += cm;
        for a in 0..3 { s[a] += cm * centre[a]; box_sum[a] += centre[a] }
    }
    if m > 0 { s.map(|v| (v / m) as i64) } else { box_sum.map(|v| (v / piece.len().max(1) as i128) as i64) }
}

/// Collider boxes, µm, of cells at offsets `offs` of a piece at `pose`
/// (see `piece_boxes`; `offs` the whole piece's, for its inset).
fn offset_boxes(pose: &Pose, offs: &[[i32; 3]]) -> Vec<[crate::support::P3; 8]> {
    if offs.is_empty() { return Vec::new() }
    let ext = [0usize, 1].map(|a| offs.iter().map(|o| o[a]).max().unwrap() as f32 + 1.0);
    let size = [CELL_M - 2.0 * INSET / ext[0], CELL_M - 2.0 * INSET / ext[1], CELL_M];
    let um = |p: Vector| [(p.x as f64 * 1e6).round() as i64, (p.y as f64 * 1e6).round() as i64, (p.z as f64 * 1e6).round() as i64];
    offs.iter().map(|o| core::array::from_fn(|k| um(*pose * Vector::new(INSET + (o[0] as f32 + (k & 1) as f32) * size[0], INSET + (o[1] as f32 + ((k >> 1) & 1) as f32) * size[1], (o[2] as f32 + ((k >> 2) & 1) as f32) * size[2])))).collect()
}

/// Which faces of a cell at `o` are open (indexed as `support`'s faces:
/// 2k + side across axis k): no cell of `own` across them.
fn open_faces(own: &dyn Fn([i64; 3]) -> bool, o: [i64; 3]) -> [bool; 6] {
    core::array::from_fn(|f| { let mut q = o; q[f / 2] += if f % 2 == 1 { 1 } else { -1 }; !own(q) })
}

/// What may hold a piece at `pose`, for the statics check: its exact
/// contacts ([`crate::support::contacts_open`], within 1 cm, open faces
/// only) with solid grid cells (less `unheld`; `ground_at`) and with the sleeping
/// pieces `others` (pose and cells), each with its friction. A contact
/// pushing it sideways at all counts on a grid cell only if the cell's
/// column is bonded down to the bottom of the world (as `props_carry` has
/// it: a prop standing loose, a post on ash, can't take a piece's push);
/// pushing straight up, on any.
fn holding_contacts(w: &World, unheld: &std::collections::BTreeSet<[usize; 3]>, pose: &Pose, piece: &[([i32; 3], Cell)], others: &[(Pose, Vec<[i32; 3]>)]) -> Vec<(crate::support::Contact, (i64, i64))> {
    const NEAR: i64 = 10_000;
    let offs: Vec<[i32; 3]> = piece.iter().map(|c| c.0).collect();
    let own: std::collections::BTreeSet<[i32; 3]> = offs.iter().copied().collect();
    let mine = offset_boxes(pose, &offs);
    let um = (CELL_M as f64 * 1e6).round() as i64;
    let dims = [w.nx as i64, w.ny as i64, w.nz as i64];
    let solid = |q: [i64; 3]| ground_at(w, unheld, q).is_some();
    let theirs: Vec<(Vec<[crate::support::P3; 8]>, std::collections::BTreeSet<[i32; 3]>, &Vec<[i32; 3]>)> = others.iter().map(|(op, oc)| (offset_boxes(op, oc), oc.iter().copied().collect(), oc)).collect();
    let bounds = |b: &[crate::support::P3; 8]| -> ([i64; 3], [i64; 3]) { (core::array::from_fn(|a| b.iter().map(|q| q[a]).min().unwrap()), core::array::from_fn(|a| b.iter().map(|q| q[a]).max().unwrap())) };
    let mut out = Vec::new();
    for (o, b) in offs.iter().zip(&mine) {
        let mine_open = open_faces(&|q| own.contains(&[q[0] as i32, q[1] as i32, q[2] as i32]), [o[0] as i64, o[1] as i64, o[2] as i64]);
        if !mine_open.iter().any(|&f| f) { continue }
        let (lo, hi) = bounds(b);
        let (lo, hi) = (lo.map(|v| v - NEAR), hi.map(|v| v + NEAR));
        for z in lo[2].div_euclid(um).max(0)..=hi[2].div_euclid(um).min(dims[2] - 1) {
            for y in lo[1].div_euclid(um).max(-(MARGIN as i64))..=hi[1].div_euclid(um).min(dims[1] - 1 + MARGIN as i64) {
                for x in lo[0].div_euclid(um).max(-(MARGIN as i64))..=hi[0].div_euclid(um).min(dims[0] - 1 + MARGIN as i64) {
                    let Some(at) = ground_at(w, unheld, [x, y, z]) else { continue };
                    let cell: [crate::support::P3; 8] = core::array::from_fn(|k| [(x + (k & 1) as i64) * um, (y + ((k >> 1) & 1) as i64) * um, (z + ((k >> 2) & 1) as i64) * um]);
                    let mut anchored: Option<bool> = None;
                    for c in crate::support::contacts_open(b, mine_open, &cell, open_faces(&solid, [x, y, z])) {
                        let side = c.normal[0] != 0 || c.normal[1] != 0;
                        if side && !*anchored.get_or_insert_with(|| bonded_down(w, at)) { continue }
                        out.push((c, MU_GROUND))
                    }
                }
            }
        }
        for (boxes, set, oc) in &theirs {
            for (to, tb) in oc.iter().zip(boxes) {
                let (tl, th) = bounds(tb);
                if (0..3).any(|a| th[a] < lo[a] || tl[a] > hi[a]) { continue }
                let open = open_faces(&|q| set.contains(&[q[0] as i32, q[1] as i32, q[2] as i32]), [to[0] as i64, to[1] as i64, to[2] as i64]);
                for c in crate::support::contacts_open(b, mine_open, tb, open) { out.push((c, MU_PIECES)) }
            }
        }
    }
    out
}

/// Whether the balance rule holds a piece lying in `cells` (its real
/// pose, `pose`; its own cells `piece`): something solid under one of its
/// cells, and it doesn't tip; or, nothing under it, wedged on its real pose
/// (see [`wedged_on_pose`]).
fn holds_at(w: &World, unheld: &std::collections::BTreeSet<[usize; 3]>, resting: &std::collections::BTreeSet<[usize; 3]>, cells: &[([usize; 3], i64)], pose: &Pose, piece: &[([i32; 3], Cell)], others: &[(Pose, Vec<[i32; 3]>)]) -> bool {
    let solid = |q: [usize; 3]| resting.contains(&q) || { let c = w.get(q[0], q[1], q[2]); c.substance != NONE && c.solid_mass().0 > 0 && !unheld.contains(&q) };
    let (h, com) = exact_support(w, unheld, pose, piece, others);
    if h.is_empty() { return wedged_on_pose(w, &solid, pose, piece) }
    crate::support::past_edge(&h, com).is_none() || propped_by_cells(w, unheld, resting, cells)
}

/// Whether a piece moved from `from` to `pose` would go further into solid
/// matter: for each of its collider boxes and each solid cell (not `own`,
/// where it lies) near it, how deep the box reaches into the cell, exactly
/// (separating axes on integer µm, [`crate::support::depth_in_cell`]), at
/// `pose` against at `from`. Deeper into any cell, the least overlap being
/// along a steep axis (into the cell's top): it would. (A piece jammed a
/// hair into a wall's side, sliding down along it, leans on the wall's
/// side, its least overlap across; one lowered into the floor goes into its
/// top.)
fn overlaps_solid(w: &World, solid: &dyn Fn([usize; 3]) -> bool, from: &Pose, pose: &Pose, piece: &[([i32; 3], Cell)], own: &[[usize; 3]]) -> bool {
    if piece.is_empty() { return false }
    let ext = [0usize, 1].map(|a| piece.iter().map(|(o, _)| o[a]).max().unwrap() as f32 + 1.0);
    let size = [CELL_M - 2.0 * INSET / ext[0], CELL_M - 2.0 * INSET / ext[1], CELL_M];
    let um = |p: Vector| [(p.x as f64 * 1e6).round() as i64, (p.y as f64 * 1e6).round() as i64, (p.z as f64 * 1e6).round() as i64];
    let corners = |pose: &Pose, o: [i32; 3]| -> [crate::support::P3; 8] {
        core::array::from_fn(|k| um(*pose * Vector::new(INSET + (o[0] as f32 + (k & 1) as f32) * size[0], INSET + (o[1] as f32 + ((k >> 1) & 1) as f32) * size[1], (o[2] as f32 + ((k >> 2) & 1) as f32) * size[2])))
    };
    let s = (CELL_M as f64 * 1e6).round() as i64;
    for (o, _) in piece {
        let (a, b) = (corners(from, *o), corners(pose, *o));
        let lo: [i64; 3] = core::array::from_fn(|i| a.iter().chain(b.iter()).map(|q| q[i]).min().unwrap().div_euclid(s));
        let hi: [i64; 3] = core::array::from_fn(|i| a.iter().chain(b.iter()).map(|q| q[i]).max().unwrap().div_euclid(s));
        for z in lo[2].max(0)..=hi[2].min(w.nz as i64 - 1) { for y in lo[1].max(0)..=hi[1].min(w.ny as i64 - 1) { for x in lo[0].max(0)..=hi[0].min(w.nx as i64 - 1) {
            let q = [x as usize, y as usize, z as usize];
            if own.contains(&q) || !solid(q) { continue }
            let (l, h) = ([x * s, y * s, z * s], [(x + 1) * s, (y + 1) * s, (z + 1) * s]);
            // Deeper into it, pressing down into its top (a box jammed a
            // hair into a wall's side and slid down along it isn't).
            let ((now, steep), (was, _)) = (crate::support::depth_in_cell(&b, l, h), crate::support::depth_in_cell(&a, l, h));
            if steep && now > was { return true }
        }}}
    }
    false
}

/// A piece's boxes where it lies, as corners (µm; `c[k]` for k's bits x, y,
/// z): its collider boxes (each cell's, its outer faces `INSET` in on x
/// and y), or with `cells` its cells' own boxes.
fn piece_boxes(pose: &Pose, piece: &[([i32; 3], Cell)], cells: bool) -> Vec<[crate::support::P3; 8]> {
    if piece.is_empty() { return Vec::new() }
    let ext = [0usize, 1].map(|a| piece.iter().map(|(o, _)| o[a]).max().unwrap() as f32 + 1.0);
    let (size, inset) = if cells { ([CELL_M; 3], 0.0) } else { ([CELL_M - 2.0 * INSET / ext[0], CELL_M - 2.0 * INSET / ext[1], CELL_M], INSET) };
    let um = |p: Vector| [(p.x as f64 * 1e6).round() as i64, (p.y as f64 * 1e6).round() as i64, (p.z as f64 * 1e6).round() as i64];
    piece.iter().map(|(o, _)| core::array::from_fn(|k| um(*pose * Vector::new(inset + (o[0] as f32 + (k & 1) as f32) * size[0], inset + (o[1] as f32 + ((k >> 1) & 1) as f32) * size[1], (o[2] as f32 + ((k >> 2) & 1) as f32) * size[2])))).collect()
}

/// Where the cells of a loose heap lying at `at` (their middles, in cells) go one by one, the
/// lowest first, `APART` of them at the most: each to the nearest `free` place with something
/// under it where no other of them lies, down first, no more than `APART_REACH` steps away and
/// through nothing solid but other leaves and grass. Which, and where; without those that have
/// nowhere.
fn come_apart(at: &[[f32; 3]], dims: [i64; 3], free: &dyn Fn([i64; 3]) -> bool, solid: &dyn Fn([i64; 3]) -> bool, foliage: &dyn Fn([i64; 3]) -> bool) -> Vec<(usize, [i64; 3])> {
    // (One past the box's side starts at it.)
    let from: Vec<[i64; 3]> = at.iter().map(|a| core::array::from_fn(|i| (a[i].floor() as i64).clamp(0, dims[i] - 1))).collect();
    let inside = |q: [i64; 3]| (0..3).all(|i| (0..dims[i]).contains(&q[i]));
    let mut order: Vec<usize> = (0..at.len()).collect();
    order.sort_by_key(|&k| (from[k][2], from[k], k));
    // (Where the others still lie when the lowest have gone.)
    let mut lie = std::collections::BTreeMap::<[i64; 3], usize>::new();
    for q in &from { *lie.entry(*q).or_default() += 1 }
    let (mut to, mut used) = (Vec::new(), std::collections::BTreeSet::new());
    for k in order {
        if to.len() == APART { break }
        let (mut seen, mut front) = (std::collections::BTreeSet::from([from[k]]), vec![from[k]]);
        let stands = |r: [i64; 3]| free(r) && !used.contains(&r) && lie.get(&r).is_none_or(|n| r == from[k] && *n == 1) && { let u = [r[0], r[1], r[2] - 1]; r[2] == 0 || solid(u) || used.contains(&u) };
        let mut found = stands(from[k]).then_some(from[k]);
        for _ in 0..APART_REACH {
            if found.is_some() { break }
            let mut next = Vec::new();
            for f in &front { for o in [[0i64, 0, -1], [-1, 0, 0], [1, 0, 0], [0, -1, 0], [0, 1, 0], [0, 0, 1]] {
                let r = [f[0] + o[0], f[1] + o[1], f[2] + o[2]];
                if !inside(r) || solid(r) && !foliage(r) || !seen.insert(r) { continue }
                if found.is_none() && stands(r) { found = Some(r) }
                next.push(r);
            }}
            front = next;
        }
        let Some(r) = found else { continue };
        used.insert(r);
        to.push((k, r));
        if let Some(n) = lie.get_mut(&from[k]) { *n -= 1 }
    }
    to
}

/// The pairs (index in `a`, index in `b`) of boxes whose extents come
/// within `near` µm of each other, in order (by `a`, then `b`): every pair
/// that can have a contact (`support::contacts` finds none further apart
/// than 1 cm). Through a grid of `b`'s extents, so two big pieces cost
/// about their boxes' count, not its square (bug 79).
fn near_box_pairs(a: &[[crate::support::P3; 8]], b: &[[crate::support::P3; 8]], near: i64) -> Vec<(usize, usize)> {
    let ends = |c: &[crate::support::P3; 8]| -> [[i64; 2]; 3] { core::array::from_fn(|k| [c.iter().map(|q| q[k]).min().unwrap(), c.iter().map(|q| q[k]).max().unwrap()]) };
    let far: Vec<[[i64; 2]; 3]> = b.iter().map(ends).collect();
    let step = (CELL_M as f64 * 1e6).round() as i64;
    let mut grid: std::collections::HashMap<[i64; 3], Vec<usize>> = Default::default();
    for (j, e) in far.iter().enumerate() {
        for z in e[2][0].div_euclid(step)..=e[2][1].div_euclid(step) { for y in e[1][0].div_euclid(step)..=e[1][1].div_euclid(step) { for x in e[0][0].div_euclid(step)..=e[0][1].div_euclid(step) {
            grid.entry([x, y, z]).or_default().push(j);
        }}}
    }
    let mut out = Vec::new();
    let mut found = Vec::new();
    for (i, c) in a.iter().enumerate() {
        let e = ends(c);
        let (lo, hi): ([i64; 3], [i64; 3]) = (core::array::from_fn(|k| e[k][0] - near), core::array::from_fn(|k| e[k][1] + near));
        found.clear();
        for z in lo[2].div_euclid(step)..=hi[2].div_euclid(step) { for y in lo[1].div_euclid(step)..=hi[1].div_euclid(step) { for x in lo[0].div_euclid(step)..=hi[0].div_euclid(step) {
            if let Some(js) = grid.get(&[x, y, z]) { found.extend_from_slice(js) }
        }}}
        found.sort_unstable();
        found.dedup();
        out.extend(found.iter().filter(|&&j| (0..3).all(|k| far[j][k][0] <= hi[k] && lo[k] <= far[j][k][1])).map(|&j| (i, j)));
    }
    out
}

/// The deepest any of boxes `a` is in any of boxes `b` (exact).
fn depth_among(a: &[[crate::support::P3; 8]], b: &[[crate::support::P3; 8]]) -> crate::support::Depth {
    // (Boxes whose extents don't meet are not in each other: the quick look first.)
    let ends = |c: &[crate::support::P3; 8]| -> [[i64; 2]; 3] { core::array::from_fn(|k| [c.iter().map(|q| q[k]).min().unwrap(), c.iter().map(|q| q[k]).max().unwrap()]) };
    let far: Vec<[[i64; 2]; 3]> = b.iter().map(ends).collect();
    let mut worst = crate::support::Depth::NONE;
    for x in a { let e = ends(x); for (y, f) in b.iter().zip(&far) { if (0..3).any(|k| e[k][1] <= f[k][0] || f[k][1] <= e[k][0]) { continue } let (d, _) = crate::support::depth_between(x, y); if d > worst { worst = d } } }
    worst
}

/// The deepest any of `boxes` reaches into cell `q` (exact).
fn depth_into(boxes: &[[crate::support::P3; 8]], q: [i64; 3]) -> crate::support::Depth {
    let s = (CELL_M as f64 * 1e6).round() as i64;
    let (lo, hi) = ([q[0] * s, q[1] * s, q[2] * s], [(q[0] + 1) * s, (q[1] + 1) * s, (q[2] + 1) * s]);
    let mut worst = crate::support::Depth::NONE;
    for b in boxes {
        let (d, _) = crate::support::depth_in_cell(b, lo, hi);
        if d > worst { worst = d }
    }
    worst
}

/// How deep a piece's collider boxes reach into the ground where it lies
/// (the cells Rapier's ground is built of: opaque, not `unheld`), at the
/// most (exactly; see [`crate::support::depth_in_cell`]). A piece falls
/// asleep only within 1 mm of none (debug builds check). `cells`: its
/// cells' own boxes instead (for reports).
/// [`Bodies::ground_skip`], from the fields it reads (for a loop that holds
/// `pieces`): `unheld`, `lain_in`, and `new_matter` worked out before it.
fn ground_skip(w: &World, unheld: &std::collections::BTreeSet<[usize; 3]>, lain_in: &std::collections::BTreeSet<[usize; 3]>, mut skip: std::collections::BTreeSet<[usize; 3]>, pose: &Pose, cells: &[([i32; 3], Cell)]) -> std::collections::BTreeSet<[usize; 3]> {
    skip.extend(unheld.iter().copied());
    if !lain_in.is_empty() {
        skip.extend(cells_at(w, pose, cells).into_iter().map(|c| c.0).filter(|q| lain_in.contains(q) && { let c = w.get(q[0], q[1], q[2]); c.substance != NONE && c.opaque(&w.subs) }));
    }
    skip
}

pub(crate) fn depth_in_solid(w: &World, unheld: &std::collections::BTreeSet<[usize; 3]>, pose: &Pose, piece: &[([i32; 3], Cell)], cells: bool) -> crate::support::Depth {
    let mut worst = crate::support::Depth::NONE;
    let s = (CELL_M as f64 * 1e6).round() as i64;
    for b in piece_boxes(pose, piece, cells) {
        let lo: [i64; 3] = core::array::from_fn(|i| b.iter().map(|q| q[i]).min().unwrap().div_euclid(s));
        let hi: [i64; 3] = core::array::from_fn(|i| b.iter().map(|q| q[i]).max().unwrap().div_euclid(s));
        for z in lo[2].max(0)..=hi[2].min(w.nz as i64 - 1) { for y in lo[1].max(0)..=hi[1].min(w.ny as i64 - 1) { for x in lo[0].max(0)..=hi[0].min(w.nx as i64 - 1) {
            let c = w.get(x as usize, y as usize, z as usize);
            if c.substance == NONE || !c.opaque(&w.subs) || unheld.contains(&[x as usize, y as usize, z as usize]) { continue }
            let d = depth_into(&[b], [x, y, z]);
            if d > worst { worst = d }
        }}}
    }
    worst
}

/// [`overlaps_solid`] against other pieces' collider boxes (`near`,
/// asleep or still moving): moved from `from` to `pose`, whether its
/// collider would press steeply deeper into one (a piece at rest on
/// another still settling slips 1 cm into it otherwise: what it rests on
/// isn't a support to the rule until it settles or sleeps).
fn presses_into(from: &Pose, pose: &Pose, piece: &[([i32; 3], Cell)], near: &[[crate::support::P3; 8]]) -> bool {
    let (a, b) = (piece_boxes(from, piece, false), piece_boxes(pose, piece, false));
    for (x, y) in a.iter().zip(&b) {
        for o in near {
            let ((now, steep), (was, _)) = (crate::support::depth_between(y, o), crate::support::depth_between(x, o));
            if steep && now > was { return true }
        }
    }
    false
}

/// Whether a body with nothing under it is wedged between solid cells on
/// opposite sides, judged on its real pose. Only a body more than
/// `MAX_SNAP` off square (one that sleeps where it lies) can be: a piece in
/// the grid, or one about to square up into it, is axis-aligned, and
/// between vertical walls it drops straight down unless something is under
/// it (flat side contacts press into neither wall). A tilted body spanning
/// the gap touches each wall with a corner: along x or y, its outermost
/// corners each within 1 cm of a wall face with solid beyond, its centre of
/// mass between them, and the line between those two corners rising
/// across the gap within the friction cone (at most μ per unit across, μ
/// as in [`crate::structure::FRICTION`]): the walls' push on those corners
/// turns it against them, and friction there carries its weight. Past the
/// cone, or with the corners at one height, it slides down between them.
fn wedged_on_pose(w: &World, solid: &dyn Fn([usize; 3]) -> bool, pose: &Pose, piece: &[([i32; 3], Cell)]) -> bool {
    if piece.is_empty() || square(pose, piece).1 <= MAX_SNAP { return false }
    // Its collider boxes' corners and its centre of mass, in cells.
    let ext = [0usize, 1].map(|a| piece.iter().map(|(o, _)| o[a]).max().unwrap() as f32 + 1.0);
    let size = [CELL_M - 2.0 * INSET / ext[0], CELL_M - 2.0 * INSET / ext[1], CELL_M];
    let mut corners: Vec<Vector> = Vec::with_capacity(piece.len() * 8);
    let (mut com, mut m) = (Vector::ZERO, 0f32);
    for (o, c) in piece {
        for k in 0..8 {
            let d = [(k & 1) as f32, ((k >> 1) & 1) as f32, ((k >> 2) & 1) as f32];
            let local = Vector::new(INSET + (o[0] as f32 + d[0]) * size[0], INSET + (o[1] as f32 + d[1]) * size[1], (o[2] as f32 + d[2]) * size[2]);
            corners.push(*pose * local / CELL_M);
        }
        let cm = (c.solid_mass().0 + c.water.0 + c.ice.0).max(0) as f32;
        com += cm * (*pose * Vector::new((o[0] as f32 + 0.5) * CELL_M, (o[1] as f32 + 0.5) * CELL_M, (o[2] as f32 + 0.5) * CELL_M) / CELL_M);
        m += cm;
    }
    if m <= 0.0 { return false }
    let com = com / m;
    let dims = [w.nx as i64, w.ny as i64, w.nz as i64];
    // The cell just past a wall face `f` along `a` (on the `side`), level
    // with corner `p` (taken a hair toward its centre of mass).
    let beyond = |p: Vector, a: usize, f: f32, side: i64| -> bool {
        let q = p + (com - p).normalize_or_zero() * (1.0 / CELL_MM as f32);
        let mut c = [q.x.floor() as i64, q.y.floor() as i64, q.z.floor() as i64];
        c[a] = f as i64 + if side < 0 { -1 } else { 0 };
        (0..3).all(|i| c[i] >= 0 && c[i] < dims[i]) && solid(c.map(|v| v as usize))
    };
    let (mu_n, mu_d) = crate::structure::FRICTION;
    for a in 0..2 {
        let lo = *corners.iter().min_by(|p, q| p[a].total_cmp(&q[a])).unwrap();
        let hi = *corners.iter().max_by(|p, q| p[a].total_cmp(&q[a])).unwrap();
        let (fl, fh) = (lo[a].round(), hi[a].round());
        // (1 cm, in cells.)
        let near = 10.0 / CELL_MM as f32;
        if (lo[a] - fl).abs() > near || (hi[a] - fh).abs() > near || fh - fl < 1.0 { continue }
        if !(com[a] > fl && com[a] < fh) { continue }
        if !beyond(lo, a, fl, -1) || !beyond(hi, a, fh, 1) { continue }
        let rise = (hi.z - lo.z).abs();
        if rise > 5.0 / CELL_MM as f32 && rise * mu_d as f32 <= mu_n as f32 * (fh - fl) { return true }
    }
    false
}

/// For a piece that tips about an edge along `axis` (from [`tips_at`]) but
/// leans on something past friction: its highest contact on the side it
/// tips toward, as the point its foot slides out about (the face of the
/// solid cell it touches, at its cell's top).
fn slide_pivot(w: &World, unheld: &std::collections::BTreeSet<[usize; 3]>, resting: &std::collections::BTreeSet<[usize; 3]>, cells: &[([usize; 3], i64)], axis: Vector) -> Option<Vector> {
    let solid = |q: [usize; 3]| resting.contains(&q) || { let c = w.get(q[0], q[1], q[2]); c.substance != NONE && c.solid_mass().0 > 0 && !unheld.contains(&q) };
    let own: std::collections::BTreeSet<[usize; 3]> = cells.iter().map(|c| c.0).collect();
    // About +y, +x goes down (it tips toward +x); about +x, +y goes up (toward −y).
    let (a, sign) = if axis.y.abs() > 0.5 { (0usize, if axis.y > 0.0 { 1i64 } else { -1 }) } else { (1usize, if axis.x > 0.0 { -1i64 } else { 1 }) };
    let n = [w.nx, w.ny][a] as i64;
    let mut best: Option<[usize; 3]> = None;
    for p in &own {
        let v = p[a] as i64 + sign;
        if v < 0 || v >= n { continue }
        let mut q = *p;
        q[a] = v as usize;
        if own.contains(&q) || !solid(q) { continue }
        if best.is_none_or(|b| p[2] > b[2]) { best = Some(*p) }
    }
    let p = best?;
    let mut at = [(p[0] as f32 + 0.5) * CELL_M, (p[1] as f32 + 0.5) * CELL_M, (p[2] as f32 + 1.0) * CELL_M];
    at[a] = (p[a] as f32 + if sign > 0 { 1.0 } else { 0.0 }) * CELL_M;
    Some(Vector::new(at[0], at[1], at[2]))
}

/// The cells squaring alone puts a piece lying at `pose` in: its block
/// (`square`) at the offset nearest to where its cells lie, as `settle`
/// starts from (before it looks for room).
fn squared_cells(pose: &Pose, cells: &[([i32; 3], Cell)]) -> Vec<[i64; 3]> {
    let (block, _, _) = square(pose, cells);
    let at: Vec<[f32; 3]> = cells.iter().map(|(off, _)| { let a = pose * Vector::new((off[0] as f32 + 0.5) * CELL_M, (off[1] as f32 + 0.5) * CELL_M, (off[2] as f32 + 0.5) * CELL_M); [a.x / CELL_M, a.y / CELL_M, a.z / CELL_M] }).collect();
    let n = cells.len().max(1) as f32;
    let d0 = [0usize, 1, 2].map(|a| (at.iter().map(|q| q[a]).sum::<f32>() / n - block.iter().map(|q| q[a] as f32 + 0.5).sum::<f32>() / n).floor() as i64);
    block.iter().map(|q| [q[0] + d0[0], q[1] + d0[1], q[2] + d0[2]]).collect()
}

/// A settling piece squared up: its rotation snapped to the nearest
/// quarter turn (of the 24, the one whose matrix is nearest its own, by
/// trace), and its cells, turned by it exactly, as offsets of one block
/// (cells, from its first cell's corner; the caller picks where the block
/// goes). Also how far it was turned to square, rad, and the quarter turn
/// it was squared to (a matrix, columns its local axes).
fn square(pose: &Pose, cells: &[([i32; 3], Cell)]) -> (Vec<[i64; 3]>, f32, [[i64; 3]; 3]) {
    let r = pose.rotation;
    let m = [r * Vector::X, r * Vector::Y, r * Vector::Z]; // columns
    let mut best = (f32::MIN, [[0i64; 3]; 3]);
    for perm in [[0usize, 1, 2], [0, 2, 1], [1, 0, 2], [1, 2, 0], [2, 0, 1], [2, 1, 0]] {
        for signs in 0..8 {
            let s = [if signs & 1 == 0 { 1i64 } else { -1 }, if signs & 2 == 0 { 1 } else { -1 }, if signs & 4 == 0 { 1 } else { -1 }];
            // Column j of the candidate: s[j] along axis perm[j].
            let mut q = [[0i64; 3]; 3];
            for j in 0..3 { q[perm[j]][j] = s[j] }
            let det = q[0][0] * (q[1][1] * q[2][2] - q[1][2] * q[2][1]) - q[0][1] * (q[1][0] * q[2][2] - q[1][2] * q[2][0]) + q[0][2] * (q[1][0] * q[2][1] - q[1][1] * q[2][0]);
            if det != 1 { continue }
            let trace: f32 = (0..3).map(|j| { let c = m[j]; s[j] as f32 * [c.x, c.y, c.z][perm[j]] }).sum();
            if trace > best.0 { best = (trace, q) }
        }
    }
    let (trace, q) = best;
    let snap = ((trace - 1.0) / 2.0).clamp(-1.0, 1.0).acos();
    // Each cell's centre, doubled (odd integers), turned; back to a cell.
    let block: Vec<[i64; 3]> = cells.iter().map(|(off, _)| {
        let c = [2 * off[0] as i64 + 1, 2 * off[1] as i64 + 1, 2 * off[2] as i64 + 1];
        let t = [0usize, 1, 2].map(|i| (0..3).map(|j| q[i][j] * c[j]).sum::<i64>());
        t.map(|v| (v - 1).div_euclid(2))
    }).collect();
    (block, snap, q)
}

/// The most any point of a piece lying at `pose` moves along any one axis
/// when squared up as `block` (from [`square`], turned by `q`) placed at
/// offset `d` (cells): over each corner of each of its cells, from where it
/// lies to where the block puts that corner, µm (rounded; the lead's
/// ruling of #52: per axis, as snapping to the nearest cell moves a point
/// at most half a cell along each). Corners bound every point: a cell
/// moves rigidly, and its furthest point from its own image is a corner.
fn square_move_um(pose: &Pose, cells: &[([i32; 3], Cell)], block: &[[i64; 3]], q: &[[i64; 3]; 3], d: [i64; 3]) -> i64 {
    let mut worst = 0i64;
    for ((off, _), b) in cells.iter().zip(block) {
        let placed = [0usize, 1, 2].map(|a| (b[a] + d[a]) as f64 + 0.5);
        for k in 0..8 {
            let e = [(k & 1) as f64 - 0.5, ((k >> 1) & 1) as f64 - 0.5, ((k >> 2) & 1) as f64 - 0.5];
            let real = *pose * Vector::new((off[0] as f32 + 0.5 + e[0] as f32) * CELL_M, (off[1] as f32 + 0.5 + e[1] as f32) * CELL_M, (off[2] as f32 + 0.5 + e[2] as f32) * CELL_M);
            let to = [0usize, 1, 2].map(|i| (placed[i] + (0..3).map(|j| q[i][j] as f64 * e[j]).sum::<f64>()) * CELL_M as f64);
            let um = [(to[0] - real.x as f64) * 1e6, (to[1] - real.y as f64) * 1e6, (to[2] - real.z as f64) * 1e6].map(|v| v.round() as i64);
            worst = worst.max(um.iter().map(|v| v.abs()).max().unwrap());
        }
    }
    worst
}

/// Where two things meet at many points, the solver takes four: the deepest, and those furthest
/// round it. Rapier picks them among all within 2 cm of touching, so one of the four may hover
/// 14 mm up and hold nothing, in place of one that bears (bug 90: a big flat piece lying on two
/// edges was held at one end of its loaded edge at a time, sank at the other, and was raised out
/// again, tick after tick). Here the four are picked the same way, but among those that bear:
/// within `BEARS_M` of the deepest, or of touching. Only for a piece that sinks so (`SINKS`): for
/// every piece it would change how each lands, and cost the solver its shortcut for things that
/// have hardly moved, which it takes only where nobody looks at its contacts.
struct Bearing;
impl PhysicsHooks for Bearing {
    fn modify_solver_contacts(&self, c: &mut ContactModificationContext) {
        let (at1, at2) = (*c.colliders[c.collider1].position(), *c.colliders[c.collider2].position());
        let Some(m) = c.rigid_mut() else { return };
        let pts = &m.manifold.points;
        if pts.len() <= 4 || m.solver_contacts.is_empty() { return }
        let deepest = (0..pts.len()).min_by(|&a, &b| pts[a].dist.total_cmp(&pts[b].dist)).expect("points");
        let bears = pts[deepest].dist.max(0.0) + BEARS_M;
        // (Rapier's four all bear: they are the same four.)
        if m.solver_contacts.iter().all(|s| s.dist <= bears) { return }
        let from = pts[deepest].local_p1;
        let best = |by: &dyn Fn(Vector) -> f32, but: &[usize]| {
            let mut best: Option<(f32, usize)> = None;
            for (i, p) in pts.iter().enumerate() {
                if p.dist > bears || but.contains(&i) { continue }
                let v = by(p.local_p1 - from);
                if best.is_none_or(|b| v > b.0) { best = Some((v, i)) }
            }
            best.map(|b| b.1)
        };
        let mut four = vec![deepest];
        if let Some(far) = best(&|d| d.length_squared(), &four) {
            four.push(far);
            let across = (pts[far].local_p1 - from).cross(m.manifold.local_n1);
            let sides = [best(&|d| -d.dot(across), &four), best(&|d| d.dot(across), &four)];
            for i in sides.into_iter().flatten() { if !four.contains(&i) { four.push(i) } }
        }
        four.sort_unstable();
        let (at1, at2) = (m.manifold.subshape_pos1().map_or(at1, |p| at1 * *p), m.manifold.subshape_pos2().map_or(at2, |p| at2 * *p));
        let like = m.solver_contacts[0];
        m.solver_contacts.clear();
        for i in four {
            let (p, mut s) = (&pts[i], like);
            s.contact_id = [i as u32 | if p.data.impulse == 0.0 { 1 << 31 } else { 0 }];
            (s.anchor1, s.anchor2, s.dist) = (at1 * p.local_p1, at2 * p.local_p2, p.dist);
            m.solver_contacts.push(s);
        }
    }
}
/// Whether a piece is nothing but leaves and grass.
fn foliage(p: &Piece) -> bool { p.cells.iter().all(|(_, c)| c.substance == GRASS || c.substance == LEAVES) }

/// Whether a sleeping piece, or what it touches, is hot enough to burn:
/// one of its cells at ignition (its surface), or lit or flaming; or a lit
/// or flaming grid cell where one of them lies or beside it.
fn hot(w: &World, p: &Piece) -> bool {
    let subs = &w.subs;
    if p.cells.iter().any(|(_, c)| c.lit || c.flame.0 != 0 || ((c.solid[crate::cell::VOLATILE].0 > 0 || c.solid[crate::cell::CHAR].0 > 0) && c.surface_temperature(subs) >= crate::chem::IGNITION)) { return true }
    let Some(a) = p.asleep.as_ref() else { return false };
    a.map.iter().any(|q| [[0i64, 0, 0], [1, 0, 0], [-1, 0, 0], [0, 1, 0], [0, -1, 0], [0, 0, 1], [0, 0, -1]].iter().any(|d| {
        let r = [q[0] as i64 + d[0], q[1] as i64 + d[1], q[2] as i64 + d[2]];
        if !w.inside(r[0], r[1], r[2]) { return false }
        let c = w.get(r[0] as usize, r[1] as usize, r[2] as usize);
        c.lit || c.flame.0 != 0
    }))
}

/// Heat a sleeping cell exchanges with the cell it lies in, per exposed
/// face (none of its own piece beside it), per mK of difference, µJ: 16
/// W/m²K (still air, 10, and thermal radiation at room temperature,
/// linearised, 6) for a 50 ms tick (8 on a 10 cm face).
const EXCHANGE_PER_FACE: i64 = 8 * FACE_MM2 / 10_000;
/// [`EXCHANGE_PER_FACE`]'s W/m²K, and its still air's alone: a cell that
/// stood in the grid for radiation ([`Bodies::radiated`]) has radiated for
/// itself, so only the air's part is left.
const EXCHANGE_LINEAR: i128 = 16;
const EXCHANGE_CONVECTION: i128 = 10;
// At 10 cm these are the numbers they were written as.
#[cfg(not(feature = "cell-5cm"))]
const _: () = assert!(CELL_M.to_bits() == 0.1f32.to_bits() && PUSH_MAX_M.to_bits() == 0.05f32.to_bits() && MAX_SQUARE_MOVE_UM == 50_000 && SUBSTEPS == 4 && INSET.to_bits() == 0.004f32.to_bits() && EXCHANGE_PER_FACE == 8 && MARGIN == 6 && (10.0 / CELL_MM as f32).to_bits() == 0.1f32.to_bits() && (5.0 / CELL_MM as f32).to_bits() == 0.05f32.to_bits() && (1.0 / CELL_MM as f32).to_bits() == 0.01f32.to_bits());
#[cfg(feature = "cell-5cm")]
const _: () = assert!(CELL_M.to_bits() == 0.05f32.to_bits() && PUSH_MAX_M.to_bits() == 0.025f32.to_bits() && MAX_SQUARE_MOVE_UM == 25_000 && SUBSTEPS == 8 && INSET_UM == 2_000 && EXCHANGE_PER_FACE == 2 && MARGIN == 12);

/// A sleeping piece's cells exchange heat and pore gas with the grid cells
/// they lie in: their surface with the cell's gas (convection and
/// radiation, by exposed face), their surface with their core, and their
/// pore gas with the cell's gas by volume; each move at most a quarter of
/// what would even the two out, so nothing overshoots. Pairwise, so the
/// books stay exact.
fn exchange(w: &mut World, p: &mut Piece, skip: &std::collections::BTreeSet<[usize; 3]>, radiated: &std::collections::BTreeSet<(u64, u32)>) {
    let Some(a) = p.asleep.as_ref() else { return };
    let map = a.map.clone();
    let own: std::collections::BTreeSet<[usize; 3]> = map.iter().copied().collect();
    let subs = w.subs.clone();
    for (k, g) in map.iter().enumerate() {
        if w.try_idx(g[0], g[1], g[2]).is_none() || skip.contains(g) { continue }
        let mut gc = *w.get(g[0], g[1], g[2]);
        // Its gas: an open cell's, or the air among grass (bug 109: a stone
        // in grass traded nothing and never cooled); not ground it sank into.
        if gc.substance != NONE && gc.solid_mass().0 > 0 && !gc.permeable(&subs) { continue }
        let bc = &mut p.cells[k].1;
        // Surface with the cell's gas.
        let faces = [[1i64, 0, 0], [-1, 0, 0], [0, 1, 0], [0, -1, 0], [0, 0, 1], [0, 0, -1]].iter().filter(|d| { let r = [g[0] as i64 + d[0], g[1] as i64 + d[1], g[2] as i64 + d[2]]; r.iter().any(|v| *v < 0) || !own.contains(&r.map(|v| v as usize)) }).count() as i64;
        let (cs, cg) = (bc.skin_capacity(&subs).0, gc.gas_capacity().0);
        if cs > 0 && cg > 0 && faces > 0 {
            let dt = (bc.surface_temperature(&subs).0 - gc.gas_temperature().0) as i128;
            // (Capacities in nJ/K, temperatures in mK: µJ = C × T / 10⁶.)
            let cap = dt.abs() * cs.min(cg) as i128 / 4 / 1_000_000;
            // 16 W/m²K, or the still air's 10 where radiation saw the cell.
            let per = if radiated.contains(&(p.id, k as u32)) { EXCHANGE_CONVECTION } else { EXCHANGE_LINEAR };
            let q = (EXCHANGE_PER_FACE as i128 * faces as i128 * dt * per / EXCHANGE_LINEAR).clamp(-cap, cap) as i64;
            bc.skin.0 -= q;
            gc.energy.0 += q;
        }
        // Surface with core, by the grid's own rule (`chem`'s): an opaque
        // solid's conductivity across half a cell, a twig's or blade's over
        // its own thickness (`chem::blade_core`); at most what evens them.
        // (It was an eighth of their gap a tick, whatever the substance: a
        // sleeping stone's core followed its skin, where a grid stone's
        // lags by hundreds of kelvin as a real one's does.)
        let cc = bc.core_capacity(&subs).0;
        if cs > 0 && cc > 0 {
            let g = if bc.opaque(&subs) { Conductance(subs[bc.substance as usize].conductivity * 2 * CELL_MM) } else { crate::chem::blade_core(bc, &subs) };
            let mut q = (g * (bc.surface_temperature(&subs) - bc.solid_temperature(&subs))) * crate::world::TICK;
            let shared = (bc.skin + bc.solid_energy) / (HeatCapacity(cs) + HeatCapacity(cc));
            let limit = bc.skin - HeatCapacity(cs) * shared;
            if q.0.abs() > limit.0.abs() { q = limit }
            bc.skin -= q;
            bc.solid_energy += q;
        }
        // Pore gas with the cell's gas: each gas carries its own heat,
        // c_v × T at the temperature of the gas it leaves, and vapour its
        // latent heat L₀ too (as the gas's energy is made up: see
        // `Cell::gas_temperature`), so neither side's temperature moves.
        // (Air blows through a cell of grass or leaves: it is the grid's, not the piece's. See
        // `lift_out`.)
        let shut_in = !bc.permeable(&subs) || bc.gas_mass().0 > 0;
        let (vb, vg) = (if shut_in { bc.gas_volume_ml(&subs) } else { 0 } as i128, gc.gas_volume_ml(&subs) as i128);
        if vb > 0 && vg > 0 {
            let (tb, tg) = (bc.gas_temperature(), gc.gas_temperature());
            let mut e = Energy(0);
            for k in 0..bc.gas.len() {
                let (b, g) = (bc.gas[k].0 as i128, gc.gas[k].0 as i128);
                let d = ((b * vg - g * vb) / (vb + vg) / 8) as i64;
                if d == 0 { continue }
                bc.gas[k].0 -= d;
                gc.gas[k].0 += d;
                let t = if d > 0 { tb } else { tg };
                e += (Mass(d) * crate::substance::GAS_SPECIFIC_HEAT[k]) * t;
                if k == crate::substance::Gas::Vapour as usize { e += Mass(d) * crate::substance::LATENT_HEAT_VAPOUR }
            }
            bc.energy -= e;
            gc.energy += e;
        }
        // Its water freezes and thaws as a grid cell's does.
        crate::chem::freeze_and_melt(bc, &subs);
        w.set(g[0], g[1], g[2], gc);
    }
    // By contact, with the solid of each grid cell its samples touch
    // (`World::lying_touch`): the ground it rests on, or the grass it lies
    // in (bug 109). Two half cells in series and the contact between them
    // (`CONTACT_H`), over the share of a face its touching samples make (16
    // a face), surface to surface; at most a quarter of what would even the
    // two out.
    let touch = w.lying_touch.get(&p.id).cloned().unwrap_or_default();
    for (k, g, n) in touch {
        if w.try_idx(g[0], g[1], g[2]).is_none() || skip.contains(&g) { continue }
        let mut gc = *w.get(g[0], g[1], g[2]);
        if gc.substance == NONE || gc.solid_mass().0 <= 0 { continue }
        let bc = &mut p.cells[k as usize].1;
        if !bc.has_solid() { continue }
        let (ha, hb) = (crate::transport::side(bc, &subs, w.ambient).half.0 as i128, crate::transport::side(&gc, &subs, w.ambient).half.0 as i128);
        let hc = (CONTACT_H * FACE_MM2 / 1_000) as i128;
        if ha <= 0 || hb <= 0 { continue }
        // µW/K, over the touching share of a face.
        let g_face = ha * hb * hc / (hb * hc + ha * hc + ha * hb) * n as i128 / 16;
        let skin = |c: &Cell| c.skin_capacity(&subs).0 > 0;
        let (ca, cb) = (if skin(bc) { bc.skin_capacity(&subs).0 } else { bc.core_capacity(&subs).0 }, if skin(&gc) { gc.skin_capacity(&subs).0 } else { gc.core_capacity(&subs).0 });
        if ca <= 0 || cb <= 0 { continue }
        let dt = (bc.surface_temperature(&subs).0 - gc.surface_temperature(&subs).0) as i128;
        let cap = dt.abs() * ca.min(cb) as i128 / 4 / 1_000_000;
        // G [µW/K] × ΔT [mK] / 1000 × TICK [ms] / 1000 is µJ.
        let q = (g_face * dt * crate::world::TICK.0 as i128 / 1_000_000).clamp(-cap, cap) as i64;
        if q == 0 { continue }
        if skin(bc) { bc.skin.0 -= q } else { bc.solid_energy.0 -= q }
        *gc.surface_store(&subs) += Energy(q);
        w.set(g[0], g[1], g[2], gc);
    }
}

#[cfg(test)]
mod near_box_tests {
    use super::*;

    /// A solid block of cells, `n` a side.
    fn block(n: i32) -> Vec<([i32; 3], Cell)> {
        let mut out = Vec::new();
        for z in 0..n { for y in 0..n { for x in 0..n { out.push(([x, y, z], Cell::default())) } } }
        out
    }

    /// For two blocks set against each other at many tilts and gaps, the
    /// contacts found through `near_box_pairs` are every contact of every
    /// pair of their boxes (bug 79: the same points, from far fewer pairs).
    #[test]
    fn near_pairs_miss_no_contact() {
        let mut checked = 0;
        let mut seed = 7u64;
        let mut r = || { seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407); (seed >> 33) as f32 / (1u64 << 31) as f32 };
        // Near the origin, far from it (where µm rounding is coarsest), and
        // at negative coordinates (the grid's squares round down there);
        // blocks of near and of very different size (a 1-cell block on a
        // 6-cell one sits inside a single square of the other's grid).
        for (o, na, nb) in [(1.0f32, 4, 3), (250.0, 4, 3), (-3.0, 4, 3), (1.0, 6, 1), (-250.0, 1, 6)] {
        let (a, b) = (block(na), block(nb));
        let top = na as f32 * CELL_M;
        let before = checked;
        for _ in 0..60 {
            let pa = Pose::from_parts(Vector::new(o, o, o), Rotation::from_scaled_axis(Vector::new(r() - 0.5, r() - 0.5, r() - 0.5) * 0.6));
            // Its top face, about touching (within ±1.5 cm) b's bottom.
            let pb = Pose::from_parts(Vector::new(o + (r() - 0.5) * top, o + (r() - 0.5) * top, o + top + (r() - 0.5) * 0.03), Rotation::from_scaled_axis(Vector::new(r() - 0.5, r() - 0.5, r() - 0.5) * 0.3));
            let (ma, mb) = (piece_boxes(&pa, &a, false), piece_boxes(&pb, &b, false));
            let all: Vec<_> = ma.iter().flat_map(|x| mb.iter().flat_map(move |y| crate::support::contacts(x, y))).collect();
            let near: Vec<_> = near_box_pairs(&ma, &mb, crate::support::GAP_UM + 1_000).into_iter().flat_map(|(i, j)| crate::support::contacts(&ma[i], &mb[j])).collect();
            assert_eq!(all, near, "at {o} m, blocks of {na} and {nb}");
            if !all.is_empty() { checked += 1 }
        }
        assert!(checked - before >= 15, "at {o} m, blocks of {na} and {nb}: only {} of 60 tilts touched", checked - before);
        }
        assert!(checked >= 100, "only {checked} of the tilts touched");
    }
}

#[cfg(test)]
mod displaced_water_tests {
    use super::*;
    use crate::substance::{BRICK, IRON, STONE};
    use crate::units::celsius;

    type Spots = std::collections::BTreeSet<[usize; 3]>;

    /// [`displace_water`] as first written: a walk through the whole piece for every wet cell.
    #[allow(clippy::type_complexity)]
    fn displace_water_by_walks(w: &World, at: &[([usize; 3], Cell)], taken: &Spots, spots: &Spots) -> Option<(Vec<Vec<([usize; 3], i64)>>, std::collections::BTreeMap<[usize; 3], i64>)> {
        let mut added: std::collections::BTreeMap<[usize; 3], i64> = Default::default();
        let mut out = Vec::new();
        let open = |r: [usize; 3]| { let c = w.get(r[0], r[1], r[2]); c.substance == NONE && c.solid_mass().0 == 0 && !taken.contains(&r) && !spots.contains(&r) };
        for (q, c) in at {
            let there = w.get(q[0], q[1], q[2]);
            let mut excess = there.water.0 - soaks_up(c, there, &w.subs)?;
            let mut moves: Vec<([usize; 3], i64)> = Vec::new();
            for whole in [false, true] {
                let mut front = vec![*q];
                let mut seen = Spots::from([*q]);
                let mut k = 0;
                while whole && k < front.len() {
                    for d in NOT_DOWN.into_iter().chain([[0, 0, -1]]) { if let Some(r) = step_to(w, front[k], d) { if spots.contains(&r) && seen.insert(r) { front.push(r) } } }
                    k += 1;
                }
                for _ in 0..DISPLACE_REACH {
                    if excess == 0 { break }
                    let mut next = Vec::new();
                    for f in &front {
                        for d in NOT_DOWN {
                            let Some(r) = step_to(w, *f, d) else { continue };
                            if !seen.insert(r) || !open(r) { continue }
                            let have = w.get(r[0], r[1], r[2]).water.0 + w.get(r[0], r[1], r[2]).ice.0 + added.get(&r).copied().unwrap_or(0);
                            let take = (WATER_PER_CELL.0 - have).clamp(0, excess);
                            if take > 0 {
                                match moves.iter_mut().find(|m| m.0 == r) { Some(m) => m.1 += take, None => moves.push((r, take)) }
                                *added.entry(r).or_default() += take;
                                excess -= take;
                            }
                            next.push(r);
                        }
                    }
                    front = next;
                }
            }
            if excess > 0 { return None }
            out.push(moves);
        }
        Some((out, added))
    }

    /// The water a piece displaces goes where a walk through the piece for each of its cells would
    /// take it, to the microgram and in the same order: blocks, slabs and scattered cells, in
    /// puddles and pools, among stones and cells that other pieces lie in; and in the last 300
    /// scenes some of the water frozen, which takes up room and never moves.
    #[test]
    fn water_from_under_a_piece_goes_where_a_walk_for_each_cell_takes_it() {
        let t = celsius(15);
        let mut rng = crate::rng::Stream(8);
        let mut below = |n: usize| rng.below(n as u64) as usize;
        let (mut went, mut under, mut stuck) = (0, 0, 0);
        let mut on_ice = 0;
        for scene in 0..900 {
            let mut w = World::new(14, 14, 6, 1, t);
            let subs = w.subs.clone();
            let deep = [20, 50, 90, 100][below(4)];
            // (Often a roof low over it, with holes: no way out but round the sides.)
            let roof = [0, 0, 30, 38, 40][below(5)];
            let stones = [0, 4, 12][below(3)];
            for z in 0..3 { for y in 0..14 { for x in 0..14 {
                let c = if z == 0 || below(40) < stones { Cell::solid_of(STONE, 1000, 2, t, &subs) } else if z == 1 || below(3) == 0 { Cell::puddle(1 + below(deep) as i64, t, &subs) } else { continue };
                let mut c = c;
                if scene >= 600 && c.substance == NONE && below(12) == 0 { c.ice = Mass(c.water.0 * (1 + below(4) as i64) / 4); c.water -= c.ice; c.set_temperature(celsius(0), &subs) }
                w.set(x, y, z, c);
            } } }
            let (nx, ny, nz) = (1 + below(12), 1 + below(12), 1 + below(2));
            for y in 0..14 { for x in 0..14 { if below(40) < roof { w.set(x, y, 1 + nz, Cell::solid_of(STONE, 1000, 2, t, &subs)) } } }
            let (x0, y0, gaps) = (below(15 - nx), below(15 - ny), [0, 0, 5, 20][below(4)]);
            let mut spots = Spots::new();
            for z in 1..1 + nz { for y in y0..y0 + ny { for x in x0..x0 + nx {
                if below(40) >= gaps && w.get(x, y, z).substance == NONE { spots.insert([x, y, z]); }
            } } }
            let taken: Spots = (0..below(12)).map(|_| [below(14), below(14), 1 + below(3)]).filter(|q| !spots.contains(q)).collect();
            let mut at: Vec<([usize; 3], Cell)> = spots.iter().map(|q| (*q, Cell::solid_of([IRON, BRICK][below(2)], 1000, 0, t, &subs))).collect();
            for k in (1..at.len()).rev() { at.swap(k, below(k + 1)) }
            let new = displace_water(&w, &at, &taken, &spots, &mut 0);
            assert_eq!(new, displace_water_by_walks(&w, &at, &taken, &spots), "scene {scene}");
            match new {
                None => stuck += 1,
                Some((moves, added)) => {
                    went += 1;
                    on_ice += at.iter().any(|(q, _)| w.get(q[0], q[1], q[2]).ice.0 > 0) as i32;
                    for (q, c) in &at { let i = w.get(q[0], q[1], q[2]).ice.0; assert!(i == 0 || i <= c.water_capacity(&subs).0, "scene {scene}: ice with no room") }
                    for (q, m) in &added { let c = w.get(q[0], q[1], q[2]); assert!(c.water.0 + c.ice.0 + m <= WATER_PER_CELL.0, "scene {scene}: too full") }
                    // (Out from under others: more than its own four steps.)
                    if moves.iter().zip(&at).any(|(m, (q, _))| m.iter().any(|(r, _)| (0..3).map(|a| r[a].abs_diff(q[a])).sum::<usize>() > DISPLACE_REACH)) { under += 1 }
                }
            }
        }
        assert!(on_ice > 10, "{on_ice} pieces took ice in");
        assert!(went > 300 && under > 50 && stuck > 10, "{went} went, {under} of them from under others; {stuck} found no room");
    }

    /// How many cells are looked at for the water under a wide slab grows as the slab does, not as
    /// its square: a slab of 32 x 32 on a puddle 2 cm deep stopped the game for 2.5 s. (Counted,
    /// not timed.)
    #[test]
    fn the_work_for_water_under_a_slab_grows_as_the_slab_does() {
        let t = celsius(15);
        let work = |n: usize, rim: usize, roof: bool| {
            let side = n + 2 * rim + 2;
            let mut w = World::new(side, side, 8, 1, t);
            let subs = w.subs.clone();
            for z in 0..8 { for y in 0..side { for x in 0..side {
                let wall = z == 0 || (roof && z == 3) || x == 0 || y == 0 || x == side - 1 || y == side - 1;
                if wall { w.set(x, y, z, Cell::solid_of(STONE, 1000, 2, t, &subs)) } else if z == 1 { w.set(x, y, z, Cell::puddle(20, t, &subs)) }
            } } }
            let spots: Spots = (0..2 * n * n).map(|i| [1 + rim + i % n, 1 + rim + i / n % n, 1 + i / (n * n)]).collect();
            let at: Vec<_> = spots.iter().map(|q| (*q, Cell::solid_of(IRON, 1000, 0, t, &subs))).collect();
            let mut looked = 0;
            let went = displace_water(&w, &at, &Spots::new(), &spots, &mut looked).is_some();
            println!("{n} x {n}, rim {rim}, roof {roof}: went {went}, looked at {looked} cells, {} for each of the slab's", looked / at.len() as u64);
            assert!(went, "{n} x {n}: the water has room");
            looked / at.len() as u64
        };
        // (A walk for each wet cell looks at some 6,000 for each of a slab of 32 x 32, and four
        // times that at 64 x 64.)
        for rim in [8, 1] {
            let each = [8, 16, 32, 64].map(|n| work(n, rim, false));
            assert!(each[3] <= each[0], "{each:?} looks for each cell of the slab");
        }
        // With a roof on it, the way is out at the sides, and longer the wider it is.
        let each = [8, 16, 32].map(|n| work(n, 24, true));
        assert!(each[2] < 200, "{each:?} looks for each cell of the slab, under a roof");
    }
}

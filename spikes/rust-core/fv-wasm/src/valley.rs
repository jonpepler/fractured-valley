//! The sandbox's generated valley: a box of fv-core's generated world
//! (terrain, river, forest) on two levels, 10 cm where something happens
//! and 40 cm elsewhere, with bricks nobody has touched not resident at
//! all (the generator holds them). See fv-core `levels` and `gen`.
//!
//! Everything about the world is fv-core's: this file builds the box,
//! holds a tool's edit until its brick is at 10 cm (a `Put` on a coarse
//! brick is refused and asks for the brick to be refined), and makes the
//! view.
//!
//! **Levels don't show.** The solid world is 10 cm everywhere (a coarse
//! brick keeps its solids cell by cell; a brick that isn't resident is what
//! the generator says, plus edits), so the view draws it at 10 cm
//! everywhere: the refined bricks from the simulation each tick, the rest
//! from their cells here, kept per brick. How fine the view draws follows
//! the zoom, never the simulation ([`Valley::set_detail`]): 10 cm, or
//! 40 cm blocks summarised from the cells (refined bricks too) once a
//! 10 cm cell is too small to see.
//!
//! **Light for the quiet land.** The simulation lights only its refined
//! bricks at 10 cm. The rest is lit view only, by [`QuietLight`]:
//! the same sun and sky (direction, strength, colour), on the cell's faces
//! that see the sun, through whatever stands in the way toward the sun
//! (traced cell by cell: a solid stops it, grass and leaves let some
//! through), plus the sky it sees. Its constants are fitted to what the
//! simulation gives the same cells at 10 cm (example `valley_light`, test
//! `quiet_light_matches_the_simulation`). A refined cell the simulation's
//! light never reached gets it too. What's traced here is kept as shares
//! (how much of the sun, the sky above and the moon reach each cell or
//! block, [`Drawn`]) and sent so: the screen multiplies in the sky now
//! (`fv_draw::far_light`), so the far land follows the sky in the frame
//! it changes, and only a sweep of the shadows as the sun or moon moves
//! (or an edit) sends a brick again.
//!
//! The view costs what changes, not what the box holds:
//! - a quiet brick is drawn again only when it, a neighbour, or what's
//!   above it or between it and the sun changes: its level, or a refined
//!   brick's solids (checked each view by a signature);
//! - each brick keeps its own drawn cells;
//! - columns are worked through nearest the camera's focus first, within a
//!   time budget a frame, so a big valley's first frame is quick and the
//!   rest fills in; only the layers the generator says aren't uniform
//!   stone or air (`Generator::column_span`) are generated;
//! - the screen gets only the changed bricks;
//! - zoomed in, only what's on screen ([`Valley::set_screen`]) is drawn at
//!   10 cm; the rest stays at 40 cm (drawn at 10 cm when it comes on
//!   screen), so zooming in redraws the screen, not the valley, and the
//!   40 cm drawing shows until then.

use fv_core::cell::{Cell, CHAR, MINERAL, VOLATILE};
use fv_core::gen::{Edits, Generator, Params as GenParams};
use fv_core::rad::Sky;
use fv_core::sim::{Command, Sim};
use fv_core::substance::{Substance, GRASS, LEAVES, NONE, STONE, WOOD};
use fv_core::substance::Gas;
use fv_core::view::{cell_view, char_shown, Haze, View, ViewCell, AIR, POROUS, SOLID};
use fv_core::world::{World, B, BRICK_CELLS};
use std::cell::RefCell;
use std::collections::{BTreeSet, HashMap};

/// Cells on a side of a coarse drawn block: 40 cm, the coarse level's cell.
pub const BLOCK: usize = 4;
/// A brick's level, as the view reports it (room for coarser levels).
pub const LEVEL_NONE: u8 = 0;
pub const LEVEL_40CM: u8 = 1;
pub const LEVEL_10CM: u8 = 2;
/// How fine the view draws: cells on a side of what it draws.
pub const DETAIL_10CM: u8 = 1;
pub const DETAIL_40CM: u8 = BLOCK as u8;
/// In a [`Patch`], a brick's level with this bit set: drawn at 40 cm
/// (blocks), else at 10 cm (cells).
pub const DRAWN_40CM: u8 = 0x80;
/// A patched brick's level carries this when its sun's latest trace is an
/// odd-numbered sweep's ([`Valley::far_blend`]).
pub const TRACED_ODD: u8 = 0x40;

/// The share of the sky a solid's open side takes when its top is shut (a
/// cliff's face, far land): half, as a wall sees half the sky, as far as
/// it's open 45° up out of the side. **A stand-in:** the simulation sends
/// no sky light in through a cell's sides today, so a refined cliff face
/// gets none; this keeps far cliffs from going black at dusk. When the
/// engine's sky enters through the sides (the "sky light" job, engine,
/// 2026-12-25), set this to 0 or fit it against refined walls, or the two
/// will count the sky twice. It's a fixed number, not one that follows the
/// refined light: test `side_faces_take_half_the_sky_until_the_engine_sends_it`.
pub const SIDE_SKY: f32 = 0.5;

/// How much of an open top's sky share comes from straight up (the rest
/// from four rays 45° up, one each way): a top under a tree's crown or a
/// cliff's lip still sees the sky round it, and one beside a wall or at a
/// crown's edge sees less, as the simulation's sky light comes in at every
/// angle. Measured against refined soil and leaves under an overcast sky
/// (example `light_fit`): one ray up left soil under leaves at a fifteenth
/// of the simulation's light, drew stone under a crown black at dusk, and
/// left leaves at a crown's edge a fifth too bright. Traced for every open
/// top, so there's no step at a crown's edge.
pub const SKY_UP: f32 = 0.5;
/// How many 40 cm blocks the four slanted sky rays go before the rest of
/// the way counts as open (what hides the sky at 45° is near: a crown, a
/// wall, a cliff's lip): they'd otherwise run to the top of the box, and
/// made drawing a brick about two-thirds slower.
pub const SKY_SIDE_STEPS: u32 = 12;

/// [`Drawn::faces`], in the world's frame (the screen turns them): which
/// sides are open (not against an opaque cell), which of the four cells
/// beside the one above are opaque (for the top's shading), porous, wet
/// (open water on its top), open to the sky.
pub const OPEN_PX: u16 = 1;
pub const OPEN_NX: u16 = 2;
pub const OPEN_PY: u16 = 4;
pub const OPEN_NY: u16 = 8;
pub const OPEN_PZ: u16 = 16;
pub const ABOVE_NX: u16 = 32;
pub const ABOVE_PX: u16 = 64;
pub const ABOVE_NY: u16 = 128;
pub const ABOVE_PY: u16 = 256;
pub const IS_POROUS: u16 = 512;
pub const IS_WET: u16 = 1024;
pub const SKY: u16 = 2048;

/// What a 40 cm block looks like: nothing, or a kind and substance
/// (`water` for open water, a substance id past the table's).
#[derive(Copy, Clone, Debug, PartialEq, Eq, Default)]
pub struct Look { pub kind: u8, pub substance: u8 }

/// A brick whose column hasn't been worked through yet.
const UNKNOWN: u8 = u8::MAX;

/// One drawn cell (10 cm: `l` its index in its brick) or block (40 cm:
/// `l` which eighth of its brick, x fastest): its faces ([`OPEN_PX`] …),
/// substance, how charred and how much is left (as [`ViewCell`]), the open
/// water on its top (tenths of a mm), and its light as shares ([`share_q`]):
/// how much of the sun (on its faces toward it), of the sky above and of
/// the moon reach it. The screen lights it with the sky now
/// ([`QuietLight::lit`]), so it follows the sky in the frame the sky
/// changes; `sun` and `moon` are traced toward the sun and moon as they
/// were when the brick was last drawn, kept up by a sweep as they move.
/// `was` and `older` are the sun's share as the two traces before `sun`
/// gave it (view only): the screen draws the whole field moving from one
/// sweep's shadows to the next together ([`Valley::far_blend`]), not each
/// brick as its trace comes.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Drawn { pub l: u16, pub faces: u16, pub substance: u8, pub char: u8, pub left: u8, pub sparse: u8, pub water: u16, pub sun: u8, pub was: u8, pub older: u8, pub sky: u8, pub moon: u8 }

pub use fv_draw::far_light::{share_of, share_q};

/// The light the screen draws far land with (`fv_draw::far_light`).
pub type QuietLight = fv_draw::far_light::FarLight;

/// [`QuietLight`] of the simulation's `sky`.
pub fn quiet_light(sky: &Sky) -> QuietLight {
    QuietLight::of(&fv_draw::far_light::SkyIn { sun_w_m2: sky.sun_w_m2, sun_dir: sky.sun_dir, sky_w_m2: sky.sky_w_m2, moon_uw_m2: sky.moon_uw_m2, moon_dir: sky.moon_dir })
}

/// A drawn cell's `faces` as the far light takes them
/// (`fv_draw::far_light::PX` …: its open faces, and whether porous).
pub fn far_faces(faces: u16) -> u8 { (faces & 31) as u8 | if faces & IS_POROUS != 0 { fv_draw::far_light::POROUS } else { 0 } }

/// The light now on a drawn cell or block, as the screen gives it.
pub fn drawn_light(light: &QuietLight, d: &Drawn) -> [f32; 3] { light.lit(far_faces(d.faces), share_of(d.sun), share_of(d.sky), share_of(d.moon)) }

use fv_draw::far_light::toward;

/// A new sweep of the shadows starts once the last is done and the sun or
/// moon has moved more than this (1°: the cosine of the angle between).
const SWEEP_COS: f32 = 0.999_847_7;
/// The open ground's light (green, W/m²) below which refined cells begin to
/// be drawn by their shares, and below which wholly ([`Valley::near_weight`]).
const NEAR_FROM_W_M2: f32 = 1.0;
const NEAR_ALL_W_M2: f32 = 0.1;
/// A kept refined cell not traced yet ([`Valley::near`]).
const NEAR_UNTRACED: u16 = u16::MAX;
/// How long a view may spend tracing near cells again (ms).
const NEAR_REFRESH_MS: f64 = 3.0;
/// At most this many cells' shares traced for the first time in one view
/// (each a few beams): when the near shares first come on, or a brick is
/// first refined, the rest follow over the next views, their light the
/// packets' meanwhile, so no frame stalls.
const NEAR_FIRST_PER_VIEW: u32 = 6000;
/// The sun more than this far (10°) from where it was at the last change
/// of the sky is a jump of the clock or a new sky, not its turning.
const JUMP_COS: f32 = 0.984_807_7;
/// Views over which the drawing eases to the latest sweep's shadows once
/// no sweep runs ([`Valley::far_blend`]).
pub const SETTLE_VIEWS: f32 = 8.0;

/// The faintest light [`light_q`] keeps, as a power of two of W/m²
/// (2^-30, about 1 nW/m²):
/// far under starlight, which the screen draws (from 1/1024 W/m², as it
/// was, all ground lit by the twilight below -8°, the stars or a moon
/// short of full came to the screen as none and was drawn black).
pub const LIGHT_Q_FLOOR_LOG2: f32 = -30.0;
/// Light (W/m²) to 16 bits: 1024 steps a doubling (each within 0.034 %)
/// from 2^-30 W/m² to 2^34 (0: none), so a drawn cell's light compares
/// exactly.
pub fn light_q(v: f32) -> u16 {
    // (Within half a step of the floor is none, not the first step.)
    let q = if v > 0.0 { ((v.log2() - LIGHT_Q_FLOOR_LOG2) * 1024.0).round() } else { 0.0 };
    if q < 1.0 { 0 } else { q.min(65535.0) as u16 }
}
/// [`light_q`]'s inverse.
pub fn light_of(q: u16) -> f32 { if q == 0 { 0.0 } else { (q as f32 / 1024.0 + LIGHT_Q_FLOOR_LOG2).exp2() } }

/// What plants let through: how deep a full cell of grass, of leaves, is for
/// light (its natural log's fall straight across; anything else porous 0.36),
/// for a beam (the sun's, the moon's) and for the sky's light, which comes
/// from all round; and how much of what a beam loses the plants scatter on
/// (`build`): a beam `t` deep in plants gives (1 + build · t) e^(-t), the
/// build-up factor of light in a cloud or gamma rays in a wall (Berger's
/// form, first term). Fitted to the simulation, not measured from plants
/// (example `far_light_fit`, which says to which rows; it fits them again).
/// They must be fitted again if a plant's surface or colour changes. As a
/// check on the size: a full cell shows 6.9 m² of grass a m² on one side, or
/// 3.4 of leaves, and a leaf lying any way casts half its area, so straight
/// across they are 3.4 and 1.7 deep before any light is scattered on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pass { pub beam: [f32; 2], pub sky: [f32; 2], pub build: f32 }
pub const PASS: Pass = Pass { beam: [5.0, 2.1], sky: [1.9151, 1.0], build: 2.0 };
impl Pass {
    fn of(&self, substance: u8, sky: bool) -> f32 { let p = if sky { self.sky } else { self.beam }; match substance { GRASS => p[0], LEAVES => p[1], _ => 0.36 } }
    /// How deep a porous cell's code is: its substance's, [`SPARSE_DEPTH`] of
    /// it if sparse.
    fn code(&self, k: Code, sky: bool) -> f32 { let t = self.of(k & SUBSTANCE_BITS, sky); if k & SPARSE_CODE != 0 { t * SPARSE_DEPTH } else { t } }
    /// The share of the light left `t` deep.
    fn left(&self, t: f32, sky: bool) -> f32 { let l = (-t).exp(); if sky { l } else { ((1.0 + self.build * t) * l).min(1.0) } }
}
/// Deeper than this in plants, no light is left worth the tracing (0.002).
const DEEP: f32 = 9.0;
/// How deep a sparse porous cell (half a cell's fuel, as a dry season's
/// cured grass) is for light, in full cells, for what it lets through:
/// fit to the simulation (as a full cell, the soil beside cured grass was
/// lit ×1.29 too dark).
const SPARSE_DEPTH: f32 = 0.6;

/// How charred a cell is, how much of its solid is left and how sparse it
/// is, 0 … 255 (as fv-core's view has them: `ViewCell::char`, `left`,
/// `sparse`).
fn char_left(c: &Cell, subs: &[Substance]) -> (u8, u8, u8) {
    let s = &subs[c.substance as usize];
    // Against the cell as it was whole (a sparse one, as cured grass, held less).
    let whole = s.full_mass.0 * whole_permille(c, subs) / 1000;
    let full_volatile = whole * s.composition[VOLATILE] / 1000;
    // (Soil, mostly mineral, holds more or less by its depth: as fv-core has it.)
    let char = if s.composition[MINERAL] >= 500 { char_shown(c, s) } else if full_volatile > 0 { (255 - c.solid[VOLATILE].0 * 255 / full_volatile).clamp(0, 255) as u8 } else { 0 };
    let solid = c.solid[VOLATILE].0 + c.solid[CHAR].0 + c.solid[MINERAL].0;
    let left = if whole > 0 { (solid * 255 / whole).clamp(0, 255) as u8 } else { 0 };
    // Against a full cell, for a porous one (what its tuft is thinned by).
    let sparse = if !c.opaque(subs) && c.solid_mass().0 > 0 && s.full_mass.0 > 0 { 255 - (solid * 255 / s.full_mass.0).clamp(0, 255) as u8 } else { 0 };
    (char, left, sparse)
}

/// How much of a full cell of its substance a cell held when whole, per
/// mille: its mineral (ash) against a full cell's, since burning leaves
/// the mineral (1 000 for a substance without one).
fn whole_permille(c: &Cell, subs: &[Substance]) -> i64 {
    let s = &subs[c.substance as usize];
    let full_mineral = s.full_mass.0 * s.composition[MINERAL] / 1000;
    if full_mineral <= 0 { return 1000 }
    (c.solid[MINERAL].0 * 1000 / full_mineral).clamp(1, 1000)
}

/// A cell's look in a byte: 0 air, else its substance, with bit 7 for
/// porous; [`WATER_CODE`] for open water.
type Code = u8;
const POROUS_CODE: u8 = 0x80;
const WATER_CODE: u8 = 0x7f;
fn code_of(c: &Cell, subs: &[Substance]) -> Code {
    if c.substance == NONE || c.solid_mass().0 == 0 { return if c.open_water() { WATER_CODE } else { 0 } }
    if c.opaque(subs) { return c.substance & SUBSTANCE_BITS }
    // A porous cell that held under three quarters of a full cell's solid when whole is sparse.
    let sparse = whole_permille(c, subs) < 750;
    (c.substance & SUBSTANCE_BITS) | POROUS_CODE | if sparse { SPARSE_CODE } else { 0 }
}
/// A code's substance, and the bit marking a sparse porous cell.
const SUBSTANCE_BITS: u8 = 0x3f;
const SPARSE_CODE: u8 = 0x40;
/// Where a brick's cells come from: uniform air or stone (outside its
/// column's span, never resident), the generator, or the world.
const SRC_AIR: u8 = 0;
const SRC_STONE: u8 = 1;
const SRC_GEN: u8 = 2;
const SRC_RES: u8 = 3;
fn opaque(c: Code) -> bool { c != 0 && c != WATER_CODE && c & POROUS_CODE == 0 }
fn porous(c: Code) -> bool { c != WATER_CODE && c & POROUS_CODE != 0 }
fn solid(c: Code) -> bool { c != 0 && c != WATER_CODE }

pub struct Valley {
    /// Box bricks per side.
    pub nb: [usize; 3],
    /// How fine the view draws ([`DETAIL_10CM`], [`DETAIL_40CM`]).
    pub detail: u8,
    /// Each box brick's level when last drawn (`UNKNOWN` before its column
    /// is worked through), and (40 cm) its looks (8 blocks, x fastest),
    /// worked out from its cells when first needed (so a brick's drawing
    /// never waits on its neighbours' columns, and is drawn once).
    level: Vec<u8>,
    looks: RefCell<Vec<Option<[Look; 8]>>>,
    /// Per column: the first and last box layers that may hold anything but
    /// uniform stone (below) or air (above); the top of everything solid in
    /// the box (cells).
    span: Vec<(i32, i32)>,
    top: i64,
    /// Columns not worked through yet, the nearest the focus last.
    todo: Vec<u32>,
    /// The column the camera centres on (box bricks), and the focus `todo`
    /// was sorted for.
    pub focus: [i32; 2],
    sorted_for: [i32; 2],
    /// The bricks resident last frame, and each refined brick's solids'
    /// signature when last seen.
    resident: Vec<u32>,
    /// The bricks the last [`Valley::sync`] marked [`SRC_RES`], whose
    /// marks the next takes off (a fill between views syncs too).
    marked: Vec<u32>,
    sig: HashMap<u32, u64>,
    /// Where each brick's cells come from ([`SRC_AIR`] …), a resident
    /// one's slot in the world, and the cell codes of those the generator
    /// holds (made when first wanted).
    src: Vec<u8>,
    slot: Vec<u32>,
    /// Bricks that were ever resident (generated cells, but maybe edited:
    /// burnt).
    was_res: Vec<bool>,
    codes: RefCell<Vec<Option<Box<[Code; BRICK_CELLS]>>>>,
    /// Each brick's drawn cells or blocks (only bricks that draw any).
    drawn: HashMap<u32, Vec<Drawn>>,
    /// Bricks to draw again, and bricks whose drawing changed since the
    /// screen last heard; whether the screen should drop all it holds.
    dirty: BTreeSet<u32>,
    changed: BTreeSet<u32>,
    reset: bool,
    /// Bricks a change in the world touched (`touch`), drawn with their
    /// new shadows at once rather than faded in with a sweep running: a
    /// felled tree's or a dug pit's shadow shows as soon as it's traced.
    touched: BTreeSet<u32>,
    /// `dirty` in the order it's drawn, the nearest the focus last, and
    /// the focus and count it was sorted for.
    dirty_q: Vec<u32>,
    dirty_for: ([i32; 2], usize),
    /// The light for quiet land, and the sky it's from (`sim.sky` as the
    /// last view or fill read it: shadows are traced toward its sun and moon).
    light: QuietLight,
    sky: Sky,
    /// The shadows' sweep: drawn bricks to trace toward the sun and moon
    /// again (the nearest the focus last), the focus it was sorted for, and
    /// the directions toward the sun and moon the last sweep began at.
    shadows: Vec<u32>,
    shadows_for: [i32; 2],
    swept: [[f32; 3]; 2],
    /// Edits waiting for their brick to be refined.
    pub pending: Vec<Command>,
    /// The id drawn for open water (one past the substance table).
    pub water: u8,
    /// Milliseconds a view may spend working through the valley.
    pub budget_ms: f64,
    /// The last view's ms: bringing the drawing up to date, the refined
    /// cells, the haze.
    pub took_ms: [f64; 3],
    /// About the longest a brick or column has taken lately (ms): work
    /// stops early rather than start one that would end past the budget.
    step_ms: f64,
    /// Sweeps of the shadows begun, and for each drawn brick the sweep
    /// and the way toward the sun it was last traced at (for
    /// [`Valley::shadow_lag`]), and the way its trace before (its `was`)
    /// was at.
    sweeps: u32,
    traced: HashMap<u32, (u32, [f32; 3], [f32; 3])>,
    /// The way toward the sun a drawing traces now, if not the sun's
    /// (`trace_sun`): a brick a change touched is traced again toward its
    /// earlier trace's way as well.
    aim: std::cell::Cell<Option<[f32; 3]>>,
    /// Refined cells' shares of the sun, sky and moon (as the far land's,
    /// traced toward the sweep's sun) and open faces, by brick and cell, for
    /// the picture once the steady light is too faint for whole packets
    /// ([`Valley::near_weight`]); faces [`NEAR_UNTRACED`] not traced yet, 0
    /// none open. A brick a change touches, and all at a new sweep, are
    /// `near_stale`: drawn as they were till traced again, a few a view
    /// ([`Valley::near_refresh`]).
    near: std::cell::RefCell<HashMap<u32, Box<[(f32, f32, f32, u16)]>>>,
    near_stale: BTreeSet<u32>,
    /// First traces this view may still make (`NEAR_FIRST_PER_VIEW`).
    near_first: std::cell::Cell<u32>,
    /// The way the latest drawing traced the sun in this sweep, and in the
    /// sweep before (most bricks' `was` is traced near it), with this
    /// sweep's number.
    dirs: (u32, [f32; 3], [f32; 3]),
    /// How far the drawing has moved from one sweep's shadows to the next
    /// ([`Valley::far_blend`], view only): the bricks in the sweep under
    /// way when it began, the weight it began at, and the weight since the
    /// last ended (it eases to 1 while no sweep runs).
    sweep_n: usize,
    blend_from: f32,
    settle: f32,
    /// Whether the sweep under way (or the last) began with the sun over
    /// 10° from where the last began ([`JUMP_COS`]: a jump of the clock or
    /// a new sky): its traces are drawn at once, not faded in.
    jumped: bool,
    /// Films: every sweep finished before each view, drawn at once
    /// ([`Valley::set_film`]). Off in the game.
    film: bool,
    /// Aiming ahead: how fast the way toward the sun turns (per tick, as
    /// the sky has gone), from where and when it was last seen; how many
    /// ticks the last sweep took, and when this one began (none: none
    /// under way). Shadows are traced for where the sun will be halfway
    /// through their time in use: half a sweep on.
    sun_rate: [f32; 3],
    sun_seen: ([f32; 3], u64),
    sweep_ticks: u64,
    sweep_began: Option<u64>,
    /// Bricks drawn so far (one drawn twice counts twice): wasted work shows.
    pub draws: u64,
    /// What the screen shows (`None`: draw everything at `detail`), and
    /// per column whether it's on it.
    screen: Option<Screen>,
    shown: Vec<bool>,
    /// The detail each brick was last drawn at (0: not yet).
    drawn_at: Vec<u8>,
    /// Bricks to draw again once nothing else waits: gone off screen, back
    /// to 40 cm.
    later: BTreeSet<u32>,
    /// What plants let through ([`PASS`]; the fit tries others).
    pub pass: Pass,
}

/// What the screen shows, for drawing only that at 10 cm: the camera's
/// centre (world cells), the view's quarter turns, and half the native
/// image's width and height (sprite pixels).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Screen { pub centre: [i32; 3], pub turns: u8, pub half: [i32; 2] }

/// A valley box about `metres` across (x and y; whole bricks), centred on
/// the river at row 160, its full height span. Seed of the generator.
pub fn build(metres: u32, seed: u64) -> (Sim, Valley) { build_in(metres, seed, GenParams::default().dryness) }

/// [`build`] in a season `dryness` per mille dry (`gen::Params::dryness`:
/// 1 000 the height of a dry season, the default; 0 a wet one).
pub fn build_in(metres: u32, seed: u64, dryness: i64) -> (Sim, Valley) {
    let g = Generator::new(seed, GenParams { dryness, ..GenParams::default() });
    // (Metres to whole bricks, by the cell's size; the generator's own
    // places, its valley and row 160, stay in its cells, as gen.rs has them.)
    let brick_mm = fv_core::substance::CELL_MM as usize * B;
    let n = ((metres as usize * 1_000).div_ceil(brick_mm)).max(4) as i32;
    let (cx, cy) = ((g.params().valley_x / B as i64) as i32, 160 / B as i32);
    let (x0, y0) = (cx - n / 2, cy - n / 2);
    let (mut lo, mut hi) = (i32::MAX, i32::MIN);
    let mut spans = Vec::with_capacity((n * n) as usize);
    for by in y0..y0 + n { for bx in x0..x0 + n { let (a, b) = g.column_span(bx, by); spans.push((a, b)); lo = lo.min(a); hi = hi.max(b) } }
    let size = [n as usize, n as usize, (hi - lo + 3) as usize];
    #[allow(unused_mut)]
    let mut w = g.pool(Edits::new(), [x0, y0, lo], size, (g.params().floor_z / B as i64) as i32);
    // Rot's own substances (flesh, food) join the table now, before the
    // view's water takes the next id: added later, they would take water's.
    #[cfg(feature = "rot")]
    fv_rot::subs::add_to_world(&mut w);
    let water = w.subs.len() as u8;
    let mut sim = Sim::new(w, Sky::afternoon());
    sim.enable_levels_gen(fv_core::levels::Params::default(), &[]);
    // The drawing starts on the simulation's own sky (and follows it: it's
    // read again at every view and fill).
    let sky = sim.sky;
    let span: Vec<(i32, i32)> = spans.into_iter().map(|(a, b)| (a - lo, b - lo)).collect();
    let top = ((hi - lo + 1) as i64 + 1) * B as i64;
    let v = Valley::empty(size, span, top, [n / 2, n / 2], water, sky);
    (sim, v)
}

/// Is box brick `k` at 10 cm now?
pub fn fine(sim: &Sim, k: [i32; 3]) -> bool {
    match sim.levels.as_deref() { Some(l) => !l.is_coarse_key(k), None => true }
}

/// The brick key of a cell.
pub fn key_of(x: u16, y: u16, z: u16) -> [i32; 3] { [(x as usize / B) as i32, (y as usize / B) as i32, (z as usize / B) as i32] }

/// What the 64 cells of each eighth of a brick look like from afar: its
/// kind from its bulk (solid if half its cells are; a tuft if a quarter of
/// it is porous, as a grass layer and leaves are), its colour from the
/// top layer of what fills it (grass over soil looks like grass).
fn summarise(cells: &dyn Fn(usize) -> Cell, subs: &[Substance], water: u8) -> [Look; 8] {
    let mut out = [Look::default(); 8];
    for (q, look) in out.iter_mut().enumerate() {
        let (qx, qy, qz) = (q & 1, q >> 1 & 1, q >> 2);
        let (mut solid, mut porous, mut wet) = (0, 0, 0);
        // Per layer (z within the block), how many cells of each substance.
        let mut layers = [[0u16; 32]; BLOCK];
        for l in 0..BRICK_CELLS {
            let (lx, ly, lz) = (l % B, l / B % B, l / (B * B));
            if lx / BLOCK != qx || ly / BLOCK != qy || lz / BLOCK != qz { continue }
            let c = cells(l);
            if c.substance != NONE && c.solid_mass().0 > 0 {
                if c.opaque(subs) { solid += 1 } else { porous += 1 }
                layers[lz % BLOCK][(c.substance as usize).min(31)] += 1;
            } else if c.water.0 > 0 || c.ice.0 > 0 { wet += 1 }
        }
        let top = layers.iter().rev().find(|l| l.iter().sum::<u16>() >= 4);
        let most = top.and_then(|l| l.iter().enumerate().max_by_key(|(i, n)| (**n, usize::MAX - *i)).map(|(i, _)| i as u8)).unwrap_or(0);
        // A trunk or a post (wood a cell or two wide) still shows from afar.
        let wood: u16 = layers.iter().map(|l| l[WOOD as usize]).sum();
        let most = if solid < 32 && wood >= 4 { WOOD } else { most };
        *look = if solid >= 32 || wood >= 4 { Look { kind: SOLID, substance: most } }
            else if porous >= 16 || (porous >= 8 && solid < 16) { Look { kind: POROUS, substance: most } }
            else if wet >= 32 { Look { kind: SOLID, substance: water } }
            else { Look::default() };
    }
    out
}

/// A cheap signature of a brick's cell codes (has anything solid changed?).
fn signature(codes: impl Iterator<Item = Code>) -> u64 {
    codes.fold(0xcbf2_9ce4_8422_2325u64, |h, c| (h ^ c as u64).wrapping_mul(0x100_0000_01b3))
}

/// The faces of box cell (x, y, z) open toward ±x, ±y and +z, by `code`.
fn open_faces(code: &dyn Fn(i64, i64, i64) -> Code, x: i64, y: i64, z: i64) -> u16 {
    let mut faces = 0;
    for (bit, (dx, dy, dz)) in [(OPEN_PX, (1, 0, 0)), (OPEN_NX, (-1, 0, 0)), (OPEN_PY, (0, 1, 0)), (OPEN_NY, (0, -1, 0)), (OPEN_PZ, (0, 0, 1))] {
        if !opaque(code(x + dx, y + dy, z + dz)) { faces |= bit }
    }
    faces
}

impl Valley {
    fn empty(nb: [usize; 3], span: Vec<(i32, i32)>, top: i64, focus: [i32; 2], water: u8, sky: Sky) -> Valley {
        let bricks = nb[0] * nb[1] * nb[2];
        let src = (0..bricks).map(|b| {
            let (x, y, z) = (b % nb[0], b / nb[0] % nb[1], (b / (nb[0] * nb[1])) as i32);
            let (first, last) = span[y * nb[0] + x];
            if z < first { SRC_STONE } else if z > last { SRC_AIR } else { SRC_GEN }
        }).collect();
        Valley {
            nb, detail: DETAIL_10CM, level: vec![UNKNOWN; bricks], looks: RefCell::new(vec![None; bricks]), span, top,
            todo: (0..(nb[0] * nb[1]) as u32).collect(), focus, sorted_for: [i32::MIN; 2], resident: Vec::new(), marked: Vec::new(), sig: HashMap::new(),
            src, slot: vec![u32::MAX; bricks], was_res: vec![false; bricks], codes: RefCell::new(vec![None; bricks]), drawn: HashMap::new(), dirty: BTreeSet::new(), changed: BTreeSet::new(), reset: true, touched: BTreeSet::new(), dirty_q: Vec::new(), dirty_for: ([i32::MIN; 2], 0),
            light: quiet_light(&sky), sky, shadows: Vec::new(), shadows_for: [i32::MIN; 2], swept: { let l = quiet_light(&sky); [if l.to_sun[2] > -0.17 { toward(l.to_sun) } else { [0.0; 3] }, if l.has_moon() { toward(l.to_moon) } else { [0.0, 0.0, 1.0] }] }, pending: Vec::new(), water, budget_ms: 12.0, took_ms: [0.0; 3], step_ms: 0.0, sweeps: 0, traced: HashMap::new(), aim: std::cell::Cell::new(None), near: Default::default(), near_stale: BTreeSet::new(), near_first: std::cell::Cell::new(NEAR_FIRST_PER_VIEW), dirs: (0, [0.0; 3], [0.0; 3]), sweep_n: 0, blend_from: 1.0, settle: 1.0, jumped: false, film: false, sun_rate: [0.0; 3], sun_seen: ([0.0; 3], 0), sweep_ticks: 0, sweep_began: None, draws: 0,
            screen: None, shown: vec![true; nb[0] * nb[1]], drawn_at: vec![0; bricks], later: BTreeSet::new(), pass: PASS,
        }
    }

    /// A valley drawing for a world all of whose bricks are resident (a
    /// box at 10 cm throughout, for checking the quiet light against the
    /// simulation's).
    pub fn for_dense(w: &World, sky: Sky) -> Valley {
        let nb = [w.nx / B, w.ny / B, w.nz / B];
        let mut v = Valley::empty(nb, vec![(0, nb[2] as i32 - 1); nb[0] * nb[1]], w.nz as i64, [0, 0], w.subs.len() as u8, sky);
        for k in &w.index.keys {
            let b = v.bi(k.map(|c| c as usize));
            v.src[b] = SRC_RES;
            v.was_res[b] = true;
            v.slot[b] = w.index.slot(*k).expect("resident") as u32;
            v.marked.push(b as u32);
        }
        v
    }

    fn bi(&self, k: [usize; 3]) -> usize { (k[2] * self.nb[1] + k[1]) * self.nb[0] + k[0] }
    fn key(&self, b: usize) -> [usize; 3] { [b % self.nb[0], b / self.nb[0] % self.nb[1], b / (self.nb[0] * self.nb[1])] }

    /// Draw at `detail` ([`DETAIL_10CM`] or [`DETAIL_40CM`]) from now on
    /// (zoomed in: only what's on screen, see [`Valley::set_screen`]). The
    /// drawing stays; bricks that should now be drawn otherwise are drawn
    /// again, the screen's first.
    pub fn set_detail(&mut self, detail: u8) {
        let detail = if detail >= DETAIL_40CM { DETAIL_40CM } else { DETAIL_10CM };
        if detail == self.detail { return }
        self.detail = detail;
        let mut bricks: Vec<usize> = (0..self.drawn_at.len()).filter(|&b| self.drawn_at[b] == DETAIL_10CM).collect();
        if detail == DETAIL_10CM {
            let cols = self.nb[0] * self.nb[1];
            for c in (0..cols).filter(|&c| self.shown[c]) { bricks.extend((0..self.nb[2]).map(|z| z * cols + c)) }
            bricks.extend(self.resident.iter().map(|&b| b as usize));
        }
        for b in bricks { self.retarget(b, false) }
    }

    /// Tell the view what the screen shows: zoomed in, columns coming on
    /// screen are drawn at 10 cm (first), those gone off it at 40 cm (once
    /// nothing else waits).
    pub fn set_screen(&mut self, screen: Screen) {
        if self.screen == Some(screen) { return }
        self.screen = Some(screen);
        let cols = self.nb[0] * self.nb[1];
        let shown: Vec<bool> = (0..cols).map(|c| self.on_screen(&screen, c)).collect();
        let old = std::mem::replace(&mut self.shown, shown);
        if self.detail != DETAIL_10CM { return }
        let moved: Vec<usize> = (0..cols).filter(|&c| old[c] != self.shown[c]).collect();
        for c in moved {
            let gone = !self.shown[c];
            for z in 0..self.nb[2] { self.retarget(z * cols + c, gone) }
        }
    }

    /// Whether any of column `c` (the layers that may hold anything, and
    /// the one under them) lands on `screen`, with a margin.
    fn on_screen(&self, screen: &Screen, c: usize) -> bool {
        let n = [self.nb[0] * B, self.nb[1] * B];
        let turn = |x: usize, y: usize| -> (i64, i64) {
            let (mut x, mut y, mut nx, mut ny) = (x, y, n[0], n[1]);
            for _ in 0..screen.turns % 4 { (x, y, nx, ny) = (ny - 1 - y, x, ny, nx) }
            (x as i64, y as i64)
        };
        let (bx, by) = (c % self.nb[0] * B, c / self.nb[0] * B);
        let corners = [turn(bx, by), turn(bx + B - 1, by), turn(bx, by + B - 1), turn(bx + B - 1, by + B - 1)];
        let (x0, x1) = (corners.iter().map(|p| p.0).min().unwrap(), corners.iter().map(|p| p.0).max().unwrap() + 1);
        let (y0, y1) = (corners.iter().map(|p| p.1).min().unwrap(), corners.iter().map(|p| p.1).max().unwrap() + 1);
        let (first, last) = self.span[c];
        let (z0, z1) = (((first - 1).max(0) * B as i32) as i64, ((last + 1).max(0) * B as i32) as i64);
        let ctr = turn(screen.centre[0].clamp(0, n[0] as i32 - 1) as usize, screen.centre[1].clamp(0, n[1] as i32 - 1) as usize);
        let (cx, cy) = (2 * (ctr.0 - ctr.1), ctr.0 + ctr.1 - 2 * screen.centre[2] as i64);
        // Half as much again, and a brick's worth, round the screen.
        let (hw, hh) = (screen.half[0] as i64 * 3 / 2 + 16, screen.half[1] as i64 * 3 / 2 + 16);
        let (sx0, sx1) = (2 * (x0 - y1), 2 * (x1 - y0));
        let (sy0, sy1) = (x0 + y0 - 2 * z1, x1 + y1 - 2 * z0);
        sx1 >= cx - hw && sx0 <= cx + hw && sy1 >= cy - hh && sy0 <= cy + hh
    }

    /// The detail brick `b` should be drawn at: 40 cm zoomed out; zoomed
    /// in, 10 cm on screen (and a refined brick anywhere: the simulation's
    /// view draws its cells), else 40 cm.
    fn want(&self, b: usize) -> u8 {
        if self.detail == DETAIL_40CM { return DETAIL_40CM }
        if self.shown[b % (self.nb[0] * self.nb[1])] || self.level[b] == LEVEL_10CM { DETAIL_10CM } else { DETAIL_40CM }
    }

    /// Draw brick `b` again if it's drawn at another detail than it should
    /// be and may draw anything (`later`: once nothing else waits).
    fn retarget(&mut self, b: usize, later: bool) {
        if self.level[b] == UNKNOWN || self.want(b) == self.drawn_at[b] { return }
        if !self.drawn.contains_key(&(b as u32)) && (self.src[b] == SRC_AIR || (self.src[b] == SRC_STONE && self.buried(self.key(b)))) { return }
        if later { self.later.insert(b as u32); } else { self.dirty.insert(b as u32); }
    }

    /// Stone with stone on every side a face of it could open toward
    /// (inside the box): nothing of it shows.
    fn buried(&self, k: [usize; 3]) -> bool {
        let n = self.nb.map(|v| v as i64);
        [(1, 0, 0), (-1, 0, 0), (0, 1, 0), (0, -1, 0), (0, 0, 1)].iter().all(|&(dx, dy, dz)| {
            let (x, y, z) = (k[0] as i64 + dx, k[1] as i64 + dy, k[2] as i64 + dz);
            x >= 0 && y >= 0 && x < n[0] && y < n[1] && z < n[2] && self.src[self.bi([x as usize, y as usize, z as usize])] == SRC_STONE
        })
    }

    /// A brick's level now, from the world.
    fn level_now(sim: &Sim, k: [i32; 3]) -> u8 {
        if sim.world.index.slot(k).is_none() { LEVEL_NONE } else if fine(sim, k) { LEVEL_10CM } else { LEVEL_40CM }
    }

    /// Run `f` on the cells of brick `k`: the world's if resident, else the
    /// generator's (with edits).
    fn with_cells<R>(&self, sim: &Sim, k: [i32; 3], f: impl FnOnce(&dyn Fn(usize) -> Cell) -> R) -> R {
        let w = &sim.world;
        if let Some(s) = w.index.slot(k) { return f(&|l| w.cells[s * BRICK_CELLS + l]) }
        let cells = w.gen.as_ref().expect("a generated pool").cells(k);
        f(&|l| *cells.cell(l))
    }

    /// Is brick `k` (not resident) uniform stone or air by its column's
    /// span? Edits only come from refined bricks, so a brick that never was
    /// resident is as generated.
    fn uniform(&self, k: [i32; 3]) -> Option<Code> {
        match self.src[self.bi(k.map(|v| v as usize))] { SRC_AIR => Some(0), SRC_STONE => Some(STONE), _ => None }
    }

    /// The looks of brick `k`.
    fn looks_of(&self, sim: &Sim, k: [i32; 3]) -> [Look; 8] {
        if sim.world.index.slot(k).is_none() {
            if let Some(u) = self.uniform(k) { return if u == 0 { [Look::default(); 8] } else { [Look { kind: SOLID, substance: u }; 8] } }
        }
        self.with_cells(sim, k, |c| summarise(c, &sim.world.subs, self.water))
    }

    /// The code of box cell (x, y, z): outside the box's sides and top is
    /// air, below it stone.
    fn code(&self, sim: &Sim, x: i64, y: i64, z: i64) -> Code {
        if z < 0 { return STONE }
        if x < 0 || y < 0 || x >= (self.nb[0] * B) as i64 || y >= (self.nb[1] * B) as i64 || z >= (self.nb[2] * B) as i64 || z >= self.top { return 0 }
        let (x, y, z) = (x as usize, y as usize, z as usize);
        let l = ((z % B) * B + y % B) * B + x % B;
        let b = self.bi([x / B, y / B, z / B]);
        match self.src[b] {
            SRC_AIR => return 0,
            SRC_STONE => return STONE,
            SRC_RES => { let w = &sim.world; return code_of(&w.cells[self.slot[b] as usize * BRICK_CELLS + l], &w.subs) }
            _ => {}
        }
        if let Some(c) = &self.codes.borrow()[b] { return c[l] }
        let w = &sim.world;
        let cells = w.gen.as_ref().expect("a generated pool").cells([(x / B) as i32, (y / B) as i32, (z / B) as i32]);
        let mut c = Box::new([0u8; BRICK_CELLS]);
        for (i, v) in c.iter_mut().enumerate() { *v = code_of(cells.cell(i), &w.subs) }
        let out = c[l];
        self.codes.borrow_mut()[b] = Some(c);
        out
    }

    /// The share of light from direction `d` (unit, upward) that reaches
    /// the face of box cell (x, y, z) whose outward normal is `n`, through
    /// the cells on the way: an opaque cell stops it, a porous one lets
    /// its [`Pass`] through (`sky`: as the sky's light). Cell by cell (Amanatides & Woo) from the
    /// face's middle, up to the top of everything solid.
    fn through(&self, sim: &Sim, x: i64, y: i64, z: i64, n: [i64; 3], d: [f32; 3], sky: bool) -> f32 {
        if d[2] <= 0.0 { return 0.0 }
        let p = [0, 1, 2].map(|a| [x, y, z][a] as f32 + 0.5 + 0.5 * n[a] as f32);
        let mut c = [x + n[0], y + n[1], z + n[2]];
        let step = d.map(|v| if v > 0.0 { 1i64 } else { -1 });
        let inv = d.map(|v| if v.abs() < 1e-9 { f32::INFINITY } else { 1.0 / v.abs() });
        // To each axis's first boundary (none along the face's own axis:
        // it starts on one).
        let mut next = [0, 1, 2].map(|a| {
            if inv[a].is_infinite() { return f32::INFINITY }
            let to = if n[a] != 0 { 1.0 } else if d[a] > 0.0 { c[a] as f32 + 1.0 - p[a] } else { p[a] - c[a] as f32 };
            to * inv[a]
        });
        let (wx, wy) = ((self.nb[0] * B) as i64, (self.nb[1] * B) as i64);
        let (mut t, mut at) = (0.0f32, 0.0f32);
        loop {
            if c[2] >= self.top || c[0] < 0 || c[1] < 0 || c[0] >= wx || c[1] >= wy { return self.pass.left(t, sky) }
            // An all-air brick: on through it without looking at its cells
            // (the same cells, in the same order).
            let bb = [c[0] / B as i64, c[1] / B as i64, c[2] / B as i64];
            if self.src[self.bi(bb.map(|v| v as usize))] == SRC_AIR {
                loop {
                    let a = if next[0] < next[1] { if next[0] < next[2] { 0 } else { 2 } } else if next[1] < next[2] { 1 } else { 2 };
                    at = next[a];
                    c[a] += step[a];
                    next[a] += inv[a];
                    if c[a].div_euclid(B as i64) != bb[a] { break }
                }
                continue;
            }
            // A generated brick: its codes, read straight while in it.
            let bi = self.bi(bb.map(|v| v as usize));
            if self.src[bi] == SRC_GEN {
                self.code(sim, c[0], c[1], c[2]);
                let codes = self.codes.borrow();
                let here = codes[bi].as_ref().expect("cached");
                loop {
                    let k = here[(((c[2] % B as i64) * B as i64 + c[1] % B as i64) * B as i64 + c[0] % B as i64) as usize];
                    if opaque(k) { return 0.0 }
                    let a = if next[0] < next[1] { if next[0] < next[2] { 0 } else { 2 } } else if next[1] < next[2] { 1 } else { 2 };
                    if porous(k) { t += self.pass.code(k, sky) * (next[a] - at); if t > DEEP { return 0.0 } }
                    at = next[a];
                    c[a] += step[a];
                    next[a] += inv[a];
                    if c[a].div_euclid(B as i64) != bb[a] { break }
                }
                continue;
            }
            let k = self.code(sim, c[0], c[1], c[2]);
            if opaque(k) { return 0.0 }
            let a = if next[0] < next[1] { if next[0] < next[2] { 0 } else { 2 } } else if next[1] < next[2] { 1 } else { 2 };
            if porous(k) { t += self.pass.code(k, sky) * (next[a] - at); if t > DEEP { return 0.0 } }
            at = next[a];
            c[a] += step[a];
            next[a] += inv[a];
        }
    }

    /// Brick `b` changed: it and everything whose drawing depends on it
    /// (its neighbours, the bricks below it whose sky it may cover, and the
    /// bricks it may shade from the sun) are drawn again.
    fn touch(&mut self, sim: &Sim, b: usize, changed: bool) {
        let [x, y, z] = self.key(b).map(|v| v as i64);
        let n = self.nb.map(|v| v as i64);
        let add = |a: i64, c: i64, d: i64, s: &mut BTreeSet<u32>| {
            if a < 0 || c < 0 || d < 0 || a >= n[0] || c >= n[1] || d >= n[2] { return }
            s.insert(((d * n[1] + c) * n[0] + a) as u32);
        };
        let mut s = BTreeSet::new();
        // Itself, its six neighbours, and the four beside the one below (a
        // top's shading looks at the cells beside the one above it).
        for (dx, dy, dz) in [(0i64, 0i64, 0i64), (1, 0, 0), (-1, 0, 0), (0, 1, 0), (0, -1, 0), (0, 0, 1), (0, 0, -1), (1, 0, -1), (-1, 0, -1), (0, 1, -1), (0, -1, -1)] { add(x + dx, y + dy, z + dz, &mut s) }
        for zz in 0..z { add(x, y, zz, &mut s) }
        // Down-sun (and down-moon): every brick a beam through this one may
        // reach. A beam crossing a layer `f` layers lower is shifted f ×
        // (sx, sy) bricks; it can cross this brick anywhere in its height,
        // so f runs from dz − 1 to dz + 1 for the layer dz lower, walked in
        // steps of under half a brick (a low sun's beam crosses several
        // bricks a layer), at the four corners of the brick's footprint.
        // (From a brick whose cells `changed` (emptied too: its old shadow
        // goes), or that showed anything before, or holds anything not
        // buried: one only refined or coarsened, as the engine does to a
        // margin round an edit, empty or solid all through inside others so,
        // shades nothing new.)
        let k = [x, y, z].map(|v| v as i32);
        let filled = |k: [i32; 3]| -> (bool, bool) {
            if (0..3).any(|a| k[a] < 0 || k[a] >= n[a] as i32) { return (false, false) }
            self.with_cells(sim, k, |cells| { let (mut any, mut all) = (false, true); for l in 0..BRICK_CELLS { let s = solid(code_of(&cells(l), &sim.world.subs)); any |= s; all &= s } (any, all) })
        };
        let shades = changed || self.drawn.contains_key(&(b as u32)) || match filled(k) {
            (false, _) => false,
            (true, false) => true,
            (true, true) => [[1, 0, 0], [-1, 0, 0], [0, 1, 0], [0, -1, 0], [0, 0, 1], [0, 0, -1]].iter().any(|d| !filled([k[0] + d[0], k[1] + d[1], k[2] + d[2]]).1),
        };
        let moon = if self.light.has_moon() { toward(self.light.to_moon) } else { [0.0; 3] };
        // (Toward the sun now and the way the last sweep traced it too: a
        // touched brick's `was` is traced again, near there.)
        let last = if self.dirs.0 == self.sweeps { self.dirs.2 } else { self.dirs.1 };
        for d in if shades { [self.sun_toward(), last, moon] } else { [[0.0; 3]; 3] } {
            if !(d[2] > 0.0) { continue }
            let (sx, sy) = (-d[0] / d[2], -d[1] / d[2]);
            // (No more steps than cross the valley.)
            let steps = (4.0 * sx.abs().max(sy.abs())).ceil().clamp(2.0, 4.0 * (n[0] + n[1]) as f32) as i64;
            for dz in 0..=z {
                for i in 0..=steps {
                    let f = (dz - 1) as f32 + 2.0 * i as f32 / steps as f32;
                    if f < 0.0 { continue }
                    let (cx, cy) = (x as f32 + 0.5 + sx * f, y as f32 + 0.5 + sy * f);
                    if cx < -1.0 || cy < -1.0 || cx > n[0] as f32 + 1.0 || cy > n[1] as f32 + 1.0 { continue }
                    for (ox, oy) in [(-0.5f32, -0.5f32), (0.5, -0.5), (-0.5, 0.5), (0.5, 0.5)] {
                        add((cx + ox).floor() as i64, (cy + oy).floor() as i64, z - dz, &mut s);
                    }
                }
            }
        }
        { let near = self.near.borrow(); self.near_stale.extend(s.iter().filter(|b| near.contains_key(b))); }
        self.dirty.extend(s.iter().copied());
        self.touched.extend(s);
    }

    /// Work through column `c`: each brick's level (and looks), and draw it
    /// and round it again.
    fn summarise_column(&mut self, sim: &Sim, c: usize) {
        let (x, y) = (c % self.nb[0], c / self.nb[0]);
        for z in 0..self.nb[2] {
            let k = [x as i32, y as i32, z as i32];
            let b = self.bi([x, y, z]);
            self.level[b] = Self::level_now(sim, k);
            // A brick's drawing reads cells (10 cm) or looks (40 cm, worked
            // out when first read), whatever has been worked through: just
            // its own. (A resident brick may have changed since a neighbour
            // read its looks: if so, round it too.)
            if self.want(b) == DETAIL_40CM && self.src[b] == SRC_RES {
                let fresh = self.looks_of(sim, k);
                let old = self.looks.borrow_mut()[b].replace(fresh);
                if old.is_some_and(|o| o != fresh) { self.touch(sim, b, true) }
            }
            self.dirty.insert(b as u32);
        }
    }

    /// Brick `b`'s looks (worked out now if not yet).
    fn looks_at(&self, sim: &Sim, b: usize) -> [Look; 8] {
        if let Some(l) = self.looks.borrow()[b] { return l }
        let l = self.looks_of(sim, self.key(b).map(|v| v as i32));
        self.looks.borrow_mut()[b] = Some(l);
        l
    }

    /// The look of 40 cm block (x, y, z) of the box.
    fn block(&self, sim: &Sim, x: usize, y: usize, z: usize) -> Look {
        self.looks_at(sim, self.bi([x / 2, y / 2, z / 2]))[(x & 1) | (y & 1) << 1 | (z & 1) << 2]
    }

    /// Brick `b`'s drawing, at `detail`.
    fn draw_brick(&self, sim: &Sim, b: usize, detail: u8) -> Vec<Drawn> {
        if self.level[b] == UNKNOWN { return Vec::new() }
        if detail == DETAIL_40CM { self.draw_blocks(sim, b) } else { self.draw_cells(sim, b) }
    }

    /// Brick `b`'s 10 cm cells that show (not air, a side or the top open),
    /// unless it's refined (the simulation's view draws those).
    fn draw_cells(&self, sim: &Sim, b: usize) -> Vec<Drawn> {
        if self.level[b] == LEVEL_10CM { return Vec::new() }
        let k = self.key(b);
        let ki = k.map(|v| v as i32);
        if sim.world.index.slot(ki).is_none() && self.uniform(ki) == Some(0) { return Vec::new() }
        // Stone with stone on every side a face of it could open toward
        // (inside the box): nothing shows.
        if sim.world.index.slot(ki).is_none() && self.uniform(ki) == Some(STONE) && self.buried(k) { return Vec::new() }
        let o = k.map(|v| (v * B) as i64);
        let subs = &sim.world.subs;
        let b_ = self.bi(k);
        if self.src[b_] == SRC_GEN && !self.was_res[b_] {
            // As generated, never edited: its codes say all (a generated
            // cell is whole: not charred, nothing gone).
            self.code(sim, o[0], o[1], o[2]);
            let codes: Box<[Code; BRICK_CELLS]> = self.codes.borrow()[b_].clone().expect("cached");
            #[cfg(debug_assertions)]
            self.with_cells(sim, ki, |cells| for l in 0..BRICK_CELLS {
                let c = cells(l);
                debug_assert_eq!(code_of(&c, subs), codes[l]);
                if solid(codes[l]) { debug_assert_eq!(char_left(&c, subs).0, 0, "a generated cell is fresh"); debug_assert_eq!(char_left(&c, subs).1, 255, "a generated cell is whole") }
            });
            // How sparse each sparse porous cell is (a bare crown's twigs at
            // a twentieth of a full cell thin as much as when refined), read
            // from the generator's cells, only for a brick that has one.
            let sparse_of: Option<Vec<u8>> = codes.iter().any(|&me| porous(me) && me & SPARSE_CODE != 0)
                .then(|| self.with_cells(sim, ki, |cells| (0..BRICK_CELLS).map(|l| if porous(codes[l]) { char_left(&cells(l), subs).2 } else { 0 }).collect()));
            let mut out = Vec::new();
            for (l, &me) in codes.iter().enumerate() {
                if !solid(me) { continue }
                let (x, y, z) = (o[0] + (l % B) as i64, o[1] + (l / B % B) as i64, o[2] + (l / (B * B)) as i64);
                let sparse = sparse_of.as_ref().map_or(0, |s| s[l]);
                if let Some(d) = self.draw_cell(sim, x, y, z, me, (0, 255, sparse)) { out.push(Drawn { l: l as u16, ..d }) }
            }
            return out;
        }
        self.with_cells(sim, ki, |cells| {
            let mut out = Vec::new();
            for l in 0..BRICK_CELLS {
                let (x, y, z) = (o[0] + (l % B) as i64, o[1] + (l / B % B) as i64, o[2] + (l / (B * B)) as i64);
                let cell = cells(l);
                let me = code_of(&cell, subs);
                if !solid(me) { continue }
                if let Some(d) = self.draw_cell(sim, x, y, z, me, char_left(&cell, subs)) { out.push(Drawn { l: l as u16, ..d }) }
            }
            out
        })
    }

    /// Box cell (x, y, z), solid or porous (code `me`), drawn: `None` if
    /// no side or top is open.
    fn draw_cell(&self, sim: &Sim, x: i64, y: i64, z: i64, me: Code, (char, left, sparse): (u8, u8, u8)) -> Option<Drawn> {
        let at = |dx: i64, dy: i64, dz: i64| self.code(sim, x + dx, y + dy, z + dz);
        let mut faces = open_faces(&|a, b, c| self.code(sim, a, b, c), x, y, z);
        if faces == 0 { return None }
        for (bit, (dx, dy)) in [(ABOVE_NX, (-1, 0)), (ABOVE_PX, (1, 0)), (ABOVE_NY, (0, -1)), (ABOVE_PY, (0, 1))] {
            if opaque(at(dx, dy, 1)) { faces |= bit }
        }
        let p = porous(me);
        if p { faces |= IS_POROUS }
        // Open water lying on the top: the water cells above.
        let mut water_mm = 0.0f32;
        if faces & OPEN_PZ != 0 && !p {
            let mut zz = 1;
            while at(0, 0, zz) == WATER_CODE { water_mm += fv_core::substance::CELL_MM as f32; zz += 1 }
            if water_mm > 0.0 { faces |= IS_WET }
        }
        let (sun, sky, moon) = self.shares_at(sim, x, y, z, faces, me);
        if sky >= 0.999 { faces |= SKY }
        let sun = share_q(sun);
        Some(Drawn { l: 0, faces, substance: me & SUBSTANCE_BITS, char, left, sparse, water: (water_mm * 10.0).min(65535.0) as u16, sun, was: sun, older: sun, sky: share_q(sky), moon: share_q(moon) })
    }

    /// The quiet light on box cell (x, y, z) with open `faces`, and how
    /// much of the sky above its top it sees. A solid catches the sun on
    /// each open face toward it; a tuft (grass, leaves) by its cross-section
    /// seen from above, as fv-core's sunbeams come down the columns.
    fn light_at(&self, sim: &Sim, x: i64, y: i64, z: i64, faces: u16, me: Code) -> ([f32; 3], f32) {
        let faces = if porous(me) { faces | IS_POROUS } else { faces & !IS_POROUS };
        let (sun, sky, moon) = self.shares_at(sim, x, y, z, faces, me);
        (self.light.lit(far_faces(faces), sun, sky, moon), sky)
    }

    /// How much of the sun (on the faces toward it, weighted by how square
    /// each is to it: as [`QuietLight::lit`] takes it), of the sky above
    /// and of the moon (as the sun) reach box cell (x, y, z) with open
    /// `faces`. A solid catches the sun on each open face toward it; a tuft
    /// (grass, leaves) by its cross-section seen from above, as fv-core's
    /// sunbeams come down the columns.
    fn shares_at(&self, sim: &Sim, x: i64, y: i64, z: i64, faces: u16, me: Code) -> (f32, f32, f32) {
        let share = |d: [f32; 3]| {
            if d[2] <= 0.0 { return 0.0 }
            if porous(me) { return if faces & OPEN_PZ != 0 { self.through(sim, x, y, z, [0, 0, 1], d, false) } else { 0.0 } }
            let (mut lit, mut cos) = (0.0, 0.0);
            for (n, c) in sun_faces(d, faces) { lit += c * self.through(sim, x, y, z, n, d, false); cos += c }
            if cos > 0.0 { lit / cos } else { 0.0 }
        };
        // The sky's share: an open top's, straight up; a solid's open sides
        // only (a cliff's face), half the sky (a wall sees half of it), as
        // far as it's open 45° up out of each side.
        let sky = if faces & OPEN_PZ != 0 {
            let up = self.through(sim, x, y, z, [0, 0, 1], [0.0, 0.0, 1.0], true);
            {
                let h = std::f32::consts::FRAC_1_SQRT_2;
                SKY_UP * up + (1.0 - SKY_UP) / 4.0 * [[1.0, 0.0], [-1.0, 0.0], [0.0, 1.0], [0.0, -1.0]].iter().map(|v: &[f32; 2]| self.through(sim, x, y, z, [0, 0, 1], [v[0] * h, v[1] * h, h], true)).sum::<f32>()
            }
        } else if porous(me) { 0.0 } else {
            let h = std::f32::consts::FRAC_1_SQRT_2;
            let sides = [(OPEN_PX, [1, 0, 0]), (OPEN_NX, [-1, 0, 0]), (OPEN_PY, [0, 1, 0]), (OPEN_NY, [0, -1, 0])];
            let (mut lit, mut n) = (0.0, 0);
            for (bit, v) in sides { if faces & bit != 0 { lit += self.through(sim, x, y, z, v, [v[0] as f32 * h, v[1] as f32 * h, h], true); n += 1 } }
            if n > 0 { SIDE_SKY * lit / n as f32 } else { 0.0 }
        };
        let (to_sun, to_moon) = (self.trace_sun(), toward(self.light.to_moon));
        // (Without moonlight, untraced, as from overhead: the twilight that
        // comes first through the moon's channel comes so, and the sky's
        // share is then the moon's.)
        let moon = if !self.light.has_moon() || to_moon == [0.0, 0.0, 1.0] { sky } else { share(to_moon) };
        (share(to_sun), sky, moon)
    }

    /// Brick `b`'s 40 cm blocks that show (not air, an open side or top:
    /// beside air or a tuft, or the box's side or top), lit as quiet land.
    fn draw_blocks(&self, sim: &Sim, b: usize) -> Vec<Drawn> {
        let g = [self.nb[0] * 2, self.nb[1] * 2, self.nb[2] * 2];
        let look = |x: i64, y: i64, z: i64| -> Option<Look> {
            if z < 0 { return Some(Look { kind: SOLID, substance: STONE }) }
            if x < 0 || y < 0 || x >= g[0] as i64 || y >= g[1] as i64 || z >= g[2] as i64 { return Some(Look::default()) }
            Some(self.block(sim, x as usize, y as usize, z as usize))
        };
        let open = |x: i64, y: i64, z: i64| look(x, y, z).is_some_and(|l| l.kind != SOLID);
        let k = self.key(b);
        let mut out = Vec::new();
        let looks = self.looks_at(sim, b);
        for q in 0..8usize {
            let lk = looks[q];
            if lk.kind == AIR { continue }
            let (x, y, z) = ((k[0] * 2 + (q & 1)) as i64, (k[1] * 2 + (q >> 1 & 1)) as i64, (k[2] * 2 + (q >> 2)) as i64);
            let mut faces = 0u16;
            for (bit, (dx, dy, dz)) in [(OPEN_PX, (1, 0, 0)), (OPEN_NX, (-1, 0, 0)), (OPEN_PY, (0, 1, 0)), (OPEN_NY, (0, -1, 0)), (OPEN_PZ, (0, 0, 1))] {
                if open(x + dx, y + dy, z + dz) { faces |= bit }
            }
            if faces == 0 { continue }
            if lk.kind == POROUS { faces |= IS_POROUS }
            // Light as for a cell, traced block by block (Amanatides & Woo)
            // from the middle of the face it comes in by (outward normal
            // `n`); a tuft lets through what four cells would over a block's
            // depth, by the length the ray runs in it. (Smooth as the sun
            // moves: half-block steps from the block's middle met the ground
            // beside it on flat land under a 30° sun, and jumped where a step
            // crossed into the next layer.)
            let through_lim = |d: [f32; 3], n: [i64; 3], lim: u32, sky: bool| -> f32 {
                let p = [0, 1, 2].map(|a| [x, y, z][a] as f32 + 0.5 + 0.5 * n[a] as f32);
                let mut c = [x + n[0], y + n[1], z + n[2]];
                let step = d.map(|v| if v > 0.0 { 1i64 } else { -1 });
                let inv = d.map(|v| if v.abs() < 1e-9 { f32::INFINITY } else { 1.0 / v.abs() });
                let mut next = [0, 1, 2].map(|a| {
                    if inv[a].is_infinite() { return f32::INFINITY }
                    let to = if n[a] != 0 { 1.0 } else if d[a] > 0.0 { c[a] as f32 + 1.0 - p[a] } else { p[a] - c[a] as f32 };
                    to * inv[a]
                });
                let (mut t, mut at, mut steps) = (0.0f32, 0.0f32, 0u32);
                loop {
                    if c[2] >= g[2] as i64 || c[0] < 0 || c[1] < 0 || c[0] >= g[0] as i64 || c[1] >= g[1] as i64 || steps >= lim { return self.pass.left(t, sky) }
                    steps += 1;
                    let a = if next[0] < next[1] { if next[0] < next[2] { 0 } else { 2 } } else if next[1] < next[2] { 1 } else { 2 };
                    match look(c[0], c[1], c[2]) {
                        Some(l) if l.kind == SOLID => return 0.0,
                        Some(l) if l.kind == POROUS => { t += self.pass.of(l.substance, sky) * 4.0 * (next[a] - at); if t > DEEP { return 0.0 } }
                        _ => {}
                    }
                    at = next[a];
                    c[a] += step[a];
                    next[a] += inv[a];
                }
            };
            let through = |d: [f32; 3], n: [i64; 3], sky: bool| through_lim(d, n, u32::MAX, sky);
            // (A solid's open sides only, as `shares_at`: half the sky, as
            // far as it's open 45° up out of each.)
            let sky = if faces & OPEN_PZ != 0 {
                let up = through([0.0, 0.0, 1.0], [0, 0, 1], true);
                {
                    let h = std::f32::consts::FRAC_1_SQRT_2;
                    SKY_UP * up + (1.0 - SKY_UP) / 4.0 * [[1.0, 0.0], [-1.0, 0.0], [0.0, 1.0], [0.0, -1.0]].iter().map(|v: &[f32; 2]| through_lim([v[0] * h, v[1] * h, h], [0, 0, 1], SKY_SIDE_STEPS, true)).sum::<f32>()
                }
            } else if lk.kind == POROUS { 0.0 } else {
                let h = std::f32::consts::FRAC_1_SQRT_2;
                let (mut lit, mut n) = (0.0, 0);
                for (bit, v) in [(OPEN_PX, [1i64, 0, 0]), (OPEN_NX, [-1, 0, 0]), (OPEN_PY, [0, 1, 0]), (OPEN_NY, [0, -1, 0])] {
                    if faces & bit != 0 { lit += through([v[0] as f32 * h, v[1] as f32 * h, h], v, true); n += 1 }
                }
                if n > 0 { SIDE_SKY * lit / n as f32 } else { 0.0 }
            };
            if sky >= 0.999 { faces |= SKY }
            let share = |d: [f32; 3]| {
                let cos = if lk.kind == POROUS { if faces & OPEN_PZ != 0 { d[2].max(0.0) } else { 0.0 } } else { sun_cos(d, faces) };
                // In by the top if it's open, else by the side most square to the light.
                let n = if faces & OPEN_PZ != 0 { [0, 0, 1] } else { sun_faces(d, faces).into_iter().max_by(|a, b| a.1.total_cmp(&b.1)).map_or([0, 0, 1], |f| f.0) };
                if cos > 0.0 && d[2] > 0.0 { through(d, n, false) } else { 0.0 }
            };
            let to_moon = toward(self.light.to_moon);
            let moon = if !self.light.has_moon() || to_moon == [0.0, 0.0, 1.0] { sky } else { share(to_moon) };
            let sun = share_q(share(self.trace_sun()));
            out.push(Drawn { l: q as u16, faces, substance: lk.substance, char: 0, left: 255, sparse: 0, water: 0, sun, was: sun, older: sun, sky: share_q(sky), moon: share_q(moon) });
        }
        out
    }

    /// Bricks at each level: (10 cm, 40 cm resident, not resident).
    /// Bricks in the box, and bricks drawn so far.
    pub fn fill_counts(&self) -> (usize, u64) { (self.level.len(), self.draws) }

    pub fn counts(&self, sim: &Sim) -> (usize, usize, usize) {
        let w = &sim.world;
        let fine_n = w.index.keys.iter().filter(|k| fine(sim, **k)).count();
        let resident = w.bricks();
        (fine_n, resident - fine_n, self.nb[0] * self.nb[1] * self.nb[2] - resident)
    }

    /// Work still to do before the valley is all drawn: columns not worked
    /// through, and bricks to draw again.
    pub fn unsummarised(&self) -> usize { self.todo.len() + self.dirty.len() + self.later.len() }

    /// How far behind the drawn bricks' shadows are: the most degrees
    /// between the way toward the sun now and the way a drawn brick was
    /// last traced toward (none deep in the night), and the most sweeps
    /// begun since one was traced.
    pub fn shadow_lag(&self) -> (f32, u32) {
        // (Against where the sun is, not where traces now aim.)
        let now = if self.light.to_sun[2] > -0.17 { toward(self.light.to_sun) } else { [0.0; 3] };
        let mut out = (0.0f32, 0u32);
        for b in self.drawn.keys() {
            let Some(&(k, d, _)) = self.traced.get(b) else { continue };
            out.1 = out.1.max(self.sweeps - k);
            if now != [0.0; 3] && d != [0.0; 3] {
                let c: f32 = now.iter().zip(&d).map(|(a, b)| a * b).sum();
                out.0 = out.0.max(c.clamp(-1.0, 1.0).acos().to_degrees());
            }
        }
        out
    }

    /// Bricks whose cells the drawing would read from the wrong place: the
    /// world's resident bricks not marked resident, or marked at a slot
    /// that isn't theirs now (tests).
    #[doc(hidden)]
    pub fn stale_slots(&self, sim: &Sim) -> usize {
        let w = &sim.world;
        let wrong = w.index.keys.iter().filter(|k| {
            let b = self.bi([k[0] as usize, k[1] as usize, k[2] as usize]);
            self.src[b] != SRC_RES || self.slot[b] as usize != w.index.slot(**k).expect("resident")
        }).count();
        let gone = self.src.iter().enumerate().filter(|&(b, &c)| c == SRC_RES && self.slot[b] as usize >= w.bricks()).count();
        wrong + gone
    }

    /// Drawn bricks the shadows' sweep has still to trace toward the sun.
    pub fn shadows_left(&self) -> usize { self.shadows.len() }

    /// How the screen draws the far land's sun shares
    /// (`fv_draw::far_light::FarLight::blend`): `[w, k]`, k 1 or 2 for the
    /// sweep under way (or due next) even or odd. The drawing lags a sweep:
    /// while one runs, every brick moves by the same weight `w` (the
    /// sweep's progress) from the shadows of the sweep two before to those
    /// of the one before, so the whole field turns together and no front
    /// crosses it; once none runs, it eases to the latest over
    /// [`SETTLE_VIEWS`] views (so a paused game settles to its last sweep).
    /// A jump of the clock or a new sky (the sun over 10° from where the
    /// last sweep began) isn't faded: its sweep draws each trace as it
    /// comes. Films ([`Valley::set_film`]) draw the latest, all done.
    pub fn far_blend(&self) -> [f32; 2] {
        let odd = |k: u32| if k % 2 == 1 { 2.0 } else { 1.0 };
        if self.film || (self.jumped && !self.shadows.is_empty()) { return [0.0, 0.0] }
        // (A sweep just done: its drawing still the one before's, until the
        // next view starts another or eases on.)
        if self.shadows.is_empty() { return [if self.sweep_began.is_some() { 0.0 } else { self.settle }, odd(self.sweeps + 1)] }
        let done = 1.0 - self.shadows.len() as f32 / self.sweep_n.max(1) as f32;
        [self.blend_from + (1.0 - self.blend_from) * done, odd(self.sweeps)]
    }

    /// For films, which don't run live: each view first finishes every
    /// sweep (and all other drawing), and the far land is drawn with the
    /// latest traces, so near and far agree in every frame. Off in the
    /// game (a view there has a time budget).
    pub fn set_film(&mut self, on: bool) { self.film = on }

    /// Whether a drawn brick's latest trace is an odd sweep's (for
    /// `fv_draw::far_light::Shares::odd`).
    pub fn traced_odd(&self, b: u32) -> bool { self.traced.get(&b).is_some_and(|t| t.0 % 2 == 1) }

    /// Bring the drawing up to date: the levels and solids of bricks
    /// resident now or last frame, then work within the time budget.
    fn update(&mut self, sim: &Sim) {
        let w = &sim.world;
        self.follow_sky(sim);
        let now = self.sync(sim);
        let mut maybe: BTreeSet<u32> = now.iter().copied().collect();
        maybe.extend(self.resident.iter().copied());
        self.resident = now;
        for b in maybe {
            let b = b as usize;
            let k = self.key(b).map(|v| v as i32);
            let level = Self::level_now(sim, k);
            // A refined brick's solids change as they burn: its signature,
            // every tenth tick (half a second: what's round it lags that
            // much at most).
            let sig = if level == LEVEL_10CM && w.tick % 10 == 0 {
                let s = w.index.slot(k).expect("resident");
                Some(signature(w.cells[s * BRICK_CELLS..(s + 1) * BRICK_CELLS].iter().map(|c| code_of(c, &w.subs))))
            } else { None };
            let sig_changed = match sig {
                Some(s) => self.sig.insert(b as u32, s).is_some_and(|old| old != s),
                None if level != LEVEL_10CM => { self.sig.remove(&(b as u32)); false }
                None => false,
            };
            if self.level[b] == UNKNOWN { continue }
            if level == self.level[b] && !sig_changed { continue }
            self.level[b] = level;
            self.codes.borrow_mut()[b] = None;
            self.looks.borrow_mut()[b] = None;
            self.touch(sim, b, sig_changed);
        }
        self.work_for(sim, self.budget_ms);
    }

    /// Where each brick's cells come from now: the resident bricks from the
    /// world (their slots), a brick that was resident and isn't from the
    /// generator (it may hold edits). Returns the resident bricks.
    fn sync(&mut self, sim: &Sim) -> Vec<u32> {
        let w = &sim.world;
        let now: Vec<u32> = w.index.keys.iter().map(|k| self.bi([k[0] as usize, k[1] as usize, k[2] as usize]) as u32).collect();
        for &b in &self.marked { if self.src[b as usize] == SRC_RES { self.src[b as usize] = SRC_GEN; self.slot[b as usize] = u32::MAX } }
        for (k, &b) in w.index.keys.iter().zip(&now) {
            self.src[b as usize] = SRC_RES;
            self.slot[b as usize] = w.index.slot(*k).expect("resident") as u32;
            self.was_res[b as usize] = true;
        }
        self.marked.clone_from(&now);
        now
    }

    /// Spend about `ms` working through the valley, nearest the focus first
    /// (view only): spare time between ticks fills it in.
    /// (The bricks' slots are read again first: a step since the last view
    /// may have refined bricks or let them go, moving the pool's slots.)
    pub fn fill(&mut self, sim: &Sim, ms: f64) { self.follow_sky(sim); self.sync(sim); self.work_for(sim, ms) }

    /// Follow `sim.sky` (the screen lights the drawing by it, from the
    /// shares). Once a sweep of the shadows is done and the sun or moon has
    /// moved more than 1° since the last began, a new one: the sun's while
    /// it's up or under 10° below the horizon (so the morning's shadows are
    /// ready as it rises), the moon's while it gives light.
    fn follow_sky(&mut self, sim: &Sim) {
        let tick = sim.world.tick;
        if sim.sky != self.sky {
            self.sky = sim.sky;
            self.light = quiet_light(&sim.sky);
            let d = toward(self.light.to_sun);
            let (was, at) = self.sun_seen;
            // A jump of the clock or a new sky (the sun more than 10° from
            // where it was) says nothing of how it's turning: the rate
            // starts again from 0 rather than aiming the shadows off.
            let near = (0..3).map(|k| d[k] * was[k]).sum::<f32>() > JUMP_COS;
            if tick > at && was != [0.0; 3] && near {
                let r = [0, 1, 2].map(|k| (d[k] - was[k]) / (tick - at) as f32);
                // (Eased over the last few changes.)
                self.sun_rate = [0, 1, 2].map(|k| 0.5 * (self.sun_rate[k] + r[k]));
            } else if !near {
                self.sun_rate = [0.0; 3];
            }
            self.sun_seen = (d, tick);
            // A jump, even mid-sweep: a sweep at once toward the new sun,
            // drawn as it comes (none of the old sweep's fade toward the
            // shadows before the jump).
            if was != [0.0; 3] && !near && !self.drawn.is_empty() {
                let now = [self.sun_toward(), if self.light.has_moon() { toward(self.light.to_moon) } else { [0.0, 0.0, 1.0] }];
                self.begin_sweep(now, tick, true);
                return;
            }
        }
        if !self.shadows.is_empty() { return }
        if let Some(t) = self.sweep_began.take() { self.sweep_ticks = tick.saturating_sub(t); self.settle = 0.0 }
        // (Without moonlight the moon's shares are the sky's, untraced: as
        // from overhead, so a sweep starts as a moon comes from elsewhere.)
        let now = [self.sun_toward(), if self.light.has_moon() { toward(self.light.to_moon) } else { [0.0, 0.0, 1.0] }];
        let moved = |k: usize| now[k] != self.swept[k] && now[k].iter().zip(&self.swept[k]).map(|(a, b)| a * b).sum::<f32>() < SWEEP_COS;
        if moved(0) || moved(1) {
            let jumped = now[0].iter().zip(&self.swept[0]).map(|(a, b)| a * b).sum::<f32>() < JUMP_COS;
            self.begin_sweep(now, tick, jumped);
        }
    }

    /// A sweep of every drawn brick's shadows toward `now` (the sun's
    /// and moon's ways), from `tick`; `jumped`: drawn at once, not faded.
    fn begin_sweep(&mut self, now: [[f32; 3]; 2], tick: u64, jumped: bool) {
        self.near_stale.extend(self.near.borrow().keys());
        self.jumped = jumped;
        self.swept = now;
        self.sweeps += 1;
        self.sweep_began = Some(tick);
        self.shadows = self.drawn.keys().copied().collect();
        self.sweep_n = self.shadows.len();
        self.blend_from = self.settle;
        self.shadows_for = [i32::MIN; 2];
    }

    /// The way the sun's shadows are traced: toward it, or the horizon
    /// under it while it's less than 10° below (so the morning's shadows
    /// are ready as it rises); none ([0, 0, 0]: its shares 0, untraced)
    /// deeper in the night.
    /// The way a drawing traces the sun's shadows now: [`Valley::aim`] if
    /// set, else [`Valley::sun_toward`].
    fn trace_sun(&self) -> [f32; 3] { self.aim.get().unwrap_or_else(|| self.sun_toward()) }

    fn sun_toward(&self) -> [f32; 3] {
        if self.light.to_sun[2] <= -0.17 { return [0.0; 3] }
        let d = toward(self.light.to_sun);
        // Aimed half a sweep ahead (as the sun has been turning). (Known:
        // with the game paused the lead stays, about half of what the sun
        // turned during the last sweep, where a fresh drawing has none.
        // Known too: the screen draws a trace coming in over the next sweep
        // and going over the one after (`far_blend`), most two sweeps on;
        // aiming two ahead was tried on the WO28 dusk clip and didn't help.)
        let k = self.sweep_ticks as f32 / 2.0;
        let a = [0, 1, 2].map(|i| d[i] + self.sun_rate[i] * k);
        let n = (a[0] * a[0] + a[1] * a[1] + a[2] * a[2]).sqrt();
        if !(n > 0.5) { return d }
        toward(a.map(|v| v / n))
    }

    /// Draw dirty bricks, then work through columns (each making its bricks
    /// and round them dirty), for about `ms` (at least one brick or column).
    fn work_for(&mut self, sim: &Sim, ms: f64) {
        let t0 = crate::sandbox::now_ms();
        let mut first = true;
        let mut last = t0;
        loop {
            let now = crate::sandbox::now_ms();
            // (The longest step lately, fading by a hundredth a step, with a
            // fifth to spare: the next is expected to take as long.)
            if !first { self.step_ms = (now - last).max(self.step_ms * 0.99) }
            last = now;
            if !first && now - t0 + 1.2 * self.step_ms > ms { break }
            first = false;
            if let Some(b) = self.next_dirty() { self.redraw(sim, b); continue }
            if self.todo.is_empty() {
                // The shadows' sweep, nearest the focus first.
                if !self.shadows.is_empty() {
                    if self.shadows_for != self.focus {
                        let (fx, fy) = (self.focus[0] as i64, self.focus[1] as i64);
                        let nb = self.nb;
                        let key = |b: u32| { let (x, y) = ((b as usize % nb[0]) as i64, (b as usize / nb[0] % nb[1]) as i64); std::cmp::Reverse((x - fx).pow(2) + (y - fy).pow(2)) };
                        let mut v = std::mem::take(&mut self.shadows);
                        v.sort_by_key(|b| key(*b));
                        self.shadows = v;
                        self.shadows_for = self.focus;
                    }
                    let b = self.shadows.pop().unwrap();
                    if self.drawn.contains_key(&b) { self.redraw(sim, b) }
                    continue;
                }
                match self.later.pop_first() { Some(b) => { self.redraw(sim, b); continue } None => break }
            }
            if self.sorted_for != self.focus {
                let (fx, fy, nx) = (self.focus[0] as i64, self.focus[1] as i64, self.nb[0] as i64);
                self.todo.sort_by_key(|c| { let (x, y) = (*c as i64 % nx, *c as i64 / nx); std::cmp::Reverse((x - fx).pow(2) + (y - fy).pow(2)) });
                self.sorted_for = self.focus;
            }
            let c = self.todo.pop().unwrap();
            self.summarise_column(sim, c as usize);
        }
    }

    /// The next brick to draw again, the nearest the focus first (taken
    /// out of `dirty`).
    fn next_dirty(&mut self) -> Option<u32> {
        if self.dirty.is_empty() { return None }
        // (Sorted again when the focus moves or bricks were added.)
        if self.dirty_for != (self.focus, self.dirty.len()) {
            let (fx, fy, nb) = (self.focus[0] as i64, self.focus[1] as i64, self.nb);
            self.dirty_q = self.dirty.iter().copied().collect();
            self.dirty_q.sort_by_cached_key(|&b| { let (x, y) = ((b as usize % nb[0]) as i64, (b as usize / nb[0] % nb[1]) as i64); (std::cmp::Reverse((x - fx).pow(2) + (y - fy).pow(2)), std::cmp::Reverse(b)) });
        }
        let b = self.dirty_q.pop().expect("as many as dirty");
        self.dirty.remove(&b);
        self.dirty_for = (self.focus, self.dirty.len());
        Some(b)
    }

    fn redraw(&mut self, sim: &Sim, b: u32) {
        self.draws += 1;
        let now_dir = self.sun_toward();
        let before = self.traced.get(&b).copied();
        // (The way its `was` is traced at, once drawn: its last trace's in
        // a new sweep, else the one before it.)
        // (After a jump its traces are all the latest.)
        let was_dir = match before { Some((k, d, w)) if !self.jumped => if k != self.sweeps { d } else { w }, _ => now_dir };
        self.traced.insert(b, (self.sweeps, now_dir, was_dir));
        self.dirs = if self.dirs.0 == self.sweeps { (self.sweeps, now_dir, self.dirs.2) } else { (self.sweeps, now_dir, self.dirs.1) };
        let detail = self.want(b as usize);
        let mut d = self.draw_brick(sim, b as usize, detail);
        let was_at = std::mem::replace(&mut self.drawn_at[b as usize], detail);
        let moved = was_at != detail;
        let old = self.drawn.get(&b);
        // The sun's traces before this one, each cell or block from its own
        // (new: none, all three the latest). Drawn at another detail (zoomed
        // mid-sweep), from where it was: a 10 cm cell the 40 cm block it's
        // in, a 40 cm block its eighth's cells (their mean share), so it
        // fades on with the rest. The first trace in a sweep moves them back
        // one; another in the same sweep (the brick changed) replaces the
        // latest. (After a jump, none: its traces are drawn at once.)
        if let Some(o) = old.filter(|_| !self.jumped) {
            let back = before.is_some_and(|(k, _, _)| k != self.sweeps);
            let at = |l: u16| o.binary_search_by_key(&l, |p| p.l).ok().map(|i| (o[i].sun, o[i].was, o[i].older));
            let eighth = |l: u16| { let (x, y, z) = (l % 8, l / 8 % 8, l / 64); x / 4 + 2 * (y / 4) + 4 * (z / 4) };
            for x in &mut d {
                let p = if !moved { at(x.l) }
                else if detail == DETAIL_10CM { at(eighth(x.l)) }
                else {
                    let cells: Vec<&Drawn> = o.iter().filter(|p| eighth(p.l) == x.l).collect();
                    let mean = |f: fn(&Drawn) -> u8| share_q(cells.iter().map(|p| share_of(f(p))).sum::<f32>() / cells.len() as f32);
                    (!cells.is_empty()).then(|| (mean(|p| p.sun), mean(|p| p.was), mean(|p| p.older)))
                };
                if let Some((sun, was, older)) = p { (x.was, x.older) = if back { (sun, was) } else { (was, older) }; }
            }
        }
        // Touched by a change: its new shadows at once, whatever the sweep.
        // Its earlier trace is made again with the change, toward the way it
        // was at, so it goes on fading with the land round it; a cell the
        // change shaded or lit has it (and the one before) from that. (None
        // drawn before, or after a jump: as a fresh drawing; drawn at
        // another detail, its carried-over fade kept.)
        if self.touched.remove(&b) && !self.jumped && !moved && old.is_some() {
            self.aim.set(Some(was_dir));
            let then = self.draw_brick(sim, b as usize, detail);
            self.aim.set(None);
            for x in &mut d {
                match then.binary_search_by_key(&x.l, |p| p.l) {
                    Ok(i) => if then[i].sun != x.was { (x.was, x.older) = (then[i].sun, then[i].sun) },
                    Err(_) => (x.was, x.older) = (x.sun, x.sun),
                }
            }
        }
        if !moved && old.map_or(d.is_empty(), |o| *o == d) { return }
        if d.is_empty() { self.drawn.remove(&b); } else { self.drawn.insert(b, d); }
        self.changed.insert(b);
    }

    /// The view: 10 cm cells over the refined bricks' bounding box (the
    /// rest of it air), and the bricks whose drawing changed since the
    /// last view (`None` if none did). At 40 cm the refined cells' solids
    /// are left out (the blocks draw them); their gas and flames stay.
    pub fn view(&mut self, sim: &Sim) -> (View, Option<Patch>) {
        let t0 = crate::sandbox::now_ms();
        self.update(sim);
        if self.film { while self.unsummarised() + self.shadows.len() > 0 { self.work_for(sim, f64::INFINITY) } }
        if self.shadows.is_empty() && self.sweep_began.is_none() { self.settle = (self.settle + 1.0 / SETTLE_VIEWS).min(1.0) }
        let t1 = crate::sandbox::now_ms();
        let w = &sim.world;
        // The refined bricks' bounding box.
        let (mut lo, mut hi) = ([usize::MAX; 3], [0usize; 3]);
        for k in &w.index.keys {
            if !fine(sim, *k) { continue }
            for a in 0..3 { lo[a] = lo[a].min(k[a] as usize); hi[a] = hi[a].max(k[a] as usize) }
        }
        let any = lo[0] != usize::MAX;
        let (at, dims) = if any { (lo.map(|v| v * B), [0, 1, 2].map(|a| (hi[a] - lo[a] + 1) * B)) } else { ([0; 3], [0; 3]) };
        // Its size grows as a fire does: room for the next power of two,
        // so WebAssembly's allocator can reuse the block a later frame
        // frees (sizes a little bigger each frame never fit the hole the
        // last one left, and its memory never shrinks).
        let n = dims[0] * dims[1] * dims[2];
        let mut cells = Vec::with_capacity(n.next_power_of_two());
        cells.resize(n, ViewCell::default());
        // The tufts the simulation's light passes through unrecorded (see
        // `fv_core::view::light_unseen`).
        let mut unseen = vec![false; n];
        // The simulation's light is per window (the first window's in
        // `sim.light`, the others' in `sim.lights`), each indexed as the
        // window's own box of bricks: the light on and from world cell
        // (x, y, z), or `None` outside every window.
        let windows = sim.levels.as_deref().map(|l| l.windows.clone()).unwrap_or_default();
        let near_w = self.near_weight();
        self.near_refresh(sim, NEAR_REFRESH_MS);
        // (Films draw every frame whole.)
        self.near_first.set(if self.film { u32::MAX } else { NEAR_FIRST_PER_VIEW });
        let window_light = |x: usize, y: usize, z: usize| -> Option<([f32; 3], [f32; 3], (&fv_core::rad::Light, usize))> {
            let k = [(x / B) as i32, (y / B) as i32, (z / B) as i32];
            let j = windows.iter().position(|w| (0..3).all(|a| k[a] >= w[0][a] && k[a] <= w[1][a]))?;
            let [lo, hi] = windows[j];
            let d = [0, 1, 2].map(|a| (hi[a] - lo[a] + 1) as usize);
            let b = [0, 1, 2].map(|a| (k[a] - lo[a]) as usize);
            let i = ((b[2] * d[1] + b[1]) * d[0] + b[0]) * BRICK_CELLS + ((z % B) * B + y % B) * B + x % B;
            // (Radiation over every brick, when levels aren't sparse, lights
            // the world itself: `sim.light`, whatever the window.)
            let whole = sim.levels.as_deref().is_some_and(|l| !l.p.sparse);
            let light = if j == 0 || whole { &sim.light } else { sim.lights.get(j - 1)? };
            // µJ per tick on a face → W/m²; µJ per tick → W.
            const TO_W_M2: f32 = 2e-5 * 1e6 / fv_core::substance::FACE_MM2 as f32;
            const TO_W: f32 = 2e-5;
            // Light is kept by the held cells of the box it was worked out
            // over, in its order; the steady parts by the full box's. That
            // box is the world (radiation over every brick), or else the
            // window's own (`window_boxes`, sparse levels); just after an
            // edit dropped it, before the next tick builds it again, none
            // can be read.
            let (held, dense) = if whole { (sim.world.try_idx(x, y, z)?, sim.world.dense_index(x, y, z)) } else {
                let b = sim.window_boxes.get(j).and_then(|b| b.as_ref())?;
                (b.world.held_of(i)?, i)
            };
            let l = light.incident.get(held)?;
            let g = light.glow.get(held)?;
            Some((l.map(|v| v as f32 * TO_W_M2), g.map(|v| v as f32 * TO_W), (light, dense)))
        };
        // The steady sources' share (sun, sky and moon) of the light on cell
        // `i` of a window's `light`, W/m², at most all of it.
        let steady_of = |light: &fv_core::rad::Light, i: usize, l: [f32; 3]| -> [f32; 3] {
            const TO_W_M2: f32 = 2e-5 * 1e6 / fv_core::substance::FACE_MM2 as f32;
            let mut st = [0i64; 3];
            if let Some(sd) = &light.steady { for p in &sd.parts { let d = p.get(i); for k in 0..3 { st[k] += d[2 + k] } } }
            std::array::from_fn(|k| (st[k] as f32 * TO_W_M2).min(l[k]))
        };
        let no_light = fv_core::rad::Light::new(0);
        // Something put there since the last tick, not lit yet.
        let fresh = sim.steady_stale();
        if any {
            for z in 0..dims[2] { for y in 0..dims[1] { for x in 0..dims[0] {
                let (gx, gy, gz) = (at[0] + x, at[1] + y, at[2] + z);
                if !fine(sim, [(gx / B) as i32, (gy / B) as i32, (gz / B) as i32]) { continue }
                let Some(i) = w.try_idx(gx, gy, gz) else { continue };
                let mut c = cell_view(w, &no_light, i);
                let wl = window_light(gx, gy, gz);
                // (The simulation's record as the view gives it: a tuft
                // lit by what arrives at it, as `cell_view` does.)
                if let Some((l, g, (light, li))) = wl {
                    // Once the sun, moon and sky are too faint for whole
                    // packets, their light is drawn by the cell's shares
                    // as the far land's, eased in by `near_w`; a fire's
                    // (the rest) stays the packets'. (Picture only.)
                    // (A twig too thin for the simulation's light to meet
                    // at all, `unseen_by_light`, as coarse as packets get:
                    // by its shares wholly, whatever the sky, and then a
                    // light the twigs round it can borrow.)
                    let thin = fv_core::view::unseen_by_light(&w.cells[i], &w.subs);
                    let cell_w = if thin { 1.0 } else { near_w };
                    let near = (cell_w > 0.0 && c.kind != AIR).then(|| self.near_light(sim, gx, gy, gz)).flatten();
                    c.light = match near {
                        Some(q) => {
                            let st = steady_of(light, li, l);
                            let a = fv_core::view::arriving(&w.cells[i], &w.subs, std::array::from_fn(|k| l[k] - st[k] * cell_w));
                            let lit: [f32; 3] = std::array::from_fn(|k| a[k] + q[k] * cell_w);
                            // (Of it, the steady light: the shares, and what
                            // is left of the packets' steady part.)
                            let steady = fv_core::view::arriving(&w.cells[i], &w.subs, st).iter().sum::<f32>() * (1.0 - cell_w) + q.iter().sum::<f32>() * cell_w;
                            let all: f32 = lit.iter().sum();
                            c.sky = if all > 0.0 { (steady / all).clamp(0.0, 1.0) } else { 0.0 };
                            lit
                        }
                        None => fv_core::view::arriving(&w.cells[i], &w.subs, l),
                    };
                    c.glow = g;
                    unseen[(z * dims[1] + y) * dims[0] + x] = thin && near.is_none()
                }
                if c.kind != AIR {
                    if self.detail == DETAIL_40CM { c.kind = AIR }
                    // A refined cell outside the simulation's light windows
                    // (it lights only those), or one no light at all has
                    // reached yet (a body turned to flesh would be drawn black
                    // for a tick; what is buried has no open face): the quiet
                    // land's light. (A twig light all but never meets has
                    // `light_unseen`.)
                    else if wl.is_none_or(|(l, _, _)| fresh && l == [0.0; 3]) && !unseen[(z * dims[1] + y) * dims[0] + x] {
                        let me = code_of(&w.cells[i], &w.subs);
                        let (x, y, z) = (gx as i64, gy as i64, gz as i64);
                        let faces = open_faces(&|a, b, c| self.code(sim, a, b, c), x, y, z);
                        if faces != 0 { c.light = self.light_at(sim, x, y, z, faces, me).0 }
                    }
                }
                cells[(z * dims[1] + y) * dims[0] + x] = c;
            }}}
        }
        fv_core::view::light_unseen(&mut cells, dims, &unseen);
        let mut bodies = Vec::new();
        for (pos, _rot, c) in sim.bodies.cells() {
            let vc = ViewCell { kind: if c.opaque(&w.subs) { SOLID } else { POROUS }, substance: c.substance, left: 255, ..Default::default() };
            // (Metres to cells.)
            let cells = 1_000.0 / fv_core::substance::CELL_MM as f32;
            bodies.push((std::array::from_fn(|k| pos[k] * cells - at[k] as f32), vc));
        }
        let mut colours: Vec<[u8; 3]> = w.subs.iter().map(|s| s.colour).collect();
        colours.push([0x3c, 0x6a, 0x86]);
        let t2 = crate::sandbox::now_ms();
        let haze = self.haze(sim);
        self.took_ms = [t1 - t0, t2 - t1, crate::sandbox::now_ms() - t2];
        let view = View { nx: dims[0], ny: dims[1], nz: dims[2], cells, colours, tick: w.tick, bodies, at: at.map(|v| v as i32), blocks: Vec::new(), blocks_version: 0, tint: None, haze };
        if self.changed.is_empty() && !self.reset { return (view, None) }
        // Each brick's level, with [`DRAWN_40CM`] when it's drawn at 40 cm
        // and [`TRACED_ODD`] when its latest trace is an odd sweep's.
        let bricks = std::mem::take(&mut self.changed).into_iter().map(|b| {
            let at40 = if self.drawn_at[b as usize] == DETAIL_40CM { DRAWN_40CM } else { 0 };
            let odd = if self.traced_odd(b) { TRACED_ODD } else { 0 };
            (b, self.level[b as usize] | at40 | odd, self.drawn.get(&b).cloned().unwrap_or_default())
        }).collect();
        let reset = std::mem::take(&mut self.reset);
        (view, Some(Patch { detail: self.detail, reset, bricks }))
    }

    /// The smoke and mist in the coarse bricks, at 10 cm: each coarse
    /// cell's soot and drops per litre of its gas room, interpolated
    /// between coarse cells' middles (trilinear; a refined brick's coarse
    /// cells by their cells' gas, so it joins the refined smoke smoothly;
    /// a brick that isn't resident has none), for the cells of coarse
    /// bricks round any coarse cell with some, where it's thick enough to
    /// show. Lit by the sun and sky reaching each coarse cell's middle.
    fn haze(&self, sim: &Sim) -> Vec<Haze> {
        let Some(lv) = sim.levels.as_deref() else { return Vec::new() };
        let w = &sim.world;
        let g = [(self.nb[0] * 2) as i64, (self.nb[1] * 2) as i64, (self.nb[2] * 2) as i64];
        let inside = |c: [i64; 3]| c.iter().zip(&g).all(|(v, n)| *v >= 0 && v < n);
        let key = |c: [i64; 3]| [(c[0] / 2) as i32, (c[1] / 2) as i32, (c[2] / 2) as i32];
        let mut memo: HashMap<[i64; 3], (f32, f32)> = HashMap::new();
        let mut conc = |c: [i64; 3]| -> (f32, f32) {
            if let Some(v) = memo.get(&c) { return *v }
            let r = if !inside(c) || w.index.slot(key(c)).is_none() { (0.0, 0.0) } else {
                let at = |l: usize| (c[0] as usize * BLOCK + l % BLOCK, c[1] as usize * BLOCK + l / BLOCK % BLOCK, c[2] as usize * BLOCK + l / (BLOCK * BLOCK));
                let (mut soot, mut mist) = (0i64, 0i64);
                for l in 0..BLOCK * BLOCK * BLOCK {
                    let (x, y, z) = at(l);
                    let cell = lv.window_cell(w, x, y, z);
                    soot += cell.gas[Gas::Soot as usize].0;
                    mist += cell.gas[Gas::Droplets as usize].0;
                }
                // No smoke or mist: none to show, whatever the room for gas
                // (the costly part, so only worked out when there is some).
                if soot == 0 && mist == 0 { (0.0, 0.0) } else {
                    let mut ml = 0i64;
                    for l in 0..BLOCK * BLOCK * BLOCK { let (x, y, z) = at(l); ml += lv.window_cell(w, x, y, z).gas_volume_ml(&w.subs) }
                    if ml > 0 { (soot as f32 / ml as f32, mist as f32 / ml as f32) } else { (0.0, 0.0) }
                }
            };
            memo.insert(c, r);
            r
        };
        // How thick smoke looks (fv-render's: optical depth per cell).
        let tau = |(s, m): (f32, f32)| s * 0.25 + m * 0.008;
        let coarse = |c: [i64; 3]| inside(c) && w.index.slot(key(c)).is_some() && !fine(sim, key(c));
        let mut near: BTreeSet<[i64; 3]> = BTreeSet::new();
        for k in &w.index.keys {
            if fine(sim, *k) { continue }
            for q in 0..8i64 {
                let c = [k[0] as i64 * 2 + (q & 1), k[1] as i64 * 2 + (q >> 1 & 1), k[2] as i64 * 2 + (q >> 2)];
                if tau(conc(c)) < 0.01 { continue }
                for d in 0..27i64 {
                    let n = [c[0] + d % 3 - 1, c[1] + d / 3 % 3 - 1, c[2] + d / 9 - 1];
                    if coarse(n) { near.insert(n); }
                }
            }
        }
        let mut out = Vec::new();
        let d = self.light.to_sun;
        let ql = self.light;
        for c in near {
            let mid = [c[0] * 4 + 2, c[1] * 4 + 2, c[2] * 4 + 2];
            // (Square to the sun, as smoke takes it.)
            let (st, kt) = (self.through(sim, mid[0], mid[1], mid[2], [0, 0, 0], d, false), self.through(sim, mid[0], mid[1], mid[2], [0, 0, 0], [0.0, 0.0, 1.0], true));
            let light: [f32; 3] = [0, 1, 2].map(|b| ql.sun[b] * (st + fv_draw::far_light::BOUNCE) + ql.sky[b] * fv_draw::far_light::SKY_OPEN * kt);
            for l in 0..64i64 {
                let p = [c[0] * 4 + l % 4, c[1] * 4 + l / 4 % 4, c[2] * 4 + l / 16];
                if solid(self.code(sim, p[0], p[1], p[2])) { continue }
                // Trilinear between the coarse cells' middles.
                let u = p.map(|v| (v as f32 + 0.5) / BLOCK as f32 - 0.5);
                let i0 = u.map(|v| v.floor() as i64);
                let f = [0, 1, 2].map(|a| u[a] - i0[a] as f32);
                let (mut soot, mut mist) = (0.0, 0.0);
                for corner in 0..8i64 {
                    let o = [corner & 1, corner >> 1 & 1, corner >> 2];
                    let wgt: f32 = (0..3).map(|a| if o[a] == 1 { f[a] } else { 1.0 - f[a] }).product();
                    if wgt == 0.0 { continue }
                    let (s, m) = conc([i0[0] + o[0], i0[1] + o[1], i0[2] + o[2]]);
                    soot += wgt * s;
                    mist += wgt * m;
                }
                if tau((soot, mist)) <= 0.03 { continue }
                out.push(Haze { at: [p[0] as i32, p[1] as i32, p[2] as i32], soot, mist, light });
            }
        }
        out
    }

    /// Every drawn cell or block now, worked out from scratch (every brick
    /// of the box): for tests, which hold the incremental drawing to it.
    pub fn reference(&self, sim: &Sim) -> Vec<(u32, u8, Drawn)> {
        let mut v = Valley::empty(self.nb, self.span.clone(), self.top, self.focus, self.water, self.sky);
        v.detail = self.detail;
        v.screen = self.screen;
        v.shown = self.shown.clone();
        v.src = self.src.clone();
        v.slot = self.slot.clone();
        v.was_res = self.was_res.clone();
        for b in 0..v.level.len() {
            let k = v.key(b).map(|x| x as i32);
            v.level[b] = Self::level_now(sim, k);
        }
        (0..v.level.len()).flat_map(|b| { let at = v.want(b); v.draw_brick(sim, b, at).into_iter().map(move |d| (b as u32, at, d)) }).collect()
    }

    /// Every drawn cell or block now, as the screen holds them after every
    /// patch.
    pub fn current(&self) -> Vec<(u32, u8, Drawn)> {
        let mut out: Vec<(u32, u8, Drawn)> = self.drawn.iter().flat_map(|(b, ds)| { let at = self.drawn_at[*b as usize]; ds.iter().map(move |d| (*b, at, *d)) }).collect();
        out.sort_by_key(|(b, _, d)| (*b, d.l));
        out
    }

    /// Box cell (x, y, z)'s shares of the sun and the sky, and
    /// whether it is a plant's (for fitting the light on one).
    pub fn quiet_shares(&self, sim: &Sim, x: i64, y: i64, z: i64) -> Option<(f32, f32, bool)> {
        let me = self.code(sim, x, y, z);
        if !solid(me) { return None }
        let faces = open_faces(&|a, b, c| self.code(sim, a, b, c), x, y, z);
        let (sun, sky, _) = self.shares_at(sim, x, y, z, faces, me);
        Some((sun, sky, porous(me)))
    }

    /// The quiet light the view would give box cell (x, y, z) (for
    /// checking it against the simulation's).
    /// [`Valley::quiet_light`]'s parts for box cell (x, y, z): its code,
    /// open faces, and sun, sky and moon shares (probes).
    #[doc(hidden)]
    pub fn quiet_parts(&self, sim: &Sim, x: i64, y: i64, z: i64) -> Option<(Code, u16, [f32; 3])> {
        let me = self.code(sim, x, y, z);
        if !solid(me) { return None }
        let faces = open_faces(&|a, b, c| self.code(sim, a, b, c), x, y, z);
        let faces = if porous(me) { faces | IS_POROUS } else { faces & !IS_POROUS };
        let (a, b, c) = self.shares_at(sim, x, y, z, faces, me);
        Some((me, faces, [a, b, c]))
    }

    /// How much of the steady light (sun, moon, sky) refined cells are
    /// drawn with by their shares instead of the simulation's packets: 0
    /// while there's light enough for whole packets everywhere (the open
    /// ground's light, green, 1 W/m² or more: 500 µJ a face a tick), all
    /// of it from a tenth of that (50 µJ: still 1 % from whole numbers, so
    /// the two agree all the way), the sun about 2° to 4.5° down.
    pub fn near_weight(&self) -> f32 {
        let l = &self.light;
        let g = l.sun[1] + l.sky[1] + l.moon[1];
        let t = ((NEAR_FROM_W_M2.ln() - g.max(1e-12).ln()) / (NEAR_FROM_W_M2 / NEAR_ALL_W_M2).ln()).clamp(0.0, 1.0);
        t * t * (3.0 - 2.0 * t)
    }

    /// The light on refined cell (x, y, z) from its shares now (the far
    /// land's light, [`Valley::light_at`]), kept per cell ([`Valley::near`]);
    /// `None` with no open face.
    fn near_light(&self, sim: &Sim, x: usize, y: usize, z: usize) -> Option<[f32; 3]> {
        let b = self.bi([x / B, y / B, z / B]) as u32;
        let l = ((z % B) * B + y % B) * B + x % B;
        let have = self.near.borrow().get(&b).map(|m| m[l]);
        let (sun, sky, moon, faces) = match have {
            Some(s) if s.3 != NEAR_UNTRACED => s,
            _ => {
                let left = self.near_first.get();
                if left == 0 { return None }
                let s = self.near_trace(sim, x as i64, y as i64, z as i64);
                if s.3 != 0 { self.near_first.set(left - 1) }
                self.near.borrow_mut().entry(b).or_insert_with(|| vec![(0.0, 0.0, 0.0, NEAR_UNTRACED); BRICK_CELLS].into_boxed_slice())[l] = s;
                s
            }
        };
        (faces != 0).then(|| self.light.lit(far_faces(faces), sun, sky, moon))
    }

    /// Box cell (x, y, z)'s shares and open faces, as [`Valley::near`] keeps them.
    fn near_trace(&self, sim: &Sim, x: i64, y: i64, z: i64) -> (f32, f32, f32, u16) {
        let me = self.code(sim, x, y, z);
        let faces = if solid(me) { open_faces(&|a, b, c| self.code(sim, a, b, c), x, y, z) } else { 0 };
        if faces == 0 { return (0.0, 0.0, 0.0, 0) }
        let faces = if porous(me) { faces | IS_POROUS } else { faces & !IS_POROUS };
        let (sun, sky, moon) = self.shares_at(sim, x, y, z, faces, me);
        (sun, sky, moon, faces)
    }

    /// Trace the stale bricks' kept cells again (nearest the focus first)
    /// for about `ms`; one no longer refined is let go.
    fn near_refresh(&mut self, sim: &Sim, ms: f64) {
        if self.near_stale.is_empty() { return }
        let t = crate::sandbox::now_ms();
        let (fx, fy, nb) = (self.focus[0] as i64, self.focus[1] as i64, self.nb);
        let mut order: Vec<u32> = self.near_stale.iter().copied().collect();
        order.sort_by_cached_key(|&b| { let (x, y) = ((b as usize % nb[0]) as i64, (b as usize / nb[0] % nb[1]) as i64); (x - fx).pow(2) + (y - fy).pow(2) });
        for b in order {
            if crate::sandbox::now_ms() - t > ms { break }
            self.near_stale.remove(&b);
            if self.level[b as usize] != LEVEL_10CM { self.near.borrow_mut().remove(&b); continue }
            let o = self.key(b as usize).map(|v| (v * B) as i64);
            let Some(kept) = self.near.borrow().get(&b).cloned() else { continue };
            let fresh: Box<[(f32, f32, f32, u16)]> = kept.iter().enumerate().map(|(l, s)| if s.3 == NEAR_UNTRACED { *s } else {
                let l = l as i64;
                self.near_trace(sim, o[0] + l % B as i64, o[1] + l / B as i64 % B as i64, o[2] + l / (B * B) as i64)
            }).collect();
            self.near.borrow_mut().insert(b, fresh);
        }
    }

    pub fn quiet_light(&self, sim: &Sim, x: i64, y: i64, z: i64) -> Option<[f32; 3]> {
        let me = self.code(sim, x, y, z);
        if !solid(me) { return None }
        let faces = open_faces(&|a, b, c| self.code(sim, a, b, c), x, y, z);
        Some(self.light_at(sim, x, y, z, faces, me).0)
    }
}

/// How square to the sun (unit `to_sun`) the open `faces` are, summed.
fn sun_cos(d: [f32; 3], faces: u16) -> f32 {
    // (As `sun_faces` gives them, without making the list.)
    let mut c = 0.0;
    for (p, n, a) in [(OPEN_PX, OPEN_NX, 0), (OPEN_PY, OPEN_NY, 1)] {
        if d[a] > 0.0 && faces & p != 0 { c += d[a] } else if d[a] < 0.0 && faces & n != 0 { c -= d[a] }
    }
    if d[2] > 0.0 && faces & OPEN_PZ != 0 { c += d[2] }
    c
}

/// The open `faces` toward the sun (unit `to_sun`): each one's outward
/// normal and how square it is to the sun.
fn sun_faces(d: [f32; 3], faces: u16) -> Vec<([i64; 3], f32)> {
    let mut out = Vec::new();
    for (p, n, a) in [(OPEN_PX, OPEN_NX, 0), (OPEN_PY, OPEN_NY, 1)] {
        let mut v = [0i64; 3];
        if d[a] > 0.0 && faces & p != 0 { v[a] = 1; out.push((v, d[a])) } else if d[a] < 0.0 && faces & n != 0 { v[a] = -1; out.push((v, -d[a])) }
    }
    if d[2] > 0.0 && faces & OPEN_PZ != 0 { out.push(([0, 0, 1], d[2])) }
    out
}

/// What changed in the drawing: the detail it's at, whether the screen
/// should drop all it holds first, and each changed brick's level and
/// drawing now (empty: it draws nothing).
pub struct Patch { pub detail: u8, pub reset: bool, pub bricks: Vec<(u32, u8, Vec<Drawn>)> }

/// Bytes for the screen: `"FVV8"`, the box's size in cells and in bricks
/// (u32 ×3 each), the 10 cm part's corner (i32 ×3) and body (as
/// [`crate::sandbox::view_wire`]), the haze (its count, u32, and per cell
/// its place u16 ×3, soot and mist f32 ×2, light u16 ×3), the far land's
/// sun blend ([`Valley::far_blend`]: its weight f32, which sweep u8), then 0 for no
/// change, or 1, the detail
/// (u8), reset (u8), the number of changed bricks (u32), and per brick its
/// index (u32), level (u8, with [`DRAWN_40CM`] and [`TRACED_ODD`]), count
/// (u32) and per drawn cell or block: `l` and `faces` (u16 ×2), substance,
/// char, left and sparse (u8 ×4), the sun's shares (latest, `was`,
/// `older`), the sky's and moon's (u8 ×5, [`share_q`]), water (u16); 15
/// bytes. Only the far land (cells and blocks the simulation doesn't light
/// at 10 cm) comes as shares, lit by the screen from the sky now; the 10 cm
/// part's cells keep the simulation's own light (u16 ×3, in the body).
/// (`"FVV5"`, before, sent light u16 ×3 in place of the shares: 16 bytes;
/// `"FVV6"` one sun share and no blend: 13; `"FVV7"` light from 1/1024
/// W/m², not 2^-30.)
pub fn encode(world: &World, nb: [usize; 3], v: &View, patch: Option<&Patch>, blend: [f32; 2]) -> Vec<u8> {
    let body = crate::sandbox::view_wire::encode(v);
    let drawn: usize = patch.map_or(0, |p| p.bricks.iter().map(|b| 9 + b.2.len() * 15).sum());
    // A power of two: see `Valley::view`.
    let mut o = Vec::with_capacity((64 + body.len() + v.haze.len() * 20 + drawn).next_power_of_two());
    o.extend_from_slice(b"FVV8");
    for d in [world.nx, world.ny, world.nz, nb[0], nb[1], nb[2]] { o.extend_from_slice(&(d as u32).to_le_bytes()) }
    for a in v.at { o.extend_from_slice(&a.to_le_bytes()) }
    o.extend_from_slice(&body);
    drop(body);
    o.extend_from_slice(&(v.haze.len() as u32).to_le_bytes());
    for h in &v.haze {
        for a in h.at { o.extend_from_slice(&(a as u16).to_le_bytes()) }
        o.extend_from_slice(&h.soot.to_le_bytes());
        o.extend_from_slice(&h.mist.to_le_bytes());
        for l in h.light { o.extend_from_slice(&light_q(l).to_le_bytes()) }
    }
    o.extend_from_slice(&blend[0].to_le_bytes());
    o.push(blend[1] as u8);
    match patch {
        None => o.push(0),
        Some(p) => {
            o.extend_from_slice(&[1, p.detail, p.reset as u8]);
            o.extend_from_slice(&(p.bricks.len() as u32).to_le_bytes());
            for (b, level, ds) in &p.bricks {
                o.extend_from_slice(&b.to_le_bytes());
                o.push(*level);
                o.extend_from_slice(&(ds.len() as u32).to_le_bytes());
                for d in ds {
                    o.extend_from_slice(&d.l.to_le_bytes());
                    o.extend_from_slice(&d.faces.to_le_bytes());
                    o.extend_from_slice(&[d.substance, d.char, d.left, d.sparse]);
                    o.extend_from_slice(&[d.sun, d.was, d.older, d.sky, d.moon]);
                    o.extend_from_slice(&d.water.to_le_bytes());
                }
            }
        }
    }
    o
}

/// One kind of surface cell in [`light_check`]: how many, the
/// simulation's mean light on them and the view's (W/m² per band).
pub struct LightRow { pub what: String, pub n: usize, pub sim: [f64; 3], pub view: [f64; 3] }

impl std::fmt::Display for LightRow {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        let (s, v) = (self.sim.iter().sum::<f64>(), self.view.iter().sum::<f64>());
        write!(f, "{:44} n {:6}  simulation {:6.1} {:6.1} {:6.1} (sum {s:6.1})  view {:6.1} {:6.1} {:6.1} (sum {v:6.1})  ×{:.2}",
            self.what, self.n, self.sim[0], self.sim[1], self.sim[2], self.view[0], self.view[1], self.view[2], if s > 0.0 { v / s } else { 0.0 })
    }
}

/// A box of the generated valley `metres` across round its first tree
/// near the river, all at 10 cm, run `ticks` ticks under the afternoon
/// sky; then every surface cell away from the box's sides, grouped by
/// substance, open top, and how much sun and sky reach it (as the view
/// traces them), with the simulation's light and the view's.
pub fn light_check(metres: f64, ticks: usize) -> (Sim, Vec<LightRow>) { light_check_under(metres, ticks, Sky::afternoon()) }

/// [`light_check`] under `sky`.
pub fn light_check_under(metres: f64, ticks: usize, sky: Sky) -> (Sim, Vec<LightRow>) {
    let g = Generator::new(7, GenParams::default());
    let n = (metres * (1_000 / fv_core::substance::CELL_MM) as f64 / B as f64).ceil() as i32;
    let (vx, vy) = (g.params().valley_x, 160i64);
    let t = g.trees(vx - 400, vy - 400, vx + 400, vy + 400)[0];
    let (cx, cy) = ((t[0] / B as i64) as i32, (t[1] / B as i64) as i32);
    let (x0, y0) = (cx - n / 2, cy - n / 2);
    let (mut lo, mut hi) = (i32::MAX, i32::MIN);
    for by in y0..y0 + n { for bx in x0..x0 + n { let (s, t) = g.column_span(bx, by); lo = lo.min(s); hi = hi.max(t) } }
    let w = g.world(&Edits::new(), [x0, y0, lo - 1], [n as usize, n as usize, (hi - lo + 4) as usize]);
    let mut sim = Sim::new(w, sky);
    for _ in 0..ticks { sim.step() }
    let rows = light_rows(&sim, PASS);
    (sim, rows)
}

/// [`light_check`]'s rows for the box `sim`, with plants letting `pass` through.
pub fn light_rows(sim: &Sim, pass: Pass) -> Vec<LightRow> {
    let mut v = Valley::for_dense(&sim.world, sim.sky);
    v.pass = pass;
    let w = &sim.world;
    let mut rows: std::collections::BTreeMap<String, (usize, [f64; 3], [f64; 3])> = Default::default();
    let m = 30i64;
    for z in 0..w.nz as i64 { for y in m..w.ny as i64 - m { for x in m..w.nx as i64 - m {
        let me = v.code(sim, x, y, z);
        if !solid(me) { continue }
        let faces = open_faces(&|a, b, c| v.code(sim, a, b, c), x, y, z);
        if faces == 0 { continue }
        let i = w.idx(x as usize, y as usize, z as usize);
        let s = cell_view(w, &sim.light, i).light;
        let (view, sky) = v.light_at(sim, x, y, z, faces, me);
        let d = v.light.to_sun;
        let sun = sun_faces(d, faces).iter().map(|(n, cos)| cos * v.through(sim, x, y, z, *n, d, false)).sum::<f32>() / sun_cos(d, faces).max(1e-6);
        let bucket = |t: f32| if t >= 0.999 { "all" } else if t > 0.3 { "some" } else if t > 0.0 { "little" } else { "none" };
        let name = w.subs[(me & SUBSTANCE_BITS) as usize].name;
        let h = std::f32::consts::FRAC_1_SQRT_2;
        let rim = faces & OPEN_PZ != 0 && sky >= 0.999 && [[1.0, 0.0], [-1.0, 0.0], [0.0, 1.0], [0.0, -1.0]].iter().any(|u: &[f32; 2]| v.through(sim, x, y, z, [0, 0, 1], [u[0] * h, u[1] * h, h], true) < 0.999);
        let key = format!("{name:7} top {} sun {:6} sky {:6}{}", if faces & OPEN_PZ != 0 { "open" } else { "shut" }, bucket(sun), bucket(sky), if rim { " rim" } else { "" });
        let e = rows.entry(key).or_insert((0, [0.0; 3], [0.0; 3]));
        e.0 += 1;
        for k in 0..3 { e.1[k] += s[k] as f64; e.2[k] += view[k] as f64 }
    }}}
    rows.into_iter().filter(|(_, r)| r.0 >= 30).map(|(what, (n, s, vv))| LightRow { what, n, sim: s.map(|x| x / n as f64), view: vv.map(|x| x / n as f64) }).collect()
}

/// The generated valley `metres` across, a grass fire lit in its middle and
/// run `ticks` ticks; then, over the refined bricks' surface cells away from
/// the fire (not glowing, below 60 °C, top open), by substance: how many,
/// the light the view draws them with (the simulation's) and the quiet
/// light it would give them, W/m² summed over the bands. The seam between
/// refined and quiet land shows if these differ.
pub fn seam_check(metres: u32, ticks: u64) -> Vec<(String, usize, f64, f64)> { seam_check_under(metres, ticks, None) }

/// [`seam_check`] under `sky` (set at the start) if given.
pub fn seam_check_under(metres: u32, ticks: u64, sky: Option<Sky>) -> Vec<(String, usize, f64, f64)> {
    let (sim, mut v) = seam_valley(metres, ticks, sky);
    seam_rows(&sim, &mut v)
}

/// The valley [`seam_check_under`] looks at.
pub fn seam_valley(metres: u32, ticks: u64, sky: Option<Sky>) -> (Sim, Valley) {
    use fv_core::sim::Scheduled;
    let (mut sim, v) = build(metres, 7);
    if let Some(s) = sky { sim.sky = s }
    let n = v.nb;
    let (x, y) = (n[0] * 4, n[1] * 4);
    let z = (0..sim.world.nz).rev().find(|&z| solid(v.code(&sim, x as i64, y as i64, z as i64))).unwrap();
    for t in 0..ticks {
        if t < 40 { for d in 0..16u32 { sim.schedule(Scheduled { tick: sim.world.tick, peer: 0, seq: d, command: Command::Heat { x: (x + d as usize % 4) as u16, y: (y + d as usize / 4) as u16, z: z as u16, energy: fv_core::units::joules(400) } }) } }
        sim.step();
    }
    (sim, v)
}

/// [`seam_check`]'s rows for the valley `sim` drawn by `v`, with what `v`
/// has plants let through.
pub fn seam_rows(sim: &Sim, v: &mut Valley) -> Vec<(String, usize, f64, f64)> {
    let (view, _) = v.view(sim);
    let mut rows: std::collections::BTreeMap<String, (usize, f64, f64)> = Default::default();
    for zz in 0..view.nz { for yy in 0..view.ny { for xx in 0..view.nx {
        let c = &view.cells[(zz * view.ny + yy) * view.nx + xx];
        if c.kind == AIR || c.glow.iter().sum::<f32>() > 0.0 || c.temp_c > 60.0 { continue }
        let (gx, gy, gz) = ((view.at[0] as usize + xx) as i64, (view.at[1] as usize + yy) as i64, (view.at[2] as usize + zz) as i64);
        let me = v.code(sim, gx, gy, gz);
        let faces = open_faces(&|a, b, c| v.code(sim, a, b, c), gx, gy, gz);
        if faces & OPEN_PZ == 0 { continue }
        let q = v.light_at(sim, gx, gy, gz, faces, me).0;
        let e = rows.entry(sim.world.subs[(me & SUBSTANCE_BITS) as usize].name.to_string()).or_insert((0, 0.0, 0.0));
        e.0 += 1;
        e.1 += c.light.iter().sum::<f32>() as f64;
        e.2 += q.iter().sum::<f32>() as f64;
    }}}
    rows.into_iter().map(|(k, (n, s, q))| (k, n, s / n as f64, q / n as f64)).collect()
}

/// The generated valley `metres` across at night, a grass fire lit in its
/// middle and run `ticks` ticks; then the open tops of the quiet land
/// nearest the fire (within a metre of the nearest) and the refined tops
/// the same distance from it: how far off they start (cells), and the
/// mean light on each, the quiet land's as the screen lights it (W/m²
/// summed over the bands). Far land takes no firelight: a known gap.
pub fn fire_edge_check(metres: u32, ticks: u64) -> (f32, f32, f32) {
    use fv_core::sim::Scheduled;
    let (mut sim, mut v) = build(metres, 7);
    sim.sky = Sky::NIGHT;
    let n = v.nb;
    let (x, y) = (n[0] * 4, n[1] * 4);
    let z = (0..sim.world.nz).rev().find(|&z| solid(v.code(&sim, x as i64, y as i64, z as i64))).unwrap();
    for t in 0..ticks {
        if t < 40 { for d in 0..16u32 { sim.schedule(Scheduled { tick: sim.world.tick, peer: 0, seq: d, command: Command::Heat { x: (x + d as usize % 4) as u16, y: (y + d as usize / 4) as u16, z: z as u16, energy: fv_core::units::joules(400) } }) } }
        sim.step();
    }
    while v.unsummarised() > 0 { v.fill(&sim, 1e9) }
    let (view, _) = v.view(&sim);
    let light = quiet_light(&sim.sky);
    let dist = |a: i64, b: i64| (((a - x as i64).pow(2) + (b - y as i64).pow(2)) as f32).sqrt();
    let mut quiet = Vec::new();
    for (b, ds) in &v.drawn {
        if v.drawn_at[*b as usize] != DETAIL_10CM { continue }
        let k = v.key(*b as usize);
        for d in ds {
            if d.faces & OPEN_PZ == 0 { continue }
            let l = d.l as usize;
            quiet.push((dist((k[0] * B + l % B) as i64, (k[1] * B + l / B % B) as i64), drawn_light(&light, d).iter().sum::<f32>()));
        }
    }
    let near = quiet.iter().map(|q| q.0).fold(f32::MAX, f32::min);
    let mut refined = Vec::new();
    for zz in 0..view.nz.saturating_sub(1) { for yy in 0..view.ny { for xx in 0..view.nx {
        let c = &view.cells[(zz * view.ny + yy) * view.nx + xx];
        let above = &view.cells[((zz + 1) * view.ny + yy) * view.nx + xx];
        if c.kind == AIR || above.kind != AIR || c.glow.iter().sum::<f32>() > 0.0 { continue }
        let d = dist(view.at[0] as i64 + xx as i64, view.at[1] as i64 + yy as i64);
        if d >= near && d < near + 10.0 { refined.push(c.light.iter().sum::<f32>()) }
    }}}
    let mut q: Vec<f32> = quiet.iter().filter(|q| q.0 < near + 10.0).map(|q| q.1).collect();
    let mean = |v: &mut Vec<f32>| if v.is_empty() { 0.0 } else { v.iter().sum::<f32>() / v.len() as f32 };
    (near, mean(&mut q), mean(&mut refined))
}

/// # Horizon heights against traced shares (WO28 study, 25 Dec 2026)
///
/// Tried before landing the shares: each kept block storing, in place of
/// its sun share, the height of its horizon toward the sun's compass
/// direction (a byte), the screen comparing it with the sun's height each
/// frame (a smoothstep of ±0.27°, the sun's disc), so shadows lengthen at
/// once and sweeps follow only the sun's turning. [`horizon_check`] (the
/// example `horizon_check -- 16`) measures it on 16 m of 10 cm valley round
/// a birch, and the same with a plank deck 1.5 m up: about 3,800 open tops
/// each (under the crown and deck too), the share of them lit wrongly (off
/// a fresh trace's sun share by over 0.25), the sun lagging 1°, 3° or 6°
/// along its path (0.6 of it in height, 0.8 in direction). Birch (the deck
/// within 1 or 2 points):
///
/// | sun | lag | shares | aimed | horizon | + band | hybrid |
/// |----:|----:|-------:|------:|--------:|-------:|-------:|
/// | 60° | 1° | 0.2 % | 0.0 % | 23.6 % | 23.6 % | 21 % |
/// | 60° | 3° | 17 % | 0.4 % | 23.6 % | 23.6 % | 22 % |
/// | 8° | 1° | 3.1 % | 3.0 % | 16 % | 9.6 % | 12 % |
/// | 8° | 6° | 17 % | 9.1 % | 18 % | 13 % | 16 % |
/// | 4° | 1° | 6.6 % | 2.1 % | 14 % | 12 % | 12 % |
/// | 4° | 6° | 30 % | 20 % | 16 % | 15 % | 16 % |
/// | 2° | 1° | 8.2 % | 5.3 % | 6.6 % | 10.5 % | 6.2 % |
/// | 2° | 6° | 44 % | 28 % | 9.2 % | 14 % | 11 % |
/// | −2° | any | 0 % | 0 % | 0 % | — | 0–1 % |
///
/// (Aimed: traced for the sun half the lag on, as now landed. + band: a
/// third byte, what the blockers under the horizon height let through.
/// Hybrid: the traced share kept for tops with a gap under their blocker.)
/// One height can't say "partly": leaves and grass let part of the light
/// through, so it is 14 to 24 % wrong even fresh, and wins only with the
/// sun 2° up and 3° or more behind. Aimed shares land; the horizon not.
///
/// One row of [`horizon_check`]: the scene, the sun's height, the lag, and
/// for each way of keeping the far land's sunlight the share of the open
/// tops it lights wrongly (its sun share off a fresh trace's by over a
/// quarter): shares traced for the sun a sweep ago, shares aimed at the
/// sweep's middle (half the lag), a horizon height (lagged), a horizon
/// with what its blocker band lets through (a third byte, lagged), a
/// horizon that keeps the traced share for tops with a gap below it
/// (lagged).
pub struct HorizonRow { pub scene: String, pub sun: f64, pub lag: f64, pub n: usize, pub wrong: [f64; 5] }

/// A box of the generated valley `metres` across round its first tree,
/// all at 10 cm (and, for the "bridge" scene, a plank deck 1.5 m up beside
/// it): for the sun at each height in `suns` (from the south-west, setting
/// to the west), how wrongly each way of keeping the far land's sunlight
/// lights the open tops, when the sun has moved `lag` degrees along its
/// path since they were traced (at dusk, 0.6 of it in height, 0.8 in
/// direction). View only; a study (WO28; not run in CI: about 2 minutes).
pub fn horizon_check(metres: f64, suns: &[f64], lags: &[f64]) -> Vec<HorizonRow> {
    let g = Generator::new(7, GenParams::default());
    let n = (metres * 10.0 / B as f64).ceil() as i32;
    let (vx, vy) = (g.params().valley_x, 160i64);
    let t = g.trees(vx - 400, vy - 400, vx + 400, vy + 400)[0];
    let (cx, cy) = ((t[0] / B as i64) as i32, (t[1] / B as i64) as i32);
    let (x0, y0) = (cx - n / 2, cy - n / 2);
    let (mut lo, mut hi) = (i32::MAX, i32::MIN);
    for by in y0..y0 + n { for bx in x0..x0 + n { let (s, t) = g.column_span(bx, by); lo = lo.min(s); hi = hi.max(t) } }
    let mut out = Vec::new();
    for scene in ["birch", "bridge"] {
        let mut w = g.world(&Edits::new(), [x0, y0, lo - 1], [n as usize, n as usize, (hi - lo + 4 + 3) as usize]);
        let top = |w: &World, x: usize, y: usize| (0..w.nz).rev().find(|&z| w.cells[w.idx(x, y, z)].solid_mass().0 > 0);
        if scene == "bridge" {
            // A deck 3 m by 0.8 m, 1.5 m over the ground, 2 m north-east of the tree.
            let (bx, by) = ((t[0] - x0 as i64 * B as i64) as usize + 20, (t[1] - y0 as i64 * B as i64) as usize + 20);
            let gz = top(&w, bx, by).unwrap_or(0) + 15;
            let plank = w.cells[w.idx(bx, by, 0)];
            for y in by..by + 8 { for x in bx..bx + 30 { if x < w.nx && y < w.ny && gz < w.nz { let i = w.idx(x, y, gz); w.cells[i] = plank; w.cells[i].substance = WOOD } } }
        }
        let sim = Sim::new(w, Sky::afternoon());
        let v = Valley::for_dense(&sim.world, sim.sky);
        let w = &sim.world;
        let dir = |e: f64, az: f64| { let (e, a) = (e.to_radians(), az.to_radians()); [(e.cos() * a.sin()) as f32, (e.cos() * a.cos()) as f32, e.sin() as f32] };
        let m = 20usize;
        let tops: Vec<(i64, i64, i64)> = (m..w.ny - m).step_by(2).flat_map(|y| (m..w.nx - m).step_by(2).map(move |x| (x, y))).filter_map(|(x, y)| {
            // Every open top in the column (under a deck or crown too).
            Some((x, y, top(w, x, y)?))
        }).flat_map(|(x, y, zt)| (0..=zt).filter(move |&z| w.cells[w.idx(x, y, z)].solid_mass().0 > 0 && (z + 1 >= w.nz || w.cells[w.idx(x, y, z + 1)].solid_mass().0 == 0)).map(move |z| (x as i64, y as i64, z as i64)).collect::<Vec<_>>()).collect();
        let tr = |p: (i64, i64, i64), d: [f32; 3]| v.through(&sim, p.0, p.1, p.2, [0, 0, 1], d, false);
        let smooth = |a: f64, b: f64, x: f64| { let t = ((x - a) / (b - a)).clamp(0.0, 1.0); t * t * (3.0 - 2.0 * t) };
        for &lag in lags {
            for &sun in suns {
                let az = 250.0;
                let (dh, da) = (0.6 * lag, 0.8 * lag);
                // (Earlier at dusk: higher, and further south.)
                let (e0, a0) = (sun + dh, az - da);
                let mut wrong = [0usize; 5];
                let mut count = 0;
                for &p in &tops {
                    let truth = tr(p, dir(sun, az));
                    // The heights blocked toward the traced direction, 0.25° steps to 40°.
                    let ts: Vec<f32> = (0..160).map(|k| tr(p, dir(k as f64 * 0.25 + 0.125, a0))).collect();
                    let blocked: Vec<usize> = (0..160).filter(|&k| ts[k] < 0.5).collect();
                    let (bottom, topk) = (blocked.first().copied(), blocked.last().copied());
                    let hz = topk.map_or(-1.0, |k| (k + 1) as f64 * 0.25);
                    let horizon = smooth(hz - 0.27, hz + 0.27, sun) as f32;
                    // (A third byte: what the blocker band lets through, the
                    // trace's mean below the horizon height.)
                    let band = topk.map_or(1.0, |t| ts[..=t].iter().sum::<f32>() / (t + 1) as f32);
                    let window = band + (1.0 - band) * horizon;
                    let gap = match (bottom, topk) { (Some(b), Some(t)) => (b..=t).any(|k| ts[k] >= 0.5) || b > 0, _ => false };
                    let lagged = tr(p, dir(e0, a0));
                    let aimed = tr(p, dir(sun + dh / 2.0, az - da / 2.0));
                    let hybrid = if gap { lagged } else { horizon };
                    for (k, s) in [lagged, aimed, horizon, window, hybrid].iter().enumerate() { if (s - truth).abs() > 0.25 { wrong[k] += 1 } }
                    count += 1;
                }
                out.push(HorizonRow { scene: scene.into(), sun, lag, n: count, wrong: wrong.map(|c| c as f64 / count.max(1) as f64) });
            }
        }
    }
    out
}


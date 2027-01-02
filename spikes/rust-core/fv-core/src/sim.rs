//! One tick of the world, in order, with the books kept.

use crate::bodies::Bodies;
use crate::chem;
use crate::structure;
use crate::flow::Flow;
use crate::ledger::{Books, Totals};
use crate::rad::{self, Light, Radiation, Sky};
use crate::transport::{advect_steps, diffuse};
use crate::units::*;
use crate::world::World;

/// Something a player (or a test) does to the world. Commands are the only
/// way anything comes in from outside besides what crosses the box's edge,
/// and the books count them.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub enum Command {
    /// Hold a flame to a cell: put `energy` into it this tick (a torch gives
    /// ~1–5 kW, so 50–250 J a tick), but never past the flame's own
    /// temperature, [`HELD_FLAME`] ([`held_flame`]; lead, 23 Dec). The flame
    /// touches the solid if there is one, else it heats the air. Negative
    /// `energy` takes heat out as before.
    ///
    /// Known gap: this is a fast heater, not a realistic torch. A real
    /// flame passes only h·A·(T_flame − T_surface), ~1.2 kW to a tuft and
    /// ~40 W to a gram's twig, so fires would light ~10× slower; that rate
    /// comes with the σ-by-thickness and inner-surface recalibration, when
    /// the scenes that light with Heat are re-timed once.
    Heat { x: u16, y: u16, z: u16, energy: Energy },
    /// Let burnable gas into a cell, as a gas burner does: `mass` of fuel
    /// gas at the cell's gas temperature (its chemical energy and heat come
    /// in with it). Only into a cell with room for gas.
    Gas { x: u16, y: u16, z: u16, mass: Mass },
    /// A player's edit: replace the cell with fresh matter (`fill`) at
    /// temperature `t`. Everything that was in the cell leaves and the new
    /// matter comes in; both are booked as command input
    /// (`Books::commands`, `Books::commands_mass`), so the books stay exact.
    /// Solid matter is refused where a piece lies or reaches, as in
    /// [`Sim::place`]: nothing changes then. Water is poured only into a
    /// cell without solid matter (it adds to the water already there, up to
    /// a full cell). Solid placed with nothing holding it up falls at the
    /// next structure pass, as anything else would.
    Put { x: u16, y: u16, z: u16, fill: Fill, t: Temperature },
}

/// What a [`Command::Put`] puts in a cell.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub enum Fill {
    /// Fresh air (an eraser).
    Air,
    /// A full cell of a substance with `moisture` (per mille of its mass
    /// as water), bonded to its +x, +y and +z neighbours as `bonds` says
    /// ([`crate::cell::BOND_X`] …).
    Solid { substance: u8, moisture: u16, bonds: u8 },
    /// `um` micrometres more open water (a full cell is `CELL_MM` mm).
    Water { um: u32 },
}

/// The flame a [`Command::Heat`] holds to a cell, ~1 500 K (a torch's or a
/// lighter's flame at the fuel).
pub const HELD_FLAME: Temperature = Temperature(1_500_000);

/// What a held flame gives `c` in a tick: at most `energy`, and no more
/// than brings what it touches to the flame's temperature. A tiny cell
/// took a whole 500 J and reached 3 420 °C (WO31 bugs 6 and 16). (The rate
/// a real flame passes, h·A·ΔT, is a known gap: see [`Command::Heat`].)
pub fn held_flame(c: &crate::cell::Cell, subs: &[crate::substance::Substance], energy: Energy) -> Energy {
    if energy.0 <= 0 { return energy }
    let (t, cap) = if c.skin_capacity(subs).0 > 0 { (c.surface_temperature(subs), c.skin_capacity(subs)) }
        else if c.has_solid() { (c.solid_temperature(subs), c.solid_capacity(subs)) }
        else { (c.gas_temperature(), c.gas_capacity()) };
    if t >= HELD_FLAME { return Energy::ZERO }
    energy.min(cap * (HELD_FLAME - t))
}

impl Command {
    /// The cell a command acts on.
    pub fn at(&self) -> (u16, u16, u16) {
        match *self { Command::Heat { x, y, z, .. } | Command::Gas { x, y, z, .. } | Command::Put { x, y, z, .. } => (x, y, z) }
    }

    /// Why this command can't be applied in a world of `subs` substances,
    /// whoever sent it (a checkpoint's queue, or a peer at play): one check
    /// for both, on the command alone. Every command a caller makes passes:
    /// a held flame is heat let in, never taken out (the sandbox's and
    /// `Engine::schedule_heat`'s joules, from the page, are a flame's; no
    /// caller queues a negative `Heat`), at most what a cell may hold
    /// ([`crate::world::MAX_CELL_ENERGY`]: `Engine::schedule_heat` takes at
    /// most 2³¹ J, 2⁵¹ µJ); gas let in, at most what a cell may hold
    /// ([`crate::world::MAX_CELL_MASS`]); a `Put` at a temperature a cell
    /// may have ([`crate::world::MAX_CELL_T`], 10^5 K: the page puts cells at
    /// 15 °C) and of a substance in the table. ([`Sim::step`] also
    /// refuses heat or gas past what one cell may hold in a tick, counted
    /// in the order commands are applied.)
    pub fn check(&self, subs: usize) -> Result<(), String> {
        match *self {
            Command::Heat { energy, .. } if !(0..=crate::world::MAX_CELL_ENERGY).contains(&energy.0) => Err(format!("a held flame of {} µJ (0 to {} µJ)", energy.0, crate::world::MAX_CELL_ENERGY)),
            Command::Gas { mass, .. } if !(0..=crate::world::MAX_CELL_MASS).contains(&mass.0) => Err(format!("gas of {} µg (0 to {} µg)", mass.0, crate::world::MAX_CELL_MASS)),
            Command::Put { t, .. } if !(0..=crate::world::MAX_CELL_T).contains(&t.0) => Err(format!("a cell put at {} mK", t.0)),
            Command::Put { fill: Fill::Solid { substance, .. }, .. } if substance as usize >= subs => Err(crate::world::unknown_substance(substance, subs)),
            _ => Ok(()),
        }
    }
}

/// This tick's commands, `due` (in the order they are applied: tick, peer,
/// sequence), less those refused, each with why: [`Command::check`], and
/// heat or gas into one cell past what a cell may hold
/// ([`crate::world::MAX_CELL_ENERGY`], [`crate::world::MAX_CELL_MASS`]),
/// counted in that order. It depends only on the commands, which every
/// peer has alike in the same order, so every peer refuses the same.
fn admit(due: Vec<Scheduled>, subs: usize, refused: &mut Vec<(Scheduled, String)>) -> Vec<Scheduled> {
    let mut sums: std::collections::BTreeMap<((u16, u16, u16), bool), i64> = Default::default();
    let mut out = Vec::with_capacity(due.len());
    for s in due {
        let why = s.command.check(subs).err().or_else(|| {
            let (gas, v, max) = match s.command {
                Command::Heat { energy, .. } => (false, energy.0, crate::world::MAX_CELL_ENERGY),
                Command::Gas { mass, .. } => (true, mass.0, crate::world::MAX_CELL_MASS),
                Command::Put { .. } => return None,
            };
            let sum = sums.entry((s.command.at(), gas)).or_insert(0);
            // (Each at most `max`, so the sum stays far within an i64.)
            if *sum + v > max { return Some(format!("{} into one cell in a tick, past what a cell may hold", if gas { "gas" } else { "heat" })) }
            *sum += v;
            None
        });
        match why { Some(w) => refused.push((s, w)), None => out.push(s) }
    }
    out
}

/// Where a store holds an impossible amount ([`Sim::first_impossible`]).
#[derive(Clone, Debug, PartialEq)]
pub enum Impossible {
    /// A grid cell, and what it holds.
    Cell { at: [usize; 3], cell: crate::cell::Cell },
    /// A coarse cell of the levels, by index.
    Coarse(usize),
    /// A cell of a piece falling or asleep: the piece's id, the cell's
    /// offset in it, and what it holds.
    Piece { id: u64, offset: [i32; 3], cell: crate::cell::Cell },
    /// Heat in the gas store of a cell with no gas ([`crate::world::stranded`]),
    /// and the cell.
    StrandedHeat { at: [usize; 3], cell: crate::cell::Cell },
    /// The same in a coarse cell of the levels (by index): the µJ.
    StrandedCoarse { cell: usize, heat: i64 },
    /// Lying snow, over a cell's face.
    Snow(crate::snow::Pack),
}

/// Why an edit was refused ([`Sim::place`]).
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Refused {
    /// Solid matter where a piece lies.
    PieceThere,
}

/// What a [`Sim::cells_hook`] must bring up to date in the CPU's copy of
/// the world before the CPU reads it.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Need<'a> {
    /// These bricks' cells (this tick's commands are about to change them).
    Bricks(&'a [usize]),
    /// Every cell (structure or falling bodies are about to read them).
    Cells,
    /// Every cell and the light (the steady cache included): a caller
    /// (a test, the renderer, a peer) is about to read the whole state.
    All,
}

#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub struct Scheduled { pub tick: u64, pub peer: u16, pub seq: u32, pub command: Command }

/// The levels' phases, done elsewhere (see [`Sim::level_hook`]): diffusion
/// and carrying at least, the flow, the reaction and the light if it can.
pub trait LevelPhases: Send {
    /// The tick's diffusion, flow, carrying (in as few sub-steps as the flow
    /// allows, at most `most`) and reaction together, if it can: whether it
    /// did. If not, everything must be as it was, and the sim asks for them
    /// one by one. `windows_changed`: before carrying the coarse level needs
    /// the flow, on a coarse step's first tick
    /// ([`crate::levels::Levels::window_fluxes_again`], left to the sim).
    fn whole(&mut self, _lv: &mut crate::levels::Levels, _w: &mut World, _flow: &mut Flow, _windows_changed: bool, _most: i64) -> bool { false }
    /// As [`crate::levels::Levels::diffuse`].
    fn diffuse(&mut self, lv: &mut crate::levels::Levels, w: &mut World, vel: &dyn crate::transport::FaceVelocity);
    /// The same, and then the tick's flow (as [`Sim::flow_levels`] runs it)
    /// if it can. Whether it did: if not, the sim runs the flow itself.
    fn diffuse_and_flow(&mut self, lv: &mut crate::levels::Levels, w: &mut World, flow: &mut Flow) -> bool {
        self.diffuse(lv, w, flow);
        false
    }
    /// As [`crate::levels::Levels::advect`], in `steps` sub-steps.
    fn advect(&mut self, lv: &mut crate::levels::Levels, w: &mut World, vel: &dyn crate::transport::FaceVelocity, steps: i64);
    /// The same, and then the tick's reaction ([`chem::react_in`]) if it can.
    /// Whether it did: if not, the sim runs the reaction itself.
    fn advect_and_react(&mut self, lv: &mut crate::levels::Levels, w: &mut World, vel: &dyn crate::transport::FaceVelocity, steps: i64) -> bool {
        self.advect(lv, w, vel, steps);
        false
    }
    /// The tick's light in the windows' boxes (made from `w` as it stands),
    /// all of them: each box and its light exactly as [`rad::radiate_by`]
    /// leaves them, by the packet method. Whether it did: if not (and then
    /// nothing is changed), the sim works them out itself.
    fn light(&mut self, lv: &crate::levels::Levels, w: &World, sky: &Sky, windows: &mut [WindowLight]) -> bool {
        let _ = (lv, w, sky, windows);
        false
    }
}

/// One window's box and its light, before the light is worked out
/// ([`Sim::window_lights`]): the box's first brick in the world, the box,
/// and last tick's light.
pub struct WindowLight<'a> { pub window: [[i32; 3]; 2], pub world: &'a mut World, pub light: &'a mut Light }


pub struct Sim {
    pub world: World,
    pub flow: Flow,
    pub books: Books,
    pub light: Light,
    /// The save this world was loaded from held heat in the gas store of
    /// cells without gas (one from before 30 December 2026 may: WO31 bug
    /// 118). It plays on with it, so `first_impossible` doesn't look for
    /// it. Not moved out at the load: the loaded world is the one that was
    /// saved. Set by the reader; neither saved nor in the hash.
    pub(crate) loaded_stranded: bool,
    /// [`crate::world::World::writes`] at the end of the last tick. When the
    /// world's count has moved by the time this tick radiates, something
    /// outside the tick (a command, a player's or a plant's edit) changed
    /// cells, and the steady light (each part re-deposited until it is next
    /// traced, `rad::STEADY_EVERY`) is traced afresh: a cached deposit was
    /// worked out for the cells as they were, and a cell swapped for one that
    /// takes up far less light (grass for a twig) would get the old cell's
    /// sunlight for up to three ticks. Derived: while it differs, the hash
    /// and a checkpoint treat the steady cache as absent, as the next tick will.
    pub writes_seen: u64,
    /// This tick's: cells were written between ticks or by its commands
    /// (not by its own phases), so the steady light is traced afresh.
    edited: bool,
    /// What `World::fat_bricks` was listed for ([`find_fat`]). Derived.
    fat_listed: Option<(u64, u64, usize)>,
    /// Where hides are, as listed then.
    hides: Vec<[usize; 3]>,
    /// The sleeping pieces' cells that stand in the grid for this tick's
    /// radiation (bug 88), chosen once its commands are in, so that every way
    /// of running the tick (the CPU's phases, a whole tick elsewhere) takes
    /// the same. Empty between ticks.
    stand_ins: Vec<crate::bodies::Occupied>,
    pub sky: Sky,
    pub queue: Vec<Scheduled>,
    /// Commands refused when their tick came, and why ([`Command::check`]):
    /// dropped, the world as if never sent. Every peer refuses the same.
    /// Not state: not in the hash or checkpoints. (Kept for the caller to
    /// read and clear.)
    pub refused: Vec<(Scheduled, String)>,
    /// Air motion sub-steps per tick (each can carry one cell's worth).
    pub advect_steps: i64,
    /// Replaces the diffusion phase (used to split it between peers). It
    /// must leave the world exactly as `transport::diffuse` would.
    pub diffuse_hook: Option<Box<dyn FnMut(&mut World, &Flow) + Send>>,
    /// Replaces carrying (`transport::advect`, given the flow and the number
    /// of sub-steps), e.g. with the GPU's. It must leave the world exactly as
    /// `advect` would.
    pub advect_hook: Option<Box<dyn FnMut(&mut World, &Flow, i64) + Send>>,
    /// Replaces the reaction phase (`chem::react_in`, given the flow). It
    /// must leave the world exactly as `react_in` would.
    pub react_hook: Option<Box<dyn FnMut(&mut World, &Flow) + Send>>,
    /// With the levels: replaces their diffusion and carrying
    /// ([`crate::levels::Levels::diffuse`], [`crate::levels::Levels::advect`]),
    /// e.g. with the GPU's. It must leave the world and the levels exactly
    /// as those would. It may do the flow and the reaction too
    /// ([`LevelPhases::whole`]).
    pub level_hook: Option<Box<dyn LevelPhases>>,
    /// Replaces the flow's step (`Flow::step`, given the world as diffusion
    /// left it). It must leave the flow exactly as `step` would.
    pub flow_hook: Option<Box<dyn FnMut(&World, &mut Flow) + Send>>,
    /// Replaces diffusion, the flow, carrying and the reaction together
    /// (given the flow and the most carrying sub-steps allowed), for a GPU
    /// that runs them in one go. It must leave the world and the flow
    /// exactly as those four phases would.
    pub tick_hook: Option<Box<dyn FnMut(&mut World, &mut Flow, i64) + Send>>,
    /// Replaces the radiation phase (`rad::radiate_by` with `radiation`,
    /// given the sky and the light kept between ticks), e.g. with the
    /// GPU's. It must leave the world and the light exactly as it would.
    pub radiate_hook: Option<Box<dyn FnMut(&mut World, &Sky, &mut Light) + Send>>,
    /// View only: the visible light that left a window by a side or its
    /// floor and reached the valley's cells this tick ((x, y, z) in the box's
    /// cells, red, green, blue µJ), by cell (see `Levels::walk_hand_backs`).
    /// It includes cells inside windows (another's, or its own again after a
    /// bounce outside): no window's own light holds it, so a cell's light is
    /// its window's plus this.
    pub outside_light: Vec<([u16; 3], [i64; 3])>,
    /// The tick `outside_light` was made at (`world.tick` before it was
    /// counted on: one less than the world's tick once the step is done), so
    /// a view that reads it again without a step doesn't count it twice.
    pub outside_light_tick: u64,
    /// How the rest of that light ended this tick: out of the valley, or
    /// still going at the walk's limit (both booked as gone).
    pub outside_walked: rad::WalkedOut,
    /// Replaces diffusion, the flow, carrying, the reaction and radiation
    /// together (given the flow, the most carrying sub-steps allowed, the
    /// sky and the light), for a GPU that runs all five in one go. It must
    /// leave the world, the flow and the light exactly as those phases
    /// would (or, with a `cells_hook`, leave them so once that hook has
    /// brought the CPU's copy up to date). Not with `flames`.
    pub tick_all_hook: Option<Box<dyn FnMut(&mut World, &mut Flow, i64, &Sky, &mut Light) + Send>>,
    /// For a GPU that keeps the state between ticks: called before the CPU
    /// reads cells (this tick's commands, structure, falling bodies, and
    /// [`Sim::sync`]) to bring its copy up to date. The CPU's edits are
    /// found with `World::sleep.take_edited`.
    pub cells_hook: Option<Box<dyn FnMut(&mut World, &mut Light, Need) + Send>>,
    /// Pieces that came loose and are falling.
    pub bodies: Bodies,
    /// Look at what holds things up every this many ticks.
    pub structure_every: u64,
    /// How radiation travels (packets or a field).
    pub radiation: Radiation,
    /// When set, the heat each cell's flame released last tick, µJ (for
    /// probes and tests that measure where flames are; not part of the state).
    pub flames: Option<Vec<i64>>,
    /// When set, the water commands poured this tick: the cell, and the µg it
    /// gained (what listeners hear as rain, unlike water that seeps, or
    /// steam that settles; not part of the state).
    pub poured: Option<Vec<([usize; 3], i64)>>,
    /// Wall-clock time spent in each phase (`phase-timing` only).
    #[cfg(feature = "phase-timing")]
    pub clock: PhaseClock,
    /// The coarse level, when the world runs on two levels (see
    /// [`crate::levels`]); `None`: every brick at 10 cm, as always.
    pub levels: Option<Box<crate::levels::Levels>>,
    /// A CPU-only phase that runs once a tick after bodies and before the
    /// tick's tallies are booked, with every cell current (`Need::Cells`).
    /// `None` by default: nothing runs, so no hash or golden moves.
    ///
    /// It changes cells only through `World::get_mut`/`set` (which wake
    /// their bricks and mark them for the GPU's upload) and books through
    /// the `Books` it is given. It returns whether solid matter appeared or
    /// vanished in any cell, so Rapier's ground is rebuilt before the next
    /// body step (only then: rebuilding every tick would be costly). It must
    /// run single-threaded in a fixed order, so it is deterministic across
    /// thread counts and brick orders.
    ///
    /// Refused with levels on (the coarse level has its own books and
    /// sub-steps): `enable_levels*` and every two-level tick assert it is
    /// `None`. It costs a GPU sync each tick it is `Some` (WO27). Its time
    /// counts in phase-timing slot 5 ("structure+bodies"): the slot list is
    /// a fixed-size array read by fv-gpu's bench and fv-wasm's sandbox.
    /// Used by fv-rot (WO22).
    pub cpu_phase: Option<Box<dyn FnMut(&mut World, &mut Books) -> bool + Send>>,
    /// The sparse pool's other windows' light (the first window's is `light`).
    pub lights: Vec<Light>,
    /// The sparse pool's window boxes, kept between ticks (derived).
    pub window_boxes: Vec<Option<crate::levels::WindowBox>>,
    /// The extension slot: state of crates outside fv-core (plants, bodies,
    /// animals), by tag (see [`crate::ext_tags`], where every tag is listed
    /// with its owner). fv-core never reads or changes the bytes: it saves
    /// them in checkpoints (section `EXT1`) and folds them into
    /// [`Sim::hash`]. Empty: checkpoints and the hash as they always were.
    pub ext: std::collections::BTreeMap<u32, Vec<u8>>,
    /// Lying snow ([`crate::snow`]), stepped by the weather and never by a
    /// tick. `None` by default: checkpoints, totals and the hash as they
    /// always were.
    pub snow: Option<Box<crate::snow::Snow>>,
}

/// Wall-clock nanoseconds per phase, summed over the ticks stepped: commands,
/// diffuse, flow, advect, react, radiate, structure and bodies.
#[cfg(feature = "phase-timing")]
#[derive(Default, Clone, Debug)]
pub struct PhaseClock { pub ns: [u128; 7], pub ticks: u64, pub cells: usize }

#[cfg(feature = "phase-timing")]
impl PhaseClock {
    pub const NAMES: [&'static str; 7] = ["diffuse", "flow", "advect", "react", "radiate", "structure+bodies", "other"];
    /// Mean ms per tick, by phase, and the total.
    pub fn report(&self) -> String {
        let n = self.ticks.max(1) as f64;
        let total: u128 = self.ns.iter().sum();
        let parts: Vec<String> = Self::NAMES.iter().zip(self.ns).map(|(k, v)| format!("{k} {:.2}", v as f64 / n / 1e6)).collect();
        format!("phase-timing: {} ticks, {} cells, FR {}, {:.2} ms/tick | {}", self.ticks, self.cells, crate::flow::FR, total as f64 / n / 1e6, parts.join(" | "))
    }
}

#[cfg(feature = "phase-timing")]
impl Drop for Sim {
    fn drop(&mut self) { if self.clock.ticks > 0 { eprintln!("{}", self.clock.report()) } }
}

#[cfg(feature = "phase-timing")]
macro_rules! timed { ($s:expr, $k:expr, $e:expr) => {{ let t0 = now_ns(); let r = $e; $s.clock.ns[$k] += now_ns().saturating_sub(t0); r }} }

/// Where `phase-timing` reads the wall clock, when set: a function giving
/// nanoseconds from any fixed start. A web page sets it (to
/// `performance.now()`), since `std::time::Instant` isn't there on
/// wasm32-unknown-unknown. Unset: `Instant`. Never read by the simulation.
#[cfg(feature = "phase-timing")]
pub static CLOCK: std::sync::OnceLock<fn() -> u128> = std::sync::OnceLock::new();

#[cfg(feature = "phase-timing")]
fn now_ns() -> u128 {
    match CLOCK.get() {
        Some(f) => f(),
        None => {
            static START: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
            START.get_or_init(std::time::Instant::now).elapsed().as_nanos()
        }
    }
}
#[cfg(not(feature = "phase-timing"))]
macro_rules! timed { ($s:expr, $k:expr, $e:expr) => {{ let _ = $k; $e }} }

/// Lists again where fat is (`World::fat_bricks`) and where hides are, if
/// cells were written (only a write puts either anywhere: this tick's
/// commands, a death, a piece landing) or the pool holds other bricks.
/// Nothing to do with neither in the table.
fn find_flesh(w: &mut World, listed: &mut Option<(u64, u64, usize)>, hides: &mut Vec<[usize; 3]>) {
    if w.subs.iter().all(|s| s.vapour_burn[0] == 0 && !s.hide.present()) { return }
    let pool = { use std::hash::{Hash, Hasher}; let mut h = rustc_hash::FxHasher::default(); w.index.keys.hash(&mut h); h.finish() };
    let now = Some((w.writes, pool, w.subs.len()));
    if *listed != now { *listed = now; (w.fat_bricks, *hides) = crate::hide::fat_and_hides(w) }
}

/// Dries the hides found, once every [`crate::hide::EVERY`] ticks: `fine`
/// says which cells are at 10 cm.
fn dry_hides(w: &mut World, books: &mut Books, listed: &mut Option<(u64, u64, usize)>, hides: &[[usize; 3]], fine: &dyn Fn([usize; 3]) -> bool) {
    if hides.is_empty() || !crate::hide::due(w.tick) { return }
    let was = w.writes;
    crate::hide::dry_all(w, books, hides, fine);
    // It moves no flesh: the lists still hold.
    if let Some(l) = listed.as_mut() { if l.0 == was { l.0 = w.writes } }
}

impl Sim {
    pub fn new(world: World, sky: Sky) -> Sim {
        let flow = Flow::new(&world);
        let books = Books::open(&world);
        let light = Light::new(world.cells.len());
        #[allow(unused_mut)]
        let mut sim = Sim { world, flow, books, light, loaded_stranded: false, sky, queue: Vec::new(), refused: Vec::new(), advect_steps: crate::flow::ADVECT_STEPS, diffuse_hook: None, advect_hook: None, react_hook: None, level_hook: None, flow_hook: None, tick_hook: None, radiate_hook: None, outside_light: Vec::new(), outside_light_tick: 0, outside_walked: Default::default(), tick_all_hook: None, cells_hook: None, bodies: Bodies::new(), structure_every: 10, radiation: Radiation::default(), flames: None, poured: None, #[cfg(feature = "phase-timing")] clock: PhaseClock::default(), levels: None, cpu_phase: None, lights: Vec::new(), window_boxes: Vec::new(), writes_seen: 0, edited: false, fat_listed: None, hides: Vec::new(), stand_ins: Vec::new(), ext: Default::default(), snow: None };
        // Experiment: two-resolution wind, when the run asks for it.
        #[cfg(feature = "wind-two-res")]
        if let Some(r) = crate::wind2::requested() { crate::wind2::install(&mut sim, r) }
        sim.writes_seen = sim.world.writes;
        sim
    }

    /// Puts `cell` at (x, y, z), an edit between ticks (the caller books
    /// what it adds or takes away, as with `World::set`). Solid matter is
    /// refused where a piece lies, falling or asleep, or any of its colliders
    /// reaches into the cell (`Bodies::reaches`): two solids in one
    /// place is impossible matter. Nothing is written then.
    pub fn place(&mut self, x: usize, y: usize, z: usize, cell: crate::cell::Cell) -> Result<(), Refused> {
        let solid = cell.substance != crate::substance::NONE && cell.solid_mass().0 > 0;
        if solid && !self.bodies.pieces.is_empty() && (self.bodies.occupied(&self.world).contains(&[x, y, z]) || self.bodies.reaches([x, y, z])) { return Err(Refused::PieceThere) }
        // Solid matter put or taken away changes Rapier's ground: it is
        // built again before the next step moves a piece.
        let was = { let c = self.world.get(x, y, z); c.substance != crate::substance::NONE && c.solid_mass().0 > 0 };
        self.world.set(x, y, z, cell);
        if solid || was { self.bodies.dirty = true }
        Ok(())
    }

    pub fn schedule(&mut self, s: Scheduled) {
        assert!(s.tick >= self.world.tick, "command for a tick already simulated");
        self.queue.push(s);
        self.queue.sort_by_key(|s| (s.tick, s.peer, s.seq));
    }

    /// Brings the world and the light up to date when a `cells_hook` keeps
    /// them elsewhere between ticks (no-op otherwise): call it before
    /// reading or editing the world, or the hash, between ticks.
    pub fn sync(&mut self) {
        if let Some(h) = self.cells_hook.as_mut() { h(&mut self.world, &mut self.light, Need::All) }
    }

    /// Runs the world on two levels from now on, with the bricks in
    /// `coarse` (by brick index) held at 40 cm (see [`crate::levels`]).
    /// Bricks don't sleep while there are levels (the coarse level is
    /// where quiet regions save their cost).
    pub fn enable_levels(&mut self, p: crate::levels::Params, coarse: &[bool]) {
        assert!(self.cpu_phase.is_none(), "a CPU phase doesn't run with levels yet");
        assert!(self.diffuse_hook.is_none() && self.advect_hook.is_none() && self.react_hook.is_none() && self.flow_hook.is_none() && self.tick_hook.is_none() && self.radiate_hook.is_none() && self.tick_all_hook.is_none() && self.cells_hook.is_none(), "levels run on the CPU's own phases");
        self.world.sleep.enabled = false;
        self.world.wake_all();
        for b in 0..coarse.len() { if coarse[b] { self.world.unfill_brick(b) } }
        let mut lv = Box::new(crate::levels::Levels::new(&self.world, p, coarse));
        if lv.p.sparse {
            lv.sparsify(&mut self.world);
            lv.update_window(&self.world, &mut self.flow, &mut self.light, &mut self.lights, self.bodies.in_flight());
        }
        self.world.levelled = true;
        self.levels = Some(lv);
    }

    /// Turns on the levels of a generated world (`world.gen`, a sparse pool
    /// with no brick resident yet): see `levels`, "Generated world". `fine`
    /// are the bricks refined at the start; the books open here.
    pub fn enable_levels_gen(&mut self, p: crate::levels::Params, fine: &[[i32; 3]]) {
        assert!(self.cpu_phase.is_none(), "a CPU phase doesn't run with levels yet");
        self.world.sleep.enabled = false;
        let mut lv = Box::new(crate::levels::Levels::new_gen(&self.world, p));
        if !fine.is_empty() { lv.refine_keys(&mut self.world, &mut self.books, fine) }
        lv.update_window(&self.world, &mut self.flow, &mut self.light, &mut self.lights, self.bodies.in_flight());
        self.world.levelled = true;
        self.levels = Some(lv);
        self.books = Books { start: self.totals(), ..Books::default() };
    }

    pub fn step(&mut self) {
        self.step_tick();
    }

    /// Whether cells changed from outside since the last tick (see
    /// [`Sim::writes_seen`]): the steady light is then traced afresh.
    pub fn steady_stale(&self) -> bool { self.world.writes != self.writes_seen }

    /// Count the cells written since the last tick as the world's own
    /// change, not an edit: the steady light isn't traced afresh for them
    /// (it follows within `rad::STEADY_EVERY` ticks, as for anything the
    /// physics changes). For a scripted stand-in for physics written between
    /// ticks, e.g. a test burning a post away cell by cell as a fire would.
    pub fn writes_are_physics(&mut self) { self.writes_seen = self.world.writes }

    fn step_tick(&mut self) {
        // This tick's daylight, for living leaves' stomata in the reaction.
        self.world.daylight_w_m2 = rad::daylight_w_m2(&self.sky);
        if self.levels.is_some() { self.step_levels(); return }
        timed!(self, 6, self.step_before_diffuse());
        if let Some(h) = self.tick_all_hook.as_mut() {
            assert!(self.flames.is_none(), "tick_all_hook doesn't record flames");
            // Sleeping pieces stand in the grid for its radiation (bug 88).
            let held = core::mem::take(&mut self.stand_ins);
            self.world.radiate_as = held.iter().map(|o| (o.i, self.bodies.pieces[o.piece].cells[o.cell].1)).collect();
            // Their bricks wake for it as on the CPU's own phases (`Bodies::occupy`).
            self.world.wake_for_radiation(held.iter().map(|o| o.i));
            timed!(self, 0, h(&mut self.world, &mut self.flow, self.advect_steps, &self.sky, &mut self.light));
            self.bodies.vacate_elsewhere(&mut self.world, held);
            self.step_after_radiate();
            #[cfg(feature = "phase-timing")]
            { self.clock.ticks += 1; self.clock.cells = self.world.cells.len() }
            return;
        }
        if let Some(h) = self.tick_hook.as_mut() {
            timed!(self, 0, h(&mut self.world, &mut self.flow, self.advect_steps));
            self.step_after_react();
            #[cfg(feature = "phase-timing")]
            { self.clock.ticks += 1; self.clock.cells = self.world.cells.len() }
            return;
        }
        let w = &mut self.world;
        timed!(self, 0, match self.diffuse_hook.as_mut() {
            Some(hook) => hook(w, &self.flow),
            None => diffuse(w, &self.flow),
        });
        self.step_after_diffuse();
        #[cfg(feature = "phase-timing")]
        { self.clock.ticks += 1; self.clock.cells = self.world.cells.len() }
    }

    /// The first part of `step`, up to the diffusion phase (this tick's
    /// commands). With
    /// `step_after_diffuse` this lets a caller that cannot block (a web page
    /// waiting for its peers' bricks) drive the diffusion phase itself, e.g.
    /// with `transport::diffuse_part` and `apply_parts`. `step` is exactly
    /// before + diffuse + after.
    pub fn step_before_diffuse(&mut self) {
        // Written between ticks (a player's or a plant's edit)?
        self.edited = self.world.writes != self.writes_seen;
        let w = &mut self.world;
        w.daylight_w_m2 = rad::daylight_w_m2(&self.sky);
        for t in w.tallies.iter_mut() { *t = Default::default() }
        // Commands for this tick, in a fixed order.
        let now = w.tick;
        let (due, later): (Vec<_>, Vec<_>) = self.queue.drain(..).partition(|s| s.tick == now);
        let due = admit(due, w.subs.len(), &mut self.refused);
        self.queue = later;
        // Which bricks sleep through this tick (see `sleep`): none while a
        // hook replaces a phase that writes cells.
        let allowed = self.diffuse_hook.is_none() && self.advect_hook.is_none() && self.react_hook.is_none() && self.tick_hook.is_none() && self.radiate_hook.is_none() && self.tick_all_hook.is_none();
        w.sleep_begin(allowed);
        // The cells the commands change, brought up to date first.
        if let Some(h) = self.cells_hook.as_mut() {
            let mut bricks: Vec<usize> = due.iter().filter_map(|s| {
                let (x, y, z) = s.command.at();
                let (x, y, z) = (x as usize, y as usize, z as usize);
                (x < w.nx && y < w.ny && z < w.nz).then(|| w.idx(x, y, z) / crate::world::BRICK_CELLS)
            }).collect();
            bricks.sort_unstable();
            bricks.dedup();
            if !bricks.is_empty() { h(w, &mut self.light, Need::Bricks(&bricks)) }
        }
        // A command that puts matter in a cell is an edit too (heat or gas
        // let in leaves what the cell is made of, and so its light, alone).
        if due.iter().any(|s| matches!(s.command, Command::Put { .. })) { self.edited = true }
        if let Some(p) = self.poured.as_mut() { p.clear() }
        for s in due { let was = water_at(w, &s.command); apply(w, &mut self.books, &mut self.bodies, s.command); note_poured(w, &mut self.poured, &s.command, was) }
        // Bodies' loads this tick: their bricks wake (see `World::body_loads`).
        w.begin_body_loads(None);
        // Whatever the commands (or edits since the last tick) touched wakes.
        w.sleep_after_commands();
        find_flesh(w, &mut self.fat_listed, &mut self.hides);
        if !self.hides.is_empty() && crate::hide::due(w.tick) {
            if let Some(h) = self.cells_hook.as_mut() {
                // The bricks they lie in and those beside, up to date first
                // (as they are already, just after the structure check).
                let mut bricks: Vec<usize> = Vec::new();
                for at in &self.hides {
                    let b = w.idx(at[0], at[1], at[2]) / crate::world::BRICK_CELLS;
                    if bricks.last() != Some(&b) { bricks.push(b) }
                }
                for b in bricks.clone() { for k in crate::world::FACE_STEPS { let n = w.index.neighbours[b][k]; if n != crate::world::NO_SLOT { bricks.push(n as usize) } } }
                bricks.sort_unstable();
                bricks.dedup();
                h(w, &mut self.light, Need::Bricks(&bricks));
            }
            dry_hides(w, &mut self.books, &mut self.fat_listed, &self.hides, &|_| true);
            w.sleep_after_commands();
        }
        // Cells changed from outside the tick: trace the steady light afresh.
        if self.edited { self.light.steady = None; for l in self.lights.iter_mut() { l.steady = None } }
        // The sleeping pieces' cells that stand in the grid for this tick's
        // radiation, once its commands are in (every way of running a tick
        // comes through here: whole, in parts, or elsewhere).
        self.stand_ins = self.bodies.occupants(&self.world);
    }

    /// The rest of `step`, after the diffusion phase.
    pub fn step_after_diffuse(&mut self) {
        let w = &mut self.world;
        // Heat crosses faces (diffusion) before the air moves: a flame's
        // heat, released into its gas at the end of the last tick, reaches
        // the fuel beside it before the plume carries that gas away.
        timed!(self, 1, match self.flow_hook.as_mut() {
            Some(h) => h(w, &mut self.flow),
            None => self.flow.step(w),
        });
        // As few carrying sub-steps as the flow allows this tick (CFL).
        timed!(self, 2, match self.advect_hook.as_mut() {
            Some(h) => { let steps = advect_steps(w, &self.flow, self.advect_steps); h(w, &self.flow, steps) }
            None => {
                // (The cells' face velocities gathered once, for the sub-step count and the carrying.)
                let cv = crate::transport::CellVelocity::new(w, &self.flow);
                let steps = crate::transport::advect_steps_cv(w, &cv, self.advect_steps);
                crate::transport::advect_cv(w, &cv, steps)
            }
        });
        timed!(self, 3, match self.react_hook.as_mut() {
            Some(h) => h(w, &self.flow),
            None => chem::react_in(w, &self.flow),
        });
        self.step_after_react();
    }

    /// The rest of a tick after the reaction: radiation, structure and bodies, the books.
    fn step_after_react(&mut self) {
        let w = &mut self.world;
        if let Some(f) = self.flames.as_mut() {
            f.resize(w.cells.len(), 0);
            for (o, c) in f.iter_mut().zip(&w.cells) { *o = c.flame.0 }
        }
        w.sleep_before_radiation();
        // Sleeping pieces stand in the grid while light is traced (bug 88).
        if !self.stand_ins.is_empty() { rad::fix_horizon(w, &mut self.light) }
        let held = self.bodies.occupy(w, core::mem::take(&mut self.stand_ins));
        timed!(self, 4, match self.radiate_hook.as_mut() {
            Some(h) => h(w, &self.sky, &mut self.light),
            None => rad::radiate_by(self.radiation, w, &self.sky, &mut self.light),
        });
        self.bodies.vacate(w, held);
        self.step_after_radiate();
    }

    /// The rest of a tick after radiation: structure and bodies, the books.
    fn step_after_radiate(&mut self) {
        let w = &mut self.world;
        timed!(self, 5, {
            // What holds things up; whatever came loose starts to fall.
            if w.tick % self.structure_every == 0 {
                if let Some(h) = self.cells_hook.as_mut() { h(w, &mut self.light, Need::Cells) }
                self.bodies.forget_changed(w);
                let bodies = &self.bodies;
                let resting = bodies.sleeping_cells();
                let report = structure::settle_full(w, None, None, Some(&|c: &[[usize; 3]]| bodies.is_settled(c)), Some(&|q: [usize; 3]| resting.contains(&q)));
                { let u: std::collections::BTreeSet<[usize; 3]> = report.unheld.iter().copied().collect(); if u != self.bodies.unheld { self.bodies.unheld = u; self.bodies.dirty = true } }
                if !report.broke.is_empty() { let at: Vec<[usize; 3]> = report.broke.iter().map(|b| b.0).collect(); self.bodies.bonds_broke(w.tick, &at) }
                self.bodies.propped += report.propped as u64;
                self.bodies.record_only += report.record_only as u64;
                // (The running limits: past them, the rest at the next checks.)
                let loose = crate::levels::admit_falling(report.loose, self.bodies.cells_in_flight(), &crate::levels::LIMITS);
                let mut tally = Default::default();
                self.bodies.detach_batch(w, &loose, &mut tally);
                self.books.record(&tally);
            }
            // Pieces in flight read the cells; sleeping ones exchange heat and gas with them.
            if !self.bodies.pieces.is_empty() { if let Some(h) = self.cells_hook.as_mut() { h(w, &mut self.light, Need::Cells) } }
            self.bodies.step(w, &mut self.books);
            if let Some(f) = self.cpu_phase.as_mut() {
                if let Some(h) = self.cells_hook.as_mut() { h(w, &mut self.light, Need::Cells) }
                if f(w, &mut self.books) { self.bodies.dirty = true }
            }
        });
        // The bodies' loads are spent (the caller writes them each tick).
        w.clear_held_flames();
        w.end_body_loads();
        for t in &w.tallies { self.books.record(t) }
        // Which bricks may sleep through the next tick.
        let flow = &self.flow;
        timed!(self, 6, w.sleep_end(|lo, hi| flow.still_in(lo, hi)));
        w.tick += 1;
        // The tick's own writes are done: later ones are edits from outside.
        self.writes_seen = w.writes;
    }

    /// One tick on two levels: the same phases in the same order, with the
    /// coarse level's step around every fourth (see [`crate::levels`]).
    fn step_levels(&mut self) {
        let windows_changed = self.levels_before_diffuse();
        let mut lv = self.levels.take().expect("levels");
        let w = &mut self.world;
        let whole = timed!(self, 0, self.level_hook.as_mut().is_some_and(|h| h.whole(&mut lv, w, &mut self.flow, windows_changed, self.advect_steps)));
        let reacted = if whole { self.levels = Some(lv); true } else {
            let flowed = timed!(self, 0, match self.level_hook.as_mut() {
                Some(h) => h.diffuse_and_flow(&mut lv, w, &mut self.flow),
                None => {
                    // A window's box let go with its block kept lends it (the largest).
                    let lent = self.window_boxes.iter_mut().flatten().map(|b| b.lent()).max_by_key(|r| r.len()).unwrap_or(&mut []);
                    lv.diffuse_in(w, &self.flow, lent);
                    false
                }
            });
            self.levels = Some(lv);
            self.levels_after_diffuse(windows_changed, flowed);
            let mut lv = self.levels.take().expect("levels");
            let w = &mut self.world;
            let reacted = timed!(self, 2, {
                match self.level_hook.as_mut() {
                    Some(h) => { let steps = advect_steps(w, &self.flow, self.advect_steps); h.advect_and_react(&mut lv, w, &self.flow, steps) }
                    None => {
                        let cv = crate::transport::CellVelocity::new(w, &self.flow);
                        let steps = crate::transport::advect_steps_cv(w, &cv, self.advect_steps);
                        lv.advect_cv(w, &cv, steps);
                        false
                    }
                }
            });
            self.levels = Some(lv);
            reacted
        };
        self.levels_after_advect(reacted);
        let mut hook = self.level_hook.take();
        let lit = timed!(self, 4, match hook.as_mut() {
            Some(h) => { let (lv, w, sky, mut windows) = self.window_lights(); !windows.is_empty() && h.light(lv, w, sky, &mut windows) }
            None => false,
        });
        self.level_hook = hook;
        self.levels_after_light(lit);
    }

    /// The first part of a tick on two levels, up to the diffusion phase:
    /// the coarse step's start, the windows and this tick's commands. With
    /// `levels_after_diffuse`, `levels_after_advect` and `levels_after_light`
    /// a caller that cannot block (a web page waiting for its graphics card)
    /// drives the levels' diffusion and carrying
    /// ([`crate::levels::Levels::diffuse`], [`crate::levels::Levels::advect`])
    /// and the windows' light ([`Sim::window_lights`]) itself: a tick is
    /// exactly this, diffusion, `levels_after_diffuse`, carrying,
    /// `levels_after_advect`, the light, `levels_after_light`.
    /// Returns whether the windows changed, for `levels_after_diffuse`.
    pub fn levels_before_diffuse(&mut self) -> bool {
        // This tick's daylight, for living leaves' stomata in the reaction.
        self.world.daylight_w_m2 = rad::daylight_w_m2(&self.sky);
        assert!(self.cpu_phase.is_none(), "a CPU phase doesn't run with levels yet");
        self.edited = self.world.writes != self.writes_seen;
        let mut lv = self.levels.take().expect("levels");
        let w = &mut self.world;
        let sparse = lv.p.sparse;
        let mut windows_changed = false;
        timed!(self, 6, {
            lv.begin_tick(w, &mut self.flow);
            if sparse { windows_changed = lv.update_window(w, &mut self.flow, &mut self.light, &mut self.lights, self.bodies.in_flight()); }
        });
        for t in w.tallies.iter_mut() { *t = Default::default() }
        let now = w.tick;
        let (due, later): (Vec<_>, Vec<_>) = self.queue.drain(..).partition(|s| s.tick == now);
        let due = admit(due, w.subs.len(), &mut self.refused);
        self.queue = later;
        w.sleep_begin(false);
        if due.iter().any(|s| matches!(s.command, Command::Put { .. })) { self.edited = true }
        if let Some(p) = self.poured.as_mut() { p.clear() }
        for s in due { if !lv.command(w, &mut self.books, s.command) { let was = water_at(w, &s.command); apply(w, &mut self.books, &mut self.bodies, s.command); note_poured(w, &mut self.poured, &s.command, was) } }
        // Bodies' loads: only on refined cells (the levels refine no brick for one).
        { let l: &crate::levels::Levels = &lv; let b = crate::world::B; w.begin_body_loads(Some(&|p: [usize; 3]| l.is_coarse_key([(p[0] / b) as i32, (p[1] / b) as i32, (p[2] / b) as i32]))); }
        w.sleep_after_commands();
        find_flesh(w, &mut self.fat_listed, &mut self.hides);
        { let l: &crate::levels::Levels = &lv; let b = crate::world::B; dry_hides(w, &mut self.books, &mut self.fat_listed, &self.hides, &|p: [usize; 3]| !l.is_coarse_key([(p[0] / b) as i32, (p[1] / b) as i32, (p[2] / b) as i32])); }
        // Cells changed from outside the tick: trace the steady light afresh.
        if self.edited { self.light.steady = None; for l in self.lights.iter_mut() { l.steady = None } }
        self.stand_ins = self.bodies.occupants(w);
        self.levels = Some(lv);
        windows_changed
    }

    /// A tick on two levels after the diffusion phase, up to carrying: the
    /// flow (see [`Sim::levels_before_diffuse`]). `flowed`: whether the
    /// caller has done it ([`Sim::flow_levels`]) as well.
    pub fn levels_after_diffuse(&mut self, windows_changed: bool, flowed: bool) {
        let mut lv = self.levels.take().expect("levels");
        let w = &mut self.world;
        timed!(self, 1, if !flowed { Sim::flow_levels(&lv, w, &mut self.flow) });
        if windows_changed { lv.window_fluxes_again(w, &self.flow) }
        self.levels = Some(lv);
    }

    /// The flow's step under the levels: every window's of a sparse pool, or the whole box's.
    pub fn flow_levels(lv: &crate::levels::Levels, w: &World, flow: &mut Flow) {
        let b = crate::world::B;
        let held = |x: usize, y: usize, z: usize| lv.is_coarse_key([(x / b) as i32, (y / b) as i32, (z / b) as i32]);
        if lv.p.sparse { flow.step_windows(w, |x, y, z| lv.window_cell(w, x, y, z), held) } else { flow.step_levels(w, |x, y, z| *w.get(x, y, z), held) }
    }

    /// A tick on two levels after carrying, up to the light: the reaction and
    /// the windows' boxes (see [`Sim::levels_before_diffuse`]). `reacted`:
    /// whether the caller has done the reaction ([`chem::react_in`]) as well.
    pub fn levels_after_advect(&mut self, reacted: bool) {
        let mut lv = self.levels.take().expect("levels");
        let w = &mut self.world;
        let sparse = lv.p.sparse;
        if !reacted { timed!(self, 3, chem::react_in(w, &self.flow)) }
        if let Some(f) = self.flames.as_mut() {
            f.resize(w.cells.len(), 0);
            for (o, c) in f.iter_mut().zip(&w.cells) { *o = c.flame.0 }
        }
        if sparse {
            // Radiation and structure run over each window (see `levels`).
            self.window_boxes.resize_with(lv.windows.len(), || None);
            // The field method reads every cell of a box: its windows hold every brick.
            if self.radiation != rad::Radiation::Packets { lv.dense_windows = true }
            for (i, c) in self.window_boxes.iter_mut().enumerate() { lv.refresh_window(w, i, c) }
            // Their own light leaving by a side or the floor goes on to the
            // valley's ground, and the land beyond their sides is the valley's.
            let lights = core::iter::once(&mut self.light).chain(&mut self.lights);
            for ((light, window), b) in lights.zip(&lv.windows).zip(&self.window_boxes) {
                light.hand_back = Some(Vec::new());
                rad::window_horizon(w, window[0], &b.as_ref().expect("made just now").world, light);
            }
        }
        self.levels = Some(lv);
    }

    /// The levels, the world, the sky and the windows whose light is to be
    /// worked out, between `levels_after_advect` and `levels_after_light`, for a caller
    /// that does it itself. (None by the field method, without windows, or
    /// while sleeping pieces' cells stand in the windows' grids for it: the
    /// sim's own.)
    pub fn window_lights(&mut self) -> (&crate::levels::Levels, &World, &Sky, Vec<WindowLight<'_>>) {
        let lv = self.levels.as_deref().expect("levels");
        let windows = if self.radiation == rad::Radiation::Packets && lv.p.sparse && self.stand_ins.is_empty() { &lv.windows[..] } else { &[] };
        let lights = core::iter::once(&mut self.light).chain(&mut self.lights);
        let out = windows.iter().zip(&mut self.window_boxes).zip(lights).map(|((&window, b), light)| WindowLight { window, world: &mut b.as_mut().expect("made after carrying").world, light }).collect();
        (lv, &self.world, &self.sky, out)
    }

    /// The rest of a tick on two levels, after the light (see
    /// [`Sim::levels_before_diffuse`]). `lit`: whether the caller has done
    /// the windows' light ([`rad::radiate_by`] in each of
    /// [`Sim::window_lights`]).
    pub fn levels_after_light(&mut self, lit: bool) {
        let mut lv = self.levels.take().expect("levels");
        let w = &mut self.world;
        let sparse = lv.p.sparse;
        if sparse {
            let mut wws = core::mem::take(&mut self.window_boxes);
            // Sleeping pieces' cells stand in the windows' grids while light
            // is traced (bug 88): each in the first window whose box holds it.
            let mut stand_ins: Vec<Option<crate::bodies::Occupied>> = core::mem::take(&mut self.stand_ins).into_iter().map(Some).collect();
            let mut settled = Vec::new();
            timed!(self, 4, for (i, wb) in wws.iter_mut().enumerate().filter(|_| !lit) {
                let o = lv.windows[i][0].map(|v| v as usize * crate::world::B);
                let ww = &mut wb.as_mut().unwrap().world;
                let (mut mine, mut at) = (Vec::new(), Vec::new());
                for s in stand_ins.iter_mut() {
                    let Some(oc) = s.as_ref() else { continue };
                    let g = oc.at;
                    if (0..3).any(|a| g[a] < o[a]) || !ww.inside((g[0] - o[0]) as i64, (g[1] - o[1]) as i64, (g[2] - o[2]) as i64) { continue }
                    let Some(j) = ww.try_idx(g[0] - o[0], g[1] - o[1], g[2] - o[2]) else { continue };
                    at.push((j, self.bodies.pieces[oc.piece].cells[oc.cell].1));
                    mine.push(s.take().unwrap());
                }
                ww.radiate_as = at;
                // A window's box has no next-cell buffer: radiation settles
                // it in place (`rad::settle`), so the windows hold no second
                // copy of their cells.
                let light = if i == 0 { &mut self.light } else { &mut self.lights[i - 1] };
                let ww = &mut wb.as_mut().unwrap().world;
                let mode = self.radiation;
                rad::with_stand_ins(ww, |ww| rad::radiate_by(mode, ww, &self.sky, light));
                settled.extend(mine.into_iter().zip(core::mem::take(&mut ww.radiate_as).into_iter().map(|(_, c)| c)));
            });
            self.bodies.take_settled(settled);
            timed!(self, 5, {
                // Structure over the windows; what comes loose falls in the
                // world itself (in the box's own coordinates, so the windows
                // may move while pieces fall).
                self.bodies.forget_changed(w);
                let mut loose = Vec::new();
                let (mut unheld, mut propped, mut record_only, mut checked, mut broke_at) = (std::collections::BTreeSet::new(), 0u64, 0u64, false, Vec::<[usize; 3]>::new());
                for (i, wb) in wws.iter_mut().enumerate() {
                    let wb = wb.as_mut().unwrap();
                    let ww = &mut wb.world;
                    if ww.tick % self.structure_every == 0 {
                        let o = lv.windows[i][0].map(|v| v as usize * crate::world::B);
                        let fixed = |x: usize, y: usize, z: usize| lv.is_coarse_key([(x / crate::world::B + o[0] / crate::world::B) as i32, (y / crate::world::B + o[1] / crate::world::B) as i32, (z / crate::world::B + o[2] / crate::world::B) as i32]);
                        // Bulk at the window's bottom is held only if it stands
                        // on bonded ground down to the bottom of the world.
                        let wr: &World = w;
                        let lvr: &crate::levels::Levels = &lv;
                        let floor = |x: usize, y: usize| lvr.floor_below(wr, x + o[0], y + o[1], o[2], None);
                        let floor: Option<&dyn Fn(usize, usize) -> bool> = if o[2] == 0 { None } else { Some(&floor) };
                        let bodies = &self.bodies;
                        let settled = |c: &[[usize; 3]]| { let g: Vec<[usize; 3]> = c.iter().map(|p| [p[0] + o[0], p[1] + o[1], p[2] + o[2]]).collect(); bodies.is_settled(&g) };
                        let resting: std::collections::BTreeSet<[usize; 3]> = bodies.sleeping_cells().into_iter().filter_map(|p| (p[0] >= o[0] && p[1] >= o[1] && p[2] >= o[2]).then(|| [p[0] - o[0], p[1] - o[1], p[2] - o[2]])).collect();
                        // The bodies' loads on the window's cells, in its coordinates.
                        let (wn, wl) = ([ww.nx, ww.ny, ww.nz], &w.body_loads);
                        ww.body_loads = wl.iter().filter(|(p, _)| (0..3).all(|a| p[a] >= o[a] && p[a] < o[a] + wn[a])).map(|(p, f)| ([p[0] - o[0], p[1] - o[1], p[2] - o[2]], *f)).collect();
                        let report = structure::settle_full(ww, Some(&fixed), floor, Some(&settled), Some(&|q: [usize; 3]| resting.contains(&q)));
                        ww.body_loads.clear();
                        unheld.extend(report.unheld.iter().map(|p| [p[0] + o[0], p[1] + o[1], p[2] + o[2]]));
                        broke_at.extend(report.broke.iter().map(|b| [b.0[0] + o[0], b.0[1] + o[1], b.0[2] + o[2]]));
                        propped += report.propped as u64;
                        record_only += report.record_only as u64;
                        checked = true;
                        loose.extend(report.loose.into_iter().map(|piece| piece.into_iter().map(|p| [p[0] + o[0], p[1] + o[1], p[2] + o[2]]).collect::<Vec<_>>()));
                    }
                    for t in &ww.tallies { self.books.record(t) }
                    lv.window_back(w, wb, i, &if i == 0 { &self.light } else { &self.lights[i - 1] }.implicit);
                    // (Written again in full at the next tick's refresh: not
                    // held under the rest of this step and the next one's.)
                    if w.bricks() > lv.limits.release_window_above { wb.release(lv.window_lend) }
                }
                self.window_boxes = wws;
                // The windows' own light that left them by a side or the
                // floor, walked on through the valley to the ground it
                // reaches, every window's in one list (so the order the
                // windows ran in doesn't matter); what is absorbed is booked
                // back from the light gone out.
                let mut hbs: Vec<rad::HandBack> = Vec::new();
                let mut infrared = 0;
                for i in 0..lv.windows.len() {
                    let light = if i == 0 { &mut self.light } else { &mut self.lights[i - 1] };
                    infrared += core::mem::take(&mut light.ir_out_sides);
                    let o = lv.windows[i][0].map(|v| v as i64 * crate::world::B as i64 * rad::ONE_Q16);
                    hbs.extend(light.hand_back.take().unwrap_or_default().into_iter().map(|mut h| { for a in 0..3 { h.pos[a] += o[a] } h }));
                }
                self.outside_light.clear();
                self.outside_light_tick = w.tick;
                self.outside_walked = rad::WalkedOut { infrared, ..Default::default() };
                if !hbs.is_empty() {
                    hbs.sort_unstable_by_key(|h| (h.stream, h.pos, h.dir, h.energy, h.band, h.bounces, h.kelvin));
                    let (absorbed, walked, seen) = lv.walk_hand_backs(w, &hbs);
                    self.books.record(&crate::world::Tally { radiation_out: -absorbed, ..Default::default() });
                    self.outside_walked = rad::WalkedOut { infrared, ..walked };
                    self.outside_light = seen;
                }
                if !broke_at.is_empty() { self.bodies.bonds_broke(w.tick, &broke_at) }
                if checked {
                    if unheld != self.bodies.unheld { self.bodies.unheld = unheld; self.bodies.dirty = true }
                    self.bodies.propped += propped;
                    self.bodies.record_only += record_only;
                }
                // A loose piece holding cells of coarse bricks waits until
                // those bricks are refined (at the next coarse step's end).
                let b = crate::world::B;
                let coarse_of = |p: &[usize; 3]| [(p[0] / b) as i32, (p[1] / b) as i32, (p[2] / b) as i32];
                let (wait, loose): (Vec<_>, Vec<_>) = loose.into_iter().partition(|piece| piece.iter().any(|p| lv.is_coarse_key(coarse_of(p))));
                let soon: Vec<[i32; 3]> = wait.iter().flatten().map(coarse_of).filter(|&k| lv.is_coarse_key(k)).collect();
                lv.refine_soon.extend(soon);
                lv.deferred += wait.len() as u64;
                // (The running limits: past them, the rest at the next checks.)
                let loose = crate::levels::admit_falling(loose, self.bodies.cells_in_flight(), &lv.limits);
                let mut tally = Default::default();
                self.bodies.detach_batch(w, &loose, &mut tally);
                self.books.record(&tally);
                let air = lv.note_air(w, self.bodies.cells().map(|(p, _, _)| crate::bodies::Bodies::cell_of(p)));
                self.bodies.step(w, &mut self.books);
                lv.take_written_air(w, air);
                // Where pieces are, and below them, stays (or becomes) refined.
                lv.hold = self.bodies.cells().map(|(p, _, _)| crate::bodies::Bodies::cell_of(p)).collect();
            });
        } else {
        // Radiation runs over every brick, a coarse brick's ghosts as cells.
        timed!(self, 4, {
            w.any_skip = false;
            if !self.stand_ins.is_empty() { rad::fix_horizon(w, &mut self.light) }
            let held = self.bodies.occupy(w, core::mem::take(&mut self.stand_ins));
            rad::radiate_by(self.radiation, w, &self.sky, &mut self.light);
            self.bodies.vacate(w, held);
            lv.after_radiation(w)
        });
        timed!(self, 5, {
            if w.tick % self.structure_every == 0 {
                self.bodies.forget_changed(w);
                let bodies = &self.bodies;
                let resting = bodies.sleeping_cells();
                let report = structure::settle_full(w, None, None, Some(&|c: &[[usize; 3]]| bodies.is_settled(c)), Some(&|q: [usize; 3]| resting.contains(&q)));
                { let u: std::collections::BTreeSet<[usize; 3]> = report.unheld.iter().copied().collect(); if u != self.bodies.unheld { self.bodies.unheld = u; self.bodies.dirty = true } }
                if !report.broke.is_empty() { let at: Vec<[usize; 3]> = report.broke.iter().map(|b| b.0).collect(); self.bodies.bonds_broke(w.tick, &at) }
                self.bodies.propped += report.propped as u64;
                self.bodies.record_only += report.record_only as u64;
                // A loose piece holding cells of coarse bricks waits until
                // those bricks are refined, as on the windows' path: lifted
                // out of a coarse brick's cells, it left the brick's kept
                // solids holding it still, and once refined the brick gave it
                // back, so it was in the world twice (WO31 bug 59).
                let b = crate::world::B;
                let coarse_of = |p: &[usize; 3]| [(p[0] / b) as i32, (p[1] / b) as i32, (p[2] / b) as i32];
                let (wait, loose): (Vec<_>, Vec<_>) = report.loose.into_iter().partition(|piece| piece.iter().any(|p| lv.is_coarse_key(coarse_of(p))));
                let soon: Vec<[i32; 3]> = wait.iter().flatten().map(coarse_of).filter(|&k| lv.is_coarse_key(k)).collect();
                lv.refine_soon.extend(soon);
                lv.deferred += wait.len() as u64;
                // (The running limits: past them, the rest at the next checks.)
                let loose = crate::levels::admit_falling(loose, self.bodies.cells_in_flight(), &lv.limits);
                let mut tally = Default::default();
                self.bodies.detach_batch(w, &loose, &mut tally);
                self.books.record(&tally);
            }
            // A sleeping piece in a coarse brick doesn't exchange with it
            // until the brick is refined (`hold`, at the coarse step's end).
            let b = crate::world::B;
            self.bodies.no_exchange = self.bodies.sleeping_cells().into_iter().filter(|q| lv.is_coarse_key([(q[0] / b) as i32, (q[1] / b) as i32, (q[2] / b) as i32])).collect();
            let air = lv.note_air(w, self.bodies.cells().map(|(p, _, _)| crate::bodies::Bodies::cell_of(p)));
            self.bodies.step(w, &mut self.books);
            lv.take_written_air(w, air);
            // Where sleeping pieces are, and below them, stays (or becomes)
            // refined: they exchange heat and gas with their cells. (Pieces
            // in flight touch no cells; landing, they write their cells
            // whole, coarse brick or not.)
            lv.hold = self.bodies.sleeping_cells().into_iter().collect();
        });
        }
        // The bodies' loads are spent (the caller writes them each tick).
        w.clear_held_flames();
        w.end_body_loads();
        for t in &w.tallies { self.books.record(t) }
        timed!(self, 6, lv.end_tick(w, &mut self.books));
        w.sleep_end(|_, _| false);
        w.tick += 1;
        // The tick's own writes are done: later ones are edits from outside.
        self.writes_seen = w.writes;
        self.levels = Some(lv);
        #[cfg(feature = "phase-timing")]
        { self.clock.ticks += 1; self.clock.cells = self.world.cells.len() }
    }

    /// Runs `f` with every cell's solid open to change, coarse bricks'
    /// included, then writes the coarse ones back
    /// ([`crate::levels::Levels::write_kept`]). Between ticks only. For
    /// slow processes (rot) that go on in ground nobody is near. `f` must
    /// leave gases alone in coarse bricks (their air is the coarse level's:
    /// checked) and book what it changes itself. Without levels it just runs `f`.
    pub fn edit_kept<T>(&mut self, f: impl FnOnce(&mut World, &mut Books) -> T) -> T {
        if self.levels.is_none() { return f(&mut self.world, &mut self.books) }
        assert!(self.world.kept_edits.is_none(), "edit_kept inside edit_kept");
        let coarse = self.levels.as_ref().expect("levels").coarse_slots(&self.world);
        self.world.kept_edits = Some(Box::new(crate::world::KeptEdits { coarse, ..Default::default() }));
        let out = f(&mut self.world, &mut self.books);
        let e = self.world.kept_edits.take().expect("still collecting");
        if e.away.is_empty() && e.ghosts.is_empty() { return out }
        // A window's copy of a brick that changed is out of date.
        if self.levels.as_mut().expect("levels").write_kept(&mut self.world, &mut self.books, *e) { self.window_boxes.clear() }
        out
    }

    /// Every store, in the grid and riding falling pieces.
    pub fn totals(&self) -> Totals {
        let mut t = Totals::of(&self.world);
        if let Some(l) = self.levels.as_deref() { l.adjust_totals(&self.world, &mut t) }
        for (_, _, c) in self.bodies.cells() { t.add(c, &self.world.subs) }
        t.bodies += self.bodies.kinetic() as i128;
        if let Some(s) = &self.snow { s.add_to(&mut t) }
        t
    }
    pub fn energy_gap(&self) -> i128 { self.books.energy_gap(&self.totals()) }
    pub fn mass_gap(&self) -> i128 { self.books.mass_gap(&self.totals()) }

    /// The first store anywhere in the simulation holding an impossible
    /// amount (a negative mass or energy, or pores over-full): a grid cell
    /// ([`World::first_impossible`]), an uncovered coarse cell
    /// (`Levels::first_impossible`), or a cell of a piece falling or asleep
    /// (`Bodies::first_impossible_in`), or lying snow (`Snow::first_impossible`);
    /// or heat in the gas store of a cell or
    /// coarse cell with no gas ([`Sim::first_stranded`]), unless
    /// the save the world was loaded from held some. None if there is none.
    pub fn first_impossible(&self) -> Option<Impossible> {
        if let Some((x, y, z)) = self.world.first_impossible() { return Some(Impossible::Cell { at: [x, y, z], cell: *self.world.get(x, y, z) }) }
        if let Some(c) = self.levels.as_ref().and_then(|l| l.first_impossible()) { return Some(Impossible::Coarse(c)) }
        if let Some((id, offset, cell)) = self.bodies.first_impossible_in(&self.world) { return Some(Impossible::Piece { id, offset, cell }) }
        if let Some(p) = self.snow.as_ref().and_then(|s| s.first_impossible()) { return Some(Impossible::Snow(p)) }
        if self.loaded_stranded { None } else { self.first_stranded() }
    }

    /// The first grid cell or uncovered coarse cell whose gas store holds
    /// heat with no gas to hold it ([`crate::world::stranded`]). (A coarse
    /// brick's cells' gas is only a view of the coarse level's.)
    pub fn first_stranded(&self) -> Option<Impossible> {
        let lv = self.levels.as_deref();
        if let Some((cell, heat)) = lv.and_then(|l| l.first_stranded()) { return Some(Impossible::StrandedCoarse { cell, heat }) }
        let (w, b) = (&self.world, crate::world::BRICK_CELLS);
        (0..w.bricks()).filter(|&s| lv.is_none_or(|l| !l.is_coarse_key(w.index.keys[s]))).find_map(|s| {
            let l = w.cells[s * b..(s + 1) * b].iter().position(crate::world::stranded)?;
            let (o, p) = (w.brick_origin(s), World::local_xyz(l));
            Some(Impossible::StrandedHeat { at: [o.0 + p.0, o.1 + p.1, o.2 + p.2], cell: w.cells[s * b + l] })
        })
    }
    pub fn hash(&self) -> u64 {
        let mut h = crate::rng::Hasher::new(self.world.hash());
        for v in &self.flow.vel { for a in v { h.u64(*a as u64) } }
        for v in &self.flow.pressure { h.u64(*v as u64) }
        // A sparse pool's other windows' flows.
        if let Some(e) = self.flow.edge.as_ref() { for o in &e.others { for v in &o.vel { for a in v { h.u64(*a as u64) } } for v in &o.pressure { h.u64(*v as u64) } } }
        // The wind while it eases toward a new one (#36b); a box in its own
        // wind hashes as before.
        if let Some(n) = self.flow.wind_now.filter(|&n| n != self.flow.wind_mean) { for v in n { h.u64(v as u64) } }
        for (pos, rot, c) in self.bodies.cells() {
            for v in pos.iter().chain(rot.iter()) { h.u64(v.to_bits() as u64) }
            h.cell(c);
        }
        // Sleeping pieces' maps (none: the hash as it always was).
        for p in self.bodies.pieces.iter() { if let Some(a) = p.asleep.as_ref() { h.u64(p.heat_blocked as u64); h.u64(p.id); h.u64(p.tips as u64); h.u64(p.gravity_work as u64); h.u64(p.start_z.to_bits() as u64); for q in &a.map { for v in q { h.u64(*v as u64) } } for (q, sub, m) in &a.support { for v in q { h.u64(*v as u64) } h.u64(*sub as u64); h.u64(*m as u64) } h.u64(a.leans.len() as u64); for l in &a.leans { h.u64(*l) } } }
        // Cells the structure check found nothing holds (none: the hash as
        // it always was).
        if !self.bodies.unheld.is_empty() { h.u64(self.bodies.unheld.len() as u64) }
        for q in &self.bodies.unheld { for v in q { h.u64(*v as u64) } }
        // Matter new in cells pieces lie in (none: the hash as it always
        // was).
        let new = self.bodies.new_matter(&self.world);
        if !new.is_empty() { h.u64(0x4e45_5731); h.u64(new.len() as u64) }
        for q in &new { for v in q { h.u64(*v as u64) } }
        // Settled pieces (none: the hash as it always was).
        for rest in &self.bodies.settled {
            h.u64(rest.around);
            for p in &rest.cells { for v in p { h.u64(*v as u64) } }
            // Where it lay as a body (`bodies::RestPose`).
            if let Some(rp) = &rest.rest { for b in rp.pose { h.u64(b as u64) } for (q, o) in &rp.map { for v in q { h.u64(*v as u64) } for v in o { h.u64(*v as u64) } } }
        }
        // The steady sources' light is state too: each part is deposited
        // again on the ticks until it is next traced.
        for light in core::iter::once(&self.light).chain(self.lights.iter()) {
        if let Some(st) = light.steady.as_deref().filter(|_| !self.steady_stale()) {
            for (k, part) in st.parts.iter().enumerate() {
                h.u64(st.traced[k]);
                for (i, d) in part.iter() {
                    if d[0] == 0 && d[1] == 0 { continue }
                    h.u64(i as u64);
                    h.u64(d[0] as u64);
                    h.u64(d[1] as u64);
                }
                for &(a, b) in &part.edge { h.u64(a as u64); h.u64(b as u64) }
            }
        }
        }
        // The coarse level, while any brick is on it (a world with none
        // keeps the hash it always had).
        if let Some(l) = self.levels.as_deref() { if l.any_coarse() { h.u64(l.hash()) } }
        // Lying snow (none: the hash as it always was).
        if let Some(s) = &self.snow { h.u64(0x534e_4f31); s.hash_into(&mut h) }
        // The extension slot, opaque here: each entry's tag, length and
        // bytes (in 8-byte little-endian words, the last zero-padded). An
        // empty slot keeps the hash as it always was. Keep this last: any
        // term added to the hash goes above it, so a hash with ext entries
        // is the hash without them followed by the entries.
        for (tag, bytes) in &self.ext {
            h.u64(*tag as u64);
            h.u64(bytes.len() as u64);
            for c in bytes.chunks(8) { let mut a = [0u8; 8]; a[..c.len()].copy_from_slice(c); h.u64(u64::from_le_bytes(a)) }
        }
        h.finish()
    }
}

/// Matter put in below 0 °C comes frozen, at `t`: there is no liquid water there.
fn frozen_at(mut c: crate::cell::Cell, t: Temperature, subs: &[crate::substance::Substance]) -> crate::cell::Cell {
    if t < crate::chem::MELT && c.water.0 > 0 {
        (c.ice, c.water) = (c.water, Mass(0));
        c.set_temperature(t, subs);
    }
    c
}

/// The water, liquid and frozen, in the cell a pour goes to (0 for any other command, and
/// outside the box).
fn water_at(w: &World, c: &Command) -> i64 {
    let Command::Put { x, y, z, fill: Fill::Water { .. }, .. } = *c else { return 0 };
    let (x, y, z) = (x as usize, y as usize, z as usize);
    if x < w.nx && y < w.ny && z < w.nz { { let c = w.get(x, y, z); c.water.0 + c.ice.0 } } else { 0 }
}

/// Adds what a pour brought to the `poured` probe, if it is on.
fn note_poured(w: &World, poured: &mut Option<Vec<([usize; 3], i64)>>, c: &Command, was: i64) {
    let Some(p) = poured.as_mut() else { return };
    let gained = water_at(w, c) - was;
    if gained > 0 { let (x, y, z) = c.at(); p.push(([x as usize, y as usize, z as usize], gained)) }
}

fn apply(w: &mut World, books: &mut Books, bodies: &mut Bodies, c: Command) {
    match c {
        Command::Heat { x, y, z, energy } => {
            let (x, y, z) = (x as usize, y as usize, z as usize);
            if x < w.nx && y < w.ny && z < w.nz {
                let subs = w.subs.clone();
                let c = w.get_mut(x, y, z);
                // A held flame is a pilot for this tick's reaction in the cell
                // it touches (bug 94), even when it can give no more heat.
                if energy.0 > 0 { c.held_flame = true }
                let energy = held_flame(c, &subs, energy);
                *c.surface_store(&subs) += energy;
                books.commands += energy.0 as i128;
                if c.held_flame { w.held_flames.push((x, y, z)) }
            }
        }
        Command::Gas { x, y, z, mass } => {
            let (x, y, z) = (x as usize, y as usize, z as usize);
            if x < w.nx && y < w.ny && z < w.nz && mass.0 > 0 {
                let subs = w.subs.clone();
                let c = w.get_mut(x, y, z);
                if c.gas_volume_ml(&subs) > 0 {
                    let fuel = crate::substance::Gas::Fuel as usize;
                    use crate::substance::{GAS_CHEMICAL, GAS_SPECIFIC_HEAT};
                    let heat = (mass * GAS_SPECIFIC_HEAT[fuel]) * c.gas_temperature();
                    c.gas[fuel] += mass;
                    c.energy += heat;
                    books.commands += (heat + mass * GAS_CHEMICAL[fuel]).0 as i128;
                    books.commands_mass += mass.0 as i128;
                }
            }
        }
        Command::Put { x, y, z, fill, t } => {
            let (x, y, z) = (x as usize, y as usize, z as usize);
            if x >= w.nx || y >= w.ny || z >= w.nz { return }
            let subs = w.subs.clone();
            let old = *w.get(x, y, z);
            let new = match fill {
                Fill::Air => crate::cell::Cell::air(t, &subs),
                Fill::Solid { substance, moisture, bonds } => {
                    if substance == crate::substance::NONE || substance as usize >= subs.len() { return }
                    // Put in hotter than water's critical point, it comes dry: past it there is no
                    // liquid at any pressure. (Stone put in at 900 °C came with its damp, which all
                    // turned to steam in its first tick, 530 g a litre: bug 10. Below it, water may
                    // be sealed in, as in a pressure cooker.) What air blows through seals none in,
                    // and is dry above boiling. (Moss put in at 300 °C had 20 g of steam to a litre
                    // of open air beside it a tick later.)
                    let limit = if subs[substance as usize].permeable { crate::chem::BOIL } else { crate::tables::CRITICAL };
                    let moisture = if t > limit { 0 } else { moisture };
                    let mut c = frozen_at(crate::cell::Cell::solid_of(substance, 1000, moisture as i64, t, &subs), t, &subs);
                    c.bonds = bonds & (crate::cell::BOND_X | crate::cell::BOND_Y | crate::cell::BOND_Z);
                    c
                }
                Fill::Water { um } => {
                    if old.substance != crate::substance::NONE && old.solid_mass().0 > 0 { return }
                    let full = crate::substance::CELL_MM * 1_000;
                    let had = div_i128((old.water.0 + old.ice.0) as i128 * full as i128, crate::substance::WATER_PER_CELL.0 as i128) as i64;
                    let add = (um as i64).min(full - had).max(0);
                    let cold = t < crate::chem::MELT;
                    if old.ice.0 > 0 || cold && old.water.0 > 0 {
                        // Onto ice, or cold onto water: what is there keeps its heat, and what is
                        // poured brings its own (as ice, below 0 °C). Their heat together says how
                        // much is ice. (All of it used to come to `t`, as a puddle still does under
                        // a pour that isn't freezing: 900 g of ice at −10 °C melted in a tick, and
                        // one drop at −10 °C froze a pool.)
                        let mut c = crate::cell::Cell::puddle_um(had + add, t, &subs);
                        let poured = Mass(add * crate::substance::FACE_MM2);
                        let (ice, water) = if cold { (poured, Mass(0)) } else { (Mass(0), poured) };
                        (c.ice, c.water) = (old.ice + ice, old.water + water);
                        let heat = (old.solid_energy + old.skin + (ice * crate::substance::ICE_SPECIFIC_HEAT) * t + (water * crate::substance::WATER_SPECIFIC_HEAT) * t).0;
                        let (cs, ct) = (c.skin_capacity(&subs).0.max(0), c.solid_capacity(&subs).0.max(1));
                        c.skin = Energy((heat as i128 * cs as i128 / ct as i128) as i64);
                        c.solid_energy = Energy(heat - c.skin.0);
                        crate::chem::freeze_and_melt(&mut c, &subs);
                        c
                    } else {
                        frozen_at(crate::cell::Cell::puddle_um(had + add, t, &subs), t, &subs)
                    }
                }
            };
            let solid = new.substance != crate::substance::NONE && new.solid_mass().0 > 0;
            if solid && !bodies.pieces.is_empty() && (bodies.occupied(w).contains(&[x, y, z]) || bodies.reaches([x, y, z])) { return }
            let was = old.substance != crate::substance::NONE && old.solid_mass().0 > 0;
            let (mut before, mut after) = (Totals::default(), Totals::default());
            before.add(&old, &subs);
            after.add(&new, &subs);
            books.commands += after.energy() - before.energy();
            books.commands_mass += after.mass() - before.mass();
            w.set(x, y, z, new);
            if solid || was { bodies.dirty = true }
        }
    }
}

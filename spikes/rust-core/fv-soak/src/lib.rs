//! WO31: soak and fuzz the whole engine with everything on.
//!
//! A [`Scenario`] is a scene plus a list of [`Action`]s, the same calls the
//! browser sandbox makes (`fv_wasm::sandbox::Sandbox`): ticks, planting,
//! heat, boxes of matter, wind, rot and growth skips, people. [`generate`]
//! draws one from a seed, biased toward box edges and corners and toward
//! mixed step timings. [`run`] plays it and checks the invariants after
//! every tick and every action ([`check`]). [`shrink`] cuts a failing
//! scenario down to a minimal one. Scenarios print and parse as plain
//! text ([`Scenario::to_text`], [`Scenario::parse`]), so a repro is a file.
//!
//! Design note: fractured-valley-store research/soak-2026-12-22/design.md.

pub mod speed;

use fv_core::units::Temperature;
use fv_wasm::sandbox::Sandbox;
use std::fmt::Write as _;

pub mod loads;
pub mod meta;

/// Physical bounds every cell must stay within (see the design note for
/// sources). Temperatures in mK.
pub mod bounds {
    /// −100 °C: below the coldest air ever measured on Earth (−89.2 °C,
    /// Vostok, 1983); nothing in the valley refrigerates.
    pub const T_MIN_MK: i64 = 173_150;
    /// One tick may take 10 s of CPU time, no more (lead, 27 Dec: from the landing
    /// that fixes bug 79). A check that the game doesn't freeze, not a measure of
    /// speed: ticks are due every 50 ms. The dearest of 1,956 scenes took 3.0 s; a
    /// big piece lying flat on another can still take 30 s, which is bug 91.
    /// The time of all the process's threads together. The soak decides on its
    /// pass with one thread, so it means the same on every host.
    pub const TICK_CPU_MS: u64 = 10_000;
    /// A tick over this is no failure, but the soak says so: a slide shows long
    /// before it is a freeze (lead, 27 Dec; the dearest of 271 scenes was 2.4 s).
    pub const TICK_SLOW_MS: u64 = 3_000;
    /// 3 000 K: above the adiabatic flame temperature of wood or any
    /// hydrocarbon burning in air (~2 000–2 300 K), the hottest a valley
    /// fire can make anything.
    pub const T_MAX_MK: i64 = 3_000_000;
    /// 10 kg of solid a litre, for a cell of whatever size: denser than iron
    /// (7.87 kg/L); the valley's densest matter is rock (~2.7–3 kg/L).
    pub const SOLID_MAX_UG: i64 = 10_000_000 * fv_core::substance::CELL_VOLUME_ML;
    /// Liquid water: 273.15 K (it freezes) to 647.1 K (water's critical
    /// point: above it there is no liquid at any pressure; IAPWS-95). Lead's
    /// ruling R3, 22 Dec. Below it by more than [`ICE_MARGIN_MK`], in a
    /// store (core or surface layer) that holds water, it is reported as its
    /// own kind (`water_unfrozen`); ice in a store that far above it, as
    /// `ice_unmelted`.
    pub const WATER_MIN_MK: i64 = 273_150;
    pub const WATER_MAX_MK: i64 = 647_100;
    /// How far a store with water in it may be past 0 °C, mK: freezing holds
    /// each store at 0 °C while the latent heat is paid
    /// (`chem::freeze_and_melt`, one step a tick), and the rest of a tick
    /// (heat between cells, light) moves it after that step: a frosted
    /// grass blade in the afternoon sun was 0.096 °C a tick after it, so
    /// 0.05 K was too tight. (Ice beside a fire: `fv_core::world::PHASE_HOT` too.)
    pub const ICE_MARGIN_MK: i64 = 500;
    /// 10 °C: a drop below freezing in air warmer than this isn't frost (bug
    /// 71). Even bone dry, air at 10 °C can only just chill water to 0 °C.
    pub const WARM_MK: i64 = 283_150;
    /// Gas density: 10 kg/m³ (10 µg per ml), ~8× air at sea level. CO2,
    /// the densest gas here, is 1.98 kg/m³ at 0 °C and 1 atm; the valley is
    /// open to the air, so nothing compresses gas far above that.
    pub const GAS_MAX_UG_PER_ML: i64 = 10_000;
    /// How deep a sleeping piece may be in the ground or another piece, µm:
    /// the engine's own bound (#54; lead, 13 Dec).
    pub const SLEEP_MAX_UM: u64 = fv_core::bodies::SLEEP_MAX_UM;
    /// Steam in a solid's pores may reach real saturation, as in a pressure
    /// cooker, with liquid water there or just after the last has boiled
    /// (lead's rulings, 24 Dec), and a little over, for the engine's
    /// rounding: 3 %. Once dry it may only vent ([`super::Steam`]).
    pub const STEAM_MARGIN: f64 = 1.03;
    /// Saturated steam's density at `c` °C, µg per ml. Wagner & Pruß's
    /// equation for the steam tables (J. Phys. Chem. Ref. Data 22, 783, 1993;
    /// IAPWS SR1-86(1992)), not the engine's own formula: 0.598 kg/m³ at
    /// 100 °C, 7.86 at 200, 46.2 at 300. Zero below 0 °C and above water's
    /// critical point, where there is no liquid to be sealed in with.
    pub fn saturated_steam_ug_per_ml(c: f64) -> f64 {
        const N: [(f64, f64); 6] = [(-2.031_502_40, 2.0), (-2.683_029_40, 4.0), (-5.386_264_92, 8.0), (-17.299_160_5, 18.0), (-44.758_658_1, 37.0), (-63.920_106_3, 71.0)];
        let below = 1.0 - (c + 273.15) / 647.096;
        if c < 0.0 || below < 0.0 { return 0.0 }
        322_000.0 * N.iter().map(|(n, e)| n * below.powf(e / 6.0)).sum::<f64>().exp()
    }
    /// Open air this close to its background's temperature (mK) must hold
    /// its background's mass to within 10 % (`air_drift`).
    pub const DRIFT_NEAR_MK: i64 = 5_000;
    /// Half of normal air (1.2 g/l): below it a cell has lost air, not just cooled.
    pub const THIN_UG_PER_ML: i64 = 600;
    /// Open air: at least 0.05 kg/m³ (50 mg a litre). The lightest gas a
    /// fire can make here, steam at 3 000 K and 1 atm, is 0.073; air that
    /// hot is 0.12. The valley is open to the sky, so anything thinner is
    /// air gone missing, not air blown aside.
    pub const OPEN_AIR_MIN_UG_PER_ML: i64 = 50;
}

// ---------------------------------------------------------------- rng

/// SplitMix64: tiny, seedable, the same on every machine.
#[derive(Clone)]
pub struct Rng(u64);
impl Rng {
    pub fn new(seed: u64) -> Rng { Rng(seed ^ 0x5eed_50a6_0000_0031) }
    pub fn u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }
    /// Uniform in lo..=hi.
    pub fn range(&mut self, lo: i64, hi: i64) -> i64 { lo + (self.u64() % ((hi - lo + 1) as u64)) as i64 }
    pub fn chance(&mut self, per_mille: u64) -> bool { self.u64() % 1000 < per_mille }
    pub fn pick<T: Copy>(&mut self, xs: &[T]) -> T { xs[(self.u64() % xs.len() as u64) as usize] }
}

// ---------------------------------------------------------------- scenario

/// A coordinate along one axis, counted from the low or the high edge, so
/// shrinking the box keeps a corner a corner.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pos { pub hi: bool, pub off: u16 }
impl Pos {
    pub fn at(self, n: usize) -> i32 {
        let off = (self.off as usize).min(n - 1);
        (if self.hi { n - 1 - off } else { off }) as i32
    }
    fn text(self) -> String { format!("{}{}", if self.hi { "hi" } else { "lo" }, self.off) }
    fn parse(s: &str) -> Option<Pos> {
        let (hi, rest) = if let Some(r) = s.strip_prefix("hi") { (true, r) } else { (false, s.strip_prefix("lo")?) };
        Some(Pos { hi, off: rest.parse().ok()? })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scene {
    /// `Sandbox::new("ground", nx, ny, nz, seed)`: stone, soil, grass.
    Ground { nx: u16, ny: u16, nz: u16, seed: u32 },
    /// `Sandbox::new("campfire", n, n, nz, seed)`: a lit campfire.
    Campfire { n: u16, nz: u16, seed: u32 },
    /// `Sandbox::generated(metres, seed)`: the generated valley (no plants
    /// or rot there yet; the sandbox refuses them).
    Valley { metres: u16, seed: u32 },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fill { Solid(u8), Water(u32), Air }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    /// Run this many ticks (50 ms each), checking after every one.
    Step(u32),
    /// `plant(x, y, _, species)`.
    Plant { x: Pos, y: Pos, species: u8 },
    /// `heat(x, y, ground + dz, joules)` every tick for `ticks` ticks: a
    /// flame held to a cell, as the sandbox's ignite tool does (500 J a tick).
    Heat { x: Pos, y: Pos, dz: i8, joules: i32, ticks: u16 },
    /// `put_box` from (x, y, ground + dz), `size` cells each way.
    Put { x: Pos, y: Pos, dz: i8, size: [u8; 3], fill: Fill, temp_c: i16 },
    /// `set_wind` (mm/s).
    Wind(i32, i32),
    /// `advance_rot(seconds)`.
    Rot(u64),
    /// `grow_days(days)`.
    Grow(u32),
    /// `place_body` on the ground at (x, y).
    Body { x: Pos, y: Pos },
    /// `walk_to` (the person placed last).
    Walk { x: Pos, y: Pos, run: bool },
    /// `need <counter> > 0`: the scene must show this at least once (read
    /// after every tick), or the run fails as `scene_gone`. A repro states
    /// with it what its scene must still do to show its problem, so that a
    /// change elsewhere that stops the scene happening (the fire no longer
    /// moving on, the seedling no longer lit) fails it the same day instead
    /// of leaving it passing hollow. Changes nothing in the world.
    Need(Counter),
}

/// What a scene can be asked to show with `need` (see [`Action::Need`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Counter { Snaps, Slept, HeatSnaps, HeatSnapFailed, HeatSnapTries, Pieces, Asleep, Lit, Burning }

/// Each counter's name in a scenario file.
pub const COUNTERS: [(&str, Counter); 9] = [
    ("bodies.snaps", Counter::Snaps), ("bodies.slept", Counter::Slept), ("bodies.heat_snaps", Counter::HeatSnaps),
    ("bodies.heat_snap_failed", Counter::HeatSnapFailed), ("bodies.heat_snap_tries", Counter::HeatSnapTries), ("bodies.pieces", Counter::Pieces), ("bodies.asleep", Counter::Asleep), ("lit", Counter::Lit), ("burning", Counter::Burning),
];

impl Counter {
    pub fn name(self) -> &'static str { COUNTERS.iter().find(|c| c.1 == self).unwrap().0 }
    /// Its value now: the bodies' run statistics, the loose pieces, the cells lit or burning.
    pub fn read(self, s: &Sandbox) -> u64 {
        let sim = s.sim();
        let b = &sim.bodies;
        match self {
            Counter::Snaps => b.snaps,
            Counter::Slept => b.slept,
            Counter::HeatSnaps => b.heat_snaps,
            Counter::HeatSnapFailed => b.heat_snap_failed,
            // Hot pieces squared into the grid, or tried to be and found no room.
            Counter::HeatSnapTries => b.heat_snaps + b.heat_snap_failed,
            Counter::Pieces => b.pieces.len() as u64,
            Counter::Asleep => b.pieces.iter().filter(|p| p.asleep.is_some()).count() as u64,
            Counter::Lit => sim.world.cells.iter().filter(|c| c.lit).count() as u64,
            // A flame last tick, or a front working through fine fuel. (Not
            // `Cell::flame`: radiation sends that out the same tick, so it
            // is always 0 between ticks.)
            Counter::Burning => sim.world.cells.iter().filter(|c| c.lit || c.front > 0).count() as u64,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Scenario { pub scene: Scene, pub actions: Vec<Action> }

pub const SPECIES: [&str; 4] = ["oak", "birch", "spruce", "hazel"];
/// Substance ids a box can be filled with: 1..SUBSTANCES (0 is air).
pub const SUBSTANCES: i64 = 11;

impl Action {
    /// Its line in a scenario file.
    pub fn text(&self) -> String {
        match *self {
            Action::Step(n) => format!("step {n}"),
            Action::Plant { x, y, species } => format!("plant {} {} {}", x.text(), y.text(), SPECIES[species as usize % SPECIES.len()]),
            Action::Heat { x, y, dz, joules, ticks } => format!("heat {} {} {dz} {joules} {ticks}", x.text(), y.text()),
            Action::Put { x, y, dz, size, fill, temp_c } => {
                    let f = match fill { Fill::Solid(k) => format!("solid:{k}"), Fill::Water(um) => format!("water:{um}"), Fill::Air => "air".into() };
                    format!("put {} {} {dz} {}x{}x{} {f} {temp_c}", x.text(), y.text(), size[0], size[1], size[2])
                }
            Action::Wind(x, y) => format!("wind {x} {y}"),
            Action::Rot(secs) => format!("rot {secs}"),
            Action::Grow(d) => format!("grow {d}"),
            Action::Body { x, y } => format!("body {} {}", x.text(), y.text()),
            Action::Walk { x, y, run } => format!("walk {} {} {}", x.text(), y.text(), if run { "run" } else { "walk" }),
            Action::Need(c) => format!("need {} > 0", c.name()),
        }
    }
}

impl Scenario {
    pub fn to_text(&self) -> String {
        let mut s = String::from("fv-soak 1\n");
        match self.scene {
            Scene::Ground { nx, ny, nz, seed } => writeln!(s, "scene ground {nx} {ny} {nz} {seed}"),
            Scene::Campfire { n, nz, seed } => writeln!(s, "scene campfire {n} {nz} {seed}"),
            Scene::Valley { metres, seed } => writeln!(s, "scene valley {metres} {seed}"),
        }.unwrap();
        for a in &self.actions { writeln!(s, "{}", a.text()).unwrap() }
        s
    }

    pub fn parse(text: &str) -> Result<Scenario, String> {
        let mut scene = None;
        let mut actions = Vec::new();
        for (ln, line) in text.lines().enumerate() {
            let line = line.split('#').next().unwrap().trim();
            if line.is_empty() || line.starts_with("fv-soak") { continue }
            let w: Vec<&str> = line.split_whitespace().collect();
            let bad = || format!("line {}: {line}", ln + 1);
            let n = |i: usize| -> Result<i64, String> { w.get(i).and_then(|v| v.parse().ok()).ok_or_else(bad) };
            let p = |i: usize| -> Result<Pos, String> { w.get(i).and_then(|v| Pos::parse(v)).ok_or_else(bad) };
            match w[0] {
                "scene" => scene = Some(match *w.get(1).ok_or_else(bad)? {
                    "ground" => Scene::Ground { nx: n(2)? as u16, ny: n(3)? as u16, nz: n(4)? as u16, seed: n(5)? as u32 },
                    "campfire" => Scene::Campfire { n: n(2)? as u16, nz: n(3)? as u16, seed: n(4)? as u32 },
                    "valley" => Scene::Valley { metres: n(2)? as u16, seed: n(3)? as u32 },
                    _ => return Err(bad()),
                }),
                "step" => actions.push(Action::Step(n(1)? as u32)),
                "plant" => actions.push(Action::Plant { x: p(1)?, y: p(2)?, species: SPECIES.iter().position(|s| Some(s) == w.get(3)).ok_or_else(bad)? as u8 }),
                "heat" => actions.push(Action::Heat { x: p(1)?, y: p(2)?, dz: n(3)? as i8, joules: n(4)? as i32, ticks: n(5)? as u16 }),
                "put" => {
                    let size: Vec<u8> = w.get(4).ok_or_else(bad)?.split('x').filter_map(|v| v.parse().ok()).collect();
                    if size.len() != 3 { return Err(bad()) }
                    let f = *w.get(5).ok_or_else(bad)?;
                    let fill = if f == "air" { Fill::Air } else if let Some(k) = f.strip_prefix("solid:") { Fill::Solid(k.parse().map_err(|_| bad())?) } else if let Some(um) = f.strip_prefix("water:") { Fill::Water(um.parse().map_err(|_| bad())?) } else { return Err(bad()) };
                    actions.push(Action::Put { x: p(1)?, y: p(2)?, dz: n(3)? as i8, size: [size[0], size[1], size[2]], fill, temp_c: n(6)? as i16 })
                }
                "wind" => actions.push(Action::Wind(n(1)? as i32, n(2)? as i32)),
                "rot" => actions.push(Action::Rot(n(1)? as u64)),
                "grow" => actions.push(Action::Grow(n(1)? as u32)),
                "body" => actions.push(Action::Body { x: p(1)?, y: p(2)? }),
                "walk" => actions.push(Action::Walk { x: p(1)?, y: p(2)?, run: w.get(3) == Some(&"run") }),
                "need" => {
                    if w.get(2..) != Some(&[">", "0"][..]) { return Err(bad()) }
                    let c = COUNTERS.iter().find(|c| Some(&c.0) == w.get(1)).ok_or_else(bad)?;
                    actions.push(Action::Need(c.1))
                }
                _ => return Err(bad()),
            }
        }
        Ok(Scenario { scene: scene.ok_or("no scene line")?, actions })
    }

    /// Ticks the scenario steps in all (skips not counted).
    pub fn ticks(&self) -> u64 { self.actions.iter().map(|a| match a { Action::Step(n) => *n as u64, Action::Heat { ticks, .. } => *ticks as u64, _ => 0 }).sum() }
}

// ---------------------------------------------------------------- generator

/// Knobs for [`generate`]: how big and how long.
#[derive(Clone, Copy, Debug)]
pub struct Profile { pub max_side: u16, pub actions: (i64, i64), pub max_ticks: u64, pub valley_per_mille: u64,
    /// Trees only 3+ cells from the edges: set while the edge-stem bug
    /// (repros/2026-12-22-edge-stem-impossible-after-plant) is open, so it
    /// doesn't hide everything else. The checks are unchanged.
    pub interior_plants: bool,
    /// Mostly fires, water, months of rot and growth: what fire leaves, then rots.
    pub fire_then_rot: bool,
    /// Nothing but a lit campfire, rot and growth round it: no valley, nothing
    /// put down, few other flames, so few runs end at another bug.
    pub campfires: bool }
impl Profile {
    /// Seconds per scenario on one core: for CI's few-minute soak.
    pub const SHORT: Profile = Profile { max_side: 24, actions: (6, 20), max_ticks: 120, valley_per_mille: 0, interior_plants: false, fire_then_rot: false, campfires: false };
    /// The default soak.
    pub const SOAK: Profile = Profile { max_side: 32, actions: (10, 40), max_ticks: 600, valley_per_mille: 80, interior_plants: false, fire_then_rot: false, campfires: false };
    /// Fires, then rot (WO22's char, 25 Dec).
    pub const ROT: Profile = Profile { max_side: 24, valley_per_mille: 150, fire_then_rot: true, ..Profile::SOAK };
    /// Soil and rot by a campfire (lead, 25 Dec: WO22's nitrogen fault).
    pub const CAMPFIRE: Profile = Profile { valley_per_mille: 0, campfires: true, ..Profile::ROT };
    /// By the name the command line gives it; the long soak for any other.
    pub fn named(name: Option<&str>) -> Profile { match name { Some("short") => Profile::SHORT, Some("rot") => Profile::ROT, Some("campfire") => Profile::CAMPFIRE, _ => Profile::SOAK } }
    /// Its name for a `gen` line (none for the long soak).
    pub fn name(&self) -> &'static str { if self.campfires { " campfire" } else if self.fire_then_rot { " rot" } else if self.max_side == Profile::SHORT.max_side { " short" } else { "" } }
}

fn pos(r: &mut Rng) -> Pos {
    // 45 % on the edge or one in (corners when both are), the rest anywhere.
    if r.chance(450) { Pos { hi: r.chance(500), off: r.range(0, 1) as u16 } } else { Pos { hi: r.chance(500), off: r.range(2, 40) as u16 } }
}

/// Cells to the metre.
const CELLS_PER_M: u16 = (1_000 / fv_core::substance::CELL_MM) as u16;

/// Cells along x and y (sizes round up to whole 8-cell bricks).
pub fn side_cells(s: Scene) -> (u16, u16) {
    let up = |n: u16| n.div_ceil(8) * 8;
    match s { Scene::Ground { nx, ny, .. } => (up(nx), up(ny)), Scene::Campfire { n, .. } => (up(n), up(n)), Scene::Valley { metres, .. } => (up(metres * CELLS_PER_M), up(metres * CELLS_PER_M)) }
}

/// How many of the long soak's scenarios are a player building ([`generate_build`]).
pub const BUILDS_PER_MILLE: u64 = 80;

/// How many seeds in a thousand drop people (WO24's wounds, 24 Dec).
const FALLS_PER_MILLE: u64 = 50;

/// People fall 1 to 8 m, bleed, and get up or don't. Someone put down in the
/// air lands on the ground at once, so each stands on a stone tower that is
/// then taken away.
fn generate_falls(r: &mut Rng) -> Scenario {
    let side = r.pick(&[16u16, 16, 24]);
    let scene = Scene::Ground { nx: side, ny: side, nz: 96, seed: r.range(1, 1 << 20) as u32 };
    let mut actions = Vec::new();
    if r.chance(300) { actions.push(Action::Grow(r.pick(&[30, 91, 365]))) }
    for _ in 0..r.range(1, 3) {
        let (x, y, high) = (r.range(0, side as i64 - 3) as u16, r.range(0, side as i64 - 3) as u16, r.range(10, 80));
        let at = |off: u16| Pos { hi: false, off };
        // From the box's floor, or it would be a loose block.
        actions.push(Action::Put { x: at(x), y: at(y), dz: -6, size: [3, 3, high as u8 + 6], fill: Fill::Solid(1), temp_c: 15 });
        actions.push(Action::Step(2));
        actions.push(Action::Body { x: at(x + 1), y: at(y + 1) });
        actions.push(Action::Step(r.range(1, 5) as u32));
        // (The ground is now the tower's top.)
        actions.push(Action::Put { x: at(x), y: at(y), dz: 1 - high as i8, size: [3, 3, high as u8], fill: Fill::Air, temp_c: 15 });
        actions.push(Action::Step(r.pick(&[30, 60, 200])));
        if r.chance(400) { actions.push(Action::Walk { x: pos(r), y: pos(r), run: r.chance(300) }) }
    }
    actions.push(Action::Step(r.pick(&[200, 400, 800])));
    Scenario { scene, actions }
}

/// A player building on a sunny afternoon (lead, 23 Dec, after bug 19): slabs,
/// walls and posts laid on the ground of a generated valley with no fire, time
/// for the sun to warm the grass round them, then the wind changes a few times.
fn generate_build(r: &mut Rng) -> Scenario {
    let scene = Scene::Valley { metres: 8, seed: r.range(1, 1 << 20) as u32 };
    let mut actions = Vec::new();
    for _ in 0..r.range(3, 9) {
        let size = match r.range(0, 3) {
            0 | 1 => [r.range(2, 6) as u8, r.range(2, 6) as u8, 1],
            2 => if r.chance(500) { [r.range(3, 6) as u8, 1, r.range(2, 6) as u8] } else { [1, r.range(3, 6) as u8, r.range(2, 6) as u8] },
            _ => [1, 1, r.range(2, 8) as u8],
        };
        // Stone, soil, wood, brick.
        let fill = Fill::Solid(r.pick(&[1, 1, 2, 5, 6]));
        actions.push(Action::Put { x: Pos { hi: false, off: r.range(2, 72) as u16 }, y: Pos { hi: false, off: r.range(2, 72) as u16 }, dz: 0, size, fill, temp_c: r.pick(&[15, 15, 15, 30]) });
        if r.chance(500) { actions.push(Action::Step(r.range(1, 10) as u32)) }
    }
    actions.push(Action::Step(r.pick(&[20, 60, 60, 120])));
    for _ in 0..r.range(1, 3) {
        // Calm to a strong breeze (6 m/s), any direction.
        let top = r.pick(&[1_000, 2_500, 4_000, 6_000]);
        actions.push(Action::Wind(r.range(-top, top) as i32, r.range(-top, top) as i32));
        actions.push(Action::Step(r.range(40, 80) as u32));
    }
    Scenario { scene, actions }
}

/// A random scenario from `seed`.
pub fn generate(seed: u64, prof: Profile) -> Scenario {
    // Its own stream, so the other seeds' scenarios are as they always were.
    let mut b = Rng::new(seed ^ 0xb01d_0000);
    if prof.valley_per_mille > 0 && b.chance(BUILDS_PER_MILLE) { return generate_build(&mut b) }
    let mut b = Rng::new(seed ^ 0xfa11_0000);
    if prof.valley_per_mille > 0 && b.chance(FALLS_PER_MILLE) { return generate_falls(&mut b) }
    let mut r = Rng::new(seed);
    let sides: Vec<u16> = [8u16, 16, 24, 32, 48].into_iter().filter(|&s| s <= prof.max_side).collect();
    let scene = if r.chance(prof.valley_per_mille) {
        Scene::Valley { metres: r.pick(&[8u16, 12, 16]), seed: r.range(1, 1 << 20) as u32 }
    } else if prof.campfires || r.chance(150) && prof.max_side >= 16 {
        Scene::Campfire { n: r.pick(&sides[1..]).max(16), nz: 16, seed: r.range(1, 1 << 20) as u32 }
    } else {
        Scene::Ground { nx: r.pick(&sides), ny: r.pick(&sides), nz: r.pick(&[8u16, 16, 16, 24]), seed: r.range(1, 1 << 20) as u32 }
    };
    let n = r.range(prof.actions.0, prof.actions.1);
    let mut ticks = 0u64;
    let mut actions = Vec::new();
    let mut has_body = false;
    for _ in 0..n {
        let k = if prof.campfires { r.pick(&[0i64, 0, 0, 0, 42, 62, 66, 66, 66, 66, 66, 74, 74, 74, 92]) } else if prof.fire_then_rot { r.pick(&[0i64, 0, 0, 42, 42, 42, 42, 54, 62, 66, 66, 66, 66, 74, 74, 92, 92, 92]) } else { r.range(0, 99) };
        let a = match k {
            0..=29 => {
                // Step timings: single ticks, a second, a few seconds, rarely a minute.
                let t = *[1u32, 1, 2, 3, 5, 20, 20, 60, 200, 1200].get(r.range(0, 9) as usize).unwrap();
                if ticks + t as u64 > prof.max_ticks { Action::Step(1) } else { Action::Step(t) }
            }
            30..=41 if prof.interior_plants => {
                // 3+ cells in from every edge of this box (an 8-cell side: 3 or 4).
                let (sx, sy) = side_cells(scene);
                let mut inner = |n: u16| Pos { hi: r.chance(500), off: r.range(3, (n as i64 / 2).max(3)) as u16 };
                Action::Plant { x: inner(sx), y: inner(sy), species: r.range(0, 3) as u8 }
            }
            30..=41 => Action::Plant { x: pos(&mut r), y: pos(&mut r), species: r.range(0, 3) as u8 },
            // The page's ignite tool holds 500 J a tick to a cell (bench: 400).
            42..=53 => Action::Heat { x: pos(&mut r), y: pos(&mut r), dz: r.range(-1, 2) as i8, joules: r.pick(&[250, 400, 500, 500]), ticks: r.pick(&[1, 5, 20, 60, 200]) },
            54..=61 => Action::Put {
                x: pos(&mut r), y: pos(&mut r), dz: r.range(-2, 3) as i8,
                size: [r.range(1, 4) as u8, r.range(1, 4) as u8, r.range(1, 3) as u8],
                fill: match r.range(0, 5) {
                    0 => Fill::Air,
                    1 => Fill::Water(r.pick(&[1_000, 20_000, 100_000])),
                    // Wood, grass, soil, stone and anything else on the table.
                    _ => Fill::Solid(r.range(1, SUBSTANCES - 1) as u8),
                },
                // ≥ 5 °C until the engine has ice (lead's ruling, 22:28): water put at
                // exactly 0 °C cools a hair below freezing at once.
                temp_c: r.pick(&[5, 5, 15, 15, 40, 90, 300, 900]),
            },
            62..=65 => Action::Wind(r.range(-3_000, 3_000) as i32, r.range(-3_000, 3_000) as i32),
            // Skips: an hour, a day, a week, a season (rot then growth, as
            // the sandbox's button does), a year.
            66..=73 => Action::Rot(r.pick(&[3_600, 86_400, 7 * 86_400, 91 * 86_400, 365 * 86_400])),
            74..=81 => Action::Grow(r.pick(&[1, 7, 30, 91, 91, 365])),
            82..=87 => { has_body = true; Action::Body { x: pos(&mut r), y: pos(&mut r) } }
            88..=91 if has_body => Action::Walk { x: pos(&mut r), y: pos(&mut r), run: r.chance(300) },
            _ => {
                // A season skip exactly as the sandbox's button.
                actions.push(Action::Rot(91 * 86_400));
                Action::Grow(91)
            }
        };
        // Liquid water above 100 °C doesn't exist at 1 atm: water, and every
        // solid the sandbox fills with pore water, go in at 99 °C at most.
        // Only dry rock and metal (stone, iron, ore) are placed hot. (The
        // page itself always places at 15 °C.)
        let a = match a {
            Action::Put { x, y, dz, size, fill, temp_c } if temp_c > 99 && !matches!(fill, Fill::Solid(1 | 8 | 9)) => Action::Put { x, y, dz, size, fill, temp_c: 99 },
            a => a,
        };
        if let Action::Step(t) = a { ticks += t as u64 }
        actions.push(a);
        // Every action is followed by a few ticks, so effects play out.
        if r.chance(600) { let t = r.range(1, 5) as u32; ticks += t as u64; actions.push(Action::Step(t)) }
    }
    Scenario { scene, actions }
}

// ---------------------------------------------------------------- run + checks

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Failure {
    /// Index of the action during or after which the check failed
    /// (`usize::MAX`: at the start).
    pub action: usize,
    pub tick: u64,
    /// Which invariant: energy_gap, mass_gap, impossible, temp_range,
    /// solid_mass, nan_view, nan_living, nan_stats, thread_hash, panic.
    pub kind: String,
    pub detail: String,
}

#[derive(Clone, Copy, Debug)]
pub struct Opts {
    /// Check after every tick (else only after each action).
    pub every_tick: bool,
    /// Check the renderer's and the reports' floats (costlier).
    pub floats: bool,
    /// `fv_core::world::THREADS` for this run (0: all cores).
    pub threads: usize,
    /// Fail on a tick over [`bounds::TICK_CPU_MS`].
    pub timed: bool,
}
impl Default for Opts { fn default() -> Opts { Opts { every_tick: true, floats: true, threads: 0, timed: true } } }

/// What a passing run leaves: the hash after every action, ticks run.
#[derive(Clone, Debug)]
pub struct Outcome { pub hashes: Vec<u64>, pub ticks: u64, pub spills: Spills, pub reloaded: bool,
    /// The deepest a sleeping piece lay in matter new in its cells, µm, and
    /// the most ticks running one lay more than 1 mm in it: what the depth
    /// checks leave out (`Bodies::ground_skip`), shown with no bar (bug 145).
    pub in_new_matter: (u64, u64),
    /// The three dearest ticks, dearest first.
    pub slowest: Vec<SlowTick> }

/// A tick that took long, and what it was doing.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct SlowTick {
    /// CPU time, ms.
    pub ms: u64,
    pub tick: u64,
    /// The scenario's action, the engine's dearest phases (ms by the clock)
    /// and what the world held.
    pub doing: String,
}

/// Keeps the three dearest, dearest first.
pub fn keep_slowest(list: &mut Vec<SlowTick>, new: SlowTick) {
    list.push(new);
    list.sort_by(|a, b| b.cmp(a));
    list.truncate(3);
}

/// The dearest ticks of the run under way or last played, for one that ended in
/// a failure too (known bugs end about half).
static LAST_SLOWEST: std::sync::Mutex<Vec<SlowTick>> = std::sync::Mutex::new(Vec::new());
pub fn last_slowest() -> Vec<SlowTick> { LAST_SLOWEST.lock().map(|l| l.clone()).unwrap_or_default() }

/// Where the engine spent its time so far, by phase, ns (nothing without
/// `phase-timing`).
#[cfg(feature = "phase-timing")]
fn phases(s: &Sandbox) -> Vec<(u128, &'static str)> { s.sim().clock.ns.into_iter().zip(fv_core::sim::PhaseClock::NAMES).collect() }
#[cfg(not(feature = "phase-timing"))]
fn phases(_: &Sandbox) -> Vec<(u128, &'static str)> { Vec::new() }

/// The last tick's work: its dearest phases and the world's size. `before`:
/// [`phases`] as the tick began; `wall_ms`: the tick by the clock.
fn doing(s: &Sandbox, before: &[(u128, &'static str)], wall_ms: f64) -> String {
    let mut parts: Vec<(f64, &str)> = phases(s).iter().zip(before).map(|(a, b)| ((a.0 - b.0) as f64 / 1e6, a.1)).collect();
    // Plants, rot and people's own work.
    if !parts.is_empty() { parts.push(((wall_ms - parts.iter().map(|p| p.0).sum::<f64>()).max(0.0), "outside the engine")) }
    parts.sort_by(|a, b| b.0.total_cmp(&a.0));
    let parts: Vec<String> = parts.iter().take(3).map(|(ms, k)| format!("{k} {ms:.0}")).collect();
    format!("{wall_ms:.0} ms by the clock ({}), {} cells, {} loose pieces", parts.join(", "), s.sim().world.cells.len(), s.sim().bodies.pieces.len())
}

/// This process's CPU time so far, ms, all threads together (Linux; elsewhere
/// nothing). Not the time of day: a host busy with other work can't make a tick
/// look slow. (/proc counts in ticks of 10 ms.)
pub fn cpu_ms() -> Option<u64> {
    let s = std::fs::read_to_string("/proc/self/stat").ok()?;
    let mut f = s.rsplit_once(')')?.1.split_whitespace().skip(11);
    Some((f.next()?.parse::<u64>().ok()? + f.next()?.parse::<u64>().ok()?) * 10)
}

/// One tick, kept in `slowest` if it is among the dearest, and what's wrong if
/// it took far too much CPU time ([`bounds::TICK_CPU_MS`]). `during`: the
/// scenario's action.
fn timed_step(s: &mut Sandbox, slowest: &mut Vec<SlowTick>, during: &str, limited: bool) -> Option<(String, String)> {
    // (No CPU time to be had, so nothing to time: the browser build, say.)
    let Some(from) = cpu_ms() else { s.step(1); return None };
    let (before, t0) = (phases(s), std::time::Instant::now());
    s.step(1);
    let wall = t0.elapsed().as_secs_f64() * 1e3;
    let ms = cpu_ms().map_or(0, |now| now - from);
    // (Its clock reports itself when a world is dropped, if it counted any.)
    #[cfg(feature = "phase-timing")]
    { s.sim_mut().clock.ticks = 0; }
    if slowest.len() < 3 || ms > slowest[2].ms {
        let doing = format!("{during}: {}", doing(s, &before, wall));
        keep_slowest(slowest, SlowTick { ms, tick: s.sim().world.tick, doing });
    }
    let place = if s.sim().levels.is_some() { "valley" } else { "box" };
    (limited && ms > bounds::TICK_CPU_MS).then(|| ("slow_tick".into(), format!("one tick took {} s of CPU time in a {place}, {}", ms / 1000, slowest[0].doing)))
}

fn finite3(v: &[f32; 3]) -> bool { v.iter().all(|x| x.is_finite()) }

/// A word "NaN" or "inf" in Debug or JSON text: a float gone bad.
pub fn bad_float_text(s: &str) -> Option<usize> {
    let b = s.as_bytes();
    for pat in ["NaN", "inf"] {
        let mut from = 0;
        while let Some(i) = s[from..].find(pat) {
            let i = from + i;
            let before = i == 0 || !b[i - 1].is_ascii_alphanumeric() && b[i - 1] != b'_';
            let j = i + pat.len();
            let after = j >= b.len() || !b[j].is_ascii_alphanumeric() && b[j] != b'_';
            if before && after { return Some(i) }
            from = j;
        }
    }
    None
}

/// The temperature (mK) of a store of `c` (its surface layer, where it has
/// one, or its core: a puddle's own) that holds liquid water more than
/// [`bounds::ICE_MARGIN_MK`] below 0 °C, or with `ice` ice that far above
/// it, beyond the at-rest step: one where its share of the water or ice
/// (`chem::freeze_and_melt`'s: the surface layer's by capacity, all of it
/// for the core) is more than its heat past 0 °C would freeze or melt, so
/// that step would have brought it back to 0 °C. (A grass blade's surface
/// layer warming fast melts only its share of the ice a tick, and stays
/// above 0 °C while the rest is the core's.) `hot`: the heat, µJ, a surface
/// layer with ice may hold past 0 °C.
fn past_rest(c: &fv_core::cell::Cell, subs: &[fv_core::substance::Substance], ice: bool, hot: i64) -> Option<i64> {
    use fv_core::{substance::LATENT_HEAT_FUSION, units::{HeatCapacity, Mass}};
    let (cs, ct) = (c.skin_capacity(subs), c.solid_capacity(subs));
    let m = if ice { c.ice } else { c.water };
    // (The surface where most is so: elsewhere it catches up, `fv_core::world::wrong_phase`.)
    let skin = (cs.0 > 0 && m.0 * 2 >= c.water.0 + c.ice.0).then(|| (false, c.surface_temperature(subs), cs, Mass((m.0 as i128 * cs.0 as i128 / ct.0.max(1) as i128) as i64)));
    let core = Some((true, c.solid_temperature(subs), HeatCapacity(ct.0 - cs.0.max(0)), m));
    [skin, core].into_iter().flatten().find_map(|(core, t, cap, held)| {
        let past = if ice { t.0 - bounds::WATER_MIN_MK } else { bounds::WATER_MIN_MK - t.0 };
        // (Liquid in the core: the step would have frozen all of it, however
        // cold, so more than a joule's worth, the drops a tick brings, is left over.)
        let latent = (held * LATENT_HEAT_FUSION).0;
        (past > bounds::ICE_MARGIN_MK && (!ice || (cap * Temperature(past)).0 > if core { fv_core::world::PHASE_HOT } else { hot }) && (latent > (cap * Temperature(past)).0 || (!ice && core && latent > 1_000_000))).then_some(t.0)
    })
}

/// Every invariant on the sandbox as it is now. None when all hold.
pub fn check(s: &Sandbox, opts: &Opts) -> Option<(String, String)> {
    let mut frost = None;
    check_past_frost(s, opts, &mut frost).or(frost)
}

/// [`check`], but still water that has only cooled below freezing (unlit, in
/// normal air; once bug 11, before the engine had ice) is put in `frost`, the
/// first one kept, and everything else is still checked: so a winter that
/// reaches it doesn't leave the rest of the run unseen.
pub fn check_past_frost(s: &Sandbox, opts: &Opts, frost: &mut Option<(String, String)>) -> Option<(String, String)> {
    let sim = s.sim();
    let eg = sim.energy_gap();
    if eg != 0 { return Some(("energy_gap".into(), format!("energy_gap {eg} µJ"))) }
    let mg = sim.mass_gap();
    if mg != 0 { return Some(("mass_gap".into(), format!("mass_gap {mg} µg"))) }
    let imp = sim.first_impossible();
    // Water or ice in the wrong phase is told apart from the rest (below, and
    // so is no hiding place for an impossible amount in a later cell).
    let mut phase = None;
    let imp = match imp {
        Some(fv_core::sim::Impossible::Cell { cell, .. } | fv_core::sim::Impossible::Piece { cell, .. }) if !fv_core::world::impossible(&cell, &sim.world.subs) => {
            phase = imp;
            let bad = |c: &fv_core::cell::Cell| fv_core::world::impossible(c, &sim.world.subs);
            sim.world.first_where(bad).map(|(x, y, z)| fv_core::sim::Impossible::Cell { at: [x, y, z], cell: *sim.world.get(x, y, z) })
                .or_else(|| sim.levels.as_ref().and_then(|l| l.first_impossible()).map(fv_core::sim::Impossible::Coarse))
                .or_else(|| sim.bodies.first_where(bad).map(|(id, offset, cell)| fv_core::sim::Impossible::Piece { id, offset, cell }))
                .or_else(|| sim.first_stranded())
        }
        i => i,
    };
    if let Some(i) = imp {
        let mut d = format!("{i:?}");
        if let (fv_core::sim::Impossible::Coarse(c), Some(l)) = (&i, sim.levels.as_ref()) { d += &format!(" coarse cell holding, by gas in µg and last its energy in µJ, {:?}", l.coarse[*c]) }
        return Some(("impossible".into(), d.chars().take(600).collect()));
    }
    if let Some(f) = deep_sleep(sim) { return Some(f) }
    let w = &sim.world;
    let subs = &w.subs;
    // Resident cells only, slot by slot as World::first_impossible walks them
    // (a sparse pool's other matter is checked by first_impossible).
    for (b, brick) in w.cells.chunks(fv_core::world::BRICK_CELLS).enumerate() {
        let (ox, oy, oz) = w.brick_origin(b);
        for (l, c) in brick.iter().enumerate() {
            let solid: i64 = c.solid.iter().map(|m| m.0).sum();
            let gas: i64 = c.gas.iter().map(|m| m.0).sum();
            let (lx, ly, lz) = fv_core::world::World::local_xyz(l);
            let at = [ox + lx, oy + ly, oz + lz];
            let mut temps: Vec<(&str, Temperature)> = Vec::new();
            if gas > 0 { temps.push(("gas", c.gas_temperature())) }
            if c.substance != fv_core::substance::NONE && solid > 0 {
                temps.push(("solid", c.solid_temperature(subs)));
                temps.push(("surface", c.surface_temperature(subs)));
            }
            for (what, t) in temps {
                if t.0 < bounds::T_MIN_MK || t.0 > bounds::T_MAX_MK {
                    // Whether the core and surface together hold an ordinary
                    // amount of heat (0 to 100 °C) and only its split is wrong.
                    let all = c.solid_capacity(subs);
                    let shared = what != "gas" && all.0 > 0 && (0.0..=100.0).contains(&((c.solid_energy + c.skin) / all).celsius_f64());
                    let split = if shared { ", its heat in the wrong part" } else { "" };
                    // Air in a valley's ground, so bug 47 can't hide a box's.
                    let split = if what == "gas" && c.solid_mass().0 > 0 && sim.levels.is_some() { ", pore air in a valley" } else if what != "gas" && c.inner_surface_mm2(subs) == 0 { ", with no surface area" } else { split };
                    return Some(("temp_range".into(), format!("{what} {:.1} °C at {at:?}, substance {} ({}){split}, {c:?}", t.celsius_f64(), c.substance, subs[c.substance as usize].name)));
                }
            }
            if solid > bounds::SOLID_MAX_UG { return Some(("solid_mass".into(), format!("{solid} µg solid at {at:?}, {c:?}"))) }
            if c.ice.0 > 0 {
                // (A surface beside something above boiling may be warmer for a tick.)
                let past = |hot| past_rest(c, subs, true, hot);
                if let Some(warm) = past(fv_core::world::PHASE_HOT).filter(|_| !sim.world.by_heat(at) || past(fv_core::world::PHASE_STEAM).is_some()) {
                    return Some(("ice_unmelted".into(), format!("ice at {:.3} °C (above freezing, past the at-rest step) at {at:?}, substance {} ({}), {c:?}", (warm - 273_150) as f64 / 1e3, c.substance, subs[c.substance as usize].name)));
                }
            }
            if c.water.0 > 0 {
                // The water shares the solid's (or a puddle's own) store.
                let t = c.solid_temperature(subs).0;
                if t > bounds::WATER_MAX_MK { return Some(("water_range".into(), format!("liquid water at {:.1} °C (above the critical point) at {at:?}, substance {} ({}){}, {c:?}", (t - 273_150) as f64 / 1e3, c.substance, subs[c.substance as usize].name,
                    // Too little matter for any surface to be counted (bug 20).
                    if solid > 0 && c.inner_surface_mm2(subs) == 0 { ", with no surface area" }
                    // What a boiling puddle leaves (bug 35), not a pool.
                    else if solid == 0 && c.water.0 < 100 { ", a last drop" }
                    // Little enough for the warmth of a person's feet to do it (bug 114): 6 J,
                    // once a second, brings 5 mg from 100 °C to 374.
                    else if solid == 0 && c.water.0 < 5_000 { ", a thin film" } else { "" }))) }
                // Colder than anything outdoors ever is: not frost, a fault (bug 70).
                if t < bounds::T_MIN_MK { return Some(("water_range".into(), format!("liquid water at {:.1} °C (colder than any air on Earth) at {at:?}, substance {} ({}){}, {c:?}", (t - 273_150) as f64 / 1e3, c.substance, subs[c.substance as usize].name,
                    if solid > 0 && c.inner_surface_mm2(subs) == 0 { ", with no surface area" } else { "" }))) }
                if let Some(t) = past_rest(c, subs, false, 0) {
                    // Its air too, so a cell that has lost its air can't hide
                    // among those that are only cold, nor they behind it.
                    let ml = c.gas_volume_ml(subs);
                    let thin = ml > 0 && gas < bounds::THIN_UG_PER_ML * ml;
                    let f: (String, String) = ("water_unfrozen".into(), format!("liquid water at {:.3} °C (below freezing, past the at-rest step) at {at:?}, substance {} ({}), in {} air, {c:?}", (t - 273_150) as f64 / 1e3, c.substance, subs[c.substance as usize].name, if thin { "thin" } else if c.substance == fv_core::substance::NONE && c.gas_temperature().0 > bounds::WARM_MK { "warm" } else { "normal" }));
                    // Alight in name only: its flame is out and it still gasifies (bug 48; a
                    // cell too small to have a surface is bug 20's).
                    let f = if c.front != 0 && c.flame.0 == 0 && c.inner_surface_mm2(subs) > 0 { (f.0, f.1.replacen(" air, Cell", " air, flame out, Cell", 1)) } else { f };
                    if thin || c.lit || c.front != 0 { return Some(f) }
                    frost.get_or_insert(f);
                }
            }
            // (Real cells only: under a valley's coarse levels the fine cells are
            // copies nothing keeps up to date.)
            if c.substance == fv_core::substance::NONE && c.water.0 == 0 && c.ice.0 == 0 && gas < bounds::OPEN_AIR_MIN_UG_PER_ML * c.gas_volume_ml(subs)
                && fv_wasm::valley::fine(sim, fv_wasm::valley::key_of(at[0] as u16, at[1] as u16, at[2] as u16)) {
                // Where, so a filed bug of one place can't hide another's.
                let place = if sim.levels.is_some() { "valley" } else { "box" };
                let roof = (at[2] + 1..w.nz).any(|z| w.try_idx(at[0], at[1], z).is_some_and(|i| w.cells[i].solid_mass().0 > 0));
                return Some(("gas_thin".into(), format!("air at {:.3} g/l at {at:?} in a {place}, {}{} (normal air is 1.2), {:.1} °C, {c:?}", gas as f64 / (fv_core::substance::CELL_VOLUME_ML * 1_000) as f64, if roof { "under cover" } else { "open sky" }, if in_split_block(w, at) { ", in a split block" } else { "" }, c.gas_temperature().celsius_f64())));
            }
            // A generated valley's fine open air near its background's
            // temperature holds its background's mass to within 10 %: air
            // moved in or out without its background's exchange (WO31 bug
            // 19, a window in a wind blown a fifth empty) shows here at once.
            if c.substance == fv_core::substance::NONE && c.water.0 == 0 && c.ice.0 == 0 && gas > 0
                && fv_wasm::valley::fine(sim, fv_wasm::valley::key_of(at[0] as u16, at[1] as u16, at[2] as u16)) {
                if let Some(b) = sim.levels.as_ref().and_then(|l| l.background_air(&sim.world, at[0], at[1], at[2])) {
                    let bg: i64 = b.gas.iter().map(|m| m.0).sum();
                    let near = (c.gas_temperature().0 - b.gas_temperature().0).abs() <= bounds::DRIFT_NEAR_MK;
                    if near && bg > 0 && (gas * 20 < bg * 17 || gas * 20 > bg * 23) {
                        // Which way, so a filed bug of one kind can't hide another's.
                        let how = if gas < bg { "thin" } else if gas * 2 < bg * 3 { "dense" } else { "very dense" };
                        return Some(("air_drift".into(), format!("open air {how} at {:.1} % of its background ({gas} µg against {bg}) at {at:?}, {:.1} °C, {c:?}", gas as f64 * 100.0 / bg as f64, c.gas_temperature().celsius_f64())));
                    }
                }
            }
            if gas > 0 {
                let ml = c.gas_volume_ml(subs);
                let steam = c.gas[fv_core::substance::Gas::Vapour as usize].0;
                let most = bounds::GAS_MAX_UG_PER_ML;
                // Steam in a solid's pores: up to saturation at the cell's own
                // temperature. Its other gases, and all gas anywhere else,
                // keep the plain limit.
                let t = c.solid_temperature(subs).max(c.surface_temperature(subs)).celsius_f64();
                let sealed = if c.solid_mass().0 > 0 { (bounds::saturated_steam_ug_per_ml(t) * bounds::STEAM_MARGIN) as i64 } else { 0 };
                let fits = ml > 0 && (gas / ml <= most || ((gas - steam) / ml <= most && steam / ml <= sealed));
                if !fits {
                    // What it is, so a filed bug of one kind can't hide another's.
                    let what = if steam * 2 < gas { "mostly air" } else if t > bounds::WATER_MAX_MK as f64 / 1e3 - 273.15 { "steam past saturation, above 374 °C" } else { "steam past saturation, below 374 °C" };
                    // Air pumped in from the block's other part (bug 63), not brought by what lands.
                    let split = if steam * 2 < gas && in_split_block(w, at) { ", in a split block" } else { "" };
                    return Some(("gas_density".into(), format!("{gas} µg of gas in {ml} ml at {at:?}, substance {} ({}), {what}{split}, {c:?}", c.substance, subs[c.substance as usize].name)));
                }
            }
        }
    }
    // The plain view (`Viewer::view_sim`) is for dense boxes; the generated
    // valley is drawn by fv-wasm's own valley view (a gap: see the design note).
    let dense = w.cells.len() == w.nx * w.ny * w.nz;
    if opts.floats && dense {
        let v = fv_core::view::Viewer::new().view_sim(sim);
        let bad_cell = v.cells.iter().position(|c| !finite3(&c.light) || !finite3(&c.glow));
        if let Some(i) = bad_cell { return Some(("nan_view".into(), format!("view cell {i}: {:?} {:?}", v.cells[i].light, v.cells[i].glow))) }
        if let Some(h) = v.haze.iter().find(|h| !(h.soot.is_finite() && h.mist.is_finite() && finite3(&h.light))) { return Some(("nan_view".into(), format!("haze at {:?}", h.at))) }
        if let Some(b) = v.bodies.iter().find(|b| !finite3(&b.0)) { return Some(("nan_view".into(), format!("body at {:?}", b.0))) }
        if v.tint.is_some_and(|t| !finite3(&t)) { return Some(("nan_view".into(), format!("tint {:?}", v.tint))) }
    }
    if opts.floats {
        let living = format!("{:?}", s.living_now());
        if let Some(i) = bad_float_text(&living) { return Some(("nan_living".into(), living[i.saturating_sub(300)..(i + 100).min(living.len())].to_string())) }
        let stats = s.stats();
        if let Some(i) = bad_float_text(&stats) { return Some(("nan_stats".into(), stats[i.saturating_sub(200)..(i + 50).min(stats.len())].to_string())) }
    }
    // (A kept brick's or a piece's, which the walk above doesn't reach.)
    if let (Some(i), None) = (phase, &frost) { return Some(("wrong_phase".into(), format!("{i:?}").chars().take(600).collect())) }
    None
}

/// Whether the open cells of `at`'s block of 2³ cells, which the flow is solved
/// on, are in two or more parts with no face between them (bug 63: the solve
/// balances the block as a whole, so one part is emptied into the other).
pub fn in_split_block(w: &fv_core::world::World, at: [usize; 3]) -> bool {
    let o = at.map(|v| v / 2 * 2);
    let open = |d: usize| w.try_idx(o[0] + (d & 1), o[1] + (d >> 1 & 1), o[2] + (d >> 2)).is_some_and(|i| fv_core::transport::carries(&w.cells[i], &w.subs));
    let Some(first) = (0..8).find(|&d| open(d)) else { return false };
    let mut part = 1u8 << first;
    for _ in 0..8 { for d in 0..8 { if open(d) && (0..3).any(|a| part >> (d ^ (1 << a)) & 1 == 1) { part |= 1 << d } } }
    (0..8).any(|d| open(d) && part >> d & 1 == 0)
}

/// Whether a sleeping piece is to go into the grid to burn only because what it
/// lies in or beside counts as alight while its surface is below ignition, 350 °C
/// (bug 94: warm grass, down to 15 °C). Not one alight itself or hot enough to be.
fn only_called_alight(w: &fv_core::world::World, p: &fv_core::bodies::Piece) -> bool {
    use fv_core::{cell::{Cell, CHAR, VOLATILE}, chem::IGNITION};
    let burns = |c: &Cell| c.solid[VOLATILE].0 > 0 || c.solid[CHAR].0 > 0;
    if p.cells.iter().any(|(_, c)| c.lit || c.flame.0 != 0 || (burns(c) && c.surface_temperature(&w.subs) >= IGNITION)) { return false }
    let Some(a) = &p.asleep else { return false };
    let mut alight = a.map.iter().flat_map(|q| (0..7).filter_map(move |d| {
        let mut n = *q;
        if d > 0 { let k = (d - 1) / 2; n[k] = if d % 2 == 1 { n[k] + 1 } else { n[k].checked_sub(1)? } }
        Some(n)
    })).filter(|n| n[0] < w.nx && n[1] < w.ny && n[2] < w.nz).filter_map(|n| w.try_idx(n[0], n[1], n[2])).map(|i| &w.cells[i]).filter(|c| c.lit || c.flame.0 != 0).peekable();
    alight.peek().is_some() && alight.all(|c| c.surface_temperature(&w.subs) < IGNITION)
}

/// A piece asleep more than 10 mm into the ground or another piece, or one that
/// got hot and couldn't be squared up into the grid to burn (the engine's #54
/// and its bounds; lead and engine, 24 Dec).
fn deep_sleep(sim: &fv_core::sim::Sim) -> Option<(String, String)> {
    let b = &sim.bodies;
    let mm = |um: u64| um as f64 / 1e3;
    if b.max_sleep_depth_um > bounds::SLEEP_MAX_UM { return Some(("deep_sleep".into(), format!("a piece fell asleep {:.1} mm into the ground", mm(b.max_sleep_depth_um)))) }
    if b.max_sleep_pair_um > bounds::SLEEP_MAX_UM { return Some(("deep_sleep".into(), format!("a piece fell asleep {:.1} mm into another", mm(b.max_sleep_pair_um)))) }
    if b.pieces.iter().any(|p| p.asleep.is_some()) {
        let (um, what) = b.deepest_asleep_um(&sim.world);
        // (One a moving piece is pressing into: `Landing`'s to judge.)
        if um > bounds::SLEEP_MAX_UM && !what.ends_with(" moving") { return Some(("deep_sleep".into(), format!("a sleeping piece is {:.1} mm into something, {} failed to square up on heat: {what}", mm(um), b.heat_snap_failed))) }
    }
    if b.heat_snap_failed > 0 {
        // (Which: a lone leaf stuck in a corner isn't a fallen crown.)
        let biggest = b.pieces.iter().filter(|p| p.heat_blocked).max_by_key(|p| p.cells.len());
        let which = biggest.map(|p| format!(", the biggest of {} cells, {}", p.cells.len(), sim.world.subs[p.cells[0].1.substance as usize].name)).unwrap_or_default();
        let cool = if biggest.is_some_and(|p| only_called_alight(&sim.world, p)) { ", beside fuel that counts as alight but is cool" } else { "" };
        return Some(("deep_sleep".into(), format!("{} hot sleeping pieces had no room to square up{which}{cool}", b.heat_snap_failed)));
    }
    None
}

/// Cells along the 10 cm that scenes are written in: 1, or 2 with 5 cm cells.
/// Scenes, saved ones too, are records in units of 10 cm, played at their real
/// size whatever the cells.
pub const K: i32 = 100 / fv_core::substance::CELL_MM as i32;

/// The first cell of the 10 cm square a scene's (x, y) means.
fn corner(s: &Sandbox, x: Pos, y: Pos) -> (i32, i32) {
    let w = &s.sim().world;
    (x.at(w.nx / K as usize) * K, y.at(w.ny / K as usize) * K)
}

/// The first cell of the 10 cm block `dz` blocks above the ground's top one.
fn block(s: &Sandbox, x: Pos, y: Pos, dz: i8) -> [i32; 3] {
    let (x, y) = corner(s, x, y);
    [x, y, (s.ground(x, y) + 1 - K).max(0) + dz as i32 * K]
}

/// A flame held to a 10 cm block for a tick: shared out among its cells.
fn hold_flame(s: &mut Sandbox, [x, y, z]: [i32; 3], joules: i32) {
    for k in 0..K * K * K { s.heat(x + k % K, y + k / K % K, z + k / K / K, joules / (K * K * K)); }
}

/// Build the scene.
pub fn start(scene: Scene) -> Result<Sandbox, String> {
    let e = |_| "scene refused".to_string();
    match scene {
        Scene::Ground { nx, ny, nz, seed } => Sandbox::new("ground", nx as u32 * K as u32, ny as u32 * K as u32, nz as u32 * K as u32, seed).map_err(e),
        Scene::Campfire { n, nz, seed } => Sandbox::new("campfire", n as u32 * K as u32, n as u32 * K as u32, nz as u32 * K as u32, seed).map_err(e),
        Scene::Valley { metres, seed } => Sandbox::generated(metres as u32, seed).map_err(e),
    }
}

pub fn apply(s: &mut Sandbox, a: Action) {
    match a {
        Action::Step(_) => {}
        Action::Plant { x, y, species } => { let (x, y) = corner(s, x, y); s.plant(x, y, 0, SPECIES[species as usize % 4]); }
        Action::Heat { .. } => {}
        Action::Put { x, y, dz, size, fill, temp_c } => {
            let [x, y, z] = block(s, x, y, dz);
            let size = size.map(|v| v as i32 * K);
            let (kind, sub, um) = match fill { Fill::Solid(k) => ("solid", k, 0), Fill::Water(um) => ("water", 0, um), Fill::Air => ("air", 0, 0) };
            let mut put = |z0: i32, z1: i32, um: u32| { let _ = s.put_box(x, y, z0, x + size[0] - 1, y + size[1] - 1, z1, kind, sub, true, um, temp_c as f64); };
            // Water is a depth in each 10 cm block: smaller cells fill from its bottom.
            if K == 1 { put(z, z + size[2] - 1, um) } else if kind != "water" {
                // (The sandbox takes 4096 cells an edit: a tall block goes up in parts.)
                let part = (4096 / (size[0] * size[1])).max(1);
                for k in (0..size[2]).step_by(part as usize) { put(z + k, z + (k + part).min(size[2]) - 1, um) }
            } else {
                let cell = fv_core::substance::CELL_MM as u32 * 1_000;
                for k in 0..size[2] { let um = um.saturating_sub((k % K) as u32 * cell).min(cell); if um > 0 { put(z + k, z + k, um) } }
            }
        }
        Action::Wind(x, y) => s.set_wind(x, y),
        Action::Rot(secs) => { s.advance_rot(secs as f64); }
        Action::Grow(d) => { s.grow_days(d); }
        Action::Body { x, y } => { let (x, y) = corner(s, x, y); let z = s.ground(x, y).max(0) + 1; s.place_body(x + K / 2, y + K / 2, z, "person"); }
        Action::Walk { x, y, run } => { let (x, y) = corner(s, x, y); s.walk_to(x + K / 2, y + K / 2, run); }
        Action::Need(_) => {}
    }
}

/// Play `sc` with no checks, showing the sandbox after every tick (for
/// looking into a failure).
pub fn watch(sc: &Scenario, mut f: impl FnMut(&mut Sandbox, u64)) {
    let mut s = start(sc.scene).unwrap();
    for &a in &sc.actions {
        let (n, held) = match a {
            Action::Step(n) => (n, None),
            Action::Heat { x, y, dz, joules, ticks } => (ticks as u32, Some((block(&s, x, y, dz), joules))),
            a => { apply(&mut s, a); (0, None) }
        };
        for _ in 0..n {
            if let Some((at, j)) = held { hold_flame(&mut s, at, j) }
            s.step(1);
            let t = s.sim().world.tick;
            f(&mut s, t);
        }
    }
}

/// Steam above the plain gas limit in the pores of a dry solid comes only from
/// its neighbours: from one tick to the next it never passes the densest steam
/// that it or a cell touching it held (lead, 24 Dec 11:41). The first rule, that
/// it never rises, was too strict: at host p4's seed 7100599 a stone cell that
/// had boiled dry, 295 °C, went from 9.1 to 10.8 g/L because wet stone beside it
/// held 31. The saturation limit in [`check`] holds as well.
/// Remembers each cell with more than half the limit: what it is, its steam in
/// µg/ml, and whether it was dry. (A cell not remembered held less than half
/// the limit, so it can't account for steam above it.)
#[derive(Default)]
pub struct Steam(std::collections::BTreeMap<[usize; 3], (u8, f64, bool)>);
impl Steam {
    /// Called after every tick, and with `fresh` after anything else changed
    /// the world (nothing is compared then).
    pub fn check(&mut self, s: &Sandbox, fresh: bool) -> Option<(String, String)> {
        let w = &s.sim().world;
        let mut now = std::collections::BTreeMap::new();
        let mut found = None;
        for (b, brick) in w.cells.chunks(fv_core::world::BRICK_CELLS).enumerate() {
            for (l, c) in brick.iter().enumerate() {
                let steam = c.gas[fv_core::substance::Gas::Vapour as usize].0;
                if steam == 0 { continue }
                let ml = c.gas_volume_ml(&w.subs);
                if ml <= 0 || steam / ml <= bounds::GAS_MAX_UG_PER_ML / 2 { continue }
                let ((ox, oy, oz), (x, y, z)) = (w.brick_origin(b), fv_core::world::World::local_xyz(l));
                let at = [ox + x, oy + y, oz + z];
                let held = steam as f64 / ml as f64;
                let dry = c.water.0 == 0 && c.solid_mass().0 > 0;
                if let Some(&(sub, before, was_dry)) = self.0.get(&at) {
                    if !fresh && found.is_none() && dry && was_dry && sub == c.substance && steam / ml > bounds::GAS_MAX_UG_PER_ML {
                        let beside = (0..6).filter_map(|f| {
                            let mut n = at;
                            n[f / 2] = if f % 2 == 0 { n[f / 2].checked_sub(1)? } else { n[f / 2] + 1 };
                            self.0.get(&n).map(|n| n.1)
                        }).fold(0.0, f64::max);
                        if held > before.max(beside) {
                            found = Some(("steam_rises".into(), format!("steam in dry pores rose from {before:.0} to {held:.0} µg/ml, past the densest beside it ({beside:.0}), at {at:?}, substance {} ({}), {c:?}", c.substance, w.subs[c.substance as usize].name)));
                        }
                    }
                }
                now.insert(at, (c.substance, held, dry));
            }
        }
        self.0 = now;
        found
    }
}

/// A moving piece may press over 10 mm into a sleeping one as it lands, while
/// the solver pushes it out again: every tick less deep, and under 10 mm within
/// [`Landing::ticks`] (lead, 24 Dec 17:18). A check of the solver's stability,
/// not a sourced bound. First seen at host p9's seed 6900217: a leaf cell on a
/// sleeping one, 12.6, 6.0 then 2.9 mm.
#[derive(Default)]
pub struct Landing(Option<(u64, u64, u64, u64, String)>);
impl Landing {
    /// The ticks the solver needs to bring an overlap of `um` µm under 10 mm. It
    /// takes away 36 % a tick of what is past the 5 mm it leaves alone, for one
    /// piece on another (the engine worker, 24 Dec, from rapier3d 0.36.1's
    /// contacts of 30 Hz and damping 10, in 4 steps of 12.5 ms: 1 − 0.895⁴; a
    /// piece on something fixed goes faster, 57 %), and at most 150 mm a tick.
    pub fn ticks(um: u64) -> u64 {
        const LEFT_ALONE: f64 = 5.0;
        let (mut mm, mut n) = (um as f64 / 1e3, 0);
        while mm > bounds::SLEEP_MAX_UM as f64 / 1e3 + 1e-9 { mm -= (0.36 * (mm - LEFT_ALONE)).min(150.0); n += 1 }
        n
    }
    /// Called after every tick, and after anything else that changed the world.
    pub fn check(&mut self, s: &Sandbox) -> Option<(String, String)> {
        let sim = s.sim();
        let (um, what) = if sim.bodies.pieces.iter().any(|p| p.asleep.is_some()) { sim.bodies.deepest_asleep_um(&sim.world) } else { (0, String::new()) };
        self.judge(sim.world.tick, um, what)
    }
    /// The deepest any sleeper is in anything at `tick`, µm, and what it is.
    pub fn judge(&mut self, tick: u64, um: u64, what: String) -> Option<(String, String)> {
        if um <= bounds::SLEEP_MAX_UM || !what.ends_with(" moving") { self.0 = None; return None }
        // (A different pair starts its own count.)
        let (since, first, last, before) = match &self.0 { Some((since, first, last, before, w)) if *w == what => (*since, *first, *last, *before), _ => (tick, um, tick, u64::MAX) };
        let why = if tick > last && um >= before { "and not getting less" } else if tick - since >= Self::ticks(first) { "for too long" } else { "" };
        self.0 = Some((since, first, tick, um, what.clone()));
        (!why.is_empty()).then(|| ("deep_sleep".into(), format!("a moving piece is {:.1} mm into a sleeping one, {why} ({} ticks): {what}", um as f64 / 1e3, tick - since)))
    }
}

/// What falls gets its motion from its fall, never from its heat (bug 89: a
/// toppling slab gained speed and paid with warmth). The work falls have given,
/// less what is motion now, is heat, and once what raising pieces took is
/// counted (`Bodies::raised`), it only grows. The work is known two ways, and
/// motion paid for with heat shows in both alike:
/// - by piece, each one that was ever seen after a tick. It misses one that is
///   split off and lands within a tick, which takes its share of the work along
///   (leaves shed by a burning crown: WO25, 28 Dec);
/// - by the world's books. They also hold what pushing a wisp of litter up out
///   of the way took, which was paid with heat, and rightly.
///
/// And heat that has become motion is motion now, until it lands and is heat
/// again. So no more can be missing than what moves, and with nothing moving
/// the count starts afresh: what is still missing then is one of those two gaps
/// (both at once, with every piece at rest: host p4 seed 7106324).
///
/// The slack is the one of `fv-core/tests/motion.rs`, a thousandth of the work
/// given, and 1 mJ for scenes where next to nothing falls.
/// (Checked on slabs toppling at random, 29 Dec: before bug 89's cure more than
/// half had it, up to hundreds of joules, and after it none.)
#[derive(Default)]
pub struct Paid { of: std::collections::BTreeMap<u64, (i64, i64)>, high: Option<(i64, i64)>, gave: i64 }
impl Paid {
    /// Called after every tick, and with `fresh` after anything else changed
    /// the world (which may open its books anew).
    pub fn check(&mut self, s: &Sandbox, fresh: bool) -> Option<(String, String)> {
        let b = &s.sim().bodies;
        self.judge(b.pieces.iter().map(|p| (p.id, p.gravity_work, p.kinetic)), b.raised, s.sim().books.gravity_work as i64, fresh)
    }
    /// `pieces`: each one's number, the work its fall has given and its motion,
    /// µJ. One no longer among them keeps its last. `booked`: the books' work.
    pub fn judge(&mut self, pieces: impl Iterator<Item = (u64, i64, i64)>, raised: i64, booked: i64, fresh: bool) -> Option<(String, String)> {
        let mut moves = 0;
        for (id, work, kinetic) in pieces { self.of.insert(id, (work, work - kinetic)); moves += kinetic }
        let (seen, books) = (self.of.values().map(|v| v.1).sum::<i64>() + raised, booked - moves + raised);
        self.gave = self.gave.max(self.of.values().map(|v| v.0).sum());
        let (a, b) = self.high.map_or((seen, books), |(a, b)| (a.max(seen), if fresh { books } else { b.max(books) }));
        self.high = Some((a, b));
        if moves == 0 { self.high = Some((seen, books)) }
        let short = (a - seen).min(b - books).min(moves);
        (short > self.gave / 1_000 + 1_000).then(|| ("motion_unpaid".into(), format!("{:.4} J of falling pieces' motion came from their heat; gravity gave {:.1} J", short as f64 / 1e6, self.gave as f64 / 1e6)))
    }
}

/// What the bodies have put on lines of their own (WO24; lead's ask, 24 Dec):
/// heat their blood and urine held that the soil can't (`Bodies::soaked_q`),
/// and what the dead left off the books (`Bodies::died`). Each may move only
/// when a body has bled or emptied its bladder, or died; and each living
/// body's own books must be exact.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub struct Spills { pub pours: u64, pub soaked_q: i128, pub died: fv_body::Died }
impl Spills {
    pub fn of(b: &fv_body::Bodies) -> Spills { Spills { pours: b.pours, soaked_q: b.soaked_q, died: b.died } }
    /// Called after every tick and every action, with the last call's result.
    pub fn check(&mut self, b: Option<&fv_body::Bodies>) -> Option<(String, String)> {
        let b = b?;
        if let Some(x) = b.list.iter().find(|x| x.gap() != (0, 0)) { return Some(("body_gap".into(), format!("body {} is off its books by {:?} (q, µg)", x.id, x.gap()))) }
        let (was, now) = (std::mem::replace(self, Spills::of(b)), Spills::of(b));
        let bad = |what: String| Some(("body_spill".into(), format!("{what}: {was:?}, then {now:?}")));
        if now.pours < was.pours || now.died.deaths < was.died.deaths { return bad("a count went down".into()) }
        let poured = (now.pours - was.pours) as i128;
        if poured == 0 && now.soaked_q != was.soaked_q { return bad("heat went into the soil's line with nobody bleeding".into()) }
        // (It rises, but for rounding: up to 1 µJ a pour.)
        if now.soaked_q < was.soaked_q - poured * fv_body::units::Q_PER_UJ { return bad("the soil's line gave heat back".into()) }
        if now.died.deaths == was.died.deaths && now.died != was.died { return bad("the deaths' lines moved with nobody dying".into()) }
        None
    }
    /// The two sides' sums (over a round).
    pub fn plus(self, o: Spills) -> Spills {
        let (a, b) = (self.died, o.died);
        Spills { pours: self.pours + o.pours, soaked_q: self.soaked_q + o.soaked_q, died: fv_body::Died { deaths: a.deaths + b.deaths, fat_q: a.fat_q + b.fat_q, unplaced_q: a.unplaced_q + b.unplaced_q, unplaced_mass: a.unplaced_mass + b.unplaced_mass } }
    }
}

/// Ticks a run is played on after its end, beside a copy saved and loaded.
const RELOAD_TICKS: u32 = 8;

/// The world saved and loaded is the same world, and stays so: equal digests
/// at the load and for some ticks after, the person placed last sent walking on
/// the way, as a player joining late would see (bug 49). A world that can't be
/// saved just then (a piece in the air, an edit waiting for its ground) is
/// tried again after a tick, a few times, and then let be.
/// Whether it was, or what's wrong.
pub fn check_reload(s: &mut Sandbox) -> Result<bool, (String, String)> {
    let mut bytes = None;
    for _ in 0..10 {
        match s.save_bytes() { Ok(b) => { bytes = Some(b); break } Err(_) => { s.step(1); } }
    }
    let Some(bytes) = bytes else { return Ok(false) };
    let mut l = match Sandbox::load_bytes(&bytes) { Ok(l) => l, Err(e) => return Err(("reload".into(), format!("its own save doesn't load: {e}"))) };
    stays_the_same(s, &mut l).map_or(Ok(true), Err)
}

/// [`check_reload`] for a world `a` and what should be a copy of it.
pub fn stays_the_same(a: &mut Sandbox, b: &mut Sandbox) -> Option<(String, String)> {
    // Which part differs (the join test prints the same words).
    let parts = |s: &Sandbox| s.stats().split_once("\"digest_parts\":\"").and_then(|(_, r)| r.split_once('"')).map_or(String::new(), |(p, _)| p.to_string());
    // In words, so a filed bug of one part can't hide another's.
    let which = |a: &str, b: &str| { let (a, b): (Vec<&str>, Vec<&str>) = (a.split(' ').collect(), b.split(' ').collect()); a.chunks(2).zip(b.chunks(2)).filter(|(x, y)| x != y).map(|(x, _)| x[0].to_string()).collect::<Vec<_>>().join("+") };
    let place = |s: &Sandbox| if s.sim().levels.is_some() { "valley" } else { "box" };
    // What the digest doesn't cover, so that a filed bug of one can't hide the other's.
    let mut why = String::new();
    if let (Some(x), Some(y)) = (a.sim().levels.as_deref(), b.sim().levels.as_deref()) {
        if x.slots.keys != y.slots.keys { why += ", the level bricks loaded in another order" }
        if x.refine_soon != y.refine_soon { why += ", bricks waiting to be refined lost in the load" }
    }
    let differ = |a: &Sandbox, b: &Sandbox, when: String| (a.digest() != b.digest()).then(|| { let (x, y) = (parts(a), parts(b)); ("reload".to_string(), format!("{when} in its {} (a {}{why}): {x} | loaded: {y}", which(&x, &y), place(a))) });
    if let Some(f) = differ(a, b, "differs at the load".into()) { return Some(f) }
    for k in 1..=RELOAD_TICKS {
        if k == RELOAD_TICKS / 2 { let (x, y) = (a.walk_to(2, 2, false), b.walk_to(2, 2, false)); if x != y { return Some(("reload".into(), format!("told to walk: {x}, loaded: {y}"))) } }
        for s in [&mut *a, &mut *b] { if let Some(f) = timed_step(s, &mut Vec::new(), "after a save and load", !fv_core::world::parallel()) { return Some(f) } }
        if let Some(f) = differ(a, b, format!("differs {k} ticks after the load")) { return Some(f) }
    }
    None
}

/// Plays `sc` as [`run`] does, but judging nothing on the way, up to the first
/// tick that ends with level bricks waiting to be refined and can be saved, then
/// [`check_reload`]: whether the world loaded from its save plays on as the
/// one saved, whatever state the scene has left it in (thin air, say: another
/// test's to judge). An error too if it couldn't be saved. How many bricks
/// were waiting at the save: 0 if none was at a tick that could be.
pub fn plays_on_after_a_load(sc: &Scenario) -> Result<usize, Failure> {
    fv_core::world::THREADS.store(0, core::sync::atomic::Ordering::Relaxed);
    let fail = |action: usize, tick: u64, (kind, detail): (String, String)| Failure { action, tick, kind, detail };
    let waiting = |s: &Sandbox| s.sim().levels.as_ref().map_or(0, |l| l.refine_soon.len());
    let mut s = start(sc.scene).map_err(|d| fail(0, 0, ("scene".into(), d)))?;
    let mut at = sc.actions.len().saturating_sub(1);
    'scene: for (i, &a) in sc.actions.iter().enumerate() {
        let (ticks, flame) = match a {
            Action::Step(n) => (n as u64, None),
            Action::Heat { x, y, dz, joules, ticks } => (ticks as u64, Some((block(&s, x, y, dz), joules))),
            _ => { apply(&mut s, a); continue }
        };
        for _ in 0..ticks {
            if let Some((at, joules)) = flame { hold_flame(&mut s, at, joules) }
            s.step(1);
            if waiting(&s) > 0 && s.save_bytes().is_ok() { at = i; break 'scene }
        }
    }
    let n = waiting(&s);
    let saved = check_reload(&mut s).map_err(|f| fail(at, s.sim().world.tick, f))?;
    let (eg, mg) = (s.sim().energy_gap(), s.sim().mass_gap());
    if (eg, mg) != (0, 0) { return Err(fail(at, s.sim().world.tick, ("energy_gap".into(), format!("energy_gap {eg} µJ, mass_gap {mg} µg")))) }
    if saved { Ok(n) } else { Err(fail(at, s.sim().world.tick, ("reload".into(), "never could be saved".into()))) }
}

/// The functions the last panic came through, for its report.
static PANICKED_IN: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);

/// Keeps panics quiet (they are caught and reported as failures) and notes the
/// project's own functions they came through, innermost first, so a filed
/// panic can't hide another with the same message.
pub fn note_panics() {
    std::panic::set_hook(Box::new(|_| {
        let trace = std::backtrace::Backtrace::force_capture().to_string();
        if let Ok(mut p) = PANICKED_IN.lock() { *p = panicked_in(&trace) }
    }));
}

/// The first five of the project's functions in a backtrace, outside the soak.
pub fn panicked_in(trace: &str) -> Option<String> {
    let mut names: Vec<String> = Vec::new();
    for l in trace.lines() {
        let l = l.trim_start();
        // "12: <fv_core::world::World>::wrote" or "fv_core::x::f::h0123abcd".
        let Some((n, f)) = l.split_once(": ") else { continue };
        if n.is_empty() || !n.bytes().all(|b| b.is_ascii_digit()) || !f.contains("fv_") || f.contains("fv_soak") { continue }
        let f = f.split("::h").next().unwrap_or(f).replace(['<', '>'], "");
        let short: Vec<&str> = f.rsplit("::").take(2).collect();
        let name = short.into_iter().rev().collect::<Vec<_>>().join("::");
        if names.last() != Some(&name) { names.push(name) }
        if names.len() == 5 { break }
    }
    (!names.is_empty()).then(|| names.join(" < "))
}

/// Play `sc` with every check on. A panic is caught and reported as one.
pub fn run(sc: &Scenario, opts: &Opts) -> Result<Outcome, Failure> {
    let (o, frost) = run_past_frost(sc, opts)?;
    frost.map_or(Ok(o), Err)
}

/// [`run`], carrying on past frost ([`check_past_frost`]) and handing back the
/// first of it with the outcome.
pub fn run_past_frost(sc: &Scenario, opts: &Opts) -> Result<(Outcome, Option<Failure>), Failure> {
    fv_core::world::THREADS.store(opts.threads, core::sync::atomic::Ordering::Relaxed);
    if opts.timed { if let Ok(mut l) = LAST_SLOWEST.lock() { l.clear() } }
    let tick = std::cell::Cell::new(0u64);
    let action = std::cell::Cell::new(usize::MAX);
    let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| -> Result<(Outcome, Option<Failure>), Failure> {
        let fail = |action: usize, tick: u64, (kind, detail): (String, String)| Failure { action, tick, kind, detail };
        let mut s = start(sc.scene).map_err(|d| fail(usize::MAX, 0, ("scene".into(), d)))?;
        // The first frost, and where it was.
        let mut frost: Option<Failure> = None;
        let mut look = |s: &Sandbox, i: usize| {
            let mut cold = None;
            let f = check_past_frost(s, opts, &mut cold);
            if let (None, Some(c)) = (&frost, cold) { frost = Some(fail(i, s.sim().world.tick, c)) }
            f
        };
        if let Some(f) = look(&s, usize::MAX) { return Err(fail(usize::MAX, 0, f)) }
        let mut hashes = Vec::with_capacity(sc.actions.len());
        let mut ticks = 0;
        let mut steam = Steam::default();
        let mut landing = Landing::default();
        let mut paid = Paid::default();
        let mut spills = Spills::default();
        let mut slowest = Vec::new();
        let (mut in_new_matter, mut running) = ((0u64, 0u64), 0u64);
        // Each `need` and whether it has been met yet.
        let mut needs: Vec<(Counter, bool)> = sc.actions.iter().filter_map(|a| if let Action::Need(c) = a { Some((*c, false)) } else { None }).collect();
        let mut meet = |s: &Sandbox| for n in needs.iter_mut().filter(|n| !n.1) { n.1 = n.0.read(s) > 0 };
        for (i, &a) in sc.actions.iter().enumerate() {
            action.set(i);
            let held = if let Action::Heat { x, y, dz, joules, .. } = a { Some((block(&s, x, y, dz), joules)) } else { None };
            let n = match a { Action::Step(n) => Some(n), Action::Heat { ticks, .. } => Some(ticks as u32), _ => None };
            if let Some(n) = n {
                let during = format!("action {} ({})", i + 1, a.text());
                for k in 0..n {
                    if let Some((at, j)) = held { hold_flame(&mut s, at, j) }
                    let late = timed_step(&mut s, &mut slowest, &during, opts.timed);
                    if opts.timed { if let Ok(mut l) = LAST_SLOWEST.lock() { l.clone_from(&slowest) } }
                    if let Some(f) = late { return Err(fail(i, s.sim().world.tick, f)) }
                    ticks += 1;
                    tick.set(s.sim().world.tick);
                    meet(&s);
                    let d = s.sim().bodies.deepest_in_new_matter_um(&s.sim().world);
                    running = if d > 1_000 { running + 1 } else { 0 };
                    in_new_matter = (in_new_matter.0.max(d), in_new_matter.1.max(running));
                    if opts.every_tick || k + 1 == n {
                        if let Some(f) = look(&s, i).or_else(|| steam.check(&s, false)).or_else(|| landing.check(&s)).or_else(|| paid.check(&s, false)).or_else(|| spills.check(s.bodies())) { return Err(fail(i, s.sim().world.tick, f)) }
                    }
                }
            } else {
                apply(&mut s, a);
                // (Rot's labels match its cells only just after its slow clock.)
                if let (Action::Rot(_), Some(Err(e))) = (a, s.rot().map(|r| r.check(s.sim()))) { return Err(fail(i, s.sim().world.tick, ("rot_books".into(), e))) }
                if let Some(f) = look(&s, i).or_else(|| steam.check(&s, true)).or_else(|| landing.check(&s)).or_else(|| paid.check(&s, true)).or_else(|| spills.check(s.bodies())) { return Err(fail(i, s.sim().world.tick, f)) }
            }
            meet(&s);
            hashes.push(s.sim().hash());
        }
        if let Some(n) = needs.iter().find(|n| !n.1) {
            return Err(fail(sc.actions.len().saturating_sub(1), s.sim().world.tick, ("scene_gone".into(), format!("{} stayed 0: this scene no longer shows its problem", n.0.name()))));
        }
        // (Not for bare hash lists, which compare builds.)
        let reloaded = opts.every_tick && check_reload(&mut s).map_err(|f| fail(sc.actions.len().saturating_sub(1), s.sim().world.tick, f))?;
        Ok((Outcome { hashes, ticks, spills, reloaded, slowest, in_new_matter }, frost))
    }));
    match r {
        Ok(r) => r,
        Err(p) => {
            let msg = p.downcast_ref::<String>().cloned().or_else(|| p.downcast_ref::<&str>().map(|s| s.to_string())).unwrap_or_default();
            let from = PANICKED_IN.lock().ok().and_then(|mut p| p.take()).map(|p| format!(", in {p}")).unwrap_or_default();
            Err(Failure { action: action.get(), tick: tick.get(), kind: "panic".into(), detail: msg + &from })
        }
    }
}

/// [`run`] on one thread and on all, and the hashes compared after every
/// action. Natively only (the browser build compares against these).
pub fn run_both(sc: &Scenario, opts: &Opts) -> Result<Outcome, Failure> {
    let (o, frost) = run_both_past_frost(sc, opts)?;
    frost.map_or(Ok(o), Err)
}

/// [`run_both`], carrying on past frost as [`run_past_frost`] does.
pub fn run_both_past_frost(sc: &Scenario, opts: &Opts) -> Result<(Outcome, Option<Failure>), Failure> {
    let (one, frost) = run_past_frost(sc, &Opts { threads: 1, ..*opts })?;
    if !cfg!(feature = "parallel") { return Ok((one, frost)) }
    // (Timed on one thread only.)
    let (all, _) = run_past_frost(sc, &Opts { threads: 0, timed: false, ..*opts })?;
    if let Some(i) = one.hashes.iter().zip(&all.hashes).position(|(a, b)| a != b) {
        return Err(Failure { action: i, tick: 0, kind: "thread_hash".into(), detail: format!("1 thread {:016x}, all {:016x}", one.hashes[i], all.hashes[i]) });
    }
    Ok((Outcome { slowest: one.slowest, ..all }, frost))
}

// ---------------------------------------------------------------- shrinker

/// What a failure says, without its numbers or where it was, for a kind that
/// covers several faults: a piece asleep 50 mm inside another shrank to one
/// that is 10.8 mm into something (host p2 seed 5003557).
pub fn form(f: &Failure) -> (String, String) {
    let says = if f.kind == "deep_sleep" { f.detail.split([',', ':']).next().unwrap_or("").split(' ').filter(|w| !w.contains(|c: char| c.is_ascii_digit())).collect::<Vec<_>>().join(" ") } else { String::new() };
    (f.kind.clone(), says)
}

/// Does `sc` still fail the same way?
fn same(sc: &Scenario, as_was: &(String, String), opts: &Opts) -> Option<Failure> {
    let r = if as_was.0 == "thread_hash" { run_both(sc, opts) } else { run(sc, opts) };
    match r { Err(f) if form(&f) == *as_was => Some(f), _ => None }
}

/// Smaller versions of one action, smallest first.
fn smaller(a: Action) -> Vec<Action> {
    match a {
        Action::Step(n) if n > 1 => vec![Action::Step(1), Action::Step(n / 2), Action::Step(n - 1)],
        Action::Grow(d) if d > 1 => [1, 7, 30, 91].into_iter().filter(|&v| v < d).map(Action::Grow).collect(),
        Action::Rot(s) if s > 3_600 => [3_600, 86_400, 7 * 86_400, 91 * 86_400].into_iter().filter(|&v| v < s).map(Action::Rot).collect(),
        Action::Heat { x, y, dz, joules, ticks } if ticks > 1 => vec![Action::Heat { x, y, dz, joules, ticks: 1 }, Action::Heat { x, y, dz, joules, ticks: ticks / 2 }],
        Action::Put { x, y, dz, size, fill, temp_c } if size != [1, 1, 1] => vec![Action::Put { x, y, dz, size: [1, 1, 1], fill, temp_c }],
        Action::Walk { x, y, run: true } => vec![Action::Walk { x, y, run: false }],
        _ => vec![],
    }
}

fn smaller_scenes(s: Scene) -> Vec<Scene> {
    let mut v = Vec::new();
    match s {
        Scene::Ground { nx, ny, nz, seed } => {
            if nx > 8 { v.push(Scene::Ground { nx: 8.max(nx / 2), ny, nz, seed }); v.push(Scene::Ground { nx: nx - 8, ny, nz, seed }) }
            if ny > 8 { v.push(Scene::Ground { nx, ny: 8.max(ny / 2), nz, seed }); v.push(Scene::Ground { nx, ny: ny - 8, nz, seed }) }
            if nz > 8 { v.push(Scene::Ground { nx, ny, nz: nz - 8, seed }) }
            if seed != 1 { v.push(Scene::Ground { nx, ny, nz, seed: 1 }) }
        }
        Scene::Campfire { n, nz, seed } => {
            v.push(Scene::Ground { nx: n, ny: n, nz, seed });
            if n > 16 { v.push(Scene::Campfire { n: n - 8, nz, seed }) }
        }
        Scene::Valley { metres, seed } => {
            let n = (metres * CELLS_PER_M).min(64);
            v.push(Scene::Ground { nx: n, ny: n, nz: 32, seed });
            if metres > 8 { v.push(Scene::Valley { metres: metres - 4, seed }) }
        }
    }
    v
}

/// The longest one shrink may take: a slow valley scenario (a minute a play)
/// would otherwise hold up new seeds for hours. What it has by then is kept.
pub const SHRINK_TIME: std::time::Duration = std::time::Duration::from_secs(600);

/// Cut `sc` (which fails as `f`) down: drop actions (delta debugging over
/// the list, Zeller & Hildebrandt 2002), then shrink each action, then the
/// box, until nothing smaller still fails the same way. Stops early after
/// `budget` runs or [`SHRINK_TIME`].
pub fn shrink(sc: &Scenario, f: &Failure, opts: &Opts, budget: usize) -> (Scenario, Failure) {
    let as_was = form(f);
    let mut best = sc.clone();
    let mut fail = f.clone();
    let mut runs = 0usize;
    let began = std::time::Instant::now();
    let tryit = |cand: Scenario, best: &mut Scenario, fail: &mut Failure, runs: &mut usize| -> bool {
        if *runs >= budget || began.elapsed() > SHRINK_TIME { return false }
        *runs += 1;
        if let Some(g) = same(&cand, &as_was, opts) { *best = cand; *fail = g; true } else { false }
    };
    // 1. Nothing after the failing action matters.
    if fail.action != usize::MAX && fail.action + 1 < best.actions.len() {
        let mut c = best.clone();
        c.actions.truncate(fail.action + 1);
        tryit(c, &mut best, &mut fail, &mut runs);
    }
    loop {
        let before = best.clone();
        // 2. ddmin over the action list.
        let mut chunk = best.actions.len().div_ceil(2).max(1);
        loop {
            let mut i = 0;
            while i < best.actions.len() {
                let mut c = best.clone();
                let end = (i + chunk).min(c.actions.len());
                c.actions.drain(i..end);
                if !tryit(c, &mut best, &mut fail, &mut runs) { i += chunk }
            }
            if chunk == 1 { break }
            chunk = chunk.div_ceil(2);
        }
        // 3. Each action smaller.
        for i in 0..best.actions.len() {
            if i >= best.actions.len() { break }
            for a in smaller(best.actions[i]) {
                let mut c = best.clone();
                c.actions[i] = a;
                if tryit(c, &mut best, &mut fail, &mut runs) { break }
            }
        }
        // 4. A smaller, plainer box.
        for s in smaller_scenes(best.scene) {
            let c = Scenario { scene: s, actions: best.actions.clone() };
            if tryit(c, &mut best, &mut fail, &mut runs) { break }
        }
        // 5. Fewer ticks at the end.
        if fail.action != usize::MAX && fail.action + 1 < best.actions.len() {
            let mut c = best.clone();
            c.actions.truncate(fail.action + 1);
            tryit(c, &mut best, &mut fail, &mut runs);
        }
        if best == before || runs >= budget || began.elapsed() > SHRINK_TIME { break }
    }
    (best, fail)
}

/// A native test that plays `sc` and fails while the bug is there.
pub fn test_source(name: &str, sc: &Scenario, f: &Failure, commit: &str) -> String {
    format!(
        "/// WO31 repro: {kind} ({detail_short}). Found at fractured-valley {commit}.\n/// Fails until the bug is fixed; never loosen or skip it.\n#[test]\nfn {name}() {{\n    let sc = fv_soak::Scenario::parse(r#\"\n{text}\"#).unwrap();\n    if let Err(f) = fv_soak::run(&sc, &fv_soak::Opts::default()) {{ panic!(\"{{f:?}}\") }}\n}}\n",
        kind = f.kind,
        detail_short = f.detail.chars().take(100).collect::<String>().replace('\n', " "),
        text = sc.to_text(),
    )
}

// ---------------------------------------------------------------- builds compared

/// One line per seed: the seed, then the hash after every action (comma
/// separated), or the failure's kind. Checks run after each action only
/// (no per-tick checks, no floats), on one thread, so native and wasm32
/// can be compared line for line.
pub fn seed_hashes(from: u64, to: u64, short: bool) -> String {
    let prof = if short { Profile::SHORT } else { Profile::SOAK };
    let fast = Opts { every_tick: false, floats: false, threads: 1, timed: true };
    let mut out = String::new();
    for seed in from..to {
        let sc = generate(seed, prof);
        match run(&sc, &fast) {
            Ok(o) => writeln!(out, "{seed}\t{}", o.hashes.iter().map(|h| format!("{h:016x}")).collect::<Vec<_>>().join(",")),
            Err(f) => writeln!(out, "{seed}\tFAIL {} at action {} tick {}", f.kind, f.action as i64, f.tick),
        }.unwrap();
    }
    out
}

/// [`seed_hashes`] from JavaScript (the wasm32 build, under Node).
#[cfg(target_arch = "wasm32")]
#[wasm_bindgen::prelude::wasm_bindgen]
pub fn wasm_seed_hashes(from: u32, to: u32, short: bool) -> String { seed_hashes(from as u64, to as u64, short) }

// ---------------------------------------------------------------- known failures

/// A filed bug the soak still hits (`known-failures.tsv`).
#[derive(Clone, Debug)]
pub struct Known { pub test: String, pub kind: String, pub contains: Vec<String>, pub owner: String, pub repro: String, pub bug: String, pub filed: String }

/// The known-failure list, compiled in.
pub fn known() -> Vec<Known> {
    include_str!("../known-failures.tsv").lines().filter(|l| !l.starts_with('#') && !l.trim().is_empty()).filter_map(|l| {
        let c: Vec<&str> = l.split('\t').collect();
        (c.len() >= 7).then(|| Known { test: c[0].into(), kind: c[1].into(), contains: c[2].split('|').map(String::from).collect(), owner: c[3].into(), repro: c[4].into(), bug: c[5].into(), filed: c[6].into() })
    }).collect()
}

/// The filed bug a failure is, if any.
pub fn known_match<'a>(f: &Failure, list: &'a [Known]) -> Option<&'a Known> {
    list.iter().find(|k| k.kind == f.kind && k.contains.iter().all(|c| match c.strip_prefix('!') { Some(no) => !f.detail.contains(no), None => f.detail.contains(c.as_str()) }))
}

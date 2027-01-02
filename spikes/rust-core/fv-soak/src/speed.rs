//! The nightly speed check (brief 27, lead 1 Jan): a few set scenes in a
//! generated valley (50 m unless named), each from a fixed seed, with the
//! work each tick does counted (the same on every machine) and its time measured beside a fixed sum timed
//! on the same machine (so a slow machine doesn't read as a slow game).
//!
//! Work, per scene, the most in any tick: level bricks (the coarse flow's
//! slots, where row 151's runaway showed), bricks held in the world (its
//! index), and of those the fine ones (held at 10 cm). Each has a hard limit (`ci/speed/limits.tsv`); a scene that passes
//! one stops there and fails (or is known, with its row and owner). Packets
//! traced and ground columns made aren't counted: the engine keeps no count
//! of either on the CPU.
//!
//! Time: each tick's milliseconds, their median and worst, and the median
//! over the fixed sum's milliseconds (`ratio`). Against last week's ratio
//! (`ci/speed/baseline.tsv`): a warning at 1.3 times, a failure at 2.

use fv_body::body::Build;
use fv_body::wild::Posture;
use fv_core::substance::{KINDLING, STONE, WOOD};
use fv_wasm::sandbox::Sandbox;
use std::time::Instant;

use crate::Scene;

/// Ticks a second (50 ms a tick).
const TPS: u32 = 20;

/// One scene: its name, game minutes, and how it is laid out (in the valley
/// built from seed 1, about a spot near its middle).
pub struct SpeedScene {
    pub name: &'static str,
    /// The valley's size (m).
    pub metres: u16,
    pub minutes: f64,
    pub lay: fn(&mut Sandbox, [i32; 3]),
    /// Done before each tick (its number from 0), such as a flame held to a cell.
    pub each: fn(&mut Sandbox, [i32; 3], u32),
}

/// What a scene did.
#[derive(Clone, Debug, Default)]
pub struct Measured {
    pub name: String,
    pub ticks: u32,
    pub level_most: usize,
    pub held_most: usize,
    /// The most fine bricks (held at 10 cm) in any tick.
    pub awake_most: usize,
    pub median_ms: f64,
    pub worst_ms: f64,
    pub sum_ms: f64,
    /// Why it stopped early (a work limit passed, or the wall clock).
    pub stopped: Option<String>,
}

impl Measured {
    pub fn ratio(&self) -> f64 { self.median_ms / self.sum_ms }
    pub fn tsv(&self, commit: &str) -> String {
        format!("{commit}\t{}\t{}\t{}\t{}\t{}\t{:.3}\t{:.2}\t{:.2}\t{:.4}\t{}", self.name, self.ticks, self.level_most, self.held_most, self.awake_most, self.median_ms, self.worst_ms, self.sum_ms, self.ratio(), self.stopped.as_deref().unwrap_or("-"))
    }
}

/// The ground's top cell under (x, y), and the cell above it.
fn on_ground(s: &Sandbox, x: i32, y: i32) -> [i32; 3] { [x, y, s.ground(x, y) + 1] }

fn person(s: &mut Sandbox, at: [i32; 3], posture: Option<Posture>) -> u64 { s.place_build(at[0] as i64, at[1] as i64, at[2] as i64, Build::MAN, posture) }

fn wood_pile(s: &mut Sandbox, c: [i32; 3]) {
    // A 40 cm square of kindling, wood over it.
    let g = on_ground(s, c[0], c[1]);
    let _ = s.put_box(g[0], g[1], g[2], g[0] + 3, g[1] + 3, g[2], "solid", KINDLING, true, 0, 15.0);
    let _ = s.put_box(g[0], g[1], g[2] + 1, g[0] + 3, g[1] + 3, g[2] + 1, "solid", WOOD, true, 0, 15.0);
}

fn light_pile(s: &mut Sandbox, c: [i32; 3], t: u32) {
    // Lit at four points: a flame held to each for 3 s, 500 J a
    // tick, as the sandbox's ignite tool does.
    if t >= 60 { return }
    let g = on_ground(s, c[0], c[1]);
    for (dx, dy) in [(0, 0), (2, 1), (1, 3), (3, 2)] { s.heat(g[0] + dx, g[1] + dy, g[2] - 2, 500); }
}

const NONE: fn(&mut Sandbox, [i32; 3], u32) = |_, _, _| {};

/// The scenes, in the order they run.
pub fn scenes() -> Vec<SpeedScene> {
    vec![
        SpeedScene { name: "empty", metres: 50, minutes: 1.0, lay: |_, _| {}, each: NONE },
        SpeedScene { name: "person-standing", metres: 50, minutes: 3.0, lay: |s, c| { let g = on_ground(s, c[0], c[1]); person(s, g, None); }, each: NONE },
        SpeedScene { name: "ten-deer-lying", metres: 50, minutes: 3.0, lay: |s, c| {
            for k in 0..10 {
                let g = on_ground(s, c[0] + 4 * (k % 5), c[1] + 6 * (k / 5));
                s.place_build(g[0] as i64, g[1] as i64, g[2] as i64, Build::DEER, Some(Posture::Bedded));
            }
        }, each: NONE },
        SpeedScene { name: "walker", metres: 50, minutes: 2.0, lay: |s, c| { let g = on_ground(s, c[0], c[1]); person(s, g, None); s.walk_to(c[0] + 150, c[1], false); }, each: NONE },
        SpeedScene { name: "campfire", metres: 50, minutes: 2.0, lay: wood_pile, each: light_pile },
        // The campfire's kindling and wood, never lit: what placing them alone costs.
        SpeedScene { name: "unlit-wood", metres: 50, minutes: 2.0, lay: wood_pile, each: NONE },
        // The same two in the smallest valley, where they stay still (1 Jan), and the campfire in the page's 100 m one.
        SpeedScene { name: "campfire-16m", metres: 16, minutes: 2.0, lay: wood_pile, each: light_pile },
        SpeedScene { name: "unlit-wood-16m", metres: 16, minutes: 2.0, lay: wood_pile, each: NONE },
        SpeedScene { name: "campfire-100m", metres: 100, minutes: 2.0, lay: wood_pile, each: light_pile },
        SpeedScene { name: "one-stone", metres: 50, minutes: 2.0, lay: |s, c| {
            // One 10 cm block of stone at air temperature, put on the ground as a player would.
            let g = on_ground(s, c[0], c[1]);
            let _ = s.put_box(g[0], g[1], g[2], g[0], g[1], g[2], "solid", STONE, true, 0, 15.0);
        }, each: NONE },
        SpeedScene { name: "hot-ground", metres: 50, minutes: 1.0, lay: |s, c| {
            // Row 155's repro: what a burnt-out campfire leaves, a 40 cm patch
            // of stone 10 cm deep at 150 °C, with no fire.
            let g = on_ground(s, c[0], c[1]);
            let _ = s.put_box(g[0], g[1], g[2] - 1, g[0] + 3, g[1] + 3, g[2] - 1, "solid", STONE, true, 0, 150.0);
        }, each: NONE },
        SpeedScene { name: "far-hut-sitter", metres: 50, minutes: 2.0, lay: |s, c| {
            // A stone hut 1.2 m square on four posts, roofed, 25 m off, someone sitting in it.
            let (x, y) = (c[0] + 250, c[1] - 100);
            let g = on_ground(s, x, y);
            for (dx, dy) in [(0, 0), (11, 0), (0, 11), (11, 11)] { let _ = s.put_box(x + dx, y + dy, g[2], x + dx, y + dy, g[2] + 19, "solid", STONE, true, 0, 15.0); }
            let _ = s.put_box(x, y, g[2] + 20, x + 11, y + 11, g[2] + 20, "solid", STONE, true, 0, 15.0);
            person(s, on_ground(s, x + 6, y + 6), Some(Posture::Sit));
        }, each: NONE },
    ]
}

/// A fixed sum (integer mixing), its milliseconds on this machine: the best
/// of three.
pub fn fixed_sum_ms() -> f64 {
    let mut best = f64::MAX;
    for _ in 0..3 {
        let t = Instant::now();
        let mut x: u64 = 0x9E37_79B9_7F4A_7C15;
        for i in 0..40_000_000u64 { x ^= x >> 31; x = x.wrapping_mul(0xBF58_476D_1CE4_E5B9).wrapping_add(i); }
        std::hint::black_box(x);
        best = best.min(t.elapsed().as_secs_f64() * 1e3);
    }
    best
}

/// A work limit: the most of each count in any tick.
#[derive(Clone, Copy, Debug)]
pub struct Limit { pub level: usize, pub held: usize, pub awake: usize }

/// Runs one scene in a fresh valley (50 m, seed 1) until its minutes are up,
/// a work limit is passed, or `wall_s` seconds go by.
pub fn run_scene(sc: &SpeedScene, limit: Limit, sum_ms: f64, wall_s: f64) -> Measured {
    let mut s = crate::start(Scene::Valley { metres: sc.metres, seed: 1 }).expect("the valley");
    // Settle the fresh valley first, as the engine's probe does.
    s.step(40);
    let w = &s.sim().world;
    let c = [(w.nx / 2) as i32 - 40, (w.ny / 2) as i32, 0];
    (sc.lay)(&mut s, c);
    let mut m = Measured { name: sc.name.into(), sum_ms, ..Default::default() };
    let mut times = Vec::new();
    let start = Instant::now();
    let ticks = (sc.minutes * 60.0 * TPS as f64) as u32;
    // FV_SPEED_TRACE=<scene>: a line a second of the scene's time, to find
    // where a slow scene's work comes from.
    let trace = std::env::var("FV_SPEED_TRACE").map_or(false, |v| v == sc.name);
    let (mut sec_ms, mut sec_worst, mut worst_at) = (0.0f64, 0.0f64, (0u32, 0.0f64));
    if trace { eprintln!("second\ttick\tlevel\theld\tfine\tburning\tlit\tms_sum\tms_worst"); }
    for _ in 0..ticks {
        (sc.each)(&mut s, c, m.ticks);
        let t = Instant::now();
        s.step(1);
        let ms = t.elapsed().as_secs_f64() * 1e3;
        times.push(ms);
        m.ticks += 1;
        if ms > worst_at.1 { worst_at = (m.ticks, ms); }
        sec_ms += ms; sec_worst = sec_worst.max(ms);
        let sim = s.sim();
        let lv = sim.levels.as_ref();
        let level = lv.map_or(0, |lv| lv.flow.slots.keys.len());
        let keys = &sim.world.index.keys;
        let held = keys.len();
        let awake = lv.map_or(held, |lv| keys.iter().filter(|k| !lv.is_coarse_key(**k)).count());
        if trace && m.ticks % TPS as u32 == 0 {
            let cells = &sim.world.cells;
            let burning = cells.iter().filter(|c| c.lit || c.front > 0).count();
            let lit = cells.iter().filter(|c| c.lit).count();
            eprintln!("{}\t{}\t{level}\t{held}\t{awake}\t{burning}\t{lit}\t{sec_ms:.1}\t{sec_worst:.1}", m.ticks / TPS as u32, m.ticks);
            sec_ms = 0.0; sec_worst = 0.0;
        }
        m.level_most = m.level_most.max(level);
        m.held_most = m.held_most.max(held);
        m.awake_most = m.awake_most.max(awake);
        let over = [("level bricks", level, limit.level), ("bricks held", held, limit.held), ("fine bricks", awake, limit.awake)].into_iter().find(|(_, n, l)| n > l);
        if let Some((what, n, l)) = over { m.stopped = Some(format!("{what} {n} over {l} at tick {}", m.ticks)); break }
        if start.elapsed().as_secs_f64() > wall_s { m.stopped = Some(format!("wall clock at tick {}", m.ticks)); break }
    }
    if trace { eprintln!("worst tick {} at {:.1} ms", worst_at.0, worst_at.1); }
    times.sort_by(|a, b| a.total_cmp(b));
    m.median_ms = times.get(times.len() / 2).copied().unwrap_or(0.0);
    m.worst_ms = times.last().copied().unwrap_or(0.0);
    m
}

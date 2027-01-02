//! Times the generated valley's tick on the CPU, and again with the phases
//! `fv-gpu` has for it on the graphics card, the two worlds side by side:
//! the same valley, the same ticks, their hashes compared after each. Runs
//! natively (`src/main.rs`) and on a web page (`web/`, see `page`), with the
//! same table from both.

pub mod scenes;
#[cfg(target_arch = "wasm32")]
mod page;

use fv_core::checkpoint;
use fv_core::sim::{PhaseClock, Sim};
use fv_gpu::levels::GpuLevels;
use fv_gpu::pool::{PoolDiffusion, Traffic};
use fv_gpu::wait::Instant;
use scenes::Scene;
use std::fmt::Write;

/// The tick's phases as the clock names them, then what no phase counts, and the whole.
const ROWS: usize = PhaseClock::NAMES.len() + 2;

/// What the card may do of a tick, as far as its counts can tell apart (the
/// reaction goes where carrying does).
pub const PARTS: [&str; 4] = ["diffusion", "flow", "carrying and reaction", "light"];

/// Each row's time in one tick, ms.
type Tick = [f64; ROWS];

/// What timing one valley gave.
pub struct Timed {
    pub scene: Scene,
    /// Each tick timed, on the CPU alone; and those the card had a part in.
    pub cpu: Vec<Tick>,
    pub gpu: Vec<Tick>,
    /// Most bricks held, and most of them refined.
    pub bricks: [usize; 2],
    pub windows: usize,
    /// The first tick with the card, not counted above: it builds the
    /// shaders and sends the whole pool. (Nor is a later one that builds some.)
    pub first: f64,
    /// Crossed in the ticks counted.
    pub traffic: Traffic,
    /// Ticks the CPU did each of [`PARTS`] in, for all that the card was there.
    pub on_cpu: [u64; PARTS.len()],
    /// Ticks it did any of them in, and ticks it did them all in.
    pub some: u64,
    pub whole: u64,
    /// Phases given back to it for other reasons than room (`GpuLevels::given_back`).
    pub given_back: u64,
    pub room: usize,
    /// The first tick after which the two worlds differed, if any did.
    pub differs: Option<u64>,
    pub hash: u64,
    /// The card, and what it allows.
    pub card: String,
}

/// The time each row took since `was`, given the whole tick's.
fn row(sim: &Sim, was: &PhaseClock, whole: f64) -> Tick {
    let mut r = [0.0; ROWS];
    for (k, v) in r.iter_mut().take(PhaseClock::NAMES.len()).enumerate() { *v = (sim.clock.ns[k] - was.ns[k]) as f64 / 1e6 }
    r[ROWS - 2] = (whole - r.iter().sum::<f64>()).max(0.0);
    r[ROWS - 1] = whole;
    r
}

fn ms(t0: Instant) -> f64 { t0.elapsed().as_secs_f64() * 1e3 }

/// Once this long has gone on a valley's ticks, ms, and [`ENOUGH`] are
/// timed, the rest are left out: a slow phone gets its table too.
const LONG: f64 = 90_000.0;
const ENOUGH: usize = 5;

/// Times one valley, saying how far it is as it goes. Why not, if there is
/// no card to run it on.
pub async fn time(scene: &Scene, say: impl AsyncFnMut(String)) -> Result<Timed, String> { time_on(scene, say, |_| ()).await }

/// The same on a card that `limit` has taken something from: for tests.
pub async fn time_on(scene: &Scene, mut say: impl AsyncFnMut(String), limit: impl FnOnce(&mut GpuLevels)) -> Result<Timed, String> {
    let name = scene.name;
    say(format!("{name}: making the valley")).await;
    let bytes = checkpoint::export(&scenes::build(scene));
    // Both start from the same save, so neither has anything at hand.
    let (mut a, mut b) = (checkpoint::import(&bytes), checkpoint::import(&bytes));
    drop(bytes);
    say(format!("{name}: asking for the graphics card")).await;
    let mut gpu = GpuLevels::new(PoolDiffusion::sparse_later(&b.world).await?);
    limit(&mut gpu);
    let (info, l) = (&gpu.pool.adapter_info, gpu.pool.device.limits());
    // (A page isn't told the card's name here: it asks the browser itself.)
    let name_of = if info.name.is_empty() { String::new() } else { format!("card: {} ({:?}, {:?})\n", info.name, info.device_type, info.backend) };
    let card = format!("{name_of}asked for: {} MB a buffer, {} MB a binding: room for {} bricks", l.max_buffer_size >> 20, l.max_storage_buffer_binding_size >> 20, gpu.pool.max_slots);
    let mut o = Timed { scene: *scene, cpu: Vec::new(), gpu: Vec::new(), bricks: [0; 2], windows: 0, first: 0.0, traffic: Traffic::default(), on_cpu: [0; PARTS.len()], some: 0, whole: 0, given_back: 0, room: gpu.pool.max_slots, differs: None, hash: 0, card };
    let begun = Instant::now();
    for t in 0..=scene.ticks {
        if o.cpu.len() >= ENOUGH && ms(begun) > LONG { break }
        say(if t == 0 { format!("{name}: building the shaders (a minute or more, the first time)") } else { format!("{name}: tick {t} of {}", scene.ticks) }).await;
        let (was, t0) = (a.clock.clone(), Instant::now());
        a.step();
        let cpu = row(&a, &was, ms(t0));
        let (did, lit, built, from) = ([gpu.done[0], gpu.flows, gpu.done[1]], gpu.lit, gpu.pool.built(), gpu.pool.traffic);
        let (was, t0) = (b.clock.clone(), Instant::now());
        gpu.step(&mut b).await;
        let whole = ms(t0);
        if t == 0 { o.first = whole } else { o.cpu.push(cpu) }
        // (Light: some windows may go to the one and some to the other.)
        let left = [gpu.done[0] == did[0], gpu.flows == did[1], gpu.done[1] == did[2], gpu.lit[1] > lit[1] || gpu.lit[0] == lit[0]];
        for (n, l) in o.on_cpu.iter_mut().zip(left) { *n += l as u64 }
        o.whole += (left[..3] == [true; 3] && gpu.lit[0] == lit[0]) as u64;
        o.given_back = gpu.given_back.iter().flatten().sum();
        if left.contains(&true) { o.some += 1 } else if t > 0 && gpu.pool.built() == built {
            o.gpu.push(row(&b, &was, whole));
            let to = gpu.pool.traffic;
            o.traffic = Traffic { up: o.traffic.up + to.up - from.up, back: o.traffic.back + to.back - from.back, waits: o.traffic.waits + to.waits - from.waits };
        }
        let lv = b.levels.as_ref().expect("levels");
        o.bricks[0] = o.bricks[0].max(b.world.bricks());
        o.bricks[1] = o.bricks[1].max(lv.is_coarse.iter().filter(|&&c| !c).count());
        o.windows = o.windows.max(lv.windows.len());
        o.hash = b.hash();
        if a.hash() != o.hash { o.differs = Some(t + 1); break }
    }
    // (Or the clocks tell their own means as they go.)
    (a.clock.ticks, b.clock.ticks) = (0, 0);
    gpu.pool.device.destroy();
    Ok(o)
}

/// Times one valley on the CPU alone, and gives its table: for a device
/// whose card stopped in it.
pub async fn time_cpu(scene: &Scene, mut say: impl AsyncFnMut(String)) -> String {
    let name = scene.name;
    say(format!("{name}, the processor alone: making the valley")).await;
    let mut a = checkpoint::import(&checkpoint::export(&scenes::build(scene)));
    let (mut ticks, begun) = (Vec::new(), Instant::now());
    // (The first has nothing at hand, so it isn't counted: as in [`time`].)
    for t in 0..=scene.ticks {
        if ticks.len() >= ENOUGH && ms(begun) > LONG { break }
        say(format!("{name}, the processor alone: tick {t} of {}", scene.ticks)).await;
        let (was, t0) = (a.clock.clone(), Instant::now());
        a.step();
        let cpu = row(&a, &was, ms(t0));
        if t > 0 { ticks.push(cpu) }
    }
    a.clock.ticks = 0; // (Or it tells its means as it goes.)
    let mut o = String::new();
    writeln!(o, "{name}, THE PROCESSOR ALONE: {} ticks", ticks.len()).unwrap();
    writeln!(o, "ms a tick   median  worst").unwrap();
    for (k, name) in names().enumerate() {
        let [m, w] = median_worst(&ticks, k);
        writeln!(o, "{name:<10} {m:>7} {w:>6}").unwrap();
    }
    o
}

/// What each row is called in the tables.
fn names() -> impl Iterator<Item = &'static str> {
    PhaseClock::NAMES.iter().map(|&s| match s { "diffuse" => "diffusion", "advect" => "carrying", "react" => "reaction", "radiate" => "light", "structure+bodies" => "structure", "other" => "coarse", s => s }).chain(["the rest", "WHOLE TICK"])
}

/// A column's median and worst, or dashes with no ticks.
fn median_worst(ticks: &[Tick], k: usize) -> [String; 2] {
    let mut v: Vec<f64> = ticks.iter().map(|t| t[k]).collect();
    v.sort_by(f64::total_cmp);
    match v.len() { 0 => ["-".into(), "-".into()], n => [time_of((v[(n - 1) / 2] + v[n / 2]) / 2.0), time_of(v[n - 1])] }
}

/// A time to a tenth of a millisecond, or to the millisecond from a second on.
fn time_of(v: f64) -> String { if v < 999.95 { format!("{v:.1}") } else { thousands(v.round() as u64) } }

fn thousands(n: u64) -> String {
    let s = n.to_string();
    let mut o = String::new();
    for (i, c) in s.chars().enumerate() { if i > 0 && (s.len() - i) % 3 == 0 { o.push(',') } o.push(c) }
    o
}

impl Timed {
    pub fn same(&self) -> bool { self.differs.is_none() }

    /// Whether the card did all it may of every tick. (Where the CPU did a
    /// part, that part is the CPU compared with itself.)
    pub fn all_on_card(&self) -> bool { self.some == 0 }

    /// Whether it did anything at all: if not, nothing was compared.
    pub fn any_on_card(&self) -> bool { self.whole < self.cpu.len() as u64 + 1 }

    /// The valley's table, narrow enough for a phone.
    pub fn text(&self) -> String {
        let mut o = String::new();
        let n = self.gpu.len().max(1) as u64;
        let sc = &self.scene;
        writeln!(o, "{}: {} m across, {} bricks ({} fine), windows: {}", sc.name, sc.wide * 8 / 10, thousands(self.bricks[0] as u64), thousands(self.bricks[1] as u64), self.windows).unwrap();
        writeln!(o, "ms a tick     CPU alone     with the card").unwrap();
        writeln!(o, "            median  worst   median   worst").unwrap();
        for (k, name) in names().enumerate() {
            let ([a, b], [c, d]) = (median_worst(&self.cpu, k), median_worst(&self.gpu, k));
            writeln!(o, "{name:<10} {:>7} {:>6}  {:>7} {:>7}", a, b, c, d).unwrap();
        }
        // (The card's clock can't tell apart what runs in one go.)
        writeln!(o, "(the card does diffusion, flow, carrying and\nreaction in one go: all under diffusion)").unwrap();
        writeln!(o, "a tick: sent {} KB, back {} KB, waits {:.1}", thousands(self.traffic.up / n / 1_000), thousands(self.traffic.back / n / 1_000), self.traffic.waits as f64 / n as f64).unwrap();
        writeln!(o, "first tick with the card: {} ms (not counted)", thousands(self.first as u64)).unwrap();
        let ticks = self.cpu.len() as u64 + 1;
        if self.some > 0 {
            writeln!(o, "NOT ALL ON THE CARD. Of {ticks} ticks the CPU did").unwrap();
            for (part, n) in PARTS.iter().zip(self.on_cpu).filter(|(_, n)| *n > 0) { writeln!(o, "  {part} in {n}").unwrap() }
            writeln!(o, "{}", match self.given_back {
                0 => format!("for want of room on the card (at most {} bricks);", thousands(self.room as u64)),
                n => format!("for want of room on the card (at most {} bricks),\nor ({n} times) as a cell held more gas or the wind\nblew harder than the card counts;", thousands(self.room as u64)),
            }).unwrap();
            writeln!(o, "the card's columns leave those ticks out").unwrap();
        }
        match self.differs {
            None if !self.any_on_card() => writeln!(o, "NOTHING COMPARED: the card did none of it ({:016x})", self.hash),
            None if self.whole > 0 => writeln!(o, "SAME WORLD after each tick it had a part in\n({} of {ticks}): {:016x}", ticks - self.whole, self.hash),
            None => writeln!(o, "SAME WORLD after each of {ticks} ticks: {:016x}", self.hash),
            Some(t) => writeln!(o, "THE WORLDS DIFFER after tick {t}: card {:016x}", self.hash),
        }.unwrap();
        o
    }
}

/// What the page and the program end with: whether the worlds were the same
/// in every valley, and whether the card did all of every one, or any of one.
pub fn last_words(same: bool, all: bool, any: bool) -> &'static str {
    match (same, all, any) {
        (false, ..) => "NOT THE SAME: see above.",
        (_, true, _) => "ALL THE SAME: the card and the processor agreed throughout.",
        (_, _, true) => "The same wherever the card had a part. The processor did some of it: see above.",
        _ => "NOTHING COMPARED: the card had no part in it. See above.",
    }
}

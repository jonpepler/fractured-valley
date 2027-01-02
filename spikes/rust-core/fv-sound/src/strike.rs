//! One landing: what sounds when a piece comes to the ground.
//!
//! Real pieces aren't straight and don't land level, so a landing is a run
//! of blows: one corner, then the far end slapping down, then a rattle to
//! rest. It is stepped through here, from the first touch until the piece
//! lies still, and what comes of it is a list of [`Hit`]s. (The engine's own
//! piece lands and stays; this fine motion is only for the ear, and changes
//! nothing in the world.)
//!
//! Four things each blow does, from the piece's and the ground's own numbers:
//! 1. **How long it lasts.** Hertz's spring at each corner that touches,
//!    which yields where the softer party crushes. A long contact is a soft hammer: it can't excite pitches much
//!    above 1/(2T), so soil dulls and speed brightens.
//! 2. **Which modes ring.** Each mode takes the blow by how far it moves
//!    where the blow lands ([`crate::modes`]).
//! 3. **How fast they die.** The material's own loss, what they radiate,
//!    and what leaks into the ground it now lies on.
//! 4. **What isn't ringing.** The piece stops dead and pushes the air (the
//!    click), and the ground gives (the thump).
//!
//! **Flesh lands by the same rules.** A foot, a hoof or a falling body is a piece
//! with nothing in it to ring and a soft [`Pad`] under it ([`Landing::soft`]):
//! the pad and the ground take the push one behind the other, and all the rest
//! (what the ground gives, what cracks, what stops and what dips) is the
//! same code as for a stone.
//!
//! Like the modes, worked out with + − × ÷ √ only and rounded to integers.

use crate::ground::{Ground, Pack};
use crate::material::Material;
use crate::modes::{Ring, TAU};
use crate::slab::{fewer, Note, Slab};
use std::rc::Rc;

/// Air: density kg/m³, speed of sound m/s.
const RHO: f64 = 1.2;
const C: f64 = 343.0;
const PI: f64 = TAU / 2.0;
const G: f64 = 9.806_65;
/// How fast a piece's bounce on soft ground dies, of critical ([`Strike::thump`]).
pub const SWAY: f64 = 0.3;

/// One ringing mode as heard.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Partial {
    /// Pitch, tenths of a hertz.
    pub dhz: u32,
    /// Energy lost a second, as a rate (1/s): it falls to 1/e in 1/rate.
    pub rate: u32,
    /// Sound energy it gives off in all, pJ.
    pub pj: i64,
}

/// One push of the air: how long, µs, and pJ. The click is a single cycle; the
/// thump goes on, each half swing as long and weaker.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub struct Pulse {
    pub us: u32,
    /// How long the flow of air takes to build (the thump's), µs.
    pub rise_us: u32,
    pub pj: i64,
}

/// Something loose cracking as it is squashed: for how long, µs, how much, pJ,
/// in how many cracks, and about how high, Hz.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub struct Crunch { pub us: u32, pub pj: i64, pub cracks: u32, pub hz: u32 }

/// A blow after the first, as the piece rocks and rattles to rest.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Hit {
    /// How long after the first, µs.
    pub after_us: u32,
    /// What each of the landing's partials is given again, pJ.
    pub ring: Vec<i64>,
    pub click: Pulse,
    pub thump: Pulse,
    pub crunch: Crunch,
    /// How fast the corner that struck was moving, mm/s.
    pub speed_mm_s: u32,
}

impl Hit { pub fn energy(&self) -> i64 { self.ring.iter().sum::<i64>() + self.click.pj + self.thump.pj + self.crunch.pj } }

/// Everything one landing sounds, and what caused it. The numbers outside
/// `later` are the first blow's.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Strike {
    /// How long after this tick's landing it starts, µs: 0, but for the rest
    /// of a rattle whose beginning was told in an earlier tick.
    pub wait_us: u32,
    pub partials: Vec<Partial>,
    /// The piece stopping, and the ground giving.
    pub click: Pulse,
    pub thump: Pulse,
    /// What cracked in the ground as it packed.
    pub crunch: Crunch,
    pub later: Vec<Hit>,
    pub mass_g: u32,
    pub speed_mm_s: u32,
    /// How long a corner that strikes stays in touch, in the first blow.
    pub contact_us: u32,
}

impl Strike {
    /// The first blow's sound, and the whole landing's, pJ.
    pub fn first(&self) -> i64 { self.partials.iter().map(|p| p.pj).sum::<i64>() + self.click.pj + self.thump.pj + self.crunch.pj }
    pub fn energy(&self) -> i64 { self.first() + self.later.iter().map(Hit::energy).sum::<i64>() }
    /// The loudest ringing pitch, Hz.
    pub fn pitch(&self) -> u32 { self.partials.iter().max_by_key(|p| p.pj).map_or(0, |p| (p.dhz + 5) / 10) }
    /// The lowest that can be made out: within 30 dB of the loudest.
    pub fn lowest(&self) -> u32 { let top = self.partials.iter().map(|p| p.pj).max().unwrap_or(0); self.partials.iter().filter(|p| p.pj > top / 1000).map(|p| (p.dhz + 5) / 10).min().unwrap_or(0) }
}

/// How a piece comes down: the vertical and its spin (rad/s), both in its own
/// frame, and how fast its middle falls, m/s.
/// `grass` stands on the ground (for [`strike`]; a [`Landing`] is told its
/// whole [`Ground`]); without `rattle` only the first blow is followed.
#[derive(Copy, Clone, Debug)]
pub struct Fall { pub up: [f64; 3], pub speed: f64, pub spin: [f64; 3], pub grass: bool, pub rattle: bool }

/// Slower than this, m/s, a piece is only settling (a 1 mm drop).
pub const SETTLED: f64 = 0.14;

/// x^(1/5) by Newton's method (`powf` differs between platforms).
fn fifth_root(x: f64) -> f64 {
    if x <= 0.0 { return 0.0 }
    let mut y = 1.0;
    for _ in 0..200 { let y4 = y * y * y * y; let n = (4.0 * y + x / y4) / 5.0; if (n - y).abs() <= 1e-15 * n { return n } y = n }
    y
}

/// x^(2/3), likewise.
fn two_thirds(x: f64) -> f64 {
    let x2 = x * x;
    if x2 <= 0.0 { return 0.0 }
    let mut y = if x2 < 1.0 { 1.0 } else { x2 };
    for _ in 0..200 { let n = (2.0 * y + x2 / (y * y)) / 3.0; if (n - y).abs() <= 1e-12 * n { return n } y = n }
    y
}

/// x^(1/3), likewise.
pub(crate) fn cube_root(x: f64) -> f64 { two_thirds(x.max(0.0).sqrt()) }

/// How uneven a surface is over a cell, m [guess: turf and bare soil by the
/// centimetre, broken rock and worked faces by the millimetre]. Without it
/// a log landing flat touches everywhere at once, which no real one does.
fn relief(ground: &Material) -> f64 { if ground.young < 1e8 { 0.008 } else { 0.001 } }

fn cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] { [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]] }
fn sub(a: [f64; 3], b: [f64; 3]) -> [f64; 3] { [a[0] - b[0], a[1] - b[1], a[2] - b[2]] }
fn dot(a: [f64; 3], b: [f64; 3]) -> f64 { a[0] * b[0] + a[1] * b[1] + a[2] * b[2] }

fn dot_n(a: &[f64], b: &[f64]) -> f64 { let mut s = 0.0; for (x, y) in a.iter().zip(b) { s += x * y } s }

/// The longest a landing is followed, s, the most steps it may take, and the
/// most blows kept.
const FOLLOW: f64 = 0.95;
const STEPS: usize = 12_000;
const HITS: usize = 16;
const EDGE: f64 = 0.25;

/// The piece's real outline: its corners, moved by what a straight prism of
/// cells leaves out. It is bowed one way, thinner at one end and lumpy, by its
/// material's own figures, and always the same for the same `piece`.
fn outline(ring: &Ring, own: &Material, half: f64, piece: u64) -> Vec<[f64; 3]> {
    let dice = |n: u64, k: u64| (fv_core::rng::hash(piece, n, 0x6372_6f6f, k) >> 44) as f64 / 524_288.0 - 1.0;
    let (l, a, b) = (ring.long, (ring.long + 1) % 3, (ring.long + 2) % 3);
    let (lo, hi) = ring.nodes.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), n| (lo.min(n[l]), hi.max(n[l])));
    let (len, mid) = (hi - lo, 0.5 * (hi + lo));
    let (x, y) = (dice(0, 1), dice(0, 2));
    let way = (x * x + y * y).sqrt().max(1e-9);
    let sag = own.shape.bow * len * (1.0 + 0.5 * dice(0, 3));
    let thin = own.shape.taper * len / (4.0 * half) * if dice(0, 4) < 0.0 { -1.0 } else { 1.0 };
    let lump = own.shape.lumps * 2.0 * half;
    ring.nodes.iter().enumerate().map(|(i, n)| {
        let s = 2.0 * (n[l] - mid) / len;
        let mut p = *n;
        for (axis, w) in [(a, x / way), (b, y / way)] {
            let d = (p[axis] - ring.com[axis]) * ring.slim;
            p[axis] = ring.com[axis] + d * (1.0 - thin.clamp(-0.5, 0.5) * s) + sag * w * (s * s - 1.0 / 3.0);
        }
        for (axis, v) in p.iter_mut().enumerate() { *v += lump * dice(i as u64 + 1, axis as u64) }
        p
    }).collect()
}

/// What one blow leaves, as it is added up.
#[derive(Clone, Default)]
struct Blow { from: f64, /* start, s */ impulse: f64, peak: f64, flow: f64, top: f64, last: f64, speed: f64, share: Vec<f64>, square: f64, jerk: f64, corner: [f64; 2], was: f64, /** Work spent squashing what is on top, and the ground, J. */ squash: [f64; 2], /** How a soft thing's push grew: when, and how hard. */ path: Vec<(f64, f64)> }

/// The sound of `ring` landing on `ground` as `fall` says. `piece` is the
/// seed of its own crookedness, `place` of the ground's bumps.
pub fn strike(ring: &Ring, own: &Material, ground: &Material, fall: Fall, piece: u64, place: u64) -> Option<Strike> { trace(ring, own, ground, fall, piece, place, &mut |_, _, _, _| {}) }

/// The same, showing each step to `watch`: the time, s, the corners (in the
/// piece's frame, from its middle), the vertical and the middle's height, m.
pub fn trace(ring: &Ring, own: &Material, ground: &Material, fall: Fall, piece: u64, place: u64, watch: &mut dyn FnMut(f64, &[[f64; 3]], [f64; 3], f64)) -> Option<Strike> {
    let mut g = Ground::bare(0, *ground);
    if fall.grass { g = g.under(fv_core::substance::GRASS, crate::ground::tangle(0.1, 0.012, 2_000)) }
    let mut l = Landing::new(Rc::new(ring.clone()), own, &g, fall, piece, place)?;
    l.go(&mut i64::MAX.clone(), f64::INFINITY, watch);
    l.tell(0, 0)
}

/// One mode as the stepping needs it: its pitch, rad/s, and how each corner
/// moves in it, along each axis.
#[derive(Clone)]
struct Swing { omega: f64, which: usize }

/// A landing being stepped through, as far as it has got. It can be left and
/// taken up again: what comes of it doesn't depend on where it was left.
#[derive(Clone)]
pub struct Landing {
    ring: Rc<Ring>,
    own: Material,
    ground: Material,
    /// What lies loose on it, how thin that gets, and how the ground packs.
    top: Option<Pack>,
    flat: f64,
    pack: Option<Pack>,
    fall: Fall,
    /// What is soft of it, if anything, between it and the ground.
    pad: Option<Pad>,
    /// How far that is squashed now, m.
    squeezed: f64,
    /// Whether something else carries its weight (a leg does a foot's).
    borne: bool,
    // What stays the same all through.
    e_own: f64,
    e_star: f64,
    half: f64,
    /// Its longest side, m.
    len: f64,
    radius: f64,
    bumps: f64,
    hard: f64,
    rough: f64,
    brittle: bool,
    soft: bool,
    speed: f64,
    time0: f64,
    k: f64,
    dt: f64,
    wave: f64,
    shade: f64,
    inertia: [[f64; 3]; 3],
    arm: Vec<[f64; 3]>,
    bump: Vec<f64>,
    modes: Vec<Swing>,
    /// Each corner's motion in each mode: corner by corner, axis by axis.
    sway: Vec<f64>,
    // Where it is now.
    t: f64,
    steps: usize,
    up: [f64; 3],
    spin: [f64; 3],
    z: f64,
    v: f64,
    q: Vec<f64>,
    qv: Vec<f64>,
    dent: Vec<f64>,
    spring_of: Vec<f64>,
    pushed: Vec<f64>,
    /// How far each corner has squashed what is on top, m.
    trodden: Vec<f64>,
    blow: Blow,
    on: bool,
    over: bool,
    /// Scratch: how a corner moves in each mode along the vertical, and what
    /// drives each mode.
    phi: Vec<f64>,
    gen: Vec<f64>,
    // What came of it.
    start: f64,
    touch: u32,
    /// Whether the ground itself has been touched.
    sat: bool,
    /// Radiated, and lost in all, 1/s, for each mode.
    rates: Vec<(f64, f64)>,
    /// What it lands on, if that rings too; its notes, and the ones told of.
    slab: Option<Slab>,
    notes: Option<Vec<Note>>,
    told: Vec<Note>,
    pub hits: Vec<Hit>,
    /// The hardest push of any blow so far, N, and how long after the first touch
    /// that was, µs.
    pub peak_n: f64,
    pub peak_us: u32,
}

/// Something soft that meets the ground flat: a sole, a hip, a hoof's edge.
///
/// It pushes back as `stiff` × (how far it is squashed)^`power`, and more while it
/// is being squashed than while it swells again: by the part `loss` of it, at the
/// speed it struck with (Hunt and Crossley's law, which starts from nothing and so
/// without a jolt).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pad { /** m² */ pub area: f64, /** N/m^power */ pub stiff: f64, pub power: u32, pub loss: f64 }

impl Pad {
    /// One that stops `kg` coming at `speed` in `quarter` seconds, on ground that
    /// doesn't give: the hardest push is reached then.
    ///
    /// Following ½v² down to rest: the stop takes I·x/v for a depth x, where I is
    /// ∫du/√(1 − uⁿ⁺¹) from 0 to 1: π/2 for a plain spring, 1.402 for a square.
    pub fn stopping(area: f64, kg: f64, speed: f64, quarter: f64) -> Pad {
        let deep = speed * quarter / 1.402;
        Pad { area, stiff: 1.5 * kg * speed * speed / (deep * deep * deep), power: 2, loss: FLESH_LOSS }
    }
    /// What it pushes back with, `x` m squashed and going on at `way` of the speed
    /// it struck with.
    #[inline]
    fn push(&self, x: f64, way: f64) -> f64 {
        if x <= 0.0 { return 0.0 }
        let mut f = self.stiff;
        for _ in 0..self.power { f *= x }
        f * (1.0 + self.loss * way).max(0.0)
    }
}

/// How much more flesh pushes back as it is squashed than at rest [guess: it then
/// gives back a bit over a third of the energy it took; heel pads by themselves are
/// found to lose a third to nine tenths, from memory].
pub const FLESH_LOSS: f64 = 0.6;
/// Flesh, horn and bone together, kg/m³.
const FLESH: f64 = 1_050.0;

impl Landing {
    pub fn new(ring: Rc<Ring>, own: &Material, on: &Ground, fall: Fall, piece: u64, place: u64) -> Option<Landing> {
        let ground = &on.base;
        // Stiffness of the piece where it is pressed: end grain or side grain.
        let along = fall.up[ring.long] * fall.up[ring.long];
        let e_own = own.young / (along + (1.0 - along) / own.grain.across);
        let e_star = 1.0 / ((1.0 - own.poisson * own.poisson) / e_own + (1.0 - ground.poisson * ground.poisson) / ground.young.max(1e5));
        let half = 2.0 * ring.volume / ring.surface; // half its thickness
        let (mass, soft) = (ring.mass, ground.young < 1e8);
        // How round what meets is: sunk into soft ground, the piece's whole side;
        // on hard ground only an edge or a lump of it [guess, checked against how
        // high a real block bounced off paving].
        let radius = if soft { half } else { EDGE * half };
        let speed = fall.speed.max(0.0) + ring.nodes.iter().map(|n| dot(cross(fall.spin, sub(*n, ring.com)), fall.up).abs()).fold(0.0, f64::max);
        if speed <= 0.0 { return None }
        // What the softer party yields at. Wood and soil, held in by what is round
        // the dent, take about three times their strength (Tabor), and wood less
        // across its grain; rock meets rock at corners and edges with nothing to
        // hold them, and they crush at it, though the more strongly the faster:
        // by the cube root of the rate of strain past 30/s (the CEB model code's
        // law for concrete, from memory).
        let own_crush = own.crush * (along + (1.0 - along) * own.grain.dent);
        let brittle = own_crush.min(ground.crush) > 5e7;
        // Each corner stands for a stretch of edge, touching at a bump every two
        // radii, or three between two rock faces, neither of which gives [guess].
        let bumps = (ring.span / (if brittle { 3.0 } else { 2.0 } * radius)).max(1.0);
        let rate = speed / radius / 30.0;
        let hard = if brittle { two_thirds(rate.max(1.0).sqrt()) } else { 3.0 } * own_crush.min(ground.crush).max(1e4);
        let rough = relief(ground);

        let arm: Vec<[f64; 3]> = outline(&ring, own, half, piece).into_iter().map(|n| sub(n, ring.com)).collect();
        let bump: Vec<f64> = (0..arm.len()).map(|i| (fv_core::rng::hash(place, i as u64, 0x6275_6d70, 1) >> 44) as f64 / 1_048_576.0 * rough).collect();

        // Hertz's contact time for one point of touch: how finely to step, and
        // which modes such a blow can reach.
        let hertz = 2.87 * fifth_root(mass * mass / (radius * e_star * e_star * bumps * bumps * speed));
        let time0 = hertz.max(PI / 2.0 * (mass / (TAU * radius * bumps * hard)).sqrt());
        let modes: Vec<Swing> = ring.modes.iter().enumerate().filter(|(_, m)| m.omega < (TAU * 16.0 / time0).min(TAU * 16_000.0)).map(|(which, m)| Swing { omega: m.omega, which }).collect();
        let k = 4.0 / 3.0 * e_star * bumps * radius.sqrt();
        let top = modes.iter().map(|m| m.omega).fold(1.0, f64::max);
        let dt = (0.35 / top).min(time0 / 40.0);
        // What the ground carries away as waves, a second and a square metre.
        let wave = (ground.density * ground.young).sqrt();
        // The share of its shadow each lower corner stands for.
        let shade = ring.volume / half / arm.len() as f64;
        let (n, c) = (modes.len(), arm.len());
        let sway = (0..c).flat_map(|i| (0..3).flat_map(move |a| (0..n).map(move |m| (i, a, m)))).map(|(i, a, m)| ring.modes[modes[m].which].phi[i][a]).collect();
        // The middle's height, the lowest corner just touching.
        let clear = arm.iter().zip(&bump).map(|(r, b)| dot(*r, fall.up) - b).fold(f64::INFINITY, f64::min);
        let z = -clear + on.top.map_or(0.0, |t| t.deep);
        // The load on soil reaches down about one and a half times as far as
        // what presses is wide (the narrower side of its footprint).
        let side = |a: usize| ring.nodes.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), n| (lo.min(n[a]), hi.max(n[a])));
        let mut sides: [f64; 3] = core::array::from_fn(|a| (side(a).1 - side(a).0) * if a == ring.long { 1.0 } else { ring.slim });
        sides.sort_by(f64::total_cmp);
        let pack = on.pack.map(|p| Pack { deep: p.deep.min(1.5 * sides[1]), ..p });
        Some(Landing {
            own: *own, ground: *ground, top: on.top, flat: on.top.map_or(0.0, |t| t.flat()), pack, fall, e_own, e_star, half, len: sides[2], radius, bumps, hard, rough, brittle, soft, speed, time0, k, dt, wave, shade,
            inertia: crate::modes::invert(ring.inv_inertia), arm, bump, modes, sway,
            t: 0.0, steps: 0, up: fall.up, spin: fall.spin, z, v: -fall.speed, q: vec![0.0; n], qv: vec![0.0; n],
            dent: vec![0.0; c], spring_of: vec![k; c], pushed: vec![0.0; c], trodden: vec![0.0; c], blow: Blow::default(), on: false, over: false,
            phi: vec![0.0; n], gen: vec![0.0; n], start: 0.0, touch: 0, sat: false, rates: Vec::new(), slab: on.slab, notes: None, told: Vec::new(), hits: Vec::new(), ring,
            pad: None, squeezed: 0.0, borne: false, peak_n: 0.0, peak_us: 0,
        })
    }

    /// `kg` of a body coming down at `speed` on its `pad`. `borne`: the rest of the
    /// body carries its weight. Only the first blow is followed: a body has
    /// itself in hand after that, or lies.
    pub fn soft(kg: f64, speed: f64, pad: Pad, borne: bool, on: &Ground) -> Option<Landing> {
        if !(kg > 0.0 && speed > 0.0 && pad.area > 0.0 && pad.stiff > 0.0) { return None }
        let radius = (pad.area / PI).sqrt();
        let volume = kg / FLESH;
        // (Half as thick as its sole is wide: what of it moves the air.)
        let half = 0.5 * radius;
        let ring = Ring { nodes: vec![[0.0; 3]], modes: Vec::new(), mass: kg, com: [0.0; 3], inv_inertia: [[0.0; 3]; 3], surface: 2.0 * volume / half, volume, long: 0, cell: pad.area, slim: 1.0, reach: radius, span: 2.0 * radius };
        let own = Material { young: 1e6, poisson: 0.45, grain: crate::material::Grain { across: 1.0, shear_along: 0.34, shear_across: 0.34, poisson_across: 0.45, dent: 1.0 }, density: FLESH, loss: 0.3, crush: f64::INFINITY, shape: crate::material::Shape { bow: 0.0, taper: 0.0, lumps: 0.0 } };
        let ground = &on.base;
        // How long it takes to stop on the pad alone, by the depth that takes
        // all it has.
        let work = |x: f64| { let mut w = pad.stiff * x / (pad.power + 1) as f64; for _ in 0..pad.power { w *= x } w };
        let (mut lo, mut hi) = (0.0, 1.0);
        for _ in 0..40 { let mid = 0.5 * (lo + hi); if work(mid) < 0.5 * kg * speed * speed { lo = mid } else { hi = mid } }
        let time0 = 2.0 * 1.5 * hi / speed;
        // Its sole is flat, so the ground under it springs as under a flat punch.
        let e_star = ground.young.max(1e5) / (1.0 - ground.poisson * ground.poisson);
        let k = 2.0 * radius * e_star;
        // (A crack no longer than what presses is wide.)
        let of = |p: Pack| Pack { crack: p.crack * (pad.area.sqrt() / 0.05).min(1.0), ..p };
        let top = on.top.map(of);
        let pack = on.pack.map(|p| of(Pack { deep: p.deep.min(1.5 * pad.area.sqrt()), ..p }));
        // A leg is carried down through what is loose until that begins to count: a
        // hundredth of the push that will stop it. (Followed from its tops, a foot in
        // deep litter would be a long time coming to anything.)
        let flat = top.map_or(0.0, |t| t.flat());
        let light = 0.01 * kg * speed / time0 * 2.0;
        let sunk = top.map_or(0.0, |t| { let (mut lo, mut hi) = (0.0, t.deep - t.flat()); for _ in 0..18 { let mid = 0.5 * (lo + hi); if t.push(mid) * pad.area * (mid / t.rough).min(1.0) < light { lo = mid } else { hi = mid } } lo });
        Some(Landing {
            own, ground: *ground, top, flat, pack, fall: Fall { up: [0.0, 0.0, 1.0], speed, spin: [0.0; 3], grass: false, rattle: false },
            e_own: 1e6, e_star, half, len: 0.0, radius, bumps: 1.0, hard: 3.0 * ground.crush.max(1e4), rough: relief(ground), brittle: false, soft: ground.young < 1e8, speed, time0, k, dt: time0 / 40.0,
            wave: (ground.density * ground.young).sqrt(), shade: pad.area, inertia: [[0.0; 3]; 3], arm: vec![[0.0; 3]], bump: vec![0.0], modes: Vec::new(), sway: Vec::new(),
            t: 0.0, steps: 0, up: [0.0, 0.0, 1.0], spin: [0.0; 3], z: top.map_or(0.0, |t| t.deep) - sunk, v: -speed, q: Vec::new(), qv: Vec::new(),
            dent: vec![0.0], spring_of: vec![k], pushed: vec![0.0], trodden: vec![sunk], blow: Blow::default(), on: false, over: false,
            phi: Vec::new(), gen: Vec::new(), start: 0.0, touch: 0, sat: false, rates: Vec::new(), slab: on.slab, notes: None, told: Vec::new(), hits: Vec::new(), ring: Rc::new(ring),
            pad: Some(pad), squeezed: 0.0, borne, peak_n: 0.0, peak_us: 0,
        })
    }

    /// The ground is already pressed as far as `other` has pressed it.
    pub fn beside(&mut self, other: &Landing) { for (a, b) in [(&mut self.trodden, &other.trodden), (&mut self.dent, &other.dent)] { if let (Some(a), Some(b)) = (a.first_mut(), b.first()) { *a = a.max(*b) } } self.z = self.top.map_or(0.0, |t| t.deep) - self.trodden[0] - self.dent[0] }

    /// The weight of a body comes on to what has landed, slowly: `load` N of it.
    /// What that squashes, on top and under it, J.
    pub fn press(&mut self, load: f64) -> [f64; 2] {
        let area = self.pad.map_or(self.shade, |p| p.area);
        let mut spent = [0.0; 2];
        for (p, was, k) in [(self.top, &mut self.trodden[0], 0), (self.pack, &mut self.dent[0], 1)] {
            let Some(p) = p else { continue };
            let bears = |x: f64| p.push(x) * area * (x / p.rough).min(1.0);
            // How far it goes in (halving it is the same on every machine).
            let (mut lo, mut hi) = (0.0, p.deep - p.flat());
            if bears(hi) > load { for _ in 0..18 { let mid = 0.5 * (lo + hi); if bears(mid) < load { lo = mid } else { hi = mid } } hi = 0.5 * (lo + hi) }
            if hi <= *was { continue }
            const N: usize = 8;
            let h = (hi - *was) / N as f64;
            spent[k] = (0..N).map(|i| bears(*was + (i as f64 + 0.5) * h)).sum::<f64>() * h;
            *was = hi;
        }
        spent
    }
    /// What lies on the ground here, and how the ground itself packs.
    pub fn packs(&self) -> [Option<Pack>; 2] { [self.top, self.pack] }
    /// How deep each is pressed, m.
    pub fn sunk(&self) -> [f64; 2] { [self.trodden[0], self.dent[0]] }

    /// What is loose on top pushes back at corner `i`, `h` over the hard ground and
    /// coming `down` m/s: how thin it is pressed, and N.
    #[inline]
    fn loose(&self, i: usize, t: &Pack, h: f64, down: f64, turns: f64) -> Option<(f64, f64)> {
        // It packs under it, and where it has been packed holds it up, springing
        // back a hundredth and keeping most of what that would give back [guess:
        // four fifths, as blades and crumbs rub].
        let x = (t.deep - self.flat - h).min(t.deep - self.flat);
        let spring = 0.01 * t.deep;
        let stiffest = 0.4 / ((1.0 / self.ring.mass + turns) * self.dt * self.dt);
        if !(x > self.trodden[i] - spring && x > 0.0) { return None }
        let was = self.trodden[i];
        let most = was.max(x);
        // (Under a pad that fifth is let go bit by bit, as (1 − u)⁴ gives it: a
        // stone's stop is so much sharper that it makes no odds there.)
        let left = 1.0 - (most - x) / spring;
        let all = t.push(most).min(stiffest * spring / self.wide(x, t.rough).max(1e-9));
        let load = if self.pad.is_some() { all * (left * left * left * left) } else { all * left * if down < 0.0 { 0.2 } else { 1.0 } };
        Some((x, (load + if x > was { t.density * down.max(0.0) * down.max(0.0) } else { 0.0 }) * self.wide(x, t.rough)))
    }

    /// What the ground itself pushes back with at corner `i`, `deep` in it and going
    /// on at `sink` m/s, where a push moves it by `give`: N, how deep the dent then
    /// is, its spring, and what it yields at.
    #[inline]
    fn firm(&self, i: usize, deep: f64, sink: f64, give: f64) -> (f64, f64, f64, f64) {
        let d = deep - self.dent[i];
        if d <= 0.0 { return (0.0, self.dent[i], self.spring_of[i], 0.0) }
        let area = self.area(deep, self.rough);
        // Soil stiffens as it packs, and has to be got moving.
        let hard = match &self.pack { Some(p) => p.push(deep) + p.density * sink.max(0.0) * sink.max(0.0), None => self.hard };
        // The stiffest spring and the strongest drag this corner can be
        // pushed by and still be followed in steps of `dt`: a light
        // bough's end gives more easily than the whole tree.
        let (stiffest, thickest) = (0.3 / (give * self.dt * self.dt), 0.3 / (give * self.dt));
        let (mut f, yields) = (if self.pad.is_some() { (self.spring_of[i] * d).min(stiffest * d) } else { (self.spring_of[i] * d * d.sqrt()).min(stiffest * d) }, hard * area);
        let (mut dent, mut spring) = (self.dent[i], self.spring_of[i]);
        if f > yields {
            // It crushes: the dent grows until the rest springs back
            // with just the yielding force.
            f = yields;
            if self.pad.is_some() { dent = (deep - f / spring.min(stiffest)).max(dent) } else {
                // A crushed spot is flatter
                // than it was, so stiffer to let go, and gives less back
                // (Thornton 1997; without it things bounce too high).
                let a = (area / self.bumps / PI).sqrt();
                let e = 4.0 / 3.0 * self.e_star * self.bumps;
                spring = self.k.max(e * (e * a * a * a / f).sqrt());
                dent = (deep - two_thirds(f / spring).max(f / stiffest)).max(dent);
            }
        }
        ((f + (self.wave * area).min(thickest) * sink).clamp(0.0, yields), dent, spring, yields)
    }

    /// How far the pad is squashed once it and the ground push as hard, with its
    /// top `h` over the hard ground and coming `down` m/s.
    fn squeeze(&self, pad: &Pad, h: f64, down: f64) -> f64 {
        let give = 1.0 / self.ring.mass;
        // (A ten-thousandth of the push that stops it is near enough.)
        let least = 1e-4 * self.ring.mass * self.speed / self.time0;
        let over = |x: f64| {
            let rate = (x - self.squeezed) / self.dt;
            let (h, down) = (h + x, down - rate);
            pad.push(x, rate / self.speed) - self.top.as_ref().and_then(|t| self.loose(0, t, h, down, 0.0)).map_or(0.0, |v| v.1) - if h < 0.0 { self.firm(0, -h, down, give).0 } else { 0.0 }
        };
        // (Squashed no further than would leave it clear of everything, and in one
        // step by no more than three times what it comes on by.)
        let clear = (self.top.map_or(0.0, |t| t.deep - self.flat) - h).max(0.0);
        let far = 3.0 * self.speed * self.dt;
        let (mut lo, mut hi) = ((self.squeezed - far).clamp(0.0, clear), (self.squeezed + far).min(clear));
        if hi <= 0.0 { return 0.0 }
        // (Along the chord between the two sides, and a side that stays put twice counts
        // for half: Illinois's rule, a few steps where halving takes twenty.)
        let (mut a, mut b) = (over(lo), over(hi));
        if a >= 0.0 { return lo }
        if b <= 0.0 { return hi }
        for _ in 0..12 {
            let x = (lo * b - hi * a) / (b - a);
            let f = over(x);
            if f < 0.0 { if hi - x < 1e-3 * far { return x } lo = x; a = f; b *= 0.5 } else { if x - lo < 1e-3 * far { return x } hi = x; b = f; a *= 0.5 }
            if f.abs() < least { return x }
        }
        0.5 * (lo + hi)
    }

    /// Whether it has been followed to the end.
    pub fn done(&self) -> bool { self.over }
    /// How far it has been followed since its first touch, µs.
    pub fn at_us(&self) -> u64 { if self.hits.is_empty() && !self.on { 0 } else { ((self.t - self.start).max(0.0) * 1e6) as u64 } }

    /// The strip of a round edge sunk this deep, where the ground's bumps reach
    /// up to it; but rock on rock meets only at those bumps.
    #[inline]
    fn area(&self, deep: f64, rough: f64) -> f64 { if let Some(p) = &self.pad { return p.area * (deep / rough).min(1.0) } if self.brittle { TAU * self.radius * self.bumps * deep } else { self.ring.span * 2.0 * (2.0 * self.radius * deep).sqrt() * (deep / rough).min(1.0) }.min(self.shade) }

    /// How easily a push along `up` at `r` turns it: (r × up)·I⁻¹·(r × up).
    #[inline]
    fn turns(&self, r: [f64; 3], up: [f64; 3]) -> f64 { let m = cross(r, up); dot(m, core::array::from_fn(|a| dot(self.ring.inv_inertia[a], m))) }

    /// The same in something loose, however hard the ground is under it.
    #[inline]
    fn wide(&self, deep: f64, rough: f64) -> f64 { if let Some(p) = &self.pad { return p.area * (deep / rough).min(1.0) } (self.ring.span * 2.0 * (2.0 * self.half * deep).sqrt() * (deep / rough).min(1.0)).min(self.shade) }

    /// Follow it on for about `work` (corner by corner, mode by mode), or until
    /// `until` seconds after its first touch, or to its end.
    ///
    /// The piece is a rigid body and its modes, pressed on by a Hertz spring at
    /// each touching corner that yields where it crushes. What the modes hold
    /// when a blow is over is what it rings with, so a blow can't give them
    /// more than it had.
    pub fn go(&mut self, work: &mut i64, until: f64, watch: &mut dyn FnMut(f64, &[[f64; 3]], [f64; 3], f64)) {
        let (mass, n) = (self.ring.mass, self.modes.len());
        while !self.over && *work > 0 && self.t - self.start < until {
            if self.steps >= STEPS { self.over = true; break }
            self.steps += 1;
            *work -= (4 * self.arm.len() + 2 * n) as i64;
            watch(self.t, &self.arm, self.up, self.z);
            let up = self.up;
            let (mut total, mut moment, mut flow, mut fastest, mut brush) = (0.0, [0.0; 3], 0.0, 0.0f64, 0.0);
            self.gen.fill(0.0);
            let (mut near, mut squashed) = (f64::INFINITY, 0.0);
            for i in 0..self.arm.len() {
                let arm = self.arm[i];
                let mut h = self.z + dot(arm, up) - self.bump[i] - self.flat;
                let mut slack = 0.0;
                if let Some(p) = &self.pad {
                    // The sole is that much nearer the rest than it was, and goes
                    // that much slower.
                    let x = self.squeeze(p, h, -self.v);
                    slack = (x - self.squeezed) / self.dt;
                    self.squeezed = x;
                    h += x;
                    *work -= 60;
                }
                near = near.min(h);
                if let Some(t) = &self.top {
                    let down = -(self.v + dot(cross(self.spin, arm), up)) - slack;
                    if let Some((x, f)) = self.loose(i, t, h, down, self.turns(arm, up)) {
                        brush += f;
                        if x > self.trodden[i] { squashed += f * down; self.trodden[i] = x }
                        let m = cross(arm, up);
                        for a in 0..3 { moment[a] += m[a] * f }
                    }
                }
                if h > 0.001 { self.pushed[i] = 0.0; continue }
                *work -= 6 * n as i64;
                let (x, rest) = self.sway[3 * i * n..3 * (i + 1) * n].split_at(n);
                let (y, w) = rest.split_at(n);
                for (((p, x), y), w) in self.phi.iter_mut().zip(x).zip(y).zip(w) { *p = x * up[0] + y * up[1] + w * up[2] }
                let deep = -h - dot_n(&self.phi, &self.q);
                if deep - self.dent[i] <= 0.0 { self.pushed[i] = 0.0; continue }
                let sink = -(self.v + dot(cross(self.spin, arm), up)) - dot_n(&self.phi, &self.qv) - slack;
                let area = self.area(deep, self.rough);
                let give = 1.0 / mass + self.turns(arm, up) + dot_n(&self.phi, &self.phi);
                let (f, dent, spring, yields) = self.firm(i, deep, sink, give);
                if dent > self.dent[i] { self.blow.squash[1] += yields * (dent - self.dent[i]) }
                (self.dent[i], self.spring_of[i]) = (dent, spring);
                total += f;
                // (What packs makes room for what comes down in it: only the
                // ground's spring pushes the air.)
                flow += area * sink.max(0.0) * (1.0 - self.dent[i] / deep).clamp(0.0, 1.0);
                fastest = fastest.max(sink);
                let (b, dt) = (&mut self.blow, self.dt);
                if b.share.is_empty() { b.share = vec![0.0; self.arm.len()] }
                b.share[i] += f * dt;
                b.corner[0] += f * f * dt;
                b.corner[1] += (f - self.pushed[i]) * (f - self.pushed[i]) / dt;
                self.pushed[i] = f;
                let m = cross(arm, up);
                for a in 0..3 { moment[a] += m[a] * f }
                for (g, p) in self.gen.iter_mut().zip(&self.phi) { *g += p * f }
            }
            // A blow is over when its push has all but gone, and not only for the
            // moment a shiver of the piece takes; what comes after is another.
            // (What it feels: the ground, and what lies on it.)
            let all = total + brush;
            // In the air, or in what is loose, nothing changes fast: a longer
            // step, but not past the next touch.
            let quick = self.v.abs() + (dot(self.spin, self.spin)).sqrt() * self.ring.reach;
            let over_top = near + self.flat - self.top.map_or(0.0, |t| t.deep);
            let dt = if total > 0.0 || near < 0.0 { self.dt }
                else if over_top < 0.0 { (0.001 / quick.max(0.05)).min(0.3 * near / quick.max(0.05)).clamp(self.dt, self.dt.max(2e-4)) }
                else if self.on { self.dt.max(1e-4) }
                else { (0.3 * over_top / quick.max(0.05)).min(0.05 / dot(self.spin, self.spin).sqrt().max(1.0)).clamp(self.dt, self.dt.max(0.001)) };
            // (A soft thing's push starts from nothing: it is followed from there.)
            let least = if self.pad.is_some() { 0.0 } else { 2.0 * mass * G };
            let t = self.t;
            self.blow.squash[0] += squashed * dt;
            if all > 0.0 && !self.on && all > least { self.on = true; self.blow.from = t; if self.hits.is_empty() { self.start = t } }
            if self.on {
                let b = &mut self.blow;
                b.impulse += all * dt;
                b.square += all * all * dt;
                b.jerk += (all - b.was) * (all - b.was) / dt;
                b.was = all;
                b.speed = b.speed.max(fastest);
                if self.pad.is_some() && all > 1.1 * b.path.last().map_or(0.0, |p| p.1) { b.path.push((t, all)) }
                if all > b.peak { b.peak = all; if all > self.peak_n { (self.peak_n, self.peak_us) = (all, ((t - self.start) * 1e6) as u32) } }
                if all > 0.1 * b.peak { b.last = t }
                if flow > b.flow { b.flow = flow; b.top = t }
                if t - b.last > (0.3 * self.time0).max(0.001) { self.finish_blow() }
                if self.hits.len() >= HITS || (!self.fall.rattle && !self.hits.is_empty()) { self.over = true; break }
            } else if total == 0.0 { self.blow.share.clear(); if brush == 0.0 { self.blow.squash = [0.0; 2] } }
            let step = dt;
            self.v += ((total + brush) / mass - if self.borne { 0.0 } else { G }) * step;
            self.z += self.v * step;
            // (Turning: a midpoint step, then what spin energy it had is put back,
            // or a thin stick would spin itself up in the air.)
            let (inertia, inverse) = (&self.inertia, &self.ring.inv_inertia);
            let turn = |w: [f64; 3]| { let l: [f64; 3] = core::array::from_fn(|a| dot(inertia[a], w)); let g = cross(w, l); let t: [f64; 3] = core::array::from_fn(|a| moment[a] - g[a]); core::array::from_fn::<f64, 3, _>(|a| dot(inverse[a], t)) };
            let spun = |w: [f64; 3]| dot(w, core::array::from_fn(|a| dot(inertia[a], w)));
            let mut spin = self.spin;
            let before = spun(spin);
            let half_way = turn(spin);
            let push = turn(core::array::from_fn(|a| spin[a] + 0.5 * step * half_way[a]));
            for a in 0..3 { spin[a] += push[a] * step }
            if total == 0.0 && brush == 0.0 { let now = spun(spin); if now > 0.0 { let f = (before / now).sqrt(); for w in spin.iter_mut() { *w *= f } } }
            self.spin = spin;
            let du = cross(self.up, spin);
            for a in 0..3 { self.up[a] += du[a] * step }
            let long = dot(self.up, self.up).sqrt();
            for u in self.up.iter_mut() { *u /= long }
            if total > 0.0 || near < 0.0 { for ((q, w), (m, g)) in self.q.iter_mut().zip(self.qv.iter_mut()).zip(self.modes.iter().zip(&self.gen)) { *w += (*g - m.omega * m.omega * *q) * dt; *q += *w * dt } }
            self.t += step;
            // Lying still: what is left could at most let it settle.
            let moving = self.v * self.v + spun(spin) / mass + 2.0 * G * if brush > 0.0 { 0.0 } else { over_top.max(0.0) };
            if self.t > FOLLOW || (!self.on && (!self.hits.is_empty() || brush > 0.0) && moving < SETTLED * SETTLED) { self.over = true }
        }
        if self.over && self.on && self.blow.peak > 0.0 { self.finish_blow() }
    }

    /// A blow is over: what it leaves the piece ringing with, and its sound.
    fn finish_blow(&mut self) {
        self.on = false;
        let held: Vec<f64> = self.modes.iter().zip(self.q.iter_mut().zip(self.qv.iter_mut())).map(|(m, (q, w))| { let e = 0.5 * (*w * *w + m.omega * m.omega * *q * *q); (*q, *w) = (0.0, 0.0); e }).collect();
        let mut b = core::mem::take(&mut self.blow);
        // (Let down through deep litter it is a long time coming to anything: what
        // counts is from a tenth of its hardest push on.)
        if let Some(p) = b.path.iter().find(|p| p.1 >= 0.1 * b.peak) { b.from = p.0.min(b.top); if self.hits.is_empty() { self.start = b.from } }
        let mut hit = self.sound(&b, &held);
        if let Some(slab) = self.slab {
            // (As sharp as its push is, however many corners come down one after another.)
            let time = PI * b.impulse / (2.0 * b.peak);
            let sharp = (PI * (b.square / b.jerk).sqrt()).min(time);
            let brought = 0.5 * self.ring.mass * b.speed * b.speed;
            // (Notes that far over what so slow a push holds are 60 dB under the rest.)
            let notes = self.notes.get_or_insert_with(|| slab.notes(&self.ground, if self.pad.is_some() { 6.0 } else { 16.0 } / sharp));
            let (told, loud) = fewer(notes, &[slab.struck(&self.ground, notes, b.impulse, sharp, self.pad.is_some(), brought)]);
            self.told = told;
            hit.ring.extend(loud[0].iter().map(|j| (j.min(1_000.0) * 1e12) as i64));
        }
        self.hits.push(hit);
    }

    /// One blow's sound.
    fn sound(&mut self, b: &Blow, held: &[f64]) -> Hit {
        let (ring, mass, half) = (&self.ring, self.ring.mass, self.half);
        // (A pad's own giving has been told from the ground's already.)
        let give = if self.pad.is_some() { 1.0 } else { self.e_own / (self.e_own + self.ground.young) };
        // The length of the half-sine push with this impulse and this peak.
        let time = PI * b.impulse / (2.0 * b.peak);
        // And of the one that changes as sharply, however many corners come
        // down one after another: for a half-sine, π√(∫F²/∫(dF/dt)²).
        let sharp = (PI * (b.square / b.jerk).sqrt()).min(time);
        if self.rates.is_empty() || (!self.sat && !b.share.is_empty()) {
            self.sat = !b.share.is_empty();
            let all: f64 = b.share.iter().sum::<f64>().max(1e-30);
            self.touch = if b.corner[1] > 0.0 { (PI * (b.corner[0] / b.corner[1]).sqrt() * 1e6 + 0.5) as u32 } else { (sharp * 1e6 + 0.5) as u32 };
            let w: Vec<f64> = b.share.iter().map(|s| s / all).collect();
            let spots = 1.0 / w.iter().map(|v| v * v).sum::<f64>().max(1e-30);
            // What it then lies on. Soil keeps the dent it took, so the whole
            // patch stays in touch; hard ground holds it only at points, by
            // its weight.
            let patch = (b.peak / self.hard).min(spots * ring.cell);
            let held = if self.soft { 1.0 } else { (mass * G / b.peak).min(1.0) };
            let spring = 2.0 * self.e_star * (patch * held / PI).sqrt();
            let dash = self.wave * patch * held;
            self.rates = self.modes.iter().map(|m| {
                let sit: f64 = w.iter().zip(&ring.modes[m.which].phi).map(|(w, p)| { let p = dot(*p, self.fall.up); w * p * p }).sum();
                let into_ground = spring * spring * dash / (spring * spring + m.omega * m.omega * dash * dash) + self.ground.loss * spring / m.omega;
                let ka = m.omega * half / C;
                let x = PI / 2.0 * ka * ka * ka; // a cylinder shaking side to side (Junger & Feit)
                let radiated = RHO * C * ring.surface * x / (1.0 + x) / mass;
                (radiated, self.own.loss * m.omega + radiated + into_ground * sit)
            }).collect();
        }
        // The piece stops: a sphere of its volume jerked to rest is a dipole,
        // P = (dF/dt)²/(12πρc³), F the air's share of the push. Weaker once
        // the pulse is short beside the piece.
        let short = PI * half / (C * sharp);
        let share = 1.5 * RHO * ring.volume / mass;
        // Of a long piece only as much stops as bending waves have reached by
        // then, √(ω·c·h/√12) fast in a bar h thick, and a source longer than
        // the pulse is in the air gives off less by as much (a row of dipoles
        // that don't add up).
        let bends = (TAU / sharp * (self.e_own / self.own.density).sqrt() * 2.0 * half / 12f64.sqrt()).sqrt();
        let line = ((bends * sharp).min(self.len) - 2.0 * half).max(0.0);
        let click = share * share * b.jerk / (12.0 * PI * RHO * C * C * C) / (1.0 + short * short) / (1.0 + line / (C * sharp));
        // The ground gives, and the piece rides on it like a weight on a
        // spring that loses itself in waves: half a swing is the touch, and it
        // dies as e^(−ζωt) with ζ about 0.3 for a boulder on soil (Lysmer and
        // Richart 1966: 0.425/√B). The patch moves its air over a half-space:
        // E = ρ(Av)²ω/(8πcζ(1 + ζ²)).
        // And springy ground dips all round what presses it, as (2d/π)·asin(a/r)
        // (Sneddon's flat punch), as far as its waves have got by the middle of
        // the touch (or the air's sound, if that is slower): the whole dip
        // holds 4R/πa times what the patch alone does.
        let a = if self.pad.is_some() { self.radius } else { (b.peak / self.pack.map_or(self.hard, |p| p.give) / PI).sqrt().clamp(0.001, ring.reach.max(0.01)) };
        let waves = (self.ground.young / (2.0 * (1.0 + self.ground.poisson) * self.ground.density)).sqrt().min(C);
        let flow = b.flow * give * (1.0 + 4.0 * waves * time / 2.0 / (PI * a));
        let thump = RHO * flow * flow * PI / time / (8.0 * PI * C * SWAY * (1.0 + SWAY * SWAY));
        // No blow sounds with more than the piece brought, and after the first
        // what toppling over could add, whatever these formulas make of one
        // as thin as a hair (nor with more than a kilojoule, so that no sum of
        // them overflows).
        let topple = if self.hits.is_empty() { 0.0 } else { 2.0 * G * ring.reach };
        let most = (mass * (0.5 * self.speed * self.speed + topple)).min(1_000.0);
        let pj = |joules: f64| (joules.clamp(0.0, most) * 1e12) as i64;
        Hit {
            after_us: ((b.from - self.start) * 1e6 + 0.5) as u32,
            ring: held.iter().zip(&self.rates).map(|(e, (radiated, rate))| pj(e * radiated / rate)).collect(),
            click: Pulse { us: (sharp * 1e6 + 0.5) as u32, rise_us: 0, pj: pj(click) },
            thump: Pulse { us: (time * 1e6 + 0.5) as u32, rise_us: ((b.top - b.from) * 1e6 + 0.5) as u32, pj: pj(thump) },
            crunch: self.crunch(b, time),
            speed_mm_s: (b.speed * 1000.0 + 0.5) as u32,
        }
    }

    /// What cracked: the louder of what lies on top and the ground itself.
    fn crunch(&self, b: &Blow, time: f64) -> Crunch {
        let of = |p: &Option<Pack>, j: f64| p.map_or(Crunch::default(), |p| Crunch { us: (time * 1e6) as u32, pj: (j * p.heard * 1e3) as i64, cracks: (j / p.crack).max(1.0) as u32, hz: p.crack_hz as u32 });
        let (a, b) = (of(&self.top, b.squash[0]), of(&self.pack, b.squash[1]));
        if a.pj >= b.pj { a } else { b }
    }

    /// What it has sounded from blow `from` on, as one landing whose tick began
    /// `ago_us` after the first touch. Modes no blow makes heard are left out,
    /// and blows 50 dB under the loudest.
    pub fn tell(&self, from: usize, ago_us: u64) -> Option<Strike> {
        let mut hits: Vec<Hit> = self.hits.get(from..)?.to_vec();
        if hits.is_empty() { return None }
        let modes = self.modes.len() + self.told.len();
        let best: Vec<i64> = (0..modes).map(|n| hits.iter().map(|h| h.ring[n]).max().unwrap_or(0)).collect();
        let loudest = best.iter().copied().max().unwrap_or(0);
        let keep: Vec<usize> = (0..modes).filter(|&n| best[n] > 0 && best[n] > loudest / 100_000).collect();
        for h in hits.iter_mut() { h.ring = keep.iter().map(|&n| h.ring[n]).collect() }
        let first = hits.remove(0);
        for h in hits.iter_mut() { h.after_us -= first.after_us }
        // (A tail is held against the whole landing's loudest blow.)
        let top = self.hits.iter().map(Hit::energy).max().unwrap_or(0);
        hits.retain(|h| h.energy() > top / 100_000);
        Some(Strike {
            wait_us: (first.after_us as u64).saturating_sub(ago_us).min(u32::MAX as u64) as u32,
            partials: keep.iter().zip(&first.ring).map(|(&n, &pj)| {
                // (Its own notes, and then those of what it struck.)
                let (omega, rate) = if n < self.modes.len() { (self.modes[n].omega, self.rates[n].1) } else { let n = self.told[n - self.modes.len()]; (n.omega, n.rate) };
                Partial { dhz: (omega / TAU * 10.0 + 0.5) as u32, rate: (rate + 0.5).max(1.0) as u32, pj }
            }).collect(),
            click: first.click,
            thump: first.thump,
            crunch: first.crunch,
            later: hits,
            mass_g: (self.ring.mass * 1000.0 + 0.5) as u32,
            speed_mm_s: if from == 0 { (self.speed * 1000.0 + 0.5) as u32 } else { first.speed_mm_s },
            contact_us: self.touch,
        })
    }
}

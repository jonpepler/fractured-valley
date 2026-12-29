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
//! Like the modes, worked out with + − × ÷ √ only and rounded to integers.

use crate::material::Material;
use crate::modes::{Ring, TAU};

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

/// A blow after the first, as the piece rocks and rattles to rest.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Hit {
    /// How long after the first, µs.
    pub after_us: u32,
    /// What each of the landing's partials is given again, pJ.
    pub ring: Vec<i64>,
    pub click: Pulse,
    pub thump: Pulse,
    /// How fast the corner that struck was moving, mm/s.
    pub speed_mm_s: u32,
}

impl Hit { pub fn energy(&self) -> i64 { self.ring.iter().sum::<i64>() + self.click.pj + self.thump.pj } }

/// Everything one landing sounds, and what caused it. The numbers outside
/// `later` are the first blow's.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Strike {
    pub partials: Vec<Partial>,
    /// The piece stopping, and the ground giving.
    pub click: Pulse,
    pub thump: Pulse,
    pub later: Vec<Hit>,
    pub mass_g: u32,
    pub speed_mm_s: u32,
    /// How long a corner that strikes stays in touch, in the first blow.
    pub contact_us: u32,
}

impl Strike {
    /// The first blow's sound, and the whole landing's, pJ.
    pub fn first(&self) -> i64 { self.partials.iter().map(|p| p.pj).sum::<i64>() + self.click.pj + self.thump.pj }
    pub fn energy(&self) -> i64 { self.first() + self.later.iter().map(Hit::energy).sum::<i64>() }
    /// The loudest ringing pitch, Hz.
    pub fn pitch(&self) -> u32 { self.partials.iter().max_by_key(|p| p.pj).map_or(0, |p| (p.dhz + 5) / 10) }
    /// The lowest that can be made out: within 30 dB of the loudest.
    pub fn lowest(&self) -> u32 { let top = self.partials.iter().map(|p| p.pj).max().unwrap_or(0); self.partials.iter().filter(|p| p.pj > top / 1000).map(|p| (p.dhz + 5) / 10).min().unwrap_or(0) }
}

/// How a piece comes down: the vertical and its spin (rad/s), both in its own
/// frame, and how fast its middle falls, m/s.
/// `grass` stands on the ground; without `rattle` only the first blow is
/// followed.
#[derive(Copy, Clone, Debug)]
pub struct Fall { pub up: [f64; 3], pub speed: f64, pub spin: [f64; 3], pub grass: bool, pub rattle: bool }

/// Standing grass over the ground: how tall, m, and what it pushes back with
/// when pressed flat, Pa (as the square of how far: it packs) [guess, set so a
/// real spoon lost as much of its ring on a lawn, against paving, as was
/// recorded: about 32 dB]. It slows what falls into it and gives nothing back.
const GRASS: (f64, f64) = (0.04, 5_000.0);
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
const FOLLOW: f64 = 0.7;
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
#[derive(Default)]
struct Blow { from: f64, /* start, s */ impulse: f64, peak: f64, flow: f64, top: f64, last: f64, speed: f64, share: Vec<f64>, square: f64, jerk: f64, corner: [f64; 2], was: f64 }

/// The sound of `ring` landing on `ground` as `fall` says. `piece` is the
/// seed of its own crookedness, `place` of the ground's bumps.
pub fn strike(ring: &Ring, own: &Material, ground: &Material, fall: Fall, piece: u64, place: u64) -> Option<Strike> { trace(ring, own, ground, fall, piece, place, &mut |_, _, _, _| {}) }

/// The same, showing each step to `watch`: the time, s, the corners (in the
/// piece's frame, from its middle), the vertical and the middle's height, m.
pub fn trace(ring: &Ring, own: &Material, ground: &Material, fall: Fall, piece: u64, place: u64, watch: &mut dyn FnMut(f64, &[[f64; 3]], [f64; 3], f64)) -> Option<Strike> {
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

    let arm: Vec<[f64; 3]> = outline(ring, own, half, piece).into_iter().map(|n| sub(n, ring.com)).collect();
    let bump: Vec<f64> = (0..arm.len()).map(|i| (fv_core::rng::hash(place, i as u64, 0x6275_6d70, 1) >> 44) as f64 / 1_048_576.0 * rough).collect();

    // Hertz's contact time for one point of touch: how finely to step, and
    // which modes such a blow can reach.
    let hertz = 2.87 * fifth_root(mass * mass / (radius * e_star * e_star * bumps * bumps * speed));
    let time0 = hertz.max(PI / 2.0 * (mass / (TAU * radius * bumps * hard)).sqrt());
    let modes: Vec<&crate::modes::Mode> = ring.modes.iter().filter(|m| m.omega < (TAU * 16.0 / time0).min(TAU * 16_000.0)).collect();
    let k = 4.0 / 3.0 * e_star * bumps * radius.sqrt();
    let top = modes.iter().map(|m| m.omega).fold(1.0, f64::max);
    let dt = (0.25 / top).min(time0 / 80.0);
    // What the ground carries away as waves, a second and a square metre.
    let wave = (ground.density * ground.young).sqrt();
    // The share of its shadow each lower corner stands for.
    let shade = ring.volume / half / arm.len() as f64;
    // The strip of a round edge sunk this deep, where the ground's bumps reach
    // up to it; but rock on rock meets only at those bumps.
    let area = |deep: f64| if brittle { TAU * radius * bumps * deep } else { ring.span * 2.0 * (2.0 * radius * deep).sqrt() * (deep / rough).min(1.0) }.min(shade);
    let inertia = crate::modes::invert(ring.inv_inertia);

    // The piece as a rigid body and its modes, pressed on by a Hertz spring at
    // each touching corner that yields where it crushes. What the modes hold
    // when a blow is over is what it rings with, so a blow can't give them
    // more than it had.
    let (mut up, mut spin) = (fall.up, fall.spin);
    let clear = |up: [f64; 3], z: f64| arm.iter().zip(&bump).map(|(r, b)| z + dot(*r, up) - b).fold(f64::INFINITY, f64::min);
    // The middle's height, the lowest corner just touching.
    let mut z = -clear(up, 0.0) + if fall.grass { GRASS.0 } else { 0.0 };
    let mut phi = vec![0.0; modes.len()];
    let mut v = -fall.speed;
    let (mut q, mut qv) = (vec![0.0; modes.len()], vec![0.0; modes.len()]);
    let mut dent = vec![0.0f64; arm.len()];
    let mut spring_of = vec![k; arm.len()];
    let mut pushed = vec![0.0f64; arm.len()];
    let mut gen = vec![0.0; modes.len()];
    let mut blow = Blow::default();
    let mut on = false;
    let mut out: Vec<(Blow, Vec<f64>)> = Vec::new();
    let mut t = 0.0;
    for _ in 0..STEPS {
        watch(t, &arm, up, z);
        let (mut total, mut moment, mut flow, mut fastest, mut brush) = (0.0, [0.0; 3], 0.0, 0.0f64, 0.0);
        gen.fill(0.0);
        let mut near = f64::INFINITY;
        for i in 0..arm.len() {
            let h = z + dot(arm[i], up) - bump[i];
            near = near.min(h);
            if fall.grass && h < GRASS.0 && -(v + dot(cross(spin, arm[i]), up)) > 0.0 {
                let x = (1.0 - h / GRASS.0).min(1.0);
                let f = GRASS.1 * x * x * shade;
                brush += f;
                let m = cross(arm[i], up);
                for a in 0..3 { moment[a] += m[a] * f }
            }
            if h > 0.001 { pushed[i] = 0.0; continue }
            let mut deep = -h;
            for ((p, m), q) in phi.iter_mut().zip(&modes).zip(&q) { *p = dot(m.phi[i], up); deep -= *p * q }
            let d = deep - dent[i];
            if d <= 0.0 { pushed[i] = 0.0; continue }
            let sink = -(v + dot(cross(spin, arm[i]), up)) - dot_n(&phi, &qv);
            let (mut f, yields) = (spring_of[i] * d * d.sqrt(), hard * area(deep));
            if f > yields {
                // It crushes: the dent grows until the rest springs back
                // with just the yielding force. A crushed spot is flatter
                // than it was, so stiffer to let go, and gives less back
                // (Thornton 1997; without it things bounce too high).
                f = yields;
                let a = (area(deep) / bumps / PI).sqrt();
                spring_of[i] = k.max(4.0 / 3.0 * e_star * bumps * (4.0 / 3.0 * e_star * bumps * a * a * a / f).sqrt());
                dent[i] = deep - two_thirds(f / spring_of[i]);
            }
            f = (f + wave * area(deep) * sink).clamp(0.0, yields);
            total += f;
            flow += area(deep) * sink.max(0.0);
            fastest = fastest.max(sink);
            if blow.share.is_empty() { blow.share = vec![0.0; arm.len()] }
            blow.share[i] += f * dt;
            blow.corner[0] += f * f * dt;
            blow.corner[1] += (f - pushed[i]) * (f - pushed[i]) / dt;
            pushed[i] = f;
            let m = cross(arm[i], up);
            for a in 0..3 { moment[a] += m[a] * f }
            for (g, p) in gen.iter_mut().zip(&phi) { *g += p * f }
        }
        // A blow is over when its push has all but gone, and not only for the
        // moment a shiver of the piece takes; what comes after is another.
        if total > 0.0 && !on && total > 2.0 * mass * G { on = true; blow.from = t }
        if on {
            blow.impulse += total * dt;
            blow.square += total * total * dt;
            blow.jerk += (total - blow.was) * (total - blow.was) / dt;
            blow.was = total;
            blow.speed = blow.speed.max(fastest);
            if total > blow.peak { blow.peak = total }
            if total > 0.1 * blow.peak { blow.last = t }
            if flow > blow.flow { blow.flow = flow; blow.top = t }
            if t - blow.last > (0.3 * time0).max(0.001) {
                on = false;
                let held = modes.iter().zip(q.iter_mut().zip(qv.iter_mut())).map(|(m, (q, w))| { let e = 0.5 * (*w * *w + m.omega * m.omega * *q * *q); (*q, *w) = (0.0, 0.0); e }).collect();
                out.push((core::mem::take(&mut blow), held));
                if out.len() >= HITS || !fall.rattle { break }
            }
        } else if total == 0.0 { blow.share.clear() }
        // In the air nothing changes fast: a longer step, but not past the
        // next touch.
        let quick = v.abs() + (dot(spin, spin)).sqrt() * ring.reach;
        let step = if total > 0.0 || on || near < 0.0 { dt } else { (0.3 * near / quick.max(0.05)).min(0.05 / dot(spin, spin).sqrt().max(1.0)).min(0.001).max(dt) };
        v += ((total + brush) / mass - G) * step;
        z += v * step;
        // (Turning: a midpoint step, then what spin energy it had is put back,
        // or a thin stick would spin itself up in the air.)
        let turn = |w: [f64; 3]| { let l: [f64; 3] = core::array::from_fn(|a| dot(inertia[a], w)); let g = cross(w, l); let t: [f64; 3] = core::array::from_fn(|a| moment[a] - g[a]); core::array::from_fn::<f64, 3, _>(|a| dot(ring.inv_inertia[a], t)) };
        let spun = |w: [f64; 3]| dot(w, core::array::from_fn(|a| dot(inertia[a], w)));
        let before = spun(spin);
        let half_way = turn(spin);
        let push = turn(core::array::from_fn(|a| spin[a] + 0.5 * step * half_way[a]));
        for a in 0..3 { spin[a] += push[a] * step }
        if total == 0.0 && brush == 0.0 { let now = spun(spin); if now > 0.0 { let f = (before / now).sqrt(); for w in spin.iter_mut() { *w *= f } } }
        let du = cross(up, spin);
        for a in 0..3 { up[a] += du[a] * step }
        let n = dot(up, up).sqrt();
        for u in up.iter_mut() { *u /= n }
        if total > 0.0 || on { for ((q, w), (m, g)) in q.iter_mut().zip(qv.iter_mut()).zip(modes.iter().zip(&gen)) { *w += (*g - m.omega * m.omega * *q) * dt; *q += *w * dt } }
        t += step;
        if t > FOLLOW { break }
        // Lying still: what is left could at most let it settle.
        let moving = v * v + dot(spin, core::array::from_fn(|a| dot(inertia[a], spin))) / mass + 2.0 * G * near.max(0.0);
        if !on && !out.is_empty() && moving < SETTLED * SETTLED { break }
    }
    if on && blow.peak > 0.0 { let held = modes.iter().zip(q.iter().zip(&qv)).map(|(m, (q, w))| 0.5 * (w * w + m.omega * m.omega * q * q)).collect(); out.push((blow, held)) }

    // Each blow's sound.
    let give = e_own / (e_own + ground.young);
    let mut rates: Vec<(f64, f64)> = Vec::new(); // radiated, and all, 1/s
    let mut hits: Vec<Hit> = Vec::new();
    let start = out.first()?.0.from;
    let mut touch = 0;
    for (b, held) in &out {
        // The length of the half-sine push with this impulse and this peak.
        let time = PI * b.impulse / (2.0 * b.peak);
        // And of the one that changes as sharply, however many corners come
        // down one after another: for a half-sine, π√(∫F²/∫(dF/dt)²).
        let sharp = (PI * (b.square / b.jerk).sqrt()).min(time);
        if rates.is_empty() {
            let all: f64 = b.share.iter().sum();
            touch = (PI * (b.corner[0] / b.corner[1]).sqrt() * 1e6 + 0.5) as u32;
            let w: Vec<f64> = b.share.iter().map(|s| s / all).collect();
            let spots = 1.0 / w.iter().map(|v| v * v).sum::<f64>();
            // What it then lies on. Soil keeps the dent it took, so the whole
            // patch stays in touch; hard ground holds it only at points, by
            // its weight.
            let patch = (b.peak / hard).min(spots * ring.cell);
            let held = if soft { 1.0 } else { (mass * G / b.peak).min(1.0) };
            let spring = 2.0 * e_star * (patch * held / PI).sqrt();
            let dash = wave * patch * held;
            rates = modes.iter().map(|m| {
                let sit: f64 = w.iter().zip(&m.phi).map(|(w, p)| { let p = dot(*p, fall.up); w * p * p }).sum();
                let into_ground = spring * spring * dash / (spring * spring + m.omega * m.omega * dash * dash) + ground.loss * spring / m.omega;
                let ka = m.omega * half / C;
                let x = PI / 2.0 * ka * ka * ka; // a cylinder shaking side to side (Junger & Feit)
                let radiated = RHO * C * ring.surface * x / (1.0 + x) / mass;
                (radiated, own.loss * m.omega + radiated + into_ground * sit)
            }).collect();
        }
        // The piece stops: a sphere of its volume jerked to rest is a dipole,
        // P = (dF/dt)²/(12πρc³), F the air's share of the push. Weaker once
        // the pulse is short beside the piece.
        let short = PI * half / (C * sharp);
        let share = 1.5 * RHO * ring.volume / mass;
        let click = share * share * b.jerk / (12.0 * PI * RHO * C * C * C) / (1.0 + short * short);
        // The ground gives, and the piece rides on it like a weight on a
        // spring that loses itself in waves: half a swing is the touch, and it
        // dies as e^(−ζωt) with ζ about 0.3 for a boulder on soil (Lysmer and
        // Richart 1966: 0.425/√B). The patch moves its air over a half-space:
        // E = ρ(Av)²ω/(8πcζ(1 + ζ²)).
        let flow = b.flow * give;
        let thump = RHO * flow * flow * PI / time / (8.0 * PI * C * SWAY * (1.0 + SWAY * SWAY));
        let us = (time * 1e6 + 0.5) as u32;
        // No blow sounds with more than the piece brought, and after the first
        // what toppling over could add, whatever these formulas make of one
        // as thin as a hair (nor with more than a kilojoule, so that no sum of
        // them overflows).
        let topple = if hits.is_empty() { 0.0 } else { 2.0 * G * ring.reach };
        let most = (mass * (0.5 * speed * speed + topple)).min(1_000.0);
        let pj = |joules: f64| (joules.clamp(0.0, most) * 1e12) as i64;
        hits.push(Hit {
            after_us: ((b.from - start) * 1e6 + 0.5) as u32,
            ring: held.iter().zip(&rates).map(|(e, (radiated, rate))| pj(e * radiated / rate)).collect(),
            click: Pulse { us: (sharp * 1e6 + 0.5) as u32, rise_us: 0, pj: pj(click) },
            thump: Pulse { us, rise_us: ((b.top - b.from) * 1e6 + 0.5) as u32, pj: pj(thump) },
            speed_mm_s: (b.speed * 1000.0 + 0.5) as u32,
        });
    }
    // Modes no blow makes heard are left out, and blows 50 dB under the first.
    let best: Vec<i64> = (0..modes.len()).map(|n| hits.iter().map(|h| h.ring[n]).max().unwrap_or(0)).collect();
    let loudest = best.iter().copied().max().unwrap_or(0);
    let keep: Vec<usize> = (0..modes.len()).filter(|&n| best[n] > 0 && best[n] > loudest / 100_000).collect();
    for h in hits.iter_mut() { h.ring = keep.iter().map(|&n| h.ring[n]).collect() }
    let first = hits.remove(0);
    let top = first.energy().max(hits.iter().map(Hit::energy).max().unwrap_or(0));
    hits.retain(|h| h.energy() > top / 100_000);
    Some(Strike {
        partials: keep.iter().zip(&first.ring).map(|(&n, &pj)| Partial { dhz: (modes[n].omega / TAU * 10.0 + 0.5) as u32, rate: (rates[n].1 + 0.5).max(1.0) as u32, pj }).collect(),
        click: first.click,
        thump: first.thump,
        later: hits,
        mass_g: (mass * 1000.0 + 0.5) as u32,
        speed_mm_s: (speed * 1000.0 + 0.5) as u32,
        contact_us: touch,
    })
}

//! Playback: heard events become audio. Floating point is fine here — this
//! half only ever feeds a loudspeaker, never the simulation.
//!
//! Everything is synthesised:
//! - continuous voices (roar, wind, patter, simmer) are white noise run
//!   through a fixed bank of octave band-pass filters, each voice mixing
//!   the bands to its own heard levels (a handful of shared banks keeps
//!   the filter count flat however many voices play);
//! - a knock is the struck piece's own modes, each a decaying sine, with the
//!   push of air as it stops and as the ground gives, and what cracked in it;
//! - a fire's roar is a low, all but steady noise;
//! - a rustle is leaves brushing, a hiss that flickers with their touches;
//! - a voice is the flow of air through a throat, chopped by its folds, rushing,
//!   and ringing in the tube of the mouth;
//! - feet, falls and mouths are knocks with nothing that rings, and wings a
//!   hiss that swells with each beat;
//! - rain is its drops one by one: a leaf's flap, a pat, or the ring of the
//!   bubble a drop traps;
//! - a pop is a pocket of gas let go, its air ringing as it empties;
//! - other transients (a bubble) are short enveloped noise bursts
//!   band-passed at their energy centroid, or a rising damped sine for a
//!   bubble.
//!
//! Levels: full scale (amplitude 1.0) is pinned to 100 dB SPL, so an
//! intensity I pW/m² (0 dB SPL = 1 pW/m²) plays at amplitude √I × 10⁻⁵.
//! A soft clip keeps a close explosion from wrapping.

use crate::event::{How, Kind, BANDS, BAND_HZ};
use crate::hear::Heard;

pub const TICKS_PER_S: u32 = 20;

/// Amplitude for an intensity in pW/m² (100 dB SPL = full scale).
pub fn amp_of(i_pw_m2: i64) -> f32 { (i_pw_m2.max(0) as f32).sqrt() * 1e-5 }

// ---- filters ------------------------------------------------------------

#[derive(Clone, Copy, Default)]
struct Biquad { b0: f32, b1: f32, b2: f32, a1: f32, a2: f32, x1: f32, x2: f32, y1: f32, y2: f32 }

impl Biquad {
    /// RBJ band-pass (constant peak gain), centre `f`, quality `q`.
    fn bandpass(sr: f32, f: f32, q: f32) -> Biquad {
        let w = 2.0 * core::f32::consts::PI * (f / sr).min(0.49);
        let (sw, cw) = (w.sin(), w.cos());
        let alpha = sw / (2.0 * q);
        let a0 = 1.0 + alpha;
        Biquad { b0: alpha / a0, b1: 0.0, b2: -alpha / a0, a1: -2.0 * cw / a0, a2: (1.0 - alpha) / a0, ..Default::default() }
    }
    /// RBJ low-pass at `f`, flat below it.
    fn lowpass(sr: f32, f: f32) -> Biquad {
        let w = 2.0 * core::f32::consts::PI * (f / sr).clamp(1e-4, 0.45);
        let (sw, cw) = (w.sin(), w.cos());
        let a0 = 1.0 + sw / core::f32::consts::SQRT_2;
        let b = (1.0 - cw) / a0;
        Biquad { b0: b / 2.0, b1: b, b2: b / 2.0, a1: -2.0 * cw / a0, a2: (2.0 - a0) / a0, ..Default::default() }
    }
    /// Another filter's shape, keeping what this one holds.
    fn retune(&mut self, to: Biquad) { *self = Biquad { x1: self.x1, x2: self.x2, y1: self.y1, y2: self.y2, ..to } }
    #[inline]
    fn run(&mut self, x: f32) -> f32 {
        let y = self.b0 * x + self.b1 * self.x1 + self.b2 * self.x2 - self.a1 * self.y1 - self.a2 * self.y2;
        self.x2 = self.x1; self.x1 = x;
        self.y2 = self.y1; self.y1 = y;
        y
    }
}

/// What brings white noise (±1, even) through a [`Biquad::bandpass`] to a
/// level of 1. That filter lets through α/(1 + α) of the noise's power, which
/// is 1/3; so left alone an octave plays 3 dB under the one above it, and
/// 63 Hz 21 dB under 8 kHz.
fn noise_level(sr: f32, f: f32, q: f32) -> f32 {
    let alpha = (2.0 * core::f32::consts::PI * (f / sr).min(0.49)).sin() / (2.0 * q);
    (3.0 * (1.0 + alpha) / alpha).sqrt()
}

/// One shared noise source split into the octave bands, each by two filters in
/// a row: with one, an octave leaked so far into the next that a fire's roar
/// hissed two octaves above where it ends.
struct Bank { rng: u64, filters: [[Biquad; 2]; BANDS], level: [f32; BANDS], out: [f32; BANDS] }

impl Bank {
    fn new(sr: f32, seed: u64) -> Bank {
        let filters: [[Biquad; 2]; BANDS] = core::array::from_fn(|b| [Biquad::bandpass(sr, BAND_HZ[b] as f32, 0.9); 2]);
        // What a click leaves of itself is what a noise keeps of its power,
        // and even noise in ±1 has a power of 1/3.
        let level = filters.map(|mut f| {
            let mut left = 0.0;
            for i in 0..(sr * 0.2) as u32 { let x = f[0].run(if i == 0 { 1.0 } else { 0.0 }); let y = f[1].run(x); left += y * y }
            (3.0 / left).sqrt()
        });
        Bank { rng: seed | 1, filters, level, out: [0.0; BANDS] }
    }
    #[inline]
    fn step(&mut self) {
        let n = white(&mut self.rng);
        // Each band at a level of 1 (rms), whatever its width, so that what is
        // heard is what the heard levels say.
        for b in 0..BANDS { let x = self.filters[b][0].run(n); self.out[b] = self.filters[b][1].run(x) * self.level[b] }
    }
}

#[inline]
fn white(rng: &mut u64) -> f32 {
    // xorshift64*, mapped to ±1.
    let mut x = *rng;
    x ^= x >> 12; x ^= x << 25; x ^= x >> 27;
    *rng = x;
    ((x.wrapping_mul(0x2545F4914F6CDD1D) >> 40) as i32 - (1 << 23)) as f32 / (1 << 23) as f32
}

// ---- voices -------------------------------------------------------------

struct Cont {
    bank: usize,
    gain: [f32; BANDS],
    target: [f32; BANDS],
    pan: f32,
    pan_t: f32,
    send: Goes,
    /// Ticks since it was last fed (dropped after a few quiet ones).
    quiet: u32,
    /// A flame's puffing.
    puff: Option<(Wander, [Biquad; 2])>,
    /// Leaves brushing.
    brush: Option<Brush>,
    /// Drops landing (instead of the noise bank).
    stir: Option<Rustle>,
    /// Wings beating: where in a beat, and how many a second.
    beat: Option<(f32, f32)>,
}

/// Something that wanders smoothly about 1, `part` either way, `hz` times a
/// second.
struct Wander { hz: f32, part: f32, at: f32, from: f32, to: f32, rng: u64 }

impl Wander {
    fn new(hz: f32, part: f32, seed: u64) -> Wander { Wander { hz, part, at: 0.0, from: 1.0, to: 1.0, rng: seed | 1 } }
    #[inline]
    fn step(&mut self, sr: f32) -> f32 {
        self.at += self.hz / sr;
        if self.at >= 1.0 { self.at -= 1.0; self.from = self.to; self.to = 1.0 + self.part * white(&mut self.rng) }
        self.from + (self.to - self.from) * self.at * self.at * (3.0 - 2.0 * self.at)
    }
}

/// Leaves brushing past each other. Each touch is a breath of hiss for as long
/// as they slide, and in a tree so many overlap that what is left of them is
/// a flicker in the hiss; only in the faintest air do single ones stand out.
struct Brush { touches: f32, slide_s: f32, first: f32, power: f32, sway: Wander, rng: u64 }

impl Brush {
    /// The hiss's amplitude this sample; its power is 1 on average.
    #[inline]
    fn step(&mut self, sr: f32) -> f32 {
        // (More at once can't be told from a steady hiss.)
        let rate = (self.touches * self.sway.step(sr)).clamp(0.01, 4_000.0);
        let fall = 2.0 / (self.slide_s * sr); // it rises and dies within the slide
        let u = 0.5 + 0.5 * white(&mut self.rng);
        // Some press harder: one to three times the least, 1 on average.
        if u < rate / sr { self.first += (0.5 + u * sr / rate) / (rate * self.slide_s * 0.5) }
        self.power += (self.first - self.power) * fall;
        self.first -= self.first * fall;
        self.power.max(0.0).sqrt()
    }
}

/// How a wing's hiss swells through a beat (`at`, 0 to 1): by the wing's own
/// speed to the 5/2, half the power going up, when it is partly folded
/// [guess]. Its power is 1 on average (|sin|⁵ has a mean of 16/15π).
fn sweep(at: f32) -> f32 {
    let x = (2.0 * core::f32::consts::PI * at).sin();
    let a = x.abs();
    a * a * a.sqrt() * if x > 0.0 { 1.98 } else { 1.4 }
}

/// Drops landing at random, some hard and most softly.
struct Rustle { touches: f32, fade: f32, rng: u64 }

/// Past this many touches a second none stands out: fewer, stronger ones
/// sound the same.
const MOST_TOUCHES: f32 = 800.0;

/// One touch: a flap that dies within a cycle or two.
struct Flap { c: f32, s: f32, cw: f32, sw: f32, a: f32, fade: f32, left: u32, pan: f32, send: Send }

impl Rustle {
    /// Whether a drop lands in this sample, and what flaps.
    #[inline]
    fn step(&mut self, sr: f32, gain: &[f32; BANDS], pan: f32) -> Option<Flap> {
        let rate = self.touches.min(MOST_TOUCHES);
        if 0.5 + 0.5 * white(&mut self.rng) >= rate / sr { return None }
        let all: f32 = gain.iter().map(|g| g * g).sum();
        if all <= 0.0 { return None }
        // Which octave, by how much of the sound arrives in each.
        let mut u = (0.5 + 0.5 * white(&mut self.rng)) * all;
        let mut b = 0;
        while b + 1 < BANDS && u > gain[b] * gain[b] { u -= gain[b] * gain[b]; b += 1 }
        let f = (BAND_HZ[b] as f32 * (0.5 * white(&mut self.rng)).exp2()).min(0.4 * sr);
        // Its share of the power, times how hard this one was: mean 1, a few
        // many times that.
        let hard = { let v = (0.5 + 0.5 * white(&mut self.rng)).max(0.02); 0.36 / v.powf(0.7) };
        let w = 2.0 * core::f32::consts::PI * f / sr;
        // Up as often as down: all one way, they would add to a steady push.
        let way = if white(&mut self.rng) < 0.0 { -1.0 } else { 1.0 };
        Some(Flap { c: 1.0, s: 0.0, cw: w.cos(), sw: w.sin(), a: way * (all / rate.max(1e-3) * hard * 4.0 * self.fade * f).sqrt(), fade: (-self.fade * f / sr).exp(), left: (6.0 / self.fade * sr / f) as u32 + 1, pan, send: Send::default() })
    }
}

/// A pocket of gas bursting out of wood, sample by sample. The crack runs in
/// jerks. Each lets gas go at once (a click), sets the air in the pocket
/// swinging (a bigger pocket lower), and blows a jet that hisses until the
/// pocket is empty. The swing is short-lived: air forced through a slit loses
/// most of its motion at each pass, so it is a thump or a snap, not a note.
struct Snap { wait: u32, pan: f32, send: Send, age: usize, wave: Vec<f32> }

/// How sharply a pocket rings: the swings it takes to lose 95 % of its energy
/// [guess: a slit whose jet carries off half its motion at each pass].
const SNAP_Q: f32 = 1.5;
/// The jet's hiss beside the swing's height at the start [guess].
const SNAP_JET: f32 = 0.35;

impl Snap {
    fn new(p: &crate::fire::Pop, h: &Heard, sr: f32) -> Snap {
        let mut rng = h.seed | 1;
        let empty = (p.us as f32 * 1e-6 * sr).max(1.0);
        let w = 2.0 * core::f32::consts::PI * (p.hz() as f32).min(0.4 * sr) / sr;
        let mut wave = vec![0.0f32; (empty * 6.0) as usize + 8];
        for k in 0..(p.um / 500).clamp(1, 6) {
            let (at, tall) = if k == 0 { (0, 1.0) } else { (((0.5 + 0.5 * white(&mut rng)) * empty) as usize + 1, 0.35 + 0.3 * white(&mut rng)) };
            // No two hollows alike: each new opening swings a little apart.
            let w = w * (1.0 + 0.25 * white(&mut rng));
            for (i, y) in wave[at..].iter_mut().enumerate() {
                let t = i as f32;
                *y += tall * ((w * t).cos() * (-w * t / (2.0 * SNAP_Q)).exp() + SNAP_JET * white(&mut rng) * (-t / empty).exp());
            }
        }
        let all: f32 = wave.iter().map(|x| x * x).sum();
        let scale = amp_of((h.total() as f32 * sr) as i64) / all.max(1e-12).sqrt();
        for y in wave.iter_mut() { *y *= scale }
        Snap { wait: (h.delay_us as u64 * sr as u64 / 1_000_000) as u32, pan: pan_of(h.towards), send: Send::default(), age: 0, wave }
    }
}

/// A landing: each mode a decaying sine, struck again by every blow, and the
/// pushes of the air. All its numbers are the piece's own ([`crate::strike`]).
struct Knock {
    wait: u32,
    pan: f32,
    send: Send,
    /// (cos, sin of the step; cos, sin of the phase; amplitude; decay).
    ring: Vec<[f32; 6]>,
    /// Each blow: the sample it starts at, how many it lasts, and what it adds
    /// to each mode, as power.
    blows: Vec<(u32, f32, Vec<f32>)>,
    /// The clicks and thumps, sample by sample.
    push: Vec<f32>,
    age: u32,
    left: u32,
}

impl Knock {
    fn new(s: &crate::strike::Strike, h: &Heard, sr: f32) -> Knock {
        let mut slowest = 1e9f32;
        let heard: Vec<bool> = s.partials.iter().map(|p| (p.dhz as f32) < 4.5 * sr).collect();
        let rates: Vec<f32> = s.partials.iter().map(|p| p.rate.max(1) as f32).collect();
        let ring = s.partials.iter().zip(&heard).filter(|(_, h)| **h).map(|(p, _)| {
            // Its power falls as e^(−rate·t), so its amplitude at half that.
            let rate = p.rate.max(1) as f32;
            slowest = slowest.min(rate);
            let w = 2.0 * core::f32::consts::PI * p.dhz as f32 / 10.0 / sr;
            [w.cos(), w.sin(), 1.0, 0.0, 0.0, (-0.5 * rate / sr).exp()]
        }).collect::<Vec<_>>();
        let first: Vec<i64> = s.partials.iter().map(|p| p.pj).collect();
        let all = core::iter::once((0, &first, &s.click, &s.thump, &s.crunch)).chain(s.later.iter().map(|h| (h.after_us, &h.ring, &h.click, &h.thump, &h.crunch)));
        let (mut blows, mut push) = (Vec::new(), Vec::new());
        for (nth, (after_us, pj, click, thump, crunch)) in all.enumerate() {
            let at = (after_us as f32 * 1e-6 * sr) as usize;
            let t = click.us.max(1) as f32 * 1e-6;
            let (n, amp) = (t * sr, amp_of((click.pj as f32 / t) as i64) * core::f32::consts::SQRT_2);
            let thud = thud(thump, sr);
            let cracks = cracks(crunch, h.seed ^ (nth as u64) << 40, sr);
            let len = at + thud.len().max(n as usize + 1).max(cracks.len());
            if push.len() < len { push.resize(len, 0.0) }
            for (o, v) in push[at..].iter_mut().zip(&cracks) { *o += v }
            for (o, v) in push[at..].iter_mut().zip(&thud) { *o += v }
            // (The push eases in and out, so its two swings do too.)
            // Flesh takes hold and lets go more gently still: a corner at either
            // end of its push is a knock of its own, far higher than the push, and
            // made feet sound of wood. (As much energy: 3.2 is what the ends lose.)
            let soft = matches!(h.kind, Kind::Tread | Kind::Mouth);
            for i in 0..n as usize {
                let x = i as f32 / n;
                let ends = if soft { let s = (core::f32::consts::PI * x).sin(); s * s * 3.2f32.sqrt() } else { 1.0 };
                push[at + i] += amp * ends * (2.0 * core::f32::consts::PI * x).sin()
            }
            blows.push((at as u32, n.max(1.0), pj.iter().zip(&rates).zip(&heard).filter(|(_, h)| **h).map(|((&pj, rate), _)| { let a = amp_of((pj as f32 * rate) as i64); 2.0 * a * a }).collect()));
        }
        let ring_s = if ring.is_empty() { 0.0 } else { (18.0 / slowest).min(4.0) }; // down 78 dB
        let last = blows.last().map_or(0, |b| b.0 + b.1 as u32);
        Knock { wait: (h.delay_us as u64 * sr as u64 / 1_000_000) as u32, pan: pan_of(h.towards), send: Send::default(), ring, age: 0, left: (last + (ring_s * sr) as u32).max(push.len() as u32) + 1, blows, push }
    }
    #[inline]
    fn step(&mut self) -> f32 {
        // The modes are driven while each contact lasts, then ring free.
        for (at, n, add) in &self.blows {
            if self.age < *at { break }
            let x = (self.age - at) as f32 / n;
            if x >= 1.0 { continue }
            let more = 6.0 * x * (1.0 - x) / n;
            for (r, a) in self.ring.iter_mut().zip(add) { r[4] = (r[4] * r[4] + a * more).sqrt() }
        }
        let mut s = 0.0;
        for r in self.ring.iter_mut() {
            let (c, q) = (r[2] * r[0] - r[3] * r[1], r[2] * r[1] + r[3] * r[0]);
            (r[2], r[3]) = (c, q);
            s += q * r[4];
            r[4] *= r[5];
        }
        let push = self.push.get(self.age as usize).copied().unwrap_or(0.0);
        self.age += 1;
        self.left -= 1;
        s + push
    }
}

/// The ground giving under a heavy thing: it is pushed down as fast as the
/// contact worked out, and then the thing rides on it, down and up, each half
/// swing as long as the touch and dying as [`crate::strike::SWAY`] says. What
/// is heard is how that flow of air changes.
fn thud(p: &crate::strike::Pulse, sr: f32) -> Vec<f32> {
    if p.pj <= 0 { return Vec::new() }
    let n = (p.us.max(1) as f32 * 1e-6 * sr).max(6.0);
    let rise = (p.rise_us as f32 * 1e-6 * sr).clamp(n / 6.0, n);
    let fade = crate::strike::SWAY as f32;
    let flow = |i: usize| {
        let start = (i as f32 / rise).min(1.0);
        let a = core::f32::consts::PI * (i as f32 - 0.5 * rise).max(0.0) / n;
        start * start * (3.0 - 2.0 * start) * (-fade * a).exp() * (a.cos() - fade * a.sin())
    };
    let mut v: Vec<f32> = (0..(n * 6.0) as usize).map(|i| flow(i + 1) - flow(i)).collect();
    let all: f32 = v.iter().map(|x| x * x).sum();
    let scale = amp_of((p.pj as f32 * sr) as i64) / all.max(1e-12).sqrt();
    for x in v.iter_mut() { *x *= scale }
    v
}

/// Something loose cracking as it packs: many small breaks, most weak and a few
/// strong, thickest where the push is hardest. Each is a tick of noise a few
/// swings long at a pitch of its own, never a clean ring: what breaks is
/// ragged, and lies against its neighbours.
fn cracks(c: &crate::strike::Crunch, seed: u64, sr: f32) -> Vec<f32> {
    if c.pj <= 0 || c.cracks == 0 { return Vec::new() }
    let mut rng = seed | 1;
    let long = (c.us as f32 * 1e-6 * sr).max(1.0);
    let many = c.cracks.min(MOST_CRACKS) as f32;
    let each = c.pj as f32 * sr / many;
    let mut v = vec![0.0f32; (long + 0.05 * sr) as usize];
    for at in 0..long as usize {
        let mut u = || 0.5 + 0.5 * white(&mut rng);
        let x = at as f32 / long;
        if u() * long >= many * if x < 0.5 { 4.0 * x } else { 4.0 - 4.0 * x } { continue }
        let f = (c.hz.max(50) as f32 * (2.4 * (u() - 0.5)).exp2()).min(0.4 * sr);
        let (n, mut band) = (3.0 * sr / f + 2.0, Biquad::bandpass(sr, f, 0.8));
        let alpha = (2.0 * core::f32::consts::PI * f / sr).sin() / 1.6;
        let a = 0.1 / (0.1 + u()) * amp_of(each as i64) / (CRACK_TALL * CRACK_LONG * n * alpha / (1.0 + alpha) / 3.0).sqrt();
        for (i, y) in v[at..].iter_mut().take((2.0 * n) as usize).enumerate() { let t = i as f32 / n; *y += a * band.run(white(&mut rng)) * (4.0 * t).min(1.0) * (-3.0 * t).exp() }
    }
    v
}

/// A crack's strength squared, on average, and how much of its length it holds
/// its height for, as power: what brings all of them to the energy heard.
const CRACK_TALL: f32 = 0.0909;
const CRACK_LONG: f32 = 0.0647;
/// Past this many in one blow none stands out.
const MOST_CRACKS: u32 = 400;

/// A tick of a voice as it is played: at each look, the flow, m³/s, the pitch, how
/// it shuts and how much it chops, the two hisses' levels and the second's
/// pitch, and the tube's.
type Sheet = [[f32; 7 + 4]; crate::voice::LOOKS + 1];
/// What is said in a tick.
type Spoken = [crate::mumble::Frame; crate::voice::LOOKS + 1];

/// How long a piece of sound each swing of the folds makes, samples.
const SWING: usize = 1_024;

/// A Fourier transform of [`SWING`] numbers in place, or with `back` its inverse (not
/// divided by their count).
fn transform(re: &mut [f32], im: &mut [f32], back: bool) {
    let n = re.len();
    let mut j = 0;
    for i in 1..n { let mut bit = n >> 1; while j & bit != 0 { j ^= bit; bit >>= 1 } j |= bit; if i < j { re.swap(i, j); im.swap(i, j) } }
    let mut long = 2;
    while long <= n {
        let turn = 2.0 * std::f64::consts::PI / long as f64 * if back { 1.0 } else { -1.0 };
        for k in 0..long / 2 {
            let (s, c) = (turn * k as f64).sin_cos();
            let (s, c) = (s as f32, c as f32);
            for a in (k..n).step_by(long) {
                let b = a + long / 2;
                let (x, y) = (re[b] * c - im[b] * s, re[b] * s + im[b] * c);
                (re[b], im[b]) = (re[a] - x, im[a] - y);
                re[a] += x;
                im[a] += y;
            }
        }
        long *= 2;
    }
}

/// How a mouth rings, frequency by frequency: how loud (its natural logarithm) and how
/// late (radians), for the sound that has each soonest: as a real tube does.
type Ringing = (Vec<f32>, Vec<f32>);
fn ringing(parts: &[u8; crate::mumble::PARTS], lost: &[f32], sr: f32) -> Ringing {
    use crate::mumble::{part_db, PARTS, PART_HZ};
    const HALF: usize = SWING / 2;
    let mel = |hz: f32| (1.0 + hz / 700.0).ln();
    let mut re = vec![0.0f32; SWING];
    let mut k = 0;
    for i in 0..=HALF {
        let hz = i as f32 * sr / SWING as f32;
        while k < PARTS - 2 && hz > PART_HZ[k + 1] as f32 { k += 1 }
        let (a, b) = (PART_HZ[k] as f32, PART_HZ[k + 1] as f32);
        let x = ((mel(hz) - mel(a)) / (mel(b) - mel(a))).clamp(0.0, 1.0);
        let (p, q) = (part_db(parts[k]) as f32, part_db(parts[k + 1]) as f32);
        // (Over the last band it falls away, and so it does under the first.)
        let db = p + (q - p) * x - (hz - PART_HZ[PARTS - 1] as f32).max(0.0) / 250.0 - (50.0 - hz).max(0.0);
        // Pa² in each hertz, in the units played (1 Pa is 0.5), as an amplitude.
        re[i] = (db - 94.0) * std::f32::consts::LN_10 / 20.0 + (0.5 * (sr / 2.0).sqrt()).ln() + lost[i];
        if i > 0 && i < HALF { re[SWING - i] = re[i] }
    }
    // Its cepstrum, folded forwards in time.
    let mut im = vec![0.0f32; SWING];
    transform(&mut re, &mut im, true);
    im.fill(0.0);
    for (i, v) in re.iter_mut().enumerate() { *v *= if i == 0 || i == HALF { 1.0 } else if i < HALF { 2.0 } else { 0.0 } / SWING as f32 }
    transform(&mut re, &mut im, false);
    re.truncate(HALF + 1);
    im.truncate(HALF + 1);
    (re, im)
}

/// A tilt of so many nepers an octave, as a turn of phase: π/2 ÷ ln 2.
const TURN: f32 = 2.266_18;
/// How many octaves each frequency is over 700 Hz (to three either way).
fn octaves(sr: f32) -> &'static [f32] {
    static O: std::sync::OnceLock<Vec<f32>> = std::sync::OnceLock::new();
    O.get_or_init(|| (0..=SWING / 2).map(|i| (i.max(1) as f32 * sr / SWING as f32 / 700.0).log2().clamp(-3.0, 3.0)).collect())
}

/// Someone mumbling: at each swing of the folds, as much sound as the mouth's shape makes of
/// one puff, and the rush of air that goes with it.
struct Mutter {
    /// This tick's, and how each of its frames rings, once that is needed.
    said: Option<(Spoken, [Option<Ringing>; crate::voice::LOOKS + 1])>,
    /// What is still to be heard.
    out: Vec<f32>,
    at: usize,
    /// Samples until the next swing.
    due: f32,
    /// How far the pitch has strayed.
    stray: f32,
    noise: u64,
    /// What each frequency has lost on its way here beside 1 kHz (natural logarithms), and
    /// the octaves that was worked out from.
    lost: (Vec<f32>, [u32; BANDS]),
    /// Too many louder ones talk at once.
    drowned: bool,
}
/// How many are heard to talk at once.
const MUMBLERS: usize = 8;

impl Mutter {
    fn new(who: u64) -> Mutter { Mutter { lost: (vec![0.0; SWING / 2 + 1], [1_000; BANDS]), drowned: false, said: None, out: vec![0.0; 2 * SWING], at: 0, due: 0.0, stray: 0.0, noise: who.wrapping_mul(0x2545_f491_4f6c_dd1d) | 1 } }
    fn tick(&mut self, said: Option<Spoken>) {
        // (The end of one tick is the start of the next.)
        let last = self.said.take().and_then(|(s, mut r)| Some((s[crate::voice::LOOKS].parts, r[crate::voice::LOOKS].take()?)));
        self.said = said.map(|s| {
            let mut r: [Option<Ringing>; crate::voice::LOOKS + 1] = Default::default();
            if let Some((parts, ring)) = last { if parts == s[0].parts { r[0] = Some(ring) } }
            (s, r)
        });
    }
    /// How much of each octave gets here, ‰ beside 1 kHz.
    fn loses(&mut self, octaves: [u32; BANDS], sr: f32) {
        if octaves == self.lost.1 { return }
        let at: [f32; BANDS] = core::array::from_fn(|b| (octaves[b].max(1) as f32 / 1_000.0).ln());
        for (i, v) in self.lost.0.iter_mut().enumerate() {
            let x = (i.max(1) as f32 * sr / SWING as f32 / BAND_HZ[0] as f32).log2().clamp(0.0, BANDS as f32 - 1.001);
            *v = at[x as usize] + (at[x as usize + 1] - at[x as usize]) * x.fract();
        }
        self.lost.1 = octaves;
    }
    /// The next sample, `x` looks into the tick.
    #[inline]
    fn step(&mut self, sr: f32, x: f32) -> f32 {
        if self.said.is_some() {
            if self.due <= 0.0 { self.swing(sr, x) }
            self.due -= 1.0;
        }
        let y = core::mem::take(&mut self.out[self.at]);
        self.at = (self.at + 1) % self.out.len();
        y
    }
    fn swing(&mut self, sr: f32, x: f32) {
        const HALF: usize = SWING / 2;
        let Some((said, rings)) = &mut self.said else { return };
        let (k, u) = ((x as usize).min(crate::voice::LOOKS - 1), x - (x as usize) as f32);
        let (a, b) = (&said[k], &said[k + 1]);
        if self.drowned || a.parts == [0; crate::mumble::PARTS] && b.parts == a.parts { self.due += 0.005 * sr; return }
        for j in [k, k + 1] { if rings[j].is_none() { rings[j] = Some(ringing(&said[j].parts, &self.lost.0, sr)) } }
        let (Some(r0), Some(r1)) = (&rings[k], &rings[k + 1]) else { return };
        let mix = |a: i32, b: i32| a as f32 + (b - a) as f32 * u;
        let (air, air_hz, rough) = ((mix(a.air, b.air) / 1_000.0).clamp(0.0, 1.0), mix(a.air_hz, b.air_hz).max(50.0), mix(a.rough, b.rough) / 1_000.0);
        // No two swings alike: a slow wander of the pitch and a quick one, and in their strength.
        let noise = &mut self.noise;
        let mut bell = || { let mut v = 0.0; for _ in 0..3 { v += white(noise) } v };
        self.stray = 0.9 * self.stray + 0.006 * bell();
        let hz = (mix(a.dhz, b.dhz) / 10.0 * (1.0 + self.stray + (0.004 + 0.022 * rough) * bell())).clamp(30.0, 1_500.0);
        let strong = 10f32.powf((0.35 + 2.2 * rough) * bell() / 20.0);
        // Nor in how sharply they shut: now a little brighter, now duller, by the octave.
        let edge = (0.06 + 0.10 * rough) * bell();
        let long = sr / hz;
        // The air that rushes till the next one.
        let burst = (long as usize).clamp(1, SWING);
        let (mut re, mut im) = (vec![0.0f32; SWING], vec![0.0f32; SWING]);
        for v in re.iter_mut().take(burst) { *v = bell() }
        transform(&mut re, &mut im, false);
        let octaves = octaves(sr);
        let late = self.due; // (−1 to 0: it was due a little before this sample)
        for i in 0..=HALF {
            let (l, p) = (r0.0[i] + (r1.0[i] - r0.0[i]) * u, r0.1[i] + (r1.1[i] - r0.1[i]) * u);
            let mag = l.exp();
            let f = (i.max(1) as f32 * sr / SWING as f32) / air_hz;
            let f = f * f;
            let part = air + (1.0 - air) * (f / (1.0 + f)).max(0.0015);
            let (s, c) = p.sin_cos();
            let (rush, puff) = (mag * part.sqrt() * (long / burst as f32).sqrt(), mag * ((1.0 - part) * long).sqrt() * strong * (edge * octaves[i]).exp());
            // (What is brighter comes sooner, by a quarter turn for each 6 dB an octave.)
            let (s2, c2) = (p + edge * TURN + 2.0 * std::f32::consts::PI * i as f32 * -late / SWING as f32).sin_cos();
            let (x, y) = (re[i], im[i]);
            re[i] = rush * (x * c - y * s) + puff * c2;
            im[i] = rush * (x * s + y * c) + puff * s2;
            if i > 0 && i < HALF { re[SWING - i] = re[i]; im[SWING - i] = -im[i] }
        }
        (im[0], im[HALF]) = (0.0, 0.0);
        transform(&mut re, &mut im, true);
        let n = self.out.len();
        for (i, v) in re.iter().enumerate() { self.out[(self.at + i) % n] += v / SWING as f32 }
        self.due += long;
    }
}

/// The ground's answer to a voice, a moment after it ([`crate::hear::Bounce`]).
#[derive(Default)]
struct Below {
    past: Vec<f32>,
    at: usize,
    /// Samples later, how much, and how much of its highs; as they are and as they are to be.
    now: [f32; 3],
    aim: [f32; 3],
    dull: f32,
}

impl Below {
    fn is(&mut self, b: Option<crate::hear::Bounce>, sr: f32) {
        self.aim = b.map_or([self.aim[0], 0.0, self.aim[2]], |b| [(b.after_us as f32 * 1e-6 * sr).min(PAST as f32 - 2.0), b.left as f32 / 1_000.0, b.highs as f32 / 1_000.0]);
        if self.past.is_empty() && b.is_some() { self.past = vec![0.0; PAST]; self.now = self.aim }
    }
    #[inline]
    fn step(&mut self, x: f32, ease: f32) -> f32 {
        if self.past.is_empty() { return x }
        self.past[self.at] = x;
        for (v, a) in self.now.iter_mut().zip(&self.aim) { *v += (*a - *v) * ease }
        let (whole, part) = (self.now[0] as usize, self.now[0].fract());
        let back = |k: usize| self.past[(self.at + PAST - k.min(PAST - 1)) % PAST];
        let y = back(whole) * (1.0 - part) + back(whole + 1) * part;
        // (Soft ground gives back less of what is high.)
        self.dull += (y - self.dull) * (0.25 + 0.75 * self.now[2]);
        self.at = (self.at + 1) % PAST;
        x + self.dull * self.now[1]
    }
}

/// A room, or whatever stands round where something sounds ([`crate::hear::Around`]): all
/// that sounds there goes into it, and comes back blurred, to each ear differently.
///
/// What comes back in a room is soon so many answers on top of each other that it is
/// noise, dying away as fast as the walls, the air and who stands there swallow it, and each octave
/// at its own pace. So that is what each sound is drawn out into here: a tail of noise,
/// by size and material. (A few delays in a ring, the cheap way, have a note of their own,
/// and made knocks sound like lasers.)
///
/// The first [`HOP`] samples of the tail are single answers; the rest comes in parts of
/// a hop each, put on by Fourier transforms. The parts are worked out one a hop, as they
/// are needed, and so a room that fills with people changes bit by bit.
#[derive(Default)]
struct Room {
    /// From one thing to the next, µs, and how much is kept each time of the lows, the
    /// middle and the highs: as it is to be, and as its parts are made.
    aim: [f32; 4],
    now: [f32; 4],
    /// The last hop that went in, and this one; and how far that has got.
    fed: Vec<f32>,
    at: usize,
    /// What went in before, hop by hop, transformed; and whether it was anything.
    past: Vec<[Vec<f32>; 2]>,
    loud: Vec<bool>,
    hop: usize,
    /// The parts of the tail, transformed (the left ear real, the right imaginary), up to
    /// which frequency each has anything, and how many there are, and are to be.
    parts: Vec<([Vec<f32>; 2], usize)>,
    made: usize,
    parts_all: usize,
    /// Which part follows the room next, if it has changed; and whether its tail is still
    /// being made for the first time.
    turn: Option<usize>,
    new: bool,
    /// The single answers, and those before the room changed, while this hop lasts.
    first: Vec<(usize, [f32; 2])>,
    was: Vec<(usize, [f32; 2])>,
    /// The stretch of noise that the last part made ends in, and the next begins with.
    noise: Option<(usize, [Vec<f32>; 2])>,
    out: [Vec<f32>; 2],
    /// Samples until it is silent.
    left: u32,
}
/// How many samples go through at once, and the most parts a tail has (1.4 s at 48 kHz).
const HOP: usize = SWING / 2;
const PARTS: usize = 128;
/// How many rooms can ring at once. What sounds in a fifth goes into the one most like it.
const ROOMS: usize = 4;
/// How many single answers there are at first.
const ANSWERS: usize = 32;
/// What the longest delay of the ground's answer is, samples.
const PAST: usize = 2_048;
/// What air swallows in each octave, a second [from the usual tables, from memory].
const AIR: [f32; BANDS] = [0.0, 0.0, 0.03, 0.1, 0.35, 0.7, 1.7, 7.0];

/// How each octave dies away in such a room: how fast its energy goes, 1/s, and how much
/// of it there is beside the middle's.
fn dies([between, low, middle, high]: [f32; 4]) -> [[f32; 2]; BANDS] {
    core::array::from_fn(|b| {
        // (The three are told for 125 Hz, 1 kHz and 8 kHz.)
        let x = (b as f32 - 1.0) / 3.0;
        let kept = if x < 1.0 { low + (middle - low) * x.max(0.0) } else { middle + (high - middle) * (x - 1.0) };
        [-kept.ln() / (between * 1e-6) + AIR[b], (kept / (1.0 - kept) * (1.0 - middle) / middle).clamp(0.1, 4.0)]
    })
}

impl Room {
    fn is(&mut self, a: &crate::hear::Around, sr: f32) {
        if self.past.is_empty() {
            let two = || [vec![0.0; SWING], vec![0.0; SWING]];
            (self.fed, self.out) = (vec![0.0; SWING], [vec![0.0; HOP], vec![0.0; HOP]]);
            self.past = (0..PARTS).map(|_| two()).collect();
            self.parts = (0..PARTS).map(|_| (two(), 0)).collect();
        }
        self.loud = vec![false; PARTS];
        self.fed.fill(0.0);
        for o in &mut self.out { o.fill(0.0) }
        self.aim = Room::told(a);
        self.now = self.aim;
        (self.made, self.turn, self.new, self.noise) = (0, None, true, None);
        self.was.clear();
        self.plan(sr);
        // (Kept for an eighth of a second for what is still on its way.)
        self.left = (sr / 8.0) as u32;
    }
    fn told(a: &crate::hear::Around) -> [f32; 4] { let k = a.kept.map(|k| (k as f32 / 1_000.0).clamp(0.02, 0.98)); [a.between_us as f32, k[0], k[1], k[2]] }
    /// How unlike this room that is: 0, the same; over 1, another room.
    fn unlike(&self, a: &crate::hear::Around) -> f32 { let b = Room::told(a); ((b[0] / self.aim[0].max(1.0)).log2().abs() / 0.6).max((b[2] - self.aim[2]).abs() / 0.15) }
    /// How long its tail is (until 55 dB are gone), and the first answers.
    fn plan(&mut self, sr: f32) {
        let slowest = dies(self.now).iter().map(|d| d[0]).fold(f32::INFINITY, f32::min);
        self.parts_all = ((12.7 / slowest * sr / HOP as f32) as usize + 1).clamp(4, PARTS);
        let (begins, rises, rate) = self.begins();
        let from = (begins * sr).min(HOP as f32 - 1.0);
        let each = (HOP as f32 - from) / ANSWERS as f32;
        let mut noise = 0x2545_f491_4f6c_dd1d;
        self.first = (0..ANSWERS).map(|k| {
            let at = from + (k as f32 + 0.5 + 0.5 * white(&mut noise)) * each;
            let t = at / sr - begins;
            let a = (each * rate / sr / 2.0 * (-rate * t).exp() * (1.0 - (-t / rises).exp())).sqrt();
            (at as usize, [a, a].map(|a| if white(&mut noise) < 0.0 { -a } else { a }))
        }).collect();
    }
    /// When the first answer comes, over how long they crowd together, s, and how fast
    /// the middle dies away.
    fn begins(&self) -> (f32, f32, f32) { (0.5e-6 * self.now[0], 0.8e-6 * self.now[0], dies(self.now)[4][0]) }
    /// A stretch of noise two hops long round the beginning of the `k`th part, each octave
    /// as loud as it is there. It ends as it begins, so no edge of it is heard.
    fn stretch(&self, k: usize, sr: f32) -> [Vec<f32>; 2] {
        let after = ((k + 1) as f32 * HOP as f32 / sr - self.begins().0).max(0.0);
        // (The last eighth of the tail fades out.)
        let fades = ((self.parts_all - k.min(self.parts_all)) as f32 / (self.parts_all as f32 / 8.0)).min(1.0);
        let g = dies(self.now).map(|[rate, much]| fades * (1.5 / SWING as f32 / sr * much * rate * (-rate * after).exp()).sqrt());
        // (Always the same noise for one part, so that only its strength ever changes.)
        let mut noise = 0x9e37_79b9_7f4a_7c15u64.wrapping_mul(k as u64 + 1);
        let (mut re, mut im) = (vec![0.0; SWING], vec![0.0; SWING]);
        for i in 0..SWING {
            let x = ((i.min(SWING - i).max(1) as f32 * sr / SWING as f32 / BAND_HZ[0] as f32).log2()).clamp(0.0, BANDS as f32 - 1.001);
            let a = g[x as usize] + (g[x as usize + 1] - g[x as usize]) * x.fract();
            (re[i], im[i]) = (a * white(&mut noise), a * white(&mut noise));
        }
        transform(&mut re, &mut im, true);
        [re, im]
    }
    /// Work out the `k`th part of the tail: one stretch goes over into the next. It is
    /// put on exactly as it is, and no longer than a hop: else each hop would end with
    /// a click, and a deep thud would have a rattle in it.
    fn part(&mut self, k: usize, sr: f32) -> ([Vec<f32>; 2], usize) {
        let (begins, rises, rate) = self.begins();
        let a = match self.noise.take() { Some((n, a)) if n == k => a, _ => self.stretch(k, sr) };
        let b = self.stretch(k + 1, sr);
        let (mut re, mut im) = (vec![0.0; SWING], vec![0.0; SWING]);
        for j in 0..HOP {
            let t = ((k + 1) * HOP + j) as f32 / sr - begins;
            let comes = if t > 0.0 { (1.0 - (-t / rises).exp()).sqrt() } else { 0.0 };
            let (s, c) = (std::f32::consts::FRAC_PI_2 * j as f32 / HOP as f32).sin_cos();
            re[j] = comes * (a[0][HOP + j] * c + b[0][j] * s);
            im[j] = comes * (a[1][HOP + j] * c + b[1][j] * s);
        }
        self.noise = Some((k + 1, b));
        transform(&mut re, &mut im, false);
        // (Up to where there is anything.)
        let after = ((k + 1) as f32 * HOP as f32 / sr - begins).max(0.0);
        let top = if k >= self.parts_all { 0 } else {
            let b = dies(self.now).iter().rposition(|[r, much]| much * r * (-r * after).exp() > 4e-7 * rate).unwrap_or(0);
            if b + 1 >= BANDS { HOP } else { ((BAND_HZ[b + 1] as f32 * SWING as f32 / sr) as usize + 8).min(HOP) }
        };
        ([re, im], top)
    }
    /// A hop is full: what comes back of it and of all before, in the next.
    fn turns(&mut self, sr: f32) {
        self.at = 0;
        self.was.clear();
        self.hop = (self.hop + 1) % PARTS;
        self.loud[self.hop] = self.fed.iter().any(|v| *v != 0.0);
        if self.loud[self.hop] {
            let [re, im] = &mut self.past[self.hop];
            re.copy_from_slice(&self.fed);
            im.fill(0.0);
            transform(re, im, false);
        }
        self.fed.copy_within(HOP.., 0);
        let zero = || [vec![0.0f32; SWING], vec![0.0f32; SWING]];
        // What is new in this hop comes in bit by bit while it lasts.
        let mut more: Option<[Vec<f32>; 2]> = None;
        if self.new {
            // (Two parts are needed at once, and then one more each hop.)
            for _ in 0..2 { if self.made < self.parts_all { self.parts[self.made] = self.part(self.made, sr); self.made += 1 } }
            self.new = self.made < self.parts_all;
        } else {
            if self.turn.is_none() && self.now.iter().zip(&self.aim).any(|(a, b)| (a - b).abs() > 0.03 * b) {
                // The room has changed: its parts follow, one a hop, from the first on.
                self.was = core::mem::take(&mut self.first);
                self.now = self.aim;
                self.plan(sr);
                for k in self.made..self.parts_all { self.parts[k] = (zero(), 0) }
                self.made = self.made.max(self.parts_all);
                (self.turn, self.noise) = (Some(0), None);
            }
            if let Some(k) = self.turn {
                let (new, top) = self.part(k, sr);
                let h = (self.hop + PARTS - k) % PARTS;
                let (old, was) = core::mem::replace(&mut self.parts[k], (new, top));
                if self.loud[h] {
                    let mut d = zero();
                    let new = &self.parts[k].0;
                    let change = [0, 1].map(|e| new[e].iter().zip(&old[e]).map(|(a, b)| a - b).collect::<Vec<f32>>());
                    put(&mut d, &self.past[h], &change, top.max(was));
                    transform_both(&mut d);
                    more = Some(d);
                }
                self.turn = (k + 1 < self.made).then_some(k + 1);
                if self.turn.is_none() { self.made = self.parts_all }
                // (This hop still has the old one under what comes in.)
                if let Some(d) = &mut more {
                    for e in d.iter_mut() { for j in 0..HOP { e[HOP + j] *= (j as f32 + 0.5) / HOP as f32 - 1.0 } }
                }
            }
        }
        let mut sum = zero();
        for k in 0..self.made {
            let h = (self.hop + PARTS - k) % PARTS;
            if self.loud[h] { put(&mut sum, &self.past[h], &self.parts[k].0, self.parts[k].1) }
        }
        transform_both(&mut sum);
        if let Some(d) = more { for e in 0..2 { for j in HOP..SWING { sum[e][j] += d[e][j] } } }
        for j in 0..HOP { self.out[0][j] = sum[0][HOP + j] / SWING as f32; self.out[1][j] = sum[1][HOP + j] / SWING as f32 }
    }
    /// What goes in now, and what comes round to either ear.
    #[inline]
    fn step(&mut self, fed: f32, sr: f32) -> [f32; 2] {
        if fed.abs() > 1e-9 { self.left = ((self.parts_all + 3) * HOP) as u32 }
        if self.left == 0 { return [0.0; 2] }
        self.left -= 1;
        let i = HOP + self.at;
        self.fed[i] = if self.left > 0 { fed } else { 0.0 };
        let (mut l, mut r) = (self.out[0][self.at], self.out[1][self.at]);
        let comes = if self.was.is_empty() { 1.0 } else { (self.at as f32 + 0.5) / HOP as f32 };
        for (t, a) in &self.first { let x = comes * self.fed[i - t]; l += x * a[0]; r += x * a[1] }
        for (t, a) in &self.was { let x = (1.0 - comes) * self.fed[i - t]; l += x * a[0]; r += x * a[1] }
        self.at += 1;
        if self.at == HOP { self.turns(sr) }
        [l, r]
    }
}

/// Add what one part of a tail (up to frequency `top`) makes of one hop of sound.
fn put(to: &mut [Vec<f32>; 2], [xr, xi]: &[Vec<f32>; 2], [hr, hi]: &[Vec<f32>; 2], top: usize) {
    let [re, im] = to;
    for span in [0..top + 1, (SWING - top).max(top + 1)..SWING] {
        for i in span { re[i] += xr[i] * hr[i] - xi[i] * hi[i]; im[i] += xr[i] * hi[i] + xi[i] * hr[i] }
    }
}
fn transform_both(z: &mut [Vec<f32>; 2]) { let [re, im] = z; transform(re, im, true) }

/// Into which room a sound goes, and how much of it.
#[derive(Clone, Copy, Default)]
struct Send { room: usize, part: f32 }

/// The same for what goes on from tick to tick: it follows over 50 ms, and goes from one
/// room to another by way of none.
#[derive(Clone, Copy, Default)]
struct Goes { now: Send, aim: Send }

impl Goes {
    #[inline]
    fn step(&mut self, ease: f32) -> Send {
        let stays = self.now.room == self.aim.room;
        self.now.part += (if stays { self.aim.part } else { 0.0 } - self.now.part) * ease;
        if !stays && self.now.part < 0.02 { self.now.room = self.aim.room }
        self.now
    }
}

fn send(rooms: &mut [Room; ROOMS], a: Option<crate::hear::Around>, sr: f32) -> Send {
    let Some(a) = a else { return Send::default() };
    let like = |r: &Room| if r.left > 0 { r.unlike(&a) } else { f32::INFINITY };
    let near = (0..ROOMS).min_by(|&i, &j| like(&rooms[i]).total_cmp(&like(&rooms[j]))).expect("some");
    // (Places in one room differ a little: it goes by all of them, and by who comes in.)
    let room = if like(&rooms[near]) <= 1.0 { for (v, b) in rooms[near].aim.iter_mut().zip(Room::told(&a)) { *v += (b - *v) * 0.1 } near } else { match (0..ROOMS).find(|&k| rooms[k].left == 0) { Some(k) => { rooms[k].is(&a, sr); k } None => near } };
    Send { room, part: a.left as f32 / 1_000.0 }
}

/// Someone's breath and voice, going on from tick to tick: the flow of air through
/// their throat, chopped by what swings in it, with the noise it makes, sent
/// through the tube of their throat and mouth ([`crate::voice`]). The pressure a
/// metre off is how fast the flow changes, ×ρ/4π.
struct Singer {
    who: u64,
    line: Sheet,
    /// Ticks told and not yet begun (what comes from far is late).
    next: std::collections::VecDeque<(Sheet, Option<Spoken>)>,
    mutter: Mutter,
    below: Below,
    send: Goes,
    /// How loud it has been here in the last few ticks, pW/m².
    loud: f32,
    /// Samples into the tick.
    at: usize,
    phase: f32,
    /// This swing's own pitch and strength (no two are quite alike).
    own: [f32; 2],
    was: f32,
    tube: [[f32; 5]; 4],
    /// The throat's noise before the tube, and what brings it to its level after.
    breath: Biquad,
    breath_level: f32,
    rings: f32,
    slit: Biquad,
    slit_level: f32,
    noise: u64,
    gain: f32,
    gain_t: f32,
    pan: f32,
    pan_t: f32,
    wait: u32,
    quiet: u32,
}

/// How unlike one swing of the folds is to the next, in pitch and in strength
/// (healthy voices' jitter is under 1 %, their shimmer a few; from memory).
const JITTER: [f32; 2] = [0.006, 0.05];
/// Breath, kg/m³ ÷ 4π, in the units played: 1 Pa is 0.5.
const PUSH: f32 = 1.14 / (4.0 * core::f32::consts::PI) * 0.5;

impl Singer {
    fn new(who: u64, sr: f32, pan: f32) -> Singer {
        Singer { who, line: Default::default(), next: Default::default(), mutter: Mutter::new(who), below: Below::default(), send: Goes::default(), loud: 0.0, at: usize::MAX, phase: 0.0, own: [1.0; 2], was: 0.0, tube: Default::default(), breath: Biquad::bandpass(sr, 1_000.0, 0.35), breath_level: noise_level(sr, 1_000.0, 0.35), rings: 1.0, slit: Biquad::default(), slit_level: 1.0, noise: who.wrapping_mul(0x9e37_79b9) | 1, gain: 0.0, gain_t: 0.0, pan, pan_t: pan, wait: 0, quiet: 0 }
    }
    /// Whether they are saying something, not just breathing.
    fn talks(&self) -> bool { self.mutter.said.is_some() || self.next.iter().any(|n| n.1.is_some()) }
    /// Another tick of it is told.
    fn tick(&mut self, s: &crate::voice::Sung) {
        let level = |pw: i32| amp_of(1) * (pw as f32 / (4.0 * core::f32::consts::PI)).sqrt();
        self.next.push_back((core::array::from_fn(|k| { let m = &s.moments[k]; [m.flow as f32 * 1e-6, m.dhz as f32 / 10.0, m.shut as f32 / 1000.0, m.chop as f32 / 1000.0, level(m.throat), level(m.slit), m.slit_hz as f32, m.rings[0] as f32, m.rings[1] as f32, m.rings[2] as f32, m.rings[3] as f32] }), s.said));
    }
    #[inline]
    fn step(&mut self, sr: f32) -> f32 {
        const LOOKS: usize = crate::voice::LOOKS;
        let mut joins = true;
        if self.at >= (sr / TICKS_PER_S as f32) as usize {
            self.at = 0;
            let last = self.line[LOOKS];
            let next = self.next.pop_front();
            self.mutter.tick(next.and_then(|n| n.1));
            self.line = next.filter(|n| n.1.is_none()).map_or_else(|| {
                // Nothing more is told, or something is said: the breath dies away.
                let mut l = [last; LOOKS + 1];
                for (k, z) in l.iter_mut().enumerate() { let left = 1.0 - k as f32 / LOOKS as f32; for i in [0, 4, 5] { z[i] *= left } }
                l
            }, |n| n.0);
            // (A breath too faint to be told of began before this: not with a jump.)
            joins = (self.line[0][0] - last[0]).abs() < 1e-6;
        }
        let x = (self.at as f32 * TICKS_PER_S as f32 / sr * LOOKS as f32).min(LOOKS as f32 - 1e-3);
        let (k, u) = (x as usize, x.fract());
        let (a, b) = (&self.line[k], &self.line[k + 1]);
        // (What starts or stops swinging does so at once, at its own pitch.)
        let of = |i: usize| a[i] + (b[i] - a[i]) * u;
        let hz = if a[1] > 0.0 && b[1] > 0.0 { of(1) } else if u < 0.5 { a[1] } else { b[1] };
        if self.at % 48 == 0 {
            let mut noise = 0.0;
            for (t, w) in self.tube.iter_mut().zip(0..4) {
                let f = of(7 + w).clamp(80.0, 0.45 * sr);
                let r = (-core::f32::consts::PI * crate::voice::WIDTHS[w] as f32 / sr).exp();
                let (b1, b2) = (2.0 * r * (2.0 * core::f32::consts::PI * f / sr).cos(), -r * r);
                (t[0], t[1], t[2]) = (1.0 - b1 - b2, b1, b2);
            }
            // (How much of a noise of level 1 the tube passes, octave by octave.)
            for (b, part) in crate::voice::THROAT.iter().enumerate() {
                let hz = BAND_HZ[b] as f32;
                let mut g = 1.0f32;
                for w in 0..4 { let f = of(7 + w).max(80.0); let (x, y) = (1.0 - hz * hz / (f * f), hz * crate::voice::WIDTHS[w] as f32 / (f * f)); g /= x * x + y * y }
                noise += *part as f32 * g.min(10.0);
            }
            self.rings = 1.0 / noise.max(1e-6).sqrt();
            let f = of(6).clamp(100.0, 0.4 * sr);
            self.slit.retune(Biquad::bandpass(sr, f, 0.9));
            self.slit_level = noise_level(sr, f, 0.9);
        }
        self.at += 1;
        // The air, chopped: it rises while the folds part and falls as they shut.
        let (flow, shut, chop) = (of(0), of(2), of(3));
        let open = crate::voice::PARTING as f32;
        let mut swing = 1.0;
        if hz > 0.0 {
            self.phase += hz * self.own[0] / sr;
            if self.phase >= 1.0 { self.phase = self.phase.fract(); self.own = [1.0 + JITTER[0] * white(&mut self.noise), 1.0 + JITTER[1] * white(&mut self.noise)] }
            let p = self.phase;
            swing = 2.0 / (open + shut) * self.own[1] * if p < open { p / open } else { (1.0 - (p - open) / shut).max(0.0) };
        }
        let air = flow * (1.0 - chop + chop * swing);
        if !joins { self.was = air }
        let mut s = (air - self.was) * sr * PUSH;
        self.was = air;
        // The throat's hiss comes in puffs with it.
        s += self.breath.run(white(&mut self.noise)) * self.breath_level * of(4) * swing.max(0.0).sqrt() * self.rings;
        for t in self.tube.iter_mut() { let y = t[0] * s + t[1] * t[3] + t[2] * t[4]; t[4] = t[3]; t[3] = y; s = y }
        s + self.slit.run(white(&mut self.noise)) * self.slit_level * of(5) + self.mutter.step(sr, x)
    }
}

struct Trans {
    /// Samples until it starts (the travel delay).
    wait: u32,
    /// Samples left once started.
    left: u32,
    len: u32,
    /// Envelope decay per sample.
    decay: f32,
    env: f32,
    amp: f32,
    pan: f32,
    send: Send,
    noise: u64,
    bp: Biquad,
    /// Damped sines: (phase, step per sample as angle, decay, amp, glide per sample).
    modes: Vec<(f32, f32, f32, f32, f32)>,
}

/// The engine's gusts are drawn afresh every two seconds and hold their level
/// between: played as they come, the wind switches loudness at once. Here
/// the level follows over about a second (two easings of 0.4 s), rising and
/// falling as gusts do. The events keep the engine's own numbers.
#[derive(Clone, Copy, Default)]
struct Gust { mid: f32, out: f32 }

/// How far each easing goes in a tick: 1 − exp(−0.05 s / 0.4 s).
const GUST_EASE: f32 = 0.1175;

impl Gust {
    /// This tick's wind, all of a kind's voices together (pW/m²), to the
    /// factor their amplitudes are played at.
    fn tick(&mut self, total: f32) -> f32 {
        self.mid += (total - self.mid) * GUST_EASE;
        self.out += (self.mid - self.out) * GUST_EASE;
        if total > 0.0 { (self.out / total).sqrt() } else { 1.0 }
    }
}

pub struct Synth {
    sr: u32,
    banks: Vec<Bank>,
    cont: Vec<(u64, Cont)>,
    trans: Vec<Trans>,
    /// The wind's level as played, for each of its kinds (see [`Gust`]).
    gusts: [Gust; 2],
    knocks: Vec<Knock>,
    singers: Vec<Singer>,
    snaps: Vec<Snap>,
    flaps: Vec<Flap>,
    rooms: [Room; ROOMS],
    pub volume: f32,
}

impl Synth {
    pub fn new(sr: u32) -> Synth {
        let banks = (0..3).map(|k| Bank::new(sr as f32, 0x5eed_0000 + k as u64 * 977)).collect();
        Synth { sr, banks, cont: Vec::new(), trans: Vec::new(), gusts: [Gust::default(); 2], knocks: Vec::new(), singers: Vec::new(), snaps: Vec::new(), flaps: Vec::new(), rooms: Default::default(), volume: 1.0 }
    }

    /// Feed one tick's heard events; then render the tick's samples.
    pub fn tick(&mut self, heard: &[Heard]) {
        for (_, v) in self.cont.iter_mut() { v.target = [0.0; BANDS]; v.quiet += 1 }
        let wind = |k: Kind| heard.iter().filter(|h| h.kind == k).map(|h| h.total() as f32).sum::<f32>();
        let (open, veg) = (self.gusts[0].tick(wind(Kind::WindOpen)), self.gusts[1].tick(wind(Kind::WindVeg)));
        for v in self.singers.iter_mut() { v.quiet += 1 }
        for h in heard {
            if h.kind.transient() { self.spawn(h); continue }
            if let Some((s, way)) = &h.sung {
                let near = &way.near;
                let pan = pan_of(h.towards);
                if !self.singers.iter().any(|v| v.who == s.who) { let mut v = Singer::new(s.who, self.sr as f32, pan); v.wait = (h.delay_us as u64 * self.sr as u64 / 1_000_000) as u32; v.gain = *near as f32 * 1e-6; v.send.now = send(&mut self.rooms, h.around, self.sr as f32); self.singers.push(v) }
                let v = self.singers.iter_mut().find(|v| v.who == s.who).expect("just there");
                v.tick(s);
                v.mutter.loses(way.octaves, self.sr as f32);
                if s.said.is_some() { v.below.is(way.bounce, self.sr as f32) }
                v.send.aim = send(&mut self.rooms, h.around, self.sr as f32);
                v.loud = (0.8 * v.loud).max(h.total() as f32);
                (v.quiet, v.gain_t, v.pan_t) = (0, *near as f32 * 1e-6, pan);
                continue;
            }
            let sent = send(&mut self.rooms, h.around, self.sr as f32);
            let level = match h.kind { Kind::WindOpen => open, Kind::WindVeg => veg, _ => 1.0 };
            let key = cont_key(h);
            let pan = pan_of(h.towards);
            let v = match self.cont.iter_mut().find(|(k, _)| *k == key) {
                Some((_, v)) => v,
                None => {
                    let bank = (key % 3) as usize;
                    self.cont.push((key, Cont { bank, gain: [0.0; BANDS], target: [0.0; BANDS], pan, pan_t: pan, send: Goes { now: sent, aim: sent }, quiet: 0, puff: None, brush: None, stir: None, beat: None }));
                    &mut self.cont.last_mut().expect("just pushed").1
                }
            };
            v.quiet = 0;
            v.pan_t = pan;
            v.send.aim = sent;
            // (Several tiles can share a voice: their touches add.)
            let again = |old: f32, n: f32| if v.target == [0.0; BANDS] { n } else { old + n };
            match &h.how {
                How::Stir(t) => {
                    let (n, slide_s) = (t.touches as f32, t.touch_us() as f32 * 1e-6);
                    match &mut v.brush { Some(b) => { b.touches = again(b.touches, n); b.slide_s = slide_s } None => v.brush = Some(Brush { touches: n, slide_s, first: 1.0, power: 1.0, sway: Wander::new(1.5, 0.4, 0x7f4a ^ key), rng: 0x51_7cc1 ^ key | 1 }) }
                }
                How::Drops(d) => {
                    let n = d.touches as f32;
                    match &mut v.stir { Some(r) => r.touches = again(r.touches, n), None => v.stir = Some(Rustle { touches: n, fade: d.fade as f32 / 100.0, rng: 0x51_7cc1 ^ key | 1 }) }
                }
                How::Beat(b) => { let hz = b.mhz as f32 / 1000.0; v.beat = Some((v.beat.map_or(0.0, |b| b.0), hz)) }
                _ => {}
            }
            // A flame swells and sinks as it puffs, but what can be heard of it
            // comes from hundreds of small eddies burning at their own times
            // all over it: together they hardly waver.
            // (Two low-passes in a row end it where the smallest eddies do.)
            if let How::Flame(f) = &h.how {
                let (hz, top) = (f.puff_mhz as f32 / 1000.0, f.top_hz as f32);
                let sr = self.sr as f32;
                let (w, q) = v.puff.get_or_insert_with(|| (Wander::new(hz, 0.2, 0x9e37_79b9 ^ key), [Biquad::lowpass(sr, 1.4 * top); 2]));
                w.hz = hz;
                for q in q { q.retune(Biquad::lowpass(sr, 1.4 * top)) }
            }
            for b in 0..BANDS {
                // Several events can land on one voice (merged bricks): sum
                // their intensities, i.e. their squared amplitudes.
                let a = amp_of(h.bands[b]) * level;
                v.target[b] = (v.target[b] * v.target[b] + a * a).sqrt();
            }
        }
        self.singers.retain(|v| v.quiet < 4);
        // (Of many who talk at once only the loudest can be made out.)
        let mut loud: Vec<usize> = (0..self.singers.len()).filter(|&k| self.singers[k].quiet == 0 && self.singers[k].talks()).collect();
        loud.sort_by(|&i, &j| self.singers[j].loud.total_cmp(&self.singers[i].loud).then(self.singers[i].who.cmp(&self.singers[j].who)));
        for (n, k) in loud.into_iter().enumerate() { self.singers[k].mutter.drowned = n >= MUMBLERS }
        self.cont.retain(|(_, v)| v.quiet < 10 || v.gain.iter().any(|g| *g > 1e-6));
    }

    fn spawn(&mut self, h: &Heard) {
        let sent = send(&mut self.rooms, h.around, self.sr as f32);
        if let Some(s) = &h.strike {
            if self.knocks.len() >= 24 { self.knocks.remove(0); }
            self.knocks.push(Knock { send: sent, ..Knock::new(s, h, self.sr as f32) });
            return
        }
        let total: i64 = h.bands.iter().sum();
        if total <= 0 { return }
        if let How::Pop(p) = &h.how {
            if self.snaps.len() >= 24 { self.snaps.remove(0); }
            self.snaps.push(Snap { send: sent, ..Snap::new(p, h, self.sr as f32) });
            return
        }
        let (tau_s, modes) = transient_shape(h, self.sr as f32);
        // Energy pJ/m² over the decay → average power → amplitude; the
        // envelope then concentrates it at the onset.
        let amp = amp_of((total as f32 / tau_s) as i64) * 1.4;
        if amp < 2e-5 { return }
        // Centroid of the band energies, for the burst's colour.
        let mut num = 0.0f32;
        for b in 0..BANDS { num += h.bands[b] as f32 * (BAND_HZ[b] as f32).ln() }
        let fc = (num / total as f32).exp().clamp(50.0, 0.45 * self.sr as f32);
        let len = ((tau_s * 5.0) * self.sr as f32) as u32;
        let decay = (-1.0 / (tau_s * self.sr as f32)).exp();
        let seed = if h.seed == 0 { 0x9e3779b97f4a7c15 } else { h.seed };
        self.trans.push(Trans {
            wait: (h.delay_us as u64 * self.sr as u64 / 1_000_000) as u32,
            left: len, len, decay, env: 1.0, amp: amp * noise_level(self.sr as f32, fc, 1.0), pan: pan_of(h.towards), send: sent, noise: seed | 1,
            bp: Biquad::bandpass(self.sr as f32, fc, 1.0), modes,
        });
        if self.trans.len() > 64 { self.trans.remove(0); } // cap one-shots too
    }

    /// Render `frames` stereo frames (appending 2×frames f32 samples),
    /// easing continuous voices toward this tick's targets.
    pub fn render(&mut self, out: &mut Vec<f32>, frames: usize) {
        let start = out.len();
        out.resize(start + frames * 2, 0.0);
        let buf = &mut out[start..];
        let ease = 1.0 / frames.max(1) as f32;
        for i in 0..frames {
            for bank in self.banks.iter_mut() { bank.step() }
            let (mut l, mut r) = (0.0f32, 0.0f32);
            let mut fed = [0.0f32; ROOMS];
            for (_, v) in self.cont.iter_mut() {
                let mut s = 0.0f32;
                let bank = &self.banks[v.bank];
                for b in 0..BANDS {
                    v.gain[b] += (v.target[b] - v.gain[b]) * ease;
                    s += v.gain[b] * bank.out[b];
                }
                if let Some(b) = &mut v.brush { s *= b.step(self.sr as f32) }
                if let Some((at, hz)) = &mut v.beat { *at = (*at + *hz / self.sr as f32).fract(); s *= sweep(*at) }
                if let Some(r) = &mut v.stir {
                    s = 0.0;
                    if self.flaps.len() < 256 { if let Some(f) = r.step(self.sr as f32, &v.gain, v.pan) { self.flaps.push(Flap { send: v.send.now, ..f }) } }
                }
                if let Some((p, [a, b])) = &mut v.puff { s = b.run(a.run(s)) * p.step(self.sr as f32) }
                v.pan += (v.pan_t - v.pan) * ease;
                let (gl, gr) = pan_gains(v.pan);
                l += s * gl;
                r += s * gr;
                let to = v.send.step(ease);
                fed[to.room] += s * to.part;
            }
            for v in self.singers.iter_mut() {
                // (It is late by the way it has come, once: a tick is a tick there too.)
                if v.wait > 0 { v.wait -= 1; continue }
                v.gain += (v.gain_t - v.gain) * ease;
                v.pan += (v.pan_t - v.pan) * ease;
                let s = v.step(self.sr as f32) * v.gain;
                let s = v.below.step(s, ease);
                let (gl, gr) = pan_gains(v.pan);
                l += s * gl;
                r += s * gr;
                let to = v.send.step(ease);
                fed[to.room] += s * to.part;
            }
            self.trans.retain_mut(|t| {
                if t.wait > 0 { t.wait -= 1; return true }
                if t.left == 0 { return false }
                t.left -= 1;
                t.env *= t.decay;
                let mut s = t.bp.run(white(&mut t.noise)) * t.env * t.amp;
                for (ph, step, dec, a, glide) in t.modes.iter_mut() {
                    s += ph.sin() * *a;
                    *a *= *dec;
                    *ph += *step;
                    *step *= *glide;
                }
                // The first samples ramp in over ~0.5 ms so a burst doesn't click.
                let age = t.len - t.left;
                if age < 24 { s *= age as f32 / 24.0 }
                let (gl, gr) = pan_gains(t.pan);
                l += s * gl;
                r += s * gr;
                fed[t.send.room] += s * t.send.part;
                true
            });
            self.knocks.retain_mut(|k| {
                if k.wait > 0 { k.wait -= 1; return true }
                if k.left == 0 { return false }
                let s = k.step();
                let (gl, gr) = pan_gains(k.pan);
                l += s * gl;
                r += s * gr;
                fed[k.send.room] += s * k.send.part;
                true
            });
            self.flaps.retain_mut(|f| {
                if f.left == 0 { return false }
                f.left -= 1;
                (f.c, f.s) = (f.c * f.cw - f.s * f.sw, f.c * f.sw + f.s * f.cw);
                let s = f.s * f.a;
                f.a *= f.fade;
                let (gl, gr) = pan_gains(f.pan);
                l += s * gl;
                r += s * gr;
                fed[f.send.room] += s * f.send.part;
                true
            });
            self.snaps.retain_mut(|k| {
                if k.wait > 0 { k.wait -= 1; return true }
                let Some(&s) = k.wave.get(k.age) else { return false };
                k.age += 1;
                let (gl, gr) = pan_gains(k.pan);
                l += s * gl;
                r += s * gr;
                fed[k.send.room] += s * k.send.part;
                true
            });
            for (room, x) in self.rooms.iter_mut().zip(fed) { let [a, b] = room.step(x, self.sr as f32); l += a; r += b }
            buf[2 * i] = soft(l * self.volume);
            buf[2 * i + 1] = soft(r * self.volume);
        }
    }

    pub fn frames_per_tick(&self) -> usize { (self.sr / TICKS_PER_S) as usize }
}

/// The transient's decay and any ringing modes, by kind and material.
/// Durations and mode frequencies are guesses shaped by how the materials
/// damp (soil long dull thud, stone short bright clack, iron a ring)
/// [after Akay 1978]; a bubble is a damped sine whose pitch climbs as it
/// collapses [after Minnaert 1933].
fn transient_shape(h: &Heard, sr: f32) -> (f32, Vec<(f32, f32, f32, f32, f32)>) {
    let vary = 0.8 + (h.seed % 97) as f32 / 240.0; // ±20 % by seed
    let mode = |f: f32, tau: f32, a: f32, glide: f32| {
        let step = 2.0 * core::f32::consts::PI * (f * vary).min(0.45 * sr) / sr;
        (0.0f32, step, (-1.0 / (tau * sr)).exp(), a, glide)
    };
    match h.kind {
        Kind::Bubble => {
            // Minnaert: a few-mm bubble sings at 1–3 kHz; pitch rises ~1 %/ms
            // as it shrinks [guess on the glide].
            let f = 900.0 + (h.seed % 1700) as f32;
            (0.02, vec![mode(f, 0.015, amp_of((h.bands.iter().sum::<i64>() as f32 / 0.02) as i64), 1.0 + 10.0 / sr)])
        }
        // A crack runs through and is over in milliseconds [guess].
        Kind::Break => (0.004 * vary, vec![]),
        _ => (0.05, vec![]),
    }
}

fn cont_key(h: &Heard) -> u64 {
    // Voices merge over 8-cell tiles: close bricks of one kind share one voice.
    let q = |v: i32| ((v >> 3) as u32 as u64) & 0x1f_ffff;
    (h.kind as u64) | (h.material as u64) << 8 | (h.diffuse as u64) << 16 | q(h.towards[0]) << 17 | q(h.towards[1]) << 38 | ((h.towards[2] >> 3) as u8 as u64) << 56
}

fn pan_of(towards: [i32; 3]) -> f32 {
    let (x, y) = (towards[0] as f32, towards[1] as f32);
    let r = (x * x + y * y).sqrt();
    if r < 1.0 { 0.0 } else { (x / r).clamp(-1.0, 1.0) * 0.8 }
}

fn pan_gains(p: f32) -> (f32, f32) {
    let t = (p + 1.0) * core::f32::consts::FRAC_PI_4;
    (t.cos(), t.sin())
}

/// A gentle limiter so a close bang saturates instead of wrapping.
fn soft(x: f32) -> f32 {
    if x.abs() <= 0.8 { x } else { x.signum() * (0.8 + 0.2 * (1.0 - (-5.0 * (x.abs() - 0.8)).exp())) }
}

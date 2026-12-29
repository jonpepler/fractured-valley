//! Playback: heard events become audio. Floating point is fine here — this
//! half only ever feeds a loudspeaker, never the simulation.
//!
//! Everything is synthesised:
//! - continuous voices (roar, wind, patter, simmer) are white noise run
//!   through a fixed bank of octave band-pass filters, each voice mixing
//!   the bands to its own heard levels (a handful of shared banks keeps
//!   the filter count flat however many voices play);
//! - a knock is the struck piece's own modes, each a decaying sine, with the
//!   push of air as it stops and as the ground gives (no noise in it);
//! - a fire's roar is a low, all but steady noise;
//! - a rustle is leaves brushing, a hiss that flickers with their touches;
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
    /// Ticks since it was last fed (dropped after a few quiet ones).
    quiet: u32,
    /// A flame's puffing.
    puff: Option<(Wander, [Biquad; 2])>,
    /// Leaves brushing.
    brush: Option<Brush>,
    /// Drops landing (instead of the noise bank).
    stir: Option<Rustle>,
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

/// Drops landing at random, some hard and most softly.
struct Rustle { touches: f32, fade: f32, rng: u64 }

/// Past this many touches a second none stands out: fewer, stronger ones
/// sound the same.
const MOST_TOUCHES: f32 = 800.0;

/// One touch: a flap that dies within a cycle or two.
struct Flap { c: f32, s: f32, cw: f32, sw: f32, a: f32, fade: f32, left: u32, pan: f32 }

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
        Some(Flap { c: 1.0, s: 0.0, cw: w.cos(), sw: w.sin(), a: way * (all / rate.max(1e-3) * hard * 4.0 * self.fade * f).sqrt(), fade: (-self.fade * f / sr).exp(), left: (6.0 / self.fade * sr / f) as u32 + 1, pan })
    }
}

/// A pocket of gas bursting out of wood, sample by sample. The crack runs in
/// jerks. Each lets gas go at once (a click), sets the air in the pocket
/// swinging (a bigger pocket lower), and blows a jet that hisses until the
/// pocket is empty. The swing is short-lived: air forced through a slit loses
/// most of its motion at each pass, so it is a thump or a snap, not a note.
struct Snap { wait: u32, pan: f32, age: usize, wave: Vec<f32> }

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
        Snap { wait: (h.delay_us as u64 * sr as u64 / 1_000_000) as u32, pan: pan_of(h.towards), age: 0, wave }
    }
}

/// A landing: each mode a decaying sine, struck again by every blow, and the
/// pushes of the air. All its numbers are the piece's own ([`crate::strike`]).
struct Knock {
    wait: u32,
    pan: f32,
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
        let all = core::iter::once((0, &first, &s.click, &s.thump)).chain(s.later.iter().map(|h| (h.after_us, &h.ring, &h.click, &h.thump)));
        let (mut blows, mut push) = (Vec::new(), Vec::new());
        for (after_us, pj, click, thump) in all {
            let at = (after_us as f32 * 1e-6 * sr) as usize;
            let t = click.us.max(1) as f32 * 1e-6;
            let (n, amp) = (t * sr, amp_of((click.pj as f32 / t) as i64) * core::f32::consts::SQRT_2);
            let thud = thud(thump, sr);
            let len = at + thud.len().max(n as usize + 1);
            if push.len() < len { push.resize(len, 0.0) }
            for (o, v) in push[at..].iter_mut().zip(&thud) { *o += v }
            // (The push eases in and out, so its two swings do too.)
            for i in 0..n as usize { let x = i as f32 / n; push[at + i] += amp * (2.0 * core::f32::consts::PI * x).sin() }
            blows.push((at as u32, n.max(1.0), pj.iter().zip(&rates).zip(&heard).filter(|(_, h)| **h).map(|((&pj, rate), _)| { let a = amp_of((pj as f32 * rate) as i64); 2.0 * a * a }).collect()));
        }
        let ring_s = if ring.is_empty() { 0.0 } else { (18.0 / slowest).min(4.0) }; // down 78 dB
        let last = blows.last().map_or(0, |b| b.0 + b.1 as u32);
        Knock { wait: (h.delay_us as u64 * sr as u64 / 1_000_000) as u32, pan: pan_of(h.towards), ring, age: 0, left: (last + (ring_s * sr) as u32).max(push.len() as u32) + 1, blows, push }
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
    snaps: Vec<Snap>,
    flaps: Vec<Flap>,
    pub volume: f32,
}

impl Synth {
    pub fn new(sr: u32) -> Synth {
        let banks = (0..3).map(|k| Bank::new(sr as f32, 0x5eed_0000 + k as u64 * 977)).collect();
        Synth { sr, banks, cont: Vec::new(), trans: Vec::new(), gusts: [Gust::default(); 2], knocks: Vec::new(), snaps: Vec::new(), flaps: Vec::new(), volume: 1.0 }
    }

    /// Feed one tick's heard events; then render the tick's samples.
    pub fn tick(&mut self, heard: &[Heard]) {
        for (_, v) in self.cont.iter_mut() { v.target = [0.0; BANDS]; v.quiet += 1 }
        let wind = |k: Kind| heard.iter().filter(|h| h.kind == k).map(|h| h.total() as f32).sum::<f32>();
        let (open, veg) = (self.gusts[0].tick(wind(Kind::WindOpen)), self.gusts[1].tick(wind(Kind::WindVeg)));
        for h in heard {
            if h.kind.transient() { self.spawn(h); continue }
            let level = match h.kind { Kind::WindOpen => open, Kind::WindVeg => veg, _ => 1.0 };
            let key = cont_key(h);
            let pan = pan_of(h.towards);
            let v = match self.cont.iter_mut().find(|(k, _)| *k == key) {
                Some((_, v)) => v,
                None => {
                    let bank = (key % 3) as usize;
                    self.cont.push((key, Cont { bank, gain: [0.0; BANDS], target: [0.0; BANDS], pan, pan_t: pan, quiet: 0, puff: None, brush: None, stir: None }));
                    &mut self.cont.last_mut().expect("just pushed").1
                }
            };
            v.quiet = 0;
            v.pan_t = pan;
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
        self.cont.retain(|(_, v)| v.quiet < 10 || v.gain.iter().any(|g| *g > 1e-6));
    }

    fn spawn(&mut self, h: &Heard) {
        if let Some(s) = &h.strike {
            if self.knocks.len() >= 24 { self.knocks.remove(0); }
            self.knocks.push(Knock::new(s, h, self.sr as f32));
            return
        }
        let total: i64 = h.bands.iter().sum();
        if total <= 0 { return }
        if let How::Pop(p) = &h.how {
            if self.snaps.len() >= 24 { self.snaps.remove(0); }
            self.snaps.push(Snap::new(p, h, self.sr as f32));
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
            left: len, len, decay, env: 1.0, amp: amp * noise_level(self.sr as f32, fc, 1.0), pan: pan_of(h.towards), noise: seed | 1,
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
            for (_, v) in self.cont.iter_mut() {
                let mut s = 0.0f32;
                let bank = &self.banks[v.bank];
                for b in 0..BANDS {
                    v.gain[b] += (v.target[b] - v.gain[b]) * ease;
                    s += v.gain[b] * bank.out[b];
                }
                if let Some(b) = &mut v.brush { s *= b.step(self.sr as f32) }
                if let Some(r) = &mut v.stir {
                    s = 0.0;
                    if self.flaps.len() < 256 { if let Some(f) = r.step(self.sr as f32, &v.gain, v.pan) { self.flaps.push(f) } }
                }
                if let Some((p, [a, b])) = &mut v.puff { s = b.run(a.run(s)) * p.step(self.sr as f32) }
                v.pan += (v.pan_t - v.pan) * ease;
                let (gl, gr) = pan_gains(v.pan);
                l += s * gl;
                r += s * gr;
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
                true
            });
            self.knocks.retain_mut(|k| {
                if k.wait > 0 { k.wait -= 1; return true }
                if k.left == 0 { return false }
                let s = k.step();
                let (gl, gr) = pan_gains(k.pan);
                l += s * gl;
                r += s * gr;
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
                true
            });
            self.snaps.retain_mut(|k| {
                if k.wait > 0 { k.wait -= 1; return true }
                let Some(&s) = k.wave.get(k.age) else { return false };
                k.age += 1;
                let (gl, gr) = pan_gains(k.pan);
                l += s * gl;
                r += s * gr;
                true
            });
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

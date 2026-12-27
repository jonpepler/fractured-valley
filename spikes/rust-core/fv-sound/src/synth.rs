//! Playback: heard events become audio. Floating point is fine here — this
//! half only ever feeds a loudspeaker, never the simulation.
//!
//! Everything is synthesised:
//! - continuous voices (roar, wind, patter, simmer) are white noise run
//!   through a fixed bank of octave band-pass filters, each voice mixing
//!   the bands to its own heard levels (a handful of shared banks keeps
//!   the filter count flat however many voices play);
//! - transients (crackle, knock, crack, bubble) are short enveloped noise
//!   bursts band-passed at their energy centroid, plus a damped sine or
//!   two where the material rings (stone, iron, wood), or a rising damped
//!   sine for a bubble (a nod to Minnaert's bubble tone).
//!
//! Levels: full scale (amplitude 1.0) is pinned to 100 dB SPL, so an
//! intensity I pW/m² (0 dB SPL = 1 pW/m²) plays at amplitude √I × 10⁻⁵.
//! A soft clip keeps a close explosion from wrapping.

use crate::event::{Kind, BANDS, BAND_HZ};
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
    #[inline]
    fn run(&mut self, x: f32) -> f32 {
        let y = self.b0 * x + self.b1 * self.x1 + self.b2 * self.x2 - self.a1 * self.y1 - self.a2 * self.y2;
        self.x2 = self.x1; self.x1 = x;
        self.y2 = self.y1; self.y1 = y;
        y
    }
}

/// One shared noise source split into the octave bands.
struct Bank { rng: u64, filters: [Biquad; BANDS], out: [f32; BANDS] }

impl Bank {
    fn new(sr: f32, seed: u64) -> Bank {
        Bank { rng: seed | 1, filters: core::array::from_fn(|b| Biquad::bandpass(sr, BAND_HZ[b] as f32, 1.1)), out: [0.0; BANDS] }
    }
    #[inline]
    fn step(&mut self) {
        let n = white(&mut self.rng);
        // Known fault, left for when the sounds are redone: white noise
        // through these filters has power in proportion to frequency, so the
        // 63 Hz band plays about 21 dB under the 8 kHz one. Everything
        // sounds hissier than its bands say.
        for b in 0..BANDS { self.out[b] = self.filters[b].run(n) * 2.0 }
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
    pub volume: f32,
}

impl Synth {
    pub fn new(sr: u32) -> Synth {
        let banks = (0..3).map(|k| Bank::new(sr as f32, 0x5eed_0000 + k as u64 * 977)).collect();
        Synth { sr, banks, cont: Vec::new(), trans: Vec::new(), gusts: [Gust::default(); 2], volume: 1.0 }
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
                    self.cont.push((key, Cont { bank, gain: [0.0; BANDS], target: [0.0; BANDS], pan, pan_t: pan, quiet: 0 }));
                    &mut self.cont.last_mut().expect("just pushed").1
                }
            };
            v.quiet = 0;
            v.pan_t = pan;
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
        let total: i64 = h.bands.iter().sum();
        if total <= 0 { return }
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
            left: len, len, decay, env: 1.0, amp, pan: pan_of(h.towards), noise: seed | 1,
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
                let mut s = t.bp.run(white(&mut t.noise)) * 2.0 * t.env * t.amp;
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
    use fv_core::substance as s;
    let vary = 0.8 + (h.seed % 97) as f32 / 240.0; // ±20 % by seed
    let mode = |f: f32, tau: f32, a: f32, glide: f32| {
        let step = 2.0 * core::f32::consts::PI * (f * vary).min(0.45 * sr) / sr;
        (0.0f32, step, (-1.0 / (tau * sr)).exp(), a, glide)
    };
    match h.kind {
        Kind::FireCrackle => (0.006 * vary, vec![mode(2600.0, 0.004, 0.0, 1.0)]),
        Kind::Bubble => {
            // Minnaert: a few-mm bubble sings at 1–3 kHz; pitch rises ~1 %/ms
            // as it shrinks [guess on the glide].
            let f = 900.0 + (h.seed % 1700) as f32;
            (0.02, vec![mode(f, 0.015, amp_of((h.bands.iter().sum::<i64>() as f32 / 0.02) as i64), 1.0 + 10.0 / sr)])
        }
        Kind::Impact | Kind::Break => {
            let ring_amp = |tau: f32| amp_of((h.bands.iter().sum::<i64>() as f32 / tau) as i64) * 0.7;
            match h.material {
                s::STONE | s::BRICK | s::ORE | s::MORTAR => (0.05 * vary, vec![mode(1900.0, 0.04, ring_amp(0.05), 1.0), mode(3100.0, 0.03, ring_amp(0.05) * 0.5, 1.0)]),
                s::IRON => (0.25 * vary, vec![mode(1100.0, 0.25, ring_amp(0.25), 1.0), mode(2700.0, 0.18, ring_amp(0.25) * 0.6, 1.0)]),
                s::WOOD | s::KINDLING => (0.08 * vary, vec![mode(240.0, 0.06, ring_amp(0.08) * 0.8, 1.0)]),
                s::SOIL => (0.11 * vary, vec![]),
                _ => (0.06 * vary, vec![]),
            }
        }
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

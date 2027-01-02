//! What a creature does with its breath: breathing here, and talking or crying out
//! as [`crate::mumble`] has it. (Coughs, sneezes and snores are ready for the day a
//! body has a cause for them: [`by_hand`].)
//!
//! Breathing takes nothing but how much air goes which way, how far apart the vocal
//! folds are and how the mouth and nose are open, moment by moment ([`Hold`]), and
//! whose airway it is ([`Airway`], from the body's size). What comes out follows:
//!
//! - **breath noise**: air through a gap is quiet until it is fast, then
//!   roars: as the sixth power of its speed, by the gap's area;
//! - **the tract**: the tube from folds to lips rings at pitches that go with its
//!   length (Fitch 1997: a longer one, closer together and lower), moved by where the
//!   tongue narrows it;
//! - **voice**: folds close enough together, with enough pressure under them,
//!   are blown apart and fall shut at √(tension ÷ density) ÷ 2 × length a second
//!   (Titze: a string's law). So a small body's voice is high because its folds are
//!   short, at the same tension. A mumble takes its pitch from that too.
//!
//! With + − × ÷ √ only up to the integers told ([`Moment`]); playback does the rest.
//!
//! **A bird** sings with a syrinx, two sets of membranes deep down where its
//! windpipe forks, and not with folds at the top. That is another [`Source`]
//! with its own length and tension, blown by the same flow and heard through the
//! same tube: it goes in [`Airway::of_bird`], which is not made yet.

use crate::event::{band_of, Cause, BANDS, BAND_HZ};
use crate::mumble::{Frame, PARTS};

const RHO: f64 = 1.14; // breath: 37 °C and damp
const C: f64 = 350.0;
const PI: f64 = core::f64::consts::PI;
/// Fold tissue, kg/m³ (1,040: Hunter and Titze's test values, in DESIGN.md).
const TISSUE: f64 = 1_040.0;

/// What is blown into sound at the bottom of the tube.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    /// Vocal folds in the throat, the part that swings this long, µm.
    Folds(u32),
}

/// One body's airway.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Airway {
    pub source: Source,
    /// From there to the lips, µm.
    pub tract_um: u32,
    /// How big the body is beside an adult man's 1.70 m, ‰: what its gaps and
    /// lungs go by.
    pub size: u32,
    /// How often its soft palate flaps when loose, tenths of a hertz.
    pub palate_dhz: u32,
}

impl Airway {
    /// A person's. A man's folds are 16 mm long where they swing and a woman's 10
    /// (Titze 1989, from memory; that a man's are 60 % longer, as cited by Smith
    /// and Patterson 2005), a child's as a woman's by height. The tract is 15.5 cm
    /// in a man of 1.70 m (the same), and goes with height (Fitch and Giedd 1999,
    /// as cited there).
    pub fn of_person(height_um: i64, grown_man: bool) -> Airway {
        let h = height_um.max(1);
        let folds = if grown_man { 16_000 * h / 1_700_000 } else { 10_000 * h / 1_550_000 };
        // (Snorers' pitch, 102 ± 21 Hz: the paper in DESIGN.md. A smaller palate
        // flaps faster.)
        Airway { source: Source::Folds(folds as u32), tract_um: (155_000 * h / 1_700_000) as u32, size: (1_000 * h / 1_700_000) as u32, palate_dhz: (1_020 * 1_700_000 / h) as u32 }
    }

    /// Any other mammal's, by weight: a man's of 70 kg and the cube root.
    pub fn of_mammal(kg: f64) -> Airway { Airway::of_person((crate::strike::cube_root(kg / 70.0) * 1_700_000.0) as i64, true) }

    pub(crate) fn folds(&self) -> f64 { let Source::Folds(um) = self.source; um as f64 * 1e-6 }

    /// How often the folds swing at `tension` Pa with `under` Pa of breath
    /// under them, Hz. Pressure stretches them as they swing: some 45 Hz a kPa
    /// on folds 17 mm long (Zhang 2016's model).
    pub fn pitch(&self, tension: f64, under: f64) -> f64 {
        let l = self.folds();
        (tension.max(0.0) / TISSUE).sqrt() / (2.0 * l) + 0.045 * under * 0.017 / l
    }

    /// Where the tube rings, Hz, its first four: a back part `back` ‰ of its
    /// length, and a front part whose bore is `wide` ‰ of the back's, shut at
    /// the folds and open at the lips. The two parts' own standing waves have to
    /// meet: front × cos × cos = back × sin × sin.
    pub fn rings(&self, back: i32, wide: i32) -> [i32; 4] {
        let l = self.tract_um as f64 * 1e-6;
        let (b, f) = (l * back as f64 / 1000.0, l * (1000 - back) as f64 / 1000.0);
        let at = |hz: f64| { let k = 2.0 * PI * hz / C; let ((s1, c1), (s2, c2)) = (turn(k * b), turn(k * f)); wide as f64 / 1000.0 * c1 * c2 - s1 * s2 };
        let mut out = [0i32; 4];
        let (step, mut n, mut hz, mut was) = (C / l / 80.0, 0, 0.0, at(0.0));
        while n < 4 && hz < 40.0 * C / l {
            let now = at(hz + step);
            if (now > 0.0) != (was > 0.0) { out[n] = (hz + step * was / (was - now)) as i32; n += 1 }
            (was, hz) = (now, hz + step);
        }
        out
    }
}

/// Sine and cosine (π/2 at a time, then five terms: to 10⁻⁷).
pub(crate) fn turn(x: f64) -> (f64, f64) {
    let q = (x / (PI / 2.0) + 0.5) as i64;
    let y = x - q as f64 * PI / 2.0;
    let y2 = y * y;
    let s = y * (1.0 - y2 / 6.0 * (1.0 - y2 / 20.0 * (1.0 - y2 / 42.0 * (1.0 - y2 / 72.0))));
    let c = 1.0 - y2 / 2.0 * (1.0 - y2 / 12.0 * (1.0 - y2 / 30.0 * (1.0 - y2 / 56.0 * (1.0 - y2 / 90.0))));
    match q.rem_euclid(4) { 0 => (s, c), 1 => (c, -s), 2 => (-s, -c), _ => (-c, s) }
}

/// How an airway is held at one moment. All that an act says.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Hold {
    /// Air going out, ml a second (in: less than nothing).
    pub flow: i32,
    /// How far apart the folds are, µm: 0 shut, some 300 to speak, 7,500 to breathe.
    pub gap: i32,
    /// How tight they are, Pa.
    pub tension: i32,
    /// How far the mouth is open at its narrowest, and the nose, mm² (0: shut).
    pub mouth: i32,
    pub nose: i32,
    /// Where the tongue parts the tube, ‰ of its length from the folds, and how
    /// wide the front is, ‰ of the back.
    pub back: i32,
    pub wide: i32,
    /// The soft palate hangs loose in the stream (asleep on one's back).
    pub loose: bool,
}

/// The same as it is told to be heard: what comes of it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Moment {
    /// Air through the folds, ml a second, either way.
    pub flow: i32,
    /// What swings (folds, or a loose palate), tenths of a hertz; 0: nothing.
    pub dhz: i32,
    /// The part of each swing in which it falls shut, ‰.
    pub shut: i32,
    /// The part of the flow that it chops, ‰: all of it by folds that meet, some by a
    /// palate that never quite shuts.
    pub chop: i32,
    /// Noise of the air through the folds and through the mouth or nose, pW, and
    /// how high the second is loudest, Hz.
    pub throat: i32,
    pub slit: i32,
    pub slit_hz: i32,
    /// Where the tube rings, Hz.
    pub rings: [i32; 4],
}

/// The noise of `flow` m³/s through `area` m², W: a gap's dipoles, ρv⁶A/c³ by an
/// efficiency. A thousandth for a free jet; ten times that where it strikes teeth
/// or the nose's folds [guesses: usual orders for jets and for jets on edges].
fn hiss(flow: f64, area: f64, part: f64) -> f64 {
    if area <= 0.0 { return 0.0 }
    let v = (flow / area).min(150.0);
    part * RHO * v * v * v * v * v * v * area / (C * C * C)
}
const JET: f64 = 1e-3;
const EDGE: f64 = 1e-2;

/// The least pressure that keeps folds swinging, Pa (the usual 0.2 to 0.4 kPa,
/// from memory), and the widest gap over which they do, ‰ of their length.
const SWINGS_AT: f64 = 250.0;
const SWINGS_WITHIN: f64 = 0.08;

impl Airway {
    /// The pressure that drives `flow` ml/s through folds `gap` µm apart, Pa.
    pub fn under(&self, flow: i32, gap: i32) -> f64 {
        let a = self.folds() * gap.max(1) as f64 * 1e-6;
        let v = flow.abs() as f64 * 1e-6 / a;
        0.5 * RHO * v * v
    }

    /// Where the tube rings, held so. Shut lips send all of it through the nose:
    /// a longer tube.
    pub fn shape(&self, h: &Hold) -> [i32; 4] {
        if h.mouth <= 0 { Airway { tract_um: self.tract_um * 13 / 10, ..*self }.rings(500, 500) } else { self.rings(if h.back > 0 { h.back } else { 500 }, if h.wide > 0 { h.wide } else { 1000 }) }
    }

    /// What comes of holding it so.
    pub fn moment(&self, h: &Hold) -> Moment { self.ringing(h, self.shape(h)) }

    fn ringing(&self, h: &Hold, rings: [i32; 4]) -> Moment {
        let flow = h.flow.abs() as f64 * 1e-6;
        let folds = self.folds();
        let under = self.under(h.flow, h.gap);
        let swings = h.flow > 0 && h.gap > 0 && h.gap as f64 * 1e-6 <= SWINGS_WITHIN * folds && under >= SWINGS_AT && h.tension > 0;
        let (dhz, shut, chop) = if swings {
            // The harder they are blown the faster they fall shut: a fifth of the
            // swing at the 0.8 kPa of plain speech, half that at twice it.
            ((self.pitch(h.tension as f64, under) * 10.0) as i32, (200.0 * 800.0 / under).clamp(50.0, 400.0) as i32, 1000)
        } else if h.loose && h.flow != 0 { (self.palate_dhz as i32, 200, 300) } else { (0, 200, 1000) }; // [guesses for the palate]
        let pw = |w: f64| (w * 1e12).min(2e9) as i32;
        // The narrowest place past the folds: teeth and lips, and the nose. Air
        // takes both by how wide they are.
        let out = (h.mouth.max(0) + h.nose.max(0)) as f64 * 1e-6;
        let (mouth, nose) = (h.mouth.max(0) as f64 * 1e-6, h.nose.max(0) as f64 * 1e-6);
        let at = |a: f64| if out > 0.0 { hiss(flow * a / out, a, EDGE) } else { 0.0 };
        // A jet is loudest at a fifth of its speed over its width; one at the teeth
        // rings the little hollow in front of them, 1.5 cm in a man.
        let v = if out > 0.0 { flow / out } else { 0.0 };
        let hollow = C / (4.0 * 0.015 * self.size as f64 / 1000.0);
        let slit_hz = if mouth > 0.0 && mouth < 40e-6 { hollow } else { (0.2 * v / out.max(1e-6).sqrt()).max(300.0).min(hollow) };
        // (The folds' own opening, at its widest swing or as it is held.)
        let gap = folds * h.gap.max(0) as f64 * 1e-6;
        Moment { flow: h.flow.abs(), dhz, shut, chop, throat: pw(hiss(flow, gap, JET)), slit: pw(at(mouth) + at(nose)), slit_hz: slit_hz as i32, rings }
    }
}

/// How sharply each of the tube's rings stands out: its width at half power, Hz
/// (the usual figures for men, from memory).
pub const WIDTHS: [f64; 4] = [80.0, 100.0, 150.0, 250.0];
/// How much of each swing they stand open while they part.
pub const PARTING: f64 = 0.6;

/// How the tube takes a pitch, as power, with nothing taken at 0 Hz.
fn through(rings: &[i32; 4], hz: f64) -> f64 {
    let mut g = 1.0;
    for (f, w) in rings.iter().zip(WIDTHS) {
        if *f <= 0 { continue }
        let f = *f as f64;
        let (x, y) = (1.0 - hz * hz / (f * f), hz * w / (f * f));
        g /= x * x + y * y;
    }
    g
}

impl Moment {
    /// What it gives off in each octave, pW.
    ///
    /// Each swing lets a puff through: flow that rises over [`PARTING`] of it and
    /// falls to nothing over `shut`. The mouth is a small source, so what is
    /// heard is how fast the flow changes: ρ⟨U̇²⟩/4πc, multiple by multiple of the
    /// pitch, each as the tube takes it.
    pub fn bands(&self) -> [i64; BANDS] {
        let mut b = [0.0; BANDS];
        if self.dhz > 0 {
            let (f0, q) = (self.dhz as f64 / 10.0, self.shut as f64 / 1000.0);
            // (The puff's middle height is the flow: its top is 2 ÷ its length.)
            let top = 2.0 * self.flow as f64 * self.chop as f64 * 1e-9 / (PARTING + q);
            // The change of flow is one height while they part, another while they
            // shut: each multiple's share of that is the difference of a few turns.
            let (up, down) = (top / PARTING, top / q);
            let ((s1, c1), (s2, c2)) = (turn(2.0 * PI * PARTING), turn(2.0 * PI * (PARTING + q)));
            let (mut a, mut b2) = ((1.0, 0.0), (1.0, 0.0));
            let most = (11_000.0 / f0).min(200.0) as usize;
            for n in 1..=most {
                a = (a.0 * c1 - a.1 * s1, a.0 * s1 + a.1 * c1);
                b2 = (b2.0 * c2 - b2.1 * s2, b2.0 * s2 + b2.1 * c2);
                let (x, y) = (up * (1.0 - a.0) - down * (a.0 - b2.0), -up * a.1 - down * (a.1 - b2.1));
                let w = PI * n as f64;
                let hz = n as f64 * f0;
                b[band_of(hz as u32)] += RHO / (4.0 * PI * C) * f0 * f0 * 1e12 * (x * x + y * y) / (2.0 * w * w) * through(&self.rings, hz);
            }
        }
        // Breath noise: broad. The throat's goes through the tube too.
        let rings: f64 = (0..BANDS).map(|k| THROAT[k] * through(&self.rings, BAND_HZ[k] as f64).min(10.0)).sum::<f64>().max(1e-9);
        let near = band_of(self.slit_hz.max(1) as u32);
        for k in 0..BANDS {
            b[k] += self.throat as f64 * THROAT[k] * through(&self.rings, BAND_HZ[k] as f64).min(10.0) / rings;
            b[k] += self.slit as f64 * if k == near { 0.5 } else if k.abs_diff(near) == 1 { 0.25 } else { 0.0 };
        }
        b.map(|v| v.min(1e15) as i64)
    }
}
/// A jet's noise by octave before the tube: flat from 200 Hz to 2 kHz at the
/// mouth, as breath is held to be (Scott, Lea and Cain, in DESIGN.md).
pub const THROAT: [f64; BANDS] = [0.01, 0.04, 0.1, 0.15, 0.25, 0.25, 0.14, 0.06];

/// How often an act's hold is looked at, µs, and how many times a tick.
pub const EVERY_US: u32 = 10_000;
pub const LOOKS: usize = 5;

/// One tick of one body's voice.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Sung {
    /// Whose (playback goes on from its last tick).
    pub who: u64,
    /// At each 10 ms of the tick, and at its end: the breath, or
    pub moments: [Moment; LOOKS + 1],
    /// what is said on it.
    pub said: Option<[Frame; LOOKS + 1]>,
}

impl Sung {
    /// What it gives off in each octave over the tick, pW.
    pub fn bands(&self) -> [i64; BANDS] {
        let mut b = [0i64; BANDS];
        if let Some(said) = &self.said { for f in &said[..LOOKS] { for (b, v) in b.iter_mut().zip(f.bands()) { *b += v / LOOKS as i64 } } return b }
        for m in &self.moments[..LOOKS] { for (b, v) in b.iter_mut().zip(m.bands()) { *b += v / LOOKS as i64 } }
        b
    }
}

/// An act of the breath from start to end: how the airway is held at some moments,
/// straight between them; or what is said, a frame each 10 ms.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Line { pub cause: Cause, pub airway: Airway, pub holds: Vec<(u32, Hold)>, /** Where the tube rings at each. */ rings: Vec<[i32; 4]>, pub said: Vec<Frame> }

impl Line {
    pub fn new(cause: Cause, airway: Airway, holds: Vec<(u32, Hold)>) -> Line {
        let mut rings: Vec<[i32; 4]> = Vec::with_capacity(holds.len());
        let shape = |h: &Hold| if h.mouth <= 0 { (0, 0) } else { (h.back, h.wide) };
        for (k, (_, h)) in holds.iter().enumerate() {
            let same = holds[..k].iter().position(|o| shape(&o.1) == shape(h));
            rings.push(same.map_or_else(|| airway.shape(h), |j| rings[j]));
        }
        Line { cause, airway, holds, rings, said: Vec::new() }
    }
    /// Something said (or made by a throat in the same way).
    pub fn says(cause: Cause, airway: Airway, said: Vec<Frame>) -> Line { Line { cause, airway, holds: Vec::new(), rings: Vec::new(), said } }
    pub fn long_us(&self) -> u32 { self.holds.last().map_or(self.said.len() as u32 * EVERY_US, |h| h.0) }
    /// What comes of it `us` after it began.
    pub fn at(&self, us: u32) -> Moment {
        let n = self.holds.len();
        let Some(k) = self.holds.iter().position(|h| h.0 > us) else { return if n == 0 { Moment::default() } else { self.airway.ringing(&Hold { flow: 0, ..self.holds[n - 1].1 }, self.rings[n - 1]) } };
        if k == 0 { return self.airway.ringing(&self.holds[0].1, self.rings[0]) }
        let ((t0, a), (t1, b)) = (self.holds[k - 1], self.holds[k]);
        let mix = |x: i32, y: i32| (x as i64 + (y - x) as i64 * (us - t0) as i64 / (t1 - t0).max(1) as i64) as i32;
        let h = Hold { flow: mix(a.flow, b.flow), gap: mix(a.gap, b.gap), tension: mix(a.tension, b.tension), mouth: mix(a.mouth, b.mouth), nose: mix(a.nose, b.nose), back: mix(a.back, b.back), wide: mix(a.wide, b.wide), loose: a.loose };
        self.airway.ringing(&h, core::array::from_fn(|r| mix(self.rings[k - 1][r], self.rings[k][r])))
    }
    /// The tick that begins `us` into it.
    pub fn tick(&self, us: u32) -> Sung {
        let last = self.said.last();
        // (After its end it holds its pitch, with nothing in it.)
        let frame = |k: usize| self.said.get(us as usize / EVERY_US as usize + k).copied().unwrap_or_else(|| Frame { parts: [0; PARTS], ..*last.expect("not empty") });
        Sung { who: self.cause.who, moments: if last.is_some() { [Moment::default(); LOOKS + 1] } else { core::array::from_fn(|k| self.at(us + k as u32 * EVERY_US)) }, said: last.map(|_| core::array::from_fn(frame)) }
    }
    /// All the air it moves out, and in, ml.
    ///
    /// (Speech is taken to spend 150 ml a second in a man [a usual figure, from memory].)
    pub fn air(&self) -> [i64; 2] {
        if !self.said.is_empty() { return [self.airway.by2(150) as i64 * self.said.len() as i64 / 100, 0] }
        let mut a = [0i64; 2];
        for w in self.holds.windows(2) { let v = (w[0].1.flow + w[1].1.flow) as i64 * (w[1].0 - w[0].0) as i64 / 2_000; a[(v < 0) as usize] += v.abs() }
        a.map(|v| v / 1000)
    }
}

// ---- what bodies do with it --------------------------------------------------

/// Wide open to breathe: the gap between the folds, µm for a man [a glottis of
/// 1.2 cm², a usual figure]; the nose's narrowest, both sides, and a mouth hung
/// open, mm² [usual figures, from memory].
pub(crate) const OPEN: i32 = 7_500;
pub(crate) const NOSE: i32 = 80;
pub(crate) const MOUTH: i32 = 250;

impl Airway {
    pub(crate) fn by(&self, v: i32) -> i32 { (v as i64 * self.size as i64 / 1000) as i32 }
    pub(crate) fn by2(&self, v: i32) -> i32 { (v as i64 * self.size as i64 * self.size as i64 / 1_000_000) as i32 }

    /// One breath of `ml`, in and out again in `us`. Past `mouth` (a body
    /// working hard) it goes through the mouth too, as a person's does from some
    /// 40 litres a minute [a usual figure, from memory].
    pub fn breath(&self, ml: i32, us: u32, mouth: bool) -> Vec<(u32, Hold)> {
        let h = Hold { gap: self.by(OPEN) * if mouth { 14 } else { 10 } / 10, nose: self.by2(NOSE), mouth: if mouth { self.by2(MOUTH) } else { 0 }, back: 500, wide: 1000, ..Hold::default() };
        // In for two fifths of it and out for the rest, each a half swing (its
        // height π/2 times its middle).
        const SWELL: [i64; 9] = [0, 383, 707, 924, 1000, 924, 707, 383, 0];
        let (into, out) = (us * 2 / 5, us - us * 2 / 5);
        let top = |us: u32| ml as i64 * 1_570_796 / us.max(1) as i64;
        let mut v: Vec<(u32, Hold)> = Vec::new();
        for (from, long, way) in [(0, into, -1), (into, out, 1)] {
            for (k, s) in SWELL.iter().enumerate() { if k == 0 && from > 0 { continue } v.push((from + long / 8 * k as u32, Hold { flow: (way * top(long) * s / 1000) as i32, ..h })) }
        }
        v
    }
}

/// How tight folds are in plain speech, Pa [guess, near the 18 kPa given for speech
/// at a middling pitch: Hunter and Titze, in DESIGN.md]. The same for a man, a
/// woman and a child: their pitches differ by their folds' length alone.
pub const SPEAKING: i32 = 13_500;

/// Acts written by hand. **Nothing in the simulation makes a body cough, sneeze or
/// snore, and nothing but tests and one film, which says so, may call these.** They
/// are here to show that the instrument is ready for the day a body has a cause.
pub mod by_hand {
    use super::*;
    use crate::mumble::{noise, Shape};

    /// A cough: the breath held shut lets go in a burst, rushes on through an open
    /// throat, and the folds catch the end of it. Then again, weaker. (The three
    /// parts, and that the burst takes some 50 ms and the rush some 200, are how coughs
    /// are usually described, from memory.)
    pub fn cough(a: &Airway) -> Vec<Frame> {
        let one = |db: i32| [
            Shape { ms: 10, db, hz: 700, wide: 4, air: 1_000, dhz: 0 }, Shape { ms: 40, db: db - 3, hz: 900, wide: 4, air: 1_000, dhz: 0 },
            Shape { ms: 90, db: db - 13, hz: 1_000, wide: 3, air: 1_000, dhz: 0 }, Shape { ms: 80, db: db - 15, hz: 800, wide: 2, air: 550, dhz: 1_500 },
            Shape { ms: 70, db: db - 20, hz: 650, wide: 2, air: 450, dhz: 1_150 }, Shape { ms: 60, db: db - 45, hz: 600, wide: 2, air: 700, dhz: 950 },
        ];
        let rest = Shape { ms: 160, db: 0, hz: 700, wide: 2, air: 1_000, dhz: 0 };
        noise(a, &[&one(82)[..], &[rest], &one(76)[..]].concat())
    }

    /// A sneeze: a voiced gasp in, higher and higher, a moment's hold, and a hiss
    /// through the teeth that drops into an open sigh.
    pub fn sneeze(a: &Airway) -> Vec<Frame> {
        noise(a, &[
            Shape { ms: 30, db: 40, hz: 700, wide: 2, air: 500, dhz: 1_700 }, Shape { ms: 260, db: 54, hz: 900, wide: 2, air: 550, dhz: 2_300 }, Shape { ms: 60, db: 30, hz: 1_000, wide: 2, air: 900, dhz: 2_600 },
            Shape { ms: 190, db: 0, hz: 1_000, wide: 2, air: 1_000, dhz: 0 },
            Shape { ms: 15, db: 84, hz: 3_400, wide: 3, air: 1_000, dhz: 0 }, Shape { ms: 130, db: 80, hz: 3_000, wide: 3, air: 970, dhz: 2_600 },
            Shape { ms: 90, db: 74, hz: 1_300, wide: 3, air: 600, dhz: 2_300 }, Shape { ms: 160, db: 62, hz: 700, wide: 2, air: 600, dhz: 1_500 }, Shape { ms: 120, db: 30, hz: 600, wide: 2, air: 900, dhz: 1_200 },
        ])
    }

    /// A snore: a sleeper's breath in, that rattles the loose palate, and a soft one out.
    /// The rattle is a run of slaps and rushing air, some fifty a second and none
    /// like the last, so it has no note [guess; snorers' palates flap 30 to 100 times a
    /// second].
    pub fn snore(a: &Airway) -> Vec<Frame> {
        let mut v = noise(a, &[
            Shape { ms: 250, db: 38, hz: 500, wide: 3, air: 900, dhz: 420 }, Shape { ms: 500, db: 58, hz: 450, wide: 3, air: 500, dhz: 520 }, Shape { ms: 450, db: 60, hz: 600, wide: 3, air: 480, dhz: 480 }, Shape { ms: 200, db: 36, hz: 600, wide: 3, air: 900, dhz: 400 },
            Shape { ms: 500, db: 0, hz: 700, wide: 3, air: 1_000, dhz: 0 }, Shape { ms: 500, db: 36, hz: 1_100, wide: 3, air: 1_000, dhz: 0 }, Shape { ms: 700, db: 20, hz: 900, wide: 3, air: 1_000, dhz: 0 },
        ]);
        // (A palate's own pace, by the body's size, and never two flaps alike.)
        for f in v.iter_mut() { f.rough = 1_000; f.dhz = (f.dhz as i64 * a.palate_dhz as i64 / 1_020) as i32 }
        v
    }
}

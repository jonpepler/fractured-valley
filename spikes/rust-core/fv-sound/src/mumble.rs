//! What someone says, as their mouth then mumbles it.
//!
//! Nobody in the valley speaks a language, so there are no words to hear: only a
//! voice going up and down over open and shut sounds, that asks, tells, blames or
//! calls. What is meant and how comes from [`fv_speech::Utterance`]; this turns it
//! into [`Frame`]s, a hundred a second, which playback sounds as they are.
//!
//! - **The tune** goes by the [`Intent`]: a question ends high, a statement falls, blame
//!   leaps up early. The folds follow it with a lag, as they do in life.
//! - **Whose voice** it is goes by the body, as before: the folds' length gives
//!   the pitch, the tube's length where it rings ([`Airway`]).
//! - **How loud** it is meant changes more than the level. Louder is higher in pitch,
//!   opener and far brighter; under some 50 dB the folds let go and it is a whisper. All
//!   of that slides, so there is no line between whispering, talking and shouting.
//! - **Breath, warmth and mood** ([`Manner`]) slide in the same way.
//! - **The shapes a mouth makes** as it opens and shuts are the only thing here not worked
//!   out: `mouths.bin` holds 120 of them, a quarter of a second each, as how
//!   loud each of 40 bands is, hundredths of a second apart. They were measured off
//!   made-up syllables ("lubəne", "wodɪ") spoken by a speech synthesiser (Kokoro-82M,
//!   Apache 2.0) in a mean of four men's and of four women's voices of its own, so
//!   they are nobody's. No recording is in it, nor any pitch, timing or sound.
//!
//! With + − × ÷ √ only, rounded to integers, like the rest.

use crate::event::{band_of, BANDS, BAND_HZ};
use crate::voice::{turn, Airway, Hold, MOUTH, NOSE, OPEN, SPEAKING};
use fv_speech::{Intent, Utterance};

/// How many bands a mouth's shape is told in, and the middle of each, Hz: evenly
/// spaced as an ear hears pitch (the mel scale).
pub const PARTS: usize = 40;
pub const PART_HZ: [i32; PARTS] = [60, 116, 176, 241, 310, 385, 465, 551, 643, 742, 849, 963, 1085, 1217, 1359, 1510, 1674, 1849, 2037, 2239, 2455, 2688, 2938, 3206, 3495, 3804, 4136, 4493, 4876, 5287, 5729, 6203, 6713, 7260, 7847, 8477, 9154, 9881, 10662, 11500];
/// Frames a second, and in a tick.
pub const EVERY_US: u32 = crate::voice::EVERY_US;

/// A voice at one moment.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Frame {
    /// The folds' pitch, tenths of a hertz.
    pub dhz: i32,
    /// How much of it is air rushing and not folds swinging, ‰: all of a whisper.
    pub air: i32,
    /// Over this pitch, Hz, it is mostly air even so.
    pub air_hz: i32,
    /// How ragged the folds swing, ‰.
    pub rough: i32,
    /// How loud each band is at 1 m: dB SPL in each hertz, doubled, and 60 more.
    pub parts: [u8; PARTS],
}

impl Default for Frame { fn default() -> Frame { Frame { dhz: 1_000, air: 0, air_hz: 6_500, rough: 0, parts: [0; PARTS] } } }

/// dB in each hertz of a band's own number.
pub fn part_db(v: u8) -> f64 { v as f64 / 2.0 - 30.0 }

/// How wide each band is, Hz: half-way to its neighbours.
fn width(k: usize) -> f64 { (PART_HZ[(k + 1).min(PARTS - 1)] - PART_HZ[k.saturating_sub(1)]) as f64 / 2.0 }

/// 10^(db/10), the same on every machine (nine terms, halved four times: to 10⁻¹²).
fn ten(db: f64) -> f64 {
    let whole = (db / 10.0) as i32 - if db < 0.0 { 1 } else { 0 };
    let x = (db - 10.0 * whole as f64) * 0.230_258_509_299_404_57 / 16.0;
    let (mut term, mut sum) = (1.0, 1.0);
    for n in 1..9 { term *= x / n as f64; sum += term }
    for _ in 0..4 { sum *= sum }
    for _ in 0..whole.abs() { if whole > 0 { sum *= 10.0 } else { sum /= 10.0 } }
    sum
}
/// 10·log₁₀ of it, by halving.
fn db_of(x: f64) -> f64 { let (mut lo, mut hi) = (-200.0, 200.0); for _ in 0..40 { let mid = 0.5 * (lo + hi); if ten(mid) < x { lo = mid } else { hi = mid } } 0.5 * (lo + hi) }
/// 2^(semitones/12).
fn semitones(s: f64) -> f64 { ten(s * 0.250_858_329_719_983_9) }

impl Frame {
    /// What it gives off in each octave, pW.
    pub fn bands(&self) -> [i64; BANDS] {
        let mut b = [0.0; BANDS];
        // (0 dB is a pW a square metre.)
        for k in 0..PARTS { if self.parts[k] > 0 { b[band_of(PART_HZ[k] as u32)] += 4.0 * core::f64::consts::PI * ten(part_db(self.parts[k])) * width(k) } }
        b.map(|v| v as i64)
    }
}

/// The mouth's shapes: where each starts and how long it is, which follows it in the
/// mouth they come from, and all their bands in quarters of a dB under 0.
struct Mouths { long: &'static [u8], next: &'static [u8], from: [u16; 64], parts: &'static [u8] }

const DATA: &[u8] = include_bytes!("mouths.bin");

impl Mouths {
    /// A man's or a woman's.
    fn of(man: bool) -> Mouths {
        let mut at = 4;
        loop {
            let n = DATA[at] as usize;
            let (long, next) = (&DATA[at + 1..at + 1 + n], &DATA[at + 1 + n..at + 1 + 2 * n]);
            let (mut from, mut all) = ([0u16; 64], 0usize);
            for (f, l) in from.iter_mut().zip(long) { *f = all as u16; all += *l as usize }
            let start = at + 1 + 2 * n;
            if man || at > 4 { return Mouths { long, next, from, parts: &DATA[start..start + all * PARTS] } }
            at = start + all * PARTS;
        }
    }
    /// Shape `j` at its `k`th hundredth of a second, dB.
    fn at(&self, j: usize, k: usize) -> [f64; PARTS] { let i = (self.from[j] as usize + k) * PARTS; core::array::from_fn(|p| self.parts[i + p] as f64 / 4.0 - 63.75) }
}
/// How long a tube those shapes were made in, µm: a man's of 1.73 m by
/// [`Airway::of_person`]'s rule, and a grown woman's (14 cm: Fitch and Giedd 1999, from
/// memory).
const TUBE_UM: [f64; 2] = [158_000.0, 141_000.0];

/// How much louder each octave (125 Hz to 8 kHz) is than in plain talk when the
/// voice is raised, loud and shouted, dB, and how much louder it is in all, dB(A):
/// ANSI S3.5-1997's speech spectra, as Odeon's application note gives them.
const LOUDER: [(f64, [f64; 7]); 4] = [(0.0, [0.0; 7]), (7.1, [5.0, 4.2, 5.9, 8.9, 8.0, 7.5, 3.9]), (14.2, [9.0, 6.8, 10.6, 17.2, 17.1, 16.1, 10.3]), (22.5, [10.0, 7.8, 15.0, 26.3, 26.6, 25.1, 19.6])];
/// A whisper's beside plain talk: next to nothing under the first ring, where the
/// folds would be [guess].
const WHISPER: [f64; 7] = [-26.0, -24.0, -19.0, -11.0, -8.0, -6.0, -4.0];

/// A sentence's tune.
struct Tune {
    /// Where the middle of the voice goes, semitones, at some points ‰ of the way.
    path: &'static [(i32, f64)],
    /// What the last beat adds.
    last: f64,
    /// How far a beat of weight stands out.
    lift: f64,
}
/// [All guesses, of the usual shapes in English: a question that ends some ten semitones
/// up, a statement that sinks and falls, an early peak where someone is blamed or
/// warned.]
fn tune(i: Intent) -> Tune {
    use Intent::*;
    let t = |path, last, lift| Tune { path, last, lift };
    match i {
        Ask => t(&[(0, 3.0), (350, 1.0), (700, -1.0), (1_000, 0.0)], 12.0, 3.0),
        Tell | Remind | Correct | Name | Signal => t(&[(0, 3.0), (500, 1.0), (1_000, -2.0)], -5.0, 3.5),
        Propose => t(&[(0, 2.0), (600, 2.0), (1_000, 0.0)], 3.0, 3.5),
        Thank | Praise => t(&[(0, 4.0), (500, 0.0), (1_000, -1.0)], -2.0, 4.0),
        Agree => t(&[(0, -1.0), (1_000, 1.0)], 4.0, 2.0),
        Refuse => t(&[(0, 2.0), (1_000, -2.0)], -5.0, 4.0),
        Warn => t(&[(0, 2.0), (500, 3.0), (1_000, 0.0)], -4.0, 4.5),
        Rejoice => t(&[(0, 3.0), (400, 7.0), (1_000, 1.0)], -6.0, 5.0),
        Accuse => t(&[(0, 1.0), (300, 5.0), (600, 3.0), (1_000, -1.0)], -7.0, 6.0),
        Threaten => t(&[(0, -1.0), (350, 2.0), (1_000, -4.0)], -3.0, 4.0),
        CallForHelp => t(&[(0, 5.5), (1_000, 5.5)], 0.0, 5.0),
    }
}
/// How a call goes up and comes down over its one long beat, semitones: never level, or
/// it would be a siren.
const CALL: [(i32, f64); 6] = [(0, -2.5), (110, 1.5), (260, 3.0), (600, 1.0), (850, -1.0), (1_000, -3.0)];

fn read(t: &[(i32, f64)], at: i32) -> f64 {
    let k = t.iter().position(|p| p.0 >= at).unwrap_or(t.len() - 1).max(1);
    let (a, b) = (t[k - 1], t[k]);
    a.1 + (b.1 - a.1) * ((at - a.0) as f64 / (b.0 - a.0) as f64).clamp(0.0, 1.0)
}

/// Read off a row told by octave from 125 Hz up, for each band: straight between
/// octaves.
fn by_octave(row: &[f64; 7]) -> [f64; PARTS] {
    core::array::from_fn(|p| {
        let hz = PART_HZ[p] as f64;
        let (mut k, mut lo) = (0, 125.0);
        while k < 5 && hz > 2.0 * lo { k += 1; lo *= 2.0 }
        row[k] + (row[k + 1] - row[k]) * ((hz - lo) / lo).clamp(0.0, 1.0)
    })
}

/// How far up a whisper moves the first ring, and the others (Sharifzadeh, McLoughlin
/// and Russell: 37 and 30 % in men and women, and 9 and 8 % for the second).
const WHISPER_LIFTS: [f64; 2] = [0.25, 0.08];
/// How much higher a voice is for each dB it is louder, semitones, and how much of
/// itself higher its first ring: 8.2 semitones and 23 % for 16 dB, in loud speech of
/// untrained men and women (the paper in DESIGN.md).
const LIFTS: [f64; 2] = [0.5, 0.014];

/// The frames of all of `u`, said by someone with such an airway. Nothing for a sign
/// that isn't spoken.
pub fn say(u: &Utterance, a: &Airway) -> Vec<Frame> {
    let beats = u.beats();
    let long = u.long_ms().div_ceil(10) as usize;
    if beats.is_empty() || long < 4 { return Vec::new() }
    let seed = fv_core::rng::hash(u.who, u.began, u.what.intent as u64, 0x6d75_6d62);
    let dice = |k: u64| (fv_core::rng::hash(seed, k, 0, 0) >> 44) as f64 / 1_048_576.0;
    let of = |v: i32| v as f64 / 1_000.0;
    let (breathless, warmth, mood, stirred) = (of(u.how.breathless), of(u.how.warmth), of(u.how.mood), of(u.how.stirred));
    let over = u.how.db as f64 - 60.0;
    let (shout, whisper) = (of(u.shout()), ((50.0 - u.how.db as f64) / 10.0).clamp(0.0, 1.0));
    let man = a.folds() > 0.012_5;
    let mouths = Mouths::of(man);
    let call = u.what.intent == Intent::CallForHelp;
    let tune = tune(u.what.intent);

    // ---- which shapes, one a beat -----------------------------------------------
    // The one that follows in the mouth they come from as often as not; else of two dozen the
    // one that starts most like the last ended, and opens widest where that counts.
    let n = mouths.long.len();
    let mut picked: Vec<usize> = Vec::new();
    for (i, b) in beats.iter().filter(|b| !b.gasp).enumerate() {
        let last = picked.last().copied();
        let next = last.map(|j| mouths.next[j] as usize).filter(|&j| j < n && dice(100 + i as u64) < 0.6);
        let end = last.map(|j| mouths.at(j, mouths.long[j] as usize - 1));
        let cost = |j: usize| {
            let s = mouths.at(j, 0);
            let mean = |s: &[f64; PARTS]| s[..26].iter().sum::<f64>() / 26.0;
            let join = end.map_or(0.0, |e| { let d = mean(&s) - mean(&e); (0..26).map(|p| { let v = s[p] - e[p] - d; if v < 0.0 { -v } else { v } }).sum::<f64>() / 26.0 });
            let open = (0..mouths.long[j] as usize).map(|k| mouths.at(j, k)[9..14].iter().fold(-99.0f64, |a, &b| a.max(b))).fold(-99.0, f64::max);
            join - 0.12 * open * if b.weight <= 1_000 { 0.0 } else if call { 1.0 } else { 0.4 } + if picked.iter().rev().take(3).any(|&p| p == j) { 50.0 } else { 0.0 }
        };
        let j = next.unwrap_or_else(|| (0..24u64).map(|k| (fv_core::rng::hash(seed, i as u64, k, 1) % n as u64) as usize).min_by(|&x, &y| cost(x).total_cmp(&cost(y))).expect("two dozen"));
        picked.push(j);
    }

    // ---- the shapes laid end to end, and what the folds are asked for ---------------
    let mut shape = vec![[-60.0; PARTS]; long];
    let (mut on, mut asked, mut level) = (vec![false; long], vec![0.0; long], vec![0.0; long]);
    let spoken = beats.iter().filter(|b| !b.gasp).count();
    let (mut i, mut prev): (usize, Option<usize>) = (0, None);
    for b in &beats {
        let (from, to) = (b.at as usize / 10, ((b.at + b.long) as usize / 10).min(long));
        if b.gasp { prev = None; for k in from..to { asked[k] = asked[from.max(1) - 1] } continue }
        let (j, m) = (picked[i], to - from);
        let own = mouths.long[j] as usize;
        for k in 0..m {
            let x = k as f64 * (own - 1) as f64 / (m - 1).max(1) as f64;
            let q = (x as usize).min(own - 2);
            let (s, t) = (mouths.at(j, q), mouths.at(j, q + 1));
            shape[from + k] = core::array::from_fn(|p| s[p] + (t[p] - s[p]) * (x - q as f64));
            on[from + k] = true;
        }
        // (What is left between one and the next is spread over a few hundredths.)
        if let Some(was) = prev {
            let gap: [f64; PARTS] = core::array::from_fn(|p| shape[from][p] - shape[from - 1][p]);
            let w = 3.min(m / 2).min(was / 2);
            for z in 0..w { let g = 0.5 * (1.0 - z as f64 / w as f64); for p in 0..PARTS { shape[from - 1 - z][p] += gap[p] * g; shape[from + z][p] -= gap[p] * g } }
        }
        prev = Some(m);
        let way = if spoken > 1 { (i * 1_000 / (spoken - 1)) as i32 } else { 1_000 };
        let weight = of(b.weight as i32);
        // (It sinks as the breath runs down.)
        let at = read(tune.path, way) - 2.5 * of(way) + tune.lift * (weight - 0.5) * 0.8 * (0.8 + 0.4 * dice(200 + i as u64));
        // (A call is never made quite the same way twice.)
        let (early, high) = (0.5 * (dice(300) - 0.5), 1.5 * (dice(301) - 0.5));
        for k in 0..m {
            let into = of((k * 1_000 / (m - 1).max(1)) as i32);
            asked[from + k] = at + if call { high + read(&CALL, ((into + early * into * (1.0 - into)) * 1_000.0) as i32) } else {
                // A beat that counts swells in pitch and sinks again within itself.
                let swell = if weight > 0.5 { tune.lift * (weight - 0.5) * 0.5 * 4.0 * into * (1.0 - into) } else { 0.0 };
                swell + if i == spoken - 1 { tune.last * (1.7 * into - 0.05).clamp(0.0, 1.0) } else { 0.0 }
            };
            level[from + k] = (3.2 * (weight - 0.5) - 4.0 * of(way) * (1.0 - 0.7 * shout)) * (1.0 - 0.4 * shout);
        }
        i += 1;
    }

    // ---- the folds -----------------------------------------------------------------
    // They follow what is asked of them a few hundredths of a second late (three lags,
    // one behind another), wider the more stirred the speaker, flatter the lower.
    let lag = 0.048 * (1.0 + 0.5 * stirred + 0.4 * shout) * (1.0 - 0.2 * warmth);
    let span = 1.15 * ((1.0 + 0.35 * mood + 0.4 * stirred) * (1.0 + 0.35 * mood.min(0.0))).max(0.35);
    let mut y = [asked[0] - 2.0; 3];
    let sway: [f64; 3] = core::array::from_fn(|k| 6.28 * dice(k as u64));
    let mut pitch: Vec<f64> = (0..long).map(|k| {
        for _ in 0..10 { y[0] += lag * (asked[k] - y[0]); y[1] += lag * (y[0] - y[1]); y[2] += lag * (y[1] - y[2]) }
        // (And they are never quite still: Klatt's flutter, more of it in a body
        // that is spent or stirred up.)
        let t = 6.283 * k as f64 * 0.01;
        y[2] * span + 0.12 * (turn(4.7 * t + sway[0]).0 + turn(7.1 * t + sway[1]).0 + turn(2.3 * t + sway[2]).0) * (1.0 + 2.0 * breathless + 1.5 * stirred.max(0.0))
    }).collect();
    let lift = LIFTS[0] * over.max(-10.0) * 0.85 + 1.5 * stirred - warmth + mood;
    let top = (0..long).filter(|&k| on[k]).map(|k| pitch[k] + lift).fold(-99.0, f64::max);
    // (No voice goes much more than an octave over its own, nor one under it.)
    for p in pitch.iter_mut() { *p = (*p + lift - (top - 15.0).max(0.0)).max(-12.0) }
    let own = a.pitch(SPEAKING as f64, 0.0);

    // ---- the mouth and throat ---------------------------------------------------------
    let tube = a.tract_um as f64 / TUBE_UM[!man as usize] / (1.0 + 0.03 * warmth.max(0.0) * (0.5 + mood).max(0.0)); // (a smile shortens it)
    // How much brighter: louder than plain talk by the table, softer by its first step
    // the other way.
    let k = (1..3).find(|&k| over < LOUDER[k].0).unwrap_or(3);
    let u1 = ((over - LOUDER[k - 1].0) / (LOUDER[k].0 - LOUDER[k - 1].0)).clamp(-1.4, 1.2);
    let louder = by_octave(&core::array::from_fn(|o| LOUDER[k - 1].1[o] + (LOUDER[k].1[o] - LOUDER[k - 1].1[o]) * u1));
    // (By the table a shout is nearly all over 1 kHz. By ear that was tinny, so a
    // third of the way is left out.)
    let keep = 1.0 - 0.33 * shout;
    let louder = louder.map(|v| v * keep);
    let hushed = by_octave(&WHISPER);
    // (Warm is a little duller, cold a little sharper: 2 dB an octave over 1.5 kHz [guess].)
    let dull = by_octave(&[0.0, 0.0, 0.0, 0.0, 1.0, 2.0, 3.0]);
    // From which band, and how far on to the next, each takes its loudness.
    let from: [(usize, f64); PARTS] = core::array::from_fn(|p| {
        let hz = PART_HZ[p] as f64;
        let low = { let x = hz / 1_100.0; let x = x * x; 1.0 / (1.0 + x * x) };
        let up = 1.0 + (LIFTS[1] * over.max(0.0) + WHISPER_LIFTS[0] * whisper) * low + WHISPER_LIFTS[1] * whisper;
        let x = (hz * tube / up).clamp(PART_HZ[0] as f64, PART_HZ[PARTS - 1] as f64);
        let q = (1..PARTS - 1).find(|&q| PART_HZ[q] as f64 >= x).unwrap_or(PARTS - 1) - 1;
        (q, (x - PART_HZ[q] as f64) / (PART_HZ[q + 1] - PART_HZ[q]) as f64)
    });
    let mut air = vec![whisper; long];
    for k in 0..long {
        if !on[k] { continue }
        let s = shape[k];
        shape[k] = core::array::from_fn(|p| { let (q, x) = from[p]; s[q] + (s[q + 1] - s[q]) * x + louder[p] * (1.0 - whisper) + hushed[p] * whisper - if warmth > 0.0 { 1.4 } else { 0.5 } * warmth * dull[p] + level[k] });
    }
    // Each stretch between breaths starts and ends softly, on air at the end.
    let ease = if warmth <= 0.0 { 3 } else { 5 };
    let fade = 9 + (6.0 * breathless) as usize - (4.0 * shout).max(if u.what.intent == Intent::Ask { 3.0 } else { 0.0 }) as usize;
    let mut k = 0;
    while k < long {
        if !on[k] { k += 1; continue }
        let end = (k..long).find(|&e| !on[e]).unwrap_or(long);
        let m = end - k;
        for z in 0..ease.min(m) { let d = db_of(((z as f64 + 0.5) / ease as f64) * ((z as f64 + 0.5) / ease as f64)); for v in shape[k + z].iter_mut() { *v += d } }
        for z in 0..fade.min(m) { let g = ((z as f64 + 0.3) / fade as f64).min(1.0); let d = db_of(g * g); for v in shape[end - 1 - z].iter_mut() { *v += d } }
        for z in 0..(fade + 4).min(m) { let g = 0.5 * (0.3 + breathless) * (1.0 - z as f64 / (fade + 4) as f64); air[end - 1 - z] = air[end - 1 - z].max(g) }
        k = end;
    }
    // As loud as it is meant, while there is voice.
    let power = |s: &[f64; PARTS]| (0..PARTS).map(|p| ten(s[p]) * width(p)).sum::<f64>();
    let count = on.iter().filter(|v| **v).count().max(1);
    let mean = (0..long).filter(|&k| on[k]).map(|k| power(&shape[k])).sum::<f64>() / count as f64;
    let gain = u.how.db as f64 - db_of(mean);
    // The breaths between are breaths as anyone takes them ([`Airway::breath`]), snatched:
    // some 2.2 litres a second at the quickest, in a man, through the mouth.
    if beats.iter().any(|b| b.gasp) {
        let hold = Hold { flow: -a.by(a.by2(2_200)), gap: a.by(OPEN) * 14 / 10, mouth: a.by2(MOUTH), nose: a.by2(NOSE), back: 500, wide: 1_000, ..Hold::default() };
        let m = a.moment(&hold);
        let b8 = m.bands();
        // (An octave is 0.707 of its middle wide.)
        let of8: [f64; BANDS] = core::array::from_fn(|b| db_of(b8[b].max(1) as f64 / (4.0 * core::f64::consts::PI) / (0.707 * BAND_HZ[b] as f64)));
        let gasp: [f64; PARTS] = core::array::from_fn(|p| {
            let hz = PART_HZ[p] as f64;
            let k = (0..BANDS - 2).find(|&k| hz < BAND_HZ[k + 1] as f64).unwrap_or(BANDS - 2);
            let x = ((hz - BAND_HZ[k] as f64) / (BAND_HZ[k + 1] - BAND_HZ[k]) as f64).clamp(0.0, 1.3);
            // (And the tube rings in it, a little.)
            of8[k] + (of8[k + 1] - of8[k]) * x + m.rings.iter().map(|f| { let y = (hz - *f as f64) / 200.0; 4.0 / (1.0 + y * y) }).sum::<f64>() - 2.0
        });
        for b in beats.iter().filter(|b| b.gasp) {
            let (from, to) = (b.at as usize / 10 + 2, (b.at + b.long) as usize / 10 - 1);
            for k in from..to.min(long) {
                let x = (k - from) as f64 / (to - from).max(1) as f64;
                // (Loud as the flow's sixth power, and that is a half swing.)
                let swell = 3.0 * db_of((4.0 * x * (1.0 - x)).max(1e-3));
                shape[k] = gasp.map(|v| v - gain + swell);
                (on[k], air[k]) = (true, 1.0);
            }
        }
    }

    // Above this it is mostly air: lower the breathier.
    let air_hz = 6_500.0 * semitones(12.0 * (-1.3 * breathless - 0.7 * warmth + 0.6 * shout + 0.4 * stirred));
    // (Strain and anger make the folds swing raggedly.)
    let rough = 1_000.0 * (shout * (0.6 * stirred.max(0.0) + if call { 0.35 } else { 0.0 }) + 0.25 * (-warmth).max(0.0) * (0.4 + 0.6 * stirred.max(0.0))).min(1.0);
    (0..long).map(|k| Frame {
        dhz: ((own * semitones(pitch[k]) * 10.0 + 0.5) as i32).clamp(400, 14_000),
        air: (air[k] * 1_000.0 + 0.5) as i32,
        air_hz: air_hz as i32,
        rough: rough as i32,
        parts: if on[k] { shape[k].map(|v| ((v + gain + 30.0) * 2.0 + 0.5).clamp(0.0, 255.0) as u8) } else { [0; PARTS] },
    }).collect()
}

/// One bend in something a throat does that isn't speech: this long after the
/// last, so loud at 1 m, loudest about `hz`, `wide` octaves to either side before it is
/// 12 dB down, so much of it air, ‰, over folds (or a palate) at `dhz`.
#[derive(Clone, Copy, Debug)]
pub struct Shape { pub ms: u32, pub db: i32, pub hz: i32, pub wide: i32, pub air: i32, pub dhz: i32 }

/// The frames of such shapes one after another, straight between them, for a body with
/// this airway: a small one's rings higher by its tube and is quieter by its size.
pub fn noise(a: &Airway, shapes: &[Shape]) -> Vec<Frame> {
    let tube = 155_000.0 / a.tract_um.max(1) as f64;
    let size = db_of((a.size as f64 / 1_000.0) * (a.size as f64 / 1_000.0));
    let mut out = Vec::new();
    let mut was = Shape { ms: 0, db: 0, ..shapes[0] };
    for s in shapes {
        let n = (s.ms / 10).max(1);
        for k in 1..=n {
            let u = k as f64 / n as f64;
            let mix = |a: i32, b: i32| a as f64 + (b - a) as f64 * u;
            let (hz, wide) = (mix(was.hz, s.hz) * tube, mix(was.wide, s.wide));
            // (Loudness falls and rises evenly to the ear.)
            let db = mix(was.db, s.db) + size;
            let parts: [f64; PARTS] = core::array::from_fn(|p| {
                // 12 dB down at `wide` octaves, by a bell over the pitch's ratio, and a
                // throat's own rings, faint, over it.
                let x = PART_HZ[p] as f64 / hz;
                let off = db_of(x) / 3.010_3 / wide;
                let ring = |n: f64| { let x = (PART_HZ[p] as f64 / (n * 565.0 * tube) - 1.0) * 6.0; 5.0 / (1.0 + x * x) };
                -12.0 * off * off / (1.0 + 0.15 * off * off) + ring(1.0) + ring(2.6) + ring(4.8)
            });
            let level = db_of((0..PARTS).map(|p| ten(parts[p]) * width(p)).sum::<f64>());
            let dhz = if s.dhz == 0 { was.dhz } else if was.dhz == 0 { s.dhz } else { mix(was.dhz, s.dhz) as i32 };
            out.push(Frame { dhz: ((dhz.max(400)) as f64 * tube) as i32, air: mix(was.air, s.air) as i32, air_hz: 3_000, rough: 300, parts: if db < 10.0 { [0; PARTS] } else { parts.map(|v| ((v - level + db + 30.0) * 2.0 + 0.5).clamp(0.0, 255.0) as u8) } });
        }
        was = Shape { dhz: if s.dhz == 0 { was.dhz } else { s.dhz }, ..*s };
    }
    out
}

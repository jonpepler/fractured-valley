//! What is done with the breath: a voice's pitch goes by the folds' length, its colour
//! by the tube's, its tune by what is meant and its strength by how loud; and it
//! plays as loud as it is told.

use fv_sound::synth::Synth;
use fv_sound::mumble::{self, Frame, PARTS, PART_HZ};
use fv_sound::voice::{by_hand, Airway, Hold, Line, Moment, Source, Sung, SPEAKING};
use fv_sound::{hear_all, Act, ByHand, Cause, Event, Kind};
use fv_speech::{Intent, Manner, Meaning, Topic, Utterance, INTENTS};

const SR: u32 = 48_000;

fn man() -> Airway { Airway::of_person(1_700_000, true) }
fn woman() -> Airway { Airway::of_person(1_550_000, false) }
fn child() -> Airway { Airway::of_person(1_150_000, false) }

/// The act heard from 1 m in still air: 0.1 s of nothing, then it, left and right as power.
fn play(a: Airway, holds: Vec<(u32, Hold)>) -> Vec<f32> { sound(&Line::new(CAUSE, a, holds)) }
fn says(a: Airway, said: Vec<Frame>) -> Vec<f32> { sound(&Line::says(CAUSE, a, said)) }
const CAUSE: Cause = Cause { who: 7, act: Act::ByHand(ByHand::Cough), tick: 0 };
/// What someone with that airway makes of it.
fn said(a: Airway, intent: Intent, how: Manner) -> Vec<Frame> { mumble::say(&Utterance::new(7, None, 40, Meaning::of(intent, Topic::Nothing), how), &a) }
/// A mouth held open and still, `dhz` high.
fn held(dhz: i32, air: i32) -> Vec<Frame> { let f = said(man(), Intent::Tell, Manner::plain(60)); let loud = f.iter().max_by_key(|f| f.parts.iter().map(|v| *v as u32).sum::<u32>()).unwrap(); vec![Frame { dhz, air, rough: 0, ..*loud }; 60] }
/// How well a stretch matches itself a swing later, at best.
fn matches(x: &[f32]) -> f64 { let n = x.len() - 1_000; (120..960).map(|lag| { let (mut a, mut b, mut c) = (0f64, 0f64, 0f64); for i in 0..n { let (p, q) = (x[i] as f64, x[i + lag] as f64); a += p * q; b += p * p; c += q * q } a / (b * c).sqrt().max(1e-30) }).fold(0.0, f64::max) }

fn sound(l: &Line) -> Vec<f32> {
    let w = fv_core::world::World::new(48, 48, 48, 3, fv_core::units::celsius(15));
    let (mut synth, mut out) = (Synth::new(SR), Vec::new());
    synth.volume = 0.05;
    for t in 0..l.long_us().div_ceil(50_000) + 6 {
        let s = l.tick(t * 50_000);
        let power: i64 = s.bands().iter().sum();
        let mut e = Event::new(Kind::Voice, 0, [24, 24, 24], power, 1);
        e.sung = Some(Box::new(s));
        synth.tick(&hear_all(&w, [24, 14, 24], &[e], 8));
        synth.render(&mut out, SR as usize / 20);
    }
    // (Both ears' power: in the middle each has half.)
    out.chunks(2).map(|c| c[0] * 2f32.sqrt() / synth.volume).collect()
}

fn db(x: &[f32]) -> f64 { 10.0 * (x.iter().map(|v| (*v as f64).powi(2)).sum::<f64>() / x.len().max(1) as f64 * 1e10).max(1e-9).log10() }

/// The pitch of a stretch, by how well it matches itself a little later, Hz.
fn pitch(x: &[f32]) -> f64 {
    let at = |lag: usize| { let n = x.len() - 1_000; let (mut a, mut b, mut c) = (0f64, 0f64, 0f64); for i in 0..n { let (p, q) = (x[i] as f64, x[i + lag] as f64); a += p * q; b += p * p; c += q * q } a / (b * c).sqrt().max(1e-30) };
    let all: Vec<f64> = (60..960).map(at).collect();
    let best = all.iter().copied().fold(0.0, f64::max);
    // (The first match nearly as good as the best: not two swings at once.)
    let mut k = all.iter().position(|v| *v > 0.9 * best).unwrap();
    while k + 1 < all.len() && all[k + 1] > all[k] { k += 1 }
    SR as f64 / (60 + k) as f64
}

/// Power in an octave round `hz`, by a plain Fourier sum over its lines.
fn band(x: &[f32], lo: f64, hi: f64) -> f64 {
    let n = 4_096;
    let mut all = 0.0;
    for w in x.chunks_exact(n) { for k in (lo * n as f64 / SR as f64) as usize..(hi * n as f64 / SR as f64) as usize {
        let (mut c, mut s) = (0f64, 0f64);
        let t = 2.0 * std::f64::consts::PI * k as f64 / n as f64;
        for (i, v) in w.iter().enumerate() { let h = 0.5 - 0.5 * (2.0 * std::f64::consts::PI * i as f64 / n as f64).cos(); c += *v as f64 * h * (t * i as f64).cos(); s += *v as f64 * h * (t * i as f64).sin() }
        all += c * c + s * s;
    } }
    all
}

#[test]
fn pitch_goes_by_the_folds_length_and_tension() {
    // The string's law, with no breath under them: half the length, twice the
    // pitch; four times the tension, twice the pitch.
    let of = |um, t| Airway { source: Source::Folds(um), ..man() }.pitch(t, 0.0);
    assert!((of(8_000, 15_000.0) / of(16_000, 15_000.0) - 2.0).abs() < 1e-9 && (of(16_000, 60_000.0) / of(16_000, 15_000.0) - 2.0).abs() < 1e-9);
    // Speaking alike (60 dB), at one tension: men, women and children come out at
    // their own pitches (117 and 196 Hz on average for men and women reading aloud, the paper in
    // DESIGN.md; 260 to 300 for children).
    let mid: Vec<f64> = [man(), woman(), child()].iter().map(|a| { let mut v: Vec<i32> = said(*a, Intent::Tell, Manner::plain(60)).iter().map(|f| f.dhz).collect(); v.sort_unstable(); v[v.len() / 2] as f64 / 10.0 }).collect();
    eprintln!("speaking: {mid:?} Hz");
    assert!((100.0..150.0).contains(&mid[0]) && (170.0..240.0).contains(&mid[1]) && (230.0..330.0).contains(&mid[2]));
    // And it plays at the pitch it is told.
    for told in [90.0, 117.0, 196.0, 280.0, 440.0] {
        let p = pitch(&says(man(), held((told * 10.0) as i32, 0))[9_600..24_000]);
        assert!((p / told - 1.0).abs() < 0.03, "told {told:.0} Hz, played {p:.0}");
    }
}

/// What is meant can be heard in the tune alone.
#[test]
fn a_question_rises_a_statement_falls_and_a_call_is_no_siren() {
    for a in [man(), woman(), child()] {
        let tune = |i, how| -> Vec<f64> { said(a, i, how).iter().filter(|f| f.parts.iter().any(|v| *v > 0)).map(|f| f.dhz as f64 / 10.0).collect() };
        let at = |t: &[f64], from: f64, to: f64| { let (a, b) = ((from * t.len() as f64) as usize, (to * t.len() as f64) as usize); t[a..b].iter().sum::<f64>() / (b - a) as f64 };
        let semis = |x: f64, y: f64| 12.0 * (x / y).log2();
        let (ask, tell, blame) = (tune(Intent::Ask, Manner::plain(60)), tune(Intent::Tell, Manner::plain(60)), tune(Intent::Accuse, Manner { warmth: -600, stirred: 500, ..Manner::plain(68) }));
        let ends = |t: &[f64]| semis(at(t, 0.95, 1.0), at(t, 0.5, 0.8));
        let early = |t: &[f64]| semis(t[..t.len() * 6 / 10].iter().fold(0.0, |a: f64, b| a.max(*b)), at(t, 0.6, 1.0));
        eprintln!("ends: a question {:.1} semitones up, a statement {:.1}; blame peaks {:.1} over its end early, a statement {:.1}", ends(&ask), ends(&tell), early(&blame), early(&tell));
        assert!(ends(&ask) > 4.0 && ends(&tell) < -2.0 && early(&blame) > early(&tell) + 3.0);
        // A call never stands level: at no time does it stay within a semitone for a
        // third of a second.
        let call = tune(Intent::CallForHelp, Manner { stirred: 900, ..Manner::plain(80) });
        let loud = &call[call.len() / 4..];
        assert!(loud.windows(33).all(|w| semis(w.iter().fold(0.0, |a: f64, b| a.max(*b)), w.iter().fold(1e9, |a: f64, b| a.min(*b))) > 1.0), "a siren");
        assert!(semis(call.iter().fold(0.0, |a: f64, b| a.max(*b)), a.pitch(SPEAKING as f64, 0.0)) < 16.0);
    }
}

/// From a whisper to a shout there is no line: a dB more is always a little more, and
/// never a jump.
#[test]
fn whisper_talk_and_shout_slide_into_each_other() {
    for a in [man(), woman()] {
        // The middle of the voice: its pitch, how much of it is air, and how much over
        // 1 kHz stands over what is under it.
        let of = |db| {
            // (Of the same few syllables, so that only the loudness changes.)
            let f = said(a, Intent::Tell, Manner::plain(db));
            let n = f.len() as f64;
            let (mut high, mut low) = (0.0, 0.0);
            for f in &f { for p in 0..PARTS { let e = 10f64.powf(mumble::part_db(f.parts[p]) / 10.0); if f.parts[p] > 0 { if PART_HZ[p] > 1_000 { high += e } else { low += e } } } }
            (f.iter().map(|f| f.dhz as f64).sum::<f64>() / n / 10.0, f.iter().map(|f| f.air as f64).sum::<f64>() / n, 10.0 * (high / low).log10())
        };
        let all: Vec<(f64, f64, f64)> = (30..=90).map(of).collect();
        for w in all.windows(2) { assert!((w[1].0 / w[0].0 - 1.0).abs() < 0.12 && (w[1].1 - w[0].1).abs() < 130.0 && (w[1].2 - w[0].2).abs() < 4.0, "a jump: {w:?}") }
        let (whisper, talk, shout) = (all[5], all[30], all[52]);
        eprintln!("whisper {whisper:.1?}, talk {talk:.1?}, shout {shout:.1?} (Hz, ‰ air, dB)");
        assert!(whisper.1 > 950.0 && talk.1 < 100.0 && shout.0 > 1.5 * talk.0 && shout.2 > talk.2 + 8.0);
    }
    // A whisper has no pitch to be heard; talk has.
    let (w, t) = (says(man(), held(1_170, 1_000)), says(man(), held(1_170, 0)));
    let (w, t) = (matches(&w[9_600..24_000]), matches(&t[9_600..24_000]));
    eprintln!("matches itself a swing later: whispered {w:.2}, talked {t:.2}");
    assert!(w < 0.5 && t > 0.85);
}

/// Every meaning can be said by anyone in any manner, the same each time, and is as
/// long as its rhythm says.
#[test]
fn anything_can_be_said_anyhow() {
    for a in [man(), woman(), child(), Airway::of_person(500_000, false)] {
        for i in INTENTS {
            for how in [Manner::plain(20), Manner::plain(105), Manner { db: 60, breathless: 1_000, warmth: -1_000, mood: -1_000, stirred: -1_000 }, Manner { db: 85, breathless: 1_000, warmth: 1_000, mood: 1_000, stirred: 1_000 }] {
                let u = Utterance::new(1 << 40 | 3, Some(2), u64::MAX / 3, Meaning::of(i, Topic::Water), how);
                let f = mumble::say(&u, &a);
                assert_eq!(f.len() as u32, u.long_ms().div_ceil(10));
                assert_eq!(f, mumble::say(&u, &a));
                assert!(f.iter().all(|f| (400..=14_000).contains(&f.dhz) && (0..=1_000).contains(&f.air)), "{i:?} {how:?}");
            }
        }
    }
}

#[test]
fn a_shorter_tube_rings_higher() {
    // An even tube shut at one end rings at (2n − 1)·c/4L, evenly spaced by c/2L:
    // Fitch's formant dispersion.
    for a in [man(), woman(), child()] {
        let (r, l) = (a.rings(500, 1_000), a.tract_um as f64 * 1e-6);
        for (n, hz) in r.iter().enumerate() { let want = (2 * n + 1) as f64 * 350.0 / (4.0 * l); assert!((*hz as f64 / want - 1.0).abs() < 0.01, "{hz} against {want:.0}") }
    }
    // Two parts: "ah" has its first ring high, "ee" low and its second high.
    let (ah, ee) = (man().rings(500, 6_000), man().rings(600, 170));
    assert!(ah[0] > 650 && ee[0] < 350 && ee[1] > 1_700 && ah[1] < 1_600, "{ah:?} {ee:?}");
}

#[test]
fn it_plays_as_loud_as_it_is_told() {
    for (a, who) in [(man(), "man"), (woman(), "woman"), (child(), "child")] {
        for want in [35, 50, 60, 70, 82] {
            let f = said(a, Intent::Tell, Manner::plain(want));
            // (0.1 s in, as far as anything takes to get here, and to its last hundredth.)
            let long = f.len() * SR as usize / 100;
            let got = db(&says(a, f)[140..140 + long]);
            eprintln!("{who}: meant {want} dB, played {got:.1}");
            assert!((got - want as f64).abs() < 2.5, "{who} meant {want} dB, played {got:.1}");
        }
    }
    // Breath alone, wide open and hard.
    let a = man();
    let h = Hold { flow: 3_000, gap: 10_000, mouth: 250, nose: 80, back: 500, wide: 1_000, ..Hold::default() };
    let m = a.moment(&h);
    let told = 10.0 * (m.bands().iter().sum::<i64>() as f64 / 12.566).log10();
    let got = db(&play(a, vec![(0, h), (600_000, h)])[9_600..24_000]);
    eprintln!("breath: told {told:.1} dB, played {got:.1}");
    assert!((got - told).abs() < 2.5);
}

#[test]
fn louder_is_brighter() {
    let bright = |db| { let x = says(man(), said(man(), Intent::Tell, Manner::plain(db))); 10.0 * (band(&x, 2_000.0, 5_000.0) / band(&x, 80.0, 500.0)).log10() };
    let (talk, raised, shout) = (bright(60), bright(70), bright(82));
    eprintln!("over 2 kHz against under 500 Hz: {talk:.1} dB talked, {raised:.1} raised, {shout:.1} shouted");
    // (ANSI S3.5: a shout gains some 14 dB more there than below.)
    assert!(raised > talk + 1.0 && shout > raised + 3.0 && shout > talk + 8.0);
}

#[test]
fn a_quiet_breath_is_all_but_silent_and_a_hard_one_is_not() {
    let a = man();
    let level = |h: Vec<(u32, Hold)>| { let l = Line::new(Cause { who: 1, act: Act::Breathes, tick: 0 }, a, h); let n = l.long_us() / 10_000; 10.0 * ((0..n).map(|k| l.at(k * 10_000).bands().iter().sum::<i64>() as f64).sum::<f64>() / n as f64 / 12.566).max(1.0).log10() };
    // Half a litre in four seconds; two in a second and a half.
    let (rest, run) = (level(a.breath(500, 4_000_000, false)), level(a.breath(2_000, 1_500_000, true)));
    eprintln!("at 1 m: at rest {rest:.0} dB, after running {run:.0} dB");
    assert!(rest < 25.0 && run > rest + 25.0 && run < 70.0);
    // It moves the air it was asked to.
    let air = Line::new(Cause { who: 1, act: Act::Breathes, tick: 0 }, a, a.breath(500, 4_000_000, false)).air();
    assert!(air.iter().all(|v| (470..530).contains(v)), "{air:?}");
}

/// Hand-written acts, only to show that a throat can: a cough bursts out of a silence,
/// and a snore rattles but has no note.
#[test]
fn a_cough_a_sneeze_and_a_snore_can_be_played() {
    for (a, who) in [(man(), "man"), (child(), "child")] {
        let x = says(a, by_hand::cough(&a));
        let at = |x: &[f32], from: f64, to: f64| db(&x[(from * SR as f64) as usize..(to * SR as f64) as usize]);
        eprintln!("{who}'s cough: burst {:.0} dB, between {:.0} dB", at(&x, 0.0, 0.05), at(&x, 0.40, 0.48));
        assert!(at(&x, 0.0, 0.05) > at(&x, 0.40, 0.48) + 30.0);
        let x = says(a, by_hand::sneeze(&a));
        assert!(at(&x, 0.55, 0.65) > at(&x, 0.1, 0.3) + 15.0, "a sneeze is louder than the gasp before it");
        let x = says(a, by_hand::snore(&a));
        let m = matches(&x[(0.6 * SR as f64) as usize..(1.0 * SR as f64) as usize]);
        eprintln!("{who}'s snore matches itself {m:.2}");
        assert!(m < 0.6, "a snore with a note");
    }
}

/// The same mumble as in web/tests/sound-worklet-node.mjs, 18.
#[test]
fn the_page_plays_a_mumble_as_loud() {
    let f = Frame { dhz: 1_300, air: 100, air_hz: 5_000, rough: 0, parts: core::array::from_fn(|p| 130 - 2 * p as u8) };
    let told = 10.0 * (f.bands().iter().sum::<i64>() as f64 / 12.566).log10();
    let got = db(&says(man(), vec![f; 200])[SR as usize / 2..SR as usize * 3 / 2]);
    eprintln!("told {told:.2} dB, played {got:.2}");
    assert!((got - 60.0).abs() < 1.0 && (got - told).abs() < 1.0);
}

/// The same voice as in web/tests/sound-worklet-node.mjs, 17: the page's playback
/// is held to what this one gives.
#[test]
fn the_page_plays_a_voice_as_loud() {
    let m = Moment { flow: 150, dhz: 1_300, shut: 250, chop: 1_000, throat: 0, slit: 0, slit_hz: 300, rings: [700, 1_500, 2_700, 3_700] };
    let w = fv_core::world::World::new(48, 48, 48, 3, fv_core::units::celsius(15));
    let mut e = Event::new(Kind::Voice, 0, [24, 24, 24], m.bands().iter().sum(), 1);
    e.sung = Some(Box::new(Sung { who: 7, moments: [m; 6], said: None }));
    let (mut synth, mut out) = (Synth::new(SR), Vec::new());
    for _ in 0..40 { synth.tick(&hear_all(&w, [24, 4, 24], &[e.clone()], 8)); synth.render(&mut out, SR as usize / 20) }
    let got = db(&out[SR as usize..].chunks(2).map(|c| c[0] * 2f32.sqrt()).collect::<Vec<_>>());
    let told = 10.0 * (e.strength as f64 / 12.566 / 4.0).log10();
    eprintln!("told {told:.2} dB, played {got:.2}");
    assert!((got - 52.8).abs() < 1.0 && (got - told).abs() < 1.0);
}

//! What people mumble, each to its own WAV as heard from 1 m: `mumble DIR`.
//! Every intent by a man, a woman and a girl of six, and one sentence with each part of
//! its manner turned up and down.
use fv_body::body::Build;
use fv_sound::mumble;
use fv_sound::synth::Synth;
use fv_sound::voice::{by_hand, Airway, Line};
use fv_sound::{hear_all, Act, ByHand, Cause, Event, Kind};
use fv_speech::{Intent, Manner, Meaning, Topic, Utterance, INTENTS};

const SR: u32 = 48_000;

/// Heard a metre off in the air, with nothing round it.
fn play(l: &Line) -> Vec<f32> { heard(l, &fv_core::world::World::new(48, 48, 48, 3, fv_core::units::celsius(15)), [24, 24, 24], [24, 14, 24]) }
fn heard(l: &Line, w: &fv_core::world::World, at: [i32; 3], ear: [i32; 3]) -> Vec<f32> {
    let (mut synth, mut out) = (Synth::new(SR), Vec::new());
    synth.volume = 1.0;
    for t in 0..l.long_us().div_ceil(50_000) + 14 {
        let s = l.tick(t * 50_000);
        let mut e = Event::new(Kind::Voice, 0, at, s.bands().iter().sum(), 1);
        e.sung = Some(Box::new(s));
        synth.tick(&hear_all(w, ear, &[e], 8));
        synth.render(&mut out, SR as usize / 20);
    }
    out.chunks(2).map(|c| c[0] * 2f32.sqrt()).collect()
}

fn main() {
    let dir = std::env::args().nth(1).expect("where to");
    std::fs::create_dir_all(&dir).unwrap();
    let save = |name: String, x: &[f32]| {
        let rms = (x.iter().filter(|v| v.abs() > 1e-5).map(|v| (*v as f64).powi(2)).sum::<f64>() / x.len() as f64).sqrt();
        let top = x.iter().fold(1e-9f32, |a, v| a.max(v.abs()));
        println!("{name}: {:.2} s, {:.1} dB at 1 m, peak {:.1} dB", x.len() as f64 / SR as f64, 20.0 * (rms / 0.5 / 20e-6).log10(), 20.0 * (top as f64 / 0.5 / 20e-6).log10());
        // (Each brought to the same peak, to be listened to.)
        let mut b = Vec::new();
        for v in x { b.extend_from_slice(&((v / top * 24_000.0) as i16).to_le_bytes()) }
        let mut f = b"RIFF".to_vec();
        f.extend_from_slice(&(36 + b.len() as u32).to_le_bytes());
        f.extend_from_slice(b"WAVEfmt ");
        for v in [16u32, 1 | 1 << 16, SR, SR * 2, 2 | 16 << 16] { f.extend_from_slice(&v.to_le_bytes()) }
        f.extend_from_slice(b"data");
        f.extend_from_slice(&(b.len() as u32).to_le_bytes());
        f.extend_from_slice(&b);
        std::fs::write(format!("{dir}/{name}.wav"), f).unwrap();
    };
    let girl = Build::child(true, 6);
    let whose: [(&str, Airway); 3] = [("man", Airway::of_person(Build::MAN.height, true)), ("woman", Airway::of_person(Build::WOMAN.height, false)), ("girl", Airway::of_person(girl.height, false))];
    let said = |a: Airway, k: u64, intent, how| { let u = Utterance::new(k, None, 100 + k, Meaning::of(intent, Topic::Nothing), how); Line::says(Cause { who: k, act: Act::Speaks, tick: 0 }, a, mumble::say(&u, &a)) };
    for (who, a) in whose {
        for (k, i) in INTENTS.into_iter().enumerate().filter(|(_, i)| *i != Intent::Signal) {
            let how = match i { Intent::CallForHelp => Manner { stirred: 900, ..Manner::plain(80) }, Intent::Threaten => Manner { warmth: -900, stirred: 700, ..Manner::plain(85) }, Intent::Accuse => Manner { warmth: -600, stirred: 500, ..Manner::plain(68) }, Intent::Thank => Manner { warmth: 800, mood: 300, ..Manner::plain(60) }, _ => Manner::plain(60) };
            save(format!("{who}-{i:?}").to_lowercase(), &play(&said(a, k as u64 + 1, i, how)));
        }
        for (name, how) in [
            ("35-whisper", Manner::plain(35)), ("45-hushed", Manner::plain(45)), ("50-low", Manner::plain(50)), ("60-talk", Manner::plain(60)), ("70-raised", Manner::plain(70)), ("82-shout", Manner::plain(82)),
            ("breathless", Manner { breathless: 1_000, ..Manner::plain(62) }), ("warm", Manner { warmth: 1_000, mood: 400, ..Manner::plain(60) }), ("cold", Manner { warmth: -1_000, stirred: 600, ..Manner::plain(64) }), ("low-mood", Manner { mood: -1_000, stirred: -500, ..Manner::plain(56) }), ("high-mood", Manner { mood: 1_000, ..Manner::plain(62) }), ("stirred", Manner { stirred: 1_000, ..Manner::plain(66) }),
        ] { save(format!("{who}-{name}"), &play(&said(a, 5, Intent::Tell, how))) }
        for (name, f) in [("cough", by_hand::cough(&a)), ("sneeze", by_hand::sneeze(&a)), ("snore", by_hand::snore(&a))] { save(format!("{who}-{name}"), &play(&Line::says(Cause { who: 1, act: Act::ByHand(ByHand::Cough), tick: 0 }, a, f))) }
    }
    // The same words where something answers them, or stands in the way.
    use fv_core::{cell::Cell, substance::*, world::World};
    let field = || { let mut w = World::new(420, 80, 80, 1, fv_core::units::celsius(15)); fill(&mut w, [0, 0, 0], [419, 79, 4], SOIL); w };
    fn fill(w: &mut World, a: [usize; 3], b: [usize; 3], of: u8) { let c = Cell::solid_of(of, 1000, 0, fv_core::units::celsius(15), &w.subs); for z in a[2]..=b[2] { for y in a[1]..=b[1] { for x in a[0]..=b[0] { w.set(x, y, z, c) } } } }
    let (mut room, mut hut, mut wall) = (field(), field(), field());
    for (w, of) in [(&mut room, BRICK), (&mut hut, WOOD)] { for (a, b) in [([20, 20, 5], [61, 21, 32]), ([20, 60, 5], [61, 61, 32]), ([20, 20, 5], [21, 61, 32]), ([60, 20, 5], [61, 61, 32]), ([20, 20, 31], [61, 61, 32])] { fill(w, a, b, of) } }
    fill(&mut wall, [50, 0, 5], [51, 79, 60], BRICK);
    let l = said(whose[1].1, 5, Intent::Tell, Manner::plain(62));
    for (name, w, ear) in [("open-2m", &field(), [58, 42, 20]), ("brick-room-2m", &room, [58, 42, 20]), ("wooden-hut-2m", &hut, [58, 42, 20]), ("behind-a-wall-2m", &wall, [58, 42, 20]), ("open-15m", &field(), [190, 42, 20]), ("open-35m", &field(), [390, 42, 20])] { save(format!("place-{name}"), &heard(&l, w, [38, 40, 20], ear)) }
}

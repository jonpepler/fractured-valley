//! How it plays, checked against how the real things were found to: a tree
//! hisses and doesn't rattle like beads, a fire's roar is low and steady, a
//! heavy stone lands with a thud.

use fv_core::substance::{LEAVES, STONE};
use fv_sound::event::How;
use fv_sound::fire::{flame, Pop};
use fv_sound::scenes::{drop_one, Drop};
use fv_sound::synth::Synth;
use fv_sound::{hear_all, Ears, Event, Kind};

const SR: u32 = 48_000;

/// Four seconds of one lasting sound heard from 2 m, left ear and right added.
fn play(e: &Event) -> Vec<f32> {
    let w = fv_core::world::World::new(48, 48, 48, 3, fv_core::units::celsius(15));
    let mut synth = Synth::new(SR);
    let mut out = Vec::new();
    for _ in 0..90 { synth.tick(&hear_all(&w, [24, 4, 24], std::slice::from_ref(e), 8)); synth.render(&mut out, SR as usize / 20) }
    out.chunks(2).skip(SR as usize / 2).map(|c| c[0] + c[1]).collect()
}

/// The power left above `hz`, by differences of a one-pole smoother run twice.
fn above(x: &[f32], hz: f32) -> f32 {
    let k = 1.0 - (-2.0 * std::f32::consts::PI * hz / SR as f32).exp();
    let (mut a, mut b, mut all) = (0.0, 0.0, 0.0);
    for v in x { a += (v - a) * k; let h = v - a; b += (h - b) * k; all += (h - b) * (h - b) }
    all / x.len() as f32
}

fn db(a: f32) -> f32 { 10.0 * a.max(1e-20).log10() }

/// A tree recorded in the wind has a kurtosis of about 3 to 4 (steady noise is
/// 3) and no tick 12 dB over the rest. Flaps like little bells gave 18 and 12
/// ticks a second: it sounded like beads poured on a floor.
#[test]
fn leaves_hiss_and_do_not_rattle_like_beads() {
    for u in [1_000, 2_000, 4_000] {
        let e = fv_sound::wind::rustle(LEAVES, 300_000_000, u, [24, 24, 24]).expect("rustles");
        let x = play(&e);
        let p = x.iter().map(|v| v * v).sum::<f32>() / x.len() as f32;
        let kurtosis = x.iter().map(|v| v.powi(4)).sum::<f32>() / x.len() as f32 / (p * p);
        assert!((2.5..5.0).contains(&kurtosis), "{u} mm/s: kurtosis {kurtosis:.1}");
        // A higher hiss than the wind itself: most of it is over 500 Hz.
        assert!(db(above(&x, 500.0)) > db(p) - 5.0);
    }
    // It brightens as it blows.
    let bright = |u| { let x = play(&fv_sound::wind::rustle(LEAVES, 300_000_000, u, [24, 24, 24]).unwrap()); db(above(&x, 4_000.0)) - db(above(&x, 200.0)) };
    assert!(bright(4_000) > bright(500) + 3.0);
}

/// Two real fires, a small one indoors and a bonfire: what is over 1 kHz
/// between the crackles is some 20 to 40 dB down, and the level hardly swings.
#[test]
fn a_roar_is_low_and_steady() {
    let mut e = Event::new(Kind::FireRoar, 5, [24, 24, 24], 1, 0);
    e.how = How::Flame(flame(100_000, 0, 100_000, 300_000));
    let x = play(&e);
    let p = x.iter().map(|v| v * v).sum::<f32>() / x.len() as f32;
    assert!(db(above(&x, 1_000.0)) < db(p) - 25.0, "{:.0} dB over 1 kHz", db(above(&x, 1_000.0)) - db(p));
    let quarter: Vec<f32> = x.chunks_exact(SR as usize / 4).map(|c| db(c.iter().map(|v| v * v).sum::<f32>() / c.len() as f32)).collect();
    let (lo, hi) = quarter.iter().fold((1e9f32, -1e9f32), |(a, b), v| (a.min(*v), b.max(*v)));
    assert!(hi - lo < 8.0, "swings {:.1} dB from quarter to quarter second", hi - lo);
}

/// The bigger the pocket, the lower it pops.
#[test]
fn big_pops_are_low() {
    let pop = |um| Pop { um, us: um * 63 / 100, at_us: 0, steam: 0 };
    assert_eq!((pop(1_000).hz(), pop(5_000).hz()), (6_000, 1_200));
    assert!(pop(5_000).energy() > 100 * pop(1_000).energy());
}

/// Twenty kilos of stone: on soil the ground's thud is all there is, and low;
/// on rock the stone's own ringing is far under the knock.
#[test]
fn a_heavy_stone_thuds() {
    let land = |on_stone| {
        let (mut sim, _) = drop_one(Drop { substance: STONE, size: [2, 2, 2], fill: 1000, moisture: 0, height: 13, on_stone, on_grass: false });
        let mut ears = Ears::new();
        (0..40).find_map(|_| { sim.step(); ears.sense(&sim).into_iter().find_map(|e| e.strike.filter(|s| s.speed_mm_s > 3_000)) }).expect("lands")
    };
    let (soil, rock) = (land(false), land(true));
    assert!(soil.thump.pj > 20 * soil.click.pj && soil.partials.is_empty());
    let hz = 500_000 / soil.thump.us;
    assert!((25..110).contains(&hz), "a thud at {hz} Hz");
    let ring: i64 = rock.partials.iter().map(|p| p.pj).sum();
    assert!(ring * 50 < rock.click.pj, "it rings like a bell");
    assert!(1_000_000 / rock.click.us < 1_600);
}

/// Wings are heard twice a beat, and as loud in all as they are said to be.
#[test]
fn wings_swell_with_each_sweep() {
    let e = fv_sound::wind::wing(fv_sound::wind::Beat { mhz: 22_000, mm_s: 9_000, chord_mm: 48 }, 240, [24, 24, 24]).expect("wings");
    let x = play(&e);
    let all: f32 = x.iter().map(|v| v * v).sum();
    let round = |hz: f32| { let (mut c, mut s) = (0.0f32, 0.0f32); for (i, v) in x.iter().enumerate() { let w = 2.0 * std::f32::consts::PI * hz * (i as f32 / SR as f32); c += v * v * w.cos(); s += v * v * w.sin() } 2.0 * (c * c + s * s).sqrt() / all };
    eprintln!("swelling 44 times a second {:.2}, 31 times {:.2}", round(44.0), round(31.0));
    assert!(round(44.0) > 1.0 && round(31.0) < 0.3);
}

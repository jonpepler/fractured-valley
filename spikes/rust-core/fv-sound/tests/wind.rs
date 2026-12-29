//! Wind is heard where it meets something, as hard as it blows there.

use fv_core::substance::{GRASS, LEAVES};
use fv_sound::event::How;
use fv_sound::wind::{hum, rumble, rustle};
use fv_sound::{scenes, Ears, Kind};

fn db(v: i64) -> f64 { 10.0 * (v.max(1) as f64).log10() }

/// Stems shed eddies at 0.2 × speed / width: a 3 mm blade at 6 m/s sings at
/// 400 Hz, at 3 m/s an octave lower and 64 times (18 dB) weaker.
#[test]
fn the_hum_is_strouhals() {
    let at = |u| { let e = hum(GRASS, 100_000_000, u, [0; 3]).expect("hums"); let How::Hum(hz) = e.how else { panic!() }; (hz, e.strength) };
    let ((f6, p6), (f3, p3)) = (at(6_000), at(3_000));
    assert_eq!((f6, f3), (400, 200));
    assert!((db(p6) - db(p3) - 18.06).abs() < 0.3, "{:.1} dB", db(p6) - db(p3));
}

/// Below the wind that brings leaves together each time they swing, fewer
/// touch and more softly; in a breeze nothing else is worth hearing.
#[test]
fn a_breeze_is_soft_touches_and_no_roar() {
    let soft = rustle(LEAVES, 300_000_000, 1_500, [0; 3]).expect("rustles");
    let windy = rustle(LEAVES, 300_000_000, 4_000, [0; 3]).expect("rustles");
    let How::Stir(s) = soft.how else { panic!() };
    assert!(s.touches < s.leaves, "in a breeze a leaf touches another less than once a second");
    let d = db(windy.strength) - db(soft.strength);
    assert!((15.0..30.0).contains(&d), "{d:.1} dB from 1.5 to 4 m/s");
    // At the ears: a breeze's rumble can hardly be made out, a gale's can.
    assert!(db(rumble(1_500).map_or(0, |e| e.strength)) < 15.0);
    let gust = db(rumble(1_800).map_or(0, |e| e.strength));
    assert!(gust < db(soft.strength * 7958 / 400_000), "{gust:.0} dB in a breeze's gust");
    assert!(db(rumble(10_000).expect("moves").strength) > 65.0);
}

/// The engine's gusts jump every two seconds; what is heard swells, reaches
/// the windward side first, and goes by the air at the plants, not the box's.
#[test]
fn gusts_swell_and_cross_the_meadow() {
    let (mut sim, _) = scenes::breeze(1_500, false);
    let mut ears = Ears::new();
    let mut near = Vec::new();
    let mut far = Vec::new();
    let mut raw = Vec::new();
    for t in 0..260 {
        sim.step();
        let ev = ears.sense(&sim);
        raw.push(sim.flow.wind[0]);
        if t < 30 { continue }
        let air = |half: i32| ev.iter().filter(|e| e.kind == Kind::WindVeg && e.at[0] / 32 == half).filter_map(|e| if let How::Stir(s) = &e.how { Some(s.air_mm_s) } else { None }).max().unwrap_or(0);
        near.push(air(0));
        far.push(air(1));
    }
    let jump = |v: &[i64]| v.windows(2).map(|w| (w[1] - w[0]).abs() * 1000 / w[0].max(1)).max().unwrap_or(0);
    assert!(jump(&raw) > 200, "the engine's wind steps");
    assert!(jump(&near) < 60 && jump(&far) < 60, "heard steps of {} and {} ‰", jump(&near), jump(&far));
    assert!(near.iter().max() < raw.iter().max(), "grass is slower air than the box's wind");
    // The strongest agreement is with the near side some ticks earlier: 3.2 m
    // at 1.5 m/s is 43 ticks.
    let alike = |lag: usize| -> f64 {
        let (a, b): (Vec<f64>, Vec<f64>) = (lag..far.len()).map(|i| (near[i - lag] as f64, far[i] as f64)).unzip();
        let mean = |v: &[f64]| v.iter().sum::<f64>() / v.len() as f64;
        let (ma, mb) = (mean(&a), mean(&b));
        let (mut ab, mut aa, mut bb) = (0.0, 0.0, 0.0);
        for (x, y) in a.iter().zip(&b) { ab += (x - ma) * (y - mb); aa += (x - ma) * (x - ma); bb += (y - mb) * (y - mb) }
        ab / (aa * bb).sqrt()
    };
    let best = (0..90).max_by(|&a, &b| alike(a).total_cmp(&alike(b))).expect("lags");
    assert!((25..65).contains(&best), "crosses in {best} ticks");
}

/// Air is pushed as much one way as the other: nothing heard may add up to
/// a steady pressure.
#[test]
fn a_rustle_has_no_steady_push() {
    let subs_world = fv_core::world::World::new(24, 24, 16, 3, fv_core::units::celsius(15));
    let e = rustle(LEAVES, 300_000_000, 4_000, [12, 12, 8]).expect("rustles");
    let mut synth = fv_sound::synth::Synth::new(48_000);
    let mut out = Vec::new();
    for _ in 0..100 {
        synth.tick(&fv_sound::hear_all(&subs_world, [12, 4, 8], std::slice::from_ref(&e), 8));
        synth.render(&mut out, 2_400);
    }
    let n = out.len() as f32;
    let (mean, rms) = (out.iter().sum::<f32>() / n, (out.iter().map(|v| v * v).sum::<f32>() / n).sqrt());
    assert!(rms > 1e-4 && mean.abs() < 0.03 * rms, "mean {mean}, rms {rms}");
}

/// Listening to the wind changes nothing, and every run hears the same.
#[test]
fn the_wind_is_only_listened_to() {
    let run = |listen: bool| {
        let (mut sim, _) = scenes::meadow(24, 24);
        sim.flow.wind_mean = [4_000, 0];
        let mut ears = Ears::new();
        let mut heard = Vec::new();
        for _ in 0..90 { sim.step(); if listen { heard.push(ears.sense(&sim)) } }
        (sim.hash(), heard)
    };
    let (deaf, a, b) = (run(false), run(true), run(true));
    assert_eq!(deaf.0, a.0);
    assert_eq!(a, b);
}

/// Fires, wind and rain sound the same, and leave the same world, on one
/// thread and on four (`--features parallel`).
#[cfg(feature = "parallel")]
#[test]
fn fire_wind_and_rain_are_identical_on_1_and_4_threads() {
    let on = |threads: usize| {
        fv_core::world::THREADS.store(threads, std::sync::atomic::Ordering::Relaxed);
        let mut all = Vec::new();
        for mut sim in [scenes::fire("kindling").0, scenes::fire("damp").0, scenes::breeze(4_000, true).0, scenes::shower("leaves", 20, 60).0] {
            Ears::listen(&mut sim);
            let mut ears = Ears::new();
            for _ in 0..60 { sim.step(); all.push((sim.hash(), ears.sense(&sim))) }
        }
        fv_core::world::THREADS.store(0, std::sync::atomic::Ordering::Relaxed);
        all
    };
    let (one, four) = (on(1), on(4));
    assert!(one.iter().flat_map(|t| &t.1).any(|e| e.kind == Kind::Water));
    assert!(one == four, "events or worlds differ between 1 and 4 threads");
}

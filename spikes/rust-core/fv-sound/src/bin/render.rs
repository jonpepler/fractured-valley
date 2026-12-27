//! Renders a scene to a WAV file, offline: the simulation runs, the ears
//! read events off it, one listener hears them, and the synthesiser plays
//! what reached the ears. 32 kHz, stereo, 16-bit.
//!
//!   cargo run --release -p fv-sound --bin render -- campfire out/campfire.wav
//!   cargo run --release -p fv-sound --bin render -- wind|drops|rain OUT.wav
//!
//! What causes what you hear (one line per scene):
//! - campfire: cells lit by the torch burn; the roar follows each tick's
//!   flame heat release, the pops follow the lit cells; three windows of one
//!   continuous burn (lighting; the full fire; dying to embers), as the
//!   whole burn is longer than a listenable file.
//! - wind: the box's wind rises 0 → 9 m/s (the same input the sandbox's
//!   wind control sets); grass and the tree's leaves hiss as it rises,
//!   gusts and all, and the rumble at the ears rises with it.
//! - drops: four Put commands build blocks in mid-air; the structure pass
//!   finds nothing holds them, they fall as pieces, and each knock's energy
//!   is exactly the kinetic energy the engine booked away on landing —
//!   wood on soil, wood on stone, stone on soil, stone on stone.
//! - rain: water is poured onto the open ground a little each tick (the
//!   engine has no falling drops yet); the patter follows the mass that
//!   arrives in each brick, soil and stone alike, and swells as the rain
//!   ramps up.

use fv_core::sim::Sim;
use fv_sound::synth::Synth;
use fv_sound::{hear_all, scenes, wav, Ears};

const SR: u32 = 32_000;
const VOICES: usize = 24;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let (scene, out) = match args.as_slice() {
        [_, s, o] => (s.as_str(), o.as_str()),
        _ => { eprintln!("use: render campfire|wind|drops|rain OUT.wav"); std::process::exit(2) }
    };
    match scene {
        "campfire" => campfire(out),
        "wind" => wind(out),
        "drops" => simple(scenes::drops(32, 32), 400, out, |_, _| {}),
        "rain" => simple(scenes::rain(32, 24, 800, 700), 800, out, |_, _| {}),
        other => { eprintln!("no scene {other}"); std::process::exit(2) }
    }
}

/// Run `ticks`, drive the scene each tick, render every tick.
fn simple((sim, listener): (Sim, [i32; 3]), ticks: u64, out: &str, drive: impl FnMut(&mut Sim, u64)) {
    let buf = render(sim, listener, (0..ticks).map(|t| (t, true)), drive);
    write(out, &buf);
}

fn wind(out: &str) {
    // 0 → 9 m/s over 50 s, held a while: grass on one side, a leafy tree.
    let ticks = 1200;
    simple(scenes::meadow(32, 28), ticks, out, move |sim, t| {
        let u = 9_000 * (t as i64 * 5 / 4).min(ticks as i64) / ticks as i64;
        sim.flow.wind_mean = [u, u / 4];
    });
}

fn campfire(out: &str) {
    // Pass 1, no audio: when does the fire peak, and how far down does it
    // get within the cap? (A full burn-out takes hours of world time; the
    // last window is the fire at its lowest within the cap.)
    let (mut sim, _) = scenes::campfire(32, 28);
    Ears::listen(&mut sim);
    let cap = 24_000u64; // 20 sim-minutes
    let (mut peak, mut peak_at, mut embers_at) = (0i64, 0u64, 0u64);
    for t in 0..cap {
        sim.step();
        let f: i64 = sim.flames.as_deref().expect("listening").iter().sum();
        if f > peak { (peak, peak_at) = (f, t) }
        if embers_at == 0 && peak > 0 && t > peak_at + 400 && f < peak / 10 { embers_at = t; break }
    }
    let low = if embers_at == 0 { embers_at = cap - 1; "its lowest within 20 min" } else { "under a tenth of its peak" };
    eprintln!("campfire: peak {:.1} kW at tick {peak_at}; embers window at tick {embers_at} ({} s in, {low})", peak as f64 * 20.0 / 1e9, embers_at / 20);
    // Pass 2: render three windows of the same deterministic burn —
    // lighting (90 s), the fire in full (30 s around its peak), embers
    // (30 s) — a second of silence marking each cut.
    let w1 = (0u64, 1800u64);
    let w2s = (peak_at.saturating_sub(200)).max(w1.1 + 600);
    let w3s = embers_at.saturating_sub(300).max(w2s + 1200);
    let windows = [w1, (w2s, w2s + 600), (w3s, w3s + 600)];
    eprintln!("campfire windows (ticks): {windows:?}");
    let (sim, listener) = scenes::campfire(32, 28);
    let plan = (0..windows[2].1).map(move |t| (t, windows.iter().any(|w| t >= w.0 && t < w.1)));
    let buf = render(sim, listener, plan, |_, _| {});
    write(out, &buf);
}

/// The common loop: tick, sense, hear, synthesise. `plan` yields each tick
/// and whether its audio is kept (a gap in the plan adds a short silence).
fn render(mut sim: Sim, listener: [i32; 3], plan: impl Iterator<Item = (u64, bool)>, mut drive: impl FnMut(&mut Sim, u64)) -> Vec<f32> {
    let mut ears = Ears::new();
    Ears::listen(&mut sim);
    let mut synth = Synth::new(SR);
    let mut buf: Vec<f32> = Vec::new();
    let frames = synth.frames_per_tick();
    let mut was_kept = true;
    let t0 = std::time::Instant::now();
    let (mut ticks, mut sense_ns, mut hear_ns) = (0u64, 0u128, 0u128);
    for (t, keep) in plan {
        drive(&mut sim, t);
        sim.step();
        let s0 = std::time::Instant::now();
        let events = ears.sense(&sim);
        let s1 = std::time::Instant::now();
        let heard = hear_all(&sim.world, listener, &events, VOICES);
        sense_ns += s1.duration_since(s0).as_nanos();
        hear_ns += s1.elapsed().as_nanos();
        ticks += 1;
        if keep {
            if !was_kept { buf.extend(std::iter::repeat(0.0).take(SR as usize)) } // a second's gap marks the cut
            synth.tick(&heard);
            synth.render(&mut buf, frames);
        }
        was_kept = keep;
    }
    assert_eq!(sim.energy_gap(), 0, "the books must stay exact");
    assert_eq!(sim.mass_gap(), 0);
    assert!(sim.first_impossible().is_none());
    eprintln!(
        "{ticks} ticks in {:.1} s; event work {:.3} ms/tick (sense {:.3} + hear {:.3})",
        t0.elapsed().as_secs_f64(),
        (sense_ns + hear_ns) as f64 / ticks as f64 / 1e6,
        sense_ns as f64 / ticks as f64 / 1e6,
        hear_ns as f64 / ticks as f64 / 1e6,
    );
    buf
}

fn write(out: &str, buf: &[f32]) {
    wav::write(out, SR, 2, buf).expect("write WAV");
    let peak = buf.iter().fold(0.0f32, |a, &v| a.max(v.abs()));
    println!("{out}: {:.1} s, peak {:.3} ({:.0} dB SPL at full scale = 100)", buf.len() as f64 / 2.0 / SR as f64, peak, 100.0 + 20.0 * (peak.max(1e-6)).log10());
}

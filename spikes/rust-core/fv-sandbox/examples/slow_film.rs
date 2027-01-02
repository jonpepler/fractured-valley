//! Films of a world that runs slower or faster than ours, with the sound the
//! page would make of it: each tick's packet goes through the page's own worklet
//! (web/public/sound-worklet.js, in Node), when that tick would have been done.
//!
//!   cargo run --release -p fv-sandbox --example slow_film -- OUTDIR SCENE...
//!
//! Scenes: slow-and-fast grass-fire. Needs a graphics driver, ffmpeg and node.

#[allow(dead_code)]
mod film;

use film::{Film, SR};
use fv_core::cell::Cell;
use fv_core::rad::Sky;
use fv_core::sim::{Command, Scheduled, Sim};
use fv_core::substance::{GRASS, KINDLING, SOIL};
use fv_core::units::{celsius, joules};
use fv_core::world::World;
use fv_render::Camera;
use fv_sound::{scenes, Kind};
use fv_wasm::sound::Sound;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (out, which) = args.split_first().expect("OUTDIR SCENE...");
    for s in which {
        match s.as_str() {
            "slow-and-fast" => slow_and_fast(out),
            "grass-fire" => grass_fire(out),
            s => panic!("no scene {s}"),
        }
    }
}

/// What a tick left for a film: its packet's place in all of them, its pops.
struct Tick { from: usize, to: usize, pops: usize, kw: f64 }

/// A world with its ears, a tick at a time.
struct Run { sim: Sim, sound: Sound, packets: Vec<u8> }

impl Run {
    fn new(mut sim: Sim, ear: [i32; 3]) -> Run { fv_sound::Ears::listen(&mut sim); let sound = Sound::new(ear); Run { sim, sound, packets: Vec::new() } }
    fn step(&mut self) -> Tick {
        self.sim.step();
        self.sound.after_tick(&self.sim, None);
        let from = self.packets.len();
        self.packets.extend(self.sound.take());
        let kw = self.sim.flames.as_ref().map_or(0, |f| f.iter().sum::<i64>()) as f64 * 20.0 / 1e9;
        Tick { from, to: self.packets.len(), pops: self.sound.events.iter().filter(|e| e.kind == Kind::FireCrackle).count(), kw }
    }
}

/// Messages to the worklet, as the page's worker would send them.
#[derive(Default)]
struct Mail { all: Vec<String> }

impl Mail {
    fn reset(&mut self, at: f64) { self.all.push(format!("{{\"at\":{at},\"reset\":true}}")) }
    fn send(&mut self, at: f64, ticks: &[Tick], ms: f64, speed: f64) { self.all.push(format!("{{\"at\":{at},\"from\":{},\"to\":{},\"ticks\":{},\"ms\":{ms},\"speed\":{speed}}}", ticks[0].from, ticks[ticks.len() - 1].to, ticks.len())) }
    /// Plays them all.
    fn play(&self, out: &str, packets: &[u8], seconds: f64) -> Vec<f32> {
        let web = format!("{}/../web/scripts/play-sound.mjs", env!("CARGO_MANIFEST_DIR"));
        let [plan, bytes, wave] = ["plan.json", "packets.bin", "wave.f32"].map(|n| format!("{out}/{n}"));
        std::fs::write(&plan, format!("{{\"seconds\":{seconds},\"volume\":0.01,\"mail\":[{}]}}", self.all.join(","))).expect("plan");
        std::fs::write(&bytes, packets).expect("packets");
        assert!(std::process::Command::new("node").args([&web, &plan, &bytes, &wave]).status().expect("node").success());
        let v = std::fs::read(&wave).expect("wave").chunks_exact(4).map(|b| f32::from_le_bytes(b.try_into().unwrap())).collect();
        for f in [plan, bytes, wave] { let _ = std::fs::remove_file(f); }
        v
    }
}

/// The same few seconds of one campfire, four times over: at its own speed, at
/// 0.3 s and at 2 s a tick, and ten times as fast.
fn slow_and_fast(out: &str) {
    let mut f = Film::new(out, "slow-and-fast");
    let (sim, ear) = scenes::campfire(32, 28);
    let mut run = Run::new(sim, ear);
    let mut viewer = fv_core::view::Viewer::new();
    f.r.set_sky(&run.sim.sky);
    f.r.exposure.fixed = Some(200.0);
    // A minute and a quarter after it was lit.
    for _ in 0..1_480 { run.step(); viewer.view_sim(&run.sim); }
    // (Some ticks at its own speed first, unheard, so that each part starts
    // in the middle of things.)
    const LEAD: usize = 20;
    const LONG: usize = 1_000;
    let (mut ticks, mut pictures) = (Vec::new(), Vec::new());
    for k in 0..LEAD + LONG {
        ticks.push(run.step());
        let view = viewer.view_sim(&run.sim);
        if k + 1 >= LEAD && (k < LEAD + 125 || (k + 1 - LEAD) % 10 == 0) { pictures.push((k, f.r.render(&view, &Camera { centre: [15, 15, 8], scale: 11 }))) }
    }
    assert_eq!((run.sim.energy_gap(), run.sim.mass_gap(), run.sim.first_impossible()), (0, 0, None));
    let shown = |k: usize| &pictures[pictures.partition_point(|p| p.0 <= k).max(1) - 1].1;
    f.note("The same ticks of one fire each time, from a minute and a quarter after it was lit.");
    f.note("The sound is made by the page's own code. The speeds are set by hand.");
    let mut sounds: Vec<f32> = Vec::new();
    for (title, ms, n, batch, what) in [
        ("A campfire at its own speed: 50 ms a tick", 50.0, 120usize, 1usize, "Single pops, and a roar under them."),
        ("The same fire, 6 times too slow: 0.3 s a tick", 300.0, 22, 1, "Each pop is as short and as high as before. They come 6 times as seldom."),
        ("The same fire, 40 times too slow: 2 s a tick", 2_000.0, 4, 1, "The roar goes on between ticks. Each pop waits for its place in its tick."),
        ("The same fire, 10 times as fast: 5 ms a tick", 5.0, 1_000, 10, "Single pops would run into a noise, so they are left out. The roar goes by the flames."),
    ] {
        f.title(title);
        f.say(3, what);
        // Each part by itself, its lead cut off.
        let lead = LEAD as f64 * 0.05;
        let mut mail = Mail::default();
        mail.reset(0.0);
        for k in 0..LEAD { mail.send((k + 1) as f64 * 0.05, &ticks[k..k + 1], 50.0, 1.0) }
        for k in (0..n).step_by(batch) { mail.send(lead + (k + batch) as f64 * ms / 1000.0, &ticks[LEAD + k..LEAD + k + batch], ms * batch as f64, if ms < 50.0 { 10.0 } else { 1.0 }) }
        let seconds = n as f64 * ms / 1000.0;
        let all = mail.play(out, &run.packets, lead + seconds);
        let cut = (lead * SR as f64) as usize * 2;
        sounds.extend(&all[cut..cut + (seconds * SR as f64) as usize * 2]);
        for frame in 0..(seconds * 20.0) as usize {
            let done = ((frame as f64 * 50.0 + 0.001) / ms) as usize;
            let k = LEAD - 1 + done;
            f.say(0, format!("{done} of {n} ticks done, {:.1} s of the fire's time", done as f64 * 0.05));
            f.say(1, format!("Pops in them: {}", ticks[LEAD..LEAD + done].iter().map(|t| t.pops).sum::<usize>()));
            f.say(2, format!("Its flames give {:.1} kW", ticks[k].kw));
            f.picture(shown(k));
        }
    }
    f.sound(sounds);
    f.end(true);
}

/// A fire spreading over dry grass with sticks in it, while a tick takes longer and
/// longer, and then less again.
fn grass_fire(out: &str) {
    let mut f = Film::new(out, "grass-fire");
    let n = 40usize;
    let mut w = World::new(n, n, 32, 5, celsius(20));
    let subs = w.subs.clone();
    let t = celsius(20);
    for z in 0..5 { for y in 0..n { for x in 0..n { w.set(x, y, z, if z < 4 { Cell::solid_of(SOIL, 1000, 100, t, &subs) } else if (7 * x + 11 * y) % 37 == 0 { Cell::solid_of(KINDLING, 1000, 80, t, &subs) } else { Cell::solid_of(GRASS, 1000, 60, t, &subs) }) } } }
    let mut sim = Sim::new(w, Sky::afternoon());
    sim.flow.wind_mean = [2_000, 0];
    for tick in 0..60 { for k in 0..3 { sim.schedule(Scheduled { tick, peer: 0, seq: k, command: Command::Heat { x: 6, y: (n / 2 - 1) as u16 + k as u16, z: 4, energy: joules(500) } }) } }
    let mut run = Run::new(sim, [n as i32 / 2, -10, 20]);
    let mut viewer = fv_core::view::Viewer::new();
    f.r.set_sky(&run.sim.sky);
    f.r.exposure.fixed = Some(200.0);
    const LEAD: usize = 20;
    let mut ticks: Vec<Tick> = Vec::new();
    for _ in 0..110 { run.step(); viewer.view_sim(&run.sim); }
    // How long each tick takes, ms: made up, as said in the film.
    let up: Vec<f64> = (1..9).map(|k| (50.0 * 2f64.powf(k as f64 * 0.575)).round()).collect();
    let took: Vec<f64> = core::iter::repeat_n(50.0, 90).chain(up.iter().copied()).chain([1_200.0; 5]).chain(up.iter().rev().copied()).chain(core::iter::repeat_n(50.0, 100)).collect();
    let mut mail = Mail::default();
    f.title("A fire grows in dry grass with sticks in it");
    f.note("How long each tick takes is set by hand here, to show the change.");
    f.note("The sound is made by the page's own code.");
    let lead = LEAD as f64 * 0.05;
    let mut px = Vec::new();
    for k in 0..LEAD { ticks.push(run.step()); mail.send((k + 1) as f64 * 0.05, &ticks[k..k + 1], 50.0, 1.0); viewer.view_sim(&run.sim); }
    let cam = Camera { centre: [n as i32 / 2, n as i32 / 2, 8], scale: 8 };
    px.push(f.r.render(&viewer.view_sim(&run.sim), &cam));
    let (mut at, mut done) = (0.0, vec![0.0]);
    for ms in &took {
        ticks.push(run.step());
        at += ms / 1000.0;
        done.push(at);
        mail.send(lead + at, &ticks[ticks.len() - 1..], *ms, 1.0);
        px.push(f.r.render(&viewer.view_sim(&run.sim), &cam));
    }
    assert_eq!((run.sim.energy_gap(), run.sim.mass_gap(), run.sim.first_impossible()), (0, 0, None));
    let mut pops = 0;
    let mut last = 0;
    for frame in 0..(at * 20.0) as usize {
        let now = frame as f64 / 20.0 + 1e-6;
        let k = done.partition_point(|d| *d <= now) - 1;
        while last < k { last += 1; pops += ticks[LEAD - 1 + last].pops }
        let ms = took[k.min(took.len() - 1)];
        f.say(0, format!("This tick takes {:.2} s: the world runs at {}", ms / 1000.0, if ms <= 50.0 { "its own speed".into() } else { format!("1/{:.0} of its speed", ms / 50.0) }));
        f.say(1, format!("Its flames give {:.0} kW", ticks[LEAD - 1 + k].kw));
        f.say(2, format!("Pops so far: {pops}, in {:.1} s of the fire's time", k as f64 * 0.05));
        f.picture(&px[k]);
    }
    let all = mail.play(out, &run.packets, lead + at);
    f.sound(all[(lead * SR as f64) as usize * 2..].to_vec());
    f.end(true);
}

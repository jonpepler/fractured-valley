//! Films of the simulation with the sound the same run made: one picture a
//! tick (20 a second, real time), what is happening written on it in
//! numbers, and the sound synthesised from that run's own events.
//!
//!   VK_ICD_FILENAMES=/usr/share/vulkan/icd.d/lvp_icd.json \
//!     cargo run --release -p fv-render --example sound_film -- OUT_DIR SCENE...
//!
//! Needs ffmpeg. Also writes each film's sound (OUT_DIR/SCENE.wav) and its
//! events (OUT_DIR/SCENE.tsv), for measuring.

use fv_core::sim::Sim;
use fv_core::substance::*;
use fv_core::view::Viewer;
use fv_render::{Camera, Renderer};
use fv_sound::scenes::{breeze, drop_one, fire, shower, Drop};
use fv_sound::synth::Synth;
use fv_sound::event::How;
use fv_sound::{hear_all, wav, Ears, Event, Kind};
use std::io::Write;
use std::process::{Command, Stdio};

const SR: u32 = 48_000;
const W: u32 = 640;
const H: u32 = 400;
const BAND: u32 = 140;
/// A shot marked to be turned up is brought this near the film's loudest, dB.
const LIFT_DB: f32 = 6.0;
/// Where a lasting sound (a roar, a breeze) should sit in a film, and how far
/// its loudest instants may be held down to get it there.
const BED: f32 = 0.02;
const HOLD_DB: f32 = 40.0;

/// One unbroken run within a film.
struct Shot {
    title: String,
    sim: Sim,
    ears: [i32; 3],
    ticks: u64,
    /// Ticks run before filming starts (the fire catching).
    before: u64,
    /// The first picture held this many frames, in silence.
    hold: u64,
    centre: [i32; 3],
    scale: u32,
    /// Fixed exposure, W/m² (bare rock in the sun would burn out).
    exposure: Option<f32>,
    drive: Box<dyn FnMut(&mut Sim, u64)>,
    /// A lasting sound, not one blow: see [`BED`].
    lasts: bool,
    /// Turned up to be heard, and says so.
    lift: bool,
}

/// What a tick's events say, in words: one line each for what just happened,
/// and one for what is going on (kept until it changes).
fn words(ev: &[Event]) -> Vec<String> {
    let name = |s: u8| ["", "stone", "soil", "grass", "leaves", "wood", "brick", "mortar", "iron", "ore", "kindling", "moss"].get(s as usize).copied().unwrap_or("?");
    ev.iter().flat_map(|e| {
        let rest = e.strike.as_ref().filter(|s| s.speed_mm_s >= 500).map(|s| {
            let db = |h: &fv_sound::strike::Hit| 10.0 * (h.energy().max(1) as f64 / s.first().max(1) as f64).log10();
            if s.later.is_empty() { return "Then it lies still: one blow.".to_string() }
            let n = s.later.len();
            format!("Then {n} more blow{} worked out as it rattles: {}{}", if n == 1 { "" } else { "s" }, s.later.iter().take(5).map(|h| format!("{} ms {:+.0} dB", h.after_us / 1000, db(h))).collect::<Vec<_>>().join(", "), if n > 5 { "..." } else { "" })
        });
        [one(e, &name), rest]
    }).flatten().collect()
}

/// What one event says, if it is worth saying.
fn one(e: &Event, name: &dyn Fn(u8) -> &'static str) -> Option<String> {
        if let How::Pop(p) = &e.how {
            if p.um < 700 { return None }
            let from = if p.steam >= 100 { format!("wood gas, {} % steam", p.steam / 10) } else { "wood gas".into() };
            return Some(format!("Pop: a {:.1} mm pocket of {from} bursts out of {}, over {:.1} ms", p.um as f64 / 1000.0, name(e.material), p.us as f64 / 1000.0))
        }
        let s = e.strike.as_ref()?;
        if e.kind != Kind::Impact || s.speed_mm_s < 500 { return None }
        let kg = s.mass_g as f64 / 1000.0;
        // Whichever is loudest: the piece ringing, its stop, or the ground.
        let ring: i64 = s.partials.iter().map(|p| p.pj).sum();
        let what = if ring >= s.click.pj.max(s.thump.pj) { format!("rings from {} Hz, loudest at {}", s.lowest(), s.pitch()) }
            else if s.click.pj > s.thump.pj { format!("a knock near {} Hz", 1_000_000 / s.click.us.max(1)) }
            else { format!("a thud near {} Hz", 500_000 / s.thump.us.max(1)) };
        Some(format!("{}, {} kg, hit {} at {:.1} m/s: {:.1} ms touch, {what}", name(e.material2), if kg < 1.0 { format!("{kg:.2}") } else { format!("{kg:.1}") }, name(e.material), s.speed_mm_s as f64 / 1000.0, s.contact_us as f64 / 1000.0))
}

/// What goes on for longer than an instant, as of now.
fn state(sim: &Sim, ev: &[Event], ears: [i32; 3], pops: usize) -> Option<String> {
    let db = |k: Kind| 10.0 * (hear_all(&sim.world, ears, ev, 24).iter().filter(|h| h.kind == k).map(|h| h.total()).sum::<i64>().max(1) as f64).log10();
    let stirs: Vec<_> = ev.iter().filter_map(|e| if let How::Stir(s) = &e.how { Some(s) } else { None }).collect();
    if !stirs.is_empty() {
        let (lo, hi) = (stirs.iter().map(|s| s.air_mm_s).min()?, stirs.iter().map(|s| s.air_mm_s).max()?);
        return Some(format!("Air in the leaves {:.1}-{:.1} m/s, {} touches/s: rustle {:.0} dB, ear rumble {:.0} dB", lo as f64 / 1000.0, hi as f64 / 1000.0, stirs.iter().map(|s| s.touches).sum::<i64>(), db(Kind::WindVeg), db(Kind::WindOpen)))
    }
    let rain: Vec<_> = ev.iter().filter_map(|e| if let How::Drops(d) = &e.how { Some((d, e.material)) } else { None }).collect();
    if let Some((d, on)) = rain.first() {
        let on = match *on { NONE => "open water", SOIL => "soil", LEAVES => "leaves", _ => "stone" };
        return Some(format!("{} drops a second, about {:.1} mm, landing on {on}: {:.0} dB here", rain.iter().map(|r| r.0.touches).sum::<i64>(), d.um as f64 / 1000.0, db(Kind::Water)))
    }
    let f = ev.iter().filter_map(|e| if let How::Flame(f) = &e.how { Some(f) } else { None }).max_by_key(|f| f.watts)?;
    let kw = ev.iter().map(|e| if let How::Flame(f) = &e.how { f.watts } else { 0 }).sum::<i64>() as f64 / 1000.0;
    let i: i64 = hear_all(&sim.world, ears, ev, 24).iter().filter(|h| h.kind == Kind::FireRoar).map(|h| h.total()).sum();
    Some(format!("{kw:.1} kW of flame, {:.1} m across, puffs {:.1}/s, roar {:.0} dB here; {pops} pops so far", f.across_mm as f64 / 1000.0, f.puff_mhz as f64 / 1000.0, 10.0 * (i.max(1) as f64).log10()))
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (out, scenes) = args.split_first().expect("OUT_DIR SCENE...");
    std::fs::create_dir_all(out).expect("out dir");
    for s in scenes { film(out, s, shots(s)) }
}

const GROUNDS: [&str; 3] = ["grass", "soil", "rock"];
/// The same drop, onto "grass", "soil" or "rock".
fn on(d: Drop, ground: &str) -> Drop { Drop { on_stone: ground == "rock", on_grass: ground == "grass", ..d } }

fn drop_shot(title: &str, d: Drop) -> Shot {
    let (sim, ears) = drop_one(d);
    Shot { title: title.into(), sim, ears, ticks: 44, before: 0, hold: 12, centre: [16, 16, 10], scale: 5, exposure: Some(200.0), drive: Box::new(|_, _| {}), lasts: false, lift: false }
}

fn fire_shot(title: &str, which: &str, before: u64) -> Shot {
    let (sim, ears) = fire(which);
    Shot { title: title.into(), sim, ears, ticks: 300, before, hold: 0, centre: [12, 12, 8], scale: 7, exposure: None, drive: Box::new(|_, _| {}), lasts: true, lift: false }
}

fn wind_shot(title: &str, mm_s: i64, tree: bool) -> Shot {
    let (sim, ears) = breeze(mm_s, tree);
    Shot { title: title.into(), sim, ears, ticks: 360, before: 100, hold: 0, centre: [32, 32, if tree { 20 } else { 8 }], scale: 4, exposure: Some(200.0), drive: Box::new(|_, _| {}), lasts: true, lift: false }
}

fn shots(scene: &str) -> Vec<Shot> {
    let log = Drop { substance: WOOD, size: [10, 1, 1], fill: 1000, moisture: 120, height: 8, on_stone: true, on_grass: false };
    let stone = Drop { substance: STONE, size: [2, 2, 2], fill: 1000, moisture: 0, height: 1, on_stone: true, on_grass: false };
    match scene {
        "knock-size-grass" | "knock-size-soil" | "knock-size-rock" => {
            let d = on(log, &scene["knock-size-".len()..]);
            let g = &scene["knock-size-".len()..];
            [(format!("A 10 cm stick, 4 cm thick, falls 0.8 m on {g}"), Drop { size: [1, 1, 1], fill: 150, ..d }),
             (format!("A 1 m log, 10 cm thick, the same fall on {g}"), d),
             (format!("A 2 m log, 10 cm thick, the same fall on {g}"), Drop { size: [20, 1, 1], ..d })].into_iter().map(|(t, d)| drop_shot(&t, d)).collect()
        }
        // The same fall on three grounds; the stick then again, played louder.
        "knock-log-grounds" => GROUNDS.iter().map(|g| drop_shot(&format!("A 1 m log, 5.6 kg, falls 0.8 m on {g}"), on(log, g))).collect(),
        "knock-stick-grounds" => [false, true].iter().flat_map(|&lift| GROUNDS.iter().map(move |g| (g, lift))).map(|(g, lift)| {
            let d = on(Drop { size: [1, 1, 1], fill: 150, ..log }, g);
            Shot { lift, ..drop_shot(&if lift { format!("The same stick on {g}, played louder") } else { format!("A 10 cm stick, 84 g, falls 0.8 m on {g}") }, d) }
        }).collect(),
        "knock-jar-weight" => GROUNDS.iter().map(|g| drop_shot(&format!("A 1.5 kg lump of stone falls 1 m on {g}"), on(Drop { size: [1, 1, 1], fill: 566, height: 10, ..stone }, g))).collect(),
        "knock-flat-end" => vec![drop_shot("A 1 m log dropped flat on rock", log), drop_shot("The same log dropped on its end", Drop { size: [1, 1, 10], ..log })],
        "knock-speed-soil" | "knock-speed-rock" => {
            let on_stone = scene == "knock-speed-rock";
            let g = if on_stone { "bare rock" } else { "soil" };
            [(1, "0.1 m"), (2, "0.2 m"), (13, "1.3 m")].map(|(height, t)| drop_shot(&format!("A 21 kg stone dropped {t} on {g}"), Drop { height, on_stone, ..stone })).into()
        }
        "fire-kindling" => vec![fire_shot("Dry kindling, 8 % water, half a minute after lighting", "kindling", 460)],
        "fire-damp-log" => vec![fire_shot("A green log, half water, hot through on a kindling fire", "damp", 1_960)],
        "fire-embers" => vec![fire_shot("Embers: the same wood burnt down to charcoal", "embers", 100)],
        "wind-breeze-grass" => vec![wind_shot("A 1.5 m/s breeze over grass", 1_500, false)],
        "wind-breeze-tree" => vec![wind_shot("The same 1.5 m/s breeze, under a tree in leaf", 1_500, true)],
        "wind-4ms" => vec![wind_shot("A 4 m/s wind, grass and a tree in leaf", 4_000, true)],
        "wind-10ms" => vec![wind_shot("A 10 m/s wind, grass and a tree in leaf", 10_000, true)],
        "rain-pond-soil-leaves" => [("pond", "20 mm/h of rain on a pond"), ("soil", "The same rain on bare soil"), ("leaves", "The same rain on leaves")].map(|(on, title)| {
            let (sim, ears) = shower(on, 20, 200);
            Shot { title: title.into(), sim, ears, ticks: 140, before: 40, hold: 0, centre: [16, 16, 7], scale: 6, exposure: Some(200.0), drive: Box::new(|_, _| {}), lasts: true, lift: false }
        }).into(),
        other => panic!("no scene {other}"),
    }
}

fn stamp(s: f64) -> String { format!("{}:{:02}:{:05.2}", (s / 3600.0) as u32, (s / 60.0) as u32 % 60, s % 60.0) }

fn film(out: &str, name: &str, shots: Vec<Shot>) {
    let mut r = Renderer::new_headless(W, H).expect("a graphics driver");
    let silent = format!("{out}/{name}.silent.mp4");
    let mut video = Command::new("ffmpeg").args(["-y", "-loglevel", "error", "-f", "rawvideo", "-pix_fmt", "rgba", "-s", &format!("{W}x{H}"), "-r", "20", "-i", "-", "-c:v", "libx264", "-qp", "12", "-preset", "ultrafast", &silent]).stdin(Stdio::piped()).spawn().expect("ffmpeg");
    let mut pipe = video.stdin.take().expect("pipe");
    let mut sound: Vec<f32> = Vec::new();
    let mut ass = format!("[Script Info]\nPlayResX: {W}\nPlayResY: {}\n[V4+ Styles]\nFormat: Name, Fontname, Fontsize, PrimaryColour, Bold, BorderStyle, Outline, Shadow, Alignment, MarginL, MarginR, MarginV\nStyle: T,DejaVu Sans,19,&H00FFFFFF,1,1,0,0,7,14,14,0\nStyle: E,DejaVu Sans,13,&H0080E0FF,0,1,0,0,7,14,14,0\nStyle: S,DejaVu Sans,13,&H00B0B0B0,0,1,0,0,7,14,14,0\n[Events]\nFormat: Layer, Start, End, Style, Text\n", H + BAND);
    let mut line = |style: &str, from: f64, to: f64, y: u32, text: &str| ass.push_str(&format!("Dialogue: 0,{},{},{style},{{\\pos(14,{})}}{text}\n", stamp(from), stamp(to), H + y));
    let mut tsv = String::from("time_s\tkind\tmaterial\tmaterial2\tstrength\tspeed_mm_s\tmass_g\tcontact_us\tlowest_hz\tloudest_hz\n");
    let mut frame = 0u64;
    let mut lasting = false;
    let mut cuts: Vec<(f64, f64, usize, bool)> = Vec::new();
    for mut s in shots {
        let start = frame as f64 / 20.0;
        let end = start + (s.hold + s.ticks) as f64 / 20.0;
        line("T", start, end, 8, &s.title);
        r.set_sky(&s.sim.sky);
        r.exposure.fixed = s.exposure;
        r.exposure.sky_w_m2 = Some((s.sim.sky.sun_w_m2 + s.sim.sky.sky_w_m2) as f32);
        r.sky_light_w_m2 = Some(s.sim.sky.sky_w_m2 as f32);
        let cam = Camera { centre: s.centre, scale: s.scale };
        let mut viewer = Viewer::new();
        let (mut ears, mut synth) = (Ears::new(), Synth::new(SR));
        ears.head = Some(s.ears);
        synth.volume = 0.01; // 40 dB of headroom: no limiter in a film
        Ears::listen(&mut s.sim);
        for t in 0..s.before { (s.drive)(&mut s.sim, t); s.sim.step(); ears.sense(&s.sim); }
        let px = r.render(&viewer.view_sim(&s.sim), &cam);
        for _ in 0..s.hold { pipe.write_all(&px).expect("frame") }
        sound.resize(sound.len() + (s.hold as usize * synth.frames_per_tick()) * 2, 0.0);
        frame += s.hold;
        if s.before == 0 { ears.sense(&s.sim); }
        let mut said: Vec<(f64, String)> = Vec::new();
        let mut going: Vec<(f64, String)> = Vec::new();
        let mut pops = 0;
        for t in 0..s.ticks {
            (s.drive)(&mut s.sim, s.before + t);
            s.sim.step();
            let ev = ears.sense(&s.sim);
            let now = frame as f64 / 20.0;
            for w in words(&ev) { said.push((now, w)) }
            pops += ev.iter().filter(|e| e.kind == Kind::FireCrackle).count();
            if t % 20 == 0 { if let Some(w) = state(&s.sim, &ev, s.ears, pops) { going.push((now, w)) } }
            for e in &ev {
                let k = e.strike.as_deref();
                tsv.push_str(&format!("{now:.2}\t{:?}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\n", e.kind, e.material, e.material2, e.strength, k.map_or(0, |k| k.speed_mm_s), k.map_or(0, |k| k.mass_g), k.map_or(0, |k| k.contact_us), k.map_or(0, |k| k.lowest()), k.map_or(0, |k| k.pitch())));
            }
            synth.tick(&hear_all(&s.sim.world, s.ears, &ev, 24));
            let n = synth.frames_per_tick();
            synth.render(&mut sound, n);
            pipe.write_all(&r.render(&viewer.view_sim(&s.sim), &cam)).expect("frame");
            frame += 1;
        }
        assert_eq!((s.sim.energy_gap(), s.sim.mass_gap(), s.sim.first_impossible()), (0, 0, None), "{name}: the books");
        cuts.push((start, end, sound.len(), s.lift));
        for (i, (at, text)) in going.iter().enumerate() { line("E", *at, going.get(i + 1).map_or(end, |n| n.0), 38, text) }
        // Beside a lasting sound, each happening shows until the next.
        if s.lasts { for (i, (at, text)) in said.iter().enumerate() { let next = said[i + 1..].iter().map(|n| n.0).find(|n| n > at).unwrap_or(end); if said[..i].last().is_none_or(|p| p.0 < *at) { line("E", *at, next.min(at + 2.5), 60, text) } } }
        else { for (i, (at, text)) in said.iter().take(3).enumerate() { line("E", *at, end, 38 + 22 * i as u32, text) } }
        lasting |= s.lasts;
    }
    let total = frame as f64 / 20.0;
    line("S", 0.0, total, 106, "All simulated: this run of the world made both the picture and the sound.");
    line("S", 0.0, total, 121, "Nothing is recorded. Heard from the camera's side, 2 to 3 m away.");
    drop(pipe);
    video.wait().expect("ffmpeg");
    // One volume for the whole film, so its shots keep their real loudness
    // against each other, but for one marked to be turned up, which says so.
    let top = |v: &[f32]| v.iter().fold(1e-12f32, |a, v| a.max(v.abs()));
    let peak = top(&sound);
    println!("{name}: {total:.1} s, loudest instant {:.1} dB SPL", 20.0 * (peak / 0.01 / 1e-5 / core::f32::consts::SQRT_2).log10());
    let mut loud = Vec::with_capacity(sound.len());
    let mut from = 0;
    for &(start, end, to, up) in &cuts {
        let shot = &sound[from..to];
        let under = (20.0 * (peak / top(shot)).log10()).round();
        let lift = if up { (under - LIFT_DB).clamp(0.0, 80.0) } else { 0.0 };
        if !up && under > 6.0 && !lasting { line("S", start, end, 91, &format!("At its real loudness: {under:.0} dB under the loudest in this film.")) }
        if lift > 0.0 { line("S", start, end, 91, &format!("The same sound, played {lift:.0} dB louder than it really was.")) }
        let gain = 0.8 / peak * 10f32.powf(lift / 20.0);
        println!("  {start:.1}-{end:.1} s: peak {:.1} dB SPL, lifted {lift:.0} dB", 20.0 * (top(shot) / 0.01 / 1e-5 / core::f32::consts::SQRT_2).log10());
        loud.extend(shot.iter().map(|v| v * gain));
        from = to;
    }
    if lasting {
        // As it was, for measuring; then the bed brought up to be heard, with
        // the peaks held under full scale.
        wav::write(&format!("{out}/{name}.true.wav"), SR, 2, &loud).expect("wav");
        let mut rms: Vec<f32> = loud.chunks(SR as usize / 10).map(|c| (c.iter().map(|v| v * v).sum::<f32>() / c.len() as f32).sqrt()).collect();
        rms.sort_by(f32::total_cmp);
        let more = (BED / rms[rms.len() / 2].max(1e-9)).clamp(1.0, 10f32.powf(HOLD_DB / 20.0));
        for v in loud.iter_mut() { let x = *v * more; *v = if x.abs() < 0.5 { x } else { x.signum() * (1.0 - 0.5 / (1.0 + (x.abs() - 0.5) * 2.0)) } }
        let db = 20.0 * more.log10();
        if db >= 3.0 { line("S", 0.0, total, 91, &format!("Turned up so the quiet part can be heard; the sharpest instants stood up to {db:.0} dB higher.")) }
    }
    let (wav_at, ass_at) = (format!("{out}/{name}.wav"), format!("{out}/{name}.ass"));
    wav::write(&wav_at, SR, 2, &loud).expect("wav");
    std::fs::write(&ass_at, ass).expect("captions");
    std::fs::write(format!("{out}/{name}.tsv"), tsv).expect("events");
    let ok = Command::new("ffmpeg").args(["-y", "-loglevel", "error", "-i", &silent, "-i", &wav_at, "-vf", &format!("pad={W}:{}:0:0:color=0x181818,ass={ass_at}", H + BAND), "-c:v", "libx264", "-pix_fmt", "yuv420p", "-crf", "20", "-c:a", "aac", "-b:a", "192k", "-movflags", "+faststart", &format!("{out}/{name}.mp4")]).status().expect("ffmpeg");
    assert!(ok.success());
    let _ = std::fs::remove_file(&silent);
    let _ = std::fs::remove_file(&ass_at);
}

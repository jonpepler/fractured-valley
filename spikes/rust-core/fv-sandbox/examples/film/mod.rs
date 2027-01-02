//! A film of a run with its own sound: one picture a tick (20 a second, real
//! time), what is happening written under it in numbers, and the sound
//! synthesised from that run's events. Needs ffmpeg.

use fv_render::Renderer;
use fv_sound::synth::Synth;
use fv_sound::{wav, Event, Heard};
use std::io::Write;
use std::process::{Child, ChildStdin, Command, Stdio};

pub const SR: u32 = 48_000;
pub const W: u32 = 720;
pub const H: u32 = 420;
/// The strip under the picture for the words.
const BAND: u32 = 220;
/// Where each line of words stands under the picture, and the most letters
/// that fit on one: a longer one is refused, not wrapped into the next.
const ROWS: [u32; 5] = [38, 58, 78, 98, 118];
const WIDE: usize = 92;

pub struct Film {
    out: String,
    name: String,
    pub r: Renderer,
    video: Child,
    pipe: Option<ChildStdin>,
    sound: Vec<f32>,
    pub synth: Synth,
    ass: String,
    /// What each row says, and since when.
    says: [Option<(f64, String)>; 5],
    title: Option<(f64, String)>,
    tsv: String,
    frame: u64,
    notes: Vec<String>,
    /// Parts to be played louder than they were: their first sample and when.
    parts: Vec<(usize, f64, bool)>,
}

fn stamp(s: f64) -> String { format!("{}:{:02}:{:05.2}", (s / 3600.0) as u32, (s / 60.0) as u32 % 60, s % 60.0) }

impl Film {
    pub fn new(out: &str, name: &str) -> Film {
        std::fs::create_dir_all(out).expect("out dir");
        let r = Renderer::new_headless(W, H).expect("a graphics driver");
        let mut video = Command::new("ffmpeg").args(["-y", "-loglevel", "error", "-f", "rawvideo", "-pix_fmt", "rgba", "-s", &format!("{W}x{H}"), "-r", "20", "-i", "-", "-c:v", "libx264", "-qp", "12", "-preset", "ultrafast", &format!("{out}/{name}.silent.mp4")]).stdin(Stdio::piped()).spawn().expect("ffmpeg");
        let pipe = video.stdin.take();
        let mut synth = Synth::new(SR);
        synth.volume = 0.01; // 40 dB of headroom: no limiter in a film
        let ass = format!("[Script Info]\nPlayResX: {W}\nPlayResY: {}\nWrapStyle: 2\n[V4+ Styles]\nFormat: Name, Fontname, Fontsize, PrimaryColour, Bold, BorderStyle, Outline, Shadow, Alignment, MarginL, MarginR, MarginV\nStyle: T,DejaVu Sans,18,&H00FFFFFF,1,1,0,0,7,14,14,0\nStyle: E,DejaVu Sans,13,&H0080E0FF,0,1,0,0,7,14,14,0\nStyle: S,DejaVu Sans,13,&H00B0B0B0,0,1,0,0,7,14,14,0\n[Events]\nFormat: Layer, Start, End, Style, Text\n", H + BAND);
        Film { out: out.into(), name: name.into(), r, video, pipe, sound: Vec::new(), synth, ass, says: Default::default(), title: None, tsv: "time_s\tkind\tmaterial\tmaterial2\tstrength\thow\tcause\n".into(), frame: 0, notes: Vec::new(), parts: Vec::new() }
    }

    pub fn now(&self) -> f64 { self.frame as f64 / 20.0 }

    fn line(ass: &mut String, style: &str, from: f64, to: f64, y: u32, text: &str) {
        assert!(text.chars().count() <= if style == "T" { 62 } else { WIDE }, "too long for its line: {text}");
        if to > from { ass.push_str(&format!("Dialogue: 0,{},{},{style},{{\\pos(14,{})}}{text}\n", stamp(from), stamp(to), H + y)) }
    }

    pub fn title(&mut self, text: &str) {
        assert!(text.chars().count() <= 62, "too long for its line: {text}");
        let now = self.now();
        if let Some((from, was)) = self.title.replace((now, text.into())) { Film::line(&mut self.ass, "T", from, now, 10, &was) }
    }

    /// Row `row` says this from now on ("" for nothing).
    pub fn say(&mut self, row: usize, text: impl Into<String>) {
        let (now, text): (f64, String) = (self.now(), text.into());
        assert!(text.chars().count() <= WIDE, "too long for its line: {text}");
        if self.says[row].as_ref().is_some_and(|s| s.1 == text) { return }
        if let Some((from, was)) = self.says[row].take() { Film::line(&mut self.ass, "E", from, now, ROWS[row], &was) }
        if !text.is_empty() { self.says[row] = Some((now, text)) }
    }

    /// A new part starts here; `louder`: brought up near the film's loudest,
    /// which its last row then says.
    pub fn part(&mut self, louder: bool) { let now = self.now(); self.parts.push((self.sound.len(), now, louder)) }

    /// Something to say under the whole film.
    pub fn note(&mut self, text: &str) { assert!(text.chars().count() <= WIDE, "too long for its line: {text}"); self.notes.push(text.into()) }

    /// One tick: its events (for the record), what was heard of them, and its
    /// picture.
    pub fn tick(&mut self, events: &[Event], heard: &[Heard], picture: &[u8]) {
        let now = self.now();
        for e in events { self.tsv.push_str(&format!("{now:.2}\t{:?}\t{}\t{}\t{}\t{}\t{}\n", e.kind, e.material, e.material2, e.strength, format!("{:?}", e.how), e.cause.map_or(String::new(), |c| format!("body {} {:?} tick {}", c.who, c.act, c.tick)))) }
        self.synth.tick(heard);
        let n = self.synth.frames_per_tick();
        self.synth.render(&mut self.sound, n);
        self.pipe.as_mut().expect("open").write_all(picture).expect("frame");
        self.frame += 1;
    }

    /// The same picture for a while, in silence.
    pub fn hold(&mut self, picture: &[u8], frames: u64) {
        for _ in 0..frames { self.pipe.as_mut().expect("open").write_all(picture).expect("frame") }
        self.sound.resize(self.sound.len() + frames as usize * self.synth.frames_per_tick() * 2, 0.0);
        self.frame += frames;
    }

    /// One picture (a twentieth of a second) of a film whose sound is played
    /// elsewhere ([`Film::sound`]).
    pub fn picture(&mut self, picture: &[u8]) {
        self.pipe.as_mut().expect("open").write_all(picture).expect("frame");
        self.frame += 1;
    }

    /// All of its sound (two channels at [`SR`], with this film's headroom).
    pub fn sound(&mut self, samples: Vec<f32>) { self.sound = samples }

    /// Put it together. All of it is played by one gain, so its parts keep
    /// their real loudness against each other. `lasting`: a sound that goes on,
    /// brought up to be heard, its sharpest instants held down.
    pub fn end(mut self, lasting: bool) {
        let total = self.now();
        for row in 0..ROWS.len() { self.say(row, "") }
        if let Some((from, was)) = self.title.take() { Film::line(&mut self.ass, "T", from, total, 10, &was) }
        drop(self.pipe.take());
        self.video.wait().expect("ffmpeg");
        let full = 0.01f32; // the headroom above
        // A foot's slow push is mostly at 10 to 20 Hz, which no ear hears and no
        // small loudspeaker plays, but it would set the film's level: taken out
        // (two gentle filters at 25 Hz in a row).
        let keep = 1.0 - 2.0 * core::f32::consts::PI * 25.0 / SR as f32;
        for side in 0..2 { for _ in 0..2 {
            let (mut was, mut y) = (0.0f32, 0.0f32);
            for v in self.sound[side..].iter_mut().step_by(2) { y = keep * (y + *v - was); was = *v; *v = y }
        } }
        let spl = |a: f32| 20.0 * (a / full / 1e-5).max(1e-9).log10();
        let peak = self.sound.iter().fold(1e-12f32, |a, v| a.max(v.abs()));
        let mut rms: Vec<f32> = self.sound.chunks(SR as usize / 10).map(|c| (c.iter().map(|v| v * v).sum::<f32>() / c.len() as f32 * 2.0).sqrt()).collect();
        rms.sort_by(f32::total_cmp);
        let (middle, loud) = (rms[rms.len() / 2], rms[(rms.len() * 95 / 100).min(rms.len() - 1)]);
        for i in 0..self.parts.len() {
            let (from, start, louder) = self.parts[i];
            if !louder { continue }
            let (to, end) = self.parts.get(i + 1).map_or((self.sound.len(), total), |p| (p.0, p.1));
            let top = self.sound[from..to].iter().fold(1e-12f32, |a, v| a.max(v.abs()));
            let lift = (20.0 * (peak / top).log10() - 6.0).round().max(0.0);
            if lift < 1.0 { continue }
            Film::line(&mut self.ass, "E", start, end, ROWS[4], &format!("Played {lift:.0} dB louder here than it really was beside the rest."));
            for v in &mut self.sound[from..to] { *v *= 10f32.powf(lift / 20.0) }
        }
        let mut gain = 0.8 / peak;
        let mut held = 0.0;
        if lasting { let want = 0.08 / loud.max(1e-9); if want > gain { held = 20.0 * (want / gain).log10(); gain = want } }
        // (100 dB would be full scale: how much louder than life that makes it
        // depends on the reader's own volume, so say how loud it really was.)
        let mut last: Vec<String> = vec![if !lasting { format!("Really {:.0} dB at the listener at its loudest tenth of a second.", spl(*rms.last().expect("some sound"))) } else { format!("Really {:.0} dB at the listener for most of it, {:.0} dB at its loudest tenth of a second.", spl(middle).max(0.0), spl(*rms.last().expect("some sound"))) }];
        if held >= 3.0 { last.push(format!("One gain for the whole film; its sharpest instants are held down by up to {held:.0} dB.")) } else { last.push(if self.parts.iter().any(|p| p.2) { "One gain for all, but where it says that a part is played louder." } else { "One gain for the whole film, so its parts keep their loudness against each other." }.into()) }
        last.push("All simulated: this one run made both the picture and the sound. Nothing is recorded.".into());
        let from = BAND - 6 - 16 * (last.len() + self.notes.len()) as u32;
        for (i, t) in self.notes.iter().chain(&last).enumerate() { Film::line(&mut self.ass, "S", 0.0, total, from.max(136) + 16 * i as u32, t) }
        println!("{}: {total:.1} s, median {:.1} dB, loudest tenth {:.1} dB, peak {:.1} dB, held {held:.0} dB", self.name, spl(middle), spl(*rms.last().unwrap()), spl(peak));
        wav::write(&format!("{}/{}.true.wav", self.out, self.name), SR, 2, &self.sound.iter().map(|v| v * 0.8 / peak).collect::<Vec<_>>()).expect("wav");
        for v in self.sound.iter_mut() { let x = *v * gain; *v = if x.abs() < 0.5 { x } else { x.signum() * (1.0 - 0.5 / (1.0 + (x.abs() - 0.5) * 2.0)) } }
        let at = |ext: &str| format!("{}/{}.{ext}", self.out, self.name);
        std::fs::write(at("ass"), &self.ass).expect("captions");
        std::fs::write(at("tsv"), &self.tsv).expect("events");
        // (Packing the sound makes its sharpest instants overshoot. What comes out
        // of the film is looked at, and must stay under full scale.)
        for _ in 0..6 {
        wav::write(&at("wav"), SR, 2, &self.sound).expect("wav");
        let ok = Command::new("ffmpeg").args(["-y", "-loglevel", "error", "-i", &at("silent.mp4"), "-i", &at("wav"), "-vf", &format!("pad={W}:{}:0:0:color=0x181818,ass={}", H + BAND, at("ass")), "-c:v", "libx264", "-pix_fmt", "yuv420p", "-crf", "21", "-c:a", "aac", "-b:a", "192k", "-movflags", "+faststart", &at("mp4")]).status().expect("ffmpeg");
        assert!(ok.success());
        let out = Command::new("ffmpeg").args(["-loglevel", "error", "-i", &at("mp4"), "-f", "f32le", "-"]).output().expect("ffmpeg").stdout;
        let top = out.chunks_exact(4).map(|b| f32::from_le_bytes(b.try_into().unwrap()).abs()).fold(0.0, f32::max);
        println!("  peak of the finished film {top:.2} of full scale");
        if top <= 0.95 { break }
        for v in &mut self.sound { *v *= 0.88 / top }
        }
        for e in ["silent.mp4", "ass"] { let _ = std::fs::remove_file(at(e)); }
    }
}

/// The level at the listener of the voices `of` picks, dB.
pub fn db(heard: &[Heard], of: impl Fn(&Heard) -> bool) -> f64 { 10.0 * (heard.iter().filter(|h| of(h)).map(|h| h.total()).sum::<i64>().max(1) as f64).log10() }

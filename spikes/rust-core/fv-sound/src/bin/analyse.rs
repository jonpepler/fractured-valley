//! Measures a rendered WAV, since no one here can listen: overall level,
//! octave-band levels (the same bands the events use), and a per-second
//! loudness line. Levels are in the renderer's convention, full scale =
//! 100 dB SPL (0 dB SPL = 1 pW/m²).
//!
//!   cargo run --release -p fv-sound --bin analyse -- FILE.wav

use fv_sound::wav;
use fv_sound::{BAND_HZ, BANDS};

fn main() {
    let path = std::env::args().nth(1).unwrap_or_else(|| { eprintln!("use: analyse FILE.wav"); std::process::exit(2) });
    let (sr, channels, samples) = wav::read(&path).expect("read WAV");
    let mono: Vec<f32> = samples.chunks(channels as usize).map(|f| f.iter().sum::<f32>() / channels as f32).collect();
    let n = mono.len();
    println!("{path}: {:.1} s at {sr} Hz, {channels} ch", n as f64 / sr as f64);
    let peak = mono.iter().fold(0.0f32, |a, &v| a.max(v.abs()));
    let rms = (mono.iter().map(|&v| (v as f64) * (v as f64)).sum::<f64>() / n.max(1) as f64).sqrt();
    println!("peak {:.4} ({:.1} dB SPL), rms {:.5} ({:.1} dB SPL)", peak, db(peak as f64), rms, db(rms));

    // Octave-band RMS over the whole file, through the same band-pass shape
    // the synthesiser uses.
    print!("bands (dB SPL):");
    for b in 0..BANDS {
        let mut f = Bp::new(sr as f32, BAND_HZ[b] as f32, 1.1);
        let e: f64 = mono.iter().map(|&x| { let y = f.run(x) as f64; y * y }).sum::<f64>() / n.max(1) as f64;
        print!("  {} Hz {:>5.1}", BAND_HZ[b], db(e.sqrt()));
    }
    println!();

    // Loudness second by second (a rising wind or rain should show here).
    print!("per second (dB SPL):");
    for chunk in mono.chunks(sr as usize) {
        let r = (chunk.iter().map(|&v| (v as f64) * (v as f64)).sum::<f64>() / chunk.len() as f64).sqrt();
        print!(" {:.0}", db(r));
    }
    println!();
}

fn db(amp: f64) -> f64 { 100.0 + 20.0 * amp.max(1e-9).log10() }

struct Bp { b0: f32, b2: f32, a1: f32, a2: f32, x1: f32, x2: f32, y1: f32, y2: f32 }
impl Bp {
    fn new(sr: f32, f: f32, q: f32) -> Bp {
        let w = 2.0 * std::f32::consts::PI * (f / sr).min(0.49);
        let alpha = w.sin() / (2.0 * q);
        let a0 = 1.0 + alpha;
        Bp { b0: alpha / a0, b2: -alpha / a0, a1: -2.0 * w.cos() / a0, a2: (1.0 - alpha) / a0, x1: 0.0, x2: 0.0, y1: 0.0, y2: 0.0 }
    }
    fn run(&mut self, x: f32) -> f32 {
        let y = self.b0 * x + self.b2 * self.x2 - self.a1 * self.y1 - self.a2 * self.y2;
        self.x2 = self.x1; self.x1 = x;
        self.y2 = self.y1; self.y1 = y;
        y
    }
}

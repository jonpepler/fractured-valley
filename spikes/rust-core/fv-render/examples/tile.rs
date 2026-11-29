//! Tile videos of the same ticks side by side, each with a label, for
//! comparing runs that can't share a process (settings chosen at build
//! time, such as the wind's block size `FV_WIND_FR`). See
//! `fv-render/compare-builds.sh`.
//!
//!   cargo run --release -p fv-render --example tile -- --labels "FR=2,FR=8" --out both.mp4 a.mp4 b.mp4
//!
//! Options: --labels L1,L2,… (one per video), --cols N (default: all in a
//! row), --fps N (default 20), --out FILE. The inputs must have the same
//! size; the output stops at the shortest.

use fv_render::layers::tile;
use std::io::{Read, Write};
use std::process::{Command, Stdio};

fn size_of(path: &str) -> (u32, u32) {
    let out = Command::new("ffprobe")
        .args(["-v", "error", "-select_streams", "v:0", "-show_entries", "stream=width,height", "-of", "csv=p=0:s=x", path])
        .output()
        .expect("run ffprobe");
    let s = String::from_utf8_lossy(&out.stdout);
    let (w, h) = s.trim().split_once('x').unwrap_or_else(|| panic!("no video size for {path}: {s:?}"));
    (w.parse().unwrap(), h.parse().unwrap())
}

fn main() {
    let (mut labels, mut cols, mut fps, mut out, mut inputs) = (Vec::new(), 0usize, 20u32, String::from("tiled.mp4"), Vec::new());
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        match a.as_str() {
            "--labels" => labels = args.next().expect("--labels L1,L2").split(',').map(str::to_string).collect(),
            "--cols" => cols = args.next().and_then(|v| v.parse().ok()).expect("--cols N"),
            "--fps" => fps = args.next().and_then(|v| v.parse().ok()).expect("--fps N"),
            "--out" => out = args.next().expect("--out FILE"),
            _ => inputs.push(a),
        }
    }
    assert!(!inputs.is_empty(), "give the videos to tile");
    labels.resize(inputs.len(), String::new());
    let (w, h) = size_of(&inputs[0]);
    for i in &inputs[1..] { assert_eq!(size_of(i), (w, h), "{i} is a different size") }
    let cols = if cols == 0 { inputs.len() } else { cols };
    let mut decoders: Vec<_> = inputs.iter().map(|i| {
        Command::new("ffmpeg").args(["-v", "error", "-i", i, "-f", "rawvideo", "-pix_fmt", "rgba", "-"]).stdout(Stdio::piped()).spawn().expect("start ffmpeg")
    }).collect();
    // The tiled size, as `tile` makes it (2-pixel gaps, even).
    let (tw, th) = (((w + 2) * cols as u32 - 2).next_multiple_of(2), ((h + 2) * inputs.len().div_ceil(cols) as u32 - 2).next_multiple_of(2));
    let mut enc = Command::new("ffmpeg")
        .args(["-y", "-loglevel", "error", "-f", "rawvideo", "-pix_fmt", "rgba", "-s", &format!("{tw}x{th}"), "-r", &fps.to_string(), "-i", "-",
               "-c:v", "libx264", "-pix_fmt", "yuv420p", "-crf", "16", "-preset", "veryfast", &out])
        .stdin(Stdio::piped())
        .spawn()
        .expect("start ffmpeg");
    let mut frames = 0;
    'frames: loop {
        let mut images = Vec::new();
        for d in decoders.iter_mut() {
            let mut buf = vec![0u8; (w * h * 4) as usize];
            if d.stdout.as_mut().unwrap().read_exact(&mut buf).is_err() { break 'frames }
            images.push(buf);
        }
        let r: Vec<(&[u8], &str)> = images.iter().zip(&labels).map(|(p, l)| (&p[..], l.as_str())).collect();
        enc.stdin.as_mut().unwrap().write_all(&tile(&r, w, h, cols).0).expect("write to ffmpeg");
        frames += 1;
    }
    for mut d in decoders { let _ = d.kill(); let _ = d.wait(); }
    drop(enc.stdin.take());
    enc.wait().expect("ffmpeg");
    println!("{out}: {frames} frames, {tw}×{th}");
}

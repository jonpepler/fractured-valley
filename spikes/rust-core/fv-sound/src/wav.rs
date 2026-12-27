//! A plain WAV writer and reader (16-bit PCM), so the offline tool and the
//! measurements need no outside audio code at all.

use std::io::{self, Read, Write};

/// Write interleaved f32 samples (±1 clipped) as 16-bit PCM.
pub fn write(path: &str, sr: u32, channels: u16, samples: &[f32]) -> io::Result<()> {
    let mut f = std::fs::File::create(path)?;
    let data_len = (samples.len() * 2) as u32;
    f.write_all(b"RIFF")?;
    f.write_all(&(36 + data_len).to_le_bytes())?;
    f.write_all(b"WAVEfmt ")?;
    f.write_all(&16u32.to_le_bytes())?;
    f.write_all(&1u16.to_le_bytes())?; // PCM
    f.write_all(&channels.to_le_bytes())?;
    f.write_all(&sr.to_le_bytes())?;
    f.write_all(&(sr * channels as u32 * 2).to_le_bytes())?;
    f.write_all(&(channels * 2).to_le_bytes())?;
    f.write_all(&16u16.to_le_bytes())?;
    f.write_all(b"data")?;
    f.write_all(&data_len.to_le_bytes())?;
    let mut buf = Vec::with_capacity(samples.len() * 2);
    for &s in samples {
        let v = (s.clamp(-1.0, 1.0) * 32767.0) as i16;
        buf.extend_from_slice(&v.to_le_bytes());
    }
    f.write_all(&buf)
}

/// Read a 16-bit PCM WAV: (sample rate, channels, interleaved f32).
pub fn read(path: &str) -> io::Result<(u32, u16, Vec<f32>)> {
    let mut bytes = Vec::new();
    std::fs::File::open(path)?.read_to_end(&mut bytes)?;
    let bad = |m: &str| io::Error::new(io::ErrorKind::InvalidData, m.to_string());
    if bytes.len() < 44 || &bytes[0..4] != b"RIFF" || &bytes[8..12] != b"WAVE" { return Err(bad("not a WAV")) }
    let (mut sr, mut channels, mut bits) = (0u32, 0u16, 0u16);
    let mut p = 12;
    while p + 8 <= bytes.len() {
        let id = &bytes[p..p + 4];
        let len = u32::from_le_bytes(bytes[p + 4..p + 8].try_into().expect("4 bytes")) as usize;
        let body = p + 8;
        if id == b"fmt " && body + 16 <= bytes.len() {
            channels = u16::from_le_bytes(bytes[body + 2..body + 4].try_into().expect("2"));
            sr = u32::from_le_bytes(bytes[body + 4..body + 8].try_into().expect("4"));
            bits = u16::from_le_bytes(bytes[body + 14..body + 16].try_into().expect("2"));
        } else if id == b"data" {
            if bits != 16 { return Err(bad("only 16-bit PCM is read here")) }
            let end = (body + len).min(bytes.len());
            let mut out = Vec::with_capacity((end - body) / 2);
            for ch in bytes[body..end].chunks_exact(2) {
                out.push(i16::from_le_bytes([ch[0], ch[1]]) as f32 / 32768.0);
            }
            return Ok((sr, channels, out));
        }
        p = body + len + (len & 1);
    }
    Err(bad("no data chunk"))
}

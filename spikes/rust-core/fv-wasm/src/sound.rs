//! Sound for the sandbox (an early test): after each tick, fv-sound reads events off
//! the world and one listener (the camera) hears them; what reached the
//! ears is encoded here for the page's AudioWorklet to synthesise.
//!
//! Derived, never saved: a loaded world starts silent until the page turns
//! sound on again. Never changes the world: the ears only read (the
//! two hooks are the engine's own probes, `Sim::flames` and
//! `Bodies::broken`, which are outside the hash and checkpoints).

use fv_core::sim::Sim;
use fv_sound::event::How;
use fv_sound::strike::Pulse;
use fv_sound::{hear_all, Ears, Heard, BANDS};

/// Placed voices sent per tick; the rest fold into per-kind diffuse voices.
const VOICES: usize = 24;
/// The most buffered bytes before the page drains: past this (≈ 2 s) the
/// backlog is dropped and the sound skips ahead with the world.
const CAP: usize = 128 * 1024;

pub struct Sound {
    ears: Ears,
    pub listener: [i32; 3],
    out: Vec<u8>,
    /// Wall-clock spent sensing and hearing, ms, and the ticks it covers
    /// (a measure, read by nothing in the simulation).
    pub spent_ms: f64,
    pub ticks: u64,
}

impl Sound {
    pub fn new(sim: &mut Sim, listener: [i32; 3]) -> Sound {
        Ears::listen(sim);
        Sound { ears: Ears::new(), listener, out: Vec::new(), spent_ms: 0.0, ticks: 0 }
    }

    /// Sense and hear one just-stepped tick, appending a packet.
    pub fn after_tick(&mut self, sim: &Sim) {
        let t0 = crate::sandbox::now_ms();
        self.ears.head = Some(self.listener);
        let events = self.ears.sense(sim);
        let heard = hear_all(&sim.world, self.listener, &events, VOICES);
        self.spent_ms += crate::sandbox::now_ms() - t0;
        self.ticks += 1;
        if self.out.len() > CAP { self.out.clear() }
        encode_tick(&mut self.out, sim.world.tick, &heard);
    }

    pub fn take(&mut self) -> Vec<u8> { core::mem::take(&mut self.out) }
}

/// One tick's packet: 'S', 1, count u16, tick u32 (low bits), then `count`
/// 52-byte records — kind u8, material u8, flags u8 (1 transient,
/// 2 diffuse), 0, towards x/y/z i16 + 0 u16, delay µs u32, seed u32, then
/// 8 × f32 band levels (pW/m² while it holds, pJ/m² for a transient).
/// A knock (flag 4) has its ringing after its record: how many modes and how
/// many blows (2 × u32); each mode's Hz and energy rate 1/s (2 × f32); then
/// each blow's start µs, the click's length µs and pJ/m², the thump's length
/// and rise µs and pJ/m² (6 × f32) and what it gives each mode, pJ/m² (f32s).
/// A flame (flag 8), a pop (flag 16) and a rustle or rain (flag 32) have 2 × f32
/// more: how often the fire puffs and where its roar ends, Hz; how many leaves touch
/// a second and for how long, µs, or how many drops land and how fast each
/// fades, e-folds a cycle; or the pocket's size µm and how long it empties, µs.
/// Little-endian throughout, like the rest of the wire.
pub fn encode_tick(out: &mut Vec<u8>, tick: u64, heard: &[Heard]) {
    out.push(b'S');
    out.push(1);
    out.extend_from_slice(&(heard.len().min(u16::MAX as usize) as u16).to_le_bytes());
    out.extend_from_slice(&(tick as u32).to_le_bytes());
    for h in heard {
        out.push(h.kind as u8);
        out.push(h.material);
        let how = match &h.how {
            How::Plain | How::Hum(_) | How::Rumble(_) => None,
            How::Stir(s) => Some((32, [s.touches as f32, s.touch_us() as f32])),
            How::Drops(d) => Some((32, [d.touches as f32, d.fade as f32 / 100.0])),
            How::Flame(f) => Some((8u8, [f.puff_mhz as f32 / 1000.0, f.top_hz as f32])),
            How::Pop(p) => Some((16, [p.um as f32, p.us as f32])),
        };
        out.push(h.kind.transient() as u8 | (h.diffuse as u8) << 1 | (h.strike.is_some() as u8) << 2 | how.map_or(0, |v| v.0));
        out.push(0);
        for k in 0..3 { out.extend_from_slice(&(h.towards[k].clamp(-32768, 32767) as i16).to_le_bytes()) }
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&h.delay_us.to_le_bytes());
        out.extend_from_slice(&(h.seed as u32).to_le_bytes());
        for b in 0..BANDS { out.extend_from_slice(&(h.bands[b] as f32).to_le_bytes()) }
        if let Some((_, v)) = how { for v in v { out.extend_from_slice(&v.to_le_bytes()) } }
        if let Some(s) = &h.strike {
            let mut put = |v: f32| out.extend_from_slice(&v.to_le_bytes());
            put(f32::from_bits(s.partials.len() as u32));
            put(f32::from_bits(1 + s.later.len() as u32));
            for p in &s.partials { put(p.dhz as f32 / 10.0); put(p.rate as f32) }
            let mut blow = |after: u32, c: &Pulse, t: &Pulse, ring: &mut dyn Iterator<Item = i64>| {
                for v in [after as f32, c.us as f32, c.pj as f32, t.us as f32, t.rise_us as f32, t.pj as f32] { put(v) }
                for pj in ring { put(pj as f32) }
            };
            blow(0, &s.click, &s.thump, &mut s.partials.iter().map(|p| p.pj));
            for h in &s.later { blow(h.after_us, &h.click, &h.thump, &mut h.ring.iter().copied()) }
        }
    }
}

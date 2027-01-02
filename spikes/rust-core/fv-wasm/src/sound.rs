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
use fv_sound::voice::{Sung, LOOKS};
use fv_sound::{hear_in, Ears, Heard, Rooms, Way, BANDS};

/// Placed voices sent per tick; the rest fold into per-kind diffuse voices.
const VOICES: usize = 24;
/// The most buffered bytes before the page drains: past this (≈ 2 s) the
/// backlog is dropped and the sound skips ahead with the world.
const CAP: usize = 512 * 1024;

/// What a packet tells of one voice: its ticks from the `from`th on.
/// `over`: it was broken off, and nothing told ahead of it will be said.
pub struct Telling { pub who: u64, pub way: Way, pub began: u64, pub from: u32, pub words: bool, pub over: bool, pub more: Vec<Sung> }

impl Telling {
    /// Just this tick of a voice nothing more is known of.
    pub fn of(s: &Sung, way: Way, tick: u64) -> Telling { Telling { who: s.who, way, began: tick, from: 0, words: true, over: false, more: vec![*s] } }
}

/// How much of someone's voice has been told: which began when, how many of its
/// ticks, and how far the world has got with it, of how many.
#[cfg(feature = "bodies")]
struct Voiced { who: u64, began: u64, told: u32, at: u32, of: u32 }

pub struct Sound {
    ears: Ears,
    /// What stands round where things have sounded lately.
    rooms: Rooms,
    /// What the bodies' own doings sound like.
    #[cfg(feature = "bodies")]
    pub creatures: fv_sound::creatures::Creatures,
    /// This tick's events (tests and examples).
    pub events: Vec<fv_sound::Event>,
    /// Where the ears are: over the ground the view looks at. The wind is heard there.
    pub listener: [i32; 3],
    /// How much farther up everything else is heard from, cells: as far as the view is wide.
    pub lift: i32,
    out: Vec<u8>,
    /// Whose voices are being told.
    #[cfg(feature = "bodies")]
    voices: Vec<Voiced>,
    /// Wall-clock spent sensing and hearing, ms, and the ticks it covers
    /// (a measure, read by nothing in the simulation).
    pub spent_ms: f64,
    pub ticks: u64,
}

impl Sound {
    pub fn new(sim: &mut Sim, listener: [i32; 3]) -> Sound {
        Ears::listen(sim);
        Sound {
            ears: Ears::new(),
            rooms: Rooms::default(),
            #[cfg(feature = "bodies")]
            creatures: Default::default(),
            events: Vec::new(),
            listener, lift: 0, out: Vec::new(), #[cfg(feature = "bodies")] voices: Vec::new(), spent_ms: 0.0, ticks: 0,
        }
    }

    /// Sense and hear one just-stepped tick, appending a packet. `bodies` have
    /// stepped too.
    pub fn after_tick(&mut self, sim: &Sim, #[cfg(feature = "bodies")] bodies: Option<&fv_body::Bodies>) {
        let t0 = crate::sandbox::now_ms();
        self.ears.head = Some(self.listener);
        self.events = self.ears.sense(sim);
        #[cfg(feature = "bodies")]
        if let Some(b) = bodies { self.events.extend(self.creatures.sense(sim, &b.list)) }
        #[cfg(feature = "bodies")]
        if let Some(b) = bodies { self.rooms.folk = b.list.iter().map(|b| (b.pos.map(|v| v.div_euclid(fv_body::units::CELL) as i32), fv_sound::swallows(b.mass() / 1_000_000_000))).collect() }
        let heard = hear_in(&sim.world, &mut self.rooms, [self.listener[0], self.listener[1], self.listener[2].saturating_add(self.lift)], &self.events, VOICES);
        if self.out.len() > CAP {
            self.out.clear();
            // (What was dropped is told again.)
            #[cfg(feature = "bodies")]
            self.voices.clear();
        }
        #[cfg(feature = "bodies")]
        let voices = self.voices(sim.world.tick, &heard);
        #[cfg(not(feature = "bodies"))]
        let voices = Vec::new();
        self.spent_ms += crate::sandbox::now_ms() - t0;
        self.ticks += 1;
        encode_tick(&mut self.out, sim.world.tick, &heard, &voices);
    }

    /// What to tell of each voice in this tick. A voice plays at its own pace, so
    /// in a slow world it is through with a tick long before the next one comes,
    /// and how long that will take nobody knows: so all of it is told as soon as it
    /// is first heard. After that only how much of it gets here is, tick by tick.
    #[cfg(feature = "bodies")]
    fn voices(&mut self, tick: u64, heard: &[Heard]) -> Vec<Telling> {
        let mut out: Vec<Telling> = Vec::new();
        for (s, way) in heard.iter().filter_map(|h| h.sung.as_ref()) {
            let Some(t) = self.creatures.telling(s.who) else { out.push(Telling::of(s, *way, tick)); continue };
            let was = self.voices.iter().position(|v| v.who == s.who);
            let told = was.map(|k| &self.voices[k]).filter(|v| v.began == t.began).map_or(0, |v| v.told);
            let from = told.max(t.at);
            // (This tick's own, if it hasn't been told: its line may be over by now.)
            let mut more = Vec::new();
            if from == t.at { more.push(**s) }
            let next = from + more.len() as u32;
            more.extend(self.creatures.to_come(s.who, next));
            let now = Voiced { who: s.who, began: t.began, told: from + more.len() as u32, at: t.at, of: t.of };
            match was { Some(k) => self.voices[k] = now, None => self.voices.push(now) }
            out.push(Telling { who: s.who, way: *way, began: t.began, from, words: t.words, over: false, more });
        }
        // Those not at it any more. One that hadn't finished was broken off.
        self.voices.retain_mut(|v| {
            if let Some(t) = self.creatures.telling(v.who).filter(|t| t.began == v.began) { v.at = t.at; return true }
            if v.at + 1 < v.of && !out.iter().any(|t| t.who == v.who) { out.push(Telling { who: v.who, way: Way::default(), began: v.began, from: v.told, words: false, over: true, more: Vec::new() }) }
            false
        });
        out
    }

    pub fn take(&mut self) -> Vec<u8> { core::mem::take(&mut self.out) }
}

/// Whether any blow of a landing cracked something.
fn crunched(s: &fv_sound::strike::Strike) -> bool { s.crunch.pj > 0 || s.later.iter().any(|h| h.crunch.pj > 0) }

/// One tick's packet: 'S', 1, count u16, tick u32 (low bits), then `count`
/// 52-byte records — kind u8, material u8, flags u8 (1 transient,
/// 2 diffuse), words u8, towards x/y/z i16 + place u16, delay µs u32, seed u32, then
/// 8 × f32 band levels (pW/m² while it holds, pJ/m² for a transient).
/// A knock (flag 4) has its ringing after its record: how many modes and how
/// many blows (2 × u32); each mode's Hz and energy rate 1/s (2 × f32); then
/// each blow's start µs, the click's length µs and pJ/m², the thump's length
/// and rise µs and pJ/m² (6 × f32) and what it gives each mode, pJ/m² (f32s).
/// Where something loose cracked as it packed (flag 64, only with 4), each
/// blow's crunch follows all that: how long µs, pJ/m², how many cracks and
/// about how high, Hz (4 × f32).
/// The u16 after `towards` is where in the tick a transient happened, in 10 µs (part of its delay: the
/// world's time, and the rest is the way it came), and the byte before it 1 for
/// a voice that isn't just breathing, 2 more for one told as a mumble, and 4 more where
/// something stands round the source. Then 5 × f32 follow the record at once
/// ([`fv_sound::hear::Around`]): how much of the sound goes round there, ‰, how many µs
/// from one thing to the next, and how much of its energy is kept
/// each time of the lows, the middle and the highs, ‰.
/// A voice (flag 128) has whose it is (u32), how much of its pressure at 1 m is
/// left here (f32), the tick it began (u32), from which of its ticks on it is told
/// and how many of them (2 × u32: all ones if it was broken off), and then, if any,
/// for each 10 ms of them and the last one's end, 11 × f32
/// ([`fv_sound::voice::Moment`]): the flow ml/s, its pitch in tenths of a hertz,
/// how much of a swing it takes to shut and how much of the flow it chops, ‰, the
/// throat's and the mouth's hiss pW, that one's pitch Hz, and the tube's four.
/// A mumble has 11 × f32 before its frames ([`fv_sound::Way`]): how much of each octave's
/// pressure is left here beside 1 kHz; and the ground's answer, how many µs later, how
/// much, and how much of its highs, ‰. (Zeros: none.)
/// Of a mumble it is 4 × f32 and 40 bytes instead ([`fv_sound::mumble::Frame`]): its
/// pitch in tenths of a hertz, how much is air, ‰, from which pitch on it mostly is,
/// Hz, how ragged it is, ‰; and each band's level in halves of a dB over −30 dB SPL
/// in each hertz.
/// A flame (flag 8), a pop (flag 16) and a rustle, rain or wings (flag 32) have 2 × f32
/// more: how often the fire puffs and where its roar ends, Hz; how many leaves touch
/// a second and for how long, µs, or how many drops land and how fast each
/// fades, e-folds a cycle; how often wings beat, and 0; or the pocket's size µm and how long it empties, µs.
/// Little-endian throughout, like the rest of the wire.
pub fn encode_tick(out: &mut Vec<u8>, tick: u64, heard: &[Heard], voices: &[Telling]) {
    out.push(b'S');
    out.push(1);
    let over = || voices.iter().filter(|v| v.over);
    out.extend_from_slice(&((heard.len() + over().count()).min(u16::MAX as usize) as u16).to_le_bytes());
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
            How::Beat(b) => Some((32, [b.mhz as f32 / 1000.0, 0.0])),
        };
        out.push(h.kind.transient() as u8 | (h.diffuse as u8) << 1 | (h.strike.is_some() as u8) << 2 | (h.strike.as_ref().is_some_and(|s| crunched(s)) as u8) << 6 | (h.sung.is_some() as u8) << 7 | how.map_or(0, |v| v.0));
        let voice = h.sung.as_ref().and_then(|(s, _)| voices.iter().find(|v| v.who == s.who && !v.over));
        let said = h.sung.as_ref().is_some_and(|(s, _)| s.said.is_some());
        out.push(voice.is_some_and(|v| v.words) as u8 | (said as u8) << 1 | (h.around.is_some() as u8) << 2);
        for k in 0..3 { out.extend_from_slice(&(h.towards[k].clamp(-32768, 32767) as i16).to_le_bytes()) }
        // Where in the tick it happened; the rest of the delay is its way here.
        let within = if let How::Pop(p) = &h.how { p.at_us } else { 0 } + h.strike.as_ref().map_or(0, |s| s.wait_us);
        out.extend_from_slice(&((within / 10).min(u16::MAX as u32) as u16).to_le_bytes());
        out.extend_from_slice(&h.delay_us.to_le_bytes());
        out.extend_from_slice(&(h.seed as u32).to_le_bytes());
        for b in 0..BANDS { out.extend_from_slice(&(h.bands[b] as f32).to_le_bytes()) }
        if let Some(a) = h.around { for x in [a.left, a.between_us, a.kept[0], a.kept[1], a.kept[2]] { out.extend_from_slice(&(x as f32).to_le_bytes()) } }
        if let Some((_, v)) = how { for v in v { out.extend_from_slice(&v.to_le_bytes()) } }
        if let Some((s, way)) = &h.sung { match voice { Some(v) => encode_voice(out, v, said), None => encode_voice(out, &Telling::of(s, *way, tick), said) } }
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
            if crunched(s) { for c in core::iter::once(&s.crunch).chain(s.later.iter().map(|h| &h.crunch)) { for v in [c.us as f32, c.pj as f32, c.cracks as f32, c.hz as f32] { put(v) } } }
        }
    }
    // (A record of nothing but whose voice stops here.)
    for v in over() {
        out.extend_from_slice(&[fv_sound::Kind::Voice as u8, 0, 128, 0]);
        out.extend_from_slice(&[0; 48]);
        encode_voice(out, v, false);
    }
}

fn encode_voice(out: &mut Vec<u8>, v: &Telling, said: bool) {
    out.extend_from_slice(&(v.who as u32).to_le_bytes());
    out.extend_from_slice(&(v.way.near as f32 * 1e-6).to_le_bytes());
    out.extend_from_slice(&(v.began as u32).to_le_bytes());
    out.extend_from_slice(&v.from.to_le_bytes());
    out.extend_from_slice(&(if v.over { u32::MAX } else { v.more.len() as u32 }).to_le_bytes());
    if said {
        let w = &v.way;
        for o in w.octaves { out.extend_from_slice(&(o as f32 / 1_000.0).to_le_bytes()) }
        for x in w.bounce.map_or([0; 3], |b| [b.after_us, b.left, b.highs]) { out.extend_from_slice(&(x as f32).to_le_bytes()) }
    }
    // (Each tick ends where the next begins.)
    let last = v.more.last();
    if last.is_some_and(|s| s.said.is_some()) {
        let frames = v.more.iter().filter_map(|s| s.said.as_ref()).flat_map(|f| &f[..LOOKS]).chain(last.and_then(|s| s.said.as_ref()).map(|f| &f[LOOKS]));
        for f in frames {
            for v in [f.dhz, f.air, f.air_hz, f.rough] { out.extend_from_slice(&(v as f32).to_le_bytes()) }
            out.extend_from_slice(&f.parts);
        }
        return
    }
    for m in v.more.iter().flat_map(|s| &s.moments[..LOOKS]).chain(last.map(|s| &s.moments[LOOKS])) { for v in [m.flow, m.dhz, m.shut, m.chop, m.throat, m.slit, m.slit_hz, m.rings[0], m.rings[1], m.rings[2], m.rings[3]] { out.extend_from_slice(&(v as f32).to_le_bytes()) } }
}

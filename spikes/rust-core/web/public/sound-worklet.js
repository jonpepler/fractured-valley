// The sandbox's sound, synthesised in an AudioWorklet. The worker
// sends packets of "heard" voices the Rust side worked out (fv-wasm
// src/sound.rs encode_tick): per tick, up to a few dozen voices, each with
// octave-band levels at the listener. Everything here is synthesis — no
// recordings:
//  - continuous voices (fire roar, stems' hum, ear rumble, simmer) mix a shared
//    bank of octave band-passed white noise to each voice's levels;
//  - a knock is the struck piece's own modes, worked out by the worker;
//  - a fire's roar is a low, all but steady noise;
//  - a rustle is leaves brushing, a hiss that flickers with their touches;
//  - a voice is the flow of air through a throat, chopped, rushing and ringing;
//  - feet, falls and mouths are knocks with nothing that rings; wings a hiss that
//    swells with each beat;
//  - rain is its drops one by one: a leaf's flap, a pat, or the ring of the
//    bubble a drop traps;
//  - a pop is a pocket of gas let go from wood, its air ringing as it empties;
//  - other transients (bubbles) are short enveloped bursts.
// The world's time isn't ours. A tick is 50 ms of the world, but may take the
// computer 2 s, or 5 ms at a fast speed. Every sound here keeps its own pitch and
// length; *when* things happen goes by the world's clock (Clock): a pop has
// its place in its tick, spread over the time the tick really took, and so do
// a rattle's blows, one by one. What goes on (roar, wind, hiss) goes on until the
// page says that the world stands still, however long a tick takes, and glides
// to its next level over the time the tick took. A voice is told ahead, and
// plays at its own pace. Over 4 times its own speed single sounds would run into
// a noise, so they fade out and leave what goes on.
// Full scale is pinned to 100 dB SPL: amplitude = sqrt(I pW/m²) × 1e-5.
// This file mirrors fv-sound/src/synth.rs; keep the two in step.

const BANDS = 8
const BAND_HZ = [63, 125, 250, 500, 1000, 2000, 4000, 8000]
const TICKS_PER_S = 20
// Kinds (fv-sound event::Kind).
const WIND_OPEN = 2, WIND_VEG = 3, BREAK = 5, WATER = 6, BUBBLE = 8, BRUSH = 11, WING = 12, TREAD = 10, MOUTH = 13

const ampOf = i => Math.sqrt(Math.max(i, 0)) * 1e-5

class Bp {
  constructor(sr, f, q) {
    const w = 2 * Math.PI * Math.min(f / sr, 0.49)
    const alpha = Math.sin(w) / (2 * q)
    const a0 = 1 + alpha
    this.b0 = alpha / a0; this.b1 = 0; this.b2 = -alpha / a0
    this.a1 = -2 * Math.cos(w) / a0; this.a2 = (1 - alpha) / a0
    this.x1 = 0; this.x2 = 0; this.y1 = 0; this.y2 = 0
  }
  /// Another centre, keeping what it holds.
  tune(sr, f, q) {
    const w = 2 * Math.PI * Math.min(f / sr, 0.49), alpha = Math.sin(w) / (2 * q), a0 = 1 + alpha
    this.b0 = alpha / a0; this.b1 = 0; this.b2 = -alpha / a0; this.a1 = -2 * Math.cos(w) / a0; this.a2 = (1 - alpha) / a0
  }
  /// The same made a low-pass at f, keeping what it holds.
  low(sr, f) {
    const w = 2 * Math.PI * Math.min(Math.max(f / sr, 1e-4), 0.45), cw = Math.cos(w), a0 = 1 + Math.sin(w) / Math.SQRT2, b = (1 - cw) / a0
    this.b0 = b / 2; this.b1 = b; this.b2 = b / 2; this.a1 = -2 * cw / a0; this.a2 = (2 - a0) / a0
    return this
  }
  run(x) {
    const y = this.b0 * x + this.b1 * this.x1 + this.b2 * this.x2 - this.a1 * this.y1 - this.a2 * this.y2
    this.x2 = this.x1; this.x1 = x
    this.y2 = this.y1; this.y1 = y
    return y
  }
}

// xorshift32 noise in ±1 (independent streams per bank and transient). Plain
// integers: BigInt here allocated several objects a sample on the audio thread.
class Noise {
  constructor(seed) { this.s = (seed | 0) || 1 }
  next() {
    let s = this.s
    s ^= s << 13; s ^= s >>> 17; s ^= s << 5
    this.s = s
    return s / 2147483648
  }
}

// Each octave through two filters in a row (one leaks two octaves on), and
// brought to a level of 1: what a click leaves of itself is what noise keeps
// of its power (synth.rs's Bank).
const pair = (sr, f) => [new Bp(sr, f, 0.9), new Bp(sr, f, 0.9)]
const pairLevel = (sr, f) => {
  const [a, b] = pair(sr, f)
  let left = 0
  for (let i = 0; i < sr * 0.2; i++) { const y = b.run(a.run(i ? 0 : 1)); left += y * y }
  return Math.sqrt(3 / left)
}
// The same for a single filter.
const noiseLevel = (sr, f, q) => { const alpha = Math.sin(2 * Math.PI * Math.min(f / sr, 0.49)) / (2 * q); return Math.sqrt(3 * (1 + alpha) / alpha) }

class Bank {
  constructor(sr, seed) {
    this.noise = new Noise(seed)
    this.filters = BAND_HZ.map(f => pair(sr, f))
    this.level = BAND_HZ.map(f => pairLevel(sr, f))
    this.out = new Float32Array(BANDS)
  }
  step() {
    const n = this.noise.next()
    for (let b = 0; b < BANDS; b++) { const f = this.filters[b]; this.out[b] = f[1].run(f[0].run(n)) * this.level[b] }
  }
}

const panGains = p => { const t = (p + 1) * Math.PI / 4; return [Math.cos(t), Math.sin(t)] }
const soft = x => Math.abs(x) <= 0.8 ? x : Math.sign(x) * (0.8 + 0.2 * (1 - Math.exp(-5 * (Math.abs(x) - 0.8))))

// The rumble at the ears follows its level over about a second (two easings of
// 0.4 s), as synth.rs `Gust` does. A rustle doesn't: its gusts come eased already,
// and what else changes its level is the listener, who hears a zoom at once.
const GUST_EASE = 0.1175
class Gust {
  constructor() { this.mid = 0; this.out = 0 }
  tick(total) {
    this.mid += (total - this.mid) * GUST_EASE
    this.out += (this.mid - this.out) * GUST_EASE
    return total > 0 ? Math.sqrt(this.out / total) : 1
  }
}
const totalOf = (voices, kind) => { let t = 0; for (const h of voices) if (h.kind === kind) for (let b = 0; b < BANDS; b++) t += h.bands[b]; return t }
// One-shots at most: no scene needs more at once, and each costs per sample.
const ONE_SHOTS = 64
// The most of a landing the page takes from a packet (fv-sound sends 20 modes,
// 17 blows and under a second), and a number from one: 0 if it isn't sensible.
const MOST_MODES = 64, MOST_BLOWS = 64, MOST_TOLD = 2400, LONGEST_US = 1e6
// One tick of the world, and how close together blows are one sound [guess].
const TICK_US = 50000, ONE_SOUND_US = 10000
const sane = (x, most) => x >= 0 && x <= most ? x : 0
// The ground giving under a heavy thing, sample by sample (synth.rs's thud).
const SWAY = 0.3
function thud(p) {
  if (!(p.pj > 0)) return new Float32Array(0)
  const n = Math.max(Math.max(p.us, 1) * 1e-6 * sampleRate, 6), v = new Float32Array(Math.floor(n * 6))
  const rise = Math.min(Math.max(p.rise * 1e-6 * sampleRate, n / 6), n)
  const flow = i => { const k = Math.min(i / rise, 1), a = Math.PI * Math.max(i - 0.5 * rise, 0) / n; return k * k * (3 - 2 * k) * Math.exp(-SWAY * a) * (Math.cos(a) - SWAY * Math.sin(a)) }
  let all = 0
  for (let i = 0; i < v.length; i++) { v[i] = flow(i + 1) - flow(i); all += v[i] * v[i] }
  const scale = ampOf(p.pj * sampleRate) / Math.sqrt(Math.max(all, 1e-12))
  for (let i = 0; i < v.length; i++) v[i] *= scale
  return v
}

// Something loose cracking as it packs: many small ragged breaks, thickest
// where the push is hardest, begun one at a time as it goes (synth.rs's
// Cracking), so that no block of sound has to make them all.
const MOST_CRACKS = 400, CRACK_TALL = 0.0909, CRACK_LONG = 0.0647, CRACKS_AT_ONCE = 24
class Cracking {
  constructor(c, seed) {
    // (What takes a tick or more is something the world goes through, as a foot's
    // weight coming on: it takes as long as that takes there.)
    this.noise = new Noise(seed); this.long = Math.max(c.us * 1e-6 * sampleRate, 1); this.ticks = c.us >= TICK_US ? c.us / TICK_US : 0; this.x = 0; this.hz = Math.max(c.hz, 50)
    this.n = Math.min(c.n, MOST_CRACKS); this.each = c.pj * sampleRate / this.n; this.on = []
  }
  /// `pace`: the world's ticks in this sample.
  step(pace) {
    const x = this.x, on = this.ticks ? pace / this.ticks : 1 / this.long
    if (x < 1 && this.on.length < CRACKS_AT_ONCE && this.u() < on * this.n * (x < 0.5 ? 4 * x : 4 - 4 * x)) {
      const f = Math.min(this.hz * 2 ** (2.4 * (this.u() - 0.5)), 0.4 * sampleRate), n = 3 * sampleRate / f + 2
      const alpha = Math.sin(2 * Math.PI * f / sampleRate) / 1.6, power = alpha / (1 + alpha) / 3
      this.on.push({ t: 0, step: 1 / n, band: new Bp(sampleRate, f, 0.8), a: 0.1 / (0.1 + this.u()) * ampOf(this.each) / Math.sqrt(CRACK_TALL * CRACK_LONG * n * power) })
    }
    let s = 0
    for (let k = this.on.length - 1; k >= 0; k--) {
      const c = this.on[k]
      s += c.a * c.band.run(this.noise.next()) * Math.min(4 * c.t, 1) * Math.exp(-3 * c.t)
      if ((c.t += c.step) > 2) { this.on[k] = this.on[this.on.length - 1]; this.on.pop() }
    }
    this.x += on
    return s
  }
  u() { return 0.5 + 0.5 * this.noise.next() }
  done() { return this.x >= 1 && !this.on.length }
}

// A landing: the struck piece's own modes, each a decaying sine struck again by
// every blow, and the pushes of the air (synth.rs's Knock). The worker works
// out every number.
class Knock {
  constructor(h, pan) {
    let slowest = 1e9
    const { modes, blows } = h.strike, heard = modes.map((_, k) => k).filter(k => modes[k].hz < 0.45 * sampleRate)
    this.modes = heard.map(k => {
      const rate = Math.max(modes[k].rate, 1), w = 2 * Math.PI * modes[k].hz / sampleRate
      slowest = Math.min(slowest, rate)
      return { cw: Math.cos(w), sw: Math.sin(w), c: 1, s: 0, a: 0, dec: Math.exp(-0.5 * rate / sampleRate) }
    })
    // Blows a few ms apart are one sound, and keep their distance; the others
    // come when the world gets there. Each blow's pushes are worked out as it
    // starts, not all at once.
    let first = 0
    this.blows = blows.map((b, i) => {
      if (i && b.after - blows[i - 1].after >= ONE_SOUND_US) first = b.after
      const n = Math.max(b.click.us, 1) * 1e-6 * sampleRate
      return { world: first / TICK_US, own: Math.floor((b.after - first) * 1e-6 * sampleRate), at: Infinity, n: Math.max(n, 1), add: heard.map(k => { const a = ampOf(b.ring[k] * Math.max(modes[k].rate, 1)); return 2 * a * a }), push: b, wave: null, cracks: null, seed: (h.seed ^ (i * 40503)) | 1 }
    })
    this.soft = h.kind === TREAD || h.kind === MOUTH
    this.next = 0 // the first blow the world hasn't got to
    this.world = 0 // how far it has got since the first, ticks
    this.from = 0 // blows before this one are over
    this.ringing = this.modes.length ? Math.min(18 / slowest, 4) * sampleRate : 0
    this.wait = 0 // samples before it starts
    this.left = 1 // samples, once every blow has come
    ;[this.gl, this.gr] = panGains(pan)
    this.age = 0
  }
  begin(b) {
    const { click, thump, crunch } = b.push, t = Math.max(click.us, 1) * 1e-6, n = Math.floor(t * sampleRate), low = thud(thump), amp = ampOf(click.pj / t) * Math.SQRT2
    b.wave = low.length > n ? low : new Float32Array(n)
    if (b.wave !== low) b.wave.set(low)
    // Flesh takes hold and lets go gently: a corner at either end of its push is a
    // knock of its own, and made feet sound of wood (synth.rs says more).
    for (let k = 0; k < n; k++) { const x = k / (t * sampleRate); b.wave[k] += amp * (this.soft ? Math.sin(Math.PI * x) ** 2 * Math.sqrt(3.2) : 1) * Math.sin(2 * Math.PI * x) }
    if (crunch && crunch.pj > 0 && crunch.n >= 1) b.cracks = new Cracking(crunch, b.seed)
    this.left = Math.max(this.left, b.wave.length, b.n + this.ringing) + 1
  }
  over() { return this.next >= this.blows.length && this.from >= this.blows.length && this.left <= 0 }
  step(pace) {
    let push = 0
    while (this.next < this.blows.length && this.blows[this.next].world <= this.world) { const b = this.blows[this.next++]; b.at = this.age + b.own; this.left = Math.max(this.left, b.own + 1) }
    this.world += pace
    for (let j = this.from; j < this.next; j++) {
      const b = this.blows[j], i = this.age - b.at
      if (i < 0) continue
      if (!b.wave) this.begin(b)
      if (i < b.wave.length) push += b.wave[i]
      if (b.cracks) { push += b.cracks.step(pace); if (b.cracks.done()) b.cracks = null }
      if (i < b.n) {
        const x = i / b.n, more = 6 * x * (1 - x) / b.n
        for (let k = 0; k < this.modes.length; k++) { const m = this.modes[k]; m.a = Math.sqrt(m.a * m.a + b.add[k] * more) }
      } else if (j === this.from && i >= b.wave.length && !b.cracks) this.from++
    }
    let s = 0
    for (let k = 0; k < this.modes.length; k++) {
      const m = this.modes[k], c = m.c * m.cw - m.s * m.sw
      m.s = m.c * m.sw + m.s * m.cw; m.c = c
      s += m.s * m.a
      m.a *= m.dec
    }
    this.age++
    if (this.left > 0) this.left--
    return s + push
  }
}

// Something that wanders smoothly about 1 (synth.rs's Wander).
class Wander {
  constructor(hz, part, seed) { this.hz = hz; this.part = part; this.at = 0; this.from = 1; this.to = 1; this.noise = new Noise(seed) }
  step() {
    this.at += this.hz / sampleRate
    if (this.at >= 1) { this.at -= 1; this.from = this.to; this.to = 1 + this.part * this.noise.next() }
    return this.from + (this.to - this.from) * this.at * this.at * (3 - 2 * this.at)
  }
}

// Leaves brushing past each other (synth.rs's Brush): the amplitude of their
// hiss, its power 1 on average.
class Brush {
  constructor(touches, us, seed) { this.touches = touches; this.slide = us * 1e-6; this.first = 1; this.power = 1; this.sway = new Wander(1.5, 0.4, seed ^ 0x7f4a); this.noise = new Noise(seed) }
  step() {
    const rate = Math.min(Math.max(this.touches * this.sway.step(), 0.01), 4000), fall = 2 / (this.slide * sampleRate)
    const u = 0.5 + 0.5 * this.noise.next()
    if (u < rate / sampleRate) this.first += (0.5 + u * sampleRate / rate) / (rate * this.slide * 0.5)
    this.power += (this.first - this.power) * fall
    this.first -= this.first * fall
    return Math.sqrt(Math.max(this.power, 0))
  }
}

// Wings beating (synth.rs's Beat): the hiss swells with each sweep, more down
// than up.
class Beat {
  constructor(hz) { this.hz = hz; this.at = 0 }
  /// `pace`: the world's ticks in this sample (they beat as slowly as they are seen to).
  step(pace) {
    this.at += this.hz * pace / TICKS_PER_S
    if (this.at >= 1) this.at -= Math.floor(this.at)
    const x = Math.sin(2 * Math.PI * this.at), a = Math.abs(x)
    return a * a * Math.sqrt(a) * (x > 0 ? 1.98 : 1.4)
  }
}

// Drops landing at random (synth.rs's Rustle), and what one sets going (its Flap).
const MOST_TOUCHES = 800
class Rustle {
  constructor(touches, fade, seed) { this.touches = touches; this.fade = fade; this.noise = new Noise(seed) }
  u() { return 0.5 + 0.5 * this.noise.next() }
  /// The amplitude and pitch of a flap starting this sample, into `out`.
  step(gain, out) {
    const rate = Math.min(this.touches, MOST_TOUCHES)
    if (this.u() >= rate / sampleRate) return false
    let all = 0
    for (let b = 0; b < BANDS; b++) all += gain[b] * gain[b]
    if (all <= 0) return false
    let u = this.u() * all, b = 0
    while (b + 1 < BANDS && u > gain[b] * gain[b]) { u -= gain[b] * gain[b]; b++ }
    const f = Math.min(BAND_HZ[b] * 2 ** (0.5 * this.noise.next()), 0.4 * sampleRate)
    out.f = f
    // Up as often as down: all one way, they would add to a steady push.
    out.a = (this.noise.next() < 0 ? -1 : 1) * Math.sqrt(all / Math.max(rate, 1e-3) * 0.36 / Math.max(this.u(), 0.02) ** 0.7 * 4 * this.fade * f)
    return true
  }
}

// A pocket of gas bursting out of wood, sample by sample: a click, a swing of
// its air that is lost in a cycle or two, and a hissing jet (synth.rs's Snap).
const SNAP_Q = 1.5, SNAP_JET = 0.35
class Snap {
  constructor(h, pan, total) {
    const noise = new Noise(h.seed || 1), empty = Math.max(h.how[1] * 1e-6 * sampleRate, 1)
    const w0 = 2 * Math.PI * Math.min(6e6 / h.how[0], 0.4 * sampleRate) / sampleRate
    const wave = this.wave = new Float32Array(Math.floor(empty * 6) + 8)
    const n = Math.min(Math.max(Math.floor(h.how[0] / 500), 1), 6)
    for (let k = 0; k < n; k++) {
      const at = k ? Math.floor((0.5 + 0.5 * noise.next()) * empty) + 1 : 0, tall = k ? 0.35 + 0.3 * noise.next() : 1
      const w = w0 * (1 + 0.25 * noise.next())
      for (let i = at; i < wave.length; i++) { const t = i - at; wave[i] += tall * (Math.cos(w * t) * Math.exp(-w * t / (2 * SNAP_Q)) + SNAP_JET * noise.next() * Math.exp(-t / empty)) }
    }
    let all = 0
    for (const y of wave) all += y * y
    const scale = ampOf(total * sampleRate) / Math.sqrt(Math.max(all, 1e-12))
    for (let i = 0; i < wave.length; i++) wave[i] *= scale
    this.wait = 0
    ;[this.gl, this.gr] = panGains(pan)
    this.age = 0
    this.len = wave.length
  }
  step() { return this.wave[this.age++] }
}

// Someone's breath and voice (synth.rs's Singer): the flow of air through a
// throat, chopped by its folds, rushing, and ringing in the tube of the mouth.
// It is told ahead (fv-wasm src/sound.rs) and goes at its own pace: in a slow
// world it is through before the world is, and in a fast one after it. So the
// next thing said may come too early. Then a breath gives way to words, words
// wait for the last ones if those end within a second, and else break them off;
// and a breath that comes while there is more than half a second to go of
// anything is left out.
const TO_WAIT = 20, TO_WAIT_FOR_BREATH = 10
// How many are heard to talk at once: of more, only the loudest (synth.rs).
const MUMBLERS = 8
const LOOKS = 5, MOMENT = 11, WIDTHS = [80, 100, 150, 250], PARTING = 0.6
const JITTER = [0.006, 0.05], PUSH = 1.14 / (4 * Math.PI) * 0.5
const THROAT = [0.01, 0.04, 0.1, 0.15, 0.25, 0.25, 0.14, 0.06]

// Someone mumbling (synth.rs's Mutter, which says more): at each swing of the folds as
// much sound as the mouth's shape makes of one puff, and the rush of air that goes
// with it. The shapes are told, 40 bands a hundredth of a second (fv-sound's mumble.rs).
const PARTS = 40, FRAME = 4 + PARTS, SWING = 1024, HALF = SWING / 2
const PART_HZ = [60, 116, 176, 241, 310, 385, 465, 551, 643, 742, 849, 963, 1085, 1217, 1359, 1510, 1674, 1849, 2037, 2239, 2455, 2688, 2938, 3206, 3495, 3804, 4136, 4493, 4876, 5287, 5729, 6203, 6713, 7260, 7847, 8477, 9154, 9881, 10662, 11500]
// A Fourier transform in place, or its inverse (not divided by the count).
const SIN = Float32Array.from({ length: HALF }, (_, k) => Math.sin(2 * Math.PI * k / SWING)), COS = Float32Array.from({ length: HALF }, (_, k) => Math.cos(2 * Math.PI * k / SWING))
const BACKWARDS = Uint16Array.from({ length: SWING }, (_, i) => { let r = 0; for (let b = 1; b < SWING; b <<= 1) { r = r << 1 | (i & b ? 1 : 0) } return r })
const transform = (re, im, back) => {
  for (let i = 1; i < SWING; i++) { const j = BACKWARDS[i]; if (i < j) { const a = re[i], b = im[i]; re[i] = re[j]; im[i] = im[j]; re[j] = a; im[j] = b } }
  for (let long = 2; long <= SWING; long *= 2) {
    const half = long / 2, step = SWING / long
    for (let k = 0; k < half; k++) {
      const s = back ? SIN[k * step] : -SIN[k * step], c = COS[k * step]
      for (let a = k; a < SWING; a += long) {
        const b = a + half, x = re[b] * c - im[b] * s, y = re[b] * s + im[b] * c
        re[b] = re[a] - x; im[b] = im[a] - y
        re[a] += x; im[a] += y
      }
    }
  }
}
// Where each frequency lies between the bands, and what it loses outside them, dB.
const mel = hz => Math.log(1 + hz / 700)
const PLACE = Array.from({ length: HALF + 1 }, (_, i) => {
  const hz = i * sampleRate / SWING
  let k = 0
  while (k < PARTS - 2 && hz > PART_HZ[k + 1]) k++
  return [k, Math.min(Math.max((mel(hz) - mel(PART_HZ[k])) / (mel(PART_HZ[k + 1]) - mel(PART_HZ[k])), 0), 1), Math.max(hz - PART_HZ[PARTS - 1], 0) / 250 + Math.max(50 - hz, 0)]
})
// A tilt of so many nepers an octave, as a turn of phase: π/2 ÷ ln 2.
const TURN = 2.26618
// How many octaves each is over 700 Hz (to three either way).
const OCTAVES = Float32Array.from({ length: HALF + 1 }, (_, i) => Math.min(Math.max(Math.log2(Math.max(i, 1) * sampleRate / SWING / 700), -3), 3))
const RE = new Float32Array(SWING), IM = new Float32Array(SWING)
// How a mouth rings: how loud (its natural logarithm) and how late, for the sound that has
// each soonest.
const ringing = (f, at, lost) => {
  const whole = Math.log(0.5 * Math.sqrt(sampleRate / 2))
  for (let i = 0; i <= HALF; i++) {
    const [k, x, off] = PLACE[i], p = f[at + 4 + k] / 2 - 30, q = f[at + 5 + k] / 2 - 30
    RE[i] = (p + (q - p) * x - off - 94) * Math.LN10 / 20 + whole + lost[i]
    if (i > 0 && i < HALF) RE[SWING - i] = RE[i]
  }
  IM.fill(0)
  transform(RE, IM, true)
  IM.fill(0)
  for (let i = 0; i < SWING; i++) RE[i] *= (i === 0 || i === HALF ? 1 : i < HALF ? 2 : 0) / SWING
  transform(RE, IM, false)
  return [RE.slice(0, HALF + 1), IM.slice(0, HALF + 1)]
}
class Mutter {
  constructor(who) {
    this.said = null // a tick's frames, and how each rings
    this.rings = null
    this.out = new Float32Array(2 * SWING)
    this.at = 0
    this.left = 0 // samples until all that has been made is out
    this.due = 0
    this.stray = 0
    this.noise = new Noise(Math.imul(who, 0x2545f491) | 1)
    this.lost = new Float32Array(HALF + 1) // what each has lost on its way here beside 1 kHz (natural logarithms)
    this.octaves = null // what that was worked out from
    this.drowned = false // too many louder ones talk at once
  }
  loses(o) {
    if (this.octaves && this.octaves.every((v, b) => v === o[b])) return
    this.octaves = o
    const at = o.map(v => Math.log(Math.max(v, 0.001)))
    for (let i = 0; i <= HALF; i++) {
      const x = Math.min(Math.max(Math.log2(Math.max(i, 1) * sampleRate / SWING / BAND_HZ[0]), 0), BANDS - 1.001), b = Math.floor(x)
      this.lost[i] = at[b] + (at[b + 1] - at[b]) * (x - b)
    }
  }
  tick(said) {
    // (The end of one tick is the start of the next.)
    const was = this.said, last = this.rings && this.rings[LOOKS], same = said && was && last && [...Array(PARTS).keys()].every(p => was[LOOKS * FRAME + 4 + p] === said[4 + p])
    this.said = said
    // (How each frame rings is worked out once it is needed, not all at once.)
    this.rings = said ? Array.from({ length: LOOKS + 1 }, (_, k) => k === 0 && same ? last : null) : null
  }
  step(x) {
    if (this.said) {
      if (this.due <= 0) this.swing(x)
      this.due--
    }
    if (this.left <= 0) return 0
    this.left--
    const y = this.out[this.at]
    this.out[this.at] = 0
    this.at = (this.at + 1) % (2 * SWING)
    return y
  }
  // Three whites are bell-shaped enough, and as strong as one should be.
  bell() { return (this.noise.next() + this.noise.next() + this.noise.next()) }
  swing(x) {
    const k = Math.min(Math.floor(x), LOOKS - 1), u = x - k, f = this.said, a = k * FRAME, b = a + FRAME, mix = i => f[a + i] + (f[b + i] - f[a + i]) * u
    let some = false
    for (let p = 4; p < FRAME; p++) if (f[a + p] > 0 || f[b + p] > 0) { some = true; break }
    if (!some || this.drowned) { this.due += 0.005 * sampleRate; return }
    const air = Math.min(Math.max(mix(1) / 1000, 0), 1), airHz = Math.max(mix(2), 50), rough = mix(3) / 1000
    this.stray = 0.9 * this.stray + 0.006 * this.bell()
    const hz = Math.min(Math.max(mix(0) / 10 * (1 + this.stray + (0.004 + 0.022 * rough) * this.bell()), 30), 1500), strong = 10 ** ((0.35 + 2.2 * rough) * this.bell() / 20), edge = (0.06 + 0.10 * rough) * this.bell()
    const long = sampleRate / hz, burst = Math.min(Math.max(Math.floor(long), 1), SWING), [l0, p0] = this.rings[k] ??= ringing(f, a, this.lost), [l1, p1] = this.rings[k + 1] ??= ringing(f, b, this.lost)
    RE.fill(0); IM.fill(0)
    for (let i = 0; i < burst; i++) RE[i] = this.bell()
    transform(RE, IM, false)
    const late = this.due, stretch = Math.sqrt(long / burst)
    for (let i = 0; i <= HALF; i++) {
      const mag = Math.exp(l0[i] + (l1[i] - l0[i]) * u), p = p0[i] + (p1[i] - p0[i]) * u
      const q = Math.max(i, 1) * sampleRate / SWING / airHz, part = air + (1 - air) * Math.max(q * q / (1 + q * q), 0.0015)
      const rush = mag * Math.sqrt(part) * stretch, puff = mag * Math.sqrt((1 - part) * long) * strong * Math.exp(edge * OCTAVES[i])
      const s = Math.sin(p), c = Math.cos(p), p2 = p + edge * TURN - 2 * Math.PI * i * late / SWING, x = RE[i], y = IM[i]
      RE[i] = rush * (x * c - y * s) + puff * Math.cos(p2)
      IM[i] = rush * (x * s + y * c) + puff * Math.sin(p2)
      if (i > 0 && i < HALF) { RE[SWING - i] = RE[i]; IM[SWING - i] = -IM[i] }
    }
    IM[0] = IM[HALF] = 0
    transform(RE, IM, true)
    for (let i = 0; i < SWING; i++) this.out[(this.at + i) % (2 * SWING)] += RE[i] / SWING
    this.left = SWING
    this.due += long
  }
}

// The ground's answer to a voice, a moment after it (synth.rs's Below).
const PAST = 2048
class Below {
  constructor() { this.past = null; this.at = 0; this.now = [0, 0, 0]; this.aim = [0, 0, 0]; this.dull = 0 }
  /// How many µs later, how much, and how much of its highs, ‰.
  is(us, left, highs) {
    this.aim = left > 0 ? [Math.min(us * 1e-6 * sampleRate, PAST - 2), left / 1000, highs / 1000] : [this.aim[0], 0, this.aim[2]]
    if (!this.past && left > 0) { this.past = new Float32Array(PAST); this.now = this.aim.slice() }
  }
  step(x, ease) {
    const p = this.past
    if (!p) return x
    const at = this.at, now = this.now
    p[at] = x
    for (let i = 0; i < 3; i++) now[i] += (this.aim[i] - now[i]) * ease
    const whole = Math.floor(now[0]), part = now[0] - whole, y = p[(at - whole) & (PAST - 1)] * (1 - part) + p[(at - Math.min(whole + 1, PAST - 1)) & (PAST - 1)] * part
    // (Soft ground gives back less of what is high.)
    this.dull += (y - this.dull) * (0.25 + 0.75 * now[2])
    this.at = (at + 1) & (PAST - 1)
    return x + this.dull * now[1]
  }
}

// A room, or whatever stands round where something sounds (synth.rs's Room, which says
// more): all that sounds there is drawn out into a tail of noise, to each ear another,
// that dies away as the walls, the air and the people there swallow it, each octave at its
// own pace. The first hop of it is single answers; the rest is put on a hop at a time by
// Fourier transforms, in parts that are worked out one or two a hop as they are needed.
const HOP = SWING / 2, TAILS = 128, ROOMS = 4, ANSWERS = 32
const AIR = [0, 0, 0.03, 0.1, 0.35, 0.7, 1.7, 7]
// Where each frequency lies between the octaves.
const OCTAVE = Float32Array.from({ length: HOP + 1 }, (_, i) => Math.min(Math.max(Math.log2(Math.max(i, 1) * sampleRate / SWING / BAND_HZ[0]), 0), BANDS - 1.001))
// A quarter of a swing, over a hop.
const SIN4 = Float32Array.from({ length: HOP + 1 }, (_, j) => Math.sin(Math.PI / 2 * j / HOP))
/// How fast each octave's energy goes in such a room, 1/s, and how much of it there is
/// beside the middle's.
const dies = ([between, low, middle, high]) => AIR.map((air, b) => {
  const x = (b - 1) / 3, kept = x < 1 ? low + (middle - low) * Math.max(x, 0) : middle + (high - middle) * (x - 1)
  return [-Math.log(kept) / (between * 1e-6) + air, Math.min(Math.max(kept / (1 - kept) * (1 - middle) / middle, 0.1), 4)]
})
const roomOf = a => [a[1], ...[2, 3, 4].map(k => Math.min(Math.max(a[k] / 1000, 0.02), 0.98))]
class Room {
  constructor() {
    const two = () => [new Float32Array(SWING), new Float32Array(SWING)]
    this.goal = [9000.5, 0.5, 0.5, 0.5]; this.now = this.goal // as it is to be, and as its parts are made
    this.fed = new Float32Array(SWING); this.at = 0
    this.past = Array.from({ length: TAILS }, two); this.loud = new Uint8Array(TAILS); this.hop = 0
    this.parts = Array.from({ length: TAILS }, two); this.top = new Int32Array(TAILS)
    this.made = 0; this.all = 4; this.turn = -1; this.fresh = true // which part follows the room next, if it has changed; and whether the tail is being made for the first time
    this.noise = two(); this.next = two(); this.nth = -1 // the stretch of noise the last part ends in, and which
    this.spare = two(); this.more = two()
    this.wasT = new Int32Array(ANSWERS); this.wasL = new Float32Array(ANSWERS); this.wasR = new Float32Array(ANSWERS); this.comes = false // the single answers before the room changed
    this.re = new Float32Array(SWING); this.im = new Float32Array(SWING); this.sure = 0 // the next hop as far as it is summed
    this.times = new Int32Array(ANSWERS); this.firstL = new Float32Array(ANSWERS); this.firstR = new Float32Array(ANSWERS)
    this.out = [new Float32Array(HOP), new Float32Array(HOP)]
    this.into = 0 // what goes in now
    this.left = 0 // samples until it is silent
    this.l = 0; this.r = 0 // what comes back to either ear
  }
  is(a) {
    this.loud.fill(0); this.fed.fill(0); this.out[0].fill(0); this.out[1].fill(0)
    this.goal = this.now = roomOf(a); this.made = 0; this.turn = -1; this.fresh = true; this.nth = -1; this.sure = 0; this.comes = false
    this.re.fill(0); this.im.fill(0)
    this.plan()
    // (Kept for an eighth of a second for what is still on its way.)
    this.left = Math.round(sampleRate / 8)
  }
  /// How unlike this room that is: over 1, another room.
  unlike(a) { return this.left > 0 ? Math.max(Math.abs(Math.log2(a[1] / this.goal[0])) / 0.6, Math.abs(a[3] / 1000 - this.goal[2]) / 0.15) : Infinity }
  /// (Places in one room differ a little: it goes by all of them, and by who comes in.)
  like(a) { const b = roomOf(a); this.goal = this.goal.map((v, k) => v + (b[k] - v) * 0.1) }
  /// When the first answer comes, over how long they crowd together, s, and how fast the middle goes.
  begins() { this.from = 0.5e-6 * this.now[0]; this.rises = 0.8e-6 * this.now[0]; this.octaves = dies(this.now); this.rate = this.octaves[4][0] }
  /// How long its tail is (until 55 dB are gone), and the first answers.
  plan() {
    this.begins()
    let slowest = Infinity
    for (const d of this.octaves) slowest = Math.min(slowest, d[0])
    this.all = Math.min(Math.max(Math.floor(12.7 / slowest * sampleRate / HOP) + 1, 4), TAILS)
    const noise = new Noise(0x4f6cdd1d), from = Math.min(this.from * sampleRate, HOP - 1), each = (HOP - from) / ANSWERS
    for (let k = 0; k < ANSWERS; k++) {
      const at = from + (k + 0.5 + 0.5 * noise.next()) * each, t = at / sampleRate - this.from
      const a = Math.sqrt(Math.max(each * this.rate / sampleRate / 2 * Math.exp(-this.rate * t) * (1 - Math.exp(-t / this.rises)), 0))
      this.times[k] = Math.min(Math.floor(at), HOP - 1); this.firstL[k] = noise.next() < 0 ? -a : a; this.firstR[k] = noise.next() < 0 ? -a : a
    }
  }
  /// A stretch of noise two hops long round the beginning of the kth part, each octave as
  /// loud as it is there. It ends as it begins, so no edge of it is heard.
  stretch(k, [re, im]) {
    const after = Math.max((k + 1) * HOP / sampleRate - this.from, 0), fades = Math.min((this.all - Math.min(k, this.all)) / (this.all / 8), 1)
    const g = this.octaves.map(([rate, much]) => fades * Math.sqrt(1.5 / SWING / sampleRate * much * rate * Math.exp(-rate * after)))
    // (Always the same noise for one part, so that only its strength ever changes.)
    const noise = new Noise(Math.imul(k + 1, 0x9e3779b9))
    for (let i = 0; i < SWING; i++) {
      const x = OCTAVE[Math.min(i, SWING - i)], o = Math.floor(x), a = g[o] + (g[o + 1] - g[o]) * (x - o)
      re[i] = a * noise.next(); im[i] = a * noise.next()
    }
    transform(re, im, true)
  }
  /// Work out the kth part of the tail, into `to`: one stretch goes over into the next. It
  /// is put on exactly as it is, and no longer than a hop: else each hop would end with a
  /// click, and a deep thud would have a rattle in it. Up to which frequency it has anything.
  part(k, [re, im]) {
    if (this.nth !== k) this.stretch(k, this.noise)
    this.stretch(k + 1, this.next)
    const [ar, ai] = this.noise, [br, bi] = this.next
    for (let j = 0; j < HOP; j++) {
      const t = ((k + 1) * HOP + j) / sampleRate - this.from, comes = t > 0 ? Math.sqrt(1 - Math.exp(-t / this.rises)) : 0, s = comes * SIN4[j], c = comes * SIN4[HOP - j]
      re[j] = ar[HOP + j] * c + br[j] * s; im[j] = ai[HOP + j] * c + bi[j] * s
    }
    re.fill(0, HOP); im.fill(0, HOP)
    const was = this.noise
    this.noise = this.next; this.next = was; this.nth = k + 1
    transform(re, im, false)
    if (k >= this.all) return 0
    const after = Math.max((k + 1) * HOP / sampleRate - this.from, 0)
    let b = BANDS - 1
    while (b > 0 && !(this.octaves[b][1] * this.octaves[b][0] * Math.exp(-this.octaves[b][0] * after) > 4e-7 * this.rate)) b--
    return b + 1 >= BANDS ? HOP : Math.min(Math.floor(BAND_HZ[b + 1] * SWING / sampleRate) + 8, HOP)
  }
  /// A hop is full: what comes back of it and of all before, in the next.
  turns() {
    this.at = 0; this.comes = false
    const h = this.hop = (this.hop + 1) % TAILS, { re, im } = this, [l, r] = this.out
    this.loud[h] = this.fed.some(v => v !== 0) ? 1 : 0
    if (this.loud[h]) { const [xr, xi] = this.past[h]; xr.set(this.fed); xi.fill(0); transform(xr, xi, false) }
    this.fed.copyWithin(0, HOP)
    let k = -1, j = 0
    if (this.fresh) {
      // (Two parts are needed at once, and then one more each hop.)
      for (let n = 0; n < 2 && this.made < this.all; n++) { this.top[this.made] = this.part(this.made, this.parts[this.made]); this.made++ }
      this.fresh = this.made < this.all
    } else if (this.turn < 0 && this.now.some((v, k) => Math.abs(v - this.goal[k]) > 0.03 * this.goal[k])) {
      // The room has changed: its parts follow, one a hop, from the first on.
      this.wasT.set(this.times); this.wasL.set(this.firstL); this.wasR.set(this.firstR); this.comes = true
      this.now = this.goal
      this.plan()
      for (let k = this.made; k < this.all; k++) { this.parts[k][0].fill(0); this.parts[k][1].fill(0); this.top[k] = 0 }
      this.made = Math.max(this.made, this.all); this.turn = 0; this.nth = -1
    }
    if (this.loud[h]) this.put(re, im, this.past[h], this.parts[0], this.top[0])
    transform(re, im, true)
    for (let i = 0; i < HOP; i++) { l[i] = re[HOP + i] / SWING; r[i] = im[HOP + i] / SWING }
    re.fill(0); im.fill(0)
    if (this.turn >= 0) {
      // What is new in this hop comes in bit by bit while it lasts.
      k = this.turn; j = (h - k + TAILS) % TAILS
      const old = this.parts[k], now = this.spare, top = this.part(k, now)
      if (this.loud[j]) {
        const [a, b] = this.more, most = Math.max(top, this.top[k])
        for (let i = 0; i < SWING; i++) { old[0][i] = now[0][i] - old[0][i]; old[1][i] = now[1][i] - old[1][i] }
        a.fill(0); b.fill(0)
        this.put(a, b, this.past[j], old, most)
        transform(a, b, true)
        for (let i = 0; i < HOP; i++) { const u = (i + 0.5) / HOP / SWING; l[i] += a[HOP + i] * u; r[i] += b[HOP + i] * u }
      }
      this.parts[k] = now; this.spare = old; this.top[k] = top
      this.turn = k + 1 < this.made ? k + 1 : -1
      if (this.turn < 0) this.made = this.all
    }
    this.sure = this.made
  }
  /// What the next hop has of all before this one: a third of it (the whole at once would
  /// hold up a block of sound).
  ahead(third) {
    const n = this.sure - 1
    for (let k = 1 + Math.floor(n * (third - 1) / 3); k <= Math.floor(n * third / 3); k++) { const j = (this.hop + 1 - k + TAILS) % TAILS; if (this.loud[j]) this.put(this.re, this.im, this.past[j], this.parts[k], this.top[k]) }
  }
  put(re, im, [xr, xi], [hr, hi], top) {
    for (let i = 0; i <= top; i++) { re[i] += xr[i] * hr[i] - xi[i] * hi[i]; im[i] += xr[i] * hi[i] + xi[i] * hr[i] }
    for (let i = Math.max(SWING - top, top + 1); i < SWING; i++) { re[i] += xr[i] * hr[i] - xi[i] * hi[i]; im[i] += xr[i] * hi[i] + xi[i] * hr[i] }
  }
  step() {
    const x = this.into
    if (x > 1e-9 || x < -1e-9) this.left = (this.all + 3) * HOP
    if (this.left <= 0) { this.l = this.r = 0; this.into = 0; return }
    this.left--
    this.into = 0
    const i = HOP + this.at, fed = this.fed, times = this.times, L = this.firstL, R = this.firstR
    fed[i] = this.left > 0 ? x : 0
    let l = this.out[0][this.at], r = this.out[1][this.at]
    const comes = this.comes ? (this.at + 0.5) / HOP : 1
    for (let k = 0; k < ANSWERS; k++) { const y = comes * fed[i - times[k]]; l += y * L[k]; r += y * R[k] }
    if (this.comes) for (let k = 0; k < ANSWERS; k++) { const y = (1 - comes) * fed[i - this.wasT[k]]; l += y * this.wasL[k]; r += y * this.wasR[k] }
    this.l = l; this.r = r
    if (++this.at === HOP) this.turns()
    else if (this.at % (HOP / 4) === 0) this.ahead(this.at / (HOP / 4))
  }
}

// Into which room a sound goes and how much of it, and where that is to go: it follows
// over 50 ms, and goes from one room to another by way of none (synth.rs's Goes).
class Goes {
  constructor(room, part) { this.room = this.to = room; this.part = this.aim = part }
  step(ease) {
    this.part += ((this.to === this.room ? this.aim : 0) - this.part) * ease
    if (this.to !== this.room && this.part < 0.02) this.room = this.to
  }
}

class Singer {
  constructor(who, pan) {
    this.who = who
    this.said = [] // { began, words, next, have: Map(tick of it -> its moments) }, the one playing first
    this.cut = false // the one playing is to stop
    this.line = new Float64Array((LOOKS + 1) * MOMENT)
    this.at = 1 << 30
    this.phase = 0
    this.own0 = 1; this.own1 = 1
    this.was = 0
    this.tube = [0, 1, 2, 3].map(() => ({ a: 0, b: 0, c: 0, y1: 0, y2: 0 }))
    this.breath = new Bp(sampleRate, 1000, 0.35)
    this.breathLevel = noiseLevel(sampleRate, 1000, 0.35)
    this.rings = 1
    this.slit = new Bp(sampleRate, 1000, 0.9)
    this.slitLevel = 1
    this.noise = new Noise(Math.imul(who, 0x9e3779b9) | 1)
    this.gain = 0; this.gainT = 0
    this.pan = pan; this.panT = pan; this.gl = 0; this.gr = 0
    this.wait = 0
    this.dry = 0 // ticks' time it has had nothing to say
    this.still = false // the world stands still
    this.mutter = new Mutter(who)
    this.below = new Below()
    this.goes = null
    this.loud = 0 // how loud it has been here in the last few ticks, pW/m²
  }
  /// Some more of what it says (or, `over`, that it was broken off).
  tell(t) {
    let l = this.said.find(l => l.began === t.began)
    if (t.over) { if (l) { for (const k of l.have.keys()) if (k >= l.next) l.have.delete(k); l.words = false } return }
    if (!l) {
      const now = this.said[0], left = now ? this.left(now) : 0
      if (now && !t.words && left > TO_WAIT_FOR_BREATH) return
      if (now && t.words && (!now.words || left > TO_WAIT)) this.cut = true
      if (this.said.length > 1) this.said.length = 1 // (what waited is older news)
      l = { began: t.began, words: t.words, next: t.from, have: new Map() }
      this.said.push(l)
    }
    t.lines.forEach((line, k) => { if (t.from + k >= l.next) l.have.set(t.from + k, line) })
  }
  /// How many ticks of it are still to be played.
  left(l) { let n = 0; for (const k of l.have.keys()) if (k >= l.next) n++; return n }
  /// The next 50 ms, or nothing.
  follow() {
    if (this.cut) { this.cut = false; this.said.shift(); return null }
    for (;;) {
      const l = this.said[0]
      if (!l) return null
      let k = Infinity
      for (const j of l.have.keys()) if (j >= l.next) k = Math.min(k, j)
      if (k < Infinity) { const line = l.have.get(k); for (const j of l.have.keys()) if (j <= k) l.have.delete(j); l.next = k + 1; return line }
      if (this.said.length < 2) return null
      this.said.shift()
    }
  }
  of(i, k, u) { const a = this.line[k * MOMENT + i]; return a + (this.line[k * MOMENT + MOMENT + i] - a) * u }
  step() {
    let joins = true
    if (this.at >= Math.floor(sampleRate / TICKS_PER_S)) {
      this.at = 0
      const last = this.line[LOOKS * MOMENT]
      const more = this.still ? null : this.follow()
      this.dry = more ? 0 : this.dry + 1
      this.mutter.tick(more && more.said ? more.said : null)
      if (more && !more.said) this.line = more
      else {
        // Nothing more is told, or something is said: the breath dies away.
        this.line.copyWithin(0, LOOKS * MOMENT)
        for (let k = 1; k <= LOOKS; k++) for (let i = 0; i < MOMENT; i++) this.line[k * MOMENT + i] = this.line[i] * (i === 0 || i === 4 || i === 5 ? 1 - k / LOOKS : 1)
      }
      // (A breath too faint to be told of began before this: not with a jump.)
      joins = Math.abs(this.line[0] - last) < 1e-6
    }
    const x = Math.min(this.at * TICKS_PER_S / sampleRate * LOOKS, LOOKS - 1e-3), k = Math.floor(x), u = x - k
    const h0 = this.line[k * MOMENT + 1], h1 = this.line[k * MOMENT + MOMENT + 1]
    const hz = h0 > 0 && h1 > 0 ? h0 + (h1 - h0) * u : u < 0.5 ? h0 : h1
    if (this.at % 48 === 0) {
      let noise = 0
      for (let w = 0; w < 4; w++) {
        const f = Math.min(Math.max(this.of(7 + w, k, u), 80), 0.45 * sampleRate), r = Math.exp(-Math.PI * WIDTHS[w] / sampleRate), t = this.tube[w]
        t.b = 2 * r * Math.cos(2 * Math.PI * f / sampleRate); t.c = -r * r; t.a = 1 - t.b - t.c
      }
      for (let b = 0; b < BANDS; b++) {
        let g = 1
        for (let w = 0; w < 4; w++) { const f = Math.max(this.of(7 + w, k, u), 80), p = 1 - BAND_HZ[b] * BAND_HZ[b] / (f * f), q = BAND_HZ[b] * WIDTHS[w] / (f * f); g /= p * p + q * q }
        noise += THROAT[b] * Math.min(g, 10)
      }
      this.rings = 1 / Math.sqrt(Math.max(noise, 1e-6))
      const f = Math.min(Math.max(this.of(6, k, u), 100), 0.4 * sampleRate)
      this.slit.tune(sampleRate, f, 0.9)
      this.slitLevel = noiseLevel(sampleRate, f, 0.9)
    }
    this.at++
    const flow = this.of(0, k, u), shut = this.of(2, k, u), chop = this.of(3, k, u)
    let swing = 1
    if (hz > 0) {
      this.phase += hz * this.own0 / sampleRate
      if (this.phase >= 1) { this.phase -= Math.floor(this.phase); this.own0 = 1 + JITTER[0] * this.noise.next(); this.own1 = 1 + JITTER[1] * this.noise.next() }
      const p = this.phase
      swing = 2 / (PARTING + shut) * this.own1 * (p < PARTING ? p / PARTING : Math.max(1 - (p - PARTING) / shut, 0))
    }
    const air = flow * (1 - chop + chop * swing)
    if (!joins) this.was = air
    let s = (air - this.was) * sampleRate * PUSH
    this.was = air
    s += this.breath.run(this.noise.next()) * this.breathLevel * this.of(4, k, u) * Math.sqrt(swing) * this.rings
    for (let w = 0; w < 4; w++) { const t = this.tube[w], y = t.a * s + t.b * t.y1 + t.c * t.y2; t.y2 = t.y1; t.y1 = y; s = y }
    return s + this.slit.run(this.noise.next()) * this.slitLevel * this.of(5, k, u) + this.mutter.step(x)
  }
}

// The world's clock as it is heard. Ticks come when they have been worked out,
// each with how long it took; this says how fast to go through what has come, so
// that a tick is played over the time that it took and the next is there when it
// ends. A little is kept back (CUSHION_S) for one that comes late. When one is much
// later than the last (the world has just slowed) what is left is spread thinner
// and thinner, and never quite used up; when they come sooner again it is caught
// up with at up to twice the world's pace. The pitch of nothing depends on it.
const CUSHION_S = 0.05, HURRY = 2, FULL = TICKS_PER_S
class Clock {
  constructor() { this.took = [1 / FULL]; this.rate = FULL; this.since = 0; this.span = 1 / FULL }
  /// `n` ticks came that took `s` seconds in all; `held` are now to be played.
  came(n, s, held) {
    const each = Math.min(Math.max(s / n, 1e-4), 60)
    this.took.push(each)
    if (this.took.length > 4) this.took.shift()
    // As long as the last, or the last few if they were slower: a slow world is
    // believed at once, a fast one after a few ticks.
    const expect = Math.max(each, this.took.reduce((a, b) => a + b, 0) / this.took.length), kept = CUSHION_S / expect
    this.span = n * expect
    const late = held > n + kept + 6 ? 2 * HURRY : HURRY
    this.rate = Math.min(Math.max((held - kept) / this.span, 0.5 / expect), late / each)
    this.since = 0
  }
  /// How many ticks to go in the next `s` seconds.
  go(s, held, still) {
    this.since += s
    if (still) return Math.min(FULL * s, held) // (what had come before it stopped)
    const rate = this.since > this.span ? Math.min(this.rate, held / this.since) : this.rate
    return Math.min(rate * s, held)
  }
  /// How many times its own speed the world runs at.
  speed() { return 1 / FULL / (this.took.reduce((a, b) => a + b, 0) / this.took.length) }
}
// Up to this many times the world's own speed every sound is heard, and at one
// more than that none that is over in a moment.
const FASTEST = 4

// How long it plays to nobody first: ticks, and blocks of each.
const WARM_TICKS = [30, 12], WARM_BLOCKS = 19

class Processor extends AudioWorkletProcessor {
  constructor() {
    super()
    // Twice: being made afresh is itself new to the compiled code.
    for (const ticks of WARM_TICKS) { this.fresh(); this.warm(ticks) }
    this.fresh()
    this.port.onmessage = ({ data }) => this.hear(data)
  }

  /// A message: from the page, or straight from the world's worker by the line
  /// the page hands over (so that a page that is busy drawing holds nothing up).
  hear(data) {
    if (data.type === 'line') { data.port.onmessage = ({ data }) => this.hear(data) }
    else if (data.type === 'packets') { this.packets++; this.bytes += data.buf.byteLength; if (data.speed >= 0) this.asked = data.speed > 0 ? data.speed : Infinity; this.enqueue(new DataView(data.buf), data.ms, data.ticks) }
    else if (data.type === 'volume') { this.volume = data.v >= 0 ? Math.min(data.v, 1) : 0; if (this.quiet) this.playing = this.volume }
    // The world stands still: the player paused it (the page says so), or its
    // worker is busy with something else. Only then does what goes on stop.
    else if (data.type === 'paused') this.paused = !!data.paused
    else if (data.type === 'busy') this.busy = !!data.busy
    // The world stopped being heard (sound off, or another world): forget it.
    else if (data.type === 'reset') { this.forget() }
    else if (data.type === 'turns') { this.turns = data.turns & 3; for (const v of this.cont.values()) v.panT = this.panOf(v.from) }
  }

  /// Nothing rings on. (Each room starts its hops at another sample, so that they don't all
  /// turn at once.)
  hush() { this.rooms.forEach((q, k) => { q.left = 0; q.into = 0; q.at = 128 * k }) }

  forget() {
    this.queue.length = 0; this.due.length = 0; this.now = null
    this.trans.length = 0; this.knocks.length = 0; this.snaps.length = 0; this.singers.length = 0
    for (const f of this.flaps) f.left = 0
    this.hush()
    this.cont.clear(); this.gust = new Gust(); this.clock = new Clock()
  }

  /// Play a little of everything into nowhere. The browser compiles this code
  /// as it runs, and the first blocks of real sound came late for it, which is
  /// heard as clicks; here nothing is playing yet.
  warm(ticks) {
    const out = [[new Float32Array(128), new Float32Array(128)]]
    // (Every number with a fraction, and every way a tick can go: the compiled
    // code is thrown away when something of a new kind turns up.)
    const bands = [8, 7, 6, 5, 4, 3, 2, 1].map(v => v * 100000.7)
    this.warming = true
    const record = (kind, flags, k, more) => ({ kind, flags, k, more: k % 2 ? [300.5, k % 4 === 1 ? 9000.5 : 15000.5, 750.5, 800.5, 780.5, ...more] : more })
    for (let t = 0; t < ticks; t++) {
      const recs = [record(0, 8, 1, [2.3, 300.5]), record(2, 0, 2, []), record(9, 0, 3, []), record(6, 32, 4, [300.5, 1.1]), record(6, 32, 5, [40.5, 0.2]), record(3, 34, 6, [900.5, 20000.5]), record(11, 32, 60, [900.5, 20000.5]), record(12, 32, 61, [22.5, 0.5])]
      if (t % 8 < 5) {
        const m = [150.5, t % 3 ? 1200.5 : 0, 200.5, 1000, 30000.5, 20000.5, 3000.5, 500.5, 1500.5, 2500.5, 3500.5]
        recs.push(record(14, 128, 62, [[7], 0.5, [t >> 3], [t % 8], [1], ...m, ...m, ...m, ...m, ...m, ...m]))
      }
      for (let k = 0; k < 12; k++) recs.push(record(3, 32, 7 + 3 * k, [50.3 * (k + 1), 20000.5]))
      if (t % 2) {
        const modes = [], ring = Array(12).fill(100000.7), blow = at => [at, 700.5, 100000.7, 4000.5, 900.5, 100000.7, ...ring]
        for (let k = 0; k < 12; k++) modes.push(200.3 * (k + 1), 60.5)
        recs.push(record(4, 1 | 4 | 64, 20, [[12], [2], ...modes, ...blow(0), ...blow(30000), 5000.5, 100000.7, 60, 3000.5, 2000.5, 100000.7, 20, 3000.5]))
        recs.push(record(1, 1 | 16, 21, [1500.5, 900.5]), record(5, 1, 22, []), record(8, 1, 23, []))
      }
      const v = new DataView(new ArrayBuffer(recs.reduce((n, r) => n + 52 + 4 * r.more.length, 8)))
      v.setUint8(0, 83); v.setUint8(1, 1); v.setUint16(2, recs.length, true); v.setUint32(4, t, true)
      let p = 8
      for (const r of recs) {
        v.setUint8(p, r.kind); v.setUint8(p + 2, r.flags); v.setUint8(p + 3, r.k % 2 ? 4 : 0); v.setInt16(p + 4, 9 * r.k, true); v.setInt16(p + 6, 40 - r.k, true); v.setUint32(p + 16, r.k * 7919 + t, true)
        for (let b = 0; b < BANDS; b++) v.setFloat32(p + 20 + 4 * b, bands[b], true)
        p += 52
        for (const x of r.more) { if (Array.isArray(x)) v.setUint32(p, x[0], true); else v.setFloat32(p, x, true); p += 4 }
      }
      this.enqueue(v, t % 9 ? 50.5 : 120.5)
      // Packets late, then several at once.
      if (t % 10 > 5 && t % 10 < 9) continue
      this.volume = t % 7 === 3 ? 0.7 : 1
      this.paused = t === 20
      for (let k = 0; k < WARM_BLOCKS + (t % 10 === 5 ? 60 : 0); k++) this.process([], out)
    }
    this.warming = false
  }

  fresh() {
    this.warming = false
    this.banks = [0, 1, 2].map(k => new Bank(sampleRate, 0x5eed0000 + k * 977))
    this.cont = new Map() // key -> { bank, gain[], target[], pan, panT, quiet }
    this.trans = []
    this.knocks = []
    this.snaps = []
    this.singers = []
    this.rooms ??= Array.from({ length: ROOMS }, () => new Room())
    this.hush()
    this.flaps = Array.from({ length: 256 }, () => ({ room: 0, part: 0, left: 0, c: 1, s: 0, cw: 0, sw: 0, a: 0, fade: 0, gl: 0, gr: 0 }))
    this.flapAt = 0
    this.touch = { f: 0, a: 0 }
    this.queue = [] // ticks still to be played, oldest first: { n (ticks in one), lasting, singles }
    this.now = null // the one being played
    this.at = 0 // how far into it, ticks
    this.due = [] // single sounds the world's clock hasn't got to: { at, h }
    this.world = 0 // ticks played in all
    this.clock = new Clock()
    this.idle = 0 // samples since the last look with the world standing still
    this.perTick = Math.round(sampleRate / TICKS_PER_S)
    this.volume = 1 // as asked
    this.playing = 1 // as played: follows over 10 ms, so a change doesn't click
    this.quiet = true // the last block was silent
    this.gust = new Gust()
    this.paused = false
    this.busy = false
    this.asked = 1 // the speed the player chose
    this.singles = 1 // how much of what is over in a moment is played (see FASTEST)
    this.packets = 0
    this.fireVoices = 0
    this.bytes = 0
    this.processed = 0
    this.rms = 0
    this.turns = 0 // the camera's quarter-turns, for panning
  }

  /// `ms`: how long these `ticks` took, in all (at a fast speed the first of
  /// them may have been dropped on the way).
  enqueue(v, ms, ticks) {
    let p = 0, came = 0
    while (p + 8 <= v.byteLength) {
      if (v.getUint8(p) !== 83 /* 'S' */ || v.getUint8(p + 1) !== 1) break
      const count = v.getUint16(p + 2, true)
      p += 8
      const voices = []
      for (let i = 0; i < count && p + 52 <= v.byteLength; i++) {
        const bands = new Float32Array(BANDS)
        // (A level that isn't a number would stay in the sound for ever.)
        for (let b = 0; b < BANDS; b++) { const e = v.getFloat32(p + 20 + 4 * b, true); bands[b] = e >= 0 && e < 1e30 ? e : 0 }
        voices.push({
          kind: v.getUint8(p), material: v.getUint8(p + 1),
          transient: (v.getUint8(p + 2) & 1) !== 0, diffuse: (v.getUint8(p + 2) & 2) !== 0,
          dx: v.getInt16(p + 4, true), dy: v.getInt16(p + 6, true), dz: v.getInt16(p + 8, true),
          place: v.getUint16(p + 10, true) * 10 / TICK_US, delayUs: Math.max(v.getUint32(p + 12, true) - v.getUint16(p + 10, true) * 10, 0), seed: v.getUint32(p + 16, true), bands, strike: null, how: null, sung: null, around: null,
        })
        // Fire's own voices (roar, crackle) heard so far: the page's tests
        // check the fire is heard, not merely some sound (bug 192).
        if (voices[voices.length - 1].kind <= 1) this.fireVoices++
        const flags = v.getUint8(p + 2), struck = (flags & 4) !== 0, words = (v.getUint8(p + 3) & 1) !== 0, mumbled = (v.getUint8(p + 3) & 2) !== 0, around = (v.getUint8(p + 3) & 4) !== 0
        p += 52
        // Cut short, or not one of ours: neither this voice nor what follows can be read.
        const stop = () => { voices.pop(); p = v.byteLength }
        if (around) {
          if (p + 20 > v.byteLength) { stop(); break }
          // How much goes round there, how long between one thing and the next, and how much
          // is kept of the lows, the middle and the highs.
          const a = [1e4, 1e5, 1000, 1000, 1000].map((most, k) => sane(v.getFloat32(p + 4 * k, true), most))
          if (a[0] > 0 && a[1] >= 100) voices[voices.length - 1].around = a
          p += 20
        }
        if (flags & 56) {
          if (p + 8 > v.byteLength) { stop(); break }
          voices[voices.length - 1].how = [sane(v.getFloat32(p, true), 1e12), Math.max(sane(v.getFloat32(p + 4, true), 1e6), 0.01)]
          p += 8
        }
        if (flags & 128) {
          if (p + 20 > v.byteLength) { stop(); break }
          const told = v.getUint32(p + 16, true), over = told === 0xffffffff, n = over ? 0 : told, all = n ? n * LOOKS + 1 : 0, each = mumbled ? 16 + PARTS : 4 * MOMENT, head = mumbled ? 64 : 20
          if (n > MOST_TOLD || p + head + each * all > v.byteLength) { stop(); break }
          // In the units played: m³/s, Hz, shares, and amplitudes; nothing a throat can't do.
          const at = p + head, read = k => {
            const i = k % MOMENT, y = sane(v.getFloat32(at + 4 * k, true), i === 1 ? 4e4 : i === 4 || i === 5 ? 1e10 : 2e4)
            return i === 0 ? y * 1e-6 : i === 1 ? y / 10 : i < 4 ? Math.min(Math.max(y / 1000, i === 2 ? 0.02 : 0), 1) : i < 6 ? ampOf(y / (4 * Math.PI)) : y
          }
          const MOST = [15000, 1000, 24000, 1000], frame = (j, i) => i < 4 ? sane(v.getFloat32(at + each * j + 4 * i, true), MOST[i]) : v.getUint8(at + each * j + 12 + i)
          const lines = Array.from({ length: n }, (_, t) => mumbled ? { said: Float32Array.from({ length: (LOOKS + 1) * FRAME }, (_, k) => frame(t * LOOKS + Math.floor(k / FRAME), k % FRAME)) } : Float64Array.from({ length: (LOOKS + 1) * MOMENT }, (_, k) => read(t * LOOKS * MOMENT + k)))
          voices[voices.length - 1].sung = { who: v.getUint32(p, true), near: sane(v.getFloat32(p + 4, true), 4), began: v.getUint32(p + 8, true), from: v.getUint32(p + 12, true), words, over, lines, way: mumbled ? Array.from({ length: 11 }, (_, k) => sane(v.getFloat32(p + 20 + 4 * k, true), k < 8 ? 1000 : 1e5)) : null }
          p += head + each * all
        }
        if (struck) {
          if (p + 8 > v.byteLength) { stop(); break }
          const n = v.getUint32(p, true), m = v.getUint32(p + 4, true), modes = [], blows = []
          p += 8
          if (n > MOST_MODES || m > MOST_BLOWS || p + 8 * n + m * (24 + 4 * n + (flags & 64 ? 16 : 0)) > v.byteLength) { stop(); break }
          const f = (most = 1e30) => { const x = v.getFloat32(p, true); p += 4; return sane(x, most) }
          for (let k = 0; k < n; k++) modes.push({ hz: f(), rate: f() })
          for (let j = 0; j < m; j++) {
            const b = { after: f(LONGEST_US), click: { us: f(LONGEST_US), pj: f() }, thump: { us: f(LONGEST_US), rise: f(LONGEST_US), pj: f() }, ring: [] }
            for (let k = 0; k < n; k++) b.ring.push(f())
            blows.push(b)
          }
          if (flags & 64) for (const b of blows) b.crunch = { us: f(LONGEST_US), pj: f(), n: f(1e6), hz: f(1e6) }
          voices[voices.length - 1].strike = { modes, blows }
        }
      }
      this.queue.push({ n: 1, lasting: voices.filter(h => !h.transient), singles: voices.filter(h => h.transient).map(h => ({ at: h.place, h })) })
      came++
    }
    if (!came) return
    const all = Math.max(ticks || 0, came)
    this.clock.came(all, ms > 0 ? ms / 1000 : all / FULL, this.held())
    // Behind by a lot (the audio stood still, or the page kept them back): the
    // oldest are played as one, over as long as it takes to catch up. Each
    // single sound keeps its place among them; only of those more than two
    // seconds late in a world that keeps up are the oldest let go. Of each voice
    // just the last thing said is kept, in one piece, until it would be over by
    // now: so however long nothing is played, this stays small.
    if (this.queue.length > 6) {
      const old = this.queue.splice(0, this.queue.length - 3), one = { n: 0, lasting: old[old.length - 1].lasting.filter(h => !h.sung), singles: [], sung: new Map() }
      for (const t of old) {
        for (const s of t.singles) one.singles.push({ at: one.n + s.at, h: s.h })
        // (`at`: when it was begun to be told, and `to`: until when it lasts.)
        const say = (h, at) => {
          const { who, began, from, lines, over } = h.sung, was = one.sung.get(who), same = was && was.h.sung.began === began
          // (Broken off before any of it was played: never mind it.)
          if (over) { if (same && was.h.sung.lines.length) one.sung.delete(who); else one.sung.set(who, { h, at, to: at }); return }
          if (!same) { one.sung.set(who, { h, at, to: at + lines.length }); return }
          const now = was.h.sung
          was.h = { ...h, sung: { ...h.sung, from: now.lines.length ? now.from : from, lines: lines.length ? now.lines.concat(lines) : now.lines } }
          if (lines.length) was.to = at + lines.length
        }
        if (t.sung) for (const s of t.sung.values()) say(s.h, one.n + s.at)
        for (const h of t.lasting) if (h.sung) say(h, one.n)
        one.n += t.n
      }
      const most = Math.max(2 / this.clock.took[this.clock.took.length - 1], 6)
      if (one.n > most) {
        const skip = one.n - most
        one.n = most
        one.singles = one.singles.filter(s => (s.at -= skip) >= 0)
        for (const [who, s] of one.sung) { s.at -= skip; if ((s.to -= skip) < 0) one.sung.delete(who) }
      }
      this.queue.unshift(one)
    }
  }

  /// Ticks that have come and are still to be played.
  held() { let n = this.now ? this.now.n - this.at : 0; for (const t of this.queue) n += t.n; return n }

  /// The world goes on by `step` ticks in the next `n` samples.
  go(step, n) {
    const from = this.world, per = step / n
    for (let left = step; ;) {
      if (!this.now) {
        if (!this.queue.length) break
        this.now = this.queue.shift()
        this.at = 0
        const start = this.world
        for (const s of this.now.singles) this.due.push({ at: start + s.at, h: s.h })
        this.tick(this.now.sung ? this.now.lasting.concat([...this.now.sung.values()].map(s => s.h)) : this.now.lasting, this.now.n)
      }
      const some = Math.min(left, this.now.n - this.at)
      this.glide(some)
      this.at += some; this.world += some; left -= some
      if (this.at < this.now.n - 1e-9) break
      this.now = null
      if (left <= 0) break
    }
    // Single sounds whose time has come, each at its own sample.
    if (!this.due.length) return per
    let keep = 0
    for (const d of this.due) {
      if (d.at < this.world || (d.at === from && step > 0)) { if (this.singlesTo() > 0) this.spawn(d.h, per > 0 ? Math.round(Math.min(Math.max((d.at - from) / per, 0), n)) : 0) } else this.due[keep++] = d
    }
    this.due.length = keep
    return per
  }

  /// What goes on glides to the tick's level while the tick lasts, all but the
  /// 50 ms that its loudness follows by anyway.
  glide(some) {
    const end = this.now.n - this.clock.rate * (1 / TICKS_PER_S), left = Math.max(end - this.at, 0), part = left <= some ? 1 : some / left
    for (const v of this.cont.values()) for (let b = 0; b < BANDS; b++) v.aim[b] += (v.target[b] - v.aim[b]) * part
  }

  singlesTo() { return Math.min(Math.max(FASTEST + 1 - Math.min(this.asked, this.clock.speed()), 0), 1) }

  /// What goes on in a tick (or in the last of `n` played as one).
  tick(voices, n = 1) {
    for (const v of this.cont.values()) { v.target.fill(0); v.quiet++ }
    let open = 1
    for (let k = 0; k < Math.min(n, 40); k++) open = this.gust.tick(totalOf(voices, WIND_OPEN))
    for (const h of voices) {
      if (h.sung) {
        const pan = this.panOf(h)
        let v = this.singers.find(v => v.who === h.sung.who)
        if (!v && h.sung.over) continue
        if (!v) { v = new Singer(h.sung.who, pan); v.wait = Math.round(h.delayUs * sampleRate / 1e6); v.gain = h.sung.near; [v.gl, v.gr] = panGains(pan); v.goes = this.goes(h); this.singers.push(v) }
        v.tell(h.sung)
        if (h.sung.way) { v.mutter.loses(h.sung.way.slice(0, 8)); v.below.is(h.sung.way[8], h.sung.way[9], h.sung.way[10]) }
        if (!h.sung.over) { v.gainT = h.sung.near; v.panT = pan; v.from = h; this.aim(v.goes, h); v.loud = Math.max(0.8 * v.loud, h.bands.reduce((a, b) => a + b, 0)) }
        continue
      }
      const level = h.kind === WIND_OPEN ? open : 1
      const key = `${h.kind},${h.material},${h.diffuse ? 1 : 0},${h.dx >> 3},${h.dy >> 3},${h.dz >> 3}`
      let v = this.cont.get(key)
      const pan = this.panOf(h)
      if (!v) { v = { bank: this.cont.size % 3, gain: new Float32Array(BANDS), target: new Float32Array(BANDS), aim: new Float32Array(BANDS), from: h, pan, panT: pan, gl: 0, gr: 0, quiet: 0, goes: this.goes(h), creature: h.kind === BRUSH || h.kind === WING, puff: null, end: null, brush: null, stir: null, beat: null }; [v.gl, v.gr] = panGains(pan); this.cont.set(key, v) }
      v.quiet = 0
      v.panT = pan
      this.aim(v.goes, h)
      v.from = h
      if (h.how) {
        const seed = 0x517cc1 + this.cont.size, again = old => v.target.some(g => g > 0) ? old + h.how[0] : h.how[0]
        if (h.kind === WIND_VEG || h.kind === BRUSH) {
          if (v.brush) { v.brush.touches = again(v.brush.touches); v.brush.slide = h.how[1] * 1e-6 } else v.brush = new Brush(h.how[0], h.how[1], seed)
        } else if (h.kind === WATER) {
          if (v.stir) v.stir.touches = again(v.stir.touches); else v.stir = new Rustle(h.how[0], h.how[1], seed)
        } else if (h.kind === WING) {
          if (v.beat) v.beat.hz = h.how[0]; else v.beat = new Beat(h.how[0])
        // What is heard of a flame is hundreds of eddies, each at its own time:
        // together they hardly waver. Two low-passes end it where the smallest do.
        } else {
          if (!v.puff) { v.puff = new Wander(h.how[0], 0.2, seed); v.end = pair(sampleRate, 100) }
          v.puff.hz = h.how[0]
          for (const q of v.end) q.low(sampleRate, 1.4 * h.how[1])
        }
      }
      for (let b = 0; b < BANDS; b++) {
        const a = ampOf(h.bands[b]) * level
        v.target[b] = Math.sqrt(v.target[b] * v.target[b] + a * a)
      }
    }
    // (Of many who talk at once only the loudest can be made out.)
    if (this.singers.length > MUMBLERS) {
      const loud = this.singers.filter(v => v.said.some(l => l.words)).sort((a, b) => b.loud - a.loud || a.who - b.who)
      loud.forEach((v, n) => { v.mutter.drowned = n >= MUMBLERS })
    } else for (const v of this.singers) v.mutter.drowned = false
    for (const [k, v] of this.cont) if (v.quiet >= 10 && !v.gain.some(g => g > 1e-6)) this.cont.delete(k)
  }

  /// The room that is most like what stands round this sound; or, if none is, one that
  /// is silent, made like it.
  room(h) {
    let near = 0, by = Infinity, free = -1
    for (let k = 0; k < ROOMS; k++) {
      const u = this.rooms[k].unlike(h.around)
      if (u < by) { by = u; near = k }
      if (free < 0 && this.rooms[k].left <= 0) free = k
    }
    if (by <= 1) { this.rooms[near].like(h.around); return near }
    if (free < 0) return near
    this.rooms[free].is(h.around)
    return free
  }
  goes(h) { return h.around ? new Goes(this.room(h), h.around[0] / 1000) : new Goes(0, 0) }
  aim(g, h) { if (h.around) { g.to = this.room(h); g.aim = h.around[0] / 1000 } else g.aim = 0 }

  /// A single sound begins `late` samples from now, and as much later as it takes
  /// to get here.
  spawn(h, late) {
    const wait = late + Math.round(h.delayUs * sampleRate / 1e6)
    if (h.strike) {
      if (this.knocks.length >= 24) this.knocks.shift()
      const k = new Knock(h, this.panOf(h))
      k.wait = wait; k.goes = this.goes(h)
      this.knocks.push(k)
      return
    }
    let total = 0
    for (let b = 0; b < BANDS; b++) total += h.bands[b]
    if (total <= 0) return
    if (h.how) {
      if (this.snaps.length >= 24) this.snaps.shift()
      const k = new Snap(h, this.panOf(h), total)
      k.wait = wait; k.goes = this.goes(h)
      this.snaps.push(k)
      return
    }
    const vary = 0.8 + (h.seed % 97) / 240
    let tau = 0.05
    const modes = []
    const mode = (f, mtau, a, glide) => modes.push({ ph: 0, step: 2 * Math.PI * Math.min(f * vary, 0.45 * sampleRate) / sampleRate, dec: Math.exp(-1 / (mtau * sampleRate)), a, glide })
    if (h.kind === BREAK) tau = 0.004 * vary
    else if (h.kind === BUBBLE) { tau = 0.02; mode(900 + (h.seed % 1700), 0.015, ampOf(total / 0.02), 1 + 10 / sampleRate) }
    const amp = ampOf(total / tau) * 1.4
    if (amp < 2e-5) return
    let num = 0
    for (let b = 0; b < BANDS; b++) num += h.bands[b] * Math.log(BAND_HZ[b])
    const fc = Math.min(Math.max(Math.exp(num / total), 50), 0.45 * sampleRate)
    const len = Math.round(tau * 5 * sampleRate)
    this.trans.push({
      wait, left: len, len,
      decay: Math.exp(-1 / (tau * sampleRate)), env: 1, amp: amp * noiseLevel(sampleRate, fc, 1), gl: 0, gr: 0,
      noise: new Noise(h.seed || 0x9e3779b9), bp: new Bp(sampleRate, fc, 1), modes,
    })
    const t = this.trans[this.trans.length - 1]
    ;[t.gl, t.gr] = panGains(this.panOf(h))
    t.goes = this.goes(h)
    if (this.trans.length > ONE_SHOTS) this.trans.shift()
  }

  /// Left–right from the camera's view: the world offset turned by the
  /// camera's quarter-turns, then the isometric screen's horizontal
  /// (x − y). The page sends `turns` with the screen it shows.
  panOf(h) {
    let x = h.dx, y = h.dy
    for (let k = 0; k < this.turns; k++) { const t = x; x = -y; y = t }
    const r = Math.hypot(x, y)
    return r < 1 ? 0 : Math.max(-1, Math.min(1, (x - y) / (r * Math.SQRT2))) * 0.8
  }

  process(_inputs, outputs) {
    const L = outputs[0][0], R = outputs[0][1] ?? outputs[0][0]
    const ease = 1 / this.perTick
    const step = 100 / sampleRate // full to silent in 10 ms
    let sq = 0, heard = 0
    // The world's clock goes on with the ticks that have come.
    const still = this.paused || this.busy, held = this.held()
    const pace = this.go(this.clock.go(L.length / sampleRate, held, still), L.length)
    if (still && held <= 1e-9) {
      // It stands still: what went on fades, and nothing more comes.
      this.idle += L.length
      if (this.idle >= this.perTick) { this.idle = 0; this.tick([]) }
      for (const v of this.cont.values()) v.aim.fill(0)
    } else this.idle = this.perTick
    for (const v of this.singers) v.still = still && held <= 1e-9
    // Wings beat as slowly as they are seen to: at their own rate while the world
    // about keeps up, whatever the odd tick took.
    const speed = this.clock.speed(), beat = (speed > 0.8 && speed < 1.25 ? 1 : Math.min(speed, FASTEST)) / this.perTick
    // (The sides follow over 50 ms.)
    const turn = 1 - 0.5 ** (L.length / this.perTick), some = this.singlesTo(), fade = 1 / (0.05 * sampleRate)
    for (const v of this.cont.values()) if (Math.abs(v.panT - v.pan) > 1e-4) { v.pan += (v.panT - v.pan) * turn; [v.gl, v.gr] = panGains(v.pan) }
    for (const v of this.singers) if (Math.abs(v.panT - v.pan) > 1e-4) { v.pan += (v.panT - v.pan) * turn; [v.gl, v.gr] = panGains(v.pan) }
    const rooms = this.rooms
    for (let i = 0; i < L.length; i++) {
      if (this.singles !== some) this.singles += Math.max(-fade, Math.min(fade, some - this.singles))
      for (const bank of this.banks) bank.step()
      let l = 0, r = 0
      for (const v of this.cont.values()) {
        let s = 0
        const bank = this.banks[v.bank]
        for (let b = 0; b < BANDS; b++) {
          v.gain[b] += (v.aim[b] - v.gain[b]) * ease
          s += v.gain[b] * bank.out[b]
        }
        if (v.puff) s = v.end[1].run(v.end[0].run(s)) * v.puff.step()
        if (v.brush) s *= v.brush.step()
        if (v.beat) s *= v.beat.step(beat)
        if (v.creature) s *= this.singles
        if (v.stir) {
          s = 0
          if (v.stir.step(v.gain, this.touch)) {
            // The oldest of a fixed pool: nothing is allocated here.
            const k = this.flaps[this.flapAt], w = 2 * Math.PI * this.touch.f / sampleRate
            this.flapAt = (this.flapAt + 1) % this.flaps.length
            k.left = Math.floor(6 / v.stir.fade * sampleRate / this.touch.f) + 1; k.c = 1; k.s = 0; k.cw = Math.cos(w); k.sw = Math.sin(w)
            k.a = this.touch.a; k.fade = Math.exp(-v.stir.fade * this.touch.f / sampleRate); k.gl = v.gl; k.gr = v.gr; k.room = v.goes.room; k.part = v.goes.part
          }
        }
        l += s * v.gl; r += s * v.gr
        v.goes.step(ease); rooms[v.goes.room].into += s * v.goes.part
      }
      for (let j = 0; j < this.singers.length; j++) {
        const v = this.singers[j]
        // (It is late by the way it has come, once.)
        if (v.wait > 0) { v.wait--; continue }
        v.gain += (v.gainT - v.gain) * ease
        const s = v.below.step(v.step() * v.gain * this.singles, ease)
        l += s * v.gl; r += s * v.gr
        v.goes.step(ease); rooms[v.goes.room].into += s * v.goes.part
      }
      // Retire spent one-shots in place (filter() would allocate an array
      // per sample on the audio thread — review): compact with a write
      // index, as the Rust side's retain does.
      let keep = 0
      for (let k = 0; k < this.trans.length; k++) {
        const t = this.trans[k]
        if (t.wait > 0) { t.wait--; this.trans[keep++] = t; continue }
        if (t.left === 0) continue
        t.left--
        t.env *= t.decay
        let s = t.bp.run(t.noise.next()) * t.env * t.amp
        for (const m of t.modes) { s += Math.sin(m.ph) * m.a; m.a *= m.dec; m.ph += m.step; m.step *= m.glide }
        const age = t.len - t.left
        if (age < 24) s *= age / 24
        s *= this.singles
        l += s * t.gl; r += s * t.gr
        rooms[t.goes.room].into += s * t.goes.part
        this.trans[keep++] = t
      }
      this.trans.length = keep
      keep = 0
      for (let j = 0; j < this.knocks.length; j++) {
        const k = this.knocks[j]
        if (k.wait > 0) { k.wait--; this.knocks[keep++] = k; continue }
        if (k.over()) continue
        const s = k.step(pace) * this.singles
        l += s * k.gl; r += s * k.gr
        rooms[k.goes.room].into += s * k.goes.part
        this.knocks[keep++] = k
      }
      this.knocks.length = keep
      for (let j = 0; j < this.flaps.length; j++) {
        const k = this.flaps[j]
        if (k.left <= 0) continue
        k.left--
        const c = k.c * k.cw - k.s * k.sw
        k.s = k.c * k.sw + k.s * k.cw; k.c = c
        l += k.s * k.a * k.gl; r += k.s * k.a * k.gr
        rooms[k.room].into += k.s * k.a * k.part
        k.a *= k.fade
      }
      keep = 0
      for (let j = 0; j < this.snaps.length; j++) {
        const k = this.snaps[j]
        if (k.wait > 0) { k.wait--; this.snaps[keep++] = k; continue }
        if (k.age >= k.len) continue
        const s = k.step() * this.singles
        l += s * k.gl; r += s * k.gr
        rooms[k.goes.room].into += s * k.goes.part
        this.snaps[keep++] = k
      }
      this.snaps.length = keep
      for (const q of rooms) { q.step(); l += q.l; r += q.r }
      if (this.playing !== this.volume) this.playing += Math.max(-step, Math.min(step, this.volume - this.playing))
      L[i] = soft(l * this.playing)
      R[i] = soft(r * this.playing)
      sq += L[i] * L[i] + R[i] * R[i]
      heard += l * l + r * r
    }
    // (Nothing said for a fifth of a second: they are forgotten, until they are heard again.)
    if (this.singers.length) this.singers = this.singers.filter(v => v.dry < 4 || v.said.some(l => v.left(l) > 0))
    this.processed += L.length
    // Nothing sounding, whatever the volume: muted, the sound still goes on
    // underneath, and an unmute must ramp up over it, not jump (bug 189's
    // click check, 2 Jan: a 0-to-full jump at the unmute).
    this.quiet = heard === 0
    this.rms = Math.sqrt(sq / (2 * L.length))
    // A heartbeat for the page (and its tests): frames done and the block's level.
    if ((this.processed % (this.perTick * 4)) < L.length) this.port.postMessage({ type: this.warming ? 'warm' : 'level', processed: this.processed, rms: this.rms, queued: this.queue.length, packets: this.packets, bytes: this.bytes, fire: this.fireVoices })
    return true
  }
}

registerProcessor('fv-sound', Processor)

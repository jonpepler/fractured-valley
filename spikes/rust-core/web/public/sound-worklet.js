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
//  - rain is its drops one by one: a leaf's flap, a pat, or the ring of the
//    bubble a drop traps;
//  - a pop is a pocket of gas let go from wood, its air ringing as it empties;
//  - other transients (bubbles) are short enveloped bursts.
// Full scale is pinned to 100 dB SPL: amplitude = sqrt(I pW/m²) × 1e-5.
// This file mirrors fv-sound/src/synth.rs; keep the two in step.

const BANDS = 8
const BAND_HZ = [63, 125, 250, 500, 1000, 2000, 4000, 8000]
const TICKS_PER_S = 20
// Kinds (fv-sound event::Kind).
const WIND_OPEN = 2, WIND_VEG = 3, BREAK = 5, WATER = 6, BUBBLE = 8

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

// The engine's gusts are drawn afresh every two seconds and hold their level
// between; here the level follows over about a second (two easings of 0.4 s),
// as synth.rs `Gust` does.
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
const MOST_MODES = 64, MOST_BLOWS = 64, LONGEST_US = 1e6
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

// A landing: the struck piece's own modes, each a decaying sine struck again by
// every blow, and the pushes of the air (synth.rs's Knock). The worker works
// out every number.
class Knock {
  constructor(h, pan) {
    let slowest = 1e9, end = 0
    const { modes, blows } = h.strike, heard = modes.map((_, k) => k).filter(k => modes[k].hz < 0.45 * sampleRate)
    this.modes = heard.map(k => {
      const rate = Math.max(modes[k].rate, 1), w = 2 * Math.PI * modes[k].hz / sampleRate
      slowest = Math.min(slowest, rate)
      return { cw: Math.cos(w), sw: Math.sin(w), c: 1, s: 0, a: 0, dec: Math.exp(-0.5 * rate / sampleRate) }
    })
    const thuds = blows.map(b => thud(b.thump))
    this.blows = blows.map((b, i) => {
      const at = Math.floor(b.after * 1e-6 * sampleRate), n = Math.max(b.click.us, 1) * 1e-6 * sampleRate
      end = Math.max(end, at + Math.max(thuds[i].length, Math.floor(n) + 1))
      return { at, n: Math.max(n, 1), add: heard.map(k => { const a = ampOf(b.ring[k] * Math.max(modes[k].rate, 1)); return 2 * a * a }) }
    })
    this.push = new Float32Array(end)
    blows.forEach((b, i) => {
      const { at } = this.blows[i], t = Math.max(b.click.us, 1) * 1e-6, n = t * sampleRate, amp = ampOf(b.click.pj / t) * Math.SQRT2
      for (let k = 0; k < thuds[i].length; k++) this.push[at + k] += thuds[i][k]
      for (let k = 0; k < Math.floor(n); k++) this.push[at + k] += amp * Math.sin(2 * Math.PI * k / n)
    })
    this.wait = Math.round(h.delayUs * sampleRate / 1e6)
    this.pan = pan
    this.age = 0
    const last = this.blows.length ? this.blows[this.blows.length - 1] : { at: 0, n: 0 }
    this.left = Math.max(Math.floor(last.at + last.n + (this.modes.length ? Math.min(18 / slowest, 4) * sampleRate : 0)), end) + 1
  }
  step() {
    for (const b of this.blows) {
      if (this.age < b.at) break
      const x = (this.age - b.at) / b.n
      if (x >= 1) continue
      const more = 6 * x * (1 - x) / b.n
      for (let k = 0; k < this.modes.length; k++) { const m = this.modes[k]; m.a = Math.sqrt(m.a * m.a + b.add[k] * more) }
    }
    let s = 0
    for (let k = 0; k < this.modes.length; k++) {
      const m = this.modes[k], c = m.c * m.cw - m.s * m.sw
      m.s = m.c * m.sw + m.s * m.cw; m.c = c
      s += m.s * m.a
      m.a *= m.dec
    }
    if (this.age < this.push.length) s += this.push[this.age]
    this.age++
    this.left--
    return s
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
    this.wait = Math.round(h.delayUs * sampleRate / 1e6)
    this.pan = pan
    this.age = 0
    this.len = wave.length
  }
  step() { return this.wave[this.age++] }
}

class Processor extends AudioWorkletProcessor {
  constructor() {
    super()
    this.banks = [0, 1, 2].map(k => new Bank(sampleRate, 0x5eed0000 + k * 977))
    this.cont = new Map() // key -> { bank, gain[], target[], pan, panT, quiet }
    this.trans = []
    this.knocks = []
    this.snaps = []
    this.flaps = Array.from({ length: 256 }, () => ({ left: 0, c: 1, s: 0, cw: 0, sw: 0, a: 0, fade: 0, gl: 0, gr: 0 }))
    this.flapAt = 0
    this.touch = { f: 0, a: 0 }
    this.queue = [] // decoded tick packets, oldest first
    this.frames = 0 // into the current tick
    this.perTick = Math.round(sampleRate / TICKS_PER_S)
    this.volume = 1 // as asked
    this.playing = 1 // as played: follows over 10 ms, so a change doesn't click
    this.quiet = true // the last block was silent
    this.gusts = [new Gust(), new Gust()]
    this.paused = false
    this.gap = 1 // the longest lately between two packets, in ticks' worth of time
    this.processed = 0
    this.rms = 0
    this.dry = 0 // tick boundaries passed with no packet
    this.turns = 0 // the camera's quarter-turns, for panning
    this.port.onmessage = ({ data }) => {
      if (data.type === 'packets') this.enqueue(new DataView(data.buf))
      else if (data.type === 'volume') { this.volume = data.v >= 0 ? Math.min(data.v, 1) : 0; if (this.quiet) this.playing = this.volume }
      else if (data.type === 'paused') this.paused = !!data.paused
      // The world stopped being heard (sound off, or another world): forget it.
      else if (data.type === 'reset') { this.queue.length = 0; this.trans.length = 0; this.knocks.length = 0; this.snaps.length = 0; for (const f of this.flaps) f.left = 0; this.cont.clear(); this.gusts = [new Gust(), new Gust()] }
      else if (data.type === 'turns') this.turns = data.turns & 3
    }
  }

  enqueue(v) {
    let p = 0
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
          delayUs: v.getUint32(p + 12, true), seed: v.getUint32(p + 16, true), bands, strike: null, how: null,
        })
        const flags = v.getUint8(p + 2), struck = (flags & 4) !== 0
        p += 52
        // Cut short, or not one of ours: neither this voice nor what follows can be read.
        const stop = () => { voices.pop(); p = v.byteLength }
        if (flags & 56) {
          if (p + 8 > v.byteLength) { stop(); break }
          voices[voices.length - 1].how = [sane(v.getFloat32(p, true), 1e12), Math.max(sane(v.getFloat32(p + 4, true), 1e6), 0.01)]
          p += 8
        }
        if (struck) {
          if (p + 8 > v.byteLength) { stop(); break }
          const n = v.getUint32(p, true), m = v.getUint32(p + 4, true), modes = [], blows = []
          p += 8
          if (n > MOST_MODES || m > MOST_BLOWS || p + 8 * n + m * (24 + 4 * n) > v.byteLength) { stop(); break }
          const f = (most = 1e30) => { const x = v.getFloat32(p, true); p += 4; return sane(x, most) }
          for (let k = 0; k < n; k++) modes.push({ hz: f(), rate: f() })
          for (let j = 0; j < m; j++) {
            const b = { after: f(LONGEST_US), click: { us: f(LONGEST_US), pj: f() }, thump: { us: f(LONGEST_US), rise: f(LONGEST_US), pj: f() }, ring: [] }
            for (let k = 0; k < n; k++) b.ring.push(f())
            blows.push(b)
          }
          voices[voices.length - 1].strike = { modes, blows }
        }
      }
      this.queue.push(voices)
    }
    // Behind by over 300 ms: skip ahead with the world. The skipped ticks'
    // knocks and pops still sound, with the next one played.
    if (this.queue.length > 6) {
      const shots = this.queue.splice(0, this.queue.length - 3).flat().filter(h => h.transient)
      this.queue[0] = this.queue[0].concat(shots.slice(-ONE_SHOTS))
    }
  }

  tick(voices) {
    for (const v of this.cont.values()) { v.target.fill(0); v.quiet++ }
    const open = this.gusts[0].tick(totalOf(voices, WIND_OPEN)), veg = this.gusts[1].tick(totalOf(voices, WIND_VEG))
    for (const h of voices) {
      if (h.transient) { this.spawn(h); continue }
      const level = h.kind === WIND_OPEN ? open : h.kind === WIND_VEG ? veg : 1
      const key = `${h.kind},${h.material},${h.diffuse ? 1 : 0},${h.dx >> 3},${h.dy >> 3},${h.dz >> 3}`
      let v = this.cont.get(key)
      const pan = this.panOf(h)
      if (!v) { v = { bank: this.cont.size % 3, gain: new Float32Array(BANDS), target: new Float32Array(BANDS), pan, panT: pan, gl: 0, gr: 0, quiet: 0, puff: null, end: null, brush: null, stir: null }; [v.gl, v.gr] = panGains(pan); this.cont.set(key, v) }
      v.quiet = 0
      v.panT = pan
      if (h.how) {
        const seed = 0x517cc1 + this.cont.size, again = old => v.target.some(g => g > 0) ? old + h.how[0] : h.how[0]
        if (h.kind === WIND_VEG) {
          if (v.brush) { v.brush.touches = again(v.brush.touches); v.brush.slide = h.how[1] * 1e-6 } else v.brush = new Brush(h.how[0], h.how[1], seed)
        } else if (h.kind === WATER) {
          if (v.stir) v.stir.touches = again(v.stir.touches); else v.stir = new Rustle(h.how[0], h.how[1], seed)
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
    for (const [k, v] of this.cont) if (v.quiet >= 10 && !v.gain.some(g => g > 1e-6)) this.cont.delete(k)
  }

  spawn(h) {
    if (h.strike) {
      if (this.knocks.length >= 24) this.knocks.shift()
      this.knocks.push(new Knock(h, this.panOf(h)))
      return
    }
    let total = 0
    for (let b = 0; b < BANDS; b++) total += h.bands[b]
    if (total <= 0) return
    if (h.how) {
      if (this.snaps.length >= 24) this.snaps.shift()
      this.snaps.push(new Snap(h, this.panOf(h), total))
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
      wait: Math.round(h.delayUs * sampleRate / 1e6), left: len, len,
      decay: Math.exp(-1 / (tau * sampleRate)), env: 1, amp: amp * noiseLevel(sampleRate, fc, 1), gl: 0, gr: 0,
      noise: new Noise(h.seed || 0x9e3779b9), bp: new Bp(sampleRate, fc, 1), modes,
    })
    const t = this.trans[this.trans.length - 1]
    ;[t.gl, t.gr] = panGains(this.panOf(h))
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
    let sq = 0
    for (let i = 0; i < L.length; i++) {
      if (this.frames === 0) {
        if (this.queue.length) {
          this.gap = Math.min(Math.max(this.dry + 1, this.gap * 0.9), 20)
          this.dry = 0
          this.tick(this.queue.shift())
          // Packets come in bursts: more than two waiting is delay, so play
          // it off a tick at a time rather than carry it for good.
          if (this.queue.length > 2) this.tick(this.queue.shift())
        }
        // No packets: hold the sound for a little over the usual gap between
        // them (a slow world would pump otherwise), then ease to silence.
        // Paused: at once.
        else if (++this.dry >= (this.paused ? 1 : 2 * this.gap + 2)) this.tick([])
        for (const v of this.cont.values()) { v.pan += (v.panT - v.pan) * 0.5; [v.gl, v.gr] = panGains(v.pan) }
      }
      this.frames = (this.frames + 1) % this.perTick
      for (const bank of this.banks) bank.step()
      let l = 0, r = 0
      for (const v of this.cont.values()) {
        let s = 0
        const bank = this.banks[v.bank]
        for (let b = 0; b < BANDS; b++) {
          v.gain[b] += (v.target[b] - v.gain[b]) * ease
          s += v.gain[b] * bank.out[b]
        }
        if (v.puff) s = v.end[1].run(v.end[0].run(s)) * v.puff.step()
        if (v.brush) s *= v.brush.step()
        if (v.stir) {
          s = 0
          if (v.stir.step(v.gain, this.touch)) {
            // The oldest of a fixed pool: nothing is allocated here.
            const k = this.flaps[this.flapAt], w = 2 * Math.PI * this.touch.f / sampleRate
            this.flapAt = (this.flapAt + 1) % this.flaps.length
            k.left = Math.floor(6 / v.stir.fade * sampleRate / this.touch.f) + 1; k.c = 1; k.s = 0; k.cw = Math.cos(w); k.sw = Math.sin(w)
            k.a = this.touch.a; k.fade = Math.exp(-v.stir.fade * this.touch.f / sampleRate); k.gl = v.gl; k.gr = v.gr
          }
        }
        l += s * v.gl; r += s * v.gr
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
        l += s * t.gl; r += s * t.gr
        this.trans[keep++] = t
      }
      this.trans.length = keep
      keep = 0
      for (let j = 0; j < this.knocks.length; j++) {
        const k = this.knocks[j]
        if (k.wait > 0) { k.wait--; this.knocks[keep++] = k; continue }
        if (k.left <= 0) continue
        const s = k.step()
        const [gl, gr] = panGains(k.pan)
        l += s * gl; r += s * gr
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
        k.a *= k.fade
      }
      keep = 0
      for (let j = 0; j < this.snaps.length; j++) {
        const k = this.snaps[j]
        if (k.wait > 0) { k.wait--; this.snaps[keep++] = k; continue }
        if (k.age >= k.len) continue
        const s = k.step()
        const [gl, gr] = panGains(k.pan)
        l += s * gl; r += s * gr
        this.snaps[keep++] = k
      }
      this.snaps.length = keep
      if (this.playing !== this.volume) this.playing += Math.max(-step, Math.min(step, this.volume - this.playing))
      L[i] = soft(l * this.playing)
      R[i] = soft(r * this.playing)
      sq += L[i] * L[i] + R[i] * R[i]
    }
    this.processed += L.length
    this.quiet = sq === 0
    this.rms = Math.sqrt(sq / (2 * L.length))
    // A heartbeat for the page (and its tests): frames done and the block's level.
    if ((this.processed % (this.perTick * 4)) < L.length) this.port.postMessage({ type: 'level', processed: this.processed, rms: this.rms, queued: this.queue.length })
    return true
  }
}

registerProcessor('fv-sound', Processor)

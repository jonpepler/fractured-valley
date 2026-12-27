// The sandbox's sound, synthesised in an AudioWorklet: an
// early test (loudness, timing and place come from the simulation; the timbre
// is still a fixed table over filtered noise). The worker
// sends packets of "heard" voices the Rust side worked out (fv-wasm
// src/sound.rs encode_tick): per tick, up to a few dozen voices, each with
// octave-band levels at the listener. Everything here is synthesis — no
// recordings:
//  - continuous voices (fire roar, wind, rain patter, simmer) mix a shared
//    bank of octave band-passed white noise to each voice's levels;
//  - transients (crackle, knocks, cracks, bubbles) are short enveloped
//    band-passed bursts, with damped-sine modes where the material rings.
// Full scale is pinned to 100 dB SPL: amplitude = sqrt(I pW/m²) × 1e-5.
// This file mirrors fv-sound/src/synth.rs; keep the two in step.

const BANDS = 8
const BAND_HZ = [63, 125, 250, 500, 1000, 2000, 4000, 8000]
const TICKS_PER_S = 20
// Substances (fv-core substance ids) that ring on impact.
const STONE = 1, SOIL = 2, WOOD = 5, BRICK = 6, MORTAR = 7, IRON = 8, ORE = 9, KINDLING = 10
// Kinds (fv-sound event::Kind).
const FIRE_CRACKLE = 1, WIND_OPEN = 2, WIND_VEG = 3, IMPACT = 4, BREAK = 5, BUBBLE = 8

const ampOf = i => Math.sqrt(Math.max(i, 0)) * 1e-5

class Bp {
  constructor(sr, f, q) {
    const w = 2 * Math.PI * Math.min(f / sr, 0.49)
    const alpha = Math.sin(w) / (2 * q)
    const a0 = 1 + alpha
    this.b0 = alpha / a0; this.b2 = -alpha / a0
    this.a1 = -2 * Math.cos(w) / a0; this.a2 = (1 - alpha) / a0
    this.x1 = 0; this.x2 = 0; this.y1 = 0; this.y2 = 0
  }
  run(x) {
    const y = this.b0 * x + this.b2 * this.x2 - this.a1 * this.y1 - this.a2 * this.y2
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

class Bank {
  constructor(sr, seed) {
    this.noise = new Noise(seed)
    this.filters = BAND_HZ.map(f => new Bp(sr, f, 1.1))
    this.out = new Float32Array(BANDS)
  }
  step() {
    const n = this.noise.next()
    for (let b = 0; b < BANDS; b++) this.out[b] = this.filters[b].run(n) * 2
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

class Processor extends AudioWorkletProcessor {
  constructor() {
    super()
    this.banks = [0, 1, 2].map(k => new Bank(sampleRate, 0x5eed0000 + k * 977))
    this.cont = new Map() // key -> { bank, gain[], target[], pan, panT, quiet }
    this.trans = []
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
      else if (data.type === 'reset') { this.queue.length = 0; this.trans.length = 0; this.cont.clear(); this.gusts = [new Gust(), new Gust()] }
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
      for (let i = 0; i < count && p + 52 <= v.byteLength; i++, p += 52) {
        const bands = new Float32Array(BANDS)
        // (A level that isn't a number would stay in the sound for ever.)
        for (let b = 0; b < BANDS; b++) { const e = v.getFloat32(p + 20 + 4 * b, true); bands[b] = e >= 0 && e < 1e30 ? e : 0 }
        voices.push({
          kind: v.getUint8(p), material: v.getUint8(p + 1),
          transient: (v.getUint8(p + 2) & 1) !== 0, diffuse: (v.getUint8(p + 2) & 2) !== 0,
          dx: v.getInt16(p + 4, true), dy: v.getInt16(p + 6, true), dz: v.getInt16(p + 8, true),
          delayUs: v.getUint32(p + 12, true), seed: v.getUint32(p + 16, true), bands,
        })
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
      if (!v) { v = { bank: this.cont.size % 3, gain: new Float32Array(BANDS), target: new Float32Array(BANDS), pan, panT: pan, gl: 0, gr: 0, quiet: 0 }; [v.gl, v.gr] = panGains(pan); this.cont.set(key, v) }
      v.quiet = 0
      v.panT = pan
      for (let b = 0; b < BANDS; b++) {
        const a = ampOf(h.bands[b]) * level
        v.target[b] = Math.sqrt(v.target[b] * v.target[b] + a * a)
      }
    }
    for (const [k, v] of this.cont) if (v.quiet >= 10 && !v.gain.some(g => g > 1e-6)) this.cont.delete(k)
  }

  spawn(h) {
    let total = 0
    for (let b = 0; b < BANDS; b++) total += h.bands[b]
    if (total <= 0) return
    const vary = 0.8 + (h.seed % 97) / 240
    let tau = 0.05
    const modes = []
    const mode = (f, mtau, a, glide) => modes.push({ ph: 0, step: 2 * Math.PI * Math.min(f * vary, 0.45 * sampleRate) / sampleRate, dec: Math.exp(-1 / (mtau * sampleRate)), a, glide })
    const ringAmp = t => ampOf(total / t) * 0.7
    if (h.kind === FIRE_CRACKLE) tau = 0.006 * vary
    else if (h.kind === BUBBLE) { tau = 0.02; mode(900 + (h.seed % 1700), 0.015, ampOf(total / 0.02), 1 + 10 / sampleRate) }
    else if (h.kind === IMPACT || h.kind === BREAK) {
      const m = h.material
      if (m === STONE || m === BRICK || m === ORE || m === MORTAR) { tau = 0.05 * vary; mode(1900, 0.04, ringAmp(0.05), 1); mode(3100, 0.03, ringAmp(0.05) * 0.5, 1) }
      else if (m === IRON) { tau = 0.25 * vary; mode(1100, 0.25, ringAmp(0.25), 1); mode(2700, 0.18, ringAmp(0.25) * 0.6, 1) }
      else if (m === WOOD || m === KINDLING) { tau = 0.08 * vary; mode(240, 0.06, ringAmp(0.08) * 0.8, 1) }
      else if (m === SOIL) tau = 0.11 * vary
      else tau = 0.06 * vary
    }
    const amp = ampOf(total / tau) * 1.4
    if (amp < 2e-5) return
    let num = 0
    for (let b = 0; b < BANDS; b++) num += h.bands[b] * Math.log(BAND_HZ[b])
    const fc = Math.min(Math.max(Math.exp(num / total), 50), 0.45 * sampleRate)
    const len = Math.round(tau * 5 * sampleRate)
    this.trans.push({
      wait: Math.round(h.delayUs * sampleRate / 1e6), left: len, len,
      decay: Math.exp(-1 / (tau * sampleRate)), env: 1, amp, gl: 0, gr: 0,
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
        let s = t.bp.run(t.noise.next()) * 2 * t.env * t.amp
        for (const m of t.modes) { s += Math.sin(m.ph) * m.a; m.a *= m.dec; m.ph += m.step; m.step *= m.glide }
        const age = t.len - t.left
        if (age < 24) s *= age / 24
        l += s * t.gl; r += s * t.gr
        this.trans[keep++] = t
      }
      this.trans.length = keep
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

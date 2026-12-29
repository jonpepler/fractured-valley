// node tests/sound-worklet-node.mjs
// The sound worklet's synthesis, checked in plain Node (no browser, no
// build): the AudioWorklet globals are shimmed, packets are built in the
// wire format fv-wasm/src/sound.rs encodes, and the output is measured.
// (The in-browser path — AudioContext, the worker relay, the click-to-start
// button — needs the wasm build and runs under tests/sound.mjs.)

import { strict as assert } from 'node:assert'

// ---- AudioWorklet shims -------------------------------------------------
globalThis.sampleRate = 48000
const made = []
globalThis.registerProcessor = (name, cls) => made.push({ name, cls })
globalThis.AudioWorkletProcessor = class {
  constructor() { this.port = { onmessage: null, posted: [], postMessage(m) { this.posted.push(m) } } }
}

await import('../public/sound-worklet.js')
assert.equal(made.length, 1)
assert.equal(made[0].name, 'fv-sound')
const p = new made[0].cls()

// ---- a packet, as fv-wasm/src/sound.rs encode_tick writes it ------------
const BANDS = 8
function packet(tick, voices) {
  const buf = new ArrayBuffer(8 + 52 * voices.length)
  const v = new DataView(buf)
  v.setUint8(0, 83); v.setUint8(1, 1)
  v.setUint16(2, voices.length, true)
  v.setUint32(4, tick, true)
  voices.forEach((h, i) => {
    const o = 8 + 52 * i
    v.setUint8(o, h.kind); v.setUint8(o + 1, h.material ?? 0)
    v.setUint8(o + 2, (h.transient ? 1 : 0) | (h.diffuse ? 2 : 0))
    v.setInt16(o + 4, h.dx ?? 0, true); v.setInt16(o + 6, h.dy ?? 0, true); v.setInt16(o + 8, h.dz ?? 0, true)
    v.setUint32(o + 12, h.delayUs ?? 0, true)
    v.setUint32(o + 16, h.seed ?? 1234, true)
    for (let b = 0; b < BANDS; b++) v.setFloat32(o + 20 + 4 * b, h.bands[b], true)
  })
  return buf
}
const feed = buf => p.port.onmessage({ data: { type: 'packets', buf } })

function renderBlocks(n) {
  let sl = 0, sr = 0, count = 0
  for (let k = 0; k < n; k++) {
    const L = new Float32Array(128), R = new Float32Array(128)
    p.process([], [[L, R]])
    for (let i = 0; i < 128; i++) { sl += L[i] * L[i]; sr += R[i] * R[i]; count++ }
  }
  return { l: Math.sqrt(sl / count), r: Math.sqrt(sr / count) }
}

const fails = []
const check = (ok, what) => { console.log(`${ok ? 'PASS' : 'FAIL'} ${what}`); if (!ok) fails.push(what) }

// 1. A continuous roar at ~70 dB: sound comes out, and at a sane level.
const roar = { kind: 0, bands: new Array(BANDS).fill(10_000_000 / 8) } // 1e7 pW/m² ≈ 70 dB
for (let t = 0; t < 10; t++) feed(packet(t, [roar]))
let out = renderBlocks(Math.ceil(10 * sampleRate / 20 / 128))
check(out.l > 1e-4 && out.l < 0.3, `a 70 dB roar plays (rms ${out.l.toFixed(5)})`)

// 2. Silence when the packets stop: the voice eases down.
for (let k = 0; k < 40; k++) renderBlocks(Math.ceil(sampleRate / 20 / 128))
out = renderBlocks(10)
check(out.l < 1e-5, `silence ~2 s after the packets stop (rms ${out.l.toFixed(6)})`)

// 3. A voice to the +x is louder in the right ear.
const right = { kind: 0, dx: 40, bands: new Array(BANDS).fill(10_000_000 / 8) }
for (let t = 0; t < 10; t++) feed(packet(100 + t, [right]))
out = renderBlocks(Math.ceil(10 * sampleRate / 20 / 128))
check(out.r > out.l * 2, `a source to the +x pans right (L ${out.l.toFixed(5)} R ${out.r.toFixed(5)})`)
for (let k = 0; k < 40; k++) renderBlocks(Math.ceil(sampleRate / 20 / 128))

// 4. A stone knock is a transient: a burst that dies away on its own.
const knock = { kind: 4, material: 1, transient: true, delayUs: 0, bands: new Array(BANDS).fill(1e9 / 8) } // 1e9 pJ/m²
feed(packet(200, [knock]))
const early = renderBlocks(8)
renderBlocks(80) // let the ring die (~240 ms)
const late = renderBlocks(30)
check(early.l + early.r > 1e-3, `a knock sounds (rms ${(early.l + early.r).toFixed(5)})`)
check(late.l < early.l / 5, `and dies away (early ${early.l.toFixed(5)}, late ${late.l.toFixed(6)})`)

// 4b. A knock with its ringing (flag 4) plays the piece's own pitch.
{
  const modes = [[440, 40], [1210, 90]]
  // Two blows, the second 60 ms on and weaker: start, click (µs, pJ/m²), thump (µs, rise, pJ/m²), each mode's pJ/m².
  const blows = [[0, 900, 1e6, 900, 300, 1e6, 1e8, 2e7], [60000, 900, 1e5, 900, 300, 1e5, 4e7, 1e7]]
  const block = 8 + 4 * (modes.flat().length + blows.flat().length)
  const buf = new ArrayBuffer(8 + 52 + block + 52)
  new Uint8Array(buf).set(new Uint8Array(packet(250, [knock, roar])).subarray(0, 60))
  new Uint8Array(buf).set(new Uint8Array(packet(250, [roar])).subarray(8), 60 + block)
  const v = new DataView(buf)
  v.setUint8(8 + 2, 1 | 4)
  v.setUint32(60, modes.length, true)
  v.setUint32(64, blows.length, true)
  ;[...modes.flat(), ...blows.flat()].forEach((x, k) => v.setFloat32(68 + 4 * k, x, true))
  const was = p.cont.size
  feed(buf)
  for (let k = 0; k < 40 && !p.knocks.length; k++) p.process([], [[new Float32Array(128), new Float32Array(128)]]) // to the tick
  check(p.knocks.length === 1 && p.cont.size === was + 1, 'a knock is read with its ringing, and the voice after it too')
  const n = 8192, x = new Float32Array(n)
  for (let k = 0; k < n; k += 128) { const L = new Float32Array(128); p.cont.clear(); p.process([], [[L, new Float32Array(128)]]); x.set(L, k) }
  const at = hz => { let c = 0, s = 0; for (let i = 0; i < n; i++) { c += x[i] * Math.cos(2 * Math.PI * hz * i / sampleRate); s += x[i] * Math.sin(2 * Math.PI * hz * i / sampleRate) } return Math.hypot(c, s) }
  check(at(440) > 10 * at(700), `it rings at its own 440 Hz (${(at(440) / at(700)).toFixed(0)} times what's at 700)`)
  const loud = ms => { let e = 0; const i = Math.round(ms * sampleRate / 1000); for (let k = i; k < i + 400; k++) e += x[k] * x[k]; return e }
  check(loud(64) > 1.5 * loud(50), `its second blow sounds 60 ms on (${(loud(64) / loud(50)).toFixed(1)} times the power just before)`)
  renderBlocks(400)
}

// 4c. A flame (flag 8) puffs and a pop (flag 16) clicks, each read with its
// two numbers, and the voice after them too.
{
  const pop = { ...knock, kind: 1, delayUs: 20000, bands: [16, 32, 64, 128, 256, 512, 1024, 2064].map(v => v * 10) }
  const recs = [roar, pop, roar].map(r => new Uint8Array(packet(300, [r])).subarray(8))
  const buf = new ArrayBuffer(8 + 3 * 52 + 16), u = new Uint8Array(buf), v = new DataView(buf)
  u.set(new Uint8Array(packet(300, [roar, pop, roar])).subarray(0, 8))
  u.set(recs[0], 8); u.set(recs[1], 68); u.set(recs[2], 128)
  v.setUint8(8 + 2, 8); v.setFloat32(60, 2.5, true); v.setFloat32(64, 240, true)
  v.setUint8(68 + 2, 1 | 16); v.setFloat32(120, 2000, true); v.setFloat32(124, 1260, true)
  p.cont.clear(); p.knocks.length = 0; p.trans.length = 0
  const phase = p.frames
  feed(buf)
  for (let k = 0; k < 40 && !p.snaps.length; k++) p.process([], [[new Float32Array(128), new Float32Array(128)]])
  const flame = [...p.cont.values()][0]
  check(p.snaps.length === 1 && flame?.puff?.hz === 2.5, 'a flame and a pop are read with their numbers')
  p.cont.clear()
  const x = []
  for (let k = 0; k < 60; k++) { const L = new Float32Array(128); p.process([], [[L, new Float32Array(128)]]); x.push(...L) }
  // A 2 mm pocket rings at 3 kHz and is empty in a millisecond or so.
  let all = 0, sofar = 0, first = -1, last = 0
  for (const v of x) all += v * v
  x.forEach((v, i) => { sofar += v * v; if (first < 0 && sofar > all * 0.01) first = i; if (sofar < all * 0.95) last = i })
  const ms = (last - first) / sampleRate * 1000, low = Math.min(...x), high = Math.max(...x)
  check(ms > 0.2 && ms < 6 && low < -0.3 * high, `a pop rings both ways and is over in a few ms (${ms.toFixed(1)} ms, ${low.toFixed(3)} to ${high.toFixed(3)})`)
  renderBlocks(400)
  while (p.frames !== phase) renderBlocks(1) // leave the next test where it would have begun
}

// 5. The travel delay holds a far knock back (~29 ms at 10 m).
feed(packet(300, [{ ...knock, delayUs: 29_000 }]))
const during = renderBlocks(Math.floor(0.025 * sampleRate / 128)) // the first 25 ms
const after = renderBlocks(10)
renderBlocks(200) // let it die before the next part
check(during.l < 1e-6 && after.l > 1e-4, `a knock 10 m away arrives ~29 ms late (before ${during.l.toFixed(7)}, after ${after.l.toFixed(5)})`)

// 5b. Panning follows the camera: after one quarter-turn the same +x
// source comes from the other side of the screen.
p.port.onmessage({ data: { type: 'turns', turns: 1 } })
for (let t = 0; t < 10; t++) feed(packet(350 + t, [right]))
out = renderBlocks(Math.ceil(10 * sampleRate / 20 / 128))
check(out.l > out.r * 2, `a quarter-turn swings the pan (L ${out.l.toFixed(5)} R ${out.r.toFixed(5)})`)
p.port.onmessage({ data: { type: 'turns', turns: 0 } })
for (let k = 0; k < 40; k++) renderBlocks(Math.ceil(sampleRate / 20 / 128))

// 6. Volume and mute.
for (let k = 0; k < 40; k++) renderBlocks(Math.ceil(sampleRate / 20 / 128))
p.port.onmessage({ data: { type: 'volume', v: 0 } })
for (let t = 0; t < 5; t++) feed(packet(400 + t, [roar]))
out = renderBlocks(Math.ceil(5 * sampleRate / 20 / 128))
check(out.l === 0 && out.r === 0, `volume 0 mutes (rms ${out.l})`)

// 7. A backlog is dropped, not played late: the queue stays short.
p.port.onmessage({ data: { type: 'volume', v: 1 } })
for (let t = 0; t < 30; t++) feed(packet(500 + t, [roar]))
check(p.queue.length <= 6, `a 30-tick backlog is cut to ${p.queue.length} (≤ 6)`)

renderBlocks(200)

// 8. The knocks in the ticks it skips still sound.
for (let t = 0; t < 30; t++) feed(packet(600 + t, t === 3 ? [knock] : []))
out = renderBlocks(40)
check(out.l > 1e-3, `a knock in a skipped tick still sounds (rms ${out.l.toFixed(5)})`)
renderBlocks(400)

// 9. A level that isn't a number doesn't stay in the sound.
feed(packet(700, [{ kind: 0, bands: [NaN, Infinity, -1, 1e6, 1e6, 1e6, 1e6, 1e6] }]))
out = renderBlocks(40)
check(out.l > 0 && Number.isFinite(out.l), `a broken packet leaves the sound whole (rms ${out.l.toFixed(6)})`)
renderBlocks(400)

// 10. The engine's gusts switch level every two seconds; played, the wind
// rises over about a second: no tenth of a second more than 5 dB over the last.
const tenth = Math.round(sampleRate / 10 / 128), windAt = i => ({ kind: 2, bands: new Array(BANDS).fill(i / 8) })
const levels = []
for (let t = 0; t < 160; t += 2) {
  for (const u of [t, t + 1]) feed(packet(800 + u, [windAt(u < 80 ? 1e6 : 1.27e7)])) // 11 dB: the most a gust changes it
  levels.push(20 * Math.log10(renderBlocks(tenth).l))
}
const steps = levels.slice(25).map((v, i, a) => i ? v - a[i - 1] : 0)
check(Math.max(...steps) < 5 && levels.at(-1) - levels[35] > 8, `a gust swells (largest rise in 0.1 s ${Math.max(...steps).toFixed(1)} dB of ${(levels.at(-1) - levels[35]).toFixed(1)})`)
renderBlocks(400)

// 11. A slow world (a tick every 0.25 to 0.6 s) is heard without dropping out.
let quietest = Infinity
for (let t = 0; t < 40; t++) {
  feed(packet(1000 + t, [roar]))
  for (let k = 0; k < (t % 8 === 7 ? 12 : 5); k++) { const r = renderBlocks(Math.round(sampleRate / 20 / 128)); if (t > 8) quietest = Math.min(quietest, r.l) }
}
check(quietest > 3e-3, `a slow world's roar holds (quietest twentieth ${quietest.toFixed(5)})`)

// 12. Every octave plays at the level it is heard at: 70 dB is an amplitude
// (rms) of 0.0316, split between two ears in the middle.
for (const b of [0, 3, 7]) {
  renderBlocks(400)
  const bands = new Array(BANDS).fill(0); bands[b] = 1e7
  let sum = 0
  for (let t = 0; t < 60; t++) { feed(packet(1100 + t, [{ kind: 0, bands }])); const r = renderBlocks(Math.round(sampleRate / 20 / 128)); if (t >= 10) sum += r.l * r.l + r.r * r.r }
  const db = 10 * Math.log10(sum / 50 / 1e-3)
  check(Math.abs(db) < 1.5, `the ${[63, 125, 250, 500, 1000, 2000, 4000, 8000][b]} Hz octave plays at its level (${db.toFixed(1)} dB off)`)
}

// 13. A knock or a flame cut short anywhere, or full of nonsense, is left out,
// and what plays afterwards is whole.
{
  const flagged = (flags, extra) => {
    const head = new Uint8Array(packet(1300, [roar, flags & 4 ? knock : roar])), buf = new Uint8Array(head.length + 4 * extra.length), v = new DataView(buf.buffer)
    buf.set(head)
    v.setUint8(60 + 2, v.getUint8(60 + 2) | flags)
    extra.forEach((x, k) => v[k < 2 && flags & 4 ? 'setUint32' : 'setFloat32'](head.length + 4 * k, x, true))
    return buf.buffer
  }
  const landing = (us, hz) => flagged(4, [1, 1, hz, 40, 0, us, 1e6, us, us / 3, 1e6, 1e8])
  let threw = '', wild = 0
  const play = buf => {
    try {
      feed(buf)
      for (let k = 0; k < 40; k++) { const L = new Float32Array(128); p.process([], [[L, new Float32Array(128)]]); for (const x of L) if (!Number.isFinite(x)) wild++ }
    } catch (e) { threw ||= String(e) }
    return threw
  }
  for (const whole of [landing(900, 440), flagged(8, [2, 200])]) for (let n = 60; n < whole.byteLength; n += 4) play(whole.slice(0, n))
  check(threw === '', `a packet cut short is read as far as it goes (${threw || 'no error'})`)
  threw = ''
  for (const bad of [NaN, Infinity, 1e20]) { play(landing(bad, 440)); play(landing(900, bad)); play(flagged(8, [bad, bad])) }
  play(flagged(4, [0, 0xffffffff])); play(flagged(4, [0xffffffff, 1]))
  check(threw === '' && wild === 0, `nonsense in a packet neither stops the sound nor stays in it (${threw || `${wild} samples not a number`})`)
  threw = ''; p.cont.clear(); p.knocks.length = 0
  play(landing(900, 440))
  check(threw === '' && p.knocks.length === 1, 'and the next knock still plays')
}

process.exit(fails.length ? 1 : 0)

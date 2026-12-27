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

process.exit(fails.length ? 1 : 0)

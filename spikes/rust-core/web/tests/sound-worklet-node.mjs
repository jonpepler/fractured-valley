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
const say = (type, more) => p.port.onmessage({ data: { type, ...more } })
// The world stands still for `blocks`, as the page says it does, and what was
// sounding dies away; then it goes on.
const pause = blocks => { say('paused', { paused: true }); const out = renderBlocks(blocks); say('paused', { paused: false }); return out }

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

// 2. When packets stop coming the world is only slow, and the voice holds: until
// the page says that it stands still. Then it eases down.
for (let k = 0; k < 40; k++) renderBlocks(Math.ceil(sampleRate / 20 / 128))
const holds = renderBlocks(100)
check(Math.abs(20 * Math.log10(holds.l / out.l)) < 1.5, `it holds ~2 s after the last packet (rms ${holds.l.toFixed(5)})`)
say('paused', { paused: true })
for (let k = 0; k < 40; k++) renderBlocks(Math.ceil(sampleRate / 20 / 128))
out = renderBlocks(10)
say('paused', { paused: false })
check(out.l < 1e-5, `silence ~2 s after the world is paused (rms ${out.l.toFixed(6)})`)

// 3. A voice to the +x is louder in the right ear.
const right = { kind: 0, dx: 40, bands: new Array(BANDS).fill(10_000_000 / 8) }
for (let t = 0; t < 10; t++) feed(packet(100 + t, [right]))
out = renderBlocks(Math.ceil(10 * sampleRate / 20 / 128))
check(out.r > out.l * 2, `a source to the +x pans right (L ${out.l.toFixed(5)} R ${out.r.toFixed(5)})`)
pause(40 * Math.ceil(sampleRate / 20 / 128))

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
  // (Its second blow is in the tick after, so ticks go on coming: 19 blocks are one.)
  for (let t = 0; t < 10; t++) { feed(packet(240 + t, [])); renderBlocks(19) }
  const was = p.cont.size
  let blocks = 0
  const goOn = () => { if (++blocks % 19 === 0) feed(packet(250 + blocks / 19, [])) }
  feed(buf)
  for (let k = 0; k < 40 && !p.knocks.length; k++) { p.process([], [[new Float32Array(128), new Float32Array(128)]]); goOn() } // to the tick
  check(p.knocks.length === 1 && p.cont.size === was + 1, 'a knock is read with its ringing, and the voice after it too')
  const n = 8192, x = new Float32Array(n)
  for (let k = 0; k < n; k += 128) { const L = new Float32Array(128); p.cont.clear(); p.process([], [[L, new Float32Array(128)]]); goOn(); x.set(L, k) }
  const at = hz => { let c = 0, s = 0; for (let i = 0; i < n; i++) { c += x[i] * Math.cos(2 * Math.PI * hz * i / sampleRate); s += x[i] * Math.sin(2 * Math.PI * hz * i / sampleRate) } return Math.hypot(c, s) }
  check(at(440) > 10 * at(700), `it rings at its own 440 Hz (${(at(440) / at(700)).toFixed(0)} times what's at 700)`)
  const loud = ms => { let e = 0; const i = Math.round(ms * sampleRate / 1000); for (let k = i; k < i + 400; k++) e += x[k] * x[k]; return e }
  check(loud(64) > 1.5 * loud(50), `its second blow sounds 60 ms on (${(loud(64) / loud(50)).toFixed(1)} times the power just before)`)
  pause(400)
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
  pause(400)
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

// 6. Volume and mute.
pause(80 * Math.ceil(sampleRate / 20 / 128))
p.port.onmessage({ data: { type: 'volume', v: 0 } })
for (let t = 0; t < 5; t++) feed(packet(400 + t, [roar]))
out = renderBlocks(Math.ceil(5 * sampleRate / 20 / 128))
check(out.l === 0 && out.r === 0, `volume 0 mutes (rms ${out.l})`)

// 7. A backlog is dropped, not played late: the queue stays short.
p.port.onmessage({ data: { type: 'volume', v: 1 } })
for (let t = 0; t < 30; t++) feed(packet(500 + t, [roar]))
check(p.queue.length <= 6, `a 30-tick backlog is cut to ${p.queue.length} (≤ 6)`)

pause(200)

// 8. The knocks in the ticks it skips still sound.
for (let t = 0; t < 30; t++) feed(packet(600 + t, t === 3 ? [knock] : []))
out = renderBlocks(40)
check(out.l > 1e-3, `a knock in a skipped tick still sounds (rms ${out.l.toFixed(5)})`)
pause(400)

// 9. A level that isn't a number doesn't stay in the sound.
feed(packet(700, [{ kind: 0, bands: [NaN, Infinity, -1, 1e6, 1e6, 1e6, 1e6, 1e6] }]))
out = renderBlocks(40)
check(out.l > 0 && Number.isFinite(out.l), `a broken packet leaves the sound whole (rms ${out.l.toFixed(6)})`)
pause(400)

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
pause(400)

// 10b. A zoom is heard at once: what the ears' move takes off a rustle is gone within
// a fifth of a second. (Eased as a gust is, half was still there after 0.7 s.)
const rustling = (from, n, i) => {
  const power = []
  for (let t = 0; t < n; t++) { feed(packet(from + t, [{ kind: 3, bands: [0, 0, 0, i / 2, i / 2, 0, 0, 0] }])); power.push(renderBlocks(19).l ** 2) }
  return 10 * Math.log10(power.slice(4).reduce((a, v) => a + v, 0) / (n - 4))
}
const close = rustling(1000, 60, 1e6), wide = rustling(1060, 14, 1e4) // 20 dB less
check(close - wide > 15, `a zoom is heard at once (a rustle falls ${(close - wide).toFixed(1)} dB of 20)`)
pause(400)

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
  pause(400)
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

// 14. It plays to nobody first, so that the browser has compiled it before
// anything can be heard; that leaves nothing behind.
{
  const q = new made[0].cls()
  check(q.processed === 0 && q.queue.length === 0 && q.cont.size === 0 && q.knocks.length === 0 && q.snaps.length === 0 && q.trans.length === 0 && q.flaps.every(f => f.left === 0) && q.volume === 1 && !q.paused, 'warming up leaves nothing behind')
  check(q.port.posted.length > 0 && q.port.posted.every(m => m.type === 'warm'), 'and tells the page nothing')
  let sq = 0
  for (let k = 0; k < 50; k++) { const L = new Float32Array(128); q.process([], [[L, new Float32Array(128)]]); for (const v of L) sq += v * v }
  check(sq === 0, 'and no sound')
}

// 15. A knock whose ground cracked (flag 64 with 4) has its cracks read after
// it: they sound at the level heard, spread over the push.
{
  const q = new made[0].cls(), us = 40000, pj = 1e8
  const blow = [0, 900, 0, 900, 300, 0], crunch = [us, pj, 200, 3000]
  const buf = new ArrayBuffer(8 + 52 + 8 + 4 * 10 + 52), v = new DataView(buf)
  new Uint8Array(buf).set(new Uint8Array(packet(1, [knock, roar])).subarray(0, 60))
  new Uint8Array(buf).set(new Uint8Array(packet(1, [roar])).subarray(8), 108)
  v.setUint8(10, 1 | 4 | 64)
  v.setUint32(60, 0, true); v.setUint32(64, 1, true)
  ;[...blow, ...crunch].forEach((x, k) => v.setFloat32(68 + 4 * k, x, true))
  q.port.onmessage({ data: { type: 'packets', buf } })
  const x = []
  let voices = 0
  for (let k = 0; k < 40; k++) { const L = new Float32Array(128); q.process([], [[L, new Float32Array(128)]]); voices = Math.max(voices, q.cont.size); q.cont.clear(); if (q.knocks.length) q.knocks[0].gl = 1; x.push(...L) }
  const all = x.reduce((a, b) => a + b * b, 0), db = 10 * Math.log10(all / sampleRate / (pj * 1e-10))
  const first = x.slice(0, us * 1e-6 * sampleRate / 2).reduce((a, b) => a + b * b, 0) / all
  check(voices === 1 && Math.abs(db) < 2.5 && first > 0.25 && first < 0.75, `cracks sound at their level (${db.toFixed(1)} dB off), spread over the push (${(first * 100).toFixed(0)} % in its first half)`)
}

// A packet of one lasting voice with two numbers of its own after it (flag 32).
const voiced = (tick, kind, how, db) => {
  const buf = new ArrayBuffer(8 + 60), v = new DataView(buf)
  new Uint8Array(buf).set(new Uint8Array(packet(tick, [{ kind, bands: Array.from({ length: BANDS }, (_, b) => b === 5 ? 10 ** (db / 10) : 0) }])))
  v.setUint8(10, 32)
  how.forEach((x, k) => v.setFloat32(60 + 4 * k, x, true))
  return buf
}

// 16. Wings swell twice a beat, and play at their level; so does a brushing leg.
for (const [kind, how, what] of [[12, [20, 0], 'wings'], [11, [2000, 20000], 'legs through grass']]) {
  const q = new made[0].cls(), x = []
  for (let t = 0; t < 60; t++) {
    q.port.onmessage({ data: { type: 'packets', buf: voiced(t, kind, how, 60) } })
    for (let k = 0; k < 19; k++) { const L = new Float32Array(128); q.process([], [[L, new Float32Array(128)]]); if (t > 9) x.push(...L) }
  }
  const all = x.reduce((a, b) => a + b * b, 0), level = 10 * Math.log10(2 * all / x.length * 1e10)
  // How much of the loudness goes round at 40 a second (two sweeps of 20 Hz).
  let c = 0, s = 0
  x.forEach((v, i) => { const w = 2 * Math.PI * 40 * i / sampleRate; c += v * v * Math.cos(w); s += v * v * Math.sin(w) })
  const swing = 2 * Math.hypot(c, s) / all
  check(Math.abs(level - 60) < 1.5 && (kind === 12 ? swing > 1 : swing < 0.4), `${what} play at their level (${(level - 60).toFixed(1)} dB off), swelling ${swing.toFixed(2)} of it 40 times a second`)
}

// 17. A voice (flag 128): folds chopping 150 ml/s of air 130 times a second, in
// a man's mouth, 2 m off. fv-sound plays the same at 52.8 dB (its test
// `the_page_plays_a_voice_as_loud`), at the pitch it is told.
{
  const q = new made[0].cls(), x = [], blow = [150, 1300, 250, 1000, 0, 0, 300, 700, 1500, 2700, 3700]
  for (let t = 0; t < 40; t++) {
    const buf = new ArrayBuffer(8 + 52 + 20 + 24 * 11), v = new DataView(buf)
    new Uint8Array(buf).set(new Uint8Array(packet(t, [{ kind: 14, bands: new Array(BANDS).fill(1e5) }])))
    v.setUint8(10, 128)
    v.setUint32(60, 7, true); v.setFloat32(64, 0.5, true)
    v.setUint32(68, 0, true); v.setUint32(72, t, true); v.setUint32(76, 1, true) // begun in tick 0, its tick t, one of them
    for (let k = 0; k < 6; k++) blow.forEach((b, i) => v.setFloat32(80 + 4 * (11 * k + i), b, true))
    q.port.onmessage({ data: { type: 'packets', buf } })
    for (let k = 0; k < 19; k++) { const L = new Float32Array(128); q.process([], [[L, new Float32Array(128)]]); if (t > 9) x.push(...L) }
  }
  const level = 10 * Math.log10(2 * x.reduce((a, b) => a + b * b, 0) / x.length * 1e10)
  const match = lag => { let a = 0; for (let i = 0; i < 20000; i++) a += x[i] * x[i + lag]; return a }
  let best = 200
  for (let lag = 200; lag < 700; lag++) if (match(lag) > match(best)) best = lag
  check(Math.abs(level - 52.8) < 1, `a voice plays as loud as fv-sound plays it (${level.toFixed(1)} dB)`)
  // Cut short or full of nonsense it is left out, and stops nothing.
  const whole = new ArrayBuffer(8 + 52 + 20 + 24 * 11), v = new DataView(whole)
  new Uint8Array(whole).set(new Uint8Array(packet(99, [{ kind: 14, bands: new Array(BANDS).fill(1e5) }])))
  v.setUint8(10, 128); v.setUint32(76, 1, true)
  let wild = 0, threw = ''
  const play = buf => { try { q.port.onmessage({ data: { type: 'packets', buf } }); for (let k = 0; k < 19; k++) { const L = new Float32Array(128); q.process([], [[L, new Float32Array(128)]]); for (const y of L) if (!Number.isFinite(y)) wild++ } } catch (e) { threw ||= String(e) } }
  for (let n = 60; n < whole.byteLength; n += 16) play(whole.slice(0, n))
  for (const bad of [NaN, Infinity, -5, 1e20]) { for (let k = 0; k < 67; k++) v.setFloat32(k ? 76 + 4 * k : 64, bad, true); play(whole.slice(0)) }
  for (const n of [2, 0xffffffff, 0x7fffffff]) { v.setUint32(76, n, true); play(whole.slice(0)) }
  check(threw === '' && wild === 0, `a voice cut short or full of nonsense stops nothing (${threw || `${wild} samples not a number`})`)
  check(Math.abs(sampleRate / best - 130) < 3, `at the pitch it is told (${(sampleRate / best).toFixed(0)} Hz)`)
}

// 18. A mumble (byte 3 of the record: 2): fv-sound plays the same at 60 dB (its test
// `the_page_plays_a_mumble_as_loud`), at the pitch it is told; whispered it has none.
{
  const PARTS = 40, EACH = 16 + PARTS
  // (Its way here: nothing lost, no ground, unless it is said.)
  const mumble = (t, dhz, air, way = [1, 1, 1, 1, 1, 1, 1, 1, 0, 0, 0]) => {
    const buf = new ArrayBuffer(8 + 52 + 64 + 6 * EACH), v = new DataView(buf)
    new Uint8Array(buf).set(new Uint8Array(packet(t, [{ kind: 14, bands: new Array(BANDS).fill(1e5) }])))
    v.setUint8(10, 128); v.setUint8(11, 3)
    v.setUint32(60, 7, true); v.setFloat32(64, 1, true)
    v.setUint32(68, 0, true); v.setUint32(72, t, true); v.setUint32(76, 1, true)
    way.forEach((x, i) => v.setFloat32(80 + 4 * i, x, true))
    for (let k = 0; k < 6; k++) {
      [dhz, air, 5000, 0].forEach((x, i) => v.setFloat32(124 + EACH * k + 4 * i, x, true))
      for (let b = 0; b < PARTS; b++) v.setUint8(124 + EACH * k + 16 + b, 130 - 2 * b)
    }
    return buf
  }
  const hear = (dhz, air, way, quiet = 99) => {
    const q = new made[0].cls(), x = []
    for (let t = 0; t < 40; t++) {
      q.port.onmessage({ data: { type: 'packets', buf: t < quiet ? mumble(t, dhz, air, way) : packet(t, []) } })
      for (let k = 0; k < 19; k++) { const L = new Float32Array(128); q.process([], [[L, new Float32Array(128)]]); if (t > 9) x.push(...L) }
    }
    const match = lag => { let a = 0, b = 0, c = 0; for (let i = 0; i < 20000; i++) { a += x[i] * x[i + lag]; b += x[i] ** 2; c += x[i + lag] ** 2 } return a / Math.sqrt(b * c) }
    let best = 200
    for (let lag = 200; lag < 700; lag++) if (match(lag) > match(best)) best = lag
    return { x, level: 10 * Math.log10(2 * x.reduce((a, b) => a + b * b, 0) / x.length * 1e10), hz: sampleRate / best, note: match(best) }
  }
  const talk = hear(1300, 100), whisper = hear(1300, 1000)
  check(Math.abs(talk.level - 60) < 1, `a mumble plays as loud as fv-sound plays it (${talk.level.toFixed(1)} dB)`)
  check(Math.abs(talk.hz - 130) < 3 && talk.note > 0.7, `at the pitch it is told (${talk.hz.toFixed(0)} Hz, matching itself ${talk.note.toFixed(2)})`)
  check(Math.abs(whisper.level - 60) < 1 && whisper.note < 0.5, `a whisper is as loud and has no note (${whisper.level.toFixed(1)} dB, ${whisper.note.toFixed(2)})`)
  // Far off or behind something its highs are gone; the ground colours it.
  const high = x => { let a = 0, b = 0; for (let i = 2; i < x.length; i++) { a += (x[i] - 2 * x[i - 1] + x[i - 2]) ** 2; b += x[i] ** 2 } return a / b }
  const dull = hear(1300, 100, [1.2, 1.2, 1.1, 1, 1, 0.5, 0.2, 0.05, 0, 0, 0])
  check(high(dull.x) < 0.6 * high(talk.x), `what has lost its highs on the way is duller (${(high(dull.x) / high(talk.x)).toFixed(2)} of it)`)
  const ground = hear(1300, 100, [1, 1, 1, 1, 1, 1, 1, 1, 2000, 600, 350])
  check(Math.abs(ground.level - talk.level - 10 * Math.log10(1 + 0.36)) < 2.5, `the ground adds its own (${(ground.level - talk.level).toFixed(1)} dB)`)
  const q = new made[0].cls(), whole = mumble(0, 1300, 100), v = new DataView(whole)
  let wild = 0, threw = ''
  const play = buf => { try { q.port.onmessage({ data: { type: 'packets', buf } }); for (let k = 0; k < 19; k++) { const L = new Float32Array(128); q.process([], [[L, new Float32Array(128)]]); for (const y of L) if (!Number.isFinite(y)) wild++ } } catch (e) { threw ||= String(e) } }
  for (let n = 60; n < whole.byteLength; n += 9) play(whole.slice(0, n))
  for (const bad of [NaN, Infinity, -5, 1e20, 0]) { for (let k = 0; k < 6; k++) for (let i = 0; i < 4; i++) v.setFloat32(124 + EACH * k + 4 * i, bad, true); play(whole.slice(0)) }
  for (let i = 80; i < whole.byteLength; i++) v.setUint8(i, 255)
  play(whole.slice(0))
  check(threw === '' && wild === 0, `a mumble cut short or full of nonsense stops nothing (${threw || `${wild} samples not a number`})`)
}

// 19. What stands round a source (byte 3: 4, five numbers after the record): whatever
// sounds there rings on, as long and as loud as fv-sound plays it (its test
// `the_page_rings_as_this_does`); in the open nothing does, and a room once left is left.
{
  const ROOM = [1000, 12000, 750, 800, 780], W = 48000 / 20
  const rung = (voices, around) => {
    const plain = packet(0, voices), n = voices.length
    if (!around) return plain
    const buf = new ArrayBuffer(8 + 72 * n), u = new Uint8Array(buf), v = new DataView(buf), from = new Uint8Array(plain)
    u.set(from.subarray(0, 8))
    for (let k = 0; k < n; k++) { u.set(from.subarray(8 + 52 * k, 60 + 52 * k), 8 + 72 * k); v.setUint8(11 + 72 * k, 4); around.forEach((x, i) => v.setFloat32(60 + 72 * k + 4 * i, x, true)) }
    return buf
  }
  const hear = (at, ticks = 40) => {
    const q = new made[0].cls(), x = []
    let t = 0
    for (let b = 0; x.length < 2 * W * ticks; b++) {
      while (t < ticks && t * W <= b * 128) { const buf = at(t); q.port.onmessage({ data: { type: 'packets', buf: buf ?? packet(t, []) } }); t++ }
      const L = new Float32Array(128), R = new Float32Array(128)
      q.process([], [[L, R]])
      for (let i = 0; i < 128; i++) x.push(L[i], R[i])
    }
    return { x, db: (a, b) => { const y = x.slice(a * 2 * W, b * 2 * W); return 10 * Math.log10(y.reduce((s, v) => s + v * v, 1e-20) / y.length * 1e10) }, q }
  }
  const water = [{ kind: 6, bands: new Array(BANDS).fill(125000) }]
  // (A packet waits about a tick before it is played.)
  const steady = a => hear(t => t < 20 ? rung(water, a) : null)
  const room = steady(ROOM), open = steady(null)
  check(Math.abs(room.db(11, 21) - 54.9) < 1.5 && Math.abs(room.db(29, 33) - 10.8) < 3, `a room rings as fv-sound rings it (${room.db(11, 21).toFixed(1)} dB, a moment after ${room.db(29, 33).toFixed(1)})`)
  check(open.db(29, 33) < room.db(29, 33) - 15, `in the open nothing is left (${open.db(29, 33).toFixed(1)} dB)`)
  for (const [what, v] of [['a crack', { kind: 5, transient: 1, seed: 9, bands: new Array(BANDS).fill(3e4) }], ['a drip', { kind: 8, transient: 1, seed: 9, bands: new Array(BANDS).fill(3e4) }]]) {
    const one = a => hear(t => t === 2 ? rung([v], a) : null, 16).db(7, 10), inside = one(ROOM), outside = one(null)
    check(inside > outside + 15, `${what} rings on in a room (${inside.toFixed(0)} dB against ${outside.toFixed(0)})`)
  }
  // What comes back has no note of its own: it is like itself at no time later. (The old
  // ring of four delays was, and made knocks sound like lasers.)
  {
    const crack = a => hear(t => t === 2 ? rung([{ kind: 5, transient: 1, seed: 9, bands: new Array(BANDS).fill(3e4) }], a) : null, 16).x.filter((_, i) => i % 2 === 0)
    const wet = crack([1000, 7000, 780, 890, 875]), dry = crack(null), x = wet.map((v, i) => v - dry[i])
    let first = x.findIndex(v => Math.abs(v) > 1e-6) + 1200
    const y = Array.from({ length: 9600 }, (_, k) => { const i = first + k; let e = 0; for (let j = i - 240; j < i + 240; j++) e += x[j] * x[j]; return x[i] / Math.sqrt(Math.max(e, 1e-20)) })
    const like = lag => { let s = 0; for (let i = 0; i + lag < y.length; i++) s += y[i] * y[i + lag]; return s }
    let note = 0
    for (let lag = 96; lag < 1440; lag++) note = Math.max(note, Math.abs(like(lag)) / like(0))
    check(note < 0.35, `an echo has no note of its own (${note.toFixed(2)} like itself at most)`)
  }
  // A deep thud comes back as deep as it was: nothing of it is over 1 kHz, neither in a
  // room that stays as it is nor while it fills with people. (Each hop of the echo once
  // ended with a click, which was heard as a rattle in the footsteps on a wooden floor.)
  for (const [what, crowd] of [['in a room', 0], ['while people come in', 1]]) {
    const q = new made[0].cls().rooms[0], n = 36000, N = 32768, x = new Float64Array(n)
    q.is([1000, 7800, 780, 890, 875])
    const was = q.now
    for (let i = 0; i < n; i++) {
      const t = i / sampleRate
      q.into = t < 0.4 ? Math.sin(2 * Math.PI * 80 * t) * Math.sin(Math.PI * t / 0.4) ** 4 : 0
      if (crowd && i === 6000) for (let k = 0; k < 12; k++) q.like([1000, 8600, 680, 790, 770])
      q.step(); x[i] = q.l
    }
    const power = f => { let a = 0, b = 0; const w = 2 * Math.PI * Math.round(f * N / sampleRate) / N; for (let i = 0; i < N; i++) { const v = x[i] * Math.sin(Math.PI * i / N) ** 2; a += v * Math.cos(w * i); b += v * Math.sin(w * i) } return a * a + b * b }
    let low = 0, high = 0
    for (let f = 60; f < 100; f += 2) low += power(f)
    for (let f = 1000; f < 12000; f += 131) high += power(f)
    const rattle = 10 * Math.log10(high / low)
    check(rattle < -90 && (q.now !== was) === !!crowd, `a thud's echo has no rattle in it ${what} (${rattle.toFixed(0)} dB over 1 kHz)`)
  }
  // Out of the room, still sounding: as in the open.
  const left = hear(t => rung(water, t < 15 ? ROOM : null)), never = hear(() => rung(water, null))
  check(Math.abs(left.db(30, 40) - never.db(30, 40)) < 0.3, `a room once left is left (${(left.db(30, 40) - never.db(30, 40)).toFixed(2)} dB)`)
  // Six places at once are more than can ring apart: nothing breaks, and silence comes back.
  const six = hear(t => t < 10 ? rung([{ ...water[0], dx: 10 * (t % 6) }], [800, 2000 * (1 + t % 6) ** 1.6, 500 + 80 * (t % 6), 500 + 80 * (t % 6), 500 + 80 * (t % 6)]) : null, 80)
  check(six.x.every(Number.isFinite) && six.db(78, 80) < 0, `many places at once end in silence (${six.db(78, 80).toFixed(0)} dB)`)
  let wild = 0, threw = ''
  for (const bad of [NaN, Infinity, -5, 1e20, 0]) for (let i = 0; i < 5; i++) {
    const a = ROOM.slice(); a[i] = bad
    try { wild += hear(t => t < 3 ? rung(water, a) : null, 6).x.filter(y => !Number.isFinite(y)).length } catch (e) { threw ||= String(e) }
  }
  try { const whole = rung(water, ROOM); for (let n = 56; n < whole.byteLength; n += 3) hear(t => t ? null : whole.slice(0, n), 2) } catch (e) { threw ||= String(e) }
  check(threw === '' && wild === 0, `a room of nonsense stops nothing (${threw || `${wild} samples not a number`})`)
}

// 20. Of twelve who talk at once the eight loudest are heard: the others change nothing.
{
  const PARTS = 40, EACH = 16 + PARTS, one = 52 + 64 + 6 * EACH
  const play = many => {
    const q = new made[0].cls(), x = []
    for (let t = 0; t < 30; t++) {
      const buf = new ArrayBuffer(8 + one * many), v = new DataView(buf), u = new Uint8Array(buf)
      for (let w = 0; w < many; w++) {
        // (The last four are farther off.)
        const o = 8 + one * w, near = w < 8 ? 1 : 0.2
        const from = new Uint8Array(packet(t, [{ kind: 14, dx: 4, bands: new Array(BANDS).fill(1e5 * near * near) }]))
        if (!w) u.set(from.subarray(0, 8))
        u.set(from.subarray(8), o)
        v.setUint8(o + 2, 128); v.setUint8(o + 3, 3)
        v.setUint32(o + 52, w + 1, true); v.setFloat32(o + 56, near, true); v.setUint32(o + 60, 0, true); v.setUint32(o + 64, t, true); v.setUint32(o + 68, 1, true)
        for (let b = 0; b < BANDS; b++) v.setFloat32(o + 72 + 4 * b, 1, true)
        for (let k = 0; k < 6; k++) { [1000 + 90 * w, 100, 5000, 0].forEach((y, i) => v.setFloat32(o + 116 + EACH * k + 4 * i, y, true)); for (let b = 0; b < PARTS; b++) v.setUint8(o + 116 + EACH * k + 16 + b, 130 - 2 * b) }
      }
      v.setUint16(2, many, true)
      q.port.onmessage({ data: { type: 'packets', buf } })
      for (let k = 0; k < 19; k++) { const L = new Float32Array(128); q.process([], [[L, new Float32Array(128)]]); x.push(...L) }
    }
    return x
  }
  const eight = play(8), twelve = play(12), seven = play(7), same = y => eight.every((v, i) => Math.abs(v - y[i]) < 1e-9)
  check(same(twelve) && !same(seven), `of twelve who talk at once the eight loudest are heard`)
}

// 10. No clicks on a roar with no pops (bug 189's click check, moved here from
// tests/sound.mjs, where a real fire's pops can't be told from clicks). A
// roar with nothing else in it, played once left alone and once while the
// player mutes and unmutes, zooms out and in (its bands down and up by the
// 3 times in loudness the page measured near over out), pauses and plays,
// and while the packets stop for a moment and come back. The largest step
// between two samples may not pass the one the same roar takes left alone,
// by more than a margin.
{
  const TICK = sampleRate / 20 / 128 // blocks a tick
  // A fire's roar is low (fv-sound: "low and broad"): its energy in the three
  // lowest bands, so that its own steps sample to sample are small and a
  // click stands out (spread over all eight it is white noise, whose steps
  // are as big as its peaks, and no click could show).
  const level = 10_000_000 / 3 / 16 // a quarter of section 1's loudness, near a small fire
  const voice = scale => ({ kind: 0, seed: 77, bands: Array.from({ length: BANDS }, (_, b) => (b < 3 ? level * scale : 0)) })
  // `plan(t)` says what happens at tick t: the voice's scale (or null for no
  // packet), and what the player does before it.
  const play = plan => {
    const q = new made[0].cls()
    q.port.onmessage({ data: { type: 'turns', turns: 0 } })
    const x = []
    let due = 0
    for (let t = 0; t < 260; t++) {
      const { scale = 1, act } = plan(t) ?? {}
      if (act) q.port.onmessage({ data: act })
      if (scale !== null) q.port.onmessage({ data: { type: 'packets', buf: packet(1000 + t, [voice(scale)]) } })
      due += TICK
      for (; due >= 1; due--) { const L = new Float32Array(128); q.process([], [[L, new Float32Array(128)]]); x.push(...L) }
    }
    return x
  }
  const from = Math.round(40 * TICK * 128) // after the roar has come up
  const largest = x => { let m = 0; for (let i = from + 1; i < x.length; i++) m = Math.max(m, Math.abs(x[i] - x[i - 1])); return m }
  const alone = play(() => ({}))
  const own = largest(alone)
  const ZOOM = 9 // power, for 3 times in loudness
  const moved = play(t => {
    if (t === 60) return { act: { type: 'volume', v: 0 } }
    if (t === 80) return { act: { type: 'volume', v: 1 } }
    if (t >= 100 && t < 130) return { scale: 1 / ZOOM }
    if (t === 150) return { act: { type: 'paused', paused: true }, scale: null }
    if (t > 150 && t < 170) return { scale: null }
    if (t === 170) return { act: { type: 'paused', paused: false } }
    if (t >= 200 && t < 206) return { scale: null } // the queue runs dry, not paused
    return {}
  })
  const at = t => Math.round(t * TICK * 128)
  const most = largest(moved)
  if (process.env.WHERE) { for (let t = 40; t < 260; t += 5) { let m = 0; for (let i = Math.max(at(t), 1); i < Math.min(at(t + 5), moved.length); i++) m = Math.max(m, Math.abs(moved[i] - moved[i - 1])); if (m > 1.5 * own) console.log(`  ticks ${t}-${t + 5}: step ${m.toExponential(2)}`) } }
  // Muted: nothing at all once the mute has had a few hundredths of a second.
  const muted = moved.slice(at(62), at(80)).reduce((m, v) => Math.max(m, Math.abs(v)), 0)
  check(muted === 0, `muted, silence within 0.1 s (largest sample ${muted.toExponential(1)})`)
  const MARGIN = 1.5
  check(most <= MARGIN * own, `no clicks on a roar muted, zoomed, paused and starved (largest step ${most.toExponential(2)}, the roar's own ${own.toExponential(2)}, bar ${MARGIN} times)`)
  // The unmute ramps up under the roar (over the volume's 10 ms step), not at once.
  const rmsOf = (x, a, b) => Math.sqrt(x.slice(a, b).reduce((e, v) => e + v * v, 0) / (b - a))
  const first = rmsOf(moved, at(80), at(80) + Math.round(0.002 * sampleRate)), settled = rmsOf(moved, at(80) + Math.round(0.03 * sampleRate), at(80) + Math.round(0.06 * sampleRate))
  check(first < 0.5 * settled, `an unmute under a roar ramps up (first 2 ms ${first.toExponential(2)}, settled ${settled.toExponential(2)})`)
  // Unmuted while paused, then played: no click either.
  const paused = play(t => {
    if (t === 60) return { act: { type: 'volume', v: 0 } }
    if (t === 80) return { act: { type: 'paused', paused: true }, scale: null }
    if (t > 80 && t < 90) return { scale: null }
    if (t === 90) return { act: { type: 'volume', v: 1 }, scale: null }
    if (t > 90 && t < 100) return { scale: null }
    if (t === 100) return { act: { type: 'paused', paused: false } }
    return {}
  })
  check(largest(paused) <= MARGIN * own, `unmuted while paused, then played: no click (largest step ${largest(paused).toExponential(2)})`)
  // A knock out of true silence still starts at full loudness: with nothing
  // sounding, a change of volume is taken at once.
  const knockAfter = volumeFirst => {
    const q = new made[0].cls()
    q.port.onmessage({ data: { type: 'turns', turns: 0 } })
    const x = []
    const block = () => { const L = new Float32Array(128); q.process([], [[L, new Float32Array(128)]]); x.push(...L) }
    if (volumeFirst) { q.port.onmessage({ data: { type: 'volume', v: 0 } }); for (let k = 0; k < 20; k++) block(); q.port.onmessage({ data: { type: 'volume', v: 1 } }) }
    q.port.onmessage({ data: { type: 'packets', buf: packet(1, [{ ...knock, bands: new Array(BANDS).fill(1e6 / 8) }]) } }) // well under the limiter
    for (let k = 0; k < 8; k++) block()
    return x.slice(volumeFirst ? 20 * 128 : 0).reduce((m, v) => Math.max(m, Math.abs(v)), 0)
  }
  const plain = knockAfter(false), afterMute = knockAfter(true)
  check(Math.abs(afterMute / plain - 1) < 0.01, `a knock out of silence after a mute and unmute starts at full loudness (${afterMute.toExponential(3)} against ${plain.toExponential(3)})`)
  // And it can fail: the same roar cut dead at one sample.
  const cut = alone.slice(); const c = cut.indexOf(alone.slice(at(100)).reduce((a, v) => (Math.abs(v) > Math.abs(a) ? v : a), 0), at(100)); cut.fill(0, c)
  check(largest(cut) > MARGIN * own, `a roar cut dead is caught (${largest(cut).toExponential(2)})`)
}

process.exit(fails.length ? 1 : 0)

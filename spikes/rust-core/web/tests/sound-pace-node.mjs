// node tests/sound-pace-node.mjs
// Sound when the world runs slow, fast, or first one and then the other,
// in plain Node with made-up packet times. A tick is 50 ms of the world; here
// each comes when it is said to, with how long it took, as the world's worker
// sends them. (WORKLET=file plays them on another worklet, to compare.)

import { strict as assert } from 'node:assert'
import { readFileSync } from 'node:fs'
import { pathToFileURL } from 'node:url'

globalThis.sampleRate = 48000
let Processor
globalThis.registerProcessor = (_, cls) => { Processor = cls }
globalThis.AudioWorkletProcessor = class { constructor() { this.port = { onmessage: null, postMessage() {} } } }
await import(process.env.WORKLET ? pathToFileURL(process.env.WORKLET) : '../public/sound-worklet.js')

const fails = []
const check = (ok, what) => { console.log(`${ok ? 'PASS' : 'FAIL'} ${what}`); if (!ok) fails.push(what) }
const BANDS = 8, BLOCK = 128 / sampleRate
const db = x => 10 * Math.log10(Math.max(x, 1e-30))

// ---- packets, as fv-wasm/src/sound.rs writes them -------------------------
const roar = (level, seed = 1) => ({ kind: 0, seed, bands: new Array(BANDS).fill(10 ** (level / 10) / 8) })
/** A pop `place` of the way through its tick (0 to 1), told apart by its seed. */
const pop = (place, seed) => ({ kind: 1, flags: 1 | 16, place, seed, bands: [0, 0, 0, 0, 1e4, 1e4, 1e4, 1e4], more: [2000, 1260] })
/** Someone's words: they began in tick `began`; `n` ticks of them, from the `from`th. */
const words = (began, from, n) => ({ kind: 14, flags: 128, byte: 1, seed: 7, bands: new Array(BANDS).fill(1e5), voice: { began, from, n } })
function packet(tick, voices) {
  const long = h => 52 + 4 * (h.more?.length ?? 0) + (h.voice ? 20 + 44 * (h.voice.n ? 5 * h.voice.n + 1 : 0) : 0)
  const v = new DataView(new ArrayBuffer(8 + voices.reduce((n, h) => n + long(h), 0)))
  v.setUint8(0, 83); v.setUint8(1, 1); v.setUint16(2, voices.length, true); v.setUint32(4, tick, true)
  let o = 8
  for (const h of voices) {
    const place = Math.round((h.place ?? 0) * 5000)
    v.setUint8(o, h.kind); v.setUint8(o + 2, h.flags ?? 0); v.setUint8(o + 3, h.byte ?? 0)
    v.setUint16(o + 10, place, true); v.setUint32(o + 12, place * 10, true); v.setUint32(o + 16, h.seed, true)
    h.bands.forEach((e, b) => v.setFloat32(o + 20 + 4 * b, e, true))
    o += 52
    for (const x of h.more ?? []) { v.setFloat32(o, x, true); o += 4 }
    if (h.voice) {
      const { began, from, n } = h.voice
      v.setUint32(o, h.voice.who ?? 7, true); v.setFloat32(o + 4, 0.5, true); v.setUint32(o + 8, began, true); v.setUint32(o + 12, from, true); v.setUint32(o + 16, n, true)
      o += 20
      for (let k = 0; k < (n ? 5 * n + 1 : 0); k++) for (const x of [150, 1300, 250, 1000, 0, 0, 300, 700, 1500, 2700, 3700]) { v.setFloat32(o, x, true); o += 4 }
    }
  }
  return v.buffer
}

/** Plays `ticks` ([{ voices, ms }]: what is in each and how long it took), each
 * arriving `late(k)` s after it was done. `per`: how many come in one message.
 * What came out: the sound (left), and when each single sound began. */
function play(ticks, { late = () => 0, per = 1, speed = 1, tail = 0.5 } = {}) {
  const q = new Processor(), out = [], shots = [], done = []
  const spawn = q.spawn.bind(q)
  let now = 0
  // (Main's worklet of 29 December has a pop's place in its tick in its delay.)
  q.spawn = (h, wait = 0) => { if (h.seed >= 1000) shots.push({ seed: h.seed, at: now + (h.place === undefined ? h.delayUs / 1e6 : wait / sampleRate) }); spawn(h, wait) }
  let t = 0
  const mail = []
  for (let k = 0; k < ticks.length; k += per) {
    const some = ticks.slice(k, k + per), ms = some.reduce((a, b) => a + b.ms, 0)
    t += ms / 1000
    done.push(t)
    const parts = some.map((s, j) => s.raw ?? new Uint8Array(packet(k + j, s.voices))), buf = new Uint8Array(parts.reduce((n, p) => n + p.length, 0))
    parts.reduce((at, p) => (buf.set(p, at), at + p.length), 0)
    mail.push({ at: t + late(k), data: { type: 'packets', buf: buf.buffer, ms, speed } })
  }
  // (After its last tick, and the time the next would have taken, the world is paused.)
  mail.push({ at: t + ticks.at(-1).ms / 1000, data: { type: 'paused', paused: true } })
  const L = new Float32Array(128), R = new Float32Array(128)
  for (; now < t + tail; now += BLOCK) {
    while (mail.length && mail[0].at <= now) q.port.onmessage({ data: mail.shift().data })
    q.process([], [[L, R]])
    for (const x of L) out.push(x)
  }
  return { out: Float32Array.from(out), shots, done }
}
/** The loudness of each `s` seconds, dB. */
const levels = (x, s) => { const n = Math.round(s * sampleRate), v = []; for (let i = 0; i + n <= x.length; i += n) { let e = 0; for (let k = i; k < i + n; k++) e += x[k] * x[k]; v.push(db(e / n)) } return v }
/** `n` ticks that take `ms` (a number, or one for each), with `pops` spread evenly over each. */
let seed = 1000
const world = (n, ms, pops, level = 70) => Array.from({ length: n }, (_, k) => ({ ms: typeof ms === 'function' ? ms(k) : ms, voices: [roar(typeof level === 'function' ? level(k) : level), ...Array.from({ length: pops }, (_, j) => pop((j + 0.5) / pops, seed++))] }))
const count = w => w.reduce((n, t) => n + t.voices.filter(h => h.kind === 1).length, 0)
const once = (w, r) => { const s = new Set(r.shots.map(s => s.seed)); return s.size === r.shots.length && s.size === count(w) }
/** The most single sounds that begin within `s` seconds of each other. */
const crowd = (shots, s) => { const t = shots.map(x => x.at).sort((a, b) => a - b); let most = 0; for (let i = 0, j = 0; i < t.length; i++) { while (t[i] - t[j] > s) j++; most = Math.max(most, i - j + 1) } return most }
/** The largest step from one sample to the next. */
const jump = x => { let m = 0; for (let i = 1; i < x.length; i++) m = Math.max(m, Math.abs(x[i] - x[i - 1])); return m }

// 1. A steady world, at its own speed and slower: every pop comes out, once, and
// spread over the time its tick took.
for (const [ms, n] of [[50, 80], [300, 20], [2000, 5]]) {
  const w = world(n, ms, 4), r = play(w, { tail: 0.3 + 2 * ms / 1000 }), t = r.shots.map(s => s.at)
  // (The first ticks find the pace; the last one has no next to be ready for.)
  const gaps = t.slice(4 * Math.ceil(n / 4), -4).map((x, i, a) => i ? x - a[i - 1] : ms / 4000), even = ms / 4000
  check(once(w, r), `${ms} ms a tick: ${count(w)} pops in, ${r.shots.length} out, each once`)
  check(Math.min(...gaps) > 0.45 * even && Math.max(...gaps) < 1.6 * even, `${ms} ms a tick: a pop each ${(even * 1000).toFixed(0)} ms comes ${(Math.min(...gaps) * 1000).toFixed(0)} to ${(Math.max(...gaps) * 1000).toFixed(0)} ms after the last`)
}

// 2. The world slows from 50 ms to 1 s a tick, and is quick again. Pops thin
// out and thicken; none are lost, and there is never more of a crowd than twice what a
// world at its own speed makes. The roar neither drops, jumps nor clicks.
{
  const ms = k => k < 40 || k >= 52 ? 50 : 1000, w = world(100, ms, 3), r = play(w)
  check(once(w, r), `slow for a while: ${count(w)} pops in, ${r.shots.length} out, each once`)
  const own = crowd(play(world(60, 50, 3)).shots, 0.05), most = crowd(r.shots, 0.05)
  check(most <= 2 * own, `at most ${most} pops in 50 ms (${own} at its own speed)`)
  const only = w.map(t => ({ ms: t.ms, voices: [roar(70)] })), x = play(only, { tail: 0 }).out, plain = play(world(260, 50, 0), { tail: 0 }).out
  const v = levels(x, 0.1).slice(10), u = levels(plain, 0.1).slice(10), mean = u.reduce((a, b) => a + b, 0) / u.length
  const dip = Math.min(...v) - mean, usual = Math.min(...u) - mean
  check(dip > usual - 1, `the roar never drops: its quietest tenth of a second is ${dip.toFixed(1)} dB under the mean (${usual.toFixed(1)} at the world's own speed)`)
  const steps = a => Math.max(...a.slice(1).map((y, i) => Math.abs(y - a[i])))
  check(steps(v) < steps(u) + 1, `nor jumps: at most ${steps(v).toFixed(1)} dB from one tenth to the next (${steps(u).toFixed(1)})`)
  check(jump(x) < 1.3 * jump(plain), `nor clicks: the largest step between samples is ${(jump(x) / jump(plain)).toFixed(2)} of the usual`)
}

// 3. However long a tick takes, what goes on goes on; paused, it stops.
{
  const q = new Processor(), L = new Float32Array(128), R = new Float32Array(128)
  const run = s => { let e = 0, n = 0; for (let t = 0; t < s; t += BLOCK) { q.process([], [[L, R]]); for (const x of L) { e += x * x; n++ } } return db(e / n) }
  for (let k = 0; k < 40; k++) { q.port.onmessage({ data: { type: 'packets', buf: packet(k, [roar(70)]), ms: 50, speed: 1 } }); run(0.05) }
  const was = run(1)
  run(28)
  const is = run(1)
  check(Math.abs(is - was) < 1, `a tick that takes 30 s: the roar holds (${(is - was).toFixed(1)} dB)`)
  q.port.onmessage({ data: { type: 'paused', paused: true } })
  run(1)
  check(run(0.5) < was - 60, 'paused, it is silent within a second')
  q.port.onmessage({ data: { type: 'paused', paused: false } })
  q.port.onmessage({ data: { type: 'busy', busy: true } })
  for (let k = 0; k < 4; k++) { q.port.onmessage({ data: { type: 'packets', buf: packet(50 + k, [roar(70)]), ms: 50, speed: 1 } }) }
  run(1)
  check(run(0.5) < was - 60, 'and so it is while the worker is busy with something else')
}

// 4. A fire that is twice as loud with each slow tick grows evenly, not by steps.
{
  const x = play(world(9, k => k < 3 ? 50 : 1000, 0, k => k < 3 ? 60 : 60 + 3 * (k - 2)), { tail: 1 }).out
  const v = levels(x, 0.25), rise = v.slice(4, -2).map((y, i, a) => i >= 2 ? y - a[i - 2] : 0)
  check(Math.max(...rise) < 3.4 && v.at(-2) - v[3] > 14, `a growing fire glides (at most ${Math.max(...rise).toFixed(1)} dB in half a second, ${(v.at(-2) - v[3]).toFixed(0)} in all)`)
}

// 5. Fast. Up to four times its own speed the pops all sound; at sixteen times
// none that begins once it runs so, while the roar stays as it is.
{
  const w = world(400, 12.5, 1), r = play(w, { speed: 4, per: 2 })
  check(once(w, r), `4 times its speed: ${count(w)} pops in, ${r.shots.length} out, each once`)
  const fast = play(world(2000, 3.125, 1), { speed: 16, per: 11 })
  const later = fast.shots.filter(s => s.at > 1).length
  check(later === 0, `16 times: ${later} pops after the first second`)
  const loud = a => { const v = levels(a, 1); return v.slice(2, 5).reduce((p, q) => p + q, 0) / 3 }
  const off = loud(play(world(2000, 3.125, 0), { speed: 16, per: 11 }).out) - loud(play(world(120, 50, 0)).out)
  check(Math.abs(off) < 1, `16 times: the roar is as loud as at its own speed (${off.toFixed(1)} dB)`)
  // (Asked for 16, but the computer only manages 2: then everything is heard.)
  const s = world(200, 25, 1), t = play(s, { speed: 16, per: 4 })
  check(once(s, t), `16 times asked for and 2 got: ${count(s)} pops in, ${t.shots.length} out`)
}

// 6. Ticks held up on their way (a busy page) and then let go together: all
// there, none in a heap.
{
  const w = world(120, 50, 3), r = play(w, { late: k => k >= 40 && k < 48 ? (48 - k) * 0.05 : 0 })
  const own = crowd(play(world(60, 50, 3)).shots, 0.05), most = crowd(r.shots, 0.05)
  check(once(w, r) && most <= 4 * own, `eight ticks held up and let go at once: ${r.shots.length} of ${count(w)} pops, at most ${most} in 50 ms (${own} otherwise)`)
}

// 7. How late a sound is at the world's own speed, from when its tick was done.
{
  const w = world(200, 50, 1), wobble = k => 0.004 * ((k * 7919) % 5), r = play(w, { late: wobble })
  const lag = r.shots.map((s, i) => s.at - r.done[i] + 0.05 - 0.025).slice(40, 180), mean = lag.reduce((a, b) => a + b, 0) / lag.length
  check(mean < 0.150 && Math.max(...lag) < 0.2, `a pop is heard ${(mean * 1000).toFixed(0)} ms after it happened (at most ${(Math.max(...lag) * 1000).toFixed(0)})`)
}

// 8. Words keep their own pace in a slow world: 12 ticks of them take 0.6 s
// though the world needs 3.6 s, without a break, and at their own pitch.
{
  const N = 12, w = Array.from({ length: 24 }, (_, k) => {
    const j = k - 6
    if (j < 0 || j >= N) return { ms: 300, voices: [] }
    const told = j ? Math.min(j + 12, N) : 0, to = Math.min(j + 13, N)
    return { ms: 300, voices: [words(6, j ? told : 0, to - (j ? told : 0))] }
  })
  const x = play(w).out, v = levels(x, 0.02), top = Math.max(...v), on = v.map(y => y > top - 12)
  const first = on.indexOf(true), last = on.lastIndexOf(true), holes = on.slice(first, last).filter(y => !y).length
  check(Math.abs((last - first + 1) * 0.02 - 0.6) < 0.1 && holes === 0, `0.6 s of words take ${((last - first + 1) * 0.02).toFixed(2)} s in a world six times too slow, with ${holes} holes`)
  const from = Math.round((first * 0.02 + 0.1) * sampleRate), match = lag => { let a = 0; for (let i = from; i < from + 15000; i++) a += x[i] * x[i + lag]; return a }
  let best = 200
  for (let lag = 200; lag < 700; lag++) if (match(lag) > match(best)) best = lag
  check(Math.abs(sampleRate / best - 130) < 3, `at their own pitch (${(sampleRate / best).toFixed(0)} Hz)`)
}

// 9. The same with what the sandbox itself says: a whole sentence and a cry, told in
// real packets (fv-wasm/tests/sound_sandbox.rs, says), at many speeds, and in a world
// that slows down in the middle of them.
for (const [what, file] of [['a sentence', 'sentence.bin'], ['a cry', 'cry.bin']]) {
  const all = readFileSync(new URL(`voices/${file}`, import.meta.url)), raw = []
  for (let at = 0; at < all.length;) { const n = all.readUInt32LE(at); raw.push(new Uint8Array(all.subarray(at + 4, at + 4 + n))); at += 4 + n }
  /** From the first sound to the last, s, and the silences over 40 ms between, s. */
  const heard = ms => {
    const x = play(raw.map((raw, k) => ({ raw, voices: [], ms: ms(k) }))).out, v = levels(x, 0.01), top = Math.max(...v), on = v.map(y => y > top - 35)
    const first = on.indexOf(true), last = on.lastIndexOf(true)
    let still = 0, quiet = 0
    for (let k = first; k <= last; k++) { if (on[k]) { if (quiet > 4) still += quiet; quiet = 0 } else quiet++ }
    return { long: (last - first + 1) / 100, still: still / 100 }
  }
  const own = heard(() => 50), out = []
  for (const ms of [100, 200, 300, 500, 1000, 3000]) { const h = heard(() => ms); out.push({ ms: `${ms} ms`, ...h }) }
  out.push({ ms: 'slowing from 50 ms to 2 s in the middle', ...heard(k => k < 30 ? 50 : 2000) })
  const bad = out.filter(h => Math.abs(h.long - own.long) > 0.06 || h.still > own.still + 0.05)
  check(own.long > 0.8 && bad.length === 0, `${what} takes ${own.long.toFixed(2)} s at every speed, ${out.map(h => h.long.toFixed(2)).join(', ')}, with no silences${bad.length ? `: but ${JSON.stringify(bad)}` : ''}`)
}

// 10. Nothing is played for half an hour (a call holds the audio up) while three
// people breathe and a fire pops: what waits stays small, and it goes on after.
{
  const q = new Processor(), L = new Float32Array(128), R = new Float32Array(128), N = 36000
  let most = 0
  for (let k = 0; k < N; k++) {
    const voices = [roar(60), pop(0.5, seed++)]
    for (const who of [1, 2, 3]) { const j = (k + 20 * who) % 60, w = words(k - j, j ? 60 : 0, j ? 0 : 60); w.voice.who = who; voices.push(w) }
    q.port.onmessage({ data: { type: 'packets', buf: packet(k, voices), ms: 50, ticks: 1, speed: 1 } })
    if (k % 100 === 0) most = Math.max(most, q.queue.reduce((n, t) => n + t.singles.length + t.lasting.reduce((m, h) => m + 1 + (h.sung?.lines.length ?? 0), 0) + [...t.sung?.values() ?? []].reduce((m, s) => m + 1 + s.h.sung.lines.length, 0), 0))
  }
  check(most < 400, `half an hour unplayed: at most ${most} things wait`)
  let e = 0
  for (let k = 0; k < 40 * 19; k++) { if (k % 19 === 0) q.port.onmessage({ data: { type: 'packets', buf: packet(N + k / 19, [roar(60)]), ms: 50, ticks: 1, speed: 1 } }); q.process([], [[L, R]]); for (const x of L) e += Number.isFinite(x) ? x * x : Infinity }
  check(e > 0 && e < Infinity && q.held() < 3, `and two seconds after it goes on, ${q.held().toFixed(1)} ticks wait`)
}

assert.ok(Processor)
process.exit(fails.length ? 1 : 0)

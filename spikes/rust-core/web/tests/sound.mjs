// node tests/sound.mjs  (needs the full build in dist, like sandbox.mjs)
// BROWSER=webkit node tests/sound.mjs
// Live sound in the sandbox: off by default (no AudioContext, no packets),
// started by a click, packets flow once a fire burns, the worklet renders
// them (frames advance, the level is not zero), and off again stops the
// packets. What the sound node plays is recorded on its way to the speakers
// (WAV=out.wav keeps it) and checked for gaps, silence while muted and growing delay; clicks are checked in tests/sound-worklet-node.mjs, on a roar with no pops. The DSP itself is checked without a browser by
// tests/sound-worklet-node.mjs.
import { writeFileSync } from 'node:fs'
import { pw, serve } from './lib.mjs'

const server = process.env.SANDBOX_URL ? { url: process.env.SANDBOX_URL, stop() {} } : await serve(4186)
const fails = []
const check = (ok, what) => { console.log(`${ok ? 'PASS' : 'FAIL'} ${what}`); if (!ok) fails.push(what) }

const engine = process.env.BROWSER ?? 'chromium'
const browser = engine === 'chromium'
  ? await pw.chromium.launch({ args: ['--enable-unsafe-swiftshader', '--use-angle=swiftshader', '--ignore-gpu-blocklist'] })
  : await pw[engine].launch()
const page = await (await browser.newContext({ viewport: { width: 1100, height: 700 } })).newPage()
// Record what the sound node plays, and count the page's AudioContexts.
// (In a worklet of its own, on the audio thread: this page draws in software,
// and a recorder on its main thread loses blocks.)
await page.addInitScript(() => {
  const rec = window.recorded = { contexts: 0, rate: 0, blocks: [] }
  const Context = window.AudioContext
  window.AudioContext = class extends Context { constructor(...a) { super(...a); rec.contexts++ } }
  const recorder = URL.createObjectURL(new Blob([`registerProcessor('recorder', class extends AudioWorkletProcessor {
    constructor() { super(); this.buf = new Float32Array(8192); this.n = 0 }
    process([input]) {
      for (let i = 0; i < 128; i++) { this.buf[this.n++] = input[0]?.[i] ?? 0; this.buf[this.n++] = input[1]?.[i] ?? 0 }
      if (this.n === 8192) { this.port.postMessage(this.buf, [this.buf.buffer]); this.buf = new Float32Array(8192); this.n = 0 }
      return true
    }
  })`], { type: 'text/javascript' }))
  const add = AudioWorklet.prototype.addModule
  AudioWorklet.prototype.addModule = async function (...a) { await add.call(this, recorder); return add.apply(this, a) }
  const connect = AudioNode.prototype.connect
  AudioNode.prototype.connect = function (to, ...rest) {
    if (this instanceof AudioWorkletNode && to instanceof AudioDestinationNode) {
      const tap = new AudioWorkletNode(this.context, 'recorder', { channelCount: 2, channelCountMode: 'explicit' })
      rec.rate = this.context.sampleRate
      tap.port.onmessage = ({ data }) => rec.blocks.push(data)
      connect.call(this, tap)
      connect.call(tap, this.context.destination)
    }
    return connect.call(this, to, ...rest)
  }
})
const errors = []
page.on('pageerror', e => { errors.push(e.message); console.error(`page: ${e.message}`) })

const sound = () => page.evaluate(() => window.sandbox.soundDebug)
const until = async (what, f, timeout = 120_000) => {
  const t0 = Date.now()
  for (;;) {
    const err = await page.evaluate(() => window.error ?? null).catch(() => null)
    if (err) throw new Error(`${what}: page error: ${err}`)
    const v = await f()
    if (v) { console.log(`  ${what}: ${Date.now() - t0} ms`); return v }
    if (Date.now() - t0 > timeout) throw new Error(`${what}: timed out`)
    await page.waitForTimeout(100)
  }
}

try {
  await page.goto(`${server.url}index.html?autostart=1&scene=ground&size=24,24,16&threads=2&webgl=1&speed=1`)
  await until('first view', async () => ((await page.evaluate(() => window.sandbox?.stats?.tick ?? 0).catch(() => 0)) >= 1), 300_000)

  // Off by default: no packets came, and no AudioContext exists.
  const before = await sound()
  check(before.on === false && before.packets === 0 && before.state === 'off' && await page.evaluate(() => window.recorded.contexts) === 0, `sound off by default (${JSON.stringify(before)})`)

  // A click starts it (the browser's user-gesture rule).
  await page.click('#sound')
  await until('sound on', async () => (await sound()).state === 'running', 20_000)
  check((await sound()).state === 'running', `AudioContext running (${(await sound()).state})`)

  // Light a fire in the middle: packets and rendered frames follow.
  const box = await page.locator('#screen').boundingBox()
  const mid = { x: box.x + box.width / 2, y: box.y + box.height / 2 }
  // Kindling (substance 10), which catches: a block of wood here never did,
  // and the torch lit the grass, whose fire was out before the zoom (bug 192).
  await page.click('button[data-tool="place"]')
  await page.selectOption('#substance', '10')
  await page.mouse.click(mid.x, mid.y)
  // Time for the block to be in the world before the torch meets it.
  await page.waitForTimeout(1500)
  await page.click('button[data-tool="ignite"]')
  await page.mouse.move(mid.x, mid.y)
  await page.mouse.down()
  await page.waitForTimeout(2500)
  await page.mouse.up()
  const p0 = (await sound()).packets
  await until('packets flow', async () => (await sound()).packets > p0 + 5)
  const f0 = (await sound()).processed
  await until('the worklet renders', async () => (await sound()).processed > f0)
  // The fire is audible: some rendered block in the next seconds is not silent.
  let heard = 0
  for (let k = 0; k < 100 && !heard; k++) { heard = (await sound()).rms; await page.waitForTimeout(100) }
  check(heard > 0 && (await sound()).fire > 0, `the fire is heard (block rms ${heard}, ${(await sound()).fire} of the fire's own voices)`)

  // No growing delay: the ticks waiting to be played stay few.
  let queued = 0
  for (let k = 0; k < 50; k++) { queued = Math.max(queued, (await sound()).queued); await page.waitForTimeout(100) }
  check(queued <= 6, `at most ${queued} ticks wait to be played (≤ 6)`)

  // Zoomed in it is louder. The fire itself wavers and then dies (by three
  // times within seconds on 2 Jan, bug 189; locally one reading out came in
  // a burst as loud as near, at the same turn in each of three runs), so
  // near and out are heard in turn, six times each, and compared pair by
  // pair: the middle of the six ratios must be at least 2, so one burst
  // can't decide it either way. A pair with both silent (the fire out) says
  // nothing and is left out; at least four must count. The bar stays at twice
  // as loud: the ears stay 1.6 m over the ground looked at and zoom changes
  // how wide the view is (sound_view's width), so there is no plain
  // distance to work it from.
  const loudness = async () => { let e = 0; await page.waitForTimeout(700); for (let k = 0; k < 15; k++) { e += (await sound()).rms ** 2; await page.waitForTimeout(100) } return Math.sqrt(e / 15) }
  const zoom = async (button, times) => { for (let k = 0; k < times; k++) await page.evaluate(b => document.querySelector(b).click(), button) }
  await zoom('#zoomIn', 15)
  const fireBefore = (await sound()).fire
  const pairs = []
  for (let k = 0; k < 6; k++) {
    const near = await loudness()
    await zoom('#zoomOut', 9)
    const out = await loudness()
    await zoom('#zoomIn', 9)
    if (near > 0 || out > 0) pairs.push(out > 0 ? near / out : Infinity)
  }
  const fireAfter = (await sound()).fire
  check(fireAfter > fireBefore, `the fire still burns through the pairs (${fireAfter - fireBefore} of its voices meanwhile)`)
  const middle = [...pairs].sort((a, b) => a - b)[Math.floor(pairs.length / 2)]
  check(pairs.length >= 4 && middle >= 2, `zoomed in is louder (near over out, pair by pair: ${pairs.map(r => r.toPrecision(2)).join(', ')}; middle ${middle?.toPrecision(2)}, at least 2)`)

  // Volume at 0 mutes.
  // Where the recording was when the mute and the unmute went (a recorded
  // block is 4096 frames, about 0.09 s, so this is to within one).
  const frames = () => page.evaluate(() => window.recorded.blocks.length * 4096)
  const mutedAt = await frames()
  await page.locator('#volume').fill('0')
  await page.waitForTimeout(600)
  let muted = Infinity
  for (let k = 0; k < 10; k++) { muted = Math.min(muted, (await sound()).rms); await page.waitForTimeout(100) }
  check(muted === 0, `volume 0 mutes (rms ${muted})`)
  const unmutedAt = await frames()
  await page.locator('#volume').fill('60')

  // Off again: the packets stop.
  await page.click('#sound')
  await until('sound off', async () => (await sound()).on === false)
  await page.waitForTimeout(500)
  const p1 = (await sound()).packets
  await page.waitForTimeout(1500)
  check((await sound()).packets === p1, 'no packets with sound off')
  check((await sound()).state === 'suspended', `the audio stopped (${(await sound()).state})`)

  // What was played: a click is a jump between two samples far beyond what
  // the sound round it does (muting and stopping were on the recording too).
  const { rate, b64 } = await page.evaluate(() => {
    const { rate, blocks } = window.recorded
    const s = new Float32Array(blocks.length * 8192)
    blocks.forEach((b, n) => s.set(b, n * 8192))
    const b = new Uint8Array(s.buffer)
    let t = ''
    for (let i = 0; i < b.length; i += 32768) t += String.fromCharCode(...b.subarray(i, i + 32768))
    return { rate, b64: btoa(t) }
  })
  const pcm = new Float32Array(new Uint8Array(Buffer.from(b64, 'base64')).buffer)
  if (process.env.WAV) writeWav(process.env.WAV, rate, pcm)
  const gaps = gapsIn(pcm, rate)
  check(gaps.length === 0, `no gaps in the sound (${gaps.slice(0, 5).map(g => `${g.toFixed(3)} s`).join(', ') || 'none'})`)
  // Muted, silence: every sample from a block and 0.05 s after the mute to
  // the unmute is 0 (so no jump while muted either). Clicks themselves are
  // checked in tests/sound-worklet-node.mjs on a roar with no pops: here the
  // fire's own pops, real sounds, can't be told from clicks (bug 189, 2 Jan).
  const quietFrom = mutedAt + 4096 + Math.round(0.05 * rate), quietTo = Math.min(unmutedAt, pcm.length / 2)
  let loudest = 0
  for (let i = quietFrom; i < quietTo; i++) loudest = Math.max(loudest, Math.abs(pcm[2 * i]), Math.abs(pcm[2 * i + 1]))
  check(quietTo > quietFrom && loudest === 0, `silence while muted (${((quietTo - quietFrom) / rate).toFixed(2)} s from 0.05 s after the mute, largest sample ${loudest})`)
} catch (e) {
  check(false, String(e))
}

/** Where the sound drops out: exact silence for 1.5 to 100 ms with sound on
 * both sides (longer is muting, or nothing to hear). */
function gapsIn(pcm, rate) {
  const n = pcm.length / 2, out = []
  for (let i = 1, from = -1; i < n; i++) {
    const silent = pcm[2 * i] === 0 && pcm[2 * i + 1] === 0
    if (silent && from < 0) from = i
    else if (!silent && from >= 0) { if (from > 1 && i - from > rate * 0.0015 && i - from < rate * 0.1) out.push(from / rate); from = -1 }
  }
  return out
}

function writeWav(path, rate, pcm) {
  const b = Buffer.alloc(44 + pcm.length * 2)
  b.write('RIFF', 0); b.writeUInt32LE(36 + pcm.length * 2, 4); b.write('WAVEfmt ', 8); b.writeUInt32LE(16, 16)
  b.writeUInt16LE(1, 20); b.writeUInt16LE(2, 22); b.writeUInt32LE(rate, 24); b.writeUInt32LE(rate * 4, 28); b.writeUInt16LE(4, 32); b.writeUInt16LE(16, 34)
  b.write('data', 36); b.writeUInt32LE(pcm.length * 2, 40)
  pcm.forEach((v, i) => b.writeInt16LE(Math.round(Math.max(-1, Math.min(1, v)) * 32767), 44 + 2 * i))
  writeFileSync(path, b)
}
check(errors.length === 0, `no page errors (${errors.length})`)
await browser.close()
server.stop()
process.exit(fails.length ? 1 : 0)

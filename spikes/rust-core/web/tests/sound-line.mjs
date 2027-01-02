// node tests/sound-line.mjs  (needs a browser, but no build; to run by hand: it goes
// by real time, which a machine busy with other things hasn't got, so CI doesn't)
// A page that is slow to draw must not hold the sound up: the world's worker sends
// its packets straight to the audio thread. Here a made-up worker sends a pop
// each 50 ms while the page is busy for 250 ms at a time, first down the line
// and then by way of the page (as it was), and what is played is recorded.
import { createServer } from 'node:http'
import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import { pw, WEB } from './lib.mjs'

const fails = []
const check = (ok, what) => { console.log(`${ok ? 'PASS' : 'FAIL'} ${what}`); if (!ok) fails.push(what) }
const WORKER = `
  let line = null, tick = 0, at = 0
  const packet = () => {
    const v = new DataView(new ArrayBuffer(8 + 60))
    v.setUint8(0, 83); v.setUint8(1, 1); v.setUint16(2, 1, true); v.setUint32(4, tick++, true)
    v.setUint8(8, 1); v.setUint8(10, 17); v.setUint32(24, tick, true)
    for (let b = 4; b < 8; b++) v.setFloat32(28 + 4 * b, 1e6, true)
    v.setFloat32(60, 2000, true); v.setFloat32(64, 1260, true)
    return v.buffer
  }
  onmessage = ({ data }) => {
    line = data.port
    at = performance.now()
    const t0 = at
    const go = () => {
      const now = performance.now(), buf = packet(), m = { type: 'packets', buf, ticks: 1, ms: now - at, speed: 1 }
      at = now
      if (line) line.postMessage(m, [buf]); else postMessage(m, [buf])
      setTimeout(go, Math.max(0, t0 + 50 * tick - performance.now()))
    }
    go()
  }`
const RECORDER = `registerProcessor('recorder', class extends AudioWorkletProcessor {
  constructor() { super(); this.all = []; this.port.onmessage = () => this.port.postMessage(this.all) }
  process([input]) { this.all.push(input[0] ? input[0].slice() : new Float32Array(128)); return true }
})`
const files = { '/': ['text/html', '<!doctype html><title>line</title>'], '/sound-worklet.js': ['text/javascript', readFileSync(join(WEB, 'public/sound-worklet.js'))], '/recorder.js': ['text/javascript', RECORDER], '/worker.js': ['text/javascript', WORKER] }
const server = createServer((q, a) => { const f = files[q.url]; a.writeHead(f ? 200 : 404, { 'content-type': f?.[0] ?? 'text/plain' }); a.end(f?.[1] ?? '') })
await new Promise(ok => server.listen(4191, '127.0.0.1', ok))
const browser = await pw.chromium.launch({ args: ['--autoplay-policy=no-user-gesture-required'] })
const page = await browser.newPage()
page.on('pageerror', e => check(false, `page: ${e.message}`))
await page.goto('http://127.0.0.1:4191/')
const run = straight => page.evaluate(async straight => {
  const ctx = new AudioContext()
  await ctx.audioWorklet.addModule('/sound-worklet.js')
  await ctx.audioWorklet.addModule('/recorder.js')
  const node = new AudioWorkletNode(ctx, 'fv-sound', { outputChannelCount: [2] }), tap = new AudioWorkletNode(ctx, 'recorder')
  node.connect(tap); tap.connect(ctx.destination)
  await ctx.resume()
  const worker = new Worker('/worker.js')
  if (straight) {
    const line = new MessageChannel()
    node.port.postMessage({ type: 'line', port: line.port1 }, [line.port1])
    worker.postMessage({ port: line.port2 }, [line.port2])
  } else {
    worker.onmessage = ({ data }) => node.port.postMessage(data, [data.buf])
    worker.postMessage({ port: null })
  }
  // The page draws for 250 ms at a time.
  for (const end = performance.now() + 8000; performance.now() < end;) {
    for (const t = performance.now() + 250; performance.now() < t;);
    await new Promise(ok => setTimeout(ok))
  }
  worker.terminate()
  const all = await new Promise(ok => { tap.port.onmessage = e => ok(e.data); tap.port.postMessage(0) })
  const rate = ctx.sampleRate
  await ctx.close()
  // When each pop began: 5 ms of quiet, and then sound.
  const at = []
  let quiet = 0
  all.forEach((b, k) => b.forEach((x, i) => { if (Math.abs(x) > 0.002) { if (quiet > 0.005 * rate) at.push((k * 128 + i) / rate); quiet = 0 } else quiet++ }))
  return at
}, straight)
const gaps = at => { const g = at.slice(20).map((t, i, a) => i ? (t - a[i - 1]) * 1000 : 50); return { n: at.length, least: Math.min(...g), most: Math.max(...g) } }
try {
  const line = gaps(await run(true)), round = gaps(await run(false))
  // (Against each other: how even either is goes by what else the machine is at.)
  const say = g => `${g.least.toFixed(0)} to ${g.most.toFixed(0)} ms after the last (${g.n} pops)`
  check(line.n > 20 && line.most - line.least < 0.6 * (round.most - round.least), `a pop each 50 ms comes ${say(line)} straight down the line; by way of the page, ${say(round)}`)
} catch (e) { check(false, String(e)) }
await browser.close()
server.close()
process.exit(fails.length ? 1 : 0)

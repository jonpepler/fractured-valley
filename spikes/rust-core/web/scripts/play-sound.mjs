// node scripts/play-sound.mjs PLAN.json PACKETS OUT.f32
// Plays packets through the page's own worklet, each when it is said to come,
// and writes what comes out (48 kHz, two channels, f32): for films of a world
// that runs slow or fast (fv-sandbox/examples/slow_film.rs). The plan is a list of
// messages: { at (s), from, to (bytes of PACKETS), ticks, ms, speed }, or { at, reset }.
import { readFileSync, writeFileSync } from 'node:fs'

globalThis.sampleRate = 48000
let Processor
globalThis.registerProcessor = (_, cls) => { Processor = cls }
globalThis.AudioWorkletProcessor = class { constructor() { this.port = { onmessage: null, postMessage() {} } } }
await import('../public/sound-worklet.js')

const [plan, packets, out] = process.argv.slice(2)
const { seconds, volume, mail } = JSON.parse(readFileSync(plan, 'utf8')), bytes = readFileSync(packets)
const q = new Processor(), hear = data => q.port.onmessage({ data })
hear({ type: 'volume', v: volume })
const blocks = Math.round(seconds * sampleRate / 128), all = new Float32Array(blocks * 256), L = new Float32Array(128), R = new Float32Array(128)
for (let k = 0; k < blocks; k++) {
  while (mail.length && mail[0].at <= k * 128 / sampleRate) {
    const m = mail.shift()
    if (m.reset) hear({ type: 'reset' })
    else hear({ type: 'packets', buf: new Uint8Array(bytes.subarray(m.from, m.to)).buffer, ticks: m.ticks, ms: m.ms, speed: m.speed })
  }
  q.process([], [[L, R]])
  for (let i = 0; i < 128; i++) { all[256 * k + 2 * i] = L[i]; all[256 * k + 2 * i + 1] = R[i] }
}
writeFileSync(out, new Uint8Array(all.buffer))

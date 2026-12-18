// The browser's memory in a big fire: the fixed valley fire of fv-wasm's
// `probe::fire` on the threaded build in Chromium, its WebAssembly memory
// against the same run natively. The memory never shrinks, so what the
// fire's peak leaves behind as holes stays; the gate is under twice the
// native run's most held at once. Not in CI: the run takes about 9 minutes.
//
// 18 Dec, on b8fc2d4 (3 workers, the view at 10 cm): 2,210 MB at tick
// 400 against 1,661 MB native, 1.33×. With split windows off (as before
// 3b9bb20) both grow with the fire, 3,766 MB against 3,044 MB: what grew
// 15–20 MB a tick in the browser was the fire's one big window, not a leak.
// The single-threaded build in Node gives about the same (40 cm view:
// 2,029 MB against 1,574 MB).
//
//   cargo run --release -p fv-wasm --example fire_memory -- 100 400 1   (prints peak_bytes)
//   node tests/memory.mjs [metres] [ticks] [detail] [threads] [native peak_bytes]
import { pw, serve } from './lib.mjs'

const [metres = '100', ticks = '400', detail = '1', threads = '3', native] = process.argv.slice(2)
const server = await serve(4188)
const browser = await pw.chromium.launch()
const page = await browser.newPage()
page.on('pageerror', e => console.error(`page: ${e.message}`))
await page.goto(`${server.url}memory.html?metres=${metres}&ticks=${ticks}&detail=${detail}&threads=${threads}`)
await page.waitForFunction(() => window.result || window.error, null, { timeout: 4 * 3600_000, polling: 1000 })
const { result, error } = await page.evaluate(() => ({ result: window.result, error: window.error }))
await browser.close()
server.stop()
if (error) { console.error(error); process.exit(1) }
const mb = b => (b / 1e6).toFixed(0)
result.bytes.forEach((b, i) => console.log(`tick ${(i + 1) * result.every}: ${mb(b)} MB`))
console.log(JSON.stringify({ metres: result.metres, ticks: result.ticks, detail: result.detail, threads: result.threads, peak_bytes: result.peak, seconds: Math.round(result.seconds) }))
if (native) {
  const ratio = result.peak / +native
  console.log(`WebAssembly peak ${mb(result.peak)} MB, ${ratio.toFixed(2)}× the native ${mb(+native)} MB`)
  if (!(ratio < 2)) process.exit(1)
}

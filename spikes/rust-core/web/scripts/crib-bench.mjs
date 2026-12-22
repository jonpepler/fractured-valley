// node scripts/crib-bench.mjs [metres] [warm] [ticks] [threads]
// The crib fire (fv-wasm/src/bench.rs) timed in Chromium on `threads`
// workers, by phase; the same as natively:
//   RAYON_NUM_THREADS=3 cargo run --release -p fv-wasm --features phase-timing,fv-core/parallel --example crib_bench -- 50 600 50
// BROWSER=webkit for WebKit; ST=1 adds the single-threaded build.
import { pw, serve } from '../tests/lib.mjs'

const [m = 50, warm = 600, ticks = 50, threads = 3] = process.argv.slice(2).map(Number)
const server = await serve(4189)
const browser = await pw[process.env.BROWSER ?? 'chromium'].launch()
const page = await browser.newPage()
page.on('pageerror', e => console.error(`page: ${e.message}`))
await page.goto(`${server.url}speed.html?crib=${m}&warm=${warm}&ticks=${ticks}&threads=${threads}&st=${process.env.ST ?? 0}`)
await page.waitForFunction(() => window.result || window.error, null, { timeout: 7_200_000, polling: 1000 })
const r = await page.evaluate(() => window.result ?? { error: window.error })
console.log(JSON.stringify(r))
await browser.close()
server.stop()

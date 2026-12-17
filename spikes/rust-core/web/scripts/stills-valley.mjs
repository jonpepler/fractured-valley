// node scripts/stills-valley.mjs OUTDIR [metres...]
// Stills of the generated valley with a grass fire burning, its edge in
// view, the level tint off then on (the same frame): for checking that the
// levels don't show. Chromium (SwiftShader), WebGL2. Prints the view's
// timings too: first tick on screen, whole valley drawn, ms a frame.
//
//   node scripts/stills-valley.mjs stills 50 100
import { mkdirSync, writeFileSync } from 'node:fs'
import { join, resolve } from 'node:path'
import { pw, serve } from '../tests/lib.mjs'

const out = resolve(process.argv[2] ?? 'stills')
const widths = process.argv.slice(3).map(Number)
mkdirSync(out, { recursive: true })
const server = process.env.SANDBOX_URL ? { url: process.env.SANDBOX_URL, stop() {} } : await serve(4187)
const browser = await pw.chromium.launch({ args: ['--enable-unsafe-swiftshader', '--use-angle=swiftshader', '--ignore-gpu-blocklist'] })
for (const m of widths.length ? widths : [50, 100]) {
  const page = await browser.newPage({ viewport: { width: 1280, height: 800 } })
  page.on('pageerror', e => console.error(`page: ${e.message}`))
  const t0 = Date.now()
  await page.goto(`${server.url}index.html?autostart=1&scene=generated&metres=${m}&threads=3&webgl=1&frames=manual${process.env.ZOOM !== undefined ? `&zoom=${process.env.ZOOM}` : ""}`)
  await page.waitForFunction(() => window.sandbox?.stats?.tick >= 1, null, { timeout: 600_000 })
  const first = Date.now() - t0
  await page.keyboard.press(' ')
  await page.waitForFunction(() => window.sandbox.stats.levels?.unsummarised === 0, null, { timeout: 900_000, polling: 250 })
  const filled = Date.now() - t0 - first
  // Draw one frame (the page draws only when asked: this machine's
  // software GPU takes seconds a frame), and wait for it.
  const drawOnce = async () => {
    // (The screen remakes a valley's drawing at most twice a second.)
    await page.waitForTimeout(600)
    const n = await page.evaluate(() => window.sandbox.drawn ?? 0)
    await page.evaluate(() => window.sandbox.requestDraw())
    await page.waitForFunction(n => (window.sandbox.drawn ?? 0) > n, n, { timeout: 600_000, polling: 100 })
    await page.waitForTimeout(500)
  }
  const box = await page.locator('#screen').boundingBox()
  const fire = { x: box.x + box.width * Number(process.env.FX ?? 0.56), y: box.y + box.height * Number(process.env.FY ?? 0.6) }
  await page.evaluate(() => window.sandbox.setTool('ignite'))
  await page.selectOption('#brush', '3')
  const step = async n => {
    for (let k = 0; k < n; k++) {
      const before = await page.evaluate(() => window.sandbox.stats.tick)
      await page.evaluate(() => window.sandbox.post({ type: 'step' }))
      await page.waitForFunction(t => window.sandbox.stats.tick > t, before, { timeout: 120_000, polling: 20 })
    }
  }
  // The tool aims at what was last drawn.
  await drawOnce()
  // Hold the flame on the meadow (it takes a while to catch), then let it
  // spread.
  await page.mouse.move(fire.x, fire.y)
  await page.mouse.down()
  await step(Number(process.env.HOLD ?? 120))
  await page.mouse.up()
  await step(Number(process.env.AFTER ?? 240))
  // Close in on the fire, its edge (and the quiet land past it) in view.
  await page.evaluate(() => window.sandbox.centreAt(window.sandbox.aimed))
  const t1 = Date.now()
  for (let k = 0; k < Number(process.env.ZOOM_IN ?? (m >= 100 ? 6 : 4)); k++) await page.click('#zoomIn')
  // A new detail reaches the worker with the next frame drawn.
  await drawOnce()
  await page.waitForTimeout(1000)
  await page.waitForFunction(() => window.sandbox.stats.levels?.unsummarised === 0, null, { timeout: 900_000, polling: 250 })
  const refilled = Date.now() - t1
  const ms = []
  for (let k = 0; k < 3; k++) { await drawOnce(); ms.push(await page.evaluate(() => window.sandbox.lastDrawMs)) }
  const draw = ms.sort((a, b) => a - b)[1]
  writeFileSync(join(out, `valley-${m}m-fire.png`), await page.screenshot({ timeout: 600_000 }))
  await page.keyboard.press('l')
  await drawOnce()
  writeFileSync(join(out, `valley-${m}m-fire-tint.png`), await page.screenshot({ timeout: 600_000 }))
  const s = await page.evaluate(() => window.sandbox.stats)
  console.log(`${m} m: first tick on screen ${first} ms after load; whole valley drawn ${filled} ms later (at the fitted zoom's detail); after zooming in, drawn again in ${refilled} ms; a frame ${draw?.toFixed(1)} ms of the main thread with the fire in view; tick ${s.tick}, gaps ${s.energy_gap}/${s.mass_gap}, impossible ${s.first_impossible}, levels ${JSON.stringify(s.levels)}`)
  await page.close()
}
await browser.close()
server.stop()

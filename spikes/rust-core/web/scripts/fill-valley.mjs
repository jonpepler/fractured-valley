// node scripts/fill-valley.mjs [metres:zoom ...]
// How long the generated valley's view takes to fill in, in Chromium
// (SwiftShader, WebGL2, 3 workers), the world paused: from the first tick
// on screen until every brick is drawn, at the detail the zoom gives (zoom
// −3: 40 cm; the fitted zoom at 100 m: 40 cm), then after zooming in
// (`+` ZOOM_IN times: 10 cm) until it is drawn again.
//
//   node scripts/fill-valley.mjs 256:-3 100:0
import { pw, serve } from '../tests/lib.mjs'

const runs = (process.argv.slice(2).length ? process.argv.slice(2) : ['256:-3', '100:0']).map(a => a.split(':').map(Number))
const server = await serve(4188)
const browser = await pw.chromium.launch({ args: ['--enable-unsafe-swiftshader', '--use-angle=swiftshader', '--ignore-gpu-blocklist'] })
for (const [m, zoom] of runs) {
  const page = await browser.newPage({ viewport: { width: 1280, height: 800 } })
  page.on('pageerror', e => console.error(`page: ${e.message}`))
  const t0 = Date.now()
  await page.goto(`${server.url}index.html?autostart=1&scene=generated&metres=${m}&threads=3&webgl=1&frames=manual&zoom=${zoom}`)
  await page.waitForFunction(() => window.sandbox?.stats?.tick >= 1, null, { timeout: 600_000 })
  const first = Date.now() - t0
  await page.keyboard.press(' ')
  const drawOnce = async () => {
    await page.waitForTimeout(600)
    const n = await page.evaluate(() => window.sandbox.drawn ?? 0)
    await page.evaluate(() => window.sandbox.requestDraw())
    await page.waitForFunction(n => (window.sandbox.drawn ?? 0) > n, n, { timeout: 600_000, polling: 100 })
  }
  await drawOnce()
  const t1 = Date.now()
  await page.waitForFunction(() => window.sandbox.stats.levels?.unsummarised === 0, null, { timeout: 1_800_000, polling: 250 })
  const filled = Date.now() - t1
  await drawOnce()
  const mem = await page.evaluate(() => window.sandbox.memoryMB ?? null)
  let refill = ''
  const zoomIn = Number(process.env.ZOOM_IN ?? 4)
  // RUN=1: zoom in with the world running and a fire burning (a big fire
  // is slower than real time: no spare time between ticks).
  if (process.env.RUN === '1') {
    await page.evaluate(() => window.sandbox.setTool('ignite'))
    await page.selectOption('#brush', '3')
    const box = await page.locator('#screen').boundingBox()
    await page.mouse.move(box.x + box.width / 2, box.y + box.height / 2)
    await page.mouse.down()
    await page.keyboard.press(' ')
    await page.waitForFunction(t => window.sandbox.stats.tick > t + 20, await page.evaluate(() => window.sandbox.stats.tick), { timeout: 600_000 })
  }
  if (zoomIn > 0) {
    for (let k = 0; k < zoomIn; k++) await page.click('#zoomIn')
    const t2 = Date.now()
    await drawOnce()
    await page.waitForTimeout(1000)
    await page.waitForFunction(() => window.sandbox.stats.levels?.unsummarised === 0, null, { timeout: 1_800_000, polling: 250 })
    const took = Date.now() - t2
    await drawOnce()
    const at = (await page.textContent('#overlay')).match(/drawn at (10 cm|40 cm)/)?.[1]
    refill = `; zoomed in ${zoomIn}×${process.env.RUN === '1' ? ' with the world running (a flame held)' : ''}, drawn again at ${at} in ${(took / 1000).toFixed(1)} s`
  }
  console.log(`${m} m at zoom ${zoom}: first tick on screen ${(first / 1000).toFixed(1)} s after load; whole valley drawn ${(filled / 1000).toFixed(1)} s later${refill}${mem ? `; worker memory ${mem.toFixed(0)} MB` : ''}`)
  await page.close()
}
await browser.close()
server.stop()

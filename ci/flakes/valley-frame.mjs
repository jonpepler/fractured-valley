// How long the GPU takes over one frame of the sandbox's valley, before and
// after a fire is lit (WO31, bug 52: Chromium 153's software driver spends 20 to
// 90 s on something there). Run from spikes/rust-core/web once it is built:
//   node ../../../ci/flakes/valley-frame.mjs [path of a Playwright to use]
import { createRequire } from 'node:module'
import { busiest, busy, serve } from '../../spikes/rust-core/web/tests/lib.mjs'

const require = createRequire(`${process.cwd()}/`)
const pw = require(process.argv[2] ?? 'playwright')
const server = await serve(4330)
const browser = await pw.chromium.launch({ args: ['--enable-unsafe-swiftshader', '--use-angle=swiftshader', '--ignore-gpu-blocklist'] })
console.log(`Chromium ${browser.version()}`)
const stats = page => page.evaluate(() => window.sandbox?.stats ?? null).catch(() => null)
const until = async (page, f) => { for (const t0 = Date.now(); Date.now() - t0 < 300_000;) { const s = await stats(page); if (s && f(s)) return s; await page.waitForTimeout(50) } throw new Error('timed out') }

/** One frame asked for, and how long until the GPU has finished it. */
async function frame(page, what) {
  const cpu = busy()
  const r = await page.evaluate(async () => {
    const gl = document.getElementById('screen').getContext('webgl2'), px = new Uint8Array(4)
    const wait = () => { const t = performance.now(); gl.readPixels(0, 0, 1, 1, gl.RGBA, gl.UNSIGNED_BYTE, px); return Math.round(performance.now() - t) }
    const left = wait()
    const n = window.sandbox.drawn ?? 0
    window.sandbox.requestDraw()
    while ((window.sandbox.drawn ?? 0) <= n) await new Promise(r => setTimeout(r, 5))
    return { left, gpu: wait(), js: Math.round(window.sandbox.lastDrawMs) }
  })
  const s = await stats(page)
  console.log(`  ${what}: GPU ${r.gpu} ms after a draw call of ${r.js} ms (${r.left} ms left over from before); tick ${s.tick}, fine ${s.levels?.fine}; busiest: ${busiest(cpu)}`)
}

async function valley(name, { fire, tint, drawing }) {
  console.log(name)
  const page = await browser.newPage({ viewport: { width: 1100, height: 700 } })
  page.setDefaultTimeout(300_000)
  await page.goto(`${server.url}index.html?autostart=1&scene=generated&metres=16&threads=2&webgl=1&speed=4`)
  await until(page, s => s.tick >= 1 && s.levels)
  await page.evaluate(() => window.sandbox.setManualFrames(true))
  await frame(page, 'calm')
  await frame(page, 'calm again')
  if (drawing) await page.evaluate(() => window.sandbox.setManualFrames(false))
  const b = await page.locator('#screen').boundingBox()
  if (fire) {
    await page.click('button[data-tool="ignite"]')
    await page.mouse.move(b.x + b.width / 2, b.y + b.height / 2)
    await page.mouse.down()
    await page.waitForTimeout(3000)
    await page.mouse.up()
  }
  if (tint) await page.click('#tint')
  await until(page, s => s.tick >= 100)
  await page.click('#pause')
  await until(page, s => s.levels.unsummarised === 0)
  await page.evaluate(() => window.sandbox.setManualFrames(true))
  await page.waitForTimeout(500)
  await frame(page, 'paused')
  await frame(page, 'paused again')
  const cpu = busy(), t = Date.now()
  await page.screenshot({ timeout: 280_000 })
  console.log(`  screenshot ${Date.now() - t} ms; busiest: ${busiest(cpu)}`)
  await page.close()
}
await valley('calm valley', {})
await valley('calm valley, drawing all along', { drawing: true })
await valley('fire', { fire: true })
await valley('fire, drawing all along', { fire: true, drawing: true })
await valley('fire and tint, drawing all along (as the smoke test)', { fire: true, tint: true, drawing: true })
await browser.close()
server.stop()

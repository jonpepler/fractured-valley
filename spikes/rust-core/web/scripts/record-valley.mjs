// node scripts/record-valley.mjs OUT.mp4 [seconds]
// A recording of the generated valley on two levels, made with Playwright
// in Chromium and joined by ffmpeg, frame by frame as record-sandbox.mjs
// (one tick a frame at 20 a second: the world's real speed, whatever this
// machine manages). The page draws only when asked (`frames=manual`: this
// machine's software GPU takes seconds a frame at 10 cm), once a tick,
// after the valley has filled in. A grass fire is lit by holding the
// ignite tool on the meadow; the bricks round it refine while the rest
// stays coarse (which doesn't show: TINT=1 shows the levels); the camera
// then zooms in on it and turns.
//
//   METRES=50 THREADS=3 node scripts/record-valley.mjs out.mp4 20
import { execFileSync } from 'node:child_process'
import { mkdtempSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join, resolve } from 'node:path'
import { pw, serve } from '../tests/lib.mjs'

const out = resolve(process.argv[2] ?? 'valley.mp4')
const seconds = Number(process.argv[3] ?? 20)
const FPS = 20
const total = seconds * FPS
const server = await serve(4186)
const dir = mkdtempSync(join(tmpdir(), 'fv-rec-'))
const browser = await pw.chromium.launch({ args: ['--enable-unsafe-swiftshader', '--use-angle=swiftshader', '--ignore-gpu-blocklist'] })
const page = await browser.newPage({ viewport: { width: 1280, height: 720 } })
page.on('pageerror', e => console.error(`page: ${e.message}`))
await page.goto(`${server.url}index.html?autostart=1&scene=generated&metres=${process.env.METRES ?? 50}&threads=${process.env.THREADS ?? 3}&webgl=1&zoom=${process.env.ZOOM ?? 1}&frames=manual`)
await page.waitForFunction(() => window.sandbox?.stats?.tick >= 1, null, { timeout: 300_000 })
await page.keyboard.press(' ')
if (process.env.TINT === '1') await page.keyboard.press('l')
await page.waitForFunction(() => window.sandbox.stats.levels?.unsummarised === 0, null, { timeout: 900_000, polling: 250 })
const drawOnce = async () => {
  await page.waitForTimeout(550)
  const n = await page.evaluate(() => window.sandbox.drawn ?? 0)
  await page.evaluate(() => window.sandbox.requestDraw())
  await page.waitForFunction(n => (window.sandbox.drawn ?? 0) > n, n, { timeout: 600_000, polling: 50 })
}
await drawOnce()
const box = await page.locator('#screen').boundingBox()
const at = (fx, fy) => ({ x: box.x + box.width * fx, y: box.y + box.height * fy })
const tick = () => page.evaluate(() => window.sandbox.stats.tick)

// Where to light it: the meadow a little in front of the middle.
const fire = at(Number(process.env.FX ?? 0.56), Number(process.env.FY ?? 0.6))
const script = {
  8: async () => { await page.evaluate(() => window.sandbox.setTool('ignite')); await page.selectOption('#brush', '3'); await page.mouse.move(fire.x, fire.y); await page.mouse.down() },
  128: () => page.mouse.up(),
  // Closer: zoom in on the fire (the camera centres on it first).
  150: async () => { await page.evaluate(() => window.sandbox.centreAt(window.sandbox.aimed)); for (let k = 0; k < 3; k++) await page.click('#zoomIn') },
  260: () => page.evaluate(() => window.sandbox.turn(1)),
  330: () => page.evaluate(() => window.sandbox.turn(-1)),
}

const frames = []
for (let f = 0; f < total; f++) {
  if (script[f]) await script[f]()
  const before = await tick()
  await page.evaluate(() => window.sandbox.post({ type: 'step' }))
  await page.waitForFunction(t => window.sandbox.stats.tick > t, before, { timeout: 120_000, polling: 20 })
  await drawOnce()
  const name = `f${String(f).padStart(5, '0')}.jpg`
  writeFileSync(join(dir, name), await page.screenshot({ type: 'jpeg', quality: 90, timeout: 600_000 }))
  frames.push(name)
  if (f % 50 === 0) console.log(`frame ${f}/${total}: ${JSON.stringify(await page.evaluate(() => window.sandbox.stats.levels))}`)
}
const s = await page.evaluate(() => window.sandbox.stats)
console.log(`tick ${s.tick}, gaps ${s.energy_gap}/${s.mass_gap}, impossible ${s.first_impossible}, levels ${JSON.stringify(s.levels)}`)
await browser.close()
server.stop()
execFileSync('ffmpeg', ['-y', '-v', 'error', '-framerate', String(FPS), '-i', join(dir, 'f%05d.jpg'), '-vf', 'format=yuv420p', '-c:v', 'libx264', '-crf', '20', '-r', String(FPS), '-movflags', '+faststart', out])
rmSync(dir, { recursive: true })
console.log(`wrote ${out}: ${frames.length} frames, one tick each, at ${FPS} a second`)

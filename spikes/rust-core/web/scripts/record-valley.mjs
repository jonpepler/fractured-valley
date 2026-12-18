// node scripts/record-valley.mjs OUT.mp4 [seconds]
// A recording of the generated valley on two levels, made with Playwright
// in Chromium and joined by ffmpeg, frame by frame as record-sandbox.mjs
// (one tick a frame at 20 a second: the world's real speed, whatever this
// machine manages). The page draws only when asked (`frames=manual`: this
// machine's software GPU takes seconds a frame at 10 cm), once a tick,
// after the valley has filled in. At 50 and 100 m a dry log-cabin crib is
// put down by the lone tree and lit (the valley's living grass and trees
// are too wet to keep burning), the camera close in on it, STEPS ticks a
// frame (3: the fire's first minute in 20 s); CRIB=0 holds the ignite tool
// on the meadow instead, one tick a frame. The bricks round the fire
// refine while the rest stays coarse (which doesn't show: TINT=1 shows the
// levels).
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
// Or (the default at 50 and 100 m): the valley's living grass and trees are
// too wet to keep burning, so a dry log-cabin crib 1.6 m square by the lone
// tree near the middle (2.8 m off, clear of its crown), put down as the place tool does, its kindling bed
// lit as the ignite tool does, the torch moved round the bed. Cells of the
// bed's middle (fv-wasm example valley_fire lists the trees), seed 7.
const CRIB = { 50: [187, 243, 79], 100: [435, 491, 79] }[process.env.METRES ?? 50]
const cribPuts = c => {
  const [x, y, z] = c, out = [], put = (b, substance) => out.push({ type: 'put', box: b, kind: 'solid', substance, bonded: true, um: 0, tempC: 15 })
  for (let j = -4; j < 4; j++) for (let i = -4; i < 4; i++) if ((i + j) % 2 === 0) put([x + i, y + j, z, x + i, y + j, z], 10)
  for (let l = 1; l <= 6; l++) for (const k of [-8, -4, 0, 4])
    put(l % 2 ? [x - 8, y + k, z + l, x + 7, y + k + 1, z + l] : [x + k, y - 8, z + l, x + k + 1, y + 7, z + l], 5)
  return out
}
const torch = ([dx, dy]) => () => page.evaluate(([c, dx, dy]) => window.sandbox.post({ type: 'hold', at: [c[0] + dx, c[1] + dy, c[2]], joules: 500, waterUm: 0, brush: 1 }), [CRIB, dx, dy])
const STEPS = Number(process.env.STEPS ?? (CRIB && process.env.CRIB !== '0' ? 3 : 1))
const script = CRIB && process.env.CRIB !== '0' ? {
  // Close in on where the crib goes, then put it down and light it.
  0: async () => { await page.evaluate(c => window.sandbox.centreAt([c[0], c[1], c[2] + 3]), CRIB); for (let k = 0; k < Number(process.env.ZOOM_IN ?? 6); k++) await page.click('#zoomIn') },
  4: () => page.evaluate(ps => { for (const p of ps) window.sandbox.post(p) }, cribPuts(CRIB)),
  6: torch([-2, -2]), 23: torch([2, 2]), 40: torch([-2, 2]), 57: torch([2, -2]),
  74: () => page.evaluate(() => window.sandbox.post({ type: 'hold', at: null, joules: 0, waterUm: 0, brush: 0 })),
  260: () => page.evaluate(() => window.sandbox.turn(1)),
  330: () => page.evaluate(() => window.sandbox.turn(-1)),
} : {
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
  for (let k = 0; k < STEPS; k++) {
    const before = await tick()
    await page.evaluate(() => window.sandbox.post({ type: 'step' }))
    await page.waitForFunction(t => window.sandbox.stats.tick > t, before, { timeout: 120_000, polling: 20 })
  }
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
console.log(`wrote ${out}: ${frames.length} frames, ${STEPS} tick${STEPS > 1 ? 's' : ''} each, at ${FPS} a second`)

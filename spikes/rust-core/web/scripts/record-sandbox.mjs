// node scripts/record-sandbox.mjs OUT.mp4 [seconds]
// A 20 s recording of the sandbox, made with Playwright in Chromium and
// joined into an H.264 mp4 by ffmpeg.
//
// Frame by frame: the world is paused and stepped one tick per video
// frame, and the video plays at 20 frames a second, so it shows the
// world at exactly real-time speed (a tick is 50 ms) whatever this
// machine manages. Tools are used with real mouse clicks between frames:
// logs placed beside the campfire, a stone block dropped, water poured,
// the logs lit, the camera turned and zoomed. The overlay's fps and
// ms/tick are this machine's (a cloud VM without a GPU draws slowly).
//
//   SIZE=40,40,24 THREADS=3 node scripts/record-sandbox.mjs out.mp4
//   WEBGPU=1 VK_ICD_FILENAMES=…/lvp_icd.json …   draw with WebGPU
import { execFileSync } from 'node:child_process'
import { mkdtempSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join, resolve } from 'node:path'
import { pw, serve } from '../tests/lib.mjs'

const out = resolve(process.argv[2] ?? 'sandbox.mp4')
const seconds = Number(process.argv[3] ?? 20)
const FPS = 20
const total = seconds * FPS
const server = await serve(4184)
const dir = mkdtempSync(join(tmpdir(), 'fv-rec-'))
const webgpu = process.env.WEBGPU === '1'
const browser = await pw.chromium.launch(webgpu
  ? { args: ['--enable-unsafe-webgpu', '--enable-features=Vulkan', '--use-vulkan=native', '--use-angle=vulkan'] }
  : { args: ['--enable-unsafe-swiftshader', '--use-angle=swiftshader', '--ignore-gpu-blocklist'] })
const page = await browser.newPage({ viewport: { width: 1280, height: 720 } })
page.on('pageerror', e => console.error(`page: ${e.message}`))
const threads = Number(process.env.THREADS ?? 3)
await page.goto(`${server.url}index.html?autostart=1&scene=campfire&size=${process.env.SIZE ?? '40,40,24'}&threads=${threads}${webgpu ? '' : '&webgl=1'}`)
await page.waitForFunction(() => window.sandbox?.stats?.tick >= 1, null, { timeout: 120_000 })
await page.click('#pause')
const box = await page.locator('#screen').boundingBox()
const at = (fx, fy) => ({ x: box.x + box.width * fx, y: box.y + box.height * fy })
const tick = () => page.evaluate(() => window.sandbox.stats.tick)
const tool = async (name, p) => { await page.click(`button[data-tool="${name}"]`); await page.mouse.move(p.x, p.y) }
const tap = async (name, p) => { await tool(name, p); await page.mouse.down(); await page.mouse.up() }

// What happens at which frame (one frame = one tick).
const script = {
  10: async () => { await page.selectOption('#substance', { label: 'wood' }); await tap('place', at(0.44, 0.56)) },
  16: () => tap('place', at(0.46, 0.56)),
  22: () => tap('place', at(0.48, 0.56)),
  28: () => tap('place', at(0.50, 0.56)),
  60: async () => { await page.selectOption('#substance', { label: 'stone' }); await tap('drop', at(0.62, 0.48)) },
  100: async () => { await tool('water', at(0.34, 0.47)); await page.mouse.down() },
  150: () => page.mouse.up(),
  170: async () => { await tool('ignite', at(0.47, 0.56)); await page.mouse.down() },
  250: () => page.mouse.up(),
  270: () => page.click('#turnR'),
  310: () => page.click('#zoomIn'),
  350: async () => { await page.click('#zoomOut'); await page.click('#turnL') },
}

const frames = []
for (let f = 0; f < total; f++) {
  if (script[f]) await script[f]()
  const before = await tick()
  // (Not the Step button: while a tool is held the canvas captures the
  // pointer, so the button wouldn't get the click.)
  await page.evaluate(() => window.sandbox.post({ type: 'step' }))
  await page.waitForFunction(t => window.sandbox.stats.tick > t, before, { timeout: 60_000, polling: 20 })
  await page.waitForTimeout(60)                 // let a frame be drawn
  const name = `f${String(f).padStart(5, '0')}.jpg`
  writeFileSync(join(dir, name), await page.screenshot({ type: 'jpeg', quality: 90 }))
  frames.push(name)
  if (f % 50 === 0) console.log(`frame ${f}/${total}`)
}
const s = await page.evaluate(() => window.sandbox.stats)
console.log(`tick ${s.tick}, gaps ${s.energy_gap}/${s.mass_gap}, impossible ${s.first_impossible}, edits ${s.edits}`)
await browser.close()
server.stop()
execFileSync('ffmpeg', ['-y', '-v', 'error', '-framerate', String(FPS), '-i', join(dir, 'f%05d.jpg'), '-vf', 'format=yuv420p', '-c:v', 'libx264', '-crf', '20', '-r', String(FPS), '-movflags', '+faststart', out])
rmSync(dir, { recursive: true })
console.log(`wrote ${out}: ${frames.length} frames, one tick each, at ${FPS} a second`)

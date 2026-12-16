// node scripts/record-sandbox.mjs OUT.mp4 [seconds]
// A screen recording of the sandbox in Chromium (Playwright's video, then
// ffmpeg to H.264 mp4): a campfire world, wood placed with the place tool,
// the kindling lit, water poured, a block dropped, the camera turned and
// zoomed. Serve-from-dist like the tests (no isolation headers). Needs a
// built web/dist and ffmpeg. Timing on this machine shows in the overlay.
import { execFileSync } from 'node:child_process'
import { mkdtempSync, readdirSync, rmSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join, resolve } from 'node:path'
import { pw, serve } from '../tests/lib.mjs'

const out = resolve(process.argv[2] ?? 'sandbox.mp4')
const seconds = Number(process.argv[3] ?? 20)
const server = await serve(4184)
const dir = mkdtempSync(join(tmpdir(), 'fv-rec-'))
const size = { width: 1280, height: 720 }
const browser = await pw.chromium.launch({ args: ['--enable-unsafe-swiftshader', '--use-angle=swiftshader', '--ignore-gpu-blocklist'] })
const context = await browser.newContext({ viewport: size, recordVideo: { dir, size } })
const videoStart = Date.now()
const page = await context.newPage()
page.on('pageerror', e => console.error(`page: ${e.message}`))
const threads = Number(process.env.THREADS ?? 3)
await page.goto(`${server.url}index.html?autostart=1&scene=campfire&size=40,40,24&threads=${threads}&webgl=1`)
await page.waitForFunction(() => window.sandbox?.stats?.tick >= 1, null, { timeout: 120_000 })
const t0 = Date.now()
const box = await page.locator('#screen').boundingBox()
const at = (fx, fy) => ({ x: box.x + box.width * fx, y: box.y + box.height * fy })
const click = async (tool, p, holdMs = 0) => {
  await page.click(`button[data-tool="${tool}"]`)
  await page.mouse.move(p.x, p.y)
  await page.mouse.down()
  await page.waitForTimeout(holdMs || 60)
  await page.mouse.up()
}
const until = async s => { const left = t0 + s * 1000 - Date.now(); if (left > 0) await page.waitForTimeout(left) }

// 0–4 s: the campfire's torch is already lit; add logs beside it.
await page.selectOption('#substance', { label: 'wood' })
for (let k = 0; k < 4; k++) { await click('place', at(0.44 + 0.02 * k, 0.56)); await page.waitForTimeout(250) }
await until(4)
// 4–8 s: a stone block dropped from above, then a pond poured.
await page.selectOption('#substance', { label: 'stone' })
await click('drop', at(0.62, 0.48))
await page.waitForTimeout(800)
await click('water', at(0.34, 0.47), 1800)
await until(8)
// 8–12 s: hold a torch to the new logs.
await click('ignite', at(0.46, 0.56), 2500)
await until(12)
// 12–16 s: turn the camera a quarter, zoom in.
await page.click('#turnR')
await page.waitForTimeout(1500)
await page.click('#zoomIn')
await until(16)
// 16–20 s: turn back, step a few ticks while paused, run on at 2×.
await page.click('#turnL')
await page.click('#pause')
for (let k = 0; k < 3; k++) { await page.click('#step'); await page.waitForTimeout(250) }
await page.click('#pause')
await page.selectOption('#speed', '2')
await until(seconds)
const s = await page.evaluate(() => window.sandbox.stats)
console.log(`tick ${s.tick}, gaps ${s.energy_gap}/${s.mass_gap}, impossible ${s.first_impossible}, edits ${s.edits}`)
// The video starts with the context; the scripted part starts at t0.
const start = (t0 - videoStart) / 1000
await context.close()
await browser.close()
server.stop()
const webm = readdirSync(dir).find(f => f.endsWith('.webm'))
// Keep the scripted `seconds` (the first seconds are the page loading).
const total = Number(execFileSync('ffprobe', ['-v', 'error', '-show_entries', 'format=duration', '-of', 'csv=p=0', join(dir, webm)]).toString().trim())
execFileSync('ffmpeg', ['-y', '-v', 'error', '-ss', start.toFixed(2), '-t', String(seconds), '-i', join(dir, webm), '-c:v', 'libx264', '-pix_fmt', 'yuv420p', '-crf', '20', '-movflags', '+faststart', out])
rmSync(dir, { recursive: true })
console.log(`wrote ${out} (${seconds} s from ${start.toFixed(1)} s of ${total.toFixed(1)} s)`)

// node tests/sandbox.mjs [--out DIR]
// SANDBOX_URL=https://…/fractured-valley/ node tests/sandbox.mjs  (the live site)
// BROWSER=webkit node tests/sandbox.mjs  (Safari's engine; default chromium)
// Smoke test of the sandbox page (index.html), in Chromium, served without
// isolation headers (as GitHub Pages serves it):
//   1. it starts a small world (threaded build, via the service worker),
//      draws it (WebGL2 here: headless Chromium has no WebGPU), places a
//      block by clicking the canvas, holds a flame to it, runs 100+ ticks,
//      and the books' gaps are 0 with nothing impossible;
//   2. the benchmark runs headless (?bench=1&quick=1) and reports.
import { mkdirSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { pw, serve } from './lib.mjs'

const out = process.argv.includes('--out') ? process.argv[process.argv.indexOf('--out') + 1] : null
const server = process.env.SANDBOX_URL ? { url: process.env.SANDBOX_URL, stop() {} } : await serve(4183)
const fails = []
const check = (ok, what) => { console.log(`${ok ? 'PASS' : 'FAIL'} ${what}`); if (!ok) fails.push(what) }

const engine = process.env.BROWSER ?? 'chromium'
const browser = engine === 'chromium' ? await pw.chromium.launch({ args: ['--enable-unsafe-swiftshader', '--use-angle=swiftshader', '--ignore-gpu-blocklist'] }) : await pw[engine].launch()
const page = await browser.newPage({ viewport: { width: 1100, height: 700 } })
const errors = []
page.on('pageerror', e => { errors.push(e.message); console.error(`page: ${e.message}`) })
page.on('console', m => { if (m.type() === 'error') console.log(`  console: ${m.text()}`) })

// (The first load reloads itself once the service worker is in: an
// evaluate across that navigation throws, so treat it as "not yet".)
const look = () => page.evaluate(() => ({ s: window.sandbox?.stats ?? null, err: window.error ?? null })).catch(() => ({ s: null, err: null }))
const until = async (what, f, timeout = 300_000) => {
  const t0 = Date.now()
  for (;;) {
    const { s, err } = await look()
    if (err) throw new Error(`${what}: page error: ${err}`)
    if (s && f(s)) return s
    if (Date.now() - t0 > timeout) throw new Error(`${what}: timed out (last stats ${JSON.stringify(s)})`)
    await page.waitForTimeout(100)
  }
}

try {
  await page.goto(`${server.url}index.html?autostart=1&scene=ground&size=24,24,16&threads=2&webgl=1&speed=1`)
  let s = await until('first view', s => s.tick >= 1, 120_000)
  const info = await page.evaluate(() => ({ iso: crossOriginIsolated, build: window.sandbox.build, threads: window.sandbox.threads, backend: window.sandbox.backend }))
  console.log(`  ${JSON.stringify(info)}`)
  check(info.iso === true, 'cross-origin isolated (service worker)')
  check(info.build === 'mt' && info.threads === 2, 'threaded build on 2 workers')
  check(typeof info.backend === 'string' && info.backend.length > 0, `drawing with ${info.backend}`)

  // Place: a block of wood where the canvas's middle points (the ground).
  const box = await page.locator('#screen').boundingBox()
  const mid = { x: box.x + box.width / 2, y: box.y + box.height / 2 }
  const before = s.edits
  await page.click('button[data-tool="place"]')
  await page.mouse.click(mid.x, mid.y)
  s = await until('placed', s => s.edits > before, 20_000)
  check(s.edits > before, `place: ${s.edits - before} edit(s) from a click`)

  // Ignite: hold a flame to it for 2 s.
  await page.click('button[data-tool="ignite"]')
  const lit = s.edits
  await page.mouse.move(mid.x, mid.y)
  await page.mouse.down()
  await page.waitForTimeout(2000)
  await page.mouse.up()
  s = await until('ignited', s => s.edits > lit + 5, 20_000)
  check(s.edits > lit + 5, `ignite: ${s.edits - lit} ticks of flame`)

  // Run to tick 100 (and a bit, at 4×).
  await page.selectOption('#speed', '4')
  s = await until('100 ticks', s => s.tick >= 100, 600_000)
  check(s.energy_gap === '0', `energy gap 0 at tick ${s.tick} (${s.energy_gap})`)
  check(s.mass_gap === '0', `mass gap 0 (${s.mass_gap})`)
  check(s.first_impossible === null, `nothing impossible (${s.first_impossible})`)
  console.log(`  tick ${s.tick}, hash ${s.hash}, phases ${JSON.stringify(s.phases)}`)
  const overlay = await page.textContent('#overlay')
  check(/gaps: energy 0/.test(overlay) && /fps \d+/.test(overlay), 'overlay shows fps and the gaps')
  // Something was drawn: the canvas isn't one flat colour.
  const png = await page.locator('#screen').screenshot()
  check(png.length > 5000, `canvas drawn (${png.length} bytes of PNG)`)
  if (out) { mkdirSync(out, { recursive: true }); writeFileSync(join(out, 'sandbox.png'), png) }

  // The benchmark, headless and quick.
  await page.goto(`${server.url}index.html?bench=1&quick=1&threads=2`)
  await page.waitForFunction(() => window.benchResult || window.error, null, { timeout: 600_000, polling: 250 })
  const b = await page.evaluate(() => ({ r: window.benchResult, e: window.error, why: window.sandbox?.why }))
  if (b.why) console.log(`  benchmark single-threaded: ${b.why}`)
  if (b.e) throw new Error(`bench: ${b.e}`)
  console.log(b.r.text.split('\n').map(l => `  ${l}`).join('\n'))
  check(b.r.json.rows.length >= 4, `benchmark: ${b.r.json.rows.length} runs`)
  check(b.r.json.rows.every(r => r.gaps[0] === '0' && r.gaps[1] === '0'), 'benchmark: every run kept the books')
  if (out) writeFileSync(join(out, 'sandbox-bench.txt'), b.r.text)
} catch (e) {
  check(false, String(e))
}
check(errors.length === 0, `no page errors (${errors.length})`)
await browser.close()
server.stop()
process.exit(fails.length ? 1 : 0)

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
import { busiest, busy, pw, serve } from './lib.mjs'

// A screenshot of the canvas once a frame asked for is drawn. The page
// otherwise draws every frame, and on a slow software GPU (CI's) frames
// queue up behind the running simulation: a screenshot taken blind can
// wait past its timeout. So: stop the drawing, ask for one frame, wait for
// it, give the GPU a moment to finish it, take the shot, draw on again.
async function shot(page) {
  const t0 = Date.now()
  // Pause the world meanwhile: on a runner with a few cores, Chromium
  // takes its picture slowly (12–30 s) while the world's threads keep
  // every core busy; the drawing itself takes milliseconds.
  const running = (await page.textContent('#pause')) === 'pause'
  if (running) await page.click('#pause')
  // And let the valley's view finish filling in: until it has, the worker
  // sends the page a new part of it every 20 ms.
  const f0 = Date.now()
  await page.waitForFunction(() => (window.sandbox.stats.levels?.unsummarised ?? 0) === 0, null, { timeout: 120_000, polling: 100 })
  const filled = Date.now() - f0
  await page.evaluate(() => window.sandbox.setManualFrames(true))
  await page.waitForTimeout(500)
  const n = await page.evaluate(() => window.sandbox.drawn ?? 0)
  await page.evaluate(() => window.sandbox.requestDraw())
  const t1 = Date.now()
  await page.waitForFunction(n => (window.sandbox.drawn ?? 0) > n, n, { timeout: 120_000, polling: 50 })
  const t2 = Date.now()
  const drawMs = await page.evaluate(() => window.sandbox.lastDrawMs)
  await page.waitForTimeout(500)
  const t3 = Date.now()
  // The canvas's own rectangle of the page, not an element screenshot: that
  // first waits for the element to hold still over two animation frames,
  // which a busy valley page on a slow runner may not give within two
  // minutes (CI runs 51432471093, 51468783036). The picture is the same.
  const clip = await page.locator('#screen').boundingBox()
  // Chromium's valley picture takes 20 to 90 s on CI's runner, every run, and
  // sometimes over 120 (WO31, bug 52; not on the machine it was looked into on):
  // say what is busy meanwhile.
  const cpu = busy()
  let png
  try { png = await page.screenshot({ clip, timeout: 120_000 }) } finally { if (Date.now() - t3 > 2_000) console.log(`  slow screenshot (${browser.version()}): ${Date.now() - t3} ms so far; busiest meanwhile: ${busiest(cpu)}`) }
  const t4 = Date.now()
  await page.evaluate(() => window.sandbox.setManualFrames(false))
  if (running) await page.click('#pause')
  console.log(`  screenshot: a frame drawn and taken in ${t4 - t0} ms (wait for frame ${t2 - t1} ms, page's draw ${Math.round(drawMs)} ms, screenshot ${t4 - t3} ms${running ? ', the world paused meanwhile' : ''}, after ${filled} ms waiting for the view to fill in)`)
  return png
}

// Bug 52: a frame whose "done" is slow is waited for, however long, not
// drawn over (the screen once gave up after a second and drew another on
// top, once a second). The page holds the "done"s back, as a slow GPU would.
async function slowFrame(page, label) {
  const frames = () => page.evaluate(() => ({ n: window.sandbox.drawn ?? 0, out: window.sandbox.outstanding() }))
  await page.evaluate(() => window.sandbox.holdDone(true))
  await page.waitForTimeout(500)
  const a = await frames()
  await page.waitForTimeout(3000)
  const b = await frames()
  await page.evaluate(() => window.sandbox.holdDone(false))
  const resumed = await page.waitForFunction(n => (window.sandbox.drawn ?? 0) > n, b.n, { timeout: 10_000, polling: 50 }).then(() => true, () => false)
  check(b.n === a.n && b.out === 1 && resumed, `${label}: a frame held 3 s in flight is waited for (${b.n - a.n} drawn on top, ${b.out} in flight), and frames go on once it's done (${resumed})`)
}

// The tab hidden, then shown: frames come again within a few seconds, so
// no frame stays in flight for good. Another page is brought in front
// and the page is told it's hidden, as a browser would. (Headless Chromium
// goes on giving the page animation frames meanwhile: neither that nor
// freezing it through the DevTools protocol stopped them.)
async function hideShow(page, label) {
  const drawn = () => page.evaluate(() => window.sandbox.drawn ?? 0)
  const other = await page.context().newPage()
  await other.bringToFront()
  await page.evaluate(() => {
    Object.defineProperty(document, 'visibilityState', { value: 'hidden', configurable: true })
    Object.defineProperty(document, 'hidden', { value: true, configurable: true })
    document.dispatchEvent(new Event('visibilitychange'))
  })
  const n0 = await drawn()
  await page.waitForTimeout(3000)
  const n1 = await drawn()
  await other.close()
  await page.bringToFront()
  await page.evaluate(() => {
    delete document.visibilityState
    delete document.hidden
    document.dispatchEvent(new Event('visibilitychange'))
  })
  const t0 = Date.now()
  const back = await page.waitForFunction(n => (window.sandbox.drawn ?? 0) > n + 2, n1, { timeout: 5_000, polling: 50 }).then(() => true, () => false)
  check(back, `${label}: frames again ${Date.now() - t0} ms after the tab was shown (${n1 - n0} drawn while hidden, ${await page.evaluate(() => window.sandbox.outstanding())} in flight)`)
}

const out = process.argv.includes('--out') ? process.argv[process.argv.indexOf('--out') + 1] : null
const server = process.env.SANDBOX_URL ? { url: process.env.SANDBOX_URL, stop() {} } : await serve(4183)
const fails = []
const check = (ok, what) => { console.log(`${ok ? 'PASS' : 'FAIL'} ${what}`); if (!ok) fails.push(what) }

const engine = process.env.BROWSER ?? 'chromium'
const browser = engine === 'chromium' ? await pw.chromium.launch({ args: ['--enable-unsafe-swiftshader', '--use-angle=swiftshader', '--ignore-gpu-blocklist'] }) : await pw[engine].launch()
const LAST_RESORT_PW = 15 * 60_000 // clicks and waits on a loaded machine (bug 190)
const page = await (await browser.newContext({ viewport: { width: 1100, height: 700 } })).newPage()
page.setDefaultTimeout(LAST_RESORT_PW)
const errors = []
page.on('pageerror', e => { errors.push(e.message); console.error(`page: ${e.message}`) })
page.on('console', m => { if (m.type() === 'error') console.log(`  console: ${m.text()}`) })

// (The first load reloads itself once the service worker is in: an
// evaluate across that navigation throws, so treat it as "not yet".)
const look = () => page.evaluate(() => ({ s: window.sandbox?.stats ?? null, err: window.error ?? null })).catch(() => ({ s: null, err: null }))
// Waits for what a click or the clock causes, counted in ticks of the world:
// `ticks` is how many may pass without it before it's a failure (bug 190, 2
// Jan: on a loaded machine a slow tick held a click past a 30 s limit). A
// wait for the page itself, or for a count of ticks, has none. `last` is a
// last resort in real time, far longer, so a true hang still fails.
const LAST_RESORT = 15 * 60_000
const until = async (what, f, { ticks = Infinity, last = LAST_RESORT } = {}) => {
  const t0 = Date.now()
  let tick0 = null
  for (;;) {
    const { s, err } = await look()
    if (err) throw new Error(`${what}: page error: ${err}`)
    // A crash on the page (a panic in the screen's WebAssembly shows as
    // "unreachable") is a failure, not a slow start: say so at once rather
    // than waiting out the timeout.
    if (errors.length) throw new Error(`${what}: the page crashed: ${errors[0]}`)
    // Each step's time, so a slowdown shows in the CI log.
    if (s && f(s)) { console.log(`  step ${what}: ${Date.now() - t0} ms (tick ${s.tick})`); return s }
    if (s && tick0 === null) tick0 = s.tick
    if (s && s.tick - tick0 > ticks) throw new Error(`${what}: not after ${s.tick - tick0} ticks of the world (last stats ${JSON.stringify(s)})`)
    if (Date.now() - t0 > last) throw new Error(`${what}: timed out after ${last / 60_000} min (last stats ${JSON.stringify(s)})`)
    await page.waitForTimeout(100)
  }
}

try {
  await page.goto(`${server.url}index.html?autostart=1&scene=ground&size=24,24,16&threads=2&webgl=1&speed=1`)
  let s = await until('first view', s => s.tick >= 1)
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
  s = await until('placed', s => s.edits > before, { ticks: 100 })
  check(s.edits > before, `place: ${s.edits - before} edit(s) from a click`)

  // A person (when this build has them): placed by a click beside the
  // block, drawn, sent walking, and the books still exact.
  if (await page.locator('button[data-tool="body"]').isVisible()) {
    const side = { x: mid.x - box.width / 6, y: mid.y }
    const placed = s.edits
    await page.click('button[data-tool="body"]')
    await page.mouse.click(side.x, side.y)
    s = await until('person placed', s => s.edits > placed, { ticks: 100 })
    const seen = await page.waitForFunction(() => (window.sandbox.figures ?? 0) >= 1, null, { timeout: LAST_RESORT_PW }).then(() => true, () => false)
    check(seen, `person: placed and drawn (${await page.evaluate(() => window.sandbox.figures ?? 0)} figure)`)
    await page.click('button[data-tool="walk"]')
    await page.mouse.click(side.x + box.width / 4, side.y + box.height / 8)
    const t0 = s.tick
    s = await until('person walking', s => s.tick >= t0 + 40)
    check(await page.evaluate(() => window.sandbox.figures) === 1, 'person: still drawn after 40 ticks of walking')
    await page.click('button[data-tool="place"]')
  }

  // A tree (when this build has plants): planted by a click on the grass.
  if (await page.locator('button[data-tool="plant"]').isVisible()) {
    const planted = s.edits
    await page.click('button[data-tool="plant"]')
    await page.mouse.click(mid.x + box.width / 6, mid.y + box.height / 10)
    s = await until('tree planted', s => s.edits > planted, { ticks: 100 })
    check(s.edits > planted, 'plant: a seedling from a click')
    await page.click('button[data-tool="place"]')
  }

  // The person dies (when this build has people and rot): no longer drawn
  // standing, and their body lies as flesh for rot; the gaps below still
  // have to be 0. After the planting: a body now lies full length (WO24)
  // and can cover the grass the tree's click aims at.
  if (await page.locator('#dies').isVisible()) {
    const alive = s.edits
    await page.click('#dies')
    s = await until('person died', s => s.edits > alive, { ticks: 100 })
    const gone = await page.waitForFunction(() => (window.sandbox.figures ?? 0) === 0, null, { timeout: LAST_RESORT_PW }).then(() => true, () => false)
    check(s.edits > alive && gone, `person: died and lies as flesh (${await page.evaluate(() => window.sandbox.figures ?? 0)} figures standing)`)
  }

  // An animal living by its own mind (when this build has them): placed by a
  // click, drawn, alive some ticks later, and saved and loaded with the page.
  if (await page.locator('button[data-tool="animal"]').isVisible()) {
    const was = s.edits
    await page.click('button[data-tool="animal"]')
    check(await page.locator('#kind').inputValue() === 'roe deer', 'animal: a roe deer is on offer')
    await page.mouse.click(mid.x - box.width / 6, mid.y)
    s = await until('animal placed', s => s.edits > was, { ticks: 100 })
    const t0 = s.tick
    s = await until('animal living', s => s.tick >= t0 + 40)
    const n = await page.waitForFunction(() => (window.sandbox.figures ?? 0) === 1, null, { timeout: LAST_RESORT_PW }).then(() => true, () => false)
    check(n, 'animal: drawn, 40 ticks on')
    const back = await page.evaluate(async () => { const r = await window.sandbox.save(); return { n: r.bytes?.byteLength ?? 0, error: r.error, live: r.bytes ? new TextDecoder('latin1').decode(r.bytes).includes('FVLV') : false } })
    check(back.n > 0 && back.live, `animal: in the save with its mind (${back.n} bytes ${back.error})`)
    await page.click('button[data-tool="place"]')
  }

  // Skip a season (when this build has rot or growth): the soil and litter
  // move on 91 days in one go; the gaps below still have to be 0.
  if (await page.locator('#skipSeason').isVisible()) {
    const skipped = s.edits
    const t0 = Date.now()
    await page.click('#skipSeason')
    s = await until('season skipped', s => s.edits > skipped, { ticks: 200 })
    check(s.edits > skipped, `skip a season (${Date.now() - t0} ms)`)
  }

  // Ignite, a tap: however quick the click, the flame is held for 6 ticks
  // (0.3 s), as a flame lights grass only once it has boiled off the water at
  // its surface (bug 94).
  await page.click('button[data-tool="ignite"]')
  // One edit a tick: the brush is still its default single cell here.
  const tapped = s.edits
  await page.mouse.move(mid.x, mid.y)
  await page.mouse.down()
  await page.mouse.up()
  s = await until('tapped', s => s.edits >= tapped + 6, { ticks: 100 })
  await page.waitForTimeout(1000)
  s = (await look()).s ?? s
  check(s.edits - tapped >= 6, `ignite tap: ${s.edits - tapped} ticks of flame (at least 6)`)

  // Ignite: hold a flame to the green grass beside the block for 2 s (40
  // ticks): it needs about 1.5 s to light (bug 94).
  const lit = s.edits
  await page.mouse.move(mid.x + box.width / 6, mid.y)
  await page.mouse.down()
  s = await until('held 2 s', s => s.edits >= lit + 40, { ticks: 200 })
  await page.mouse.up()
  s = await until('grass alight', s => s.lit > 0, { ticks: 200 }).catch(() => s)
  check(s.edits - lit >= 40 && s.lit > 0, `ignite: ${s.edits - lit} ticks of flame, ${s.lit} cells alight`)

  // Run to tick 100 (and a bit, at 4×).
  await page.selectOption('#speed', '4')
  s = await until('100 ticks', s => s.tick >= 100)
  // While running, the books are worked out a few times a second
  // (books_tick says which tick); paused, they're the tick's own.
  await page.click('#pause')
  s = await until('books at the paused tick', s => s.books_tick === s.tick)
  check(s.energy_gap === '0', `energy gap 0 at tick ${s.tick} (${s.energy_gap})`)
  check(s.mass_gap === '0', `mass gap 0 (${s.mass_gap})`)
  check(s.first_impossible === null, `nothing impossible (${s.first_impossible})`)
  console.log(`  tick ${s.tick}, hash ${s.hash}, phases ${JSON.stringify(s.phases)}`)
  // The page writes its overlay after drawing a frame (at most twice a
  // second): on a slow software GPU the first can be late. Wait for it.
  const o0 = Date.now()
  const shown = await page.waitForFunction(() => { const t = document.getElementById('overlay')?.textContent ?? ''; return /gaps( \(at tick \d+\))?: energy 0/.test(t) && /fps \d+/.test(t) }, null, { timeout: 120_000, polling: 100 }).then(() => true, () => false)
  check(shown, `overlay shows fps and the gaps${shown ? ` (after ${Date.now() - o0} ms)` : `: ${JSON.stringify(await page.textContent('#overlay'))}`}`)
  // Something was drawn: the canvas isn't one flat colour.
  const png = await shot(page)
  check(png.length > 5000, `canvas drawn (${png.length} bytes of PNG)`)
  if (out) { mkdirSync(out, { recursive: true }); writeFileSync(join(out, 'sandbox.png'), png) }
  await slowFrame(page, 'WebGL2')
  await hideShow(page, 'WebGL2')

  // The default path (WebGPU where the browser has it; headless Chromium
  // falls back to WebGL2): hidden and shown, then its context lost. A lost
  // context ends the wait for its frame and is reported on the page.
  await page.goto(`${server.url}index.html?autostart=1&scene=ground&size=24,24,16&threads=2&speed=1`)
  await until('default path: first view', s => s.tick >= 1)
  await page.waitForFunction(() => (window.sandbox.drawn ?? 0) > 2, null, { timeout: 60_000, polling: 50 })
  const dflt = await page.evaluate(() => window.sandbox.backend)
  await hideShow(page, `default path (${dflt})`)
  // Hold a frame in flight first, so the loss is seen to end a real wait.
  await page.evaluate(() => window.sandbox.holdDone(true))
  const held = await page.waitForFunction(() => window.sandbox.outstanding() === 1, null, { timeout: 10_000, polling: 50 }).then(() => true, () => false)
  check(held, 'default path: a frame held in flight before the context is lost')
  const lost = await page.evaluate(() => {
    const gl = document.getElementById('screen').getContext('webgl2')
    const ext = gl?.getExtension('WEBGL_lose_context')
    if (!ext) return false
    ext.loseContext()
    return true
  })
  if (lost) {
    const told = await page.waitForFunction(() => /lost/.test(window.error ?? ''), null, { timeout: 10_000, polling: 50 }).then(() => true, () => false)
    check(told && await page.evaluate(() => window.sandbox.outstanding()) === 0, `default path: a lost context ends the wait and is shown (${await page.evaluate(() => window.error)})`)
  } else console.log(`  default path (${dflt}): no WebGL2 context to lose`)

  // The generated valley on two levels: a flame held where the canvas's
  // middle points refines the bricks round it; the books stay exact.
  await page.goto(`${server.url}index.html?autostart=1&scene=generated&metres=16&threads=2&webgl=1&speed=4`)
  s = await until('valley: first view', s => s.tick >= 1 && s.levels)
  check(s.levels.absent > 0, `valley: most bricks not resident at the start (${JSON.stringify(s.levels)})`)
  await page.waitForTimeout(500)
  await page.click('button[data-tool="ignite"]')
  const vb = await page.locator('#screen').boundingBox()
  await page.mouse.move(vb.x + vb.width / 2, vb.y + vb.height / 2)
  await page.mouse.down()
  await page.waitForTimeout(3000)
  await page.mouse.up()
  await page.click('#tint')
  s = await until('valley: 100 ticks', s => s.tick >= 100)
  await page.click('#pause')
  s = await until('valley: books at the paused tick', s => s.books_tick === s.tick)
  check(s.energy_gap === '0' && s.mass_gap === '0', `valley: gaps 0 at tick ${s.tick} (${s.energy_gap}/${s.mass_gap})`)
  check(s.first_impossible === null, `valley: nothing impossible (${s.first_impossible})`)
  check(s.levels.fine > 0, `valley: bricks refined round the flame (${JSON.stringify(s.levels)})`)
  const vpng = await shot(page)
  check(vpng.length > 5000, `valley: drawn (${vpng.length} bytes)`)
  if (out) writeFileSync(join(out, `sandbox-valley-${engine}.png`), vpng)
  console.log(`  valley: tick ${s.tick}, ${JSON.stringify(s.levels)}, phases ${JSON.stringify(s.phases)}`)
  // Skip a season in the valley too (when this build has rot): the ground's
  // top layer rots, at 10 cm and 40 cm alike, and the books stay exact.
  if (await page.locator('#skipSeason').isVisible()) {
    const skipped = s.edits, t0 = Date.now()
    await page.click('#skipSeason')
    s = await until('valley: season skipped', s => s.edits > skipped, { ticks: 200 })
    s = await until('valley: books after the skip', s => s.books_tick === s.tick && s.edits > skipped, { ticks: 200 })
    check(s.energy_gap === '0' && s.mass_gap === '0' && s.first_impossible === null, `valley: a season skipped in ${Date.now() - t0} ms, gaps ${s.energy_gap}/${s.mass_gap}, impossible ${s.first_impossible}`)
  }

  // The benchmark, headless and quick.
  // Wait only for the navigation to start: the page runs the benchmark as
  // it loads, so its load event can take longer than goto's 30 s on a busy
  // runner (8a76cff). The wait below for the result is the real limit.
  await page.goto(`${server.url}index.html?bench=1&quick=1&threads=2`, { waitUntil: 'commit', timeout: 120_000 })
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

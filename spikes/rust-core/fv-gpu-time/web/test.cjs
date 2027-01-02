// Headless Chromium runs the valley's timing page: without WebGPU, without a
// graphics card and over plain http (it must say so each time), then a still
// valley and a small fire on the (software) card. From spikes/rust-core:
//   bash fv-gpu-time/web/build.sh
//   NODE_PATH=web/node_modules node fv-gpu-time/web/test.cjs [PAGE] [VALLEYS] [TICKS]
// Exits non-zero unless the CPU and the card gave the same world after every
// tick, and the copied results are the page's.
const { chromium } = require('playwright')
const http = require('http')
const fs = require('fs')
const path = require('path')
const page = process.argv[2] ?? path.join(__dirname, 'dist/gpu-time.html')
const only = process.argv[3] ?? '0,2'
const ticks = process.argv[4] ?? '2'
const must = (ok, what) => { if (!ok) throw new Error(what) }
const CARD = ['--enable-unsafe-webgpu', '--enable-features=Vulkan', '--use-vulkan=native', '--use-angle=vulkan']
/** Presses Start and gives what the page ends with. */
const run = async (args, query, timeout, { host = 'localhost', before } = {}) => {
  const server = http.createServer((_, res) => { res.writeHead(200, { 'content-type': 'text/html' }); fs.createReadStream(page).pipe(res) }).listen(0, '127.0.0.1')
  const b = await chromium.launch({ channel: 'chromium', headless: true, args })
  try {
    const at = `http://${host}:${server.address().port}`
    const c = await b.newContext({ viewport: { width: 390, height: 800 } })
    if (host === 'localhost') await c.grantPermissions(['clipboard-read', 'clipboard-write'], { origin: at })
    if (before) await c.addInitScript(before)
    const p = await c.newPage()
    p.on('console', (m) => console.log('page:', m.text()))
    p.on('pageerror', (e) => console.log('page error:', e.message))
    await p.goto(`${at}/${query}`)
    await p.click('#go')
    await p.waitForFunction(() => window.result, null, { timeout })
    const r = await p.evaluate(() => ({ ...window.result, wide: document.documentElement.scrollWidth > innerWidth }))
    if (r.error) return r
    await p.click('#copy')
    await p.waitForFunction(() => document.getElementById('say').textContent === 'Copied')
    r.copied = await p.evaluate(() => navigator.clipboard.readText())
    if (process.env.SHOT) await p.screenshot({ path: process.env.SHOT, fullPage: true })
    return r
  } finally { await b.close(); server.close() }
}
(async () => {
  for (const [what, words, args, more] of [
    ['without a card', 'offers no graphics card', ['--disable-gpu']],
    ['without WebGPU', 'has no WebGPU', [], { before: () => Object.defineProperty(Navigator.prototype, 'gpu', { get: () => undefined }) }],
    ['over plain http', 'only over https', ['--host-resolver-rules=MAP phone.test 127.0.0.1'], { host: 'phone.test' }],
  ]) {
    const { error } = await run(args, '', 60_000, more)
    console.log(`${what}: ${error}`)
    must(/can't run it here/.test(error ?? '') && error.includes(words), `the page did not say why it cannot run ${what}`)
  }
  // The card goes at its third batch of work (more may be sent before the
  // engine hears of it): the page says so and what it was doing, times that
  // valley on the processor alone, then tries the next, and then no more.
  const gone = await run(CARD, '?only=0,1,2&ticks=1&lose=3', 900_000)
  console.log(gone.text)
  must(gone.error === 'the card stopped' && (gone.text.match(/^STOPPED at /gm) ?? []).length === 2, 'the page did not go on after the card stopped')
  must(gone.text.includes('the browser took the card away (destroyed') && /\d+ shaders asked for, \d+ batches of work sent/.test(gone.text) && /STUCK ON (SHADER|BATCH)/.test(gone.text), 'the page did not say how the card went, or in what')
  must(['still', 'windy', 'small fire'].every((v) => gone.text.includes(`${v}, THE PROCESSOR ALONE: 1 ticks`)), 'a valley was not timed on the processor alone')
  const r = await run(CARD, `?only=${only}&ticks=${ticks}`, 1_800_000)
  console.log(r.text)
  must(!r.error, `it stopped: ${r.error}`)
  must(/its first tick: [1-9]\d* shaders; the slowest: \w+ [\d.]+ s/.test(r.text), 'the page did not time the shaders')
  must(r.same && (r.text.match(/SAME WORLD after each of/g) ?? []).length === only.split(',').length, 'the CPU and the card differ')
  must(r.everywhere, 'some ticks were not on the card')
  must(r.copied.trim() === r.text.trim(), 'the copied results are not the page\'s')
  must(!r.wide, 'the page is wider than a phone')
})().then(() => process.exit(0), (e) => { console.error(e.message); process.exit(1) })

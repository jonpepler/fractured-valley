// node tests/isolation.mjs [chromium|webkit|firefox]
// Every first visit ends up cross-origin isolated (shared memory, so
// threads), also when the service worker takes over a page that was loaded
// just before it was ready (WO31, bug 51: 3 first visits in 200 stayed without
// threads). That race is made to happen here, not waited for:
// coi-serviceworker.js is told to stand aside, and the worker is registered
// once the page is up. Then: a page that is isolated stays so when it's loaded
// again (WebKit's didn't), and one that never can be isn't loaded for ever.
// Not covered: a reload that the browser itself drops (WebKit does, 2 in 100).
// coi-again.js asks for it again after 12 s, but nothing here can cause one.
import { createServer } from 'node:http'
import { pw, serve } from './lib.mjs'

const engine = process.argv[2] ?? 'chromium'
const server = await serve(4189)
const browser = await pw[engine].launch()
const fails = []
const check = (ok, what) => { console.log(`${ok ? 'PASS' : 'FAIL'} ${what}`); if (!ok) fails.push(what) }
/** How often a page told of itself a second time (see loadsOf). */
let twice = 0
/** Counts a page's documents as they start, frames too (what a page does to its
 * own history also shows as a navigation). Call before its first `goto`.
 * Each document counts once, by when it began and a number it draws: WebKit
 * often runs an init script twice in one (`twice` counts those). Why is not
 * known. */
const loadsOf = async page => {
  const seen = { n: 0 }, known = new Set()
  page.on('console', m => {
    const which = /^isolation.mjs: a page (.*)/.exec(m.text())?.[1]
    if (!which) return
    if (known.has(which)) { twice++; return }
    known.add(which); seen.n++
  })
  await page.addInitScript(() => {
    if (location.pathname.endsWith('.html')) console.log(`isolation.mjs: a page ${performance.timeOrigin} ${window.isolationDrew ??= Math.random()}`)
  })
  return seen
}
const isolated = async (page, ms) => {
  for (const t0 = Date.now(); Date.now() - t0 < ms;) {
    if (await page.evaluate(() => crossOriginIsolated).catch(() => false)) return true
    await page.waitForTimeout(100)
  }
  return false
}
/** The same pages from a server that takes `ms` over each HTML page, with or
 * without coi-again.js, or whose worker takes `install` ms to install. It counts
 * the pages it is asked for. */
const slow = async (port, ms, again, install = 0) => {
  const asked = { n: 0 }
  const s = createServer(async (req, res) => {
    const r = await fetch(new URL(req.url, server.url))
    const type = r.headers.get('content-type') ?? ''
    if (type.startsWith('text/html')) { asked.n++; await new Promise(ok => setTimeout(ok, ms)) }
    let body = !again && req.url.endsWith('coi-again.js') ? '' : Buffer.from(await r.arrayBuffer())
    if (install && req.url.endsWith('coi-serviceworker.js')) body = `if (typeof window === 'undefined') self.addEventListener('install', e => e.waitUntil(new Promise(ok => setTimeout(ok, ${install}))));\n${body}`
    res.writeHead(r.status, { 'Content-Type': type, 'Cache-Control': 'no-store' }).end(body)
  })
  await new Promise(ok => s.listen(port, '127.0.0.1', ok))
  return { url: `http://127.0.0.1:${port}/`, asked, stop: () => { s.closeAllConnections(); s.close() } }
}
/** What each load found and who asked for the next one, when it counts wrong. */
const storyOf = async page => {
  const story = []
  page.on('console', m => { if (/^isolation.mjs: found|Service Worker/.test(m.text())) story.push(m.text().replace('isolation.mjs: ', '')) })
  await page.addInitScript(() => {
    const type = performance.getEntriesByType('navigation')[0]?.type
    console.log(`isolation.mjs: found ${type} (${performance.navigation?.type}), ${navigator.serviceWorker?.controller ? 'in the worker\'s hands' : 'no worker'}, count ${history.state?.coiAgain ?? 'none'}, ${performance.timeOrigin % 1e6} ms, drew ${window.isolationDrew ??= Math.random()}`)
  })
  return story
}
const neverIsolated = async () => {
  const context = await browser.newContext(), page = await context.newPage()
  const seen = await loadsOf(page), story = await storyOf(page)
  await page.addInitScript(() => { try { sessionStorage.clear() } catch { /* none */ } Object.defineProperty(window, 'crossOriginIsolated', { value: false }) })
  await page.goto(`${server.url}threads.html`)
  await page.waitForTimeout(12_000)
  const before = seen.n
  await page.waitForTimeout(4_000)
  const ok = before >= 4 && before <= 6 && seen.n === before
  check(ok, `never isolated, storage forgotten: ${before} loads, then no more (${seen.n})`)
  if (!ok || NEVER) console.log(story.map(l => `     ${l}`).join('\n'))
  seen.n = 0
  await page.goto(`${server.url}threads.html?again`)
  await page.waitForTimeout(6_000)
  check(seen.n === 4, `a new visit in that tab tries again (${seen.n} loads)`)
  await context.close()
}
const NEVER = Number(process.env.NEVER ?? 0)
try {
  for (let k = 0; k < NEVER; k++) await neverIsolated()
  for (const name of NEVER ? [] : ['index', 'threads']) {
    const page = await browser.newPage()
    await page.addInitScript(() => { window.coi = { shouldRegister: () => false } })
    await page.goto(`${server.url}${name}.html`)
    check(!await page.evaluate(() => crossOriginIsolated), `${name}: not isolated before the worker`)
    await page.evaluate(() => { navigator.serviceWorker.register('coi-serviceworker.js') })
    check(await isolated(page, 8_000), `${name}: isolated once the worker takes over`)
    await page.close()
  }
  if (NEVER) throw new Error(`${NEVER} times: done`)
  // The worker already in control when the page's scripts run, and the page not isolated.
  {
    const page = await browser.newPage()
    const seen = await loadsOf(page)
    await page.addInitScript(() => {
      window.coi = { shouldRegister: () => false }
      // (Once: as if this load had raced the worker.)
      if (!sessionStorage.getItem('raced')) { sessionStorage.setItem('raced', '1'); Object.defineProperty(window, 'crossOriginIsolated', { value: false, configurable: true }) }
    })
    await page.goto(`${server.url}threads.html`)
    await page.evaluate(() => navigator.serviceWorker.register('coi-serviceworker.js').then(() => navigator.serviceWorker.ready))
    check(await isolated(page, 8_000), 'threads: isolated')
    seen.n = 0
    await page.evaluate(() => sessionStorage.removeItem('raced'))
    await page.reload()
    check(await isolated(page, 8_000) && seen.n === 2, `threads: a load in the worker's hands but not isolated is loaded once more (${seen.n} loads)`)
    await page.close()
  }
  // As a visitor comes, all left alone; then they load it again, and go to another page.
  const page = await browser.newPage()
  const seen = await loadsOf(page)
  await page.goto(`${server.url}index.html`)
  check(await isolated(page, 30_000), 'index: a plain first visit is isolated')
  for (const where of ['index', 'index', 'threads', 'index']) {
    seen.n = 0
    await page.goto(`${server.url}${where}.html`)
    const ok = await page.evaluate(() => crossOriginIsolated)
    await page.waitForTimeout(500)
    check(ok && seen.n === 1, `${where}: isolated at once when loaded again (${seen.n} loads)`)
  }
  await page.close()
  // Inside a page that isn't isolated (another site's, or one of ours) it can't
  // be either: it gives up.
  // (Chromium lets no worker start in the first, so it loads once.)
  for (const [who, host, least] of [["another site's page", server.url.replace('127.0.0.1', 'localhost'), 1], ['a bare page of ours', server.url, 2]]) {
    const context = await browser.newContext()
    const page = await context.newPage()
    // (Another site's frame may start before its messages are heard: count what it asks for.)
    const seen = { n: 0 }
    context.on('request', r => { if (r.isNavigationRequest() && r.url().includes('threads.html')) seen.n++ })
    // (A file that is no page, so nothing in it isolates it.)
    await page.route('**/bare.html', r => r.fulfill({ contentType: 'text/html', body: `<iframe src="${server.url}threads.html"></iframe>` }))
    await page.goto(`${host}bare.html`)
    await page.waitForTimeout(18_000)
    const before = seen.n
    await page.waitForTimeout(8_000)
    // (The first, coi-serviceworker.js's one or two, and three more.)
    check(before >= least && before <= 6 && seen.n === before, `in ${who}: ${before} loads, then no more (${seen.n})`)
    await context.close()
  }
  // The race as it really happens: coi-serviceworker.js reloads as its worker
  // starts to install, and that load is over before the worker is ready.
  for (const name of ['index', 'threads']) {
    const at = await slow(4193, 0, true, 1_500), context = await browser.newContext(), page = await context.newPage()
    await page.goto(`${at.url}${name}.html`).catch(() => {})
    check(await isolated(page, 15_000), `${name}: a worker slow to install: isolated in ${at.asked.n} loads`)
    await context.close(); at.stop()
  }
  // From a slow server: the reload on its way is waited for, not asked for again
  // (that cancels it). As fast as without coi-again.js, or one page's load later.
  {
    const PAGE_MS = 4_500
    const took = async (port, again) => {
      const at = await slow(port, PAGE_MS, again), context = await browser.newContext(), page = await context.newPage()
      const t0 = Date.now()
      await page.goto(`${at.url}threads.html`).catch(() => {})
      const ok = await isolated(page, 45_000), ms = Date.now() - t0
      await context.close(); at.stop()
      return { ok, ms, loads: at.asked.n }
    }
    const without = await took(4190, false), now = await took(4191, true)
    // (Without it a visit may never be isolated: that is bug 51. Then: two loads.)
    const most = (without.ok ? without.ms : 2 * PAGE_MS) + PAGE_MS + 1_500
    check(now.ok && now.ms <= most, `a slow server (${PAGE_MS} ms a page): isolated after ${now.ms} ms and ${now.loads} loads; without coi-again.js ${without.ok ? `${without.ms} ms and ${without.loads} loads` : 'never'}`)
    // The same where the worker takes over a page that isn't isolated.
    const at = await slow(4192, PAGE_MS, true), context = await browser.newContext(), page = await context.newPage()
    await page.addInitScript(() => { window.coi = { shouldRegister: () => false } })
    await page.goto(`${at.url}threads.html`)
    at.asked.n = 0
    const t0 = Date.now()
    await page.evaluate(() => { navigator.serviceWorker.register('coi-serviceworker.js') })
    const ok = await isolated(page, 45_000), ms = Date.now() - t0
    check(ok && at.asked.n === 1 && ms < PAGE_MS + 3_000, `a slow server, the worker taking over: isolated after ${ms} ms and ${at.asked.n} load`)
    await context.close(); at.stop()
  }
  // A page that can never be isolated, in a browser that forgets its storage at
  // every load, still stops; and a new visit in the same tab tries again.
  // (NEVER=n: this alone, n times, every load told.)
  await neverIsolated()
} catch (e) { if (!NEVER) { fails.push(String(e)); console.log(`FAIL ${e}`) } }
await browser.close(); server.stop()
console.log(`${twice} loads told of themselves twice, counted once`)
if (fails.length) { console.log(`${fails.length} failed`); process.exit(1) }
console.log('all passed')

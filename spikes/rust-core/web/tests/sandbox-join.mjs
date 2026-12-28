// node tests/sandbox-join.mjs [chromium|webkit]
// A peer joining late (lead, 24 Dec): two sandbox pages in one browser. The
// host runs a world, saves it (Sandbox::save) and the joiner starts from
// those bytes (Sandbox::load). Then both step in lockstep, the same edits
// sent to each, and their state digests (the engine's hash and every
// part's state) must be equal every tick. A box with a fire, then the
// generated valley.
import { pw, serve } from './lib.mjs'

const engine = process.argv[2] ?? 'chromium'
const server = await serve(4187)
const browser = engine === 'chromium' ? await pw.chromium.launch({ args: ['--enable-unsafe-swiftshader', '--use-angle=swiftshader', '--ignore-gpu-blocklist'] }) : await pw[engine].launch()
const fails = []
const check = (ok, what) => { console.log(`${ok ? 'PASS' : 'FAIL'} ${what}`); if (!ok) fails.push(what) }
const stats = page => page.evaluate(() => window.sandbox?.stats ?? null).catch(() => null)
const until = async (page, what, f, timeout = 300_000) => {
  const t0 = Date.now()
  for (;;) {
    const s = await stats(page)
    if (s && f(s)) { console.log(`  step ${what}: ${Date.now() - t0} ms (tick ${s.tick})`); return s }
    if (Date.now() - t0 > timeout) throw new Error(`${what}: timed out (last stats ${JSON.stringify(s)})`)
    await page.waitForTimeout(50)
  }
}
const ready = async page => {
  const t0 = Date.now()
  // The first load reloads itself once the service worker is in.
  for (let i = 0; i < 600; i++) {
    const ok = await page.evaluate(() => crossOriginIsolated && !!window.sandbox?.load).catch(() => false)
    if (ok) { console.log(`  ready in ${Date.now() - t0} ms`); return }
    await page.waitForTimeout(100)
  }
  // (`controller: true` here was bug 51: the worker took over a page it hadn't
  // loaded; coi-again.js now loads such a page again.)
  const how = await page.evaluate(async () => { const r = await navigator.serviceWorker?.getRegistration(); return { controller: !!navigator.serviceWorker?.controller, active: r?.active?.state, load: performance.getEntriesByType('navigation')[0]?.type, sandbox: !!window.sandbox?.load } }).catch(e => String(e))
  throw new Error(`page never cross-origin isolated (${page.url()}): ${JSON.stringify(how)}`)
}

// `forced`: bug 49's race made to happen. The joiner's engine is already
// running a world of its own when the save comes, the save comes as the bare
// `load` message (no pause after it, as `sandbox.load` sends), and nothing
// follows for half a second, many turns of the worker's tick timer: a loaded
// world must take no tick of its own in that time.
async function join(name, url, edits, setup = [], later = [], { forced = false } = {}) {
  const host = await browser.newPage({ viewport: { width: 800, height: 500 } })
  const joiner = await browser.newPage({ viewport: { width: 800, height: 500 } })
  for (const p of [host, joiner]) p.on('pageerror', e => fails.push(`${name}: page error: ${e.message}`))
  await host.goto(`${server.url}index.html?autostart=1&threads=2&webgl=1&frames=manual&${url}`)
  await ready(host)
  await until(host, `${name}: host running`, s => s.tick >= 3, 300_000)
  // People and plants placed before the save (when this build has them).
  for (const m of setup) await host.evaluate(m => window.sandbox.post(m), m)
  await until(host, `${name}: host running`, s => s.tick >= 8 && s.edits >= setup.length, 300_000)
  // What happens once they're there (a death), given time to play out.
  if (later.length) {
    const t = (await stats(host)).tick
    for (const m of later) await host.evaluate(m => window.sandbox.post(m), m)
    await until(host, `${name}: host played on`, s => s.tick >= t + 60, 300_000)
  }
  await host.evaluate(() => window.sandbox.post({ type: 'run', paused: true, speed: 1 }))
  // The save: tried again after a tick while something waits for its ground.
  let saved
  for (let k = 0; k < 40; k++) {
    saved = await host.evaluate(async () => { const r = await window.sandbox.save(); return { bytes: r.bytes ? Array.from(new Uint8Array(r.bytes)) : null, error: r.error } })
    if (saved.bytes) break
    console.log(`  ${name}: save waits (${saved.error})`)
    const t = (await stats(host)).tick
    await host.evaluate(() => window.sandbox.post({ type: 'step' }))
    await until(host, `${name}: host one more tick`, s => s.tick > t, 60_000)
  }
  check(!!saved.bytes, `${name}: saved (${saved.bytes?.length ?? 0} bytes)`)
  const h = await until(host, `${name}: host books`, s => s.books_tick === s.tick, 60_000)
  if (!forced) {
    await joiner.goto(`${server.url}index.html?threads=2&webgl=1&frames=manual`)
    await ready(joiner)
    await joiner.evaluate(bytes => window.sandbox.load(new Uint8Array(bytes).buffer), saved.bytes)
  } else {
    await joiner.goto(`${server.url}index.html?autostart=1&threads=2&webgl=1&frames=manual&scene=ground&size=16,16,16&seed=1`)
    await ready(joiner)
    await until(joiner, `${name}: joiner's own world running`, s => s.tick >= 3, 300_000)
    await joiner.evaluate(bytes => window.sandbox.post({ type: 'load', bytes: new Uint8Array(bytes).buffer, threads: 2 }), saved.bytes)
    // (Told from the joiner's own world by its size.)
    const at = await until(joiner, `${name}: joiner loaded (bare)`, s => s.cells === h.cells && s.books_tick === s.tick, 60_000)
    await joiner.waitForTimeout(500)
    const s = await stats(joiner)
    check(at.tick === h.tick && s.tick === h.tick, `${name}: a loaded world takes no tick of its own in 500 ms (at tick ${at.tick}, then ${s.tick}, of ${h.tick})`)
    if (s.tick !== h.tick) { await host.close(); await joiner.close(); return }
  }
  await joiner.evaluate(() => window.sandbox.post({ type: 'run', paused: true, speed: 1 }))
  const j = await until(joiner, `${name}: joiner loaded`, s => s.tick === h.tick && s.books_tick === s.tick, 300_000)
  check(j.digest === h.digest, `${name}: joiner's digest at the load ${j.digest} = host's ${h.digest}`)
  // Each page's worker counts (7c8b829) at the load: from here on each
  // takes exactly one tick per step it is sent, and none by itself.
  const [h0, j0] = [(await stats(host)).worker, j.worker]
  let same = 0
  for (let k = 0; k < 30; k++) {
    for (const p of [host, joiner]) {
      for (const m of edits(k)) await p.evaluate(m => window.sandbox.post(m), m)
      await p.evaluate(() => window.sandbox.post({ type: 'step' }))
    }
    const t = h.tick + k + 1
    // (On a timeout, both pages' stats: which one is off, and how its worker got its ticks.)
    const both = async e => { throw new Error(`${e.message}\n  host now:   ${JSON.stringify(await stats(host))}\n  joiner now: ${JSON.stringify(await stats(joiner))}`) }
    const [a, b] = [await until(host, `${name}: host tick ${t}`, s => s.tick === t && s.books_tick === t, 120_000).catch(both), await until(joiner, `${name}: joiner tick ${t}`, s => s.tick === t && s.books_tick === t, 120_000).catch(both)]
    const off = [[a, h0, 'host'], [b, j0, 'joiner']].filter(([s, w0]) => s.worker.stepped - w0.stepped !== k + 1 || s.worker.ran !== w0.ran || s.worker.steps - w0.steps !== k + 1)
    if (off.length) { check(false, `${name}: ${off.map(([s, w0, who]) => `${who} ran ${s.worker.stepped - w0.stepped} steps and ${s.worker.ran - w0.ran} free ticks for ${s.worker.steps - w0.steps} sent, ${k + 1} wanted (${JSON.stringify(s.worker)})`).join('; ')}`); break }
    if (a.digest !== b.digest) { check(false, `${name}: digests differ ${k + 1} ticks after the join: ${a.digest} / ${b.digest}`); console.log(`  host:   ${a.digest_parts} ${JSON.stringify(a.worker)}\n  joiner: ${b.digest_parts} ${JSON.stringify(b.worker)}`); break }
    if (a.energy_gap !== '0' || a.mass_gap !== '0' || b.energy_gap !== '0' || b.mass_gap !== '0') { check(false, `${name}: books at tick ${t}`); break }
    same++
  }
  check(same === 30, `${name}: the same digest for 30 ticks after the join, edits and all (${same})`)
  await host.close(); await joiner.close()
}

// A save from before checkpoints held their length (lead, 25 Dec): the
// host's save made as the build before wrote it (FVRB: the same bytes without
// the length after the magic, in a frame of its own length and digest). As a
// peer's save (`sandbox.load`) it is refused, saying why; as a file the
// player opens (`sandbox.loadLocal`, the worker's `load` with `local`) it
// opens, the host's world, digest and all.
const fnv = b => { let h = 0xcbf29ce484222325n; for (const x of b) h = BigInt.asUintN(64, (h ^ BigInt(x)) * 0x100000001b3n); return h }
const le64 = v => { const o = []; for (let i = 0n; i < 8n; i++) o.push(Number((BigInt(v) >> (8n * i)) & 0xffn)); return o }
function asOld(framed) {
  // (A version 2 frame holds the saving build's id, 32 bytes, before the checkpoint.)
  const tag = String.fromCharCode(...framed.slice(0, 4)), inner = framed.slice(framed[4] === 2 ? 53 : 21)
  if (tag !== 'FVSB' || String.fromCharCode(...inner.slice(0, 4)) !== 'FVRC') throw new Error(`not an FVRC sandbox save: ${tag} ${String.fromCharCode(...inner.slice(0, 4))}`)
  const old = [...[..."FVRB"].map(c => c.charCodeAt(0)), ...inner.slice(12)]
  return [...framed.slice(0, 4), 1, ...le64(old.length), ...le64(fnv(old)), ...old]
}
async function oldSave() {
  const name = 'an old save'
  const host = await browser.newPage({ viewport: { width: 800, height: 500 } })
  const joiner = await browser.newPage({ viewport: { width: 800, height: 500 } })
  host.on('pageerror', e => fails.push(`${name}: page error: ${e.message}`))
  await host.goto(`${server.url}index.html?autostart=1&threads=2&webgl=1&frames=manual&scene=campfire&size=16,16,16&seed=2`)
  await ready(host)
  await until(host, `${name}: host running`, s => s.tick >= 3, 300_000)
  await host.evaluate(() => window.sandbox.post({ type: 'run', paused: true, speed: 1 }))
  const saved = await host.evaluate(async () => { const r = await window.sandbox.save(); return { bytes: r.bytes ? Array.from(new Uint8Array(r.bytes)) : null, error: r.error } })
  check(!!saved.bytes, `${name}: saved (${saved.bytes?.length ?? 0} bytes)`)
  const h = await until(host, `${name}: host books`, s => s.books_tick === s.tick, 60_000)
  const old = asOld(saved.bytes)
  // The joiner runs a world of its own (told from the host's by its size):
  // a save refused leaves it as it was, still running.
  await joiner.goto(`${server.url}index.html?autostart=1&threads=2&webgl=1&frames=manual&scene=ground&size=16,16,16&seed=1`)
  await ready(joiner)
  const mine = await until(joiner, `${name}: joiner's own world running`, s => s.tick >= 3, 300_000)
  await joiner.evaluate(bytes => window.sandbox.load(new Uint8Array(bytes).buffer), old)
  const t0 = Date.now()
  let why = ''
  while (!why && Date.now() - t0 < 60_000) { why = await joiner.evaluate(() => window.error ?? ''); if (!why) await joiner.waitForTimeout(50) }
  check(why.includes('FVRB') && why.includes('its own length'), `${name}: refused from a peer, saying why (${why.split('\n')[0]})`)
  await joiner.evaluate(() => window.sandbox.post({ type: 'run', paused: false, speed: 1 }))
  const kept = await until(joiner, `${name}: joiner's own world kept`, s => s.tick >= mine.tick + 2, 120_000)
  check(kept.cells === mine.cells, `${name}: a refused save leaves the joiner's own world, running (${kept.cells} cells, tick ${kept.tick})`)
  await joiner.evaluate(bytes => window.sandbox.loadLocal(new Uint8Array(bytes).buffer), old)
  await joiner.evaluate(() => window.sandbox.post({ type: 'run', paused: true, speed: 1 }))
  const j = await until(joiner, `${name}: opened locally`, s => s.tick === h.tick && s.books_tick === s.tick, 300_000)
  check(j.digest === h.digest, `${name}: opened as the player's own file, digest ${j.digest} = host's ${h.digest}`)
  await host.close(); await joiner.close()
}

try {
  await oldSave()
  await join('campfire', 'scene=campfire&size=24,24,16&seed=3', k =>
    k === 4 ? [{ type: 'put', box: [4, 4, 6, 5, 5, 7], kind: 'solid', substance: 3, bonded: true, um: 0, tempC: 15 }]
    : k >= 8 && k < 16 ? [{ type: 'hold', at: [5, 5, 7], joules: 400, waterUm: 0, brush: 0 }]
    : k === 16 ? [{ type: 'hold', at: null, joules: 0, waterUm: 0, brush: 0 }] : [])
  await join('valley', 'scene=generated&metres=16&seed=7', () => [])
  // A person walking and a young oak (WO24's and WO25's saves).
  await join('people and plants', 'scene=ground&size=24,24,20&seed=4', k =>
    k === 3 ? [{ type: 'walk', at: [18, 6, 5], run: false }] : k === 12 ? [{ type: 'grow', days: 20 }] : [],
    [{ type: 'living', what: 'plant', at: [12, 12, 5], kind: 'oak' }, { type: 'living', what: 'body', at: [4, 4, 19], kind: 'person' }])
  // Bug 49 forced: the people-and-plants join with the race made to happen
  // (the walk at k=3 is where a joiner a tick ahead drifts).
  await join('people and plants, the race forced', 'scene=ground&size=24,24,20&seed=4', k =>
    k === 3 ? [{ type: 'walk', at: [18, 6, 5], run: false }] : k === 12 ? [{ type: 'grow', days: 20 }] : [],
    [{ type: 'living', what: 'plant', at: [12, 12, 5], kind: 'oak' }, { type: 'living', what: 'body', at: [4, 4, 19], kind: 'person' }], [], { forced: true })
  // A person who has died and lies rotting (WO22's save of rot), days
  // skipped on both sides after the join.
  await join('a death and its rot', 'scene=ground&size=24,24,24&seed=3', k =>
    k === 5 || k === 20 ? [{ type: 'grow', days: 3 }] : [],
    [{ type: 'living', what: 'body', at: [12, 12, 23], kind: 'person' }], [{ type: 'die' }])
} catch (e) { fails.push(String(e)); console.log(`FAIL ${e}`) }
await browser.close(); server.stop()
if (fails.length) { console.log(`${fails.length} failed`); process.exit(1) }
console.log('all passed')

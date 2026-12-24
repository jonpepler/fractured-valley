// Shared bits for the browser tests: start the header-less static server,
// load Playwright, read the native hash list.
import { spawn } from 'node:child_process'
import { createRequire } from 'node:module'
import { readdirSync, readFileSync } from 'node:fs'
import { dirname, join } from 'node:path'
import { fileURLToPath } from 'node:url'

const require = createRequire(import.meta.url)
// The local install if there is one (web/node_modules), else a global one.
export const pw = require('playwright')
export const WEB = join(dirname(fileURLToPath(import.meta.url)), '..')
export const native = () => JSON.parse(readFileSync(join(WEB, 'dist/native.json'), 'utf8'))

/** Serve web/dist on `port` with scripts/serve.mjs; resolves to its base URL. */
export async function serve(port) {
  const p = spawn(process.execPath, [join(WEB, 'scripts/serve.mjs'), join(WEB, 'dist'), String(port)], { stdio: ['ignore', 'pipe', 'inherit'] })
  await new Promise((ok, fail) => { p.stdout.once('data', ok); p.once('exit', c => fail(new Error(`server exited ${c}`))) })
  process.on('exit', () => p.kill())
  return { url: `http://127.0.0.1:${port}/`, stop: () => p.kill() }
}

/** Wait for a page to publish `window.result` (or `window.error`), up to
 * `timeout` in all. A page that publishes `window.stage` must move on from
 * each stage within `stall` (else it's stuck, not slow): the error then
 * says where it stopped. */
export async function result(page, timeout = 300_000, stall = 240_000) {
  const t0 = Date.now()
  let stage, since = Date.now()
  for (;;) {
    const s = await page.evaluate(() => ({ done: !!(window.result || window.error), stage: window.stage ?? null, iso: crossOriginIsolated, sw: !!navigator.serviceWorker?.controller, text: document.body?.innerText?.slice(0, 300) })).catch(() => null)
    if (s?.done) break
    if (s && s.stage !== stage) { stage = s.stage; since = Date.now() }
    const now = Date.now()
    if (now - t0 > timeout || (stage != null && now - since > stall)) throw new Error(`no result after ${((now - t0) / 1000).toFixed(0)} s; stuck ${((now - since) / 1000).toFixed(0)} s at stage ${JSON.stringify(stage)}; page ${JSON.stringify(s)}`)
    await new Promise(r => setTimeout(r, 250))
  }
  const { result, error } = await page.evaluate(() => ({ result: window.result, error: window.error }))
  if (error) throw new Error(error)
  return result
}

/** First index where two lists differ, or -1. */
export const firstDiff = (a, b) => { for (let i = 0; i < Math.max(a.length, b.length); i++) if (a[i] !== b[i]) return i; return -1 }

/** The CPU each of the browser's threads has used so far, by process and
 * thread name, in ms (Linux; empty elsewhere). For `busiest`. */
export function busy() {
  const used = {}
  try {
    for (const p of readdirSync('/proc').filter(p => /^\d+$/.test(p))) {
      try {
        const cmd = readFileSync(`/proc/${p}/cmdline`, 'utf8')
        if (!/chrom|webkit|firefox|Web(Process|Network|GPU)/i.test(cmd)) continue
        const type = /--type=([\w-]+)/.exec(cmd)?.[1] ?? /[^/\0]*(?=\0|$)/.exec(cmd.split('\0')[0].split('/').pop())?.[0] ?? '?'
        for (const t of readdirSync(`/proc/${p}/task`)) {
          const stat = readFileSync(`/proc/${p}/task/${t}/stat`, 'utf8')
          const f = stat.slice(stat.lastIndexOf(')') + 2).split(' ')
          const k = `${type}/${/\((.*)\)/.exec(stat)[1]}`
          used[k] = (used[k] ?? 0) + (Number(f[11]) + Number(f[12])) * 10
        }
      } catch { /* gone meanwhile */ }
    }
  } catch { /* no /proc */ }
  return used
}

/** What was busiest since `before` (a `busy()`): "gpu-process/... 5000 ms, ...". */
export function busiest(before) {
  const rows = Object.entries(busy()).map(([k, v]) => [k, v - (before[k] ?? 0)]).filter(r => r[1] >= 100).sort((a, b) => b[1] - a[1])
  return rows.slice(0, 8).map(([k, v]) => `${k} ${v} ms`).join(', ') || 'nothing'
}

// Does Chrome's shader compiler take every shader? It refuses some lines that
// native drivers (and the fv-gpu tests) accept: on 27 Dec 2026 a shift beside
// an "or" without brackets stopped the page's graphics-card path for half an
// hour. Run it before you push a change to WGSL: some 3 minutes the first time,
// then seconds (a debug build, which is quicker to make and does as well here).
// CI runs it too (.github/workflows/shaders.yml).
//
//   node ci/shaders/chrome.mjs              fails, naming file and line
//   node ci/shaders/chrome.mjs --selftest   checks that it can fail
//
// It compiles; it does not make pipelines or run anything (the browser tests
// do). Needs Playwright's Chromium; its software graphics card is enough.
import { execFileSync } from 'node:child_process'
import { mkdtempSync, readFileSync, rmSync } from 'node:fs'
import { createServer } from 'node:http'
import { createRequire } from 'node:module'
import { tmpdir } from 'node:os'
import { basename, dirname, join } from 'node:path'
import { fileURLToPath } from 'node:url'

const root = join(dirname(fileURLToPath(import.meta.url)), '../..')
const web = createRequire(join(root, 'spikes/rust-core/web/tests/lib.mjs'))
const { chromium } = web('playwright')

const GPU = 'spikes/rust-core/fv-gpu/src', RENDER = 'spikes/rust-core/fv-render/src'
/** Each shader and its files, in the order the program joins them. */
const SHADERS = {
  diffuse: ['common', 'diffuse'].map(f => `${GPU}/${f}.wgsl`),
  pool: ['common', 'pool', 'react', 'flow'].map(f => `${GPU}/${f}.wgsl`),
  rad: ['common', 'rad'].map(f => `${GPU}/${f}.wgsl`),
  picture: ['light', 'shader'].map(f => `${RENDER}/${f}.wgsl`),
  figures: ['light', 'figures'].map(f => `${RENDER}/${f}.wgsl`),
  globe: [`${RENDER}/globe/globe.wgsl`],
  think2: ['spikes/mind-lab/gpu/src/think2.wgsl'],
  redef: ['spikes/spread-kernels/gpu/src/redef.wgsl'],
  planet: ['int64', 'planet'].map(f => `spikes/planet/src/${f}.wgsl`),
}
/** Those that Rust puts constants in front of: it has to write them out. */
const WRITTEN = ['diffuse', 'pool', 'rad', 'planet']
/** Filed and owned: said each time, but only a failure not here fails, until it is
 * due. The line goes in the commit that fixes it (a known one that passes fails too). */
const KNOWN = { think2: { bug: 86, owner: 'brains', due: '2027-01-10', what: 'Chrome cannot tell that all threads reach the barrier; lets many more villagers think at once in a browser' } }

const read = f => readFileSync(join(root, f), 'utf8')
const cargo = (dir, ...args) => execFileSync('cargo', ['run', '-q', ...args], { cwd: join(root, dir), stdio: ['ignore', 'ignore', 'inherit'], env: { ...process.env, CARGO_PROFILE_DEV_DEBUG: '0', RUSTFLAGS: `${process.env.RUSTFLAGS ?? ''} -Awarnings`.trim() } })

/** Where line `n` of a joined shader is: its file and line there. */
export const place = (code, files, n) => {
  for (const f of files) {
    const at = code.indexOf(read(f))
    if (at < 0) continue
    const from = code.slice(0, at).split('\n').length, long = read(f).split('\n').length
    if (n >= from && n < from + long) return `${f}:${n - from + 1}`
  }
  return `the constants in front of ${basename(files[0])}, line ${n}`
}

const compile = async list => {
  const server = createServer((_, res) => res.setHeader('Content-Type', 'text/html').end('<p>shaders'))
  await new Promise(ok => server.listen(0, '127.0.0.1', ok))
  const browser = await chromium.launch({ args: ['--enable-unsafe-webgpu', '--use-webgpu-adapter=swiftshader', '--enable-features=Vulkan'] })
  try {
    const page = await browser.newPage()
    await page.goto(`http://127.0.0.1:${server.address().port}/`)
    return await page.evaluate(async list => {
      const adapter = await navigator.gpu?.requestAdapter()
      if (!adapter) throw new Error('this Chromium has no WebGPU adapter')
      const device = await adapter.requestDevice(), out = []
      for (const [name, code] of list) {
        device.pushErrorScope('validation')
        const info = await device.createShaderModule({ code }).getCompilationInfo(), failed = await device.popErrorScope()
        const errors = info.messages.filter(m => m.type === 'error').map(m => [m.lineNum, m.message])
        out.push([name, errors.length || !failed ? errors : [[1, failed.message]]])
      }
      return out
    }, list)
  } finally { await browser.close(); server.close() }
}

if (process.argv[2] === '--selftest') {
  const [[, bad], [, good]] = await compile([['bad', 'fn f(a: u32, b: u32) -> u32 {\n  return a << 2u | b;\n}'], ['good', 'fn f(a: u32, b: u32) -> u32 {\n  return (a << 2u) | b;\n}']])
  if (bad[0]?.[0] !== 2 || good.length) { console.error('FAIL', bad, good); process.exit(1) }
  console.log('it can fail')
  process.exit(0)
}

const tracked = execFileSync('git', ['ls-files', '*.wgsl'], { cwd: root, encoding: 'utf8' }).trim().split('\n')
const missed = tracked.filter(f => !Object.values(SHADERS).flat().includes(f))
let bad = missed.length
for (const f of missed) console.log(`FAIL ${f} is in none of the shaders here: add it to SHADERS in ci/shaders/chrome.mjs`)
const dir = mkdtempSync(join(tmpdir(), 'wgsl-'))
cargo('spikes/rust-core', '-p', 'fv-gpu', '--example', 'wgsl', '--', dir)
cargo('spikes/planet', '--example', 'wgsl', '--', dir)
const code = Object.fromEntries(Object.entries(SHADERS).map(([name, files]) => [name, WRITTEN.includes(name) ? readFileSync(join(dir, `${name}.wgsl`), 'utf8') : files.map(read).join('')]))
rmSync(dir, { recursive: true })
for (const [name, files] of Object.entries(SHADERS)) for (const f of files) if (!code[name].includes(read(f))) { bad++; console.log(`FAIL ${name} no longer holds ${f}: put SHADERS right`) }
for (const [name, errors] of await compile(Object.entries(code))) {
  const k = KNOWN[name], known = k && `bug ${k.bug}, ${k.owner}, due ${k.due}: ${k.what}`, said = errors.map(([line, message]) => `${name}: ${place(code[name], SHADERS[name], line)}: ${message}`)
  const late = k && new Date().toISOString().slice(0, 10) > k.due
  if (known && errors.length && !late) { console.log(`KNOWN (${known}) ${said[0]}`); continue }
  if (known && errors.length) said.push(`${name} is overdue (${known})`)
  if (known && !errors.length) said.push(`${name} compiles now: take it off KNOWN (${known})`)
  if (!said.length) console.log(`ok   ${name}`)
  for (const s of said) console.log(`FAIL ${s}`)
  bad += said.length
}
if (bad) { console.log(`${bad} failed`); process.exit(1) }

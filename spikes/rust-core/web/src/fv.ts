// Loading the two WebAssembly builds, and the shared test scenario.
//
// The packages are produced by wasm-bindgen into dist/pkg-st (single-threaded)
// and dist/pkg-mt (threads). They are loaded by URL at run time rather than
// bundled: the threaded build's worker script finds its own files relative to
// where they are served, so they must stay as wasm-bindgen wrote them.

import type * as Fv from '../dist/pkg-st/fv_wasm.js'

export type FvModule = typeof Fv & { initThreadPool?: (n: number) => Promise<void> }
export type Engine = Fv.Engine

/** The determinism scenario. fv-wasm/examples/native_hashes.rs uses the same. */
export const SCENARIO = { seed: 5, n: 32, nz: 32, lit: 40, ticks: 60 } as const

/** Each loaded module's build id (see `buildId`). */
const ids = new WeakMap<FvModule, string>()

const hex = (b: ArrayBuffer) => [...new Uint8Array(b)].map(x => x.toString(16).padStart(2, '0')).join('')
const sha256 = async (b: BufferSource) => hex(await crypto.subtle.digest('SHA-256', b))
const isHash = (x: unknown): x is string => typeof x === 'string' && /^[0-9a-f]{64}$/.test(x)

/**
 * The builds that ship together, from `version.json` (written by
 * scripts/build.sh beside pkg-st and pkg-mt): the hash of each build's
 * WebAssembly, and `version`, the hash of those hashes sorted and joined with
 * ','. Undefined if the file is missing or not as build.sh writes it (its
 * `version` is checked against its list).
 */
let versionFile: Promise<{ version: string; wasm: string[] } | undefined> | undefined
function shipped() {
  versionFile ??= (async () => {
    try {
      const res = await fetch(new URL('../version.json', import.meta.url), { cache: 'no-store' })
      if (!res.ok) return undefined
      const v = await res.json() as { version?: unknown; wasm?: unknown }
      const wasm = v.wasm && typeof v.wasm === 'object' ? Object.values(v.wasm) : []
      if (!isHash(v.version) || !wasm.length || !wasm.every(isHash)) return undefined
      if (await sha256(new TextEncoder().encode([...wasm].sort().join(','))) !== v.version) return undefined
      return { version: v.version, wasm }
    } catch { return undefined }
  })()
  return versionFile
}

/** Load and start one build: 'st' (single-threaded) or 'mt' (threads). */
export async function load(build: 'st' | 'mt'): Promise<FvModule> {
  const url = new URL(`../pkg-${build}/fv_wasm.js`, import.meta.url).href
  const m = (await import(/* @vite-ignore */ url)) as FvModule & { default: (o?: { module_or_path: BufferSource }) => Promise<unknown> }
  // The module's bytes, fetched here (from where wasm-bindgen's own loader
  // would fetch them) so the build id comes from exactly what runs.
  const res = await fetch(new URL('fv_wasm_bg.wasm', url))
  if (!res.ok) throw new Error(`can't fetch the game's WebAssembly: ${res.status}`)
  const bytes = await res.arrayBuffer()
  const [own, v] = await Promise.all([sha256(bytes), shipped(), m.default({ module_or_path: bytes })])
  ids.set(m, v?.wasm.includes(own) ? v.version : own)
  return m
}

/**
 * Which version of the game a loaded module is, as 64 lowercase hex digits.
 * Two pages agree on results only if their ids are equal. The
 * single-threaded and threaded builds give the same results, so they share
 * one id: `version.json`'s `version`, if the hash of the WebAssembly bytes
 * `load` ran is among the builds it lists. Otherwise (no such file, or
 * these bytes not in it) the id is that hash itself, which matches no
 * correct page. Made from the bytes, never typed by hand.
 */
export function buildId(fv: FvModule): string {
  const id = ids.get(fv)
  if (id === undefined) throw new Error('buildId: not a module from load()')
  return id
}

/** A build id as `buildId` makes them (a peer's is checked with this). */
export const isBuildId = isHash

/** A fresh copy of the scenario world. */
export function scenario(fv: FvModule): Engine {
  const s = SCENARIO
  return new fv.Engine(s.seed, s.n, s.nz, s.lit)
}

/** Run `ticks` whole ticks; return each tick's hash and the time per tick. */
export function run(e: Engine, ticks: number): { hashes: string[]; msPerTick: number } {
  const t0 = performance.now()
  const hashes = e.run(ticks).split(',')
  return { hashes, msPerTick: (performance.now() - t0) / ticks }
}

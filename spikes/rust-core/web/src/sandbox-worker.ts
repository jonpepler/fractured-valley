// The sandbox's simulation, in a Web Worker so the page stays smooth.
//
// Loads the threaded build when the page is cross-origin isolated (the
// service worker arranges it, also on GitHub Pages), else the
// single-threaded one. Runs ticks at 20 a second × the chosen speed, and
// after each batch sends the page the newest view (see
// fv-wasm/src/sandbox.rs, `view_wire`) and the overlay's numbers.
//
// Every tool becomes engine commands for the next tick to run, in the
// order the page sent them, so a session is deterministic and booked.
// Also runs the benchmark (bench.ts) on request.

import { load, type FvModule } from './fv'
import { runBench, type BenchOptions } from './bench'

type Sandbox = InstanceType<FvModule['Sandbox']>

export type ToWorker =
  | { type: 'start'; scene: string; size: [number, number, number]; seed: number; threads: number }
  | { type: 'run'; paused: boolean; speed: number }
  | { type: 'step' }
  | { type: 'put'; box: [number, number, number, number, number, number]; kind: 'solid' | 'air' | 'water'; substance: number; bonded: boolean; um: number; tempC: number }
  | { type: 'hold'; at: [number, number, number] | null; joules: number; waterUm: number; brush: number }
  | { type: 'bench'; options: BenchOptions }
  | { type: 'focus'; x: number; y: number }
  | { type: 'detail'; cells: number }
  | { type: 'screen'; at: [number, number, number]; turns: number; size: [number, number] }

export type FromWorker =
  | { type: 'ready'; build: 'st' | 'mt'; threads: number; substances: string; hardwareConcurrency: number; why: string }
  | { type: 'world'; size: [number, number, number]; ground: number }
  | { type: 'tick'; view: ArrayBuffer; stats: string; msPerTick: number; ticks: number; behind: boolean; memoryMB: number }
  | { type: 'bench-progress'; line: string }
  | { type: 'bench-done'; text: string; json: unknown }
  | { type: 'error'; message: string }

const TICK_MS = 50
let fv: FvModule
let build: 'st' | 'mt' = 'st'
let threads = 1
let sim: Sandbox | null = null
let paused = false
let speed = 1
let stepOnce = false
let hold: { at: [number, number, number]; joules: number; waterUm: number; brush: number } | null = null
let busy = false
/** When the next tick is due (ms, performance.now()). */
let due = 0

const post = (m: FromWorker, transfer: Transferable[] = []) => (self as unknown as Worker).postMessage(m, transfer)

async function init(wanted: number) {
  // Shared memory is what the threads need. (WebKit says a worker of an
  // isolated page isn't isolated itself, yet gives it SharedArrayBuffer.)
  const iso = (self as unknown as { crossOriginIsolated?: boolean }).crossOriginIsolated === true || typeof SharedArrayBuffer !== 'undefined'
  // Why the single-threaded build runs, if it does (shown in the overlay).
  let why = wanted <= 1 ? '1 worker asked for' : iso ? '' : 'page not cross-origin isolated'
  if (iso && wanted > 1) {
    try {
      fv = await load('mt')
      await fv.initThreadPool!(wanted)
      build = 'mt'
      threads = wanted
    } catch (e) {
      why = `threaded build failed: ${e}`
      console.warn(why)
    }
  }
  if (build === 'st') { fv = await load('st'); threads = 1 }
  fv.set_threads(threads > 1 ? 0 : 1)
  post({ type: 'ready', build, threads, substances: fv.Sandbox.substances(), hardwareConcurrency: navigator.hardwareConcurrency, why })
}

function send(ticks: number, ms: number, behind: boolean) {
  if (!sim) return
  const view = sim.view()
  const buf = view.buffer.slice(view.byteOffset, view.byteOffset + view.byteLength) as ArrayBuffer
  post({ type: 'tick', view: buf, stats: sim.stats(), msPerTick: ms, ticks, behind, memoryMB: fv ? fv.memory_bytes() / 1e6 : 0 }, [buf])
}

function applyHold() {
  if (!sim || !hold) return
  const [x, y, z] = hold.at
  const b = hold.brush ?? 0
  if (hold.joules > 0) for (let j = -b; j <= b; j++) for (let i = -b; i <= b; i++) sim.heat(x + i, y + j, z, hold.joules)
  if (hold.waterUm > 0) sim.put_box(x - b, y - b, z, x + b, y + b, z, 'water', 0, false, hold.waterUm, 15)
}

/** Run whatever ticks are due, then come back. */
function loop() {
  if (!sim || busy) { setTimeout(loop, 10); return }
  const now = performance.now()
  const period = TICK_MS / speed
  if (stepOnce) {
    stepOnce = false
    applyHold()
    const ms = sim.step(1)
    send(1, ms, false)
  } else if (!paused && now >= due) {
    // Catch up at most a few ticks per batch; if still behind, let the
    // clock slip (the world runs slower than real time, and says so).
    const wanted = Math.min(4, 1 + Math.floor((now - due) / period))
    let ms = 0
    for (let k = 0; k < wanted; k++) { applyHold(); ms += sim.step(1) }
    const behind = performance.now() - due > 4 * period
    due = behind ? performance.now() + period : due + wanted * period
    send(wanted, ms / wanted, behind)
  }
  let wait = paused ? 20 : Math.max(0, due - performance.now())
  // Spare time before the next tick fills in the valley's view (nearest
  // the camera first); then the new blocks go to the page.
  if (sim && wait > 6 && sim.unsummarised() > 0) {
    sim.fill(Math.min(wait - 3, 30))
    send(0, 0, false)
    wait = paused ? 20 : Math.max(0, due - performance.now())
  }
  setTimeout(loop, Math.min(wait, 20))
}

self.onmessage = async ({ data }: MessageEvent<ToWorker>) => {
  try {
    switch (data.type) {
      case 'start': {
        if (!fv) await init(data.threads)
        sim?.free()
        sim = null
        const [x, y, z] = data.size
        // The generated valley: size[0] is its width in metres.
        sim = data.scene === 'generated' ? fv.Sandbox.generated(x, data.seed) : new fv.Sandbox(data.scene, x, y, z, data.seed)
        const size = Array.from(sim.size()) as [number, number, number]
        post({ type: 'world', size, ground: sim.ground(size[0] >> 1, size[1] >> 1) })
        due = performance.now()
        send(0, 0, false)
        break
      }
      case 'run': paused = data.paused; speed = data.speed; due = performance.now(); break
      case 'step': stepOnce = true; break
      case 'focus': sim?.set_focus(data.x, data.y); break
      case 'detail': sim?.set_detail(data.cells); break
      case 'screen': sim?.set_screen(data.at[0], data.at[1], data.at[2], data.turns, data.size[0], data.size[1]); break
      case 'put': {
        if (!sim) break
        const [x0, y0, z0, x1, y1, z1] = data.box
        sim.put_box(x0, y0, z0, x1, y1, z1, data.kind, data.substance, data.bonded, data.um, data.tempC)
        break
      }
      case 'hold': hold = data.at ? { at: data.at, joules: data.joules, waterUm: data.waterUm, brush: data.brush ?? 0 } : null; break
      case 'bench': {
        if (!fv) await init(data.options.threads)
        busy = true
        try {
          const r = await runBench(fv, build, threads, data.options, line => post({ type: 'bench-progress', line }))
          post({ type: 'bench-done', text: r.text, json: r.json })
        } finally { busy = false; due = performance.now() }
        break
      }
    }
  } catch (e) {
    post({ type: 'error', message: String(e) + (e instanceof Error && e.stack ? `\n${e.stack}` : '') })
  }
}

loop()

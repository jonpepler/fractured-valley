// The sandbox's benchmark: how big a world this machine runs in real time.
//
// Three standard scenes (quiet ground; a campfire being lit; the valley
// with its log crib burning), each at rising sizes, single-threaded and
// (in the threaded build) on every worker. A size holds real time when a
// tick takes at most 50 ms (20 ticks a second). Sizes stop rising once a
// tick takes over twice that. The result is text to paste to the lead,
// plus JSON the page keeps to estimate ms/tick for a chosen size.

import type { FvModule } from './fv'

export type BenchOptions = { threads: number; quick?: boolean }

export type BenchRow = { scene: string; size: [number, number, number]; cells: number; threads: number; msPerTick: number; phases: Record<string, number>; gaps: [string, string] }

export type ValleyRun = { metres: number; size: [number, number, number]; threads: number; windows: { ticks: number; msPerTick: number; fine: number; coarse: number }[]; peakResident: number; peakMemoryMB: number; gaps: [string, string] }

export type BenchResult = { text: string; json: { ua: string; build: string; threads: number; hardwareConcurrency: number; budgetMs: number; rows: BenchRow[]; largest: Record<string, BenchRow | null>; valley?: ValleyRun; at: string } }

/** The generated valley with one grass fire started at a fixed spot (its
 *  middle column, 4×4 cells held at 400 J a tick for 60 ticks): ms/tick
 *  over time as the fire spreads and bricks refine, the most bricks
 *  resident, and the WebAssembly memory's size. On every worker. */
async function valleyFire(fv: FvModule, threads: number, metres: number, ticks: number, progress: (line: string) => void): Promise<ValleyRun> {
  const s = fv.Sandbox.generated(metres, 7)
  const size = Array.from(s.size()) as [number, number, number]
  const cx = size[0] >> 1, cy = size[1] >> 1
  const gz = s.ground(cx, cy)
  const windows: ValleyRun['windows'] = []
  let peakResident = 0, peakMemory = 0, sum = 0, n = 0
  let st: any = null
  for (let t = 0; t < ticks; t++) {
    if (t < 60) for (let dy = 0; dy < 4; dy++) for (let dx = 0; dx < 4; dx++) s.heat(cx + dx, cy + dy, gz, 400)
    sum += s.step(1); n++
    st = JSON.parse(s.stats())
    peakResident = Math.max(peakResident, st.levels.fine + st.levels.coarse)
    peakMemory = Math.max(peakMemory, fv.memory_bytes())
    if (n === 20 || t === ticks - 1) {
      windows.push({ ticks: t + 1, msPerTick: sum / n, fine: st.levels.fine, coarse: st.levels.coarse })
      progress(`valley ${metres} m, fire, ticks to ${t + 1}: ${(sum / n).toFixed(1)} ms/tick, bricks 10 cm ${st.levels.fine} / 40 cm ${st.levels.coarse}`)
      sum = 0; n = 0
      await pause()
    }
  }
  s.free()
  return { metres, size, threads, windows, peakResident, peakMemoryMB: peakMemory / 1048576, gaps: [st.energy_gap, st.mass_gap] }
}

export const BUDGET_MS = 50

const PLANS: Record<string, { sizes: [number, number, number][]; warm: number; ticks: number }> = {
  ground: { sizes: [[16, 16, 16], [32, 32, 16], [64, 64, 16], [96, 96, 24], [128, 128, 24], [192, 192, 24], [256, 256, 32]], warm: 10, ticks: 20 },
  campfire: { sizes: [[16, 16, 16], [24, 24, 24], [32, 32, 24], [48, 48, 32], [64, 64, 32], [96, 96, 32], [128, 128, 48]], warm: 30, ticks: 20 },
  valley: { sizes: [[32, 32, 32], [48, 48, 40], [64, 64, 40], [96, 96, 48], [128, 128, 48]], warm: 30, ticks: 20 },
}
const QUICK: Record<string, { sizes: [number, number, number][]; warm: number; ticks: number }> = {
  ground: { sizes: [[16, 16, 16], [24, 24, 16]], warm: 2, ticks: 3 },
  campfire: { sizes: [[16, 16, 16]], warm: 2, ticks: 3 },
  valley: { sizes: [[32, 32, 32]], warm: 2, ticks: 3 },
}

const pause = () => new Promise(r => setTimeout(r, 0))
const pad = (s: string | number, n: number) => String(s).padStart(n)

export async function runBench(fv: FvModule, build: string, threads: number, o: BenchOptions, progress: (line: string) => void): Promise<BenchResult> {
  const plans = o.quick ? QUICK : PLANS
  const configs = build === 'mt' && threads > 1 ? [1, threads] : [1]
  const rows: BenchRow[] = []
  const phaseNames = ['diffuse', 'flow', 'advect', 'react', 'radiate', 'structure+bodies', 'other']
  for (const [scene, plan] of Object.entries(plans)) {
    for (const t of configs) {
      fv.set_threads(t > 1 ? 0 : 1)
      for (const size of plan.sizes) {
        const s = new fv.Sandbox(scene, size[0], size[1], size[2], 1)
        s.step(plan.warm)
        const ms = s.step(plan.ticks)
        const st = JSON.parse(s.stats())
        const real = Array.from(s.size()) as [number, number, number]
        const row: BenchRow = { scene, size: real, cells: real[0] * real[1] * real[2], threads: t, msPerTick: ms, phases: st.phases, gaps: [st.energy_gap, st.mass_gap] }
        s.free()
        rows.push(row)
        progress(`${scene} ${real.join('×')} on ${t} thread${t > 1 ? 's' : ''}: ${ms.toFixed(1)} ms/tick`)
        await pause()
        if (ms > 2 * BUDGET_MS) break
      }
    }
  }
  fv.set_threads(threads > 1 ? 0 : 1)
  const valley = await valleyFire(fv, configs[configs.length - 1], o.quick ? 16 : 50, o.quick ? 30 : 200, progress)
  const largest: Record<string, BenchRow | null> = {}
  for (const scene of Object.keys(plans)) for (const t of configs) {
    const ok = rows.filter(r => r.scene === scene && r.threads === t && r.msPerTick <= BUDGET_MS)
    largest[`${scene}/${t}`] = ok.length ? ok.reduce((a, b) => (b.cells > a.cells ? b : a)) : null
  }
  const ua = navigator.userAgent
  const lines = [
    'Fractured Valley sandbox benchmark',
    `when: ${new Date().toISOString()}`,
    `browser: ${ua}`,
    `build: ${build === 'mt' ? `threaded, ${threads} workers` : 'single-threaded'} (hardwareConcurrency ${navigator.hardwareConcurrency})${o.quick ? ' — QUICK (CI) sizes' : ''}`,
    `real time: a tick in at most ${BUDGET_MS} ms (20 ticks/s)`,
    '',
    'largest size that holds real time:',
    ...Object.entries(largest).map(([k, r]) => {
      const [scene, t] = k.split('/')
      return `  ${scene.padEnd(9)} ${t.padStart(2)} thread${t === '1' ? ' ' : 's'}: ${r ? `${r.size.join('×')} cells (${(r.size[0] / 10).toFixed(1)}×${(r.size[1] / 10).toFixed(1)}×${(r.size[2] / 10).toFixed(1)} m), ${r.msPerTick.toFixed(1)} ms/tick` : 'none (even the smallest is slower)'}`
    }),
    '',
    `${'scene'.padEnd(9)} ${'size'.padEnd(12)} ${pad('cells', 8)} ${pad('thr', 3)} ${pad('ms/tick', 8)}  ${phaseNames.map(p => pad(p.replace('structure+bodies', 'struct'), 7)).join(' ')}  gaps`,
    ...rows.map(r => `${r.scene.padEnd(9)} ${r.size.join('×').padEnd(12)} ${pad(r.cells, 8)} ${pad(r.threads, 3)} ${pad(r.msPerTick.toFixed(2), 8)}  ${phaseNames.map(p => pad((r.phases[p] ?? 0).toFixed(2), 7)).join(' ')}  ${r.gaps.join('/')}`),
    '',
    `generated valley, ${valley.metres} m (${valley.size.join('×')} cells, two levels), one grass fire, ${valley.threads} thread${valley.threads > 1 ? 's' : ''}:`,
    ...valley.windows.map(w => `  to tick ${pad(w.ticks, 4)}: ${pad(w.msPerTick.toFixed(1), 7)} ms/tick   bricks at 10 cm ${pad(w.fine, 5)}, at 40 cm ${pad(w.coarse, 6)}`),
    `  most bricks resident ${valley.peakResident}; WebAssembly memory ${valley.peakMemoryMB.toFixed(0)} MB; gaps ${valley.gaps.join('/')}`,
  ]
  return { text: lines.join('\n'), json: { ua, build, threads, hardwareConcurrency: navigator.hardwareConcurrency, budgetMs: BUDGET_MS, rows, largest, valley, at: new Date().toISOString() } }
}

/** Estimated ms/tick for a scene and size, from a saved benchmark: the
 *  same scene's rows on the most threads, interpolated by cell count. */
export function estimate(json: BenchResult['json'] | null, scene: string, cells: number): number | null {
  if (!json) return null
  const t = Math.max(...json.rows.filter(r => r.scene === scene).map(r => r.threads))
  const rows = json.rows.filter(r => r.scene === scene && r.threads === t).sort((a, b) => a.cells - b.cells)
  if (!rows.length) return null
  if (rows.length === 1) return rows[0].msPerTick * cells / rows[0].cells
  let a = rows[0], b = rows[1]
  for (let k = 1; k < rows.length; k++) { a = rows[k - 1]; b = rows[k]; if (cells <= b.cells) break }
  return Math.max(0, a.msPerTick + (b.msPerTick - a.msPerTick) * (cells - a.cells) / (b.cells - a.cells))
}

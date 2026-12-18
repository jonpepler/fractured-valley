// Runs `fire_memory` on the threaded build (see memory.ts).
import { load } from './fv'

self.onmessage = async ({ data }: MessageEvent<{ metres: number; ticks: number; detail: number; threads: number }>) => {
  try {
    const mt = await load('mt')
    if (!mt.threaded()) throw new Error('pkg-mt is not the threaded build')
    await mt.initThreadPool!(data.threads)
    mt.set_threads(0)
    const t0 = performance.now()
    const bytes = Array.from(mt.fire_memory(data.metres, data.ticks, data.detail, 20))
    postMessage({ ...data, every: 20, bytes, peak: Math.max(...bytes), seconds: (performance.now() - t0) / 1000 })
  } catch (err) {
    postMessage({ error: String(err) + (err instanceof Error && err.stack ? `\n${err.stack}` : '') })
  }
}

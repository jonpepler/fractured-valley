// The sandbox page: picks a world, runs it in a worker (sandbox-worker.ts),
// draws it with fv-render on the canvas (fv-sandbox, WebGPU or WebGL2),
// and turns clicks into engine commands.
//
// Query flags (for tests and links):
//   ?autostart=1          start at once with the settings below
//   &scene=ground&size=24,24,16&threads=4&speed=1
//   &webgl=1              draw with WebGL2 even if WebGPU is there
//   &zoom=N               start at this zoom (1…12 pixel scale; 0…−3 out)
//   &metres=50            the generated valley's width
//   &bench=1              run the benchmark at load; &quick=1 small sizes
//                         (results on window.benchResult, as for CI)

import type { FromWorker, LivingCaps, ToWorker } from './sandbox-worker'
import { estimate, type BenchResult } from './bench'

type Screen = {
  backend(): string; resize(w: number, h: number): void; push_view(b: Uint8Array): void; push_living(b: Uint8Array): void; clear(): void
  draw(t: number, turns: number, cx: number, cy: number, cz: number, scale: number): boolean
  pick(px: number, py: number): Int32Array; stats(): string; set_tint(on: boolean): void
  hold_done(on: boolean): void; outstanding(): number
}

declare global { interface Window { sandbox?: unknown; benchResult?: unknown; error?: string } }

const $ = <T extends HTMLElement>(id: string) => document.getElementById(id) as T
const params = new URLSearchParams(location.search)
const canvas = $<HTMLCanvasElement>('screen')
const overlay = $<HTMLPreElement>('overlay')

// ---- state ------------------------------------------------------------------
let screen: Screen | null = null
let worker: Worker
let ready: Extract<FromWorker, { type: 'ready' }> | null = null
let size: [number, number, number] | null = null
let stats: Record<string, any> | null = null
let msPerTick = 0
let behind = false
let paused = false
let speed = Number(params.get('speed') ?? 1)
let turns = 0
// Zoom: 1…12 is the pixel scale; 0, −1, −2, −3 zoom out by drawing on a
// canvas 2, 3, 4, 5 times the screen's size, which the browser shrinks.
let zoom = 4
const scaleOf = () => Math.max(1, zoom)
const multOf = () => (zoom >= 1 ? 1 : 2 - zoom)
function setZoom(z: number) { zoom = Math.max(-3, Math.min(12, z)); fitCanvas() }
let tint = false
let centre: [number, number, number] = [0, 0, 0]
let tool = 'place'
let lastViewAt = 0
let tickPeriod = 50
/** The world's speed as run, in multiples of real time, and when it was last measured. */
let realRate = 0, rateAt = 0, rateTick = 0
/** Over 4×, or "max" (0): each view sums many ticks (a time-lapse). */
const fastSpeed = () => speed === 0 || speed > 4
const periodFor = (s: number) => s === 0 || s > 4 ? tickPeriod : 50 / s
const speedName = (s: number) => s === 0 ? 'max' : `${s}×`
let frames = 0, fps = 0, fpsAt = performance.now(), drawMs = 0
let error = ''
let hintWas: string | null = null, hintTimer: ReturnType<typeof setTimeout> | undefined
const BENCH_KEY = 'fv-sandbox-bench'
let bench: BenchResult['json'] | null = null
try { bench = JSON.parse(localStorage.getItem(BENCH_KEY) ?? 'null') } catch { bench = null }

const send = (m: ToWorker) => worker.postMessage(m)
/** For tests: the latest stats, and a way in. */
const api: Record<string, unknown> = { post: (m: ToWorker) => send(m), setTool: (t: string) => { tool = t }, turn: (k: number) => { turns = ((turns + k) % 4 + 4) % 4 } }
window.sandbox = api
const fail = (msg: string) => { error = msg; window.error = msg; console.error(msg) }

// ---- the screen -------------------------------------------------------------
async function openScreen() {
  const url = new URL('../pkg-screen/fv_sandbox.js', import.meta.url).href
  const m = await import(/* @vite-ignore */ url)
  await m.default()
  fitCanvas()
  screen = await m.open_screen(canvas, params.get('webgl') === '1') as Screen
}

function fitCanvas() {
  const dpr = Math.min(window.devicePixelRatio || 1, 2) * multOf()
  const w = Math.min(8192, Math.max(1, Math.round(canvas.clientWidth * dpr))), h = Math.min(8192, Math.max(1, Math.round(canvas.clientHeight * dpr)))
  if (canvas.width !== w || canvas.height !== h) { canvas.width = w; canvas.height = h; screen?.resize(w, h) }
}
new ResizeObserver(fitCanvas).observe(canvas)

/** The column the worker fills the view in from first (the camera's). */
let focusSent = [NaN, NaN]
/** How fine the valley is drawn (cells on a side): by the zoom alone, 10 cm
 * until a cell is about a pixel or less, then 40 cm; `&detail=` fixes it. */
let detailSent = 0
let manualFrames = params.get('frames') === 'manual'
let drawWanted = false
/** What a frame really costs the page: from a draw to the next animation
 * frame (the browser presents it on this thread; on a software GPU that can
 * take seconds). When frames are slow, the next draw waits as long again,
 * so at least half the time is free for input. */
let frameCost = 0, drawnAt = 0, drewLast = false
// Back from a hidden tab: the gap isn't a frame's cost.
document.addEventListener('visibilitychange', () => { drewLast = false })
api.requestDraw = () => { drawWanted = true }
/** Save the world: its bytes, or why not now (Sandbox::save). */
let saveWaiting: ((r: { bytes: ArrayBuffer | null; error: string }) => void) | null = null
api.save = () => new Promise<{ bytes: ArrayBuffer | null; error: string }>(res => { saveWaiting = res; send({ type: 'save' }) })
/** Start from a save's bytes instead of a new world: a peer's (joining late),
 * or with `local`, a file the player chose themselves, which may be from
 * before checkpoints held their length (a peer's of those are refused). */
function load(bytes: ArrayBuffer, local: boolean) {
  if (!worker) startWorker()
  error = ''
  const m: ToWorker = { type: 'load', bytes, threads: +$<HTMLInputElement>('threads').value, local }
  worker.postMessage(m, [bytes])
  // The worker starts a loaded world paused: so does the pause button.
  setPaused(true)
}
/** A peer's save (joining late). */
api.load = (bytes: ArrayBuffer) => load(bytes, false)
/** A save file the player opens themselves. */
api.loadLocal = (bytes: ArrayBuffer) => load(bytes, true)
/** Draw only when asked from now on (or again every frame): a test can
 * stop the drawing, ask for one frame and wait for it to be drawn
 * (`drawn` counts frames) before taking a screenshot. */
api.setManualFrames = (on: boolean) => { manualFrames = on }
api.frameCost = () => frameCost
/** For tests (bug 52): hold back the GPU's "done"s, as a frame that takes
 * as long as it's held would, and how many frames are still in flight. */
api.holdDone = (on: boolean) => screen?.hold_done(on)
api.outstanding = () => screen?.outstanding() ?? 0
const detailOf = () => (params.get('detail') !== null ? +params.get('detail')! : multOf() >= 4 ? 4 : 1)
/** What the screen shows, as last told the worker (zoomed in, only that is
 * drawn at 10 cm): centre, turns, native image size. */
let screenSent: number[] = []
const screenNow = () => [Math.round(centre[0]), Math.round(centre[1]), Math.round(centre[2]), turns, Math.ceil(canvas.width / scaleOf()), Math.ceil(canvas.height / scaleOf())]
function frame() {
  requestAnimationFrame(frame)
  const now = performance.now()
  // A frame's cost, capped at a second (a hidden tab or a one-off stall
  // isn't what frames cost).
  if (drewLast) { const c = Math.min(now - drawnAt, 1000); frameCost = frameCost === 0 ? c : frameCost * 0.7 + c * 0.3; drewLast = false }
  if (!screen || !size) return
  if (Math.abs(centre[0] - focusSent[0]) >= 8 || Math.abs(centre[1] - focusSent[1]) >= 8 || Number.isNaN(focusSent[0])) {
    focusSent = [centre[0], centre[1]]
    send({ type: 'focus', x: Math.round(centre[0]), y: Math.round(centre[1]) })
  }
  const sc = screenNow()
  if (screenSent.length === 0 || sc.some((v, i) => (i < 3 ? Math.abs(v - screenSent[i]) >= 4 : v !== screenSent[i]))) {
    screenSent = sc
    send({ type: 'screen', at: [sc[0], sc[1], sc[2]], turns: sc[3], size: [sc[4], sc[5]] })
    // The worklet pans by the camera's view, so it follows the turns.
    soundNode?.port.postMessage({ type: 'turns', turns: sc[3] })
  }
  if (detailOf() !== detailSent) { detailSent = detailOf(); send({ type: 'detail', cells: detailSent }) }
  // `&frames=manual`: draw only when asked (recordings on a slow GPU).
  if (manualFrames && !drawWanted) return
  // Slow frames (over 50 ms): leave as long again free before the next.
  if (frameCost > 50 && now - drawnAt < Math.min(2 * frameCost, 1000)) return
  const t0 = performance.now()
  const t = paused ? 1 : Math.min(1, (t0 - lastViewAt) / tickPeriod)
  let drew = false
  try { drew = screen.draw(t, turns, Math.round(centre[0]), Math.round(centre[1]), Math.round(centre[2]), scaleOf()) } catch (e) { fail(`draw: ${e}`) }
  // Not drawn: the GPU is still on the last frame (or nothing to draw yet).
  if (!drew) return
  drawWanted = false
  drawnAt = performance.now()
  drewLast = true
  const took = performance.now() - t0
  drawMs = drawMs * 0.9 + took * 0.1
  api.lastDrawMs = took
  api.drawn = ((api.drawn as number) || 0) + 1
  frames++
  if (t0 - fpsAt > 500) { fps = frames * 1000 / (t0 - fpsAt); frames = 0; fpsAt = t0; showOverlay() }
}

function showOverlay() {
  const s = stats
  const lines: string[] = []
  if (error) lines.push(`<span class="bad">error: ${error.split('\n')[0]}</span>`)
  if (!ready || !s) { overlay.innerHTML = lines.concat(['loading…']).join('\n'); return }
  const ok = (v: string) => v === '0' ? `<span class="good">${v}</span>` : `<span class="bad">${v}</span>`
  lines.push(`${screen?.backend() ?? '?'} · ${ready.build === 'mt' ? `${ready.threads} workers` : `1 thread${ready.why ? ` (${ready.why.slice(0, 80)})` : ''}`} · ${size?.join('×')} cells`)
  const slow = speed !== 0 && msPerTick > 50 / speed
  const ran = !paused && realRate > 0 ? ` · running ${realRate >= 10 ? realRate.toFixed(0) : realRate.toFixed(2)}× real time` : ''
  lines.push(`fps ${fps.toFixed(0)} (draw ${drawMs.toFixed(1)} ms) · tick ${s.tick} · ${paused ? 'paused' : speedName(speed)}${ran}${!paused && (slow || behind) ? ` <span class="bad">· slower than asked (${(msPerTick / (50 / speed)).toFixed(1)}× too slow)</span>` : ''}`)
  lines.push(`ms/tick ${msPerTick.toFixed(1)}${speed === 0 ? '' : `  (budget ${(50 / speed).toFixed(1)})`}`)
  lines.push('  ' + Object.entries(s.phases as Record<string, number>).map(([k, v]) => `${k.replace('structure+bodies', 'struct')} ${v.toFixed(1)}`).join(' · '))
  if (s.levels) {
    const l = s.levels
    lines.push(`bricks: 10 cm ${l.fine.toLocaleString()} · 40 cm ${l.coarse.toLocaleString()} · not resident ${l.absent.toLocaleString()}${l.pending ? ` · edits waiting to refine ${l.pending}` : ''}${l.unsummarised ? ` · view filling in (${l.unsummarised.toLocaleString()} to go)` : ''} · drawn at ${detailSent === 4 ? '40 cm (zoomed out)' : '10 cm'}${tint ? ' (tint: warm 10 cm, blue 40 cm, grey not resident)' : ' (L: tint by level)'}`)
    lines.push(`active cells ${s.active_cells.toLocaleString()} (the 10 cm bricks) · pieces ${s.pieces}${s.in_flight ? ' (falling)' : ''}${l.limit === 'held' ? ' · fire held back by the limit' : l.limit === 'coarser' ? ' · near the limit: ground behind the fire goes to 40 cm sooner' : ''}`)
  } else lines.push(`active cells ${s.active_cells.toLocaleString()} / ${s.cells.toLocaleString()} · pieces ${s.pieces}${s.in_flight ? ' (falling)' : ''}`)
  // The books are checked a few times a second while running (stats_every).
  const at = s.books_tick !== undefined && s.books_tick !== s.tick ? ` (at tick ${s.books_tick})` : ''
  lines.push(`gaps${at}: energy ${ok(s.energy_gap)} µJ · mass ${ok(s.mass_gap)} mg · impossible ${s.first_impossible === null ? '<span class="good">none</span>' : `<span class="bad">${s.first_impossible}</span>`}`)
  lines.push(`edits ${s.edits} · hash ${s.hash}`)
  overlay.innerHTML = lines.join('\n')
}

// ---- sound (an early test) ----------------------------------------------------
// Off by default: until the button is pressed the page runs exactly as it
// always did (no AudioContext, no packets). On: the worker turns the sim's
// sound on, its packets go straight to an AudioWorklet (sound-worklet.js), and the
// worklet synthesises them. Mute and volume are the slider; the button
// starts it, as browsers require a click before audio.
/** How long the sound takes to fade before the audio stops (ms). */
const FADE_MS = 60
let soundOn = false
let audioCtx: AudioContext | null = null
let soundNode: AudioWorkletNode | null = null
const soundDebug: Record<string, unknown> = { on: false, packets: 0, bytes: 0, processed: 0, rms: 0, queued: 0, fire: 0, state: 'off' }
api.soundDebug = soundDebug

async function toggleSound() {
  soundOn = !soundOn
  soundDebug.on = soundOn
  $('sound').textContent = soundOn ? 'sound: on' : 'sound: off'
  $('sound').classList.toggle('on', soundOn)
  if (soundOn && !audioCtx) {
    try {
      audioCtx = new AudioContext()
      await audioCtx.audioWorklet.addModule('sound-worklet.js')
      soundNode = new AudioWorkletNode(audioCtx, 'fv-sound', { outputChannelCount: [2] })
      soundNode.connect(audioCtx.destination)
      soundNode.port.onmessage = ({ data }) => {
        if (data.type === 'level') Object.assign(soundDebug, { processed: data.processed, rms: data.rms, queued: data.queued, packets: data.packets, bytes: data.bytes, fire: data.fire })
      }
      // The packets go from the worker straight to the audio, not by this page:
      // it may be busy drawing.
      const line = new MessageChannel()
      soundNode.port.postMessage({ type: 'line', port: line.port1 }, [line.port1])
      worker.postMessage({ type: 'sound-line', port: line.port2 } satisfies ToWorker, [line.port2])
      setVolume()
    } catch (e) {
      fail(`sound: ${e}`)
      try { void audioCtx?.close() } catch { /* fine */ }
      audioCtx = null
      soundNode = null
      soundOn = false
      soundDebug.on = false
      $('sound').textContent = 'sound: off'
      $('sound').classList.remove('on')
      return
    }
  }
  if (soundOn) {
    // What was waiting when it went off is old by now; the view's turns may
    // have changed since they were last sent.
    soundNode?.port.postMessage({ type: 'reset' })
    soundNode?.port.postMessage({ type: 'turns', turns })
    soundNode?.port.postMessage({ type: 'paused', paused })
    setVolume()
  } else {
    // Fade first: stopping the audio in the middle of a sound clicks.
    soundNode?.port.postMessage({ type: 'volume', v: 0 })
    send({ type: 'sound', on: false })
    await new Promise(r => setTimeout(r, FADE_MS))
  }
  // (Pressed again meanwhile: the later press decides.)
  if (audioCtx) { try { await (soundOn ? audioCtx.resume() : audioCtx.suspend()) } catch { /* fine */ } }
  soundDebug.state = audioCtx?.state ?? 'off'
  send({ type: 'sound', on: soundOn })
}

function setVolume() {
  if (!soundOn) return // off: it stays faded
  const v = +$<HTMLInputElement>('volume').value / 100
  soundNode?.port.postMessage({ type: 'volume', v: v * v }) // a taper that feels even
}

// ---- the worker -------------------------------------------------------------
function startWorker() {
  worker = new Worker(new URL('./sandbox-worker.js', import.meta.url), { type: 'module' })
  // (Nothing more comes from it then: what goes on must not go on for ever.)
  worker.onerror = e => { fail(`worker: ${e.message}`); soundNode?.port.postMessage({ type: 'paused', paused: true }) }
  worker.onmessage = ({ data }: MessageEvent<FromWorker>) => {
    switch (data.type) {
      case 'ready': {
        ready = data
        Object.assign(api, { build: data.build, threads: data.threads, why: data.why })
        const sel = $<HTMLSelectElement>('substance')
        sel.innerHTML = data.substances.split(',').map(p => { const [id, name] = p.split(':'); return `<option value="${id}"${name === 'wood' ? ' selected' : ''}>${name}</option>` }).join('')
        break
      }
      case 'world':
        showLiving(data.living)
        size = data.size
        centre = [size[0] / 2, size[1] / 2, data.ground >= 0 ? data.ground : Math.min(6, size[2] / 3)]
        // Fit the whole world: it spans 2(nx + ny) native pixels across and
        // (nx + ny) + 2nz down.
        {
          // Fit the whole world: 2(nx + ny) native pixels across, (nx + ny) + 2nz down.
          const dpr = Math.min(window.devicePixelRatio || 1, 2)
          const fit = Math.min(canvas.clientWidth * dpr / (2 * (size[0] + size[1]) + 8), canvas.clientHeight * dpr / (size[0] + size[1] + 2 * size[2] + 8))
          setZoom(params.get('zoom') !== null ? +params.get('zoom')! : fit >= 1 ? Math.min(8, Math.floor(fit)) : 2 - Math.ceil(1 / fit))
        }
        screen?.clear()
        focusSent = [NaN, NaN]
        detailSent = 0
        screenSent = []
        break
      case 'tick':
        screen?.push_view(new Uint8Array(data.view))
        if (data.living) {
          screen?.push_living(new Uint8Array(data.living))
          // How many people and animals there are (FVL1: their count follows
          // the tick and the wind), for tests.
          if (data.living.byteLength >= 28) api.figures = new DataView(data.living).getUint32(24, true)
        }
        stats = JSON.parse(data.stats)
        if (data.ticks > 0) {
          msPerTick = data.msPerTick
          const now = performance.now()
          // How fast the world really runs: ticks a second against 20, over
          // a second or more (messages can arrive in bursts).
          const tick = (stats as { tick: number }).tick
          if (rateAt === 0 || tick < rateTick) { rateAt = now; rateTick = tick }
          else if (now - rateAt >= 1000) { realRate = (tick - rateTick) * 50 / (now - rateAt); rateAt = now; rateTick = tick }
          // At fast speeds a view sums many ticks: blend over the gap between views.
          if (fastSpeed()) tickPeriod = Math.max(16, now - lastViewAt)
        }
        behind = data.behind
        // A view that only filled in more of the same tick doesn't restart the blend.
        if (data.ticks > 0) lastViewAt = performance.now()
        Object.assign(api, { stats, backend: screen?.backend(), build: ready?.build, threads: ready?.threads, why: ready?.why, memoryMB: data.memoryMB })
        break
      case 'bench-progress': $('benchStatus').textContent = data.line; break
      case 'saved': { const r = saveWaiting; saveWaiting = null; r?.(data); break }
      case 'skip-progress': {
        // The skip buttons show how far a skip has got, and wait meanwhile.
        const going = data.days < data.of
        for (const [id, label] of [['skipSeason', 'skip a season'], ['skipYear', 'skip a year']] as const) {
          const b = $<HTMLButtonElement>(id)
          b.disabled = going
          b.textContent = going && +(b.dataset.days ?? 0) === data.of ? `skipping… day ${data.days} of ${data.of}` : label
        }
        break
      }
      case 'bench-done': {
        $<HTMLTextAreaElement>('benchOut').value = data.text
        $('benchStatus').textContent = 'done: copy the results below and paste them to the lead'
        bench = data.json as BenchResult['json']
        try { localStorage.setItem(BENCH_KEY, JSON.stringify(bench)) } catch { /* private window */ }
        window.benchResult = { text: data.text, json: data.json }
        useDefaultSize()
        break
      }
      case 'refused': {
        // Said where the hints are, for a few seconds.
        const h = $('hint')
        hintWas ??= h.textContent
        h.textContent = data.message
        clearTimeout(hintTimer)
        hintTimer = setTimeout(() => { h.textContent = hintWas }, 5000)
        break
      }
      case 'error': fail(data.message); break
    }
  }
}

// ---- world settings ---------------------------------------------------------
function chosenSize(): [number, number, number] {
  const r8 = (v: number) => Math.max(8, Math.ceil(v / 8) * 8)
  return [r8(+$<HTMLInputElement>('sx').value), r8(+$<HTMLInputElement>('sy').value), r8(+$<HTMLInputElement>('sz').value)]
}
function showEstimate() {
  const scene = $<HTMLSelectElement>('scene').value
  const gen = scene === 'generated'
  $('metresRow').hidden = !gen; $('presetRow').hidden = gen; $('xyzRow').hidden = gen
  if (gen) {
    const m = +$<HTMLSelectElement>('metres').value
    const v = bench?.valley
    $('estimate').textContent = `about ${m} × ${m} m of generated valley, its full height` +
      (v ? ` · last benchmark (${v.metres} m, one fire): ${v.windows[0].msPerTick.toFixed(0)} ms/tick at first, ${v.windows[v.windows.length - 1].msPerTick.toFixed(0)} as the fire spread` : ' · run the benchmark for timings')
    return
  }
  const s = chosenSize()
  const cells = s[0] * s[1] * s[2]
  const ms = estimate(bench, scene, cells)
  const square = scene !== 'ground' && s[0] !== s[1] ? ' · this scene needs x = y' : ''
  $('estimate').textContent = `${cells.toLocaleString()} cells (${(s[0] / 10).toFixed(1)} × ${(s[1] / 10).toFixed(1)} × ${(s[2] / 10).toFixed(1)} m)` +
    (ms === null ? ' · run the benchmark for an ms/tick estimate' : ` · ≈ ${ms.toFixed(0)} ms/tick here${ms > 50 ? ' (slower than real time)' : ''}`) + square
}
$<HTMLSelectElement>('preset').onchange = e => {
  const v = (e.target as HTMLSelectElement).value
  if (v !== 'custom') { const [x, y, z] = v.split(','); $<HTMLInputElement>('sx').value = x; $<HTMLInputElement>('sy').value = y; $<HTMLInputElement>('sz').value = z }
  showEstimate()
}
for (const id of ['sx', 'sy', 'sz']) $(id).oninput = () => { $<HTMLSelectElement>('preset').value = 'custom'; showEstimate() }
$('scene').onchange = () => useDefaultSize()
$('metres').onchange = showEstimate
// Workers: two cores left for the page and the browser, at most 6 (more
// lost to fewer on a busy 14-core M4 in Chrome; Safari reports 8).
$<HTMLInputElement>('threads').value = String(params.get('threads') ?? Math.max(1, Math.min(6, (navigator.hardwareConcurrency || 4) - 2)))

/** The starting size: the largest the last benchmark ran in real time for
 *  this scene (on the most workers), else what the owner's M4 managed on
 *  16 Dec: 32×32×24 in Safari, 16³ elsewhere. */
function defaultSize(scene: string): [number, number, number] {
  const keys = bench ? Object.keys(bench.largest).filter(k => k.startsWith(`${scene}/`)) : []
  const best = keys.map(k => bench!.largest[k]).filter(r => r !== null).sort((a, b) => b!.threads - a!.threads)[0]
  if (best) return best.size
  const safari = /Safari/.test(navigator.userAgent) && !/Chrome|Chromium|Android/.test(navigator.userAgent)
  return scene === 'valley' ? [32, 32, 32] : safari ? [32, 32, 24] : [16, 16, 16]
}
function useDefaultSize() {
  const [x, y, z] = defaultSize($<HTMLSelectElement>('scene').value)
  $<HTMLInputElement>('sx').value = String(x); $<HTMLInputElement>('sy').value = String(y); $<HTMLInputElement>('sz').value = String(z)
  const preset = `${x},${y},${z}`
  const sel = $<HTMLSelectElement>('preset')
  sel.value = [...sel.options].some(o => o.value === preset) ? preset : 'custom'
  showEstimate()
}

function start() {
  error = ''
  const s = chosenSize()
  const scene = $<HTMLSelectElement>('scene').value
  if (scene === 'generated') { s[0] = +$<HTMLSelectElement>('metres').value; s[1] = s[2] = 0 }
  else if (scene !== 'ground') { s[1] = s[0] }
  send({ type: 'start', scene, size: s, seed: scene === 'generated' ? 7 : 1, threads: +$<HTMLInputElement>('threads').value })
  send({ type: 'run', paused, speed })
}
$('start').onclick = start

// ---- tools ------------------------------------------------------------------
for (const b of $('tools').querySelectorAll('button')) {
  b.addEventListener('click', () => { tool = b.dataset.tool!; for (const o of $('tools').querySelectorAll('button')) o.classList.toggle('on', o === b); fillKinds() })
}

/** The cell under a mouse event and the face's normal, in world cells. */
function aim(e: MouseEvent): { cell: [number, number, number]; normal: [number, number, number] } | null {
  if (!screen) return null
  const r = canvas.getBoundingClientRect()
  const k = canvas.width / r.width
  const p = screen.pick((e.clientX - r.left) * k, (e.clientY - r.top) * k)
  if (p.length < 6) return null
  return { cell: [p[0], p[1], p[2]], normal: [p[3], p[4], p[5]] }
}

function useTool(e: MouseEvent, first: boolean) {
  const a = aim(e)
  if (!a || !size) { if (first) send({ type: 'hold', at: null, joules: 0, waterUm: 0, brush: 0 }); return }
  api.aimed = a.cell
  const b = (+$<HTMLSelectElement>('brush').value - 1) / 2
  const sub = +$<HTMLSelectElement>('substance').value
  const [x, y, z] = a.cell
  const [nx, ny, nz] = a.normal
  const out: [number, number, number] = [x + nx, y + ny, z + nz]
  const box = (c: [number, number, number], h = 0): [number, number, number, number, number, number] => [c[0] - b, c[1] - b, c[2], c[0] + b, c[1] + b, c[2] + h]
  switch (tool) {
    case 'place': send({ type: 'put', box: box(out), kind: 'solid', substance: sub, bonded: true, um: 0, tempC: 15 }); break
    case 'erase': send({ type: 'put', box: box(a.cell), kind: 'air', substance: 0, bonded: false, um: 0, tempC: 15 }); break
    // A torch: 500 J a tick (10 kW) on each cell under the brush while the
    // button is held.
    case 'ignite': send({ type: 'hold', at: a.cell, joules: 500, waterUm: 0, brush: b }); break
    // Pouring: 2 mm of water a tick on each cell above the surface under
    // the brush.
    case 'water': send({ type: 'hold', at: out, joules: 0, waterUm: 2000, brush: b }); break
    // A bonded 3×3×3 block of the substance, 1.2 m above the surface.
    // A person, an animal or a plant of the chosen kind, on the face clicked.
    case 'body': case 'animal': case 'plant': if (first) send({ type: 'living', what: tool, at: out, kind: $<HTMLSelectElement>('kind').value }); break
    case 'walk': if (first) send({ type: 'walk', at: out, run: e.shiftKey }); break
    case 'drop': if (first) { const c: [number, number, number] = [out[0], out[1], Math.min(size[2] - 3, out[2] + 12)]; send({ type: 'put', box: [c[0] - 1, c[1] - 1, c[2], c[0] + 1, c[1] + 1, c[2] + 2], kind: 'solid', substance: sub, bonded: true, um: 0, tempC: 15 }) } break
  }
}

/** Show the living-thing tools this sim has, and fill the kind menu for
 * the chosen one from its `living_kinds` ({bodies, animals, plants}). */
let livingKinds: Record<string, string[]> = {}
function showLiving(c: LivingCaps) {
  try { livingKinds = JSON.parse(c.kinds || '{}') } catch { livingKinds = {} }
  const show = { body: c.body, walk: c.walk, animal: c.animal, plant: c.plant }
  for (const b of $('tools').querySelectorAll<HTMLButtonElement>('button[data-tool]')) {
    const t = b.dataset.tool as keyof typeof show
    if (t in show) b.hidden = !show[t]
  }
  $('skipSeason').hidden = $('skipYear').hidden = !c.grow
  $('dies').hidden = !c.die
  fillKinds()
}
function fillKinds() {
  const list = { body: livingKinds.bodies, animal: livingKinds.animals, plant: livingKinds.plants }[tool as 'body' | 'animal' | 'plant']
  $('kindRow').hidden = !list
  if (list) $<HTMLSelectElement>('kind').innerHTML = list.map(k => `<option>${k}</option>`).join('')
}

/** Centre the camera on the cell drawn under a page point. */
function centreOn(clientX: number, clientY: number) {
  const a = aim({ clientX, clientY } as MouseEvent)
  if (a) centre = [a.cell[0], a.cell[1], a.cell[2]]
}
api.centreOn = centreOn
api.centreAt = (c: [number, number, number]) => { centre = [c[0], c[1], c[2]] }
canvas.addEventListener('dblclick', e => centreOn(e.clientX, e.clientY))

let down = false, panning: { x: number; y: number; c: [number, number, number] } | null = null
let lastCell = ''
canvas.addEventListener('contextmenu', e => e.preventDefault())
canvas.addEventListener('pointerdown', e => {
  canvas.setPointerCapture(e.pointerId)
  if (e.button === 2 || e.button === 1) { panning = { x: e.clientX, y: e.clientY, c: [...centre] }; return }
  down = true
  lastCell = ''
  useTool(e, true)
})
canvas.addEventListener('pointermove', e => {
  if (panning) {
    const r = canvas.getBoundingClientRect()
    const k = canvas.width / r.width / scaleOf()
    pan(-(e.clientX - panning.x) * k, -(e.clientY - panning.y) * k, panning.c)
    return
  }
  if (!down) return
  const a = aim(e)
  const key = a ? a.cell.join(',') : ''
  if (key === lastCell) return
  lastCell = key
  if (tool === 'place' || tool === 'erase' || tool === 'ignite' || tool === 'water') useTool(e, false)
})
const release = () => { if (down && (tool === 'ignite' || tool === 'water')) send({ type: 'hold', at: null, joules: 0, waterUm: 0, brush: 0 }); down = false; panning = null }
canvas.addEventListener('pointerup', release)
canvas.addEventListener('pointercancel', release)

/** Move the camera by (du, dv) native pixels on screen, from `from`. */
function pan(du: number, dv: number, from: [number, number, number]) {
  // Screen (u, v) = (2(x − y), x + y) in the turned view: solve, then turn
  // the step back into the world's axes.
  let dx = (du / 2 + dv) / 2, dy = (dv - du / 2) / 2
  for (let k = 0; k < turns; k++) [dx, dy] = [dy, -dx]
  if (!size) return
  centre = [Math.max(0, Math.min(size[0] - 1, from[0] + dx)), Math.max(0, Math.min(size[1] - 1, from[1] + dy)), from[2]]
}

canvas.addEventListener('wheel', e => { e.preventDefault(); setZoom(zoom + (e.deltaY < 0 ? 1 : -1)) }, { passive: false })

// ---- time and camera controls -------------------------------------------------
const setPaused = (p: boolean) => { paused = p; $('pause').classList.toggle('on', p); $('pause').textContent = p ? 'run' : 'pause'; soundNode?.port.postMessage({ type: 'paused', paused }); send({ type: 'run', paused, speed }) }
$('pause').onclick = () => setPaused(!paused)
$('step').onclick = () => { if (!paused) setPaused(true); send({ type: 'step' }) }
$('skipSeason').onclick = () => send({ type: 'grow', days: 91 })
$('skipYear').onclick = () => send({ type: 'grow', days: 365 })
$('dies').onclick = () => send({ type: 'die' })
$<HTMLSelectElement>('speed').value = String(speed)
$<HTMLSelectElement>('speed').onchange = e => { speed = +(e.target as HTMLSelectElement).value; tickPeriod = periodFor(speed); realRate = 0; rateAt = 0; send({ type: 'run', paused, speed }) }
tickPeriod = periodFor(speed)
$('turnL').onclick = () => { turns = (turns + 3) % 4 }
$('turnR').onclick = () => { turns = (turns + 1) % 4 }
$('zoomIn').onclick = () => setZoom(zoom + 1)
$('sound').onclick = () => { void toggleSound() }
$('volume').oninput = setVolume
api.toggleSound = () => toggleSound()
$('zoomOut').onclick = () => setZoom(zoom - 1)
$('tint').onclick = () => { tint = !tint; screen?.set_tint(tint); $('tint').classList.toggle('on', tint) }
window.addEventListener('keydown', e => {
  if ((e.target as HTMLElement).tagName === 'INPUT' || (e.target as HTMLElement).tagName === 'TEXTAREA') return
  const step = 32 / scaleOf() * multOf()
  switch (e.key) {
    case ' ': e.preventDefault(); setPaused(!paused); break
    case '.': $('step').click(); break
    case 'q': case 'Q': turns = (turns + 3) % 4; break
    case 'e': case 'E': turns = (turns + 1) % 4; break
    case '+': case '=': setZoom(zoom + 1); break
    case '-': setZoom(zoom - 1); break
    case 'l': case 'L': $('tint').click(); break
    case 'r': case 'R': centre = [centre[0], centre[1], centre[2] + 2]; break
    case 'f': case 'F': centre = [centre[0], centre[1], Math.max(0, centre[2] - 2)]; break
    case 'w': case 'ArrowUp': pan(0, -step, centre); break
    case 's': case 'ArrowDown': pan(0, step, centre); break
    case 'a': case 'ArrowLeft': pan(-step, 0, centre); break
    case 'd': case 'ArrowRight': pan(step, 0, centre); break
  }
})

// ---- benchmark --------------------------------------------------------------
$('bench').onclick = () => {
  $('benchStatus').textContent = 'running… (the world pauses meanwhile)'
  send({ type: 'bench', options: { threads: +$<HTMLInputElement>('threads').value, quick: params.get('quick') === '1' } })
}
$('copy').onclick = async () => {
  const t = $<HTMLTextAreaElement>('benchOut')
  try { await navigator.clipboard.writeText(t.value) } catch { t.select(); document.execCommand('copy') }
  $('benchStatus').textContent = 'copied'
}

// ---- go ---------------------------------------------------------------------
async function main() {
  // On the very first visit coi-serviceworker.js registers itself and then
  // reloads the page to make it cross-origin isolated (for threads); if its
  // worker takes over a page that isn't, coi-again.js does. Starting before
  // that only gets cut off (WebKit reports it as an error), so wait for the
  // reload: a moment for one that may come, longer once it is on its way.
  // Carry on if none comes (service workers blocked, e.g. some private windows).
  const coming = () => (window as { coiReloading?: boolean }).coiReloading === true
  if (!crossOriginIsolated && 'serviceWorker' in navigator && (coming() || !navigator.serviceWorker.controller)) {
    overlay.textContent = 'reloading once to turn on threads…'
    for (const t0 = performance.now(); performance.now() - t0 < (coming() ? 40_000 : 4_000);) await new Promise(r => setTimeout(r, 100))
  }
  if (params.get('scene')) $<HTMLSelectElement>('scene').value = params.get('scene')!
  useDefaultSize()
  if (params.get('metres')) {
    const sel = $<HTMLSelectElement>('metres'), m = params.get('metres')!
    if (![...sel.options].some(o => o.value === m)) sel.add(new Option(`${m} m`, m))
    sel.value = m
  }
  if (params.get('size')) {
    const [x, y, z] = params.get('size')!.split(',')
    $<HTMLInputElement>('sx').value = x; $<HTMLInputElement>('sy').value = y; $<HTMLInputElement>('sz').value = z
    $<HTMLSelectElement>('preset').value = 'custom'
  }
  showEstimate()
  startWorker()
  try { await openScreen() } catch (e) { fail(`no screen: ${e}`) }
  requestAnimationFrame(frame)
  if (params.get('bench') === '1') $('bench').click()
  else if (params.get('autostart') === '1') start()
  showOverlay()
}
main()

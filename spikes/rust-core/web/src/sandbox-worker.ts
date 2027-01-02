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

import { buildId, load, type FvModule } from './fv'
import { runBench, type BenchOptions } from './bench'

type Sandbox = InstanceType<FvModule['Sandbox']>

export type ToWorker =
  | { type: 'start'; scene: string; size: [number, number, number]; seed: number; threads: number }
  | { type: 'run'; paused: boolean; speed: number }
  // Living things (WO24 bodies, WO26 animals, WO25 plants): only once the
  // Sandbox has the function (see `livingCaps`).
  | { type: 'living'; what: 'body' | 'animal' | 'plant'; at: [number, number, number]; kind: string }
  // Send the person placed last walking (WO24's Sandbox::walk_to).
  | { type: 'walk'; at: [number, number, number]; run: boolean }
  // The person placed last dies and lies to rot (Sandbox::body_dies).
  | { type: 'die' }
  | { type: 'grow'; days: number }
  | { type: 'step' }
  // Save the world (Sandbox::save), or start from a save: a peer's (joining
  // late, Sandbox::load), or with `local`, a file the player chose themselves
  // (Sandbox::load_local, which also opens saves from before checkpoints held
  // their length; a peer's of those are refused).
  | { type: 'save' }
  | { type: 'load'; bytes: ArrayBuffer; threads: number; local?: boolean }
  | { type: 'put'; box: [number, number, number, number, number, number]; kind: 'solid' | 'air' | 'water'; substance: number; bonded: boolean; um: number; tempC: number }
  | { type: 'hold'; at: [number, number, number] | null; joules: number; waterUm: number; brush: number }
  | { type: 'bench'; options: BenchOptions }
  | { type: 'focus'; x: number; y: number }
  // Sound (an early test): turn the sound events on or off (off: the page as it always was).
  | { type: 'sound'; on: boolean }
  // The line to the page's AudioWorklet: packets go straight down it, so a page
  // that is slow to draw holds no sound up.
  | { type: 'sound-line'; port: MessagePort }
  | { type: 'detail'; cells: number }
  | { type: 'screen'; at: [number, number, number]; turns: number; size: [number, number] }

export type FromWorker =
  | { type: 'ready'; build: 'st' | 'mt'; threads: number; substances: string; hardwareConcurrency: number; why: string }
  | { type: 'world'; size: [number, number, number]; ground: number; living: LivingCaps }
  | { type: 'tick'; view: ArrayBuffer; living: ArrayBuffer; stats: string; msPerTick: number; ticks: number; behind: boolean; memoryMB: number }
  | { type: 'bench-progress'; line: string }
  // A save's bytes, or why it can't be saved now (try again after a tick).
  | { type: 'saved'; bytes: ArrayBuffer | null; error: string }
  // How far a skip ahead has got (days of `of`), for the page's buttons.
  | { type: 'skip-progress'; days: number; of: number }
  | { type: 'bench-done'; text: string; json: unknown }
  | { type: 'error'; message: string }
  // Something the player asked for that can't be, in words for them.
  | { type: 'refused'; message: string }

const TICK_MS = 50
let fv: FvModule
let build: 'st' | 'mt' = 'st'
let threads = 1
let sim: Sandbox | null = null
let paused = false
let speed = 1
/** The longest a fast-speed batch runs before its view goes to the page (ms). */
const FAST_BATCH_MS = 200
/** The least real time a fast batch covers (ms): about two frames. */
const FAST_MIN_MS = 33
/** At fast speeds, the view's fill-in time after each batch (ms). */
const FILL_SHARE_MS = 30
/** How often the costly stats are worked out while running (ms). */
const BOOKS_MS = 400
let booksAt = -Infinity
/** Something changed the world since the books were last worked out. */
let booksDirty = true
let stepOnce = false
// How this worker got its ticks (in the stats, so a test that sees a page
// a tick ahead can tell whether it was sent a step too many or ran free).
const counts = { steps: 0, stepped: 0, ran: 0, grown: 0 }
let hold: { at: [number, number, number]; joules: number; waterUm: number; brush: number } | null = null
/** A torch tap lasts at least this many ticks (0.3 s), however quick the
 * click: a flame lights grass only once its heat has boiled off the water at
 * the surface, which takes 2 to 4 ticks of the torch on dry grass (bug 94). */
const MIN_TORCH_TICKS = 6
/** Ticks the hold has run since the button went down; and whether it was let go early. */
let holdTicks = 0
let letGo = false
let soundOn = false
/** Where the ears are: 1.6 m over the ground the camera looks at. */
let ears: [number, number, number] | null = null
/** How many native pixels across the screen shows: zoomed in, the ears are nearer. */
let across = 0
const EARS_UP = 16
/** Straight to the AudioWorklet (sound-worklet.js, `hear`). */
let soundLine: MessagePort | null = null
/** When the last sound was sent (or the world set going), ms. */
let soundAt = 0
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

/** Sound on the sim when the page asked for it (a build without `sound` has none). */
function applySound() {
  const rec = sim as unknown as Record<string, unknown> | null
  if (rec && typeof rec.sound_on === 'function') (rec.sound_on as (on: boolean) => void).call(sim, soundOn)
  listenHere()
}

function listenHere() {
  const rec = sim as unknown as Record<string, unknown> | null
  if (!soundOn || !ears || !rec) return
  if (typeof rec.sound_view === 'function') (rec.sound_view as (x: number, y: number, z: number, width: number) => void).call(sim, ...ears, across)
  else if (typeof rec.sound_listener === 'function') (rec.sound_listener as (x: number, y: number, z: number) => void).call(sim, ...ears)
}

/** Its worker is busy with something else, or done with it: the world stands still. */
function setBusy(on: boolean) {
  busy = on
  soundLine?.postMessage({ type: 'busy', busy: on })
  soundAt = performance.now()
}

/** The sound the last `ticks` made, as soon as they are done, with how long they took. */
function sendSound(ticks: number) {
  if (!soundOn || !sim || ticks === 0) return
  const now = performance.now(), ms = now - soundAt
  soundAt = now
  const rec = sim as unknown as Record<string, unknown>
  if (typeof rec.sound_take !== 'function') return
  const b = (rec.sound_take as () => Uint8Array).call(sim)
  if (b.length === 0 || !soundLine) return
  const buf = b.buffer.slice(b.byteOffset, b.byteOffset + b.byteLength) as ArrayBuffer
  soundLine.postMessage({ type: 'packets', buf, ticks, ms, speed }, [buf])
}

function send(ticks: number, ms: number, behind: boolean) {
  if (!sim) return
  const view = sim.view()
  const buf = view.buffer.slice(view.byteOffset, view.byteOffset + view.byteLength) as ArrayBuffer
  // Bodies, animals and colonies, beside the cells (a few dozen bytes when there are none).
  const lv = sim.living()
  const living = lv.buffer.slice(lv.byteOffset, lv.byteOffset + lv.byteLength) as ArrayBuffer
  // The world's hash, the books' gaps and the first impossible store cost
  // ~100 ms on a burning valley: work them out at most every BOOKS_MS while
  // running (always when paused or stepping); stats.books_tick says when.
  const now = performance.now()
  // Worked out again after anything changed the world between ticks (an
  // edit, a step, a skip, a new world), and at most every BOOKS_MS while
  // running; while paused the last ones stay exact.
  const full = booksDirty || !paused && ticks > 0 && now - booksAt >= BOOKS_MS
  if (full) { booksAt = now; booksDirty = false }
  const stats = JSON.stringify({ ...JSON.parse(sim.stats_every(full)), worker: { ...counts, paused, speed } })
  post({ type: 'tick', view: buf, living, stats, msPerTick: ms, ticks, behind, memoryMB: fv ? fv.memory_bytes() / 1e6 : 0 }, [buf, living])
}

function applyHold() {
  if (!sim || !hold) return
  const [x, y, z] = hold.at
  const b = hold.brush ?? 0
  if (hold.joules > 0) for (let j = -b; j <= b; j++) for (let i = -b; i <= b; i++) sim.heat(x + i, y + j, z, hold.joules)
  if (hold.waterUm > 0) sim.put_box(x - b, y - b, z, x + b, y + b, z, 'water', 0, false, hold.waterUm, 15)
  holdTicks++
  if (letGo && holdTicks >= MIN_TORCH_TICKS) { hold = null; letGo = false }
}

/** Which living things this build of the sim can place or grow, and their
 * kinds (WO24/25/26 add these to the Sandbox behind their switches; until
 * then the page hides the tools). */
export type LivingCaps = { body: boolean; walk: boolean; die: boolean; animal: boolean; plant: boolean; grow: boolean; kinds: string }
function livingCaps(s: Sandbox): LivingCaps {
  const has = (k: string) => typeof (s as unknown as Record<string, unknown>)[k] === 'function'
  const kinds = has('living_kinds') ? String((s as unknown as { living_kinds(): string }).living_kinds()) : '{}'
  return { body: has('place_body'), walk: has('walk_to'), die: has('body_dies'), animal: has('place_animal'), plant: has('plant'), grow: has('grow_days') || has('step_ecology') || has('advance_rot'), kinds }
}

/** Run whatever ticks are due, then come back. */
function loop() {
  if (!sim || busy) { setTimeout(loop, 10); return }
  const now = performance.now()
  const period = speed === 0 ? 0 : TICK_MS / speed
  if (stepOnce) {
    stepOnce = false
    booksDirty = true
    applyHold()
    // (One tick by hand: played as at the world's own speed.)
    soundAt = performance.now() - TICK_MS
    const ms = sim.step(1)
    sendSound(1)
    counts.stepped++
    send(1, ms, false)
  } else if (!paused && now >= due) {
    // Catch up at most a few ticks per batch; if still behind, let the
    // clock slip (the world runs slower than real time, and says so).
    // Fast speeds (over 4×, and "max", sent as 0) run as many ticks as are
    // due, for up to FAST_BATCH_MS, and send one view for the batch: the
    // page then draws a time-lapse instead of every tick.
    const fast = speed === 0 || speed > 4
    // A fast batch holds at least a frame's worth of the world's time
    // (FAST_MIN_MS of it), so a sim that keeps up sends a view a frame,
    // not one a tick.
    const wanted = fast ? (speed === 0 ? Infinity : Math.max(1 + Math.floor((now - due) / period), Math.ceil(FAST_MIN_MS / period))) : Math.min(4, 1 + Math.floor((now - due) / period))
    let ms = 0, n = 0
    const t0 = performance.now()
    while (n < wanted) {
      applyHold(); ms += sim.step(1); n++; counts.ran++
      if (!fast) sendSound(1)
      if (fast && performance.now() - t0 > FAST_BATCH_MS) break
    }
    if (fast) sendSound(n)
    // Behind: more than 4 ticks late (a fast batch: more than a batch late).
    const late = performance.now() - due
    const behind = speed !== 0 && (fast ? late - n * period > FAST_BATCH_MS : late > 4 * period)
    due = speed === 0 || behind ? performance.now() + period : due + n * period
    send(n, ms / n, behind)
  }
  let wait = paused ? 20 : Math.max(0, due - performance.now())
  // Spare time before the next tick fills in the valley's view (nearest
  // the camera first); then the new blocks go to the page.
  // At fast speeds there is no spare time, so each batch gives the view a
  // share of its own (FILL_SHARE_MS).
  const fastNow = !paused && (speed === 0 || speed > 4)
  // (Also while a sweep traces the far land's shadows toward the sun again.)
  if (sim && (wait > 6 || fastNow) && (sim.unsummarised() > 0 || sim.shadows_left() > 0)) {
    sim.fill(fastNow ? FILL_SHARE_MS : Math.min(wait - 3, 30))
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
        ears = null // the page says where the camera is in the new world
        const [x, y, z] = data.size
        // The generated valley: size[0] is its width in metres.
        sim = data.scene === 'generated' ? fv.Sandbox.generated(x, data.seed) : new fv.Sandbox(data.scene, x, y, z, data.seed)
        sim.set_build(buildId(fv)) // saved with it, for information only
        soundLine?.postMessage({ type: 'reset' })
        const size = Array.from(sim.size()) as [number, number, number]
        post({ type: 'world', size, ground: sim.ground(size[0] >> 1, size[1] >> 1), living: livingCaps(sim) })
        applySound()
        due = soundAt = performance.now()
        booksDirty = true
        send(0, 0, false)
        break
      }
      case 'save': {
        if (!sim) { post({ type: 'saved', bytes: null, error: 'no world' }); break }
        try {
          const b = sim.save()
          const bytes = b.buffer.slice(b.byteOffset, b.byteOffset + b.byteLength) as ArrayBuffer
          post({ type: 'saved', bytes, error: '' }, [bytes])
        } catch (e) { post({ type: 'saved', bytes: null, error: String(e) }) }
        break
      }
      case 'load': {
        // A loaded world (a peer joining late) waits, paused, until it is told
        // to run: the tick loop runs on a timer and could otherwise take a
        // tick of its own between this and the page's next message.
        const was = paused
        paused = true
        if (!fv) await init(data.threads)
        // Read whole before the world it replaces goes: a save refused (it
        // says why) leaves that world as it was.
        let loaded: Sandbox
        try {
          loaded = data.local === true ? fv.Sandbox.load_local(new Uint8Array(data.bytes)) : fv.Sandbox.load(new Uint8Array(data.bytes))
        } catch (e) { paused = was; throw e }
        sim?.free()
        ears = null // the page says where the camera is in the new world
        sim = loaded
        loaded.set_build(buildId(fv)) // saved again as this build's
        soundLine?.postMessage({ type: 'reset' })
        const size = Array.from(loaded.size()) as [number, number, number]
        post({ type: 'world', size, ground: loaded.ground(size[0] >> 1, size[1] >> 1), living: livingCaps(loaded) })
        applySound()
        due = soundAt = performance.now()
        booksDirty = true
        send(0, 0, false)
        break
      }
      // Pausing or resuming sends the books worked out afresh at once.
      case 'run': if (paused) soundAt = performance.now(); paused = data.paused; speed = data.speed; due = performance.now(); booksDirty = true; send(0, 0, false); break
      case 'step': stepOnce = true; counts.steps++; break
      case 'focus': sim?.set_focus(data.x, data.y); break
      case 'detail': sim?.set_detail(data.cells); break
      case 'screen': {
        sim?.set_screen(data.at[0], data.at[1], data.at[2], data.turns, data.size[0], data.size[1])
        ears = [data.at[0], data.at[1], data.at[2] + EARS_UP]
        across = data.size[0]
        listenHere()
        break
      }
      case 'sound': soundOn = data.on; soundAt = performance.now(); applySound(); break
      case 'sound-line': soundLine = data.port; break
      case 'put': {
        if (!sim) break
        const [x0, y0, z0, x1, y1, z1] = data.box
        sim.put_box(x0, y0, z0, x1, y1, z1, data.kind, data.substance, data.bonded, data.um, data.tempC)
        booksDirty = true
        break
      }
      case 'living': {
        const f = sim && (sim as unknown as Record<string, unknown>)[{ body: 'place_body', animal: 'place_animal', plant: 'plant' }[data.what]]
        if (typeof f === 'function') {
          const id = f.call(sim, data.at[0], data.at[1], data.at[2], data.kind)
          booksDirty = true
          const why = (sim as unknown as Record<string, unknown>).why_no_animal
          if (data.what === 'animal' && id === 0 && typeof why === 'function') post({ type: 'refused', message: why.call(sim, data.at[0], data.at[1]) })
        }
        break
      }
      case 'walk': {
        const f = sim && (sim as unknown as Record<string, unknown>).walk_to
        if (typeof f === 'function') f.call(sim, data.at[0], data.at[1], data.run)
        break
      }
      case 'die': {
        const f = sim && (sim as unknown as Record<string, unknown>).body_dies
        if (typeof f === 'function' && f.call(sim)) { booksDirty = true; send(0, 0, false) }
        break
      }
      case 'grow': {
        // Days on the slow clocks, the cell physics held: soil and litter
        // (WO22's Sandbox::advance_rot, in seconds), plants (WO25's
        // grow_days) and animal populations (WO26's step_ecology), whichever
        // this build has, in that order; then a fresh view.
        if (!sim) break
        const rec = sim as unknown as Record<string, unknown>
        // Rot goes a week at a time, so the page can show how far it has
        // got (a season in a big valley takes a while); WO22: whole weeks
        // give the same steps as one long skip.
        const steps: [string, number][] = [['advance_rot', data.days * 86_400], ['grow_days', data.days], ['step_ecology', data.days]]
        const due = steps.filter(([k]) => typeof rec[k] === 'function')
        if (due.length) {
          counts.grown++
          setBusy(true)
          try {
            for (const [k, v] of due) {
              const f = rec[k] as (n: number) => unknown
              if (k !== 'advance_rot') { f.call(sim, v); continue }
              // Past ~50 000 tracked cells (after a big fire) each call's own
              // cost dominates: 30 days a call then (WO22).
              const cells = () => typeof rec.rot_cells === 'function' ? (rec.rot_cells as () => number).call(sim) : 0
              for (let d = 0; d < data.days;) {
                post({ type: 'skip-progress', days: d, of: data.days })
                const step = Math.min(cells() > 50_000 ? 30 : 7, data.days - d)
                if (!f.call(sim, step * 86_400)) break
                d += step
              }
            }
          } finally { setBusy(false) }
          post({ type: 'skip-progress', days: data.days, of: data.days })
          booksDirty = true; send(0, 0, false)
        }
        break
      }
      case 'hold':
        if (data.at) {
          if (!hold || letGo) holdTicks = 0
          hold = { at: data.at, joules: data.joules, waterUm: data.waterUm, brush: data.brush ?? 0 }
          letGo = false
        } else if (hold && hold.joules > 0 && holdTicks < MIN_TORCH_TICKS) letGo = true
        else { hold = null; letGo = false }
        break
      case 'bench': {
        if (!fv) await init(data.options.threads)
        setBusy(true)
        try {
          const r = await runBench(fv, build, threads, data.options, line => post({ type: 'bench-progress', line }))
          post({ type: 'bench-done', text: r.text, json: r.json })
        } finally { setBusy(false); due = performance.now() }
        break
      }
    }
  } catch (e) {
    post({ type: 'error', message: String(e) + (e instanceof Error && e.stack ? `\n${e.stack}` : '') })
  }
}

loop()

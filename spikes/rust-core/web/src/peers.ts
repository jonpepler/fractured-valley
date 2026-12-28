// Two peers splitting each tick's work, in two real pages.
//
//   peers.html?role=host&room=r&joinAt=10&ticks=40[&corrupt=30][&net=trystero][&wasm=mt]
//   peers.html?role=join&room=r[&wasm=mt]
//
// The host starts the world alone and runs it to tick `joinAt` (or on until
// nothing is falling, since rigid bodies are not in checkpoints yet), then waits.
// The joiner says hello; the host sends a checkpoint (the whole state as
// bytes) and the joiner carries on from it. From then on, every tick:
//
//   1. both run the tick up to the diffusion phase (`begin_tick`);
//   2. each computes its own half of the bricks (host: even, joiner: odd) and
//      sends the result as bytes;
//   3. each re-computes a seeded quarter of the other's bricks to check them
//      (a wrong brick is replaced by its own result and reported);
//   4. both finish the tick from all the bricks and swap state hashes.
//
// With `corrupt=T` the host sends one wrong value at tick T (in a brick the
// joiner will check). A wrong brick caught, or a peer's hash unlike ours, is
// shown on the page at once. The page publishes what happened on
// `window.result`.
//
// Both say which build of the game they are (`build` in hello and welcome:
// `fv.ts` `buildId`, the hash of the WebAssembly they run). Two builds may
// not agree on results, so pages on different builds refuse each other: the
// host answers such a hello with `refuse`, and the joiner refuses such a
// welcome (and tells the host), each showing why. The single-threaded and
// threaded builds of one version are the same version (`version.json`), so
// they join each other.
//
// `wasm=mt` runs the threaded build's WebAssembly (default `st`, the
// single-threaded one), with its pool off: it runs on the page itself, where
// a thread may not wait for others. It needs shared memory, so the page is
// made cross-origin isolated first (coi-serviceworker.js, only when asked).

import { BroadcastTransport, type Msg, type Transport, TrysteroTransport } from './net'
import { buildId, type Engine, isBuildId, load, scenario } from './fv'

declare global { interface Window { result?: unknown; error?: string; fvStatus?: string } }

type M =
  | { t: 'hello'; from: string; build?: string }
  | { t: 'welcome'; from: string; to: string; build?: string; tick: number; hash: string; bytes: Uint8Array }
  | { t: 'refuse'; from: string; to: string; why: 'build' }
  | { t: 'part'; from: string; tick: number; bytes: Uint8Array }
  | { t: 'hash'; from: string; tick: number; hash: string }
  | { t: 'bye'; from: string }

const q = new URLSearchParams(location.search)
const role = q.get('role') === 'join' ? 'join' : 'host'
const room = q.get('room') ?? 'fv-wasm'
const joinAt = Number(q.get('joinAt') ?? 10)
const ticks = Number(q.get('ticks') ?? 40)
const corrupt = q.has('corrupt') ? Number(q.get('corrupt')) : undefined
// For tests only: `fakeBuild=<string>` stands in for this page's build id
// (to try pages on different builds without building twice), and
// `fakeBuild=none` sends no id at all. Never used by a player's page.
const fakeBuild = q.get('fakeBuild')
const wasm = q.get('wasm') === 'mt' ? 'mt' : 'st'
const out = document.getElementById('out')!
const warn = document.getElementById('warn')!
const say = (s: string) => { window.fvStatus = s; out.textContent = s }
/** Something the player must see, at once and until the page is closed. */
const shown: string[] = []
const alarm = (s: string) => { shown.push(s); warn.hidden = false; warn.textContent = shown.join('\n') }

const REFUSED = "You're on different versions of the game. Reload both pages."
class Refused extends Error { constructor() { super(REFUSED) } }

const net: Transport<M & Msg> = q.get('net') === 'trystero' ? new TrysteroTransport(room) : new BroadcastTransport(room)

// A mailbox: messages arrive whenever, the protocol waits for specific ones.
const inbox: M[] = []
let wake: (() => void) | undefined
net.onMessage(m => { inbox.push(m); wake?.() })
/** A peer refused us (whatever we were waiting for). */
const refusedUs = () => inbox.some(m => m.t === 'refuse' && m.to === net.self)
async function receive<T extends M>(want: (m: M) => m is T, timeoutMs = 30_000): Promise<T> {
  const deadline = performance.now() + timeoutMs
  for (;;) {
    if (refusedUs()) throw new Refused()
    const i = inbox.findIndex(want)
    if (i >= 0) return inbox.splice(i, 1)[0] as T
    if (performance.now() > deadline) throw new Error(`timed out waiting (${role})`)
    await new Promise<void>(r => { wake = r; setTimeout(r, 100) })
  }
}

/** For `wasm=mt`: until the page is cross-origin isolated (coi-serviceworker.js
 * and coi-again.js load it again until it is), wait; if it never is, say so. */
async function isolated() {
  if (wasm !== 'mt' || crossOriginIsolated) return
  say('not cross-origin isolated yet: waiting for the service worker to reload the page…')
  await new Promise(r => setTimeout(r, 15_000))
  throw new Error(`wasm=mt: not cross-origin isolated; service worker ${navigator.serviceWorker?.controller ? 'in control' : 'not in control'}`)
}

async function main() {
  await isolated()
  const fv = await load(wasm)
  if (fv.threaded() !== (wasm === 'mt')) throw new Error(`pkg-${wasm} is not the ${wasm === 'mt' ? 'threaded' : 'single-threaded'} build`)
  if (wasm === 'mt') fv.set_threads(1)
  const ours = fakeBuild === null ? buildId(fv) : fakeBuild === 'none' ? undefined : fakeBuild
  // A peer's id is theirs to send: the same build only if it is well-formed
  // and equal to ours (missing or malformed: another build). Never shown.
  const sameBuild = (theirs: unknown) => isBuildId(theirs) && ours !== undefined && theirs === ours
  const refuse = (to: string): never => { net.send({ t: 'refuse', from: net.self, to, why: 'build' }); throw new Refused() }
  const build = `${isBuildId(ours) ? `build ${ours.slice(0, 8)}` : 'no build id'}, ${wasm}`
  let e: Engine
  let other: string
  const hashes: { tick: number; hash: string }[] = []
  let joinHashMatched: boolean | undefined
  const t0 = performance.now()

  if (role === 'host') {
    e = scenario(fv)
    // Run alone to `joinAt`, and on until nothing is falling (rigid bodies
    // are not in checkpoints yet).
    while (e.tick() < joinAt || !e.can_checkpoint()) { e.step(); hashes.push({ tick: e.tick() - 1, hash: e.hash() }) }
    say(`waiting for a peer at tick ${e.tick()} (${build})`)
    const hello = await receive((m): m is Extract<M, { t: 'hello' }> => m.t === 'hello', 60_000)
    other = hello.from
    if (!sameBuild(hello.build)) refuse(other)
    const bytes = e.export()
    net.send({ t: 'welcome', from: net.self, to: other, build: ours, tick: e.tick(), hash: e.hash(), bytes })
  } else {
    // Keep saying hello until the host answers (it may not be listening yet).
    say(`looking for a host (${build})`)
    const hi = setInterval(() => net.send({ t: 'hello', from: net.self, build: ours }), 200)
    net.send({ t: 'hello', from: net.self, build: ours })
    const w = await receive((m): m is Extract<M, { t: 'welcome' }> => m.t === 'welcome' && m.to === net.self, 60_000).finally(() => clearInterval(hi))
    other = w.from
    if (!sameBuild(w.build)) refuse(other)
    e = fv.Engine.import(w.bytes)
    joinHashMatched = e.hash() === w.hash && e.tick() === w.tick
  }

  const me = role === 'host' ? 0 : 1
  const firstSplitTick = e.tick()
  const n = e.brick_count()
  const mine = Uint32Array.from({ length: n }, (_, b) => b).filter(b => b % 2 === me)
  const caught: { tick: number; bricks: number[] }[] = []
  const peerHashMismatches: number[] = []
  let checked = 0, bytesSent = 0, bricksSent = 0
  const tSplit = performance.now()

  while (e.tick() < ticks) {
    const tick = e.tick()
    say(`split tick ${tick}`)
    e.begin_tick()
    const ours = e.diffuse_part(mine)
    const send = role === 'host' && tick === corrupt ? e.corrupt_for_test(ours) : ours
    net.send({ t: 'part', from: net.self, tick, bytes: send })
    bytesSent += send.length
    bricksSent += mine.length
    e.add_part(ours)
    const theirs = await receive((m): m is Extract<M, { t: 'part' }> => m.t === 'part' && m.from === other && m.tick === tick)
    checked += e.checked_in(theirs.bytes)
    const bad = e.check_and_add_part(theirs.bytes)
    if (bad.length) { caught.push({ tick, bricks: [...bad] }); alarm(`The other player sent a wrong result at tick ${tick}. This page put it right.`) }
    e.finish_tick()
    const hash = e.hash()
    hashes.push({ tick, hash })
    net.send({ t: 'hash', from: net.self, tick, hash })
    const h = await receive((m): m is Extract<M, { t: 'hash' }> => m.t === 'hash' && m.from === other && m.tick === tick)
    if (h.hash !== hash) { peerHashMismatches.push(tick); alarm(`Out of step with the other player at tick ${tick}.`) }
  }

  const splitTicks = ticks - firstSplitTick
  window.result = {
    role, firstSplitTick, hashes, caught, checked, bricksSent, bytesSent, peerHashMismatches, joinHashMatched, shown,
    energyGap: e.energy_gap(), massGap: e.mass_gap(),
    msPerSplitTick: (performance.now() - tSplit) / Math.max(1, splitTicks), totalMs: performance.now() - t0,
    transport: net.kind, wasm, threaded: fv.threaded(), build: ours,
  }
  say(`done: ${splitTicks} split ticks, final hash ${hashes.at(-1)?.hash}, caught ${JSON.stringify(caught)}`)
}

main().catch(err => {
  if (err instanceof Refused) {
    alarm(REFUSED)
    say(REFUSED)
    window.result = { role, refused: 'build', shown }
    return
  }
  window.error = String(err); say(`error: ${err}`)
})

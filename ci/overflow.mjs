// Runs one part of the Rust tests in release with integer overflow checks on,
// and fails on an overflow that isn't filed.
//
//   node ci/overflow.mjs <part>        (`node ci/overflow.mjs` lists the parts)
//
// CI's other jobs build in release, where a sum that doesn't fit wraps round
// without a word; the books could balance on a wrong number. Wrapping that is
// meant (hashes, random numbers) is written `wrapping_*`, so it never shows here.
//
// Only overflows count: a test that fails otherwise is another job's to report.
// Each is known by its file and what it was doing ("subtract", "multiply"), not
// its line, which moves. Filed ones are in ci/overflow-gaps.tsv, each with an
// owner; one that no longer shows is flagged, so its line goes with the fix.
import { spawnSync } from 'node:child_process'
import { appendFileSync, closeSync, openSync, readFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'

/**
 * What each part runs, `folder: arguments` (spikes/rust-core without a folder).
 * Together: every crate, with the features its own job uses.
 */
const PARTS = {
  small: [
    '-p fv-weather -p fv-weather-hourly -p fv-wounds -p fvm -p phys -p fv-rot -p fv-rot-rates -p fv-sound -p fv-sandbox',
    '-p fvm --features soft',
  ],
  plants: ['-p fv-plants -- --skip slow::'],
  body: ['-p fv-body -- --skip a_person_walks_and_dies_the_same_with_the_state_kept_on_the_gpu'],
  wasm: [
    '-p fv-wasm',
    '-p fv-wasm --features bodies,rot,plants,sound --lib --test bodies --test rot --test plants --test sandbox --test save --test valley --test split --test rot_valley',
    '-p fv-wasm --features bodies,rot,plants --test damage',
  ],
  core: ['-p fv-core --lib --bins --tests'],
  soak: ['-p fv-soak --lib --test harness --test repros -- --test-threads=2'],
  render: ['-p fv-render -p fv-draw --lib --tests'],
  gpu: ['-p fv-gpu --lib --tests -- --test-threads=2'],
  minds: ['spikes/mind-lab: --lib --tests'],
  'small-minds': ['thought-graph', 'mind-compaction', 'spread-kernels', 'brains-appetite', 'brains-talk', 'mind-lab/gpu', 'spread-kernels/gpu'].map(d => `spikes/${d}:`),
  wildlife: ['spikes/wildlife: --lib --tests', 'spikes/life-soak:'],
  others: [
    ...['drainage', 'water', 'world-scale', 'single-model', 'units-rs', 'matter-rs'].map(d => `spikes/${d}:`),
    'spikes/rust-core/fv-figure-lab:', 'spikes/rust-core/fv-showcase:',
  ],
}
const ENGINE = 'spikes/rust-core'

/** How much of a log to show when nothing in it ran, characters. */
const LAST_WORDS = 4_000

const part = process.argv[2]
if (!PARTS[part]) { console.error(`which part? one of: ${Object.keys(PARTS).join(' ')}`); process.exit(2) }
const say = text => {
  console.log(text)
  if (process.env.GITHUB_STEP_SUMMARY) appendFileSync(process.env.GITHUB_STEP_SUMMARY, `${text}\n`)
}

const found = new Map() // "file<tab>operation" -> { where: Set of lines, n }
let broken = false
for (const [i, line] of PARTS[part].entries()) {
  const [, folder = ENGINE, rest] = /^(?:(spikes\/\S+):)?\s*(.*)$/.exec(line)
  const [cargo, tests = ''] = rest.split(' -- ')
  // --nocapture: a panic a test catches must show too.
  const args = ['test', '--release', '--no-fail-fast', ...cargo.split(' ').filter(Boolean), '--', '--nocapture', ...tests.split(' ').filter(Boolean)]
  console.log(`${folder}: cargo ${args.join(' ')}`)
  const log = join(tmpdir(), `overflow-${part}-${i}.log`)
  const fd = openSync(log, 'w')
  const run = spawnSync('cargo', args, { cwd: folder, stdio: ['ignore', fd, fd], env: { ...process.env, CARGO_PROFILE_RELEASE_OVERFLOW_CHECKS: 'true' } })
  closeSync(fd)
  const out = readFileSync(log, 'utf8')
  const results = [...out.matchAll(/^test result: \w+\. (\d+) passed; (\d+) failed/gm)]
  const sum = k => results.reduce((a, r) => a + Number(r[k]), 0)
  say(`${folder} ${cargo}: ${sum(1)} passed, ${sum(2)} failed (for any reason) in ${results.length} test files.`)
  // By name, from the list at the end of each test file's run.
  const names = new Set([...out.matchAll(/^failures:\n((?: {4}\S.*\n)+)/gm)].flatMap(m => m[1].split('\n')).map(l => l.trim()).filter(Boolean))
  if (names.size > 0) say(`Failed (another job's to judge unless an overflow is listed): ${[...names].sort().join(', ')}`)
  if (run.status !== 0 && results.length === 0) { broken = true; console.log(out.slice(-LAST_WORDS)) }
  const note = (file, op, where) => {
    // (Each workspace names its files from its own folder, and another's from the root.)
    const home = `${process.cwd()}/`
    const own = folder === ENGINE ? file : `${folder}/${file}`
    const key = `${file.startsWith(home) ? file.slice(home.length) : own}\t${op}`
    const f = found.get(key) ?? { where: new Set(), n: 0 }
    f.where.add(where)
    f.n++
    found.set(key, f)
  }
  // One test file's output at a time: cargo names it as it starts it.
  for (const seg of out.split(/^ +Running (?=\S.* \()/m)) {
    const named = /^(?:unittests )?(\S+) \(/.exec(seg)?.[1] ?? 'somewhere'
    // "thread 'x' (12) panicked at file.rs:56:17:\nattempt to subtract with overflow"
    const placed = new Set()
    const others = seg.replace(/panicked at (\S+?):(\d+):\d+:\r?\nattempt to ([\w ]+?) with overflow/g, (_, file, line, op) => {
      note(file.replaceAll('\\', '/').replace(/^.*\/registry\/src\/[^/]+\//, ''), op, line)
      placed.add(op)
      return ''
    })
    // A test that catches panics and silences them prints the words alone: it
    // counts, by its own name, the place unknown (unless it only repeats one above).
    for (const m of others.matchAll(/attempt to ([\w ]+?) with overflow/g)) if (!placed.has(m[1])) note(`${named} (place not printed)`, m[1], '?')
  }
}

const gaps = readFileSync('ci/overflow-gaps.tsv', 'utf8').split('\n').filter(l => l && !l.startsWith('#')).map(l => l.split('\t')).filter(l => l[0] === part)
const known = new Map(gaps.map(l => [`${l[1]}\t${l[2]}`, l]))
let fresh = 0
for (const [key, f] of [...found].sort()) {
  const [file, op] = key.split('\t')
  const at = `${file} (line ${[...f.where].join(', ')}): ${op}, ${f.n} times`
  if (!known.has(key)) { fresh++; say(`::error::New overflow in ${at}`); continue }
  const [, , , owner, bug] = known.get(key)
  say(`Filed: ${at}. Bug ${bug}, ${owner}.`)
}
for (const [key, l] of known) if (!found.has(key) && !broken) say(`::warning::no longer seen, take its line out of ci/overflow-gaps.tsv: ${key.replace('\t', ', ')} (bug ${l[4]})`)
if (broken) say('::error::some tests never ran: see the log')
if (found.size === 0 && !broken) say('No overflow.')
process.exit(fresh || broken ? 1 : 0)

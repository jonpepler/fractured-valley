// Was every prebuilt shader kept in the repo built from the source beside it?
// Its GPU test only runs now and then, so one left behind by a change to the
// physics went unseen for eight hours (WO31 bug 64). This looks on every push.
//
//   node ci/shaders/prebuilt.mjs                    fails, naming each that is out of date
//   node ci/shaders/prebuilt.mjs --built SHADER     after rebuilding it (spikes/single-model/README.md)
//   node ci/shaders/prebuilt.mjs --selftest         checks that it can fail
//
// If a change to the source can't alter the shader, run its GPU test
// (cargo test --release in its folder), then --built. Comments and blank
// space don't count. prebuilt.tsv keeps, per shader: the file's own hash, its
// source's, and the bug if it is known to be out of date.
import { createHash } from 'node:crypto'
import { readdirSync, readFileSync, statSync, writeFileSync } from 'node:fs'
import { dirname, join } from 'node:path'
import { fileURLToPath } from 'node:url'

const LIST = 'ci/shaders/prebuilt.tsv'
const SOURCES = {
  'spikes/single-model/kernels.spv': ['spikes/single-model/kernels', 'spikes/rust-core/phys', 'spikes/rust-core/fvm'],
  'spikes/single-model/ops.spv': ['spikes/single-model/ops', 'spikes/rust-core/fvm'],
}

const hash = parts => parts.reduce((h, p) => h.update(p).update('\0'), createHash('sha256')).digest('hex')

/** Rust without its comments and blank space. */
export const bare = rust => rust.replace(/\/\*[\s\S]*?\*\/|\/\/.*/g, '').replace(/\s+/g, ' ')

const files = path => statSync(path).isDirectory() ? readdirSync(path).sort().flatMap(f => files(join(path, f))) : [path]

/** One crate's manifest and source, in a fixed order. */
const crate = (root, dir) => ['Cargo.toml', 'src'].flatMap(p => files(join(root, dir, p)))
  .flatMap(f => [f.slice(root.length), f.endsWith('.rs') ? bare(readFileSync(f, 'utf8')) : readFileSync(f, 'utf8')])

/** What is wrong with a shader: nothing, or a sentence. `was` is its line in the list. */
export const wrong = (shader, was, file, source) => {
  if (!was) return `${shader} isn't in ${LIST}: build it, then run --built ${shader}`
  const fresh = was.file === file && was.source === source
  if (fresh && was.known) return `${shader} is up to date again: take "${was.known}" off its line in ${LIST}`
  if (fresh || was.known) return
  if (was.file !== file) return `${shader} was replaced: if it was built from the source as it is now, run --built ${shader}`
  return `${shader} is older than its source (${SOURCES[shader]?.join(', ')}): rebuild it, then run --built ${shader}`
}

const state = known => known ? `known to be out of date, ${known}` : 'built from its source'

const main = (root, args) => {
  const read = () => Object.fromEntries(readFileSync(join(root, LIST), 'utf8').split('\n')
    .filter(l => l && !l.startsWith('#')).map(l => { const [shader, file, source, known] = l.split('\t'); return [shader, { file, source, known }] }))
  const now = shader => ({ file: hash([readFileSync(join(root, shader))]), source: hash(SOURCES[shader].flatMap(d => crate(root, d))) })
  const list = read()
  if (args[0] === '--built') {
    if (!SOURCES[args[1]]) { console.error(`which one? ${Object.keys(SOURCES).join(', ')}`); return 2 }
    list[args[1]] = now(args[1]) // (and so no longer known to be out of date)
    const head = readFileSync(join(root, LIST), 'utf8').split('\n').filter(l => l.startsWith('#'))
    const lines = Object.entries(list).map(([s, l]) => [s, l.file, l.source, l.known].filter(Boolean).join('\t'))
    writeFileSync(join(root, LIST), `${[...head, ...lines].join('\n')}\n`)
    return 0
  }
  let bad = 0
  for (const shader of new Set([...Object.keys(SOURCES), ...Object.keys(list)])) {
    if (!SOURCES[shader]) { bad++; console.error(`${shader} is in ${LIST} but not in SOURCES here`); continue }
    const { file, source } = now(shader)
    const w = wrong(shader, list[shader], file, source)
    if (w) bad++
    console.log(w ?? `${shader}: ${state(list[shader].known)}`)
  }
  return bad ? 1 : 0
}

const selftest = () => {
  const s = 'spikes/single-model/ops.spv'
  const cases = [
    ['the same', { file: 'a', source: 'b' }, 'a', 'b', undefined],
    ['source changed', { file: 'a', source: 'b' }, 'a', 'c', 'older than its source'],
    ['shader replaced', { file: 'a', source: 'b' }, 'd', 'b', 'was replaced'],
    ['known', { file: 'a', source: 'b', known: 'bug 1' }, 'a', 'c', undefined],
    ['known but fixed', { file: 'a', source: 'b', known: 'bug 1' }, 'a', 'b', 'up to date again'],
    ['not listed', undefined, 'a', 'b', "isn't in"],
  ]
  let bad = 0
  for (const [name, was, file, source, want] of cases) {
    const got = wrong(s, was, file, source)
    if (want ? !got?.includes(want) : got) { bad++; console.error(`selftest, ${name}: ${got}`) }
  }
  if (bare('let a = 1; // one\n/* two\n */ let b;') !== bare('let a = 1;\n let b;')) { bad++; console.error('selftest: comments count') }
  if (bare('gt0(a)') === bare('!iszero(a)')) { bad++; console.error('selftest: code does not count') }
  return bad ? 1 : 0
}

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  const root = join(dirname(fileURLToPath(import.meta.url)), '../..')
  process.exit(process.argv[2] === '--selftest' ? selftest() : main(root, process.argv.slice(2)))
}

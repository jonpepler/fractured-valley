// Builds and tests a crate with 5 cm cells, and lists what fails.
//
//   node ci/cell-5cm.mjs fv-body [more cargo test arguments]
//
// A crate without a `cell-5cm` feature is passed over, and says so: it is
// picked up the night after it gains one. Failing tests are compared with
// ci/cell-5cm-gaps.tsv. Report-only (lead, 24 Dec) until a crate is in GATED
// below: then a failure that isn't on the list fails the job, and so does a
// line whose test passes or is gone. A run that never got to its tests
// (it didn't build, or was killed) is reported in the same way.
import { spawnSync } from 'node:child_process'
import { appendFileSync, readFileSync } from 'node:fs'

/** Crates whose known gaps are all named, so a new failure is an error. */
const GATED = ['fv-body', 'fv-core', 'fv-render', 'fv-rot']

const [name, ...more] = process.argv.slice(2)
if (!name) { console.error('which crate?'); process.exit(2) }
const cwd = 'spikes/rust-core'
const say = text => {
  console.log(text)
  if (process.env.GITHUB_STEP_SUMMARY) appendFileSync(process.env.GITHUB_STEP_SUMMARY, `${text}\n`)
}

const meta = spawnSync('cargo', ['metadata', '--no-deps', '--format-version', '1'], { cwd, encoding: 'utf8', maxBuffer: 1 << 28 })
if (meta.status !== 0) { console.error(meta.stderr); process.exit(2) }
const crate = JSON.parse(meta.stdout).packages.find(p => p.name === name)
if (!crate) { console.error(`no crate called ${name}`); process.exit(2) }

say(`### ${name} at 5 cm`)
if (!crate.features['cell-5cm']) {
  say('Not run: it has no `cell-5cm` feature yet.')
  process.exit(GATED.includes(name) ? 1 : 0)
}

const run = spawnSync('cargo', ['test', '--release', '--no-fail-fast', '-p', name, '--features', 'cell-5cm', ...more], { cwd, encoding: 'utf8', maxBuffer: 1 << 28, stdio: ['ignore', 'pipe', 'pipe'] })
process.stdout.write(run.stdout)
process.stderr.write(run.stderr)

// "test name ... FAILED" can be split by what a test prints, so the names
// come from the "failures:" list at the end of each test file's run.
const failed = new Set()
// Every test that ran, so that a listed test left out of a short run isn't
// taken for one that passed.
const ran = new Set([...run.stdout.matchAll(/^test (\S+) \.\.\. /gm)].map(m => m[1]))
let passed = 0
let files = 0
for (const part of run.stdout.split(/^running \d+ tests?$/m).slice(1)) {
  const end = /^test result: \w+\. (\d+) passed; (\d+) failed/m.exec(part)
  if (!end) continue
  files++
  passed += Number(end[1])
  const list = part.slice(0, end.index).split(/^failures:$/m).at(-1)
  if (Number(end[2]) > 0) for (const l of list.split('\n')) if (/^ {4}\S/.test(l)) failed.add(l.trim())
}
const unfinished = [...run.stderr.matchAll(/^error: (could not compile .*|test failed.*|.*process didn't exit successfully.*)$/gm)].map(m => m[1])
const broken = run.status !== 0 && failed.size === 0

const known = new Map(readFileSync('ci/cell-5cm-gaps.tsv', 'utf8').split('\n').filter(l => l && !l.startsWith('#')).map(l => l.split('\t')).filter(l => l[0] === name).map(l => [l[1], l]))
const fresh = [...failed].filter(t => !known.has(t)).sort()
const gone = [...known.keys()].filter(t => ran.has(t) && !failed.has(t)).sort()

say(`${passed} passed, ${failed.size} failed (${failed.size - fresh.length} known), in ${files} test files.`)
for (const t of fresh) say(`- fails, not on the list: \`${t}\``)
for (const t of [...failed].filter(t => known.has(t)).sort()) say(`- known: \`${t}\` (${known.get(t).slice(2).join(', ')})`)
if (!broken) for (const t of gone) say(`- on the list but didn't fail: \`${t}\`: take its line out`)
if (broken) say(`- **It stopped before finishing:** ${unfinished.join('; ') || `cargo ended with ${run.status ?? run.signal}`}`)

const bad = broken || fresh.length > 0 || gone.length > 0
if (bad && !GATED.includes(name)) say('Report only: this doesn\'t fail the job yet.')
// Not process.exit(): that drops output still waiting to be written.
process.exitCode = bad && GATED.includes(name) ? 1 : 0

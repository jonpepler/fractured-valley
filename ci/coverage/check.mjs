// Is every test run by some CI job? (Lead, 23 Dec 2026: ~360 weren't.)
//
//   node ci/coverage/check.mjs            fails on a test no job runs that isn't in gaps.tsv
//   node ci/coverage/check.mjs --list     also prints what each crate has and who runs it
//   node ci/coverage/check.mjs --jobs     also prints jobs.tsv's lines as they would be now
//
// It reads the workflows' `cargo test` lines (and the scripts they call), and
// asks of every crate's unit tests and every file in its tests/: does a
// command cover it, with the features it is gated on? It also wants every
// `#[ignore]`d test, and every browser test file, on gaps.tsv with an owner
// and a date; and fails when a line there is out of date.
// Last, each crate must be run by the job jobs.tsv names, so a job can't lose
// its test steps to another and stay green.
// What it can't see: a job that is skipped, or a test that skips itself.
import { execFileSync } from 'node:child_process'
import { existsSync, readFileSync } from 'node:fs'
import { basename, dirname, join, normalize } from 'node:path'

// (Not other people's crates, kept in spikes/vendor: their tests are theirs.)
const files = execFileSync('git', ['ls-files', '-co', '--exclude-standard'], { encoding: 'utf8' }).split('\n').filter(f => f && !f.startsWith('spikes/vendor/') && existsSync(f))
const read = f => readFileSync(f, 'utf8')
const TEST = /^\s*#\[test\]/gm
const count = f => (read(f).match(TEST) ?? []).length
const code = text => text.split('\n').filter(l => !/^\s*#/.test(l)).join('\n')

/** Every crate: its folder, name, unit tests, test files and their gates. */
const crates = files.filter(f => basename(f) === 'Cargo.toml').flatMap(toml => {
  const name = /^\[package\][^[]*?^name\s*=\s*"([^"]+)"/ms.exec(read(toml))?.[1]
  if (!name) return []
  const dir = dirname(toml)
  const rust = files.filter(f => f.endsWith('.rs') && f.startsWith(`${dir}/`))
  const gate = f => {
    const attr = /^#!\[cfg\((.*)\)\]/m.exec(read(f))?.[1] ?? ''
    const feature = /feature = "([^"]+)"/.exec(attr)?.[1]
    return feature ? { feature, on: !attr.includes('not(') } : undefined
  }
  return [{
    name, dir,
    unit: rust.filter(f => f.startsWith(`${dir}/src/`)).reduce((n, f) => n + count(f), 0),
    tests: rust.filter(f => dirname(f) === `${dir}/tests` && count(f) > 0).map(f => ({ name: basename(f, '.rs'), n: count(f), gate: gate(f) })),
  }]
})
/** The folder whose workspace a crate belongs to (its own, if it has one). */
const workspaceOf = dir => {
  for (let d = dir; d !== '.'; d = dirname(d)) if (files.includes(`${d}/Cargo.toml`) && /^\[workspace\]/m.test(read(`${d}/Cargo.toml`))) return d
  return dir
}

/** The folders a command runs in: the step's own, one it changes to on its line
 *  (`cd x && cargo test`, `for d in a b; do (cd "$d" && cargo test`), or a matrix's. */
const foldersOf = (line, body, dir, job) => {
  const key = /matrix\.(\w+)/.exec(dir)?.[1]
  if (key) {
    const inline = new RegExp(`\\b${key}:\\s*\\[([^\\]]*)\\]`).exec(job)?.[1].split(',') ?? []
    const items = [...job.matchAll(new RegExp(`^\\s+(?:- )?${key}:\\s*([\\w./-]+)\\s*$`, 'gm'))].map(m => m[1])
    return [...inline, ...items].map(v => normalize(dir.replace(/\$\{\{[^}]*\}\}/, v.trim().replace(/^['"]|['"]$/g, ''))))
  }
  const to = /\bcd\s+"?([^\s"&;)]+)"?\s*&&/.exec(line)?.[1]
  if (!to) return [dir]
  const loop = to.startsWith('$') ? new RegExp(`for ${to.replace(/[${}]/g, '')} in ([^;]+);`).exec(body)?.[1].trim().split(/\s+/) : [to]
  return (loop ?? []).map(d => normalize(join(dir, d)))
}

/** Every `cargo test` command in a workflow, with the folder it runs in. */
const steps = []
const commands = files.filter(f => /^\.github\/workflows\/.*\.ya?ml$/.test(f)).flatMap(file => {
  const text = code(read(file))
  const jobs = text.slice(text.search(/^jobs:/m)).split(/^ {2}(?=[\w-]+:\s*$)/m).slice(1)
  return jobs.flatMap(job => {
    const [head, ...parts] = job.split(/^\s{6}- /m)
    const jobDir = /working-directory:\s*(\S.*\S)/.exec(head)?.[1] ?? '.'
    return parts.flatMap(step => {
      steps.push({ where: `${basename(file)} ${job.split(':')[0]}`, text: step })
      const dir = /working-directory:\s*(\S.*\S)/.exec(step)?.[1] ?? jobDir
      const scripts = [...step.matchAll(/(?:\.\.?\/)*ci\/[\w/.-]+\.sh/g)].map(m => normalize(join(dir, m[0]))).filter(existsSync)
      const from = (where, body, d) => body.split('\n').filter(l => /\bcargo test\b/.test(l) && !/^\s*echo\b/.test(l))
        .flatMap(line => foldersOf(line, body, d, job).map(folder => ({ where: `${basename(file)} ${job.split(':')[0]}${where}`, line, body, dir: folder, file: text })))
      return [...from('', step, dir), ...scripts.flatMap(s => from(` (${s})`, code(read(s)), /cd "\$\(dirname "\$0"\)\/([^"]+)"/.test(read(s)) ? normalize(join(dirname(s), /cd "\$\(dirname "\$0"\)\/([^"]+)"/.exec(read(s))[1])) : dir))]
    })
  })
})

/** Is `dir` a member of the workspace at `root`, where `root` holds no package
 *  of its own? A plain `cargo test` there runs every member. */
const plainMember = (root, dir) => {
  if (!files.includes(`${root}/Cargo.toml`)) return false
  const toml = read(`${root}/Cargo.toml`)
  if (/^\[package\]/m.test(toml) || /^default-members/m.test(toml)) return false
  const members = [...(/^members\s*=\s*\[([^\]]*)\]/m.exec(toml)?.[1] ?? '').matchAll(/"([^"]+)"/g)].map(m => m[1])
  return members.some(m => `${root}/${m}` === dir || (m.endsWith('/*') && `${root}/${m.slice(0, -2)}` === dirname(dir)))
}

/** Is `crate` among the packages `c` tests? */
const inPackages = (c, crate) => {
  const packages = [...c.line.matchAll(/(?:-p|--package)\s+([\w-]+)/g)].map(m => m[1])
  if (packages.length === 0) return c.dir === crate.dir || plainMember(c.dir, crate.dir)
  return packages.includes(crate.name) && workspaceOf(crate.dir) === workspaceOf(c.dir)
}
/** Does `c` turn on (or leave off) the feature this test file is gated on? */
const gateOpen = (c, test) => {
  if (!test?.gate) return true
  const on = [...c.line.matchAll(/--features[ =]([\w,-]+)/g)].flatMap(m => m[1].split(','))
  return test.gate.on === on.includes(test.gate.feature)
}
/** A command run on what a loop over tests/*.rs found: all but the names it
 *  leaves out, which must be named elsewhere in the workflow. */
const inLoop = (c, test) => {
  if (!test) return /--lib/.test(c.body)
  const left = [/(?:heavy|others)="([^"]*)"/.exec(c.body)?.[1] ?? '', /\$n" = (\w+) \]/.exec(c.body)?.[1] ?? ''].join(' ').split(/\s+/)
  const mentions = c.file.match(new RegExp(`\\b${test.name}\\b`, 'g'))?.length ?? 0
  return !left.includes(test.name) || (test.name !== 'repros' && mentions > 1)
}
/** Does the command's choice of targets take in this one? */
const inTargets = (c, test) => {
  const text = c.line.includes('matrix.') ? `${c.line}\n${c.file}` : c.line
  const named = [...text.matchAll(/--test\s+([\w-]+)/g)].map(m => m[1])
  if (named.length === 0 && !/--(?:lib|bins|examples|doc|tests)\b/.test(c.line)) return true
  if (/--tests\b/.test(c.line)) return true
  return test ? named.includes(test.name) : /--lib\b/.test(c.line)
}
/** The test names a command narrows itself to (`cargo test -p x slow::`): it runs only those. */
const narrowed = c => {
  const words = c.line.slice(c.line.indexOf('cargo test') + 'cargo test'.length).split(/\s--(?:\s|$)|[;|&)]/)[0].trim().split(/\s+/)
  return words.filter((w, i) => w && !/^[-"'$]/.test(w) && !/[{}$]/.test(w) && !/^(?:-p|--package|--test|--features|--target|--example|--bin)$/.test(words[i - 1] ?? '') && !/^matrix\./.test(w))
}
/** Does it run only the tests named after ` -- ` (the ignored ones, or one exact name)? */
const onlyNamed = c => / -- .*--(?:ignored|exact)\b/.test(c.line)
/** Does `c` run `crate`'s unit tests (`test` undefined) or its test file? */
const covers = (c, crate, test) => {
  if (!inPackages(c, crate) || !gateOpen(c, test) || narrowed(c).length > 0 || onlyNamed(c)) return false
  const loop = c.line.includes('args[@]') && /tests\/\*\.rs/.test(c.body)
  return loop ? inLoop(c, test) : inTargets(c, test)
}

/** Does `c` run the ignored test `name` of `file` by its full name? */
const runsIgnored = (c, file, name) => {
  const crate = crates.find(k => file.startsWith(`${k.dir}/tests/`))
  const target = /--test[ =]([\w-]+)/.exec(c.line)?.[1]
  return crate !== undefined && / -- .*--(?:include-)?ignored\b/.test(c.line) && inPackages(c, crate) && target === basename(file, '.rs') && c.line.split(/\s+/).includes(name)
}

const found = new Map() // what is missing → a note
const list = []
const runBy = new Map() // crate or browser test → the jobs that run it
for (const crate of crates) {
  const parts = [...(crate.unit > 0 ? [{ key: `${crate.dir} unit tests`, n: crate.unit, test: undefined }] : []), ...crate.tests.map(t => ({ key: `${crate.dir}/tests/${t.name}.rs`, n: t.n, test: t }))]
  for (const p of parts) {
    const by = commands.filter(c => covers(c, crate, p.test)).map(c => c.where)
    list.push(`${by.length > 0 ? 'run    ' : 'NOT RUN'} ${p.key} (${p.n})${by.length > 0 ? `: ${[...new Set(by)].join(', ')}` : ''}`)
    runBy.set(crate.dir, new Set([...(runBy.get(crate.dir) ?? []), ...by]))
    if (by.length === 0) found.set(p.key, `${p.n} tests, run by no job`)
  }
}
for (const f of files.filter(f => f.endsWith('.rs') && !f.startsWith('ci/'))) {
  for (const m of read(f).matchAll(/^\s*#\[ignore[^\n]*\n(?:\s*#\[[^\n]*\n|\s*\/\/[^\n]*\n)*\s*(?:pub )?fn (\w+)/gm)) {
    if (!commands.some(c => runsIgnored(c, f, m[1]))) found.set(`${f} ${m[1]}`, 'an ignored test')
  }
}
// What one job skips by name, another must run by that name.
const packageOf = c => /(?:-p|--package)\s+([\w-]+)/.exec(c.line)?.[1] ?? c.dir
for (const c of commands) for (const [, name] of c.line.matchAll(/--skip[ =](\S+)/g)) {
  if (!commands.some(o => packageOf(o) === packageOf(c) && narrowed(o).includes(name))) found.set(`${packageOf(c)} ${name}`, `tests ${c.where} skips by name, run by no job`)
}
for (const f of files.filter(f => /^spikes\/rust-core\/web\/tests\/.*\.mjs$/.test(f) && basename(f) !== 'lib.mjs')) {
  const by = steps.filter(t => t.text.includes(`tests/${basename(f)}`)).map(t => t.where)
  if (by.length === 0) found.set(f, 'a browser test, run by no job')
  runBy.set(f, new Set(by))
}

// Each crate in the job meant to run it (jobs.tsv): a job that loses its test
// steps to another still leaves them "run by some job" (lead, 23 Dec: a block
// pasted into the middle of `run` left it green and testing nothing).
const wanted = new Map(read('ci/coverage/jobs.tsv').split('\n').filter(l => l && !l.startsWith('#')).map(l => l.split('\t')))
const inWords = set => [...set].sort().join(', ')
const misplaced = [...runBy].filter(([, by]) => by.size > 0).flatMap(([what, by]) => {
  if (!wanted.has(what)) return [`jobs.tsv: no line for ${what}, run by ${inWords(by)}: add it`]
  return wanted.get(what) === inWords(by) ? [] : [`${what} is run by ${inWords(by)}, but jobs.tsv says ${wanted.get(what)}. If a job lost its steps, put them back; if you moved them on purpose, change the line`]
}).concat([...wanted.keys()].filter(w => !(runBy.get(w)?.size > 0)).map(w => `${w} is run by no job, but jobs.tsv says ${wanted.get(w)}`))

// A GPU test must fail without a GPU, never pass unchecked (ci/gpu/need.rs):
// no other way out in a test, and no opt-out in CI.
const says = /println!\("(?!skipping the pixel hash)[^"]*(?:skipp|SKIPP|no adapter|no GPU)/
const onGpu = /\b(?:wgpu|gpu|Gpu|GPU|adapter)/
const takes = /\w*(?:Gpu|Diffusion|Radiation)::(?:new|with_\w+)\(/
const silent = [
  ...files.filter(f => /^spikes\/.*\.rs$/.test(f) && count(f) > 0).flatMap(f => read(f).split('\n').flatMap((l, i) =>
    /FV_GPU_REQUIRED/.test(l) || (says.test(l) && onGpu.test(read(f))) || (f.includes('/tests/') && takes.test(l) && !/need_gpu::need\(|\.expect\(|\.unwrap(?:_or_else)?\(/.test(l))
      ? [`${f}:${i + 1} may pass without a GPU: take the adapter through ci/gpu/need.rs`] : [])),
  ...files.filter(f => /^\.github\/workflows\//.test(f) && /FV_ALLOW_NO_GPU|FV_GPU_REQUIRED/.test(code(read(f)))).map(f => `${f} sets FV_ALLOW_NO_GPU (or the old FV_GPU_REQUIRED): GPU tests need a GPU in CI`)
]

// A push to a folder a tested crate is built from must run its tests: the
// workflow's `paths` has to take in the crate and everything it depends on by
// path (lead, 24 Dec). A folder left to the nightly run is named in the
// workflow, `# nightly only: <folder>`, and the workflow must run daily.
const pathDeps = (dir, dev, seen = new Set()) => {
  if (seen.has(dir) || !files.includes(`${dir}/Cargo.toml`)) return seen
  seen.add(dir)
  let section = ''
  const next = read(`${dir}/Cargo.toml`).split('\n').flatMap(line => {
    section = /^\[(.+)\]/.exec(line)?.[1] ?? section
    const path = /^[^#]*\bpath\s*=\s*"([^"]+)"/.exec(line)?.[1]
    return path && section.includes('dependencies') && (dev || !section.includes('dev-')) ? [normalize(join(dir, path))] : []
  })
  for (const d of next) pathDeps(d, false, seen)
  return seen
}
/** Does a push that changes something in `dir` start the workflow? */
const startsOn = (text, dir) => {
  const push = /^ {2}push:\s*\n((?: {4,}.*\n|\s*\n)*)/m.exec(text)?.[1]
  if (push === undefined) return false
  const list = /paths:\s*(\[[^\]]*\]|(?:\n\s+- .*)+)/.exec(push)?.[1]
  if (!list) return true
  const file = `${dir}/src/lib.rs`
  return [...list.matchAll(/['"]([^'"]+)['"]/g)].map(m => m[1]).reduce((on, p) => {
    const glob = p.replace(/^!/, '')
    const hit = glob.endsWith('/**') ? file.startsWith(glob.slice(0, -2)) : glob === '**' || glob === file
    return hit ? !p.startsWith('!') : on
  }, false)
}
const daily = text => /cron:\s*['"]\S+ \S+ \* \* \*['"]/.test(text)
const workflows = new Map(files.filter(f => /^\.github\/workflows\//.test(f)).map(f => [basename(f), read(f)]))
const atNight = (raw, dep) => daily(raw) && [...raw.matchAll(/^# nightly only: (\S+)/gm)].some(([, d]) => dep === d || dep.startsWith(`${d}/`))
const missed = crates.flatMap(crate => {
  const by = [...new Set(commands.filter(c => inPackages(c, crate)).map(c => c.where.split(' ')[0]))]
  if (by.length === 0) return []
  return [...pathDeps(crate.dir, true)].filter(dep => !by.some(w => startsOn(code(workflows.get(w)), dep) || atNight(workflows.get(w), dep)))
    .map(dep => `${by.join(', ')}: a push to ${dep} starts no test of ${crate.dir}, which is built from it. Add '${dep}/**' to the workflow's paths (or \`# nightly only: ${dep}\` if it runs daily)`)
})

const gaps = new Map(read('ci/coverage/gaps.tsv').split('\n').filter(l => l && !l.startsWith('#')).map(l => { const [what, owner, filed, why] = l.split('\t'); return [what, { owner, filed, why, line: l }] }))
let bad = 0
const fail = text => { bad++; console.log(`::error::${text}`) }
if (process.argv.includes('--jobs')) console.log([...runBy].filter(([, by]) => by.size > 0).map(([w, by]) => `${w}\t${inWords(by)}`).sort().join('\n'))
for (const m of [...misplaced, ...silent, ...missed]) fail(m)
if (process.argv.includes('--list')) console.log(list.sort().join('\n'))
const wrong = (what, g) => {
  if (!g.owner || !/^\d{4}-\d\d-\d\d$/.test(g.filed ?? '') || !g.why) return `gaps.tsv: needs an owner, a date and a reason: ${g.line}`
  return found.has(what) ? undefined : `gaps.tsv: ${what} is covered now (or gone): remove its line`
}
for (const [what, g] of gaps) {
  const w = wrong(what, g)
  if (w) fail(w)
  if (!w) console.log(`GAP ${what}: ${g.owner}, since ${g.filed}: ${g.why}`)
}
for (const [what, note] of found) if (!gaps.has(what)) fail(`${what}: ${note}. Add a job that runs it (or a line in ci/coverage/gaps.tsv with an owner and a date)`)
console.log(`${crates.length} crates, ${list.length} test sets: ${list.filter(l => l.startsWith('NOT')).length} run by no job; ${gaps.size} known gaps, ${bad} problems`)
process.exit(bad > 0 ? 1 : 0)

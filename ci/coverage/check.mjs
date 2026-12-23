// Is every test run by some CI job? (Lead, 23 Dec 2026: ~360 weren't.)
//
//   node ci/coverage/check.mjs            fails on a test no job runs that isn't in gaps.tsv
//   node ci/coverage/check.mjs --list     also prints what each crate has and who runs it
//
// It reads the workflows' `cargo test` lines (and the scripts they call), and
// asks of every crate's unit tests and every file in its tests/: does a
// command cover it, with the features it is gated on? It also wants every
// `#[ignore]`d test, and every browser test file, on gaps.tsv with an owner
// and a date; and fails when a line there is out of date.
// What it can't see: a job that is skipped, or a test that skips itself.
import { execFileSync } from 'node:child_process'
import { existsSync, readFileSync } from 'node:fs'
import { basename, dirname, join, normalize } from 'node:path'

const files = execFileSync('git', ['ls-files', '-co', '--exclude-standard'], { encoding: 'utf8' }).split('\n').filter(f => f && existsSync(f))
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

/** Every `cargo test` command in a workflow, with the folder it runs in. */
const commands = files.filter(f => /^\.github\/workflows\/.*\.ya?ml$/.test(f)).flatMap(file => {
  const text = code(read(file))
  const jobs = text.slice(text.search(/^jobs:/m)).split(/^ {2}(?=[\w-]+:\s*$)/m).slice(1)
  return jobs.flatMap(job => {
    const [head, ...steps] = job.split(/^\s{6}- /m)
    const jobDir = /working-directory:\s*(\S+)/.exec(head)?.[1] ?? '.'
    return steps.flatMap(step => {
      const dir = /working-directory:\s*(\S+)/.exec(step)?.[1] ?? jobDir
      const scripts = [...step.matchAll(/(?:\.\.?\/)*ci\/[\w/.-]+\.sh/g)].map(m => normalize(join(dir, m[0]))).filter(existsSync)
      const from = (where, body, d) => body.split('\n').filter(l => /\bcargo test\b/.test(l) && !/^\s*echo\b/.test(l))
        .map(line => ({ where: `${basename(file)} ${job.split(':')[0]}${where}`, line, body, dir: d, file: text }))
      return [...from('', step, dir), ...scripts.flatMap(s => from(` (${s})`, code(read(s)), /cd "\$\(dirname "\$0"\)\/([^"]+)"/.test(read(s)) ? normalize(join(dirname(s), /cd "\$\(dirname "\$0"\)\/([^"]+)"/.exec(read(s))[1])) : dir))]
    })
  })
})

/** Is `crate` among the packages `c` tests? */
const inPackages = (c, crate) => {
  const packages = [...c.line.matchAll(/(?:-p|--package)\s+([\w-]+)/g)].map(m => m[1])
  if (packages.length === 0) return c.dir === crate.dir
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
/** Does `c` run `crate`'s unit tests (`test` undefined) or its test file? */
const covers = (c, crate, test) => {
  if (!inPackages(c, crate) || !gateOpen(c, test)) return false
  const loop = c.line.includes('args[@]') && /tests\/\*\.rs/.test(c.body)
  return loop ? inLoop(c, test) : inTargets(c, test)
}

const found = new Map() // what is missing → a note
const list = []
for (const crate of crates) {
  const parts = [...(crate.unit > 0 ? [{ key: `${crate.dir} unit tests`, n: crate.unit, test: undefined }] : []), ...crate.tests.map(t => ({ key: `${crate.dir}/tests/${t.name}.rs`, n: t.n, test: t }))]
  for (const p of parts) {
    const by = commands.filter(c => covers(c, crate, p.test)).map(c => c.where)
    list.push(`${by.length > 0 ? 'run    ' : 'NOT RUN'} ${p.key} (${p.n})${by.length > 0 ? `: ${[...new Set(by)].join(', ')}` : ''}`)
    if (by.length === 0) found.set(p.key, `${p.n} tests, run by no job`)
  }
}
for (const f of files.filter(f => f.endsWith('.rs') && !f.startsWith('ci/'))) {
  for (const m of read(f).matchAll(/^\s*#\[ignore[^\n]*\n(?:\s*#\[[^\n]*\n|\s*\/\/[^\n]*\n)*\s*(?:pub )?fn (\w+)/gm)) found.set(`${f} ${m[1]}`, 'an ignored test')
}
const flows = files.filter(f => /^\.github\/workflows\//.test(f)).map(read).join('\n')
for (const f of files.filter(f => /^spikes\/rust-core\/web\/tests\/.*\.mjs$/.test(f) && basename(f) !== 'lib.mjs')) if (!code(flows).includes(`tests/${basename(f)}`)) found.set(f, 'a browser test, run by no job')

const gaps = new Map(read('ci/coverage/gaps.tsv').split('\n').filter(l => l && !l.startsWith('#')).map(l => { const [what, owner, filed, why] = l.split('\t'); return [what, { owner, filed, why, line: l }] }))
let bad = 0
const fail = text => { bad++; console.log(`::error::${text}`) }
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

// Does everything built with fv-core use our copies of glamx and parry3d
// (spikes/vendor)? The published glamx asks the system for cosines, so a
// falling piece turns differently from one machine to the next, and in a
// browser. The published parry3d gives the same results, but a tick with
// pieces falling or resting on uneven ground can take seconds (#72).
//
//   node ci/determinism/vendored.mjs             fails, naming each that doesn't
//   node ci/determinism/vendored.mjs --selftest  checks that it can fail
import { execFileSync } from 'node:child_process'
import { existsSync, readFileSync } from 'node:fs'
import { dirname, join, normalize } from 'node:path'

/** What is wrong with a lock file, if it builds fv-core: nothing, or a sentence. */
export const wrong = lock => {
  const packages = lock.split('[[package]]').slice(1)
  const named = name => packages.filter(p => p.includes(`\nname = "${name}"\n`))
  if (!named('fv-core').length) return
  for (const crate of ['glamx', 'parry3d']) {
    const found = named(crate)
    if (!found.length) return `has no ${crate} at all: if Rapier no longer uses it, drop spikes/vendor/${crate} and its check here`
    if (found.some(p => p.includes('\nsource = '))) return `builds the published ${crate}: add the [patch.crates-io] entries in spikes/vendor/README.md to its workspace`
  }
}

/** Whether a Cargo.toml depends on fv-core, however it is written. */
export const asksFor = toml => /^\s*"?fv-core"?\s*(\.\s*\w+\s*)?=|^\s*\[[^\]]*dependencies\."?fv-core"?\]|package\s*=\s*"fv-core"/m.test(toml)

if (process.argv[2] === '--selftest') {
  const reg = 'source = "registry+https://github.com/rust-lang/crates.io-index"\n'
  const lock = (g, p) => `[[package]]\nname = "fv-core"\nversion = "0.0.0"\n\n[[package]]\nname = "glamx"\nversion = "0.3.1"\n${g}\n[[package]]\nname = "parry3d"\nversion = "0.31.1"\n${p}`
  const ours = lock('', '')
  const ok = !wrong(ours) && wrong(lock(reg, '')) && wrong(lock('', reg)) && wrong(`${ours}\n[[package]]\nname = "glamx"\nversion = "0.3.1"\n${reg}`) && wrong(`${ours.split('\n\n')[0]}\n`) && !wrong('[[package]]\nname = "other"\n')
  const asked = ['fv-core = { path = "../fv-core" }', 'fv-core.workspace = true', '[dependencies.fv-core]', "[target.'cfg(unix)'.dev-dependencies.fv-core]", 'core = { package = "fv-core", path = "x" }']
  const notAsked = ['[package]\nname = "fv-core"', '# fv-core = 1', 'fv-core-like = "1"', 'members = ["fv-core"]']
  const reads = asked.every(asksFor) && !notAsked.some(asksFor)
  console.log(ok && reads ? 'the check can fail, and passes what it should' : 'SELFTEST FAILED')
  process.exit(ok && reads ? 0 : 1)
}

const files = execFileSync('git', ['ls-files', '-co', '--exclude-standard'], { encoding: 'utf8' }).split('\n').filter(f => f && existsSync(f))
const problems = []
const locks = files.filter(f => /(^|\/)Cargo\.lock$/.test(f))
let checked = 0
for (const lock of locks) {
  const text = readFileSync(lock, 'utf8')
  if (text.includes('\nname = "fv-core"\n')) checked++
  const problem = wrong(text)
  if (problem) problems.push(`${lock} ${problem}`)
}
// A crate that asks for fv-core with no lock file above it would slip past.
for (const toml of files.filter(f => /(^|\/)Cargo\.toml$/.test(f) && asksFor(readFileSync(f, 'utf8')))) {
  let dir = dirname(toml)
  while (dir !== '.' && !locks.includes(normalize(join(dir, 'Cargo.lock')))) dir = dirname(dir)
  if (dir === '.') problems.push(`${toml} uses fv-core but no Cargo.lock covers it: commit its workspace's`)
}
for (const p of problems) console.log(`PROBLEM ${p}`)
console.log(`${checked} workspaces build fv-core, ${problems.length} problems`)
process.exit(problems.length || !checked ? 1 : 0)

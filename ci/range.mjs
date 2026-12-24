// Which commits could have broken a workflow: those after the last green run
// and up to a red one. Not every push gets its own run (rust-core.yml's
// `concurrency`), so when one is red, whoever has a commit in this list
// looks for the cause (lead, 24 Dec 2026).
//
//   node ci/range.mjs [workflow] [commit]
//
// `workflow`: a file in .github/workflows, without .yml (default rust-core).
// `commit`: the red run's commit (default: the latest finished run's).
// Needs `gh`, and the history up to the red commit (git fetch).
import { execFileSync } from 'node:child_process'

const PAGES = [...'123']
const SHORT = 7 // of a commit's hash
const MINUTES = 16 // of an ISO time: up to its minutes
const CRATE_DEPTH = 3 // spikes/rust-core/<crate>
const SHOWN = 6 // folders a commit
const short = sha => sha.slice(0, SHORT)
const [workflow = 'rust-core', wanted] = process.argv.slice(2)
const run = (cmd, ...args) => execFileSync(cmd, args, { encoding: 'utf8', maxBuffer: 1 << 26, stdio: ['ignore', 'pipe', 'pipe'] }).trim()
const repo = process.env.GITHUB_REPOSITORY ?? /([^/:]+\/[^/]+?)(?:\.git)?$/.exec(run('git', 'remote', 'get-url', 'origin'))[1]
const api = path => JSON.parse(run('gh', 'api', `repos/${repo}/actions/${path}`))
const contains = (newer, older) => {
  try { run('git', 'merge-base', '--is-ancestor', older, newer); return true } catch { return false }
}

// Finished runs on main, newest commit first. Cancelled ones say nothing.
const runs = PAGES.flatMap(page => api(`workflows/${workflow}.yml/runs?branch=main&status=completed&per_page=100&page=${page}`).workflow_runs)
  .filter(r => ['success', 'failure', 'timed_out'].includes(r.conclusion))
const at = r => `${short(r.head_sha)} (${r.created_at.slice(0, MINUTES).replace('T', ' ')} UTC, ${r.html_url})`
const place = new Map(run('git', 'rev-list', '--first-parent', 'origin/main').split('\n').map((sha, i) => [sha, i]))
const known = runs.filter(r => place.has(r.head_sha)).sort((a, b) => place.get(a.head_sha) - place.get(b.head_sha))
const red = wanted ? known.find(r => r.head_sha.startsWith(wanted)) : known[0]
if (!red) {
  console.log(`${workflow}: no finished run ${wanted ? `on ${wanted}` : 'on main'} (is your history up to date? git fetch)`)
  process.exit(2)
}
if (red.conclusion === 'success') {
  console.log(`${workflow}: green at ${at(red)}. Every commit up to there counts as green.`)
  process.exit(0)
}
const failed = api(`runs/${red.id}/jobs?per_page=100`).jobs.filter(j => !['success', 'skipped', 'cancelled'].includes(j.conclusion))
console.log(`${workflow}: red at ${at(red)}\n  failed: ${failed.map(j => j.name).join('; ') || red.conclusion}`)
const green = known.find(r => r.conclusion === 'success' && r.head_sha !== red.head_sha && contains(red.head_sha, r.head_sha))
if (!green) {
  console.log('no green run before it in the last 300: look further back by hand')
  process.exit(1)
}
console.log(`last green before it: ${at(green)}\n`)
// Other red runs in between narrow it down: the oldest one is the red end.
const firstRed = known.filter(r => r.conclusion !== 'success' && contains(red.head_sha, r.head_sha) && contains(r.head_sha, green.head_sha)).at(-1)
if (firstRed.head_sha !== red.head_sha) console.log(`red since ${at(firstRed)}: start with the commits up to there, but check it failed the same way\n`)
const files = run('git', 'log', '--reverse', '--format=%n%h %ad %s', '--date=format:%d %b %H:%M', '--name-only', `${green.head_sha}..${red.head_sha}`)
for (const block of files.split(/\n\n(?=[0-9a-f]{7,} \d\d \w{3})/)) {
  const [head, ...names] = block.trim().split('\n').filter(Boolean)
  const folders = [...new Set(names.map(n => n.split('/').slice(0, n.startsWith('spikes/rust-core/') ? CRATE_DEPTH : CRATE_DEPTH - 1).join('/')))]
  console.log(`${head}\n    ${folders.slice(0, SHOWN).join(', ')}${folders.length > SHOWN ? `, and ${folders.length - SHOWN} more` : ''}`)
}
console.log(`\nTo search: git bisect start ${short(red.head_sha)} ${short(green.head_sha)}`)
process.exit(1)

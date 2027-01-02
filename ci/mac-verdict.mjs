// rust-core-mac's verdict (brief 28 row 10, 2 Jan): which of this run's
// macOS jobs ran and passed, failed, or were dropped with no machine. Fails
// on a failed Mac job, and when no Mac job has run in this night and the
// three nights before it. Writes a table to the step summary.
//   node ci/mac-verdict.mjs OWNER/REPO RUN_ID
import { appendFileSync } from 'node:fs'

const [repo, runId] = process.argv.slice(2)
const api = async path => {
  const r = await fetch(`https://api.github.com/repos/${repo}/${path}`, { headers: { authorization: `Bearer ${process.env.GH_TOKEN}`, accept: 'application/vnd.github+json' } })
  if (!r.ok) throw new Error(`${path}: ${r.status}`)
  return r.json()
}
const say = line => { console.log(line); if (process.env.GITHUB_STEP_SUMMARY) appendFileSync(process.env.GITHUB_STEP_SUMMARY, line + '\n') }

// A Mac job of a run: how it ended. "no machine": never given a runner.
async function macJobs(id) {
  const jobs = []
  for (let page = 1; ; page++) {
    const { jobs: some } = await api(`actions/runs/${id}/jobs?per_page=100&page=${page}`)
    jobs.push(...some)
    if (some.length < 100) break
  }
  return jobs.filter(j => j.labels.some(l => l.startsWith('macos'))).map(j => ({
    name: j.name,
    how: j.conclusion === 'success' ? 'passed' : j.conclusion === 'failure' && j.runner_name ? 'failed' : !j.runner_name ? 'no machine' : j.conclusion ?? j.status,
  }))
}

const here = await macJobs(runId)
say('### macOS jobs')
say('| job | how |')
say('|---|---|')
for (const j of here) say(`| ${j.name} | ${j.how} |`)
const failed = here.filter(j => j.how === 'failed')
const ran = here.some(j => j.how === 'passed' || j.how === 'failed')

// The three nights before: did any Mac job of theirs run?
const { workflow_runs: runs } = await api('actions/workflows/rust-core-mac.yml/runs?event=schedule&status=completed&per_page=3')
const before = []
for (const r of runs.filter(r => String(r.id) !== String(runId))) before.push((await macJobs(r.id)).some(j => j.how === 'passed' || j.how === 'failed'))
const nights = [ran, ...before]
say(`\nNights with a Mac that ran, newest first: ${nights.map(x => (x ? 'yes' : 'no')).join(', ')}`)

let bad = false
if (failed.length) { say(`**Failed on a Mac:** ${failed.map(j => j.name).join(', ')}`); bad = true }
if (nights.length >= 4 && nights.every(x => !x)) { say('**No Mac has run for four nights:** nothing shows the machines still agree across makers.'); bad = true }
if (!bad) say(here.some(j => j.how === 'no machine') ? 'Green: what ran passed; the rest got no machine from GitHub tonight.' : 'Green: every Mac job ran and passed.')
process.exitCode = bad ? 1 : 0

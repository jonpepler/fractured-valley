// Threads page. Shared memory needs the page to be cross-origin isolated;
// coi-serviceworker.js (loaded first by the HTML) arranges that on servers
// that cannot send the headers, such as GitHub Pages. The simulation itself
// runs in a Web Worker, because rayon's calling thread has to be able to
// block while it waits for the pool, and a page's main thread cannot.

declare global { interface Window { result?: unknown; error?: string; stage?: string } }

const out = document.getElementById('out')!
const params = new URLSearchParams(location.search)
const threads = Number(params.get('threads') ?? 4)
const nav = performance.getEntriesByType('navigation')[0] as PerformanceNavigationTiming | undefined

const show = (s: string) => { window.stage = s; out.textContent = s }

if (!crossOriginIsolated) {
  // coi-serviceworker.js and coi-again.js load the page again until it is; if
  // it never is, say so rather than wait for ever.
  show('not cross-origin isolated yet: waiting for the service worker to reload the page…')
  setTimeout(() => {
    window.error = `not cross-origin isolated; service worker ${navigator.serviceWorker?.controller ? 'in control' : 'not in control'}`
  }, 15_000)
} else {
  show(`cross-origin isolated; running with ${threads} workers…`)
  const worker = new Worker(new URL('./threads-worker.js', import.meta.url), { type: 'module' })
  worker.onmessage = ({ data }) => {
    if (data.stage) { show(data.stage); return }
    if (data.error) { window.error = data.error; out.textContent = `error: ${data.error}`; return }
    window.result = { ...data, crossOriginIsolated, navigationType: nav?.type, serviceWorker: !!navigator.serviceWorker?.controller }
    out.textContent = JSON.stringify(window.result, null, 2)
  }
  worker.onerror = e => { window.error = e.message; out.textContent = `worker error: ${e.message}` }
  worker.postMessage({ threads })
}

// Memory page: the fixed valley fire of fv-wasm's `probe::fire` on the
// threaded build in a Web Worker, the WebAssembly memory's size every 20
// ticks (see tests/memory.mjs). Query: metres, ticks, detail, threads.

declare global { interface Window { result?: unknown; error?: string } }

const out = document.getElementById('out')!
const params = new URLSearchParams(location.search)
const opts = { metres: Number(params.get('metres') ?? 100), ticks: Number(params.get('ticks') ?? 400), detail: Number(params.get('detail') ?? 1), threads: Number(params.get('threads') ?? 3) }

if (!crossOriginIsolated) {
  out.textContent = 'not cross-origin isolated yet: waiting for the service worker to reload the page…'
} else {
  out.textContent = `running ${JSON.stringify(opts)}…`
  const worker = new Worker(new URL('./memory-worker.js', import.meta.url), { type: 'module' })
  worker.onmessage = ({ data }) => {
    if (data.error) { window.error = data.error; out.textContent = `error: ${data.error}`; return }
    window.result = data
    out.textContent = JSON.stringify(data, null, 2)
  }
  worker.onerror = e => { window.error = e.message; out.textContent = `worker error: ${e.message}` }
  worker.postMessage(opts)
}

// The rest of coi-serviceworker.js's job (WO31, bug 51). It reloads the page
// once its worker is installed, but that load can still come before the worker
// is ready. The worker then takes over a page that isn't cross-origin isolated,
// and coi-serviceworker.js, seeing it in control, leaves it so: no shared
// memory, so no threads, until the visitor reloads. (3 of 200 first visits in
// Chromium on a busy machine.) So: whenever a worker controls a page that isn't
// isolated, load it again, at most three times a visit for a page that can't be
// isolated. This is the only thing that does so. `coiReloading` tells the page
// to wait for it.
//
// The loads are counted in the page's history entry, which a reload keeps and
// a new visit starts empty, and in sessionStorage: either will do if the other
// is blocked or doesn't last. With neither, the page runs without threads.
(() => {
  const MOST = 3
  // WebKit now and then drops a reload (2 in 100). Asking again too early would
  // cancel one that is only slow, and start it over.
  const DROPPED_MS = [12_000, 24_000]
  const KEY = 'coiAgain'
  const quiet = f => { try { return f() } catch { return undefined } }
  const inEntry = () => Number(quiet(() => history.state?.[KEY]) ?? 0)
  const inStorage = () => Number(quiet(() => sessionStorage.getItem(KEY)) ?? 0)
  const count = n => {
    quiet(() => history.replaceState({ ...history.state, [KEY]: n }, ''))
    quiet(() => sessionStorage.setItem(KEY, String(n)))
    return Math.max(inEntry(), inStorage()) === n
  }
  const reload = k => {
    window.coiReloading = true
    // (The same load asked for again, not another.)
    if (k < DROPPED_MS.length) setTimeout(() => reload(k + 1), DROPPED_MS[k])
    location.reload()
  }
  const again = () => {
    if (window.coiReloading) return
    // (A reload that starts in the worker's hands has used one up. Its count is
    // lost if coi-serviceworker.js was reloading too as it was written, and only
    // the history entry was there to keep it.)
    const n = Math.max(inEntry(), inStorage(), reloaded && held ? 1 : 0)
    if (n >= MOST || !count(n + 1)) return
    console.log('Reloading page: the COOP/COEP Service Worker took over a page that is not isolated.')
    reload(0)
  }
  // A new visit in this tab, not a reload: a fresh count.
  // (WebKit hasn't filled the entry in yet when this runs; the older
  // `performance.navigation` knows by then: 0 a visit, 1 a reload.)
  const type = quiet(() => performance.getEntriesByType('navigation')[0].type) ?? ['navigate', 'reload'][quiet(() => performance.navigation.type)]
  const visit = type === 'navigate', reloaded = type === 'reload'
  if (window.crossOriginIsolated && inEntry() > 0) count(0)
  if (window.crossOriginIsolated || visit) quiet(() => sessionStorage.removeItem(KEY))
  const sw = quiet(() => navigator.serviceWorker)
  if (window.crossOriginIsolated !== false || !sw) return
  const held = !!sw.controller
  if (held) again()
  else sw.addEventListener('controllerchange', again)
})()

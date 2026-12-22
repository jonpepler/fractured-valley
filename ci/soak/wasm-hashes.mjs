// WO31: the same scenarios on wasm32 (Node) as natively, hash for hash.
// usage: node ci/soak/wasm-hashes.mjs <pkg dir from wasm-bindgen --target nodejs> FROM TO [short] > wasm.tsv
// (the pkg dir needs a package.json saying {"type": "commonjs"}, as the repo root is ESM)
// then diff against: cargo run --release -p fv-soak -- seed-hashes FROM TO [short]
import { createRequire } from 'node:module'
import { resolve } from 'node:path'
const [pkg, from, to, short] = process.argv.slice(2)
const m = createRequire(import.meta.url)(resolve(pkg, 'fv_soak.js'))
process.stdout.write(m.wasm_seed_hashes(Number(from), Number(to), short === 'short'))

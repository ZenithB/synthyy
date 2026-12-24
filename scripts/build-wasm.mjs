// Builds the browser copies of the Rust devices, and guards against shipping a
// stale one: the hash of every source that feeds a module is stored beside it.
//   npm run velcro | npm run space   rebuild (needs: rustup target add wasm32-unknown-unknown)
//   node scripts/build-wasm.mjs --check   exit 1 if any sources changed since
import { createHash } from 'node:crypto'
import { execFileSync } from 'node:child_process'
import { copyFileSync, readFileSync, readdirSync, statSync, writeFileSync } from 'node:fs'
import { dirname, join } from 'node:path'
import { fileURLToPath } from 'node:url'

const MODULES = {
  velcro: ['crates/sf-dsp/src/inst/velcro', 'crates/velcro-wasm/src'],
  space: ['crates/sf-dsp/src/fx/space', 'crates/space-wasm/src'],
}
const root = join(dirname(fileURLToPath(import.meta.url)), '..')
const walk = d => readdirSync(d).sort().flatMap(f => { const p = join(d, f); return statSync(p).isDirectory() ? walk(p) : [p] })
const check = process.argv.includes('--check')
const only = process.argv.slice(2).filter(a => a in MODULES)
let stale = false
for (const [name, dirs] of Object.entries(MODULES)) {
  if (only.length && !only.includes(name)) continue
  const h = createHash('sha256')
  for (const d of dirs) for (const f of walk(join(root, d))) if (f.endsWith('.rs')) h.update(readFileSync(f, 'utf8').replace(/\r\n/g, '\n'))
  const hash = h.digest('hex')
  const stamp = join(root, `crates/${name}-wasm/built.sha256`)
  if (check) {
    let was = ''
    try { was = readFileSync(stamp, 'utf8').trim() } catch { /* never built */ }
    if (was !== hash) { console.error(`public/${name}.wasm is older than its Rust sources. Run: npm run ${name}`); stale = true }
    continue
  }
  execFileSync('cargo', ['build', '-q', '-p', `${name}-wasm`, '--release', '--target', 'wasm32-unknown-unknown'], {
    cwd: root, stdio: 'inherit', env: { ...process.env, CARGO_PROFILE_RELEASE_STRIP: 'symbols', RUSTFLAGS: '-C target-feature=+simd128' },
  })
  const out = join(root, `public/${name}.wasm`)
  copyFileSync(join(root, `target/wasm32-unknown-unknown/release/${name}_wasm.wasm`), out)
  writeFileSync(stamp, hash + '\n')
  console.log(`public/${name}.wasm ${(statSync(out).size / 1024).toFixed(0)} KB`)
}
if (stale) process.exit(1)

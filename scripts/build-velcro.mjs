// Builds public/velcro.wasm from the Rust synth, and guards against shipping
// a stale one: the hash of every source that feeds it is stored beside it.
//   npm run velcro          rebuild (needs: rustup target add wasm32-unknown-unknown)
//   node scripts/build-velcro.mjs --check   exit 1 if the sources changed since
import { createHash } from 'node:crypto'
import { execFileSync } from 'node:child_process'
import { copyFileSync, readFileSync, readdirSync, statSync, writeFileSync } from 'node:fs'
import { dirname, join } from 'node:path'
import { fileURLToPath } from 'node:url'

const root = join(dirname(fileURLToPath(import.meta.url)), '..')
const walk = d => readdirSync(d).sort().flatMap(f => { const p = join(d, f); return statSync(p).isDirectory() ? walk(p) : [p] })
const h = createHash('sha256')
for (const d of ['crates/sf-dsp/src/inst/velcro', 'crates/velcro-wasm/src']) {
  for (const f of walk(join(root, d))) if (f.endsWith('.rs')) h.update(readFileSync(f, 'utf8').replace(/\r\n/g, '\n'))
}
const hash = h.digest('hex')
const stamp = join(root, 'crates/velcro-wasm/built.sha256')
if (process.argv.includes('--check')) {
  let was = ''
  try { was = readFileSync(stamp, 'utf8').trim() } catch { /* never built */ }
  if (was !== hash) { console.error('public/velcro.wasm is older than its Rust sources. Run: npm run velcro'); process.exit(1) }
} else {
  execFileSync('cargo', ['build', '-q', '-p', 'velcro-wasm', '--release', '--target', 'wasm32-unknown-unknown'], {
    cwd: root, stdio: 'inherit', env: { ...process.env, CARGO_PROFILE_RELEASE_STRIP: 'symbols', RUSTFLAGS: '-C target-feature=+simd128' },
  })
  copyFileSync(join(root, 'target/wasm32-unknown-unknown/release/velcro_wasm.wasm'), join(root, 'public/velcro.wasm'))
  writeFileSync(stamp, hash + '\n')
  console.log(`public/velcro.wasm ${(statSync(join(root, 'public/velcro.wasm')).size / 1024).toFixed(0)} KB`)
}

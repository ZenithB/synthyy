// Renders every Velcro factory preset (and random ones) through the real
// public/velcro.wasm and reports level, silence, stuck notes and speed.
//   node scripts/check-velcro.mjs
import { rolldown } from 'rolldown'
import { readFileSync } from 'node:fs'
import { mkdtemp, writeFile, rm } from 'node:fs/promises'
import { tmpdir } from 'node:os'
import { join, dirname } from 'node:path'
import { fileURLToPath, pathToFileURL } from 'node:url'
const root = join(dirname(fileURLToPath(import.meta.url)), '..')
const b = await rolldown({ input: join(root, 'src/audio/velcro/presets.ts'), logLevel: 'silent' })
const { output } = await b.generate({ format: 'esm' }); await b.close()
const tmp = await mkdtemp(join(tmpdir(), 'vp-')); await writeFile(join(tmp, 'p.mjs'), output[0].code)
const { VELCRO_PRESETS, randomPreset, validateVelcroPresets } = await import(pathToFileURL(join(tmp, 'p.mjs')).href); await rm(tmp, { recursive: true, force: true })
const mod = new WebAssembly.Module(readFileSync(join(root, 'public/velcro.wasm')))
const SR = 48000
const bad = []
const problems = validateVelcroPresets?.()
if (problems?.length) bad.push(...[problems].flat())
function render(p, notes, secs, off) {
  const x = new WebAssembly.Instance(mod, {}).exports, h = x.create(), sp = x.alloc(65536)
  const str = (s, at) => { new Uint8Array(x.memory.buffer, at, s.length).set([...s].map(c => c.charCodeAt(0))); return s.length }
  x.set_tempo(h, 120)
  for (const [k, v] of Object.entries(p.params)) x.set_param(h, sp, str(k, sp), v)
  for (const [k, v] of Object.entries(p.data ?? {})) x.set_data(h, sp, str(k, sp), sp + 256, str(v, sp + 256))
  x.prepare(h, SR)
  let peak = 0, sum = 0, tail = 0, nan = 0, n = 0
  const t0 = performance.now(), total = secs * SR
  notes.forEach(k => x.note_on(h, k, 0.8))
  for (let f = 0; f < total; f += 128) {
    if (f >= off * SR && f < off * SR + 128) notes.forEach(k => x.note_off(h, k))
    x.process(h, 128)
    for (const q of [x.left(h), x.right(h)]) for (const v of new Float32Array(x.memory.buffer, q, 128)) {
      if (!Number.isFinite(v)) nan++
      const a = Math.abs(v); if (a > peak) peak = a
      if (f < off * SR) { sum += v * v; n++ } else if (f > total - SR * 0.25 && a > tail) tail = a
    }
  }
  return { peak, rms: Math.sqrt(sum / n), tail, nan, load: (performance.now() - t0) / (secs * 1000) }
}
const d = v => (v > 0 ? (20 * Math.log10(v)).toFixed(1) : '-inf')
const rows = [...VELCRO_PRESETS, ...[1, 2, 3, 4, 5, 6].map(s => ({ name: `Random ${s}`, ...randomPreset(s) }))]
for (const p of rows) {
  const one = render(p, [p.cat === 'Bass' ? 36 : 60], 3, 1), ch = render(p, [48, 55, 60, 64], 2, 1.2)
  const flag = []
  if (one.nan || ch.nan) flag.push('NaN'); if (one.rms < 0.003) flag.push('SILENT'); if (one.peak > 0.9) flag.push('HOT NOTE'); if (ch.peak > 1.6) flag.push('HOT CHORD'); if (ch.load > 0.5) flag.push('SLOW')
  if (flag.length) bad.push(`${p.name}: ${flag}`)
  console.log(`${(p.name ?? '').padEnd(22)} note ${d(one.peak).padStart(6)} pk ${d(one.rms).padStart(6)} rms | chord ${d(ch.peak).padStart(6)} pk | tail ${d(one.tail).padStart(6)} | load ${(ch.load * 100).toFixed(0)}% ${flag.join(' ')}`)
}
console.log(bad.length ? `\nPROBLEMS\n${bad.join('\n')}` : '\nall presets OK')
process.exitCode = bad.length ? 1 : 0

// Multisample import: SFZ text → zones, and loose files → zones by file name.

import { importSampleFile, looksLikeAudio } from '../samples'
import { mutate, patchInstParams, setInstData, setInstLayer } from '../../state/doc'
import { OSC_NAMES, OSC_TYPES, vOscSlot, vSlotKey } from './params'

export const MAX_ZONES = 16
export type Zone = { sample: string; root: number; lo: number; hi: number; vlo: number; vhi: number }

const SEMI: Record<string, number> = { c: 0, d: 2, e: 4, f: 5, g: 7, a: 9, b: 11 }
const clampN = (v: number) => Math.max(0, Math.min(127, Math.round(v)))
function noteNum(s: string): number | null {
  const t = s.trim()
  if (/^-?\d+$/.test(t)) return +t
  const m = /^([a-g])([#b]?)(-?\d+)$/i.exec(t)
  return m ? SEMI[m[1].toLowerCase()] + (m[2] === '#' ? 1 : m[2] ? -1 : 0) + (+m[3] + 1) * 12 : null
}

/** Drop zones down to the limit: softer velocity layers go first, then keys are thinned; what stays is widened over the gaps. */
function thin(zones: Zone[]): Zone[] {
  if (zones.length <= MAX_ZONES) return zones
  const top = new Map<string, Zone>()
  for (const z of zones) { const k = `${z.lo}-${z.hi}`, c = top.get(k); if (!c || z.vhi > c.vhi) top.set(k, z) }
  let out = [...top.values()].sort((a, b) => a.lo - b.lo || a.root - b.root)
  if (out.length > MAX_ZONES) { const n = out.length; out = Array.from({ length: MAX_ZONES }, (_, i) => out[Math.round(i * (n - 1) / (MAX_ZONES - 1))]) }
  return spreadKeys(out.map(z => ({ ...z, vlo: 0, vhi: 127 })), zones.reduce((m, z) => Math.min(m, z.lo), 127), zones.reduce((m, z) => Math.max(m, z.hi), 0))
}

/** Split the keyboard halfway between neighbouring roots. */
function spreadKeys(zones: Zone[], lo = 0, hi = 127): Zone[] {
  const roots = [...new Set(zones.map(z => z.root))].sort((a, b) => a - b)
  return zones.map(z => {
    const i = roots.indexOf(z.root)
    return {
      ...z,
      lo: i ? Math.floor((roots[i - 1] + z.root) / 2) + 1 : Math.min(lo, z.root),
      hi: i < roots.length - 1 ? Math.floor((z.root + roots[i + 1]) / 2) : Math.max(hi, z.root),
    }
  })
}

export function sfzToZones(text: string): Zone[] {
  const src = text.replace(/\/\*[\s\S]*?\*\//g, ' ').replace(/\/\/.*$/gm, '')
  const scope: Record<string, Record<string, string>> = { control: {}, global: {}, master: {}, group: {} }
  const zones: Zone[] = []
  const parts = src.split(/<(\w+)>/)
  for (let i = 1; i < parts.length; i += 2) {
    const head = parts[i].toLowerCase(), ops: Record<string, string> = {}
    for (const line of parts[i + 1].split(/\r?\n/))
      for (const m of line.matchAll(/([A-Za-z_]\w*)=(.*?)(?=\s+[A-Za-z_]\w*=|\s*$)/g)) ops[m[1].toLowerCase()] = m[2].trim()
    if (head !== 'region') {
      if (head === 'global') { scope.master = {}; scope.group = {} }
      if (head === 'master') scope.group = {}
      if (head in scope) scope[head] = head === 'control' ? { ...scope.control, ...ops } : ops
      continue
    }
    const o: Record<string, string> = { ...scope.global, ...scope.master, ...scope.group, ...ops }
    if (!o.sample || o.sample.startsWith('*') || /^release/.test(o.trigger ?? '')) continue
    const num = (k: string) => (o[k] === undefined ? null : noteNum(o[k]))
    const key = num('key')
    const root = num('pitch_keycenter') ?? key ?? 60
    // negative hikey is the format's way to say "no keys"
    const lo = num('lokey') ?? key ?? 0, hi = num('hikey') ?? key ?? 127
    if (hi < 0) continue
    const vel = (k: string, d: number) => { const v = parseInt(o[k] ?? ''); return Number.isFinite(v) ? v : d }
    const [vlo, vhi] = [clampN(vel('lovel', 0)), clampN(vel('hivel', 127))]
    zones.push({
      sample: ((scope.control.default_path ?? '') + o.sample).replace(/\\/g, '/'),
      root: clampN(root), lo: clampN(Math.min(lo, hi)), hi: clampN(Math.max(lo, hi)), vlo: Math.min(vlo, vhi), vhi: Math.max(vlo, vhi),
    })
  }
  return thin(zones)
}

/** Root note in a file name: "Piano C3", "pad_F#2", "bass-Bb1", else a MIDI number ("key 60"). */
export function rootFromName(file: string): number | null {
  const s = file.replace(/^.*[\\/]/, '').replace(/\.[^.]+$/, '')
  const notes = [...s.matchAll(/(?<![A-Za-z])([A-Ga-g])([#b♯♭s]?)(-[12]|\d)(?!\d)/g)]
  if (notes.length) {
    const m = notes[notes.length - 1]
    const n = noteNum(m[1] + (/[#♯s]/.test(m[2]) ? '#' : m[2] ? 'b' : '') + m[3])
    if (n !== null && n >= 0 && n <= 127) return n
  }
  const nums = [...s.matchAll(/(?<!\d)(\d{2,3})(?!\d)/g)].map(m => +m[1]).filter(n => n >= 12 && n <= 127)
  return nums.length ? nums[nums.length - 1] : null
}

/** Zones from file names alone: keys split between roots, files sharing a root become velocity layers (name order). */
export function zonesFromNames(names: string[]): Zone[] {
  const sorted = [...names].sort((a, b) => a.localeCompare(b, undefined, { numeric: true }))
  let next = 60
  const zones = sorted.map(sample => ({ sample, root: rootFromName(sample) ?? next++, lo: 0, hi: 127, vlo: 0, vhi: 127 }))
  const byRoot = new Map<number, Zone[]>()
  for (const z of zones) byRoot.set(z.root, [...(byRoot.get(z.root) ?? []), z])
  byRoot.forEach(l => l.forEach((z, i) => { z.vlo = Math.floor(i * 128 / l.length); z.vhi = Math.floor((i + 1) * 128 / l.length) - 1 }))
  return thin(spreadKeys(zones))
}

export const zonesToData = (z: Zone[]) => z.map((q, i) => [i, q.root, q.lo, q.hi, q.vlo, q.vhi].join(',')).join(';')

/** Import audio files (and an optional .sfz) into an oscillator's zones, in one undo step. */
export async function loadMultisample(trackId: string, osc: number, files: File[]): Promise<{ zones: number; missing: string[] }> {
  const audio = files.filter(looksLikeAudio), sfz = files.find(f => /\.sfz$/i.test(f.name))
  const base = (p: string) => p.replace(/^.*[\\/]/, '').toLowerCase()
  const zones = sfz ? sfzToZones(await sfz.text()) : zonesFromNames(audio.map(f => f.name))
  const missing: string[] = []
  const ids = new Map<string, { id: string; name: string } | null>()
  const good: { z: Zone; s: { id: string; name: string } }[] = []
  for (const z of zones) {
    const k = base(z.sample)
    if (!ids.has(k)) {
      const f = audio.find(q => q.name.toLowerCase() === k)
      const s = f ? await importSampleFile(f, 'Multisamples').catch(() => null) : null
      ids.set(k, s)
      if (!s) missing.push(z.sample)
    }
    const s = ids.get(k)
    if (s) good.push({ z, s })
  }
  if (!good.length) return { zones: 0, missing }
  mutate('Load multisample', () => {
    for (let i = 0; i < MAX_ZONES; i++) setInstLayer(trackId, vSlotKey(vOscSlot(osc, i)), good[i]?.s.id ?? null, good[i]?.s.name)
    setInstData(trackId, `ms${osc}`, zonesToData(good.map(g => g.z)))
    patchInstParams(trackId, { [`${OSC_NAMES[osc].toLowerCase()}_type`]: OSC_TYPES.indexOf('Multisample'), [`${OSC_NAMES[osc].toLowerCase()}_on`]: 1 })
  })
  return { zones: good.length, missing }
}

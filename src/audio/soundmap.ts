// Sound map: describe every library sample by a few audible features and
// place it on a 2D map — left→right short→long, bottom→top dark→bright — so
// a big library can be browsed by ear-shape instead of by name. "Find
// similar" ranks samples by distance in the same feature space.
//
// Features (pure functions of the PCM, computed once per sample id and cached
// in localStorage): duration, spectral centroid (brightness, averaged over a
// few FFT frames around the loudest part), attack time (to 90 % of peak),
// and pitch (YIN; 0 = unpitched).

import { detectPitch, peakOf, Pcm } from './grabdsp'
import { samplePcm } from './bank'
import { listSamples } from './samples'

export type Feat = { dur: number; centroid: number; attack: number; pitch: number }

const KEY = 'sf-sound-features-v1'
const cache = new Map<string, Feat>(Object.entries((() => {
  try { return JSON.parse(localStorage.getItem(KEY) || '{}') as Record<string, Feat> } catch { return {} }
})()))
let saveTimer = 0
function persist() {
  clearTimeout(saveTimer)
  saveTimer = window.setTimeout(() => {
    try { localStorage.setItem(KEY, JSON.stringify(Object.fromEntries(cache))) } catch { /* quota: memory only */ }
  }, 500)
}
export const cachedFeat = (id: string) => cache.get(id)

/** In-place radix-2 FFT (re, im of length 2^k). */
function fft(re: Float64Array, im: Float64Array) {
  const n = re.length
  for (let i = 1, j = 0; i < n; i++) {
    let bit = n >> 1
    for (; j & bit; bit >>= 1) j ^= bit
    j ^= bit
    if (i < j) { [re[i], re[j]] = [re[j], re[i]]; [im[i], im[j]] = [im[j], im[i]] }
  }
  for (let len = 2; len <= n; len <<= 1) {
    const ang = (-2 * Math.PI) / len
    const wr = Math.cos(ang), wi = Math.sin(ang)
    for (let i = 0; i < n; i += len) {
      let cr = 1, ci = 0
      for (let k = 0; k < len / 2; k++) {
        const a = i + k, b = a + len / 2
        const xr = re[b] * cr - im[b] * ci, xi = re[b] * ci + im[b] * cr
        re[b] = re[a] - xr; im[b] = im[a] - xi
        re[a] += xr; im[a] += xi
        const t = cr * wr - ci * wi; ci = cr * wi + ci * wr; cr = t
      }
    }
  }
}

export function features(pcm: Pcm): Feat {
  const { channels: ch, sampleRate: sr } = pcm
  const n = ch[0]?.length ?? 0
  const mono = new Float32Array(n)
  for (const c of ch) for (let i = 0; i < n; i++) mono[i] += c[i] / ch.length
  // attack: first sample reaching 90 % of the peak
  const pk = peakOf([mono])
  let at = 0
  for (; at < n; at++) if (Math.abs(mono[at]) >= pk * 0.9) break
  // centroid over up to 4 Hann-windowed 2048 frames from the attack on
  const N = 2048
  const re = new Float64Array(N), im = new Float64Array(N)
  let num = 0, den = 0
  for (let f = 0; f < 4; f++) {
    const off = at + f * (N >> 1)
    if (off + N > n && f > 0) break
    re.fill(0); im.fill(0)
    for (let i = 0; i < N && off + i < n; i++) re[i] = mono[off + i] * (0.5 - 0.5 * Math.cos((2 * Math.PI * i) / (N - 1)))
    fft(re, im)
    for (let k = 1; k < N / 2; k++) {
      const m = Math.hypot(re[k], im[k])
      num += m * (k * sr) / N
      den += m
    }
  }
  return {
    dur: n / sr,
    centroid: den > 0 ? num / den : 0,
    attack: at / sr,
    pitch: n / sr <= 4 ? detectPitch(pcm) : 0,
  }
}

/** Features for `ids`, computing (and caching) the missing ones. */
export async function ensureFeatures(ids: string[], onProgress?: (done: number, total: number) => void): Promise<void> {
  const todo = ids.filter(id => !cache.has(id))
  for (let i = 0; i < todo.length; i++) {
    const pcm = await samplePcm(todo[i]).catch(() => null)
    if (pcm && pcm.channels[0]?.length) cache.set(todo[i], features(pcm))
    onProgress?.(i + 1, todo.length)
    if (i % 8 === 7) await new Promise(r => setTimeout(r, 0))   // keep the UI responsive
  }
  if (todo.length) persist()
}

/** Map position of a feature set, both axes 0..1 (log scales). */
export function mapXY(f: Feat): { x: number; y: number } {
  const lx = (Math.log10(Math.max(0.02, Math.min(10, f.dur))) - Math.log10(0.02)) / (Math.log10(10) - Math.log10(0.02))
  const ly = (Math.log10(Math.max(100, Math.min(12000, f.centroid || 100))) - 2) / (Math.log10(12000) - 2)
  return { x: lx, y: ly }
}

function vec(f: Feat): number[] {
  const { x, y } = mapXY(f)
  return [x * 1.2, y * 1.5, Math.min(1, f.attack / 0.1) * 0.6, f.pitch > 0 ? 0.3 : 0]
}

/** The `k` library samples closest to `id` (needs its features cached). */
export function similarTo(id: string, k = 8): { id: string; name: string; d: number }[] {
  const f = cache.get(id)
  if (!f) return []
  const a = vec(f)
  return listSamples()
    .filter(s => s.id !== id && cache.has(s.id))
    .map(s => {
      const b = vec(cache.get(s.id)!)
      return { id: s.id, name: s.name, d: Math.hypot(...a.map((v, i) => v - b[i])) }
    })
    .sort((p, q) => p.d - q.d)
    .slice(0, k)
}

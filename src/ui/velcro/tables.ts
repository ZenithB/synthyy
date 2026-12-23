// The factory tables as pictures, for the display while no voice sounds. The
// formulas mirror crates/sf-dsp inst/velcro/tables.rs (which owns the sound);
// the monitor's waveform, warps included, takes over once a note plays.

import { FILTERS } from '../../audio/velcro/params'

export const FRAME = 128
const TAU = Math.PI * 2
const mix = (a: number, b: number, t: number) => a + (b - a) * t
const fract = (x: number) => x - Math.floor(x)
const peak = (h: number, c: number, w: number) => Math.exp(-(((h - c) / w) ** 2))
const sin = (p: number) => Math.sin(TAU * p)
const cl01 = (x: number) => Math.min(1, Math.max(0, x))
/** Same hash as the DSP, so random-looking tables look like they sound. */
function hash01(a: number, b: number) {
  let x = (Math.imul(a, 0x9e3779b1) ^ Math.imul(b, 0x85ebca77)) >>> 0
  x = Math.imul(x ^ (x >>> 15), 0x2c1b3c6d) >>> 0
  x = Math.imul(x ^ (x >>> 12), 0x297a2d39) >>> 0
  return ((x ^ (x >>> 15)) >>> 8) / 16777216
}
const VOW = [[730, 1090, 2440], [530, 1840, 2480], [270, 2290, 3010], [570, 840, 2410], [300, 870, 2240]]
const vow = (hz: number, m: number) => {
  const p = m * 3.999, i = Math.floor(p)
  return VOW[i].reduce((s, c0, f) => { const c = mix(c0, VOW[i + 1][f], p - i); return s + peak(hz, c, 60 + c * 0.09) * [1, 0.6, 0.35][f] }, 0.02)
}
const BAR = [1, 2, 3, 4, 6, 8, 10, 12, 16]
const BELL: Record<number, number> = { 2: 0.7, 4: 1, 5: 0.8, 6: 0.6, 8: 0.7, 11: 0.5, 15: 0.45, 19: 0.4, 25: 0.33, 32: 0.28, 41: 0.22, 53: 0.18 }
const SPECTRAL = [0, 1, 4, 5, 6, 7, 8, 14, 15, 16, 17, 19, 20]

/** [amplitude, phase in cycles] of harmonic h. */
function partial(id: number, m: number, h: number): [number, number] {
  const odd = h % 2 === 1
  switch (id) {
    case 0: {
      const b = (w: number) => w === 0 ? +(h === 1) : w === 1 ? (odd ? 0.81 / (h * h) * (h % 4 === 1 ? 1 : -1) : 0) : w === 2 ? 0.6 / h : odd ? 1 / h : 0
      const p = Math.min(2.9999, m * 3), i = Math.floor(p)
      return [mix(b(i), b(i + 1), m >= 1 ? 1 : p - i), 0]
    }
    case 1: return [[[2, 1], [3, 0.9], [5, 0.8], [8, 0.7]].reduce((s, [k, w], j) => h % k ? s : s + cl01(m * 4 - j) * w * k / h * 0.7 * (j % 2 ? 1 : -1), 1 / h), 0]
    case 4: { const c = 1 + 40 * m * m; return [+(h === 1) * 0.5 + peak(h, c, 1 + c * 0.18), 0] }
    case 5: return [h === 1 ? 1 : odd ? (1 - m) / h : m * 1.3 / h, 0]
    case 6: return [vow(h * 110, m) / h ** 0.35, 0]
    case 7: { const j = BAR.indexOf(h); return [j < 0 ? 0 : (0.5 + 0.5 * Math.cos(TAU * (m * 1.7 - j * 0.17))) * (j < 2 ? 1 : 0.75), 0] }
    case 8: return [(BELL[h] ?? 0) * Math.exp(-(1 - m) * h * 0.12) + +(h === 1) * 0.35, hash01(h, 8)]
    case 14: { const p = m * 4, i = Math.floor(p), r = (s: number) => hash01(h, 100 + s) ** 3; return [mix(r(i), r(i + 1), p - i) / Math.sqrt(h) * Math.exp(-h / 260), hash01(h, 99)] }
    case 15: return [Math.cos(Math.PI * h * (0.02 + m * 0.48)) ** 2 / h ** 0.75, 0]
    case 16: return [h ** -(3 - 2.65 * m), 0]
    case 17: { const c = 2 * 40 ** m; return [(h < c ? 1 / h : (c / h) ** 3 / h) + 1.4 * peak(h, c, 0.6 + c * 0.07) / Math.sqrt(c), 0] }
    case 19: return [((h & (h - 1)) === 0 || h % 6 === 0 || h === 3 ? 1 : 0.12) * (vow(h * 180, 1 - m) + 0.1 * m) / h ** 0.3, hash01(h, 19)]
    default: { const j = (h * (1 + 0.35 * m)) ** 0.62; return [Math.max(0, 1 - 2 * Math.abs(j - Math.round(j))) ** 4 / h ** (0.9 - 0.5 * m), hash01(h, 20)] }
  }
}
/** Tables the DSP defines by waveform; x = phase 0..1. */
function wave(id: number, m: number, x: number): number {
  switch (id) {
    case 2: return x < 0.5 - 0.47 * m ? 1 : -1
    case 3: return 1 - 2 * fract(x * (1 + 7 * m))
    case 9: { const p = 1 + m * 11, a = Math.floor(p); return mix(sin(x + 0.35 * sin(a * x)), sin(x + 0.35 * sin((a + 1) * x)), p - a) }
    case 10: return sin(x + 1.3 * m * m * sin(2 * x) + 0.12 * m * sin(x))
    case 11: { const k = 0.5 - 0.47 * m; return -Math.cos(TAU * (x < k ? 0.5 * x / k : 0.5 + 0.5 * (x - k) / (1 - k))) }
    case 12: return Math.sin(sin(x) * Math.PI * (0.5 + 3.5 * m) + m * 0.6) - Math.sin(m * 0.6)
    case 13: { const q = 1 + 15 * (1 - m) ** 2; return Math.round(sin(x) * q + 0.001) / q + 0.15 * m * Math.sign(sin(x * 16)) * sin(x) }
    case 18: { const a = Math.floor(x * 256), k = 1 + m * 30, v = (q: number) => ((a ^ ((a * q) >> 2)) & 255) / 127.5 - 1; return mix(v(Math.floor(k)), v(Math.floor(k) + 1), fract(k)) }
    case 21: { const j = Math.floor(x * 16) % 16; return Math.floor(fract((hash01(j, 21) + m) * 2) * 4) / 1.5 - 1 + (j < 8 ? 0.5 : -0.5) }
    case 22: return sin((1 + 15 * m) * x ** (1 + 1.5 * m)) * (m > 0 ? (1 - x) ** (0.4 * m) : 1)
    default: { const f = 2 + 10 * (0.5 - 0.5 * Math.cos(Math.PI * m)), g = sin(x + 0.22 * sin(x * 2) * (1 + 2 * m)), w = 0.5 - 0.5 * Math.cos(TAU * x); return Math.tanh(1.8 * g + 1.6 * w * sin(f * x) * (0.4 + m)) }
  }
}
const SIN = Float32Array.from({ length: 1024 }, (_, i) => Math.sin(TAU * i / 1024))
function raw(id: number, m: number): number[] {
  if (!SPECTRAL.includes(id)) return Array.from({ length: FRAME }, (_, i) => wave(id, m, i / FRAME))
  const out = new Array<number>(FRAME).fill(0)
  for (let h = 1; h <= 60; h++) {
    const [a, ph] = partial(id, m, h)
    if (Math.abs(a) > 1e-4) for (let i = 0; i < FRAME; i++) out[i] += a * SIN[(h * i * 8 + Math.round(ph * 1024)) & 1023]
  }
  return out
}

const cache = new Map<number, Float32Array[]>()
export const PREVIEW_FRAMES = 32
/** Normalised frames across the table, first to last position. */
export function previewFrames(table: number): Float32Array[] {
  let f = cache.get(table)
  if (!f) {
    f = Array.from({ length: PREVIEW_FRAMES }, (_, i) => norm(raw(table, i / (PREVIEW_FRAMES - 1))))
    cache.set(table, f)
  }
  return f
}
function norm(a: number[]) {
  const m = Math.max(1e-6, ...a.map(Math.abs))
  return Float32Array.from(a, v => v / m)
}

const custom = new WeakMap<AudioBuffer, { n: number; f: Float32Array[] }>()
/** Frames of a Custom table: `cycles` × 2048 samples. */
export function customFrames(buf: AudioBuffer, cycles: number): Float32Array[] {
  const n = Math.max(1, Math.min(cycles || 256, Math.floor(buf.length / 2048) || 1))
  const hit = custom.get(buf)
  if (hit?.n === n) return hit.f
  const d = buf.getChannelData(0), k = Math.min(PREVIEW_FRAMES, n)
  const f = Array.from({ length: k }, (_, i) => {
    const at = Math.round(i / Math.max(1, k - 1) * (n - 1)) * 2048
    return Float32Array.from({ length: FRAME }, (_, j) => d[at + j * 16] ?? 0)
  })
  custom.set(buf, { n, f })
  return f
}

/** Rough response (dB, `n` points, 20 Hz–20 kHz) until the DSP reports its own. */
export function previewResponse(type: number, cut: number, res: number, vr: number, n = 128): Float32Array {
  const name = FILTERS[type] ?? '', out = new Float32Array(n)
  const f2 = 20 * Math.pow(1000, vr)
  const slope = +(/ (6|12|18|24)$/.exec(name)?.[1] ?? (/Ladder|Gallic|Zero/.test(name) ? 24 : 12))
  const one = (kind: string, f: number, fc: number, order: number) => {
    const x = f / fc, q = 0.6 + res * res * 14
    const den = Math.sqrt((1 - x * x) ** 2 + (x / q) ** 2)
    const extra = 1 / Math.pow(1 + x * x, Math.max(0, order - 2) / 2)
    if (kind === 'LP') return order < 2 ? 1 / Math.sqrt(1 + x * x) : extra / den
    if (kind === 'HP') return order < 2 ? x / Math.sqrt(1 + x * x) : x * x / den / Math.pow(1 + 1 / (x * x), Math.max(0, order - 2) / 2)
    if (kind === 'BP') return Math.pow((x / q) / den, order > 2 ? 2 : 1)
    if (kind === 'Peak') return 1 + 3 * res * (x / q) / den + (x / q) / den
    if (kind === 'Notch') return Math.abs(1 - x * x) / Math.sqrt((1 - x * x) ** 2 + (x * 1.2) ** 2)
    return 1
  }
  for (let i = 0; i < n; i++) {
    const f = 20 * Math.pow(1000, i / (n - 1))
    let m = 1
    const dual = /^(LP|HP|BP|Peak|Notch)\+(LP|HP|BP|Peak|Notch)$/.exec(name)
    const kind = /(LP|HP|BP|Peak|Notch)/.exec(name)?.[1]
    if (dual) m = one(dual[1], f, cut, 2) * one(dual[2], f, f2, 2)
    else if (/^(Comb|Flange|Phase|Dist Comb)|^Combs|^Allpasses/.test(name)) m = 1 + (0.3 + res * 0.65) * Math.cos(TAU * f / cut) * (kind === 'LP' ? 1 / (1 + f / f2 / 20) : 1)
    else if (name.startsWith('Low EQ')) m = Math.pow(10, (vr * 2 - 1) * 0.9 / (1 + (f / cut) ** 2))
    else if (name.startsWith('High EQ')) m = Math.pow(10, (vr * 2 - 1) * 0.9 / (1 + (cut / f) ** 2))
    else if (name.startsWith('Band EQ')) m = Math.pow(10, (vr * 2 - 1) * 0.9 * peak(Math.log2(f), Math.log2(cut), 1.6 - res))
    else if (name.startsWith('Vowel')) m = 0.05 + [1, 2.3, 4.1].reduce((s, r) => s + peak(Math.log2(f), Math.log2(cut * r), 0.3), 0)
    else if (name === 'Band Reject') m = one('Notch', f, cut, 2)
    else if (name.startsWith('Morph')) { const [a, b, c] = name.slice(6).split('-'); m = vr < 0.5 ? mix(one(a, f, cut, 2), one(b, f, cut, 2), vr * 2) : mix(one(b, f, cut, 2), one(c ?? b, f, cut, 2), vr * 2 - 1) }
    else if (kind) m = one(kind, f, cut, slope / 6)
    else if (/Ladder|Add Bass|Multimode|Buzz|DJ/.test(name)) m = one('LP', f, cut, 4)
    out[i] = Math.max(-60, 20 * Math.log10(Math.max(1e-4, m)))
  }
  return out
}

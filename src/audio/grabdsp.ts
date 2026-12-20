// Pure DSP for Grab and the Bank editor — no Web Audio, no engine, no DOM, so
// both engines (browser and desktop) and the unit checks share it exactly.
//
//   findHit      Smart trim: the last COMPLETE hit in a retroactive window
//   trimSilence  Strip leading/trailing silence (Raw grabs)
//   barWindow    Cut the last N whole bars, aligned to the transport
//   detectPitch  YIN fundamental (30 Hz – 2 kHz: kicks and 808s included)
//   findOnsets   Transient positions (Chop)
//   applyEdit    The editor's non-destructive edit list, rendered to PCM

export type Pcm = { channels: Float32Array[]; sampleRate: number }

const dbToLin = (db: number) => Math.pow(10, db / 20)

/** Peak of |x| across channels. */
export function peakOf(ch: Float32Array[]): number {
  let p = 0
  for (const c of ch) for (let i = 0; i < c.length; i++) { const v = Math.abs(c[i]); if (v > p) p = v }
  return p
}

/** Per-hop peak envelope of the louder channel. */
function envelope(ch: Float32Array[], hop: number): Float32Array {
  const n = ch[0]?.length ?? 0
  const hops = Math.ceil(n / hop)
  const env = new Float32Array(hops)
  for (let h = 0; h < hops; h++) {
    let p = 0
    const end = Math.min(n, (h + 1) * hop)
    for (const c of ch) for (let i = h * hop; i < end; i++) { const v = Math.abs(c[i]); if (v > p) p = v }
    env[h] = p
  }
  return env
}

function percentile(a: Float32Array, q: number): number {
  if (!a.length) return 0
  const s = Float32Array.from(a).sort()
  return s[Math.min(s.length - 1, Math.floor(q * s.length))]
}

function slice(ch: Float32Array[], a: number, b: number): Float32Array[] {
  return ch.map(c => c.slice(a, b))
}

/**
 * Transient positions (sample indices). Energy-based: an onset is where the
 * fast envelope jumps well above the slow one and clears both the noise floor
 * and a level relative to the loudest moment. 40 ms refractory.
 */
export function findOnsets(ch: Float32Array[], sr: number, sensitivity = 0.5): number[] {
  const hop = Math.max(16, Math.round(sr * 0.0015))
  const env = envelope(ch, hop)
  if (!env.length) return []
  const peak = env.reduce((m, v) => (v > m ? v : m), 0)
  if (peak <= 1e-6) return []
  const floor = Math.max(1e-5, percentile(env, 0.1))
  const ratio = 2.6 - 1.4 * sensitivity          // jump needed over the slow env
  const minLevel = Math.max(floor * 4, peak * dbToLin(-30 + 12 * (sensitivity - 0.5)))
  const slowHops = Math.max(4, Math.round(0.05 * sr / hop))
  const refractory = Math.round(0.04 * sr / hop)
  const out: number[] = []
  let slow = env[0]
  let last = -1e9
  for (let h = 1; h < env.length; h++) {
    const prevSlow = slow
    slow += (env[h] - slow) / slowHops
    if (h - last < refractory) continue
    if (env[h] >= minLevel && env[h] > prevSlow * ratio && env[h] > env[h - 1] * 1.2) {
      // walk back to where the rise started (within 6 ms)
      let s = h
      const back = Math.round(0.006 * sr / hop)
      while (s > 0 && h - s < back && env[s - 1] < env[s] * 0.7) s--
      out.push(s * hop)
      last = h
    }
  }
  return out
}

/** Where the sound in [a, b) has died away: last hop above `dbBelowPeak`
 *  under its own peak (and above the noise floor), plus a short safety tail. */
function tailEnd(ch: Float32Array[], sr: number, a: number, b: number, floor: number, dbBelowPeak = 60): number {
  const hop = Math.max(16, Math.round(sr * 0.0015))
  const seg = slice(ch, a, b)
  const env = envelope(seg, hop)
  const pk = env.reduce((m, v) => (v > m ? v : m), 0)
  const thr = Math.max(floor * 2, pk * dbToLin(-dbBelowPeak))
  let last = 0
  for (let h = 0; h < env.length; h++) if (env[h] > thr) last = h
  return Math.min(b, a + (last + 1) * hop + Math.round(0.01 * sr))
}

/** Cosine fades (in samples), in place. */
export function fadeEdges(ch: Float32Array[], fadeIn: number, fadeOut: number) {
  const n = ch[0]?.length ?? 0
  fadeIn = Math.min(fadeIn, n >> 1); fadeOut = Math.min(fadeOut, n >> 1)
  for (const c of ch) {
    for (let i = 0; i < fadeIn; i++) c[i] *= 0.5 - 0.5 * Math.cos((Math.PI * i) / fadeIn)
    for (let i = 0; i < fadeOut; i++) c[n - 1 - i] *= 0.5 - 0.5 * Math.cos((Math.PI * i) / fadeOut)
  }
}

export function normalize(ch: Float32Array[], targetDb = -1) {
  const p = peakOf(ch)
  if (p <= 1e-9) return
  const g = dbToLin(targetDb) / p
  for (const c of ch) for (let i = 0; i < c.length; i++) c[i] *= g
}

/** Below this peak a grab counts as silence (−70 dBFS). */
export const SILENT_PEAK = dbToLin(-70)

/**
 * Smart trim: the most recent COMPLETE hit in the window.
 * A hit runs from an onset to the next onset (or the end of the window). The
 * newest hit is often still ringing when you press Grab, so it is skipped when
 * it is clearly shorter than the hits before it — you get the last one you
 * actually heard in full. The result starts 2 ms before the transient (fade-in
 * 0.3 ms, so the click survives), ends where the tail falls 60 dB below its
 * peak (20 ms fade-out), is normalised to −1 dBFS and capped at 4 s.
 */
export function findHit(pcm: Pcm, maxSec = 4): Pcm | null {
  const { channels: ch, sampleRate: sr } = pcm
  const n = ch[0]?.length ?? 0
  if (!n || peakOf(ch) < SILENT_PEAK) return null
  const onsets = findOnsets(ch, sr)
  const env = envelope(ch, Math.max(16, Math.round(sr * 0.0015)))
  const floor = Math.max(1e-5, percentile(env, 0.1))
  let a: number, b: number
  if (!onsets.length) {
    // a sustained or very soft sound: take the trailing sound as a whole
    const t = trimSilence(pcm)
    if (!t) return null
    const len = Math.min(t.channels[0].length, Math.round(maxSec * sr))
    const out = slice(t.channels, t.channels[0].length - len, t.channels[0].length)
    fadeEdges(out, Math.round(0.002 * sr), Math.round(0.02 * sr))
    normalize(out)
    return { channels: out, sampleRate: sr }
  }
  const segs = onsets.map((o, i) => ({ a: o, b: i + 1 < onsets.length ? onsets[i + 1] : n }))
  const lens = segs.map(s => s.b - s.a).sort((x, y) => x - y)
  const typical = lens[Math.floor(lens.length / 2)]
  const minLen = Math.round(0.12 * sr)
  let pick = segs.length - 1
  // the newest hit was cut off by the button press: prefer the previous one
  if (pick > 0 && segs[pick].b === n && (segs[pick].b - segs[pick].a) < Math.max(minLen, 0.6 * typical)) pick--
  a = Math.max(0, segs[pick].a - Math.round(0.002 * sr))
  b = Math.min(segs[pick].b, a + Math.round(maxSec * sr))
  // the next onset may be a layered element of the same sound; keep the gap
  // to it only when the sound has really decayed before it
  b = tailEnd(ch, sr, a, b, floor)
  if (b - a < Math.round(0.005 * sr)) return null
  const out = slice(ch, a, b)
  fadeEdges(out, Math.max(1, Math.round(0.0003 * sr)), Math.min(Math.round(0.02 * sr), Math.round((b - a) * 0.1)))
  normalize(out)
  return { channels: out, sampleRate: sr }
}

/** Strip leading/trailing silence (−60 dB under the peak, or the floor). */
export function trimSilence(pcm: Pcm): Pcm | null {
  const { channels: ch, sampleRate: sr } = pcm
  const pk = peakOf(ch)
  if (pk < SILENT_PEAK) return null
  const thr = pk * dbToLin(-60)
  const n = ch[0].length
  let a = 0, b = n
  outerA: for (; a < n; a++) for (const c of ch) if (Math.abs(c[a]) > thr) break outerA
  outerB: for (; b > a; b--) for (const c of ch) if (Math.abs(c[b - 1]) > thr) break outerB
  a = Math.max(0, a - Math.round(0.002 * sr))
  b = Math.min(n, b + Math.round(0.01 * sr))
  const out = slice(ch, a, b)
  fadeEdges(out, Math.round(0.001 * sr), Math.round(0.01 * sr))
  return { channels: out, sampleRate: sr }
}

/**
 * The last `bars` whole bars that ended inside the window. `endTicks` is the
 * transport position of the window's last sample; bars are `barTicks` long.
 * Returns null when the window doesn't reach back far enough.
 */
export function barWindow(pcm: Pcm, endTicks: number, bpm: number, bars: number, barTicks: number): Pcm | null {
  const { channels: ch, sampleRate: sr } = pcm
  const n = ch[0]?.length ?? 0
  const ticksPerSample = (bpm / 60) * 96 / sr
  const lastBar = Math.floor(endTicks / barTicks) * barTicks
  const startTicks = lastBar - bars * barTicks
  if (startTicks < 0) return null
  const b = n - Math.round((endTicks - lastBar) / ticksPerSample)
  const a = b - Math.round((bars * barTicks) / ticksPerSample)
  if (a < 0 || b <= a) return null
  const out = slice(ch, a, b)
  fadeEdges(out, Math.round(0.0005 * sr), Math.round(0.0005 * sr))   // loop-safe, near-instant
  return { channels: out, sampleRate: sr }
}

/** YIN fundamental in Hz (0 = no clear pitch). Analyses up to 200 ms
 *  starting 10 ms after the start (past the click). */
export function detectPitch(pcm: Pcm): number {
  const { channels: ch, sampleRate: sr } = pcm
  const n = ch[0]?.length ?? 0
  const off = Math.min(n, Math.round(0.01 * sr))
  const len = Math.min(n - off, Math.round(0.2 * sr))
  if (len < Math.round(sr / 30) * 2) return 0
  const x = new Float32Array(len)
  for (const c of ch) for (let i = 0; i < len; i++) x[i] += c[off + i] / ch.length
  const minTau = Math.max(2, Math.floor(sr / 2000))
  const maxTau = Math.min(Math.floor(sr / 30), Math.floor(len / 2))
  const d = new Float32Array(maxTau + 1)
  const w = len - maxTau
  for (let tau = minTau; tau <= maxTau; tau++) {
    let s = 0
    for (let i = 0; i < w; i++) { const v = x[i] - x[i + tau]; s += v * v }
    d[tau] = s
  }
  let run = 0
  const cm = new Float32Array(maxTau + 1)
  for (let tau = minTau; tau <= maxTau; tau++) {
    run += d[tau]
    cm[tau] = run > 0 ? (d[tau] * (tau - minTau + 1)) / run : 1
  }
  let tau = -1
  for (let t = minTau + 1; t < maxTau; t++) {
    if (cm[t] < 0.15) { while (t + 1 < maxTau && cm[t + 1] < cm[t]) t++; tau = t; break }
  }
  if (tau < 0) {
    let best = 1, bt = -1
    for (let t = minTau; t <= maxTau; t++) if (cm[t] < best) { best = cm[t]; bt = t }
    if (best > 0.35) return 0
    tau = bt
  }
  // parabolic interpolation around the dip
  const y0 = cm[tau - 1] ?? cm[tau], y1 = cm[tau], y2 = cm[tau + 1] ?? cm[tau]
  const den = y0 - 2 * y1 + y2
  const shift = den !== 0 ? (0.5 * (y0 - y2)) / den : 0
  return sr / (tau + Math.max(-1, Math.min(1, shift)))
}

const NOTES = ['C', 'C#', 'D', 'D#', 'E', 'F', 'F#', 'G', 'G#', 'A', 'A#', 'B']
/** "C#2 +12c" style label for a frequency. */
export function noteLabel(hz: number): { name: string; midi: number; cents: number } | null {
  if (!(hz > 0)) return null
  const m = 69 + 12 * Math.log2(hz / 440)
  const midi = Math.round(m)
  const cents = Math.round((m - midi) * 100)
  return { name: `${NOTES[((midi % 12) + 12) % 12]}${Math.floor(midi / 12) - 1}`, midi, cents }
}

// ---------------- editor ----------------

/** The Bank editor's edit list: applied in this order on every render, so
 *  each control stays independent and undo is just restoring a snapshot. */
export type SampleEdit = {
  start: number      // 0..1 of the source
  end: number        // 0..1 of the source
  fadeIn: number     // seconds
  fadeOut: number    // seconds
  gainDb: number
  normalize: boolean
  reverse: boolean
  pitch: number      // semitones, tape-style (length follows pitch)
}
export const NEUTRAL_EDIT: SampleEdit = { start: 0, end: 1, fadeIn: 0, fadeOut: 0, gainDb: 0, normalize: false, reverse: false, pitch: 0 }

/** Linear-interpolated resample by `ratio` (>1 = higher and shorter). The
 *  4-point Hermite keeps it clean enough for drum hits. */
function repitch(c: Float32Array, ratio: number): Float32Array {
  const outLen = Math.max(1, Math.floor(c.length / ratio))
  const out = new Float32Array(outLen)
  const at = (i: number) => (i < 0 ? 0 : i >= c.length ? 0 : c[i])
  for (let j = 0; j < outLen; j++) {
    const x = j * ratio
    const i = Math.floor(x), f = x - i
    const y0 = at(i - 1), y1 = at(i), y2 = at(i + 1), y3 = at(i + 2)
    const c0 = y1, c1 = 0.5 * (y2 - y0), c2 = y0 - 2.5 * y1 + 2 * y2 - 0.5 * y3, c3 = 0.5 * (y3 - y0) + 1.5 * (y1 - y2)
    out[j] = ((c3 * f + c2) * f + c1) * f + c0
  }
  return out
}

export function applyEdit(src: Pcm, e: SampleEdit): Pcm {
  const { channels, sampleRate: sr } = src
  const n = channels[0]?.length ?? 0
  const a = Math.max(0, Math.min(n, Math.round(Math.min(e.start, e.end) * n)))
  const b = Math.max(a, Math.min(n, Math.round(Math.max(e.start, e.end) * n)))
  let ch: Float32Array[] = channels.map(c => c.slice(a, Math.max(b, a + 1)))
  if (e.reverse) ch.forEach(c => c.reverse())
  if (e.pitch) {
    const ratio = Math.pow(2, e.pitch / 12)
    ch = ch.map(c => repitch(c, ratio))
  }
  const g = dbToLin(e.gainDb)
  if (g !== 1) for (const c of ch) for (let i = 0; i < c.length; i++) c[i] *= g
  if (e.normalize) normalize(ch)
  fadeEdges(ch, Math.round(e.fadeIn * sr), Math.round(e.fadeOut * sr))
  return { channels: ch, sampleRate: sr }
}

/** Split at transients (at least `minSec` apart) into separate hits; each
 *  slice remembers where it started in the source (`start`, samples). */
export function chop(pcm: Pcm, sensitivity = 0.5, minSec = 0.05, maxSlices = 16): (Pcm & { start: number })[] {
  const { channels: ch, sampleRate: sr } = pcm
  const n = ch[0]?.length ?? 0
  const on = findOnsets(ch, sr, sensitivity)
  const cuts: number[] = []
  for (const o of on) if (!cuts.length || o - cuts[cuts.length - 1] >= minSec * sr) cuts.push(o)
  if (!cuts.length || cuts[0] > Math.round(0.02 * sr)) cuts.unshift(0)
  const out: (Pcm & { start: number })[] = []
  for (let i = 0; i < cuts.length && out.length < maxSlices; i++) {
    const a = Math.max(0, cuts[i] - (i ? Math.round(0.002 * sr) : 0))
    const b = i + 1 < cuts.length ? cuts[i + 1] : n
    if (b - a < Math.round(0.01 * sr)) continue
    const part = slice(ch, a, b)
    fadeEdges(part, Math.max(1, Math.round(0.0003 * sr)), Math.min(Math.round(0.01 * sr), (b - a) >> 3))
    out.push({ channels: part, sampleRate: sr, start: a })
  }
  return out
}

/** Downsampled min/max pairs for drawing a waveform `w` pixels wide. */
export function waveformPeaks(ch: Float32Array[], w: number): Float32Array {
  const n = ch[0]?.length ?? 0
  const out = new Float32Array(Math.max(1, w) * 2)
  for (let x = 0; x < w; x++) {
    const a = Math.floor((x * n) / w), b = Math.max(a + 1, Math.floor(((x + 1) * n) / w))
    let lo = 0, hi = 0
    for (const c of ch) for (let i = a; i < b && i < n; i++) { const v = c[i]; if (v < lo) lo = v; if (v > hi) hi = v }
    out[2 * x] = lo; out[2 * x + 1] = hi
  }
  return out
}

// Velcro wavetable maths: FFT, formula language, frame operations, WAV I/O.
// Pure functions (no DOM, no audio context). A frame is one 2048-sample cycle;
// frames are treated as immutable — every operation returns new arrays, so the
// editor's undo history can share them.

export const WT_N = 2048
export const WT_MAX = 256
export const WT_BINS = WT_N / 2 + 1
export type Frame = Float32Array
const TAU = Math.PI * 2

export const blankFrame = (): Frame => new Float32Array(WT_N)
export const fromFn = (f: (w: number, i: number) => number): Frame => Float32Array.from({ length: WT_N }, (_, i) => f(i / WT_N, i))

/** Small seeded generator (0..1), so every "random" result is repeatable. */
export function rng(seed: number) {
  let s = (seed >>> 0) || 1
  return () => {
    s = (s + 0x9e3779b9) >>> 0
    let t = s ^ (s >>> 16); t = Math.imul(t, 0x21f0aaad)
    t ^= t >>> 15; t = Math.imul(t, 0x735a2d97)
    return ((t ^ (t >>> 15)) >>> 0) / 4294967296
  }
}

// ---------------- FFT ----------------

/** In-place radix-2 complex FFT; length must be a power of two. Inverse scales by 1/n. */
export function fft(re: Float64Array, im: Float64Array, inverse = false) {
  const n = re.length
  for (let i = 1, j = 0; i < n; i++) {
    let bit = n >> 1
    for (; j & bit; bit >>= 1) j ^= bit
    j ^= bit
    if (i < j) { let t = re[i]; re[i] = re[j]; re[j] = t; t = im[i]; im[i] = im[j]; im[j] = t }
  }
  for (let len = 2; len <= n; len <<= 1) {
    const half = len >> 1, step = (inverse ? TAU : -TAU) / len
    for (let k = 0; k < half; k++) {
      const c = Math.cos(step * k), s = Math.sin(step * k)
      for (let a = k; a < n; a += len) {
        const b = a + half
        const xr = re[b] * c - im[b] * s, xi = re[b] * s + im[b] * c
        re[b] = re[a] - xr; im[b] = im[a] - xi
        re[a] += xr; im[a] += xi
      }
    }
  }
  if (inverse) for (let i = 0; i < n; i++) { re[i] /= n; im[i] /= n }
}

/** Sine series of a frame: x(w) = mag[0] + Σ mag[k]·sin(2πkw + ph[k]). */
export type Spectrum = { mag: Float64Array; ph: Float64Array }

export function analyze(f: ArrayLike<number>): Spectrum {
  const re = Float64Array.from(f), im = new Float64Array(WT_N)
  fft(re, im)
  const mag = new Float64Array(WT_BINS), ph = new Float64Array(WT_BINS)
  mag[0] = re[0] / WT_N
  for (let k = 1; k < WT_BINS; k++) {
    mag[k] = Math.hypot(re[k], im[k]) * (k === WT_N / 2 ? 1 : 2) / WT_N
    ph[k] = mag[k] < 1e-9 ? 0 : wrapPhase(Math.atan2(im[k], re[k]) + Math.PI / 2)
  }
  return { mag, ph }
}

export function synth(s: Spectrum): Frame {
  const re = new Float64Array(WT_N), im = new Float64Array(WT_N)
  re[0] = s.mag[0] * WT_N
  for (let k = 1; k < WT_N / 2; k++) {
    const a = s.mag[k] * WT_N / 2, p = s.ph[k] - Math.PI / 2
    re[k] = re[WT_N - k] = a * Math.cos(p)
    im[k] = a * Math.sin(p); im[WT_N - k] = -im[k]
  }
  re[WT_N / 2] = s.mag[WT_N / 2] * WT_N * Math.sin(s.ph[WT_N / 2])
  fft(re, im, true)
  return Float32Array.from(re)
}

/** −π..π */
export const wrapPhase = (p: number) => p - TAU * Math.round(p / TAU)

// ---------------- formula language ----------------
// A recursive-descent parser that builds closures. Nothing is ever evaluated
// as JavaScript; unknown names are errors.

export type FormulaVars = { x: number; w: number; y: number; z: number; n: number; sel: number; rand: number }
export type Formula = (v: FormulaVars) => number
type Node = Formula

const own = (o: object, k: string) => Object.prototype.hasOwnProperty.call(o, k)
const cyc = (p: number) => p - Math.floor(p)
const hash = (p: number) => { const s = Math.sin(p * 127.1 + 311.7) * 43758.5453; return (s - Math.floor(s)) * 2 - 1 }
/** [argument count, implementation]; −1 = one or more. Wave functions take cycles. */
const FUNCS: Record<string, [number, (...a: number[]) => number]> = {
  sin: [1, Math.sin], cos: [1, Math.cos], tan: [1, Math.tan], asin: [1, Math.asin], acos: [1, Math.acos], atan: [1, Math.atan],
  sinh: [1, Math.sinh], cosh: [1, Math.cosh], tanh: [1, Math.tanh], exp: [1, Math.exp], ln: [1, Math.log], log10: [1, Math.log10],
  sqrt: [1, Math.sqrt], abs: [1, Math.abs], sign: [1, Math.sign], floor: [1, Math.floor], ceil: [1, Math.ceil], round: [1, Math.round],
  frac: [1, cyc], min: [-1, Math.min], max: [-1, Math.max], pow: [2, Math.pow],
  mod: [2, (a, b) => a - b * Math.floor(a / b)],
  clamp: [3, (v, lo, hi) => Math.min(hi, Math.max(lo, v))],
  if: [3, (c, a, b) => (c ? a : b)],
  saw: [1, p => 1 - 2 * cyc(p)], sqr: [1, p => (cyc(p) < 0.5 ? 1 : -1)],
  tri: [1, p => { const c = cyc(p + 0.25); return c < 0.5 ? 4 * c - 1 : 3 - 4 * c }],
  noise: [1, p => { const i = Math.floor(p), t = p - i, u = t * t * (3 - 2 * t); return hash(i) * (1 - u) + hash(i + 1) * u }],
}
export const FORMULA_FUNCS = Object.keys(FUNCS)
const VARS = ['x', 'w', 'y', 'z', 'n', 'sel', 'rand'] as const

export class FormulaError extends Error {
  constructor(msg: string, public pos: number) { super(msg) }
}

export function parseFormula(src: string): Formula {
  if (src.length > 2000) throw new FormulaError('Formula is too long', 0)
  const toks: { t: string; k: 'num' | 'id' | 'op' | 'end'; pos: number }[] = []
  const re = /\s*(?:((?:\d+\.?\d*|\.\d+)(?:[eE][+-]?\d+)?)|([A-Za-z_][A-Za-z_0-9]*)|(<=|>=|==|!=|&&|\|\||[-+*/^%<>?:(),!]))/y
  let at = 0
  while (src.slice(at).trim()) {
    re.lastIndex = at
    const m = re.exec(src)
    if (!m) {
      const pos = at + src.slice(at).search(/\S/)
      throw new FormulaError(`Unexpected "${src[pos]}"`, pos)
    }
    const t = m[1] ?? m[2] ?? m[3]
    toks.push({ t, k: m[1] ? 'num' : m[2] ? 'id' : 'op', pos: re.lastIndex - t.length })
    at = re.lastIndex
  }
  toks.push({ t: '', k: 'end', pos: src.length })
  let i = 0, depth = 0
  const fail = (): never => { const k = toks[i]; throw new FormulaError(k.k === 'end' ? 'Formula ends too early' : `Unexpected "${k.t}"`, k.pos) }
  const is = (t: string) => toks[i].k === 'op' && toks[i].t === t
  const eat = (t: string) => (is(t) ? (i++, true) : false)
  const need = (t: string) => { if (!eat(t)) fail() }

  // binary operators, loosest first
  const LEVELS: Record<string, (a: number, b: number) => number>[] = [
    { '||': (a, b) => (a || b ? 1 : 0) },
    { '&&': (a, b) => (a && b ? 1 : 0) },
    { '==': (a, b) => (a === b ? 1 : 0), '!=': (a, b) => (a !== b ? 1 : 0) },
    { '<': (a, b) => (a < b ? 1 : 0), '>': (a, b) => (a > b ? 1 : 0), '<=': (a, b) => (a <= b ? 1 : 0), '>=': (a, b) => (a >= b ? 1 : 0) },
    { '+': (a, b) => a + b, '-': (a, b) => a - b },
    { '*': (a, b) => a * b, '/': (a, b) => a / b, '%': FUNCS.mod[1] },
  ]
  const expr = (): Node => {
    if (++depth > 100) throw new FormulaError('Formula is nested too deeply', toks[i].pos)
    const c = binary(0)
    let out = c
    if (eat('?')) { const a = expr(); need(':'); const b = expr(); out = v => (c(v) ? a(v) : b(v)) }
    depth--
    return out
  }
  const binary = (lv: number): Node => {
    if (lv === LEVELS.length) return unary()
    let a = binary(lv + 1)
    for (;;) {
      const f = toks[i].k === 'op' && own(LEVELS[lv], toks[i].t) ? LEVELS[lv][toks[i].t] : null
      if (!f) return a
      i++
      const l = a, r = binary(lv + 1)
      a = v => f(l(v), r(v))
    }
  }
  const unary = (): Node => {
    if (is('-') || is('+') || is('!')) {
      if (++depth > 100) throw new FormulaError('Formula is nested too deeply', toks[i].pos)
      const op = toks[i++].t, a = unary()
      depth--
      return op === '-' ? v => -a(v) : op === '!' ? v => (a(v) ? 0 : 1) : a
    }
    return power()
  }
  const power = (): Node => {   // right-associative, binds tighter than unary minus: −2^2 = −4
    const a = atom()
    if (!eat('^')) return a
    const b = unary()
    return v => Math.pow(a(v), b(v))
  }
  const atom = (): Node => {
    const k = toks[i]
    if (k.k === 'num') { i++; const c = parseFloat(k.t); return () => c }
    if (eat('(')) { const e = expr(); need(')'); return e }
    if (k.k !== 'id') return fail()
    i++
    const name = k.t.toLowerCase()
    if (name === 'pi') return () => Math.PI
    if (name === 'e') return () => Math.E
    const vn = VARS.find(q => q === name)
    if (vn) return v => v[vn]
    if (!own(FUNCS, name)) throw new FormulaError(`Unknown name "${k.t}"`, k.pos)
    const [argc, fn] = FUNCS[name]
    need('(')
    const args: Node[] = [expr()]
    while (eat(',')) args.push(expr())
    need(')')
    if (argc >= 0 ? args.length !== argc : args.length < 1) throw new FormulaError(`${name}() takes ${argc} value${argc === 1 ? '' : 's'}`, k.pos)
    if (args.length === 1) { const a = args[0]; return v => fn(a(v)) }
    return v => fn(...args.map(a => a(v)))
  }
  const out = expr()
  if (toks[i].k !== 'end') fail()
  return out
}

/** Render one frame. `y` = position in the table 0..1; `sel` supplies the current values. */
export function renderFormula(f: Formula, y: number, sel?: Frame, seed = 1): Frame {
  const r = rng(seed)
  return fromFn((w, i) => {
    const v = f({ x: w * 2 - 1, w, y, z: y * 2 - 1, n: i, sel: sel ? sel[i] : 0, rand: r() * 2 - 1 })
    return Number.isFinite(v) ? Math.max(-64, Math.min(64, v)) : 0
  })
}

export const FORMULAS: { name: string; f: string }[] = [
  { name: 'Sine to folded sine', f: 'sin(sin(2*pi*w) * (1 + y*7))' },
  { name: 'Leaning saw', f: 'saw(w^(1 + y*3))' },
  { name: 'Narrowing pulse', f: 'w < 0.5 - y*0.46 ? 1 : -1' },
  { name: 'Hard sync ramp', f: 'saw(w * (1 + y*6)) * (1 - w^8)' },
  { name: 'Windowed sync sine', f: 'sin(2*pi*w*(1 + y*11)) * sin(pi*w)' },
  { name: 'Triangle stairs', f: 'round(tri(w) * (2 + 14*(1 - y))) / (2 + 14*(1 - y))' },
  { name: 'Two-operator FM', f: 'sin(2*pi*w + y*5*sin(4*pi*w))' },
  { name: 'Clangy FM', f: 'sin(2*pi*w + y*4*sin(14*pi*w) * (1 - w))' },
  { name: 'Feedback look-alike', f: 'sin(2*pi*w + y*2.5*sin(2*pi*w + y*2*sin(2*pi*w)))' },
  { name: 'Moving formant', f: 'sin(2*pi*w*(2 + 14*y)) * exp(-5*w)' },
  { name: 'Twin formants', f: '(sin(2*pi*w*(3 + 5*y)) + 0.6*sin(2*pi*w*(14 - 6*y))) * (1 - w)^2' },
  { name: 'Drive a sine', f: 'tanh(sin(2*pi*w) * (1 + 20*y^2))' },
  { name: 'Octave staircase', f: '(sqr(w) + y*sqr(2*w) + y^2*sqr(4*w) + y^3*sqr(8*w)) / 2' },
  { name: 'Organ bloom', f: 'sin(2*pi*w) + y*sin(6*pi*w)/2 + max(0, z)*sin(16*pi*w)/2' },
  { name: 'Buzzing string', f: 'abs(x)^(0.2 + 3*y) * sign(x) * -1 + 0.2*sin(18*pi*w)*y' },
  { name: 'Smooth terrain', f: 'noise(w*(4 + 28*y) + 3) * sin(pi*w)^0.5' },
  { name: 'Dusty sine', f: 'sin(2*pi*w)*(1 - y/2) + rand*y*0.5' },
  { name: 'Phase pinch', f: 'sin(2*pi*(w < 0.5 ? 0.5*(2*w)^(1 + 5*y) : 1 - 0.5*(2 - 2*w)^(1 + 5*y)))' },
  { name: 'Ring of teeth', f: 'tri(w) * sqr(w*floor(1 + y*15))' },
  { name: 'Bit mask buzz', f: 'mod(floor(n/16) * floor(1 + y*12), 32) / 16 - 1' },
  { name: 'Fold what is there', f: 'sin(sel * pi * (0.5 + 3*y))' },
  { name: 'Crush what is there', f: 'floor(sel * (32 - 29*y) + 0.5) / (32 - 29*y)' },
]

// ---------------- single-frame processes ----------------

export const peak = (f: ArrayLike<number>) => { let p = 0; for (let i = 0; i < f.length; i++) p = Math.max(p, Math.abs(f[i])); return p }
export const scale = (f: Frame, g: number): Frame => f.map(v => v * g)
export const normalize = (f: Frame): Frame => { const p = peak(f); return p > 1e-6 ? scale(f, 1 / p) : f }
export const rotate = (f: Frame, by: number): Frame => {
  const d = ((Math.round(by) % WT_N) + WT_N) % WT_N
  const o = new Float32Array(WT_N)
  for (let i = 0; i < WT_N; i++) o[i] = f[(i + d) % WT_N]
  return o
}
const spectral = (f: Frame, fn: (s: Spectrum) => void): Frame => { const s = analyze(f); fn(s); return synth(s) }
/** Zero every harmonic (k ≥ 1) the test rejects; DC is kept. */
const keepHarm = (f: Frame, ok: (k: number) => boolean) => spectral(f, s => { for (let k = 1; k < WT_BINS; k++) if (!ok(k)) s.mag[k] = 0 })

export type Process = {
  id: string; label: string
  /** amount slider, if any */
  amt?: { label: string; min: number; max: number; def: number; int?: boolean }
  /** `i` = index in the table (used as a seed) */
  run: (f: Frame, amt: number, i: number) => Frame
}
const harmAmt = (label: string, def: number) => ({ label, min: 1, max: 1024, def, int: true })
export const PROCESSES: Process[] = [
  { id: 'norm', label: 'Normalize', run: normalize },
  { id: 'dc', label: 'Remove DC', run: f => { const m = f.reduce((a, b) => a + b, 0) / WT_N; return f.map(v => v - m) } },
  {
    id: 'fade', label: 'Fade edges', amt: { label: 'Samples', min: 1, max: 512, def: 32, int: true },
    run: (f, a) => f.map((v, i) => { const d = Math.min(i, WT_N - 1 - i); return d >= a ? v : v * (0.5 - 0.5 * Math.cos(Math.PI * d / a)) }),
  },
  { id: 'rev', label: 'Reverse', run: f => f.slice().reverse() },
  { id: 'inv', label: 'Invert', run: f => scale(f, -1) },
  { id: 'shift', label: 'Shift phase', amt: { label: 'Degrees', min: -180, max: 180, def: 90, int: true }, run: (f, a) => rotate(f, a / 360 * WT_N) },
  {
    id: 'align', label: 'Align phases',
    run: f => spectral(f, s => { const p = s.ph[1]; if (s.mag[1] > 1e-6) for (let k = 1; k < WT_BINS; k++) s.ph[k] = wrapPhase(s.ph[k] - k * p) }),
  },
  { id: 'lp', label: 'Lowpass harmonics', amt: harmAmt('Highest kept', 32), run: (f, a) => keepHarm(f, k => k <= a) },
  { id: 'hp', label: 'Highpass harmonics', amt: harmAmt('Lowest kept', 2), run: (f, a) => keepHarm(f, k => k >= a) },
  { id: 'odd', label: 'Odd harmonics only', run: f => keepHarm(f, k => k % 2 === 1) },
  { id: 'even', label: 'Even harmonics only', run: f => keepHarm(f, k => k % 2 === 0) },
  {
    id: 'rph', label: 'Randomize phases', amt: { label: 'Seed', min: 1, max: 99, def: 1, int: true },
    // the same phases for every frame, so neighbours still morph smoothly
    run: (f, a) => spectral(f, s => { const r = rng(a * 7919); for (let k = 1; k < WT_BINS; k++) s.ph[k] = (r() * 2 - 1) * Math.PI }),
  },
  { id: 'sat', label: 'Saturate', amt: { label: 'Drive', min: 1, max: 20, def: 3 }, run: (f, a) => f.map(v => Math.tanh(v * a) / Math.tanh(a)) },
]

// ---------------- morphing / frame count ----------------

export type MorphMode = 'crossfade' | 'spectral' | 'spectral0'
export const MORPHS: [MorphMode, string][] = [['crossfade', 'Crossfade'], ['spectral', 'Spectral'], ['spectral0', 'Spectral, zero phase']]

function morpher(a: Frame, b: Frame, mode: MorphMode): (t: number) => Frame {
  if (mode === 'crossfade') return t => a.map((v, i) => v + (b[i] - v) * t)
  const sa = analyze(a), sb = analyze(b)
  return t => {
    const mag = sa.mag.map((m, k) => m + (sb.mag[k] - m) * t)
    const ph = mode === 'spectral0' ? new Float64Array(WT_BINS) : sa.ph.map((p, k) =>
      // a silent partial has no phase of its own: take the other side's
      sa.mag[k] < 1e-6 ? sb.ph[k] : sb.mag[k] < 1e-6 ? p : p + wrapPhase(sb.ph[k] - p) * t)
    return synth({ mag, ph })
  }
}

/** Refill the frames between consecutive key frames (indices, ascending). Zero phase rewrites the keys too. */
export function morphKeys(frames: Frame[], keys: number[], mode: MorphMode): Frame[] {
  const out = frames.slice()
  for (let q = 0; q + 1 < keys.length; q++) {
    const a = keys[q], b = keys[q + 1], m = morpher(frames[a], frames[b], mode)
    for (let i = a; i <= b; i++) if (mode === 'spectral0' || (i !== a && i !== b)) out[i] = m((i - a) / (b - a))
  }
  return out
}

/** Spread the table over `n` frames, morphing between neighbours. */
export function interpolateTo(frames: Frame[], n: number, mode: MorphMode): Frame[] {
  if (frames.length < 2 || n < 2) return Array.from({ length: n }, () => frames[0])
  const cache = new Map<number, (t: number) => Frame>()
  return Array.from({ length: n }, (_, i) => {
    const p = i * (frames.length - 1) / (n - 1), a = Math.min(frames.length - 2, Math.floor(p + 1e-9)), t = Math.max(0, p - a)
    if (mode !== 'spectral0' && t < 1e-6) return frames[a]
    if (mode !== 'spectral0' && t > 1 - 1e-6) return frames[a + 1]
    let m = cache.get(a)
    if (!m) cache.set(a, m = morpher(frames[a], frames[a + 1], mode))
    return m(t)
  })
}

/** Keep `n` evenly spaced frames. */
export const reduceTo = (frames: Frame[], n: number): Frame[] =>
  n >= frames.length ? frames : Array.from({ length: n }, (_, i) => frames[n === 1 ? 0 : Math.round(i * (frames.length - 1) / (n - 1))])

// ---------------- audio → frames ----------------

/** Read `len` source samples from `start` as `n` points (windowed sinc). Band-limits when
 *  shrinking, unless `clean`: the source is known to be oversampled already. */
export function resampleSpan(src: ArrayLike<number>, start: number, len: number, n = WT_N, clean = false): Float32Array {
  const step = len / n
  const out = new Float32Array(n)
  const at = (i: number) => src[i < 0 ? 0 : i >= src.length ? src.length - 1 : i]
  if (Number.isInteger(step) && (step === 1 || clean) && Number.isInteger(start)) {
    for (let i = 0; i < n; i++) out[i] = at(start + i * step)
    return out
  }
  const sc = clean ? 1 : Math.max(1, step), half = 12 * sc
  for (let i = 0; i < n; i++) {
    const p = start + i * step
    let sum = 0, norm = 0
    for (let j = Math.ceil(p - half); j <= p + half; j++) {
      const d = (j - p) / sc
      const c = (Math.abs(d) < 1e-9 ? 1 : Math.sin(Math.PI * d) / (Math.PI * d)) * (0.5 + 0.5 * Math.cos(Math.PI * d / 12))
      sum += c * at(j); norm += c
    }
    out[i] = norm ? sum / norm : 0
  }
  return out
}

/** Split a buffer into `count` equal (possibly fractional-length) cycles. */
export const splitCycles = (pcm: ArrayLike<number>, count: number, len = pcm.length / count, clean = false): Frame[] =>
  Array.from({ length: count }, (_, i) => resampleSpan(pcm, i * len, len, WT_N, clean))

/** Read a stored table back. Decoding resamples 44.1 kHz to the device rate and rounds the total
 *  length, so prefer the exact cycle length over length / count: the rounding adds up. */
export function unpackTable(pcm: ArrayLike<number>, count: number, sampleRate: number): Frame[] {
  const exact = WT_N * sampleRate / 44100
  return splitCycles(pcm, count, Math.abs(exact * count - pcm.length) < 2 ? exact : undefined, true)
}

/** At most WT_MAX of `total` positions, evenly spaced. */
const pick = (total: number) => { const n = Math.min(WT_MAX, total); return Array.from({ length: n }, (_, i) => (n === 1 ? 0 : Math.round(i * (total - 1) / (n - 1)))) }

/** Consecutive cycles of a known length (a short tail is dropped, unless it is all there is). */
export function sliceFixed(pcm: Float32Array, cycle: number): Frame[] {
  if (pcm.length <= cycle) { const p = new Float32Array(Math.ceil(cycle)); p.set(pcm.subarray(0, p.length)); return [resampleSpan(p, 0, cycle)] }
  return pick(Math.floor(pcm.length / cycle + 1e-6)).map(i => resampleSpan(pcm, i * cycle, cycle))
}

/** The whole file cut into `count` equal parts, each squeezed into one frame. */
export const sliceStretch = (pcm: Float32Array, count: number): Frame[] => splitCycles(pcm, Math.max(1, Math.min(WT_MAX, count)))

/** Period in samples near `at` by normalised difference (0 = unpitched). */
export function detectPeriod(pcm: Float32Array, at: number, minP: number, maxP: number): number {
  const win = Math.min(Math.ceil(maxP), Math.floor((pcm.length - at) / 2))
  const hi = Math.min(Math.floor(maxP), win), lo = Math.max(2, Math.floor(minP))
  if (hi <= lo + 1) return 0
  const inc = Math.max(1, Math.floor(win / 512))
  const d = new Float64Array(hi + 1)
  let run = 0
  for (let t = 1; t <= hi; t++) {
    let s = 0
    for (let i = 0; i < win; i += inc) { const q = pcm[at + i] - pcm[at + i + t]; s += q * q }
    run += s
    d[t] = run > 0 ? s * t / run : 1
  }
  let best = 0
  for (let t = lo; t < hi; t++) if (d[t] < 0.15 && d[t] <= d[t - 1] && d[t] <= d[t + 1]) { best = t; break }
  if (!best) { let m = 0.45; for (let t = lo; t < hi; t++) if (d[t] < m && d[t] <= d[t + 1] && d[t] <= d[t - 1]) { m = d[t]; best = t } }
  if (!best) return 0
  const a = d[best - 1], b = d[best], c = d[best + 1] ?? b, q = a - 2 * b + c
  return best + (q > 1e-12 ? Math.max(-0.5, Math.min(0.5, 0.5 * (a - c) / q)) : 0)
}

/** Follow the pitch through the file, one frame per detected cycle. Empty = no pitch found. */
export function slicePitched(pcm: Float32Array, sampleRate: number): Frame[] {
  const lo = sampleRate / 2000, hi = sampleRate / 25
  const loud = peak(pcm) * 0.02
  const found: number[] = []
  for (let i = 0; i < 24; i++) { const p = detectPeriod(pcm, Math.floor(i / 24 * pcm.length), lo, hi); if (p) found.push(p) }
  if (!found.length) return []
  const base = found.sort((a, b) => a - b)[found.length >> 1]
  // start on a rising zero crossing so frames begin near zero
  let at = 0
  while (at < pcm.length - 1 && !(pcm[at] <= 0 && pcm[at + 1] > 0 && Math.abs(pcm[at + 1]) + peak(pcm.subarray(at, at + Math.ceil(base))) > loud)) at++
  if (at >= pcm.length - base) at = 0
  const spans: [number, number][] = []
  let period = base, count = 0
  for (let pos = at; pos + period <= pcm.length && spans.length < 200000; pos += period, count++) {
    if (count % 8 === 0) period = detectPeriod(pcm, Math.floor(pos), base * 0.8, base * 1.25) || period
    if (pos + period <= pcm.length) spans.push([pos, period])
  }
  return pick(spans.length).map(i => resampleSpan(pcm, spans[i][0], spans[i][1]))
}

/** Spectral snapshots: 2048-sample windows through the file; magnitudes kept, one fixed phase set. */
export function sliceSpectral(pcm: Float32Array, count: number): Frame[] {
  const n = Math.max(1, Math.min(WT_MAX, count)), span = Math.max(0, pcm.length - WT_N)
  const r = rng(4099), ph = Float64Array.from({ length: WT_BINS }, () => (r() * 2 - 1) * Math.PI)
  const out = Array.from({ length: n }, (_, i) => {
    const at = n === 1 ? 0 : Math.round(i * span / (n - 1))
    const s = analyze(fromFn((w, j) => (pcm[at + j] ?? 0) * (0.5 - 0.5 * Math.cos(TAU * w))))
    s.mag[0] = 0; s.ph = ph
    return synth(s)
  })
  const p = Math.max(...out.map(peak))
  return p > 1e-6 ? out.map(f => scale(f, 1 / p)) : out
}

export const basicFrames = (): Frame[] => {
  // band-limited sine, triangle, saw, square
  const add = (amp: (k: number) => number, ph = 0) => {
    const mag = new Float64Array(WT_BINS), p = new Float64Array(WT_BINS)
    for (let k = 1; k < WT_N / 2; k++) { mag[k] = Math.abs(amp(k)); p[k] = ph + (amp(k) < 0 ? Math.PI : 0) }
    return normalize(synth({ mag, ph: p }))
  }
  return [
    fromFn(w => Math.sin(TAU * w)),
    add(k => (k % 2 ? ((k >> 1) % 2 ? -1 : 1) / (k * k) : 0)),
    add(k => 1 / k),
    add(k => (k % 2 ? 1 / k : 0)),
  ]
}

// ---------------- WAV ----------------

export type Wav = { sampleRate: number; channels: Float32Array[]; /** cycle length from a 'clm ' chunk */ cycle?: number }

/** Parse RIFF/WAVE without resampling. null = not a WAV, or a compressed one. */
export function parseWav(ab: ArrayBuffer): Wav | null {
  const dv = new DataView(ab)
  const id = (o: number) => String.fromCharCode(dv.getUint8(o), dv.getUint8(o + 1), dv.getUint8(o + 2), dv.getUint8(o + 3))
  if (ab.byteLength < 12 || id(0) !== 'RIFF' || id(8) !== 'WAVE') return null
  let fmt = 0, nch = 0, sr = 0, align = 0, bits = 0, data = -1, size = 0, cycle: number | undefined
  for (let o = 12; o + 8 <= ab.byteLength;) {
    const t = id(o), n = dv.getUint32(o + 4, true), b = o + 8, end = Math.min(ab.byteLength, b + n)
    if (t === 'fmt ' && end - b >= 16) {
      fmt = dv.getUint16(b, true); nch = dv.getUint16(b + 2, true); sr = dv.getUint32(b + 4, true)
      align = dv.getUint16(b + 12, true); bits = dv.getUint16(b + 14, true)
      if (fmt === 0xfffe && end - b >= 26) fmt = dv.getUint16(b + 24, true)
    } else if (t === 'data' && data < 0) { data = b; size = end - b } else if (t === 'clm ') {
      let s = ''
      for (let i = b; i < end; i++) s += String.fromCharCode(dv.getUint8(i))
      const m = /^<!>\s*(\d+)/.exec(s)
      if (m && +m[1] >= 8 && +m[1] <= 65536) cycle = +m[1]
    }
    o = b + n + (n & 1)
  }
  const by = bits >> 3
  if (data < 0 || !nch || !by || align < by * nch) return null
  const read = fmt === 3 ? (bits === 32 ? (o: number) => dv.getFloat32(o, true) : bits === 64 ? (o: number) => dv.getFloat64(o, true) : null)
    : fmt === 1 ? (bits === 8 ? (o: number) => (dv.getUint8(o) - 128) / 128
      : bits === 16 ? (o: number) => dv.getInt16(o, true) / 32768
        : bits === 24 ? (o: number) => ((dv.getInt8(o + 2) << 16) | dv.getUint16(o, true)) / 8388608
          : bits === 32 ? (o: number) => dv.getInt32(o, true) / 2147483648 : null)
      : null
  if (!read) return null
  const len = Math.floor(size / align)
  const channels = Array.from({ length: nch }, (_, c) => {
    const a = new Float32Array(len)
    for (let i = 0; i < len; i++) { const v = read(data + i * align + c * by); a[i] = Number.isFinite(v) ? v : 0 }
    return a
  })
  return { sampleRate: sr, channels, cycle }
}

export function toMono(ch: Float32Array[]): Float32Array {
  if (ch.length === 1) return ch[0]
  return ch[0].map((_, i) => ch.reduce((s, c) => s + c[i], 0) / ch.length)
}

export function joinFrames(frames: Frame[]): Float32Array {
  const o = new Float32Array(frames.length * WT_N)
  frames.forEach((f, i) => o.set(f, i * WT_N))
  return o
}

/** Mono WAV, 2048 samples per frame, with a cycle-length chunk. 32 = float, 16 = PCM. */
export function encodeWtWav(frames: Frame[], bits: 16 | 32, sampleRate = 44100): ArrayBuffer {
  const pcm = joinFrames(frames), by = bits / 8, size = pcm.length * by
  const note = '<!>2048 00000000 wavetable'
  const ab = new ArrayBuffer(44 + 8 + note.length + size), dv = new DataView(ab)
  const str = (o: number, s: string) => { for (let i = 0; i < s.length; i++) dv.setUint8(o + i, s.charCodeAt(i)) }
  str(0, 'RIFF'); dv.setUint32(4, ab.byteLength - 8, true); str(8, 'WAVEfmt ')
  dv.setUint32(16, 16, true); dv.setUint16(20, bits === 32 ? 3 : 1, true); dv.setUint16(22, 1, true)
  dv.setUint32(24, sampleRate, true); dv.setUint32(28, sampleRate * by, true); dv.setUint16(32, by, true); dv.setUint16(34, bits, true)
  str(36, 'clm '); dv.setUint32(40, note.length, true); str(44, note)
  const d = 44 + note.length
  str(d, 'data'); dv.setUint32(d + 4, size, true)
  for (let i = 0, o = d + 8; i < pcm.length; i++, o += by) {
    if (bits === 32) dv.setFloat32(o, pcm[i], true)
    else dv.setInt16(o, Math.max(-32768, Math.min(32767, Math.round(pcm[i] * 32768))), true)
  }
  return ab
}

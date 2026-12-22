// Drive — the Distortion module's curve + cabinet engine. One AudioWorklet;
// canonical DSP for the native port crates/sf-dsp/src/fx/drive.rs (verified
// to match — change both together).
//
// Used when the Drive device's Curve is not "Classic" or a Cabinet is on;
// Classic with no cabinet stays on Tone.Distortion, exactly as before, so
// saved projects sound identical.
//
// Per channel:  x → drive → curve (4× oversampled, windowed-sinc half-band
// FIRs) → DC blocker → cabinet (biquad cascade) → equal-power wet/dry mix
// against the dry signal delayed by the FIR latency (23 samples).
//
// Curves (u = x · drive, drive = 0…+36 dB from `amt`; output −6 dB so the
// saturating curves sit near Classic's level):
//   Classic  Tone.Distortion's curve (k = amt·100), no pre-gain or trim
//   Soft     tanh                         Hard     clip at ±1
//   Diode    asymmetric exponential       Tube     asymmetric rational
//   Fold     sine wavefolder              Rectify  half-wave octave fuzz
//   Tape     softer arctan knee + a gentle even-harmonic asymmetry
//   Fuzz     transistor fuzz: high gain, hard asymmetric clip, sputter gate
// Cabinets (Off, Combo 1×12, Stack 4×12, Bass 1×15, Radio): fixed RBJ
// biquads — high-pass for the cone's low limit, resonant peaks/dips for
// the box, a low-pass for the speaker's top end — normalised so the
// response peaks at unity (colour, not level).

const DB = v => Math.pow(10, v / 20)
const UP_TAPS_A = 31
const UP_TAPS_B = 33
const LATENCY = 23

function halfband(n) {
  const h = new Float64Array(n)
  const c = (n - 1) / 2
  let sum = 0
  for (let i = 0; i < n; i++) {
    const x = (i - c) * 0.5
    const sinc = x === 0 ? 1 : Math.sin(Math.PI * x) / (Math.PI * x)
    const w = 0.42 - 0.5 * Math.cos((2 * Math.PI * i) / (n - 1)) + 0.08 * Math.cos((4 * Math.PI * i) / (n - 1))
    h[i] = 0.5 * sinc * w
    sum += h[i]
  }
  for (let i = 0; i < n; i++) h[i] /= sum
  return h
}

class Fir {
  constructor(h) { this.h = h; this.n = h.length; this.buf = new Float64Array(h.length); this.pos = 0 }
  reset() { this.buf.fill(0); this.pos = 0 }
  push(x) { this.pos = this.pos + 1 === this.n ? 0 : this.pos + 1; this.buf[this.pos] = x }
  out() {
    const h = this.h, b = this.buf, n = this.n
    let acc = 0, j = this.pos
    for (let i = 0; i < n; i++) {
      acc += h[i] * b[j]
      j = j === 0 ? n - 1 : j - 1
    }
    return acc
  }
}

/** Curve n at drive u (see header). `k` only matters for Classic. */
function shape(curve, u, k) {
  switch (curve) {
    case 0: {                                                              // Classic (Tone.Distortion)
      const x = u > 1 ? 1 : u < -1 ? -1 : u
      return ((3 + k) * x * (Math.PI / 9)) / (Math.PI + k * Math.abs(x))
    }
    case 1: return Math.tanh(u)                                            // Soft
    case 2: return u > 1 ? 1 : u < -1 ? -1 : u                             // Hard
    case 3: return u >= 0 ? 1 - Math.exp(-u) : -0.7 * (1 - Math.exp(u / 0.7)) // Diode
    case 4: return u >= 0 ? u / (1 + u) : u / (1 - 1.5 * u)                // Tube
    case 5: return Math.sin(u)                                             // Fold
    case 6: { const t = Math.tanh(u); return 0.5 * t + 0.5 * Math.abs(t) }  // Rectify
    case 7: {                                                              // Tape
      const a = u + (0.15 * u * u) / (1 + Math.abs(u))
      return (2 / Math.PI) * Math.atan((Math.PI / 2) * a)
    }
    default: {                                                             // Fuzz
      const v = u * 3
      const s = v >= 0 ? 1 - Math.exp(-v) : -0.6 * (1 - Math.exp(v / 0.6))
      // low-level sputter: small signals are squashed toward zero
      const gate = Math.abs(s) < 0.05 ? (Math.abs(s) / 0.05) * Math.abs(s) * Math.sign(s) : s
      return Math.tanh(2 * gate) / Math.tanh(2)
    }
  }
}

// Cabinets: [type, freq, Q, gainDb] biquads (type: 0 HP, 1 LP, 2 peak).
const CABS = [
  [],
  [[0, 80, 0.71, 0], [2, 1200, 1.0, 3], [2, 2800, 1.5, 4], [1, 5500, 0.9, 0]],                       // Combo 1×12 (open back)
  [[0, 70, 0.9, 0], [2, 110, 1.2, 4], [2, 400, 1.0, -3], [2, 2200, 1.2, 3], [1, 4500, 1.0, 0]],    // Stack 4×12 (closed)
  [[0, 40, 0.71, 0], [2, 80, 1.0, 3], [2, 700, 1.0, -2], [1, 3000, 0.71, 0]],                       // Bass 1×15
  [[0, 300, 0.71, 0], [2, 1500, 0.8, 6], [1, 3500, 0.71, 0]],                                       // Radio
]

/** RBJ cookbook biquad, normalised by a0 → [b0, b1, b2, a1, a2]. */
function biquad(type, f, q, gainDb, sr) {
  const w0 = (2 * Math.PI * Math.min(f, sr * 0.49)) / sr
  const cw = Math.cos(w0), sw = Math.sin(w0)
  const alpha = sw / (2 * q)
  let b0, b1, b2, a0, a1, a2
  if (type === 0) { b0 = (1 + cw) / 2; b1 = -(1 + cw); b2 = (1 + cw) / 2; a0 = 1 + alpha; a1 = -2 * cw; a2 = 1 - alpha }
  else if (type === 1) { b0 = (1 - cw) / 2; b1 = 1 - cw; b2 = (1 - cw) / 2; a0 = 1 + alpha; a1 = -2 * cw; a2 = 1 - alpha }
  else {
    const A = Math.pow(10, gainDb / 40)
    b0 = 1 + alpha * A; b1 = -2 * cw; b2 = 1 - alpha * A; a0 = 1 + alpha / A; a1 = -2 * cw; a2 = 1 - alpha / A
  }
  return [b0 / a0, b1 / a0, b2 / a0, a1 / a0, a2 / a0]
}

/** 1 / the peak magnitude of a biquad cascade over 20 Hz – 20 kHz (200
 *  log-spaced points): a cabinet colours the tone without raising the level. */
function cabNorm(coef, stages, sr) {
  if (!stages) return 1
  let peak = 0
  for (let i = 0; i < 200; i++) {
    const f = 20 * Math.pow(1000, i / 199)
    const w = (2 * Math.PI * Math.min(f, sr * 0.49)) / sr
    const c1 = Math.cos(w), s1 = Math.sin(w), c2 = Math.cos(2 * w), s2 = Math.sin(2 * w)
    let mag = 1
    for (let k = 0; k < stages; k++) {
      const j = 5 * k
      const nr = coef[j] + coef[j + 1] * c1 + coef[j + 2] * c2, ni = -(coef[j + 1] * s1 + coef[j + 2] * s2)
      const dr = 1 + coef[j + 3] * c1 + coef[j + 4] * c2, di = -(coef[j + 3] * s1 + coef[j + 4] * s2)
      mag *= Math.sqrt((nr * nr + ni * ni) / (dr * dr + di * di))
    }
    if (mag > peak) peak = mag
  }
  return peak > 0 ? 1 / peak : 1
}

class Drive extends AudioWorkletProcessor {
  constructor(options) {
    super()
    this.p = { amt: 0.4, mix: 1, curve: 0, cab: 0 }
    const hA = halfband(UP_TAPS_A), hB = halfband(UP_TAPS_B)
    this.ch = [0, 1].map(() => ({
      upA: new Fir(hA), dnA: new Fir(hA), upB: new Fir(hB), dnB: new Fir(hB),
      dcx: 0, dcy: 0, bq: Array.from({ length: 5 }, () => new Float64Array(4)),
      dry: new Float64Array(LATENCY + 1),
    }))
    this.widx = 0
    this.dirty = true
    const init = (options && options.processorOptions && options.processorOptions.init) || null
    if (init) for (const k in init) this.setParam(k, init[k])
    this.port.onmessage = e => {
      const d = e.data
      if (d.init) for (const k in d.init) this.setParam(k, d.init[k])
      else if ('k' in d) this.setParam(d.k, d.v)
    }
  }

  setParam(k, v) { if (k in this.p && Number.isFinite(v)) { this.p[k] = v; this.dirty = true } }

  recompute() {
    this.dirty = false
    const p = this.p, sr = sampleRate
    const amt = Math.min(1, Math.max(0, p.amt))
    this.curve = Math.min(8, Math.max(0, p.curve | 0))
    this.k = amt * 100
    this.drive = this.curve === 0 ? 1 : DB(amt * 36)
    this.trim = this.curve === 0 ? 1 : 0.5
    const cab = Math.min(CABS.length - 1, Math.max(0, p.cab | 0))
    if (cab !== this.cabNow) {
      this.cabNow = cab
      for (const c of this.ch) for (const s of c.bq) s.fill(0)
    }
    // flat [b0 b1 b2 a1 a2] × stages: no per-sample allocation
    const stages = CABS[cab]
    this.nStages = stages.length
    this.coef = new Float64Array(5 * stages.length)
    stages.forEach(([t, f, q, g], i) => this.coef.set(biquad(t, f, q, g, sr), 5 * i))
    this.cabGain = cabNorm(this.coef, stages.length, sr)
    const mix = Math.min(1, Math.max(0, p.mix))
    this.wet = Math.sin(mix * Math.PI / 2)
    this.dryG = Math.cos(mix * Math.PI / 2)
    this.dcR = 1 - (2 * Math.PI * 5) / sr
  }

  /** One channel's base-rate sample through drive + 4× curve + DC blocker. */
  clip(c, x) {
    const cv = this.curve, k = this.k
    const v = x * this.drive
    c.upA.push(v * 2); const a0 = c.upA.out()
    c.upA.push(0); const a1 = c.upA.out()
    c.upB.push(a0 * 2); const q0 = c.upB.out()
    c.upB.push(0); const q1 = c.upB.out()
    c.upB.push(a1 * 2); const q2 = c.upB.out()
    c.upB.push(0); const q3 = c.upB.out()
    c.dnB.push(shape(cv, q0, k))
    c.dnB.push(shape(cv, q1, k))
    const d0 = c.dnB.out()
    c.dnB.push(shape(cv, q2, k))
    c.dnB.push(shape(cv, q3, k))
    const d1 = c.dnB.out()
    c.dnA.push(d0)
    c.dnA.push(d1)
    let y = c.dnA.out() * this.trim
    if (cv !== 0) {
      const o = y - c.dcx + this.dcR * c.dcy
      c.dcx = y; c.dcy = o
      y = o
    }
    return y
  }

  cabinet(c, y) {
    const co = this.coef
    for (let i = 0; i < this.nStages; i++) {
      const j = 5 * i
      const s = c.bq[i]   // x1, x2, y1, y2 (direct form I)
      const o = co[j] * y + co[j + 1] * s[0] + co[j + 2] * s[1] - co[j + 3] * s[2] - co[j + 4] * s[3]
      s[1] = s[0]; s[0] = y; s[3] = s[2]; s[2] = o
      y = o
    }
    return y * this.cabGain
  }

  process(inputs, outputs) {
    const input = inputs[0], output = outputs[0]
    if (!output) return true
    const outL = output[0], outR = output[1] || output[0]
    const n = outL.length
    if (!input || input.length === 0) { outL.fill(0); if (outR !== outL) outR.fill(0); return true }
    const inL = input[0], inR = input[1] || input[0]
    if (this.dirty) this.recompute()
    const dlen = LATENCY + 1
    for (let i = 0; i < n; i++) {
      const w = this.widx
      let r = w - LATENCY
      if (r < 0) r += dlen
      this.widx = w + 1 === dlen ? 0 : w + 1
      for (let chn = 0; chn < 2; chn++) {
        const c = this.ch[chn]
        const x = chn === 0 ? inL[i] : inR[i]
        c.dry[w] = x
        const y = this.cabinet(c, this.clip(c, x))
        const o = y * this.wet + c.dry[r] * this.dryG
        if (chn === 0) outL[i] = o
        else if (outR !== outL) outR[i] = o
      }
    }
    return true
  }
}

registerProcessor('sf-drive', Drive)

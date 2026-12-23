// Kitbash — layered 16-pad drum machine. One AudioWorklet; canonical DSP for
// the native port crates/sf-dsp/src/inst/kitbash.rs (verified to match —
// change both together).
//
// 16 pads × 4 layers. Each layer is a sample with its own level, tune,
// start point, delay (offset in time, for stacking a click ahead of a body)
// and decay. A pad's Mode decides which layers a hit plays:
//   Stack     every layer at once (sub + click + noise + room = one kick)
//   Velocity  one layer, chosen by how hard you hit (soft → layer 1 …)
//   Cycle     one layer, the next one each hit (round robin)
//   Random    one layer, picked at random (seeded xorshift32)
// Per pad: level, pan, tune (added to the layer's), tone (one-pole: below 0
// darkens 20 kHz → 200 Hz, above 0 thins 20 Hz → 2 kHz), drive (tanh) and a
// choke group — a hit in group N cuts the other pads of group N (5 ms fade),
// e.g. a closed hat cutting an open hat.
//
// Voices: 32, oldest stolen. Every layer voice: 1 ms attack ramp, decay to
// −60 dB over `decay` seconds (the knob's maximum plays the whole sample),
// linear-interpolated playback at 2^(tune/12) × source rate / engine rate.
//
// Messages: {init: params} / {k, v} params; {sample: {slot, l, r, sr}} or
// {sample: {slot, clear: true}} (slot = pad × 4 + layer); {trig: {pad, vel,
// t}} where t is the context time of the hit (0 = now); {route: mask}.
//
// Outputs: 0 = the track; 1 + pad = that pad on its own. A pad whose bit is
// set in the route mask plays ONLY on its own output (the engine sends it to
// a bus, master or past the master chain); others play on output 0.

const PADS = 16
const LAYERS = 4
const SLOTS = PADS * LAYERS
const MAX_VOICES = 32
const SEED = 0x1f2e3d4c
const MUTE_DB = -60
const FULL_DECAY = 3.99      // decay knob at (or near) its max: no decay
const AUDITION_BASE = 16     // notes 16 + pad × 4 + layer audition one layer

class Kitbash extends AudioWorkletProcessor {
  constructor(options) {
    super()
    this.sr = sampleRate
    this.p = {}
    for (let i = 0; i < PADS; i++) {
      Object.assign(this.p, { [`p${i}_level`]: 0, [`p${i}_pan`]: 0, [`p${i}_tune`]: 0, [`p${i}_tone`]: 0, [`p${i}_drive`]: 0, [`p${i}_choke`]: 0, [`p${i}_mode`]: 0 })
      for (let j = 0; j < LAYERS; j++) {
        Object.assign(this.p, { [`p${i}l${j}_level`]: 0, [`p${i}l${j}_tune`]: 0, [`p${i}l${j}_start`]: 0, [`p${i}l${j}_delay`]: 0, [`p${i}l${j}_decay`]: 4 })
      }
    }
    this.sl = new Array(SLOTS).fill(null)   // Float32Array per slot (left)
    this.sr2 = new Array(SLOTS).fill(null)  // right (same array for mono)
    this.srate = new Float64Array(SLOTS)
    // voice pool (struct of arrays)
    const V = MAX_VOICES
    this.vOn = new Uint8Array(V)
    this.vPad = new Int32Array(V)
    this.vSlot = new Int32Array(V)
    this.vPos = new Float64Array(V)
    this.vStep = new Float64Array(V)
    this.vDelay = new Int32Array(V)
    this.vAge = new Int32Array(V)
    this.vEnv = new Float64Array(V)
    this.vDk = new Float64Array(V)
    this.vGain = new Float64Array(V)
    this.vChoke = new Int32Array(V)       // 0 = not choking, else samples left
    this.vStamp = new Float64Array(V)     // start order (steal the oldest)
    this.vLpL = new Float64Array(V); this.vLpR = new Float64Array(V)
    this.stamp = 0
    this.rr = new Int32Array(PADS)
    this.rng = SEED
    this.attLen = Math.max(1, Math.floor(0.001 * this.sr + 0.5))
    this.chokeLen = Math.max(1, Math.floor(0.005 * this.sr + 0.5))
    this.gl = new Float64Array(PADS); this.gr = new Float64Array(PADS)
    this.tone = new Float64Array(PADS); this.tg = new Float64Array(PADS)
    this.drv = new Float64Array(PADS); this.drvN = new Float64Array(PADS)
    this.queue = []                       // pending hits: {frame, pad, vel}
    this.route = 0                        // bit per pad: plays on its own output
    this.padL = new Float64Array(PADS); this.padR = new Float64Array(PADS)
    this.frame = 0                        // frames rendered so far
    const init = (options && options.processorOptions && options.processorOptions.init) || null
    if (init) for (const k in init) this.setParam(k, init[k])
    this.port.onmessage = e => {
      const d = e.data
      if (d.trig) this.enqueue(d.trig)
      else if (d.ping) this.port.postMessage({ pong: 1 })   // exports: everything posted before this has been handled
      else if (d.sample) this.setSample(d.sample)
      else if ('route' in d) this.route = d.route | 0
      else if (d.init) for (const k in d.init) this.setParam(k, d.init[k])
      else if ('k' in d) this.setParam(d.k, d.v)
    }
  }

  setParam(k, v) { if (k in this.p && Number.isFinite(v)) this.p[k] = v }

  setSample(s) {
    const i = s.slot | 0
    if (i < 0 || i >= SLOTS) return
    if (s.clear || !s.l || !s.l.length) { this.sl[i] = null; this.sr2[i] = null; return }
    this.sl[i] = s.l
    this.sr2[i] = s.r && s.r.length === s.l.length ? s.r : s.l
    this.srate[i] = s.sr > 0 ? s.sr : this.sr
  }

  enqueue(t) {
    const at = t.t > 0 ? Math.max(this.frame, Math.floor((t.t - currentTime) * this.sr + 0.5) + this.frame) : this.frame
    this.queue.push({ frame: at, pad: t.pad | 0, vel: t.vel })
    this.queue.sort((a, b) => a.frame - b.frame)
  }

  rand() {
    let x = this.rng
    x ^= x << 13; x >>>= 0
    x ^= x >>> 17
    x ^= x << 5; x >>>= 0
    this.rng = x
    return x / 4294967296
  }

  layerOn(pad, j) {
    return !!this.sl[pad * LAYERS + j] && this.p[`p${pad}l${j}_level`] > MUTE_DB
  }

  /** Start the layer voices of one hit. Notes 0–15 are the pads; notes
   *  16–79 audition ONE layer (16 + pad × 4 + layer) through its pad — its
   *  pan, tune, tone, drive and choke — so the editor hears the real sound. */
  hit(pad, vel) {
    if (pad >= AUDITION_BASE && pad < AUDITION_BASE + SLOTS) {
      const slot = pad - AUDITION_BASE
      pad = (slot / LAYERS) | 0
      this.choke(pad)
      if (this.sl[slot]) this.startVoice(pad, slot % LAYERS, Math.min(1, Math.max(0, vel)))
      return
    }
    if (pad < 0 || pad >= PADS) return
    vel = Math.min(1, Math.max(0, vel))
    const p = this.p
    this.choke(pad)
    const on = []
    for (let j = 0; j < LAYERS; j++) if (this.layerOn(pad, j)) on.push(j)
    if (!on.length) return
    const mode = Math.round(p[`p${pad}_mode`])
    let play
    if (mode === 1) play = [on[Math.min(on.length - 1, Math.floor(vel * on.length))]]
    else if (mode === 2) { play = [on[this.rr[pad] % on.length]]; this.rr[pad] = (this.rr[pad] + 1) % on.length }
    else if (mode === 3) play = [on[Math.min(on.length - 1, Math.floor(this.rand() * on.length))]]
    else play = on
    for (const j of play) this.startVoice(pad, j, vel)
  }

  /** Choke: a hit on `pad` cuts the other pads of its group (5 ms fade). */
  choke(pad) {
    const p = this.p
    const g = Math.round(p[`p${pad}_choke`])
    if (g > 0) {
      for (let v = 0; v < MAX_VOICES; v++) {
        if (this.vOn[v] && this.vPad[v] !== pad && Math.round(p[`p${this.vPad[v]}_choke`]) === g && this.vChoke[v] === 0) {
          this.vChoke[v] = this.chokeLen
        }
      }
    }
  }

  startVoice(pad, j, vel) {
    const p = this.p
    const slot = pad * LAYERS + j
    const len = this.sl[slot].length
    // free voice, else steal the oldest
    let v = -1
    for (let k = 0; k < MAX_VOICES; k++) if (!this.vOn[k]) { v = k; break }
    if (v < 0) {
      v = 0
      for (let k = 1; k < MAX_VOICES; k++) if (this.vStamp[k] < this.vStamp[v]) v = k
    }
    const tune = p[`p${pad}_tune`] + p[`p${pad}l${j}_tune`]
    this.vOn[v] = 1
    this.vPad[v] = pad
    this.vSlot[v] = slot
    this.vPos[v] = Math.min(0.95, Math.max(0, p[`p${pad}l${j}_start`])) * len
    this.vStep[v] = Math.pow(2, tune / 12) * this.srate[slot] / this.sr
    this.vDelay[v] = Math.floor(Math.min(0.05, Math.max(0, p[`p${pad}l${j}_delay`])) * this.sr + 0.5)
    this.vAge[v] = 0
    this.vEnv[v] = 1
    const dec = p[`p${pad}l${j}_decay`]
    this.vDk[v] = dec >= FULL_DECAY ? 1 : Math.exp(Math.log(0.001) / (Math.max(0.01, dec) * this.sr))
    this.vGain[v] = vel * Math.pow(10, (p[`p${pad}_level`] + p[`p${pad}l${j}_level`]) / 20)
    this.vChoke[v] = 0
    this.vStamp[v] = ++this.stamp
    this.vLpL[v] = 0; this.vLpR[v] = 0
  }

  process(inputs, outputs) {
    const out = outputs[0]
    const oL = out[0], oR = out[1] || out[0]
    const n = oL.length
    oL.fill(0); if (oR !== oL) oR.fill(0)
    const route = this.route, padL = this.padL, padR = this.padR
    if (route) for (let i = 0; i < PADS; i++) if (route & (1 << i) && outputs[1 + i]) for (const c of outputs[1 + i]) c.fill(0)
    const p = this.p, sr = this.sr, TWO_PI = 2 * Math.PI
    // per-pad derived values for this block (preallocated: no garbage on
    // the audio thread)
    const gl = this.gl, gr = this.gr, tone = this.tone, tg = this.tg, drv = this.drv, drvN = this.drvN
    for (let i = 0; i < PADS; i++) {
      const pan = Math.min(1, Math.max(-1, p[`p${i}_pan`]))
      gl[i] = Math.min(1, 1 - pan); gr[i] = Math.min(1, 1 + pan)
      const t = Math.min(1, Math.max(-1, p[`p${i}_tone`]))
      tone[i] = t
      const fc = t < 0 ? 20000 * Math.pow(200 / 20000, -t) : 20 * Math.pow(2000 / 20, t)
      tg[i] = 1 - Math.exp(-TWO_PI * Math.min(fc, sr * 0.45) / sr)
      const d = Math.min(1, Math.max(0, p[`p${i}_drive`]))
      drv[i] = 1 + d * 9
      drvN[i] = d > 0 ? 1 / Math.tanh(drv[i]) : 1
    }
    const att = this.attLen, chk = this.chokeLen
    for (let k = 0; k < n; k++) {
      const f = this.frame + k
      while (this.queue.length && this.queue[0].frame <= f) { const h = this.queue.shift(); this.hit(h.pad, h.vel) }
      let sumL = 0, sumR = 0
      for (let v = 0; v < MAX_VOICES; v++) {
        if (!this.vOn[v]) continue
        if (this.vDelay[v] > 0) { this.vDelay[v]--; continue }
        const slot = this.vSlot[v], L = this.sl[slot], R = this.sr2[slot]
        if (!L) { this.vOn[v] = 0; continue }
        const pos = this.vPos[v]
        const i0 = Math.floor(pos)
        if (i0 >= L.length - 1) { this.vOn[v] = 0; continue }
        const fr = pos - i0
        let xl = L[i0] + (L[i0 + 1] - L[i0]) * fr
        let xr = R[i0] + (R[i0 + 1] - R[i0]) * fr
        const pad = this.vPad[v]
        // tone (one-pole LP, or HP = x − LP)
        if (tone[pad] !== 0) {
          this.vLpL[v] += (xl - this.vLpL[v]) * tg[pad]
          this.vLpR[v] += (xr - this.vLpR[v]) * tg[pad]
          if (tone[pad] < 0) { xl = this.vLpL[v]; xr = this.vLpR[v] }
          else { xl -= this.vLpL[v]; xr -= this.vLpR[v] }
        }
        if (drvN[pad] !== 1) { xl = Math.tanh(drv[pad] * xl) * drvN[pad]; xr = Math.tanh(drv[pad] * xr) * drvN[pad] }
        const age = this.vAge[v]
        let g = this.vGain[v] * this.vEnv[v] * (age < att ? (age + 1) / att : 1)
        if (this.vChoke[v] > 0) g *= this.vChoke[v] / chk
        if (route & (1 << pad)) { padL[pad] += xl * g * gl[pad]; padR[pad] += xr * g * gr[pad] }
        else { sumL += xl * g * gl[pad]; sumR += xr * g * gr[pad] }
        this.vAge[v] = age + 1
        this.vEnv[v] *= this.vDk[v]
        this.vPos[v] = pos + this.vStep[v]
        if (this.vChoke[v] > 0 && --this.vChoke[v] === 0) this.vOn[v] = 0
        else if (this.vEnv[v] < 1e-4) this.vOn[v] = 0
      }
      oL[k] = sumL
      if (oR !== oL) oR[k] = sumR
      if (route) for (let i = 0; i < PADS; i++) {
        if (!(route & (1 << i))) continue
        const po = outputs[1 + i]
        if (po) { po[0][k] = padL[i]; if (po[1]) po[1][k] = padR[i] }
        padL[i] = 0; padR[i] = 0
      }
    }
    this.frame += n
    return true
  }
}

registerProcessor('sf-kitbash', Kitbash)

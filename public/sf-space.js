// Reverb types other than Classic — AudioWorklet host for public/space.wasm
// (crates/space-wasm, the same Rust DSP the desktop engine links).
//
// processorOptions: {module, init: params, bpm, offline, sample: {l, r, sr}|null}
// Messages: {k, v, t} param, t = context time (0 = now; exports post ahead of
// the render, so changes are queued to the exact frame); {bpm}; {end: 1}.

class SfSpace extends AudioWorkletProcessor {
  constructor(options) {
    super()
    const o = (options && options.processorOptions) || {}
    const x = this.x = new WebAssembly.Instance(o.module, {}).exports
    this.h = x.create(sampleRate)
    this.strp = x.alloc(64)
    this.q = []; this.qi = 0; this.frame = 0; this.live = true
    if (o.bpm) x.set_tempo(this.h, o.bpm)
    if (o.sample) this.sample(o.sample)
    for (const k in o.init || {}) this.param(k, o.init[k])
    if (o.offline) x.settle(this.h)
    this.pl = x.left(this.h); this.pr = x.right(this.h)
    this.port.onmessage = e => {
      const d = e.data
      if ('k' in d) { if (d.t > currentTime) this.enqueue(d); else this.param(d.k, d.v) }
      else if (d.bpm) x.set_tempo(this.h, d.bpm)
      else if (d.ping) this.port.postMessage({ pong: 1 })
      else if (d.end) this.live = false
    }
  }
  param(k, v) {
    if (k.length > 63 || !Number.isFinite(v)) return
    const b = new Uint8Array(this.x.memory.buffer, this.strp, k.length)
    for (let i = 0; i < k.length; i++) b[i] = k.charCodeAt(i) & 127
    this.x.set_param(this.h, this.strp, k.length, v)
  }
  sample(s) {
    const x = this.x, n = s.l.length
    const pl = x.alloc(n * 4), pr = s.r ? x.alloc(n * 4) : 0
    new Float32Array(x.memory.buffer, pl, n).set(s.l)
    if (pr) new Float32Array(x.memory.buffer, pr, n).set(s.r)
    x.set_sample(this.h, pl, pr, n, s.sr)
    x.dealloc(pl, n * 4); if (pr) x.dealloc(pr, n * 4)
  }
  enqueue(d) {
    d.f = this.frame + Math.max(0, Math.round((d.t - currentTime) * sampleRate))
    const q = this.q
    let i = q.length
    while (i > this.qi && q[i - 1].f > d.f) i--
    q.splice(i, 0, d)
  }
  process(inputs, outputs) {
    if (!this.live) return false
    const inp = inputs[0], IL = inp && inp[0], IR = (inp && inp[1]) || IL
    const L = outputs[0][0], R = outputs[0][1] || L
    const n = L.length, x = this.x
    let at = 0
    while (at < n) {
      while (this.qi < this.q.length && this.q[this.qi].f <= this.frame + at) { const d = this.q[this.qi++]; this.param(d.k, d.v) }
      let len = Math.min(128, n - at)
      if (this.qi < this.q.length) len = Math.min(len, this.q[this.qi].f - this.frame - at)
      // views are remade each time: the wasm memory moves when it grows
      const l = new Float32Array(x.memory.buffer, this.pl, len), r = new Float32Array(x.memory.buffer, this.pr, len)
      if (IL) { l.set(IL.subarray(at, at + len)); r.set(IR.subarray(at, at + len)) } else { l.fill(0); r.fill(0) }
      x.process(this.h, len)
      L.set(l, at)
      if (R !== L) R.set(r, at)
      at += len
    }
    if (this.qi > 512) { this.q.splice(0, this.qi); this.qi = 0 }
    this.frame += n
    return true
  }
}

registerProcessor('sf-space', SfSpace)

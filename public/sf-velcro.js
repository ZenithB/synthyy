// Velcro — AudioWorklet host for public/velcro.wasm (crates/velcro-wasm, the
// same Rust DSP the desktop engine links). One wasm instance per synth.
//
// processorOptions: {module: WebAssembly.Module, init: params, data: {k: str}, bpm}
// Messages: {k, v, t} param; {data: k, v: string}; {bpm};
//   {on: pitch, v, t} / {off: pitch, t} / {trig: pitch, d, v, t} — t is context
//   time (0/absent = now) and events land on the exact frame, live and in
//   exports (the offline clock posts everything before rendering starts);
//   {sample: {slot, l, r, sr}} (l null = clear); {mon: true} → posts back a
//   Float32Array (docs/VELCRO.md "Monitor").

class SfVelcro extends AudioWorkletProcessor {
  constructor(options) {
    super()
    const o = (options && options.processorOptions) || {}
    const x = this.x = new WebAssembly.Instance(o.module, {}).exports
    this.h = x.create()
    this.strp = x.alloc(256)
    this.q = []; this.qi = 0
    this.frame = 0
    if (o.bpm) x.set_tempo(this.h, o.bpm)
    for (const k in o.init || {}) this.param(k, o.init[k])
    for (const k in o.data || {}) this.data(k, o.data[k])
    x.prepare(this.h, sampleRate)
    this.pl = x.left(this.h); this.pr = x.right(this.h)
    this.port.onmessage = e => {
      const d = e.data
      if ('k' in d || 'on' in d || 'off' in d || 'trig' in d) {
        if (d.t > currentTime) this.enqueue(d); else this.apply(d)
      } else if ('data' in d) this.data(d.data, d.v)
      else if (d.sample) this.sample(d.sample)
      else if (d.bpm) x.set_tempo(this.h, d.bpm)
      else if (d.ping) this.port.postMessage({ pong: 1 })   // everything posted before this has been handled
      else if (d.mon) this.port.postMessage(new Float32Array(x.memory.buffer, x.monitor(this.h), 1024).slice())
    }
  }

  ascii(s, p) { const b = new Uint8Array(this.x.memory.buffer, p, s.length); for (let i = 0; i < s.length; i++) b[i] = s.charCodeAt(i) & 127 }
  param(k, v) { if (k.length < 256 && Number.isFinite(v)) { this.ascii(k, this.strp); this.x.set_param(this.h, this.strp, k.length, v) } }
  data(k, v) {
    v = String(v || '')
    const p = this.x.alloc(v.length + 1)
    this.ascii(v, p); this.ascii(k, this.strp)
    this.x.set_data(this.h, this.strp, k.length, p, v.length)
    this.x.dealloc(p, v.length + 1)
  }
  sample(s) {
    const x = this.x, n = s.l ? s.l.length : 0
    if (!n) { x.set_sample(this.h, s.slot, 0, 0, 0, 0); return }
    const pl = x.alloc(n * 4), pr = s.r ? x.alloc(n * 4) : 0
    new Float32Array(x.memory.buffer, pl, n).set(s.l)
    if (pr) new Float32Array(x.memory.buffer, pr, n).set(s.r)
    x.set_sample(this.h, s.slot, pl, pr, n, s.sr)
    x.dealloc(pl, n * 4); if (pr) x.dealloc(pr, n * 4)
  }

  enqueue(d) {
    d.f = this.frame + Math.max(0, Math.round((d.t - currentTime) * sampleRate))
    const q = this.q
    let i = q.length
    while (i > this.qi && q[i - 1].f > d.f) i--   // stable: same frame keeps post order
    q.splice(i, 0, d)
  }
  apply(d) {
    const x = this.x, h = this.h
    if ('k' in d) this.param(d.k, d.v)
    else if ('on' in d) x.note_on(h, d.on, d.v)
    else if ('off' in d) x.note_off(h, d.off)
    else x.trigger(h, d.trig, d.d, d.v)
  }

  process(_in, outputs) {
    const L = outputs[0][0], R = outputs[0][1] || L
    const n = L.length, x = this.x
    let at = 0
    while (at < n) {
      while (this.qi < this.q.length && this.q[this.qi].f <= this.frame + at) this.apply(this.q[this.qi++])
      let len = Math.min(128, n - at)
      if (this.qi < this.q.length) len = Math.min(len, this.q[this.qi].f - this.frame - at)
      x.process(this.h, len)
      const m = x.memory.buffer   // refetched: it moves when the wasm heap grows
      L.set(new Float32Array(m, this.pl, len), at)
      if (R !== L) R.set(new Float32Array(m, this.pr, len), at)
      at += len
    }
    if (this.qi > 512) { this.q.splice(0, this.qi); this.qi = 0 }
    this.frame += n
    return true
  }
}

registerProcessor('sf-velcro', SfVelcro)

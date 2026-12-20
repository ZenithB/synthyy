// Grab tap — a retroactive recorder. One node per track / bus output and one
// on the master: it keeps the last few seconds of whatever passes through it
// in a stereo ring, so "Grab" works AFTER you heard the sound (nothing needs
// to be armed first). The main thread asks for the window with
// {get: reqId}; the reply carries both channels in chronological order (the
// buffers are transferred) and the context time of the last sample, which
// src/audio/grab.ts uses to line bar grabs up with the transport.
//
// Pure capture: the output is silence (it only exists so the node is pulled).
// Memory: seconds × sampleRate × 2 channels × 4 bytes (8 s @ 48 kHz ≈ 3 MB).

class Grab extends AudioWorkletProcessor {
  constructor(options) {
    super()
    const sec = (options && options.processorOptions && options.processorOptions.seconds) || 8
    this.len = Math.max(128, Math.ceil(sec * sampleRate))
    this.l = new Float32Array(this.len)
    this.r = new Float32Array(this.len)
    this.w = 0          // next write index
    this.filled = 0     // samples written so far (caps at len)
    this.endTime = 0    // context time just after the last written sample
    this.port.onmessage = e => {
      const d = e.data
      if (d && d.get !== undefined) this.reply(d.get)
    }
  }

  reply(id) {
    const n = this.filled
    const l = new Float32Array(n), r = new Float32Array(n)
    // oldest → newest: the oldest sample sits at w when the ring is full
    const start = n === this.len ? this.w : 0
    const first = Math.min(n, this.len - start)
    l.set(this.l.subarray(start, start + first), 0)
    r.set(this.r.subarray(start, start + first), 0)
    if (first < n) {
      l.set(this.l.subarray(0, n - first), first)
      r.set(this.r.subarray(0, n - first), first)
    }
    this.port.postMessage({ id, l, r, endTime: this.endTime, sampleRate }, [l.buffer, r.buffer])
  }

  process(inputs) {
    const inp = inputs[0]
    const a = inp && inp[0], b = inp && (inp[1] || inp[0])
    const n = (a && a.length) || 128
    let w = this.w
    const len = this.len
    for (let i = 0; i < n; i++) {
      this.l[w] = a ? a[i] : 0
      this.r[w] = b ? b[i] : 0
      w = w + 1 === len ? 0 : w + 1
    }
    this.w = w
    this.filled = Math.min(len, this.filled + n)
    this.endTime = currentTime + n / sampleRate
    return true
  }
}

registerProcessor('sf-grab', Grab)

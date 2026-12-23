// Velcro's canvases: wavetable, sample, filter response, envelope, point
// graphs, LFO, output scope. All are drawn by the store's single loop.

import React, { useEffect, useMemo, useRef, useState } from 'react'
import { getSampleBuffer } from '../../audio/samples'
import { valueFromSpec } from '../../audio/schema'
import { LFO_SHAPES, WT_CUSTOM, vOscSlot, vSlotKey, vspec } from '../../audio/velcro/params'
import { clamp } from '../../types'
import { beginVDrag } from '../widgets'
import { Canvas, Colors, Mon, Pt, canvasSrc, curve, dragNorm, fmtPts, parsePts, srcColor, useData, useFrame, useKeys, useLayer, useParam, useStore } from './core'
import { customFrames, previewFrames, previewResponse } from './tables'

type G = CanvasRenderingContext2D
const line = (g: G, n: number, x: (i: number) => number, y: (i: number) => number) => {
  g.beginPath()
  for (let i = 0; i < n; i++) i ? g.lineTo(x(i), y(i)) : g.moveTo(x(i), y(i))
}
const alpha = (g: G, a: number, f: () => void) => { g.globalAlpha = a; f(); g.globalAlpha = 1 }

/** Decoded sample, retrying while it loads from the library. */
export function useBuffer(id: string): AudioBuffer | undefined {
  const [, bump] = useState(0)
  const buf = id ? getSampleBuffer(id) : undefined
  useEffect(() => {
    if (!id || buf) return
    const t = setInterval(() => { if (getSampleBuffer(id)) { bump(n => n + 1); clearInterval(t) } }, 300)
    return () => clearInterval(t)
  }, [id, buf])
  return buf
}

/** Monitor waveform if it holds a signal. */
const liveWave = (mon: Mon, o: number) => {
  if (!mon) return null
  const w = mon.subarray(64 + o * 128, 192 + o * 128)
  for (let i = 0; i < 128; i += 5) if (Math.abs(w[i]) > 1e-4) return w
  return null
}

export function useFrames(o: number): Float32Array[] {
  const wt = useParam('abc'[o] + '_wt')
  const id = useLayer(vSlotKey(vOscSlot(o)))
  const cycles = useData('wtn' + o)
  const buf = useBuffer(wt === WT_CUSTOM ? id : '')
  return useMemo(() => wt === WT_CUSTOM ? (buf ? customFrames(buf, +cycles) : previewFrames(0).slice(0, 1)) : previewFrames(wt), [wt, buf, cycles])
}

export function WaveDisplay({ o, stack }: { o: number; stack: boolean }) {
  const s = useStore(), k = 'abc'[o] + '_pos'
  const pos = useParam(k), on = useParam('abc'[o] + '_on')
  const frames = useFrames(o)
  return (
    <Canvas className="v-wave" deps={[frames, pos, stack, on]} data-vdst={k}
      data-info="Drag up or down to move through the wavetable"
      onPointerDown={e => { const p0 = pos, y0 = e.clientY; if (e.button !== 0) return; e.preventDefault(); beginVDrag(ev => s.set(k, clamp(p0 + (y0 - ev.clientY) / (ev.shiftKey ? 900 : 160), 0, 1))) }}
      draw={(g, w, h, mon, c) => {
        const at = mon && mon[0] > 0 ? mon[42 + o] : pos, F = frames.length
        const cur = frames[Math.round(at * (F - 1))]
        const wave = liveWave(mon, o) ?? cur
        if (!stack) {
          g.strokeStyle = c.grid; g.lineWidth = 1
          line(g, 2, i => i * w, () => h / 2); g.stroke()
          const X = (i: number) => 6 + i / 127 * (w - 12), Y = (i: number) => h / 2 - wave[i] * (h / 2 - 8)
          line(g, 128, X, Y); g.lineTo(X(127), h / 2); g.lineTo(X(0), h / 2); g.closePath()
          g.fillStyle = c.accent; alpha(g, 0.14, () => g.fill())
          line(g, 128, X, Y); g.strokeStyle = c.accent; g.lineWidth = 1.8; g.stroke()
          return
        }
        // stacked view: table frames recede up and to the right
        const dx = w * 0.26, dy = h * 0.5, fw = w - dx - 16, amp = h * 0.17
        const place = (z: number) => [8 + z * dx, h - 8 - amp - z * dy] as const
        const row = (f: Float32Array, z: number, step: number) => {
          const [x, y] = place(z)
          line(g, Math.floor(127 / step) + 1, i => x + i * step / 127 * fw, i => y - f[i * step] * amp)
        }
        g.lineWidth = 1; g.strokeStyle = c.dim
        for (let i = F - 1; i >= 0; i--) alpha(g, 0.16 + 0.3 * (1 - i / F), () => { row(frames[i], F > 1 ? i / (F - 1) : 0, 2); g.stroke() })
        const z = F > 1 ? at : 0
        row(wave, z, 1)
        const [x, y] = place(z)
        g.strokeStyle = c.accent; g.lineWidth = 2; g.stroke()
        g.lineTo(x + fw, y); g.lineTo(x, y); g.closePath(); g.fillStyle = c.accent; alpha(g, 0.16, () => g.fill())
      }} />
  )
}

const peaks = new WeakMap<AudioBuffer, Float32Array>()
function peaksOf(b: AudioBuffer) {
  let p = peaks.get(b)
  if (!p) {
    p = new Float32Array(512)
    const d = b.getChannelData(0), n = d.length / 512, hop = Math.max(1, Math.floor(n / 64))
    for (let i = 0; i < 512; i++) { let m = 0; for (let j = Math.floor(i * n); j < (i + 1) * n; j += hop) m = Math.max(m, Math.abs(d[j] ?? 0)); p[i] = m }
    peaks.set(b, p)
  }
  return p
}

export function SampleDisplay({ o, id, name }: { o: number; id: string; name: string }) {
  const s = useStore(), k = 'abc'[o] + '_'
  const type = useParam(k + 'type'), loop = useParam(k + 'loop')
  const st = useParam(k + 'st'), en = useParam(k + 'en'), ls = useParam(k + 'ls'), le = useParam(k + 'le'), sp = useParam(k + 'spos')
  const buf = useBuffer(id)
  const scan = type >= 3
  const marks: [string, number, 'top' | 'bottom'][] = [
    [k + 'st', st, 'top'], [k + 'en', en, 'top'], ...(loop ? [[k + 'ls', ls, 'bottom'], [k + 'le', le, 'bottom']] as [string, number, 'bottom'][] : []),
    ...(scan ? [[k + 'spos', sp, 'top']] as [string, number, 'top'][] : []),
  ]
  return (
    <Canvas className="v-wave" deps={[buf, st, en, ls, le, sp, loop, scan, name]}
      data-info="Drag the markers: start and end at the top, loop at the bottom. Drop a sample here to load it"
      onPointerDown={e => {
        const r = e.currentTarget.getBoundingClientRect()
        const x = (e.clientX - r.left) / r.width, y = (e.clientY - r.top) / r.height
        const near = marks.map(m => ({ k: m[0], d: Math.abs(m[1] - x) + ((m[2] === 'top') === (y < 0.55) ? 0 : 0.15) })).sort((a, b) => a.d - b.d)[0]
        const lim: Record<string, [number, number]> = { [k + 'st']: [0, en], [k + 'en']: [st, 1], [k + 'ls']: [0, le], [k + 'le']: [ls, 1] }
        dragNorm(e, nx => { const [a, b] = lim[near.k] ?? [0, 1]; s.set(near.k, clamp(nx, a, b)) })
      }}
      draw={(g, w, h, mon, c) => {
        if (!buf) {
          g.fillStyle = c.dim; g.font = '11px sans-serif'; g.textAlign = 'center'
          g.fillText(id ? 'Loading sample…' : 'Drop a sample here, or choose one above', w / 2, h / 2 + 4); return
        }
        const p = peaksOf(buf), mid = h / 2
        for (let x = 0; x < w; x += 2) {
          const n = x / w, a = p[Math.floor(n * 511)] * (h / 2 - 10)
          g.fillStyle = c.accent; g.globalAlpha = n >= st && n <= en ? 0.8 : 0.22
          g.fillRect(x, mid - a, 1.4, Math.max(1, a * 2))
        }
        g.globalAlpha = 1
        if (loop) { g.fillStyle = c.accent2; alpha(g, 0.16, () => g.fillRect(ls * w, 0, (le - ls) * w, h)) }
        for (const [key, v, side] of marks) {
          const x = clamp(v * w, 1, w - 1)
          g.fillStyle = g.strokeStyle = key.endsWith('spos') ? c.text : side === 'top' ? c.accent : c.accent2
          g.lineWidth = 1.2; line(g, 2, () => x, i => i * h); g.stroke()
          const d = /(en|le)$/.test(key) ? -1 : 1, y = side === 'top' ? 0 : h - 9
          g.fillRect(d > 0 ? x : x - 7, y, 7, 9)
        }
        const ph = mon && mon[0] > 0 ? mon[45 + o] : -1
        if (ph > 0) { g.strokeStyle = c.text; g.lineWidth = 1.6; line(g, 2, () => ph * w, i => i * h); g.stroke() }
      }} />
  )
}

export function FilterDisplay({ f }: { f: 1 | 2 }) {
  const s = useStore(), k = `f${f}_`
  const type = useParam(k + 'type'), cut = useParam(k + 'cut'), res = useParam(k + 'res'), vr = useParam(k + 'var'), on = useParam(k + 'on')
  const resp = useMemo(() => previewResponse(type, cut, res, vr), [type, cut, res, vr])
  const cx = Math.log(cut / 20) / Math.log(1000)
  return (
    <Canvas className="v-filt" deps={[resp, on]} data-vdst={k + 'cut'}
      data-info="Drag sideways for cutoff, up and down for resonance"
      onPointerDown={e => {
        const r = e.currentTarget.getBoundingClientRect(), x0 = (e.clientX - r.left) / r.width, y0 = (e.clientY - r.top) / r.height
        dragNorm(e, (x, y) => s.patch({ [k + 'cut']: valueFromSpec(vspec(k + 'cut'), cx + x - x0), [k + 'res']: clamp(res + (y0 - y) * 1.2, 0, 1) }, 'Filter sweep'), undefined, false)
      }}
      draw={(g, w, h, mon, c) => {
        const m = mon && on && mon[0] > 0 ? mon.subarray(448 + (f - 1) * 128, 576 + (f - 1) * 128) : null
        const d = m && m.some(v => v !== 0) ? m : resp
        const Y = (dbv: number) => clamp(h * 0.36 - dbv / 48 * h * 0.62, 2, h - 1)
        g.strokeStyle = c.grid; g.lineWidth = 1
        for (const hz of [100, 1000, 10000]) { const x = Math.log(hz / 20) / Math.log(1000) * w; line(g, 2, () => x, i => i * h); g.stroke() }
        line(g, 2, i => i * w, () => Y(0)); g.stroke()
        const X = (i: number) => i / 127 * w
        line(g, 128, X, i => Y(d[i])); g.lineTo(w, h); g.lineTo(0, h); g.closePath()
        g.fillStyle = c.accent2; alpha(g, 0.2, () => g.fill())
        line(g, 128, X, i => Y(d[i])); g.strokeStyle = c.accent2; g.lineWidth = 1.8; g.stroke()
        const n = mon && on && mon[0] > 0 ? mon[47 + f] : cx
        const x = clamp(n, 0, 1) * w, y = Y(d[Math.round(clamp(n, 0, 1) * 127)])
        g.beginPath(); g.arc(x, y, 3.6, 0, 7); g.fillStyle = c.text; g.fill()
      }} />
  )
}

// ---------------- curves ----------------

export function evalPts(p: Pt[], x: number): number {
  if (!p.length) return 0
  if (x <= p[0].x) return p[0].y
  for (let i = 1; i < p.length; i++) if (x <= p[i].x) {
    const a = p[i - 1], b = p[i], d = b.x - a.x
    return d < 1e-6 ? b.y : a.y + (b.y - a.y) * curve((x - a.x) / d, a.c)
  }
  return p[p.length - 1].y
}

export function EnvEditor({ n }: { n: number }) {
  const s = useStore(), k = `e${n}_`
  const names = ['dly', 'a', 'h', 'd', 's', 'r', 'ac', 'dc', 'rc']
  useKeys(names.map(x => k + x))
  const v = Object.fromEntries(names.map(x => [x, s.get(k + x)])) as Record<string, number>
  const total = v.dly + v.a + v.h + v.d + v.r
  const frozen = useRef<number | null>(null)
  const span = frozen.current ?? Math.max(0.05, total * 1.22)
  const hold = span * 0.12 // drawn length of the sustain stage
  const t1 = v.dly, t2 = t1 + v.a, t3 = t2 + v.h, t4 = t3 + v.d, t5 = t4 + hold, t6 = t5 + v.r
  const PAD = 8
  const pts = (w: number, h: number) => {
    const X = (t: number) => PAD + t / span * (w - PAD * 2), Y = (y: number) => h - PAD - y * (h - PAD * 2 - 8)
    return { X, Y,
      peak: [X(t2), Y(1)], hold: [X(t3), Y(1)], dec: [X(t4), Y(v.s)], rel: [X(t6), Y(0)], start: [X(t1), Y(0)],
      ac: [X(t1 + v.a / 2), Y(curve(0.5, v.ac))], dc: [X(t3 + v.d / 2), Y(1 - (1 - v.s) * curve(0.5, v.dc))], rc: [X(t5 + v.r / 2), Y(v.s * (1 - curve(0.5, v.rc)))] } as Record<string, any>
  }
  const level = (t: number) => t < t1 ? 0 : t < t2 ? curve((t - t1) / v.a, v.ac) : t < t3 ? 1 : t < t4 ? 1 - (1 - v.s) * curve((t - t3) / v.d, v.dc) : t < t5 ? v.s : t < t6 ? v.s * (1 - curve((t - t5) / v.r, v.rc)) : 0
  const HANDLES = ['dec', 'peak', 'rel', 'hold', 'start', 'ac', 'dc', 'rc']
  return (
    <Canvas className="v-env" deps={[n, ...names.map(x => v[x]), span]}
      data-info="Drag the points for times and sustain, the small handles for curves"
      onPointerDown={e => {
        const el = e.currentTarget, w = el.clientWidth, h = el.clientHeight, r = el.getBoundingClientRect()
        const mx = (e.clientX - r.left) / r.width * w, my = (e.clientY - r.top) / r.height * h, p = pts(w, h)
        const hit = HANDLES.map(id => ({ id, d: Math.hypot(p[id][0] - mx, p[id][1] - my) - (id.length > 2 ? 3 : 0) })).sort((a, b) => a.d - b.d)[0]
        if (hit.d > 22 || e.button !== 0) return
        frozen.current = span
        const time = (x: number) => (x * w - PAD) / (w - PAD * 2) * span
        const put = (key: string, val: number) => { const sp = vspec(k + key); s.set(k + key, clamp(val, sp.min, sp.max)) }
        const c0 = v[hit.id], y0 = my / h
        dragNorm(e, (x, y) => {
          const t = time(x), lv = clamp(1 - (y * h - PAD - 8) / (h - PAD * 2 - 8), 0, 1)
          if (hit.id === 'start') put('dly', t)
          else if (hit.id === 'peak') put('a', t - t1)
          else if (hit.id === 'hold') put('h', t - t2)
          else if (hit.id === 'rel') put('r', t - t5)
          else if (hit.id === 'dec') s.patch({ [k + 'd']: clamp(t - t3, 0.001, 32), [k + 's']: lv }, 'Edit envelope')
          else put(hit.id, c0 + (y0 - y) * (hit.id === 'ac' ? 2 : -2))
        }, () => { frozen.current = null; s.set(k + 's', s.get(k + 's')) }, false)
      }}
      draw={(g, w, h, mon, c) => {
        const p = pts(w, h), col = canvasSrc(n)
        g.strokeStyle = c.grid; g.lineWidth = 1
        const step = [0.01, 0.05, 0.1, 0.5, 1, 5, 10].find(q => span / q < 9) ?? 20
        g.fillStyle = c.dim; g.font = '9px sans-serif'
        for (let t = step; t < span; t += step) {
          line(g, 2, () => p.X(t), i => i * h); g.stroke()
          g.fillText(t < 1 ? `${Math.round(t * 1000)}ms` : `${+t.toFixed(1)}s`, p.X(t) + 3, 9)
        }
        const N = Math.floor((w - PAD * 2) / 1.5)
        const path = () => {
          const ts = [...Array.from({ length: N + 1 }, (_, i) => i / N * Math.min(span, t6)), t1, t2, t3, t4, t5, t6].sort((a, b) => a - b)
          line(g, ts.length, i => p.X(ts[i]), i => p.Y(level(ts[i])))
        }
        path(); g.lineTo(p.X(t6), p.Y(0)); g.lineTo(p.X(0), p.Y(0)); g.closePath(); g.fillStyle = col; alpha(g, 0.15, () => g.fill())
        path(); g.strokeStyle = col; g.lineWidth = 1.8; g.stroke()
        for (const id of HANDLES) {
          const small = id.length === 2
          g.beginPath(); g.arc(p[id][0], p[id][1], small ? 2.6 : 4, 0, 7)
          g.fillStyle = small ? c.dim : c.bg; g.fill()
          if (!small) { g.strokeStyle = col; g.lineWidth = 1.6; g.stroke() }
        }
        const at = mon ? mon[31 + n] : -1
        if (at >= 0) {
          const i = Math.min(5, Math.floor(at)), fr = at - i, seg = [[0, t1], [t1, t2], [t2, t3], [t3, t4], [t4, t5], [t5, t6]][i]
          g.beginPath(); g.arc(p.X(seg[0] + (seg[1] - seg[0]) * fr), p.Y(clamp(mon![1 + n], 0, 1)), 4, 0, 7); g.fillStyle = c.text; g.fill()
        }
      }} />
  )
}

/** Editable graph over a data key. `path` = free 2-D points in drawn order. */
export function PointEditor({ dataKey, fallback, color, grid = 4, tool = 'points', path = false, live, info }: {
  dataKey: string; fallback: string; color: (c: Colors) => string; grid?: number; tool?: 'points' | 'steps'; path?: boolean
  live?: (mon: Float32Array) => [number, number]; info?: string
}) {
  const s = useStore(), value = useData(dataKey)
  const pts = useMemo(() => { const p = parsePts(value); return p.length > 1 ? p : parsePts(fallback) }, [value, fallback])
  const P = 7
  const save = (p: Pt[]) => s.setData(dataKey, fmtPts(p), 'Edit Velcro graph')
  const xy = (p: { x: number; y: number }, w: number, h: number) => [P + p.x * (w - P * 2), h - P - p.y * (h - P * 2)]
  const midOf = (i: number) => { const a = pts[i], b = pts[i + 1]; return { x: (a.x + b.x) / 2, y: a.y + (b.y - a.y) * curve(0.5, a.c) } }
  const locate = (e: React.MouseEvent<HTMLCanvasElement>) => {
    const el = e.currentTarget, r = el.getBoundingClientRect(), w = el.clientWidth, h = el.clientHeight
    const mx = (e.clientX - r.left) / r.width * w, my = (e.clientY - r.top) / r.height * h
    const dist = (q: { x: number; y: number }) => { const [a, b] = xy(q, w, h); return Math.hypot(a - mx, b - my) }
    let pi = -1, best = 10
    pts.forEach((q, i) => { const d = dist(q); if (d < best) { best = d; pi = i } })
    let ci = -1; best = 9
    if (pi < 0) for (let i = 0; i < pts.length - 1; i++) if (path || pts[i + 1].x - pts[i].x > 0.01) { const d = dist(midOf(i)); if (d < best) { best = d; ci = i } }
    const norm = (cx: number, cy: number) => ({ x: clamp((cx * w - P) / (w - P * 2), 0, 1), y: clamp(1 - (cy * h - P) / (h - P * 2), 0, 1) })
    return { pi, ci, norm, at: norm(mx / w, my / h) }
  }
  const snap = (v: number, off: boolean) => off ? v : Math.round(v * grid) / grid
  const down = (e: React.PointerEvent<HTMLCanvasElement>) => {
    if (e.button !== 0) return
    const { pi, ci, norm } = locate(e)
    if (tool === 'steps' && !path) {
      let cur = pts
      dragNorm(e, (x, y) => {
        const q = norm(x, y), i = Math.min(grid - 1, Math.floor(q.x * grid)), a = i / grid, b = (i + 1) / grid
        const before = evalPts(cur, a), after = evalPts(cur, b + 1e-5)
        const L = cur.filter(p => p.x < a - 1e-5), R = cur.filter(p => p.x > b + 1e-5)
        cur = [...L, ...(a > 0 ? [{ x: a, y: before, c: 0 }] : []), { x: a, y: q.y, c: 0 }, { x: b, y: q.y, c: 0 }, ...(b < 1 ? [{ x: b, y: after, c: 0 }] : []), ...R]
        save(cur)
      })
      return
    }
    if (pi >= 0) dragNorm(e, (x, y, ev) => {
      const q = norm(x, y), next = pts.slice()
      const lo = path ? 0 : pi === 0 ? 0 : pts[pi - 1].x, hi = path ? 1 : pi === pts.length - 1 ? 1 : pts[pi + 1].x
      const nx = path ? snap(q.x, ev.shiftKey) : pi === 0 ? 0 : pi === pts.length - 1 ? 1 : clamp(snap(q.x, ev.shiftKey), lo, hi)
      next[pi] = { ...pts[pi], x: nx, y: q.y }
      save(next)
    }, undefined, false)
    else if (ci >= 0) {
      const a = pts[ci], b = pts[ci + 1], up = b.y >= a.y ? 1 : -1
      const y0 = (e.clientY - e.currentTarget.getBoundingClientRect().top) / e.currentTarget.getBoundingClientRect().height
      dragNorm(e, (_x, y) => { const next = pts.slice(); next[ci] = { ...a, c: clamp(a.c + (y0 - y) * 2 * up, -1, 1) }; save(next) }, undefined, false)
    }
  }
  const dbl = (e: React.MouseEvent<HTMLCanvasElement>) => {
    if (tool === 'steps' && !path) return
    const { pi, at } = locate(e)
    if (pi >= 0) { if (pts.length > 2 && (path || (pi > 0 && pi < pts.length - 1))) save(pts.filter((_, i) => i !== pi)); return }
    let i = path ? pts.length : pts.findIndex(p => p.x > at.x)
    if (path) {
      // insert into the nearest stretch of the path
      let best = Infinity
      for (let j = 0; j < pts.length - 1; j++) { const a = pts[j], b = pts[j + 1], d = Math.hypot((a.x + b.x) / 2 - at.x, (a.y + b.y) / 2 - at.y); if (d < best) { best = d; i = j + 1 } }
    }
    if (i < 0) i = pts.length - 1
    save([...pts.slice(0, i), { ...at, c: 0 }, ...pts.slice(i)])
  }
  return (
    <Canvas className="v-pts" deps={[pts, grid, tool, dataKey]} live={!!live} onPointerDown={down} onDoubleClick={dbl}
      data-info={info ?? (tool === 'steps' && !path ? 'Drag to draw steps' : 'Drag points (Shift = no grid), double-click to add or remove, drag the small handles to curve')}
      draw={(g, w, h, mon, c) => {
        const col = color(c)
        g.strokeStyle = c.grid; g.lineWidth = 1
        for (let i = 0; i <= grid; i++) { const x = xy({ x: i / grid, y: 0 }, w, h)[0]; line(g, 2, () => x, j => j * h); g.stroke() }
        for (const y of [0, 0.5, 1]) { const q = xy({ x: 0, y }, w, h)[1]; line(g, 2, j => j * w, () => q); g.stroke() }
        const trace = () => {
          g.beginPath()
          pts.forEach((p, i) => {
            const [x, y] = xy(p, w, h)
            if (!i) { g.moveTo(x, y); return }
            const a = pts[i - 1]
            for (let j = 1; j <= 20; j++) { const t = j / 20, q = xy({ x: a.x + (p.x - a.x) * t, y: a.y + (p.y - a.y) * curve(t, a.c) }, w, h); g.lineTo(q[0], q[1]) }
          })
        }
        if (!path) { trace(); g.lineTo(w - P, h - P); g.lineTo(P, h - P); g.closePath(); g.fillStyle = col; alpha(g, 0.14, () => g.fill()) }
        trace()
        g.strokeStyle = col; g.lineWidth = 1.8; g.stroke()
        if (tool === 'points' || path) {
          for (let i = 0; i < pts.length - 1; i++) if (path || pts[i + 1].x - pts[i].x > 0.01) { const q = xy(midOf(i), w, h); g.beginPath(); g.arc(q[0], q[1], 2.2, 0, 7); g.fillStyle = c.dim; g.fill() }
          for (const p of pts) { const q = xy(p, w, h); g.beginPath(); g.arc(q[0], q[1], 3.8, 0, 7); g.fillStyle = c.bg; g.fill(); g.strokeStyle = col; g.lineWidth = 1.6; g.stroke() }
        }
        const l = mon && live?.(mon)
        if (l) {
          const [x, y] = xy({ x: l[0], y: l[1] }, w, h)
          g.fillStyle = c.text; g.beginPath(); g.arc(x, y, 4, 0, 7); g.fill()
        }
      }} />
  )
}

/** Where a path is at phase 0..1 (equal speed along its length, like the DSP). */
function pathAt(v: string, phase: number): [number, number] {
  let p = parsePts(v); if (p.length < 2) p = parsePts(PATH_DEF)
  const len = p.slice(1).map((q, i) => Math.max(1e-5, Math.hypot(q.x - p[i].x, q.y - p[i].y)))
  let d = phase * len.reduce((a, b) => a + b, 0), i = 0
  while (i < len.length - 1 && d > len[i]) d -= len[i++]
  const t = curve(clamp(d / len[i], 0, 1), p[i].c)
  return [p[i].x + (p[i + 1].x - p[i].x) * t, p[i].y + (p[i + 1].y - p[i].y) * t]
}

// ---------------- LFO ----------------

/** Built-in shapes as point lists, so any of them can become a drawing. */
const steps = (ys: number[]) => ys.flatMap((y, i) => [`${i / ys.length},${y},0`, `${(i + 1) / ys.length},${y},0`]).join(';')
export const LFO_PRESETS: [string, string][] = [
  ['Triangle', '0,0,0;0.5,1,0;1,0,0'], ['Sine', '0,0.5,0.25;0.25,1,-0.25;0.5,0.5,0.25;0.75,0,-0.25;1,0.5,0'],
  ['Ramp up', '0,0,0;1,1,0'], ['Ramp down', '0,1,0;1,0,0'], ['Square', steps([1, 0])],
  ['Pluck', '0,1,0.5;1,0,0'], ['Swell', '0,0,-0.5;1,1,0'], ['Duck', '0,0,0.4;0.5,1,0;1,1,0'], ['Bounce', '0,1,0.3;0.4,0,0;0.4,0.6,0.3;0.7,0,0;0.7,0.3,0.3;1,0,0'],
  ['Stairs up', steps([0, 0.25, 0.5, 0.75, 1])], ['Stairs down', steps([1, 0.75, 0.5, 0.25, 0])],
  ['Gate 1/8', steps([1, 0, 1, 0, 1, 0, 1, 0])], ['Tresillo', steps([1, 0, 0, 1, 0, 0, 1, 0])], ['Scatter', steps([0.7, 0.2, 0.9, 0.4, 0.1, 0.6, 1, 0.3])],
]
export const PATH_PRESETS: [string, string][] = [
  ['Square', '0.1,0.1,0;0.9,0.1,0;0.9,0.9,0;0.1,0.9,0;0.1,0.1,0'], ['Diamond', '0.5,0,0;1,0.5,0;0.5,1,0;0,0.5,0;0.5,0,0'],
  ['Star', '0.5,1,0;0.21,0.1,0;0.98,0.65,0;0.02,0.65,0;0.79,0.1,0;0.5,1,0'], ['Bow tie', '0,0,0;1,1,0;1,0,0;0,1,0;0,0,0'], ['Zigzag', '0,0,0;0.25,1,0;0.5,0,0;0.75,1,0;1,0,0;0,0,0'],
]
export const LFO_DEF = LFO_PRESETS[0][1], PATH_DEF = PATH_PRESETS[0][1]
const SHAPE_FN: ((t: number) => number)[] = [
  t => 0.5 + 0.5 * Math.sin(t * Math.PI * 2), t => 1 - Math.abs(2 * t - 1), t => t, t => 1 - t, t => t < 0.5 ? 1 : 0, t => Math.floor(t * 8) / 7,
]

function chaosPath(rossler: boolean): [number, number][] {
  let x = 0.1, y = 0, z = rossler ? 0 : 20
  const out: [number, number][] = [], dt = rossler ? 0.05 : 0.012
  for (let i = 0; i < 2600; i++) {
    const d = rossler ? [-y - z, x + 0.2 * y, 0.2 + z * (x - 5.7)] : [10 * (y - x), x * (28 - z) - y, x * y - 8 / 3 * z]
    x += d[0] * dt; y += d[1] * dt; z += d[2] * dt
    if (i > 300) out.push(rossler ? [x / 24 + 0.5, y / 24 + 0.52] : [x / 42 + 0.5, z / 52])
  }
  return out
}
const chaos: Record<number, [number, number][]> = {}

/** The selected LFO: an editor for Drawn and Path, a picture for the rest. */
export function LfoEditor({ n, grid, tool }: { n: number; grid: number; tool: 'points' | 'steps' }) {
  const type = useParam(`l${n}_type`), shape = useParam(`l${n}_shape`), phase = useParam(`l${n}_phase`)
  const s = useStore(), col = () => canvasSrc(10 + n)
  if (type === 1) return <PointEditor dataKey={'lfo' + n} fallback={PATH_DEF} color={col} grid={grid} path live={m => pathAt(s.data('lfo' + n), m[21 + n])} />
  if (type === 0 && LFO_SHAPES[shape] === 'Drawn') return <PointEditor dataKey={'lfo' + n} fallback={LFO_DEF} color={col} grid={grid} tool={tool} live={m => [m[21 + n], (m[11 + n] + 1) / 2]} />
  return (
    <Canvas className="v-pts" deps={[n, type, shape, phase]} data-info={type === 0 ? 'Choose the Drawn shape, or a drawing preset, to edit points' : 'This LFO type makes its own movement'}
      draw={(g, w, h, mon, c) => {
        const Y = (y: number) => h - 7 - y * (h - 14)
        g.strokeStyle = c.grid; g.lineWidth = 1
        for (let i = 1; i < 4; i++) { line(g, 2, () => i / 4 * w, j => j * h); g.stroke() }
        line(g, 2, i => i * w, () => h / 2); g.stroke()
        g.strokeStyle = col(); g.lineWidth = type === 2 || type === 3 ? 0.8 : 1.8
        if (type === 2 || type === 3) {
          const p = chaos[type] ??= chaosPath(type === 3), k = h * 1.5
          line(g, p.length, i => w / 2 + (p[i][0] - 0.5) * k, i => Y(p[i][1])); alpha(g, 0.7, () => g.stroke())
        } else if (type === 4) {
          line(g, 32, i => Math.ceil(i / 2) / 16 * w, i => Y(0.5 + 0.45 * Math.sin((i >> 1) * 77.7 * ((i >> 1) + 1)))); g.stroke()
        } else {
          const f = SHAPE_FN[shape] ?? SHAPE_FN[1], N = 240
          line(g, N + 1, i => i / N * w, i => Y(f((i / N + phase) % 1))); g.stroke()
        }
        if (mon) {
          const v = mon[11 + n], x = type === 0 ? (mon[21 + n] - phase + 1) % 1 * w : type === 4 ? w - 8 : w / 2 + v * h * 0.75
          g.beginPath(); g.arc(x, type === 0 || type === 4 ? Y((v + 1) / 2) : h / 2, 4, 0, 7); g.fillStyle = c.text; g.fill()
        }
      }} />
  )
}

// ---------------- output ----------------

export function Scope() {
  return <Canvas className="v-scope" deps={[]} data-info="Velcro's output" draw={(g, w, h, mon, c) => {
    g.strokeStyle = c.grid; g.lineWidth = 1; line(g, 2, i => i * w, () => h / 2); g.stroke()
    if (!mon) return
    g.strokeStyle = c.accent2; g.lineWidth = 1.4
    line(g, 320, i => i / 319 * w, i => h / 2 - clamp(mon[704 + i], -1, 1) * (h / 2 - 1)); g.stroke()
  }} />
}
export function OutMeter() {
  const hold = useRef([0, 0])
  return <Canvas className="v-meter" deps={[]} data-info="Output peak, left and right" draw={(g, w, h, mon, c) => {
    for (const i of [0, 1]) {
      const p = hold.current[i] = Math.max(mon ? mon[51 + i] : 0, mon ? hold.current[i] * 0.86 : 0)
      const n = clamp((20 * Math.log10(p + 1e-5) + 54) / 60, 0, 1)
      g.fillStyle = c.grid; g.fillRect(i * (w / 2 + 0.5), 0, w / 2 - 1, h)
      g.fillStyle = p >= 1 ? '#AF513E' : n > 0.8 ? c.accent : c.accent2
      g.fillRect(i * (w / 2 + 0.5), h - n * h, w / 2 - 1, n * h)
    }
  }} />
}

/** Text that follows a monitor value without re-rendering React. */
export function MonText({ f, idle }: { f: (m: Float32Array) => string; idle: string }) {
  const ref = useRef<HTMLSpanElement>(null)
  useFrame(m => { const t = m ? f(m) : idle; if (ref.current && ref.current.textContent !== t) ref.current.textContent = t })
  return <span ref={ref}>{idle}</span>
}
/** Tiny level bar in a source tile. */
export function SrcBar({ src }: { src: number }) {
  const ref = useRef<HTMLElement>(null)
  useFrame(m => {
    const el = ref.current; if (!el) return
    const v = !m ? 0 : src <= 10 ? m[1 + src] : (m[1 + src] + 1) / 2
    el.style.transform = `scaleX(${clamp(v, 0, 1).toFixed(3)})`
  })
  return <i ref={ref} className="v-srcbar" style={{ background: srcColor(src) }} />
}

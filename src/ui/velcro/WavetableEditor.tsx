// Velcro's wavetable editor: up to 256 frames of 2048 samples. Everything here
// is local state with its own undo; Apply renders the table into the sample
// store and points the oscillator at it.

import React, { memo, useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState } from 'react'
import * as Y from 'yjs'
import { Modal, openMenu, MenuItem } from '../widgets'
import { Icon } from '../icons'
import { confirmDialog, promptDialog } from '../dialogs'
import { toast } from '../../state/store'
import { instData, mutate, patchInstParams, setInstData, setInstLayer, trackById } from '../../state/doc'
import { addRecordedPcm, getSampleBuffer } from '../../audio/samples'
import { download } from '../../audio/encode'
import { OSC_NAMES, OSC_TYPES, WT_CUSTOM, vOscSlot, vSlotKey } from '../../audio/velcro/params'
import * as wt from '../../audio/velcro/wt'
import type { Frame, MorphMode } from '../../audio/velcro/wt'
import './wt.css'

const { WT_N, WT_MAX } = wt
const clamp = (v: number, a: number, b: number) => Math.max(a, Math.min(b, v))

type Table = { frames: Frame[]; cur: number; sel: number[] }   // sel: ascending, always contains cur
const TOOLS = ['Freehand', 'Line', 'Curve', 'Sine', 'Square', 'Saw', 'Steps', 'Noise', 'Smooth'] as const
type Tool = typeof TOOLS[number]
const TOOL_TIP: Record<Tool, string> = {
  Freehand: 'Draw the wave by hand', Line: 'Drag a straight line', Curve: 'Drag a curved line; hold Shift to bend it the other way',
  Sine: 'Paint one sine per grid column; height sets the level', Square: 'Paint one square per grid column', Saw: 'Paint one saw ramp per grid column',
  Steps: 'Paint flat steps, one per grid column', Noise: 'Paint noise; height sets the level', Smooth: 'Brush over the wave to soften it',
}

// Tables applied this session by sample id: reopening gives back the exact frames.
const applied = new Map<string, { frames: Frame[]; name: string }>()
let clipboard: Frame[] = []

const cssVar = (el: Element, n: string) => getComputedStyle(el).getPropertyValue(n).trim()
function setupCanvas(c: HTMLCanvasElement) {
  const d = window.devicePixelRatio || 1, w = c.clientWidth, h = c.clientHeight
  if (c.width !== Math.round(w * d) || c.height !== Math.round(h * d)) { c.width = Math.round(w * d); c.height = Math.round(h * d) }
  const g = c.getContext('2d')!
  g.setTransform(d, 0, 0, d, 0, 0); g.clearRect(0, 0, w, h)
  return { g, w, h }
}
/** Redraw when the element is resized. */
function useSize(ref: React.RefObject<HTMLElement | null>) {
  const [, bump] = useState(0)
  useEffect(() => {
    if (!ref.current) return
    const o = new ResizeObserver(() => bump(x => x + 1))
    o.observe(ref.current)
    return () => o.disconnect()
  }, [ref])
}
/** Pointer drag that survives leaving the canvas; positions are 0..1 of the element. */
function dragOn(e: React.PointerEvent<HTMLElement>, move: (x: number, y: number, ev: PointerEvent) => void, end: () => void) {
  const el = e.currentTarget
  const at = (ev: PointerEvent) => { const r = el.getBoundingClientRect(); move((ev.clientX - r.left) / r.width, (ev.clientY - r.top) / r.height, ev) }
  const up = () => {
    window.removeEventListener('pointermove', at); window.removeEventListener('pointerup', up)
    window.removeEventListener('pointercancel', up); window.removeEventListener('blur', up)
    end()
  }
  window.addEventListener('pointermove', at); window.addEventListener('pointerup', up)
  window.addEventListener('pointercancel', up); window.addEventListener('blur', up)
  at(e.nativeEvent)
}

// ---------------- frame display ----------------

function WaveView({ frame, ghost, tool, grid, snap, onCommit }: {
  frame: Frame; ghost: Frame | null; tool: Tool; grid: [number, number]; snap: boolean; onCommit: (f: Frame) => void
}) {
  const ref = useRef<HTMLCanvasElement>(null)
  const [draft, setDraft] = useState<Frame | null>(null)
  useSize(ref)
  const f = draft ?? frame
  const [gx, gy] = grid
  useLayoutEffect(() => {
    const c = ref.current!, { g, w, h } = setupCanvas(c), pad = 8, H = h - pad * 2
    const yOf = (v: number) => pad + (1 - clamp(v, -1.05, 1.05)) / 2 * H
    g.lineWidth = 1
    for (let i = 0; i <= gx; i++) { g.strokeStyle = cssVar(c, i * 2 === gx ? '--gridBar' : '--gridBeat'); g.beginPath(); g.moveTo(i / gx * w, 0); g.lineTo(i / gx * w, h); g.stroke() }
    for (let i = 0; i <= gy; i++) { g.strokeStyle = cssVar(c, i * 2 === gy ? '--gridBar' : '--gridBeat'); g.beginPath(); g.moveTo(0, pad + i / gy * H); g.lineTo(w, pad + i / gy * H); g.stroke() }
    const line = (a: Frame) => { g.beginPath(); for (let i = 0; i < WT_N; i++) g.lineTo(i / (WT_N - 1) * w, yOf(a[i])) }
    if (ghost) { g.strokeStyle = cssVar(c, '--dim'); g.globalAlpha = 0.35; line(ghost); g.stroke(); g.globalAlpha = 1 }
    const acc = cssVar(c, '--accent')
    line(f); g.lineTo(w, yOf(0)); g.lineTo(0, yOf(0)); g.fillStyle = acc; g.globalAlpha = 0.12; g.fill(); g.globalAlpha = 1
    line(f); g.strokeStyle = acc; g.lineWidth = 1.8; g.lineJoin = 'round'; g.stroke()
  })

  const down = (e: React.PointerEvent<HTMLCanvasElement>) => {
    if (e.button !== 0) return
    e.preventDefault()
    const base = frame, work = frame.slice(), h = e.currentTarget.clientHeight
    let last: [number, number] | null = null, start: [number, number] | null = null, out: Frame = work
    const seg = (a: [number, number], b: [number, number], to: Frame, shape = (t: number) => t) => {
      const [p, q] = a[0] <= b[0] ? [a, b] : [b, a], flip = p !== a
      for (let i = Math.max(0, p[0]); i <= Math.min(WT_N - 1, q[0]); i++) {
        const t = q[0] === p[0] ? 1 : (i - p[0]) / (q[0] - p[0])
        to[i] = flip ? b[1] + (a[1] - b[1]) * (1 - shape(1 - t)) : a[1] + (b[1] - a[1]) * shape(t)
      }
    }
    dragOn(e, (nx, ny, ev) => {
      let i = Math.round(clamp(nx, 0, 1) * (WT_N - 1)), v = clamp(1 - (ny * h - 8) / (h - 16) * 2, -1, 1)
      const cellTool = ['Sine', 'Square', 'Saw', 'Steps', 'Noise'].includes(tool)
      if (snap && tool !== 'Smooth') { v = Math.round((v + 1) / 2 * gy) / gy * 2 - 1; if (tool === 'Line' || tool === 'Curve') i = Math.min(WT_N - 1, Math.round(Math.round(i / WT_N * gx) / gx * WT_N)) }
      const p: [number, number] = [i, v]
      start ??= p
      if (tool === 'Freehand') { seg(last ?? p, p, work); out = work } else if (tool === 'Line' || tool === 'Curve') {
        out = base.slice()
        seg(start, p, out, tool === 'Line' ? undefined : ev.shiftKey ? t => 1 - (1 - t) ** 3 : t => t ** 3)
      } else if (cellTool) {
        const cell = (q: number) => Math.min(gx - 1, Math.floor(q / WT_N * gx)), a = cell(last ? last[0] : i), b = cell(i)
        for (let c = Math.min(a, b); c <= Math.max(a, b); c++) {
          const s = Math.round(c / gx * WT_N), n = Math.round((c + 1) / gx * WT_N) - s
          for (let j = 0; j < n; j++) {
            const t = j / n
            work[s + j] = v * (tool === 'Sine' ? Math.sin(2 * Math.PI * t) : tool === 'Square' ? (t < 0.5 ? 1 : -1) : tool === 'Saw' ? 1 - 2 * t : tool === 'Steps' ? 1 : Math.random() * 2 - 1)
          }
        }
        out = work
      } else {   // Smooth: blur around the pointer, wrapping at the cycle's ends
        const R = 90, src = work.slice()
        for (let d = -R; d <= R; d++) {
          const k = (i + d + WT_N) % WT_N, m = 0.7 * (1 - Math.abs(d) / R)
          let s = 0
          for (let q = -12; q <= 12; q++) s += src[(k + q + WT_N) % WT_N]
          work[k] = src[k] + (s / 25 - src[k]) * m
        }
        out = work
      }
      last = p
      setDraft(out.slice())
    }, () => { setDraft(null); onCommit(out) })
  }
  return <canvas ref={ref} className="wte-wave" onPointerDown={down} data-info={`${tool}: ${TOOL_TIP[tool]}`} />
}

// ---------------- harmonics ----------------

const DB_RANGE = 72
const magToBar = (m: number) => (m <= 0 ? 0 : clamp(1 + 20 * Math.log10(m) / DB_RANGE, 0, 1))
const barToMag = (b: number) => (b <= 0.01 ? 0 : Math.pow(10, (b - 1) * DB_RANGE / 20))

function Harmonics({ frame, count, onCommit }: { frame: Frame; count: number; onCommit: (f: Frame) => void }) {
  const amp = useRef<HTMLCanvasElement>(null), pha = useRef<HTMLCanvasElement>(null)
  const [draft, setDraft] = useState<wt.Spectrum | null>(null)
  const [hover, setHover] = useState(0)
  useSize(amp)
  const base = useMemo(() => wt.analyze(frame), [frame])
  const s = draft ?? base
  useLayoutEffect(() => {
    for (const [c, kind] of [[amp.current!, 0], [pha.current!, 1]] as const) {
      const { g, w, h } = setupCanvas(c), bw = w / count, gap = bw > 3 ? 1 : 0
      g.fillStyle = cssVar(c, '--gridBeat')
      for (let k = 8; k < count; k += 8) g.fillRect(k * bw - 0.5, 0, 1, h)
      if (kind) g.fillRect(0, h / 2, w, 1)
      for (let k = 1; k <= count; k++) {
        const x = (k - 1) * bw
        if (kind === 0) { const b = magToBar(s.mag[k]); g.fillStyle = cssVar(c, k === hover ? '--text' : '--accent'); g.fillRect(x, h - b * h, Math.max(0.75, bw - gap), b * h) } else if (s.mag[k] > 1e-4) {
          const v = s.ph[k] / Math.PI
          g.fillStyle = cssVar(c, k === hover ? '--text' : '--accent2')
          g.fillRect(x, v > 0 ? h / 2 - v * h / 2 : h / 2, Math.max(0.75, bw - gap), Math.max(1.5, Math.abs(v) * h / 2))
        }
      }
    }
  })
  const down = (kind: 0 | 1) => (e: React.PointerEvent<HTMLCanvasElement>) => {
    if (e.button !== 0 && e.button !== 2) return
    e.preventDefault()
    const zero = e.button === 2
    const next = { mag: base.mag.slice(), ph: base.ph.slice() }
    let last = -1
    dragOn(e, (nx, ny) => {
      const k = clamp(Math.floor(nx * count) + 1, 1, count), v = clamp(1 - ny, 0, 1)
      const from = last < 0 ? k : last
      for (let q = Math.min(from, k); q <= Math.max(from, k); q++) {
        if (kind === 0) next.mag[q] = zero ? 0 : barToMag(v)
        else next.ph[q] = zero ? 0 : (v * 2 - 1) * Math.PI
      }
      last = k
      setHover(k); setDraft({ ...next })
    }, () => { setDraft(null); onCommit(wt.synth(next)) })
  }
  const over = (e: React.PointerEvent<HTMLCanvasElement>) => { const r = e.currentTarget.getBoundingClientRect(); setHover(clamp(Math.floor((e.clientX - r.left) / r.width * count) + 1, 1, count)) }
  const db = s.mag[hover] > 0 ? 20 * Math.log10(s.mag[hover]) : -Infinity
  const ev = (k: 0 | 1) => ({ onPointerDown: down(k), onPointerMove: over, onPointerLeave: () => setHover(0), onContextMenu: (e: React.MouseEvent) => e.preventDefault() })
  return (
    <div className="wte-harm">
      <div className="wte-harm-row"><span>Level</span><canvas ref={amp} className="amp" {...ev(0)} data-info="Harmonic levels: drag to draw, right-drag to remove" /></div>
      <div className="wte-harm-row"><span>Phase</span><canvas ref={pha} className="pha" {...ev(1)} data-info="Harmonic phases: drag to draw, right-drag to reset" /></div>
      <div className="wte-read">{hover ? `Harmonic ${hover} · ${db > -100 ? `${db.toFixed(1)} dB` : 'silent'} · ${Math.round(s.ph[hover] * 180 / Math.PI)}°` : `Harmonics 1–${count}`}</div>
    </div>
  )
}

// ---------------- thumbnails ----------------

const Thumb = memo(function Thumb({ frame, i, state }: { frame: Frame; i: number; state: string }) {
  const ref = useRef<HTMLCanvasElement>(null)
  useLayoutEffect(() => {
    const c = ref.current!, { g, w, h } = setupCanvas(c)
    g.strokeStyle = cssVar(c, state ? '--accent' : '--dim'); g.lineWidth = 1.2; g.beginPath()
    for (let x = 0; x <= w; x++) g.lineTo(x, h / 2 - clamp(frame[Math.min(WT_N - 1, Math.round(x / w * WT_N))], -1, 1) * (h / 2 - 3))
    g.stroke()
  }, [frame, state])
  return <div className={`wte-thumb ${state}`} data-i={i}><canvas ref={ref} /><span>{i + 1}</span></div>
})

// ---------------- import ----------------

type Clip = { name: string; pcm: Float32Array; sampleRate: number; cycle?: number; wav: boolean }

async function readClip(file: File): Promise<Clip | null> {
  try {
    const bytes = await file.arrayBuffer(), name = file.name.replace(/\.[^.]+$/, '')
    const w = wt.parseWav(bytes)
    if (w) return w.channels[0].length ? { name, pcm: wt.toMono(w.channels), sampleRate: w.sampleRate, cycle: w.cycle, wav: true } : null
    const buf = await new OfflineAudioContext(1, 1, 44100).decodeAudioData(bytes)
    const ch = Array.from({ length: buf.numberOfChannels }, (_, c) => buf.getChannelData(c))
    return { name, pcm: wt.toMono(ch), sampleRate: buf.sampleRate, wav: false }
  } catch { return null }
}
/** Frames for files whose layout is certain; null = ask. */
function knownLayout(c: Clip): Frame[] | null {
  const n = c.pcm.length
  if (c.cycle && n >= c.cycle) return wt.sliceFixed(c.pcm, c.cycle)
  if (c.wav && n % WT_N === 0 && n / WT_N <= WT_MAX) return wt.sliceFixed(c.pcm, WT_N)
  if (n <= 4096) return wt.sliceFixed(c.pcm, n)
  return null
}

type SliceMode = 'fixed' | 'pitch' | 'stretch' | 'spectral'
const SLICES: [SliceMode, string, string][] = [
  ['fixed', 'Fixed cycle length', 'The file is a run of cycles, all the same length.'],
  ['pitch', 'Follow the pitch', 'Finds the cycles of a pitched sound, one frame each.'],
  ['stretch', 'Stretch the whole file', 'Cuts the file into equal parts, one frame each.'],
  ['spectral', 'Spectral snapshots', 'Keeps the tone colour through the file, not the waveform. Good for noise and voices.'],
]
function ImportPanel({ clip, onDone, onCancel }: { clip: Clip; onDone: (f: Frame[]) => void; onCancel: () => void }) {
  const [mode, setMode] = useState<SliceMode>('pitch')
  const [len, setLen] = useState(WT_N)
  const [count, setCount] = useState(64)
  const [err, setErr] = useState('')
  const go = () => {
    const f = mode === 'fixed' ? wt.sliceFixed(clip.pcm, clamp(len, 8, clip.pcm.length)) : mode === 'pitch' ? wt.slicePitched(clip.pcm, clip.sampleRate)
      : mode === 'stretch' ? wt.sliceStretch(clip.pcm, count) : wt.sliceSpectral(clip.pcm, count)
    if (f.length) onDone(f); else setErr('No steady pitch found in this file. Try another way of cutting it.')
  }
  return (
    <div className="wte-over">
      <div className="wte-import">
        <b>Import “{clip.name}”</b>
        <div className="midi-note">{(clip.pcm.length / clip.sampleRate).toFixed(2)} s · {clip.pcm.length} samples. How should it be cut into frames?</div>
        {SLICES.map(([m, label, note]) => (
          <label key={m} className={mode === m ? 'on' : ''}>
            <input type="radio" name="wte-slice" checked={mode === m} onChange={() => { setMode(m); setErr('') }} />
            <span>{label}<small>{note}</small></span>
          </label>
        ))}
        {mode === 'fixed' && <Num label="Samples per cycle" value={len} min={8} max={clip.pcm.length} onChange={setLen} />}
        {(mode === 'stretch' || mode === 'spectral') && <Num label="Frames" value={count} min={1} max={WT_MAX} onChange={setCount} />}
        {err && <div className="wte-err">{err}</div>}
        <div className="wte-foot"><button className="export-btn ghost" onClick={onCancel}>Cancel</button><button className="export-btn" onClick={go}>Import</button></div>
      </div>
    </div>
  )
}

function Num({ label, value, min, max, step = 1, onChange }: { label: string; value: number; min: number; max: number; step?: number; onChange: (v: number) => void }) {
  const [text, setText] = useState(String(value))
  useEffect(() => { setText(t => (parseFloat(t) === value ? t : String(value))) }, [value])
  return (
    <label className="wte-num"><span>{label}</span>
      <input type="number" value={text} min={min} max={max} step={step}
        onChange={e => { setText(e.target.value); const v = parseFloat(e.target.value); if (Number.isFinite(v)) onChange(clamp(step === 1 ? Math.round(v) : v, min, max)) }}
        onBlur={() => setText(String(value))} />
    </label>
  )
}

// ---------------- editor ----------------

const one = (frames: Frame[]): Table => ({ frames, cur: 0, sel: [0] })

export function WavetableEditor({ trackId, osc, onClose }: { trackId: string; osc: number; onClose: () => void }) {
  const slot = vSlotKey(vOscSlot(osc)), pre = OSC_NAMES[osc].toLowerCase() + '_'
  const [t, setT] = useState<Table>(() => one(wt.basicFrames()))
  const [loading, setLoading] = useState(false)
  const [name, setName] = useState('My Table')
  const [dirty, setDirty] = useState(false)
  const [tool, setTool] = useState<Tool>('Freehand')
  const [grid, setGrid] = useState<[number, number]>([16, 8])
  const [snap, setSnap] = useState(false)
  const [harm, setHarm] = useState(128)
  const [proc, setProc] = useState('norm')
  const [amt, setAmt] = useState(0)
  const [all, setAll] = useState(false)
  const [morph, setMorph] = useState<MorphMode>('spectral')
  const [toN, setToN] = useState(64)
  const [formula, setFormula] = useState(wt.FORMULAS[0].f)
  const [fNorm, setFNorm] = useState(true)
  const [clip, setClip] = useState<{ clip: Clip; add: boolean } | null>(null)
  const [saving, setSaving] = useState(false)
  const undo = useRef<Table[]>([]), redo = useRef<Table[]>([])
  const cur = useRef(t); cur.current = t
  const asking = useRef(false)
  const fileRef = useRef<HTMLInputElement>(null), addRef = useRef(false)
  const strip = useRef<HTMLDivElement>(null)

  // ---- state changes ----
  const show = useCallback((n: Table) => { cur.current = n; setT(n) }, [])
  const commit = useCallback((n: Table) => {
    undo.current.push(cur.current); if (undo.current.length > 100) undo.current.shift()
    redo.current = []
    setDirty(true); show(n)
  }, [show])
  const step = useCallback((from: Table[], to: Table[]) => { const n = from.pop(); if (n) { to.push(cur.current); setDirty(true); show(n) } }, [show])
  const pick = (i: number, e?: { shiftKey: boolean; metaKey: boolean; ctrlKey: boolean }) => {
    const c = cur.current
    if (e?.shiftKey) { const a = Math.min(c.cur, i), b = Math.max(c.cur, i); show({ ...c, sel: Array.from({ length: b - a + 1 }, (_, q) => a + q) }) } else if (e && (e.metaKey || e.ctrlKey)) {
      const sel = c.sel.includes(i) ? c.sel.filter(q => q !== i) : [...c.sel, i].sort((a, b) => a - b)
      if (sel.length) show({ ...c, sel, cur: sel.includes(i) ? i : sel[0] })
    } else show({ ...c, cur: i, sel: [i] })
  }
  const setCurFrame = (f: Frame) => { const c = cur.current; commit({ ...c, frames: c.frames.map((q, i) => (i === c.cur ? f : q)) }) }
  const range = (a: number, n: number) => Array.from({ length: n }, (_, i) => a + i)
  const insert = (fs: Frame[], at = cur.current.sel[cur.current.sel.length - 1] + 1) => {
    const c = cur.current, room = WT_MAX - c.frames.length
    if (room <= 0) { toast(`A table holds up to ${WT_MAX} frames`); return }
    if (fs.length > room) toast(`Only ${room} more frame${room === 1 ? '' : 's'} fit; the rest were left out`)
    const add = fs.slice(0, room)
    if (add.length) commit({ frames: [...c.frames.slice(0, at), ...add, ...c.frames.slice(at)], cur: at, sel: range(at, add.length) })
  }
  const selected = () => cur.current.sel.map(i => cur.current.frames[i])
  const remove = () => {
    const c = cur.current, left = c.frames.filter((_, i) => !c.sel.includes(i))
    const at = Math.min(c.sel[0], Math.max(0, left.length - 1))
    commit({ frames: left.length ? left : [wt.blankFrame()], cur: at, sel: [at] })
  }
  /** Move the selection so it starts before frame `to`. */
  const moveTo = (to: number) => {
    const c = cur.current, before = c.frames.slice(0, to).filter((_, i) => !c.sel.includes(i)), after = c.frames.slice(to).filter((_, i) => !c.sel.includes(i + to))
    const at = before.length
    if (c.sel[0] === at && c.sel[c.sel.length - 1] === at + c.sel.length - 1) return
    commit({ frames: [...before, ...selected(), ...after], cur: at + c.sel.indexOf(c.cur), sel: range(at, c.sel.length) })
  }
  const nudge = (d: number) => { const c = cur.current, a = c.sel[0], b = c.sel[c.sel.length - 1]; if (d < 0 ? a > 0 : b < c.frames.length - 1) moveTo(d < 0 ? a - 1 : b + 2) }
  const reverseOrder = () => {
    const c = cur.current, idx = c.sel.length > 1 ? c.sel : c.frames.map((_, i) => i), frames = c.frames.slice()
    idx.forEach((i, q) => { frames[i] = c.frames[idx[idx.length - 1 - q]] })
    commit({ ...c, frames })
  }
  const actions = { remove, insert, selected, nudge }
  const act = useRef(actions); act.current = actions

  // ---- load the oscillator's table ----
  useEffect(() => {
    const inst = trackById(trackId)?.get('inst') as Y.Map<any> | undefined
    const id = (inst?.get('layers') as Y.Map<string> | undefined)?.get(slot)
    const n = parseInt(instData(trackId, `wtn${osc}`))
    if (!id || !(n > 0)) return
    const label = (inst?.get('layerNames') as Y.Map<string> | undefined)?.get(slot)
    if (label) setName(label)
    const hit = applied.get(id)
    if (hit) { show(one(hit.frames)); return }
    setLoading(true)
    let tries = 0, timer = 0
    const poll = () => {
      const b = getSampleBuffer(id)
      if (b) { show(one(wt.unpackTable(b.getChannelData(0), Math.min(n, WT_MAX), b.sampleRate))); setLoading(false) } else if (++tries < 60) timer = window.setTimeout(poll, 100)
      else { setLoading(false); toast('That table isn’t stored on this computer; starting from basic shapes') }
    }
    poll()
    return () => clearTimeout(timer)
  }, [trackId, osc, slot, show])

  // ---- closing and shortcuts ----
  const state = useRef({ dirty, clip, onClose }); state.current = { dirty, clip, onClose }
  const ask = async <T,>(p: Promise<T>) => { asking.current = true; try { return await p } finally { setTimeout(() => { asking.current = false }, 0) } }
  const close = useCallback(async () => {
    if (asking.current) return
    if (state.current.clip) { setClip(null); return }
    if (state.current.dirty && !(await ask(confirmDialog('Close without applying? Your changes to this table will be lost.', { danger: true })))) return
    state.current.onClose()
  }, [])
  useEffect(() => {
    const h = (e: KeyboardEvent) => {
      const el = e.target as HTMLElement
      if (asking.current || state.current.clip || el?.tagName === 'TEXTAREA' || (el?.tagName === 'INPUT' && !['radio', 'checkbox', 'range'].includes((el as HTMLInputElement).type))) return
      const mod = e.metaKey || e.ctrlKey, k = e.key.toLowerCase(), a = act.current, c = cur.current
      const go = (fn: () => void) => { e.preventDefault(); e.stopImmediatePropagation(); fn() }
      if (mod && k === 'z') go(() => (e.shiftKey ? step(redo.current, undo.current) : step(undo.current, redo.current)))
      else if (mod && k === 'y') go(() => step(redo.current, undo.current))
      else if (mod && k === 'c') go(() => { clipboard = a.selected() })
      else if (mod && k === 'x') go(() => { clipboard = a.selected(); a.remove() })
      else if (mod && k === 'v') go(() => { if (clipboard.length) a.insert(clipboard) })
      else if (mod && k === 'd') go(() => a.insert(a.selected()))
      else if (mod && k === 'a') go(() => show({ ...c, sel: c.frames.map((_, i) => i) }))
      else if (k === 'delete' || k === 'backspace') go(a.remove)
      else if ((k === 'arrowleft' || k === 'arrowright') && el?.tagName !== 'INPUT' && el?.tagName !== 'SELECT') go(() => {
        const i = clamp(c.cur + (k === 'arrowleft' ? -1 : 1), 0, c.frames.length - 1)
        show({ ...c, cur: i, sel: [i] })
      })
    }
    window.addEventListener('keydown', h, true)
    return () => window.removeEventListener('keydown', h, true)
  }, [show, step])
  useEffect(() => { strip.current?.querySelector(`[data-i="${t.cur}"]`)?.scrollIntoView({ block: 'nearest', inline: 'nearest' }) }, [t.cur])

  // ---- processes, morphs, formula ----
  const P = wt.PROCESSES.find(p => p.id === proc)!
  const runProcess = () => {
    const c = cur.current
    commit({ ...c, frames: c.frames.map((f, i) => (all || c.sel.includes(i) ? P.run(f, amt, i) : f)) })
  }
  const keyed = t.sel.length > 1
  const runMorph = () => {
    const c = cur.current
    if (c.frames.length < 2) { toast('Morphing needs at least two frames'); return }
    commit({ ...c, frames: wt.morphKeys(c.frames, c.sel.length > 1 ? c.sel : [0, c.frames.length - 1], morph) })
  }
  const parsed = useMemo(() => {
    try { return { f: wt.parseFormula(formula), err: '' } } catch (e) { return { f: null, err: e instanceof wt.FormulaError ? `${e.message} (character ${e.pos + 1})` : 'This formula can’t be read' } }
  }, [formula])
  const runFormula = () => {
    if (!parsed.f) return
    const c = cur.current, idx = all ? c.frames.map((_, i) => i) : c.sel, frames = c.frames.slice()
    const made = idx.map(i => wt.renderFormula(parsed.f!, c.frames.length > 1 ? i / (c.frames.length - 1) : 0, c.frames[i], i + 1))
    const p = Math.max(...made.map(wt.peak))
    made.forEach((f, q) => { frames[idx[q]] = fNorm ? (p > 1e-6 ? wt.scale(f, 1 / p) : f) : f.map(v => clamp(v, -1, 1)) })
    commit({ ...c, frames })
  }

  // ---- files ----
  const take = (fs: Frame[], add: boolean, label?: string) => {
    if (add) insert(fs); else { if (fs.length > WT_MAX) toast(`Kept the first ${WT_MAX} frames`); commit(one(fs.slice(0, WT_MAX))); if (label) setName(label.slice(0, 40)) }
  }
  const importFiles = async (files: File[], add: boolean) => {
    const sorted = [...files].sort((a, b) => a.name.localeCompare(b.name, undefined, { numeric: true }))
    const clips = await Promise.all(sorted.map(readClip)), ok = clips.filter((c): c is Clip => !!c)
    if (ok.length < files.length) toast(`Couldn’t read ${files.length - ok.length} file${files.length - ok.length === 1 ? '' : 's'}`)
    if (!ok.length) return
    if (ok.length === 1) { const f = knownLayout(ok[0]); if (f) take(f, add, ok[0].name); else setClip({ clip: ok[0], add }) }
    // several files: each is one cycle, unless its own layout says otherwise
    else take(ok.flatMap(c => knownLayout(c) ?? wt.sliceFixed(c.pcm, c.pcm.length)), add, ok[0].name)
  }
  const browse = (add: boolean) => { addRef.current = add; fileRef.current?.click() }
  const save = (bits: 16 | 32) => download(new Blob([wt.encodeWtWav(cur.current.frames, bits)], { type: 'audio/wav' }), `${name.replace(/[\\/:*?"<>|]/g, '_') || 'wavetable'}.wav`)
  const apply = async () => {
    const frames = cur.current.frames
    setSaving(true)
    try {
      // stored as 32-bit float WAV, so nothing is lost
      const rec = await addRecordedPcm(name.trim() || 'Wavetable', [wt.joinFrames(frames)], 44100)
      applied.set(rec.id, { frames, name })
      if (applied.size > 6) applied.delete(applied.keys().next().value!)
      mutate('Apply wavetable', () => {
        setInstLayer(trackId, slot, rec.id, rec.name)
        setInstData(trackId, `wtn${osc}`, String(frames.length))
        patchInstParams(trackId, { [pre + 'type']: OSC_TYPES.indexOf('Wavetable'), [pre + 'wt']: WT_CUSTOM })
      })
      onClose()
    } catch { toast('Couldn’t store the table'); setSaving(false) }
  }
  const menu = (items: MenuItem[]) => (e: React.MouseEvent<HTMLElement>) => {
    const r = e.currentTarget.getBoundingClientRect()
    openMenu({ clientX: r.left, clientY: r.bottom + 4 }, items)
  }

  // ---- drag thumbnails to reorder ----
  const [drop, setDrop] = useState<number | null>(null)
  const thumbDown = (e: React.PointerEvent<HTMLDivElement>) => {
    const el = (e.target as HTMLElement).closest<HTMLElement>('.wte-thumb')
    if (e.button !== 0 || !el) return
    e.preventDefault()
    const i = +el.dataset.i!, was = cur.current.sel.includes(i), mods = e.shiftKey || e.metaKey || e.ctrlKey, x0 = e.clientX
    let to: number | null = null, moved = false
    if (!was || mods) pick(i, e)
    dragOn(e, (_x, _y, ev) => {
      if (!moved && Math.abs(ev.clientX - x0) < 6) return
      moved = true
      const over = document.elementFromPoint(ev.clientX, ev.clientY)?.closest<HTMLElement>('.wte-thumb')
      if (over) { const r = over.getBoundingClientRect(); to = +over.dataset.i! + (ev.clientX > r.left + r.width / 2 ? 1 : 0); setDrop(to) }
    }, () => {
      setDrop(null)
      if (moved && to !== null) moveTo(to); else if (!moved && was && !mods) pick(i)
    })
  }

  const n = t.frames.length
  const btn = (label: string, fn: () => void, info: string, off = false) => <button className="wte-btn" onClick={fn} disabled={off} data-info={info}>{label}</button>
  const icon = (nm: string, fn: () => void, info: string, off = false) => <button className="icon-btn" onClick={fn} disabled={off} title={info} data-info={info}><Icon name={nm as any} /></button>

  return (
    <Modal title={`Wavetable editor: Osc ${OSC_NAMES[osc]}`} onClose={close} width={1500}>
      <div className="wte" onDragOver={e => { if (e.dataTransfer.types.includes('Files')) e.preventDefault() }}
        onDrop={e => { const f = [...e.dataTransfer.files]; if (f.length) { e.preventDefault(); e.stopPropagation(); document.body.classList.remove('drag-audio'); void importFiles(f, false) } }}>
        <input ref={fileRef} type="file" multiple accept="audio/*,.wav,.aif,.aiff,.flac" hidden onChange={e => { const f = [...(e.target.files ?? [])]; e.target.value = ''; if (f.length) void importFiles(f, addRef.current) }} />
        <div className="wte-bar">
          <button className="wte-name" onClick={async () => { const v = await ask(promptDialog('Table name', name)); if (v?.trim()) setName(v.trim().slice(0, 40)) }} data-info="Rename this table">{name}</button>
          <button className="wte-btn" onClick={menu([{ label: 'Basic shapes', fn: () => commit(one(wt.basicFrames())) }, { label: 'One blank frame', fn: () => commit(one([wt.blankFrame()])) }])}>New</button>
          <button className="wte-btn" onClick={menu([{ label: 'Replace the table…', fn: () => browse(false) }, { label: 'Add after the selection…', fn: () => browse(true) }])}>Import</button>
          <button className="wte-btn" onClick={menu([{ label: 'WAV, 32-bit float', fn: () => save(32) }, { label: 'WAV, 16-bit', fn: () => save(16) }])}>Export</button>
          <span className="wte-gap" />
          {icon('undo', () => step(undo.current, redo.current), 'Undo', !undo.current.length)}
          {icon('redo', () => step(redo.current, undo.current), 'Redo', !redo.current.length)}
        </div>
        <div className="wte-main">
          <div className="wte-left">
            <div className="wte-tools">
              <div className="seg">{TOOLS.map(x => <button key={x} className={tool === x ? 'on' : ''} onClick={() => setTool(x)} data-info={TOOL_TIP[x]}>{x}</button>)}</div>
              <span className="wte-gap" />
              <label className="wte-sel">Grid
                <select value={grid[0]} onChange={e => setGrid([+e.target.value, grid[1]])} aria-label="Grid columns">{[1, 2, 4, 6, 8, 12, 16, 24, 32, 64].map(v => <option key={v}>{v}</option>)}</select>×
                <select value={grid[1]} onChange={e => setGrid([grid[0], +e.target.value])} aria-label="Grid rows">{[2, 4, 6, 8, 12, 16, 24, 32].map(v => <option key={v}>{v}</option>)}</select>
              </label>
              <label className="wte-chk"><input type="checkbox" checked={snap} onChange={e => setSnap(e.target.checked)} />Snap</label>
            </div>
            <WaveView frame={t.frames[t.cur]} ghost={t.cur > 0 ? t.frames[t.cur - 1] : null} tool={tool} grid={grid} snap={snap} onCommit={setCurFrame} />
            <div className="wte-tools"><span className="wte-h">Harmonics</span><span className="wte-gap" />
              <div className="seg">{[32, 128, 256, 1023].map(v => <button key={v} className={harm === v ? 'on' : ''} onClick={() => setHarm(v)}>{v}</button>)}</div></div>
            <Harmonics frame={t.frames[t.cur]} count={harm} onCommit={setCurFrame} />
          </div>
          <div className="wte-side">
            <div className="seg wte-scope"><button className={all ? '' : 'on'} onClick={() => setAll(false)}>{t.sel.length > 1 ? `${t.sel.length} selected` : 'This frame'}</button><button className={all ? 'on' : ''} onClick={() => setAll(true)}>All {n} frames</button></div>
            <section>
              <div className="wte-h">Process</div>
              <select value={proc} onChange={e => { setProc(e.target.value); setAmt(wt.PROCESSES.find(p => p.id === e.target.value)!.amt?.def ?? 0) }} aria-label="Process">{wt.PROCESSES.map(p => <option key={p.id} value={p.id}>{p.label}</option>)}</select>
              {P.amt && <Num key={P.id} label={P.amt.label} value={amt} min={P.amt.min} max={P.amt.max} step={P.amt.int ? 1 : 0.1} onChange={setAmt} />}
              {btn('Run', runProcess, 'Process the frames chosen above')}
            </section>
            <section>
              <div className="wte-h">Formula</div>
              <textarea value={formula} spellCheck={false} rows={3} onChange={e => setFormula(e.target.value)} aria-label="Formula" />
              <div className={parsed.err ? 'wte-err' : 'midi-note'}>{parsed.err || 'w 0–1 and x ±1 run across the cycle; y 0–1 and z ±1 across the table. sel is the current wave.'}</div>
              <div className="wte-row">
                <button className="wte-btn" onClick={menu([...wt.FORMULAS.map(q => ({ label: q.name, fn: () => setFormula(q.f) })), 'sep', { custom: <div className="wte-ref">Functions: {wt.FORMULA_FUNCS.join(' ')}<br />Values: x w y z n sel rand pi e. saw, sqr and tri take cycles.</div> }])}>Examples</button>
                <label className="wte-chk"><input type="checkbox" checked={fNorm} onChange={e => setFNorm(e.target.checked)} />Normalize</label>
                {btn('Render', runFormula, 'Write the formula into the frames chosen above', !parsed.f)}
              </div>
            </section>
            <section>
              <div className="wte-h">Morph</div>
              <select value={morph} onChange={e => setMorph(e.target.value as MorphMode)} aria-label="Morph type">{wt.MORPHS.map(([m, l]) => <option key={m} value={m}>{l}</option>)}</select>
              {btn(keyed ? 'Morph between selected frames' : 'Morph first to last', runMorph, 'Refill the frames between the key frames. Select two or more frames to use them as keys', n < 3)}
              <Num label="Frame count" value={toN} min={1} max={WT_MAX} onChange={setToN} />
              <div className="wte-row">
                {btn('Interpolate', () => commit(one(wt.interpolateTo(cur.current.frames, toN, morph))), 'Spread the table over this many frames, morphing between neighbours', n < 2 || toN < 2)}
                {btn('Reduce', () => commit(one(wt.reduceTo(cur.current.frames, toN))), 'Keep this many evenly spaced frames', toN >= n)}
              </div>
            </section>
          </div>
        </div>
        <div className="wte-tools">
          <span className="wte-h">Frame {t.cur + 1} of {n}</span><span className="wte-gap" />
          {btn('Add', () => insert([wt.blankFrame()]), 'Add a blank frame', n >= WT_MAX)}
          {btn('Duplicate', () => insert(selected()), 'Duplicate the selected frames', n >= WT_MAX)}
          {btn('Copy', () => { clipboard = selected(); show({ ...cur.current }) }, 'Copy the selected frames')}
          {btn('Paste', () => insert(clipboard), 'Paste after the selection', !clipboard.length || n >= WT_MAX)}
          {btn('Reverse order', reverseOrder, 'Reverse the order of the selected frames, or of the whole table', n < 2)}
          {btn('Delete', remove, 'Delete the selected frames')}
          {icon('chevL', () => nudge(-1), 'Move the selection left', t.sel[0] === 0)}
          {icon('chevR', () => nudge(1), 'Move the selection right', t.sel[t.sel.length - 1] === n - 1)}
        </div>
        <div className="wte-strip" ref={strip} onPointerDown={thumbDown}>
          {t.frames.map((f, i) => <React.Fragment key={i}>{drop === i && <i className="wte-drop" />}<Thumb frame={f} i={i} state={i === t.cur ? 'cur' : t.sel.includes(i) ? 'sel' : ''} /></React.Fragment>)}
          {drop === n && <i className="wte-drop" />}
        </div>
        <div className="wte-foot">
          <button className="export-btn ghost" onClick={close}>Cancel</button>
          <button className="export-btn wte-apply" onClick={apply} disabled={saving || loading}>{saving ? 'Applying…' : `Apply to Osc ${OSC_NAMES[osc]}`}</button>
        </div>
        {loading && <div className="wte-over"><div className="wte-import">Loading the table…</div></div>}
        {clip && <ImportPanel clip={clip.clip} onCancel={() => setClip(null)} onDone={f => { take(f, clip.add, clip.clip.name); setClip(null) }} />}
      </div>
    </Modal>
  )
}

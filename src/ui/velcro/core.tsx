// Velcro window plumbing: a per-track store with per-key subscriptions (so one
// knob moving re-renders one knob), the single display loop, and the controls
// every panel is built from (knob with modulation rings, select, toggle…).

import React, { createContext, useCallback, useContext, useEffect, useLayoutEffect, useMemo, useRef, useState, useSyncExternalStore } from 'react'
import { createPortal } from 'react-dom'
import * as Y from 'yjs'
import { engine } from '../../audio/engine'
import { ctlSpec } from '../../audio/controls'
import { normFromSpec, valueFromSpec } from '../../audio/schema'
import {
  FILTERS, SOURCES, V_INDEX, V_MATRIX, VELCRO_PARAMS, VFX, VSpec, WARPS, filterVarLabel, vspec,
} from '../../audio/velcro/params'
import { patchInstParams, setInstData, setInstParam } from '../../state/doc'
import { toast, useUI } from '../../state/store'
import { clamp } from '../../types'
import { subscribeFrame } from '../hooks'
import { Icon } from '../icons'
import { Knob, MenuItem, beginVDrag, learnContext, openMenu } from '../widgets'

export type Mon = Float32Array | null
type FrameCb = (mon: Mon) => void

export type Route = { slot: number; src: number; dst: number; amt: number; pol: number; crv: number; aux: number; on: number }

export class VStore {
  private subs = new Map<string, Set<() => void>>()
  private frames = new Set<FrameCb>()
  private stop: (() => void) | null = null
  private sigs: Map<number, string> | null = null
  /** frames left to keep animating after the last sound or edit */
  private awake = 60

  constructor(public id: string, public track: Y.Map<any>) {
    track.observeDeep(evs => {
      const keys = new Set<string>()
      let all = false, routes = false
      for (const ev of evs) {
        const ch = (ev as Y.YMapEvent<any>).keysChanged as Set<string> | undefined
        if (!ch) continue
        // by identity: Yjs caches ev.path relative to whichever observer read it first
        const inst = this.inst(), t = ev.target as unknown
        if (t === track) { if (ch.has('inst')) all = true; else if (ch.has('name')) keys.add('name') }
        else if (!inst) continue
        else if (t === inst) all = true
        else if (t === inst.get('params')) ch.forEach(k => { keys.add(k); if (/^m\d/.test(k)) routes = true })
        else if (t === inst.get('data')) ch.forEach(k => keys.add('data:' + k))
        else if (t === inst.get('layers') || t === inst.get('layerNames')) keys.add('layers')
      }
      if (!all && !keys.size) return
      this.awake = 60
      if (all || routes) { this.sigs = null; keys.add('routes') }
      const run = new Set<() => void>()
      if (all) this.subs.forEach(s => s.forEach(f => run.add(f)))
      else keys.forEach(k => this.subs.get(k)?.forEach(f => run.add(f)))
      run.forEach(f => f())
    })
  }
  sub(key: string, fn: () => void) {
    let s = this.subs.get(key)
    if (!s) this.subs.set(key, s = new Set())
    s.add(fn)
    return () => { s!.delete(fn) }
  }
  private inst() { return this.track.get('inst') as Y.Map<any> | undefined }
  get(key: string): number {
    return (this.inst()?.get('params') as Y.Map<number> | undefined)?.get(key) ?? vspec(key).def
  }
  data(key: string): string { return (this.inst()?.get('data') as Y.Map<string> | undefined)?.get(key) ?? '' }
  layer(slotKey: string): string { return (this.inst()?.get('layers') as Y.Map<string> | undefined)?.get(slotKey) ?? '' }
  layerName(slotKey: string): string { return (this.inst()?.get('layerNames') as Y.Map<string> | undefined)?.get(slotKey) ?? '' }
  set(key: string, v: number) { setInstParam(this.id, key, v) }
  patch(p: Record<string, number | undefined>, label?: string) { patchInstParams(this.id, p, label) }
  setData(key: string, v: string, label?: string) { setInstData(this.id, key, v, label) }

  route(slot: number): Route {
    const g = (k: string) => this.get(`m${slot}_${k}`)
    return { slot, src: g('src'), dst: g('dst'), amt: g('amt'), pol: g('pol'), crv: g('crv'), aux: g('aux'), on: g('on') }
  }
  /** Routes into one destination, as a comparable string. */
  routeSig(dst: number): string {
    if (!this.sigs) {
      const by = new Map<number, Route[]>()
      for (let i = 1; i <= V_MATRIX; i++) {
        if (this.get(`m${i}_dst`) < 0) continue
        const r = this.route(i)
        if (r.src > 0) by.set(r.dst, [...(by.get(r.dst) ?? []), r])
      }
      this.sigs = new Map([...by].map(([d, r]) => [d, JSON.stringify(r)]))
    }
    return this.sigs.get(dst) ?? ''
  }

  /** The one display loop: runs only while something on screen subscribes. */
  onFrame(cb: FrameCb) {
    this.frames.add(cb)
    if (!this.stop) this.stop = subscribeFrame(() => {
      const mon = engine.velcroMonitor?.(this.id) ?? null
      if (mon && mon[0] > 0) this.awake = 60
      const live = mon && this.awake > 0 ? mon : null
      if (this.awake > 0) this.awake--
      this.frames.forEach(f => f(live))
    })
    return () => {
      this.frames.delete(cb)
      if (!this.frames.size) { this.stop?.(); this.stop = null }
    }
  }
}

const stores = new WeakMap<Y.Map<any>, VStore>()
export function storeFor(id: string, track: Y.Map<any>) {
  let s = stores.get(track)
  if (!s) stores.set(track, s = new VStore(id, track))
  return s
}

export const VCtx = createContext<VStore>(null as unknown as VStore)
export const RootCtx = createContext<HTMLElement | null>(null)
export const useStore = () => useContext(VCtx)

function useSnap<T>(key: string, get: () => T): T {
  const s = useStore()
  return useSyncExternalStore(useCallback(fn => s.sub(key, fn), [s, key]), get)
}
export function useParam(key: string): number { const s = useStore(); return useSnap(key, () => s.get(key)) }
export function useData(key: string): string { const s = useStore(); return useSnap('data:' + key, () => s.data(key)) }
export function useLayer(slotKey: string): string { const s = useStore(); return useSnap('layers', () => s.layer(slotKey)) }
export function useRoutes(dst: number): Route[] {
  const s = useStore()
  const sig = useSnap('routes', () => s.routeSig(dst))
  return useMemo(() => sig ? JSON.parse(sig) : [], [sig])
}
/** Re-render when any of several keys change (tables, small graphs). */
export function useKeys(keys: string[]) {
  const s = useStore()
  const [, bump] = useState(0)
  const sig = keys.join()
  useEffect(() => {
    const f = () => bump(n => n + 1)
    const offs = sig.split(',').map(k => s.sub(k, f))
    return () => offs.forEach(o => o())
  }, [s, sig])
}
export function useFrame(cb: FrameCb, on = true) {
  const s = useStore()
  const ref = useRef(cb); ref.current = cb
  useEffect(() => on ? s.onFrame(m => ref.current(m)) : undefined, [s, on])
}

// ---------------- colours ----------------

/** Hue per source family, so a ring says where its movement comes from. */
export function srcHue(src: number): number {
  if (src >= 1 && src <= 10) return 14 + (src - 1) * 5
  if (src >= 11 && src <= 20) return 172 + (src - 11) * 6
  if (src >= 21 && src <= 30) return 172 + (src - 21) * 6
  if (src >= 31 && src <= 38) return 292 + (src - 31) * 7
  if (src >= 39 && src <= 48) return 92 + (src - 39) * 4
  return 255
}
export const srcColor = (src: number) => `hsl(${srcHue(src)} 62% var(--v-l))`

export type Colors = { bg: string; grid: string; dim: string; text: string; accent: string; accent2: string; light: boolean }
let colors: Colors | null = null
let colorKey = ''
export function themeColors(): Colors {
  const key = document.documentElement.dataset.theme ?? ''
  if (!colors || key !== colorKey) {
    const st = getComputedStyle(document.documentElement)
    const v = (n: string) => st.getPropertyValue(n).trim()
    colorKey = key
    colors = { bg: v('--bg0'), grid: v('--gridBeat'), dim: v('--dim'), text: v('--text'), accent: v('--accent'), accent2: v('--accent2'), light: key === 'light' }
  }
  return colors
}
export const canvasSrc = (src: number, a = 1) => `hsl(${srcHue(src)} 62% ${themeColors().light ? 38 : 66}% / ${a})`

// ---------------- canvas ----------------

export type Draw = (g: CanvasRenderingContext2D, w: number, h: number, mon: Mon, c: Colors) => void

/** Canvas drawn by the shared loop: when `deps` change, and while live. */
export function Canvas({ draw, deps, live = true, className = '', ...rest }: {
  draw: Draw; deps: unknown[]; live?: boolean; className?: string
} & Omit<React.CanvasHTMLAttributes<HTMLCanvasElement>, 'draw'> & Record<`data-${string}`, string | undefined>) {
  const ref = useRef<HTMLCanvasElement>(null)
  const dirty = useRef(true), odd = useRef(false), wasLive = useRef(false)
  const theme = useUI(s => s.theme)
  useLayoutEffect(() => { dirty.current = true }, [...deps, theme])
  useEffect(() => {
    const ro = new ResizeObserver(() => { dirty.current = true })
    ro.observe(ref.current!)
    return () => ro.disconnect()
  }, [])
  useFrame(mon => {
    const m = live ? mon : null
    odd.current = !odd.current
    if (!dirty.current && !(m && odd.current) && !(wasLive.current && !m)) return
    const el = ref.current!, w = el.clientWidth, h = el.clientHeight
    if (!w || !h) return
    if (dirty.current) {
      const k = Math.max(1, (el.getBoundingClientRect().width / w) * (window.devicePixelRatio || 1))
      const W = Math.round(w * k), H = Math.round(h * k)
      if (el.width !== W || el.height !== H) { el.width = W; el.height = H }
    }
    dirty.current = false; wasLive.current = !!m
    const g = el.getContext('2d')!
    g.setTransform(el.width / w, 0, 0, el.height / h, 0, 0)
    g.clearRect(0, 0, w, h)
    g.lineJoin = 'round'; g.lineCap = 'round'
    draw(g, w, h, m, themeColors())
  })
  return <canvas ref={ref} className={`v-canvas ${className}`} {...rest} />
}

/** Drag reporting the pointer in element-relative 0..1 coordinates (unclamped). */
export function dragNorm(e: React.PointerEvent, onMove: (x: number, y: number, ev: PointerEvent | React.PointerEvent) => void, onEnd?: () => void, immediate = true) {
  if (e.button !== 0) return
  e.preventDefault()
  const r = e.currentTarget.getBoundingClientRect()
  const at = (ev: { clientX: number; clientY: number }) => [(ev.clientX - r.left) / r.width, (ev.clientY - r.top) / r.height] as const
  if (immediate) onMove(...at(e), e)
  beginVDrag(ev => onMove(...at(ev), ev), onEnd)
}

// ---------------- names ----------------

export const shortLabel = (s: VSpec) => s.label.startsWith(s.group + ' ') ? s.label.slice(s.group.length + 1) : s.label

/** Destination name; FX knobs are named after what the slot's effect does. */
export function dstLabel(s: VStore, idx: number): string {
  const spec = VELCRO_PARAMS[idx]
  if (!spec) return 'Choose…'
  const m = /^x(\d+)_p(\d)$/.exec(spec.key)
  if (m) {
    const fx = VFX[s.get(`x${m[1]}_type`)], p = fx?.p[+m[2] - 1]
    if (p) return `FX ${m[1]} ${fx.name} ${p.label}`
  }
  const f = /^f([12])_var$/.exec(spec.key)
  if (f) return `Filter ${f[1]} ${filterVarLabel(s.get(`f${f[1]}_type`))}`
  return spec.group === 'Macros' ? `Macro ${shortLabel(spec)}` : spec.label
}

// ---------------- modulation routes ----------------

const isBipolarSrc = (src: number) => (src >= 11 && src <= 30) || src === 42 || src === 45 || (src >= 56 && src <= 62)

/** A slot that opens an amplifier fully with one source. */
const ampRoute = (slot: number, src: number, dst: number) => {
  const m = `m${slot}_`
  return { [m + 'src']: src, [m + 'dst']: dst, [m + 'amt']: 1, [m + 'pol']: 0, [m + 'crv']: 0, [m + 'aux']: 0, [m + 'inv']: 0, [m + 'on']: 1 }
}
export function addRoute(s: VStore, src: number, key: string, alongside = false) {
  const spec = vspec(key), dst = V_INDEX[key]
  if (!spec || spec.fixed || src <= 0) return
  // an amplifier has one driver at a time unless more are added on purpose:
  // assigning a source takes over from the one that is there
  const amp = key.startsWith('amp_')
  const cur = amp ? (JSON.parse(s.routeSig(dst) || '[]') as Route[]) : []
  if (cur.length === 1 && cur[0].src !== src && !alongside) { s.patch(ampRoute(cur[0].slot, src, dst), 'Assign amplifier'); toast(`${SOURCES[src]} now drives ${dstLabel(s, dst)} instead of ${SOURCES[cur[0].src]}`); return }
  let free = 0
  for (let i = 1; i <= V_MATRIX; i++) {
    const r = s.route(i)
    if (r.src === src && r.dst === dst) { toast(`${SOURCES[src]} already moves ${dstLabel(s, dst)}`); return }
    if (!free && r.src === 0 && r.dst < 0) free = i
  }
  if (!free) { toast(`All ${V_MATRIX} matrix slots are in use`); return }
  if (amp) { s.patch(ampRoute(free, src, dst), 'Add modulation'); return }
  const m = `m${free}_`
  s.patch({
    [m + 'src']: src, [m + 'dst']: dst, [m + 'amt']: 0.5, [m + 'pol']: src >= 11 && src <= 30 ? 1 : 0,
    [m + 'crv']: 0, [m + 'aux']: 0, [m + 'inv']: 0, [m + 'on']: 1,
  }, 'Add modulation')
}
export function clearRoute(s: VStore, slot: number) {
  // slots that start assigned have to store "empty"; the others just forget
  const empty: Record<string, number> = { src: 0, dst: -1, amt: 0 }
  s.patch(Object.fromEntries(['src', 'dst', 'amt', 'pol', 'crv', 'aux', 'inv', 'on'].map(k => {
    const key = `m${slot}_${k}`
    return [key, k in empty && vspec(key).def !== empty[k] ? empty[k] : undefined]
  })), 'Remove modulation')
}

const range = (a: number, b: number) => Array.from({ length: b - a + 1 }, (_, i) => a + i)
export const SRC_GROUPS: [string, number[]][] = [
  ['Envelopes', range(1, 10)], ['LFOs', range(11, 20)], ['LFO second outputs', range(21, 30)], ['Macros', range(31, 38)],
  ['Controllers', range(39, 48)], ['Random & voices', range(49, 55)], ['Audio & fixed', range(56, 63)],
]
export const FILTER_GROUPS: [string, number[]][] = [
  ['Ladder', range(0, 3)], ['Low pass', range(4, 7)], ['High pass', range(8, 11)], ['Band, peak, notch', range(12, 17)],
  ['Dual', range(18, 30)], ['Morph', range(31, 34)], ['Comb, flange, phase', range(35, 43)], ['EQ', range(44, 48)],
  ['Ring, hold, space', range(49, 55)], ['Character', range(56, FILTERS.length - 1)],
]
export const WARP_GROUPS: [string, number[]][] = [
  ['Phase', range(1, 10)], ['Remap & quantize', range(11, 15)], ['Spectrum', range(16, 18)], ['Drive & fold', range(19, 32)],
  ['FM', range(33, 39)], ['Phase distortion', range(40, 46)], ['AM', range(47, 51)], ['Ring mod', range(52, WARPS.length - 1)],
]
const mark = (label: string, on: boolean) => on ? <b className="v-cur">{label}</b> : label
export const groupMenu = (groups: [string, number[]][], names: string[], cur: number, pick: (i: number) => void): MenuItem[] =>
  groups.map(([g, ids]) => ({ label: mark(g, ids.includes(cur)), items: ids.map(i => ({ label: mark(names[i], i === cur), fn: () => pick(i) })) }))
export const srcMenu = (cur: number, pick: (i: number) => void) => groupMenu(SRC_GROUPS, SOURCES, cur, pick)

/** Open a menu under a button. */
export function menuAt(e: React.MouseEvent, items: MenuItem[]) {
  const r = e.currentTarget.getBoundingClientRect()
  openMenu({ clientX: r.left, clientY: r.bottom + 2 }, items)
}

/** Horizontal bar for a −1..1 (or 0..1) param; used in the matrix and menus. */
export function Bar({ k, color }: { k: string; color?: string }) {
  const s = useStore(), v = useParam(k), spec = vspec(k)
  const n = normFromSpec(spec, v), mid = spec.min < 0 ? 0.5 : 0
  return (
    <div className="v-bar" data-vdst={spec.fixed ? undefined : k} data-info={`${spec.label}: drag sideways, double-click = reset`}
      onDoubleClick={() => s.set(k, spec.def)}
      onPointerDown={e => {
        const x0 = (e.clientX - e.currentTarget.getBoundingClientRect().left) / e.currentTarget.getBoundingClientRect().width
        dragNorm(e, (x, _y, ev) => s.set(k, Math.round(valueFromSpec(spec, n + (x - x0) * (ev.shiftKey ? 0.2 : 1)) * 100) / 100), undefined, false)
      }}
      onContextMenu={learnContext(`inst|${s.id}|${k}`, spec.label, [], ctlSpec(spec))}>
      <i style={{ left: `${Math.min(n, mid) * 100}%`, width: `${Math.abs(n - mid) * 100}%`, background: color }} />
      <span>{spec.fmt?.(v)}</span>
    </div>
  )
}

function routeItems(s: VStore, key: string): MenuItem[] {
  const dst = V_INDEX[key]
  const sig = s.routeSig(dst)
  const routes: Route[] = sig ? JSON.parse(sig) : []
  const items: MenuItem[] = routes.map(r => ({
    label: <><i className="v-dot" style={{ background: `hsl(${srcHue(r.src)} 60% 55%)` }} />{SOURCES[r.src]}{r.on ? '' : ' (bypassed)'}</>,
    items: [
      { custom: <VCtx.Provider value={s}><div className="v-menu-amt">Amount <Bar k={`m${r.slot}_amt`} color={`hsl(${srcHue(r.src)} 60% 50% / .6)`} /></div></VCtx.Provider> },
      { label: 'Change source', items: srcMenu(r.src, src => s.set(`m${r.slot}_src`, src)) },
      { label: r.pol ? 'Make unipolar (one way)' : 'Make bipolar (both ways)', fn: () => s.set(`m${r.slot}_pol`, r.pol ? 0 : 1) },
      { label: 'Flip direction', fn: () => s.set(`m${r.slot}_amt`, -r.amt) },
      { label: r.on ? 'Bypass' : 'Enable', fn: () => s.set(`m${r.slot}_on`, r.on ? 0 : 1) },
      { label: 'Remove', danger: true, fn: () => clearRoute(s, r.slot) },
    ],
  }))
  if (items.length) items.push('sep')
  items.push({ label: 'Add modulation from', items: srcMenu(0, src => addRoute(s, src, key, true)) })
  return items
}

// ---------------- controls ----------------

const shapeSrc = (x: number, bip: boolean, r: Route) => {
  const v = r.pol ? (bip ? x : 2 * x - 1) : (bip ? (x + 1) / 2 : x)
  return Math.sign(v) * Math.pow(Math.abs(v), Math.pow(2, r.crv * 3)) * (r.pol ? 0.5 : 1)
}
/** The modulated position the display can know: reported directly, or summed
 *  from sources the monitor reports. null = unknown. */
function liveNorm(s: VStore, key: string, base: number, routes: Route[], mon: Float32Array): number | null {
  const o = /^([abc])_pos$/.exec(key)
  if (o) return mon[42 + 'abc'.indexOf(o[1])]
  if (key === 'f1_cut') return mon[48]
  if (key === 'f2_cut') return mon[49]
  let v = base
  for (const r of routes) {
    if (!r.on) continue
    if (r.aux) return null
    const x = r.src <= 20 ? mon[r.src + 1] : r.src >= 31 && r.src <= 38 ? s.get(`mc${r.src - 30}`) : null
    if (x === null) return null
    v += r.amt * shapeSrc(x, isBipolarSrc(r.src), r)
  }
  return clamp(v, 0, 1)
}

function Rings({ k, spec, value, routes, size }: { k: string; spec: VSpec; value: number; routes: Route[]; size: number }) {
  const s = useStore()
  const [tip, setTip] = useState<number | null>(null)
  const dot = useRef<SVGCircleElement>(null)
  const S = size + 16, c = S / 2, base = normFromSpec(spec, value)
  const at = (n: number, r: number) => { const a = (-135 + n * 270 - 90) * Math.PI / 180; return [c + r * Math.cos(a), c + r * Math.sin(a)] }
  useFrame(mon => {
    const el = dot.current; if (!el) return
    const n = mon && mon[0] > 0 ? liveNorm(s, k, base, routes, mon) : null
    el.style.display = n === null ? 'none' : ''
    if (n !== null) { const [x, y] = at(n, size / 2 - 3); el.setAttribute('cx', String(x)); el.setAttribute('cy', String(y)) }
  })
  const drag = (r: Route) => (e: React.PointerEvent) => {
    if (e.button !== 0) return
    e.preventDefault(); e.stopPropagation()
    const y0 = e.clientY
    setTip(r.amt)
    beginVDrag(ev => {
      const a = clamp(Math.round((r.amt + (y0 - ev.clientY) / (ev.shiftKey ? 700 : 140)) * 100) / 100, -1, 1)
      setTip(a); s.set(`m${r.slot}_amt`, a)
    }, () => setTip(null))
  }
  return (
    <>
      <svg className="v-rings" width={S} height={S} style={{ left: (size + 12 - S) / 2, top: 2 - 8 }}>
        {routes.slice(0, 3).map((r, i) => {
          const R = size / 2 + 0.5 + i * 2.8
          const lo = clamp(r.pol ? base - Math.abs(r.amt) / 2 : Math.min(base, base + r.amt), 0, 1)
          const hi = clamp(r.pol ? base + Math.abs(r.amt) / 2 : Math.max(base, base + r.amt), 0, 1)
          const [x0, y0] = at(lo, R), [x1, y1] = at(Math.max(hi, lo + 0.01), R)
          const d = `M ${x0} ${y0} A ${R} ${R} 0 ${(hi - lo) * 270 > 180 ? 1 : 0} 1 ${x1} ${y1}`
          const [hx, hy] = at(clamp(base + r.amt * (r.pol ? 0.5 : 1), 0, 1), R)
          return (
            <g key={r.slot} style={{ color: srcColor(r.src), opacity: r.on ? 1 : 0.3 }} onPointerDown={drag(r)}
              data-info={`${SOURCES[r.src]} → ${dstLabel(s, r.dst)}: drag up or down to set the depth, right-click the knob for more`}>
              <path d={d} className="v-ring" /><path d={d} className="v-ring-hit" />
              <circle cx={hx} cy={hy} r={2.4} fill="currentColor" className="v-ring-h" />
            </g>
          )
        })}
        <circle ref={dot} r={2.2} className="v-live" style={{ display: 'none' }} />
      </svg>
      {tip !== null && <div className="knob-tip v-depth">{tip > 0 ? '+' : ''}{Math.round(tip * 100)}%</div>}
    </>
  )
}

/** A knob for one parameter. `spec` overrides naming/format (FX slots). */
export const VKnob = React.memo(function VKnob({ k, label, size = 26, over, disabled }: {
  k: string; label?: string; size?: number; over?: { label: string; fmt?: (n: number) => string; def: number }; disabled?: boolean
}) {
  const s = useStore()
  const value = useParam(k)
  const base = vspec(k)
  const routes = useRoutes(V_INDEX[k])
  const spec = useMemo(() => ({ ...base, label: label ?? over?.label ?? shortLabel(base), ...(over ? { fmt: over.fmt, def: over.def } : {}) }), [base, label, over])
  const full = over ? `${base.group} ${over.label}` : base.label
  const text = spec.steps ? spec.steps[Math.round(value)] : spec.fmt?.(value) ?? value.toFixed(2)
  return (
    <div className="vk" data-vdst={base.fixed ? undefined : k} data-val={text}>
      <Knob spec={spec} value={value} size={size} disabled={disabled} onChange={v => s.set(k, v)}
        learn={{ id: `inst|${s.id}|${k}`, label: `${s.track.get('name')} · Velcro ${full}`, menu: base.fixed ? undefined : () => routeItems(s, k) }} />
      {routes.length > 0 && <Rings k={k} spec={base} value={value} routes={routes} size={size} />}
    </div>
  )
})

const learnFor = (s: VStore, k: string, base: MenuItem[] = []) => (e: React.MouseEvent) =>
  learnContext(`inst|${s.id}|${k}`, `${s.track.get('name')} · Velcro ${vspec(k).label}`, base, ctlSpec(vspec(k)))(e)

export function VToggle({ k, label, power, info }: { k: string; label?: string; power?: boolean; info?: string }) {
  const s = useStore(), v = useParam(k), spec = vspec(k)
  return (
    <button className={`v-tog ${v ? 'on' : ''} ${power ? 'power' : ''}`} onClick={() => s.set(k, v ? 0 : 1)}
      aria-pressed={!!v} aria-label={spec.label} data-info={info ?? `${spec.label}: ${v ? 'on' : 'off'}. Right-click = MIDI learn`} onContextMenu={learnFor(s, k)}>
      {power ? <Icon name="power" size={11} /> : label ?? shortLabel(spec)}
    </button>
  )
}

export function VSelect({ k, label, groups, onPick, className = '' }: {
  k: string; label?: string; groups?: [string, number[]][]; onPick?: (v: number) => void; className?: string
}) {
  const s = useStore(), v = useParam(k), spec = vspec(k), steps = spec.steps!
  const pick = onPick ?? ((i: number) => s.set(k, i))
  const items = () => {
    if (!groups) return steps.map((n, i) => ({ label: mark(n, i === v), fn: () => pick(i) }))
    const loose = steps.map((_, i) => i).filter(i => !groups.some(g => g[1].includes(i)))
    return [...loose.map(i => ({ label: mark(steps[i], i === v), fn: () => pick(i) })), ...groupMenu(groups, steps, v, pick)]
  }
  return (
    <button className={`v-sel ${className}`} onClick={e => menuAt(e, items())} data-info={`${spec.label}. Click to choose, right-click = MIDI learn`}
      onContextMenu={learnFor(s, k)}>
      {label && <em>{label}</em>}<span>{steps[v] ?? '?'}</span><Icon name="chevDown" size={8} />
    </button>
  )
}

/** Compact draggable number (octave, semitone…). */
export function VNum({ k, label }: { k: string; label?: string }) {
  const s = useStore(), v = useParam(k), spec = vspec(k)
  const routes = useRoutes(V_INDEX[k])
  return (
    <div className="v-num" data-vdst={spec.fixed ? undefined : k} data-info={`${spec.label}: drag up or down, Shift = fine, double-click = reset, right-click = modulation and MIDI learn`}
      onDoubleClick={() => s.set(k, spec.def)}
      onContextMenu={learnFor(s, k, spec.fixed ? [] : routeItems(s, k))}
      onPointerDown={e => {
        if (e.button !== 0) return
        e.preventDefault()
        const y0 = e.clientY, span = spec.max - spec.min
        const px = spec.int ? Math.max(4, 160 / span) : 160 / span
        beginVDrag(ev => {
          const nv = clamp(v + (y0 - ev.clientY) / px / (ev.shiftKey ? 8 : 1), spec.min, spec.max)
          s.set(k, spec.int ? Math.round(nv) : Math.round(nv * 100) / 100)
        })
      }}>
      <em>{label ?? shortLabel(spec)}</em><b>{spec.fmt?.(v) ?? v}</b>
      {routes.length > 0 && <i className="v-num-mod" style={{ background: srcColor(routes[0].src) }} />}
    </div>
  )
}

export function Panel({ title, on, right, children, className = '' }: {
  title: React.ReactNode; on?: string; right?: React.ReactNode; children: React.ReactNode; className?: string
}) {
  return (
    <section className={`v-panel ${className}`}>
      <header>{on && <VToggle k={on} power />}<h4>{title}</h4>{right}</header>
      {children}
    </section>
  )
}
/** Dims its content while the switch param is off. */
export function DimWhenOff({ k, children, className = '' }: { k: string; children: React.ReactNode; className?: string }) {
  return <div className={`${className} ${useParam(k) ? '' : 'v-off'}`}>{children}</div>
}

// ---------------- pop-over inside the window ----------------

/** Esc closes the newest of these before it closes the window. */
export const popStack: (() => void)[] = []
export function Pop({ title, onClose, width = 460, children }: { title: string; onClose: () => void; width?: number; children: React.ReactNode }) {
  const root = useContext(RootCtx)
  const ref = useRef(onClose); ref.current = onClose
  useEffect(() => {
    const f = () => ref.current()
    popStack.push(f)
    return () => { popStack.splice(popStack.indexOf(f), 1) }
  }, [])
  if (!root) return null
  return createPortal(
    <div className="v-pop-back" onPointerDown={e => { if (e.target === e.currentTarget) onClose() }}>
      <div className="v-pop" style={{ width }} role="dialog" aria-label={title}>
        <header><h4>{title}</h4><button className="v-ib" onClick={onClose} aria-label="Close"><Icon name="close" size={12} /></button></header>
        {children}
      </div>
    </div>, root)
}

// ---------------- point lists ("x,y,c;…") ----------------

export type Pt = { x: number; y: number; c: number }
export function parsePts(v: string): Pt[] {
  return v.split(';').filter(Boolean).map(p => { const [x, y, c] = p.split(',').map(Number); return { x: clamp(x || 0, 0, 1), y: clamp(y || 0, 0, 1), c: clamp(c || 0, -1, 1) } })
}
/** The DSP's segment curve: 0..1 → 0..1, c > 0 moves fast first. */
export const curve = (x: number, c: number) => Math.abs(c) < 0.01 ? x : (1 - Math.exp(-c * 7 * x)) / (1 - Math.exp(-c * 7))
const r4 = (n: number) => String(Math.round(n * 1e4) / 1e4)
export const fmtPts = (p: Pt[]) => p.map(q => `${r4(q.x)},${r4(q.y)},${r4(q.c)}`).join(';')

// Velcro's floating window, and the compact card shown in the device rack.

import React, { useCallback, useEffect, useRef, useState } from 'react'
import { createPortal } from 'react-dom'
import { engine } from '../../audio/engine'
import { trackById, tracks } from '../../state/doc'
import { setUI, ui, useUI } from '../../state/store'
import { clamp } from '../../types'
import { useYShallow } from '../hooks'
import { Icon } from '../icons'
import { beginVDrag } from '../widgets'
import { RootCtx, VCtx, VKnob, menuAt, popStack, storeFor, useData, useFrame, useKeys, useParam, useStore } from './core'
import { MonText, OutMeter, Scope, WaveDisplay } from './displays'
import { FxTab } from './fx'
import { MatrixTab } from './matrix'
import { ModStrip } from './modulation'
import { ArpTab, GlobalTab, MixTab, OscTab } from './panels'
import { PresetBar } from './PresetBar'
import './velcro.css'

const W = 1200, H = 800
const TABS = [['OSC', OscTab], ['MIX', MixTab], ['FX', FxTab], ['MATRIX', MatrixTab], ['ARP', ArpTab], ['GLOBAL', GlobalTab]] as const

type Box = { x: number; y: number; scale: number }
const BOX_KEY = 'sf-velcro-box'
function loadBox(): Box {
  try { const b = JSON.parse(localStorage.getItem(BOX_KEY) || ''); if (b && b.scale > 0) return b } catch { /* first run or blocked storage */ }
  return { x: -1, y: -1, scale: 1 }
}
const saveBox = (b: Box) => { try { localStorage.setItem(BOX_KEY, JSON.stringify(b)) } catch { /* not remembered */ } }
/** The app's own zoom: pointer and viewport are visual px, styles are layout px. */
const appZoom = () => Number((document.documentElement.style as unknown as { zoom: string }).zoom) || 1

export function VelcroWindow() {
  const id = useUI(s => s.velcroTrackId)
  useYShallow(tracks)
  const track = id ? trackById(id) : undefined
  if (!id || !track) return null
  return <Guard key={id} id={id} track={track} />
}
function Guard({ id, track }: { id: string; track: NonNullable<ReturnType<typeof trackById>> }) {
  useYShallow(track)
  if (track.get('inst')?.get('type') !== 'velcro') return null
  return createPortal(<VCtx.Provider value={storeFor(id, track)}><Win /></VCtx.Provider>, document.body)
}

const close = () => setUI({ velcroTrackId: null })

function Win() {
  const s = useStore()
  const [tab, setTab] = useState(0)
  const [box, setBox] = useState(loadBox)
  const [root, setRoot] = useState<HTMLElement | null>(null)
  const [, viewport] = useState(0)
  useKeys(['name'])
  useEffect(() => {
    const r = () => viewport(n => n + 1)
    window.addEventListener('resize', r)
    return () => window.removeEventListener('resize', r)
  }, [])
  const z = appZoom(), vw = window.innerWidth / z, vh = window.innerHeight / z
  const fit = Math.min((vw - 12) / W, (vh - 12) / H)
  const k = Math.min(box.scale, fit)
  const place = (b: Box) => ({ x: b.x < 0 ? (vw - W * k) / 2 : clamp(b.x, 80 - W * k, vw - 80), y: b.y < 0 ? Math.max(6, (vh - H * k) / 2) : clamp(b.y, 0, vh - 40) })
  const at = place(box)
  const update = (b: Box) => { setBox(b); saveBox(b) }

  // Esc closes the front pop-over, then the window. Every other key goes on to the app.
  useEffect(() => {
    const h = (e: KeyboardEvent) => {
      if (e.key !== 'Escape') return
      const el = e.target as HTMLElement
      if (el?.tagName === 'INPUT' || el?.tagName === 'TEXTAREA' || el?.isContentEditable) return
      if (document.querySelector('.modal-backdrop, .dialog-body, .vpb-pop, .ctx-menu .v-input') || ui.paletteOpen || ui.helpOpen || ui.shareOpen || ui.historyOpen) return
      if (popStack.length) popStack[popStack.length - 1]()
      else close()
      e.preventDefault(); e.stopImmediatePropagation()
    }
    window.addEventListener('keydown', h, true)
    return () => window.removeEventListener('keydown', h, true)
  }, [])

  const move = (e: React.PointerEvent) => {
    if (e.button !== 0 || (e.target as HTMLElement).closest('button, input, .vk, canvas, [data-nodrag]')) return
    e.preventDefault()
    const x0 = e.clientX, y0 = e.clientY
    beginVDrag(ev => update({ ...box, x: Math.max(80 - W * k, at.x + (ev.clientX - x0) / z) || 0.01, y: Math.max(0, at.y + (ev.clientY - y0) / z) }))
  }
  const size = (e: React.PointerEvent) => {
    if (e.button !== 0) return
    e.preventDefault(); e.stopPropagation()
    const x0 = e.clientX, y0 = e.clientY
    beginVDrag(ev => update({ ...at, scale: clamp(Math.min(fit, k + Math.max((ev.clientX - x0) / W, (ev.clientY - y0) / H) / z), 0.75, 1.5) }))
  }
  const Tab = TABS[tab][1]
  return (
    <div ref={setRoot} className="velcro" role="dialog" aria-label="Velcro" style={{ width: W, height: H, left: at.x, top: at.y, transform: `scale(${k})` }}
      onContextMenu={e => e.preventDefault()}>
      <RootCtx.Provider value={root}>
        <div className="v-head" onPointerDown={move}>
          <div className="v-logo"><Icon name="velcro" size={20} /><div><b>Velcro</b><span>{String(s.track.get('name') ?? '')}</span></div></div>
          <div className="v-preset" data-nodrag><PresetBar trackId={s.id} /></div>
          <nav className="v-tabs" role="tablist">{TABS.map(([n], i) => <button key={n} role="tab" aria-selected={i === tab} className={i === tab ? 'on' : ''} onClick={() => setTab(i)}>{n}</button>)}</nav>
          <span className="v-gap" />
          <div className="v-voices" data-info="Voices sounding"><MonText f={m => String(Math.round(m[0]))} idle="0" /><em>voices</em></div>
          <Scope /><OutMeter />
          <VKnob k="g_vol" label="Master" size={28} />
          <button className="v-tog" data-info="Window size" onClick={e => menuAt(e, [75, 90, 100, 110, 125, 150].map(p => ({ label: `${p}%`, fn: () => update({ x: at.x, y: at.y, scale: p / 100 }) })))}>{Math.round(k * 100)}%</button>
          <button className="v-ib" aria-label="Close Velcro" onClick={close}><Icon name="close" size={14} /></button>
        </div>
        <main className="v-body"><Tab /></main>
        <ModStrip />
        <Keys />
        <div className="v-grab" onPointerDown={size} onDoubleClick={() => update({ ...at, scale: 1 })} data-info="Drag to resize, double-click = 100%" />
      </RootCtx.Provider>
    </div>
  )
}

// ---------------- keyboard and wheels ----------------

function Wheel({ k, label, spring }: { k: 'k_bend' | 'k_wheel'; label: string; spring?: boolean }) {
  const s = useStore(), rest = useParam(k)
  const [v, setV] = useState<number | null>(null)
  const val = v ?? rest
  const send = (x: number) => { setV(x); engine.liveInstParam?.(s.id, k, x) }
  const n = spring ? (val + 1) / 2 : val
  return (
    <div className="v-wheel" data-info={`${label}${spring ? ': springs back when released' : ''}`} onPointerDown={e => {
      if (e.button !== 0) return
      e.preventDefault()
      const y0 = e.clientY, h = e.currentTarget.getBoundingClientRect().height
      beginVDrag(ev => { const d = (y0 - ev.clientY) / h; send(spring ? clamp(val + d * 2, -1, 1) : clamp(val + d, 0, 1)) }, () => { if (spring) send(rest) })
    }}><i style={{ bottom: `calc(${n * 100}% - ${n * 20 - 11}px)` }} /><span>{label}</span></div>
  )
}

const BLACK = [1, 3, 6, 8, 10]
const LOW = 24, HIGH = 96
const WHITES = Array.from({ length: HIGH - LOW + 1 }, (_, i) => LOW + i).filter(n => !BLACK.includes(n % 12))
function Keys() {
  const s = useStore(), ref = useRef<HTMLDivElement>(null), held = useRef<number | null>(null), lit = useRef(-1)
  const off = useCallback(() => {
    if (held.current === null) return
    engine.previewOff(s.id, held.current)
    ref.current?.querySelector(`[data-n="${held.current}"]`)?.classList.remove('down')
    held.current = null
  }, [s])
  useEffect(() => off, [off])
  useFrame(m => {
    const n = m && m[0] > 0 ? Math.round(m[1]) : -1
    if (n === lit.current) return
    ref.current?.querySelector(`[data-n="${lit.current}"]`)?.classList.remove('lit')
    ref.current?.querySelector(`[data-n="${n}"]`)?.classList.add('lit')
    lit.current = n
  })
  const play = (ev: { clientX: number; clientY: number }) => {
    const el = (document.elementFromPoint(ev.clientX, ev.clientY) as HTMLElement | null)?.closest<HTMLElement>('[data-n]')
    const n = el && ref.current?.contains(el) ? Number(el.dataset.n) : null
    if (n === held.current) return
    off()
    if (n === null) return
    const r = el!.getBoundingClientRect()
    held.current = n; el!.classList.add('down')
    engine.previewOn(s.id, n, clamp(0.35 + (ev.clientY - r.top) / r.height * 0.65, 0.1, 1))
  }
  return (
    <div className="v-keys">
      <Wheel k="k_bend" label="Bend" spring /><Wheel k="k_wheel" label="Mod" />
      <div className="v-kbd" ref={ref} data-info="Play Velcro: lower on the key = louder" onPointerDown={e => { if (e.button !== 0) return; e.preventDefault(); void engine.ensureStarted(); play(e); beginVDrag(play, off) }}>
        {WHITES.map((n, i) => (
          <React.Fragment key={n}>
            <div className="v-wk" data-n={n}>{n % 12 === 0 && <span>C{n / 12 - 1}</span>}</div>
            {n < HIGH && BLACK.includes((n + 1) % 12) && <div className="v-bk" data-n={n + 1} style={{ left: `${(i + 1) / WHITES.length * 100}%` }} />}
          </React.Fragment>
        ))}
      </div>
    </div>
  )
}

// ---------------- device rack card ----------------

export function VelcroCard({ trackId }: { trackId: string }) {
  useYShallow(tracks)
  const track = trackById(trackId)
  if (!track || track.get('inst')?.get('type') !== 'velcro') return null
  return <VCtx.Provider value={storeFor(trackId, track)}><Card /></VCtx.Provider>
}
function Card() {
  const s = useStore(), name = useData('name')
  const open = () => setUI({ velcroTrackId: s.id })
  return (
    <div className="v-card" onClick={e => { if (!(e.target as HTMLElement).closest('.vk')) open() }} data-info="Click to open Velcro">
      <div className="v-card-top"><Icon name="velcro" size={16} /><b>{name || 'Init'}</b></div>
      <div className="v-card-wave"><WaveDisplay o={0} stack={false} /></div>
      <div className="v-card-macros">{Array.from({ length: 8 }, (_, i) => <VKnob key={i} k={`mc${i + 1}`} label={`Macro ${i + 1}`} size={24} />)}</div>
      <button className="v-open">Open Velcro</button>
    </div>
  )
}


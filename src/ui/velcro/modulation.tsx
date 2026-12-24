// The always-visible modulation strip: draggable sources, the selected
// envelope or LFO in full, and the eight macros.

import React, { useRef, useState } from 'react'
import { createPortal } from 'react-dom'
import { LFO_DIVISIONS, LFO_SHAPES, SOURCES } from '../../audio/velcro/params'
import { toast } from '../../state/store'
import { Icon } from '../icons'
import { beginVDrag } from '../widgets'
import { VKnob, VSelect, VStore, VToggle, addRoute, fmtPts, menuAt, parsePts, srcColor, useKeys, useParam, useStore } from './core'
import { EnvEditor, LFO_DEF, LFO_PRESETS, LfoEditor, PATH_DEF, PATH_PRESETS, SrcBar } from './displays'

/** Source tile: click selects (envelopes, LFOs), drag onto a knob routes it. */
function Tile({ src, label, on, onSelect, meter, className = '' }: { src: number; label: string; on?: boolean; onSelect?: () => void; meter?: boolean; className?: string }) {
  const s = useStore()
  const [ghost, setGhost] = useState<{ x: number; y: number; over: boolean } | null>(null)
  const target = useRef<HTMLElement | null>(null)
  const aim = (el: HTMLElement | null) => {
    if (target.current === el) return
    target.current?.classList.remove('v-over'); el?.classList.add('v-over'); target.current = el
  }
  return (
    <button className={`v-tile ${on ? 'on' : ''} ${className}`} style={{ '--src': srcColor(src) } as React.CSSProperties}
      data-info={`${SOURCES[src]}: drag onto a knob to modulate it${onSelect ? ', click to edit' : ''}`}
      onPointerDown={e => {
        if (e.button !== 0) return
        e.preventDefault()
        const x0 = e.clientX, y0 = e.clientY
        const win = e.currentTarget.closest('.velcro')
        let moved = false
        beginVDrag(ev => {
          if (!moved && Math.hypot(ev.clientX - x0, ev.clientY - y0) < 5) return
          if (!moved) { moved = true; win?.classList.add('v-modding') }
          aim((document.elementFromPoint(ev.clientX, ev.clientY) as HTMLElement | null)?.closest<HTMLElement>('.velcro [data-vdst]') ?? null)
          setGhost({ x: ev.clientX, y: ev.clientY, over: !!target.current })
        }, () => {
          const key = target.current?.dataset.vdst
          aim(null); setGhost(null); win?.classList.remove('v-modding')
          if (!moved) onSelect?.()
          else if (key) addRoute(s, src, key)
        })
      }}>
      <span>{label}</span>{meter && <SrcBar src={src} />}
      {ghost && createPortal(<Ghost x={ghost.x} y={ghost.y} over={ghost.over} src={src} />, document.body)}
    </button>
  )
}
function Ghost({ x, y, over, src }: { x: number; y: number; over: boolean; src: number }) {
  const z = Number((document.documentElement.style as unknown as { zoom: string }).zoom) || 1
  return <div className={`v-ghost ${over ? 'over' : ''}`} style={{ left: x / z + 10, top: y / z + 8, '--src': srcColor(src) } as React.CSSProperties}>{SOURCES[src]}</div>
}

type Sel = { kind: 'e' | 'l'; n: number }
const ten = Array.from({ length: 10 }, (_, i) => i + 1)

function LfoTile({ n, sel, pick }: { n: number; sel: Sel; pick: (s: Sel) => void }) {
  const type = useParam(`l${n}_type`), two = type >= 1 && type <= 3
  return (
    <div className="v-lfotile">
      <Tile src={10 + n} label={String(n)} meter on={sel.kind === 'l' && sel.n === n} onSelect={() => pick({ kind: 'l', n })} />
      {two && <Tile src={20 + n} label="Y" className="y" onSelect={() => pick({ kind: 'l', n })} />}
    </div>
  )
}

const ROWS: [string, [number, string][]][] = [
  ['Play', [[39, 'Velo'], [40, 'Note'], [41, 'Wheel'], [42, 'Bend'], [43, 'AT'], [44, 'Poly'], [45, 'X'], [46, 'Y'], [47, 'Expr'], [48, 'Rel']]],
  ['Voice', [[49, 'Rnd 1'], [50, 'Rnd 2'], [51, 'Each'], [52, 'Alt 1'], [53, 'Alt 2'], [54, 'Index'], [55, 'Count'], [63, 'Fixed']]],
  ['Audio', [[56, 'A'], [57, 'B'], [58, 'C'], [59, 'Sub'], [60, 'Noise'], [61, 'Flt 1'], [62, 'Flt 2']]],
]

// ---- LFO clipboard (kept while the app is open) ----
const LFO_KEYS = ['type', 'shape', 'trig', 'sync', 'rate', 'div', 'phase', 'dly', 'rise', 'smth', 'mono']
let clip: { p: Record<string, number>; d: string } | null = null
function copyLfo(s: VStore, n: number) {
  clip = { p: Object.fromEntries(LFO_KEYS.map(k => [k, s.get(`l${n}_${k}`)])), d: s.data('lfo' + n) }
  toast(`LFO ${n} copied`)
}
function pasteLfo(s: VStore, n: number) {
  if (!clip) return
  s.patch(Object.fromEntries(LFO_KEYS.map(k => [`l${n}_${k}`, clip!.p[k]])), 'Paste LFO')
  s.setData('lfo' + n, clip.d, 'Paste LFO')
}

const DRAWN = LFO_SHAPES.indexOf('Drawn')
const GRIDS = [1, 2, 3, 4, 5, 6, 7, 8, 12, 16, 24, 32]

function LfoPane({ n }: { n: number }) {
  const s = useStore()
  const [grid, setGrid] = useState(8)
  const [tool, setTool] = useState<'points' | 'steps'>('points')
  const k = `l${n}_`
  useKeys([k + 'type', k + 'shape', k + 'sync', k + 'div'])
  const type = s.get(k + 'type'), drawn = type === 1 || (type === 0 && s.get(k + 'shape') === DRAWN), sync = s.get(k + 'sync')
  const put = (v: string) => { if (type === 0 && !drawn) s.set(k + 'shape', DRAWN); s.setData('lfo' + n, v, 'LFO shape') }
  const flip = (f: (p: ReturnType<typeof parsePts>) => ReturnType<typeof parsePts>) => put(fmtPts(f(parsePts(s.data('lfo' + n) || (type === 1 ? PATH_DEF : LFO_DEF)))))
  return (
    <>
      <div className="v-edhead">
        <b style={{ color: srcColor(10 + n) }}>LFO {n}</b>
        <VSelect k={k + 'type'} onPick={v => { s.set(k + 'type', v); if (v === 1 && !s.data('lfo' + n)) s.setData('lfo' + n, PATH_DEF, 'LFO shape') }} />
        {type === 0 && <VSelect k={k + 'shape'} onPick={v => { s.set(k + 'shape', v); if (v === DRAWN && !s.data('lfo' + n)) s.setData('lfo' + n, LFO_DEF, 'LFO shape') }} />}
        {type <= 1 && <button className="v-sel" data-info="Start a drawing from a preset" onClick={e => menuAt(e, (type === 1 ? PATH_PRESETS : LFO_PRESETS).map(([l, v]) => ({ label: l, fn: () => put(v) })))}><span>Presets</span><Icon name="chevDown" size={8} /></button>}
        {drawn && <button className="v-sel" data-info="Grid the points snap to" onClick={e => menuAt(e, GRIDS.map(g => ({ label: `${g}`, fn: () => setGrid(g) })))}><em>Grid</em><span>{grid}</span><Icon name="chevDown" size={8} /></button>}
        {drawn && type === 0 && <button className={`v-tog ${tool === 'steps' ? 'on' : ''}`} data-info="Draw flat steps by dragging across the graph" onClick={() => setTool(t => t === 'steps' ? 'points' : 'steps')}>Draw</button>}
        {drawn && <button className="v-tog" data-info="Turn the drawing upside down" onClick={() => flip(p => p.map(q => ({ ...q, y: 1 - q.y })))}>Flip</button>}
        {drawn && type === 0 && <button className="v-tog" data-info="Play the drawing backwards" onClick={() => flip(p => p.map((_, i) => { const q = p[p.length - 1 - i], prev = p[p.length - 2 - i]; return { x: 1 - q.x, y: q.y, c: prev ? -prev.c : 0 } }))}>Reverse</button>}
        <span className="v-gap" />
        <button className="v-tog" data-info="Copy this LFO" onClick={() => copyLfo(s, n)}>Copy</button>
        <button className="v-tog" data-info="Paste the copied LFO here" onClick={() => clip ? pasteLfo(s, n) : toast('Copy an LFO first')}>Paste</button>
      </div>
      <LfoEditor n={n} grid={grid} tool={tool} />
      <div className="v-row">
        <div className="v-stack"><VToggle k={k + 'sync'} label="Sync" /><VToggle k={k + 'mono'} label="Mono" info="Mono: every voice shares this LFO" /></div>
        {sync ? <DivKnob k={k + 'div'} /> : <VKnob k={k + 'rate'} />}
        <VKnob k={k + 'phase'} /><VKnob k={k + 'dly'} /><VKnob k={k + 'rise'} /><VKnob k={k + 'smth'} />
        <div className="v-stack"><VSelect k={k + 'trig'} label="Trig" /></div>
      </div>
    </>
  )
}
/** Division knob labelled with its current value. */
export function DivKnob({ k }: { k: string }) {
  return <VKnob k={k} label={LFO_DIVISIONS[useParam(k)]} />
}

function EnvPane({ n }: { n: number }) {
  const k = `e${n}_`
  return (
    <>
      <div className="v-edhead"><b style={{ color: srcColor(n) }}>Env {n}</b>{n === 1 && <span className="v-note">opens every Amp knob until you assign something else</span>}<span className="v-gap" /><VToggle k={k + 'leg'} label="Legato inverted" /></div>
      <EnvEditor n={n} />
      <div className="v-row">
        {['dly', 'a', 'h', 'd', 's', 'r'].map(x => <VKnob key={k + x} k={k + x} />)}
        <span className="v-div" />
        <VKnob k={k + 'ac'} label="A curve" /><VKnob k={k + 'dc'} label="D curve" /><VKnob k={k + 'rc'} label="R curve" />
      </div>
    </>
  )
}

export function ModStrip() {
  const [sel, setSel] = useState<Sel>({ kind: 'e', n: 1 })
  return (
    <div className="v-strip">
      <div className="v-sources">
        <div className="v-srow"><h5>Env</h5>{ten.map(n => <Tile key={n} src={n} label={String(n)} meter on={sel.kind === 'e' && sel.n === n} onSelect={() => setSel({ kind: 'e', n })} />)}</div>
        <div className="v-srow"><h5>LFO</h5>{ten.map(n => <LfoTile key={n} n={n} sel={sel} pick={setSel} />)}</div>
        {ROWS.map(([name, tiles]) => <div key={name} className="v-srow small"><h5>{name}</h5>{tiles.map(([src, l]) => <Tile key={src} src={src} label={l} />)}</div>)}
      </div>
      <div className="v-editor">{sel.kind === 'e' ? <EnvPane key={sel.n} n={sel.n} /> : <LfoPane key={sel.n} n={sel.n} />}</div>
      <div className="v-macros">
        {Array.from({ length: 8 }, (_, i) => (
          <div key={i} className="v-macro"><VKnob k={`mc${i + 1}`} label=" " size={30} /><Tile src={31 + i} label={`Macro ${i + 1}`} /></div>
        ))}
      </div>
    </div>
  )
}

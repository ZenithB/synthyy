// MATRIX tab: the modulation slots as a table, and the destination picker.

import React, { useMemo, useState } from 'react'
import { SOURCES, V_INDEX, V_MATRIX, VELCRO_PARAMS, VFX } from '../../audio/velcro/params'
import { toast } from '../../state/store'
import { Icon } from '../icons'
import { Bar, Pop, VSelect, VStore, VToggle, clearRoute, dstLabel, menuAt, srcColor, srcMenu, useKeys, useParam, useStore } from './core'

type Group = { name: string; ids: number[] }
/** Every modulatable param, grouped; FX knobs an effect doesn't have are left out. */
function groupsFor(s: VStore): Group[] {
  const by = new Map<string, number[]>()
  VELCRO_PARAMS.forEach((p, i) => {
    if (p.fixed) return
    const x = /^x(\d+)_p(\d)$/.exec(p.key)
    if (x && !VFX[s.get(`x${x[1]}_type`)]?.p[+x[2] - 1]) return
    by.set(p.group, [...(by.get(p.group) ?? []), i])
  })
  return [...by].map(([name, ids]) => ({ name, ids }))
}

function DestPicker({ slot, onClose }: { slot: number; onClose: () => void }) {
  const s = useStore()
  const cur = s.get(`m${slot}_dst`)
  const groups = useMemo(() => groupsFor(s), [s])
  const [q, setQ] = useState('')
  const [g, setG] = useState(VELCRO_PARAMS[cur]?.group ?? 'Osc A')
  const words = q.toLowerCase().split(/\s+/).filter(Boolean)
  const hits = words.length
    ? groups.flatMap(x => x.ids).filter(i => { const l = dstLabel(s, i).toLowerCase(); return words.every(w => l.includes(w)) }).slice(0, 120)
    : groups.find(x => x.name === g)?.ids ?? []
  const pick = (i: number) => { s.set(`m${slot}_dst`, i); onClose() }
  return (
    <Pop title={`Slot ${slot} destination`} onClose={onClose} width={560}>
      <input className="v-input" autoFocus placeholder="Search, e.g. filter cutoff" value={q} onChange={e => setQ(e.target.value)}
        onKeyDown={e => { if (e.key === 'Enter' && hits.length) pick(hits[0]); if (e.key === 'Escape') { e.stopPropagation(); onClose() } }} />
      <div className="v-dest">
        {!words.length && <div className="v-dest-g">{groups.map(x => <button key={x.name} className={x.name === g ? 'on' : ''} onClick={() => setG(x.name)}>{x.name}</button>)}</div>}
        <div className="v-dest-p">
          {hits.map(i => <button key={i} className={i === cur ? 'on' : ''} onClick={() => pick(i)}>{dstLabel(s, i)}</button>)}
          {!hits.length && <p className="v-note">Nothing matches “{q}”.</p>}
        </div>
      </div>
    </Pop>
  )
}

const Row = React.memo(function Row({ i, onDest }: { i: number; onDest: (i: number) => void }) {
  const s = useStore(), k = `m${i}_`
  const src = useParam(k + 'src'), dst = useParam(k + 'dst'), aux = useParam(k + 'aux'), on = useParam(k + 'on')
  const fx = /^x(\d+)_p/.exec(VELCRO_PARAMS[dst]?.key ?? '')?.[1], flt = /^(f\d)_var/.exec(VELCRO_PARAMS[dst]?.key ?? '')?.[1]
  useKeys([fx ? `x${fx}_type` : flt ? `${flt}_type` : k + 'dst'])
  return (
    <div className={`v-mrow ${on ? '' : 'v-off'}`} style={{ '--src': srcColor(src) } as React.CSSProperties}>
      <span className="v-mnum">{i}</span>
      <VToggle k={k + 'on'} power />
      <button className={`v-sel src ${src ? '' : 'empty'}`} onClick={e => menuAt(e, [{ label: 'None', fn: () => s.set(k + 'src', 0) }, ...srcMenu(src, v => s.set(k + 'src', v))])}><span>{src ? SOURCES[src] : 'Choose…'}</span><Icon name="chevDown" size={8} /></button>
      <Bar k={k + 'amt'} color={src ? `color-mix(in srgb, ${srcColor(src)} 55%, transparent)` : undefined} />
      <VSelect k={k + 'pol'} />
      <Bar k={k + 'crv'} />
      <button className={`v-sel dst ${dst < 0 ? 'empty' : ''}`} onClick={() => onDest(i)}><span>{dst < 0 ? 'Choose…' : dstLabel(s, dst)}</span><Icon name="chevDown" size={8} /></button>
      <button className={`v-sel ${aux ? '' : 'empty'}`} data-info="Aux: a second source that scales this route" onClick={e => menuAt(e, [{ label: 'None', fn: () => s.set(k + 'aux', 0) }, ...srcMenu(aux, v => s.set(k + 'aux', v))])}><span>{SOURCES[aux]}</span><Icon name="chevDown" size={8} /></button>
      <VToggle k={k + 'inv'} label="Invert" />
      <button className="v-ib" aria-label={`Clear slot ${i}`} data-info="Clear this slot" onClick={() => clearRoute(s, i)}><Icon name="close" size={11} /></button>
    </div>
  )
})

type Sort = 'slot' | 'src' | 'amt' | 'dst' | 'aux'
const SLOTS = Array.from({ length: V_MATRIX }, (_, i) => i + 1)
export function MatrixTab() {
  const s = useStore()
  useKeys(['routes'])
  const [all, setAll] = useState(false)
  const [sort, setSort] = useState<[Sort, 1 | -1]>(['slot', 1])
  const [dest, setDest] = useState<number | null>(null)
  const [open, setOpen] = useState<number[]>([]) // added rows still empty
  const used = (i: number) => s.get(`m${i}_src`) > 0 || s.get(`m${i}_dst`) >= 0
  const nUsed = SLOTS.filter(used).length
  const val = (i: number): number | string => {
    const r = s.route(i)
    return sort[0] === 'slot' ? i : sort[0] === 'dst' ? (r.dst < 0 ? '~' : dstLabel(s, r.dst)) : sort[0] === 'amt' ? Math.abs(r.amt) : r[sort[0] as 'src' | 'aux'] || 999
  }
  const rows = SLOTS.filter(i => all || used(i) || open.includes(i))
    .map(i => [i, val(i)] as const)
    .sort((a, b) => sort[1] * (typeof a[1] === 'string' ? a[1].localeCompare(String(b[1])) : a[1] - (b[1] as number)) || a[0] - b[0])
  const H = ({ id, children }: { id: Sort; children: React.ReactNode }) => (
    <button className={sort[0] === id ? 'on' : ''} onClick={() => setSort(([c, d]) => c === id ? [c, d === 1 ? -1 : 1] : [id, 1])}>{children}{sort[0] === id && <Icon name="chevDown" size={8} className={sort[1] < 0 ? 'v-up' : ''} />}</button>
  )
  return (
    <div className="v-matrix">
      <div className="v-bar-top">
        <h4>Modulation matrix</h4><span className="v-note">{nUsed} of {V_MATRIX} slots used</span><span className="v-gap" />
        <button className={`v-tog ${all ? 'on' : ''}`} onClick={() => setAll(a => !a)}>Show all slots</button>
        <button className="v-btn" onClick={() => { const i = SLOTS.find(x => !used(x) && !open.includes(x)); if (i) setOpen(o => [...o, i]); else toast(`All ${V_MATRIX} matrix slots are in use`) }}><Icon name="plus" size={11} /> Add route</button>
      </div>
      <div className="v-mrow head"><H id="slot">#</H><span /><H id="src">Source</H><H id="amt">Amount</H><span>Polarity</span><span>Curve</span><H id="dst">Destination</H><H id="aux">Aux</H><span>Aux side</span><span /></div>
      <div className="v-mbody">
        {rows.map(([i]) => <Row key={i} i={i} onDest={setDest} />)}
        {!rows.length && <p className="v-empty">No modulation yet. Drag a source from the strip below onto any knob, or add a route here.</p>}
      </div>
      {dest !== null && <DestPicker slot={dest} onClose={() => setDest(null)} />}
    </div>
  )
}

/** Matrix destinations that follow two FX slots trading places. */
export function remapFxDst(s: VStore, a: number, b: number): Record<string, number> {
  const out: Record<string, number> = {}
  for (const i of SLOTS) {
    const m = /^x(\d+)(_.+)$/.exec(VELCRO_PARAMS[s.get(`m${i}_dst`)]?.key ?? '')
    if (m && (+m[1] === a || +m[1] === b)) out[`m${i}_dst`] = V_INDEX[`x${+m[1] === a ? b : a}${m[2]}`]
  }
  return out
}

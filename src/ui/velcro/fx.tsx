// FX tab: ten slots in processing order across Main, Bus 1 and Bus 2.

import React, { useMemo, useRef } from 'react'
import { V_FX, VFX, filterVarLabel } from '../../audio/velcro/params'
import { Icon } from '../icons'
import { beginVDrag } from '../widgets'
import { FILTER_GROUPS, VKnob, VSelect, VStore, VToggle, groupMenu, menuAt, useParam, useStore } from './core'
import { remapFxDst } from './matrix'

const PARTS = ['type', 'on', 'bus', 'band', 'mix', 'p1', 'p2', 'p3', 'p4', 'p5', 'p6']
const WET: Record<string, number> = { Delay: 0.3, Reverb: 0.3, Convolve: 0.3, Chorus: 0.5, Flanger: 0.5, Phaser: 0.5, Hyper: 0.5 }

function setType(s: VStore, i: number, t: number) {
  const fx = VFX[t]
  s.patch({
    [`x${i}_type`]: t || undefined, [`x${i}_mix`]: WET[fx.name],
    ...Object.fromEntries([1, 2, 3, 4, 5, 6].map(p => [`x${i}_p${p}`, fx.p[p - 1]?.def])),
  }, t ? `Add ${fx.name}` : 'Remove effect')
}
function swap(s: VStore, a: number, b: number) {
  if (a === b) return
  const p: Record<string, number> = remapFxDst(s, a, b)
  for (const k of PARTS) { p[`x${a}_${k}`] = s.get(`x${b}_${k}`); p[`x${b}_${k}`] = s.get(`x${a}_${k}`) }
  s.patch(p, 'Reorder effects')
}

function Choice({ k, label, steps, groups }: { k: string; label: string; steps: string[]; groups?: [string, number[]][] }) {
  const s = useStore(), v = Math.round(useParam(k) * (steps.length - 1))
  const pick = (i: number) => s.set(k, i / (steps.length - 1))
  return (
    <div className="v-choice" data-vdst={k}><em>{label}</em>
      <button className="v-sel" onClick={e => menuAt(e, groups ? groupMenu(groups, steps, v, pick) : steps.map((n, i) => ({ label: i === v ? <b className="v-cur">{n}</b> : n, fn: () => pick(i) })))}><span>{steps[v]}</span><Icon name="chevDown" size={8} /></button>
    </div>
  )
}
function P({ i, p, type }: { i: number; p: number; type: number }) {
  const k = `x${i}_p${p}`, d = VFX[type].p[p - 1]
  const p1 = useParam(`x${i}_p1`)
  const label = VFX[type].name === 'Filter' && d.label === 'Var' ? filterVarLabel(Math.round(p1 * (VFX[type].p[0].steps!.length - 1))) : d.label
  const over = useMemo(() => ({ label, fmt: d.fmt, def: d.def }), [label, d])
  if (d.steps) return <Choice k={k} label={d.label} steps={d.steps} groups={VFX[type].name === 'Filter' ? FILTER_GROUPS : undefined} />
  return <VKnob k={k} over={over} />
}

function Slot({ i }: { i: number }) {
  const s = useStore(), type = useParam(`x${i}_type`), on = useParam(`x${i}_on`), bus = useParam(`x${i}_bus`)
  const over = useRef<HTMLElement | null>(null)
  const types = (e: React.MouseEvent) => menuAt(e, VFX.map((f, t) => ({ label: t === type ? <b className="v-cur">{f.name}</b> : t ? f.name : 'Empty', fn: () => setType(s, i, t) })))
  const grab = (e: React.PointerEvent) => {
    if (e.button !== 0) return
    e.preventDefault()
    const me = e.currentTarget.closest<HTMLElement>('.v-fx')!
    me.classList.add('moving')
    const aim = (el: HTMLElement | null) => { over.current?.classList.remove('v-over'); over.current = el; el?.classList.add('v-over') }
    beginVDrag(ev => { const el = (document.elementFromPoint(ev.clientX, ev.clientY) as HTMLElement | null)?.closest<HTMLElement>('.v-fx') ?? null; aim(el === me ? null : el) },
      () => { const to = Number(over.current?.dataset.slot); aim(null); me.classList.remove('moving'); if (to) swap(s, i, to) })
  }
  return (
    <section className={`v-panel v-fx bus${bus} ${type ? '' : 'none'}`} data-slot={i}>
      <header>
        <span className="v-grip" onPointerDown={grab} data-info="Drag onto another slot to swap them"><i />{i}</span>
        {type > 0 && <VToggle k={`x${i}_on`} power />}
        <button className={`v-sel type ${type ? '' : 'empty'}`} onClick={types}><span>{type ? VFX[type].name : 'Add effect'}</span><Icon name="chevDown" size={8} /></button>
        <span className="v-gap" />
        {type > 0 && <><VSelect k={`x${i}_bus`} label="On" /><VSelect k={`x${i}_band`} label="Band" />
          <button className="v-ib" aria-label="Remove effect" onClick={() => setType(s, i, 0)}><Icon name="close" size={11} /></button></>}
      </header>
      {type > 0 && <div className={`v-row ${on ? '' : 'v-off'}`}>
        {VFX[type].p.map((_, p) => <P key={`${type}.${p}`} i={i} p={p + 1} type={type} />)}
        <span className="v-gap" /><VKnob k={`x${i}_mix`} />
      </div>}
    </section>
  )
}

export function FxTab() {
  return (
    <div className="v-fxtab">
      <div className="v-bar-top">
        <h4>Effects</h4><span className="v-note">run in slot order on each bus</span><span className="v-gap" />
        <div className="v-busbox"><h5>Band split</h5><VKnob k="x_lo" label="Low" /><VKnob k="x_hi" label="High" /></div>
        <div className="v-busbox b1"><h5>Bus 1</h5><VKnob k="b1_level" label="Level" /><VSelect k="b1_to" label="To" /></div>
        <div className="v-busbox b2"><h5>Bus 2</h5><VKnob k="b2_level" label="Level" /><VSelect k="b2_to" label="To" /></div>
      </div>
      <div className="v-fxgrid">{Array.from({ length: V_FX }, (_, i) => <Slot key={i} i={i + 1} />)}</div>
    </div>
  )
}

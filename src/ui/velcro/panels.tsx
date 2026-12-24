// OSC, MIX, ARP and GLOBAL tabs.

import React, { useState } from 'react'
import { getSampleBuffer, listSamples } from '../../audio/samples'
import { loadMultisample, rootFromName } from '../../audio/velcro/sfz'
import {
  FILTERS, OSC_NAMES, WARPS, WAVETABLES, WT_CUSTOM, V_NOISE_SLOT, filterVarLabel, vOscSlot, vSlotKey, vspec,
} from '../../audio/velcro/params'
import { setInstLayer } from '../../state/doc'
import { toast } from '../../state/store'
import { clamp } from '../../types'
import { Icon } from '../icons'
import { MenuItem, beginVDrag } from '../widgets'
import {
  DimWhenOff, FILTER_GROUPS, Panel, Pop, VKnob, VNum, VSelect, VStore, VToggle, WARP_GROUPS, menuAt, useData, useFrame, useKeys, useLayer, useParam, useStore,
} from './core'
import { FilterDisplay, PointEditor, SampleDisplay, WaveDisplay } from './displays'
import { DivKnob } from './modulation'
import { WavetableEditor } from './WavetableEditor'


// ---------------- samples ----------------

const slotName = (s: VStore, key: string, id: string) => s.layerName(key) || listSamples().find(x => x.id === id)?.name || 'Sample'
/** Library samples by folder. */
function sampleItems(pick: (id: string, name: string) => void): MenuItem[] {
  const by = new Map<string, MenuItem[]>()
  for (const x of listSamples()) by.set(x.folder || 'Unfiled', [...(by.get(x.folder || 'Unfiled') ?? []), { label: x.name, fn: () => { getSampleBuffer(x.id); pick(x.id, x.name) } }])
  return by.size ? [...by].map(([label, items]) => ({ label, items })) : [{ label: 'No samples yet. Drag one in from the browser', fn: () => {}, disabled: true }]
}
const dropSample = (fn: (id: string, name: string) => void) => ({
  onDragOver: (e: React.DragEvent) => { if (e.dataTransfer.types.includes('stg/sample')) { e.preventDefault(); e.stopPropagation(); e.currentTarget.classList.add('v-over') } },
  onDragLeave: (e: React.DragEvent) => { if (!e.currentTarget.contains(e.relatedTarget as Node)) e.currentTarget.classList.remove('v-over') },
  onDrop: (e: React.DragEvent) => {
    e.currentTarget.classList.remove('v-over')
    const d = e.dataTransfer.getData('stg/sample'); if (!d) return
    e.preventDefault(); e.stopPropagation()
    const at = d.indexOf('::')
    fn(at < 0 ? d : d.slice(0, at), at < 0 ? 'Sample' : d.slice(at + 2))
  },
})

type Zone = { z: number; root: number; lo: number; hi: number; vlo: number; vhi: number }
const parseZones = (v: string): Zone[] => v.split(';').filter(Boolean).map(t => { const [z, root, lo, hi, vlo, vhi] = t.split(',').map(Number); return { z, root, lo, hi, vlo, vhi } })
const fmtZones = (z: Zone[]) => z.map(q => [q.z, q.root, q.lo, q.hi, q.vlo, q.vhi].join()).join(';')
const NOTE = ['C', 'C#', 'D', 'D#', 'E', 'F', 'F#', 'G', 'G#', 'A', 'A#', 'B']
const noteName = (n: number) => `${NOTE[n % 12]}${Math.floor(n / 12) - 1}`

function addZone(s: VStore, o: number, id: string, name: string) {
  const zs = parseZones(s.data('ms' + o))
  const z = Array.from({ length: 16 }, (_, i) => i).find(i => !zs.some(q => q.z === i))
  if (z === undefined) { toast('All 16 zones are in use'); return }
  const root = rootFromName(name) ?? 60
  setInstLayer(s.id, vSlotKey(vOscSlot(o, z)), id, name)
  s.setData('ms' + o, fmtZones([...zs, { z, root, lo: 0, hi: 127, vlo: 0, vhi: 127 }]), 'Add zone')
}
function Zones({ o, onClose }: { o: number; onClose: () => void }) {
  const s = useStore(), zs = parseZones(useData('ms' + o))
  useKeys(['layers'])
  const save = (z: Zone[]) => s.setData('ms' + o, fmtZones(z), 'Edit zones')
  const num = (q: Zone, k: keyof Zone, note: boolean) => (
    <b className="v-zn" data-info="Drag up or down" onPointerDown={e => {
      e.preventDefault(); const y0 = e.clientY, v0 = q[k]
      beginVDrag(ev => save(zs.map(x => x.z === q.z ? { ...x, [k]: clamp(Math.round(v0 + (y0 - ev.clientY) / 4), 0, 127) } : x)))
    }}>{note ? noteName(q[k]) : q[k]}</b>
  )
  const spread = () => {
    const by = [...zs].sort((a, b) => a.root - b.root)
    save(by.map((q, i) => ({ ...q, lo: i ? Math.floor((by[i - 1].root + q.root) / 2) + 1 : 0, hi: i < by.length - 1 ? Math.floor((q.root + by[i + 1].root) / 2) : 127 })))
  }
  return (
    <Pop title={`Osc ${OSC_NAMES[o]} zones`} onClose={onClose} width={620}>
      <div className="v-zones" {...dropSample((id, n) => addZone(s, o, id, n))}>
        <div className="v-zrow head"><span>Sample</span><span>Root</span><span>Low key</span><span>High key</span><span>Low vel</span><span>High vel</span><span /></div>
        {zs.map(q => {
          const key = vSlotKey(vOscSlot(o, q.z))
          return <div key={q.z} className="v-zrow"><span>{slotName(s, key, s.layer(key))}</span>{num(q, 'root', true)}{num(q, 'lo', true)}{num(q, 'hi', true)}{num(q, 'vlo', false)}{num(q, 'vhi', false)}
            <button className="v-ib" aria-label="Remove zone" onClick={() => { save(zs.filter(x => x.z !== q.z)); setInstLayer(s.id, key, null) }}><Icon name="close" size={11} /></button></div>
        })}
        {!zs.length && <p className="v-empty">Drop samples here. A note in the name, such as “Piano C3”, sets the root.</p>}
      </div>
      <div className="v-popfoot"><button className="v-btn" onClick={e => menuAt(e, sampleItems((id, n) => addZone(s, o, id, n)))}><Icon name="plus" size={11} /> Add sample</button>
        <label className="v-btn">Import files or SFZ…<input type="file" multiple hidden accept="audio/*,.sfz,.wav,.aif,.aiff,.flac" onChange={async e => {
          const files = [...(e.target.files ?? [])]; e.target.value = ''
          if (!files.length) return
          const r = await loadMultisample(s.id, o, files)
          toast(!r.zones ? 'None of those files could be loaded' : r.missing.length ? `${r.zones} zones loaded, ${r.missing.length} samples not found` : `${r.zones} zones loaded`)
        }} /></label>
        <button className="v-btn" disabled={zs.length < 2} onClick={spread}>Spread across the keys</button><span className="v-note">{zs.length} of 16</span></div>
    </Pop>
  )
}

// ---------------- oscillators ----------------

const REMAP_GRAPH = [11, 12, 14]
/** Warps whose DSP ignores Var. */
const NO_VAR = [2, 3, 4, 6, 7, 8]
const isFM = (w: number) => w >= 33 && w <= 39
function Warp({ o, w }: { o: number; w: 1 | 2 }) {
  const k = `${'abc'[o]}_w${w}`, v = useParam(k)
  const [graph, setGraph] = useState(false)
  return (
    <div className="v-warp">
      <div className="v-stack"><VSelect k={k} label={`Warp ${w}`} groups={WARP_GROUPS} />
        {isFM(v) ? <VSelect k={k + 'k'} /> : REMAP_GRAPH.includes(v) ? <button className="v-tog" onClick={() => setGraph(true)}>Edit graph</button> : null}</div>
      {v > 0 && <><VKnob k={k + 'a'} label="Amt" />{!NO_VAR.includes(v) && <VKnob k={k + 'v'} label="Var" />}</>}
      {graph && <Pop title={`Osc ${OSC_NAMES[o]} ${WARPS[v]}`} onClose={() => setGraph(false)}>
        <div className="v-graph"><PointEditor dataKey={'rm' + (o * 2 + w - 1)} fallback="0,0,-0.225;0.5,0.5,0.225;1,1,0" grid={8} color={c => c.accent} /></div>
        <p className="v-note">Left to right is the phase coming in, bottom to top the phase read from the table.</p>
      </Pop>}
    </div>
  )
}

type Page = 'src' | 'uni' | 'uni2' | 'out'
function Osc({ o }: { o: number }) {
  const s = useStore(), n = OSC_NAMES[o], k = 'abc'[o] + '_'
  const type = useParam(k + 'type'), wt = useParam(k + 'wt'), route = useParam(k + 'rt')
  const slot = vSlotKey(vOscSlot(o)), id = useLayer(slot)
  const [stack, setStack] = useState(true)
  const [edit, setEdit] = useState(false), [zones, setZones] = useState(false)
  const [page, setPage] = useState<Page | null>(null)
  const table = type === 0
  const load = (sid: string, name: string) => type === 2 ? addZone(s, o, sid, name) : setInstLayer(s.id, slot, sid, name)
  const step = (d: number) => s.set(k + 'wt', (wt + d + (id ? WT_CUSTOM + 1 : WT_CUSTOM)) % (id ? WT_CUSTOM + 1 : WT_CUSTOM))
  const tableItems = (): MenuItem[] => [
    ...[0, 8, 16].map(a => ({ label: ['Classic', 'Motion', 'Texture'][a / 8], items: WAVETABLES.slice(a, a + 8).map((l, i) => ({ label: a + i === wt ? <b className="v-cur">{l}</b> : l, fn: () => s.set(k + 'wt', a + i) })) })),
    'sep', { label: wt === WT_CUSTOM ? <b className="v-cur">Custom</b> : 'Custom', fn: () => { s.set(k + 'wt', WT_CUSTOM); if (!id) setEdit(true) } },
    { label: 'Open wavetable editor…', fn: () => setEdit(true) },
  ]
  const zoneCount = parseZones(useData('ms' + o)).length
  const pages: [Page, string][] = [...(table ? [] : [['src', type === 3 ? 'Grains' : type === 4 ? 'Spectrum' : 'Sample'] as [Page, string]]), ['uni', 'Unison'], ['uni2', 'Spread'], ['out', 'Output']]
  const pg = pages.find(p => p[0] === page)?.[0] ?? pages[0][0]
  return (
    <section className={`v-panel v-osc o${o}`} {...(table ? {} : dropSample(load))}>
      <header>
        <VToggle k={k + 'on'} power /><h4>{n}</h4>
        <VSelect k={k + 'type'} onPick={v => { s.set(k + 'type', v); setPage(null) }} />
        {table ? <>
          <button className="v-ib" aria-label="Previous table" onClick={() => step(-1)}><Icon name="chevL" size={10} /></button>
          <button className="v-sel wide" onClick={e => menuAt(e, tableItems())} data-info="Wavetable. Click to choose"><span>{wt === WT_CUSTOM ? s.layerName(slot) || 'Custom' : WAVETABLES[wt]}</span><Icon name="chevDown" size={8} /></button>
          <button className="v-ib" aria-label="Next table" onClick={() => step(1)}><Icon name="chevR" size={10} /></button>
          <button className="v-tog" data-info="Switch between the whole table and one cycle" onClick={() => setStack(x => !x)}>{stack ? '3D' : '2D'}</button>
          <button className="v-tog" data-info="Open the wavetable editor" onClick={() => setEdit(true)}>Edit</button>
        </> : type === 2 ? <button className="v-sel wide" onClick={() => setZones(true)}><span>{zoneCount ? `${zoneCount} zone${zoneCount > 1 ? 's' : ''}` : 'Add zones…'}</span></button>
          : <><button className="v-sel wide" onClick={e => menuAt(e, sampleItems(load))}><span>{id ? slotName(s, slot, id) : 'Choose sample…'}</span><Icon name="chevDown" size={8} /></button>
            {id && <button className="v-ib" aria-label="Remove sample" onClick={() => setInstLayer(s.id, slot, null)}><Icon name="close" size={10} /></button>}</>}
      </header>
      <DimWhenOff k={k + 'on'} className="v-oscbody">
        <div className="v-screen">{table ? <WaveDisplay o={o} stack={stack} /> : <SampleDisplay o={o} id={id} name={slotName(s, slot, id)} />}</div>
        <div className="v-pitch"><VNum k={k + 'oct'} label="Oct" /><VNum k={k + 'semi'} label="Semi" /><VNum k={k + 'fine'} label="Fine" /><VNum k={k + 'crs'} label="Coarse" /><VToggle k={k + 'trk'} label="Key" info="Key track: the note played sets the pitch" /></div>
        <div className="v-row">
          {table ? <><VKnob k={k + 'pos'} label="Position" size={32} /><VKnob k={k + 'phase'} /><VKnob k={k + 'rand'} label="Random" /></>
            : type >= 3 ? <><VKnob k={k + 'spos'} label="Scan pos" size={32} /><VKnob k={k + 'scan'} label="Scan" /></>
              : <><VKnob k={k + 'st'} /><VKnob k={k + 'en'} /></>}
          <span className="v-gap" /><VKnob k={k + 'pan'} /><VKnob k={'amp_' + 'abc'[o]} size={32} /><VKnob k={k + 'level'} size={32} />
        </div>
        <div className="v-row v-warps"><Warp o={o} w={1} /><Warp o={o} w={2} /></div>
        <nav className="v-pages">{pages.map(([p, l]) => <button key={p} className={p === pg ? 'on' : ''} onClick={() => setPage(p)}>{l}</button>)}</nav>
        <div className="v-row v-page">
          {pg === 'uni' && <><VKnob k={k + 'uni'} label="Voices" /><VKnob k={k + 'det'} /><VKnob k={k + 'blend'} /><VKnob k={k + 'uwid'} label="Width" /><span className="v-gap" /><div className="v-stack"><VSelect k={k + 'umode'} label="Tuning" /><VSelect k={k + 'ustk'} label="Stack" /></div></>}
          {pg === 'uni2' && <><VKnob k={k + 'urng'} label="Range" />{table && <VKnob k={k + 'uwt'} label="Position" />}<VKnob k={k + 'uw1'} label="Warp 1" /><VKnob k={k + 'uw2'} label="Warp 2" /><span className="v-note">how far unison voices differ</span></>}
          {pg === 'out' && <><VSelect k={k + 'rt'} label="To" /><span className="v-gap" /><VKnob k={k + 'b1'} label="Bus 1" /><VKnob k={k + 'b2'} label="Bus 2" />{route === 7 && <span className="v-note">only feeds the buses and modulation</span>}</>}
          {pg === 'src' && <>
            {type === 3 && ['gden', 'glen', 'gwin', 'grp', 'grt', 'grn', 'grv'].map((x, i) => <VKnob key={x} k={k + x} size={24} label={['Density', 'Length', 'Window', 'R pos', 'R pitch', 'R pan', 'Reverse'][i]} />)}
            {type === 4 && ['slo', 'shi', 'sshf', 'sblr'].map((x, i) => <VKnob key={x} k={k + x} label={['Low cut', 'High cut', 'Shift', 'Blur'][i]} />)}
            {type !== 2 && type !== 3 && <VKnob k={k + 'root'} label="Root" />}
            {type !== 3 && <VKnob k={k + 'xf'} label="X-fade" />}
            <span className="v-gap" /><div className="v-stack"><VSelect k={k + 'loop'} label="Loop" />{type === 3 && <GrainMore k={k} />}</div>
          </>}
        </div>
      </DimWhenOff>
      {edit && <WavetableEditor trackId={s.id} osc={o} onClose={() => setEdit(false)} />}
      {zones && <Zones o={o} onClose={() => setZones(false)} />}
    </section>
  )
}
const GrainMore = ({ k }: { k: string }) => <div className="v-stackrow"><VNum k={k + 'root'} label="Root" /><VNum k={k + 'xf'} label="X-fade" /></div>

function Noise() {
  const s = useStore(), key = vSlotKey(V_NOISE_SLOT), id = useLayer(key), type = useParam('n_type')
  const load = (i: string, n: string) => { setInstLayer(s.id, key, i, n); s.set('n_type', 6) }
  return (
    <section className="v-panel v-noise" {...dropSample(load)}>
      <header><VToggle k="n_on" power /><h4>Noise</h4><VSelect k="n_type" /></header>
      <DimWhenOff k="n_on">
        {type === 6 && <button className="v-sel wide" onClick={e => menuAt(e, sampleItems(load))}><span>{id ? slotName(s, key, id) : 'Choose sample…'}</span><Icon name="chevDown" size={8} /></button>}
        <div className="v-row"><VKnob k="n_col" label={type === 6 ? 'Pitch' : 'Color'} /><VKnob k="n_pan" /><VKnob k="amp_n" /><VKnob k="n_level" /></div>
        <div className="v-stackrow"><VToggle k="n_trk" label="Key" info="Key track: the note played sets the pitch" /><VToggle k="n_one" label="One shot" /></div>
        <VSelect k="n_rt" label="To" />
      </DimWhenOff>
    </section>
  )
}
function Filter({ f }: { f: 1 | 2 }) {
  const s = useStore(), k = `f${f}_`, type = useParam(k + 'type')
  const step = (d: number) => s.set(k + 'type', (type + d + FILTERS.length) % FILTERS.length)
  return (
    <section className="v-panel v-filter">
      <header><VToggle k={k + 'on'} power /><h4>Filter {f}</h4>
        <button className="v-ib" aria-label="Previous filter" onClick={() => step(-1)}><Icon name="chevL" size={10} /></button>
        <VSelect k={k + 'type'} groups={FILTER_GROUPS} className="wide" />
        <button className="v-ib" aria-label="Next filter" onClick={() => step(1)}><Icon name="chevR" size={10} /></button>
        <VSelect k={k + 'rt'} label="To" /></header>
      <DimWhenOff k={k + 'on'} className="v-filtbody">
        <div className="v-screen"><FilterDisplay f={f} /></div>
        <div className="v-row"><VKnob k={k + 'cut'} /><VKnob k={k + 'res'} label="Reso" /><VKnob k={k + 'drv'} /><VKnob k={k + 'var'} label={filterVarLabel(type)} /><VKnob k={k + 'key'} label="Key" /><VKnob k={k + 'mix'} /><VKnob k={k + 'level'} /></div>
      </DimWhenOff>
    </section>
  )
}

export function OscTab() {
  return (
    <div className="v-osctab">
      <div className="v-oscs">{[0, 1, 2].map(o => <Osc key={o} o={o} />)}</div>
      <div className="v-lower">
        <Panel title="Sub" on="s_on" right={<VSelect k="s_wave" />} className="v-sub">
          <DimWhenOff k="s_on">
            <div className="v-row"><VKnob k="s_pan" /><VKnob k="amp_s" /><VKnob k="s_level" /></div>
            <div className="v-stackrow"><VNum k="s_oct" label="Oct" /><VNum k="s_crs" label="" /></div>
            <VSelect k="s_rt" label="To" />
          </DimWhenOff>
        </Panel>
        <Noise />
        <Filter f={1} /><Filter f={2} />
        <Panel title="Voicing" className="v-voicing">
          <div className="v-stackrow"><VNum k="g_poly" label="Voices" /></div>
          <div className="v-stackrow"><VToggle k="g_mono" /><VToggle k="g_leg" /></div>
          <div className="v-row"><VKnob k="g_porta" label="Glide" /><VKnob k="g_pcrv" label="Curve" /></div>
          <div className="v-stackrow"><VToggle k="g_palw" label="Always" /><VToggle k="g_pscl" label="Scaled" /></div>
        </Panel>
      </div>
    </div>
  )
}

// ---------------- mix ----------------

function VFader({ k }: { k: string }) {
  const s = useStore(), v = useParam(k)
  return (
    <div className="v-fader" data-vdst={k} data-info="Level: drag, double-click = reset" onDoubleClick={() => s.set(k, vspec(k).def)}
      onPointerDown={e => {
        if (e.button !== 0) return
        e.preventDefault(); const y0 = e.clientY, h = e.currentTarget.getBoundingClientRect().height
        beginVDrag(ev => s.set(k, clamp(v + (y0 - ev.clientY) / h / (ev.shiftKey ? 5 : 1), 0, 1)))
      }}><i style={{ height: `${v * 100}%` }} /><b style={{ bottom: `calc(${v * 100}% - 5px)` }} /><span>{Math.round(v * 100)}%</span></div>
  )
}
function Strip({ name, k, on, level = k + 'level', bus }: { name: string; k: string; on?: string; level?: string; bus?: boolean }) {
  const body = <>
    <VFader k={level} />
    <VKnob k={level} label="Level" />
    {bus ? <VSelect k={k + 'to'} label="To" /> : <><VKnob k={k + 'pan'} /><VSelect k={k + 'rt'} label="To" />
      <div className="v-sends"><VKnob k={k + 'b1'} label="Bus 1" size={24} /><VKnob k={k + 'b2'} label="Bus 2" size={24} /></div></>}
  </>
  return <Panel title={name} on={on} className="v-strip-ch">{on ? <DimWhenOff k={on} className="v-ch">{body}</DimWhenOff> : <div className="v-ch">{body}</div>}</Panel>
}
export function MixTab() {
  return (
    <div className="v-mix">
      {OSC_NAMES.map((n, o) => <Strip key={n} name={`Osc ${n}`} k={'abc'[o] + '_'} on={'abc'[o] + '_on'} />)}
      <Strip name="Sub" k="s_" on="s_on" /><Strip name="Noise" k="n_" on="n_on" />
      <Strip name="Filter 1" k="f1_" on="f1_on" /><Strip name="Filter 2" k="f2_" on="f2_on" />
      <Strip name="Bus 1" k="b1_" bus /><Strip name="Bus 2" k="b2_" bus />
      <Panel title="Main" className="v-strip-ch"><div className="v-ch"><VFader k="g_vol" /><VKnob k="g_vol" label="Master" /></div></Panel>
    </div>
  )
}

// ---------------- arp ----------------

type Step = { on: number; semi: number; vel: number; gate: number }
const STEP: Step = { on: 1, semi: 0, vel: 1, gate: 1 }
const DEFAULT_STEPS = Array.from({ length: 8 }, () => STEP)
const parseSteps = (v: string): Step[] => {
  const p = v.split(';').filter(Boolean).slice(0, 32).map(t => { const [on, semi, vel, gate] = t.split(',').map(Number); return { on: on ? 1 : 0, semi: semi || 0, vel: vel ?? 1, gate: gate ?? 1 } })
  return p.length ? p : DEFAULT_STEPS
}
const fmtSteps = (p: Step[]) => p.map(q => `${q.on},${q.semi},${Math.round(q.vel * 100) / 100},${Math.round(q.gate * 100) / 100}`).join(';')
let arpClip = ''

function StepEditor({ slot }: { slot: number }) {
  const s = useStore(), key = 'arp' + slot, raw = useData(key)
  const st = parseSteps(raw), save = (p: Step[]) => s.setData(key, fmtSteps(p), 'Edit arp pattern')
  const ref = React.useRef<HTMLDivElement>(null), last = React.useRef(-1)
  useFrame(m => {
    const i = m && m[0] > 0 && s.get('r_on') ? Math.floor(m[50]) % st.length : -1
    if (i === last.current) return
    const c = ref.current?.children
    if (c) { c[last.current]?.classList.remove('now'); c[i]?.classList.add('now') }
    last.current = i
  })
  /** Drag across a lane paints every step it passes. */
  const paint = (e: React.PointerEvent, f: (q: Step, y: number) => Step) => {
    if (e.button !== 0) return
    e.preventDefault()
    const lane = e.currentTarget.getBoundingClientRect(), row = ref.current!.getBoundingClientRect()
    let cur = st
    const at = (ev: { clientX: number; clientY: number }) => {
      const i = clamp(Math.floor((ev.clientX - row.left) / row.width * st.length), 0, st.length - 1)
      cur = cur.map((q, j) => j === i ? f(q, clamp(1 - (ev.clientY - lane.top) / lane.height, 0, 1)) : q)
      save(cur)
    }
    at(e); beginVDrag(at)
  }
  const resize = (n: number) => save(Array.from({ length: clamp(n, 1, 32) }, (_, i) => st[i] ?? st[i % st.length]))
  return (
    <Panel title={`Pattern ${slot + 1}`} className="v-steps" right={<>
      <span className="v-gap" /><span className="v-note">Used by the Pattern shape. Drag across a lane to draw</span>
      <button className="v-ib" aria-label="Fewer steps" onClick={() => resize(st.length - 1)}><Icon name="chevL" size={10} /></button><b className="v-count">{st.length} steps</b><button className="v-ib" aria-label="More steps" onClick={() => resize(st.length + 1)}><Icon name="chevR" size={10} /></button>
      {[8, 16, 32].map(n => <button key={n} className={`v-tog ${st.length === n ? 'on' : ''}`} onClick={() => resize(n)}>{n}</button>)}
      <button className="v-tog" onClick={() => save(st.map(() => ({ on: Math.random() < 0.8 ? 1 : 0, semi: [0, 0, 0, 7, 12, -12, 3, 5][Math.floor(Math.random() * 8)], vel: 0.5 + Math.random() * 0.5, gate: 0.4 + Math.random() * 0.6 })))}>Random</button>
      <button className="v-tog" onClick={() => { arpClip = fmtSteps(st); toast(`Pattern ${slot + 1} copied`) }}>Copy</button>
      <button className="v-tog" onClick={() => arpClip ? s.setData(key, arpClip, 'Paste arp pattern') : toast('Copy a pattern first')}>Paste</button>
      <button className="v-tog" onClick={() => s.setData(key, '', 'Clear arp pattern')}>Clear</button></>}>
      <div className="v-stepwrap">
        <div className="v-steplabels"><span>On</span><span>Transpose</span><span>Velocity</span><span>Gate</span></div>
        <div className="v-stepgrid" ref={ref}>
          {st.map((q, i) => (
            <div key={i} className={`v-step ${q.on ? '' : 'off'} ${i % 4 === 0 ? 'beat' : ''}`}>
              <button className="v-ston" aria-label={`Step ${i + 1}`} onPointerDown={e => { const on = q.on ? 0 : 1; paint(e, x => ({ ...x, on })) }}>{i + 1}</button>
              <div className="v-lane semi" onPointerDown={e => paint(e, (x, y) => ({ ...x, semi: Math.round(y * 48 - 24) }))} onDoubleClick={() => save(st.map((x, j) => j === i ? { ...x, semi: 0 } : x))}>
                <i style={{ bottom: `${50 + Math.min(0, q.semi) / 48 * 100}%`, height: `${Math.max(1.5, Math.abs(q.semi) / 48 * 100)}%` }} /><span>{q.semi > 0 ? '+' : ''}{q.semi}</span></div>
              <div className="v-lane" onPointerDown={e => paint(e, (x, y) => ({ ...x, vel: y }))}><i style={{ height: `${q.vel * 100}%` }} /></div>
              <div className="v-lane gate" onPointerDown={e => paint(e, (x, y) => ({ ...x, gate: y }))}><i style={{ height: `${Math.min(1, q.gate) * 100}%` }} /></div>
            </div>
          ))}
        </div>
      </div>
    </Panel>
  )
}
export function ArpTab() {
  const s = useStore(), slot = useParam('r_slot')
  return (
    <div className="v-arp">
      <Panel title="Arpeggiator" on="r_on" className="v-arpknobs">
        <div className="v-row">
          <div className="v-stack"><VSelect k="r_shape" label="Shape" /><VSelect k="r_retr" label="Retrigger" /></div><VToggle k="r_latch" />
          <span className="v-div" /><DivKnob k="r_div" /><VKnob k="r_gate" /><VKnob k="r_swing" /><VKnob k="r_prob" /><VKnob k="r_off" /><VKnob k="r_rep" />
          <span className="v-div" /><VKnob k="r_shift" /><VKnob k="r_range" label="Range" />
          <span className="v-div" /><VKnob k="r_vdec" label="Vel decay" /><VKnob k="r_vtgt" label="Vel target" />
          <span className="v-gap" />
          <div className="v-slots"><h5>Pattern slot</h5><div>{Array.from({ length: 12 }, (_, i) => <button key={i} className={i === slot ? 'on' : ''} onClick={() => s.set('r_slot', i)}>{i + 1}</button>)}</div></div>
        </div>
      </Panel>
      <StepEditor key={slot} slot={slot} />
    </div>
  )
}

// ---------------- global ----------------

export function GlobalTab() {
  return (
    <div className="v-global">
      <Panel title="Voices"><div className="v-row"><VKnob size={34} k="g_poly" label="Voices" /><VKnob size={34} k="g_tune" /><div className="v-stack"><VSelect k="g_steal" label="Steal" /><VSelect k="g_os" label="Quality" /></div></div>
        <div className="v-stackrow"><VToggle k="g_mono" /><VToggle k="g_leg" /><VToggle k="g_same" label="One per note" info="One voice per note: a repeated key reuses its own voice" /></div></Panel>
      <Panel title="Glide and bend"><div className="v-row"><VKnob size={34} k="g_porta" label="Time" /><VKnob size={34} k="g_pcrv" label="Curve" /><span className="v-gap" /><VKnob size={34} k="g_bup" label="Bend up" /><VKnob size={34} k="g_bdn" label="Bend down" /></div>
        <div className="v-stackrow"><VToggle k="g_palw" label="Always" /><VToggle k="g_pscl" label="Scaled by interval" /></div></Panel>
      <Panel title="Random per voice"><div className="v-row"><VKnob size={34} k="g_rpan" label="Pan" /><VKnob size={34} k="g_rdet" label="Detune" /><VKnob size={34} k="g_rcut" label="Cutoff" /><VKnob size={34} k="g_renv" label="Envelopes" /></div>
        <p className="v-note">Small differences for each new note.</p></Panel>
      <Panel title="Time scale"><div className="v-row"><VKnob size={34} k="g_escl" label="Envelopes" /><VKnob size={34} k="g_lscl" label="LFOs" /></div>
        <p className="v-note">Stretches every envelope or LFO together.</p></Panel>
      <Panel title="Velocity response" right={<><span className="v-gap" /><VKnob k="g_vamp" label="To volume" size={24} /></>} className="v-gpanel"><PointEditor dataKey="velc" fallback="0,0,0;1,1,0" color={c => c.accent} info="Played velocity (across) to velocity used (up)" /></Panel>
      <Panel title="Note response" className="v-gpanel"><PointEditor dataKey="notec" fallback="0,0,0;1,1,0" color={c => c.accent2} info="Note played (across) to the Note source's value (up)" /></Panel>
      <Panel title="Live MIDI" className="v-live-midi"><div className="v-row"><VKnob size={44} k="k_bend" label="Bend" /><VKnob size={44} k="k_wheel" label="Wheel" /><VKnob size={44} k="k_at" label="Aftertouch" /><VKnob size={44} k="k_expr" /><VToggle k="k_sus" label="Sustain" /></div>
        <p className="v-note">Resting positions. A controller overrides them while you play.</p></Panel>
    </div>
  )
}

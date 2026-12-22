// Kitbash device panel: 16 pads, each up to 4 layered samples.
//
// Left: the 4×4 pad grid (click = select + hear, drop a sample = add a layer,
// drop the Bank chip anywhere on the device = load slots 1–16 onto pads
// 1–16). Right: the selected pad — its knobs (level, pan, tune, tone, drive,
// choke, mode) and its four layer strips (drop a sample on a strip; level,
// tune, start, delay, decay). Bottom: Flatten pad (render the pad through
// the track's effects into the Bank as ONE sample), Mutate, snapshots A–D.

import React, { useState } from 'react'
import * as Y from 'yjs'
import { engine } from '../audio/engine'
import { instSchema, KB_PAD_COUNT, KB_LAYER_COUNT, KB_AUDITION_BASE } from '../audio/schema'
import {
  assignKitbashLayers, setInstParam, setInstParams, saveKitbashSnap, recallKitbashSnap, trackById,
} from '../state/doc'
import { bankById, slotSample, putInBank, grabNote } from '../audio/bank'
import { renderTrackNote } from '../audio/render'
import { trimSilence, normalize } from '../audio/grabdsp'
import { sliceToPads } from './slice'
import { setUI, toast } from '../state/store'
import { Knob, openMenu } from './widgets'
import { padRouteItems, PadRouteBadge } from './padRoute'
import { learnMenuItems, LearnBadge } from './midiLearnMenu'
import { Icon } from './icons'
import { useY } from './hooks'

const SNAPS = ['A', 'B', 'C', 'D']
const MUTATE_SPEC = { key: 'mut', label: 'Amount', min: 0, max: 1, def: 0.3, fmt: (v: number) => `${Math.round(v * 100)}%` }

function layerOf(layers: Y.Map<string> | undefined, names: Y.Map<string> | undefined, pad: number, j: number) {
  const id = layers?.get(`${pad}.${j}`)
  return id ? { id, name: names?.get(`${pad}.${j}`) || 'Sample' } : null
}

/** Parse a dropped "id::name" sample payload. */
function dropped(e: React.DragEvent): { id: string; name: string } | null {
  const s = e.dataTransfer.getData('stg/sample')
  if (!s) return null
  const [id, name] = s.split('::')
  return id ? { id, name: name || 'Sample' } : null
}

export function KitbashPanel({ trackId, inst }: { trackId: string; inst: Y.Map<any> }) {
  const params = inst.get('params') as Y.Map<number>
  const layers = inst.get('layers') as Y.Map<string> | undefined
  const names = inst.get('layerNames') as Y.Map<string> | undefined
  useY(params)
  const [pad, setPad] = useState(0)
  const [mut, setMut] = useState(0.3)
  const tname = trackById(trackId)?.get('name') ?? 'Track'
  const [busy, setBusy] = useState(false)
  const [slicing, setSlicing] = useState(false)
  const schema = instSchema('kitbash')
  const spec = (key: string) => schema.params.find(p => p.key === key)!
  const val = (key: string) => params.get(key) ?? spec(key).def
  const snaps = (inst.get('kbSnaps') as Record<string, unknown> | undefined) ?? {}

  const addToPad = (p: number, s: { id: string; name: string }, layer?: number) => {
    let j = layer
    if (j === undefined) {
      j = 0
      for (let k = 0; k < KB_LAYER_COUNT; k++) if (!layerOf(layers, names, p, k)) { j = k; break }
    }
    assignKitbashLayers(trackId, [{ pad: p, layer: j, sampleId: s.id, name: s.name }], `Pad ${p + 1} layer ${j + 1}`)
    setPad(p)
  }

  const loadBank = (bankId: string) => {
    const b = bankById(bankId)
    if (!b) return
    const assigns: { pad: number; layer: number; sampleId: string | null; name?: string }[] = []
    b.slots.forEach((_, i) => {
      const s = slotSample(b, i)
      if (s && i < KB_PAD_COUNT) assigns.push({ pad: i, layer: 0, sampleId: s.id, name: s.name })
    })
    if (!assigns.length) { toast(`“${b.name}” is empty — Grab something first`); return }
    assignKitbashLayers(trackId, assigns, `Load bank “${b.name}”`)
    toast(`Loaded ${assigns.length} sample${assigns.length === 1 ? '' : 's'} from “${b.name}” onto layer 1 of pads 1–${assigns[assigns.length - 1].pad + 1}`)
  }

  const flatten = async () => {
    setBusy(true)
    try {
      const raw = await renderTrackNote(trackId, pad, 1, 4)
      const t = raw && trimSilence(raw)
      if (!t) { toast('That pad is silent — nothing to flatten'); return }
      normalize(t.channels)
      const nm = `${(trackById(trackId)?.get('name') as string) || 'Kitbash'} pad ${pad + 1}`
      const res = await putInBank(t, nm)
      if (res) { setUI({ bankOpen: true, bankSel: res.slot }); toast(`Flattened pad ${pad + 1} → ${res.bank.name} · slot ${res.slot + 1}`) }
    } catch (e) {
      console.error(e); toast('Could not render that pad')
    } finally { setBusy(false) }
  }

  // Mutate: musical variations, scaled by Amount — tune ±7 st, tone, drive,
  // decay ×/÷ 2, level ±4 dB, start +10 %. Pads without samples are skipped.
  const mutate = (onlyPad: number | null) => {
    const out: Record<string, number> = {}
    const r = () => Math.random() * 2 - 1
    const clampTo = (key: string, v: number) => { const sp = spec(key); return Math.min(sp.max, Math.max(sp.min, v)) }
    for (let p = 0; p < KB_PAD_COUNT; p++) {
      if (onlyPad !== null && p !== onlyPad) continue
      let any = false
      for (let j = 0; j < KB_LAYER_COUNT; j++) {
        if (!layerOf(layers, names, p, j)) continue
        any = true
        const k = (s: string) => `p${p}l${j}_${s}`
        const dec = val(k('decay'))
        if (dec < 3.99) out[k('decay')] = clampTo(k('decay'), dec * Math.pow(2, r() * mut))
        out[k('level')] = clampTo(k('level'), val(k('level')) + r() * 4 * mut)
        out[k('start')] = clampTo(k('start'), val(k('start')) + Math.max(0, r()) * 0.1 * mut)
      }
      if (!any) continue
      out[`p${p}_tune`] = clampTo(`p${p}_tune`, Math.round(val(`p${p}_tune`) + r() * 7 * mut))
      out[`p${p}_tone`] = clampTo(`p${p}_tone`, val(`p${p}_tone`) + r() * 0.6 * mut)
      out[`p${p}_drive`] = clampTo(`p${p}_drive`, val(`p${p}_drive`) + r() * 0.4 * mut)
    }
    if (!Object.keys(out).length) { toast('Load some samples first'); return }
    setInstParams(trackId, out, onlyPad === null ? 'Mutate kit' : `Mutate pad ${onlyPad + 1}`)
  }

  const padNameOf = (p: number) => {
    for (let j = 0; j < KB_LAYER_COUNT; j++) { const l = layerOf(layers, names, p, j); if (l) return l.name }
    return ''
  }
  const padKnobs = ['level', 'pan', 'tune', 'tone', 'drive', 'choke', 'mode']
  const layerKnobs = ['level', 'tune', 'start', 'delay', 'decay']

  return (
    <div className="kitbash"
      onDragOver={e => { if (e.dataTransfer.types.includes('stg/bank')) e.preventDefault() }}
      onDrop={e => { const bk = e.dataTransfer.getData('stg/bank'); if (bk) { e.preventDefault(); loadBank(bk) } }}>
      <div className="kb-pads">
        {Array.from({ length: KB_PAD_COUNT }, (_, p) => {
          const filled = Array.from({ length: KB_LAYER_COUNT }, (_, j) => !!layerOf(layers, names, p, j))
          const nm = padNameOf(p)
          return (
            <button key={p} className={`kb-pad ${p === pad ? 'on' : ''} ${filled.some(Boolean) ? 'full' : ''}`}
              onClick={() => { setPad(p); engine.previewOn(trackId, p, 0.9) }}
              onDragOver={e => { if (e.dataTransfer.types.includes('stg/sample')) { e.preventDefault(); e.stopPropagation() } }}
              onDrop={e => { const s = dropped(e); if (s) { e.preventDefault(); e.stopPropagation(); addToPad(p, s) } }}
              onContextMenu={e => openMenu(e, [
                ...padRouteItems(trackId, p, `Pad ${p + 1}`),
                ...learnMenuItems({ kind: 'pad', trackId, pad: p }, `Kitbash pad ${p + 1}`),
                { label: <><Icon name="grab" size={11} /> Flatten pad → Bank (this device + track effects)</>, fn: () => { setPad(p); void flatten() } },
                { label: <><Icon name="grab" size={11} /> Grab pad through the mix → Bank (buses, sends, master)</>, fn: () => void grabNote(trackId, p, 1) },
                { label: <><Icon name="dice" size={11} /> Mutate this pad</>, fn: () => mutate(p) },
                { label: <><Icon name="close" size={11} /> Clear pad</>, danger: true, fn: () => assignKitbashLayers(trackId, Array.from({ length: KB_LAYER_COUNT }, (_, j) => ({ pad: p, layer: j, sampleId: null })), `Clear pad ${p + 1}`) },
              ])}
              data-info={`Pad ${p + 1}${nm ? ` — ${nm}` : ' (empty)'} · click to hear · drop a sample to add a layer · right-click for Output / Flatten / Mutate / Clear`}>
              <span className="kb-pad-num">{p + 1}</span>
              <PadRouteBadge trackId={trackId} pad={p} />
              <LearnBadge t={{ kind: 'pad', trackId, pad: p }} />
              <span className="kb-pad-name">{nm}</span>
              <span className="kb-dots">{filled.map((f, j) => <i key={j} className={f ? 'on' : ''} />)}</span>
            </button>
          )
        })}
      </div>
      <div className="kb-edit">
        <div className="kb-edit-head">Pad {pad + 1}</div>
        <div className="kb-knobs">
          {padKnobs.map(k => {
            const key = `p${pad}_${k}`
            const sp = spec(key)
            return <Knob key={key} spec={{ ...sp, label: k[0].toUpperCase() + k.slice(1) }} value={val(key)} onChange={v => setInstParam(trackId, key, v)} size={32}
              learn={{ id: `inst|${trackId}|${key}`, label: `${tname} · Kitbash pad ${pad + 1} ${k}` }} />
          })}
        </div>
        {Array.from({ length: KB_LAYER_COUNT }, (_, j) => {
          const l = layerOf(layers, names, pad, j)
          return (
            <div key={j} className={`kb-layer ${l ? 'full' : ''}`}
              onDragOver={e => { if (e.dataTransfer.types.includes('stg/sample')) { e.preventDefault(); e.stopPropagation() } }}
              onDrop={e => { const s = dropped(e); if (s) { e.preventDefault(); e.stopPropagation(); addToPad(pad, s, j) } }}>
              <div className="kb-layer-name"
                onClick={() => l && engine.previewOn(trackId, KB_AUDITION_BASE + pad * KB_LAYER_COUNT + j, 0.9)}
                data-info={l ? `Layer ${j + 1}: “${l.name}” · click to hear this layer on its own, through the pad (pan, tune, tone, drive) and the track's effects · drop another sample to replace it` : `Layer ${j + 1} (empty) · drop a sample from the Bank or browser here`}>
                <span className="kb-layer-num">L{j + 1}</span>
                <span className="kb-layer-label">{l ? l.name : 'drop a sample'}</span>
                {l && <button className="icon-btn" onClick={e => { e.stopPropagation(); assignKitbashLayers(trackId, [{ pad, layer: j, sampleId: null }], `Clear pad ${pad + 1} layer ${j + 1}`) }} data-info="Remove this layer"><Icon name="close" size={10} /></button>}
              </div>
              <div className="kb-knobs small">
                {layerKnobs.map(k => {
                  const key = `p${pad}l${j}_${k}`
                  const sp = spec(key)
                  return <Knob key={key} spec={{ ...sp, label: k[0].toUpperCase() + k.slice(1) }} value={val(key)} onChange={v => setInstParam(trackId, key, v)} size={26} disabled={!l} disabledInfo="Drop a sample on this layer first"
                    learn={{ id: `inst|${trackId}|${key}`, label: `${tname} · Kitbash pad ${pad + 1} layer ${j + 1} ${k}` }} />
                })}
              </div>
            </div>
          )
        })}
      </div>
      <div className="kb-tools">
        <button className="bbtn" disabled={busy} onClick={flatten}
          data-info="Render this pad through the track's effects into the Bank as one sample (layers, tone, drive and effects baked in)">
          <Icon name="grab" size={11} /> {busy ? 'Rendering…' : 'Flatten pad'}
        </button>
        <span className={`kb-slice ${slicing ? 'busy' : ''}`}
          onDragOver={e => { if (e.dataTransfer.types.includes('stg/sample')) { e.preventDefault(); e.stopPropagation() } }}
          onDrop={async e => {
            const smp = dropped(e); if (!smp) return
            e.preventDefault(); e.stopPropagation()
            setSlicing(true)
            try { await sliceToPads(trackId, smp.id, smp.name) } finally { setSlicing(false) }
          }}
          data-info="Slice a loop: drop a drum loop here — its hits go onto pads 1…n and a new clip replays it">
          <Icon name="steps" size={11} /> {slicing ? 'Slicing…' : 'Drop a loop to slice'}
        </span>
        <span className="kb-sep" />
        <Knob spec={MUTATE_SPEC} value={mut} onChange={setMut} size={26} learn={{ id: 'live|kb-mutate', label: 'Kitbash mutate amount (while shown)' }} />
        <button className="bbtn" onClick={() => mutate(null)} data-info="Randomly vary tune, tone, drive, decay, level and start across the kit by Amount (undo with Ctrl/Cmd+Z)">
          <Icon name="dice" size={11} /> Mutate
        </button>
        <span className="kb-sep" />
        <span className="kb-snaps" data-info="Snapshots: click to recall, right-click to save the current settings">
          {SNAPS.map(sl => (
            <button key={sl} className={`kb-snap ${snaps[sl] ? 'full' : ''}`}
              onClick={() => { if (!recallKitbashSnap(trackId, sl)) { saveKitbashSnap(trackId, sl); toast(`Saved snapshot ${sl}`) } }}
              onContextMenu={e => { e.preventDefault(); saveKitbashSnap(trackId, sl); toast(`Saved snapshot ${sl}`) }}>{sl}</button>
          ))}
        </span>
      </div>
    </div>
  )
}

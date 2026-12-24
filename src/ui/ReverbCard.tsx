// The Reverb card. Classic shows its two original knobs; every other Type adds
// the sections below, showing only what that Type uses (docs/REVERB.md).

import React from 'react'
import * as Y from 'yjs'
import { setFxParam, setFxParams, clips, clipKey, isAudioClip } from '../state/doc'
import { fxSchema, reverbUses, ParamSpec } from '../audio/schema'
import { ctlSpec } from '../audio/controls'
import { importSampleFile } from '../audio/samples'
import { Knob, openMenu, learnContext, CtlBadge } from './widgets'
import { toast } from '../state/store'
import { Icon } from './icons'

type P = Record<string, number>
const SPECS = fxSchema('reverb').params
const spec = (k: string) => SPECS.find(s => s.key === k) as ParamSpec
const BASE: P = Object.fromEntries(SPECS.filter(s => s.key !== 'mix').map(s => [s.key, s.def]))

// Picking a space also sets the decay it would have in real life.
const PLATE_T = [2.4, 2.8, 1.4, 3.2]
const CHAMBER_T = [2.1, 1.7, 1.2]
const PLACE_T = [0.5, 0.9, 2.2, 6.5, 2.8, 4.0, 7.5, 1.6, 2.4]
const MODE_SET: P[] = [
  {}, { size: 0.9, space: 0.45 }, { size: 2.6, space: 0.5 }, { size: 4, space: 0.65, preFb: 0.45, pre: 0.12, mod: 0.4, diff: 0.8 },
  { size: PLATE_T[0], pre: 0.015 }, { size: CHAMBER_T[0] }, { size: PLACE_T[2] }, { damp: 0, pre: 0.0005 },
]
// Each damping type works from a different part of the spectrum.
const DAMP_HZ = [6000, 4000, 2500, 5000, 300, 4000, 5000, 5000]

const PRESETS: [string, P][] = [
  ['Tight room', { mode: 1, size: 0.45, space: 0.25, early: 0.65, diff: 0.4, damp: 0.35 }],
  ['Live drum room', { mode: 6, place: 1, size: 0.9, mic: 2, drive: 0.25, early: 0.6 }],
  ['Vocal plate', { mode: 4, plate: 0, size: 2, pre: 0.04, loCut: 250, treble: 2 }],
  ['Dark plate', { mode: 4, plate: 3, size: 3.2, pre: 0.02, drive: 0.2 }],
  ['Sixties chamber', { mode: 5, chamber: 0, size: 2.1, pre: 0.111, preFb: 0.38, drive: 0.35, wow: 0.25, loCut: 180, hiCut: 7000, spk: 1 }],
  ['Mirrored slap', { mode: 5, chamber: 1, size: 0.8, pre: 0.09, preFb: 0.2, mic: 0, dampType: 7, damp: 0.4 }],
  ['Concert hall', { mode: 6, place: 2, size: 2.2, pre: 0.025, damp: 0.2 }],
  ['Cathedral', { mode: 6, place: 3, size: 6.5, pre: 0.04, damp: 0.25 }],
  ['Surf spring', { mode: 6, place: 8, size: 2.4, drive: 0.3 }],
  ['Soft hall pad', { mode: 2, size: 6, space: 0.8, diff: 1, mod: 0.45, early: 0.2, loCut: 150 }],
  ['Frozen grains', { mode: 2, size: 8, space: 0.95, dens: 0, diff: 0.2, mod: 0.3 }],
  ['Nebula swell', { mode: 3, size: 5, space: 0.8, pre: 0.25, preFb: 0.7, mod: 0.6, rate: 0.3, loCut: 200, hiCut: 9000 }],
  ['Metal resonator', { mode: 3, size: 1.2, space: 0.95, dens: 0, pre: 0.006, preFb: 0.85, mod: 0.1 }],
  ['Dub echo', { mode: 1, preSync: 8, preFb: 0.6, verb: 0.4, drive: 0.4, wow: 0.35, loCut: 300, hiCut: 3500, size: 1.8 }],
  ['Backwards plate', { mode: 4, plate: 1, size: 1.4, rev: 1, pre: 0.0005 }],
  ['Under the vocal', { mode: 4, plate: 1, size: 2.4, duck: 0.7, loCut: 300, pre: 0.03 }],
]

/** Decay share of lows / mids / highs; mirrors fx/space/damp.rs. */
function dampShares(ty: number, a: number, bass: number): [number, number, number] {
  const k = (left: number) => Math.pow(left, a)
  const t: [number, number, number][] = [
    [1, 1, k(0.22)], [1, k(0.65), k(0.07)], [1, k(0.3), k(0.05)], [k(0.12), k(0.25), k(0.35)],
    [k(0.08), 1, 1], [k(0.12), 1, k(0.08)], [1, k(0.12), 1], [k(0.15), k(0.4), 1],
  ]
  const [l, m, h] = t[ty] ?? t[0]
  return [l * bass, m, h]
}

const LINES: [string, string][] = [['Lows', 'var(--danger)'], ['Mids', 'var(--accent)'], ['Highs', 'var(--accent2)']]
/** How long lows, mids and highs ring, on a square-root time axis. */
function DecayView({ g }: { g: (k: string) => number }) {
  const W = 270, H = 92, MAX = 12
  const x = (t: number) => 4 + Math.sqrt(Math.min(1, t / MAX)) * (W - 8)
  const T = g('size'), pre = Math.min(g('pre'), 2)
  const shares = dampShares(g('dampType'), g('damp'), g('bass'))
  const rev = g('mode') >= 4 && g('rev') >= 0.5
  const frozen = reverbUses(g('mode'), 'freeze') && g('freeze') >= 0.5
  return (
    <svg className="rv-graph" width={W} height={H} data-info="How long the lows, mids and highs of the tail last with this Decay and damping">
      {[0.1, 0.5, 2, 6].map(t => <g key={t}><line x1={x(t)} x2={x(t)} y1={0} y2={H} stroke="var(--border)" /><text x={x(t) + 3} y={H - 4}>{t}s</text></g>)}
      {LINES.map(([nm, col], i) => {
        const end = Math.max(0.03, T * shares[i])
        const pts = Array.from({ length: 41 }, (_, j) => {
          const u = j / 40, y = frozen ? 0 : rev ? 1 - u : u
          return `${x(pre + (frozen ? MAX : end) * u).toFixed(1)},${(6 + i * 2 + y * (H - 22)).toFixed(1)}`
        })
        return <g key={nm}><polyline className="rv-line" points={pts.join(' ')} stroke={col} /><text x={W - 4} y={12 + i * 11} textAnchor="end" style={{ fill: col }}>{nm} {frozen ? 'held' : `${end.toFixed(end < 1 ? 2 : 1)}s`}</text></g>
      })}
    </svg>
  )
}

export function ReverbCard({ trackId, fxId, fx, name }: { trackId: string; fxId: string; fx: Y.Map<any>; name: string }) {
  const params = fx.get('params') as Y.Map<number>
  const g = (k: string) => params.get(k) ?? spec(k).def
  const mode = Math.round(g('mode'))
  const file = fx.get('sampleName') as string | undefined
  const id = (k: string) => `fx|${trackId}|${fxId}|${k}`
  const label = (k: string) => `${name} · Reverb ${spec(k).label}`
  const set = (k: string, v: number) => {
    // lists that bring a sensible companion setting do both in one undo step
    if (k === 'mode') {
      const own: P = v === 4 ? { size: PLATE_T[g('plate')] } : v === 5 ? { size: CHAMBER_T[g('chamber')] } : v === 6 ? { size: PLACE_T[g('place')] } : {}
      // coming from Classic, take the whole starting point; between types only the decay
      const start = mode === 0 || v === 7 || v === 3 ? MODE_SET[v] : v ? { size: MODE_SET[v].size } : {}
      setFxParams(trackId, fxId, { mode: v, ...start, ...own }, 'Reverb type')
    }
    else if (k === 'plate') setFxParams(trackId, fxId, { plate: v, size: PLATE_T[v] }, 'Reverb plate')
    else if (k === 'chamber') setFxParams(trackId, fxId, { chamber: v, size: CHAMBER_T[v] }, 'Reverb chamber')
    else if (k === 'place') setFxParams(trackId, fxId, { place: v, size: PLACE_T[v] }, 'Reverb space')
    else if (k === 'dampType') setFxParams(trackId, fxId, { dampType: v, dampHz: DAMP_HZ[v] }, 'Reverb damping')
    else setFxParam(trackId, fxId, k, v)
  }
  const list = (k: string, info: string) => reverbUses(mode, k) && (
    <label key={k} className="fx-menu" data-info={`${info} (right-click: MIDI learn)`} onContextMenu={learnContext(id(k), label(k), [], ctlSpec(spec(k)))}>
      <span className="fx-menu-label">{spec(k).label}</span>
      <select className="device-select" aria-label={`Reverb ${spec(k).label}`} value={Math.round(g(k))} onChange={e => set(k, +e.target.value)}>
        {spec(k).steps!.map((s, i) => <option key={s} value={i}>{s}</option>)}
      </select>
    </label>
  )
  const knob = (k: string) => reverbUses(mode, k) && (
    <Knob key={k} spec={spec(k)} value={g(k)} onChange={v => set(k, v)} size={34} learn={{ id: id(k), label: label(k) }} />
  )
  const toggle = (k: string, icon: string, info: string) => reverbUses(mode, k) && (
    <button key={k} className={`tbtn ${g(k) >= 0.5 ? 'on' : ''}`} data-info={`${info} (right-click: MIDI learn)`}
      onClick={() => set(k, g(k) >= 0.5 ? 0 : 1)} onContextMenu={learnContext(id(k), label(k))}>
      <Icon name={icon} size={12} /> {spec(k).label}<CtlBadge id={id(k)} label="" />
    </button>
  )
  const load = (s: { id: string; name: string }) => {
    setFxParams(trackId, fxId, mode === 7 ? {} : { mode: 7, ...MODE_SET[7] }, 'Load impulse', s)
    toast(`Reverb uses “${s.name}”`)
  }
  const pick = () => {
    const input = document.createElement('input')
    input.type = 'file'; input.accept = 'audio/*,.wav,.aif,.aiff,.flac'
    input.onchange = async () => {
      const f = input.files?.[0]; if (!f) return
      try { load(await importSampleFile(f)) } catch { toast('Could not decode that audio file') }
    }
    input.click()
  }
  const drop = {
    onDragOver: (e: React.DragEvent) => { const t = e.dataTransfer.types; if (t.includes('stg/sample') || t.includes('stg/clip') || t.includes('Files')) { e.preventDefault(); e.stopPropagation() } },
    onDrop: async (e: React.DragEvent) => {
      const s = e.dataTransfer.getData('stg/sample'), c = e.dataTransfer.getData('stg/clip'), f = e.dataTransfer.files?.[0]
      if (!s && !c && !f) return
      e.preventDefault(); e.stopPropagation()
      if (s) { const [sid, nm] = s.split('::'); load({ id: sid, name: nm || 'Sample' }) }
      else if (c) {
        const cm = clips.get(clipKey(...(c.split('|') as [string, string]))) as Y.Map<any> | undefined
        if (cm && isAudioClip(cm)) load({ id: cm.get('sampleId'), name: cm.get('sampleName') || 'Sample' })
        else toast('Only audio clips can be used as an impulse')
      } else if (f) { try { load(await importSampleFile(f)) } catch { toast('Could not decode that audio file') } }
    },
  }
  const sec = (title: string, ...items: React.ReactNode[]) => items.some(Boolean) && (
    <div className="rv-sec" key={title}><span>{title}</span><div>{items}</div></div>
  )
  return (
    <div className={mode ? 'rv' : ''} {...drop}>
      <div className="rv-left"><div className="rv-top">
        {list('mode', 'Reverb type: Classic is the original; Room, Hall and Nebula are computed live; Plate, Chamber, Real space and Impulse file are convolution')}
        {list('plate', 'Which steel plate')}
        {list('chamber', 'Which echo chamber')}
        {list('place', 'Which space')}
        {list('mic', 'Where the microphones stand')}
        {list('spk', 'The loudspeaker feeding the room: Horn has little bass and strong upper mids')}
        {mode === 7 && <span className="rv-file" data-info="The impulse response in use">{file || 'No file: load one or drop it here'}</span>}
        {mode === 7 && <button className="tbtn" onClick={pick} data-info="Load an impulse response (or any sound) from a file"><Icon name="folder" size={12} /> Load</button>}
        {toggle('freeze', 'freeze', 'Hold the sound in the reverb for as long as this is on. Size still moves it')}
        {toggle('rev', 'reverse', 'Play the impulse backwards')}
        <button className="tbtn" data-info="Reverb presets (Mix stays as it is)"
          onClick={e => openMenu(e, PRESETS.map(([nm, p]) => ({ label: nm, fn: () => setFxParams(trackId, fxId, { ...BASE, ...p }, `Reverb: ${nm}`) })))}>Presets ▾</button>
      </div>
      {mode === 0 ? <div className="knob-row">{knob('size')}{knob('mix')}</div> : mode !== 7 && <DecayView g={g} />}</div>
      {mode !== 0 && (
        <div className="rv-secs">
          {sec('Echo before the reverb', knob('pre'), list('preSync', 'Predelay in note lengths at the song tempo'), knob('preFb'), knob('drive'), knob('wow'), knob('verb'))}
          {sec('Filters', knob('loCut'), knob('hiCut'))}
          {sec('Reverb', knob('size'), knob('len'), knob('space'), knob('diff'), knob('early'), list('dens', 'Sparse: separate, grainy echoes. Dense: a smooth tail'))}
          {sec('Damping', list('dampType', 'What soaks up the sound, and so which part of it fades first'), knob('damp'), knob('dampHz'), knob('bass'))}
          {sec('Movement', knob('mod'), knob('rate'))}
          {sec('Output', knob('treble'), knob('width'), knob('duck'), knob('mix'))}
        </div>
      )}
    </div>
  )
}

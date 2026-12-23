// Control addresses for MIDI learn: every knob and on/off button in the app
// has a short string id saying WHAT it controls, independent of whether its
// panel is on screen. A mapped controller drives the control through the
// same app functions the UI uses (so undo, collaboration and both engines
// behave exactly as for a mouse edit).
//
// Ids are "|"-separated:
//   params   inst|<track>|<key>          fx|<track or master>|<fxId>|<key>
//            mfx|<track>|<id>|<key>      lfo|<track>|<lfoId>|<key>
//            vol|<track>  pan|<track>    send|<track>|<bus>
//            macro|<track>|<index>       iout|<track>  fout|<track>|<fxId>
//            meta|bpm  meta|swing  meta|humanize  meta|masterGain
//            live|<name>  — a knob that only exists while its panel is open
//                           (Bank editor, audio clip editor); works while shown
//   toggles  fxon|<track>|<fxId>  mfxon|<track>|<id>  lfoon|<track>|<lfoId>
//            mute|<track>  solo|<track>  arm|<track>  metro  rec
//   triggers clip|<track>|<scene>  scene|<scene>  stop|<track>  stopall  play
//
// The param's range (min/max/curve/steps) is saved with the mapping, so the
// controller maps 0–127 onto exactly what the knob shows.

import * as Y from 'yjs'
import { engine } from './engine'
import { normFromSpec, valueFromSpec, instSchema, fxSchema, midiFxSchema, mixSpec, LFO_PARAMS } from './schema'
import type { ParamSpec } from './schema'
import {
  trackById, masterFx, setInstParam, setFxParam, setMidiFxParam, setTrackMix, setBusSend, setMacroValue,
  setLfoField, setEnvField, setInstOut, setFxOut, setBpm, setSwing, setHumanize, setFxOn, setMidiFxOn, setMetaField,
} from '../state/doc'
import { ui, setUI } from '../state/store'

export type CtlSpec = Pick<ParamSpec, 'min' | 'max' | 'def'> & { exp?: boolean; int?: boolean; steps?: number }
export type CtlKind = 'param' | 'toggle' | 'trigger'

export function ctlKind(id: string): CtlKind {
  const head = id.split('|')[0]
  if (['fxon', 'mfxon', 'lfoon', 'envon', 'mute', 'solo', 'arm', 'metro', 'rec'].includes(head)) return 'toggle'
  if (['clip', 'scene', 'stop', 'stopall', 'play'].includes(head)) return 'trigger'
  return 'param'
}

/** The saved subset of a knob's spec. */
export function ctlSpec(s: ParamSpec): CtlSpec {
  return { min: s.min, max: s.max, def: s.def, exp: s.exp, int: s.int, steps: s.steps?.length }
}
function toValue(s: CtlSpec, norm: number): number {
  const full = { key: '', label: '', ...s, steps: undefined } as ParamSpec
  let v = valueFromSpec(full, Math.min(1, Math.max(0, norm)))
  if (s.int || s.steps) v = Math.round(v)
  return Math.min(s.max, Math.max(s.min, v))
}
export const ctlNorm = (s: CtlSpec, v: number) => normFromSpec({ key: '', label: '', ...s, steps: undefined } as ParamSpec, v)

// ---------------- parameter ranges (shared with the macro UI) ----------------

/** Range of a modulation/macro target on a track (dest/fxId/pkey triple). */
export function paramRange(track: Y.Map<any>, dest: string, fxId: string, pkey: string): [number, number] {
  let spec: ParamSpec | undefined
  if (dest === 'inst') spec = instSchema(track.get('inst').get('type')).params.find(s => s.key === pkey)
  else if (dest === 'mix') spec = mixSpec(pkey)
  else if (dest === 'send') return [0, 1]
  else if (dest === 'lfo') spec = LFO_PARAMS[2]
  else if (dest === 'midi') {
    const mfx = track.get('midifx') as Y.Array<Y.Map<any>> | undefined
    if (mfx) for (let i = 0; i < mfx.length; i++) if (mfx.get(i).get('id') === fxId) { spec = midiFxSchema(mfx.get(i).get('type')).params.find(s => s.key === pkey); break }
  } else {
    const fxArr = track.get('fx') as Y.Array<Y.Map<any>>
    for (let i = 0; i < fxArr.length; i++) if (fxArr.get(i).get('id') === fxId) { spec = fxSchema(fxArr.get(i).get('type')).params.find(s => s.key === pkey); break }
  }
  return spec ? [spec.min, spec.max] : [0, 1]
}

// ---------------- knobs that only exist while shown ----------------

type Live = { onChange: (v: number) => void }
const live = new Map<string, Live>()
/** Register a panel-local knob (returns the unregister function). */
export function registerLive(id: string, l: Live) {
  live.set(id, l)
  return () => { if (live.get(id) === l) live.delete(id) }
}

// ---------------- helpers ----------------

function fxMap(tid: string, fxId: string): Y.Map<any> | undefined {
  const arr = tid === 'master' ? masterFx : (trackById(tid)?.get('fx') as Y.Array<Y.Map<any>> | undefined)
  return arr?.toArray().find(f => f.get('id') === fxId)
}
function byId(arr: Y.Array<Y.Map<any>> | undefined, id: string) {
  return arr?.toArray().find(m => m.get('id') === id)
}

// ---------------- apply ----------------

/** Set a param control from a 0..1 controller position. */
function applyParam(id: string, norm: number, spec: CtlSpec) {
  const v = toValue(spec, norm)
  const p = id.split('|')
  switch (p[0]) {
    case 'inst': if (trackById(p[1])) setInstParam(p[1], p[2], v); return
    case 'fx': if (fxMap(p[1], p[2])) setFxParam(p[1], p[2], p[3], v); return
    case 'mfx': if (trackById(p[1])) setMidiFxParam(p[1], p[2], p[3], v); return
    case 'lfo': if (trackById(p[1])) setLfoField(p[1], p[2], p[3], v); return
    case 'env': if (trackById(p[1])) setEnvField(p[1], p[2], { [p[3]]: v }); return
    case 'vol': if (trackById(p[1])) setTrackMix(p[1], { gain: Math.round(v * 10) / 10 }); return
    case 'pan': if (trackById(p[1])) setTrackMix(p[1], { pan: v }); return
    case 'send': if (trackById(p[1])) setBusSend(p[1], p[2], v); return
    case 'macro': {
      const t = trackById(p[1])
      if (t) setMacroValue(p[1], +p[2], v, (_k, dest, fxId, pkey) => paramRange(t, dest, fxId, pkey))
      return
    }
    case 'iout': if (trackById(p[1])) setInstOut(p[1], v); return
    case 'fout': if (fxMap(p[1], p[2])) setFxOut(p[1], p[2], v); return
    case 'meta':
      if (p[1] === 'bpm') setBpm(v)
      else if (p[1] === 'swing') setSwing(v)
      else if (p[1] === 'humanize') setHumanize(v)
      else if (p[1] === 'masterGain') setMetaField('Master volume', 'masterGain', Math.round(v * 10) / 10)
      return
    case 'live': live.get(id)?.onChange(v); return
  }
}

/** Current on/off state of a toggle control (null = it no longer exists). */
function toggleState(id: string): boolean | null {
  const p = id.split('|')
  switch (p[0]) {
    case 'fxon': { const f = fxMap(p[1], p[2]); return f ? f.get('on') !== false : null }
    case 'mfxon': { const f = byId(trackById(p[1])?.get('midifx'), p[2]); return f ? f.get('on') !== false : null }
    case 'lfoon': { const l = byId(trackById(p[1])?.get('lfos'), p[2]); return l ? !!l.get('on') : null }
    case 'envon': { const l = byId(trackById(p[1])?.get('envs'), p[2]); return l ? !!l.get('on') : null }
    case 'mute': { const t = trackById(p[1]); return t ? !!t.get('mute') : null }
    case 'solo': { const t = trackById(p[1]); return t ? !!t.get('solo') : null }
    case 'arm': return trackById(p[1]) ? ui.armTrackId === p[1] : null
    case 'metro': return ui.metronome
    case 'rec': return ui.recording
  }
  return null
}
function setToggle(id: string, on: boolean) {
  const p = id.split('|')
  switch (p[0]) {
    case 'fxon': setFxOn(p[1], p[2], on); return
    case 'mfxon': setMidiFxOn(p[1], p[2], on); return
    case 'lfoon': setLfoField(p[1], p[2], 'on', on ? 1 : 0, on ? 'Enable LFO' : 'Disable LFO'); return
    case 'envon': setEnvField(p[1], p[2], { on: on ? 1 : 0 }, on ? 'Enable envelope' : 'Disable envelope'); return
    case 'mute': setTrackMix(p[1], { mute: on }); return
    case 'solo': setTrackMix(p[1], { solo: on }); return
    case 'arm': setUI({ armTrackId: on ? p[1] : (ui.armTrackId === p[1] ? null : ui.armTrackId) }); return
    case 'metro': setUI({ metronome: on }); return
    case 'rec': setUI({ recording: on }); return
  }
}

function fire(id: string) {
  const p = id.split('|')
  switch (p[0]) {
    case 'clip': {
      if (!trackById(p[1])) return
      const st = engine.clipState(p[1], p[2])
      if (st.playing && !st.queued) void engine.stopClip(p[1])
      else void engine.launchClip(p[1], p[2])
      return
    }
    case 'scene': void engine.launchScene(p[1]); return
    case 'stop': if (trackById(p[1])) void engine.stopClip(p[1]); return
    case 'stopall': engine.stopAllClips(); return
    case 'play': void engine.togglePlay(); return
  }
}

// CC streams arrive far faster than the screen redraws: apply the latest
// value per control at most every ~15 ms (each apply is one doc edit).
const pending = new Map<string, { norm: number; spec: CtlSpec }>()
let timer: ReturnType<typeof setTimeout> | null = null
function flush() {
  timer = null
  const items = [...pending]
  pending.clear()
  for (const [id, { norm, spec }] of items) applyParam(id, norm, spec)
}

/** A controller moved to `norm` (0..1) on a param control. */
export function ctlSet(id: string, norm: number, spec: CtlSpec | undefined) {
  if (!spec) return
  pending.set(id, { norm, spec })
  if (!timer) timer = setTimeout(flush, 15)
}
/** A button/pad press on a toggle or trigger control. */
export function ctlPress(id: string) {
  if (ctlKind(id) === 'trigger') { fire(id); return }
  const s = toggleState(id)
  if (s !== null) setToggle(id, !s)
}
/** A toggle driven by a latching controller button (127 = on, 0 = off). */
export function ctlLatch(id: string, on: boolean) {
  if (ctlKind(id) === 'trigger') { if (on) fire(id); return }
  if (toggleState(id) !== null) setToggle(id, on)
}

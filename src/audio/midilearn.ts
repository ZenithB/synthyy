// MIDI learn for pads, Bank slots and every knob / on-off control.
//
// Right-click any pad you can click to audition — a Bank slot, a Kitbash pad
// or a Drum Kit pad — any knob, or any on/off button (effect power, LFO on,
// mute/solo/arm, clip and scene launch, transport) and choose "MIDI learn":
// the NEXT note or controller you touch on a MIDI controller is mapped to it.
// Knobs follow a CC (or a note's velocity); buttons flip / fire on a press. From then on that note/CC
// plays the pad (with its velocity), wherever the keyboard focus is and
// whichever track is armed; the mapped message no longer reaches the armed
// track. Mappings are a property of your controller, not of the song, so
// they live in this browser's storage (not in the project, not shared with
// collaborators). A Bank-slot mapping follows the slot (whatever sample is
// in it); a pad mapping is per track.

import { engine } from './engine'
import { bankById, slotSample, samplePcm } from './bank'
import { trackById } from '../state/doc'
import { toast } from '../state/store'
import { ctlKind, ctlSet, ctlPress, ctlLatch, CtlSpec } from './controls'

export type LearnTarget =
  | { kind: 'bank'; bankId: string; slot: number }
  | { kind: 'pad'; trackId: string; pad: number }
  /** any knob or on/off control (audio/controls.ts); label + range saved at learn time */
  | { kind: 'ctl'; id: string; label: string; spec?: CtlSpec }

/** "n:<ch>:<note>" or "c:<ch>:<cc>" (channel 1–16). */
type MidiKey = string

const KEY = 'sf-midi-learn-v1'
let map = new Map<MidiKey, LearnTarget>(load())
let learning: LearnTarget | null = null
let version = 0
const listeners = new Set<() => void>()
const emit = () => { version++; listeners.forEach(l => l()) }
export const subscribeLearn = (fn: () => void) => { listeners.add(fn); return () => { listeners.delete(fn) } }
export const learnVersion = () => version

function load(): [MidiKey, LearnTarget][] {
  try { return Object.entries(JSON.parse(localStorage.getItem(KEY) || '{}')) as [MidiKey, LearnTarget][] } catch { return [] }
}
function save() {
  try { localStorage.setItem(KEY, JSON.stringify(Object.fromEntries(map))) } catch { /* private mode: session only */ }
  emit()
}

const tkey = (t: LearnTarget) =>
  t.kind === 'bank' ? `b|${t.bankId}|${t.slot}` : t.kind === 'pad' ? `p|${t.trackId}|${t.pad}` : `c|${t.id}`
const same = (a: LearnTarget, b: LearnTarget) => tkey(a) === tkey(b)

/** Human label of a target (for toasts; the settings list builds its own). */
export function targetName(t: LearnTarget) {
  return t.kind === 'bank' ? `Bank slot ${t.slot + 1}` : t.kind === 'pad' ? `pad ${t.pad + 1}` : t.label
}

const NOTES = ['C', 'C#', 'D', 'D#', 'E', 'F', 'F#', 'G', 'G#', 'A', 'A#', 'B']
function describe(key: MidiKey): string {
  const [t, ch, n] = key.split(':')
  const num = +n
  return t === 'n' ? `${NOTES[num % 12]}${Math.floor(num / 12) - 1} (ch ${ch})` : `CC ${num} (ch ${ch})`
}

/** The mapping on a target, as a short label (null = not mapped). */
export function mappingOf(t: LearnTarget): string | null {
  for (const [k, v] of map) if (same(v, t)) return describe(k)
  return null
}
export const isLearning = (t: LearnTarget) => !!learning && same(learning, t)

export function startLearn(t: LearnTarget, label: string) {
  learning = t
  emit()
  const knob = t.kind === 'ctl' && ctlKind(t.id) === 'param'
  toast(`MIDI learn: ${knob ? 'turn a knob or move a fader' : 'hit a pad, key or button'} on your controller for ${label} (Esc cancels)`)
}
export function cancelLearn() {
  if (!learning) return
  learning = null
  emit()
  toast('MIDI learn cancelled')
}
export function clearMapping(t: LearnTarget) {
  for (const [k, v] of [...map]) if (same(v, t)) map.delete(k)
  save()
}

// ---------------- MIDI settings ----------------
// How MIDI-triggered Bank slots play (pads use their device's own voices:
// Kitbash is polyphonic, 32 voices).
export type MidiSettings = {
  /** true: slots layer (up to 16 voices); false: one at a time */
  poly: boolean
  /** the same slot hit again: let the earlier hit ring on, or restart it */
  retrigger: 'overlap' | 'restart'
  /** velocity sets the level (off = always full level) */
  velocity: boolean
  /** controller buttons that send CC: 'momentary' (each press flips the
   *  control) or 'latch' (the button holds its own state: 127 on, 0 off) */
  ccButtons: 'momentary' | 'latch'
  /** the controller sends MPE (one channel per note: per-note bend, slide, pressure) */
  mpe: boolean
}
const SET_KEY = 'sf-midi-settings-v1'
const DEFAULTS: MidiSettings = { poly: true, retrigger: 'overlap', velocity: true, ccButtons: 'momentary', mpe: false }
let settings: MidiSettings = (() => {
  try { return { ...DEFAULTS, ...JSON.parse(localStorage.getItem(SET_KEY) || '{}') } } catch { return { ...DEFAULTS } }
})()
export const midiSettings = () => settings
export function setMidiSettings(patch: Partial<MidiSettings>) {
  settings = { ...settings, ...patch }
  try { localStorage.setItem(SET_KEY, JSON.stringify(settings)) } catch { /* session only */ }
  emit()
}

/** Every mapping, for the settings list. */
export function listMappings(): { key: MidiKey; label: string; target: LearnTarget }[] {
  return [...map].map(([key, target]) => ({ key, label: describe(key), target }))
}
export function removeMappingKey(key: MidiKey) { map.delete(key); save() }
export function clearAllMappings() { map.clear(); save() }

/** Stable small number per Bank slot (the preview lane's restart key). */
function slotKey(bankId: string, slot: number) {
  let h = 2166136261
  for (const c of `${bankId}:${slot}`) h = Math.imul(h ^ c.charCodeAt(0), 16777619)
  return h >>> 0
}

// last value per CC, for press detection on momentary buttons (rising edge)
const ccLast = new Map<MidiKey, number>()

async function play(t: LearnTarget, vel: number) {
  if (t.kind === 'ctl') return
  if (t.kind === 'pad') {
    if (!trackById(t.trackId)) return
    engine.previewOn(t.trackId, t.pad, settings.velocity ? vel : 1)
    return
  }
  const b = bankById(t.bankId)
  const s = b ? slotSample(b, t.slot) : null
  if (!s) return
  const pcm = await samplePcm(s.id)
  if (pcm) {
    const g = settings.velocity ? vel : 1
    if (g < 0.999) pcm.channels = pcm.channels.map(c => c.map(x => x * g))
    const mode = !settings.poly ? 'exclusive' : settings.retrigger === 'restart' ? 'restart' : 'poly'
    engine.previewPcm(pcm.channels, pcm.sampleRate, mode, slotKey(t.bankId, t.slot))
  }
}

/**
 * Feed every incoming MIDI message here first. Returns true when it was
 * consumed (learned, or a mapped note/CC that played its pad), so the caller
 * does not also route it to the armed track.
 */
export function handleMidi(status: number, d1: number, d2: number): boolean {
  const cmd = status & 0xf0
  const ch = (status & 0x0f) + 1
  const noteOn = cmd === 0x90 && d2 > 0
  const noteOff = cmd === 0x80 || (cmd === 0x90 && d2 === 0)
  const ccOn = cmd === 0xb0 && d2 > 0
  const key: MidiKey | null = noteOn || noteOff ? `n:${ch}:${d1}` : cmd === 0xb0 ? `c:${ch}:${d1}` : null
  if (!key) return false
  // a knob learns from any CC (it may sit at 0); buttons from a press
  const learnable = noteOn || ccOn || (cmd === 0xb0 && learning?.kind === 'ctl' && ctlKind(learning.id) === 'param')
  if (learning && learnable) {
    const t = learning
    learning = null
    for (const [k, v] of [...map]) if (same(v, t)) map.delete(k)   // one mapping per target
    map.set(key, t)
    if (cmd === 0xb0) ccLast.set(key, d2)
    save()
    toast(`Mapped ${describe(key)} → ${targetName(t)}`)
    return true
  }
  const t = map.get(key)
  if (!t) return false
  if (t.kind === 'ctl') {
    const kind = ctlKind(t.id)
    if (kind === 'param') {
      if (cmd === 0xb0) ctlSet(t.id, d2 / 127, t.spec)
      else if (noteOn) ctlSet(t.id, settings.velocity ? d2 / 127 : 1, t.spec)
    } else if (noteOn) ctlPress(t.id)
    else if (cmd === 0xb0) {
      const prev = ccLast.get(key) ?? 0
      ccLast.set(key, d2)
      if (settings.ccButtons === 'latch') ctlLatch(t.id, d2 >= 64)
      else if (d2 > 0 && prev === 0) ctlPress(t.id)
    }
    return true
  }
  if (noteOn) void play(t, d2 / 127)
  else if (ccOn) void play(t, d2 / 127)       // buttons that send CC 127 on press
  else if (noteOff && t.kind === 'pad') engine.previewOff(t.trackId, t.pad)
  return true
}

// Esc cancels a pending learn
if (typeof window !== 'undefined') {
  window.addEventListener('keydown', e => { if (e.key === 'Escape' && learning) cancelLearn() })
}

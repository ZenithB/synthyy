// Live note input: computer-keyboard piano (Ableton's awsedftg... layout),
// Web MIDI (if a controller is plugged in), monitoring through the selected
// track, recording into playing clips, and Capture — the beloved "I wasn't
// recording but play it anyway" buffer.

import { BAR, STEP16, clamp } from '../types'
import { engine } from './engine'
import { padCountOf } from './pads'
import { handleMidi, midiSettings } from './midilearn'
import { ui, setUI, toast } from '../state/store'
import { clips, clipKey, createClip, getClipMap, addNotes, scenes, addScene, trackById, meta } from '../state/doc'

// Live's mapping: a=C w=C# s=D e=D# d=E f=F t=F# g=G y=G# h=A u=A# j=B k=C+1 ...
const KEY_SEMI: Record<string, number> = {
  a: 0, w: 1, s: 2, e: 3, d: 4, f: 5, t: 6, g: 7, y: 8, h: 9, u: 10, j: 11,
  k: 12, o: 13, l: 14, p: 15, ';': 16,
}
// pads 1–8 on the home row; Kitbash's pads 9–16 on the row above
const DRUM_KEYS: Record<string, number> = {
  a: 0, s: 1, d: 2, f: 3, g: 4, h: 5, j: 6, k: 7,
  q: 8, w: 9, e: 10, r: 11, t: 12, y: 13, u: 14, i: 15,
}

let kbdEnabled = true
export function setKbdEnabled(v: boolean) { kbdEnabled = v }
export function isKbdEnabled() { return kbdEnabled }

const held = new Map<string, { trackId: string; p: number }>()

type CapturedNote = { p: number; v: number; tOn: number; tOff: number | null }
const captureBuf: CapturedNote[] = []
const CAPTURE_WINDOW_MS = 30000

function targetTrackId(): string | null {
  return ui.armTrackId ?? ui.selTrackId
}

function isDrumTrack(trackId: string) {
  return trackById(trackId)?.get('kind') === 'drum'
}

export function noteOn(p: number, vel: number, viaKey?: string) {
  const tid = targetTrackId()
  if (!tid) return
  engine.previewOn(tid, p, vel)
  engine.recordNoteOn(tid, p, vel)
  captureBuf.push({ p, v: vel, tOn: performance.now(), tOff: null })
  while (captureBuf.length && captureBuf[0].tOn < performance.now() - CAPTURE_WINDOW_MS) captureBuf.shift()
  if (viaKey) held.set(viaKey, { trackId: tid, p })
}

export function noteOff(p: number, viaKey?: string) {
  const tid = viaKey ? held.get(viaKey)?.trackId ?? targetTrackId() : targetTrackId()
  if (viaKey) held.delete(viaKey)
  if (!tid) return
  engine.previewOff(tid, p)
  engine.recordNoteOff(tid, p)
  for (let i = captureBuf.length - 1; i >= 0; i--) {
    if (captureBuf[i].p === p && captureBuf[i].tOff === null) { captureBuf[i].tOff = performance.now(); break }
  }
}

function inTextField(e: KeyboardEvent) {
  const el = e.target as HTMLElement
  return el && (el.tagName === 'INPUT' || el.tagName === 'TEXTAREA' || el.isContentEditable)
}

export function initKeyboardPiano() {
  window.addEventListener('keydown', e => {
    if (!kbdEnabled || e.repeat || e.metaKey || e.ctrlKey || e.altKey || inTextField(e)) return
    const key = e.key.toLowerCase()
    const tid = targetTrackId()
    if (key === 'z') { setUI({ octave: clamp(ui.octave - 1, 0, 8) }); return }
    if (key === 'x') { setUI({ octave: clamp(ui.octave + 1, 0, 8) }); return }
    if (key === 'c') { setUI({ velo: clamp(ui.velo - 0.1, 0.1, 1) }); return }
    if (key === 'v') { setUI({ velo: clamp(ui.velo + 0.1, 0.1, 1) }); return }
    if (held.has(key)) return
    if (tid && isDrumTrack(tid)) {
      const pad = DRUM_KEYS[key]
      if (pad !== undefined && pad < padCountOf(trackById(tid))) { noteOn(pad, ui.velo, key); e.preventDefault() }
      return
    }
    const semi = KEY_SEMI[key]
    if (semi !== undefined) {
      noteOn(12 * (ui.octave + 1) + semi, ui.velo, key)
      e.preventDefault()
    }
  })
  window.addEventListener('keyup', e => {
    const key = e.key.toLowerCase()
    const h = held.get(key)
    if (h) noteOff(h.p, key)
  })
  window.addEventListener('blur', () => {
    held.forEach(h => noteOff(h.p))
    held.clear()
  })
}

// Performance controllers → Velcro's live MIDI params (k_* in
// audio/velcro/params.ts), straight to the engine: playing never edits the
// project. Returns true when the message was a controller and is done.
const mpeNote = new Array<number>(16).fill(-1)   // MPE: the note each channel holds
const pack = (note: number, v: number) => note + Math.min(1, Math.max(0, v)) * 0.999
function velcroControl(tid: string, status: number, d1: number, d2: number): boolean {
  if (trackById(tid)?.get('inst')?.get('type') !== 'velcro') return false
  const cmd = status & 0xf0, ch = status & 0x0f
  const live = (k: string, v: number) => engine.liveInstParam(tid, k, v)
  // MPE lower zone: channel 1 = everyone, channels 2–16 = one note each
  const note = midiSettings().mpe && ch > 0 ? mpeNote[ch] : -1
  const member = midiSettings().mpe && ch > 0
  switch (cmd) {
    case 0x90:
      if (d2 > 0) {
        if (member) { mpeNote[ch] = d1; live('k_px', pack(d1, 0.5)); live('k_pz', pack(d1, 0)) }
        return false
      }
      live('k_rvel', 0.5)
      return false
    case 0x80: live('k_rvel', d2 / 127); return false
    case 0xe0: {
      const v = ((d2 << 7) | d1) / 8192 - 1
      if (member) { if (note >= 0) live('k_px', pack(note, (v + 1) / 2)) } else live('k_bend', v >= 0.9998 ? 1 : v)
      return true
    }
    case 0xd0: if (member) { if (note >= 0) live('k_pz', pack(note, d1 / 127)) } else live('k_at', d1 / 127); return true
    case 0xa0: live('k_pz', pack(d1, d2 / 127)); return true
    case 0xb0:
      if (member && d1 === 74) { if (note >= 0) live('k_py', pack(note, d2 / 127)); return true }
      if (d1 === 1) live('k_wheel', d2 / 127)
      else if (d1 === 11) live('k_expr', d2 / 127)
      else if (d1 === 64) live('k_sus', d2 >= 64 ? 1 : 0)
      else if (d1 === 120 || d1 === 123) { live('k_sus', 0); for (let n = 0; n < 128; n++) engine.previewOff(tid, n) }
      return true
  }
  return cmd !== 0x90 && cmd !== 0x80
}

// Wire every input port (and hot-plugged ones) to feed notes into the engine,
// and reflect "MIDI is live" in the UI.
function wireMidiAccess(access: any) {
  const hook = (input: any) => {
    input.onmidimessage = (msg: any) => {
      const [status, d1, d2] = msg.data
      // MIDI learn first: a learned note/CC plays its pad or Bank slot
      if (handleMidi(status, d1, d2)) return
      const cmd = status & 0xf0
      const tid = targetTrackId()
      const pitch = tid && isDrumTrack(tid) ? clamp(d1 - 36, 0, padCountOf(trackById(tid)) - 1) : d1
      if (tid && velcroControl(tid, status, d1, d2)) return
      if (cmd === 0x90 && d2 > 0) noteOn(pitch, d2 / 127)
      else if (cmd === 0x80 || (cmd === 0x90 && d2 === 0)) noteOff(pitch)
    }
  }
  access.inputs.forEach(hook)
  access.onstatechange = (e: any) => {
    if (e.port.type === 'input' && e.port.state === 'connected') hook(e.port)
  }
  setUI({ midi: 'on' })
}

// Actually call requestMIDIAccess(). On Chrome/Edge this is what triggers the
// browser's MIDI permission prompt — so we only call it when permission was
// ALREADY granted (silent), or when the user explicitly opts in (interactive).
async function requestAndWire(interactive: boolean): Promise<boolean> {
  const nav = navigator as any
  try {
    const access = await nav.requestMIDIAccess()
    wireMidiAccess(access)
    if (access.inputs.size > 0) toast('MIDI controller connected')
    else if (interactive) toast('MIDI enabled — plug in a controller to play')
    return true
  } catch {
    if (interactive) toast('Couldn’t enable MIDI access')
    return false
  }
}

// Boot path: NEVER pop the permission prompt on load. Web MIDI can't enumerate
// devices without permission, so "only prompt when a controller is present" is
// impossible up front — instead we auto-connect silently if the user already
// granted MIDI before, and otherwise expose an explicit "Enable MIDI" control
// (see StatusBar) so the prompt only ever appears on a deliberate click.
export function initWebMidi() {
  const nav = navigator as any
  if (!nav.requestMIDIAccess) { setUI({ midi: 'unsupported' }); return }  // Safari/Firefox
  setUI({ midi: 'available' })
  try {
    nav.permissions?.query({ name: 'midi' } as any).then((st: any) => {
      if (st.state === 'granted') requestAndWire(false)   // returning user → silent, no prompt
      // If they grant it later (via Enable MIDI), wire up without another reload.
      st.onchange = () => { if (st.state === 'granted') requestAndWire(false) }
    }).catch(() => { /* Permissions API can't query 'midi' here — wait for opt-in */ })
  } catch { /* no Permissions API — wait for opt-in */ }
}

// User-initiated opt-in (the only place a permission prompt is acceptable).
export async function enableMidi() {
  const nav = navigator as any
  if (!nav.requestMIDIAccess) { toast('Web MIDI isn’t supported in this browser — try Chrome or Edge'); return }
  await requestAndWire(true)
}

/**
 * Capture: turn the last ~30s of played notes into a clip even though you
 * never hit record. Infers loop length, quantizes lightly, drops it into the
 * selected slot (or the first free one on the track).
 */
export function captureToClip() {
  const tid = targetTrackId()
  if (!tid) { toast('Select a track first'); return }
  const now = performance.now()
  const notes = captureBuf.filter(n => n.tOn > now - CAPTURE_WINDOW_MS)
  if (notes.length === 0) { toast('Nothing to capture — play some notes!'); return }

  const bpm = meta.get('bpm') ?? 120
  const msPerTick = 60000 / bpm / 96
  const t0 = notes[0].tOn
  const raw = notes.map(n => ({
    p: n.p,
    s: Math.round((n.tOn - t0) / msPerTick),
    d: Math.max(12, Math.round(((n.tOff ?? n.tOn + 250) - n.tOn) / msPerTick)),
    v: n.v,
    pr: 1,
  }))
  // light 16th quantize on starts
  raw.forEach(n => { n.s = Math.round(n.s / STEP16) * STEP16 })
  const span = Math.max(...raw.map(n => n.s + n.d))
  const lenBars = Math.min(8, Math.max(1, Math.pow(2, Math.ceil(Math.log2(Math.max(1, span / BAR))))))
  const len = lenBars * BAR
  raw.forEach(n => { n.s = n.s % len })

  // find a slot: selected scene if empty, else first free scene, else new scene
  let sceneId = ui.selClip?.kind === 'session' ? ui.selClip.sceneId : (scenes.length ? scenes.get(0).get('id') : addScene())
  if (clips.get(clipKey(tid, sceneId))) {
    let free: string | null = null
    for (let i = 0; i < scenes.length; i++) {
      const sid = scenes.get(i).get('id')
      if (!clips.get(clipKey(tid, sid))) { free = sid; break }
    }
    sceneId = free ?? addScene()
  }
  const ref = createClip(tid, sceneId)
  const cm = getClipMap(ref)!
  cm.set('len', len)
  cm.set('name', 'Captured')
  addNotes(cm, raw, 'Capture')
  setUI({ selClip: ref, selTrackId: tid, detailOpen: true, detailTab: 'clip' })
  toast(`Captured ${raw.length} notes into a ${lenBars}-bar clip`)
  captureBuf.length = 0
}
